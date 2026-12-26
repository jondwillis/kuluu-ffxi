//! The `entities` read-only query: every entity in the published scene snapshot.
//!
//! Each entry carries the entity id, name, model, position, base animation byte, HP percent and heading byte.
//! `model` is the model id for a standard look and `{race, look}` for an equipped look, where `look` lists head,
//! body, hands, legs, feet, main, sub and ranged. A look with no model id (door, transport) reads
//! null. `anim` is `Entity.animation`. `status` is the wire status byte (`Entity.status`): a dead dynamic
//! mob reads DISAPPEAR (2) once the server ends it without a despawn.

use kuluu_snapshot::{Entity, EntityLook, SceneSnapshot};

fn model_json(look: Option<&EntityLook>) -> serde_json::Value {
    match look {
        Some(
            EntityLook::Standard { modelid }
            | EntityLook::Appearance { modelid }
            | EntityLook::InitializedAppearance { modelid },
        ) => serde_json::json!(modelid),
        Some(EntityLook::Equipped {
            race,
            head,
            body,
            hands,
            legs,
            feet,
            main,
            sub,
            ranged,
            ..
        }) => serde_json::json!({
            "race": race,
            "look": [head, body, hands, legs, feet, main, sub, ranged],
        }),
        _ => serde_json::Value::Null,
    }
}

fn entity_json(entity: &Entity) -> serde_json::Value {
    serde_json::json!({
        "id": entity.id,
        "name": entity.name,
        "model": model_json(entity.look.as_ref()),
        "costume": entity.costume,
        "pos": {"x": entity.pos.x, "y": entity.pos.y, "z": entity.pos.z},
        "anim": entity.animation,
        "hp_pct": entity.hp_pct,
        "heading": entity.heading,
        "act_index": entity.act_index,
        "claim_id": entity.claim_id,
        "status": entity.status,
    })
}

pub(super) fn response(snapshot: Option<&SceneSnapshot>) -> serde_json::Value {
    let Some(snapshot) = snapshot else {
        return serde_json::json!({"query": "entities", "status": "scene_unavailable", "entities": []});
    };
    serde_json::json!({
        "query": "entities",
        "status": "ok",
        "entities": snapshot.entities.iter().map(entity_json).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};
    use kuluu_snapshot::Vec3;

    fn entity(id: u32, name: &str, look: Option<EntityLook>) -> Entity {
        Entity {
            id,
            name: Some(name.into()),
            pos: Vec3 {
                x: 1.0,
                y: -2.0,
                z: 3.5,
            },
            animation: 33,
            look,
            act_index: 1,
            kind: kuluu_snapshot::EntityKind::Pc,
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"entities"}"#),
            Some(KeyMsg::Query(StateQuery::Entities))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"entities","since":1}"#).is_none());
    }

    #[test]
    fn missing_scene_is_reported() {
        let reading = response(None);
        assert_eq!(reading["status"], "scene_unavailable");
        assert!(reading["entities"].as_array().unwrap().is_empty());
    }

    #[test]
    fn standard_and_equipped_looks_have_their_model_shapes() {
        let snapshot = SceneSnapshot {
            entities: vec![
                entity(7, "Funguar", Some(EntityLook::Standard { modelid: 321 })),
                entity(
                    9,
                    "Pc",
                    Some(EntityLook::Equipped {
                        face: 1,
                        race: 3,
                        head: 10,
                        body: 11,
                        hands: 12,
                        legs: 13,
                        feet: 14,
                        main: 15,
                        sub: 16,
                        ranged: 17,
                    }),
                ),
                entity(11, "Door", None),
            ],
            ..SceneSnapshot::default()
        };
        let reading = response(Some(&snapshot));
        assert_eq!(reading["status"], "ok");
        let list = reading["entities"].as_array().unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0]["id"], 7);
        assert_eq!(list[0]["name"], "Funguar");
        assert_eq!(list[0]["model"], 321);
        assert_eq!(
            list[0]["pos"],
            serde_json::json!({"x": 1.0, "y": -2.0, "z": 3.5})
        );
        assert_eq!(list[0]["anim"], 33);
        assert!(list[0]["hp_pct"].is_null());
        assert_eq!(list[0]["heading"], 0);
        assert_eq!(list[0]["status"], 0);
        assert_eq!(
            list[1]["model"],
            serde_json::json!({"race": 3, "look": [10, 11, 12, 13, 14, 15, 16, 17]})
        );
        assert!(list[2]["model"].is_null());
    }

    #[test]
    fn a_known_hp_percent_is_reported() {
        let mut hurt = entity(7, "Pc", None);
        hurt.hp_pct = Some(9);
        assert_eq!(entity_json(&hurt)["hp_pct"], 9);
    }
}
