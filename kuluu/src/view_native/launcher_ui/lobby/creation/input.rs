//! Stage input: Up and Down choose a row, Enter advances and Escape steps
//! back.

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;

use super::super::input::{self, LobbyKey};
use super::model::{self, CreationStage};
use super::view::CreationRoot;
use super::{CreationFlow, CreationMessage};
use crate::view_native::gamepad_input::LauncherNav;
use crate::view_native::launcher_ui::{CharCreateForm, LauncherState};

pub(super) fn keys_system(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    mut stage: ResMut<CreationStage>,
    mut form: ResMut<CharCreateForm>,
    mut flow: ResMut<CreationFlow>,
    mut message: ResMut<CreationMessage>,
    mut next: ResMut<NextState<LauncherState>>,
    entered: Query<(), Added<CreationRoot>>,
) {
    let pressed = input::read(&mut keys, &mut pad);
    // The screen's first frame still holds the press that opened it.
    if !entered.is_empty() {
        return;
    }
    // One press changes at most one stage.
    let Some(key) = pressed.into_iter().next() else {
        return;
    };
    match key {
        LobbyKey::Up => model::cycle(&mut form, *stage, -1),
        LobbyKey::Down => model::cycle(&mut form, *stage, 1),
        LobbyKey::Confirm => confirm(&mut stage, &form, &mut message, &mut next),
        LobbyKey::Cancel => {
            message.0.clear();
            match stage.back() {
                Some(previous) => *stage = previous,
                None => {
                    flow.end(&mut form);
                    next.set(LauncherState::TitleMenu);
                }
            }
        }
        LobbyKey::Left | LobbyKey::Right => {}
    }
}

/// Enter on the current stage, shared with a row click.
pub(super) fn confirm(
    stage: &mut ResMut<CreationStage>,
    form: &CharCreateForm,
    message: &mut CreationMessage,
    next: &mut NextState<LauncherState>,
) {
    if **stage == CreationStage::Name {
        if let Some(problem) = form.validation_msg() {
            message.0 = problem;
            return;
        }
    }
    message.0.clear();
    match stage.next() {
        Some(following) => **stage = following,
        None => next.set(LauncherState::CharCreateConfirm),
    }
}
