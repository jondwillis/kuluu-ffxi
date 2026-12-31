//! The `event_state` read-only query: the scene wind and weather an event set and the per-actor event flag bits.
//!
//! `wind.base` and `wind.width` are the pair in force: the raw 0x97 work operands while an event
//! holds an override (`wind.active` true), else the rest pair. `wind.saved` is the pair the
//! override replaced, and null without one. `weather.active` is true while an event weather (0xAE
//! sub 0, 0x77) holds; `weather` and `fade_seconds` read null otherwise. `weather.server` and
//! `server_offset` are the last packet 0x057 number and offset field, null before one arrives.
//! `weather.tag`, `weight` and `objects` read the render sky blend, null without one. `objects`
//! lists each weather with a share of the sky, newest first, with its 0x057 number, fade length
//! and fade time left in ticks (1500 a real second) and its weight rounded to five decimals. A
//! tag names the weather directory in use, which can be the fallback of the server weather. In a
//! zone without a directory for the weather, `objects` is empty and `tag` and `weight` are null.
//! Each `actors` entry carries the server id, the 0x33/0x92/0x94 booleans, the 0x81 blink hold,
//! the talk state (0x1E/0x4A/0x79 start, 0x7B stop), the 0x95 event model variant (null outside
//! model mode) and the owned bits of each reference word. `rest_words` holds those words for an
//! actor no event touched, which the `actors` list omits. `model_words` holds +0x128 for every
//! scene entity. There and in `actors`, +0x128 also carries the render model-ready marks, bits
//! 29 and 31, and the entity's untargetable flag, bit 4. `sound.groups` holds the event gain
//! (0x69, 0x6A) of the `effects`, `system` and `zone` groups, 1 outside an event, each with the
//! running `ramp` (`from`, `to`, `remaining_seconds`) or null. `sound.ambient_bed` is null with no
//! bed, else its `se_id` and `volume`: the effects setting times the zone gain, without the bed's
//! own cross-fade. The reading reports state only.

use std::collections::{HashMap, HashSet};

use kuluu_render::audio::{AudioMuteState, EventSoundGains, SoundGroup, ZoneAmbientBed};
use kuluu_render::weather::ZoneWeather;
use kuluu_render::weather_transition::{WeatherObject, WeatherTransition};
use kuluu_snapshot::{EventActorFlags, EventWind, SceneSnapshot};

/// The bit of actor +0x128 that mirrors the entity update's untargetable flag, the reference
/// handler at `FFXiMain.dll` 30261102_0 VA 0x1009C0C7.
const UNTARGETABLE_128: u32 = 0x10;

/// Ticks in one real second, the unit of the reference weather object timers.
const TICKS_PER_REAL_SECOND: f32 = 1500.0;

/// The reply from the published scene and the render sky blend, when the app has one.
pub(super) fn reading(
    snapshot: Option<&SceneSnapshot>,
    controls: &super::HostControlRequests,
) -> serde_json::Value {
    let marks = snapshot
        .map(|snapshot| controls.model_ready.of(snapshot))
        .unwrap_or_default();
    let sky = controls
        .weather_transition
        .as_deref()
        .map(|sky| shown_objects(sky, controls.weather.as_deref()));
    let mut reply = response(snapshot, sky.as_deref(), &marks);
    if snapshot.is_some() {
        reply["sound"] = sound_json(
            controls.sound_gains.as_deref(),
            controls.audio_mute.as_deref(),
            controls.ambient_bed.as_deref(),
        );
    }
    reply
}

/// The event sound gains and the zone ambient bed they reach; null without the audio owner.
fn sound_json(
    gains: Option<&EventSoundGains>,
    mute: Option<&AudioMuteState>,
    bed: Option<&ZoneAmbientBed>,
) -> serde_json::Value {
    let Some(gains) = gains else {
        return serde_json::Value::Null;
    };
    let group = |group: SoundGroup| {
        serde_json::json!({
            "gain": gains.gain(group),
            "ramp": gains.ramp(group).map(|ramp| serde_json::json!({
                "from": ramp.from,
                "to": ramp.to,
                "remaining_seconds": ramp.remaining_secs,
            })),
        })
    };
    let ambient_bed = bed
        .and_then(|bed| bed.playing)
        .zip(mute)
        .map(|((_, se_id), mute)| {
            serde_json::json!({
                "se_id": se_id,
                "volume": mute.sfx_gain() * gains.amplitude_factor(SoundGroup::Zone),
            })
        });
    serde_json::json!({
        "groups": {
            "effects": group(SoundGroup::Effects),
            "system": group(SoundGroup::System),
            "zone": group(SoundGroup::Zone),
        },
        "ambient_bed": ambient_bed,
    })
}

fn tag_text(tag: [u8; 4]) -> String {
    String::from_utf8_lossy(&tag).into_owned()
}

/// The weathers of the blend under the directory the zone reads for each. A weather without a
/// directory has no object.
fn shown_objects(sky: &WeatherTransition, zone: Option<&ZoneWeather>) -> Vec<WeatherObject> {
    sky.objects()
        .filter_map(|object| {
            let weather = zone.map_or(Some(object.weather), |z| z.shipped_set(object.weather))?;
            Some(WeatherObject { weather, ..object })
        })
        .collect()
}

fn object_json(object: WeatherObject) -> serde_json::Value {
    serde_json::json!({
        "tag": tag_text(object.weather),
        "weather": ffxi_dat::weather::weather_number(object.weather),
        "remaining": (object.remaining_secs * TICKS_PER_REAL_SECOND).round() as u32,
        "duration": (object.duration_secs * TICKS_PER_REAL_SECOND).round() as u32,
        "weight": (f64::from(object.weight) * 1e5).round() / 1e5,
    })
}

pub(super) fn response(
    snapshot: Option<&SceneSnapshot>,
    sky: Option<&[WeatherObject]>,
    marks: &HashMap<u32, u32>,
) -> serde_json::Value {
    let Some(snapshot) = snapshot else {
        return serde_json::json!({"query": "event_state", "status": "scene_unavailable"});
    };
    let wind = snapshot.scene_wind();
    let active = snapshot.event_wind.is_some();
    let saved = active.then_some(EventWind::REST);
    let weather = snapshot.event_weather;
    let newest = sky.and_then(<[WeatherObject]>::first);
    let rest = EventActorFlags::default();
    let untargetable: HashSet<u32> = snapshot
        .entities
        .iter()
        .filter(|e| e.char_flags.untargetable)
        .map(|e| e.id)
        .collect();
    let word_128 = |flags: &EventActorFlags, id: u32| {
        let server = if untargetable.contains(&id) {
            UNTARGETABLE_128
        } else {
            0
        };
        flags.word_128() | marks.get(&id).copied().unwrap_or(0) | server
    };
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
            "tag": newest.map(|object| tag_text(object.weather)),
            "weight": newest.map(|object| (f64::from(object.weight) * 1e5).round() / 1e5),
            "objects": sky.map(|sky| sky.iter().copied().map(object_json).collect::<Vec<_>>()),
        },
        "rest_words": {
            "0x120": rest.word_120(),
            "0x128": rest.word_128(),
            "0x12c": rest.word_12c(),
            "0x148": rest.word_148(),
        },
        "model_words": snapshot.entities.iter().map(|e| serde_json::json!({
            "id": e.id,
            "0x128": word_128(&snapshot.event_actor_flags_of(e.id), e.id),
        })).collect::<Vec<_>>(),
        "actors": snapshot.event_actor_flags.iter().map(|f| serde_json::json!({
            "id": f.id,
            "floor_snap_hold": f.floor_snap_hold,
            "extra_a": f.extra_a,
            "extra_b": f.extra_b,
            "blink_held": f.blink_held,
            "talking": f.talking,
            "deferred_task": f.deferred_task,
            "turn_rate_percent": f.turn_rate_percent,
            "head_look_rate_percent": f.head_look_rate_percent,
            "looking_at_point": f.looking_at_point,
            "talk_word": f.talk_word,
            "model_variant": f.event_model_variant(),
            "words": {
                "0x120": f.word_120(),
                "0x128": word_128(f, f.id),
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
    fn reports_the_unity_gains_and_the_playing_bed() {
        let gains = EventSoundGains::default();
        let mute = AudioMuteState::default();
        let bed = ZoneAmbientBed {
            playing: Some((Some(1), 42)),
            entity: None,
        };
        let reading = sound_json(Some(&gains), Some(&mute), Some(&bed));
        assert_eq!(reading["groups"]["zone"]["gain"], 1.0);
        assert!(reading["groups"]["zone"]["ramp"].is_null());
        assert_eq!(reading["ambient_bed"]["se_id"], 42);
        assert_eq!(
            reading["ambient_bed"]["volume"],
            serde_json::json!(mute.sfx_gain())
        );
        assert!(sound_json(Some(&gains), Some(&mute), None)["ambient_bed"].is_null());
        assert!(sound_json(None, Some(&mute), Some(&bed)).is_null());
    }

    #[test]
    fn missing_scene_is_reported() {
        assert_eq!(
            response(None, None, &HashMap::new())["status"],
            "scene_unavailable"
        );
    }

    #[test]
    fn reports_the_override_and_the_flag_bits() {
        let mut snapshot = SceneSnapshot::default();
        let rest = response(Some(&snapshot), None, &HashMap::new());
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
        let reading = response(Some(&snapshot), None, &HashMap::new());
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
        let reading = response(Some(&snapshot), None, &HashMap::new());
        assert_eq!(reading["weather"]["active"], false);
        assert!(reading["weather"]["weather"].is_null());
        assert!(reading["weather"]["objects"].is_null());
        assert_eq!(reading["weather"]["server"], 12);
        assert_eq!(reading["weather"]["server_offset"], 5);
        snapshot.event_weather = Some(EventWeather {
            weather: 2,
            fade_seconds: 30,
        });
        let reading = response(Some(&snapshot), None, &HashMap::new());
        assert_eq!(reading["weather"]["active"], true);
        assert_eq!(reading["weather"]["weather"], 2);
        assert_eq!(reading["weather"]["fade_seconds"], 30);
    }

    /// A 90 Vana'diel second fade lasts 3.6 real seconds, 5400 ticks.
    #[test]
    fn reports_the_sky_blend_in_ticks_newest_first() {
        let snapshot = SceneSnapshot::default();
        let mut sky = WeatherTransition::default();
        sky.snap(*b"mist");
        sky.begin(*b"clod", 10.0, 3.6);
        sky.advance(10.9);
        let sky = shown_objects(&sky, None);
        let weather = &response(Some(&snapshot), Some(&sky), &HashMap::new())["weather"];
        assert_eq!(weather["tag"], "clod");
        assert_eq!(weather["weight"], 0.25);
        let objects = weather["objects"].as_array().unwrap();
        assert_eq!(objects.len(), 2);
        assert_eq!(objects[0]["tag"], "clod");
        assert_eq!(objects[0]["weather"], 2);
        assert_eq!(objects[0]["duration"], 5400);
        assert_eq!(objects[0]["remaining"], 4050);
        assert_eq!(objects[0]["weight"], 0.25);
        assert_eq!(objects[1]["tag"], "mist");
        assert_eq!(objects[1]["weather"], 3);
        assert_eq!(objects[1]["duration"], 0);
        assert_eq!(objects[1]["weight"], 0.75);
    }

    /// `rain` reads the fallback set where the zone ships only that, and no object where it
    /// ships neither.
    #[test]
    fn reports_the_directory_in_use_and_no_object_without_one() {
        let snapshot = SceneSnapshot::default();
        let mut sky = WeatherTransition::default();
        sky.snap(*b"rain");
        let reading = |shipped: [u8; 4]| {
            let mut zone = ZoneWeather::default();
            zone.sets.by_type.insert(shipped, Default::default());
            let sky = shown_objects(&sky, Some(&zone));
            response(Some(&snapshot), Some(&sky), &HashMap::new())["weather"].clone()
        };
        assert_eq!(reading(*b"suny")["tag"], "suny");
        assert_eq!(reading(*b"suny")["weight"], 1.0);
        let none = reading(*b"snow");
        assert!(none["tag"].is_null() && none["weight"].is_null());
        assert_eq!(none["objects"], serde_json::json!([]));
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
        let actor = &response(Some(&snapshot), None, &HashMap::new())["actors"][0];
        assert_eq!(actor["blink_held"], true);
        assert_eq!(actor["talking"], true);
        assert_eq!(actor["looking_at_point"], false);
        assert_eq!(actor["model_variant"], 0);
        assert_eq!(actor["words"]["0x12c"].as_u64().unwrap() & 0x300, 0x100);
        assert_eq!(actor["words"]["0x148"], 6);
    }

    #[test]
    fn ors_the_model_ready_marks_into_word_128() {
        let snapshot = SceneSnapshot {
            event_actor_flags: vec![EventActorFlags {
                id: 644,
                op_7c_cleared: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let marks = HashMap::from([(644, 0xA000_0000)]);
        let reading = response(Some(&snapshot), None, &marks);
        assert_eq!(reading["actors"][0]["words"]["0x128"], 0xA000_0001_u32);
        assert_eq!(reading["rest_words"]["0x128"], 0x2_0001);
    }

    #[test]
    fn an_untargetable_entity_reads_bit_4_of_word_128() {
        let snapshot = SceneSnapshot {
            entities: vec![kuluu_snapshot::Entity {
                id: 453,
                act_index: 453,
                kind: kuluu_snapshot::EntityKind::Npc,
                name: None,
                pos: kuluu_snapshot::Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
                heading: 0,
                hp_pct: None,
                bt_target_id: 0,
                face_target: 0,
                position_update: None,
                name_vis: None,
                claim_id: 0,
                speed: 0,
                speed_base: 0,
                look: None,
                animation: 0,
                animationsub: 0,
                mount: None,
                status: 0,
                char_flags: kuluu_snapshot::CharFlags {
                    untargetable: true,
                    ..Default::default()
                },
                monstrosity: false,
                costume: None,
                monster_name: None,
            }],
            event_actor_flags: vec![EventActorFlags {
                id: 453,
                ..Default::default()
            }],
            ..Default::default()
        };
        let reading = response(Some(&snapshot), None, &HashMap::new());
        assert_eq!(reading["actors"][0]["words"]["0x128"], 0x2_0011);
        assert_eq!(reading["model_words"][0]["0x128"], 0x2_0011);
    }
}
