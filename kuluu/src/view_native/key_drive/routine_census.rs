//! The `routine_census` read-only query: the start and end times of routines on actors.
//!
//! Pairs with the reference routine listing (`scripts/reference_scheduler_names.py`). Times are
//! app-clock seconds; `now_secs` is the clock at the reply, so a driver can turn them into ages.

use kuluu_render::scheduler_runtime::{RoutineCensus, RoutineSpan};

use super::{KeyMsg, StateQuery};

/// Decode the optional four-character routine name filter.
pub(super) fn parse_query(id: Option<String>) -> Option<KeyMsg> {
    let filter = match id {
        None => None,
        Some(name) if name.len() == 4 => {
            let mut id = [0u8; 4];
            id.copy_from_slice(name.as_bytes());
            Some(id)
        }
        Some(_) => return None,
    };
    Some(KeyMsg::Query(StateQuery::RoutineCensus(filter)))
}

fn text(name: [u8; 4]) -> String {
    String::from_utf8_lossy(&name).into_owned()
}

fn row_json(span: &RoutineSpan) -> serde_json::Value {
    serde_json::json!({
        "name": text(span.name),
        "parent": span.parent.map(text),
        "instance": span.instance,
        "owner": span.owner.to_bits(),
        "owner_id": span.owner_id,
        "start_secs": span.started_secs,
        "end_secs": span.ended_secs,
        "live": span.ended_secs.is_none(),
    })
}

pub(super) fn reading(
    controls: &super::HostControlRequests,
    filter: Option<[u8; 4]>,
) -> serde_json::Value {
    response(
        controls.routine_census.as_deref(),
        controls.time.as_deref().map(|time| time.elapsed_secs_f64()),
        filter,
    )
}

/// Rows are ordered by start time. `id` keeps the routines of that name.
pub(super) fn response(
    census: Option<&RoutineCensus>,
    now_secs: Option<f64>,
    filter: Option<[u8; 4]>,
) -> serde_json::Value {
    let routines: Vec<_> = census
        .into_iter()
        .flat_map(RoutineCensus::spans)
        .filter(|span| filter.is_none_or(|name| span.name == name))
        .map(|span| row_json(&span))
        .collect();
    serde_json::json!({
        "query": "routine_census",
        "status": if census.is_some() { "ok" } else { "resources_unavailable" },
        "now_secs": now_secs,
        "routines": routines,
    })
}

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
