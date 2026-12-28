//! The two idles of an actor: a random timer picks which idle name the actor plays. Only model
//! variant 2 names them differently, `dft ` and `df1 `. Read from FFXiMain.dll 30261102_0 routine
//! 0x1008DA00.

use crate::fishing_nudge::Draws;
use ffxi_proto::decode::animation;
use kuluu_render_core::frame_clock::SKELETON_FRAME_DIVISOR;

/// A pick holds for this many routine frames (1/60 s) plus a random share of the same again.
const IDLE_PICK_FRAMES: f32 = 600.0;
/// Separates this timer's draws from the other per-actor timers of the same actor.
const IDLE_PICK_SEED: u64 = 0x1D1E;

#[derive(Debug)]
pub(super) struct IdlePick {
    remaining: f32,
    draws: Draws,
    second: bool,
}

impl IdlePick {
    pub(super) fn new(world_id: u32) -> Self {
        Self {
            remaining: 0.0,
            draws: Draws::new(u64::from(world_id) ^ IDLE_PICK_SEED),
            second: false,
        }
    }

    /// Steps the countdown and answers whether the second idle is picked. The countdown runs only
    /// while the server status is idle. `elapsed_frames` counts pose frames (1/30 s).
    pub(super) fn advance(&mut self, elapsed_frames: f32, status: u8) -> bool {
        if status == animation::NONE {
            self.remaining -= elapsed_frames * SKELETON_FRAME_DIVISOR;
            if self.remaining < 0.0 {
                self.remaining = IDLE_PICK_FRAMES + (self.draws.unit() * IDLE_PICK_FRAMES).floor();
                self.second = self.draws.unit() < 0.5;
            }
        }
        self.second
    }
}
