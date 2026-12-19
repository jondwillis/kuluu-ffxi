//! The `config` read-only query: the current value of every user-visible Config option.
//!
//! The reading is [`ConfigFieldValues`], the table the Config pages draw from, keyed by option
//! name. A key no owner has reported reads its initial value, as the page shows it.

use kuluu_render::hud::config_page::{ConfigFieldValues, ConfigKey};
use kuluu_render::hud::config_page::{ConfigFieldValuesExt, ConfigKeyExt};

pub(super) fn response(values: Option<&ConfigFieldValues>) -> serde_json::Value {
    let Some(values) = values else {
        return serde_json::json!({
            "query": "config", "status": "config_unavailable", "options": {},
        });
    };
    let options: serde_json::Map<String, serde_json::Value> = ConfigKey::all()
        .map(|key| (key.name().to_owned(), serde_json::json!(values.get(key))))
        .collect();
    serde_json::json!({"query": "config", "status": "ok", "options": options})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"config"}"#),
            Some(KeyMsg::Query(StateQuery::Config))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"config","limit":1}"#).is_none());
    }

    #[test]
    fn missing_values_are_reported() {
        let reading = response(None);
        assert_eq!(reading["status"], "config_unavailable");
        assert!(reading["options"].as_object().unwrap().is_empty());
    }

    #[test]
    fn options_hold_initial_and_set_values() {
        let mut values = ConfigFieldValues::default();
        let key = ConfigKey::from_name("damage_display").expect("damage_display key");
        values.set(key, 2);
        let reading = response(Some(&values));
        assert_eq!(reading["status"], "ok");
        let options = reading["options"].as_object().unwrap();
        assert_eq!(options["damage_display"], 2);
        assert_eq!(options["shadows"], 1, "an unset key reads its page default");
        assert_eq!(options.len(), ConfigKey::all().count());
    }
}
