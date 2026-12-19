//! The `routine_clock` read-only query: the routine frames and host seconds of every update so far.
//!
//! The reference publishes 2 routine frames per paced update in a world zone, about 58.4 per second
//! (docs/world-routine-clock-rate-implement-2660-w47-20261219.json). Two readings some seconds
//! apart give the same rate for Kuluu, so a pair compares one number.

use kuluu_render::scheduler_runtime::RoutineClock;

pub(super) fn reading(controls: &super::HostControlRequests) -> serde_json::Value {
    response(controls.routine_clock.as_deref())
}

pub(super) fn response(clock: Option<&RoutineClock>) -> serde_json::Value {
    let Some(clock) = clock else {
        return serde_json::json!({"query": "routine_clock", "status": "resources_unavailable"});
    };
    serde_json::json!({
        "query": "routine_clock",
        "status": "ok",
        "paced": clock.is_paced(),
        "frames": clock.frames(),
        "total_frames": clock.total_frames(),
        "total_host_secs": clock.total_host_secs(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"routine_clock"}"#),
            Some(KeyMsg::Query(StateQuery::RoutineClock))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"routine_clock","id":"x"}"#).is_none());
    }

    #[test]
    fn missing_clock_reports_unavailable() {
        assert_eq!(response(None)["status"], "resources_unavailable");
    }

    #[test]
    fn paced_clock_reports_its_totals() {
        let mut clock = RoutineClock::paced();
        clock.advance(1.0 / 15.0);
        let reply = response(Some(&clock));
        assert_eq!(reply["paced"], true);
        assert_eq!(reply["total_frames"], 2.0);
        assert!((reply["total_host_secs"].as_f64().unwrap() - 1.0 / 15.0).abs() < 1e-6);
    }
}
