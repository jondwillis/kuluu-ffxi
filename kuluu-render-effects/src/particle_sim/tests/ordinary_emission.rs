//! The original ordinary countdown, lifetime draw and expiry for qualified scheduled generators
//! (docs/item-use-particle-lifetime-observations.json, item-use-pie-generator-window-observations.json,
//! item-use-rate-track-observations.json, routine-stage-emission-window-observations-20261222.json
//! and burst-count-hos2-pik3-implement-084c-w525-20261225.json).

use super::*;
use crate::scheduler_runtime::parse_action_bytes;
use ffxi_dat::particle_gen::{ParticleRateTrack, ParticleResourceScope};

fn ordinary_def(life: f32, period: f32) -> ParticleGeneratorDef {
    ParticleGeneratorDef {
        resource_scope: ParticleResourceScope::Ordinary,
        ..def(life, period, 0)
    }
}

fn item_tier() -> ActionAssets {
    ActionAssets::default()
}

/// A generator with the ordinary clock and an explicit window, as the example contracts state it.
fn ordinary(def: ParticleGeneratorDef, window: f32) -> LiveGenerator {
    let clock = OrdinaryEmission::for_scheduled_stage(&def, *b"kir3", *b"up_i", 1, &item_tier())
        .expect("the ordinary item definition qualifies");
    let mut g = live(def, window);
    g.emission = EmissionClock::Ordinary(clock);
    g
}

fn countdown(g: &LiveGenerator) -> f32 {
    match &g.emission {
        EmissionClock::Ordinary(clock) => clock.countdown,
        EmissionClock::Legacy => panic!("ordinary clock expected"),
    }
}

/// Bursts per update for `updates` updates of `delta` frames.
fn bursts(g: &mut LiveGenerator, delta: f32, updates: usize) -> Vec<u32> {
    (0..updates)
        .map(|_| {
            let before = g.elements_emitted;
            advance_generator(g, delta);
            g.elements_emitted - before
        })
        .collect()
}

// regular_example: period 12, window 24, two-frame updates. Bursts at pre-update ages 0 and 12;
// none at 24, where the exclusive window end is reached.
#[test]
fn regular_updates_burst_at_ages_zero_and_twelve_only() {
    let mut g = ordinary(ordinary_def(36.0, 12.0), 24.0);
    let per_update = bursts(&mut g, 2.0, 14);
    let burst_ages: Vec<usize> = per_update
        .iter()
        .enumerate()
        .filter(|(_, &n)| n > 0)
        .map(|(i, _)| i * 2)
        .collect();
    assert_eq!(burst_ages, [0, 12]);
    assert!(per_update.iter().all(|&n| n <= 1));
    assert_eq!(countdown(&g), 0.0, "no subtraction at or past the window");
}

// long_update_example: period 1, window 24, 15-frame updates. The countdown is capped at 10 per
// update, and the second update's drain stops when the window budget reaches the age.
#[test]
fn long_updates_cap_the_countdown_and_stop_at_the_window_budget() {
    let mut g = ordinary(ordinary_def(36.0, 1.0), 24.0);
    assert_eq!(bursts(&mut g, 15.0, 1), [10]);
    assert_eq!(countdown(&g), 0.0);
    assert_eq!(bursts(&mut g, 15.0, 1), [9]);
    assert_eq!(countdown(&g), -1.0, "the negative remainder carries");
    assert_eq!(bursts(&mut g, 15.0, 1), [0]);
    assert_eq!(countdown(&g), -1.0);
    assert_eq!(g.age_frames, 45.0, "age advances by the full delta");
}

// A child generator's countdown keeps pace with its parent element's life in a long update, and
// the burst count stays that of a countdown that drops 10 frames.
#[test]
fn a_long_update_does_not_delay_a_childs_later_bursts() {
    let child = |period: f32| {
        let mut g = ordinary(ordinary_def(36.0, period), 1000.0);
        g.parent = Some((0, 0));
        g
    };
    let mut slow = child(100.0);
    assert_eq!(bursts(&mut slow, 15.0, 1), [1]);
    assert_eq!(countdown(&slow), 85.0);
    let mut fast = child(1.0);
    assert_eq!(bursts(&mut fast, 15.0, 2), [10, 10]);
    assert_eq!(countdown(&fast), 0.0);
}

// nonintegral_example: draining is strictly negative, so a zero countdown emits nothing.
#[test]
fn draining_stops_at_a_zero_or_positive_countdown() {
    let mut g = ordinary(ordinary_def(36.0, 1.0), 24.0);
    assert_eq!(bursts(&mut g, 2.5, 1), [3]);
    assert_eq!(countdown(&g), 0.5);
}

#[test]
fn ordinary_bursts_emit_one_more_than_the_encoded_count() {
    let def = ParticleGeneratorDef {
        particles_per_emission: 4,
        ..ordinary_def(41.0, 80.0)
    };
    let mut g = ordinary(def, 13.0);
    advance_generator(&mut g, 2.0);
    assert_eq!(g.particles.len(), 5);
}

// lifetime_contract: one draw strictly below the bound is added to the base life.
#[test]
fn ordinary_lives_draw_below_the_exclusive_bound() {
    let def = ParticleGeneratorDef {
        life_variance_frames: 6,
        ..ordinary_def(36.0, 1.0)
    };
    let mut g = ordinary(def, 1000.0);
    let mut lives = std::collections::BTreeSet::new();
    for _ in 0..200 {
        emit_ordinary(&mut g);
    }
    for p in &g.particles {
        assert_eq!(p.life_frames.fract(), 0.0);
        lives.insert(p.life_frames as u32);
    }
    assert_eq!(
        lives,
        (36..=41).collect::<std::collections::BTreeSet<u32>>()
    );
}

// regular_lifetime_tick: a particle expires once its remaining life is below one frame.
#[test]
fn ordinary_particles_expire_below_one_remaining_frame() {
    let mut g = ordinary(ordinary_def(36.0, 100.0), 1.0);
    advance_generator(&mut g, 1.0);
    assert_eq!(g.particles.len(), 1);
    advance_generator(&mut g, 34.5);
    assert_eq!(g.particles.len(), 1, "1.5 frames remain");
    advance_generator(&mut g, 1.0);
    assert!(g.particles.is_empty(), "0.5 frames remain");
}

#[test]
fn stopped_ordinary_generators_do_not_emit() {
    let mut g = ordinary(ordinary_def(36.0, 1.0), 24.0);
    g.stopped = true;
    assert_eq!(bursts(&mut g, 2.0, 3), [0, 0, 0]);
}

#[test]
fn unqualified_definitions_keep_the_legacy_clock() {
    let tier = item_tier();
    let qualifies = |def: &ParticleGeneratorDef, name: [u8; 4]| {
        OrdinaryEmission::for_scheduled_stage(def, name, *b"up_i", 24, &tier).is_some()
    };
    let base = ordinary_def(36.0, 12.0);
    assert!(qualifies(&base, *b"kir3"));
    assert!(!qualifies(&base, *b"~kir"), "special name");
    assert!(OrdinaryEmission::for_scheduled_stage(&base, *b"kir3", *b"up_i", 0, &tier).is_none());
    let variants = [
        ParticleGeneratorDef {
            resource_scope: ParticleResourceScope::Unknown,
            ..base
        },
        ParticleGeneratorDef {
            resource_scope: ParticleResourceScope::Environment,
            ..base
        },
        ParticleGeneratorDef {
            emission_variance: 2.0,
            ..base
        },
        ParticleGeneratorDef {
            life_variance_frames: -4,
            ..base
        },
        ParticleGeneratorDef {
            continuous: true,
            ..base
        },
        ParticleGeneratorDef {
            batched: true,
            ..base
        },
        ParticleGeneratorDef {
            auto_run: true,
            ..base
        },
        ParticleGeneratorDef {
            max_life_frames: 0.0,
            ..base
        },
        ParticleGeneratorDef {
            source_clock: ffxi_dat::particle_gen::ParticleSourceClock {
                window: 4,
                ..Default::default()
            },
            ..base
        },
        ParticleGeneratorDef {
            rate_track: Some(ParticleRateTrack {
                track: *b"k0gn",
                selector: 0,
                authored_initial_value: 12.0,
                qualified: false,
            }),
            ..base
        },
        ParticleGeneratorDef {
            rate_track: Some(ParticleRateTrack {
                track: *b"k0gn",
                selector: 1,
                authored_initial_value: 12.0,
                qualified: true,
            }),
            ..base
        },
    ];
    for def in variants {
        assert!(!qualifies(&def, *b"kir3"));
    }
}

// A missing track or a nonpositive sample at positive age blocks emission.
#[test]
fn a_missing_rate_track_blocks_emission_after_age_zero() {
    let def = ParticleGeneratorDef {
        rate_track: Some(ParticleRateTrack {
            track: *b"none",
            selector: 0,
            authored_initial_value: 12.0,
            qualified: true,
        }),
        ..ordinary_def(36.0, 5.0)
    };
    let mut g = ordinary(def, 141.0);
    let per_update = bursts(&mut g, 2.0, 10);
    assert_eq!(
        per_update[0], 1,
        "age zero keeps the source period and count"
    );
    assert!(per_update[1..].iter().all(|&n| n == 0));
    assert_eq!(
        countdown(&g),
        RATE_BLOCKED_COUNTDOWN - ORDINARY_COUNTDOWN_CAP_FRAMES.min(2.0)
    );
}

fn installed(file_id: u32) -> Option<ActionAssets> {
    let root = ffxi_dat::archive::open_test_install()?;
    let bytes = std::fs::read(root.resolve(file_id).ok()?.path_under(&root)).ok()?;
    Some(parse_action_bytes(&bytes).1)
}

const APPLE_PIE_EFFECT_FILE: u32 = 4938;
const POTION_EFFECT_FILE: u32 = 4942;

// kir3's 24-frame stage gives window 24, so regular two-frame updates burst at pre-update ages 0
// and 12.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn installed_pie_kir3_stops_at_the_window_boundary() {
    let Some(assets) = installed(APPLE_PIE_EFFECT_FILE) else {
        eprintln!("SKIP: needs a registered install");
        return;
    };
    let (_, def) = assets.particle_def_scoped(*b"up_i", b"kir3").unwrap();
    assert_eq!(def.resource_scope, ParticleResourceScope::Ordinary);
    assert_eq!((def.max_life_frames, def.life_variance_frames), (36.0, 6));
    assert_eq!(def.frames_per_emission, 12.0);
    assert_eq!(def.rate_track, None);
    let clock =
        OrdinaryEmission::for_scheduled_stage(def, *b"kir3", *b"up_i", 24, &assets).unwrap();
    let mut g = live(*def, routine_emit_window(def, 24));
    g.emission = EmissionClock::Ordinary(clock);
    let burst_ages: Vec<usize> = bursts(&mut g, 2.0, 20)
        .iter()
        .enumerate()
        .filter(|(_, &n)| n > 0)
        .map(|(i, _)| i * 2)
        .collect();
    assert_eq!(burst_ages, [0, 12]);
    assert!(g
        .particles
        .iter()
        .all(|p| (36.0..=41.0).contains(&p.life_frames)));
}

// item-use-rate-track-observations.json acceptance: kir0 resolves k0gn in the Potion tier; age 0
// keeps period 5, and the age-2 sample (between 18 and 20) gives interval 3, period 4, count 1.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn installed_potion_kir0_samples_its_rate_track() {
    let Some(assets) = installed(POTION_EFFECT_FILE) else {
        eprintln!("SKIP: needs a registered install");
        return;
    };
    let (_, def) = assets.particle_def_scoped(*b"poti", b"kir0").unwrap();
    assert_eq!(def.resource_scope, ParticleResourceScope::Ordinary);
    assert_eq!((def.max_life_frames, def.life_variance_frames), (36.0, 10));
    let rate = def.rate_track.unwrap();
    assert_eq!((rate.track, rate.authored_initial_value), (*b"k0gn", 12.0));
    assert!(rate.qualified);
    let clock =
        OrdinaryEmission::for_scheduled_stage(def, *b"kir0", *b"poti", 140, &assets).unwrap();
    let rate = clock.rate.as_ref().unwrap();
    assert!(rate.curve.is_some(), "k0gn resolves in kir0's directory");
    assert_eq!(rate.initial, 0.0, "the clone uses the encoded count");
    let mut g = live(*def, routine_emit_window(def, 140));
    assert_eq!(g.emit_window_frames, 140.0);
    g.emission = EmissionClock::Ordinary(clock);
    assert_eq!(bursts(&mut g, 2.0, 1), [1]);
    let EmissionClock::Ordinary(clock) = &g.emission else {
        unreachable!()
    };
    assert_eq!((clock.period, clock.countdown), (5.0, 3.0));
    advance_generator(&mut g, 2.0);
    let EmissionClock::Ordinary(clock) = &g.emission else {
        unreachable!()
    };
    assert_eq!((clock.period, clock.count), (4.0, 0));
    // No burst at or after pre-update age 140.
    let late = bursts(&mut g, 2.0, 100);
    let last_burst_age = late
        .iter()
        .rposition(|&n| n > 0)
        .map(|i| 4 + i * 2)
        .unwrap();
    assert!(last_burst_age < 140, "last burst at age {last_burst_age}");
}

/// The index of the update of each burst over live updates of `steps` frames.
fn burst_updates(g: &mut LiveGenerator, steps: &[f32]) -> Vec<usize> {
    let mut updates = Vec::new();
    for (i, &step) in steps.iter().enumerate() {
        if bursts(g, step, 1)[0] > 0 {
            updates.push(i);
        }
    }
    updates
}

// Falling Star `hos2` (ROM/263/44.DAT, an item stage): duration 4, period 1, three per burst. The
// reference creates six elements in each of its first two updates and no more. The steps are the
// first live updates of recorded Kuluu casts, which held 15 elements with a window of 5.
#[test]
fn falling_star_hos2_stops_at_its_authored_duration() {
    let def = ParticleGeneratorDef {
        particles_per_emission: 2,
        life_variance_frames: 16,
        ..ordinary_def(58.0, 1.0)
    };
    for steps in [
        [2.0f32, 2.0, 2.0, 2.0],
        [2.0, 1.91, 2.08, 2.04],
        [2.0, 2.1, 1.89, 2.1],
        [1.9, 1.95, 2.06, 1.93],
    ] {
        let clock =
            OrdinaryEmission::for_scheduled_stage(&def, *b"hos2", *b"shoo", 4, &item_tier())
                .expect("hos2 qualifies");
        let mut g = live(def, routine_emit_window(&def, 4));
        g.emission = EmissionClock::Ordinary(clock);
        let per_update: Vec<u32> = steps
            .iter()
            .map(|&step| bursts(&mut g, step, 1)[0])
            .collect();
        assert_eq!(per_update, [6, 6, 0, 0], "steps {steps:?}");
    }
}

// Shell `yur1`: duration 10, period 150. One element is the parent of every `yur0` birth.
#[test]
fn shell_yur1_bursts_once() {
    let def = ordinary_def(140.0, 150.0);
    for delta in [1.9f32, 2.0, 2.1] {
        let clock =
            OrdinaryEmission::for_scheduled_stage(&def, *b"yur1", *b"shel", 10, &item_tier())
                .expect("yur1 qualifies");
        let mut g = live(def, routine_emit_window(&def, 10));
        g.emission = EmissionClock::Ordinary(clock);
        assert_eq!(bursts(&mut g, delta, 6), [1, 0, 0, 0, 0, 0]);
    }
}

// Clarion Call (DAT 4692) stages outside an item task graph, as
// (stage duration, period, bursts): `fl02`, `fl01`, `dst1` and `ahy0`. The reference holds these
// burst counts (element ages and child instances).
#[test]
fn a_routine_stage_window_ends_at_its_authored_duration() {
    for (duration, period, expected) in [(10, 5.0, 2), (6, 2.0, 3), (3, 2.0, 2), (15, 15.0, 2)] {
        let def = ordinary_def(85.0, period);
        let clock =
            OrdinaryEmission::for_scheduled_stage(&def, *b"ahy0", *b"brd_", duration, &item_tier())
                .expect("a routine stage without a rate track qualifies");
        let mut g = live(def, routine_emit_window(&def, duration));
        g.emission = EmissionClock::Ordinary(clock);
        assert_eq!(
            bursts(&mut g, 2.0, 16).iter().sum::<u32>(),
            expected,
            "duration {duration}, period {period}"
        );
    }
}

/// The `p3gn` curve of Protect III (ROM/11/7.DAT) and of Shell III (ROM/11/12.DAT).
fn pik3_curve(high: f32, low: f32) -> KeyFrameTrack {
    KeyFrameTrack {
        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
        points: vec![
            (0.0, 0.0),
            (1e-7, high),
            (0.232, high),
            (0.582, low),
            (1.0, 1.0),
        ],
    }
}

// Protect III `pik3`: stage 90, authored period 8, rate 30 at first. The reference holds elements
// of ages 4, 6, 10, 12, 16, 18 .. 28: interval 60 / 30 = 2, so one burst every 3 frames, also
// when the client steps by a fraction more or less than one reference tick.
#[test]
fn a_scheduled_rate_track_sets_the_period_at_every_frame_step() {
    let mut tier = item_tier();
    tier.keyframes.insert(*b"p3gn", pik3_curve(30.0, 12.0));
    let def = ParticleGeneratorDef {
        rate_track: Some(ParticleRateTrack {
            track: *b"p3gn",
            selector: 0,
            authored_initial_value: 7.0,
            qualified: true,
        }),
        ..ordinary_def(1000.0, 8.0)
    };
    for delta in [0.5f32, 0.99, 1.01, 1.9, 1.999, 2.0, 2.001, 2.1, 4.0] {
        let clock =
            OrdinaryEmission::for_scheduled_stage(&def, *b"pik3", *b"prot", 90, &tier).unwrap();
        let mut g = live(def, routine_emit_window(&def, 90));
        g.emission = EmissionClock::Ordinary(clock);
        let early = bursts(&mut g, delta, (18.0 / delta).round() as usize);
        let early: u32 = early.iter().sum();
        assert!(
            (6..=7).contains(&early),
            "delta {delta}: {early} bursts in 18 frames"
        );
    }
}

// Protect III `pik3` (ROM/11/7.DAT): the reference bursts at pre-update ages 0, 4, 6, 10, 12, 16, 18,
// 22, 24 and 28. The rate clamps the first authored wait at age 2. The steps after the first are
// those of recorded Kuluu casts, where a first step under 2 frames moved each later burst one
// update early.
#[test]
fn protect_iii_pik3_keeps_the_reference_birth_ticks_after_a_short_first_step() {
    let mut tier = item_tier();
    tier.keyframes.insert(*b"p3gn", pik3_curve(30.0, 12.0));
    let def = ParticleGeneratorDef {
        rate_track: Some(ParticleRateTrack {
            track: *b"p3gn",
            selector: 0,
            authored_initial_value: 7.0,
            qualified: true,
        }),
        ..ordinary_def(1000.0, 8.0)
    };
    let tail = [2.03f32; 6];
    for head in [
        [2.0f32; 9],
        [1.95, 2.094, 1.985, 2.093, 1.92, 2.09, 1.96, 2.11, 1.96],
        [1.9, 2.031, 2.083, 1.955, 2.06, 1.98, 2.1, 2.02, 2.12],
    ] {
        let clock =
            OrdinaryEmission::for_scheduled_stage(&def, *b"pik3", *b"prot", 90, &tier).unwrap();
        let mut g = live(def, routine_emit_window(&def, 90));
        g.emission = EmissionClock::Ordinary(clock);
        let steps = [&head[..], &tail[..]].concat();
        assert_eq!(
            burst_updates(&mut g, &steps),
            [0, 2, 3, 5, 6, 8, 9, 11, 12, 14],
            "steps {steps:?}"
        );
    }
}

// The white-magic casting generator `eis4`/`ge42` (stage 50, period 10): the reference bursts five
// times. A live client steps by a little under or over two frames, which must not add the burst due
// on the window's last frame; an odd window keeps the burst due on it.
#[test]
fn a_fractional_frame_step_bursts_as_the_whole_tick_reference_does() {
    for delta in [1.9f32, 1.999, 2.0, 2.001, 2.1] {
        for (duration, period, expected) in [(50, 10.0, 5), (15, 15.0, 2)] {
            let def = ordinary_def(85.0, period);
            let mut g = live(def, routine_emit_window(&def, duration));
            g.emission = EmissionClock::Ordinary(
                OrdinaryEmission::for_scheduled_stage(
                    &def,
                    *b"ge42",
                    *b"eis4",
                    duration,
                    &item_tier(),
                )
                .expect("a routine stage without a rate track qualifies"),
            );
            assert_eq!(
                bursts(&mut g, delta, 40).iter().sum::<u32>(),
                expected,
                "delta {delta}, duration {duration}, period {period}"
            );
        }
    }
}

// Shell III `yur0` births sit at parent ages 0, 4, 8 in the reference
// (docs/shell-yura-spawn-side-and-birth-ticks-implement-084c-w84-20261224.json). The clone's first
// update takes exactly one reference tick, so each later burst falls due on a tick boundary.
#[test]
fn a_burst_due_on_a_tick_waits_for_the_next_update_at_a_fractional_step() {
    for delta in [1.97f32, 2.0, 2.03, 2.1] {
        let mut g = ordinary(ordinary_def(1000.0, 4.0), 140.0);
        assert_eq!(bursts(&mut g, 2.0, 1), [1]);
        assert_eq!(
            bursts(&mut g, delta, 6),
            [0, 1, 0, 1, 0, 1],
            "delta {delta}"
        );
    }
}

#[test]
fn a_child_keeps_its_birth_period_when_the_client_steps_over_a_tick() {
    let mut factory = child_factory(false);
    let ChildPayload::Draw(draw) = &mut factory.payload else {
        panic!("a drawn child");
    };
    draw.def = ordinary_def(1000.0, 4.0);
    let mut parent = live(def(140.0, 1.0e9, 0), f32::MAX);
    parent.emit_accum = 1.0e9;
    parent.child_factories.push(factory);
    let mut world = child_test_world(ParticleSimulator {
        generators: vec![parent],
        ..default()
    });
    for _ in 0..7 {
        tick_world(&mut world, 2.03 / ROUTINE_FPS);
    }
    let sim = world.resource::<ParticleSimulator>();
    let ages: Vec<u32> = sim.generators[1]
        .particles
        .iter()
        .map(|p| p.age_frames.round() as u32)
        .collect();
    assert_eq!(ages, [14, 10, 6, 2]);
}

// Shell III `yur0`, a 0x6A child: its clone has no window, so the 50 per second track never
// applies. The reference holds elements 4 frames apart, the authored period.
#[test]
fn a_generator_without_a_window_keeps_its_authored_period() {
    let mut child = ParticleGeneratorDef {
        rate_track: Some(ParticleRateTrack {
            track: *b"y0gn",
            selector: 0,
            authored_initial_value: 15.0,
            qualified: true,
        }),
        ..ordinary_def(1000.0, 4.0)
    };
    child.init_velocity = [0.0; 3];
    let mut factory = child_factory(false);
    let ChildPayload::Draw(draw) = &mut factory.payload else {
        panic!("a drawn child");
    };
    draw.def = child;
    draw.tracks.emission_rate = Some(pik3_curve(50.0, 50.0));
    let mut parent = live(def(140.0, 1.0e9, 0), f32::MAX);
    parent.emit_accum = 1.0e9;
    parent.child_factories.push(factory);
    let mut world = child_test_world(ParticleSimulator {
        generators: vec![parent],
        ..default()
    });
    for _ in 0..7 {
        tick_world(&mut world, 2.0 / ROUTINE_FPS);
    }
    let sim = world.resource::<ParticleSimulator>();
    let ages: Vec<u32> = sim.generators[1]
        .particles
        .iter()
        .map(|p| p.age_frames.round() as u32)
        .collect();
    assert_eq!(ages, [14, 10, 6, 2]);
}
