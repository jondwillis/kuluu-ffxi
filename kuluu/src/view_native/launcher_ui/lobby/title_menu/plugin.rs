use bevy::prelude::*;
use kuluu_render::audio::AudioSet;

use super::super::LobbyInputSet;
use super::input::title_keys_system;
use super::model::TitleCursor;
use super::view::{despawn_title_menu, redraw_title_menu_system, spawn_title_menu};
use crate::view_native::launcher_ui::{LauncherState, SignInLanding};

/// The title menu after sign-in: Select, Create and Delete Character, Config
/// and Back. It owns the sign-in landing, so a sign-in or a `/logout` opens
/// it instead of the roster.
pub(crate) struct TitleMenuPlugin;

impl Plugin for TitleMenuPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SignInLanding(LauncherState::TitleMenu))
            .init_resource::<TitleCursor>()
            .add_systems(OnEnter(LauncherState::TitleMenu), spawn_title_menu)
            .add_systems(OnExit(LauncherState::TitleMenu), despawn_title_menu)
            .add_systems(
                Update,
                (
                    title_keys_system
                        .in_set(LobbyInputSet::Screen)
                        .before(AudioSet::Play),
                    // In the set so a window over the menu writes the help bar after it.
                    redraw_title_menu_system.in_set(LobbyInputSet::Screen),
                )
                    .chain()
                    .run_if(in_state(LauncherState::TitleMenu)),
            );
    }
}
