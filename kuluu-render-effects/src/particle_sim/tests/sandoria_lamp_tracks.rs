use super::*;

// Northern San d'Oria (zone 231) ships its lamps in ROM/1/32.DAT, file id 331.
const NORTH_SANDORIA: u32 = 331;
const LAMP_DIRECTORY: [u8; 4] = *b"ligh";
// The lamp cluster at DAT (152.1, -4.58, -24.9): the glass mesh facing +z and the halo.
const GLASS: [u8; 4] = *b"sp37";
const HALO: [u8; 4] = *b"op33";
const LAMP_POSITION: [f32; 3] = [152.1, -4.58, -24.9];
const LAMP_RADIUS: f32 = 1.0;
const MINUTES_PER_DAY: f32 = 24.0 * 60.0;
const TOLERANCE: f32 = 0.01;

fn day_fraction(hour: u32, minute: u32) -> f32 {
    (hour * 60 + minute) as f32 / MINUTES_PER_DAY
}

fn lamp_def(bytes: &[u8], name: [u8; 4]) -> ParticleGeneratorDef {
    ffxi_dat::chunk::walk(bytes)
        .flatten()
        .filter(|c| {
            c.name == name
                && ffxi_dat::ChunkKind::from_u8(c.kind) == Some(ffxi_dat::ChunkKind::Generator)
        })
        .filter_map(|c| ParticleGeneratorDef::parse(c.data).ok().flatten())
        .find(|d| Vec3::from(d.base_position).distance(Vec3::from(LAMP_POSITION)) < LAMP_RADIUS)
        .expect("zone 231 places this lamp generator at the G8 lamp")
}

// The run sheet's DAT windows for the G8 lamp (docs/lock-bundle-8nbt-runsheet-20261202.md,
// section 13): the glass and halo alpha track is 1.0 until 06:23, falls to 0.02 at 07:38,
// is 0.0 at 17:31 and returns to 1.0 at 18:35, linear in between. The w90 trial saw Kuluu
// glass dark at 05:20-06:00 (kuluu-next-45l.7). The glass and halo take this track through
// op 0x3F, so it must read lit at 05:30 and partly faded at 06:30 and 18:30.
fn window_alpha(day: f32) -> f32 {
    let lit_until = day_fraction(6, 23);
    let faded_at = day_fraction(7, 38);
    let dark_until = day_fraction(17, 31);
    let relit_at = day_fraction(18, 35);
    const FADED: f32 = 0.02;
    if day <= lit_until || day >= relit_at {
        1.0
    } else if day < faded_at {
        1.0 - (1.0 - FADED) * (day - lit_until) / (faded_at - lit_until)
    } else if day <= dark_until {
        // The keys run from 0.02 at 07:38 to 0.0 at 17:31; the test times skip this span.
        FADED
    } else {
        (day - dark_until) / (relit_at - dark_until)
    }
}

#[test]
fn north_sandoria_lamp_glass_and_halo_follow_the_dat_window() {
    let Some(bytes) = zone_bytes(NORTH_SANDORIA) else {
        eprintln!("skipping: no retail DAT root (set FFXI_DAT_PATH)");
        return;
    };
    let Some(assets) = retail_assets(NORTH_SANDORIA) else {
        return;
    };
    for name in [GLASS, HALO] {
        let def = lamp_def(&bytes, name);
        assert!(
            def.tod_color_driven[TOD_ALPHA_CHANNEL],
            "{} multiplies its alpha by the time-of-day track",
            String::from_utf8_lossy(&name)
        );
        let tracks = GeneratorTracks::resolve(&def, LAMP_DIRECTORY, &assets, None);
        let track = tracks.tod_color[TOD_ALPHA_CHANNEL]
            .as_ref()
            .expect("the lamp's time-of-day alpha track resolves in its directory");
        for (hour, minute) in [(5, 30), (6, 30), (18, 30)] {
            let day = day_fraction(hour, minute);
            let sampled = track.sample(day);
            let expected = window_alpha(day);
            assert!(
                (sampled - expected).abs() < TOLERANCE,
                "{} at {hour:02}:{minute:02}: track {sampled} against the DAT window {expected}",
                String::from_utf8_lossy(&name)
            );
        }
        assert_eq!(track.sample(day_fraction(5, 30)), 1.0, "lit before dawn");
    }
}
