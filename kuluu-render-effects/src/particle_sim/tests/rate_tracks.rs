//! The life tracks of the texture scroll rate and the spin rate.

use super::*;
use std::f32::consts::PI;

const LIFE: f32 = 40.0;
const TOLERANCE: f32 = 1.0e-4;

fn track(points: &[(f32, f32)]) -> Option<KeyFrameTrack> {
    Some(KeyFrameTrack {
        points: points.to_vec(),
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
    })
}

/// A generator with one element that neither turns nor scrolls by itself.
fn one_element() -> LiveGenerator {
    let mut g = live(def(LIFE, 1.0, 1), 0.0);
    emit(&mut g, LIFE);
    g
}

fn age(g: &mut LiveGenerator, to: f32, step: f32) {
    while g.particles[0].age_frames < to - TOLERANCE {
        update_elements(g, 0..1, step);
    }
}

#[test]
fn a_constant_rate_scrolls_and_turns_by_the_element_age() {
    const SCROLL: f32 = -0.01;
    const HALF_TURNS: f32 = 0.05;
    let mut g = one_element();
    g.tracks.rate.uv[1] = track(&[(0.0, SCROLL), (1.0, SCROLL)]);
    g.tracks.rate.rotation[2] = track(&[(0.0, HALF_TURNS), (1.0, HALF_TURNS)]);
    age(&mut g, LIFE / 2.0, REFERENCE_TICK_FRAMES);
    let p = &g.particles[0];
    assert!((p.uv - Vec2::new(0.0, SCROLL * 20.0)).length() < TOLERANCE);
    // 0.05 half turns in each of 20 frames is half of a whole turn.
    assert!((p.rotation - Vec3::new(0.0, 0.0, PI)).length() < TOLERANCE);
}

#[test]
fn the_rate_follows_the_track_over_the_life() {
    let mut g = one_element();
    g.tracks.rate.uv[0] = track(&[(0.0, 0.0), (0.5, 0.02), (1.0, 0.0)]);
    let mut changes = Vec::new();
    for _ in 0..18 {
        let before = g.particles[0].uv.x;
        update_elements(&mut g, 0..1, REFERENCE_TICK_FRAMES);
        changes.push(g.particles[0].uv.x - before);
    }
    // Two frames at the sample of the progress after the tick: 2/40, 20/40 and 36/40.
    for (tick, expected) in [(0, 0.004), (9, 0.04), (17, 0.008)] {
        assert!(
            (changes[tick] - expected).abs() < TOLERANCE,
            "{tick}: {changes:?}"
        );
    }
}

#[test]
fn the_sum_does_not_depend_on_the_frame_rate() {
    let at_step = |step: f32| {
        let mut g = one_element();
        g.tracks.rate.uv[0] = track(&[(0.0, -0.04), (1.0, 0.0)]);
        g.tracks.rate.rotation[1] = track(&[(0.0, 0.0), (0.25, -0.1), (1.0, -0.016)]);
        age(&mut g, 24.0, step);
        (g.particles[0].uv, g.particles[0].rotation)
    };
    let (uv, rotation) = at_step(REFERENCE_TICK_FRAMES);
    assert!(uv.x < -0.5 && rotation.y < -PI);
    for step in [0.5, 1.5, 4.0, 6.0] {
        let (other_uv, other_rotation) = at_step(step);
        assert!((uv - other_uv).length() < 1.0e-3, "{step}: {other_uv}");
        assert!(
            (rotation - other_rotation).length() < 1.0e-3,
            "{step}: {other_rotation}"
        );
    }
}

#[test]
fn a_rate_track_adds_to_the_constant_scroll_and_spin() {
    let mut g = one_element();
    g.def.uv_scroll = [0.0, 0.01];
    g.particles[0].spin = Vec3::new(0.0, 0.0, 0.1);
    g.tracks.rate.uv[1] = track(&[(0.0, 0.02), (1.0, 0.02)]);
    g.tracks.rate.rotation[2] = track(&[(0.0, 1.95), (1.0, 1.95)]);
    update_elements(&mut g, 0..1, REFERENCE_TICK_FRAMES);
    let p = &g.particles[0];
    assert!((p.uv.y - 0.06).abs() < TOLERANCE);
    // 1.95 half turns is the same turn as -0.05.
    assert!((p.rotation.z - (0.2 - 0.1 * PI)).abs() < TOLERANCE);
}
