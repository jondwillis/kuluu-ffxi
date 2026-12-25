//! Retail character ground shadows.
//!
//! The original client darkens the zone's collision triangles under each actor with a
//! multiply blend (`dst * (1 - texel * gray)`), unlit and unfogged. The player's own actor
//! gets a silhouette rendered from the light, and the player's chair one of its own; every
//! other actor that casts gets the radial
//! `system  kage_tex` blob, flattened to a single quad once its box reaches 20 yalms deep.
//! research/XIClient/src/XIClient/source/Rendering/ShadowRenderer.cpp `ShadowRenderer::Render`
//! picks the draw; research/XIClient/src/XIClient/source/Rendering/ZoneRenderer.cpp
//! `DrawTerrainShadow`, `DrawSystemShadow` and `DrawProjectedTextureShadow` lay it down.
//!
//! The enhanced `character_shadow_cast` setting replaces this with sun shadow maps, so
//! the plugin draws nothing while that setting is on and `EnhancedCharacterShadowCastPlugin`
//! is registered.

use std::collections::{HashMap, HashSet};
use std::f32::consts::{FRAC_PI_3, PI};

use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::{ClearColorConfig, RenderTarget};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, CompareFunction, DepthBiasState, DepthStencilState, Extent3d,
    RenderPipelineDescriptor, SpecializedMeshPipelineError, StencilFaceState, StencilState,
    TextureDimension, TextureFormat, TextureUsages,
};
use bevy::shader::ShaderRef;

use ffxi_dat::mzb::TerrainType;
use kuluu_render_actors::actor_visibility::ActorVisibility;
use kuluu_render_actors::ffxi_actor_render::{
    CutsceneOpacity, FfxiActorMeshChild, FfxiRenderActor, FfxiRenderRoot,
};
use kuluu_render_actors::routine_colour::RoutineActorColour;
use kuluu_render_actors::scene::{box_corners, BakedActor, ShadowCaster};
use kuluu_render_core::components::{IsSelf, WorldEntity};
use kuluu_render_core::config_values::{ConfigFieldValues, ConfigKey};
use kuluu_render_core::element_sort::GROUND_SHADOW_SORT_BIAS;
use kuluu_render_gfx::dat_mzb::{GroundLightingMemo, MzbCollisionGeometry};
use kuluu_render_gfx::sun_moon::{IsMoon, IsSun};
use kuluu_render_gfx::weather::ZoneViewCamera;
use kuluu_render_gfx::weather::{ZoneDirectionalLighting, ZoneWeather};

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

/// Render layer that holds only the meshes of the player's silhouette, for its camera.
pub const CHARACTER_SHADOW_LAYER: usize = 5;
/// Render layer that holds only the player's chair, which has a silhouette camera of its own.
pub const CHAIR_SHADOW_LAYER: usize = 6;

/// The silhouette cameras run before every view that samples their targets.
const SILHOUETTE_CAMERA_ORDER: isize = -3;
const CHAIR_CAMERA_ORDER: isize = -4;

/// `system  kage_tex`, the radial blob, alone in ROM/27/81.DAT.
const KAGE_FILE_ID: u32 = 7052;

const SILHOUETTE_TEXELS: u32 = 512;

/// Vertex gray `0x60 - 48 * |dy|` in byte units, clamped at 0 (`DrawTerrainShadow`).
const GRAY_AT_FEET: f32 = 96.0;
const GRAY_LOSS_PER_YALM: f32 = 48.0;
/// The reference silhouette keeps half of the ground colour at the feet, which is a
/// darkening of 0x80 against the vertex gray 0x60. Measured in four reference frames by day
/// and night (kuluu-next-u7y1). The stage that supplies the gain is not identified; the blob's
/// stage doubles, so a silhouette texel of two thirds would give it.
const SILHOUETTE_DARKENING_GAIN: f32 = 128.0 / GRAY_AT_FEET;
/// The blob's stage doubles texel times gray, so its centre keeps about 26% of the ground
/// (docs/actor-ground-shadow-paired-observations-implement-1462-w21-20261222.json).
const BLOB_DARKENING_GAIN: f32 = 2.0;

/// Other actors take the flat quad once the farthest corner of their box is this deep in the
/// view (`ShadowRenderer::Render` mode 0).
const FLAT_QUAD_DEPTH: f32 = 20.0;
/// No shadow for an actor this far above the camera eye (`SkeletalMeshActor` mode 3).
const ABOVE_EYE_CUTOFF: f32 = 2.0;

/// `ShadowRenderer::Init`: per-tick easing toward the light, at the game's 60 ticks a second.
const EASE_PER_TICK: f32 = 0.04;
const TICKS_PER_SECOND: f32 = 60.0;
/// Below this elevation the direction's height is reset to `sin(60°)` times its horizontal
/// length, which leaves it near 41°.
const MIN_ELEVATION: f32 = FRAC_PI_3;
/// The toward-light direction used when the light comes from below the horizon.
const UNDERLIT_TOWARD_LIGHT: Vec3 = Vec3::new(0.45, 0.9, 0.0);

/// The blob spans `mss / 3`; the silhouette spans `2.4 * mss` (`ShadowRenderer::Render`).
const BLOB_SPAN_PER_MSS: f32 = 1.0 / 3.0;
const SILHOUETTE_SPAN_PER_MSS: f32 = 2.4;
/// Every shadow but the silhouette shrinks `mss` by 5/9 (`SkeletalMeshActor`).
const NON_SILHOUETTE_MSS: f32 = 5.0 / 9.0;
const MIN_MSS: f32 = 0.01;
/// The silhouette camera: `pi/16` field of view, `12 * mss` from the actor.
const SILHOUETTE_FOV: f32 = PI / 16.0;
const SILHOUETTE_DISTANCE_PER_MSS: f32 = 12.0;

pub const SHADOW_QUALITY_KEY: ConfigKey = ConfigKey::new("shadows");
/// The Config > Misc. page's initial value of [`SHADOW_QUALITY_KEY`].
pub const SHADOW_QUALITY_INITIAL: u16 = 1;

/// Config > Misc. Shadows
/// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetailCharacterShadowQuality {
    /// A silhouette for every actor is not implemented, so other actors keep their blobs.
    /// Riders cast, and so does another player's rod, which [`Self::Normal`] leaves out.
    High,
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
            .add_systems(
                PostUpdate,
                (
                    load_shadow_assets,
                    tag_silhouette_meshes,
                    update_character_shadows,
                )
                    .chain()
                    .after(bevy::transform::TransformSystems::Propagate),
            );
    }
}

#[derive(Asset, AsBindGroup, Clone, Debug, TypePath)]
#[bind_group_data(CharacterShadowKey)]
pub struct CharacterShadowMaterial {
    #[texture(0)]
    #[sampler(1)]
    pub texture: Handle<Image>,
    /// x = 1 to read coverage from alpha (the silhouette), 0 to read the blob's red.
    /// y = gain on the darkening.
    /// z = gain on the silhouette alpha before it is read as coverage; 0 reads as 1.
    #[uniform(2)]
    pub params: Vec4,
    /// Drawn on the ground's own triangles, not as a quad that the ground can cover.
    pub coplanar: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CharacterShadowKey {
    coplanar: bool,
}

impl From<&CharacterShadowMaterial> for CharacterShadowKey {
    fn from(material: &CharacterShadowMaterial) -> Self {
        Self {
            coplanar: material.coplanar,
        }
    }
}

/// The slope term pulls a surface toward the camera by a whole pixel of its depth slope. The
/// coplanar ground triangles need it. At a far quad's shallow angle it is worth half a yalm,
/// which would show the part that rising ground covers.
fn depth_bias(coplanar: bool) -> DepthBiasState {
    DepthBiasState {
        constant: 1,
        slope_scale: if coplanar { 1.0 } else { 0.0 },
        clamp: 0.0,
    }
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
        key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The collision triangles keep their own winding; retail flips the cull mode per
        // object, which the shader cannot see, so draw both faces.
        descriptor.primitive.cull_mode = None;
        // MaterialPlugin pipelines carry no depth state, which wgpu reads as no depth test.
        // Test like the 3D pass (reversed-Z), never write, and bias toward the camera as
        // retail's ShadowZBias does for the coplanar collision surface.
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
            bias: depth_bias(key.bind_group_data.coplanar),
        });
        Ok(())
    }
}

/// The shadow meshes, their materials, and the silhouette camera.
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
    silhouette: SilhouetteDraw,
    chair: SilhouetteDraw,
}

/// One silhouette darkening: the camera that draws its coverage and the ground mesh that
/// takes it.
struct SilhouetteDraw {
    mesh: Handle<Mesh>,
    entity: Entity,
    material: Handle<CharacterShadowMaterial>,
    camera: Entity,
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

/// Vertex gray as a 0..1 factor for a surface `dy` yalms above or below the feet.
pub fn shadow_gray(dy: f32) -> f32 {
    (GRAY_AT_FEET - (dy.abs() * GRAY_LOSS_PER_YALM).trunc()).max(0.0) / 255.0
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

/// What one silhouette draw takes this frame.
#[derive(Default)]
struct SilhouetteFrame {
    ground: ShadowMeshData,
    view: Option<Transform>,
    /// See [`silhouette_coverage_gain`]. `None` keeps the coverage as drawn.
    coverage_gain: Option<f32>,
}

impl SilhouetteFrame {
    /// Frames the box `corners` from the light and lays the ground that takes the silhouette.
    fn lay(&mut self, geom: &MzbCollisionGeometry, feet: Vec3, dir: Vec3, corners: &[Vec3; 8]) {
        let extent = light_view_extent(corners, dir).max(MIN_MSS);
        let span = SILHOUETTE_SPAN_PER_MSS * extent;
        let camera = Transform::from_translation(feet + dir * SILHOUETTE_DISTANCE_PER_MSS * extent)
            .looking_at(feet, Vec3::Y);
        let right = camera.right().as_vec3();
        let away = camera
            .up()
            .as_vec3()
            .with_y(0.0)
            .try_normalize()
            .unwrap_or(-dir.with_y(0.0));
        let uv_of = |rel: Vec3| Vec2::new(0.5 + rel.dot(right) / span, 0.5 - rel.dot(away) / span);
        push_terrain_triangles(geom, feet, span * 0.5, uv_of, &mut self.ground);
        self.view = Some(camera);
    }

    /// Writes the frame into `draw` and returns whether its ground mesh shows.
    fn draw(
        self,
        draw: &SilhouetteDraw,
        meshes: &mut ResMut<Assets<Mesh>>,
        materials: &mut ResMut<Assets<CharacterShadowMaterial>>,
        cameras: &mut Query<(&mut Camera, &mut Transform)>,
    ) -> bool {
        // The body draws translucent under Invisible, an event fade or a routine colour, but
        // its shadow keeps full coverage.
        let gain = self.coverage_gain.unwrap_or(1.0);
        if materials
            .get(&draw.material)
            .is_some_and(|material| material.params.z != gain)
        {
            if let Some(mut material) = materials.get_mut(&draw.material) {
                material.params.z = gain;
            }
        }
        let shown = write_shown_once(self.ground, meshes, &draw.mesh);
        if let Ok((mut camera, mut transform)) = cameras.get_mut(draw.camera) {
            if camera.is_active != shown {
                camera.is_active = shown;
            }
            if let Some(view) = self.view {
                transform.set_if_neq(view);
            }
        }
        shown
    }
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
    let min = feet.xz() - Vec2::splat(half_span);
    let max = feet.xz() + Vec2::splat(half_span);
    geom.for_each_triangle_near(min, max, |tri, normal, mesh_flags| {
        if normal.y < 0.0 || mesh_flags != 0 {
            return;
        }
        let gray = tri.map(|v| shadow_gray(v.y - feet.y));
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
    const LIFT: f32 = 0.001;
    let gray = GRAY_AT_FEET / 255.0;
    let corner = |sx: f32, sz: f32| feet + Vec3::new(sx * span, LIFT, sz * span);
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

fn silhouette_target() -> Image {
    let mut image = Image::new_fill(
        Extent3d {
            width: SILHOUETTE_TEXELS,
            height: SILHOUETTE_TEXELS,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0, 0, 0, 0],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    image.sampler = clamped_sampler(ImageFilterMode::Linear);
    image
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

    let mut spawn_mesh = |texture: Handle<Image>, coverage_from_alpha: f32, coplanar: bool| {
        let mesh = meshes.add(shadow_mesh());
        let material = materials.add(CharacterShadowMaterial {
            texture,
            params: Vec4::new(
                coverage_from_alpha,
                if coverage_from_alpha > 0.5 {
                    SILHOUETTE_DARKENING_GAIN
                } else {
                    BLOB_DARKENING_GAIN
                },
                0.0,
                0.0,
            ),
            coplanar,
        });
        let entity = commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::IDENTITY,
                Visibility::Hidden,
                NoFrustumCulling,
                bevy::light::NotShadowCaster,
                bevy::light::NotShadowReceiver,
            ))
            .id();
        (mesh, entity, material)
    };
    let (blob_mesh, blob, _) = spawn_mesh(kage.clone(), 0.0, true);
    let (quad_mesh, quad, _) = spawn_mesh(kage, 0.0, false);
    let targets = [(); 2].map(|()| images.add(silhouette_target()));
    let draws = targets.clone().map(|target| spawn_mesh(target, 1.0, true));

    // Each renders only its own layer; cleared to transparent so alpha is coverage.
    let mut silhouette_draw = |(mesh, entity, material), target: Handle<Image>, order, layer| {
        let camera = commands
            .spawn((
                Camera3d::default(),
                Camera {
                    order,
                    is_active: false,
                    clear_color: ClearColorConfig::Custom(Color::NONE),
                    ..default()
                },
                RenderTarget::Image(target.into()),
                Projection::Perspective(PerspectiveProjection {
                    fov: SILHOUETTE_FOV,
                    aspect_ratio: 1.0,
                    near: 0.1,
                    far: 1000.0,
                    ..default()
                }),
                Msaa::Off,
                RenderLayers::layer(layer),
                Transform::default(),
            ))
            .id();
        SilhouetteDraw {
            mesh,
            entity,
            material,
            camera,
        }
    };
    let [player_draw, chair_draw] = draws;
    let [player_target, chair_target] = targets;
    let silhouette = silhouette_draw(
        player_draw,
        player_target,
        SILHOUETTE_CAMERA_ORDER,
        CHARACTER_SHADOW_LAYER,
    );
    let chair = silhouette_draw(
        chair_draw,
        chair_target,
        CHAIR_CAMERA_ORDER,
        CHAIR_SHADOW_LAYER,
    );

    state.ready = Some(ShadowEntities {
        blob_mesh,
        blob,
        quad_mesh,
        quad,
        silhouette,
        chair,
    });
}

/// An actor whose body is drawn, whatever its model source. Model-file NPCs and monsters have no
/// [`BakedActor`], which the camera and picking own.
type DrawnActor = Or<(With<BakedActor>, With<ShadowCaster>)>;

/// The player's separately drawn actors: the mount and rod cast inside the player's
/// silhouette, the chair in a silhouette of its own.
#[derive(Clone, Copy, Default)]
struct SelfAttachments {
    mount: Option<Entity>,
    rod: Option<Entity>,
    chair: Option<Entity>,
}

impl SelfAttachments {
    fn in_player_silhouette(self, entity: Entity) -> bool {
        self.mount == Some(entity) || self.rod == Some(entity)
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

/// Whether actor `id` lays no shadow because of what it is to its owner: another player's
/// chair, and under Normal another player's rod and any mounted rider but the player, whose
/// silhouette entry frames the mount
/// (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json). The
/// chair under High and another player's rod under High are not read.
fn attached_casts_nothing(
    id: u32,
    self_id: Option<u32>,
    riders: &HashSet<u32>,
    quality: RetailCharacterShadowQuality,
) -> bool {
    use kuluu_render_actors::{chair_seat::chair_sitter, fishing_rod::rod_angler};
    let another = |owner: u32| Some(owner) != self_id;
    let normal = quality == RetailCharacterShadowQuality::Normal;
    chair_sitter(id).is_some_and(another)
        || (normal && rod_angler(id).is_some_and(another))
        || (normal && another(id) && riders.contains(&id))
}

/// Puts the meshes of the player's own actor, ridden mount and fishing rod on the silhouette
/// layer, and the player's chair on its own layer, as well as the world layer, and takes
/// every other actor's meshes off both. Under Normal a mounted player's own meshes stay off,
/// so the silhouette is the mount's alone.
fn tag_silhouette_meshes(
    mut commands: Commands,
    config: Option<Res<ConfigFieldValues>>,
    meshes: Query<(Entity, Option<&RenderLayers>), With<FfxiActorMeshChild>>,
    parents: Query<&ChildOf>,
    roster: Query<&RosterShadow>,
    self_worlds: Query<&WorldEntity, (DrawnActor, With<IsSelf>)>,
    others: Query<(Entity, &WorldEntity), (DrawnActor, Without<IsSelf>)>,
) {
    let attachments = self_attachments(&self_worlds, &others);
    let rider_off = attachments.mount.is_some()
        && RetailCharacterShadowQuality::from_values(config.as_deref())
            == RetailCharacterShadowQuality::Normal;
    for (entity, layers) in &meshes {
        let wanted = if parents
            .iter_ancestors(entity)
            .any(|a| attachments.chair == Some(a))
        {
            Some(CHAIR_SHADOW_LAYER)
        } else {
            parents
                .iter_ancestors(entity)
                .any(|a| {
                    (self_worlds.contains(a) && !rider_off)
                        || attachments.in_player_silhouette(a)
                        || roster.get(a).ok() == Some(&RosterShadow::Silhouette)
                })
                .then_some(CHARACTER_SHADOW_LAYER)
        };
        let on = |layer| layers.is_some_and(|l| l.intersects(&RenderLayers::layer(layer)));
        match wanted {
            Some(layer) if !on(layer) => {
                commands
                    .entity(entity)
                    .insert(RenderLayers::from_layers(&[0, layer]));
            }
            None if on(CHARACTER_SHADOW_LAYER) || on(CHAIR_SHADOW_LAYER) => {
                commands.entity(entity).remove::<RenderLayers>();
            }
            _ => {}
        }
    }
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

/// How the ground shadow of an actor other than the player is drawn.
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
fn blob_shape(taken_by_event: bool, place_code: bool, deep: bool) -> BlobShape {
    if taken_by_event {
        BlobShape::None
    } else if place_code || deep {
        BlobShape::FlatQuad
    } else {
        BlobShape::Terrain
    }
}

#[allow(clippy::too_many_arguments)]
fn update_character_shadows(
    mut commands: Commands,
    state: Res<CharacterShadowAssets>,
    (settings, owners, config): (
        Option<Res<kuluu_render_core::graphics_settings::GraphicsSettings>>,
        Option<Res<kuluu_render_gfx::graphics::enhanced::EnhancedGraphicsOwners>>,
        Option<Res<ConfigFieldValues>>,
    ),
    (scene, geom, weather, clock, mut ground_memo): (
        Option<Res<kuluu_render_core::snapshot::SceneState>>,
        Option<Res<MzbCollisionGeometry>>,
        Option<Res<ZoneWeather>>,
        Option<Res<kuluu_render_core::vana_time::VanaClock>>,
        Local<GroundLightingMemo>,
    ),
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    zone_lighting: Option<Res<ZoneDirectionalLighting>>,
    lights: Query<
        (&DirectionalLight, &GlobalTransform, Has<IsSun>),
        Or<(With<IsSun>, With<IsMoon>)>,
    >,
    eye: Query<(&GlobalTransform, Has<crate::camera::OperatorCamera>), With<ZoneViewCamera>>,
    mut actors: Query<
        (
            Entity,
            &GlobalTransform,
            &InheritedVisibility,
            Has<IsSelf>,
            Option<&RosterShadow>,
            Option<&mut ShadowLight>,
            Option<&ActorVisibility>,
            Option<&ShadowCaster>,
            Option<&FfxiRenderRoot>,
            Option<&WorldEntity>,
            Option<&RoutineActorColour>,
            Option<&CutsceneOpacity>,
        ),
        Or<(DrawnActor, With<RosterShadow>)>,
    >,
    actor_meshes: Query<
        (Entity, &Aabb, &GlobalTransform, &InheritedVisibility),
        With<FfxiActorMeshChild>,
    >,
    (parents, render_actors, taken): (
        Query<&ChildOf>,
        Query<&FfxiRenderActor>,
        Query<(), With<ShadowTakenByEvent>>,
    ),
    self_worlds: Query<&WorldEntity, (DrawnActor, With<IsSelf>)>,
    others: Query<(Entity, &WorldEntity), (DrawnActor, Without<IsSelf>)>,
    mut visibility: Query<&mut Visibility>,
    (mut cameras, mut shadow_materials): (
        Query<(&mut Camera, &mut Transform)>,
        ResMut<Assets<CharacterShadowMaterial>>,
    ),
) {
    let Some(entities) = state.ready.as_ref() else {
        return;
    };
    // Sun casting replaces this shadow only while its enhancement plugin owns it.
    let owners =
        kuluu_render_gfx::graphics::enhanced::EnhancedGraphicsOwners::of(owners.as_deref());
    let eye = eye.single().ok().filter(|(_, operator)| {
        !operator
            || !settings
                .as_ref()
                .is_some_and(|s| owners.character_shadow_cast(s))
    });
    let quality = RetailCharacterShadowQuality::from_values(config.as_deref());
    let off = quality == RetailCharacterShadowQuality::Off;
    let (Some(geom), Some((eye, _)), false) = (geom, eye, off) else {
        set_shown(&mut visibility, entities, false, false, false, false);
        for draw in [&entities.silhouette, &entities.chair] {
            if let Ok((mut camera, _)) = cameras.get_mut(draw.camera) {
                if camera.is_active {
                    camera.is_active = false;
                }
            }
        }
        return;
    };
    let forward = eye.forward().as_vec3();
    let eye = eye.translation();
    let ticks = time.delta_secs() * TICKS_PER_SECOND;
    let zone_light = toward_light(zone_lighting.as_deref(), &lights);
    let minutes = clock.map(|clock| {
        const MINUTES_PER_HOUR: f32 = 60.0;
        (kuluu_render_gfx::sun_moon::vana_sky_from_clock(&clock).hour * MINUTES_PER_HOUR) as u32
    });

    // World bounds of each actor's drawn meshes.
    let mut bounds: HashMap<Entity, (Vec3, Vec3)> = HashMap::new();
    for (mesh, aabb, transform, shown) in &actor_meshes {
        if !shown.get() {
            continue;
        }
        let Some(actor) = parents.iter_ancestors(mesh).find(|a| actors.contains(*a)) else {
            continue;
        };
        let affine = transform.affine();
        let entry = bounds.entry(actor).or_insert((Vec3::MAX, Vec3::MIN));
        for corner in box_corners(aabb.min().into(), aabb.max().into()) {
            let world = affine.transform_point3(corner);
            entry.0 = entry.0.min(world);
            entry.1 = entry.1.max(world);
        }
    }

    // The player's mount and rod cast inside the silhouette, so neither casts on its own. The
    // reference sizes the silhouette from the player's own skeleton, so the rod's box does not
    // widen the span. Mounted under Normal, the silhouette is the mount's and takes its box.
    let attachments = self_attachments(&self_worlds, &others);
    let riders: HashSet<u32> = others
        .iter()
        .filter(|(entity, _)| bounds.contains_key(entity))
        .filter_map(|(_, world)| kuluu_render_actors::scene::mount_actor_rider(world.id))
        .collect();
    let mount_bounds = attachments.mount.and_then(|mount| bounds.remove(&mount));
    if let Some(rod) = attachments.rod {
        bounds.remove(&rod);
    }

    let self_id = self_worlds.single().ok().map(|world| world.id);
    let mut blob = ShadowMeshData::default();
    let mut quad = ShadowMeshData::default();
    let mut silhouette = SilhouetteFrame::default();
    let mut chair = SilhouetteFrame::default();
    for (
        entity,
        transform,
        shown,
        is_self,
        roster,
        shadow_light,
        visibility,
        caster,
        root,
        world_entity,
        colour,
        event_opacity,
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
        let Some(&(mut min, mut max)) = bounds.get(&entity) else {
            continue;
        };
        if let Some((mount_min, mount_max)) = mount_bounds.filter(|_| is_self) {
            if quality == RetailCharacterShadowQuality::Normal {
                (min, max) = (mount_min, mount_max);
            } else {
                min = min.min(mount_min);
                max = max.max(mount_max);
            }
        }
        let body = root.and_then(|root| render_actors.get(root.0).ok());
        let switched_off = scene
            .as_ref()
            .zip(world_entity)
            .is_some_and(|(scene, actor)| shadow_switched_off(&scene.snapshot, actor.id));
        if !shown.get()
            || switched_off
            || world_entity
                .is_some_and(|actor| attached_casts_nothing(actor.id, self_id, &riders, quality))
            || caster.is_some_and(|caster| caster.casts_nothing)
            || body.is_some_and(FfxiRenderActor::body_without_motion)
        {
            continue;
        }
        let feet = transform.translation();
        if feet.y > eye.y + ABOVE_EYE_CUTOFF {
            continue;
        }
        let area = weather
            .as_deref()
            .zip(minutes)
            .and_then(|(weather, minutes)| {
                ground_memo
                    .lighting_at(&geom, feet)
                    .and_then(|ground| weather.sample_for_area(ground.area, minutes))
            });
        let light = body
            .and_then(FfxiRenderActor::shadow_point_light)
            .unwrap_or_else(|| actor_toward_light(area.as_ref(), zone_light));
        let dir = match shadow_light {
            Some(mut s) => s.advance(light, ticks),
            None => {
                let mut s = ShadowLight::default();
                let dir = s.advance(light, f32::MAX);
                commands.entity(entity).insert(s);
                dir
            }
        };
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
        // No shadow thins with the body: it is full until a routine colour's alpha byte is 0
        // (docs/ground-shadow-readings-reference-implement-084c-w392-20261225.json).
        if colour.is_some_and(RoutineActorColour::hides_body)
            || floor_casts_no_shadow(zone, terrain)
        {
            continue;
        }
        let drawn = box_corners(min, max);
        let coverage_gain = || {
            silhouette_coverage_gain(visibility.copied(), event_opacity.copied(), colour.copied())
        };
        if is_self || roster == Some(&RosterShadow::Silhouette) {
            silhouette.lay(&geom, feet, dir, &drawn);
            if is_self {
                silhouette.coverage_gain = Some(coverage_gain());
            }
        } else if attachments.chair == Some(entity) {
            chair.lay(&geom, feet, dir, &drawn);
            chair.coverage_gain = Some(coverage_gain());
        } else {
            let status = body.map_or(0, FfxiRenderActor::server_status);
            let corners = caster
                .and_then(|caster| caster.corners(status))
                .map_or(drawn, |corners| {
                    corners.map(|corner| transform.transform_point(corner))
                });
            let span = blob_span(&corners, dir);
            match blob_shape(
                taken_by_event,
                ground_memo.place_code_at(&geom, feet),
                takes_flat_quad(&corners, eye, forward),
            ) {
                BlobShape::None => {}
                BlobShape::FlatQuad => push_flat_quad(feet, span, &mut quad),
                BlobShape::Terrain => {
                    let uv_of = |rel: Vec3| rel.xz() / span + Vec2::splat(0.5);
                    push_terrain_triangles(&geom, feet, span * 0.5, uv_of, &mut blob);
                }
            }
        }
    }

    let blob_shown = write_shown_once(blob, &mut meshes, &entities.blob_mesh);
    let quad_shown = write_shown_once(quad, &mut meshes, &entities.quad_mesh);
    let silhouette_shown = silhouette.draw(
        &entities.silhouette,
        &mut meshes,
        &mut shadow_materials,
        &mut cameras,
    );
    let chair_shown = chair.draw(
        &entities.chair,
        &mut meshes,
        &mut shadow_materials,
        &mut cameras,
    );
    set_shown(
        &mut visibility,
        entities,
        blob_shown,
        quad_shown,
        silhouette_shown,
        chair_shown,
    );
}

/// The gain that restores full silhouette coverage from a body drawn at a partial opacity, by the
/// visibility decision, the event's opacity or a routine colour. The reference keeps the player's
/// shadow as dark under its translucent preview body as under the opaque one
/// (docs/ancestry-preview-retrial-survey-8d0c-w112-20261209.json), and while a routine colour
/// fades the body (docs/event-fade-shadow-paired-implement-c399-w48-20261224.json), a death
/// routine's colour included. A body at opacity 0 leaves no coverage to restore.
fn silhouette_coverage_gain(
    visibility: Option<ActorVisibility>,
    event: Option<CutsceneOpacity>,
    routine: Option<RoutineActorColour>,
) -> f32 {
    let drawn = visibility
        .filter(|v| v.translucent())
        .map_or(1.0, ActorVisibility::body_opacity)
        * event.map_or(1.0, CutsceneOpacity::blend_alpha)
        * routine.map_or(1.0, |colour| colour.drawn_opacity());
    if drawn > 0.0 {
        1.0 / drawn
    } else {
        1.0
    }
}

fn set_shown(
    visibility: &mut Query<&mut Visibility>,
    entities: &ShadowEntities,
    blob: bool,
    quad: bool,
    silhouette: bool,
    chair: bool,
) {
    for (entity, shown) in [
        (entities.blob, blob),
        (entities.quad, quad),
        (entities.silhouette.entity, silhouette),
        (entities.chair.entity, chair),
    ] {
        if let Ok(mut v) = visibility.get_mut(entity) {
            v.set_if_neq(if shown {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_translucent_body_keeps_its_shadow_at_full_coverage() {
        for visibility in [
            ActorVisibility::SelfTranslucent,
            ActorVisibility::SelfTranslucentNamed,
        ] {
            let body = visibility.body_opacity();
            assert!(
                (body * silhouette_coverage_gain(Some(visibility), None, None) - 1.0).abs() < 1e-6
            );
        }
        assert_eq!(
            silhouette_coverage_gain(Some(ActorVisibility::Shown), None, None),
            1.0
        );
        assert_eq!(silhouette_coverage_gain(None, None, None), 1.0);
    }

    #[test]
    fn an_event_fade_keeps_the_shadow_at_the_opaque_coverage() {
        assert_eq!(
            silhouette_coverage_gain(None, Some(CutsceneOpacity(1.0)), None),
            1.0
        );
        // The Ancestry Moogle's translucent display modes fade the player to 48 of 128.
        let faded = CutsceneOpacity(48.0 / 128.0);
        for visibility in [None, Some(ActorVisibility::SelfTranslucent)] {
            let body = faded.blend_alpha() * visibility.map_or(1.0, ActorVisibility::body_opacity);
            assert!(body < 1.0);
            let gain = silhouette_coverage_gain(visibility, Some(faded), None);
            assert!((body * gain - 1.0).abs() < 1e-6);
        }
        assert_eq!(
            silhouette_coverage_gain(None, Some(CutsceneOpacity(0.0)), None),
            1.0
        );
    }

    /// The routine colour `elapsed` frames into the Survival Guide departure: alpha 128 to 0
    /// over 30 frames (docs/event-fade-shadow-paired-implement-c399-w48-20261224.json).
    fn departing_colour(elapsed: f32, set_while_dead: bool) -> RoutineActorColour {
        let mut colour =
            RoutineActorColour::starting([128.0; 4], [128, 128, 128, 0], 30, set_while_dead);
        colour.elapsed_frames = elapsed;
        colour
    }

    #[test]
    fn a_routine_colour_fade_keeps_the_player_shadow_until_the_body_is_gone() {
        for elapsed in [0.0, 6.0, 15.0, 27.0, 29.0] {
            let colour = departing_colour(elapsed, false);
            assert!(!colour.hides_body(), "frame {elapsed}");
            let coverage = silhouette_coverage_gain(None, None, Some(colour));
            assert!(
                (colour.drawn_opacity() * coverage - 1.0).abs() < 1e-5,
                "frame {elapsed}: {coverage}"
            );
        }
        let gone = departing_colour(30.0, false);
        assert!(gone.hides_body());
        assert_eq!(silhouette_coverage_gain(None, None, Some(gone)), 1.0);
    }

    /// The reference's blob does not thin with the body
    /// (docs/ground-shadow-readings-reference-implement-084c-w392-20261225.json), for a death
    /// routine's colour as for any other. Alpha byte 102 is 0.8, 51 is 0.4, and 1 is the last
    /// that draws.
    #[test]
    fn a_routine_colour_keeps_another_actors_shadow_full_until_the_body_is_gone() {
        use bevy::ecs::system::RunSystemOnce;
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

    /// The silhouette is drawn from the lit body, so a death routine's fade must not reach it
    /// either.
    #[test]
    fn a_death_colour_fade_restores_the_silhouette_coverage() {
        for elapsed in [0.0, 15.0, 27.0, 29.0] {
            let dying = departing_colour(elapsed, true);
            let coverage = silhouette_coverage_gain(None, None, Some(dying));
            assert!(
                (dying.drawn_opacity() * coverage - 1.0).abs() < 1e-5,
                "frame {elapsed}: {coverage}"
            );
        }
    }

    /// Another player in `/sitchair` lays one patch, the same as standing
    /// (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json,
    /// "another player in /sitchair").
    #[test]
    fn another_players_chair_lays_no_shadow() {
        use bevy::ecs::system::RunSystemOnce;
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
    /// Under High rider and mount both cast (same record, "another player mounted, High"); the
    /// rod under High is not read and keeps its blob.
    #[test]
    fn another_players_rod_and_mounted_rider_lay_nothing_under_normal() {
        use bevy::ecs::system::RunSystemOnce;
        for attached in [
            kuluu_render_actors::fishing_rod::rod_actor_id(OTHER_ID),
            kuluu_render_actors::scene::mount_actor_id(OTHER_ID),
        ] {
            for (setting, patches) in [(SHADOWS_NORMAL, 1), (SHADOWS_HIGH, 2)] {
                let (mut world, quad) = flat_quad_world();
                set_shadows(&mut world, setting);
                let player = pc_in_the_quad(&mut world, SELF_ID);
                world.entity_mut(player).insert(IsSelf);
                pc_in_the_quad(&mut world, OTHER_ID);
                pc_in_the_quad(&mut world, attached);
                world.run_system_once(update_character_shadows).unwrap();
                assert_eq!(world.get::<Visibility>(quad), Some(&Visibility::Inherited));
                assert_eq!(
                    flat_quad_grays(&world).len(),
                    patches * QUAD_VERTICES,
                    "attached {attached:#x} setting {setting}"
                );
            }
        }
    }

    /// The player's chair darkens the ground in a draw of its own, so the overlap with the
    /// player's silhouette is darkened twice, under Normal and High
    /// (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json,
    /// "own player in /sitchair" and "own player in /sitchair, High").
    #[test]
    fn the_players_chair_lays_a_silhouette_in_a_draw_of_its_own() {
        use bevy::ecs::system::RunSystemOnce;
        use kuluu_render_actors::chair_seat::chair_actor_id;
        for setting in [SHADOWS_NORMAL, SHADOWS_HIGH] {
            let (mut world, quad) = flat_quad_world();
            set_shadows(&mut world, setting);
            lay_floor(&mut world);
            let player = actor_at_origin(&mut world, SELF_ID, 1.0).0;
            world.entity_mut(player).insert(IsSelf);
            actor_at_origin(&mut world, chair_actor_id(SELF_ID), 0.5);
            world.run_system_once(update_character_shadows).unwrap();

            assert_eq!(world.get::<Visibility>(quad), Some(&Visibility::Hidden));
            let entities = world.resource::<CharacterShadowAssets>().ready.as_ref();
            let entities = entities.expect("entities");
            assert_eq!(
                world.get::<Visibility>(entities.blob),
                Some(&Visibility::Hidden),
                "the chair lays no blob"
            );
            for draw in [&entities.silhouette, &entities.chair] {
                assert_eq!(
                    world.get::<Visibility>(draw.entity),
                    Some(&Visibility::Inherited)
                );
                assert!(world.get::<Camera>(draw.camera).unwrap().is_active);
            }
            let distance = |camera| world.get::<Transform>(camera).unwrap().translation.length();
            assert!(
                distance(entities.chair.camera) < distance(entities.silhouette.camera),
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
        use bevy::ecs::system::RunSystemOnce;
        use kuluu_render_actors::chair_seat::chair_actor_id;
        let mut world = World::new();
        let (player, player_mesh) = actor_at_origin(&mut world, SELF_ID, 1.0);
        world.entity_mut(player).insert(IsSelf);
        let chair_mesh = actor_at_origin(&mut world, chair_actor_id(SELF_ID), 1.0).1;
        let other_chair_mesh = actor_at_origin(&mut world, chair_actor_id(OTHER_ID), 1.0).1;
        world.run_system_once(tag_silhouette_meshes).unwrap();
        let on = |mesh, layer| {
            world
                .get::<RenderLayers>(mesh)
                .is_some_and(|l| l.intersects(&RenderLayers::layer(layer)))
        };
        assert!(on(player_mesh, CHARACTER_SHADOW_LAYER));
        assert!(!on(player_mesh, CHAIR_SHADOW_LAYER));
        assert!(on(chair_mesh, CHAIR_SHADOW_LAYER));
        assert!(on(chair_mesh, 0), "the chair still draws in the world");
        assert!(!on(chair_mesh, CHARACTER_SHADOW_LAYER));
        assert!(!on(other_chair_mesh, CHAIR_SHADOW_LAYER));
        assert!(!on(other_chair_mesh, CHARACTER_SHADOW_LAYER));
    }

    /// The mounted player's silhouette is the mount's alone under Normal, framed by the mount's
    /// box, and rider with mount under High
    /// (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json,
    /// "own chocobo, low sun, overhead camera" and "own chocobo, low sun, High").
    #[test]
    fn the_mounted_player_is_framed_by_the_mount_alone_under_normal() {
        use bevy::ecs::system::RunSystemOnce;
        // A rider box wider than the mount box, so the frame tells which boxes it took.
        const RIDER_HALF: f32 = 3.0;
        const MOUNT_HALF: f32 = 1.0;
        for (setting, framed_half) in [(SHADOWS_NORMAL, MOUNT_HALF), (SHADOWS_HIGH, RIDER_HALF)] {
            let (mut world, _) = flat_quad_world();
            set_shadows(&mut world, setting);
            lay_floor(&mut world);
            let player = actor_at_origin(&mut world, SELF_ID, RIDER_HALF).0;
            world.entity_mut(player).insert(IsSelf);
            actor_at_origin(
                &mut world,
                kuluu_render_actors::scene::mount_actor_id(SELF_ID),
                MOUNT_HALF,
            );
            world.run_system_once(update_character_shadows).unwrap();

            let entities = world.resource::<CharacterShadowAssets>().ready.as_ref();
            let camera = entities.expect("entities").silhouette.camera;
            let extent = world.get::<Transform>(camera).unwrap().translation.length()
                / SILHOUETTE_DISTANCE_PER_MSS;
            // The light is overhead, so the extent is near the box's width.
            assert!(
                (extent / (2.0 * framed_half) - 1.0).abs() < 0.05,
                "setting {setting}: {extent}"
            );
        }
    }

    const SELF_ID: u32 = 7;
    const OTHER_ID: u32 = 8;
    const SHADOWS_HIGH: u16 = 0;
    const SHADOWS_NORMAL: u16 = 1;
    const QUAD_VERTICES: usize = 6;

    fn set_shadows(world: &mut World, setting: u16) {
        let mut values = ConfigFieldValues::default();
        values.set(SHADOW_QUALITY_KEY, setting);
        world.insert_resource(values);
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
        let actor = world
            .spawn((
                ShadowCaster::default(),
                world_pc(id),
                GlobalTransform::IDENTITY,
                InheritedVisibility::VISIBLE,
            ))
            .id();
        let mesh = world
            .spawn((
                FfxiActorMeshChild,
                Aabb::from_min_max(Vec3::splat(-half), Vec3::splat(half)),
                GlobalTransform::IDENTITY,
                InheritedVisibility::VISIBLE,
                ChildOf(actor),
            ))
            .id();
        (actor, mesh)
    }

    /// One floor triangle at height 0 around the origin, so a silhouette has ground to lie on.
    fn lay_floor(world: &mut World) {
        let mut block = kuluu_render_gfx::dat_mzb::MzbCollisionBlock::default();
        block.positions = vec![
            Vec3::new(-24.0, 0.0, -24.0),
            Vec3::new(-24.0, 0.0, 40.0),
            Vec3::new(40.0, 0.0, -24.0),
        ];
        block.indices = vec![0, 1, 2];
        block.tri_normals = vec![Vec3::Y];
        for cx in -2..=1 {
            for cz in -2..=1 {
                block.cell_index.insert((cx, cz), vec![0]);
            }
        }
        world.insert_resource(MzbCollisionGeometry::from_block(block));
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
        use bevy::ecs::system::RunSystemOnce;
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
        use bevy::ecs::system::RunSystemOnce;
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
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let [blob_mesh, quad_mesh, silhouette_mesh, chair_mesh] =
            std::array::from_fn(|_| meshes.add(shadow_mesh()));
        world.spawn((
            crate::camera::OperatorCamera,
            ZoneViewCamera,
            GlobalTransform::default(),
        ));
        let [blob, quad, silhouette, chair] =
            std::array::from_fn(|_| world.spawn(Visibility::Hidden).id());
        let [camera, chair_camera] =
            std::array::from_fn(|_| world.spawn((Camera::default(), Transform::default())).id());
        world.insert_resource(CharacterShadowAssets {
            ready: Some(ShadowEntities {
                blob_mesh,
                blob,
                quad_mesh,
                quad,
                silhouette: SilhouetteDraw {
                    mesh: silhouette_mesh,
                    entity: silhouette,
                    material: Handle::default(),
                    camera,
                },
                chair: SilhouetteDraw {
                    mesh: chair_mesh,
                    entity: chair,
                    material: Handle::default(),
                    camera: chair_camera,
                },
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
    fn shadows_off_hides_the_shadow_and_stops_the_camera() {
        use bevy::ecs::system::RunSystemOnce;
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
        let camera = world.resource::<CharacterShadowAssets>();
        let camera = camera.ready.as_ref().expect("entities").silhouette.camera;
        for (value, expected) in [
            (1, Visibility::Inherited),
            (2, Visibility::Hidden),
            (1, Visibility::Inherited),
            (0, Visibility::Inherited),
        ] {
            world
                .resource_mut::<ConfigFieldValues>()
                .set(SHADOW_QUALITY_KEY, value);
            world.get_mut::<Camera>(camera).unwrap().is_active = true;
            world.run_system_once(update_character_shadows).unwrap();
            assert_eq!(world.get::<Visibility>(quad), Some(&expected), "{value}");
            assert!(!world.get::<Camera>(camera).unwrap().is_active, "{value}");
        }
        assert_eq!(world.resource::<GraphicsSettings>(), &settings);
    }

    #[test]
    fn a_switched_off_shadow_returns_when_the_bit_clears() {
        use bevy::ecs::system::RunSystemOnce;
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
        use bevy::ecs::system::RunSystemOnce;
        for setting in [SHADOWS_NORMAL, SHADOWS_HIGH] {
            let (mut world, quad) = flat_quad_world();
            set_shadows(&mut world, setting);
            let player = pc_in_the_quad(&mut world, SELF_ID);
            world.entity_mut(player).insert(IsSelf);
            pc_in_the_quad(
                &mut world,
                kuluu_render_actors::fishing_rod::rod_actor_id(SELF_ID),
            );
            world.run_system_once(update_character_shadows).unwrap();
            assert_eq!(world.get::<Visibility>(quad), Some(&Visibility::Hidden));
        }
    }

    /// Mounted, the rider leaves the silhouette under Normal and stays in it under High
    /// (docs/ground-shadow-attached-readings-reference-implement-084c-w418-20261225.json,
    /// "own chocobo, low sun, overhead camera" and "own chocobo, low sun, High").
    #[test]
    fn the_ridden_mount_and_own_rod_join_the_self_silhouette() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let actor = |world: &mut World, id: u32, is_self: bool| {
            let mut entity = world.spawn((
                BakedActor {
                    min_mesh_y: 0.0,
                    actor_height: 1.0,
                    skeleton_span: None,
                },
                WorldEntity {
                    id,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
            ));
            if is_self {
                entity.insert(IsSelf);
            }
            let actor = entity.id();
            world.spawn((FfxiActorMeshChild, ChildOf(actor))).id()
        };
        let self_mesh = actor(&mut world, 7, true);
        let mount_mesh = actor(
            &mut world,
            kuluu_render_actors::scene::mount_actor_id(7),
            false,
        );
        let other_mount_mesh = actor(
            &mut world,
            kuluu_render_actors::scene::mount_actor_id(8),
            false,
        );
        let self_rod_mesh = actor(
            &mut world,
            kuluu_render_actors::fishing_rod::rod_actor_id(7),
            false,
        );
        let other_rod_mesh = actor(
            &mut world,
            kuluu_render_actors::fishing_rod::rod_actor_id(8),
            false,
        );
        world.run_system_once(tag_silhouette_meshes).unwrap();
        let tagged = |world: &World, mesh: Entity| {
            world
                .get::<RenderLayers>(mesh)
                .is_some_and(|l| l.intersects(&RenderLayers::layer(CHARACTER_SHADOW_LAYER)))
        };
        assert!(!tagged(&world, self_mesh), "a mounted rider casts nothing");
        assert!(tagged(&world, mount_mesh));
        assert!(!tagged(&world, other_mount_mesh));
        assert!(tagged(&world, self_rod_mesh));
        assert!(!tagged(&world, other_rod_mesh));

        set_shadows(&mut world, SHADOWS_HIGH);
        world.run_system_once(tag_silhouette_meshes).unwrap();
        assert!(tagged(&world, self_mesh));
        assert!(tagged(&world, mount_mesh));
    }

    #[test]
    fn only_the_designated_roster_actor_casts_the_silhouette() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let slots = [7, 2, 0];
        let meshes = slots.map(|slot| {
            let actor = world.spawn(RosterShadow::for_slot(slot)).id();
            world.spawn((FfxiActorMeshChild, ChildOf(actor))).id()
        });
        world.run_system_once(tag_silhouette_meshes).unwrap();
        for (slot, mesh) in slots.into_iter().zip(meshes) {
            let tagged = world.get::<RenderLayers>(mesh).is_some_and(|layers| {
                layers.intersects(&RenderLayers::layer(CHARACTER_SHADOW_LAYER))
            });
            assert_eq!(tagged, slot == 0);
        }
    }

    #[test]
    fn the_enhanced_shadow_map_owner_hides_the_baseline_shadow() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<MzbCollisionGeometry>();
        world.insert_resource(kuluu_render_core::graphics_settings::GraphicsSettings {
            character_shadow_cast: true,
            ..default()
        });
        world.insert_resource(kuluu_render_gfx::graphics::enhanced::EnhancedGraphicsOwners::all());
        world.spawn((crate::camera::OperatorCamera, GlobalTransform::default()));
        let blob = world.spawn(Visibility::Inherited).id();
        let quad = world.spawn(Visibility::Inherited).id();
        let silhouette = world.spawn(Visibility::Inherited).id();
        let chair = world.spawn(Visibility::Inherited).id();
        let camera = world.spawn((Camera::default(), Transform::default())).id();
        let chair_camera = world.spawn((Camera::default(), Transform::default())).id();
        world.init_resource::<Assets<CharacterShadowMaterial>>();
        world.insert_resource(CharacterShadowAssets {
            ready: Some(ShadowEntities {
                blob_mesh: Handle::default(),
                blob,
                quad_mesh: Handle::default(),
                quad,
                silhouette: SilhouetteDraw {
                    mesh: Handle::default(),
                    entity: silhouette,
                    material: Handle::default(),
                    camera,
                },
                chair: SilhouetteDraw {
                    mesh: Handle::default(),
                    entity: chair,
                    material: Handle::default(),
                    camera: chair_camera,
                },
            }),
            tried: true,
        });
        world.run_system_once(update_character_shadows).unwrap();
        assert_eq!(world.get::<Visibility>(blob), Some(&Visibility::Hidden));
        assert_eq!(world.get::<Visibility>(quad), Some(&Visibility::Hidden));
        assert_eq!(
            world.get::<Visibility>(silhouette),
            Some(&Visibility::Hidden)
        );
        assert_eq!(world.get::<Visibility>(chair), Some(&Visibility::Hidden));
        assert!(!world.get::<Camera>(camera).unwrap().is_active);
        assert!(!world.get::<Camera>(chair_camera).unwrap().is_active);
    }

    #[test]
    fn the_model_light_steers_the_shadow_even_with_a_dark_sun() {
        use bevy::ecs::system::RunSystemOnce;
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
        use bevy::ecs::system::RunSystemOnce;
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
        for coplanar in [true, false] {
            let material = CharacterShadowMaterial {
                texture: Handle::default(),
                params: Vec4::ZERO,
                coplanar,
            };
            assert_eq!(Material::depth_bias(&material), GROUND_SHADOW_SORT_BIAS);
        }
    }

    #[test]
    fn only_ground_triangles_take_the_slope_bias() {
        assert_eq!(depth_bias(false).slope_scale, 0.0);
        assert_eq!(depth_bias(true).slope_scale, 1.0);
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
        use bevy::ecs::system::RunSystemOnce;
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
