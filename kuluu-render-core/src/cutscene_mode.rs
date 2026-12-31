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
    /// The key item whose examine page the running event shows.
    pub key_item_view: Option<u16>,
    /// The name and gauge that the running event shows in the target window.
    pub target_gauge: Option<kuluu_snapshot::EventTargetGauge>,
    /// The running event holds the Weather Effects factor at full.
    pub weather_factor_held: bool,
    /// The player's movement lock, mirrored from the snapshot.
    pub control_lock: kuluu_snapshot::ControlLock,
}

impl CutsceneMode {
    /// Returns to the idle mode when the event session ends.
    pub fn end(&mut self) {
        *self = Self::default();
    }

    /// True while movement is held: a running event, or the control lock. Opcode 0x20
    /// writes only the lock, so it cannot free the player inside an event
    /// (docs/event-movement-gate-static-trace-implement-0e8f-w16-20261224.json).
    pub fn holds_movement(&self) -> bool {
        self.active || self.control_lock.locked
    }

    /// True while the event owns the world keys too, between its frames. The control lock
    /// alone holds only movement: under a Talk still waiting for its answer, and after an
    /// event that ended with the lock kept, the menu opens and F1 targets self
    /// (docs/event-kept-lock-paired-implement-d433-w99-20261226.json).
    ///
    /// Observed in Bastok Mines event 1 on the reference: Tab, Enter, Space and Escape
    /// inside a wait change no target, menu or chat input. Pointer input is unobserved.
    pub fn holds_player(&self) -> bool {
        self.active
    }

    /// An active session holding the camera, no 0x67/0x68 staged yet — what tests construct
    /// when they need a locked cutscene without driving the cue stream.
    /// research/XiEvents/OpCodes/0x0067.md
    pub fn active_locked() -> Self {
        Self {
            active: true,
            camera_locked: true,
            ..Self::default()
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
    use kuluu_snapshot::ControlLock;

    #[test]
    fn a_running_event_holds_the_player_whatever_the_lock_says() {
        let mode = CutsceneMode {
            active: true,
            ..Default::default()
        };
        assert!(mode.holds_movement() && mode.holds_player());
    }

    #[test]
    fn the_control_lock_alone_holds_movement_and_leaves_the_world_keys() {
        let mut mode = CutsceneMode {
            control_lock: ControlLock {
                locked: true,
                pending_talk: Some(7),
            },
            ..Default::default()
        };
        assert!(mode.holds_movement() && !mode.holds_player());

        mode.control_lock.pending_talk = None;
        assert!(mode.holds_movement() && !mode.holds_player());

        mode.control_lock.locked = false;
        assert!(!mode.holds_movement() && !mode.holds_player());
    }
}
