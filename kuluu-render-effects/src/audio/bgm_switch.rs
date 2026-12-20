//! Timing of a music switch: the selector lag, the dB-linear fade-out and the new track's
//! start. Observed in the pinned reference (kuluu-next-f6s0.19.20, kuluu-next-ch1f,
//! kuluu-next-zm81.20): every change, whether zone, battle or mount, runs one fade-out of
//! 1.0 s, a 0.2 s gap, then the new track at full level.

use super::*;

/// Seconds the reference fades the old track out when any music change starts. The fade is
/// linear in decibels (kuluu-next-zm81.20): -5.38 dB falls to -44.3 dB over 1.0 s, then the
/// stream stops.
pub const BGM_SWITCH_FADE_OUT_SECS: f32 = 1.0;

/// Attenuation, in decibels, the switch fade reaches when it ends (-5.38 dB to -44.3 dB).
pub const BGM_SWITCH_FADE_DB: f32 = 38.9;

/// Seconds between the end of the old track's fade-out and the new track's first sample
/// (zm81.20: the new stream starts about 0.2 s after the old one stops).
pub const BGM_SWITCH_GAP_SECS: f32 = 0.2;

/// Seconds the new track ramps in when music returns to the zone track after battle or
/// fishing. Every other switch starts at full level.
pub const BGM_RETURN_FADE_IN_SECS: f32 = 1.0;

/// Gain of a dB-linear fade at `t` (0..=1 of its duration): `1.0` at the start, silence at the
/// end after falling [`BGM_SWITCH_FADE_DB`] decibels.
pub fn db_linear_gain(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t >= 1.0 {
        return 0.0;
    }
    10f32.powf(-BGM_SWITCH_FADE_DB * t / 20.0)
}

/// A track chosen by a switch whose start waits for the old track's fade-out.
#[derive(Debug, Clone, Copy)]
pub struct PendingBgm {
    pub(super) start_at: f32,
    pub(super) slot: u8,
    pub(super) track_id: u16,
    pub(super) ramp_in: bool,
}

/// Whether a switch from `prev` to `new` is a return to the zone track after battle or
/// fishing, which ramps in instead of starting at full level.
pub(super) fn is_return_to_field(prev: Option<(u8, u16)>, new: Option<(u8, u16)>) -> bool {
    let from_special = matches!(
        prev,
        Some((BATTLE_SOLO_SLOT | BATTLE_PARTY_SLOT | FISHING_SLOT, _))
    );
    let to_field = matches!(new, Some((ZONE_DAY_SLOT | ZONE_NIGHT_SLOT, _)));
    from_special && to_field
}

/// The earliest start for a new track: now, or after the fade-out of the track it replaces.
pub(super) fn bgm_start_time(now: f32, fade_clear_at: f32) -> f32 {
    now.max(fade_clear_at)
}

/// Seconds Kuluu holds a battle start (engage ack, or a party-claimed mob crossing 45 yd)
/// before it changes the music. The reference opens the new track 1.95 s after the engage ack
/// (kuluu-next-f6s0.19.20) and 1.8-2.0 s after the crossing (kuluu-next-ch1f). The 1.2 s
/// fade-out and gap plus about 0.15 s of frame and decode time make up the rest.
pub const BATTLE_ON_LAG_SECS: f32 = 0.6;

/// Seconds Kuluu holds a battle end before it changes the music. The reference opens the zone
/// track 1.87 s after the defeat ack (kuluu-next-f6s0.19.20); the fade-out, gap and about
/// 0.25 s of frame and decode time make up the rest.
pub const BATTLE_OFF_LAG_SECS: f32 = 0.4;

/// Delays the battle flag behind the raw engage signals, one timer per direction.
#[derive(Debug, Clone, Copy, Default)]
pub struct BattleSettle {
    shown: bool,
    changed_at: Option<f32>,
}

impl BattleSettle {
    /// The battle flag the music selector sees at `now` for the raw state `raw`.
    pub fn step(&mut self, raw: bool, now: f32) -> bool {
        if raw == self.shown {
            self.changed_at = None;
            return self.shown;
        }
        let since = *self.changed_at.get_or_insert(now);
        let lag = if raw {
            BATTLE_ON_LAG_SECS
        } else {
            BATTLE_OFF_LAG_SECS
        };
        if now - since >= lag {
            self.shown = raw;
            self.changed_at = None;
        }
        self.shown
    }

    /// Drops the pending change; a zone change or logout starts from the raw state.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_engage_settles_behind_the_engage_ack() {
        let mut s = BattleSettle::default();
        assert!(!s.step(false, 0.0));
        assert!(!s.step(true, 1.0), "engage ack starts the wait");
        assert!(!s.step(true, 1.0 + BATTLE_ON_LAG_SECS - 0.05));
        assert!(s.step(true, 1.0 + BATTLE_ON_LAG_SECS));
    }

    #[test]
    fn defeat_and_disengage_settle_behind_the_battle_end() {
        let mut s = BattleSettle::default();
        s.step(true, 0.0);
        assert!(s.step(true, BATTLE_ON_LAG_SECS));
        assert!(s.step(false, 5.0), "defeat ack starts the wait");
        assert!(s.step(false, 5.0 + BATTLE_OFF_LAG_SECS - 0.05));
        assert!(!s.step(false, 5.0 + BATTLE_OFF_LAG_SECS));
    }

    #[test]
    fn a_party_claim_crossing_that_reverts_cancels_the_wait() {
        let mut s = BattleSettle::default();
        assert!(!s.step(true, 0.0));
        assert!(
            !s.step(false, 0.4),
            "leaving the radius drops the pending change"
        );
        assert!(!s.step(true, 0.5));
        assert!(!s.step(true, 0.5 + BATTLE_ON_LAG_SECS - 0.05));
        assert!(s.step(true, 0.5 + BATTLE_ON_LAG_SECS));
    }

    #[test]
    fn a_zone_change_reset_starts_from_the_raw_state() {
        let mut s = BattleSettle::default();
        s.step(true, 0.0);
        assert!(s.step(true, 1.0));
        s.reset();
        assert!(!s.step(false, 1.1));
    }

    #[test]
    fn the_engage_total_matches_the_reference_open_time() {
        let open = BATTLE_ON_LAG_SECS + BGM_SWITCH_FADE_OUT_SECS + BGM_SWITCH_GAP_SECS;
        assert!((open - 1.95).abs() < 0.2, "{open}");
        let end = BATTLE_OFF_LAG_SECS + BGM_SWITCH_FADE_OUT_SECS + BGM_SWITCH_GAP_SECS;
        assert!((end - 1.87).abs() < 0.3, "{end}");
    }

    #[test]
    fn the_zone_change_fade_is_db_linear_over_one_second_to_silence() {
        assert_eq!(db_linear_gain(0.0), 1.0);
        let mid = 20.0 * db_linear_gain(0.5).log10();
        assert!((mid + BGM_SWITCH_FADE_DB / 2.0).abs() < 0.01, "{mid}");
        let near_end = 20.0 * db_linear_gain(0.99).log10();
        assert!((near_end + BGM_SWITCH_FADE_DB * 0.99).abs() < 0.01);
        assert_eq!(db_linear_gain(1.0), 0.0);
        assert_eq!(BGM_SWITCH_FADE_OUT_SECS, 1.0);
    }

    #[test]
    fn only_a_return_to_the_zone_track_ramps_in() {
        let battle = Some((BATTLE_SOLO_SLOT, 101));
        let zone = Some((ZONE_DAY_SLOT, 109));
        assert!(is_return_to_field(battle, zone));
        assert!(is_return_to_field(Some((BATTLE_PARTY_SLOT, 101)), zone));
        assert!(
            !is_return_to_field(zone, battle),
            "battle starts at full level"
        );
        assert!(
            !is_return_to_field(None, zone),
            "a zone change starts at full level"
        );
        assert!(!is_return_to_field(Some((MOG_HOUSE_SLOT, 126)), zone));
    }

    #[test]
    fn a_new_track_waits_for_the_old_fade_to_clear() {
        assert_eq!(bgm_start_time(5.0, 3.0), 5.0);
        assert_eq!(bgm_start_time(5.0, 6.2), 6.2);
    }
}
