//! The routine that an event script names for a door actor (opcode 0x2C).

use bevy::prelude::*;
use kuluu_render_actors::scene::TrackedEntities;
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::snapshot::EventLog;
use kuluu_render_effects::scheduler_runtime::{
    cutscene_actor_server_id, enqueue_routine, is_door_actor, starts_event_hidden,
    CutsceneMotionDone,
};
use kuluu_snapshot::{CutsceneActor, CutsceneCue, ViewerEvent};

use super::{door_routine, ZoneDoors};

/// One cue that starts a named routine on a door actor.
#[derive(Debug, Clone, Copy)]
pub(super) struct EventDoorRoutine {
    actor: CutsceneActor,
    actor_id: u32,
    partner: CutsceneActor,
    key: [u8; 4],
}

/// Starts the routine that an event names for a door actor. The search is that of
/// [`trigger_server_door_routines`], over the map that is drawn, so a scene map's own routines
/// run. The routine poses the leaves of the actor's FourCC, whichever directory holds it: map 584
/// has leaves for `_gi1` and `_gi2` but routines for `_gi0` only
/// (docs/charts/npc-event-scene-map-doors.md).
///
/// A cue that arrives while the map's directories load waits for them. Every cue for a door gets
/// one end report, from the routine or from here when nothing starts, because the event can wait
/// for it. [`dispatch_cutscene_motion`] owns the cue for every other actor.
///
/// [`trigger_server_door_routines`]: super::trigger_server_door_routines
/// [`dispatch_cutscene_motion`]: kuluu_render_effects::scheduler_runtime::dispatch_cutscene_motion
pub(super) fn trigger_event_door_routines(
    events: Res<EventLog>,
    table: Res<EntityTable>,
    tracked: Res<TrackedEntities>,
    doors: Res<ZoneDoors>,
    mut pending: Local<Vec<EventDoorRoutine>>,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
) {
    let resolve = |actor| cutscene_actor_server_id(table.self_id(), actor);
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    for ev in events.recent.iter().rev().take(new_count).rev() {
        match *ev {
            ViewerEvent::Cutscene {
                cue:
                    CutsceneCue::ActorMotion {
                        actor,
                        partner,
                        key,
                    },
            } => {
                let door = resolve(actor).filter(|&id| is_door_actor(&table, id));
                pending.extend(door.map(|actor_id| EventDoorRoutine {
                    actor,
                    actor_id,
                    partner,
                    key,
                }));
            }
            ViewerEvent::ZoneChanged { .. } | ViewerEvent::Disconnected { .. } => pending.clear(),
            _ => {}
        }
    }
    if doors.load.is_some() {
        return;
    }
    for EventDoorRoutine {
        actor,
        actor_id,
        partner,
        key,
    } in pending.drain(..)
    {
        let started = resolve(partner).and_then(|partner_id| {
            let &door = tracked.by_id.get(&actor_id)?;
            let &target = tracked.by_id.get(&partner_id)?;
            let mut active = door_routine(doors.first_holding(&key)?, &key, target)?;
            active.cutscene_motion_actor = Some(actor);
            active.event_hidden_at_start = Some(starts_event_hidden(&table, actor_id, partner_id));
            Some((door, active))
        });
        if let Some((door, active)) = started {
            enqueue_routine(&mut commands, door, active);
        } else {
            motion_done.write(CutsceneMotionDone { actor, key });
        }
    }
}
