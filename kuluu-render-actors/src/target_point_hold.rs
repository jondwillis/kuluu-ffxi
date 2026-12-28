//! Routine stage 0x7A: an actor is drawn at a point of its routine's target while the stage runs
//! (docs/routine-stage-7a-point-hold-static-implement-d433-w301-20261227.json).
//!
//! [`TargetPointHoldPlugin`] owns the [`HeldAtTarget`] state only. The owners of the drawn
//! placement ([`crate::npc_presentation_adapter`]) and of the drawn yaw
//! ([`crate::combat_stance::predict_entities_system`]) read it and stay the only writers.

use std::collections::HashSet;
use std::f32::consts::PI;

use bevy::prelude::*;
use ffxi_dat::scheduler::TargetPoint;
use ffxi_dat::skel::standard_position::ABOVE_HEAD;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::coords::ffxi_to_bevy_basis;
use kuluu_render_core::snapshot::SceneState;
use kuluu_snapshot::Stage;

use crate::combat_stance::predict_entities_system;
use crate::ffxi_actor_render::{FfxiRenderActor, FfxiRenderRoot};
use crate::npc_presentation_motion::NpcPresentationMotionSet;
use crate::rotation_drives::SelfAuthoredHeading;
use crate::routine_timeline::ActiveSchedulers;

/// Finds the held actors before anything places them. A hold is read again from the running
/// routines each frame, so it ends with its stage, its routine, its target or the zone.
pub struct TargetPointHoldPlugin;

impl Plugin for TargetPointHoldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            hold_actors_at_targets
                .before(predict_entities_system)
                .before(NpcPresentationMotionSet::Collect),
        );
    }
}

/// On the wire entity of an actor that a 0x7A stage holds.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct HeldAtTarget {
    /// The drawn point of the actor's origin, in world space.
    pub position: Vec3,
    /// The drawn yaw. `None` when the hold leaves the yaw to its owner.
    pub heading_rad: Option<f32>,
}

/// The points that the reference resolves for a pair of actors. A hold at one of them takes its
/// height from the target's origin and does not turn the actor.
const PAIR_REFERENCES: std::ops::RangeInclusive<u32> = 0x30..=0x3C;

fn hold_actors_at_targets(
    mut commands: Commands,
    scene: Res<SceneState>,
    mut self_heading: Option<ResMut<SelfAuthoredHeading>>,
    routines: Query<(Entity, &WorldEntity, &ActiveSchedulers)>,
    held: Query<Entity, With<HeldAtTarget>>,
    wires: Query<(&Transform, Option<&FfxiRenderRoot>), With<WorldEntity>>,
    roots: Query<(&Transform, &FfxiRenderActor), Without<WorldEntity>>,
) {
    let mut live = HashSet::new();
    if scene.snapshot.stage == Stage::InZone {
        for (actor, world, routines) in &routines {
            let Some((target, point)) = routines.target_point_now() else {
                continue;
            };
            if target == actor {
                continue;
            }
            let (Ok((own, _)), Ok((origin, root))) = (wires.get(actor), wires.get(target)) else {
                continue;
            };
            let body = root.and_then(|root| roots.get(root.0).ok());
            let hold = hold_at(origin, body, point, own.translation);
            commands.entity(actor).insert(hold);
            live.insert(actor);
            if Some(world.id) == scene.snapshot.self_char_id {
                if let (Some(own), Some(heading)) = (self_heading.as_mut(), hold.heading_rad) {
                    own.publish(heading);
                }
            }
        }
    }
    for actor in &held {
        if !live.contains(&actor) {
            commands.entity(actor).remove::<HeldAtTarget>();
        }
    }
}

/// The hold at `point` of a target whose wire transform is `origin`. `toward` is the position of
/// the held actor, for the points nearest to it. Without a posed body the point is the origin.
fn hold_at(
    origin: &Transform,
    body: Option<(&Transform, &FfxiRenderActor)>,
    point: TargetPoint,
    toward: Vec3,
) -> HeldAtTarget {
    let feet = body.map_or(origin.translation, |(root, _)| {
        origin.transform_point(root.translation)
    });
    let mut position = body
        .and_then(|(root, actor)| reference_point(origin, feet, root, actor, point, toward))
        .unwrap_or(feet);
    let paired = PAIR_REFERENCES.contains(&point.reference);
    if paired {
        position.y = feet.y;
    }
    let offset = ffxi_to_bevy_basis() * Vec3::from_array(point.offset());
    let forward = origin.rotation * Vec3::X;
    let facing = forward.z.atan2(forward.x);
    HeldAtTarget {
        position: position + origin.rotation * offset,
        heading_rad: (!paired).then_some(if facing > 0.0 {
            facing - PI
        } else {
            facing + PI
        }),
    }
}

/// The above-head reference is the unposed table entry, as it is for a particle generator. Every
/// other reference follows the pose.
fn reference_point(
    origin: &Transform,
    feet: Vec3,
    root: &Transform,
    actor: &FfxiRenderActor,
    point: TargetPoint,
    toward: Vec3,
) -> Option<Vec3> {
    let reference = point.reference as usize;
    if reference == ABOVE_HEAD {
        let offset = ffxi_actor::skeleton_instance::nameplate_locator_offset(
            &actor.skeleton,
            Vec3::splat(actor.scale),
        )?;
        return Some(feet + ffxi_to_bevy_basis() * offset);
    }
    if !actor.pose_evaluated() {
        return None;
    }
    let body = origin.compute_affine() * root.compute_affine();
    ffxi_actor::skeleton_instance::attach_joint_position(
        actor.world_pose(),
        &actor.skeleton,
        reference,
        Some(body.inverse().transform_point3(toward)),
    )
    .map(|local| body.transform_point3(local))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::routine_timeline::ActiveScheduler;
    use ffxi_dat::scheduler::Scheduler;
    use kuluu_snapshot::EntityKind;

    /// The delay of the stage before the hold.
    const START: i16 = 6;
    const DURATION: i16 = 98;

    /// A generator stage, then one 0x7A record of 12 dwords with the duration of DAT 50683 `ft00`.
    fn routine(reference: u32, offset: [f32; 3]) -> Scheduler {
        let mut record = [0u8; 48];
        record[0] = 0x7A;
        record[1] = 12;
        record[6..8].copy_from_slice(&DURATION.to_le_bytes());
        for (axis, value) in offset.into_iter().enumerate() {
            let at = 0x10 + axis * 4;
            record[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        record[0x20..0x24].copy_from_slice(&reference.to_le_bytes());
        let mut body = vec![0u8; ffxi_dat::scheduler::SCHEDULER_HEADER_LEN];
        body.extend([0x02, 3, 0, 0]);
        body.extend(START.to_le_bytes());
        body.extend([0; 6]);
        body.extend(record);
        body.extend([0, 1, 0, 0]);
        Scheduler::parse(*b"ft00", &body).expect("the routine parses")
    }

    fn actor(app: &mut App, id: u32, transform: Transform) -> Entity {
        app.world_mut()
            .spawn((
                WorldEntity {
                    id,
                    act_index: id as u16,
                    kind: EntityKind::Mob,
                },
                transform,
            ))
            .id()
    }

    fn setup() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .add_plugins(TargetPointHoldPlugin);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
        let caster = actor(&mut app, 1, Transform::from_xyz(9.0, 0.0, 0.0));
        let target = actor(
            &mut app,
            2,
            Transform::from_xyz(2.0, 1.0, 3.0).with_rotation(Quat::from_rotation_y(-0.5)),
        );
        (app, caster, target)
    }

    fn run(app: &mut App, caster: Entity, target: Option<Entity>, frame: i16) {
        let mut active =
            ActiveScheduler::from_scheduler(&routine(0, [1.2, 0.0, 0.0])).with_target(target);
        // Half a frame past the boundary, so the frame number does not depend on rounding.
        active.elapsed = (f32::from(frame) + 0.5) / kuluu_render_core::frame_clock::ROUTINE_FPS;
        app.world_mut()
            .entity_mut(caster)
            .insert(ActiveSchedulers::one(active));
        app.update();
    }

    fn hold(app: &App, caster: Entity) -> Option<HeldAtTarget> {
        app.world().get::<HeldAtTarget>(caster).copied()
    }

    #[test]
    fn a_running_stage_holds_the_actor_in_front_of_the_target_and_against_its_yaw() {
        let (mut app, caster, target) = setup();
        for (frame, expected) in [
            (START - 1, false),
            (START, true),
            (START + DURATION - 1, true),
            (START + DURATION, false),
        ] {
            run(&mut app, caster, Some(target), frame);
            assert_eq!(hold(&app, caster).is_some(), expected, "frame {frame}");
        }
        run(&mut app, caster, Some(target), START);
        let held = hold(&app, caster).unwrap();
        let forward = Vec3::new(0.5f32.cos(), 0.0, 0.5f32.sin());
        let expected = Vec3::new(2.0, 1.0, 3.0) + forward * 1.2;
        assert!(held.position.distance(expected) < 1e-4, "{held:?}");
        assert!((held.heading_rad.unwrap() - (0.5 - PI)).abs() < 1e-4);
    }

    #[test]
    fn the_hold_ends_with_its_routine_its_target_and_the_zone() {
        let (mut app, caster, target) = setup();
        run(&mut app, caster, Some(target), START);
        assert!(hold(&app, caster).is_some());
        app.world_mut()
            .entity_mut(caster)
            .remove::<ActiveSchedulers>();
        app.update();
        assert!(hold(&app, caster).is_none(), "the routine ended");

        for no_hold in [None, Some(caster)] {
            run(&mut app, caster, no_hold, START);
            assert!(hold(&app, caster).is_none(), "target {no_hold:?}");
        }

        run(&mut app, caster, Some(target), START);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Disconnected;
        app.update();
        assert!(hold(&app, caster).is_none(), "the zone ended");

        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
        app.update();
        assert!(hold(&app, caster).is_some());
        app.world_mut().despawn(target);
        app.update();
        assert!(hold(&app, caster).is_none(), "the target left");
    }

    #[test]
    fn a_pair_reference_keeps_the_yaw() {
        let origin = Transform::from_xyz(2.0, 1.0, 3.0);
        let at = |reference| {
            hold_at(
                &origin,
                None,
                TargetPoint::new(reference, [0.0; 3]),
                Vec3::ZERO,
            )
        };
        assert_eq!(at(0x31).heading_rad, None);
        assert_eq!(at(0x31).position, origin.translation);
        assert!(at(0x3D).heading_rad.is_some());
    }
}
