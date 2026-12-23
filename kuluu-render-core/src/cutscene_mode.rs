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
    /// True once the running event's 0x20 locked the player's control.
    pub script_locked: bool,
    /// True once the running event's 0x30 ran, so its end leaves the control
    /// lock as the script set it.
    pub keep_control: bool,
    /// A lock an ended event left behind, until the next event or zone change.
    pub kept_lock: bool,
}

impl CutsceneMode {
    /// Returns to the idle mode when the event session ends.
    pub fn end(&mut self) {
        *self = Self::default();
    }

    /// The running event ended. The reference skips the lock reset when the
    /// event ran 0x30 (docs/event-keep-control-paired-implement-b978-w36-20261223.json).
    pub fn end_event(&mut self) {
        let kept_lock = self.keep_control && self.script_locked;
        self.end();
        self.kept_lock = kept_lock;
    }

    /// True while a running event has not released the player: the event owns
    /// movement and the world keys, between its frames too.
    ///
    /// Observed in Bastok Mines event 1 on the reference: Tab, Enter, Space and Escape
    /// inside a wait change no target, menu or chat input. Pointer input is unobserved.
    pub fn holds_player(&self) -> bool {
        self.kept_lock || (self.active && !self.player_released)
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
            script_locked: false,
            keep_control: false,
            kept_lock: false,
        }
    }
}

/// True while nothing is holding the camera, so a caller can `run_if` its input systems on
/// it. `Option` because the mouse-camera systems are also registered by tests and by the
/// wasm viewer, neither of which builds this plugin.
pub fn player_camera_allowed(mode: Option<Res<CutsceneMode>>) -> bool {
    !mode.is_some_and(|m| m.camera_locked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_kept_script_lock_holds_the_player_past_the_event_end() {
        let mut mode = CutsceneMode {
            active: true,
            script_locked: true,
            keep_control: true,
            ..Default::default()
        };
        mode.end_event();
        assert!(mode.holds_player() && !mode.active);
        mode.end();
        assert!(!mode.holds_player(), "a zone change releases it");

        for (script_locked, keep_control) in [(true, false), (false, true)] {
            let mut mode = CutsceneMode {
                active: true,
                script_locked,
                keep_control,
                ..Default::default()
            };
            mode.end_event();
            assert!(!mode.holds_player());
        }
    }
}
