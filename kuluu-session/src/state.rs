mod apply_character;
mod apply_connection;
mod equipment_detail;
mod pet_ownership;
mod session_chat;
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

fn poll_audience_say() -> u8 {
    ffxi_proto::map::poll_audience::SAY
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

use kuluu_snapshot::chat_history_excess;
pub use kuluu_snapshot::ActorRelation;
pub use kuluu_snapshot::BattleResultMeta;
pub use kuluu_snapshot::BattleResultTag;
pub use session_chat::SessionChat;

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
    /// Unverified: no tracked record that retail draws both from these words.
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

    /// `GP_SERV_CHAR_PC.MonstrosityFlags` (body 0x3A) of the last General-block
    /// update; preserved across updates without that block, like `mount_id`
    /// (docs/reference-citation-protocol-decode-contracts.json).
    /// The word drives the Monstrosity nameplate marker and species; the Naming words spell
    /// the rest of the name.
    #[serde(skip)]
    pub monstrosity: Option<ffxi_proto::decode::MonstrosityPlate>,

    /// `Flags4.JobMasterFlag` of the last non-despawn 0x0D. Unlike the General
    /// words in `char_flags`, LSB writes it on every update, outside all SendFlg
    /// blocks (vendor/server/src/map/packets/char_update.cpp "Fields that are
    /// always checked if this isnt a despawn packet"), so it refreshes even on
    /// pos-only updates. PC-only; folded into `char_flags` at upsert time.
    #[serde(skip)]
    pub job_master_display: Option<bool>,
    /// BallistaInfo of the last non-despawn 0x0D, folded into `char_flags` at upsert time.
    #[serde(skip)]
    pub ballista_info: Option<u8>,
    /// The Costume model id of the last non-despawn 0x0D; 0 is no costume. Self takes
    /// [`SessionState::self_costume`] from 0x037 instead.
    #[serde(skip)]
    pub costume: Option<u16>,
}

/// Which colour a run of a chat line takes. Some substitutions render apart
/// from the text around them, such as the item name in
/// "You find a [lizard tail] on the Rock Lizard.", green against the rest.
/// Unverified lead (untracked note treasure-pool-chat.md): does the reference
/// colour them so?
/// Projected to `kuluu_snapshot::ChatSpanKind` by `wire_translate`.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatSpanKind {
    Text,
    Item,
    KeyItem,
    /// A keyword run an event string set with `{SetColor:5}`, drawn in the
    /// reference highlight colour.
    Highlight,
    /// Another player's name in a system line, drawn yellow.
    PlayerName,
    /// A Records of Eminence objective name in a battle line, drawn orange.
    Objective,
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
    /// Which lines retail colours this way is unverified here.
    #[serde(default)]
    pub spans: Vec<ChatSpan>,

    /// The actor relation of a third-party hit or miss line.
    #[serde(default)]
    pub relation: Option<ActorRelation>,

    /// The 0x028 action and result a battle-log line reports.
    #[serde(default)]
    pub result: Option<BattleResultTag>,

    /// The battle result packet, message and actors this line decodes from.
    #[serde(default)]
    pub battle: Option<BattleResultMeta>,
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
    /// A line Kuluu wrote itself for a failure, a skipped step or a tool. The
    /// reference prints no such line, so it takes [`ChatChannel::Debug`], which
    /// the chat log shows only with debug chat on.
    pub fn client_diagnostic(text: impl Into<String>) -> Self {
        Self::plain(ChatChannel::Debug, "client", text)
    }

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
    /// The retail colouring is unverified here.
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

/// Published network rates and link health. A `None` health field means the
/// current map connection has not published a sample yet; a measured zero is
/// `Some(0)`.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct NetStats {
    pub send_bps: u32,
    pub recv_bps: u32,
    pub send_health: Option<u8>,
    pub recv_health: Option<u8>,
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
    /// Earned title id; zero is no title.
    pub title_id: u16,
    /// Rank points drawn by the Profile gauge.
    pub rank_points: u16,
    /// Home point zone id.
    pub home_point_zone: u16,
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
    /// Mastery rank shown on the Profile page; zero when not sent.
    #[serde(default)]
    pub mastery_rank: u8,
    /// Above 0 when a non-mentor may rate Assist lines; zero when not sent.
    #[serde(default)]
    pub can_thumbs_up_mentor: u8,
    /// The mentor rank behind the Assist rank icon; zero when not sent.
    #[serde(default)]
    pub mentor_rank: u8,
    /// Bit N set = the Master Levels window lists JOBTYPE N.
    #[serde(default)]
    pub job_mastery_flags: u32,
    /// Master level per JOBTYPE.
    #[serde(default)]
    pub job_mastery_levels: [u8; ffxi_proto::decode::JobInfo::MAX_JOBTYPE],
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
            mastery_rank: j.mastery_rank,
            can_thumbs_up_mentor: j.can_thumbs_up_mentor,
            mentor_rank: j.mentor_rank,
            job_mastery_flags: j.job_mastery_flags,
            job_mastery_levels: j.job_mastery_levels,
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
    /// The own pet's 0x068 state. It stays while the pet entity is outside
    /// update range and clears on the despawn form, a zone change or logout.
    #[serde(default)]
    pub own_pet: Option<kuluu_snapshot::PetState>,
    /// The player's Conflict match values, cleared by a zone change.
    #[serde(default)]
    pub self_conflict: kuluu_snapshot::SelfConflict,
    /// The Ballista match HUD values, cleared by a zone change.
    #[serde(default)]
    pub ballista_gauges: Option<kuluu_snapshot::BallistaGauges>,
    /// The character's own search comment lines, as last set or sent.
    #[serde(default)]
    pub own_search_comment: [String; 3],
    /// The character's own bazaar comment from the zone-entry s2c 0x0CA
    /// (MyFlag set). `None` until it arrives or after a zone change.
    #[serde(default)]
    pub own_bazaar_message: Option<String>,
    /// Zone-scoped master act index by pet act index, reconciled from entity ownership receipts.
    #[serde(default)]
    pub entity_masters: std::collections::BTreeMap<u16, u16>,
    /// The Indi aura of each character whose aura bit is set, by server id. The latest
    /// s2c 0x037 (self) or 0x00D General block (other players) sets it.
    #[serde(default)]
    pub geo_indi: std::collections::BTreeMap<u32, kuluu_snapshot::GeoIndiAura>,
    /// The personal chocobo parts of each other player whose latest 0x00D with a chocobo index
    /// named them, by server id.
    #[serde(default)]
    pub chocobo_mounts: std::collections::BTreeMap<u32, kuluu_snapshot::Mount>,
    /// Each actor's latest radius byte, which a command's range test subtracts.
    #[serde(default)]
    pub model_radii: std::collections::BTreeMap<u32, u8>,
    pub character: Option<String>,
    pub zone_id: Option<u16>,
    pub entities: Vec<Entity>,

    /// The enemy the server last named as our battle target (0x058).
    pub battle_target: Option<u32>,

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

    pub chat: SessionChat,

    /// Lines already evicted from `chat` by [`chat_history_excess`], so
    /// `chat_dropped + i` is the absolute history index of `chat[i]`. The viewer
    /// merges its local toasts against that index; anything derived from the
    /// live position renumbers on every eviction (kuluu-zvc3).
    pub chat_dropped: u64,

    /// The 10 treasure-pool slots, indexed by `TrophyItemIndex`. Cleared on
    /// zone change and when the player leaves the party: a player's lot/pass
    /// state only lives as long as they stay in the zone and party
    /// (research/XiPackets/world/server/0x00D2).
    #[serde(default)]
    pub treasure_pool: Vec<Option<TreasurePoolSlot>>,

    /// Name of the character whose party invitation is pending (s2c 0x0DC).
    /// Cleared when the player answers, joins, or changes zone.
    #[serde(default)]
    pub party_invite: Option<String>,
    /// The pending invitation asks to form an alliance.
    #[serde(default)]
    pub party_invite_alliance: bool,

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
    /// The s2c 0x026 look words by container and slot, kept apart from
    /// [`Self::furnishings`] because either packet can come first. A zone change
    /// keeps them: the server sends the looks of the room entered before its
    /// s2c 0x00A (vendor/server/src/map/packets/c2s/0x00a_login.cpp).
    #[serde(default)]
    pub mannequin_looks: Vec<(u8, u8, [u16; 9])>,

    /// Standard augments, one per augmented container slot, in container and
    /// slot order. Only s2c 0x020 carries extdata, so a later 0x01F for the
    /// same item keeps its entry; a different item or an emptied slot drops it.
    #[serde(default)]
    pub item_augments: Vec<kuluu_snapshot::ItemAugments>,
    /// The item help's extra lines, in container and slot order.
    pub item_help_lines: Vec<kuluu_snapshot::ItemHelpLine>,

    /// The signature names of held items, in container and slot order.
    #[serde(default)]
    pub item_signatures: Vec<kuluu_snapshot::ItemSignature>,

    /// Augment kind and sub-kind of container items with an augment header,
    /// in container and slot order. Follows the item like `item_augments`.
    #[serde(default)]
    pub item_augment_headers: Vec<kuluu_snapshot::ItemAugmentHeader>,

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
    pub fish_ranking: Option<kuluu_snapshot::FishRankingView>,

    pub chocobet: Option<kuluu_snapshot::ChocobetView>,

    #[serde(default)]
    pub shop: Option<ShopState>,

    /// The ribbon: the effect ids of s2c 0x037 in slot order, without the empty
    /// slots. See [`status_ribbon`].
    #[serde(default)]
    pub status_icons: Vec<u16>,

    #[serde(default)]
    pub status_icon_expiries: Vec<u32>,

    /// The effect id and absolute Unix expiry of each s2c 0x063 type 9 slot, in
    /// packet order. Expiry 0 marks an effect without a timer.
    #[serde(default)]
    pub status_timer_slots: Vec<(u16, u32)>,

    #[serde(default)]
    pub ability_recasts: Vec<(u16, u32)>,
    /// (recast group id, s2c 0x119 `Calc2`) from the packet that set
    /// `ability_recasts`.
    #[serde(default)]
    pub ability_charge_adjustments: Vec<(u16, i16)>,

    #[serde(default)]
    pub logout_countdown: Option<LogoutCountdown>,

    #[serde(default)]
    pub death_homepoint_secs: Option<u32>,

    /// Total play time in seconds and the local Unix second it was read at.
    pub play_time: Option<(u32, u32)>,

    /// The Blacklist the server sent, as (id, name), emptied on a zone change.
    pub blacklist: Vec<ffxi_proto::blacklist::BlacklistEntry>,
    /// The edit request awaiting its s2c 0x042 answer.
    pub blacklist_pending: Option<ffxi_proto::blacklist::BlacklistOp>,
    /// The last edit answer, numbered so a viewer prints each once.
    pub blacklist_reply: Option<(u32, kuluu_snapshot::BlacklistReply)>,

    /// The linkshell concierge's recruitment list, in slot order (s2c 0x048).
    #[serde(default)]
    pub concierge_listing: Vec<ffxi_proto::linkshell_concierge::ConciergeEntry>,

    /// Server-offered alternative to returning home while dead (s2c 0x0F9,
    /// vendor/server/src/map/packets/s2c/0x0f9_res.cpp).
    /// `None` is the ordinary home-point-only menu.
    #[serde(default)]
    pub death_menu_offer: Option<ffxi_proto::decode::DeathMenuOffer>,

    /// The s2c 0x075 objective utility, built up packet by packet.
    #[serde(default)]
    pub objective: kuluu_snapshot::ObjectiveView,

    #[serde(default)]
    pub current_weather: Option<u16>,

    /// The weather fade length the last weather update carried, in Vana'diel minutes.
    #[serde(default)]
    pub current_weather_transition_minutes: u16,

    /// [`kuluu_snapshot::SceneSnapshot::weather_requests`].
    #[serde(default)]
    pub weather_requests: u32,

    /// [`kuluu_snapshot::SceneSnapshot::event_text_roll`].
    #[serde(default)]
    pub event_text_roll: Option<kuluu_snapshot::EventTextRoll>,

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

    /// [`kuluu_snapshot::SceneSnapshot::arrival_entities_awaited`].
    #[serde(default)]
    pub arrival_entities_awaited: u16,
    #[serde(default)]
    pub conquest_world: Option<kuluu_snapshot::ConquestWorld>,
    #[serde(default)]
    pub conquest_points: Option<kuluu_snapshot::ConquestPoints>,
    #[serde(default)]
    pub conquest_receipt: u64,
    /// The Campaign block; it lasts until logout. A map change drops its area records
    /// (docs/w653-observations-implement-084c-w653-20261226.json).
    pub campaign: Option<kuluu_snapshot::CampaignInfluence>,
    /// The Colonization block, cleared with the other Region Info data.
    #[serde(default)]
    pub colonization: Option<kuluu_snapshot::ColonizationInfo>,

    /// The zones the character has visited, from the last zone-in.
    #[serde(default)]
    pub zones_visited: Vec<u8>,

    /// The last crystal synthesis result of this session.
    #[serde(default)]
    pub synthesis_result: Option<kuluu_snapshot::SynthesisResult>,

    /// The Records of Eminence log from the last s2c 0x111 of this session.
    #[serde(default)]
    pub roe_active_log: Option<kuluu_snapshot::RoeActiveLog>,
    /// Counts the s2c 0x111 arrivals of this session, repeats included.
    #[serde(default)]
    pub roe_active_log_arrivals: u32,
    /// The quest bits received by s2c 0x056 this session. The server resends
    /// every area after a zone change, so only a character change or
    /// disconnect drops it.
    #[serde(default)]
    pub quest_log: kuluu_snapshot::QuestLog,
    pub mission_log: kuluu_snapshot::MissionLog,
    /// The Records of Eminence currencies, completed set and readiness;
    /// cleared on zone change and disconnect.
    #[serde(default)]
    pub roe: kuluu_snapshot::RoeState,
    /// The Unity Information values; cleared on disconnect.
    #[serde(default)]
    pub unity_info: kuluu_snapshot::UnityInfoValues,
    #[serde(default)]
    pub progression: kuluu_snapshot::ProgressionValues,
    /// The map marker registration masks; cleared on zone change and disconnect.
    #[serde(default)]
    pub map_marker_masks: Option<kuluu_snapshot::MapMarkerMasks>,
    /// The Maze unlock sets of s2c 0x0AD; cleared on disconnect.
    #[serde(default)]
    pub maze_unlocks: Option<kuluu_snapshot::MazeUnlocks>,
    /// The extdata of each held Maze Tabula, in container and slot order.
    #[serde(default)]
    pub maze_tabulae: Vec<kuluu_snapshot::MazeTabulaItem>,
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
    /// 0x037's freeze flag; false after each zone-in until the server sets it.
    #[serde(default)]
    pub self_frozen: bool,
    /// 0x037's charm flag; false after each zone-in until the server sets it.
    #[serde(default)]
    pub self_charmed: bool,
    /// 0x037's own hide flag; false after each zone-in until the server sets it.
    #[serde(default)]
    pub self_hide_flag: bool,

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
    #[serde(default)]
    pub party_status_effects: Vec<kuluu_snapshot::PartyStatusEffects>,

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

    /// The install's item wording for lines the client composes itself, such
    /// as the bazaar other-buyer sale notice. `None` without an install; the
    /// line then falls back to the built-in display name.
    #[serde(skip)]
    pub item_wording: crate::event_dialog::ItemWording,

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

    /// 0x037's chocobo index, which the `/dig` rule reads.
    #[serde(default)]
    pub self_chocobo_index: u8,

    /// The last nonzero 0x037 chocobo index and the last nonzero 0x067 custom property words
    /// of the own character. A dismount zeroes both, and the departing chocobo keeps its parts.
    #[serde(default)]
    pub self_ridden_chocobo_index: u8,
    #[serde(default)]
    pub self_chocobo_properties: [u32; 2],

    /// 0x037's `mount_id`, paired with `self_server_status`: which mount we are on,
    /// while that byte says we are on one at all.
    #[serde(default)]
    pub self_mount_id: u8,

    /// 0x037's Costume model id; 0 is no costume.
    #[serde(default)]
    pub self_costume: u16,

    /// Latched when a cutscene's 0x7E mount cue arms the local player's mount
    /// (`AgentEvent::CsMountArmed`): the cue is a client-side write the server
    /// never sees. The override lasts only through the event or until the
    /// server confirms the mount (vendor/server/scripts/effects/mounted.lua).
    #[serde(default)]
    pub cs_mount_armed: bool,
    /// Set by [`AgentEvent::CsChocoboParts`]; read only while
    /// `cs_mount_armed` holds.
    #[serde(default)]
    pub cs_chocobo_parts: Option<kuluu_snapshot::Mount>,

    /// Latched when s2c 0x052 mode 1 (EventRecvPending) arrives during an active event
    /// (`AgentEvent::EventStatusReleased`). The reference then reads player status 0
    /// while the server still sends the event byte in 0x037, so that byte is kept off
    /// `self_server_status` until the event ends or another status arrives.
    #[serde(default)]
    pub event_status_released: bool,

    /// An event session is open (`AgentEvent::CutsceneStarted` to `CutsceneEnded`).
    #[serde(default)]
    pub event_active: bool,

    /// The movement lock the client itself holds.
    #[serde(default)]
    pub control_lock: kuluu_snapshot::ControlLock,

    /// The open event ran opcode 0x30, so its end leaves the lock as it is.
    #[serde(default)]
    pub control_lock_kept: bool,

    /// The player was not K.O.'d when the open event began, so a K.O. that arrives
    /// during it waits for the event end (see [`Self::event_ko_deferred`]).
    #[serde(default)]
    pub event_ko_deferrable: bool,

    /// The last s2c 0x057 weather and fade length that arrived during the open event.
    /// The reference keeps the old sky until the event ends
    /// (docs/interaction-pairs-paired-observations-survey-131d-w379-20261208.json).
    #[serde(default)]
    pub pending_weather: Option<(u16, u16)>,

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

    /// Mog House interior from the last 0x00A. Set on zone change and cleared
    /// on the next zone change or disconnect; drives `self_in_mog_house`.
    #[serde(default)]
    pub myroom: Option<MyRoomInfo>,

    /// The map number whose model an event scene map (opcode 0x34 or 0x35)
    /// shows in place of the current zone's. Cleared by a scene start of the
    /// event's own zone and by a zone change. It outlasts an event that ends
    /// before that scene start.
    #[serde(default)]
    pub event_scene_zone: Option<u16>,
    /// Where a running event draws the player, apart from its own position.
    #[serde(default)]
    pub self_drawn_pos: Option<Position>,

    /// The zone whose model DAT the terrain comes from, when the 0x00A `MapNumber`
    /// names another zone than `zone_id`. Cleared on zone change.
    #[serde(default)]
    pub area_zone: Option<u16>,

    /// The sub-area interior an event opened (opcode 0x75 case 0), shown in
    /// place of its shell. Cleared with the scene map: by any 0x34 or 0x35
    /// scene start and by a zone change. Event end clears one without a scene map.
    #[serde(default)]
    pub event_scene_sub_area: Option<u16>,

    /// Looks an event gave its actors (opcode 0xB6 cases 1 to 0x0E and 0x16), by
    /// server id. The snapshot draws each in place of the server's look until the
    /// server sends that actor a look, removes it, or the zone changes. The event
    /// end drops none (docs/charts/npc-event-scene-map-at-end.md). The local
    /// player's ends by its own rule ([`Self::self_preview_held`]).
    #[serde(default)]
    pub event_looks: BTreeMap<u32, ffxi_proto::decode::LookData>,

    /// Set while the local player keeps an ended event's look and scale in
    /// [`Self::event_looks`] and [`Self::event_scales`].
    #[serde(skip)]
    pub self_preview_held: bool,

    /// Mounts a running event put its actors on (opcode 0x7E), by server id.
    /// `None` holds the actor off its server mount. Cleared by event end and
    /// zone change.
    #[serde(default)]
    pub event_mounts: BTreeMap<u32, Option<kuluu_snapshot::Mount>>,

    /// The server looks that 0xB6 cases 0 and 0x11 overwrote in [`Self::entities`], by
    /// server id. The overwrite outlasts the event, so an entry holds until the
    /// server sends the entity a look again, removes it, or the zone changes. A
    /// furnishing prop keeps the overwrite when the server repeats its look.
    #[serde(default)]
    pub overwritten_server_looks: BTreeMap<u32, ffxi_proto::decode::LookData>,

    /// Model scale percents a running event gave its actors (opcode 0xB6
    /// cases 0x0F and 0x17), by server id. Cleared by event end and zone change,
    /// except that the local player's stays with a held look.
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
    /// describes the zone currently loaded. An event's map load or return sets a
    /// present value to none.
    #[serde(default)]
    pub sub_area: Option<u16>,
    #[serde(default)]
    pub voyage: Option<kuluu_snapshot::Voyage>,

    #[serde(default)]
    pub mog_zone_flag: bool,

    /// The last zone-in carried the MYROOM login state (a Mog House or the
    /// Feretory). Cleared by a zone change.
    #[serde(default)]
    pub room_login: bool,
    /// [`kuluu_snapshot::SceneSnapshot::mog_house_music`].
    #[serde(default)]
    pub mog_house_music: bool,

    /// [`kuluu_snapshot::SceneSnapshot::moogle_menu_held`].
    #[serde(default)]
    pub moogle_menu_held: bool,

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

    /// Whether the player's own Mog House is open to visitors; `None` until a
    /// self 0x067 CharSync lands in the zone.
    #[serde(default)]
    pub mh_open: Option<bool>,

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

    /// The character's config word from the last s2c 0x0B4 or login
    /// ConfData. The solo Party rows and the own seek marker read it.
    #[serde(default)]
    pub config_word: Option<u32>,

    /// The party search language mask from the last s2c 0x0B4.
    #[serde(default)]
    pub party_languages: Option<u8>,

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
    /// Received party requests, newest last. It outlives a zone change and
    /// is cleared on disconnect; the reference's own retention is unobserved.
    pub party_requests: Vec<kuluu_snapshot::PartyRequestRow>,
    /// When each listed sender last asked, in [`process_monotonic_ms`] time.
    #[serde(skip)]
    pub party_request_times: Vec<(u32, u64)>,
    /// Who collects the treasure of the own party or the alliance.
    #[serde(default)]
    pub party_quartermaster: Option<String>,
    pub linkshell_roster: LinkshellRoster,
    /// The player search of this zone. A zone change or a disconnect drops it.
    #[serde(default)]
    pub player_search: PlayerSearch,
    #[serde(default)]
    pub player_comment: kuluu_snapshot::PlayerCommentView,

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
    /// A bid went out and its result has not arrived. A result held for its
    /// line counts as arrived.
    #[serde(default)]
    pub bid_unanswered: bool,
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

/// Which spinner the in-flight AH op renders ("Downloading data .." /
/// "Placing bid ..."). Unverified lead, untracked note auction-house.md: does
/// the reference show these strings for these ops?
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
/// That retail's catalog brackets these counts is unverified.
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
    /// A character's server sName; an NPC's or creature's name from the zone
    /// NPC-name DAT for `act_index`. Empty when that source has none, and then
    /// the viewer lists no row.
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
    /// Extdata bytes 0 and 1 (augment kind and sub-kind) of each equipped slot.
    #[serde(default = "default_check_equipped_augment_headers")]
    pub equipped_augment_headers: [[u8; 2]; EQUIPMENT_SLOTS],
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
    #[serde(default)]
    pub ballista: Option<kuluu_snapshot::CheckBallista>,
}

impl CheckResult {
    fn new(target_id: u32, act_index: u16) -> Self {
        Self {
            target_id,
            act_index,
            equipped: default_check_equipped(),
            equipped_augment_headers: default_check_equipped_augment_headers(),
            main_job: 0,
            sub_job: 0,
            main_job_lv: 0,
            sub_job_lv: 0,
            master_lv: 0,
            linkshell: String::new(),
            linkshell_icon: None,
            ballista: None,
        }
    }
}

fn default_check_equipped() -> [Option<u16>; EQUIPMENT_SLOTS] {
    [None; EQUIPMENT_SLOTS]
}

fn default_check_equipped_augment_headers() -> [[u8; 2]; EQUIPMENT_SLOTS] {
    [[0; 2]; EQUIPMENT_SLOTS]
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
    /// Most characters an event text-entry frame accepts, from the 0x71
    /// window limit clamped to 16. `None` for the Mog House recipient prompt.
    #[serde(default)]
    pub text_max_len: Option<u16>,
    /// The linkshell list window over `concierge_listing`.
    #[serde(default)]
    pub concierge_list: bool,
    /// The open zone window of an event.
    #[serde(default)]
    pub area_picker: Option<kuluu_snapshot::AreaPickList>,
    /// Grid presentation metadata for a choice frame (delivery-box 2x4 slot
    /// grid). Cells are row-major; each active cell maps back to an index in
    /// `choices`, so answering works identically to a plain list frame.
    /// Choices not referenced by any cell (recipient row, Close) render as
    /// ordinary list rows around the grid.
    #[serde(default)]
    pub grid: Option<DialogGrid>,
    /// Whether ESC may cancel this event (retail's CliEventCancelFlag; the VM's
    /// 0x42 disarms it in cutscenes that lock you in, 0x2E re-arms). Defaults to
    /// true so frames from an unknown producer stay cancellable.
    /// Retail's flag is unverified (research/XiEvents).
    #[serde(default = "cancel_armed_default")]
    pub cancel_armed: bool,
    /// The speaking entity's target index for this frame; `None` is a line the
    /// bytecode prints with no speaker (retail renders those headerless).
    /// That retail renders these headerless is unverified.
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
    /// Unverified lead: the retail timing is not paired.
    #[serde(default)]
    pub auto_advance: Option<u8>,
    /// Byte offset in `prompt` where the segment the frame just added starts;
    /// 0 for a frame that opens a message. The chat log takes the text from
    /// there on.
    #[serde(default)]
    pub appended_from: u32,
    /// The frame shows a segment after its message's first, so its chat line
    /// takes no speaker prefix.
    #[serde(default)]
    pub continues_message: bool,
    /// Where the event line asks to be drawn, from its entry's `0x02`/`0x03`
    /// codes; `None` keeps the default narration position.
    #[serde(default)]
    pub placement: Option<kuluu_snapshot::DialogPlacement>,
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
    /// The item data the event gives each item of `item_rows`; `None` for a row without any.
    /// Empty when no row has data.
    #[serde(default)]
    pub item_row_data: Vec<Option<kuluu_snapshot::EventItemData>>,
    /// The item the event's item-information card shows (opcode 0x93 and 0xCC
    /// cases 0, 1 and 3), or `None` when the card is closed.
    #[serde(default)]
    pub item_card: Option<u16>,
    #[serde(default)]
    pub maze_view: Option<kuluu_snapshot::MazeTabulaView>,
    /// For each choice row whose label carries an item tag, the item it names;
    /// `None` for a row without one. The query window draws that item's name
    /// in the item colour. Empty when no row has an item tag.
    #[serde(default)]
    pub choice_item_tags: Vec<Option<u16>>,
    /// The item a prompt's text names through an item tag, if any. The query
    /// window draws that item's name in the item colour. `None` when the
    /// prompt carries no item tag.
    #[serde(default)]
    pub prompt_item_tag: Option<u16>,
    /// For each choice row, the runs drawn in a text colour other than the
    /// default, as `{SetColor:n}` set them in the event string. Empty when no
    /// row has a coloured run; otherwise one entry per choice.
    #[serde(default)]
    pub choice_colors: Vec<Vec<kuluu_snapshot::ChoiceColorRun>>,
    /// The prompt runs drawn in a text colour other than the default, as
    /// `{SetColor:n}` set them in the event string. Empty when the prompt
    /// carries no coloured run.
    #[serde(default)]
    pub prompt_colors: Vec<kuluu_snapshot::ChoiceColorRun>,
    /// The chat-log message type of the event string, which colours the line
    /// the speech logs as. `None` when the entry carries none.
    #[serde(default)]
    pub log_mode: Option<std::num::NonZeroU8>,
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
    /// Bit 0x02 hides other player characters, bit 0x10 hides NPCs, mobs and
    /// pets that do not take part, and 0x8000 returns moved actors at the
    /// event's end.
    LocalMode {
        mode: u16,
    },
    /// The mode word the server sent with the running event (s2c 0x032, 0x033,
    /// 0x034 `Mode`, or 0x00A `EventMode`), kept beside the word of
    /// [`Self::LocalMode`].
    ServerMode {
        mode: u16,
    },
    /// An actor block of the event DAT lists the running event, so the actor
    /// `server_id` takes part in it. Bit 0x10 of the mode word spares it.
    EventParticipant {
        server_id: u32,
    },
    /// 0x20: write the event lock flag `CliEventUcFlag`; while it holds, the
    /// player's `CanIMove` is false. Unverified lead
    /// (research/XiEvents/OpCodes/0x0020.md,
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
    /// 0x34 or 0x35: the event shows its own scene map in place of the zone.
    /// `map` is the map number the operand reads: a zone id, or 744 for the
    /// roster map (docs/ancestry-moogle-scene-map-744-survey-131d-w221-20261206.json).
    SceneMapLoad {
        map: u16,
    },
    /// 0x34 or 0x35 selected the event's own zone: the zone map comes back.
    SceneMapRestore,
    /// 0x34 or 0x35, first pass: each actor gives up its model attachments
    /// and its event motions. The event actor flags stay.
    ActorAttachmentsReleased,
    /// 0x34 or 0x35, third pass, before the scene start: the scene camera
    /// framing goes back to its start state.
    SceneReset,
    /// 0x75 case 0: open the sub-area interior `sub_area`.
    SceneSubArea {
        sub_area: u16,
    },
    /// 0xAB subs 9 and 10: hold the Weather Effects factor at full, or release it.
    WeatherFactorHold {
        hold: bool,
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
    /// 0xAE subs 1 to 8: write one event-owned field of `actor`.
    ActorEventField {
        actor: CutsceneActor,
        change: kuluu_snapshot::ActorFieldChange,
    },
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
    /// Ease the body of `actor` to `heading`, in the units of [`Self::ActorFace`].
    ActorTurn {
        actor: CutsceneActor,
        heading: i32,
    },
    /// Turn `actor` to face `target`.
    ActorLookAt {
        actor: CutsceneActor,
        target: CutsceneActor,
        /// The event heading of the turn, in the VM's 4096-step full-circle units. The renderer
        /// turns the actor from the drawn positions instead.
        heading: Option<i32>,
        /// Whether an NPC that turns far enough plays its turn step.
        turn_step: bool,
    },
    /// Stop the routine that `key` names, or every routine.
    ActorStopAction {
        actor: CutsceneActor,
        key: Option<ffxi_event::FourCc>,
    },
    /// Make `key` the idle motion of `actor` and end its held or looping motion.
    ActorIdleMotion {
        actor: CutsceneActor,
        key: ffxi_event::FourCc,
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
    /// 0x30: keep the screen colour after the event ends, until the next event
    /// start, a zone change or session loss.
    PresentationKeep,
    /// 0xD9: raise the sound-effect concurrency limit, or restore it.
    SoundEffectLimit {
        raised: bool,
    },
    /// Set the ground speed `actor`'s locomotion clip is authored for, until the
    /// event ends. `speed` is the raw 0x91 operand.
    ActorAnimationSpeed {
        actor: CutsceneActor,
        speed: i32,
    },
    /// The server released the running event (s2c 0x052 case 2): a screen colour that
    /// already reached black stays after the event ends.
    ScreenColourHold,
    /// The event kept the door `actor` and ended: `status` becomes the door's server status.
    DoorStatusKept {
        actor: CutsceneActor,
        status: u8,
    },
    /// Seat the chase camera behind the player: opcode 0x46 sub 0, or (`at_end`) the end of
    /// an event whose mode words carry the return bit.
    CameraSeat {
        at_end: bool,
    },
    /// The server released the running event (s2c 0x052 case 2) while the script held the
    /// camera, which stays held.
    CameraKept,
    /// The script put the local player at the event ground position `x`, `z` without a walk.
    SelfPlaced {
        x: i32,
        z: i32,
    },
    /// 0xCC case 0x20: show the examine page of a key item, or close it with `None`.
    KeyItemView {
        id: Option<u16>,
    },
    /// 0xB4 cases 2 and 3: show a name and a gauge in the target window, or close it.
    TargetGauge {
        gauge: Option<kuluu_snapshot::EventTargetGauge>,
    },
    /// 0xAB case 0x11: the event end rebuilds every actor model but the own player's.
    ActorModelsReleased,
}

/// Number of music slots [`AgentEvent::MusicVolumeChanged::slot`] can name
/// (vendor/server/data/enums/music_slot.yaml `MusicSlot`, ZoneDay..Fishing).
/// A slot volume is the level a track starts at. The 0x5D event opcode names
/// no slot: it changes the stream that plays
/// ([`kuluu_snapshot::MUSIC_LIVE_STREAM_SLOT`]).
pub const MUSIC_SLOT_COUNT: u8 = 8;

/// Wares an NPC shop can hold. The reference client's shop table is a fixed
/// 80-entry array (docs/census/packet-handlers.json, 0x03C), and the server
/// fills it 19 rows at a time.
pub const SHOP_TABLE_CAPACITY: usize = 80;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShopState {
    /// `ShopItemOffsetIndex` of the most recent s2c 0x03C
    /// (vendor/server/src/map/packets/s2c/0x03c_shop_list.cpp). Rows go into
    /// the table by their own `ShopIndex` byte, not by this offset, so pages
    /// may arrive in any order.
    pub offset_index: u16,
    /// Stock in `ShopIndex` order. s2c 0x040 SHOP_CLOSE keeps the rows while
    /// the window pops back to its Buy/Sell picker.
    pub items: Vec<ShopItem>,

    /// Incremented by each s2c 0x040 SHOP_CLOSE. The window returns to its
    /// Buy/Sell picker once per change; a later Buy selection shows the rows
    /// again (paired trial implement-846d-w4, S5).
    #[serde(default)]
    pub list_reset: u32,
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
    /// The raw lock flag of s2c 0x01F / 0x020.
    #[serde(default)]
    pub lock_flg: u8,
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

/// The extra item help line an item's exdata gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExdataHelpLine {
    pub line: String,
    /// The item DAT type the line belongs to; `None` when the decoder already
    /// chose the item.
    pub item_type: Option<u8>,
    /// The line draws in grey.
    pub greyed: bool,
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
        #[serde(default)]
        lock_flg: u8,
    },

    /// The extdata layout of a furnishing in this slot; `None` when it is
    /// not placed.
    FurnishingChanged {
        index: u8,
        item_no: u16,
        placement: Option<kuluu_snapshot::FurnishingPlacement>,
    },

    /// The look of the mannequin in this slot, from s2c 0x026.
    MannequinLook {
        index: u8,
        words: [u16; 9],
    },

    /// Equipment detail fields from an authoritative ITEM_ATTR for this slot.
    #[serde(rename = "augments_changed")]
    EquipmentDetailChanged {
        index: u8,
        item_no: u16,
        words: Option<[u16; 5]>,
        #[serde(default)]
        escutcheon: Option<kuluu_snapshot::EscutcheonProgress>,
        /// The leading extdata bytes of an item with an augment header (kinds 2
        /// and 3) or an extdata detail of its own.
        #[serde(default)]
        augment_header: Option<[u8; 12]>,
        /// The item help's extra line, from the item's exdata.
        #[serde(default)]
        help_line: Option<ExdataHelpLine>,
        /// The names the item is signed with, from its exdata.
        #[serde(default)]
        signature: Option<kuluu_snapshot::ItemSignatureNames>,
    },

    /// The extdata of a Maze Tabula from an authoritative ITEM_ATTR for this
    /// slot.
    MazeTabulaChanged {
        index: u8,
        item_no: u16,
        exdata: [u8; 24],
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
    /// That retail sends it before Get is unverified.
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
    /// Refusals with the menu error sound since the box opened
    /// ([`crate::delivery_box::refusal_is_audible`]).
    pub audible_refusals: u32,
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

    /// The member is the Level Sync designee (`GAttr.LevelSyncFlg` of 0x0DD).
    #[serde(default)]
    pub is_level_sync: bool,

    #[serde(default)]
    pub in_mog_house: bool,
}

/// The ribbon icons and expiries. The ids come from the s2c 0x037 slots, and a
/// timer shows only when 0x063 type 9 has the same id in the same slot. The
/// server packs an id of 768 or more as id - 256 in 0x037, so its icon has no
/// timer (docs/status-ribbon-icon-source-implement-1462-w49-20261222.json).
fn status_ribbon(effects: &[Option<u16>; 32], timers: &[(u16, u32)]) -> (Vec<u16>, Vec<u32>) {
    effects
        .iter()
        .enumerate()
        .filter_map(|(slot, effect)| {
            let id = effect.filter(|&id| id != 0)?;
            let expiry = timers
                .get(slot)
                .filter(|&&(timer_id, _)| timer_id == id)
                .map_or(0, |&(_, expiry)| expiry);
            Some((id, expiry))
        })
        .unzip()
}

impl SessionState {
    /// Keeps [`Self::furnishings`] in step with the container slots.
    fn apply_furnishing_update(&mut self, container: u8, update: &InventoryUpdate) {
        let in_slot = |p: &kuluu_snapshot::FurnishingPlacement, slot: u8| {
            p.container == container && p.slot == slot
        };
        match update {
            InventoryUpdate::Capacities { .. }
            | InventoryUpdate::EquipmentDetailChanged { .. }
            | InventoryUpdate::MazeTabulaChanged { .. } => {}
            InventoryUpdate::MannequinLook { index, words } => {
                self.mannequin_looks
                    .retain(|&(c, s, _)| (c, s) != (container, *index));
                self.mannequin_looks.push((container, *index, *words));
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

    /// Keeps [`Self::maze_tabulae`] in step with the container slots.
    fn apply_maze_tabula_update(&mut self, container: u8, update: &InventoryUpdate) {
        let in_slot = |t: &kuluu_snapshot::MazeTabulaItem, index: u8| {
            t.container == container && t.index == index
        };
        match update {
            InventoryUpdate::SlotChanged { slot } => {
                let kept = slot.quantity != 0;
                self.maze_tabulae
                    .retain(|t| !in_slot(t, slot.index) || (kept && t.item_no == slot.item_no));
            }
            InventoryUpdate::QuantityChanged {
                index, quantity: 0, ..
            } => self.maze_tabulae.retain(|t| !in_slot(t, *index)),
            InventoryUpdate::MazeTabulaChanged {
                index,
                item_no,
                exdata,
            } => {
                self.maze_tabulae.retain(|t| !in_slot(t, *index));
                let at = self
                    .maze_tabulae
                    .partition_point(|t| (t.container, t.index) < (container, *index));
                self.maze_tabulae.insert(
                    at,
                    kuluu_snapshot::MazeTabulaItem {
                        container,
                        index: *index,
                        item_no: *item_no,
                        exdata: *exdata,
                    },
                );
            }
            _ => {}
        }
    }

    /// A Say, Tell, Shout or Yell from a listed player leaves no log line.
    fn blacklisted_speaker(&self, line: &ChatLine) -> bool {
        matches!(
            line.channel,
            ChatChannel::Say | ChatChannel::Tell | ChatChannel::Shout | ChatChannel::Yell
        ) && {
            // A yell's sender carries its area: "Name[SSandOria]".
            self.blacklist_names(line.sender.split('[').next().unwrap_or_default())
        }
    }

    fn blacklist_names(&self, name: &str) -> bool {
        self.blacklist
            .iter()
            .any(|entry| entry.name.eq_ignore_ascii_case(name))
    }

    /// The one append path for chat, so `chat_dropped` cannot drift from the
    /// evictions that make it true.
    pub fn push_chat(&mut self, line: ChatLine) {
        self.chat.push(line);
        let drop = chat_history_excess(self.chat.len());
        if drop > 0 {
            self.chat.drop_oldest(drop);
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
    /// Whether the local player's K.O. has arrived: the home point timer, a zero HP
    /// in the own party row, or a defeated status byte.
    pub fn self_knocked_out(&self) -> bool {
        self.death_homepoint_secs.is_some()
            || self
                .party
                .iter()
                .any(|m| Some(m.id) == self.char_id && m.hp_pct == 0)
            || ffxi_proto::decode::animation::is_defeated(self.self_server_status)
    }

    /// Whether the K.O. presentation waits for the event end. The reference keeps the
    /// character standing and opens the K.O. window after the last page
    /// (docs/interaction-pairs-paired-observations-survey-131d-w370-20261208.json).
    pub fn event_ko_deferred(&self) -> bool {
        self.event_active && self.event_ko_deferrable
    }

    /// The status byte the renderer draws: a K.O. byte is held back while it is deferred.
    pub fn presented_server_status(&self) -> u8 {
        if self.event_ko_deferred()
            && ffxi_proto::decode::animation::is_defeated(self.self_server_status)
        {
            ffxi_proto::decode::animation::NONE
        } else {
            self.self_server_status
        }
    }

    /// Show the weather that arrived during the event.
    fn apply_pending_weather(&mut self) -> bool {
        let Some((weather, minutes)) = self.pending_weather.take() else {
            return false;
        };
        self.current_weather = Some(weather);
        self.current_weather_transition_minutes = minutes;
        self.weather_requests = self.weather_requests.wrapping_add(1);
        true
    }

    /// NPC dialogue, vendor stock, and the owned pet's target index belong to
    /// one map connection; a zone change or disconnect ends them. The pet
    /// returns with the next authoritative owner sync. Placed furnishings and
    /// the room login end with it too.
    fn clear_zone_scoped_interactions(&mut self) -> bool {
        // The server sends the safes again at every zone-in, and a Mog House
        // visitor gets only the host's placed items, in other slots. Placements
        // kept from the zone left would mix the two rooms (LSB charutils
        // SendInventory).
        let furnished = !std::mem::take(&mut self.furnishings).is_empty();
        let trade = &self.player_trade;
        let changed = furnished
            || self.dialog.is_some()
            || self.fish_ranking.is_some()
            || self.chocobet.is_some()
            || self.player_search != PlayerSearch::Idle
            || self.shop.is_some()
            || self.self_conflict != Default::default()
            || self.ballista_gauges.is_some()
            || !self.geo_indi.is_empty()
            || !self.chocobo_mounts.is_empty()
            || !self.model_radii.is_empty()
            || trade.partner.is_some()
            || trade.request_from.is_some();
        let changed = self.clear_event_actor_overrides() | changed;
        let changed = self.clear_pet_ownership() | changed;
        let changed = std::mem::take(&mut self.room_login) | changed;
        let changed = std::mem::take(&mut self.mog_house_music) | changed;
        let changed = std::mem::take(&mut self.moogle_menu_held) | changed;
        self.control_lock_kept = false;
        let changed = (std::mem::take(&mut self.control_lock) != Default::default()) | changed;
        let changed = self.event_wind.take().is_some()
            | self.event_weather.take().is_some()
            | !self.event_actor_flags.is_empty()
            | (std::mem::take(&mut self.objective) != kuluu_snapshot::ObjectiveView::default())
            | changed;
        self.event_actor_flags.clear();
        self.overwritten_server_looks.clear();
        self.dialog = None;
        let changed = self.event_text_roll.take().is_some() | changed;
        self.fish_ranking = None;
        self.chocobet = None;
        // The search answers a query of the zone being left.
        self.player_search = PlayerSearch::Idle;
        self.shop = None;
        self.self_conflict = Default::default();
        self.ballista_gauges = None;
        self.geo_indi.clear();
        self.chocobo_mounts.clear();
        self.model_radii.clear();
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

    /// Drops every look, mount and scale that events gave their actors.
    fn clear_event_actor_overrides(&mut self) -> bool {
        let changed = !self.event_looks.is_empty()
            || !self.event_mounts.is_empty()
            || !self.event_scales.is_empty();
        self.event_looks.clear();
        self.event_mounts.clear();
        self.event_scales.clear();
        self.self_preview_held = false;
        changed
    }

    /// Ends the mounts and scales of an event. Every actor keeps its event look, and the
    /// local player keeps its scale with it, until the server next sends the actor's model.
    ///
    /// In the pinned client the event's look cue writes the actor's own look, and the event
    /// end does not write it, so a server look is what replaces it
    /// (docs/charts/npc-event-scene-map-at-end.md). Two Ancestry Moogle Exit runs agree for
    /// the local player: the model changed back just after the next own 0x00D with the model
    /// block (docs/ancestry-moogle-exit-model-trigger-implement-084c-w765-20261226.json).
    fn end_event_actor_overrides(&mut self) -> bool {
        let held_self = self.char_id.filter(|id| self.event_looks.contains_key(id));
        let scales = self.event_scales.len();
        self.event_scales.retain(|&id, _| Some(id) == held_self);
        let changed = !self.event_mounts.is_empty() || self.event_scales.len() != scales;
        self.event_mounts.clear();
        self.self_preview_held = held_self.is_some();
        changed
    }

    /// Drops the event look of another actor when `event` brings its server look or removes
    /// it. Both write the same look in the pinned client, so the later write holds, during an
    /// event too.
    fn settle_event_look(&mut self, event: &AgentEvent) -> bool {
        let id = match event {
            AgentEvent::EntityUpserted { entity, .. } if entity.look.is_some() => entity.id,
            AgentEvent::EntityRemoved { id } => *id,
            _ => return false,
        };
        self.char_id != Some(id) && self.event_looks.remove(&id).is_some()
    }

    /// Drops the look and scale held over from an ended event.
    fn release_self_preview(&mut self) -> bool {
        if !std::mem::take(&mut self.self_preview_held) {
            return false;
        }
        let Some(id) = self.char_id else {
            return false;
        };
        let look = self.event_looks.remove(&id).is_some();
        let scale = self.event_scales.remove(&id).is_some();
        look || scale
    }

    /// Ends the hold when `event` is the local player's next model update. The
    /// own appearance record (s2c 0x051) is one too: the pinned client writes it
    /// to the same look fields.
    fn settle_self_preview(&mut self, event: &AgentEvent) -> bool {
        // A look is present only when the update carries the model block.
        let own_model = match event {
            AgentEvent::EntityUpserted { entity, .. } => {
                Some(entity.id) == self.char_id && entity.look.is_some()
            }
            AgentEvent::SelfLookUpdated { .. } => true,
            _ => false,
        };
        own_model && self.release_self_preview()
    }

    /// Whether the server's own status puts the entity on a mount.
    fn server_mounted(&self, id: u32) -> bool {
        self.entity_index
            .get(&id)
            .and_then(|&index| self.entities.get(index))
            .is_some_and(|entity| {
                crate::wire_translate::entity_to_wire(entity)
                    .mount
                    .is_some()
            })
    }

    /// The server id an event actor names, or `None` before the local
    /// player's id is known.
    fn event_actor_id(&self, actor: CutsceneActor) -> Option<u32> {
        match actor {
            CutsceneActor::LocalPlayer => self.char_id.filter(|&id| id != 0),
            CutsceneActor::Entity { server_id } => Some(server_id),
        }
    }

    /// Drops the Records of Eminence log, currencies and completed set. The
    /// server resends all three after a zone change or login.
    fn clear_roe(&mut self) {
        self.roe_active_log = None;
        self.roe = Default::default();
    }

    /// Sets `roe.ready` once the currencies, the log and the last completed
    /// page have all arrived.
    fn refresh_roe_ready(&mut self) {
        self.roe.ready = self.roe.currencies.is_some()
            && self.roe_active_log.is_some()
            && self.roe.completed_ready;
    }

    /// Copies one completed-set page into place. Page 3 completes the set and
    /// page 0 starts a new one, as the reference does. Returns whether the
    /// state changed.
    fn apply_roe_completed_page(&mut self, page: u16, bits: &[u8]) -> bool {
        use kuluu_snapshot::RoeState;
        const PAGE_BYTES: usize = RoeState::COMPLETED_BYTES / 4;
        if page >= 4 || bits.len() != PAGE_BYTES {
            return false;
        }
        let before = self.roe.clone();
        if self.roe.completed.len() != RoeState::COMPLETED_BYTES {
            self.roe.completed = vec![0; RoeState::COMPLETED_BYTES];
        }
        let start = usize::from(page) * PAGE_BYTES;
        self.roe.completed[start..start + PAGE_BYTES].copy_from_slice(bits);
        if page == 0 {
            self.roe.completed_ready = false;
        }
        if page == 3 {
            self.roe.completed_ready = true;
        }
        self.refresh_roe_ready();
        self.roe != before
    }

    /// Rebuild the ribbon after either status packet. Without a CHAR_STATUS
    /// receipt in this zone the last ribbon stays.
    fn refresh_status_icons(&mut self) -> bool {
        let Some(effects) = &self.received_self_status_effects else {
            return false;
        };
        let (icons, expiries) = status_ribbon(effects, &self.status_timer_slots);
        let changed = self.status_icons != icons || self.status_icon_expiries != expiries;
        self.status_icons = icons;
        self.status_icon_expiries = expiries;
        changed
    }

    fn clear_spell_recasts(&mut self) -> bool {
        // Keep the epoch floor after clear, including same-zone replacement and self removal.
        self.spell_recast_version.1 = u64::MAX;
        self.spell_recasts.take().is_some()
    }

    fn clear_party_status_effects(&mut self) -> bool {
        !std::mem::take(&mut self.party_status_effects).is_empty()
    }

    /// Drops the costume model with it: the Costume effect of the actor being left ends too.
    fn clear_self_effect_receipt(&mut self) -> bool {
        let costume_cleared = self.set_self_costume(0);
        self.received_self_status_effects.take().is_some() | costume_cleared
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
        let merit_cleared = self.progression.merit.take().is_some();
        let changed = automaton_cleared
            || monstrosity_cleared
            || merit_cleared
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
        let settled = self.self_preview_held && self.settle_self_preview(event);
        let settled = self.settle_event_look(event) || settled;
        let chat_changed = self.fold_chat_sources(event);
        let blue_changed = self.fold_blue_magic_sources(event);
        self.apply_base_event(event) || chat_changed || blue_changed || settled
    }

    fn apply_base_event(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::Connected { .. }
            | AgentEvent::StageChanged { .. }
            | AgentEvent::ZoneChanged { .. }
            | AgentEvent::Disconnected { .. }
            | AgentEvent::Reconnected { .. }
            | AgentEvent::Error { .. } => self.apply_session_event(event),
            AgentEvent::SelfChatSource { .. }
            | AgentEvent::SelfBlueMagicSource { .. }
            | AgentEvent::BlueMagicContextStarted { .. }
            | AgentEvent::BlueMagicContextEnded { .. }
            | AgentEvent::ZoneLineEntered { .. }
            | AgentEvent::ZoneLineRefused
            | AgentEvent::SubAreaDropped
            | AgentEvent::MapGroupMember { .. }
            | AgentEvent::MogHouseExitRequested
            | AgentEvent::GmTellPrompt { .. }
            | AgentEvent::EquipSetChecked { .. }
            | AgentEvent::RequestRefused { .. }
            | AgentEvent::ChatLine { .. }
            | AgentEvent::LogoutCountdown { .. }
            | AgentEvent::LogoutCountdownCancelled
            | AgentEvent::Diagnostics { .. }
            | AgentEvent::NetStats { .. }
            | AgentEvent::SetFps { .. }
            | AgentEvent::ReactorGoalChanged { .. }
            | AgentEvent::VoyageSynced { .. }
            | AgentEvent::RoomLogin
            | AgentEvent::MogHouseMusic
            | AgentEvent::SubAreaSynced { .. }
            | AgentEvent::ArrivalEntitiesAwaited { .. }
            | AgentEvent::MoogleMenuHeld { .. }
            | AgentEvent::ZoneAreaSynced { .. }
            | AgentEvent::WeatherUpdated { .. }
            | AgentEvent::StyleLockSet { .. }
            | AgentEvent::LowHp { .. }
            | AgentEvent::PartyMemberLowHp { .. }
            | AgentEvent::EngagedBy { .. }
            | AgentEvent::TellReceived { .. }
            | AgentEvent::PartyCallCue { .. }
            | AgentEvent::SceneSummary { .. }
            | AgentEvent::EntityList { .. }
            | AgentEvent::ActionStarted { .. }
            | AgentEvent::EntityEmoted { .. }
            | AgentEvent::EntityJumped { .. }
            | AgentEvent::ActorNameRewritten { .. }
            | AgentEvent::HumanInControl { .. }
            | AgentEvent::HumanReleased
            | AgentEvent::MusicChanged { .. }
            | AgentEvent::MusicVolumeChanged { .. }
            | AgentEvent::EventSoundVolume { .. }
            | AgentEvent::EventMusicRestart
            | AgentEvent::ItemNamesLookedUp { .. }
            | AgentEvent::LevelUp { .. }
            | AgentEvent::MessageSound { .. }
            | AgentEvent::SkillLevelUp { .. }
            | AgentEvent::EngageRefused { .. }
            | AgentEvent::Knockbacks { .. }
            | AgentEvent::FollowUpSwings { .. }
            | AgentEvent::ActionTargets { .. }
            | AgentEvent::ResultReactions { .. }
            | AgentEvent::AdditionalEffect(..)
            | AgentEvent::CombatPopups { .. }
            | AgentEvent::VanaTimeSynced { .. }
            | AgentEvent::ZoneRoutineStart { .. }
            | AgentEvent::ActorRoutineStart { .. }
            | AgentEvent::ActorPop { .. }
            | AgentEvent::ChocoboDigStart { .. }
            | AgentEvent::MagicRoutineStart { .. }
            | AgentEvent::SynthesisEffectStart { .. }
            | AgentEvent::JobChangeEffectStart { .. }
            | AgentEvent::MoogleJobMenuOpened
            | AgentEvent::DeathTimerUpdated { .. }
            | AgentEvent::PlayTimeSynced { .. }
            | AgentEvent::BlacklistListed { .. }
            | AgentEvent::ConciergeListed { .. }
            | AgentEvent::BlacklistRequested { .. }
            | AgentEvent::BlacklistAnswered { .. }
            | AgentEvent::DeathMenuUpdated { .. }
            | AgentEvent::ObjectiveUtilityReceived { .. }
            | AgentEvent::ChatFilterWordsReceived { .. }
            | AgentEvent::ConfigWordReceived { .. }
            | AgentEvent::GmAnswerReceived { .. }
            | AgentEvent::PartyLanguagesReceived { .. }
            | AgentEvent::SearchCommentUpdated { .. } => self.apply_client_event(event),
            AgentEvent::EntityUpserted { .. }
            | AgentEvent::EntityRemoved { .. }
            | AgentEvent::GeoIndiUpdated { .. }
            | AgentEvent::ActorChocoboMountUpdated { .. }
            | AgentEvent::ActorModelRadiusReceived { .. }
            | AgentEvent::NameExtractionMiss { .. } => self.apply_entity_event(event),
            AgentEvent::EntityPetSet { .. }
            | AgentEvent::EntityMasterSet { .. }
            | AgentEvent::OwnPetSynced { .. } => self.apply_pet_ownership(event),
            AgentEvent::EntityPatched { .. }
            | AgentEvent::ActorLevelSyncUpdated { .. }
            | AgentEvent::PositionChanged { .. }
            | AgentEvent::SelfDrawnPositionChanged { .. }
            | AgentEvent::ForcedMove { .. }
            | AgentEvent::TargetChanged { .. }
            | AgentEvent::VisibilityListReplaced { .. } => self.apply_position_event(event),
            AgentEvent::PartyInvitation { .. }
            | AgentEvent::PartyTableReset { .. }
            | AgentEvent::PartyMemberUpdated { .. }
            | AgentEvent::PartyListReceived { .. }
            | AgentEvent::PartyMemberAdded { .. }
            | AgentEvent::PartyGroupId { .. }
            | AgentEvent::PartyStatusEffectsUpdated { .. }
            | AgentEvent::PartyMemberListRequested
            | AgentEvent::LinkshellMessage { .. }
            | AgentEvent::PartyMemberListResults { .. }
            | AgentEvent::PartyMemberListUnavailable { .. } => self.apply_party_event(event),
            AgentEvent::PartyRequestReceived { .. }
            | AgentEvent::PartyRequestStopped { .. }
            | AgentEvent::PartyRequestsRemoved { .. } => {
                self.apply_party_requests(event, process_monotonic_ms())
            }
            AgentEvent::PartyQuartermasterChanged { name } => {
                let changed = self.party_quartermaster != *name;
                self.party_quartermaster.clone_from(name);
                changed
            }
            AgentEvent::TradeRequested { .. }
            | AgentEvent::TradeResult { .. }
            | AgentEvent::TradeLeft
            | AgentEvent::TradeSlot { .. }
            | AgentEvent::LinkshellRosterRequested { .. }
            | AgentEvent::LinkshellRosterResults { .. }
            | AgentEvent::LinkshellRosterUnavailable { .. }
            | AgentEvent::ZonesVisitedReceived { .. }
            | AgentEvent::PlayerSearchRequested { .. }
            | AgentEvent::PlayerSearchResults { .. }
            | AgentEvent::PlayerSearchUnavailable { .. }
            | AgentEvent::PlayerCommentReceived { .. } => self.apply_social_event(event),
            AgentEvent::CharStatsUpdated { .. }
            | AgentEvent::SkillsUpdated { .. }
            | AgentEvent::SynthesisResultReceived { .. }
            | AgentEvent::ConquestUpdated { .. }
            | AgentEvent::CampaignInfluenceReceived { .. }
            | AgentEvent::ColonizationReceived { .. }
            | AgentEvent::UnityEvaluationReceived { .. }
            | AgentEvent::UnityRankingReceived { .. }
            | AgentEvent::MeritBalancesReceived { .. }
            | AgentEvent::MeritLevelsReceived { .. }
            | AgentEvent::JobPointLevelsReceived { .. }
            | AgentEvent::AlterEgoPointsReceived { .. }
            | AgentEvent::CelestiteTableReceived { .. }
            | AgentEvent::MapMarkerMasksReceived { .. }
            | AgentEvent::MazeUnlocksReceived(_)
            | AgentEvent::JobPointBalancesReceived { .. }
            | AgentEvent::RoeActiveLogReceived { .. }
            | AgentEvent::QuestLogReceived { .. }
            | AgentEvent::MissionLogReceived(_)
            | AgentEvent::RoeCurrenciesReceived { .. }
            | AgentEvent::RoeCompletedPageReceived { .. }
            | AgentEvent::CurrenciesUpdated { .. }
            | AgentEvent::StatusTimerSlotsReceived { .. }
            | AgentEvent::StatusIconsUpdated { .. }
            | AgentEvent::AbilityRecastsUpdated { .. }
            | AgentEvent::JobInfoUpdated { .. }
            | AgentEvent::MonstrosityRecordReceived { .. }
            | AgentEvent::MonstrosityMiscReceived { .. }
            | AgentEvent::MonstrosityNameReceived { .. }
            | AgentEvent::MonstrosityPartyNameReceived { .. }
            | AgentEvent::SelfAutomatonUpdated { .. }
            | AgentEvent::MogHouse2fUnlockUpdated { .. }
            | AgentEvent::MogHouseGuestUpdated { .. }
            | AgentEvent::MogHouseOpenUpdated { .. }
            | AgentEvent::StorageAccessUpdated { .. }
            | AgentEvent::MountsKnownUpdated { .. }
            | AgentEvent::SpellsKnownUpdated { .. }
            | AgentEvent::CommandDataUpdated { .. }
            | AgentEvent::KeyItemsUpdated { .. }
            | AgentEvent::SelfLookUpdated { .. }
            | AgentEvent::EmoteListUpdated { .. } => self.apply_character_event(event),
            AgentEvent::SpellRecastsUpdated { .. }
            | AgentEvent::SelfStatusEffectsReceived { .. }
            | AgentEvent::SelfLoginFormReceived { .. }
            | AgentEvent::SelfCliStatusJobsReceived { .. }
            | AgentEvent::SelfAbilityRecastsReceived { .. }
            | AgentEvent::SelfJobSupplementReceived { .. }
            | AgentEvent::SelfCliStatusMainJobReceived { .. }
            | AgentEvent::SelfServerStatus { .. }
            | AgentEvent::SelfFrozenUpdated { .. }
            | AgentEvent::SelfCharmedUpdated { .. }
            | AgentEvent::SelfHideFlagUpdated { .. }
            | AgentEvent::SelfCostumeUpdated { .. }
            | AgentEvent::SelfChocoboIndex { .. }
            | AgentEvent::SelfChocoboPropertiesReceived { .. }
            | AgentEvent::SelfConflictUpdated { .. }
            | AgentEvent::BallistaGaugesReceived { .. }
            | AgentEvent::CsMountArmed { .. }
            | AgentEvent::CsChocoboParts { .. }
            | AgentEvent::SelfCastStarted { .. }
            | AgentEvent::SelfCastProgress { .. }
            | AgentEvent::SelfCastEnded { .. } => self.apply_self_status_event(event),
            AgentEvent::InventoryReady
            | AgentEvent::InventoryUpdated { .. }
            | AgentEvent::DeliveryBoxUpdated { .. }
            | AgentEvent::EquipUpdated { .. }
            | AgentEvent::EquipCleared
            | AgentEvent::TreasurePoolUpdated { .. }
            | AgentEvent::TreasurePoolCleared { .. }
            | AgentEvent::ShopUpdated { .. }
            | AgentEvent::ShopClosed
            | AgentEvent::ShopSellAppraisal { .. } => self.apply_inventory_event(event),
            AgentEvent::BazaarOpened { .. }
            | AgentEvent::BazaarItemReceived { .. }
            | AgentEvent::BazaarClosed { .. }
            | AgentEvent::BazaarBuyResult { .. }
            | AgentEvent::BazaarSoldToOther { .. }
            | AgentEvent::CheckEquipReceived { .. }
            | AgentEvent::CheckGeneralReceived { .. }
            | AgentEvent::CheckMessageReceived { .. }
            | AgentEvent::CheckCleared => self.apply_bazaar_check_event(event),
            AgentEvent::EventStart { .. }
            | AgentEvent::KeyRotated { .. }
            | AgentEvent::CutsceneStarted { .. }
            | AgentEvent::MapOpen { .. }
            | AgentEvent::MapMarkerPlaced { .. }
            | AgentEvent::MapMarkerRemoved { .. }
            | AgentEvent::MapPageLoaded { .. }
            | AgentEvent::MapViewSet(_)
            | AgentEvent::EventTimerSet { .. }
            | AgentEvent::EventQueryConfirmSet(_)
            | AgentEvent::EventTextRollChanged { .. }
            | AgentEvent::MapClosed
            | AgentEvent::EventActorPlaced { .. }
            | AgentEvent::EventActorModel { .. }
            | AgentEvent::TalkSent { .. }
            | AgentEvent::ControlReleased
            | AgentEvent::CutsceneCue { .. }
            | AgentEvent::EventActorFurnishing { .. }
            | AgentEvent::EventActorLook { .. }
            | AgentEvent::EventActorLookWord { .. }
            | AgentEvent::EventActorMount { .. }
            | AgentEvent::EventActorScale { .. }
            | AgentEvent::CutsceneEnded
            | AgentEvent::EventDialog { .. }
            | AgentEvent::FishRankingView { .. }
            | AgentEvent::ChocobetWindow { .. }
            | AgentEvent::ChocobetRefresh { .. }
            | AgentEvent::ChocobetToteboard { .. }
            | AgentEvent::ChocobetList { .. }
            | AgentEvent::EventCancelPolicyChanged { .. }
            | AgentEvent::DialogDismissed
            | AgentEvent::EventStatusReleased
            | AgentEvent::EventEnded => self.apply_event_scene_event(event),
            AgentEvent::FishingCast { .. }
            | AgentEvent::FishingServerPhase { .. }
            | AgentEvent::FishingEnded
            | AgentEvent::FishHookedSize { .. }
            | AgentEvent::FishHooked { .. }
            | AgentEvent::FishingPhaseChanged { .. }
            | AgentEvent::FishingFightStarted { .. }
            | AgentEvent::FishingProgress { .. }
            | AgentEvent::WidescanListStart
            | AgentEvent::WidescanEntryReceived { .. }
            | AgentEvent::WidescanListEnd
            | AgentEvent::WidescanTrackUpdated { .. }
            | AgentEvent::WidescanTrackStopped
            | AgentEvent::WidescanTrackRequested
            | AgentEvent::AuctionMenuOpened
            | AgentEvent::AuctionOpStarted { .. }
            | AgentEvent::AuctionBrowseResults { .. }
            | AgentEvent::AuctionHistoryResults { .. }
            | AgentEvent::AuctionHistoryPending
            | AgentEvent::AuctionHistoryUnavailable
            | AgentEvent::AuctionSearchFailed
            | AgentEvent::AuctionSellQuote { .. }
            | AgentEvent::AuctionSellRequested
            | AgentEvent::AuctionSellResult { .. }
            | AgentEvent::AuctionBidAnswered
            | AgentEvent::AuctionBidResult { .. }
            | AgentEvent::AuctionSalesStatusReset { .. }
            | AgentEvent::AuctionSalesSlot { .. }
            | AgentEvent::AuctionCancelResult { .. } => self.apply_activity_event(event),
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

/// The part of [`kuluu_snapshot::MissionLog`] one s2c 0x056 port carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissionLogUpdate {
    Current(kuluu_snapshot::MissionCurrent),
    Nations([u8; kuluu_snapshot::QUEST_AREA_BYTES]),
    AhtUrhganWings([u8; kuluu_snapshot::QUEST_AREA_BYTES]),
    Campaign {
        high: bool,
        bits: [u8; kuluu_snapshot::QUEST_AREA_BYTES],
    },
}

// `EventDialog` holds the dialog inline: boxing it changes every producer and
// consumer of the most frequent event, for no gain on the hot path.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    /// A sound effect that a shown message's `0x0E` cue requests, or the cancel of an event
    /// with no message window.
    MessageSound {
        se_id: u32,
    },
    /// An s2c 0x116: the checked pieces of the set in the equipment set editor.
    EquipSetChecked {
        pieces: [kuluu_snapshot::EquipSetPiece; kuluu_snapshot::EQUIP_SET_SLOTS],
    },
    /// The session did not send a request, and the player sees that: a request of the same
    /// packet id left under 1 s ago, or a `/vote` named a blacklisted player or came before
    /// the blacklist.
    RequestRefused {
        packet_id: u16,
    },
    /// An s2c 0x017 kind 0x0C prompt that offers at least one choice.
    GmTellPrompt {
        prompt: kuluu_snapshot::GmTellPrompt,
    },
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
    /// s2c 0x063 type 6: which map markers the character has registered.
    MapMarkerMasksReceived {
        words: [u32; ffxi_proto::map_marker_masks::MASK_WORDS],
    },
    /// An s2c 0x063 type 2 block: the Limit Point and Merit Point balances.
    MeritBalancesReceived {
        merit: ffxi_proto::progression::MeritBalances,
    },
    /// An s2c 0x08E table: the alter ego point balance, levels and costs.
    AlterEgoPointsReceived {
        points: Box<ffxi_proto::alter_ego::AlterEgoPoints>,
    },
    /// An s2c 0x08F table: owned Celestite and each type's slots.
    CelestiteTableReceived {
        table: Box<ffxi_proto::trust_ascension::CelestiteTable>,
    },
    /// An s2c 0x08C list: the level and next cost of some or all merits.
    MeritLevelsReceived {
        entries: Vec<ffxi_proto::progression::MeritEntry>,
    },
    /// An s2c 0x08D list: the level and next cost of some job point categories.
    JobPointLevelsReceived {
        entries: Vec<ffxi_proto::progression::JobPointEntry>,
    },
    /// An s2c 0x063 type 5 block: the Job Point balances of every job.
    JobPointBalancesReceived {
        points: Box<ffxi_proto::progression::JobPointBalances>,
    },
    /// The own Monstrosity name tokens of an s2c 0x037.
    MonstrosityNameReceived {
        tokens: [u8; 2],
    },
    /// The own monster name of an s2c 0x0DF; None while it wears none.
    MonstrosityPartyNameReceived {
        name: Option<ffxi_proto::monstrosity::PartyMonsterName>,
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
        /// An alliance invitation (s2c 0x0DC kind 5).
        #[serde(default)]
        alliance: bool,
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
    /// The 0x00A LOGIN carried the MYROOM login state, emitted right after the
    /// [`AgentEvent::ZoneChanged`] that clears it.
    RoomLogin,
    /// The 0x00A LOGIN asks for the Mog House song, emitted after the
    /// [`AgentEvent::ZoneChanged`] that clears it.
    MogHouseMusic,
    /// `SubMapNumber` out of 0x00A LOGIN, emitted right after the
    /// [`AgentEvent::ZoneChanged`] that clears it.
    SubAreaSynced {
        sub_area: Option<u16>,
    },
    /// The King NPCs that the arrival's fade-in still waits for, after the
    /// [`AgentEvent::ZoneChanged`] of a 0x00A with a `SendCount`.
    ArrivalEntitiesAwaited {
        remaining: u16,
    },
    /// The hold on the Moogle menu, the house commands and the storage windows after a job
    /// choice started or ended.
    MoogleMenuHeld {
        held: bool,
    },
    /// `MapNumber` out of 0x00A LOGIN when it names another zone's area than
    /// `ZoneNo`, emitted right after the [`AgentEvent::ZoneChanged`] that clears
    /// it. The terrain follows this; the dialog and NPC tables follow `ZoneNo`.
    ZoneAreaSynced {
        area_zone: u16,
    },
    PositionChanged {
        pos: Position,
    },
    /// A running event moved the drawn player, or `None` when the event no
    /// longer draws it apart from its position.
    SelfDrawnPositionChanged {
        pos: Option<Position>,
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
    /// s2c 0x056: one quest area's current or completed bits.
    QuestLogReceived {
        completed: bool,
        area: u8,
        bits: [u8; kuluu_snapshot::QUEST_AREA_BYTES],
    },
    /// s2c 0x056: one mission port.
    MissionLogReceived(MissionLogUpdate),
    /// s2c 0x111: the whole Records of Eminence log, in slot order.
    RoeActiveLogReceived {
        log: kuluu_snapshot::RoeActiveLog,
    },
    /// s2c 0x110: the Records of Eminence currency totals.
    RoeCurrenciesReceived {
        currencies: kuluu_snapshot::RoeCurrencies,
    },
    /// s2c 0x112: one 128-byte page (0 to 3) of the completed-objective bits.
    RoeCompletedPageReceived {
        page: u16,
        bits: Vec<u8>,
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

    /// The Level Sync icon bit of an actor's s2c 0x067 type-2 record.
    ActorLevelSyncUpdated {
        id: u32,
        level_sync: bool,
    },

    /// 0x068 PetSync is sent to the pet's owner only, so every one we receive
    /// describes our own pet: `Some` is the up variant carrying the pet's
    /// targid, name and vitals, `None` the despawn shape. The server redirects
    /// PET-flagged actions at this pet (vendor/server/src/map/ai/helpers/targetfind.cpp
    /// CTargetFind::getValidTarget TARGET_PET). `targid` repeats
    /// `pet.act_index` for consumers of the older event form.
    OwnPetSynced {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        targid: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pet: Option<kuluu_snapshot::PetState>,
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

    /// The Indi aura byte of one character, from s2c 0x037 for self or the 0x00D General
    /// block for another player. The aura shows while `active` is set.
    GeoIndiUpdated {
        id: u32,
        element: u8,
        size: u8,
        active: bool,
    },

    /// Another player's 0x00D General block with a chocobo index: the personal chocobo parts
    /// its words name, or `None` for a default look.
    ActorChocoboMountUpdated {
        id: u32,
        mount: Option<kuluu_snapshot::Mount>,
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
        /// Self BallistaInfo out of 0x037, the self counterpart of 0x0D's byte.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ballista_info: Option<u8>,
        /// The s2c 0x067/0x068 team word of the actor.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        team_word: Option<u32>,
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
        /// Self visible GM level out of 0x037 `Flags0.GmLevel`; it selects the
        /// GM colour and badge on the player's own nameplate.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gm_level: Option<u8>,
        /// Self GM-badge-hidden flag out of 0x037 `Flags1.GmIconFlag`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gm_icon: Option<bool>,
        /// Self invisible flag out of 0x037 `Flags1.InvisFlag`, the self
        /// counterpart of 0x0D's flag: GM hide or an Invisible effect.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        invis: Option<bool>,
        /// Self job-master display flag out of 0x037 `Flags4.JobMasterFlag`,
        /// the self counterpart of 0x0D's flag; it selects the three-star
        /// crown above the player's own nameplate.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        job_master_display: Option<bool>,
        /// Self bazaar flag out of 0x037 `Flags1.BazaarFlag`; it selects the bazaar sack on
        /// the player's own nameplate.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bazaar: Option<bool>,
        /// Self linkshell flag and pearl colour out of 0x037, the self counterpart of
        /// 0x0D's flag and `Flags2.r/g/b`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        linkshell: Option<(bool, [u8; 3])>,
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

    /// A Chocobet window opened (0xB4 0x0F/0x11), or closed with `None`.
    ChocobetWindow {
        window: Option<kuluu_snapshot::ChocobetView>,
    },
    /// The open odds board sent c2s 0x09B again; when it next will, 0 for never.
    ChocobetRefresh {
        refresh_ends_unix_ms: u64,
    },
    /// s2c 0x073: the open odds board's race and pair odds.
    ChocobetToteboard {
        race: kuluu_snapshot::ChocobetRace,
        odds: Vec<u16>,
    },
    /// s2c 0x074: one mode of the entrant list.
    ChocobetList {
        list: kuluu_snapshot::ChocobetListUpdate,
    },
    /// The Fish Ranking list window opened with its rows, or closed with `None`.
    FishRankingView {
        view: Option<kuluu_snapshot::FishRankingView>,
    },

    /// The running event's displayed frame is down again without the session
    /// ending: dismissal parked on a timed hold, or a pending tag awaits its
    /// ack. Retail clears CliEventMessOpenFlag when the player answers, so the
    /// box hides until the next [`AgentEvent::EventDialog`] reopens it —
    /// otherwise the dismissed line (and its advance hint) lingers over camera
    /// moves and holds.
    /// The retail flag behaviour is unverified (research/XiEvents).
    DialogDismissed,

    /// An event session opened. Distinct from [`AgentEvent::EventStart`],
    /// which also fires for client-local menus that run no script.
    CutsceneStarted {
        event_id: u32,
    },

    /// One staging cue the running event script emitted.
    /// A Talk action left for the server.
    TalkSent {
        target_id: u32,
    },
    /// s2c 0x052 mode 0 arrived with no server event running.
    ControlReleased,
    CutsceneCue {
        cue: CutsceneCue,
    },

    /// The event session closed and everything scoped to it reverts. Sent on
    /// every exit — script end, cancel, watchdog release, zone change,
    /// disconnect — because an event body routinely locks the camera and never
    /// unlocks it. Unverified lead: is the zone change the reference's teardown?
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

    /// An event script set the furnishing model of a prop (0xB6 case 0x11). The model stays
    /// until the server names a different one or removes the entity.
    EventActorFurnishing {
        id: u32,
        model: u16,
    },

    /// An event script gave an actor a whole PC look (0xB6 cases 0x0B and
    /// 0x16). It holds past the event, until the server sends the actor a look,
    /// removes it, or the zone changes.
    EventActorLook {
        actor: CutsceneActor,
        look: ffxi_proto::decode::LookData,
    },

    /// An event script wrote one word of the look an actor has (0xB6 cases 1
    /// to 0x0A), with the lifetime of [`AgentEvent::EventActorLook`].
    EventActorLookWord {
        actor: CutsceneActor,
        word: ffxi_proto::decode::LookWord,
        value: u16,
    },

    /// An event script put an NPC on a mount or took it off (0x7E). It holds
    /// until the event ends or the zone changes.
    EventActorMount {
        id: u32,
        mount: Option<kuluu_snapshot::Mount>,
    },

    /// An event script set an actor's model scale percent (0xB6 cases 0x0F
    /// and 0x17). It holds until the event ends or the zone changes; the local
    /// player's stays while its event look does.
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
    /// Where retail shows the quote is unverified here.
    ShopSellAppraisal {
        price: u32,
        item_index: u8,
        count: u32,
        #[serde(default)]
        item_no: u16,
    },

    /// Every s2c 0x063 type 9 slot, as [`SessionState::status_timer_slots`] holds it.
    StatusTimerSlotsReceived {
        slots: Vec<(u16, u32)>,
    },
    /// The earlier form of [`AgentEvent::StatusTimerSlotsReceived`], sent after it: the occupied
    /// slots alone. [`SessionState`] ignores it, because the ribbon takes its ids from
    /// [`AgentEvent::SelfStatusEffectsReceived`]. It stays because this vocabulary only grows.
    StatusIconsUpdated {
        icons: Vec<u16>,
        #[serde(default)]
        expiries: Vec<u32>,
    },

    AbilityRecastsUpdated {
        recasts: Vec<(u16, u32)>,
        #[serde(default)]
        charge_adjustments: Vec<(u16, i16)>,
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
    /// The self CharSync said whether the player's own Mog House is open to
    /// visitors, or the session sent the request that changes it.
    MogHouseOpenUpdated {
        open: bool,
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

    /// s2c 0x05B in a pop mode: `actor_id` is rebuilt, then starts its model's `routine`,
    /// `pop0` or `pop1`. The local player follows the same rule.
    ActorPop {
        actor_id: u32,
        routine: [u8; 4],
    },

    /// A job pick in the job grid of a Moogle starts the job-change effect on the local
    /// player. The session sends it with the c2s 0x100 request, not on the server reply.
    JobChangeEffectStart {
        player_id: u32,
    },

    /// The house Moogle's Change Jobs row opened the job chooser.
    MoogleJobMenuOpened,

    /// s2c 0x02F: play the dig motion on `actor_id` and its chocobo.
    ChocoboDigStart {
        actor_id: u32,
    },

    /// s2c 0x03A: play the cast animation effect file chosen by `kind` and `file_num` on
    /// `caster_id`, aimed at `target_id`.
    MagicRoutineStart {
        caster_id: u32,
        target_id: u32,
        kind: u8,
        file_num: u16,
    },

    /// s2c 0x030: the server started the element effect of a crafter's synthesis.
    SynthesisEffectStart {
        actor_id: u32,
        effect: i16,
        kind: i8,
        timer: u16,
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

    /// s2c 0x052 mode 1 arrived while an event was active: the player status reads 0
    /// from here, whatever event byte 0x037 still carries.
    EventStatusReleased,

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
        /// First result's resolution bits, for every category.
        #[serde(default)]
        first_resolution: Option<u8>,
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
    /// byte, `target_id` 0 when untargeted. An event's 0x6E emote sends the
    /// same event with `event_actor` set to the cue's actor, so the renderer
    /// reports the routine's end to the event's 0x99 wait; `None` for a 0x05A.
    EntityEmoted {
        actor_id: u32,
        actor_index: u16,
        target_id: u32,
        target_index: u16,
        emote_id: u16,
        param: u16,
        mode: u8,
        event_actor: Option<CutsceneActor>,
        /// Server ids of the alter egos a 0x05A names; 0 fills an unused entry.
        alter_egos: [u32; 5],
    },

    /// The named character jumps once: the player's own `/jump`, or s2c 0x11E JUMP.
    EntityJumped {
        actor_id: u32,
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

    /// GROUP_ATTR (s2c 0x0DF): one member's vitals. Without a name it creates no record,
    /// except the local player's own.
    PartyMemberUpdated {
        member: PartyMember,
    },

    /// GROUP_LIST (s2c 0x0DD). It fills the record that GROUP_TBL created and
    /// creates none, except the local player's own.
    PartyListReceived {
        member: PartyMember,
    },

    /// GROUP_LIST2 (s2c 0x0E2). It fills the record, or creates it.
    PartyMemberAdded {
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

    /// s2c 0x0CC: the linkshell message for the slot in `message`. It prints
    /// as the two linkshell message lines.
    LinkshellMessage {
        message: ffxi_proto::decode::LinkshellMessage,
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

    /// s2c 0x11D: `name` asked to join the party.
    PartyRequestReceived {
        id: u32,
        index: u16,
        name: String,
    },
    /// s2c 0x11D with status 1: `name` took the request to join back.
    PartyRequestStopped {
        name: String,
    },
    /// Another member collects the treasure, or nobody does.
    PartyQuartermasterChanged {
        name: Option<String>,
    },
    /// The search server sent a player's search comment.
    PlayerCommentReceived {
        comment: kuluu_snapshot::PlayerCommentView,
    },
    /// Received requests were dropped by the player: one, or all when `id` is
    /// `None`.
    PartyRequestsRemoved {
        id: Option<u32>,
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

    /// s2c 0x11B: the server set the Style Lock mode, true for Static. The
    /// session also sends false when a job change took the lock off.
    StyleLockSet {
        on: bool,
    },

    ForcedMove {
        mode: u8,
        target: Position,

        duration_ms: u32,
    },

    /// One member position from s2c 0x0A0.
    MapGroupMember {
        id: u32,
        zone: u16,
        pos: Vec3,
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

    /// s2c 0x05B/0x065 mode 7 for the own player: the sub-area interior goes.
    SubAreaDropped,

    SetFps {
        max: u32,
    },

    TellReceived {
        from: String,
        text: String,
    },

    /// A received party line's call token; see
    /// [`kuluu_snapshot::party_call_token`].
    PartyCallCue {
        variant: u8,
        kind: kuluu_snapshot::PartyCallKind,
        sender: String,
    },

    Reconnected {
        downtime_ms: u64,
    },

    SceneSummary {
        text: String,
    },

    /// The answer to [`AgentCommand::Entities`]: each entry as
    /// [`crate::entity_query::entity_json`] writes it, nearest first.
    EntityList {
        zone_id: Option<u16>,
        entities: Vec<serde_json::Value>,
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

    /// s2c 0x041: the Blacklist the server sends on zone-in.
    BlacklistListed {
        list: ffxi_proto::blacklist::BlacklistList,
    },

    /// s2c 0x048: a header or one packet of the recruitment list.
    ConciergeListed {
        packet: ffxi_proto::linkshell_concierge::ConciergePacket,
    },

    /// c2s 0x03D left for `op`; the next s2c 0x042 answers it.
    BlacklistRequested {
        op: ffxi_proto::blacklist::BlacklistOp,
    },

    /// s2c 0x042: the answer to the pending edit.
    BlacklistAnswered {
        result: ffxi_proto::blacklist::BlacklistResult,
    },

    /// The character's total play time in seconds, from s2c 0x00A `PlayTime`.
    PlayTimeSynced {
        seconds: u32,
    },

    /// s2c 0x0F9 `GP_SERV_COMMAND_RES`
    /// (vendor/server/src/map/packets/s2c/0x0f9_res.cpp): `None` restores the
    /// default home-point-only menu; `Some` offers Raise/Reraise or Tractor.
    DeathMenuUpdated {
        offer: Option<ffxi_proto::decode::DeathMenuOffer>,
    },

    /// s2c 0x075, the objective utility. `countdown_ends_unix_ms` is the local
    /// time its countdown reaches zero, read against the server clock at
    /// receipt.
    ObjectiveUtilityReceived {
        packet: Box<ffxi_proto::decode::ObjectiveUtility>,
        countdown_ends_unix_ms: u64,
    },

    MusicVolumeChanged {
        slot: u8,
        volume: u8,
        /// 60 Hz frames an event script's 0x5D takes to reach `volume`; 0 applies it at once.
        #[serde(default)]
        fade_frames: u16,
    },

    /// Event script 0x69/0x6A: take the sound groups named by `mask` to `permille` thousandths
    /// of the player's level over `fade_frames` 60 Hz frames; 0 applies it at once.
    EventSoundVolume {
        mask: u8,
        permille: u16,
        fade_frames: u16,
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

    /// Event script 0xA8 case 0: the zone's map page loads without a window.
    MapPageLoaded {
        map_id: u16,
    },

    /// Event script 0xB9: clear an event marker slot. `map_id` `None` means
    /// the event map that is open; a named zone also ends an open event map.
    MapMarkerRemoved {
        map_id: Option<u16>,
        slot: u16,
    },
    /// Event script 0xB4 case 0x14 on the open map window.
    MapViewSet(kuluu_snapshot::MapViewCommand),
    /// The event countdown window opens with `units` of 1/60 s left, or closes.
    EventTimerSet {
        units: Option<u32>,
    },
    /// Whether the event's selection window answers itself.
    EventQueryConfirmSet(kuluu_snapshot::QueryConfirm),
    /// The event opened, changed or closed its text roll (0x71 cases 0x50 to 0x55).
    EventTextRollChanged {
        roll: Option<kuluu_snapshot::EventTextRoll>,
    },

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

    /// The results after the first of one basic-attack s2c 0x028 on its primary target.
    FollowUpSwings {
        actor_id: u32,
        target_id: u32,
        swings: Vec<kuluu_snapshot::FollowUpSwing>,
    },

    /// Every target of one s2c 0x028 with its first result, or every result of a finish on one
    /// target. Sent only for more than one entry.
    ActionTargets {
        actor_id: u32,
        targets: Vec<kuluu_snapshot::ActionTargetResult>,
    },

    /// The add-effect and spikes kinds of every result on the primary target of one
    /// basic-attack or ranged-finish s2c 0x028 in which a result has one.
    ResultReactions {
        actor_id: u32,
        swings: Vec<kuluu_snapshot::ResultReaction>,
    },

    /// The first target's first result of one s2c 0x028 carried a non-zero add-effect kind.
    AdditionalEffect(AdditionalEffect),

    /// The results of one s2c 0x028 shown as floating text over their targets.
    CombatPopups {
        actor_id: u32,
        action_kind: u8,
        results: Vec<kuluu_snapshot::CombatPopupResult>,
    },

    /// A 0x037 GP_SERV_SERVERSTATUS carried a fishing-start status with this hook delay
    /// (seconds). Precedes the [`Self::SelfServerStatus`] of the same packet, so a reader
    /// can tell a change into the status from a repeat.
    FishingCast {
        hook_delay: u16,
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
    /// Self 0x037 `Flags1.FreezeFlag`.
    SelfFrozenUpdated {
        frozen: bool,
    },
    /// Self 0x037 `Flags1.CharmFlag`.
    SelfCharmedUpdated {
        charmed: bool,
    },
    /// Self 0x037 `Flags0.HideFlag`.
    SelfHideFlagUpdated {
        hide: bool,
    },
    /// The chocobo index of the own s2c 0x037, which the `/dig` rule reads.
    SelfChocoboIndex {
        index: u8,
    },
    /// The custom property words of the own s2c 0x067 type-2 record, zero while not mounted.
    SelfChocoboPropertiesReceived {
        properties: [u32; 2],
    },
    /// Self 0x037 Costume model id; 0 is no costume.
    SelfCostumeUpdated {
        model: u16,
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

    /// The colour and parts a 0x7E case 3 or 6 cue gave the local player's
    /// chocobo. It follows that cue's [`Self::CsMountArmed`] and lasts as long
    /// as the arm does.
    CsChocoboParts {
        race: u8,
        models: [u16; 5],
    },

    /// The reactor fishing machine's view phase (0..=6, see `ffxi_actor`'s `fishing_clip`),
    /// or `None` once fishing ends. This is what drives the self pose / HUD visibility.
    FishingPhaseChanged {
        phase: Option<u8>,
    },

    /// The fishing machine began the fight with these parameters. The HUD fish comes from
    /// here, not from [`Self::FishHooked`], which can arrive before a fight and again after
    /// one has started.
    FishingFightStarted {
        params: FishParams,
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
        /// The augment kind and sub-kind of each entry of `items`, in the same order. An entry
        /// past the end has no augment.
        #[serde(default)]
        augment_headers: Vec<[u8; 2]>,
    },

    ChatFilterWordsReceived {
        words: [u32; 2],
    },

    /// The session's own search comment lines changed.
    SearchCommentUpdated {
        lines: [String; 3],
    },

    /// The character's config word from login ConfData or s2c 0x0B4.
    ConfigWordReceived {
        word: u32,
    },

    /// A GM's answer to a call, whole (s2c 0x0B6).
    GmAnswerReceived {
        id: u32,
        text: String,
    },

    /// The party search language mask from s2c 0x0B4.
    PartyLanguagesReceived {
        mask: u8,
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
        #[serde(default)]
        ballista: Option<kuluu_snapshot::CheckBallista>,
    },

    /// s2c 0x0CA INSPECT_MESSAGE: the checked PC's name and bazaar message.
    /// `own` is the packet's MyFlag, set on the message the server sends a
    /// player about themselves at zone entry.
    CheckMessageReceived {
        name: String,
        message: String,
        own: bool,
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

    /// s2c 0x107, or our own exit: the browsed bazaar is gone. `server` marks
    /// the s2c form; only that one prints the closed-midway line.
    BazaarClosed {
        server: bool,
    },

    /// s2c 0x106: result of our purchase attempt, with the bazaar owner's name.
    BazaarBuyResult {
        ok: bool,
        /// Empty in an event from a build before the seller was sent.
        #[serde(default)]
        seller: String,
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

    /// The s2c result of an own bid arrived. [`Self::AuctionBidResult`] follows
    /// when its line is due.
    AuctionBidAnswered,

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
    /// The Colonization block (s2c 0x071 mode 3).
    ColonizationReceived {
        data: kuluu_snapshot::ColonizationInfo,
    },
    /// One part of the Campaign block (s2c 0x071 mode 2). `zones` starts at
    /// `zone_offset`.
    CampaignInfluenceReceived {
        zone_offset: u8,
        completes_table: bool,
        allied_notes: i32,
        controlled: [u8; 4],
        nations: [kuluu_snapshot::CampaignNation; 7],
        zones: Vec<kuluu_snapshot::CampaignZone>,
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

    /// s2c 0x076: the status icons of the other members of the own party in
    /// this zone. The list replaces the previous one.
    PartyStatusEffectsUpdated {
        members: Vec<kuluu_snapshot::PartyStatusEffects>,
    },
    /// One of the player's Conflict match values: the Petra count of s2c 0x0E6
    /// mode 2 or the Gate Breach bit of s2c 0x037.
    SelfConflictUpdated {
        petra_count: Option<i32>,
        board: Option<kuluu_snapshot::ConflictBoard>,
        gate_breach: Option<bool>,
    },
    /// s2c 0x072 type 0: the Ballista match HUD values.
    BallistaGaugesReceived {
        gauges: kuluu_snapshot::BallistaGauges,
    },

    /// The unlock sets of s2c 0x0AD.
    MazeUnlocksReceived(kuluu_snapshot::MazeUnlocks),

    /// The 0x05E Mog House exit request was sent.
    MogHouseExitRequested,

    /// Event script 0x5C sub 0xB1: start the selected song again when its stream stopped.
    EventMusicRestart,

    /// Item ids whose names a chat token or a message looked up.
    ItemNamesLookedUp {
        ids: Vec<u16>,
    },

    /// An actor's radius byte from s2c 0x00D, 0x00E or 0x037, in tenths of a yalm.
    ActorModelRadiusReceived {
        id: u32,
        tenths: u8,
    },

    /// A server update wrote the name of actor `id` again after an event's 0xB5 rename.
    ActorNameRewritten {
        id: u32,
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
        // ErrNowReq prints no line.
        6 => TradeClose::Silent,
        // ErrEtc, ErrNoSearchYou, ErrYouTrade and ErrLogout are refusals.
        4 | 5 | 7 | 8 => TradeClose::Refused,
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

/// The Mog Menu rows that have a command word of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MogMenuRow {
    Layout,
    Gardening,
    Remodel,
}

/// One slot of an equipment set request: the item instance to wear, or index 0
/// of container 0 to empty the slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EquipSetEntry {
    pub container_index: u8,
    pub equip_slot: u8,
    pub container: u8,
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

    /// The heading byte the periodic position update carries in place of the `Move` heading,
    /// which still steers travel. A viewer sends its drawn facing; `None` returns to the
    /// `Move` heading. It applies only while the session is in `zone_id`.
    PublishFacing {
        zone_id: u16,
        heading: Option<u8>,
    },

    StopMove,

    /// The place of the local player on the zone's ground during a scripted
    /// event walk. `blocked` says a wall or obstacle shortened a 0x5A step.
    EventWalkResolved {
        x: f32,
        y: f32,
        z: f32,
        blocked: bool,
    },
    /// Client-side correction of a position: the under-every-floor wedge
    /// (kuluu-mo4q) and the settle of a placement. The identity and horizontal
    /// coordinates identify the position that was diagnosed; the session applies
    /// `z` and `settled` only while they still match.
    GroundCorrection {
        #[serde(default)]
        zone_id: u16,
        #[serde(default)]
        self_id: u32,
        x: f32,
        y: f32,
        z: f32,
        heading: u8,
        /// Horizontal position where a placement settled. `None` corrects the height alone.
        #[serde(default)]
        settled: Option<[f32; 2]>,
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

    /// Open the Mog Menu and take one of its rows, as `/layout` and `/garden`
    /// do. A row the menu draws dim opens nothing.
    OpenMogMenuRow {
        row: MogMenuRow,
    },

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

    /// The client's applied status byte changed. The reactor holds an engage
    /// that follows the player's killing blow until this leaves engaged, and
    /// drops `/heal` and `/sit` at a byte their reference handlers refuse.
    BattleStatusApplied {
        status: u8,
    },
    /// c2s 0x0F2 GP_CLI_COMMAND_SUBMAPCHANGE — report a client-side sub-area
    /// latch change (the geometry-driven boundary crossing lives in
    /// `ffxi-dat`/`kuluu-render`; this is only the wire report). Sent with
    /// State = General (`ffxi_proto::map::submap::state::GENERAL`); Event
    /// requires an active server event and is not used here.
    /// `sub_area` is the LSB `SubMapNumber`/`PChar->loc.boundary` value —
    /// pass `ffxi_proto::map::submap::NO_SUB_AREA` (0) for "no sub-area",
    /// matching retail's clamp of a negative boundary.
    /// The retail clamp is unverified.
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

    /// The chain effect of this actor's action routine released its result: the chain lines the
    /// session holds for that actor print now. No server traffic.
    ChainResultReleased {
        actor_id: u32,
    },

    EndEvent,

    /// The viewer's arrival no longer holds events: it finished streaming the zone it just
    /// entered, or its screen keeps an event's black and waits for the next event's own fade. A
    /// player-driven session holds the zone-in event of a 0x00A LOGIN, and an event that follows
    /// it during the load, until this arrives, so the cutscene starts when the reference's does:
    /// after the load, not under it. A session without a viewer never waits.
    ZoneArrivalReady,

    /// The viewer's zone load waits for a position that only the held zone-in event can set. The
    /// session lets that event run and keeps holding the events that follow it until
    /// [`AgentCommand::ZoneArrivalReady`].
    ZoneInPlacementRelease,

    /// One step back out of a client-local menu tree (the Mog House Moogle and
    /// exit-door menus): pop a level, or end the interaction at the root.
    /// Unverified private-server lead (untracked note
    /// 2026-07-17-moghouse-menu.md): does the reference back out one level per
    /// Esc and close only from the root?
    /// A server-driven event has no levels, so this ends it exactly as
    /// [`AgentCommand::EndEvent`] does.
    EndEventBack,

    /// A fresh press of the event cancel input while no event frame is shown:
    /// Escape without Ctrl or Alt, or the pad Cancel function. The running
    /// event decides after its next actor pass whether the press cancels it.
    /// Specification: `docs/event-cancel-input-implement-0013-w43-20261212.json`.
    EventCancelInput,

    EndEventChoice {
        event_id: u32,
        act_index: u16,
        event_num: u16,
        choice: u32,
    },

    /// Enter on the Mog House Layout grid at a cell the viewer found free.
    /// The session sends the c2s 0x0FA placement of the furnishing that the
    /// grid frame moves.
    PlaceFurniture {
        column: i8,
        row: i8,
        rotation: i8,
        /// The height the furnishing stands at: 0 on the floor, else the
        /// level of the surface under it.
        #[serde(default)]
        level: i8,
        /// The furnishings standing on the moved one, as (container, slot).
        /// They move with it.
        #[serde(default)]
        riders: Vec<(u8, u8)>,
    },

    /// The earlier form of [`AgentCommand::GmTellAnswer`] for a prompt from the server's
    /// customMenu: `None` cancels. It stays accepted because this vocabulary only grows.
    CustomMenuRespond {
        title: String,
        option: Option<String>,
    },

    /// Enter in the Mog House Layout view with no menu, on the furnishing
    /// under the viewer's object cursor. The session opens that furnishing's
    /// menu.
    SelectFurniture {
        container: u8,
        slot: u8,
        /// Whether other furnishings stand on it, which the viewer knows from
        /// the furnishing table.
        #[serde(default)]
        carrying: bool,
    },

    /// The Select Active Window key in a mannequin's Equip window: the keys go to the other
    /// pane. `cursor` is the row or cell that the viewer leaves.
    SwitchMannequinPane {
        cursor: u32,
    },

    /// Answer a GM tell prompt. The session builds the reply tell to `sender`.
    GmTellAnswer {
        sender: String,
        title: String,
        outcome: kuluu_snapshot::GmTellOutcome,
    },

    Disconnect,

    ReqLogout {
        kind: ReqLogoutKind,
    },

    Snapshot,

    /// Refresh the authoritative local character stats and related status blocks, because the
    /// Status or the Equipment window opened.
    RequestCharacterStatus {
        /// Equipment opened: it asks once more for itself, before its status pane does.
        #[serde(default)]
        equipment_opened: bool,
    },

    /// Set one automaton slot (0 head, 1 frame, 2..13 attachments) to `value`, or clear it
    /// with zero. `previous`, `sub` and `opaque_prefix` come from the receipt being edited.
    EditAutomatonSet {
        slot: u8,
        value: u8,
        previous: u8,
        sub: bool,
        opaque_prefix: [u8; 2],
    },

    /// Clear every attachment slot in one request. `attachments` holds each attachment
    /// slot's current value, from slot 2 to slot 13.
    RemoveAllAutomatonAttachments {
        attachments: [u8; ffxi_proto::automaton::ATTACHMENT_SLOTS],
        sub: bool,
        opaque_prefix: [u8; 2],
    },

    /// Edit the Blue Magic set. `source`, `selected`, `table` and `opaque_prefix` come
    /// from the received selection record being edited, and the session sends nothing
    /// once that record is no longer current. `slot` and `command` follow
    /// `ExtendedJob::slot_edit`. A `slot` of `None` removes every set spell. A command
    /// with no `source`, as one written before the field existed, is refused.
    EditBlueMagicSet {
        #[serde(default)]
        source: Option<crate::blue_magic_sources::BlueMagicSourceId>,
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

    /// Make one loaded actor of any kind the client's target, as a Tab or click
    /// selection does. Give exactly one of `target_id` (server id) and
    /// `target_index` (ActIndex). The answer is a `{"type":"target_selected",...}`
    /// line, or an error event that leaves the target unchanged. Intercepted by the
    /// socket decoder and answered by the window host, which owns the target
    /// (`crate::debug_control::SelectedTarget`).
    SelectTarget {
        #[serde(default)]
        target_id: Option<u32>,
        #[serde(default)]
        target_index: Option<u16>,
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

    /// Record or read the event VM's instruction trace, as one
    /// `{"type":"event_trace",...}` line. `start` clears the buffer and records each instruction
    /// a task moves to; `read` drains the buffer unless `keep`. Read-only harness query,
    /// intercepted by the socket decoder (`crate::event_trace::EventTraceReply`).
    EventTrace {
        op: crate::motion_trace::MotionTraceOp,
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
    /// `None` = untargeted (wire UniqueNo/ActIndex 0, as the reference sends:
    /// docs/untargeted-emote-observations-20261223.json). `mode` is the EmoteMode byte
    /// (`ffxi_proto::map::emote::mode`), `param` the emote extra (bell note,
    /// job id + 0x1E, dance variant…).
    Emote {
        emote_id: u8,
        mode: u8,
        param: u16,
        target_id: Option<u32>,
        target_index: Option<u16>,
    },

    /// c2s 0x11D JUMP, answered by s2c 0x11E.
    Jump,

    /// c2s 0x113 SITCHAIR. Mode 0 toggles the chair; mode 2 ends it.
    SitChair {
        mode: u32,
        chair: u32,
    },

    /// c2s 0x119 EMOTE_LIST: header-only request for the job-emote/chair
    /// unlock bitfields (answered by s2c 0x11A).
    RequestEmoteList,

    /// c2s 0x114 MAP_MARKERS: header-only request for the marker registration
    /// masks (answered by s2c 0x063 type 6).
    RequestMapMarkers,

    /// c2s 0x0A2: roll the `/random` dice. The server answers every player in
    /// range with message 88. `number` is the number after the command.
    RollDice {
        #[serde(default)]
        number: u32,
    },

    /// c2s 0x01E: offer to join a party. The text already holds the target
    /// suffix the reference adds.
    Volunteer {
        text: String,
    },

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

    /// Wear a stored equipment set: one request for all its slots.
    EquipSet {
        entries: Vec<EquipSetEntry>,
    },

    /// The equipment set editor asks whether `piece` goes with the rest of the
    /// set in `equip_slot` (c2s 0x052). `pieces` is the set without it.
    CheckEquipSetPiece {
        equip_slot: u8,
        piece: kuluu_snapshot::EquipSetPiece,
        pieces: [kuluu_snapshot::EquipSetPiece; kuluu_snapshot::EQUIP_SET_SLOTS],
    },

    /// Ask the server to consolidate same-id partial stacks in a container
    /// (retail's inventory "Sort"). `container` is the LSB CONTAINER_ID
    /// (LOC_INVENTORY = 0). See GP_CLI_COMMAND_ITEM_STACK (0x03A).
    /// That this is retail's Sort is unverified.
    StackInventory {
        container: u8,
    },

    /// One delivery box request (c2s 0x04D PBX). The session auto-sequences
    /// the retail flows (open → Work → Check → Recv/Confirm) on the server's
    /// 0x04B replies; explicit ops here are for agents driving it directly.
    /// The retail flow order is unverified here.
    DeliveryBox {
        #[serde(flatten)]
        op: DeliveryBoxOp,
    },

    /// Take an incoming parcel from inbox `slot`. The session runs the retail
    /// Accept→Get chain (`DeliveryBoxSession::request_take`) rather than a raw
    /// single op, since Get depends on the Accept ack.
    /// The retail chain is unverified here.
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
    /// That this is retail's Drop is unverified.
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

    /// `/lockstyleset N`: lock the style to a saved equipment set (c2s 0x053).
    /// Entry `i` is equip slot `i`, main to feet. `from_menu` marks the set
    /// list's Style Lock option, which the reference sent with a flag the
    /// typed command leaves clear.
    StyleLockSet {
        items: [StyleLockItem; ffxi_proto::map::style_lock::ITEM_COUNT],
        #[serde(default)]
        from_menu: bool,
    },

    /// Invite a character by name to the party (c2s 0x06E). A PC in the zone
    /// is invited by id and entity index. Any other name is asked of the
    /// search server, and only an exact match is invited. Nothing is printed.
    PartyInvite {
        name: String,
    },

    /// Invite another party leader into an alliance (c2s 0x06E, kind 5).
    /// Only a party leader may send it; the invitee answers with
    /// `PartyRespond`. Fixture support for alliance trials.
    AllianceInvite {
        name: String,
    },

    /// Ask a party leader to let you join (`/partyrequestcmd add <name>`,
    /// c2s 0x11C kind 0). The name resolves to a character id from the names
    /// the session holds; an unknown name sends nothing (kuluu-next-5te.1).
    PartyRequest {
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

    /// '/acmd leader <name>' (c2s 0x077, alliance kind).
    AllianceLeader {
        name: String,
    },

    /// '/acmd kick <name>' (c2s 0x071, alliance kind).
    AllianceKick {
        name: String,
    },

    /// '/acmd leave' (c2s 0x06F, alliance kind).
    AllianceLeave,

    /// Party Leader > Alliance > Dissolve (c2s 0x070, alliance kind).
    AllianceBreakup,

    /// Level Sync the party to the named member, or remove the sync (c2s 0x077).
    PartyLevelSync {
        name: String,
        on: bool,
    },

    /// Pass party leadership to a member (c2s 0x077). The name goes to the
    /// server as typed.
    PartyLeader {
        name: String,
    },

    /// Give a member of the own party the treasure (c2s 0x077). The name goes
    /// to the server as typed.
    PartyQuartermaster {
        name: String,
    },

    /// End the quartermaster setting of the own party (c2s 0x077, once for
    /// each member that has it). A party without one sends nothing.
    PartyLottery,

    /// [`Self::PartyQuartermaster`] for the alliance.
    AllianceQuartermaster {
        name: String,
    },

    /// Withdraw the request to join the party of `name` (c2s 0x11C).
    PartyRequestRemove {
        name: String,
    },

    /// `/nominate` and `/propose`: open a poll with the argument text, or
    /// close the active one when the text is empty (c2s 0x0A0). The server
    /// decides which; the client does not parse the text.
    PartyPollPropose {
        text: String,
        /// Who the poll is for ([`ffxi_proto::map::poll_audience`]).
        #[serde(default = "poll_audience_say")]
        audience: u8,
    },

    /// `/vote [name] [n]`: cast choice `n` (0 asks for the current poll) (c2s 0x0A1).
    /// Without a name the request names the proposer of the last s2c 0x078 received.
    PartyPollVote {
        choice: u8,
        #[serde(default)]
        proposer: Option<String>,
    },

    /// Party > Member List: ask the map server for the party id (c2s 0x078).
    /// The s2c 0x0E1 answer starts the search-server party-list query, whose
    /// rows land in [`SessionState::party_member_list`].
    PartyMemberList,
    /// Ask for member positions on the Full Map (c2s 0x0D2).
    RequestMapGroup,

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

    /// Ask for the alter ego point table (c2s 0x0C2); the answer is s2c 0x08E.
    RequestAlterEgoPoints,
    /// Ask for the player's abilities again (c2s 0x01C); the answer is s2c 0x0AC. The
    /// session drops a request that follows another within one second.
    RequestAbilityList,
    /// The Unity menu opened: ask for the rankings that arrived since the last request
    /// (c2s 0x116).
    RequestUnityRankings,
    /// The Quests window opened: ask for the Records of Eminence totals if they arrived since
    /// the last request (c2s 0x117).
    RequestRoeTotals,
    /// Report that the Help Desk's support request window opened (c2s 0x0D4).
    ReportSupportOpened,
    /// Report the visited support questions, or call a GM (c2s 0x0D3).
    /// `report_type` is one of [`ffxi_proto::map::support_report`]; a call also
    /// prints its queue line.
    ReportSupport {
        report_type: u8,
        data_set: u32,
        visited: Vec<u32>,
        page_keys: Vec<String>,
        input: String,
    },
    /// Delete the shown GM answer (c2s 0x0D5).
    DeleteGmAnswer,
    /// Ask the server to move a stuck character (c2s 0x0F0).
    RequestRescue,
    /// Ask for the Celestite table (c2s 0x0C6); the answer is s2c 0x08F.
    RequestCelestite,
    /// Register one type's Celestite slot list (c2s 0x0C5). `kind` is 0 to 5.
    RegisterCelestite {
        kind: u8,
        slots: [u8; 10],
    },
    /// Spend alter ego points to raise one category by a level (c2s 0x0C1).
    SpendAlterEgoPoint {
        category: u16,
    },
    /// Raise or Lower one merit by a level (c2s 0x0BE). The server answers
    /// with the new level in s2c 0x08C and the new balance in s2c 0x063.
    SpendMerit {
        merit_id: u16,
        raise: bool,
    },

    /// Ask for every job point category (c2s 0x0C0). The server answers with
    /// several s2c 0x08D.
    RequestJobPoints,

    /// Raise one job point category by a level (c2s 0x0BF). The server
    /// answers with s2c 0x063 type 5, 0x08D and basic message 720.
    SpendJobPoint {
        id: u16,
    },

    /// Earn Limit Points (`limit`) or experience points from Mode Switch
    /// (c2s 0x0BE). The server answers with s2c 0x063 type 2.
    SetMeritMode {
        limit: bool,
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
    /// c2s 0x110 GP_CLI_COMMAND_FISHING_2 packet on the next periodic send.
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
    /// Retail's ordering is unverified.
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
    /// The player closed the Auction House. Nothing goes to the server.
    AhWindowClosed,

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
        /// The System level (0 to 3). It lives in the config word, bits 11 and 12.
        system: u8,
    },

    /// Set one line (0 to 2) of the search comment the session keeps. Nothing
    /// leaves the client until `RegisterSearchComment`.
    SetSearchCommentLine {
        line: u8,
        text: String,
    },

    /// Send the search comment (c2s 0x0E0) under one genre and subtype.
    RegisterSearchComment {
        genre: ffxi_proto::map::search_comment::Genre,
        subtype: ffxi_proto::map::search_comment::Subtype,
    },

    /// Send one typed search comment from the Edit Comment menu (c2s 0x0E0).
    SubmitSearchComment {
        origin: ffxi_proto::map::search_comment::Origin,
        lines: [String; 3],
    },

    /// Ask the server for its message again (c2s 0x04B, command 1). The
    /// reply prints the lines as at login. `/servmes`.
    RequestServerMessage,

    /// Tell the server the `/jobmasterdisp` state (c2s 0x11B).
    SetJobMasteryDisplay {
        shown: bool,
    },
    RequestConquest,

    /// Remove the active Vana'Bout objective `id` (c2s 0x10D).
    RemoveObjective {
        id: u16,
    },

    /// Undertake Records of Eminence objective `id` (c2s 0x10C).
    SetObjective {
        id: u16,
    },

    /// Claim the rewards of Records of Eminence objective `id` (c2s 0x10E).
    ClaimObjective {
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
    /// `number` is the number after the command.
    LinkshellCreatePearl {
        second: bool,
        #[serde(default)]
        number: u8,
    },

    /// Ask for the message of the shell at inventory `index`, equipped as No.1
    /// or as No.2 when `second` (c2s 0x0E1). The reply prints as the two
    /// linkshell message lines.
    LinkshellMessage {
        index: u8,
        second: bool,
    },

    /// Ask the server to add the Auto-Translate term `term` to the dictionary
    /// (c2s 0x02B). The reply prints as a chat line.
    Translate {
        term: String,
        from: ffxi_proto::translate::TermLanguage,
    },

    /// Store `text` as the message of the shell at inventory `index`,
    /// equipped as No.1 (c2s 0x0E2). The reply prints as the `/lsmes` lines.
    LinkshellSetMessage {
        index: u8,
        text: String,
    },

    /// Store who may write the message of the shell at inventory `index`,
    /// equipped as No.1 (c2s 0x0E2), or ask for it with no `level` (c2s 0x0E4).
    LinkshellMessageLevel {
        index: u8,
        #[serde(default)]
        level: Option<LinkshellPostLevel>,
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

    /// Add `name` to the Blacklist, or delete the entry. `account_id` is 0 on
    /// add and the listed id on delete.
    BlacklistEdit {
        op: ffxi_proto::blacklist::BlacklistOp,
        name: String,
        account_id: u32,
    },

    /// The Assist channel moderation request c2s 0x0B7 about `name`.
    AssistModeration {
        action: ffxi_proto::assist_channel::AssistModeration,
        name: String,
    },

    /// The Party > Find Member search: the players of `zones` who are seeking
    /// a party. The answer lands in the player search rows as Current Region.
    PartySeekerSearch {
        revision: u64,
        zones: Vec<u16>,
    },

    /// Party > Languages on leaving the list with a changed mask (c2s 0x0DB,
    /// kind 1). `words` are the chat filter words of the last s2c 0x0B4.
    SetPartyLanguages {
        mask: u8,
        words: [u32; 2],
    },

    /// A player search for the characters whose requests to join are held:
    /// the View Request list. No names is a query too, with an empty answer.
    PartyRequestSearch {
        revision: u64,
        names: Vec<String>,
    },
    /// Ask the search server for the search comment of the player `id`.
    /// `revision` is the caller's id for this request and comes back with its
    /// answer. A player without a comment gives no answer.
    PlayerComment {
        revision: u64,
        id: u32,
    },
    /// Drop one received party request, or all of them when `id` is `None`.
    PartyRequestDelete {
        id: Option<u32>,
    },
    /// An empty answer for a list view, without a query. The Mute List and Recruit List views
    /// sent it before [`AgentCommand::MuteListSearch`] and [`AgentCommand::PartyRequestSearch`].
    /// It stays accepted because this vocabulary only grows.
    PlayerSearchEmptyList {
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
    },
    /// The earlier form of [`AgentCommand::PartyRequestSearch`], by character id. No ids answers
    /// at once with an empty list. It stays accepted because this vocabulary only grows.
    PlayerSearchIds {
        revision: u64,
        ids: Vec<u32>,
    },
    /// `/mutelist`: a player search for the muted characters.
    MuteListSearch {
        revision: u64,
    },

    /// Ask the search server for the players in `scope`. The session reads
    /// the current zone when the request leaves. `revision` is the caller's
    /// id for this query and comes back with its answer.
    PlayerSearch {
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
        /// A job id condition. A Current Area or World search sends it.
        #[serde(default)]
        job: Option<u8>,
        /// A level range condition as typed, sent as the job is.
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
        /// A typed name word, sent with the job and level conditions of a
        /// Current Area or World search.
        #[serde(default)]
        name_word: Option<String>,
    },

    /// Ask the search server for the players of the current area who match a
    /// Search row's criterion. `revision` is as in `PlayerSearch`; the answer
    /// comes back under the Current Area scope.
    PlayerCriterionSearch {
        revision: u64,
        criterion: ffxi_proto::search::SearchCriterion,
    },

    /// Ask the search server with several conditions in one query, as a refine
    /// choice does. `revision` is as in `PlayerSearch`; the answer comes back
    /// under `scope`.
    PlayerRefinedSearch {
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
        conditions: Box<ffxi_proto::search::SearchConditionSet>,
    },

    /// Monstrosity's Current Region (`zones` are the region's) or All Areas
    /// (`zones` is empty). `revision` is as in `PlayerSearch`; the answer
    /// comes back under `scope`.
    PlayerMonstrositySearch {
        revision: u64,
        scope: kuluu_snapshot::PlayerSearchScope,
        zones: Vec<u16>,
    },

    /// Send the edited Maze tabula in inventory slot `slot` (c2s 0x0D8).
    MazeTabulaCommit {
        item_no: u16,
        slot: u8,
        exdata: [u8; 24],
    },

    /// Lists the session's entities, answered by one [`AgentEvent::EntityList`]. The reactor
    /// answers it from its own state; nothing goes to the server.
    Entities {
        id: Option<u32>,
        name: Option<String>,
        kind: Option<EntityKind>,
        max_distance: Option<f32>,
    },
}

/// The item kind a linkshell rank change gives its member. The discriminant
/// is the rank byte of c2s 0x077 (reference capture, kuluu-next-mwmc.3.1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkshellMemberRank {
    Pearlsack = 2,
    Linkpearl = 3,
}

/// The lowest item kind whose holders may write the linkshell message. The
/// discriminant is the level c2s 0x0E2 carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkshellPostLevel {
    Linkshell = 0,
    Pearlsack = 1,
    Linkpearl = 2,
}

impl AgentCommand {
    /// Names the first NaN or infinite position or distance field. Command
    /// boundaries reject these before planning, persistence, or transport.
    pub fn non_finite_field(&self) -> Option<&'static str> {
        let fields: &[(&'static str, f32)] = match self {
            AgentCommand::GroundCorrection {
                x,
                y,
                z,
                settled: Some([to_x, to_y]),
                ..
            } => &[
                ("x", *x),
                ("y", *y),
                ("z", *z),
                ("settled x", *to_x),
                ("settled y", *to_y),
            ],
            AgentCommand::Move { x, y, z, .. }
            | AgentCommand::GroundCorrection { x, y, z, .. }
            | AgentCommand::EventWalkResolved { x, y, z, .. }
            | AgentCommand::PathTo { x, y, z, .. } => &[("x", *x), ("y", *y), ("z", *z)],
            AgentCommand::Follow { distance, .. } => &[("distance", *distance)],
            AgentCommand::Entities {
                max_distance: Some(limit),
                ..
            } => &[("max_distance", *limit)],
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
    /// Raised while the player seeks a party (the solo Seek Party row).
    Seek,
    Away,
    Anonymous,
    /// Raised while `/autotarget` is off.
    NoAutoTarget,
    /// Raised while the player accepts automatic party formation (Autogroup).
    AutoParty,
    Mentor,
    /// Raised while the player accepts party requests (Party > Request).
    Request,
    /// Raised while `/displayhead` hides the headgear.
    HideHeadgear,
    /// Raised when the player cancels New Adventurer status from the Help Desk
    /// Config menu (docs/help-desk-mentor-primer-observations-20261221.json).
    CancelNewAdventurer,
}

impl ConfigFlag {
    pub fn bits(self) -> u32 {
        match self {
            ConfigFlag::Seek => 0x0000_0001,
            ConfigFlag::Away => 0x0000_0002,
            ConfigFlag::Anonymous => 0x0000_0004,
            ConfigFlag::NoAutoTarget => 0x0000_4000,
            ConfigFlag::AutoParty => 0x0000_8000,
            ConfigFlag::Request => 0x2000_0000,
            ConfigFlag::Mentor => 0x0200_0000,
            ConfigFlag::HideHeadgear => 0x0800_0000,
            ConfigFlag::CancelNewAdventurer => 0x0400_0000,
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

/// One item of a style set. A slot the set does not hold is all zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyleLockItem {
    pub container: u8,
    pub index: u8,
    pub item_no: u16,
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
    /// The retail derivation is unverified (docs/reference-citation-protocol-session-contracts.json).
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

    /// A district of the second floor's list while the login's exit bit is 0. The bit on the
    /// wire stays 0 (docs/charts/slash-commands-mog-house-words.md, "The exit list").
    DistrictWithoutBit {
        slot: u8,
    },

    /// The floor and garden exits echo the room's MyRoomExitBit, as "Area you
    /// entered from" does: the reference sends bit 1 with mode 126 for 2F to 1F
    /// in a San d'Oria house (docs/mog-house-change-floors-c2s-observations-20261215.json).
    Mog1F {
        #[serde(default)]
        exit_bit: u8,
    },

    Mog2F {
        #[serde(default)]
        exit_bit: u8,
    },

    MogGarden {
        #[serde(default)]
        exit_bit: u8,
    },
}

impl MogHouseExit {
    /// Whether this exit is one the reference fades out for: the area the player
    /// entered from, or the other floor
    /// (docs/mog-house-door-swing-kuluu-check-implement-084c-w39-20261224.json,
    /// `reference_fade_curve`). District and garden exits were not observed.
    pub fn fades_out(self) -> bool {
        matches!(
            self,
            MogHouseExit::Home { .. } | MogHouseExit::Mog1F { .. } | MogHouseExit::Mog2F { .. }
        )
    }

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
            MogHouseExit::DistrictWithoutBit { slot } => (0, slot),
            MogHouseExit::Mog1F { exit_bit } => (exit_bit, 126),
            MogHouseExit::Mog2F { exit_bit } => (exit_bit, 125),
            MogHouseExit::MogGarden { exit_bit } => (exit_bit, 127),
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
    /// The water ahead is gone. Gives up after mode 2 and in the fight, and is ignored before.
    WaterLost,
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
/// Contract: stale in docs/reference-citation-protocol-session-contracts.json; unverified.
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
    /// `dat_cast_ms` is the spell DAT's cast time; when
    /// present it wins (that retail locks on it is unverified). Falls
    /// back to the LSB-scraped cast time when the DAT is unavailable.
    /// That retail shows no bar for instant casts is unverified.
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

    /// Casting Time gauge length for a spell, in milliseconds.
    ///
    /// The spell record's cast time is a scalar of 250 ms steps. The reference
    /// gauge spends 20 budget units per step at about 58.4 units per second
    /// (2 units per 34.2 ms frame), so it runs longer than the record's time:
    /// Stoneskin fills in 9.6 s and Cure IV in 3.4 s.
    fn spell_cast_ms(&self, spell_id: u32, dat_cast_ms: Option<u32>) -> Option<u32> {
        self.record_cast_ms_of(spell_id, dat_cast_ms)
            .map(gauge_ms_for_cast_ms)
    }

    /// The spell record's cast time, before the gauge rate applies.
    pub fn record_cast_ms(&self, dat_cast_ms: Option<u32>) -> Option<u32> {
        match self {
            ActionKind::CastMagic { spell_id, .. } => {
                self.record_cast_ms_of(*spell_id, dat_cast_ms)
            }
            _ => None,
        }
    }

    fn record_cast_ms_of(&self, spell_id: u32, dat_cast_ms: Option<u32>) -> Option<u32> {
        dat_cast_ms
            .or_else(|| ffxi_vocab::cast_time::spell_cast_time_ms(spell_id as u16).map(u32::from))
            .filter(|ms| *ms > 0)
    }
}

/// Spell record cast time scalar step.
const CAST_SCALAR_STEP_MS: u64 = 250;
/// Gauge budget units per scalar step (docs/spell-preparation-budget-observations.json).
const GAUGE_UNITS_PER_SCALAR: u64 = 20;
/// Units the reference drains per frame at its capped clock.
const GAUGE_UNITS_PER_FRAME: u64 = 2;
/// Reference frame interval in microseconds (about 29.2 frames per second).
const GAUGE_FRAME_US: u64 = 34_200;

/// Gauge milliseconds for a record cast time: budget units divided by the drain per frame.
fn gauge_ms_for_cast_ms(cast_ms: u32) -> u32 {
    let units = u64::from(cast_ms) * GAUGE_UNITS_PER_SCALAR / CAST_SCALAR_STEP_MS;
    (units * GAUGE_FRAME_US / GAUGE_UNITS_PER_FRAME / 1000) as u32
}

/// Client-side animation lock for instant actions (job abilities, weapon skills,
/// ranged attack). A feel tuning the LSB data doesn't expose as one value.
/// Unverified lead: does the reference ignore the next command during a short
/// action animation?
pub const INSTANT_ACTION_LOCK_MS: u32 = 1000;

#[cfg(test)]
mod party_order_tests;
#[cfg(test)]
pub(crate) mod tests;
