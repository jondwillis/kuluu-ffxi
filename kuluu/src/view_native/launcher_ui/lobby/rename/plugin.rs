//! The rename plugin and its systems. It owns the 0x28 request and hands an
//! accepted character to the login.

use std::time::SystemTime;

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use kuluu_session::lobby_client::RenameOutcome;
use tokio::sync::oneshot;

use super::super::creation::random_name;
use super::super::login_confirm::Choice;
use super::super::{
    help_bar, input, LobbyInputSet, LobbyPromptOpen, LoginAfterRename, RenameRequested,
};
use super::model::{Answer, RefusedName, Rename, RenameState, Stage, Step};
use super::view::{sync_rename_view, sync_roster_help};
use crate::view_native::gamepad_input::LauncherNav;
use crate::view_native::launcher_ui::async_work::ErrorBox;
use crate::view_native::launcher_ui::lobby_dialog::PendingLobbyNotice;
use crate::view_native::launcher_ui::refusal::{RefusalNotice, RefusalPath};
use crate::view_native::launcher_ui::{
    CharListData, LauncherState, LoginErrorMsg, OpenedLobby, RuntimeHandle,
};
use crate::view_native::widgets::TextField;
use crate::view_native::DatRootRes;

/// The forced rename over the roster. It stays inside
/// `LauncherState::CharList`, so the roster and its scene stay drawn behind.
pub(crate) struct RosterRenamePlugin;

/// A click on an answer of the register question.
#[derive(Message, Clone, Copy)]
pub(super) struct RenameAnswered(pub Choice);

impl Plugin for RosterRenamePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RenameState>()
            .init_resource::<RefusedName>()
            .add_message::<LoginAfterRename>()
            .add_message::<RenameAnswered>()
            .add_systems(OnExit(LauncherState::CharList), close_rename)
            // A refused name is remembered until character select is left.
            .add_systems(OnEnter(LauncherState::TitleMenu), forget_refused_name)
            .add_systems(OnEnter(LauncherState::Login), forget_refused_name)
            .add_systems(
                Update,
                (
                    (rename_keys_system, poll_rename_system)
                        .chain()
                        .in_set(LobbyInputSet::Prompt),
                    random_name_key.after(LobbyInputSet::Prompt),
                    (sync_rename_view, sync_roster_help, help_bar::scroll)
                        .chain()
                        .after(LobbyInputSet::Prompt),
                )
                    .run_if(in_state(LauncherState::CharList)),
            )
            .add_systems(
                OnExit(LauncherState::CharList),
                (sync_rename_view, sync_roster_help)
                    .chain()
                    .after(close_rename),
            );
    }
}

/// Closes the rename and hands the roster its keys back.
fn end(state: &mut RenameState, prompt: &mut LobbyPromptOpen) {
    state.0 = None;
    prompt.0 = false;
}

fn close_rename(mut state: ResMut<RenameState>, mut prompt: ResMut<LobbyPromptOpen>) {
    if state.0.is_some() {
        end(&mut state, &mut prompt);
    }
}

fn forget_refused_name(mut refused: ResMut<RefusedName>) {
    refused.clear();
}

/// Opens the notice on a roster request and steps it from the keys. The keys
/// of the frame that opened it are dropped, so the Enter that chose the slot
/// does not also answer it.
fn rename_keys_system(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    mut requests: MessageReader<RenameRequested>,
    mut answers: MessageReader<RenameAnswered>,
    mut state: ResMut<RenameState>,
    mut prompt: ResMut<LobbyPromptOpen>,
    mut error: ResMut<LoginErrorMsg>,
    mut next: ResMut<NextState<LauncherState>>,
    opened: Res<OpenedLobby>,
    runtime: Res<RuntimeHandle>,
    refused: Res<RefusedName>,
    dat: Option<Res<DatRootRes>>,
) {
    let pressed = input::read(&mut keys, &mut pad);
    let clicked = answers.read().last().map(|answer| answer.0);
    if let Some(RenameRequested(character)) = requests.read().last() {
        state.0 = Some(Rename::new(character.clone()));
        prompt.0 = true;
        return;
    }
    let Some(rename) = state.0.as_mut() else {
        return;
    };
    let step = clicked
        .and_then(|choice| rename.on_answer(choice))
        .or_else(|| pressed.into_iter().find_map(|key| rename.on_key(key)));
    let Some(step) = step else {
        return;
    };
    match step {
        Step::OpenEntry => {
            rename.name.clear();
            rename.stage = Stage::Entry;
        }
        Step::Ask(cursor) => rename.stage = Stage::Confirm(cursor),
        Step::Close => end(&mut state, &mut prompt),
        Step::Submit => {
            if let Some(code) = refused.local_code(&rename.name) {
                rename.name.clear();
                rename.stage =
                    Stage::Refused(PendingLobbyNotice::name_refused(dat.as_deref(), code).text);
                return;
            }
            let Some((handle, auth)) = opened.0.lock().ok().and_then(|mut slot| {
                (slot.handle.is_some() && slot.auth.is_some())
                    .then(|| slot.handle.take().zip(slot.auth.take()))
                    .flatten()
            }) else {
                end(&mut state, &mut prompt);
                error.0 = "no live lobby session available - please log in again".to_owned();
                next.set(LauncherState::LoginError);
                return;
            };
            let (tx, rx) = oneshot::channel();
            let char_id = rename.character.char_id;
            let name = rename.name.clone();
            runtime.0.spawn(async move {
                let reply = handle.rename_character(&auth, char_id, &name).await;
                let _ = tx.send((reply, auth));
            });
            rename.stage = Stage::Checking(rx);
        }
    }
}

/// The numeric keypad's `+`, or the pad's North button, puts a new name in the field.
fn random_name_key(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    mut state: ResMut<RenameState>,
    mut fields: Query<&mut TextField>,
    dat: Option<Res<DatRootRes>>,
) {
    let pressed = keys
        .read()
        .any(|key| key.state.is_pressed() && !key.repeat && key.key_code == KeyCode::NumpadAdd);
    let pressed = pad.read().any(|nav| *nav == LauncherNav::Secondary) || pressed;
    let Some(rename) = state.0.as_mut() else {
        return;
    };
    if !pressed || !matches!(rename.stage, Stage::Entry) {
        return;
    }
    let seed = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64);
    let root = dat.as_deref().and_then(DatRootRes::get).map(|root| &**root);
    let name = random_name(rename.character.race, root, seed);
    for mut field in &mut fields {
        field.cursor = name.len();
        field.value.clone_from(&name);
    }
    rename.name = name;
}

/// Applies the server's answer: the login for an accepted name, or the
/// refusal box.
fn poll_rename_system(
    mut state: ResMut<RenameState>,
    mut prompt: ResMut<LobbyPromptOpen>,
    mut chars: ResMut<CharListData>,
    mut refused: ResMut<RefusedName>,
    mut login: MessageWriter<LoginAfterRename>,
    mut error_box: ErrorBox,
    mut next: ResMut<NextState<LauncherState>>,
    opened: Res<OpenedLobby>,
    dat: Option<Res<DatRootRes>>,
) {
    let reply = {
        let Some(Stage::Checking(rx)) = state
            .bypass_change_detection()
            .0
            .as_mut()
            .map(|rename| &mut rename.stage)
        else {
            return;
        };
        match rx.try_recv() {
            Ok(reply) => Some(reply),
            Err(oneshot::error::TryRecvError::Empty) => return,
            Err(oneshot::error::TryRecvError::Closed) => None,
        }
    };
    let (handle, auth, refusal) = match reply {
        Some((Ok(RenameOutcome::Renamed(handle)), auth)) => {
            chars.0 = handle.chars().to_vec();
            (handle, auth, None)
        }
        Some((Ok(RenameOutcome::Refused { handle, refusal }), auth)) => {
            (handle, auth, Some(refusal.code))
        }
        failed => {
            end(&mut state, &mut prompt);
            let message = match failed {
                Some((Err(err), _)) => format!("{err:#}"),
                _ => "rename task dropped its sender".to_owned(),
            };
            tracing::error!(error = %message, "rename request failed");
            error_box.fail(message);
            next.set(LauncherState::LoginError);
            return;
        }
    };
    let Some(rename) = state.0.as_mut() else {
        return;
    };
    let answer = rename.answered(refusal, &mut refused);
    // The lobby session is dropped with character select.
    if answer == Answer::LeaveSelect {
        end(&mut state, &mut prompt);
        error_box.refuse(RefusalNotice {
            path: RefusalPath::Select,
            code: refusal,
        });
        next.set(LauncherState::LoginError);
        return;
    }
    if let Ok(mut slot) = opened.0.lock() {
        slot.handle = Some(handle);
        slot.auth = Some(auth);
    }
    match answer {
        Answer::Login => {
            let char_id = rename.character.char_id;
            if let Some(character) = chars.0.iter().find(|slot| slot.char_id == char_id) {
                login.write(LoginAfterRename(character.clone()));
            }
            end(&mut state, &mut prompt);
        }
        Answer::Refusal(code) => {
            rename.name.clear();
            rename.stage =
                Stage::Refused(PendingLobbyNotice::name_refused(dat.as_deref(), code).text);
        }
        Answer::LeaveSelect => {}
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::input::pad_press;
    use super::*;

    #[test]
    fn one_pad_press_is_one_step_of_the_rename() {
        let runtime = tokio::runtime::Runtime::new().expect("a test runtime");
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<LauncherState>()
            .add_message::<RenameRequested>()
            .add_message::<RenameAnswered>()
            .init_resource::<LobbyPromptOpen>()
            .init_resource::<LoginErrorMsg>()
            .init_resource::<OpenedLobby>()
            .init_resource::<RefusedName>()
            .insert_resource(RuntimeHandle(runtime.handle().clone()))
            .insert_resource(RenameState(Some(Rename::new(Default::default()))))
            .add_systems(Update, rename_keys_system);
        pad_press::add_focus_nav(&mut app);

        pad_press::press(&mut app, LauncherNav::Confirm);
        assert!(matches!(
            app.world()
                .resource::<RenameState>()
                .0
                .as_ref()
                .map(|r| &r.stage),
            Some(Stage::Entry)
        ));

        pad_press::press(&mut app, LauncherNav::Cancel);
        assert!(app.world().resource::<RenameState>().0.is_none());
    }
}
