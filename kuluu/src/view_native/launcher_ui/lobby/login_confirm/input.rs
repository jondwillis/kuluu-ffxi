//! Login confirmation input. This is the lobby's only login submitter: Yes,
//! or an accepted rename, selects the character and enters `ConnectInFlight`,
//! whose entry starts the connection.

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;

use super::super::cues::{Cue, LobbyCues};
use super::super::input::{self, LobbyKey};
use super::super::{LobbyPromptOpen, LoginAfterRename, LoginRequested, SubmittedAfterRename};
use super::model::{LoginConfirm, LoginConfirmState, Outcome};
use crate::view_native::gamepad_input::LauncherNav;
use crate::view_native::launcher_ui::{LauncherState, SelectedChar};

/// Opens the prompt on a roster request and answers it from the keys. The
/// keys of the frame that opened it are dropped, so the Enter that chose
/// the slot does not also answer Yes.
pub(super) fn login_confirm_keys_system(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    mut requests: MessageReader<LoginRequested>,
    mut state: ResMut<LoginConfirmState>,
    mut submit: Submit,
    mut cues: LobbyCues,
) {
    let pressed = input::read(&mut keys, &mut pad);
    if let Some(LoginRequested(character)) = requests.read().last() {
        state.0 = Some(LoginConfirm::open(character.clone()));
        submit.prompt.0 = true;
        return;
    }
    if state.0.is_none() {
        return;
    }
    for key in pressed {
        let Some(confirm) = state.0.as_mut() else {
            return;
        };
        let before = confirm.cursor;
        let outcome = confirm.apply(key);
        match key {
            LobbyKey::Left | LobbyKey::Right if confirm.cursor != before => cues.play(Cue::Move),
            LobbyKey::Confirm => cues.play(Cue::Confirm),
            // The reference played nothing on Escape here.
            LobbyKey::Left | LobbyKey::Right | LobbyKey::Up | LobbyKey::Down | LobbyKey::Cancel => {
            }
        }
        if let Some(outcome) = outcome {
            submit.finish(&mut state, outcome);
            return;
        }
    }
}

/// Logs in the character the server has just renamed.
pub(super) fn login_after_rename_system(
    mut requests: MessageReader<LoginAfterRename>,
    mut state: ResMut<LoginConfirmState>,
    mut submit: Submit,
    mut commands: Commands,
) {
    let Some(LoginAfterRename(character)) = requests.read().last() else {
        return;
    };
    commands.insert_resource(SubmittedAfterRename);
    submit.finish(&mut state, Outcome::LogIn(character.clone()));
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Submit<'w> {
    prompt: ResMut<'w, LobbyPromptOpen>,
    selected: ResMut<'w, SelectedChar>,
    next: ResMut<'w, NextState<LauncherState>>,
}

impl Submit<'_> {
    /// Closes the prompt and, for Yes, submits the login.
    pub(super) fn finish(&mut self, state: &mut LoginConfirmState, outcome: Outcome) {
        state.0 = None;
        self.prompt.0 = false;
        if let Outcome::LogIn(character) = outcome {
            self.selected.0 = Some(character);
            self.next.set(LauncherState::ConnectInFlight);
        }
    }
}

/// Leaving the roster closes any prompt without logging in.
pub(super) fn close_login_confirm(
    mut state: ResMut<LoginConfirmState>,
    mut prompt: ResMut<LobbyPromptOpen>,
) {
    state.0 = None;
    prompt.0 = false;
}
