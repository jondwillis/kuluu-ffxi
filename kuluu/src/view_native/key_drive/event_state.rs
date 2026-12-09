//! The `event_state` read-only query: the scene wind and weather an event set and the per-actor event flag bits.
//!
//! `wind.base` and `wind.width` are the pair in force: the raw 0x97 work operands while an event
//! holds an override (`wind.active` true), else the rest pair. `wind.saved` is the pair the
//! override replaced, and null without one. `weather.active` is true while an event weather (0xAE
//! sub 0, 0x77) holds; `weather` and `fade_seconds` read null otherwise. `weather.server` and
//! `server_offset` are the last packet 0x057 number and offset field, null before one arrives.
//! Each `actors` entry carries the server id, the 0x33/0x92/0x94 booleans, the 0x81 blink hold,
//! the talk state (0x1E/0x4A/0x79 start, 0x7B stop), the 0x95 event model variant (null outside
//! model mode) and the owned bits of each reference word. `rest_words` holds those words for an
//! actor no event touched, which the `actors` list omits. The reading reports state only.

use kuluu_snapshot::{EventActorFlags, EventWind, SceneSnapshot};

pub(super) fn response(snapshot: Option<&SceneSnapshot>) -> serde_json::Value {
    let Some(snapshot) = snapshot else {
        return serde_json::json!({"query": "event_state", "status": "scene_unavailable"});
    };
    let wind = snapshot.scene_wind();
    let active = snapshot.event_wind.is_some();
    let saved = active.then_some(EventWind::REST);
    let weather = snapshot.event_weather;
    let rest = EventActorFlags::default();
    serde_json::json!({
        "query": "event_state",
        "status": "ok",
        "wind": {
            "active": active,
            "base": wind.base,
            "width": wind.width,
            "saved": saved.map(|w| serde_json::json!({"base": w.base, "width": w.width})),
        },
        "weather": {
            "active": weather.is_some(),
            "weather": weather.map(|w| w.weather),
            "fade_seconds": weather.map(|w| w.fade_seconds),
            "server": snapshot.weather.map(|w| w.to_lsb()),
            "server_offset": snapshot.weather.map(|_| snapshot.weather_transition_minutes),
        },
        "rest_words": {
            "0x120": rest.word_120(),
            "0x128": rest.word_128(),
            "0x12c": rest.word_12c(),
            "0x148": rest.word_148(),
        },
        "actors": snapshot.event_actor_flags.iter().map(|f| serde_json::json!({
            "id": f.id,
            "floor_snap_hold": f.floor_snap_hold,
            "extra_a": f.extra_a,
            "extra_b": f.extra_b,
            "blink_held": f.blink_held,
            "talking": f.talking,
            "looking_at_point": f.looking_at_point,
            "talk_word": f.talk_word,
            "model_variant": f.event_model_variant(),
            "words": {
                "0x120": f.word_120(),
                "0x128": f.word_128(),
                "0x12c": f.word_12c(),
                "0x148": f.word_148(),
            },
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};
    use kuluu_snapshot::{EventActorFlags, EventWeather, EventWind, Weather};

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
        assert_eq!(rest["rest_words"]["0x128"], 0x2_0001);
        assert_eq!(rest["rest_words"]["0x12c"], 0);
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
        assert_eq!(reading["actors"][0]["words"]["0x128"], 0x2_0001);
        assert_eq!(reading["actors"][0]["words"]["0x12c"], 0x800);
        assert_eq!(reading["actors"][0]["words"]["0x148"], 0);
        assert!(reading["actors"][0]["model_variant"].is_null());
    }

    #[test]
    fn reports_the_event_weather_over_the_server_weather() {
        let mut snapshot = SceneSnapshot {
            weather: Some(Weather::Snow),
            weather_transition_minutes: 5,
            ..Default::default()
        };
        let reading = response(Some(&snapshot));
        assert_eq!(reading["weather"]["active"], false);
        assert!(reading["weather"]["weather"].is_null());
        assert_eq!(reading["weather"]["server"], 12);
        assert_eq!(reading["weather"]["server_offset"], 5);
        snapshot.event_weather = Some(EventWeather {
            weather: 2,
            fade_seconds: 30,
        });
        let reading = response(Some(&snapshot));
        assert_eq!(reading["weather"]["active"], true);
        assert_eq!(reading["weather"]["weather"], 2);
        assert_eq!(reading["weather"]["fade_seconds"], 30);
    }

    #[test]
    fn reports_blink_talk_state_and_model_variant() {
        let snapshot = SceneSnapshot {
            event_actor_flags: vec![EventActorFlags {
                id: 0x0103_20EC,
                blink_held: true,
                talking: true,
                talk_word: 6,
                model_mode: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let actor = &response(Some(&snapshot))["actors"][0];
        assert_eq!(actor["blink_held"], true);
        assert_eq!(actor["talking"], true);
        assert_eq!(actor["looking_at_point"], false);
        assert_eq!(actor["model_variant"], 0);
        assert_eq!(actor["words"]["0x12c"].as_u64().unwrap() & 0x300, 0x100);
        assert_eq!(actor["words"]["0x148"], 6);
    }
}
