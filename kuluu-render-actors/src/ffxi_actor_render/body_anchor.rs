//! Keeps the anchor values that routines set on their actors
//! (docs/charts/effects-stages-and-commands-ignored.md, "Body stages").

use bevy::prelude::*;
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::nameplate_locator::{AnchorLift, MarkerPoint};

use super::{FfxiRenderActor, FfxiRenderRoot};
use crate::routine_timeline::ActiveSchedulers;

/// Moves each marker point with the pose, and ends the points of replaced models.
pub fn track_marker_points(
    mut points: Query<(Entity, &mut MarkerPoint, Option<&FfxiRenderRoot>)>,
    actors: Query<&FfxiRenderActor>,
    mut commands: Commands,
) {
    for (entity, mut point, root) in &mut points {
        if root.is_none_or(|root| root.0 != point.root) {
            commands.entity(entity).try_remove::<MarkerPoint>();
            continue;
        }
        let offset = actors.get(point.root).ok().and_then(|actor| {
            let reference = actor.skeleton.reference_at(usize::from(point.reference))?;
            let joint = actor.world_pose().get(reference.index)?;
            let p = joint.transform_point3(Vec3::from_array(reference.position_offset));
            p.is_finite().then(|| Vec3::new(p.x, -p.y, -p.z))
        });
        if point.offset != offset {
            point.offset = offset;
        }
    }
}

/// Ends each lift with its stage, or earlier with its routine.
pub fn end_anchor_lifts(
    time: Res<Time>,
    mut lifts: Query<(Entity, &mut AnchorLift, Option<&ActiveSchedulers>)>,
    mut commands: Commands,
) {
    for (entity, mut lift, routines) in &mut lifts {
        lift.frames_left -= time.delta_secs() * ROUTINE_FPS;
        let runs = routines.is_some_and(|routines| routines.runs_instance(lift.routine));
        if lift.frames_left <= 0.0 || !runs {
            commands.entity(entity).try_remove::<AnchorLift>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lift_ends_with_its_routine_and_a_point_with_its_model() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .add_systems(Update, (track_marker_points, end_anchor_lifts));
        let old_root = app.world_mut().spawn_empty().id();
        let new_root = app.world_mut().spawn_empty().id();
        let actor = app
            .world_mut()
            .spawn((
                FfxiRenderRoot(new_root),
                MarkerPoint {
                    reference: 30,
                    root: old_root,
                    offset: None,
                },
                AnchorLift {
                    rise: 1.5,
                    frames_left: 600.0,
                    routine: 1,
                },
            ))
            .id();
        app.update();
        assert!(app.world().get::<MarkerPoint>(actor).is_none());
        assert!(app.world().get::<AnchorLift>(actor).is_none());
    }
}
