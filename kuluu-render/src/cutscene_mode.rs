//! What a running event script has taken from the player: the cutscene mode resource and its
//! camera gate.

use bevy::prelude::*;

/// What the running event script has taken from the player.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CutsceneMode {
    pub active: bool,
    pub camera_locked: bool,
    /// The last 0x67/0x68 the running event staged; `None` until one arrives.
    /// research/XiEvents/OpCodes/0x0067.md
    pub hud_event: Option<bool>,
    /// True once the running event's 0x20 released the player's control
    /// (retail's `CliEventUcFlag` written 0), lifting the event-wide pin
    /// until a later 0x20 re-locks. research/XiEvents/OpCodes/0x0020.md
    pub player_released: bool,
}

impl CutsceneMode {
    /// Returns to the idle mode when the event session ends.
    pub fn end(&mut self) {
        *self = Self::default();
    }

    /// True while a running event has not released the player: the event owns
    /// movement and the world keys, between its frames too.
    ///
    /// Observed in Bastok Mines event 1 on the reference: Tab, Enter, Space and Escape
    /// inside a wait change no target, menu or chat input. Pointer input is unobserved.
    pub fn holds_player(&self) -> bool {
        self.active && !self.player_released
    }

    /// An active session holding the camera, no 0x67/0x68 staged yet — what tests construct
    /// when they need a locked cutscene without driving the cue stream.
    /// research/XiEvents/OpCodes/0x0067.md
    pub fn active_locked() -> Self {
        Self {
            active: true,
            camera_locked: true,
            hud_event: None,
            player_released: false,
        }
    }
}

/// True while nothing is holding the camera, so a caller can `run_if` its input systems on
/// it. `Option` because the mouse-camera systems are also registered by tests and by the
/// wasm viewer, neither of which builds this plugin.
pub fn player_camera_allowed(mode: Option<Res<CutsceneMode>>) -> bool {
    !mode.is_some_and(|m| m.camera_locked)
}
