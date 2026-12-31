//! The hold on the Moogle menu, the house commands and the storage windows after a job choice.
//!
//! The reference compares whole seconds, so the hold lasts more than 3 s and at most 4 s
//! (docs/charts/packet-request-bytes.md, Hold after a job choice).

use std::time::Instant;

const HOLD_SECONDS: u64 = 3;

#[derive(Debug)]
pub(super) struct MoogleHold {
    /// Where the count of whole seconds starts.
    clock: Instant,
    /// The last second that still refuses.
    last_second: Option<u64>,
}

impl MoogleHold {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            clock: now,
            last_second: None,
        }
    }

    fn second(&self, now: Instant) -> u64 {
        now.saturating_duration_since(self.clock).as_secs()
    }

    pub(super) fn start(&mut self, now: Instant) {
        self.last_second = Some(self.second(now) + HOLD_SECONDS);
    }

    /// Whether the hold ends now. It answers yes once.
    pub(super) fn take_end(&mut self, now: Instant) -> bool {
        let second = self.second(now);
        self.last_second.take_if(|last| *last < second).is_some()
    }

    /// Whether the hold runs. It runs until [`Self::take_end`], so the session and the viewer
    /// see the same end.
    pub(super) fn held(&self) -> bool {
        self.last_second.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_hold_ends_with_the_fourth_whole_second() {
        let zero = Instant::now();
        let at = |ms| zero + Duration::from_millis(ms);
        for (chosen, held_at, free_at) in [(1_000, 4_999, 5_000), (1_900, 4_999, 5_000)] {
            let mut hold = MoogleHold::new(zero);
            assert!(!hold.held());
            hold.start(at(chosen));
            assert!(!hold.take_end(at(held_at)), "chosen at {chosen}");
            assert!(hold.held());
            assert!(hold.take_end(at(free_at)), "chosen at {chosen}");
            assert!(!hold.held());
            assert!(!hold.take_end(at(free_at)), "the end is reported once");
        }
    }

    #[test]
    fn a_second_choice_starts_the_hold_again() {
        let zero = Instant::now();
        let at = |s| zero + Duration::from_secs(s);
        let mut hold = MoogleHold::new(zero);
        hold.start(at(0));
        hold.start(at(2));
        assert!(!hold.take_end(at(5)));
        assert!(hold.take_end(at(6)));
    }
}
