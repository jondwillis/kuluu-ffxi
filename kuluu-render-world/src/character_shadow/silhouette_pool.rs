//! The silhouettes of the ground shadows: one slot for each actor that casts one.
//!
//! A slot owns a render layer, a camera, a target, a material and a ground mesh. The shadow
//! pass hands [`SilhouettePool::hold`] the actors that cast in this frame, so a slot is free
//! again as soon as its actor despawns, leaves the view or changes to a blob. A free slot keeps
//! its entities for the next actor, with the camera stopped and the ground mesh hidden.

use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::{ClearColorConfig, RenderTarget};
use bevy::image::ImageFilterMode;
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};

use kuluu_render_actors::actor_arrival::HiddenBodyShadow;
use kuluu_render_actors::actor_visibility::ActorVisibility;
use kuluu_render_actors::ffxi_actor_render::{FfxiActorMeshChild, FfxiRenderRoot};
use kuluu_render_gfx::dat_mzb::MzbCollisionGeometry;
use kuluu_render_gfx::skinned_ffxi_material::FfxiSkinnedMaterial;

use super::{
    clamped_sampler, light_view_extent, push_ground_triangles, silhouette_gray, spawn_ground_mesh,
    write_shown_once, CharacterShadowMaterial, ShadowCast, ShadowMeshData, MIN_MSS,
    SILHOUETTE_DARKENING_GAIN,
};

/// How many actors can cast a silhouette in one frame: 25 actors, the player with its mount, rod
/// and chair, and three spare. Each held slot costs a camera pass and about 2 MiB of colour and
/// depth, or [`own_silhouette_texels`] squared times 8 bytes for the player's own. The reference
/// has no such limit, so with more casters in view the farthest keep the blob or quad they have
/// under Normal.
pub(super) const SILHOUETTE_SLOT_LIMIT: usize = 32;

/// The render layer of the first slot. The layers below it belong to the world, the preview, the
/// gizmos, the minimap bake and the name plates. Every slot's layer has to stay below 64, the
/// limit of `RenderLayers::layer`.
const FIRST_SLOT_LAYER: usize = 5;

/// The silhouette cameras run before every view that samples their targets. Each has a target of
/// its own, so they can share one order.
const SILHOUETTE_CAMERA_ORDER: isize = -3;

/// The side of the target of every silhouette that is not the player's own.
const SILHOUETTE_TEXELS: u32 = 512;

/// The largest target side of the player's own silhouettes: a Kuluu memory bound of 32 MiB of
/// colour and depth each.
const OWN_SILHOUETTE_TEXELS_MAX: u32 = 2048;

/// The silhouette spans `2.4 * mss` (`ShadowRenderer::Render`).
const SILHOUETTE_SPAN_PER_MSS: f32 = 2.4;
/// The silhouette camera: `pi/16` field of view, `12 * mss` from the feet, on the side away from
/// the light. It looks up along the light, so a part draws smaller the higher it is
/// (docs/shadow-map-cell-light-fade-rules-static-read-implement-084c-w715-20261226.json, `silhouette_camera`).
const SILHOUETTE_FOV: f32 = PI / 16.0;
pub(super) const SILHOUETTE_DISTANCE_PER_MSS: f32 = 12.0;

/// The side of the ground cells that bound a silhouette under High
/// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json, `ground_limit`).
const GROUND_CELL: f32 = 4.0;

/// The target side of the player's own silhouettes, from the size of the 3D scene view. The
/// reference's silhouette target has that size
/// (docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json, `silhouette_quality`);
/// 512 texels leave a held rod's line under one texel wide. The side is the view's longer one,
/// so neither axis is coarser than the reference's and the frame stays square.
pub(super) fn own_silhouette_texels(scene_view: Option<UVec2>) -> u32 {
    scene_view.map_or(SILHOUETTE_TEXELS, |size| {
        size.max_element()
            .clamp(SILHOUETTE_TEXELS, OWN_SILHOUETTE_TEXELS_MAX)
    })
}

/// The `mss` that sizes a silhouette's frame and places its camera: the box's own, or more when
/// part of the box would fall outside a frame centred on `feet`. A held rod stands away from the
/// feet of its actor; a box around the feet never widens its frame.
fn framing_extent(feet: Vec3, dir: Vec3, corners: &[Vec3; 8]) -> f32 {
    let toward = dir.normalize_or_zero();
    let right = Vec3::Y.cross(toward).try_normalize().unwrap_or(Vec3::X);
    let up = toward.cross(right);
    let edge = (SILHOUETTE_FOV * 0.5).tan();
    corners
        .iter()
        .map(|corner| {
            let rel = *corner - feet;
            let across = rel.dot(right).abs().max(rel.dot(up).abs());
            (across / edge - rel.dot(toward)) / SILHOUETTE_DISTANCE_PER_MSS
        })
        .fold(light_view_extent(corners, dir), f32::max)
        .max(MIN_MSS)
}

fn slot_layer(index: usize) -> usize {
    FIRST_SLOT_LAYER + index
}

/// How far from the feet a silhouette may lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SilhouetteReach {
    /// Every ground triangle under the frame. The edge texels of the target carry on past the
    /// frame, on the parts of those triangles that lie outside it.
    Frame,
    /// Inside the frame only, on the triangles that touch the 3 x 3 ground cells at the feet.
    FeetCells,
}

/// The corners, in x and z, of the 3 x 3 ground cells around `feet`.
fn feet_cells(feet: Vec3) -> (Vec2, Vec2) {
    let cell = (feet.xz() / GROUND_CELL).floor();
    (
        (cell - Vec2::ONE) * GROUND_CELL,
        (cell + Vec2::splat(2.0)) * GROUND_CELL,
    )
}

/// Whether a triangle's bounds in x and z share area with the box from `lo` to `hi`.
fn triangle_touches(tri: &[Vec3; 3], lo: Vec2, hi: Vec2) -> bool {
    let [a, b, c] = tri.map(|v| v.xz());
    a.min(b).min(c).cmplt(hi).all() && a.max(b).max(c).cmpgt(lo).all()
}

/// What one silhouette draw takes this frame.
pub(super) struct SilhouetteFrame {
    ground: ShadowMeshData,
    view: Transform,
    reach: SilhouetteReach,
    /// The side of the target that takes the coverage.
    texels: u32,
}

impl SilhouetteFrame {
    pub(super) fn with_texels(self, texels: u32) -> Self {
        Self { texels, ..self }
    }

    /// Frames the box `corners` from the light and lays the ground that takes the silhouette.
    /// `None` when no ground is near enough to take it.
    pub(super) fn lay(
        geom: &MzbCollisionGeometry,
        feet: Vec3,
        dir: Vec3,
        corners: &[Vec3; 8],
        reach: SilhouetteReach,
    ) -> Option<Self> {
        let extent = framing_extent(feet, dir, corners);
        let span = SILHOUETTE_SPAN_PER_MSS * extent;
        let view = Transform::from_translation(feet - dir * SILHOUETTE_DISTANCE_PER_MSS * extent)
            .looking_at(feet, Vec3::Y);
        let right = view.right().as_vec3();
        let away = view
            .up()
            .as_vec3()
            .with_y(0.0)
            .try_normalize()
            .unwrap_or(-dir.with_y(0.0));
        let uv_of = |rel: Vec3| Vec2::new(0.5 + rel.dot(right) / span, 0.5 - rel.dot(away) / span);

        let half = Vec2::splat(span * 0.5);
        let (mut min, mut max) = (feet.xz() - half, feet.xz() + half);
        let cells = (reach == SilhouetteReach::FeetCells).then(|| feet_cells(feet));
        if let Some((lo, hi)) = cells {
            min = min.max(lo);
            max = max.min(hi);
        }
        let mut ground = ShadowMeshData::default();
        push_ground_triangles(
            geom,
            feet,
            (min, max),
            |tri| cells.is_none_or(|(lo, hi)| triangle_touches(tri, lo, hi)),
            uv_of,
            silhouette_gray,
            &mut ground,
        );
        (!ground.positions.is_empty()).then_some(Self {
            ground,
            view,
            reach,
            texels: SILHOUETTE_TEXELS,
        })
    }

    /// Writes the frame into `draw` and returns whether its ground mesh shows.
    fn draw(
        self,
        draw: &mut SilhouetteDraw,
        commands: &mut Commands,
        images: &mut Assets<Image>,
        meshes: &mut ResMut<Assets<Mesh>>,
        materials: &mut ResMut<Assets<CharacterShadowMaterial>>,
        cameras: &mut Query<(&mut Camera, &mut Transform, &mut GlobalTransform)>,
    ) -> bool {
        let inside_only = match self.reach {
            SilhouetteReach::Frame => 0.0,
            SilhouetteReach::FeetCells => 1.0,
        };
        if materials
            .get(&draw.material)
            .is_some_and(|material| material.params.w != inside_only)
        {
            if let Some(mut material) = materials.get_mut(&draw.material) {
                material.params.w = inside_only;
            }
        }
        if draw.texels != self.texels {
            let target = images.add(silhouette_target(self.texels));
            if let Some(mut material) = materials.get_mut(&draw.material) {
                material.texture = target.clone();
            }
            commands
                .entity(draw.camera)
                .try_insert(RenderTarget::Image(target.into()));
            draw.texels = self.texels;
        }
        let shown = write_shown_once(self.ground, meshes, &draw.mesh);
        if let Ok((mut camera, mut transform, mut global)) = cameras.get_mut(draw.camera) {
            if camera.is_active != shown {
                camera.is_active = shown;
            }
            transform.set_if_neq(self.view);
            // Transforms have propagated for this frame. Without this write a slot that changes
            // actor would draw the new one from the old one's place for a frame.
            global.set_if_neq(GlobalTransform::from(self.view));
        }
        shown
    }
}

/// One silhouette darkening: the camera that draws its coverage and the ground mesh that
/// takes it.
pub(super) struct SilhouetteDraw {
    mesh: Handle<Mesh>,
    pub(super) entity: Entity,
    material: Handle<CharacterShadowMaterial>,
    pub(super) camera: Entity,
    /// The side of the camera's target.
    texels: u32,
}

impl SilhouetteDraw {
    fn spawn(
        layer: usize,
        commands: &mut Commands,
        images: &mut Assets<Image>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<CharacterShadowMaterial>,
    ) -> Self {
        let target = images.add(silhouette_target(SILHOUETTE_TEXELS));
        let material = materials.add(CharacterShadowMaterial {
            texture: target.clone(),
            params: Vec4::new(1.0, SILHOUETTE_DARKENING_GAIN, 0.0, 0.0),
        });
        let (mesh, entity) = spawn_ground_mesh(commands, meshes, material.clone());
        // Renders only its own layer; cleared to transparent so alpha is coverage.
        let camera = commands
            .spawn((
                Camera3d::default(),
                Camera {
                    order: SILHOUETTE_CAMERA_ORDER,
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
        Self {
            mesh,
            entity,
            material,
            camera,
            texels: SILHOUETTE_TEXELS,
        }
    }
}

fn silhouette_target(texels: u32) -> Image {
    let mut image = Image::new_fill(
        Extent3d {
            width: texels,
            height: texels,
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

/// An actor that casts a silhouette in this frame.
pub(super) struct SilhouetteRequest {
    /// The actor that keeps the slot from frame to frame.
    pub(super) holder: Entity,
    /// The actors whose meshes the silhouette is drawn from.
    pub(super) members: Vec<Entity>,
    /// The player and its attached models take their slots before every other actor.
    pub(super) own: bool,
    /// From the eye, in yalms.
    pub(super) distance: f32,
    pub(super) frame: SilhouetteFrame,
    /// What the actor casts when no slot is left for it.
    pub(super) fallback: ShadowCast,
}

#[derive(Default)]
pub(super) struct SilhouetteSlot {
    pub(super) holder: Option<Entity>,
    /// Set by [`SilhouettePool::hold`] and used up by [`draw_silhouette_slots`].
    frame: Option<SilhouetteFrame>,
    /// Absent until [`spawn_silhouette_slots`] has met the slot.
    pub(super) draw: Option<SilhouetteDraw>,
}

/// The silhouette slots. It grows to the most silhouettes that one frame has needed, up to
/// [`SILHOUETTE_SLOT_LIMIT`].
#[derive(Resource, Default)]
pub(super) struct SilhouettePool {
    pub(super) slots: Vec<SilhouetteSlot>,
    /// The render layer on which each casting actor's meshes are drawn for its silhouette.
    layers: HashMap<Entity, usize>,
}

impl SilhouettePool {
    /// Gives each request a slot and frees every slot whose holder made none. A holder keeps its
    /// slot. Requests past the limit get none, and their fallbacks are returned.
    pub(super) fn hold(&mut self, mut requests: Vec<SilhouetteRequest>) -> Vec<ShadowCast> {
        requests.sort_by(|a, b| {
            b.own
                .cmp(&a.own)
                .then(a.distance.total_cmp(&b.distance))
                .then(a.holder.cmp(&b.holder))
        });
        let beyond = requests.split_off(requests.len().min(SILHOUETTE_SLOT_LIMIT));

        let holders: HashSet<Entity> = requests.iter().map(|request| request.holder).collect();
        for slot in &mut self.slots {
            if slot.holder.is_some_and(|holder| !holders.contains(&holder)) {
                slot.holder = None;
                slot.frame = None;
            }
        }
        self.layers.clear();
        for request in requests {
            let index = self.slot_for(request.holder);
            for member in request.members {
                self.layers.insert(member, slot_layer(index));
            }
            let slot = &mut self.slots[index];
            slot.holder = Some(request.holder);
            slot.frame = Some(request.frame);
        }
        beyond.into_iter().map(|request| request.fallback).collect()
    }

    pub(super) fn free_all(&mut self) {
        self.hold(Vec::new());
    }

    /// The slot `holder` has, else a free one, else a new one.
    fn slot_for(&mut self, holder: Entity) -> usize {
        let find = |wanted: Option<Entity>| self.slots.iter().position(|s| s.holder == wanted);
        if let Some(index) = find(Some(holder)).or_else(|| find(None)) {
            return index;
        }
        self.slots.push(SilhouetteSlot::default());
        self.slots.len() - 1
    }
}

/// Spawns the camera, target, material and ground mesh of each slot that has none yet.
pub(super) fn spawn_silhouette_slots(
    mut commands: Commands,
    mut pool: ResMut<SilhouettePool>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<CharacterShadowMaterial>>,
) {
    if pool.slots.iter().all(|slot| slot.draw.is_some()) {
        return;
    }
    for (index, slot) in pool.slots.iter_mut().enumerate() {
        if slot.draw.is_none() {
            slot.draw = Some(SilhouetteDraw::spawn(
                slot_layer(index),
                &mut commands,
                &mut images,
                &mut meshes,
                &mut materials,
            ));
        }
    }
}

/// Draws each held slot's frame, and stops the camera and hides the ground mesh of the others.
pub(super) fn draw_silhouette_slots(
    mut commands: Commands,
    mut pool: ResMut<SilhouettePool>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<CharacterShadowMaterial>>,
    mut cameras: Query<(&mut Camera, &mut Transform, &mut GlobalTransform)>,
    mut visibility: Query<&mut Visibility>,
) {
    for slot in &mut pool.slots {
        let Some(draw) = &mut slot.draw else {
            continue;
        };
        let shown = match slot.frame.take() {
            Some(frame) => frame.draw(
                draw,
                &mut commands,
                &mut images,
                &mut meshes,
                &mut materials,
                &mut cameras,
            ),
            None => {
                if let Ok((mut camera, _, _)) = cameras.get_mut(draw.camera) {
                    if camera.is_active {
                        camera.is_active = false;
                    }
                }
                false
            }
        };
        super::set_shown(&mut visibility, draw.entity, shown);
    }
}

/// Marks the ground mesh of a translucent body's silhouette, so it draws after that body, and
/// unmarks a mesh whose holder is no longer translucent.
pub(super) fn mark_hidden_body_shadows(
    mut commands: Commands,
    pool: Res<SilhouettePool>,
    holders: Query<(&ActorVisibility, &FfxiRenderRoot)>,
    marked: Query<&HiddenBodyShadow>,
) {
    for slot in &pool.slots {
        let Some(draw) = &slot.draw else {
            continue;
        };
        let wanted = slot
            .holder
            .and_then(|holder| holders.get(holder).ok())
            .filter(|(visibility, _)| visibility.translucent())
            .map(|(_, root)| HiddenBodyShadow { actor_root: root.0 });
        if marked.get(draw.entity).ok().copied() == wanted {
            continue;
        }
        let mut mesh = commands.entity(draw.entity);
        match wanted {
            Some(marker) => mesh.try_insert(marker),
            None => mesh.try_remove::<HiddenBodyShadow>(),
        };
    }
}

/// The shared material of the silhouette capture draws. Created on first use.
#[derive(Resource, Default)]
pub(super) struct SilhouetteCasterMaterial(pub(super) Option<Handle<FfxiSkinnedMaterial>>);

/// Marks the capture draw of one actor mesh part: a child of the part on its slot's layer with
/// the solid, unlit, untextured material.
#[derive(Component)]
pub(super) struct SilhouetteCaster;

/// Gives each casting actor's mesh parts a capture draw on the slot's layer, and removes the
/// capture draw of every part that does not cast.
///
/// The capture draw is a child of the part, so it follows the part's transform, visibility and
/// despawn. It shares the part's instance record through its [`MeshTag`], so the silhouette
/// vertex stage reads the same skinning as the body. The body's own draw stays on the world
/// layer: its texture alpha and opacity must not reach the silhouette.
pub(super) fn place_silhouette_casters(
    mut commands: Commands,
    pool: Res<SilhouettePool>,
    mut caster_material: ResMut<SilhouetteCasterMaterial>,
    mut materials: ResMut<Assets<FfxiSkinnedMaterial>>,
    parts: Query<(Entity, Option<&Mesh3d>, Option<&MeshTag>), With<FfxiActorMeshChild>>,
    parents: Query<&ChildOf>,
    casters: Query<
        (
            Entity,
            &ChildOf,
            &Mesh3d,
            Option<&MeshTag>,
            &RenderLayers,
            &MeshMaterial3d<FfxiSkinnedMaterial>,
        ),
        With<SilhouetteCaster>,
    >,
) {
    let mut existing: HashMap<Entity, Entity> = casters
        .iter()
        .map(|(caster, parent, ..)| (parent.parent(), caster))
        .collect();
    let material = |caster_material: &mut SilhouetteCasterMaterial,
                    materials: &mut Assets<FfxiSkinnedMaterial>| {
        if let Some(handle) = &caster_material.0 {
            if materials.contains(handle) {
                return handle.clone();
            }
        }
        let handle = materials.add(FfxiSkinnedMaterial::silhouette_caster());
        caster_material.0 = Some(handle.clone());
        handle
    };
    for (part, mesh, tag) in &parts {
        let wanted = parents
            .iter_ancestors(part)
            .find_map(|actor| pool.layers.get(&actor).copied());
        let Some(layer) = wanted else {
            if let Some(caster) = existing.remove(&part) {
                commands.entity(caster).try_despawn();
            }
            continue;
        };
        let layers = RenderLayers::layer(layer);
        let material = material(&mut caster_material, &mut materials);
        match existing.remove(&part) {
            Some(caster) => {
                let Ok((_, _, old_mesh, old_tag, old_layers, old_material)) = casters.get(caster)
                else {
                    continue;
                };
                if *old_layers != layers {
                    commands.entity(caster).insert(layers);
                }
                if let Some(mesh) = mesh {
                    if old_mesh.0 != mesh.0 {
                        commands.entity(caster).insert(Mesh3d(mesh.0.clone()));
                    }
                }
                if let Some(tag) = tag {
                    if old_tag != Some(tag) {
                        commands.entity(caster).insert(tag.clone());
                    }
                }
                if old_material.0 != material {
                    commands.entity(caster).insert(MeshMaterial3d(material));
                }
            }
            None => {
                let mut draw = commands.spawn((
                    Mesh3d(mesh.cloned().unwrap_or_default().0),
                    MeshMaterial3d(material),
                    Transform::IDENTITY,
                    NoFrustumCulling,
                    NotShadowCaster,
                    layers,
                    SilhouetteCaster,
                    ChildOf(part),
                ));
                if let Some(tag) = tag {
                    draw.insert(tag.clone());
                }
            }
        }
    }
    for (_, caster) in existing {
        commands.entity(caster).try_despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render_actors::scene::box_corners;
    use kuluu_render_gfx::dat_mzb::MzbCollisionBlock;

    /// A level floor of one-yalm tiles from -12 to 12 in x and z.
    fn tiled_floor() -> MzbCollisionGeometry {
        const HALF_TILES: i32 = 12;
        let mut block = MzbCollisionBlock::default();
        for x in -HALF_TILES..HALF_TILES {
            for z in -HALF_TILES..HALF_TILES {
                let at = |dx: i32, dz: i32| Vec3::new((x + dx) as f32, 0.0, (z + dz) as f32);
                let cell = (Vec2::new(x as f32, z as f32)
                    / kuluu_render_gfx::dat_mzb::MZB_GRID_CELL)
                    .floor()
                    .as_ivec2();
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
                    let ids = block.cell_index.entry((cell.x, cell.y)).or_default();
                    ids.push(triangle);
                }
            }
        }
        MzbCollisionGeometry::from_block(block)
    }

    fn cube(half: f32) -> [Vec3; 8] {
        box_corners(Vec3::splat(-half), Vec3::splat(half))
    }

    fn frame(geom: &MzbCollisionGeometry, half: f32, reach: SilhouetteReach) -> SilhouetteFrame {
        SilhouetteFrame::lay(geom, Vec3::ZERO, Vec3::Y, &cube(half), reach).expect("ground")
    }

    fn request(geom: &MzbCollisionGeometry, holder: Entity, distance: f32) -> SilhouetteRequest {
        SilhouetteRequest {
            holder,
            members: vec![holder],
            own: false,
            distance,
            frame: frame(geom, 0.5, SilhouetteReach::FeetCells),
            fallback: ShadowCast {
                feet: Vec3::X * distance,
                dir: Vec3::Y,
                corners: cube(0.5),
                no_blob: false,
            },
        }
    }

    fn holders(pool: &SilhouettePool) -> Vec<Option<Entity>> {
        pool.slots.iter().map(|slot| slot.holder).collect()
    }

    fn actors<const N: usize>() -> [Entity; N] {
        let mut world = World::new();
        std::array::from_fn(|_| world.spawn_empty().id())
    }

    #[test]
    fn a_large_silhouette_lies_on_the_nine_cells_at_the_feet() {
        let geom = tiled_floor();
        // An extent of 20 yalms, so the frame is 48 wide.
        let bounded = frame(&geom, 10.0, SilhouetteReach::FeetCells);
        let mut span = (f32::MAX, f32::MIN);
        for [x, _, z] in &bounded.ground.positions {
            for v in [*x, *z] {
                assert!((-GROUND_CELL..=2.0 * GROUND_CELL).contains(&v), "{v}");
                span = (span.0.min(v), span.1.max(v));
            }
        }
        assert_eq!(span, (-GROUND_CELL, 2.0 * GROUND_CELL));

        // Normal takes every triangle under the frame.
        let framed = frame(&geom, 10.0, SilhouetteReach::Frame);
        let mut under = ShadowMeshData::default();
        let half = SILHOUETTE_SPAN_PER_MSS * 10.0;
        super::super::push_terrain_triangles(&geom, Vec3::ZERO, half, |_| Vec2::ZERO, &mut under);
        assert_eq!(framed.ground.positions, under.positions);
        assert!(framed.ground.positions.len() > bounded.ground.positions.len());
    }

    /// A held rod's box stands away from its actor's feet, so a frame of its own size centred
    /// on the feet ends before the tip.
    #[test]
    fn a_rod_that_reaches_past_its_frame_widens_it_and_a_body_does_not() {
        let geom = tiled_floor();
        let dir = Vec3::new(0.0, 3.0_f32.sqrt(), 1.0).normalize();
        let lay = |corners: &[Vec3; 8]| {
            SilhouetteFrame::lay(&geom, Vec3::ZERO, dir, corners, SilhouetteReach::Frame)
                .expect("ground")
        };
        let extent_of =
            |frame: &SilhouetteFrame| frame.view.translation.length() / SILHOUETTE_DISTANCE_PER_MSS;

        let rod = box_corners(Vec3::new(-0.02, 1.0, -3.5), Vec3::new(0.02, 2.5, -0.4));
        let framed = lay(&rod);
        assert!(extent_of(&framed) > light_view_extent(&rod, dir));
        let to_camera = framed.view.to_matrix().inverse();
        let edge = (SILHOUETTE_FOV * 0.5).tan() + 1e-4;
        for corner in rod {
            let at = to_camera.transform_point3(corner);
            assert!((at.x / at.z).abs() <= edge, "{corner}");
            assert!((at.y / at.z).abs() <= edge, "{corner}");
        }

        let body = box_corners(Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 2.0, 0.5));
        assert!((extent_of(&lay(&body)) - light_view_extent(&body, dir)).abs() < 1e-4);
    }

    /// The ground coordinate and the camera have to agree on both axes, and a high part has to
    /// land nearer the feet than a parallel projection along the light would put it.
    #[test]
    fn a_silhouette_is_seen_from_the_side_away_from_the_light() {
        const HEIGHT: f32 = 1.8;
        const PARALLEL_TOLERANCE: f32 = 0.002;
        let geom = tiled_floor();
        // A low light is raised to this elevation.
        let elevation = (PI / 3.0).sin().atan();
        let dir = Vec3::new(elevation.cos(), elevation.sin(), 0.0);
        let body = box_corners(Vec3::new(-0.25, 0.0, -0.45), Vec3::new(0.25, HEIGHT, 0.45));
        let laid = SilhouetteFrame::lay(&geom, Vec3::ZERO, dir, &body, SilhouetteReach::Frame)
            .expect("ground");
        assert!(laid.view.translation.y < 0.0, "{}", laid.view.translation);

        let extent = light_view_extent(&body, dir);
        let span = SILHOUETTE_SPAN_PER_MSS * extent;
        let to_camera = laid.view.to_matrix().inverse();
        let edge = (SILHOUETTE_FOV * 0.5).tan();
        let head = to_camera.transform_point3(Vec3::Y * HEIGHT);
        let length = head.y / (-head.z * edge) * span * 0.5;
        let frame_gain = SILHOUETTE_SPAN_PER_MSS / (2.0 * edge * SILHOUETTE_DISTANCE_PER_MSS);
        let parallel = HEIGHT * elevation.cos() * frame_gain;
        let depth = SILHOUETTE_DISTANCE_PER_MSS * extent;
        let expected = parallel * depth / (depth + HEIGHT * elevation.sin());
        assert!((length - expected).abs() < PARALLEL_TOLERANCE, "{length}");
        assert!(length < parallel * 0.96, "{length} against {parallel}");

        let sampled = laid
            .ground
            .positions
            .iter()
            .zip(&laid.ground.uvs)
            .map(|(p, uv)| (Vec3::from_array(*p).dot(*laid.view.right()), uv[0]))
            .find(|(right, _)| *right > 0.5)
            .expect("ground to the camera's right");
        assert!(sampled.1 > 0.5, "{sampled:?}");
    }

    #[test]
    fn the_own_silhouette_target_follows_the_scene_view_within_bounds() {
        assert_eq!(own_silhouette_texels(None), SILHOUETTE_TEXELS);
        assert_eq!(
            own_silhouette_texels(Some(UVec2::new(320, 240))),
            SILHOUETTE_TEXELS
        );
        assert_eq!(own_silhouette_texels(Some(UVec2::new(1280, 720))), 1280);
        assert_eq!(
            own_silhouette_texels(Some(UVec2::new(3840, 2160))),
            OWN_SILHOUETTE_TEXELS_MAX
        );
    }

    /// The silhouette ground mesh takes its own vertex gray, 64 at the feet, which with the
    /// gain of 2 keeps `1 - 128/255 = 0.498` of the ground on covered triangles.
    #[test]
    fn a_silhouette_lays_its_own_gray_with_gain_two() {
        let geom = tiled_floor();
        let laid = frame(&geom, 0.5, SilhouetteReach::FeetCells);
        for color in &laid.ground.colors {
            assert!((color[0] - 64.0 / 255.0).abs() < 1e-6, "{color:?}");
        }
        let keep = 1.0 - SILHOUETTE_DARKENING_GAIN * laid.ground.colors[0][0];
        assert!((keep - 0.498).abs() < 0.002, "{keep}");
        assert_eq!(SILHOUETTE_DARKENING_GAIN, 2.0);
    }

    /// The silhouette ground material reads the capture target's alpha at gain 2, with no
    /// coverage gain on the alpha.
    #[test]
    fn the_silhouette_ground_material_reads_alpha_at_gain_two() {
        let geom = tiled_floor();
        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<CharacterShadowMaterial>>();
        world.init_resource::<SilhouettePool>();
        let [holder] = actors();
        world
            .resource_mut::<SilhouettePool>()
            .hold(vec![request(&geom, holder, 1.0)]);
        world.run_system_once(spawn_silhouette_slots).unwrap();
        let material = &world.resource::<SilhouettePool>().slots[0]
            .draw
            .as_ref()
            .unwrap()
            .material;
        let material = world
            .resource::<Assets<CharacterShadowMaterial>>()
            .get(material)
            .unwrap();
        assert_eq!(
            material.params,
            Vec4::new(1.0, SILHOUETTE_DARKENING_GAIN, 0.0, 0.0)
        );
    }

    #[test]
    fn a_silhouette_without_ground_is_not_laid() {
        let geom = MzbCollisionGeometry::default();
        for reach in [SilhouetteReach::Frame, SilhouetteReach::FeetCells] {
            let laid = SilhouetteFrame::lay(&geom, Vec3::ZERO, Vec3::Y, &cube(1.0), reach);
            assert!(laid.is_none());
        }
    }

    #[test]
    fn a_freed_slot_goes_to_the_next_actor() {
        let geom = tiled_floor();
        let [a, b, c] = actors();
        let mut pool = SilhouettePool::default();
        pool.hold(vec![request(&geom, a, 1.0), request(&geom, b, 2.0)]);
        assert_eq!(holders(&pool), [Some(a), Some(b)]);

        pool.hold(vec![request(&geom, b, 2.0)]);
        assert_eq!(holders(&pool), [None, Some(b)]);
        assert!(pool.slots[0].frame.is_none());
        assert_eq!(pool.layers.get(&a), None);

        pool.hold(vec![request(&geom, c, 1.0), request(&geom, b, 2.0)]);
        assert_eq!(holders(&pool), [Some(c), Some(b)], "b keeps its slot");
        assert_eq!(pool.layers.get(&c), Some(&slot_layer(0)));

        pool.free_all();
        assert_eq!(holders(&pool), [None, None]);
        assert!(pool.layers.is_empty());
    }

    #[test]
    fn past_the_limit_the_farthest_actors_fall_back() {
        let geom = tiled_floor();
        let actors: [Entity; SILHOUETTE_SLOT_LIMIT + 2] = actors();
        let mut requests: Vec<_> = actors
            .iter()
            .enumerate()
            .map(|(i, actor)| request(&geom, *actor, 1.0 + i as f32))
            .collect();
        // The player's own model wins a slot from any distance.
        let own = requests.last_mut().expect("requests");
        own.own = true;
        requests.reverse();

        let mut pool = SilhouettePool::default();
        let fallen: Vec<f32> = pool.hold(requests).iter().map(|cast| cast.feet.x).collect();
        assert_eq!(pool.slots.len(), SILHOUETTE_SLOT_LIMIT);
        assert_eq!(
            fallen,
            [
                SILHOUETTE_SLOT_LIMIT as f32,
                SILHOUETTE_SLOT_LIMIT as f32 + 1.0
            ]
        );
        assert!(pool.layers.contains_key(&actors[SILHOUETTE_SLOT_LIMIT + 1]));
    }

    /// `RenderLayers::layer` panics from 64 on, and the layers below the first slot are taken.
    #[test]
    fn every_slot_has_a_layer_of_its_own() {
        let taken = [
            kuluu_render_core::view_camera::WORLD_GIZMO_LAYER,
            kuluu_render_core::map_state::MINIMAP_BAKE_LAYER,
            kuluu_render_core::nameplate_overlay::NAMEPLATE_RENDER_LAYER,
        ];
        assert!(taken.iter().all(|layer| *layer < FIRST_SLOT_LAYER));
        assert!(slot_layer(SILHOUETTE_SLOT_LIMIT - 1) < u64::BITS as usize);
    }

    #[test]
    fn only_the_silhouette_of_a_translucent_body_is_marked_to_draw_after_it() {
        let geom = tiled_floor();
        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<Assets<Mesh>>();
        world.init_resource::<Assets<CharacterShadowMaterial>>();
        world.init_resource::<SilhouettePool>();
        let root = world.spawn_empty().id();
        let holder = world
            .spawn((ActorVisibility::SelfTranslucent, FfxiRenderRoot(root)))
            .id();
        world
            .resource_mut::<SilhouettePool>()
            .hold(vec![request(&geom, holder, 1.0)]);
        world.run_system_once(spawn_silhouette_slots).unwrap();
        let mesh = world.resource::<SilhouettePool>().slots[0]
            .draw
            .as_ref()
            .unwrap()
            .entity;

        world.run_system_once(mark_hidden_body_shadows).unwrap();
        assert_eq!(
            world.get::<HiddenBodyShadow>(mesh),
            Some(&HiddenBodyShadow { actor_root: root })
        );

        world.entity_mut(holder).insert(ActorVisibility::Shown);
        world.run_system_once(mark_hidden_body_shadows).unwrap();
        assert_eq!(world.get::<HiddenBodyShadow>(mesh), None);
    }
}
