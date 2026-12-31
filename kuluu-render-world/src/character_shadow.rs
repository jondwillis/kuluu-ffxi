//! Retail character ground shadows.
//!
//! The original client darkens the zone's collision triangles under each actor with a
//! multiply blend (`dst * (1 - texel * gray)`), unlit and unfogged. The player's own actor
//! gets a silhouette rendered from the light, and the player's chair one of its own. Under
//! Config Shadows High every drawn actor and attached model gets one, at any distance
//! (`silhouette_pool`). Every other actor that casts gets the radial
//! `system  kage_tex` blob, flattened to a single quad once its box reaches 20 yalms deep.
//! research/XIClient/src/XIClient/source/Rendering/ShadowRenderer.cpp `ShadowRenderer::Render`
//! picks the draw; research/XIClient/src/XIClient/source/Rendering/ZoneRenderer.cpp
//! `DrawTerrainShadow`, `DrawSystemShadow` and `DrawProjectedTextureShadow` lay it down.
//!
//! One light lays one ground shadow for one actor. An actor yields this shadow while the light
//! that would lay it draws a real shadow map that the actor casts into: a lamp in
//! [`ShadowedLamps`], else a sun or moon light with its map on.

mod silhouette_pool;

use std::any::TypeId;
use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_3;

use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{NoFrustumCulling, VisibilitySystems, VisibleEntities};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, CompareFunction, DepthBiasState, DepthStencilState, Extent3d, Face,
    RenderPipelineDescriptor, SpecializedMeshPipelineError, StencilFaceState, StencilState,
    TextureDimension, TextureFormat,
};
use bevy::shader::ShaderRef;

use ffxi_dat::mzb::TerrainType;
use kuluu_render_actors::actor_arrival::{body_draws_nothing, WholeActorFade};
use kuluu_render_actors::actor_draw_budget::BudgetCulled;
use kuluu_render_actors::event_full_alpha::EventFullAlpha;
use kuluu_render_actors::ffxi_actor_render::{
    CutsceneOpacity, FfxiActorMeshChild, FfxiRenderActor, FfxiRenderRoot,
};
use kuluu_render_actors::near_camera_fade::NearCameraFade;
use kuluu_render_actors::routine_colour::RoutineActorColour;
use kuluu_render_actors::scene::{box_corners, BakedActor, ShadowCaster};
use kuluu_render_core::components::{IsSelf, WorldEntity};
use kuluu_render_core::config_values::{ConfigFieldValues, ConfigKey};
use kuluu_render_core::element_sort::GROUND_SHADOW_SORT_BIAS;
use kuluu_render_core::frame_clock::{MeanFrameClock, ROUTINE_FPS};
use kuluu_render_gfx::dat_mzb::{GroundLightingMemo, MzbCollisionGeometry};
use kuluu_render_gfx::skinned_ffxi_material::{FfxiSkinRegistry, FfxiSkinSlot};
use kuluu_render_gfx::sun_moon::{IsMoon, IsSun};
use kuluu_render_gfx::weather::ZoneViewCamera;
use kuluu_render_gfx::weather::{ZoneDirectionalLighting, ZoneWeather};
use kuluu_render_gfx::zone_point_lights::ShadowedLamps;
use silhouette_pool::{
    draw_silhouette_slots, mark_hidden_body_shadows, own_silhouette_texels,
    place_silhouette_casters, spawn_silhouette_slots, SilhouetteCasterMaterial, SilhouetteFrame,
    SilhouettePool, SilhouetteReach, SilhouetteRequest,
};

#[derive(Component, Clone, Copy, Default, PartialEq, Eq)]
pub enum RosterShadow {
    #[default]
    Blob,
    Silhouette,
}

impl RosterShadow {
    pub fn for_slot(slot: usize) -> Self {
        if slot == 0 {
            Self::Silhouette
        } else {
            Self::Blob
        }
    }
}

/// `system  kage_tex`, the radial blob, alone in ROM/27/81.DAT.
const KAGE_FILE_ID: u32 = 7052;

/// The blob's vertex gray `0x60 - 48 * |dy|` in byte units, clamped at 0 (`DrawTerrainShadow`).
const BLOB_GRAY_AT_FEET: f32 = 96.0;
const BLOB_GRAY_LOSS_PER_YALM: f32 = 48.0;
/// The silhouette's vertex gray `0x40 - 32 * |dy|` in byte units, clamped at 0.
const SILHOUETTE_GRAY_AT_FEET: f32 = 64.0;
const SILHOUETTE_GRAY_LOSS_PER_YALM: f32 = 32.0;
/// The shadow stage doubles texel times vertex gray for the silhouette and the blob, so a
/// silhouette keeps `1 - 2 * 64 / 255 = 0.498` of the ground at the feet
/// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json, `strength`).
const SILHOUETTE_DARKENING_GAIN: f32 = 2.0;
/// The blob's stage doubles texel times gray, so its centre keeps about 26% of the ground
/// (docs/actor-ground-shadow-paired-observations-implement-1462-w21-20261222.json).
const BLOB_DARKENING_GAIN: f32 = 2.0;

/// Other actors take the flat quad once the farthest corner of their box is this deep in the
/// view (`ShadowRenderer::Render` mode 0).
const FLAT_QUAD_DEPTH: f32 = 20.0;
/// The flat quad's height over the feet.
const FLAT_QUAD_LIFT: f32 = 0.001;
/// No shadow for an actor this far above the camera eye (`SkeletalMeshActor` mode 3).
const ABOVE_EYE_CUTOFF: f32 = 2.0;

/// `ShadowRenderer::Init`: per-tick easing toward the light, at the game's 60 ticks a second.
const EASE_PER_TICK: f32 = 0.04;
/// Below this elevation the direction's height is reset to `sin(60°)` times its horizontal
/// length, which leaves it near 41°.
const MIN_ELEVATION: f32 = FRAC_PI_3;
/// The toward-light direction used when the light comes from below the horizon.
const UNDERLIT_TOWARD_LIGHT: Vec3 = Vec3::new(0.45, 0.9, 0.0);

/// The blob spans `mss / 3` (`ShadowRenderer::Render`).
const BLOB_SPAN_PER_MSS: f32 = 1.0 / 3.0;
/// Every shadow but the silhouette shrinks `mss` by 5/9 (`SkeletalMeshActor`).
const NON_SILHOUETTE_MSS: f32 = 5.0 / 9.0;
const MIN_MSS: f32 = 0.01;

pub const SHADOW_QUALITY_KEY: ConfigKey = ConfigKey::new("shadows");
/// The Config > Misc. page's initial value of [`SHADOW_QUALITY_KEY`].
pub const SHADOW_QUALITY_INITIAL: u16 = 1;

/// Config > Misc. Shadows
/// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetailCharacterShadowQuality {
    /// Every drawn actor and attached model casts a silhouette of its own.
    High,
    /// The player and its attached models cast silhouettes, other actors a blob or a quad.
    Normal,
    Off,
}

impl RetailCharacterShadowQuality {
    pub fn from_values(values: Option<&ConfigFieldValues>) -> Self {
        match values.map_or(SHADOW_QUALITY_INITIAL, |values| {
            values.get_or(SHADOW_QUALITY_KEY, SHADOW_QUALITY_INITIAL)
        }) {
            0 => Self::High,
            2 => Self::Off,
            _ => Self::Normal,
        }
    }
}

/// Draws the retail ground shadows in the baseline profile.
pub struct CharacterShadowPlugin;

impl Plugin for CharacterShadowPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "character_shadow.wesl");
        app.add_plugins(MaterialPlugin::<CharacterShadowMaterial>::default())
            .init_resource::<CharacterShadowAssets>()
            .init_resource::<SilhouettePool>()
            .init_resource::<SilhouetteCasterMaterial>()
            .add_systems(
                PostUpdate,
                (
                    load_shadow_assets,
                    update_character_shadows,
                    light_actor_highlights,
                    spawn_silhouette_slots,
                    draw_silhouette_slots,
                    mark_hidden_body_shadows,
                    place_silhouette_casters,
                )
                    .chain()
                    .after(bevy::transform::TransformSystems::Propagate)
                    // A slot can change its actor from one frame to the next, so its camera,
                    // layer and ground mesh have to reach the renderer in the same frame.
                    .before(bevy::asset::AssetEventSystems)
                    .before(VisibilitySystems::UpdateFrusta)
                    .before(VisibilitySystems::VisibilityPropagate),
            );
    }
}

#[derive(Asset, AsBindGroup, Clone, Debug, TypePath)]
pub struct CharacterShadowMaterial {
    #[texture(0)]
    #[sampler(1)]
    pub texture: Handle<Image>,
    /// x = 1 to read coverage from alpha (the silhouette), 0 to read the blob's red.
    /// y = gain on the darkening.
    /// z unused.
    /// w = 1 to take no coverage outside the texture, 0 to carry its edge texels on.
    #[uniform(2)]
    pub params: Vec4,
}

impl Material for CharacterShadowMaterial {
    fn vertex_shader() -> ShaderRef {
        "embedded://kuluu_render_world/character_shadow.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_world/character_shadow.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn depth_bias(&self) -> f32 {
        GROUND_SHADOW_SORT_BIAS
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The reference culls the back faces of the ground it shadows, and flips the cull mode
        // for a mirrored object (f_101865b0, f_10187270). The meshes here are wound to the
        // ground's normal, so an eye under the floor sees no shadow on it.
        descriptor.primitive.cull_mode = Some(Face::Back);
        // MaterialPlugin pipelines carry no depth state, which wgpu reads as no depth test.
        // Test like the 3D pass (reversed-Z) and never write. The vertex shader brings the
        // shadow in front of the ground it lies on.
        descriptor.depth_stencil = Some(DepthStencilState {
            format: TextureFormat::Depth32Float,
            depth_compare: Some(CompareFunction::GreaterEqual),
            depth_write_enabled: Some(false),
            stencil: StencilState {
                front: StencilFaceState::IGNORE,
                back: StencilFaceState::IGNORE,
                read_mask: 0,
                write_mask: 0,
            },
            bias: DepthBiasState::default(),
        });
        Ok(())
    }
}

/// The meshes that every blob and flat quad share.
#[derive(Resource, Default)]
pub struct CharacterShadowAssets {
    ready: Option<ShadowEntities>,
    tried: bool,
}

struct ShadowEntities {
    blob_mesh: Handle<Mesh>,
    blob: Entity,
    quad_mesh: Handle<Mesh>,
    quad: Entity,
}

/// One actor's eased light direction, kept between frames as `ShadowRenderer::Init` does.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct ShadowLight {
    raw: Vec3,
    eased: Vec3,
}

impl Default for ShadowLight {
    fn default() -> Self {
        Self {
            raw: Vec3::ZERO,
            eased: Vec3::ZERO,
        }
    }
}

impl ShadowLight {
    /// The eased unit vector toward the light that lays the shadow.
    pub fn direction(&self) -> Vec3 {
        self.eased
    }

    /// Eases toward `toward_light` over `ticks` game ticks and returns the shadow direction
    /// (unit, pointing at the light), as `ShadowRenderer::Init` does each frame.
    pub fn advance(&mut self, toward_light: Vec3, ticks: f32) -> Vec3 {
        let target = if toward_light.y < 0.0 {
            UNDERLIT_TOWARD_LIGHT
        } else {
            toward_light
        };
        let k = (ticks * EASE_PER_TICK).min(1.0);
        self.raw += (target - self.raw) * k;

        let mut dir = self.raw.normalize_or_zero();
        let horizontal = dir.xz().length();
        if horizontal <= 1e-4 {
            dir = Vec3::Y;
        } else {
            if dir.y <= 0.0 || dir.y.atan2(horizontal) < MIN_ELEVATION {
                dir.y = MIN_ELEVATION.sin() * horizontal;
            }
            dir = dir.normalize_or_zero();
        }

        self.eased += (dir - self.eased) * k;
        if self.eased.x.abs() < 0.01 && self.eased.z.abs() < 0.01 {
            self.eased.x = 0.01;
        }
        self.eased = self.eased.normalize_or_zero();
        self.eased
    }
}

/// The larger of the actor's two extents seen along `toward_light` (`SkeletalMeshActor`'s
/// `mss`), from the world corners of its box.
pub fn light_view_extent(corners: &[Vec3; 8], toward_light: Vec3) -> f32 {
    let forward = toward_light.normalize_or_zero();
    let right = Vec3::Y.cross(forward).try_normalize().unwrap_or(Vec3::X);
    let up = forward.cross(right);
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for corner in corners {
        let p = Vec2::new(corner.dot(right), corner.dot(up));
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let span = hi - lo;
    span.x.max(span.y)
}

/// The diameter of an actor's blob on the terrain; the flat quad is twice as wide.
fn blob_span(corners: &[Vec3; 8], toward_light: Vec3) -> f32 {
    let mss = light_view_extent(corners, toward_light).max(MIN_MSS);
    BLOB_SPAN_PER_MSS * mss * NON_SILHOUETTE_MSS
}

/// Whether a blob is drawn as the flat quad: its box's farthest corner is
/// [`FLAT_QUAD_DEPTH`] or deeper in front of the eye.
fn takes_flat_quad(corners: &[Vec3; 8], eye: Vec3, forward: Vec3) -> bool {
    corners
        .iter()
        .any(|corner| (*corner - eye).dot(forward) >= FLAT_QUAD_DEPTH)
}

/// Blob vertex gray as a 0..1 factor for a surface `dy` yalms above or below the feet.
pub fn shadow_gray(dy: f32) -> f32 {
    (BLOB_GRAY_AT_FEET - (dy.abs() * BLOB_GRAY_LOSS_PER_YALM).trunc()).max(0.0) / 255.0
}

/// Silhouette vertex gray as a 0..1 factor for a surface `dy` yalms above or below the feet.
fn silhouette_gray(dy: f32) -> f32 {
    (SILHOUETTE_GRAY_AT_FEET - (dy.abs() * SILHOUETTE_GRAY_LOSS_PER_YALM).trunc()).max(0.0) / 255.0
}

#[derive(Default)]
struct ShadowMeshData {
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 4]>,
}

impl ShadowMeshData {
    fn push(&mut self, p: Vec3, uv: Vec2, gray: f32) {
        self.positions.push(p.to_array());
        self.uvs.push(uv.to_array());
        self.colors.push([gray, gray, gray, 1.0]);
    }

    /// True when `mesh` already holds these vertices, as [`Self::write_to`]
    /// lays them out. Shadow meshes keep their main-world copy, so this reads it.
    fn is_in(&self, mesh: &Mesh) -> bool {
        use bevy::mesh::VertexAttributeValues::{Float32x2, Float32x3, Float32x4};
        matches!(mesh.attribute(Mesh::ATTRIBUTE_POSITION), Some(Float32x3(v)) if *v == self.positions)
            && matches!(mesh.attribute(Mesh::ATTRIBUTE_UV_0), Some(Float32x2(v)) if *v == self.uvs)
            && matches!(mesh.attribute(Mesh::ATTRIBUTE_COLOR), Some(Float32x4(v)) if *v == self.colors)
    }

    fn write_to(self, mesh: &mut Mesh) {
        let count = self.positions.len() as u32;
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh.insert_indices(Indices::U32((0..count).collect()));
    }

    /// Writes a non-empty shadow into `handle`. An empty one leaves the hidden mesh as it
    /// was, since the mesh allocator warns about meshes without vertices.
    fn write_shown(self, meshes: &mut Assets<Mesh>, handle: &Handle<Mesh>) -> bool {
        if self.positions.is_empty() {
            return false;
        }
        meshes
            .get_mut(handle)
            .map(|mut mesh| self.write_to(&mut mesh))
            .is_some()
    }
}

/// [`ShadowMeshData::write_shown`], skipped when the mesh already holds `data`.
/// A skip queues no mesh upload and leaves `Assets<Mesh>` unmarked.
fn write_shown_once(
    data: ShadowMeshData,
    meshes: &mut ResMut<Assets<Mesh>>,
    handle: &Handle<Mesh>,
) -> bool {
    if data.positions.is_empty() {
        return false;
    }
    if meshes.get(handle).is_some_and(|mesh| data.is_in(mesh)) {
        return true;
    }
    data.write_shown(meshes, handle)
}

/// Al'Taieu, where an actor on a water-type floor casts no ground shadow of any kind
/// (docs/monster-motion-and-shadow-measurements-implement-1462-w69-20261222.json).
const AL_TAIEU_ZONE: u16 = 33;

/// Where the floor query under an actor starts above the feet, and how far down it reaches.
const SHADOW_FLOOR_PROBE_UP: f32 = 0.51;
const SHADOW_FLOOR_PROBE_REACH: f32 = 10.0;

/// Whether the floor under an actor takes its shadow away. The floor is queried only in the zone
/// that has the rule.
fn floor_casts_no_shadow(zone: Option<u16>, terrain: impl FnOnce() -> Option<TerrainType>) -> bool {
    zone == Some(AL_TAIEU_ZONE)
        && matches!(
            terrain(),
            Some(TerrainType::ShallowWater | TerrainType::DeepWater)
        )
}

/// Lays the collision triangles around `feet` into `out`, as `DrawTerrainShadow` and
/// `DrawProjectedTextureShadow` do: down-facing triangles, triangles with every vertex
/// beyond the gray falloff, and triangles of a collision mesh whose flags word is not 0
/// (docs/empyreal-paradox-floor-draws-implement-c399-w63-20261224.json) are skipped; `uv_of`
/// maps a vertex's offset from the feet.
fn push_terrain_triangles(
    geom: &MzbCollisionGeometry,
    feet: Vec3,
    half_span: f32,
    uv_of: impl Fn(Vec3) -> Vec2,
    out: &mut ShadowMeshData,
) {
    let half = Vec2::splat(half_span);
    let around = (feet.xz() - half, feet.xz() + half);
    push_ground_triangles(geom, feet, around, |_| true, uv_of, shadow_gray, out);
}

/// [`push_terrain_triangles`] for the triangles near the box from `min` to `max` in x and z that
/// `keep` accepts. Each triangle goes out wound counter-clockwise about its `normal`: a mirrored
/// placement turns the collision mesh's own winding over.
fn push_ground_triangles(
    geom: &MzbCollisionGeometry,
    feet: Vec3,
    (min, max): (Vec2, Vec2),
    keep: impl Fn(&[Vec3; 3]) -> bool,
    uv_of: impl Fn(Vec3) -> Vec2,
    gray_of: impl Fn(f32) -> f32,
    out: &mut ShadowMeshData,
) {
    geom.for_each_triangle_near(min, max, |tri, normal, mesh_flags| {
        if normal.y < 0.0 || mesh_flags != 0 || !keep(&tri) {
            return;
        }
        let [a, b, c] = tri;
        let tri = if (b - a).cross(c - a).dot(normal) < 0.0 {
            [a, c, b]
        } else {
            tri
        };
        let gray = tri.map(|v| gray_of(v.y - feet.y));
        if gray.iter().all(|g| *g <= 0.0) {
            return;
        }
        for (v, g) in tri.into_iter().zip(gray) {
            out.push(v, uv_of(v - feet), g);
        }
    });
}

/// `DrawSystemShadow`: the blob as one quad at the feet, `±span` wide, gray 0x60.
fn push_flat_quad(feet: Vec3, span: f32, out: &mut ShadowMeshData) {
    let gray = BLOB_GRAY_AT_FEET / 255.0;
    let corner = |sx: f32, sz: f32| feet + Vec3::new(sx * span, FLAT_QUAD_LIFT, sz * span);
    let quad = [
        (corner(-1.0, 1.0), Vec2::new(0.0, 0.0)),
        (corner(1.0, 1.0), Vec2::new(1.0, 0.0)),
        (corner(-1.0, -1.0), Vec2::new(0.0, 1.0)),
        (corner(1.0, -1.0), Vec2::new(1.0, 1.0)),
    ];
    for i in [0, 1, 2, 2, 1, 3] {
        out.push(quad[i].0, quad[i].1, gray);
    }
}

fn shadow_mesh() -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    // One degenerate triangle until the first shadow is drawn.
    let mut placeholder = ShadowMeshData::default();
    for _ in 0..3 {
        placeholder.push(Vec3::ZERO, Vec2::ZERO, 0.0);
    }
    placeholder.write_to(&mut mesh);
    mesh
}

fn kage_image(root: &ffxi_dat::DatRoot) -> Option<Image> {
    let path = root.resolve(KAGE_FILE_ID).ok()?.path_under(root);
    let bytes = std::fs::read(path).ok()?;
    let texture = ffxi_dat::chunk::walk(&bytes)
        .flatten()
        .filter(|c| ffxi_dat::ChunkKind::from_u8(c.kind) == Some(ffxi_dat::ChunkKind::Img))
        .find_map(|c| ffxi_dat::texture::decode_texture(c.data).ok())?;
    let mut image = Image::new(
        Extent3d {
            width: texture.width,
            height: texture.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        texture.rgba,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    image.sampler = clamped_sampler(ImageFilterMode::Nearest);
    Some(image)
}

fn clamped_sampler(filter: ImageFilterMode) -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: filter,
        min_filter: filter,
        ..default()
    })
}

/// Spawns a hidden ground mesh that `material` draws, and returns its mesh and entity.
fn spawn_ground_mesh(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: Handle<CharacterShadowMaterial>,
) -> (Handle<Mesh>, Entity) {
    let mesh = meshes.add(shadow_mesh());
    let entity = commands
        .spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            Transform::IDENTITY,
            Visibility::Hidden,
            NoFrustumCulling,
            bevy::light::NotShadowCaster,
            bevy::light::NotShadowReceiver,
        ))
        .id();
    (mesh, entity)
}

fn load_shadow_assets(
    mut commands: Commands,
    mut state: ResMut<CharacterShadowAssets>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<CharacterShadowMaterial>>,
) {
    if state.tried {
        return;
    }
    let Some(root) = dat_root.get() else {
        return;
    };
    state.tried = true;
    let Some(kage) = kage_image(root) else {
        warn!("character shadows off: no `system  kage_tex` in file {KAGE_FILE_ID}");
        return;
    };
    let kage = images.add(kage);

    let mut spawn_blob = || {
        let material = materials.add(CharacterShadowMaterial {
            texture: kage.clone(),
            params: Vec4::new(0.0, BLOB_DARKENING_GAIN, 0.0, 0.0),
        });
        spawn_ground_mesh(&mut commands, &mut meshes, material)
    };
    let (blob_mesh, blob) = spawn_blob();
    let (quad_mesh, quad) = spawn_blob();

    state.ready = Some(ShadowEntities {
        blob_mesh,
        blob,
        quad_mesh,
        quad,
    });
}

/// An actor whose body is drawn, whatever its model source. Model-file NPCs and monsters have no
/// [`BakedActor`], which the camera and picking own.
type DrawnActor = Or<(With<BakedActor>, With<ShadowCaster>)>;

/// The player's separately drawn actors. Under Normal the mount casts inside the player's
/// silhouette, and the rod and chair each in one of their own; under High each casts its own.
#[derive(Clone, Copy, Default)]
struct SelfAttachments {
    mount: Option<Entity>,
    rod: Option<Entity>,
    chair: Option<Entity>,
}

impl SelfAttachments {
    fn holds(self, entity: Entity) -> bool {
        [self.mount, self.rod, self.chair].contains(&Some(entity))
    }

    /// The actors drawn in the silhouette of `player` under Normal. Mounted, the player's own
    /// meshes stay out, so the silhouette is the mount's alone.
    fn in_player_silhouette(self, player: Entity) -> Vec<Entity> {
        let body = self.mount.is_none().then_some(player);
        [body, self.mount].into_iter().flatten().collect()
    }
}

/// The ridden mount, fishing rod and chair of the player, when they are drawn.
fn self_attachments(
    selves: &Query<&WorldEntity, (DrawnActor, With<IsSelf>)>,
    others: &Query<(Entity, &WorldEntity), (DrawnActor, Without<IsSelf>)>,
) -> SelfAttachments {
    let Ok(self_id) = selves.single().map(|world| world.id) else {
        return SelfAttachments::default();
    };
    let drawn = |id: u32| {
        others
            .iter()
            .find_map(|(entity, world)| (world.id == id).then_some(entity))
    };
    SelfAttachments {
        mount: drawn(kuluu_render_actors::scene::mount_actor_id(self_id)),
        rod: drawn(kuluu_render_actors::fishing_rod::rod_actor_id(self_id)),
        chair: drawn(kuluu_render_actors::chair_seat::chair_actor_id(self_id)),
    }
}

/// Whether actor `id` lays no shadow under Normal because of what it is to its owner: another
/// player's chair or rod, and any mounted rider but the player, whose silhouette is the mount's
/// (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json).
fn attached_casts_nothing(id: u32, self_id: Option<u32>, riders: &HashSet<u32>) -> bool {
    use kuluu_render_actors::{chair_seat::chair_sitter, fishing_rod::rod_angler};
    let another = |owner: u32| Some(owner) != self_id;
    chair_sitter(id).is_some_and(another)
        || rod_angler(id).is_some_and(another)
        || (another(id) && riders.contains(&id))
}

/// The zone-wide light the actors are lit by, as a unit vector toward it. Retail follows
/// that light's direction even while its colour is black, so the zone's model light is
/// used whenever the weather records supply one. An indoor zone casts straight down.
/// Zones without records fall back to the lit procedural sun, then moon.
fn toward_light(
    zone: Option<&ZoneDirectionalLighting>,
    lights: &Query<
        (&DirectionalLight, &GlobalTransform, Has<IsSun>),
        Or<(With<IsSun>, With<IsMoon>)>,
    >,
) -> Vec3 {
    if zone.is_some_and(|z| z.valid && z.indoors) {
        return Vec3::Y;
    }
    if let Some(dir) = zone
        .filter(|z| z.valid)
        .and_then(|z| z.model_dir.try_normalize())
    {
        return dir;
    }
    let lit = |want_sun: bool| {
        lights
            .iter()
            .find(|(light, _, is_sun)| *is_sun == want_sun && light.illuminance > 0.0)
            .map(|(_, transform, _)| -transform.forward().as_vec3())
    };
    lit(true).or_else(|| lit(false)).unwrap_or(Vec3::Y)
}

/// The light one actor is lit by, as a unit vector toward it. The reference takes each
/// actor's directional light from the area under its feet. An indoor area, such as a
/// building in an outdoor town, gives its fixed record light at every hour. On the
/// Leathercraft Guild upper floor that light is black and points straight down, so the
/// shadow stays under the feet. Other areas give the zone light. A record without an
/// indoor direction also casts straight down.
fn actor_toward_light(area: Option<&ffxi_dat::weather::WeatherRecord>, zone_light: Vec3) -> Vec3 {
    area.map_or(zone_light, |record| {
        kuluu_render_gfx::sun_moon::area_toward_light(record, zone_light)
    })
    .try_normalize()
    .unwrap_or(Vec3::Y)
}

/// The minutes of the Vana'diel day.
fn vana_minutes(clock: &kuluu_render_core::vana_time::VanaClock) -> u32 {
    const MINUTES_PER_HOUR: f32 = 60.0;
    (kuluu_render_gfx::sun_moon::vana_sky_from_clock(clock).hour * MINUTES_PER_HOUR) as u32
}

/// The weather record of the area under `feet`.
fn area_under(
    feet: Vec3,
    geom: &Res<MzbCollisionGeometry>,
    ground_memo: &mut GroundLightingMemo,
    weather: Option<&ZoneWeather>,
    minutes: Option<u32>,
) -> Option<ffxi_dat::weather::WeatherRecord> {
    let ground = ground_memo.lighting_at(geom, feet)?;
    weather?.sample_for_area(ground.area, minutes?)
}

/// Whether the light that lays this actor's ground shadow draws it in a real shadow map, so the
/// ground shadow yields. `lamp` is the lamp that lays it, else the sun, moon or area light does.
/// An indoor area, or an overhead area in a zone without that light, has a light that no sun or
/// moon map draws.
fn real_shadow_lays(
    casts: bool,
    lamp: Option<usize>,
    shadowed_lamps: &[usize],
    area: Option<&ffxi_dat::weather::WeatherRecord>,
    zone_overhead: bool,
    sun_map: bool,
) -> bool {
    if !casts {
        return false;
    }
    match lamp {
        Some(lamp) => shadowed_lamps.contains(&lamp),
        None => {
            sun_map
                && area.is_none_or(|record| {
                    !record.indoors && (!record.overhead_light || zone_overhead)
                })
        }
    }
}

/// An event took this drawn model's ground shadow (opcode 0xC0). The reference
/// keeps it off when the event clears the bit again, until the model is replaced.
#[derive(Component)]
struct ShadowTakenByEvent;

/// Whether the server or an event takes every ground shadow of actor `id` now: its packet bit
/// ([`kuluu_snapshot::CharFlags::no_ground_shadow`]) or event opcode 0xA5
/// (docs/ripple-shadow-river-reference-readings-implement-c399-w70-20261224.json). The shadow
/// returns when both clear, unlike under [`ShadowTakenByEvent`].
fn shadow_switched_off(snapshot: &kuluu_snapshot::SceneSnapshot, id: u32) -> bool {
    snapshot.event_actor_flags_of(id).op_a5
        || snapshot
            .entities
            .iter()
            .any(|entity| entity.id == id && entity.char_flags.no_ground_shadow)
}

/// What sizes and places one actor's shadow in this frame.
#[derive(Clone, Copy)]
struct ShadowCast {
    feet: Vec3,
    dir: Vec3,
    corners: [Vec3; 8],
    /// A rule that only blobs and quads follow leaves the actor without a shadow.
    no_blob: bool,
}

/// How the ground shadow of an actor without a silhouette is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlobShape {
    None,
    FlatQuad,
    Terrain,
}

/// The reference's order of choice
/// (docs/actor-ground-shadow-place-code-rule-implement-1462-w43-20261222.json).
/// `place_code` is the code of the collision object under the feet, set on
/// arcade and Mog House floors among others.
fn blob_shape(no_blob: bool, place_code: bool, deep: bool) -> BlobShape {
    if no_blob {
        BlobShape::None
    } else if place_code || deep {
        BlobShape::FlatQuad
    } else {
        BlobShape::Terrain
    }
}

/// The blobs and flat quads of one frame.
struct BlobLayer<'a> {
    geom: &'a Res<'a, MzbCollisionGeometry>,
    eye: Vec3,
    forward: Vec3,
    blob: ShadowMeshData,
    quad: ShadowMeshData,
}

impl BlobLayer<'_> {
    fn lay(&mut self, cast: &ShadowCast, ground_memo: &mut GroundLightingMemo) {
        let ShadowCast { feet, corners, .. } = cast;
        let span = blob_span(corners, cast.dir);
        match blob_shape(
            cast.no_blob,
            ground_memo.place_code_at(self.geom, *feet),
            takes_flat_quad(corners, self.eye, self.forward),
        ) {
            BlobShape::None => {}
            BlobShape::FlatQuad => push_flat_quad(*feet, span, &mut self.quad),
            BlobShape::Terrain => {
                let uv_of = |rel: Vec3| rel.xz() / span + Vec2::splat(0.5);
                push_terrain_triangles(self.geom, *feet, span * 0.5, uv_of, &mut self.blob);
            }
        }
    }
}

/// The world bounds of each actor's shown meshes, and the actors of which `view` drew a mesh in the
/// last frame, after the Character Models Displayed limit and the view test. Without a view every
/// actor with bounds counts as drawn.
fn actor_bounds(
    meshes: &Query<
        (Entity, &Aabb, &GlobalTransform, &InheritedVisibility),
        With<FfxiActorMeshChild>,
    >,
    parents: &Query<&ChildOf>,
    is_actor: impl Fn(Entity) -> bool,
    view: Option<&VisibleEntities>,
) -> (HashMap<Entity, (Vec3, Vec3)>, HashSet<Entity>) {
    let viewed: Option<HashSet<Entity>> = view.map(|view| {
        view.iter(TypeId::of::<Mesh3d>())
            .copied()
            .filter(|mesh| meshes.contains(*mesh))
            .collect()
    });
    let mut bounds: HashMap<Entity, (Vec3, Vec3)> = HashMap::new();
    let mut in_view = HashSet::new();
    for (mesh, aabb, transform, shown) in meshes {
        if !shown.get() {
            continue;
        }
        let Some(actor) = parents.iter_ancestors(mesh).find(|a| is_actor(*a)) else {
            continue;
        };
        if viewed.as_ref().is_none_or(|viewed| viewed.contains(&mesh)) {
            in_view.insert(actor);
        }
        let affine = transform.affine();
        let entry = bounds.entry(actor).or_insert((Vec3::MAX, Vec3::MIN));
        for corner in box_corners(aabb.min().into(), aabb.max().into()) {
            let world = affine.transform_point3(corner);
            entry.0 = entry.0.min(world);
            entry.1 = entry.1.max(world);
        }
    }
    (bounds, in_view)
}

#[allow(clippy::too_many_arguments)]
fn update_character_shadows(
    mut commands: Commands,
    (state, mut pool): (Res<CharacterShadowAssets>, ResMut<SilhouettePool>),
    (config, shadowed): (Option<Res<ConfigFieldValues>>, Option<Res<ShadowedLamps>>),
    (scene, geom, weather, clock, mut ground_memo): (
        Option<Res<kuluu_render_core::snapshot::SceneState>>,
        Option<Res<MzbCollisionGeometry>>,
        Option<Res<ZoneWeather>>,
        Option<Res<kuluu_render_core::vana_time::VanaClock>>,
        Local<GroundLightingMemo>,
    ),
    (time, mut mean_frames): (Res<Time>, Local<MeanFrameClock>),
    mut meshes: ResMut<Assets<Mesh>>,
    zone_lighting: Option<Res<ZoneDirectionalLighting>>,
    lights: Query<
        (&DirectionalLight, &GlobalTransform, Has<IsSun>),
        Or<(With<IsSun>, With<IsMoon>)>,
    >,
    eye: Query<(&GlobalTransform, Option<&VisibleEntities>, Option<&Camera>), With<ZoneViewCamera>>,
    mut actors: Query<
        (
            Entity,
            &GlobalTransform,
            &InheritedVisibility,
            Has<IsSelf>,
            Option<&RosterShadow>,
            Option<&mut ShadowLight>,
            Option<&ShadowCaster>,
            Option<&FfxiRenderRoot>,
            Option<&WorldEntity>,
            Option<&RoutineActorColour>,
            Option<&CutsceneOpacity>,
            Option<&WholeActorFade>,
            Option<&NearCameraFade>,
            Has<EventFullAlpha>,
        ),
        Or<(DrawnActor, With<RosterShadow>)>,
    >,
    actor_meshes: Query<
        (Entity, &Aabb, &GlobalTransform, &InheritedVisibility),
        With<FfxiActorMeshChild>,
    >,
    (parents, render_actors, taken, over_limit, casting_meshes): (
        Query<&ChildOf>,
        Query<&FfxiRenderActor>,
        Query<(), With<ShadowTakenByEvent>>,
        // Marked after this frame's view pass, which runs later: the shadow lags it by one frame.
        Query<(), With<BudgetCulled>>,
        Query<
            Entity,
            (
                With<FfxiActorMeshChild>,
                Without<bevy::light::NotShadowCaster>,
            ),
        >,
    ),
    self_worlds: Query<&WorldEntity, (DrawnActor, With<IsSelf>)>,
    others: Query<(Entity, &WorldEntity), (DrawnActor, Without<IsSelf>)>,
    mut visibility: Query<&mut Visibility>,
) {
    let Some(entities) = state.ready.as_ref() else {
        return;
    };
    let eye = eye.single().ok();
    let quality = RetailCharacterShadowQuality::from_values(config.as_deref());
    let off = quality == RetailCharacterShadowQuality::Off;
    let (Some(geom), Some((eye, view, camera)), false) = (geom, eye, off) else {
        set_shown(&mut visibility, entities.blob, false);
        set_shown(&mut visibility, entities.quad, false);
        pool.free_all();
        return;
    };
    let high_setting = quality == RetailCharacterShadowQuality::High;
    let own_texels = own_silhouette_texels(camera.and_then(Camera::physical_viewport_size));
    let forward = eye.forward().as_vec3();
    let eye = eye.translation();
    let ticks = mean_frames.advance(time.delta_secs() * ROUTINE_FPS);
    let zone_light = toward_light(zone_lighting.as_deref(), &lights);
    let minutes = clock.as_deref().map(vana_minutes);
    let sun_map = lights.iter().any(|(light, _, _)| light.shadow_maps_enabled);
    let zone_overhead = weather
        .as_deref()
        .and_then(|weather| weather.current)
        .is_some_and(|record| record.overhead_light);
    let casting: HashSet<Entity> = casting_meshes
        .iter()
        .filter_map(|mesh| {
            parents
                .iter_ancestors(mesh)
                .find(|actor| actors.contains(*actor))
        })
        .collect();
    let shadowed = shadowed.as_deref().map_or(&[][..], |lamps| &lamps.0[..]);

    // Only High asks what the view drew, because only a drawn actor casts a silhouette.
    let (mut bounds, in_view) = actor_bounds(
        &actor_meshes,
        &parents,
        |entity| actors.contains(entity),
        view.filter(|_| high_setting),
    );

    // Under Normal the player's mount casts inside the player's silhouette, so it does not cast
    // on its own. Mounted, the silhouette is the mount's and takes its box.
    let attachments = self_attachments(&self_worlds, &others);
    let riders: HashSet<u32> = others
        .iter()
        .filter(|(entity, _)| bounds.contains_key(entity))
        .filter_map(|(_, world)| kuluu_render_actors::scene::mount_actor_rider(world.id))
        .collect();
    let mut mount_bounds = None;
    if !high_setting {
        mount_bounds = attachments.mount.and_then(|mount| bounds.remove(&mount));
    }

    let self_id = self_worlds.single().ok().map(|world| world.id);
    let mut blobs = BlobLayer {
        geom: &geom,
        eye,
        forward,
        blob: ShadowMeshData::default(),
        quad: ShadowMeshData::default(),
    };
    let mut silhouettes: Vec<SilhouetteRequest> = Vec::new();
    for (
        entity,
        transform,
        shown,
        is_self,
        roster,
        shadow_light,
        caster,
        root,
        world_entity,
        colour,
        event_opacity,
        whole_fade,
        near_camera,
        full_alpha,
    ) in &mut actors
    {
        let model = root.map_or(entity, |root| root.0);
        let taken_by_event = taken.contains(model)
            || scene
                .as_ref()
                .zip(world_entity)
                .is_some_and(|(scene, actor)| {
                    let taken_now = scene.snapshot.event_actor_flags_of(actor.id).op_c0;
                    if taken_now {
                        commands.entity(model).try_insert(ShadowTakenByEvent);
                    }
                    taken_now
                });
        // An actor whose body draws nothing casts nothing, mesh bounds or not.
        let Some(&own_bounds) = bounds.get(&entity) else {
            continue;
        };
        let (min, max) = mount_bounds.filter(|_| is_self).unwrap_or(own_bounds);
        // The setting is not read on the character selection screen, whose roster names the one
        // actor with a silhouette.
        let high = high_setting && roster.is_none();
        let body = root.and_then(|root| render_actors.get(root.0).ok());
        let switched_off = scene
            .as_ref()
            .zip(world_entity)
            .is_some_and(|(scene, actor)| shadow_switched_off(&scene.snapshot, actor.id));
        let nothing_under_normal = world_entity
            .is_some_and(|actor| attached_casts_nothing(actor.id, self_id, &riders))
            || caster.is_some_and(|caster| caster.casts_nothing);
        if !shown.get()
            || switched_off
            // The reference asks for a body's shadow inside its draw call, which a body over the
            // Character Models Displayed limit never reaches
            // (docs/charts/config-hidden-body-shadow.md#shadow-of-a-body-over-the-model-limit).
            || over_limit.contains(entity)
            || (nothing_under_normal && !high)
            || body.is_some_and(FfxiRenderActor::body_without_motion)
        {
            continue;
        }
        let feet = transform.translation();
        if feet.y > eye.y + ABOVE_EYE_CUTOFF {
            continue;
        }
        let lamp_light = body.and_then(FfxiRenderActor::shadow_point_light);
        let area = lamp_light
            .is_none()
            .then(|| area_under(feet, &geom, &mut ground_memo, weather.as_deref(), minutes))
            .flatten();
        let light = lamp_light.unwrap_or_else(|| actor_toward_light(area.as_ref(), zone_light));
        let dir = match shadow_light {
            Some(mut s) => s.advance(light, ticks),
            None => {
                let mut s = ShadowLight::default();
                let dir = s.advance(light, f32::MAX);
                commands.entity(entity).insert(s);
                dir
            }
        };
        // Mounted, the player's silhouette is the mount's, so the mount's casting counts.
        let casts = casting.contains(&entity)
            || (is_self
                && attachments
                    .mount
                    .is_some_and(|mount| casting.contains(&mount)));
        let lamp = body.and_then(FfxiRenderActor::shadow_lamp);
        if real_shadow_lays(casts, lamp, shadowed, area.as_ref(), zone_overhead, sun_map) {
            continue;
        }
        let zone = scene
            .as_ref()
            .and_then(|scene| scene.snapshot.area_zone.or(scene.snapshot.zone_id));
        let terrain = || {
            geom.terrain_first_below(
                feet.xz(),
                feet.y + SHADOW_FLOOR_PROBE_UP,
                SHADOW_FLOOR_PROBE_REACH,
            )
        };
        // No shadow thins with the body: it is full until the body draws nothing
        // (docs/ground-shadow-readings-reference-implement-084c-w392-20261225.json). An attached
        // actor is tested by its own draw. Under Normal the player holds the mount's silhouette,
        // so a player who draws nothing takes it too.
        let event_opacity = event_opacity.filter(|_| !full_alpha);
        if body_draws_nothing(whole_fade, colour.filter(|_| !full_alpha), event_opacity)
            || near_camera.is_some_and(|near| near.0 <= 0.0)
            || floor_casts_no_shadow(zone, terrain)
        {
            continue;
        }
        // The own rod and chair are separate actors with a silhouette each.
        let is_own_prop = [attachments.rod, attachments.chair].contains(&Some(entity));
        let own = is_self || attachments.holds(entity);
        if high && !own && !in_view.contains(&entity) {
            continue;
        }
        let drawn = box_corners(min, max);
        let named = is_self || is_own_prop || roster == Some(&RosterShadow::Silhouette);
        let corners = if named {
            drawn
        } else {
            let status = body.map_or(0, FfxiRenderActor::server_status);
            caster
                .and_then(|caster| caster.corners(status))
                .map_or(drawn, |corners| {
                    corners.map(|corner| transform.transform_point(corner))
                })
        };
        let cast = ShadowCast {
            feet,
            dir,
            corners,
            no_blob: taken_by_event || nothing_under_normal,
        };
        if !(named || high) {
            blobs.lay(&cast, &mut ground_memo);
            continue;
        }
        let reach = if high {
            SilhouetteReach::FeetCells
        } else {
            SilhouetteReach::Frame
        };
        if let Some(frame) = SilhouetteFrame::lay(&geom, feet, dir, &corners, reach) {
            silhouettes.push(SilhouetteRequest {
                holder: entity,
                members: if is_self && !high {
                    attachments.in_player_silhouette(entity)
                } else {
                    vec![entity]
                },
                own,
                distance: feet.distance(eye),
                frame: if own {
                    frame.with_texels(own_texels)
                } else {
                    frame
                },
                fallback: cast,
            });
        }
    }
    for cast in pool.hold(silhouettes) {
        blobs.lay(&cast, &mut ground_memo);
    }

    let BlobLayer { blob, quad, .. } = blobs;
    let blob_shown = write_shown_once(blob, &mut meshes, &entities.blob_mesh);
    let quad_shown = write_shown_once(quad, &mut meshes, &entities.quad_mesh);
    set_shown(&mut visibility, entities.blob, blob_shown);
    set_shown(&mut visibility, entities.quad, quad_shown);
}

/// Hands each actor's shadow light to its skin record, where the highlight of a reflecting part
/// follows it. An actor that this frame's shadow pass skipped, or every actor with Shadows off,
/// has no fresh eased direction and takes the light it would ease toward.
///
/// The reference reads one direction for both. That it keeps the highlight's light with Shadows
/// off is assumed, not observed.
fn light_actor_highlights(
    registry: Option<ResMut<FfxiSkinRegistry>>,
    zone_lighting: Option<Res<ZoneDirectionalLighting>>,
    lights: Query<
        (&DirectionalLight, &GlobalTransform, Has<IsSun>),
        Or<(With<IsSun>, With<IsMoon>)>,
    >,
    (geom, weather, clock, mut ground_memo): (
        Option<Res<MzbCollisionGeometry>>,
        Option<Res<ZoneWeather>>,
        Option<Res<kuluu_render_core::vana_time::VanaClock>>,
        Local<GroundLightingMemo>,
    ),
    actors: Query<(&FfxiRenderRoot, &GlobalTransform, Option<Ref<ShadowLight>>)>,
    bodies: Query<(&FfxiSkinSlot, Option<&FfxiRenderActor>)>,
) {
    let Some(mut registry) = registry else {
        return;
    };
    let zone_light = toward_light(zone_lighting.as_deref(), &lights);
    let minutes = clock.as_deref().map(vana_minutes);
    for (root, transform, shadow_light) in &actors {
        let Ok((slot, body)) = bodies.get(root.0) else {
            continue;
        };
        let eased = shadow_light
            .filter(|light| light.is_changed())
            .map(|light| light.direction());
        let direction = highlight_direction(eased, || {
            body.and_then(FfxiRenderActor::shadow_point_light)
                .unwrap_or_else(|| {
                    let area = geom.as_ref().and_then(|geom| {
                        area_under(
                            transform.translation(),
                            geom,
                            &mut ground_memo,
                            weather.as_deref(),
                            minutes,
                        )
                    });
                    actor_toward_light(area.as_ref(), zone_light)
                })
        });
        registry.set_skin_shadow_light(slot.0, direction);
    }
}

/// The direction is never exactly vertical, as [`ShadowLight::advance`] keeps it. The shader
/// needs that to make the axes of the light.
fn highlight_direction(eased: Option<Vec3>, toward_light: impl FnOnce() -> Vec3) -> Vec3 {
    eased.unwrap_or_else(|| ShadowLight::default().advance(toward_light(), f32::MAX))
}

fn set_shown(visibility: &mut Query<&mut Visibility>, entity: Entity, shown: bool) {
    if let Ok(mut v) = visibility.get_mut(entity) {
        v.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use super::silhouette_pool::{
        SilhouetteCaster, SilhouetteDraw, SILHOUETTE_DISTANCE_PER_MSS, SILHOUETTE_SLOT_LIMIT,
    };
    use super::*;
    use bevy::camera::visibility::RenderLayers;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::mesh::MeshTag;
    use kuluu_render_actors::actor_visibility::ActorVisibility;
    use kuluu_render_gfx::skinned_ffxi_material::FfxiSkinnedMaterial;

    /// The reference's blob does not thin with the body
    /// (docs/ground-shadow-readings-reference-implement-084c-w392-20261225.json), for a death
    /// routine's colour as for any other. Alpha byte 102 is 0.8, 51 is 0.4, and 1 is the last
    /// that draws.
    #[test]
    fn a_routine_colour_keeps_another_actors_shadow_full_until_the_body_is_gone() {
        for set_while_dead in [false, true] {
            for alpha in [128, 102, 51, 1, 0] {
                let (mut world, quad) = flat_quad_world();
                let actor = drawn_actor_in_the_quad(&mut world);
                world.entity_mut(actor).insert(RoutineActorColour::starting(
                    [128.0; 4],
                    [128, 128, 128, alpha],
                    0,
                    set_while_dead,
                ));
                world.run_system_once(update_character_shadows).unwrap();
                let case = format!("alpha {alpha} dead {set_while_dead}");
                if alpha == 0 {
                    assert_eq!(
                        world.get::<Visibility>(quad),
                        Some(&Visibility::Hidden),
                        "{case}"
                    );
                    continue;
                }
                assert_eq!(
                    world.get::<Visibility>(quad),
                    Some(&Visibility::Inherited),
                    "{case}"
                );
                assert_eq!(flat_quad_grays(&world), [96.0 / 255.0; 6], "{case}");
            }
        }
    }

    /// Another player in `/sitchair` lays one patch, the same as standing
    /// (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json,
    /// "another player in /sitchair").
    #[test]
    fn another_players_chair_lays_no_shadow() {
        use kuluu_render_actors::chair_seat::chair_actor_id;
        let (mut world, quad) = flat_quad_world();
        let player = pc_in_the_quad(&mut world, SELF_ID);
        world.entity_mut(player).insert(IsSelf);
        pc_in_the_quad(&mut world, OTHER_ID);
        pc_in_the_quad(&mut world, chair_actor_id(OTHER_ID));
        world.run_system_once(update_character_shadows).unwrap();
        assert_eq!(world.get::<Visibility>(quad), Some(&Visibility::Inherited));
        assert_eq!(flat_quad_grays(&world).len(), QUAD_VERTICES);
    }

    /// Another player's rod lays nothing and a mounted rider lays nothing under the mount's
    /// blob (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json,
    /// "another player with a fishing rod drawn" and "another player mounted on a chocobo").
    #[test]
    fn another_players_rod_and_mounted_rider_lay_nothing_under_normal() {
        for attached in [
            kuluu_render_actors::fishing_rod::rod_actor_id(OTHER_ID),
            kuluu_render_actors::scene::mount_actor_id(OTHER_ID),
        ] {
            let (mut world, quad) = flat_quad_world();
            let player = pc_in_the_quad(&mut world, SELF_ID);
            world.entity_mut(player).insert(IsSelf);
            pc_in_the_quad(&mut world, OTHER_ID);
            pc_in_the_quad(&mut world, attached);
            world.run_system_once(update_character_shadows).unwrap();
            assert_eq!(world.get::<Visibility>(quad), Some(&Visibility::Inherited));
            assert_eq!(
                flat_quad_grays(&world).len(),
                QUAD_VERTICES,
                "attached {attached:#x}"
            );
        }
    }

    /// Under High an owner and its attached model each lay a silhouette. The mount is read
    /// (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json, "another
    /// player mounted, High"); the rod and chair come from the static record
    /// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json, `under_high`).
    #[test]
    fn under_high_an_owner_and_its_attached_model_each_lay_a_silhouette() {
        for owner in [SELF_ID, OTHER_ID] {
            for attached in [
                kuluu_render_actors::chair_seat::chair_actor_id(owner),
                kuluu_render_actors::fishing_rod::rod_actor_id(owner),
                kuluu_render_actors::scene::mount_actor_id(owner),
            ] {
                let mut world = floor_world(SHADOWS_HIGH);
                let player = actor_at_origin(&mut world, SELF_ID, 1.0).0;
                world.entity_mut(player).insert(IsSelf);
                let mut casters = HashSet::from([player]);
                if owner != SELF_ID {
                    casters.insert(actor_at_origin(&mut world, owner, 1.0).0);
                }
                casters.insert(actor_at_origin(&mut world, attached, 0.5).0);
                run_ground_shadows(&mut world);
                assert_eq!(live_silhouettes(&world), casters, "attached {attached:#x}");
                assert_eq!(blob_and_quad(&world), [Visibility::Hidden; 2]);
            }
        }
    }

    /// The player's chair darkens the ground in a draw of its own, so the overlap with the
    /// player's silhouette is darkened twice, under Normal and High
    /// (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json,
    /// "own player in /sitchair" and "own player in /sitchair, High").
    #[test]
    fn the_players_chair_lays_a_silhouette_in_a_draw_of_its_own() {
        use kuluu_render_actors::chair_seat::chair_actor_id;
        for setting in [SHADOWS_NORMAL, SHADOWS_HIGH] {
            let mut world = floor_world(setting);
            let player = actor_at_origin(&mut world, SELF_ID, 1.0).0;
            world.entity_mut(player).insert(IsSelf);
            let chair = actor_at_origin(&mut world, chair_actor_id(SELF_ID), 0.5).0;
            run_ground_shadows(&mut world);

            assert_eq!(blob_and_quad(&world), [Visibility::Hidden; 2]);
            assert_eq!(live_silhouettes(&world), HashSet::from([player, chair]));
            assert!(
                silhouette_extent(&world, chair) < silhouette_extent(&world, player),
                "the chair is framed by its own box"
            );
        }
    }

    /// The player's chair draws on a silhouette layer apart from the player's, and another
    /// player's chair on neither
    /// (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json,
    /// "own player in /sitchair").
    #[test]
    fn the_players_chair_draws_on_a_layer_of_its_own() {
        use kuluu_render_actors::chair_seat::chair_actor_id;
        let mut world = floor_world(SHADOWS_NORMAL);
        let (player, player_mesh) = actor_at_origin(&mut world, SELF_ID, 1.0);
        world.entity_mut(player).insert(IsSelf);
        let (chair, chair_mesh) = actor_at_origin(&mut world, chair_actor_id(SELF_ID), 1.0);
        let other_chair_mesh = actor_at_origin(&mut world, chair_actor_id(OTHER_ID), 1.0).1;
        run_ground_shadows(&mut world);
        let player_layers = silhouette_layers(&world, player);
        let chair_layers = silhouette_layers(&world, chair);
        assert!(!player_layers.intersects(&chair_layers));
        assert!(on(&world, player_mesh, &player_layers));
        assert!(!on(&world, player_mesh, &chair_layers));
        assert!(on(&world, chair_mesh, &chair_layers));
        assert!(!on(&world, chair_mesh, &player_layers));
        for mesh in [player_mesh, chair_mesh] {
            assert_eq!(world.get::<RenderLayers>(mesh), None, "still in the world");
            assert!(!on(&world, mesh, &RenderLayers::layer(0)));
            let caster = caster_of(&world, mesh).expect("a capture draw");
            let material = world
                .get::<MeshMaterial3d<FfxiSkinnedMaterial>>(caster)
                .expect("capture material");
            assert!(world
                .resource::<Assets<FfxiSkinnedMaterial>>()
                .get(&material.0)
                .is_some_and(|material| material.silhouette_caster));
        }
        assert_eq!(world.get::<RenderLayers>(other_chair_mesh), None);
        assert_eq!(caster_of(&world, other_chair_mesh), None);
    }

    /// The mounted player's silhouette is the mount's alone under Normal, framed by the mount's
    /// box. Under High the rider and the mount each have one
    /// (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json,
    /// "own chocobo, low sun, overhead camera" and "own chocobo, low sun, High").
    #[test]
    fn the_mounted_player_is_framed_by_the_mount_alone_under_normal() {
        // A rider box wider than the mount box, so the frame tells which box it took.
        const RIDER_HALF: f32 = 3.0;
        const MOUNT_HALF: f32 = 1.0;
        let mounted = |setting: u16| {
            let mut world = floor_world(setting);
            let player = actor_at_origin(&mut world, SELF_ID, RIDER_HALF).0;
            world.entity_mut(player).insert(IsSelf);
            let id = kuluu_render_actors::scene::mount_actor_id(SELF_ID);
            let mount = actor_at_origin(&mut world, id, MOUNT_HALF).0;
            run_ground_shadows(&mut world);
            (world, player, mount)
        };
        // The light is overhead, so the extent is near the box's width.
        let framed_by = |world: &World, holder: Entity, half: f32| {
            let extent = silhouette_extent(world, holder);
            assert!((extent / (2.0 * half) - 1.0).abs() < 0.05, "{extent}");
        };

        let (world, player, _) = mounted(SHADOWS_NORMAL);
        assert_eq!(live_silhouettes(&world), HashSet::from([player]));
        framed_by(&world, player, MOUNT_HALF);

        let (world, player, mount) = mounted(SHADOWS_HIGH);
        assert_eq!(live_silhouettes(&world), HashSet::from([player, mount]));
        framed_by(&world, player, RIDER_HALF);
        framed_by(&world, mount, MOUNT_HALF);
    }

    /// Config Shadows High
    /// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json, `high_distance`), and
    /// back to Normal, where one mob is near enough for a blob and two take the quad.
    #[test]
    fn high_gives_every_actor_a_silhouette_at_any_distance_and_normal_takes_it_back() {
        let mut world = floor_world(SHADOWS_HIGH);
        let (player, player_mesh) = actor_at_origin(&mut world, SELF_ID, 1.0);
        world.entity_mut(player).insert(IsSelf);
        let mobs = [5.0, 25.0, 45.0].map(|z| mob_ahead(&mut world, z));
        run_ground_shadows(&mut world);
        let mut casters = HashSet::from([player]);
        casters.extend(mobs.map(|(mob, _)| mob));
        assert_eq!(live_silhouettes(&world), casters);
        assert_eq!(blob_and_quad(&world), [Visibility::Hidden; 2]);
        for (mob, mesh) in mobs {
            assert!(on(&world, mesh, &silhouette_layers(&world, mob)));
        }

        set_shadows(&mut world, SHADOWS_NORMAL);
        run_ground_shadows(&mut world);
        assert_eq!(live_silhouettes(&world), HashSet::from([player]));
        assert_eq!(active_cameras(&world), 1);
        assert!(on(&world, player_mesh, &silhouette_layers(&world, player)));
        for (_, mesh) in mobs {
            assert_eq!(world.get::<RenderLayers>(mesh), None);
            assert_eq!(caster_of(&world, mesh), None);
        }
        assert_eq!(blob_and_quad(&world), [Visibility::Inherited; 2]);
        assert_eq!(flat_quad_grays(&world).len(), 2 * QUAD_VERTICES);
    }

    /// High skips opcode 0xC0 and the one-triangle rule, and keeps opcode 0xA5
    /// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json,
    /// `rules_skipped_by_high` and `none_for_any_setting`).
    #[test]
    fn high_skips_the_blob_rules_and_keeps_the_no_shadow_flag() {
        use kuluu_snapshot::{EventActorFlags, SceneSnapshot};
        for (op_c0, op_a5, casts_nothing, silhouettes) in [
            (true, false, false, 1),
            (false, false, true, 1),
            (false, true, false, 0),
        ] {
            let mut world = floor_world(SHADOWS_HIGH);
            let mob = mob_ahead(&mut world, 5.0).0;
            world.get_mut::<ShadowCaster>(mob).unwrap().casts_nothing = casts_nothing;
            world.insert_resource(kuluu_render_core::snapshot::SceneState {
                snapshot: SceneSnapshot {
                    event_actor_flags: vec![EventActorFlags {
                        id: OTHER_ID,
                        op_a5,
                        op_c0,
                        ..EventActorFlags::default()
                    }],
                    ..SceneSnapshot::default()
                },
                ..default()
            });
            run_ground_shadows(&mut world);
            let case = format!("c0 {op_c0} a5 {op_a5} one triangle {casts_nothing}");
            assert_eq!(live_silhouettes(&world).len(), silhouettes, "{case}");
            assert_eq!(blob_and_quad(&world), [Visibility::Hidden; 2], "{case}");
        }
    }

    #[test]
    fn a_despawned_actor_frees_its_slot_for_the_next() {
        let mut world = floor_world(SHADOWS_HIGH);
        let first = mob_ahead(&mut world, 5.0).0;
        let second = mob_ahead(&mut world, 8.0).0;
        run_ground_shadows(&mut world);
        let camera = silhouette_of(&world, first).camera;

        world.entity_mut(first).despawn();
        run_ground_shadows(&mut world);
        assert_eq!(live_silhouettes(&world), HashSet::from([second]));
        assert!(!world.get::<Camera>(camera).unwrap().is_active);

        let (third, mesh) = mob_ahead(&mut world, 6.0);
        run_ground_shadows(&mut world);
        assert_eq!(silhouette_of(&world, third).camera, camera);
        assert_eq!(active_cameras(&world), 2);
        assert!(on(&world, mesh, &silhouette_layers(&world, third)));
        let view = world.get::<Transform>(camera).unwrap();
        assert_eq!(
            world.get::<GlobalTransform>(camera),
            Some(&GlobalTransform::from(*view)),
            "the camera is in place before the frame is drawn"
        );
    }

    /// A zone change takes the ground away before the actors, and a logout takes the actors.
    #[test]
    fn zone_change_logout_and_off_stop_every_silhouette_camera() {
        let zone_change: fn(&mut World, Entity) = |world, _| {
            world.remove_resource::<MzbCollisionGeometry>();
        };
        let logout: fn(&mut World, Entity) = |world, mob| {
            world.entity_mut(mob).despawn();
        };
        let off: fn(&mut World, Entity) = |world, _| set_shadows(world, SHADOWS_OFF);
        for end in [zone_change, logout, off] {
            let mut world = floor_world(SHADOWS_HIGH);
            let mob = mob_ahead(&mut world, 5.0).0;
            run_ground_shadows(&mut world);
            assert_eq!(active_cameras(&world), 1);
            end(&mut world, mob);
            run_ground_shadows(&mut world);
            assert_eq!(active_cameras(&world), 0);
            assert!(live_silhouettes(&world).is_empty());
            let layered = world
                .query_filtered::<(), (With<SilhouetteCaster>,)>()
                .iter(&world)
                .count();
            assert_eq!(layered, 0);
            let parts = world
                .query_filtered::<(), (With<FfxiActorMeshChild>, With<RenderLayers>)>()
                .iter(&world)
                .count();
            assert_eq!(parts, 0);
        }
    }

    /// The reference casts only from the actors it draws, so the camera of an actor out of the
    /// view does not run. The player and its attached models are exempt.
    #[test]
    fn under_high_a_body_that_the_view_left_out_casts_nothing() {
        let mut world = floor_world(SHADOWS_HIGH);
        let player = actor_at_origin(&mut world, SELF_ID, 1.0).0;
        world.entity_mut(player).insert(IsSelf);
        let (seen, seen_mesh) = mob_ahead(&mut world, 5.0);
        mob_ahead(&mut world, 8.0);
        let mut view = VisibleEntities::default();
        view.push(seen_mesh, TypeId::of::<Mesh3d>());
        let eye = world
            .query_filtered::<Entity, With<ZoneViewCamera>>()
            .single(&world)
            .unwrap();
        world.entity_mut(eye).insert(view);
        run_ground_shadows(&mut world);
        assert_eq!(live_silhouettes(&world), HashSet::from([player, seen]));
        assert_eq!(blob_and_quad(&world), [Visibility::Hidden; 2]);
    }

    /// The reference has no such limit. An actor past it keeps what it casts under Normal.
    #[test]
    fn past_the_slot_limit_the_farthest_actors_keep_blob_and_quad() {
        let mut world = floor_world(SHADOWS_HIGH);
        let far = mob_ahead(&mut world, 45.0).0;
        for _ in 0..SILHOUETTE_SLOT_LIMIT {
            mob_ahead(&mut world, 5.0);
        }
        run_ground_shadows(&mut world);
        assert_eq!(active_cameras(&world), SILHOUETTE_SLOT_LIMIT);
        assert!(!live_silhouettes(&world).contains(&far));
        assert_eq!(
            blob_and_quad(&world),
            [Visibility::Hidden, Visibility::Inherited]
        );
        assert_eq!(flat_quad_grays(&world).len(), QUAD_VERTICES);
    }

    #[test]
    fn a_body_over_the_model_limit_lays_no_shadow() {
        for setting in [SHADOWS_NORMAL, SHADOWS_HIGH] {
            let mut world = floor_world(setting);
            let (hidden, _) = mob_ahead(&mut world, 5.0);
            world.entity_mut(hidden).insert(BudgetCulled);
            run_ground_shadows(&mut world);
            assert_eq!(live_silhouettes(&world), HashSet::new(), "{setting}");
            assert_eq!(blob_and_quad(&world), [Visibility::Hidden; 2], "{setting}");

            world.entity_mut(hidden).remove::<BudgetCulled>();
            run_ground_shadows(&mut world);
            let cast = !live_silhouettes(&world).is_empty()
                || blob_and_quad(&world).contains(&Visibility::Inherited);
            assert!(cast, "{setting}");
        }
    }

    const SELF_ID: u32 = 7;
    const OTHER_ID: u32 = 8;
    const SHADOWS_HIGH: u16 = 0;
    const SHADOWS_NORMAL: u16 = 1;
    const SHADOWS_OFF: u16 = 2;
    const QUAD_VERTICES: usize = 6;

    fn set_shadows(world: &mut World, setting: u16) {
        let mut values = ConfigFieldValues::default();
        values.set(SHADOW_QUALITY_KEY, setting);
        world.insert_resource(values);
    }

    /// The shadow systems of one frame, in their order.
    fn run_ground_shadows(world: &mut World) {
        world.run_system_once(update_character_shadows).unwrap();
        world.run_system_once(spawn_silhouette_slots).unwrap();
        world.run_system_once(draw_silhouette_slots).unwrap();
        world.run_system_once(place_silhouette_casters).unwrap();
    }

    /// The actors whose silhouettes show. A ground mesh shows only while its camera runs, and a
    /// free slot shows nothing.
    fn live_silhouettes(world: &World) -> HashSet<Entity> {
        let slots = &world.resource::<SilhouettePool>().slots;
        slots
            .iter()
            .filter(|slot| {
                let draw = slot.draw.as_ref().expect("a drawn slot");
                let running = world.get::<Camera>(draw.camera).unwrap().is_active;
                let shown = world.get::<Visibility>(draw.entity) == Some(&Visibility::Inherited);
                assert_eq!(running, shown);
                assert_eq!(slot.holder.is_some(), shown);
                shown
            })
            .filter_map(|slot| slot.holder)
            .collect()
    }

    fn active_cameras(world: &World) -> usize {
        let slots = &world.resource::<SilhouettePool>().slots;
        slots
            .iter()
            .filter_map(|slot| slot.draw.as_ref())
            .filter(|draw| world.get::<Camera>(draw.camera).unwrap().is_active)
            .count()
    }

    fn silhouette_of(world: &World, holder: Entity) -> &SilhouetteDraw {
        let slots = &world.resource::<SilhouettePool>().slots;
        slots
            .iter()
            .find(|slot| slot.holder == Some(holder))
            .and_then(|slot| slot.draw.as_ref())
            .expect("a silhouette slot")
    }

    /// The `mss` that frames the silhouette of an actor at the origin.
    fn silhouette_extent(world: &World, holder: Entity) -> f32 {
        let camera = silhouette_of(world, holder).camera;
        let at = world.get::<Transform>(camera).unwrap().translation;
        at.length() / SILHOUETTE_DISTANCE_PER_MSS
    }

    fn silhouette_layers(world: &World, holder: Entity) -> RenderLayers {
        let camera = silhouette_of(world, holder).camera;
        world.get::<RenderLayers>(camera).unwrap().clone()
    }

    /// The capture draw of an actor mesh part, when it has one.
    fn caster_of(world: &World, part: Entity) -> Option<Entity> {
        world
            .get::<Children>(part)
            .into_iter()
            .flatten()
            .copied()
            .find(|child| world.get::<SilhouetteCaster>(*child).is_some())
    }

    /// Whether the capture draw of `part` is on `layers`.
    fn on(world: &World, part: Entity, layers: &RenderLayers) -> bool {
        caster_of(world, part)
            .and_then(|caster| world.get::<RenderLayers>(caster))
            .is_some_and(|own| own.intersects(layers))
    }

    fn blob_and_quad(world: &World) -> [Visibility; 2] {
        let entities = world.resource::<CharacterShadowAssets>().ready.as_ref();
        let entities = entities.expect("entities");
        [entities.blob, entities.quad].map(|entity| *world.get::<Visibility>(entity).unwrap())
    }

    fn world_pc(id: u32) -> WorldEntity {
        WorldEntity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Pc,
        }
    }

    /// [`drawn_actor_in_the_quad`] with a world id.
    fn pc_in_the_quad(world: &mut World, id: u32) -> Entity {
        let actor = drawn_actor_in_the_quad(world);
        world.entity_mut(actor).insert(world_pc(id));
        actor
    }

    /// A drawn actor and its mesh, feet at the origin, with a cube of half side `half`.
    fn actor_at_origin(world: &mut World, id: u32, half: f32) -> (Entity, Entity) {
        actor_at(world, id, Vec3::ZERO, half)
    }

    /// A drawn actor and its mesh on the floor, `distance` yalms in front of the eye.
    fn mob_ahead(world: &mut World, distance: f32) -> (Entity, Entity) {
        actor_at(world, OTHER_ID, Vec3::NEG_Z * distance, 1.0)
    }

    fn actor_at(world: &mut World, id: u32, feet: Vec3, half: f32) -> (Entity, Entity) {
        let at = GlobalTransform::from_translation(feet);
        let actor = world
            .spawn((
                ShadowCaster::default(),
                world_pc(id),
                at,
                InheritedVisibility::VISIBLE,
            ))
            .id();
        let mesh = world
            .spawn((
                Mesh3d(Handle::default()),
                MeshTag::new(0),
                FfxiActorMeshChild,
                Aabb::from_min_max(Vec3::splat(-half), Vec3::splat(half)),
                at,
                InheritedVisibility::VISIBLE,
                ChildOf(actor),
            ))
            .id();
        (actor, mesh)
    }

    /// [`flat_quad_world`] on a level floor at height 0, with a Config Shadows value.
    fn floor_world(setting: u16) -> World {
        /// Collision cells from the origin to each edge of the floor.
        const HALF_CELLS: i32 = 8;
        let mut world = flat_quad_world().0;
        set_shadows(&mut world, setting);
        let mut block = kuluu_render_gfx::dat_mzb::MzbCollisionBlock::default();
        for cx in -HALF_CELLS..HALF_CELLS {
            for cz in -HALF_CELLS..HALF_CELLS {
                let at = |dx: i32, dz: i32| {
                    Vec3::new((cx + dx) as f32, 0.0, (cz + dz) as f32)
                        * kuluu_render_gfx::dat_mzb::MZB_GRID_CELL
                };
                for corners in [
                    [at(0, 0), at(0, 1), at(1, 0)],
                    [at(1, 0), at(0, 1), at(1, 1)],
                ] {
                    let triangle = block.tri_normals.len() as u32;
                    for corner in corners {
                        block.indices.push(block.positions.len() as u32);
                        block.positions.push(corner);
                    }
                    block.tri_normals.push(Vec3::Y);
                    block.cell_index.entry((cx, cz)).or_default().push(triangle);
                }
            }
        }
        world.insert_resource(MzbCollisionGeometry::from_block(block));
        world
    }

    /// An actor of [`flat_quad_world`] deep enough to take the flat quad.
    fn drawn_actor_in_the_quad(world: &mut World) -> Entity {
        let at = Transform::from_xyz(0.0, -2.0, -FLAT_QUAD_DEPTH * 2.0);
        let actor = world
            .spawn((
                ShadowCaster::default(),
                GlobalTransform::from(at),
                InheritedVisibility::VISIBLE,
            ))
            .id();
        world.spawn((
            Mesh3d(Handle::default()),
            MeshTag::new(0),
            FfxiActorMeshChild,
            Aabb::from_min_max(Vec3::splat(-1.0), Vec3::splat(1.0)),
            GlobalTransform::from(at),
            InheritedVisibility::VISIBLE,
            ChildOf(actor),
        ));
        actor
    }

    /// The vertex grays of the flat quad mesh of [`flat_quad_world`].
    fn flat_quad_grays(world: &World) -> Vec<f32> {
        let entities = world.resource::<CharacterShadowAssets>().ready.as_ref();
        let mesh = world
            .resource::<Assets<Mesh>>()
            .get(&entities.expect("entities").quad_mesh)
            .expect("quad mesh");
        match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) => {
                colors.iter().map(|color| color[0]).collect()
            }
            other => panic!("unexpected colours: {other:?}"),
        }
    }

    /// A ground shadow is requested only by a body draw, which the reference skips at actor
    /// colour alpha 0 (docs/charts/config-hidden-body-shadow.md). Under Normal the player casts
    /// a silhouette and the other actor a blob.
    #[test]
    fn a_body_at_alpha_zero_lays_no_blob_and_no_silhouette() {
        use kuluu_render_actors::actor_arrival::{WholeActorFadeKind, CORPSE_FADE_SECS};
        const LONG_PAST: f32 = CORPSE_FADE_SECS * 10.0;
        fn fade(kind: WholeActorFadeKind, elapsed: f32) -> WholeActorFade {
            WholeActorFade {
                elapsed,
                actor_root: Entity::PLACEHOLDER,
                kind,
            }
        }
        fn routine(alpha: u8) -> RoutineActorColour {
            RoutineActorColour::starting([128.0; 4], [128, 128, 128, alpha], 0, false)
        }
        type Apply = fn(&mut EntityWorldMut);
        let hidden: [Apply; 6] = [
            |actor| {
                actor.insert(NearCameraFade(0.0));
            },
            |actor| {
                actor.insert(CutsceneOpacity(0.0));
            },
            |actor| {
                actor.insert(routine(0));
            },
            |actor| {
                actor.insert(fade(WholeActorFadeKind::Withheld, 0.0));
            },
            |actor| {
                actor.insert(fade(WholeActorFadeKind::Departure, LONG_PAST));
            },
            |actor| {
                actor.insert(fade(
                    WholeActorFadeKind::Dismissal { frames: 30 },
                    LONG_PAST,
                ));
            },
        ];
        let drawn: [Apply; 7] = [
            |actor| {
                actor.insert((CutsceneOpacity(0.0), EventFullAlpha));
            },
            |actor| {
                actor.insert((routine(0), EventFullAlpha));
            },
            |actor| {
                actor.insert(NearCameraFade(0.1));
            },
            |actor| {
                actor.insert(CutsceneOpacity(0.375));
            },
            |actor| {
                actor.insert(routine(1));
            },
            |actor| {
                actor.insert(fade(WholeActorFadeKind::Arrival, 0.0));
            },
            |actor| {
                actor.insert(fade(WholeActorFadeKind::Departure, CORPSE_FADE_SECS * 0.5));
            },
        ];
        for setting in [SHADOWS_NORMAL, SHADOWS_HIGH] {
            let mut world = floor_world(setting);
            let player = actor_at_origin(&mut world, SELF_ID, 1.0).0;
            world.entity_mut(player).insert(IsSelf);
            let mob = mob_ahead(&mut world, 5.0).0;
            run_ground_shadows(&mut world);
            let full = (live_silhouettes(&world), blob_and_quad(&world));
            assert!(full.0.contains(&player), "{setting}");
            assert!(
                full.0.contains(&mob) || full.1.contains(&Visibility::Inherited),
                "{setting}"
            );

            for (states, casts) in [(&hidden[..], false), (&drawn[..], true)] {
                for (case, apply) in states.iter().enumerate() {
                    for actor in [player, mob] {
                        apply(&mut world.entity_mut(actor));
                    }
                    run_ground_shadows(&mut world);
                    let laid = (live_silhouettes(&world), blob_and_quad(&world));
                    let case = format!("setting {setting} casts {casts} case {case}");
                    if casts {
                        assert_eq!(laid, full, "{case}");
                    } else {
                        assert_eq!(laid, (HashSet::new(), [Visibility::Hidden; 2]), "{case}");
                    }
                    for actor in [player, mob] {
                        world.entity_mut(actor).remove::<(
                            CutsceneOpacity,
                            RoutineActorColour,
                            WholeActorFade,
                            NearCameraFade,
                            EventFullAlpha,
                        )>();
                    }
                }
            }
        }
    }

    /// Each attached actor has a body draw of its own, so under High it keeps its silhouette
    /// while it draws. Under Normal the mount casts in the player's silhouette and goes with it.
    #[test]
    fn an_attached_actor_casts_by_its_own_draw_while_the_owner_draws_nothing() {
        use kuluu_render_actors::chair_seat::chair_actor_id;
        let hidden_owner = |setting: u16, attached: u32| {
            let mut world = floor_world(setting);
            let player = actor_at_origin(&mut world, SELF_ID, 1.0).0;
            world
                .entity_mut(player)
                .insert((IsSelf, CutsceneOpacity(0.0)));
            let attached = actor_at_origin(&mut world, attached, 0.5).0;
            run_ground_shadows(&mut world);
            (live_silhouettes(&world), attached)
        };

        let (live, chair) = hidden_owner(SHADOWS_HIGH, chair_actor_id(SELF_ID));
        assert_eq!(live, HashSet::from([chair]));

        let mount_id = kuluu_render_actors::scene::mount_actor_id(SELF_ID);
        let (live, mount) = hidden_owner(SHADOWS_HIGH, mount_id);
        assert_eq!(live, HashSet::from([mount]));
        let (live, _) = hidden_owner(SHADOWS_NORMAL, mount_id);
        assert_eq!(live, HashSet::new());
    }

    #[test]
    fn a_water_floor_in_al_taieu_takes_the_shadow() {
        let none = |zone, terrain| floor_casts_no_shadow(zone, || terrain);
        assert!(none(Some(AL_TAIEU_ZONE), Some(TerrainType::ShallowWater)));
        assert!(none(Some(AL_TAIEU_ZONE), Some(TerrainType::DeepWater)));
        assert!(!none(Some(AL_TAIEU_ZONE), Some(TerrainType::Stone)));
        assert!(!none(Some(AL_TAIEU_ZONE), None));
        assert!(!none(Some(100), Some(TerrainType::ShallowWater)));
    }

    #[test]
    fn an_unchanged_shadow_is_not_written_again() {
        #[derive(Resource)]
        struct Target(Handle<Mesh>, f32);
        let mut world = World::new();
        world.init_resource::<Assets<Mesh>>();
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        let handle = world.resource_mut::<Assets<Mesh>>().add(mesh);
        world.insert_resource(Target(handle, 0.5));
        let write = |world: &mut World| {
            world
                .run_system_once(|mut meshes: ResMut<Assets<Mesh>>, target: Res<Target>| {
                    let mut data = ShadowMeshData::default();
                    for corner in [Vec3::ZERO, Vec3::X, Vec3::Z] {
                        data.push(corner, Vec2::ZERO, target.1);
                    }
                    write_shown_once(data, &mut meshes, &target.0)
                })
                .unwrap()
        };
        let changed = |world: &World| world.resource_ref::<Assets<Mesh>>().last_changed();

        assert!(write(&mut world));
        let first = changed(&world);
        assert!(write(&mut world));
        assert_eq!(
            changed(&world),
            first,
            "an equal shadow leaves the meshes unmarked"
        );

        world.resource_mut::<Target>().1 = 0.25;
        assert!(write(&mut world));
        assert_ne!(changed(&world), first, "a changed shadow is written");
    }

    #[test]
    fn a_body_that_draws_nothing_casts_no_shadow() {
        use kuluu_render_actors::ffxi_actor_render::{
            motionless_render_actor_for_test, render_actor_for_test,
        };
        for (motionless, expected) in [(false, Visibility::Inherited), (true, Visibility::Hidden)] {
            let (mut world, quad) = flat_quad_world();
            let skeleton = ffxi_dat::skel::Skeleton {
                id: ffxi_dat::datid::DatId::from_str("test"),
                joints: Vec::new(),
                references: Vec::new(),
                bounding_boxes: Vec::new(),
                look_at_limits: Vec::new(),
            };
            let body = if motionless {
                motionless_render_actor_for_test(skeleton, Vec::new())
            } else {
                render_actor_for_test(skeleton, Vec::new())
            };
            let body = world.spawn(body).id();
            // Deep enough to take the flat quad, which needs no collision triangles.
            let at = Transform::from_xyz(0.0, -2.0, -FLAT_QUAD_DEPTH * 2.0);
            let actor = world
                .spawn((
                    FfxiRenderRoot(body),
                    ShadowCaster::default(),
                    GlobalTransform::from(at),
                    InheritedVisibility::VISIBLE,
                ))
                .id();
            world.spawn((
                FfxiActorMeshChild,
                Aabb::from_min_max(Vec3::splat(-1.0), Vec3::splat(1.0)),
                GlobalTransform::from(at),
                InheritedVisibility::VISIBLE,
                ChildOf(actor),
            ));
            world.run_system_once(update_character_shadows).unwrap();
            assert_eq!(world.get::<Visibility>(quad), Some(&expected));
        }
    }

    /// A world that `update_character_shadows` runs in, with its flat quad entity. It has no
    /// collision triangles, so only a flat quad can show.
    fn flat_quad_world() -> (World, Entity) {
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<CharacterShadowMaterial>>();
        world.init_resource::<MzbCollisionGeometry>();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<FfxiSkinnedMaterial>>();
        world.init_resource::<SilhouettePool>();
        world.init_resource::<SilhouetteCasterMaterial>();
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let [blob_mesh, quad_mesh] = std::array::from_fn(|_| meshes.add(shadow_mesh()));
        world.spawn((
            crate::camera::OperatorCamera,
            ZoneViewCamera,
            GlobalTransform::default(),
        ));
        let [blob, quad] = std::array::from_fn(|_| world.spawn(Visibility::Hidden).id());
        world.insert_resource(CharacterShadowAssets {
            ready: Some(ShadowEntities {
                blob_mesh,
                blob,
                quad_mesh,
                quad,
            }),
            tried: true,
        });
        (world, quad)
    }

    #[test]
    fn the_shadows_setting_maps_to_its_quality() {
        use RetailCharacterShadowQuality::{High, Normal, Off};
        assert_eq!(RetailCharacterShadowQuality::from_values(None), Normal);
        for (value, quality) in [(0, High), (1, Normal), (2, Off), (9, Normal)] {
            let mut values = ConfigFieldValues::default();
            values.set(SHADOW_QUALITY_KEY, value);
            assert_eq!(
                RetailCharacterShadowQuality::from_values(Some(&values)),
                quality,
                "{value}"
            );
        }
    }

    /// Config Shadows Off draws no ground shadow, from the next update
    /// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json).
    #[test]
    fn shadows_off_hides_the_flat_quad_until_it_returns() {
        use kuluu_render_core::graphics_settings::GraphicsSettings;
        let (mut world, quad) = flat_quad_world();
        let at = Transform::from_xyz(0.0, -2.0, -FLAT_QUAD_DEPTH * 2.0);
        let actor = world
            .spawn((
                ShadowCaster::default(),
                GlobalTransform::from(at),
                InheritedVisibility::VISIBLE,
            ))
            .id();
        world.spawn((
            FfxiActorMeshChild,
            Aabb::from_min_max(Vec3::splat(-1.0), Vec3::splat(1.0)),
            GlobalTransform::from(at),
            InheritedVisibility::VISIBLE,
            ChildOf(actor),
        ));
        let settings = GraphicsSettings::default();
        world.insert_resource(settings.clone());
        world.insert_resource(ConfigFieldValues::default());
        for (value, expected) in [
            (1, Visibility::Inherited),
            (2, Visibility::Hidden),
            (1, Visibility::Inherited),
        ] {
            world
                .resource_mut::<ConfigFieldValues>()
                .set(SHADOW_QUALITY_KEY, value);
            world.run_system_once(update_character_shadows).unwrap();
            assert_eq!(world.get::<Visibility>(quad), Some(&expected), "{value}");
        }
        assert_eq!(world.resource::<GraphicsSettings>(), &settings);
    }

    #[test]
    fn a_switched_off_shadow_returns_when_the_bit_clears() {
        use kuluu_snapshot::{CharFlags, Entity as WireActor, EventActorFlags, SceneSnapshot};
        const ID: u32 = 7;
        let (mut world, quad) = flat_quad_world();
        let at = Transform::from_xyz(0.0, -2.0, -FLAT_QUAD_DEPTH * 2.0);
        let actor = world
            .spawn((
                ShadowCaster::default(),
                GlobalTransform::from(at),
                InheritedVisibility::VISIBLE,
                WorldEntity {
                    id: ID,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
            ))
            .id();
        world.spawn((
            FfxiActorMeshChild,
            Aabb::from_min_max(Vec3::splat(-1.0), Vec3::splat(1.0)),
            GlobalTransform::from(at),
            InheritedVisibility::VISIBLE,
            ChildOf(actor),
        ));
        for (id, no_ground_shadow, op_a5, expected) in [
            (ID, false, false, Visibility::Inherited),
            (ID, true, false, Visibility::Hidden),
            (ID, false, false, Visibility::Inherited),
            (ID, false, true, Visibility::Hidden),
            (ID, false, false, Visibility::Inherited),
            (ID + 1, true, true, Visibility::Inherited),
        ] {
            world.insert_resource(kuluu_render_core::snapshot::SceneState {
                snapshot: SceneSnapshot {
                    entities: vec![WireActor {
                        id,
                        act_index: 0,
                        kind: kuluu_snapshot::EntityKind::Npc,
                        name: None,
                        pos: kuluu_snapshot::Vec3::default(),
                        heading: 0,
                        hp_pct: None,
                        bt_target_id: 0,
                        face_target: 0,
                        position_update: None,
                        claim_id: 0,
                        speed: 0,
                        speed_base: 0,
                        look: None,
                        animation: 0,
                        animationsub: 0,
                        mount: None,
                        status: 0,
                        char_flags: CharFlags {
                            no_ground_shadow,
                            ..CharFlags::default()
                        },
                        monstrosity: false,
                        monster_name: None,
                        name_vis: None,
                        costume: None,
                    }],
                    event_actor_flags: vec![EventActorFlags {
                        id,
                        op_a5,
                        ..EventActorFlags::default()
                    }],
                    ..SceneSnapshot::default()
                },
                ..default()
            });
            world.run_system_once(update_character_shadows).unwrap();
            assert_eq!(
                world.get::<Visibility>(quad),
                Some(&expected),
                "id {id} bit {no_ground_shadow} op_a5 {op_a5}"
            );
        }
    }

    #[test]
    fn the_rod_of_the_player_lays_no_blob_of_its_own() {
        for setting in [SHADOWS_NORMAL, SHADOWS_HIGH] {
            let (mut world, quad) = flat_quad_world();
            set_shadows(&mut world, setting);
            let player = pc_in_the_quad(&mut world, SELF_ID);
            world.entity_mut(player).insert(IsSelf);
            pc_in_the_quad(
                &mut world,
                kuluu_render_actors::fishing_rod::rod_actor_id(SELF_ID),
            );
            run_ground_shadows(&mut world);
            assert_eq!(world.get::<Visibility>(quad), Some(&Visibility::Hidden));
        }
    }

    /// Mounted under Normal, the rider's own meshes leave the player's silhouette
    /// (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json,
    /// "own chocobo, low sun, overhead camera").
    #[test]
    fn the_ridden_mount_joins_the_self_silhouette() {
        use kuluu_render_actors::scene::mount_actor_id;
        let mut world = floor_world(SHADOWS_NORMAL);
        let (player, self_mesh) = actor_at_origin(&mut world, SELF_ID, 1.0);
        world.entity_mut(player).insert(IsSelf);
        let other_mount_mesh = actor_at_origin(&mut world, mount_actor_id(OTHER_ID), 1.0).1;
        run_ground_shadows(&mut world);
        let layers = silhouette_layers(&world, player);
        assert!(on(&world, self_mesh, &layers));

        let mount_mesh = actor_at_origin(&mut world, mount_actor_id(SELF_ID), 1.0).1;
        run_ground_shadows(&mut world);
        assert_eq!(live_silhouettes(&world), HashSet::from([player]));
        assert!(on(&world, mount_mesh, &layers));
        for mesh in [self_mesh, other_mount_mesh] {
            assert_eq!(world.get::<RenderLayers>(mesh), None);
        }
    }

    /// The player's rod is a separate actor with a silhouette and frame of its own, sized by
    /// its own box, so its line is not cut at the player's frame
    /// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json,
    /// "fishing rod or chair of the own player").
    #[test]
    fn the_own_rod_casts_a_silhouette_of_its_own_under_normal() {
        use kuluu_render_actors::fishing_rod::rod_actor_id;
        let mut world = floor_world(SHADOWS_NORMAL);
        let (player, self_mesh) = actor_at_origin(&mut world, SELF_ID, 1.0);
        world.entity_mut(player).insert(IsSelf);
        let (rod, rod_mesh) = actor_at_origin(&mut world, rod_actor_id(SELF_ID), 1.0);
        let other_rod_mesh = actor_at_origin(&mut world, rod_actor_id(OTHER_ID), 1.0).1;
        run_ground_shadows(&mut world);
        assert_eq!(live_silhouettes(&world), HashSet::from([player, rod]));
        let player_layers = silhouette_layers(&world, player);
        let rod_layers = silhouette_layers(&world, rod);
        assert!(on(&world, self_mesh, &player_layers));
        assert!(!on(&world, rod_mesh, &player_layers));
        assert!(on(&world, rod_mesh, &rod_layers));
        assert_eq!(world.get::<RenderLayers>(other_rod_mesh), None);
    }

    /// The character selection screen names one actor for the silhouette, at any Config Shadows
    /// value that draws shadows.
    #[test]
    fn only_the_designated_roster_actor_casts_the_silhouette() {
        for setting in [SHADOWS_NORMAL, SHADOWS_HIGH] {
            let mut world = floor_world(setting);
            let slots = [7, 2, 0];
            let actors = slots.map(|slot| {
                let actor = actor_at_origin(&mut world, 0, 1.0).0;
                world
                    .entity_mut(actor)
                    .remove::<WorldEntity>()
                    .insert(RosterShadow::for_slot(slot));
                actor
            });
            run_ground_shadows(&mut world);
            assert_eq!(
                live_silhouettes(&world),
                HashSet::from([actors[2]]),
                "setting {setting}"
            );
        }
    }

    fn sun_with_map(world: &mut World, shadow_maps_enabled: bool) -> Entity {
        world
            .spawn((
                IsSun,
                DirectionalLight {
                    shadow_maps_enabled,
                    ..default()
                },
                GlobalTransform::default(),
            ))
            .id()
    }

    #[test]
    fn an_actor_yields_the_ground_shadow_to_a_real_map_that_includes_it() {
        let mut world = floor_world(SHADOWS_NORMAL);
        let (player, self_mesh) = actor_at_origin(&mut world, SELF_ID, 1.0);
        world.entity_mut(player).insert(IsSelf);
        mob_ahead(&mut world, 5.0);
        mob_ahead(&mut world, 25.0);
        // A map that the actors cast into, but no map drawn: indoors, or no caster selected.
        let sun = sun_with_map(&mut world, false);
        run_ground_shadows(&mut world);
        assert_eq!(blob_and_quad(&world), [Visibility::Inherited; 2]);
        assert_eq!(live_silhouettes(&world), HashSet::from([player]));

        world
            .get_mut::<DirectionalLight>(sun)
            .unwrap()
            .shadow_maps_enabled = true;
        run_ground_shadows(&mut world);
        assert_eq!(blob_and_quad(&world), [Visibility::Hidden; 2]);
        assert_eq!(active_cameras(&world), 0);
        assert!(live_silhouettes(&world).is_empty());

        world
            .entity_mut(self_mesh)
            .insert(bevy::light::NotShadowCaster);
        run_ground_shadows(&mut world);
        assert_eq!(live_silhouettes(&world), HashSet::from([player]));
    }

    #[test]
    fn each_ground_shadow_yields_only_to_its_own_light() {
        use ffxi_dat::weather::WeatherRecord;
        let indoor = WeatherRecord {
            indoors: true,
            ..Default::default()
        };
        let overhead = WeatherRecord {
            overhead_light: true,
            ..Default::default()
        };
        let outdoor = WeatherRecord::default();
        assert!(real_shadow_lays(true, Some(2), &[0, 2], None, false, false));
        assert!(!real_shadow_lays(true, Some(1), &[0, 2], None, false, true));
        assert!(!real_shadow_lays(false, Some(2), &[2], None, false, true));
        assert!(real_shadow_lays(
            true,
            None,
            &[],
            Some(&outdoor),
            false,
            true
        ));
        assert!(!real_shadow_lays(
            true,
            None,
            &[],
            Some(&indoor),
            false,
            true
        ));
        assert!(!real_shadow_lays(
            true,
            None,
            &[],
            Some(&overhead),
            false,
            true
        ));
        assert!(real_shadow_lays(
            true,
            None,
            &[],
            Some(&overhead),
            true,
            true
        ));
        assert!(!real_shadow_lays(
            true,
            None,
            &[0],
            Some(&outdoor),
            false,
            false
        ));
    }

    #[test]
    fn the_model_light_steers_the_shadow_even_with_a_dark_sun() {
        let mut world = World::new();
        world.spawn((
            IsSun,
            DirectionalLight {
                illuminance: 0.0,
                ..default()
            },
            GlobalTransform::from(
                Transform::from_xyz(0.0, 1.0, 0.0).looking_at(Vec3::ZERO, Vec3::X),
            ),
        ));
        world.insert_resource(ZoneDirectionalLighting {
            valid: true,
            model_dir: Vec3::new(-0.966, 0.259, 0.0),
            ..default()
        });
        let dir = world
            .run_system_once(
                |zone: Option<Res<ZoneDirectionalLighting>>,
                 lights: Query<
                    (&DirectionalLight, &GlobalTransform, Has<IsSun>),
                    Or<(With<IsSun>, With<IsMoon>)>,
                >| toward_light(zone.as_deref(), &lights),
            )
            .unwrap();
        assert!(dir.distance(Vec3::new(-0.966, 0.259, 0.0).normalize()) < 1e-4);

        world.resource_mut::<ZoneDirectionalLighting>().valid = false;
        let fallback = world
            .run_system_once(
                |zone: Option<Res<ZoneDirectionalLighting>>,
                 lights: Query<
                    (&DirectionalLight, &GlobalTransform, Has<IsSun>),
                    Or<(With<IsSun>, With<IsMoon>)>,
                >| toward_light(zone.as_deref(), &lights),
            )
            .unwrap();
        assert_eq!(fallback, Vec3::Y);
    }

    #[test]
    fn an_indoor_zone_casts_the_shadow_straight_down() {
        let mut world = World::new();
        world.insert_resource(ZoneDirectionalLighting {
            valid: true,
            indoors: true,
            model_dir: Vec3::new(-0.966, 0.259, 0.0),
            ..default()
        });
        let dir = world
            .run_system_once(
                |zone: Option<Res<ZoneDirectionalLighting>>,
                 lights: Query<
                    (&DirectionalLight, &GlobalTransform, Has<IsSun>),
                    Or<(With<IsSun>, With<IsMoon>)>,
                >| toward_light(zone.as_deref(), &lights),
            )
            .unwrap();
        assert_eq!(dir, Vec3::Y);
    }

    #[test]
    fn an_indoor_area_in_an_outdoor_zone_casts_its_record_light() {
        use ffxi_dat::weather::WeatherRecord;
        let sun = Vec3::new(-0.966, 0.259, 0.0);
        let overhead = WeatherRecord {
            indoors: true,
            indoor_light_dir_entity: ffxi_dat::weather::indoor_light_direction(0x00_00_7F_00),
            ..default()
        };
        // The FFXI record light points down (+Y), so the light is above the actor.
        assert!(actor_toward_light(Some(&overhead), sun).distance(Vec3::Y) < 1e-6);

        let tilted = WeatherRecord {
            indoors: true,
            indoor_light_dir_entity: [0.6, -0.8, 0.0],
            ..default()
        };
        let dir = actor_toward_light(Some(&tilted), sun);
        assert!(dir.distance(Vec3::new(0.6, 0.8, 0.0)) < 1e-6, "{dir}");

        let no_direction = WeatherRecord {
            indoors: true,
            ..default()
        };
        assert_eq!(actor_toward_light(Some(&no_direction), sun), Vec3::Y);
    }

    #[test]
    fn an_outdoor_area_or_no_ground_keeps_the_zone_light() {
        let sun = Vec3::new(-0.966, 0.259, 0.0).normalize();
        let outdoor = ffxi_dat::weather::WeatherRecord {
            indoor_light_dir_entity: [0.0, -1.0, 0.0],
            ..default()
        };
        assert_eq!(actor_toward_light(Some(&outdoor), sun), sun);
        assert_eq!(actor_toward_light(None, sun), sun);
    }

    /// The Leathercraft Guild upper floor in Southern San d'Oria resolves to an indoor area
    /// whose record light points straight down, although the zone itself is outdoors.
    #[test]
    fn the_leathercraft_guild_floor_is_an_indoor_area_lit_from_above() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let file = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(230), None).unwrap();
        let (meshes, instances) =
            kuluu_render_gfx::dat_mzb::load_mzb_placed(&root, file, None).unwrap();
        let geom = MzbCollisionGeometry::from_block(
            kuluu_render_gfx::dat_mzb::build_collision_geometry(&meshes, &instances, Some(file)),
        );
        let bytes = std::fs::read(root.resolve(file).unwrap().path_under(&root)).unwrap();
        let sets = ffxi_dat::weather::collect_zone_weather_sets(&bytes);
        // `!pos -185.4 -8.8 18.4 230`, near the wall the shadow climbed.
        let feet = Vec3::new(-185.4, 8.8, -18.4);
        let ground = geom.lighting_at(feet).expect("the guild floor has ground");
        let records = sets.area_by_type(ground.area);
        assert!(
            !records.is_empty(),
            "the guild floor has its own area records"
        );
        let sun = Vec3::new(-0.966, 0.259, 0.0).normalize();
        for set in records.values() {
            for record in set.outdoor.iter().chain(&set.indoor) {
                assert!(record.indoors, "{record:?}");
                let dir = actor_toward_light(Some(record), sun);
                assert!(
                    dir.distance(Vec3::Y) < 1e-3,
                    "{dir} at {}",
                    record.time_minutes
                );
            }
        }
    }

    #[test]
    fn an_event_then_the_place_code_then_the_depth_choose_the_blob_shape() {
        for place_code in [false, true] {
            for deep in [false, true] {
                assert_eq!(blob_shape(true, place_code, deep), BlobShape::None);
            }
        }
        assert_eq!(blob_shape(false, true, false), BlobShape::FlatQuad);
        assert_eq!(blob_shape(false, false, true), BlobShape::FlatQuad);
        assert_eq!(blob_shape(false, false, false), BlobShape::Terrain);
    }

    #[test]
    fn gray_fades_48_per_yalm_from_0x60() {
        assert_eq!(shadow_gray(0.0), 96.0 / 255.0);
        assert_eq!(shadow_gray(-1.0), 48.0 / 255.0);
        assert_eq!(shadow_gray(2.0), 0.0);
        assert_eq!(shadow_gray(5.0), 0.0);
    }

    /// The silhouette's own gray, 64 less 32 a yalm, doubled, gives the same darkening as the
    /// earlier 96 less 48 a yalm with gain 4/3 at the feet and at 1 yalm
    /// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json, part E).
    #[test]
    fn the_silhouette_gray_with_gain_two_matches_the_old_gain() {
        assert_eq!(silhouette_gray(0.0), 64.0 / 255.0);
        assert_eq!(silhouette_gray(-1.0), 32.0 / 255.0);
        assert_eq!(silhouette_gray(2.0), 0.0);
        let old_gain = 128.0 / 96.0;
        assert!((2.0_f32 * 64.0 / 255.0 - 96.0 / 255.0 * old_gain).abs() < 1e-6);
        assert!((SILHOUETTE_DARKENING_GAIN * silhouette_gray(1.0) - 64.0 / 255.0).abs() < 1e-6);
        for dy in [0.0_f32, 0.5, 1.0, 1.5] {
            let old = shadow_gray(dy) * old_gain;
            let new = silhouette_gray(dy) * SILHOUETTE_DARKENING_GAIN;
            assert!((old - new).abs() < 1e-6, "{dy}: {old} against {new}");
        }
    }

    /// A translucent body still casts an opaque capture draw: the silhouette is not scaled by
    /// the body's opacity.
    #[test]
    fn a_translucent_body_casts_an_opaque_capture_draw() {
        for visibility in [
            ActorVisibility::SelfTranslucent,
            ActorVisibility::SelfTranslucentNamed,
        ] {
            let mut world = floor_world(SHADOWS_NORMAL);
            let (player, mesh) = actor_at_origin(&mut world, SELF_ID, 1.0);
            world.entity_mut(player).insert((IsSelf, visibility));
            run_ground_shadows(&mut world);
            let caster = caster_of(&world, mesh).expect("a capture draw");
            let material = world
                .get::<MeshMaterial3d<FfxiSkinnedMaterial>>(caster)
                .expect("capture material");
            let materials = world.resource::<Assets<FfxiSkinnedMaterial>>();
            let material = materials.get(&material.0).expect("capture material asset");
            assert!(material.silhouette_caster);
            assert_eq!(material.alpha_mode(), AlphaMode::Opaque);
            assert!(!material.fading);
        }
    }

    #[test]
    fn a_low_light_is_raised_and_an_overhead_light_kept() {
        let mut low = ShadowLight::default();
        let dir = low.advance(Vec3::new(1.0, 0.1, 0.0).normalize(), f32::MAX);
        let horizontal = dir.xz().length();
        assert!(
            (dir.y - MIN_ELEVATION.sin() * horizontal).abs() < 1e-5,
            "{dir}"
        );

        let mut high = ShadowLight::default();
        let steep = Vec3::new(0.2, 1.0, 0.0).normalize();
        assert!(high.advance(steep, f32::MAX).distance(steep) < 1e-5);
    }

    #[test]
    fn a_light_from_below_falls_back_to_the_fixed_direction() {
        let mut s = ShadowLight::default();
        let dir = s.advance(Vec3::new(0.0, -1.0, 0.0), f32::MAX);
        assert!(
            dir.distance(UNDERLIT_TOWARD_LIGHT.normalize()) < 1e-5,
            "{dir}"
        );
    }

    #[test]
    fn the_direction_eases_four_percent_per_tick() {
        let mut s = ShadowLight::default();
        s.advance(Vec3::Y, f32::MAX);
        let before = s.eased;
        let tilted = Vec3::new(0.5, 1.0, 0.0).normalize();
        let after = s.advance(tilted, 1.0);
        assert!(after.distance(before) > 0.0);
        assert!(after.distance(tilted) > 0.5 * before.distance(tilted));
    }

    /// Frames at 30 FPS, the baseline rate, that settle the eased direction.
    const SETTLE_FRAMES: u32 = 900;

    fn settle(light: &mut ShadowLight, hour: f32) -> Vec3 {
        for _ in 0..SETTLE_FRAMES {
            light.advance(kuluu_render_gfx::sun_moon::sun_direction(hour), 2.0);
        }
        light.direction()
    }

    /// A direction that has passed noon stays beside the vertical: while the sun is only a little
    /// to the west, each step from x = 0.01 ends inside the 0.01 band again
    /// (docs/charts/world-render-actor-shadow-direction.md#noon-hold).
    #[test]
    fn a_direction_eased_through_noon_holds_the_vertical_past_12_45() {
        let mut light = ShadowLight::default();
        let noon = light.advance(kuluu_render_gfx::sun_moon::sun_direction(12.0), f32::MAX);
        assert!((noon.x - 0.01).abs() < 1e-3, "{noon}");

        let held = settle(&mut light, 12.75);
        assert!((held.x - 0.01).abs() < 1e-3, "{held}");

        let afternoon = settle(&mut light, 15.0);
        assert!(afternoon.x < -0.7, "{afternoon}");
    }

    /// Uneven frames around 30 FPS count two ticks each on the reference's frame clock, so a
    /// 50 ms frame does not end the hold early.
    #[test]
    fn uneven_frames_keep_the_noon_hold() {
        const UNEVEN_FRAMES: [f32; 5] = [2.0, 1.75, 3.0, 1.75, 2.0];
        let mut clock = MeanFrameClock::default();
        let mut light = ShadowLight::default();
        light.advance(kuluu_render_gfx::sun_moon::sun_direction(12.0), f32::MAX);
        for frames in UNEVEN_FRAMES.into_iter().cycle().take(900) {
            let ticks = clock.advance(frames);
            light.advance(kuluu_render_gfx::sun_moon::sun_direction(12.75), ticks);
        }
        let held = light.direction();
        assert!((held.x - 0.01).abs() < 1e-3, "{held}");
    }

    /// The first step after a zone load is a whole one, so it takes the sun at once.
    #[test]
    fn a_new_direction_takes_the_sun_of_12_45() {
        let sun = kuluu_render_gfx::sun_moon::sun_direction(12.75);
        let dir = ShadowLight::default().advance(sun, f32::MAX);
        assert!(dir.distance(sun) < 1e-5, "{dir} against {sun}");
    }

    #[test]
    fn a_highlight_follows_the_eased_light_and_falls_back_to_a_settled_one() {
        let mut eased = ShadowLight::default();
        eased.advance(Vec3::Y, f32::MAX);
        let sun = Vec3::new(0.5, 1.0, 0.0).normalize();
        eased.advance(sun, 1.0);
        assert_eq!(
            highlight_direction(Some(eased.direction()), || sun),
            eased.direction()
        );
        assert!(highlight_direction(None, || sun).distance(sun) < 1e-5);
    }

    #[test]
    fn a_highlight_under_an_overhead_light_has_light_axes() {
        let light = highlight_direction(None, || Vec3::Y);
        assert!(Vec3::Y.cross(-light).length() > 5e-3, "{light}");
    }

    #[test]
    fn an_actor_without_a_shadow_pass_still_lights_its_highlight() {
        let mut registry = FfxiSkinRegistry::default();
        let slot = registry.alloc_skin();
        let mut app = App::new();
        app.insert_resource(registry)
            .add_systems(Update, light_actor_highlights);
        let body = app.world_mut().spawn(FfxiSkinSlot(slot)).id();
        app.world_mut()
            .spawn((FfxiRenderRoot(body), GlobalTransform::default()));
        app.update();
        let light = app
            .world()
            .resource::<FfxiSkinRegistry>()
            .skin(slot)
            .shadow_light;
        assert!(light.truncate().distance(Vec3::Y) < 0.02, "{light}");
    }

    /// A building in an outdoor zone has its own light, and Shadows Off leaves no eased one.
    #[test]
    fn a_highlight_without_a_shadow_follows_the_light_of_its_area() {
        use kuluu_render_gfx::dat_mzb::{GroundLighting, MzbCollisionBlock};
        let mut block = MzbCollisionBlock::default();
        block.positions = vec![
            Vec3::new(-1.0, 0.0, -1.0),
            Vec3::new(-1.0, 0.0, 3.0),
            Vec3::new(3.0, 0.0, -1.0),
        ];
        block.indices = vec![0, 1, 2];
        block.tri_normals = vec![Vec3::Y];
        block.tri_lighting = vec![Some(GroundLighting::default())];
        for cell in [(-1, -1), (-1, 0), (0, -1), (0, 0)] {
            block.cell_index.insert(cell, vec![0]);
        }
        let record = ffxi_dat::weather::WeatherRecord {
            indoors: true,
            indoor_light_dir_entity: [0.6, -0.8, 0.0],
            ..default()
        };
        let expected = highlight_direction(None, || actor_toward_light(Some(&record), Vec3::Z));
        assert!(expected.x.abs() > 0.1, "{expected}");

        let mut registry = FfxiSkinRegistry::default();
        let slot = registry.alloc_skin();
        let mut app = App::new();
        app.insert_resource(registry)
            .insert_resource(MzbCollisionGeometry::from_block(block))
            .insert_resource(ZoneWeather::of_record(record))
            .init_resource::<kuluu_render_core::vana_time::VanaClock>()
            .add_systems(Update, light_actor_highlights);
        let body = app.world_mut().spawn(FfxiSkinSlot(slot)).id();
        app.world_mut()
            .spawn((FfxiRenderRoot(body), GlobalTransform::default()));
        app.update();
        let light = app
            .world()
            .resource::<FfxiSkinRegistry>()
            .skin(slot)
            .shadow_light;
        assert!(light.truncate().distance(expected) < 1e-4, "{light}");
    }

    #[test]
    fn overhead_extent_is_the_wider_footprint_side() {
        let corners = box_corners(Vec3::new(-0.3, 0.0, -0.5), Vec3::new(0.3, 1.8, 0.5));
        let extent = light_view_extent(&corners, Vec3::Y);
        assert!((extent - 1.0).abs() < 1e-5, "{extent}");
    }

    /// The reference's box corners and light for three held models, in Bevy axes, against the
    /// diameters recorded in
    /// docs/actor-ground-shadow-paired-observations-implement-1462-w21-20261222.json.
    #[test]
    fn blob_spans_match_the_reference_boxes() {
        // (footprint x, z extents, height, light, diameter)
        let cases = [
            (Vec3::new(38.96, 21.0, 38.96), Vec3::Y, 7.22),
            (Vec3::new(18.0, 13.0, 18.0), Vec3::Y, 3.355),
            (
                Vec3::new(3.6, 3.85, 3.6),
                Vec3::new(-33.3, 5.74, -4.18),
                1.03,
            ),
        ];
        for (size, light, diameter) in cases {
            let half = size.with_y(0.0) / 2.0;
            let corners = box_corners(-half, half + Vec3::Y * size.y);
            let dir = ShadowLight::default().advance(light, f32::MAX);
            let span = blob_span(&corners, dir);
            assert!(
                (span / diameter - 1.0).abs() < 0.05,
                "{size}: {span} against {diameter}"
            );
        }
    }

    #[test]
    fn a_blob_centre_keeps_a_quarter_of_the_ground() {
        const KAGE_CENTRE_RED: f32 = 249.0 / 255.0;
        let keep = 1.0 - KAGE_CENTRE_RED * shadow_gray(0.0) * BLOB_DARKENING_GAIN;
        assert!((keep - 0.26).abs() < 0.03, "{keep}");
        assert_eq!(shadow_gray(2.0), 0.0);
    }

    /// The shader's scale and lift against the reference's product on the encoded frame.
    #[test]
    fn the_blend_follows_the_encoded_product_on_dark_and_bright_ground() {
        let shader = include_str!("character_shadow.wesl");
        let constant = |name: &str| -> f32 {
            let (_, rest) = shader.split_once(&format!("const {name}: f32 = ")).unwrap();
            rest.split_once(';').unwrap().0.parse().unwrap()
        };
        let (power, lift) = (constant("SCALE_POWER"), constant("LIFT"));
        for keep in [0.0, 0.1, 0.26, 0.5, 0.75, 0.9, 1.0_f32] {
            for ground in (6..=220).step_by(2) {
                let ground = ground as f32 / 255.0;
                let linear = Srgba::gamma_function(ground);
                let drawn = linear * keep.powf(power) + lift * keep * (1.0 - keep).powi(2);
                let shown = Srgba::gamma_function_inverse(drawn);
                assert!(
                    (shown - keep * ground).abs() < 5.0 / 255.0,
                    "keep {keep} on {ground}: {shown}"
                );
            }
        }
    }

    #[test]
    fn every_shadow_sorts_in_the_ground_shadow_band() {
        let material = CharacterShadowMaterial {
            texture: Handle::default(),
            params: Vec4::ZERO,
        };
        assert_eq!(Material::depth_bias(&material), GROUND_SHADOW_SORT_BIAS);
    }

    /// The Mog House rug lies 1 cm over the floor that carries the Moogle's shadow. The reference
    /// shows the shadow from the two higher eyes and hides it from the lower one
    /// (docs/mog-house-moogle-ground-shadow-draw-implement-d433-w160-20261226.json).
    #[test]
    fn a_flat_quad_shows_through_a_rug_from_a_high_eye_only() {
        const RUG: f32 = 0.01;
        let (_, rest) = include_str!("character_shadow.wesl")
            .split_once("const NEAR_PLANE_GAIN: f32 = ")
            .unwrap();
        let gain: f32 = rest.split_once(';').unwrap().0.parse().unwrap();
        // Along one line of sight, depth is in proportion to the drop from the eye.
        let shows = |eye: f32| gain / (eye - FLAT_QUAD_LIFT) >= 1.0 / (eye - RUG);
        assert!(shows(7.3));
        assert!(shows(3.09));
        assert!(!shows(2.639));
        assert!(!shows(1.6));
    }

    #[test]
    fn the_flat_quad_follows_the_depth_of_the_box() {
        let feet = Vec3::new(0.0, 0.0, -15.0);
        let near = box_corners(feet - Vec3::X, feet + Vec3::new(1.0, 2.0, -4.0));
        assert!(!takes_flat_quad(&near, Vec3::ZERO, Vec3::NEG_Z));
        let deep = box_corners(feet - Vec3::X, feet + Vec3::new(1.0, 2.0, -5.0));
        assert!(takes_flat_quad(&deep, Vec3::ZERO, Vec3::NEG_Z));
        assert!(
            !takes_flat_quad(&deep, Vec3::ZERO, Vec3::Z),
            "a box behind the eye is not deep"
        );
    }

    /// Model 2942's authored boxes, 6 yalms ahead of the eye. The reference lays its flat quad
    /// under the engaged mob only.
    #[test]
    fn the_engaged_box_of_a_large_model_reaches_the_flat_quad() {
        use ffxi_dat::skel::{BoundingBox, Skeleton};
        let bounds = |[y_max, y_min, x_max, x_min, z_max, z_min]: [f32; 6]| BoundingBox {
            y_max,
            y_min,
            x_max,
            x_min,
            z_max,
            z_min,
        };
        let caster = ShadowCaster::from_skeleton(
            &Skeleton {
                id: ffxi_dat::datid::DatId::from_str("test"),
                joints: Vec::new(),
                references: Vec::new(),
                bounding_boxes: vec![
                    bounds([-6.35, 0.0, 7.3, -7.3, 1.75, -9.6]),
                    bounds([-15.0, 10.0, 10.0, -10.0, 25.0, -15.0]),
                    bounds([-3.03, 0.0, 0.1, -0.1, -0.6, -0.85]),
                ],
                look_at_limits: Vec::new(),
            },
            1.0,
        );
        let at = Transform::from_xyz(0.0, 0.0, -6.0).looking_to(Vec3::X, Vec3::Y);
        let shape = |status: u8| {
            let corners = caster
                .corners(status)
                .unwrap()
                .map(|corner| at.transform_point(corner));
            blob_shape(
                false,
                false,
                takes_flat_quad(&corners, Vec3::Y, Vec3::NEG_Z),
            )
        };
        assert_eq!(shape(0), BlobShape::Terrain);
        assert_eq!(shape(1), BlobShape::FlatQuad);
        assert_eq!(shape(2), BlobShape::Terrain);
        assert_eq!(shape(3), BlobShape::Terrain);
    }

    #[test]
    fn a_model_file_actor_is_a_drawn_actor_without_a_baked_one() {
        let mut world = World::new();
        let npc = world.spawn(ShadowCaster::default()).id();
        world.spawn_empty();
        let drawn = world
            .run_system_once(|q: Query<Entity, DrawnActor>| q.iter().collect::<Vec<_>>())
            .unwrap();
        assert_eq!(drawn, [npc]);
    }

    /// Zone 300 lists every triangle of its preview floor twice, and the reference draws both
    /// copies, so its shadow is near black there.
    #[test]
    fn coplanar_copies_of_a_ground_triangle_each_take_the_shadow() {
        let mut block = kuluu_render_gfx::dat_mzb::MzbCollisionBlock::default();
        block.positions = vec![Vec3::ZERO, Vec3::Z, Vec3::X];
        block.indices = vec![0, 1, 2, 0, 1, 2];
        block.tri_normals = vec![Vec3::Y; 2];
        block.cell_index.insert((0, 0), vec![0, 1]);
        let geom = MzbCollisionGeometry::from_block(block);
        let mut out = ShadowMeshData::default();
        push_terrain_triangles(&geom, Vec3::ZERO, 1.0, |_| Vec2::ZERO, &mut out);
        assert_eq!(out.positions.len(), 6);
    }

    /// The Empyreal Paradox arena floor is one such mesh: the player stands on it without a
    /// shadow.
    #[test]
    fn a_flagged_collision_mesh_grounds_but_takes_no_shadow() {
        use kuluu_render_gfx::dat_mzb::{build_collision_geometry, MzbInstance, MzbSubMesh};
        let floor = |flags: u16| {
            let sub = MzbSubMesh {
                positions: vec![[-4.0, 0.0, -4.0], [-4.0, 0.0, 4.0], [4.0, 0.0, 4.0]],
                indices: vec![0, 1, 2],
                tri_terrain: vec![0],
                tri_normal: vec![[0.0, 1.0, 0.0]],
                tri_camera_transparent: vec![false],
                tri_contact_valid: Vec::new(),
                flags,
            };
            let instance = MzbInstance {
                submesh_idx: 0,
                bevy_transform: Transform::IDENTITY,
                water_height_bevy: None,
                lighting: None,
                sub_area_link: 0,
                contact: None,
            };
            MzbCollisionGeometry::from_block(build_collision_geometry(&[sub], &[instance], None))
        };
        let feet = Vec3::new(-1.0, 0.0, 1.0);
        for (flags, vertices) in [(0, 3), (1, 0), (2, 0)] {
            let geom = floor(flags);
            let mut out = ShadowMeshData::default();
            push_terrain_triangles(&geom, feet, 1.0, |_| Vec2::ZERO, &mut out);
            assert_eq!(out.positions.len(), vertices, "flags {flags}");
            assert_eq!(geom.ground_raycast(feet.xz(), 10.0), Some(0.0));
            assert_eq!(geom.camera_triangles().len(), 1);
        }
    }

    /// Zone 261 event 36 puts the eye under the floor, where a two-sided blob darkened all
    /// that lay beyond it.
    #[test]
    fn a_shadow_triangle_faces_its_ground_normal_whatever_the_collision_winding() {
        for indices in [vec![0, 1, 2], vec![0, 2, 1]] {
            let mut block = kuluu_render_gfx::dat_mzb::MzbCollisionBlock::default();
            block.positions = vec![Vec3::ZERO, Vec3::Z, Vec3::X];
            block.indices = indices.clone();
            block.tri_normals = vec![Vec3::Y];
            block.cell_index.insert((0, 0), vec![0]);
            let geom = MzbCollisionGeometry::from_block(block);
            let mut terrain = ShadowMeshData::default();
            push_terrain_triangles(&geom, Vec3::ZERO, 1.0, |_| Vec2::ZERO, &mut terrain);
            let mut quad = ShadowMeshData::default();
            push_flat_quad(Vec3::ZERO, 0.5, &mut quad);
            for tri in terrain.positions.chunks(3).chain(quad.positions.chunks(3)) {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(Vec3::from);
                assert!((b - a).cross(c - a).y > 0.0, "indices {indices:?}");
            }
        }
    }

    #[test]
    fn flat_quad_spans_twice_the_blob_span_at_gray_0x60() {
        let mut out = ShadowMeshData::default();
        push_flat_quad(Vec3::new(10.0, 2.0, -4.0), 0.5, &mut out);
        assert_eq!(out.positions.len(), 6);
        let xs: Vec<f32> = out.positions.iter().map(|p| p[0]).collect();
        assert_eq!(xs.iter().cloned().fold(f32::MAX, f32::min), 9.5);
        assert_eq!(xs.iter().cloned().fold(f32::MIN, f32::max), 10.5);
        assert!(out.colors.iter().all(|c| c[0] == 96.0 / 255.0));
    }
}
