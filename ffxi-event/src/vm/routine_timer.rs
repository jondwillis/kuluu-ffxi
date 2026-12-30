//! The timers that 0x5F cases 5 and 6 set beside the routine they start, and that case 7 waits
//! on. A timer has its own length, so the wait can end before or after the routine
//! (docs/event-routine-timer-0x5f-static-implement-2d89-20261229.json).

use super::{EventVm, SUBSCHED_ACTORS_OFS, SUBSCHED_TIMER_KEY_OFS};
use crate::cue::{ActorLookup, FourCc};

#[derive(Default)]
pub(super) struct RoutineTimers(Vec<RoutineTimer>);

struct RoutineTimer {
    actor: ActorLookup,
    key: FourCc,
    remaining_units: f32,
}

impl RoutineTimers {
    /// A timer that reaches 0 lasts until the next update.
    pub(super) fn tick(&mut self, units: f32) {
        for timer in &mut self.0 {
            timer.remaining_units -= units;
        }
        self.0.retain(|timer| timer.remaining_units >= 0.0);
    }

    fn runs(&self, actor: ActorLookup, key: FourCc) -> bool {
        self.0
            .iter()
            .any(|timer| timer.actor == actor && timer.key == key)
    }
}

impl EventVm {
    fn timer_actor(&self, actor: ActorLookup) -> ActorLookup {
        self.resolve_member_lookup(self.resolve_hold_actor(actor))
    }

    pub(super) fn start_routine_timer(&mut self, actor: ActorLookup, key: FourCc, units: i32) {
        let timer = RoutineTimer {
            actor: self.timer_actor(actor),
            key,
            remaining_units: units as f32,
        };
        self.event_signals
            .lock()
            .unwrap()
            .routine_timers
            .0
            .push(timer);
    }

    /// Whether 0x5F case 7 holds in this update.
    pub(super) fn routine_timer_holds(&self) -> bool {
        let partner_ofs = SUBSCHED_ACTORS_OFS + 4;
        if !self.operand_resolves(SUBSCHED_ACTORS_OFS) || !self.operand_resolves(partner_ofs) {
            return false;
        }
        let actor = self.timer_actor(ActorLookup(self.eventgetcode2(SUBSCHED_ACTORS_OFS)));
        let key = self.fourcc_at(SUBSCHED_TIMER_KEY_OFS);
        self.event_signals
            .lock()
            .unwrap()
            .routine_timers
            .runs(actor, key)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::cue::EventCue;
    use crate::vm::{StepResult, OP_END, OP_SUBSCHED};
    use ffxi_dat::event_dat::{EventBlock, ZONE_PLAYER_ACTOR};

    const ACTOR: u32 = 17_969_955;
    const FILE: u32 = 3861;
    const UNITS: u32 = 100;
    const FRAME: f32 = 1.0 / 30.0;

    fn actors_and_key(key: &[u8; 4]) -> Vec<u8> {
        let mut bytes = ACTOR.to_le_bytes().repeat(2);
        bytes.extend_from_slice(key);
        bytes
    }

    fn start(case: u8, key: &[u8; 4]) -> Vec<u8> {
        let mut op = vec![OP_SUBSCHED, case, 0x00, 0x80];
        op.extend(actors_and_key(key));
        op.extend_from_slice(&[0x01, 0x80]);
        op
    }

    fn wait(key: &[u8; 4]) -> Vec<u8> {
        let mut op = vec![OP_SUBSCHED, 0x07];
        op.extend(actors_and_key(key));
        op
    }

    /// The updates up to the end of the event, and the keys of the routines it started.
    fn run(ops: &[Vec<u8>], actor_type: u8) -> (usize, Vec<FourCc>) {
        let mut event_data = ops.concat();
        event_data.push(OP_END);
        let block = EventBlock {
            actor: ZONE_PLAYER_ACTOR,
            event_ids: vec![7],
            event_offsets: vec![0],
            references: vec![FILE, UNITS],
            event_data,
        };
        let mut vm = EventVm::start_at(&block, 0, 5, vec![]);
        let index = ActorLookup::member(ACTOR).target_index().unwrap();
        vm.set_actor_types(&HashMap::from([
            (ACTOR, actor_type),
            (u32::from(index), actor_type),
        ]));
        let mut keys = Vec::new();
        for update in 0..200 {
            let result = vm.step();
            keys.extend(vm.take_cues().into_iter().filter_map(|cue| match cue {
                EventCue::ExtScheduler { key, .. } => Some(key),
                _ => None,
            }));
            if result == StepResult::Done {
                return (update, keys);
            }
            vm.tick(FRAME);
        }
        panic!("the event did not end");
    }

    /// Zone 291 event 9 at 0x11BD: `tlk0` with 100 units, then the wait.
    #[test]
    fn a_timed_start_plays_the_routine_and_its_wait_lasts_the_given_units() {
        for (case, actor_type) in [(5, 2), (6, 1)] {
            let (updates, keys) = run(&[start(case, b"tlk0"), wait(b"tlk0")], actor_type);
            assert!((50..=51).contains(&updates), "case {case}: {updates}");
            assert_eq!(keys, [*b"tlk0"], "case {case}");
        }
    }

    #[test]
    fn a_timer_wait_passes_without_a_timer_of_its_routine() {
        assert_eq!(run(&[wait(b"tlk0")], 2).0, 0);
        assert_eq!(run(&[start(5, b"tlk0"), wait(b"tlk1")], 2).0, 0);
        assert_eq!(
            run(&[start(3, b"tlk0")[..16].to_vec(), wait(b"tlk0")], 2).0,
            0
        );
    }
}
