//! The `event_state` read-only query: the scene wind pair an event set and the per-actor event flag bits.
//!
//! `wind.base` and `wind.width` are the pair in force: the raw 0x97 work operands while an event
//! holds an override (`wind.active` true), else the rest pair. `wind.saved` is the pair the
//! override replaced, and null without one. Each `actors` entry carries the server id and one
//! boolean per event flag bit (0x33 floor-snap hold, 0x92 and 0x94). The reading reports state only.

use kuluu_snapshot::{EventWind, SceneSnapshot};

pub(super) fn response(snapshot: Option<&SceneSnapshot>) -> serde_json::Value {
    let Some(snapshot) = snapshot else {
        return serde_json::json!({"query": "event_state", "status": "scene_unavailable"});
    };
    let wind = snapshot.scene_wind();
    let active = snapshot.event_wind.is_some();
    let saved = active.then_some(EventWind::REST);
    serde_json::json!({
        "query": "event_state",
        "status": "ok",
        "wind": {
            "active": active,
            "base": wind.base,
            "width": wind.width,
            "saved": saved.map(|w| serde_json::json!({"base": w.base, "width": w.width})),
        },
        "actors": snapshot.event_actor_flags.iter().map(|f| serde_json::json!({
            "id": f.id,
            "floor_snap_hold": f.floor_snap_hold,
            "extra_a": f.extra_a,
            "extra_b": f.extra_b,
            "words": {
                "0x120": f.word_120(),
                "0x128": f.word_128(),
                "0x12c": f.word_12c(),
            },
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};
    use kuluu_snapshot::{EventActorFlags, EventWind};

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"event_state"}"#),
            Some(KeyMsg::Query(StateQuery::EventState))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"event_state","since":1}"#).is_none());
    }

    #[test]
    fn missing_scene_is_reported() {
        assert_eq!(response(None)["status"], "scene_unavailable");
    }

    #[test]
    fn reports_the_override_and_the_flag_bits() {
        let mut snapshot = SceneSnapshot::default();
        let rest = response(Some(&snapshot));
        assert_eq!(rest["wind"]["active"], false);
        assert_eq!(rest["wind"]["base"], 4);
        assert_eq!(rest["wind"]["width"], 10);
        assert!(rest["wind"]["saved"].is_null());
        snapshot.event_wind = Some(EventWind { base: 0, width: 1 });
        snapshot.event_actor_flags = vec![EventActorFlags {
            id: 644,
            floor_snap_hold: true,
            op_a5: true,
            ..Default::default()
        }];
        let reading = response(Some(&snapshot));
        assert_eq!(reading["wind"]["active"], true);
        assert_eq!(reading["wind"]["base"], 0);
        assert_eq!(reading["wind"]["width"], 1);
        assert_eq!(reading["wind"]["saved"]["base"], 4);
        assert_eq!(reading["wind"]["saved"]["width"], 10);
        assert_eq!(reading["actors"][0]["id"], 644);
        assert_eq!(reading["actors"][0]["floor_snap_hold"], true);
        assert_eq!(reading["actors"][0]["extra_a"], false);
        assert_eq!(reading["actors"][0]["words"]["0x120"], 0x20_0000);
        assert_eq!(reading["actors"][0]["words"]["0x12c"], 0x800);
    }
}
