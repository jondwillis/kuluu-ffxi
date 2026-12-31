use super::*;

/// The stored Metalworks ascent: the eye rides behind the deck until the underside of the upper
/// landing stops it, and the deck goes on. The next descent keeps the offset it is left with.
#[test]
fn a_landing_over_the_eye_stops_it_while_the_deck_rises() {
    const SLAB: f32 = 9.61;
    const STEP: f32 = 0.0569;
    const DT: f32 = 1.0 / 30.0;
    let far = 50.0;
    let slab = |x: f32, z: f32| Vec3::new(x, SLAB, z);
    // The landing starts behind the shaft, so it covers the eye and not the rider.
    let world = CollisionBvh::from_world_triangles(vec![
        [slab(-far, 2.7), slab(far, 2.7), slab(-far, far)],
        [slab(far, 2.7), slab(far, far), slab(-far, far)],
    ]);
    let mut feet = 0.0;
    let mut state = LeashState {
        eye: Some(Vec3::new(0.0, 1.56, 3.0)),
        eye_height: Some(EyeHeight {
            gap: 0.4,
            holdoff: 0.0,
        }),
        ..Default::default()
    };
    let mut ride = |feet: &mut f32, step: f32| {
        *feet += step;
        let start = state.eye.unwrap();
        carry_on_deck(&mut state, step, DT, Some(&world));
        assert!(state.eye_height.unwrap().holdoff > FREE_HEIGHT_HOLDOFF_TICKS);
        let look = Vec3::new(0.0, *feet + 1.1, 0.0);
        let eye = keep_clearance(start, state.eye.unwrap(), look, &world);
        state.eye = Some(eye);
        eye
    };
    while feet < 7.8 {
        let eye = ride(&mut feet, STEP);
        assert!((eye.y - feet - 1.56).abs() < 1e-3, "{eye} at {feet}");
    }
    while feet < 9.98 {
        ride(&mut feet, STEP);
    }
    let eye = ride(&mut feet, STEP);
    assert!((eye.y - (SLAB - EYE_CLEARANCE)).abs() < 1e-3, "{eye}");
    let below = eye.y - feet;
    let eye = ride(&mut feet, -STEP);
    assert!((eye.y - feet - below).abs() < 1e-3, "{eye} at {feet}");
}

/// The Metalworks west lift's upper gate box as the rider rises past its underside at bevy y
/// 9.614, with the eye the ride leaves under it. One frame's step and a stalled frame's step both
/// leave the eye the clearance under the gate, where the reference's eye stops.
#[test]
fn a_rising_deck_stops_the_eye_under_a_ceiling_on_a_slow_frame_too() {
    const UNDERSIDE: f32 = 9.614;
    const HELD: f32 = UNDERSIDE - EYE_CLEARANCE;
    let corner = |x: f32, z: f32| Vec3::new(x, UNDERSIDE, z);
    let ceiling = CollisionBvh::from_world_triangles(vec![
        [
            corner(-53.414, -15.0),
            corner(-52.839, -15.0),
            corner(-52.839, -9.0),
        ],
        [
            corner(-53.414, -15.0),
            corner(-52.839, -9.0),
            corner(-53.414, -9.0),
        ],
    ]);
    let tick = 1.0 / super::super::input::RETAIL_MOVE_TICKS_PER_SEC;
    let carry = |from: f32, rise: f32| {
        let mut state = LeashState {
            eye: Some(Vec3::new(-53.302, from, -12.0)),
            ..Default::default()
        };
        let taken = carry_on_deck(&mut state, rise, 2.0 * tick, Some(&ceiling));
        let eye = state.eye.unwrap().y;
        assert!(
            (eye - from - taken).abs() < 1e-5,
            "{taken} from {from} to {eye}"
        );
        eye
    };
    assert!(
        (carry(9.226, 0.05) - 9.276).abs() < 1e-5,
        "clear of the gate"
    );
    assert!((carry(9.426, 0.05) - HELD).abs() < 1e-5, "one frame's step");
    assert!(
        (carry(9.226, 1.29) - HELD).abs() < 1e-5,
        "a stalled frame's step"
    );
    assert!((carry(HELD, 0.05) - HELD).abs() < 1e-5, "held there");
    assert!(
        (carry(9.226, -1.29) - 7.936).abs() < 1e-5,
        "a drop is whole"
    );
}

/// A rider at `speed` yalm/s for `frames` 30 FPS frames from `feet`, followed as the leash does.
/// Returns how far the focus ends over the anchor.
fn follow_gap(
    state: &mut (Vec3, Vec3),
    feet: &mut Vec3,
    velocity: Vec3,
    frames: usize,
    riding: bool,
) -> Vec3 {
    const DT: f32 = 1.0 / 30.0;
    for _ in 0..frames {
        *feet += velocity * DT;
        let lead = lead_on_ride(state.0, *feet, riding);
        *state = follow_focus(lead, state.1, *feet, DT);
    }
    state.1 - *feet
}

/// The stored reference ride at 30 FPS: the look point trails the deck by 0.064 yalm both ways.
#[test]
fn the_look_point_trails_a_ride_by_one_stage() {
    const RATE: f32 = 1.49;
    let ticks = super::super::input::RETAIL_MOVE_TICKS_PER_SEC / 30.0;
    let kept = 0.75_f32.powf(ticks);
    let lag = RATE / 30.0 * kept / (1.0 - kept);
    assert!((lag - 0.064).abs() < 1e-3, "{lag}");
    for velocity in [Vec3::Y * RATE, Vec3::Y * -RATE] {
        let mut state = (Vec3::ZERO, Vec3::ZERO);
        let mut feet = Vec3::ZERO;
        let gap = follow_gap(&mut state, &mut feet, velocity, 60, true);
        assert!((gap.y + lag * velocity.y.signum()).abs() < 1e-3, "{gap}");
        assert!(gap.xz().length() < 1e-5, "{gap}");
    }
}

/// The Metalworks deck, reached by a placement 3.1 yalms over it. The reference looks at the player
/// from the first second on (g406_dropcamera.py), so the sent height does not stay in the look point.
#[test]
fn a_look_point_comes_down_to_a_rider_placed_above_the_deck() {
    let seat = Vec3::Y * 3.1;
    let mut state = (seat, seat);
    let mut held = SEAT_HOLD_TICKS;
    for frame in 0..60 {
        let ticks = [2.0, 4.0][frame % 2];
        let hold = held.min(ticks);
        held -= hold;
        state = follow_after_seat(state, Vec3::ZERO, seat, (hold, ticks - hold), true);
    }
    assert!(state.1.length() < 1e-3, "{:?}", state.1);
}

/// Stepping off leaves no height jump: the focus closes the ride's lag and both stages settle.
#[test]
fn a_step_off_a_lift_settles_the_focus_without_a_jump() {
    let mut state = (Vec3::ZERO, Vec3::ZERO);
    let mut feet = Vec3::ZERO;
    let riding = follow_gap(&mut state, &mut feet, Vec3::Y * 1.49, 60, true);
    let mut last = riding.y;
    for _ in 0..30 {
        let gap = follow_gap(&mut state, &mut feet, Vec3::ZERO, 1, false);
        assert!(gap.y <= 0.0 && gap.y >= last, "{gap} after {last}");
        last = gap.y;
    }
    assert!(last.abs() < 1e-3, "{last}");
}

/// Off a lift the two stages both trail, so a walk on the ground follows as before.
#[test]
fn a_walk_on_the_ground_keeps_both_follow_stages() {
    let velocity = Vec3::new(5.0, 0.0, 0.0);
    let mut state = (Vec3::ZERO, Vec3::ZERO);
    let mut feet = Vec3::ZERO;
    let gap = follow_gap(&mut state, &mut feet, velocity, 90, false);
    let mut plain = (Vec3::ZERO, Vec3::ZERO);
    let mut anchor = Vec3::ZERO;
    for _ in 0..90 {
        anchor += velocity / 30.0;
        plain = follow_focus(plain.0, plain.1, anchor, 1.0 / 30.0);
    }
    assert_eq!(gap, plain.1 - anchor);
    assert!(gap.x < -0.5, "{gap}");
}
