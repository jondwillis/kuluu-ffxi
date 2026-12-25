//! The lobby's title music: the track of each title Config choice and the
//! gain of its volume slider.
//! docs/title-config-music-reference-observations-20261224.md records both.

use bevy::prelude::*;
use ffxi_audio::{find_audio, AudioKind};
use std::path::Path;

use super::{se_mixer, AudioMuteState, SLOT_COUNT};
use kuluu_render_core::audio_state::TitleAudio;

/// The playback slot of the title track, past the wire's music slots.
pub(super) const TITLE_SLOT: u8 = SLOT_COUNT as u8;

/// The track of each fixed choice: the newest song, then songs 1 to 6.
const CHOICE_TRACKS: [u16; 7] = [34, 108, 242, 179, 140, 58, 34];

/// The title Config choice that draws a song at random.
pub const RANDOM_TITLE_CHOICE: u8 = CHOICE_TRACKS.len() as u8;

/// The title track the lobby asks for. `None` leaves the slot music in charge.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TitleMusic(pub Option<u16>);

/// The track of `choice`. The random choice draws one of `installed` by
/// `seed`, or the newest song when the list is empty.
pub fn title_music_track(choice: u8, installed: &[u16], seed: u64) -> u16 {
    match CHOICE_TRACKS.get(usize::from(choice)) {
        Some(&track) => track,
        None if installed.is_empty() => CHOICE_TRACKS[0],
        None => installed[(seed % installed.len() as u64) as usize],
    }
}

/// The title songs that `install_root` holds, each once: the random choice's pool.
pub fn installed_title_tracks(install_root: &Path) -> Vec<u16> {
    let mut tracks = CHOICE_TRACKS.to_vec();
    tracks.sort_unstable();
    tracks.dedup();
    tracks.retain(|&track| find_audio(install_root, AudioKind::Bgm, u32::from(track)).is_some());
    tracks
}

/// The title volume at `percent` of its slider. Effects take the fraction as
/// their level; the music follows the same volume index on the effects curve,
/// relative to the full slider.
pub fn title_audio(percent: u8) -> TitleAudio {
    let effects = f32::from(percent.min(100)) / 100.0;
    let amplitude = |fraction| {
        let index = se_mixer::volume_index(1.0, 1.0, false, fraction);
        se_mixer::index_amplitude(index, se_mixer::CENTRE_PAN)
    };
    TitleAudio {
        music_gain: amplitude(effects) / amplitude(1.0),
        effects,
    }
}

/// Puts the title track and volume in force, or lifts both with `None`.
/// Writes only on a change, so a steady lobby does not mark the settings changed.
pub fn apply_title_request(
    request: Option<(u16, u8)>,
    music: &mut ResMut<TitleMusic>,
    mute: &mut ResMut<AudioMuteState>,
) {
    let track = TitleMusic(request.map(|(track, _)| track));
    if **music != track {
        **music = track;
    }
    let audio = request.map(|(_, percent)| title_audio(percent));
    if mute.title != audio {
        mute.title = audio;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_fixed_choice_plays_its_observed_track() {
        let tracks: Vec<u16> = (0..RANDOM_TITLE_CHOICE)
            .map(|choice| title_music_track(choice, &[], 0))
            .collect();
        assert_eq!(tracks, [34, 108, 242, 179, 140, 58, 34]);
    }

    #[test]
    fn the_random_choice_draws_from_the_installed_songs() {
        let installed = [34, 108, 140];
        assert_eq!(title_music_track(RANDOM_TITLE_CHOICE, &installed, 2), 140);
        assert_eq!(title_music_track(RANDOM_TITLE_CHOICE, &installed, 3), 34);
        assert_eq!(title_music_track(RANDOM_TITLE_CHOICE, &[], 3), 34);
    }

    /// Plays `frames` routine frames in host updates that do not match the paced step.
    fn play_frames(schedule: &mut TitleSchedule, frames: f32) {
        const UPDATE_SECS: f32 = 1.0 / 30.0;
        let updates = (frames / PACED_FRAMES_PER_SEC / UPDATE_SECS) as u32;
        for _ in 0..updates {
            schedule.advance(UPDATE_SECS, true);
        }
    }

    fn chosen(choice: u8) -> TitleSchedule {
        let mut schedule = TitleSchedule::default();
        schedule.choose(choice, || title_music_track(choice, &[], 0));
        schedule
    }

    fn track_id(schedule: &TitleSchedule) -> Option<u16> {
        schedule.track().map(|track| track.id)
    }

    #[test]
    fn the_newest_song_gives_way_to_the_march_after_its_hold() {
        let mut schedule = chosen(NEWEST_TITLE_CHOICE);
        assert_eq!(schedule.track(), Some(TitleTrack::chosen(34)));
        play_frames(&mut schedule, NEWEST_HOLD_FRAMES - 60.0);
        assert_eq!(track_id(&schedule), Some(34));
        play_frames(&mut schedule, 120.0);
        let march = schedule.track().unwrap();
        assert_eq!(march.id, 108);
        assert!((march.lead_fade_secs - 6.12).abs() < 0.01);
        play_frames(&mut schedule, 3.0 * NEWEST_HOLD_FRAMES);
        assert_eq!(schedule.track(), Some(march), "the march stays");
    }

    #[test]
    fn the_hold_counts_only_while_the_song_plays() {
        let mut schedule = chosen(NEWEST_TITLE_CHOICE);
        schedule.advance(500.0, false);
        assert_eq!(track_id(&schedule), Some(34));
        schedule.advance(500.0, true);
        assert_eq!(track_id(&schedule), Some(108));
    }

    #[test]
    fn a_song_chosen_by_number_or_at_random_never_gives_way() {
        for choice in 1..=RANDOM_TITLE_CHOICE {
            let mut schedule = chosen(choice);
            let first = schedule.track();
            schedule.advance(500.0, true);
            assert_eq!(schedule.track(), first, "choice {choice}");
        }
    }

    #[test]
    fn choosing_the_song_that_plays_leaves_its_hold_alone() {
        let choose = |schedule: &mut TitleSchedule, choice| {
            schedule.choose(choice, || title_music_track(choice, &[], 0));
        };
        let mut held = chosen(NEWEST_TITLE_CHOICE);
        choose(&mut held, 6);
        held.advance(500.0, true);
        assert_eq!(track_id(&held), Some(108));
        choose(&mut held, NEWEST_TITLE_CHOICE);
        assert_eq!(track_id(&held), Some(34), "a new choice restarts the song");
        held.advance(500.0, true);
        assert_eq!(track_id(&held), Some(108));

        let mut unheld = chosen(6);
        choose(&mut unheld, NEWEST_TITLE_CHOICE);
        unheld.advance(500.0, true);
        assert_eq!(track_id(&unheld), Some(34));
    }

    #[test]
    fn a_random_song_is_drawn_once_for_each_choice() {
        let mut schedule = TitleSchedule::default();
        schedule.choose(RANDOM_TITLE_CHOICE, || 140);
        schedule.choose(RANDOM_TITLE_CHOICE, || 58);
        assert_eq!(track_id(&schedule), Some(140));
    }

    /// The reference menu cue reads -298 at the full slider and -994 at half.
    #[test]
    fn the_slider_scales_along_the_effects_curve() {
        assert_eq!(title_audio(100).music_gain, 1.0);
        assert_eq!(title_audio(0).music_gain, 0.0);
        assert_eq!(title_audio(50).effects, 0.5);
        let half = 20.0 * title_audio(50).music_gain.log10();
        assert!((half - -6.96).abs() < 0.01, "{half} dB");
    }

    #[test]
    fn the_title_volume_replaces_the_in_world_volumes_only_while_set() {
        let mut mute = AudioMuteState {
            music: 0.2,
            effects: 0.4,
            ..Default::default()
        };
        mute.title = Some(title_audio(100));
        assert_eq!((mute.bgm_gain(), mute.effects_level()), (1.0, 1.0));
        mute.title = None;
        assert_eq!((mute.bgm_gain(), mute.effects_level()), (0.2, 0.4));
    }
}
