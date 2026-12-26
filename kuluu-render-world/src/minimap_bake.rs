use bevy::asset::RenderAssetUsages;
use bevy::camera::ScalingMode;
use bevy::camera::{ClearColorConfig, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};

use kuluu_render_core::components::{InGameEntity, IsSelf, WorldEntity};
use kuluu_render_core::map_state::{
    MemberFloorMapNumbers, MinimapAabb, MinimapState, SelfFloorMapNumber, SelfFloorMapNumberSet,
    ServerMemberPositions, MINIMAP_TEX_SIZE,
};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_gfx::dat_mzb::{LoadMzbInFlight, MzbCollisionGeometry, ZONE_SLOT_MAIN};
use kuluu_render_gfx::ffxi_zone_material::ZoneGlobalLighting;

pub use kuluu_render_core::map_state::MINIMAP_BAKE_LAYER;

#[derive(Resource, Debug, Clone, Copy)]
pub struct TopdownCullPolicy {
    pub top_cull_yalms: f32,
}

impl Default for TopdownCullPolicy {
    fn default() -> Self {
        Self {
            top_cull_yalms: 6.0,
        }
    }
}

// Re-bake the lit top-down map when time-of-day lighting crosses one of these
// quantized brightness buckets, so a night-baked interior doesn't stay frozen
// as dawn breaks. Coarse on purpose: a full Vana'diel day is ~57 real minutes,
// so a few buckets re-bake only a handful of times per cycle instead of every
// frame the sun creeps past an epsilon.
const LIGHTING_REBAKE_BUCKETS: f32 = 12.0;

// Only ambient + the two directional (sun/moon) terms drive the bucket; point
// lights (braziers) flicker every frame and would thrash the re-bake trigger.
pub fn lighting_bucket(l: &kuluu_render_gfx::skinned_ffxi_material::FfxiLightingUniform) -> u64 {
    let q = |x: f32| (x.clamp(0.0, 4.0) * LIGHTING_REBAKE_BUCKETS).round() as u64;
    let mut sig = 0u64;
    for v in [l.ambient, l.dir0_color, l.dir1_color] {
        for c in [v.x, v.y, v.z, v.w] {
            sig = sig.wrapping_mul(97).wrapping_add(q(c));
        }
    }
    sig
}

#[derive(Resource, Debug, Default)]
pub enum BakeStage {
    #[default]
    Idle,

    Requested {
        waited: u8,
    },

    Awaiting {
        entity: Entity,
        frames_remaining: u8,
    },
}

const BAKE_FRAMES_TO_HOLD: u8 = 2;

const BAKE_MIN_WARMUP_FRAMES: u8 = 4;

#[derive(Component)]
pub struct MinimapBakeCamera;

/// The lit top-down map backend: an offscreen camera bakes the zone geometry into
/// [`MinimapState::topdown_image`]. `MapPlugins` alone no longer bakes; the viewer
/// composition adds this plugin after `MapDataPlugin`.
pub struct TopdownBackendPlugin;

impl Plugin for TopdownBackendPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TopdownCullPolicy>()
            .init_resource::<BakeStage>()
            .add_systems(
                Update,
                (
                    bake_topdown_on_zone_or_policy_change,
                    spawn_bake_camera,
                    despawn_bake_camera,
                )
                    .chain(),
            );
    }
}

/// Writes [`SelfFloorMapNumber`] and [`MemberFloorMapNumbers`] from the zone
/// collision. The baseline map selection reads them, so this stays enabled when
/// the top-down backend is omitted.
pub struct SelfFloorMapPlugin;

impl Plugin for SelfFloorMapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SelfFloorMapNumber>()
            .init_resource::<MemberFloorMapNumbers>()
            .add_systems(
                Update,
                (
                    update_self_floor_map_number,
                    update_member_floor_map_numbers,
                )
                    .in_set(SelfFloorMapNumberSet)
                    .after(kuluu_render_core::schedule_sets::ActorPresentationSet::Camera),
            );
    }
}

/// Re-queries the collision map number whenever the zone, the player's position
/// or the loaded collision changes. The camera set runs after the self pose
/// settles, so the feet are this frame's.
pub fn update_self_floor_map_number(
    scene_state: Res<SceneState>,
    collision: Option<Res<MzbCollisionGeometry>>,
    self_q: Query<&Transform, With<IsSelf>>,
    mut floor: ResMut<SelfFloorMapNumber>,
    mut evaluated: Local<Option<(u16, Vec3)>>,
) {
    let Some(zone) = scene_state.snapshot.zone_id.filter(|&z| z != 0) else {
        *evaluated = None;
        return;
    };
    let feet = self_q.single().map_or_else(
        |_| kuluu_render_core::coords::ffxi_to_bevy(scene_state.snapshot.self_pos.pos),
        |tf| tf.translation,
    );
    let collision_changed = collision.as_ref().is_some_and(|c| c.is_changed());
    if *evaluated == Some((zone, feet)) && !collision_changed {
        return;
    }
    *evaluated = Some((zone, feet));
    floor.set_if_neq(SelfFloorMapNumber(
        collision.map_or(0, |c| c.map_number_at(feet)),
    ));
}

/// Re-queries a member's map number when the member moves or the loaded collision
/// changes. A member without an actor has an entry only when the server reported its position.
pub fn update_member_floor_map_numbers(
    scene_state: Res<SceneState>,
    collision: Option<Res<MzbCollisionGeometry>>,
    actors: Query<(&Transform, &WorldEntity), Without<IsSelf>>,
    server: Option<Res<ServerMemberPositions>>,
    mut floors: ResMut<MemberFloorMapNumbers>,
    mut evaluated: Local<std::collections::HashMap<u32, (Vec3, u8)>>,
) {
    if collision.as_ref().is_some_and(|c| c.is_changed()) {
        evaluated.clear();
    }
    let party = &scene_state.snapshot.party;
    let mut next = MemberFloorMapNumbers::default();
    if party.len() > 1 {
        let loaded = actors
            .iter()
            .map(|(transform, actor)| (actor.id, transform.translation));
        let reported = server
            .iter()
            .flat_map(|server| server.0.iter().map(|(id, at)| (*id, *at)));
        for (id, feet) in loaded.chain(reported) {
            if next.0.contains_key(&id) || !party.iter().any(|member| member.id == id) {
                continue;
            }
            let number = match evaluated.get(&id) {
                Some(&(at, number)) if at == feet => number,
                _ => collision.as_ref().map_or(0, |c| c.map_number_at(feet)),
            };
            evaluated.insert(id, (feet, number));
            next.0.insert(id, number);
        }
    }
    evaluated.retain(|id, _| next.0.contains_key(id));
    floors.set_if_neq(next);
}

pub fn bake_topdown_on_zone_or_policy_change(
    geom: Res<MzbCollisionGeometry>,
    policy: Res<TopdownCullPolicy>,
    lighting: Res<ZoneGlobalLighting>,
    scene_state: Res<SceneState>,
    state: Res<MinimapState>,
    mut stage: ResMut<BakeStage>,
) {
    if geom.block(ZONE_SLOT_MAIN).positions.is_empty() {
        return;
    }
    let policy_changed = policy.is_changed();
    let snapshot_file_id =
        kuluu_render_core::snapshot::effective_zone_file_id(&scene_state.snapshot);
    let zone_changed = snapshot_file_id != state.baked_file_id;

    // A re-bake keeps the lit map current as Vana'diel time shifts, but only
    // once a zone is already baked — the first bake is the zone/geom trigger.
    let bucket = lighting_bucket(&lighting.0);
    let lighting_changed =
        state.baked_file_id.is_some() && state.baked_lighting_bucket != Some(bucket);

    if !geom.is_changed() && !policy_changed && !zone_changed && !lighting_changed {
        return;
    }
    if !matches!(*stage, BakeStage::Idle) {
        return;
    }
    *stage = BakeStage::Requested { waited: 0 };
}

pub fn spawn_bake_camera(
    geom: Res<MzbCollisionGeometry>,
    policy: Res<TopdownCullPolicy>,
    lighting: Res<ZoneGlobalLighting>,
    scene_state: Res<SceneState>,
    mzb_in_flight: Res<LoadMzbInFlight>,
    mut state: ResMut<MinimapState>,
    mut stage: ResMut<BakeStage>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    let BakeStage::Requested { waited } = *stage else {
        return;
    };

    // Slot 0 only: the map covers the zone, so an interior streaming in behind
    // a doorway must not stall the bake.
    let collision_pending = mzb_in_flight.pending_in_slot(ZONE_SLOT_MAIN);
    if waited < BAKE_MIN_WARMUP_FRAMES || collision_pending {
        *stage = BakeStage::Requested {
            waited: waited.saturating_add(1),
        };
        return;
    }
    // Sized from the main block alone: an interior's triangles would shrink the
    // map to the shop's bounding box.
    let Some(aabb_3d) = compute_world_aabb(&geom.block(ZONE_SLOT_MAIN).positions) else {
        *stage = BakeStage::Idle;
        return;
    };

    let span_x = (aabb_3d.max_x - aabb_3d.min_x).max(1.0);
    let span_z = (aabb_3d.max_z - aabb_3d.min_z).max(1.0);
    let center_x = 0.5 * (aabb_3d.min_x + aabb_3d.max_x);
    let center_z = 0.5 * (aabb_3d.min_z + aabb_3d.max_z);

    let ceiling_y = aabb_3d.max_y - policy.top_cull_yalms;
    let span_y_below_camera = (ceiling_y - aabb_3d.min_y).max(1.0) + 10.0;

    let render_target = create_render_target_image(&mut images);

    let aabb = MinimapAabb {
        min: Vec2::new(aabb_3d.min_x, aabb_3d.min_z),
        max: Vec2::new(aabb_3d.max_x, aabb_3d.max_z),
    };

    // No synthetic mesh: the offscreen camera renders the real textured static
    // zone geometry, which carries MINIMAP_BAKE_LAYER (see dat_mmb.rs). The
    // ceiling-clamped camera below places the near plane under the roof so roof
    // triangles are clipped and the interior floor/walls read from above.
    let camera_entity = commands
        .spawn((
            InGameEntity,
            MinimapBakeCamera,
            bevy::camera::visibility::RenderLayers::layer(MINIMAP_BAKE_LAYER),
            Camera3d::default(),
            Camera {
                order: -1,

                clear_color: ClearColorConfig::Custom(Color::NONE),
                ..default()
            },
            RenderTarget::Image(render_target.clone().into()),
            Projection::Orthographic(OrthographicProjection {
                scaling_mode: ScalingMode::Fixed {
                    width: span_x,
                    height: span_z,
                },
                near: 0.0,
                far: span_y_below_camera,
                ..OrthographicProjection::default_3d()
            }),
            Transform::from_xyz(center_x, ceiling_y, center_z)
                .looking_at(Vec3::new(center_x, ceiling_y - 1.0, center_z), Vec3::NEG_Z),
        ))
        .id();

    state.baked_file_id =
        kuluu_render_core::snapshot::effective_zone_file_id(&scene_state.snapshot);
    state.baked_lighting_bucket = Some(lighting_bucket(&lighting.0));
    state.topdown_image = Some(render_target);
    state.aabb = Some(aabb);

    *stage = BakeStage::Awaiting {
        entity: camera_entity,
        frames_remaining: BAKE_FRAMES_TO_HOLD,
    };
}

pub fn despawn_bake_camera(mut stage: ResMut<BakeStage>, mut commands: Commands) {
    let BakeStage::Awaiting {
        entity,
        frames_remaining,
    } = *stage
    else {
        return;
    };
    if frames_remaining > 0 {
        *stage = BakeStage::Awaiting {
            entity,
            frames_remaining: frames_remaining - 1,
        };
        return;
    }
    if let Ok(mut ec) = commands.get_entity(entity) {
        ec.try_despawn();
    }
    *stage = BakeStage::Idle;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorldAabb3 {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
    pub min_z: f32,
    pub max_z: f32,
}

pub fn compute_world_aabb(positions: &[Vec3]) -> Option<WorldAabb3> {
    let mut iter = positions.iter().copied().filter(|p| p.is_finite());
    let first = iter.next()?;
    let mut min = first;
    let mut max = first;
    for p in iter {
        min = min.min(p);
        max = max.max(p);
    }
    Some(WorldAabb3 {
        min_x: min.x,
        max_x: max.x,
        min_y: min.y,
        max_y: max.y,
        min_z: min.z,
        max_z: max.z,
    })
}

fn create_render_target_image(images: &mut Assets<Image>) -> Handle<Image> {
    let size = Extent3d {
        width: MINIMAP_TEX_SIZE,
        height: MINIMAP_TEX_SIZE,
        depth_or_array_layers: 1,
    };
    let mut image = Image::new_fill(
        size,
        TextureDimension::D2,
        &[0u8, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );

    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    images.add(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aabb_single_position_is_degenerate() {
        let aabb = compute_world_aabb(&[Vec3::new(1.0, 2.0, 3.0)]).unwrap();
        assert_eq!(aabb.min_x, 1.0);
        assert_eq!(aabb.max_x, 1.0);
        assert_eq!(aabb.min_y, 2.0);
        assert_eq!(aabb.max_y, 2.0);
        assert_eq!(aabb.min_z, 3.0);
        assert_eq!(aabb.max_z, 3.0);
    }

    #[test]
    fn aabb_two_opposite_corners_bound_the_box() {
        let aabb = compute_world_aabb(&[
            Vec3::new(-100.0, -5.0, -200.0),
            Vec3::new(50.0, 30.0, 150.0),
        ])
        .unwrap();
        assert_eq!(aabb.min_x, -100.0);
        assert_eq!(aabb.max_x, 50.0);
        assert_eq!(aabb.min_y, -5.0);
        assert_eq!(aabb.max_y, 30.0);
        assert_eq!(aabb.min_z, -200.0);
        assert_eq!(aabb.max_z, 150.0);
    }

    #[test]
    fn aabb_empty_returns_none() {
        assert!(compute_world_aabb(&[]).is_none());
    }

    #[test]
    fn aabb_ignores_nan_positions() {
        let nan = f32::NAN;
        let aabb = compute_world_aabb(&[
            Vec3::new(nan, nan, nan),
            Vec3::new(1.0, 2.0, 3.0),
            Vec3::new(nan, nan, nan),
        ])
        .unwrap();
        assert_eq!(aabb.min_x, 1.0);
        assert_eq!(aabb.max_x, 1.0);

        assert!(compute_world_aabb(&[Vec3::new(nan, nan, nan)]).is_none());
    }
}
