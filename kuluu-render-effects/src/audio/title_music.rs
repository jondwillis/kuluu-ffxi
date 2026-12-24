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
