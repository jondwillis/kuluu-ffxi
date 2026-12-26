//! Numbers from `docs/corpse-root-tilt-reference-20261222.json`.

use super::*;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

const SPOT_A: Vec3 = Vec3::new(-0.33298, -0.93801, 0.09619);
const CLAMP_SPOT: Vec3 = Vec3::new(0.18235, -0.84554, -0.5018);
const RACE1_SCALE: f32 = 0.95;
const RACE1_DEAD_RATIO: f32 = 0.67;
const FRAME: f32 = 1.0 / 30.0;
/// Race 1 root-relative joints on a flat floor at yaw 0, the unrotated pose every case shares.
const FLAT_JOINT_1: Vec3 = Vec3::new(0.044, -1.0002, 0.0);
const FLAT_JOINT_68: Vec3 = Vec3::new(0.689, -0.0381, -0.668);

fn settle(normal: Vec3, yaw: f32, scale: f32, ratio: f32) -> (GroundTilt, Quat) {
    let mut tilt = GroundTilt::default();
    let mut local = Quat::IDENTITY;
    for _ in 0..400 {
        local = tilt.advance(GroundTiltInput {
            floor_normal: normal,
            yaw,
            scale,
            ratio: Some(ratio),
            dt_seconds: FRAME,
        });
    }
    (tilt, Quat::from_rotation_y(yaw) * local)
}

fn close(got: Vec3, want: Vec3, tolerance: f32) {
    assert!(
        (got - want).abs().max_element() < tolerance,
        "{got} != {want}"
    );
}

fn tilt_degrees(up: Vec3) -> f32 {
    up.angle_between(UP).to_degrees()
}

#[test]
fn race_1_joints_match_at_spot_a_clamp_and_flat() {
    let cases = [
        (SPOT_A, -PI, [-0.375, -0.923, 0.096], [-0.640, 0.255, 0.669]),
        (
            SPOT_A,
            0.0,
            [-0.291, -0.953, 0.096],
            [0.615, -0.327, -0.661],
        ),
        (
            CLAMP_SPOT,
            0.0,
            [0.214, -0.858, -0.470],
            [0.621, 0.408, -0.608],
        ),
        (UP, 0.0, [0.044, -1.0, 0.0], [0.689, -0.038, -0.668]),
    ];
    for (normal, yaw, joint_1, joint_68) in cases {
        let (tilt, root) = settle(normal, yaw, RACE1_SCALE, RACE1_DEAD_RATIO);
        close(tilt.up(), clamp_normal(normal), 0.01);
        assert!((tilt.amount() - 1.0).abs() < 0.01);
        close(root * FLAT_JOINT_1, Vec3::from_array(joint_1), 0.01);
        close(root * FLAT_JOINT_68, Vec3::from_array(joint_68), 0.01);
    }
}

#[test]
fn a_steep_floor_is_followed_to_thirty_degrees_in_the_same_direction() {
    let clamped = clamp_normal(CLAMP_SPOT);
    assert!((tilt_degrees(clamped) - 30.0).abs() < 0.3);
    close(clamped, Vec3::new(0.17076, -0.86604, -0.4699), 0.001);
    close(clamp_normal(SPOT_A), SPOT_A.normalize(), 1e-5);
}

#[test]
fn a_long_model_268_aligns_by_how_much_of_the_slope_lies_across_it() {
    let cases = [
        (0.0, 0.22641, 4.6),
        (FRAC_PI_4, 0.39826, 8.1),
        (FRAC_PI_2, 0.8121, 16.5),
    ];
    for (yaw, amount, degrees) in cases {
        let (tilt, _) = settle(SPOT_A, yaw, 0.85, 1.71);
        assert!((tilt.amount() - amount).abs() < 0.01, "{}", tilt.amount());
        assert!((tilt_degrees(tilt.up()) - degrees).abs() < 0.3);
    }
}

#[test]
fn a_sliding_model_long_in_z_uses_its_x_axis() {
    let floor = Vec3::new(-3.8f32.to_radians().sin(), -3.8f32.to_radians().cos(), 0.0);
    let (tilt, _) = settle(floor, PI, 0.85, 0.5);
    assert!((tilt.amount() - 0.85).abs() < 0.01);
}

#[test]
fn the_first_frame_is_upright_and_ninety_percent_takes_point_four_seconds_at_any_rate() {
    let target = tilt_degrees(SPOT_A);
    for fps in [15.0, 30.0, 60.0, 144.0] {
        let dt = 1.0 / fps;
        let mut tilt = GroundTilt::default();
        let mut elapsed = 0.0;
        let advance = |tilt: &mut GroundTilt| {
            tilt.advance(GroundTiltInput {
                floor_normal: SPOT_A,
                yaw: 0.0,
                scale: RACE1_SCALE,
                ratio: Some(RACE1_DEAD_RATIO),
                dt_seconds: dt,
            });
        };
        advance(&mut tilt);
        close(tilt.up(), UP, 1e-6);
        while tilt_degrees(tilt.up()) < 0.9 * target {
            advance(&mut tilt);
            elapsed += dt;
        }
        assert!((elapsed - 0.4f32).abs() <= 0.1, "{fps} fps: {elapsed}");
    }
}

#[test]
fn only_dead_walking_flying_and_unset_models_follow_the_floor() {
    for movement in [
        MovementType::Walking,
        MovementType::Flying,
        MovementType::Unset,
    ] {
        assert!(!aligns_to_ground(movement, 0));
        assert!(!aligns_to_ground(movement, 1));
        assert!(aligns_to_ground(movement, 2));
        assert!(aligns_to_ground(movement, 3));
    }
    for movement in [
        MovementType::Sliding,
        MovementType::Large,
        MovementType::Unknown(4),
    ] {
        assert!(aligns_to_ground(movement, 0));
    }
}

#[test]
fn the_server_status_picks_the_state_box() {
    let boxes: Vec<_> = [1.0, 2.0, 3.0]
        .map(|x| BoundingBox {
            y_max: 0.0,
            y_min: 0.0,
            x_max: x,
            x_min: -x,
            z_max: 1.0,
            z_min: -1.0,
        })
        .into();
    for (status, ratio) in [
        (0, 1.0),
        (1, 2.0),
        (2, 3.0),
        (3, 3.0),
        (5, 2.0),
        (85, 2.0),
        (33, 1.0),
        (38, 2.0),
        (43, 2.0),
        (50, 2.0),
        (56, 2.0),
        (62, 2.0),
        (63, 1.0),
    ] {
        assert_eq!(status_box(&boxes, status).and_then(box_ratio), Some(ratio));
    }
    assert!(status_box(&boxes[..1], 3).is_none());
}

/// Yilbegan at (-701, 116) in zone 105, alive and dead: the floor points under its two leg pairs
/// and the root's up vector the reference held. The triangles under both points lean 30 degrees
/// or more (docs/leg-pair-floor-normal-reference-implement-084c-w690-20261226.json).
#[test]
fn yilbegans_leg_line_gives_the_up_vector_of_the_reference() {
    let cases = [
        (
            Vec3::new(-702.23963, -15.170526, 115.928965),
            Vec3::new(-698.65138, -15.167669, 115.823421),
            Vec3::new(0.0008, -1.0, -0.00002),
        ),
        (
            Vec3::new(-702.34531, -15.280608, 115.801792),
            Vec3::new(-698.12104, -15.469869, 115.337758),
            Vec3::new(-0.04423, -0.99901, 0.00486),
        ),
    ];
    for (front, hind, up) in cases {
        let got = leg_line_normal(front, hind, UP).unwrap();
        assert!(got.abs_diff_eq(up, 2e-4), "{got} != {up}");
    }
}

#[test]
fn leg_points_one_above_the_other_give_no_normal() {
    assert_eq!(leg_line_normal(Vec3::ZERO, Vec3::Y, UP), None);
}

#[test]
fn only_a_large_model_with_large_feet_stands_on_its_leg_pairs() {
    assert!(stands_on_leg_pairs(MovementType::Large, 2));
    // Model 284 is Large with footstep size 1, and it leaned with the triangle under its root.
    assert!(!stands_on_leg_pairs(MovementType::Large, 1));
    assert!(!stands_on_leg_pairs(MovementType::Sliding, 2));
    assert!(!stands_on_leg_pairs(MovementType::Unset, 2));
}

#[test]
fn a_normal_past_the_up_limit_is_refused() {
    assert!(accepts_floor_normal(Vec3::new(0.64, -0.77, 0.0)));
    assert!(!accepts_floor_normal(Vec3::new(0.72, -0.69, 0.0)));
}
