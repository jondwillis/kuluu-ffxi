//! An effect on an owner without a skeleton: a docked ship turned and placed as a DAT-space root,
//! and a door or bare host with an ordinary rotation.

use super::*;
use ffxi_dat::particle_gen::attach_mode;

/// The airship of zone 232 event 702 at its berth, in FFXI axes, turned a quarter.
const BERTH: Vec3 = Vec3::new(20.0, -2.0, 44.0);
const QUARTER: f32 = std::f32::consts::FRAC_PI_2;
/// Blade `stp4` of the ship's file, and where the reference draws it at that berth.
const BLADE: Vec3 = Vec3::new(16.3691, -7.5, -12.5612);
const DRAWN_BLADE: Vec3 = Vec3::new(7.4388, -9.5, 27.6309);
const PLACE_TOLERANCE: f32 = 1e-3;

fn drawn_blade(owner_rotation: Quat) -> Vec3 {
    let mut app = particle_app();
    let owner = app
        .world_mut()
        .spawn(Transform {
            translation: BERTH * WORLD_PARTICLE_VEL_BASIS,
            rotation: owner_rotation,
            ..default()
        })
        .id();
    let mut blade = synthetic_attached_def();
    blade.attach_mode = attach_mode::SOURCE;
    blade.base_position = BLADE.to_array();
    fire_synthetic_stage(&mut app, blade, owner, owner);
    let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
    let clock = sim.clock;
    let g = &mut sim.generators[0];
    advance_generator(g, 1.0);
    particle_draw(g, &g.particles[0], &clock).world
}

#[test]
fn a_ships_blade_draws_where_the_reference_puts_it() {
    let basis = kuluu_render_core::coords::ffxi_to_bevy_basis();
    let expected = DRAWN_BLADE * WORLD_PARTICLE_VEL_BASIS;
    for (root, rotation) in [
        ("DAT-space", basis * Quat::from_rotation_y(QUARTER)),
        ("upright", Quat::from_rotation_y(-QUARTER)),
    ] {
        let blade = drawn_blade(rotation);
        assert!(
            blade.distance(expected) < PLACE_TOLERANCE,
            "{root} owner: blade {blade:?}, expected {expected:?}"
        );
    }
}
