//! The section-1 tracks that follow the generator's own life.

use super::*;
use ffxi_dat::particle_gen::SphericalPositionVarianceFull;

const WINDOW_FRAMES: f32 = 100.0;
const LIFE_FRAMES: f32 = 500.0;
const PERIOD_FRAMES: f32 = 10.0;
const HEADER_VELOCITY: Vec3 = Vec3::new(0.02, 0.017, 0.28);
const TOLERANCE: f32 = 1e-5;
const TURN_TOLERANCE: f32 = 5e-3;

fn keys(points: &[(f32, f32)]) -> KeyFrameTrack {
    KeyFrameTrack {
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
        points: points.to_vec(),
    }
}

/// The Z track of the Dragon Breath smoke `sh04`: it sweeps from one side to the other.
fn sweep() -> KeyFrameTrack {
    keys(&[(0.0, -0.24), (1.0, 0.28)])
}

fn swept(window: f32) -> LiveGenerator {
    let mut d = def(LIFE_FRAMES, PERIOD_FRAMES, 0);
    d.init_velocity = HEADER_VELOCITY.to_array();
    let mut g = live(d, window);
    g.vel_basis = Vec3::ONE;
    g.tracks.generator.velocity[2] = Some(sweep());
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
    g.tracks.generator.velocity[2] = Some(keys(&[]));
    advance(&mut g, 1.0);
    assert!(g.particles[0].vel.distance(HEADER_VELOCITY.with_z(0.0)) < TOLERANCE);
}

fn ring() -> SphericalPositionVarianceFull {
    SphericalPositionVarianceFull {
        radius_variance: 0.0,
        base_radius: 1.0,
        axis_scale: [1.0; 3],
        rotation_z: 0.0,
        rotation_y: 0.0,
        tilt: 0.0,
        tilt_variance: 0.0,
        camera_oriented: false,
        azimuth_steps: 0,
    }
}

/// Runs a generator that births one element in each ten frames of its window.
fn births(mut g: LiveGenerator, step: f32) -> LiveGenerator {
    while g.age_frames < WINDOW_FRAMES {
        advance(&mut g, step);
    }
    g
}

#[test]
fn a_ring_radius_track_moves_each_birth_and_no_live_element() {
    for step in [1.0, 2.0, 5.0] {
        let mut d = def(LIFE_FRAMES, PERIOD_FRAMES, 1);
        d.spherical_full = Some(ring());
        d.init_velocity = [0.0; 3];
        d.relative_velocity = None;
        let mut g = live(d, WINDOW_FRAMES);
        g.tracks.generator.ring_radius = Some(keys(&[(0.0, 1.0), (0.5, 3.0), (1.0, 2.0)]));
        let g = births(g, step);
        let radii: Vec<f32> = g.particles.iter().map(|p| p.pos.length()).collect();
        assert!(radii.len() >= 9, "{step}: {radii:?}");
        assert!((radii[0] - 1.4).abs() < 0.21, "{step}: {radii:?}");
        // The fifth birth falls in the update that ends at half of the window.
        assert!((radii[4] - 3.0).abs() < 0.21, "{step}: {radii:?}");
        assert!((radii[8] - 2.2).abs() < 0.11, "{step}: {radii:?}");
    }
}

#[test]
fn the_ring_tracks_write_the_values_of_the_ring_record() {
    use std::f32::consts::FRAC_PI_2;
    let mut d = def(LIFE_FRAMES, PERIOD_FRAMES, 1);
    d.spherical_full = Some(ring());
    d.relative_velocity = Some(0.5);
    let mut g = live(d, WINDOW_FRAMES);
    let constant = |value: f32| Some(keys(&[(0.0, value), (1.0, value)]));
    g.tracks.generator.speed = constant(0.25);
    g.tracks.generator.ring_radius_variance = constant(0.75);
    g.tracks.generator.ring_rotation_z = constant(0.5);
    // 1.5 half turns is the same turn as -0.5.
    g.tracks.generator.ring_rotation_y = constant(1.5);
    generator_tracks::apply(&mut g, 0.0);
    let ring = g.def.spherical_full.expect("the ring stays");
    assert_eq!(g.def.relative_velocity, Some(0.25));
    assert!((ring.radius_variance - 0.75).abs() < TOLERANCE);
    assert!((ring.base_radius - 1.0).abs() < TOLERANCE);
    assert!((ring.rotation_z - FRAC_PI_2).abs() < TOLERANCE);
    assert!((ring.rotation_y + FRAC_PI_2).abs() < TOLERANCE);
}

#[test]
fn a_track_adds_no_creation_value_that_the_generator_lacks() {
    let mut g = live(def(LIFE_FRAMES, PERIOD_FRAMES, 1), WINDOW_FRAMES);
    g.def.spherical_full = None;
    g.def.relative_velocity = None;
    g.tracks.generator.speed = Some(sweep());
    g.tracks.generator.ring_radius = Some(sweep());
    generator_tracks::apply(&mut g, 0.0);
    assert_eq!(g.def.relative_velocity, None);
    assert_eq!(g.def.spherical_full, None);
}

#[test]
fn a_base_position_track_moves_the_next_births() {
    const AUTHORED: Vec3 = Vec3::new(0.5, 1.0, 0.0);
    let mut d = def(LIFE_FRAMES, PERIOD_FRAMES, 1);
    d.base_position = AUTHORED.to_array();
    let mut g = live(d, WINDOW_FRAMES);
    g.setup_position = AUTHORED;
    g.tracks.generator.base_position[1] = Some(keys(&[(0.0, 0.98), (1.0, -0.62)]));
    for (age, expected) in [(0.0, 0.98), (50.0, 0.18), (100.0, -0.62), (150.0, -0.62)] {
        generator_tracks::apply(&mut g, age);
        let expected = AUTHORED.with_y(expected);
        assert!(g.setup_position.distance(expected) < TOLERANCE, "{age}");
        assert!(Vec3::from_array(g.def.base_position).distance(expected) < TOLERANCE);
    }
}

fn turning(track: KeyFrameTrack) -> LiveGenerator {
    let mut d = def(LIFE_FRAMES, PERIOD_FRAMES, 1);
    d.attach_mode = ffxi_dat::particle_gen::attach_mode::SOURCE;
    let mut g = live(d, WINDOW_FRAMES);
    g.tracks.generator.frame_turn[1] = Some(track);
    g
}

#[test]
fn a_frame_turn_runs_over_the_window_and_one_element_life() {
    let mut g = turning(keys(&[(0.0, 0.0), (1.0, 1.0)]));
    // A turn about the down axis of the DAT frame is the opposite turn about up.
    for (age, half_turns) in [(0.0, 0.0), (300.0, -0.5), (600.0, -1.0), (900.0, -1.0)] {
        g.age_frames = age;
        let turn = generator_tracks::frame_turn(&g).expect("the frame turns");
        let expected = Quat::from_rotation_y(half_turns * std::f32::consts::PI);
        assert!(
            turn.angle_between(expected) < TURN_TOLERANCE,
            "{age}: {turn}"
        );
    }
}

#[test]
fn a_turned_frame_keeps_its_place_and_turns_after_the_actor() {
    let actor = AttachFrame {
        rotation: Quat::from_rotation_y(0.3),
        ..AttachFrame::at(Vec3::new(4.0, 1.0, -2.0))
    };
    let g = turning(keys(&[(0.0, 0.25), (1.0, 0.25)]));
    let turn = generator_tracks::frame_turn(&g).expect("the frame turns");
    let frame = generator_tracks::turned(turn, actor);
    assert_eq!(frame.translation, actor.translation);
    let expected = Quat::from_rotation_y(0.3 - std::f32::consts::FRAC_PI_4);
    assert!(frame.rotation.angle_between(expected) < TURN_TOLERANCE);
}

#[test]
fn an_unattached_generator_has_no_frame_turn() {
    let mut g = turning(sweep());
    g.def.attach_mode = ffxi_dat::particle_gen::attach_mode::UNATTACHED;
    assert_eq!(generator_tracks::frame_turn(&g), None);
}

#[test]
fn a_turned_frame_rebuilds_an_element_at_its_centre() {
    let mut g = turning(sweep());
    emit(&mut g, LIFE_FRAMES);
    g.particles[0].pos = Vec3::ZERO;
    let view = CameraView {
        rot: Quat::IDENTITY,
        pos: Vec3::ZERO,
    };
    let clock = ParticleSimulator::default().clock;
    let before = mesh_key(&g, view, &clock);
    g.frame_rot = Quat::from_rotation_y(0.2);
    assert!(needs_rebuild(&before, &mesh_key(&g, view, &clock)));
}
