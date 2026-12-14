mod equipment_detail;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::OnceLock;
use std::time::Instant;

use serde::{Deserialize, Serialize};

pub fn process_monotonic_ms() -> u64 {
    static ANCHOR: OnceLock<Instant> = OnceLock::new();
    let start = ANCHOR.get_or_init(Instant::now);
    start.elapsed().as_millis() as u64
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum Stage {
    #[default]
    Idle,
    Authenticating,
    LobbyHandshake,
    MapBootstrap,
    Zoning,
    InZone,
    Disconnected,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlowfishStatus {
    Waiting,
    Sent,
    Accepted,
    PendingZone,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub pos: Vec3,

    pub heading: u8,

    #[serde(default = "default_speed")]
    pub speed: u8,

    #[serde(default = "default_speed")]
    pub speed_base: u8,
}

fn default_speed() -> u8 {
    25
}

fn default_fps() -> u32 {
    60
}

fn default_true() -> bool {
    true
}

impl Default for Position {
    fn default() -> Self {
        Self {
            pos: Vec3::default(),
            heading: 0,
            speed: default_speed(),
            speed_base: default_speed(),
        }
    }
}

#[inline]
pub fn heading_to_forward(heading: u8) -> (f32, f32) {
    let angle = (heading as f32) * std::f32::consts::TAU / 256.0;
    (angle.cos(), -angle.sin())
}

pub fn next_target_by_distance(
    entities: &[Entity],
    from: Vec3,
    current: Option<u32>,
) -> Option<u32> {
    if entities.is_empty() {
        return None;
    }
    let mut order: Vec<(&Entity, f32)> = entities
        .iter()
        .map(|e| {
            let dx = e.pos.x - from.x;
            let dy = e.pos.y - from.y;
            (e, dx * dx + dy * dy)
        })
        .collect();
    order.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let ids: Vec<u32> = order.iter().map(|(e, _)| e.id).collect();
    match current.and_then(|id| ids.iter().position(|&i| i == id)) {
        Some(p) => Some(ids[(p + 1) % ids.len()]),
        None => Some(ids[0]),
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Pc,
    Npc,
    Mob,
    Pet,
    Other,
}

pub const MODEL_RADIUS_PC: f32 = 0.35;
pub const MODEL_RADIUS_NPC: f32 = 0.5;
pub const MODEL_RADIUS_MOB: f32 = 0.55;
pub const MODEL_RADIUS_PET: f32 = 0.4;
pub const MODEL_RADIUS_OTHER: f32 = 0.5;

pub const CONTACT_GAP: f32 = 0.0;

pub fn model_radius(kind: EntityKind) -> f32 {
    match kind {
        EntityKind::Pc => MODEL_RADIUS_PC,
        EntityKind::Npc => MODEL_RADIUS_NPC,
        EntityKind::Mob => MODEL_RADIUS_MOB,
        EntityKind::Pet => MODEL_RADIUS_PET,
        EntityKind::Other => MODEL_RADIUS_OTHER,
    }
}

/// The wire speed decode lives in kuluu-snapshot so the render layer (which cannot depend on
/// kuluu-session at runtime) and the session reactor share one source of truth; re-exported here
/// for the existing `kuluu_session::state::{...}` call sites.
pub use kuluu_snapshot::speed::{
    move_speed_ratio, move_speed_yps, walk_speed_yps, AUTHORED_ANIM_RATE, BASE_PACKET_SPEED,
    MAX_MOVE_SPEED_YPS, MOUNTED_SPEED_MULTIPLIER, SPEED_TO_YPS, WALK_SPEED_DIVISOR,
    WALK_SPEED_SCALE,
};

pub use kuluu_snapshot::ActorRelation;

fn merge_kind(existing: EntityKind, incoming: EntityKind) -> EntityKind {
    use EntityKind::*;
    match (existing, incoming) {
        (Pc | Npc | Mob | Pet, Other) => existing,
        _ => incoming,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub id: u32,

    pub act_index: u16,
    pub kind: EntityKind,
    pub name: Option<String>,
    pub pos: Vec3,
    pub heading: u8,

    pub hp_pct: Option<u8>,

    #[serde(default)]
    pub bt_target_id: u32,

    /// Head-look target: the targid (act_index) this entity has selected, from
    /// PosHead Flags0. Drives the head turn other clients see. Lives in the
    /// Position block, so preserved across non-position updates (like `pos`).
    #[serde(default)]
    pub face_target: u16,

    /// Identity and authored timing of the latest position packet, independent of snapshot repetition.
    #[serde(default)]
    pub position_update: Option<kuluu_snapshot::PositionUpdate>,

    /// entity_update namevis byte (PosHead flags3 top byte), written under
    /// UPDATE_HP — vendor/server/src/map/packets/entity_update.cpp CEntityUpdatePacket::updateWith put
    /// `ref<uint8>(0x2B) = PEntity->namevis` inside `if (updatemask & UPDATE_HP)`.
    /// The packet buffer is zero-filled, so a POS-only update carries no namevis:
    /// `None` until the first General-block update does, preserved across
    /// pos-only updates like `char_flags`.
    #[serde(default)]
    pub name_vis: Option<u8>,

    #[serde(default)]
    pub claim_id: u32,

    #[serde(default)]
    pub speed: u8,

    #[serde(default)]
    pub speed_base: u8,

    #[serde(skip)]
    pub look: Option<ffxi_proto::decode::LookData>,

    /// NPC animation/animationsub; `animationsub != 0` marks effect NPCs
    /// (brazier/lamp/torch flames). Preserved across pos-only updates like `look`.
    #[serde(skip)]
    pub npc_state: Option<ffxi_proto::decode::NpcState>,

    /// `Flags1`/`Flags2`/`Flags3` of the last General-block update. Drives the
    /// retail nameplate colour and icon markers. Preserved across pos-only
    /// updates like `look`, since the server only refreshes the words when the
    /// General send-flag bit is set.
    #[serde(skip)]
    pub char_flags: Option<ffxi_proto::decode::CharFlags>,

    /// Live LSB STATUS_TYPE byte, refreshed every update (the server writes it
    /// unconditionally, unlike npc_state's UPDATE_HP-gated fields). 0 = NORMAL.
    /// Authoritative for target eligibility; see `kuluu_snapshot::Entity`.
    #[serde(default)]
    pub status: u8,

    /// `Flags6.MountIndex` of the last General-block update. Says which mount,
    /// never whether one is being ridden — that is `npc_state.animation`.
    /// Preserved across pos-only updates like `look`, for the same reason.
    #[serde(skip)]
    pub mount_id: Option<u8>,

    /// `GP_SERV_CHAR_PC.MonstrosityFlags` (body 0x3A) of the last Model-block
    /// update. Written only under `SendFlg.Model` — vendor/server/src/map/packets/
    /// char_update.cpp `CCharUpdatePacket::updateWith` — so a General-block update
    /// does not refresh it; preserved across non-Model updates like `mount_id`.
    /// Drives the retail Monstrosity nameplate marker (0xAB).
    #[serde(skip)]
    pub monstrosity: Option<bool>,

    /// `Flags4.JobMasterFlag` of the last non-despawn 0x0D. Unlike the General
    /// words in `char_flags`, LSB writes it on every update, outside all SendFlg
    /// blocks (vendor/server/src/map/packets/char_update.cpp "Fields that are
    /// always checked if this isnt a despawn packet"), so it refreshes even on
    /// pos-only updates. PC-only; folded into `char_flags` at upsert time.
    #[serde(skip)]
    pub job_master_display: Option<bool>,
}

/// Which retail colour a run of a chat line takes. Retail renders some
/// substitutions apart from the text around them — the item name in
/// "You find a [lizard tail] on the Rock Lizard." is green against the rest
/// (`.agents/skills/retail-observe/references/treasure-pool-chat.md`).
/// Projected to `kuluu_snapshot::ChatSpanKind` by `wire_translate`.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatSpanKind {
    Text,
    Item,
    KeyItem,
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct ChatSpan {
    pub text: String,
    pub kind: ChatSpanKind,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatLine {
    pub channel: ChatChannel,
    pub sender: String,
    pub text: String,

    pub server_ts: u32,

    /// Per-substitution colouring, for the lines retail renders multicoloured.
    /// Empty means the whole line takes the channel colour; when set, the
    /// concatenated span text equals `text`.
    #[serde(default)]
    pub spans: Vec<ChatSpan>,

    /// The actor relation of a third-party hit or miss line.
    #[serde(default)]
    pub relation: Option<ActorRelation>,
}

/// Whether the local player has acted on a pool item
/// (`GC_ITEM_TROPHY_ENTRY_KIND`, s2c 0x0D2 `Entry`).
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TreasureEntry {
    #[default]
    None,
    Passed,
    Lotted,
}

/// One occupied treasure-pool slot. `start_time` is the server's own clock
/// reading at the drop (s2c 0x0D2 `StartTime`), so it is only meaningful as a
/// difference against later drops, not as a wall clock.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreasurePoolSlot {
    pub slot: u8,
    pub item_id: u16,
    pub item_name: String,
    pub count: u32,
    pub dropper: String,
    pub start_time: u32,
    pub own_entry: TreasureEntry,
    pub own_lot: Option<u16>,
    pub winner: Option<String>,
    pub winner_lot: u16,
    /// Each party member's lot (`Some`) or pass (`None`) from s2c 0x0D3, in
    /// arrival order. Members who have not acted are absent.
    #[serde(default)]
    pub decisions: Vec<TreasureDecision>,
}

/// One party member's decision on a pool item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreasureDecision {
    pub name: String,
    pub lot: Option<u16>,
}

impl ChatLine {
    /// A line with no per-substitution colouring — the common case.
    pub fn plain(channel: ChatChannel, sender: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            channel,
            sender: sender.into(),
            text: text.into(),
            ..Default::default()
        }
    }

    /// A line whose spans carry retail's colouring; `text` is kept as their
    /// concatenation so every plain-text consumer still reads the whole line.
    pub fn spanned(channel: ChatChannel, spans: Vec<ChatSpan>) -> Self {
        Self {
            channel,
            text: spans.iter().map(|s| s.text.as_str()).collect(),
            spans,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatChannel {
    Say,
    Shout,
    Tell,
    Party,
    Linkshell,
    Yell,
    /// Chat kind 33, the Unity group channel. The log prints it as
    /// `{sender} text`.
    Unity,
    System,
    /// The catch-all for chat kinds with no dedicated channel, and so the
    /// default a partially-built line starts from.
    #[default]
    Other,

    Battle,

    Debug,

    /// Chat kind 8 MESSAGE_EMOTION: canned-emote lines the client composes
    /// from its DAT, plus free-form /em text
    /// (vendor/server/src/map/enums/chat_message_type.h CHAT_MESSAGE_TYPE MESSAGE_EMOTION).
    Emote,

    /// One line of the server message the server sends at login (s2c 0x04D).
    ServerMessage,

    /// The area line the client prints in the log on zone entry.
    Area,

    /// A line from a game message table printed without a speaker: a zone
    /// dialog entry or a system message. `log_mode` is the chat-log message
    /// type the entry selects, when it carries one.
    GameMessage {
        log_mode: Option<u8>,
    },

    /// A line of the second linkshell.
    Linkshell2,

    /// A line of the Assist J channel.
    AssistJ,

    /// A line of the Assist E channel.
    AssistE,
}

impl ChatChannel {
    pub fn from_chat_kind(kind: u8) -> Self {
        use ffxi_proto::map::chat_kind as k;
        match kind {
            k::SAY | k::NS_SAY => Self::Say,
            k::SHOUT | k::NS_SHOUT => Self::Shout,
            k::TELL => Self::Tell,
            k::PARTY | k::NS_PARTY => Self::Party,
            k::LINKSHELL | k::NS_LINKSHELL => Self::Linkshell,
            k::LINKSHELL2 | k::NS_LINKSHELL2 => Self::Linkshell2,
            k::YELL => Self::Yell,
            k::UNITY => Self::Unity,
            k::ASSIST_J => Self::AssistJ,
            k::ASSIST_E => Self::AssistE,
            k::SYSTEM_1 | k::SYSTEM_2 | k::SYSTEM_3 => Self::System,

            k::EMOTION => Self::Emote,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Diagnostics {
    pub stage: Option<Stage>,
    pub blowfish_status: Option<BlowfishStatus>,
    pub sync_in: Option<u16>,
    pub sync_out: Option<u16>,

    pub last_server_packet_age_ms: Option<u64>,

    pub cert_sha256: Option<String>,
    pub map_server_addr: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetStats {
    pub send_bps: u32,
    pub recv_bps: u32,
    pub send_health: u8,
    pub recv_health: u8,
}

/// Self-character stat block, folded from s2c 0x061 (CLISTATUS). `bonus`/`resist`
/// are signed gear/buff deltas; `ilvl` is the amount above 99 the server sends
/// (0 when the character has no item-level gear).
/// See ffxi_proto::decode::CliStatus.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharStatsRaw {
    pub hp_max: u32,
    pub mp_max: u32,
    pub bp_base: [u16; 7],
    pub bonus: [i16; 7],
    pub attack: u16,
    pub defense: u16,
    pub resist: [i16; 8],
    pub ilvl: u8,
    pub exp: u16,
    pub exp_next: u16,
    pub su_level: u8,
    pub nation: u8,
    pub rank: u16,
    /// Master level block of s2c 0x061: job, level, flags (bit 0 unlocked,
    /// bit 1 highlight), exemplar points and points to the next level.
    pub mastery_job: u8,
    pub master_level: u8,
    pub mastery_flags: u8,
    pub exemplar_points: u32,
    pub exemplar_next: u32,
}

/// s2c 0x00A myroom cluster; present only while inside a Mog House. `model`
/// is an interior model id, not a zone id
/// (vendor/server/src/map/packets/s2c/0x00a_login.cpp GetMogHouseModelID).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MyRoomInfo {
    pub model: u16,
    pub sub_map: u8,
    pub exit_bit: u8,
}

/// s2c 0x01B JOB_INFO; `job_levels` is indexed by JOBTYPE and `unlocked` bit 0
/// is the subjob-feature flag, not a job
/// (vendor/server/src/map/packets/s2c/0x01b_job_info.h).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobInfoState {
    pub mjob_no: u8,
    pub sjob_no: u8,
    pub unlocked: u32,
    pub sub_job_unlocked: bool,
    pub job_levels: [u8; ffxi_proto::decode::JobInfo::MAX_JOBTYPE],
    /// Equipment slots the server has locked, bit N for equipment slot N.
    #[serde(default)]
    pub equip_lock_slots: u16,
}

impl From<ffxi_proto::decode::JobInfo> for JobInfoState {
    fn from(j: ffxi_proto::decode::JobInfo) -> Self {
        Self {
            mjob_no: j.mjob_no,
            sjob_no: j.sjob_no,
            unlocked: j.unlocked,
            sub_job_unlocked: j.sub_job_unlocked,
            job_levels: j.job_levels,
            equip_lock_slots: j.equip_lock_slots,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionState {
    pub stage: Stage,
    pub account_id: Option<u32>,
    pub char_id: Option<u32>,
    /// Complete self vitals arrived for this identity in the current map session.
    /// Roster entries alone do not establish readiness.
    #[serde(default)]
    pub self_vitals_ready: bool,
    pub self_pet_targid: Option<u16>,
    /// Zone-scoped master act index by pet act index, reconciled from entity ownership receipts.
    #[serde(default)]
    pub entity_masters: std::collections::BTreeMap<u16, u16>,
    pub character: Option<String>,
    pub zone_id: Option<u16>,
    pub entities: Vec<Entity>,

    /// Wire-id → index into [`Self::entities`]. Maintained in lockstep by every
    /// `apply_event` arm that mutates the Vec, so self/lookup paths are O(1)
    /// instead of O(N) scans. Transient: not serialized (nothing deserializes
    /// `SessionState` today); rebuilt from scratch on zone change, and after a
    /// single removal, since `retain` shifts every index after the removed slot.
    #[serde(skip)]
    pub entity_index: HashMap<u32, usize>,

    /// Entity ids whose records changed since the last drain of this set.
    /// Stamped by the same `apply_event` arms that mutate [`Self::entities`] —
    /// only when something actually changed — and drained by the translator to
    /// build O(changed) scene deltas instead of full snapshots. A zone change
    /// clears it (the repopulating upserts stamp back in). Transient: not
    /// serialized.
    #[serde(skip)]
    pub pending_entity_upserts: HashSet<u32>,

    /// Entity ids removed since the last drain, plus every live id at a zone
    /// change (see `pending_entity_upserts`). An id present in both sets was
    /// upserted then removed within one batch: removal wins — the translator
    /// must not emit it. Transient: not serialized.
    #[serde(skip)]
    pub pending_entity_removals: HashSet<u32>,

    pub party: Vec<PartyMember>,

    /// Monotonically increasing counter, bumped on every `ZoneChanged`. The
    /// renderer's party-frame content key includes this so a zone transition
    /// forces a UI rebuild, even when the party data looks identical.
    #[serde(default)]
    pub zone_generation: u64,

    pub chat: Vec<ChatLine>,

    /// Lines already evicted from `chat` by [`CHAT_HISTORY_CAP`], so
    /// `chat_dropped + i` is the absolute history index of `chat[i]`. The viewer
    /// merges its local toasts against that index; anything derived from the
    /// live position renumbers on every eviction (kuluu-zvc3).
    pub chat_dropped: u64,

    /// The 10 treasure-pool slots, indexed by `TrophyItemIndex`. Cleared on
    /// zone change: a player's lot/pass state only lives as long as they stay
    /// in the zone and party
    /// (research/XiPackets/world/server/0x00D2).
    #[serde(default)]
    pub treasure_pool: Vec<Option<TreasurePoolSlot>>,

    /// Name of the character whose party invitation is pending (s2c 0x0DC).
    /// Cleared when the player answers, joins, or changes zone.
    #[serde(default)]
    pub party_invite: Option<String>,

    /// Player-to-player trade (s2c 0x021-0x025); cleared on zone change.
    #[serde(default)]
    pub player_trade: kuluu_snapshot::PlayerTrade,

    pub diagnostics: Diagnostics,

    #[serde(default)]
    pub net_stats: NetStats,

    #[serde(default)]
    pub inventory: Inventory,

    /// Placed furnishings, one per container slot, in container and slot
    /// order. Only s2c 0x020 carries extdata, so a later 0x01F for the same
    /// item keeps its entry; a different item or an emptied slot drops it.
    #[serde(default)]
    pub furnishings: Vec<kuluu_snapshot::FurnishingPlacement>,

    /// Standard augments, one per augmented container slot, in container and
    /// slot order. Only s2c 0x020 carries extdata, so a later 0x01F for the
    /// same item keeps its entry; a different item or an emptied slot drops it.
    #[serde(default)]
    pub item_augments: Vec<kuluu_snapshot::ItemAugments>,

    #[serde(default)]
    pub item_escutcheons: Vec<kuluu_snapshot::ItemEscutcheon>,

    #[serde(default)]
    pub current_goal: Option<ReactorGoalSnapshot>,

    #[serde(default)]
    pub last_reconnect: Option<ReconnectInfo>,

    #[serde(default = "default_fps")]
    pub target_fps: u32,

    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    pub name_misses: VecDeque<NameExtractionMiss>,

    #[serde(default)]
    pub dialog: Option<DialogState>,

    #[serde(default)]
    pub shop: Option<ShopState>,

    #[serde(default)]
    pub status_icons: Vec<u16>,

    #[serde(default)]
    pub status_icon_expiries: Vec<u32>,

    #[serde(default)]
    pub ability_recasts: Vec<(u16, u32)>,

    #[serde(default)]
    pub logout_countdown: Option<LogoutCountdown>,

    #[serde(default)]
    pub death_homepoint_secs: Option<u32>,

    /// Server-offered alternative to returning home while dead (s2c 0x0F9,
    /// vendor/server/src/map/packets/s2c/0x0f9_res.cpp).
    /// `None` is the ordinary home-point-only menu.
    #[serde(default)]
    pub death_menu_offer: Option<ffxi_proto::decode::DeathMenuOffer>,

    #[serde(default)]
    pub current_weather: Option<u16>,

    /// The weather fade length the last weather update carried, in Vana'diel minutes.
    #[serde(default)]
    pub current_weather_transition_minutes: u16,

    /// The ids of the last s2c 0x077 list. A gated actor stays hidden unless this list names
    /// it. `None` until the first list arrives, which hides every gated actor
    /// (docs/actor-auto-run-generator-observations-20261129.json, rule `hidden-npc-gate`).
    #[serde(default)]
    pub visibility_list: Option<Vec<u32>>,

    #[serde(default = "default_equipment")]
    pub equipment: [Option<EquippedRef>; EQUIPMENT_SLOTS],

    #[serde(default)]
    pub char_stats: Option<CharStatsRaw>,

    /// Raw s2c 0x062 CLISTATUS2 skill table (index = skill id); empty until received.
    #[serde(default)]
    pub skill_base: Vec<u16>,

    /// Raw s2c 0x113 / 0x118 CURRENCIES bodies; empty until requested and received.
    #[serde(default)]
    pub currencies_1: Vec<u8>,
    #[serde(default)]
    pub currencies_2: Vec<u8>,

    #[serde(default)]
    pub conquest_world: Option<kuluu_snapshot::ConquestWorld>,
    #[serde(default)]
    pub conquest_points: Option<kuluu_snapshot::ConquestPoints>,
    #[serde(default)]
    pub conquest_receipt: u64,

    /// The zones the character has visited, from the last zone-in.
    #[serde(default)]
    pub zones_visited: Vec<u8>,

    /// The last crystal synthesis result of this session.
    #[serde(default)]
    pub synthesis_result: Option<kuluu_snapshot::SynthesisResult>,

    /// The Records of Eminence log from the last s2c 0x111 of this session.
    #[serde(default)]
    pub roe_active_log: Option<kuluu_snapshot::RoeActiveLog>,
    /// The Unity Information values; cleared on disconnect.
    #[serde(default)]
    pub unity_info: kuluu_snapshot::UnityInfoValues,
    pub progression: kuluu_snapshot::ProgressionValues,
    #[serde(default)]
    pub synthesis_receipt: u64,

    #[serde(default)]
    pub spells_known: Vec<u16>,

    #[serde(default)]
    pub job_abilities_known: Vec<u16>,

    #[serde(default)]
    pub weaponskills_known: Vec<u16>,

    #[serde(default)]
    pub pet_abilities_known: Vec<u16>,

    /// Complete spell bitmap receipt, retained across zoning; not current-job freshness.
    #[serde(default)]
    pub spells_known_received: bool,

    /// Qualifies all four command sets. Legacy events without traits leave this false.
    /// Receipt does not establish current job or weapon freshness.
    #[serde(default)]
    pub command_data_received: bool,

    /// None is unknown; Some(empty) is an acquired empty trait bitmap.
    #[serde(default)]
    pub job_traits_known: Option<Vec<u16>>,

    /// Complete advertised MountID catalog for this actor; None is unknown, Some(empty) is received empty.
    /// Retained across same-character zoning; membership does not establish current use permission.
    #[serde(default)]
    pub mounts_known: Option<Vec<u8>>,

    #[serde(default)]
    pub key_items: Vec<u16>,

    #[serde(default)]
    pub key_items_seen: Vec<u16>,

    #[serde(default)]
    pub self_fishing: Option<SelfFishing>,

    /// Legacy presentation status, updated by server receipts, target changes, and local mount cues.
    #[serde(default)]
    pub self_server_status: u8,

    /// Last genuine self 0x037 status in the current actor and zone receipt scope.
    /// None is unknown. This receipt does not establish current battle permission or freshness.
    #[serde(default)]
    pub received_self_server_status: Option<u8>,

    /// Genuine LOGIN self word within the conservatively retained current actor and zone receipt scope.
    /// None is unknown; this does not infer a Magic mode or permission.
    #[serde(default)]
    pub received_self_login_form: Option<u16>,

    /// Independent complete CLISTATUS main-job receipt; JOB_INFO does not populate this fact.
    #[serde(default)]
    pub received_clistatus_main_job: Option<u8>,

    /// Genuine self CHAR_STATUS slots in the current actor and zone receipt scope.
    /// Empty slots remain distinct from unknown reception and MISCDATA icon data.
    #[serde(default)]
    pub received_self_status_effects: Option<[Option<u16>; 32]>,

    /// Coherent CLISTATUS job context, independent from legacy job information.
    #[serde(default)]
    pub received_clistatus_jobs: Option<kuluu_snapshot::CliStatusJobContext>,

    /// Complete ABIL_RECAST reception, independent from the filtered timer vector.
    #[serde(default)]
    pub ability_recasts_received: bool,
    #[serde(default)]
    pub self_chat_sources: Option<kuluu_snapshot::SelfChatSources>,
    #[serde(default)]
    pub self_blue_magic_sources: Option<kuluu_snapshot::SelfBlueMagicSources>,
    /// The own automaton set; None until a main-job PUP receipt, and cleared when the job,
    /// zone or session changes.
    #[serde(default)]
    pub self_automaton: Option<kuluu_snapshot::SelfAutomaton>,
    /// The own Monstrosity record and MISCDATA blocks; empty until received, and cleared
    /// when the main job is not Monstrosity, on logout and on disconnect.
    #[serde(default)]
    pub monstrosity: ffxi_proto::monstrosity::MonstrosityState,
    #[serde(skip)]
    pub blue_magic_receipts: crate::blue_magic_sources::BlueMagicReceiptState,
    #[serde(skip)]
    pub chat_receipts: crate::chat_sources::ChatReceiptState,

    /// Complete subtype-five per-job words; None remains unknown.
    #[serde(default)]
    pub received_miscdata_job_operands: Option<[u16; 24]>,

    /// Read-only projection of the serial transport owner's counter ledger.
    #[serde(default)]
    pub spell_recasts: Option<kuluu_snapshot::SpellRecastSnapshot>,
    /// Transient transport version floor; retained after projection removal.
    #[serde(skip)]
    #[doc(hidden)]
    pub spell_recast_version: (u64, u64),

    /// 0x037's `mount_id`, paired with `self_server_status`: which mount we are on,
    /// while that byte says we are on one at all.
    #[serde(default)]
    pub self_mount_id: u8,

    /// Latched when a cutscene's 0x7E mount cue arms the local player's mount
    /// (`AgentEvent::CsMountArmed`): the cue is a client-side write the server
    /// never sees. The override lasts only through the event or until the
    /// server confirms the mount (vendor/server/scripts/effects/mounted.lua).
    #[serde(default)]
    pub cs_mount_armed: bool,

    /// Latched self appearance from 0x00A LOGIN / 0x051 GRAP_LIST. Ordering
    /// proof: 0x051 can land before self's entity exists, and `ZoneChanged`
    /// clears `entities`, so the last-known look is re-applied on upsert.
    #[serde(skip)]
    pub self_look: Option<ffxi_proto::decode::LookData>,

    /// Projection of the reactor's in-flight cast/action for the Enhanced cast
    /// bar. The reactor's `CastInFlight` is the authoritative owner; this is the
    /// serializable view it republishes each tick (mirrors `self_fishing`).
    #[serde(default)]
    pub self_casting: Option<SelfCasting>,

    #[serde(default)]
    pub myroom: Option<MyRoomInfo>,

    /// The map number whose model an event scene map (opcode 0x34) shows in
    /// place of the current zone's. Cleared by 0x35, event end and zone change.
    #[serde(default)]
    pub event_scene_zone: Option<u16>,

    /// The sub-area interior an event opened (opcode 0x75 case 0), shown in
    /// place of its shell. Cleared with the scene map: by 0x34, 0x35, event
    /// end and zone change.
    #[serde(default)]
    pub event_scene_sub_area: Option<u16>,

    /// Looks a running event gave its actors (opcode 0xB6 cases 0x0B and
    /// 0x16), by server id. The snapshot draws each in place of the
    /// server's look until the event ends or the zone changes.
    #[serde(default)]
    pub event_looks: BTreeMap<u32, ffxi_proto::decode::LookData>,

    /// Model scale percents a running event gave its actors (opcode 0xB6
    /// cases 0x0F and 0x17), by server id, with the same lifetime as
    /// [`Self::event_looks`].
    #[serde(default)]
    pub event_scales: BTreeMap<u32, u16>,

    /// The scene wind pair a running event set (opcode 0x97). Cleared by
    /// event end and zone change, which return the zone wind.
    #[serde(default)]
    pub event_wind: Option<kuluu_snapshot::EventWind>,

    /// The scene weather a running event set (0xAE sub 0 or 0x77). It hides
    /// [`Self::current_weather`] until 0x78, event end or a zone change.
    #[serde(default)]
    pub event_weather: Option<kuluu_snapshot::EventWeather>,

    /// Event flag bits by server id (the actor flag opcodes). A zone change
    /// drops them; event end clears the few that
    /// [`kuluu_snapshot::EventActorFlags::end_event`] names.
    #[serde(default)]
    pub event_actor_flags: BTreeMap<u32, kuluu_snapshot::EventActorFlags>,

    /// `SubMapNumber` the server reported in 0x00A LOGIN
    /// (`PChar->loc.boundary`): which sub-area interior the character is
    /// standing in on arrival. Cleared by a zone change, so it only ever
    /// describes the zone currently loaded.
    #[serde(default)]
    pub sub_area: Option<u16>,
    #[serde(default)]
    pub voyage: Option<kuluu_snapshot::Voyage>,

    #[serde(default)]
    pub mog_zone_flag: bool,

    #[serde(default)]
    pub job_info: Option<JobInfoState>,

    /// 2F-unlock bit from the self 0x067 CharSync
    /// (vendor/server/src/map/packets/char_sync.cpp CCharSyncPacket::CCharSyncPacket); `None` until one lands.
    #[serde(default)]
    pub mh_2f_unlocked: Option<bool>,

    /// Whether the Mog House belongs to another character, from the self
    /// 0x067 CharSync; `None` until one lands.
    #[serde(default)]
    pub mh_guest: Option<bool>,

    #[serde(default)]
    pub storage_access: Option<kuluu_snapshot::StorageAccessFacts>,

    /// Job-emote unlock bitfield from s2c 0x11A (bit = job id - 1); `None`
    /// until the server answers a 0x119 EMOTE_LIST request.
    #[serde(default)]
    pub emote_jobs: Option<u32>,

    /// Chair unlock bitfield from s2c 0x11A.
    #[serde(default)]
    pub emote_chairs: Option<u16>,

    #[serde(default)]
    pub delivery_box: DeliveryBoxState,

    #[serde(default)]
    pub check_result: Option<CheckResult>,
    #[serde(default)]
    pub chat_filter_words: Option<[u32; 2]>,

    /// s2c 0x0CA answer to the same /check: the target's bazaar message. The
    /// packet carries no target id, only `sName`, so it is kept beside
    /// `check_result` rather than merged into it.
    #[serde(default)]
    pub check_message: Option<CheckMessage>,

    /// The bazaar we are currently browsing (c2s 0x105 → s2c 0x105 rows).
    #[serde(default)]
    pub bazaar: Option<BazaarView>,

    #[serde(default)]
    pub auction: AuctionState,

    /// The last Party > Member List answer. A window reads it; this state
    /// keeps the last answer until the next request.
    #[serde(default)]
    pub party_member_list: PartyMemberList,
    pub linkshell_roster: LinkshellRoster,
    /// The player search of this zone. A zone change or a disconnect drops it.
    #[serde(default)]
    pub player_search: PlayerSearch,

    /// Server-driven wide-scan (tracking) list, accumulated between the s2c 0x0F6
    /// ListStart/ListEnd frames; `tracked` follows s2c 0x0F5.
    #[serde(default)]
    pub widescan: WidescanList,

    /// A local stop (c2s 0x0F6) ended tracking. Late s2c 0x0F5 positions that
    /// were already in flight are ignored until the next Track request.
    #[serde(skip)]
    pub widescan_track_stopped: bool,
}

/// s2c 0x0CA INSPECT_MESSAGE: the checked PC's bazaar/seek message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckMessage {
    pub name: String,
    pub message: String,
}

/// A bazaar being browsed. Rows are keyed by the seller's LOC_INVENTORY slot
/// because the server refreshes single rows in place after each purchase
/// (vendor/server/src/map/packets/c2s/0x106_bazaar_buy.cpp GP_CLI_COMMAND_BAZAAR_BUY::process).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BazaarView {
    pub seller_id: u32,
    pub seller_index: u16,
    pub seller_name: String,
    pub items: Vec<BazaarItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BazaarItem {
    pub index: u8,
    pub item_no: u16,
    pub quantity: u32,
    /// Seller's asking price per unit, before tax.
    pub price: u32,
    /// Zone tax in hundredths of a percent; the buyer-facing total is computed
    /// where it is displayed (`kuluu_snapshot::BazaarEntry::total_price`).
    pub tax_rate: u16,
}

pub const AUCTION_SLOTS: usize = ffxi_proto::decode::AUCTION_SLOT_COUNT as usize;

/// Auction House model. The counter menu rides s2c 0x04C (map server); the
/// browse catalog and price history come from the search server
/// ([`crate::search_client`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AuctionState {
    /// Set by the s2c Open push; the close is client-local, so it only clears
    /// on zone change (the counter NPC is zone-local, like a bazaar seller).
    pub open: bool,
    /// Counts server Open pushes. Consumers that miss the event edge still see
    /// each open exactly once by comparing generations (kuluu-next-q86).
    pub open_generation: u32,
    pub browse: Option<AhCatalogView>,
    pub history: AuctionHistory,
    pub sales_status: [Option<AhSaleStatus>; AUCTION_SLOTS],
    /// Last AskCommit fee quote; consumed by `AgentCommand::AhSellConfirm`.
    pub fee_quote: Option<AhFeeQuote>,
    pub busy: Option<AuctionBusy>,
}

/// Price-history lookup state for the item being priced. The search server
/// may be slow or unreachable, so a failed lookup is a normal state that the
/// Price Set window renders without rows, not an error to report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuctionHistory {
    /// No lookup since the last reset.
    #[default]
    Idle,
    /// A lookup is in flight; rows from an earlier item are not shown.
    Pending,
    /// The server answered with at least one sale.
    Entries(AhHistoryView),
    /// The server answered with no sales.
    Empty(AhHistoryView),
    /// The lookup failed (timeout, unreachable, malformed reply). Detail goes to tracing only.
    Unavailable,
}

impl AuctionHistory {
    /// Classify a server answer.
    pub fn from_answer(view: AhHistoryView) -> Self {
        if view.sales.is_empty() {
            Self::Empty(view)
        } else {
            Self::Entries(view)
        }
    }

    /// The answered history, if the server replied.
    pub fn view(&self) -> Option<&AhHistoryView> {
        match self {
            Self::Entries(v) | Self::Empty(v) => Some(v),
            Self::Idle | Self::Pending | Self::Unavailable => None,
        }
    }
}

/// Party > Member List rows from the search server (TCP_GROUP_LIST), in
/// server order. `group_id` is the party id from s2c 0x0E1.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartyMemberList {
    /// No request since the session started.
    #[default]
    Idle,
    /// s2c 0x0E1 arrived; the search-server query is in flight.
    Pending { group_id: u32 },
    /// The search server answered.
    Rows {
        group_id: u32,
        members: Vec<ffxi_proto::search::SearchPlayer>,
    },
    /// The query failed; a window shows no rows.
    Unavailable { group_id: u32 },
}

/// Linkshell > Link List rows from the search server. `request` is the id the
/// menu chose for the query; only the pending request's answer is accepted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkshellRoster {
    #[default]
    Idle,
    Pending {
        shell_id: u32,
        request: u64,
    },
    Rows {
        shell_id: u32,
        request: u64,
        members: Vec<ffxi_proto::search::SearchPlayer>,
    },
    Unavailable {
        shell_id: u32,
        request: u64,
    },
}

impl LinkshellRoster {
    fn pending_request(&self) -> Option<(u32, u64)> {
        match self {
            Self::Pending { shell_id, request } => Some((*shell_id, *request)),
            _ => None,
        }
    }
}

/// A player search from the search server. `revision` is the client's id
/// for the query; only the pending revision's answer is accepted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerSearch {
    #[default]
    Idle,
    Pending {
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
    },
    Rows {
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
        /// The count the server reported.
        total: u16,
        players: Vec<ffxi_proto::search::SearchPlayer>,
    },
    Unavailable {
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
    },
}

impl PlayerSearch {
    fn pending(&self) -> Option<(u64, kuluu_snapshot::PlayerSearchScope)> {
        match self {
            Self::Pending { revision, scope } => Some((*revision, *scope)),
            _ => None,
        }
    }
}

/// Which retail spinner the in-flight AH op renders ("Downloading data .." /
/// "Placing bid ...", observation record
/// .agents/skills/retail-observe/references/auction-house.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuctionBusy {
    Downloading,
    PlacingBid,
}

/// One category's full catalog (all TCP_AH_REQUEST pages merged).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhCatalogView {
    pub category: u8,
    pub total: u16,
    pub listings: Vec<AhListingView>,
}

/// Serde mirror of `ffxi_proto::search::AhListing` — open-listing counts (the
/// retail catalog's bracketed `[N]` stock numbers), never prices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhListingView {
    pub item_id: u16,
    /// Singles currently up for sale; 0 = none listed.
    pub singles_for_sale: u32,
    /// Stacks currently up for sale; `None` = item is not stackable.
    pub stacks_for_sale: Option<u32>,
}

impl From<ffxi_proto::search::AhListing> for AhListingView {
    fn from(l: ffxi_proto::search::AhListing) -> Self {
        Self {
            item_id: l.item_id,
            singles_for_sale: l.singles_for_sale,
            stacks_for_sale: l.stacks_for_sale,
        }
    }
}

/// Serde mirror of `ffxi_proto::search::AhHistory` plus the request's
/// single-vs-stack form, which the response does not echo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhHistoryView {
    pub item_id: u16,
    pub stack: bool,
    /// Count of open listings of the requested form; not a price.
    pub open_listings: u32,
    pub category: u16,
    pub sales: Vec<AhSaleView>,
}

impl AhHistoryView {
    pub fn from_wire(h: ffxi_proto::search::AhHistory, stack: bool) -> Self {
        Self {
            item_id: h.item_id,
            stack,
            open_listings: h.open_listings,
            category: h.category,
            sales: h.sales.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhSaleView {
    pub price: u32,
    pub sell_date: u32,
    pub seller: String,
    pub buyer: String,
}

impl From<ffxi_proto::search::AhSale> for AhSaleView {
    fn from(s: ffxi_proto::search::AhSale) -> Self {
        Self {
            price: s.price,
            sell_date: s.sell_date,
            seller: s.seller,
            buyer: s.buyer,
        }
    }
}

/// One populated sales-status slot. Serde mirror of the
/// `ffxi_proto::decode::AuctionSaleSlot` Parcel fields the client uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhSaleStatus {
    pub stat: u8,
    pub item_no: u16,
    /// 1 for a single, the stack size for a stack (GP_SERV_COMMAND_AUC slot
    /// constructor writes `1 - stack`).
    pub quantity: u8,
    pub price: u32,
    /// The market the listing belongs to. The reference compares it with the
    /// market of the current zone to allow Stop Sale and Price History.
    pub market_no: u32,
    pub timestamp: u32,
}

impl From<&ffxi_proto::decode::AuctionSaleSlot> for AhSaleStatus {
    fn from(s: &ffxi_proto::decode::AuctionSaleSlot) -> Self {
        Self {
            stat: s.stat,
            item_no: s.item_no,
            quantity: s.quantity,
            price: s.price,
            market_no: s.market_no,
            timestamp: s.timestamp,
        }
    }
}

/// The s2c AskCommit fee quote plus the asking price the session sent, which
/// the quote does not echo (the CItem GP_SERV_COMMAND_AUC constructor writes
/// the computed fee into Commission).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhFeeQuote {
    pub fee: u32,
    pub inventory_slot: u8,
    pub item_no: u16,
    pub stack: bool,
    pub asking_price: u32,
}

/// Faithful wide-scan model: the server owns membership, order, and gating
/// (job/range/floor — vendor/server/src/map/zone_entities.cpp CZoneEntities::WideScan WideScan).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WidescanList {
    pub entries: Vec<WidescanEntry>,
    pub tracked: Option<WidescanPos>,
    /// `true` while entries are still arriving (between 0x0F6 ListStart and ListEnd).
    pub building: bool,
}

/// One wide-scan list row. Serde mirror of `ffxi_proto::decode::WidescanEntry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidescanEntry {
    pub act_index: u16,
    pub level: u8,
    /// Marker category: 0 = char, 1 = npc, 2 = mob (0x0f4_tracking_list.cpp).
    pub kind: u8,
    /// Entity minus self position in server units.
    pub rel_x: i16,
    pub rel_z: i16,
    /// Server sName, or — when sent empty (0x0f4_tracking_list.cpp TODO) — the
    /// zone NPC-name DAT name for `act_index`, resolved at decode like retail
    /// (research/XiPackets world/server/0x00F4). The viewer still falls back to
    /// the local entity name.
    pub name: String,
}

impl From<ffxi_proto::decode::WidescanEntry> for WidescanEntry {
    fn from(e: ffxi_proto::decode::WidescanEntry) -> Self {
        Self {
            act_index: e.act_index,
            level: e.level,
            kind: e.kind,
            rel_x: e.rel_x,
            rel_z: e.rel_z,
            name: e.name,
        }
    }
}

/// Horizontal distance inside which removing the tracked actor counts as a
/// despawn rather than leaving view range.
pub const WIDESCAN_NEARBY_DESPAWN_YALMS: f32 = 30.0;

/// Tracked-entity absolute position. Serde mirror of
/// `ffxi_proto::decode::WidescanPos` (raw server coordinates).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WidescanPos {
    pub act_index: u16,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl From<ffxi_proto::decode::WidescanPos> for WidescanPos {
    fn from(p: ffxi_proto::decode::WidescanPos) -> Self {
        Self {
            act_index: p.act_index,
            x: p.x,
            y: p.y,
            z: p.z,
        }
    }
}

/// Accumulated s2c 0x0C9 EQUIP_INSPECT answer for the latest /check on a PC:
/// EQUIPMENT batches and the GENERAL packet merge here keyed on `target_id`
/// (vendor/server/src/map/packets/c2s/0x0dd_equip_inspect.cpp GP_CLI_COMMAND_EQUIP_INSPECT::process).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckResult {
    pub target_id: u32,
    pub act_index: u16,
    #[serde(default = "default_check_equipped")]
    pub equipped: [Option<u16>; EQUIPMENT_SLOTS],
    pub main_job: u8,
    pub sub_job: u8,
    pub main_job_lv: u8,
    pub sub_job_lv: u8,
    pub master_lv: u8,
    /// Equipped linkshell's name, unpacked from the GENERAL packet's 6-bit
    /// `sComLinkName`; empty when the target wears no pearl.
    #[serde(default)]
    pub linkshell: String,
    #[serde(default)]
    pub linkshell_icon: Option<kuluu_snapshot::CheckLinkshellIcon>,
}

impl CheckResult {
    fn new(target_id: u32, act_index: u16) -> Self {
        Self {
            target_id,
            act_index,
            equipped: default_check_equipped(),
            main_job: 0,
            sub_job: 0,
            main_job_lv: 0,
            sub_job_lv: 0,
            master_lv: 0,
            linkshell: String::new(),
            linkshell_icon: None,
        }
    }
}

fn default_check_equipped() -> [Option<u16>; EQUIPMENT_SLOTS] {
    [None; EQUIPMENT_SLOTS]
}

pub const EQUIPMENT_SLOTS: usize = 16;

pub const KEY_ITEMS_PER_TABLE: usize = ffxi_proto::decode::ScenarioItem::BITS_PER_TABLE;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquippedRef {
    pub container: u8,
    pub container_index: u8,
}

fn default_equipment() -> [Option<EquippedRef>; EQUIPMENT_SLOTS] {
    [None; EQUIPMENT_SLOTS]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LogoutCountdown {
    pub seconds_remaining: u16,

    pub shutdown: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DialogState {
    pub event_id: u32,
    pub npc_id: u32,

    #[serde(default)]
    pub npc_name: Option<String>,
    pub act_index: u16,
    pub event_num: u16,
    pub event_para: u16,
    pub mode: u16,
    pub event_num2: u16,
    pub event_para2: u16,
    pub strings: Vec<String>,
    pub nums: Vec<i32>,
    /// Event-VM-rendered NPC speech (real dialog text); `None` on the raw-packet
    /// fallback path (when no event DAT could drive the dialog).
    #[serde(default)]
    pub prompt: Option<String>,
    /// Event-VM-rendered menu option labels for a choice frame.
    #[serde(default)]
    pub choices: Vec<String>,
    /// Free-text entry frame (delivery-box recipient prompt): the viewer
    /// answers with `AgentCommand::TextInput` instead of a menu choice.
    #[serde(default)]
    pub text_entry: bool,
    /// Grid presentation metadata for a choice frame (delivery-box 2x4 slot
    /// grid). Cells are row-major; each active cell maps back to an index in
    /// `choices`, so answering works identically to a plain list frame.
    /// Choices not referenced by any cell (recipient row, Close) render as
    /// ordinary list rows around the grid.
    #[serde(default)]
    pub grid: Option<DialogGrid>,
    /// Server customMenu (GMPROMPT/`_CUSTOM_MENU`) prompt rather than an event-VM
    /// or client-local frame. A selection round-trips as a `_CUSTOM_MENU` tell
    /// (`AgentCommand::CustomMenuRespond`), not an `EndEventChoice`.
    #[serde(default)]
    pub custom_menu: bool,
    /// Whether ESC may cancel this event (retail's CliEventCancelFlag; the VM's
    /// 0x42 disarms it in cutscenes that lock you in, 0x2E re-arms). Defaults to
    /// true so frames from an unknown producer stay cancellable. A customMenu
    /// frame keeps it armed so ESC answers "Canceled." through the customMenu
    /// branch.
    #[serde(default = "cancel_armed_default")]
    pub cancel_armed: bool,
    /// The speaking entity's target index for this frame; `None` is a line the
    /// bytecode prints with no speaker (retail renders those headerless).
    #[serde(default)]
    pub speaker_index: Option<u16>,
    /// The line carried an item / key-item marker (`{Item:N}` / `{KeyItem:N}`)
    /// before substitution: enternity-style auto-advance leaves such lines
    /// manual (the addon's "sentences that contain items will not be skipped").
    #[serde(default)]
    pub contains_item: bool,
    /// Seconds the retail message box holds this frame before dismissing it on
    /// its own — the entry's `7F 34/35/36 NN` auto-prompt code
    /// (research/cexi-docs/dialog/format.md); `None` waits for a key press.
    /// The session counts it down and advances exactly like a key press.
    #[serde(default)]
    pub auto_advance: Option<u8>,
    /// Row an event selection opens on, from the script's QUERY instruction.
    /// `None` for frames no event script authored; those keep the client's
    /// remembered row.
    #[serde(default)]
    pub default_choice: Option<u32>,
    /// For a map query, the map marker of each choice row; `None` for a row
    /// without one. The viewer previews the marker under the cursor. Empty
    /// for other frames.
    #[serde(default)]
    pub map_rows: Vec<Option<EventMapMarker>>,
    /// For an item-aware event query, the item of each choice row; `None`
    /// for a row without one. The viewer describes the item under the cursor.
    /// Empty when no row has an item.
    #[serde(default)]
    pub item_rows: Vec<Option<u16>>,
    /// For each choice row, the runs drawn in a text colour other than the
    /// default, as `{SetColor:n}` set them in the event string. Empty when no
    /// row has a coloured run; otherwise one entry per choice.
    #[serde(default)]
    pub choice_colors: Vec<Vec<kuluu_snapshot::ChoiceColorRun>>,
    /// Counts the selections the event script has opened. A script can open
    /// the same question again, and the viewer then starts on the authored
    /// row. Zero for frames no event script authored.
    #[serde(default)]
    pub query_serial: u32,
}

/// A map marker named by an event: its category (0 is Home Point) and its id
/// inside that category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventMapMarker {
    pub category: u16,
    pub id: u16,
}

fn cancel_armed_default() -> bool {
    true
}

/// Row-major grid overlay for a choice frame (`cells.len() == rows * cols`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DialogGrid {
    pub cols: u8,
    pub rows: u8,
    pub cells: Vec<DialogGridCell>,
}

/// One cell of a [`DialogGrid`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DialogGridCell {
    /// Index into `DialogState::choices` this cell activates; `None` for an
    /// inert cell (empty slot that is not currently selectable).
    pub choice: Option<u32>,
    /// Item occupying the cell, if any (drives the icon in the viewer).
    pub item_no: Option<u16>,
    pub quantity: u32,
    /// True once an outgoing item has been dispatched to the server
    /// ("(sent)" vs "(preparing)" in the flat label).
    pub sent: bool,
}

/// Which entity a [`CutsceneCue`] names, resolved from the event VM's
/// [`ffxi_event::ActorLookup`] against the running event's own entity (the VM
/// deliberately leaves that to its host).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutsceneActor {
    LocalPlayer,
    Entity { server_id: u32 },
}

/// One staging effect the running event script asked for — the renderer-facing
/// half of [`ffxi_event::EventCue`]. `MusicVolume` is absent because 0x5D rides
/// [`AgentEvent::MusicVolumeChanged`] instead of the cue stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CutsceneCue {
    ActorMotion {
        actor: CutsceneActor,
        partner: CutsceneActor,
        key: ffxi_event::FourCc,
    },
    Scheduler {
        dat_id: u32,
        actor: CutsceneActor,
        partner: CutsceneActor,
        tag: ffxi_event::FourCc,
        duration: u16,
    },
    ActorHide {
        target: CutsceneActor,
        hide: bool,
    },
    ActorModelHidden {
        target: CutsceneActor,
        hidden: bool,
    },
    /// 0x6C TRANSPAR: fade `target`'s alpha to `end_alpha` (128 opaque, 48
    /// translucent) over `duration_frames` frames (ffxi-event/src/cue.rs Transpar).
    Transpar {
        target: CutsceneActor,
        end_alpha: i32,
        duration_frames: i32,
    },
    CameraLock {
        lock: bool,
    },
    /// 0x46 case 3: the free camera's offset from the player, in thousandths
    /// of a yalm, in the script's operand order.
    CameraOffset {
        x_milli: i32,
        y_milli: i32,
        z_milli: i32,
    },
    /// The event's 0x38 mode word: the operand's low word with 0x2000 set.
    /// Bit 0x02 hides other player characters, and 0x8000 returns moved actors
    /// at the event's end. Kuluu gives the other bits no policy yet.
    LocalMode {
        mode: u16,
    },
    /// 0x20: write retail's `CliEventUcFlag`; while it holds, the player's
    /// `CanIMove` is false (research/XiEvents/OpCodes/0x0020.md,
    /// research/XIClient ActorTelemetry::CanIMove).
    PlayerControl {
        locked: bool,
    },
    /// 0x67/0x68 HIDE_HUD/SHOW_HUD: hide or show the entire HUD UI for the
    /// rest of the cutscene (research/XiEvents/OpCodes/0x0067.md, 0x0068.md).
    HudHide {
        hide: bool,
    },
    /// 0x77/0x78/0xA9/0xC9 game-clock holds: hold the clock at Vana'diel hour
    /// `hour`, minute `minute`, on Vana day `day_from_epoch` from the calendar
    /// epoch when set (else the current day), or release it back to server
    /// time (research/XiEvents/OpCodes/0x0077.md, 0x0078.md, 0x00A9.md,
    /// 0x00C9.md).
    ClockHold {
        stop: bool,
        hour: Option<u32>,
        #[serde(default)]
        minute: u8,
        #[serde(default)]
        day_from_epoch: Option<u32>,
    },
    /// 0x34: the event shows its own scene map in place of the zone. `map`
    /// is the map number the operand reads: a zone id, or 744 for the roster
    /// map (docs/ancestry-moogle-scene-map-744-survey-131d-w221-20261206.json).
    SceneMapLoad {
        map: u16,
    },
    /// 0x35: the zone map the event replaced comes back.
    SceneMapRestore,
    /// 0x75 case 0: open the sub-area interior `sub_area`.
    SceneSubArea {
        sub_area: u16,
    },
    /// 0x97: set the scene wind pair for the rest of the event.
    WindOverride {
        base: i32,
        width: i32,
    },
    /// 0xAE sub 0 and 0x77: show `weather` for the event, fading over
    /// `fade_seconds` Vana'diel seconds.
    WeatherOverride {
        weather: u16,
        fade_seconds: u32,
    },
    /// 0x78: return to the server weather at once.
    WeatherRestore,
    /// The actor flag opcodes: set or clear one event flag bit on `target`.
    ActorFlag {
        target: CutsceneActor,
        flag: kuluu_snapshot::EventActorFlag,
        set: bool,
    },
    Mount {
        target: CutsceneActor,
        status_event: u8,
        mount_id: Option<u16>,
    },
    ExtScheduler {
        motion: Option<kuluu_snapshot::ExtSchedulerMotion>,
        actor: CutsceneActor,
        partner: CutsceneActor,
        key: ffxi_event::FourCc,
    },
    /// Start zone-level scheduler routine `key` over the two actors (the
    /// 0x2D/0x54 pair, research/XiEvents/OpCodes/0x002D.md); the host resolves
    /// `key` out of the current zone's own model DAT (`zone_id`).
    ZoneScheduler {
        key: ffxi_event::FourCc,
        actor: CutsceneActor,
        partner: CutsceneActor,
        zone_id: u16,
    },
    /// Walk `actor` to `(x, y, z)` at `speed`, facing `heading`; the
    /// coordinates are the VM's event-coordinate integers.
    ActorMove {
        actor: CutsceneActor,
        x: i32,
        y: i32,
        z: i32,
        heading: i32,
        /// Raw 0x32 MainSpeed operand (research/XiEvents/OpCodes/0x0032.md);
        /// the renderer scales it with `ffxi_event::vm::scene::EVENT_SPEED_SCALE`.
        speed: i32,
        /// Opcode 0x5A travel: height advances with x/z and arrival uses
        /// three-axis distance. False keeps the 0x1F height snap.
        spatial: bool,
    },
    /// Snap `actor` to `(x, y, z)` facing `heading`, in event-coordinate
    /// integers.
    ActorPlace {
        actor: CutsceneActor,
        x: i32,
        y: i32,
        z: i32,
        heading: i32,
    },
    /// Set `actor` to the position it has actually reached during an event
    /// walk, facing its travel `heading`, in event-coordinate integers.
    ActorTransform {
        actor: CutsceneActor,
        x: i32,
        y: i32,
        z: i32,
        heading: i32,
    },
    /// Face `actor` toward `heading`, in the VM's 4096-step full-circle units.
    ActorFace {
        actor: CutsceneActor,
        heading: i32,
    },
    /// Turn `actor` to face `target`.
    ActorLookAt {
        actor: CutsceneActor,
        target: CutsceneActor,
    },
    /// Stop the current action; `key` supplies the replacement idle motion.
    ActorStopAction {
        actor: CutsceneActor,
        key: Option<ffxi_event::FourCc>,
    },
    /// 0xB5 case 0 (research/XiEvents/OpCodes/0x00B5.md): set `actor`'s display
    /// name to `name` (the event's work string, filled from an inline literal
    /// or the s2c 0x005D PENDINGSTR table,
    /// research/XiPackets/world/server/0x005D). The nameplate re-rasters from
    /// it until the event ends.
    EntityName {
        actor: CutsceneActor,
        name: [u8; 16],
    },
}

/// Number of music slots [`AgentEvent::MusicVolumeChanged::slot`] can name
/// (vendor/server/data/enums/music_slot.yaml `MusicSlot`, ZoneDay..Fishing).
/// The 0x5D event opcode sets retail's single master music volume, so it is
/// carried as the same volume on every slot.
pub const MUSIC_SLOT_COUNT: u8 = 8;

/// Wares an NPC shop can hold. The retail client's shop table is a fixed
/// 80-entry array (research/XIClient GC_SHOP_SYS `Entries`), and the server
/// fills it 19 rows at a time.
pub const SHOP_TABLE_CAPACITY: usize = 80;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShopState {
    /// `ShopItemOffsetIndex` of the most recent s2c 0x03C
    /// (vendor/server/src/map/packets/s2c/0x03c_shop_list.cpp). Rows accumulate
    /// at that offset rather than replacing the table, so a shop wider than
    /// one packet lists in full.
    pub offset_index: u16,
    pub items: Vec<ShopItem>,
    /// s2c 0x03E SHOP_OPEN (vendor/server/src/map/packets/s2c/0x03e_shop_open.cpp)
    /// arrived: the window is up even before any row does.
    pub opened: bool,

    /// `ShopListNum` from s2c 0x03E (vendor/server/src/map/packets/s2c/0x03e_shop_open.cpp)
    /// — how many rows the server intends to send.
    #[serde(default)]
    pub expected_items: u16,

    /// The final s2c 0x03C (Flags bit 0,
    /// vendor/server/src/map/packets/s2c/0x03c_shop_list.cpp) has landed, so
    /// `items` is the whole stock.
    #[serde(default)]
    pub complete: bool,

    /// The NPC this shop belongs to — the entity the client last sent an
    /// `ActionKind::Talk` at. 0 when nothing was resolved (a shop opened from a
    /// server-driven menu rather than a trigger). The window closes when this
    /// entity leaves range or the zone.
    #[serde(default)]
    pub vendor_id: u32,

    /// The appraisal a SHOP_SELL_REQ came back with (s2c 0x03D,
    /// vendor/server/src/map/packets/s2c/0x03d_shop_sell.cpp), awaiting the
    /// player's yes/no before the SHOP_SELL_SET that completes the sale.
    #[serde(default)]
    pub pending_sale: Option<ShopSale>,

    /// Set when the window belongs to a guild merchant: s2c 0x086 GUILD_OPEN
    /// opened it and the stock arrives in s2c 0x083 pages rather than 0x03C.
    #[serde(default)]
    pub guild: Option<GuildShop>,
}

/// The guild-specific half of an open shop window.
/// vendor/server/src/map/packets/s2c/0x083_guild_buylist.h
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GuildShop {
    /// Wares the last s2c 0x083 listing carried, in packet order. The index of
    /// a ware here is the `shop_index` the window's rows use.
    pub stock: Vec<GuildWare>,
    /// The final s2c 0x083 page (Stat bit 7) has landed.
    pub complete: bool,
    /// Wares the last s2c 0x085 listing carried, in packet order: what the
    /// guild buys and the unit price it pays. The listing also names wares the
    /// player holds none of.
    #[serde(default)]
    pub sell: Vec<GuildWare>,
    /// The final s2c 0x085 page has landed.
    #[serde(default)]
    pub sell_complete: bool,
}

/// One row of a guild shop listing.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GuildWare {
    pub item_no: u16,
    /// Units the shop holds now. Zero is sold out.
    pub count: u8,
    /// Most the shop stocks.
    pub max: u8,
    pub price: u32,
}

/// A sale the server has priced but the player has not yet confirmed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShopSale {
    /// LOC_INVENTORY slot being sold (`PropertyItemIndex`).
    pub item_index: u8,
    pub item_no: u16,
    /// Per-unit price the server appraised the item at.
    pub unit_price: u32,
    pub count: u32,
}

impl ShopSale {
    pub fn total_gil(&self) -> u32 {
        self.unit_price.saturating_mul(self.count)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShopItem {
    pub price: u32,
    pub item_no: u16,
    pub shop_index: u8,
    pub skill: u16,
    pub guild_info: u16,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Inventory {
    pub containers: HashMap<u8, ContainerInfo>,

    pub all_loaded: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContainerInfo {
    pub capacity: u8,
    pub slots: Vec<ItemSlot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemSlot {
    pub index: u8,
    pub item_no: u16,
    pub quantity: u32,
    pub locked: bool,
    /// The server has the slot marked unpickable — see
    /// [`ffxi_proto::decode::lock_flg::NO_SELECT`].
    #[serde(default)]
    pub unselectable: bool,
    pub price: u32,
    #[serde(default)]
    pub charges_remaining: Option<u8>,
    #[serde(default)]
    pub next_use_vana_ts: Option<u32>,
    #[serde(default)]
    pub use_delay_end_vana_ts: Option<u32>,
    #[serde(default)]
    pub ready: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InventoryUpdate {
    Capacities {
        capacities: Vec<u16>,
    },

    SlotChanged {
        slot: ItemSlot,
    },

    QuantityChanged {
        index: u8,
        quantity: u32,
        locked: bool,
    },

    /// The extdata layout of a furnishing in this slot; `None` when it is
    /// not placed.
    FurnishingChanged {
        index: u8,
        item_no: u16,
        placement: Option<kuluu_snapshot::FurnishingPlacement>,
    },

    /// Equipment detail fields from an authoritative ITEM_ATTR for this slot.
    #[serde(rename = "augments_changed")]
    EquipmentDetailChanged {
        index: u8,
        item_no: u16,
        words: Option<[u16; 5]>,
        #[serde(default)]
        escutcheon: Option<kuluu_snapshot::EscutcheonProgress>,
    },
}

/// GP_CLI_COMMAND_PBX_BOXNO (vendor/server/src/map/packets/c2s/0x04d_pbx.h).
/// Incoming = the inbox ("Delivery Box"), Outgoing = the send box ("Deliveries").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryBoxNo {
    Incoming,
    Outgoing,
}

impl DeliveryBoxNo {
    pub fn wire(self) -> i8 {
        match self {
            DeliveryBoxNo::Incoming => ffxi_proto::map::pbx::boxno::INCOMING,
            DeliveryBoxNo::Outgoing => ffxi_proto::map::pbx::boxno::OUTGOING,
        }
    }

    pub fn from_wire(v: i8) -> Option<Self> {
        match v {
            v if v == ffxi_proto::map::pbx::boxno::INCOMING => Some(DeliveryBoxNo::Incoming),
            v if v == ffxi_proto::map::pbx::boxno::OUTGOING => Some(DeliveryBoxNo::Outgoing),
            _ => None,
        }
    }
}

/// One c2s 0x04D PBX request, named 1:1 after GP_CLI_COMMAND_PBX_COMMAND
/// (vendor/server/src/map/packets/c2s/0x04d_pbx.h). Fields carry only what
/// LSB's PacketValidator lets vary per command; everything else is fixed by
/// the encoder ([`crate::session::build_subpacket_pbx`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DeliveryBoxOp {
    /// List a box's slots; the server replies with 8 per-slot Work results.
    Work { box_no: DeliveryBoxNo },
    /// Stage `quantity` of the LOC_INVENTORY item at `inventory_slot` into
    /// outbox slot `slot`, addressed to `recipient`.
    Set {
        slot: u8,
        inventory_slot: u8,
        quantity: u32,
        recipient: String,
    },
    /// Dispatch the staged item in outbox slot `slot`.
    Send { slot: u8 },
    /// Cancel the dispatched (not yet received) item in outbox slot `slot`.
    Cancel { slot: u8 },
    /// Ask for the new/delivered item count (answered in ResParam2/3).
    Check { box_no: DeliveryBoxNo },
    /// Move the oldest queued incoming item into inbox slot `slot`.
    Recv { slot: u8 },
    /// Remove the oldest delivered item from the outbox.
    Confirm,
    /// Select an inbox slot before removal (server echoes the item; retail
    /// sends this ahead of Get). LSB pins its BoxNo to Incoming.
    Accept { slot: u8 },
    /// Return the incoming item in inbox slot `slot` to its sender.
    Reject { slot: u8 },
    /// Take the item in `slot` into LOC_INVENTORY.
    Get { box_no: DeliveryBoxNo, slot: u8 },
    /// Delete the incoming item in inbox slot `slot` without taking it.
    Clear { box_no: DeliveryBoxNo, slot: u8 },
    /// Verify `recipient` names an existing character before staging.
    Query { recipient: String },
    /// Enter delivery (send) mode — opens the outbox server-side.
    DeliOpen,
    /// Enter post (receive) mode — opens the inbox server-side.
    PostOpen,
    /// Exit delivery/post mode.
    PostClose { box_no: DeliveryBoxNo },
}

/// An item occupying a delivery box slot. `counterpart` is the sender
/// (Incoming) or recipient (Outgoing); `stat` is the raw GP_POST_BOX_STATE
/// Stat byte (see ffxi_proto::map::pbx::stat).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryItem {
    pub item_no: u16,
    pub quantity: u32,
    pub counterpart: Option<String>,
    pub stat: u32,
    /// The auction sale this parcel pays for. The server fills it only on
    /// auction proceeds (docs/delivery-box-0x04b.md).
    #[serde(default)]
    pub sale: Option<DeliverySale>,
}

/// The item and count an auction sale sold, carried by its proceeds parcel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliverySale {
    pub item_no: u16,
    pub count: u16,
}

impl DeliveryItem {
    pub fn sent(&self) -> bool {
        self.stat == ffxi_proto::map::pbx::stat::SENT
    }
}

/// Resolution state of the outgoing recipient name. Mirrors
/// `kuluu_snapshot::RecipientStatus`; `Ok.same_account` is LSB ResParam1.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RecipientStatus {
    #[default]
    Unset,
    Pending,
    Ok {
        same_account: bool,
    },
    NoSuchChar,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DeliveryBoxState {
    /// Which box the server currently has open for us, if any.
    pub open: Option<DeliveryBoxNo>,
    pub slots: Vec<Option<DeliveryItem>>,
    /// Last Check answer: items still queued beyond the 8 visible slots.
    pub queued: u8,
    /// Outgoing: the typed/locked recipient name (authoritative here so it
    /// reaches the wire snapshot; `local_menu` mirrors it for the legacy path).
    pub recipient: Option<String>,
    /// Outgoing: recipient name resolution state.
    pub recipient_status: RecipientStatus,
    /// Outgoing: how many recipient checks the server has answered since the
    /// box opened. A reader tells a new answer from the previous one by it;
    /// the server can answer within one snapshot of the request.
    pub recipient_checks: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeliveryBoxUpdate {
    Opened,
    Closed,
    SlotChanged {
        slot: u8,
        item: Option<DeliveryItem>,
    },
    /// Check result: new items queued (Incoming) or delivered (Outgoing).
    PendingCount {
        count: u8,
    },
    /// The session just sent a recipient Query: record the name and mark the
    /// resolution pending so the screen shows "(checking…)".
    RecipientPending {
        name: String,
    },
    /// Query result. `ok` = the name resolved to an account (a nonexistent
    /// name answers Result 0xFB instead); `same_account` mirrors LSB's
    /// ResParam1, which is 1 only when the recipient shares the sender's
    /// account (dboxutils.cpp ConfirmNameBeforeSending) — NOT an existence
    /// flag.
    RecipientCheck {
        ok: bool,
        same_account: bool,
    },
    /// A non-OK Result byte (see ffxi_proto::map::pbx::result).
    Failed {
        command: u8,
        result: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[derive(Default)]
pub enum ReactorGoalSnapshot {
    #[default]
    Idle,
    Following {
        target_id: u32,
        distance: f32,
    },
    Engaged {
        target_id: u32,
        attack_issued: bool,
    },

    /// The Attack has been sent and the server has not answered. Readers that
    /// mean "the server has us engaged" match `Engaged` only; this variant
    /// exists so nothing reads as engaged on a refusal.
    Engaging {
        target_id: u32,
        attack_issued: bool,
    },

    Pathing {
        x: f32,
        y: f32,
        z: f32,
        #[serde(default = "one_u32")]
        waypoints_remaining: u32,
    },

    Banking {
        threshold: u8,
        mog_house_zoneline: u32,
    },
}

fn one_u32() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconnectInfo {
    pub downtime_ms: u64,
    pub at_unix_ms: u64,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameMissKind {
    NameBitClear,

    NameBitSetExtractionFailed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NameExtractionMiss {
    pub opcode: u16,
    pub unique_no: u32,
    pub act_index: u16,

    pub send_flag: u8,
    pub body_len: usize,

    pub body_hex: String,
    pub miss_kind: NameMissKind,

    pub at_unix_ms: u64,
}

const NAME_MISSES_CAP: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartyMember {
    pub id: u32,
    pub act_index: u16,
    pub name: Option<String>,
    pub hp: u32,
    pub mp: u32,
    pub tp: u32,
    pub hp_pct: u8,
    pub mp_pct: u8,
    pub zone_no: u16,
    pub main_job: u8,
    pub main_job_lv: u8,
    pub sub_job: u8,
    pub sub_job_lv: u8,
    pub is_party_leader: bool,
    pub is_alliance_leader: bool,

    /// Which party of the alliance this member sits in (0..2, or 3 for
    /// "no party"). vendor/server/src/map/packets/s2c/0x0dd_group_list.cpp GP_SERV_COMMAND_GROUP_LIST::GP_SERV_COMMAND_GROUP_LIST.
    #[serde(default)]
    pub party_no: u8,

    #[serde(default)]
    pub in_mog_house: bool,
}

const CHAT_HISTORY_CAP: usize = 256;

impl SessionState {
    /// Keeps [`Self::furnishings`] in step with the container slots.
    fn apply_furnishing_update(&mut self, container: u8, update: &InventoryUpdate) {
        let in_slot = |p: &kuluu_snapshot::FurnishingPlacement, slot: u8| {
            p.container == container && p.slot == slot
        };
        match update {
            InventoryUpdate::Capacities { .. } | InventoryUpdate::EquipmentDetailChanged { .. } => {
            }
            InventoryUpdate::SlotChanged { slot } => {
                let kept = slot.quantity != 0;
                self.furnishings
                    .retain(|p| !in_slot(p, slot.index) || (kept && p.item == slot.item_no));
            }
            InventoryUpdate::QuantityChanged {
                index, quantity, ..
            } => {
                if *quantity == 0 {
                    self.furnishings.retain(|p| !in_slot(p, *index));
                }
            }
            InventoryUpdate::FurnishingChanged {
                index,
                item_no,
                placement,
            } => {
                self.furnishings.retain(|p| !in_slot(p, *index));
                if let Some(placement) = placement {
                    let placement = kuluu_snapshot::FurnishingPlacement {
                        container,
                        slot: *index,
                        item: *item_no,
                        ..*placement
                    };
                    let pos = self
                        .furnishings
                        .partition_point(|p| (p.container, p.slot) < (container, *index));
                    self.furnishings.insert(pos, placement);
                }
            }
        }
    }

    /// The one append path for chat, so `chat_dropped` cannot drift from the
    /// evictions that make it true.
    pub fn push_chat(&mut self, line: ChatLine) {
        self.chat.push(line);
        if self.chat.len() > CHAT_HISTORY_CAP {
            let drop = self.chat.len() - CHAT_HISTORY_CAP;
            self.chat.drain(0..drop);
            self.chat_dropped += drop as u64;
        }
    }

    /// Not the party `MoghouseFlg` byte: that is a per-member display flag LSB
    /// leaves unpopulated and forks fill in their own way
    /// (vendor/server/src/map/packets/s2c/0x00a_login.cpp GP_SERV_COMMAND_LOGIN::GP_SERV_COMMAND_LOGIN).
    pub fn self_in_mog_house(&self) -> bool {
        self.myroom.is_some()
    }

    /// Riding is read off the broadcast animation byte, not `self_mount_id`:
    /// 0x037 carries the mount *identity* but the animation byte is what says
    /// we are on it, and it is the field every observer sees too.
    pub fn self_mounted(&self) -> bool {
        ffxi_proto::decode::animation::is_mounted(self.self_server_status)
    }

    /// The server removes an entity both when it leaves view range and when it
    /// despawns. The reference kept Wide Scan tracking at 87 and 150 yalms
    /// with the entity removed, and cleared it within three seconds of a GM
    /// despawn beside the player (docs/wide-scan-tracking-observations-20261120.json).
    /// A removal of the tracked actor within [`WIDESCAN_NEARBY_DESPAWN_YALMS`]
    /// therefore ends tracking, and later 0x0F5 positions are ignored until
    /// the next Track request. The threshold sits between those cases and is
    /// not measured.
    fn end_widescan_tracking_on_nearby_despawn(&mut self, removed_id: u32) -> bool {
        let Some(tracked) = self.widescan.tracked else {
            return false;
        };
        let (Some(me), Some(gone)) = (
            self.self_position(),
            self.entities.iter().find(|e| e.id == removed_id),
        ) else {
            return false;
        };
        if gone.act_index != tracked.act_index || gone.id == self.char_id.unwrap_or(0) {
            return false;
        }
        let distance = (gone.pos.x - me.pos.x).hypot(gone.pos.y - me.pos.y);
        if distance > WIDESCAN_NEARBY_DESPAWN_YALMS {
            return false;
        }
        self.widescan.tracked = None;
        self.widescan_track_stopped = true;
        true
    }

    pub fn self_position(&self) -> Option<Position> {
        let char_id = self.char_id?;
        self.entities
            .iter()
            .find(|e| e.id == char_id)
            .map(|e| Position {
                pos: e.pos,
                heading: e.heading,
                speed: e.speed,
                speed_base: e.speed_base,
            })
    }

    fn check_result_mut(&mut self, target_id: u32, act_index: u16) -> &mut CheckResult {
        if self.check_result.as_ref().map(|c| c.target_id) != Some(target_id) {
            self.check_result = Some(CheckResult::new(target_id, act_index));
        }
        self.check_result.as_mut().expect("just ensured Some")
    }
}

/// One drained batch of [`SessionState::pending_entity_upserts`] /
/// [`SessionState::pending_entity_removals`]. The event folder drains it after
/// each fold and forwards it to the translator, which merges batches into
/// O(changed) scene deltas. `other_changed` marks a batch whose triggering
/// event also mutated non-entity state (chat, party, stage, …); the translator
/// answers those with a full snapshot instead of an entity-only delta.
#[derive(Debug, Clone, Default)]
pub struct EntityChanges {
    pub upserts: HashSet<u32>,
    pub removals: HashSet<u32>,
    pub other_changed: bool,
}

impl SessionState {
    /// Takes both pending entity sets (leaving them empty). The event folder
    /// drains this after each fold; ids present in `removals` win over
    /// `upserts` — an upsert-then-remove within one batch nets to a removal.
    pub fn take_pending_entities(&mut self) -> (HashSet<u32>, HashSet<u32>) {
        (
            std::mem::take(&mut self.pending_entity_upserts),
            std::mem::take(&mut self.pending_entity_removals),
        )
    }

    /// Folds `event` into the state, returning `true` only when the state
    /// actually mutated. Paired with `watch::Sender::send_if_modified` in the
    /// session loop so the watch channel only signals real changes and
    /// downstream consumers (NativeSource scene rebuilds) skip no-op events.
    /// NPC dialogue, vendor stock, and the owned pet's target index belong to
    /// one map connection; a zone change or disconnect ends them. The pet
    /// returns with the next authoritative owner sync.
    fn clear_zone_scoped_interactions(&mut self) -> bool {
        let trade = &self.player_trade;
        let changed = self.dialog.is_some()
            || self.player_search != PlayerSearch::Idle
            || self.shop.is_some()
            || self.self_pet_targid.is_some()
            || !self.entity_masters.is_empty()
            || trade.partner.is_some()
            || trade.request_from.is_some();
        let changed = self.clear_event_actor_overrides() | changed;
        let changed = self.event_wind.take().is_some()
            | self.event_weather.take().is_some()
            | !self.event_actor_flags.is_empty()
            | changed;
        self.event_actor_flags.clear();
        self.dialog = None;
        // The search answers a query of the zone being left.
        self.player_search = PlayerSearch::Idle;
        self.shop = None;
        self.self_pet_targid = None;
        self.entity_masters.clear();
        // A trade cannot survive a zone change; the counters stay so
        // presentation never mistakes the reset for a new close.
        self.player_trade = kuluu_snapshot::PlayerTrade {
            slot_seq: self.player_trade.slot_seq,
            last_close: self.player_trade.last_close,
            close_seq: self.player_trade.close_seq,
            ..Default::default()
        };
        changed
    }

    /// Drops the looks and scales a running event gave its actors.
    fn clear_event_actor_overrides(&mut self) -> bool {
        let changed = !self.event_looks.is_empty() || !self.event_scales.is_empty();
        self.event_looks.clear();
        self.event_scales.clear();
        changed
    }

    /// The server id an event actor names, or `None` before the local
    /// player's id is known.
    fn event_actor_id(&self, actor: CutsceneActor) -> Option<u32> {
        match actor {
            CutsceneActor::LocalPlayer => self.char_id.filter(|&id| id != 0),
            CutsceneActor::Entity { server_id } => Some(server_id),
        }
    }

    fn clear_entity_master(&mut self, act_index: u16) -> bool {
        let mapped = self.entity_masters.remove(&act_index).is_some();
        let own_pet = self.self_pet_targid == Some(act_index);
        if own_pet {
            self.self_pet_targid = None;
        }
        mapped || own_pet
    }

    fn clear_spell_recasts(&mut self) -> bool {
        // Keep the epoch floor after clear, including same-zone replacement and self removal.
        self.spell_recast_version.1 = u64::MAX;
        self.spell_recasts.take().is_some()
    }

    fn clear_self_effect_receipt(&mut self) -> bool {
        self.received_self_status_effects.take().is_some()
    }

    fn clear_spell_admission_receipts(&mut self) -> bool {
        let changed = self.received_clistatus_jobs.is_some()
            || self.ability_recasts_received
            || self.received_miscdata_job_operands.is_some();
        self.received_clistatus_jobs = None;
        self.ability_recasts_received = false;
        self.received_miscdata_job_operands = None;
        changed
    }

    fn clear_magic_mode_receipts(&mut self) -> bool {
        let changed =
            self.received_self_login_form.is_some() || self.received_clistatus_main_job.is_some();
        self.received_self_login_form = None;
        self.received_clistatus_main_job = None;
        let admission_cleared = self.clear_spell_admission_receipts();
        changed || admission_cleared
    }

    fn clear_learned_receipts(&mut self) -> bool {
        let automaton_cleared = self.self_automaton.take().is_some();
        let monstrosity_cleared = self.monstrosity.clear();
        let changed = automaton_cleared
            || monstrosity_cleared
            || self.spells_known_received
            || self.command_data_received
            || self.job_traits_known.is_some()
            || self.mounts_known.is_some();
        self.spells_known_received = false;
        self.command_data_received = false;
        self.job_traits_known = None;
        self.mounts_known = None;
        changed
    }

    pub fn apply_event(&mut self, event: &AgentEvent) -> bool {
        let chat_changed = self.fold_chat_sources(event);
        let blue_changed = self.fold_blue_magic_sources(event);
        self.apply_base_event(event) || chat_changed || blue_changed
    }

    fn apply_base_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::SelfChatSource { .. }
            | AgentEvent::SelfBlueMagicSource { .. }
            | AgentEvent::BlueMagicContextStarted { .. }
            | AgentEvent::BlueMagicContextEnded { .. }
            | AgentEvent::ZoneLineEntered { .. }
            | AgentEvent::ZoneLineRefused => false,
            AgentEvent::Connected {
                account_id,
                char_id,
                character,
                zone_id,
            } => {
                // Snapshot requests repeat Connected for the live self.
                if self.char_id != Some(*char_id) || *char_id == 0 {
                    self.self_vitals_ready = false;
                }
                let same_character = self.char_id == Some(*char_id) && *char_id != 0;
                let replaced_account = *account_id != 0
                    && self
                        .account_id
                        .is_some_and(|previous| previous != 0 && previous != *account_id);
                if !same_character || replaced_account {
                    self.chat_filter_words = None;
                    self.clear_learned_receipts();
                    self.received_self_server_status = None;
                }
                if !same_character || replaced_account || self.zone_id != Some(*zone_id) {
                    self.clear_magic_mode_receipts();
                    self.clear_self_effect_receipt();
                    self.clear_spell_recasts();
                }
                // Same-character snapshot notifications use account zero and preserve known ownership.
                self.account_id = if same_character && *account_id == 0 {
                    self.account_id.filter(|id| *id != 0)
                } else {
                    (*account_id != 0).then_some(*account_id)
                };
                self.char_id = Some(*char_id);
                self.character = Some(character.clone());
                self.zone_id = Some(*zone_id);
                true
            }
            AgentEvent::StageChanged { stage } => {
                let learned_cleared = matches!(
                    stage,
                    Stage::Idle
                        | Stage::Authenticating
                        | Stage::LobbyHandshake
                        | Stage::Disconnected
                ) && self.clear_learned_receipts();
                let clears_status = matches!(
                    stage,
                    Stage::Idle
                        | Stage::Authenticating
                        | Stage::LobbyHandshake
                        | Stage::Disconnected
                ) || (self.stage != *stage
                    && matches!(stage, Stage::MapBootstrap | Stage::Zoning));
                let status_cleared =
                    clears_status && self.received_self_server_status.take().is_some();
                let mode_receipts_cleared = clears_status && self.clear_magic_mode_receipts();
                let recasts_cleared = clears_status && self.clear_spell_recasts();
                let effects_cleared = clears_status && self.clear_self_effect_receipt();
                let conquest_cleared = if clears_status {
                    self.conquest_world.take().is_some() | self.conquest_points.take().is_some()
                } else {
                    false
                };
                // Bootstrap attributes can precede InZone; repeated stage notifications preserve their readiness.
                let clears_vitals = !matches!(stage, Stage::InZone)
                    && (self.stage != *stage
                        || !matches!(stage, Stage::MapBootstrap | Stage::Zoning));
                let changed = self.stage != *stage
                    || self.diagnostics.stage != Some(*stage)
                    || learned_cleared
                    || status_cleared
                    || mode_receipts_cleared
                    || recasts_cleared
                    || effects_cleared
                    || conquest_cleared
                    || (clears_vitals && self.self_vitals_ready);
                if clears_vitals {
                    self.self_vitals_ready = false;
                }
                self.stage = *stage;
                self.diagnostics.stage = Some(*stage);
                changed
            }
            AgentEvent::ZoneChanged {
                to,
                myroom,
                mog_zone_flag,
                ..
            } => {
                self.zone_id = if *to == 0 { None } else { Some(*to) };

                self.myroom = *myroom;
                self.event_scene_zone = None;
                self.event_scene_sub_area = None;
                self.mog_zone_flag = *mog_zone_flag;
                // Invalidate access conservatively; reference transition behavior remains unverified.
                // Legacy inventory caches retain their existing lifecycle,
                // except temporary items: the server deletes them on a zone
                // change and sends no empty slots for them. This login packet
                // comes before the zone-in item lists, so any it still holds
                // arrive again (docs/items-window-observations.md).
                if let Some(temporary) = self
                    .inventory
                    .containers
                    .get_mut(&ffxi_proto::map::container::LOC_TEMPITEMS)
                {
                    temporary.slots.clear();
                }
                self.storage_access = None;
                self.mh_2f_unlocked = None;
                self.mh_guest = None;
                self.sub_area = None;
                self.voyage = None;

                self.logout_countdown = None;
                self.death_homepoint_secs = None;
                self.death_menu_offer = None;

                // Every live id is gone (vendor/server/src/map/packets/s2c/0x008_enterzone.cpp):
                // stamp them all as removals so a delta drained before the
                // repopulating upserts still sees the wipe, and drop pending
                // upserts (they belong to the zone being left). The index dies
                // with the Vec.
                self.pending_entity_removals = self.entities.iter().map(|e| e.id).collect();
                self.pending_entity_upserts.clear();
                self.entity_index.clear();
                self.entities.clear();
                self.party.clear();
                self.self_vitals_ready = false;
                self.zone_generation = self.zone_generation.wrapping_add(1);

                self.current_weather = None;
                self.current_weather_transition_minutes = 0;
                self.check_result = None;
                self.check_message = None;
                // The seller is a zone-local entity, so a bazaar cannot survive
                // the warp: LSB resolves the browsed bazaar through
                // `GetEntity(BazaarID.targid)` and drops any request once that
                // lookup fails (0x106_bazaar_buy.cpp GP_CLI_COMMAND_BAZAAR_BUY::process).
                self.bazaar = None;
                // The AH counter is likewise zone-local (sendMenu from the NPC;
                // GP_CLI_COMMAND_AUC::validate gates on the zone's MISC_AH).
                self.auction = AuctionState::default();
                // The delivery session restarts with each map connection
                // (`keepalive_loop` owns a fresh `DeliveryBoxSession`), so an
                // open box, its parcels, and the recipient cannot carry over.
                self.delivery_box = DeliveryBoxState::default();
                self.self_casting = None;
                self.self_server_status = 0;
                self.received_self_server_status = None;
                self.clear_magic_mode_receipts();
                self.clear_self_effect_receipt();
                self.clear_spell_recasts();
                self.conquest_world = None;
                self.conquest_points = None;
                self.cs_mount_armed = false;
                self.clear_zone_scoped_interactions();

                // Wide-scan is per-zone (server rebuilds it from the new zone's
                // entities); drop stale entries/track on any zone change or
                // home-point warp.
                self.widescan = WidescanList::default();

                // A lot/pass only holds while the player stays in the zone and
                // party; the server replays the pool on zone-in
                // (research/XiPackets/world/server/0x00D2).
                self.treasure_pool.clear();
                self.party_invite = None;
                true
            }
            AgentEvent::TradeRequested { id, act_index } => {
                self.player_trade.request_from = Some(kuluu_snapshot::TradeParty {
                    id: *id,
                    act_index: *act_index,
                });
                true
            }
            AgentEvent::TradeResult {
                id,
                act_index,
                kind,
            } => {
                apply_trade_result(&mut self.player_trade, *id, *act_index, *kind);
                true
            }
            AgentEvent::TradeLeft => {
                let trade = &mut self.player_trade;
                *trade = kuluu_snapshot::PlayerTrade {
                    slot_seq: trade.slot_seq,
                    close_seq: trade.close_seq.wrapping_add(1),
                    ..Default::default()
                };
                true
            }
            AgentEvent::TradeSlot {
                mine,
                trade_index,
                item_no,
                count,
                inv_index,
            } => {
                let trade = &mut self.player_trade;
                let side = if *mine {
                    &mut trade.mine
                } else {
                    &mut trade.theirs
                };
                if let Some(slot) = side.get_mut(usize::from(*trade_index)) {
                    *slot = kuluu_snapshot::PlayerTradeSlot {
                        item_no: *item_no,
                        count: *count,
                        inv_index: *inv_index,
                    };
                }
                // LSB clears both sides' Make on any slot change
                // (player_trade.cpp PlayerTradeTransaction::setSlot).
                trade.their_lock = false;
                trade.slot_seq = trade.slot_seq.wrapping_add(1);
                true
            }
            AgentEvent::PartyInvitation { from } => {
                let changed = self.party_invite != *from;
                self.party_invite = from.clone();
                changed
            }
            AgentEvent::VoyageSynced { voyage } => {
                self.voyage = Some(*voyage);
                true
            }
            AgentEvent::SubAreaSynced { sub_area } => {
                let changed = self.sub_area != *sub_area;
                self.sub_area = *sub_area;
                changed
            }
            AgentEvent::PositionChanged { pos } => {
                let mut changed = false;
                if let Some(char_id) = self.char_id {
                    if let Some(idx) = self.entity_index.get(&char_id).copied() {
                        let ent = &mut self.entities[idx];
                        changed = ent.pos != pos.pos
                            || ent.heading != pos.heading
                            || ent.speed != pos.speed
                            || ent.speed_base != pos.speed_base;
                        if changed {
                            ent.pos = pos.pos;
                            ent.heading = pos.heading;
                            ent.speed = pos.speed;
                            ent.speed_base = pos.speed_base;
                            self.pending_entity_upserts.insert(char_id);
                        }
                    }
                }
                changed
            }
            AgentEvent::CharStatsUpdated { stats } => {
                let changed = self.char_stats != Some(*stats);
                self.char_stats = Some(*stats);
                changed
            }
            AgentEvent::SkillsUpdated { skill_base } => {
                let changed = self.skill_base != *skill_base;
                self.skill_base.clone_from(skill_base);
                changed
            }
            AgentEvent::SynthesisResultReceived {
                result,
                grade,
                count,
                item_no,
                crystal,
                materials,
            } => {
                self.synthesis_receipt = self.synthesis_receipt.wrapping_add(1);
                self.synthesis_result = Some(kuluu_snapshot::SynthesisResult {
                    result: *result,
                    grade: *grade,
                    count: *count,
                    item_no: *item_no,
                    crystal: *crystal,
                    materials: *materials,
                    receipt: self.synthesis_receipt,
                });
                true
            }
            AgentEvent::ConquestUpdated { data } => {
                self.conquest_receipt = self.conquest_receipt.wrapping_add(1);
                let receipt = self.conquest_receipt;
                self.conquest_world = Some(kuluu_snapshot::ConquestWorld {
                    ranks: data.ranks,
                    controls: data.controls,
                    influence: data.influence,
                    tally_days: data.tally_days,
                    receipt,
                });
                self.conquest_points = Some(kuluu_snapshot::ConquestPoints {
                    value: data.points,
                    receipt,
                });
                true
            }
            AgentEvent::UnityEvaluationReceived { evaluation } => {
                let info = &mut self.unity_info;
                let next = (
                    Some(evaluation.unity_points),
                    Some(evaluation.partial_personal),
                    Some(evaluation.personal),
                );
                let changed = (info.unity_points, info.partial_personal, info.personal) != next;
                (info.unity_points, info.partial_personal, info.personal) = next;
                changed
            }
            AgentEvent::UnityRankingReceived { record } => {
                use ffxi_proto::unity_info as unity;
                let slot = match record.key {
                    unity::KEY_MEMBERS_PREVIOUS => &mut self.unity_info.members[0],
                    unity::KEY_MEMBERS_CURRENT => &mut self.unity_info.members[1],
                    unity::KEY_POINTS_PREVIOUS => &mut self.unity_info.points[0],
                    unity::KEY_POINTS_CURRENT => &mut self.unity_info.points[1],
                    _ => return false,
                };
                let changed = *slot != Some(record.words);
                *slot = Some(record.words);
                changed
            }
            AgentEvent::MeritBalancesReceived { merit } => {
                let next = Some(kuluu_snapshot::MeritValues {
                    limit_points: merit.limit_points,
                    merit_points: merit.merit_points,
                    max_merit_points: merit.max_merit_points,
                });
                let changed = self.progression.merit != next;
                self.progression.merit = next;
                changed
            }
            AgentEvent::JobPointBalancesReceived { points } => {
                let next = Some(kuluu_snapshot::JobPointValues {
                    access: points.access,
                    jobs: points
                        .jobs
                        .iter()
                        .map(|job| kuluu_snapshot::JobPointBalance {
                            capacity_points: job.capacity_points,
                            job_points: job.job_points,
                            spent: job.spent,
                        })
                        .collect(),
                });
                let changed = self.progression.job_points != next;
                self.progression.job_points = next;
                changed
            }
            AgentEvent::RoeActiveLogReceived { log } => {
                let changed = self.roe_active_log.as_ref() != Some(log);
                self.roe_active_log = Some(log.clone());
                changed
            }
            AgentEvent::CurrenciesUpdated { page, body } => {
                let slot = if *page == 2 {
                    &mut self.currencies_2
                } else {
                    &mut self.currencies_1
                };
                let changed = slot != body;
                slot.clone_from(body);
                changed
            }
            AgentEvent::EntityUpserted {
                entity,
                pos_present,
            } => {
                let latched_self_look = (self.char_id == Some(entity.id))
                    .then_some(self.self_look)
                    .flatten();
                if let Some(idx) = self.entity_index.get(&entity.id).copied() {
                    let existing = &mut self.entities[idx];
                    let preserved_name = entity.name.clone().or_else(|| existing.name.clone());
                    let merged_kind = merge_kind(existing.kind, entity.kind);

                    let preserved_hp_pct = entity.hp_pct.or(existing.hp_pct);

                    let preserved_look = entity.look.or(existing.look).or(latched_self_look);
                    let preserved_npc_state = entity.npc_state.or(existing.npc_state);
                    // Flags4.JobMasterFlag refreshes on every non-despawn 0x0D
                    // (char_update.cpp), unlike the General words — fold the
                    // freshest value into the preserved flags so a pos-only tick
                    // still carries it.
                    let base_char_flags = entity.char_flags.or(existing.char_flags);
                    let preserved_char_flags = match (base_char_flags, entity.job_master_display) {
                        (Some(mut flags), Some(job_master)) => {
                            flags.job_master_display = job_master;
                            Some(flags)
                        }
                        // No General update has arrived yet — a spawn carries
                        // one, so this is defensive (char_update.cpp).
                        // Materialize the flags with just the star.
                        (None, Some(true)) => Some(ffxi_proto::decode::CharFlags {
                            job_master_display: true,
                            ..Default::default()
                        }),
                        _ => base_char_flags,
                    };
                    let preserved_mount_id = entity.mount_id.or(existing.mount_id);
                    // Model-block-gated at the source (char_update.cpp), so merge
                    // like mount_id — never off pos_present.
                    let preserved_monstrosity = entity.monstrosity.or(existing.monstrosity);
                    // UPDATE_HP-gated at the source (entity_update.cpp CEntityUpdatePacket::updateWith), so
                    // merge like char_flags — never off pos_present.
                    let preserved_name_vis = entity.name_vis.or(existing.name_vis);

                    let (
                        preserved_pos,
                        preserved_heading,
                        preserved_speed,
                        preserved_speed_base,
                        preserved_face_target,
                    ) = if *pos_present {
                        (
                            entity.pos,
                            entity.heading,
                            entity.speed,
                            entity.speed_base,
                            entity.face_target,
                        )
                    } else {
                        (
                            existing.pos,
                            existing.heading,
                            existing.speed,
                            existing.speed_base,
                            existing.face_target,
                        )
                    };
                    let position_update = if *pos_present {
                        entity
                            .position_update
                            .map(|stamp| kuluu_snapshot::PositionUpdate {
                                previous_counter: existing
                                    .position_update
                                    .map(|previous| previous.counter),
                                revision: existing
                                    .position_update
                                    .map_or(1, |previous| previous.revision.wrapping_add(1)),
                                ..stamp
                            })
                    } else {
                        existing.position_update
                    };
                    let merged = Entity {
                        name: preserved_name,
                        kind: merged_kind,
                        hp_pct: preserved_hp_pct,
                        look: preserved_look,
                        npc_state: preserved_npc_state,
                        char_flags: preserved_char_flags,
                        mount_id: preserved_mount_id,
                        monstrosity: preserved_monstrosity,
                        pos: preserved_pos,
                        heading: preserved_heading,
                        speed: preserved_speed,
                        speed_base: preserved_speed_base,
                        face_target: preserved_face_target,
                        position_update,
                        name_vis: preserved_name_vis,
                        ..entity.clone()
                    };
                    if *existing == merged {
                        false
                    } else {
                        *existing = merged;
                        self.pending_entity_upserts.insert(entity.id);
                        true
                    }
                } else {
                    let mut inserted = entity.clone();
                    inserted.look = inserted.look.or(latched_self_look);
                    inserted.position_update = if *pos_present {
                        inserted
                            .position_update
                            .map(|stamp| kuluu_snapshot::PositionUpdate {
                                previous_counter: None,
                                revision: 1,
                                ..stamp
                            })
                    } else {
                        None
                    };
                    self.entity_index.insert(entity.id, self.entities.len());
                    self.entities.push(inserted);
                    self.pending_entity_upserts.insert(entity.id);
                    self.pending_entity_removals.remove(&entity.id);
                    true
                }
            }
            AgentEvent::EntityRemoved { id } => {
                let readiness_changed = self.char_id == Some(*id)
                    && (self.self_vitals_ready
                        || self.received_self_server_status.is_some()
                        || self.received_self_login_form.is_some()
                        || self.received_clistatus_main_job.is_some()
                        || self.received_self_status_effects.is_some()
                        || self.received_clistatus_jobs.is_some()
                        || self.ability_recasts_received
                        || self.received_miscdata_job_operands.is_some()
                        || self.spell_recasts.is_some());
                if self.char_id == Some(*id) {
                    self.self_vitals_ready = false;
                    self.received_self_server_status = None;
                    self.clear_magic_mode_receipts();
                    self.clear_self_effect_receipt();
                    self.clear_spell_recasts();
                }
                let tracking_ended = self.end_widescan_tracking_on_nearby_despawn(*id);
                if let Some(act_index) = self
                    .entities
                    .iter()
                    .find(|e| e.id == *id)
                    .map(|e| e.act_index)
                {
                    self.clear_entity_master(act_index);
                    self.entity_masters.retain(|_, master| *master != act_index);
                }
                let before = self.entities.len();
                self.entities.retain(|e| e.id != *id);
                if self.entities.len() != before {
                    self.entity_index = self
                        .entities
                        .iter()
                        .enumerate()
                        .map(|(i, e)| (e.id, i))
                        .collect();
                    self.pending_entity_upserts.remove(id);
                    self.pending_entity_removals.insert(*id);
                }
                self.entities.len() != before || readiness_changed || tracking_ended
            }
            AgentEvent::EntityPetSet {
                owner_act_index,
                pet_act_index,
            } => {
                let previous = self.entity_masters.len();
                self.entity_masters.retain(|pet, master| {
                    master != owner_act_index || Some(*pet) == *pet_act_index
                });
                let removed = self.entity_masters.len() != previous;
                let inserted = pet_act_index.is_some_and(|pet| {
                    self.entity_masters.insert(pet, *owner_act_index) != Some(*owner_act_index)
                });
                removed || inserted
            }
            AgentEvent::EntityMasterSet {
                act_index,
                master_act_index,
            } => match master_act_index {
                Some(master) => self.entity_masters.insert(*act_index, *master) != Some(*master),
                None => self.clear_entity_master(*act_index),
            },
            AgentEvent::OwnPetSynced { targid } => {
                let changed = self.self_pet_targid != *targid;
                self.self_pet_targid = *targid;
                changed
            }
            AgentEvent::NameExtractionMiss { miss } => {
                self.name_misses.push_back(miss.clone());
                while self.name_misses.len() > NAME_MISSES_CAP {
                    self.name_misses.pop_front();
                }
                true
            }
            AgentEvent::EntityPatched {
                id,
                act_index,
                name,
                kind,
                hp_pct,
                allegiance,
                new_character,
                mentor,
                anonymous,
                away,
            } => {
                let idx = match (id, act_index) {
                    (Some(wire_id), _) => self.entity_index.get(wire_id).copied(),
                    (None, Some(act)) => self.entities.iter().position(|e| e.act_index == *act),
                    _ => None,
                };
                let existing = idx.and_then(|i| self.entities.get_mut(i));
                let mut changed = false;
                if let Some(existing) = existing {
                    if let Some(n) = name {
                        if existing.name.as_deref() != Some(n.as_str()) {
                            existing.name = Some(n.clone());
                            changed = true;
                        }
                    }
                    if let Some(k) = kind {
                        let merged = merge_kind(existing.kind, *k);
                        if existing.kind != merged {
                            existing.kind = merged;
                            changed = true;
                        }
                    }
                    if let Some(hp) = hp_pct {
                        if existing.hp_pct != Some(*hp) {
                            existing.hp_pct = Some(*hp);
                            changed = true;
                        }
                    }
                    if let Some(a) = allegiance {
                        // Self's entity may still carry no flags at all (it does not
                        // receive its own 0x0D, research/XiPackets/world/server/0x000D),
                        // so materialize rather than skip.
                        if existing.char_flags.as_ref().map(|f| f.allegiance) != Some(*a) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.allegiance = *a;
                            changed = true;
                        }
                    }
                    if let Some(n) = new_character {
                        if existing.char_flags.as_ref().map(|f| f.new_character) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.new_character = *n;
                            changed = true;
                        }
                    }
                    if let Some(n) = mentor {
                        if existing.char_flags.as_ref().map(|f| f.mentor) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.mentor = *n;
                            changed = true;
                        }
                    }
                    if let Some(n) = anonymous {
                        if existing.char_flags.as_ref().map(|f| f.anonymous) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.anonymous = *n;
                            changed = true;
                        }
                    }
                    if let Some(n) = away {
                        if existing.char_flags.as_ref().map(|f| f.away) != Some(*n) {
                            let flags = existing.char_flags.get_or_insert_with(Default::default);
                            flags.away = *n;
                            changed = true;
                        }
                    }
                    if changed {
                        self.pending_entity_upserts.insert(existing.id);
                    }
                }
                changed
            }
            AgentEvent::ChatLine { line } => {
                self.push_chat(line.clone());
                true
            }
            AgentEvent::LogoutCountdown {
                seconds_remaining,
                shutdown,
            } => {
                let next = LogoutCountdown {
                    seconds_remaining: *seconds_remaining,
                    shutdown: *shutdown,
                };
                let changed = self.logout_countdown != Some(next);
                self.logout_countdown = Some(next);
                changed
            }
            AgentEvent::LogoutCountdownCancelled => {
                let changed = self.logout_countdown.is_some();
                self.logout_countdown = None;
                changed
            }
            AgentEvent::Diagnostics { diagnostics } => {
                let changed = self.diagnostics != *diagnostics;
                self.diagnostics = diagnostics.clone();
                changed
            }
            AgentEvent::NetStats { stats } => {
                let changed = self.net_stats != *stats;
                self.net_stats = *stats;
                changed
            }
            AgentEvent::SetFps { max } => {
                let changed = self.target_fps != *max;
                self.target_fps = *max;
                changed
            }
            AgentEvent::Disconnected { .. } => {
                let cleared =
                    self.clear_zone_scoped_interactions() | self.chat_filter_words.take().is_some();
                let learned_cleared = self.clear_learned_receipts();
                let mode_receipts_cleared = self.clear_magic_mode_receipts();
                let recasts_cleared = self.clear_spell_recasts();
                let effects_cleared = self.clear_self_effect_receipt();
                let changed = learned_cleared
                    || mode_receipts_cleared
                    || recasts_cleared
                    || effects_cleared
                    || self.received_self_server_status.is_some()
                    || self.self_vitals_ready
                    || self.stage != Stage::Disconnected
                    || self.diagnostics.stage != Some(Stage::Disconnected)
                    || self.logout_countdown.is_some()
                    || self.voyage.is_some()
                    || self.widescan != WidescanList::default()
                    || self.delivery_box != DeliveryBoxState::default()
                    || self.party_invite.is_some()
                    || self.storage_access.is_some()
                    || self.mh_2f_unlocked.is_some()
                    || self.mh_guest.is_some()
                    || self.cs_mount_armed
                    || self.conquest_world.is_some()
                    || self.conquest_points.is_some()
                    || self.synthesis_result.is_some()
                    || self.roe_active_log.is_some()
                    || self.unity_info != Default::default()
                    || self.progression != Default::default();
                self.roe_active_log = None;
                self.unity_info = Default::default();
                self.progression = Default::default();
                self.conquest_world = None;
                self.conquest_points = None;
                self.synthesis_result = None;
                self.cs_mount_armed = false;
                self.received_self_server_status = None;
                self.self_vitals_ready = false;
                self.storage_access = None;
                self.mh_2f_unlocked = None;
                self.mh_guest = None;
                self.party_invite = None;
                self.delivery_box = DeliveryBoxState::default();
                self.stage = Stage::Disconnected;
                self.diagnostics.stage = Some(Stage::Disconnected);

                self.logout_countdown = None;
                self.voyage = None;
                self.widescan = WidescanList::default();
                changed || cleared
            }

            AgentEvent::Error { message } => {
                self.push_chat(ChatLine {
                    spans: Vec::new(),
                    channel: ChatChannel::System,
                    sender: "<error>".into(),
                    text: message.clone(),
                    server_ts: 0,
                    relation: None,
                });
                true
            }
            AgentEvent::PartyTableReset { members } => {
                // An authoritative roster containing self answers the invitation.
                let invitation_answered = self.party_invite.is_some()
                    && members.iter().any(|member| {
                        Some(member.unique_no) == self.char_id
                            && member.party_no != ffxi_proto::decode::NO_PARTY
                    });
                if invitation_answered {
                    self.party_invite = None;
                }
                // GROUP_TBL arrived. Two shapes matter:
                //  - solo: LSB answers 0x076 with GROUP_TBL(nullptr) — Kind 0,
                //    no entries. Self is NOT in the table, and self's only
                //    source of stats is GROUP_ATTR (0x061 reply / UPDATE_HP),
                //    so wiping here would leave the frame on 0/0 until the
                //    next HP change. Self stats survive, but membership and
                //    leadership do not.
                //  - party: the table is the authoritative roster. Members it
                //    no longer lists are dropped; members it still lists keep
                //    their stats (the 0x0DD burst that follows refreshes them);
                //    new ids get a skeleton row.
                let self_id = self.char_id;
                let before = self.party.clone();
                self.party.retain(|m| {
                    Some(m.id) == self_id || members.iter().any(|e| e.unique_no == m.id)
                });
                if members.is_empty() {
                    if let Some(own) = self.party.iter_mut().find(|m| Some(m.id) == self_id) {
                        own.party_no = ffxi_proto::decode::NO_PARTY;
                        own.is_party_leader = false;
                        own.is_alliance_leader = false;
                    }
                }
                for entry in members {
                    if let Some(existing) = self.party.iter_mut().find(|m| m.id == entry.unique_no)
                    {
                        existing.act_index = entry.act_index;
                        existing.zone_no = entry.zone_no;
                        existing.is_party_leader = entry.is_party_leader;
                        existing.is_alliance_leader = entry.is_alliance_leader;
                        existing.party_no = entry.party_no;
                    } else {
                        self.party.push(PartyMember {
                            id: entry.unique_no,
                            act_index: entry.act_index,
                            name: None,
                            hp: 0,
                            mp: 0,
                            tp: 0,
                            hp_pct: 0,
                            mp_pct: 0,
                            zone_no: entry.zone_no,
                            main_job: 0,
                            main_job_lv: 0,
                            sub_job: 0,
                            sub_job_lv: 0,
                            is_party_leader: entry.is_party_leader,
                            is_alliance_leader: entry.is_alliance_leader,
                            party_no: entry.party_no,
                            in_mog_house: false,
                        });
                    }
                }
                invitation_answered || before != self.party
            }
            AgentEvent::PartyMemberUpdated { member } => {
                let readiness_changed = !self.self_vitals_ready
                    && member.id != 0
                    && self.char_id == Some(member.id)
                    && matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    );
                self.self_vitals_ready |= readiness_changed;
                if let Some(existing) = self.party.iter_mut().find(|m| m.id == member.id) {
                    let preserved_name = if member.name.is_some() {
                        member.name.clone()
                    } else {
                        existing.name.clone()
                    };
                    let preserved_leader = if member.name.is_none() {
                        existing.is_party_leader
                    } else {
                        member.is_party_leader
                    };
                    let preserved_alliance = if member.name.is_none() {
                        existing.is_alliance_leader
                    } else {
                        member.is_alliance_leader
                    };
                    let preserved_party_no = if member.name.is_none() {
                        existing.party_no
                    } else {
                        member.party_no
                    };
                    // LSB pushes GROUP_ATTR to every alliance member on each HP
                    // change, whatever zone they are in, and never fills its
                    // ZoneNo (LSB 73e01519 CCharEntity::PostTick;
                    // vendor/server/src/map/packets/s2c/0x0df_group_attr.cpp).
                    // Its zero carries no zone, so only GROUP_LIST and
                    // GROUP_TBL move a member between zones.
                    let preserved_zone_no = if member.name.is_none() && member.zone_no == 0 {
                        existing.zone_no
                    } else {
                        member.zone_no
                    };
                    let merged = PartyMember {
                        name: preserved_name,
                        is_party_leader: preserved_leader,
                        is_alliance_leader: preserved_alliance,
                        party_no: preserved_party_no,
                        zone_no: preserved_zone_no,
                        ..member.clone()
                    };
                    if *existing == merged {
                        readiness_changed
                    } else {
                        *existing = merged;
                        true
                    }
                } else {
                    self.party.push(member.clone());
                    true
                }
            }
            AgentEvent::Reconnected { downtime_ms } => {
                self.self_vitals_ready = false;
                let at_unix_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                self.last_reconnect = Some(ReconnectInfo {
                    downtime_ms: *downtime_ms,
                    at_unix_ms,
                });
                true
            }
            AgentEvent::ReactorGoalChanged { goal } => {
                let changed = self.current_goal.as_ref() != Some(goal);
                self.current_goal = Some(goal.clone());
                changed
            }
            AgentEvent::InventoryReady => {
                let changed = !self.inventory.all_loaded;
                self.inventory.all_loaded = true;
                changed
            }

            AgentEvent::ForcedMove { target, .. } => {
                let mut changed = false;
                if let Some(char_id) = self.char_id {
                    if let Some(idx) = self.entity_index.get(&char_id).copied() {
                        let ent = &mut self.entities[idx];
                        changed = ent.pos != target.pos || ent.heading != target.heading;
                        if changed {
                            ent.pos = target.pos;
                            ent.heading = target.heading;
                            self.pending_entity_upserts.insert(char_id);
                        }
                    }
                }
                changed
            }
            // 0x058 (GP_SERV_COMMAND_ASSIST) is pushed by
            // vendor/server/src/map/ai/controllers/player_controller.cpp
            // CPlayerController::Engage only after its IsValidTarget,
            // distance and MsgBasic::WaitLonger checks pass and
            // CController::Engage returns true. It is therefore the server's
            // accept, and the synchronous one: 0x037 CHAR_STATUS carries the
            // same byte from entities/char_entity.cpp CCharEntity::PostTick
            // behind m_nextUpdateTimer. A refused engage sends neither. The
            // write is gated on our own pending or standing engage goal
            // because battleutils::assistTarget pushes the same packet for
            // /assist.
            AgentEvent::TargetChanged { target_id } => {
                let engaged = matches!(
                    self.current_goal,
                    Some(
                        ReactorGoalSnapshot::Engaging { .. } | ReactorGoalSnapshot::Engaged { .. }
                    )
                );
                let status = match target_id {
                    Some(_) if engaged => ffxi_proto::decode::animation::ATTACK,
                    Some(_) => return false,
                    None => ffxi_proto::decode::animation::NONE,
                };
                let changed = self.self_server_status != status;
                self.self_server_status = status;
                changed
            }
            AgentEvent::LowHp { .. }
            | AgentEvent::PartyMemberLowHp { .. }
            | AgentEvent::EngagedBy { .. }
            | AgentEvent::TellReceived { .. }
            | AgentEvent::SceneSummary { .. }
            | AgentEvent::ActionStarted { .. }
            | AgentEvent::EntityEmoted { .. }
            | AgentEvent::HumanInControl { .. }
            | AgentEvent::HumanReleased
            | AgentEvent::MusicChanged { .. }
            | AgentEvent::MusicVolumeChanged { .. }
            | AgentEvent::LevelUp { .. }
            | AgentEvent::SkillLevelUp { .. }
            | AgentEvent::EngageRefused { .. }
            | AgentEvent::Knockbacks { .. }
            | AgentEvent::AdditionalEffect(_)
            | AgentEvent::CombatPopups { .. }
            | AgentEvent::VanaTimeSynced { .. } => false,
            AgentEvent::InventoryUpdated { container, update } => {
                self.apply_furnishing_update(*container, update);
                self.apply_equipment_detail_update(*container, update);
                let entry = self.inventory.containers.entry(*container).or_default();
                match update {
                    InventoryUpdate::Capacities { capacities } => {
                        // Zeros apply too: 0 is LSB's "container disabled"
                        // sentinel (e.g. an expired Mog Locker lease across a
                        // zone change) — sticky grants would keep offering a
                        // bag the server rejects (s2c/0x01c_item_max.cpp GP_SERV_COMMAND_ITEM_MAX::GP_SERV_COMMAND_ITEM_MAX).
                        for (id, cap) in capacities.iter().enumerate() {
                            self.inventory
                                .containers
                                .entry(id as u8)
                                .or_default()
                                .capacity = (*cap).min(u8::MAX as u16) as u8;
                        }
                    }
                    InventoryUpdate::SlotChanged { slot } => {
                        if slot.quantity == 0 {
                            entry.slots.retain(|s| s.index != slot.index);
                        } else if let Some(existing) =
                            entry.slots.iter_mut().find(|s| s.index == slot.index)
                        {
                            // ITEM_LIST carries no extdata, and LSB's zone-in
                            // flood sends one for every equipped item right
                            // after the ITEM_ATTR that stamped its charges and
                            // equip delay (vendor/server/src/map/utils/charutils.cpp
                            // SendInventory); a same-id update without charge
                            // info keeps the timers it cannot restate.
                            let keep_charges = slot.charges_remaining.is_none()
                                && existing.item_no == slot.item_no;
                            let kept = keep_charges.then_some((
                                existing.charges_remaining,
                                existing.next_use_vana_ts,
                                existing.use_delay_end_vana_ts,
                                existing.ready,
                            ));
                            *existing = slot.clone();
                            if let Some((charges, next_use, delay_end, ready)) = kept {
                                existing.charges_remaining = charges;
                                existing.next_use_vana_ts = next_use;
                                existing.use_delay_end_vana_ts = delay_end;
                                existing.ready = ready;
                            }
                        } else {
                            // Keep slot order: the Items (Manual) and Trade
                            // lists show the bag by ascending slot index
                            // (artifacts/zdd13-order-20261030).
                            let at = entry.slots.partition_point(|s| s.index < slot.index);
                            entry.slots.insert(at, slot.clone());
                        }
                    }
                    InventoryUpdate::QuantityChanged {
                        index,
                        quantity,
                        locked,
                    } => {
                        if *quantity == 0 {
                            entry.slots.retain(|s| s.index != *index);
                        } else if let Some(existing) =
                            entry.slots.iter_mut().find(|s| s.index == *index)
                        {
                            existing.quantity = *quantity;
                            existing.locked = *locked;
                        }
                    }
                    InventoryUpdate::FurnishingChanged { .. }
                    | InventoryUpdate::EquipmentDetailChanged { .. } => {}
                }
                true
            }
            AgentEvent::DeliveryBoxUpdated { box_no, update } => {
                let dbox = &mut self.delivery_box;
                match update {
                    DeliveryBoxUpdate::Opened => {
                        *dbox = DeliveryBoxState {
                            open: Some(*box_no),
                            slots: vec![None; ffxi_proto::map::pbx::SLOT_COUNT],
                            queued: 0,
                            recipient: None,
                            recipient_status: RecipientStatus::Unset,
                            recipient_checks: 0,
                        };
                    }
                    DeliveryBoxUpdate::Closed => {
                        *dbox = DeliveryBoxState::default();
                    }
                    DeliveryBoxUpdate::SlotChanged { slot, item } => {
                        if dbox.slots.len() < ffxi_proto::map::pbx::SLOT_COUNT {
                            dbox.slots.resize(ffxi_proto::map::pbx::SLOT_COUNT, None);
                        }
                        if let Some(cell) = dbox.slots.get_mut(*slot as usize) {
                            *cell = item.clone();
                        }
                    }
                    DeliveryBoxUpdate::PendingCount { count } => {
                        dbox.queued = *count;
                    }
                    DeliveryBoxUpdate::RecipientPending { name } => {
                        dbox.recipient = Some(name.clone());
                        dbox.recipient_status = RecipientStatus::Pending;
                    }
                    DeliveryBoxUpdate::RecipientCheck { ok, same_account } => {
                        dbox.recipient_checks = dbox.recipient_checks.wrapping_add(1);
                        if *ok {
                            dbox.recipient_status = RecipientStatus::Ok {
                                same_account: *same_account,
                            };
                        } else {
                            dbox.recipient = None;
                            dbox.recipient_status = RecipientStatus::NoSuchChar;
                        }
                    }
                    DeliveryBoxUpdate::Failed { .. } => return false,
                }
                true
            }
            AgentEvent::EquipUpdated {
                slot,
                container,
                container_index,
            } => {
                let mut changed = false;
                if let Some(cell) = self.equipment.get_mut(*slot as usize) {
                    // The server reports an empty/unequipped slot as inventory
                    // index 0 (charutils.cpp UnequipItem queueEquipChange(LOC_INVENTORY,
                    // 0, ...)). Index 0 is reserved (Gil in LOC_INVENTORY) and is
                    // never a real equipped item, so treat it as cleared — else
                    // resolve_equipment joins it to Gil.
                    let next = (*container_index != 0).then_some(EquippedRef {
                        container: *container,
                        container_index: *container_index,
                    });
                    changed = *cell != next;
                    *cell = next;
                }
                changed
            }
            AgentEvent::EquipCleared => {
                let changed = self.equipment.iter().any(|c| c.is_some());
                self.equipment = [None; EQUIPMENT_SLOTS];
                changed
            }
            AgentEvent::SelfLookUpdated { look } => {
                let mut changed = self.self_look != Some(*look);
                self.self_look = Some(*look);
                if let Some(char_id) = self.char_id {
                    if let Some(idx) = self.entity_index.get(&char_id).copied() {
                        let ent = &mut self.entities[idx];
                        changed |= ent.look != Some(*look);
                        if changed && ent.look != Some(*look) {
                            ent.look = Some(*look);
                            self.pending_entity_upserts.insert(char_id);
                        }
                    }
                }
                changed
            }
            AgentEvent::MountsKnownUpdated { ids } => {
                if !self.char_id.is_some_and(|id| id != 0)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let changed = self.mounts_known.as_ref() != Some(ids);
                self.mounts_known = Some(ids.clone());
                changed
            }
            AgentEvent::SpellsKnownUpdated { ids } => {
                let changed = !self.spells_known_received || self.spells_known != *ids;
                self.spells_known = ids.clone();
                self.spells_known_received = true;
                changed
            }
            AgentEvent::CommandDataUpdated {
                weapon_skills,
                job_abilities,
                pet_abilities,
                traits,
            } => {
                let changed = self.command_data_received != traits.is_some()
                    || self.job_traits_known != *traits
                    || self.weaponskills_known != *weapon_skills
                    || self.job_abilities_known != *job_abilities
                    || self.pet_abilities_known != *pet_abilities;
                self.weaponskills_known = weapon_skills.clone();
                self.job_abilities_known = job_abilities.clone();
                self.pet_abilities_known = pet_abilities.clone();
                self.command_data_received = traits.is_some();
                self.job_traits_known = traits.clone();
                changed
            }
            AgentEvent::KeyItemsUpdated {
                table_index,
                ids,
                seen_ids,
            } => {
                let base = *table_index as usize * KEY_ITEMS_PER_TABLE;
                let table_range = base..base + KEY_ITEMS_PER_TABLE;
                let replace_table = |list: &mut Vec<u16>, incoming: &[u16]| {
                    let before = list.clone();
                    list.retain(|id| !table_range.contains(&(*id as usize)));
                    list.extend(incoming.iter().copied());
                    list.sort_unstable();
                    list.dedup();
                    *list != before
                };
                let owned_changed = replace_table(&mut self.key_items, ids);
                let seen_changed = replace_table(&mut self.key_items_seen, seen_ids);
                owned_changed || seen_changed
            }

            AgentEvent::CheckEquipReceived {
                target_id,
                act_index,
                items,
            } => {
                let r = self.check_result_mut(*target_id, *act_index);
                let mut changed = false;
                for &(slot, item_no) in items {
                    if let Some(cell) = r.equipped.get_mut(slot as usize) {
                        changed |= *cell != Some(item_no);
                        *cell = Some(item_no);
                    }
                }
                changed
            }
            AgentEvent::ChatFilterWordsReceived { words } => {
                self.chat_filter_words.replace(*words) != Some(*words)
            }
            AgentEvent::CheckGeneralReceived {
                target_id,
                act_index,
                main_job,
                sub_job,
                main_job_lv,
                sub_job_lv,
                master_lv,
                linkshell,
                linkshell_icon,
            } => {
                let r = self.check_result_mut(*target_id, *act_index);
                let next = (*main_job, *sub_job, *main_job_lv, *sub_job_lv, *master_lv);
                let mut changed = (
                    r.main_job,
                    r.sub_job,
                    r.main_job_lv,
                    r.sub_job_lv,
                    r.master_lv,
                ) != next;
                (
                    r.main_job,
                    r.sub_job,
                    r.main_job_lv,
                    r.sub_job_lv,
                    r.master_lv,
                ) = next;
                changed |= r.linkshell != *linkshell;
                r.linkshell.clone_from(linkshell);
                changed |= r.linkshell_icon != *linkshell_icon;
                r.linkshell_icon = *linkshell_icon;
                changed
            }
            AgentEvent::CheckMessageReceived { name, message } => {
                let next = CheckMessage {
                    name: name.clone(),
                    message: message.clone(),
                };
                let changed = self.check_message.as_ref() != Some(&next);
                self.check_message = Some(next);
                changed
            }
            AgentEvent::CheckCleared => {
                let changed = self.check_result.is_some() || self.check_message.is_some();
                self.check_result = None;
                self.check_message = None;
                changed
            }
            AgentEvent::BazaarOpened {
                seller_id,
                seller_index,
                seller_name,
            } => {
                self.bazaar = Some(BazaarView {
                    seller_id: *seller_id,
                    seller_index: *seller_index,
                    seller_name: seller_name.clone(),
                    items: Vec::new(),
                });
                true
            }
            AgentEvent::BazaarItemReceived {
                index,
                item_no,
                quantity,
                price,
                tax_rate,
            } => {
                let Some(view) = self.bazaar.as_mut() else {
                    return false;
                };
                let before = view.items.clone();
                view.items.retain(|it| it.index != *index);
                if *price != 0 && *quantity != 0 {
                    view.items.push(BazaarItem {
                        index: *index,
                        item_no: *item_no,
                        quantity: *quantity,
                        price: *price,
                        tax_rate: *tax_rate,
                    });
                    view.items.sort_unstable_by_key(|it| it.index);
                }
                view.items != before
            }
            AgentEvent::BazaarClosed => {
                let changed = self.bazaar.is_some();
                self.bazaar = None;
                changed
            }
            AgentEvent::BazaarBuyResult { ok } => {
                let text = if *ok {
                    "Purchased.".to_string()
                } else {
                    "The purchase failed.".to_string()
                };
                self.push_chat(ChatLine {
                    spans: Vec::new(),
                    channel: ChatChannel::System,
                    sender: "<bazaar>".into(),
                    text,
                    server_ts: 0,
                    relation: None,
                });
                true
            }
            AgentEvent::BazaarSoldToOther {
                buyer,
                index,
                quantity,
            } => {
                let item = self
                    .bazaar
                    .as_ref()
                    .and_then(|v| v.items.iter().find(|it| it.index == *index))
                    .and_then(|it| ffxi_vocab::item_names::lookup(it.item_no))
                    .unwrap_or("an item");
                self.push_chat(ChatLine {
                    spans: Vec::new(),
                    channel: ChatChannel::System,
                    sender: "<bazaar>".into(),
                    text: format!("{buyer} purchased {quantity}x {item}."),
                    server_ts: 0,
                    relation: None,
                });
                true
            }
            AgentEvent::EventStart { .. }
            | AgentEvent::KeyRotated { .. }
            | AgentEvent::CutsceneStarted { .. }
            | AgentEvent::MapOpen { .. }
            | AgentEvent::MapMarkerPlaced { .. }
            | AgentEvent::MapClosed => false,
            AgentEvent::EventActorPlaced {
                id,
                position,
                heading,
            } => {
                let Some(&index) = self.entity_index.get(id) else {
                    return false;
                };
                let entity = &mut self.entities[index];
                entity.pos = *position;
                entity.heading = *heading;
                true
            }
            AgentEvent::EventActorModel { id, modelid } => {
                let Some(&index) = self.entity_index.get(id) else {
                    return false;
                };
                let entity = &mut self.entities[index];
                let look = Some(ffxi_proto::decode::LookData::Standard { modelid: *modelid });
                if entity.look == look {
                    return false;
                }
                entity.look = look;
                true
            }
            AgentEvent::CutsceneCue { cue } => match cue {
                CutsceneCue::SceneMapLoad { map } => {
                    let sub_area = self.event_scene_sub_area.take().is_some();
                    self.event_scene_zone.replace(*map) != Some(*map) || sub_area
                }
                CutsceneCue::SceneMapRestore => {
                    let sub_area = self.event_scene_sub_area.take().is_some();
                    self.event_scene_zone.take().is_some() || sub_area
                }
                CutsceneCue::SceneSubArea { sub_area } => {
                    self.event_scene_sub_area.replace(*sub_area) != Some(*sub_area)
                }
                CutsceneCue::WindOverride { base, width } => {
                    let wind = kuluu_snapshot::EventWind {
                        base: *base,
                        width: *width,
                    };
                    self.event_wind.replace(wind) != Some(wind)
                }
                CutsceneCue::WeatherOverride {
                    weather,
                    fade_seconds,
                } => {
                    let weather = kuluu_snapshot::EventWeather {
                        weather: *weather,
                        fade_seconds: *fade_seconds,
                    };
                    self.event_weather.replace(weather) != Some(weather)
                }
                CutsceneCue::WeatherRestore => self.event_weather.take().is_some(),
                CutsceneCue::ActorFlag { target, flag, set } => {
                    let Some(id) = self.event_actor_id(*target) else {
                        return false;
                    };
                    let flags = self.event_actor_flags.entry(id).or_insert_with(|| {
                        kuluu_snapshot::EventActorFlags {
                            id,
                            ..Default::default()
                        }
                    });
                    let before = *flags;
                    flags.assign(*flag, *set);
                    *flags != before
                }
                _ => false,
            },
            AgentEvent::EventActorLook { actor, look } => {
                let Some(id) = self.event_actor_id(*actor) else {
                    return false;
                };
                self.event_looks.insert(id, *look) != Some(*look)
            }
            AgentEvent::EventActorScale { actor, percent } => {
                let Some(id) = self.event_actor_id(*actor) else {
                    return false;
                };
                self.event_scales.insert(id, *percent) != Some(*percent)
            }
            AgentEvent::CutsceneEnded => {
                let changed = self.cs_mount_armed
                    || self.event_scene_zone.is_some()
                    || self.event_scene_sub_area.is_some()
                    || self.event_wind.is_some()
                    || self.event_weather.is_some();
                self.cs_mount_armed = false;
                self.event_wind = None;
                self.event_weather = None;
                self.event_scene_zone = None;
                self.event_scene_sub_area = None;
                let mut released = false;
                for flags in self.event_actor_flags.values_mut() {
                    let before = *flags;
                    flags.end_event();
                    released |= *flags != before;
                }
                self.clear_event_actor_overrides() || changed || released
            }
            AgentEvent::EventDialog { dialog } => {
                let changed = self.dialog.as_ref() != Some(dialog);
                self.dialog = Some(dialog.clone());
                changed
            }
            AgentEvent::EventCancelPolicyChanged {
                event_id,
                npc_id,
                act_index,
                event_para,
                cancel_armed,
            } => {
                let Some(dialog) = self.dialog.as_mut() else {
                    return false;
                };
                if (
                    dialog.event_id,
                    dialog.npc_id,
                    dialog.act_index,
                    dialog.event_para,
                ) != (*event_id, *npc_id, *act_index, *event_para)
                {
                    return false;
                }
                let changed = dialog.cancel_armed != *cancel_armed;
                dialog.cancel_armed = *cancel_armed;
                changed
            }
            AgentEvent::DialogDismissed => {
                let changed = self.dialog.is_some();
                self.dialog = None;
                changed
            }
            AgentEvent::ShopUpdated { shop } => {
                let changed = self.shop.as_ref() != Some(shop);
                self.shop = Some(shop.clone());
                changed
            }
            AgentEvent::ShopClosed => {
                let changed = self.shop.is_some();
                self.shop = None;
                changed
            }
            AgentEvent::ShopSellAppraisal { .. } => false,
            AgentEvent::StatusIconsUpdated { icons, expiries } => {
                let changed = self.status_icons != *icons || self.status_icon_expiries != *expiries;
                self.status_icons = icons.clone();
                self.status_icon_expiries = expiries.clone();
                changed
            }
            AgentEvent::AbilityRecastsUpdated { recasts } => {
                let changed = self.ability_recasts != *recasts;
                self.ability_recasts = recasts.clone();
                changed
            }
            AgentEvent::JobInfoUpdated { info } => {
                let mut changed = self.job_info != Some(*info);
                self.job_info = Some(*info);
                if info.mjob_no != ffxi_proto::automaton::PUP_JOB {
                    changed |= self.self_automaton.take().is_some();
                }
                if info.mjob_no != ffxi_proto::monstrosity::MONSTROSITY_JOB {
                    changed |= self.monstrosity.clear();
                }
                changed
            }
            AgentEvent::MonstrosityRecordReceived { record } => {
                self.monstrosity.apply_record(*record)
            }
            AgentEvent::MonstrosityMiscReceived { misc } => {
                self.monstrosity.apply_misc((**misc).clone())
            }
            AgentEvent::SelfAutomatonUpdated { automaton } => {
                let changed = self.self_automaton.as_ref() != Some(&**automaton);
                self.self_automaton = Some((**automaton).clone());
                changed
            }
            AgentEvent::MogHouse2fUnlockUpdated { unlocked } => {
                let changed = self.mh_2f_unlocked != Some(*unlocked);
                self.mh_2f_unlocked = Some(*unlocked);
                changed
            }
            AgentEvent::MogHouseGuestUpdated { guest } => {
                let changed = self.mh_guest != Some(*guest);
                self.mh_guest = Some(*guest);
                changed
            }
            AgentEvent::StorageAccessUpdated { facts } => {
                let changed = self.storage_access.as_ref() != Some(facts);
                self.storage_access = Some(facts.clone());
                changed
            }
            AgentEvent::TreasurePoolUpdated { slot } => {
                self.treasure_pool
                    .resize(ffxi_proto::decode::TREASURE_POOL_SIZE, None);
                match self.treasure_pool.get_mut(slot.slot as usize) {
                    Some(dest) => {
                        let changed = dest.as_ref() != Some(slot.as_ref());
                        *dest = Some((**slot).clone());
                        changed
                    }
                    None => false,
                }
            }
            AgentEvent::TreasurePoolCleared { slot } => {
                match self.treasure_pool.get_mut(*slot as usize) {
                    Some(dest) => dest.take().is_some(),
                    None => false,
                }
            }
            AgentEvent::DeathTimerUpdated {
                seconds_until_homepoint,
            } => {
                let changed = self.death_homepoint_secs != *seconds_until_homepoint
                    || (seconds_until_homepoint.is_none() && self.death_menu_offer.is_some());
                self.death_homepoint_secs = *seconds_until_homepoint;
                if seconds_until_homepoint.is_none() {
                    self.death_menu_offer = None;
                }
                changed
            }
            AgentEvent::DeathMenuUpdated { offer } => {
                let changed = self.death_menu_offer != *offer;
                self.death_menu_offer = *offer;
                changed
            }
            AgentEvent::WeatherUpdated {
                weather_number,
                transition_minutes,
            } => {
                let changed = self.current_weather != Some(*weather_number);
                self.current_weather = Some(*weather_number);
                self.current_weather_transition_minutes = *transition_minutes;
                changed
            }
            // A one-shot cue for the renderer; the session mirror keeps no state for it.
            AgentEvent::ZoneRoutineStart { .. }
            | AgentEvent::ActorRoutineStart { .. }
            | AgentEvent::MagicRoutineStart { .. } => false,
            AgentEvent::VisibilityListReplaced { ids } => {
                let previous = self.visibility_list.replace(ids.clone());
                let previous = previous.unwrap_or_default();
                // An entity whose listing flips must reach the next delta.
                for id in ids.iter().chain(&previous) {
                    if ids.contains(id) != previous.contains(id)
                        && self.entity_index.contains_key(id)
                    {
                        self.pending_entity_upserts.insert(*id);
                    }
                }
                previous != *ids
            }
            AgentEvent::EventEnded => {
                // The shop is deliberately untouched: it is not event-scoped
                // (a vendor runs `showText` + `sendMenu`, not `startEvent` —
                // vendor/server/scripts/globals/shop.lua), and the server even
                // refuses SHOP_BUY while InEvent. `ShopClosed` owns its close.
                let changed = self.dialog.is_some();
                self.dialog = None;
                changed
            }
            AgentEvent::SpellRecastsUpdated { update } => {
                let version = (update.epoch, update.revision);
                if update.actor_id == 0
                    || self.char_id != Some(update.actor_id)
                    || version <= self.spell_recast_version
                {
                    return false;
                }
                if let Some(projection) = &update.projection {
                    if projection.actor_id != update.actor_id
                        || projection.epoch != update.epoch
                        || projection.revision != update.revision
                        || self.zone_id != Some(projection.zone_id)
                        || !matches!(
                            self.stage,
                            Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                        )
                    {
                        return false;
                    }
                }
                self.spell_recast_version = version;
                let changed = self.spell_recasts != update.projection;
                self.spell_recasts = update.projection.clone();
                changed
            }
            AgentEvent::SelfStatusEffectsReceived { char_id, effects } => {
                if *char_id == 0
                    || self.char_id != Some(*char_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let changed = self.received_self_status_effects != Some(*effects);
                self.received_self_status_effects = Some(*effects);
                changed
            }
            AgentEvent::SelfLoginFormReceived { char_id, form_word } => {
                if *char_id == 0
                    || self.char_id != Some(*char_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let changed = self.received_self_login_form != Some(*form_word);
                self.received_self_login_form = Some(*form_word);
                changed
            }
            AgentEvent::SelfCliStatusJobsReceived { char_id, jobs } => {
                if *char_id == 0
                    || self.char_id != Some(*char_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let changed = self.received_clistatus_jobs != Some(*jobs)
                    || self.received_clistatus_main_job != Some(jobs.main_job);
                self.received_clistatus_jobs = Some(*jobs);
                self.received_clistatus_main_job = Some(jobs.main_job);
                changed
            }
            AgentEvent::SelfAbilityRecastsReceived { char_id } => {
                if *char_id == 0
                    || self.char_id != Some(*char_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let changed = !self.ability_recasts_received;
                self.ability_recasts_received = true;
                changed
            }
            AgentEvent::SelfJobSupplementReceived { char_id, operands } => {
                if *char_id == 0
                    || self.char_id != Some(*char_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let changed = self.received_miscdata_job_operands != Some(*operands);
                self.received_miscdata_job_operands = Some(*operands);
                changed
            }
            AgentEvent::SelfCliStatusMainJobReceived { char_id, main_job } => {
                if *char_id == 0
                    || self.char_id != Some(*char_id)
                    || !matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    )
                {
                    return false;
                }
                let contradicts_tuple = self
                    .received_clistatus_jobs
                    .is_some_and(|jobs| jobs.main_job != *main_job);
                // Retain matching legacy updates without inventing levels; invalidate contradictory tuples atomically.
                if contradicts_tuple {
                    self.received_clistatus_jobs = None;
                }
                let changed =
                    contradicts_tuple || self.received_clistatus_main_job != Some(*main_job);
                self.received_clistatus_main_job = Some(*main_job);
                changed
            }
            AgentEvent::SelfServerStatus { status, mount_id } => {
                let scoped = self.char_id.is_some_and(|id| id != 0)
                    && matches!(
                        self.stage,
                        Stage::MapBootstrap | Stage::Zoning | Stage::InZone
                    );
                let receipt_changed = scoped && self.received_self_server_status != Some(*status);
                if scoped {
                    self.received_self_server_status = Some(*status);
                }
                if self.cs_mount_armed && !ffxi_proto::decode::animation::is_mounted(*status) {
                    return receipt_changed;
                }
                self.cs_mount_armed = false;
                let changed = receipt_changed
                    || self.self_server_status != *status
                    || self.self_mount_id != *mount_id;
                self.self_server_status = *status;
                self.self_mount_id = *mount_id;
                changed
            }
            AgentEvent::CsMountArmed { status, mount_id } => {
                let changed = self.self_server_status != *status || self.self_mount_id != *mount_id;
                self.self_server_status = *status;
                self.self_mount_id = *mount_id;
                self.cs_mount_armed = ffxi_proto::decode::animation::is_mounted(*status);
                changed
            }
            // Machine inputs (consumed by the reactor, not the rendered projection).
            AgentEvent::FishingCast { .. }
            | AgentEvent::FishingServerPhase { .. }
            | AgentEvent::FishingEnded => false,
            // Only labels a cast already in flight. The hook message is a plain
            // zone-dialog line whose index another message in the same zone
            // could collide with, so it must never be what *starts* the HUD —
            // the server's FISHING_START phase does that first.
            AgentEvent::FishHookedSize { size } => match self.self_fishing.as_mut() {
                Some(f) => {
                    let changed = f.size != Some(*size);
                    f.size = Some(*size);
                    changed
                }
                None => false,
            },
            AgentEvent::FishHooked { params } => {
                let f = self.self_fishing.get_or_insert(SelfFishing::starting(1));
                let changed = f.fish != Some(*params) || f.fish_hp != params.stamina;
                f.fish = Some(*params);
                f.fish_hp = params.stamina;
                changed
            }
            AgentEvent::FishingPhaseChanged { phase } => match phase {
                Some(p) => {
                    let changed = self.self_fishing.map(|f| f.phase) != Some(*p);
                    self.self_fishing
                        .get_or_insert(SelfFishing::starting(*p))
                        .phase = *p;
                    changed
                }
                None => {
                    let changed = self.self_fishing.is_some();
                    self.self_fishing = None;
                    changed
                }
            },
            AgentEvent::EmoteListUpdated {
                job_bits,
                chair_bits,
            } => {
                let changed =
                    self.emote_jobs != Some(*job_bits) || self.emote_chairs != Some(*chair_bits);
                self.emote_jobs = Some(*job_bits);
                self.emote_chairs = Some(*chair_bits);
                changed
            }
            AgentEvent::FishingProgress { fish_hp, arrow } => {
                let mut changed = false;
                if let Some(f) = self.self_fishing.as_mut() {
                    changed = f.fish_hp != *fish_hp || f.arrow != *arrow;
                    f.fish_hp = *fish_hp;
                    f.arrow = *arrow;
                }
                changed
            }
            AgentEvent::WidescanListStart => {
                let changed = !self.widescan.entries.is_empty() || !self.widescan.building;
                self.widescan.entries.clear();
                self.widescan.building = true;
                changed
            }
            AgentEvent::WidescanEntryReceived { entry } => {
                if !self.widescan.building {
                    return false;
                }
                self.widescan.entries.push(entry.clone());
                true
            }
            AgentEvent::WidescanListEnd => {
                let changed = self.widescan.building;
                self.widescan.building = false;
                changed
            }
            AgentEvent::WidescanTrackUpdated { tracked } => {
                if self.widescan_track_stopped {
                    return false;
                }
                let changed = self.widescan.tracked != *tracked;
                self.widescan.tracked = *tracked;
                changed
            }
            AgentEvent::WidescanTrackStopped => {
                let changed = self.widescan.tracked.is_some();
                self.widescan.tracked = None;
                self.widescan_track_stopped = true;
                changed
            }
            AgentEvent::WidescanTrackRequested => {
                self.widescan_track_stopped = false;
                false
            }
            AgentEvent::AuctionMenuOpened => {
                self.auction.open = true;
                self.auction.open_generation = self.auction.open_generation.wrapping_add(1);
                self.auction.busy = None;
                true
            }
            AgentEvent::AuctionOpStarted { op } => {
                let changed = self.auction.busy != Some(*op);
                self.auction.busy = Some(*op);
                changed
            }
            AgentEvent::PartyMemberListRequested => {
                let changed = self.party_member_list != PartyMemberList::Idle;
                self.party_member_list = PartyMemberList::Idle;
                changed
            }
            AgentEvent::LinkshellRosterRequested { shell_id, request } => {
                self.linkshell_roster = LinkshellRoster::Pending {
                    shell_id: *shell_id,
                    request: *request,
                };
                true
            }
            AgentEvent::LinkshellRosterResults {
                shell_id,
                request,
                members,
            } => {
                if self.linkshell_roster.pending_request() != Some((*shell_id, *request)) {
                    return false;
                }
                self.linkshell_roster = LinkshellRoster::Rows {
                    shell_id: *shell_id,
                    request: *request,
                    members: members.clone(),
                };
                true
            }
            AgentEvent::LinkshellRosterUnavailable { shell_id, request } => {
                if self.linkshell_roster.pending_request() != Some((*shell_id, *request)) {
                    return false;
                }
                self.linkshell_roster = LinkshellRoster::Unavailable {
                    shell_id: *shell_id,
                    request: *request,
                };
                true
            }
            AgentEvent::ZonesVisitedReceived { bits } => {
                if self.zones_visited == *bits {
                    return false;
                }
                self.zones_visited = bits.clone();
                true
            }
            AgentEvent::PlayerSearchRequested { revision, scope } => {
                self.player_search = PlayerSearch::Pending {
                    revision: *revision,
                    scope: *scope,
                };
                true
            }
            AgentEvent::PlayerSearchResults {
                revision,
                scope,
                total,
                players,
            } => {
                if self.player_search.pending() != Some((*revision, *scope)) {
                    return false;
                }
                self.player_search = PlayerSearch::Rows {
                    revision: *revision,
                    scope: *scope,
                    total: *total,
                    players: players.clone(),
                };
                true
            }
            AgentEvent::PlayerSearchUnavailable { revision, scope } => {
                if self.player_search.pending() != Some((*revision, *scope)) {
                    return false;
                }
                self.player_search = PlayerSearch::Unavailable {
                    revision: *revision,
                    scope: *scope,
                };
                true
            }
            AgentEvent::PartyGroupId { group_id } => {
                let next = if *group_id == 0 {
                    PartyMemberList::Rows {
                        group_id: 0,
                        members: Vec::new(),
                    }
                } else {
                    PartyMemberList::Pending {
                        group_id: *group_id,
                    }
                };
                let changed = self.party_member_list != next;
                self.party_member_list = next;
                changed
            }
            AgentEvent::PartyMemberListResults { group_id, members } => {
                self.party_member_list = PartyMemberList::Rows {
                    group_id: *group_id,
                    members: members.clone(),
                };
                true
            }
            AgentEvent::PartyMemberListUnavailable { group_id } => {
                self.party_member_list = PartyMemberList::Unavailable {
                    group_id: *group_id,
                };
                true
            }
            AgentEvent::AuctionBrowseResults {
                category,
                total,
                listings,
            } => {
                self.auction.browse = Some(AhCatalogView {
                    category: *category,
                    total: *total,
                    listings: listings.clone(),
                });
                self.auction.busy = None;
                true
            }
            AgentEvent::AuctionHistoryResults { history } => {
                self.auction.history = AuctionHistory::from_answer(history.clone());
                self.auction.busy = None;
                true
            }
            AgentEvent::AuctionHistoryPending => {
                let changed = self.auction.history != AuctionHistory::Pending;
                self.auction.history = AuctionHistory::Pending;
                changed
            }
            AgentEvent::AuctionHistoryUnavailable => {
                self.auction.history = AuctionHistory::Unavailable;
                self.auction.busy = None;
                true
            }
            AgentEvent::AuctionSearchFailed => {
                let changed = self.auction.busy.is_some();
                self.auction.busy = None;
                changed
            }
            AgentEvent::AuctionSellQuote { quote, .. } => {
                let changed = self.auction.fee_quote != *quote;
                self.auction.fee_quote = *quote;
                changed
            }
            AgentEvent::AuctionSellRequested => self.auction.fee_quote.take().is_some(),
            // A LotIn result spends the quote whether or not the listing
            // succeeded; a retry needs a fresh AskCommit (kuluu-next-uiy).
            AgentEvent::AuctionSellResult { .. } => self.auction.fee_quote.take().is_some(),
            AgentEvent::AuctionBidResult { .. } => {
                let changed = self.auction.busy.is_some();
                self.auction.busy = None;
                changed
            }
            AgentEvent::AuctionSalesStatusReset { result } => {
                if *result != ffxi_proto::decode::AUCTION_RESULT_OPEN {
                    return false;
                }
                let changed = self.auction.sales_status.iter().any(Option::is_some);
                self.auction.sales_status = Default::default();
                changed
            }
            AgentEvent::AuctionSalesSlot { slot, sale } => {
                let Some(cell) = self.auction.sales_status.get_mut(*slot as usize) else {
                    return false;
                };
                let changed = cell != sale;
                *cell = sale.clone();
                changed
            }
            AgentEvent::AuctionCancelResult { .. } => false,
            AgentEvent::SelfCastStarted { name, total_ms } => {
                self.self_casting = Some(SelfCasting {
                    name: name.clone(),
                    elapsed_ms: 0,
                    total_ms: *total_ms,
                    interrupted: false,
                });
                true
            }
            AgentEvent::SelfCastProgress { elapsed_ms } => {
                let mut changed = false;
                if let Some(c) = self.self_casting.as_mut() {
                    changed = c.elapsed_ms != *elapsed_ms;
                    c.elapsed_ms = *elapsed_ms;
                }
                changed
            }
            AgentEvent::SelfCastEnded { interrupted } => {
                let changed = self.self_casting.is_some();
                if *interrupted {
                    if let Some(c) = self.self_casting.as_mut() {
                        c.interrupted = true;
                    }
                }
                self.self_casting = None;
                changed
            }
        }
    }
}

/// One target's knockback out of a 0x028: `level` is the wire's 3-bit
/// Knockback (vendor/server/src/map/enums/action/knockback.h), 1..=7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnockbackHit {
    pub target_id: u32,
    pub level: u8,
}

/// The add-effect block of a 0x028's first target's first result: `kind` is the wire's 6-bit
/// proc kind (vendor/server/src/map/packets/s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack),
/// never zero here. A weapon skill that closes a skillchain carries the chain property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdditionalEffect {
    pub actor_id: u32,
    pub target_id: u32,
    pub kind: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    /// The own Puppetmaster automaton set from an s2c 0x044 record.
    SelfAutomatonUpdated {
        automaton: Box<kuluu_snapshot::SelfAutomaton>,
    },
    /// The own Monstrosity record from an s2c 0x044 record of job 23.
    MonstrosityRecordReceived {
        record: ffxi_proto::monstrosity::MonstrosityRecord,
    },
    /// The accolade fields of an s2c 0x061.
    UnityEvaluationReceived {
        evaluation: ffxi_proto::unity_info::UnityEvaluation,
    },
    /// An s2c 0x063 type 7 ranking array of the Unity Information page.
    UnityRankingReceived {
        record: ffxi_proto::unity_info::RankingRecord,
    },
    /// An s2c 0x063 type 2 block: the Limit Point and Merit Point balances.
    MeritBalancesReceived {
        merit: ffxi_proto::progression::MeritBalances,
    },
    /// An s2c 0x063 type 5 block: the Job Point balances of every job.
    JobPointBalancesReceived {
        points: Box<ffxi_proto::progression::JobPointBalances>,
    },
    /// An s2c 0x063 MISCDATA block of type 3 or 4.
    MonstrosityMiscReceived {
        misc: Box<ffxi_proto::monstrosity::MonstrosityMisc>,
    },
    BlueMagicContextStarted {
        context: u64,
        self_id: u32,
    },
    BlueMagicContextEnded {
        context: u64,
    },
    SelfBlueMagicSource {
        zone_id: u16,
        source: Box<kuluu_snapshot::SelfBlueMagicSources>,
    },
    SelfChatSource {
        self_id: u32,
        epoch: u64,
        update: crate::chat_sources::ChatReceiptUpdate,
    },

    /// A party invitation arrived (`Some(inviter)`) or was answered (`None`).
    PartyInvitation {
        from: Option<String>,
    },

    Connected {
        account_id: u32,
        char_id: u32,
        character: String,
        zone_id: u16,
    },
    StageChanged {
        stage: Stage,
    },
    ZoneChanged {
        from: Option<u16>,
        to: u16,

        #[serde(default)]
        myroom: Option<MyRoomInfo>,

        #[serde(default)]
        mog_zone_flag: bool,
    },
    VoyageSynced {
        voyage: kuluu_snapshot::Voyage,
    },
    /// `SubMapNumber` out of 0x00A LOGIN, emitted right after the
    /// [`AgentEvent::ZoneChanged`] that clears it.
    SubAreaSynced {
        sub_area: Option<u16>,
    },
    PositionChanged {
        pos: Position,
    },
    CharStatsUpdated {
        stats: CharStatsRaw,
    },
    SkillsUpdated {
        skill_base: Vec<u16>,
    },
    /// s2c 0x021: player `id` asks to trade.
    TradeRequested {
        id: u32,
        act_index: u16,
    },
    /// s2c 0x022: a trade state change about player `id`. `kind` is LSB's
    /// GP_ITEM_TRADE_RES_KIND: 0 Start, 1 Cancel, 2 Make, 3 MakeCancel, 9 End,
    /// 4-8 errors.
    TradeResult {
        id: u32,
        act_index: u16,
        kind: u32,
    },
    /// This client sent trade Cancel. LSB tells only the partner, so the
    /// session clears its own trade state.
    TradeLeft,
    /// s2c 0x025 (`mine`) or 0x023 (partner) slot update; slot 0 is gil.
    TradeSlot {
        mine: bool,
        trade_index: u8,
        item_no: u16,
        count: u32,
        inv_index: u8,
    },
    /// s2c 0x111: the whole Records of Eminence log, in slot order.
    RoeActiveLogReceived {
        log: kuluu_snapshot::RoeActiveLog,
    },
    /// Raw s2c 0x113 (page 1) or 0x118 (page 2) CURRENCIES body.
    CurrenciesUpdated {
        page: u8,
        body: Vec<u8>,
    },
    EntityUpserted {
        entity: Entity,

        #[serde(default = "default_true")]
        pos_present: bool,
    },
    EntityRemoved {
        id: u32,
    },

    /// 0x068 PetSync is sent to the pet's owner only, so every one we receive
    /// describes our own pet: `Some` is the up variant carrying the pet's
    /// targid, `None` the despawn shape. The server redirects PET-flagged
    /// actions at this pet (vendor/server/src/map/ai/helpers/targetfind.cpp
    /// CTargetFind::getValidTarget TARGET_PET).
    OwnPetSynced {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        targid: Option<u16>,
    },

    /// 0x067 names the master of a pet or charmed monster; `None` when the
    /// master index is zero.
    EntityMasterSet {
        act_index: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        master_act_index: Option<u16>,
    },

    /// Replaces the pet association reported by one visible player.
    EntityPetSet {
        owner_act_index: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pet_act_index: Option<u16>,
    },

    NameExtractionMiss {
        miss: NameExtractionMiss,
    },

    /// Partial field patch: resolved by wire id first (the common case — the
    /// patcher knows the wire id), falling back to an `act_index` scan when
    /// only one was given.
    EntityPatched {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        act_index: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<EntityKind>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hp_pct: Option<u8>,
        /// Self allegiance out of 0x037 `Flags2.BallistaFlg`
        /// (vendor/server/src/map/packets/char_status.cpp) — the only channel
        /// for self (the server skips its own 0x0D,
        /// research/XiPackets/world/server/0x000D).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        allegiance: Option<u8>,
        /// Self New Adventurer marker out of 0x037 `Flags3.NewCharacterFlag`,
        /// the self counterpart of 0x0D's flag.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        new_character: Option<bool>,
        /// Self mentor marker out of 0x037, the self counterpart of 0x0D's flag.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mentor: Option<bool>,
        /// Self anonymous flag out of 0x037, the self counterpart of 0x0D's
        /// flag.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        anonymous: Option<bool>,
        /// Self away flag out of 0x037; it selects the away mark on the
        /// player's own nameplate.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        away: Option<bool>,
    },
    ChatLine {
        line: ChatLine,
    },
    EventStart {
        event_id: u32,
    },

    EventDialog {
        dialog: DialogState,
    },

    /// The running event's displayed frame is down again without the session
    /// ending: dismissal parked on a timed hold, or a pending tag awaits its
    /// ack. Retail clears CliEventMessOpenFlag when the player answers, so the
    /// box hides until the next [`AgentEvent::EventDialog`] reopens it —
    /// otherwise the dismissed line (and its advance hint) lingers over camera
    /// moves and holds.
    DialogDismissed,

    /// An event session opened. Distinct from [`AgentEvent::EventStart`],
    /// which also fires for client-local menus that run no script.
    CutsceneStarted {
        event_id: u32,
    },

    /// One staging cue the running event script emitted.
    CutsceneCue {
        cue: CutsceneCue,
    },

    /// The event session closed and everything scoped to it reverts. Sent on
    /// every exit — script end, cancel, watchdog release, zone change,
    /// disconnect — because an event body routinely locks the camera and never
    /// unlocks it (retail's teardown is the zone change).
    CutsceneEnded,
    EventActorPlaced {
        id: u32,
        position: Vec3,
        heading: u8,
    },

    /// An event script set an NPC's model id (0xB6 case 0). The model stays until
    /// the server sends a look for the entity again.
    EventActorModel {
        id: u32,
        modelid: u16,
    },

    /// An event script gave an actor a whole PC look (0xB6 cases 0x0B and
    /// 0x16). It holds until the event ends or the zone changes.
    EventActorLook {
        actor: CutsceneActor,
        look: ffxi_proto::decode::LookData,
    },

    /// An event script set an actor's model scale percent (0xB6 cases 0x0F
    /// and 0x17), with the lifetime of [`AgentEvent::EventActorLook`].
    EventActorScale {
        actor: CutsceneActor,
        percent: u16,
    },

    ShopUpdated {
        shop: ShopState,
    },

    /// The shop window went away. There is no close-shop packet — c2s 0x082
    /// SHOP_REQ is deprecated and GM-only (research/XiPackets client 0x0082) —
    /// so every close is a client decision: cancel, walking out of the vendor's
    /// range, or a zone change.
    ShopClosed,

    /// Server appraisal answer to a SHOP_SELL_REQ (s2c 0x03D): `price` is per unit.
    /// `count` is the quantity the request asked for — LSB leaves the packet's
    /// `Count` at 0 (vendor/server/src/map/packets/s2c/0x03d_shop_sell.cpp sets
    /// only Price/PropertyItemIndex/Type), so the session substitutes the
    /// quantity it sent. The appraisal reaches `shop.pending_sale` on the
    /// `ShopUpdated` that follows this event, and the shop window puts the
    /// price on the item's row; retail shows the quote there, not in the chat
    /// log, so `apply_event` records no state change for it.
    ShopSellAppraisal {
        price: u32,
        item_index: u8,
        count: u32,
        #[serde(default)]
        item_no: u16,
    },

    StatusIconsUpdated {
        icons: Vec<u16>,
        #[serde(default)]
        expiries: Vec<u32>,
    },

    AbilityRecastsUpdated {
        recasts: Vec<(u16, u32)>,
    },

    JobInfoUpdated {
        info: JobInfoState,
    },

    MogHouse2fUnlockUpdated {
        unlocked: bool,
    },
    /// The self CharSync said whether the Mog House is another character's.
    MogHouseGuestUpdated {
        guest: bool,
    },
    StorageAccessUpdated {
        facts: kuluu_snapshot::StorageAccessFacts,
    },

    /// A treasure-pool slot was filled or its lot state changed (s2c 0x0D2, and
    /// the non-final 0x0D3 verdicts).
    TreasurePoolUpdated {
        slot: Box<TreasurePoolSlot>,
    },
    /// A pool slot emptied: won, lost, or expired (s2c 0x0D3).
    TreasurePoolCleared {
        slot: u8,
    },

    WeatherUpdated {
        weather_number: u16,
        /// s2c 0x057 WeatherOffsetTime: the fade to this weather, in Vana'diel minutes.
        /// Zero at zone-in, where the weather shows at once.
        transition_minutes: u16,
    },

    /// s2c 0x039 with no actor named: start the zone Scheduler routine `key`
    /// from the current zone DAT. The actor-bound form is `ActorRoutineStart`.
    ZoneRoutineStart {
        key: [u8; 4],
        zone_id: u16,
    },

    /// Start Scheduler routine `key` on actor `caster_id`, aimed at `target_id`.
    /// From s2c 0x038 (`zone_dat` false) the renderer resolves `key` from the caster's
    /// own routines, then the global DAT. From s2c 0x039 with actors (`zone_dat` true)
    /// it resolves `key` from the zone DAT of `zone_id` alone.
    ActorRoutineStart {
        caster_id: u32,
        target_id: u32,
        key: [u8; 4],
        zone_id: u16,
        zone_dat: bool,
    },

    /// s2c 0x03A: play the cast animation effect file chosen by `kind` and `file_num` on
    /// `caster_id`, aimed at `target_id`.
    MagicRoutineStart {
        caster_id: u32,
        target_id: u32,
        kind: u8,
        file_num: u16,
    },

    /// s2c 0x077 with bit 0 set: these ids replace the visibility list.
    VisibilityListReplaced {
        ids: Vec<u32>,
    },

    VanaTimeSynced {
        game_time: u32,
    },

    LogoutCountdown {
        seconds_remaining: u16,

        shutdown: bool,
    },
    /// Stand-up cancels leavegame server-side (`MakeEntityStandUp` drops the
    /// HEALING effect, `healing.onEffectLose` removes LEAVEGAME) without any
    /// 0x053 cancel packet (vendor/server/src/map/packets/s2c/0x053_systemmes.cpp)
    /// — the client sees it as its own CHAR_PC status flipping off HEALING
    /// and clears the countdown here.
    LogoutCountdownCancelled,
    EventEnded,

    ActionStarted {
        actor_id: u32,
        action_id: u32,
        action_kind: u8,
        target_id: Option<u32>,
        result: Option<ffxi_proto::melee::MeleeResult>,
        animation: Option<u16>,
        /// First result's outcome bits, read for every category; absent when the body carries
        /// no result block.
        outcome: Option<ffxi_proto::melee::ResultOutcome>,
        /// Complete received first-result value, independent from animation and outcome.
        first_value: Option<u32>,
    },

    /// The self player began casting a spell (optimistic, on send). Drives the
    /// Enhanced cast bar. Only emitted for spells with a non-zero cast time.
    SelfCastStarted {
        name: String,
        total_ms: u32,
    },

    /// Per-tick cast-bar progress while a spell is in flight.
    SelfCastProgress {
        elapsed_ms: u32,
    },

    /// The self cast resolved (`interrupted` = false) or was interrupted
    /// (moved/paralyzed/rejected). Clears the cast bar.
    SelfCastEnded {
        interrupted: bool,
    },

    /// s2c 0x05A MOTIONMES: an entity performed an emote. `emote_id` is the
    /// wire MesNum (job emotes arrive rebased to 74..=95), `mode` the EmoteMode
    /// byte, `target_id` 0 when untargeted.
    EntityEmoted {
        actor_id: u32,
        actor_index: u16,
        target_id: u32,
        target_index: u16,
        emote_id: u16,
        param: u16,
        mode: u8,
    },

    /// s2c 0x11A EMOTE_LIST: job-emote/chair unlock bitfields.
    EmoteListUpdated {
        job_bits: u32,
        chair_bits: u16,
    },
    KeyRotated {
        previous_status: BlowfishStatus,
    },
    Disconnected {
        reason: String,
    },
    Error {
        message: String,
    },
    Diagnostics {
        diagnostics: Diagnostics,
    },

    NetStats {
        stats: NetStats,
    },

    PartyMemberUpdated {
        member: PartyMember,
    },

    /// GROUP_TBL (s2c 0x0C8, vendor/server/src/map/packets/s2c/0x0c8_group_tbl.cpp)
    /// arrived: the server is sending a fresh party definition. Clear the party
    /// list and seed it with the skeleton entries from the table; the full
    /// stats follow in GROUP_LIST (0x0DD,
    /// vendor/server/src/map/packets/s2c/0x0dd_group_list.cpp) packets.
    PartyTableReset {
        members: Vec<ffxi_proto::decode::GroupTblEntry>,
    },

    /// A Member List request left the client. Rows of an earlier request no
    /// longer apply.
    PartyMemberListRequested,

    /// s2c 0x0E1: the server-side party id, zero when not in a party. A
    /// nonzero id starts the search-server party-list query.
    PartyGroupId {
        group_id: u32,
    },

    /// The search server answered the party-list query for `group_id`.
    PartyMemberListResults {
        group_id: u32,
        members: Vec<ffxi_proto::search::SearchPlayer>,
    },

    /// The party-list query for `group_id` failed (unreachable, timeout,
    /// malformed reply). Detail goes to tracing only.
    PartyMemberListUnavailable {
        group_id: u32,
    },

    /// A Link List query for `shell_id` left the client. Rows of an earlier
    /// query no longer apply.
    LinkshellRosterRequested {
        shell_id: u32,
        request: u64,
    },

    /// The search server answered the Link List query `request`.
    LinkshellRosterResults {
        shell_id: u32,
        request: u64,
        members: Vec<ffxi_proto::search::SearchPlayer>,
    },

    /// The Link List query `request` failed. Detail goes to tracing only.
    LinkshellRosterUnavailable {
        shell_id: u32,
        request: u64,
    },

    /// The zone-in packet's set of visited zones (`ffxi_proto::decode::VisitedZones`).
    ZonesVisitedReceived {
        bits: Vec<u8>,
    },

    /// A player search left the client. Rows of an earlier query no longer apply.
    PlayerSearchRequested {
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
    },

    /// The search server answered player search `revision`.
    PlayerSearchResults {
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
        total: u16,
        players: Vec<ffxi_proto::search::SearchPlayer>,
    },

    /// Player search `revision` failed or had no encodable request. Detail
    /// goes to tracing only.
    PlayerSearchUnavailable {
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
    },

    LowHp {
        pct: u8,
    },

    PartyMemberLowHp {
        id: u32,
        pct: u8,
    },

    EngagedBy {
        entity_id: u32,
    },

    /// s2c 0x058 ASSIST: the server retargeted us. `target_id` is the wire
    /// `AssistNo`; `None` is LSB's zeroed `AssistNo`
    /// (vendor/server/src/map/packets/s2c/0x058_assist.cpp GP_SERV_COMMAND_ASSIST::GP_SERV_COMMAND_ASSIST), i.e. the
    /// target went away rather than moved.
    TargetChanged {
        target_id: Option<u32>,
    },

    ForcedMove {
        mode: u8,
        target: Position,

        duration_ms: u32,
    },

    /// The local player crossed a zone line's trigger. The client holds the
    /// player and fades out while the 0x05E request waits; the zone change or
    /// a [`AgentEvent::ZoneLineRefused`] ends the hold.
    ZoneLineEntered {
        line_id: u32,
    },

    /// The server refused a zone-line request: s2c 0x053 message 0-4 ("You
    /// could not enter the next area."), sent with a 0x065 position reset.
    ZoneLineRefused,

    SetFps {
        max: u32,
    },

    TellReceived {
        from: String,
        text: String,
    },

    Reconnected {
        downtime_ms: u64,
    },

    SceneSummary {
        text: String,
    },

    InventoryUpdated {
        container: u8,
        update: InventoryUpdate,
    },

    InventoryReady,

    DeliveryBoxUpdated {
        box_no: DeliveryBoxNo,
        update: DeliveryBoxUpdate,
    },

    EquipUpdated {
        slot: u8,
        container: u8,
        container_index: u8,
    },

    EquipCleared,

    /// Self's appearance from s2c 0x051 GRAP_LIST — the only push channel for
    /// it, since LSB never broadcasts a 0x00D CHAR_PC about a player to that
    /// player (vendor/server/src/map/zone_entities.cpp
    /// `CZoneEntities::UpdateEntityPacket`).
    SelfLookUpdated {
        look: ffxi_proto::decode::LookData,
    },

    /// A complete dedicated Mount bitmap receipt, without activation or metadata policy.
    MountsKnownUpdated {
        ids: Vec<u8>,
    },

    SpellsKnownUpdated {
        ids: Vec<u16>,
    },

    CommandDataUpdated {
        weapon_skills: Vec<u16>,
        job_abilities: Vec<u16>,
        pet_abilities: Vec<u16>,
        #[serde(default)]
        traits: Option<Vec<u16>>,
    },

    KeyItemsUpdated {
        table_index: u16,
        ids: Vec<u16>,
        #[serde(default)]
        seen_ids: Vec<u16>,
    },

    ReactorGoalChanged {
        goal: ReactorGoalSnapshot,
    },

    HumanInControl {
        reason: String,
    },

    HumanReleased,

    MusicChanged {
        slot: u8,
        track_id: u16,
    },

    DeathTimerUpdated {
        seconds_until_homepoint: Option<u32>,
    },

    /// s2c 0x0F9 `GP_SERV_COMMAND_RES`
    /// (vendor/server/src/map/packets/s2c/0x0f9_res.cpp): `None` restores the
    /// default home-point-only menu; `Some` offers Raise/Reraise or Tractor.
    DeathMenuUpdated {
        offer: Option<ffxi_proto::decode::DeathMenuOffer>,
    },

    MusicVolumeChanged {
        slot: u8,
        volume: u8,
    },

    /// Open a zone map. Older events and zone-only openers omit the submap.
    MapOpen {
        map_id: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        submap: Option<i16>,
        tutorial: bool,
    },

    /// Place a named event marker. Older recordings omit the authored slot.
    MapMarkerPlaced {
        map_id: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slot: Option<u16>,
        x_milli: i32,
        y_milli: i32,
        label: String,
    },

    /// Event script 0x8A CLOSE_MAP (research/XiEvents/OpCodes/0x008A.md):
    /// close the Map screen.
    MapClosed,

    LevelUp {
        player_id: u32,
    },

    SkillLevelUp {
        skill_id: u16,
        level: u32,
    },

    /// s2c 0x029 with a MsgBasic that
    /// vendor/server/src/map/ai/controllers/player_controller.cpp
    /// CPlayerController::Engage (or entities/char_entity.cpp
    /// CCharEntity::applyTargetRestrictions under it) answers a 0x01A Attack
    /// with instead of the 0x058 accept. Emitted only for our own casts.
    EngageRefused {
        message_num: u16,
    },

    /// Every target result of one s2c 0x028 that carried a knockback level on
    /// a hit (vendor/server/src/map/packets/s2c/0x028_battle2.cpp
    /// GP_SERV_COMMAND_BATTLE2::pack, the 3 knockback bits per result). The
    /// server moves nobody for it; the client shoves the victim when the
    /// skill routine's knockback stage fires.
    Knockbacks {
        actor_id: u32,
        hits: Vec<KnockbackHit>,
    },

    /// The first target's first result of one s2c 0x028 carried a non-zero add-effect kind.
    AdditionalEffect(AdditionalEffect),

    /// The results of one s2c 0x028 shown as floating text over their targets.
    CombatPopups {
        actor_id: u32,
        action_kind: u8,
        results: Vec<kuluu_snapshot::CombatPopupResult>,
    },

    /// Self has cast a line: the server set FISHING_START with this hook delay (frames).
    /// Decoded from 0x037 GP_SERV_SERVERSTATUS.
    FishingCast {
        hook_delay: u8,
    },

    /// A fish bit; the mini-game can begin. Decoded from 0x115 GP_SERV_COMMAND_FISH.
    FishHooked {
        params: FishParams,
    },

    /// The hooked-fish size, from the 0x036 TALKNUM the server pushes just
    /// ahead of 0x115. Only the mini-game bar's label depends on it.
    FishHookedSize {
        size: FishSize,
    },

    /// Raw self animation phase straight from the 0x037 byte (machine input for the
    /// resolution/release handshake). Distinct from `FishingPhaseChanged`, which is the
    /// reactor machine's published view.
    FishingServerPhase {
        phase: Option<u8>,
    },

    /// Immutable projection from the serial transport recast owner.
    SpellRecastsUpdated {
        update: kuluu_snapshot::SpellRecastUpdate,
    },
    /// Complete CHAR_STATUS effect slots with their received actor identity.
    SelfStatusEffectsReceived {
        char_id: u32,
        effects: [Option<u16>; 32],
    },
    /// Genuine LOGIN word with its received actor identity.
    SelfLoginFormReceived {
        char_id: u32,
        form_word: u16,
    },
    /// CLISTATUS has no actor ID; char_id is the host-bound recipient identity.
    SelfCliStatusMainJobReceived {
        char_id: u32,
        main_job: u8,
    },
    /// Complete CLISTATUS tuple with its host-bound recipient, since this source has no wire actor ID.
    SelfCliStatusJobsReceived {
        char_id: u32,
        jobs: kuluu_snapshot::CliStatusJobContext,
    },
    /// Complete ABIL_RECAST source with its host-bound recipient, independent from timer values.
    SelfAbilityRecastsReceived {
        char_id: u32,
    },
    /// Complete subtype-five words with their host-bound recipient, without inferred gameplay meaning.
    SelfJobSupplementReceived {
        char_id: u32,
        operands: [u16; 24],
    },
    /// The whole 0x037 animation byte for self (`ANIMATION_*` in
    /// vendor/server/data/enums/animation.yaml). The server owns this — it
    /// starts and ends resting on its own (damage, status effects) — so the
    /// renderer reconciles its optimistic local stance against it.
    SelfServerStatus {
        status: u8,
        /// 0x037's `mount_id` — which mount, not whether one is being ridden.
        /// It rides this event because both fall out of the same packet and the
        /// pair is only meaningful read together.
        mount_id: u8,
    },

    /// A cutscene's 0x7E mount cue armed the local player's mount on the
    /// client. Unlike [`AgentEvent::SelfServerStatus`], this write is not a
    /// server byte: the cue runs in the event VM and the server only learns of
    /// the mount when its own script adds the MOUNTED effect at event finish
    /// (vendor/server/scripts/effects/mounted.lua). Until that re-assertion
    /// lands as a mounted 0x037 byte, non-mounted 0x037 bytes are stale and
    /// must not clear the cue's write — see `SessionState::cs_mount_armed`.
    CsMountArmed {
        status: u8,
        mount_id: u8,
    },

    /// The reactor fishing machine's view phase (0..=6, see `ffxi_actor`'s `fishing_clip`),
    /// or `None` once fishing ends. This is what drives the self pose / HUD visibility.
    FishingPhaseChanged {
        phase: Option<u8>,
    },

    /// Mini-game HUD progress published by the reactor's fishing machine each tick.
    FishingProgress {
        fish_hp: u16,
        arrow: Option<FishingArrow>,
    },

    /// The server released the fishing lock (0x052 EVENTUCOFF mode Fishing): a rejected
    /// cast (no rod/bait/spot) or the end of fishing. Machine input that aborts to idle.
    FishingEnded,

    /// One s2c 0x0C9 EQUIP_INSPECT EQUIPMENT batch (OptionFlag 0x03): up to 8
    /// `(slot, item_no)` pairs of the checked PC's gear; slot ids follow
    /// SAVE_EQUIP_KIND (0 = Main .. 15 = Back).
    CheckEquipReceived {
        target_id: u32,
        act_index: u16,
        items: Vec<(u8, u16)>,
    },

    ChatFilterWordsReceived {
        words: [u32; 2],
    },

    /// s2c 0x0C9 EQUIP_INSPECT GENERAL (OptionFlag 0x01): the checked PC's jobs
    /// and levels (zeroed while the target is /anon) plus their linkshell.
    CheckGeneralReceived {
        target_id: u32,
        act_index: u16,
        main_job: u8,
        sub_job: u8,
        main_job_lv: u8,
        sub_job_lv: u8,
        master_lv: u8,
        /// Already unpacked from the 6-bit `sComLinkName`; empty = no pearl.
        linkshell: String,
        #[serde(default)]
        linkshell_icon: Option<kuluu_snapshot::CheckLinkshellIcon>,
    },

    /// s2c 0x0CA INSPECT_MESSAGE: the checked PC's name and bazaar message.
    CheckMessageReceived {
        name: String,
        message: String,
    },

    /// Outbound /check dispatched: drop the previous target's accumulated result.
    CheckCleared,

    /// s2c 0x105 BAZAAR_LIST: one priced row of the browsed bazaar, merged by
    /// `index`. A row that is no longer for sale (price or quantity zero)
    /// removes it.
    BazaarItemReceived {
        index: u8,
        item_no: u16,
        quantity: u32,
        price: u32,
        tax_rate: u16,
    },

    /// Our c2s 0x105 was dispatched: start a fresh (empty) bazaar view for the
    /// seller so the rows have somewhere to land.
    BazaarOpened {
        seller_id: u32,
        seller_index: u16,
        seller_name: String,
    },

    /// s2c 0x107, or our own exit: the browsed bazaar is gone.
    BazaarClosed,

    /// s2c 0x106: result of our purchase attempt.
    BazaarBuyResult {
        ok: bool,
    },

    /// s2c 0x109: another customer bought `quantity` of row `index` while we
    /// browse; a refreshed 0x105 row follows.
    BazaarSoldToOther {
        buyer: String,
        index: u8,
        quantity: u32,
    },

    /// s2c 0x0F6 ListStart: a fresh wide-scan list is about to arrive — clear the
    /// accumulator and mark it building.
    WidescanListStart,

    /// s2c 0x0F4: one wide-scan entry, appended while the list is building.
    WidescanEntryReceived {
        entry: WidescanEntry,
    },

    /// s2c 0x0F6 ListEnd: the wide-scan list is complete.
    WidescanListEnd,

    /// s2c 0x0F5: the tracked entity moved (`Some`) or was lost/`State == Lose`
    /// (`None`, which clears the tracked marker).
    WidescanTrackUpdated {
        tracked: Option<WidescanPos>,
    },

    /// The player stopped tracking (c2s 0x0F6). Clears the tracked marker and
    /// ignores s2c 0x0F5 positions until the next Track request.
    WidescanTrackStopped,

    /// The player asked to track an entity (c2s 0x0F5); 0x0F5 positions apply again.
    WidescanTrackRequested,

    /// s2c 0x04C Open: the AH counter menu opened (lua_baseentity sendMenu).
    AuctionMenuOpened,

    /// An AH op with a spinner was dispatched; cleared by its result event.
    AuctionOpStarted {
        op: AuctionBusy,
    },

    /// Search-server TCP_AH_REQUEST answered (all pages merged).
    AuctionBrowseResults {
        category: u8,
        total: u16,
        listings: Vec<AhListingView>,
    },

    /// Search-server TCP_AH_HISTORY_SINGLE/_STACK answered.
    AuctionHistoryResults {
        history: AhHistoryView,
    },

    /// A price-history lookup was dispatched; the previous item's rows are stale.
    AuctionHistoryPending,

    /// The price-history lookup failed (unreachable, timeout, bad frame).
    AuctionHistoryUnavailable,

    /// A browse round-trip failed (unreachable, timeout, bad frame). Detail is traced, not shown.
    AuctionSearchFailed,

    /// s2c AskCommit: the listing-fee quote (`quote: None` on rejection, with
    /// the LSB message code in `result` — 197 from auctionutils SellingItems).
    AuctionSellQuote {
        quote: Option<AhFeeQuote>,
        result: u8,
    },

    /// A new AskCommit left for the server, so any earlier quote is obsolete
    /// even when it names the same listing (kuluu-next-ed7).
    AuctionSellRequested,

    /// s2c LotIn: `ok` on Result 1 ("Merchandise put up on auction"), else the
    /// raw LSB message code in `result`.
    AuctionSellResult {
        ok: bool,
        result: u8,
    },

    /// s2c Bid echo. `ok` on Result 1; 0xC5 = outbid/none cheap enough ("You
    /// were unable to buy the X for N gil."), 0xE5 = no space / Rare dupe
    /// (auctionutils PurchasingItems). `quantity` echoes ItemStacks: the stack
    /// size for a stack bid, 1 for a single.
    AuctionBidResult {
        ok: bool,
        item_no: u16,
        price: u32,
        quantity: u32,
        result: u8,
    },

    /// s2c Info ack: Result 1 restarts the 7-slot sales-status stream
    /// (auctionutils OpenListOfSales clears its history first); 246 = throttled.
    AuctionSalesStatusReset {
        result: u8,
    },

    /// One sales-status slot (s2c 0x0C/LotCheck row); `sale: None` empties it.
    AuctionSalesSlot {
        slot: u8,
        sale: Option<AhSaleStatus>,
    },

    /// s2c LotCancel verdict: Result 0 = returned to inventory, 0xE5 = failed
    /// (inventory full; the slot keeps its row).
    AuctionCancelResult {
        slot: u8,
        ok: bool,
        result: u8,
    },
    /// Update held-frame policy without reopening the dialog or repeating its speech.
    EventCancelPolicyChanged {
        event_id: u32,
        npc_id: u32,
        act_index: u16,
        event_para: u16,
        cancel_armed: bool,
    },
    ConquestUpdated {
        data: kuluu_snapshot::ConquestData,
    },
    /// The crafter's synthesis result (s2c 0x06F).
    SynthesisResultReceived {
        result: u8,
        grade: i8,
        count: u8,
        item_no: u16,
        crystal: u16,
        materials: [u16; 8],
    },
}

pub const GROUND_CORRECTION_XY_EPSILON_YALMS: f32 = 0.05;

pub fn ground_correction_matches(
    expected_x: f32,
    expected_y: f32,
    actual_x: f32,
    actual_y: f32,
) -> bool {
    let dx = expected_x - actual_x;
    let dy = expected_y - actual_y;
    dx * dx + dy * dy <= GROUND_CORRECTION_XY_EPSILON_YALMS * GROUND_CORRECTION_XY_EPSILON_YALMS
}

pub fn apply_ground_height_correction(
    position: &mut Position,
    expected_x: f32,
    expected_y: f32,
    corrected_z: f32,
) -> bool {
    if !ground_correction_matches(expected_x, expected_y, position.pos.x, position.pos.y) {
        return false;
    }
    position.pos.z = corrected_z;
    true
}

/// c2s 0x033 `GP_CLI_COMMAND_TRADE_RES_KIND`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TradeResponse {
    /// Accept a pending request.
    Start,
    Cancel,
    /// OK on the open offer.
    Make,
}

impl TradeResponse {
    pub fn kind(self) -> u32 {
        match self {
            TradeResponse::Start => 0,
            TradeResponse::Cancel => 1,
            TradeResponse::Make => 2,
        }
    }
}

/// Fold one s2c 0x022 into the trade state.
fn apply_trade_result(trade: &mut kuluu_snapshot::PlayerTrade, id: u32, act_index: u16, kind: u32) {
    use kuluu_snapshot::{PlayerTrade, TradeClose, TradeParty};
    let party = TradeParty { id, act_index };
    let close = match kind {
        0 => {
            *trade = PlayerTrade {
                partner: Some(party),
                slot_seq: trade.slot_seq,
                last_close: trade.last_close,
                close_seq: trade.close_seq,
                ..Default::default()
            };
            return;
        }
        2 => {
            if trade.partner.map(|p| p.id) == Some(id) {
                trade.their_lock = true;
            }
            return;
        }
        // MakeCancell: LSB never sends it.
        3 => return,
        9 => TradeClose::Completed,
        _ => TradeClose::Cancelled,
    };
    *trade = PlayerTrade {
        slot_seq: trade.slot_seq,
        last_close: Some((party, close)),
        close_seq: trade.close_seq.wrapping_add(1),
        ..Default::default()
    };
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum AgentCommand {
    SetCursorTarget {
        zone_id: u16,
        target_index: u16,
    },

    Move {
        x: f32,
        y: f32,
        z: f32,
        heading: u8,
    },

    StopMove,

    /// Client-side height repair for the under-every-floor wedge (kuluu-mo4q).
    /// The identity and horizontal coordinates identify the position whose
    /// height was diagnosed; the session applies `z` only while they still
    /// match.
    GroundCorrection {
        #[serde(default)]
        zone_id: u16,
        #[serde(default)]
        self_id: u32,
        x: f32,
        y: f32,
        z: f32,
        heading: u8,
    },

    /// Free-text answer to a client-local text-entry dialog frame (currently
    /// only the delivery-box recipient prompt). Ignored when no text entry is
    /// pending.
    TextInput {
        text: String,
    },

    RequestZoneChange {
        line_id: u32,
    },

    MogHouseExit {
        kind: MogHouseExit,
    },

    /// c2s 0x100 MYROOM_JOB; `None` → 0 = keep current. LSB acts only on
    /// indices > 0, so there is deliberately no remove-subjob form
    /// (vendor/server/src/map/packets/c2s/0x100_myroom_job.cpp).
    ChangeJob {
        main_job: Option<u8>,
        sub_job: Option<u8>,
    },

    /// Client-local open of the same menu s2c 0x02E OPENMOGMENU triggers
    /// (vendor/server/src/map/packets/s2c/0x02e_openmogmenu.h).
    OpenMogMenu,

    /// Cast lots on a treasure-pool slot — c2s 0x041 TROPHY_ENTRY. The server
    /// rolls the value. `inventory_slot` is the main-bag slot the caller chose
    /// for the item: the original picks the first empty slot from 1 and sends
    /// no request when the bag is full (docs/feature-census-treasure.json).
    TreasureLot {
        slot: u8,
        inventory_slot: u8,
    },

    /// Pass on a treasure-pool slot — c2s 0x042 TROPHY_ABSENCE.
    TreasurePass {
        slot: u8,
    },

    /// Mark key items seen — c2s 0x064 GP_CLI_COMMAND_SCENARIOITEM with the
    /// table's full updated LookItemFlag bitset
    /// (vendor/server/src/map/packets/c2s/0x064_scenarioitem.cpp ORs each set bit).
    MarkKeyItemsSeen {
        table_index: u16,
        ids: Vec<u16>,
    },

    /// c2s 0x0F1 GP_CLI_COMMAND_BUFFCANCEL — click a status effect off by its
    /// icon id. The server deletes every effect with that icon
    /// (DelStatusEffectsByIcon) and does NOT re-check cancelability, so the
    /// caller must gate on `ffxi_vocab::status_effects::is_cancelable`
    /// (vendor/server/src/map/packets/c2s/0x0f1_buffcancel.cpp).
    CancelBuff {
        icon: u16,
    },

    /// c2s 0x0F2 GP_CLI_COMMAND_SUBMAPCHANGE — report a client-side sub-area
    /// latch change (the geometry-driven boundary crossing lives in
    /// `ffxi-dat`/`kuluu-render`; this is only the wire report). Sent with
    /// State = General (`ffxi_proto::map::submap::state::GENERAL`); Event
    /// requires an active server event and is not used here.
    /// `sub_area` is the LSB `SubMapNumber`/`PChar->loc.boundary` value —
    /// pass `ffxi_proto::map::submap::NO_SUB_AREA` (0) for "no sub-area",
    /// matching retail's clamp of a negative boundary.
    ReportSubArea {
        sub_area: u16,
    },

    /// The renderer finished (or could not start) the 0x2C SCHEDULOR routine
    /// (research/XiEvents/OpCodes/0x002C.md) this `(actor, key)` named:
    /// releases the event VM's pending hold on it.
    /// Carries the wire actor the cue named, so the session matches the same
    /// value it resolved the cue with.
    CutsceneMotionDone {
        actor: CutsceneActor,
        key: ffxi_event::FourCc,
    },

    EndEvent,

    /// The viewer finished streaming the zone it just entered. A player-driven session holds the
    /// zone-in event of a 0x00A LOGIN until this arrives, so the cutscene starts when the
    /// reference's does: after the load, not under it. A session without a viewer never waits.
    ZoneArrivalReady,

    /// One step back out of a client-local menu tree (the Mog House Moogle and
    /// exit-door menus): pop a level, or end the interaction at the root.
    /// Retail backs out one level per Esc and closes only from the root
    /// (.agents/skills/retail-observe/references/2026-07-17-moghouse-menu.md).
    /// A server-driven event has no levels, so this ends it exactly as
    /// [`AgentCommand::EndEvent`] does.
    EndEventBack,

    EndEventChoice {
        event_id: u32,
        act_index: u16,
        event_num: u16,
        choice: u32,
    },

    /// Answer a server customMenu (GMPROMPT/`_CUSTOM_MENU`). `option = Some(label)`
    /// picks that row; `None` cancels. The session builds the `_CUSTOM_MENU` tell
    /// the server's HandleCustomMenu parser expects (vendor/server/src/map/packets/
    /// c2s/0x0b6_chat_name.cpp, luautils.cpp HandleCustomMenu).
    CustomMenuRespond {
        title: String,
        option: Option<String>,
    },

    Disconnect,

    ReqLogout {
        kind: ReqLogoutKind,
    },

    Snapshot,

    /// Refresh the authoritative local character stats and related status blocks.
    RequestCharacterStatus,

    /// Set one automaton slot (0 head, 1 frame, 2..13 attachments) to `value`, or clear it
    /// with zero. `previous`, `sub` and `opaque_prefix` come from the receipt being edited.
    EditAutomatonSet {
        slot: u8,
        value: u8,
        previous: u8,
        sub: bool,
        opaque_prefix: [u8; 2],
    },

    /// Edit the Blue Magic set. `selected`, `table` and `opaque_prefix` come from the
    /// received selection record being edited; `slot` and `command` follow
    /// `ExtendedJob::slot_edit`. A `slot` of `None` removes every set spell.
    EditBlueMagicSet {
        table: u8,
        opaque_prefix: [u8; 2],
        selected: [u8; 20],
        slot: Option<u8>,
        command: u8,
    },

    /// Send a Monstrosity customization request (c2s 0x102, job 23). The edit carries the
    /// current species and tier from the received record plus the changed fields.
    EditMonstrosity {
        edit: ffxi_proto::monstrosity::MonstrosityEdit,
    },

    /// Focus-less GUI driving (kuluu-0pof): hold a simulated movement input
    /// (`forward`/`strafe` in {-1,0,1}) for `duration_ms`, fed through the same
    /// `input.rs` path as WASD. Intercepted by the socket decoder, never
    /// forwarded to the session.
    DebugDrive {
        forward: i32,
        strafe: i32,
        duration_ms: u64,
    },

    /// Focus-less GUI driving (kuluu-0pof): trigger the `/debug heights` grounding
    /// dump; the numbers are logged (`target: "debug_heights"`) so they are
    /// readable without a screenshot. Intercepted by the socket decoder.
    DebugHeights,

    /// Capture the rendered frame to `path` (default `screenshot-<n>.png`).
    /// Reads back the render target on the GPU, so it works with the window
    /// occluded or unfocused and never disturbs whatever the human is doing.
    /// Intercepted by the socket decoder.
    Screenshot {
        #[serde(default)]
        path: Option<String>,
    },

    /// Report the live particle generators with their element counts, as one
    /// `{"type":"particle_census",...}` line. `id` keeps only generators whose
    /// four-char id or directory equals it, for example `wata` or `wta4`.
    /// Read-only harness query. Intercepted by the socket decoder and answered
    /// by the window host (`crate::debug_control::ParticleCensusReply`).
    ParticleCensus {
        #[serde(default)]
        id: Option<String>,
    },

    /// Record or read the per-actor motion playback trace, as one
    /// `{"type":"motion_trace",...}` line. `start` clears the buffer and records
    /// one sample per frame for the server ids in `ids`, or every actor.
    /// `read` drains the buffer unless `keep`. `clock` returns only the host
    /// clock. Read-only harness query, intercepted by the socket decoder
    /// (`crate::motion_trace::MotionTraceReply`).
    MotionTrace {
        op: crate::motion_trace::MotionTraceOp,
        #[serde(default)]
        ids: Option<Vec<u32>>,
        #[serde(default)]
        capacity: Option<usize>,
        #[serde(default)]
        keep: bool,
    },

    /// Queue hex-encoded server-to-client map subpackets, headers included,
    /// for the next received datagram. Verification only: the session rejects
    /// it unless `KULUU_INBOUND_INJECTION=1` (see [`crate::inbound_injection`]).
    InjectInbound {
        hex: String,
    },

    Chat {
        kind: u8,
        text: String,
    },

    Tell {
        to: String,
        text: String,
    },

    Action {
        target_id: u32,
        target_index: u16,
        kind: ActionKind,
    },

    /// c2s 0x05D MOTION: perform a canned emote. `target_id`/`target_index`
    /// `None` = untargeted (wire UniqueNo/ActIndex 0, per
    /// research/XiPackets/world/client/0x005D). `mode` is the EmoteMode byte
    /// (`ffxi_proto::map::emote::mode`), `param` the emote extra (bell note,
    /// job id + 0x1E, dance variant…).
    Emote {
        emote_id: u8,
        mode: u8,
        param: u16,
        target_id: Option<u32>,
        target_index: Option<u16>,
    },

    /// c2s 0x119 EMOTE_LIST: header-only request for the job-emote/chair
    /// unlock bitfields (answered by s2c 0x11A).
    RequestEmoteList,

    /// c2s 0x0A2: roll the `/random` dice. The server answers every player in
    /// range with message 88.
    RollDice,

    ReturnToHomePoint,

    SetFps {
        max: u32,
    },

    Follow {
        target_id: u32,
        distance: f32,
    },

    Engage {
        target_id: u32,
    },

    /// Client lock-on (target lock) state. The reactor keeps the engaged target
    /// squared up only while locked; clearing it frees the heading so the player
    /// can turn away mid-fight. Reactor-only (never forwarded to the server), and
    /// only the viewer emits it — headless agents never do, so the reactor's
    /// default keeps facing so auto-attack lands.
    SetTargetLock {
        locked: bool,
    },

    PathTo {
        x: f32,
        y: f32,
        z: f32,
        force: bool,
    },

    Cancel,

    UseItem {
        container: u8,
        slot: u8,
        item_no: u32,
        target_id: u32,
        target_index: u16,
    },

    Equip {
        container: u8,

        container_index: u8,

        equip_slot: u8,
    },

    /// Ask the server to consolidate same-id partial stacks in a container
    /// (retail's inventory "Sort"). `container` is the LSB CONTAINER_ID
    /// (LOC_INVENTORY = 0). See GP_CLI_COMMAND_ITEM_STACK (0x03A).
    StackInventory {
        container: u8,
    },

    /// One delivery box request (c2s 0x04D PBX). The session auto-sequences
    /// the retail flows (open → Work → Check → Recv/Confirm) on the server's
    /// 0x04B replies; explicit ops here are for agents driving it directly.
    DeliveryBox {
        #[serde(flatten)]
        op: DeliveryBoxOp,
    },

    /// Take an incoming parcel from inbox `slot`. The session runs the retail
    /// Accept→Get chain (`DeliveryBoxSession::request_take`) rather than a raw
    /// single op, since Get depends on the Accept ack.
    DeliveryTake {
        slot: u8,
    },

    /// Move `quantity` of the item at `from_container`/`from_slot` into
    /// `to_container` via c2s 0x029 ITEM_MOVE. `to_slot: None` lets the server
    /// pick a free slot; `Some(slot)` requests a same-id stack merge, which the
    /// server honors only when the FULL stack moves — a partial quantity always
    /// splits into a server-picked slot (0x029_item_move.cpp process).
    MoveItem {
        quantity: u32,
        from_container: u8,
        to_container: u8,
        from_slot: u8,
        to_slot: Option<u8>,
    },

    /// c2s 0x028 ITEM_DUMP: throw `quantity` of the item at `container`/`index`
    /// away (retail's Items > Drop). Gil, locked slots and filled storage slips
    /// are refused server-side
    /// (vendor/server/src/map/packets/c2s/0x028_item_dump.cpp process).
    DropItem {
        container: u8,
        index: u8,
        quantity: u32,
    },

    BankWhenFull {
        threshold: u8,
        mog_house_zoneline: u32,
    },

    ShopBuy {
        shop_no: u16,
        shop_index: u8,
        qty: u32,
    },

    /// Appraise `qty` of the LOC_INVENTORY item in slot `item_index` for sale to an
    /// NPC shop (0x084 SHOP_SELL_REQ); the server replies with the unit price (0x03D).
    ShopSellReq {
        qty: u32,
        item_no: u16,
        item_index: u8,
    },

    /// Sell `qty` of the item in inventory slot `item_index`: one 0x084
    /// SHOP_SELL_REQ and the 0x085 SHOP_SELL_SET that completes it.
    ShopSellConfirm {
        qty: u32,
        item_no: u16,
        item_index: u8,
    },

    /// Walk back from an appraised sale without completing it. Sends nothing:
    /// the server parks the item in its shop container on SHOP_SELL_REQ and
    /// only moves it on SHOP_SELL_SET
    /// (vendor/server/src/map/packets/c2s/0x085_shop_sell_set.cpp process), so
    /// declining is just the client dropping the quote.
    ShopSellCancel,

    /// Drop the open shop window. Sends nothing — the shop has no close packet
    /// (research/XiPackets client 0x0082 is deprecated and GM-only), so this is
    /// purely the client forgetting the stock it was shown.
    CloseShop,

    /// Ask the open guild shop for its buy list (c2s 0x0AB) or sell list
    /// (c2s 0x0AD). Ignored while no guild shop is open.
    GuildShopList {
        sell: bool,
    },

    /// Sell `qty` of the item in inventory slot `item_index` to the open guild
    /// shop (c2s 0x0AC). The session drops it unless the guild of `vendor_id`
    /// is still open and its sell list names `item_no`.
    GuildSell {
        vendor_id: u32,
        item_no: u16,
        item_index: u8,
        qty: u8,
    },

    CheckTarget {
        target_id: u32,
        target_index: u16,
        kind: CheckKind,
    },

    /// Browse a PC's bazaar (c2s 0x105). The server answers with one s2c 0x105
    /// per priced slot and refuses while we still hold another bazaar open, so
    /// the session sends `CloseBazaar` first when one is already open.
    OpenBazaar {
        target_id: u32,
        target_index: u16,
    },

    /// Buy `quantity` of the browsed bazaar's row `index` (c2s 0x106). The
    /// server caps quantity at 99 (0x106_bazaar_buy.cpp validate).
    BuyBazaarItem {
        index: u8,
        quantity: u32,
    },

    /// Leave the bazaar we are browsing (c2s 0x104).
    CloseBazaar,

    /// Request one crystal synthesis (c2s 0x096): the crystal's item id and
    /// main-bag slot, then one (item id, main-bag slot) pair per filled
    /// material slot. The server answers with s2c 0x06F.
    Synthesize {
        crystal: u16,
        crystal_index: u8,
        materials: Vec<(u16, u8)>,
    },

    /// Enter the own bazaar's Set Prices list (c2s 0x10B). The server closes
    /// the bazaar to customers and accepts prices only after this.
    BeginBazaarPricing,

    /// Put LOC_INVENTORY slot `index` on sale at `price` gil each (c2s 0x10A).
    /// A price of 0 takes the item off sale.
    SetBazaarPrice {
        index: u8,
        price: u32,
    },

    /// Leave Set Prices with at least one priced item (c2s 0x109), which opens
    /// the bazaar to customers.
    OpenOwnBazaar,

    /// Store the bazaar comment (c2s 0x0DE). Bytes past the 123-byte field are
    /// dropped.
    SetBazaarMessage {
        message: String,
    },

    Heal {
        mode: HealMode,
    },

    /// Sit on the ground or stand up again (c2s 0x0EA). The server relays the
    /// pose to other players.
    Sit {
        mode: HealMode,
    },

    /// Ask the server for the item with this name (c2s 0x02C). The answer
    /// prints where the player holds that item.
    ItemSearch {
        name: String,
    },

    /// Ask about the style lock or change it (c2s 0x053). The server answers
    /// with the status line.
    StyleLock {
        mode: StyleLockMode,
    },

    /// Invite a character by name to the party (c2s 0x06E). The name resolves
    /// to a character id from known entities and party members; an unknown
    /// name sends nothing, as on the reference (kuluu-next-5te.1).
    PartyInvite {
        name: String,
    },

    /// Answer the pending party invitation (c2s 0x074): `/join` or `/decline`.
    PartyRespond {
        accept: bool,
    },

    /// Leave the party (c2s 0x06F).
    PartyLeave,

    /// Dissolve the party as its leader (c2s 0x070).
    PartyBreakup,

    /// Remove a member from the party as its leader (c2s 0x071). The name
    /// goes to the server as typed; the server ignores a name it cannot use.
    PartyKick {
        name: String,
    },

    /// Pass party leadership to a member (c2s 0x077). The name goes to the
    /// server as typed.
    PartyLeader {
        name: String,
    },

    /// Party > Member List: ask the map server for the party id (c2s 0x078).
    /// The s2c 0x0E1 answer starts the search-server party-list query, whose
    /// rows land in [`SessionState::party_member_list`].
    PartyMemberList,

    /// Ask a player to trade (c2s 0x032).
    TradeRequest {
        target_id: u32,
        target_index: u16,
    },
    /// Answer the open or pending player trade (c2s 0x033).
    TradeRespond {
        response: TradeResponse,
    },
    /// Set one player-trade offer slot (c2s 0x034). Slot 0 is gil (item 65535,
    /// inventory slot 0); a zero count empties the slot.
    TradeSetSlot {
        trade_index: u8,
        inv_index: u8,
        item_no: u16,
        count: u32,
    },

    /// Submit an NPC trade offer (c2s 0x036). Each entry is a main-inventory
    /// slot and count; slot 0 carries gil.
    NpcTrade {
        target_id: u32,
        target_index: u16,
        offer: Vec<(u8, u32)>,
    },

    /// Request the Currencies (page 1, c2s 0x10F) or Currencies 2 (page 2,
    /// c2s 0x115) totals.
    RequestCurrencies {
        page: u8,
    },

    /// Set the Unity chat setting (c2s 0x118). The server confirms through s2c 0x061.
    SetUnityChat {
        active: bool,
    },

    /// Cancel the request to join the party of `target_id` (c2s 0x11C), from
    /// Cancel Request in the Link character menu.
    LinkRequestCancel {
        target_id: u32,
    },

    /// Begin fishing (`/fish`). The reactor casts and then drives the mini-game protocol.
    Fish,

    /// Player/agent input during the fishing mini-game (arrow reactions, hook, cancel).
    FishingInput {
        input: FishingInput,
    },

    /// Internal: emitted by the reactor's fishing machine; the session turns it into a
    /// c2s 0x110 GP_CLI_COMMAND_FISHING_2 packet.
    FishingRequest {
        mode: FishingMode,
        para: i32,
        para2: i32,
    },

    /// c2s 0x0F4 TRACKING_LIST (SendFlg = 1): request the wide-scan list. The
    /// server answers with 0x0F6 ListStart, a run of 0x0F4 entries, then 0x0F6
    /// ListEnd (vendor/server/src/map/packets/c2s/0x0f4_tracking_list.h).
    WidescanRequest,

    /// c2s 0x0F5 TRACKING_START: begin tracking `act_index`; the server then
    /// streams 0x0F5 position updates
    /// (vendor/server/src/map/packets/c2s/0x0f5_tracking_start.h).
    WidescanTrack {
        act_index: u16,
    },

    /// c2s 0x0F6 TRACKING_END: stop tracking
    /// (vendor/server/src/map/packets/c2s/0x0f6_tracking_end.h).
    WidescanEnd,

    /// Fetch a category's catalog from the search server (TCP_AH_REQUEST).
    /// `sorts` are the server-side ORDER BY params
    /// (`ffxi_proto::search::SORT_*`); empty = retail's "natural" ascending
    /// item-id order. Runs on its own task; one search in flight at a time.
    AhBrowse {
        category: u8,
        #[serde(default)]
        sorts: Vec<u32>,
    },

    /// Fetch an item's last-10-sales history from the search server
    /// (TCP_AH_HISTORY_SINGLE/_STACK).
    AhHistory {
        item_id: u16,
        stack: bool,
    },

    /// Bid on `item_id` (c2s 0x04E Bid). The server fills the cheapest
    /// matching listing priced <= `price`, or answers 0xC5.
    AhBid {
        item_id: u16,
        stack: bool,
        price: u32,
    },

    /// Request a listing-fee quote (c2s 0x04E AskCommit; the asking price
    /// rides Commission, ranged 1..=999_999_999 by GP_CLI_COMMAND_AUC::validate).
    /// `AhSellConfirm` completes the listing once the quote lands.
    AhSell {
        inventory_slot: u8,
        stack: bool,
        price: u32,
    },

    /// Complete a pending listing: LotIn with the stored quote and asking
    /// price. Ignored (with an error event) while no quote is pending.
    AhSellConfirm,

    /// Open Sales Status (c2s 0x04E Info; the server re-streams the 7 slots).
    AhSalesStatus,

    /// Cancel the sale in sales-status `slot` (c2s 0x04E LotCancel).
    AhCancelSale {
        slot: u8,
    },

    /// Raise, lower or toggle one flag of the character's config word
    /// (c2s 0x0DC). The server holds the word and reports it in s2c 0x0B4.
    SetConfigFlag {
        flag: ConfigFlag,
        change: FlagChange,
    },

    /// Send the chat filter state (c2s 0x0DB). `low` is the server's
    /// `chatfilters_1` (bit 0 is Say ON); `high` is `chatfilters_2` (Yell
    /// 0x10000, Assist J 0x80000, Assist E 0x100000).
    SetChatFilters {
        low: u32,
        high: u32,
    },

    /// Set one line (0 to 2) of the search comment the session keeps. Nothing
    /// leaves the client until `RegisterSearchComment`.
    SetSearchCommentLine {
        line: u8,
        text: String,
    },

    /// Send the search comment (c2s 0x0E0).
    RegisterSearchComment,

    /// Tell the server the `/jobmasterdisp` state (c2s 0x11B).
    SetJobMasteryDisplay {
        shown: bool,
    },
    RequestConquest,

    /// Remove the active Vana'Bout objective `id` (c2s 0x10D).
    RemoveObjective {
        id: u16,
    },

    /// Name the unnamed linkshell at main-inventory `index` (c2s 0x0C4).
    /// `name` holds 1 to 20 letters; `rgb` holds three levels from 0 to 15.
    LinkshellName {
        index: u8,
        name: String,
        rgb: [u8; 3],
    },

    /// Equip the linkshell item at main-inventory `index` as No.1, or as No.2 when `second`.
    LinkshellEquip {
        index: u8,
        second: bool,
    },

    /// Remove the linkshell item at `index` from its slot.
    LinkshellUnequip {
        index: u8,
        second: bool,
    },

    /// Create a linkpearl from the shell equipped as No.1, or as No.2 when `second` (c2s 0x0C3).
    LinkshellCreatePearl {
        second: bool,
    },

    /// Give the named member of the No.1 linkshell a new item kind (c2s 0x077).
    /// The server answers the target only; the sender gets nothing back.
    LinkshellSetRank {
        name: String,
        rank: LinkshellMemberRank,
    },

    /// Remove the named member from the No.1 linkshell group (c2s 0x071).
    LinkshellKick {
        name: String,
    },

    /// Ask the search server for the members of linkshell `shell_id`. `request`
    /// is the caller's id for this query and comes back with its answer.
    LinkshellRoster {
        shell_id: u32,
        request: u64,
    },

    /// Ask the search server for the players in `scope`. The session reads
    /// the current zone when the request leaves. `revision` is the caller's
    /// id for this query and comes back with its answer.
    PlayerSearch {
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
        /// A job id condition. Only a Current Area search sends it.
        #[serde(default)]
        job: Option<u8>,
        /// A level range condition as typed. Only a Current Area search sends it.
        #[serde(default)]
        levels: Option<(u8, u8)>,
        /// The zones to search. A Current Area search takes its first: a
        /// zone row of the area list asks for a zone other than the player's
        /// own, and an empty list means the own zone. A Region search sends
        /// all of them. Other scopes send none.
        #[serde(default)]
        zones: Vec<u16>,
        /// A player name condition. Only a World search sends it: the Link
        /// menu's Search row.
        #[serde(default)]
        name: Option<String>,
    },
}

/// The item kind a linkshell rank change gives its member. The discriminant
/// is the rank byte of c2s 0x077 (reference capture, kuluu-next-mwmc.3.1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkshellMemberRank {
    Pearlsack = 2,
    Linkpearl = 3,
}

impl AgentCommand {
    /// Names the first NaN or infinite position or distance field. Command
    /// boundaries reject these before planning, persistence, or transport.
    pub fn non_finite_field(&self) -> Option<&'static str> {
        let fields: &[(&'static str, f32)] = match self {
            AgentCommand::Move { x, y, z, .. }
            | AgentCommand::GroundCorrection { x, y, z, .. }
            | AgentCommand::PathTo { x, y, z, .. } => &[("x", *x), ("y", *y), ("z", *z)],
            AgentCommand::Follow { distance, .. } => &[("distance", *distance)],
            AgentCommand::Action {
                kind:
                    ActionKind::CastMagic {
                        pos_x,
                        pos_y,
                        pos_z,
                        ..
                    },
                ..
            } => &[("pos_x", *pos_x), ("pos_y", *pos_y), ("pos_z", *pos_z)],
            _ => &[],
        };
        fields
            .iter()
            .find(|(_, v)| !v.is_finite())
            .map(|(name, _)| *name)
    }
}

/// A flag of the character's config word, as the pinned reference exchanged
/// it (docs/social-status-observations.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigFlag {
    Away,
    Anonymous,
    /// Raised while `/autotarget` is off.
    NoAutoTarget,
    Mentor,
    /// Raised while `/displayhead` hides the headgear.
    HideHeadgear,
}

impl ConfigFlag {
    pub fn bits(self) -> u32 {
        match self {
            ConfigFlag::Away => 0x0000_0002,
            ConfigFlag::Anonymous => 0x0000_0004,
            ConfigFlag::NoAutoTarget => 0x0000_4000,
            ConfigFlag::Mentor => 0x0200_0000,
            ConfigFlag::HideHeadgear => 0x0800_0000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlagChange {
    Raise,
    Lower,
    /// Raise a flag the server last reported down, and lower one it
    /// reported up.
    Toggle,
}

impl FlagChange {
    /// Whether the change raises the flag, given the server's last word.
    pub fn raises(self, flag: ConfigFlag, word: u32) -> bool {
        match self {
            FlagChange::Raise => true,
            FlagChange::Lower => false,
            FlagChange::Toggle => word & flag.bits() == 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    Check,

    CheckName,

    CheckParam,
}

impl CheckKind {
    pub fn as_u8(self) -> u8 {
        match self {
            CheckKind::Check => 0,
            CheckKind::CheckName => 1,
            CheckKind::CheckParam => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealMode {
    Toggle,

    On,

    Off,
}

impl HealMode {
    pub fn as_u32(self) -> u32 {
        match self {
            HealMode::Toggle => 0,
            HealMode::On => 1,
            HealMode::Off => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StyleLockMode {
    Off,
    Query,
    /// `/lockstyle on`. The view sends [`StyleLockMode::OnSilent`] instead
    /// while its own state is already on.
    On,
    /// On without a status line.
    OnSilent,
    /// Bare `/lockstyleset`, which the reference sent as mode 4 in either
    /// state.
    Set,
}

impl StyleLockMode {
    pub fn as_u8(self) -> u8 {
        match self {
            StyleLockMode::Off => ffxi_proto::map::style_lock::OFF,
            StyleLockMode::Query => ffxi_proto::map::style_lock::QUERY,
            StyleLockMode::On | StyleLockMode::Set => ffxi_proto::map::style_lock::ON,
            StyleLockMode::OnSilent => ffxi_proto::map::style_lock::ON_SILENT,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReqLogoutKind {
    LogoutToggle,

    LogoutOn,

    LogoutOff,

    ShutdownToggle,

    ShutdownOn,

    ShutdownOff,
}

impl ReqLogoutKind {
    pub fn wire_pair(self) -> (u16, u16) {
        use ffxi_proto::map::reqlogout::{kind, mode};
        match self {
            ReqLogoutKind::LogoutToggle => (mode::TOGGLE, kind::LOGOUT),
            ReqLogoutKind::LogoutOn => (mode::LOGOUT_ON, kind::LOGOUT),
            ReqLogoutKind::LogoutOff => (mode::OFF, kind::LOGOUT),
            ReqLogoutKind::ShutdownToggle => (mode::TOGGLE, kind::SHUTDOWN),
            ReqLogoutKind::ShutdownOn => (mode::SHUTDOWN_ON, kind::SHUTDOWN),
            ReqLogoutKind::ShutdownOff => (mode::OFF, kind::SHUTDOWN),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MogHouseExit {
    /// Mode-0 "area you entered from"; `exit_bit` echoes the 0x00A MyRoomExitBit
    /// (retail derives it from the current zone — research/XiPackets/world/client/
    /// 0x005E; LSB's mode-0 path never reads it, and 0 = Default is in the
    /// MYROOMEXITBIT validator enum).
    Home {
        #[serde(default)]
        exit_bit: u8,
    },

    Sandoria {
        slot: u8,
    },

    Bastok {
        slot: u8,
    },

    Windurst {
        slot: u8,
    },

    Jeuno {
        slot: u8,
    },

    Whitegate {
        slot: u8,
    },

    Adoulin {
        slot: u8,
    },

    Mog1F,

    Mog2F,

    MogGarden,
}

impl MogHouseExit {
    /// Inverse of `wire_pair` for the city district exits (LSB MYROOMEXITBIT
    /// 1..=5, 9); any other bit is the mode-0 `Home` exit echoing that bit.
    pub fn from_bit_slot(bit: u8, slot: u8) -> Self {
        match bit {
            1 => MogHouseExit::Sandoria { slot },
            2 => MogHouseExit::Bastok { slot },
            3 => MogHouseExit::Windurst { slot },
            4 => MogHouseExit::Jeuno { slot },
            5 => MogHouseExit::Whitegate { slot },
            9 => MogHouseExit::Adoulin { slot },
            _ => MogHouseExit::Home { exit_bit: bit },
        }
    }

    pub fn wire_pair(self) -> (u8, u8) {
        match self {
            MogHouseExit::Home { exit_bit } => (exit_bit, 0),
            MogHouseExit::Sandoria { slot } => (1, slot),
            MogHouseExit::Bastok { slot } => (2, slot),
            MogHouseExit::Windurst { slot } => (3, slot),
            MogHouseExit::Jeuno { slot } => (4, slot),
            MogHouseExit::Whitegate { slot } => (5, slot),
            MogHouseExit::Adoulin { slot } => (9, slot),
            MogHouseExit::Mog1F => (0, 126),
            MogHouseExit::Mog2F => (0, 125),
            MogHouseExit::MogGarden => (0, 127),
        }
    }
}

/// The mode byte of a c2s 0x110 GP_CLI_COMMAND_FISHING_2 request.
/// vendor/server/src/map/packets/c2s/0x110_fishing_2.h
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FishingMode {
    /// The cast has settled; ask the server whether anything bit. para=0, para2=0.
    CheckHook = 2,
    /// The mini-game is over; report the outcome. para/para2 encode how it ended.
    EndMiniGame = 3,
    /// The resolution animation finished; ask the server to release the fishing lock.
    Release = 4,
    /// Time is nearly up; let the server warn the player. para=remaining time.
    PotentialTimeout = 5,
}

/// Player/agent input fed to the fishing mini-game state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FishingInput {
    /// Submit the current remaining-stamina percentage for server resolution.
    Confirm,
    /// Compatibility spelling for [`Self::Confirm`], including existing agent JSON.
    Hook,
    /// React to the on-screen arrow.
    Left,
    Right,
    /// Abandon the active fight.
    Cancel,
}

/// The fish stats from a s2c 0x115 GP_SERV_COMMAND_FISH, normalized into the values the
/// client mini-game uses. Mirrors [`ffxi_proto::decode::FishPacket`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FishParams {
    pub stamina: u16,
    pub arrow_delay: u16,
    pub regen: u16,
    pub move_frequency: u16,
    pub arrow_damage: u16,
    pub arrow_regen: u16,
    pub time: u16,
    pub angler_sense: u8,
    pub intuition: u32,
}

impl From<ffxi_proto::decode::FishPacket> for FishParams {
    fn from(p: ffxi_proto::decode::FishPacket) -> Self {
        Self {
            stamina: p.stamina,
            arrow_delay: p.arrow_delay,
            regen: p.regen,
            move_frequency: p.move_frequency,
            arrow_damage: p.arrow_damage,
            arrow_regen: p.arrow_regen,
            time: p.time,
            angler_sense: p.angler_sense,
            intuition: p.intuition,
        }
    }
}

/// The on-screen arrow during the active mini-game state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FishingArrow {
    /// The direction the player must press to land the hit.
    pub left: bool,
    /// Golden arrows (driven by intuition) deal more stamina damage.
    pub golden: bool,
}

/// Which "something caught the hook" line the server sent. Retail labels the
/// mini-game bar off it (research/xim FishHppUi.kt); nothing in 0x115 carries
/// the size, so this is the only signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FishSize {
    Small,
    Large,
}

/// The self player's fishing state, as a view for the renderer/HUD. `None` when not
/// fishing. The reactor's fishing machine is the authoritative owner; this is the
/// projection it publishes through the event folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfFishing {
    /// Macro-state phase 0..=6 for self pose selection (see `ffxi_actor::fishing_clip`).
    pub phase: u8,
    /// The hooked fish's parameters, present once a fish bites.
    pub fish: Option<FishParams>,
    /// Current fish stamina, for the HUD bar (clamped to the fish's max).
    pub fish_hp: u16,
    /// The arrow the player must currently react to, if any.
    pub arrow: Option<FishingArrow>,
    /// Set by the hook message, which LSB pushes just before 0x115
    /// (vendor/server/src/map/utils/fishingutils.cpp `SendHookResponse`).
    pub size: Option<FishSize>,
}

impl SelfFishing {
    /// A fresh cast at `phase`, before anything has bitten.
    pub fn starting(phase: u8) -> Self {
        Self {
            phase,
            fish: None,
            fish_hp: 0,
            arrow: None,
            size: None,
        }
    }
}

/// The self player's in-flight cast/action, as a serializable view for the cast
/// bar. `None` when idle. The reactor's `CastInFlight` machine owns the truth
/// and republishes this each tick with a freshly-computed `elapsed_ms`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfCasting {
    /// Resolved display name of the spell/ability being performed.
    pub name: String,
    /// Milliseconds elapsed since the action started (reactor-computed).
    pub elapsed_ms: u32,
    /// Total expected duration (spell castTime, or JA/WS/RA animation lock).
    pub total_ms: u32,
    /// Set once interrupted (moved mid-cast, paralyzed, server reject); the bar
    /// flashes then clears.
    pub interrupted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActionKind {
    Talk,

    Attack,

    CastMagic {
        spell_id: u32,
        pos_x: f32,
        pos_y: f32,
        pos_z: f32,
    },

    AttackOff,

    Help,

    Weaponskill {
        skill_id: u32,
    },

    JobAbility {
        ability_id: u32,
    },

    HomepointMenu {
        status_id: u32,
    },

    Assist,

    RaiseMenu {
        accept: bool,
    },

    Fish,

    ChangeTarget,

    Shoot,

    ChocoboDig,

    Dismount,

    TractorMenu {
        accept: bool,
    },

    SendResRdy,

    Quarry,

    Sprint,

    Scout,

    Blockaid {
        status_id: u32,
    },

    MonsterSkill {
        skill_id: u32,
    },

    Mount {
        mount_id: u32,
    },

    /// Dismiss the targeted Trust. The reference sends action 0 with a
    /// one in the first buffer word to the Trust's own id and index.
    TrustRelease,
}

impl ActionKind {
    pub fn action_id(&self) -> u16 {
        match self {
            ActionKind::Talk => 0x00,
            ActionKind::Attack => 0x02,
            ActionKind::CastMagic { .. } => 0x03,
            ActionKind::AttackOff => 0x04,
            ActionKind::Help => 0x05,
            ActionKind::Weaponskill { .. } => 0x07,
            ActionKind::JobAbility { .. } => 0x09,
            ActionKind::HomepointMenu { .. } => 0x0B,
            ActionKind::Assist => 0x0C,
            ActionKind::RaiseMenu { .. } => 0x0D,
            ActionKind::Fish => 0x0E,
            ActionKind::ChangeTarget => 0x0F,
            ActionKind::Shoot => 0x10,
            ActionKind::ChocoboDig => 0x11,
            ActionKind::Dismount => 0x12,
            ActionKind::TractorMenu { .. } => 0x13,
            ActionKind::SendResRdy => 0x14,
            ActionKind::Quarry => 0x15,
            ActionKind::Sprint => 0x16,
            ActionKind::Scout => 0x17,
            ActionKind::Blockaid { .. } => 0x18,
            ActionKind::MonsterSkill { .. } => 0x19,
            ActionKind::Mount { .. } => 0x1A,
            ActionKind::TrustRelease => 0x00,
        }
    }

    /// The action ids vendor/server/src/map/packets/c2s/0x01a_action.cpp
    /// GP_CLI_COMMAND_ACTION::validate refuses with BlockedState::InEvent.
    /// Exhaustive on purpose: a new action must state its answer.
    pub fn blocked_in_event(&self) -> bool {
        match self {
            ActionKind::Attack
            | ActionKind::CastMagic { .. }
            | ActionKind::JobAbility { .. }
            | ActionKind::Shoot
            | ActionKind::Weaponskill { .. }
            | ActionKind::MonsterSkill { .. }
            | ActionKind::Fish
            | ActionKind::Mount { .. } => true,
            ActionKind::Talk
            | ActionKind::AttackOff
            | ActionKind::Help
            | ActionKind::HomepointMenu { .. }
            | ActionKind::Assist
            | ActionKind::RaiseMenu { .. }
            | ActionKind::ChangeTarget
            | ActionKind::ChocoboDig
            | ActionKind::Dismount
            | ActionKind::TractorMenu { .. }
            | ActionKind::SendResRdy
            | ActionKind::Quarry
            | ActionKind::Sprint
            | ActionKind::Scout
            | ActionKind::Blockaid { .. }
            | ActionKind::TrustRelease => false,
        }
    }

    pub fn fill_action_buf(&self, buf: &mut [u8; 16]) {
        buf.fill(0);
        match self {
            ActionKind::CastMagic {
                spell_id,
                pos_x,
                pos_y,
                pos_z,
            } => {
                buf[0..4].copy_from_slice(&spell_id.to_le_bytes());
                buf[4..8].copy_from_slice(&pos_x.to_le_bytes());

                buf[8..12].copy_from_slice(&pos_z.to_le_bytes());
                buf[12..16].copy_from_slice(&pos_y.to_le_bytes());
            }
            ActionKind::Weaponskill { skill_id } | ActionKind::MonsterSkill { skill_id } => {
                buf[0..4].copy_from_slice(&skill_id.to_le_bytes());
            }
            ActionKind::JobAbility { ability_id } => {
                buf[0..4].copy_from_slice(&ability_id.to_le_bytes());
            }
            ActionKind::HomepointMenu { status_id } | ActionKind::Blockaid { status_id } => {
                buf[0..4].copy_from_slice(&status_id.to_le_bytes());
            }
            ActionKind::RaiseMenu { accept } | ActionKind::TractorMenu { accept } => {
                let id: u32 = if *accept { 0 } else { 1 };
                buf[0..4].copy_from_slice(&id.to_le_bytes());
            }
            ActionKind::Mount { mount_id } => {
                buf[0..4].copy_from_slice(&mount_id.to_le_bytes());
            }
            ActionKind::TrustRelease => {
                buf[0..4].copy_from_slice(&1u32.to_le_bytes());
            }

            _ => {}
        }
    }

    /// Cast-bar plan for this action: the resolved spell name and its server
    /// cast time (ms), present only for spells with a non-zero cast time. Instant
    /// spells and non-spell actions have no cast bar (retail shows a bar only
    /// while a spell winds up).
    /// `dat_cast_ms` is the retail client's own cast time (from the spell DAT); when
    /// present it wins, since the real client displays and locks on that value. Falls
    /// back to the LSB-scraped cast time when the DAT is unavailable.
    pub fn cast_bar(&self, dat_cast_ms: Option<u32>) -> Option<(String, u32)> {
        match self {
            ActionKind::CastMagic { spell_id, .. } => {
                let ms = self.spell_cast_ms(*spell_id, dat_cast_ms)?;
                let name = ffxi_vocab::spell_names::lookup(*spell_id as u16)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("spell #{spell_id}"));
                Some((name, ms))
            }
            _ => None,
        }
    }

    /// How long the reactor should refuse a new action after issuing this one:
    /// a spell's cast time, or the fixed animation lock for instant JA/WS/ranged.
    /// `None` for actions that impose no lock (movement/menu/etc).
    pub fn action_lock_ms(&self, dat_cast_ms: Option<u32>) -> Option<u32> {
        match self {
            ActionKind::CastMagic { spell_id, .. } => self.spell_cast_ms(*spell_id, dat_cast_ms),
            ActionKind::JobAbility { .. } | ActionKind::Weaponskill { .. } | ActionKind::Shoot => {
                Some(INSTANT_ACTION_LOCK_MS)
            }
            _ => None,
        }
    }

    fn spell_cast_ms(&self, spell_id: u32, dat_cast_ms: Option<u32>) -> Option<u32> {
        dat_cast_ms
            .or_else(|| ffxi_vocab::cast_time::spell_cast_time_ms(spell_id as u16).map(u32::from))
            .filter(|ms| *ms > 0)
    }
}

/// Client-side animation lock for instant actions (job abilities, weapon skills,
/// ranged attack): retail plays a short action animation during which the next
/// command is ignored. A feel tuning the LSB data doesn't expose as one value.
pub const INSTANT_ACTION_LOCK_MS: u32 = 1000;

#[cfg(test)]
mod tests;
