//! The s2c 0x075 objective area fence: a ring of vertical light pillars, red or
//! blue, around the packet's centre. The ring has 24 places and eight pillars,
//! which stand on eight neighbouring places chosen by the camera's horizontal
//! forward direction and move along the ring as the camera turns
//! (docs/fence-arc-yaw-sweep-reference-implement-084c-w421-20261225.json,
//! `rule`). Each pillar is the looping effect of NPC model 2446 (red) or 2456
//! (blue), started by its `efon` routine
//! (docs/fence-pillar-model-effects-static-20261225.md). Spacing is a screen
//! estimate from reference frames
//! (docs/fence-mogsafe-question-reference-frames-implement-084c-w412-20261225.json).
//! Nothing hangs between the pillars
//! (docs/fence-gap-colour-paired-implement-2d89-20261229.json).
//!
//! [`ObjectiveFencePlugin`] owns the ring entity, the pillar routines and their
//! cleanup. It only reads `SceneSnapshot::objective.fence`, which the session
//! sets and clears.

use bevy::prelude::*;
use std::f32::consts::TAU;
use std::sync::Arc;

use ffxi_dat::DatRoot;
use kuluu_render_actors::routine_timeline::{ActiveScheduler, ActiveSchedulers};
use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::coords::ffxi_to_bevy;
use kuluu_render_core::dat_root::SharedDatRoot;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::view_camera::OperatorCamera;
use kuluu_render_effects::particle_sim::ParticleSimulator;
use kuluu_render_gfx::action_assets::{parse_action_bytes, EffectFileLoad};
use kuluu_render_gfx::dat_mzb::MzbCollisionGeometry;
use kuluu_snapshot::ObjectiveFenceView;

/// The places on the ring where a pillar can stand.
const PLACE_COUNT: usize = 24;
const PILLAR_COUNT: usize = 8;
/// The files of NPC models 2446 (red) and 2456 (blue).
const RED_PILLAR_FILE: u32 = 52741;
const BLUE_PILLAR_FILE: u32 = 52751;
/// The models' routine that starts the looping effect.
const PILLAR_START_ROUTINE: [u8; 4] = *b"efon";
/// A view angle this close to 0, in degrees, is on the step there.
const ZERO_STEP_DEGREES: f32 = 0.01;

/// The ring, holding the fence it was built from and its places in render space.
#[derive(Component)]
struct ObjectiveFenceRing {
    fence: ObjectiveFenceView,
    places: [Vec3; PLACE_COUNT],
}

/// A pillar, by its position in the run of eight.
#[derive(Component)]
struct ObjectiveFencePillar(usize);

/// The routine every pillar of one colour runs, or `None` when the install
/// does not hold its model.
fn pillar_routine(root: &DatRoot, blue: bool) -> Option<ActiveScheduler> {
    let file = if blue {
        BLUE_PILLAR_FILE
    } else {
        RED_PILLAR_FILE
    };
    let location = root.resolve(file).ok()?;
    let bytes = std::fs::read(location.path_under(root)).ok()?;
    let (schedulers, mut assets, _cameras) = parse_action_bytes(&bytes);
    // An actor model is read on demand, so its meshes keep their authored colour.
    assets.apply_d3m_load_context(EffectFileLoad::OutsideZoneLoad);
    Some(
        ActiveScheduler::from_main(&schedulers, &PILLAR_START_ROUTINE)?
            .with_assets(Arc::new(assets)),
    )
}

/// Carries a ground-plane vector between the game's (x, z) and render (x, z):
/// the two share x and mirror each other on the second axis. Its own inverse.
fn swap_game_and_render_ground(v: Vec2) -> Vec2 {
    Vec2::new(v.x, -v.y)
}

/// Where a pillar at place `index` stands, in render space: on the floor nearest
/// the player's height, or at that height with no floor.
fn place_translation(
    fence: &ObjectiveFenceView,
    index: usize,
    player_y: f32,
    geometry: Option<&MzbCollisionGeometry>,
) -> Vec3 {
    // The angle runs from game +x toward game +z.
    let angle = index as f32 / PLACE_COUNT as f32 * TAU;
    let at = swap_game_and_render_ground(
        Vec2::new(fence.x, fence.z) + Vec2::from_angle(angle) * fence.radius,
    );
    let floor = geometry
        .and_then(|geometry| geometry.ground_nearest(at, player_y))
        .unwrap_or(player_y);
    Vec3::new(at.x, floor, at.y)
}

fn places(
    fence: &ObjectiveFenceView,
    player_y: f32,
    geometry: Option<&MzbCollisionGeometry>,
) -> [Vec3; PLACE_COUNT] {
    std::array::from_fn(|index| place_translation(fence, index, player_y, geometry))
}

/// The place of the first pillar for a camera looking along `forward`, the
/// horizontal view direction in game (x, z). The reference run starts one
/// place earlier when `forward` points toward -x. A view angle of exactly 0
/// takes the run for an angle just below it.
fn first_pillar_place(forward: Vec2) -> usize {
    let step = 360.0 / PLACE_COUNT as f32;
    let mut degrees = forward.y.atan2(forward.x).to_degrees();
    if degrees.abs() < ZERO_STEP_DEGREES {
        degrees = -ZERO_STEP_DEGREES;
    }
    let steps = (degrees / step).floor() as i32;
    let behind = if forward.x > 0.0 { 2 } else { 3 };
    (steps - behind).rem_euclid(PLACE_COUNT as i32) as usize
}

/// Stands the pillars on the run of places the camera chooses. A pillar keeps
/// its running effect when it moves.
fn place_pillars(
    cameras: Query<&Transform, With<OperatorCamera>>,
    rings: Query<&ObjectiveFenceRing>,
    mut pillars: Query<(&ObjectiveFencePillar, &ChildOf, &mut Transform), Without<OperatorCamera>>,
) {
    let first = cameras.iter().next().map_or(0, |camera| {
        let forward = camera.forward();
        first_pillar_place(swap_game_and_render_ground(Vec2::new(forward.x, forward.z)))
    });
    for (pillar, ring, mut transform) in &mut pillars {
        let Ok(ring) = rings.get(ring.parent()) else {
            continue;
        };
        transform.set_if_neq(Transform::from_translation(
            ring.places[(first + pillar.0) % PLACE_COUNT],
        ));
    }
}

fn sync_objective_fence(
    state: Res<SceneState>,
    geometry: Option<Res<MzbCollisionGeometry>>,
    mut commands: Commands,
    dat_root: Option<Res<SharedDatRoot>>,
    mut sim: Option<ResMut<ParticleSimulator>>,
    mut rings: Query<(Entity, &mut ObjectiveFenceRing)>,
    pillars: Query<Entity, With<ObjectiveFencePillar>>,
) {
    let wanted = state.snapshot.objective.fence;
    let player_y = ffxi_to_bevy(state.snapshot.self_pos.pos).y;
    let geometry_changed = geometry.as_ref().is_some_and(|g| g.is_changed());
    let geometry = geometry.as_deref();
    let mut standing = false;
    for (entity, mut ring) in &mut rings {
        if Some(ring.fence) == wanted {
            standing = true;
            if geometry_changed {
                ring.places = places(&ring.fence, player_y, geometry);
            }
        } else {
            // The pillars' effects go with the ring, so no old colour runs on.
            if let Some(sim) = sim.as_mut() {
                for pillar in &pillars {
                    sim.clear_owner_routines(pillar);
                }
            }
            commands.entity(entity).despawn();
        }
    }
    let Some(fence) = wanted.filter(|_| !standing) else {
        return;
    };
    let routine = dat_root
        .as_ref()
        .and_then(|root| root.get())
        .and_then(|root| pillar_routine(root, fence.blue));
    let places = places(&fence, player_y, geometry);
    commands
        .spawn((
            InGameEntity,
            ObjectiveFenceRing { fence, places },
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|ring| {
            for (index, place) in places.iter().enumerate().take(PILLAR_COUNT) {
                let mut pillar = ring.spawn((
                    ObjectiveFencePillar(index),
                    Transform::from_translation(*place),
                    Visibility::default(),
                ));
                if let Some(routine) = &routine {
                    pillar.insert(ActiveSchedulers::one(routine.clone()));
                }
            }
        });
}

/// Draws the objective fence. Omitting it leaves the rest of the objective
/// utility unchanged.
pub struct ObjectiveFencePlugin;

impl Plugin for ObjectiveFencePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, sync_objective_fence).add_systems(
            PostUpdate,
            place_pillars.before(bevy::transform::TransformSystems::Propagate),
        );
    }
}

#[cfg(test)]
mod tests;
