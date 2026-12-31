//! The strength track of a screen distortion.

use super::super::distortion_strength::Curve;
use super::*;

const LIFE: f32 = 100.0;
const AUTHORED: f32 = 0.02;

fn element_at(progress: f32) -> Particle {
    let mut g = live(def(LIFE, 1.0, 1), 0.0);
    emit(&mut g, LIFE);
    let mut p = g.particles.swap_remove(0);
    p.age_frames = progress * p.life_frames;
    p
}

#[test]
fn the_track_replaces_the_authored_offset_over_the_life() {
    // The rise, the peak and the end of dam0 in file 2970.
    let curve = Curve(Some(Some(KeyFrameTrack {
        points: vec![(0.0, 0.0), (0.225, 0.18), (1.0, 0.06)],
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
    })));
    for (progress, offset) in [(0.0, 0.0), (0.1125, 0.09), (0.225, 0.18), (1.0, 0.06)] {
        let at = curve.at(&element_at(progress), AUTHORED);
        assert!((at - offset).abs() < 1.0e-5, "{progress}: {at}");
    }
}

#[test]
fn an_absent_track_keeps_the_offset_and_a_lost_one_clears_it() {
    let p = element_at(0.5);
    assert_eq!(Curve(None).at(&p, AUTHORED), AUTHORED);
    assert_eq!(Curve(Some(None)).at(&p, AUTHORED), 0.0);
}
