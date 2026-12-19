use std::num::NonZero;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use bevy::asset::Asset;
use bevy::audio::{AddAudioSource, AudioSink, AudioSinkPlayback, Decodable, Source as RodioSource};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use ffxi_audio::{decode_file, find_audio, AudioKind, DecodedAudio};
use kuluu_snapshot::ViewerEvent;
use serde::{Deserialize, Serialize};

pub mod footstep;
pub mod se_mixer;
pub mod weapon_draw;
pub mod zone_ambience;

pub use zone_ambience::{ZoneAmbiencePlugin, ZoneAmbientBed, ZonePlaceCode};

#[derive(Asset, Debug, Clone, TypePath)]
pub struct PcmAudio {
    pub samples: std::sync::Arc<[f32]>,
    pub sample_rate: u32,
    pub channels: u16,
    pub loop_start_sample: Option<usize>,

    pub loop_count: Option<Arc<AtomicU64>>,

    /// Per-ear gains `[left, right]` for a panned cue. A mono file plays as stereo when set.
    pub ear_gains: Option<[f32; 2]>,
}

impl PcmAudio {
    pub fn from_decoded(d: DecodedAudio) -> Self {
        let channels = d.channels as usize;

        let loop_start_sample = d.loop_start_sample.map(|frame| frame as usize * channels);
        Self {
            samples: d.samples.into(),
            sample_rate: d.sample_rate as u32,
            channels: d.channels as u16,
            loop_start_sample,
            loop_count: None,
            ear_gains: None,
        }
    }

    pub fn with_loop(mut self, loop_start_sample: Option<usize>) -> Self {
        self.loop_start_sample = loop_start_sample;
        self
    }

    pub fn with_loop_counter(mut self, counter: Arc<AtomicU64>) -> Self {
        self.loop_count = Some(counter);
        self
    }

    /// A copy that shares the samples and plays through the given per-ear gains.
    pub fn panned(&self, ear_gains: [f32; 2]) -> Self {
        Self {
            ear_gains: Some(ear_gains),
            ..self.clone()
        }
    }
}

pub struct PcmSource {
    samples: std::sync::Arc<[f32]>,
    sample_rate: u32,
    channels: u16,
    pos: usize,
    loop_start_sample: Option<usize>,
    loop_count: Option<Arc<AtomicU64>>,
    ear_gains: Option<[f32; 2]>,
    // The right-ear sample of an upmixed mono frame, emitted after its left-ear sample.
    pending_right: Option<f32>,
}

impl PcmSource {
    fn upmixes_mono(&self) -> bool {
        self.ear_gains.is_some() && self.channels == 1
    }

    fn output_channels(&self) -> u16 {
        if self.upmixes_mono() {
            2
        } else {
            self.channels
        }
    }
}

impl Iterator for PcmSource {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if let Some(right) = self.pending_right.take() {
            return Some(right);
        }
        let channel = if self.channels == 0 {
            0
        } else {
            self.pos % self.channels as usize
        };
        let s = self.next_source_sample()?;
        match self.ear_gains {
            Some([left, right]) if self.channels == 1 => {
                self.pending_right = Some(s * right);
                Some(s * left)
            }
            Some(gains) if self.channels == 2 => Some(s * gains[channel]),
            _ => Some(s),
        }
    }
}

impl PcmSource {
    fn next_source_sample(&mut self) -> Option<f32> {
        if self.pos >= self.samples.len() {
            let loop_to = self.loop_start_sample?;

            if loop_to >= self.samples.len() {
                return None;
            }
            self.pos = loop_to;
            if let Some(c) = &self.loop_count {
                c.fetch_add(1, Ordering::Relaxed);
            }
        }
        let s = self.samples[self.pos];
        self.pos += 1;
        Some(s)
    }
}

impl RodioSource for PcmSource {
    fn current_span_len(&self) -> Option<usize> {
        let left = self.samples.len().saturating_sub(self.pos);
        let pending = usize::from(self.pending_right.is_some());
        Some(if self.upmixes_mono() {
            left * 2 + pending
        } else {
            left
        })
    }
    // rodio 0.22 requires NonZero channel/rate; ffxi-audio decoders can in
    // principle emit 0 for a corrupt container, so clamp rather than panic.
    fn channels(&self) -> NonZero<u16> {
        NonZero::new(self.output_channels()).unwrap_or(NonZero::<u16>::MIN)
    }
    fn sample_rate(&self) -> NonZero<u32> {
        NonZero::new(self.sample_rate).unwrap_or(NonZero::<u32>::MIN)
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        if self.loop_start_sample.is_some() {
            return None;
        }
        if self.channels == 0 || self.sample_rate == 0 {
            return None;
        }
        let frames = self.samples.len() / self.channels as usize;
        Some(std::time::Duration::from_secs_f32(
            frames as f32 / self.sample_rate as f32,
        ))
    }
}

impl Decodable for PcmAudio {
    type Decoder = PcmSource;
    fn decoder(&self) -> Self::Decoder {
        PcmSource {
            samples: self.samples.clone(),
            sample_rate: self.sample_rate,
            channels: self.channels,
            pos: 0,
            loop_start_sample: self.loop_start_sample,
            loop_count: self.loop_count.clone(),
            ear_gains: self.ear_gains,
            pending_right: None,
        }
    }
}

use crate::components::InGameEntity;
use crate::snapshot::EventLog;

pub const SLOT_COUNT: usize = 8;

#[derive(Resource, Debug)]
pub struct BgmSlots {
    pub tracks: [Option<u16>; SLOT_COUNT],

    pub slot_gain: [f32; SLOT_COUNT],

    pub install_root: Option<PathBuf>,

    pub event_cursor: usize,

    pub active: Option<(u8, u16)>,

    pub active_entity: Option<Entity>,

    pub bgm_loop_counter: Option<Arc<AtomicU64>>,

    pub bgm_loops_reported: u64,
}

impl Default for BgmSlots {
    fn default() -> Self {
        Self {
            tracks: [None; SLOT_COUNT],
            slot_gain: [UNITY_SLOT_GAIN; SLOT_COUNT],
            install_root: resolve_install_root(),
            event_cursor: 0,
            active: None,
            active_entity: None,
            bgm_loop_counter: None,
            bgm_loops_reported: 0,
        }
    }
}

fn resolve_install_root() -> Option<PathBuf> {
    ffxi_dat::install::resolve().ok().map(|r| r.path)
}

// research/xim resource/table/ZoneSettingsTable.kt getZoneIds: the retail client
// forces the Mog House theme inside the MH. LSB sends the surrounding town's
// music in the MH 0x00A (vendor/server/src/map/packets/s2c/0x00a_login.cpp:
// 177-181), and a 0x05F slot track only arrives when promotional furniture is
// installed (vendor/server/scripts/globals/moghouse.lua moghouseZoneLines xi.moghouse.getAvailableMusic) — so this is
// the client-side base and any received MH-slot track overrides it.
pub const MOG_HOUSE_BGM: u16 = 126;

/// Track the client selects when the local player is K.O. and no Dead-slot (0x05F slot 5)
/// track has arrived. The LSB server sends only slots 0-4 (see the logs in
/// artifacts/parity-survey-61fc/g4/nat1/client.log), yet the reference opened music111.bgw
/// about 2.4 s after '!hp 0' (g4/ref1/client.log, kuluu-next-zm81.5), so 111 is a fixed
/// client track. A received slot-5 track still overrides it.
pub const DEFEAT_BGM: u16 = 111;

/// Seconds the reference keeps the previous track playing after the K.O. state arrives, before
/// the Dead slot takes over. Observed in a silent paired trial (kuluu-next-zm81.6): the track
/// change starts 1.31 s after the state for a Hume M and 1.37 s for a Galka, whose collapse
/// animations differ in length, so it is a fixed wait rather than the animation.
pub const DEFEAT_MUSIC_DELAY_SECS: f32 = 1.3;

// `play_index` values in research/XIClient/src/XIClient/source/Game/
// GameManager.cpp GameManager::NormalMusicPlay play_index `NormalMusicPlay`. Slots 0-4 are also the LSB 0x00A
// `MusicNum` layout (vendor/server/src/map/packets/s2c/0x00a_login.cpp GP_SERV_COMMAND_LOGIN::GP_SERV_COMMAND_LOGIN),
// where 2/3 carry `m_bSongS`/`m_bSongM` (vendor/server/src/map/zone.h).
const ZONE_DAY_SLOT: u8 = 0;
const ZONE_NIGHT_SLOT: u8 = 1;
const BATTLE_SOLO_SLOT: u8 = 2;
const BATTLE_PARTY_SLOT: u8 = 3;
const RIDING_SLOT: u8 = 4;
const DEAD_SLOT: u8 = 5;
const MOG_HOUSE_SLOT: u8 = 6;
const FISHING_SLOT: u8 = 7;

fn resolve_audible_slot(slots: &BgmSlots, state: &BgmPlaybackState) -> Option<(u8, u16)> {
    let zone_pref: [u8; 2] = if state.is_night {
        [ZONE_NIGHT_SLOT, ZONE_DAY_SLOT]
    } else {
        [ZONE_DAY_SLOT, ZONE_NIGHT_SLOT]
    };
    // `NormalMusicPlay` tests `play_index` in this order: Mog House (or zone
    // 724), dead, riding, fishing, then the battle/day-night branch. That last
    // branch is `XICLIENT_CODE_MISSING` at GameManager.cpp GameManager::NormalMusicPlay; party-over-solo
    // is reconstructed from the LSB slot meanings cited above.
    let candidates: [(u8, bool); SLOT_COUNT] = [
        (MOG_HOUSE_SLOT, state.in_mog_house),
        (DEAD_SLOT, state.dead),
        (RIDING_SLOT, state.mounted),
        (FISHING_SLOT, state.fishing),
        (BATTLE_PARTY_SLOT, state.engaged_party),
        (BATTLE_SOLO_SLOT, state.engaged_solo),
        (zone_pref[0], true),
        (zone_pref[1], true),
    ];
    for (slot, eligible) in candidates {
        if !eligible {
            continue;
        }
        let track = match slots.tracks[slot as usize] {
            Some(track) => Some(track),
            None if slot == MOG_HOUSE_SLOT => Some(MOG_HOUSE_BGM),
            None if slot == DEAD_SLOT => Some(DEFEAT_BGM),
            None => None,
        };
        // GameManager.cpp GameManager::NormalMusicPlay: the fishing branch returns outright when
        // its slot is empty instead of descending to the battle/day-night
        // slots, so whatever is already playing keeps playing.
        if slot == FISHING_SLOT && track.unwrap_or(0) == 0 {
            return slots.active;
        }
        if let Some(track) = track {
            if track == 0 {
                return None;
            }
            return Some((slot, track));
        }
    }
    None
}

#[derive(Resource, Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct AudioMuteState {
    pub bgm: bool,

    pub sfx: bool,

    /// Master volume, 0.0..=1.0. Multiplied into every BGM and SFX gain at
    /// playback. Mute still hard-overrides to silence regardless of this.
    /// `#[serde(default = ...)]` keeps old audio.json (pre-volume) loading at
    /// full volume instead of silent.
    #[serde(default = "default_master_volume")]
    pub master: f32,

    /// Config > Gameplay Music Volume, 0.0..=1.0, applied under `master`.
    /// The level-to-gain curve is unobserved; the gain is linear in the level.
    #[serde(default = "default_master_volume")]
    pub music: f32,

    /// Config > Gameplay Sound Effects Volume, 0.0..=1.0, applied under
    /// `master` to sound effects and the zone's sounds.
    #[serde(default = "default_master_volume")]
    pub effects: f32,
}

impl Default for AudioMuteState {
    fn default() -> Self {
        // Not muted, full volume. The derived default would give master = 0.0
        // (f32::default), i.e. silent — wrong for a fresh install.
        Self {
            bgm: false,
            sfx: false,
            master: default_master_volume(),
            music: default_master_volume(),
            effects: default_master_volume(),
        }
    }
}

/// Full volume. New installs and pre-volume `audio.json` files both start here.
fn default_master_volume() -> f32 {
    1.0
}

/// Volume menu step: 0..=100 in fives, stored as 0.0..=1.0.
pub const VOLUME_STEP: i32 = 5;

impl AudioMuteState {
    /// Master volume as an integer 0..=100 for menu display.
    pub fn master_pct(&self) -> i32 {
        (self.master * 100.0).round().clamp(0.0, 100.0) as i32
    }

    /// Gain of the music: silent while muted.
    pub fn bgm_gain(&self) -> f32 {
        if self.bgm {
            0.0
        } else {
            self.master * self.music
        }
    }

    /// Gain of sound effects. Callers skip effects while `sfx` mutes them.
    pub fn sfx_gain(&self) -> f32 {
        self.master * self.effects
    }

    /// Nudge master volume by `delta` steps of [`VOLUME_STEP`] percent,
    /// clamped to 0..=100. `delta` is +1 / -1 from the menu left/right.
    pub fn cycle_master(&mut self, delta: i32) {
        let pct = (self.master_pct() + delta * VOLUME_STEP).clamp(0, 100);
        self.master = pct as f32 / 100.0;
    }
}

#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct BgmPlaybackState {
    pub engaged_solo: bool,
    pub engaged_party: bool,
    pub mounted: bool,
    pub in_mog_house: bool,
    pub dead: bool,
    pub fishing: bool,
    pub is_night: bool,
}

// research/XIClient/src/XIClient/source/World/Actor/ActorTelemetry.cpp NameColorMusicDistance
// `NameColorMusicDistance` - the party-claim branch of `NameColorSet` raises
// `GameManager::SomeMusicByte` for any party-claimed monster closer than this,
// which is what puts battle music on before the player personally engages.
const PARTY_CLAIM_MUSIC_RADIUS_YALMS: f32 = 45.0;

// research/XIClient/src/XIClient/source/Game/GameManager.cpp GameManager::NormalMusicPlay
// `NormalMusicPlay` - the zone slot is `play_index = gamehour < 6 || gamehour
// >= 18`, i.e. the day track over the Vana'diel hours [6, 18) and the night
// track everywhere else.
const DAY_MUSIC_START_HOUR: u64 = 6;
const DAY_MUSIC_END_HOUR: u64 = 18;

fn is_night_music_hour(vana_hour: u64) -> bool {
    !(DAY_MUSIC_START_HOUR..DAY_MUSIC_END_HOUR).contains(&vana_hour)
}

/// Retail's battle-music trigger that does not need the local player engaged:
/// any monster whose plate draws in the party-claim colour and that sits inside
/// [`PARTY_CLAIM_MUSIC_RADIUS_YALMS`] of the player.
/// research/XIClient/src/XIClient/source/World/Actor/ActorTelemetry.cpp ActorTelemetry::NameColorSet.
fn party_claim_in_music_range(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    let Some(self_pos) = snap
        .self_char_id
        .and_then(|id| snap.entities.iter().find(|e| e.id == id))
        .map(|e| e.pos)
    else {
        return false;
    };
    let ctx = crate::nameplate_color::SelfContext {
        self_id: snap.self_char_id,
        party: &snap.party,
    };
    snap.entities.iter().any(|e| {
        let (dx, dy, dz) = (
            e.pos.x - self_pos.x,
            e.pos.y - self_pos.y,
            e.pos.z - self_pos.z,
        );
        (dx * dx + dy * dy + dz * dz).sqrt() < PARTY_CLAIM_MUSIC_RADIUS_YALMS
            && crate::nameplate_color::is_party_claimed(e, ctx)
    })
}

const EFFECT_FISHING_IMAGERY: u16 = 235;
const EFFECT_MOUNTED: u16 = 252;

fn self_engaged(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    let self_bt_target = snap
        .self_char_id
        .and_then(|id| snap.entities.iter().find(|e| e.id == id))
        .map(|e| e.bt_target_id)
        .unwrap_or(0);
    let goal_engaged = matches!(
        snap.current_goal,
        Some(kuluu_snapshot::ReactorGoal::Engaged { .. })
    );
    goal_engaged || self_bt_target != 0
}

pub fn derive_bgm_playback_state(
    scene: Res<crate::snapshot::SceneState>,
    clock: Res<crate::vana_time::VanaClock>,
    time: Res<Time>,
    mut dead_since: Local<Option<f32>>,
    mut state: ResMut<BgmPlaybackState>,
    mut last_engage_log: Local<Option<(bool, u32, u8, bool, bool, bool)>>,
) {
    let snap = &scene.snapshot;
    let self_id = snap.self_char_id;
    let self_entity = self_id.and_then(|id| snap.entities.iter().find(|e| e.id == id));
    let self_bt_target = self_entity.map(|e| e.bt_target_id).unwrap_or(0);
    let self_status = self_entity.map(|e| e.status).unwrap_or(0);
    let goal_engaged = matches!(
        snap.current_goal,
        Some(kuluu_snapshot::ReactorGoal::Engaged { .. })
    );
    let engaged = self_engaged(snap);
    let party_claim_near = party_claim_in_music_range(snap);
    let battle = engaged || party_claim_near;
    let in_party = snap.party.len() > 1;

    // snapshot.myroom is atomic with the MH 0x00A zone-in; the party-attr
    // moghouse flag arrives later and is cleared with the party on zone change.
    let in_mog_house = snap.myroom.is_some();

    let icons = &snap.status_icons;
    // The same K.O. state poses the self and starts its `dead` routine and death voice
    // (scheduler_runtime/death.rs), so the music wait and the voice share one time zero.
    let dead = crate::snapshot::self_knocked_out(snap);
    let dead_for = if dead {
        let since = *dead_since.get_or_insert(time.elapsed_secs());
        time.elapsed_secs() - since
    } else {
        *dead_since = None;
        0.0
    };
    let dead_music = dead && dead_for >= DEFEAT_MUSIC_DELAY_SECS;
    let mounted = icons.contains(&EFFECT_MOUNTED);
    let fishing = icons.contains(&EFFECT_FISHING_IMAGERY);

    let is_night = is_night_music_hour(crate::vana_time::vana_hour(clock.earth_unix_secs_now()));

    let engage_key = (
        battle,
        self_bt_target,
        self_status,
        goal_engaged,
        dead,
        party_claim_near,
    );
    if *last_engage_log != Some(engage_key) {
        *last_engage_log = Some(engage_key);
        info!(
            target: "audio::bgm",
            self_id = ?self_id,
            engaged_signal = engaged,
            party_claim_near,
            self_bt_target_id = self_bt_target,
            self_status_byte = self_status,
            reactor_goal_engaged = goal_engaged,
            dead,
            death_homepoint_secs = ?snap.death_homepoint_secs,
            in_party,
            "engage signals: battle music driven by reactor goal OR bt_target OR a nearby party claim"
        );
    }

    *state = BgmPlaybackState {
        engaged_solo: battle && !in_party,
        engaged_party: battle && in_party,
        mounted,
        in_mog_house,
        dead: dead_music,
        fishing,
        is_night,
    };
}

/// Un-attenuated playback, and the value every slot rests at outside an event script's
/// 0x5D volume ramp.
pub const UNITY_SLOT_GAIN: f32 = 1.0;

pub fn drain_music_events_system(events: Res<EventLog>, mut slots: ResMut<BgmSlots>) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);

    let start = (slots.event_cursor as u64).max(first_global);
    for g in start..total {
        match &events.recent[(g - first_global) as usize] {
            ViewerEvent::ZoneChanged { .. } => {
                slots.tracks = [None; SLOT_COUNT];
            }
            ViewerEvent::MusicChanged { slot, track_id } => {
                let s = *slot as usize;
                if s < SLOT_COUNT {
                    let (name, composer) = ffxi_audio::music_catalog::lookup(*track_id)
                        .map(|(_, n, c)| (n, c))
                        .unwrap_or(("?", "?"));
                    info!(
                        "audio: 0x05F slot={} ({}) track={} — \"{}\" by {}",
                        slot,
                        slot_name(*slot),
                        track_id,
                        name,
                        composer,
                    );
                    slots.tracks[s] = Some(*track_id);
                }
            }
            ViewerEvent::MusicVolumeChanged { slot, volume } => {
                let s = *slot as usize;
                if s < SLOT_COUNT {
                    slots.slot_gain[s] = (*volume as f32 / 127.0).clamp(0.0, 1.0);
                }
            }
            // An event script's 0x5D duck is scoped to its session the way every other
            // cutscene cue is: the bytecode routinely ends without restoring the volume.
            ViewerEvent::CutsceneEnded => {
                slots.slot_gain = [UNITY_SLOT_GAIN; SLOT_COUNT];
            }
            _ => {}
        }
    }
    slots.event_cursor = total as usize;
}

fn slot_name(slot: u8) -> &'static str {
    match slot {
        0 => "ZoneDay",
        1 => "ZoneNight",
        2 => "CombatSolo",
        3 => "CombatParty",
        4 => "Mount",
        5 => "Dead",
        6 => "MogHouse",
        7 => "Fishing",
        _ => "?",
    }
}

fn bgm_swap_needed(prev: Option<(u8, u16)>, new: Option<(u8, u16)>) -> bool {
    prev.map(|(_, t)| t) != new.map(|(_, t)| t)
}

pub fn apply_bgm_system(
    mut slots: ResMut<BgmSlots>,
    state: Res<BgmPlaybackState>,
    mute: Res<AudioMuteState>,
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut pcm_assets: ResMut<Assets<PcmAudio>>,
    mut toasts: MessageWriter<crate::snapshot::ToastEvent>,
    mut warned: Local<bool>,
) {
    let Some(install) = slots.install_root.clone() else {
        if !*warned {
            warn!(
                "audio: BGM disabled — neither FFXI_DAT_PATH is set \
                 nor does ./vendor/game-files/SquareEnix/FINAL FANTASY XI/sound/win exist. \
                 Set FFXI_DAT_PATH to the install root to enable BGM."
            );
            *warned = true;
        }
        return;
    };

    let resolved = if mute.bgm {
        None
    } else {
        resolve_audible_slot(&slots, &state)
    };

    if !bgm_swap_needed(slots.active, resolved) {
        slots.active = resolved;
        return;
    }

    info!(
        target: "audio::bgm",
        "transition: {:?} → {:?} | slots={:?} state={:?}",
        slots.active, resolved, slots.tracks, *state
    );

    if let Some(e) = slots.active_entity.take() {
        if let Ok(mut ent) = commands.get_entity(e) {
            ent.insert(AudioFade::fade_out(BGM_FADE_SECS));
        }
    }
    slots.active = resolved;

    slots.bgm_loop_counter = None;
    slots.bgm_loops_reported = 0;

    let Some((slot, track_id)) = resolved else {
        return;
    };
    let Some(path) = find_audio(&install, AudioKind::Bgm, track_id as u32) else {
        warn!(
            "audio: bgm {track_id} not found under {}",
            install.display()
        );
        return;
    };
    let decoded = match decode_file(&path) {
        Ok(d) => d,
        Err(e) => {
            warn!("audio: bgm {track_id} decode failed: {e}");
            return;
        }
    };

    let frames = decoded.frames();
    let sr = decoded.sample_rate;
    let ch = decoded.channels;
    let file_loop_frame = decoded.loop_start_sample;
    let mut pcm = PcmAudio::from_decoded(decoded);

    if pcm.loop_start_sample.is_none() {
        pcm = pcm.with_loop(Some(0));
    }
    let loop_counter = Arc::new(AtomicU64::new(0));
    pcm = pcm.with_loop_counter(loop_counter.clone());
    slots.bgm_loop_counter = Some(loop_counter);
    let handle = pcm_assets.add(pcm);

    let entity = commands
        .spawn((
            InGameEntity,
            AudioPlayer(handle),
            PlaybackSettings::ONCE.with_volume(bevy::audio::Volume::Linear(0.0)),
            AudioFade::fade_in(BGM_FADE_SECS),
        ))
        .id();
    slots.active_entity = Some(entity);
    info!(
        "audio: bgm {track_id} started ({} frames @ {:.0}Hz {}ch, loop_frame={:?})",
        frames, sr, ch, file_loop_frame
    );

    toasts.write(now_playing_toast(slot, track_id));
    let _ = asset_server;
}

fn now_playing_toast(slot: u8, track_id: u16) -> crate::snapshot::ToastEvent {
    let (track_name, composer) = ffxi_audio::music_catalog::lookup(track_id)
        .map(|(_, n, c)| (n, c))
        .unwrap_or(("?", "?"));
    crate::snapshot::ToastEvent::debug(format!(
        "Now playing: \"{}\" by {} [track #{}, slot={}]",
        track_name,
        composer,
        track_id,
        slot_name(slot),
    ))
}

pub fn report_bgm_loops_system(
    mut slots: ResMut<BgmSlots>,
    mut toasts: MessageWriter<crate::snapshot::ToastEvent>,
) {
    let Some(counter) = slots.bgm_loop_counter.as_ref() else {
        return;
    };
    let now = counter.load(Ordering::Relaxed);
    if now <= slots.bgm_loops_reported {
        return;
    }
    let track_id = slots.active.map(|(_, t)| t).unwrap_or(0);

    for n in (slots.bgm_loops_reported + 1)..=now {
        toasts.write(crate::snapshot::ToastEvent::debug(format!(
            "♪ Loop: track #{} ({} loops since start)",
            track_id, n,
        )));
    }
    slots.bgm_loops_reported = now;
}

#[derive(Message, Debug, Clone, Copy)]
pub struct SfxEvent {
    pub se_id: u32,

    pub volume: f32,

    // World-space emitter. `None` is a 2D cue (UI, system, zone ambient bed) that mixes dry.
    pub emitter: Option<Vec3>,

    /// The authored AudioRangeSetup `(near, far)` from the routine stage payload; `None`
    /// keeps the client point-source law in [`sfx_falloff`]. A shipped 0.0 is not
    /// "unauthored" — Calc3D substitutes its class defaults for it.
    pub range: Option<(f32, f32)>,

    /// Calc3D vertical weighting: 3x for attached emitters, 1x for zone-static.
    pub vertical_weight: f32,
}

impl SfxEvent {
    pub fn new(se_id: u32) -> Self {
        Self {
            se_id,
            volume: 1.0,
            emitter: None,
            range: None,
            vertical_weight: UNATTACHED_VERTICAL_WEIGHT,
        }
    }

    pub fn at(se_id: u32, emitter: Vec3) -> Self {
        Self {
            emitter: Some(emitter),
            ..Self::new(se_id)
        }
    }

    /// A positional cue carrying its authored AudioRangeSetup falloff.
    pub fn at_ranged(se_id: u32, emitter: Vec3, near: f32, far: f32, vertical_weight: f32) -> Self {
        Self {
            emitter: Some(emitter),
            range: Some((near, far)),
            vertical_weight,
            ..Self::new(se_id)
        }
    }
}

// Client tuning: retail SE DATs ship no falloff curve, so the near field is ours. Sized to hold
// a melee exchange dry — the player and whatever it is trading blows with stand a few yalms
// apart, and their swing/impact SE must not wobble as the two shuffle.
pub const SFX_DRY_RADIUS_YALMS: f32 = 8.0;

// LSB stops streaming an entity to a client past this radius, so past it there is no entity in
// our world model to have made the sound.
pub const SFX_CUTOFF_YALMS: f32 = ffxi_proto::entity_stream::ENTITY_RENDER_DISTANCE_YALMS;

// Amplitude follows a point source's 1/r pressure law outside the dry radius, windowed
// linearly to exactly zero at the cutoff so culling a far emitter can never click.
//
// Sole authority for SE loudness — do NOT also set `PlaybackSettings::with_spatial(true)`.
// That routes through rodio's Spatial (rodio-0.22.2 src/source/spatial.rs:56-67), whose per-ear
// gain is `(1/dist_sq).min(1)` times a pan term anti-correlated with azimuth, i.e. a second
// distance law stacked on this one. Stereo placement comes from the reference pan law in
// [`sfx_mix`], with the emitter expressed relative to the camera.
pub fn sfx_attenuation(listener: Vec3, emitter: Vec3) -> f32 {
    let dist = listener.distance(emitter);
    if dist <= SFX_DRY_RADIUS_YALMS {
        return 1.0;
    }
    if dist >= SFX_CUTOFF_YALMS {
        return 0.0;
    }
    let pressure = SFX_DRY_RADIUS_YALMS / dist;
    let window = 1.0 - (dist - SFX_DRY_RADIUS_YALMS) / (SFX_CUTOFF_YALMS - SFX_DRY_RADIUS_YALMS);
    pressure * window
}

/// The camera as the reference SE mixer hears it: position, orientation, and lens.
#[derive(Clone, Copy, Debug)]
pub struct SfxCameraEar {
    pub world_from_view: bevy::math::Affine3A,
    /// Tangent of half the vertical field of view.
    pub tan_half_vfov: f32,
}

impl SfxCameraEar {
    pub fn new(camera: &GlobalTransform, projection: Option<&Projection>) -> Self {
        let tan_half_vfov = match projection {
            Some(Projection::Perspective(p)) => (p.fov * 0.5).tan(),
            // The retail default focal length, about 57.5 degrees.
            _ => {
                crate::graphics_settings::RETAIL_PROJECTION_HALF_HEIGHT
                    / crate::graphics_settings::RETAIL_DEFAULT_FOCAL_LENGTH
            }
        };
        Self {
            world_from_view: camera.affine(),
            tan_half_vfov,
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.world_from_view.translation.into()
    }

    /// Whether `emitter` is behind the camera, and its pan byte.
    ///
    /// Bevy cameras look down -Z, so positive view depth is behind the eye. The reference
    /// divides by the depth with a floor of one unit, so a source beside the eye pans hard.
    /// It scales by the focal length over 512, which is `0.375 / tan(vfov / 2)` because the
    /// focal length is `192 / tan(vfov / 2)`. A source within 0.1 of the eye stays centred.
    pub fn place(&self, emitter: Vec3) -> (bool, u8) {
        let view = self.world_from_view.inverse().transform_point3(emitter);
        let behind = view.z > se_mixer::BEHIND_CAMERA_DEPTH;
        if view.length() < se_mixer::PAN_MIN_DISTANCE {
            return (behind, se_mixer::CENTRE_PAN);
        }
        let offset =
            0.375 * view.x / (view.z.abs().max(1.0) * self.tan_half_vfov.max(f32::EPSILON));
        (behind, se_mixer::pan_byte(offset))
    }
}

/// The listeners one SE request is mixed against.
#[derive(Clone, Copy, Debug, Default)]
pub struct SfxListeners {
    pub player: Option<Vec3>,
    pub camera: Option<SfxCameraEar>,
}

impl SfxListeners {
    /// Where falloff distance is measured from for `ev`.
    ///
    /// An authored-range cue follows the reference Calc3D law, which measures from the camera
    /// eye. An unauthored cue keeps the client point-source law, whose cutoff is LSB's
    /// player-measured streaming radius
    /// (vendor/server/src/map/zone_entities.cpp CZoneEntities::TryAddToNearbySpawnLists).
    /// Each falls back to the other listener in the model viewer, launcher backdrop, and
    /// pre-spawn frames.
    pub fn distance_origin(&self, ev: &SfxEvent) -> Option<Vec3> {
        let eye = self.camera.map(|c| c.eye());
        if ev.range.is_some() {
            eye.or(self.player)
        } else {
            self.player.or(eye)
        }
    }
}

// The debug toast is the only surface where SE distance mixing is observable at runtime —
// without the distance and gain, a world emitter is indistinguishable from a 2D UI beep.
pub fn sfx_debug_line(ev: &SfxEvent, listener: Option<Vec3>, volume: f32) -> String {
    match (ev.emitter, listener) {
        (Some(emitter), Some(listener)) => format!(
            "✦ SFX #{} {:.0}y vol {:.2}",
            ev.se_id,
            listener.distance(emitter),
            volume
        ),
        _ => format!("✦ SFX #{}", ev.se_id),
    }
}

/// Distance falloff of `ev`, 0..=1, before the reference mixer indexes it.
///
/// A world emitter with no listener yet (the self actor spawns a frame later) mixes dry rather
/// than silent.
pub fn sfx_falloff(ev: &SfxEvent, listener: Option<Vec3>) -> f32 {
    let attenuation = match (ev.emitter, listener) {
        (Some(emitter), Some(listener)) => match ev.range {
            // Authored ranges ride the retail Calc3D law; unauthored cues keep the client
            // point-source model for zone beds and UI-anchored emitters.
            Some((near, far)) => {
                sfx_attenuation_calc3d(listener, emitter, near, far, ev.vertical_weight)
            }
            None => sfx_attenuation(listener, emitter),
        },
        _ => 1.0,
    };
    (ev.volume * attenuation).clamp(0.0, 1.0)
}

/// One SE request reduced to the reference mixer's volume index and pan byte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SfxMix {
    pub index: u8,
    pub pan: u8,
    /// Linear level of the index at this pan, before the per-ear pan gains.
    pub amplitude: f32,
}

impl SfxMix {
    /// Per-ear gains, or `None` for a centred cue that plays unchanged.
    pub fn ear_gains(&self) -> Option<[f32; 2]> {
        (se_mixer::pan_hundredths(self.pan) != 0).then(|| se_mixer::ear_gains(self.pan))
    }
}

/// Mix `ev` with the reference SE law at the Sound Effects Volume `effects` (0..=1).
///
/// A 2D cue is centred and in front. A world emitter takes its behind-camera factor and pan
/// from the camera, and its falloff from [`SfxListeners::distance_origin`].
pub fn sfx_mix(ev: &SfxEvent, listeners: &SfxListeners, effects: f32) -> SfxMix {
    let falloff = sfx_falloff(ev, listeners.distance_origin(ev));
    let (behind, pan) = match (ev.emitter, listeners.camera) {
        (Some(emitter), Some(camera)) => camera.place(emitter),
        _ => (false, se_mixer::CENTRE_PAN),
    };
    let index = se_mixer::volume_index(1.0, falloff, behind, effects);
    SfxMix {
        index,
        pan,
        amplitude: se_mixer::index_amplitude(index, pan),
    }
}

// research/XIClient/src/XIClient/source/World/Generator/Effects/CYySoundElem.cpp CYySoundElem::zone_volume —
// the class defaults Calc3D substitutes for a DAT-authored 0. Load-bearing, not defensive:
// 591 of the 5,895 shipped sound generators author (far 0, near 0).
pub const SOUND_NEAR_DEFAULT: f32 = 3.0;
pub const SOUND_FAR_DEFAULT: f32 = 30.0;

// CYySepRes.cpp CYySepRes::Calc3D weights the vertical delta 3x unless the elem is unattached
// (`a8 == 1`). CYyGenerator.cpp CYyGenerator::ElemGenerate sets that flag exactly when the generator's
// attachment code is 0, which every zone-static emitter is.
pub const ATTACHED_VERTICAL_WEIGHT: f32 = 3.0;
pub const UNATTACHED_VERTICAL_WEIGHT: f32 = 1.0;

// research/XIClient/src/XIClient/source/Resource/Derived/CYySepRes.cpp CYySepRes::Calc3D `Calc3D`:
// full inside `near`, a linear ramp to silence at `far`, and a hard cull past it. The
// shipped `near > far` generators fall out of the ordering — everything inside far is
// full volume. The behind-camera factor and the pan are applied later, in [`sfx_mix`].
pub fn sfx_attenuation_calc3d(
    listener: Vec3,
    emitter: Vec3,
    near: f32,
    far: f32,
    vertical_weight: f32,
) -> f32 {
    let near = if near == 0.0 {
        SOUND_NEAR_DEFAULT
    } else {
        near
    };
    let far = if far == 0.0 { SOUND_FAR_DEFAULT } else { far };
    let mut delta = listener - emitter;
    delta.y *= vertical_weight;
    let dist = delta.length();
    if dist > far {
        return 0.0;
    }
    if dist <= near {
        return 1.0;
    }
    1.0 - (dist - near) / (far - near)
}

#[derive(Resource, Default, Debug)]
pub struct SeRegistry {
    pub by_name: std::collections::HashMap<[u8; 4], u32>,
}

impl SeRegistry {
    pub fn lookup(&self, name: [u8; 4]) -> Option<u32> {
        self.by_name.get(&name).copied()
    }
}

/// Decoded SE handles, keyed by se id AND loop policy.
///
/// The two are not interchangeable: a bed handed to `play_sfx_system` would never end,
/// and a one-shot handle handed to the bed would fall silent after one pass.
#[derive(Resource, Default)]
pub struct SfxCache {
    cached: std::collections::HashMap<(u32, bool), Handle<PcmAudio>>,
    missing: std::collections::HashSet<u32>,
}

impl SfxCache {
    /// Sole loader for `PcmAudio` SE assets, so the loop policy has one home.
    ///
    /// `looping` keeps the decoded loop point (`ffxi_audio` reads it from the SPW header);
    /// a looping cue whose file carries no marker restarts from the top, the same policy
    /// `apply_bgm_system` applies to an unmarked BGM.
    pub fn handle(
        &mut self,
        install: &std::path::Path,
        pcm_assets: &mut Assets<PcmAudio>,
        se_id: u32,
        looping: bool,
    ) -> Option<Handle<PcmAudio>> {
        if let Some(h) = self.cached.get(&(se_id, looping)) {
            return Some(h.clone());
        }
        if self.missing.contains(&se_id) {
            return None;
        }
        let Some(path) = find_audio(install, AudioKind::Sfx, se_id) else {
            // Five ids referenced by the shipped zone DATs are absent from a retail
            // install; a looping emitter would otherwise re-warn every frame.
            self.missing.insert(se_id);
            warn!("audio: sfx {se_id} not found under {}", install.display());
            return None;
        };
        let decoded = match decode_file(&path) {
            Ok(d) => d,
            Err(e) => {
                self.missing.insert(se_id);
                warn!("audio: sfx {se_id} decode failed: {e}");
                return None;
            }
        };
        let mut pcm = PcmAudio::from_decoded(decoded);
        pcm = if looping {
            let start = pcm.loop_start_sample.unwrap_or(0);
            pcm.with_loop(Some(start))
        } else {
            pcm.with_loop(None)
        };
        let handle = pcm_assets.add(pcm);
        self.cached.insert((se_id, looping), handle.clone());
        Some(handle)
    }
}

#[derive(Component)]
struct OneShotSfxId(u32);

fn log_sfx_sink_added(event: On<Add<AudioSink>>, sinks: Query<(&OneShotSfxId, &AudioSink)>) {
    let Ok((sound, sink)) = sinks.get(event.entity) else {
        return;
    };
    info!(
        target: "audio::diagnostics",
        diagnostic_schema = 1,
        event_kind = "sfx_sink_added",
        se_id = sound.0,
        empty = sink.empty(),
        "one-shot sound sink added"
    );
}

pub fn play_sfx_system(
    mut events: MessageReader<SfxEvent>,
    slots: Res<BgmSlots>,
    mute: Res<AudioMuteState>,
    listener_player: Query<&Transform, With<crate::components::IsSelf>>,
    listener_camera: Query<
        (&GlobalTransform, Option<&Projection>),
        With<crate::view_camera::OperatorCamera>,
    >,
    mut cache: ResMut<SfxCache>,
    mut pcm_assets: ResMut<Assets<PcmAudio>>,
    mut commands: Commands,
    mut toasts: MessageWriter<crate::snapshot::ToastEvent>,
    mut last_chat: Local<Option<(u32, std::time::Instant)>>,
    mut warned: Local<bool>,
) {
    if events.is_empty() {
        return;
    }
    // A muted run still records each request, so a silent verification run keeps its cue log.
    if mute.sfx {
        for ev in events.read() {
            info!(target: "audio::sfx", se_id = ev.se_id, muted = true, "sfx requested");
        }
        return;
    }
    let Some(install) = slots.install_root.clone() else {
        if !*warned {
            warn!(
                "audio: SFX events are firing but install_root is unset; \
                 set FFXI_DAT_PATH to hear them."
            );
            *warned = true;
        }
        return;
    };
    let listeners = SfxListeners {
        player: listener_player.iter().next().map(|xf| xf.translation),
        camera: listener_camera
            .iter()
            .next()
            .map(|(xf, projection)| SfxCameraEar::new(xf, projection)),
    };
    for ev in events.read() {
        let mix = sfx_mix(ev, &listeners, mute.effects);
        // Kuluu's master volume has no reference counterpart; it scales the reference level.
        let volume = mix.amplitude * mute.master;
        info!(
            target: "audio::sfx",
            se_id = ev.se_id,
            volume,
            index = mix.index,
            pan = mix.pan,
            "sfx requested"
        );
        if volume <= 0.0 {
            continue;
        }
        let Some(mut handle) = cache.handle(&install, &mut pcm_assets, ev.se_id, false) else {
            continue;
        };
        if let Some(gains) = mix.ear_gains() {
            // A panned copy shares the decoded samples; it is freed with its despawned player.
            if let Some(panned) = pcm_assets.get(&handle).map(|pcm| pcm.panned(gains)) {
                handle = pcm_assets.add(panned);
            }
        }
        commands.spawn((
            InGameEntity,
            OneShotSfxId(ev.se_id),
            AudioPlayer(handle),
            PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(volume)),
        ));

        let now = std::time::Instant::now();
        let dup = matches!(
            *last_chat,
            Some((id, t)) if id == ev.se_id
                && now.saturating_duration_since(t) < std::time::Duration::from_millis(250)
        );
        if !dup {
            toasts.write(crate::snapshot::ToastEvent::debug(sfx_debug_line(
                ev,
                listeners.distance_origin(ev),
                volume,
            )));
            *last_chat = Some((ev.se_id, now));
        }
    }
}

#[derive(Resource, Debug, Clone, Default)]
pub struct SystemSfxTable {
    pub zone_changed: Option<u32>,

    pub low_hp: Option<u32>,

    pub engaged_by: Option<u32>,

    pub engage_self: Option<u32>,

    pub swing_tick: Option<u32>,

    pub tell_received: Option<u32>,

    /// Played together, in order, on the level-up message.
    pub level_up: Vec<u32>,

    pub skill_level_up: Option<u32>,

    pub ui_chat_open: Option<u32>,

    pub ui_chat_send: Option<u32>,

    pub ui_chat_cancel: Option<u32>,

    pub ui_menu_open: Option<u32>,

    pub ui_menu_move: Option<u32>,

    pub ui_menu_confirm: Option<u32>,

    pub ui_menu_cancel: Option<u32>,

    pub ui_command_ok: Option<u32>,

    pub ui_command_err: Option<u32>,
}

impl SystemSfxTable {
    /// The cues the pinned reference was observed to request, one field at a time.
    ///
    /// The menu cues are mapped: the main menu opening plays se000014, each cursor move
    /// se000001, a confirm se000002 and a cancel se000003 (reference sound log, game
    /// 30261102_0, baseline profile). Two observed sounds come from routine stages instead, so a table
    /// entry would play them twice. The level-up pair se012094 and se000007 comes from the
    /// `lvup` routine (scheduler_runtime dispatch_sound_stages). The sound after a win
    /// (se006084 unarmed, se006066 with a sword) is the weapon sheathe ([`weapon_draw`]).
    /// Other cues stay unmapped until observed.
    pub fn reference_baseline() -> Self {
        Self {
            ui_menu_open: Some(14),
            ui_menu_move: Some(1),
            ui_menu_confirm: Some(2),
            ui_menu_cancel: Some(3),
            ..Self::default()
        }
    }
}

#[derive(Resource, Default)]
pub struct SystemSfxCursor {
    /// `EventLog::pushed_total` index of the next unread event.
    next: u64,
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct CombatSfxState {
    pub prev_engaged: bool,
    pub prev_battle_count: usize,
}

pub fn fire_combat_sfx_events(
    scene: Res<crate::snapshot::SceneState>,
    table: Res<SystemSfxTable>,
    mut state: ResMut<CombatSfxState>,
    mut writer: MessageWriter<SfxEvent>,
) {
    let snap = &scene.snapshot;

    let engaged_now = snap
        .self_char_id
        .and_then(|sid| snap.entities.iter().find(|e| e.id == sid))
        .map(|self_pc| self_pc.bt_target_id != 0)
        .unwrap_or(false);
    if engaged_now && !state.prev_engaged {
        if let Some(se_id) = table.engage_self {
            writer.write(SfxEvent::new(se_id));
        }
    }
    state.prev_engaged = engaged_now;

    let battle_count = crate::snapshot::rendered_chat(&scene)
        .iter()
        .filter(|l| l.channel.is_battle_action())
        .count();
    if battle_count > state.prev_battle_count {
        if let Some(se_id) = table.swing_tick {
            writer.write(SfxEvent::new(se_id));
        }
    }
    state.prev_battle_count = battle_count;
}

pub fn fire_system_sfx_events(
    events: Res<EventLog>,
    table: Res<SystemSfxTable>,
    mut cursor: ResMut<SystemSfxCursor>,
    mut writer: MessageWriter<SfxEvent>,
) {
    for (i, ev) in events.recent_with_index() {
        if i < cursor.next {
            continue;
        }
        if matches!(ev, ViewerEvent::LevelUp { .. }) {
            for &se_id in &table.level_up {
                writer.write(SfxEvent::new(se_id));
            }
            continue;
        }
        let id = match ev {
            ViewerEvent::ZoneChanged { .. } => table.zone_changed,
            ViewerEvent::LowHp { .. } => table.low_hp,
            ViewerEvent::EngagedBy { .. } => table.engaged_by,
            ViewerEvent::TellReceived { .. } => table.tell_received,
            ViewerEvent::SkillLevelUp { .. } => table.skill_level_up,
            _ => None,
        };
        if let Some(se_id) = id {
            writer.write(SfxEvent::new(se_id));
        }
    }
    cursor.next = events.pushed_total;
}

#[derive(Default, PartialEq, Eq, Clone, Copy, Debug)]
pub enum InputModeKind {
    #[default]
    World,
    Chat,
    Menu,
    Overlay,
    Dialog,
    PassiveCursor,
}

impl InputModeKind {
    fn of(mode: &crate::InputMode) -> Self {
        match mode {
            crate::InputMode::World => Self::World,
            crate::InputMode::Chat(_) => Self::Chat,
            crate::InputMode::Menu(_) => Self::Menu,
            crate::InputMode::Trade => Self::Overlay,
            crate::InputMode::SubTarget(_) => Self::Overlay,
            crate::InputMode::Dialog(_) => Self::Dialog,
            crate::InputMode::DeliveryBox => Self::Dialog,
            crate::InputMode::Check
            | crate::InputMode::Bazaar
            | crate::InputMode::Auction
            | crate::InputMode::Shop => Self::Menu,
            crate::InputMode::PassiveCursor(_) => Self::PassiveCursor,
        }
    }
}

/// The menu cursor a move sound tracks: the list level that owns the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuCursorSpot {
    depth: usize,
    kind: crate::MenuKind,
    cursor: usize,
}

impl MenuCursorSpot {
    fn of(mode: &crate::InputMode) -> Option<Self> {
        let crate::InputMode::Menu(stack) = mode else {
            return None;
        };
        let level = stack.active_level()?;
        Some(Self {
            depth: stack.levels.len(),
            kind: level.kind,
            cursor: level.cursor,
        })
    }
}

/// The menu sound a mode change requests, from the one place that sees every menu built on
/// the shared stack. `prev_cursor` is the cursor spot the last frame ended on.
///
/// A step down or up the list requests the move sound only when the highlighted row
/// changed, so a press at the end of a list that does not wrap stays silent. Opening,
/// pushing a level and popping one each request one sound, and a frame that does one of
/// those requests no move sound on top of it.
fn menu_sound(
    table: &SystemSfxTable,
    prev: (InputModeKind, usize, Option<MenuCursorSpot>),
    new: (InputModeKind, usize, Option<MenuCursorSpot>),
) -> Option<u32> {
    let (prev_kind, prev_depth, prev_spot) = prev;
    let (new_kind, new_depth, new_spot) = new;
    let in_menus = |kind| matches!(kind, InputModeKind::Menu | InputModeKind::Overlay);
    if new_kind != prev_kind {
        return match (in_menus(prev_kind), in_menus(new_kind)) {
            (false, true) => table.ui_menu_open,
            (true, false) => table.ui_menu_cancel,
            _ => None,
        };
    }
    if new_kind != InputModeKind::Menu {
        return None;
    }
    if new_depth > prev_depth {
        return table.ui_menu_confirm;
    }
    if new_depth < prev_depth {
        return table.ui_menu_cancel;
    }
    match (prev_spot, new_spot) {
        (Some(before), Some(after))
            if before.kind == after.kind && before.cursor != after.cursor =>
        {
            table.ui_menu_move
        }
        _ => None,
    }
}

pub fn observe_ui_mode_transitions(
    mode: Res<crate::InputMode>,
    table: Res<SystemSfxTable>,
    mut writer: MessageWriter<SfxEvent>,
    mut prev: Local<(InputModeKind, usize, Option<MenuCursorSpot>)>,
) {
    let new_kind = InputModeKind::of(&mode);
    let new_menu_depth = match &*mode {
        crate::InputMode::Menu(stack) => stack.levels.len(),
        _ => 0,
    };
    let new = (new_kind, new_menu_depth, MenuCursorSpot::of(&mode));
    if let Some(se_id) = menu_sound(&table, *prev, new) {
        writer.write(SfxEvent::new(se_id));
    }
    if new_kind == InputModeKind::Chat && prev.0 != InputModeKind::Chat {
        if let Some(se_id) = table.ui_chat_open {
            writer.write(SfxEvent::new(se_id));
        }
    } else if prev.0 == InputModeKind::Chat && new_kind != InputModeKind::Chat {
        if let Some(se_id) = table.ui_chat_cancel {
            writer.write(SfxEvent::new(se_id));
        }
    }
    *prev = new;
}

pub const WEATHER_FADE_SECS: f32 = 1.0;

pub const BGM_FADE_SECS: f32 = 1.5;

#[derive(Component, Debug, Clone, Copy)]
pub struct AudioFade {
    pub from: f32,
    pub to: f32,
    pub t: f32,
    pub duration: f32,
    pub despawn_on_end: bool,
    /// The fade scales with the effects gain, not the music gain.
    pub effect: bool,
}

impl AudioFade {
    fn fade_in(duration: f32) -> Self {
        Self {
            from: 0.0,
            to: 1.0,
            t: 0.0,
            duration,
            despawn_on_end: false,
            effect: false,
        }
    }
    fn fade_out(duration: f32) -> Self {
        Self {
            from: 1.0,
            to: 0.0,
            t: 0.0,
            duration,
            despawn_on_end: true,
            effect: false,
        }
    }
    fn on_effects(self) -> Self {
        Self {
            effect: true,
            ..self
        }
    }
}

pub fn tick_audio_fades(
    time: Res<Time>,
    mute: Res<AudioMuteState>,
    mut q: Query<(Entity, &mut AudioFade, Option<&mut bevy::audio::AudioSink>)>,
    mut commands: Commands,
) {
    // The channel's gain scales the fade curve so a fade-in lands on the
    // user's chosen level, not a hard 1.0.
    let dt = time.delta_secs();
    for (entity, mut fade, sink) in q.iter_mut() {
        fade.t += dt;
        let t = (fade.t / fade.duration).clamp(0.0, 1.0);
        let gain = if fade.effect {
            mute.sfx_gain()
        } else {
            mute.bgm_gain()
        };
        let vol = (fade.from + (fade.to - fade.from) * t) * gain;
        if let Some(mut s) = sink {
            s.set_volume(bevy::audio::Volume::Linear(vol));
        }
        if fade.t >= fade.duration {
            if fade.despawn_on_end {
                commands.entity(entity).try_despawn();
            } else {
                commands.entity(entity).try_remove::<AudioFade>();
            }
        }
    }
}

/// Live-apply the music gain to the playing BGM sink, and the effects gain
/// to the zone ambient bed, when [`AudioMuteState`] changes. The fade tick
/// owns a sink's volume while its fade is active; once the fade component is
/// gone nothing else touches the steady sink, so this is what makes a volume
/// change audible at once instead of only after the next track or bed swap.
pub fn apply_master_volume_on_change(
    mute: Res<AudioMuteState>,
    slots: Res<BgmSlots>,
    bed: Option<Res<ZoneAmbientBed>>,
    fades: Query<(), With<AudioFade>>,
    mut sinks: Query<&mut bevy::audio::AudioSink>,
) {
    if !mute.is_changed() {
        return;
    }
    let steady = [
        (slots.active_entity, mute.bgm_gain()),
        (bed.and_then(|bed| bed.entity), mute.sfx_gain()),
    ];
    for (entity, gain) in steady {
        let Some(e) = entity.filter(|e| fades.get(*e).is_err()) else {
            continue;
        };
        if let Ok(mut sink) = sinks.get_mut(e) {
            sink.set_volume(bevy::audio::Volume::Linear(gain));
        }
    }
}

/// Ordered audio stages: music state first, then sound producers, then the
/// single playback consumer of [`SfxEvent`] and the fades.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioSet {
    Music,
    Produce,
    Play,
}

/// The shared playback provider: the PCM source type, the sound caches,
/// mute and master volume, [`SfxEvent`] playback and fades. Producers write
/// [`SfxEvent`] in [`AudioSet::Produce`]; this plugin is their one consumer.
pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        static START_LOG_ENABLED: OnceLock<bool> = OnceLock::new();
        if crate::env_flags::env_flag(&START_LOG_ENABLED, "KULUU_SFX_START_LOG") {
            // Bevy adds the sink after queuing the decoded source.
            app.add_observer(log_sfx_sink_added);
        }
        app.add_audio_source::<PcmAudio>();
        app.init_resource::<BgmSlots>()
            .init_resource::<BgmPlaybackState>()
            .init_resource::<AudioMuteState>()
            .init_resource::<SeRegistry>()
            .init_resource::<SfxCache>()
            .add_message::<SfxEvent>()
            .configure_sets(
                Update,
                (AudioSet::Music, AudioSet::Produce, AudioSet::Play)
                    .chain()
                    .after(crate::weather::WeatherSampleSet),
            )
            .add_systems(
                Update,
                (
                    play_sfx_system,
                    tick_audio_fades,
                    apply_master_volume_on_change,
                )
                    .chain()
                    .in_set(AudioSet::Play),
            );
    }
}

/// Zone, battle and event music: slot state, playback and loop reports.
/// Without it no music plays and sound effects are unaffected.
pub struct MusicPlugin;

impl Plugin for MusicPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (
                drain_music_events_system,
                derive_bgm_playback_state,
                apply_bgm_system,
                report_bgm_loops_system,
            )
                .chain()
                .in_set(AudioSet::Music),
        );
    }
}

/// Menu and system sounds, including the UI mode transition cues.
pub struct SystemSoundPlugin;

impl Plugin for SystemSoundPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SystemSfxTable::reference_baseline())
            .init_resource::<SystemSfxCursor>()
            .add_systems(
                Update,
                (fire_system_sfx_events, observe_ui_mode_transitions)
                    .chain()
                    .in_set(AudioSet::Produce),
            );
    }
}

/// Combat sound effects from the battle event stream.
pub struct CombatSoundPlugin;

impl Plugin for CombatSoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CombatSfxState>().add_systems(
            Update,
            fire_combat_sfx_events
                .after(fire_system_sfx_events)
                .before(observe_ui_mode_transitions)
                .in_set(AudioSet::Produce),
        );
    }
}

/// Music and sound effects, with each optional sound feature as its own plugin.
pub struct AudioPlugins;

impl PluginGroup for AudioPlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        bevy::app::PluginGroupBuilder::start::<Self>()
            .add(AudioPlugin)
            .add(MusicPlugin)
            .add(SystemSoundPlugin)
            .add(CombatSoundPlugin)
            .add(footstep::FootstepSoundPlugin)
            .add(ZoneAmbiencePlugin)
            .add(weapon_draw::WeaponDrawSoundPlugin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{SceneSnapshot, ViewerEvent};

    fn audio_systems(app: &mut App, name: &str) -> usize {
        app.world_mut().schedule_scope(Update, |world, schedule| {
            schedule.initialize(world).unwrap();
            schedule
                .systems()
                .unwrap()
                .filter(|(_, system)| system.name().as_string().ends_with(name))
                .count()
        })
    }

    fn audio_app(group: bevy::app::PluginGroupBuilder) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_resource::<crate::snapshot::SceneState>()
            .add_plugins(group);
        app
    }

    #[derive(Resource)]
    struct SilentSource;

    impl crate::source::SceneSource for SilentSource {
        fn poll_snapshot(&mut self) -> Option<Box<kuluu_snapshot::SceneSnapshot>> {
            None
        }
        fn drain_deltas(&mut self) -> Vec<kuluu_snapshot::SceneDelta> {
            Vec::new()
        }
        fn drain_events(&mut self) -> Vec<kuluu_snapshot::ViewerEvent> {
            Vec::new()
        }
    }

    /// The viewer group exposes the audio members, so a host can compose a
    /// silent client by disabling them; the viewer core keeps the mute
    /// settings the menus read.
    #[test]
    fn the_viewer_group_exposes_the_audio_members() {
        let group = crate::ViewerPlugins::<SilentSource>::default().build();
        assert!(group.enabled::<AudioPlugin>());
        assert!(group.enabled::<MusicPlugin>());
        let silent = group
            .disable::<AudioPlugin>()
            .disable::<MusicPlugin>()
            .disable::<SystemSoundPlugin>()
            .disable::<CombatSoundPlugin>()
            .disable::<footstep::FootstepSoundPlugin>()
            .disable::<ZoneAmbiencePlugin>()
            .disable::<weapon_draw::WeaponDrawSoundPlugin>();
        assert!(!silent.enabled::<AudioPlugin>());
        assert!(silent.enabled::<crate::ViewerCorePlugin<SilentSource>>());
    }

    /// Each producer can be omitted alone; the playback consumer stays one.
    #[test]
    fn music_and_sound_producers_can_be_omitted_alone() {
        let mut app = audio_app(AudioPlugins.build().disable::<MusicPlugin>());
        assert_eq!(audio_systems(&mut app, "apply_bgm_system"), 0);
        assert_eq!(audio_systems(&mut app, "play_sfx_system"), 1);
        assert_eq!(audio_systems(&mut app, "fire_combat_sfx_events"), 1);

        let mut app = audio_app(AudioPlugins.build().disable::<CombatSoundPlugin>());
        assert_eq!(audio_systems(&mut app, "fire_combat_sfx_events"), 0);
        assert_eq!(audio_systems(&mut app, "apply_bgm_system"), 1);
        assert_eq!(audio_systems(&mut app, "fire_system_sfx_events"), 1);

        let mut app = audio_app(AudioPlugins.build().disable::<SystemSoundPlugin>());
        assert_eq!(audio_systems(&mut app, "fire_system_sfx_events"), 0);
        assert_eq!(audio_systems(&mut app, "play_sfx_system"), 1);
    }

    #[test]
    fn now_playing_toast_is_devhud_only_and_ascii() {
        let track_id = ffxi_audio::music_catalog::MUSIC_CATALOG[0].0;
        let (_, name, composer) = ffxi_audio::music_catalog::lookup(track_id).unwrap();
        let toast = now_playing_toast(0, track_id);
        assert_eq!(
            toast.line.text,
            format!("Now playing: \"{name}\" by {composer} [track #{track_id}, slot=ZoneDay]")
        );
        assert!(toast.line.text.is_ascii(), "{}", toast.line.text);
        assert!(!crate::snapshot::chat_line_visible(
            toast.line.channel,
            false
        ));
        assert!(crate::snapshot::chat_line_visible(toast.line.channel, true));
    }

    #[test]
    fn default_state_picks_zone_not_combat_when_both_filled() {
        let mut slots = BgmSlots::default();
        slots.tracks[0] = Some(101);
        slots.tracks[2] = Some(99);
        let state = BgmPlaybackState::default();
        assert_eq!(resolve_audible_slot(&slots, &state), Some((0, 101)));
    }

    #[test]
    fn combat_overrides_zone_only_when_engaged() {
        let mut slots = BgmSlots::default();
        slots.tracks[0] = Some(101);
        slots.tracks[2] = Some(99);
        let engaged = BgmPlaybackState {
            engaged_solo: true,
            ..Default::default()
        };
        assert_eq!(resolve_audible_slot(&slots, &engaged), Some((2, 99)));
    }

    #[test]
    fn reactor_goal_drives_engaged_without_server_bt_target() {
        use kuluu_snapshot::{ReactorGoal, SceneSnapshot};
        let idle = SceneSnapshot {
            self_char_id: Some(180907),
            current_goal: Some(ReactorGoal::Idle),
            ..Default::default()
        };
        assert!(!self_engaged(&idle));

        let engaged = SceneSnapshot {
            self_char_id: Some(180907),
            current_goal: Some(ReactorGoal::Engaged {
                target_id: 42,
                attack_issued: true,
            }),
            ..Default::default()
        };
        assert!(self_engaged(&engaged));
    }

    #[test]
    fn dead_state_picks_dead_slot_above_all_else() {
        let mut slots = BgmSlots::default();
        slots.tracks[0] = Some(101);
        slots.tracks[2] = Some(99);
        slots.tracks[5] = Some(70);
        let state = BgmPlaybackState {
            engaged_solo: true,
            dead: true,
            ..Default::default()
        };
        assert_eq!(resolve_audible_slot(&slots, &state), Some((5, 70)));
    }

    #[test]
    fn dead_track_zero_means_silence_not_fallthrough() {
        let mut slots = BgmSlots::default();
        slots.tracks[0] = Some(101);
        slots.tracks[5] = Some(0);
        let state = BgmPlaybackState {
            dead: true,
            ..Default::default()
        };
        assert_eq!(resolve_audible_slot(&slots, &state), None);
    }

    #[test]
    fn ko_without_a_dead_slot_track_selects_the_fixed_defeat_track() {
        let mut slots = BgmSlots::default();
        slots.tracks[0] = Some(109);
        slots.tracks[2] = Some(101);
        slots.tracks[4] = Some(212);
        let state = BgmPlaybackState {
            engaged_solo: true,
            mounted: true,
            dead: true,
            ..Default::default()
        };
        assert_eq!(resolve_audible_slot(&slots, &state), Some((5, 111)));
    }

    #[test]
    fn defeat_track_ends_with_the_ko_and_leaves_battle_and_mount_music_alone() {
        let mut slots = BgmSlots::default();
        slots.tracks[0] = Some(109);
        slots.tracks[2] = Some(101);
        slots.tracks[4] = Some(212);
        let alive = |engaged_solo, mounted| BgmPlaybackState {
            engaged_solo,
            mounted,
            ..Default::default()
        };
        assert_eq!(
            resolve_audible_slot(&slots, &alive(false, false)),
            Some((0, 109))
        );
        assert_eq!(
            resolve_audible_slot(&slots, &alive(true, false)),
            Some((2, 101))
        );
        assert_eq!(
            resolve_audible_slot(&slots, &alive(true, true)),
            Some((4, 212))
        );
    }

    fn menu_run(steps: &[&dyn Fn(&mut crate::InputMode)]) -> Vec<u32> {
        let mut app = App::new();
        app.add_message::<SfxEvent>()
            .insert_resource(SystemSfxTable::reference_baseline())
            .insert_resource(crate::InputMode::World)
            .add_systems(Update, observe_ui_mode_transitions);
        let mut heard = Vec::new();
        app.update();
        for step in steps {
            step(&mut app.world_mut().resource_mut::<crate::InputMode>());
            app.update();
            let world = app.world_mut();
            let mut messages = world.resource_mut::<Messages<SfxEvent>>();
            heard.extend(messages.drain().map(|ev| ev.se_id));
        }
        heard
    }

    fn cursor_to(mode: &mut crate::InputMode, cursor: usize) {
        let crate::InputMode::Menu(stack) = mode else {
            panic!("menu expected")
        };
        stack.active_level_mut().unwrap().cursor = cursor;
    }

    #[test]
    fn menu_open_move_confirm_and_cancel_play_the_reference_ids_once() {
        let heard = menu_run(&[
            &|m| *m = crate::InputMode::Menu(crate::MenuStack::root()),
            &|m| cursor_to(m, 1),
            &|m| cursor_to(m, 2),
            &|m| {
                let crate::InputMode::Menu(s) = m else {
                    panic!()
                };
                s.push(crate::MenuKind::Status);
            },
            &|m| {
                let crate::InputMode::Menu(s) = m else {
                    panic!()
                };
                s.pop();
            },
            &|m| *m = crate::InputMode::World,
        ]);
        assert_eq!(heard, vec![14, 1, 1, 2, 3, 3]);
    }

    #[test]
    fn menu_stays_silent_when_the_cursor_does_not_move() {
        let heard = menu_run(&[
            &|m| *m = crate::InputMode::Menu(crate::MenuStack::root()),
            &|m| cursor_to(m, 0),
            &|m| cursor_to(m, 0),
        ]);
        assert_eq!(heard, vec![14]);
    }

    #[test]
    fn menu_pushing_a_level_is_one_sound_not_a_move_too() {
        let heard = menu_run(&[
            &|m| *m = crate::InputMode::Menu(crate::MenuStack::root()),
            &|m| {
                cursor_to(m, 3);
                let crate::InputMode::Menu(s) = m else {
                    panic!()
                };
                s.push(crate::MenuKind::Status);
            },
        ]);
        assert_eq!(heard, vec![14, 2]);
    }

    #[test]
    fn omitting_the_menu_table_leaves_menus_silent() {
        let table = SystemSfxTable::default();
        let spot = None;
        assert_eq!(
            menu_sound(
                &table,
                (InputModeKind::World, 0, spot),
                (InputModeKind::Menu, 1, spot)
            ),
            None
        );
    }

    #[test]
    fn level_up_is_left_to_the_routine_sound_stages() {
        assert!(SystemSfxTable::reference_baseline().level_up.is_empty());
    }

    #[test]
    fn swap_skipped_when_only_slot_changes() {
        assert!(!bgm_swap_needed(Some((0, 24)), Some((1, 24))));
        assert!(!bgm_swap_needed(Some((1, 24)), Some((0, 24))));

        assert!(bgm_swap_needed(Some((0, 24)), Some((1, 25))));

        assert!(bgm_swap_needed(None, Some((0, 24))));
        assert!(bgm_swap_needed(Some((0, 24)), None));

        assert!(!bgm_swap_needed(None, None));
    }

    #[test]
    fn mog_house_forces_base_track_without_slot6() {
        let mut slots = BgmSlots::default();
        slots.tracks[0] = Some(101);
        let state = BgmPlaybackState {
            in_mog_house: true,
            ..Default::default()
        };
        assert_eq!(
            resolve_audible_slot(&slots, &state),
            Some((MOG_HOUSE_SLOT, MOG_HOUSE_BGM)),
            "LSB sends town music in the MH 0x00A; the client must force 126"
        );
    }

    #[test]
    fn mog_house_slot6_override_beats_forced_base() {
        let mut slots = BgmSlots::default();
        slots.tracks[0] = Some(101);
        slots.tracks[MOG_HOUSE_SLOT as usize] = Some(215);
        let state = BgmPlaybackState {
            in_mog_house: true,
            ..Default::default()
        };
        assert_eq!(
            resolve_audible_slot(&slots, &state),
            Some((MOG_HOUSE_SLOT, 215)),
            "a furniture 0x05F slot-6 track overrides the forced base"
        );
    }

    #[test]
    fn mog_house_base_never_plays_outside_mog_house() {
        let slots = BgmSlots::default();
        let state = BgmPlaybackState::default();
        assert_eq!(resolve_audible_slot(&slots, &state), None);
    }

    /// `NormalMusicPlay` reaches `play_index = 7` before the branch that can
    /// pick a battle track, so a party mate's claim inside the music radius
    /// must not pull the fishing track out from under the player.
    #[test]
    fn fishing_outranks_battle_music() {
        let mut slots = BgmSlots::default();
        slots.tracks[ZONE_DAY_SLOT as usize] = Some(101);
        slots.tracks[BATTLE_SOLO_SLOT as usize] = Some(98);
        slots.tracks[BATTLE_PARTY_SLOT as usize] = Some(99);
        slots.tracks[FISHING_SLOT as usize] = Some(88);
        let state = BgmPlaybackState {
            fishing: true,
            engaged_party: true,
            engaged_solo: true,
            ..Default::default()
        };
        assert_eq!(
            resolve_audible_slot(&slots, &state),
            Some((FISHING_SLOT, 88))
        );
    }

    /// GameManager.cpp GameManager::NormalMusicPlay: an empty fishing slot makes `NormalMusicPlay`
    /// return instead of descending, so the track already playing survives -
    /// it does not drop to the battle or day/night slot.
    #[test]
    fn fishing_without_slot_track_holds_current_track() {
        let mut slots = BgmSlots::default();
        slots.tracks[ZONE_DAY_SLOT as usize] = Some(101);
        slots.tracks[BATTLE_PARTY_SLOT as usize] = Some(99);
        slots.active = Some((MOG_HOUSE_SLOT, MOG_HOUSE_BGM));
        let state = BgmPlaybackState {
            fishing: true,
            engaged_party: true,
            ..Default::default()
        };
        assert_eq!(
            resolve_audible_slot(&slots, &state),
            Some((MOG_HOUSE_SLOT, MOG_HOUSE_BGM))
        );

        slots.tracks[FISHING_SLOT as usize] = Some(0);
        assert_eq!(
            resolve_audible_slot(&slots, &state),
            Some((MOG_HOUSE_SLOT, MOG_HOUSE_BGM)),
            "MusicBuff[7] == 0 is the exact retail early-return condition"
        );

        slots.active = None;
        assert_eq!(
            resolve_audible_slot(&slots, &state),
            None,
            "holding silence is still holding"
        );
    }

    /// The Mog House is the first `play_index` `NormalMusicPlay` tests, ahead
    /// of the dead and riding branches.
    #[test]
    fn mog_house_outranks_dead_and_mounted() {
        let mut slots = BgmSlots::default();
        slots.tracks[RIDING_SLOT as usize] = Some(77);
        slots.tracks[DEAD_SLOT as usize] = Some(70);
        slots.tracks[MOG_HOUSE_SLOT as usize] = Some(215);
        let state = BgmPlaybackState {
            in_mog_house: true,
            dead: true,
            mounted: true,
            ..Default::default()
        };
        assert_eq!(
            resolve_audible_slot(&slots, &state),
            Some((MOG_HOUSE_SLOT, 215))
        );
    }

    /// Riding is `play_index = 4`, below the dead branch and above fishing.
    #[test]
    fn dead_outranks_mounted_and_mounted_outranks_fishing() {
        let mut slots = BgmSlots::default();
        slots.tracks[RIDING_SLOT as usize] = Some(77);
        slots.tracks[DEAD_SLOT as usize] = Some(70);
        slots.tracks[FISHING_SLOT as usize] = Some(88);
        let state = BgmPlaybackState {
            dead: true,
            mounted: true,
            fishing: true,
            ..Default::default()
        };
        assert_eq!(resolve_audible_slot(&slots, &state), Some((DEAD_SLOT, 70)));

        let state = BgmPlaybackState {
            mounted: true,
            fishing: true,
            ..Default::default()
        };
        assert_eq!(
            resolve_audible_slot(&slots, &state),
            Some((RIDING_SLOT, 77))
        );
    }

    use crate::test_support::SELF_ID;
    const MATE_ID: u32 = 0x0100_0002;
    const STRANGER_ID: u32 = 0x0100_0003;

    fn mob_at(claim_id: u32, distance: f32) -> kuluu_snapshot::Entity {
        use kuluu_snapshot::{CharFlags, Entity, EntityKind, Vec3};
        Entity {
            id: 0x0200_0001,
            act_index: 2,
            kind: EntityKind::Mob,
            name: Some("Mob".into()),
            pos: Vec3 {
                x: distance,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id,
            speed: 25,
            speed_base: 25,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: CharFlags {
                monster: true,
                ..Default::default()
            },
            monstrosity: false,
        }
    }

    fn player() -> kuluu_snapshot::Entity {
        use kuluu_snapshot::EntityKind;
        let mut e = mob_at(0, 0.0);
        e.id = SELF_ID;
        e.act_index = 1;
        e.kind = EntityKind::Pc;
        e.char_flags = kuluu_snapshot::CharFlags::default();
        e
    }

    fn mate(id: u32) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            id,
            act_index: 0,
            name: Some("Mate".into()),
            hp: 1,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 0,
            main_job: 1,
            main_job_lv: 1,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            in_mog_house: false,
        }
    }

    fn snapshot_with(
        mob: kuluu_snapshot::Entity,
        party: Vec<kuluu_snapshot::PartyMember>,
    ) -> SceneSnapshot {
        SceneSnapshot {
            self_char_id: Some(SELF_ID),
            entities: vec![player(), mob],
            party,
            ..Default::default()
        }
    }

    /// The win sound is the weapon sheathe, a routine stage: the baseline table requests
    /// nothing when the engaged target dies, so the sheathe is not doubled.
    #[test]
    fn the_baseline_requests_no_table_cue_when_the_engaged_target_dies() {
        let mut app = App::new();
        app.add_message::<SfxEvent>()
            .init_resource::<crate::snapshot::SceneState>()
            .insert_resource(SystemSfxTable::reference_baseline())
            .init_resource::<CombatSfxState>()
            .add_systems(Update, fire_combat_sfx_events);
        let mob = mob_at(0, 1.0);
        let mob_id = mob.id;
        let mut snap = snapshot_with(mob, vec![]);
        snap.entities[0].bt_target_id = mob_id;
        snap.entities[1].hp_pct = Some(0);
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot = snap;
        app.update();
        let world = app.world_mut();
        let mut reg = bevy::ecs::system::SystemState::<MessageReader<SfxEvent>>::new(world);
        assert_eq!(reg.get_mut(world).expect("reader").read().count(), 0);
    }

    #[test]
    fn a_party_mates_claim_inside_the_music_radius_is_battle_music() {
        let party = vec![mate(SELF_ID), mate(MATE_ID)];
        let inside = PARTY_CLAIM_MUSIC_RADIUS_YALMS - 1.0;
        let snap = snapshot_with(mob_at(MATE_ID, inside), party.clone());
        assert!(!self_engaged(&snap), "the player has not engaged anything");
        assert!(party_claim_in_music_range(&snap));

        let outside = PARTY_CLAIM_MUSIC_RADIUS_YALMS;
        let snap = snapshot_with(mob_at(MATE_ID, outside), party);
        assert!(
            !party_claim_in_music_range(&snap),
            "the radius is exclusive: retail compares `< NameColorMusicDistance`"
        );
    }

    #[test]
    fn an_unrelated_players_claim_never_raises_battle_music() {
        let snap = snapshot_with(mob_at(STRANGER_ID, 1.0), vec![mate(SELF_ID)]);
        assert!(!party_claim_in_music_range(&snap));
    }

    #[test]
    fn the_players_own_claim_inside_the_radius_is_battle_music() {
        let snap = snapshot_with(mob_at(SELF_ID, 1.0), vec![]);
        assert!(party_claim_in_music_range(&snap));
    }

    #[test]
    fn a_dead_claimed_mob_stops_raising_battle_music() {
        let mut mob = mob_at(MATE_ID, 1.0);
        mob.hp_pct = Some(0);
        let snap = snapshot_with(mob, vec![mate(SELF_ID), mate(MATE_ID)]);
        assert!(
            !party_claim_in_music_range(&snap),
            "NameColorSet returns the dead colour before it ever reaches the claim branch"
        );
    }

    #[test]
    fn the_night_music_slot_is_chosen_by_vanadiel_hour() {
        for hour in 0..24u64 {
            // research/XIClient/src/XIClient/source/Game/GameManager.cpp GameManager::NormalMusicPlay selects the
            // night slot for `gamehour < 6 || gamehour >= 18`.
            assert_eq!(
                is_night_music_hour(hour),
                matches!(hour, 0..=5 | 18..=23),
                "vana hour {hour}"
            );
        }
    }

    #[test]
    fn derived_night_flag_follows_the_clock_not_the_sun_mesh() {
        fn is_night_at(hour: f32) -> bool {
            let mut app = App::new();
            app.init_resource::<crate::snapshot::SceneState>()
                .init_resource::<BgmPlaybackState>()
                .init_resource::<Time>()
                .insert_resource(crate::vana_time::VanaClock::anchored_at_hour(hour))
                .add_systems(Update, derive_bgm_playback_state);
            app.update();
            app.world().resource::<BgmPlaybackState>().is_night
        }
        assert!(!is_night_at(6.0));
        assert!(!is_night_at(12.0));
        assert!(!is_night_at(17.5));
        assert!(is_night_at(18.0));
        assert!(is_night_at(23.0));
        assert!(is_night_at(0.0));
        assert!(is_night_at(5.9));
    }

    #[test]
    fn a_nearby_party_claim_lights_the_battle_slot_without_self_engagement() {
        let mut app = App::new();
        app.init_resource::<crate::snapshot::SceneState>()
            .init_resource::<BgmPlaybackState>()
            .init_resource::<Time>()
            .insert_resource(crate::vana_time::VanaClock::anchored_at_hour(12.0))
            .add_systems(Update, derive_bgm_playback_state);
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot = snapshot_with(mob_at(MATE_ID, 1.0), vec![mate(SELF_ID), mate(MATE_ID)]);
        app.update();

        let state = *app.world().resource::<BgmPlaybackState>();
        assert!(
            state.engaged_party,
            "two party members: the party battle slot"
        );
        assert!(!state.engaged_solo);

        let mut slots = BgmSlots::default();
        slots.tracks[ZONE_DAY_SLOT as usize] = Some(101);
        slots.tracks[BATTLE_PARTY_SLOT as usize] = Some(99);
        assert_eq!(
            resolve_audible_slot(&slots, &state),
            Some((BATTLE_PARTY_SLOT, 99))
        );
    }

    #[test]
    fn ko_music_waits_the_reference_delay_after_the_death_state() {
        let mut app = App::new();
        app.init_resource::<crate::snapshot::SceneState>()
            .init_resource::<BgmPlaybackState>()
            .init_resource::<Time>()
            .insert_resource(crate::vana_time::VanaClock::anchored_at_hour(12.0))
            .add_systems(Update, derive_bgm_playback_state);
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .death_homepoint_secs = Some(1800);
        let advance = |app: &mut App, secs: f32| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(secs));
            app.update();
            app.world().resource::<BgmPlaybackState>().dead
        };
        assert!(
            !advance(&mut app, 0.0),
            "the K.O. instant keeps the old track"
        );
        assert!(!advance(&mut app, 1.0));
        assert!(
            advance(&mut app, 0.4),
            "1.4 s after the state the Dead track starts"
        );
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .death_homepoint_secs = None;
        assert!(!advance(&mut app, 0.1));
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .death_homepoint_secs = Some(1800);
        assert!(!advance(&mut app, 0.1), "a second K.O. restarts the wait");
    }

    #[test]
    fn fishing_in_a_party_keeps_the_fishing_track_while_a_mate_holds_a_claim() {
        let mut app = App::new();
        app.init_resource::<crate::snapshot::SceneState>()
            .init_resource::<BgmPlaybackState>()
            .init_resource::<Time>()
            .insert_resource(crate::vana_time::VanaClock::anchored_at_hour(12.0))
            .add_systems(Update, derive_bgm_playback_state);
        let mut snap = snapshot_with(mob_at(MATE_ID, 1.0), vec![mate(SELF_ID), mate(MATE_ID)]);
        snap.status_icons = vec![EFFECT_FISHING_IMAGERY];
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot = snap;
        app.update();

        let state = *app.world().resource::<BgmPlaybackState>();
        assert!(state.fishing);

        let mut slots = BgmSlots::default();
        slots.tracks[ZONE_DAY_SLOT as usize] = Some(101);
        slots.tracks[BATTLE_PARTY_SLOT as usize] = Some(99);
        slots.tracks[FISHING_SLOT as usize] = Some(88);
        assert_eq!(
            resolve_audible_slot(&slots, &state),
            Some((FISHING_SLOT, 88)),
            "retail reaches play_index 7 before the branch that can pick a battle track"
        );
    }

    #[test]
    fn night_prefers_zone_night_over_zone_day() {
        let mut slots = BgmSlots::default();
        slots.tracks[0] = Some(101);
        slots.tracks[1] = Some(102);
        let day = BgmPlaybackState::default();
        let night = BgmPlaybackState {
            is_night: true,
            ..Default::default()
        };
        assert_eq!(resolve_audible_slot(&slots, &day), Some((0, 101)));
        assert_eq!(resolve_audible_slot(&slots, &night), Some((1, 102)));
    }

    #[test]
    fn drain_folds_music_events_into_slots() {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<BgmSlots>()
            .add_systems(Update, drain_music_events_system);

        {
            let mut events = app.world_mut().resource_mut::<EventLog>();
            events.push(ViewerEvent::MusicChanged {
                slot: 2,
                track_id: 99,
            });
            events.push(ViewerEvent::MusicVolumeChanged {
                slot: 2,
                volume: 64,
            });
        }
        app.update();

        let slots = app.world().resource::<BgmSlots>();
        assert_eq!(slots.tracks[2], Some(99));
        assert!((slots.slot_gain[2] - 64.0 / 127.0).abs() < 1e-6);
    }

    #[test]
    fn a_cutscene_duck_is_undone_when_the_session_ends() {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<BgmSlots>()
            .add_systems(Update, drain_music_events_system);

        {
            let mut events = app.world_mut().resource_mut::<EventLog>();
            events.push(ViewerEvent::CutsceneStarted { event_id: 599 });
            events.push(ViewerEvent::MusicVolumeChanged { slot: 0, volume: 0 });
        }
        app.update();
        assert_eq!(app.world().resource::<BgmSlots>().slot_gain[0], 0.0);

        {
            let mut events = app.world_mut().resource_mut::<EventLog>();
            events.push(ViewerEvent::CutsceneEnded);
        }
        app.update();
        assert_eq!(
            app.world().resource::<BgmSlots>().slot_gain,
            [UNITY_SLOT_GAIN; SLOT_COUNT]
        );
    }

    #[test]
    fn zone_change_clears_stale_music_slots() {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<BgmSlots>()
            .add_systems(Update, drain_music_events_system);

        {
            let mut events = app.world_mut().resource_mut::<EventLog>();
            events.push(ViewerEvent::MusicChanged {
                slot: 5,
                track_id: 204,
            });
        }
        app.update();
        assert_eq!(app.world().resource::<BgmSlots>().tracks[5], Some(204));

        {
            let mut events = app.world_mut().resource_mut::<EventLog>();
            events.push(ViewerEvent::ZoneChanged {
                from: Some(1),
                to: 241,
            });
            events.push(ViewerEvent::MusicChanged {
                slot: 0,
                track_id: 151,
            });
        }
        app.update();

        let slots = app.world().resource::<BgmSlots>();
        assert_eq!(
            slots.tracks[5], None,
            "stale Dead-slot music must clear on a zone change so it can't outlive the homepoint warp"
        );
        assert_eq!(
            slots.tracks[0],
            Some(151),
            "the new zone's MusicNum (which follows ZoneChanged in the queue) must repopulate"
        );
    }

    #[test]
    fn drain_cursor_survives_event_log_front_popping() {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<BgmSlots>()
            .add_systems(Update, drain_music_events_system);

        {
            let mut events = app.world_mut().resource_mut::<EventLog>();
            events.push(ViewerEvent::MusicChanged {
                slot: 0,
                track_id: 10,
            });
        }
        app.update();
        assert_eq!(app.world().resource::<BgmSlots>().tracks[0], Some(10));

        {
            let mut events = app.world_mut().resource_mut::<EventLog>();
            events.recent.pop_front();
            events.push(ViewerEvent::MusicChanged {
                slot: 1,
                track_id: 20,
            });
        }
        app.update();

        assert_eq!(
            app.world().resource::<BgmSlots>().tracks[1],
            Some(20),
            "a positional cursor would skip this; the pushed_total cursor must still see it"
        );
    }

    #[test]
    fn system_sfx_fires_only_for_mapped_events() {
        let mut app = App::new();
        let table = SystemSfxTable {
            zone_changed: Some(7001),
            low_hp: Some(7002),
            engaged_by: Some(7003),
            ..Default::default()
        };

        app.add_message::<SfxEvent>()
            .init_resource::<EventLog>()
            .insert_resource(table)
            .init_resource::<SystemSfxCursor>()
            .add_systems(Update, fire_system_sfx_events);

        let mut events = app.world_mut().resource_mut::<EventLog>();
        events.push(ViewerEvent::ZoneChanged {
            from: None,
            to: 100,
        });
        events.push(ViewerEvent::LowHp { pct: 15 });

        events.push(ViewerEvent::Reconnected { downtime_ms: 500 });
        events.push(ViewerEvent::EngagedBy { entity_id: 42 });

        app.update();

        let mut sfx_messages: Vec<u32> = Vec::new();
        let world = app.world_mut();
        let mut reg = bevy::ecs::system::SystemState::<MessageReader<SfxEvent>>::new(world);
        let mut reader = reg
            .get_mut(world)
            .expect("SfxEvent MessageReader param valid");
        for ev in reader.read() {
            sfx_messages.push(ev.se_id);
        }
        assert_eq!(
            sfx_messages.len(),
            3,
            "expected 3 mapped events; Reconnected is unmapped and should stay silent"
        );
        assert_eq!(sfx_messages[0], 7001);
        assert_eq!(sfx_messages[1], 7002);
        assert_eq!(sfx_messages[2], 7003);
    }

    /// Once the capped event ring is full its length stops growing; an event pushed after
    /// that must still fire its sound.
    #[test]
    fn system_sfx_fires_for_events_after_the_ring_fills() {
        let mut app = App::new();
        app.add_message::<SfxEvent>()
            .init_resource::<EventLog>()
            .insert_resource(SystemSfxTable {
                zone_changed: Some(7001),
                ..Default::default()
            })
            .init_resource::<SystemSfxCursor>()
            .add_systems(Update, fire_system_sfx_events);
        for _ in 0..crate::snapshot::EVENT_LOG_CAP {
            app.world_mut()
                .resource_mut::<EventLog>()
                .push(ViewerEvent::Reconnected { downtime_ms: 0 });
        }
        app.update();
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::ZoneChanged {
                from: Some(100),
                to: 248,
            });
        app.update();

        let world = app.world_mut();
        let mut reg = bevy::ecs::system::SystemState::<MessageReader<SfxEvent>>::new(world);
        let mut reader = reg
            .get_mut(world)
            .expect("SfxEvent MessageReader param valid");
        let fired: Vec<u32> = reader.read().map(|ev| ev.se_id).collect();
        assert_eq!(fired, vec![7001]);
    }

    #[test]
    fn system_sfx_default_table_is_all_silent() {
        let table = SystemSfxTable::default();
        assert!(table.zone_changed.is_none());
        assert!(table.low_hp.is_none());
        assert!(table.engaged_by.is_none());
        assert!(table.engage_self.is_none());
        assert!(table.swing_tick.is_none());
        assert!(table.level_up.is_empty());
        assert!(table.skill_level_up.is_none());
    }

    fn step_combat_latches(
        state: &mut CombatSfxState,
        engaged_now: bool,
        battle_count: usize,
    ) -> (bool, bool) {
        let fire_engage = engaged_now && !state.prev_engaged;
        state.prev_engaged = engaged_now;
        let fire_swing = battle_count > state.prev_battle_count;
        state.prev_battle_count = battle_count;
        (fire_engage, fire_swing)
    }

    #[test]
    fn bgm_mute_resolves_to_silence_regardless_of_slot_state() {
        let mut slots = BgmSlots::default();
        slots.tracks[0] = Some(101);
        let state = BgmPlaybackState::default();

        let mute = AudioMuteState::default();
        let resolved = if mute.bgm {
            None
        } else {
            resolve_audible_slot(&slots, &state)
        };
        assert_eq!(resolved, Some((0, 101)));

        let mute = AudioMuteState {
            bgm: true,
            sfx: false,
            ..Default::default()
        };
        let resolved = if mute.bgm {
            None
        } else {
            resolve_audible_slot(&slots, &state)
        };
        assert_eq!(resolved, None);
    }

    #[test]
    fn combat_sfx_engage_latches_once_per_zero_to_engaged_transition() {
        let mut s = CombatSfxState::default();

        assert_eq!(step_combat_latches(&mut s, false, 0), (false, false));

        assert_eq!(step_combat_latches(&mut s, true, 0), (true, false));

        assert_eq!(step_combat_latches(&mut s, true, 0), (false, false));

        assert_eq!(step_combat_latches(&mut s, false, 0), (false, false));

        assert_eq!(step_combat_latches(&mut s, true, 0), (true, false));
    }

    #[test]
    fn combat_sfx_swing_tick_fires_only_on_battle_chat_growth() {
        let mut s = CombatSfxState::default();

        assert_eq!(step_combat_latches(&mut s, false, 0), (false, false));

        assert_eq!(step_combat_latches(&mut s, false, 1), (false, true));

        assert_eq!(step_combat_latches(&mut s, false, 1), (false, false));

        assert_eq!(step_combat_latches(&mut s, false, 4), (false, true));

        assert_eq!(step_combat_latches(&mut s, false, 2), (false, false));
    }

    #[test]
    fn sfx_debug_line_reports_distance_only_for_world_emitters() {
        let listener = Vec3::new(100.0, -8.0, -250.0);
        let world = SfxEvent::at(42, listener + Vec3::X * 12.0);
        let line = sfx_debug_line(&world, Some(listener), sfx_falloff(&world, Some(listener)));
        assert!(line.contains("#42"), "{line}");
        assert!(line.contains("12y"), "{line}");
        assert!(line.contains("vol 0.60"), "{line}");

        let ui = SfxEvent::new(42);
        assert_eq!(
            sfx_debug_line(&ui, Some(listener), sfx_falloff(&ui, Some(listener))),
            "✦ SFX #42"
        );
    }

    #[test]
    fn sfx_is_dry_inside_the_near_field_and_silent_past_the_cutoff() {
        let listener = Vec3::new(100.0, -8.0, -250.0);

        assert_eq!(sfx_attenuation(listener, listener), 1.0);
        assert_eq!(
            sfx_attenuation(listener, listener + Vec3::X * SFX_DRY_RADIUS_YALMS),
            1.0,
            "a melee exchange must mix dry rather than wobble as the two actors shuffle"
        );
        assert_eq!(
            sfx_attenuation(listener, listener + Vec3::Z * SFX_CUTOFF_YALMS),
            0.0,
            "the cull must reach exactly zero at the cutoff so it cannot click"
        );
        assert_eq!(
            sfx_attenuation(listener, listener + Vec3::Z * (SFX_CUTOFF_YALMS * 10.0)),
            0.0
        );
    }

    #[test]
    fn sfx_attenuation_falls_monotonically_across_the_rolloff() {
        let listener = Vec3::ZERO;
        let steps = 64;
        let mut prev = 1.0_f32;
        for i in 0..=steps {
            let d = SFX_DRY_RADIUS_YALMS
                + (SFX_CUTOFF_YALMS - SFX_DRY_RADIUS_YALMS) * (i as f32 / steps as f32);
            let gain = sfx_attenuation(listener, Vec3::X * d);
            assert!(gain <= prev, "gain rose from {prev} to {gain} at {d} yalms");
            assert!((0.0..=1.0).contains(&gain), "gain {gain} out of range");
            prev = gain;
        }
        assert_eq!(prev, 0.0);
    }

    #[test]
    fn a_2d_cue_keeps_its_caller_volume_and_a_far_emitter_is_culled() {
        let listener = Vec3::new(-40.0, 3.0, 12.0);

        let ui = SfxEvent::new(7001);
        assert_eq!(ui.emitter, None);
        assert_eq!(
            sfx_falloff(&ui, Some(listener)),
            1.0,
            "UI/system cues must keep their exact 2D mix"
        );
        assert_eq!(sfx_falloff(&ui, None), 1.0);

        let near = SfxEvent::at(7001, listener + Vec3::X);
        assert_eq!(sfx_falloff(&near, Some(listener)), 1.0);

        let far = SfxEvent::at(7001, listener + Vec3::X * SFX_CUTOFF_YALMS);
        assert_eq!(
            sfx_falloff(&far, Some(listener)),
            0.0,
            "a swing past the cutoff must be culled, not mixed at full volume"
        );

        let mid = SfxEvent::at(7001, listener + Vec3::X * SFX_DRY_RADIUS_YALMS * 1.5);
        let mid_volume = sfx_falloff(&mid, Some(listener));
        assert!(
            mid_volume > 0.0 && mid_volume < 1.0,
            "mid-range emitter mixed at {mid_volume}"
        );
    }

    #[test]
    fn the_player_outranks_the_camera_for_unauthored_cues_only() {
        let player = Vec3::new(100.0, -8.0, -250.0);
        let camera = player - Vec3::Z * crate::view_camera::CHASE_DIST_MAX;
        let ear = ear_looking_at(camera, player);
        let both = SfxListeners {
            player: Some(player),
            camera: Some(ear),
        };
        let unauthored = SfxEvent::at(7001, player);
        let authored = SfxEvent::at_ranged(7001, player, 3.0, 30.0, ATTACHED_VERTICAL_WEIGHT);

        assert_eq!(both.distance_origin(&unauthored), Some(player));
        assert!(both.distance_origin(&authored).unwrap().distance(camera) < 1e-4);
        let player_only = SfxListeners {
            player: Some(player),
            camera: None,
        };
        assert_eq!(player_only.distance_origin(&authored), Some(player));
        assert_eq!(SfxListeners::default().distance_origin(&authored), None);

        // A mob just inside LSB's streaming radius, straight in front of the player and plainly
        // on screen. Measured from the fully pulled-back camera it is past the cutoff.
        let mob = player + Vec3::Z * (SFX_CUTOFF_YALMS - 1.0);
        let swing = SfxEvent::at(7001, mob);
        assert!(
            sfx_falloff(&swing, both.distance_origin(&swing)) > 0.0,
            "an on-screen mob's swing must not be silenced by how far the camera is pulled back"
        );
        assert_eq!(sfx_falloff(&swing, Some(camera)), 0.0);
    }

    fn ear_looking_at(eye: Vec3, target: Vec3) -> SfxCameraEar {
        let xf = Transform::from_translation(eye).looking_at(target, Vec3::Y);
        SfxCameraEar::new(&GlobalTransform::from(xf), None)
    }

    #[test]
    fn a_self_sited_level_up_cue_mixes_centred_at_the_reference_level() {
        let player = Vec3::new(4.0, 0.0, 9.0);
        let listeners = SfxListeners {
            player: Some(player),
            camera: Some(ear_looking_at(
                player - Vec3::Z * 2.5 + Vec3::Y * 0.5,
                player,
            )),
        };
        let cue = SfxEvent::at_ranged(12094, player, 0.0, 0.0, ATTACHED_VERTICAL_WEIGHT);
        let mix = sfx_mix(&cue, &listeners, 1.0);
        assert_eq!((mix.index, mix.pan), (127, se_mixer::CENTRE_PAN));
        assert_eq!(se_mixer::level_hundredths(mix.index, mix.pan), -298);
        assert_eq!(mix.ear_gains(), None);
        // The Sound Effects Volume indexes the curve; it is not a linear gain.
        let lowered = sfx_mix(&cue, &listeners, 0.63);
        assert_eq!(lowered.index, 80);
        assert_eq!(sfx_mix(&cue, &listeners, 0.0).amplitude, 0.0);
    }

    #[test]
    fn the_pan_scales_by_the_default_focal_length() {
        let ear = ear_looking_at(Vec3::ZERO, -Vec3::Z);
        let pan = |x: f32, z: f32| ear.place(Vec3::new(x, 0.0, z)).1;
        assert_eq!(pan(1.0, -10.0), 68);
        assert_eq!(pan(-0.1, -10.0), 63);
        assert_eq!(pan(-1.0, -2.0), 42);
        assert_eq!(pan(10.0, -1.0), 127);
        assert_eq!(pan(-10.0, -1.0), 0);
        // A source at the right edge of a 16:9 frame does not pan fully.
        let edge = 16.0 / 9.0 * 192.0 / 350.0;
        assert_eq!(pan(edge * 10.0, -10.0), 106);
        assert_eq!(ear.place(Vec3::new(0.05, 0.0, 0.0)).1, se_mixer::CENTRE_PAN);
    }

    /// The pan follows the live lens, so a paired pan check must match the focal length.
    /// The geometry is the w22 mirror pairing in
    /// docs/level-up-presentation-reference-observations-20261207.md. The chase eye is 4
    /// behind and 1.5 above an anchor 1.14 over the feet. The other character's waist is 2.479
    /// to the side.
    #[test]
    fn the_observer_pan_follows_the_live_focal_length() {
        let anchor = Vec3::new(0.0, 1.14, 0.0);
        let eye = anchor + Vec3::new(-4.0, 1.5, 0.0);
        let xf =
            GlobalTransform::from(Transform::from_translation(eye).looking_at(anchor, Vec3::Y));
        let pan = |focal: f32, side: f32| {
            let lens = Projection::Perspective(PerspectiveProjection {
                fov: 2.0 * (192.0 / focal).atan(),
                ..default()
            });
            SfxCameraEar::new(&xf, Some(&lens))
                .place(Vec3::new(0.0, 1.05, side))
                .1
        };
        // The reference pans fit a focal near 395: byte 92 on one side, 35 on the mirror side.
        assert_eq!(pan(395.0, 2.479), 92);
        assert_eq!(pan(395.0, -2.479), 35);
        // A shorter focal (wider view) pans less.
        assert!(pan(350.0, -2.479) > 35);
        assert!(pan(192.0 / 30f32.to_radians().tan(), -2.479) > pan(350.0, -2.479));
        assert_eq!(se_mixer::level_hundredths(118, 92), -242);
        assert_eq!(se_mixer::level_hundredths(118, 39), -262);
    }

    #[test]
    fn a_world_cue_pans_toward_its_side_and_drops_behind_the_camera() {
        let eye = Vec3::ZERO;
        let ear = ear_looking_at(eye, -Vec3::Z);
        let listeners = SfxListeners {
            player: None,
            camera: Some(ear),
        };
        let right = sfx_mix(
            &SfxEvent::at_ranged(1, Vec3::new(2.0, 0.0, -2.0), 3.0, 30.0, 1.0),
            &listeners,
            1.0,
        );
        assert!(right.pan > se_mixer::CENTRE_PAN, "pan byte {}", right.pan);
        let [left_gain, right_gain] = right.ear_gains().unwrap();
        assert!(left_gain < right_gain);

        let behind = sfx_mix(
            &SfxEvent::at_ranged(1, Vec3::new(0.0, 0.0, 2.0), 3.0, 30.0, 1.0),
            &listeners,
            1.0,
        );
        assert_eq!(behind.index, 82);
        assert_eq!(behind.pan, se_mixer::CENTRE_PAN);
        assert_eq!(sfx_mix(&SfxEvent::new(1), &listeners, 1.0).index, 127);
    }

    #[test]
    fn a_panned_mono_cue_plays_as_stereo_with_its_ear_gains() {
        let pcm = PcmAudio {
            samples: vec![1.0f32, 0.5].into(),
            sample_rate: 22050,
            channels: 1,
            loop_start_sample: None,
            loop_count: None,
            ear_gains: None,
        }
        .panned([0.25, 1.0]);
        let source = pcm.decoder();
        assert_eq!(source.channels().get(), 2);
        assert_eq!(source.current_span_len(), Some(4));
        assert_eq!(source.collect::<Vec<_>>(), vec![0.25, 1.0, 0.125, 0.5]);

        let stereo = PcmAudio {
            channels: 2,
            ..pcm.clone()
        };
        let source = stereo.decoder();
        assert_eq!(source.channels().get(), 2);
        assert_eq!(source.collect::<Vec<_>>(), vec![0.25, 0.5]);
    }

    fn spawned_sfx_volumes(app: &mut App) -> Vec<f32> {
        let world = app.world_mut();
        let mut q = world.query::<(&AudioPlayer<PcmAudio>, &PlaybackSettings)>();
        q.iter(world)
            .map(|(_, settings)| settings.volume.to_linear())
            .collect()
    }

    // The bead's headline failure: a distant mob's swing reached the mixer at full volume.
    // The camera sits a full pullback behind the player, so this also pins that the cull is
    // measured from the player — from the camera the near emitter would itself be culled.
    #[test]
    fn play_sfx_culls_a_distant_emitter_with_real_install() {
        const REAL_SE_ID: u32 = 1;

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let install = root.root().to_path_buf();

        let mut app = App::new();
        app.add_plugins(bevy::MinimalPlugins);
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<PcmAudio>();
        app.add_message::<SfxEvent>()
            .add_message::<crate::snapshot::ToastEvent>()
            .insert_resource(BgmSlots {
                install_root: Some(install),
                ..Default::default()
            })
            .init_resource::<AudioMuteState>()
            .init_resource::<SfxCache>()
            .add_systems(Update, play_sfx_system);

        let player = Vec3::new(12.0, 1.0, -30.0);
        let camera = player - Vec3::Z * crate::view_camera::CHASE_DIST_MAX;
        app.world_mut().spawn((
            crate::components::IsSelf,
            Transform::from_translation(player),
        ));
        app.world_mut().spawn((
            crate::view_camera::OperatorCamera,
            Transform::from_translation(camera),
            GlobalTransform::from_translation(camera),
        ));

        // Dead ahead of the player, inside the streaming radius but past it from the camera.
        let near = player + Vec3::Z * (SFX_CUTOFF_YALMS - crate::view_camera::CHASE_DIST_MAX);
        app.world_mut()
            .write_message(SfxEvent::at(REAL_SE_ID, near));
        app.world_mut().write_message(SfxEvent::at(
            REAL_SE_ID,
            player + Vec3::Z * SFX_CUTOFF_YALMS,
        ));
        app.update();

        let volumes = spawned_sfx_volumes(&mut app);
        assert_eq!(
            volumes.len(),
            1,
            "exactly the on-screen emitter may reach the mixer, got {volumes:?}"
        );
        assert!(
            volumes[0] > 0.0 && volumes[0] < 1.0,
            "the surviving emitter is mid-rolloff from the player, got {volumes:?}"
        );
    }

    // research/XIClient/src/XIClient/source/Resource/Derived/CYySepRes.cpp CYySepRes::Calc3D — full inside `near`,
    // linear to silence at `far`, hard cull past it.
    #[test]
    fn calc3d_ramps_linearly_between_near_and_far() {
        let listener = Vec3::new(10.0, 4.0, -3.0);
        let at = |d: f32| {
            sfx_attenuation_calc3d(
                listener,
                listener + Vec3::X * d,
                3.0,
                30.0,
                UNATTACHED_VERTICAL_WEIGHT,
            )
        };
        assert_eq!(at(0.0), 1.0);
        assert_eq!(at(3.0), 1.0);
        assert!((at(16.5) - 0.5).abs() < 1e-6, "midpoint: {}", at(16.5));
        assert_eq!(at(30.0), 0.0);
        assert_eq!(at(30.1), 0.0);
        assert_eq!(at(1000.0), 0.0);

        let mut prev = 1.0;
        for i in 0..=64 {
            let g = at(3.0 + 27.0 * (i as f32 / 64.0));
            assert!(g <= prev + 1e-6, "gain rose from {prev} to {g}");
            assert!((0.0..=1.0).contains(&g));
            prev = g;
        }
    }

    // CYySepRes.cpp CYySepRes::Calc3D substitutes the class defaults for a DAT-authored 0, which 591 of
    // the 5,895 shipped sound generators rely on.
    #[test]
    fn calc3d_substitutes_the_class_defaults_for_a_zero_range() {
        let l = Vec3::ZERO;
        let zeroed =
            |d: f32| sfx_attenuation_calc3d(l, Vec3::X * d, 0.0, 0.0, UNATTACHED_VERTICAL_WEIGHT);
        let explicit = |d: f32| {
            sfx_attenuation_calc3d(
                l,
                Vec3::X * d,
                SOUND_NEAR_DEFAULT,
                SOUND_FAR_DEFAULT,
                UNATTACHED_VERTICAL_WEIGHT,
            )
        };
        for d in [0.0, 2.0, 3.0, 12.0, 29.0, 30.0, 45.0] {
            assert_eq!(zeroed(d), explicit(d), "{d} yalms");
        }
    }

    // 25 shipped generators author near > far (file 101's `naki`/`se01`/`se02` at far 30 /
    // near 50). The ordering makes everything inside far full volume and everything past it
    // silent, which is what retail's `v10 <= a5` / `v10 > a4` nesting does.
    #[test]
    fn calc3d_handles_a_near_wider_than_far() {
        let l = Vec3::ZERO;
        let at =
            |d: f32| sfx_attenuation_calc3d(l, Vec3::X * d, 50.0, 30.0, UNATTACHED_VERTICAL_WEIGHT);
        assert_eq!(at(0.0), 1.0);
        assert_eq!(at(29.9), 1.0);
        assert_eq!(at(30.1), 0.0);
    }

    // CYyGenerator.cpp CYyGenerator::ElemGenerate marks an unattached elem, and Calc3D skips the 3x vertical
    // weight for exactly those. Zone-static emitters are unattached, so a cue 20 yalms
    // overhead is still audible where an actor-attached one would already be culled.
    #[test]
    fn calc3d_weights_height_only_for_attached_emitters() {
        let l = Vec3::ZERO;
        let overhead = Vec3::Y * 20.0;
        assert!(
            sfx_attenuation_calc3d(l, overhead, 3.0, 30.0, UNATTACHED_VERTICAL_WEIGHT) > 0.0,
            "an unattached emitter 20 yalms up is inside far"
        );
        assert_eq!(
            sfx_attenuation_calc3d(l, overhead, 3.0, 30.0, ATTACHED_VERTICAL_WEIGHT),
            0.0,
            "the same emitter attached measures 60 yalms and is culled"
        );
    }

    fn ambient_set(cues: &[(u32, u32)]) -> ffxi_dat::weather::WeatherSet {
        ffxi_dat::weather::WeatherSet {
            outdoor_ambient: cues
                .iter()
                .map(|&(time_minutes, se_id)| ffxi_dat::weather::AmbientCue {
                    time_minutes,
                    se_id,
                    loops: true,
                })
                .collect(),
            ..Default::default()
        }
    }

    fn bed_app(install: std::path::PathBuf) -> App {
        const DAY_BED: u32 = 1005;
        const NIGHT_BED: u32 = 1007;

        let mut app = App::new();
        app.add_plugins(bevy::MinimalPlugins);
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<PcmAudio>();

        let mut zone_weather = crate::weather::ZoneWeather::default();
        zone_weather.file_id = Some(ffxi_dat::file_ids::WEST_RONFAURE_ZONE_DAT);
        // West Ronfaure's four fair-weather containers all resolve to the same pair.
        for tag in [*b"suny", *b"clod", *b"mist", *b"fine"] {
            zone_weather
                .sets
                .by_type
                .insert(tag, ambient_set(&[(360, DAY_BED), (1080, NIGHT_BED)]));
        }

        app.insert_resource(zone_weather)
            .insert_resource(BgmSlots {
                install_root: Some(install),
                ..Default::default()
            })
            .init_resource::<AudioMuteState>()
            .init_resource::<SfxCache>()
            .init_resource::<ZoneAmbientBed>()
            .insert_resource(ZonePlaceCode {
                zone_file: Some(ffxi_dat::file_ids::WEST_RONFAURE_ZONE_DAT),
                place_code: Some(false),
            })
            .init_resource::<crate::weather_fx::CurrentWeather>()
            .init_resource::<crate::vana_time::VanaClock>()
            .add_systems(
                Update,
                (
                    crate::weather::sample_zone_weather,
                    zone_ambience::observe_zone_ambient_bed,
                )
                    .chain(),
            );
        app
    }

    // With the place code set, West Ronfaure's real `indo` bed plays at
    // day and at night; before the code is latched nothing plays.
    #[test]
    fn zone_ambient_bed_follows_the_place_code_into_the_indo_bed() {
        use kuluu_snapshot::Weather;
        const INDO_BED: u32 = 1056;

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let loc = root
            .resolve(ffxi_dat::file_ids::WEST_RONFAURE_ZONE_DAT)
            .unwrap();
        let bytes = std::fs::read(loc.path_under(&root)).unwrap();
        let mut app = bed_app(root.root().to_path_buf());
        app.world_mut()
            .resource_mut::<crate::weather::ZoneWeather>()
            .sets = ffxi_dat::weather::collect_zone_weather_sets(&bytes);

        app.insert_resource(ZonePlaceCode {
            zone_file: Some(ffxi_dat::file_ids::WEST_RONFAURE_ZONE_DAT),
            place_code: None,
        });
        assert_eq!(step_bed(&mut app, 14.4, Weather::Sunshine), None);

        app.insert_resource(ZonePlaceCode {
            zone_file: Some(ffxi_dat::file_ids::WEST_RONFAURE_ZONE_DAT),
            place_code: Some(true),
        });
        let day = step_bed(&mut app, 14.4, Weather::Sunshine).expect("day bed spawns");
        assert_eq!(
            app.world().resource::<ZoneAmbientBed>().playing,
            Some((Some(ffxi_dat::file_ids::WEST_RONFAURE_ZONE_DAT), INDO_BED))
        );
        assert_eq!(
            step_bed(&mut app, 22.8, Weather::Sunshine),
            Some(day),
            "the indo bed has one key, so night keeps the same loop"
        );

        app.insert_resource(ZonePlaceCode {
            zone_file: Some(ffxi_dat::file_ids::WEST_RONFAURE_ZONE_DAT),
            place_code: Some(false),
        });
        step_bed(&mut app, 22.8, Weather::Sunshine);
        assert_eq!(
            app.world().resource::<ZoneAmbientBed>().playing,
            Some((Some(ffxi_dat::file_ids::WEST_RONFAURE_ZONE_DAT), 1007)),
            "a clear code takes the outdoor night bed"
        );
    }

    #[test]
    fn omitting_zone_ambience_keeps_music_and_sound_effects() {
        fn build(omit_ambience: bool) -> App {
            let mut app = App::new();
            app.add_plugins(bevy::MinimalPlugins);
            app.add_plugins(bevy::asset::AssetPlugin::default());
            let group = AudioPlugins.build();
            if omit_ambience {
                app.add_plugins(group.disable::<ZoneAmbiencePlugin>());
            } else {
                app.add_plugins(group);
            }
            app
        }
        let full = build(false);
        assert!(full.world().contains_resource::<ZoneAmbientBed>());
        assert!(full.world().contains_resource::<ZonePlaceCode>());

        let without = build(true);
        assert!(!without.world().contains_resource::<ZoneAmbientBed>());
        assert!(!without.world().contains_resource::<ZonePlaceCode>());
        assert!(without.world().contains_resource::<BgmSlots>());
        assert!(without.world().contains_resource::<SfxCache>());
        assert!(without.is_plugin_added::<AudioPlugin>());
        assert!(without.is_plugin_added::<footstep::FootstepSoundPlugin>());
        assert!(without.is_plugin_added::<weapon_draw::WeaponDrawSoundPlugin>());
    }

    fn step_bed(app: &mut App, hour: f32, weather: kuluu_snapshot::Weather) -> Option<Entity> {
        app.insert_resource(crate::vana_time::VanaClock::anchored_at_hour(hour));
        app.insert_resource(crate::weather_fx::CurrentWeather(Some(weather)));
        app.update();
        app.world().resource::<ZoneAmbientBed>().entity
    }

    // The bead's headline failure, end to end: the bed must actually reach the mixer, swap
    // exactly once on the 06:00 boundary, and hold across both a same-bucket time step and a
    // weather change that resolves to the same se.
    #[test]
    fn zone_ambient_bed_plays_and_swaps_only_when_the_se_changes() {
        use kuluu_snapshot::Weather;
        const DAY_BED: u32 = 1005;
        const NIGHT_BED: u32 = 1007;

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let mut app = bed_app(root.root().to_path_buf());

        let night = step_bed(&mut app, 5.0, Weather::Clouds).expect("pre-dawn bed spawns");
        assert_eq!(
            app.world().resource::<ZoneAmbientBed>().playing,
            Some((Some(200), NIGHT_BED)),
            "no key is earlier than 05:00, so the trailing 18:00 bed carries over"
        );

        let day = step_bed(&mut app, 6.0, Weather::Clouds).expect("dawn bed spawns");
        assert_ne!(day, night, "crossing 06:00 must swap the bed");
        assert_eq!(
            app.world().resource::<ZoneAmbientBed>().playing,
            Some((Some(200), DAY_BED))
        );

        assert_eq!(
            step_bed(&mut app, 12.0, Weather::Clouds),
            Some(day),
            "the same time bucket must not restart the loop"
        );
        assert_eq!(
            step_bed(&mut app, 12.0, Weather::Fog),
            Some(day),
            "clod -> mist resolve to the same bed; the loop must not restart"
        );
    }

    // The regression pin for the loop point: the bed used to be re-added with
    // `with_loop(Some(0))`, which restarts an 18-second ambience from its cold intro every
    // pass instead of from the marked seam 1.3s in.
    #[test]
    fn zone_ambient_bed_honours_the_decoded_loop_point() {
        use kuluu_snapshot::Weather;
        // se001005: SPW loop_start block 3883 of 54,657, 2 channels.
        const DAY_BED_LOOP_FRAME: usize = 62112;
        const DAY_BED_CHANNELS: usize = 2;

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let mut app = bed_app(root.root().to_path_buf());
        let entity = step_bed(&mut app, 12.0, Weather::Clouds).expect("bed spawns");

        let handle = app
            .world()
            .get::<AudioPlayer<PcmAudio>>(entity)
            .expect("bed carries an AudioPlayer")
            .0
            .clone();
        let pcm = app
            .world()
            .resource::<Assets<PcmAudio>>()
            .get(&handle)
            .expect("bed asset");
        assert_eq!(
            pcm.loop_start_sample,
            Some(DAY_BED_LOOP_FRAME * DAY_BED_CHANNELS)
        );
    }

    // A bed and a one-shot of the same se id must not share a handle, or whichever loaded
    // first decides whether the other ever ends.
    #[test]
    fn sfx_cache_keys_the_loop_policy_with_the_se_id() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        const LOOPING_SE: u32 = 1005;

        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<PcmAudio>();
        let world = app.world_mut();
        let mut cache = SfxCache::default();
        let mut assets = world.resource_mut::<Assets<PcmAudio>>();

        let looped = cache
            .handle(root.root(), &mut assets, LOOPING_SE, true)
            .unwrap();
        let once = cache
            .handle(root.root(), &mut assets, LOOPING_SE, false)
            .unwrap();
        assert_ne!(looped, once);
        assert!(assets.get(&looped).unwrap().loop_start_sample.is_some());
        assert_eq!(assets.get(&once).unwrap().loop_start_sample, None);
    }

    #[test]
    fn bgm_pipeline_end_to_end_with_real_install() {
        const ZONE_DAY_TRACK: u16 = 101;

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };

        let mut app = App::new();

        app.add_plugins(bevy::MinimalPlugins);
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<PcmAudio>();

        let slots = BgmSlots {
            install_root: Some(root.root().to_path_buf()),
            ..Default::default()
        };
        app.insert_resource(slots)
            .init_resource::<EventLog>()
            .init_resource::<BgmPlaybackState>()
            .init_resource::<AudioMuteState>()
            .init_resource::<crate::snapshot::SceneState>()
            .add_message::<crate::snapshot::ToastEvent>()
            .add_systems(
                Update,
                (drain_music_events_system, apply_bgm_system).chain(),
            );

        let mut events = app.world_mut().resource_mut::<EventLog>();
        events.push(ViewerEvent::MusicChanged {
            slot: 0,
            track_id: ZONE_DAY_TRACK,
        });

        app.update();

        let slots_after = app.world().resource::<BgmSlots>();
        assert_eq!(slots_after.active, Some((0, ZONE_DAY_TRACK)));
        assert!(
            slots_after.active_entity.is_some(),
            "apply_bgm_system should have spawned an AudioPlayer entity"
        );
        let entity = slots_after.active_entity.unwrap();
        assert!(
            app.world().get::<AudioPlayer<PcmAudio>>(entity).is_some(),
            "the spawned entity should carry an AudioPlayer<PcmAudio> component"
        );
    }
}
