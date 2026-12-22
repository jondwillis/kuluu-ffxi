//! Misc. 2 > Key Assignment, owned by the saved key tables (`keybinds.json`).
//!
//! The buttons open the windows that `hud::config_page::KeyAssignView`
//! draws. While a window is open it takes every key. Assignments and Default
//! save per character through [`KeybindsStateRes`]; without the keybind store
//! they last for the session. The tables do not drive the active key map yet
//! (kuluu-next-vxne.8.6).

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::KeyCode;
use bevy::prelude::*;
use kuluu_render::hud::config_page::{KeyAssignOutcome, KeyAssignTables, KeyAssignView, PageKey};
use kuluu_render::snapshot::SceneState;

use crate::keybinds_store::KeybindsStateRes;

/// The open window, the tables it shows, and the store that saves them.
#[derive(SystemParam)]
pub(crate) struct KeyAssignOwner<'w> {
    view: ResMut<'w, KeyAssignView>,
    tables: ResMut<'w, KeyAssignTables>,
    state: Option<ResMut<'w, KeybindsStateRes>>,
}

impl KeyAssignOwner<'_> {
    pub(super) fn is_open(&self) -> bool {
        self.view.is_open()
    }

    /// Opens the window for a Key Assignment button.
    pub(super) fn open(&mut self, button: u16) {
        self.view.open(button);
    }

    /// Applies one key press to the open window.
    pub(super) fn press(&mut self, key: KeyCode, nav: Option<PageKey>) {
        let mut assignments = self.tables.assignments.clone();
        match self.view.press(&self.tables, key, nav) {
            KeyAssignOutcome::Stay => return,
            KeyAssignOutcome::Assign { list, row, key } => {
                if !assignments.press(list, row, key) {
                    return;
                }
            }
            KeyAssignOutcome::Reset => assignments.reset(),
        }
        if let Some(state) = self.state.as_mut() {
            if let Err(e) = state.set_assignments(self.tables.char_id, assignments.clone()) {
                tracing::warn!(error = %e, "Config: key assignment not saved");
            }
        }
        self.tables.assignments = assignments;
    }
}

/// Publishes the character's saved tables and the keyboard size for the windows.
pub(super) fn publish_key_tables(
    state: Option<Res<KeybindsStateRes>>,
    scene: Option<Res<SceneState>>,
    mut tables: ResMut<KeyAssignTables>,
) {
    let Some(state) = state else {
        return;
    };
    let char_id = scene.and_then(|scene| scene.snapshot.self_char_id);
    if tables.char_id != char_id {
        tables.char_id = char_id;
    }
    let assignments = state.persisted.assignments_for(char_id);
    if tables.assignments != *assignments {
        tables.assignments = assignments.clone();
    }
    if tables.preset != state.persisted.preset {
        tables.preset = state.persisted.preset;
    }
}
