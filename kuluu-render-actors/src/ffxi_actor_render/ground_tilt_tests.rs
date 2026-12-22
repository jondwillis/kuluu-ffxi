//! The live composers apply the floor alignment of `ffxi_actor::ground_tilt`.

use super::*;
use ffxi_dat::skel::Joint;

/// Spot A of `docs/corpse-root-tilt-reference-20261222.json`, in Bevy axes.
const SPOT_A: Vec3 = Vec3::new(-0.33298, 0.93801, -0.09619);
/// The same normal in the pose's y-down axes.
const SPOT_A_POSE: Vec3 = Vec3::new(-0.33298, -0.93801, 0.09619);

fn posed_up(movement: MovementType, server_status: u8, normal: Option<Vec3>) -> Vec3 {
    let skeleton = Skeleton {
        id: DatId::from_name(b"skel"),
        joints: vec![Joint {
            rotation: Quat::IDENTITY.to_array(),
            translation: [0.0; 3],
            parent: None,
        }],
        references: Vec::new(),
        bounding_boxes: Vec::new(),
        look_at_limits: Vec::new(),
    };
    let mut actor = render_actor_with_movement_for_test(skeleton, Vec::new(), movement);
    actor.set_floor_normal(normal);
    actor.wire_animation = server_status;
    for _ in 0..200 {
        let _ = root_transform(&mut actor, 1.0);
    }
    advance_actor_pose_standalone(&mut actor, 1.0, None);
    -actor.world_pose()[0].y_axis.truncate()
}

#[test]
fn a_living_walking_model_stands_upright_on_a_slope() {
    let up = posed_up(
        MovementType::Walking,
        ffxi_proto::decode::animation::NONE,
        Some(SPOT_A),
    );
    assert!(up.abs_diff_eq(Vec3::NEG_Y, 1e-5), "{up}");
}

#[test]
fn a_living_large_model_and_a_corpse_follow_the_floor() {
    for (movement, status) in [
        (MovementType::Large, ffxi_proto::decode::animation::NONE),
        (MovementType::Unset, ffxi_proto::decode::animation::DEATH),
    ] {
        let up = posed_up(movement, status, Some(SPOT_A));
        assert!(up.abs_diff_eq(SPOT_A_POSE, 0.01), "{up}");
    }
}

#[test]
fn an_actor_with_no_floor_normal_stands_upright() {
    let up = posed_up(
        MovementType::Large,
        ffxi_proto::decode::animation::NONE,
        None,
    );
    assert!(up.abs_diff_eq(Vec3::NEG_Y, 1e-5), "{up}");
}
