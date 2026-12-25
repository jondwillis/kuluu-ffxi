#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};
    use kuluu_render::scheduler_runtime::RoutineSpan;

    #[test]
    fn query_parses_an_optional_four_character_routine_name() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"routine_census"}"#),
            Some(KeyMsg::Query(StateQuery::RoutineCensus(None)))
        ));
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"routine_census","id":"d1s1"}"#),
            Some(KeyMsg::Query(StateQuery::RoutineCensus(Some(name)))) if &name == b"d1s1"
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"routine_census","id":"d1s"}"#).is_none());
    }

    #[test]
    fn missing_census_reports_unavailable() {
        let reply = response(None, None, None);
        assert_eq!(reply["status"], "resources_unavailable");
        assert!(reply["routines"].as_array().unwrap().is_empty());
    }

    #[test]
    fn a_row_carries_names_owner_times_and_the_live_flag() {
        let mut span = RoutineSpan {
            name: *b"d1kl",
            parent: Some(*b"d1s1"),
            instance: 9,
            owner: bevy::prelude::Entity::PLACEHOLDER,
            owner_id: Some(17),
            started_secs: 1.25,
            ended_secs: None,
        };
        let live = row_json(&span);
        assert_eq!(live["name"], "d1kl");
        assert_eq!(live["parent"], "d1s1");
        assert_eq!(live["owner_id"], 17);
        assert_eq!(live["start_secs"], 1.25);
        assert_eq!(live["end_secs"], serde_json::Value::Null);
        assert_eq!(live["live"], true);
        span.ended_secs = Some(1.5);
        let ended = row_json(&span);
        assert_eq!(ended["end_secs"], 1.5);
        assert_eq!(ended["live"], false);
    }
}
