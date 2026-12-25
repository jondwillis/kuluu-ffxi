//! The rest stance: sitting or healing, and the stand-up handoff that follows it.

use bevy::prelude::*;

/// The own character's rest. A rest or stand-up request does not write it: the owner system in
/// `kuluu-render-actors` sets it from the server status.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct RestStance {
    pub kind: RestKind,
    pub exit: RestExit,
    /// A movement key is held and the stand-up holds it back. The movement gate writes it each
    /// tick; the pose owner reads it.
    pub move_waiting: bool,
}

/// Retail charges you for standing up: cancelling a rest plays the stand-up
/// clip first, and the character only starts moving if the movement keys are
/// still held when it finishes. Movement stays suppressed for the whole phase
/// instead of sliding out from under the animation.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum RestExit {
    #[default]
    Idle,

    Pending {
        grace: f32,
    },

    Playing,
}

impl RestExit {
    /// A self actor with no rest clips — missing DATs, or the actor not spawned
    /// yet — never reaches `Playing`, so the bridge from the server's stand-up to the
    /// pose machine's Out phase has to expire on its own.
    pub const HANDOFF_SECS: f32 = 0.25;
}

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq)]
pub enum RestKind {
    #[default]
    None,

    Sit,

    Heal,
}

impl RestStance {
    pub fn is_resting(&self) -> bool {
        !matches!(self.kind, RestKind::None)
    }

    pub fn begin_exit(&mut self) {
        self.kind = RestKind::None;
        self.exit = RestExit::Pending {
            grace: RestExit::HANDOFF_SECS,
        };
    }

    pub fn exit_blocks_movement(&mut self, dt: f32) -> bool {
        match &mut self.exit {
            RestExit::Idle => false,
            RestExit::Playing => true,
            RestExit::Pending { grace } => {
                *grace -= dt;
                if *grace <= 0.0 {
                    self.exit = RestExit::Idle;
                    false
                } else {
                    true
                }
            }
        }
    }

    pub fn observe_exit_clip(&mut self, playing: bool) {
        self.exit = match (self.exit, playing) {
            (_, true) => RestExit::Playing,
            (RestExit::Playing, false) => RestExit::Idle,
            (other, false) => other,
        };
    }
}
