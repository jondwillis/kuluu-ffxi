//! The songs the server and the event scripts set on the zone's music slots.

use ffxi_event::EventCue;
use ffxi_proto::decode::ServerLogin;
use ffxi_vocab::vana_time::is_night_music_hour;

use crate::event_bus::EventSender;
use crate::state::{AgentEvent, MUSIC_SLOT_COUNT};

// vendor/server/data/enums/music_slot.yaml MusicSlot.
const DAY_SLOT: u8 = 0;
const NIGHT_SLOT: u8 = 1;
const BATTLE_SOLO_SLOT: usize = 2;
const BATTLE_PARTY_SLOT: usize = 3;
/// The battle song of a monstrosity (docs/charts/audio-event-and-zone-in-music.md).
pub(crate) const MONSTROSITY_BATTLE_SONG: u16 = 70;

/// The songs a zone-in puts in the slots from the s2c 0x00A songs. A monstrosity has its own
/// battle songs: the 0x00A IsMonstrosity word is set, or the main job is Monstrosity. This
/// applies at the zone-in only; a later s2c 0x05F writes any slot.
pub(crate) fn zone_in_songs(
    mut songs: [u16; 5],
    is_monstrosity: Option<u16>,
    main_job: u8,
) -> [u16; 5] {
    if is_monstrosity.is_some_and(|word| word != 0)
        || main_job == ffxi_proto::monstrosity::MONSTROSITY_JOB
    {
        songs[BATTLE_SOLO_SLOT] = MONSTROSITY_BATTLE_SONG;
        songs[BATTLE_PARTY_SLOT] = MONSTROSITY_BATTLE_SONG;
    }
    songs
}

/// Sends the music of an s2c 0x00A zone-in: the Mog House song ask, then each slot's song.
pub(crate) fn enter_zone_music(
    zone_songs: &mut ZoneSongs,
    login: &ServerLogin,
    main_job: u8,
    event_tx: &EventSender,
) {
    if login.myroom.is_some_and(|m| m.plays_mog_house_music()) {
        let _ = event_tx.send(AgentEvent::MogHouseMusic);
    }
    let Some(songs) = login.music_num else {
        return;
    };
    let songs = zone_in_songs(songs, login.self_login_form, main_job);
    zone_songs.enter_zone(&songs);
    for (slot, track_id) in (0..).zip(songs) {
        tracing::info!(slot, track_id, "LOGIN MusicNum");
        let _ = event_tx.send(AgentEvent::MusicChanged { slot, track_id });
    }
}

/// The slot and song of an s2c 0x05F body, both u16. The reference drops a slot of 8 or above
/// (docs/orchestrion-research-20261202.md, section 2), so the whole u16 is read.
pub(crate) fn music_packet(body: &[u8]) -> Option<(u8, u16)> {
    let [slot_low, slot_high, song_low, song_high, ..] = *body else {
        return None;
    };
    let slot = u8::try_from(u16::from_le_bytes([slot_low, slot_high]))
        .ok()
        .filter(|&slot| slot < MUSIC_SLOT_COUNT)?;
    Some((slot, u16::from_le_bytes([song_low, song_high])))
}

/// The day and night songs of the current zone. The battle, mount, Mog House and fishing slots are
/// not held, so an event that starts over one of those songs reads the zone song here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ZoneSongs {
    day: Option<u16>,
    night: Option<u16>,
}

impl ZoneSongs {
    /// Takes the songs of an s2c 0x00A zone-in, one for each slot from the day slot on.
    pub(crate) fn enter_zone(&mut self, songs: &[u16]) {
        *self = Self::default();
        for (slot, &track) in (0..).zip(songs) {
            self.set(slot, track);
        }
    }

    /// Takes an s2c 0x05F body.
    pub(crate) fn take_packet(&mut self, body: &[u8]) {
        if let Some((slot, track)) = music_packet(body) {
            self.set(slot, track);
        }
    }

    /// Takes the songs an event script set, which stay after the event.
    pub(crate) fn note_cues(&mut self, cues: &[EventCue]) {
        for cue in cues {
            if let EventCue::MusicSong { slot, track, .. } = *cue {
                self.set(slot, track);
            }
        }
    }

    fn set(&mut self, slot: u8, track: u16) {
        match slot {
            DAY_SLOT => self.day = Some(track),
            NIGHT_SLOT => self.night = Some(track),
            _ => {}
        }
    }

    /// The song that plays at `vana_hour`. With no clock it is known only when both slots agree.
    pub(crate) fn playing(&self, vana_hour: Option<u32>) -> Option<u16> {
        match vana_hour {
            Some(hour) if is_night_music_hour(hour.into()) => self.night.or(self.day),
            Some(_) => self.day.or(self.night),
            None => self.day.filter(|_| self.day == self.night),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_music_packet_for_slot_8_or_above_is_dropped() {
        assert_eq!(music_packet(&[6, 0, 60, 0]), Some((6, 60)));
        assert_eq!(music_packet(&[7, 0, 60, 0]), Some((7, 60)));
        assert_eq!(music_packet(&[8, 0, 60, 0]), None);
        assert_eq!(music_packet(&[6, 1, 60, 0]), None);

        let mut songs = ZoneSongs::default();
        songs.take_packet(&[0, 1, 60, 0]);
        assert_eq!(songs, ZoneSongs::default());
        songs.take_packet(&[0, 0, 60, 0]);
        assert_eq!(songs.playing(Some(12)), Some(60));
    }

    #[test]
    fn the_playing_song_follows_the_hour_and_the_last_song_set() {
        let mut songs = ZoneSongs::default();
        assert_eq!(songs.playing(Some(12)), None);
        songs.enter_zone(&[60, 61, 57, 57, 212]);
        assert_eq!(songs.playing(Some(12)), Some(60));
        assert_eq!(songs.playing(Some(18)), Some(61));
        assert_eq!(songs.playing(None), None);
        songs.take_packet(&[1, 0, 60, 0]);
        assert_eq!(songs.playing(None), Some(60));
        songs.note_cues(&[EventCue::MusicSong {
            slot: 0,
            track: 64,
            volume: 127,
        }]);
        assert_eq!(songs.playing(Some(6)), Some(64));
        songs.enter_zone(&[]);
        assert_eq!(songs.playing(Some(6)), None);
    }
}
