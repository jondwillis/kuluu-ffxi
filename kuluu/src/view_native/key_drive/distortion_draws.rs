//! The `distortion_draws` read-only query: what the screen-space haze pass drew in its last frame.

use kuluu_render::distortion_pass::DistortionDrawLog;

/// One entry per live field, in draw order. `displacement_px` is the drawn-minus-sampled gap of the
/// field's center vertex in viewport pixels, positive x right and positive y up (NDC orientation).
pub(super) fn response(log: Option<&DistortionDrawLog>) -> serde_json::Value {
    let record = log.and_then(DistortionDrawLog::snapshot);
    let status = match &record {
        None => "resources_unavailable",
        Some(record) if record.draw_seq == 0 => "no_draw_yet",
        Some(_) => "ok",
    };
    let fields: Vec<_> = record
        .iter()
        .flat_map(|record| record.fields.iter())
        .map(|field| {
            serde_json::json!({
                "generator": field.generator.map(|id| String::from_utf8_lossy(&id).into_owned()),
                "center": field.center.to_array(),
                "half_extent": field.half_extent.to_array(),
                "haze_offset": field.haze_offset,
                "alpha_byte": field.alpha_byte,
                "drawn": field.drawn,
                "displacement_ndc": field.displacement_ndc.to_array(),
                "displacement_px": field.displacement_px.to_array(),
                "footprint_px": field.footprint_px.to_array(),
                "capture_texels": field.capture_texels.to_array(),
            })
        })
        .collect();
    serde_json::json!({
        "query": "distortion_draws",
        "status": status,
        "source": record.as_ref().map(|_| "render_world_draw_log"),
        "draw_seq": record.as_ref().map(|record| record.draw_seq),
        "viewport_px": record.as_ref().map(|record| record.viewport_px.to_array()),
        "fields": fields,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"distortion_draws"}"#),
            Some(KeyMsg::Query(StateQuery::DistortionDraws))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"distortion_draws","id":"wata"}"#).is_none());
    }

    #[test]
    fn response_reports_unavailable_and_idle_states() {
        assert_eq!(response(None)["status"], "resources_unavailable");
        let log = DistortionDrawLog::default();
        let idle = response(Some(&log));
        assert_eq!(idle["status"], "no_draw_yet");
        assert!(idle["fields"].as_array().unwrap().is_empty());
    }
}
