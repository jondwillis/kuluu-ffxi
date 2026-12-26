//! The music player state that the event VM's music opcodes read.
//!
//! The reference has one music server for the client. 0x5C sub 0xB0 reads
//! whether its stream plays, and 0x9A waits on the slot it selects
//! (docs/event-music-research-20261202.md).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

const ATTACHED: u32 = 1 << 31;
const PLAYING: u32 = 1 << 30;
const HAS_SLOT: u32 = 1 << 29;
const HAS_TRACK: u32 = 1 << 28;
const SLOT_SHIFT: u32 = 16;
const SLOT_MASK: u32 = 0x0f;
const TRACK_MASK: u32 = 0xffff;

/// What a music player publishes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MusicState {
    /// A selected song's stream runs. A muted stream runs too.
    pub playing: bool,
    /// The BGM slot the player selects, when one holds a song.
    pub slot: Option<u8>,
    /// The song of that slot.
    pub track: Option<u16>,
}

/// A shared view of the client's music player for event VMs.
///
/// The music owner publishes into one handle. A session with no music player
/// never publishes, and [`state`](Self::state) then reads `None`.
#[derive(Clone, Debug, Default)]
pub struct MusicReadout(Arc<AtomicU32>);

impl MusicReadout {
    pub fn publish(&self, state: MusicState) {
        let mut value = ATTACHED;
        if state.playing {
            value |= PLAYING;
        }
        if let Some(slot) = state.slot {
            value |= HAS_SLOT | ((u32::from(slot) & SLOT_MASK) << SLOT_SHIFT);
        }
        if let Some(track) = state.track {
            value |= HAS_TRACK | u32::from(track);
        }
        self.0.store(value, Ordering::Relaxed);
    }

    /// The last published state, or `None` when no music player published one.
    pub fn state(&self) -> Option<MusicState> {
        let value = self.0.load(Ordering::Relaxed);
        (value & ATTACHED != 0).then(|| MusicState {
            playing: value & PLAYING != 0,
            slot: (value & HAS_SLOT != 0).then_some(((value >> SLOT_SHIFT) & SLOT_MASK) as u8),
            track: (value & HAS_TRACK != 0).then_some((value & TRACK_MASK) as u16),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_readout_round_trips_and_reads_none_until_published() {
        let readout = MusicReadout::default();
        assert_eq!(readout.state(), None);
        for state in [
            MusicState::default(),
            MusicState {
                playing: true,
                slot: Some(7),
                track: Some(u16::MAX),
            },
            MusicState {
                playing: false,
                slot: Some(0),
                track: Some(0),
            },
        ] {
            readout.clone().publish(state);
            assert_eq!(readout.state(), Some(state));
        }
    }
}
