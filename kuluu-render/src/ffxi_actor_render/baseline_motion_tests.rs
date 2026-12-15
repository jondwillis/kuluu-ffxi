use super::prepared_motion_tests::{actor_with_membership, clip, role};
use super::*;
use crate::actor_motion::MotionPublication;
use crate::actor_pose::MotionProducer;
use ffxi_actor::motion_clock::MotionClockFrame;
use ffxi_actor::motion_queue::{MotionNodeState, OriginalMotionDelta};

fn clips(ids: &[&str]) -> Arc<Vec<SkeletonAnimation>> {
    Arc::new(ids.iter().map(|id| (*clip(id)).clone()).collect())
}

fn baseline_actor(own: &[&str], battle: &[&str]) -> FfxiRenderActor {
    let mut actor = actor_with_membership(Some(vec![0]));
    actor.animations = clips(own);
    actor.battle_clips = clips(battle);
    actor.apply_motion_producer(MotionProducer::Baseline);
    assert!(
        actor.prepared_motions().is_some(),
        "baseline owns the actor"
    );
    actor
}

/// One pose pass with a fresh one-unit clock publication.
fn step(actor: &mut FfxiRenderActor, sequence: u64) {
    actor.prepared_publication = Some(MotionPublication {
        sequence,
        frame: MotionClockFrame {
            delta: OriginalMotionDelta::new(1.0).unwrap(),
            stored_delta: 1.0,
            raw_delta: 1.0,
            mean: 1.0,
            whole_budget: 1,
            fractional_carry: 0.0,
            frame_counter: sequence as u32,
        },
    });
    advance_actor_pose_standalone(actor, 1.0, None);
}

fn body(actor: &FfxiRenderActor) -> Vec<MotionNodeState> {
    actor.prepared_motions().unwrap().nodes(role(0)).collect()
}

fn body_clips(actor: &FfxiRenderActor) -> Vec<String> {
    body(actor)
        .iter()
        .map(|node| node.clip.as_str().to_string())
        .collect()
}

fn assert_no_native_layers(actor: &FfxiRenderActor) {
    assert!(
        actor.coordinator.animations.iter().all(Option::is_none),
        "baseline selection registers nothing into the native coordinator"
    );
}

#[test]
fn idle_requests_one_looping_node_per_selection() {
    let mut actor = baseline_actor(&["idl0", "run0"], &[]);
    for sequence in 1..=3 {
        step(&mut actor, sequence);
    }
    assert_eq!(
        body_clips(&actor),
        ["idl0"],
        "an unchanged selection asks once"
    );
    assert_eq!(body(&actor)[0].remaining_loops, 0, "idle loops");
    assert_eq!(actor.current_clip, Some((DatId::from_str("idl?"), false)));
    assert_eq!(actor.baseline_body_completed(), Some(false));
    assert_no_native_layers(&actor);
}

#[test]
fn travel_appends_the_gait_and_a_stop_returns_to_idle() {
    let mut actor = baseline_actor(&["idl0", "run0", "wlk0"], &[]);
    step(&mut actor, 1);
    actor.inputs = inputs_for_pose(PoseState::Run, false);
    step(&mut actor, 2);
    // The default one-unit fade lets the gait take full weight in one update, which retires idle.
    assert_eq!(body_clips(&actor), ["run0"]);
    actor.inputs = inputs_for_pose(PoseState::Walk, false);
    step(&mut actor, 3);
    assert_eq!(body_clips(&actor).last().unwrap(), "wlk0");
    actor.inputs = inputs_for_pose(PoseState::Idle, false);
    step(&mut actor, 4);
    assert_eq!(body_clips(&actor).last().unwrap(), "idl0");
    assert_no_native_layers(&actor);
}

#[test]
fn engaged_selection_resolves_the_battle_set() {
    let mut actor = baseline_actor(&["idl0"], &["btl0"]);
    step(&mut actor, 1);
    actor.inputs = inputs_for_pose(PoseState::Idle, true);
    step(&mut actor, 2);
    assert_eq!(
        body_clips(&actor).last().unwrap(),
        "btl0",
        "only the battle set ships the stance"
    );
    assert_eq!(actor.current_clip, Some((DatId::from_str("btl?"), true)));
    assert_no_native_layers(&actor);
}

#[test]
fn an_attack_plays_once_and_completes_through_retirement() {
    let mut actor = baseline_actor(&["idl0", "atk0"], &[]);
    step(&mut actor, 1);
    actor.action = Some(ActionPlayback {
        clip_id: DatId::from_str("atk0"),
        looping: false,
        remaining: 30.0,
        num_loops: Some(1),
        transition_in: 2.0,
        transition_out: 3.0,
        cast_pose: false,
        settle: None,
        authored_rate: None,
        item_preparation: false,
    });
    step(&mut actor, 2);
    let attack = *body(&actor).last().unwrap();
    assert_eq!(attack.clip.as_str(), "atk0");
    assert_eq!(
        attack.remaining_loops, 1,
        "an action plays its finite pass count"
    );
    let completed_at = (3..=12).find(|&sequence| {
        step(&mut actor, sequence);
        actor.baseline_body_completed() == Some(true)
    });
    assert!(completed_at.is_some(), "the attack node completes its pass");
    assert!(
        actor.action.is_some(),
        "the completed attack holds until its action ends"
    );
    for sequence in 13..=40 {
        step(&mut actor, sequence);
    }
    // The action timer ran out, so the idle request follows the completed attack.
    assert!(actor.action.is_none());
    assert_eq!(body_clips(&actor).last().unwrap(), "idl0");
    assert_no_native_layers(&actor);
}

#[test]
fn rest_plays_its_entry_once_then_loops_the_hold() {
    let mut actor = baseline_actor(&["idl0", "si00", "si10", "si20"], &[]);
    step(&mut actor, 1);
    actor.inputs = inputs_for_pose(PoseState::Sit, false);
    step(&mut actor, 2);
    let entry = *body(&actor).last().unwrap();
    assert_eq!(entry.clip.as_str(), "si00");
    assert_eq!(entry.remaining_loops, 1, "the rest entry is a one-shot");
    for sequence in 3..=12 {
        step(&mut actor, sequence);
    }
    let hold = *body(&actor).last().unwrap();
    assert_eq!(hold.clip.as_str(), "si10");
    assert_eq!(hold.remaining_loops, 0, "the rest hold loops");
}

#[test]
fn death_collapses_once_and_holds_the_corpse() {
    let mut actor = baseline_actor(&["idl0", "ded0", "cor0"], &[]);
    actor.routines = Arc::new(super::pose_resolution_tests::synth_death_routine(&[
        (b"ded?", 4, 0),
        (b"cor?", 2, 4),
    ]));
    step(&mut actor, 1);
    actor.inputs = inputs_for_pose(PoseState::Dead, false);
    step(&mut actor, 2);
    let collapse = *body(&actor).last().unwrap();
    assert_eq!(collapse.clip.as_str(), "ded0");
    assert_eq!(collapse.remaining_loops, 1, "the collapse plays once");
    for sequence in 3..=12 {
        step(&mut actor, sequence);
    }
    let corpse = *body(&actor).last().unwrap();
    assert_eq!(corpse.clip.as_str(), "cor0", "the corpse pose takes over");
    assert_no_native_layers(&actor);
}

#[test]
fn selection_requests_carry_action_timing_and_one_shot_counts() {
    let selection = MotionSelection {
        id: DatId::from_str("atk0"),
        is_idle: false,
        tier: PoseTier::Action,
        use_battle: true,
        action_just_ended: false,
        travel: actor_state::Direction::Forward,
        special_clip_id: None,
        engage_overlay: Vec::new(),
        one_shot_rest: false,
        fishing: None,
    };
    let action = ActionPlayback {
        clip_id: DatId::from_str("atk0"),
        looping: false,
        remaining: 3.0,
        num_loops: Some(2),
        transition_in: 5.0,
        transition_out: 6.0,
        cast_pose: false,
        settle: None,
        authored_rate: Some(0.5),
        item_preparation: false,
    };
    let request = baseline_motion::selection_request(&selection, Some(&action), 1.0);
    assert_eq!(
        (
            request.loops,
            request.incoming_duration,
            request.outgoing_duration,
            request.speed
        ),
        (2, 5.0, 6.0, 0.5)
    );
    let death = MotionSelection {
        tier: PoseTier::Death,
        ..selection.clone()
    };
    let request = baseline_motion::selection_request(&death, None, 1.0);
    assert_eq!((request.loops, request.incoming_duration), (1, 1.0));
    let gait = MotionSelection {
        tier: PoseTier::Locomotion,
        ..selection
    };
    assert_eq!(
        baseline_motion::selection_request(&gait, None, 1.5).loops,
        0
    );
}
