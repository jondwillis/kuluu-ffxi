//! The `zone_lod` read-only query: which mesh variant each multi-variant zone placement draws.

use super::{KeyMsg, StateQuery};

/// Decode the optional exact `placement` name into the 16-byte placement id.
pub(super) fn parse_query(placement: Option<String>) -> Option<KeyMsg> {
    let placement = match placement {
        None => None,
        Some(name) if !name.is_empty() && name.len() <= 16 => {
            let mut id = [0u8; 16];
            id[..name.len()].copy_from_slice(name.as_bytes());
            Some(id)
        }
        Some(_) => return None,
    };
    Some(KeyMsg::Query(StateQuery::ZoneLod(placement)))
}

fn lod_level_name(level: ffxi_dat::mzb::MmbLodLevel) -> &'static str {
    use ffxi_dat::mzb::MmbLodLevel;
    match level {
        MmbLodLevel::High => "high",
        MmbLodLevel::Medium => "medium",
        MmbLodLevel::Low => "low",
    }
}

/// Read-only view of [`kuluu_render::zone_lod_readout::ZoneLodReadout`]. One entry per mesh
/// variant entity; `drawn` marks the variant on screen, `level` is the band the eye distance falls in.
pub(super) fn response(
    readout: Option<&kuluu_render::zone_lod_readout::ZoneLodReadout>,
    placement: Option<[u8; 16]>,
) -> serde_json::Value {
    let wanted = placement.map(|id| {
        let end = id.iter().position(|&b| b == 0).unwrap_or(id.len());
        String::from_utf8_lossy(&id[..end]).into_owned()
    });
    let status = match readout {
        None => "resources_unavailable",
        Some(readout) if readout.eye.is_none() => "no_zone_camera",
        Some(_) => "ok",
    };
    let placements: Vec<_> = readout
        .into_iter()
        .flat_map(|readout| readout.entries.iter())
        .filter(|entry| wanted.as_ref().is_none_or(|name| *name == entry.placement))
        .map(|entry| {
            serde_json::json!({
                "placement": entry.placement,
                "translation": entry.translation.to_array(),
                "eye_distance": entry.eye_distance,
                "level": lod_level_name(entry.level),
                "drawn": entry.drawn,
                "level_mask": entry.level_mask,
                "thresholds": {"near": entry.near, "mid": entry.mid, "far": entry.far},
            })
        })
        .collect();
    serde_json::json!({
        "query": "zone_lod",
        "status": status,
        "source": readout.map(|_| "ecs_zone_lod_readout"),
        "eye": readout.and_then(|readout| readout.eye).map(|eye| eye.to_array()),
        "placements": placements,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_lod_query_parses_an_optional_exact_placement() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"zone_lod"}"#),
            Some(KeyMsg::Query(StateQuery::ZoneLod(None)))
        ));
        let Some(KeyMsg::Query(StateQuery::ZoneLod(Some(id)))) =
            KeyMsg::from_json_line(r#"{"query":"zone_lod","placement":"_ron_w10_m"}"#)
        else {
            panic!("placement query must parse");
        };
        assert_eq!(&id[..10], b"_ron_w10_m");
        assert_eq!(&id[10..], &[0u8; 6]);
        for line in [
            r#"{"query":"zone_lod","placement":""}"#,
            r#"{"query":"zone_lod","placement":"12345678901234567"}"#,
            r#"{"query":"world_input","placement":"x"}"#,
            r#"{"query":"zone_lod","key":"Enter"}"#,
        ] {
            assert!(KeyMsg::from_json_line(line).is_none(), "{line}");
        }
    }

    #[test]
    fn zone_lod_response_filters_by_placement_and_reports_unavailable() {
        use kuluu_render::zone_lod_readout::{ZoneLodEntry, ZoneLodReadout};
        let entry = |name: &str, level| ZoneLodEntry {
            placement: name.into(),
            translation: bevy::math::Vec3::new(1.0, 2.0, 3.0),
            eye_distance: 40.0,
            level,
            drawn: true,
            level_mask: 0b10,
            near: 30.0,
            mid: 50.0,
            far: 160.0,
        };
        let readout = ZoneLodReadout {
            eye: Some(bevy::math::Vec3::ZERO),
            entries: vec![
                entry("_ron_w10_m", ffxi_dat::mzb::MmbLodLevel::Medium),
                entry("other", ffxi_dat::mzb::MmbLodLevel::Low),
            ],
        };
        let mut id = [0u8; 16];
        id[..10].copy_from_slice(b"_ron_w10_m");
        let one = zone_lod_response(Some(&readout), Some(id));
        assert_eq!(one["status"], "ok");
        assert_eq!(one["placements"].as_array().unwrap().len(), 1);
        assert_eq!(one["placements"][0]["level"], "medium");
        assert_eq!(one["placements"][0]["thresholds"]["near"], 30.0);
        assert_eq!(
            zone_lod_response(Some(&readout), None)["placements"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            zone_lod_response(None, None)["status"],
            "resources_unavailable"
        );
    }
}
