use bevy::prelude::*;

use super::super::LobbyInputSet;
use super::input::{drop_pad_presses_on_return, title_config_keys_system};
use super::model::{ConfigCursor, TitleSettings};
use super::title_audio::publish_title_audio;
use super::view::{despawn_title_config, sync_title_config_view};
use crate::view_native::launcher_ui::{common, LauncherState};
use kuluu_render::audio::AudioSet;

/// The title Config window over the title menu: title music, volume, Logout
/// Destination, background aspect ratio, and the Gamepad and Display
/// buttons. The Display button shows the launcher's graphics screen. It owns
/// [`TitleSettings`] and its store entry. The aspect ratio is the shared
/// Config > Misc. 2 value in
/// [`ConfigStoreRes`](crate::view_native::config_pages::ConfigStoreRes). The music
/// plugin plays the chosen song at the chosen volume in the lobby, and the Logout
/// Destination picks the screen after `/logout`.
pub(crate) struct TitleConfigPlugin;

impl Plugin for TitleConfigPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TitleSettings>()
            .init_resource::<ConfigCursor>()
            .add_systems(Startup, load_title_settings)
            .add_systems(Update, publish_title_audio.before(AudioSet::Music))
            .add_systems(
                OnEnter(LauncherState::TitleMenu),
                drop_pad_presses_on_return,
            )
            .add_systems(OnExit(LauncherState::TitleMenu), despawn_title_config)
            .add_systems(
                Update,
                (
                    title_config_keys_system
                        .in_set(LobbyInputSet::Config)
                        // Reads the key synthesized from a pad press in that frame, so a
                        // window over this one closes without closing this one too.
                        .after(common::launcher_focus_nav_system)
                        .before(AudioSet::Play),
                    sync_title_config_view.after(LobbyInputSet::Screen),
                )
                    .run_if(in_state(LauncherState::TitleMenu)),
            );
    }
}

fn load_title_settings(mut settings: ResMut<TitleSettings>) {
    settings.0 = crate::launcher_store::load().title_config;
}
