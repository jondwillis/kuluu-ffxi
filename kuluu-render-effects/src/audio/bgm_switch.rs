//! Timing of a music switch: the selector lag, the dB-linear fade-out and the new track's
//! start. Observed in the pinned reference (kuluu-next-f6s0.19.20, kuluu-next-ch1f,
//! kuluu-next-zm81.20): every change, whether zone, battle or mount, runs one fade-out of
//! 1.0 s, a 0.2 s gap, then the new track at full level.

use std::path::Path;

use bevy::tasks::{AsyncComputeTaskPool, Task};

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

/// Amplitude of a switch fade that starts at `from` at `t` (0..=1 of its duration). The fade
/// ends at the level a unity start reaches, -[`BGM_SWITCH_FADE_DB`] dB, so a track ducked
/// below that rises to it (reference `!cs 17`: -9896 to -4595 millibels in 1.02 s, kuluu-next-4srj).
pub fn db_fade_level(from: f32, t: f32) -> f32 {
    if t >= 1.0 {
        return 0.0;
    }
    let end_db = -BGM_SWITCH_FADE_DB;
    let from_db = (20.0 * from.max(1e-5).log10()).min(0.0);
    let db = from_db + (end_db - from_db) * t.max(0.0);
    10f32.powf(db / 20.0)
}

/// A track chosen by a switch whose start waits for the old track's fade-out and for its own
/// decode on a task. Dropping it cancels the decode.
#[derive(Debug)]
pub struct PendingBgm {
    pub(super) start_at: f32,
    pub(super) slot: u8,
    pub(super) track_id: u16,
    pub(super) ramp_in: bool,
    /// The level the stream starts at, under the player's volume.
    pub(super) level: f32,
    /// Started by the first unmuted frame.
    pub(super) decode: Option<Task<Option<DecodedBgm>>>,
    /// The start time passed while music was muted.
    pub(super) held: bool,
}

/// A track ready to play.
#[derive(Debug)]
pub(super) struct DecodedBgm {
    pub(super) pcm: PcmAudio,
    pub(super) frames: usize,
    /// The file's loop point in frames; `pcm` counts interleaved samples.
    pub(super) loop_frame: Option<u32>,
}

/// Decodes a track off the main thread.
pub(super) fn decode_bgm_task(install: PathBuf, track_id: u16) -> Task<Option<DecodedBgm>> {
    AsyncComputeTaskPool::get().spawn(async move { decode_bgm(&install, track_id) })
}

/// Finds and decodes a track. A whole track can take longer than a frame.
fn decode_bgm(install: &Path, track_id: u16) -> Option<DecodedBgm> {
    let Some(path) = find_audio(install, AudioKind::Bgm, u32::from(track_id)) else {
        warn!(
            "audio: bgm {track_id} not found under {}",
            install.display()
        );
        return None;
    };
    match decode_file(&path) {
        Ok(decoded) => Some(DecodedBgm {
            frames: decoded.frames(),
            loop_frame: decoded.loop_start_sample,
            pcm: PcmAudio::from_decoded(decoded),
        }),
        Err(e) => {
            warn!("audio: bgm {track_id} decode failed: {e}");
            None
        }
    }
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

/// Seconds Kuluu holds the player's own engage before it changes the music. The reference
/// opens the new track 1.95 s after the engage ack (kuluu-next-f6s0.19.20); the 1.2 s
/// fade-out and gap plus the frame and audio output delay make up the rest.
pub const BATTLE_ON_LAG_SECS: f32 = 0.6;

/// Seconds Kuluu holds the player's own battle end before it changes the music. The battle
/// signal already waits for the applied battle status
/// ([`kuluu_render_actors::self_battle_status`]), which falls when the last action naming the
/// player ends. The reference selector asks for the zone track on that frame, the frame the
/// sheathe starts, so no further hold applies.
pub const BATTLE_OFF_LAG_SECS: f32 = 0.0;

/// What raised the battle signal; it sets how long the reference selector waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattleCause {
    /// The player engaged.
    SelfEngage,
    /// A mob became party-claimed inside the 45 yd radius, or came inside it claimed.
    PartyClaim,
    /// A mob returned to the entity list already party-claimed, after the server had dropped it.
    PartyReturn,
}

/// Seconds Kuluu holds a battle start for one cause.
fn on_lag(cause: BattleCause) -> f32 {
    match cause {
        BattleCause::SelfEngage => BATTLE_ON_LAG_SECS,
        // The reference selector asks for the change on the frame it sees the claim in reach. An
        // observer's track opens 1.30-1.37 s after a mate's claim, which is the fade and gap
        // (kuluu-next-ch1f, kuluu-next-21yvj).
        BattleCause::PartyClaim => 0.0,
        BattleCause::PartyReturn => PARTY_RETURN_LAG_SECS,
    }
}

/// Seconds Kuluu holds a battle start when a claimed mob returns to the entity list. The
/// reference waits for the mob model to be built again: it switches 1.8-2.0 s after the
/// observer's move, against 1.34-1.37 s for a mob that never left (kuluu-next-ch1f).
pub const PARTY_RETURN_LAG_SECS: f32 = 0.45;

/// Whether the player's own battle drives the music. The selector reads the applied battle status
/// (`applied`, from [`kuluu_render_actors::self_battle_status`]), so the battle track ends on the
/// frame the sheathe starts. Before the server confirms an engage, the predicted engage
/// (`predicted`) starts the battle track. Once the applied status has confirmed it, the prediction
/// no longer holds the battle track: it ends with the applied status. Without the status resource,
/// the prediction alone drives the music.
pub(super) fn self_battle(predicted: bool, applied: Option<bool>, confirmed: &mut bool) -> bool {
    let Some(applied) = applied else {
        return predicted;
    };
    if applied {
        *confirmed = true;
    } else if !predicted {
        *confirmed = false;
    }
    applied || (predicted && !*confirmed)
}

/// Delays the battle flag behind the raw engage signals, one timer per direction.
#[derive(Debug, Clone, Copy, Default)]
pub struct BattleSettle {
    shown: Option<BattleCause>,
    pending: Option<(f32, BattleCause)>,
}

impl BattleSettle {
    /// The battle flag the music selector sees at `now` for the raw cause `raw`.
    pub fn step(&mut self, raw: Option<BattleCause>, now: f32) -> bool {
        if raw.is_some() == self.shown.is_some() {
            self.pending = None;
            return self.shown.is_some();
        }
        let (since, cause) = *self
            .pending
            .get_or_insert((now, raw.unwrap_or(BattleCause::SelfEngage)));
        let lag = match raw {
            Some(_) => on_lag(cause),
            // Neither a party mate's battle end nor the player's own waits here: the
            // player's own already waited for the applied battle status.
            None => BATTLE_OFF_LAG_SECS,
        };
        if now - since >= lag {
            self.shown = raw;
            self.pending = None;
        }
        self.shown.is_some()
    }

    /// Drops the pending change; a zone change or logout starts from the raw state.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// A stream that does not run, and the 0x5C sub 0xB1 ask to start it again
/// (docs/event-music-research-20261202.md F5).
#[derive(Debug, Default, Clone, Copy)]
pub struct StreamStop {
    /// The selection whose song could not be decoded.
    pub(super) failed: Option<(u8, u16)>,
    pub(super) restart_asked: bool,
}

/// Queue the selected song again when an event asked and its stream stopped. The restarted
/// stream takes no slot volume and no earlier ramp.
pub(super) fn restart_stopped_stream(
    slots: &mut BgmSlots,
    pending: &mut Option<PendingBgm>,
    now: f32,
    commands: &mut Commands,
) {
    if !std::mem::take(&mut slots.stream.restart_asked) || pending.is_some() {
        return;
    }
    let runs = slots
        .active_entity
        .is_some_and(|voice| commands.get_entity(voice).is_ok());
    let Some((slot, track_id)) = slots.active.filter(|_| !runs) else {
        return;
    };
    slots.active_entity = None;
    slots.stream.failed = None;
    *pending = Some(PendingBgm {
        start_at: now,
        slot,
        track_id,
        ramp_in: false,
        level: UNITY_SLOT_GAIN,
        decode: None,
        held: false,
    });
}

/// The log label of a BGM slot.
pub(super) fn slot_name(slot: u8) -> &'static str {
    match slot {
        0 => "ZoneDay",
        1 => "ZoneNight",
        2 => "CombatSolo",
        3 => "CombatParty",
        4 => "Mount",
        5 => "Dead",
        6 => "MogHouse",
        7 => "Fishing",
        TITLE_SLOT => "Title",
        _ => "?",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    const SELF: Option<BattleCause> = Some(BattleCause::SelfEngage);

    #[test]
    fn solo_engage_settles_behind_the_engage_ack() {
        let mut s = BattleSettle::default();
        assert!(!s.step(None, 0.0));
        assert!(!s.step(SELF, 1.0), "engage ack starts the wait");
        assert!(!s.step(SELF, 1.0 + BATTLE_ON_LAG_SECS - 0.05));
        assert!(s.step(SELF, 1.0 + BATTLE_ON_LAG_SECS));
    }

    #[test]
    fn the_players_battle_end_changes_the_music_on_the_frame_it_applies() {
        let mut s = BattleSettle::default();
        s.step(SELF, 0.0);
        assert!(s.step(SELF, BATTLE_ON_LAG_SECS));
        assert!(!s.step(None, 5.0));
    }

    #[test]
    fn a_party_claim_crossing_that_reverts_cancels_the_wait() {
        let mut s = BattleSettle::default();
        assert!(!s.step(SELF, 0.0));
        assert!(
            !s.step(None, 0.4),
            "leaving the radius drops the pending change"
        );
        assert!(!s.step(SELF, 0.5));
        assert!(!s.step(SELF, 0.5 + BATTLE_ON_LAG_SECS - 0.05));
        assert!(s.step(SELF, 0.5 + BATTLE_ON_LAG_SECS));
    }

    #[test]
    fn a_party_claim_switches_on_the_frame_it_comes_in_reach_and_ends_at_once() {
        let mut s = BattleSettle::default();
        assert!(!s.step(None, 0.0));
        assert!(s.step(Some(BattleCause::PartyClaim), 0.5));
        assert!(
            !s.step(None, 10.0),
            "the mate's defeat returns the zone track now"
        );
    }

    #[test]
    fn a_claimed_mob_returning_to_view_waits_for_its_model() {
        let mut s = BattleSettle::default();
        let back = Some(BattleCause::PartyReturn);
        assert!(!s.step(back, 0.0));
        assert!(!s.step(back, PARTY_RETURN_LAG_SECS - 0.05));
        assert!(s.step(back, PARTY_RETURN_LAG_SECS));
    }

    #[test]
    fn the_battle_track_ends_with_the_applied_status_not_the_prediction() {
        let mut confirmed = false;
        assert!(
            self_battle(true, Some(false), &mut confirmed),
            "engage sent"
        );
        assert!(
            self_battle(true, Some(true), &mut confirmed),
            "engage applied"
        );
        assert!(
            self_battle(false, Some(true), &mut confirmed),
            "an idle status held by the killing blow keeps the battle track"
        );
        assert!(
            !self_battle(true, Some(false), &mut confirmed),
            "a stale prediction does not outlast the applied status"
        );
        assert!(!self_battle(false, Some(false), &mut confirmed));
        assert!(
            self_battle(true, Some(false), &mut confirmed),
            "next engage"
        );
    }

    #[test]
    fn without_the_status_resource_the_prediction_drives_the_battle_track() {
        let mut confirmed = false;
        assert!(self_battle(true, None, &mut confirmed));
        assert!(!self_battle(false, None, &mut confirmed));
    }

    #[test]
    fn a_zone_change_reset_starts_from_the_raw_state() {
        let mut s = BattleSettle::default();
        s.step(SELF, 0.0);
        assert!(s.step(SELF, 1.0));
        s.reset();
        assert!(!s.step(None, 1.1));
    }

    #[test]
    fn the_engage_total_matches_the_reference_open_time() {
        let open = BATTLE_ON_LAG_SECS + BGM_SWITCH_FADE_OUT_SECS + BGM_SWITCH_GAP_SECS;
        assert!((open - 1.95).abs() < 0.2, "{open}");
        // The reference zone track opens about 1.23 s after the selector's request on a kill.
        let end = BATTLE_OFF_LAG_SECS + BGM_SWITCH_FADE_OUT_SECS + BGM_SWITCH_GAP_SECS;
        assert!((end - 1.23).abs() < 0.1, "{end}");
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
    fn a_switch_fade_from_unity_matches_the_plain_curve() {
        for t in [0.0, 0.25, 0.5, 0.9] {
            assert!((db_fade_level(1.0, t) - db_linear_gain(t)).abs() < 1e-6);
        }
        assert_eq!(db_fade_level(1.0, 1.0), 0.0);
    }

    #[test]
    fn a_ducked_track_rises_to_the_switch_fade_end_level() {
        let end = db_fade_level(1e-5, 0.999);
        let end_db = 20.0 * end.log10();
        assert!((end_db + BGM_SWITCH_FADE_DB).abs() < 0.2, "{end_db}");
        assert!(db_fade_level(0.0, 0.5) > db_fade_level(0.0, 0.0));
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
    fn an_asked_restart_queues_only_a_stream_that_stopped() {
        let mut world = World::new();
        let voice = world.spawn_empty().id();
        let queued = |world: &mut World, voice: Option<Entity>| {
            world
                .run_system_once(move |mut commands: Commands| {
                    let mut slots = BgmSlots {
                        active: Some((0, 107)),
                        active_entity: voice,
                        stream: StreamStop {
                            failed: Some((0, 107)),
                            restart_asked: true,
                        },
                        ..Default::default()
                    };
                    let mut pending = None;
                    restart_stopped_stream(&mut slots, &mut pending, 1.0, &mut commands);
                    assert!(!slots.stream.restart_asked);
                    pending.map(|due| (due.slot, due.track_id))
                })
                .unwrap()
        };
        assert_eq!(queued(&mut world, None), Some((0, 107)));
        assert_eq!(queued(&mut world, Some(voice)), None, "the stream runs");
    }

    #[test]
    fn a_new_track_waits_for_the_old_fade_to_clear() {
        assert_eq!(bgm_start_time(5.0, 3.0), 5.0);
        assert_eq!(bgm_start_time(5.0, 6.2), 6.2);
    }
}
