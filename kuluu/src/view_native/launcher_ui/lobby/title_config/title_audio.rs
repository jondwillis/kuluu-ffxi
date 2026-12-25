//! Hands the title Config's song and volume to the audio plugins while the
//! lobby is up.

use bevy::prelude::*;
use kuluu_render::audio::{
    apply_title_request, installed_title_tracks, title_music_track, AudioMuteState, BgmSlots,
    TitleMusic, RANDOM_TITLE_CHOICE,
};

use super::model::TitleSettings;
use crate::view_native::launcher_ui::LauncherState;

/// What a screen does with the title music.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TitleScreenMusic {
    Play,
    /// A sign-in bounce between lobby screens keeps what already plays.
    Keep,
    Stop,
}

/// Unverified lead: the reference was heard on the title menu and its Config
/// window; the roster and the create and delete screens follow them.
pub(super) fn screen_music(state: Option<&LauncherState>) -> TitleScreenMusic {
    use LauncherState as S;
    match state {
        Some(
            S::TitleMenu
            | S::CharList
            | S::CharCreate
            | S::CharCreateConfirm
            | S::CharCreateInFlight
            | S::CharCreateError
            | S::CharDeleteConfirm
            | S::CharDeleteInFlight,
        ) => TitleScreenMusic::Play,
        Some(S::AuthInFlight) => TitleScreenMusic::Keep,
        _ => TitleScreenMusic::Stop,
    }
}

/// The song drawn for the random choice. It holds until the choice or the
/// lobby is left, so one visit plays one song.
#[derive(Default)]
pub(super) struct Drawn(Option<u16>);

pub(super) fn publish_title_audio(
    state: Option<Res<State<LauncherState>>>,
    settings: Res<TitleSettings>,
    slots: Option<Res<BgmSlots>>,
    music: Option<ResMut<TitleMusic>>,
    mute: Option<ResMut<AudioMuteState>>,
    mut drawn: Local<Drawn>,
) {
    let (Some(mut music), Some(mut mute)) = (music, mute) else {
        return;
    };
    let request = match screen_music(state.as_deref().map(State::get)) {
        TitleScreenMusic::Keep => return,
        TitleScreenMusic::Stop => {
            drawn.0 = None;
            None
        }
        TitleScreenMusic::Play => {
            let choice = settings.0.music;
            let track = if choice == RANDOM_TITLE_CHOICE {
                *drawn.0.get_or_insert_with(|| {
                    let installed = slots
                        .and_then(|slots| slots.install_root.clone())
                        .map(|root| installed_title_tracks(&root))
                        .unwrap_or_default();
                    title_music_track(choice, &installed, clock_seed())
                })
            } else {
                drawn.0 = None;
                title_music_track(choice, &[], 0)
            };
            Some((track, settings.0.volume))
        }
    };
    apply_title_request(request, &mut music, &mut mute);
}

fn clock_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title_track(app: &App) -> Option<u16> {
        app.world().resource::<TitleMusic>().0.map(|track| track.id)
    }

    fn publish(screen: LauncherState, music: u8, volume: u8) -> App {
        let mut settings = TitleSettings::default();
        settings.0.music = music;
        settings.0.volume = volume;
        let mut app = App::new();
        app.insert_resource(settings)
            .insert_resource(State::new(screen))
            .init_resource::<TitleMusic>()
            .init_resource::<AudioMuteState>()
            .init_resource::<Time>()
            .add_systems(Update, publish_title_audio);
        app.update();
        app
    }

    #[test]
    fn a_lobby_screen_asks_for_the_chosen_song_at_the_chosen_volume() {
        let app = publish(LauncherState::TitleMenu, 2, 50);
        assert_eq!(title_track(&app), Some(242));
        let title = app.world().resource::<AudioMuteState>().title.unwrap();
        assert_eq!(title.effects, 0.5);
    }

    #[test]
    fn the_sign_in_form_plays_no_title_song() {
        let app = publish(LauncherState::Login, 2, 50);
        assert_eq!(title_track(&app), None);
        assert_eq!(app.world().resource::<AudioMuteState>().title, None);
    }

    fn advance(app: &mut App, screen: LauncherState, seconds: f32) {
        app.insert_resource(State::new(screen));
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(seconds));
        app.update();
    }

    /// A muted song is never spawned, and its hold still runs.
    #[test]
    fn the_newest_song_changes_across_lobby_screens_and_starts_over_on_a_new_visit() {
        let mut app = publish(LauncherState::TitleMenu, 0, 100);
        app.world_mut().resource_mut::<AudioMuteState>().bgm = true;
        advance(&mut app, LauncherState::AuthInFlight, 100.0);
        assert_eq!(title_track(&app), Some(34));
        advance(&mut app, LauncherState::CharList, 100.0);
        assert_eq!(title_track(&app), Some(108));
        advance(&mut app, LauncherState::Login, 1.0);
        assert_eq!(title_track(&app), None);
        advance(&mut app, LauncherState::TitleMenu, 1.0);
        assert_eq!(title_track(&app), Some(34));
    }
}
