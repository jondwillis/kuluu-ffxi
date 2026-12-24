//! The event countdown window's clock (docs/event-timer-observations-implement-3417-20261223.json).

use std::time::{Duration, Instant};

use super::{EventCue, EventVm};

/// The window counts its operand down at this rate.
const UNITS_PER_SECOND: u32 = 60;

impl EventVm {
    /// Open the window at `units`, or restart the open one.
    pub(super) fn open_event_timer(&mut self, units: u32, now: Instant) {
        let length = Duration::from_secs(u64::from(units)) / UNITS_PER_SECOND;
        self.event_signals.lock().unwrap().timer_ends = Some(now + length);
        self.cues.push(EventCue::Timer { units: Some(units) });
    }

    pub(super) fn close_event_timer(&mut self) {
        self.event_signals.lock().unwrap().timer_ends = None;
        self.cues.push(EventCue::Timer { units: None });
    }

    /// The whole units left, and 0 for a closed window.
    pub(super) fn event_timer_units(&self, now: Instant) -> i32 {
        let ends = self.event_signals.lock().unwrap().timer_ends;
        let left = ends.map_or(Duration::ZERO, |ends| ends.saturating_duration_since(now));
        (left.as_secs_f64() * f64::from(UNITS_PER_SECOND)) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::super::{StepResult, OP_END};
    use super::*;
    use ffxi_dat::event_dat::{EventBlock, ZONE_PLAYER_ACTOR};

    fn run(vm: &mut EventVm) -> Vec<EventCue> {
        while vm.step() != StepResult::Done {}
        vm.take_cues()
    }

    fn vm(event_data: Vec<u8>, references: Vec<u32>) -> EventVm {
        let block = EventBlock {
            actor: ZONE_PLAYER_ACTOR,
            event_ids: vec![7],
            event_offsets: vec![0],
            references,
            event_data,
        };
        EventVm::start_at(&block, 0, 5, vec![])
    }

    #[test]
    fn the_window_cases_open_read_and_close_the_countdown() {
        // Open at reference 0, read into work 0, close, read into work 1.
        let mut vm = vm(
            vec![
                0xB4, 0x0A, 0x00, 0x80, 0xB4, 0x0C, 0x00, 0x00, 0xB4, 0x0B, 0xB4, 0x0C, 0x01, 0x00,
                OP_END,
            ],
            vec![3600],
        );
        assert_eq!(
            run(&mut vm),
            [
                EventCue::Timer { units: Some(3600) },
                EventCue::Timer { units: None }
            ]
        );
        let open = vm.actor_state.lock().unwrap().work_local[0];
        assert!((3500..=3600).contains(&open), "{open}");
        assert_eq!(vm.actor_state.lock().unwrap().work_local[1], 0);
    }

    #[test]
    fn the_countdown_reads_whole_units_and_stops_at_zero() {
        let mut vm = vm(vec![OP_END], vec![]);
        let start = Instant::now();
        assert_eq!(vm.event_timer_units(start), 0);
        vm.open_event_timer(3600, start);
        assert_eq!(vm.event_timer_units(start), 3600);
        let later = start + Duration::from_millis(1_010);
        assert_eq!(vm.event_timer_units(later), 3539);
        assert_eq!(vm.event_timer_units(start + Duration::from_secs(61)), 0);
        vm.close_event_timer();
        assert_eq!(vm.event_timer_units(later), 0);
    }
}
