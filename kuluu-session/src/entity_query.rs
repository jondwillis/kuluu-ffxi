//! The entity reading that the agent socket's `entities` command and the key-drive `entities` query
//! share.
//!
//! Each entry carries the entity id, name, kind, model, position, server animation byte, ridden
//! mount, HP percent and heading byte. `model` is the model id for a standard look and `{race, look}` for an equipped look,
//! where `look` lists head, body, hands, legs, feet, main, sub and ranged. A look with no model id
//! (door, transport) reads null. `server_anim` is `Entity.animation`. `status` is the wire status byte
//! (`Entity.status`): a dead dynamic mob reads DISAPPEAR (2) once the server ends it without a despawn.
//! Motion tags belong to the renderer, so only the key-drive query adds them.

use kuluu_snapshot::{Entity, EntityLook};

use crate::state::{EntityKind, SessionState};
use crate::wire_translate::entity_to_wire_in;

/// Which entities the `entities` command lists; an absent field keeps them all.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EntityFilter {
    pub id: Option<u32>,
    /// A part of the name, in any case.
    pub name: Option<String>,
    pub kind: Option<EntityKind>,
    /// Yalms from the own character on the ground plane.
    pub max_distance: Option<f32>,
}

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

pub fn entity_json(entity: &Entity) -> serde_json::Value {
    serde_json::json!({
        "id": entity.id,
        "name": entity.name,
        "kind": entity.kind,
        "model": model_json(entity.look.as_ref()),
        "costume": entity.costume,
        "pos": {"x": entity.pos.x, "y": entity.pos.y, "z": entity.pos.z},
        "server_anim": entity.animation,
        "mount": entity.mount,
        "hp_pct": entity.hp_pct,
        "heading": entity.heading,
        "act_index": entity.act_index,
        "claim_id": entity.claim_id,
        "anonymous": entity.char_flags.anonymous,
        "status": entity.status,
    })
}

/// The entities `filter` keeps, nearest to the own character first. Before the own character's
/// position is known the table order stays, and a `max_distance` keeps none.
pub fn entity_list(state: &SessionState, filter: &EntityFilter) -> Vec<serde_json::Value> {
    let own = state.self_position().map(|own| own.pos);
    let name = filter.name.as_deref().map(str::to_lowercase);
    let mut kept: Vec<_> = state
        .entities
        .iter()
        .filter(|e| filter.id.is_none_or(|id| e.id == id))
        .filter(|e| filter.kind.is_none_or(|kind| e.kind == kind))
        .filter(|e| {
            name.as_deref().is_none_or(|part| {
                e.name
                    .as_deref()
                    .is_some_and(|name| name.to_lowercase().contains(part))
            })
        })
        .map(|e| {
            let distance = own.map(|own| (e.pos.x - own.x).hypot(e.pos.y - own.y));
            (distance, e)
        })
        .filter(|(distance, _)| {
            filter
                .max_distance
                .is_none_or(|limit| distance.is_some_and(|d| d <= limit))
        })
        .collect();
    kept.sort_by(|a, b| a.0.unwrap_or(0.0).total_cmp(&b.0.unwrap_or(0.0)));
    kept.into_iter()
        .map(|(_, e)| entity_json(&entity_to_wire_in(state, e)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reading that tells a mount index the server sent from a model the client kept.
    #[test]
    fn a_ridden_mount_reports_the_index_it_was_sent_with() {
        let mut entity = Entity {
            id: 1,
            act_index: 1,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: ffxi_proto::decode::animation::MOUNT,
            animationsub: 0,
            mount: Some(kuluu_snapshot::Mount::Other { mount_id: 0 }),
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            name_vis: None,
            costume: None,
        };
        assert_eq!(entity_json(&entity)["mount"]["Other"]["mount_id"], 0);
        entity.mount = None;
        assert!(entity_json(&entity)["mount"].is_null());
    }
}
