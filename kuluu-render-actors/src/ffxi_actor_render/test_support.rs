//! Render-actor constructors for tests in this crate and, behind the `test-support`
//! feature, in crates layered above it.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::prelude::Mat4;
use ffxi_dat::datid::DatId;
use ffxi_dat::scheduler::Scheduler;
use ffxi_dat::skel::Skeleton;
use ffxi_dat::skel_anim::SkeletonAnimation;

use super::{
    advance_actor_pose, empty_loaded_actor, make_render_actor, render_actor_stub, CompletionMotion,
    EngageMachine, FfxiRenderActor, HalfFrames, MotionSlot,
};

/// A posed actor with no model behind it, for tests that need the pose/skeleton pair a particle
/// attachment reads and nothing else. A motion has filled its base slot.
pub fn render_actor_for_test(skeleton: Skeleton, world_pose: Vec<Mat4>) -> FfxiRenderActor {
    let loaded = empty_loaded_actor(skeleton, None);
    FfxiRenderActor {
        world_pose,
        motion_slot: MotionSlot::Filled,
        ..make_render_actor(&loaded, 0, Vec::new(), 0, 0.0, 1.0)
    }
}

/// [`render_actor_for_test`] before any motion has filled the base slot: the model never
/// finished a pose pass.
pub fn unposed_render_actor_for_test(skeleton: Skeleton, world_pose: Vec<Mat4>) -> FfxiRenderActor {
    let loaded = empty_loaded_actor(skeleton, None);
    FfxiRenderActor {
        world_pose,
        ..make_render_actor(&loaded, 0, Vec::new(), 0, 0.0, 1.0)
    }
}

/// [`render_actor_for_test`] after a pose pass found no motion, so its body is not drawn.
pub fn motionless_render_actor_for_test(
    skeleton: Skeleton,
    world_pose: Vec<Mat4>,
) -> FfxiRenderActor {
    FfxiRenderActor {
        motion_slot: MotionSlot::Empty,
        ..render_actor_for_test(skeleton, world_pose)
    }
}

/// A no-model render actor carrying an explicit routine table, for tests that start a model
/// routine through the scheduler runtime.
pub fn render_actor_with_routines_for_test(
    world_id: u32,
    routines: HashMap<DatId, Scheduler>,
) -> FfxiRenderActor {
    let mut actor = render_actor_stub(world_id);
    actor.routines = Arc::new(routines);
    actor
}

/// Gives a test actor the CIB waist byte of a body model.
pub fn set_body_armour_waist_for_test(actor: &mut FfxiRenderActor, waist: u8) {
    actor.body_armour_waist = waist;
}

/// Puts a test actor in the middle of a weapon draw or of sitting down, or in neither.
pub fn set_pose_change_for_test(actor: &mut FfxiRenderActor, draws: bool, sits_down: bool) {
    actor.engage = if draws {
        EngageMachine::Drawing { remaining: 1.0 }
    } else {
        EngageMachine::NotEngaged
    };
    actor.rest_phase = if sits_down {
        super::RestPlayback::Starting {
            kind: ffxi_actor::actor_state::RestKind::Sit,
            remaining: 1.0,
        }
    } else {
        super::RestPlayback::Inactive
    };
}

/// A stub actor carrying the skeleton's clip set, the way load_pc fills
/// `animations` from the race skeleton DAT, for the cutscene cast tests.
pub fn render_actor_with_skeleton_clips(
    world_id: u32,
    clips: Vec<SkeletonAnimation>,
) -> FfxiRenderActor {
    let mut actor = render_actor_stub(world_id);
    actor.animations = Arc::new(clips);
    actor
}

/// Gives `actor` weapon-effect routines and puts its weapons drawn or away, which only a model
/// load and the engage machine do otherwise.
pub fn set_weapon_effects_for_test(
    actor: &mut FfxiRenderActor,
    effects: crate::weapon_routines::WeaponEffects,
    drawn: bool,
) {
    actor.weapon_effects = effects;
    actor.engage = if drawn {
        EngageMachine::Engaged
    } else {
        EngageMachine::NotEngaged
    };
}

/// The same standalone advance with the caller's routine-lock state instead of
/// the fixed `false`: the flag the full pose system passes from
/// scheduler_runtime's `is_locked_now`.
pub fn advance_actor_pose_standalone_locked(
    actor: &mut FfxiRenderActor,
    elapsed_frames: f32,
    animation_locked: bool,
) {
    advance_actor_pose(
        actor,
        elapsed_frames,
        crate::look_at_gates::LookState::IdleNoTarget,
        None,
        None,
        animation_locked,
        None,
    );
}

/// Gives a loaded `actor` the baseline motion owner and one pose pass, so it holds an idle
/// selection that a reaction may replace. `npc_default_motion` closes the battle set while the
/// weapons are away, as for an idle player-race NPC.
pub fn settle_baseline_idle_for_test(actor: &mut FfxiRenderActor, npc_default_motion: bool) {
    actor.server_search.npc_default_motion = npc_default_motion;
    actor.apply_motion_producer(crate::actor_pose::MotionProducer::Baseline);
    actor.prepared_publication = Some(crate::actor_motion::MotionPublication {
        sequence: 1,
        frame: ffxi_actor::motion_clock::MotionClockFrame {
            delta: ffxi_actor::motion_queue::OriginalMotionDelta::new(1.0)
                .expect("one is a valid delta"),
            stored_delta: 1.0,
            raw_delta: 1.0,
            mean: 1.0,
            whole_budget: 1,
            fractional_carry: 0.0,
            frame_counter: 1,
        },
    });
    advance_actor_pose_standalone_locked(actor, 1.0, false);
}

/// Puts a loaded `actor` that [`settle_baseline_idle_for_test`] settled into an action pose of
/// `clip`, so its selection is no longer idle.
pub fn hold_action_pose_for_test(actor: &mut FfxiRenderActor, clip: DatId) {
    actor.begin_completion_motion(
        clip,
        CompletionMotion {
            local_clips: &[],
            duration_frames: 30.0,
            max_loops: 1,
            transition_in: HalfFrames::from_flinch_total(0.0),
            transition_out: HalfFrames::from_flinch_total(0.0),
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        },
    );
    if let Some(publication) = actor.prepared_publication.as_mut() {
        publication.sequence += 1;
    }
    advance_actor_pose_standalone_locked(actor, 1.0, false);
}
