//! Position tracks on shipped data (docs/particle-position-track-spec-20261206.md).

use super::*;
use ffxi_dat::particle_gen::KeyFrameCurve;

// Foret de Hennetiel (zone 262) model file; `nam4` starts the 4bl1 wave generator.
const HENNETIEL_MODEL_FILE: &str = "ROM9/0/9.DAT";
const WAVE: [u8; 4] = *b"4bl1";
const WAVE_X_TRACK: [u8; 4] = *b"b4px";
// The reference's 4bl1 element x by age in frames, from its particle census
// (docs/kuluu-check-0x039-fk50111-impl-nam4-w90-20261206.json, case "nam4 start").
const REFERENCE_X_BY_AGE: [(f32, f32); 3] = [(10.0, -479.97), (168.0, -470.5), (356.0, -450.85)];
// The steepest part of the curve moves about 0.11 yalm per frame, so this allows a one-frame
// census skew.
const X_TOLERANCE: f32 = 0.15;

// 4bl1 starts at its base x -480 and eases toward base + 30.88 along `b4px`. Replacing the
// channel with the absolute key would end near +30, and linear interpolation would lead the
// reference by several yalms mid-segment.
#[test]
fn hennetiel_wave_follows_the_reference_eased_offset() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let bytes = std::fs::read(root.root().join(HENNETIEL_MODEL_FILE))
        .expect("the install holds the zone 262 model file");
    let (_schedulers, assets, _cameras) = crate::scheduler_runtime::parse_action_bytes(&bytes);
    let (&(dir, _), def) = assets
        .particle_defs_by_dir
        .iter()
        .find(|((_, name), _)| *name == WAVE)
        .expect("the zone 262 model file declares 4bl1");
    assert_eq!(def.position_x_track, Some(WAVE_X_TRACK));
    assert_eq!(def.position_track_curves[0], KeyFrameCurve::Eased);

    let mut g = live(*def, def.max_life_frames);
    g.tracks = GeneratorTracks::resolve(def, dir, &assets, None);
    g.vel_basis = WORLD_PARTICLE_VEL_BASIS;
    g.setup_position = Vec3::from_array(def.base_position);
    emit(&mut g, def.max_life_frames);
    for (age, want) in REFERENCE_X_BY_AGE {
        g.particles[0].age_frames = age;
        let p = &g.particles[0];
        let x = track_position(&g, p, particle_progress(p)).x;
        assert!(
            (x - want).abs() < X_TOLERANCE,
            "4bl1 x at age {age}: {x}, reference {want}"
        );
    }
}
