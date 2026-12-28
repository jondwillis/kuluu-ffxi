//! The `entities` read-only query: every entity in the published scene snapshot, each as
//! [`kuluu_session::entity_query::entity_json`] writes it, plus the motion tags of its render actor.
//!
//! `anim` and `anim_set` have the meaning `scripts/pair_state.py` reads from the reference: the
//! ten names of [`FfxiRenderActor::motion_name_tags`], and `anim` is the first. `drawn_motion` is
//! [`FfxiRenderActor::drawn_motion_tag`]. All three are null for an entity with no render actor.

use kuluu_render::ffxi_actor_render::FfxiRenderActor;
use kuluu_session::entity_query::entity_json;
use kuluu_snapshot::{Entity, SceneSnapshot};

fn row(entity: &Entity, actor: Option<&FfxiRenderActor>) -> serde_json::Value {
    let mut row = entity_json(entity);
    let names = actor.map(FfxiRenderActor::motion_name_tags);
    row["anim"] = serde_json::json!(names.as_ref().map(|names| &names[0]));
    row["anim_set"] = serde_json::json!(names);
    row["drawn_motion"] = serde_json::json!(actor.and_then(FfxiRenderActor::drawn_motion_tag));
    row
}

pub(super) fn response<'a>(
    snapshot: Option<&SceneSnapshot>,
    actor_of: impl Fn(u32) -> Option<&'a FfxiRenderActor>,
) -> serde_json::Value {
    let Some(snapshot) = snapshot else {
        return serde_json::json!({"query": "entities", "status": "scene_unavailable", "entities": []});
    };
    serde_json::json!({
        "query": "entities",
        "status": "ok",
        "entities": snapshot
            .entities
            .iter()
            .map(|entity| row(entity, actor_of(entity.id)))
            .collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};
    use kuluu_snapshot::{Entity, EntityLook, Vec3};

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
        let reading = response(None, |_| None);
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
        let actor = kuluu_render::ffxi_actor_render::render_actor_stub(7);
        let reading = response(Some(&snapshot), |id| (id == 7).then_some(&actor));
        assert_eq!(reading["status"], "ok");
        let list = reading["entities"].as_array().unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0]["id"], 7);
        assert_eq!(list[0]["name"], "Funguar");
        assert_eq!(list[0]["kind"], "pc");
        assert_eq!(list[0]["model"], 321);
        assert_eq!(
            list[0]["pos"],
            serde_json::json!({"x": 1.0, "y": -2.0, "z": 3.5})
        );
        assert_eq!(list[0]["server_anim"], 33);
        assert_eq!(list[0]["anim"], "idl");
        assert_eq!(
            list[0]["anim_set"],
            serde_json::json!([
                "idl", "si1", "wlk", "run", "ci1", "idl", "idl", "idl", "wlk", "run"
            ])
        );
        assert!(list[0]["drawn_motion"].is_null());
        assert!(list[1]["anim"].is_null());
        assert!(list[1]["anim_set"].is_null());
        assert!(list[0]["hp_pct"].is_null());
        assert_eq!(list[0]["heading"], 0);
        assert_eq!(list[0]["status"], 0);
        assert_eq!(list[0]["anonymous"], false);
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
