use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const MAP_SILENCE_TIMEOUT: Duration = Duration::from_secs(60);

const RATE_REFRESH: Duration = Duration::from_secs(3);
/// Silence age at which a tick lowers the percentage.
const STALL_AGE: Duration = Duration::from_secs(10);
const STALL_STEP: u8 = 6;
const RECOVER_STEP: u8 = 12;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetStatsSample {
    pub send_bps: u32,
    pub recv_bps: u32,
    pub send_health: u8,
    pub recv_health: u8,
}

/// Link meter driven by one 3 s tick: the percentage falls while the newest
/// fresh packet is 10 s old or more and recovers otherwise. Loss, delay and
/// ack lag do not move it. Rates are bytes per second over the same tick.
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
            percent: 100,
        }
    }
}

impl NetHealth {
    pub fn new() -> Self {
        Self::default()
    }

    /// Advance the 3 s tick. `since_last_recv` is the age of the newest fresh packet.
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
        let elapsed = now.duration_since(prev);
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
    fn floors_at_zero() {
        let mut h = NetHealth::new();
        let t0 = Instant::now();
        h.tick(t0, Duration::ZERO, 0, 0);
        run(&mut h, t0, 1, 30, Duration::from_secs(60));
        assert_eq!(h.snapshot().recv_health, 0);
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
}
