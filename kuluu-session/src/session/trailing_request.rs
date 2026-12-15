//! The player actor request that follows an event.
//!
//! After the 0x05B that ends an event, the reference sends one more 0x016
//! for the player's own index: 4.6 s after Bastok Mines event 1
//! (docs/event-mines-opening-live-observations.json `actor_requests`) and
//! 5.3 s after Mog House event 30023
//! (docs/event-mog-house-first-talk-observations.json `actor_requests`).
//! Both gaps are within one periodic datagram of 5 s. This fit sends the
//! request on the first periodic datagram after 5 s. Only those two events
//! were observed, so whether every event end sends it is still open.

use std::time::{Duration, Instant};

/// Time from the event end to the request.
const TRAILING_REQUEST_DELAY: Duration = Duration::from_secs(5);

/// Tracks the event end and the request it schedules.
#[derive(Debug, Default)]
pub(super) struct TrailingOwnRequest {
    /// The zone of the event that still holds an end, if one does.
    pinned_zone: Option<u16>,
    /// When the request is due, and its zone.
    due: Option<(Instant, u16)>,
}

impl TrailingOwnRequest {
    /// Records whether an event still holds an end. The tick on which the
    /// last end clears schedules the request. An end that clears after the
    /// zone changed schedules nothing.
    pub(super) fn observe(&mut self, pinned: bool, zone: u16, now: Instant) {
        match (self.pinned_zone, pinned) {
            (None, true) => self.pinned_zone = Some(zone),
            (Some(event_zone), false) => {
                self.pinned_zone = None;
                if event_zone == zone {
                    self.due = Some((now + TRAILING_REQUEST_DELAY, zone));
                }
            }
            _ => {}
        }
    }

    /// Whether the request goes out with this periodic datagram. A zone
    /// change cancels it.
    pub(super) fn take_due(&mut self, zone: u16, now: Instant) -> bool {
        match self.due {
            Some((_, due_zone)) if due_zone != zone => {
                self.due = None;
                false
            }
            Some((at, _)) if now >= at => {
                self.due = None;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_follows_the_event_end_by_five_seconds_once() {
        let start = Instant::now();
        let mut trailing = TrailingOwnRequest::default();
        trailing.observe(true, 234, start);
        assert!(!trailing.take_due(234, start + Duration::from_secs(60)));
        let end = start + Duration::from_secs(181);
        trailing.observe(false, 234, end);
        assert!(!trailing.take_due(234, end + Duration::from_millis(4900)));
        assert!(trailing.take_due(234, end + TRAILING_REQUEST_DELAY));
        assert!(!trailing.take_due(234, end + Duration::from_secs(10)));
        trailing.observe(false, 234, end + Duration::from_secs(11));
        assert!(!trailing.take_due(234, end + Duration::from_secs(30)));
    }

    #[test]
    fn a_zone_change_cancels_the_request() {
        let start = Instant::now();
        let mut trailing = TrailingOwnRequest::default();
        trailing.observe(true, 234, start);
        trailing.observe(false, 234, start);
        assert!(!trailing.take_due(235, start + Duration::from_secs(6)));
        assert!(!trailing.take_due(234, start + Duration::from_secs(7)));
    }

    #[test]
    fn an_end_cleared_by_a_zone_change_schedules_nothing() {
        let start = Instant::now();
        let mut trailing = TrailingOwnRequest::default();
        trailing.observe(true, 234, start);
        trailing.observe(false, 235, start + Duration::from_secs(1));
        assert!(!trailing.take_due(235, start + Duration::from_secs(10)));
    }
}
