use bevy::prelude::*;

use super::super::LobbyInputSet;
use super::input::title_config_keys_system;
use super::model::{ConfigCursor, TitleSettings};
use super::view::{despawn_title_config, sync_title_config_view};
use crate::view_native::launcher_ui::LauncherState;

/// The title Config window over the title menu: title music, volume, Logout
/// Destination, background aspect ratio, and the Gamepad and Display
/// buttons. It owns [`TitleSettings`] and its store entry. Only the Logout
/// Destination has a consumer today: it picks the screen after `/logout`.
pub(crate) struct TitleConfigPlugin;

impl Plugin for TitleConfigPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TitleSettings>()
            .init_resource::<ConfigCursor>()
            .add_systems(Startup, load_title_settings)
            .add_systems(OnExit(LauncherState::TitleMenu), despawn_title_config)
            .add_systems(
                Update,
                (
                    title_config_keys_system.in_set(LobbyInputSet::Config),
                    sync_title_config_view.after(LobbyInputSet::Screen),
                )
                    .run_if(in_state(LauncherState::TitleMenu)),
            );
    }
}

fn load_title_settings(mut settings: ResMut<TitleSettings>) {
    settings.0 = crate::launcher_store::load().title_config;
}
