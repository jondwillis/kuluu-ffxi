use super::*;
use crate::ffxi_actor_render::baseline_motion_tests::{baseline_actor, step};
use crate::ffxi_actor_render::prepared_motion_tests::role;

const WORLD_ID: u32 = 17_170_432;

/// The seconds at which blinks start over `seconds` of 60 updates each.
fn starts(timer: &mut BlinkTimer, seconds: usize, status: u8) -> Vec<f32> {
    (1..=seconds * 60)
        .filter(|_| timer.advance(FRAME_RATE / 60.0, status))
        .map(|update| update as f32 / 60.0)
        .collect()
}

#[test]
fn the_first_blink_follows_two_seconds_and_later_gaps_spread_over_eight() {
    let blinks = starts(&mut BlinkTimer::new(WORLD_ID), 10_000, animation::NONE);
    assert_eq!(blinks[0], 121.0 / 60.0);
    let gaps: Vec<f32> = blinks.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(gaps.iter().all(|&gap| (0.016..=8.01).contains(&gap)));
    let mean = gaps.iter().sum::<f32>() / gaps.len() as f32;
    assert!((mean - 4.0).abs() < 0.2, "mean gap {mean}");
    let quarter = |low: f32| {
        let inside = gaps
            .iter()
            .filter(|&&gap| gap > low && gap <= low + 2.0)
            .count();
        inside as f32 / gaps.len() as f32
    };
    for low in [0.0, 2.0, 4.0, 6.0] {
        assert!((quarter(low) - 0.25).abs() < 0.04, "share above {low}");
    }
}

#[test]
fn a_schedule_repeats_for_one_actor_and_differs_between_actors() {
    let run = |id| starts(&mut BlinkTimer::new(id), 100, animation::ATTACK);
    assert_eq!(run(WORLD_ID), run(WORLD_ID));
    assert_ne!(run(WORLD_ID), run(WORLD_ID + 1));
}

#[test]
fn death_healing_synthesis_and_an_event_hold_stop_the_countdown() {
    for status in [animation::DEATH, animation::HEALING, animation::SYNTH] {
        let mut timer = BlinkTimer::new(WORLD_ID);
        assert!(starts(&mut timer, 20, status).is_empty());
        assert_eq!(timer.remaining, FIRST_BLINK_FRAMES, "status {status}");
    }
    let mut timer = BlinkTimer::new(WORLD_ID);
    timer.set_held(true);
    assert!(starts(&mut timer, 20, animation::NONE).is_empty());
    timer.set_held(false);
    assert_eq!(starts(&mut timer, 3, animation::NONE)[0], 121.0 / 60.0);
}

#[test]
fn a_routine_hold_starts_no_blink_but_keeps_drawing_gaps() {
    let mut timer = BlinkTimer::new(WORLD_ID);
    timer.set_routine_held(true);
    assert!(starts(&mut timer, 20, animation::NONE).is_empty());
    assert_ne!(timer.remaining, FIRST_BLINK_FRAMES);
    let mut open = BlinkTimer::new(WORLD_ID);
    let before = starts(&mut open, 20, animation::NONE).len();
    assert!(before > 0);
    timer.set_routine_held(false);
    assert_eq!(
        starts(&mut timer, 20, animation::NONE),
        starts(&mut open, 20, animation::NONE),
        "the held timer drew the same gaps"
    );
}

#[test]
fn an_actor_blinks_when_idle_fighting_seated_fishing_or_mounted() {
    for status in [
        animation::NONE,
        animation::ATTACK,
        animation::CHOCOBO,
        animation::SIT,
        animation::RANGED,
        animation::FISHING_START,
        animation::MOUNT,
    ] {
        assert!(blinks_in_status(status), "status {status}");
    }
    assert!(!blinks_in_status(2));
    assert!(!blinks_in_status(84));
}

#[test]
fn a_blink_plays_once_on_its_own_role_and_leaves_the_body_alone() {
    let mut actor = baseline_actor(&["idl0", "eye3"], &[]);
    let nodes = |actor: &FfxiRenderActor, index| -> Vec<(String, i32)> {
        actor
            .prepared_motions()
            .unwrap()
            .nodes(role(index))
            .map(|node| (node.clip.as_str().to_string(), node.requested_loops))
            .collect()
    };
    let mut seen = 0;
    let mut playing = false;
    for sequence in 1..=2_000 {
        step(&mut actor, sequence);
        assert_eq!(nodes(&actor, 0), [("idl0".to_string(), 0)]);
        let eyes = nodes(&actor, BLINK_ROLE);
        assert!(eyes.iter().all(|node| *node == ("eye3".to_string(), 1)));
        if !playing && !eyes.is_empty() {
            seen += 1;
        }
        playing = !eyes.is_empty();
    }
    assert!((8..=40).contains(&seen), "{seen} separate blinks");
}

#[test]
fn a_model_without_the_clip_keeps_the_role_empty() {
    let mut actor = baseline_actor(&["idl0"], &[]);
    for sequence in 1..=1_000 {
        step(&mut actor, sequence);
        assert_eq!(
            actor
                .prepared_motions()
                .unwrap()
                .nodes(role(BLINK_ROLE))
                .count(),
            0
        );
    }
}
