//! Misc. 2 > Keyboard Size, owned by the saved key preset (`keybinds.json`).
//!
//! The row shows the saved preset and an edit applies a new one, so the
//! per-character [`ConfigStore`](crate::config_store::ConfigStore) never
//! holds this key. Opening the page writes nothing: only an Enter on another
//! option replaces the saved preset.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render::{Bindings, Preset};

use crate::keybinds_store::KeybindsStateRes;

/// Option values, in row order: Full, Compact 1, Compact 2.
const FULL: u16 = 0;
const COMPACT_1: u16 = 1;
const COMPACT_2: u16 = 2;

/// The option that shows a preset. A custom preset builds on Compact 2.
pub(super) fn value_for(preset: Preset) -> u16 {
    match preset {
        Preset::Standard => FULL,
        Preset::Compact1 => COMPACT_1,
        Preset::Compact2 | Preset::Custom => COMPACT_2,
    }
}

pub(super) fn preset_for(value: u16) -> Option<Preset> {
    match value {
        FULL => Some(Preset::Standard),
        COMPACT_1 => Some(Preset::Compact1),
        COMPACT_2 => Some(Preset::Compact2),
        _ => None,
    }
}

/// The saved preset and the live bindings it builds. Both are absent in apps
/// without the keybind store; the row then shows its initial value and edits
/// are dropped.
#[derive(SystemParam)]
pub(crate) struct KeyboardOwner<'w> {
    state: Option<ResMut<'w, KeybindsStateRes>>,
    bindings: Option<ResMut<'w, Bindings>>,
}

impl KeyboardOwner<'_> {
    /// Applies the preset for `value` unless it is already saved. This takes
    /// the `/keybinds preset` path, which drops per-action overrides.
    pub(super) fn apply(&mut self, value: u16) {
        let (Some(state), Some(bindings)) = (self.state.as_mut(), self.bindings.as_mut()) else {
            tracing::debug!(value, "Config: Keyboard Size has no keybind store");
            return;
        };
        let Some(preset) = preset_for(value) else {
            return;
        };
        if value_for(state.persisted.preset) == value {
            return;
        }
        let (new_bindings, saved) = state.apply_preset(preset);
        **bindings = new_bindings;
        if let Err(e) = saved {
            tracing::warn!(error = %e, "Config: Keyboard Size not saved");
        }
    }
}

/// The value the row shows, if the keybind store exists.
pub(super) fn shown(state: Option<&KeybindsStateRes>) -> Option<u16> {
    state.map(|state| value_for(state.persisted.preset))
}
