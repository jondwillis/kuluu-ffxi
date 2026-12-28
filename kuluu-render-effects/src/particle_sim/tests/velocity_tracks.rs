//! The birth-velocity tracks of section-1 opcodes 0x12..0x14.

use super::*;

const WINDOW_FRAMES: f32 = 100.0;
const LIFE_FRAMES: f32 = 500.0;
const PERIOD_FRAMES: f32 = 10.0;
const HEADER_VELOCITY: Vec3 = Vec3::new(0.02, 0.017, 0.28);
const TOLERANCE: f32 = 1e-5;

/// The Z track of the Dragon Breath smoke `sh04`: it sweeps from one side to the other.
fn sweep() -> KeyFrameTrack {
    KeyFrameTrack {
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
        points: vec![(0.0, -0.24), (1.0, 0.28)],
    }
}

fn swept(window: f32) -> LiveGenerator {
    let mut d = def(LIFE_FRAMES, PERIOD_FRAMES, 0);
    d.init_velocity = HEADER_VELOCITY.to_array();
    d.velocity_tracks[2] = Some(*b"fpz0");
    let mut g = live(d, window);
    g.vel_basis = Vec3::ONE;
    g.tracks.velocity[2] = Some(sweep());
    g.emit_accum = PERIOD_FRAMES;
    g
}

#[test]
fn each_element_is_born_with_the_velocity_of_its_moment() {
    let mut g = swept(WINDOW_FRAMES);
    advance(&mut g, 1.0);
    assert_eq!(g.particles.len(), 1);
    let first = g.particles[0].vel;
    assert!(first.distance(HEADER_VELOCITY.with_z(-0.24)) < TOLERANCE);

    let mut previous = first.z;
    for _ in 1..WINDOW_FRAMES as usize {
        let born = g.particles.len();
        let progress = g.age_frames / WINDOW_FRAMES;
        advance(&mut g, 1.0);
        for p in &g.particles[born..] {
            assert!((p.vel.z - sweep().sample(progress)).abs() < TOLERANCE);
            assert!(p.vel.z > previous, "the stream moves toward the far side");
            previous = p.vel.z;
        }
    }
    assert!(g.particles.len() > 5);
    assert_eq!(
        g.particles[0].vel, first,
        "a live element keeps its birth velocity"
    );
}

#[test]
fn a_generator_without_a_window_takes_the_first_key() {
    let mut g = swept(0.0);
    advance(&mut g, 1.0);
    assert_eq!(g.particles.len(), 1);
    assert!((g.particles[0].vel.z + 0.24).abs() < TOLERANCE);
}

#[test]
fn an_unresolved_track_writes_zero_and_an_untracked_axis_keeps_the_header() {
    let mut g = swept(WINDOW_FRAMES);
    g.tracks.velocity[2] = None;
    advance(&mut g, 1.0);
    assert!(g.particles[0].vel.distance(HEADER_VELOCITY.with_z(0.0)) < TOLERANCE);
}
