//! Stage input: Up and Down choose a row, Enter advances and Escape steps
//! back.

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;

use super::super::input::{self, LobbyKey};
use super::model::{self, CreationStage};
use super::requests::{CreationRefusal, CreationWorlds, LobbyRequest};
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
    worlds: Res<CreationWorlds>,
    mut request: ResMut<LobbyRequest>,
    mut refusal: ResMut<CreationRefusal>,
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
    if !request.is_idle() {
        return;
    }
    if refusal.0.is_some() {
        if matches!(key, LobbyKey::Confirm | LobbyKey::Cancel) {
            if let Some(back_to) = refusal.dismiss() {
                *stage = back_to;
            }
        }
        return;
    }
    match key {
        LobbyKey::Up => choose(&mut form, *stage, &worlds, -1),
        LobbyKey::Down => choose(&mut form, *stage, &worlds, 1),
        LobbyKey::Confirm if *stage == CreationStage::Pass => {
            *request = LobbyRequest::CheckWanted;
        }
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

/// Moves the current stage's selection by `delta`.
fn choose(form: &mut CharCreateForm, stage: CreationStage, worlds: &CreationWorlds, delta: i32) {
    if stage != CreationStage::World {
        model::cycle(form, stage, delta);
        return;
    }
    let Some(list) = worlds.0.as_ref().filter(|list| !list.is_empty()) else {
        return;
    };
    let at = list
        .iter()
        .position(|world| world.name == form.world_name)
        .unwrap_or(0) as i32;
    let next = (at + delta).rem_euclid(list.len() as i32) as usize;
    form.world_name = list[next].name.clone();
}

/// Enter on the current stage, shared with a row click.
pub(super) fn confirm(
    stage: &mut ResMut<CreationStage>,
    form: &CharCreateForm,
    message: &mut CreationMessage,
    next: &mut NextState<LauncherState>,
) {
    // The world rows are the server's; Enter waits for them.
    if **stage == CreationStage::World && form.world_name.is_empty() {
        return;
    }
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
