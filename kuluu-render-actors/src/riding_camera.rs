//! The chase-camera span of an actor that rides.

use bevy::prelude::*;
use kuluu_render_core::components::{MountedRider, WorldEntity};

use crate::scene::{mount_actor_id, BakedActor};

/// The height span of the skeleton box a rider's chase camera reads
/// (`ffxi_dat::skel::Skeleton::riding_height_span`).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct RidingBoxSpan(pub f32);

/// How much a mount model's Info raises its rider's chase-camera span
/// (`ffxi_dat::cib::Cib::rider_camera_lift`).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct RiderCameraLift(pub f32);

/// Gives each rider's camera the riding span, and takes it back on dismount.
/// A mount model that is not loaded yet lifts nothing
/// (docs/chase-pivot-mounted-span-static-read-implement-084c-w661-20261226.json).
pub fn sync_riding_camera_span(
    mut riders: Query<(
        &WorldEntity,
        &RidingBoxSpan,
        Has<MountedRider>,
        &mut BakedActor,
    )>,
    mounts: Query<(&WorldEntity, &RiderCameraLift)>,
) {
    for (world, span, mounted, mut baked) in &mut riders {
        let riding = mounted.then(|| {
            let mount = mount_actor_id(world.id);
            let lift = mounts
                .iter()
                .find(|(world, _)| world.id == mount)
                .map_or(0.0, |(_, lift)| lift.0);
            span.0 + lift
        });
        if baked.riding_span != riding {
            baked.riding_span = riding;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::EntityKind;

    #[test]
    fn a_rider_takes_the_riding_span_and_its_mounts_lift_until_it_dismounts() {
        const RIDER: u32 = 17;
        const BOX_SPAN: f32 = 2.1;
        const LIFT: f32 = 1.5;
        let world_entity = |id| WorldEntity {
            id,
            act_index: 0,
            kind: EntityKind::Pc,
        };
        let mut app = App::new();
        app.add_systems(Update, sync_riding_camera_span);
        let rider = app
            .world_mut()
            .spawn((
                world_entity(RIDER),
                RidingBoxSpan(BOX_SPAN),
                MountedRider,
                BakedActor {
                    min_mesh_y: 0.0,
                    actor_height: 1.9,
                    skeleton_span: Some(1.9),
                    riding_span: None,
                },
            ))
            .id();
        let span = |app: &App| app.world().get::<BakedActor>(rider).unwrap().riding_span;

        app.update();
        assert_eq!(
            span(&app),
            Some(BOX_SPAN),
            "the mount model is not loaded yet"
        );

        app.world_mut()
            .spawn((world_entity(mount_actor_id(RIDER)), RiderCameraLift(LIFT)));
        app.update();
        assert_eq!(span(&app), Some(BOX_SPAN + LIFT));

        app.world_mut().entity_mut(rider).remove::<MountedRider>();
        app.update();
        assert_eq!(span(&app), None);
    }
}
