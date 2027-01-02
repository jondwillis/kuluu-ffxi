//! The `event_actors` read-only query: the per-actor fields event opcodes 0xAE subs 1 to 8 and
//! 0xD8 write.
//!
//! It is Kuluu's side of `reference_readback.py --event-ae`, with the same row shape. `rotation`
//! and `rotation_operand` are its side of `--event-d8`. `drawn` is
//! true when a mesh of the actor is visible before view culling and no arrival or departure fade
//! keeps it undrawn, which stands for the reference's "the slot has an actor object". An actor no
//! 0xAE sub wrote reads the defaults.

use std::collections::BTreeMap;

use kuluu_render::components::EventActorFields;

/// The bits of an NPC server id that are its zone slot index, for a leader that has no row.
const TARGET_INDEX_MASK: u32 = 0xFFF;

pub(super) fn reading(controls: &super::HostControlRequests) -> serde_json::Value {
    let draws = super::model_draws::reading(&controls.models);
    let drawn: std::collections::HashSet<u64> = draws["actors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|&actor| has_drawn_mesh(actor))
        .filter_map(|actor| actor["id"].as_u64())
        .collect();
    response(
        controls.event_fields.iter().map(|(entity, fields)| {
            (
                entity.id,
                entity.act_index,
                fields.copied().unwrap_or_default(),
            )
        }),
        |id| drawn.contains(&u64::from(id)),
    )
}

/// Whether a `model_draws` row has a drawn mesh. A withheld or departed actor keeps its meshes
/// visible at the smallest positive composite gain.
fn has_drawn_mesh(actor: &serde_json::Value) -> bool {
    let undrawn = actor["draw_alpha"]["composite_gain"][1]
        .as_f64()
        .is_some_and(|gain| gain > 0.0 && gain <= f64::from(f32::MIN_POSITIVE));
    actor["inherited_meshes"].as_u64() > Some(0) && !undrawn
}

fn response(
    actors: impl Iterator<Item = (u32, u16, EventActorFields)>,
    drawn: impl Fn(u32) -> bool,
) -> serde_json::Value {
    let actors: Vec<_> = actors.collect();
    let indexes: BTreeMap<u32, u32> = actors
        .iter()
        .map(|&(id, act_index, _)| (id, u32::from(act_index)))
        .collect();
    let rows: BTreeMap<u32, serde_json::Value> = actors
        .into_iter()
        .map(|(id, act_index, fields)| {
            let tag = fields
                .motion_tag
                .map(|tag| String::from_utf8_lossy(&tag).into_owned());
            let row = serde_json::json!({
                "id": id,
                "index": act_index,
                "name_colour": fields.name_colour,
                "name_colour_default": fields.name_colour == EventActorFields::default().name_colour,
                "motion_tag": tag,
                "field_20c": fields.word_20c,
                "light_area_held": fields.light_area_held,
                "drawn": drawn(id),
                "link_index": fields.leader.map(|leader| {
                    indexes
                        .get(&leader)
                        .copied()
                        .unwrap_or(leader & TARGET_INDEX_MASK)
                }),
                "rotation": rotation_words(fields.rotation),
                "rotation_operand": fields.rotation,
            });
            (id, row)
        })
        .collect();
    serde_json::json!({
        "query": "event_actors",
        "status": "ok",
        "actors": rows.into_values().collect::<Vec<_>>(),
    })
}

/// The four words of the reference's rotation: radians per axis, then 1.0.
fn rotation_words(operands: [i32; 3]) -> [f32; 4] {
    let [x, y, z] = operands
        .map(|n| n as f32 * kuluu_render::scheduler_runtime::EVENT_ROTATION_TURN_RADIANS / 4096.0);
    [x, y, z, 1.0]
}

/// The reply when the world could not be read.
pub(super) fn unavailable() -> serde_json::Value {
    serde_json::json!({"query": "event_actors", "status": "resources_unavailable"})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"event_actors"}"#),
            Some(KeyMsg::Query(StateQuery::EventActors))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"event_actors","id":"x"}"#).is_none());
    }

    #[test]
    fn a_withheld_actor_is_not_drawn() {
        let row = |meshes: u32, gain: f32| {
            serde_json::json!({
                "inherited_meshes": meshes,
                "draw_alpha": {"composite_gain": [gain, gain]},
            })
        };
        assert!(has_drawn_mesh(&row(3, 0.0)), "no fade runs");
        assert!(has_drawn_mesh(&row(3, 0.5)), "fading in");
        assert!(!has_drawn_mesh(&row(3, f32::MIN_POSITIVE)), "withheld");
        assert!(!has_drawn_mesh(&row(0, 0.0)));
        assert!(has_drawn_mesh(
            &serde_json::json!({"inherited_meshes": 1, "draw_alpha": null})
        ));
    }

    #[test]
    fn rows_read_defaults_until_written_and_report_the_leader_index() {
        // A PC id is its character id, so its low bits are not its slot index.
        let written = EventActorFields {
            name_colour: 0,
            motion_tag: Some(*b"kut4"),
            word_20c: 7,
            light_area_held: true,
            leader: Some(0x0000_0141),
            rotation: [0, 1024, 0],
        };
        let reply = response(
            [
                (0x0000_0141, 0x400, EventActorFields::default()),
                (0x0100_0141, 0x141, written),
            ]
            .into_iter(),
            |id| id == 0x0100_0141,
        );
        assert_eq!(
            reply["actors"],
            serde_json::json!([
                {"id": 0x0000_0141, "index": 0x400, "name_colour": 23, "name_colour_default": true,
                 "motion_tag": null, "field_20c": 0, "light_area_held": false, "drawn": false, "link_index": null,
                 "rotation": [0.0, 0.0, 0.0, 1.0], "rotation_operand": [0, 0, 0]},
                {"id": 0x0100_0141, "index": 0x141, "name_colour": 0, "name_colour_default": false,
                 "motion_tag": "kut4", "field_20c": 7, "light_area_held": true, "drawn": true, "link_index": 0x400,
                 "rotation": [0.0, kuluu_render::scheduler_runtime::EVENT_ROTATION_TURN_RADIANS / 4.0, 0.0, 1.0],
                 "rotation_operand": [0, 1024, 0]},
            ])
        );
    }
}
