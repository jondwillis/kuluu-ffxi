use super::*;

const OFFSET: f32 = -0.4;

fn drawn_offset(share: Option<f32>, large_target: bool) -> f32 {
    let skeleton = synthetic_skeleton();
    let mut scene = two_posed_actors(&skeleton);
    if !large_target {
        scene.target = scene.app.world_mut().spawn(Transform::default()).id();
    }
    let mut d = synthetic_attached_def();
    d.sort_offset = OFFSET;
    d.projection_bias = share.map(|share| [OFFSET, share]);
    fire_synthetic_stage(&mut scene.app, d, scene.caster, scene.target);
    scene.app.world().resource::<ParticleSimulator>().generators[0]
        .def
        .sort_offset
}

#[test]
fn the_height_of_the_target_scales_the_offset_by_the_share() {
    // The synthetic actor is 1.5 times as high as the unit height.
    let size = SYNTHETIC_BOX_HEIGHT / FIT_HEIGHT_DIVISOR;
    for (share, factor) in [
        (1.0, size),
        (0.0, size),
        (0.5, 1.0 + (size - 1.0) * 0.5),
        (-0.4, 1.0 - (size - 1.0) * 0.4),
    ] {
        let drawn = drawn_offset(Some(share), true);
        assert!((drawn - OFFSET * factor).abs() < 1.0e-5, "{share}: {drawn}");
    }
}

#[test]
fn the_offset_stays_without_the_command_or_a_skeleton() {
    assert_eq!(drawn_offset(None, true), OFFSET);
    assert_eq!(drawn_offset(Some(1.0), false), OFFSET);
}
