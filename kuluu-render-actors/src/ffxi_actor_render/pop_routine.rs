//! The pop routines of s2c 0x05B. The reference tears the named actor down and builds it again,
//! so its old effects end, `init` and the mode routine run first and the pop routine starts after
//! them (docs/model-special-mode-rule-implement-084c-w531-20261225.json, `pop_routines`).

use super::LOAD_ROUTINE;
use kuluu_render_core::snapshot::EventLog;
use kuluu_snapshot::ViewerEvent;
use std::collections::HashMap;

/// How long a pop waits before it starts. Events reach the renderer before the snapshot that
/// folds the same server packet, so an entity update sent ahead of the pop can arrive some
/// frames after it. Kuluu's own value: several snapshot translation periods.
const POP_SETTLE_SECS: f32 = 0.05;

struct PopRequest {
    routine: [u8; 4],
    settle_secs: f32,
}

/// The pops that have not started yet. Each actor holds one: a later pop replaces it, and it
/// waits for as long as the actor has no visible model.
#[derive(Default)]
pub(super) struct PopRequests {
    by_id: HashMap<u32, PopRequest>,
    events_seen: u64,
}

impl PopRequests {
    /// Ages the held pops by `delta_secs`, then takes the new ones out of `events`.
    pub(super) fn observe(&mut self, events: &EventLog, delta_secs: f32) {
        for request in self.by_id.values_mut() {
            request.settle_secs = (request.settle_secs - delta_secs).max(0.0);
        }
        for (index, event) in events.recent_with_index() {
            let ViewerEvent::ActorPopped { actor_id, routine } = event else {
                continue;
            };
            if index >= self.events_seen {
                self.by_id.insert(
                    *actor_id,
                    PopRequest {
                        routine: *routine,
                        settle_secs: POP_SETTLE_SECS,
                    },
                );
            }
        }
        self.events_seen = events.pushed_total;
    }

    /// Takes the pops that start now, in actor order. A settled pop of an entity that is not
    /// tracked is dropped.
    pub(super) fn take_due(
        &mut self,
        tracked: impl Fn(u32) -> bool,
        built: impl Fn(u32) -> bool,
    ) -> Vec<(u32, [u8; 4])> {
        let mut due = Vec::new();
        self.by_id.retain(|&world_id, request| {
            if request.settle_secs > 0.0 {
                return true;
            }
            if !tracked(world_id) {
                return false;
            }
            let starts = built(world_id);
            if starts {
                due.push((world_id, request.routine));
            }
            !starts
        });
        due.sort_unstable();
        due
    }
}

/// The rebuild moves the applied mode into the history that the rebuilt `init` reads (routine
/// field 0x3C). The reference also drops a received mode of 1 to 3 to 0; Kuluu keeps it, because
/// its pose follows the latest snapshot and the dropped value would start the mode routine again.
pub(super) fn rebuild_history(pose: &mut ffxi_actor::actor_state::SpecialPose) {
    if pose.created {
        pose.previous_mode = Some(pose.sub);
    }
}

/// Appends the routines of one popped actor to this frame's `ready` ones: `init`, the mode
/// routine of a spawn-flagged `sub`, then `pop`. A plain sub names no routine here, because the
/// reference's rebuild drops it to mode 0. An `init` that already starts this frame covers the
/// rebuild.
pub(super) fn start_pop(ready: &mut Vec<(u32, [u8; 4])>, (world_id, pop): (u32, [u8; 4]), sub: u8) {
    if !ready.contains(&(world_id, LOAD_ROUTINE)) {
        let mode = ffxi_actor::actor_state::spawn_mode_routine(sub);
        ready.retain(|&(id, routine)| id != world_id || Some(routine) != mode);
        ready.push((world_id, LOAD_ROUTINE));
        ready.extend(mode.map(|routine| (world_id, routine)));
    }
    ready.push((world_id, pop));
}

#[cfg(test)]
mod tests {
    use super::*;

    const INIT: [u8; 4] = *b"init";
    const INI1: [u8; 4] = *b"ini1";
    const POP0: [u8; 4] = *b"pop0";
    const POP1: [u8; 4] = *b"pop1";

    fn popped(pops: &[(u32, [u8; 4])]) -> EventLog {
        let mut events = EventLog::default();
        for &(actor_id, routine) in pops {
            events.push(ViewerEvent::ActorPopped { actor_id, routine });
        }
        events
    }

    /// Requests whose settle time has passed.
    fn settled(events: &EventLog) -> PopRequests {
        let mut pops = PopRequests::default();
        pops.observe(events, 0.0);
        pops.observe(events, POP_SETTLE_SECS);
        pops
    }

    #[test]
    fn a_pop_waits_for_the_snapshot_of_its_own_packet_and_starts_once() {
        let events = popped(&[(7, POP0)]);
        let mut pops = PopRequests::default();
        pops.observe(&events, 1.0);
        assert!(
            pops.take_due(|_| false, |_| false).is_empty(),
            "the entity's own snapshot can still be on its way"
        );
        pops.observe(&events, POP_SETTLE_SECS);
        assert_eq!(pops.take_due(|_| true, |_| true), [(7, POP0)]);
        pops.observe(&events, POP_SETTLE_SECS);
        assert!(pops.take_due(|_| true, |_| true).is_empty());
    }

    #[test]
    fn a_pop_waits_for_the_model_and_the_last_one_wins() {
        let mut events = popped(&[(7, POP0)]);
        let mut pops = settled(&events);
        assert!(pops.take_due(|_| true, |_| false).is_empty());
        events.push(ViewerEvent::ActorPopped {
            actor_id: 7,
            routine: POP1,
        });
        pops.observe(&events, 0.0);
        pops.observe(&events, POP_SETTLE_SECS);
        assert!(pops.take_due(|_| true, |_| false).is_empty());
        assert_eq!(pops.take_due(|_| true, |_| true), [(7, POP1)]);
    }

    #[test]
    fn a_pop_of_an_entity_that_is_not_there_is_dropped() {
        let mut pops = settled(&popped(&[(7, POP0), (8, POP1)]));
        assert_eq!(pops.take_due(|id| id == 8, |_| true), [(8, POP1)]);
        assert!(pops.take_due(|_| true, |_| true).is_empty());
    }

    #[test]
    fn a_pop_starts_after_init_and_the_mode_routine() {
        let mut ready = vec![(9, INIT)];
        start_pop(&mut ready, (7, POP0), 5);
        assert_eq!(ready, [(9, INIT), (7, INIT), (7, INI1), (7, POP0)]);

        for sub in [0, 1, 4] {
            let mut ready = Vec::new();
            start_pop(&mut ready, (7, POP1), sub);
            assert_eq!(ready, [(7, INIT), (7, POP1)], "sub {sub}");
        }
    }

    #[test]
    fn the_rebuild_keeps_the_applied_mode_as_history() {
        let mut pose = ffxi_actor::actor_state::SpecialPose {
            sub: 5,
            created: true,
            previous_mode: Some(1),
            ..Default::default()
        };
        rebuild_history(&mut pose);
        assert_eq!((pose.sub, pose.previous_mode), (5, Some(5)));

        let mut unbuilt = ffxi_actor::actor_state::SpecialPose::default();
        rebuild_history(&mut unbuilt);
        assert_eq!(unbuilt.previous_mode, None);
    }

    #[test]
    fn a_pop_joins_the_routines_that_already_start() {
        let mut ready = vec![(7, INI1)];
        start_pop(&mut ready, (7, POP0), 5);
        assert_eq!(
            ready,
            [(7, INIT), (7, INI1), (7, POP0)],
            "a mode change of the same packet runs once, inside the rebuild"
        );

        let mut first_sight = vec![(7, INIT), (7, INI1)];
        start_pop(&mut first_sight, (7, POP0), 5);
        assert_eq!(first_sight, [(7, INIT), (7, INI1), (7, POP0)]);
    }
}
