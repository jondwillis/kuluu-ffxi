//! The `recasts` read-only query: spell and ability recast timers from the published scene snapshot.
//!
//! The session owner stamps both tables; this module only reports them. Spell entries are counters
//! sampled at publication, so they are not decremented here. Ability entries hold an absolute
//! expiry on the [`kuluu_snapshot::recast_now_unix`] clock, so the reading subtracts that clock.

use kuluu_snapshot::{SceneSnapshot, SpellRecastSource, SpellRecastState};

fn spells_json(snapshot: &SceneSnapshot) -> serde_json::Value {
    let Some(spells) = snapshot.spell_recasts.as_ref() else {
        return serde_json::json!({"status": "unavailable", "entries": []});
    };
    // A missing entry is a local reset zero, and Unavailable has no number, so only a running
    // counter is listed.
    let entries: Vec<_> = spells
        .entries
        .iter()
        .filter_map(|entry| match entry.state {
            SpellRecastState::Received { next_seconds, .. } if next_seconds > 0 => {
                Some(serde_json::json!({"id": entry.spell_id, "remaining_seconds": next_seconds}))
            }
            _ => None,
        })
        .collect();
    serde_json::json!({
        "status": if spells.source == SpellRecastSource::QualifiedOriginalCatalog {
            "ok"
        } else {
            "source_unqualified"
        },
        "revision": spells.revision,
        "entries": entries,
    })
}

fn abilities_json(snapshot: &SceneSnapshot, now: u32) -> serde_json::Value {
    let entries: Vec<_> = snapshot
        .ability_recasts
        .iter()
        .filter(|(_, expiry)| *expiry > now)
        .map(|(group, expiry)| serde_json::json!({"id": group, "remaining_seconds": expiry - now}))
        .collect();
    serde_json::json!({
        "status": if snapshot.ability_recasts_received { "ok" } else { "not_received" },
        "entries": entries,
    })
}

/// `spells` ids are spell ids; `abilities` ids are recast group ids. Timers at zero are omitted.
/// `now` is [`kuluu_snapshot::recast_now_unix`].
pub(super) fn response(snapshot: Option<&SceneSnapshot>, now: u32) -> serde_json::Value {
    let Some(snapshot) = snapshot else {
        return serde_json::json!({
            "query": "recasts", "status": "scene_unavailable", "source": null,
            "spells": {"status": "unavailable", "entries": []},
            "abilities": {"status": "unavailable", "entries": []},
        });
    };
    serde_json::json!({
        "query": "recasts",
        "status": "ok",
        "source": "published_scene_snapshot",
        "now_unix": now,
        "spells": spells_json(snapshot),
        "abilities": abilities_json(snapshot, now),
    })
}

/// The reading for the live scene resource, stamped with the shared recast clock.
pub(super) fn reading(scene: Option<&kuluu_render::SceneState>) -> serde_json::Value {
    response(
        scene.map(|scene| &scene.snapshot),
        kuluu_snapshot::recast_now_unix(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};
    use kuluu_snapshot::{SpellRecastBasis, SpellRecastEntry, SpellRecastSnapshot};

    fn spell(id: u16, state: SpellRecastState) -> SpellRecastEntry {
        SpellRecastEntry {
            spell_id: id,
            state,
        }
    }

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"recasts"}"#),
            Some(KeyMsg::Query(StateQuery::Recasts))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"recasts","id":"x"}"#).is_none());
    }

    #[test]
    fn missing_scene_is_reported() {
        let reading = response(None, 100);
        assert_eq!(reading["status"], "scene_unavailable");
        assert!(reading["spells"]["entries"].as_array().unwrap().is_empty());
    }

    #[test]
    fn ability_timers_count_down_from_expiry() {
        let mut snapshot = SceneSnapshot {
            ability_recasts: vec![(5, 130), (6, 100), (7, 90)],
            ability_recasts_received: true,
            ..SceneSnapshot::default()
        };
        let reading = response(Some(&snapshot), 100);
        assert_eq!(reading["abilities"]["status"], "ok");
        let entries = reading["abilities"]["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["id"], 5);
        assert_eq!(entries[0]["remaining_seconds"], 30);
        snapshot.ability_recasts_received = false;
        assert_eq!(
            response(Some(&snapshot), 100)["abilities"]["status"],
            "not_received"
        );
    }

    #[test]
    fn spell_counters_list_only_running_timers() {
        let mut snapshot = SceneSnapshot::default();
        assert_eq!(
            response(Some(&snapshot), 0)["spells"]["status"],
            "unavailable"
        );
        let received = |next_seconds| SpellRecastState::Received {
            next_seconds,
            basis: SpellRecastBasis::ReceivedDuration,
        };
        snapshot.spell_recasts = Some(SpellRecastSnapshot {
            actor_id: 1,
            zone_id: 230,
            epoch: 1,
            revision: 4,
            source: SpellRecastSource::QualifiedOriginalCatalog,
            entries: vec![
                spell(1, received(12)),
                spell(2, received(0)),
                spell(3, SpellRecastState::LocalResetZero),
                spell(
                    4,
                    SpellRecastState::Unavailable(
                        kuluu_snapshot::SpellRecastUnavailable::MissingDuration,
                    ),
                ),
            ],
        });
        let spells = &response(Some(&snapshot), 0)["spells"];
        assert_eq!(spells["status"], "ok");
        assert_eq!(spells["revision"], 4);
        let entries = spells["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["id"], 1);
        assert_eq!(entries[0]["remaining_seconds"], 12);
    }
}
