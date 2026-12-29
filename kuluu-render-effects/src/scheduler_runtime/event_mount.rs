//! The finish report of an event's mounting cue: 0x7E case 2 holds until the mount model of the
//! rider is resident (docs/reference-citation-events-vm2-contracts.json).

use bevy::prelude::*;
use kuluu_render_actors::ffxi_actor_render::FfxiRenderRoot;
use kuluu_render_actors::routine_timeline::ActorBuildPending;
use kuluu_render_actors::scene::{mount_actor_id, TrackedEntities};
use kuluu_render_core::components::MountModel;
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::snapshot::EventLog;
use kuluu_snapshot::{CutsceneActor, CutsceneCue, ViewerEvent};

use super::{cutscene_actor_server_id, CutsceneMotionDone};

/// A mount actor whose model the renderer draws.
type ResidentMount = (
    With<MountModel>,
    With<FfxiRenderRoot>,
    Without<ActorBuildPending>,
);

/// Reports each mounting cue once: when the rider's mount model is drawn, or at once when the
/// rider is not drawn, as the reference passes an actor it cannot resolve.
pub fn report_event_mounts(
    events: Option<Res<EventLog>>,
    tracked: Option<Res<TrackedEntities>>,
    table: Option<Res<EntityTable>>,
    q_resident: Query<(), ResidentMount>,
    mut awaiting: Local<Vec<CutsceneActor>>,
    mut last_seen: Local<u64>,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
) {
    let (Some(events), Some(tracked), Some(table)) = (events, tracked, table) else {
        return;
    };
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    for event in events.recent.iter().rev().take(new_count).rev() {
        match event {
            ViewerEvent::Cutscene {
                cue:
                    CutsceneCue::Mount {
                        target,
                        status_event,
                        ..
                    },
            } if *status_event != ffxi_event::STATUS_EVENT_IDLE => awaiting.push(*target),
            ViewerEvent::CutsceneEnded
            | ViewerEvent::ZoneChanged { .. }
            | ViewerEvent::Disconnected { .. } => awaiting.clear(),
            _ => {}
        }
    }
    let self_id = table.self_id();
    awaiting.retain(|&actor| {
        let loading = cutscene_actor_server_id(self_id, actor)
            .filter(|rider| tracked.by_id.contains_key(rider))
            .is_some_and(|rider| {
                !tracked
                    .by_id
                    .get(&mount_actor_id(rider))
                    .is_some_and(|&mount| q_resident.contains(mount))
            });
        if !loading {
            motion_done.write(CutsceneMotionDone {
                actor,
                key: ffxi_event::MOUNT_HOLD_KEY,
            });
        }
        loading
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::message::Messages;
    use kuluu_render_core::components::WorldEntity;

    const RIDER: u32 = 0x010E_6102;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<TrackedEntities>()
            .init_resource::<EntityTable>()
            .add_message::<CutsceneMotionDone>()
            .add_systems(Update, report_event_mounts);
        app
    }

    fn spawn(app: &mut App, id: u32) -> Entity {
        let entity = app
            .world_mut()
            .spawn(WorldEntity {
                id,
                act_index: 1,
                kind: kuluu_snapshot::EntityKind::Pc,
            })
            .id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(id, entity);
        entity
    }

    fn mount_cue(app: &mut App) {
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::Cutscene {
                cue: CutsceneCue::Mount {
                    target: CutsceneActor::Entity { server_id: RIDER },
                    status_event: ffxi_event::STATUS_EVENT_CHOCOBO,
                    mount_id: None,
                },
            });
    }

    fn reports(app: &mut App) -> usize {
        app.update();
        app.world_mut()
            .resource_mut::<Messages<CutsceneMotionDone>>()
            .drain()
            .count()
    }

    #[test]
    fn a_mounting_cue_reports_once_when_the_mount_model_is_drawn() {
        let mut app = app();
        spawn(&mut app, RIDER);
        mount_cue(&mut app);
        assert_eq!(reports(&mut app), 0);
        let mount = spawn(&mut app, mount_actor_id(RIDER));
        app.world_mut()
            .entity_mut(mount)
            .insert(MountModel(kuluu_snapshot::Mount::Other { mount_id: 1 }));
        assert_eq!(reports(&mut app), 0, "the model is not built");
        let root = app.world_mut().spawn_empty().id();
        app.world_mut()
            .entity_mut(mount)
            .insert(FfxiRenderRoot(root));
        assert_eq!(reports(&mut app), 1);
        assert_eq!(reports(&mut app), 0);
    }

    #[test]
    fn a_rider_that_is_not_drawn_reports_at_once() {
        let mut app = app();
        mount_cue(&mut app);
        assert_eq!(reports(&mut app), 1);
    }
}
