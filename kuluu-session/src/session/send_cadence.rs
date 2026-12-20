//! Spacing of the periodic map datagram.
//!
//! The reference sends its periodic datagram on one timer. While the server
//! keeps up, the interval stays at the base. Each send that finds an earlier
//! datagram still unacknowledged adds a step, up to a limit, and the first
//! send in sync drops the interval back by one base
//! (docs/network-indicator-research-20261202.md section 1.4). A paired
//! Bastok Mines trial measured idle in-sync gaps of 0.41 s and gaps that grow
//! by about 50 ms on a loaded server
//! (docs/event-send-cadence-paired-w-impl-j-20261213.json). A faster fixed
//! cadence makes the LSB map server answer each datagram with a copy of its
//! last one, which starves new data and slowed event participant loads.

use std::time::{Duration, Instant};

/// Interval while the server keeps up.
const SEND_BASE_INTERVAL: Duration = Duration::from_millis(400);

/// Growth per send while an earlier datagram is unacknowledged.
const SEND_BACKOFF_STEP: Duration = Duration::from_millis(50);

/// Largest growth above the base.
const SEND_BACKOFF_LIMIT: Duration = Duration::from_millis(3000);

/// The session tick runs on a 100 ms grid and can fire a few ms early. A send
/// due within this margin goes out on this tick, not on the next one.
const TICK_SLACK: Duration = Duration::from_millis(10);

#[derive(Debug)]
pub(super) struct SendCadence {
    interval: Duration,
    last_send: Option<Instant>,
}

impl Default for SendCadence {
    fn default() -> Self {
        Self {
            interval: SEND_BASE_INTERVAL,
            last_send: None,
        }
    }
}

impl SendCadence {
    pub(super) fn interval(&self) -> Duration {
        self.interval
    }

    /// Whether the periodic datagram is due.
    pub(super) fn due(&self, now: Instant) -> bool {
        self.last_send
            .is_none_or(|last| now + TICK_SLACK >= last + self.interval)
    }

    /// Takes the items held for the periodic send when it is due. An item
    /// requested between sends waits 0 to one interval for it.
    pub(super) fn take_held<T>(&self, held: &mut Vec<T>, now: Instant) -> Vec<T> {
        if self.due(now) {
            std::mem::take(held)
        } else {
            Vec::new()
        }
    }

    /// Records a sent datagram. `unacked` counts the sent datagrams that the
    /// server has not acknowledged, this one included.
    pub(super) fn sent(&mut self, now: Instant, unacked: usize) {
        self.interval = if unacked <= 1 {
            self.interval
                .saturating_sub(SEND_BASE_INTERVAL)
                .max(SEND_BASE_INTERVAL)
        } else {
            (self.interval + SEND_BACKOFF_STEP).min(SEND_BASE_INTERVAL + SEND_BACKOFF_LIMIT)
        };
        self.last_send = Some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn in_sync_sends_keep_the_base_interval() {
        let start = Instant::now();
        let mut cadence = SendCadence::default();
        assert!(cadence.due(start));
        cadence.sent(start, 1);
        assert!(!cadence.due(start + ms(300)));
        assert!(cadence.due(start + ms(395)));
        cadence.sent(start + ms(400), 1);
        assert_eq!(cadence.interval(), SEND_BASE_INTERVAL);
    }

    #[test]
    fn lagging_server_grows_the_interval_to_the_limit() {
        let start = Instant::now();
        let mut cadence = SendCadence::default();
        for send in 1..=4 {
            cadence.sent(start, 2);
            assert_eq!(cadence.interval(), SEND_BASE_INTERVAL + ms(50) * send);
        }
        for _ in 0..100 {
            cadence.sent(start, 9);
        }
        assert_eq!(cadence.interval(), ms(3400));
    }

    #[test]
    fn a_send_in_sync_drops_one_base_but_not_below_it() {
        let start = Instant::now();
        let mut cadence = SendCadence::default();
        for _ in 0..20 {
            cadence.sent(start, 3);
        }
        assert_eq!(cadence.interval(), ms(1400));
        cadence.sent(start, 1);
        assert_eq!(cadence.interval(), ms(1000));
        cadence.sent(start, 0);
        cadence.sent(start, 0);
        cadence.sent(start, 0);
        assert_eq!(cadence.interval(), SEND_BASE_INTERVAL);
    }

    #[test]
    fn held_chat_leaves_on_the_next_periodic_send() {
        let start = Instant::now();
        let mut cadence = SendCadence::default();
        cadence.sent(start, 1);
        // Ticks run on a 100 ms grid. A request at any offset leaves at the
        // first tick that finds the send due: a delay of 0 to one interval.
        for request in [0u64, 50, 150, 399] {
            let mut held = vec!["!cs"];
            let mut tick = 0;
            let released = loop {
                let now = start + ms(tick);
                if tick >= request {
                    let out = cadence.take_held(&mut held, now);
                    if !out.is_empty() {
                        break tick;
                    }
                }
                tick += 100;
            };
            assert!(released >= request, "request {request}");
            assert!(released - request <= 400, "request {request}");
            assert_eq!(released, 400, "request {request}");
        }
        let mut held = vec!["!cs"];
        assert!(cadence.take_held(&mut held, start + ms(100)).is_empty());
        assert_eq!(held.len(), 1);
    }
}
