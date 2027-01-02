#![forbid(unsafe_code)]

use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub mod ability_charges;
pub mod movement_lock;
pub mod prompt_text;

pub mod self_automaton;
pub use self_automaton::*;

pub mod self_blue_magic;
pub use self_blue_magic::*;

pub mod self_chat;
pub use self_chat::*;

/// The wire identity that a server sends in [`Frame::Hello`] and a viewer compares for equality.
/// It is a hash of this crate's source, so nobody allocates a number and two branches cannot
/// collide. It is not ordered. Any source edit changes it, a comment included.
///
/// Limit: the hash does not see a type from another crate. A snapshot that serialized one would
/// keep its version across a layout change in that type. The crate has no such type today.
#[allow(long_running_const_eval)]
pub const PROTOCOL_VERSION: u32 = hash_sources(SOURCES);

/// Every source file of this crate, in hash order. A test fails when one is missing.
const SOURCES: &[(&str, &str)] = &[
    ("ability_charges.rs", include_str!("ability_charges.rs")),
    ("lib.rs", include_str!("lib.rs")),
    ("movement_lock.rs", include_str!("movement_lock.rs")),
    ("prompt_text.rs", include_str!("prompt_text.rs")),
    ("self_automaton.rs", include_str!("self_automaton.rs")),
    ("self_blue_magic.rs", include_str!("self_blue_magic.rs")),
    ("self_chat.rs", include_str!("self_chat.rs")),
];

/// 32-bit FNV-1a over the file texts. It skips carriage returns, so a CRLF checkout agrees with
/// an LF checkout.
const fn hash_sources(sources: &[(&str, &str)]) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    let mut file = 0;
    while file < sources.len() {
        let text = sources[file].1.as_bytes();
        let mut at = 0;
        while at < text.len() {
            if text[at] != b'\r' {
                hash = (hash ^ text[at] as u32).wrapping_mul(0x0100_0193);
            }
            at += 1;
        }
        file += 1;
    }
    hash
}

/// One view change of an event's map window: the offset of the view centre from
/// the sheet centre in thousandths of a unit of a 512-unit window, the zoom in
/// thousandths, the rate in thousandths (0 applies at once) and the curve (1
/// linear, 2 ease out, 3 ease in).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapViewCommand {
    pub x_milli: i32,
    pub y_milli: i32,
    pub zoom_milli: i32,
    pub rate_milli: i32,
    pub curve: u8,
}

/// Whether an event's selection window confirms the row under its cursor by
/// itself (docs/event-timer-observations-implement-3417-20261223.json).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum QueryConfirm {
    #[default]
    Off,
    /// Until a selection window closes.
    Once,
    /// Until the script turns it off or the event ends.
    Held,
}

/// Longest countdown `SceneSnapshot::status_icon_expiries` can carry. The
/// producer rejects anything beyond it as a corrupt 0x063 timestamp, and the HUD
/// reserves label width for the widest string inside the same bound, so the two
/// cannot drift into a countdown nothing has room to draw.
pub const MAX_STATUS_TIMER_SECS: u32 = 100 * 3600;

/// The highest `<callN>` number that names a sound.
pub const PARTY_CALL_MAX_VARIANT: u8 = 21;

/// Which form a party line's call token takes. All three play the call sound; they differ in
/// the controller pulse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartyCallKind {
    /// `<callN>`: pulses the controller.
    Call,
    /// `<ncallN>`: pulses when the sender is the player or within 4 yalms.
    Near,
    /// `<scallN>`: never pulses.
    Silent,
}

/// The variant and form of the first call token in a party chat line: `<call>`
/// and `<call0>` are 0, `<callN>` is N up to [`PARTY_CALL_MAX_VARIANT`], with
/// the `<scall>` and `<ncall>` forms alike. The token stays in the text.
pub fn party_call_token(text: &str) -> Option<(u8, PartyCallKind)> {
    text.split('<').skip(1).find_map(|rest| {
        let (token, _) = rest.split_once('>')?;
        let (kind, token) = match token.split_at_checked(1) {
            Some(("s", rest)) => (PartyCallKind::Silent, rest),
            Some(("n", rest)) => (PartyCallKind::Near, rest),
            _ => (PartyCallKind::Call, token),
        };
        let number = token.strip_prefix("call")?;
        if number.is_empty() {
            return Some((0, kind));
        }
        let canonical = number.bytes().all(|b| b.is_ascii_digit())
            && (number == "0" || !number.starts_with('0'));
        number
            .parse()
            .ok()
            .filter(|n| canonical && *n <= PARTY_CALL_MAX_VARIANT)
            .map(|n| (n, kind))
    })
}

/// The sound variant of [`party_call_token`].
pub fn party_call_variant(text: &str) -> Option<u8> {
    party_call_token(text).map(|(variant, _)| variant)
}

/// Legacy server-declared hide-name flag; overhead labels use their own presentation policy.
pub const NAMEVIS_HIDE_NAME: u8 = 0x08;

/// The one clock for `ability_recasts` math: local wall-clock Unix seconds.
/// The producer stamps expiries with it and every gate/display computes
/// remaining time against it — reading a different clock (e.g. the
/// server-anchored Vana'diel clock) lets the menu and the dispatch gate
/// disagree under client/server skew (kuluu-t815).
pub fn recast_now_unix() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Position {
    pub pos: Vec3,

    pub heading: u8,

    pub speed: u8,

    pub speed_base: u8,
}

impl Default for Position {
    fn default() -> Self {
        Self {
            pos: Vec3::default(),
            heading: 0,
            speed: 25,
            speed_base: 25,
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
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

// vendor/server/data/enums/weather.yaml Weather (None=0..Darkness=19)
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Weather {
    #[default]
    None,
    Sunshine,
    Clouds,
    Fog,
    HotSpell,
    HeatWave,
    Rain,
    Squall,
    DustStorm,
    SandStorm,
    Wind,
    Gales,
    Snow,
    Blizzards,
    Thunder,
    Thunderstorms,
    Auroras,
    StellarGlare,
    Gloom,
    Darkness,
}

impl Weather {
    pub fn from_lsb(n: u16) -> Self {
        use Weather::*;
        // vendor/server/data/enums/weather.yaml Weather
        const TABLE: [Weather; 20] = [
            None,
            Sunshine,
            Clouds,
            Fog,
            HotSpell,
            HeatWave,
            Rain,
            Squall,
            DustStorm,
            SandStorm,
            Wind,
            Gales,
            Snow,
            Blizzards,
            Thunder,
            Thunderstorms,
            Auroras,
            StellarGlare,
            Gloom,
            Darkness,
        ];
        // weather.h Weather notes a repeating 0x14-0x27 set whose usage is unknown;
        // do not fabricate a real weather for undefined ids.
        TABLE.get(n as usize).copied().unwrap_or(Weather::None)
    }

    /// The packet 0x057 number, the inverse of [`Self::from_lsb`]. The
    /// variants are declared in that numbering.
    pub fn to_lsb(self) -> u16 {
        self as u16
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

impl EntityKind {
    /// Short bracket tag shown beside a name in target and hover text.
    pub const fn tag(self) -> &'static str {
        match self {
            EntityKind::Pc => "pc",
            EntityKind::Npc => "npc",
            EntityKind::Mob => "mob",
            EntityKind::Pet => "pet",
            EntityKind::Other => "obj",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityLook {
    Standard {
        modelid: u16,
    },
    Equipped {
        face: u8,
        race: u8,
        head: u16,
        body: u16,
        hands: u16,
        legs: u16,
        feet: u16,
        main: u16,
        sub: u16,
        ranged: u16,
    },
    Door {
        size: u16,

        /// `ffxi_proto::decode::DoorId` as its four raw bytes — the FourCC LSB
        /// writes into the door's 0x0E look. It names both the zone-DAT
        /// directory holding the door's `open`/`clos` routines and the MZB
        /// `BlockID` of the leaves those routines swing, so it is the only
        /// join from this entity to its geometry. `None` when the server sent
        /// an all-zero id (`DoorId::new`'s reject).
        door_id: Option<[u8; 4]>,
    },
    Transport {
        size: u16,
        model_id: Option<u32>,
        animation_start: Option<u32>,
        /// Seconds a lift spends between floors, elevators only; `None` for
        /// ships and for a producer older than v41.
        travel_secs: Option<u8>,
    },
    /// A separate appearance source without qualified composition semantics.
    Appearance {
        modelid: u16,
    },
    /// An appearance source with an authored base-model initializer.
    InitializedAppearance {
        modelid: u16,
    },
}

macro_rules! entity_look_codecs {
    ($($variants:tt)*) => {
        #[derive(Serialize, Deserialize)]
        #[serde(remote = "EntityLook", tag = "kind", rename_all = "snake_case")]
        enum HumanEntityLook { $($variants)* }

        #[derive(Serialize, Deserialize)]
        #[serde(remote = "EntityLook")]
        enum BinaryEntityLook { $($variants)* }
    };
}

entity_look_codecs! {
    Standard { modelid: u16 },
    Equipped {
        face: u8, race: u8, head: u16, body: u16, hands: u16, legs: u16,
        feet: u16, main: u16, sub: u16, ranged: u16,
    },
    Door { size: u16, #[serde(default)] door_id: Option<[u8; 4]> },
    Transport {
        size: u16,
        #[serde(default)] model_id: Option<u32>,
        #[serde(default)] animation_start: Option<u32>,
        #[serde(default)] travel_secs: Option<u8>,
    },
    Appearance { modelid: u16 },
    InitializedAppearance { modelid: u16 },
}

impl Serialize for EntityLook {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            HumanEntityLook::serialize(self, serializer)
        } else {
            BinaryEntityLook::serialize(self, serializer)
        }
    }
}

impl<'de> Deserialize<'de> for EntityLook {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if deserializer.is_human_readable() {
            HumanEntityLook::deserialize(deserializer)
        } else {
            BinaryEntityLook::deserialize(deserializer)
        }
    }
}

/// Scene-side mirror of `ffxi_proto::decode::CharFlags` — the 0x0D/0x0E
/// `Flags1`/`Flags2`/`Flags3` bits the nameplate needs. The bit layout lives
/// with the decoder; this carries only the decoded values across the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CharFlags {
    pub monster: bool,
    pub lfg: bool,
    pub anonymous: bool,
    pub yell: bool,
    pub away: bool,
    pub play_online: bool,
    pub linkshell: bool,
    pub linkdead: bool,
    pub gm_level: u8,
    pub bazaar: bool,
    pub graph_size: u8,
    /// Authored NPC motions replace the standard race motions when selected.
    #[serde(default)]
    pub npc_motion: bool,
    /// The record authors model variant 2, which renames the actor's idle, walk and run.
    #[serde(default)]
    pub motion_variant_two: bool,
    pub linkshell_color: [u8; 3],
    /// The actor casts no ground shadow while this is set. ffxi-proto's
    /// `CharFlags::no_ground_shadow` carries the decode citation.
    #[serde(default)]
    pub no_ground_shadow: bool,
    pub charm: bool,
    pub gm_icon: bool,
    pub auto_party: bool,
    /// The last s2c 0x077 visibility list names this entity. It releases an actor that
    /// [`Entity::visibility_gated`] would hide.
    #[serde(default)]
    pub visibility_listed: bool,
    pub trust: bool,
    pub lfg_master: bool,
    pub pet: bool,
    pub allegiance: u8,
    pub new_character: bool,
    pub mentor: bool,
    /// BallistaInfo, 0 for none; ffxi-proto's `CharFlags::ballista_info` carries the citation.
    #[serde(default)]
    pub ballista_info: u8,
    /// The team word of s2c 0x067/0x068, 0 for none; ffxi-proto's `CharFlags::team_word`.
    #[serde(default)]
    pub team_word: u32,
    /// Level Sync on this actor (s2c 0x067 type 2); ffxi-proto's `CharFlags::level_sync`.
    #[serde(default)]
    pub level_sync: bool,

    /// `Flags4.JobMasterFlag` (bit 6 of the u8 at body offset 0x2F): LSB's
    /// job-master display toggle — `SUPERIOR_LEVEL == 5 && m_jobMasterDisplay`
    /// (vendor/server/src/map/packets/char_update.cpp CCharUpdatePacket::updateWith), written on every
    /// non-despawn 0x0D outside all SendFlg blocks. Drives the same nameplate
    /// star as `lfg_master`, which retail keys off `Flags3.LfgMasterFlag` — a
    /// flag LSB hardcodes to 0 (char_update.cpp CCharUpdatePacket::updateWith).
    #[serde(default)]
    pub job_master_display: bool,

    /// `Flags1.InvisFlag` (bit 29): the server's player-invisibility bit — set
    /// for PCs only, when a GM hides themselves or an EFFECTFLAG_INVISIBLE
    /// status effect is active. Retail keeps such players targetable but draws
    /// nothing: no model, no nameplate.
    #[serde(default)]
    pub invis: bool,

    /// `Flags1.TargetOffFlag` (bit 19): the server's untargetable bit — LSB
    /// `m_flags & FLAG_UNTARGETABLE` for NPC/MOB, char_update's "Untargetable
    /// player" field for PCs. The targetability authority; see
    /// [`Entity::is_targetable`] and ffxi-proto's decode citation.
    #[serde(default)]
    pub untargetable: bool,

    /// `Flags3` bit 2: the entity arrives with its model's `spop` effect and starts
    /// transparent. ffxi-proto's `CharFlags::special_spawn` carries the decode citation.
    #[serde(default)]
    pub special_spawn: bool,

    /// The actor turns without its turn routine. ffxi-proto's `CharFlags::no_turn_routine` carries
    /// the decode citation.
    #[serde(default)]
    pub no_turn_routine: bool,

    /// The away sub-value of an NPC; ffxi-proto's `CharFlags::npc_away_sub` carries the citation.
    #[serde(default)]
    pub npc_away_sub: u8,
}

/// A mount being ridden. Retail draws the two arms from different model families
/// — the chocobo is a PC race config (one per colour), everything else an NPC
/// model — so the split is carried across the wire rather than re-derived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mount {
    /// `MOUNT_CHOCOBO`, with the colour the server sent.
    Chocobo { colour: ChocoboColour },
    /// Any other `MOUNTTYPE`, carried verbatim.
    Other { mount_id: u8 },
    /// A chocobo that a running event put its rider on. The event names the
    /// race config and the head, body, hands, legs and feet models.
    EventChocobo { race: u8, models: [u16; 5] },
    /// A ridden personal or Noble Chocobo, with the parts its rider's words name.
    PersonalChocobo { race: u8, models: [u16; 5] },
}

impl Mount {
    /// Whether this mount's model comes from the PC race-config family rather
    /// than the NPC mount block.
    pub fn is_chocobo(self) -> bool {
        matches!(
            self,
            Mount::Chocobo { .. } | Mount::EventChocobo { .. } | Mount::PersonalChocobo { .. }
        )
    }
}

/// Retail's five chocobo coat colours, each a separate race config.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ChocoboColour {
    #[default]
    Yellow,
    Black,
    Blue,
    Red,
    Green,
}

/// The latest position packet within one entity generation.
/// Counter changes supply authored arrival timing; revisions distinguish fresh packets from repeated snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionUpdate {
    pub counter: u16,
    /// The preceding packet's counter, retained when several updates coalesce into one snapshot.
    pub previous_counter: Option<u16>,
    pub revision: u64,
    /// The packet asks the client to draw the entity at its server height, without the
    /// collision-floor snap. See `docs/remote-actor-grounding-observations.md`.
    #[serde(default)]
    pub keeps_server_height: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entity {
    pub id: u32,
    pub act_index: u16,
    pub kind: EntityKind,
    pub name: Option<String>,
    pub pos: Vec3,
    pub heading: u8,
    pub hp_pct: Option<u8>,
    pub bt_target_id: u32,

    /// Head-look target: the targid (act_index) this entity has selected. Drives
    /// the non-self head turn in the renderer. See `state::Entity::face_target`.
    #[serde(default)]
    pub face_target: u16,

    /// Preserved across metadata updates and replaced only by a fresh position packet.
    #[serde(default)]
    pub position_update: Option<PositionUpdate>,

    #[serde(default)]
    pub claim_id: u32,

    #[serde(default)]
    pub speed: u8,

    #[serde(default)]
    pub speed_base: u8,

    #[serde(default)]
    pub look: Option<EntityLook>,

    #[serde(default)]
    pub animation: u8,

    /// `!= 0` marks an effect NPC (brazier/lamp/torch flame). See
    /// `ffxi_proto::decode::NpcState`.
    #[serde(default)]
    pub animationsub: u8,

    /// The mount this entity is riding, or `None` on foot. Resolved by the
    /// producer: the raw mount index stays set after a dismount, so only the
    /// animation byte can say whether it means anything.
    #[serde(default)]
    pub mount: Option<Mount>,

    #[serde(default)]
    pub status: u8,

    #[serde(default)]
    pub char_flags: CharFlags,

    /// `GP_SERV_CHAR_PC.MonstrosityFlags` (body 0x3A) — the character is a
    /// monstrosity (Feretory). Read from a General-block update; drives the retail
    /// Monstrosity nameplate marker. See ffxi-proto's `PosHead::monstrosity`.
    /// Another player's monipulator carries it for as long as its last General-block update did.
    /// The own character's comes from its monster record.
    /// research/XiPackets/world/server/0x000D/
    #[serde(default)]
    pub monstrosity: bool,

    /// The species and Naming words of another player's monipulator, from the same block as
    /// `monstrosity`. The own character's are in `self_monster`.
    #[serde(default)]
    pub monster_name: Option<MonsterPartyName>,

    /// Raw name-visibility flags from the General block; absent until received.
    /// Server flag names and executable overhead-label policy differ.
    /// Use the relevant presentation predicate rather than treating all flags as visibility.
    #[serde(default)]
    pub name_vis: Option<u8>,

    /// The model the Costume effect draws in place of [`Entity::look`], which keeps the gear
    /// look. `None` without a costume.
    #[serde(default)]
    pub costume: Option<u16>,
}

/// First slot index of server-created entities. Zone entities lie below 0x400 and players below 0x700.
pub const DYNAMIC_INDEX_START: u16 = 0x700;

/// The model ids the reference's marker-class predicate accepts (30261102_0,
/// `docs/temenos-qqq-marker-research-20261202.md`).
const MARKER_CLASS_MODELS: [std::ops::RangeInclusive<u16>; 6] = [
    50..=59,
    814..=817,
    960..=969,
    1847..=1862,
    2420..=2429,
    2490..=2499,
];

// LSB STATUS_TYPE. vendor/server/data/enums/status.yaml.
// Public so the renderer can hide models on INVISIBLE without re-declaring
// the byte (single source of truth).
pub mod status_type {
    pub const NORMAL: u8 = 0;
    pub const UPDATE: u8 = 1;
    pub const DISAPPEAR: u8 = 2;
    pub const INVISIBLE: u8 = 3;
    pub const STATUS_4: u8 = 4;
    pub const STATUS_5: u8 = 5;
    pub const CUTSCENE_ONLY: u8 = 6;
    /// `status_7` in LSB's zone data, which gives it no other name.
    pub const STATUS_7: u8 = 7;
    pub const STATUS_18: u8 = 18;
    pub const SHUTDOWN: u8 = 20;

    /// The statuses at which a non-player body, of any model, is not drawn unless an event
    /// shows it (`docs/charts/npc-event-opcodes-stepped-over.md`, "The server status of an
    /// actor"). A door, lift or ship stays drawn at
    /// [`STATUS_4`] and [`STATUS_5`].
    pub const HIDDEN_UNLESS_SHOWN: &[u8] = &[STATUS_4, STATUS_5, STATUS_7];
}

// Retail's decode of the wire movement/animation speed bytes (research/XiPackets
// world/server/0x000E): MovementSpeed2 = Speed * 0.1 yps drives how fast a model walks toward
// its target, and AnimationSpeed = SpeedBase * 0.1 scales walk/run clip playback. The two are
// separate values; the run factor multiplies `speed` only (vendor/server/src/map/entities/
// battleentity.cpp CBattleEntity::UpdateSpeed), never `animationSpeed`. These live in
// kuluu-snapshot so both the session reactor and the render layer read one source of truth.
pub mod speed {
    /// Retail's own decode of the wire speed byte (research/XiPackets world/server/0x000E,
    /// MovementSpeed2 = Speed * 0.1 yps).
    pub const SPEED_TO_YPS: f32 = 0.1;

    // The server does not send a faster speed to a mounted player; LSB caps its mount speed at
    // map.MOUNT_SPEED/2 = 40, below the 50 it sends on foot (vendor/server/src/map/entities/
    // battleentity.cpp CBattleEntity::UpdateSpeed). Retail makes up the difference in the client,
    // doubling the decoded speed while mounted and then clamping (research/XIClient/src/XIClient/source/World/
    // Actor/ControllableActor.cpp ControllableActor::StepControl). Taking the packet at face value
    // therefore makes mounting slower.
    pub const MOUNTED_SPEED_MULTIPLIER: f32 = 2.0;

    /// The retail client's movement ceiling in yalms per second (ControllableActor::StepControl).
    pub const MAX_MOVE_SPEED_YPS: f32 = 30.0;

    /// The speed LSB sends an unmounted PC, which every "step per tick" budget in the reactor is
    /// calibrated against (vendor/server/src/map/entities/battle_entity.cpp CBattleEntity::UpdateSpeed).
    pub const BASE_PACKET_SPEED: u8 = 50;

    /// The movement rate a walk/run clip is authored at: the base packet speed decoded to yalms per
    /// second. Retail's AnimationSpeed (SpeedBase * 0.1) scales clip playback relative to this, so a
    /// slower mob walks in slow motion and a faster one in fast forward (research/XiPackets
    /// world/server/0x000E).
    pub const AUTHORED_ANIM_RATE: f32 = BASE_PACKET_SPEED as f32 * SPEED_TO_YPS;

    /// Yalms per second for a decoded packet speed. `speed_base` is a separate value retail keeps but
    /// does not spend on the movement rate; StepControl reads only the doubled-and-clamped `speed`, so
    /// scaling by `speed / speed_base` would under-drive a mounted PC rather than over-drive it.
    pub const fn move_speed_yps(packet_speed: u8, mounted: bool) -> f32 {
        let speed = packet_speed as f32 * SPEED_TO_YPS;
        let speed = if mounted {
            speed * MOUNTED_SPEED_MULTIPLIER
        } else {
            speed
        };
        speed.min(MAX_MOVE_SPEED_YPS)
    }

    /// Movement rate as a multiple of the unmounted run the callers' per-tick step budgets are sized for.
    pub fn move_speed_ratio(packet_speed: u8, mounted: bool) -> f32 {
        move_speed_yps(packet_speed, mounted) / move_speed_yps(BASE_PACKET_SPEED, false)
    }

    // research/XIClient/src/XIClient/source/World/Actor/ControllableActor.cpp ControllableActor::AdjustAnalogKeyLength
    // research/XIClient/src/XIClient/source/World/Actor/BaseActor.cpp BaseActor::GetWalkSpeed
    pub const WALK_SPEED_DIVISOR: f32 = 3.0;

    /// The walk-lock multiplier on a run speed: the analog walk band's length.
    pub const WALK_SPEED_SCALE: f32 = 1.0 / WALK_SPEED_DIVISOR;

    /// BaseActor::GetWalkSpeed: the raw packet speed over three, with neither the mount doubling
    /// nor the clamp `move_speed_yps` applies.
    pub const fn walk_speed_yps(packet_speed: u8) -> f32 {
        packet_speed as f32 * SPEED_TO_YPS / WALK_SPEED_DIVISOR
    }

    /// Walk/run clip playback scale for a decoded animationSpeed byte, relative to the authored
    /// rate. Retail's AnimationSpeed = SpeedBase * 0.1 yps (research/XiPackets world/server/0x000E)
    /// and the clips are authored at AUTHORED_ANIM_RATE, so the ratio is the playback multiplier:
    /// a slower base walks in slow motion, a faster one in fast forward. A zero base (LSB ships
    /// NPCs with speedsub 0) carries no authored rate, so it plays at 1.0 instead of freezing.
    pub const fn anim_rate_scale(speed_base: u8) -> f32 {
        if speed_base == 0 {
            return 1.0;
        }
        (speed_base as f32 * SPEED_TO_YPS) / AUTHORED_ANIM_RATE
    }
}

impl Entity {
    /// Whether the entity draws and reads as dead: its HP is 0. An NPC or a fixture also needs the
    /// defeated animation byte (2 or 3). The reference draws one with HP 0 and an idle byte
    /// standing, under its usual name colour
    /// (docs/npc-dead-field-research-implement-084c-w713-20261226.json).
    pub fn is_dead(&self) -> bool {
        self.hp_pct == Some(0)
            && (!matches!(self.kind, EntityKind::Npc | EntityKind::Other)
                || matches!(self.animation, 2 | 3))
    }

    /// The server-declared hide-name bit, retained for existing non-label consumers.
    /// Overhead labels use [`Self::overhead_name_hidden`] instead.
    pub fn name_hidden(&self) -> bool {
        self.name_vis.is_some_and(|v| v & NAMEVIS_HIDE_NAME != 0)
    }

    /// NPC overhead labels follow the executable's name flag, independently of targetability.
    /// The NPC force-visible flag shares the decoded `play_online` field with PCs.
    pub fn overhead_name_hidden(&self) -> bool {
        if matches!(self.kind, EntityKind::Pc) {
            return self.name_hidden();
        }
        (self.name_hidden() || self.name_vis_marks_npc_nameless()) && !self.char_flags.play_online
    }

    fn name_vis_marks_npc_nameless(&self) -> bool {
        self.name_vis.is_some_and(|flags| flags & 0x20 != 0)
    }

    /// The 0x20 name flag or the force-visible flag hides the target gauge; the hide-name bit leaves it.
    /// Model-class suppression is resolved separately by the presentation owner.
    pub fn target_hp_hidden_by_flags(&self) -> bool {
        !matches!(self.kind, EntityKind::Pc)
            && (self.name_vis_marks_npc_nameless() || self.char_flags.play_online)
    }

    /// The look the model is built from: the costume model while there is one, else
    /// [`Entity::look`].
    pub fn drawn_look(&self) -> Option<EntityLook> {
        self.costume
            .map(|modelid| EntityLook::Standard { modelid })
            .or(self.look)
    }

    /// A standard look with a marker-class model id: invisible NPC bodies (home points, house
    /// doors, auction counters), gathering sparkles and `???` markers.
    pub fn marker_class_model(&self) -> bool {
        matches!(
            self.look,
            Some(EntityLook::Standard { modelid })
                if MARKER_CLASS_MODELS.iter().any(|range| range.contains(&modelid))
        )
    }

    /// Whether `/follow` refuses this actor, and ends a follow of it: a marker-class model or a
    /// hidden actor. A static reading of the reference's actor test (pin 4cb22de1), not
    /// observed in a trial.
    pub fn follow_refused(&self) -> bool {
        self.marker_class_model() || self.is_invisible()
    }

    /// LSB STATUS_TYPE::INVISIBLE: the server hides the model entirely —
    /// worms between dive and surface (vendor/server/src/map/ai/controllers/
    /// mob_controller.cpp). The vendored source only sets it on mobs; players
    /// phase via namevis 0x80 instead. Hides model + nameplate; targeting is
    /// already gated by [`Entity::status_selectable`].
    ///
    /// It also covers [`Self::hidden_unless_shown`] and [`Self::visibility_gated`] actors.
    pub fn is_invisible(&self) -> bool {
        self.status == status_type::INVISIBLE
            || self.hidden_unless_shown()
            || (self.status == status_type::DISAPPEAR
                && matches!(self.look, Some(EntityLook::Transport { .. })))
            || self.visibility_gated()
    }

    /// A non-player at one of the [`status_type::HIDDEN_UNLESS_SHOWN`] statuses.
    pub fn hidden_unless_shown(&self) -> bool {
        let scenery = matches!(
            self.look,
            Some(EntityLook::Door { .. } | EntityLook::Transport { .. })
        );
        !matches!(self.kind, EntityKind::Pc)
            && status_type::HIDDEN_UNLESS_SHOWN.contains(&self.status)
            && (!scenery || self.status == status_type::STATUS_7)
    }

    /// A server-created (dynamic) entity that the server lists before its real spawn. Its status is
    /// `DISAPPEAR`, its look is often the pool's, and its kind is not yet the spawned kind, so the
    /// slot index tells it apart. The reference builds no actor for it
    /// (docs/motionless-body-model-change-observations-20261221.json). Static zone NPCs are left
    /// out, because an event can show one while its status is `DISAPPEAR`.
    pub fn is_unspawned_dynamic(&self) -> bool {
        self.status == status_type::DISAPPEAR && self.act_index >= DYNAMIC_INDEX_START
    }

    /// A 0x00E actor whose General update sets bit 31 of the word at packet offset
    /// 0x24, and which the s2c 0x077 visibility list does not name. The reference hides
    /// and suspends such an actor, so its auto-run effects stop
    /// (`docs/actor-auto-run-generator-observations-20261129.json`).
    ///
    /// On a 0x00D player the same bit is the auto-party flag, so players are exempt.
    pub fn visibility_gated(&self) -> bool {
        !matches!(self.kind, EntityKind::Pc)
            && self.char_flags.auto_party
            && !self.char_flags.visibility_listed
    }

    /// LSB `Flags1.InvisFlag` (bit 29): player-invisibility — a GM hiding
    /// themselves or an EFFECTFLAG_INVISIBLE status effect. The server sets it
    /// for PCs only (vendor/server/src/map/packets/char_update.cpp CCharUpdatePacket::updateWith), so the
    /// kind gate is part of the fact, not a render preference. Unlike
    /// [`Entity::is_invisible`] (STATUS_TYPE on mobs) this never gates targeting:
    /// retail keeps invisible players targetable and draws nothing instead.
    pub fn invis_flag(&self) -> bool {
        matches!(self.kind, EntityKind::Pc) && self.char_flags.invis
    }

    // Blacklist (not whitelist) so an undecoded byte fails open, staying targetable.
    fn status_selectable(&self) -> bool {
        use status_type::*;
        !matches!(
            self.status,
            DISAPPEAR
                | INVISIBLE
                | STATUS_4
                | STATUS_5
                | CUTSCENE_ONLY
                | STATUS_7
                | STATUS_18
                | SHUTDOWN
        )
    }

    /// A server-side door NPC. Doors classify to `EntityKind::Other` but are
    /// interactable: retail sends a Talk (0x01A, action 0x00) on the door's
    /// act_index and the door's onTrigger lua drives open/confirm/zone-change.
    /// `look.size == 0x02` identifies a door (LSB `MODEL_DOOR`, which picks the
    /// 0x00E look encoding in vendor/server/src/map/packets/entity_update.cpp).
    /// The only Talk gate LSB puts on it is the Monstrosity guard in
    /// `GP_CLI_COMMAND_ACTION::process`
    /// (`GP_CLI_COMMAND_ACTION_ACTIONID::Talk`, vendor/server/src/map/packets/c2s/0x01a_action.cpp),
    /// which lets a MON use doors and nothing else. The general Talk path
    /// applies no size filter: any NPC within range that `IsSpawned()` with
    /// `status == STATUS_TYPE::NORMAL` (or the player in a Mog House) is
    /// triggered. Limiting `EntityKind::Other` to doors is this client's own
    /// choice; size 3/4 decode to `Transport` (elevators/airships), which stay
    /// non-interactable.
    pub fn is_door(&self) -> bool {
        matches!(self.look, Some(EntityLook::Door { .. }))
    }

    /// The server-side precondition for a door Talk to fire its onTrigger:
    /// LSB's general trigger path (`GP_CLI_COMMAND_ACTION::process`,
    /// vendor/server/src/map/packets/c2s/0x01a_action.cpp) requires
    /// `status == STATUS_TYPE::NORMAL` (vendor/server/data/enums/status.yaml).
    /// Otherwise nothing triggers and the handler falls through to the
    /// `GP_SERV_COMMAND_EVENTUCOFF` release it answers every unlocked Talk with.
    /// Doors do ship with other statuses (DISAPPEAR, STATUS_4, CUTSCENE_ONLY in
    /// vendor/server/sql/npc_list.sql), all already rejected by the blacklist;
    /// the exact match here mirrors the server condition instead of relying on
    /// that blacklist staying complete.
    pub fn is_door_triggerable(&self) -> bool {
        self.is_door() && self.status == status_type::NORMAL
    }

    /// Selectable by click / `<t>`. Dead players stay selectable so a healer can
    /// target them to Raise; dead mobs/NPCs do not. `Other` entities are not
    /// selectable except doors, whose Talk interaction is the retail door flow
    /// and which the server only answers while [`Entity::is_door_triggerable`].
    /// Targetability authority is the server's untargetable bit (flags1
    /// TargetOffFlag = LSB m_flags FLAG_UNTARGETABLE for NPC/MOB) — namevis
    /// never gates targeting upstream. A [`Self::visibility_gated`] actor is
    /// hidden, and the reference's Tab takes no hidden actor
    /// (docs/tab-target-cycle-reference-spec-20261221.md, Candidates).
    pub fn is_targetable(&self) -> bool {
        if !self.status_selectable() || self.visibility_gated() {
            return false;
        }
        if self.char_flags.untargetable {
            return false;
        }
        if matches!(self.kind, EntityKind::Other) && !self.is_door() {
            return false;
        }
        if self.is_door() && !self.is_door_triggerable() {
            return false;
        }
        !self.is_dead() || matches!(self.kind, EntityKind::Pc)
    }

    /// A gathering point: the Logging, Harvesting, Mining, Excavation or Clamming Point.
    /// The server sends it as a plain NPC, so only its name tells it apart.
    pub fn is_gathering_point(&self) -> bool {
        const KINDS: [&str; 5] = ["Logging", "Harvesting", "Mining", "Excavation", "Clamming"];
        self.name
            .as_deref()
            .and_then(|n| n.strip_suffix(" Point"))
            .is_some_and(|kind| KINDS.contains(&kind))
    }

    /// Eligible for the Tab enemy-cycle: targetable and alive. No corpse cycles,
    /// even an ally's.
    pub fn is_cycle_candidate(&self) -> bool {
        self.is_targetable() && !self.is_dead()
    }
}

/// The [`ChatChannel::GameMessage`] log mode of the player's own death and
/// fall lines. kuluu-session emits it and the chat log colours it.
pub const OWN_DEATH_LOG_MODE: u8 = 38;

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

    /// Chat kind 8 MESSAGE_EMOTION: canned-emote lines (caster name already
    /// embedded in `text`, `sender` empty) and free-form /em (`sender` set,
    /// `text` is the raw emote body).
    Emote,

    /// A `/echo` line: local to this client, never sent (kuluu-next-55j).
    Echo,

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

    /// A line of the second linkshell. The first linkshell keeps
    /// [`ChatChannel::Linkshell`].
    Linkshell2,

    /// A line of the Assist J channel.
    AssistJ,

    /// A line of the Assist E channel.
    AssistE,
}

impl ChatChannel {
    /// Whether a line on this channel reports a battle action: a line of the
    /// battle channel, or one the session moved onto the log mode of a hit,
    /// a miss or a recovery (reference modes 20, 21, 28, 29 and 31), or a
    /// party member's combat line (modes 25, 32 and 37), or a third party's hit or
    /// miss (modes 40 and 41).
    pub fn is_battle_action(self) -> bool {
        matches!(
            self,
            Self::Battle
                | Self::GameMessage {
                    log_mode: Some(20 | 21 | 25 | 28 | 29 | 31 | 32 | 37 | 40 | 41)
                }
        )
    }
}

/// Which colour a run of a chat line takes. Some substitutions render apart from the text
/// around them: the item name in "You find a [lizard tail] on the Rock Lizard." is green
/// against the rest. Unverified: read the colours of a loot line in the reference.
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

/// Whether the local player has acted on a pool item (s2c 0x0D2 `Entry`).
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TreasureEntry {
    #[default]
    None,
    Passed,
    Lotted,
}

/// One occupied treasure-pool slot, as the pool panel renders it.
#[derive(Debug, Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct TreasurePoolSlot {
    pub slot: u8,
    pub item_id: u16,
    pub item_name: String,
    pub count: u32,
    pub dropper: String,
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

/// The reference's log store drops its oldest lines a block of this many at a
/// time (`FFXiMain.dll` 0x1018fea0, build 30261102_0; static read).
pub const CHAT_HISTORY_DROP: usize = 50;

/// The most lines of history. Each of the reference's two log windows keeps
/// twenty full blocks and the block it is filling (0x1018fea0, 0x1018faa0;
/// static read). The reference counts wrapped display rows; this counts
/// messages, in one history both windows list from.
pub const CHAT_HISTORY_CAP: usize = 21 * CHAT_HISTORY_DROP;

/// The oldest lines to drop from a history of `len` lines.
pub fn chat_history_excess(len: usize) -> usize {
    len.saturating_sub(CHAT_HISTORY_CAP)
        .div_ceil(CHAT_HISTORY_DROP)
        * CHAT_HISTORY_DROP
}

/// The log history, shared between a snapshot and its copies. A clone costs a
/// reference count; the first write through a shared copy clones the lines.
/// The wire form is that of `Vec<ChatLine>`.
#[derive(Clone, Default)]
pub struct ChatHistory(Arc<Vec<ChatLine>>);

impl ChatHistory {
    pub fn push(&mut self, line: ChatLine) {
        Arc::make_mut(&mut self.0).push(line);
    }

    pub fn drop_oldest(&mut self, count: usize) {
        if count > 0 {
            Arc::make_mut(&mut self.0).drain(..count);
        }
    }

    /// Whether both hold one allocation, and therefore the same lines.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::ops::Deref for ChatHistory {
    type Target = [ChatLine];

    fn deref(&self) -> &[ChatLine] {
        &self.0
    }
}

impl std::ops::DerefMut for ChatHistory {
    fn deref_mut(&mut self) -> &mut [ChatLine] {
        Arc::make_mut(&mut self.0).as_mut_slice()
    }
}

impl std::fmt::Debug for ChatHistory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl From<Vec<ChatLine>> for ChatHistory {
    fn from(lines: Vec<ChatLine>) -> Self {
        Self(Arc::new(lines))
    }
}

impl FromIterator<ChatLine> for ChatHistory {
    fn from_iter<I: IntoIterator<Item = ChatLine>>(lines: I) -> Self {
        lines.into_iter().collect::<Vec<_>>().into()
    }
}

impl Extend<ChatLine> for ChatHistory {
    fn extend<I: IntoIterator<Item = ChatLine>>(&mut self, lines: I) {
        Arc::make_mut(&mut self.0).extend(lines);
    }
}

impl<'a> IntoIterator for &'a ChatHistory {
    type Item = &'a ChatLine;
    type IntoIter = std::slice::Iter<'a, ChatLine>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl Serialize for ChatHistory {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.as_slice().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for ChatHistory {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::<ChatLine>::deserialize(deserializer).map(Self::from)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChatLine {
    pub channel: ChatChannel,
    pub sender: String,
    pub text: String,
    pub server_ts: u32,

    /// Viewer-local merge key, meaningful only on a local toast: the number of
    /// session chat lines that had already arrived when the toast was pushed.
    /// Server lines key off [`SceneSnapshot::chat_base_seq`] instead.
    #[serde(default)]
    pub local_seq: u64,

    /// Per-substitution colouring, for the lines retail renders multicoloured.
    /// Empty means the whole line takes the channel colour; when set, the
    /// concatenated span text equals `text`.
    #[serde(default)]
    pub spans: Vec<ChatSpan>,

    /// Viewer-local arrival stamp such as `[04:52]`, drawn before the line.
    /// Empty when the line arrived with chat timestamps off. The viewer sets
    /// it, so it stays off the wire.
    #[serde(skip)]
    pub stamp: String,

    /// Who acted on whom, for a third-party hit or miss line (log modes 40
    /// and 41). The Chat Filters rows of those modes split on it.
    #[serde(default)]
    pub relation: Option<ActorRelation>,

    /// The 0x028 action and result this line reports, so the viewer can hold
    /// it until the caster's routine reaches that result. A "defeats" line and
    /// the EXP, limit point and gil lines after it carry the result that
    /// killed. `None` on every other line, including "starts casting" and
    /// "was defeated by".
    #[serde(default)]
    pub result: Option<BattleResultTag>,

    /// The battle result packet, message and actors this line decodes from.
    /// `None` on every non-battle line.
    #[serde(default)]
    pub battle: Option<BattleResultMeta>,
}

/// The language a listed linkshell recruits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConciergeLanguageView {
    Japanese,
    English,
    Other,
}

/// One linkshell of the concierge's recruitment list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConciergeListingRow {
    /// The list slot, 0 to 15.
    pub slot: u8,
    pub group_id: u32,
    pub name: String,
    /// RGBA4444 as the linkshell item stores it, red in the low nibble.
    pub color: u16,
    pub language: Option<ConciergeLanguageView>,
    /// New members the linkshell still wants.
    pub members_left: u8,
}

/// One Blacklist entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlacklistEntryView {
    /// The id the server listed the player under; a delete request carries it.
    pub id: u32,
    pub name: String,
}

/// The answer to a Blacklist edit, as the log line it prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlacklistReply {
    Added,
    Removed,
    FailedAdd,
    FailedRemove,
}

/// The s2c 0x075 objective utility the HUD draws: the countdown box, the
/// progress rows or scoreboard, the help line, and the fence. The session
/// applies each packet's flags to the previous state and clears it on zoning
/// (docs/objective-utility-0x075-observations-20261201.json `behaviour_rules`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ObjectiveView {
    pub countdown: Option<ObjectiveCountdown>,
    pub progress: ObjectiveProgressView,
    /// The help title and description entry numbers. The strip stays until a
    /// packet closes or replaces it, or the player zones.
    pub help: Option<ObjectiveHelp>,
    pub fence: Option<ObjectiveFenceView>,
    /// The gate number of the last packet with flag 0x08.
    pub gate_id: Option<u8>,
}

/// The time-limit box. It stays open at 0:00 until a packet closes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectiveCountdown {
    /// The local wall-clock Unix millisecond at which the countdown reaches
    /// zero, converted from the server timestamp at receipt.
    pub ends_unix_ms: u64,
    /// Remaining seconds below this draw red and pulse.
    pub warn_secs: u32,
}

impl ObjectiveCountdown {
    /// Whole seconds left at `now_unix_ms`, rounded up so the box shows the
    /// full duration on receipt, and zero once the end has passed.
    pub fn remaining_secs(&self, now_unix_ms: u64) -> u64 {
        self.ends_unix_ms.saturating_sub(now_unix_ms).div_ceil(1000)
    }
}

/// One progress row: a name and a percentage bar. `bar` is false for a mode
/// 0xFFFE row whose progress is negative, which draws its name only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectiveRowView {
    pub name: String,
    pub percent: u8,
    pub bar: bool,
}

/// The mode 0x1000 scoreboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectiveScoreboardView {
    pub marchland_score: i32,
    pub stronghold_score: i32,
    /// Bar fill fractions in thousandths.
    pub marchland_fill: u16,
    pub stronghold_fill: u16,
    /// The second bar reads "Balamor's Adumbration" instead of "Stronghold".
    pub stronghold_override: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectiveProgressView {
    #[default]
    None,
    Rows(Vec<ObjectiveRowView>),
    Scoreboard(ObjectiveScoreboardView),
}

/// Entry numbers in the objective help table: the title entry and the
/// description number, which reads entry `description + 19`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectiveHelp {
    pub title: u16,
    pub description: u16,
}

/// The fence circle in world units; `blue` selects blue pillars over red.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ObjectiveFenceView {
    pub x: f32,
    pub z: f32,
    pub radius: f32,
    pub render_distance: f32,
    pub blue: bool,
}

/// The 0x028 result a battle-log line belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleResultTag {
    /// The acting entity whose routine releases the line.
    pub actor_id: u32,

    pub target_id: u32,

    /// Session-assigned number of the 0x028. Lines of one packet share it.
    pub action: u32,

    /// The 0x028 category, which sets how long the viewer waits for the routine.
    pub action_kind: u8,

    /// The result's position among all results of the packet, in packet order.
    pub index: u8,
}

/// The server packet a battle result decoded from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BattlePacketKind {
    /// s2c 0x028 action results.
    #[default]
    Action,
    /// s2c 0x029 battle message.
    Message,
    /// s2c 0x02D battle message 2.
    Message2,
}

impl BattlePacketKind {
    /// The server opcode this packet kind names.
    pub const fn opcode(self) -> u16 {
        match self {
            Self::Action => 0x028,
            Self::Message => 0x029,
            Self::Message2 => 0x02D,
        }
    }
}

/// Which block of a result carries its message.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BattleResultSlot {
    #[default]
    Main,
    AdditionalEffect,
    Reaction,
}

/// The decoded result fields the Damage Display and Chat Filters gates read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleResultMeta {
    pub packet: BattlePacketKind,
    pub message_id: u16,
    pub source_id: u32,
    pub target_id: u32,
    pub slot: BattleResultSlot,
}

/// The actor of a third-party hit or miss line, as the player sees it. The
/// player's own and a party member's lines have modes of their own and carry
/// none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActorRelation {
    /// A player character outside the player's party acts.
    OtherPc,
    /// A monster acts on a character that is neither the player nor a party member.
    MonsterOnOther,
    /// Neither side is the player, a party or alliance member, or a character:
    /// the NPC rows of Config > Chat Filters govern the line.
    Npc,
}

/// The Party > Member List answer as the window needs it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyMemberListView {
    pub state: PartyMemberListState,
    /// Rows in server order; filled when `state` is `Rows`.
    pub rows: Vec<PartyMemberListRow>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartyMemberListState {
    /// No request since the session started or since the last Member List open.
    #[default]
    Idle,
    /// The party id arrived and the search-server query is in flight.
    Pending,
    Rows,
    /// The query failed.
    Unavailable,
}

/// One Member List row. An anonymous member has no nation, jobs, levels,
/// race or rank.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyMemberListRow {
    pub name: String,
    pub leader: bool,
    pub anonymous: bool,
    /// Main and sub job ids.
    pub jobs: Option<(u8, u8)>,
    /// Main and sub levels.
    pub levels: Option<(u8, u8)>,
    pub race: Option<u8>,
    pub nation: Option<u8>,
    pub rank: Option<u8>,
    #[serde(default)]
    pub id: Option<u32>,
    /// The type of the member's search comment, when there is one.
    #[serde(default)]
    pub comment: Option<u32>,
}

/// The Link List answer for one request. `request` and `shell_id` identify the
/// query the rows answer; a consumer applies rows only for the request it sent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkshellRosterView {
    pub state: LinkshellRosterState,
    pub shell_id: u32,
    pub request: u64,
    /// Rows in server order; filled when `state` is `Rows`.
    pub rows: Vec<LinkshellRosterRow>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkshellRosterState {
    /// No request since the session started.
    #[default]
    Idle,
    /// The query is in flight.
    Pending,
    Rows,
    /// The query failed.
    Unavailable,
}

/// One Link List row. An anonymous member has no nation, jobs, levels or race.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkshellRosterRow {
    /// The member's character id, when the search server sent one.
    pub id: Option<u32>,
    pub name: String,
    /// The zone the member is in.
    pub zone: Option<u16>,
    pub anonymous: bool,
    /// Main and sub job ids.
    pub jobs: Option<(u8, u8)>,
    /// Main and sub levels.
    pub levels: Option<(u8, u8)>,
    pub race: Option<u8>,
    pub nation: Option<u8>,
    /// The member's rank in their nation.
    pub nation_rank: Option<u8>,
    /// The member's rank in the listed shell: 1 Linkshell, 2 Pearlsack, 3 Linkpearl.
    #[serde(default)]
    pub linkshell_rank: Option<u8>,
    /// The member wears the listed shell in linkshell slot No.2.
    #[serde(default)]
    pub worn_second: bool,
    /// The member is in a party, of any leader.
    #[serde(default)]
    pub in_party: bool,
    /// The member leads their party.
    #[serde(default)]
    pub party_leader: bool,
}

/// One character who asked to join the party, newest last.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyRequestRow {
    pub id: u32,
    /// The entity index the request carried.
    pub index: u16,
    pub name: String,
}

/// Where a player search looks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerSearchScope {
    /// The player's own zone.
    #[default]
    CurrentArea,
    /// Every known area, as `/sea all` asks.
    World,
    /// Every zone of the player's region: the area list's Current Region.
    Region,
    /// Every known area, as the area list's All Areas row asks.
    AllAreas,
}

/// The player search answer for one query. `revision` is the id the client
/// gave the query; a consumer applies rows only for the revision it sent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSearchView {
    pub state: PlayerSearchState,
    pub revision: u64,
    pub scope: PlayerSearchScope,
    /// The count the search server reported, which can exceed `rows`.
    pub total: u16,
    /// Rows in server order; filled when `state` is `Rows`.
    pub rows: Vec<PlayerSearchRow>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerSearchState {
    /// No query since the zone was entered.
    #[default]
    Idle,
    /// The query is in flight.
    Pending,
    Rows,
    /// The query failed or could not be encoded.
    Unavailable,
}

/// One player search row. An anonymous player has no nation, jobs, levels,
/// race or rank.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSearchRow {
    pub name: String,
    /// The zone the player is in.
    pub zone: Option<u16>,
    pub anonymous: bool,
    /// Main and sub job ids.
    pub jobs: Option<(u8, u8)>,
    /// Main and sub levels.
    pub levels: Option<(u8, u8)>,
    pub race: Option<u8>,
    pub nation: Option<u8>,
    /// The player's rank in their nation.
    pub nation_rank: Option<u8>,
    /// The player is seeking a party.
    #[serde(default)]
    pub seeking: bool,
    /// The player accepts party invitations automatically.
    #[serde(default)]
    pub auto_party: bool,
    #[serde(default)]
    pub mentor: bool,
    #[serde(default)]
    pub away: bool,
    /// The search entry's language bits: 1, 2, 4 and 8.
    #[serde(default)]
    pub languages: u16,
    #[serde(default)]
    pub id: Option<u32>,
    /// The type of the player's search comment, when there is one.
    #[serde(default)]
    pub comment: Option<u32>,
}

/// The last answer to a search comment request. `revision` is the id the
/// client gave the request; it is 0 before the first answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerCommentView {
    pub revision: u64,
    pub id: u32,
    /// The three lines without their padding.
    pub lines: [String; 3],
}

/// A [`PartyMember::zone_no`] that is no zone: the row is another zone's and names none. s2c
/// 0x0E2 with ZoneNo 0 makes one (synthetic provider), where ZoneNo 0 elsewhere means "here".
pub const PARTY_ZONE_NOWHERE: u16 = u16::MAX;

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

    /// The member is the Level Sync designee.
    #[serde(default)]
    pub is_level_sync: bool,
}

impl PartyMember {
    /// Whether the member is in another zone than `zone_id`, the player's. A `zone_no` of 0
    /// means the player's own zone.
    pub fn is_out_of_zone(&self, zone_id: Option<u16>) -> bool {
        self.zone_no != 0 && Some(self.zone_no) != zone_id
    }

    /// The target index a request about the member carries. An index counts within one zone, so
    /// the stored index of a member elsewhere could name another actor here: it is 0, which names
    /// none (docs/stage45-checks-implement-d433-w299-20261227.json).
    pub fn target_index(&self, zone_id: Option<u16>) -> u16 {
        if self.is_out_of_zone(zone_id) {
            0
        } else {
            self.act_index
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyStatusEffects {
    pub id: u32,
    pub icons: Vec<u16>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Diagnostics {
    pub stage: Option<Stage>,
    pub blowfish_status: Option<BlowfishStatus>,
    pub sync_in: Option<u16>,
    pub sync_out: Option<u16>,
    pub last_server_packet_age_ms: Option<u64>,
    pub map_server_addr: Option<String>,
}

/// Published network rates and link health. A `None` health field means the
/// current map connection has not published a sample yet; a measured zero is
/// `Some(0)`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetStats {
    #[serde(default)]
    pub send_bps: u32,
    #[serde(default)]
    pub recv_bps: u32,
    #[serde(default)]
    pub send_health: Option<u8>,
    #[serde(default)]
    pub recv_health: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ReactorGoal {
    Idle,
    Following {
        target_id: u32,
        distance: f32,
    },
    Engaged {
        target_id: u32,
        attack_issued: bool,
    },
    /// Attack sent, server not yet answered; see kuluu-session
    /// ReactorGoalSnapshot::Engaging.
    Engaging {
        target_id: u32,
        attack_issued: bool,
    },
    Pathing {
        x: f32,
        y: f32,
        z: f32,
        waypoints_remaining: u32,
    },
    Banking {
        threshold: u8,
        mog_house_zoneline: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconnectInfo {
    pub downtime_ms: u64,
    pub at_unix_ms: u64,
}

/// The player's Conflict match values: s2c 0x0E6 mode 2 and the Gate Breach
/// bit of s2c 0x037.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfConflict {
    pub petra_count: i32,
    pub gate_breach: bool,
    pub board: ConflictBoard,
}

/// The other s2c 0x0E6 mode 2 values the scoreboard shows. All zero before the
/// first mode 2 packet and after a zone change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictBoard {
    pub score: [i32; 3],
    /// Entry 0 is the own team column (0..=2); the bits of entry 1 name the
    /// nations in the match.
    pub scoreboard: [u16; 2],
    pub match_points: [u8; 3],
    pub match_set: u8,
    /// Brenner burner bits, one 16-bit half per team column.
    pub flammes: u32,
    pub flamme_flg: i32,
}

/// The values of the Ballista match HUD, from s2c 0x072 type 0
/// (docs/ballista-zone286-0x072-hud-observations-implement-084c-w362-20261225.json).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BallistaGauges {
    /// The blue top row.
    pub blue: BallistaBase,
    /// The red bottom row.
    pub red: BallistaBase,
    /// The count beside the star.
    pub stars: u8,
}

/// One team row of [`BallistaGauges`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BallistaBase {
    /// The first bar, in percent.
    pub percent: u8,
    /// This team's part of the share gauge.
    pub share: u16,
    /// The second bar, as the wire carries it.
    pub second: u16,
}

/// The player's own pet as 0x068 PetSync reports it to the owner.
/// The server keeps sending it while the pet is outside entity update range,
/// so it stays when the pet entity leaves the scene.
/// Decoded by `ffxi_proto::decode::PetSync`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PetState {
    pub act_index: u16,
    pub name: Option<String>,
    pub hp_pct: u8,
    pub mp_pct: u8,
    pub tp: u16,
}

/// The Indi aura one character shows. The packed byte of s2c 0x037 and 0x00D sets it; the
/// session lists only characters whose aura bit is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoIndiAura {
    /// The character's server id.
    pub id: u32,
    /// 0..=7 are the ally auras fire, ice, wind, earth, thunder, water, light and dark;
    /// 8..=15 are the same elements for enemies.
    pub element: u8,
    /// The aura size, 0..=3.
    pub size: u8,
}

/// A pet or charmed monster and the act index of its master.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntityMaster {
    pub act_index: u16,
    pub master_act_index: u16,
}

/// The lock a Talk request or event opcode 0x20 takes on the player, and event end or s2c
/// 0x052 mode 0 releases
/// (docs/event-movement-gate-static-trace-implement-0e8f-w16-20261224.json).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlLock {
    pub locked: bool,
    /// The target of a Talk that no event has answered yet. Losing it releases the lock.
    pub pending_talk: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SceneSnapshot {
    pub stage: Stage,
    pub char_name: Option<String>,
    pub zone_id: Option<u16>,
    pub self_pos: Position,
    /// Where a running event draws the player. The player's own position in
    /// [`Self::self_pos`] stays where the event began.
    #[serde(default)]
    pub self_drawn_pos: Option<Position>,
    pub entities: Vec<Entity>,
    pub party: Vec<PartyMember>,

    /// Monotonically increasing counter, bumped on every zone change. Forces
    /// the party-frame content key to differ after a zone transition even when
    /// the party data is byte-identical.
    #[serde(default)]
    pub zone_generation: u64,

    pub chat: ChatHistory,

    /// Absolute index of `chat[0]` in the session's whole chat history, so
    /// `chat_base_seq + i` is a stable id for `chat[i]` that survives both a
    /// full-snapshot resend and `CHAT_HISTORY_CAP` draining. The viewer merges
    /// its own local toasts against this; a position-derived key cannot, because
    /// every resend renumbers it (kuluu-zvc3).
    #[serde(default)]
    pub chat_base_seq: u64,

    pub diagnostics: Diagnostics,

    #[serde(default)]
    pub net_stats: NetStats,

    pub current_goal: Option<ReactorGoal>,

    pub last_reconnect: Option<ReconnectInfo>,

    pub producer_monotonic_ms: u64,

    #[serde(default)]
    pub self_char_id: Option<u32>,

    /// Targid of the player's own up pet, from 0x068 PetSync (sent to the
    /// owner only); `None` while the pet is down.
    /// Decoded by `ffxi_proto::decode::PetSync`.
    #[serde(default)]
    pub self_pet_targid: Option<u16>,

    /// The own pet's state from 0x068 PetSync; `None` after the despawn form,
    /// a zone change or logout.
    #[serde(default)]
    pub own_pet: Option<PetState>,

    /// The player's Conflict match values.
    #[serde(default)]
    pub self_conflict: SelfConflict,

    /// Known masters of pets and charmed monsters, reconciled by the session.
    /// The player's own pet also has the dedicated `self_pet_targid` receipt.
    #[serde(default)]
    pub entity_masters: Vec<EntityMaster>,

    /// The Indi aura of each visible character that shows one, in id order.
    #[serde(default)]
    pub geo_indi_auras: Vec<GeoIndiAura>,

    #[serde(default)]
    pub dialog: Option<DialogState>,

    /// The open Fish Ranking list window, cleared when the event ends or the
    /// character leaves the zone.
    #[serde(default)]
    pub fish_ranking: Option<FishRankingView>,
    /// The Chocobet window an event has open, with the data received for it.
    #[serde(default)]
    pub chocobet: Option<ChocobetView>,

    #[serde(default)]
    pub shop: Option<ShopState>,

    /// `Some` while a delivery box is open (drives the dedicated delivery screen).
    #[serde(default)]
    pub delivery_box: Option<DeliveryBoxState>,

    /// Occupied treasure-pool slots, newest drop last. Empty when the pool is.
    #[serde(default)]
    pub treasure_pool: Vec<TreasurePoolSlot>,

    #[serde(default)]
    pub status_icons: Vec<u16>,

    /// Absolute Unix expiry per `status_icons` entry, 0 for a permanent effect.
    /// Never further out than [`MAX_STATUS_TIMER_SECS`] — the producer clamps a
    /// longer remaining time to the cap.
    #[serde(default)]
    pub status_icon_expiries: Vec<u32>,

    /// (recast group id, absolute expiry) pairs; expiries are local-clock Unix
    /// seconds stamped with [`recast_now_unix`], which all readers must use.
    #[serde(default)]
    pub ability_recasts: Vec<(u16, u32)>,

    #[serde(default)]
    pub logout_countdown: Option<LogoutCountdown>,

    #[serde(default)]
    pub death_homepoint_secs: Option<u32>,

    #[serde(default)]
    pub weather: Option<Weather>,

    /// An open event holds back the K.O. presentation: the pose, the K.O. window and
    /// its input wait for the event end. The HP values are current.
    #[serde(default)]
    pub event_ko_deferred: bool,

    /// How long the change to `weather` fades, in Vana'diel minutes (s2c 0x057
    /// WeatherOffsetTime). Zero shows the weather at once.
    #[serde(default)]
    pub weather_transition_minutes: u16,

    #[serde(default = "default_equipped")]
    pub equipped: [Option<u16>; 16],

    /// Equipped container slots, indexed like `equipped`; absent for older JSON producers.
    #[serde(default = "default_equipped_refs")]
    pub equipped_refs: [Option<EquippedRef>; 16],

    #[serde(default)]
    pub spells_known: Vec<u16>,

    #[serde(default)]
    pub job_abilities_known: Vec<u16>,

    #[serde(default)]
    pub weaponskills_known: Vec<u16>,

    #[serde(default)]
    pub pet_abilities_known: Vec<u16>,

    /// Owned key-item ids (s2c 0x055 GetItemFlag bitsets), sorted ascending —
    /// global id = table * 512 + bit.
    #[serde(default)]
    pub key_items: Vec<u16>,

    /// Subset of `key_items` already examined (LookItemFlag); an owned id not
    /// in here renders the unseen ("new") indicator.
    #[serde(default)]
    pub key_items_seen: Vec<u16>,

    /// Level per job id (index = JOBTYPE; 0 = locked or never levelled) and the
    /// main job, from s2c 0x01B JOB_INFO. Empty until the first JOB_INFO.
    #[serde(default)]
    pub job_levels: Vec<u8>,
    #[serde(default)]
    pub main_job: u8,
    /// Equipment slots the server has locked, bit N for equipment slot N (the
    /// item DAT slot-mask order), from s2c 0x01B JOB_INFO. Zero until then.
    #[serde(default)]
    pub equip_lock_slots: u16,
    /// Mastery rank from s2c 0x01B JOB_INFO. `None` until then.
    #[serde(default)]
    pub mastery_rank: Option<u8>,
    /// The mentor rank of s2c 0x01B; zero until it arrives.
    #[serde(default)]
    pub mentor_rank: u8,
    /// Above 0 when s2c 0x01B lets a non-mentor rate Assist lines.
    #[serde(default)]
    pub can_thumbs_up_mentor: u8,
    /// Bit N set = the Master Levels window lists JOBTYPE N, from s2c 0x01B.
    #[serde(default)]
    pub job_mastery_flags: u32,
    /// Master level per job id from s2c 0x01B. Empty until then.
    #[serde(default)]
    pub job_mastery_levels: Vec<u8>,
    /// Raw skill table from s2c 0x062 CLISTATUS2 (index = skill id). Empty until
    /// the first CLISTATUS2. See ffxi_proto::decode::CliStatus2 for the encoding.
    #[serde(default)]
    pub skill_base: Vec<u16>,
    /// Raw s2c 0x113 / 0x118 CURRENCIES bodies; empty until received. See
    /// ffxi_proto::decode::CurrencyField.
    #[serde(default)]
    pub currencies_1: Vec<u8>,
    #[serde(default)]
    pub currencies_2: Vec<u8>,

    /// Every known item container (main bag + Mog House/global storage), sorted
    /// by container id. Ids are LSB CONTAINER_ID (`ffxi_proto::map::container`).
    #[serde(default)]
    pub containers: Vec<ContainerView>,

    /// Placed furnishings among the container items, in container and slot
    /// order. Each comes from the item's own extdata, so it follows the item
    /// as it moves or leaves.
    #[serde(default)]
    pub furnishings: Vec<FurnishingPlacement>,

    /// The augment words of augmented items among the container items, in
    /// container and slot order. Each comes from the item's own extdata
    /// (s2c 0x020), so it follows the item as it moves or leaves.
    #[serde(default)]
    pub item_augments: Vec<ItemAugments>,

    /// The augment header of container items whose extdata byte 0 is 2 or 3,
    /// and of items the client decodes from extdata whatever that byte holds,
    /// in container and slot order.
    #[serde(default)]
    pub item_augment_headers: Vec<ItemAugmentHeader>,

    #[serde(default)]
    pub item_escutcheons: Vec<ItemEscutcheon>,

    /// The extra item help line of a held item, in container and slot order.
    #[serde(default)]
    pub item_help_lines: Vec<ItemHelpLine>,

    #[serde(default)]
    pub stats: Option<CharStats>,

    /// The bazaar currently being browsed (View Wares from the Check window).
    #[serde(default)]
    pub bazaar: Option<BazaarView>,

    /// The Auction House surface (counter menu, browse catalog, price history,
    /// sales status). `auction.open` gates the HUD; current gil is read from
    /// `containers` (LOC_INVENTORY slot 0), not duplicated here.
    #[serde(default)]
    pub auction: AuctionUi,

    /// Total play time in seconds when the server last reported it.
    #[serde(default)]
    pub play_time_s: u64,

    /// The [`recast_now_unix`] second of that report; zero before any report.
    #[serde(default)]
    pub play_time_synced_unix: u32,

    /// The Blacklist, in the order the server sent it.
    #[serde(default)]
    pub blacklist: Vec<BlacklistEntryView>,

    /// The last Blacklist edit answer with a running number, so a viewer
    /// prints each answer once.
    #[serde(default)]
    pub blacklist_reply: Option<(u32, BlacklistReply)>,
    /// The linkshell concierge's recruitment list, in slot order (s2c 0x048).
    #[serde(default)]
    pub concierge_listing: Vec<ConciergeListingRow>,

    /// The s2c 0x075 objective utility state.
    #[serde(default)]
    pub objective: ObjectiveView,

    /// Self fishing state, present while the player is fishing. Drives the self pose and
    /// the mini-game HUD.
    #[serde(default)]
    pub self_fishing: Option<SelfFishing>,

    /// Legacy presentation status, including derived target and local mount updates.
    #[serde(default)]
    pub self_server_status: u8,

    /// 0x037 `Flags1.FreezeFlag`: the server holds the player in place.
    #[serde(default)]
    pub self_frozen: bool,

    /// 0x037 `Flags0.HideFlag`: the server hides the own character from the player.
    #[serde(default)]
    pub self_hide_flag: bool,

    /// The client's own movement lock, separate from a running event.
    #[serde(default)]
    pub control_lock: ControlLock,

    /// The mount the player is riding, or `None` on foot. Self never appears in
    /// the CHAR_PC stream that carries `Entity::mount` for other players, so this
    /// comes from 0x037 instead.
    #[serde(default)]
    pub self_mount: Option<Mount>,

    /// Self casting/action state, present while an issued spell/ability is in
    /// flight. Drives the Enhanced cast bar. Optimistic on send, reconciled by
    /// the server's BATTLE2 start/finish/interrupt.
    #[serde(default)]
    pub self_casting: Option<SelfCasting>,

    /// `Some` while the server has the player inside a Mog House (same zone_id as
    /// the surrounding city); the renderer must re-key zone resources on it.
    #[serde(default)]
    pub myroom: Option<MyRoom>,

    /// `Some(map)` while an event's own scene map (opcode 0x34) is loaded: the
    /// map number whose model DAT is drawn in place of the current zone's. It
    /// can outlast the event.
    /// It is a zone id, or 744 for the roster map.
    #[serde(default)]
    pub event_scene_zone: Option<u16>,

    /// `Some(zone)` when s2c 0x00A `MapNumber` names another zone's area than
    /// `zone_id`: the zone whose model DAT draws the terrain. `zone_id` still keys
    /// the dialog and NPC tables.
    #[serde(default)]
    pub area_zone: Option<u16>,

    /// `Some(id)` while the interior `id` that an event opened (opcode 0x75 case 0)
    /// is shown in place of its shell. It belongs to the scene map when
    /// [`Self::event_scene_zone`] is set, else to the current zone.
    #[serde(default)]
    pub event_scene_sub_area: Option<u16>,

    /// Model scales a running event gave its actors (opcode 0xB6 cases 0x0F
    /// and 0x17). Each replaces the scale the actor's look selects until the
    /// event ends; the local player's can outlast it with its event look. An
    /// actor's event look rides its [`Entity::look`].
    #[serde(default)]
    pub event_actor_scales: Vec<EventActorScale>,

    /// The scene wind pair a running event set (opcode 0x97). `None` outside
    /// an event: [`EventWind::REST`] applies again once the event ends.
    #[serde(default)]
    pub event_wind: Option<EventWind>,

    /// The scene weather a running event set (opcode 0xAE sub 0 or 0x77).
    /// While set it replaces [`Self::weather`] in the scene; `weather` keeps
    /// the server value that 0x78, event end and a zone change return to.
    #[serde(default)]
    pub event_weather: Option<EventWeather>,

    /// Per-actor event flag bits (the actor flag opcodes). Most outlive the
    /// event; see [`EventActorFlags::end_event`] for the ones event end clears.
    #[serde(default)]
    pub event_actor_flags: Vec<EventActorFlags>,

    /// Self actor expansion bit0 from CharSync, used for Safe2 selection.
    /// Unknown after context loss until a fresh local actor update.
    #[serde(default)]
    pub mh_2f_unlocked: Option<bool>,

    /// Whether the Mog House the player stands in belongs to another
    /// character, from the self CharSync. Unknown after context loss until a
    /// fresh local actor update.
    #[serde(default)]
    pub mh_guest: Option<bool>,

    /// Whether the player's own Mog House is open to visitors, from the self
    /// CharSync. Unknown after context loss until a fresh local actor update.
    #[serde(default)]
    pub mh_open: Option<bool>,

    /// `SubMapNumber` from 0x00A LOGIN (`PChar->loc.boundary`): the sub-area
    /// interior the server has the character standing in at zone-in, which the
    /// renderer's sub-area latch seeds from. `None` until a login lands. An
    /// event's map load or return sets a present value to none.
    #[serde(default)]
    pub sub_area: Option<u16>,
    #[serde(default)]
    pub voyage: Option<Voyage>,

    /// Job-emote unlock bitfield from s2c 0x11A (bit = job id - 1, bit 0 =
    /// WAR); `None` until the server answers a 0x119 request. Gates the
    /// emote-list menu's Job row.
    #[serde(default)]
    pub emote_jobs: Option<u32>,

    /// Chair unlock bitfield from s2c 0x11A (/sitchair; unused until chairs
    /// exist client-side).
    #[serde(default)]
    pub emote_chairs: Option<u16>,

    /// The most recent complete pair from the server, including unassigned bits.
    #[serde(default)]
    pub chat_filter_words: Option<[u32; 2]>,

    /// The character's config word from the last s2c 0x0B4 or login ConfData.
    /// The solo Party rows and the own seek marker read it.
    #[serde(default)]
    pub config_word: Option<u32>,

    /// The party search language mask from the last s2c 0x0B4: Japanese 1,
    /// English 2, German 4, French 8, Other 16. `None` until it arrives.
    #[serde(default)]
    pub party_languages: Option<u8>,

    /// The character's own search comment lines, as last set or sent.
    #[serde(default)]
    pub own_search_comment: [String; 3],

    /// The character's own bazaar comment from the s2c 0x0CA packet the
    /// server sends at zone entry (its MyFlag is set). `None` until it arrives.
    #[serde(default)]
    pub own_bazaar_message: Option<String>,

    /// Accumulated /check answer (s2c 0x0C9 EQUIP_INSPECT) for the last checked
    /// PC; drives the Check panel grid and job ribbon.
    #[serde(default)]
    pub check: Option<CheckResult>,

    /// s2c 0x0CA answer to the same /check: the target's bazaar message, keyed
    /// only by their name (the packet carries no target id).
    #[serde(default)]
    pub check_message: Option<CheckMessage>,

    /// Server-driven wide-scan (tracking) list and currently tracked target.
    /// Populated from s2c 0x0F4/0x0F5/0x0F6; the viewer renders it without
    /// touching `SessionState` (see `ffxi_proto::map::tracking`).
    #[serde(default)]
    pub widescan: WidescanList,

    /// Server-offered alternative to returning to the home point while dead.
    /// `None` is the ordinary home-point-only menu.
    #[serde(default)]
    pub death_menu_offer: Option<DeathMenuOffer>,

    /// Inviter of a pending party invitation; the Solo frame shows an
    /// invitation icon while it is set (kuluu-next-5te).
    #[serde(default)]
    pub party_invite: Option<String>,
    /// The pending invitation asks to form an alliance.
    #[serde(default)]
    pub party_invite_alliance: bool,

    /// Player-to-player trade state (s2c 0x021-0x025).
    #[serde(default)]
    pub player_trade: PlayerTrade,

    /// The producer has received initial inventory stream completion.
    /// This cached fact does not establish fresh inventory after a zone change or disconnect.
    #[serde(default)]
    pub inventory_initial_load_complete: bool,

    /// Acquisition facts from a valid capacity update; cleared on zone change or disconnect.
    #[serde(default)]
    pub storage_access: Option<StorageAccessFacts>,

    /// Complete self vitals were acquired for this identity in the current map session.
    /// False includes missing data and roster placeholders; numeric zero alone does not establish readiness.
    #[serde(default)]
    pub self_vitals_ready: bool,

    /// Complete spell bitmap receipt; retained across zoning, not proof of current-job freshness.
    #[serde(default)]
    pub spells_known_received: bool,

    /// Full four-set command receipt; false when an older producer omits traits.
    /// Receipt does not establish current job or weapon freshness.
    #[serde(default)]
    pub command_data_received: bool,

    /// None is unknown; Some(empty) is a received empty bitmap, without trait name or eligibility policy.
    #[serde(default)]
    pub job_traits_known: Option<Vec<u16>>,

    /// Last genuine self 0x037 status in the current actor and zone receipt scope.
    /// None is unknown. A received byte does not establish current battle permission or freshness.
    #[serde(default)]
    pub received_self_server_status: Option<u8>,

    /// Dedicated advertised MountID membership; None is unknown and Some(empty) is received empty.
    /// Actor-scoped receipt, retained across same-character zoning, without current-use permission.
    #[serde(default)]
    pub mounts_known: Option<Vec<u8>>,

    /// Genuine LOGIN self word within the native current-actor and zone receipt scope.
    /// None is unknown; this is separate from entity nameplate flags and mode inference.
    #[serde(default)]
    pub received_self_login_form: Option<u16>,

    /// Independent complete CLISTATUS main-job receipt, separate from JOB_INFO main_job.
    #[serde(default)]
    pub received_clistatus_main_job: Option<u8>,

    /// Complete CHAR_STATUS slots in the native current-actor and zone receipt scope.
    /// Outer None is unknown; each inner None is an empty slot, independent from status icons.
    #[serde(default)]
    pub received_self_status_effects: Option<[Option<u16>; 32]>,

    /// Sampled counters from the serial session owner. UI must not run a second countdown.
    /// Zero is a counter value, not current casting permission or received readiness.
    #[serde(default)]
    pub spell_recasts: Option<SpellRecastSnapshot>,

    /// Coherent CLISTATUS job bytes in the native actor and zone receipt scope.
    #[serde(default)]
    pub received_clistatus_jobs: Option<CliStatusJobContext>,

    /// Complete ABIL_RECAST reception, independent from filtered timers and permission.
    #[serde(default)]
    pub ability_recasts_received: bool,

    /// Explicit fresh local initialization and subsequent self chat getter receipts; omission is unknown.
    #[serde(default)]
    pub self_chat_sources: Option<SelfChatSources>,

    #[serde(default)]
    pub held_linkshell_items: Option<HeldLinkshellItems>,

    /// Missing source remains unknown; initialized markers and complete receipts retain distinct meanings.
    #[serde(default)]
    pub self_blue_magic_sources: Option<SelfBlueMagicSources>,

    /// The own automaton set while the main job is Puppetmaster. None is unknown or not PUP.
    #[serde(default)]
    pub self_automaton: Option<SelfAutomaton>,

    /// Complete subtype-five word source. None is unknown and does not establish original source absence.
    #[serde(default)]
    pub received_miscdata_job_operands: Option<[u16; 24]>,

    /// Received regional controls, nation ranks and tally days; None is unknown.
    #[serde(default)]
    pub conquest_world: Option<ConquestWorld>,
    /// Received player points; None is unknown.
    #[serde(default)]
    pub conquest_points: Option<ConquestPoints>,

    /// Party > Member List: the search server's answer for the last request.
    #[serde(default)]
    pub party_member_list: PartyMemberListView,
    /// Received party requests, the View Request list.
    #[serde(default)]
    pub party_requests: Vec<PartyRequestRow>,
    /// Who collects the treasure of the own party or the alliance.
    #[serde(default)]
    pub party_quartermaster: Option<String>,

    /// Linkshell > Link List: the search server's answer for the last request.
    #[serde(default)]
    pub linkshell_roster: LinkshellRosterView,

    /// The player search answer for the last query of this zone.
    #[serde(default)]
    pub player_search: PlayerSearchView,
    /// The search comment of another player, as last read.
    #[serde(default)]
    pub player_comment: PlayerCommentView,
    /// The last crystal synthesis result of this session; None until one arrives.
    #[serde(default)]
    pub synthesis_result: Option<SynthesisResult>,
    /// The zones this character has visited, one bit per zone id, least
    /// significant bit first in each byte; from the zone-in packet. Empty
    /// until the first zone-in. Search > Area counts a region by it.
    #[serde(default)]
    pub zones_visited: Vec<u8>,
    /// The Records of Eminence log from the last s2c 0x111 of this session.
    /// None until the first one arrives; the Quests window reads the
    /// difference.
    #[serde(default)]
    pub roe_active_log: Option<RoeActiveLog>,
    /// Counts the s2c 0x111 arrivals of this session, so the Quests window
    /// sees a refresh that left the log unchanged. Zero before the first one.
    #[serde(default)]
    pub roe_active_log_arrivals: u32,
    /// The quest log received this session (s2c 0x056).
    #[serde(default)]
    pub quest_log: QuestLog,
    /// The mission log received this session (s2c 0x056).
    #[serde(default)]
    pub mission_log: MissionLog,
    /// The Unity Information values received this session.
    #[serde(default)]
    pub unity_info: UnityInfoValues,
    /// The Merit and Job Point balances received this session.
    #[serde(default)]
    pub progression: ProgressionValues,
    /// The map marker registration masks of s2c 0x063 type 6; None until
    /// they arrive.
    #[serde(default)]
    pub map_marker_masks: Option<MapMarkerMasks>,
    /// The Records of Eminence currencies, completed set and readiness.
    #[serde(default)]
    pub roe: RoeState,

    /// The status icons of the other members of the own party in its zone, as
    /// the last s2c 0x076 listed them. A member it did not list has none.
    #[serde(default)]
    pub party_status_effects: Vec<PartyStatusEffects>,
    /// The Maze vouchers and runes s2c 0x0AD unlocked; None until it arrives.
    #[serde(default)]
    pub maze_unlocks: Option<MazeUnlocks>,
    /// The extdata of each Maze Tabula held, in container and slot order.
    #[serde(default)]
    pub maze_tabulae: Vec<MazeTabulaItem>,
    /// The Campaign block s2c 0x071 mode 2 built; None until it arrives.
    #[serde(default)]
    pub campaign: Option<CampaignInfluence>,
    /// The own monster from s2c 0x063 type 3; None until it arrives and
    /// whenever the main job is not Monstrosity.
    #[serde(default)]
    pub self_monster: Option<SelfMonster>,
    /// The main-job monster record with its species levels and variants; None
    /// until s2c 0x044 and 0x063 type 3 arrive.
    #[serde(default)]
    pub monster_roster: Option<MonsterRoster>,
    /// The Colonization block of s2c 0x071 mode 3; None until it arrives.
    #[serde(default)]
    pub colonization: Option<ColonizationInfo>,
    /// The zone-in s2c 0x00A carried the MYROOM login state. The Feretory sends
    /// it without a [`Self::myroom`]; ordinary zones do not send it.
    #[serde(default)]
    pub room_login: bool,
    /// The Ballista match HUD values; None until s2c 0x072 type 0 arrives.
    #[serde(default)]
    pub ballista_gauges: Option<BallistaGauges>,

    /// The chocobo index of the player's own s2c 0x037, which the `/dig` rule reads.
    #[serde(default)]
    pub self_chocobo_index: u8,

    /// 0x037 `Flags1.CharmFlag`: the server has charmed the player.
    #[serde(default)]
    pub self_charmed: bool,

    /// The zone-in s2c 0x00A asks for the Mog House song. Unlike [`Self::myroom`] it includes
    /// the Feretory and excludes the one model that keeps the server's songs.
    #[serde(default)]
    pub mog_house_music: bool,

    /// The King NPCs that the zone arrival's fade-in still waits for: the 0x00A `SendCount`
    /// less those received. Zero when the arrival has none to wait for.
    #[serde(default)]
    pub arrival_entities_awaited: u16,

    /// (recast group id, s2c 0x119 `Calc2`) for the running timers of
    /// [`Self::ability_recasts`] whose `Calc2` is not zero. It comes from the
    /// same packet and changes the charge time of a charge ability.
    #[serde(default)]
    pub ability_charge_adjustments: Vec<(u16, i16)>,

    /// Counts the weather packets the session has applied. The renderer reads a change as a new
    /// request, also when [`Self::weather`] repeats.
    #[serde(default)]
    pub weather_requests: u32,

    /// Each actor's radius byte, in tenths of a yalm, which a command's range test subtracts.
    #[serde(default)]
    pub model_radii: std::collections::BTreeMap<u32, u8>,

    /// The signature names of held items, in container and slot order.
    #[serde(default)]
    pub item_signatures: Vec<ItemSignature>,

    /// The event's open text roll.
    #[serde(default)]
    pub event_text_roll: Option<EventTextRoll>,

    /// The Moogle menu, the house commands and the storage windows refuse the player, for a time
    /// after a job choice. The session owns the time.
    #[serde(default)]
    pub moogle_menu_held: bool,
}

/// The job id of Monstrosity (MON), as `ffxi_proto::monstrosity::MONSTROSITY_JOB`.
pub const MONSTROSITY_JOB: u8 = 23;

/// Whether the own nameplate is a monster's: the icon, and the words with the species. `main_job`
/// is the s2c 0x061 CLISTATUS main job. The login word and the 0x01B job stay on Monstrosity
/// after a job change out of it, because the server keeps the monster record until logout
/// (vendor/server/src/map/packets/s2c/0x01b_job_info.cpp)
/// (docs/monstrosity-exit-route-changejob-implement-d433-w14-20261225.json).
pub fn shows_monster_plate(main_job: Option<u8>) -> bool {
    main_job == Some(MONSTROSITY_JOB)
}

/// The first special instinct value; values below it are `3 * species + tier`.
pub const SPECIAL_INSTINCT_BASE: u16 = 0x300;

/// The species a monipulator wears and the record the MON status panel shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfMonster {
    /// Index into the monipulator item records (`ROM/288/67.DAT`).
    pub species: u16,
    /// The species level; 0 when the level block has not arrived.
    pub level: u8,
    pub rank: u8,
    pub infamy: u16,
    /// The two Naming words worn, as their indices; 0 is no word.
    #[serde(default)]
    pub name_tokens: [u8; 2],
    /// The own party box name from s2c 0x0DF.
    #[serde(default)]
    pub party_name: Option<MonsterPartyName>,
}

/// The species and Naming words that a party box or another player's plate spells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonsterPartyName {
    /// The species shown.
    pub species: u16,
    /// The two Naming word indices; 0 is no word.
    pub words: [u8; 2],
}

/// What the Species and Faculties lists read: the current record and what the
/// player owns.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonsterRoster {
    /// The sub-job flag of the s2c 0x044 record; a c2s 0x102 request echoes it.
    pub sub: bool,
    /// The tier byte of the record; a c2s 0x102 request echoes it.
    pub tier: u8,
    pub species: u16,
    /// Levels by species index; 128 entries until the type 4 block arrives.
    pub levels: Vec<u8>,
    /// Variant ownership, lowest bit first; variant N is species 0x100 + N.
    pub variants: Vec<u8>,
    /// Equipped instinct values of the record; zero is an empty slot.
    pub instincts: [u16; 12],
    /// Two bits for each of 256 species, lowest first: the instinct tiers owned.
    pub instinct_tiers: Vec<u8>,
    /// Special instinct ownership, lowest bit first; bit N is value
    /// [`SPECIAL_INSTINCT_BASE`] + N.
    pub special_instincts: Vec<u8>,
}

impl MonsterRoster {
    pub fn owns_variant(&self, variant: u16) -> bool {
        self.variants
            .get(usize::from(variant / 8))
            .is_some_and(|byte| byte >> (variant % 8) & 1 != 0)
    }

    /// Whether the instinct value is owned: value `3 * species + tier` below
    /// [`SPECIAL_INSTINCT_BASE`], a special instinct from there on.
    pub fn owns_instinct(&self, value: u16) -> bool {
        let Some(special) = value.checked_sub(SPECIAL_INSTINCT_BASE) else {
            let species = value / 3;
            let owned = self
                .instinct_tiers
                .get(usize::from(species / 4))
                .map_or(0, |byte| byte >> (species % 4 * 2) & 0b11);
            return u16::from(owned) > value % 3;
        };
        self.special_instincts
            .get(usize::from(special / 8))
            .is_some_and(|byte| byte >> (special % 8) & 1 != 0)
    }
}

/// One Adoulin area of s2c 0x071 mode 3.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColonizationArea {
    /// Colonization rate in percent.
    pub rate: u8,
    pub bivouacs: u8,
    pub bivouacs_max: u8,
}

/// The coalition ranks, areas and Bayld of s2c 0x071 mode 3.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColonizationInfo {
    /// Pioneers, Peacekeepers, Couriers, Scouts, Inventors, Mummers.
    pub coalition_ranks: [u8; 6],
    pub bayld: i32,
    /// Yahse, Ceizak, Hennetiel, Yorcia, Morimar, Marjami, Kamihr, Ra'Kaznar.
    #[serde(default)]
    pub areas: [ColonizationArea; 8],
}

/// Campaign region data assembled from the parts of s2c 0x071 mode 2.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignInfluence {
    pub allied_notes: i32,
    /// Controlled area counts, in packet order.
    pub controlled: [u8; 4],
    pub nations: [CampaignNation; 7],
    /// None for a zone no part has named.
    pub zones: [Option<CampaignZone>; 26],
    /// Advances when a packet completes the table. A map view that opened at an
    /// earlier value waits for the next one.
    pub refresh: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignNation {
    pub reconnaissance: u8,
    pub morale: u8,
    pub prosperity: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignZone {
    pub battle: bool,
    pub owner: u8,
    pub fortifications: u16,
    pub fortifications_max: u16,
    pub resources: u16,
    pub resources_max: u16,
    pub heroism: u8,
    pub influence: [u8; 4],
}

/// The Besieged block of s2c 0x05E.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BesiegedInfo {
    pub al_zahbi_orders: u8,
    /// Index of the marker that holds the Astral Candescence, 1 to 4.
    pub astral_candescence: u8,
    pub strongholds: [BesiegedStronghold; 3],
    pub imperial_standing: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BesiegedStronghold {
    pub overview_level: u8,
    pub overview_orders: u8,
    pub orders: u8,
    pub forces: u8,
    pub level: u8,
    pub counts: [u8; 2],
}

/// The unlock sets of s2c 0x0AD: bit i of `vouchers` is item 28736 + i, bit i
/// of `runes` is item 28800 + i.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MazeUnlocks {
    pub vouchers: u64,
    pub runes: [u64; 8],
}

/// One held Maze Tabula and its 24 bytes of extdata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MazeTabulaItem {
    pub container: u8,
    pub index: u8,
    pub item_no: u16,
    pub exdata: [u8; 24],
}

/// The text roll an event has open (opcode 0x71 cases 0x50 to 0x55,
/// docs/charts/npc-event-text-roll.md).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventTextRoll {
    /// Picks the text file.
    pub text_id: u16,
    /// The seconds the whole text takes to pass, once the script started it.
    pub seconds: Option<u32>,
    /// Left, top, right and bottom of the backdrop in percent, as the script gave them.
    pub rect: Option<[i32; 4]>,
    /// The backdrop colour; 0 draws no backdrop.
    pub argb: Option<u32>,
}

/// The tabula an event shows view only (opcode 0x71 sub 0x20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MazeTabulaView {
    pub item_no: u16,
    pub exdata: [u8; 24],
}

/// One crystal synthesis result as the server sent it (s2c 0x06F). The codes
/// and their lines are in docs/synthesis-observations.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynthesisResult {
    pub result: u8,
    /// The HQ tier of a success; 0 for NQ.
    pub grade: i8,
    pub count: u8,
    pub item_no: u16,
    pub crystal: u16,
    /// The item id in each material slot of the request, 0 for an empty slot.
    pub materials: [u16; 8],
    /// Advances for each result in the current session, so a repeat of the
    /// same result is still a new receipt.
    pub receipt: u64,
}

/// Whether an s2c 0x06F result code reports a made product: a success or a
/// desynthesis success (docs/synthesis-observations.md).
pub fn synthesis_made_product(result: u8) -> bool {
    matches!(result, 0x00 | 0x0C)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConquestControl {
    Neutral,
    SanDOria,
    Bastok,
    Windurst,
    Beastmen,
    Unknown(u8),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConquestWorld {
    pub ranks: [u8; 3],
    pub controls: [ConquestControl; 19],
    /// The influence summary byte of each region, as received.
    pub influence: [u8; 19],
    pub tally_days: u8,
    /// Advances for each complete response in the current session.
    pub receipt: u64,
    /// None when the server marks Besieged data unavailable.
    #[serde(default)]
    pub besieged: Option<BesiegedInfo>,
    /// The influence share of the current zone's region, in percent: San d'Oria,
    /// Bastok, Windurst, then the beastmen.
    #[serde(default)]
    pub current_shares: [u8; 4],
}

/// One Records of Eminence log slot: an objective id and its progress
/// count. Id zero is an empty slot.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoeLogSlot {
    pub id: u16,
    pub count: u32,
}

/// The quest areas of s2c 0x056, in the order [`QuestLog`] indexes them: San
/// d'Oria, Bastok, Windurst, Jeuno, Other Areas, Outlands, Aht Urhgan,
/// Crystal War, Abyssea, Adoulin, Coalition.
pub const QUEST_AREAS: usize = 11;

/// The bytes of one area's quest bit set; quest `N` is bit `N & 7` of byte
/// `N >> 3`.
pub const QUEST_AREA_BYTES: usize = 32;

/// The current and completed quest bits of each area. `None` until that
/// area's s2c 0x056 port arrived.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestLog {
    pub current: [Option<[u8; QUEST_AREA_BYTES]>; QUEST_AREAS],
    pub completed: [Option<[u8; QUEST_AREA_BYTES]>; QUEST_AREAS],
}

/// The current mission values of s2c 0x056 port 0xFFFF.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionCurrent {
    pub nation: u8,
    pub nation_mission: u16,
    pub zilart: u32,
    pub promathia: u32,
    /// One nibble per chapter counter.
    pub promathia_chapters: u32,
    /// The ACP, AMK and ASA values, one nibble each.
    pub addons: u16,
    pub declined: u16,
    pub adoulin: u32,
    pub rhapsodies: u32,
}

/// The mission ports of s2c 0x056. Each part is `None` until its port arrived.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionLog {
    pub current: Option<MissionCurrent>,
    /// The nations and Zilart, 64 bits each.
    pub nations: Option<[u8; QUEST_AREA_BYTES]>,
    /// Aht Urhgan in bytes 0-7, Wings of the Goddess in 8-15.
    pub aht_urhgan_wings: Option<[u8; QUEST_AREA_BYTES]>,
    /// Campaign rows 0-255 and 256-511.
    pub campaign: [Option<[u8; QUEST_AREA_BYTES]>; 2],
}

/// The Records of Eminence log, one entry per log slot in slot order.
///
/// The server sends the whole log in each s2c 0x111. The slot number
/// carries meaning: slots 43 to 62 hold the Vana'Bout objectives
/// (docs/vanabout-row-unlock-research-20261202.md).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoeActiveLog {
    pub slots: Vec<RoeLogSlot>,
}

impl RoeActiveLog {
    /// Log slots a character can undertake objectives in.
    pub const SET_SLOTS: usize = 30;
    /// The timed-record slot, listed first in Current.
    pub const TIMED_SLOT: usize = 63;
    /// The development-record slot, listed second in Current.
    pub const DEVELOPMENT_SLOT: usize = 42;

    /// The slots the Current list shows, in order: slot 63, slot 42, then
    /// slots 0 to 29, each only when it holds an objective. Slots 43 to 62
    /// are Vana'Bout objectives and never appear. Reference observation:
    /// docs/roe-data-sources-20261215.md section 2.
    pub fn current_slots(&self) -> Vec<(usize, RoeLogSlot)> {
        [Self::TIMED_SLOT, Self::DEVELOPMENT_SLOT]
            .into_iter()
            .chain(0..Self::SET_SLOTS)
            .filter_map(|slot| {
                let entry = *self.slots.get(slot)?;
                (entry.id != 0).then_some((slot, entry))
            })
            .collect()
    }
}

/// The Records of Eminence totals received with s2c 0x110.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoeCurrencies {
    pub sparks: u32,
    pub deeds: u16,
    pub plaudits: u16,
    pub unity_daily_index: u8,
    pub unity_weekly_index: u8,
}

/// Records of Eminence session state beside the active log.
///
/// `ready` flips when s2c 0x110, 0x111 and the last page of 0x112 have all
/// arrived; the Objective List opens only then. Reference observation:
/// docs/roe-data-sources-20261215.md section 2.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoeState {
    pub currencies: Option<RoeCurrencies>,
    /// The completed-objective bit set: 512 bytes once any page arrived,
    /// empty before. Objective `N` is bit `N & 7` of byte `N >> 3`.
    pub completed: Vec<u8>,
    /// The last page of the completed set has arrived.
    pub completed_ready: bool,
    pub ready: bool,
}

impl RoeState {
    pub const COMPLETED_BYTES: usize = 512;

    /// Whether the server marked objective `id` completed.
    pub fn is_completed(&self, id: u16) -> bool {
        self.completed
            .get(usize::from(id >> 3))
            .is_some_and(|byte| byte & (1 << (id & 7)) != 0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConquestPoints {
    pub value: u32,
    pub receipt: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConquestData {
    pub ranks: [u8; 3],
    pub controls: [ConquestControl; 19],
    pub influence: [u8; 19],
    #[serde(default)]
    pub current_shares: [u8; 4],
    pub points: u32,
    pub tally_days: u8,
    /// None when the server marks Besieged data unavailable.
    #[serde(default)]
    pub besieged: Option<BesiegedInfo>,
}

/// Four job bytes received together from one successfully decoded CLISTATUS body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliStatusJobContext {
    pub main_job: u8,
    pub main_level: u8,
    pub sub_job: u8,
    pub sub_level: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpellRecastSource {
    QualifiedOriginalCatalog,
    MissingSource,
    RejectedSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpellRecastUnavailable {
    MissingMetadata,
    MissingEffects,
    MissingDuration,
    UnsupportedDuration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpellRecastBasis {
    ReceivedDuration,
    MetadataFallback,
    EffectOverride,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpellRecastState {
    LocalResetZero,
    Received {
        next_seconds: u16,
        basis: SpellRecastBasis,
    },
    Unavailable(SpellRecastUnavailable),
}

impl SpellRecastState {
    pub fn next_seconds(self) -> Option<u16> {
        match self {
            Self::LocalResetZero => Some(0),
            Self::Received { next_seconds, .. } => Some(next_seconds),
            Self::Unavailable(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellRecastEntry {
    pub spell_id: u16,
    pub state: SpellRecastState,
}

/// Native current-zone policy; reset zeros are local defaults, without original lifecycle equivalence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellRecastSnapshot {
    pub actor_id: u32,
    pub zone_id: u16,
    pub epoch: u64,
    pub revision: u64,
    /// Qualifies the exact spell assets only, not the whole installation.
    pub source: SpellRecastSource,
    /// Sparse replacements; qualified metadata-backed absent entries have a local reset zero.
    pub entries: Vec<SpellRecastEntry>,
}

impl SpellRecastSnapshot {
    pub fn state(&self, spell_id: u16) -> SpellRecastState {
        if self.source != SpellRecastSource::QualifiedOriginalCatalog
            || !(1..=1023).contains(&spell_id)
        {
            return SpellRecastState::Unavailable(SpellRecastUnavailable::MissingMetadata);
        }
        self.entries
            .iter()
            .find(|entry| entry.spell_id == spell_id)
            .map_or(SpellRecastState::LocalResetZero, |entry| entry.state)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpellRecastUpdate {
    pub actor_id: u32,
    pub epoch: u64,
    pub revision: u64,
    pub projection: Option<SpellRecastSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageAccessFacts {
    /// Legacy bounds minus their reserved slot, indexed by container.
    /// Consumers must establish container-specific display policy independently.
    pub legacy_display_capacities: Vec<u16>,
    pub satchel_selectable: bool,
    pub locker_access: bool,
}

/// The other player in a trade: server id and act index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeParty {
    pub id: u32,
    pub act_index: u16,
}

/// One player-trade offer slot. Slot 0 is gil (`count` is the amount); slots
/// 1..=8 are items. A zero count is empty.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerTradeSlot {
    pub item_no: u16,
    pub count: u32,
    /// Own inventory slot (own side only).
    pub inv_index: u8,
}

pub const PLAYER_TRADE_SLOTS: usize = 9;

/// How a trade pane or pending request ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TradeClose {
    /// Either side cancelled or the partner left.
    Cancelled,
    Completed,
    /// The server refused or cancelled the offer (s2c 0x022 kinds 4, 5, 7 and 8).
    Refused,
    /// The server answered with kind 6, which prints no line.
    Silent,
}

/// Player-to-player trade from s2c 0x021 (request), 0x022 (state), 0x023
/// (partner slots) and 0x025 (own slots).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerTrade {
    /// The player whose request is unanswered.
    pub request_from: Option<TradeParty>,
    /// The partner while the pane is open (after 0x022 Start).
    pub partner: Option<TradeParty>,
    pub mine: [PlayerTradeSlot; PLAYER_TRADE_SLOTS],
    pub theirs: [PlayerTradeSlot; PLAYER_TRADE_SLOTS],
    /// The partner pressed OK since the last slot change.
    pub their_lock: bool,
    /// Bumps on every slot update; any update clears both OK locks.
    pub slot_seq: u32,
    /// The last close and a counter that changes with each one.
    pub last_close: Option<(TradeParty, TradeClose)>,
    pub close_seq: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeathMenuOffer {
    Raise,
    Tractor,
}

/// Mirror of `kuluu`'s wide-scan model across the wire boundary. Entries
/// arrive between s2c 0x0F6 ListStart/ListEnd frames and are held one for each
/// ActIndex, in ascending ActIndex; `tracked` follows 0x0F5.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WidescanList {
    pub entries: Vec<WidescanEntry>,
    pub tracked: Option<WidescanTracked>,
}

/// One wide-scan list row. Mirrors `ffxi_proto::decode::WidescanEntry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidescanEntry {
    pub act_index: u16,
    pub level: u8,
    /// Marker category: 0 = char, 1 = npc, 2 = mob (0x0f4_tracking_list.cpp).
    pub kind: u8,
    /// Entity minus self position, server units.
    pub rel_x: i16,
    pub rel_z: i16,
    /// A character's server sName; an NPC's or creature's name from the zone
    /// NPC-name DAT. Empty when that source has none, and then the viewer
    /// lists no row.
    pub name: String,
}

/// The currently tracked entity's absolute position. Mirrors
/// `ffxi_proto::decode::WidescanPos` (raw server coordinates).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WidescanTracked {
    pub act_index: u16,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckLinkshellIcon {
    pub item_id: u16,
    pub rgb: [u8; 3],
}

/// `equipped` is indexed by SAVE_EQUIP_KIND slot id (0 = Main .. 15 = Back);
/// jobs are zero while the target is /anon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckResult {
    pub target_id: u32,
    pub equipped: [Option<u16>; 16],
    /// Extdata bytes 0 and 1 (augment kind and sub-kind) of each equipped slot.
    #[serde(default = "default_equipped_augment_headers")]
    pub equipped_augment_headers: [[u8; 2]; 16],
    pub main_job: u8,
    pub sub_job: u8,
    pub main_job_lv: u8,
    pub sub_job_lv: u8,
    pub master_lv: u8,
    /// Equipped linkshell's name; empty when the target wears no pearl.
    #[serde(default)]
    pub linkshell: String,
    #[serde(default)]
    pub linkshell_icon: Option<CheckLinkshellIcon>,
    #[serde(default)]
    pub ballista: Option<CheckBallista>,
}

/// The Ballista fields of a checked player, from the s2c 0x0C9 general record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckBallista {
    pub chevrons: u32,
    pub second_mark: bool,
    /// The checked character's Ballista team word.
    pub team: u16,
}

/// s2c 0x0CA INSPECT_MESSAGE: the checked PC's bazaar/seek message.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckMessage {
    pub name: String,
    pub message: String,
}

/// The reference sentence for a play time in seconds, with singular units. Under one day the
/// reference leaves the day count out, and it prints a zero hour count after a day count
/// (docs/stage41-check-implement-d433-w250-20261227.json). Not observed: zero hours without days.
pub fn play_time_sentence(total_s: u64) -> String {
    fn unit(n: u64, one: &str, many: &str) -> String {
        format!("{n} {}", if n == 1 { one } else { many })
    }
    let days = total_s / 86_400;
    let hours = total_s % 86_400 / 3_600;
    let minutes = total_s % 3_600 / 60;
    let seconds = total_s % 60;
    let days = match days {
        0 => String::new(),
        days => unit(days, "day", "days") + ", ",
    };
    format!(
        "Total time played is: {days}{}, {} and {}.",
        unit(hours, "hour", "hours"),
        unit(minutes, "minute", "minutes"),
        unit(seconds, "second", "seconds")
    )
}

impl SceneSnapshot {
    /// Total play time in seconds at clock second `now`: the server's report
    /// plus the time since it arrived. `None` before the server reports it.
    pub fn play_time_total_s(&self, now: u32) -> Option<u64> {
        (self.play_time_synced_unix != 0)
            .then(|| self.play_time_s + u64::from(now.saturating_sub(self.play_time_synced_unix)))
    }

    /// True when the character has visited `zone`, by [`Self::zones_visited`].
    /// Bit `n % 8` of byte `n / 8` is zone `n`; an id past the set is not
    /// visited.
    pub fn zone_visited(&self, zone: u16) -> bool {
        self.zones_visited
            .get(usize::from(zone) / 8)
            .is_some_and(|byte| byte >> (zone % 8) & 1 == 1)
    }
}

impl SceneSnapshot {
    /// Whether the player is a monipulator: the zone-in IsMonstrosity word is
    /// set, or the main job is Monstrosity. Menus, the status panel and the
    /// self action menu take their monster variants from this as they open; an
    /// open menu window keeps the variant it opened with.
    pub fn is_monipulator(&self) -> bool {
        self.received_self_login_form.is_some_and(|word| word != 0)
            || self.main_job == MONSTROSITY_JOB
            || self.received_clistatus_main_job == Some(MONSTROSITY_JOB)
    }

    /// Where the player is drawn: the running event's pose, else its own position.
    pub fn drawn_self_pos(&self) -> Position {
        self.self_drawn_pos.unwrap_or(self.self_pos)
    }

    /// The scene wind pair in force: the running event's override, else
    /// [`EventWind::REST`].
    pub fn scene_wind(&self) -> EventWind {
        self.event_wind.unwrap_or(EventWind::REST)
    }

    /// The event flag bits of actor `id`. An actor no event touched has none set.
    pub fn event_actor_flags_of(&self, id: u32) -> EventActorFlags {
        self.event_actor_flags
            .iter()
            .find(|flags| flags.id == id)
            .copied()
            .unwrap_or(EventActorFlags {
                id,
                ..EventActorFlags::default()
            })
    }

    /// The mount `entity` is riding. Self is in `entities` but never receives the
    /// CHAR_PC stream that fills `Entity::mount`, so its mount arrives separately
    /// and has to be folded back in here — every consumer wants the same answer
    /// for self and for everyone else.
    pub fn mount_of(&self, entity: &Entity) -> Option<Mount> {
        if self.self_char_id == Some(entity.id) {
            self.self_mount
        } else {
            entity.mount
        }
    }

    pub fn container(&self, id: u8) -> Option<&ContainerView> {
        self.containers.iter().find(|c| c.id == id)
    }

    /// Container 0 (the main inventory bag), or empty if not yet received.
    pub fn inventory_main(&self) -> &[InventoryItem] {
        self.container(0).map(|c| c.items.as_slice()).unwrap_or(&[])
    }

    /// Whether the server locks the player: the freeze flag, the charm flag, or
    /// status 6 and the pre-overhaul fishing statuses 38-43 and 50-53. The
    /// reference closes its general windows and hides the compass and clock
    /// (docs/runsheets/interaction-lock-triggers-survey-b64a-w51.md). Current
    /// fishing (56-62) has its own owner.
    pub fn self_server_locked(&self) -> bool {
        self.self_frozen
            || self.self_charmed
            || matches!(self.self_server_status, 6 | 38..=43 | 50..=53)
    }

    /// Whether the own character wears a costume model (s2c 0x037 Costume). The reference's
    /// `/heal` and `/sit` refuse then, with or without a status effect.
    pub fn self_wears_costume(&self) -> bool {
        self.self_char_id
            .and_then(|id| self.entities.iter().find(|entity| entity.id == id))
            .is_some_and(|own| own.costume.is_some())
    }

    /// Whether the self player is inside their Mog House. The s2c 0x00A myroom
    /// cluster decides it alone; the party `in_mog_house` flag describes other
    /// members' display state, not ours. Mirrors
    /// `SessionState::self_in_mog_house` on the producer side.
    /// vendor/server/src/map/packets/s2c/0x00a_login.cpp
    pub fn self_in_mog_house(&self) -> bool {
        self.myroom.is_some()
    }

    /// Whether the last zone-in was a room login: a Mog House or the Feretory.
    /// A producer without [`Self::room_login`] still reports the Mog House.
    pub fn entered_by_room_login(&self) -> bool {
        self.room_login || self.myroom.is_some()
    }

    /// Inside a Mog House in a city of the player's home nation. The Layout
    /// and Open Mog rows are available only there
    /// (docs/mog-house-row-availability-observations.json).
    pub fn mog_house_in_home_nation(&self) -> bool {
        self.self_in_mog_house()
            && mog_house_is_home(self.zone_id, self.stats.as_ref().map(|stats| stats.nation))
    }

    /// The Mog House has its second floor: the unlock bit is set, or the
    /// player stands there.
    pub fn mog_house_has_second_floor(&self) -> bool {
        const SECOND_FLOOR: u8 = 2;
        self.mh_2f_unlocked == Some(true)
            || self
                .myroom
                .as_ref()
                .is_some_and(|room| room.sub_map == SECOND_FLOOR)
    }

    /// Inside a Mog House that belongs to another character. An unknown
    /// owner counts as the player's own.
    pub fn self_in_another_mog_house(&self) -> bool {
        self.self_in_mog_house() && self.mh_guest == Some(true)
    }

    /// Inside a Mog House of a gated starting city before the own s2c 0x067
    /// type-2 record of this zone arrived. The reference refuses the house
    /// words then; its test leaves out zones 233 and 237
    /// (docs/charts/slash-commands-mog-house-words.md).
    pub fn self_house_record_pending(&self) -> bool {
        self.self_in_mog_house()
            && self.mh_guest.is_none()
            && self.zone_id.is_some_and(awaits_own_house_record)
    }

    /// The server id of the Moogle of the Mog House, if one is present.
    pub fn house_moogle_id(&self) -> Option<u32> {
        self.entities
            .iter()
            .find(|e| e.kind == EntityKind::Npc && e.name.as_deref() == Some("Moogle"))
            .map(|e| e.id)
    }
}

/// Whether the Mog House of `zone_id` waits for the own house record
/// ([`SceneSnapshot::self_house_record_pending`]).
pub fn awaits_own_house_record(zone_id: u16) -> bool {
    matches!(zone_id, 230..=232 | 234..=236 | 238..=241)
}

/// The nation of a starting city zone: 0 San d'Oria, 1 Bastok, 2 Windurst.
pub fn city_nation(zone_id: u16) -> Option<u8> {
    match zone_id {
        230..=233 => Some(0),
        234..=237 => Some(1),
        238..=242 => Some(2),
        _ => None,
    }
}

/// True when `zone_id` is a city of `nation`. An unknown zone or nation is
/// not home.
pub fn mog_house_is_home(zone_id: Option<u16>, nation: Option<u8>) -> bool {
    nation.is_some() && zone_id.and_then(city_nation) == nation
}

/// One actor's event model scale: `percent` / 100 of its model size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventActorScale {
    pub id: u32,
    pub percent: u16,
}

/// The scene wind pair an event sets with opcode 0x97, as the raw work operands.
/// The pair is the base and the random width of the gust strength.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventWind {
    pub base: i32,
    pub width: i32,
}

impl EventWind {
    /// The pair outside events. The reference client sets it once at startup and
    /// no zone data changes it, so every zone starts and ends an event with it.
    pub const REST: Self = Self { base: 4, width: 10 };
}

/// The scene weather an event shows in place of the server weather.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventWeather {
    /// The weather number, in the packet 0x057 numbering.
    pub weather: u16,
    /// How long the change fades, in Vana'diel seconds. Zero shows it at once.
    pub fade_seconds: u32,
}

/// The name colour every NPC holds at rest (0x17), which 0xAE sub 2 restores.
pub const DEFAULT_EVENT_NAME_COLOUR: u16 = 23;

/// One write of opcode 0xAE subs 1 to 8 to an actor's event-owned fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActorFieldChange {
    NameColour(u16),
    ResetNameColour,
    MotionTag(FourCc),
    /// The word at record offset +0x20C: the area whose light the actor takes, or 0 for the
    /// area of its floor.
    Word20c(u32),
    /// The actor follows the motion frames of `leader`.
    Follow(CutsceneActor),
    Unfollow,
    /// Opcode 0xD8: model rotation axes x, y and z in 4096ths of a turn; `None` keeps an axis.
    Rotation([Option<i32>; 3]),
    ResetRotation,
    /// Opcode 0xAB cases 0x19 to 0x1C: while held, the actor keeps the light area that it has.
    LightAreaHeld(bool),
}

/// The name and the gauge that a running event shows in the target window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventTargetGauge {
    /// Shown up to the first NUL.
    pub name: [u8; 16],
    pub percent: u8,
}

impl EventTargetGauge {
    pub fn text(&self) -> String {
        let end = self.name.iter().position(|&b| b == 0).unwrap_or(16);
        String::from_utf8_lossy(&self.name[..end]).into_owned()
    }
}

/// The share that a 0x59 rate percent names. The reference keeps its usual rate at 0
/// (docs/charts/npc-event-opcodes-stepped-over.md).
fn rate_of_percent(percent: i32) -> f32 {
    if percent == 0 {
        1.0
    } else {
        percent as f32 / 100.0
    }
}

/// One per-actor event flag bit that the actor flag opcodes write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventActorFlag {
    /// 0x33: placement opcodes keep their height instead of snapping to the floor.
    FloorSnapHold,
    /// 0x92: while an event runs, the actor shows no overhead name.
    ExtraA,
    /// 0x94: the actor draws at any distance from the view camera, also after the event.
    ExtraB,
    /// 0x2F event bit.
    Op2f,
    /// 0x61 writes +0x128 bit 0x1, which actor init sets and event end sets
    /// again.
    Op61,
    /// 0x7C writes +0x128 bit 0x20000, which actor init sets and event end
    /// sets again.
    Op7c,
    /// 0x84 asks for the actor's model to be rebuilt. The reference holds the
    /// request in +0x12C bit 0x1 until the actor's next frame update rebuilds
    /// the model and clears it, so no state stays. Its `set` value is not read.
    ModelRebuild,
    /// 0x86 event bit.
    Op86,
    /// 0xA4 event bit.
    OpA4,
    /// 0xA5 event bit.
    OpA5,
    /// 0xC0 event bit.
    OpC0,
    /// 0x95 sets and 0x96 clears event-model mode.
    ModelMode,
    /// 0x95 event-model variant, low bit.
    ModelVariantLow,
    /// 0x95 event-model variant, high bit.
    ModelVariantHigh,
    /// 0x81 holds the actor's blink; event end releases it.
    BlinkHeld,
    /// 0x1E, 0x4A and 0x79 sub 0 and 1 start the actor's talk state toward
    /// the actor with server id `listener`, with `word` as the reference
    /// +0x148 value. Clearing it releases the talk state.
    Talk { word: u16, listener: u32 },
    /// 0x79 sub 2 starts the actor's look toward a point, given as the angles
    /// the reference keeps at +0x14A and +0x14C. Clearing it releases the talk
    /// state.
    LookAtPoint { pitch: i16, yaw: i16 },
    /// 0x7B releases the actor's talk or look state. Its `set` value is not read.
    TalkStopped,
    /// 0x7A case 4 stored a deferred task on the actor. The mark holds until event end.
    DeferredTask,
    /// 0xAB case 8 sets and case 7 clears +0x128 bit 0x2. Event end leaves it.
    IdleSteps,
    /// 0x59 cases 0 and 1 scale the rate of the actor's body turns. `set` false restores it.
    TurnRate { percent: i32 },
    /// 0x59 cases 2 and 3 scale the rate of the actor's head look. `set` false restores it.
    HeadLookRate { percent: i32 },
    /// 0xB6 case 0x15 sets and case 0x14 clears +0x128 bit 0x10, which is
    /// [`CharFlags::untargetable`]. Event end leaves it, and the next server update of the
    /// actor writes it again.
    TargetRefused,
}

/// The event flag bits of one actor, by server id. Most bits last until a zone
/// change; [`Self::end_event`] lists the ones that event end clears.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventActorFlags {
    pub id: u32,
    pub floor_snap_hold: bool,
    pub extra_a: bool,
    pub extra_b: bool,
    pub op_2f: bool,
    /// 0x61 with sub byte bit 0 clear cleared reference +0x128 bit 0x1, which stops
    /// the actor's step sounds, footmarks, ground effects and water rings. The
    /// reference actor init sets that bit, so it reads 1 while this is false.
    #[serde(default)]
    pub op_61_cleared: bool,
    /// 0x7C with a zero sub byte cleared reference +0x128 bit 0x20000. The
    /// reference actor init sets that bit, so it reads 1 while this is false.
    #[serde(default)]
    pub op_7c_cleared: bool,
    pub op_86: bool,
    pub op_a4: bool,
    pub op_a5: bool,
    pub op_c0: bool,
    pub model_mode: bool,
    /// The two-bit event-model variant 0x95 writes; 0x96 leaves it in place.
    pub model_variant: u8,
    /// 0x81 with a zero operand: the eyes stop blinking. The reference keeps
    /// this as a byte on the model object (1 blinks, 0 holds) and sets it back
    /// to 1 at event end.
    #[serde(default)]
    pub blink_held: bool,
    /// The talk state toward another actor: reference +0x12C bit 0x100.
    #[serde(default)]
    pub talking: bool,
    /// The look toward a point (0x79 sub 2): reference +0x12C bit 0x200.
    #[serde(default)]
    pub looking_at_point: bool,
    /// The u16 at reference actor +0x148. Talk start writes it and a release
    /// sets it back to 0. A look toward a point leaves it in place.
    #[serde(default)]
    pub talk_word: u16,
    /// The server id of the actor talk start named as listener. The
    /// reference keeps the listener's actor table index at +0x146 instead.
    /// Read only while `talking` is set.
    #[serde(default)]
    pub talk_listener: u32,
    /// The look angles of 0x79 sub 2, in 1/4096 turn: reference +0x14A and
    /// +0x14C. Read only while `looking_at_point` is set.
    #[serde(default)]
    pub look_pitch: i16,
    #[serde(default)]
    pub look_yaw: i16,
    /// A deferred task (0x7A case 4) is stored on this actor for the running event.
    /// Event end clears it. The reference marks the actor from the first event
    /// line to event end.
    #[serde(default)]
    pub deferred_task: bool,
    /// The percent of the usual body turn rate that 0x59 cases 0 and 1 set. 0 is the usual
    /// rate, as in the reference, and event end restores it.
    #[serde(default)]
    pub turn_rate_percent: i32,
    /// The percent of the usual head look rate that 0x59 cases 2 and 3 set, with the rules of
    /// [`Self::turn_rate_percent`].
    #[serde(default)]
    pub head_look_rate_percent: i32,
    /// The look the server last sent, while an event look (0xB6) replaces it in
    /// [`Entity::look`]. The overhead name rule reads this look's model class.
    #[serde(default)]
    pub server_look: Option<EntityLook>,
    /// 0xAB case 8: the feet also step while the actor plays its idle motion.
    #[serde(default)]
    pub idle_steps: bool,
}

impl EventActorFlags {
    /// The bits this state owns in the reference actor word at +0x120.
    pub fn word_120(&self) -> u32 {
        let mut word = 0;
        if self.floor_snap_hold {
            word |= 0x20_0000;
        }
        if self.op_2f {
            word |= 0x8_0000;
        }
        if self.deferred_task {
            word |= 0x180;
        }
        word
    }

    /// The low half of the reference actor word at +0x148. The high half is
    /// not owned.
    ///
    /// A release (0x7B or event end) writes 0xFFFF in the reference. The
    /// actor's next frame update turns the look off and writes 0, so 50 ms
    /// samples never show 0xFFFF. Kuluu writes the 0 at once. The frame update
    /// does this only for a `CXiSkeletonActor` model, and Kuluu treats every
    /// actor as one.
    pub fn word_148(&self) -> u32 {
        u32::from(self.talk_word)
    }

    /// Return to the spawn talk state, as a reference release does. The
    /// reference leaves +0x146, +0x14A and +0x14C in place, but nothing reads
    /// them while both talk bits are clear, so Kuluu clears them too.
    fn release_talk(&mut self) {
        self.talking = false;
        self.looking_at_point = false;
        self.talk_word = 0;
        self.talk_listener = 0;
        self.look_pitch = 0;
        self.look_yaw = 0;
    }

    /// The model variant the reference rebuilds the model with while 0x95's
    /// event-model mode holds. Outside it the reference uses the actor's own
    /// variant, which Kuluu does not hold, so this reads `None`.
    pub fn event_model_variant(&self) -> Option<u8> {
        self.model_mode.then_some(self.model_variant & 3)
    }

    /// The bits this state owns in the reference actor word at +0x128. An
    /// actor no event touched reads bits 0x1 and 0x20000 set, as reference
    /// actor init leaves them.
    pub fn word_128(&self) -> u32 {
        u32::from(!self.op_61_cleared)
            | u32::from(self.idle_steps) << 1
            | u32::from(!self.op_7c_cleared) << 17
    }

    /// The bits this state owns in the reference actor word at +0x12C.
    pub fn word_12c(&self) -> u32 {
        [
            (self.extra_a, 0x1_0000),
            (self.extra_b, 0x2_0000),
            (self.op_86, 0x8),
            (self.op_a4, 0x400_0000),
            (self.op_a5, 0x800),
            (self.op_c0, 0x1000),
            (self.model_mode, 0x8_0000),
            (self.talking, 0x100),
            (self.looking_at_point, 0x200),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .fold(u32::from(self.model_variant & 3) << 20, |w, (_, bit)| {
            w | bit
        })
    }

    /// Set or clear one bit.
    pub fn assign(&mut self, flag: EventActorFlag, set: bool) {
        match flag {
            EventActorFlag::FloorSnapHold => self.floor_snap_hold = set,
            EventActorFlag::ExtraA => self.extra_a = set,
            EventActorFlag::ExtraB => self.extra_b = set,
            EventActorFlag::Op2f => self.op_2f = set,
            EventActorFlag::Op61 => self.op_61_cleared = !set,
            EventActorFlag::Op7c => self.op_7c_cleared = !set,
            // Kuluu holds no model-rebuild request: the drawn model is not
            // destroyed and built again, so bit 0x1 is never seen.
            EventActorFlag::ModelRebuild => {}
            EventActorFlag::Op86 => self.op_86 = set,
            EventActorFlag::OpA4 => self.op_a4 = set,
            EventActorFlag::OpA5 => self.op_a5 = set,
            EventActorFlag::OpC0 => self.op_c0 = set,
            EventActorFlag::ModelMode => self.model_mode = set,
            EventActorFlag::ModelVariantLow => {
                self.model_variant = self.model_variant & !1 | u8::from(set);
            }
            EventActorFlag::ModelVariantHigh => {
                self.model_variant = self.model_variant & !2 | u8::from(set) << 1;
            }
            EventActorFlag::BlinkHeld => self.blink_held = set,
            EventActorFlag::DeferredTask => self.deferred_task = set,
            EventActorFlag::IdleSteps => self.idle_steps = set,
            // The server writes the same bit, so the actor record holds it.
            EventActorFlag::TargetRefused => {}
            EventActorFlag::TurnRate { percent } => {
                self.turn_rate_percent = if set { percent } else { 0 };
            }
            EventActorFlag::HeadLookRate { percent } => {
                self.head_look_rate_percent = if set { percent } else { 0 };
            }
            EventActorFlag::Talk { word, listener } if set => {
                self.talking = true;
                self.looking_at_point = false;
                self.talk_word = word;
                self.talk_listener = listener;
            }
            EventActorFlag::LookAtPoint { pitch, yaw } if set => {
                self.talking = false;
                self.looking_at_point = true;
                self.look_pitch = pitch;
                self.look_yaw = yaw;
            }
            EventActorFlag::Talk { .. }
            | EventActorFlag::LookAtPoint { .. }
            | EventActorFlag::TalkStopped => {
                self.release_talk();
            }
        }
    }

    /// Release the bits that last only for the event; event end calls this.
    ///
    /// The reference sets the blink byte back to 1 in its event-end pass. It
    /// clears +0x12C bit 0x10000 (0x92) at event end, as a paired reading
    /// shows, while 0x94's bit 0x20000 stays. The same pass clears +0x120 bit
    /// 0x200000 (0x33 hold) and releases the talk state as 0x7B does. It keeps
    /// bit 0x80000 (0x2F): a paired reading (zone 102 event 209, indexes 672
    /// and 673) shows the bit still set 10 s after event end. A zone change
    /// clears it.
    ///
    /// The event-end pass that resets the blink byte also sets +0x128 bits
    /// 0x1 and 0x20000 again, undoing 0x61 and 0x7C, and clears +0x12C bits
    /// 0x8 (0x86), 0x800 (0xA5) and 0x4000000 (0xA4). That comes from a static
    /// reading (docs/event-vm-0x7c-and-event-end-pass-spec-impl-131d-i16-20261209.json).
    /// Paired readings confirm the 0x7C restore (zone 50 event 3036) and the
    /// 0x86 clear (zone 245 event 10013); the 0xA4 and 0xA5 clears are not
    /// paired yet. The pass leaves 0xC0's bit 0x1000 and 0xAB's +0x128 bit 0x2 in place.
    pub fn end_event(&mut self) {
        self.release_talk();
        self.op_61_cleared = false;
        self.op_7c_cleared = false;
        self.op_86 = false;
        self.op_a4 = false;
        self.op_a5 = false;
        self.blink_held = false;
        self.extra_a = false;
        self.floor_snap_hold = false;
        self.deferred_task = false;
        self.turn_rate_percent = 0;
        self.head_look_rate_percent = 0;
    }

    /// The body turn rate as a share of the usual rate.
    pub fn turn_rate(&self) -> f32 {
        rate_of_percent(self.turn_rate_percent)
    }

    /// The head look rate as a share of the usual rate.
    pub fn head_look_rate(&self) -> f32 {
        rate_of_percent(self.head_look_rate_percent)
    }

    /// The height a placement opcode leaves the actor at: the height it set
    /// while the floor-snap hold is on, else the collision floor. A ground
    /// query that finds no floor also keeps the set height.
    pub fn placed_height(&self, set_height: f32, floor_height: Option<f32>) -> f32 {
        match floor_height {
            Some(floor) if !self.floor_snap_hold => floor,
            _ => set_height,
        }
    }
}

/// s2c 0x00A myroom cluster; `model` is an interior model id, not a zone id —
/// resolve via `ffxi_dat::zone_dat::effective_zone_dat_file_id`
/// (vendor/server/src/map/packets/s2c/0x00a_login.cpp GetMogHouseModelID).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MyRoom {
    pub model: u16,
    pub sub_map: u8,
}

/// On-screen fishing arrow during the active mini-game state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FishingArrow {
    pub left: bool,
    pub golden: bool,
}

/// Self casting/action view for the renderer/HUD cast bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfCasting {
    /// Display name of the spell/ability being performed (already resolved).
    pub name: String,
    /// Milliseconds elapsed since the action started.
    pub elapsed_ms: u32,
    /// Total expected duration in milliseconds (spell castTime, or the JA/WS/RA
    /// animation lock). The bar fill fraction is `elapsed_ms / total_ms`.
    pub total_ms: u32,
    /// Set once the action was interrupted (moved mid-cast, paralyzed, …); the
    /// bar flashes then clears.
    pub interrupted: bool,
}

/// Which "something caught the hook" line the server sent; retail labels the
/// mini-game bar off it (research/xim FishHppUi.kt).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FishSize {
    Small,
    Large,
}

impl FishSize {
    pub fn label(self) -> &'static str {
        match self {
            FishSize::Small => "Small Fish",
            FishSize::Large => "Large Fish",
        }
    }
}

/// Self fishing view for the renderer/HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelfFishing {
    /// Macro-state phase 0..=6 for self pose selection (see `ffxi_actor::fishing_clip`).
    pub phase: u8,
    /// Fish max stamina, present once a fish bites (for the HUD bar denominator).
    pub fish_max: u16,
    /// Current fish stamina, for the HUD bar.
    pub fish_hp: u16,
    /// The arrow the player must react to, if any.
    pub arrow: Option<FishingArrow>,
    /// Hooked-fish size, once the server's hook message has landed.
    #[serde(default)]
    pub size: Option<FishSize>,
    /// The s2c 0x115 flag byte of the fight: bit 0 picks the fight song and bit 1 asks for the
    /// bite cue. `None` until a fish bites (docs/fishing-packet-state-observations.md).
    #[serde(default)]
    pub fight_flags: Option<u8>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharStats {
    pub item_level: u16,
    pub str_: u16,
    pub dex: u16,
    pub vit: u16,
    pub agi: u16,
    pub int_: u16,
    pub mnd: u16,
    pub chr: u16,
    // Self-stat block from s2c 0x061 (CLISTATUS). `bonus` is the signed gear/buff
    // delta retail renders as "+N"; `resist` is the 8 elemental defenses. New fields
    // default so older postcard frames still deserialize.
    #[serde(default)]
    pub hp_max: u32,
    #[serde(default)]
    pub mp_max: u32,
    #[serde(default)]
    pub attack: u16,
    #[serde(default)]
    pub defense: u16,
    #[serde(default)]
    pub bonus: [i16; 7],
    #[serde(default)]
    pub resist: [i16; 8],
    /// Experience points in the current level, and the points that level needs.
    #[serde(default)]
    pub exp: u16,
    #[serde(default)]
    pub exp_next: u16,
    /// Superior equipment level.
    #[serde(default)]
    pub su_level: u8,
    /// Home nation: 0 San d'Oria, 1 Bastok, 2 Windurst.
    #[serde(default)]
    pub nation: u8,
    /// Rank in the home nation.
    #[serde(default)]
    pub rank: u16,
    /// Earned title id; zero is no title.
    #[serde(default)]
    pub title_id: u16,
    /// Rank points drawn by the Profile gauge.
    #[serde(default)]
    pub rank_points: u16,
    /// Home point zone id.
    #[serde(default)]
    pub home_point_zone: u16,
    /// Master level block of s2c 0x061: mastery job, master level and flags
    /// (bit 0 unlocked, bit 1 highlight).
    #[serde(default)]
    pub mastery_job: u8,
    #[serde(default)]
    pub master_level: u8,
    #[serde(default)]
    pub mastery_flags: u8,
    /// Exemplar points and the points to the next master level.
    #[serde(default)]
    pub exemplar_points: u32,
    #[serde(default)]
    pub exemplar_next: u32,
}

impl CharStats {
    pub const MASTERY_UNLOCKED: u8 = 1;
    pub const MASTERY_HIGHLIGHT: u8 = 2;

    /// Master levels are unlocked (flag bit 0).
    pub fn master_levels_unlocked(&self) -> bool {
        self.mastery_flags & Self::MASTERY_UNLOCKED != 0
    }
}

/// Mirror of `kuluu`'s browsed-bazaar model (s2c 0x105 rows keyed by the
/// seller's inventory slot).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BazaarView {
    pub seller_id: u32,
    pub seller_name: String,
    pub items: Vec<BazaarEntry>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BazaarEntry {
    /// Seller-side inventory slot: the id a purchase names.
    pub index: u8,
    pub item_no: u16,
    pub quantity: u32,
    /// Asking price per unit, before tax.
    pub price: u32,
    /// Zone tax in hundredths of a percent; [`BazaarEntry::total_price`] applies it.
    pub tax_rate: u16,
}

impl BazaarEntry {
    /// Gil charged for `quantity` units, tax included. Mirrors
    /// `kuluu::state::BazaarItem::total_price` (LSB
    /// vendor/server/src/map/packets/c2s/0x106_bazaar_buy.cpp GP_CLI_COMMAND_BAZAAR_BUY::process totalPrice).
    pub fn total_price(&self, quantity: u32) -> u32 {
        const TAX_DIVISOR: u64 = 10_000;
        let base = u64::from(self.price) * u64::from(quantity);
        u32::try_from(base + u64::from(self.tax_rate) * base / TAX_DIVISOR).unwrap_or(u32::MAX)
    }
}

/// Sales-status slot count. Mirrors `ffxi_proto::decode::AUCTION_SLOT_COUNT`
/// (GP_SERV_COMMAND_AUC carries 7 Parcel slots); a producer-side guard test
/// pins the two together.
pub const AH_SALES_SLOT_COUNT: usize = 7;

/// Mirror of `kuluu`'s `AuctionState`. `open` is set by the s2c Open
/// push and only clears on zone change (the counter NPC is zone-local).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuctionUi {
    pub open: bool,
    /// Server Open pushes so far; advances on every open, including repeats.
    #[serde(default)]
    pub open_generation: u32,
    pub browse: Option<AhCatalogView>,
    pub history: AuctionHistory,
    pub sales_status: [Option<AhSaleStatus>; AH_SALES_SLOT_COUNT],
    /// Last AskCommit fee quote, awaiting the sell confirm.
    pub fee_quote: Option<AhFeeQuote>,
    pub busy: Option<AuctionBusy>,
    /// A bid went out and its result has not arrived. A result held for its
    /// line counts as arrived.
    #[serde(default)]
    pub bid_unanswered: bool,
}

/// Which spinner the in-flight AH op renders ("Downloading data .." / "Placing bid ...").
/// Unverified: read both strings on the reference's auction screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuctionBusy {
    Downloading,
    PlacingBid,
}

/// One category's full catalog (all search-server pages merged).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhCatalogView {
    pub category: u8,
    pub total: u16,
    pub listings: Vec<AhListingView>,
}

/// One catalog row — open-listing counts (the retail bracketed `[N]` stock
/// numbers), never prices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhListingView {
    pub item_id: u16,
    /// Singles currently up for sale; 0 = none listed.
    pub singles_for_sale: u32,
    /// Stacks currently up for sale; `None` = item is not stackable.
    pub stacks_for_sale: Option<u32>,
}

/// Price-history lookup state; mirror of the session's `AuctionHistory`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuctionHistory {
    #[default]
    Idle,
    Pending,
    Entries(AhHistoryView),
    Empty(AhHistoryView),
    Unavailable,
}

impl AuctionHistory {
    /// The answered history, if the server replied.
    pub fn view(&self) -> Option<&AhHistoryView> {
        match self {
            Self::Entries(v) | Self::Empty(v) => Some(v),
            Self::Idle | Self::Pending | Self::Unavailable => None,
        }
    }
}

/// Price history for one item in one form (single or stack).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhHistoryView {
    pub item_id: u16,
    pub stack: bool,
    /// Count of open listings of the requested form; not a price.
    pub open_listings: u32,
    pub category: u16,
    pub sales: Vec<AhSaleView>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhSaleView {
    pub price: u32,
    pub sell_date: u32,
    pub seller: String,
    pub buyer: String,
}

/// One populated sales-status slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhSaleStatus {
    pub stat: u8,
    pub item_no: u16,
    /// 1 for a single, the stack size for a stack.
    pub quantity: u8,
    pub price: u32,
    /// The listing's market number from the s2c 0x04C sale-status parcel.
    /// Sales Status compares it with the current zone's market.
    #[serde(default)]
    pub market_no: u32,
    pub timestamp: u32,
}

/// The AskCommit fee quote plus the asking price the session sent (the quote
/// does not echo it). Drives the retail fee/placement Yes/No confirms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhFeeQuote {
    pub fee: u32,
    pub inventory_slot: u8,
    pub item_no: u16,
    pub stack: bool,
    pub asking_price: u32,
}

/// A container slot identifying one equipment instance, rather than its item number.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub struct EquippedRef {
    pub container: u8,
    pub container_index: u8,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub struct InventoryItem {
    pub container: u8,
    pub index: u8,
    pub item_no: u16,
    pub quantity: u32,
    /// LSB lock flag (equipped / linkshell / bazaar-reserved): the server
    /// rejects moving locked items (0x029_item_move.cpp isValidMovement).
    #[serde(default)]
    pub locked: bool,
    /// The server has the slot marked unpickable for as long as an action owns it
    /// (`ffxi_proto::decode::lock_flg::NO_SELECT`). Distinct from `locked`, which every
    /// equipped or reserved item carries all the time.
    #[serde(default)]
    pub unselectable: bool,
    /// The raw lock flag of s2c 0x01F / 0x020 (`ffxi_proto::decode::lock_flg`).
    #[serde(default)]
    pub lock_flg: u8,
    /// Current charges of a charged (usable/enchanted) item; `None` for
    /// non-charged items. From item extdata
    /// (vendor/server/src/map/items/exdata/timer_info.h ItemTimerInfo Header, memcpy'd at
    /// 0x020_item_attr.cpp GP_SERV_COMMAND_ITEM_ATTR::GP_SERV_COMMAND_ITEM_ATTR).
    #[serde(default)]
    pub charges_remaining: Option<u8>,
    /// Absolute Vana'diel next-use timestamp (Earth seconds since the vanadiel
    /// epoch), `None` for non-charged items. Not zeroed on the ready path — LSB
    /// only writes it on cooldown (0x020_item_attr.cpp GP_SERV_COMMAND_ITEM_ATTR::GP_SERV_COMMAND_ITEM_ATTR) — so gate on
    /// `ts > now`, not `ts == 0`.
    #[serde(default)]
    pub next_use_vana_ts: Option<u32>,
    /// Equip-delay end in the same timestamp frame as `next_use_vana_ts`.
    #[serde(default)]
    pub use_delay_end_vana_ts: Option<u32>,
    /// `GP_SERV_COMMAND_ITEM_ATTR` ready flag; `None` for non-charged items.
    #[serde(default)]
    pub ready: Option<bool>,
    /// Unit price of this slot in the player's own bazaar, or 0 when it is not
    /// on sale (`GP_SERV_COMMAND_ITEM_ATTR` Price).
    #[serde(default)]
    pub bazaar_price: u32,
}

/// A furnishing the player has placed in their Mog House, as stored in the
/// item's extdata (s2c 0x020).
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub struct FurnishingPlacement {
    pub container: u8,
    pub slot: u8,
    pub item: u16,
    /// 0 for the ground floor, 1 for the second floor.
    pub floor: u8,
    pub column: i8,
    pub level: i8,
    pub row: i8,
    /// Quarter turns, 0 to 3.
    pub rotation: i8,
    /// Extdata byte 0, the growth stage of a flowerpot. Only a flowerpot's
    /// model reads it and `seed`.
    pub growth: u8,
    /// Extdata byte 4, the seed kind of a flowerpot.
    pub seed: u8,
    /// Set for a mannequin.
    pub mannequin: Option<Mannequin>,
}

/// How a placed mannequin looks.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Mannequin {
    /// Extdata byte 18, the race as in a PC look.
    pub race: u8,
    /// Extdata byte 19. Its low three bits pick the pose.
    pub pose: u8,
    /// The words of s2c 0x026: the face, then the eight equipment model ids in
    /// PC look order.
    pub look: [u16; 9],
}

/// The extra line one held item's help shows, from its exdata.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct ItemHelpLine {
    pub container: u8,
    pub slot: u8,
    pub item: u16,
    pub line: String,
    /// The item DAT type the line belongs to; a different type ignores it.
    /// `None` when the decoder already chose the item.
    pub item_type: Option<u8>,
    /// The window draws the line in grey: the item is void.
    #[serde(default)]
    pub greyed: bool,
}

/// The names one held item is signed with, from its exdata.
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct ItemSignature {
    pub container: u8,
    pub slot: u8,
    pub item: u16,
    pub names: ItemSignatureNames,
}

/// The names an item's exdata can be signed with. The DAT item type picks which one shows.
#[derive(Debug, Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ItemSignatureNames {
    /// The name of general items, weapons, armor and usable items.
    pub name: Option<String>,
    /// The name of a furnishing.
    pub furnishing_name: Option<String>,
}

impl ItemSignatureNames {
    /// The name the item help shows for an item of this DAT type. The reference shows none for
    /// the other types (`FFXiMain.dll` 30261102_0 VA 0x100FE490).
    pub fn name_for_item_type(&self, item_type: u8) -> Option<&str> {
        match item_type {
            1 | 2 | 4 | 5 | 7 | 16 | 28 | 31 => self.name.as_deref(),
            10 => self.furnishing_name.as_deref(),
            _ => None,
        }
    }
}

/// The standard augments of one item instance: five packed words, augment id
/// in the low 11 bits and value in the high 5 (`ffxi_vocab::augments`).
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub struct ItemAugments {
    pub container: u8,
    pub slot: u8,
    pub item: u16,
    pub words: [u16; 5],
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub struct EscutcheonProgress {
    pub hundredths: u16,
    pub penalty: u8,
    pub objective: u8,
}

/// The augment header of one item instance: kind and sub-kind (extdata bytes 0
/// and 1) for the badge row, and the leading extdata bytes that the detail
/// card decodes.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub struct ItemAugmentHeader {
    pub container: u8,
    pub slot: u8,
    pub item: u16,
    pub kind: u8,
    pub sub_kind: u8,
    /// Extdata bytes 0..12.
    pub extdata: [u8; 12],
}

/// The item data of an event query row, which its help window decodes as it does the extdata of
/// a held item.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub struct EventItemData {
    /// Extdata bytes 0..12.
    pub extdata: [u8; 12],
    /// The help window opens at the augment page.
    pub opens_at_augments: bool,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub struct ItemEscutcheon {
    pub container: u8,
    pub slot: u8,
    pub item: u16,
    pub progress: EscutcheonProgress,
}

#[derive(Debug, Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ContainerView {
    pub id: u8,
    pub capacity: u16,
    pub items: Vec<InventoryItem>,
}

fn default_equipped() -> [Option<u16>; 16] {
    [None; 16]
}

fn default_equipped_refs() -> [Option<EquippedRef>; 16] {
    [None; 16]
}

fn default_equipped_augment_headers() -> [[u8; 2]; 16] {
    [[0; 2]; 16]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LogoutCountdown {
    pub seconds_remaining: u16,
    pub shutdown: bool,
}

/// How long after the player confirms an exit or floor change through the Mog
/// House door the reference keeps the HUD drawn, its menu included, and then
/// closes it and starts to fade
/// (docs/mog-house-door-swing-kuluu-check-implement-084c-w39-20261224.json,
/// `reference_fade_curve`). The session and the renderer both count from it.
pub const MOG_HOUSE_EXIT_HUD_CLOSE_SECS: f32 = 1.22;

/// Length of that fade to black, linear in displayed pixel value (same record).
pub const MOG_HOUSE_EXIT_FADE_SECS: f32 = 1.03;

/// From the confirm to the black screen.
pub const MOG_HOUSE_EXIT_BLACK_SECS: f32 = MOG_HOUSE_EXIT_HUD_CLOSE_SECS + MOG_HOUSE_EXIT_FADE_SECS;

/// Entity id of the client-local Mog House exit door.
pub const MH_DOOR_NPC_ID: u32 = 0xFFFF_FF01;
/// [`DialogState::prompt`] of the exit door's Yes / No confirm.
pub const MH_EXIT_CONFIRM_PROMPT: &str = "Heading outside, kupo?";
/// [`DialogState::prompt`] of the exit door's destination list.
pub const MH_EXIT_DESTINATIONS_PROMPT: &str = "Which area do you want to exit to?";
/// Help bar title and line of the exit door's destination list.
pub const MH_EXIT_DESTINATIONS_HELP: (&str, &str) = ("Area", "Select area to exit to.");
/// [`DialogState::npc_id`] of the client-local Mog House menus.
pub const MOG_MENU_NPC_ID: u32 = 0xFFFF_FF02;
/// [`DialogState::prompt`] of the Mog House root menu frame.
pub const MOG_MENU_ROOT_PROMPT: &str = "Mog Menu";
/// [`DialogState::prompt`] of the Mog House Delivery Box chooser, whose rows
/// open the Receive and Send boxes.
pub const DELIVERY_CHOOSER_PROMPT: &str = "Use the delivery system.";

/// A level of the client-local Mog House menu that has its own presentation.
/// [`DialogState::prompt`] carries the level's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MogHouseMenuLevel {
    /// The seven service rows.
    Root,
    /// The safe chooser the Gardening row opens.
    GardeningSafe,
    /// The Layout menu: Layout, Remove All, Back. The room is seen from above.
    Layout,
    /// The safe chooser the Layout menu's first row opens.
    LayoutSafe,
    /// The Layout view with no menu, after Escape from the Layout menu.
    LayoutPlace,
    /// The furnishings of one safe, which a Layout safe row opens.
    /// [`DialogState::nums`] holds the container and then the slot of each row,
    /// and [`DialogState::item_rows`] the item of each row.
    LayoutList,
    /// The grid where a furnishing is moved to a cell, with no menu.
    /// [`DialogState::nums`] holds the [`LayoutEdit`].
    LayoutPlacing,
    /// The menu of a placed furnishing: Rearrange, Remove, Layout, Remove All.
    LayoutItem,
    /// The Yes / No question of Remove All, over the view with no menu.
    LayoutRemoveAll,
    /// The slot grid that the Equip row of a placed mannequin opens.
    /// [`DialogState::nums`] holds the [`MannequinFrame`].
    MannequinEquip,
    /// The items for one slot of the grid. [`DialogState::nums`] holds the
    /// [`MannequinFrame`].
    MannequinPick,
    /// The items of every slot, with the keys, in the item-first order.
    /// [`DialogState::nums`] holds the [`MannequinFrame`].
    MannequinList,
    /// The slot grid while an item waits for its slot. A cell has a choice when its slot takes
    /// the item. [`DialogState::nums`] holds the [`MannequinFrame`].
    MannequinPlace,
    /// The Yes / No question of Unequip All, over the grid.
    MannequinUnequipAll,
    /// The Main Job and Support Job chooser the Change Jobs row opens.
    JobType,
    /// The grid of 22 job cells, two columns wide, under the chooser.
    JobGrid,
    /// The Receive and Send chooser the Delivery Box row opens.
    DeliveryChooser,
    /// The placed flowerpots of one safe, which the Gardening safe row opens.
    /// The view looks at the pot under the cursor. [`DialogState::nums`]
    /// holds the container, then the slot of each row.
    GardeningPotList,
    /// The menu of one flowerpot. Its rows depend on the growth stage and the
    /// dried flag of the pot.
    /// [`DialogState::nums`] holds the [`GardeningPot`].
    GardeningPot,
    /// The safe chooser that Plant Seeds opens, over the pot menu.
    GardeningSeedSafe,
    /// The seeds of one safe. [`DialogState::nums`] holds the
    /// [`GardeningPot`], the container, then the slot of each row.
    GardeningSeedList,
    /// The Yes / No question before seeds are sown.
    GardeningSowConfirm,
    /// The Yes / No question before a sown flowerpot is emptied.
    GardeningEmptyConfirm,
    /// The second floor style list the Remodel row opens.
    RemodelStyles,
    /// The Yes / No question over the style list. [`DialogState::nums`]
    /// holds 1 when the Mog Patio row is available, else 0.
    RemodelConfirm,
    /// The safe chooser that Feed Crystal opens, over the pot menu.
    GardeningCrystalSafe,
    /// The crystals of one safe, laid out as
    /// [`Self::GardeningSeedList`].
    GardeningCrystalList,
    /// The Yes / No question before a crystal is fed to the plant.
    GardeningFeedConfirm,
    /// The Yes / No question before the plant is dried.
    GardeningDryConfirm,
    /// The Yes / No question before the plant is picked.
    GardeningHarvestConfirm,
    /// The second question of Remove All, asked when a flowerpot that it would
    /// clear holds a plant.
    LayoutDisposeGrowing,
}

/// Text colour run codes of the Change Jobs frames. The job grid marks the
/// level of the current main job and of the current support job, and the
/// chooser marks its dim Support Job row.
pub const JOB_RUN_MAIN_LEVEL: u8 = 240;
pub const JOB_RUN_SUB_LEVEL: u8 = 241;
pub const JOB_RUN_DIM: u8 = 242;

/// Text colour run code of a client-local menu row the character cannot
/// choose, such as a visitor's Change floors or the Mog Garden exit. The
/// reference draws these rows dim lavender, not in an event palette colour
/// (docs/mog-house-visitor-signal-observations-20261215.json).
pub const CHOICE_RUN_UNAVAILABLE: u8 = 243;

/// The colour code of a key-item name inside a choice row. The session sets it
/// for a row that substitutes a key item; the reference draws the name in the
/// pale violet of its key-item log runs.
pub const CHOICE_RUN_KEY_ITEM: u8 = 244;

/// The colour code of a Records of Eminence objective name in event text. The
/// session marks the name; the reference draws it in its objective orange-red.
pub const CHOICE_RUN_OBJECTIVE: u8 = 245;

impl MogHouseMenuLevel {
    pub const ALL: [Self; 31] = [
        Self::Root,
        Self::GardeningSafe,
        Self::Layout,
        Self::LayoutSafe,
        Self::LayoutPlace,
        Self::LayoutList,
        Self::LayoutPlacing,
        Self::LayoutItem,
        Self::LayoutRemoveAll,
        Self::MannequinEquip,
        Self::MannequinPick,
        Self::MannequinList,
        Self::MannequinPlace,
        Self::MannequinUnequipAll,
        Self::JobType,
        Self::JobGrid,
        Self::DeliveryChooser,
        Self::GardeningPotList,
        Self::GardeningPot,
        Self::GardeningSeedSafe,
        Self::GardeningSeedList,
        Self::GardeningSowConfirm,
        Self::GardeningEmptyConfirm,
        Self::RemodelStyles,
        Self::RemodelConfirm,
        Self::GardeningCrystalSafe,
        Self::GardeningCrystalList,
        Self::GardeningFeedConfirm,
        Self::GardeningDryConfirm,
        Self::GardeningHarvestConfirm,
        Self::LayoutDisposeGrowing,
    ];

    pub fn prompt(self) -> &'static str {
        match self {
            Self::Root => MOG_MENU_ROOT_PROMPT,
            Self::GardeningSafe => "Mog Gardening Safe",
            Self::Layout => "Mog Layout",
            Self::LayoutSafe => "Mog Layout Safe",
            Self::LayoutPlace => "Mog Layout Place",
            Self::LayoutList => "Mog Layout List",
            Self::LayoutPlacing => "Mog Layout Placing",
            Self::LayoutItem => "Mog Layout Item",
            Self::LayoutRemoveAll => "Mog Layout Remove All",
            Self::MannequinEquip => "Mog Mannequin Equip",
            Self::MannequinPick => "Mog Mannequin Pick",
            Self::MannequinList => "Mog Mannequin List",
            Self::MannequinPlace => "Mog Mannequin Place",
            Self::MannequinUnequipAll => "Mog Mannequin Unequip All",
            Self::JobType => "Mog Change Jobs",
            Self::JobGrid => "Mog Job Grid",
            Self::DeliveryChooser => DELIVERY_CHOOSER_PROMPT,
            Self::GardeningPotList => "Mog Gardening Pots",
            Self::GardeningPot => "Mog Gardening Pot",
            Self::GardeningSeedSafe => "Mog Gardening Seed Safe",
            Self::GardeningSeedList => "Mog Gardening Seeds",
            Self::GardeningSowConfirm => "Mog Gardening Sow",
            Self::GardeningEmptyConfirm => "Mog Gardening Empty",
            Self::RemodelStyles => "Mog Remodel",
            Self::RemodelConfirm => "Mog Remodel Confirm",
            Self::GardeningCrystalSafe => "Mog Gardening Crystal Safe",
            Self::GardeningCrystalList => "Mog Gardening Crystals",
            Self::GardeningFeedConfirm => "Mog Gardening Feed",
            Self::GardeningDryConfirm => "Mog Gardening Dry",
            Self::GardeningHarvestConfirm => "Mog Gardening Harvest",
            Self::LayoutDisposeGrowing => "Mog Layout Dispose Growing",
        }
    }

    /// The Gardening levels that show one flowerpot up close
    /// (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json).
    /// The safe chooser before the pot list keeps the room view.
    pub fn is_gardening_view(self) -> bool {
        matches!(
            self,
            Self::GardeningPotList
                | Self::GardeningPot
                | Self::GardeningSeedSafe
                | Self::GardeningSeedList
                | Self::GardeningSowConfirm
                | Self::GardeningEmptyConfirm
                | Self::GardeningCrystalSafe
                | Self::GardeningCrystalList
                | Self::GardeningFeedConfirm
                | Self::GardeningDryConfirm
                | Self::GardeningHarvestConfirm
        )
    }

    /// Whether the reference keeps the Commands column drawn behind this level
    /// (docs/mog-house-services-observations.json).
    pub fn keeps_commands(self) -> bool {
        matches!(
            self,
            Self::Root | Self::JobType | Self::JobGrid | Self::DeliveryChooser
        )
    }

    /// The levels that show the room from above with the player hidden.
    pub fn is_layout_view(self) -> bool {
        matches!(
            self,
            Self::Layout
                | Self::LayoutSafe
                | Self::LayoutPlace
                | Self::LayoutList
                | Self::LayoutPlacing
                | Self::LayoutItem
                | Self::LayoutRemoveAll
                | Self::LayoutDisposeGrowing
        )
    }

    /// The levels that dress a mannequin, which look at it up close.
    pub fn is_mannequin_view(self) -> bool {
        matches!(
            self,
            Self::MannequinEquip
                | Self::MannequinPick
                | Self::MannequinList
                | Self::MannequinPlace
                | Self::MannequinUnequipAll
        )
    }

    /// The Layout levels with no menu window, where the reference draws the
    /// compass: placement, the view with no menu, and the Remove All questions
    /// over it (docs/mog-layout-reference-observations-20261216.json).
    pub fn shows_layout_compass(self) -> bool {
        matches!(
            self,
            Self::LayoutPlace
                | Self::LayoutPlacing
                | Self::LayoutRemoveAll
                | Self::LayoutDisposeGrowing
        )
    }
}

/// A floor cell of the Layout grid and the furnishing's facing in quarter turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutCell {
    pub column: i8,
    pub row: i8,
    pub rotation: i8,
}

/// The furnishing that a [`MogHouseMenuLevel::LayoutPlacing`] frame moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutEdit {
    pub container: u8,
    pub slot: u8,
    pub item: u16,
    /// The stored cell when Rearrange started the placement.
    pub from: Option<LayoutCell>,
    /// The race and pose of a mannequin, as [`Mannequin`] has them, so a
    /// mannequin that is not placed yet can be drawn under the cursor.
    pub mannequin: Option<(u8, u8)>,
}

impl LayoutEdit {
    /// The edit as [`DialogState::nums`].
    pub fn to_nums(self) -> Vec<i32> {
        let mut nums = vec![
            i32::from(self.container),
            i32::from(self.slot),
            i32::from(self.item),
        ];
        if let Some(from) = self.from {
            nums.extend([
                i32::from(from.column),
                i32::from(from.row),
                i32::from(from.rotation),
            ]);
        }
        if let Some((race, pose)) = self.mannequin {
            nums.extend([i32::from(race), i32::from(pose)]);
        }
        nums
    }

    /// The edit [`Self::to_nums`] wrote.
    pub fn from_nums(nums: &[i32]) -> Option<Self> {
        let byte = |n: i32| u8::try_from(n).ok();
        let cell = |n: i32| i8::try_from(n).ok();
        let (container, slot, item) = match nums {
            [container, slot, item, ..] => {
                (byte(*container)?, byte(*slot)?, u16::try_from(*item).ok()?)
            }
            _ => return None,
        };
        let stored = |column, row, rotation| {
            Some(LayoutCell {
                column: cell(column)?,
                row: cell(row)?,
                rotation: cell(rotation)?,
            })
        };
        let looks = |race, pose| Some((byte(race)?, byte(pose)?));
        let (from, mannequin) = match nums[3..] {
            [] => (None, None),
            [race, pose] => (None, Some(looks(race, pose)?)),
            [column, row, rotation] => (Some(stored(column, row, rotation)?), None),
            [column, row, rotation, race, pose] => (
                Some(stored(column, row, rotation)?),
                Some(looks(race, pose)?),
            ),
            _ => return None,
        };
        Some(Self {
            container,
            slot,
            item,
            from,
            mannequin,
        })
    }
}

/// The cells of the mannequin's slot grid, row by row in four columns: the
/// cell's label and the mannequin slot it stands for, as c2s 0x03B numbers
/// them. A mannequin has no other slot, and those cells are dim.
pub const MANNEQUIN_CELLS: [(&str, Option<u8>); 16] = [
    ("Main", Some(0)),
    ("Sub", Some(1)),
    ("Range", Some(2)),
    ("Ammo", None),
    ("Head", Some(3)),
    ("Neck", None),
    ("Ear1", None),
    ("Ear2", None),
    ("Body", Some(4)),
    ("Hands", Some(5)),
    ("Ring1", None),
    ("Ring2", None),
    ("Back", None),
    ("Waist", None),
    ("Legs", Some(6)),
    ("Feet", Some(7)),
];

/// The grid's row after its cells.
pub const MANNEQUIN_UNEQUIP_ALL: u32 = MANNEQUIN_CELLS.len() as u32;

/// The rows of the mannequin's item list and the items it wears, which the
/// Equip levels carry in [`DialogState::nums`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MannequinFrame {
    /// The safe and slot of the placed mannequin.
    pub container: u8,
    pub slot: u8,
    pub item: u16,
    /// The mannequin slot whose items the list shows, on the list level.
    pub focus: Option<u8>,
    /// The list row whose item waits for its slot, on the place level.
    pub held: Option<u8>,
    /// The item worn in each of the eight mannequin slots.
    pub worn: [Option<u16>; 8],
    /// The listed items.
    pub rows: Vec<MannequinRow>,
}

/// One row of the mannequin's item list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MannequinRow {
    pub item: u16,
    pub state: MannequinRowState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MannequinRowState {
    Free,
    /// This mannequin wears it.
    Worn,
    /// Another mannequin wears it, or this race cannot.
    Unavailable,
}

impl MannequinFrame {
    const NONE: i32 = -1;

    pub fn wears_nothing(&self) -> bool {
        self.worn.iter().all(Option::is_none)
    }

    pub fn to_nums(&self) -> Vec<i32> {
        let mut nums = vec![
            i32::from(self.container),
            i32::from(self.slot),
            i32::from(self.item),
            self.focus.map_or(Self::NONE, i32::from),
            self.held.map_or(Self::NONE, i32::from),
        ];
        nums.extend(self.worn.iter().map(|item| item.map_or(0, i32::from)));
        for row in &self.rows {
            nums.push(i32::from(row.item));
            nums.push(row.state as i32);
        }
        nums
    }

    pub fn from_nums(nums: &[i32]) -> Option<Self> {
        let [container, slot, item, focus, held, m0, m1, m2, m3, m4, m5, m6, m7, rows @ ..] = nums
        else {
            return None;
        };
        let item_of = |n: i32| u16::try_from(n).ok();
        let worn = [m0, m1, m2, m3, m4, m5, m6, m7].map(|&n| item_of(n).filter(|&id| id != 0));
        let (pairs, _) = rows.as_chunks::<2>();
        let rows = pairs
            .iter()
            .map(|&[item, state]| {
                Some(MannequinRow {
                    item: item_of(item)?,
                    state: match state {
                        0 => MannequinRowState::Free,
                        1 => MannequinRowState::Worn,
                        2 => MannequinRowState::Unavailable,
                        _ => return None,
                    },
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            container: u8::try_from(*container).ok()?,
            slot: u8::try_from(*slot).ok()?,
            item: item_of(*item)?,
            focus: u8::try_from(*focus).ok(),
            held: u8::try_from(*held).ok(),
            worn,
            rows,
        })
    }
}

/// The flowerpot that the Gardening levels after the pot list act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GardeningPot {
    pub container: u8,
    pub slot: u8,
    pub item: u16,
}

impl GardeningPot {
    /// The pot as the first three [`DialogState::nums`].
    pub fn to_nums(self) -> [i32; 3] {
        [
            i32::from(self.container),
            i32::from(self.slot),
            i32::from(self.item),
        ]
    }

    /// The pot [`Self::to_nums`] wrote at the start of `nums`.
    pub fn from_nums(nums: &[i32]) -> Option<Self> {
        match nums {
            [container, slot, item, ..] => Some(Self {
                container: u8::try_from(*container).ok()?,
                slot: u8::try_from(*slot).ok()?,
                item: u16::try_from(*item).ok()?,
            }),
            _ => None,
        }
    }
}

/// The safe and the slot of each row of a Gardening item list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GardeningList {
    pub container: u8,
    pub slots: Vec<u8>,
}

impl DialogState {
    /// Whether this frame is the exit door's Yes / No confirm, drawn as one
    /// horizontal row.
    pub fn is_exit_confirm(&self) -> bool {
        self.npc_id == MH_DOOR_NPC_ID && self.prompt.as_deref() == Some(MH_EXIT_CONFIRM_PROMPT)
    }

    /// Whether this frame is the exit door's destination list.
    pub fn is_exit_destinations(&self) -> bool {
        self.npc_id == MH_DOOR_NPC_ID && self.prompt.as_deref() == Some(MH_EXIT_DESTINATIONS_PROMPT)
    }

    /// Whether row `choice` carries a [`CHOICE_RUN_UNAVAILABLE`] run, so it
    /// draws dim.
    pub fn choice_unavailable(&self, choice: usize) -> bool {
        self.choice_colors
            .get(choice)
            .is_some_and(|runs| runs.iter().any(|run| run.code == CHOICE_RUN_UNAVAILABLE))
    }

    /// Whether a confirm on row `choice` of a Mog House menu opens nothing and
    /// plays the error sound: a dim row, a mannequin cell without a slot,
    /// Unequip All on a bare mannequin, an item the mannequin cannot take, or a
    /// slot that does not take the item that waits.
    pub fn refuses_choice(&self, choice: usize) -> bool {
        let Some(level) = self.mog_house_menu_level() else {
            return false;
        };
        if self.choice_unavailable(choice) {
            return true;
        }
        let mannequin = || MannequinFrame::from_nums(&self.nums);
        match level {
            MogHouseMenuLevel::MannequinPick | MogHouseMenuLevel::MannequinList => mannequin()
                .is_some_and(|frame| {
                    frame
                        .rows
                        .get(choice)
                        .is_some_and(|row| row.state == MannequinRowState::Unavailable)
                }),
            MogHouseMenuLevel::MannequinPlace => self
                .grid
                .as_ref()
                .and_then(|grid| grid.cells.get(choice))
                .is_none_or(|cell| cell.choice.is_none()),
            MogHouseMenuLevel::MannequinEquip => match MANNEQUIN_CELLS.get(choice) {
                Some((_, slot)) => slot.is_none(),
                None => {
                    choice == MANNEQUIN_UNEQUIP_ALL as usize
                        && mannequin().is_some_and(|frame| frame.wears_nothing())
                }
            },
            _ => false,
        }
    }

    /// Whether this frame is the client-local Delivery Box chooser.
    pub fn is_delivery_chooser(&self) -> bool {
        self.npc_id == MOG_MENU_NPC_ID && self.prompt.as_deref() == Some(DELIVERY_CHOOSER_PROMPT)
    }

    /// Whether this frame is the root of the client-local Mog House menu.
    pub fn is_mog_house_root_menu(&self) -> bool {
        self.mog_house_menu_level() == Some(MogHouseMenuLevel::Root)
    }

    /// The Mog House menu level this frame presents, when it is one with its
    /// own presentation.
    pub fn mog_house_menu_level(&self) -> Option<MogHouseMenuLevel> {
        if self.npc_id != MOG_MENU_NPC_ID {
            return None;
        }
        let prompt = self.prompt.as_deref()?;
        MogHouseMenuLevel::ALL
            .into_iter()
            .find(|level| level.prompt() == prompt)
    }

    /// The furnishing this frame places, when it is the Layout grid.
    pub fn layout_edit(&self) -> Option<LayoutEdit> {
        (self.mog_house_menu_level() == Some(MogHouseMenuLevel::LayoutPlacing))
            .then(|| LayoutEdit::from_nums(&self.nums))
            .flatten()
    }

    /// The mannequin this frame dresses, when it is one of the Equip levels.
    pub fn mannequin_frame(&self) -> Option<MannequinFrame> {
        self.mog_house_menu_level()
            .filter(|level| level.is_mannequin_view())
            .and_then(|_| MannequinFrame::from_nums(&self.nums))
    }

    /// The placed furnishing that the menu of a placed furnishing belongs to.
    pub fn layout_item(&self) -> Option<LayoutEdit> {
        (self.mog_house_menu_level() == Some(MogHouseMenuLevel::LayoutItem))
            .then(|| LayoutEdit::from_nums(&self.nums))
            .flatten()
    }

    /// The safe whose furnishings this frame lists, when it is the Layout list.
    pub fn layout_list_container(&self) -> Option<u8> {
        (self.mog_house_menu_level() == Some(MogHouseMenuLevel::LayoutList))
            .then(|| self.nums.first().and_then(|&n| u8::try_from(n).ok()))
            .flatten()
    }

    /// The safe and slot of row `row`, when this frame is the Layout list.
    pub fn layout_list_slot(&self, row: usize) -> Option<(u8, u8)> {
        let container = self.layout_list_container()?;
        let slot = u8::try_from(*self.nums.get(row + 1)?).ok()?;
        Some((container, slot))
    }

    /// Whether this frame draws as one Yes / No row, where Left and Right
    /// move the cursor.
    pub fn is_yes_no_row(&self) -> bool {
        self.is_exit_confirm()
            || matches!(
                self.mog_house_menu_level(),
                Some(
                    MogHouseMenuLevel::LayoutRemoveAll
                        | MogHouseMenuLevel::MannequinUnequipAll
                        | MogHouseMenuLevel::GardeningSowConfirm
                        | MogHouseMenuLevel::GardeningEmptyConfirm
                        | MogHouseMenuLevel::RemodelConfirm
                        | MogHouseMenuLevel::GardeningFeedConfirm
                        | MogHouseMenuLevel::GardeningDryConfirm
                        | MogHouseMenuLevel::GardeningHarvestConfirm
                        | MogHouseMenuLevel::LayoutDisposeGrowing
                )
            )
    }

    /// The safe and row slots of the open Gardening pot, seed or crystal list.
    pub fn gardening_list(&self) -> Option<GardeningList> {
        let rows = match self.mog_house_menu_level()? {
            MogHouseMenuLevel::GardeningPotList => &self.nums[..],
            MogHouseMenuLevel::GardeningSeedList | MogHouseMenuLevel::GardeningCrystalList => {
                self.nums.get(3..)?
            }
            _ => return None,
        };
        let (&container, slots) = rows.split_first()?;
        Some(GardeningList {
            container: u8::try_from(container).ok()?,
            slots: slots
                .iter()
                .map(|&slot| u8::try_from(slot).ok())
                .collect::<Option<_>>()?,
        })
    }

    /// The safe and slot of the flowerpot a Gardening frame looks at. On the
    /// pot list it is the pot on `cursor`.
    pub fn gardening_pot(&self, cursor: usize) -> Option<(u8, u8)> {
        let level = self.mog_house_menu_level()?;
        if level == MogHouseMenuLevel::GardeningPotList {
            let list = self.gardening_list()?;
            return Some((list.container, *list.slots.get(cursor)?));
        }
        level
            .is_gardening_view()
            .then(|| GardeningPot::from_nums(&self.nums))
            .flatten()
            .map(|pot| (pot.container, pot.slot))
    }

    /// Whether an event script opened this text-entry frame, such as the
    /// 'Enter number:' bar. The Mog House recipient prompt is also a
    /// text-entry frame, but the client owns it.
    pub fn event_text_entry(&self) -> bool {
        self.text_entry && self.npc_id != MOG_MENU_NPC_ID
    }
}

/// The zones an event's zone window (0xCC case 0x10) offers, after its size
/// or Belligerency filter. The viewer also hides the zones the character has
/// not visited, and answers with the zone id as the event choice; 0 cancels.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AreaPickList {
    pub zones: Vec<AreaPickZone>,
    /// The event opened the Belligerency list, which has no region rows.
    pub belligerency: bool,
}

impl AreaPickList {
    /// The level of `zone`'s row, or `None` when the window does not offer it.
    pub fn level(&self, zone: u16) -> Option<u8> {
        let row = self.zones.iter().find(|row| row.zone == zone)?;
        Some(row.level)
    }
}

/// One zone of an [`AreaPickList`]: its id and the level its row shows, which is the
/// Belligerency cap in the Belligerency list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AreaPickZone {
    pub zone: u16,
    pub level: u8,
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

    #[serde(default)]
    pub prompt: Option<String>,

    #[serde(default)]
    pub choices: Vec<String>,

    /// Free-text entry frame (e.g. the delivery-box recipient prompt):
    /// the viewer collects a line of text and answers with
    /// `AgentCommand::TextInput` instead of a menu choice.
    #[serde(default)]
    pub text_entry: bool,
    /// The linkshell list window over `SceneSnapshot.concierge_listing`; the
    /// answer is the picked entry's list slot.
    #[serde(default)]
    pub concierge_list: bool,
    /// The open zone window of an event; `None` for every other frame.
    #[serde(default)]
    pub area_picker: Option<AreaPickList>,
    /// Most characters an event text-entry frame accepts, from the 0x71
    /// window limit clamped to 16. `None` for the Mog House recipient prompt.
    #[serde(default)]
    pub text_max_len: Option<u16>,

    /// Grid presentation metadata for a choice frame (delivery-box 2x4 slot
    /// grid). Cells are row-major; each active cell maps back to an index in
    /// `choices`, so answering works identically to a plain list frame.
    #[serde(default)]
    pub grid: Option<DialogGrid>,

    /// Whether ESC may cancel this event (retail's CliEventCancelFlag; the VM's
    /// 0x42 disarms it in cutscenes that lock you in, 0x2E re-arms). Defaults to
    /// true so frames from an unknown producer stay cancellable.
    /// research/XiEvents/OpCodes/0x0042.md, 0x002E.md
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
    /// Where the event line asks to be drawn, from its entry's `0x02`/`0x03`
    /// codes or event opcode 0x67; `None` keeps the default narration
    /// position.
    #[serde(default)]
    pub placement: Option<DialogPlacement>,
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
    pub item_row_data: Vec<Option<EventItemData>>,
    /// The item the event's item-information card shows (opcode 0x93 and 0xCC
    /// cases 0, 1 and 3), or `None` when the card is closed.
    #[serde(default)]
    pub item_card: Option<u16>,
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
    pub choice_colors: Vec<Vec<ChoiceColorRun>>,
    /// Counts the selections the event script has opened. A script can open
    /// the same question again, and the viewer then starts on the authored
    /// row. Zero for frames no event script authored.
    #[serde(default)]
    pub query_serial: u32,
    /// The tabula the event shows view only, or `None` when no view is open.
    #[serde(default)]
    pub maze_view: Option<MazeTabulaView>,
    /// The runs of [`DialogState::prompt`] drawn in a text colour other than
    /// the default: its key-item names and the runs `{SetColor:n}` marks. The
    /// query window draws them in its title.
    #[serde(default)]
    pub prompt_colors: Vec<ChoiceColorRun>,
}

/// A message position: a value of 0 or more is in UI pixels from the window
/// top-left, a negative value is a percent of the UI width or height at the
/// message box centre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogPlacement {
    pub x: i16,
    pub y: i16,
}

/// A run of a choice row drawn in a text colour other than the default.
/// `start..end` are byte offsets into the row's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoiceColorRun {
    pub start: u32,
    pub end: u32,
    /// The text colour code `{SetColor:n}` set; 1 is the default colour.
    pub code: u8,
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

    /// True once an outgoing item has been dispatched to the server.
    pub sent: bool,
}

/// Which delivery box the server has open. Mirrors the client-side
/// `DeliveryBoxNo` and LSB `GP_CLI_COMMAND_PBX_BOXNO` (Outgoing = send,
/// Incoming = receive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryBoxNo {
    Incoming,
    #[default]
    Outgoing,
}

/// Resolution state of the outgoing recipient name (send box only). `Ok`'s
/// `same_account` mirrors LSB ResParam1 (recipient shares the sender's
/// account), which unlocks account-bound item delivery.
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

/// One occupied delivery box slot. `counterpart` is the sender (Incoming) or
/// recipient (Outgoing); `stat` is the raw GP_POST_BOX_STATE Stat byte
/// (`ffxi_proto::map::pbx::stat`), which the viewer reads for staged/sent dimming.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliverySlot {
    pub item_no: u16,
    pub quantity: u32,
    #[serde(default)]
    pub counterpart: Option<String>,
    pub stat: u32,
    /// The auction sale an auction-proceeds parcel pays for; `None` on every
    /// other parcel.
    #[serde(default)]
    pub sale: Option<DeliverySale>,
}

/// The item and count an auction sale sold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliverySale {
    pub item_no: u16,
    pub count: u16,
}

/// The dedicated delivery box screen model. `Some` on `SceneSnapshot` ⇒ the box
/// is open and the viewer renders the delivery screen. Inventory list and
/// current gil are read from `containers` (gil = LOC_INVENTORY slot 0), not
/// duplicated here.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryBoxState {
    pub box_no: DeliveryBoxNo,
    /// `pbx::SLOT_COUNT` (8) entries, row-major over the retail 2x4 grid.
    pub slots: Vec<Option<DeliverySlot>>,
    /// Items still queued beyond the 8 visible slots (last Check answer).
    pub queued: u8,
    /// Outgoing: the typed/locked recipient name.
    #[serde(default)]
    pub recipient: Option<String>,
    /// Outgoing: recipient name resolution state.
    #[serde(default)]
    pub recipient_status: RecipientStatus,
    /// Outgoing: how many recipient checks the server has answered since the
    /// box opened. It changes with every answer, also when two answers are
    /// equal.
    #[serde(default)]
    pub recipient_checks: u32,
    /// How many refusals that the reference marks with the menu error sound the
    /// server has sent since the box opened.
    #[serde(default)]
    pub audible_refusals: u32,
}

/// One row of the Fish Ranking list window.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FishRankingRow {
    /// The entry's contest rank. A row of rank 0 is not drawn.
    pub rank: u32,
    /// The 0-based fishing rank; the row draws its rank title.
    pub fish_rank: u8,
    pub name: String,
    pub score: u32,
    pub main_job: u8,
    pub sub_job: u8,
    pub main_level: u8,
    pub sub_level: u8,
    pub race: u8,
    /// The byte after `race`; one column set reads both as one number.
    pub race_high: u8,
    pub allegiance: u8,
    /// Earth seconds since the Vana'diel epoch.
    pub submit_time: u32,
}

/// Which Chocobet counter window is open (event opcode 0xB4 0x0F or 0x11).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChocobetKind {
    #[default]
    Toteboard,
    Racecard,
}

/// One s2c 0x074 mode, as the card applies it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChocobetListUpdate {
    /// A new race clears the card.
    Race,
    Stats {
        start: usize,
        entrants: Vec<ChocobetEntrant>,
    },
    Names {
        start: usize,
        names: Vec<String>,
    },
}

/// The race an s2c 0x073 names: the grade indexes the client's race-name table.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChocobetRace {
    pub number: u32,
    pub grade: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChocobetEntrant {
    pub name: String,
    /// STR, END, DSC and RCP ranks, 0..=7.
    pub ranks: [u8; 4],
    pub gender: u8,
    pub color: u8,
    /// The racing weather preference, 0 (none shown) to 8.
    pub weather: u8,
    /// Two ability ids, 0 for none.
    pub abilities: [u8; 2],
    /// The racing order the card draws as two arrows.
    pub order: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChocobetView {
    pub kind: ChocobetKind,
    /// When betting closes, from the seconds the event passed.
    pub betting_ends_unix_ms: u64,
    /// When the odds board next asks for data; 0 when it asks no more.
    pub refresh_ends_unix_ms: u64,
    pub race: Option<ChocobetRace>,
    /// Quinella pair odds, empty until the board's data arrives.
    pub odds: Vec<u16>,
    /// Card rows, empty until the list's data arrives.
    pub entrants: Vec<ChocobetEntrant>,
}

/// The Fish Ranking list window opened by event opcode 0xB3 case 2.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FishRankingView {
    /// The descriptor argument when the selector is 2 and the argument is in
    /// 1..=7; otherwise 0.
    pub title: u8,
    pub rows: Vec<FishRankingRow>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShopState {
    pub offset_index: u16,

    pub items: Vec<ShopItem>,

    pub opened: bool,

    /// Counts s2c 0x040 SHOP_CLOSE events: the window returns to its Buy/Sell
    /// picker once per change, while the rows stay for a reopen.
    #[serde(default)]
    pub list_reset: u32,

    /// How many rows s2c 0x03E SHOP_OPEN said to expect.
    /// vendor/server/src/map/packets/s2c/0x03e_shop_open.cpp
    #[serde(default)]
    pub expected_items: u16,

    /// The final s2c 0x03C page has landed, so `items` is the whole stock.
    /// vendor/server/src/map/packets/s2c/0x03c_shop_list.cpp
    #[serde(default)]
    pub complete: bool,

    /// The vendor NPC's entity id, or 0 when it could not be resolved.
    #[serde(default)]
    pub vendor_id: u32,

    /// A sale the server has priced, awaiting the player's yes/no.
    #[serde(default)]
    pub pending_sale: Option<ShopSale>,

    /// Present when a guild merchant opened the window (s2c 0x086).
    #[serde(default)]
    pub guild: Option<GuildShop>,
}

/// The guild-specific half of an open shop window.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GuildShop {
    /// Wares of the last s2c 0x083 listing, in packet order.
    pub stock: Vec<GuildWare>,
    /// The final s2c 0x083 page has landed.
    pub complete: bool,
    /// Wares of the last s2c 0x085 listing, in packet order: what the guild
    /// buys and the unit price it pays.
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

/// A sale appraised by s2c 0x03D and not yet confirmed with c2s 0x085.
/// vendor/server/src/map/packets/s2c/0x03d_shop_sell.cpp, c2s/0x085_shop_sell_set.cpp
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ShopSale {
    pub item_index: u8,
    pub item_no: u16,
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
pub struct SceneDelta {
    pub stage: Option<Stage>,
    pub zone_id: Option<u16>,
    pub self_pos: Option<Position>,
    /// Valid only with [`Self::self_pos`], which it accompanies. `None` then
    /// ends the event's drawn pose.
    #[serde(default)]
    pub self_drawn_pos: Option<Position>,
    pub entities_upserted: Vec<Entity>,
    pub entities_removed: Vec<u32>,
    pub party_upserted: Vec<PartyMember>,
    pub chat_appended: Vec<ChatLine>,
    pub diagnostics: Option<Diagnostics>,

    /// `Some` = enter/update the Mog House view; `None` = no change (matching
    /// `zone_id`'s merge convention — a delta cannot clear it, so MH exit must
    /// arrive as a full snapshot, which every producer today sends anyway).
    #[serde(default)]
    pub myroom: Option<MyRoom>,
}

/// [`ViewerEvent::ZoneChanged::to`] for the half of a zone change that only
/// tears the connection down: the server has said "reconnect over there" and the
/// destination is not known until the new map session hands it over. No real
/// zone is 0, so it cannot collide with an arrival.
pub const ZONE_UNKNOWN: u16 = 0;

/// [`ViewerEvent::MusicVolumeChanged::slot`] for s2c 0x060 and event scripts' 0x5D and 0x5C
/// 0xA0, which name no music slot: they change the level of the stream that plays now, until
/// another track replaces it.
pub const MUSIC_LIVE_STREAM_SLOT: u8 = u8::MAX;

/// A four-character scheduler/action key in file byte order. The tag values
/// themselves are `ffxi_event`'s (`SCHEDULER_TAG_FADE_OUT`, …) — this crate
/// only carries them, so it never names one.
pub type FourCc = [u8; 4];

/// Which entity a [`CutsceneCue`] names. The event VM's own operand is an
/// unresolved `ActorLookup`; the producer resolves it against the running
/// event's entity before it crosses this boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutsceneActor {
    LocalPlayer,
    Entity { server_id: u32 },
}

/// The motion resource a LOADEXTSCHEDULER cue loads before playing its key
/// (research/XiEvents/OpCodes/0x005B.md, 0x0066.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExtSchedulerMotion {
    /// 0x5B: the event motion resource a single DAT file id names.
    /// research/XiEvents/OpCodes/0x005B.md
    Event(u32),
    /// 0x66 in range: container A (resource tag 1) and the two B candidates
    /// (resource tag 2); the renderer picks between them from the actor's CIB
    /// waist byte.
    /// research/XiEvents/OpCodes/0x0066.md
    Tpc { a: u32, b_set: u32, b_clear: u32 },
}

/// One staging effect the running event script asked for, in execution order.
/// Scoped to the event session: every one of these is undone at
/// [`ViewerEvent::CutsceneEnded`], because the bytecode routinely never undoes
/// it itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CutsceneCue {
    /// Play action `key` on `actor`, with `partner` as the action's partner.
    ActorMotion {
        actor: CutsceneActor,
        partner: CutsceneActor,
        key: FourCc,
    },
    /// Run scheduler `tag` out of scheduler DAT `dat_id` over the two actors.
    /// `duration` 0 means "play the DAT-authored timing verbatim".
    Scheduler {
        dat_id: u32,
        actor: CutsceneActor,
        partner: CutsceneActor,
        tag: FourCc,
        duration: u16,
    },
    /// Set/clear the target's event-hide render flag. The flag is inert once
    /// the event session ends — retail stops consulting it rather than
    /// clearing it.
    ActorHide { target: CutsceneActor, hide: bool },
    /// 0x6C TRANSPAR: fade `target`'s alpha to `end_alpha` (0..=255) over
    /// `duration_frames` frames (research/XiEvents/OpCodes/0x006C.md).
    Transpar {
        target: CutsceneActor,
        end_alpha: i32,
        duration_frames: i32,
    },
    /// Take camera control away from the player, or give it back.
    CameraLock { lock: bool },
    /// 0x46 case 3: the free camera's offset from the player, in thousandths
    /// of a yalm, in the script's operand order. The Ancestry Moogle camera row
    /// releases the camera and then writes (4000, -1200, 0)
    /// (docs/ancestry-moogle-event832-operand-trace-survey-131d-w259-20261206.md).
    CameraOffset {
        x_milli: i32,
        y_milli: i32,
        z_milli: i32,
    },
    /// The event's 0x38 mode word: the operand's low word with 0x2000 set.
    /// Bit 0x02 hides other player characters, bit 0x10 hides NPCs, mobs and
    /// pets that do not take part, and 0x8000 returns moved actors at the
    /// event's end.
    LocalMode { mode: u16 },
    /// An actor block of the event DAT lists the running event, so the actor
    /// `server_id` takes part in it. Bit 0x10 of the mode word spares it.
    EventParticipant { server_id: u32 },
    /// 0x20: write retail's `CliEventUcFlag`; while it holds, the player's
    /// `CanIMove` is false (research/XiEvents/OpCodes/0x0020.md,
    /// research/XIClient ActorTelemetry::CanIMove).
    PlayerControl { locked: bool },
    /// 0x67/0x68 HIDE_HUD/SHOW_HUD: hide or show the entire HUD UI for the
    /// rest of the cutscene (research/XiEvents/OpCodes/0x0067.md, 0x0068.md).
    HudHide { hide: bool },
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
    SceneMapLoad { map: u16 },
    /// 0x34 or 0x35 selected the event's own zone: the zone map comes back.
    SceneMapRestore,
    /// 0x34 or 0x35, first pass: each actor gives up its model attachments
    /// and its event motions. The event actor flags stay.
    ActorAttachmentsReleased,
    /// 0x34 or 0x35, third pass, before the scene start: the scene camera
    /// framing goes back to its start state.
    SceneReset,
    /// 0x75 case 0: the event opens sub-area interior `sub_area`.
    SceneSubArea { sub_area: u16 },
    /// 0xAB subs 9 and 10: hold the Weather Effects factor at full, or release it.
    WeatherFactorHold { hold: bool },
    /// 0x97: set the scene wind pair for the rest of the event.
    WindOverride { base: i32, width: i32 },
    /// 0xAE sub 0 and 0x77: show `weather` for the event, fading over
    /// `fade_seconds` Vana'diel seconds.
    WeatherOverride { weather: u16, fade_seconds: u32 },
    /// 0x78: return to the server weather at once.
    WeatherRestore,
    /// 0xAE subs 1 to 8: write one event-owned field of `actor`.
    ActorEventField {
        actor: CutsceneActor,
        change: ActorFieldChange,
    },
    /// The actor flag opcodes: set or clear one event flag bit on `target`.
    ActorFlag {
        target: CutsceneActor,
        flag: EventActorFlag,
        set: bool,
    },
    /// Write the target's event status. `status_event` is the `GameStatus` value
    /// the script writes: a mount, a door state, 1 for the battle idle or 0.
    /// `mount_id` is carried only by the non-chocobo mount cases.
    Mount {
        target: CutsceneActor,
        status_event: u8,
        mount_id: Option<u16>,
    },
    /// Load the motion resource into `actor`, then play action `key` on it
    /// with `partner`. `motion` is `None` for the 0x66 out-of-range package
    /// and for an actor whose Type refuses the load: nothing loads and the
    /// renderer plays `key` on the actor's own resources.
    /// research/XiEvents/OpCodes/0x0066.md
    ExtScheduler {
        motion: Option<ExtSchedulerMotion>,
        actor: CutsceneActor,
        partner: CutsceneActor,
        key: FourCc,
    },
    /// Start zone-level scheduler routine `key` over the two actors (the
    /// 0x2D/0x54 pair, research/XiEvents/OpCodes/0x002D.md); the host resolves
    /// `key` out of the current zone's own model DAT (`zone_id`, with the
    /// entrance/instance partner and non-model carriers as fallbacks) and its
    /// camera routes drive the operator camera.
    ZoneScheduler {
        key: FourCc,
        actor: CutsceneActor,
        partner: CutsceneActor,
        zone_id: u16,
    },
    /// Walk `actor` to `(x, y, z)` at `speed`, facing `heading`. The
    /// coordinates are the VM's event-coordinate integers; the renderer scales
    /// them with EVENT_COORD_UNITS / EVENT_HEADING_UNITS.
    ActorMove {
        actor: CutsceneActor,
        x: i32,
        y: i32,
        z: i32,
        heading: i32,
        /// Raw 0x32 MainSpeed operand; the renderer scales it with
        /// `ffxi_event::vm::scene::EVENT_SPEED_SCALE`.
        /// research/XiEvents/OpCodes/0x0032.md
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
    /// walk, facing its travel `heading`, in event-coordinate integers. The
    /// event VM moves the actor; the renderer only places it.
    ActorTransform {
        actor: CutsceneActor,
        x: i32,
        y: i32,
        z: i32,
        heading: i32,
    },
    /// Face `actor` toward `heading`, in the VM's 4096-step full-circle units.
    ActorFace { actor: CutsceneActor, heading: i32 },
    /// Turn `actor` to face `target`.
    ActorLookAt {
        actor: CutsceneActor,
        target: CutsceneActor,
        /// Whether an NPC that turns far enough plays its turn step. The local player's turn
        /// plays it either way.
        turn_step: bool,
    },
    /// Stop the routine that `key` names, or every routine.
    ActorStopAction {
        actor: CutsceneActor,
        key: Option<FourCc>,
    },
    /// 0xB5 case 0: set `actor`'s display name to `name` (the event's work
    /// string, filled from an inline literal or the s2c 0x005D PENDINGSTR
    /// table). The name outlives [`ViewerEvent::CutsceneEnded`], until
    /// [`ViewerEvent::ActorNameRewritten`], a despawn, a zone change or session loss.
    /// research/XiEvents/OpCodes/0x00B5.md,
    /// vendor/server/src/map/packets/s2c/0x05d_pendingstr.cpp
    EntityName {
        actor: CutsceneActor,
        name: [u8; 16],
    },
    /// 0x30: keep the screen colour after [`ViewerEvent::CutsceneEnded`], until
    /// the next event start, a zone change or session loss.
    PresentationKeep,
    /// 0xD9: raise the sound-effect concurrency limit, or restore it. The limit
    /// is restored at [`ViewerEvent::CutsceneEnded`], a zone change or session loss.
    SoundEffectLimit { raised: bool },
    /// 0x91: the ground speed `actor`'s locomotion clip is authored for, until
    /// [`ViewerEvent::CutsceneEnded`]. `speed` is the raw operand; the renderer
    /// scales it with `ffxi_event::vm::scene::EVENT_ANIMATION_SPEED_SCALE`.
    ActorAnimationSpeed { actor: CutsceneActor, speed: i32 },
    /// The server released the running event (s2c 0x052 case 2). A screen colour that
    /// already reached black stays past [`ViewerEvent::CutsceneEnded`], until the next
    /// event start, a zone change or session loss.
    ScreenColourHold,
    /// The event kept the door `actor` and ended: `status` is now the door's own status. Sent
    /// before [`ViewerEvent::CutsceneEnded`], because the snapshot that carries the status can
    /// arrive after it.
    DoorStatusKept { actor: CutsceneActor, status: u8 },
    /// The mode word the server sent with the running event (s2c 0x032, 0x033, 0x034 `Mode`,
    /// or 0x00A `EventMode`). The reference keeps it beside the word of [`Self::LocalMode`]
    /// (docs/event-other-pc-visibility-survey-8d0c-w123-20261209.json, `reference_rule`).
    ServerMode { mode: u16 },
    /// Ease the body of `actor` to `heading`, in the units of [`Self::ActorFace`]. The renderer
    /// reports under [`ffxi_event::TURN_HOLD_KEY`] when the drawn heading reaches it.
    ActorTurn { actor: CutsceneActor, heading: i32 },
    /// Seat the chase camera behind the player: opcode 0x46 sub 0, or (`at_end`) the end of
    /// an event whose mode words carry the return bit.
    CameraSeat { at_end: bool },
    /// Opcode 0x37 put the local player at the event ground position `x`, `z`. Sent before the
    /// drawn position that carries the change, which is no walk step.
    SelfPlaced { x: i32, z: i32 },
    /// Make `key` the idle motion of `actor` and end its held or looping motion, whichever
    /// routine started it. The name lasts to [`ViewerEvent::CutsceneEnded`].
    ActorIdleMotion { actor: CutsceneActor, key: FourCc },
    /// Opcode 0xCC case 0x20: show the examine page of key item `id`, or close it with `None`.
    /// [`ViewerEvent::CutsceneEnded`] closes it too.
    KeyItemView { id: Option<u16> },
    /// Opcode 0xB4 case 2: the target window shows a name and a gauge that the script gives.
    /// Case 3 (`None`) and [`ViewerEvent::CutsceneEnded`] close it.
    TargetGauge { gauge: Option<EventTargetGauge> },
    /// Opcode 0xAB case 0x11: every actor but the own player fades in again from
    /// [`ViewerEvent::CutsceneEnded`].
    ActorModelsReleased,
    /// The server released the running event (s2c 0x052 case 2) while the script held the camera.
    /// The camera stays held past [`ViewerEvent::CutsceneEnded`], until a script's
    /// `CameraLock { lock: false }`, a zone change or session loss.
    CameraKept,
}

/// The text one 0x028 result shows over its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CombatPopupText {
    /// The result's damage, including zero.
    Damage(u32),
    /// HP the result restored.
    Recovery(u32),
    Miss,
}

/// One 0x028 result shown as text over `target_id`. `skillchain` marks the
/// damage of a closed skillchain, which the result carries in its add-effect
/// block and the client shows after the chain effect, not with the weapon skill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatPopupResult {
    pub target_id: u32,
    pub text: CombatPopupText,
    pub skillchain: bool,
    /// The 0x028 result this popup shows.
    #[serde(default)]
    pub battle: BattleResultMeta,
}

/// One result of a basic attack's 0x028 after the first. The fields hold the same bits as
/// `ViewerEvent::ActionStarted` holds for the first result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUpSwing {
    /// `(resolution, animation)`, as `ActionStarted.result`.
    pub result: (u8, u16),
    /// `(info, hit_distortion, knockback)`, as `ActionStarted.outcome`.
    pub outcome: (u8, u8, u8),
    pub value: u32,
}

/// The reaction kinds of one basic-attack or ranged result: the add-effect block's kind on the target and
/// the spikes block's kind that answers the attacker, 0 where the result has no such block.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultReaction {
    pub add_effect_kind: u8,
    pub spikes_kind: u8,
}

/// One target of an area action's 0x028 with its first result, or one of several results on the
/// only target of a finish. A target without a result reads 0 in every field.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionTargetResult {
    pub target_id: u32,
    /// The bits that `ActionStarted.first_resolution` holds for the first target.
    pub resolution: u8,
    pub info: u8,
    pub hit_distortion: u8,
    pub value: u32,
}

/// What a stored equipment set does to one equipment slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EquipSetPiece {
    /// 'Keep same piece.': the slot is left as worn.
    #[default]
    Keep,
    /// 'Remove piece.': the slot is emptied.
    Remove,
    /// One item instance, found first at its bag and index, then by id.
    Item {
        item_no: u16,
        container: u8,
        index: u8,
    },
}

/// Slots of an equipment set, in equipment index order: Main, Sub, Range, Ammo, Head, ...
pub const EQUIP_SET_SLOTS: usize = 16;

/// The wire content of an s2c 0x017 kind 0x0C prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GmTellPrompt {
    /// The speaker of the chat packet; the reply tell goes to this name.
    pub sender: String,
    pub title: String,
    pub choices: Vec<String>,
}

/// How a GM tell prompt ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GmTellOutcome {
    Picked(String),
    Canceled,
    /// The prompt arrived while every slot was taken.
    SlotsFull,
}

/// Postcard writes a variant as its position, so add new variants at the end.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ViewerEvent {
    ZoneChanged {
        from: Option<u16>,
        to: u16,
    },
    EntityRemoved {
        id: u32,
    },
    Disconnected {
        reason: String,
    },
    LowHp {
        pct: u8,
    },
    EngagedBy {
        entity_id: u32,
    },

    /// s2c 0x058 ASSIST: the server moved our target. `None` is the wire's
    /// zero `AssistNo` (the target went away), which leaves the local target
    /// alone rather than clearing it - retail's `RecvAssist` behaviour for a
    /// zero id is not established.
    /// vendor/server/src/map/packets/s2c/0x058_assist.cpp
    TargetChanged {
        target_id: Option<u32>,
    },

    TellReceived {
        from: String,
        text: String,
    },
    Reconnected {
        downtime_ms: u64,
    },

    MusicChanged {
        slot: u8,
        track_id: u16,
    },

    /// `fade_frames` is the 60 Hz frame count of an event script's 0x5D ramp; 0 sets the
    /// volume at once.
    MusicVolumeChanged {
        slot: u8,
        volume: u8,
        #[serde(default)]
        fade_frames: u16,
    },

    /// Open a zone map without an authored submap.
    MapOpen {
        map_id: u16,
        tutorial: bool,
    },

    /// A named marker from a recording that did not carry the authored slot.
    MapMarkerPlaced {
        map_id: u16,
        x_milli: i32,
        y_milli: i32,
        label: String,
    },

    /// Event script 0x8A CLOSE_MAP: close the Map screen.
    /// research/XiEvents/OpCodes/0x008A.md
    MapClosed,

    LevelUp {
        player_id: u32,
    },

    SkillLevelUp {
        skill_id: u16,
        level: u32,
    },

    ActionStarted {
        actor_id: u32,
        action_id: u32,
        action_kind: u8,
        target_id: Option<u32>,
        /// First result's `resolution` (vendor/server enums/action/resolution.h) and
        /// `animation` (attack.h AttackAnimation) bits; only a `CATEGORY_BASIC_ATTACK` body
        /// carries them, absent otherwise.
        result: Option<(u8, u16)>,
        /// First result's raw `animation` index, for every category: the file-table key of
        /// the caster's effect DAT. Absent on a result-less or truncated body.
        animation: Option<u16>,
        /// First result's `(info, hit_distortion, knockback)` bits
        /// (vendor/server/src/map/packets/s2c/0x028_battle2.cpp GP_SERV_COMMAND_BATTLE2::pack),
        /// read for every category; absent when the body carries no result block. `info` is
        /// only meaningful for a basic attack (vendor/server/src/map/enums/action/info.h).
        outcome: Option<(u8, u8, u8)>,
        /// Complete received first-result value; zero is present and absence is unknown.
        #[serde(default)]
        first_value: Option<u32>,
        /// First result's `resolution` bits for every category, which `result` carries only for
        /// a basic attack. Mob skill effect routines branch on it. Absent with no result block.
        #[serde(default)]
        first_resolution: Option<u8>,
    },

    /// The results after the first of one basic-attack 0x028 on its primary target, in packet
    /// order. The attacker plays one swing for each result, after the swing before it ends.
    /// The event follows the `ActionStarted` of the same 0x028.
    FollowUpSwings {
        actor_id: u32,
        target_id: u32,
        swings: Vec<FollowUpSwing>,
    },

    /// Every target of one 0x028 whose result landed with a knockback level:
    /// `(target_id, level)`, level 1..=7 (vendor/server/src/map/enums/action/knockback.h).
    /// The server moves nobody; the victim's client shoves itself when the
    /// caster's skill routine reaches its knockback stage.
    Knockbacks {
        actor_id: u32,
        hits: Vec<(u32, u8)>,
    },

    /// The first target's first result of one 0x028 carried this non-zero add-effect kind
    /// (for a weapon skill, the skillchain property). The client plays its effect when the
    /// action's routine reaches the additional-effect stage.
    AdditionalEffect {
        actor_id: u32,
        target_id: u32,
        kind: u8,
    },

    /// The results of one 0x028 that the client shows as text over their target, in
    /// packet order. `action_kind` is the 0x028 category, so the presenter can tell a
    /// basic attack's separate swings from one action's simultaneous results.
    CombatPopups {
        actor_id: u32,
        action_kind: u8,
        results: Vec<CombatPopupResult>,
    },

    /// One-shot emote broadcast (s2c 0x05A MOTIONMES): `emote_id` is the wire
    /// MesNum (job emotes arrive as 74..=95), `mode` the EmoteMode byte.
    /// An event's 0x6E emote rides the same event with `event_actor` set to the
    /// cue's actor. The renderer then reports the end of the emote routine
    /// under that actor and the routine name, which ends the event's 0x99 wait.
    /// `None` for a 0x05A.
    EntityEmoted {
        actor_id: u32,
        target_id: u32,
        emote_id: u16,
        param: u16,
        mode: u8,
        event_actor: Option<CutsceneActor>,
        /// Server ids of the alter egos a 0x05A names; 0 fills an unused entry.
        #[serde(default)]
        alter_egos: [u32; 5],
    },

    /// Server-started actor routine: run Scheduler routine `key` on `actor_id`, aimed
    /// at `target_id`. It is not scoped to a cutscene. From s2c 0x038 SCHEDULOR
    /// (`zone_dat` false) the routine comes from the actor's model or the global DAT.
    /// From s2c 0x039 MAPSCHEDULOR with actors named (`zone_dat` true) it comes from the
    /// DAT of `zone_id`, the zone the packet arrived in.
    ActorRoutineStarted {
        actor_id: u32,
        target_id: u32,
        key: FourCc,
        zone_id: u16,
        zone_dat: bool,
    },

    /// Server-started cast animation (s2c 0x03A MAGICSCHEDULOR): the renderer maps `kind`
    /// and `file_num` to an effect DAT and runs its `main` on `actor_id`, aimed at
    /// `target_id` (docs/s2c-03a-magicschedulor-spec-20261206.md). `kind` is the wire
    /// byte; the renderer drops values above 12.
    ActorMagicCast {
        actor_id: u32,
        target_id: u32,
        kind: u8,
        file_num: u16,
    },

    /// Server-started zone routine (s2c 0x039 MAPSCHEDULOR with no actor named): run
    /// Scheduler routine `key` from the DAT of `zone_id`. The renderer hosts it on the
    /// local player (docs/s2c-039-mapschedulor-spec-20261206.md).
    ZoneRoutineStarted {
        key: FourCc,
        zone_id: u16,
    },

    /// A job pick in the job grid of a Moogle: the client starts the job-change effect on
    /// `player_id` when it sends the request, before the server answers
    /// (docs/mog-house-job-change-effect-observations-20261214.json).
    JobChangeEffectStarted {
        player_id: u32,
    },

    VanaTimeSynced {
        game_time: u32,
    },

    /// s2c 0x04C Open: the AH counter menu opened. Edge-triggered (the
    /// snapshot's `AuctionUi::open` stays true until zone change, so a repeat
    /// Open at the counter is only visible here).
    AuctionMenuOpened,

    /// s2c 0x04C Bid echo; `ok` on Result 1, else the LSB message code drives
    /// the retail "You were unable to buy the <item> for <N> gil." echo.
    AuctionBidResult {
        ok: bool,
        item_no: u16,
        price: u32,
        quantity: u32,
    },

    /// s2c 0x04C LotIn verdict ("Merchandise placed on auction." on ok).
    AuctionSellResult {
        ok: bool,
    },

    /// s2c 0x04C AskCommit rejection (no fee quote); `result` is LSB's message
    /// code (197 = auctionutils SellingItems reject, e.g. a partial stack).
    AuctionSellRefused {
        result: u8,
    },

    /// s2c 0x04C LotCancel verdict for sales-status `slot`.
    AuctionCancelResult {
        slot: u8,
        ok: bool,
    },

    /// An event session opened. Everything a [`CutsceneCue`] changes is scoped
    /// to the span between this and [`ViewerEvent::CutsceneEnded`].
    CutsceneStarted {
        event_id: u32,
    },

    /// One staging cue from the running event script.
    Cutscene {
        cue: CutsceneCue,
    },

    /// The event session closed. Every scoped change reverts here, whether or
    /// not the script undid it: retail's de facto teardown for an unpaired
    /// camera lock is the zone change, so the producer sends this on every
    /// exit (script end, cancel, watchdog release, zone change, disconnect).
    CutsceneEnded,

    /// The server placed the local player at `pos`, facing `heading`. The local
    /// movement prediction must restart there at any distance; a small move is
    /// otherwise taken for the echo of the player's own movement.
    SelfRepositioned {
        pos: Vec3,
        heading: u8,
        /// The camera also takes its seat behind `heading`; otherwise it keeps its pose.
        reseat_camera: bool,
    },

    /// The local player crossed a zone line's trigger. The client holds the
    /// player, hides the HUD and fades to black while its 0x05E request waits;
    /// the zone change or [`ViewerEvent::ZoneLineRefused`] ends the hold.
    ZoneLineEntered {
        line_id: u32,
    },

    /// The server refused the zone-line request. Its 0x065 reset arrives as
    /// [`ViewerEvent::SelfRepositioned`]; the hold ends and the scene fades back.
    ZoneLineRefused,

    MapOpenOnSubmap {
        map_id: u16,
        submap: i16,
        tutorial: bool,
    },
    MapMarkerInSlot {
        map_id: u16,
        slot: u16,
        x_milli: i32,
        y_milli: i32,
        label: String,
    },
    /// Event script 0xB9 clears an event marker slot. A named zone also ends
    /// an open event map; `None` clears the slot on the open event map.
    MapMarkerRemoved {
        map_id: Option<u16>,
        slot: u16,
    },
    /// s2c 0x11B: the server set the Style Lock mode, true for Static. The
    /// session also sends false when a job change took the lock off.
    StyleLockSet {
        on: bool,
    },
    /// A crafter's synthesis began (s2c 0x030): the renderer plays the element effect file
    /// `0x1330 + effect` on `actor_id` while the actor's animation byte stays at synth, then
    /// the end routine `kind` names (docs/synthesis-effect-spec-20261221.md). `timer` is the
    /// wire value: 0 waits for the animation byte to change.
    SynthesisEffectStarted {
        actor_id: u32,
        effect: i16,
        kind: i8,
        timer: u16,
    },
    /// A multiple-choice prompt for the GM tell window (s2c 0x017 kind 0x0C).
    GmTellPrompt(GmTellPrompt),
    /// A party chat line from another player carried a call token.
    /// `variant` and `kind` are [`party_call_token`]'s answer.
    /// An inbound party invitation arrived; the alert sound follows it.
    PartyInvitationCue,
    PartyCallCue {
        variant: u8,
        kind: PartyCallKind,
        sender: String,
    },

    /// `actor_id` jumps once: its own `/jump`, or s2c 0x11E.
    EntityJumped {
        actor_id: u32,
    },
    /// s2c 0x02F: play the chocobo dig motion on `actor_id` and its mount.
    ChocoboDigStarted {
        actor_id: u32,
    },
    /// Event script 0xB4 case 0x14: set or animate the open map window's view.
    MapViewSet(MapViewCommand),
    /// Event script 0xB4 cases 0x0A and 0x0B: the countdown window opens with
    /// `units` of 1/60 s left, or closes.
    EventTimerSet {
        units: Option<u32>,
    },
    /// Event script 0xB4 case 6: whether the selection window answers itself.
    EventQueryConfirmSet(QueryConfirm),

    /// The house Moogle's Change Jobs row opened the job chooser: the reference starts
    /// the Moogle's own `job0` routine, a turn then a spinning loop that outlasts the menu.
    MoogleJobMenuOpened,

    /// Event script 0xA8 case 0: the zone's map page loads without a window.
    MapPageLoaded {
        map_id: u16,
    },

    /// The client sent the Mog House exit request. The camera keeps its pose
    /// across the zone change that answers it, unless
    /// [`ViewerEvent::ZoneLineRefused`] comes first.
    MogHouseExitRequested,

    /// The reaction kinds of every result on the primary target of one basic-attack or
    /// ranged-finish 0x028, in packet order, sent only when a result has one. It precedes the `ActionStarted` of the
    /// same 0x028.
    ResultReactions {
        actor_id: u32,
        swings: Vec<ResultReaction>,
    },

    /// s2c 0x05B in a pop mode: run `init`, the mode routine and then the pop `routine` of the
    /// model of `actor_id`, the local player included.
    ActorPopped {
        actor_id: u32,
        routine: FourCc,
    },

    /// A sound effect that a shown message's `0x0E` cue requests.
    MessageSound {
        se_id: u32,
    },

    /// Event script 0x69/0x6A: the sound groups named by `mask` go to `permille` thousandths of
    /// the player's level over `fade_frames` 60 Hz frames. [`ViewerEvent::CutsceneEnded`] and a
    /// zone change restore them.
    EventSoundVolume {
        mask: u8,
        permille: u16,
        fade_frames: u16,
    },

    /// Event script 0x5C sub 0xB1: start the selected song again when its stream stopped.
    EventMusicRestart,
    /// One party or alliance member's position, from s2c 0x0A0 after the Full Map asked.
    MapGroupMember {
        id: u32,
        zone: u16,
        pos: Vec3,
    },
    /// The pose an ending event committed to an actor. It comes before the
    /// [`ViewerEvent::CutsceneEnded`] of that event, and can come before the snapshot that
    /// carries the pose.
    EventActorPlaced {
        id: u32,
        pos: Vec3,
        heading: u8,
    },

    /// Every target of one 0x028 in packet order, the first included, or every result of a finish
    /// on one target. Sent only for more than one entry. It precedes the `ActionStarted` of the
    /// same 0x028.
    ActionTargets {
        actor_id: u32,
        targets: Vec<ActionTargetResult>,
    },

    /// Item ids whose names a chat token or a game message looked up.
    ItemNamesLookedUp {
        ids: Vec<u16>,
    },

    /// The server dropped the local player's sub-area interior.
    SubAreaDropped,
    /// The server wrote the name of actor `id` again after a 0xB5 rename, which ends that rename.
    ActorNameRewritten {
        id: u32,
    },
    /// A GM's answer to the player's call (s2c 0x0B6). The server sends it again at each
    /// zone-in until the player deletes it.
    GmAnswer {
        text: String,
    },
    /// The server's answer to a piece chosen in the equipment set editor (s2c 0x116): the
    /// whole set, with the pieces that cannot go together taken out.
    EquipSetChecked {
        pieces: [EquipSetPiece; EQUIP_SET_SLOTS],
    },
    /// The client did not send a request of this c2s packet id, and the player sees that.
    RequestRefused {
        packet_id: u16,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Frame {
    Hello { protocol_version: u32 },
    Snapshot(Box<SceneSnapshot>),
    Delta(Box<SceneDelta>),
    Event(ViewerEvent),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ViewerCommand {
    Move {
        x: f32,
        y: f32,
        z: f32,
        heading: u8,
    },
    StopMove,
    EndEvent,
    Snapshot,
    Chat {
        kind: u8,
        text: String,
    },
    Tell {
        to: String,
        text: String,
    },
    Follow {
        target_id: u32,
        distance: f32,
    },
    Engage {
        target_id: u32,
    },
    PathTo {
        x: f32,
        y: f32,
        z: f32,
    },
    Cancel,

    Cast {
        spell_id: u32,
        target_id: u32,
        target_index: u16,
        pos_x: f32,
        pos_y: f32,
        pos_z: f32,
    },

    Weaponskill {
        skill_id: u32,
        target_id: u32,
        target_index: u16,
    },

    JobAbility {
        ability_id: u32,
        target_id: u32,
        target_index: u16,
    },

    UseItem {
        container: u8,
        slot: u8,
        item_no: u32,
        target_id: u32,
        target_index: u16,
    },

    /// c2s 0x029 ITEM_MOVE: `to_slot: None` lets the server pick a free slot.
    MoveItem {
        quantity: u32,
        from_container: u8,
        to_container: u8,
        from_slot: u8,
        to_slot: Option<u8>,
    },

    BankWhenFull {
        threshold: u8,
        mog_house_zoneline: u32,
    },

    /// Delivery box interaction from the dedicated screen. Maps 1:1 to the
    /// session's `AgentCommand::DeliveryBox` / take chain (see `relay.rs`).
    DeliveryBox {
        op: DeliveryOp,
    },

    /// Capture the native client's primary window to PNG via Bevy render-target
    /// readback — no focus or screen-recording permission needed. GUI-side only:
    /// the relay routes it into `DebugControl`, not the session (which treats
    /// `AgentCommand::Screenshot` as a no-op). `None` leaves default naming
    /// (`screenshot-N.png`) to the GUI side.
    Screenshot {
        path: Option<String>,
    },
}

/// Viewer-issued delivery box operations. A thinner vocabulary than the
/// session's `DeliveryBoxOp`: the recipient is pulled from the session's locked
/// name (never re-sent by the viewer), and Open/Take fan out to the right
/// per-box command server-side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DeliveryOp {
    /// DeliOpen (Outgoing) / PostOpen (Incoming).
    Open { box_no: DeliveryBoxNo },
    /// PostClose the open box.
    Close,
    /// Verify a recipient name before staging (Outgoing).
    Query { recipient: String },
    /// Stage `quantity` of LOC_INVENTORY `inventory_slot` (0 = gil) into outbox
    /// `slot`. Recipient comes from the locked name server-side.
    Set {
        slot: u8,
        inventory_slot: u8,
        quantity: u32,
    },
    /// Dispatch the staged item in outbox `slot`.
    Send { slot: u8 },
    /// Cancel a staged (take back) or dispatched item in outbox `slot`.
    CancelSlot { slot: u8 },
    /// Take an incoming parcel in inbox `slot` (session runs Accept→Get).
    Take { slot: u8 },
    /// Return an incoming parcel in inbox `slot` to its sender.
    Reject { slot: u8 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClientFrame {
    Hello { protocol_version: u32 },
    Command(ViewerCommand),
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_layout_edit_round_trips_through_the_frame_nums() {
        use super::{LayoutCell, LayoutEdit};

        let place = LayoutEdit {
            container: 1,
            slot: 2,
            item: 23,
            from: None,
            mannequin: None,
        };
        let rearrange = LayoutEdit {
            from: Some(LayoutCell {
                column: 2,
                row: 10,
                rotation: 0,
            }),
            ..place
        };
        let stored_doll = LayoutEdit {
            mannequin: Some((8, 3)),
            ..place
        };
        let moved_doll = LayoutEdit {
            mannequin: Some((8, 3)),
            ..rearrange
        };
        for edit in [place, rearrange, stored_doll, moved_doll] {
            assert_eq!(LayoutEdit::from_nums(&edit.to_nums()), Some(edit));
        }
        assert_eq!(LayoutEdit::from_nums(&[1, 2]), None);
    }

    #[test]
    fn a_gardening_frame_names_its_list_and_the_pot_it_looks_at() {
        use super::{DialogState, GardeningList, GardeningPot, MogHouseMenuLevel, MOG_MENU_NPC_ID};

        let at = |level: MogHouseMenuLevel, nums: Vec<i32>| DialogState {
            npc_id: MOG_MENU_NPC_ID,
            prompt: Some(level.prompt().into()),
            nums,
            ..Default::default()
        };
        let pots = at(MogHouseMenuLevel::GardeningPotList, vec![1, 3, 7]);
        assert_eq!(
            pots.gardening_list(),
            Some(GardeningList {
                container: 1,
                slots: vec![3, 7],
            })
        );
        assert_eq!(pots.gardening_pot(1), Some((1, 7)));
        assert_eq!(pots.gardening_pot(2), None);

        let pot = GardeningPot {
            container: 1,
            slot: 3,
            item: 217,
        };
        assert_eq!(GardeningPot::from_nums(&pot.to_nums()), Some(pot));
        let mut nums = pot.to_nums().to_vec();
        nums.extend([1, 2]);
        let seeds = at(MogHouseMenuLevel::GardeningSeedList, nums);
        assert_eq!(
            seeds.gardening_list(),
            Some(GardeningList {
                container: 1,
                slots: vec![2],
            })
        );
        assert_eq!(seeds.gardening_pot(0), Some((1, 3)));
        let sow = at(
            MogHouseMenuLevel::GardeningSowConfirm,
            pot.to_nums().to_vec(),
        );
        assert!(sow.is_yes_no_row());
        assert_eq!(sow.gardening_list(), None);
        assert_eq!(sow.gardening_pot(0), Some((1, 3)));
        let chooser = at(MogHouseMenuLevel::GardeningSafe, Vec::new());
        assert_eq!(chooser.gardening_pot(0), None);
    }

    #[test]
    fn event_map_v100_and_authored_postcard_records_roundtrip() {
        use super::ViewerEvent;

        let legacy_open = [10, 0xea, 1, 1];
        let legacy_marker = [11, 0xea, 1, 0, 0, 4, b'A', b'r', b'v', b'a'];
        assert!(matches!(
            postcard::from_bytes::<ViewerEvent>(&legacy_open).unwrap(),
            ViewerEvent::MapOpen {
                map_id: 234,
                tutorial: true
            }
        ));
        assert!(matches!(
            postcard::from_bytes::<ViewerEvent>(&legacy_marker).unwrap(),
            ViewerEvent::MapMarkerPlaced { map_id: 234, x_milli: 0, y_milli: 0, label } if label == "Arva"
        ));
        for event in [
            ViewerEvent::MapOpenOnSubmap {
                map_id: 234,
                submap: -1,
                tutorial: true,
            },
            ViewerEvent::MapMarkerInSlot {
                map_id: 234,
                slot: 0,
                x_milli: -40211,
                y_milli: -8110,
                label: "Arva".into(),
            },
        ] {
            let bytes = postcard::to_allocvec(&event).unwrap();
            let decoded: ViewerEvent = postcard::from_bytes(&bytes).unwrap();
            assert_eq!(
                serde_json::to_value(decoded).unwrap(),
                serde_json::to_value(event).unwrap()
            );
        }
    }

    /// A placement opcode keeps its own height while 0x33 holds the floor
    /// snap and otherwise lands on the collision floor.
    #[test]
    fn floor_snap_hold_keeps_the_placed_height() {
        let mut flags = EventActorFlags::default();
        assert_eq!(flags.placed_height(12.0, Some(3.0)), 3.0);
        assert_eq!(flags.placed_height(12.0, None), 12.0, "no floor keeps it");
        flags.assign(EventActorFlag::FloorSnapHold, true);
        assert_eq!(flags.placed_height(12.0, Some(3.0)), 12.0);
        flags.assign(EventActorFlag::FloorSnapHold, false);
        assert_eq!(flags.placed_height(12.0, Some(3.0)), 3.0);
        flags.assign(EventActorFlag::ExtraA, true);
        assert!(flags.extra_a && !flags.extra_b && !flags.floor_snap_hold);
    }

    /// Each opcode bit lands on the reference word and bit recorded for it.
    #[test]
    fn flag_bits_map_to_the_reference_words() {
        let cases = [
            (EventActorFlag::Op2f, 120, 0x8_0000),
            (EventActorFlag::Op61, 128, 0x1),
            (EventActorFlag::IdleSteps, 128, 0x2),
            (EventActorFlag::Op7c, 128, 0x2_0000),
            (EventActorFlag::Op86, 12, 0x8),
            (EventActorFlag::OpA4, 12, 0x400_0000),
            (EventActorFlag::OpA5, 12, 0x800),
            (EventActorFlag::OpC0, 12, 0x1000),
            (EventActorFlag::ModelMode, 12, 0x8_0000),
            (EventActorFlag::ModelVariantLow, 12, 0x10_0000),
            (EventActorFlag::ModelVariantHigh, 12, 0x20_0000),
        ];
        let words = |f: &EventActorFlags| [f.word_120(), f.word_128(), f.word_12c()];
        let rest = words(&EventActorFlags::default());
        assert_eq!(rest, [0, 0x2_0001, 0], "actor init sets +0x128 0x20001");
        for (flag, word, bit) in cases {
            let slot = match word {
                120 => 0,
                128 => 1,
                _ => 2,
            };
            let mut want = rest;
            let mut flags = EventActorFlags::default();
            flags.assign(flag, true);
            want[slot] |= bit;
            assert_eq!(words(&flags), want, "{flag:?} set");
            flags.assign(flag, false);
            want[slot] &= !bit;
            assert_eq!(words(&flags), want, "{flag:?} clear");
        }
    }

    /// 0x61 and 0x7C sub 0 clear +0x128 bits 0x1 and 0x20000; event end sets
    /// both again (zone 50 event 3036 reads 0xa0000001 during, 0xa0020001 after).
    #[test]
    fn event_end_sets_the_0x61_and_0x7c_bits_again() {
        let mut flags = EventActorFlags::default();
        flags.assign(EventActorFlag::Op7c, false);
        assert_eq!(flags.word_128(), 0x1);
        flags.assign(EventActorFlag::Op61, false);
        assert_eq!(flags.word_128(), 0);
        flags.end_event();
        assert_eq!(flags.word_128(), 0x2_0001);
        assert_eq!(flags, EventActorFlags::default());
    }

    /// 0x2F's +0x120 bit 0x80000 outlives the event, and the 0x33 hold does not
    /// (zone 102 event 209 reads 0x40cf4000 on indexes 672 and 673 after end).
    #[test]
    fn event_end_keeps_the_0x2f_bit_and_drops_the_hold() {
        let mut flags = EventActorFlags::default();
        flags.assign(EventActorFlag::Op2f, true);
        flags.assign(EventActorFlag::FloorSnapHold, true);
        flags.end_event();
        assert!(flags.op_2f);
        assert!(!flags.floor_snap_hold);
    }

    /// 0x84's rebuild request leaves +0x12C bit 0x1 clear and keeps the other bits.
    #[test]
    fn model_rebuild_leaves_no_bit() {
        let mut flags = EventActorFlags::default();
        flags.assign(
            EventActorFlag::Talk {
                word: 6,
                listener: 7,
            },
            true,
        );
        let before = flags;
        flags.assign(EventActorFlag::ModelRebuild, true);
        assert_eq!(flags, before);
        assert_eq!(flags.word_12c(), 0x100);
    }

    /// 0x96 leaves the variant bits that 0x95 wrote.
    #[test]
    fn leaving_model_mode_keeps_the_variant() {
        let mut flags = EventActorFlags::default();
        flags.assign(EventActorFlag::ModelMode, true);
        flags.assign(EventActorFlag::ModelVariantHigh, true);
        assert_eq!(flags.word_12c(), 0x28_0000);
        flags.assign(EventActorFlag::ModelMode, false);
        assert_eq!(flags.word_12c(), 0x20_0000);
    }

    #[test]
    fn actor_rates_scale_until_event_end() {
        let mut flags = EventActorFlags::default();
        assert_eq!((flags.turn_rate(), flags.head_look_rate()), (1.0, 1.0));
        flags.assign(EventActorFlag::TurnRate { percent: 5 }, true);
        flags.assign(EventActorFlag::HeadLookRate { percent: 200 }, true);
        assert_eq!((flags.turn_rate(), flags.head_look_rate()), (0.05, 2.0));
        flags.assign(EventActorFlag::TurnRate { percent: 0 }, true);
        assert_eq!(flags.turn_rate(), 1.0);
        flags.assign(EventActorFlag::TurnRate { percent: 5 }, true);
        flags.end_event();
        assert_eq!(flags, EventActorFlags::default());
    }

    #[test]
    fn deferred_task_sets_its_word_bits_until_event_end() {
        let mut flags = EventActorFlags::default();
        flags.assign(EventActorFlag::DeferredTask, true);
        assert_eq!(flags.word_120(), 0x180);
        flags.end_event();
        assert_eq!(flags.word_120(), 0);
    }

    /// An actor without an entry reads every bit clear.
    #[test]
    fn event_actor_flags_of_defaults_to_clear() {
        let snapshot = SceneSnapshot {
            event_actor_flags: vec![EventActorFlags {
                id: 7,
                floor_snap_hold: true,
                ..EventActorFlags::default()
            }],
            ..SceneSnapshot::default()
        };
        assert!(snapshot.event_actor_flags_of(7).floor_snap_hold);
        let other = snapshot.event_actor_flags_of(8);
        assert_eq!(other.id, 8);
        assert!(!other.floor_snap_hold);
    }

    /// The rest pair applies outside events and returns when the override ends.
    #[test]
    fn scene_wind_is_the_override_else_the_rest_pair() {
        let mut snapshot = SceneSnapshot::default();
        assert_eq!(snapshot.scene_wind(), EventWind { base: 4, width: 10 });
        snapshot.event_wind = Some(EventWind { base: 0, width: 1 });
        assert_eq!(snapshot.scene_wind(), EventWind { base: 0, width: 1 });
        snapshot.event_wind = None;
        assert_eq!(snapshot.scene_wind(), EventWind::REST);
    }

    /// Event end turns +0x12C 0x30000 into 0x20000 (zone 87 event 164),
    /// clears the 0x33 hold at +0x120 but keeps the 0x2F bit, and clears the 0x86
    /// bit (zone 245 event 10013: 0x20300108 to 0x20300000) with the 0xA4 and
    /// 0xA5 bits. 0x94's bit 0x20000 and 0xC0's bit 0x1000 stay.
    #[test]
    fn event_end_clears_the_event_pass_bits() {
        let mut flags = EventActorFlags::default();
        for flag in [
            EventActorFlag::ExtraA,
            EventActorFlag::ExtraB,
            EventActorFlag::FloorSnapHold,
            EventActorFlag::Op2f,
            EventActorFlag::Op86,
            EventActorFlag::OpA4,
            EventActorFlag::OpA5,
            EventActorFlag::OpC0,
        ] {
            flags.assign(flag, true);
        }
        assert_eq!(flags.word_12c(), 0x403_1808);
        flags.end_event();
        assert_eq!(flags.word_12c(), 0x2_1000);
        assert_eq!(flags.word_120(), 0x8_0000);
    }

    /// The event variant reads only while 0x95's model mode holds.
    #[test]
    fn event_model_variant_reads_only_in_model_mode() {
        let mut flags = EventActorFlags::default();
        flags.assign(EventActorFlag::ModelVariantLow, true);
        assert_eq!(flags.event_model_variant(), None);
        flags.assign(EventActorFlag::ModelMode, true);
        assert_eq!(flags.event_model_variant(), Some(1));
    }

    /// Talk start sets +0x12C bit 0x100 and +0x148; 0x7B and event end return both to 0.
    #[test]
    fn talk_start_stop_and_event_end_drive_words_12c_and_148() {
        let mut flags = EventActorFlags::default();
        flags.assign(
            EventActorFlag::Talk {
                word: 6,
                listener: 7,
            },
            true,
        );
        assert_eq!((flags.word_12c(), flags.word_148()), (0x100, 6));
        flags.assign(EventActorFlag::TalkStopped, true);
        assert_eq!((flags.word_12c(), flags.word_148()), (0, 0));
        assert_eq!(flags, EventActorFlags::default());

        flags.assign(
            EventActorFlag::Talk {
                word: 9,
                listener: 7,
            },
            true,
        );
        flags.assign(EventActorFlag::BlinkHeld, true);
        flags.end_event();
        assert_eq!(flags, EventActorFlags::default());
    }

    /// A look toward a point swaps bit 0x100 for 0x200 and keeps the +0x148 word.
    #[test]
    fn look_at_point_keeps_the_talk_word() {
        let mut flags = EventActorFlags::default();
        flags.assign(
            EventActorFlag::Talk {
                word: 6,
                listener: 7,
            },
            true,
        );
        flags.assign(EventActorFlag::LookAtPoint { pitch: -3, yaw: 5 }, true);
        assert_eq!((flags.word_12c(), flags.word_148()), (0x200, 6));
        assert_eq!((flags.look_pitch, flags.look_yaw), (-3, 5));
        flags.assign(
            EventActorFlag::Talk {
                word: 4,
                listener: 8,
            },
            true,
        );
        assert_eq!((flags.word_12c(), flags.word_148()), (0x100, 4));
        assert_eq!(flags.talk_listener, 8);
        flags.assign(EventActorFlag::LookAtPoint { pitch: 0, yaw: 0 }, false);
        assert_eq!(flags, EventActorFlags::default());
    }

    #[test]
    fn legacy_clock_hold_cue_uses_hour_only_defaults() {
        let cue: super::CutsceneCue = serde_json::from_value(serde_json::json!({
            "ClockHold": {"stop": true, "hour": null}
        }))
        .unwrap();
        assert!(matches!(
            cue,
            super::CutsceneCue::ClockHold {
                stop: true,
                hour: None,
                minute: 0,
                day_from_epoch: None
            }
        ));
    }
    use super::*;

    #[test]
    fn only_the_monstrosity_main_job_shows_the_monster_plate() {
        assert!(super::shows_monster_plate(Some(super::MONSTROSITY_JOB)));
        assert!(!super::shows_monster_plate(Some(1)));
        assert!(!super::shows_monster_plate(None));
    }

    fn sample_auction() -> AuctionUi {
        let mut sales_status = [None; AH_SALES_SLOT_COUNT];
        sales_status[2] = Some(AhSaleStatus {
            stat: 1,
            item_no: 4570,
            quantity: 12,
            price: 1_180,
            market_no: 4,
            timestamp: 1_700_000_100,
        });
        AuctionUi {
            open: true,
            open_generation: 3,
            browse: Some(AhCatalogView {
                category: 7,
                total: 2,
                listings: vec![
                    AhListingView {
                        item_id: 4570,
                        singles_for_sale: 14,
                        stacks_for_sale: Some(3),
                    },
                    AhListingView {
                        item_id: 17440,
                        singles_for_sale: 0,
                        stacks_for_sale: None,
                    },
                ],
            }),
            history: AuctionHistory::Entries(AhHistoryView {
                item_id: 4570,
                stack: true,
                open_listings: 3,
                category: 7,
                sales: vec![AhSaleView {
                    price: 1_180,
                    sell_date: 1_700_000_000,
                    seller: "Aliya".into(),
                    buyer: "Sylvie".into(),
                }],
            }),
            sales_status,
            fee_quote: Some(AhFeeQuote {
                fee: 9,
                inventory_slot: 5,
                item_no: 4570,
                stack: true,
                asking_price: 1_180,
            }),
            busy: Some(AuctionBusy::Downloading),
            bid_unanswered: true,
        }
    }

    fn sample_snapshot() -> SceneSnapshot {
        SceneSnapshot {
            party_status_effects: Vec::new(),
            maze_unlocks: None,
            maze_tabulae: Vec::new(),
            stage: Stage::InZone,
            char_name: Some("Sylvie".into()),
            zone_id: Some(230),
            self_pos: Position {
                pos: Vec3 {
                    x: -10.5,
                    y: 0.0,
                    z: 42.25,
                },
                heading: 64,
                speed: 25,
                speed_base: 25,
            },
            self_drawn_pos: None,
            entities: vec![Entity {
                id: 0x1701234,
                act_index: 7,
                kind: EntityKind::Pc,
                name: Some("Other".into()),
                pos: Vec3 {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                },
                heading: 32,
                hp_pct: Some(80),
                bt_target_id: 0,
                face_target: 0,
                position_update: Some(PositionUpdate {
                    counter: 0,
                    previous_counter: Some(8190),
                    revision: 2,
                    keeps_server_height: false,
                }),
                claim_id: 0,
                speed: 0,
                speed_base: 0,
                look: None,
                animation: 0,
                animationsub: 0,
                mount: None,
                status: 0,
                char_flags: CharFlags::default(),
                monstrosity: false,
                monster_name: None,
                costume: None,
                name_vis: None,
            }],
            party: vec![],
            zone_generation: 7,
            chat: vec![ChatLine {
                channel: ChatChannel::Say,
                sender: "Other".into(),
                text: "hi".into(),
                server_ts: 1_700_000_000,
                local_seq: 0,
                spans: Vec::new(),
                stamp: String::new(),
                relation: None,
                result: None,
                battle: None,
            }]
            .into(),
            chat_base_seq: 0,
            treasure_pool: vec![],
            party_invite: Some("Readability".into()),
            party_invite_alliance: false,
            player_trade: PlayerTrade::default(),
            inventory_initial_load_complete: false,
            storage_access: None,
            self_vitals_ready: false,
            spells_known_received: false,
            command_data_received: false,
            job_traits_known: None,
            received_self_server_status: None,
            mounts_known: None,
            received_self_login_form: None,
            received_clistatus_main_job: None,
            received_self_status_effects: None,
            received_clistatus_jobs: None,
            ability_recasts_received: false,
            self_chat_sources: None,
            held_linkshell_items: None,
            self_blue_magic_sources: None,
            self_automaton: None,
            received_miscdata_job_operands: None,
            self_monster: None,
            monster_roster: None,
            room_login: false,
            ballista_gauges: None,
            self_chocobo_index: 0,
            spell_recasts: None,
            diagnostics: Diagnostics {
                stage: Some(Stage::InZone),
                blowfish_status: Some(BlowfishStatus::Accepted),
                sync_in: Some(42),
                sync_out: Some(43),
                last_server_packet_age_ms: Some(123),
                map_server_addr: Some("127.0.0.1:54230".into()),
            },
            net_stats: NetStats {
                send_bps: 152,
                recv_bps: 539,
                send_health: Some(100),
                recv_health: Some(100),
            },
            current_goal: Some(ReactorGoal::Engaged {
                target_id: 0x99,
                attack_issued: true,
            }),
            last_reconnect: Some(ReconnectInfo {
                downtime_ms: 1234,
                at_unix_ms: 1_700_000_001_000,
            }),
            producer_monotonic_ms: 1_500,
            self_char_id: Some(0xCAFE_F00D),
            self_pet_targid: Some(0x010E),
            self_conflict: SelfConflict {
                petra_count: 3,
                gate_breach: true,
                board: ConflictBoard {
                    score: [120, 80, 40],
                    scoreboard: [2, 1],
                    match_points: [5, 4, 3],
                    match_set: 1,
                    flammes: 0x0008_0025,
                    flamme_flg: 1,
                },
            },
            own_pet: Some(PetState {
                act_index: 0x010E,
                name: Some("Wyvern".into()),
                hp_pct: 88,
                mp_pct: 40,
                tp: 1200,
            }),
            entity_masters: vec![EntityMaster {
                act_index: 0x0111,
                master_act_index: 0x0400,
            }],
            geo_indi_auras: vec![GeoIndiAura {
                id: 0xCAFE_F00D,
                element: 0,
                size: 1,
            }],
            dialog: None,
            fish_ranking: None,
            shop: None,
            delivery_box: None,
            status_icons: Vec::new(),
            status_icon_expiries: Vec::new(),
            ability_recasts: Vec::new(),
            logout_countdown: None,
            death_homepoint_secs: None,
            weather: None,
            weather_transition_minutes: 0,
            event_ko_deferred: false,
            equipped: [None; 16],
            equipped_refs: [None; 16],
            spells_known: Vec::new(),
            job_abilities_known: Vec::new(),
            weaponskills_known: Vec::new(),
            pet_abilities_known: Vec::new(),
            key_items: Vec::new(),
            key_items_seen: Vec::new(),
            job_levels: Vec::new(),
            main_job: 0,
            equip_lock_slots: 0,
            mastery_rank: None,
            mentor_rank: 0,
            can_thumbs_up_mentor: 0,
            job_mastery_flags: 0,
            job_mastery_levels: Vec::new(),
            skill_base: Vec::new(),
            currencies_1: Vec::new(),
            currencies_2: Vec::new(),
            conquest_world: None,
            conquest_points: None,
            campaign: None,
            colonization: None,
            synthesis_result: None,
            zones_visited: Vec::new(),
            roe_active_log: None,
            roe_active_log_arrivals: 0,
            quest_log: QuestLog::default(),
            mission_log: MissionLog::default(),
            unity_info: UnityInfoValues::default(),
            containers: Vec::new(),
            furnishings: Vec::new(),
            item_augments: Vec::new(),
            item_augment_headers: Vec::new(),
            item_escutcheons: Vec::new(),
            item_help_lines: Vec::new(),
            model_radii: Default::default(),
            item_signatures: Vec::new(),
            event_text_roll: None,
            moogle_menu_held: false,
            stats: None,
            bazaar: None,
            auction: sample_auction(),
            play_time_s: 0,
            play_time_synced_unix: 0,
            blacklist: Vec::new(),
            blacklist_reply: None,
            concierge_listing: Vec::new(),
            objective: ObjectiveView::default(),
            self_fishing: None,
            self_server_status: 0,
            self_charmed: false,
            mog_house_music: false,
            arrival_entities_awaited: 0,
            ability_charge_adjustments: Vec::new(),
            weather_requests: 0,
            self_frozen: false,
            self_hide_flag: false,
            control_lock: ControlLock::default(),
            self_mount: None,
            self_casting: None,
            myroom: Some(MyRoom {
                model: 257,
                sub_map: 0,
            }),
            event_scene_zone: None,
            area_zone: None,
            event_scene_sub_area: None,
            event_actor_scales: vec![EventActorScale {
                id: 0x0100_1234,
                percent: 93,
            }],
            event_wind: Some(EventWind { base: 0, width: 1 }),
            event_weather: Some(EventWeather {
                weather: 2,
                fade_seconds: 30,
            }),
            event_actor_flags: vec![EventActorFlags {
                id: 0x0100_1234,
                floor_snap_hold: true,
                ..Default::default()
            }],
            mh_2f_unlocked: None,
            mh_guest: None,
            mh_open: None,
            sub_area: None,
            voyage: None,
            emote_jobs: None,
            emote_chairs: None,
            chat_filter_words: None,
            config_word: None,
            party_languages: None,
            own_search_comment: Default::default(),
            own_bazaar_message: None,
            check: None,
            check_message: None,
            widescan: WidescanList::default(),
            death_menu_offer: None,
            party_member_list: PartyMemberListView::default(),
            party_requests: Vec::new(),
            party_quartermaster: None,
            linkshell_roster: LinkshellRosterView::default(),
            player_search: PlayerSearchView::default(),
            player_comment: PlayerCommentView::default(),
            progression: ProgressionValues::default(),
            map_marker_masks: None,
            roe: RoeState::default(),
            chocobet: None,
        }
    }

    #[test]
    fn commands_stay_drawn_behind_the_house_menus_only() {
        use super::MogHouseMenuLevel as Level;
        for level in [
            Level::Root,
            Level::JobType,
            Level::JobGrid,
            Level::DeliveryChooser,
        ] {
            assert!(level.keeps_commands(), "{level:?}");
        }
        for level in [Level::GardeningSafe, Level::Layout, Level::LayoutSafe] {
            assert!(!level.keeps_commands(), "{level:?}");
        }
    }

    #[test]
    fn self_in_mog_house_mirrors_producer_logic() {
        let mut snap = sample_snapshot();
        assert!(snap.self_in_mog_house(), "myroom cluster alone suffices");

        snap.myroom = None;
        assert!(!snap.self_in_mog_house(), "no myroom and empty party");

        snap.party = vec![PartyMember {
            id: 0xCAFE_F00D,
            act_index: 0,
            name: None,
            hp: 1,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 230,
            main_job: 1,
            main_job_lv: 1,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: true,
        }];
        assert!(
            !snap.self_in_mog_house(),
            "the self party member's moghouse flag must not decide where we are"
        );
    }

    #[test]
    fn status_seven_hides_an_actor_of_any_model() {
        let base = sample_snapshot().entities.remove(0);
        let npc = |modelid, status| Entity {
            kind: EntityKind::Npc,
            look: Some(EntityLook::Standard { modelid }),
            status,
            ..base.clone()
        };
        for modelid in [52, 1336, 2423] {
            let hidden = npc(modelid, status_type::STATUS_7);
            assert!(hidden.is_invisible(), "model {modelid}");
            assert!(!hidden.is_targetable(), "model {modelid}");
            let shown = npc(modelid, status_type::NORMAL);
            assert!(!shown.is_invisible(), "model {modelid}");
            assert!(shown.is_targetable(), "model {modelid}");
        }
    }

    #[test]
    fn status_four_and_five_hide_a_body_but_no_door_or_ship() {
        let base = sample_snapshot().entities.remove(0);
        let with_look = |kind, look, status| Entity {
            kind,
            look: Some(look),
            status,
            ..base.clone()
        };
        let body = EntityLook::Standard { modelid: 388 };
        let door = EntityLook::Door {
            size: 2,
            door_id: None,
        };
        let ship = EntityLook::Transport {
            size: 4,
            model_id: Some(18),
            animation_start: None,
            travel_secs: None,
        };
        for status in [status_type::STATUS_4, status_type::STATUS_5] {
            let hides = |kind, look: &EntityLook| with_look(kind, *look, status).is_invisible();
            assert!(hides(EntityKind::Npc, &body), "status {status}");
            assert!(hides(EntityKind::Mob, &body), "status {status}");
            assert!(!hides(EntityKind::Pc, &body), "status {status}");
            assert!(!hides(EntityKind::Other, &door), "status {status}");
            assert!(!hides(EntityKind::Other, &ship), "status {status}");
        }
        assert!(with_look(EntityKind::Other, door, status_type::STATUS_7).is_invisible());
    }

    #[test]
    fn only_a_normal_status_npc_is_targetable_among_0_4_5_and_7() {
        let base = sample_snapshot().entities.remove(0);
        for (status, targetable) in [
            (status_type::NORMAL, true),
            (status_type::STATUS_4, false),
            (status_type::STATUS_5, false),
            (status_type::STATUS_7, false),
        ] {
            let npc = Entity {
                kind: EntityKind::Npc,
                status,
                ..base.clone()
            };
            assert_eq!(npc.is_targetable(), targetable, "status {status}");
        }
    }

    #[test]
    fn the_visibility_gate_hides_0x00e_actors_but_not_players() {
        let base = sample_snapshot().entities.remove(0);
        let gated_flags = CharFlags {
            auto_party: true,
            ..base.char_flags
        };
        let npc = Entity {
            kind: EntityKind::Npc,
            char_flags: gated_flags,
            ..base.clone()
        };
        assert!(npc.visibility_gated() && npc.is_invisible());
        assert!(!npc.is_targetable() && !npc.is_cycle_candidate());
        let listed_npc = Entity {
            char_flags: CharFlags {
                visibility_listed: true,
                ..gated_flags
            },
            ..npc.clone()
        };
        assert!(!listed_npc.visibility_gated() && !listed_npc.is_invisible());
        assert!(listed_npc.is_targetable() && listed_npc.is_cycle_candidate());
        let open_npc = Entity {
            kind: EntityKind::Npc,
            ..base.clone()
        };
        assert!(!open_npc.visibility_gated());
        let party_pc = Entity {
            char_flags: gated_flags,
            ..base
        };
        assert!(!party_pc.visibility_gated() && !party_pc.is_invisible());
    }

    #[test]
    fn targetability_rules() {
        let base = sample_snapshot().entities.remove(0);
        assert_eq!(base.kind, EntityKind::Pc);

        let live_pc = base.clone();
        assert!(live_pc.is_targetable() && live_pc.is_cycle_candidate());

        let dead_pc = Entity {
            hp_pct: Some(0),
            ..base.clone()
        };
        assert!(dead_pc.is_dead());
        assert!(
            dead_pc.is_targetable(),
            "dead PC stays targetable for Raise"
        );
        assert!(
            !dead_pc.is_cycle_candidate(),
            "no corpse cycles, even an ally's"
        );

        let dead_mob = Entity {
            kind: EntityKind::Mob,
            hp_pct: Some(0),
            ..base.clone()
        };
        assert!(!dead_mob.is_targetable() && !dead_mob.is_cycle_candidate());

        let live_mob = Entity {
            kind: EntityKind::Mob,
            hp_pct: Some(50),
            status: 1,
            ..base.clone()
        };
        assert!(live_mob.is_targetable() && live_mob.is_cycle_candidate());

        let other = Entity {
            kind: EntityKind::Other,
            look: None,
            ..base.clone()
        };
        assert!(!other.is_targetable());

        let door = Entity {
            kind: EntityKind::Other,
            look: Some(EntityLook::Door {
                size: 2,
                door_id: None,
            }),
            ..base.clone()
        };
        assert!(
            door.is_targetable() && door.is_cycle_candidate(),
            "doors (Other + Door look) are interactable targets"
        );
        assert_eq!(door.status, status_type::NORMAL);
        assert!(door.is_door_triggerable());

        let door_updating = Entity {
            status: status_type::UPDATE,
            ..door.clone()
        };
        assert!(
            !door_updating.is_door_triggerable() && !door_updating.is_targetable(),
            "LSB drops the Talk on a door whose status is not NORMAL"
        );

        let npc_updating = Entity {
            kind: EntityKind::Npc,
            status: status_type::UPDATE,
            ..base.clone()
        };
        assert!(
            npc_updating.is_targetable(),
            "the exact-NORMAL gate is door-only; NPCs keep the fail-open blacklist"
        );

        let transport = Entity {
            kind: EntityKind::Other,
            look: Some(EntityLook::Transport {
                size: 3,
                model_id: None,
                animation_start: None,
                travel_secs: None,
            }),
            ..base.clone()
        };
        assert!(
            !transport.is_targetable(),
            "transports/elevators stay non-targetable"
        );

        let npc_unknown_hp = Entity {
            kind: EntityKind::Npc,
            hp_pct: None,
            ..base.clone()
        };
        assert!(
            npc_unknown_hp.is_targetable(),
            "unknown-HP NPC stays targetable"
        );

        for status in [2u8, 3, 4, 6, 18, 20] {
            let hidden = Entity {
                kind: EntityKind::Mob,
                hp_pct: Some(50),
                status,
                ..base.clone()
            };
            assert!(
                !hidden.is_targetable(),
                "STATUS_TYPE {status} must not be targetable"
            );
        }
    }

    #[test]
    fn entity_look_codecs_preserve_every_variant() {
        const TRANSPORT_POSTCARD: &[u8] = &[3, 3, 1, 14, 1, 192, 196, 7, 1, 8];
        let variants = [
            (EntityLook::Standard { modelid: 321 }, "standard"),
            (EntityLook::Appearance { modelid: 1977 }, "appearance"),
            (
                EntityLook::InitializedAppearance { modelid: 1977 },
                "initialized_appearance",
            ),
            (
                EntityLook::Equipped {
                    face: 1,
                    race: 2,
                    head: 3,
                    body: 4,
                    hands: 5,
                    legs: 6,
                    feet: 7,
                    main: 8,
                    sub: 9,
                    ranged: 10,
                },
                "equipped",
            ),
            (
                EntityLook::Door {
                    size: 2,
                    door_id: Some(*b"_6ww"),
                },
                "door",
            ),
            (
                EntityLook::Transport {
                    size: 3,
                    model_id: Some(14),
                    animation_start: Some(123_456),
                    travel_secs: Some(8),
                },
                "transport",
            ),
        ];
        for (look, tag) in variants {
            let json = serde_json::to_value(look).unwrap();
            assert_eq!(json["kind"], tag);
            assert_eq!(serde_json::from_value::<EntityLook>(json).unwrap(), look);
            let bytes = postcard::to_allocvec(&look).unwrap();
            assert_eq!(postcard::from_bytes::<EntityLook>(&bytes).unwrap(), look);
            if matches!(look, EntityLook::Transport { .. }) {
                assert_eq!(bytes, TRANSPORT_POSTCARD);
            }
        }
    }

    #[test]
    fn the_house_record_is_awaited_in_the_gated_cities_only() {
        let mut snap = sample_snapshot();
        snap.mh_guest = None;
        for zone in 229..=243 {
            snap.zone_id = Some(zone);
            let gated = matches!(zone, 230..=232 | 234..=236 | 238..=241);
            assert_eq!(snap.self_house_record_pending(), gated, "zone {zone}");
        }
        snap.zone_id = Some(230);
        snap.mh_guest = Some(false);
        assert!(!snap.self_house_record_pending(), "the record arrived");
        snap.mh_guest = None;
        snap.myroom = None;
        snap.party.clear();
        assert!(!snap.self_house_record_pending(), "not in a Mog House");
    }

    #[test]
    fn a_mog_house_is_home_only_in_a_city_of_the_home_nation() {
        assert!(mog_house_is_home(Some(231), Some(0)));
        assert!(mog_house_is_home(Some(235), Some(1)));
        assert!(mog_house_is_home(Some(241), Some(2)));
        assert!(!mog_house_is_home(Some(235), Some(0)));
        assert!(!mog_house_is_home(Some(245), Some(0)), "Jeuno");
        assert!(!mog_house_is_home(Some(231), None));
        assert!(!mog_house_is_home(None, Some(0)));
    }

    #[test]
    fn the_protocol_hash_covers_every_source_file() {
        fn walk(root: &std::path::Path, dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(root, &path, found);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let name = path.strip_prefix(root).unwrap().to_str().unwrap();
                    found.push(name.replace('\\', "/"));
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        walk(&root, &root, &mut found);
        found.sort();
        let listed: Vec<&str> = SOURCES.iter().map(|(name, _)| *name).collect();
        assert_eq!(listed, found, "add the new file to SOURCES");
    }

    #[test]
    fn current_protocol_preserves_transport_and_voyage_fields() {
        const STAMP: u32 = 0x1200_3400;
        let mut snapshot = sample_snapshot();
        snapshot.voyage = Some(Voyage {
            start: STAMP,
            duration: 897,
            reverse: true,
            route: 2,
        });
        snapshot.entities[0].look = Some(EntityLook::Transport {
            size: 4,
            model_id: Some(14),
            animation_start: Some(STAMP),
            travel_secs: None,
        });
        let bytes = postcard::to_allocvec(&snapshot).unwrap();
        let decoded: SceneSnapshot = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(decoded.voyage, snapshot.voyage);
        assert_eq!(decoded.entities[0].look, snapshot.entities[0].look);
        let mut legacy = serde_json::to_value(&snapshot).unwrap();
        legacy.as_object_mut().unwrap().remove("voyage");
        assert_eq!(
            serde_json::from_value::<SceneSnapshot>(legacy)
                .unwrap()
                .voyage,
            None
        );
        let old_look: EntityLook =
            serde_json::from_value(serde_json::json!({"kind": "transport", "size": 4})).unwrap();
        assert_eq!(
            old_look,
            EntityLook::Transport {
                size: 4,
                model_id: None,
                animation_start: None,
                travel_secs: None,
            }
        );
    }

    #[test]
    fn overhead_name_flags_do_not_change_legacy_visibility_or_pc_policy() {
        let mut entity = sample_snapshot().entities.remove(0);
        entity.kind = EntityKind::Npc;
        for (flags, hidden) in [
            (None, false),
            (Some(0), false),
            (Some(8), true),
            (Some(32), true),
            (Some(112), true),
        ] {
            entity.name_vis = flags;
            entity.char_flags.play_online = false;
            assert_eq!(entity.overhead_name_hidden(), hidden, "{flags:?}");
            assert_eq!(entity.name_hidden(), flags.is_some_and(|v| v & 8 != 0));
            entity.char_flags.play_online = true;
            assert!(!entity.overhead_name_hidden());
        }
        entity.kind = EntityKind::Pc;
        for flags in [0, 8, 32, 112] {
            entity.name_vis = Some(flags);
            assert_eq!(entity.overhead_name_hidden(), entity.name_hidden());
        }
    }

    #[test]
    fn target_gauges_distinguish_npc_force_visible_from_pc_online_status() {
        let mut entity = sample_snapshot().entities.remove(0);
        for kind in [
            EntityKind::Npc,
            EntityKind::Mob,
            EntityKind::Pet,
            EntityKind::Other,
        ] {
            entity.kind = kind;
            for (flags, force_visible, hidden) in [
                (None, false, false),
                (Some(0x08), false, false),
                (Some(0x10), false, false),
                (Some(0x20), false, true),
                (Some(0x70), false, true),
                (Some(0), true, true),
                (Some(0x20), true, true),
            ] {
                entity.name_vis = flags;
                entity.char_flags.play_online = force_visible;
                assert_eq!(entity.target_hp_hidden_by_flags(), hidden);
                if force_visible {
                    assert!(!entity.overhead_name_hidden());
                }
            }
        }
        entity.kind = EntityKind::Pc;
        assert!(!entity.target_hp_hidden_by_flags());
    }

    #[test]
    fn a_legacy_json_entity_keeps_its_ground_shadow() {
        let mut json = serde_json::to_value(CharFlags {
            no_ground_shadow: true,
            ..CharFlags::default()
        })
        .unwrap();
        json.as_object_mut().unwrap().remove("no_ground_shadow");
        let legacy: CharFlags = serde_json::from_value(json).unwrap();
        assert!(!legacy.no_ground_shadow);
    }

    #[test]
    fn legacy_json_entity_without_position_update_has_no_authored_timing() {
        let mut value = serde_json::to_value(&sample_snapshot().entities[0]).unwrap();
        value.as_object_mut().unwrap().remove("position_update");
        assert_eq!(
            serde_json::from_value::<Entity>(value)
                .unwrap()
                .position_update,
            None
        );
    }

    #[test]
    fn frame_snapshot_postcard_roundtrip() {
        let frame = Frame::Snapshot(Box::new(sample_snapshot()));
        let bytes = postcard::to_allocvec(&frame).expect("encode");
        let back: Frame = postcard::from_bytes(&bytes).expect("decode");
        match back {
            Frame::Snapshot(s) => {
                assert_eq!(s.stage, Stage::InZone);
                assert_eq!(s.char_name.as_deref(), Some("Sylvie"));
                assert_eq!(s.entities.len(), 1);
                assert_eq!(s.entities[0].id, 0x1701234);
                assert_eq!(
                    s.entities[0].position_update,
                    Some(PositionUpdate {
                        counter: 0,
                        previous_counter: Some(8190),
                        revision: 2,
                        keeps_server_height: false,
                    })
                );
                assert_eq!(s.chat[0].text, "hi");

                match s.current_goal {
                    Some(ReactorGoal::Engaged {
                        target_id,
                        attack_issued,
                    }) => {
                        assert_eq!(target_id, 0x99);
                        assert!(attack_issued);
                    }
                    other => panic!("goal: {other:?}"),
                }
                let rc = s.last_reconnect.expect("last_reconnect");
                assert_eq!(rc.downtime_ms, 1234);
                assert_eq!(s.producer_monotonic_ms, 1_500);
                assert_eq!(
                    s.myroom,
                    Some(MyRoom {
                        model: 257,
                        sub_map: 0
                    })
                );
                assert_eq!(s.auction, sample_auction());
            }
            other => panic!("wrong variant: {other:?}"),
        }
    }

    #[test]
    fn snapshot_extensions_survive_the_postcard_relay() {
        let mut snapshot = sample_snapshot();
        snapshot.zone_generation = 128;
        snapshot.entities[0].char_flags.untargetable = true;
        snapshot.entities[0].char_flags.no_ground_shadow = true;
        snapshot.entities[0].char_flags.graph_size = 3;
        snapshot.entities[0].char_flags.npc_motion = true;
        snapshot.entities[0].name_vis = Some(0x08);
        snapshot.death_menu_offer = Some(DeathMenuOffer::Tractor);
        let own_pet = snapshot.own_pet.clone();
        assert!(own_pet.is_some());
        let bytes = postcard::to_allocvec(&Frame::Snapshot(Box::new(snapshot))).unwrap();
        let Frame::Snapshot(decoded) = postcard::from_bytes(&bytes).unwrap() else {
            panic!("expected snapshot");
        };
        assert_eq!(decoded.zone_generation, 128);
        assert!(decoded.entities[0].char_flags.untargetable);
        assert!(decoded.entities[0].char_flags.no_ground_shadow);
        assert_eq!(decoded.entities[0].char_flags.graph_size, 3);
        assert!(decoded.entities[0].char_flags.npc_motion);
        assert_eq!(decoded.entities[0].name_vis, Some(0x08));
        assert_eq!(decoded.chat[0].text, "hi");
        assert_eq!(decoded.death_menu_offer, Some(DeathMenuOffer::Tractor));
        assert_eq!(decoded.own_pet, own_pet);
    }

    #[test]
    fn frame_event_postcard_roundtrip() {
        let frame = Frame::Event(ViewerEvent::TellReceived {
            from: "Friend".into(),
            text: "@cure".into(),
        });
        let bytes = postcard::to_allocvec(&frame).expect("encode");
        let back: Frame = postcard::from_bytes(&bytes).expect("decode");
        match back {
            Frame::Event(ViewerEvent::TellReceived { from, text }) => {
                assert_eq!(from, "Friend");
                assert_eq!(text, "@cure");
            }
            other => panic!("wrong variant: {other:?}"),
        }
    }

    #[test]
    fn client_frame_command_postcard_roundtrip() {
        let cf = ClientFrame::Command(ViewerCommand::Follow {
            target_id: 0x42,
            distance: 3.0,
        });
        let bytes = postcard::to_allocvec(&cf).expect("encode");
        let back: ClientFrame = postcard::from_bytes(&bytes).expect("decode");
        match back {
            ClientFrame::Command(ViewerCommand::Follow {
                target_id,
                distance,
            }) => {
                assert_eq!(target_id, 0x42);
                assert!((distance - 3.0).abs() < f32::EPSILON);
            }
            other => panic!("wrong variant: {other:?}"),
        }
    }

    #[test]
    fn viewer_command_action_surface_postcard_roundtrip() {
        let cmds = vec![
            ViewerCommand::Cast {
                spell_id: 0x101,
                target_id: 0xCAFE,
                target_index: 7,
                pos_x: 1.5,
                pos_y: 0.0,
                pos_z: -2.5,
            },
            ViewerCommand::Weaponskill {
                skill_id: 0xBEEF,
                target_id: 0xCAFE,
                target_index: 7,
            },
            ViewerCommand::JobAbility {
                ability_id: 0xABCD,
                target_id: 0,
                target_index: 0,
            },
            ViewerCommand::UseItem {
                container: 0,
                slot: 4,
                item_no: 4112,
                target_id: 0,
                target_index: 0,
            },
            ViewerCommand::BankWhenFull {
                threshold: 60,
                mog_house_zoneline: 0xDEAD_BEEF,
            },
        ];
        for c in cmds {
            let bytes = postcard::to_allocvec(&c).expect("encode");
            let back: ViewerCommand = postcard::from_bytes(&bytes).expect("decode");

            assert_eq!(format!("{c:?}"), format!("{back:?}"));
        }
    }

    #[test]
    fn frame_hello_json_debuggable() {
        let f = Frame::Hello {
            protocol_version: PROTOCOL_VERSION,
        };
        let s = serde_json::to_string(&f).unwrap();

        assert!(s.contains("\"Hello\""), "shape: {s}");
        let back: Frame = serde_json::from_str(&s).unwrap();
        match back {
            Frame::Hello { protocol_version } => {
                assert_eq!(protocol_version, PROTOCOL_VERSION)
            }
            other => panic!("wrong variant: {other:?}"),
        }
    }

    #[test]
    fn from_lsb_known_ids_map_in_order() {
        use Weather::*;
        let expected = [
            None,
            Sunshine,
            Clouds,
            Fog,
            HotSpell,
            HeatWave,
            Rain,
            Squall,
            DustStorm,
            SandStorm,
            Wind,
            Gales,
            Snow,
            Blizzards,
            Thunder,
            Thunderstorms,
            Auroras,
            StellarGlare,
            Gloom,
            Darkness,
        ];
        for (n, &w) in expected.iter().enumerate() {
            assert_eq!(Weather::from_lsb(n as u16), w, "id {n}");
        }
    }

    /// The Weather enum's unknown 20-39 ids must not wrap onto real weathers.
    /// vendor/server/data/enums/weather.yaml
    #[test]
    fn to_lsb_inverts_from_lsb() {
        for n in 0..20 {
            assert_eq!(Weather::from_lsb(n).to_lsb(), n);
        }
    }

    #[test]
    fn from_lsb_unknown_ids_are_none() {
        assert_eq!(Weather::from_lsb(20), Weather::None);
        assert_eq!(Weather::from_lsb(26), Weather::None);
        assert_eq!(Weather::from_lsb(39), Weather::None);
    }

    /// Postcard frames are not self-describing, so a cue that works over the
    /// in-process bridge has to survive the relay's encode/decode too.
    #[test]
    fn a_cutscene_cue_survives_the_postcard_relay() {
        let cues = [
            CutsceneCue::Scheduler {
                dat_id: 30904,
                actor: CutsceneActor::LocalPlayer,
                partner: CutsceneActor::Entity {
                    server_id: 0x010E_602F,
                },
                tag: *b"fdi0",
                duration: 0,
            },
            CutsceneCue::CameraLock { lock: true },
            CutsceneCue::CameraOffset {
                x_milli: 4000,
                y_milli: -1200,
                z_milli: 0,
            },
            CutsceneCue::PlayerControl { locked: true },
            CutsceneCue::ActorHide {
                target: CutsceneActor::Entity {
                    server_id: 0x010E_6032,
                },
                hide: true,
            },
            CutsceneCue::Transpar {
                target: CutsceneActor::Entity {
                    server_id: 0x010E_6032,
                },
                end_alpha: 0,
                duration_frames: 60,
            },
            CutsceneCue::Mount {
                target: CutsceneActor::LocalPlayer,
                status_event: 85,
                mount_id: Some(4),
            },
            CutsceneCue::ActorMotion {
                actor: CutsceneActor::Entity { server_id: 1 },
                partner: CutsceneActor::LocalPlayer,
                key: *b"kue0",
            },
            CutsceneCue::EntityName {
                actor: CutsceneActor::Entity {
                    server_id: 0x010E_602F,
                },
                name: *b"Sajj'aka\0\0\0\0\0\0\0\0",
            },
        ];
        for cue in cues {
            let bytes =
                postcard::to_stdvec(&Frame::Event(ViewerEvent::Cutscene { cue })).expect("encode");
            let back: Frame = postcard::from_bytes(&bytes).expect("decode");
            let Frame::Event(ViewerEvent::Cutscene { cue: back }) = back else {
                panic!("frame kind changed across postcard: {back:?}");
            };
            assert_eq!(back, cue);
        }
    }

    /// SceneSnapshot is an EXTENSION SURFACE: the relay publishes it to
    /// external consumers (kuluu-mcp, the wasm viewer, future addons), so it
    /// evolves additive-only. This pin makes any field rename/removal (a
    /// breaking change for consumers) and any addition (fine, but must be
    /// deliberate) fail here first, so the diff shows the contract change.
    #[test]
    fn snapshot_top_level_fields_are_pinned() {
        let v = serde_json::to_value(SceneSnapshot::default()).unwrap();
        let mut got: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        got.sort();
        let mut want: Vec<&str> = vec![
            "stage",
            "char_name",
            "zone_id",
            "self_pos",
            "self_drawn_pos",
            "entities",
            "party",
            "zone_generation",
            "chat",
            "chat_base_seq",
            "chat_filter_words",
            "config_word",
            "party_languages",
            "own_search_comment",
            "own_bazaar_message",
            "diagnostics",
            "net_stats",
            "current_goal",
            "last_reconnect",
            "producer_monotonic_ms",
            "progression",
            "self_char_id",
            "self_pet_targid",
            "own_pet",
            "entity_masters",
            "geo_indi_auras",
            "dialog",
            "shop",
            "delivery_box",
            "treasure_pool",
            "status_icons",
            "status_icon_expiries",
            "ability_recasts",
            "logout_countdown",
            "death_homepoint_secs",
            "weather",
            "event_ko_deferred",
            "weather_transition_minutes",
            "equipped",
            "equipped_refs",
            "spells_known",
            "job_abilities_known",
            "weaponskills_known",
            "pet_abilities_known",
            "key_items",
            "key_items_seen",
            "job_levels",
            "main_job",
            "equip_lock_slots",
            "skill_base",
            "currencies_1",
            "currencies_2",
            "party_member_list",
            "party_requests",
            "party_quartermaster",
            "linkshell_roster",
            "player_search",
            "player_comment",
            "containers",
            "stats",
            "bazaar",
            "auction",
            "play_time_s",
            "play_time_synced_unix",
            "blacklist",
            "blacklist_reply",
            "concierge_listing",
            "objective",
            "self_fishing",
            "self_server_status",
            "self_frozen",
            "self_hide_flag",
            "control_lock",
            "self_mount",
            "self_casting",
            "myroom",
            "event_scene_zone",
            "area_zone",
            "event_scene_sub_area",
            "event_actor_scales",
            "event_wind",
            "event_weather",
            "event_actor_flags",
            "fish_ranking",
            "mh_2f_unlocked",
            "mh_guest",
            "mh_open",
            "sub_area",
            "voyage",
            "emote_jobs",
            "emote_chairs",
            "check",
            "check_message",
            "widescan",
            "death_menu_offer",
            "party_invite",
            "party_invite_alliance",
            "player_trade",
            "inventory_initial_load_complete",
            "storage_access",
            "self_vitals_ready",
            "spells_known_received",
            "chocobet",
            "command_data_received",
            "job_traits_known",
            "received_self_server_status",
            "mounts_known",
            "received_self_login_form",
            "received_clistatus_main_job",
            "received_self_status_effects",
            "spell_recasts",
            "received_clistatus_jobs",
            "ability_recasts_received",
            "self_chat_sources",
            "held_linkshell_items",
            "self_blue_magic_sources",
            "self_automaton",
            "self_chocobo_index",
            "self_charmed",
            "received_miscdata_job_operands",
            "conquest_world",
            "conquest_points",
            "campaign",
            "colonization",
            "furnishings",
            "item_augments",
            "item_augment_headers",
            "item_escutcheons",
            "item_help_lines",
            "synthesis_result",
            "zones_visited",
            "roe_active_log",
            "roe_active_log_arrivals",
            "roe",
            "quest_log",
            "mission_log",
            "unity_info",
            "map_marker_masks",
            "mastery_rank",
            "mentor_rank",
            "can_thumbs_up_mentor",
            "job_mastery_flags",
            "job_mastery_levels",
            "party_status_effects",
            "maze_unlocks",
            "maze_tabulae",
            "self_conflict",
            "self_monster",
            "monster_roster",
            "room_login",
            "ballista_gauges",
            "mog_house_music",
            "arrival_entities_awaited",
            "ability_charge_adjustments",
            "weather_requests",
            "model_radii",
            "item_signatures",
            "event_text_roll",
            "moogle_menu_held",
        ];
        want.sort();
        assert_eq!(got, want, "SceneSnapshot fields changed: additive-only, update this pin deliberately and rebuild relay consumers together");
    }

    #[test]
    fn equipped_references_survive_codecs_and_missing_json_defaults() {
        let mut snapshot = SceneSnapshot::default();
        snapshot.equipped[0] = Some(16534);
        snapshot.equipped[1] = Some(16534);
        snapshot.equipped_refs[0] = Some(EquippedRef {
            container: 0,
            container_index: 5,
        });
        snapshot.equipped_refs[1] = Some(EquippedRef {
            container: 8,
            container_index: 1,
        });
        let bytes = postcard::to_allocvec(&Frame::Snapshot(Box::new(snapshot.clone()))).unwrap();
        let Frame::Snapshot(decoded) = postcard::from_bytes::<Frame>(&bytes).unwrap() else {
            panic!("expected snapshot");
        };
        assert_eq!(decoded.equipped_refs, snapshot.equipped_refs);
        assert_eq!(decoded.equipped, snapshot.equipped);
        let mut json = serde_json::to_value(&snapshot).unwrap();
        let decoded: SceneSnapshot = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(decoded.equipped_refs, snapshot.equipped_refs);
        json.as_object_mut().unwrap().remove("equipped_refs");
        let legacy: SceneSnapshot = serde_json::from_value(json).unwrap();
        assert_eq!(legacy.equipped_refs, [None; 16]);
        assert_eq!(legacy.equipped, snapshot.equipped);
    }

    #[test]
    fn inventory_initial_completion_survives_codecs_and_defaults_for_legacy_json() {
        let snapshot = SceneSnapshot {
            inventory_initial_load_complete: true,
            containers: vec![ContainerView {
                id: 1,
                capacity: 0,
                items: Vec::new(),
            }],
            ..SceneSnapshot::default()
        };
        let bytes = postcard::to_allocvec(&snapshot).unwrap();
        let decoded: SceneSnapshot = postcard::from_bytes(&bytes).unwrap();
        assert!(decoded.inventory_initial_load_complete);
        assert_eq!(decoded.containers, snapshot.containers);
        let mut json = serde_json::to_value(&snapshot).unwrap();
        let decoded: SceneSnapshot = serde_json::from_value(json.clone()).unwrap();
        assert!(decoded.inventory_initial_load_complete);
        json.as_object_mut()
            .unwrap()
            .remove("inventory_initial_load_complete");
        let legacy: SceneSnapshot = serde_json::from_value(json).unwrap();
        assert!(!legacy.inventory_initial_load_complete);
        assert_eq!(legacy.containers, snapshot.containers);
    }

    #[test]
    fn storage_access_distinguishes_unknown_and_known_false_across_codecs() {
        let facts = StorageAccessFacts {
            legacy_display_capacities: vec![0, 0, 0, 0, 30, 29],
            satchel_selectable: true,
            locker_access: false,
        };
        let snapshot = SceneSnapshot {
            storage_access: Some(facts.clone()),
            ..SceneSnapshot::default()
        };
        let bytes = postcard::to_allocvec(&snapshot).unwrap();
        let decoded: SceneSnapshot = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(decoded.storage_access, Some(facts.clone()));
        let mut json = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(
            serde_json::from_value::<SceneSnapshot>(json.clone())
                .unwrap()
                .storage_access,
            Some(facts)
        );
        json.as_object_mut().unwrap().remove("storage_access");
        assert!(serde_json::from_value::<SceneSnapshot>(json)
            .unwrap()
            .storage_access
            .is_none());
        assert!(SceneSnapshot::default().storage_access.is_none());
    }

    #[test]
    fn self_vitals_readiness_survives_current_codecs_and_defaults_false_in_legacy_json() {
        let snapshot = SceneSnapshot {
            self_vitals_ready: true,
            ..SceneSnapshot::default()
        };
        let bytes = postcard::to_allocvec(&snapshot).unwrap();
        assert!(
            postcard::from_bytes::<SceneSnapshot>(&bytes)
                .unwrap()
                .self_vitals_ready
        );
        let mut json = serde_json::to_value(&snapshot).unwrap();
        assert!(
            serde_json::from_value::<SceneSnapshot>(json.clone())
                .unwrap()
                .self_vitals_ready
        );
        json.as_object_mut().unwrap().remove("self_vitals_ready");
        assert!(
            !serde_json::from_value::<SceneSnapshot>(json)
                .unwrap()
                .self_vitals_ready
        );
        assert!(!SceneSnapshot::default().self_vitals_ready);
    }

    #[test]
    fn learned_receipts_preserve_unknown_empty_and_membership_in_current_codecs() {
        for traits in [None, Some(vec![]), Some(vec![7, 255])] {
            let snapshot = SceneSnapshot {
                spells_known_received: true,
                command_data_received: traits.is_some(),
                job_traits_known: traits.clone(),
                spells_known: vec![1],
                weaponskills_known: vec![32],
                job_abilities_known: vec![16],
                pet_abilities_known: vec![3],
                ..Default::default()
            };
            let bytes = postcard::to_allocvec(&snapshot).unwrap();
            let binary: SceneSnapshot = postcard::from_bytes(&bytes).unwrap();
            assert!(binary.spells_known_received);
            assert_eq!(binary.command_data_received, traits.is_some());
            assert_eq!(binary.job_traits_known, traits);
            let mut json = serde_json::to_value(&snapshot).unwrap();
            let current: SceneSnapshot = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(current.job_traits_known, traits);
            for key in [
                "spells_known_received",
                "command_data_received",
                "job_traits_known",
            ] {
                json.as_object_mut().unwrap().remove(key);
            }
            let old_json: SceneSnapshot = serde_json::from_value(json).unwrap();
            assert!(!old_json.spells_known_received && !old_json.command_data_received);
            assert_eq!(old_json.job_traits_known, None);
            assert_eq!(old_json.spells_known, [1]);
            assert_eq!(old_json.weaponskills_known, [32]);
        }
        let bytes = postcard::to_allocvec(&SceneSnapshot::default()).unwrap();
        assert_eq!(&bytes[bytes.len() - 7..], &[0, 0, 0, 0, 0, 0, 0]);
        assert!(postcard::from_bytes::<SceneSnapshot>(&bytes[..bytes.len() - 7]).is_err());
    }

    const SNAPSHOT_DEFAULT_POSTCARD_HEX: &str = "000000000000000000000000000000001919000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";

    #[test]
    fn escutcheon_instances_survive_postcard_and_default_empty_in_legacy_json() {
        let mut snapshot = sample_snapshot();
        snapshot.item_escutcheons.push(ItemEscutcheon {
            container: 0,
            slot: 5,
            item: 26423,
            progress: EscutcheonProgress {
                hundredths: 8333,
                penalty: 5,
                objective: 2,
            },
        });
        let bytes = postcard::to_allocvec(&snapshot).unwrap();
        let decoded: SceneSnapshot = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(decoded.item_escutcheons, snapshot.item_escutcheons);

        let mut legacy = serde_json::to_value(&snapshot).unwrap();
        legacy.as_object_mut().unwrap().remove("item_escutcheons");
        let decoded: SceneSnapshot = serde_json::from_value(legacy).unwrap();
        assert!(decoded.item_escutcheons.is_empty());
    }

    #[test]
    fn conquest_receipts_roundtrip_and_legacy_json_is_unknown() {
        let mut snapshot = SceneSnapshot::default();
        let mut controls = [ConquestControl::Neutral; 19];
        controls[2] = ConquestControl::Unknown(7);
        snapshot.conquest_world = Some(ConquestWorld {
            besieged: None,
            ranks: [1, 2, 3],
            controls,
            influence: [0x40; 19],
            current_shares: [60, 30, 10, 0],
            tally_days: 146,
            receipt: 4,
        });
        snapshot.conquest_points = Some(ConquestPoints {
            value: 0,
            receipt: 4,
        });
        let bytes = postcard::to_allocvec(&snapshot).unwrap();
        let restored: SceneSnapshot = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(restored.conquest_world, snapshot.conquest_world);
        assert_eq!(restored.conquest_points, snapshot.conquest_points);
        let mut json = serde_json::to_value(&snapshot).unwrap();
        json.as_object_mut().unwrap().remove("conquest_world");
        let legacy: SceneSnapshot = serde_json::from_value(json).unwrap();
        assert!(legacy.conquest_world.is_none());
        assert_eq!(legacy.conquest_points, snapshot.conquest_points);
    }

    #[test]
    fn play_time_sentence_uses_singular_units() {
        assert_eq!(
            play_time_sentence(2 * 86_400 + 3_600 + 59 * 60 + 46),
            "Total time played is: 2 days, 1 hour, 59 minutes and 46 seconds."
        );
        assert_eq!(
            play_time_sentence(1),
            "Total time played is: 0 hours, 0 minutes and 1 second."
        );
        assert_eq!(
            play_time_sentence(3 * 3_600 + 23 * 60 + 10),
            "Total time played is: 3 hours, 23 minutes and 10 seconds."
        );
        assert_eq!(
            play_time_sentence(86_400 + 60 + 2),
            "Total time played is: 1 day, 0 hours, 1 minute and 2 seconds."
        );
        assert_eq!(
            play_time_sentence(0),
            "Total time played is: 0 hours, 0 minutes and 0 seconds."
        );
    }

    /// Postcard is positional, not self-describing: field ORDER and TYPES are
    /// the wire format. Any reorder/retype (and any append) changes these
    /// bytes; consumers built from the same commit stay in sync, but the
    /// change must be deliberate.
    #[test]
    fn snapshot_default_postcard_bytes_are_pinned() {
        let bytes = postcard::to_allocvec(&SceneSnapshot::default()).unwrap();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex, SNAPSHOT_DEFAULT_POSTCARD_HEX,
            "SceneSnapshot postcard encoding changed: update the pin deliberately and rebuild relay consumers together"
        );
    }

    /// A negative message position is a percent of the frame, so the wire
    /// carries it signed (postcard zigzag varints).
    #[test]
    fn a_negative_dialog_placement_has_a_signed_wire_form() {
        let placement = DialogPlacement { x: -50, y: -85 };
        let bytes = postcard::to_allocvec(&placement).unwrap();
        assert_eq!(bytes, [0x63, 0xA9, 0x01]);
        let back: DialogPlacement = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(back, placement);
    }

    /// The authored base plays at unity; halves of it walk in half-speed slow
    /// motion, and a faster base scales up. No kind or threshold anywhere: the
    /// byte is the whole input.
    #[test]
    fn anim_rate_scales_with_speed_base() {
        assert!(
            (speed::anim_rate_scale(50) - 1.0).abs() < 1e-6,
            "authored base plays at unity"
        );
        assert!((speed::anim_rate_scale(25) - 0.5).abs() < 1e-6);
        assert!(speed::anim_rate_scale(75) > speed::anim_rate_scale(50));
        assert!(
            speed::anim_rate_scale(1) > 0.0 && speed::anim_rate_scale(0) == 1.0,
            "a nonzero base keeps a positive scale"
        );
    }
    #[test]
    fn genuine_status_receipt_json_defaults_and_current_binary_round_trip() {
        for receipt in [None, Some(0), Some(1)] {
            let snapshot = SceneSnapshot {
                received_self_server_status: receipt,
                ..Default::default()
            };
            let bytes = postcard::to_allocvec(&snapshot).unwrap();
            let decoded: SceneSnapshot = postcard::from_bytes(&bytes).unwrap();
            assert_eq!(decoded.received_self_server_status, receipt);
            let mut json = serde_json::to_value(&snapshot).unwrap();
            let current: SceneSnapshot = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(current.received_self_server_status, receipt);
            json.as_object_mut()
                .unwrap()
                .remove("received_self_server_status");
            let legacy: SceneSnapshot = serde_json::from_value(json).unwrap();
            assert_eq!(legacy.received_self_server_status, None);
        }
        let bytes = postcard::to_allocvec(&SceneSnapshot::default()).unwrap();
        assert_eq!(bytes.last(), Some(&0));
        assert!(postcard::from_bytes::<SceneSnapshot>(&bytes[..bytes.len() - 1]).is_err());
    }

    #[test]
    fn mount_catalog_json_defaults_unknown_and_current_postcard_preserves_empty() {
        for mounts in [None, Some(vec![]), Some(vec![0, 7, 63])] {
            let snapshot = SceneSnapshot {
                mounts_known: mounts.clone(),
                ..Default::default()
            };
            let bytes = postcard::to_allocvec(&snapshot).unwrap();
            let decoded: SceneSnapshot = postcard::from_bytes(&bytes).unwrap();
            assert_eq!(decoded.mounts_known, mounts);
            let mut json = serde_json::to_value(&snapshot).unwrap();
            let decoded: SceneSnapshot = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(decoded.mounts_known, mounts);
            json.as_object_mut().unwrap().remove("mounts_known");
            let legacy: SceneSnapshot = serde_json::from_value(json).unwrap();
            assert_eq!(legacy.mounts_known, None);
        }
        let bytes = postcard::to_allocvec(&SceneSnapshot::default()).unwrap();
        assert_eq!(bytes.last(), Some(&0));
        assert!(postcard::from_bytes::<SceneSnapshot>(&bytes[..bytes.len() - 1]).is_err());
    }

    #[test]
    fn a_monipulator_is_told_by_the_login_word_or_the_main_job() {
        let at = |form, job, clistatus| {
            SceneSnapshot {
                received_self_login_form: form,
                main_job: job,
                received_clistatus_main_job: clistatus,
                ..Default::default()
            }
            .is_monipulator()
        };
        assert!(!at(None, 0, None));
        assert!(!at(Some(0), 1, Some(1)));
        assert!(at(Some(31), 1, None));
        assert!(at(Some(0), MONSTROSITY_JOB, None));
        assert!(at(None, 0, Some(MONSTROSITY_JOB)));
        assert!(at(None, MONSTROSITY_JOB, None));
        assert!(!at(Some(0), 1, None));
        assert!(at(Some(31), 1, Some(1)));
    }

    #[test]
    fn independent_magic_mode_receipts_round_trip_and_legacy_json_stays_unknown() {
        for (form, job) in [
            (None, None),
            (Some(0), None),
            (None, Some(0)),
            (Some(31), Some(23)),
            (Some(u16::MAX), Some(u8::MAX)),
        ] {
            let snapshot = SceneSnapshot {
                received_self_login_form: form,
                received_clistatus_main_job: job,
                ..Default::default()
            };
            let bytes = postcard::to_allocvec(&snapshot).unwrap();
            let decoded: SceneSnapshot = postcard::from_bytes(&bytes).unwrap();
            assert_eq!(
                (
                    decoded.received_self_login_form,
                    decoded.received_clistatus_main_job
                ),
                (form, job)
            );
            let mut json = serde_json::to_value(&snapshot).unwrap();
            let decoded: SceneSnapshot = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(
                (
                    decoded.received_self_login_form,
                    decoded.received_clistatus_main_job
                ),
                (form, job)
            );
            json.as_object_mut()
                .unwrap()
                .remove("received_self_login_form");
            json.as_object_mut()
                .unwrap()
                .remove("received_clistatus_main_job");
            let legacy: SceneSnapshot = serde_json::from_value(json).unwrap();
            assert_eq!(
                (
                    legacy.received_self_login_form,
                    legacy.received_clistatus_main_job
                ),
                (None, None)
            );
        }
        let bytes = postcard::to_allocvec(&SceneSnapshot::default()).unwrap();
        assert_eq!(&bytes[bytes.len() - 2..], &[0, 0]);
        assert!(postcard::from_bytes::<SceneSnapshot>(&bytes[..bytes.len() - 2]).is_err());
    }
    #[test]
    fn genuine_self_effect_receipt_roundtrips_slots_and_legacy_json_stays_unknown() {
        let mut effects = [None; 32];
        effects[0] = Some(0);
        effects[4] = Some(511);
        effects[5] = Some(511);
        effects[31] = Some(1023);
        for receipt in [None, Some([None; 32]), Some(effects)] {
            let snapshot = SceneSnapshot {
                received_self_status_effects: receipt,
                status_icons: vec![47],
                ..Default::default()
            };
            let bytes = postcard::to_allocvec(&snapshot).unwrap();
            let decoded: SceneSnapshot = postcard::from_bytes(&bytes).unwrap();
            assert_eq!(decoded.received_self_status_effects, receipt);
            let mut json = serde_json::to_value(&snapshot).unwrap();
            let decoded: SceneSnapshot = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(decoded.received_self_status_effects, receipt);
            json.as_object_mut()
                .unwrap()
                .remove("received_self_status_effects");
            let legacy: SceneSnapshot = serde_json::from_value(json).unwrap();
            assert_eq!(legacy.received_self_status_effects, None);
            assert_eq!(legacy.status_icons, vec![47]);
        }
        let bytes = postcard::to_allocvec(&SceneSnapshot::default()).unwrap();
        assert_eq!(bytes.last(), Some(&0));
        assert!(postcard::from_bytes::<SceneSnapshot>(&bytes[..bytes.len() - 1]).is_err());
    }
    #[test]
    fn spell_recast_sparse_defaults_and_received_zero_remain_distinct_in_codecs() {
        let projection = SpellRecastSnapshot {
            actor_id: 7,
            zone_id: 100,
            epoch: 1,
            revision: 2,
            source: SpellRecastSource::QualifiedOriginalCatalog,
            entries: vec![
                SpellRecastEntry {
                    spell_id: 1,
                    state: SpellRecastState::Received {
                        next_seconds: 0,
                        basis: SpellRecastBasis::MetadataFallback,
                    },
                },
                SpellRecastEntry {
                    spell_id: 2,
                    state: SpellRecastState::Unavailable(SpellRecastUnavailable::MissingEffects),
                },
            ],
        };
        assert_eq!(projection.state(1).next_seconds(), Some(0));
        assert_eq!(projection.state(3), SpellRecastState::LocalResetZero);
        assert_eq!(projection.state(2).next_seconds(), None);
        for id in [0, 1024] {
            assert_eq!(projection.state(id).next_seconds(), None);
        }
        let mut missing = projection.clone();
        missing.source = SpellRecastSource::MissingSource;
        assert_eq!(missing.state(3).next_seconds(), None);
        let snapshot = SceneSnapshot {
            spell_recasts: Some(projection),
            ..Default::default()
        };
        let bytes = postcard::to_allocvec(&snapshot).unwrap();
        assert_eq!(
            postcard::from_bytes::<SceneSnapshot>(&bytes)
                .unwrap()
                .spell_recasts,
            snapshot.spell_recasts
        );
        let mut json = serde_json::to_value(&snapshot).unwrap();
        assert_eq!(
            serde_json::from_value::<SceneSnapshot>(json.clone())
                .unwrap()
                .spell_recasts,
            snapshot.spell_recasts
        );
        json.as_object_mut().unwrap().remove("spell_recasts");
        assert!(serde_json::from_value::<SceneSnapshot>(json)
            .unwrap()
            .spell_recasts
            .is_none());
        let bytes = postcard::to_allocvec(&SceneSnapshot::default()).unwrap();
        assert!(postcard::from_bytes::<SceneSnapshot>(&bytes[..bytes.len() - 1]).is_err());
    }
    #[test]
    fn admission_receipts_preserve_zero_widths_and_unknown_legacy_json() {
        let context = CliStatusJobContext {
            main_job: 255,
            main_level: 0,
            sub_job: 23,
            sub_level: 254,
        };
        for present in [false, true] {
            let snapshot = SceneSnapshot {
                received_clistatus_main_job: Some(3),
                received_clistatus_jobs: present.then_some(context),
                ability_recasts_received: present,
                received_miscdata_job_operands: present.then_some([65535; 24]),
                ..Default::default()
            };
            let bytes = postcard::to_allocvec(&snapshot).unwrap();
            let decoded: SceneSnapshot = postcard::from_bytes(&bytes).unwrap();
            assert_eq!(
                decoded.received_clistatus_jobs,
                snapshot.received_clistatus_jobs
            );
            assert_eq!(decoded.ability_recasts_received, present);
            assert_eq!(
                decoded.received_miscdata_job_operands,
                snapshot.received_miscdata_job_operands
            );
            let mut json = serde_json::to_value(&snapshot).unwrap();
            let decoded: SceneSnapshot = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(
                decoded.received_clistatus_jobs,
                snapshot.received_clistatus_jobs
            );
            assert_eq!(decoded.ability_recasts_received, present);
            assert_eq!(
                decoded.received_miscdata_job_operands,
                snapshot.received_miscdata_job_operands
            );
            for key in [
                "received_clistatus_jobs",
                "ability_recasts_received",
                "received_miscdata_job_operands",
                "conquest_world",
                "conquest_points",
            ] {
                json.as_object_mut().unwrap().remove(key);
            }
            let legacy: SceneSnapshot = serde_json::from_value(json).unwrap();
            assert_eq!(legacy.received_clistatus_main_job, Some(3));
            assert_eq!(legacy.received_clistatus_jobs, None);
            assert!(!legacy.ability_recasts_received);
            assert_eq!(legacy.received_miscdata_job_operands, None);
        }
        let zeros = SceneSnapshot {
            received_clistatus_jobs: Some(CliStatusJobContext {
                main_job: 0,
                main_level: 0,
                sub_job: 0,
                sub_level: 0,
            }),
            received_miscdata_job_operands: Some([0; 24]),
            ability_recasts_received: true,
            ..Default::default()
        };
        let decoded: SceneSnapshot =
            postcard::from_bytes(&postcard::to_allocvec(&zeros).unwrap()).unwrap();
        assert_eq!(
            decoded.received_clistatus_jobs,
            zeros.received_clistatus_jobs
        );
        assert_eq!(decoded.received_miscdata_job_operands, Some([0; 24]));
        assert!(decoded.ability_recasts_received);
        let bytes = postcard::to_allocvec(&SceneSnapshot::default()).unwrap();
        assert_eq!(&bytes[bytes.len() - 3..], &[0, 0, 0]);
        assert!(postcard::from_bytes::<SceneSnapshot>(&bytes[..bytes.len() - 3]).is_err());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voyage {
    pub start: u32,
    pub duration: u16,
    pub reverse: bool,
    pub route: u8,
}

#[cfg(test)]
mod preparation_receipt_tests {
    use super::*;

    #[test]
    fn an_area_actions_targets_roundtrip_after_every_older_event() {
        let result = ActionTargetResult {
            target_id: 0x0100_4001,
            resolution: 1,
            info: 4,
            hit_distortion: 2,
            value: 131_071,
        };
        let event = ViewerEvent::ActionTargets {
            actor_id: 3,
            targets: vec![ActionTargetResult::default(), result],
        };
        let encoded = postcard::to_allocvec(&event).unwrap();
        let decoded: ViewerEvent = postcard::from_bytes(&encoded).unwrap();
        assert!(matches!(
            decoded,
            ViewerEvent::ActionTargets { actor_id: 3, targets } if targets[1] == result
        ));
        let placed = postcard::to_allocvec(&ViewerEvent::EventActorPlaced {
            id: 1,
            pos: Vec3::default(),
            heading: 0,
        })
        .unwrap();
        assert_eq!(encoded[0], placed[0] + 1);
    }

    #[test]
    fn complete_action_values_roundtrip_in_the_current_binary_wire_format() {
        for value in [None, Some(0_u32), Some(1), Some(131071)] {
            let event = ViewerEvent::ActionStarted {
                actor_id: 3,
                action_id: u32::from_le_bytes(*b"cawh"),
                action_kind: 8,
                target_id: Some(3),
                result: None,
                animation: Some(987),
                outcome: None,
                first_value: value,
                first_resolution: None,
            };
            let encoded = postcard::to_allocvec(&event).unwrap();
            let decoded: ViewerEvent = postcard::from_bytes(&encoded).unwrap();
            assert!(
                matches!(decoded, ViewerEvent::ActionStarted { first_value, animation: Some(987), .. } if first_value == value)
            );
        }
    }
}

/// The Unity Information values: the evaluation fields of s2c 0x061 and the
/// ranking arrays of s2c 0x063 type 7. Each array holds the header word and
/// the words of Unity 1 to 11 as sent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnityInfoValues {
    pub unity_points: Option<u32>,
    pub partial_personal: Option<u16>,
    pub personal: Option<u16>,
    /// Member counts, previous then current period.
    pub members: [Option<[u32; 12]>; 2],
    /// Points, previous then current period.
    pub points: [Option<[u32; 12]>; 2],
}

/// The registration masks of s2c 0x063 type 6, one dword per 32 bits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapMarkerMasks {
    pub words: [u32; 16],
}

impl MapMarkerMasks {
    /// Map marker categories whose registration the server sends, with the
    /// first dword of their region in the mask block and the bits in it.
    const REGIONS: [(u16, usize, u32); 6] = [
        (0, 0, 128),
        (1, 12, 32),
        (2, 4, 128),
        (3, 8, 128),
        (9, 13, 32),
        (10, 14, 32),
    ];

    /// Whether the marker with registration bit `bit` of `category` is
    /// registered. Categories the server never registers (Beginner,
    /// ZoneChange, Atmos, Up, Down, Ethereal Ingress) are always registered;
    /// a bit past its region is not.
    pub fn registered(&self, category: u16, bit: u16) -> bool {
        let Some((_, first, bits)) = Self::REGIONS.iter().find(|(c, ..)| *c == category) else {
            return true;
        };
        let bit = u32::from(bit);
        if bit >= *bits {
            return false;
        }
        self.words[first + (bit / 32) as usize] >> (bit % 32) & 1 == 1
    }
}

/// The balances of s2c 0x063 types 2 and 5. A field stays None until its
/// packet arrives, so an unreceived balance differs from a zero one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressionValues {
    pub merit: Option<MeritValues>,
    /// Indexed by job id; slot 0 is unused.
    pub job_points: Option<JobPointValues>,
    /// The merits of s2c 0x08C in arrival order, one entry per merit id.
    #[serde(default)]
    pub merit_levels: Vec<MeritLevel>,
    /// The job point categories of s2c 0x08D, one entry per category id.
    #[serde(default)]
    pub job_point_levels: Vec<JobPointLevel>,
    /// The s2c 0x08E table; None until one arrives.
    #[serde(default)]
    pub alter_ego: Option<AlterEgoValues>,
    /// The s2c 0x08F table; None until one arrives in this zone.
    #[serde(default)]
    pub celestite: Option<CelestiteValues>,
}

impl ProgressionValues {
    /// Stores one merit's level and next cost. True when it changed.
    pub fn set_merit_level(&mut self, next: MeritLevel) -> bool {
        match self.merit_levels.iter_mut().find(|m| m.id == next.id) {
            Some(held) if *held == next => false,
            Some(held) => {
                *held = next;
                true
            }
            None => {
                self.merit_levels.push(next);
                true
            }
        }
    }

    pub fn merit_level(&self, id: u16) -> Option<&MeritLevel> {
        self.merit_levels.iter().find(|m| m.id == id)
    }

    /// Stores one job point category. True when it changed.
    pub fn set_job_point_level(&mut self, next: JobPointLevel) -> bool {
        match self.job_point_levels.iter_mut().find(|l| l.id == next.id) {
            Some(held) if *held == next => false,
            Some(held) => {
                *held = next;
                true
            }
            None => {
                self.job_point_levels.push(next);
                true
            }
        }
    }

    pub fn job_point_level(&self, id: u16) -> Option<&JobPointLevel> {
        self.job_point_levels.iter().find(|l| l.id == id)
    }
}

/// One job point category of s2c 0x08D; the id is `job << 5 | category`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobPointLevel {
    pub id: u16,
    pub next_cost: u16,
    pub level: u8,
}

/// The alter ego point table of s2c 0x08E. The arrays index by category id.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlterEgoValues {
    pub points: u16,
    pub upgrades: [u8; 32],
    pub costs: [u16; 32],
}

/// The Celestite table of s2c 0x08F. Types are tank, melee, ranged, offensive
/// caster, healer and support.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CelestiteValues {
    /// Bit n: Celestite index n is owned.
    pub owned: [u8; 32],
    /// Slot level by type and slot; 0 is a locked slot.
    pub kind: [[u8; 10]; 6],
    /// Celestite index by type and slot; 0 is an empty slot.
    pub equipped: [[u8; 10]; 6],
}

/// One merit of s2c 0x08C.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeritLevel {
    pub id: u16,
    pub next_cost: u8,
    pub level: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeritValues {
    pub limit_points: u16,
    pub merit_points: u8,
    pub max_merit_points: u8,
    /// True while Limit Points are earned in place of experience points.
    #[serde(default)]
    pub limit_mode: bool,
    /// Experience is at the level cap, or Limit Points mode is on.
    #[serde(default)]
    pub exp_capped: bool,
    /// The server lets the character spend merit points.
    #[serde(default)]
    pub can_use_merit: bool,
    /// Points added to the Blue Magic set-point maximum.
    #[serde(default)]
    pub blue_magic_points: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobPointValues {
    pub access: bool,
    pub jobs: Vec<JobPointBalance>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobPointBalance {
    pub capacity_points: u16,
    pub job_points: u16,
    pub spent: u16,
}

impl JobPointValues {
    pub fn job(&self, job_id: u8) -> Option<&JobPointBalance> {
        self.jobs.get(usize::from(job_id)).filter(|_| job_id != 0)
    }
}

/// The rank and points the Unity Information page shows for one list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnityStanding {
    pub rank: u32,
    pub points: u32,
}

impl UnityInfoValues {
    /// The points shown for `unity` (1 to 11) in one period. The reference
    /// reads each Unity one word before the server writes it, so Unity 1
    /// reads the header words and Unity n reads Unity n-1. The value is the
    /// points over the members, rounded down.
    fn shown_points(&self, period: usize, unity: usize) -> Option<u32> {
        let members = self.members[period]?[unity - 1];
        let points = self.points[period]?[unity - 1];
        Some(points.checked_div(members).unwrap_or(0))
    }

    /// The rank and points of `unity` in the current (`partial`) or
    /// previous period. The rank counts the Unities that show more points.
    /// None until both arrays of the period have arrived.
    pub fn standing(&self, unity: u8, partial: bool) -> Option<UnityStanding> {
        let period = usize::from(partial);
        let unity = usize::from(unity);
        if !(1..=11).contains(&unity) {
            return None;
        }
        let points = self.shown_points(period, unity)?;
        let mut greater = 0;
        let mut any_points = false;
        for other in 1..=11 {
            let shown = self.shown_points(period, other)?;
            any_points |= shown > 0;
            if shown > points {
                greater += 1;
            }
        }
        // The reference rank lookup gives 0 when every list shows 0 points.
        let rank = if any_points { greater + 1 } else { 0 };
        Some(UnityStanding { rank, points })
    }

    /// The ranking list of the current (`partial`) or previous period: each
    /// Unity and its standing, most points first and equal points in id order.
    /// None until both arrays of the period have arrived.
    pub fn ranking(&self, partial: bool) -> Option<Vec<(u8, UnityStanding)>> {
        let mut rows = (1..=11)
            .map(|unity| Some((unity, self.standing(unity, partial)?)))
            .collect::<Option<Vec<_>>>()?;
        rows.sort_by_key(|(unity, standing)| (std::cmp::Reverse(standing.points), *unity));
        Some(rows)
    }
}

#[cfg(test)]
mod map_marker_mask_tests {
    use super::*;

    #[test]
    fn each_category_reads_its_own_region() {
        let mut masks = MapMarkerMasks::default();
        masks.words[0] = 0x13;
        masks.words[5] = 1 << 3;
        masks.words[12] = 1;
        assert!(masks.registered(0, 0) && masks.registered(0, 1) && masks.registered(0, 4));
        assert!(!masks.registered(0, 5) && !masks.registered(0, 98));
        assert!(masks.registered(2, 32 + 3) && !masks.registered(2, 3));
        assert!(masks.registered(1, 0) && !masks.registered(1, 32));
        assert!(
            masks.registered(4, 77),
            "Beginner markers are always registered"
        );
    }
}

#[cfg(test)]
mod unity_info_tests {
    use super::*;

    #[test]
    fn a_ranking_list_orders_by_points_then_id_and_shares_tied_ranks() {
        let mut members = [1u32; 12];
        let mut points = [0u32; 12];
        // Word n is Unity n+1 (the reference reads one word early).
        for (word, value) in [(0, 7), (1, 9), (2, 7), (3, 12)] {
            points[word] = value;
        }
        members[4] = 0;
        points[4] = 80;
        let values = UnityInfoValues {
            members: [Some(members); 2],
            points: [Some(points); 2],
            ..Default::default()
        };
        let ranking = values.ranking(true).unwrap();
        let head: Vec<_> = ranking
            .iter()
            .take(5)
            .map(|(unity, standing)| (*unity, standing.rank, standing.points))
            .collect();
        assert_eq!(
            head,
            [(4, 1, 12), (2, 2, 9), (1, 3, 7), (3, 3, 7), (5, 5, 0)]
        );
        assert_eq!(ranking.len(), 11);
    }

    fn run_g() -> UnityInfoValues {
        let prev = [3, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41];
        let mut values = UnityInfoValues::default();
        let (mut members, mut previous, mut current) = ([264; 12], [0x207; 12], [0x208; 12]);
        for i in 0..11 {
            members[i + 1] = 1;
            previous[i + 1] = prev[i];
            current[i + 1] = prev[10 - i];
        }
        members[0] = 0x108;
        previous[0] = 0x207;
        current[0] = 0x208;
        values.members = [Some(members); 2];
        values.points = [Some(previous), Some(current)];
        values
    }

    #[test]
    fn run_g_unity_2_matches_the_recorded_reference() {
        let values = run_g();
        // Unity 2 reads the server row of Unity 1, whose first-listed member count is the header slot.
        let ranking = values.standing(2, false).unwrap();
        let partial = values.standing(2, true).unwrap();
        assert_eq!((ranking.rank, ranking.points), (10, 3));
        assert_eq!((partial.rank, partial.points), (1, 41));
    }

    #[test]
    fn unity_1_reads_the_header_words_as_one_point() {
        let values = run_g();
        assert_eq!(values.standing(1, false).unwrap().points, 1);
    }

    #[test]
    fn an_all_zero_period_has_rank_zero() {
        let values = UnityInfoValues {
            members: [Some([1; 12]); 2],
            points: [Some([0; 12]); 2],
            ..Default::default()
        };
        let standing = values.standing(3, true).unwrap();
        assert_eq!((standing.rank, standing.points), (0, 0));
    }

    #[test]
    fn the_ranking_waits_for_both_arrays() {
        let mut values = run_g();
        values.points[1] = None;
        assert!(values.standing(2, true).is_none());
        assert!(values.standing(2, false).is_some());
    }
}

#[cfg(test)]
mod party_call_tests {
    use super::party_call_variant;

    #[test]
    fn call_tokens_name_their_variant() {
        for (text, expected) in [
            ("<call>", Some(0)),
            ("pull <call0> now", Some(0)),
            ("<call1>", Some(1)),
            ("<call21>", Some(21)),
            ("<scall>", Some(0)),
            ("<scall7>", Some(7)),
            ("<ncall>", Some(0)),
            ("<ncall21>", Some(21)),
            ("<call22>", None),
            ("<call01>", None),
            ("<call+1>", None),
            ("<callx>", None),
            ("<recall>", None),
            ("call5", None),
            ("<t> then <call5>", Some(5)),
        ] {
            assert_eq!(party_call_variant(text), expected, "{text}");
        }
    }
}

#[cfg(test)]
mod chat_history_tests {
    use super::*;

    #[test]
    fn a_full_history_drops_its_oldest_block() {
        assert_eq!(CHAT_HISTORY_CAP, 1050);
        assert_eq!(chat_history_excess(CHAT_HISTORY_CAP), 0);
        assert_eq!(chat_history_excess(CHAT_HISTORY_CAP + 1), 50);
        assert_eq!(chat_history_excess(CHAT_HISTORY_CAP + 50), 50);
        assert_eq!(chat_history_excess(CHAT_HISTORY_CAP + 51), 100);
    }

    #[test]
    fn a_shared_history_has_the_wire_form_of_a_vector() {
        let lines = vec![ChatLine {
            text: "hi".into(),
            ..Default::default()
        }];
        let history = ChatHistory::from(lines.clone());
        let bytes = postcard::to_allocvec(&lines).unwrap();
        assert_eq!(postcard::to_allocvec(&history).unwrap(), bytes);
        assert_eq!(
            serde_json::to_value(&history).unwrap(),
            serde_json::to_value(&lines).unwrap()
        );
        let decoded: ChatHistory = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(decoded[0].text, "hi");
    }

    #[test]
    fn a_write_leaves_the_other_copies_of_a_history_alone() {
        let mut history = ChatHistory::from(vec![ChatLine::default()]);
        let copy = history.clone();
        assert!(copy.ptr_eq(&history));
        history.push(ChatLine::default());
        assert_eq!((copy.len(), history.len()), (1, 2));
    }
}
