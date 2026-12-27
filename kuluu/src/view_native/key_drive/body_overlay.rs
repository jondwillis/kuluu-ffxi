//! The `body_overlay` read-only query: the routine overlay colour and texture offset per actor.
//!
//! The reference holds the same values on each actor. `colour` is red, green, blue, and the
//! frames left are routine frames, 60 a second.

use bevy::prelude::Query;
use kuluu_render::components::WorldEntity;
use kuluu_render::routine_overlay::RoutineBodyOverlay;

/// The actors that have taken an overlay stage since they spawned.
pub(super) type Scene<'w, 's> = Query<'w, 's, (&'static WorldEntity, &'static RoutineBodyOverlay)>;

pub(super) fn reading(controls: &super::HostControlRequests) -> serde_json::Value {
    response(
        controls
            .overlays
            .iter()
            .map(|(actor, overlay)| (actor.id, overlay)),
        controls.time.as_deref().map(|time| time.elapsed_secs_f64()),
    )
}

fn row_json(owner_id: u32, overlay: &RoutineBodyOverlay) -> serde_json::Value {
    let [r, g, b, a] = overlay.colour();
    let [u, v] = overlay.offset();
    let left = overlay.frames_left();
    serde_json::json!({
        "owner_id": owner_id,
        "texture": overlay
            .attached()
            .map(|attached| String::from_utf8_lossy(&attached.name).into_owned()),
        "colour": [r, g, b],
        "alpha": a,
        "u": u,
        "v": v,
        "frames_left": left.texture,
        "colour_frames_left": left.colour,
        "u_frames_left": left.offset[0],
        "v_frames_left": left.offset[1],
    })
}

/// Rows are ordered by actor id.
pub(super) fn response<'a>(
    actors: impl Iterator<Item = (u32, &'a RoutineBodyOverlay)>,
    now_secs: Option<f64>,
) -> serde_json::Value {
    let mut actors: Vec<_> = actors.collect();
    actors.sort_by_key(|(id, _)| *id);
    let actors: Vec<_> = actors
        .into_iter()
        .map(|(id, overlay)| row_json(id, overlay))
        .collect();
    serde_json::json!({
        "query": "body_overlay",
        "status": "ok",
        "now_secs": now_secs,
        "actors": actors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};
    use ffxi_dat::scheduler::OverlayAxis;

    #[test]
    fn query_parses() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"body_overlay"}"#),
            Some(KeyMsg::Query(StateQuery::BodyOverlay))
        ));
    }

    #[test]
    fn a_row_carries_the_colour_offset_and_frames_left() {
        let mut overlay = RoutineBodyOverlay::default();
        overlay.start_colour([71, 99, 128, 128], 20);
        overlay.start_offset(OverlayAxis::V, 0.5, 90);
        overlay.advance(10.0);
        let reply = response([(17, &overlay)].into_iter(), Some(1.0));
        let row = &reply["actors"][0];
        assert_eq!(row["owner_id"], 17);
        assert_eq!(row["texture"], serde_json::Value::Null);
        assert_eq!(row["colour"], serde_json::json!([35, 49, 64]));
        assert_eq!(row["alpha"], 64);
        assert_eq!(row["colour_frames_left"], 10.0);
        assert_eq!(row["v_frames_left"], 80.0);
        assert_eq!(row["u_frames_left"], 0.0);
    }
}
