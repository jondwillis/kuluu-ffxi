use super::super::voyage;
use super::*;
use ffxi_dat::particle_gen::{attach_mode, AssociationFollow};

const AUTHORED: [f32; 3] = [10.0, -2.0, 5.0];

fn voyage_at(yaw: f32, along: f32) -> Mat4 {
    Mat4::from_rotation_y(yaw) * Mat4::from_translation(Vec3::new(along, 0.0, -40.0))
}

// The shape of the shipped ship-zone generators: mode 20, setup 0x11 with word 0x3FF.
fn scenery_def(follow: bool) -> ParticleGeneratorDef {
    let mut d = def(600.0, 1.0, 0);
    d.attach_mode = attach_mode::VOYAGE_FRAME;
    d.base_position = AUTHORED;
    d.association = follow.then_some(AssociationFollow {
        follow_position: true,
        follow_facing: true,
        factor: ffxi_dat::particle_gen::ASSOCIATION_FOLLOW_RATE_SNAP,
    });
    d
}

fn scenery(d: ParticleGeneratorDef) -> LiveGenerator {
    let mut g = live(d, 1000.0);
    g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    g.origin = Vec3::from_array(AUTHORED) * WORLD_PARTICLE_VEL_BASIS;
    g
}

fn on_the_scenery(voyage: Mat4) -> Vec3 {
    voyage.transform_point3(Vec3::from_array(AUTHORED) * WORLD_PARTICLE_VEL_BASIS)
}

#[test]
fn a_voyage_element_rides_the_scenery_at_two_voyage_times() {
    let (first, second) = (voyage_at(0.3, 100.0), voyage_at(0.9, 160.0));
    let mut g = scenery(scenery_def(true));
    voyage::place(&mut g, first, 1.0);
    emit(&mut g, 600.0);
    for frame in [first, second] {
        voyage::place(&mut g, frame, 1.0);
        let at = particle_world(&g, &g.particles[0]);
        assert!(at.distance(on_the_scenery(frame)) < 1e-3, "{at}");
    }
}

#[test]
fn a_voyage_generator_without_follow_keeps_its_first_frame() {
    let (first, second) = (voyage_at(0.3, 100.0), voyage_at(0.9, 160.0));
    let mut g = scenery(scenery_def(false));
    voyage::place(&mut g, first, 1.0);
    emit(&mut g, 600.0);
    voyage::place(&mut g, second, 1.0);
    let at = particle_world(&g, &g.particles[0]);
    assert!(at.distance(on_the_scenery(first)) < 1e-3, "{at}");
}

// Setup 0x11 writes the frame each element reads, its own birth frame included.
#[test]
fn a_followed_birth_frame_moves_and_an_unfollowed_one_stays() {
    let (first, second) = (voyage_at(0.3, 100.0), voyage_at(0.9, 160.0));
    for follow in [true, false] {
        let mut d = scenery_def(follow);
        d.birth_frame = true;
        let mut g = scenery(d);
        voyage::place(&mut g, first, 1.0);
        emit(&mut g, 600.0);
        voyage::place(&mut g, second, 1.0);
        let want = on_the_scenery(if follow { second } else { first });
        let at = particle_world(&g, &g.particles[0]);
        assert!(at.distance(want) < 1e-3, "follow {follow}: {at}");
    }
}

#[test]
fn a_generator_outside_the_voyage_keeps_its_placement() {
    let mut d = scenery_def(true);
    d.attach_mode = attach_mode::UNATTACHED;
    let mut g = scenery(d);
    let before = (g.origin, g.setup_position, g.frame_rot);
    voyage::place(&mut g, voyage_at(0.9, 160.0), 1.0);
    assert_eq!((g.origin, g.setup_position, g.frame_rot), before);
}

#[test]
fn the_simulator_step_places_voyage_generators() {
    let frame = voyage_at(0.3, 100.0);
    let mut d = scenery_def(true);
    d.continuous = true;
    let mut sim = ParticleSimulator {
        generators: vec![scenery(d)],
        voyage_frame: frame,
        ..default()
    };
    advance_simulator(&mut sim, 1.0);
    let g = &sim.generators[0];
    let at = particle_world(g, &g.particles[0]);
    assert!(at.distance(on_the_scenery(frame)) < 1e-3, "{at}");
}

#[test]
fn a_voyage_turn_generator_turns_with_the_scenery_at_its_own_place() {
    let mut d = scenery_def(true);
    d.attach_mode = attach_mode::VOYAGE_TURN;
    let mut g = scenery(d);
    voyage::place(&mut g, voyage_at(0.3, 100.0), 1.0);
    emit(&mut g, 600.0);
    voyage::place(&mut g, voyage_at(0.9, 160.0), 1.0);
    let at = particle_world(&g, &g.particles[0]);
    let authored = Vec3::from_array(AUTHORED) * WORLD_PARTICLE_VEL_BASIS;
    assert!(
        at.distance(Quat::from_rotation_y(0.9) * authored) < 1e-3,
        "{at}"
    );
}
