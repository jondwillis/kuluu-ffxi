//! The life tracks that replace the velocity of an element.

use super::*;

const LIFE: f32 = 40.0;
const TOLERANCE: f32 = 1.0e-5;
const SPEED: f32 = 0.02;
const BIRTH: Vec3 = Vec3::new(0.3, 0.0, 0.1);

/// One element of a generator that steps the position. Its x velocity follows a track that
/// climbs to [`SPEED`] at half its life.
fn tracked_element(first_key: f32) -> LiveGenerator {
    let mut d = def(LIFE, 1.0, 1);
    d.position_updater = true;
    let mut g = live(d, 0.0);
    emit(&mut g, LIFE);
    g.particles[0].vel = BIRTH;
    g.tracks.velocity[0] = Some(KeyFrameTrack {
        points: vec![(0.0, first_key), (0.5, SPEED), (1.0, SPEED)],
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
    });
    g
}

#[test]
fn the_track_replaces_the_velocity_of_its_axis_after_the_position_step() {
    let mut g = tracked_element(0.0);
    let start = g.particles[0].pos;
    update_elements(&mut g, 0..1, REFERENCE_TICK_FRAMES);
    let p = &g.particles[0];
    let moved = p.pos - start;
    assert!((moved - BIRTH * REFERENCE_TICK_FRAMES).length() < TOLERANCE);
    // Two of 40 frames is a tenth of the way to the second key.
    assert!((p.vel.x - SPEED * 0.1 * g.vel_basis.x).abs() < TOLERANCE);
    assert_eq!((p.vel.y, p.vel.z), (BIRTH.y, BIRTH.z));
}

#[test]
fn the_first_key_reads_as_zero() {
    let speeds = [0.0, 5.0].map(|first_key| {
        let mut g = tracked_element(first_key);
        update_elements(&mut g, 0..1, REFERENCE_TICK_FRAMES);
        g.particles[0].vel.x
    });
    assert_eq!(speeds[0], speeds[1]);
}

#[test]
fn an_acceleration_does_not_reach_a_tracked_axis() {
    let mut g = tracked_element(0.0);
    g.def.accel = Some([1.0, 0.0, 0.0]);
    for _ in 0..10 {
        update_elements(&mut g, 0..1, REFERENCE_TICK_FRAMES);
    }
    assert!((g.particles[0].vel.x - SPEED * g.vel_basis.x).abs() < TOLERANCE);
}
