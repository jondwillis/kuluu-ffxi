use super::*;
use ffxi_dat::particle_gen::KeyFrameCurve;

const GREY: f32 = 128.0 / 255.0;
const HALF_LIT: f32 = 64.0 / 255.0;

fn relit_def() -> ParticleGeneratorDef {
    let mut d = def(0.0, 1.0, 1);
    d.init_color = [GREY, GREY, GREY, 1.0];
    d.environment_relit = true;
    d
}

fn sim_of(d: ParticleGeneratorDef, light: Option<Vec3>) -> ParticleSimulator {
    let mut sim = ParticleSimulator::default();
    sim.set_environment_light(light);
    sim.generators.push(live(d, 0.0));
    advance_simulator(&mut sim, 1.0);
    sim
}

fn drawn(sim: &ParticleSimulator) -> Vec4 {
    let g = &sim.generators[0];
    let draw = particle_draw(g, &g.particles[0], &sim.clock);
    draw.factor_rgb.extend(draw.factor_alpha)
}

fn key(sim: &ParticleSimulator) -> MeshKey {
    let view = CameraView {
        rot: Quat::IDENTITY,
        pos: Vec3::ZERO,
    };
    mesh_key(&sim.generators[0], view, &sim.clock)
}

#[test]
fn relit_element_draws_a_changed_light_in_the_next_update() {
    let mut sim = sim_of(relit_def(), Some(Vec3::splat(0.5)));
    let born = drawn(&sim);
    assert_eq!(born.truncate(), Vec3::splat(HALF_LIT));
    sim.set_environment_light(Some(Vec3::new(1.27, 1.344, 1.414)));
    advance_simulator(&mut sim, 1.0);
    let relit = drawn(&sim);
    assert_eq!(
        (relit.truncate() * 255.0).round(),
        Vec3::new(162.0, 172.0, 180.0)
    );
    assert_eq!(relit.w, born.w);
}

#[test]
fn relit_element_born_without_a_zone_light_takes_the_first_one() {
    let mut sim = sim_of(relit_def(), None);
    assert_eq!(drawn(&sim).truncate(), Vec3::splat(GREY));
    sim.set_environment_light(Some(Vec3::splat(0.5)));
    advance_simulator(&mut sim, 1.0);
    assert_eq!(drawn(&sim).truncate(), Vec3::splat(HALF_LIT));
    sim.set_environment_light(None);
    advance_simulator(&mut sim, 1.0);
    assert_eq!(drawn(&sim).truncate(), Vec3::splat(HALF_LIT));
}

#[test]
fn only_a_relit_generator_follows_the_light_after_birth() {
    for lit_at_birth in [false, true] {
        let mut d = relit_def();
        d.environment_relit = false;
        d.environment_lit = lit_at_birth;
        let mut sim = sim_of(d, Some(Vec3::splat(0.5)));
        let born = drawn(&sim);
        let expected = if lit_at_birth { HALF_LIT } else { GREY };
        assert_eq!(born.truncate(), Vec3::splat(expected));
        sim.set_environment_light(Some(Vec3::ONE));
        advance_simulator(&mut sim, 1.0);
        assert_eq!(drawn(&sim), born);
    }
}

// The relight follows the 0x0B step, so only the step's alpha survives it.
#[test]
fn relight_replaces_the_colour_transform_step_but_not_its_alpha() {
    const TEN_BYTES_DOWN: i16 = -10 << 8;
    let mut d = relit_def();
    d.color_transform = Some([TEN_BYTES_DOWN; 4]);
    d.color_transform_applier = true;
    let mut sim = sim_of(d, Some(Vec3::splat(0.5)));
    for step in 1..=3 {
        advance_simulator(&mut sim, 1.0);
        let p = &sim.generators[0].particles[0];
        assert_eq!(p.rgb, Vec3::splat(HALF_LIT));
        let alpha = p.color_transform.and_then(|ct| ct.alpha).unwrap();
        assert_eq!((alpha * 255.0).round(), 255.0 - 10.0 * step as f32);
    }
}

// The colour track follows the relight: it replaces its channel, from the unlit colour on.
#[test]
fn colour_track_replaces_the_relit_channel_from_the_unlit_colour() {
    let mut sim = sim_of(relit_def(), Some(Vec3::splat(0.5)));
    sim.generators[0].tracks.color[0] = Some(KeyFrameTrack {
        points: vec![(0.0, 0.1), (1.0, 0.9)],
        curve: KeyFrameCurve::Linear,
    });
    advance_simulator(&mut sim, 1.0);
    assert_eq!(drawn(&sim).truncate(), Vec3::new(GREY, HALF_LIT, HALF_LIT));
}

#[test]
fn light_change_below_one_colour_byte_does_not_rebuild_the_mesh() {
    // Each update emits one more element, so only the first one is compared.
    let first = |sim: &ParticleSimulator| {
        let mut key = key(sim);
        if let MeshKey::Live { particles, .. } = &mut key {
            particles.truncate(1);
        }
        key
    };
    let mut sim = sim_of(relit_def(), Some(Vec3::splat(0.5)));
    // An element is not drawn in the update that emits it.
    advance_simulator(&mut sim, 1.0);
    let built = first(&sim);
    assert!(matches!(&built, MeshKey::Live { particles, .. } if particles.len() == 1));
    sim.set_environment_light(Some(Vec3::splat(0.501)));
    advance_simulator(&mut sim, 1.0);
    assert!(!needs_rebuild(&built, &first(&sim)));
    sim.set_environment_light(Some(Vec3::splat(0.6)));
    advance_simulator(&mut sim, 1.0);
    assert!(needs_rebuild(&built, &first(&sim)));
}
