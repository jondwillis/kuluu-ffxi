//! Section-1 opcode 0x17: the Vana'diel day fraction sets the emission rate
//! (docs/generator-setup-0x17-clock-rate-reference-implement-084c-w511-20261225.json).

use super::*;

const NIGHT: f32 = 0.0;
const NOON: f32 = 0.5;
/// 20 elements per second is one element every 4 frames.
const NOON_RATE: f32 = 20.0;
const NOON_PERIOD_FRAMES: usize = 4;
const LIFE_FRAMES: f32 = 100.0;
const RUN_FRAMES: usize = 40;
const RUN_PERIODS: u32 = 10;

fn noon_track() -> KeyFrameTrack {
    KeyFrameTrack {
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
        points: vec![
            (0.0, 0.0),
            (0.4, 0.0),
            (0.45, NOON_RATE),
            (0.55, NOON_RATE),
            (0.6, 0.0),
            (1.0, 0.0),
        ],
    }
}

/// An auto-run zone generator that emits every other frame until its clock track says otherwise.
fn clock_rated(life: f32, day_fraction: f32) -> LiveGenerator {
    let mut d = def(life, 2.0, 0);
    d.clock_emission_rate_track = Some(*b"noon");
    let mut g = live(d, 0.0);
    g.auto_run = true;
    g.tracks.clock_emission_rate = Some(noon_track());
    g.emit_accum = g.def.frames_per_emission;
    g.day_fraction = day_fraction;
    g
}

fn run(g: &mut LiveGenerator, frames: usize) {
    for _ in 0..frames {
        advance(g, 1.0);
    }
}

#[test]
fn a_zero_clock_rate_blocks_even_the_first_emission() {
    let mut g = clock_rated(LIFE_FRAMES, NIGHT);
    run(&mut g, RUN_FRAMES);
    assert_eq!(g.elements_emitted, 0);

    // The same generator without the record emits at its header period.
    let mut plain = clock_rated(LIFE_FRAMES, NIGHT);
    plain.def.clock_emission_rate_track = None;
    plain.tracks.clock_emission_rate = None;
    run(&mut plain, RUN_FRAMES);
    assert!(plain.elements_emitted > 0);
}

#[test]
fn a_positive_clock_rate_replaces_the_header_period_and_count() {
    let mut g = clock_rated(LIFE_FRAMES, NOON);
    g.def.particles_per_emission = 3;
    run(&mut g, 1);
    assert_eq!(g.elements_emitted, 1, "the first update emits");
    assert_eq!(g.def.frames_per_emission, NOON_PERIOD_FRAMES as f32);
    assert_eq!(g.def.particles_per_emission, 0);
    run(&mut g, RUN_FRAMES);
    assert_eq!(g.elements_emitted, 1 + RUN_PERIODS);
}

// The parked wait drops to one period when the rate rises, and live elements keep their life
// when it falls.
#[test]
fn the_clock_opens_and_closes_emission_on_a_running_generator() {
    let mut g = clock_rated(LIFE_FRAMES, NIGHT);
    run(&mut g, RUN_FRAMES);
    g.day_fraction = NOON;
    run(&mut g, NOON_PERIOD_FRAMES + 1);
    assert!(g.elements_emitted > 0);

    g.day_fraction = NIGHT;
    let emitted = g.elements_emitted;
    run(&mut g, RUN_FRAMES);
    assert_eq!(g.elements_emitted, emitted);
    assert!(!g.particles.is_empty(), "live elements finish their life");
    run(&mut g, LIFE_FRAMES as usize + 1);
    assert!(g.particles.is_empty());
}

#[test]
fn a_named_clock_track_that_does_not_resolve_blocks_emission() {
    let mut g = clock_rated(LIFE_FRAMES, NOON);
    g.tracks.clock_emission_rate = None;
    run(&mut g, RUN_FRAMES);
    assert_eq!(g.elements_emitted, 0);
}

// A routine stage without a duration emits once on its first update, which the parked wait
// also blocks.
#[test]
fn a_zero_clock_rate_blocks_the_single_burst_of_a_zero_window() {
    for (day_fraction, elements) in [(NIGHT, 0), (NOON, 1)] {
        let mut g = clock_rated(LIFE_FRAMES, day_fraction);
        g.auto_run = false;
        run(&mut g, RUN_FRAMES);
        assert_eq!(g.elements_emitted, elements, "day fraction {day_fraction}");
    }
}

// Both rate handlers pull the wait down to the period on every update, so the random part that
// the last emission added never lasts.
#[test]
fn a_clock_rate_removes_the_random_part_of_the_wait() {
    const VARIANCE_FRAMES: f32 = 120.0;
    let mut g = clock_rated(LIFE_FRAMES, NOON);
    g.def.emission_variance = VARIANCE_FRAMES;
    run(&mut g, RUN_FRAMES + 1);
    assert_eq!(g.elements_emitted, 1 + RUN_PERIODS);
}

// The reference ends a generator when its age reaches the window, whether or not it emitted.
#[test]
fn a_window_that_ends_while_the_rate_is_zero_never_emits() {
    const WINDOW_FRAMES: usize = 10;
    for (silent_frames, elements) in [(WINDOW_FRAMES / 2, 1), (WINDOW_FRAMES, 0)] {
        let mut g = clock_rated(LIFE_FRAMES, NIGHT);
        g.auto_run = false;
        g.emit_window_frames = WINDOW_FRAMES as f32;
        run(&mut g, silent_frames);
        g.day_fraction = NOON;
        run(&mut g, RUN_FRAMES);
        assert_eq!(
            g.elements_emitted, elements,
            "{silent_frames} silent frames"
        );
    }
}

// The reference emits a life-0 or continuous element whenever none is live and never reads the
// wait there, so the clock rate does not reach those generators.
#[test]
fn a_clock_rate_does_not_block_untimed_generators() {
    let mut endless = clock_rated(0.0, NIGHT);
    run(&mut endless, RUN_FRAMES);
    assert_eq!(endless.particles.len(), 1);

    let mut continuous = clock_rated(LIFE_FRAMES, NIGHT);
    continuous.def.continuous = true;
    run(&mut continuous, RUN_FRAMES);
    assert_eq!(continuous.particles.len(), 1);
}

#[test]
fn the_simulator_hands_its_clock_to_each_generator() {
    let mut sim = ParticleSimulator::default();
    sim.generators.push(clock_rated(LIFE_FRAMES, NOON));
    sim.set_celestial_clock(CelestialClock {
        day_fraction: NIGHT,
        ..Default::default()
    });
    advance_simulator(&mut sim, 1.0);
    assert_eq!(sim.generators[0].elements_emitted, 0);
}

// Mount Zhayolm's crater smoke `kaz1` and glow `hne1` run for the whole weather but emit only
// around the two daily eruptions. The reference held one instance of each with no element at
// 02:54 and 18:30.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn installed_zhayolm_crater_emitters_follow_the_vanadiel_clock() {
    const ZHAYOLM_MODEL_FILE: &str = "ROM4/0/14.DAT";
    const MINUTES_PER_DAY: f32 = 24.0 * 60.0;
    let at = |hour: f32, minute: f32| (hour * 60.0 + minute) / MINUTES_PER_DAY;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let bytes = std::fs::read(root.root().join(ZHAYOLM_MODEL_FILE))
        .expect("the install holds the zone 61 model file");
    let (_schedulers, assets, _cameras) = crate::scheduler_runtime::parse_action_bytes(&bytes);
    for name in [*b"kaz1", *b"hne1"] {
        let def = *assets
            .particle_def(*b"kaza", &name)
            .expect("the zone 61 model file declares the emitter");
        assert_eq!(def.clock_emission_rate_track, Some(name));
        let emitted_at = |day_fraction: f32| {
            let mut g = live(def, 0.0);
            g.auto_run = true;
            g.tracks = GeneratorTracks::resolve(&def, *b"kaza", &assets, None);
            g.emit_accum = def.frames_per_emission;
            g.day_fraction = day_fraction;
            run(&mut g, RUN_FRAMES);
            g.elements_emitted
        };
        for quiet in [at(2.0, 54.0), at(9.0, 0.0), at(18.0, 30.0)] {
            assert_eq!(emitted_at(quiet), 0, "{name:?} at {quiet}");
        }
        for erupting in [at(1.0, 0.0), at(12.0, 45.0)] {
            assert!(emitted_at(erupting) > 0, "{name:?} at {erupting}");
        }
    }
}
