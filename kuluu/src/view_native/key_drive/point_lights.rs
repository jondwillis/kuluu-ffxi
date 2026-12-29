//! The `point_lights` read-only query: the zone point lights that the scene materials read.

use bevy::prelude::*;
use kuluu_render::zone_point_lights::{ActiveSceneLights, ZonePointLight};

/// The byte that a light colour of 1.0 stands for.
const COLOR_UNIT: f32 = 128.0;

fn chunk_text(id: [u8; 4]) -> String {
    String::from_utf8_lossy(&id)
        .trim_end_matches('\0')
        .to_owned()
}

fn row(light: &ZonePointLight) -> serde_json::Value {
    let lit = light.color != Vec3::ZERO;
    let Vec3 { x, y, z } = light.world_pos;
    serde_json::json!({
        "id": chunk_text(light.light_id.to_le_bytes()),
        "directory": chunk_text(light.element.directory),
        "color_rgb": (light.color * COLOR_UNIT).round().to_array(),
        "theta": if lit { light.attenuation.recip() } else { 0.0 },
        "range": light.range,
        "world": [x, -y, -z],
        "age_frames": light.element.age,
    })
}

pub(super) fn response(active: Option<&ActiveSceneLights>) -> serde_json::Value {
    let lights = active.map(|active| active.lights.iter().map(row).collect::<Vec<_>>());
    serde_json::json!({
        "query": "point_lights",
        "status": if lights.is_some() { "ok" } else { "unavailable" },
        "lights": lights.unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};
    use kuluu_render::zone_point_lights::LightElement;

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"point_lights"}"#),
            Some(KeyMsg::Query(StateQuery::PointLights))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"point_lights","id":"p_e4"}"#).is_none());
    }

    #[test]
    fn reports_a_lit_light_and_a_dark_one() {
        let lit = ZonePointLight {
            light_id: u32::from_le_bytes(*b"p_e4"),
            world_pos: Vec3::new(0.0, 7.5, -59.0),
            color: Vec3::new(170.0, 120.0, 50.0) / COLOR_UNIT,
            range: 30.0,
            attenuation: 1.0 / 64.0,
            theta_track: None,
            theta_multiplier: 1.0,
            color_tracks: Default::default(),
            fade: Default::default(),
            life: None,
            weather: None,
            element: LightElement {
                directory: *b"hukt",
                age: Some(178.0),
            },
        };
        let dark = ZonePointLight {
            color: Vec3::ZERO,
            attenuation: 1.0,
            element: LightElement::default(),
            ..lit.clone()
        };
        let out = response(Some(&ActiveSceneLights {
            lights: vec![lit, dark],
        }));
        assert_eq!(out["status"], "ok");
        let lit = &out["lights"][0];
        assert_eq!(
            (&lit["id"], &lit["directory"]),
            (&"p_e4".into(), &"hukt".into())
        );
        assert_eq!(lit["color_rgb"], serde_json::json!([170.0, 120.0, 50.0]));
        assert_eq!(lit["theta"], 64.0);
        assert_eq!(lit["world"], serde_json::json!([0.0, -7.5, 59.0]));
        assert_eq!(lit["age_frames"], 178.0);
        assert_eq!(out["lights"][1]["theta"], 0.0);
        assert!(out["lights"][1]["age_frames"].is_null());
    }

    #[test]
    fn a_missing_resource_reports_unavailable() {
        assert_eq!(response(None)["status"], "unavailable");
    }
}
