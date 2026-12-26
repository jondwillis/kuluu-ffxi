//! The `actor_joints` read-only query: one actor's posed joint matrices as published to the skin.
//!
//! `{"query":"actor_joints","id":"<entity id>"}`. The reply is in the reference's guest
//! coordinates (x, height with down positive, north), so it reads beside a reference joint dump:
//! `root` is the actor root, and each joint lists the images of its local X, Y and Z axes in
//! `rows`, its position in `pos`, and `pos - root` in `rel`.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render::ffxi_actor_render::{ffxi_to_bevy_basis, FfxiRenderActor};

use super::{KeyMsg, StateQuery};

/// The world state one reading needs.
#[derive(SystemParam)]
pub struct Scene<'w, 's> {
    actors: Query<'w, 's, (&'static FfxiRenderActor, &'static GlobalTransform)>,
}

impl Scene<'_, '_> {
    /// The render actor of the entity `id`.
    pub(super) fn actor(&self, id: u32) -> Option<&FfxiRenderActor> {
        self.actors
            .iter()
            .map(|(actor, _)| actor)
            .find(|actor| actor.world_id == id)
    }
}

pub(super) fn parse_query(id: Option<String>) -> Option<KeyMsg> {
    let id = id?.parse().ok()?;
    Some(KeyMsg::Query(StateQuery::ActorJoints(id)))
}

pub(super) fn reading(scene: &Scene, id: u32) -> serde_json::Value {
    let Some((actor, global)) = scene.actors.iter().find(|(actor, _)| actor.world_id == id) else {
        return status(id, "no_actor");
    };
    response(id, Mat4::from(global.affine()), actor.world_pose())
}

/// The reply when the actor or its pose could not be read.
pub(super) fn status(id: u32, status: &str) -> serde_json::Value {
    serde_json::json!({"query": "actor_joints", "status": status, "id": id})
}

fn response(id: u32, actor_world: Mat4, pose: &[Mat4]) -> serde_json::Value {
    // The guest axes are the reference's y-down frame: the same half turn about X as the basis.
    let guest = Mat4::from_quat(ffxi_to_bevy_basis().inverse()) * actor_world;
    let root = guest.w_axis.truncate();
    let joints: Vec<_> = pose
        .iter()
        .enumerate()
        .map(|(joint, local)| {
            let world = guest * *local;
            let pos = world.w_axis.truncate();
            serde_json::json!({
                "joint": joint,
                "rows": [
                    world.x_axis.truncate().to_array(),
                    world.y_axis.truncate().to_array(),
                    world.z_axis.truncate().to_array(),
                ],
                "pos": pos.to_array(),
                "rel": (pos - root).to_array(),
            })
        })
        .collect();
    let mut reply = status(id, "ok");
    reply["root"] = serde_json::json!(root.to_array());
    reply["joints"] = joints.into();
    reply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_needs_a_numeric_entity_id() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"actor_joints","id":"17884152"}"#),
            Some(KeyMsg::Query(StateQuery::ActorJoints(17884152)))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"actor_joints"}"#).is_none());
        assert!(KeyMsg::from_json_line(r#"{"query":"actor_joints","id":"x"}"#).is_none());
    }

    #[test]
    fn a_joint_reads_in_guest_coordinates_below_the_root() {
        let basis = Mat4::from_quat(ffxi_to_bevy_basis());
        let actor_world = Mat4::from_translation(Vec3::new(1.0, 2.0, 3.0)) * basis;
        let joint = Mat4::from_translation(Vec3::new(0.5, 0.25, -0.5));
        let reply = response(7, actor_world, &[joint]);
        let number = |value: &serde_json::Value| value.as_f64().unwrap() as f32;
        let rel: Vec<f32> = reply["joints"][0]["rel"]
            .as_array()
            .unwrap()
            .iter()
            .map(number)
            .collect();
        for (got, want) in rel.iter().zip([0.5, 0.25, -0.5]) {
            assert!((got - want).abs() < 1e-5, "{rel:?}");
        }
        assert!((number(&reply["root"][1]) + 2.0).abs() < 1e-5);
    }
}
