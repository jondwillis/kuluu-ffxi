//! Event opcode 0xA4: the actor draws at its full colour alpha while the flag is set.
//!
//! The reference builds one alpha factor per actor each frame. The factor starts from the alpha
//! byte of the actor colour, which 0x6C TRANSPAR and the routine colour stages write. The
//! near-camera fade and the half opacity of an invisible own character then change it. The flag
//! replaces the result with 1. The zone-in and new-model ramp and the colour's RGB bytes are
//! separate and stay (static reading, docs/charts/npc-event-opcodes-stepped-over.md; no trial).
//!
//! The snapshot owns the flag ([`kuluu_snapshot::EventActorFlags::op_a4`]) and drops it at event
//! end. This plugin mirrors it on the wire entity, and each owner of a covered alpha reads the
//! marker.

use bevy::prelude::*;

use crate::near_camera_fade::NearCameraFadeSet;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::snapshot::SceneState;

/// On a wire entity while an event holds the actor at its full colour alpha.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EventFullAlpha;

fn mirror_event_full_alpha(
    scene: Res<SceneState>,
    actors: Query<(Entity, &WorldEntity, Has<EventFullAlpha>)>,
    mut commands: Commands,
) {
    let flags = &scene.snapshot.event_actor_flags;
    for (wire, world, marked) in &actors {
        let held = flags
            .iter()
            .any(|flags| flags.id == world.id && flags.op_a4);
        if held && !marked {
            commands.entity(wire).try_insert(EventFullAlpha);
        } else if marked && !held {
            commands.entity(wire).try_remove::<EventFullAlpha>();
        }
    }
}

pub struct EventFullAlphaPlugin;

impl Plugin for EventFullAlphaPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            mirror_event_full_alpha
                .run_if(resource_exists::<SceneState>)
                .before(NearCameraFadeSet),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::near_camera_fade::{NearCameraFade, NearCameraFadePlugin};
    use kuluu_render_core::view_camera::OperatorCamera;
    use kuluu_snapshot::{EventActorFlag, EventActorFlags};

    /// The flag holds one actor beside the eye opaque, and event end gives it its fade back.
    #[test]
    fn the_flag_replaces_the_near_camera_factor_until_event_end() {
        const HELD: u32 = 1;
        const FREE: u32 = 2;
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .add_plugins((NearCameraFadePlugin, EventFullAlphaPlugin));
        app.world_mut()
            .spawn((OperatorCamera, Transform::from_xyz(0.1, 1.0, 0.0)));
        let [held, free] = [HELD, FREE].map(|id| {
            app.world_mut()
                .spawn((
                    WorldEntity {
                        id,
                        act_index: 0,
                        kind: kuluu_snapshot::EntityKind::Npc,
                    },
                    Transform::IDENTITY,
                    Visibility::Inherited,
                ))
                .id()
        });
        let factors = |app: &mut App| {
            app.update();
            [held, free].map(|actor| app.world().get::<NearCameraFade>(actor).unwrap().0)
        };
        assert_eq!(factors(&mut app), [0.0, 0.0]);

        let mut flags = EventActorFlags {
            id: HELD,
            ..default()
        };
        flags.assign(EventActorFlag::OpA4, true);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .event_actor_flags = vec![flags];
        assert_eq!(factors(&mut app), [1.0, 0.0]);

        flags.end_event();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .event_actor_flags = vec![flags];
        assert_eq!(factors(&mut app), [0.0, 0.0]);
        assert!(app.world().get::<EventFullAlpha>(held).is_none());
    }
}
