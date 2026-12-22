//! The odds board's refresh clock: the c2s 0x09B kind 1 it sends again while
//! it stays open, spaced by the time left until betting closes.
//!
//! Observed in the pinned client (docs/chocobet-research-20261202.md, "Board
//! refresh"): 30 s apart with 3 minutes or more left, 15 s apart under 3
//! minutes, 10 s apart under 1 minute, and no more once betting closed. The
//! client also sends duplicates of a request after some refreshes and floods
//! the server after the close; Kuluu sends one request each time.

use std::time::{Duration, Instant};

const SOON: Duration = Duration::from_secs(180);
const LAST_CALL: Duration = Duration::from_secs(60);
const FAR_PERIOD: Duration = Duration::from_secs(30);
const SOON_PERIOD: Duration = Duration::from_secs(15);
const LAST_CALL_PERIOD: Duration = Duration::from_secs(10);

/// The spacing before the next request, `None` once betting has closed.
fn period(left: Duration) -> Option<Duration> {
    if left.is_zero() {
        None
    } else if left < LAST_CALL {
        Some(LAST_CALL_PERIOD)
    } else if left < SOON {
        Some(SOON_PERIOD)
    } else {
        Some(FAR_PERIOD)
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct BoardRefresh {
    selector: i32,
    closes: Instant,
    due: Option<Instant>,
}

impl BoardRefresh {
    /// A board that opened `now` and has already sent its first request.
    pub(crate) fn open(selector: i32, betting: Duration, now: Instant) -> Self {
        let closes = now + betting;
        Self {
            selector,
            closes,
            due: period(betting).map(|period| now + period),
        }
    }

    /// Time until the next request, `None` when none follows.
    pub(crate) fn remaining(&self, now: Instant) -> Option<Duration> {
        self.due.map(|due| due.saturating_duration_since(now))
    }

    /// The selector to request again, once per due time.
    pub(crate) fn take_due(&mut self, now: Instant) -> Option<i32> {
        if now < self.due? {
            return None;
        }
        self.due = period(self.closes.saturating_duration_since(now)).map(|period| now + period);
        Some(self.selector)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_close_in_as_betting_ends_and_stop_at_the_close() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut board = BoardRefresh::open(1, Duration::from_secs(200), start);
        assert_eq!(board.take_due(at(29)), None);
        assert_eq!(board.take_due(at(30)), Some(1));
        assert_eq!(board.remaining(at(30)), Some(Duration::from_secs(15)));
        assert_eq!(board.take_due(at(45)), Some(1));
        assert_eq!(board.take_due(at(141)), Some(1));
        assert_eq!(board.remaining(at(141)), Some(Duration::from_secs(10)));
        assert_eq!(board.take_due(at(200)), Some(1));
        assert_eq!(board.remaining(at(200)), None);
        assert_eq!(board.take_due(at(900)), None);
    }

    #[test]
    fn a_board_opened_after_the_close_never_asks_again() {
        let now = Instant::now();
        let mut board = BoardRefresh::open(0, Duration::ZERO, now);
        assert_eq!(board.take_due(now + Duration::from_secs(600)), None);
    }
}
