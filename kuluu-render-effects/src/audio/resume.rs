//! The zone track's position across a battle or fishing
//! (docs/charts/audio-battle-music-return.md#return-of-the-zone-track-after-battle).

use super::*;

/// The position of the zone track that battle or fishing replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneResume {
    slot: u8,
    track_id: u16,
    sample: usize,
}

/// Applies a music switch from `prev` to `new` to the saved position, and returns the sample
/// the new track continues from. `outgoing` is the position of the replaced track.
///
/// A switch to a battle or fishing slot drops the saved position and saves the zone track's.
/// A return from one of those slots to the same zone slot and song takes it. Every other
/// switch drops it.
pub(super) fn resume_on_switch(
    saved: &mut Option<ZoneResume>,
    prev: Option<(u8, u16)>,
    new: Option<(u8, u16)>,
    outgoing: Option<usize>,
) -> Option<usize> {
    let replaces_zone = |slot| matches!(slot, BATTLE_SOLO_SLOT | BATTLE_PARTY_SLOT | FISHING_SLOT);
    if new.is_some_and(|(slot, _)| replaces_zone(slot)) {
        *saved = prev
            .filter(|&(slot, _)| matches!(slot, ZONE_DAY_SLOT | ZONE_NIGHT_SLOT))
            .zip(outgoing)
            .map(|((slot, track_id), sample)| ZoneResume {
                slot,
                track_id,
                sample,
            });
        return None;
    }
    let returns = prev.is_some_and(|(slot, _)| replaces_zone(slot));
    saved
        .take()
        .filter(|held| returns && new == Some((held.slot, held.track_id)))
        .map(|held| held.sample)
}
