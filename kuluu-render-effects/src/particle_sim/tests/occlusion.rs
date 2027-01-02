use super::*;
use crate::particle_sim::occlusion;
use ffxi_dat::particle_gen::OcclusionBox;
use kuluu_render_gfx::visible_share::ShareBox;

const GLOW: OcclusionBox = OcclusionBox {
    half_size: 0.2,
    gain: 1.0,
};

fn glow() -> LiveGenerator {
    let mut d = def(1000.0, 1.0, 1);
    d.occlusion_box = Some(GLOW);
    let mut g = live(d, f32::MAX);
    emit(&mut g, 1000.0);
    assert!(!g.particles.is_empty());
    g
}

/// What the hidden share leaves of the alpha of the first element.
fn factor(g: &LiveGenerator) -> f32 {
    let draw = particle_draw(g, &g.particles[0], &CelestialClock::default());
    draw_distance_alpha(g, &draw, Vec3::ZERO, Vec3::ZERO)
}

#[test]
fn an_element_draws_with_its_visible_share() {
    let mut g = glow();
    assert_eq!(factor(&g), 1.0, "no measurement, no change");
    occlusion::apply(&mut g, |_| Some(0.25));
    assert_eq!(factor(&g), 0.25);
}

#[test]
fn an_element_without_an_answer_takes_the_last_share_of_its_generator() {
    let mut g = glow();
    occlusion::apply(&mut g, |_| None);
    assert_eq!(factor(&g), 0.0);
    occlusion::apply(&mut g, |_| Some(0.5));
    g.particles[0].birth_order += 1;
    occlusion::apply(&mut g, |_| None);
    assert_eq!(factor(&g), 0.5);
}

#[test]
fn only_a_generator_with_the_command_asks_for_a_measurement() {
    let g = glow();
    let clock = CelestialClock::default();
    let asked: Vec<(_, ShareBox)> = occlusion::boxes(&g, &clock).collect();
    assert_eq!(asked.len(), g.drawn_elements().len());
    assert_eq!(asked[0].1.half_size, GLOW.half_size);
    let mut plain = glow();
    plain.def.occlusion_box = None;
    assert_eq!(occlusion::boxes(&plain, &clock).count(), 0);
    occlusion::apply(&mut plain, |_| Some(0.0));
    assert_eq!(factor(&plain), 1.0);
}
