//! The one-line answer to the `knobs` query that the TCP listener gives without the ECS queue.

use super::KNOB_QUERY;

pub(super) fn knob_query_reply(
    line: &str,
    knob_report: Option<&serde_json::Value>,
) -> Option<String> {
    let value = serde_json::from_str::<serde_json::Value>(line.trim()).ok()?;
    if value.get("resize").is_some() {
        return None;
    }
    if value.get("query")?.as_str()? != KNOB_QUERY {
        return None;
    }
    Some(
        knob_report
            .cloned()
            .unwrap_or_else(
                || serde_json::json!({ "surface": "animation_room", "compiled_in": false }),
            )
            .to_string(),
    )
}
