//! The tracks that turn an element by the time of day.

use super::*;
use std::f32::consts::FRAC_PI_2;

const LIFE: f32 = 400.0;
const TOLERANCE: f32 = 1.0e-4;

/// Two half turns over the day, so the sample at a day fraction f is 2f.
fn whole_turn() -> KeyFrameTrack {
    KeyFrameTrack {
        points: vec![(0.0, 0.0), (1.0, 2.0)],
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
    }
}

fn one_element() -> LiveGenerator {
    let mut g = live(def(LIFE, 1.0, 1), 0.0);
    emit(&mut g, LIFE);
    g.particles[0].rotation = Vec3::splat(0.5);
    g
}

#[test]
fn an_angle_track_places_the_element_by_the_hour_and_not_by_its_age() {
    let mut g = one_element();
    g.tracks.day_turn.rotation[2] = Some(Some(whole_turn()));
    for (day_fraction, angle) in [(0.25, FRAC_PI_2), (0.125, FRAC_PI_2 / 2.0)] {
        g.day_fraction = day_fraction;
        for _ in 0..3 {
            update_elements(&mut g, 0..1, REFERENCE_TICK_FRAMES);
        }
        let rotation = g.particles[0].rotation;
        assert!(
            rotation.distance(Vec3::new(0.5, 0.5, angle)) < TOLERANCE,
            "{day_fraction}: {rotation}"
        );
    }
}

#[test]
fn an_angle_track_that_is_not_found_holds_the_angle_at_zero() {
    let mut g = one_element();
    g.tracks.day_turn.rotation[1] = Some(None);
    update_elements(&mut g, 0..1, REFERENCE_TICK_FRAMES);
    assert_eq!(g.particles[0].rotation, Vec3::new(0.5, 0.0, 0.5));
}

#[test]
fn the_x_rate_adds_the_angle_of_the_hour_in_each_frame() {
    let mut g = one_element();
    g.tracks.day_turn.rate_x = Some(KeyFrameTrack {
        points: vec![(0.0, 0.0), (0.5, 0.01), (1.0, 0.0)],
        ..whole_turn()
    });
    g.day_fraction = 0.5;
    for _ in 0..10 {
        update_elements(&mut g, 0..1, 1.0);
    }
    let turn = 10.0 * 0.01 * std::f32::consts::PI;
    assert!((g.particles[0].rotation.x - 0.5 - turn).abs() < TOLERANCE);
}
