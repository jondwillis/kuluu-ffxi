//! The menu cues of the lobby screens. The reference plays one on cursor
//! movement, confirm and cancel
//! (docs/lobby-logout-default-and-menu-cues-reference-implement-084c-w213-20261224.json),
//! and on the character list also for a refusal and for the window key
//! (docs/charts/ui-menus-window-key-panes.md#character-selection).
//! `observe_ui_mode_transitions` cannot: the lobby does not change `InputMode`.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render::audio::{SfxEvent, SystemSfxTable};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::view_native::launcher_ui) enum Cue {
    Move,
    Confirm,
    Refuse,
    Cancel,
    Switch,
}

/// The cue output of a lobby screen. Both parts are absent without the
/// plugins that own them, and the screen then stays silent.
#[derive(SystemParam)]
pub(in crate::view_native::launcher_ui) struct LobbyCues<'w> {
    table: Option<Res<'w, SystemSfxTable>>,
    sfx: Option<ResMut<'w, Messages<SfxEvent>>>,
}

impl LobbyCues<'_> {
    pub(in crate::view_native::launcher_ui) fn play(&mut self, cue: Cue) {
        let (Some(table), Some(sfx)) = (self.table.as_deref(), self.sfx.as_deref_mut()) else {
            return;
        };
        let se_id = match cue {
            Cue::Move => table.ui_menu_move,
            Cue::Confirm => table.ui_menu_confirm,
            Cue::Refuse => table.ui_menu_error,
            Cue::Cancel => table.ui_menu_cancel,
            Cue::Switch => table.ui_window_switch,
        };
        if let Some(se_id) = se_id {
            sfx.write(SfxEvent::new(se_id));
        }
    }
}

/// Gives a screen's test app the cue table and the message it writes.
#[cfg(test)]
pub(in crate::view_native::launcher_ui) fn capture(app: &mut App) {
    app.add_message::<SfxEvent>()
        .insert_resource(SystemSfxTable::reference_baseline());
}

/// The sound ids asked for since the last call.
#[cfg(test)]
pub(in crate::view_native::launcher_ui) fn played(app: &mut App) -> Vec<u32> {
    app.world_mut()
        .resource_mut::<Messages<SfxEvent>>()
        .drain()
        .map(|event| event.se_id)
        .collect()
}
