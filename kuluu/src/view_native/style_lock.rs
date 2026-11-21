//! The wait the client keeps between style lock requests.
//!
//! The reference refused `/lockstyle on`, `/lockstyle off` and bare
//! `/lockstyleset` for about ten seconds after it sent any of them. A refused
//! line sent nothing, printed "You must wait longer before repeating that
//! action." and left the wait where it was. The query `/lockstyle` was never
//! refused and did not start a wait
//! (docs/slash-command-november-retrial-observations.json, `style_lock_wait`).

use std::time::Duration;

use bevy::prelude::*;
use kuluu_session::state::StyleLockMode;

/// The time since the last style lock change request, kept by the action
/// shorthand plugin that owns the style lock words. Without this resource no
/// request is refused.
#[derive(Resource, Debug, Default)]
pub struct StyleLockWait {
    /// Real time of the last admitted request that was not a query.
    last_change: Option<Duration>,
}

impl StyleLockWait {
    /// The reference admitted a change 9.80 s after the previous request left
    /// it and refused one between about 9.72 and 9.84 s after. The exact wait
    /// is unobserved.
    pub const WAIT: Duration = Duration::from_millis(9_750);

    /// True when a request of `mode` may be sent at real time `now`. An
    /// admitted change restarts the wait; a refusal leaves it unchanged.
    pub fn admit(&mut self, mode: StyleLockMode, now: Duration) -> bool {
        if mode == StyleLockMode::Query {
            return true;
        }
        if self
            .last_change
            .is_some_and(|last| now.saturating_sub(last) < Self::WAIT)
        {
            return false;
        }
        self.last_change = Some(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: f64) -> Duration {
        Duration::from_secs_f64(s)
    }

    #[test]
    fn a_change_waits_for_the_previous_change() {
        let mut wait = StyleLockWait::default();
        assert!(wait.admit(StyleLockMode::On, secs(10.0)));
        assert!(!wait.admit(StyleLockMode::Off, secs(11.0)));
        assert!(!wait.admit(StyleLockMode::On, secs(19.7)));
        assert!(wait.admit(StyleLockMode::Off, secs(19.8)));
    }

    #[test]
    fn refusals_leave_the_wait_unchanged() {
        let mut wait = StyleLockWait::default();
        assert!(wait.admit(StyleLockMode::On, secs(0.0)));
        for t in 1..10 {
            assert!(!wait.admit(StyleLockMode::Off, secs(f64::from(t))));
        }
        assert!(wait.admit(StyleLockMode::Off, secs(10.0)));
    }

    #[test]
    fn a_query_is_never_refused_and_starts_no_wait() {
        let mut wait = StyleLockWait::default();
        assert!(wait.admit(StyleLockMode::Query, secs(0.0)));
        assert!(wait.admit(StyleLockMode::Off, secs(0.5)));
        assert!(wait.admit(StyleLockMode::Query, secs(1.0)));
        assert!(!wait.admit(StyleLockMode::On, secs(1.5)));
    }
}
