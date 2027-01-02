use super::prepared_motion_tests::{actor_with_membership, clip, role};
use super::*;
use crate::actor_motion::MotionPublication;
use crate::actor_pose::MotionProducer;
use ffxi_actor::motion_clock::MotionClockFrame;
use ffxi_actor::motion_queue::{MotionNodeState, OriginalMotionDelta};

fn clips(ids: &[&str]) -> Arc<Vec<SkeletonAnimation>> {
    Arc::new(ids.iter().map(|id| (*clip(id)).clone()).collect())
}

pub(super) fn baseline_actor(own: &[&str], battle: &[&str]) -> FfxiRenderActor {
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
pub(super) fn step(actor: &mut FfxiRenderActor, sequence: u64) {
    locked_step(actor, sequence, false);
}

/// [`step`] with the actor's animation lock held or free.
fn locked_step(actor: &mut FfxiRenderActor, sequence: u64, locked: bool) {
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
    super::test_support::advance_actor_pose_standalone_locked(actor, 1.0, locked);
}

/// One drawn frame at 30 frames per second: two queue units, one skeleton frame.
pub(super) fn frame(actor: &mut FfxiRenderActor, sequence: &mut u64) {
    *sequence += 1;
    actor.prepared_publication = Some(MotionPublication {
        sequence: *sequence,
        frame: MotionClockFrame {
            delta: OriginalMotionDelta::new(2.0).unwrap(),
            stored_delta: 2.0,
            raw_delta: 2.0,
            mean: 2.0,
            whole_budget: 2,
            fractional_carry: 0.0,
            frame_counter: *sequence as u32,
        },
    });
    super::test_support::advance_actor_pose_standalone_locked(actor, 1.0, false);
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

// A mob that spawns engaged and ships no `btl?` clip has no motion, so its body is not drawn. Once
// it has played `idl0`, a later engage leaves that clip in place and the body stays drawn.
#[test]
fn an_engaged_spawn_without_a_stance_clip_draws_no_body() {
    let mut actor = baseline_actor(&["idl0"], &[]);
    assert!(!actor.body_without_motion(), "no selection has run yet");
    actor.inputs = inputs_for_pose(PoseState::Idle, true);
    step(&mut actor, 1);
    step(&mut actor, 2);
    assert!(actor.body_without_motion());
    actor.inputs = inputs_for_pose(PoseState::Idle, false);
    step(&mut actor, 3);
    assert!(!actor.body_without_motion());
    actor.inputs = inputs_for_pose(PoseState::Idle, true);
    step(&mut actor, 4);
    assert!(!actor.body_without_motion());
}

#[test]
fn an_engaged_spawn_with_a_stance_clip_draws_its_body() {
    let mut actor = baseline_actor(&["idl0", "btl0"], &[]);
    actor.inputs = inputs_for_pose(PoseState::Idle, true);
    step(&mut actor, 1);
    assert!(!actor.body_without_motion());
}

#[test]
fn travel_appends_the_gait_and_a_stop_returns_to_idle() {
    let mut actor = baseline_actor(&["idl0", "run0", "wlk0"], &[]);
    step(&mut actor, 1);
    actor.inputs = inputs_for_pose(PoseState::Run, false);
    step(&mut actor, 2);
    assert_eq!(body_clips(&actor), ["idl0", "run0"]);
    // The base pick blend lasts 16 one-unit steps.
    for sequence in 3..=16 {
        step(&mut actor, sequence);
    }
    assert_eq!(body_clips(&actor), ["idl0", "run0"]);
    step(&mut actor, 17);
    assert_eq!(body_clips(&actor), ["run0"]);
    actor.inputs = inputs_for_pose(PoseState::Walk, false);
    step(&mut actor, 18);
    assert_eq!(body_clips(&actor).last().unwrap(), "wlk0");
    actor.inputs = inputs_for_pose(PoseState::Idle, false);
    step(&mut actor, 19);
    assert_eq!(body_clips(&actor).last().unwrap(), "idl0");
    assert_no_native_layers(&actor);
}

#[test]
fn an_upper_body_swing_that_plays_out_empties_its_slot_over_a_run_and_after_a_stop() {
    for (last_pose, gait) in [(PoseState::Run, "run0"), (PoseState::Idle, "idl0")] {
        let mut actor = baseline_actor(&["idl0", "run0"], &["atm1"]);
        actor.inputs = inputs_for_pose(PoseState::Run, true);
        step(&mut actor, 1);
        actor.begin_swing_motion(
            DatId::from_str("atm?"),
            CompletionMotion {
                local_clips: &[],
                duration_frames: 0.0,
                max_loops: 1,
                transition_in: HalfFrames::ZERO,
                transition_out: HalfFrames::ZERO,
                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        step(&mut actor, 2);
        let upper =
            |actor: &FfxiRenderActor| actor.prepared_motions().unwrap().nodes(role(1)).count();
        assert_eq!(upper(&actor), 1, "the swing takes the upper body");
        assert_eq!(body_clips(&actor).last().unwrap(), "run0");
        actor.inputs = inputs_for_pose(last_pose, true);
        // The action ends before the queue's half-rate clock completes the node.
        for sequence in 3..=30 {
            step(&mut actor, sequence);
        }
        let swing_left = actor
            .prepared_motions()
            .unwrap()
            .nodes(role(1))
            .any(|node| node.remaining_loops < 0);
        assert!(!swing_left, "no played-out swing stays over {gait}");
        assert_eq!(body_clips(&actor).last().unwrap(), gait);
    }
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

/// Chases at a walk while engaged, then stops, and returns the body clips and the last node's rate.
fn engaged_chase_then_stop(actor: &mut FfxiRenderActor) -> (Vec<String>, f32) {
    step(actor, 1);
    actor.inputs = inputs_for_pose(PoseState::Walk, true);
    actor.inputs.playback_rate = 0.78;
    step(actor, 2);
    actor.inputs = inputs_for_pose(PoseState::Idle, true);
    actor.inputs.playback_rate = 1.0;
    step(actor, 3);
    step(actor, 4);
    (body_clips(actor), body(actor).last().unwrap().speed)
}

// kuluu-next-w7r7.44: the reference held wlk0 on model 70 while the mob stood engaged, and went to
// idl0 when it disengaged.
#[test]
fn an_engaged_stop_without_a_stance_clip_keeps_the_gait_at_its_rate() {
    let mut actor = baseline_actor(&["idl0", "run0", "wlk0"], &[]);
    let (clips, speed) = engaged_chase_then_stop(&mut actor);
    assert_eq!(clips.last().unwrap(), "wlk0");
    assert_eq!(speed, 0.78, "the held gait keeps its last rate");
    actor.inputs = inputs_for_pose(PoseState::StrafeLeft, true);
    step(&mut actor, 5);
    assert_eq!(
        body_clips(&actor).last().unwrap(),
        "wlk0",
        "a missing side step keeps the gait"
    );
    actor.inputs = inputs_for_pose(PoseState::Idle, false);
    step(&mut actor, 6);
    assert_eq!(body_clips(&actor).last().unwrap(), "idl0");
    assert_no_native_layers(&actor);
}

// The slime 2431 and goblin rider 1249 cases: a model that resolves `btl?` takes it at the stop,
// and a mob that engages where it stands keeps `idl0`.
#[test]
fn an_engaged_stop_with_a_stance_clip_or_without_a_chase_is_unchanged() {
    let mut actor = baseline_actor(&["idl0", "run0", "wlk0"], &["btl0"]);
    let (clips, _) = engaged_chase_then_stop(&mut actor);
    assert_eq!(clips.last().unwrap(), "btl0");

    let mut actor = baseline_actor(&["idl0", "run0", "wlk0"], &[]);
    step(&mut actor, 1);
    actor.inputs = inputs_for_pose(PoseState::Idle, true);
    // Run out the base pick blend.
    for sequence in 2..=17 {
        step(&mut actor, sequence);
    }
    assert_eq!(body_clips(&actor), ["idl0"]);
}

#[test]
fn a_ridden_mount_asks_for_idle_and_walk_at_its_share_of_the_rider_rate() {
    let mut actor = baseline_actor(&["idl0", "wlk0"], &[]);
    actor.mount_clip_rate = 0.5;
    actor.inputs = inputs_for_pose(PoseState::Idle, false);
    step(&mut actor, 1);
    assert_eq!(body(&actor).last().unwrap().speed, 0.5);
    actor.inputs = inputs_for_pose(PoseState::Walk, false);
    actor.inputs.playback_rate = 1.2;
    step(&mut actor, 2);
    assert_eq!(body(&actor).last().unwrap().speed, 0.6);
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
        chain: [None; 2],
        elapsed: 0.0,
        yields_to_pick: false,
        holds_through_replay: false,
        yields_to_status: false,
        turn: false,
        unended_from: None,
        ends_on_sit_change: false,
        drawn: false,
        routine: None,
        clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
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
        in_battle: true,
        action_just_ended: false,
        travel: actor_state::Direction::Forward,
        special_clip_id: None,
        engage_overlay: Vec::new(),
        stage: None,
        one_shot_rest: false,
        one_pass_ended: false,
        shared_draw_ended: false,
        fishing: None,
        holds_gait: false,
        holds_base_pick: false,
        turn_over_draw: false,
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
        chain: [None; 2],
        elapsed: 0.0,
        yields_to_pick: false,
        holds_through_replay: false,
        yields_to_status: false,
        turn: false,
        unended_from: None,
        ends_on_sit_change: false,
        drawn: false,
        routine: None,
        clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
    };
    let request = baseline_motion::selection_request(&selection, Some(&action), 1.0);
    assert_eq!(
        (
            request.loops,
            request.incoming_duration,
            request.outgoing_duration,
            request.speed
        ),
        (2, 10.0, 12.0, 0.5)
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

/// The baseline pose of `loaded` after a few pose passes in `state`, with the body clip the queue
/// holds. With `clips` false the actor has no clips, so its queue stays empty and the pose is the
/// bind pose.
fn installed_baseline_pose(
    loaded: &LoadedActor,
    state: PoseState,
    clips: bool,
) -> (Vec<Mat4>, Vec<String>) {
    let mut actor = make_render_actor(loaded, 0, Vec::new(), 1, 0.0, 1.0);
    if !clips {
        actor.animations = Arc::new(Vec::new());
        actor.battle_clips = Arc::new(Vec::new());
    }
    actor.apply_motion_producer(MotionProducer::Baseline);
    assert!(
        actor.baseline_rejection().is_none(),
        "baseline admits {state:?}"
    );
    actor.inputs = inputs_for_pose(state, false);
    for sequence in 1..=6 {
        step(&mut actor, sequence);
    }
    assert_no_native_layers(&actor);
    (actor.world_pose().to_vec(), body_clips(&actor))
}

/// Bronze Sword is Hume M main-hand model 268. Its main block holds `pym1` and no standing parry.
#[test]
fn a_sword_load_carries_the_standing_parry_of_its_waist_block() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let dll =
        kuluu_render_core::dat_root::main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
    let sword = crate::look_resolver::equipment_dat_id(&dll, 6, 268, 1).expect("sword resolves");
    let loaded = load_pc(&root, 1, false, &[sword], None, Some(sword), None).expect("load Hume M");
    for id in ["pym1", "pyi6"] {
        assert!(
            loaded
                .battle_clips
                .iter()
                .any(|clip| clip.id.as_str() == id),
            "{id}"
        );
    }
}

#[test]
fn installed_bee_and_hume_idle_and_run_leave_the_bind_pose() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let bee = load_npc(&root, 1572).expect("load bee candidate model");
    let hume = load_pc(&root, 1, false, &[], None, None, None).expect("load Hume M");
    for (name, loaded) in [("bee", &bee), ("Hume M", &hume)] {
        let (bind, none) = installed_baseline_pose(loaded, PoseState::Idle, false);
        assert!(none.is_empty(), "{name}: no clips request nothing");
        for state in [PoseState::Idle, PoseState::Run] {
            let (pose, body) = installed_baseline_pose(loaded, state, true);
            assert!(
                !body.is_empty(),
                "{name} {state:?}: the queue holds a body clip"
            );
            assert_eq!(pose.len(), bind.len());
            assert!(pose.iter().all(Mat4::is_finite), "{name} {state:?}");
            let moved = pose
                .iter()
                .zip(&bind)
                .filter(|(posed, rest)| !posed.abs_diff_eq(**rest, 1e-3))
                .count();
            assert!(
                moved > pose.len() / 4,
                "{name} {state:?} ({body:?}): only {moved} of {} joints left the bind pose",
                pose.len()
            );
        }
    }
}

#[test]
fn playback_samples_report_the_prepared_queue_nodes() {
    let mut actor = baseline_actor(&["idl0", "atk0"], &[]);
    step(&mut actor, 1);
    let idle = actor.motion_playback();
    assert!(idle.stage.is_none());
    let layer = idle.layers.last().unwrap();
    assert_eq!(layer.slot, 0);
    assert_eq!(layer.clip.as_str(), "idl0");
    assert_eq!(layer.loop_limit, None, "idle loops without a limit");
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
        chain: [None; 2],
        elapsed: 0.0,
        yields_to_pick: false,
        holds_through_replay: false,
        yields_to_status: false,
        turn: false,
        unended_from: None,
        ends_on_sit_change: false,
        drawn: false,
        routine: None,
        clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
    });
    step(&mut actor, 2);
    let attack = actor.motion_playback();
    let layer = attack.layers.last().unwrap();
    assert_eq!(layer.clip.as_str(), "atk0");
    assert_eq!((layer.loop_limit, layer.loops_completed), (Some(1), 0));
    assert!(layer.blending, "the idle node still fades out");
    assert!(layer.extent > 0.0);
    let done = (3..=12).find(|&sequence| {
        step(&mut actor, sequence);
        actor.motion_playback().layers.iter().any(|layer| {
            layer.clip.as_str() == "atk0" && layer.finished && layer.loops_completed == 1
        })
    });
    assert!(done.is_some(), "the completed pass reports one loop");
}

#[test]
fn an_idle_selection_admits_a_hit_reaction_through_the_provider() {
    let mut actor = baseline_actor(&["idl0", "dfm0"], &[]);
    assert!(!actor.is_pose_idle(), "no selection is held yet");
    step(&mut actor, 1);
    assert!(actor.is_pose_idle(), "the idle loop admits a flinch");
    let flinch = actor.flinch_clip(true).expect("the model ships dfm?");
    actor.begin_completion_motion(
        flinch,
        CompletionMotion {
            local_clips: &[],
            duration_frames: 10.0,
            max_loops: 1,
            transition_in: HalfFrames::from_flinch_total(10.0),
            transition_out: HalfFrames::from_flinch_total(10.0),

            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        },
    );
    step(&mut actor, 2);
    assert!(!actor.is_pose_idle(), "the reaction owns the pose");
    let reaction = body(&actor)
        .into_iter()
        .find(|node| node.clip.as_str() == "dfm0")
        .expect("the reaction is queued on the body role");
    assert_eq!(reaction.requested_loops, 1);
}

#[test]
fn reaction_overlay_keeps_the_body_and_retires_on_its_own_role() {
    for (rear, guard, id, slot, loops, duration) in [
        (false, false, "dfi6", 5, 2, 24.0),
        (true, false, "dbi0", 5, 2, 24.0),
        (false, true, "gdi6", 6, 4, 16.0),
    ] {
        let mut actor = baseline_actor(&["idl0", "dfi6", "dbi0", "gdi6"], &[]);
        step(&mut actor, 1);
        let idle = body(&actor)[0].id;
        let motion = if guard {
            ReactionMotion::defend(
                loops,
                ffxi_dat::scheduler::DefendPose {
                    motion: ffxi_dat::scheduler::DefendMotion::Guard,
                    blend_in: 1.0,
                    animation_duration: duration,
                },
            )
        } else {
            ReactionMotion::flinch(3, None, loops, duration)
        };
        let hit = ReactionHit {
            moving: false,
            source_behind: rear,
        };
        assert!(actor.request_reaction(hit, motion));
        let overlay = actor
            .prepared_motions()
            .unwrap()
            .nodes(role(slot))
            .next()
            .unwrap();
        assert_eq!(overlay.clip.as_str(), id);
        assert_eq!(overlay.requested_loops, i32::from(loops));
        assert_eq!(overlay.outgoing_duration, duration);
        // Each synthetic clip spans four keys, or eight half frames per loop.
        let retirement = 1 + 8 * u64::from(loops) + duration as u64;
        for tick in 2..retirement {
            step(&mut actor, tick);
        }
        assert_eq!(actor.prepared_motions().unwrap().nodes(role(slot)).len(), 1);
        step(&mut actor, retirement);
        assert_eq!(body(&actor)[0].id, idle);
        assert_eq!(actor.prepared_motions().unwrap().nodes(role(slot)).len(), 0);
    }
}

fn queued_reactions(actor: &FfxiRenderActor) -> Vec<(String, usize)> {
    (0..7)
        .flat_map(|index| {
            actor
                .prepared_motions()
                .unwrap()
                .nodes(role(index))
                .map(move |node| (node.clip.as_str().to_owned(), index))
        })
        .filter(|(clip, _)| !clip.starts_with("idl"))
        .collect()
}

fn reaction_of(own: &[&str], hit: ReactionHit, motion: ReactionMotion) -> Vec<(String, usize)> {
    let mut actor = baseline_actor(own, &[]);
    step(&mut actor, 1);
    actor.request_reaction(hit, motion);
    queued_reactions(&actor)
}

fn flinch_from(side: ffxi_dat::scheduler::HitSide) -> ReactionMotion {
    let blend = ffxi_dat::scheduler::FlinchBlend {
        strength: 1.0,
        blend_in: 1.0,
        side,
    };
    ReactionMotion::flinch(3, Some(blend), 1, 8.0)
}

/// docs/charts/combat-flinch-clip-family.md, the rule table.
#[test]
fn a_flinch_picks_its_family_from_movement_and_side() {
    use ffxi_dat::scheduler::HitSide::{Back, BySource, Front};
    let own = ["idl0", "dfi6", "dbi6", "dfm1", "dbm1"];
    for (moving, side, source_behind, want) in [
        (false, BySource, false, "dfi6"),
        (false, BySource, true, "dbi6"),
        (false, Front, false, "dfi6"),
        (false, Front, true, "dfi6"),
        (false, Back, false, "dbi6"),
        (false, Back, true, "dbi6"),
        (true, BySource, false, "dfm1"),
        (true, BySource, true, "dfm1"),
        (true, Front, false, "dfm1"),
        (true, Front, true, "dfm1"),
        (true, Back, false, "dbm1"),
        (true, Back, true, "dbm1"),
    ] {
        let hit = ReactionHit {
            moving,
            source_behind,
        };
        assert_eq!(
            reaction_of(&own, hit, flinch_from(side)),
            [(want.to_owned(), 5)],
            "moving={moving} side={side:?} behind={source_behind}"
        );
    }
}

/// docs/charts/combat-flinch-clip-family.md, guard and parry.
#[test]
fn a_guard_or_parry_picks_its_family_from_movement() {
    use ffxi_dat::scheduler::DefendMotion::{Guard, Parry};
    let own = ["idl0", "gdi6", "gdm1", "pyi6", "pym1"];
    for (motion, moving, want) in [
        (Guard, false, ("gdi6", 6)),
        (Guard, true, ("gdm1", 5)),
        (Parry, false, ("pyi6", 6)),
        (Parry, true, ("pym1", 5)),
    ] {
        let pose = ffxi_dat::scheduler::DefendPose {
            motion,
            blend_in: 1.0,
            animation_duration: 8.0,
        };
        for source_behind in [false, true] {
            let hit = ReactionHit {
                moving,
                source_behind,
            };
            assert_eq!(
                reaction_of(&own, hit, ReactionMotion::defend(1, pose)),
                [(want.0.to_owned(), want.1)],
                "{motion:?} moving={moving}"
            );
        }
    }
}

#[test]
fn a_reaction_family_that_the_model_lacks_plays_nothing() {
    use ffxi_dat::scheduler::HitSide::BySource;
    for (own, moving) in [
        (["idl0", "dfm1", "dbm1"], false),
        (["idl0", "dfi0", "dbi0"], true),
    ] {
        for source_behind in [false, true] {
            let hit = ReactionHit {
                moving,
                source_behind,
            };
            assert_eq!(reaction_of(&own, hit, flinch_from(BySource)), []);
        }
    }
}

/// The influence the reference trace reports for `dfi6` at each reaction level, and the blend-in
/// of an authored stage (docs/melee-reaction-motion-20261217.json `strength`).
#[test]
fn a_flinch_moves_the_body_by_the_share_of_its_reaction_level() {
    for (level, authored, influence) in [
        (1, 1.0, 0.25),
        (2, 1.0, 0.5),
        (3, 1.0, 1.0),
        (7, 1.0, 1.0),
        (3, 0.5, 0.5),
    ] {
        let mut actor = baseline_actor(&["idl0", "dfi6"], &[]);
        step(&mut actor, 1);
        let blend = ffxi_dat::scheduler::FlinchBlend {
            strength: authored,
            blend_in: 1.0,
            side: ffxi_dat::scheduler::HitSide::BySource,
        };
        let motion = ReactionMotion::flinch(level, Some(blend), 2, 24.0);
        assert!(actor.request_reaction(ReactionHit::default(), motion));
        let node = actor
            .prepared_motions()
            .unwrap()
            .nodes(role(5))
            .next()
            .unwrap();
        assert_eq!(node.influence, influence, "level {level}");
        assert_eq!(node.ramp_remaining, 1.0);
        assert_eq!(node.outgoing_duration, 24.0);
    }
}

fn cast_action(clip: &str) -> ActionPlayback {
    ActionPlayback {
        clip_id: DatId::from_str(clip),
        looping: false,
        remaining: 30.0,
        num_loops: Some(1),
        transition_in: 2.0,
        transition_out: 3.0,
        cast_pose: false,
        settle: None,
        authored_rate: None,
        item_preparation: false,
        chain: [None; 2],
        elapsed: 0.0,
        yields_to_pick: false,
        holds_through_replay: false,
        yields_to_status: false,
        turn: false,
        unended_from: None,
        ends_on_sit_change: false,
        drawn: false,
        routine: None,
        clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
    }
}

fn roles_playing(actor: &FfxiRenderActor, clip: &str) -> Vec<usize> {
    (0..3)
        .filter(|&index| {
            actor
                .prepared_motions()
                .unwrap()
                .nodes(role(index))
                .any(|node| node.clip.as_str() == clip)
        })
        .collect()
}

#[test]
fn a_routine_motion_on_a_stance_npc_leaves_the_waist_role_on_idle() {
    let own = ["idl0", "idl1", "idl2", "mw10", "mw11", "mw12"];
    for (stance, expected) in [
        (0u8, vec![0, 1, 2]),
        (1, vec![0, 1]),
        (2, vec![0, 1, 2]),
        (3, vec![0, 1, 2]),
    ] {
        let mut actor = baseline_actor(&own, &[]);
        actor.set_routine_stance_gates_waist(true);
        actor.inputs.special.stance = stance;
        step(&mut actor, 1);
        actor.action = Some(cast_action("mw1?"));
        step(&mut actor, 2);
        let played: Vec<usize> = (0..3)
            .filter(|&index| {
                actor
                    .prepared_motions()
                    .unwrap()
                    .nodes(role(index))
                    .any(|node| node.clip.as_str().starts_with("mw1"))
            })
            .collect();
        assert_eq!(played, expected, "stance={stance}");
        if expected.len() == 2 {
            assert_eq!(roles_playing(&actor, "idl2"), [2], "the waist keeps idl2");
        }
    }
}

/// Zone 252 event 189: Ryoma spawns in stance 1, and the event rebuilds the model with variant 0.
/// The reference then plays `wlk2` and `lau2`.
#[test]
fn an_event_model_variant_replaces_the_stance_that_gates_the_waist_role() {
    let own = ["idl0", "idl1", "idl2", "lau0", "lau1", "lau2"];
    for (stance, event_variant, expected) in [
        (1, None, vec![0, 1]),
        (1, Some(0), vec![0, 1, 2]),
        (0, Some(1), vec![0, 1]),
        (0, Some(2), vec![0, 1, 2]),
        (0, None, vec![0, 1, 2]),
    ] {
        let mut actor = baseline_actor(&own, &[]);
        actor.set_routine_stance_gates_waist(true);
        actor.inputs.special = actor_state::SpecialPose {
            stance,
            ..Default::default()
        }
        .with_event_variant(event_variant);
        step(&mut actor, 1);
        actor.action = Some(cast_action("lau?"));
        step(&mut actor, 2);
        let played: Vec<usize> = (0..3)
            .filter(|&index| {
                actor
                    .prepared_motions()
                    .unwrap()
                    .nodes(role(index))
                    .any(|node| node.clip.as_str().starts_with("lau"))
            })
            .collect();
        assert_eq!(played, expected, "stance={stance} event={event_variant:?}");
    }
}

#[test]
fn a_model_with_waist_byte_zero_never_fills_the_waist_role() {
    let own = ["idl0", "idl1", "idl2", "mw10", "mw11", "mw12"];
    for (closed, expected) in [(true, vec![0, 1]), (false, vec![0, 1, 2])] {
        let mut actor = baseline_actor(&own, &[]);
        actor.waist_role_closed = closed;
        step(&mut actor, 1);
        let idle: Vec<usize> = (0..3)
            .filter(|&index| actor.prepared_motions().unwrap().nodes(role(index)).len() > 0)
            .collect();
        assert_eq!(idle, expected, "idle, closed={closed}");
        actor.action = Some(cast_action("mw1?"));
        step(&mut actor, 2);
        assert_eq!(
            actor
                .prepared_motions()
                .unwrap()
                .nodes(role(2))
                .any(|node| node.clip.as_str() == "mw12"),
            !closed
        );
    }
}

#[test]
fn the_stance_gate_applies_to_routine_motion_and_not_to_idle() {
    let selection = |tier| MotionSelection {
        id: DatId::from_str("mw1?"),
        is_idle: false,
        tier,
        use_battle: false,
        in_battle: false,
        action_just_ended: false,
        travel: actor_state::Direction::Forward,
        special_clip_id: None,
        engage_overlay: Vec::new(),
        stage: None,
        one_shot_rest: false,
        one_pass_ended: false,
        shared_draw_ended: false,
        fishing: None,
        holds_gait: false,
        holds_base_pick: false,
        turn_over_draw: false,
    };
    let action = cast_action("mw1?");
    let gated = |tier, action: Option<&_>, stance_gates, stance| {
        baseline_motion::waist_gated_selection(&selection(tier), action, stance_gates, stance)
    };
    assert!(gated(PoseTier::Action, Some(&action), true, 1));
    assert!(
        !gated(PoseTier::Action, Some(&action), true, 0),
        "no stance"
    );
    assert!(
        !gated(PoseTier::Action, Some(&action), false, 1),
        "a PC keeps role 2"
    );
    assert!(
        !gated(PoseTier::Locomotion, None, true, 1),
        "idle keeps role 2"
    );
}

#[test]
fn a_dead_routine_on_a_living_actor_ends_in_the_held_corpse_pose() {
    let own = [
        "idl0", "idl1", "idl2", "ded0", "ded1", "ded2", "cor0", "cor1", "cor2",
    ];
    let mut actor = baseline_actor(&own, &[]);
    step(&mut actor, 1);
    actor.action = Some(cast_action("cor0"));
    actor.corpse_hold = Some(DatId::from_str("cor0"));
    actor.routine_corpse = true;
    step(&mut actor, 2);
    assert_eq!(roles_playing(&actor, "cor0"), [0]);
    for sequence in 3..=60 {
        step(&mut actor, sequence);
    }
    assert!(actor.action.is_none(), "the corpse stage has ended");
    for index in 0..3 {
        assert!(
            actor
                .prepared_motions()
                .unwrap()
                .nodes(role(index))
                .any(|node| node.clip.as_str() == format!("cor{index}")),
            "role {index} holds its corpse clip"
        );
    }
    assert!(
        roles_playing(&actor, "idl0").is_empty(),
        "idle does not return"
    );
}

#[test]
fn an_actor_built_dead_holds_cor_on_slot_0_with_no_death_collapse() {
    let own = ["idl0", "btl0", "ded0", "cor0"];
    let mut actor = baseline_actor(&own, &[]);
    actor.inputs.dead = true;
    step(&mut actor, 1);
    step(&mut actor, 2);
    assert_eq!(roles_playing(&actor, "cor0"), [0]);
    assert!(roles_playing(&actor, "ded0").is_empty());
    assert!(!actor.bodiless_corpse());
}

#[test]
fn a_family_without_cor_built_dead_has_no_body() {
    let own = ["idl0", "btl0", "dd00", "cr00"];
    let mut actor = baseline_actor(&own, &[]);
    actor.inputs.dead = true;
    step(&mut actor, 1);
    assert!(actor.bodiless_corpse());
    assert!(roles_playing(&actor, "dd00").is_empty());
}

#[test]
fn an_actor_that_dies_after_a_living_frame_keeps_its_body() {
    let own = ["idl0", "btl0", "dd00", "cr00"];
    let mut actor = baseline_actor(&own, &[]);
    step(&mut actor, 1);
    actor.inputs.dead = true;
    step(&mut actor, 2);
    assert!(!actor.bodiless_corpse());
}

fn turn_stage(actor: &mut FfxiRenderActor, id: &str, duration_frames: f32) {
    actor.begin_turn_motion(
        DatId::from_str(id),
        CompletionMotion {
            local_clips: &[],
            duration_frames,
            max_loops: 1,
            transition_in: HalfFrames::ZERO,
            transition_out: HalfFrames::ZERO,
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        },
    );
}

/// An engaged actor whose turn routine has started `wlk?` and, three frames later, `idl?`.
/// Returns the actor and the next frame number.
fn engaged_turn(locked: bool) -> (FfxiRenderActor, u64) {
    let mut actor = baseline_actor(&["idl0", "idl1", "wlk0"], &["btl0", "btl1", "wlk1"]);
    actor.inputs = inputs_for_pose(PoseState::Idle, true);
    step(&mut actor, 1);
    turn_stage(&mut actor, "wlk?", 8.0);
    let rate = actor
        .action
        .as_ref()
        .and_then(|action| action.authored_rate);
    assert_eq!(rate, Some(1.0), "one loop of four frames fits the stage");
    for sequence in 2..5 {
        locked_step(&mut actor, sequence, locked);
    }
    turn_stage(&mut actor, "idl?", 240.0);
    locked_step(&mut actor, 5, locked);
    (actor, 6)
}

fn newest(actor: &FfxiRenderActor, index: usize) -> MotionNodeState {
    let queue = actor.prepared_motions().unwrap();
    queue.nodes(role(index)).last().unwrap()
}

#[test]
fn the_stance_replays_when_the_turns_upper_body_clip_plays_out() {
    let (mut actor, first) = engaged_turn(false);
    assert_eq!(newest(&actor, 0).clip.as_str(), "idl0");
    assert_eq!(
        newest(&actor, 1).clip.as_str(),
        "wlk1",
        "an engaged idle leaves the upper body alone"
    );
    let mut ended = false;
    for sequence in first..40 {
        step(&mut actor, sequence);
        if ended {
            assert_eq!(newest(&actor, 0).clip.as_str(), "btl0");
            assert_eq!(newest(&actor, 1).clip.as_str(), "btl1");
            return;
        }
        assert_eq!(newest(&actor, 0).clip.as_str(), "idl0");
        assert!(newest(&actor, 0).remaining_loops > 0, "idl0 still plays");
        ended = newest(&actor, 1).remaining_loops < 0;
    }
    panic!("the turn's walk clip never played out");
}

#[test]
fn a_locked_actor_replays_the_stance_when_its_lock_lapses() {
    let (mut actor, first) = engaged_turn(true);
    for sequence in first..40 {
        locked_step(&mut actor, sequence, true);
        assert_eq!(newest(&actor, 0).clip.as_str(), "idl0");
    }
    assert!(newest(&actor, 1).remaining_loops < 0);
    step(&mut actor, 40);
    assert_eq!(newest(&actor, 0).clip.as_str(), "btl0");
}

/// The gestures of zone 261 event 36, replayed at 30 frames per second
/// (docs/event36-gesture-handover-static-implement-084c-w189-20261224.json).
mod event_gestures {
    use super::*;

    /// An actor with idle, walk and one-key-per-frame gesture clips of `lengths` frames.
    fn gesture_actor(lengths: &[(&str, usize)]) -> FfxiRenderActor {
        let mut actor = baseline_actor(&["idl0", "wlk0"], &[]);
        let mut own = (*actor.animations).clone();
        for &(id, frames) in lengths {
            let mut gesture = (*clip(id)).clone();
            gesture.num_frames = frames + 1;
            for keys in gesture.key_frame_sets.values_mut() {
                let last = *keys.last().expect("authored keys");
                keys.resize(frames + 1, last);
            }
            own.push(gesture);
        }
        actor.animations = Arc::new(own);
        actor
    }

    fn gesture(loops: u16, transition_out: u16) -> CompletionMotion<'static> {
        CompletionMotion {
            local_clips: &[],
            duration_frames: 0.0,
            max_loops: loops,
            transition_in: HalfFrames::from_dat(30),
            transition_out: HalfFrames::from_dat(transition_out),
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        }
    }

    fn newest(actor: &FfxiRenderActor) -> String {
        body_clips(actor).last().expect("a body clip").clone()
    }

    #[test]
    fn a_gesture_holds_its_last_frame_until_the_next_stage_blends_in() {
        // (first clip, its frames, second clip, frames between the two stage starts): actor
        // 17846781 at 30 s and actor 17846782 at 359 s.
        for (first, length, second, next_start) in
            [("aa60", 66, "aa70", 68), ("adw0", 133, "adx0", 137)]
        {
            let mut actor = gesture_actor(&[(first, length), (second, 30)]);
            let mut sequence = 0;
            frame(&mut actor, &mut sequence);
            actor.begin_event_motion(DatId::from_str(&format!("{}?", &first[..3])), gesture(1, 0));
            actor.expect_next_event_motion();
            for passed in 0..next_start {
                frame(&mut actor, &mut sequence);
                assert_eq!(newest(&actor), first, "{passed} frames after the start");
            }
            actor.begin_event_motion(
                DatId::from_str(&format!("{}?", &second[..3])),
                gesture(0, 0),
            );
            for _ in 0..14 {
                frame(&mut actor, &mut sequence);
                assert_eq!(body_clips(&actor), [first, second], "a 0.5 s blend");
            }
            for _ in 0..3 {
                frame(&mut actor, &mut sequence);
            }
            assert_eq!(body_clips(&actor), [second]);
        }
    }

    #[test]
    fn the_last_gesture_blends_to_idle_over_its_own_outgoing_time() {
        // tlk1 authors 30 units out (aa80 at 36.7 s); ori0 authors 0 (aa00 at 236.5 s), a cut.
        for (transition_out, blends) in [(30, true), (0, false)] {
            let mut actor = gesture_actor(&[("aa80", 66)]);
            let mut sequence = 0;
            frame(&mut actor, &mut sequence);
            actor.begin_event_motion(DatId::from_str("aa8?"), gesture(1, transition_out));
            while newest(&actor) != "idl0" || sequence < 3 {
                frame(&mut actor, &mut sequence);
                assert!(sequence < 80, "the gesture ends");
            }
            for _ in 0..10 {
                frame(&mut actor, &mut sequence);
            }
            assert_eq!(body_clips(&actor).len() == 2, blends, "{transition_out}");
        }
    }

    #[test]
    fn a_routine_that_holds_its_end_keeps_the_last_frame() {
        // Actor 17846784 at 404 s: aec0 plays once and keeps its last frame for 62 s, to the end
        // of the scene.
        const HELD_FRAMES: u32 = 1860;
        let mut actor = gesture_actor(&[("aec0", 60)]);
        let mut sequence = 0;
        frame(&mut actor, &mut sequence);
        actor.begin_event_motion(DatId::from_str("aec?"), gesture(1, 0));
        actor.hold_event_motion_end();
        for passed in 0..60 + HELD_FRAMES {
            frame(&mut actor, &mut sequence);
            assert_eq!(newest(&actor), "aec0", "{passed} frames after the start");
        }
        assert!(!actor.release_unlimited_motion());
        frame(&mut actor, &mut sequence);
        assert_eq!(newest(&actor), "aec0", "a routine start keeps it");
        actor.release_event_motion_end();
        frame(&mut actor, &mut sequence);
        frame(&mut actor, &mut sequence);
        assert_eq!(newest(&actor), "idl0");
    }

    /// A one-loop gesture that authors no blend in or out, as every gesture of 17846796 does.
    fn cut_gesture() -> CompletionMotion<'static> {
        CompletionMotion {
            transition_in: HalfFrames::from_dat(0),
            ..gesture(1, 0)
        }
    }

    #[test]
    fn an_actor_that_drives_the_event_camera_never_shows_idle_between_gestures() {
        // Actor 17846796 at 389.7 s (`kak0` to `jmp0`) and at 394.4 s (`tyk0` to `tyk1`): first
        // clip, its length in drawn frames, second clip, reference frames between the two starts
        // (docs/event36-gesture-gap-and-late-start-cause-implement-084c-w396-20261225.json).
        for (first, length, second, next_start) in
            [("a3f0", 14, "a3g0", 18), ("a3h0", 24, "a3i0", 29)]
        {
            let mut actor = gesture_actor(&[(first, length), (second, 74)]);
            let mut sequence = 0;
            frame(&mut actor, &mut sequence);
            actor.set_drives_event_camera(true);
            actor.begin_event_motion(DatId::from_str(&format!("{}?", &first[..3])), cut_gesture());
            for passed in 0..next_start {
                frame(&mut actor, &mut sequence);
                assert_eq!(newest(&actor), first, "{passed} frames after the start");
            }
            actor.begin_event_motion(
                DatId::from_str(&format!("{}?", &second[..3])),
                cut_gesture(),
            );
            frame(&mut actor, &mut sequence);
            assert_eq!(
                newest(&actor),
                second,
                "the next cue replaces the held frame"
            );
        }
    }

    #[test]
    fn a_gesture_ends_in_idle_when_its_actor_does_not_drive_the_camera() {
        // Actor 17846796 at 408 s: `kak1` has the same stage shape as `kak0`, but `cmof` has given
        // the camera up, so a3k0 falls to idle one frame after its end.
        let mut actor = gesture_actor(&[("a3k0", 120)]);
        let mut sequence = 0;
        frame(&mut actor, &mut sequence);
        actor.begin_event_motion(DatId::from_str("a3k?"), cut_gesture());
        for _ in 0..124 {
            frame(&mut actor, &mut sequence);
        }
        assert_eq!(newest(&actor), "idl0");
    }

    #[test]
    fn the_hold_ends_when_the_actor_gives_up_the_camera() {
        for (pose, follows) in [(PoseState::Idle, "idl0"), (PoseState::Walk, "wlk0")] {
            let mut actor = gesture_actor(&[("a3m0", 70)]);
            let mut sequence = 0;
            frame(&mut actor, &mut sequence);
            actor.set_drives_event_camera(true);
            actor.begin_event_motion(DatId::from_str("a3m?"), cut_gesture());
            actor.inputs = inputs_for_pose(pose, false);
            for passed in 0..200 {
                frame(&mut actor, &mut sequence);
                assert_eq!(newest(&actor), "a3m0", "{passed} frames after the start");
            }
            actor.set_drives_event_camera(false);
            frame(&mut actor, &mut sequence);
            frame(&mut actor, &mut sequence);
            assert_eq!(newest(&actor), follows);
        }
    }

    #[test]
    fn a_standing_actor_starts_no_walk_while_it_drives_the_camera() {
        let mut actor = gesture_actor(&[]);
        let mut sequence = 0;
        frame(&mut actor, &mut sequence);
        actor.set_drives_event_camera(true);
        actor.inputs = inputs_for_pose(PoseState::Walk, false);
        for _ in 0..30 {
            frame(&mut actor, &mut sequence);
            assert_eq!(newest(&actor), "idl0");
        }
        actor.set_drives_event_camera(false);
        frame(&mut actor, &mut sequence);
        assert_eq!(newest(&actor), "wlk0");
    }

    #[test]
    fn a_held_emote_keeps_its_last_frame_until_a_walk() {
        // The player at 404 s: the wave emote's fitted motion ends, and its last frame stays.
        let mut actor = gesture_actor(&[("wav0", 38)]);
        let mut sequence = 0;
        frame(&mut actor, &mut sequence);
        actor.begin_fitted_motion(DatId::from_str("wav?"), gesture(1, 0));
        actor.hold_event_motion_end();
        for passed in 0..400 {
            frame(&mut actor, &mut sequence);
            assert_eq!(newest(&actor), "wav0", "{passed} frames after the start");
        }
        actor.inputs = inputs_for_pose(PoseState::Walk, false);
        frame(&mut actor, &mut sequence);
        assert_eq!(newest(&actor), "wlk0");
    }

    #[test]
    fn each_stroke_of_a_work_routine_plays_the_clip_again() {
        let mut actor = gesture_actor(&[("g000", 30)]);
        let mut sequence = 0;
        frame(&mut actor, &mut sequence);
        for stroke in 0..3 {
            actor.begin_work_motion(DatId::from_str("g00?"), gesture(1, 0));
            frame(&mut actor, &mut sequence);
            let node = *body(&actor).last().unwrap();
            assert_eq!(node.clip.as_str(), "g000");
            assert!(
                node.remaining_loops > 0 && node.key_clock < 5.0,
                "stroke {stroke} starts at its first key"
            );
            for _ in 0..40 {
                frame(&mut actor, &mut sequence);
                assert_eq!(newest(&actor), "g000", "no idle between two strokes");
            }
            assert!(body(&actor).last().unwrap().remaining_loops < 0);
        }
    }

    #[test]
    fn a_walk_replaces_a_held_last_frame() {
        // Actor 17846782 at 404 s: the walk replaces the held adi0.
        let mut actor = gesture_actor(&[("adi0", 35)]);
        let mut sequence = 0;
        frame(&mut actor, &mut sequence);
        actor.begin_event_motion(DatId::from_str("adi?"), gesture(1, 0));
        actor.hold_event_motion_end();
        for _ in 0..200 {
            frame(&mut actor, &mut sequence);
        }
        assert_eq!(newest(&actor), "adi0");
        actor.inputs = inputs_for_pose(PoseState::Walk, false);
        frame(&mut actor, &mut sequence);
        assert_eq!(newest(&actor), "wlk0");
    }

    #[test]
    fn a_walk_replaces_a_held_gesture_for_good() {
        // Actor 17846783 at 385 s: dft0 is held, the walk replaces it and idle follows.
        let mut actor = gesture_actor(&[("dft0", 48)]);
        let mut sequence = 0;
        frame(&mut actor, &mut sequence);
        actor.begin_event_motion(DatId::from_str("dft?"), gesture(0, 0));
        for _ in 0..200 {
            frame(&mut actor, &mut sequence);
            assert_eq!(newest(&actor), "dft0");
        }
        actor.inputs = inputs_for_pose(PoseState::Walk, false);
        frame(&mut actor, &mut sequence);
        assert_eq!(newest(&actor), "wlk0");
        actor.inputs = inputs_for_pose(PoseState::Idle, false);
        frame(&mut actor, &mut sequence);
        assert_eq!(newest(&actor), "idl0");
    }
}

/// Mithra's joint 36 is keyed by her side steps and listed by her idles with every rotation channel
/// marked. The expected angles and upper-body clips are read from the reference trace.
mod marked_bone_blend {
    use super::*;
    use ffxi_actor::channel_sampling::initially_admits;
    use ffxi_dat::skel_anim::JointChannelMarkers;

    const TRACE: &str = include_str!("../../../docs/skeletal-marked-bone-blend-observations.json");
    const TOLERANCE_DEG: f32 = 0.5;
    /// Frames of standing before the side step, and again after it.
    const IDLE_FRAMES: usize = 30;
    /// The trace holds the side step for one second at 30 frames per second.
    const STEP_FRAMES: usize = 30;
    const JOINT: usize = 36;
    const MITHRA: u8 = 7;

    #[derive(Debug)]
    struct Sample {
        clips: Vec<String>,
        degrees: f32,
    }

    /// One series of the trace, and the number of its frames before the blend starts.
    fn trace(series: &str) -> (Vec<Sample>, usize) {
        let record: serde_json::Value = serde_json::from_str(TRACE).expect("trace record");
        let samples: Vec<Sample> = record["series"][series]
            .as_array()
            .expect("series")
            .iter()
            .map(|entry| Sample {
                clips: entry["slot1"]
                    .as_array()
                    .expect("slot1")
                    .iter()
                    .map(|clip| clip.as_str().expect("clip name").to_string())
                    .collect(),
                degrees: entry["j36_deg_from_idle"].as_f64().expect("angle") as f32,
            })
            .collect();
        let lead = samples
            .iter()
            .position(|sample| sample.clips.len() == 2)
            .expect("a blend");
        (samples, lead)
    }

    fn degrees_of(rotation: Quat) -> f32 {
        (2.0 * rotation.w.abs().clamp(0.0, 1.0).acos()).to_degrees()
    }

    fn upper_clips(actor: &FfxiRenderActor) -> Vec<String> {
        actor
            .prepared_motions()
            .unwrap()
            .nodes(role(1))
            .map(|node| node.clip.as_str().to_string())
            .collect()
    }

    /// Stands locked on, holds `side` for one second and stops, with one sample for each frame.
    fn side_step(
        actor: &mut FfxiRenderActor,
        side: PoseState,
        degrees: impl Fn(&FfxiRenderActor) -> f32,
    ) -> Vec<Sample> {
        actor.locked_on = true;
        let mut sequence = 0;
        (0..IDLE_FRAMES + STEP_FRAMES + IDLE_FRAMES)
            .map(|index| {
                let stepping = (IDLE_FRAMES..IDLE_FRAMES + STEP_FRAMES).contains(&index);
                let pose = if stepping { side } else { PoseState::Idle };
                actor.inputs = inputs_for_pose(pose, false);
                frame(actor, &mut sequence);
                Sample {
                    clips: upper_clips(actor),
                    degrees: degrees(actor),
                }
            })
            .collect()
    }

    /// Checks `shown` against `series`, with the blend of both starting on frame `event`.
    fn assert_follows(series: &str, event: usize, shown: &[Sample]) {
        let (expected, lead) = trace(series);
        let shown = &shown[event - lead..];
        for (index, (expected, shown)) in expected.iter().zip(shown).enumerate() {
            assert_eq!(shown.clips, expected.clips, "{series} frame {index}");
            assert!(
                (shown.degrees - expected.degrees).abs() <= TOLERANCE_DEG,
                "{series} frame {index}: {:.2} vs {:.2}",
                shown.degrees,
                expected.degrees
            );
        }
    }

    /// A one-joint actor: the idle upper body marks the joint that only the side step keys.
    fn small_actor() -> FfxiRenderActor {
        let side_key = trace("stop_mvl_after_1s").0[0].degrees.to_radians();
        let unkeyed = |id: &str| {
            let mut unkeyed = (*clip(id)).clone();
            unkeyed.key_frame_sets.clear();
            unkeyed
        };
        let keyed = |id: &str, rotation: Quat| {
            let mut keyed = (*clip(id)).clone();
            for key in keyed.key_frame_sets.get_mut(&0).expect("joint 0") {
                *key = KeyFrameTransform {
                    rotation: rotation.to_array(),
                    ..Default::default()
                };
            }
            keyed
        };
        // The marked key is not the rest rotation, so sampling it would show.
        let mut idle = keyed("idl1", Quat::from_rotation_x(1.0));
        idle.channel_markers.insert(
            0,
            JointChannelMarkers {
                rotation: [true; 4],
                ..Default::default()
            },
        );
        let mut actor = actor_with_membership(Some(vec![0]));
        actor.animations = Arc::new(vec![
            unkeyed("idl0"),
            unkeyed("mvl0"),
            idle,
            keyed("mvl1", Quat::from_rotation_y(side_key)),
        ]);
        actor.apply_motion_producer(MotionProducer::Baseline);
        actor
    }

    #[test]
    fn a_marked_bone_takes_the_side_step_key_at_once_and_fades_to_rest() {
        let mut actor = small_actor();
        let shown = side_step(&mut actor, PoseState::StrafeLeft, |actor| {
            let record = actor.prepared_frame().unwrap().record(0).unwrap();
            degrees_of(Quat::from_array(record.rotation).normalize())
        });
        assert_follows("start_mvl", IDLE_FRAMES, &shown);
        assert_follows("stop_mvl_after_1s", IDLE_FRAMES + STEP_FRAMES, &shown);
    }

    /// Mithra in the model 0 gear of slots 1 to 5, whose meshes admit her bones.
    fn load_mithra_in_gear() -> Option<LoadedActor> {
        let root = ffxi_dat::archive::open_test_install()?;
        let dll = main_dll_for_root(root.root())?;
        let gear: Vec<u32> = (1u8..=5)
            .filter_map(|slot| crate::look_resolver::equipment_dat_id(&dll, slot, 0, MITHRA))
            .collect();
        Some(load_pc(&root, MITHRA, false, &gear, None, None, None).expect("load Mithra"))
    }

    fn baseline_mithra(loaded: &LoadedActor) -> FfxiRenderActor {
        let mut actor = make_render_actor(loaded, 0, Vec::new(), 1, 0.0, 1.0);
        actor.apply_motion_producer(MotionProducer::Baseline);
        assert!(actor.prepared_motions().is_some(), "baseline owns Mithra");
        actor
    }

    #[test]
    fn mithras_side_step_only_bone_follows_the_reference_under_the_baseline_producer() {
        let Some(loaded) = load_mithra_in_gear() else {
            return;
        };
        assert!(
            loaded.motion_admission().unwrap().allowed()[JOINT],
            "the loaded meshes admit joint {JOINT}"
        );
        let parent = loaded.skeleton.joints[JOINT].parent.unwrap();
        let local = |pose: &[Mat4]| pose[parent].inverse() * pose[JOINT];
        let bind = pose_world(&loaded.skeleton, |_| None, RootTransform::identity(), &[]);
        let from_rest = |actor: &FfxiRenderActor| {
            let (_, turn, _) = (local(&bind).inverse() * local(actor.world_pose()))
                .to_scale_rotation_translation();
            degrees_of(turn)
        };

        let mut actor = baseline_mithra(&loaded);
        let shown = side_step(&mut actor, PoseState::StrafeLeft, from_rest);
        assert_follows("start_mvl", IDLE_FRAMES, &shown);
        assert_follows("stop_mvl_after_1s", IDLE_FRAMES + STEP_FRAMES, &shown);

        let mut actor = baseline_mithra(&loaded);
        let shown = side_step(&mut actor, PoseState::StrafeRight, from_rest);
        assert_follows("stop_mvr_after_1s", IDLE_FRAMES + STEP_FRAMES, &shown);
    }

    /// Role zero accepts marked channels (docs/skeletal-signed-channel-observations.json), so the
    /// joints that `idl0` marks and no upper idle clip supplies are written by role zero.
    #[test]
    fn mithras_marked_idle_joints_are_sampled_on_role_zero() {
        let Some(loaded) = load_mithra_in_gear() else {
            return;
        };
        let admission = loaded.motion_admission().unwrap();
        let mut actor = baseline_mithra(&loaded);
        let mut sequence = 0;
        frame(&mut actor, &mut sequence);
        let named = |id: &str| {
            let id = DatId::from_str(id);
            actor.animations.iter().find(|clip| clip.id == id)
        };
        let lower = named("idl0").expect("idl0");
        let upper: Vec<_> = [(1, "idl1"), (2, "idl2")]
            .into_iter()
            .filter_map(|(role, id)| Some((role, named(id)?)))
            .collect();
        let marked: Vec<u32> = lower
            .key_frame_sets
            .keys()
            .copied()
            .filter(|&joint| lower.joint_markers(joint).rotation.contains(&true))
            .filter(|&joint| admission.allowed().get(joint as usize) == Some(&true))
            .filter(|&joint| {
                !upper
                    .iter()
                    .any(|&(role, clip)| initially_admits(clip, joint, role))
            })
            .collect();
        assert!(
            !marked.is_empty(),
            "idl0 marks joints that only it supplies"
        );
        let prepared = actor.prepared_frame().unwrap();
        for joint in marked {
            assert_eq!(prepared.writer(joint as usize), Some(0), "joint {joint}");
        }
    }
}

const SETTLED: u8 = 0x22;

/// Routines whose `inte` starts a motion, as a seated musician's does.
fn arrival_with_motion() -> Arc<HashMap<DatId, Scheduler>> {
    Arc::new(super::pose_resolution_tests::synth_routines(&[(
        b"inte", b"sf1?",
    )]))
}

fn routine_motion(clip: &str) -> ActionPlayback {
    ActionPlayback {
        remaining: 4.0,
        ..cast_action(clip)
    }
}

// Each iteration is a freshly built model: a spawn, and a rebuild while in the state.
#[test]
fn a_model_built_in_the_settled_state_registers_no_idle() {
    for build in ["spawn", "rebuild"] {
        let mut actor = baseline_actor(&["idl0", "sf10"], &[]);
        actor.routines = arrival_with_motion();
        actor.wire_animation = SETTLED;
        for sequence in 1..=3 {
            step(&mut actor, sequence);
        }
        assert!(body(&actor).is_empty(), "{build}: {:?}", body_clips(&actor));
        assert!(actor.body_without_motion(), "{build}: no motion yet");

        actor.action = Some(routine_motion("sf1?"));
        for sequence in 4..=20 {
            step(&mut actor, sequence);
            assert!(
                body_clips(&actor).iter().all(|clip| clip == "sf10"),
                "{build}: {:?}",
                body_clips(&actor)
            );
        }
        assert!(actor.action.is_none(), "{build}: the routine motion ended");
        assert!(!actor.body_without_motion(), "{build}");
    }
}

#[test]
fn the_idle_returns_when_the_actor_leaves_the_settled_state() {
    let mut actor = baseline_actor(&["idl0", "op00"], &[]);
    step(&mut actor, 1);
    assert_eq!(body_clips(&actor), ["idl0"]);

    actor.wire_animation = SETTLED;
    actor.action = Some(routine_motion("op0?"));
    for sequence in 2..=20 {
        step(&mut actor, sequence);
    }
    assert!(actor.action.is_none());
    assert!(
        !body_clips(&actor).contains(&"idl0".to_string()),
        "no idle replaces the routine's clip: {:?}",
        body_clips(&actor)
    );

    actor.wire_animation = ffxi_proto::decode::animation::NONE;
    for sequence in 21..=40 {
        step(&mut actor, sequence);
    }
    assert_eq!(body_clips(&actor), ["idl0"]);
}

#[test]
fn a_model_without_an_arrival_motion_keeps_an_idle_pose_in_the_settled_state() {
    // The second model names `sf1?` in its `inte` and ships no such clip.
    for routines in [Arc::default(), arrival_with_motion()] {
        let mut actor = baseline_actor(&["idl0"], &[]);
        actor.routines = routines;
        actor.wire_animation = SETTLED;
        for sequence in 1..=3 {
            step(&mut actor, sequence);
        }
        assert_eq!(body_clips(&actor), ["idl0"]);
        assert!(!actor.body_without_motion());
    }
}

#[test]
fn the_native_coordinator_registers_no_idle_in_the_settled_state() {
    let mut actor = actor_with_membership(Some(vec![0]));
    actor.animations = clips(&["idl0", "sf10"]);
    actor.routines = arrival_with_motion();
    actor.wire_animation = SETTLED;
    for _ in 0..3 {
        advance_actor_pose_standalone(&mut actor, 1.0, None);
    }
    assert_no_native_layers(&actor);
}

/// An actor on the prepared queue whose held event gesture has been asked for.
fn actor_holding_an_event_gesture() -> (FfxiRenderActor, u64) {
    let mut actor = baseline_actor(&["idl0"], &[]);
    let gesture = [(*clip("ges0")).clone()];
    step(&mut actor, 1);
    actor.begin_event_motion(
        DatId::from_str("ges?"),
        CompletionMotion {
            local_clips: &gesture,
            duration_frames: 600.0,
            max_loops: 0,
            transition_in: HalfFrames::ZERO,
            transition_out: HalfFrames::ZERO,
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        },
    );
    let mut sequence = 2;
    for _ in 0..20 {
        step(&mut actor, sequence);
        sequence += 1;
    }
    assert_eq!(body_clips(&actor), ["ges0"]);
    (actor, sequence)
}

#[test]
fn the_event_end_blends_the_gait_pick_over_the_event_motion() {
    let (mut actor, mut sequence) = actor_holding_an_event_gesture();
    actor.hand_back_event_action();
    step(&mut actor, sequence);
    assert_eq!(body_clips(&actor), ["ges0", "idl0"]);
    // The blend lasts 16 one-unit steps.
    for _ in 0..14 {
        sequence += 1;
        step(&mut actor, sequence);
    }
    assert_eq!(body_clips(&actor), ["ges0", "idl0"]);
    step(&mut actor, sequence + 1);
    assert_eq!(body_clips(&actor), ["idl0"]);
}

#[test]
fn a_zone_change_drops_the_event_motion_at_once() {
    let (mut actor, sequence) = actor_holding_an_event_gesture();
    actor.clear_cutscene_action();
    assert!(!actor.has_action());
    assert!(!actor.event_hand_back);
    step(&mut actor, sequence);
    assert_eq!(body_clips(&actor).last().map(String::as_str), Some("idl0"));
}
