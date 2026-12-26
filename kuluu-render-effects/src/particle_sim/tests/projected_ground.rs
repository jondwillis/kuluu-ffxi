//! Projected elements whose ground blend is not additive (kuluu-next-8khjj).

use super::*;
use ffxi_dat::particle_gen::ParticleBlend;

/// The model of the West Ronfaure Planar Rift, ROM/263/55.DAT.
const PLANAR_RIFT_FILE: u32 = 52710;

/// The Planar Rift `pou0` darkens the ground with an alpha blend, so it needs the footprint too.
#[test]
fn every_ground_blend_takes_the_footprint() {
    for word in [0x42, 0x44, 0x46, 0x48] {
        let d = ParticleGeneratorDef {
            zone_projected: true,
            ground_blend_word: Some(word),
            blend: ParticleBlend::Blend,
            ..def(100.0, 1.0, 1)
        };
        let mut g = live(d, 0.0);
        projected::set_footprint(&mut g, Vec2::ONE, None, &CelestialClock::default());
        assert!(g.footprint.is_some(), "{word:#x}");
    }
    let mut plain = live(def(100.0, 1.0, 1), 0.0);
    projected::set_footprint(&mut plain, Vec2::ONE, None, &CelestialClock::default());
    assert!(plain.footprint.is_none());
}

/// The reference draw log orders the light `pou4` before the dark `pou0`.
#[test]
fn real_dat_planar_rift_disk_darkens_after_its_light() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let Some(bytes) = root
        .resolve(PLANAR_RIFT_FILE)
        .ok()
        .and_then(|loc| std::fs::read(loc.path_under(&root)).ok())
    else {
        return;
    };
    let assets = crate::scheduler_runtime::parse_action_bytes(&bytes).1;
    let named = |name: &[u8; 4]| assets.particle_defs[name];
    let (light, dark) = (named(b"pou4"), named(b"pou0"));
    assert!(light.zone_projected && dark.zone_projected);
    assert_eq!(light.ground_blend(), ParticleBlend::Additive);
    assert_eq!(dark.ground_blend(), ParticleBlend::Blend);
    assert!(light.chunk_rank < dark.chunk_rank);
    assert!(!named(b"pou3").zone_projected);
}
