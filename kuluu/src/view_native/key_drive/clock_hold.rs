//! The `clock_hold` read-only query: the Vana'diel weekday, and whether the clock is held, who holds it
//! and at what time.
//!
//! A cutscene `ClockHold` cue freezes the shared `VanaClock`; the HUD clock is hidden during events,
//! so this reading is the only way to see the held hour. `override_ticks` counts 1/60 Vana-second
//! since midnight and is -1 when the clock runs, the same convention as the reference readback's
//! `clock_override_ticks`, so a pair compares one number. The reading reports state only.

use kuluu_render::vana_time::{ClockHoldOrigin, VanaClock, VanaDate};

fn origin_name(origin: ClockHoldOrigin) -> &'static str {
    match origin {
        ClockHoldOrigin::Cutscene => "cutscene",
        ClockHoldOrigin::AnimationRoom => "animation_room",
        ClockHoldOrigin::TitleScene => "title_scene",
        ClockHoldOrigin::DebugRow => "debug_row",
    }
}

pub(super) fn reading(controls: &super::HostControlRequests) -> serde_json::Value {
    response(controls.vana_clock.as_deref())
}

pub(super) fn response(clock: Option<&VanaClock>) -> serde_json::Value {
    let Some(clock) = clock else {
        return serde_json::json!({"query": "clock_hold", "status": "resources_unavailable"});
    };
    let held = clock.held_time_of_day();
    serde_json::json!({
        "query": "clock_hold",
        "status": "ok",
        "weekday": VanaDate::from_earth_unix(clock.earth_unix_secs_now()).weekday.name(),
        "active": held.is_some(),
        "origin": clock.hold_origin().map(origin_name),
        "hour": held.map(|(hour, _, _)| hour),
        "minute": held.map(|(_, minute, _)| minute),
        "override_ticks": held.map_or(-1, |(_, _, ticks)| ticks as i64),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"clock_hold"}"#),
            Some(KeyMsg::Query(StateQuery::ClockHold))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"clock_hold","id":"x"}"#).is_none());
    }

    #[test]
    fn missing_clock_reports_unavailable() {
        assert_eq!(response(None)["status"], "resources_unavailable");
    }

    #[test]
    fn weekday_follows_the_clock_the_scene_reads() {
        let clock = VanaClock::frozen_at_unix(
            kuluu_render::vana_time::EARTH_EPOCH_UNIX,
            ClockHoldOrigin::DebugRow,
        );
        assert_eq!(response(Some(&clock))["weekday"], "Firesday");
    }

    #[test]
    fn running_clock_reports_no_hold() {
        let reply = response(Some(&VanaClock::anchored_at_hour(6.0)));
        assert_eq!(reply["active"], false);
        assert_eq!(reply["override_ticks"], -1);
        assert!(reply["origin"].is_null() && reply["hour"].is_null());
    }

    #[test]
    fn cutscene_hold_reports_hour_and_clears_on_thaw() {
        let mut clock = VanaClock::anchored_at_hour(6.0);
        clock.freeze_at_hour_minute(18, 30, ClockHoldOrigin::Cutscene);
        let reply = response(Some(&clock));
        assert_eq!(reply["active"], true);
        assert_eq!(reply["origin"], "cutscene");
        assert_eq!(
            (reply["hour"].as_u64(), reply["minute"].as_u64()),
            (Some(18), Some(30))
        );
        assert_eq!(reply["override_ticks"], (18 * 3600 + 30 * 60) * 60);
        clock.thaw();
        assert_eq!(response(Some(&clock))["active"], false);
    }
}
