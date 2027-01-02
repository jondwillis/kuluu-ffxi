use super::*;
use crate::particle_sim::actor_light;

const GREY: f32 = 128.0 / 255.0;
const CURRENT: Vec3 = Vec3::splat(1.0);
const CAVE: Vec3 = Vec3::new(0.5, 0.25, 0.75);

fn dust(attach_mode: u8) -> ParticleGeneratorDef {
    let mut d = def(4.0, 1.0, 1);
    d.init_color = [GREY, GREY, GREY, 1.0];
    d.actor_lit = true;
    d.attach_mode = attach_mode;
    d
}

/// Areas are split at x = 0: the cave lies on the negative side, and nothing is below y = 0.
fn light_at(feet: Vec3) -> Option<Vec3> {
    (feet.y >= 0.0).then_some(if feet.x < 0.0 { CAVE } else { CURRENT * 0.9 })
}

fn sim_of(d: ParticleGeneratorDef, feet: Vec3) -> ParticleSimulator {
    let mut sim = ParticleSimulator::default();
    sim.set_environment_light(Some(CURRENT));
    let mut g = live(d, f32::MAX);
    g.at_actor_feet = true;
    g.origin = feet;
    sim.generators.push(g);
    sim
}

fn tick(sim: &mut ParticleSimulator) {
    actor_light::sync(sim, |_| None, light_at);
    advance_simulator(sim, 1.0);
}

fn newest_rgb(sim: &ParticleSimulator) -> Vec3 {
    sim.generators[0].particles.last().unwrap().rgb
}

fn close(a: Vec3, b: Vec3) -> bool {
    (a - b).abs().max_element() < 1.0 / 255.0
}

#[test]
fn a_new_element_takes_the_light_of_the_area_under_its_actor() {
    const SOURCE: u8 = ffxi_dat::particle_gen::attach_mode::SOURCE;
    for (feet, light) in [
        (Vec3::new(-5.0, 0.0, 0.0), CAVE),
        (Vec3::new(5.0, 0.0, 0.0), CURRENT * 0.9),
        // No ground record names no area, so the current one lights the element.
        (Vec3::new(0.0, -5.0, 0.0), CURRENT),
    ] {
        let mut sim = sim_of(dust(SOURCE), feet);
        tick(&mut sim);
        let rgb = newest_rgb(&sim);
        assert!(close(rgb, light * GREY), "{feet}: {rgb}");
    }
}

#[test]
fn a_live_element_keeps_its_light_when_the_actor_changes_area() {
    let mut sim = sim_of(
        dust(ffxi_dat::particle_gen::attach_mode::SOURCE),
        Vec3::new(5.0, 0.0, 0.0),
    );
    tick(&mut sim);
    sim.generators[0].origin.x = -5.0;
    tick(&mut sim);
    let particles = &sim.generators[0].particles;
    assert!(particles.len() > 1);
    assert!(close(particles[0].rgb, CURRENT * 0.9 * GREY));
    assert!(close(particles.last().unwrap().rgb, CAVE * GREY));
}

#[test]
fn without_an_attached_actor_the_element_keeps_its_stored_colour() {
    let unattached = ffxi_dat::particle_gen::attach_mode::UNATTACHED;
    let mut sim = sim_of(dust(unattached), Vec3::new(-5.0, 0.0, 0.0));
    tick(&mut sim);
    assert_eq!(newest_rgb(&sim), Vec3::splat(GREY));

    let mut sim = sim_of(
        dust(ffxi_dat::particle_gen::attach_mode::SOURCE),
        Vec3::ZERO,
    );
    sim.generators[0].at_actor_feet = false;
    tick(&mut sim);
    assert_eq!(newest_rgb(&sim), Vec3::splat(GREY));
}
