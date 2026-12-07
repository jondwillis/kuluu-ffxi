//! Tests for the `knobs` query reply.

use super::*;

#[test]
fn only_a_knob_query_is_answered() {
    let report = serde_json::json!({ "surface": "animation_room", "cases": ["zone"] });
    assert_eq!(
        knob_query_reply(r#"{"query":"knobs"}"#, Some(&report)).as_deref(),
        Some(report.to_string().as_str())
    );
    // A room-less build says so rather than going quiet on the driver.
    let absent = knob_query_reply(r#"{"query":"knobs"}"#, None).expect("absent-room answer");
    let parsed: serde_json::Value = serde_json::from_str(&absent).expect("valid json");
    assert!(
        !parsed["compiled_in"].as_bool().unwrap(),
        "a room-less build must not claim otherwise"
    );
    for not_a_query in [r#"{"key":"Enter"}"#, r#"{"text":"//whereami"}"#, "not json"] {
        assert_eq!(knob_query_reply(not_a_query, Some(&report)), None);
    }
}
