//! The blink layer of the baseline motion queue: a random timer on each actor plays its `eye3` clip
//! once on role 3. The body roles never see it. The recorded rule is on kuluu-next-w7r7.51.

use super::*;
use crate::fishing_nudge::Draws;
use ffxi_actor::motion_queue::{MotionRequest, MotionRole, MotionStart};
use ffxi_proto::decode::animation;
use kuluu_render_core::frame_clock::SKELETON_FRAME_DIVISOR;

pub(super) const BLINK_CLIP: DatId = DatId(*b"eye3");
const BLINK_ROLE: usize = 3;
/// A new actor waits this many routine frames (1/60 s) before its first blink.
const FIRST_BLINK_FRAMES: f32 = 120.0;
/// Every later gap is a whole number of routine frames (1/60 s) drawn evenly from zero up to this bound.
const BLINK_GAP_FRAMES: f32 = 480.0;

/// Counts down to the actor's next blink. The generator is seeded per actor, so a schedule repeats.
#[derive(Debug)]
pub(super) struct BlinkTimer {
    remaining: f32,
    draws: Draws,
    /// An event holds this actor's blinks (event opcode 0x81), which stops the countdown.
    held: bool,
    /// A running routine holds this actor's blink (scheduler stage 0xB5). The countdown runs on and
    /// draws its gaps, but no blink starts.
    routine_held: bool,
}

impl BlinkTimer {
    pub(super) fn new(world_id: u32) -> Self {
        Self {
            remaining: FIRST_BLINK_FRAMES,
            draws: Draws::new(u64::from(world_id)),
            held: false,
            routine_held: false,
        }
    }

    pub(super) fn set_held(&mut self, held: bool) {
        self.held = held;
    }

    pub(super) fn set_routine_held(&mut self, held: bool) {
        self.routine_held = held;
    }

    /// Steps the countdown and answers whether a blink starts now. The countdown stands still while
    /// an event holds it or the server status closes the eyes' timer. `elapsed_frames` counts pose
    /// frames (1/30 s), as the pose pass does.
    fn advance(&mut self, elapsed_frames: f32, status: u8) -> bool {
        if self.held || !blinks_in_status(status) {
            return false;
        }
        self.remaining -= elapsed_frames * SKELETON_FRAME_DIVISOR;
        if self.remaining >= 0.0 {
            return false;
        }
        self.remaining = (self.draws.unit() * BLINK_GAP_FRAMES).floor();
        !self.routine_held
    }
}

/// The server status values in which an actor blinks. Death, healing and synthesis are not among them.
fn blinks_in_status(status: u8) -> bool {
    matches!(
        status,
        animation::NONE
            | animation::ATTACK
            | animation::EVENT
            | animation::CHOCOBO
            | 6
            | 28
            | 31
            | animation::FISHING_FISH_OLD..=animation::FISHING_STOP_OLD
            | animation::SIT
            | animation::RANGED
            | animation::FISHING_START_OLD..=53
            | animation::FISHING_START..=83
            | animation::MOUNT
    )
}

/// The one-play request a blink registers. Its clip replaces nothing on the body roles.
fn blink_request(clip: Arc<SkeletonAnimation>) -> MotionRequest {
    MotionRequest {
        role: MotionRole::try_from(BLINK_ROLE).expect("blink role"),
        clip,
        start: MotionStart::KeyClock(0.0),
        loops: 1,
        speed: 1.0,
        incoming_duration: 1.0,
        outgoing_duration: 1.0,
        influence: 1.0,
        clock_limit: 0.0,
        ready: true,
    }
}

/// Runs the actor's blink timer and registers a due blink. A model without the clip shows nothing.
pub(super) fn advance_blink(actor: &mut FfxiRenderActor, elapsed_frames: f32) {
    if !actor.blink.advance(elapsed_frames, actor.wire_animation) {
        return;
    }
    let Some(clip) = actor.animations.iter().find(|clip| clip.id == BLINK_CLIP) else {
        return;
    };
    let Some(prepared) = actor.prepared_motion.as_mut() else {
        return;
    };
    if let Err(error) = prepared
        .queue
        .register(blink_request(Arc::new(clip.clone())))
    {
        tracing::warn!(world_id = actor.world_id, ?error, "blink request rejected");
    }
}

#[cfg(test)]
#[path = "eye_blink_tests.rs"]
mod tests;
