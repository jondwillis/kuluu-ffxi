//! Hands the title Config's song and volume to the audio plugins while the
//! lobby is up.

use bevy::prelude::*;
use ffxi_dat::creation_cues::creation_music_track;
use kuluu_render::audio::{
    apply_title_request, installed_title_tracks, title_music_track, title_track_runs,
    AudioMuteState, BgmSlots, TitleMusic, TitleSchedule, TitleTrack, RANDOM_TITLE_CHOICE,
};

use super::model::TitleSettings;
use crate::view_native::launcher_backdrop::creation_movie::{CreationRace, CreationView};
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
            | S::SettingsSlots
            | S::SettingsConfirm
            | S::SettingsNotice
            | S::CharDeleteConfirm
            | S::CharDeleteInFlight,
        ) => TitleScreenMusic::Play,
        // The graphics screen keeps what plays: title Config opens it, and no
        // song plays when the server list does.
        Some(S::AuthInFlight | S::Graphics) => TitleScreenMusic::Keep,
        _ => TitleScreenMusic::Stop,
    }
}

/// The song of the race movie that plays behind character creation.
fn movie_song(race: Option<&CreationRace>, view: Option<&CreationView>) -> Option<u16> {
    matches!(view, Some(CreationView::Playing(_)))
        .then(|| creation_music_track(race?.0?))
        .flatten()
}

/// Publishes the lobby's track and volume. The schedule lasts one lobby visit,
/// so the random choice plays one song and the newest song keeps its time
/// across the lobby screens.
pub(super) fn publish_title_audio(
    state: Option<Res<State<LauncherState>>>,
    settings: Res<TitleSettings>,
    time: Res<Time>,
    slots: Option<Res<BgmSlots>>,
    music: Option<ResMut<TitleMusic>>,
    mute: Option<ResMut<AudioMuteState>>,
    race: Option<Res<CreationRace>>,
    view: Option<Res<CreationView>>,
    mut schedule: Local<TitleSchedule>,
) {
    let (Some(mut music), Some(mut mute)) = (music, mute) else {
        return;
    };
    match screen_music(state.as_deref().map(State::get)) {
        TitleScreenMusic::Keep => {}
        TitleScreenMusic::Stop => *schedule = TitleSchedule::default(),
        TitleScreenMusic::Play => {
            let choice = settings.0.music;
            schedule.choose(choice, || {
                let installed = slots
                    .as_ref()
                    .filter(|_| choice == RANDOM_TITLE_CHOICE)
                    .and_then(|slots| slots.install_root.as_deref())
                    .map(installed_title_tracks)
                    .unwrap_or_default();
                title_music_track(choice, &installed, clock_seed())
            });
        }
    }
    let movie_song = movie_song(race.as_deref(), view.as_deref())
        .filter(|_| screen_music(state.as_deref().map(State::get)) == TitleScreenMusic::Play);
    // The title song's time does not run while the movie's song holds the slot.
    let title_runs = movie_song.is_none() && title_track_runs(slots.as_deref(), &mute);
    schedule.advance(time.delta_secs(), title_runs);
    let track = movie_song
        .map(TitleTrack::chosen)
        .or_else(|| schedule.track());
    let request = track.map(|track| (track, settings.0.volume));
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

    /// Unverified lead, as for the roster: the File Slot picker and confirm
    /// stand over the roster, so its song goes on.
    #[test]
    fn the_file_slot_screens_keep_the_roster_song() {
        for state in [LauncherState::SettingsSlots, LauncherState::SettingsConfirm] {
            let app = publish(state.clone(), 2, 50);
            assert_eq!(title_track(&app), Some(242), "{state:?}");
        }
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

    #[test]
    fn a_playing_race_movie_asks_for_its_own_song_until_it_stops() {
        use crate::view_native::launcher_backdrop::creation_movie::CreationShotView;
        let mut app = publish(LauncherState::CharCreate, 2, 50);
        app.insert_resource(CreationRace(Some(2)))
            .insert_resource(CreationView::Loading);
        app.update();
        assert_eq!(title_track(&app), Some(242), "the field is still loading");
        app.insert_resource(CreationView::Playing(CreationShotView {
            seconds: 0.0,
            camera: Transform::default(),
            fov: 1.0,
            mark: Vec3::ZERO,
            heading: Quat::IDENTITY,
        }));
        app.update();
        assert_eq!(title_track(&app), Some(168));
        app.insert_resource(CreationView::None);
        app.update();
        assert_eq!(title_track(&app), Some(242));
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
