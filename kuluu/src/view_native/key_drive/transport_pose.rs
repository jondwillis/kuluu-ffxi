//! The `transport_pose` read-only query: the rendered pose of each transport entity (kind 0x3E).
//!
//! Each row is the pose `pose_transports` applied last frame: the authored path sample, or the
//! wire position when no path applies. It is not the server position. `pos` uses the wire frame
//! and `yaw` and `pitch` are the applied model turn in radians. `host_s` is the host monotonic clock that
//! `motion_trace` also uses, so a poller can align rows with its own samples.

use bevy::prelude::*;
use kuluu_render::transport::RenderedTransportPose;
use kuluu_render::WorldEntity;
use kuluu_session::motion_trace::host_seconds;

pub(super) fn reading(
    transports: &Query<(&WorldEntity, &RenderedTransportPose)>,
    frame: Option<u32>,
) -> serde_json::Value {
    let rows: Vec<_> = transports
        .iter()
        .map(|(world, pose)| (world.id, world.act_index, pose.clone()))
        .collect();
    response(&rows, host_seconds(), frame)
}

pub(super) fn response(
    rows: &[(u32, u16, RenderedTransportPose)],
    host_s: f64,
    frame: Option<u32>,
) -> serde_json::Value {
    let mut sorted: Vec<_> = rows.iter().collect();
    sorted.sort_by_key(|row| row.0);
    serde_json::json!({
        "query": "transport_pose",
        "status": "ok",
        "host_s": host_s,
        "frame": frame,
        "transports": sorted
            .into_iter()
            .map(|(id, index, pose)| serde_json::json!({
                "id": id,
                "act_index": index,
                "kind": 0x3E,
                "name": pose.name,
                "pos": {"x": pose.pos.x, "y": pose.pos.y, "z": pose.pos.z},
                "yaw": pose.yaw,
                "pitch": pose.pitch,
                "host_s": host_s,
            }))
            .collect::<Vec<_>>(),
    })
}

pub(super) fn unavailable() -> serde_json::Value {
    serde_json::json!({
        "query": "transport_pose",
        "status": "unavailable",
        "host_s": null,
        "frame": null,
        "transports": [],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};
    use kuluu_snapshot::Vec3;

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"transport_pose"}"#),
            Some(KeyMsg::Query(StateQuery::TransportPose))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"transport_pose","id":1}"#).is_none());
    }

    #[test]
    fn rows_are_sorted_and_carry_the_rendered_pose() {
        let pose = |x| RenderedTransportPose {
            name: Some("Ship".into()),
            pos: Vec3 { x, y: 2.0, z: 3.0 },
            yaw: 1.5,
            pitch: -0.25,
        };
        let reply = response(&[(9, 4, pose(5.0)), (3, 7, pose(6.0))], 12.5, Some(88));
        assert_eq!(reply["status"], "ok");
        assert_eq!(reply["host_s"], 12.5);
        assert_eq!(reply["frame"], 88);
        let rows = reply["transports"].as_array().unwrap();
        assert_eq!(rows[0]["id"], 3);
        assert_eq!(rows[0]["act_index"], 7);
        assert_eq!(rows[0]["kind"], 0x3E);
        assert_eq!(rows[0]["name"], "Ship");
        assert_eq!(rows[0]["pos"]["x"], 6.0);
        assert_eq!(rows[0]["yaw"], 1.5);
        assert_eq!(rows[0]["pitch"], -0.25);
        assert_eq!(rows[1]["id"], 9);
        assert_eq!(unavailable()["status"], "unavailable");
    }
}
