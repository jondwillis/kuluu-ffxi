use std::time::{Duration, Instant};

/// Silence from a map server that has answered the login, after which the
/// session ends. The reference shows FFXI-4001 between 88.7 and 90.7 s of
/// silence, and recovers from 68 s
/// (docs/map-silence-timeout-paired-observations-implement-084c-w458-20261225.json).
pub const MAP_SILENCE_TIMEOUT: Duration = Duration::from_secs(90);
/// Wait for the map server's first reply to the login, from the first send. The
/// reference waits 3600 frames at its 30 FPS and then shows FFXI-3001
/// (docs/map-login-wait-limit-static-read-implement-084c-w829-20261227.json).
pub const MAP_LOGIN_REPLY_TIMEOUT: Duration = Duration::from_secs(120);

/// How long the map connection may stay silent before the session ends.
pub fn silence_limit(login_answered: bool) -> Duration {
    if login_answered {
        MAP_SILENCE_TIMEOUT
    } else {
        MAP_LOGIN_REPLY_TIMEOUT
    }
}

/// The limit the connection has passed, or `None` while it may go on. An answered
/// link counts from its newest datagram, an unanswered one from its login.
pub fn silence_exceeded(
    login_answered: bool,
    since_receive: Duration,
    since_login: Duration,
) -> Option<Duration> {
    let silent = if login_answered {
        since_receive
    } else {
        since_login
    };
    let limit = silence_limit(login_answered);
    (silent > limit).then_some(limit)
}

const RATE_REFRESH: Duration = Duration::from_secs(3);
/// Silence age at which a tick lowers the percentage.
const STALL_AGE: Duration = Duration::from_secs(10);
const STALL_STEP: u8 = 6;
const RECOVER_STEP: u8 = 12;
/// Percentage a new map connection starts at, before any tick.
pub const RESET_PERCENT: u8 = 100;

/// Whether a server datagram sequence is newer than the last accepted one.
/// A duplicate or reordered-old sequence is stale. Half the sequence space
/// resolves the u16 wrap.
pub fn is_fresh_server_seq(last_accepted: Option<u16>, incoming: u16) -> bool {
    match last_accepted {
        None => true,
        Some(prev) => incoming != prev && incoming.wrapping_sub(prev) < 0x8000,
    }
}

/// Receive stamp of the newest fresh map datagram for one map connection.
///
/// The stamp starts at connection time and moves only when a fresh datagram
/// arrives. A stale datagram leaves it unchanged, so silence age keeps growing
/// through duplicates and reordering.
#[derive(Debug, Clone, Copy)]
pub struct ReceiveFreshness {
    last_accepted: Option<u16>,
    fresh_at: Instant,
}

impl ReceiveFreshness {
    pub fn new(now: Instant) -> Self {
        Self {
            last_accepted: None,
            fresh_at: now,
        }
    }

    /// Record a datagram's server sequence. Returns whether it is fresh; only
    /// a fresh datagram advances the stamp.
    pub fn accept(&mut self, seq: u16, now: Instant) -> bool {
        if !is_fresh_server_seq(self.last_accepted, seq) {
            return false;
        }
        self.last_accepted = Some(seq);
        self.fresh_at = now;
        true
    }

    /// Whether a fresh datagram has arrived since connection start.
    pub fn has_fresh(&self) -> bool {
        self.last_accepted.is_some()
    }

    /// Time since the newest fresh datagram, or since connection start before one.
    pub fn elapsed(&self) -> Duration {
        self.fresh_at.elapsed()
    }

    /// Time since the newest fresh datagram at `now`.
    pub fn age_at(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.fresh_at)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetStatsSample {
    pub send_bps: u32,
    pub recv_bps: u32,
    pub send_health: u8,
    pub recv_health: u8,
}

/// Link meter for one map connection, from `docs/network-indicator-research-20261202.md` 1.2.
///
/// A new connection starts at 100. One 3 s tick advances the meter: the
/// percentage falls 6 while the newest fresh packet is 10 s old or more and
/// recovers 12 otherwise. Loss, delay and ack lag do not move it. Rates are
/// bytes per second over the same tick.
#[derive(Debug)]
pub struct NetHealth {
    last_tick_at: Option<Instant>,
    last_total_sent: u64,
    last_total_recv: u64,
    send_bps: u32,
    recv_bps: u32,
    percent: u8,
}

impl Default for NetHealth {
    fn default() -> Self {
        Self {
            last_tick_at: None,
            last_total_sent: 0,
            last_total_recv: 0,
            send_bps: 0,
            recv_bps: 0,
            percent: RESET_PERCENT,
        }
    }
}

impl NetHealth {
    pub fn new() -> Self {
        Self::default()
    }

    /// Advance the 3 s tick. `since_last_recv` is the age of the newest fresh packet.
    /// The first call only starts the cadence.
    pub fn tick(
        &mut self,
        now: Instant,
        since_last_recv: Duration,
        total_sent: u64,
        total_recv: u64,
    ) {
        let Some(prev) = self.last_tick_at else {
            self.last_tick_at = Some(now);
            self.last_total_sent = total_sent;
            self.last_total_recv = total_recv;
            return;
        };
        let elapsed = now.saturating_duration_since(prev);
        if elapsed < RATE_REFRESH {
            return;
        }
        let ms = (elapsed.as_millis() as u64).max(1);
        let d_sent = total_sent.saturating_sub(self.last_total_sent);
        let d_recv = total_recv.saturating_sub(self.last_total_recv);
        self.send_bps = (d_sent.saturating_mul(1000) / ms) as u32;
        self.recv_bps = (d_recv.saturating_mul(1000) / ms) as u32;
        self.percent = if since_last_recv >= STALL_AGE {
            self.percent.saturating_sub(STALL_STEP)
        } else {
            self.percent.saturating_add(RECOVER_STEP).min(100)
        };
        self.last_tick_at = Some(now);
        self.last_total_sent = total_sent;
        self.last_total_recv = total_recv;
    }

    pub fn snapshot(&self) -> NetStatsSample {
        NetStatsSample {
            send_bps: self.send_bps,
            recv_bps: self.recv_bps,
            send_health: self.percent,
            recv_health: self.percent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// docs/map-silence-timeout-paired-observations-implement-084c-w458-20261225.json:
    /// the reference is still in game at 88.7 s of silence and shows the
    /// notice by 90.7 s.
    #[test]
    fn an_answered_map_may_stay_silent_for_ninety_seconds() {
        assert_eq!(silence_limit(true), Duration::from_secs(90));
    }

    #[test]
    fn an_unanswered_login_waits_two_minutes() {
        let at = |s| silence_exceeded(false, Duration::ZERO, Duration::from_secs(s));
        assert_eq!(at(120), None);
        assert_eq!(at(121), Some(MAP_LOGIN_REPLY_TIMEOUT));
    }

    /// A normal login: the age of the login no longer counts once it is answered.
    #[test]
    fn an_answered_login_counts_from_the_newest_datagram() {
        let hour = Duration::from_secs(3600);
        assert_eq!(silence_exceeded(true, Duration::from_secs(1), hour), None);
        assert_eq!(
            silence_exceeded(true, Duration::from_secs(91), hour),
            Some(MAP_SILENCE_TIMEOUT)
        );
    }

    /// Runs ticks `from..=to`, each 3 s after the one before.
    fn run(h: &mut NetHealth, t0: Instant, from: u32, to: u32, age: Duration) {
        for i in from..=to {
            h.tick(t0 + RATE_REFRESH * i, age, 0, 0);
        }
    }

    #[test]
    fn starts_full_and_stays_full_under_flow() {
        let mut h = NetHealth::new();
        let t0 = Instant::now();
        h.tick(t0, Duration::ZERO, 0, 0);
        run(&mut h, t0, 1, 5, Duration::from_millis(400));
        assert_eq!(h.snapshot().recv_health, 100);
        assert_eq!(h.snapshot().send_health, 100);
    }

    #[test]
    fn initial_state_is_full_before_any_tick() {
        let h = NetHealth::new();
        assert_eq!(h.snapshot().recv_health, RESET_PERCENT);
        assert_eq!(h.snapshot().send_health, RESET_PERCENT);
        assert_eq!(h.snapshot().send_bps, 0);
        assert_eq!(h.snapshot().recv_bps, 0);
    }

    #[test]
    fn first_tick_seeds_the_cadence_and_later_ticks_wait_three_seconds() {
        let mut h = NetHealth::new();
        let t0 = Instant::now();
        // A long silence at the seed call does not move the meter.
        h.tick(t0, Duration::from_secs(60), 0, 0);
        assert_eq!(h.snapshot().recv_health, 100);
        h.tick(
            t0 + Duration::from_millis(2999),
            Duration::from_secs(60),
            0,
            0,
        );
        assert_eq!(h.snapshot().recv_health, 100);
        h.tick(t0 + RATE_REFRESH, Duration::from_secs(10), 0, 0);
        assert_eq!(h.snapshot().recv_health, 94);
    }

    #[test]
    fn silence_steps_down_six_per_tick_after_ten_seconds() {
        let mut h = NetHealth::new();
        let t0 = Instant::now();
        h.tick(t0, Duration::ZERO, 0, 0);
        run(&mut h, t0, 1, 2, Duration::from_secs(9));
        assert_eq!(h.snapshot().recv_health, 100);
        run(&mut h, t0, 3, 5, Duration::from_secs(10));
        assert_eq!(h.snapshot().recv_health, 82);
    }

    #[test]
    fn recovery_steps_up_twelve_per_tick() {
        let mut h = NetHealth::new();
        let t0 = Instant::now();
        h.tick(t0, Duration::ZERO, 0, 0);
        run(&mut h, t0, 1, 5, Duration::from_secs(12));
        assert_eq!(h.snapshot().recv_health, 70);
        run(&mut h, t0, 6, 7, Duration::from_millis(300));
        assert_eq!(h.snapshot().recv_health, 94);
    }

    #[test]
    fn floors_at_zero_and_recovers_from_a_measured_zero() {
        let mut h = NetHealth::new();
        let t0 = Instant::now();
        h.tick(t0, Duration::ZERO, 0, 0);
        run(&mut h, t0, 1, 30, Duration::from_secs(60));
        assert_eq!(h.snapshot().recv_health, 0);
        // The zero is measured, not a placeholder: it holds under more silence
        // and recovers only on a tick with a fresh packet.
        run(&mut h, t0, 31, 32, Duration::from_secs(60));
        assert_eq!(h.snapshot().recv_health, 0);
        run(&mut h, t0, 33, 33, Duration::from_millis(200));
        assert_eq!(h.snapshot().recv_health, 12);
    }

    #[test]
    fn clock_jump_applies_one_tick_and_backward_time_does_not_move_the_meter() {
        let mut h = NetHealth::new();
        let t0 = Instant::now();
        h.tick(t0, Duration::ZERO, 0, 0);
        h.tick(
            t0 + Duration::from_secs(3600),
            Duration::from_secs(60),
            400,
            800,
        );
        assert_eq!(h.snapshot().recv_health, 94);
        assert_eq!(h.snapshot().send_bps, 0);
        assert_eq!(h.snapshot().recv_bps, 0);
        let before = h.snapshot();
        // A clock that reads earlier than the last tick is ignored.
        h.tick(t0, Duration::from_secs(60), 0, 0);
        assert_eq!(h.snapshot(), before);
    }

    #[test]
    fn a_new_connection_resets_to_full() {
        let mut old = NetHealth::new();
        let t0 = Instant::now();
        old.tick(t0, Duration::ZERO, 0, 0);
        run(&mut old, t0, 1, 5, Duration::from_secs(12));
        assert_eq!(old.snapshot().recv_health, 70);

        let mut fresh = NetHealth::new();
        assert_eq!(fresh.snapshot().recv_health, 100);
        fresh.tick(t0 + Duration::from_secs(60), Duration::ZERO, 0, 0);
        assert_eq!(fresh.snapshot().recv_health, 100);
    }

    #[test]
    fn rate_first_sample_seeds_then_computes_bps() {
        let mut h = NetHealth::new();
        let t0 = Instant::now();
        h.tick(t0, Duration::ZERO, 0, 0);
        assert_eq!(h.snapshot().send_bps, 0);
        h.tick(t0 + RATE_REFRESH, Duration::ZERO, 600, 1800);
        let s = h.snapshot();
        assert_eq!(s.send_bps, 200);
        assert_eq!(s.recv_bps, 600);
    }

    #[test]
    fn rate_holds_until_refresh_interval_elapses() {
        let mut h = NetHealth::new();
        let t0 = Instant::now();
        h.tick(t0, Duration::ZERO, 0, 0);
        h.tick(t0 + Duration::from_millis(500), Duration::ZERO, 9000, 9000);
        assert_eq!(h.snapshot().recv_bps, 0);
        h.tick(t0 + RATE_REFRESH, Duration::ZERO, 9000, 9000);
        assert_eq!(h.snapshot().recv_bps, 3000);
    }

    #[test]
    fn freshness_starts_at_connection_time_and_moves_only_on_a_fresh_sequence() {
        let t0 = Instant::now();
        let mut fresh = ReceiveFreshness::new(t0);
        assert!(!fresh.has_fresh());
        assert_eq!(
            fresh.age_at(t0 + Duration::from_secs(10)),
            Duration::from_secs(10)
        );

        assert!(fresh.accept(42, t0 + Duration::from_secs(1)));
        assert!(fresh.has_fresh());
        assert_eq!(
            fresh.age_at(t0 + Duration::from_secs(10)),
            Duration::from_secs(9)
        );

        // Duplicate and reordered-old datagrams are stale and keep the stamp.
        assert!(!fresh.accept(42, t0 + Duration::from_secs(2)));
        assert!(!fresh.accept(41, t0 + Duration::from_secs(3)));
        assert_eq!(
            fresh.age_at(t0 + Duration::from_secs(10)),
            Duration::from_secs(9)
        );

        assert!(fresh.accept(43, t0 + Duration::from_secs(4)));
        assert_eq!(
            fresh.age_at(t0 + Duration::from_secs(10)),
            Duration::from_secs(6)
        );
    }

    #[test]
    fn freshness_survives_sequence_wrap() {
        assert!(is_fresh_server_seq(None, 0));
        assert!(is_fresh_server_seq(None, 5000));
        assert!(!is_fresh_server_seq(Some(42), 42));
        assert!(is_fresh_server_seq(Some(42), 43));
        assert!(!is_fresh_server_seq(Some(43), 42));
        assert!(is_fresh_server_seq(Some(0xFFFF), 0x0001));
        assert!(!is_fresh_server_seq(Some(0x0001), 0xFFFF));

        let t0 = Instant::now();
        let mut fresh = ReceiveFreshness::new(t0);
        assert!(fresh.accept(0xFFFF, t0 + Duration::from_secs(1)));
        assert!(fresh.accept(0x0000, t0 + Duration::from_secs(2)));
        assert!(!fresh.accept(0xFFFE, t0 + Duration::from_secs(3)));
        assert_eq!(
            fresh.age_at(t0 + Duration::from_secs(12)),
            Duration::from_secs(10)
        );
    }
}
