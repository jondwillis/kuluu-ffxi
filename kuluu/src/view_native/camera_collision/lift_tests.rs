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
