//! Roster input: keys and pad move the grid cursor, Enter chooses the slot
//! and Escape returns to the title menu.

use bevy::input::keyboard::KeyboardInput;
use bevy::input_focus::InputFocus;
use bevy::prelude::*;

use super::super::input::{self, LobbyKey};
use super::super::{LobbyPromptOpen, LoginRequested, RosterMode};
use super::model::{character_at, RosterAction, RosterCursor};
use crate::view_native::gamepad_input::LauncherNav;
use crate::view_native::launcher_ui::{CharListData, LauncherState, SelectedChar};

pub(super) fn roster_keys_system(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    prompt: Res<LobbyPromptOpen>,
    mut focus: ResMut<InputFocus>,
    mut cursor: ResMut<RosterCursor>,
    mut chosen: ChosenSlot,
    entered: Query<(), Added<super::view::RosterRoot>>,
) {
    let pressed = input::read(&mut keys, &mut pad);
    // A message lives until its buffer swaps, which can be frames later. On
    // the roster's first frame the reader still holds the title menu's Enter.
    if prompt.0 || !entered.is_empty() {
        return;
    }
    for key in pressed {
        // Load and Save take Enter themselves while one holds focus. Any
        // other key hands the keys back to the grid.
        if focus.get().is_some() {
            if key == LobbyKey::Confirm {
                continue;
            }
            focus.clear();
            if key == LobbyKey::Cancel {
                continue;
            }
        }
        match cursor.apply(key) {
            Some(RosterAction::Choose) => {
                chosen.choose(cursor.0);
                return;
            }
            Some(RosterAction::Back) => {
                chosen.next.set(LauncherState::TitleMenu);
                return;
            }
            None => {}
        }
    }
}

/// What choosing a slot does, shared by Enter and a pointer click.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct ChosenSlot<'w> {
    chars: Res<'w, CharListData>,
    mode: Res<'w, RosterMode>,
    login: MessageWriter<'w, LoginRequested>,
    selected: ResMut<'w, SelectedChar>,
    next: ResMut<'w, NextState<LauncherState>>,
}

impl ChosenSlot<'_> {
    /// Play mode asks to log in with the slot's character; Delete mode opens
    /// the delete confirmation. An empty slot does nothing.
    pub(super) fn choose(&mut self, slot: usize) {
        let Some(character) = character_at(&self.chars.0, slot).map(|i| self.chars.0[i].clone())
        else {
            return;
        };
        match *self.mode {
            RosterMode::Play => {
                self.login.write(LoginRequested(character));
            }
            RosterMode::Delete => {
                self.selected.0 = Some(character);
                self.next.set(LauncherState::CharDeleteConfirm);
            }
        }
    }
}
