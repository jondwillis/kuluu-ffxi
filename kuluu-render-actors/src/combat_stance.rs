//! The `research/` and XIM citations in this file record history, not authority.
//! `docs/reference-citation-actors-camera-contracts.json` maps the audited ones to evidence or an open question.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::sync::{Arc, Mutex, OnceLock};

use bevy::prelude::*;
use ffxi_dat::anim::Mo2Animation;
use ffxi_dat::{walk, ChunkKind, DatRoot};

use kuluu_render_core::components::{CurrRenderPos, IsSelf, PathPosed, PrevRenderPos, WorldEntity};
pub use kuluu_render_core::rest_stance::{RestExit, RestKind, RestStance};
use kuluu_render_core::snapshot::SceneState;
use kuluu_snapshot::EntityKind;

use crate::npc_presentation_motion::filter_fraction;
#[cfg(not(target_arch = "wasm32"))]
use ffxi_dat::main_dll::BattleSkirtBlock;

#[cfg(not(target_arch = "wasm32"))]
use crate::leg_floor_fit::LegFloor;

#[cfg(not(target_arch = "wasm32"))]
/// The race's battle-motion DAT (engaged idle, run, the per-weapon-type stance
/// files that follow it): the FFXiMain.dll battle-animation table
/// (`MainDll::base_battle_animation_index`), else the shipped fallback when the
/// dll is unreadable.
#[cfg(not(target_arch = "wasm32"))]
pub fn motion_dat_for_race(dll: Option<&ffxi_dat::main_dll::MainDll>, race: u8) -> Option<u32> {
    dll.and_then(|dll| dll.base_battle_animation_index(race))
        .map(u32::from)
        .or_else(|| motion_dat_fallback(crate::dat_vos2::skeleton_file_id_fallback(race)?))
}

/// The battle-motion blocks one weapon pairing owns: `main` always, `off_hand` only with a weapon in
/// each hand, and one waist/cloth block for each weapon in hand while engaged.
/// research/xim poc/Model.kt PcModel.getMainBattleAnimationDirectory /
/// getSubBattleAnimationDirectory / getSkirtBattleAnimationResource: both count by the weapon's own
/// animation-type byte, and a dual wielder takes the main hand off [`motion_dat_for_race`] onto the
/// dual-wield main-hand block (`FFXiMain.dll retail-2026-09` RVA 0xD2E30 indexes the three tables by kind,
/// RVA 0xD1970 loads kinds 1 and 2 for a dual wielder where RVA 0xD16C0 loads kind 0 alone).
///
/// The skirt blocks author new members of the body's families rather than extending them - the waist/cloth files
/// carry `btl2` (with at02/at12/at22, or al02/al12/al22 for the off hand) where the race-wide file 9672 carries
/// btl0/btl1 only - so only their waist-slot clips join the pool, where the lowest slot keying a bone owns it.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BattleMotionBlocks {
    pub main: u32,
    pub off_hand: Option<u32>,
    pub skirt_battle: Option<u32>,
    pub skirt_off_hand: Option<u32>,
}

#[cfg(not(target_arch = "wasm32"))]
impl BattleMotionBlocks {
    /// The main-hand block to load beside the race block, or `None` when there is none to add. A
    /// single weapon of class 0 plays from the race block, which is the race base plus 0. A dual
    /// wielder loads its dual-wield block plus the class for every class, 0 included: only a
    /// negative class names no file (`FFXiMain.dll retail-2026-09` RVA 0xD1A78..0xD1A81).
    pub fn weapon_main_file(
        blocks: Option<Self>,
        dual_wield: bool,
        race_base: u32,
        main_type: u8,
    ) -> Option<u32> {
        if main_type == ffxi_dat::cib::CIB_UNSET {
            return None;
        }
        match blocks {
            Some(blocks) if dual_wield => Some(blocks.main),
            _ if main_type == 0 => None,
            Some(blocks) => Some(blocks.main),
            None => Some(race_base + u32::from(main_type)),
        }
    }

    /// `None` for a race with no battle block at all, and for the parts of the law an unread
    /// FFXiMain.dll cannot answer (the dual-wield and skirt tables have no shipped fallback).
    /// `dual_wield` is the caller's call (retail reads it off the sub slot's model); the off-hand block
    /// then counts by the sub weapon's own byte, and an unset byte names none (`FFXiMain.dll
    /// retail-2026-09` RVA 0xD2E6A..0xD2E73 returns no file for a negative type).
    /// `body_waist` is the worn body's waist type, which picks the waist/cloth column.
    pub fn resolve(
        dll: Option<&ffxi_dat::main_dll::MainDll>,
        race: u8,
        main_type: u8,
        sub_type: Option<u8>,
        dual_wield: bool,
        body_waist: u8,
    ) -> Option<Self> {
        let base = motion_dat_for_race(dll, race)?;
        let none = ffxi_dat::cib::CIB_UNSET;
        let dual_wield = dll.is_some() && dual_wield;
        let main_base = match (dual_wield, dll) {
            (true, Some(dll)) => dll
                .base_dual_wield_main_hand_animation_index(race)
                .map(u32::from),
            _ => Some(base),
        }?;
        let off_hand = match (dual_wield, sub_type, dll) {
            (true, Some(sub_type), Some(dll)) if sub_type != none => dll
                .base_dual_wield_off_hand_animation_index(race)
                .map(|file| file as u32 + u32::from(sub_type)),
            _ => None,
        };
        let skirt = |block, weapon_type: u8| {
            dll.filter(|_| weapon_type != none)?
                .base_skirt_animation_index(race, block, body_waist)
                .map(|file| u32::from(file) + u32::from(weapon_type))
        };
        let (skirt_battle, skirt_off_hand) = if dual_wield {
            (
                skirt(BattleSkirtBlock::DualWieldMain, main_type),
                sub_type.and_then(|sub_type| skirt(BattleSkirtBlock::DualWieldOff, sub_type)),
            )
        } else {
            (skirt(BattleSkirtBlock::SingleWield, main_type), None)
        };
        let main_type = u32::from(main_type);
        Some(Self {
            main: main_base + main_type,
            off_hand,
            skirt_battle,
            skirt_off_hand,
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// [`motion_dat_for_race`] keyed on the race's skeleton file id, which is what
/// the animation caches below and the legacy VOS2 path carry instead of a race.
/// The dll's race-config table inverts the id to its race; a non-PC id (an NPC
/// model DAT) matches no row and, as before, has no battle DAT here.
#[cfg(not(target_arch = "wasm32"))]
pub fn motion_dat_for_skel(skel_file_id: u32) -> Option<u32> {
    if let Some(dll) = kuluu_render_core::dat_root::main_dll_from_env() {
        let race = crate::look_resolver::PC_LOOK_RACES
            .into_iter()
            .find(|&race| dll.base_race_config_index(race).map(u32::from) == Some(skel_file_id))?;
        return motion_dat_for_race(Some(&dll), race);
    }
    motion_dat_fallback(skel_file_id)
}

/// The browser viewer renders from relayed snapshots and never resolves an
/// install root, so there is no FFXiMain.dll to invert a skeleton id through.
#[cfg(target_arch = "wasm32")]
pub fn motion_dat_for_skel(skel_file_id: u32) -> Option<u32> {
    motion_dat_fallback(skel_file_id)
}

/// Skeleton -> battle-motion DAT as measured on KNOWN_CLIENTS horizonxi-2023 and
/// retail-2026-09 (identical); the fallback for an install whose FFXiMain.dll
/// cannot be read, pinned against the dll by
/// `kuluu-render/tests/install_conformance.rs`.
pub fn motion_dat_fallback(skel_file_id: u32) -> Option<u32> {
    match skel_file_id {
        7072 => Some(9672),
        10248 => Some(12848),
        13424 => Some(16024),
        16600 => Some(19200),
        19776 => Some(22376),
        23176 => Some(25776),
        26352 => Some(28952),
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
static BATTLE_IDLE_ANIMS: OnceLock<Mutex<HashMap<u32, Option<Arc<Mo2Animation>>>>> =
    OnceLock::new();

static RUN_ANIMS: OnceLock<Mutex<HashMap<u32, Option<Arc<Mo2Animation>>>>> = OnceLock::new();

static SIT_ANIMS: OnceLock<Mutex<HashMap<u32, Option<Arc<Mo2Animation>>>>> = OnceLock::new();
static HEAL_ANIMS: OnceLock<Mutex<HashMap<u32, Option<Arc<Mo2Animation>>>>> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
static COMBAT_RUN_ANIMS: OnceLock<Mutex<HashMap<u32, Option<Arc<Mo2Animation>>>>> = OnceLock::new();

static DIRECTIONAL_ANIMS: OnceLock<Mutex<HashMap<(u32, [u8; 3]), Option<Arc<Mo2Animation>>>>> =
    OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
const BATTLE_IDLE_PREFIX: &[u8; 3] = b"btl";

#[cfg(not(target_arch = "wasm32"))]
pub fn battle_idle_anim_for_skel(root: &DatRoot, skel_file_id: u32) -> Option<Arc<Mo2Animation>> {
    let motion_dat = motion_dat_for_skel(skel_file_id)?;
    let map = BATTLE_IDLE_ANIMS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().ok()?;
    if let Some(entry) = guard.get(&motion_dat) {
        return entry.clone();
    }
    let loaded = load_battle_idle(root, motion_dat).map(Arc::new);
    guard.insert(motion_dat, loaded.clone());
    loaded
}

#[cfg(not(target_arch = "wasm32"))]
fn load_battle_idle(root: &DatRoot, motion_dat_id: u32) -> Option<Mo2Animation> {
    load_anim_with_prefix(root, motion_dat_id, BATTLE_IDLE_PREFIX)
}

pub fn run_anim_for_skel(root: &DatRoot, skel_file_id: u32) -> Option<Arc<Mo2Animation>> {
    let map = RUN_ANIMS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().ok()?;
    if let Some(entry) = guard.get(&skel_file_id) {
        return entry.clone();
    }
    let loaded = load_anim_with_prefix(root, skel_file_id, b"run").map(Arc::new);
    guard.insert(skel_file_id, loaded.clone());
    loaded
}

#[cfg(not(target_arch = "wasm32"))]
pub fn combat_run_anim_for_skel(root: &DatRoot, skel_file_id: u32) -> Option<Arc<Mo2Animation>> {
    let motion_dat = motion_dat_for_skel(skel_file_id)?;
    let map = COMBAT_RUN_ANIMS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().ok()?;
    if let Some(entry) = guard.get(&motion_dat) {
        return entry.clone();
    }
    let loaded = load_anim_with_prefix(root, motion_dat, b"run").map(Arc::new);
    guard.insert(motion_dat, loaded.clone());
    loaded
}

pub fn sit_anim_for_skel(root: &DatRoot, skel_file_id: u32) -> Option<Arc<Mo2Animation>> {
    let map = SIT_ANIMS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().ok()?;
    if let Some(entry) = guard.get(&skel_file_id) {
        return entry.clone();
    }
    let loaded = load_anim_with_prefix(root, skel_file_id, b"sit").map(Arc::new);
    guard.insert(skel_file_id, loaded.clone());
    loaded
}

pub fn heal_anim_for_skel(root: &DatRoot, skel_file_id: u32) -> Option<Arc<Mo2Animation>> {
    let map = HEAL_ANIMS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().ok()?;
    if let Some(entry) = guard.get(&skel_file_id) {
        return entry.clone();
    }
    let loaded = load_anim_with_prefix(root, skel_file_id, b"hea").map(Arc::new);
    guard.insert(skel_file_id, loaded.clone());
    loaded
}

/// The rest pose that the server's status byte (s2c 0x037) asks of the own character.
pub fn server_rest_kind(server_status: u8) -> RestKind {
    use ffxi_proto::decode::animation;
    match server_status {
        animation::HEALING => RestKind::Heal,
        animation::SIT => RestKind::Sit,
        _ => RestKind::None,
    }
}

/// Poses the own character's rest from the server status, and from nothing else. The status is
/// the applied one ([`crate::self_battle_status`]), so a rest waits for a busy action. The reference
/// starts and ends a rest at the status update, with no pose at the send
/// (docs/play-clip-sequences-paired-implement-084c-w316-20261224.json). The answer can take
/// several seconds, so a pose drawn at the send plays its clips twice.
pub fn reconcile_self_rest_stance_system(
    state: Res<SceneState>,
    applied: Option<Res<crate::self_battle_status::SelfBattleStatus>>,
    mut rest: ResMut<RestStance>,
) {
    if !matches!(state.snapshot.stage, kuluu_snapshot::Stage::InZone) {
        return;
    }
    let status = applied
        .and_then(|applied| applied.status())
        .unwrap_or(state.snapshot.self_server_status);
    let kind = server_rest_kind(status);
    if kind == rest.kind {
        return;
    }
    if kind == RestKind::None {
        rest.begin_exit();
    } else {
        rest.kind = kind;
    }
}

#[derive(Resource, Default, Debug, Clone, Copy, Eq, PartialEq)]
pub struct WalkMode {
    pub walking: bool,
}

impl WalkMode {
    pub fn scale(self) -> f32 {
        if self.walking {
            kuluu_snapshot::speed::WALK_SPEED_SCALE
        } else {
            1.0
        }
    }
}

pub const WALK_RUN_BOUNDARY: f32 = 3.0;

#[inline]
pub fn infers_walk_gait(speed: f32) -> bool {
    speed > EntityMotion::MOVE_EXIT && speed < WALK_RUN_BOUNDARY
}

/// The player's motion state: what the movement owner asks for and what the facing system publishes.
pub struct SelfMotionStatePlugin;

impl Plugin for SelfMotionStatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SelfMoveIntent>()
            .init_resource::<SelfPublishedFacing>();
    }
}

/// The wire heading byte of the player's drawn facing, or `None` when the position update carries
/// the movement owner's heading. The body facing system is its one writer.
///
/// The reference's c2s 0x015 carries its filtered, rendered facing while the body follows its motion,
/// so a wall slide or a concave corner sends a heading that differs from the requested travel
/// (kuluu-next-0cy.38, San d'Oria Mog House, pin 4cb22de).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelfPublishedFacing(pub Option<u8>);

/// Explicit intent prevents reconciliation jitter from sustaining the self locomotion clip.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct SelfMoveIntent {
    pub moving: bool,
    pub forward: f32,
    pub strafe: f32,
    pub scripted_speed: Option<f32>,
    /// The camera was locked on for this moving tick, so the walker aimed the body at the target.
    pub locked: bool,
    /// Horizontal displacement this tick requested before terrain resolution, in Bevy X/Z axes.
    /// Zero when no travel was requested. Body facing uses it to tell wall ejection from travel.
    pub travel: Vec2,
    /// A partly deflected movement stick drives this tick, so the actor walks with the walk
    /// toggle off.
    pub light_stick: bool,
}

impl SelfMoveIntent {
    pub fn walking(&self, manual_walk: bool) -> bool {
        self.scripted_speed
            .map(infers_walk_gait)
            .unwrap_or(manual_walk || self.light_stick)
    }
}

pub fn directional_anim_for_skel(
    root: &DatRoot,
    skel_file_id: u32,
    prefix: &[u8; 3],
) -> Option<Arc<Mo2Animation>> {
    let map = DIRECTIONAL_ANIMS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().ok()?;
    let key = (skel_file_id, *prefix);
    if let Some(entry) = guard.get(&key) {
        return entry.clone();
    }
    let loaded = load_anim_with_prefix(root, skel_file_id, prefix).map(Arc::new);
    guard.insert(key, loaded.clone());
    loaded
}

pub fn load_anim_with_prefix(
    root: &DatRoot,
    file_id: u32,
    prefix: &[u8; 3],
) -> Option<Mo2Animation> {
    let loc = root.resolve(file_id).ok()?;
    let bytes = fs::read(loc.path_under(root)).ok()?;
    for chunk in walk(&bytes).filter_map(Result::ok) {
        if ChunkKind::from_u8(chunk.kind) != Some(ChunkKind::AnimMo2) {
            continue;
        }
        let name_prefix = &chunk.name[..3];
        if name_prefix.eq_ignore_ascii_case(prefix) {
            if let Ok(anim) = ffxi_dat::anim::parse_mo2(chunk.data, &chunk.name) {
                return Some(anim);
            }
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ClipId {
    Idle,
    BattleIdle,

    Run,

    CombatRun,

    Backpedal,

    StrafeLeft,
    StrafeRight,

    TurnInPlace,

    Walk,
}

#[derive(Clone, Copy, Debug)]
pub struct AnimationBlend {
    pub from_clip: ClipId,
    pub to_clip: ClipId,

    pub t: f32,

    pub duration: f32,
}

#[derive(Resource, Default)]
pub struct AnimationBlends {
    pub by_id: HashMap<u32, AnimationBlend>,
}

impl AnimationBlends {
    pub const DEFAULT_DURATION: f32 = 0.15;

    pub fn update(&mut self, id: u32, current: ClipId, dt: f32) {
        match self.by_id.get_mut(&id) {
            None => {
                self.by_id.insert(
                    id,
                    AnimationBlend {
                        from_clip: current,
                        to_clip: current,
                        t: 1.0,
                        duration: Self::DEFAULT_DURATION,
                    },
                );
            }
            Some(blend) => {
                if blend.to_clip != current {
                    blend.from_clip = blend.to_clip;
                    blend.to_clip = current;
                    blend.t = 0.0;
                    blend.duration = Self::DEFAULT_DURATION;
                } else if blend.t < 1.0 {
                    blend.t = (blend.t + dt / blend.duration.max(1e-4)).min(1.0);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MotionSample {
    pub last_pos: Vec3,

    pub speed: f32,

    pub forward_component: f32,

    pub strafe_component: f32,

    pub last_heading_rad: f32,

    pub heading_rate: f32,

    pub smooth_vx: f32,
    pub smooth_vz: f32,

    pub moving: bool,
}

#[derive(Resource, Default)]
pub struct EntityMotion {
    pub by_id: HashMap<u32, MotionSample>,
    pub presentations: crate::npc_presentation_motion::ActorMotionPresentations,
    steps: HashMap<u32, ActorStep>,
    player_travel: HashMap<u32, ffxi_actor::actor_state::Direction>,
}

/// An actor update that moves its actor farther than this counts as movement
/// (FFXiMain.dll 30261102_0, the actor update at VA 0x100A5BB8).
const ACTOR_STEP_YALMS: f32 = 0.02;

/// Host seconds without such a step before an actor reads as stopped: one and a half 30 Hz actor
/// updates, so a rendered frame that falls between two movement steps is not a stop.
const ACTOR_STEP_GAP_SECS: f32 = 1.5 / 30.0;

/// The travel the local player's swing takes (FFXiMain.dll 30261102_0, the attack routine name
/// resolver at VA 0x100D6940): standing unless the last reference update moved the player, else its
/// movement bucket, which is forward for a player that faces its travel. `previous` and `current`
/// are that update's two drawn positions, so a rendered frame with no update in it is not a stop.
fn own_swing_travel(
    intent: &SelfMoveIntent,
    previous: Vec3,
    current: Vec3,
) -> ffxi_actor::actor_state::Direction {
    use ffxi_actor::actor_state::{movement_direction, Direction};
    if !intent.moving || previous.distance(current) <= ACTOR_STEP_YALMS {
        return Direction::None;
    }
    match movement_direction(intent.forward, intent.strafe) {
        Direction::None => Direction::Forward,
        bucket => bucket,
    }
}

#[derive(Clone, Copy)]
struct ActorStep {
    anchor: Vec3,
    quiet_secs: f32,
    moved: bool,
}

/// KULUU_MOTION_LOG=1 gated probe for the remote locomotion model.
///
/// Measures, per entity: server-update spacing (seconds between 0x0E position
/// updates, research/XiPackets world/server/0x000E), jump distance and which
/// snap band `advance_prediction` took,
/// remaining chase distance when a packet lands, idle frames between packets,
/// moving-toggle rate on the transform-delta fallback path (the chase model's
/// entities toggle without hysteresis: reached target or not), and
/// heading-vs-travel-direction mismatch events. Emits one tracing::debug! line
/// per event on target "motion" plus a rolling summary every few seconds.
/// Observation only - no constant changes.
#[derive(Resource)]
pub struct MotionProbe {
    enabled: bool,
    per_id: HashMap<u32, ProbeEntity>,
    /// Every server-update spacing seen, for the global median/p90 in summaries.
    all_intervals: VecDeque<f32>,
    last_summary_at: f32,
}

#[derive(Default)]
struct ProbeEntity {
    kind_name: &'static str,
    updates: u64,
    normals: u64,
    stretches: u64,
    pops: u64,
    toggles: u64,
    mismatch_events: u64,
    in_mismatch: bool,
}

fn entity_kind_name(kind: EntityKind) -> &'static str {
    match kind {
        EntityKind::Mob => "Mob",
        EntityKind::Pc => "Pc",
        EntityKind::Pet => "Pet",
        EntityKind::Npc => "Npc",
        _ => "Other",
    }
}

impl MotionProbe {
    pub const SUMMARY_EVERY_SECS: f32 = 5.0;

    /// Travel direction this far from the heading counts as playing sideways.
    pub const MISMATCH_THRESHOLD_RAD: f32 = std::f32::consts::FRAC_PI_4;

    /// Below this dead-reckoned speed the travel direction is noise, not intent.
    const MIN_MEANINGFUL_SPEED_SQ: f32 = 0.01;

    /// OnExit(InGame) teardown, mirroring drain_entity_prediction / the entity_motion clear in
    /// despawn_ingame_entities: a long session's counters and interval history must not carry
    /// across the game boundary.
    pub fn drain(&mut self) {
        self.per_id.clear();
        self.all_intervals.clear();
    }

    /// Test-only: an enabled probe (init() reads KULUU_MOTION_LOG).
    #[cfg(test)]
    pub fn enabled_for_test() -> Self {
        let mut p = Self::init();
        p.enabled = true;
        p
    }

    pub fn init() -> Self {
        static ONCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let enabled = kuluu_render_core::env_flags::env_flag(&ONCE, "KULUU_MOTION_LOG");
        Self {
            enabled,
            per_id: HashMap::new(),
            all_intervals: VecDeque::new(),
            last_summary_at: 0.0,
        }
    }

    fn entry(&mut self, id: u32, kind: EntityKind) -> &mut ProbeEntity {
        self.per_id.entry(id).or_insert_with(|| ProbeEntity {
            kind_name: entity_kind_name(kind),
            ..Default::default()
        })
    }

    /// One server update was consumed by `advance_prediction` this frame. The
    /// printed ratio is jump/step, the band's defining quantity; a zero step
    /// (a stationary speed byte) prints unbounded rather than NaN.
    pub fn record_update(&mut self, id: u32, kind: EntityKind, u: UpdateOutcome) {
        if !self.enabled {
            return;
        }
        self.all_intervals.push_back(u.dt_server);
        if self.all_intervals.len() > 65_536 {
            self.all_intervals.pop_front();
        }
        let e = self.entry(id, kind);
        e.updates += 1;
        match u.band {
            SnapBand::Normal => e.normals += 1,
            SnapBand::Stretch => e.stretches += 1,
            SnapBand::Pop => e.pops += 1,
        }
        let jump = u.jump_sq.sqrt();
        let ratio = if u.step_yalms > 0.0 {
            jump / u.step_yalms
        } else {
            f32::INFINITY
        };
        tracing::debug!(
            target: "motion",
            "MOTION_UPD id={id:#x} kind={} band={} dt_srv={:.3}s jump={:.2}y step={:.2} ratio={:.2} speed_pkt={} speed_base={} idle_fr={} rem={:.2} seg={:.3}s ring_max={:.3}s",
            e.kind_name,
            match u.band {
                SnapBand::Normal => "Normal",
                SnapBand::Stretch => "Stretch",
                SnapBand::Pop => "Pop",
            },
            u.dt_server,
            jump,
            u.step_yalms,
            ratio,
            u.speed,
            u.speed_base,
            u.idle_frames,
            u.rem_dist,
            u.segment_duration,
            u.ring_max
        );
    }

    /// The MOVE_ENTER/MOVE_EXIT hysteresis flipped for this entity.
    pub fn record_toggle(&mut self, id: u32, kind: EntityKind, now_moving: bool, speed: f32) {
        if !self.enabled {
            return;
        }
        let e = self.entry(id, kind);
        e.toggles += 1;
        tracing::debug!(
            target: "motion",
            "MOTION_TGL id={id:#x} kind={} moving={} speed={:.2}",
            e.kind_name, now_moving, speed
        );
    }

    /// Rising-edge detector: one event per sideways episode, not per frame.
    /// worldAngle basis (see heading_forward): forward = (cos h, sin h) in Bevy
    /// space, so a travel vector (vx, vz) corresponds to the angle atan2(vz, vx).
    pub fn record_heading_mismatch(
        &mut self,
        id: u32,
        kind: EntityKind,
        heading_rad: f32,
        vel: Vec3,
    ) {
        if !self.enabled || vel.length_squared() < Self::MIN_MEANINGFUL_SPEED_SQ {
            return;
        }
        let travel = vel.z.atan2(vel.x);
        let mut diff = (heading_rad - travel).rem_euclid(std::f32::consts::TAU);
        if diff > std::f32::consts::PI {
            diff -= std::f32::consts::TAU;
        }
        let sideways = diff.abs() >= Self::MISMATCH_THRESHOLD_RAD;
        let e = self.entry(id, kind);
        if sideways && !e.in_mismatch {
            e.mismatch_events += 1;
            tracing::debug!(
                target: "motion",
                "MOTION_MIS id={id:#x} heading={:.0}deg travel={:.0}deg diff={:.0}deg speed={:.2}",
                heading_rad.to_degrees(),
                travel.to_degrees(),
                diff.abs().to_degrees(),
                vel.length()
            );
        }
        e.in_mismatch = sideways;
    }

    /// Rolling summary; called once per frame from predict_entities_system.
    pub fn maybe_summary(&mut self, now_secs: f32) {
        if !self.enabled || now_secs - self.last_summary_at < Self::SUMMARY_EVERY_SECS {
            return;
        }
        self.last_summary_at = now_secs;
        let (mut upd, mut norm, mut stretch, mut pop, mut tgl, mut mis) =
            (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
        for e in self.per_id.values() {
            upd += e.updates;
            norm += e.normals;
            stretch += e.stretches;
            pop += e.pops;
            tgl += e.toggles;
            mis += e.mismatch_events;
        }
        let (median, p90) = quantiles(&self.all_intervals);
        tracing::debug!(
            target: "motion",
            "MOTION_SUM t={:.1}s ents={} upd={} normal={} stretch={} pop={} tgl={} mis={} med_dt_srv={} p90_dt_srv={}",
            now_secs,
            self.per_id.len(),
            upd,
            norm,
            stretch,
            pop,
            tgl,
            mis,
            fmt_opt(median),
            fmt_opt(p90)
        );
    }
}

fn quantiles(samples: &VecDeque<f32>) -> (Option<f32>, Option<f32>) {
    if samples.is_empty() {
        return (None, None);
    }
    let mut v: Vec<f32> = samples.iter().copied().collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let pick = |q: f32| {
        let idx = (q * (v.len() - 1) as f32).round() as usize;
        Some(v[idx.min(v.len() - 1)])
    };
    (pick(0.5), pick(0.9))
}

fn fmt_opt(x: Option<f32>) -> String {
    match x {
        Some(v) => format!("{v:.3}s"),
        None => "-".to_string(),
    }
}

impl EntityMotion {
    pub fn is_moving(&self, id: u32) -> bool {
        self.by_id.get(&id).is_some_and(|s| s.moving)
    }

    pub fn sample(&self, id: u32) -> Option<MotionSample> {
        self.by_id.get(&id).copied()
    }

    /// Whether the actor's recent updates did not move it. An actor that has not been observed is
    /// not known to stand still.
    pub fn stood_still(&self, id: u32) -> bool {
        self.steps.get(&id).is_some_and(|step| !step.moved)
    }

    /// Whether the last actor update that the drawn steps show moved the actor. An actor that
    /// has not been observed has not moved.
    fn last_step_moved(&self, id: u32) -> bool {
        self.steps.get(&id).is_some_and(|step| step.moved)
    }

    /// The travel a player's swing takes, or `None` for an actor that is not a player. A relayed
    /// player swings standing even while it moves: its moving byte reads clear on those frames
    /// (docs/melee-swing-travel-pick-paired-implement-2d89-w188-20261229.json).
    pub fn player_swing_travel(&self, id: u32) -> Option<ffxi_actor::actor_state::Direction> {
        self.player_travel.get(&id).copied()
    }

    /// Reads one host frame of `dt` seconds of rendered displacement for every sampled actor.
    pub fn observe_steps(&mut self, dt: f32) {
        self.steps.retain(|id, _| self.by_id.contains_key(id));
        for (&id, sample) in &self.by_id {
            let step = self.steps.entry(id).or_insert(ActorStep {
                anchor: sample.last_pos,
                quiet_secs: 0.0,
                moved: false,
            });
            let moved = sample.last_pos.distance(step.anchor) > ACTOR_STEP_YALMS;
            step.quiet_secs += dt;
            if moved || step.quiet_secs >= ACTOR_STEP_GAP_SECS {
                *step = ActorStep {
                    anchor: sample.last_pos,
                    quiet_secs: 0.0,
                    moved,
                };
            }
        }
    }

    pub fn apply_move_hysteresis(prev_moving: bool, speed: f32) -> bool {
        if speed >= Self::MOVE_ENTER {
            true
        } else if speed <= Self::MOVE_EXIT {
            false
        } else {
            prev_moving
        }
    }

    pub const MOVE_THRESHOLD: f32 = 0.5;

    pub const MOVE_ENTER: f32 = 0.8;

    pub const MOVE_EXIT: f32 = 0.35;

    pub const TURN_THRESHOLD_RAD_PER_SEC: f32 = 0.5;
}

/// Ground speed in yalms per second above which one frame's step of a cutscene-moved actor is a
/// placement, not travel; the fastest event walk is far below it.
const EVENT_SNAP_YPS: f32 = 60.0;

/// Seconds that a cutscene-moved actor reads as moving after its last event step, unless an event
/// placement ends the walk. The reference holds wlk0 0.41 s past the last step of a 1.06 yalm/s
/// event walk (docs/cs955-player-and-move-speed-20261221.json).
pub const EVENT_WALK_TAIL_SECS: f32 = 0.4;

/// Seconds that a placed walk reads as moving after the placement when no walk step follows it.
/// The reference keeps the clip through the placement frame and ends a placed walk on the next
/// frame; a new scripted walk starts within two event steps of its placement.
const EVENT_PLACEMENT_HOLD_SECS: f32 = 0.1;

/// Smallest one-frame ground displacement of a cutscene-moved actor that counts as an event step.
/// The reference times the tail from the last position change, and an event walk's final step is
/// the remainder of its distance, often a few thousandths of a yalm. The floor sits well above f32
/// rounding at zone coordinates.
const EVENT_STEP_MIN_YALM: f32 = 1e-4;

pub fn track_entity_motion_system(
    time: Res<Time>,
    state: Res<SceneState>,
    prediction: Res<EntityPrediction>,
    cutscene: Option<Res<crate::cutscene_actor_state::CutsceneActorState>>,
    mut motion: ResMut<EntityMotion>,
    mut probe: ResMut<MotionProbe>,
    q: Query<(&WorldEntity, &Transform)>,
    intent: Option<Res<SelfMoveIntent>>,
    q_self: Query<(&WorldEntity, &PrevRenderPos, &CurrRenderPos), With<IsSelf>>,
    mut heading_by_id: Local<std::collections::HashMap<u32, u8>>,
    mut placements_seen: Local<std::collections::HashMap<u32, u32>>,
    mut last_event_step: Local<std::collections::HashMap<u32, f32>>,
) {
    let dt = time.delta_secs().max(1e-4);

    // Headings only change with a snapshot; rebuilding the map every frame was
    // pure per-frame churn in the crowd scene.
    if state.dirty {
        heading_by_id.clear();
        heading_by_id.extend(state.snapshot.entities.iter().map(|e| (e.id, e.heading)));
    }
    for (world, transform) in &q {
        if motion.presentations.for_world_id(world.id).is_some() {
            continue;
        }
        let pos = transform.translation;
        // A running cutscene moves the transform itself and the chase model stops tracking it, so
        // such an actor's speed and facing come from the transform.
        let cutscene_owned = cutscene.as_ref().is_some_and(|c| c.is_touched(world.id));

        // Entities the chase model owns get their motion sample from the chase state itself:
        // moving is "inside its arrival segment" (is_chasing), speed is the tween's constant
        // close-in rate (gap over remaining segment budget; 0 while holding on target), and the
        // direction components are where the target still is relative to the rendered heading.
        // No velocity smoothing or enter/exit hysteresis on this path (research/XiPackets
        // world/server/0x000E: walk toward the target, stop on arrival).
        if let Some(chase) = prediction.by_id.get(&world.id).filter(|_| !cutscene_owned) {
            let to_target = Vec3::new(chase.server_pos.x - pos.x, 0.0, chase.server_pos.z - pos.z);
            let chasing = chase.is_chasing();
            let heading_rad = chase.rendered_heading_rad;
            // worldAngle basis (see forward_from_rad): forward = (cos h, sin h) in Bevy space,
            // and the entity's right is its forward rotated +90 deg of heading (the self walker
            // in input.rs strafes with heading.wrapping_add(64)).
            let fwd = forward_from_rad(heading_rad);
            let right = Vec3::new(-fwd.z, 0.0, fwd.x);
            let prev = motion
                .by_id
                .get(&world.id)
                .copied()
                .unwrap_or(MotionSample {
                    last_pos: pos,
                    last_heading_rad: heading_rad,
                    ..Default::default()
                });
            let mut dh = heading_rad - prev.last_heading_rad;
            if dh > std::f32::consts::PI {
                dh -= std::f32::consts::TAU;
            } else if dh < -std::f32::consts::PI {
                dh += std::f32::consts::TAU;
            }
            let heading_rate = dh / dt;
            let velocity = if chasing {
                chase.chase_velocity(pos)
            } else {
                Vec3::ZERO
            };
            motion.by_id.insert(
                world.id,
                MotionSample {
                    last_pos: pos,
                    speed: velocity.length(),
                    forward_component: to_target.dot(fwd),
                    strafe_component: to_target.dot(right),
                    last_heading_rad: heading_rad,
                    heading_rate,
                    smooth_vx: velocity.x,
                    smooth_vz: velocity.z,
                    moving: chasing,
                },
            );
            continue;
        }

        let (heading_rad, fwd) = if cutscene_owned {
            let rad = -transform.rotation.to_euler(EulerRot::YXZ).0;
            (rad, forward_from_rad(rad))
        } else {
            let heading_u8 = heading_by_id.get(&world.id).copied().unwrap_or(0);
            (heading_to_rad(heading_u8), heading_forward(heading_u8))
        };
        let (fwd_x, fwd_z) = (fwd.x, fwd.z);

        let right_x = -fwd_z;
        let right_z = fwd_x;

        let prev = motion
            .by_id
            .get(&world.id)
            .copied()
            .unwrap_or(MotionSample {
                last_pos: pos,
                last_heading_rad: heading_rad,
                ..Default::default()
            });
        let mut dx = pos.x - prev.last_pos.x;
        let mut dz = pos.z - prev.last_pos.z;
        // An event placement snaps the actor; that step is not travel. The reference starts no
        // gait clip on a placement, the local player's included
        // (docs/cs955-player-and-move-speed-20261221.json).
        let placements = cutscene.as_ref().map_or(0, |c| c.placement_count(world.id));
        let placed = placements_seen.insert(world.id, placements).unwrap_or(0) != placements;
        if placed || (cutscene_owned && (dx * dx + dz * dz).sqrt() / dt > EVENT_SNAP_YPS) {
            dx = 0.0;
            dz = 0.0;
        }

        const VEL_TAU: f32 = 0.25;
        let alpha = 1.0 - (-dt / VEL_TAU).exp();
        let smooth_vx = prev.smooth_vx + alpha * (dx / dt - prev.smooth_vx);
        let smooth_vz = prev.smooth_vz + alpha * (dz / dt - prev.smooth_vz);
        // The drawn velocity of an event walk is already the filtered one.
        let walk = cutscene.as_ref().and_then(|c| c.walks().motion(world.id));
        let (smooth_vx, smooth_vz) = walk.map_or((smooth_vx, smooth_vz), |walk| {
            (walk.velocity.x, walk.velocity.z)
        });
        let speed = (smooth_vx * smooth_vx + smooth_vz * smooth_vz).sqrt();
        let forward_component = smooth_vx * fwd_x + smooth_vz * fwd_z;
        let strafe_component = smooth_vx * right_x + smooth_vz * right_z;

        let mut dh = heading_rad - prev.last_heading_rad;
        if dh > std::f32::consts::PI {
            dh -= std::f32::consts::TAU;
        } else if dh < -std::f32::consts::PI {
            dh += std::f32::consts::TAU;
        }
        let heading_rate = dh / dt;

        // An event walk sets the reference moving flag on its first step and holds the walk a
        // fixed time past its last step, so neither end follows the smoothed speed.
        // A placement ends a walk at once (docs/event36-player-clips-cause-implement-084c-w247-
        // 20261225.json placement_rule). A walk in progress moves to the place instead and keeps
        // the run clip through the placement frame; it holds only until the next scripted step
        // or the placement hold ends it (zone 261 event 36, 17846785 at 169.62 s).
        let now = time.elapsed_secs();
        if placed {
            if walk.is_some() && prev.moving {
                last_event_step.insert(world.id, now);
            } else {
                last_event_step.remove(&world.id);
            }
        }
        let moving = if cutscene_owned {
            let stepped = walk.map_or_else(
                || (dx * dx + dz * dz).sqrt() > EVENT_STEP_MIN_YALM,
                |walk| walk.stepped,
            );
            if stepped {
                last_event_step.insert(world.id, now);
            }
            let hold = if walk.is_some_and(|walk| walk.placed) {
                EVENT_PLACEMENT_HOLD_SECS
            } else {
                EVENT_WALK_TAIL_SECS
            };
            last_event_step
                .get(&world.id)
                .is_some_and(|step| now - step < hold)
        } else {
            EntityMotion::apply_move_hysteresis(prev.moving, speed)
        };
        if probe.enabled && moving != prev.moving {
            probe.record_toggle(world.id, world.kind, moving, speed);
        }
        motion.by_id.insert(
            world.id,
            MotionSample {
                last_pos: pos,
                speed,
                forward_component,
                strafe_component,
                last_heading_rad: heading_rad,
                heading_rate,
                smooth_vx,
                smooth_vz,
                moving,
            },
        );
    }
    motion.observe_steps(dt);
    motion.player_travel.clear();
    for (world, _) in &q {
        if world.kind == EntityKind::Pc {
            motion
                .player_travel
                .insert(world.id, ffxi_actor::actor_state::Direction::None);
        }
    }
    if let (Some(intent), Ok((world, previous, current))) = (intent, q_self.single()) {
        let travel = own_swing_travel(&intent, previous.0, current.0);
        motion.player_travel.insert(world.id, travel);
    }
}

/// Whether the last update of actor `id` moved it, as the clip pick of a hit reaction reads it
/// (docs/charts/combat-flinch-clip-family.md). `own_step` is the local player's two drawn
/// positions. A relayed player answers from its report position, which rests between reports
/// while the drawn point still closes on it. Every other actor answers from its drawn steps.
pub fn last_update_moved(
    id: u32,
    own_step: Option<(Vec3, Vec3)>,
    motion: Option<&EntityMotion>,
    prediction: Option<&EntityPrediction>,
) -> bool {
    if let Some((previous, current)) = own_step {
        return previous.distance(current) > ACTOR_STEP_YALMS;
    }
    prediction
        .and_then(|prediction| prediction.by_id.get(&id))
        .and_then(PredictSample::report_moving)
        .unwrap_or_else(|| motion.is_some_and(|motion| motion.last_step_moved(id)))
}

/// The frame rate the relayed-player motion was observed at
/// (`docs/remote-pc-motion-observations.json`).
const RELAY_BASIS_FPS: f32 = 30.0;

/// How long a relayed player's report position takes to reach a new report, in reference frames
/// of 1/[`RELAY_BASIS_FPS`] s. Kuluu counts them as time, so the trail does not change with the
/// frame rate.
const RELAY_RAMP_FRAMES: f32 = 4.0;

const RELAY_RAMP_SECS: f32 = RELAY_RAMP_FRAMES / RELAY_BASIS_FPS;

/// The age of a report after which the drawn point's goal is the report itself: the goal is one
/// reference frame behind the report position.
const RELAY_SETTLED_SECS: f32 = (RELAY_RAMP_FRAMES + 1.0) / RELAY_BASIS_FPS;

/// Fraction of a reference frame under which a frame time counts as on the frame boundary.
const RELAY_FRAME_EPSILON: f32 = 0.001;

/// A relayed player whose report lies farther than this from its report position is placed there and
/// keeps the idle clip. The reference walks 11.8 yalms and places 12.2
/// (docs/relayed-runner-clips-and-warp-paired-implement-084c-w776-20261226.json).
const RELAY_WARP_YALMS: f32 = 12.0;

/// The drawn player takes its report's place inside this distance, once the ramp has ended.
/// An engineering bound that lets the chase end; the observation does not give one.
const RELAY_ARRIVED_YALMS: f32 = 0.05;

/// Who advances an entity between POS updates, which decides the band's distance budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mover {
    /// Mobs, pets and NPCs: LSB walks them one StepTo step per AI tick.
    Server,

    /// Remote PCs relay their owner's positions, and are drawn by [`PredictSample::advance_relayed`].
    /// The received mount state selects the existing speed conversion for the stretch band.
    Client { mounted: bool },
}

/// Which snap band a POS update fell into (see `EntityPrediction::SNAP_*_RATIO`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapBand {
    /// jump <= 1.0 * step (+ the float-boundary epsilon): an ordinary tick; chase.
    Normal,

    /// 1.0*step < jump <= 2.0*step: plausible (path re-eval or a late tick); chase, no snap.
    Stretch,

    /// jump > 2.0 * step: pop rendered XZ onto the server. Distance-only: staleness is a timing
    /// event that resets the cadence ring in observe() instead of snapping; the position tweens.
    Pop,
}

/// What `advance_prediction` learned when it consumed a server update this
/// frame; read by the KULUU_MOTION_LOG probe in predict_entities_system.
#[derive(Clone, Copy, Debug)]
pub struct UpdateOutcome {
    /// Seconds since the previous server update for this entity (the LSB
    /// position-update cadence).
    pub dt_server: f32,

    /// Squared distance from the rendered position to the new server position.
    pub jump_sq: f32,

    /// The snap band this update fell into; Pop is the only band that snaps XZ onto the server.
    pub band: SnapBand,

    /// expected_step_yalms for this update's wire bytes: the LSB per-tick step distance the bands
    /// are measured against (the ratio jump/step is what the probe prints).
    pub step_yalms: f32,

    /// The arrival-segment budget in effect when this update was consumed: max of the 8-sample
    /// interval ring times INTERVAL_HEADROOM. The tween reaches the target exactly when this
    /// budget lapses.
    pub segment_duration: f32,

    /// Widest inter-update interval currently in the ring (before headroom): what set the budget.
    /// A late tick shows up here immediately and ages out as newer intervals replace it.
    pub ring_max: f32,

    /// The 0x0E speed byte this update carried (research/XiPackets
    /// world/server/0x000E; retail decodes it as yalms/sec * 10).
    pub speed: u8,

    /// The 0x0E animationSpeed byte (LSB `animationSpeed`, never multiplied by the run factor;
    /// vendor/server/src/map/entities/battle_entity.cpp CBattleEntity::UpdateSpeed writes the
    /// movement speed only). Feeds the gait rule and the clip playback-rate scale.
    pub speed_base: u8,

    /// Rendered frames that elapsed between this update and the last one:
    /// how long the client chased on its own before the wire caught up.
    pub idle_frames: u32,

    /// Distance from the rendered position to the new server target after this
    /// frame's advance: what is left of the chase when the packet lands.
    pub rem_dist: f32,
}

const NPC_ARRIVAL_TICKS_PER_SECOND: f32 = 60.0;
const NPC_TICK_ROUNDING_EPSILON: f32 = 0.00001;

/// Logical ticks added to every counter span.
const NPC_ARRIVAL_EXTRA_TICKS: i32 = 8;

/// An NPC whose remaining gap exceeds this distance is placed on its target instead of walked there.
pub(crate) const NPC_ARRIVAL_WARP_YALMS: f32 = 12.0;

/// Counter-timed arrival of one NPC, mob or pet
/// (docs/npc-arrival-placement-implement-b978-w30-20261222.json).
#[derive(Clone, Copy, Debug)]
struct NpcArrival {
    stamp: kuluu_snapshot::PositionUpdate,
    /// Budget of the newest packet. It replaces the countdown after the turn check of the next frame.
    loaded_ticks: Option<i32>,
    remaining_ticks: i32,
    fractional_tick: f32,
    /// Heading at the last frame without a running countdown.
    stationary_heading: u8,
    /// Heading change found at rest, held until the turn routine takes it.
    turn: Option<(u8, u8)>,
}

impl NpcArrival {
    fn budget(stamp: kuluu_snapshot::PositionUpdate) -> i32 {
        let previous = stamp.previous_counter.unwrap_or(0);
        let span = stamp.counter.checked_sub(previous).unwrap_or(stamp.counter);
        i32::from(span) + NPC_ARRIVAL_EXTRA_TICKS
    }

    fn note_heading_at_rest(&mut self, heading: u8) {
        if heading != self.stationary_heading {
            self.turn = Some((self.stationary_heading, heading));
            self.stationary_heading = heading;
        }
    }

    /// Runs the turn check, loads a new budget, and returns the whole ticks that elapsed.
    /// The check precedes the load: a packet that starts a movement still turns the actor, and
    /// heading changes during the countdown wait until it ends.
    fn begin_frame(&mut self, heading: u8, dt: f32) -> i32 {
        if self.remaining_ticks <= 0 {
            self.note_heading_at_rest(heading);
        }
        if let Some(ticks) = self.loaded_ticks.take() {
            self.remaining_ticks = ticks;
        }
        let progress = self.fractional_tick + dt * NPC_ARRIVAL_TICKS_PER_SECOND;
        // Render deltas near a logical tick boundary must not lose a whole gameplay tick.
        let ticks = (progress + NPC_TICK_ROUNDING_EPSILON).floor() as i32;
        self.fractional_tick = (progress - ticks as f32).max(0.0);
        ticks
    }

    /// Steps `position` toward `target` by the elapsed share of the countdown.
    fn step(&mut self, position: Vec3, target: Vec3, ticks: i32) -> Vec3 {
        if ticks <= 0 {
            return position;
        }
        let remaining = self.remaining_ticks;
        self.remaining_ticks = if remaining > 0 { remaining - ticks } else { 0 };
        if remaining <= ticks || position.distance(target) > NPC_ARRIVAL_WARP_YALMS {
            target
        } else {
            position + (target - position) * (ticks as f32 / remaining as f32)
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PredictSample {
    pub rendered_pos: Vec3,

    pub server_pos: Vec3,

    /// The heading the actor is drawn toward. An orientation hold keeps it.
    pub target_heading: u8,

    /// The last received heading, which an orientation hold does not keep. The turn check compares
    /// this one, so an actor can start its turn routine during a held swing.
    pub wire_heading: u8,

    /// Last 0x0E speed byte observed for this entity (research/XiPackets
    /// world/server/0x000E; retail decodes it as yalms/sec * 10).
    pub packet_speed: u8,

    /// Last 0x0E animationSpeed byte observed for this entity (LSB `animationSpeed`; the gait
    /// rule compares it against `packet_speed`).
    pub packet_speed_base: u8,

    /// Rendered frames since the last consumed POS update. Reset on an update, incremented every
    /// frame without one: how long the client chased unaided before the wire caught up.
    pub idle_frames: u32,

    pub rendered_heading_rad: f32,

    /// Frames of 1/60 s during which this actor's drawn heading keeps its value. A HoldRotation stage
    /// sets it from its authored duration: retail's task holds one refcount on the actor's orientation
    /// and the per-entity update jumps past both the orientation copy and its angle wrap while that
    /// count is non-zero (`FFXiMain.dll retail-2026-09` RVA 0x8FC08). The position keeps updating, as it
    /// does in retail - only facing is held.
    pub orientation_hold_frames: f32,

    /// Whether the actor's weapon draw or a [`crate::target_point_hold`] holds the drawn yaw this frame.
    /// [`predict_entities_system`] sets it again before each step, so the hold ends with its owner.
    yaw_held: bool,

    /// The drawn yaw is on a turn that a weapon draw interrupts, and eases at [`EntityPrediction::ENGAGE_TURN_TAU`].
    /// It clears when the yaw reaches the heading or the actor moves off.
    turns_into_draw: bool,

    /// Seconds since the last consumed position update.
    /// Legacy ingestion requires a changed position; stamped NPC packets also refresh unchanged positions.
    pub sample_age: f32,

    /// 8-sample ring of recent measured inter-update intervals (clamped to [MIN_INTERVAL,
    /// MAX_INTERVAL]), newest last. Seeded with one AI tick so the first segment budget is sane
    /// before any interval has been measured.
    sample_intervals: [f32; EntityPrediction::JITTER_HISTORY_SAMPLES],

    /// Snap-band interval ring, capped at STALE_INTERVAL; observe() does not reseed it on a stale
    /// gap, so the reports that resume a run after idle are measured against the gap.
    span_intervals: [f32; EntityPrediction::JITTER_HISTORY_SAMPLES],

    pub(crate) mover: Mover,

    /// Where a relayed player's report position was when the latest report arrived.
    relay_from: Vec3,

    /// Seconds since that report position started toward the latest report.
    relay_elapsed: f32,

    /// Seconds elapsed in the current arrival segment since its update was consumed. The tween
    /// reaches `server_pos` exactly when this hits `segment_duration`; the segment is also what
    /// holds the moving flag up on target across a late packet.
    pub segment_elapsed: f32,

    /// Current arrival budget in seconds, from received counters or the measured interval window.
    pub segment_duration: f32,

    /// Measured inter-update interval (seconds) of the last consumed update, for the band's
    /// staleness check and the probe. 0.0 before the first real move after seeding.
    pub last_interval: f32,

    /// Squared XZ distance between this update's confirmed position and the previous one: what
    /// LSB actually moved on this tick. observe() stores it before overwriting server_pos; the
    /// band compares it to one step, never to where we are rendering (render lag is not a
    /// teleport).
    wire_jump_sq: f32,

    /// True once a moved update has started an arrival segment. Gates the on-target hold in
    /// is_chasing so a fresh sample that has not yet moved reports idle instead of holding its
    /// seeded budget up for 0.5 s after spawn.
    pub segment_started: bool,

    pub sample_dirty: bool,

    pub initialized: bool,

    /// Set by the most recent `advance_prediction(record_outcome = true)` call that consumed a
    /// server update; cleared on frames without one. Written only while the MotionProbe is
    /// enabled (its sole production reader); tests pass record_outcome = true.
    pub last_update: Option<UpdateOutcome>,

    // Stored with prediction so entity and zone cleanup cannot leave a separate timing cache alive.
    npc_arrival: Option<NpcArrival>,
}

impl PredictSample {
    /// Takes a received heading. During an orientation hold the drawn heading waits for the release.
    fn take_wire_heading(&mut self, heading: u8) {
        self.wire_heading = heading;
        if self.orientation_hold_frames <= 0.0 {
            self.target_heading = heading;
        }
    }

    /// Whether the drawn yaw is far enough from the received heading for the turn routine to play.
    #[cfg(not(target_arch = "wasm32"))]
    fn turn_is_due(&self) -> bool {
        heading_turn_direction(
            heading_byte_for_rad(self.rendered_heading_rad),
            self.wire_heading,
        )
        .is_some()
    }

    /// Exchanges the turn of an engaging actor with its render actor. The render actor's engage machine owns the hold;
    /// this sample owns the yaw. Players start no turn routine, and an actor that moves off turns without a hold: what
    /// the reference draws then is not observed.
    #[cfg(not(target_arch = "wasm32"))]
    fn share_engage_turn(
        &mut self,
        kind: EntityKind,
        dt: f32,
        engaged: impl FnOnce() -> bool,
        actor: &mut crate::ffxi_actor_render::FfxiRenderActor,
    ) {
        let stands = kind != EntityKind::Pc && !self.is_chasing();
        let turn_due = stands && self.turn_is_due();
        actor.set_turn_due(turn_due);
        let elapsed_frames = dt * crate::ffxi_actor_render::FRAME_RATE;
        self.yaw_held = stands && actor.draw_holds_yaw(elapsed_frames);
        // The engage machine steps after this ease, so the turn's first frame reads the status itself.
        self.turns_into_draw = stands
            && (self.turns_into_draw
                || actor.turns_into_draw()
                || (turn_due && actor.would_draw() && engaged()));
    }

    pub(crate) fn has_authored_npc_timing(&self) -> bool {
        self.npc_arrival.is_some()
    }

    /// Previews a deadline without advancing authoritative state or recording probe outcomes.
    /// Unsupported arrival branches return control to the existing host-frame sampler.
    pub(crate) fn preview_npc_position(self, seconds: f32) -> Option<Vec3> {
        if !seconds.is_finite() || seconds < 0.0 || !self.has_authored_npc_timing() {
            return None;
        }
        let mut preview = self;
        Some(advance_prediction(&mut preview, seconds, false).0)
    }

    #[cfg(test)]
    pub(crate) fn npc_arrival_remaining_ticks(&self) -> Option<i32> {
        self.npc_arrival.map(|arrival| arrival.remaining_ticks)
    }

    fn seed(server_pos: Vec3, heading: u8, speed: u8, speed_base: u8, mover: Mover) -> Self {
        PredictSample {
            mover,
            relay_from: server_pos,
            relay_elapsed: RELAY_SETTLED_SECS,
            rendered_pos: server_pos,
            server_pos,
            target_heading: heading,
            wire_heading: heading,
            packet_speed: speed,
            packet_speed_base: speed_base,
            idle_frames: 0,
            rendered_heading_rad: heading_to_rad(heading),
            orientation_hold_frames: 0.0,
            yaw_held: false,
            turns_into_draw: false,
            sample_age: 0.0,
            // One AI tick per slot (vendor/server/src/map/map_constants.h kLogicUpdateRate):
            // the first segment budget is
            // a tick plus headroom before any real interval has been measured.
            sample_intervals: [EntityPrediction::TICK_SECS;
                EntityPrediction::JITTER_HISTORY_SAMPLES],
            span_intervals: [EntityPrediction::TICK_SECS; EntityPrediction::JITTER_HISTORY_SAMPLES],
            segment_elapsed: 0.0,
            segment_duration: EntityPrediction::TICK_SECS * EntityPrediction::INTERVAL_HEADROOM,
            last_interval: 0.0,
            wire_jump_sq: 0.0,
            segment_started: false,
            sample_dirty: false,
            initialized: true,
            last_update: None,
            npc_arrival: None,
        }
    }

    /// Keeps the drawn pose on the received one while an event owns the transform. The release
    /// restores that pose, so a drawn pose from before the event would show for a frame and
    /// then turn or glide back to it.
    fn rest_at_wire_pose(&mut self) {
        self.rendered_pos = self.server_pos;
        self.relay_from = self.server_pos;
        self.rendered_heading_rad = heading_to_rad(self.wire_heading);
        self.target_heading = self.wire_heading;
        self.segment_started = false;
        self.sample_dirty = false;
    }

    /// Takes a pose that no position packet carried: the one an ended event committed to the
    /// entity. The event already moved the actor there, so it neither walks nor turns to it
    /// (docs/event-keep-flag-paired-retrial-implement-084c-w296-20261225.json).
    /// A repeated snapshot carries the pose of its packet and changes nothing.
    fn take_committed_pose(&mut self, position: Vec3, heading: u8) {
        if position != self.server_pos {
            self.server_pos = position;
            self.rendered_pos = position;
            self.relay_from = position;
            self.wire_jump_sq = 0.0;
            self.segment_started = false;
            self.sample_dirty = false;
            if let Some(arrival) = self.npc_arrival.as_mut() {
                arrival.loaded_ticks = None;
                arrival.remaining_ticks = 0;
            }
        }
        if heading != self.wire_heading {
            self.wire_heading = heading;
            self.target_heading = heading;
            self.rendered_heading_rad = heading_to_rad(heading);
            if let Some(arrival) = self.npc_arrival.as_mut() {
                arrival.stationary_heading = heading;
                arrival.turn = None;
            }
        }
    }

    /// A relayed player's report position, which moves in a straight line to each report.
    fn relay_position(&self) -> Vec3 {
        self.relay_position_at(self.relay_elapsed)
    }

    /// The report position `elapsed` seconds after the latest report arrived.
    fn relay_position_at(&self, elapsed: f32) -> Vec3 {
        let ramp = (elapsed / RELAY_RAMP_SECS).min(1.0);
        self.relay_from.lerp(self.server_pos, ramp)
    }

    /// The report position of a relayed player, or `None` for an actor the server walks.
    pub(crate) fn relayed_report(&self) -> Option<Vec3> {
        matches!(self.mover, Mover::Client { .. }).then(|| self.relay_position())
    }

    /// Whether a relayed player's report position moved in its last reference update, or `None`
    /// for an actor the server walks. It moves only during the ramp to a new report.
    fn report_moving(&self) -> Option<bool> {
        matches!(self.mover, Mover::Client { .. }).then(|| {
            let previous = (self.relay_elapsed - 1.0 / RELAY_BASIS_FPS).max(0.0);
            self.relay_position()
                .distance(self.relay_position_at(previous))
                > ACTOR_STEP_YALMS
        })
    }

    /// Draws a relayed player `dt` on. The report position moves to the latest report, and the
    /// drawn point closes a fixed share of its gap to where that position was on the previous
    /// reference frame, so the player surges and settles once for each report
    /// (docs/remote-pc-paired-observations-implement-d433-w144-20261226.json). A frame that
    /// crosses a reference frame takes each part with its own goal. Height comes from the report
    /// itself.
    fn advance_relayed(&mut self, dt: f32) {
        let mut left = dt;
        while left > 0.0 {
            let frame = (self.relay_elapsed * RELAY_BASIS_FPS + RELAY_FRAME_EPSILON).floor();
            let step = if frame >= RELAY_RAMP_FRAMES {
                left
            } else {
                left.min((frame + 1.0) / RELAY_BASIS_FPS - self.relay_elapsed)
            };
            let goal = self.relay_position_at(frame / RELAY_BASIS_FPS);
            let closed = filter_fraction(step * NPC_ARRIVAL_TICKS_PER_SECOND);
            self.rendered_pos.x += (goal.x - self.rendered_pos.x) * closed;
            self.rendered_pos.z += (goal.z - self.rendered_pos.z) * closed;
            self.relay_elapsed = (self.relay_elapsed + step).min(RELAY_SETTLED_SECS);
            left -= step;
        }
        let gap = self.server_pos.xz() - self.rendered_pos.xz();
        let goal_is_report =
            self.relay_elapsed * RELAY_BASIS_FPS > RELAY_RAMP_FRAMES + RELAY_FRAME_EPSILON;
        if goal_is_report && gap.length() < RELAY_ARRIVED_YALMS {
            self.rendered_pos.x = self.server_pos.x;
            self.rendered_pos.z = self.server_pos.z;
        }
    }

    /// The horizontal velocity the gait pick reads while the actor chases. A relayed player's
    /// drawn speed changes within each report, so it gives the rate of the reports instead:
    /// the last jump over the widest recent interval.
    fn chase_velocity(&self, from: Vec3) -> Vec3 {
        let to_target = Vec3::new(self.server_pos.x - from.x, 0.0, self.server_pos.z - from.z);
        match self.mover {
            Mover::Server => to_target / (self.segment_duration - self.segment_elapsed).max(1e-4),
            Mover::Client { .. } => {
                let interval = self.segment_duration / EntityPrediction::INTERVAL_HEADROOM;
                to_target.normalize_or_zero() * (self.wire_jump_sq.sqrt() / interval)
            }
        }
    }

    /// Reports horizontal travel or an active arrival budget.
    /// Counter-timed NPCs retain their logical countdown; other movers use the measured segment clock.
    /// Vertical motion and freshly seeded positions do not keep locomotion active.
    pub fn is_chasing(&self) -> bool {
        let dx = self.server_pos.x - self.rendered_pos.x;
        let dz = self.server_pos.z - self.rendered_pos.z;
        if dx * dx + dz * dz > EntityPrediction::ARRIVAL_EPS_SQ {
            return true;
        }
        if let Some(arrival) = self.npc_arrival {
            return self.segment_started && arrival.remaining_ticks > 0;
        }
        self.segment_started && self.segment_elapsed < self.segment_duration
    }
}

#[derive(Resource, Default)]
pub struct EntityPrediction {
    pub by_id: HashMap<u32, PredictSample>,
}

impl EntityPrediction {
    /// Steps one actor's prediction as a host frame of `dt` seconds does, for tests in the
    /// crates that consume it.
    #[doc(hidden)]
    pub fn advance_for_test(&mut self, id: u32, dt: f32) {
        if let Some(sample) = self.by_id.get_mut(&id) {
            advance_prediction(sample, dt, false);
        }
    }

    /// Takes the heading change that a counter-timed actor made at rest, as `(old, new)`.
    pub fn take_turn_at_rest(&mut self, id: u32) -> Option<(u8, u8)> {
        self.by_id.get_mut(&id)?.npc_arrival.as_mut()?.turn.take()
    }

    pub(crate) fn clear_counter_timed_npcs(&mut self) {
        self.by_id.retain(|_, sample| sample.npc_arrival.is_none());
    }

    /// AI logic tick rate in Hz. vendor/server/src/map/map_constants.h kLogicUpdateRate = 2.5f,
    /// with kLogicUpdateInterval = 1000 / kLogicUpdateRate ms (one 400 ms tick). A moving mob's
    /// path step runs on that tick and ends in updatemask |= UPDATE_POS exactly once per step
    /// (vendor/server/src/map/ai/helpers/pathfind/pathfind.cpp CPathFind::StepTo), so one POS update lands
    /// per tick: the cadence engine below seeds and bounds from this period.
    const LSB_LOGIC_UPDATE_RATE_HZ: f32 = 2.5;

    /// One AI tick in seconds (1 / kLogicUpdateRate). Seeds the interval ring and is the base of
    /// MIN_INTERVAL / MAX_INTERVAL below.
    const TICK_SECS: f32 = 1.0 / Self::LSB_LOGIC_UPDATE_RATE_HZ;

    // Engineering bounds around the cited tick, not LSB-derived: a measured inter-update interval
    // shorter than half a tick is clamped up (arrival bursts must not shrink the budget), and one
    // longer than two and a half ticks is treated as idle/resume rather than movement cadence.
    const MIN_INTERVAL_TICKS: f32 = 0.5;

    const MAX_INTERVAL_TICKS: f32 = 2.5;

    /// Shortest interval the ring records (half an AI tick).
    const MIN_INTERVAL: f32 = Self::MIN_INTERVAL_TICKS * Self::TICK_SECS;

    /// Longest interval the ring records (two and a half AI ticks). Gaps beyond
    /// STALE_INTERVAL (= 2x this) are stale: observe() resets the ring to its seed instead of
    /// recording them; the band itself is distance-only.
    const MAX_INTERVAL: f32 = Self::MAX_INTERVAL_TICKS * Self::TICK_SECS;

    // Engineering bound, not LSB-derived: intervals up to this many times MAX_INTERVAL are still
    // recorded (clamped) so a long idle does not instantly erase the measured cadence; beyond it
    // the entity was stationary and the ring keeps its last budget.
    const IDLE_INTERVAL_MULTIPLIER: f32 = 2.0;

    /// Staleness horizon, in seconds: the ring's own recording horizon (five AI ticks). Gaps up
    /// to here are late ticks: they widen the budget and still chase. Beyond it the measured
    /// cadence is untrustworthy and observe() resets the ring to its kLogicUpdateRate seed; the
    /// band itself is distance-only, so a stale sample with a small jump still tweens.
    const STALE_INTERVAL: f32 = Self::MAX_INTERVAL * Self::IDLE_INTERVAL_MULTIPLIER;

    // Engineering bound, not LSB-derived: a small buffer on top of the widest recent interval so
    // packet-arrival jitter does not end each run segment early.
    const INTERVAL_HEADROOM: f32 = 1.25;

    /// Ring depth for the inter-update cadence estimate. Short arrival bursts must not immediately
    /// erase a recent long gap from the budget, so the widest of these samples sets it.
    const JITTER_HISTORY_SAMPLES: usize = 8;

    /// Per-AI-tick step distance a moving mob advances, in yalms, from the wire speed byte.
    /// vendor/server/src/map/ai/helpers/pathfind/pathfind.cpp CPathFind::StepTo (pinned vendor/server):
    /// `float stepDistance = speed / (run ? 50 : 40);` on every logic tick. The run flag is
    /// `m_pathFlags & PATHFLAG_RUN` at the StepTo call site, which
    /// vendor/server/src/map/ai/controllers/mob_controller.cpp passes for chase/follow/return-home
    /// and leaves clear while roaming: roam = walk (/40), engaged = run (/50).
    /// vendor/server/src/map/entities/battle_entity.cpp CBattleEntity::UpdateSpeed multiplies only the movement speed by
    /// the run factor, never animationSpeed, so the client's gait signal is already `run = speed >
    /// speed_base` (wire bytes) and the divisor is chosen from that same comparison. These two
    /// divisors are LSB constants; they are the only literals this step model may use.
    pub const LSB_RUN_STEP_DIVISOR: f32 = 50.0;

    pub const LSB_WALK_STEP_DIVISOR: f32 = 40.0;

    /// The speed StepTo substitutes for a burrowing mob whose base speed is 0:
    /// `if (baseSpeed == 0 && ((roamFlags_ & xi::RoamFlag::Worm) != xi::RoamFlag::None) && owner_->isMobEntity())`
    /// returns 20 (vendor/server/src/map/ai/helpers/pathfind/pathfind.cpp CPathFind::StepToInternal;
    /// xi::RoamFlag::Worm from vendor/server/data/enums/roam_flag.yaml). The
    /// substitute is a local that is never written back to the entity, so the wire speed byte stays
    /// 0 while the worm still advances 20 / divisor per tick. expected_step_yalms mirrors it: a 0
    /// byte on an update that actually moved means the server used this value.
    const LSB_WORM_SUBSTITUTE_SPEED: f32 = 20.0;

    /// Snap-band multipliers, as a RATIO TO THE EXPECTED STEP (not distances). A jump within one
    /// step is an ordinary tick; up to two steps is plausible (a path re-eval or a late tick) and
    /// still chases without snapping; beyond that the sample is stale/teleported and we pop.
    pub const SNAP_NORMAL_RATIO: f32 = 1.0;

    pub const SNAP_STRETCH_RATIO: f32 = 2.0;

    /// Float-boundary tolerance on the Normal/Stretch edge, in ratio space (jump/step): a
    /// one-step tick measured through wire + sqrt noise lands at 1.0 +/- ~1e-7, and without this
    /// healthy updates split across the boundary. Engineering bound for float noise, not
    /// LSB-derived; it moves the edge by a fraction of a milliyalm at most.
    pub const SNAP_NORMAL_EPS_RATIO: f32 = 1e-3;

    pub const HEADING_TAU: f32 = 0.10;

    /// The heading ease of a monster's turn that a weapon draw interrupts, before and after the hold. The reference
    /// closes 0.235 of the gap in each 30 fps frame
    /// (docs/engage-draw-during-turn-paired-observation-implement-084c-w295-20261225.json, joint 0 yaw).
    const ENGAGE_TURN_TAU: f32 = 0.125;

    /// The gap at which such a turn has arrived: half a step of the wire's 256.
    const ENGAGE_TURN_ARRIVED_RAD: f32 = std::f32::consts::PI / 256.0;

    /// Squared XZ distance at which the chase counts as arrived on target. The clamp below lands
    /// exactly on `server_pos`, so this only has to clear float noise, not a real gap.
    pub const ARRIVAL_EPS_SQ: f32 = 1e-6;

    const SAMPLE_EPSILON_SQ: f32 = 1e-4;

    /// Ingest one POS update. A move in any component (Y included, which StepTo
    /// resolves along the slope) is ingested, but the band's jump is XZ-only: Y
    /// is assigned directly and a floor-height change must not inflate into a
    /// Pop. On a real position change, sample_age holds the measured interval
    /// since the last one; it is recorded in the ring (clamped to [MIN_INTERVAL,
    /// MAX_INTERVAL]) and the segment budget re-derived from the widest recent
    /// interval. Max-of-ring is asymmetric on purpose: one long gap widens the
    /// budget immediately, while a burst of fast arrivals cannot shrink it back
    /// until that sample ages out. A stale gap (idle/resume) instead resets the
    /// ring to its kLogicUpdateRate seed and the budget to one tick plus
    /// headroom: staleness is a timing event, not a distance event, so the
    /// position still tweens.
    pub fn observe(&mut self, id: u32, server_pos: Vec3, heading: u8, speed: u8, speed_base: u8) {
        self.observe_moved_by(id, server_pos, heading, speed, speed_base, Mover::Server);
    }

    /// Consumes each stamped NPC position once; snapshot repetition cannot restart its arrival clock.
    /// A new pose under an unchanged stamp is one that an event committed, and places the actor.
    pub(crate) fn observe_counter_timed_npc(
        &mut self,
        id: u32,
        server_pos: Vec3,
        heading: u8,
        speed: u8,
        speed_base: u8,
        stamp: kuluu_snapshot::PositionUpdate,
    ) {
        let sample = self.by_id.entry(id).or_insert_with(|| {
            PredictSample::seed(server_pos, heading, speed, speed_base, Mover::Server)
        });
        sample.packet_speed = speed;
        sample.packet_speed_base = speed_base;
        let previous = sample.npc_arrival;
        if previous.is_some_and(|arrival| arrival.stamp == stamp) {
            sample.take_committed_pose(server_pos, heading);
            return;
        }
        sample.take_wire_heading(heading);
        let ticks = NpcArrival::budget(stamp);
        sample.mover = Mover::Server;
        sample.npc_arrival = Some(NpcArrival {
            stamp,
            loaded_ticks: Some(ticks),
            ..previous.unwrap_or(NpcArrival {
                stamp,
                loaded_ticks: None,
                remaining_ticks: 0,
                fractional_tick: 0.0,
                stationary_heading: sample.wire_heading,
                turn: None,
            })
        });
        let jump = server_pos - sample.server_pos;
        sample.wire_jump_sq = jump.x * jump.x + jump.z * jump.z;
        sample.server_pos = server_pos;
        sample.last_interval = sample.sample_age;
        sample.sample_age = 0.0;
        sample.segment_elapsed = 0.0;
        sample.segment_duration = ticks as f32 / NPC_ARRIVAL_TICKS_PER_SECOND;
        let gap = server_pos - sample.rendered_pos;
        sample.segment_started = gap.x * gap.x + gap.z * gap.z > Self::ARRIVAL_EPS_SQ;
        sample.sample_dirty = true;
    }

    pub fn observe_moved_by(
        &mut self,
        id: u32,
        server_pos: Vec3,
        heading: u8,
        speed: u8,
        speed_base: u8,
        mover: Mover,
    ) {
        match self.by_id.get_mut(&id) {
            None => {
                self.by_id.insert(
                    id,
                    PredictSample::seed(server_pos, heading, speed, speed_base, mover),
                );
            }
            Some(e) => {
                e.npc_arrival = None;
                let moved_sq = e.server_pos.distance_squared(server_pos);
                let travelled_sq = e.server_pos.xz().distance_squared(server_pos.xz());
                if moved_sq > Self::SAMPLE_EPSILON_SQ && travelled_sq <= Self::SAMPLE_EPSILON_SQ {
                    // A report that only changes height starts no segment, so a standing actor
                    // does not walk for it (docs/play-sequence-animation-paired-implement-084c-w746-20261226.json).
                    e.server_pos.y = server_pos.y;
                    e.relay_from.y = server_pos.y;
                    e.rendered_pos.y = server_pos.y;
                } else if moved_sq > Self::SAMPLE_EPSILON_SQ {
                    if e.sample_age > 0.0 {
                        e.span_intervals.rotate_left(1);
                        e.span_intervals[Self::JITTER_HISTORY_SAMPLES - 1] =
                            e.sample_age.min(Self::STALE_INTERVAL);
                    }
                    if e.sample_age > 0.0 && e.sample_age <= Self::STALE_INTERVAL {
                        let interval = e.sample_age.clamp(Self::MIN_INTERVAL, Self::MAX_INTERVAL);
                        e.sample_intervals.rotate_left(1);
                        e.sample_intervals[Self::JITTER_HISTORY_SAMPLES - 1] = interval;
                        e.segment_duration = e.sample_intervals.iter().copied().fold(0.0, f32::max)
                            * Self::INTERVAL_HEADROOM;
                    } else if e.sample_age > Self::STALE_INTERVAL {
                        e.sample_intervals = [Self::TICK_SECS; Self::JITTER_HISTORY_SAMPLES];
                        e.segment_duration = Self::TICK_SECS * Self::INTERVAL_HEADROOM;
                    }
                    // What LSB actually moved on this tick in XZ: the distance between consecutive
                    // confirmed positions. Render lag is not a teleport, so the band measures this
                    // pair, never where we are rendering; its threshold is one StepTo step, not a
                    // fixed distance.
                    let dxw = server_pos.x - e.server_pos.x;
                    let dzw = server_pos.z - e.server_pos.z;
                    e.relay_from = e.relay_position();
                    e.relay_elapsed = 0.0;
                    e.last_interval = e.sample_age;
                    e.sample_age = 0.0;
                    e.segment_elapsed = 0.0;
                    e.segment_started = true;
                    e.wire_jump_sq = dxw * dxw + dzw * dzw;
                    e.server_pos = server_pos;
                    e.sample_dirty = true;
                }
                e.take_wire_heading(heading);
                e.mover = mover;
                e.packet_speed = speed;
                e.packet_speed_base = speed_base;
            }
        }
    }
}

/// Heading byte to radians in the worldAngle basis.
///
/// vendor/server/src/common/utils.cpp worldAngle (pinned vendor/server): LSB position_t.z is a
/// horizontal axis, not vertical; see [`heading_forward`] for the full wire/Bevy mapping.
#[inline]
pub fn heading_to_rad(heading: u8) -> f32 {
    (heading as f32) * std::f32::consts::TAU / 256.0
}

/// The [`heading_to_rad`] inverse onto the wire byte, rounding to the nearest of the 256 steps.
/// An authored angle (a drive-task's target, say) reaches an entity's facing only through this byte.
#[inline]
pub fn heading_byte_for_rad(rad: f32) -> u8 {
    let turns = rad / std::f32::consts::TAU;
    (turns * 256.0).round().rem_euclid(256.0) as u8
}

/// The wire byte of a rendered facing yaw, truncated as the reference's position update does: its
/// rendered 215.98 sends 215 and 188.84 sends 188 (kuluu-next-0cy.38). The bias keeps a yaw that
/// holds an exact byte from truncating to the one below through float error.
pub fn facing_byte_for_yaw(yaw: f32) -> u8 {
    const EXACT_BYTE_BIAS: f32 = 0.001;
    let bytes = yaw / std::f32::consts::TAU * 256.0;
    (bytes + EXACT_BYTE_BIAS).floor().rem_euclid(256.0) as u8
}

/// The direction an actor turns to reach a new heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnDirection {
    /// Toward decreasing heading bytes: the reference's left turn.
    Left,
    /// Toward increasing heading bytes: the reference's right turn.
    Right,
}

/// The direction an actor turns from `old` to `new` heading, or `None` when the change is
/// within the 32-step dead zone (PI/4) where no turn clip plays.
/// An exact half-turn (128 steps) turns left, as the reference shows on a 0 to 128 jump.
/// The turn clip choice and the rendered facing both read this function, so they cannot
/// disagree about the direction.
pub fn heading_turn_direction(old: u8, new: u8) -> Option<TurnDirection> {
    match new.wrapping_sub(old) {
        33..=127 => Some(TurnDirection::Right),
        128..=223 => Some(TurnDirection::Left),
        _ => None,
    }
}

/// World-space direction an entity with this heading faces, in Bevy space.
///
/// vendor/server/src/common/utils.cpp worldAngle (pinned vendor/server) writes the rotation byte
/// as `atan2f(B.z - A.z, B.x - A.x) * -(128 / PI), mod 256`. LSB position_t.z is a horizontal axis
/// (kuluu's WireVec3 names it `y`; WireVec3.z is vertical). worldAngle measures from wire +X,
/// negated: theta = heading * TAU / 256 gives a wire horizontal forward of (x = cos theta,
/// z_lsb = -sin theta). ffxi_to_bevy maps wire x -> Bevy x and the horizontal wire axis -> Bevy
/// -z, so the Bevy forward is (cos theta, 0, sin theta). Heading 0 faces +X, not north.
#[inline]
pub fn heading_forward(heading: u8) -> Vec3 {
    forward_from_rad(heading_to_rad(heading))
}

/// The [`heading_forward`] basis for an already-unpacked radian value; the chase path carries
/// only `rendered_heading_rad`.
#[inline]
pub fn forward_from_rad(rad: f32) -> Vec3 {
    Vec3::new(rad.cos(), 0.0, rad.sin())
}

/// Per-AI-tick step distance in yalms for the incoming wire speed bytes.
///
/// vendor/server/src/map/ai/helpers/pathfind/pathfind.cpp CPathFind::StepTo (pinned vendor/server) advances
/// a moving mob by `speed / (run ? 50 : 40)` each tick;
/// vendor/server/src/map/entities/battle_entity.cpp CBattleEntity::UpdateSpeed
/// multiplies only the movement speed by the run factor, never animationSpeed, so the run/walk
/// split is read straight off the wire as `speed > speed_base` (the same comparison the gait rule
/// uses). No mount or retail-yps factor: this is the server's own per-tick budget.
///
/// StepTo also substitutes a local `speed = 20` for xi::RoamFlag::Worm mobs whose base speed is 0, and
/// never writes it back, so the wire byte stays 0 while the worm still moves. This function is only
/// ever called on an update that actually moved (observe gates on SAMPLE_EPSILON_SQ), so a 0 speed
/// byte here means the server used that substitute.
pub fn expected_step_yalms(speed: u8, speed_base: u8) -> f32 {
    let divisor = if speed > speed_base {
        EntityPrediction::LSB_RUN_STEP_DIVISOR
    } else {
        EntityPrediction::LSB_WALK_STEP_DIVISOR
    };
    let effective_speed = if speed == 0 {
        EntityPrediction::LSB_WORM_SUBSTITUTE_SPEED
    } else {
        speed as f32
    };
    effective_speed / divisor
}

/// `record_outcome` gates the write of [`PredictSample::last_update`]: it exists for the
/// MotionProbe, so a disabled probe pays nothing per entity per frame. sample_age
/// accumulates from the last observe() reset; at the next moved observe() it is
/// the measured inter-update interval. A Pop snaps XZ onto the server position,
/// leaving the tween nothing left to cover for this update. Frames without a
/// consumed update count as idle: the client is chasing on its own.
fn advance_prediction(s: &mut PredictSample, dt: f32, record_outcome: bool) -> (Vec3, f32) {
    s.sample_age += dt;

    let mut outcome: Option<UpdateOutcome> = None;
    if s.sample_dirty {
        s.sample_dirty = false;
        let dt_server = s.last_interval;
        let step = expected_step_yalms(s.packet_speed, s.packet_speed_base);

        // Step-relative snap band, decided BEFORE the tween runs. jump is what LSB actually moved
        // on this tick: the XZ distance between consecutive confirmed server positions (observe()
        // stores it), never where we are rendering -- render lag is not a teleport. step is what
        // StepTo advanced this tick (vendor/server/src/map/ai/helpers/pathfind/pathfind.cpp CPathFind::StepTo).
        // The bands are a ratio to that step, never a flat distance, so a fast mob's legitimate
        // per-tick move stays in Normal. XZ only: Y is assigned directly below and
        // must not inflate the jump with a floor-height change. Distance-only: a stale sample
        // (idle past STALE_INTERVAL) resets the cadence ring in observe() instead of snapping --
        // staleness is a timing event, and the position still tweens. The Normal edge carries a
        // float-boundary epsilon so one-step ticks do not split across it.
        // A PC report covers 0.3-1.3 s at its speed-byte rate, which outruns one StepTo step.
        // Max-of-ring absorbs arrival jitter. A PC pops at a fixed distance, whatever the span.
        let rate_yps = match s.mover {
            Mover::Server => step / EntityPrediction::TICK_SECS,
            Mover::Client { mounted } => {
                kuluu_snapshot::speed::move_speed_yps(s.packet_speed, mounted)
            }
        };
        let spanned_secs = s.span_intervals.iter().copied().fold(0.0, f32::max);
        let spanned_step = rate_yps * spanned_secs.max(EntityPrediction::TICK_SECS);
        let jump = s.wire_jump_sq.sqrt();
        let counter_timed = s.npc_arrival.is_some();
        let warps = match s.mover {
            Mover::Server => jump > EntityPrediction::SNAP_STRETCH_RATIO * spanned_step,
            Mover::Client { .. } => {
                s.relay_from.xz().distance(s.server_pos.xz()) > RELAY_WARP_YALMS
            }
        };
        let band = if counter_timed {
            SnapBand::Normal
        } else if warps {
            SnapBand::Pop
        } else if jump
            > (EntityPrediction::SNAP_NORMAL_RATIO + EntityPrediction::SNAP_NORMAL_EPS_RATIO)
                * spanned_step
        {
            SnapBand::Stretch
        } else {
            SnapBand::Normal
        };

        if band == SnapBand::Pop {
            s.rendered_pos.x = s.server_pos.x;
            s.rendered_pos.z = s.server_pos.z;
            s.relay_from = s.server_pos;
            // A placed player has nothing left to walk, so no segment holds the moving flag up.
            if matches!(s.mover, Mover::Client { .. }) {
                s.segment_started = false;
            }
        }
        // Y is fully server-resolved (LSB StepTo walks it along the slope and snaps it onto
        // target.y on arrival), so assign it directly on every update. No smoothing, no ground
        // probe, no gravity. A counter-timed arrival spreads the height over its countdown instead.
        if !counter_timed {
            s.rendered_pos.y = s.server_pos.y;
        }

        outcome = Some(UpdateOutcome {
            dt_server,
            jump_sq: s.wire_jump_sq,
            band,
            step_yalms: step,
            segment_duration: s.segment_duration,
            ring_max: s.sample_intervals.iter().copied().fold(0.0, f32::max),
            speed: s.packet_speed,
            speed_base: s.packet_speed_base,
            idle_frames: s.idle_frames,
            rem_dist: 0.0,
        });
        s.idle_frames = 0;
    }

    // Received NPC counters use logical gameplay ticks, independent of the render frequency.
    // Other movers retain the measured-arrival policy, including its snap branches.
    if let Some(arrival) = s.npc_arrival.as_mut() {
        let ticks = arrival.begin_frame(s.wire_heading, dt);
        s.rendered_pos = arrival.step(s.rendered_pos, s.server_pos, ticks);
    } else if matches!(s.mover, Mover::Client { .. }) {
        s.advance_relayed(dt);
    } else {
        let remaining = s.segment_duration - s.segment_elapsed;
        if remaining > dt {
            s.rendered_pos += (s.server_pos - s.rendered_pos) * (dt / remaining);
        } else {
            s.rendered_pos = s.server_pos;
        }
    }
    s.segment_elapsed = (s.segment_elapsed + dt).min(s.segment_duration);

    if let Some(u) = &mut outcome {
        let rx = s.server_pos.x - s.rendered_pos.x;
        let rz = s.server_pos.z - s.rendered_pos.z;
        u.rem_dist = (rx * rx + rz * rz).sqrt();
    }

    if outcome.is_none() {
        s.idle_frames = s.idle_frames.saturating_add(1);
    }

    if s.orientation_hold_frames > 0.0 {
        // The hold counts down in this layer's frame ticks, which is also the unit retail decrements
        // its task timer in (`FFXiMain.dll retail-2026-09` RVA 0x62520: `remaining -= tick`).
        s.orientation_hold_frames =
            (s.orientation_hold_frames - dt * kuluu_render_core::frame_clock::ROUTINE_FPS).max(0.0);
        if s.orientation_hold_frames <= 0.0 {
            s.target_heading = s.wire_heading;
        }
    }

    if !s.yaw_held {
        ease_heading(s, dt);
    }

    s.last_update = if record_outcome { outcome } else { None };

    (s.rendered_pos, s.rendered_heading_rad)
}

/// Turns the drawn yaw toward the target heading for one frame.
fn ease_heading(s: &mut PredictSample, dt: f32) {
    let target = heading_to_rad(s.target_heading);
    let rightward = (target - s.rendered_heading_rad).rem_euclid(std::f32::consts::TAU);
    let dh = match heading_turn_direction(
        heading_byte_for_rad(s.rendered_heading_rad),
        s.target_heading,
    ) {
        Some(TurnDirection::Right) => rightward,
        Some(TurnDirection::Left) => rightward - std::f32::consts::TAU,
        None if rightward > std::f32::consts::PI => rightward - std::f32::consts::TAU,
        None => rightward,
    };
    let tau = if s.turns_into_draw {
        EntityPrediction::ENGAGE_TURN_TAU
    } else {
        EntityPrediction::HEADING_TAU
    };
    let left = (-dt / tau).exp();
    s.rendered_heading_rad += dh * (1.0 - left);
    if (dh * left).abs() < EntityPrediction::ENGAGE_TURN_ARRIVED_RAD {
        s.turns_into_draw = false;
    }
}

/// Publishes each remote entity's final per-frame transform.
///
/// Contains [`predict_entities_system`] and, on native targets,
/// `ground_remote_movers_system`. Systems that copy a remote pose, such as
/// [`crate::scene::pin_mount_actors_system`], run after this set. Otherwise a
/// mount can copy the rider before grounding replaces the rider's wire Y.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RemoteTransformSet;

/// Advances every remote entity's prediction one frame and writes the result to
/// its transform. A running cutscene owns a touched entity's transform until
/// CutsceneEnded releases it, so those are skipped. The probe's travel direction
/// is [`PredictSample::chase_velocity`] while chasing, still otherwise. The render actor of an engaging monster
/// says when its weapon draw holds the yaw, and a target point hold sets the yaw while it lasts.
pub fn predict_entities_system(
    time: Res<Time>,
    mut prediction: ResMut<EntityPrediction>,
    mut probe: ResMut<MotionProbe>,
    cutscene: Res<crate::cutscene_actor_state::CutsceneActorState>,
    #[cfg(not(target_arch = "wasm32"))] scene: Option<Res<SceneState>>,
    mut q: Query<
        (Entity, &WorldEntity, &mut Transform, Option<&Children>),
        (Without<IsSelf>, Without<PathPosed>),
    >,
    #[cfg(not(target_arch = "wasm32"))] mut q_render: Query<
        &mut crate::ffxi_actor_render::FfxiRenderActor,
    >,
    #[cfg(not(target_arch = "wasm32"))] held: Query<&crate::target_point_hold::HeldAtTarget>,
) {
    let dt = time.delta_secs().max(1e-4);
    for (entity, world, mut transform, children) in &mut q {
        if !matches!(
            world.kind,
            EntityKind::Mob | EntityKind::Pc | EntityKind::Pet | EntityKind::Npc
        ) {
            continue;
        }
        let Some(sample) = prediction.by_id.get_mut(&world.id) else {
            continue;
        };
        if cutscene.is_touched(world.id) {
            // The event owns the placement, so no countdown runs and each wire turn is at rest.
            let heading = sample.wire_heading;
            if let Some(arrival) = sample.npc_arrival.as_mut() {
                arrival.note_heading_at_rest(heading);
            }
            sample.rest_at_wire_pose();
            continue;
        }
        if !sample.initialized {
            continue;
        }
        // Without a render actor nothing draws a weapon, so no draw holds the yaw.
        sample.yaw_held = false;
        #[cfg(not(target_arch = "wasm32"))]
        for child in children.into_iter().flatten() {
            if let Ok(mut actor) = q_render.get_mut(*child) {
                let engaged = || {
                    scene.as_ref().is_some_and(|scene| {
                        let mut entities = scene.snapshot.entities.iter();
                        entities.any(|e| {
                            e.id == world.id && e.animation == ffxi_proto::decode::animation::ATTACK
                        })
                    })
                };
                sample.share_engage_turn(world.kind, dt, engaged, &mut actor);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(heading_rad) = held.get(entity).ok().and_then(|hold| hold.heading_rad) {
            sample.rendered_heading_rad = heading_rad;
            sample.yaw_held = true;
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (entity, children);
        let (pos, heading_rad) = advance_prediction(sample, dt, probe.enabled);
        if probe.enabled {
            if let Some(u) = sample.last_update {
                probe.record_update(world.id, world.kind, u);
            }
            if let Some(arrival) = sample.npc_arrival {
                tracing::trace!(
                    target: "motion",
                    "MOTION_NPC id={:#x} counter={} revision={} remaining={} moving={} pos=({:.6},{:.6},{:.6})",
                    world.id, arrival.stamp.counter, arrival.stamp.revision,
                    arrival.remaining_ticks, sample.is_chasing(), pos.x, pos.y, pos.z
                );
            }
            let vel = if sample.is_chasing() {
                sample.chase_velocity(pos)
            } else {
                Vec3::ZERO
            };
            probe.record_heading_mismatch(world.id, world.kind, heading_rad, vel);
        }
        transform.translation = pos;
        transform.rotation = Quat::from_rotation_y(-heading_rad);
    }
    probe.maybe_summary(time.elapsed_secs());
}

// Once-per-entity dedupe for the off-mesh debug line (same pattern as CLIP_WARN_SEEN in
// ffxi_actor_render.rs): an entity that stays off-mesh would otherwise log every frame.
#[cfg(not(target_arch = "wasm32"))]
static GROUND_OFF_MESH_SEEN: OnceLock<Mutex<std::collections::HashSet<u32>>> = OnceLock::new();

/// Per-frame remote grounding, run after the prediction tween.
///
/// LSB grounds mobs to the Detour navmesh, not the render mesh: waypoints come from Detour
/// (vendor/server/src/map/navmesh/detour_navmesh.cpp DetourNavMesh::findPath / findRandomPosition over
/// DetourNavMeshQuery) and vendor/server/src/map/ai/helpers/pathfind/pathfind.cpp CPathFind::StepTo walks Y
/// to that waypoint. Detour poly heights differ from the MZB collision surface by up to a navmesh
/// cell height, so the POS packet Y is approximate: it picks the level, and this system places
/// remote ground movers on their own collision mesh. The reference also snaps remote actors to the
/// floor, and it keeps server Y while the latest 0x00E position update sets Flags0 bit 15
/// (`docs/remote-actor-grounding-observations.md`). The floor comes from
/// `ground_remote` with the zone's window.
///
/// The same query gives the floor normal that the render actors align their roots to
/// (`ffxi_actor::ground_tilt`). A model that stands on its leg pairs takes the normal under them
/// instead (`LegFloor`). The local player, and an actor a cutscene holds the transform of,
/// get only that normal, from walkable faces, and only while their root follows the floor.
///
/// Runs every frame on the RENDERED (x,z) so the model rides the slope during interpolation; no
/// history, no distance test, no snap constant: the SnapBand bands own the jump decision already.
/// Self is unchanged. The model's 0x45 Info movement byte does not gate it: a Flying model hovers
/// through its own motion clips (docs/flying-mob-floor-height-implement-1462-w51-20261222.json).
/// A None answer (off-mesh, unloaded interior) keeps server Y and logs once per entity at debug.
/// A running cutscene owns a touched entity's transform until CutsceneEnded releases it, so those are
/// skipped; only entities routed through the prediction model ground here, since mount actors
/// and Other kinds carry no sample (mounts are pinned to their rider by
/// pin_mount_actors_system).
#[cfg(not(target_arch = "wasm32"))]
pub fn ground_remote_movers_system(
    collision: Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>,
    prediction: Res<EntityPrediction>,
    cutscene: Res<crate::cutscene_actor_state::CutsceneActorState>,
    mut q: Query<(Entity, &WorldEntity, &mut Transform), (Without<IsSelf>, Without<PathPosed>)>,
    q_children: Query<&Children>,
    mut q_render: RenderActors,
    q_self: Query<(Entity, &WorldEntity, &Transform), With<IsSelf>>,
    mut trajectories: Option<ResMut<crate::npc_arrival_timing::NpcArrivalTrajectories>>,
    table: Option<Res<kuluu_render_core::entity_table::EntityTable>>,
    scene: Option<Res<SceneState>>,
    elevators: Option<Res<kuluu_render_gfx::zone_lifts::ZoneElevators>>,
) {
    let zone = scene.as_ref().and_then(|scene| scene.snapshot.zone_id);
    let window = kuluu_render_gfx::dat_mzb::RemoteGroundWindow::for_zone(zone);
    let legs = LegFloor {
        collision: &collision,
        window: kuluu_render_gfx::dat_mzb::RemoteGroundWindow::for_leg_pair(zone),
    };
    let held_by_event = |id: u32| {
        scene
            .as_ref()
            .is_some_and(|scene| scene.snapshot.event_actor_flags_of(id).floor_snap_hold)
    };
    for (entity, world, transform) in &q_self {
        sample_floor_under(
            &legs,
            transform.translation,
            held_by_event(world.id),
            q_children.get(entity).ok(),
            &mut q_render,
        );
    }
    for (entity, world, mut transform) in &mut q {
        if !matches!(
            world.kind,
            EntityKind::Mob | EntityKind::Pc | EntityKind::Pet | EntityKind::Npc
        ) {
            continue;
        }
        if cutscene.is_touched(world.id) {
            sample_floor_under(
                &legs,
                transform.translation,
                held_by_event(world.id),
                q_children.get(entity).ok(),
                &mut q_render,
            );
            continue;
        }
        let Some(sample) = prediction.by_id.get(&world.id) else {
            continue;
        };
        if let Some(trajectory) = trajectories
            .as_mut()
            .and_then(|cache| cache.by_id.get_mut(&world.id))
        {
            trajectory.ground_reference = Some(sample.server_pos.y);
        }
        if table
            .as_ref()
            .and_then(|table| table.get(world.id))
            .and_then(|record| record.entity.position_update)
            .is_some_and(|update| update.keeps_server_height)
        {
            set_floor_normal(q_children.get(entity).ok(), &mut q_render, None);
            continue;
        }
        // The reference draws an actor inside a lift box on the deck, which is not
        // in the static collision mesh. Bevy y is the wire's negated vertical.
        let wire = [
            transform.translation.x,
            -transform.translation.z,
            -sample.server_pos.y,
        ];
        if let Some(deck) = elevators.as_ref().and_then(|lifts| lifts.deck_under(wire)) {
            transform.translation.y = -deck;
            let deck_normal = (!held_by_event(world.id)).then_some(Vec3::Y);
            set_floor_normal(q_children.get(entity).ok(), &mut q_render, deck_normal);
            continue;
        }
        let xz = Vec2::new(transform.translation.x, transform.translation.z);
        match collision.ground_remote_floor(xz, sample.server_pos.y, window) {
            Some((ground_y, normal)) => {
                transform.translation.y = ground_y;
                let children = q_children.get(entity).ok();
                if held_by_event(world.id) {
                    set_floor_normal(children, &mut q_render, None);
                } else {
                    stand_on_floor(&legs, children, &mut q_render, normal);
                }
            }
            None => {
                if GROUND_OFF_MESH_SEEN
                    .get_or_init(Default::default)
                    .lock()
                    .ok()
                    .is_some_and(|mut seen| seen.insert(world.id))
                {
                    tracing::debug!(
                        target: "motion",
                        id = world.id,
                        ?xz,
                        ref_y = sample.server_pos.y,
                        "remote grounding off-mesh; keeping server Y"
                    );
                }
            }
        }
    }
}

/// Gives each mount actor the floor normal under its rider. The reference's mounted update
/// copies the rider's floor normal to the mount each frame, and the mount takes no probe of
/// its own, so its leg pairs do not count
/// (docs/mount-floor-tilt-static-read-implement-2d89-w29-20261228.json). The mount's own
/// movement type decides whether it tilts, and the rider's seat follows the tilted mount.
#[cfg(not(target_arch = "wasm32"))]
pub fn ground_mount_actors_system(
    collision: Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>,
    tracked: Res<crate::scene::TrackedEntities>,
    q_feet: Query<&Transform, With<WorldEntity>>,
    q_children: Query<&Children>,
    mut q_render: RenderActors,
    table: Option<Res<kuluu_render_core::entity_table::EntityTable>>,
    scene: Option<Res<SceneState>>,
    elevators: Option<Res<kuluu_render_gfx::zone_lifts::ZoneElevators>>,
) {
    for (&id, &mount) in &tracked.by_id {
        let Some(rider) = crate::scene::mount_actor_rider(id) else {
            continue;
        };
        let Some(feet) = tracked
            .by_id
            .get(&rider)
            .and_then(|&entity| q_feet.get(entity).ok())
            .map(|transform| transform.translation)
        else {
            continue;
        };
        let children = q_children.get(mount).ok();
        let held = scene
            .as_ref()
            .is_some_and(|scene| scene.snapshot.event_actor_flags_of(rider).floor_snap_hold)
            || table
                .as_ref()
                .and_then(|table| table.get(rider))
                .and_then(|record| record.entity.position_update)
                .is_some_and(|update| update.keeps_server_height);
        if held {
            set_floor_normal(children, &mut q_render, None);
            continue;
        }
        let wire = [feet.x, -feet.z, -feet.y];
        if elevators
            .as_ref()
            .and_then(|lifts| lifts.deck_under(wire))
            .is_some()
        {
            set_floor_normal(children, &mut q_render, Some(Vec3::Y));
            continue;
        }
        let window = kuluu_render_gfx::dat_mzb::RemoteGroundWindow {
            start_above: PLACED_FLOOR_REACH,
            down: PLACED_FLOOR_REACH,
        };
        if let Some((_, normal)) = collision.ground_remote_walkable_floor(feet.xz(), feet.y, window)
        {
            set_floor_normal(children, &mut q_render, Some(normal));
        }
    }
}

/// How far over and under an already placed actor its floor triangle is looked for.
#[cfg(not(target_arch = "wasm32"))]
const PLACED_FLOOR_REACH: f32 = 0.5;

#[cfg(not(target_arch = "wasm32"))]
type RenderActors<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut crate::ffxi_actor_render::FfxiRenderActor,
        &'static GlobalTransform,
    ),
>;

/// The floor normal under an actor another system placed, when its root follows the floor. A miss
/// keeps the last normal.
#[cfg(not(target_arch = "wasm32"))]
fn sample_floor_under(
    legs: &LegFloor,
    feet: Vec3,
    held: bool,
    children: Option<&Children>,
    q_render: &mut RenderActors,
) {
    if held {
        set_floor_normal(children, q_render, None);
        return;
    }
    let follows = children.is_some_and(|children| {
        children.iter().any(|child| {
            q_render
                .get(child)
                .is_ok_and(|(actor, _)| actor.aligns_to_ground())
        })
    });
    if !follows {
        return;
    }
    let window = kuluu_render_gfx::dat_mzb::RemoteGroundWindow {
        start_above: PLACED_FLOOR_REACH,
        down: PLACED_FLOOR_REACH,
    };
    if let Some((_, normal)) =
        legs.collision
            .ground_remote_walkable_floor(feet.xz(), feet.y, window)
    {
        stand_on_floor(legs, children, q_render, normal);
    }
}

/// Gives the actor the normal of the triangle under its root, then the normal under its leg pairs
/// when the model has them and both find a floor.
#[cfg(not(target_arch = "wasm32"))]
fn stand_on_floor(
    legs: &LegFloor,
    children: Option<&Children>,
    q_render: &mut RenderActors,
    root_normal: Vec3,
) {
    for child in children.into_iter().flatten() {
        if let Ok((mut actor, to_world)) = q_render.get_mut(*child) {
            actor.set_floor_normal(Some(root_normal));
            if let Some(normal) = legs.normal_under(&actor, to_world) {
                actor.set_floor_normal(Some(normal));
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn set_floor_normal(
    children: Option<&Children>,
    q_render: &mut RenderActors,
    normal: Option<Vec3>,
) {
    let Some(children) = children else {
        return;
    };
    for child in children.iter() {
        if let Ok((mut actor, _)) = q_render.get_mut(child) {
            actor.set_floor_normal(normal);
        }
    }
}

#[derive(Resource, Debug, Clone)]
pub struct ModelViewerClipOverride {
    pub clip_name: String,
}

impl ModelViewerClipOverride {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            clip_name: name.into(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn enumerate_clips_for_skel(
    root: &DatRoot,
    skel_file_id: u32,
) -> Vec<(String, Arc<Mo2Animation>)> {
    let mut out = Vec::new();
    let mut sources: Vec<u32> = vec![skel_file_id];
    if let Some(motion) = motion_dat_for_skel(skel_file_id) {
        sources.push(motion);
    }
    let mut seen = std::collections::HashSet::<String>::new();
    for file_id in sources {
        for_each_anim_chunk_in_dat(root, file_id, |name, anim| {
            if seen.insert(name.clone()) {
                out.push((name, Arc::new(anim)));
            }
        });
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[cfg(not(target_arch = "wasm32"))]
pub fn override_anim_for_skel(
    root: &DatRoot,
    skel_file_id: u32,
    prefix: &[u8; 3],
) -> Option<Arc<Mo2Animation>> {
    if let Some(a) = load_anim_with_prefix(root, skel_file_id, prefix) {
        return Some(Arc::new(a));
    }
    let motion = motion_dat_for_skel(skel_file_id)?;
    load_anim_with_prefix(root, motion, prefix).map(Arc::new)
}

#[cfg(not(target_arch = "wasm32"))]
fn for_each_anim_chunk_in_dat(
    root: &DatRoot,
    file_id: u32,
    mut f: impl FnMut(String, Mo2Animation),
) {
    let Ok(loc) = root.resolve(file_id) else {
        return;
    };
    let Ok(bytes) = fs::read(loc.path_under(root)) else {
        return;
    };
    for chunk in walk(&bytes).filter_map(Result::ok) {
        if ChunkKind::from_u8(chunk.kind) != Some(ChunkKind::AnimMo2) {
            continue;
        }
        if let Ok(anim) = ffxi_dat::anim::parse_mo2(chunk.data, &chunk.name) {
            let name = String::from_utf8_lossy(&chunk.name)
                .trim_end_matches('\0')
                .trim_end()
                .to_string();
            f(name, anim);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stamped_update_takes_over_an_unstamped_sample_where_it_is_drawn() {
        let mut prediction = EntityPrediction::default();
        prediction.observe(1, Vec3::ZERO, 0, 13, 50);
        let stamp = kuluu_snapshot::PositionUpdate {
            counter: 53,
            previous_counter: Some(0),
            revision: 1,
            keeps_server_height: false,
        };
        prediction.observe_counter_timed_npc(1, Vec3::X * 0.3, 0, 13, 50, stamp);
        let sample = prediction.by_id.get_mut(&1).unwrap();
        assert_eq!(sample.rendered_pos, Vec3::ZERO);
        advance_prediction(sample, 1.0 / 30.0, false);
        assert!((sample.rendered_pos.x - 0.3 * 2.0 / 61.0).abs() < 0.00001);
    }

    #[test]
    fn unchanged_npc_stamp_refreshes_metadata_without_restarting_arrival() {
        let mut prediction = EntityPrediction::default();
        prediction.observe_counter_timed_npc(
            1,
            Vec3::ZERO,
            0,
            13,
            50,
            kuluu_snapshot::PositionUpdate {
                counter: 0,
                previous_counter: None,
                revision: 1,
                keeps_server_height: false,
            },
        );
        let stamp = kuluu_snapshot::PositionUpdate {
            counter: 53,
            previous_counter: Some(0),
            revision: 2,
            keeps_server_height: false,
        };
        prediction.observe_counter_timed_npc(1, Vec3::X * 0.3, 0, 13, 50, stamp);
        let sample = prediction.by_id.get_mut(&1).unwrap();
        advance_prediction(sample, 1.0 / 30.0, false);
        let remaining = sample.npc_arrival_remaining_ticks();
        let position = sample.rendered_pos;
        prediction.observe_counter_timed_npc(1, Vec3::X * 0.3, 64, 20, 60, stamp);
        let sample = prediction.by_id[&1];
        assert_eq!(sample.npc_arrival_remaining_ticks(), remaining);
        assert_eq!(sample.rendered_pos, position);
        assert_eq!(
            (
                sample.target_heading,
                sample.packet_speed,
                sample.packet_speed_base
            ),
            (64, 20, 60)
        );
    }

    #[test]
    fn motion_dat_fallback_resolves_for_each_pc_race() {
        let pairs = [
            (7072, 9672),
            (10248, 12848),
            (13424, 16024),
            (16600, 19200),
            (19776, 22376),
            (23176, 25776),
            (26352, 28952),
        ];
        for (skel, motion) in pairs {
            assert_eq!(
                motion_dat_fallback(skel),
                Some(motion),
                "skel {skel} should map to motion {motion}"
            );
            assert_eq!(motion_dat_for_skel(skel), Some(motion));
        }
    }

    #[test]
    fn motion_dat_returns_none_for_non_pc_skel() {
        for skel in [0u32, 7000, 50000] {
            assert_eq!(motion_dat_fallback(skel), None);
            assert_eq!(motion_dat_for_skel(skel), None);
        }
    }

    #[test]
    fn motion_dat_fallback_offset_is_consistent() {
        for skel in [7072u32, 10248, 13424, 16600, 19776, 23176, 26352] {
            let motion = motion_dat_fallback(skel).expect("PC race");
            assert_eq!(
                motion - skel,
                2600,
                "skel {skel} -> motion {motion}: offset must be +2600"
            );
        }
    }

    #[test]
    fn motion_dat_for_race_without_a_dll_is_the_fallback() {
        for race in 1u8..=8 {
            let skel = crate::dat_vos2::skeleton_file_id_fallback(race).expect("PC race");
            assert_eq!(motion_dat_for_race(None, race), motion_dat_fallback(skel));
        }
        assert_eq!(motion_dat_for_race(None, 0), None);
        assert_eq!(motion_dat_for_race(None, 9), None);
    }

    #[test]
    fn motion_dat_for_race_reads_the_installed_dll_battle_table() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = ffxi_dat::main_dll::MainDll::load(root.root()).expect("FFXiMain.dll loads");
        for race in 1u8..=8 {
            let from_dll = dll.base_battle_animation_index(race).map(u32::from);
            assert!(
                from_dll.is_some(),
                "race {race} has a battle-animation base"
            );
            assert_eq!(motion_dat_for_race(Some(&dll), race), from_dll);
            let skel = u32::from(dll.base_race_config_index(race).expect("race config"));
            assert_eq!(
                motion_dat_for_skel(skel),
                from_dll,
                "race {race} via its skeleton id"
            );
        }
    }

    /// Four `FFXiMain.dll` tables pick the combat motion DATs a PC loads: one per hand plus the
    /// waist/cloth pair (research/xim MainDll.kt getBaseBattleAnimationIndex /
    /// getBaseDualWieldMainHandAnimationIndex / getBaseDualWieldOffHandAnimationIndex /
    /// getBaseSkirtAnimationIndex, consumed by poc/Model.kt PcModel). Pinned for Hume M (race 1) at
    /// the values measured from this install's DLL: battle base 9672, dual-wield main hand 40815,
    /// off hand 40431, and per waist table the trouser file 128 over its partner and the skirt file
    /// 256 over it. A getter drifting onto the wrong half-word therefore fails here instead of
    /// silently loading someone else's DAT.
    #[test]
    fn battle_motion_block_tables_are_measured_for_hume_m() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = ffxi_dat::main_dll::MainDll::load(root.root()).expect("FFXiMain.dll loads");
        const HUME_M: u8 = 1;

        assert_eq!(dll.base_battle_animation_index(HUME_M), Some(9672));
        assert_eq!(
            dll.base_dual_wield_main_hand_animation_index(HUME_M),
            Some(40815)
        );
        assert_eq!(
            dll.base_dual_wield_off_hand_animation_index(HUME_M),
            Some(40431)
        );
        for (block, trousers, skirt) in [
            (BattleSkirtBlock::SingleWield, 9800, 9928),
            (BattleSkirtBlock::DualWieldMain, 40943, 41071),
            (BattleSkirtBlock::DualWieldOff, 40559, 40687),
        ] {
            let file = |waist| dll.base_skirt_animation_index(HUME_M, block, waist);
            assert_eq!(file(0), Some(trousers), "{block:?}");
            assert_eq!(file(1), Some(trousers), "{block:?}");
            assert_eq!(file(2), Some(skirt), "{block:?}");
        }
    }

    /// A single-wielded weapon takes the race battle base plus its own animation byte; a dual
    /// wielder switches both hands onto the dual-wield bases instead, the off hand counting by the
    /// sub weapon's byte. Each weapon's waist/cloth block counts by that weapon's byte. This math decides which DATs a held weapon's anchor joints can ever be
    /// keyed in, so it is pinned rather than left to the loader.
    #[test]
    fn battle_motion_blocks_add_the_animation_byte_to_the_matching_base() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = ffxi_dat::main_dll::MainDll::load(root.root()).expect("FFXiMain.dll loads");
        const HUME_M: u8 = 1;
        const MAIN_BYTE: u8 = 3;
        const TROUSERS: u8 = 1;
        const SKIRT: u8 = 2;

        let one_hand =
            BattleMotionBlocks::resolve(Some(&dll), HUME_M, MAIN_BYTE, None, false, SKIRT)
                .expect("Hume M has a battle block");
        assert_eq!(one_hand.main, 9672 + u32::from(MAIN_BYTE));
        assert_eq!(one_hand.off_hand, None);
        assert_eq!(one_hand.skirt_battle, Some(9928 + u32::from(MAIN_BYTE)));
        assert_eq!(one_hand.skirt_off_hand, None);

        let two_hand =
            BattleMotionBlocks::resolve(Some(&dll), HUME_M, MAIN_BYTE, Some(1), true, TROUSERS)
                .expect("Hume M has a battle block");
        assert_eq!(two_hand.main, 40815 + u32::from(MAIN_BYTE));
        assert_eq!(two_hand.off_hand, Some(40431 + 1));
        assert_eq!(two_hand.skirt_battle, Some(40943 + u32::from(MAIN_BYTE)));
        assert_eq!(two_hand.skirt_off_hand, Some(40559 + 1));

        // A sub weapon that is not a second weapon keeps the single-wield selection whatever its byte.
        let shield =
            BattleMotionBlocks::resolve(Some(&dll), HUME_M, MAIN_BYTE, Some(1), false, SKIRT)
                .expect("Hume M has a battle block");
        assert_eq!(shield, one_hand);

        // A dual wielder whose sub byte is unset takes the dual-wield main block and no off-hand block.
        let unset_sub = BattleMotionBlocks::resolve(
            Some(&dll),
            HUME_M,
            MAIN_BYTE,
            Some(ffxi_dat::cib::CIB_UNSET),
            true,
            TROUSERS,
        )
        .expect("Hume M has a battle block");
        assert_eq!(unset_sub.main, two_hand.main);
        assert_eq!(unset_sub.off_hand, None);
        assert_eq!(unset_sub.skirt_battle, two_hand.skirt_battle);
        assert_eq!(unset_sub.skirt_off_hand, None);

        // Without the DLL the loader keeps its pre-table behaviour: race base only.
        let no_dll = BattleMotionBlocks::resolve(None, HUME_M, MAIN_BYTE, Some(1), true, SKIRT)
            .expect("the fallback block exists for a PC race");
        assert_eq!(no_dll.main, 9672 + u32::from(MAIN_BYTE));
        assert_eq!(no_dll.off_hand, None);
        assert_eq!(no_dll.skirt_battle, None);
        assert_eq!(no_dll.skirt_off_hand, None);
    }

    #[test]
    fn only_a_dual_wielder_adds_a_block_for_motion_class_zero() {
        let blocks = |main| {
            Some(BattleMotionBlocks {
                main,
                off_hand: None,
                skirt_battle: None,
                skirt_off_hand: None,
            })
        };
        let file = BattleMotionBlocks::weapon_main_file;
        assert_eq!(file(blocks(40815), true, 9672, 0), Some(40815));
        assert_eq!(file(blocks(40818), true, 9672, 3), Some(40818));
        assert_eq!(file(blocks(9672), false, 9672, 0), None);
        assert_eq!(file(blocks(9675), false, 9672, 3), Some(9675));
        assert_eq!(file(None, false, 9672, 3), Some(9675));
        assert_eq!(file(None, false, 9672, 0), None);
        assert_eq!(
            file(blocks(41070), true, 9672, ffxi_dat::cib::CIB_UNSET),
            None
        );
    }

    #[test]
    fn battle_idle_resolves_for_every_pc_race_when_dats_available() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for skel in [7072u32, 10248, 13424, 16600, 19776, 23176, 26352] {
            let anim =
                battle_idle_anim_for_skel(&root, skel).expect("battle-idle MO2 missing for skel");
            assert!(
                anim.frames > 0,
                "skel {skel}: btl MO2 has zero frames — parse drift?"
            );
        }
    }

    #[test]
    fn run_anim_resolves_for_every_pc_race_when_dats_available() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for skel in [7072u32, 10248, 13424, 16600, 19776, 23176, 26352] {
            let anim = run_anim_for_skel(&root, skel).expect("casual run MO2 missing for skel");
            assert!(anim.frames > 0, "skel {skel}: run MO2 has zero frames");
        }
    }

    #[test]
    fn is_moving_reads_latch_not_raw_speed() {
        let mut m = EntityMotion::default();
        m.by_id.insert(
            1,
            MotionSample {
                moving: true,
                speed: 0.0,
                ..Default::default()
            },
        );
        m.by_id.insert(
            2,
            MotionSample {
                moving: false,
                speed: 9.0,
                ..Default::default()
            },
        );
        assert!(
            m.is_moving(1),
            "latched-moving animates even at instant speed 0"
        );
        assert!(
            !m.is_moving(2),
            "latched-idle stays idle even at instant speed 9"
        );
        assert!(!m.is_moving(99), "unknown id should not animate");
    }

    #[test]
    #[allow(clippy::assertions_on_constants)]
    fn move_hysteresis_enter_exit_and_hold() {
        assert!(
            EntityMotion::MOVE_EXIT < EntityMotion::MOVE_ENTER,
            "there must be a genuine hold band"
        );
        let mid = 0.5 * (EntityMotion::MOVE_EXIT + EntityMotion::MOVE_ENTER);

        assert!(!EntityMotion::apply_move_hysteresis(
            false,
            EntityMotion::MOVE_EXIT
        ));
        assert!(
            !EntityMotion::apply_move_hysteresis(false, mid),
            "idle holds in band"
        );
        assert!(EntityMotion::apply_move_hysteresis(
            false,
            EntityMotion::MOVE_ENTER + 0.1
        ));

        assert!(
            EntityMotion::apply_move_hysteresis(true, mid),
            "moving holds in band"
        );
        assert!(EntityMotion::apply_move_hysteresis(
            true,
            EntityMotion::MOVE_ENTER + 0.1
        ));
        assert!(!EntityMotion::apply_move_hysteresis(
            true,
            EntityMotion::MOVE_EXIT - 0.01
        ));
        assert!(!EntityMotion::apply_move_hysteresis(true, 0.0));
    }

    #[test]
    #[allow(clippy::assertions_on_constants)]
    fn walk_run_boundary_is_sane() {
        assert!(EntityMotion::MOVE_EXIT < WALK_RUN_BOUNDARY);
        assert!(
            WALK_RUN_BOUNDARY < 5.0,
            "a base-run actor must NOT be classed as walking"
        );
        assert!(!infers_walk_gait(0.0), "stationary is not walking");
        assert!(infers_walk_gait(1.5), "slow mover walks");
        assert!(!infers_walk_gait(6.0), "runner runs, not walks");
    }

    /// A dirty chase sample: rendered at `rendered`, wire target at `server`, the measured
    /// inter-update interval `age` seconds, and a speed byte (speed_base set equal so the walk
    /// divisor applies). Mirrors what observe() leaves behind after consuming a moved update:
    /// last_interval holds the measured gap, sample_age is back to zero, the arrival segment is
    /// running (clock already zeroed by seed), and wire_jump_sq holds what this update moved in
    /// XZ (Y excluded: it must not inflate the band's jump).
    fn chase_sample(server: Vec3, rendered: Vec3, age: f32, speed_byte: u8) -> PredictSample {
        let mut s = PredictSample::seed(rendered, 0, speed_byte, speed_byte, Mover::Server);
        s.segment_started = true;
        let dxw = server.x - rendered.x;
        let dzw = server.z - rendered.z;
        s.wire_jump_sq = dxw * dxw + dzw * dzw;
        s.server_pos = server;
        s.last_interval = age;
        s.sample_dirty = true;
        s
    }

    /// A dirty sample with distinct speed/speed_base bytes so the run/walk divisor is chosen by
    /// `speed > speed_base` (the gait rule), not by a fixed walk assumption.
    fn chase_sample_gait(
        server: Vec3,
        rendered: Vec3,
        age: f32,
        speed_byte: u8,
        base_byte: u8,
    ) -> PredictSample {
        let mut s = PredictSample::seed(rendered, 0, speed_byte, base_byte, Mover::Server);
        s.segment_started = true;
        let dxw = server.x - rendered.x;
        let dzw = server.z - rendered.z;
        s.wire_jump_sq = dxw * dxw + dzw * dzw;
        s.server_pos = server;
        s.last_interval = age;
        s.sample_dirty = true;
        s
    }

    #[test]
    fn expected_step_uses_the_lsb_divisors() {
        // walk (speed <= speed_base): /40; run (speed > speed_base): /50, per
        // CPathFind::StepTo in vendor/server/src/map/ai/helpers/pathfind/pathfind.cpp.
        assert!(
            (expected_step_yalms(40, 40) - 1.0).abs() < 1e-6,
            "walk step = 40/40"
        );
        assert!(
            (expected_step_yalms(40, 39) - 0.8).abs() < 1e-6,
            "run step = 40/50"
        );
        assert!(
            expected_step_yalms(120, 120) > expected_step_yalms(120, 119),
            "a faster byte steps further per tick"
        );
    }

    #[test]
    fn prediction_band_normal_within_one_step() {
        let mut s = chase_sample(Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO, 0.4, 40);
        advance_prediction(&mut s, 1.0 / 60.0, true);
        assert_eq!(s.last_update.unwrap().band, SnapBand::Normal);
        assert!(
            (s.rendered_pos.x - 1.0).abs() > 1e-3,
            "a Normal band chases rather than snapping: {}",
            s.rendered_pos.x
        );
    }

    #[test]
    fn prediction_band_stretch_between_one_and_two_steps() {
        let mut s = chase_sample(Vec3::new(1.5, 0.0, 0.0), Vec3::ZERO, 0.4, 40);
        advance_prediction(&mut s, 1.0 / 60.0, true);
        assert_eq!(s.last_update.unwrap().band, SnapBand::Stretch);
        assert!(
            (s.rendered_pos.x - 1.5).abs() > 1e-3,
            "a Stretch band chases rather than snapping: {}",
            s.rendered_pos.x
        );
    }

    #[test]
    fn prediction_band_pop_beyond_two_steps_snaps_xz() {
        let mut s = chase_sample(Vec3::new(3.0, 0.0, 0.0), Vec3::ZERO, 0.4, 40);
        let (pos, _) = advance_prediction(&mut s, 1.0 / 60.0, true);
        assert_eq!(s.last_update.unwrap().band, SnapBand::Pop);
        assert_eq!(pos.x, 3.0, "a Pop band snaps XZ onto the server position");
    }

    #[test]
    fn prediction_stale_gap_resets_the_ring_and_tweens() {
        let mut s = chase_sample(Vec3::new(0.5, 0.0, 0.0), Vec3::ZERO, 10.0, 40);
        advance_prediction(&mut s, 1.0 / 60.0, true);
        assert_eq!(
            s.last_update.unwrap().band,
            SnapBand::Normal,
            "a one-step move after a long idle is Normal"
        );
        assert!(
            s.rendered_pos.x > 1e-3,
            "a stale one-step move chases rather than snapping: {}",
            s.rendered_pos.x
        );
        let ring_max = s.sample_intervals.iter().copied().fold(0.0f32, f32::max);
        assert!(
            (ring_max - EntityPrediction::TICK_SECS).abs() < 1e-6,
            "the stale gap reset the ring to its seed: {ring_max}"
        );
        assert!(
            (s.segment_duration
                - EntityPrediction::TICK_SECS * EntityPrediction::INTERVAL_HEADROOM)
                .abs()
                < 1e-6,
            "the budget is one tick plus headroom again: {}",
            s.segment_duration
        );
    }

    #[test]
    fn prediction_normal_band_tolerates_the_float_boundary() {
        let mut s = chase_sample(Vec3::new(1.0004, 0.0, 0.0), Vec3::ZERO, 0.4, 40);
        advance_prediction(&mut s, 1.0 / 60.0, true);
        assert_eq!(
            s.last_update.unwrap().band,
            SnapBand::Normal,
            "ratio 1.0004 is inside the float-boundary epsilon"
        );

        let mut s = chase_sample(Vec3::new(1.002, 0.0, 0.0), Vec3::ZERO, 0.4, 40);
        advance_prediction(&mut s, 1.0 / 60.0, true);
        assert_eq!(
            s.last_update.unwrap().band,
            SnapBand::Stretch,
            "ratio 1.002 is past the epsilon"
        );
    }

    #[test]
    fn prediction_y_assigns_server_directly() {
        // Y is fully server-resolved (vendor/server/src/map/ai/helpers/pathfind/pathfind.cpp
        // CPathFind::StepTo walks it along the slope and
        // snaps it onto target.y on arrival): it lands on server.y in one update with no exp
        // smoothing. A floor-height change must not inflate the XZ jump into a Pop either.
        let mut s = chase_sample(Vec3::new(1.0, 5.0, 0.0), Vec3::new(0.0, 0.0, 0.0), 0.4, 40);
        advance_prediction(&mut s, 1.0 / 60.0, true);
        assert_eq!(
            s.rendered_pos.y, 5.0,
            "Y is assigned directly from the server"
        );
        assert_eq!(s.last_update.unwrap().band, SnapBand::Normal);
    }

    /// A minimal app running the prediction tween and the per-frame remote grounding against a
    /// single slab floor at `floor_y` (x/z in -4..4).
    fn grounding_app(floor_y: f32) -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EntityPrediction>()
            .init_resource::<crate::cutscene_actor_state::CutsceneActorState>()
            .insert_resource(MotionProbe::init())
            .insert_resource(kuluu_render_gfx::dat_mzb::MzbCollisionGeometry::from_block(
                kuluu_render_gfx::dat_mzb::ground_tests::slab_block(&[(floor_y, Vec3::Y)]),
            ))
            .add_systems(
                Update,
                (predict_entities_system, ground_remote_movers_system).chain(),
            );
        app
    }

    fn spawn_remote_mob(app: &mut App, id: u32) -> Entity {
        app.world_mut()
            .spawn((
                WorldEntity {
                    id,
                    act_index: 1,
                    kind: EntityKind::Mob,
                },
                Transform::default(),
            ))
            .id()
    }

    /// 60 fps render frames spanning the settle gap the grounding tests leave between
    /// server confirms: one and a quarter AI ticks, a measured inter-update interval that
    /// keeps the segment budget ahead of the mid-tween probes that follow it.
    const AI_TICK_FRAMES: usize = 30;

    fn tick_frames(app: &mut App, frames: usize) {
        for _ in 0..frames {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
    }

    #[test]
    fn grounded_remote_mover_rides_the_collision_mesh() {
        let mut app = grounding_app(2.0);
        let mob = spawn_remote_mob(&mut app, 900);
        app.world_mut().resource_mut::<EntityPrediction>().observe(
            900,
            Vec3::new(0.5, 1.5, 0.0),
            0,
            40,
            40,
        );
        tick_frames(&mut app, 5);
        let t = app.world().get::<Transform>(mob).unwrap();
        assert!(
            (t.translation.y - 2.0).abs() < 1e-4,
            "mesh Y, not the wire Y"
        );
        assert_ne!(t.translation.y, 1.5);
        assert!((t.translation.x - 0.5).abs() < 1e-4);
    }

    #[test]
    fn grounding_runs_on_the_tweened_intermediate_position() {
        let mut app = grounding_app(2.0);
        let mob = spawn_remote_mob(&mut app, 901);
        app.world_mut().resource_mut::<EntityPrediction>().observe(
            901,
            Vec3::new(0.0, 1.5, 0.0),
            0,
            40,
            40,
        );
        tick_frames(&mut app, AI_TICK_FRAMES);
        app.world_mut().resource_mut::<EntityPrediction>().observe(
            901,
            Vec3::new(1.5, 1.5, 0.0),
            0,
            40,
            40,
        );
        let mut next = 0;
        for offset in [2usize, 8, 16] {
            tick_frames(&mut app, offset - next);
            next = offset;
            let t = app.world().get::<Transform>(mob).unwrap();
            assert!(
                (0.0..1.5).contains(&t.translation.x),
                "frame +{offset}: mid-tween, x={}",
                t.translation.x
            );
            assert!(
                (t.translation.y - 2.0).abs() < 1e-4,
                "frame +{offset}: grounded on the interpolated XZ"
            );
        }
        tick_frames(&mut app, 60);
        let t = app.world().get::<Transform>(mob).unwrap();
        assert!(
            (t.translation.x - 1.5).abs() < 1e-4,
            "arrived at the confirmed endpoint"
        );
        assert!((t.translation.y - 2.0).abs() < 1e-4);
    }

    #[test]
    fn off_mesh_remote_mover_keeps_server_y() {
        let mut app = grounding_app(2.0);
        let mob = spawn_remote_mob(&mut app, 902);
        app.world_mut().resource_mut::<EntityPrediction>().observe(
            902,
            Vec3::new(100.0, 1.5, 0.0),
            0,
            40,
            40,
        );
        tick_frames(&mut app, 5);
        let t = app.world().get::<Transform>(mob).unwrap();
        assert!(
            (t.translation.y - 1.5).abs() < 1e-6,
            "server Y kept off-mesh"
        );
        assert!((t.translation.x - 100.0).abs() < 1e-4);
    }

    /// Bastok Mines Mandragora: the server places it on a crate NPC, above the street floor,
    /// and its 0x00E updates set Flags0 bit 15. The reference draws it at server Y.
    #[test]
    fn a_server_height_update_keeps_server_y_until_an_update_clears_it() {
        let mut app = grounding_app(2.0);
        let mob = spawn_remote_mob(&mut app, 904);
        let entity = |keeps_server_height: bool| -> kuluu_snapshot::Entity {
            serde_json::from_value(serde_json::json!({
                "id": 904, "act_index": 1, "kind": "mob", "name": null,
                "pos": {"x": 0.5, "y": 1.5, "z": 0.0}, "heading": 0, "hp_pct": 100,
                "bt_target_id": 0,
                "position_update": {"counter": 1, "previous_counter": null, "revision": 1,
                    "keeps_server_height": keeps_server_height},
            }))
            .unwrap()
        };
        let mut table = kuluu_render_core::entity_table::EntityTable::default();
        table.upsert(&entity(true));
        app.insert_resource(table);
        app.world_mut().resource_mut::<EntityPrediction>().observe(
            904,
            Vec3::new(0.5, 1.5, 0.0),
            0,
            40,
            40,
        );
        tick_frames(&mut app, 5);
        let y = app.world().get::<Transform>(mob).unwrap().translation.y;
        assert!((y - 1.5).abs() < 1e-6, "server Y kept, not the floor: {y}");

        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&entity(false));
        tick_frames(&mut app, 1);
        let y = app.world().get::<Transform>(mob).unwrap().translation.y;
        assert!(
            (y - 2.0).abs() < 1e-4,
            "a clear bit snaps to the floor: {y}"
        );
    }

    #[test]
    fn living_flying_remote_mover_grounds() {
        let mut app = grounding_app(2.0);
        let mob = spawn_remote_mob(&mut app, 903);
        let skeleton = ffxi_dat::skel::Skeleton {
            id: ffxi_dat::datid::DatId::from_name(b"skel"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let child = app
            .world_mut()
            .spawn(
                crate::ffxi_actor_render::render_actor_with_movement_for_test(
                    skeleton,
                    Vec::new(),
                    ffxi_dat::cib::MovementType::Flying,
                ),
            )
            .id();
        app.world_mut().entity_mut(mob).add_child(child);
        app.world_mut().resource_mut::<EntityPrediction>().observe(
            903,
            Vec3::new(0.5, 1.5, 0.0),
            0,
            40,
            40,
        );
        tick_frames(&mut app, 5);
        let t = app.world().get::<Transform>(mob).unwrap();
        assert!(
            (t.translation.y - 2.0).abs() < 1e-6,
            "a Flying model stands on the slab, not at the wire Y: {}",
            t.translation.y
        );
        assert!((t.translation.x - 0.5).abs() < 1e-4);
    }

    #[test]
    fn dead_flying_remote_mover_grounds() {
        let mut app = grounding_app(2.0);
        let mob = spawn_remote_mob(&mut app, 904);
        let skeleton = ffxi_dat::skel::Skeleton {
            id: ffxi_dat::datid::DatId::from_name(b"skel"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let child = app
            .world_mut()
            .spawn(
                crate::ffxi_actor_render::render_actor_with_movement_for_test(
                    skeleton,
                    Vec::new(),
                    ffxi_dat::cib::MovementType::Flying,
                ),
            )
            .id();
        app.world_mut().entity_mut(mob).add_child(child);
        app.world_mut()
            .entity_mut(child)
            .insert(crate::defeat_latch::DeadFromAction::default());
        app.world_mut().resource_mut::<EntityPrediction>().observe(
            904,
            Vec3::new(0.5, 1.5, 0.0),
            0,
            40,
            40,
        );
        tick_frames(&mut app, 1);
        let t = app.world().get::<Transform>(mob).unwrap();
        assert!(
            (t.translation.y - 2.0).abs() < 1e-6,
            "a dead flyer grounds on the slab, not its hover Y: {}",
            t.translation.y
        );
    }

    /// A walking rider's floor tilts its mount: the mount actor has no motion sample of its
    /// own, so it takes the normal under the rider.
    #[test]
    fn a_mount_actor_takes_the_floor_normal_under_its_rider() {
        const RIDER: u32 = 905;
        let slope = Vec3::new(0.3, 0.954, 0.0).normalize();
        let mut app = App::new();
        app.init_resource::<crate::scene::TrackedEntities>()
            .insert_resource(kuluu_render_gfx::dat_mzb::MzbCollisionGeometry::from_block(
                kuluu_render_gfx::dat_mzb::ground_tests::slab_block(&[(2.0, slope)]),
            ))
            .add_systems(Update, ground_mount_actors_system);
        let rider = spawn_remote_mob(&mut app, RIDER);
        app.world_mut()
            .entity_mut(rider)
            .insert(Transform::from_xyz(0.5, 2.0, 0.0));
        let mount_id = crate::scene::mount_actor_id(RIDER);
        let mount = spawn_remote_mob(&mut app, mount_id);
        let skeleton = ffxi_dat::skel::Skeleton {
            id: ffxi_dat::datid::DatId::from_name(b"skel"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let child = app
            .world_mut()
            .spawn((
                crate::ffxi_actor_render::render_actor_with_movement_for_test(
                    skeleton,
                    Vec::new(),
                    ffxi_dat::cib::MovementType::Large,
                ),
                GlobalTransform::default(),
            ))
            .id();
        app.world_mut().entity_mut(mount).add_child(child);
        let mut tracked = app
            .world_mut()
            .resource_mut::<crate::scene::TrackedEntities>();
        tracked.by_id.insert(RIDER, rider);
        tracked.by_id.insert(mount_id, mount);
        app.update();
        let actor = app
            .world()
            .get::<crate::ffxi_actor_render::FfxiRenderActor>(child)
            .unwrap();
        let up = actor.floor_normal_for_test().expect("a floor normal");
        let want = crate::ffxi_actor_render::ffxi_to_bevy_basis().inverse() * slope;
        assert!(up.abs_diff_eq(want, 1e-5), "{up} is not {want}");
    }

    #[test]
    fn prediction_chase_paces_to_packet_cadence() {
        let mut p = EntityPrediction::default();
        p.observe(1, Vec3::ZERO, 0, 40, 40);
        for _ in 0..24 {
            advance_prediction(p.by_id.get_mut(&1).unwrap(), 1.0 / 60.0, true);
        }
        p.observe(1, Vec3::new(1.5, 0.0, 0.0), 0, 40, 40);
        let s = p.by_id.get_mut(&1).unwrap();
        assert!(s.sample_dirty, "the moved update is pending consumption");
        let ring_max = s.sample_intervals.iter().copied().fold(0.0f32, f32::max);
        assert!(
            (ring_max - 0.4).abs() < 1e-3,
            "the measured interval is in the ring: {ring_max}"
        );
        assert!(
            (s.segment_duration - ring_max * EntityPrediction::INTERVAL_HEADROOM).abs() < 1e-6,
            "budget = widest recent interval plus headroom: {}",
            s.segment_duration
        );
        let dt = 1.0 / 60.0;
        advance_prediction(s, dt, true);
        assert_eq!(
            s.last_update.unwrap().band,
            SnapBand::Stretch,
            "a 1.5 yalms jump is between one and two walk steps"
        );
        let gap_after = (s.server_pos.x - s.rendered_pos.x).abs();
        let expected_gap = 1.5 * (1.0 - dt / s.segment_duration);
        assert!(
            (gap_after - expected_gap).abs() < 1e-4,
            "closes at jump/budget per frame: {} vs {expected_gap}",
            gap_after
        );
    }

    #[test]
    fn prediction_run_gait_bands_off_the_run_step() {
        let mut walker = chase_sample(Vec3::new(1.7, 0.0, 0.0), Vec3::ZERO, 0.4, 40);
        advance_prediction(&mut walker, 1.0 / 60.0, true);
        assert_eq!(
            walker.last_update.unwrap().band,
            SnapBand::Stretch,
            "a 1.7 yalms jump is between one and two walk steps"
        );

        let mut runner = chase_sample_gait(Vec3::new(1.7, 0.0, 0.0), Vec3::ZERO, 0.4, 40, 39);
        advance_prediction(&mut runner, 1.0 / 60.0, true);
        let run_step = expected_step_yalms(40, 39);
        assert!((run_step - 0.8).abs() < 1e-6);
        assert_eq!(
            runner.last_update.unwrap().band,
            SnapBand::Pop,
            "the same jump is beyond two /50 run steps"
        );
    }

    #[test]
    fn prediction_chase_never_overshoots_the_target() {
        let mut s = chase_sample(Vec3::new(1.5, 0.0, 0.0), Vec3::ZERO, 0.4, 40);
        for _ in 0..600 {
            advance_prediction(&mut s, 1.0 / 60.0, true);
            assert!(
                s.rendered_pos.x <= 1.5 + 1e-6,
                "chase must not run past the target: {}",
                s.rendered_pos.x
            );
        }
    }

    #[test]
    fn prediction_chase_arrives_exactly_and_reports_idle() {
        let mut s = chase_sample(Vec3::new(1.5, 0.0, 0.0), Vec3::ZERO, 0.4, 40);
        let dt = 1.0 / 60.0;
        for _ in 0..600 {
            if !s.is_chasing() {
                break;
            }
            advance_prediction(&mut s, dt, true);
        }
        assert!(
            !s.is_chasing(),
            "the chase reports idle once it reaches the target"
        );
        let arrived = s.rendered_pos.x;
        assert!(
            (arrived - 1.5).abs() < 1e-3,
            "idle means on target: {arrived}"
        );
        for _ in 0..60 {
            advance_prediction(&mut s, dt, true);
        }
        assert!(!s.is_chasing());
        assert!(
            (s.rendered_pos.x - arrived).abs() < 1e-3,
            "stays put: {arrived} -> {}",
            s.rendered_pos.x
        );
    }

    #[test]
    fn prediction_keeps_chasing_between_updates() {
        let mut s = chase_sample(Vec3::new(1.5, 0.0, 0.0), Vec3::ZERO, 0.4, 40);
        advance_prediction(&mut s, 1.0 / 60.0, true);
        let dt = 1.0 / 60.0;
        for _ in 0..14 {
            advance_prediction(&mut s, dt, true);
        }
        assert_eq!(s.idle_frames, 14, "frames without an update count");
        let expected_x = 1.5 * (0.25 / s.segment_duration);
        assert!(
            (s.rendered_pos.x - expected_x).abs() < 1e-3,
            "closes at jump/budget between updates: {} vs {expected_x}",
            s.rendered_pos.x
        );
        for _ in 0..45 {
            advance_prediction(&mut s, dt, true);
        }
        assert_eq!(s.idle_frames, 59);
        assert!(
            (s.rendered_pos.x - 1.5).abs() < 1e-4,
            "arrived on target: {}",
            s.rendered_pos.x
        );
    }

    #[test]
    fn is_chasing_holds_across_the_arrival_segment() {
        let mut s = chase_sample(Vec3::new(0.02, 0.0, 0.0), Vec3::ZERO, 0.4, 40);
        let dt = 1.0 / 60.0;
        advance_prediction(&mut s, dt, true);
        assert!(
            s.segment_elapsed < s.segment_duration,
            "the segment extends past this frame"
        );
        let mut held = false;
        for _ in 0..240 {
            advance_prediction(&mut s, dt, true);
            let on_target = (s.rendered_pos.x - 0.02).abs() < 1e-3;
            if on_target && s.segment_elapsed < s.segment_duration {
                held = true;
                break;
            }
        }
        assert!(held, "the entity sat on target inside its arrival segment");
        assert!(s.is_chasing(), "the moving flag holds across a late packet");
        for _ in 0..240 {
            advance_prediction(&mut s, dt, true);
            if !s.is_chasing() {
                break;
            }
        }
        assert!(!s.is_chasing(), "idle once the segment lapses");
    }

    #[test]
    fn prediction_heading_eases_toward_the_target() {
        let mut s = PredictSample::seed(Vec3::ZERO, 0, 40, 40, Mover::Server);
        let start = s.rendered_heading_rad;
        s.target_heading = 16;
        let target = heading_to_rad(16);
        assert!(
            (start - target).abs() > f32::EPSILON,
            "the test needs a real heading change"
        );
        let dist = |h: f32| {
            let mut d = (target - h).rem_euclid(std::f32::consts::TAU);
            if d > std::f32::consts::PI {
                d -= std::f32::consts::TAU;
            }
            d.abs()
        };
        advance_prediction(&mut s, 1.0 / 60.0, true);
        assert_ne!(
            s.rendered_heading_rad, target,
            "the first frame must not snap the heading"
        );
        assert!(
            dist(s.rendered_heading_rad) < dist(start),
            "heading moves toward the target"
        );
        for _ in 0..600 {
            advance_prediction(&mut s, 1.0 / 60.0, true);
        }
        assert!(
            dist(s.rendered_heading_rad) < 1e-3,
            "converges on the target heading"
        );
    }

    #[test]
    fn prediction_heading_half_turn_eases_left() {
        // Reference observation (Bead kuluu-next-4fpc): a 0 to 128 heading jump turns left
        // through heading 192, and 64 to 192 turns left through heading 0. The exact half-turn
        // delta is -PI, so the eased heading moves below its start.
        for (start, target) in [(0u8, 128u8), (64, 192)] {
            let mut s = PredictSample::seed(Vec3::ZERO, start, 40, 40, Mover::Server);
            s.target_heading = target;
            let start_rad = s.rendered_heading_rad;
            advance_prediction(&mut s, 1.0 / 60.0, true);
            assert!(
                s.rendered_heading_rad < start_rad,
                "{start}->{target}: a half-turn eases toward decreasing heading"
            );
        }
        let mut right = PredictSample::seed(Vec3::ZERO, 0, 40, 40, Mover::Server);
        right.target_heading = 64;
        advance_prediction(&mut right, 1.0 / 60.0, true);
        assert!(
            right.rendered_heading_rad > 0.0,
            "a quarter turn still eases right"
        );
    }

    #[test]
    fn heading_turn_direction_matches_the_half_turn_rule() {
        assert_eq!(heading_turn_direction(0, 128), Some(TurnDirection::Left));
        assert_eq!(heading_turn_direction(64, 192), Some(TurnDirection::Left));
        assert_eq!(heading_turn_direction(0, 127), Some(TurnDirection::Right));
        assert_eq!(heading_turn_direction(0, 33), Some(TurnDirection::Right));
        assert_eq!(heading_turn_direction(0, 192), Some(TurnDirection::Left));
        assert_eq!(heading_turn_direction(0, 32), None);
        assert_eq!(heading_turn_direction(0, 224), None);
    }

    /// Port of vendor/server/src/common/utils.cpp worldAngle (pinned vendor/server), byte for
    /// byte: f32 math, truncating i16 cast, double-mod into [0, 256). The 0.1 yalms gate is the
    /// XZ form of utils.h isWithinDistance(A, B, 0.1f, true); A.rotation is assumed 0 here.
    /// Inputs are Bevy-space positions: ffxi_to_bevy maps (lsb.x, lsb.z) to (x, -z), so the LSB
    /// horizontal delta this formula needs is (dx, -dz). Feeding a raw Bevy delta would compute
    /// the mirrored byte.
    fn world_angle_byte(a: Vec3, b: Vec3) -> u8 {
        let dx = b.x - a.x;
        let dz_lsb = -(b.z - a.z);
        if dx * dx + dz_lsb * dz_lsb <= 0.1 * 0.1 {
            return 0;
        }
        let radians = dz_lsb.atan2(dx);
        let raw = (radians * -(128.0 / std::f32::consts::PI)) as i16;
        ((raw % 256 + 256) % 256) as u8
    }

    /// Bevy forward to wire ground plane: ffxi_to_bevy maps (wx, wy) to (x, -z), so the inverse
    /// of a Bevy direction (f.x, f.z) is the wire direction (f.x, -f.z).
    fn bevy_forward_to_wire(f: Vec3) -> Vec2 {
        Vec2::new(f.x, -f.z)
    }

    #[test]
    fn heading_forward_points_along_the_world_angle_direction() {
        // For a grid of Bevy-space displacements, the byte LSB would write for a -> b must make
        // kuluu's forward point from a toward b in wire space. One quantization step is 1.4 deg,
        // so even an off-by-one byte passes dot > 0.99; a convention error (a quarter turn) fails
        // by ~90. The want vector is the true wire delta: ffxi_to_bevy maps (lsb.x, lsb.z) to
        // (x, -z), so a Bevy step (dx, dz) is the wire step (dx, -dz).
        let origin = Vec3::ZERO;
        for dx in [-4.0f32, -1.5, 0.7, 2.0, 4.0] {
            for dz in [-4.0f32, -2.0, -0.5, 1.5, 3.0] {
                if dx.abs() < 1e-6 && dz.abs() < 1e-6 {
                    continue;
                }
                let byte = world_angle_byte(origin, Vec3::new(dx, 0.0, dz));
                let wire_fwd = bevy_forward_to_wire(heading_forward(byte));
                let want = Vec2::new(dx, -dz).normalize();
                assert!(
                    wire_fwd.dot(want) > 0.99,
                    "a->b ({dx}, {dz}): byte {byte} points the wrong way"
                );
            }
        }
    }

    /// Yaws of the reference's rendered facing and the 0x015 byte it sent with each
    /// (San d'Oria Mog House, pin 4cb22de, kuluu-next-0cy.38).
    #[test]
    fn facing_byte_truncates_as_the_reference_position_update_does() {
        for (yaw, byte) in [
            (-1.0061, 215),
            (-0.9822, 215),
            (-0.9811, 216),
            (-0.8920, 219),
            (-1.6483, 188),
        ] {
            assert_eq!(facing_byte_for_yaw(yaw), byte, "yaw {yaw}");
        }
        for byte in 0..=u8::MAX {
            assert_eq!(facing_byte_for_yaw(heading_to_rad(byte)), byte);
        }
    }

    #[test]
    fn heading_byte_round_trips_within_one_step() {
        // Encoding kuluu's forward for byte b through the ported worldAngle must land on b or a
        // neighbor: LSB's own truncating i16 cast quantizes to 256 steps, so exact identity is
        // not what the pinned formula gives; a convention error would show up as a constant
        // offset (a quarter turn is 64 bytes). heading_forward(b) is Bevy space, which is what
        // world_angle_byte expects.
        for b in 0u8..=255 {
            let got = world_angle_byte(Vec3::ZERO, heading_forward(b));
            let diff = ((got as i32 - b as i32 + 128) % 256 + 256) % 256 - 128;
            assert!(diff.abs() <= 1, "byte {b} encodes back to {got}");
        }
    }

    #[test]
    fn heading_forward_matches_step_to_travel_direction() {
        // CPathFind::StepTo (pinned vendor/server) moves a mob by (cosf(radians), sinf(radians))
        // with radians = (1 - rotation / 256) * 2 * PI: kuluu's wire-space forward for the same
        // byte must be that exact direction. This is LSB's own decode of its own byte, so it
        // proves the basis without going through worldAngle's quantization.
        for b in 0u8..=255 {
            let radians = (1.0 - b as f32 / 256.0) * std::f32::consts::TAU;
            let step_dir = Vec2::new(radians.cos(), radians.sin()).normalize();
            let wire_fwd = bevy_forward_to_wire(heading_forward(b));
            assert!(
                wire_fwd.dot(step_dir) > 1.0 - 1e-6,
                "byte {b}: kuluu forward is not StepTo's travel direction"
            );
        }
    }

    #[test]
    fn pos_heading_applies_on_the_same_snapshot_as_position() {
        // LSB writes the rotation byte and the position in one POS block: CPathFind::LookAt sets
        // loc.p.rotation, then updatemask |= UPDATE_POS. A remote actor receiving a POS update
        // with the byte for its travel direction must start facing that direction on the same
        // frame: observe() stores target_heading together with the position and
        // advance_prediction eases toward it immediately (no one-snapshot lag). The assertions
        // read the actor's actual Transform, not just the prediction resource.
        let mut app = grounding_app(0.0);
        let mob = spawn_remote_mob(&mut app, 950);
        app.world_mut()
            .resource_mut::<EntityPrediction>()
            .observe(950, Vec3::ZERO, 128, 40, 40);
        tick_frames(&mut app, 60);

        let a = Vec3::new(1.0, 0.0, 2.0);
        let b = Vec3::new(5.0, 0.0, 9.0);
        let byte = world_angle_byte(a, b);
        let target = heading_to_rad(byte);
        let dist = |h: f32| {
            let mut d = (target - h).rem_euclid(std::f32::consts::TAU);
            if d > std::f32::consts::PI {
                d -= std::f32::consts::TAU;
            }
            d.abs()
        };

        let before_h = app.world().resource::<EntityPrediction>().by_id[&950].rendered_heading_rad;
        let t_before = *app.world().get::<Transform>(mob).unwrap();

        app.world_mut()
            .resource_mut::<EntityPrediction>()
            .observe(950, a, byte, 40, 40);
        tick_frames(&mut app, 1);

        let t_after = *app.world().get::<Transform>(mob).unwrap();
        assert!(
            t_after.translation.distance(t_before.translation) > 1e-6,
            "the position update must move the actor on the same frame"
        );
        assert!(
            t_after.translation.distance(a) < t_before.translation.distance(a),
            "the tween closes the gap toward the new server position on the first frame"
        );
        let after_h = app.world().resource::<EntityPrediction>().by_id[&950].rendered_heading_rad;
        assert!(
            dist(after_h) < dist(before_h),
            "the first frame after the POS update already turns toward the travel direction"
        );

        tick_frames(&mut app, 240);
        let settled = *app.world().get::<Transform>(mob).unwrap();
        let yaw = 2.0 * settled.rotation.y.atan2(settled.rotation.w);
        assert!(
            dist(-yaw) < 1e-3,
            "the actor ends facing its travel direction (rotation is from_rotation_y(-heading))"
        );
    }

    #[test]
    fn prediction_static_actor_does_not_drift() {
        let anchor = Vec3::new(3.0, 1.0, 2.0);
        let mut s = PredictSample::seed(anchor, 64, 0, 0, Mover::Server);
        for _ in 0..60 {
            advance_prediction(&mut s, 1.0 / 30.0, true);
        }
        assert!(
            (s.rendered_pos - anchor).length() < 0.05,
            "stays put: {:?}",
            s.rendered_pos
        );
    }

    #[test]
    fn a_height_only_report_moves_the_actor_without_a_walk() {
        for mover in [Mover::Server, Mover::Client { mounted: false }] {
            let mut p = EntityPrediction::default();
            p.observe_moved_by(7, Vec3::new(1.0, 0.0, 2.0), 10, 40, 40, mover);
            p.observe_moved_by(7, Vec3::new(1.0, 0.2, 2.0), 10, 40, 40, mover);
            let s = p.by_id[&7];
            assert!(!s.is_chasing(), "{mover:?} starts no walk");
            assert!(!s.sample_dirty, "{mover:?} leaves the cadence alone");
            assert_eq!(s.server_pos, Vec3::new(1.0, 0.2, 2.0));
            assert_eq!(s.rendered_pos, Vec3::new(1.0, 0.2, 2.0));

            p.observe_moved_by(7, Vec3::new(3.0, 0.4, 2.0), 10, 40, 40, mover);
            assert!(p.by_id[&7].is_chasing(), "{mover:?} still walks to a move");
        }
    }

    #[test]
    fn observe_seeds_then_flags_only_on_real_move() {
        let mut p = EntityPrediction::default();
        p.observe(7, Vec3::new(1.0, 0.0, 0.0), 10, 25, 40);
        let s = p.by_id[&7];
        assert!(
            s.initialized && !s.sample_dirty,
            "first sight seeds, not dirty"
        );
        assert_eq!(s.rendered_pos, Vec3::new(1.0, 0.0, 0.0));
        assert_eq!(s.packet_speed, 25);
        assert_eq!(s.packet_speed_base, 40);
        assert!(!s.is_chasing(), "a fresh sample is already on target");

        p.observe(7, Vec3::new(1.0, 0.0, 0.0), 10, 25, 40);
        assert!(
            !p.by_id[&7].sample_dirty,
            "unchanged position must not re-ingest"
        );

        p.observe(7, Vec3::new(2.0, 0.0, 0.0), 20, 40, 50);
        assert!(p.by_id[&7].sample_dirty, "moved position raises dirty");
        assert_eq!(p.by_id[&7].target_heading, 20);
        assert_eq!(p.by_id[&7].packet_speed, 40, "speed byte tracks the update");
        assert_eq!(
            p.by_id[&7].packet_speed_base, 50,
            "animationSpeed byte tracks the update"
        );

        let seeded_budget = EntityPrediction::TICK_SECS * EntityPrediction::INTERVAL_HEADROOM;
        p.observe(7, Vec3::new(2.0, 0.0, 0.0), 20, 40, 50);
        assert!(
            (p.by_id[&7].segment_duration - seeded_budget).abs() < 1e-6,
            "observe does not re-budget the segment: {} vs seeded {}",
            p.by_id[&7].segment_duration,
            seeded_budget
        );
    }

    #[test]
    fn a_cutscene_moved_actor_reads_as_moving_from_its_transform() {
        const FRAME_SECS: f32 = 1.0 / 30.0;
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<EntityPrediction>()
            .init_resource::<crate::cutscene_actor_state::CutsceneActorState>()
            .init_resource::<EntityMotion>();
        app.world_mut().insert_resource(MotionProbe::init());
        app.add_systems(
            Update,
            (predict_entities_system, track_entity_motion_system).chain(),
        );
        let actor = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 9,
                    act_index: 31,
                    kind: EntityKind::Npc,
                },
                Transform::default(),
            ))
            .id();
        // The NPC has a settled server position, so its chase entry reports no travel.
        app.world_mut()
            .resource_mut::<EntityPrediction>()
            .observe(9, Vec3::ZERO, 0, 40, 40);
        app.world_mut()
            .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>()
            .touch(9);
        // The event VM walks it along +x at 5 yalms per second, facing its travel.
        for frame in 1..=12 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(FRAME_SECS));
            let mut transform = app.world_mut().get_mut::<Transform>(actor).unwrap();
            transform.translation.x = 5.0 * FRAME_SECS * frame as f32;
            transform.rotation = Quat::from_rotation_y(0.0);
            app.update();
        }
        let motion = app.world().resource::<EntityMotion>();
        assert!(motion.is_moving(9), "the event walk must read as moving");
        let sample = motion.sample(9).unwrap();
        assert!(sample.forward_component > 0.0 && sample.strafe_component.abs() < 1e-3);
    }

    #[test]
    fn a_cutscene_placement_is_not_travel() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<EntityPrediction>()
            .init_resource::<crate::cutscene_actor_state::CutsceneActorState>()
            .init_resource::<EntityMotion>();
        app.world_mut().insert_resource(MotionProbe::init());
        app.add_systems(Update, track_entity_motion_system);
        let actor = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 9,
                    act_index: 31,
                    kind: EntityKind::Npc,
                },
                Transform::default(),
            ))
            .id();
        app.world_mut()
            .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>()
            .touch(9);
        for x in [0.0, 30.0, 30.0, 30.0] {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 30.0));
            app.world_mut()
                .get_mut::<Transform>(actor)
                .unwrap()
                .translation
                .x = x;
            app.update();
        }
        assert!(!app.world().resource::<EntityMotion>().is_moving(9));
    }

    /// An event owns the transform, then releases it: the drawn pose from before the event
    /// must not come back to turn or glide toward the received one.
    #[test]
    fn a_released_actor_draws_the_received_pose_at_once() {
        const BEFORE: u8 = 79;
        const RECEIVED: u8 = 68;
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EntityPrediction>()
            .init_resource::<crate::cutscene_actor_state::CutsceneActorState>();
        app.world_mut().insert_resource(MotionProbe::init());
        app.add_systems(Update, predict_entities_system);
        let actor = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 9,
                    act_index: 31,
                    kind: EntityKind::Npc,
                },
                Transform::default(),
            ))
            .id();
        app.world_mut()
            .resource_mut::<EntityPrediction>()
            .observe(9, Vec3::ZERO, BEFORE, 40, 40);
        app.world_mut()
            .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>()
            .touch(9);
        app.world_mut()
            .resource_mut::<EntityPrediction>()
            .observe(9, Vec3::X, RECEIVED, 40, 40);
        app.update();
        app.world_mut()
            .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>()
            .clear();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(1.0 / 30.0));
        app.update();

        let transform = app.world().get::<Transform>(actor).unwrap();
        assert_eq!(transform.translation, Vec3::X);
        assert!(transform
            .rotation
            .abs_diff_eq(Quat::from_rotation_y(-heading_to_rad(RECEIVED)), 1e-5));
    }

    // Zone 232's docked airship: its path pose holds the root at the wire height -2.0, and the
    // floor under the berth is at -1.70 (FFXI axes, y down).
    #[test]
    fn a_path_posed_root_is_not_moved_by_prediction() {
        const POSED: Vec3 = Vec3::new(20.0, 2.0, -44.0);
        const FLOOR: Vec3 = Vec3::new(20.0, 1.702_636_7, -44.0);
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EntityPrediction>()
            .init_resource::<crate::cutscene_actor_state::CutsceneActorState>();
        app.world_mut().insert_resource(MotionProbe::init());
        app.add_systems(Update, predict_entities_system);
        let ship = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 9,
                    act_index: 31,
                    kind: EntityKind::Npc,
                },
                Transform::from_translation(POSED),
                PathPosed,
            ))
            .id();
        app.world_mut()
            .resource_mut::<EntityPrediction>()
            .observe(9, FLOOR, 64, 40, 40);
        app.update();

        let transform = app.world().get::<Transform>(ship).unwrap();
        assert_eq!(transform.translation, POSED);
        assert_eq!(transform.rotation, Quat::IDENTITY);
    }

    fn cutscene_sampler_app() -> (App, Entity) {
        let (mut app, actor) = sampler_app();
        app.world_mut()
            .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>()
            .touch(9);
        (app, actor)
    }

    /// Actor 9 with no cutscene ownership, as the local player stays during an event.
    fn sampler_app() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<EntityPrediction>()
            .init_resource::<crate::cutscene_actor_state::CutsceneActorState>()
            .init_resource::<EntityMotion>();
        app.world_mut().insert_resource(MotionProbe::init());
        app.add_systems(Update, track_entity_motion_system);
        let actor = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 9,
                    act_index: 31,
                    kind: EntityKind::Npc,
                },
                Transform::default(),
            ))
            .id();
        (app, actor)
    }

    fn step_cutscene_actor(app: &mut App, actor: Entity, secs: f32, x: f32) -> bool {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(secs));
        app.world_mut()
            .get_mut::<Transform>(actor)
            .unwrap()
            .translation
            .x = x;
        app.update();
        app.world().resource::<EntityMotion>().is_moving(9)
    }

    /// The gait changes of an event walk of actor 9, as (seconds from the first step, clip).
    fn event_walk_gaits(
        yps: f32,
        walk_secs: f32,
        animation_speed: f32,
    ) -> Vec<(f32, &'static str)> {
        use crate::npc_presentation_motion::{locomotion_for_motion_speed, LocomotionGait};
        const FRAME_SECS: f32 = 1.0 / 30.0;
        let (mut app, actor) = cutscene_sampler_app();
        step_cutscene_actor(&mut app, actor, FRAME_SECS, 0.0);
        let mut changes: Vec<(f32, &'static str)> = Vec::new();
        for frame in 1..=((walk_secs + 1.0) / FRAME_SECS) as usize {
            let now = frame as f32 * FRAME_SECS;
            let moving = step_cutscene_actor(&mut app, actor, FRAME_SECS, now.min(walk_secs) * yps);
            let ground = app
                .world()
                .resource::<EntityMotion>()
                .sample(9)
                .unwrap()
                .speed;
            let motion_speed = crate::actor_motion::event_motion_speed(ground, animation_speed);
            let clip = match locomotion_for_motion_speed(motion_speed).0 {
                _ if !moving => "idl0",
                LocomotionGait::Idle => "idl0",
                LocomotionGait::Walk => "wlk0",
                LocomotionGait::Run => "run0",
            };
            if changes.last().map(|c| c.1) != Some(clip) {
                changes.push((now, clip));
            }
        }
        changes
    }

    // Zone 261 event 36, reference: 17846782 runs 4.0 yalm/s with no 0x91 and shows wlk0 for 0.17 s,
    // run0, then wlk0 for 0.14 s; 17846786 runs 7.5 yalm/s after 0x91 set 10.0 and shows wlk0 for
    // 0.07 to 0.14 s, run0, then wlk0 for 0.21 to 0.24 s; 17846781 walks 1.27 yalm/s on wlk0 alone.
    #[test]
    fn an_event_walk_ramps_through_the_walk_clip_into_the_run() {
        const RAMP_TOLERANCE_SECS: f32 = 0.12;
        let unpaced = crate::actor_motion::DEFAULT_EVENT_ANIMATION_SPEED_YPS;
        for (yps, animation_speed, lead_in, lead_out) in
            [(4.0, unpaced, 0.17, 0.14), (7.5, 10.0, 0.14, 0.24)]
        {
            let gaits = event_walk_gaits(yps, 3.0, animation_speed);
            let clips: Vec<_> = gaits.iter().map(|g| g.1).collect();
            assert_eq!(clips, ["wlk0", "run0", "wlk0", "idl0"], "{gaits:?}");
            assert!(
                (gaits[1].0 - gaits[0].0 - lead_in).abs() < RAMP_TOLERANCE_SECS,
                "{gaits:?}"
            );
            assert!(
                (gaits[3].0 - gaits[2].0 - lead_out).abs() < RAMP_TOLERANCE_SECS,
                "{gaits:?}"
            );
        }
        let slow = event_walk_gaits(1.27, 3.0, unpaced);
        let clips: Vec<_> = slow.iter().map(|g| g.1).collect();
        assert_eq!(clips, ["wlk0", "idl0"], "{slow:?}");
    }

    // cs 955: Amaura's event placements move her 1.98 yalm in one frame; at 20 fps that is
    // 39.6 yalm/s, below the speed guard. The reference starts no gait clip on them.
    #[test]
    fn a_short_event_placement_at_a_low_frame_rate_is_not_travel() {
        let (mut app, actor) = cutscene_sampler_app();
        step_cutscene_actor(&mut app, actor, 0.05, 0.0);
        app.world_mut()
            .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>()
            .record_placement(9);
        let mut moving = step_cutscene_actor(&mut app, actor, 0.05, 1.98);
        for _ in 0..20 {
            moving |= step_cutscene_actor(&mut app, actor, 0.05, 1.98);
        }
        assert!(!moving, "a placement must start no walk");
    }

    // cs 955: the event places the local player 3 yalm away in one frame. The reference starts
    // no run clip on that step, though the player is not a cutscene-owned actor.
    #[test]
    fn an_event_placement_of_an_actor_the_cutscene_does_not_own_is_not_travel() {
        let (mut app, actor) = sampler_app();
        step_cutscene_actor(&mut app, actor, 0.05, 0.0);
        app.world_mut()
            .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>()
            .record_placement(9);
        let mut moving = step_cutscene_actor(&mut app, actor, 0.05, 3.0);
        for _ in 0..20 {
            moving |= step_cutscene_actor(&mut app, actor, 0.05, 3.0);
        }
        assert!(!moving, "a placement must start no run");
        let moved = (1..=20)
            .any(|frame| step_cutscene_actor(&mut app, actor, 0.05, 3.0 + frame as f32 * 0.25));
        assert!(
            moved,
            "the actor's own travel after the placement still reads as moving"
        );
    }

    // Zone 261 event 36 at 296 s: the script places 17846781 at the end of its 1.3 yalm/s walk. The
    // reference ends wlk0 on the placement frame, and a walk that starts later plays it again.
    #[test]
    fn an_event_placement_ends_the_walk_without_a_tail() {
        const FRAME_SECS: f32 = 1.0 / 30.0;
        const STEP: f32 = 1.3 * FRAME_SECS;
        const PLACED: f32 = 5.0;
        let (mut app, actor) = cutscene_sampler_app();
        step_cutscene_actor(&mut app, actor, FRAME_SECS, 0.0);
        let walks = (1..=30)
            .all(|frame| step_cutscene_actor(&mut app, actor, FRAME_SECS, frame as f32 * STEP));
        assert!(walks, "the walk must read as moving");
        app.world_mut()
            .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>()
            .record_placement(9);
        for frame in 0..15 {
            assert!(
                !step_cutscene_actor(&mut app, actor, FRAME_SECS, PLACED),
                "frame {frame} after the placement"
            );
        }
        assert!(step_cutscene_actor(
            &mut app,
            actor,
            FRAME_SECS,
            PLACED + STEP
        ));
    }

    fn event_walk_sampler_app() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<EntityPrediction>()
            .init_resource::<crate::cutscene_actor_state::CutsceneActorState>()
            .init_resource::<EntityMotion>()
            .init_resource::<crate::scene::TrackedEntities>();
        app.world_mut().insert_resource(MotionProbe::init());
        app.add_systems(
            Update,
            (
                crate::event_walk::ease_event_walks,
                track_entity_motion_system,
            )
                .chain(),
        );
        let actor = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 9,
                    act_index: 31,
                    kind: EntityKind::Npc,
                },
                Transform::default(),
            ))
            .id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(9, actor);
        app.world_mut()
            .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>()
            .touch(9);
        (app, actor)
    }

    fn advance_frame(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(secs));
    }

    /// The gait pick of the event actor: (moving flag, ground speed, gait, selected base clip).
    fn event_pick(
        app: &App,
    ) -> (
        bool,
        f32,
        crate::npc_presentation_motion::LocomotionGait,
        String,
    ) {
        use crate::npc_presentation_motion::locomotion_for_motion_speed;
        const ANIMATION_SPEED: f32 = crate::actor_motion::DEFAULT_EVENT_ANIMATION_SPEED_YPS;
        let motion = app.world().resource::<EntityMotion>();
        let moving = motion.is_moving(9);
        let speed = motion.sample(9).map_or(0.0, |sample| sample.speed);
        let (gait, _) = locomotion_for_motion_speed(crate::actor_motion::event_motion_speed(
            speed,
            ANIMATION_SPEED,
        ));
        let inputs = ffxi_actor::actor_state::ActorAnimInputs {
            moving,
            walking: gait == crate::npc_presentation_motion::LocomotionGait::Walk,
            ..Default::default()
        };
        let pick = ffxi_actor::actor_state::selected_animation(
            &inputs,
            ffxi_actor::actor_state::Direction::Forward,
        )
        .id;
        (moving, speed, gait, pick.as_str().to_owned())
    }

    // Zone 261 event 36, actor 17846785 at 169.62 s: the script places the running actor 30 yalm
    // away and starts a new walk two frames later. The reference keeps run0 through the
    // placement; Kuluu used to pick idl0 then wlk0 and restart run0's phase.
    #[test]
    fn a_placement_during_an_event_run_keeps_the_run_clip() {
        use crate::npc_presentation_motion::LocomotionGait;
        const FRAME_SECS: f32 = 1.0 / 30.0;
        const SPEED: f32 = 4.0;
        const STEP: f32 = SPEED * FRAME_SECS;
        let (mut app, actor) = event_walk_sampler_app();
        let mut goal = 0.0_f32;
        let mut from = 0.0_f32;
        for _ in 0..30 {
            advance_frame(&mut app, FRAME_SECS);
            goal += STEP;
            app.world_mut()
                .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>()
                .walks_mut()
                .step(9, Vec3::new(from, 0.0, 0.0), Vec3::new(goal, 0.0, 0.0));
            app.update();
            from = app.world().get::<Transform>(actor).unwrap().translation.x;
        }
        let (moving, speed, gait, pick) = event_pick(&app);
        assert!(moving, "speed {speed}");
        assert_eq!(gait, LocomotionGait::Run, "speed {speed}");
        assert_eq!(pick, "run?");

        // The placement frame: both points move 30 yalm; no scripted step arrives.
        let placed = Vec3::new(300.0, 0.0, 0.0);
        advance_frame(&mut app, FRAME_SECS);
        {
            let mut state = app
                .world_mut()
                .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>();
            state.walks_mut().place(9, placed);
            state.record_placement(9);
        }
        app.update();
        let (moving, speed, gait, pick) = event_pick(&app);
        assert!(
            moving,
            "the placement frame must keep moving, speed {speed}"
        );
        assert_eq!(gait, LocomotionGait::Run, "speed {speed}");
        assert_eq!(pick, "run?");
        assert_eq!(
            app.world().get::<Transform>(actor).unwrap().translation,
            placed
        );

        // One frame with no step still holds the clip; the next scripted step lands two frames
        // after the placement and carries the walk on.
        advance_frame(&mut app, FRAME_SECS);
        app.update();
        let (moving, speed, gait, pick) = event_pick(&app);
        assert!(moving, "speed {speed}");
        assert_eq!(gait, LocomotionGait::Run, "speed {speed}");
        assert_eq!(pick, "run?");

        advance_frame(&mut app, FRAME_SECS);
        goal = placed.x + STEP;
        app.world_mut()
            .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>()
            .walks_mut()
            .step(9, placed, Vec3::new(goal, 0.0, 0.0));
        app.update();
        let (moving, speed, gait, pick) = event_pick(&app);
        assert!(moving, "speed {speed}");
        assert_eq!(gait, LocomotionGait::Run, "speed {speed}");
        assert_eq!(pick, "run?");
        assert!(app.world().get::<Transform>(actor).unwrap().translation.x > placed.x);

        // A placement with no following step ends the walk after the short hold, not the 0.4 s
        // walk tail.
        let ended = Vec3::new(400.0, 0.0, 0.0);
        advance_frame(&mut app, FRAME_SECS);
        {
            let mut state = app
                .world_mut()
                .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>();
            state.walks_mut().place(9, ended);
            state.record_placement(9);
        }
        app.update();
        let mut idle_frame = None;
        for frame in 1..=4 {
            advance_frame(&mut app, FRAME_SECS);
            app.update();
            let (moving, _, _, pick) = event_pick(&app);
            if !moving {
                idle_frame = Some(frame);
                assert_eq!(pick, "idl?");
                break;
            }
        }
        let idle_frame = idle_frame.expect("a placed walk with no step must end");
        assert!(
            idle_frame <= 4,
            "ended {idle_frame} frames after the placement"
        );
    }

    // cs 955: the reference starts Amaura's wlk0 0.04 s after her first event step at 1.06
    // yalm/s and holds it 0.41 s past the last step.
    #[test]
    fn a_slow_event_walk_reads_as_moving_from_its_first_step() {
        const FRAME_SECS: f32 = 1.0 / 30.0;
        const SPEED: f32 = 1.06;
        let (mut app, actor) = cutscene_sampler_app();
        step_cutscene_actor(&mut app, actor, FRAME_SECS, 0.0);
        let steps = (1.98 / (SPEED * FRAME_SECS)).ceil() as usize;
        for frame in 1..=steps {
            let x = (SPEED * FRAME_SECS * frame as f32).min(1.98);
            let moving = step_cutscene_actor(&mut app, actor, FRAME_SECS, x);
            assert!(moving, "frame {frame} of the walk must read as moving");
        }
        let mut tail = 0.0;
        while step_cutscene_actor(&mut app, actor, FRAME_SECS, 1.98) {
            tail += FRAME_SECS;
            assert!(tail < 1.0, "the walk must end");
        }
        assert!(
            (tail - 0.41).abs() <= 0.1,
            "moving must hold about 0.4 s past the last step, held {tail:.2} s"
        );
    }

    // cs 955: an exit on the smoothed speed held a 4.1 yalm/s event walk 0.73 s past its last step,
    // because a faster walk takes longer to decay below the exit speed. The reference holds 0.41 s
    // (docs/cs955-player-and-move-speed-20261221.json), so the hold must not grow with walk speed or
    // change with frame rate.
    #[test]
    fn an_event_walk_ends_the_same_time_after_its_last_step_at_any_speed_and_frame_rate() {
        for (speed, fps) in [(1.06, 15.0), (1.06, 30.0), (4.1, 15.0), (4.1, 30.0)] {
            let frame_secs = 1.0 / fps;
            let (mut app, actor) = cutscene_sampler_app();
            step_cutscene_actor(&mut app, actor, frame_secs, 0.0);
            let mut x = 0.0;
            while x < 1.98 {
                x = (x + speed * frame_secs).min(1.98);
                step_cutscene_actor(&mut app, actor, frame_secs, x);
            }
            // The walk ends on the first frame that reads as stopped, where the gait clip changes.
            let mut end = frame_secs;
            while step_cutscene_actor(&mut app, actor, frame_secs, 1.98) {
                end += frame_secs;
                assert!(end < 1.0, "the walk at {speed} yalm/s must end");
            }
            assert!(
                (end - 0.41).abs() <= 0.1,
                "{speed} yalm/s at {fps} fps ended {end:.2} s after the last step"
            );
        }
    }

    #[test]
    fn remote_running_keeps_gait_across_captured_lsb_arrival_jitter() {
        const FRAME_SECS: f32 = 1.0 / 60.0;
        const RUN_SPEED: f32 = 4.8;
        const MAX_SPEED_MULTIPLIER: f32 = 2.0;
        const WARMUP_FRAMES: usize = 180;
        const STOP_FRAMES: usize = 180;
        const ARRIVAL_FRAMES: [usize; 10] = [24, 48, 66, 114, 138, 162, 192, 234, 264, 288];
        const SPEED_BYTE: u8 = 120;
        const BASE_BYTE: u8 = 48;
        let packet_step = expected_step_yalms(SPEED_BYTE, BASE_BYTE);
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<EntityPrediction>()
            .init_resource::<crate::cutscene_actor_state::CutsceneActorState>()
            .init_resource::<EntityMotion>();
        app.world_mut().insert_resource(MotionProbe::init());
        app.add_systems(
            Update,
            (predict_entities_system, track_entity_motion_system).chain(),
        );
        let actor = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 7,
                    act_index: 1,
                    kind: EntityKind::Pc,
                },
                Transform::default(),
            ))
            .id();
        app.world_mut().resource_mut::<EntityPrediction>().observe(
            7,
            Vec3::ZERO,
            0,
            SPEED_BYTE,
            BASE_BYTE,
        );
        let mut packet = 0;
        let mut confirmed = 0.0;
        let mut previous = 0.0;
        let last_arrival = *ARRIVAL_FRAMES.last().unwrap();
        for frame in 0..last_arrival + STOP_FRAMES {
            if ARRIVAL_FRAMES.get(packet) == Some(&frame) {
                packet += 1;
                confirmed = packet as f32 * packet_step;
                app.world_mut().resource_mut::<EntityPrediction>().observe(
                    7,
                    Vec3::X * confirmed,
                    0,
                    SPEED_BYTE,
                    BASE_BYTE,
                );
            }
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(FRAME_SECS));
            app.update();
            let x = app.world().get::<Transform>(actor).unwrap().translation.x;
            assert!(x >= previous && x <= confirmed);
            assert!(x - previous <= RUN_SPEED * FRAME_SECS * MAX_SPEED_MULTIPLIER);
            previous = x;
            if (WARMUP_FRAMES..last_arrival).contains(&frame) {
                let sample = app.world().resource::<EntityMotion>().sample(7).unwrap();
                assert!(sample.moving);
                assert!(
                    !infers_walk_gait(sample.speed),
                    "run restarted at frame {frame}"
                );
            }
        }
        assert_eq!(previous, confirmed);
        assert!(!app.world().resource::<EntityMotion>().is_moving(7));
    }

    #[test]
    fn remote_motion_jitter_and_missing_updates_stay_between_confirmed_endpoints() {
        const FRAME_SECS: f32 = 1.0 / 60.0;
        const RUN_SPEED: f32 = 4.8;
        let mut prediction = EntityPrediction::default();
        prediction.observe(7, Vec3::ZERO, 0, 80, 80);
        let mut elapsed = 0.0;
        for frames in [12, 9, 15, 24, 6, 18] {
            let target = Vec3::X * elapsed * RUN_SPEED;
            prediction.observe(7, target, 0, 80, 80);
            let sample = prediction.by_id.get_mut(&7).unwrap();
            let mut previous = sample.rendered_pos.x;
            for _ in 0..frames {
                let (position, _) = advance_prediction(sample, FRAME_SECS, true);
                assert!(position.x >= previous && position.x <= target.x);
                previous = position.x;
            }
            elapsed += frames as f32 * FRAME_SECS;
        }
    }

    #[test]
    fn remote_pc_sparse_reports_tween_instead_of_popping() {
        const FRAME_SECS: f32 = 1.0 / 60.0;
        const RUN_SPEED: f32 = 4.8;
        const BASE_BYTE: u8 = 50;
        const REPORT_FRAMES: [usize; 8] = [45, 42, 51, 45, 78, 39, 45, 48];
        let mut prediction = EntityPrediction::default();
        prediction.observe_moved_by(
            7,
            Vec3::ZERO,
            0,
            BASE_BYTE,
            BASE_BYTE,
            Mover::Client { mounted: false },
        );
        let mut confirmed = 0.0;
        let mut previous = 0.0;
        for frames in REPORT_FRAMES {
            confirmed += frames as f32 * FRAME_SECS * RUN_SPEED;
            for frame in 0..frames {
                if frame == frames - 1 {
                    prediction.observe_moved_by(
                        7,
                        Vec3::X * confirmed,
                        0,
                        BASE_BYTE,
                        BASE_BYTE,
                        Mover::Client { mounted: false },
                    );
                }
                let sample = prediction.by_id.get_mut(&7).unwrap();
                let (position, _) = advance_prediction(sample, FRAME_SECS, true);
                if let Some(u) = sample.last_update {
                    assert_ne!(u.band, SnapBand::Pop, "a running PC report popped");
                }
                assert!(
                    position.x - previous <= relay_step_bound(confirmed, previous),
                    "leap of {} yalms in one frame",
                    position.x - previous
                );
                previous = position.x;
            }
        }
    }

    #[test]
    fn remote_pc_run_resuming_after_idle_does_not_pop() {
        const FRAME_SECS: f32 = 1.0 / 60.0;
        const BASE_BYTE: u8 = 50;
        const IDLE_FRAMES: usize = 705;
        const BURST_FRAMES: usize = 24;
        const FIRST_REPORT: f32 = 1.22;
        const FULL_REPORT: f32 = 3.6;
        let mut prediction = EntityPrediction::default();
        prediction.observe_moved_by(
            7,
            Vec3::ZERO,
            0,
            BASE_BYTE,
            BASE_BYTE,
            Mover::Client { mounted: false },
        );
        let mut confirmed = 0.0;
        for (frames, report) in [(IDLE_FRAMES, FIRST_REPORT), (BURST_FRAMES, FULL_REPORT)] {
            let sample = prediction.by_id.get_mut(&7).unwrap();
            for _ in 0..frames {
                advance_prediction(sample, FRAME_SECS, true);
            }
            confirmed += report;
            prediction.observe_moved_by(
                7,
                Vec3::X * confirmed,
                0,
                BASE_BYTE,
                BASE_BYTE,
                Mover::Client { mounted: false },
            );
            let sample = prediction.by_id.get_mut(&7).unwrap();
            advance_prediction(sample, FRAME_SECS, true);
            assert_ne!(
                sample.last_update.unwrap().band,
                SnapBand::Pop,
                "a {report} yalm report resuming a run popped"
            );
        }
    }

    #[test]
    fn remote_pc_captured_tick_cadence_never_pops_or_leaps() {
        const FRAME_SECS: f32 = 1.0 / 60.0;
        const SPEED_BYTE: u8 = 44;
        const BASE_BYTE: u8 = 40;
        const CAPTURED: [(usize, f32); 10] = [
            (19, 1.21),
            (24, 2.58),
            (24, 1.22),
            (24, 2.42),
            (28, 1.21),
            (21, 2.42),
            (27, 1.21),
            (24, 2.43),
            (24, 1.22),
            (24, 2.43),
        ];
        let mut prediction = EntityPrediction::default();
        prediction.observe_moved_by(
            7,
            Vec3::ZERO,
            0,
            SPEED_BYTE,
            BASE_BYTE,
            Mover::Client { mounted: false },
        );
        let mut confirmed = 0.0;
        let mut previous = 0.0;
        for (frames, report) in CAPTURED {
            for frame in 0..frames {
                if frame == frames - 1 {
                    confirmed += report;
                    prediction.observe_moved_by(
                        7,
                        Vec3::X * confirmed,
                        0,
                        SPEED_BYTE,
                        BASE_BYTE,
                        Mover::Client { mounted: false },
                    );
                }
                let sample = prediction.by_id.get_mut(&7).unwrap();
                let (position, _) = advance_prediction(sample, FRAME_SECS, true);
                if let Some(u) = sample.last_update {
                    assert_ne!(u.band, SnapBand::Pop, "a {report} yalm report popped");
                }
                assert!(position.x - previous <= relay_step_bound(confirmed, previous));
                previous = position.x;
            }
        }
    }

    #[test]
    fn worm_speed_zero_mirrors_the_server_substitute_step() {
        // vendor/server/src/map/ai/helpers/pathfind/pathfind.cpp CPathFind::StepTo substitutes speed = 20
        // for a xi::RoamFlag::Worm mob whose
        // base speed is 0 and never writes it back, so the wire byte stays 0 while the server still
        // advances 20 / divisor per tick. A 0 byte on an update that actually moved must band off
        // that substitute step: successive 0.5 yalms hops are exactly one walk step each -> Normal,
        // chase, never Pop.
        assert!(
            (expected_step_yalms(0, 0) - 0.5).abs() < 1e-6,
            "the worm substitute step is 20/40"
        );
        let mut p = EntityPrediction::default();
        p.observe(9, Vec3::ZERO, 0, 0, 0);
        for hop in 1..=6 {
            for _ in 0..24 {
                advance_prediction(p.by_id.get_mut(&9).unwrap(), 1.0 / 60.0, true);
            }
            p.observe(9, Vec3::new(hop as f32 * 0.5, 0.0, 0.0), 0, 0, 0);
            let s = p.by_id.get_mut(&9).unwrap();
            advance_prediction(s, 1.0 / 60.0, true);
            let u = s.last_update.unwrap();
            assert_eq!(
                u.band,
                SnapBand::Normal,
                "hop {hop}: a worm tick is one substitute step"
            );
            assert!(
                (s.rendered_pos.x - hop as f32 * 0.5).abs() > 1e-4,
                "hop {hop}: Normal chases rather than snapping: {}",
                s.rendered_pos.x
            );
        }
        let s = p.by_id.get_mut(&9).unwrap();
        for _ in 0..39 {
            advance_prediction(s, 1.0 / 60.0, true);
        }
        assert_eq!(
            s.rendered_pos.x, 3.0,
            "arrives exactly at segment end: {}",
            s.rendered_pos.x
        );
    }

    #[test]
    fn worm_speed_zero_idle_produces_no_chase_and_no_band_churn() {
        let anchor = Vec3::new(12.0, -4.0, 7.5);
        let mut p = EntityPrediction::default();
        p.observe(9, anchor, 0, 0, 0);
        for _ in 0..600 {
            advance_prediction(p.by_id.get_mut(&9).unwrap(), 1.0 / 60.0, true);
        }
        for _ in 0..5 {
            p.observe(9, anchor, 0, 0, 0);
            advance_prediction(p.by_id.get_mut(&9).unwrap(), 1.0 / 60.0, true);
        }
        let s = &p.by_id[&9];
        assert!(!s.is_chasing(), "an idle worm has no segment to hold");
        assert!(
            s.last_update.is_none(),
            "no update was ever consumed: no band churn"
        );
        assert_eq!(s.rendered_pos, anchor, "the rendered pose does not drift");
    }

    #[test]
    fn late_tick_widens_the_ring_budget_without_popping() {
        const FRAME_SECS: f32 = 1.0 / 60.0;
        const SPEED_BYTE: u8 = 120;
        const BASE_BYTE: u8 = 48;
        let packet_step = expected_step_yalms(SPEED_BYTE, BASE_BYTE);
        let mut p = EntityPrediction::default();
        p.observe(7, Vec3::ZERO, 0, SPEED_BYTE, BASE_BYTE);
        let arrivals: [usize; 6] = [24, 48, 120, 144, 168, 192];
        let mut arrived = 0;
        let mut confirmed = 0.0;
        let mut previous = 0.0;
        let mut last_update: Option<UpdateOutcome> = None;
        for frame in 0..240 {
            if arrived < arrivals.len() && arrivals[arrived] == frame {
                arrived += 1;
                confirmed += packet_step;
                p.observe(7, Vec3::X * confirmed, 0, SPEED_BYTE, BASE_BYTE);
            }
            let s = p.by_id.get_mut(&7).unwrap();
            advance_prediction(s, FRAME_SECS, true);
            if let Some(u) = s.last_update {
                last_update = Some(u);
                assert_eq!(
                    u.band,
                    SnapBand::Normal,
                    "frame {frame}: a late tick is not a Pop"
                );
            }
            let x = s.rendered_pos.x;
            assert!(x >= previous && x <= confirmed + 1e-6, "frame {frame}");
            previous = x;
        }
        let widened = last_update.expect("updates were consumed").segment_duration;
        assert!(
            (widened - EntityPrediction::MAX_INTERVAL * EntityPrediction::INTERVAL_HEADROOM).abs()
                < 1e-6,
            "the ring kept the widest interval in the budget: {widened}"
        );
    }

    #[test]
    fn rest_stance_is_resting_matches_kind() {
        let mut s = RestStance::default();
        assert!(!s.is_resting());
        s.kind = RestKind::Sit;
        assert!(s.is_resting());
        s.kind = RestKind::Heal;
        assert!(s.is_resting());
        s.kind = RestKind::None;
        assert!(!s.is_resting());
    }

    #[test]
    fn only_the_healing_and_sit_statuses_rest_the_own_character() {
        use ffxi_proto::decode::animation;

        for (status, kind) in [
            (animation::HEALING, RestKind::Heal),
            (animation::SIT, RestKind::Sit),
            (animation::NONE, RestKind::None),
            (animation::ATTACK, RestKind::None),
            (animation::SYNTH, RestKind::None),
            (animation::SITCHAIR_FIRST, RestKind::None),
        ] {
            assert_eq!(server_rest_kind(status), kind, "status {status}");
        }
    }

    /// An in-zone world that runs the rest owner at 30 frames each second.
    fn rest_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f32(1.0 / 30.0),
            ))
            .init_resource::<SceneState>()
            .init_resource::<RestStance>()
            .add_systems(Update, reconcile_self_rest_stance_system);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        app
    }

    /// Holds `status` for `frames` frames and returns the stance after them.
    fn hold_status(app: &mut App, status: u8, frames: usize) -> RestStance {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_server_status = status;
        for _ in 0..frames {
            app.update();
        }
        *app.world().resource::<RestStance>()
    }

    #[test]
    fn the_server_status_poses_and_releases_the_own_character() {
        use ffxi_proto::decode::animation;

        for (status, kind) in [
            (animation::HEALING, RestKind::Heal),
            (animation::SIT, RestKind::Sit),
        ] {
            let mut app = rest_app();
            assert_eq!(
                hold_status(&mut app, animation::NONE, 60).kind,
                RestKind::None
            );
            assert_eq!(hold_status(&mut app, status, 60).kind, kind);
            assert_eq!(
                hold_status(&mut app, animation::NONE, 60).kind,
                RestKind::None,
                "status {status} ended"
            );
        }
    }

    /// The pose owner starts the stand-up clip after this system, so the hold has to begin with
    /// the status that ends the rest.
    #[test]
    fn a_server_stand_up_holds_movement_for_the_stand_up_clip() {
        use ffxi_proto::decode::animation;

        let mut app = rest_app();
        hold_status(&mut app, animation::HEALING, 1);
        let mut stance = hold_status(&mut app, animation::NONE, 1);
        assert_eq!(stance.kind, RestKind::None);
        assert!(stance.exit_blocks_movement(1.0 / 30.0));
    }

    #[test]
    fn rest_exit_blocks_movement_until_the_stand_up_clip_ends() {
        let mut s = RestStance {
            kind: RestKind::Heal,
            ..Default::default()
        };
        s.begin_exit();
        assert_eq!(s.kind, RestKind::None, "the stance is released immediately");

        let dt = 1.0 / 30.0;
        assert!(s.exit_blocks_movement(dt), "pending bridge holds movement");

        s.observe_exit_clip(true);
        for _ in 0..60 {
            assert!(
                s.exit_blocks_movement(dt),
                "the Out clip outlasts the pending grace"
            );
        }

        s.observe_exit_clip(false);
        assert!(!s.exit_blocks_movement(dt), "movement resumes once it ends");
    }

    #[test]
    fn rest_exit_pending_expires_without_a_stand_up_clip() {
        let mut s = RestStance::default();
        s.begin_exit();
        let dt = 1.0 / 30.0;
        let mut ticks = 0;
        while s.exit_blocks_movement(dt) {
            ticks += 1;
            assert!(ticks < 1000, "pending must not block movement forever");
        }
        assert!(
            (ticks as f32) * dt >= RestExit::HANDOFF_SECS - dt,
            "the grace should run out roughly at HANDOFF_SECS, not instantly"
        );
        assert_eq!(s.exit, RestExit::Idle);
    }

    #[test]
    fn resting_again_clears_a_finished_exit() {
        let mut s = RestStance::default();
        s.begin_exit();
        s.observe_exit_clip(true);
        s.kind = RestKind::Heal;
        s.observe_exit_clip(false);
        assert!(!s.exit_blocks_movement(1.0 / 30.0));
    }

    /// KULUU_MOTION_LOG probe: snap-band counting, toggle counting, and rising-edge mismatch
    /// detection.
    #[test]
    fn motion_probe_counts_snap_bands() {
        let mut p = MotionProbe::enabled_for_test();
        for band in [SnapBand::Normal, SnapBand::Stretch, SnapBand::Pop] {
            p.record_update(
                1,
                EntityKind::Mob,
                UpdateOutcome {
                    dt_server: 0.4,
                    jump_sq: 1.0,
                    band,
                    step_yalms: 1.0,
                    segment_duration: 0.5,
                    ring_max: 0.4,
                    speed: 40,
                    speed_base: 40,
                    idle_frames: 12,
                    rem_dist: 0.0,
                },
            );
        }
        let e = &p.per_id[&1];
        assert_eq!((e.updates, e.normals, e.stretches, e.pops), (3, 1, 1, 1));
        assert_eq!(p.all_intervals.len(), 3);
    }

    #[test]
    fn motion_probe_counts_moving_toggles() {
        let mut p = MotionProbe::enabled_for_test();
        p.record_toggle(9, EntityKind::Mob, true, 0.9);
        p.record_toggle(9, EntityKind::Mob, false, 0.3);
        assert_eq!(p.per_id[&9].toggles, 2);
    }

    #[test]
    fn motion_probe_mismatch_is_rising_edge() {
        let mut p = MotionProbe::enabled_for_test();
        p.record_heading_mismatch(3, EntityKind::Mob, 0.0, Vec3::new(0.0, 0.0, 5.0));
        assert_eq!(p.per_id[&3].mismatch_events, 1);
        p.record_heading_mismatch(3, EntityKind::Mob, 0.05, Vec3::new(0.6, 0.0, 4.9));
        assert_eq!(p.per_id[&3].mismatch_events, 1);
        p.record_heading_mismatch(3, EntityKind::Mob, 0.0, Vec3::new(5.0, 0.0, 0.0));
        assert_eq!(p.per_id[&3].mismatch_events, 1);
        p.record_heading_mismatch(3, EntityKind::Mob, 0.0, Vec3::new(0.0, 0.0, 5.0));
        assert_eq!(p.per_id[&3].mismatch_events, 2);
    }

    #[test]
    fn motion_probe_ignores_crawl_speed_for_mismatches() {
        let mut p = MotionProbe::enabled_for_test();
        p.record_heading_mismatch(4, EntityKind::Mob, 0.0, Vec3::new(0.05, 0.0, 0.0));
        assert!(!p.per_id.contains_key(&4), "crawl speed records nothing");
    }

    #[test]
    fn motion_probe_quantiles() {
        let mut samples = std::collections::VecDeque::new();
        for v in [1.0f32, 0.5, 0.75, 0.25, 2.0] {
            samples.push_back(v);
        }
        let (med, p90) = quantiles(&samples);
        assert_eq!(med, Some(0.75));
        assert_eq!(p90, Some(2.0), "five samples: p90 rounds to the top");
    }

    #[test]
    fn combat_run_resolves_with_higher_bone_count_than_casual() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for skel in [7072u32, 10248, 13424, 16600, 19776, 23176, 26352] {
            let casual = run_anim_for_skel(&root, skel).expect("casual run");
            let combat = combat_run_anim_for_skel(&root, skel).expect("combat run");
            assert!(
                combat.per_bone.len() >= casual.per_bone.len(),
                "skel {skel}: combat run ({}) should have ≥ bones than casual ({})",
                combat.per_bone.len(),
                casual.per_bone.len()
            );
        }
    }

    /// A 0x2F HoldRotation stage keeps the drawn heading for its duration. Retail buys that with
    /// an ownership refcount on the orientation and jumps past the per-entity orientation copy while it is
    /// held (`FFXiMain.dll retail-2026-09` RVA 0x8FC08); this layer carries the hold as a countdown in the
    /// same frames that task's timer counts in (RVA 0x62520). The position and the
    /// received heading keep arriving - only the drawn facing waits.
    #[test]
    fn an_orientation_hold_keeps_only_the_drawn_heading() {
        let mut prediction = EntityPrediction::default();
        let id = 7u32;
        prediction.observe(id, Vec3::ZERO, 0, 0, 0);

        // Two seconds of updates against a one-second hold.
        let held: &mut PredictSample = prediction.by_id.get_mut(&id).unwrap();
        held.orientation_hold_frames = 60.0;
        for step in 1..=2 {
            prediction.observe(id, Vec3::new(step as f32, 0.0, 0.0), 64, 20, 20);
            let sample = prediction.by_id.get_mut(&id).unwrap();
            if step == 1 {
                assert_eq!(sample.target_heading, 0, "held: the drawn heading stays");
                assert_eq!(
                    sample.wire_heading, 64,
                    "held: the turn check still sees it"
                );
            }
            advance_prediction(sample, 0.5, true);
        }
        let frozen = &prediction.by_id[&id];
        assert_eq!(frozen.orientation_hold_frames, 0.0, "the hold expired");
        assert_eq!(
            frozen.target_heading, 64,
            "released: the last received heading"
        );

        prediction.observe(id, Vec3::new(3.0, 0.0, 0.0), 128, 20, 20);
        assert_eq!(
            prediction.by_id[&id].target_heading, 128,
            "released: the next update is taken as usual"
        );
    }
    /// The most one 60 Hz frame can move a relayed player: an eighth of the gap to the
    /// newest report, or the last snap onto it.
    fn relay_step_bound(confirmed: f32, previous: f32) -> f32 {
        (confirmed - previous) * 0.125 + RELAY_ARRIVED_YALMS + 1e-4
    }

    /// The reference's per-frame rule at 30 FPS: the drawn point closes on the previous frame's
    /// report position, which ramps to a new report in four frames.
    #[test]
    fn a_relayed_player_ramps_to_a_report_in_four_frames_and_eases_after_it() {
        let dt = 1.0 / RELAY_BASIS_FPS;
        let mover = Mover::Client { mounted: false };
        let mut prediction = EntityPrediction::default();
        prediction.observe_moved_by(7, Vec3::ZERO, 0, 50, 50, mover);
        advance_prediction(prediction.by_id.get_mut(&7).unwrap(), 0.4, true);
        prediction.observe_moved_by(7, Vec3::X * 2.0, 0, 50, 50, mover);
        let sample = prediction.by_id.get_mut(&7).unwrap();
        const KEPT_PER_FRAME: f32 = 0.765_625;
        let mut drawn = 0.0;
        let mut previous = 0.0;
        for frame in 1..=9 {
            let report = 2.0 * (frame as f32 / 4.0).min(1.0);
            drawn = previous + (drawn - previous) * KEPT_PER_FRAME;
            previous = report;
            let (position, _) = advance_prediction(sample, dt, true);
            assert!(
                (position.x - drawn).abs() < 1e-4,
                "frame {frame}: {}",
                position.x
            );
            assert!(
                (sample.relay_position().x - report).abs() < 1e-4,
                "frame {frame}"
            );
        }
        for _ in 0..60 {
            advance_prediction(sample, dt, true);
        }
        assert_eq!(sample.rendered_pos.x, 2.0);
        assert!(!sample.is_chasing());
    }

    /// Replays the report timelines that the reference received from a steady mover
    /// (docs/remote-pc-paired-observations-implement-d433-w144-20261226.json, `report_cadence`):
    /// each entry is the reference frames since the last report and the yalms it moved. The
    /// trail and the drawn speed over the mover's speed are read once per reference frame, from
    /// one second into a run to its last report. The record gives the trail's median and the
    /// speed ratio's 95th percentile.
    // A recorded hop of 3.14 yalms is not pi.
    #[allow(clippy::approx_constant)]
    #[test]
    fn a_steady_relayed_mover_trails_by_the_recorded_median_at_any_frame_rate() {
        const ON_FOOT: &[&[(usize, f32)]] = &[
            &[
                (0, 2.01),
                (24, 2.02),
                (12, 2.00),
                (12, 1.98),
                (12, 4.02),
                (12, 1.99),
                (17, 1.99),
                (8, 0.99),
            ],
            &[
                (0, 1.52),
                (12, 1.99),
                (12, 1.99),
                (12, 2.00),
                (11, 2.04),
                (12, 2.13),
                (27, 4.03),
            ],
            &[
                (0, 1.33),
                (12, 2.05),
                (16, 3.99),
                (12, 1.96),
                (12, 2.02),
                (11, 2.02),
                (12, 2.00),
                (13, 1.63),
            ],
            &[
                (0, 0.87),
                (12, 2.01),
                (12, 1.96),
                (12, 2.04),
                (12, 1.99),
                (10, 1.97),
                (10, 2.02),
                (13, 2.03),
                (11, 2.00),
                (12, 0.12),
            ],
            &[
                (0, 0.36),
                (12, 1.98),
                (12, 2.03),
                (12, 1.98),
                (12, 2.01),
                (12, 1.98),
                (12, 2.00),
                (12, 2.01),
                (12, 2.01),
                (12, 0.64),
            ],
            &[
                (0, 0.20),
                (12, 1.99),
                (20, 4.03),
                (11, 1.97),
                (14, 2.01),
                (14, 2.00),
                (9, 1.99),
                (14, 2.01),
                (10, 0.79),
            ],
            &[
                (0, 1.68),
                (12, 2.03),
                (12, 1.99),
                (12, 2.00),
                (12, 1.97),
                (12, 2.01),
                (12, 2.01),
                (12, 1.98),
                (12, 1.32),
            ],
            &[
                (0, 1.05),
                (12, 1.98),
                (12, 1.99),
                (12, 2.02),
                (12, 1.98),
                (12, 2.03),
                (12, 2.12),
                (12, 2.04),
                (12, 1.79),
            ],
        ];
        const MOUNTED: &[&[(usize, f32)]] = &[
            &[
                (0, 0.58),
                (12, 3.22),
                (8, 3.20),
                (15, 3.21),
                (9, 3.17),
                (14, 3.22),
                (12, 3.18),
                (12, 3.24),
                (10, 1.00),
            ],
            &[
                (0, 2.95),
                (12, 3.19),
                (12, 3.19),
                (11, 3.27),
                (23, 6.38),
                (24, 3.42),
                (12, 1.59),
            ],
            &[
                (0, 2.73),
                (12, 3.15),
                (14, 6.41),
                (11, 3.24),
                (12, 3.43),
                (12, 3.20),
                (11, 1.84),
            ],
            &[
                (0, 2.74),
                (13, 6.38),
                (12, 3.19),
                (12, 3.21),
                (11, 3.18),
                (12, 3.20),
                (12, 2.10),
            ],
            &[
                (0, 2.14),
                (11, 3.23),
                (14, 3.50),
                (10, 3.20),
                (11, 3.14),
                (12, 3.50),
                (12, 3.20),
                (12, 2.09),
            ],
            &[
                (0, 1.89),
                (12, 2.98),
                (11, 3.17),
                (14, 3.44),
                (10, 2.94),
                (14, 3.47),
                (12, 2.98),
                (10, 3.12),
            ],
        ];
        for (runs, mounted, speed, recorded_trail, recorded_surge) in [
            (ON_FOOT, false, 50, 0.659, 2.05),
            (MOUNTED, true, 40, 1.051, 2.09),
        ] {
            for per_reference_frame in [1, 2, 4] {
                let dt = 1.0 / (RELAY_BASIS_FPS * per_reference_frame as f32);
                let mover = Mover::Client { mounted };
                let (mut trails, mut surges) = (Vec::new(), Vec::new());
                let mover_step =
                    kuluu_snapshot::speed::move_speed_yps(speed, mounted) / RELAY_BASIS_FPS;
                for run in runs {
                    let mut prediction = EntityPrediction::default();
                    prediction.observe_moved_by(7, Vec3::ZERO, 0, speed, speed, mover);
                    let (mut confirmed, mut frame, mut previous) = (0.0, 0, 0.0);
                    for (index, &(_, hop)) in run.iter().enumerate() {
                        confirmed += hop;
                        let report = Vec3::X * confirmed;
                        prediction.observe_moved_by(7, report, 0, speed, speed, mover);
                        let sample = prediction.by_id.get_mut(&7).unwrap();
                        let until_next = run.get(index + 1).map_or(0, |next| next.0);
                        for _ in 0..until_next {
                            for _ in 0..per_reference_frame {
                                advance_prediction(sample, dt, true);
                            }
                            if frame >= RELAY_BASIS_FPS as usize {
                                trails.push(confirmed - sample.rendered_pos.x);
                                surges.push((sample.rendered_pos.x - previous) / mover_step);
                            }
                            previous = sample.rendered_pos.x;
                            frame += 1;
                        }
                    }
                    let sample = prediction.by_id.get_mut(&7).unwrap();
                    for _ in 0..60 * per_reference_frame {
                        advance_prediction(sample, dt, true);
                    }
                    assert_eq!(sample.rendered_pos.x, confirmed);
                }
                trails.sort_by(f32::total_cmp);
                surges.sort_by(f32::total_cmp);
                for (what, drawn, recorded) in [
                    ("median trail", trails[trails.len() / 2], recorded_trail),
                    ("surge", surges[surges.len() * 19 / 20], recorded_surge),
                ] {
                    assert!(
                        (drawn / recorded - 1.0_f32).abs() < 0.1,
                        "mounted={mounted} frames per reference frame={per_reference_frame}: \
                         {what} {drawn}, recorded {recorded}"
                    );
                }
            }
        }
    }

    #[test]
    fn mounted_remote_reports_tween_at_received_speed_and_cadence() {
        const DT: f32 = 1.0 / 60.0;
        for speed in [16, 32, 40, 50] {
            let rate = kuluu_snapshot::speed::move_speed_yps(speed, true);
            let mut prediction = EntityPrediction::default();
            let mover = Mover::Client { mounted: true };
            prediction.observe_moved_by(7, Vec3::ZERO, 0, speed, speed, mover);
            let mut confirmed = 0.0;
            let mut previous = 0.0;
            for frames in [45, 42, 51, 45, 70, 39, 45, 48] {
                confirmed += frames as f32 * DT * rate;
                for frame in 0..frames {
                    if frame == frames - 1 {
                        prediction.observe_moved_by(7, Vec3::X * confirmed, 0, speed, speed, mover);
                    }
                    let sample = prediction.by_id.get_mut(&7).unwrap();
                    let (position, _) = advance_prediction(sample, DT, true);
                    if let Some(update) = sample.last_update {
                        assert_ne!(
                            update.band,
                            SnapBand::Pop,
                            "mounted speed={speed} frames={frames} jump={} span={:?}",
                            update.jump_sq.sqrt(),
                            sample.span_intervals
                        );
                    }
                    assert!(position.x >= previous && position.x <= confirmed);
                    assert!(
                        position.x - previous <= relay_step_bound(confirmed, previous),
                        "mounted frame jumped {} at rate {rate}",
                        position.x - previous
                    );
                    previous = position.x;
                }
            }
            for _ in 0..180 {
                let sample = prediction.by_id.get_mut(&7).unwrap();
                let (position, _) = advance_prediction(sample, DT, true);
                assert!(position.x >= previous && position.x <= confirmed);
                previous = position.x;
            }
            assert_eq!(previous, confirmed);
        }
    }

    /// The jumps of a standing player, and one of 9.2 yalms after short reports 0.41 s apart, that both
    /// clients received (docs/relayed-runner-clips-and-warp-paired-implement-084c-w776-20261226.json).
    #[test]
    fn a_relayed_player_is_placed_beyond_twelve_yalms_and_walked_within() {
        const DT: f32 = 1.0 / RELAY_BASIS_FPS;
        const REPORT_FRAMES: usize = 12;
        let mover = Mover::Client { mounted: false };
        for (short_reports, jump, placed) in [
            (0, 8.0, false),
            (0, 11.8, false),
            (15, 9.2, false),
            (0, 12.2, true),
            (0, 13.5, true),
            (0, 20.0, true),
            (15, 15.2, true),
        ] {
            let mut prediction = EntityPrediction::default();
            prediction.observe_moved_by(7, Vec3::ZERO, 0, 50, 50, mover);
            let mut x = 0.0;
            for _ in 0..short_reports {
                x += 0.6;
                prediction.observe_moved_by(7, Vec3::X * x, 0, 50, 50, mover);
                let sample = prediction.by_id.get_mut(&7).unwrap();
                for _ in 0..REPORT_FRAMES {
                    advance_prediction(sample, DT, true);
                }
            }
            prediction.observe_moved_by(7, Vec3::X * (x + jump), 0, 50, 50, mover);
            let sample = prediction.by_id.get_mut(&7).unwrap();
            let (position, _) = advance_prediction(sample, DT, true);
            let what = format!("{jump} yalms after {short_reports} reports");
            assert_eq!(position.x == x + jump, placed, "{what}");
            assert_eq!(sample.is_chasing(), !placed, "{what}");
            assert_eq!(
                sample.relayed_report() == Some(sample.server_pos),
                placed,
                "{what}"
            );
        }
    }

    #[test]
    fn remote_mount_changes_refresh_stationary_samples_and_preserve_teleports() {
        let mut prediction = EntityPrediction::default();
        for mounted in [false, true, false] {
            let mover = Mover::Client { mounted };
            prediction.observe_moved_by(7, Vec3::ZERO, 0, 16, 16, mover);
            assert_eq!(prediction.by_id[&7].mover, mover);
        }
        for mounted in [false, true] {
            let mover = Mover::Client { mounted };
            prediction.observe_moved_by(7, Vec3::ZERO, 0, 16, 16, mover);
            advance_prediction(prediction.by_id.get_mut(&7).unwrap(), 1.0 / 60.0, true);
            prediction.observe_moved_by(7, Vec3::X * 100.0, 0, 16, 16, mover);
            let sample = prediction.by_id.get_mut(&7).unwrap();
            let (position, _) = advance_prediction(sample, 1.0 / 60.0, true);
            assert_eq!(sample.last_update.unwrap().band, SnapBand::Pop);
            assert_eq!(position.x, 100.0);
        }
    }
}
