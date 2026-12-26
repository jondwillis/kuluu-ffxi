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
        carry_on_deck(&mut state, step, DT);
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
