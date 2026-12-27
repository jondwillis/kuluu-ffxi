//! The music and the sound cues of the race movies
//! (docs/character-creation-movie-format-implement-084c-w722-20261226.json).

use crate::archive::DatRoot;
use crate::chunk::walk;
use crate::creation_movie::{load_file, read_u32, CreationMovieError, Result};
use crate::kind::ChunkKind;
use crate::sep::Sep;

/// The cue lists and the sound chunks, one file per race in race order.
const CUE_FILES: u32 = 31_728;
const SOUND_FILES: u32 = 31_736;
const RACES: u8 = 8;

/// The song of each race's movie, in race order.
const MUSIC_TRACKS: [u16; RACES as usize] = [133, 168, 132, 131, 167, 130, 166, 165];

const MAGIC: &[u8] = b"OC:01.00";
/// The first list is the one of the body movie: its marker, its count twice,
/// then its records.
const LIST: usize = 0x18;
const RECORDS: usize = 0x24;
const RECORD_BYTES: usize = 12;
const LIST_MARKER: u32 = u32::MAX;

/// Movie frames in a second.
const FRAME_RATE: f32 = 30.0;

/// The song that plays with the movie of `race`, numbered 1 to 8 from Hume male
/// to Galka.
pub fn creation_music_track(race: u8) -> Option<u16> {
    MUSIC_TRACKS.get(usize::from(race).checked_sub(1)?).copied()
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Cue {
    seconds: f32,
    se_id: u32,
}

/// The sounds one race's movie plays, by movie time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CreationCues {
    cues: Vec<Cue>,
}

impl CreationCues {
    pub fn load(root: &DatRoot, race: u8) -> Result<Self> {
        if !(1..=RACES).contains(&race) {
            return Err(CreationMovieError::Race(race));
        }
        let offset = u32::from(race - 1);
        let sounds = load_file(root, SOUND_FILES + offset, |bytes| Ok(sound_ids(bytes)))?;
        load_file(root, CUE_FILES + offset, |bytes| {
            Self::parse(bytes, &sounds)
        })
    }

    /// Reads a cue list against the `(name, se id)` pairs of its sound chunks.
    fn parse(list: &[u8], sounds: &[([u8; 4], u32)]) -> Result<Self> {
        if !list.starts_with(MAGIC) || read_u32(list, LIST, "cue list")? != LIST_MARKER {
            return Err(CreationMovieError::Kind);
        }
        let count = read_u32(list, LIST + 4, "cue list")? as usize;
        if count > list.len() / RECORD_BYTES {
            return Err(CreationMovieError::Truncated("cue list"));
        }
        let mut cues = Vec::with_capacity(count);
        for record in 0..count {
            let at = RECORDS + record * RECORD_BYTES;
            let frame = read_u32(list, at + 4, "cue")?;
            let number = read_u32(list, at + 8, "cue")?;
            let name = format!("{number:04}");
            if let Some(&(_, se_id)) = sounds.iter().find(|(found, _)| found == name.as_bytes()) {
                cues.push(Cue {
                    seconds: frame as f32 / FRAME_RATE,
                    se_id,
                });
            }
        }
        Ok(Self { cues })
    }

    /// The sounds the movie passes while it runs from `from` to `to` seconds.
    /// `to` may lie past the end of a loop of `duration` seconds: the sounds on
    /// the last frame play, and those at the start of the next loop follow.
    pub fn due(&self, from: f32, to: f32, duration: f32) -> impl Iterator<Item = u32> + '_ {
        let passed = move |start: f32, end: f32| {
            self.cues
                .iter()
                .filter(move |cue| cue.seconds >= start && cue.seconds < end)
                .map(|cue| cue.se_id)
        };
        let end = if to < duration { to } else { f32::INFINITY };
        passed(from, end).chain(passed(0.0, (to - duration).min(from)))
    }
}

fn sound_ids(bytes: &[u8]) -> Vec<([u8; 4], u32)> {
    walk(bytes)
        .map_while(std::result::Result::ok)
        .filter(|chunk| ChunkKind::from_u8(chunk.kind) == Some(ChunkKind::Sep))
        .filter_map(|chunk| {
            let sep = Sep::parse(chunk.name, chunk.data).ok()?;
            Some((sep.name, sep.se_id))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(records: &[(u32, u32)]) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        let count = records.len() as u32;
        let mut words = vec![1, LIST_MARKER, 6, 6, LIST_MARKER, count, count];
        for &(frame, number) in records {
            words.extend([0, frame, number]);
        }
        bytes.extend(words.iter().flat_map(|word| word.to_le_bytes()));
        bytes
    }

    fn cues() -> CreationCues {
        let sounds = [(*b"0032", 7), (*b"4017", 24_017)];
        let records = [(3, 32), (60, 4017), (90, 9999)];
        CreationCues::parse(&list(&records), &sounds).unwrap()
    }

    #[test]
    fn a_cue_names_its_sound_by_four_digits() {
        let due: Vec<_> = cues().due(0.0, 10.0, 10.0).collect();
        assert_eq!(due, [7, 24_017], "the name without a chunk plays nothing");
    }

    #[test]
    fn a_cue_fires_once_as_the_movie_passes_it() {
        let cues = cues();
        let due = |from, to| cues.due(from, to, 10.0).collect::<Vec<_>>();
        assert_eq!(due(0.0, 0.1), [] as [u32; 0]);
        assert_eq!(due(0.1, 0.2), [7]);
        assert_eq!(due(1.9, 2.0), [] as [u32; 0]);
        assert_eq!(due(2.0, 2.1), [24_017]);
    }

    #[test]
    fn a_new_loop_plays_the_cues_at_its_start() {
        let due: Vec<_> = cues().due(9.9, 10.2, 10.0).collect();
        assert_eq!(due, [7]);
    }

    #[test]
    fn a_cue_on_the_last_frame_plays_once_as_the_loop_ends() {
        let cues = cues();
        let due = |from, to| cues.due(from, to, 2.0).collect::<Vec<_>>();
        assert_eq!(due(1.9, 1.95), [] as [u32; 0]);
        assert_eq!(due(1.95, 2.05), [24_017]);
        assert_eq!(due(0.05, 0.08), [] as [u32; 0]);
    }

    #[test]
    fn each_race_has_its_own_song() {
        assert_eq!(creation_music_track(1), Some(133));
        assert_eq!(creation_music_track(8), Some(165));
        assert_eq!(creation_music_track(0), None);
        assert_eq!(creation_music_track(9), None);
    }

    #[test]
    fn a_list_that_is_cut_short_is_an_error() {
        let mut bytes = list(&[(3, 32)]);
        bytes.truncate(RECORDS + 4);
        assert!(CreationCues::parse(&bytes, &[]).is_err());
    }

    #[test]
    fn every_installed_race_finds_every_cue_within_its_movie() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        for (race, count) in (1..=RACES).zip([122, 103, 34, 67, 116, 258, 97, 44]) {
            let cues = CreationCues::load(&root, race).unwrap();
            let duration = crate::creation_movie::CreationMovie::load(&root, race)
                .unwrap()
                .duration();
            assert_eq!(cues.cues.len(), count, "race {race}");
            assert!(cues.cues.iter().all(|cue| cue.seconds <= duration));
        }
    }
}
