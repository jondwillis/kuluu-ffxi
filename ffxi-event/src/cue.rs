//! Choreography cues the event VM hands to its host.
//!
//! The dialog opcodes yield through [`crate::StepResult`]; the *staging* opcodes
//! (actor motion, screen fade, camera lock, music volume, event-hide, mount) do
//! not yield at all in retail — they call straight into the renderer and fall
//! through to the next instruction. A cue is that call, captured as data so a
//! host outside this crate can perform it, drained with
//! [`crate::EventVm::take_cues`].
//!
//! Cues are **event-scoped**: each one describes a change retail applies for the
//! duration of the running event, never a persisted flag.

use crate::vm::scene::EventPosition;

/// A baked `XiEvent::GetActorIndex` operand: the entity an opcode names
/// (research/XiEvents/Event VM Functions.md). Cues carry it unresolved because
/// only the host owns the entity table the reserved selectors index; this VM's
/// [`crate::EventVm`] would collapse "the local player" and "the event entity"
/// onto one target index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ActorLookup(pub u32);

/// Reserved lookup selectors: `…C0` local player, `…C1`–`…D1` party/alliance
/// slots, `…F1`–`…F5` party members, `…F8` the event entity, `…F9`/`…F0` the
/// local player again (research/XiEvents/Event VM Functions.md).
const LOOKUP_RESERVED: std::ops::RangeInclusive<u32> =
    LOOKUP_LOCAL_PLAYER_A..=LOOKUP_LOCAL_PLAYER_C;
const LOOKUP_LOCAL_PLAYER_A: u32 = 0x7FFF_FFC0;
/// The same marker the zone event DATs use for their master block, so the
/// reserved-range member and the zone-block owner stay one value.
const LOOKUP_LOCAL_PLAYER_B: u32 = ffxi_dat::event_dat::ZONE_PLAYER_ACTOR;
const LOOKUP_LOCAL_PLAYER_C: u32 = 0x7FFF_FFF9;
const LOOKUP_EVENT_ENTITY: u32 = 0x7FFF_FFF8;
/// A lookup with any high byte set is a literal entity server id, whose low bits
/// are the target index (same doc, default handler).
const LOOKUP_SERVER_ID_MASK: u32 = 0xFF << 24;
/// Set on a roster member whose server id has no high byte (a player), so the
/// lookup stays a literal id and does not read as the event-entity fallback.
/// [`ActorLookup::server_id`] removes it.
pub(crate) const LOOKUP_MEMBER_TAG: u32 = 0x8000_0000;
pub(crate) const LOOKUP_TARGET_INDEX_MASK: u32 = 0x3FF;

impl ActorLookup {
    pub const LOCAL_PLAYER: Self = Self(LOOKUP_LOCAL_PLAYER_B);
    pub const EVENT_ENTITY: Self = Self(LOOKUP_EVENT_ENTITY);
    /// Hold-table stand-in for a zone-level routine (0x2D/0x54): retail polls the
    /// zone object, not an actor, so kuluu keys that WAIT* hold on this sentinel
    /// instead of either cue actor. It sits just past retail's reserved lookup
    /// range (research/XiEvents/Event VM Functions.md GetActorIndex).
    pub const ZONE: Self = Self(0x7FFF_FFFA);

    pub fn is_local_player(self) -> bool {
        matches!(
            self.0,
            LOOKUP_LOCAL_PLAYER_A | LOOKUP_LOCAL_PLAYER_B | LOOKUP_LOCAL_PLAYER_C
        )
    }

    /// True for the explicit event-entity selector and for the default
    /// handler's fallback (a non-reserved value with no high byte set).
    pub fn is_event_entity(self) -> bool {
        self.0 == LOOKUP_EVENT_ENTITY
            || (!LOOKUP_RESERVED.contains(&self.0) && self.0 & LOOKUP_SERVER_ID_MASK == 0)
    }

    /// True for the party and alliance member selectors, which resolve through the group roster.
    pub fn is_member_selector(self) -> bool {
        crate::vm::scene::MemberSelector::from_lookup(self.0).is_some()
    }

    /// The literal entity server id this lookup names, if it is one.
    pub fn server_id(self) -> Option<u32> {
        (!LOOKUP_RESERVED.contains(&self.0) && self.0 & LOOKUP_SERVER_ID_MASK != 0)
            .then_some(self.0 & !LOOKUP_MEMBER_TAG)
    }

    /// The lookup that names the literal entity `server_id`, such as a roster
    /// member's. A player id has no high byte, so it carries
    /// [`LOOKUP_MEMBER_TAG`] to stay a literal id.
    pub fn member(server_id: u32) -> Self {
        if server_id & LOOKUP_SERVER_ID_MASK == 0 {
            Self(server_id | LOOKUP_MEMBER_TAG)
        } else {
            Self(server_id)
        }
    }

    /// Target index of the literal server id — its low 10 bits.
    pub fn target_index(self) -> Option<u16> {
        self.server_id()
            .map(|id| (id & LOOKUP_TARGET_INDEX_MASK) as u16)
    }
}

/// A four-character scheduler/action key in file byte order — the operand is an
/// ASCII tag (`"fdo0"`, `"kue0"`), not a numeric id.
pub type FourCc = [u8; 4];

/// Base DAT file id opcode 0x45 adds its [`dat_id_helper`]-mapped work operand
/// to (research/XiEvents/OpCodes/0x0045.md, `FUNC_XiEvent_OpCode_0x0045` passing
/// 30704 to `CodeLOADEVENTSCHEDULER2`).
pub const SCHEDULER_DAT_ID_BASE: u32 = 30704;

/// The DAT file id base each 0x45 twin adds its work operand to. Each twin
/// calls `FUNC_XiEvent_CodeLOADEVENTSCHEDULER2` with a fixed second argument
/// and skips the 0x45-only `dat_id_helper` remap, so its DAT id is this base
/// plus the raw work value (research/XiEvents/OpCodes/0x0062.md, 0x009F.md,
/// 0x00BB.md, 0x00C5.md, 0x00CD.md, 0x00D0.md, 0x00D5.md).
pub const fn scheduler_twin_base(op: u8) -> Option<u32> {
    Some(match op {
        0x62 => 5012,
        0x9F => 51183,
        0xBB => 56685,
        0xC5 => 67355,
        0xCD => 70435,
        0xD0 => 70691,
        0xD5 => 102449,
        _ => return None,
    })
}

/// Base DAT file id opcode 0x7D adds its work operand to: the scheduler that
/// runs on the local player (the rank-up animations), its `main` routine on
/// the player with the player as its own target, no `dat_id_helper` remap
/// (research/XiEvents/OpCodes/0x007D.md, `FUNC_LoadStartScheduler(val + 5112, …)`).
pub const LOCAL_PLAYER_SCHEDULER_DAT_ID_BASE: u32 = 5112;

/// Base DAT file id opcode 0x73 MAGICSCHEDULOR adds its work operand to. The
/// operand is a spell animation index: the same column vendor/server
/// sql/spell_list.sql `animation` fills for a cast (Invisible 498, Sneak 499,
/// Deodorize 500 sit beside the gate guard's Signet 497 and home point 504),
/// and the same base a 0x028 magic finish resolves through
/// (ffxi_vocab::action_anim::spell_file_id).
pub const MAGIC_DAT_ID_BASE: u32 = ffxi_vocab::action_anim::SPELL_FILE_TABLE_OFFSET;

/// The routine 0x73 plays out of that DAT: research/XiEvents/OpCodes/0x0073.md
/// passes `0x6E69616D` ("main") to `FUNC_XiActor_Unknown` for every case.
pub const MAGIC_ROUTINE_TAG: FourCc = *b"main";

/// Scheduler DAT holding the screen-fade pair (ROM/62/110.DAT).
pub const SCHEDULER_FADE_DAT_ID: u32 = 30904;

/// Screen fade-out scheduler tag, emitted by [`EventCue::Scheduler`].
pub const SCHEDULER_TAG_FADE_OUT: FourCc = *b"fdo0";
/// Screen fade-in scheduler tag, emitted by [`EventCue::Scheduler`].
pub const SCHEDULER_TAG_FADE_IN: FourCc = *b"fdi0";

/// [`EventCue::Scheduler::duration`] value meaning "play the DAT-authored
/// timing verbatim" — the overwhelming majority of authored call sites.
pub const SCHEDULER_DURATION_FROM_DAT: u16 = 0;

/// The hold key 0x6E/0x63 arm and 0x99 polls: retail's `AnimationPlay` is one
/// per-entity slot, so the wait carries no key operand of its own and keys on
/// this constant (research/XiEvents/OpCodes/0x006E.md, 0x0099.md).
pub const EMOTE_ANIMATION_KEY: FourCc = *b"emot";

/// The hold key of a body turn: the host arms it for a turn cue and releases it when the drawn
/// heading of the actor is within 16/4096 of a turn of the event heading. 0x76 polls it. It is
/// no animation, so 0x9B does not wait for it.
pub const TURN_HOLD_KEY: FourCc = *b"turn";

/// The hold key of the event map window that 0x8A closes, on [`ActorLookup::ZONE`]: the host
/// releases it when the window is off the screen. 0xB4 case 0x15 polls it. The leading NUL keeps
/// it apart from every routine name a DAT carries.
pub const MAP_CLOSE_HOLD_KEY: FourCc = *b"\0map";

/// The hold key of the text roll, on [`ActorLookup::ZONE`]: the host releases it when the last
/// line has left the screen. 0x71 case 0x53 waits for that release.
pub const TEXT_ROLL_HOLD_KEY: FourCc = *b"\0rol";

/// The hold key of a mount model: the host arms it for a cue that mounts an actor and releases
/// it when that mount's model is resident. 0x7E case 2 polls it.
pub const MOUNT_HOLD_KEY: FourCc = *b"\0mnt";

/// Whether a hold under `key` waits for a routine the actor plays. The other hold keys name a
/// state, which no routine stop ends and no animation wait sees.
pub fn is_routine_hold_key(key: FourCc) -> bool {
    ![
        TURN_HOLD_KEY,
        MAP_CLOSE_HOLD_KEY,
        MOUNT_HOLD_KEY,
        TEXT_ROLL_HOLD_KEY,
    ]
    .contains(&key)
}

/// `GameStatus` values opcode 0x7E writes to the target's `StatusEvent`
/// (research/XIClient/src/XIClient/include/World/Actor/GameStatus.h; the case-to-value mapping is
/// research/XiEvents/OpCodes/0x007E.md).
pub const STATUS_EVENT_IDLE: u8 = 0;
pub const STATUS_EVENT_CHOCOBO: u8 = 5;
pub const STATUS_EVENT_MOUNT: u8 = 85;
/// The door bytes opcodes 0x4C/0x4D write: `GameStatus` `D_OPEN`/`D_CLOSE`
/// (research/XiEvents/OpCodes/0x004C.md, 0x004D.md; research/XIClient/src/XIClient/include/World/Actor/GameStatus.h).
pub const STATUS_EVENT_DOOR_OPEN: u8 = 8;
pub const STATUS_EVENT_DOOR_CLOSE: u8 = 9;
/// 0x4F adds this to its work operand: the `M1`..`M8` event-motion statuses
/// (research/XiEvents/OpCodes/0x004F.md; research/XIClient/src/XIClient/include/World/Actor/GameStatus.h).
pub const STATUS_EVENT_MOTION_BASE: u32 = 18;
/// The second door status pair opcodes 0x8E/0x8F write: `GameStatus`
/// `D_OPEN2`/`D_CLOSE2` (research/XiEvents/OpCodes/0x008E.md, 0x008F.md;
/// research/XIClient/src/XIClient/include/World/Actor/GameStatus.h).
pub const STATUS_EVENT_DOOR_OPEN2: u8 = 45;
pub const STATUS_EVENT_DOOR_CLOSE2: u8 = 46;

/// Highest music-volume table index (`FUNC_YmMusicServer_Volume`'s first
/// argument indexes a volume table; it is not a percentage).
pub const MUSIC_VOLUME_MAX: u8 = 127;

/// The retail sound-type bits the 0x69/0x6A volume opcodes write
/// (research/XiEvents/OpCodes/0x0069.md): which of the client's volume
/// channels the opcode sets.
pub const SOUND_TYPE_EFFECT: u8 = 0x01;
pub const SOUND_TYPE_SYSTEM: u8 = 0x02;
pub const SOUND_TYPE_ZONE: u8 = 0x04;
pub const SOUND_TYPE_MASTER: u8 = 0x08;
pub const SOUND_TYPE_SPECIAL_CHAT: u8 = 0x10;
/// The unattenuated [`EventCue::SoundVolume::permille`]; 0x6A authors a level in thousandths.
pub const SOUND_GAIN_UNITY_PERMILLE: u16 = 1000;

/// The folded bands of the scheduler DAT id space that only 0x45 passes its
/// file operand through (research/XiEvents/OpCodes/0x0045.md). The top band is
/// from the reference helper 0x100b4350
/// (docs/reference-citation-events-scene-cue-contracts.json).
pub fn dat_id_helper(param: i32) -> i32 {
    const TOP_BAND: i32 = 900;
    const TOP_BAND_OFFSET: i32 = 77797;
    const HIGH_BAND: i32 = 600;
    const HIGH_BAND_OFFSET: i32 = 39643;
    const MID_BAND: i32 = 300;
    const MID_BAND_OFFSET: i32 = 25937;
    if param >= TOP_BAND {
        return param.wrapping_add(TOP_BAND_OFFSET);
    }
    if param >= HIGH_BAND {
        return param.wrapping_add(HIGH_BAND_OFFSET);
    }
    if param >= MID_BAND {
        return param.wrapping_add(MID_BAND_OFFSET);
    }
    param
}

// The 0x5B event motion resource bands (research/XiEvents/OpCodes/0x005B.md,
// FUNC_XiSkeletonActor_ReadEventMotionRes call sites): the operand selects a
// base DAT id by which band it falls in.
const EVENT_MOTION_BAND_1: i32 = 512;
const EVENT_MOTION_BAND_2: i32 = 1024;
const EVENT_MOTION_BAND_3: i32 = 2048;
pub(crate) const EVENT_MOTION_BAND_4: i32 = 3072;
const EVENT_MOTION_BASE_0: i32 = 32104;
const EVENT_MOTION_BASE_1: i32 = 49135;
const EVENT_MOTION_BASE_2: i32 = 56345;
const EVENT_MOTION_BASE_3: i32 = 59739;
const EVENT_MOTION_BASE_4: i32 = 66339;

/// DAT id of the event motion resource a LOADEXTSCHEDULER operand names.
pub fn event_motion_dat_id(param: i32) -> u32 {
    let base = if param < EVENT_MOTION_BAND_1 {
        EVENT_MOTION_BASE_0
    } else if param < EVENT_MOTION_BAND_2 {
        EVENT_MOTION_BASE_1
    } else if param < EVENT_MOTION_BAND_3 {
        EVENT_MOTION_BASE_2
    } else if param < EVENT_MOTION_BAND_4 {
        EVENT_MOTION_BASE_3
    } else {
        EVENT_MOTION_BASE_4
    };
    param.wrapping_add(base) as u32
}

// The 0x66 Tpc motion package bands (FFXiMain.dll ReadTpcEventMotionRes @rva 0xD2230):
// the package number picks a base by which band it falls in, and each band
// yields three ids - A (resource tag 1) and the two B candidates (resource
// tag 2), one per CIB waist-byte state.
pub const TPC_PACKAGE_OUT_OF_RANGE: u32 = 0x118;
const TPC_PACKAGE_BAND_2: u32 = 0x46;
const TPC_PACKAGE_BAND_3: u32 = 0x8C;
const TPC_PACKAGE_BAND_4: u32 = 0xD2;
const TPC_PACKAGE_A_BASE_1: u32 = 0x7FC8;
const TPC_PACKAGE_B_SET_BASE_1: u32 = 0x800E;
const TPC_PACKAGE_B_CLEAR_BASE_1: u32 = 0x8054;
const TPC_PACKAGE_A_BASE_2: u32 = 0xEF39;
const TPC_PACKAGE_B_SET_BASE_2: u32 = 0xEF7F;
const TPC_PACKAGE_B_CLEAR_BASE_2: u32 = 0xEFC5;
const TPC_PACKAGE_A_BASE_3: u32 = 0x15711;
const TPC_PACKAGE_B_SET_BASE_3: u32 = 0x15757;
const TPC_PACKAGE_B_CLEAR_BASE_3: u32 = 0x1579D;
const TPC_PACKAGE_A_BASE_4: u32 = 0x18F5F;
const TPC_PACKAGE_B_SET_BASE_4: u32 = 0x18FA5;
const TPC_PACKAGE_B_CLEAR_BASE_4: u32 = 0x18FEB;

/// The container file ids a Tpc LOADEXTSCHEDULER package names: A is
/// attached with resource tag 1, B with tag 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TpcMotionPackages {
    pub a: u32,
    pub b_set: u32,
    pub b_clear: u32,
}

/// The tag-2 container a CIB waist byte selects out of a Tpc package's two
/// candidates: 1 takes `b_set`, 2..=0x7F takes `b_clear`, 0 or >= 0x80
/// (including no CIB) loads A only - the re-read after container A lands skips
/// B when the signed byte is <= 0 (FFXiMain.dll ReadTpcEventMotionRes @rva
/// 0xD2230).
pub fn tpc_b_for_waist(b_set: u32, b_clear: u32, waist: u8) -> Option<u32> {
    match waist {
        1 => Some(b_set),
        2..=0x7F => Some(b_clear),
        _ => None,
    }
}

/// The container file ids a 0x66 Tpc motion package `param` names, or `None`
/// at or past the package limit, where retail logs and loads nothing
/// (FFXiMain.dll ReadTpcEventMotionRes @rva 0xD2230).
pub fn tpc_motion_packages(param: i32) -> Option<TpcMotionPackages> {
    let val = param as u32;
    if val >= TPC_PACKAGE_OUT_OF_RANGE {
        return None;
    }
    let (v, a_base, b_set_base, b_clear_base) = if val < TPC_PACKAGE_BAND_2 {
        (
            val,
            TPC_PACKAGE_A_BASE_1,
            TPC_PACKAGE_B_SET_BASE_1,
            TPC_PACKAGE_B_CLEAR_BASE_1,
        )
    } else if val < TPC_PACKAGE_BAND_3 {
        (
            val - TPC_PACKAGE_BAND_2,
            TPC_PACKAGE_A_BASE_2,
            TPC_PACKAGE_B_SET_BASE_2,
            TPC_PACKAGE_B_CLEAR_BASE_2,
        )
    } else if val < TPC_PACKAGE_BAND_4 {
        (
            val - TPC_PACKAGE_BAND_3,
            TPC_PACKAGE_A_BASE_3,
            TPC_PACKAGE_B_SET_BASE_3,
            TPC_PACKAGE_B_CLEAR_BASE_3,
        )
    } else {
        (
            val - TPC_PACKAGE_BAND_4,
            TPC_PACKAGE_A_BASE_4,
            TPC_PACKAGE_B_SET_BASE_4,
            TPC_PACKAGE_B_CLEAR_BASE_4,
        )
    };
    Some(TpcMotionPackages {
        a: v + a_base,
        b_set: v + b_set_base,
        b_clear: v + b_clear_base,
    })
}

/// The motion resource a LOADEXTSCHEDULER cue loads before playing its key
/// (research/XiEvents/OpCodes/0x005B.md, 0x0066.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExtSchedulerMotion {
    /// LOADEXTSCHEDULER: the event motion resource a single DAT file id names.
    Event(u32),
    /// The Tpc form in range: container A (resource tag 1) and the two B
    /// candidates (resource tag 2); the host picks between them from the
    /// actor's CIB waist byte, which this VM does not carry.
    Tpc(TpcMotionPackages),
}

/// The LOADEXTSCHEDULER "no action" key: retail loads the motion resource and
/// skips SetAction when the key is zero or these bytes.
pub const NO_ACTION_KEY: FourCc = *b"xxxx";

/// One write of opcode 0xAE subs 1 to 8 to an actor's event-owned fields
/// (scripts/reference_readback.py EVENT_AE_RULE records the static reading).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorFieldChange {
    /// Sub 1: the name colour, from a work operand.
    NameColour(u16),
    /// Sub 2: the name colour every NPC holds at rest.
    ResetNameColour,
    /// Subs 3 and 4: the motion tag.
    MotionTag(FourCc),
    /// Subs 7 and 8: the word at record offset +0x20C, the area whose light the actor takes
    /// in place of the area of its floor. Zero gives the floor area back.
    Word20c(u32),
    /// Opcode 0xAB subs 0x19 to 0x1C: while held, the actor keeps the light area that it has,
    /// on any floor.
    LightAreaHeld(bool),
    /// Opcode 0xD8 subs 1 to 4: the model rotation axes x, y and z, each in 4096ths of a
    /// turn; `None` leaves the axis as it is.
    Rotation([Option<i32>; 3]),
    /// Opcode 0xD8 sub 0: the model takes the actor's own rotation again.
    ResetRotation,
    /// Sub 5: the actor follows the motion frames of `leader`.
    Follow(ActorLookup),
    /// Sub 6: the actor follows no leader.
    Unfollow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorRetention {
    Keep,
    Release,
    LockPosition,
}

/// The per-actor event flag bits that the actor flag opcodes write. Each
/// variant names the opcode that owns it; the reference word and bit are in
/// the snapshot's `EventActorFlags::word_*` methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EventActorFlag {
    /// 0x33: while set, placement opcodes keep the height they set instead of
    /// snapping the actor to the collision floor.
    FloorSnapHold,
    /// 0x92: while an event runs, the actor shows no overhead name
    /// (docs/ancestry-moogle-ghost-display-impl-anc-ghost-20261208.json).
    ExtraA,
    /// 0x94: a third per-actor event bit; its effect is not observed.
    ExtraB,
    /// 0x2F: a render bit whose effect is not observed.
    Op2f,
    /// 0x61: writes +0x128 bit 0x1 from the sub byte. Reference actor init
    /// sets that bit and event end sets it again. A clear stops the actor's
    /// footstep routine: its step sounds, footmarks, ground effects and water
    /// rings.
    Op61,
    /// 0xAB case 8 sets and case 7 clears +0x128 bit 0x2: while it is set, the
    /// actor's feet also step while it plays its idle motion.
    IdleSteps,
    /// 0xB6 case 0x15 sets and case 0x14 clears +0x128 bit 0x10: while it is set, the player
    /// cannot select the actor as a target.
    TargetRefused,
    /// 0x7C: writes +0x128 bit 0x20000 from the sub byte. Reference actor init
    /// sets that bit and event end sets it again. While it is set, a per-frame
    /// countdown on the actor runs a model routine; a clear stops the
    /// countdown and resets it. Its visible effect is not established.
    Op7c,
    /// 0x84: asks for the event actor's model to be rebuilt. The reference
    /// holds the request in +0x12C bit 0x1 until the actor's next frame update
    /// destroys and builds the model again, then clears the bit.
    ModelRebuild,
    /// 0x86: a render bit whose effect is not observed.
    Op86,
    /// 0xA4: the actor draws at its full colour alpha. A 0x6C fade, a routine colour alpha and
    /// the near-camera fade do not thin it while the bit is set.
    OpA4,
    /// 0xA5: a bit that takes the ground shadow of the actor while it is set.
    OpA5,
    /// 0xC0: a bit passed to the actor model each frame in the reference.
    OpC0,
    /// 0x95 sets and 0x96 clears: the actor is in event-model mode.
    ModelMode,
    /// 0x95: low bit of the two-bit event-model variant.
    ModelVariantLow,
    /// 0x95: high bit of the two-bit event-model variant.
    ModelVariantHigh,
    /// 0x81 with a zero operand sets and a nonzero operand clears: the actor's
    /// eyes stop blinking. Event end clears it.
    BlinkHeld,
    /// 0x1E, 0x4A and 0x79 sub 0 and 1 set: the actor talks toward
    /// `listener`. `word` is the value the reference stores at actor +0x148:
    /// 6 for all but 0x79 sub 1, which takes a work operand. The reference
    /// aims the talker's head at the listener's skeleton point of that index.
    Talk { word: u16, listener: ActorLookup },
    /// 0x79 sub 2 sets: the actor looks toward a point given as two angles in
    /// 1/4096 turn, the reference actor +0x14A (`pitch`) and +0x14C (`yaw`).
    LookAtPoint { pitch: i16, yaw: i16 },
    /// 0x7B: release the actor's talk or look state. Event end releases it too.
    TalkStopped,
    /// 0x7A case 4 stored a deferred task on the actor. Event end clears the mark.
    DeferredTask,
    /// 0x59 cases 0 and 1: the percent of the usual rate at which the actor's body turns.
    TurnRate { percent: i32 },
    /// 0x59 cases 2 and 3: the percent of the usual rate at which the actor's head look opens
    /// and closes.
    HeadLookRate { percent: i32 },
}

/// Whether the selection window confirms the row under its cursor by itself
/// (docs/event-timer-observations-implement-3417-20261223.json).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum QueryConfirm {
    #[default]
    Off,
    /// Until a selection window closes.
    Once,
    /// Until the script turns it off or the event ends.
    Held,
}

/// One staging effect the running event asked for. Emitted in execution order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventCue {
    ActorRetention {
        actor: ActorLookup,
        change: ActorRetention,
    },
    /// 0x2C SCHEDULOR: play action `key` on `actor1`, with `actor2` as the
    /// action's partner (research/XiEvents/OpCodes/0x002C.md).
    ActorMotion {
        actor1: ActorLookup,
        actor2: ActorLookup,
        key: FourCc,
    },
    /// 0x6E EMOT / 0x63 PLAYANIM: play the emote animation `emote_id` on
    /// `actor`, `param` the emote's variant selector (salute nation, …).
    /// `emote_id` is the low byte and `param` the high byte of the operand's
    /// work value (research/XiEvents/OpCodes/0x006E.md, 0x0063.md).
    Emote {
        actor: ActorLookup,
        emote_id: u16,
        param: u16,
    },
    /// 0x45 LOADEVENTSCHEDULER2: run scheduler `tag` out of DAT file `dat_id`
    /// over the two actors (research/XiEvents/OpCodes/0x0045.md). `duration` is
    /// the authored override, [`SCHEDULER_DURATION_FROM_DAT`] for none.
    Scheduler {
        dat_id: u32,
        actor1: ActorLookup,
        actor2: ActorLookup,
        tag: FourCc,
        duration: u16,
    },
    /// 0x5B/0x66 LOADEXTSCHEDULER: load the motion resource into `actor1`'s
    /// skeleton, then play action `key` on it with `actor2` as partner
    /// (research/XiEvents/OpCodes/0x005B.md, 0x0066.md). `motion` is `None`
    /// for the 0x66 out-of-range package and for an actor whose Type refuses
    /// the load: nothing loads and the host plays `key` on the actor's own
    /// resources.
    ExtScheduler {
        motion: Option<ExtSchedulerMotion>,
        actor1: ActorLookup,
        actor2: ActorLookup,
        key: FourCc,
    },
    /// 0x2D MAPSCHEDULOR: start the zone-level routine `key` out of the current
    /// zone's own model DAT over the two actors, waited on by 0x54
    /// (research/XiEvents/OpCodes/0x002D.md). The host arms that wait's hold
    /// from the routine's authored length in the file the key resolved in.
    ZoneScheduler {
        key: FourCc,
        actor1: ActorLookup,
        actor2: ActorLookup,
    },
    /// 0xAE subs 1 to 8: write one event-owned field of `actor`. The host applies it only
    /// while the actor exists, and for [`ActorFieldChange::Follow`] while the leader does too.
    ActorEventField {
        actor: ActorLookup,
        change: ActorFieldChange,
    },
    /// 0xD9: raise the sound-effect concurrency limit while the event runs, or restore it.
    SoundEffectLimit { raised: bool },
    /// 0x51 ENDMAPSCHEDULOR: stop the zone-level routine `key` that a 0x2D
    /// started. The stop goes through the zone, not an actor's motion, so it
    /// names no actor; the host stops the routine where its 0x2D cue played it
    /// (docs/reference-citation-events-vm2-contracts.json).
    ZoneSchedulerStop { key: FourCc },
    /// 0x4E EVENTHIDE: set/clear the target's event-hide render flag
    /// (research/XiEvents/OpCodes/0x004E.md).
    ActorHide { target: ActorLookup, hide: bool },
    /// 0x6C TRANSPAR: fade the target's alpha to `end_alpha` (the work(5)
    /// operand) over `duration_frames` frames (the work(7) operand, 0 read as
    /// 1). The script runs on during the fade. 128 is the normal, opaque
    /// value: the Ancestry Moogle display rows write 128 for "Display edits"
    /// and 48 for "Display translucently"
    /// (docs/ancestry-moogle-event832-operand-trace-survey-131d-w259-20261206.md).
    Transpar {
        actor: ActorLookup,
        end_alpha: i32,
        duration_frames: i32,
    },
    /// 0x46 DEFCAMERA: take the camera (and the cutscene HUD) away from the
    /// player, or give it back (research/XiEvents/OpCodes/0x0046.md). Retail's
    /// restore reads saved global camera state, so the cue carries none.
    CameraLock { lock: bool },
    /// 0x46 case 3: the free camera's offset from the player, the three work
    /// operands in thousandths of a yalm. The Ancestry Moogle camera row
    /// releases the camera and then writes (4000, -1200, 0)
    /// (docs/ancestry-moogle-event832-operand-trace-survey-131d-w259-20261206.md).
    CameraOffset {
        x_milli: i32,
        y_milli: i32,
        z_milli: i32,
    },
    /// The event's 0x38 mode word: the operand's low word with 0x2000 set.
    /// Bit 0x02 hides other player characters, and 0x8000 returns moved actors
    /// at the event's end. Kuluu gives the other bits no policy yet.
    LocalMode { mode: u16 },
    /// 0xB4 case 5: turn the message windows' auto-confirm flag on (parameter
    /// 0) or off (parameter 1). While on, each window confirms every frame
    /// (docs/event-prompt-codes-research-20261202.md).
    AutoConfirm { on: bool },
    /// 0x20: write retail's `CliEventUcFlag`; while it holds, the player's
    /// `CanIMove` is false (research/XiEvents/OpCodes/0x0020.md,
    /// research/XIClient ActorTelemetry::CanIMove).
    PlayerControl { locked: bool },
    /// 0x67/0x68 HIDE_HUD/SHOW_HUD: hide or show the entire HUD UI for the
    /// rest of the cutscene (research/XiEvents/OpCodes/0x0067.md, 0x0068.md).
    HudHide { hide: bool },
    /// 0xCC case 0x20: show the examine page of key item `id` in the Key Items window, or close
    /// it with `None`. The event end closes it too (docs/charts/npc-event-opcodes-stepped-over.md).
    KeyItemView { id: Option<u16> },
    /// 0xB4 case 2: the target window shows this name and a gauge of this percent. Case 3
    /// closes it (`None`).
    TargetGauge { gauge: Option<([u8; 16], u8)> },
    /// 0xAB subs 9 and 10: while held, the Weather Effects factor reads full
    /// whatever Config says.
    WeatherFactorHold { hold: bool },
    /// 0xAB sub 0x11: the event end deletes every actor model but the own player's, and the
    /// models build again.
    ActorModelsReleased,
    /// 0x97: set the scene wind pair from the two work operands. The first
    /// write of an event saves the zone pair; the host restores it when the
    /// event ends (docs/event-opcode-witness-paired-survey-131d-w269-20261207.json,
    /// scenario 0x97).
    WindOverride { base: i32, width: i32 },
    /// 0xAE sub 0 and the weather half of 0x77: show `weather` (the packet
    /// 0x057 numbering) for the event, fading over `fade_seconds` Vana'diel
    /// seconds; 0x77 fades over 0. The server weather stays stored for the
    /// restore (docs/event-vm-weather-blink-talk-stop-spec-impl-131d-i9-20261208.json).
    WeatherOverride { weather: u16, fade_seconds: u32 },
    /// 0x78: return to the stored server weather at once. The host also drops
    /// the event weather at event end.
    WeatherRestore,
    /// 0x1E/0x2F/0x33/0x4A/0x61/0x79/0x7B/0x81/0x84/0x86/0x92/0x94/0x95/0x96/0xA4/0xA5/0xC0:
    /// set or clear one per-actor event flag bit on `target`. 0x84 asks for a model rebuild.
    /// Unlike the other cues most bits outlive the event; only a zone change
    /// clears them (docs/event-vm-opcodes-readback-paired-implement-cc5-p39-20261207.json).
    /// The host clears a few at event end: the 0x81 blink hold, the 0x92 bit,
    /// the 0x33 hold, the 0x2F bit and the talk state
    /// (docs/event-vm-talk-start-stop-variant-spec-impl-131d-i13-20261208.json).
    ActorFlag {
        target: ActorLookup,
        flag: EventActorFlag,
        set: bool,
    },
    /// 0x34 or 0x35 map load, on the third pass of its handoff: start the
    /// scene that `map` selects. `map` is the value operand slot 1 reads,
    /// usually through a reference: a zone id, or 744 for the roster map.
    /// Zone 80 event 175 reads 230 and draws the Southern San d'Oria inn
    /// (docs/ancestry-moogle-scene-map-744-survey-131d-w221-20261206.json).
    /// Both opcodes start a scene in the same way. The observed events end
    /// with a 0x35 that selects their own zone, which brings the zone map back
    /// (docs/mapload-live-provider-observations-20261215.json).
    SceneMapLoad { map: u16 },
    /// 0x34 or 0x35, first pass: every present actor gives up its model and
    /// the sub-models and effects bound to it. Its next update builds the
    /// model again from its look. The event actor flags stay
    /// (docs/mapload-actor-attachment-map-20261216.json).
    ActorAttachmentsReleased,
    /// 0x34 or 0x35, third pass, before [`Self::SceneMapLoad`]: the scene
    /// and the camera framing go back to their start state
    /// (docs/mapload-actor-attachment-map-20261216.json).
    SceneReset,
    /// 0x75 case 0: open the sub-area interior `sub_area`, read from the
    /// operand at +2. Zone 80 event 175 opens interior 329 of map 230, and
    /// the reference then reads that interior's DAT (file 429).
    SceneSubArea { sub_area: u16 },
    /// 0x75 case 2: tell the server the player is in `sub_area`, the id of
    /// the case 0 before it.
    SceneSubAreaReport { sub_area: u16 },
    /// 0x77/0x78/0xA9/0xC9 game-clock holds: hold the clock at Vana'diel hour
    /// `hour`, minute `minute`, on Vana day `day_from_epoch` from the calendar
    /// epoch when set (else the current day), or release it back to server
    /// time (research/XiEvents/OpCodes/0x0077.md, 0x0078.md, 0x00A9.md,
    /// 0x00C9.md). 0x77 sets the hour on the current day at minute zero; 0xA9
    /// zeros the local time first, so it jumps the whole date to Vana day
    /// `7 * work[1]` at 00:30.
    ClockHold {
        stop: bool,
        hour: Option<u32>,
        minute: u8,
        day_from_epoch: Option<u32>,
    },
    /// 0x5D MUSICVOLUME: ease the playing track to volume table index `volume`
    /// over `fade_frames` (research/XiEvents/OpCodes/0x005D.md).
    MusicVolume { volume: u8, fade_frames: u16 },
    /// 0x5C MUSIC: set BGM slot `slot`'s song to `track` and its start volume
    /// to `volume` (the 0x00-0x07 band starts at full, 127; the 0x80-0x87 band
    /// starts at the authored value). The slot indexes retail's `PTR_MusicSongIds`
    /// table, the same table the BGM slot layout reads
    /// (research/XiEvents/OpCodes/0x005C.md).
    MusicSong { slot: u8, track: u16, volume: u8 },
    /// 0x69/0x6A SET/CHANGE sound volume: take the named sound types (the
    /// [`SOUND_TYPE_EFFECT`] family of `mask` bits) to `permille` thousandths of
    /// the player's level over `fade_frames`
    /// (docs/reference-citation-events-scene-cue-contracts.json). 0x69 is an
    /// instant step to 0 or [`SOUND_GAIN_UNITY_PERMILLE`].
    SoundVolume {
        mask: u8,
        permille: u16,
        fade_frames: u16,
    },
    /// 0x7E CHOCOBO/MOUNT: put the target on or off a mount by writing its
    /// `StatusEvent` (research/XiEvents/OpCodes/0x007E.md). `mount_id` is
    /// carried only by the non-chocobo mount cases. The door opcodes and 0xAC
    /// case 1 write the same field: a door status, or 1 for the battle idle.
    Mount {
        target: ActorLookup,
        status_event: u8,
        mount_id: Option<u16>,
    },
    /// 0x7E cases 3 and 6: the chocobo of the [`Self::Mount`] cue before this
    /// one. `race` is 32 plus a colour. `models` are the head, body, hands,
    /// legs and feet words; case 3 has no legs word and leaves it 0.
    ChocoboMount {
        target: ActorLookup,
        race: u8,
        models: [u16; 5],
    },
    /// 0x1F MOVE / 0x5A MOVE2 case 0 on a non-player actor: the task's goal
    /// and the speed it starts with (research/XiEvents/OpCodes/0x001F.md).
    /// This is request metadata, not a position. A scene-attached VM moves the
    /// actor itself and reports each step as [`Self::ActorTransform`]; a
    /// scene-less VM leaves the arrival hold to the host.
    ActorMove {
        actor: ActorLookup,
        goal: EventPosition,
        /// Raw MainSpeed operand of the trigger packet; the host scales it
        /// with [`crate::vm::scene::EVENT_SPEED_SCALE`].
        speed: i32,
        /// Opcode 0x5A (CodeMOVE2) advances height with the planar travel and
        /// measures the arrival over three axes; 0x1F snaps authored height.
        spatial: bool,
    },
    /// The actor's current work transform after a movement step: the position
    /// it has actually reached and its travel heading, never an unvisited
    /// goal. The scene controller's movement step is the only producer.
    ActorTransform {
        actor: ActorLookup,
        position: EventPosition,
    },
    /// 0x37 on a non-player actor: set the event entity's position (teleport,
    /// no hold; research/XiEvents/OpCodes/0x0037.md).
    ActorPlace {
        actor: ActorLookup,
        position: EventPosition,
    },
    /// 0x39 on a non-player actor: set the event entity's facing from its work
    /// operand (research/XiEvents/OpCodes/0x0039.md).
    ActorFace { actor: ActorLookup, heading: i32 },
    /// 0x4B: turn `actor` to the work heading of its operand. The body eases there from its
    /// drawn heading, and 0x70 and 0x76 wait under [`TURN_HOLD_KEY`] until the host reports it there
    /// (docs/event-758-pause-causes-static-implement-d433-w7-20261225.json).
    ActorTurn { actor: ActorLookup, heading: i32 },
    /// 0x4A DTURA, 0x79 lookat case 0 and the motion half of 0x1E
    /// look-and-talk: turn `actor` toward `target`
    /// (research/XiEvents/OpCodes/0x004A.md, 0x0079.md, 0x001E.md).
    ActorLookAt {
        actor: ActorLookup,
        target: ActorLookup,
        /// The work heading the turn gave `actor`; `None` when it gave none, because an actor
        /// is not loaded or both stand on one spot.
        heading: Option<i32>,
        /// Whether an NPC that turns far enough plays its model's turn step. 0x1E does; a 0x4A
        /// turn of an NPC eases without one (docs/event36-op4a-turn-step-reference-implement-084c-w759-20261226.json).
        turn_step: bool,
    },
    /// Stop the routine that `key` names on `actor` (0x50, 0x52), or every routine (0xC1,
    /// `5f 02`, and 0x5E or 0x6B with no key).
    ActorStopAction {
        actor: ActorLookup,
        key: Option<FourCc>,
    },
    /// 0x5E and 0x6B with a key: `key` names `actor`'s idle motion, and the held or looping
    /// motion ends, whichever routine started it. No routine stops. An actor that is not drawn
    /// takes nothing. FFXiMain.dll retail-2026-09 RVA 0xB71E0 / 0xB7070.
    ActorIdleMotion { actor: ActorLookup, key: FourCc },
    /// 0xB5 case 0: set the event entity's display name to `name`, the work
    /// string its operand selects (research/XiEvents/OpCodes/0x00B5.md). That
    /// string is filled by 0xB4 case 0 (an inline literal) or case 1 (the
    /// s2c 0x005D PENDINGSTR table entry its work operand selects).
    EntityName { actor: ActorLookup, name: [u8; 16] },
    /// 0xB6 case 0: set the event entity's NPC model id (the Look word an NPC
    /// spawn carries its model in) to the work value its operand selects. An
    /// event actor the server published with a placeholder model gets its real
    /// one this way. Pilgrim Moogle (Rabao, event 2001) goes from 52 to 82.
    ActorModel { actor: ActorLookup, model: u16 },
    /// 0xB6 case 0x0C: give the event actor the model that a spawn with model kind 6 names,
    /// whose init routine chooses its parts.
    ActorInitializedModel { actor: ActorLookup, model: u16 },
    /// 0xB6 cases 0x0B, 0x0D, 0x0E and 0x16: give the actor a whole look. `face` is the
    /// face word, face * 2 + hair. `equipment` is head, body, hands, legs,
    /// feet, main, sub and ranged. Case 0x16 sets the local player's look and
    /// case 0x0B the event actor's, which has no ranged word. Case 0x0D gives
    /// the event actor a chocobo look: its race is 32 plus a colour, and its
    /// legs, face and weapon words are 0. Case 0x0E is the same with legs. The Ancestry
    /// Moogle preview writes armour words 8 and weapon words 0
    /// (docs/ancestry-moogle-event832-operand-trace-survey-131d-w259-20261206.md).
    ActorLook {
        actor: ActorLookup,
        race: u8,
        face: u8,
        equipment: [u16; 8],
    },
    /// 0xB6 cases 1 to 0x0A: write one word of the look the event actor has. Case 1 is the race.
    /// Cases 2 to 0x0A are face, head, body, hands, legs, feet, main, sub and ranged
    /// (docs/charts/npc-event-opcodes-stepped-over.md).
    ActorLookWord {
        actor: ActorLookup,
        case: u8,
        value: u16,
    },
    /// 0xB6 case 0x11: draw the event actor, a furnishing prop, as the furnishing `model`
    /// (docs/charts/npc-event-opcodes-stepped-over.md).
    ActorFurnishing { actor: ActorLookup, model: u16 },
    /// 0xB6 cases 0x0F and 0x17: draw the actor at `percent` / 100 of its model
    /// size, in place of the size its look selects. Case 0x17 scales the local
    /// player and case 0x0F the event actor.
    ActorScale { actor: ActorLookup, percent: u16 },
    /// 0xB4 case 0x14: set the open map window's view. `x_milli` and
    /// `y_milli` are the view centre's offset from the sheet centre, in
    /// thousandths of a unit of a 512-unit window. `zoom_milli` 1000 shows the
    /// sheet width in the window. `rate_milli` 0 applies at once; `curve` 1 is
    /// linear, 2 eases out and 3 eases in.
    MapView {
        x_milli: i32,
        y_milli: i32,
        zoom_milli: i32,
        rate_milli: i32,
        curve: u8,
    },
    /// 0xB4 cases 0x0A and 0x0B: open the countdown window at `units` of 1/60 s,
    /// or close it with `None`.
    Timer { units: Option<u32> },
    /// 0xB4 case 6: whether the selection window answers itself.
    QueryConfirm(QueryConfirm),
    /// 0xA8 case 0: the zone's map page loads without a window. The client
    /// prints its no-map line when the player lacks that map.
    MapPageLoad { map_id: i32 },
    /// 0xC8 and 0x8D name a signed submap; 0x89 leaves it unspecified.
    MapOpen {
        map_id: i32,
        submap: Option<i16>,
        tutorial: bool,
    },
    /// Event marker slots are independent of their labels. Coordinates are east and north in thousandths of a world unit.
    MapMarker {
        map_id: i32,
        slot: u16,
        x_milli: i32,
        y_milli: i32,
        name: [u8; 16],
    },
    /// 0x8A CLOSE_MAP: close the map window (research/XiEvents/OpCodes/0x008A.md).
    MapClose,
    /// 0x71 cases 0x50 to 0x55: the text roll as it now is, `None` once case 0x51 closed it.
    /// `started` marks the case 0x52 that began its movement
    /// (docs/charts/npc-event-text-roll.md).
    TextRoll {
        roll: Option<TextRoll>,
        started: bool,
    },
    /// 0xB9 cases 0 and 1, and 0xA8: clear an event marker slot's position and
    /// label. Case 0 names the zone and also ends any open event map. Case 1 has
    /// `map_id` `None` and clears the slot on the map that is open.
    MapMarkerRemove { map_id: Option<i32>, slot: u16 },
    /// 0x30: the event's presentation state stays after the event ends, so the
    /// end does not fade a black screen back in
    /// (docs/archanne-event-10007-static-research-20261202.md, Q1).
    PresentationKeep,
    /// 0x91: the animation speed of the executing event actor, the ground speed
    /// its locomotion clip is authored for. It is not the walk speed, and it
    /// holds until the event ends. `speed` is the raw work value; the host scales
    /// it with [`crate::vm::scene::EVENT_ANIMATION_SPEED_SCALE`]
    /// (docs/event-op-91-actor-speed-implement-084c-w76-20261224.json).
    ActorAnimationSpeed { actor: ActorLookup, speed: i32 },
    /// 0x5C sub 0xB1: start the selected song again when its stream stopped
    /// (docs/event-music-research-20261202.md).
    MusicRestart,
}

/// The one text roll of the client.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextRoll {
    /// Picks the text file.
    pub text_id: u16,
    /// The seconds the whole text takes to pass, once case 0x52 started it.
    pub seconds: Option<u32>,
    /// Left, top, right and bottom of the backdrop in percent, as case 0x54 read them.
    pub rect: Option<[i32; 4]>,
    /// The backdrop colour of case 0x55; 0 draws no backdrop.
    pub argb: Option<u32>,
}

impl EventCue {
    pub(crate) fn resolve_event_actor(self, actor: ActorLookup) -> Self {
        self.map_actors(|target| {
            if target.is_event_entity() {
                actor
            } else {
                target
            }
        })
    }

    /// Rewrite every actor lookup this cue carries through `resolve`.
    pub(crate) fn map_actors(self, resolve: impl Fn(ActorLookup) -> ActorLookup) -> Self {
        match self {
            Self::ActorRetention { actor, change } => Self::ActorRetention {
                actor: resolve(actor),
                change,
            },
            Self::ActorMotion {
                actor1,
                actor2,
                key,
            } => Self::ActorMotion {
                actor1: resolve(actor1),
                actor2: resolve(actor2),
                key,
            },
            Self::Emote {
                actor,
                emote_id,
                param,
            } => Self::Emote {
                actor: resolve(actor),
                emote_id,
                param,
            },
            Self::Scheduler {
                dat_id,
                actor1,
                actor2,
                tag,
                duration,
            } => Self::Scheduler {
                dat_id,
                actor1: resolve(actor1),
                actor2: resolve(actor2),
                tag,
                duration,
            },
            Self::ExtScheduler {
                motion,
                actor1,
                actor2,
                key,
            } => Self::ExtScheduler {
                motion,
                actor1: resolve(actor1),
                actor2: resolve(actor2),
                key,
            },
            Self::ZoneScheduler {
                key,
                actor1,
                actor2,
            } => Self::ZoneScheduler {
                key,
                actor1: resolve(actor1),
                actor2: resolve(actor2),
            },
            Self::ActorHide { target, hide } => Self::ActorHide {
                target: resolve(target),
                hide,
            },
            Self::ActorEventField { actor, change } => Self::ActorEventField {
                actor: resolve(actor),
                change: match change {
                    ActorFieldChange::Follow(leader) => ActorFieldChange::Follow(resolve(leader)),
                    other => other,
                },
            },
            Self::ActorFlag { target, flag, set } => Self::ActorFlag {
                target: resolve(target),
                flag,
                set,
            },
            Self::Transpar {
                actor,
                end_alpha,
                duration_frames,
            } => Self::Transpar {
                actor: resolve(actor),
                end_alpha,
                duration_frames,
            },
            Self::Mount {
                target,
                status_event,
                mount_id,
            } => Self::Mount {
                target: resolve(target),
                status_event,
                mount_id,
            },
            Self::ChocoboMount {
                target,
                race,
                models,
            } => Self::ChocoboMount {
                target: resolve(target),
                race,
                models,
            },
            Self::ActorMove {
                actor,
                goal,
                speed,
                spatial,
            } => Self::ActorMove {
                actor: resolve(actor),
                goal,
                speed,
                spatial,
            },
            Self::ActorPlace { actor, position } => Self::ActorPlace {
                actor: resolve(actor),
                position,
            },
            Self::ActorTransform { actor, position } => Self::ActorTransform {
                actor: resolve(actor),
                position,
            },
            Self::ActorFace { actor, heading } => Self::ActorFace {
                actor: resolve(actor),
                heading,
            },
            Self::ActorTurn { actor, heading } => Self::ActorTurn {
                actor: resolve(actor),
                heading,
            },
            Self::ActorLookAt {
                actor,
                target,
                heading,
                turn_step,
            } => Self::ActorLookAt {
                actor: resolve(actor),
                target: resolve(target),
                heading,
                turn_step,
            },
            Self::ActorStopAction { actor, key } => Self::ActorStopAction {
                actor: resolve(actor),
                key,
            },
            Self::ActorIdleMotion { actor, key } => Self::ActorIdleMotion {
                actor: resolve(actor),
                key,
            },
            Self::EntityName { actor, name } => Self::EntityName {
                actor: resolve(actor),
                name,
            },
            Self::ActorModel { actor, model } => Self::ActorModel {
                actor: resolve(actor),
                model,
            },
            Self::ActorInitializedModel { actor, model } => Self::ActorInitializedModel {
                actor: resolve(actor),
                model,
            },
            Self::ActorLook {
                actor,
                race,
                face,
                equipment,
            } => Self::ActorLook {
                actor: resolve(actor),
                race,
                face,
                equipment,
            },
            Self::ActorLookWord { actor, case, value } => Self::ActorLookWord {
                actor: resolve(actor),
                case,
                value,
            },
            Self::ActorFurnishing { actor, model } => Self::ActorFurnishing {
                actor: resolve(actor),
                model,
            },
            Self::ActorScale { actor, percent } => Self::ActorScale {
                actor: resolve(actor),
                percent,
            },
            Self::ActorAnimationSpeed { actor, speed } => Self::ActorAnimationSpeed {
                actor: resolve(actor),
                speed,
            },
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Band bases read back off FFXiMain.dll independently of the consts above:
    // the band-edge tests are only worth running while their expected values
    // come from a second source, so they are pinned here rather than imported.
    const EVENT_MOTION_BASE_0_PINNED: u32 = 32104;
    const EVENT_MOTION_BASE_1_PINNED: u32 = 49135;
    const EVENT_MOTION_BASE_2_PINNED: u32 = 56345;
    const EVENT_MOTION_BASE_3_PINNED: u32 = 59739;
    const EVENT_MOTION_BASE_4_PINNED: u32 = 66339;
    const EVENT_MOTION_BAND_4_PINNED: u32 = 3072;
    const TPC_A_BASE_1_PINNED: u32 = 32712;
    const TPC_B_SET_BASE_1_PINNED: u32 = 32782;
    const TPC_B_CLEAR_BASE_1_PINNED: u32 = 32852;
    const TPC_A_BASE_2_PINNED: u32 = 61241;
    const TPC_B_SET_BASE_2_PINNED: u32 = 61311;
    const TPC_B_CLEAR_BASE_2_PINNED: u32 = 61381;
    const TPC_A_BASE_3_PINNED: u32 = 87825;
    const TPC_B_SET_BASE_3_PINNED: u32 = 87895;
    const TPC_B_CLEAR_BASE_3_PINNED: u32 = 87965;
    const TPC_A_BASE_4_PINNED: u32 = 102239;
    const TPC_B_SET_BASE_4_PINNED: u32 = 102309;
    const TPC_B_CLEAR_BASE_4_PINNED: u32 = 102379;
    // The fold offsets of FUNC_DatIdHelper stay literal here: the band-edge
    // tests only prove band selection while the offsets come from a second
    // source (research/XiEvents/OpCodes/0x0045.md).
    const MID_BAND_OFFSET_PINNED: i32 = 25937;
    const HIGH_BAND_OFFSET_PINNED: i32 = 39643;
    const TOP_BAND_OFFSET_PINNED: i32 = 77797;

    /// The fade pair's DAT id is the one the 0x45 base plus its authored work
    /// operand resolves to; both consts must keep agreeing.
    #[test]
    fn fade_scheduler_dat_id_is_the_base_plus_its_authored_operand() {
        const FADE_WORK_OPERAND: i32 = 200;
        assert_eq!(
            SCHEDULER_DAT_ID_BASE as i32 + dat_id_helper(FADE_WORK_OPERAND),
            SCHEDULER_FADE_DAT_ID as i32
        );
    }

    #[test]
    fn fade_tags_are_the_authored_ascii_fourccs() {
        assert_eq!(&SCHEDULER_TAG_FADE_OUT, b"fdo0");
        assert_eq!(&SCHEDULER_TAG_FADE_IN, b"fdi0");
        for tag in [SCHEDULER_TAG_FADE_OUT, SCHEDULER_TAG_FADE_IN] {
            assert!(tag.iter().all(|b| (0x20..0x7F).contains(b)), "{tag:?}");
        }
    }

    #[test]
    fn dat_id_helper_folds_at_its_band_edges() {
        assert_eq!(dat_id_helper(0), 0);
        assert_eq!(dat_id_helper(299), 299);
        assert_eq!(dat_id_helper(300), 300 + MID_BAND_OFFSET_PINNED);
        assert_eq!(dat_id_helper(599), 599 + MID_BAND_OFFSET_PINNED);
        assert_eq!(dat_id_helper(600), 600 + HIGH_BAND_OFFSET_PINNED);
        assert_eq!(dat_id_helper(899), 899 + HIGH_BAND_OFFSET_PINNED);
        assert_eq!(dat_id_helper(900), 900 + TOP_BAND_OFFSET_PINNED);
    }

    /// Each band edge lands on the next base exactly once; the value just
    /// below an edge stays in the current band.
    #[test]
    fn event_motion_dat_id_picks_its_base_at_each_band_edge() {
        let band_4 = EVENT_MOTION_BAND_4_PINNED;
        assert_eq!(event_motion_dat_id(0), EVENT_MOTION_BASE_0_PINNED);
        assert_eq!(event_motion_dat_id(511), EVENT_MOTION_BASE_0_PINNED + 511);
        assert_eq!(event_motion_dat_id(512), EVENT_MOTION_BASE_1_PINNED + 512);
        assert_eq!(event_motion_dat_id(1023), EVENT_MOTION_BASE_1_PINNED + 1023);
        assert_eq!(event_motion_dat_id(1024), EVENT_MOTION_BASE_2_PINNED + 1024);
        assert_eq!(event_motion_dat_id(2047), EVENT_MOTION_BASE_2_PINNED + 2047);
        assert_eq!(event_motion_dat_id(2048), EVENT_MOTION_BASE_3_PINNED + 2048);
        assert_eq!(event_motion_dat_id(3071), EVENT_MOTION_BASE_3_PINNED + 3071);
        assert_eq!(
            event_motion_dat_id(band_4 as i32),
            EVENT_MOTION_BASE_4_PINNED + band_4
        );
    }

    /// Each band edge lands on the next base exactly once; the value just
    /// below an edge stays in the current band; a negative operand is a huge
    /// unsigned package, out of range.
    #[test]
    fn tpc_motion_packages_picks_its_base_at_each_band_edge() {
        assert_eq!(
            tpc_motion_packages(0),
            Some(TpcMotionPackages {
                a: TPC_A_BASE_1_PINNED,
                b_set: TPC_B_SET_BASE_1_PINNED,
                b_clear: TPC_B_CLEAR_BASE_1_PINNED,
            })
        );
        assert_eq!(
            tpc_motion_packages(0x45),
            Some(TpcMotionPackages {
                a: TPC_A_BASE_1_PINNED + 0x45,
                b_set: TPC_B_SET_BASE_1_PINNED + 0x45,
                b_clear: TPC_B_CLEAR_BASE_1_PINNED + 0x45,
            })
        );
        assert_eq!(
            tpc_motion_packages(0x46),
            Some(TpcMotionPackages {
                a: TPC_A_BASE_2_PINNED,
                b_set: TPC_B_SET_BASE_2_PINNED,
                b_clear: TPC_B_CLEAR_BASE_2_PINNED,
            })
        );
        assert_eq!(
            tpc_motion_packages(0x8B),
            Some(TpcMotionPackages {
                a: TPC_A_BASE_2_PINNED + 0x45,
                b_set: TPC_B_SET_BASE_2_PINNED + 0x45,
                b_clear: TPC_B_CLEAR_BASE_2_PINNED + 0x45,
            })
        );
        assert_eq!(
            tpc_motion_packages(0x8C),
            Some(TpcMotionPackages {
                a: TPC_A_BASE_3_PINNED,
                b_set: TPC_B_SET_BASE_3_PINNED,
                b_clear: TPC_B_CLEAR_BASE_3_PINNED,
            })
        );
        assert_eq!(
            tpc_motion_packages(0xD1),
            Some(TpcMotionPackages {
                a: TPC_A_BASE_3_PINNED + 0x45,
                b_set: TPC_B_SET_BASE_3_PINNED + 0x45,
                b_clear: TPC_B_CLEAR_BASE_3_PINNED + 0x45,
            })
        );
        assert_eq!(
            tpc_motion_packages(0xD2),
            Some(TpcMotionPackages {
                a: TPC_A_BASE_4_PINNED,
                b_set: TPC_B_SET_BASE_4_PINNED,
                b_clear: TPC_B_CLEAR_BASE_4_PINNED,
            })
        );
        assert_eq!(
            tpc_motion_packages(0x117),
            Some(TpcMotionPackages {
                a: TPC_A_BASE_4_PINNED + 0x45,
                b_set: TPC_B_SET_BASE_4_PINNED + 0x45,
                b_clear: TPC_B_CLEAR_BASE_4_PINNED + 0x45,
            })
        );
        assert_eq!(tpc_motion_packages(0x118), None);
        assert_eq!(tpc_motion_packages(0x118 + 1), None);
        assert_eq!(tpc_motion_packages(-1), None);
    }

    /// Packages 20 (the Sandy opening scene) and 12, cross-checked against
    /// the install's DATs: 32732 holds tlk0 + thk1, 32724 holds kka0.
    #[test]
    fn tpc_motion_packages_hits_the_retail_anchors() {
        assert_eq!(
            tpc_motion_packages(20),
            Some(TpcMotionPackages {
                a: 32732,
                b_set: 32802,
                b_clear: 32872,
            })
        );
        assert_eq!(
            tpc_motion_packages(12),
            Some(TpcMotionPackages {
                a: 32724,
                b_set: 32794,
                b_clear: 32864,
            })
        );
    }

    #[test]
    fn tpc_b_for_waist_follows_the_retail_flag_rule() {
        let pkgs = tpc_motion_packages(20).unwrap();
        assert_eq!(
            tpc_b_for_waist(pkgs.b_set, pkgs.b_clear, 1),
            Some(pkgs.b_set)
        );
        assert_eq!(
            tpc_b_for_waist(pkgs.b_set, pkgs.b_clear, 2),
            Some(pkgs.b_clear)
        );
        assert_eq!(
            tpc_b_for_waist(pkgs.b_set, pkgs.b_clear, 0x7F),
            Some(pkgs.b_clear)
        );
        assert_eq!(tpc_b_for_waist(pkgs.b_set, pkgs.b_clear, 0), None);
        assert_eq!(tpc_b_for_waist(pkgs.b_set, pkgs.b_clear, 0x80), None);
        assert_eq!(tpc_b_for_waist(pkgs.b_set, pkgs.b_clear, 0xFF), None);
    }

    #[test]
    fn actor_lookup_separates_the_player_the_event_entity_and_server_ids() {
        assert!(ActorLookup::LOCAL_PLAYER.is_local_player());
        assert!(!ActorLookup::LOCAL_PLAYER.is_event_entity());
        assert!(ActorLookup(LOOKUP_LOCAL_PLAYER_A).is_local_player());
        assert!(ActorLookup(LOOKUP_LOCAL_PLAYER_C).is_local_player());

        assert!(ActorLookup::EVENT_ENTITY.is_event_entity());
        assert!(!ActorLookup::EVENT_ENTITY.is_local_player());
        assert_eq!(ActorLookup::EVENT_ENTITY.server_id(), None);

        let npc = ActorLookup(0x010E_6032);
        assert_eq!(npc.server_id(), Some(0x010E_6032));
        assert_eq!(npc.target_index(), Some(0x032));
        assert!(!npc.is_local_player() && !npc.is_event_entity());

        // A roster member with a player id stays a literal id, not the owner fallback.
        let member = ActorLookup::member(15);
        assert_eq!(member.server_id(), Some(15));
        assert!(!member.is_event_entity() && !member.is_local_player());
        assert_eq!(ActorLookup::member(0x010E_6032), npc);

        // No high byte and not reserved: the default handler's fallback.
        assert!(ActorLookup(0x0000_0042).is_event_entity());

        assert!(!ActorLookup::ZONE.is_local_player());
        assert!(!ActorLookup::ZONE.is_event_entity());
    }
}
