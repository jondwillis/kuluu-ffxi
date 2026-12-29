use bevy::prelude::*;
use kuluu_render::audio::AudioSet;

use super::super::LobbyInputSet;
use super::input::{close_login_confirm, login_after_rename_system, login_confirm_keys_system};
use super::model::LoginConfirmState;
use super::view::sync_login_confirm_view;
use crate::view_native::launcher_ui::LauncherState;

/// 'Log in with "Name"?' over the roster. Yes logs in; No closes it and
/// leaves the roster cursor on the slot. The prompt stays inside
/// `LauncherState::CharList`, so the roster and its scene stay drawn behind.
pub(crate) struct LoginConfirmPlugin;

impl Plugin for LoginConfirmPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LoginConfirmState>()
            .add_systems(OnExit(LauncherState::CharList), close_login_confirm)
            .add_systems(
                Update,
                (
                    login_confirm_keys_system
                        .in_set(LobbyInputSet::Prompt)
                        .before(AudioSet::Play),
                    login_after_rename_system.in_set(LobbyInputSet::Prompt),
                    sync_login_confirm_view.after(LobbyInputSet::Prompt),
                )
                    .run_if(in_state(LauncherState::CharList)),
            )
            .add_systems(
                OnExit(LauncherState::CharList),
                sync_login_confirm_view.after(close_login_confirm),
            );
    }
}
