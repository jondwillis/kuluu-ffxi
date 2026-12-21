//! The `fog_range` read-only query: the linear fog start and end Kuluu applies per draw class.
//!
//! Kuluu distinguishes two classes, as the weather record carries one range for each.
//! `landscape` is the range the zone material uniform holds: terrain blocks and elements. It
//! is read from the applied uniform, once for the zone and once per area. `entity` is the range
//! actors fog through. Each actor uniform is set per actor, so the reading recomputes the
//! zone-level entity range with the same rule and inputs; it is derived, not read back.
//! Values are world units after the draw-distance and Clipping Plane scale. The camera's own
//! `DistanceFog` (the Bevy path) is not part of this reading.
//!
//! Each landscape row also carries the terrain lights from the same uniform: the ambient and
//! both directional lights. A direction points the way the light travels, in Bevy axes. A
//! colour's `w` is the gain the shader multiplies into it.

use bevy::prelude::*;
use kuluu_render::dat_mzb::ClippingPlane;
use kuluu_render::ffxi_zone_material::ZoneGlobalLighting;
use kuluu_render::skinned_ffxi_material::FfxiLightingUniform;
use kuluu_render::weather::{fog_range, FogClass};

pub(super) fn reading(controls: &super::HostControlRequests) -> serde_json::Value {
    let draw_scale = controls
        .graphics
        .as_deref()
        .map_or(1.0, |g| g.draw_distance_scale);
    let clipping = controls.clipping.as_deref().copied();
    let entity = controls.weather.as_deref().and_then(|weather| {
        let record = weather.area_current.or(weather.current)?;
        let scale = draw_scale * clipping.map_or(1.0, |c| c.actors);
        Some(fog_range(&record, FogClass::Entity, scale).uniform())
    });
    response(
        controls.zone_lighting.as_deref(),
        entity,
        draw_scale,
        clipping,
    )
}

fn range(lane: Vec4) -> serde_json::Value {
    serde_json::json!({"start": lane.x, "end": lane.y})
}

fn landscape_row(uniform: &FfxiLightingUniform) -> serde_json::Value {
    let mut row = range(uniform.fog_range);
    row["ambient"] = serde_json::json!(uniform.ambient.truncate().to_array());
    row["dir0_dir"] = serde_json::json!(uniform.dir0_dir.truncate().to_array());
    row["dir0_color"] = serde_json::json!(uniform.dir0_color.to_array());
    row["dir1_dir"] = serde_json::json!(uniform.dir1_dir.truncate().to_array());
    row["dir1_color"] = serde_json::json!(uniform.dir1_color.to_array());
    row
}

pub(super) fn response(
    lighting: Option<&ZoneGlobalLighting>,
    entity: Option<Vec4>,
    draw_distance_scale: f32,
    clipping: Option<ClippingPlane>,
) -> serde_json::Value {
    let Some(lighting) = lighting else {
        return unavailable();
    };
    let mut areas: Vec<_> = lighting.1.iter().collect();
    areas.sort_by_key(|(area, _)| **area);
    serde_json::json!({
        "query": "fog_range",
        "status": "ok",
        "classes": ["landscape", "entity"],
        "landscape": landscape_row(&lighting.0),
        "landscape_by_area": areas
            .into_iter()
            .map(|(area, uniform)| {
                let mut row = landscape_row(uniform);
                row["area"] = (*area).into();
                row
            })
            .collect::<Vec<_>>(),
        "entity": entity.map(range),
        "entity_source": "recomputed",
        "draw_distance_scale": draw_distance_scale,
        "clipping_world": clipping.map(|c| c.world),
        "clipping_actors": clipping.map(|c| c.actors),
    })
}

pub(super) fn unavailable() -> serde_json::Value {
    serde_json::json!({
        "query": "fog_range",
        "status": "unavailable",
        "classes": ["landscape", "entity"],
        "landscape": null,
        "landscape_by_area": [],
        "entity": null,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"fog_range"}"#),
            Some(KeyMsg::Query(StateQuery::FogRange))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"fog_range","id":1}"#).is_none());
    }

    #[test]
    fn reports_zone_area_and_entity_ranges() {
        let mut lighting = ZoneGlobalLighting::default();
        lighting.0.fog_range = Vec4::new(10.0, 300.5, 0.0, 0.0);
        let mut area = lighting.0.clone();
        area.fog_range = Vec4::new(8.0, 172.5, 0.0, 0.0);
        lighting.1.insert(7, area);
        let clipping = ClippingPlane {
            world: 0.5,
            actors: 0.75,
        };
        let out = response(
            Some(&lighting),
            Some(Vec4::new(1.0, 90.0, 0.0, 0.0)),
            0.5,
            Some(clipping),
        );
        assert_eq!(out["status"], "ok");
        assert_eq!(out["landscape"]["end"], 300.5);
        assert_eq!(out["landscape_by_area"][0]["area"], 7);
        assert_eq!(out["landscape_by_area"][0]["end"], 172.5);
        assert_eq!(out["entity"]["end"], 90.0);
        assert_eq!(out["clipping_actors"], 0.75);
        assert_eq!(
            out["landscape"]["ambient"].as_array().map(Vec::len),
            Some(3)
        );
        assert!(out["landscape_by_area"][0]["dir0_color"].is_array());
    }

    #[test]
    fn missing_resources_report_unavailable() {
        assert_eq!(response(None, None, 1.0, None)["status"], "unavailable");
        let lighting = ZoneGlobalLighting::default();
        assert!(response(Some(&lighting), None, 1.0, None)["entity"].is_null());
    }
}
