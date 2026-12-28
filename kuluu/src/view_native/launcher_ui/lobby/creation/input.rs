//! Stage input: Up and Down choose a row, Enter advances and Escape steps
//! back.

use std::time::SystemTime;

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;

use super::super::input::{self, LobbyKey};
use super::model::{self, CreationStage};
use super::names;
use super::requests::{CreationRefusal, CreationWorlds, LobbyRequest};
use super::view::CreationRoot;
use super::CreationFlow;
use crate::view_native::gamepad_input::LauncherNav;
use crate::view_native::launcher_ui::{CharCreateForm, LauncherState};
use crate::view_native::widgets::TextField;
use crate::view_native::DatRootRes;

pub(super) fn keys_system(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    mut stage: ResMut<CreationStage>,
    mut form: ResMut<CharCreateForm>,
    mut flow: ResMut<CreationFlow>,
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
            refusal.dismiss(&mut stage, &mut request);
        }
        return;
    }
    match key {
        LobbyKey::Up => choose(&mut form, *stage, &worlds, -1),
        LobbyKey::Down => choose(&mut form, *stage, &worlds, 1),
        LobbyKey::Confirm if *stage == CreationStage::Pass => {
            *request = LobbyRequest::CheckWanted;
        }
        LobbyKey::Confirm => confirm(&mut stage, &form, &mut next),
        LobbyKey::Cancel => match stage.back() {
            Some(previous) => *stage = previous,
            None => {
                flow.end(&mut form);
                next.set(LauncherState::TitleMenu);
            }
        },
        LobbyKey::Left | LobbyKey::Right => {}
    }
}

/// The numeric keypad's `+`, or the pad's North button, puts a new name in the field of the name
/// stage.
pub(super) fn random_name_key(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    stage: Res<CreationStage>,
    mut form: ResMut<CharCreateForm>,
    mut fields: Query<&mut TextField>,
    request: Res<LobbyRequest>,
    refusal: Res<CreationRefusal>,
    dat: Option<Res<DatRootRes>>,
) {
    let pressed = keys
        .read()
        .any(|key| key.state.is_pressed() && !key.repeat && key.key_code == KeyCode::NumpadAdd);
    let pressed = pad.read().any(|nav| *nav == LauncherNav::Secondary) || pressed;
    if !pressed || *stage != CreationStage::Name || !request.is_idle() || refusal.0.is_some() {
        return;
    }
    let seed = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64);
    let root = dat.as_deref().and_then(DatRootRes::get).map(|root| &**root);
    let name = names::random_name(form.race, root, seed);
    for mut field in &mut fields {
        field.cursor = name.len();
        field.value.clone_from(&name);
    }
    form.name = name;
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
    next: &mut NextState<LauncherState>,
) {
    // The world rows are the server's; Enter waits for them. A short name is
    // refused only when the pass stage ends.
    let waiting = match **stage {
        CreationStage::World => form.world_name.is_empty(),
        CreationStage::Name => form.name.is_empty(),
        _ => false,
    };
    if waiting {
        return;
    }
    match stage.next() {
        Some(following) => **stage = following,
        None => next.set(LauncherState::CharCreateConfirm),
    }
}
