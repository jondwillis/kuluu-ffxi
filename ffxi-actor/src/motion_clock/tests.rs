use super::*;
use serde_json::Value;

fn readings(time: u32) -> ClockReadings {
    let time = MotionTimestamp(time);
    ClockReadings {
        sample: time,
        budget: time,
        reset: time,
    }
}

#[test]
fn premature_publication_preserves_history_and_timer_origin() {
    let mut clock = CappedMotionClock::new(MotionTimestamp(1000));
    let settings = CappedClockSettings::default();
    assert_eq!(
        clock.pacing_at(MotionTimestamp(1033), settings).unwrap(),
        PacingDecision::WaitOneMillisecond
    );
    assert_eq!(
        clock.publish(readings(1033), settings).unwrap_err(),
        ClockError::PacingRequired
    );
    assert_eq!(clock.history(), MotionClockHistory::default());
    assert_eq!(clock.last_reset, MotionTimestamp(1000));
    assert_eq!(clock.frame_counter, 0);
    assert_eq!(
        clock
            .publish(readings(1034), settings)
            .unwrap()
            .stored_delta,
        2.0
    );
}

#[test]
fn resetting_object_timing_retains_shared_history() {
    let settings = CappedClockSettings::default();
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    let first = clock.publish(readings(800), settings).unwrap();
    assert_eq!(first.stored_delta, 12.0);
    let history = clock.history();
    clock.reset_object(MotionTimestamp(2000));
    assert_eq!(clock.history(), history);
    let next = clock.publish(readings(2034), settings).unwrap();
    assert_eq!(next.frame_counter, 1);
    assert_eq!(next.whole_budget, 2);
    assert!(next.mean > 12.0);
    assert!(next.fractional_carry < 0.05);
    assert_eq!(
        CappedMotionClock::new(MotionTimestamp(2000)).history(),
        MotionClockHistory::default()
    );
}

#[test]
fn invalid_settings_never_mutate_clock_state() {
    for (settings, error) in [
        (
            CappedClockSettings {
                divisor: 21,
                rate_multiplier: 1.0,
            },
            ClockError::UnsupportedDivisor,
        ),
        (
            CappedClockSettings {
                divisor: 2,
                rate_multiplier: 0.0,
            },
            ClockError::InvalidMultiplier,
        ),
        (
            CappedClockSettings {
                divisor: 2,
                rate_multiplier: -1.0,
            },
            ClockError::InvalidMultiplier,
        ),
        (
            CappedClockSettings {
                divisor: 2,
                rate_multiplier: f32::NAN,
            },
            ClockError::InvalidMultiplier,
        ),
        (
            CappedClockSettings {
                divisor: 2,
                rate_multiplier: f32::INFINITY,
            },
            ClockError::InvalidMultiplier,
        ),
        (
            CappedClockSettings {
                divisor: 2,
                rate_multiplier: f32::MAX,
            },
            ClockError::ArithmeticOverflow,
        ),
        (
            CappedClockSettings {
                divisor: 2,
                rate_multiplier: f32::from_bits(1),
            },
            ClockError::ArithmeticOverflow,
        ),
    ] {
        let mut clock = CappedMotionClock::new(MotionTimestamp(0));
        assert_eq!(clock.publish(readings(1), settings).unwrap_err(), error);
        assert_eq!(clock.history(), MotionClockHistory::default());
        assert_eq!(clock.frame_counter, 0);
        assert_eq!(clock.fractional_carry, 0.0);
        assert_eq!(clock.last_reset, MotionTimestamp(0));
    }
}

#[test]
fn history_overflow_does_not_publish_a_partial_frame() {
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    let settings = CappedClockSettings {
        divisor: 2,
        rate_multiplier: 1e-30,
    };
    clock.publish(readings(u32::MAX), settings).unwrap();
    clock.reset_object(MotionTimestamp(0));
    let before = clock.clone();
    assert_eq!(
        clock.publish(readings(u32::MAX), settings).unwrap_err(),
        ClockError::ArithmeticOverflow
    );
    assert_eq!(clock.history(), before.history());
    assert_eq!(clock.last_reset, before.last_reset);
    assert_eq!(clock.frame_counter, before.frame_counter);
    assert_eq!(clock.fractional_carry, before.fractional_carry);
}

#[test]
fn simulation_budget_and_counter_remain_distinct() {
    let settings = CappedClockSettings::default();
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    clock.publish(readings(34), settings).unwrap();
    clock.publish(readings(68), settings).unwrap();
    let stall = clock.publish(readings(868), settings).unwrap();
    assert_eq!(stall.stored_delta, 13.0);
    assert_eq!(stall.whole_budget, 48);
    assert_eq!(stall.frame_counter, 3);
    assert_eq!(stall.raw_delta, 20.0);
    assert!(clock.history().samples().contains(&48.0));
}

#[test]
fn zero_stored_delta_still_yields_minimum_one_to_original_consumers() {
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    let output = clock
        .publish(
            readings(4),
            CappedClockSettings {
                divisor: 0,
                rate_multiplier: 1.0,
            },
        )
        .unwrap();
    assert_eq!(output.stored_delta, 0.0);
    assert_eq!(output.delta.effective(), 1.0);
    assert_eq!(output.whole_budget, 0);
    assert_eq!(output.frame_counter, 1);
}

fn float(value: &Value, key: &str) -> f32 {
    value[key].as_f64().unwrap() as f32
}
fn integer(value: &Value, key: &str) -> u32 {
    value[key].as_u64().unwrap() as u32
}
fn near(actual: f32, expected: f32, key: &str) {
    assert!(
        (actual - expected).abs() <= 1e-5,
        "{key}: {actual} != {expected}"
    );
}

#[test]
#[ignore = "Requires the explicit immutable original capped-clock report"]
fn recorded_original_clock_sequences() {
    let path = std::env::var_os("KULUU_CAPPED_CLOCK_REPORT")
        .expect("explicit original observation report");
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(
        ffxi_dat::resource_sha256(&bytes),
        "83e1fa537a0c1897c9d0fb2a4985d14ea8a9a574df5d0f142c7c27b7ad8f6ceb"
    );
    let report: Value = serde_json::from_slice(&bytes).unwrap();
    let mut frames = 0;
    let sequences = report["scenarios"].as_array().unwrap();
    assert_eq!(sequences.len(), 415);
    for sequence in sequences {
        let mut now = integer(sequence, "initial_now_ms");
        let mut clock = CappedMotionClock::new(MotionTimestamp(now));
        clock.history = MotionClockHistory {
            samples: std::array::from_fn(|i| sequence["initial_ring"][i].as_f64().unwrap() as f32),
            index: integer(sequence, "initial_ring_index") as usize,
        };
        clock.fractional_carry = float(sequence, "initial_carry");
        clock.frame_counter = integer(sequence, "initial_counter");
        for frame in sequence["frames"].as_array().unwrap() {
            let settings = CappedClockSettings {
                divisor: integer(frame, "divisor"),
                rate_multiplier: float(frame, "speed"),
            };
            let expected = &frame["output"];
            let planned: Vec<u32> = expected["time_reads"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u32)
                .collect();
            now = now.wrapping_add(integer(frame, "elapsed_ms"));
            if sequence["name"] == "distinct_provider_reads"
                && frame.get("budget_elapsed_ms").is_some()
            {
                now = planned[0];
            }
            let mut waits = 0;
            while clock.pacing_at(MotionTimestamp(now), settings).unwrap()
                == PacingDecision::WaitOneMillisecond
            {
                let before = clock.history();
                assert_eq!(
                    clock.publish(readings(now), settings).unwrap_err(),
                    ClockError::PacingRequired
                );
                assert_eq!(clock.history(), before);
                now = now.wrapping_add(1);
                waits += 1;
                assert!(waits < 10000);
            }
            assert_eq!(waits, integer(expected, "sleep_one"));
            assert_eq!(integer(expected, "sleep_zero"), 0);
            assert_eq!(now, planned[waits as usize]);
            let budget = planned[planned.len() - 2];
            let reset = *planned.last().unwrap();
            let actual = clock
                .publish(
                    ClockReadings {
                        sample: MotionTimestamp(now),
                        budget: MotionTimestamp(budget),
                        reset: MotionTimestamp(reset),
                    },
                    settings,
                )
                .unwrap();
            now = reset;
            for (key, value) in [
                ("published", actual.stored_delta),
                ("raw_delta", actual.raw_delta),
                ("mean", actual.mean),
                ("carry", actual.fractional_carry),
                ("getter", actual.delta.effective()),
            ] {
                near(value, float(expected, key), key);
            }
            assert_eq!(actual.whole_budget, integer(expected, "budget"));
            assert_eq!(actual.frame_counter, integer(expected, "counter"));
            assert_eq!(
                clock.history.index,
                integer(expected, "ring_index") as usize
            );
            assert_eq!(
                clock.history.samples,
                std::array::from_fn(|i| expected["ring"][i].as_f64().unwrap() as f32)
            );
            frames += 1;
        }
    }
    assert_eq!(frames, 2182);
    println!(
        "PASS {frames} original frames across {} sequences",
        sequences.len()
    );
}

#[test]
fn one_publication_advances_multiple_queues_without_duplicating_clock_history() {
    use crate::motion_queue::{MotionQueue, MotionRequest, MotionRole};
    use ffxi_dat::datid::DatId;
    use ffxi_dat::skel_anim::SkeletonAnimation;
    use std::collections::HashMap;
    use std::sync::Arc;

    let clip = Arc::new(SkeletonAnimation {
        id: DatId::from_str("idl0"),
        num_joints: 0,
        num_frames: 5,
        key_frame_duration: 1.0,
        key_frame_sets: HashMap::new(),
        channel_markers: HashMap::new(),
    });
    let role = MotionRole::try_from(0).unwrap();
    let mut queues = [MotionQueue::default(), MotionQueue::default()];
    for queue in &mut queues {
        queue
            .register(MotionRequest::new(role, clip.clone()))
            .unwrap();
    }
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    let frame = clock
        .publish(readings(34), CappedClockSettings::default())
        .unwrap();
    let history = clock.history();
    for queue in &mut queues {
        queue.update(frame.delta, true).unwrap();
        assert_eq!(queue.nodes(role).next().unwrap().key_clock, 1.0);
    }
    queues[0].reset();
    assert_eq!(clock.history(), history);
    assert_eq!(clock.frame_counter, 1);
    assert_eq!(queues[1].nodes(role).len(), 1);
}

/// Publishes host frames at `frame_ms` intervals from zero through the paced boundary.
fn paced_publications(frame_ms: f64, frames: u32) -> Vec<(u32, f32)> {
    let settings = CappedClockSettings::default();
    let mut clock = CappedMotionClock::new(MotionTimestamp(0));
    let mut published = Vec::new();
    for frame in 1..=frames {
        let now = MotionTimestamp((f64::from(frame) * frame_ms) as u32);
        if let Some(boundary) = clock.paced_boundary(now, settings).unwrap() {
            let delta = clock.publish(readings(boundary.0), settings).unwrap();
            published.push((boundary.0, delta.stored_delta));
        }
    }
    published
}

#[test]
fn a_fast_host_publishes_at_the_first_ready_millisecond() {
    let published = paced_publications(1000.0 / 60.0, 600);
    assert!(published.len() >= 290, "{} publications", published.len());
    for pair in published.windows(2) {
        assert_eq!(pair[1].0 - pair[0].0, 34, "{pair:?}");
    }
    assert!(published.iter().all(|&(_, delta)| delta == 2.0));
}

#[test]
fn a_slow_host_trails_its_frames_by_at_most_one_step() {
    let published = paced_publications(37.0, 300);
    assert_eq!(published.len(), 300);
    let last = published.last().unwrap().0;
    assert!((300 * 37 - last) <= 34, "boundary {last}");
    assert!(published.iter().all(|&(_, delta)| delta == 2.0));
}

#[test]
fn a_host_inside_the_step_waits() {
    let clock = CappedMotionClock::new(MotionTimestamp(1000));
    let settings = CappedClockSettings::default();
    assert_eq!(
        clock
            .paced_boundary(MotionTimestamp(1033), settings)
            .unwrap(),
        None
    );
    assert_eq!(
        clock
            .paced_boundary(MotionTimestamp(1050), settings)
            .unwrap(),
        Some(MotionTimestamp(1034))
    );
}
