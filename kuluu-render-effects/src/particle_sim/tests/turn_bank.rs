use super::*;
use std::f32::consts::PI;

const LIFE: f32 = 400.0;
const TOLERANCE: f32 = 1.0e-3;
const FACTOR: f32 = -30.0;
/// The change of direction per frame at 60 Hz.
const TURN: f32 = 0.01;

fn flyer() -> LiveGenerator {
    let mut def = def(LIFE, 1.0, 1);
    def.position_updater = true;
    def.turn_bank = Some([FACTOR, 0.0, 0.0]);
    let mut g = live(def, 0.0);
    emit(&mut g, LIFE);
    g
}

/// Flies the element with a velocity whose bearing turns by [`TURN`] per frame in DAT axes.
fn fly(g: &mut LiveGenerator, frames: f32, step: f32) {
    let basis = g.vel_basis;
    let mut at = 0.0;
    while at < frames - TOLERANCE {
        let bearing = TURN * (at + step / 2.0);
        g.particles[0].vel = Vec3::new(bearing.cos(), 0.0, bearing.sin()) * basis;
        update_elements(g, 0..1, step);
        at += step;
    }
}

#[test]
fn a_steady_turn_banks_by_the_factor_at_each_frame_rate() {
    for step in [2.0, 1.0, 0.5] {
        let mut g = flyer();
        fly(&mut g, 20.0, step);
        let expected = FACTOR * TURN * REFERENCE_TICK_FRAMES;
        let rotation = g.particles[0].rotation;
        assert!(
            (rotation - Vec3::new(expected, 0.0, 0.0)).length() < TOLERANCE,
            "step {step}: {rotation} against {expected}"
        );
    }
}

#[test]
fn straight_flight_and_no_movement_hold_the_element_level() {
    let mut g = flyer();
    g.particles[0].rotation = Vec3::new(1.0, 0.5, 0.25);
    g.particles[0].vel = Vec3::X;
    for _ in 0..4 {
        update_elements(&mut g, 0..1, REFERENCE_TICK_FRAMES);
    }
    // Only the axis with a factor is replaced.
    assert_eq!(g.particles[0].rotation, Vec3::new(0.0, 0.5, 0.25));
    fly(&mut g, 8.0, REFERENCE_TICK_FRAMES);
    assert_ne!(g.particles[0].rotation.x, 0.0);
    g.particles[0].vel = Vec3::ZERO;
    update_elements(&mut g, 0..1, REFERENCE_TICK_FRAMES);
    assert_eq!(g.particles[0].rotation.x, 0.0);
}

#[test]
fn the_bearing_change_takes_the_short_way_round() {
    let mut g = flyer();
    let basis = g.vel_basis;
    for bearing in [PI - 0.005, -PI + 0.005] {
        g.particles[0].vel = Vec3::new(bearing.cos(), 0.0, bearing.sin()) * basis;
        update_elements(&mut g, 0..1, REFERENCE_TICK_FRAMES);
    }
    assert!((g.particles[0].rotation.x - FACTOR * 0.01).abs() < TOLERANCE);
}
