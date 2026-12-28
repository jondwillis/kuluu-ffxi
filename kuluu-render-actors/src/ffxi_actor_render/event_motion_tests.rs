//! An event routine's Motion stage with a loop count of 0 on the Waypoint
//! (docs/waypoint-activation-scheduler-observations-20261129.json rule 3).

use super::*;

const WAYPOINT_MODEL_DAT: u32 = 52715;
const ACTIVATION_DAT: u32 = 70575;
const HOLD: [u8; 4] = *b"aa1?";
// aa1 lasts 188 routine frames, 94 skeleton frames.
const HOLD_SKELETON_FRAMES: f32 = 94.0;
const HELD_CLIP_LENGTHS: f32 = 10.0;
const STEP_FRAMES: f32 = 2.0;

fn waypoint() -> Option<(FfxiRenderActor, Vec<SkeletonAnimation>)> {
    let root = ffxi_dat::archive::open_test_install()?;
    let loaded = load_npc(&root, WAYPOINT_MODEL_DAT).ok()?;
    let bytes = std::fs::read(root.resolve(ACTIVATION_DAT).ok()?.path_under(&root)).ok()?;
    let (_, assets, _) = kuluu_render_gfx::action_assets::parse_action_bytes(&bytes);
    let actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
    Some((actor, assets.animations))
}

fn hold(clips: &[SkeletonAnimation], max_loops: u16) -> CompletionMotion<'_> {
    CompletionMotion {
        local_clips: clips,
        duration_frames: 2.0 * HOLD_SKELETON_FRAMES,
        max_loops,
        transition_in: HalfFrames::from_dat(20),
        transition_out: HalfFrames::ZERO,

        clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
    }
}

fn advance(actor: &mut FfxiRenderActor, frames: f32) {
    let mut done = 0.0;
    while done < frames {
        advance_actor_pose_standalone_locked(actor, STEP_FRAMES, false);
        done += STEP_FRAMES;
    }
}

#[test]
fn real_dat_event_hold_loops_past_ten_clip_lengths_until_released() {
    let Some((mut actor, clips)) = waypoint() else {
        return;
    };
    let clip = DatId::from_name(&HOLD);
    actor.begin_event_motion(clip, hold(&clips, 0));
    advance(&mut actor, HELD_CLIP_LENGTHS * HOLD_SKELETON_FRAMES);
    assert_eq!(actor.active_action_clip(), Some(&clip), "aa1 still holds");
    assert!(actor.holds_unlimited_motion());

    assert!(actor.release_unlimited_motion());
    advance(&mut actor, STEP_FRAMES);
    assert!(
        !actor.has_action(),
        "the release hands the pose back to idle"
    );
}

#[test]
fn real_dat_a_non_event_hold_outlasts_ten_clip_lengths() {
    let Some((mut actor, clips)) = waypoint() else {
        return;
    };
    let clip = DatId::from_name(&HOLD);
    actor.begin_completion_motion(clip, hold(&clips, 0));
    assert!(actor.holds_unlimited_motion());
    advance(&mut actor, HELD_CLIP_LENGTHS * HOLD_SKELETON_FRAMES);
    assert_eq!(actor.active_action_clip(), Some(&clip));
}

#[test]
fn real_dat_event_releases_skip_a_non_event_hold() {
    let Some((mut actor, clips)) = waypoint() else {
        return;
    };
    actor.begin_completion_motion(DatId::from_name(&HOLD), hold(&clips, 0));
    assert!(!actor.holds_event_motion());
    assert!(!actor.release_unlimited_motion());
    advance(&mut actor, 3.0 * HOLD_SKELETON_FRAMES);
    assert!(actor.holds_unlimited_motion());
}

#[test]
fn real_dat_a_later_stage_replaces_a_non_event_hold() {
    let Some((mut actor, clips)) = waypoint() else {
        return;
    };
    actor.begin_completion_motion(DatId::from_name(&HOLD), hold(&clips, 0));
    actor.begin_completion_motion(DatId::from_name(&HOLD), hold(&clips, 1));
    assert!(!actor.holds_unlimited_motion());
    advance(&mut actor, 2.0 * HOLD_SKELETON_FRAMES);
    assert!(!actor.has_action());
}

#[test]
fn real_dat_a_corpse_stage_with_no_loop_count_holds() {
    let Some((mut actor, clips)) = waypoint() else {
        return;
    };
    let clip = DatId::from_name(&HOLD);
    actor.begin_corpse_motion(clip, hold(&clips, 0));
    assert!(actor.holds_unlimited_motion());
    advance(&mut actor, HELD_CLIP_LENGTHS * HOLD_SKELETON_FRAMES);
    assert_eq!(actor.active_action_clip(), Some(&clip));
}

#[test]
fn real_dat_a_counted_non_event_motion_plays_its_count_then_ends() {
    let Some((mut actor, clips)) = waypoint() else {
        return;
    };
    actor.begin_completion_motion(DatId::from_name(&HOLD), hold(&clips, 2));
    assert!(!actor.holds_unlimited_motion());
    advance(&mut actor, 3.0 * HOLD_SKELETON_FRAMES);
    assert!(!actor.has_action());
}

#[test]
fn real_dat_a_counted_event_motion_is_not_an_unlimited_hold() {
    let Some((mut actor, clips)) = waypoint() else {
        return;
    };
    actor.begin_event_motion(DatId::from_name(&HOLD), hold(&clips, 1));
    assert!(!actor.holds_unlimited_motion());
    assert!(!actor.release_unlimited_motion());
}

#[test]
fn real_dat_the_event_end_blends_on_the_native_layers() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let loaded = load_pc(&root, 1, false, &[], None, None, None).expect("load Hume M");
    let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
    advance(&mut actor, STEP_FRAMES);
    actor.begin_event_motion(
        DatId::from_str("mw2?"),
        CompletionMotion {
            local_clips: &[],
            duration_frames: 600.0,
            max_loops: 2,
            transition_in: HalfFrames::ZERO,
            transition_out: HalfFrames::ZERO,
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        },
    );
    advance(&mut actor, 10.0 * STEP_FRAMES);
    actor.hand_back_event_action();
    advance_actor_pose_standalone_locked(&mut actor, 1.0, false);

    let blends: Vec<f32> = actor
        .coordinator
        .animations
        .iter()
        .flatten()
        .filter_map(|a| a.transition.as_ref())
        .map(|t| t.transition_duration)
        .collect();
    assert!(
        !blends.is_empty(),
        "the outgoing layer stays under the gait"
    );
    assert!(
        blends.iter().all(|&d| d == LOCOMOTION_XFADE_IN),
        "{blends:?}"
    );
}
