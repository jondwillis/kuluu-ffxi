use bevy::prelude::*;

use super::super::LobbyInputSet;
use super::input::pad_config_keys_system;
use super::model::PadCursor;
use super::view::{close_pad_config, sync_pad_config_view};
use crate::view_native::launcher_ui::{common, LauncherState};
use kuluu_render::audio::AudioSet;

/// The button-assignment window that title Config's Gamepad button asks for. It edits the live
/// [`PadBindings`](kuluu_render::PadBindings); the client configuration plugins save them.
pub(crate) struct PadConfigPlugin;

impl Plugin for PadConfigPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PadCursor>()
            .add_systems(OnExit(LauncherState::TitleMenu), close_pad_config)
            .add_systems(
                Update,
                (
                    pad_config_keys_system
                        .in_set(LobbyInputSet::ConfigPage)
                        .after(common::launcher_focus_nav_system)
                        .before(AudioSet::Play),
                    sync_pad_config_view.after(LobbyInputSet::ConfigPage),
                )
                    .run_if(in_state(LauncherState::TitleMenu)),
            );
    }
}
