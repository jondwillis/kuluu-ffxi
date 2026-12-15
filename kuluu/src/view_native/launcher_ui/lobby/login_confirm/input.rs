//! Login confirmation input. This is the lobby's only login submitter: Yes
//! selects the character and enters `ConnectInFlight`, whose entry starts
//! the connection.

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;

use super::super::input;
use super::super::{LobbyPromptOpen, LoginRequested};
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
        let outcome = state.0.as_mut().and_then(|confirm| confirm.apply(key));
        if let Some(outcome) = outcome {
            submit.finish(&mut state, outcome);
            return;
        }
    }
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
