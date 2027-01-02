mod completion;
use completion::{CompletionPhase, EventCompletion};
mod map_load;
use map_load::ActorPass;

mod recipe;
pub use recipe::{RecipeReply, RecipeRequest};
mod world_pass;
pub use world_pass::{WorldPassReply, WorldPassRequest};
mod actor_state;
use actor_state::{LOADED_ROUTINE_OPERANDS, ROUTINE_OPERANDS};
mod chocobet;
mod race_data;
mod ranking;
pub use chocobet::{ChocobetKind, ChocobetWindow};
pub use ranking::{RankingEntry, RankingReply, RankingRequest, RankingView};
mod model_load;
mod motion_load;
mod routine_start;
mod routine_timer;
pub use model_load::{ModelRequest, ModelResidency};
pub use motion_load::MotionResidency;
mod event_timer;
mod event_work;
mod text_roll;
pub use event_work::EventWork;

pub mod scene;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use ffxi_dat::dmsg::TextPlacement;
use ffxi_dat::event_dat::EventBlock;

use crate::cancel_enable::CancelEnable;
use crate::cue::{
    dat_id_helper, event_motion_dat_id, is_routine_hold_key, scheduler_twin_base,
    tpc_motion_packages, ActorFieldChange, ActorLookup, EventActorFlag, EventCue,
    ExtSchedulerMotion, FourCc, QueryConfirm, TextRoll, EMOTE_ANIMATION_KEY,
    LOCAL_PLAYER_SCHEDULER_DAT_ID_BASE, MAGIC_DAT_ID_BASE, MAGIC_ROUTINE_TAG, MAP_CLOSE_HOLD_KEY,
    MOUNT_HOLD_KEY, MUSIC_VOLUME_MAX, NO_ACTION_KEY, SCHEDULER_DAT_ID_BASE,
    SCHEDULER_DURATION_FROM_DAT, SOUND_GAIN_UNITY_PERMILLE, SOUND_TYPE_SPECIAL_CHAT,
    STATUS_EVENT_CHOCOBO, STATUS_EVENT_DOOR_CLOSE, STATUS_EVENT_DOOR_CLOSE2,
    STATUS_EVENT_DOOR_OPEN, STATUS_EVENT_DOOR_OPEN2, STATUS_EVENT_IDLE, STATUS_EVENT_MOTION_BASE,
    STATUS_EVENT_MOUNT, TEXT_ROLL_HOLD_KEY, TURN_HOLD_KEY,
};
use crate::opcode_meta::{
    OPCODE_META, OP_B7, OP_ENTITYSPEED, OP_EVENTPOSSET, OP_ITEMINFO, OP_LOADROOM, OP_LOOKSET,
    OP_MENU, OP_MOGHOUSE_VISIT, OP_MOVE, OP_NAMESET, OP_RENDERFLAG, OP_REQRESET, OP_STATUSSET,
    OP_STRINGOPS, OP_SUB60, OP_SUBSCHED, OP_WINDOW,
};
use crate::server_cancel::{ServerCancel, ServerCancelOutcome};

/// A message the VM asked to display: dialog string `message_id` from the zone
/// dialog DAT ([`ffxi_dat::dmsg::StringDat`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventMessage {
    pub message_id: u32,
    /// Entity whose name prefixes the line — retail's `EventMessDecodePutMoute`
    /// name argument, `MESCASNAMEINDEX`/`MESTARNAMEINDEX`. `None` for the
    /// speakerless message opcodes, which print through `EventMessDecodePut`
    /// with no name (research/XiEvents/OpCodes/0x0048.md, 0x0049.md).
    /// Contract observed (static): docs/reference-citation-events-vm-contracts.json.
    pub speaker_index: Option<u16>,
    /// Set by 0x48, the one message opcode the reference prints as narration
    /// (chat mode 0x97, logged as 190) instead of dialogue (0x96, logged as
    /// 152). A line with no name is not narration by that alone: 0x49 prints
    /// unnamed dialogue.
    pub narration: bool,
    /// The event's numeric parameters (`num[8]` from the 0x33/0x34 trigger
    /// packet), consumed by the dialog string's parameterized control codes:
    /// `{Num:N}` prints `params[N]`, `{Choice:N}[a/b/…]` selects alternative
    /// `params[N]`. Empty for a 0x32 trigger (it carries no parameters).
    pub params: Vec<i32>,
    /// The event's message position when the line opened.
    pub position: MessagePosition,
}

/// The position 0x67 set for event message lines, shared by the event's tasks.
/// A line's own `0x02`/`0x03` codes override it from that line on; the runner
/// reads those from the string table and `serial` tells it whether a later
/// 0x67 or 0x68 replaced them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MessagePosition {
    /// The last 0x67 operands; `None` before the first and after 0x68.
    pub placement: Option<TextPlacement>,
    /// Counts the clears and writes: 0x67, 0x68 and event end.
    pub serial: u32,
}

impl MessagePosition {
    fn set(&mut self, placement: Option<TextPlacement>) {
        self.placement = placement;
        self.serial = self.serial.wrapping_add(1);
    }
}

/// A choice menu the VM asked to present (0x24 QUERY). The selectable options
/// live inside dialog string `message_id` (split on its selection control
/// codes); `default_index` is the initial cursor. The host renders it and feeds
/// the result back via [`EventVm::select_choice`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventChoice {
    pub message_id: u32,
    pub speaker_index: u16,
    pub default_index: u32,
    /// Event numeric parameters — see [`EventMessage::params`].
    pub params: Vec<i32>,
    /// Bit n hides option n, counted from zero in message order. A hidden
    /// option keeps its index: the answer is always the original index.
    pub hide_mask: u32,
    /// Set by a map query (0xD4 case 0): the host previews the marker of the
    /// option under the cursor and hides the preview on a row without one.
    pub map_preview: bool,
    /// The map marker of each option that has one, by original option index.
    pub map_rows: Vec<(u8, MapMarkerRef)>,
    /// The item of each option that has one, by original option index. Only
    /// an item-aware query (0xD4 case 2) carries them: the host shows the
    /// item under the cursor in a help window above the menu.
    pub item_rows: Vec<(u8, ItemRow)>,
}

/// The item a 0xD4 row instruction gives a query row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemRow {
    pub item: u16,
    /// The item data of cases 4 and 5, which the help window decodes as it does a held item's.
    pub data: Option<ItemRowData>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemRowData {
    /// The leading extdata bytes of the item.
    pub extdata: [u8; ITEM_ROW_WORDS * 4],
    /// Case 5: the help window opens at its augment page.
    pub opens_at_augments: bool,
}

/// The 32-bit operands that hold the item data of 0xD4 cases 4 and 5.
const ITEM_ROW_WORDS: usize = 3;
/// The first half-word of item data that stands for none.
const NO_ITEM_DATA: [u8; 2] = [0xFF; 2];

/// Which reply a 0x71 text-input window collects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventTextInputKind {
    /// 0x71 cases 0x10 and 0x12: the poll (0x11/0x13) writes the reply's
    /// leading integer, as C `atoi` reads it, to a work slot.
    Number,
    /// 0x71 cases 0x00, 0x30 and 0x32: the reply is text. Case 0x01 sends it
    /// as c2s 0x060 PASSWARDS; case 0x31 copies it to a work string.
    Text,
}

/// The zone window 0xCC case 0x10 opens: the event's two filter operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaPicker {
    /// Ordinary mode lists a zone whose size is at least this.
    pub size: i32,
    /// Lists the zones that have a Belligerency cap, and ignores `size`.
    pub belligerency: bool,
}

/// The pick in a 0x71 0x40 list window: the three words 0x71 0x41 stores for
/// the script. A window closed without a pick stores the zero default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ListSelection {
    /// The chosen entry's list slot. The text code `7F 81` names the linkshell
    /// through it.
    pub slot: u8,
    /// The chosen entry's linkshell group id; the script branches on it being
    /// non-zero.
    pub group_id: u32,
    /// The chosen entry's attribute word, which the script splits.
    pub attributes: u32,
}

/// An open event text-input window (0x71). The host shows an input bar and
/// answers with [`EventVm::submit_text_input`]. The reference keeps one window
/// and one 16-byte reply buffer for the whole client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventTextInput {
    /// What the reply feeds.
    pub kind: EventTextInputKind,
    /// The window type selects the prompt label. Cases 0x10 and 0x12 pass the
    /// work operand +2 plus one; case 0x00 passes -1, stored as 0; cases 0x30
    /// and 0x32 pass the work operand +2 plus three.
    pub window: i32,
    /// The most characters the player may type: 8 for case 0x10, the work
    /// operand +4 for cases 0x12 and 0x32, and 16 for cases 0x00 and 0x30.
    pub max_len: i32,
}

/// A map marker named by an event: its category (0 is Home Point) and its id
/// inside that category (docs/event-map-query-observations.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapMarkerRef {
    pub category: u16,
    pub id: u16,
}

/// What a 0xD4 row-slot instruction wrote for one option row. Each write
/// replaces the slot's whole descriptor (docs/event-map-query-observations.md
/// R3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuerySlot {
    /// Case 1: a map marker for the map query's preview.
    Marker(MapMarkerRef),
    /// Cases 3 to 5: an item for the item-aware query's help window.
    Item(ItemRow),
}

/// The item word that hides the item-aware query's help window.
const NO_ITEM: u16 = 0xFFFF;

/// Native request metadata retained until acknowledgement.
/// Submission belongs to the scene-action transport bridge.
/// Existing wire history: research/XiPackets/world/client/0x005B and 0x005C.
#[derive(Debug, Clone, PartialEq)]
pub enum PendingTag {
    /// `FUNC_SendPendingTag`: the client returns `Work_Zone[1]` as the 0x05B
    /// `EndPara` (research/XiPackets/world/client/0x005B).
    SendTag {
        end_para: u32,
    },
    /// `FUNC_SendPendingXzyTag`: the opcode-scaled position values and the
    /// heading already on the wire's 0..=255 scale. The opcode scales its
    /// work-slot raw values to radians (research/XiEvents/OpCodes/0x0047.md);
    /// LSB stores the c2s `dir` byte into `position_t.rotation`, whose
    /// documented radian conversion is `radianToRotation`
    /// (vendor/server/src/common/mmo.h, vendor/server/src/common/utils.cpp),
    /// so the tag carries the converted byte rather than the float.
    /// `end_para` is Work_Zone[1] at send time: the c2s packet's EndPara field
    /// (research/XiPackets/world/client/0x005C) and the server's OnEventUpdate
    /// result (vendor/server/src/map/packets/c2s/0x05c_eventendxzy.cpp).
    SendXzy {
        x: f32,
        y: f32,
        z: f32,
        dir: u8,
        end_para: u32,
    },
    // vendor/server/src/map/packets/s2c/0x0bf_registration.h GP_SERV_COMMAND_REGISTRATION.
    Registration {
        end_para: u32,
    },
    /// `FUNC_gcZoneSendQueSearch(0xEB)`: the header-only 0x0EB REQSUBMAPNUM
    /// request the 0xA6 case 0 sends; the 0x10E s2c's MapNum is its answer,
    /// and the server answers nothing when the char is not npc-locked, so the
    /// session cancels an unanswered request after its deadline
    /// (research/XiEvents/OpCodes/0x00A6.md;
    /// vendor/server/src/map/packets/c2s/0x0eb_reqsubmapnum.cpp).
    SubMapNum,
}

/// Outcome of running the VM until it next needs the host (one `XiEvent::EventIdle`
/// tick: opcodes execute until `RetFlag`). Not `Eq`: [`PendingTag::SendXzy`]
/// carries floats.
#[derive(Debug, Clone, PartialEq)]
pub enum StepResult {
    /// A legacy message family opened a frame or reached its message poll.
    /// MESSAGE publications use [`EventVm::take_message_publications`] independently of this result.
    /// The host displays the frame, then calls
    /// [`EventVm::dismiss_message`] + [`EventVm::step`].
    AwaitMessage(EventMessage),
    /// MESWAIT reached with no fresh message (a dialog is still open).
    AwaitMessageAck,
    /// A choice menu was presented (0x24) and the VM is blocked on QUERYWAIT
    /// (0x25). The host renders it, then calls [`EventVm::select_choice`] + step.
    AwaitChoice(EventChoice),
    /// A standalone task retired, or a controller reached completion eligibility.
    /// Hosts must check [`EventVm::completion_result`] before projecting event completion.
    Done,
    /// No actor task remains, and global completion is not yet eligible.
    Idle,
    /// The event was force-cancelled (MESWAIT saw an invalid open state).
    Cancelled,
    /// An opcode the VM does not implement and cannot safely skip (a jump, a
    /// yielding opcode, or a player-input poll it cannot answer — see
    /// [`crate::opcode_meta::is_input_wait`]); execution stops rather than
    /// desyncing `ExecPointer` or inventing the answer.
    Unimplemented(u8),
    /// The step burned [`OPCODE_BUDGET_PER_STEP`] without reaching a yield: a
    /// loop whose condition only an unmodelled opcode would have moved. The
    /// payload is whatever the VM was sitting on when the budget ran out, *not*
    /// a refusal — it names no work. Hosts treat this exactly like
    /// [`StepResult::Unimplemented`]; it is split off so the corpus sweep can
    /// rank real refusals without these drowning them (kuluu-cjct).
    Spun(u8),
    /// Yielded until another update; [`EventVm::park`] identifies the reason.
    /// For timed waits, the host runs its clock into [`EventVm::tick`]
    /// and steps again. Pure timers yield here, as do the WAIT* scheduler holds
    /// while a host-armed, DAT-bounded action still has frames left; those holds
    /// are bounded by the routine's authored length, so they cannot hang.
    Waiting,
    /// Execution is waiting for pending-request acknowledgement.
    /// Commands use [`EventVm::take_scene_actions`]; this result must not trigger submission.
    AwaitServerAck(PendingTag),
}

/// Why the VM is not advancing right now, for the host's liveness check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Park {
    /// Running, or ended.
    None,
    /// A frame is displayed and waits on the player; never stale.
    Frame,
    /// A timed wait driven by host updates.
    TimedWait,
    /// A completed interpreter update; the next dispatch can continue without a clock.
    Yield,
    /// A scheduler/move hold the host must release when the action finishes.
    Hold,
    /// A pending tag awaiting the s2c ack.
    ServerAck,
    /// A scene task sent a 0x47 position. The poll advances only when the server's
    /// position reply and release have both arrived, and it has no time limit
    /// (docs/event-motion-projection-observations.json).
    PositionReply,
    /// A full return stack yields without ending the task or advancing its PC.
    /// Repeated updates must not turn this baseline yield into a timeout.
    CallStackFull,
    /// Request admission and status waits preserve their state across repeated updates.
    RequestWait,
    /// An active event awaits an external completion request or completion-phase progress.
    EventCompletion,
    /// Parked with nothing that can move it (a yield-forever, an unmodelled poll).
    Dead,
}

pub(crate) const OP_END: u8 = 0x00;
const OP_GOTO: u8 = 0x01;
const OP_IF: u8 = 0x02;
pub(crate) const OP_GET_STORE: u8 = 0x03;
const OP_SET_ONE: u8 = 0x05;
const OP_SET_ZERO: u8 = 0x06;
const OP_ADD: u8 = 0x07;
const OP_SUB: u8 = 0x08;
const OP_BIT_SET: u8 = 0x09;
const OP_BIT_CLEAR: u8 = 0x0A;
const OP_INC: u8 = 0x0B;
const OP_DEC: u8 = 0x0C;
const OP_AND: u8 = 0x0D;
const OP_OR: u8 = 0x0E;
const OP_XOR: u8 = 0x0F;
const OP_SHL: u8 = 0x10;
const OP_SHR: u8 = 0x11;
const OP_RAND: u8 = 0x12;
const OP_RAND_BELOW: u8 = 0x13;
/// Highest value of the event random numbers.
const EVENT_RAND_MAX: i32 = 0x7FFF;
const OP_ATAN2: u8 = 0x18;
/// 0x18 result units per radian. A half turn is 4096 units, twice the scale
/// of the 0x16 and 0x17 angles.
const ATAN2_UNITS_PER_RADIAN: f64 = 4096.0 * 0.318_319_26;
const OP_DISTANCE_2D: u8 = 0x64;
const OP_SIN: u8 = 0x16;
const OP_COS: u8 = 0x17;
/// Radians per angle unit of 0x16 and 0x17, 4096 units to a turn: the single
/// precision constant the reference's two handlers multiply by.
const EVENT_ANGLE_RADIANS: f32 = 0.001_533_935_5;
const OP_MUL: u8 = 0x14;
const OP_DIV: u8 = 0x15;
const OP_SWAP: u8 = 0x19;
const OP_BITARRAY_SET: u8 = 0x3C;
const OP_BITARRAY_CLEAR: u8 = 0x3D;
const OP_MOD: u8 = 0x3F;
pub(crate) const OP_WAIT: u8 = 0x1C;
const OP_JUMP: u8 = 0x1A;
const OP_RETURN: u8 = 0x1B;
pub(crate) const OP_MESSAGE: u8 = 0x1D;
const OP_MESSAGE_ACTOR: u8 = 0x2B;
const OP_MESSAGE_UNNAMED: u8 = 0x48;
const OP_MESSAGE_UNNAMED_ACTOR: u8 = 0x49;
const OP_MESSAGE_ACTOR_PAIR: u8 = 0xB0;
const OP_EXECEND: u8 = 0x21;
const OP_EVENT_HIDE_SELF: u8 = 0x22;
const OP_LOCAL_MODE: u8 = 0x38;
// 0x0038 keeps its operand's low word and forces 0x2000 into it
// (docs/event-other-pc-visibility-survey-8d0c-w123-20261209.json,
// "reference_rule").
const LOCAL_MODE_WORD_MASK: u32 = 0xFFFF;
const LOCAL_MODE_FORCED_BIT: u16 = 0x2000;
pub(crate) const OP_MESWAIT: u8 = 0x23;
// 0x42 clears CliEventCancelSetData/CliEventCancelFlag and 0x2E sets them:
// whether ESC may cancel this event. Cutscenes that lock you in disarm it in
// the prologue (event 503's master block runs 0x42 as its second opcode);
// interactive beats re-arm it (research/XiEvents/OpCodes/0x0042.md, 0x002E.md).
const OP_CANCEL_DISARM: u8 = 0x42;
const OP_CANCEL_ARM: u8 = 0x2E;
/// 0x30 keeps the cancel enable across the end of the event.
const OP_CANCEL_KEEP: u8 = 0x30;
pub(crate) const OP_QUERY: u8 = 0x24;
pub(crate) const OP_QUERYWAIT: u8 = 0x25;
const OP_REQSET: u8 = 0x27;
const OP_REQSET_CHECKED: u8 = 0x28;
const OP_REQSET_PRIORITY: u8 = 0x29;
const OP_REQWAIT: u8 = 0x2A;
const OP_LOADEXTSCHEDULER: u8 = 0x5B;
const OP_LOADEXTSCHEDULER2: u8 = 0x66;
const OP_SCHEDULOR: u8 = 0x2C;
const OP_MAPSCHEDULOR: u8 = 0x2D;
const OP_LOADEVENTSCHEDULER2: u8 = 0x45;
const OP_MAGICSCHEDULOR: u8 = 0x73;
// The 0x45 scheduler twins: same layout and cue, each on its own DAT base
// (research/XiEvents/OpCodes/0x0062.md and kin).
const OP_SCHED_TWIN_62: u8 = 0x62;
const OP_SCHED_TWIN_9F: u8 = 0x9F;
const OP_SCHED_TWIN_BB: u8 = 0xBB;
const OP_SCHED_TWIN_C5: u8 = 0xC5;
const OP_SCHED_TWIN_CD: u8 = 0xCD;
const OP_SCHED_TWIN_D0: u8 = 0xD0;
const OP_SCHED_TWIN_D5: u8 = 0xD5;
// The 0x73 twin: the spell cast with a case byte, wider than 0x73 by that
// byte (research/XiEvents/OpCodes/0x00C4.md).
const OP_MAGIC_TWIN: u8 = 0xC4;
const OP_ACTOR_EFFECT: u8 = 0xAD;
const OP_ACTOR_ROTATION: u8 = 0xD8;
const OP_SOUND_LIMIT: u8 = 0xD9;
/// `<n> <ws> <v>`: writes work string ws and value v to event name slot n.
const OP_NAME_SLOT: u8 = 0xC3;
/// Event name slots, one table for the client.
pub const NAME_SLOTS: usize = 8;
// The end-scheduler family: kill the tag-named action on actor1, actor2
// riding along (research/XiEvents/OpCodes/0x0050.md, 0x0051.md, 0x0052.md).
// 0x50/0x51 are 13 bytes; 0x52 and its seven twins are 15.
const OP_ENDSCHEDULOR: u8 = 0x50;
const OP_ENDMAPSCHEDULOR: u8 = 0x51;
const OP_ENDLOADSCHEDULER_MAIN: u8 = 0x52;
const OP_ENDLOADSCHED_TWIN_A1: u8 = 0xA1;
const OP_ENDLOADSCHED_TWIN_A3: u8 = 0xA3;
const OP_ENDLOADSCHED_TWIN_BD: u8 = 0xBD;
const OP_ENDLOADSCHED_TWIN_C7: u8 = 0xC7;
const OP_ENDLOADSCHED_TWIN_CF: u8 = 0xCF;
const OP_ENDLOADSCHED_TWIN_D2: u8 = 0xD2;
const OP_ENDLOADSCHED_TWIN_D7: u8 = 0xD7;
// The local-player scheduler (rank-up animations): work at +1, both actors the
// player, the `main` routine (research/XiEvents/OpCodes/0x007D.md).
const OP_LOCAL_PLAYER_SCHEDULER: u8 = 0x7D;
// Non-scene NPC choreography: the same cues the scene path (vm/scene.rs) emits
// when the event carries scene data. 0x1F itself is the sub-byte `OP_MOVE`.
const OP_MAIN_SPEED: u8 = 0x32;
const OP_ANIMATION_SPEED: u8 = 0x91;
const ANIMATION_SPEED_OFS: usize = 1;
// research/XiEvents/OpCodes/0x0031.md CodeSMOVE requires player movement and MoveTime support.
const OP_SMOVE: u8 = 0x31;
// 0xDA stores the event-data provider's entry 67 through the operand at +1
// (docs/event-dispatch-control-observations.json, opcode_da_retrial). The
// entry's gameplay meaning is not established, so it is named by number.
const OP_DA: u8 = 0xDA;
const OP_DA_PROVIDER_ENTRY: u8 = 67;
const OP_DA_MISSING: u32 = 0xFFFF_FFFF;
// 0x72 GETWEATHER: read the global forecast table into Work_Zone[2..5).
// Sub-byte: mode 0 is 4 bytes, mode 1 is 6 (research/XiEvents/OpCodes/0x0072.md).
const OP_GETWEATHER: u8 = 0x72;
// 0x82 RANGE_RECT: hit-test the event entity against the zone range rect named
// by the u32 at +1; a hit advances 7, a miss jumps to the u16 at +5
// (research/XiEvents/OpCodes/0x0082.md).
const OP_RANGE_RECT: u8 = 0x82;
const OP_FRIENDPASS_87: u8 = 0x87;
const OP_FRIENDPASS_88: u8 = 0x88;
const OP_RECIPE: u8 = 0x8C;
// 0xD4 MAP_QUERY: case 0 runs the 0x24 query helper and opens the current
// zone's map (type 6), parking on the answer; case 2 runs the helper without
// the map; cases 1/3/4/5 copy into the client's query window, which has no
// kuluu counterpart, so they advance by their width
// (research/XiEvents/OpCodes/0x00D4.md).
const OP_MAP_QUERY: u8 = 0xD4;
// 0xA7 waits on the server's response to the client's request: case 0 sends
// the pending tag (EndPara = Work_Zone[1]) and case 1 writes the result the
// ack carried into its work slot (research/XiEvents/OpCodes/0x00A7.md).
const OP_A7_WAIT: u8 = 0xA7;
// 0xA6 requests the event's sub-map number: case 0 sends the header-only
// 0x0EB REQSUBMAPNUM and holds on the 0x10E answer, case 1 yields until it
// lands, and case 2 writes the answered MapNum into its work slot
// (research/XiEvents/OpCodes/0x00A6.md).
const OP_A6_SUBMAP: u8 = 0xA6;
// 0xB2: mode 0 is a timed wait (WaitTime from work slot 1, +4 on expiry);
// mode 1 requests delivery mode (the 0x04D PBX open, +2 on the 0x04B ack)
// (research/XiEvents/OpCodes/0x00B2.md).
const OP_B2_DELIVERY: u8 = 0xB2;
const OP_RANKING: u8 = 0xB3;
const OP_SET_FACING: u8 = 0x39;
const OP_YAW: u8 = 0x4B;
const OP_SET_EVENT_POS: u8 = 0x36;
const OP_SET_ACTOR_POS: u8 = 0xBA;
// 0x0020: writes retail's CliEventUcFlag — the player-control lock
// (research/XiEvents/OpCodes/0x0020.md).
// Contract observed (static): docs/reference-citation-events-vm-contracts.json.
const OP_PLAYER_CONTROL: u8 = 0x20;
const OP_DEFCAMERA: u8 = 0x46;
const OP_EVENTHIDE: u8 = 0x4E;
const OP_EVENT_FLAG_SNAP_HOLD: u8 = 0x33;
const OP_ACTOR_FLAG_A: u8 = 0x92;
const OP_ACTOR_FLAG_B: u8 = 0x94;
/// 0x93: open the event's item-information card for the work operand's item
/// id, or close it when the id is 0 (docs/limbus-furnace-event-params-20261203.md).
const OP_ITEM_CARD: u8 = 0x93;
/// 0x93's single work operand: the item id.
const ITEM_CARD_WORK_OFS: usize = 1;
/// 0xCC cases 0, 1 and 3 share the 0x93 card; their item id is at +2.
const ITEMINFO_ITEM_OFS: usize = 2;
/// 0xCC cases 0x10 and 0x11: the zone window and its wait, both read from the
/// handler at FFXiMain.dll 0x100b9d90
/// (docs/leftover-cause-specs-implement-8d80-w19-20261223.json).
const ITEMINFO_AREA_OPEN: u8 = 0x10;
const ITEMINFO_AREA_WAIT: u8 = 0x11;
/// 0xCC case 0x20: the key item examine page. Its operand is the key item id at +2.
const ITEMINFO_KEY_ITEM: u8 = 0x20;
const AREA_SIZE_OFS: usize = 2;
const AREA_MODE_OFS: usize = 4;
const AREA_RESULT_OFS: usize = 2;
const OP_ACTOR_FLAG_2F: u8 = 0x2F;
const OP_ACTOR_FLAG_61: u8 = 0x61;
const OP_ACTOR_FLAG_7C: u8 = 0x7C;
const OP_ACTOR_MODEL_REBUILD: u8 = 0x84;
const OP_ACTOR_FLAG_86: u8 = 0x86;
const OP_ACTOR_FLAG_A4: u8 = 0xA4;
const OP_ACTOR_FLAG_A5: u8 = 0xA5;
const OP_ACTOR_FLAG_C0: u8 = 0xC0;
const OP_ACTOR_MODEL_ENTER: u8 = 0x95;
const OP_ACTOR_MODEL_LEAVE: u8 = 0x96;
const OP_WIND_OVERRIDE: u8 = 0x97;
const OP_EVENT_WEATHER_FAMILY: u8 = 0xAE;
const OP_ACTOR_BLINK: u8 = 0x81;
const OP_ACTOR_TALK_STOP: u8 = 0x7B;
const OP_TALK_LOOK_AND_TALK: u8 = 0x1E;
const OP_TALK_DTURA: u8 = 0x4A;
const OP_TALK_LOOKAT: u8 = 0x79;
const OP_CLOSE_MAP: u8 = 0x8A;
const OP_OPEN_MAP: u8 = 0x89;
const OP_OPEN_MAP_PAGE: u8 = 0x8D;
const OP_MAP_MARKER: u8 = 0x8B;
const OP_MAP_PAGE_MARKER: u8 = 0xB8;
const OP_MAP_MARKER_REMOVE: u8 = 0xB9;
const OP_MAP_SLOT_RESET: u8 = 0xA8;
const OP_MAP_TUTORIAL: u8 = 0xC8;
const OP_HIDE_HUD: u8 = 0x67;
const OP_SHOW_HUD: u8 = 0x68;
const HIDE_HUD_X_OFS: usize = 1;
const HIDE_HUD_Y_OFS: usize = 3;
const OP_STOP_CLOCK: u8 = 0x77;
const OP_RESTORE_CLOCK: u8 = 0x78;
const OP_MUSIC: u8 = 0x5C;
const OP_MUSICVOLUME: u8 = 0x5D;
const OP_SET_SOUND_VOLUME: u8 = 0x69;
const OP_CHANGE_SOUND_VOLUME: u8 = 0x6A;
const SET_SOUND_VOLUME_CASE_OFS: usize = 1;
const SET_SOUND_VOLUME_MASK_OFS: usize = 2;
const CHANGE_SOUND_VOLUME_LEVEL_OFS: usize = 1;
const CHANGE_SOUND_VOLUME_FRAMES_OFS: usize = 3;
const CHANGE_SOUND_VOLUME_MASK_OFS: usize = 5;
const OP_SET_CLOCK_DATE: u8 = 0xA9;
const OP_ENABLE_TIMER: u8 = 0xC9;
const OP_WAITSCHEDULOR: u8 = 0x53;
const OP_WAITMAPSCHEDULOR: u8 = 0x54;
const OP_WAITLOADSCHEDULER: u8 = 0x55;
// 0x55's WAITLOADSCHEDULER twins: the same hold, each on its own scheduler
// DAT base (research/XiEvents/OpCodes/0x00A0.md, 0x00BC.md, 0x00C6.md,
// 0x00CE.md, 0x00D1.md, 0x00D6.md). 0xA2 pairs with the 0x9F load: its
// handler 0x100b4970 calls the same wait body
// (docs/reference-citation-events-vm-contracts.json).
const OP_WAITLOADSCHED_TWIN_A0: u8 = 0xA0;
const OP_WAITLOADSCHED_TWIN_A2: u8 = 0xA2;
const OP_WAITLOADSCHED_TWIN_BC: u8 = 0xBC;
const OP_WAITLOADSCHED_TWIN_C6: u8 = 0xC6;
const OP_WAITLOADSCHED_TWIN_CE: u8 = 0xCE;
const OP_WAITLOADSCHED_TWIN_D1: u8 = 0xD1;
const OP_WAITLOADSCHED_TWIN_D6: u8 = 0xD6;
const OP_ACTOR_NOP: u8 = 0x56;
const OP_ZONE_READ_YIELD: u8 = 0x98;
const OP_ANIM_YIELD: u8 = 0x9B;
const OP_YIELD_FOREVER: u8 = 0x26;
const OP_ENTITY_VALID: u8 = 0x44;
const OP_KILL_LAST_ACTION: u8 = 0xC1;
const OP_CHOCOBO: u8 = 0x7E;
// The door status writes: the event entity's StatusEvent, gated on a
// Render.Flags0 bit no tier names (research/XiEvents/OpCodes/0x004C.md,
// 0x004D.md, 0x004F.md).
const OP_DOOR_OPEN: u8 = 0x4C;
const OP_DOOR_CLOSE: u8 = 0x4D;
const OP_STATUS_EVENT: u8 = 0x4F;
// The D_OPEN2/D_CLOSE2 writes: 0x4C/0x4D's twins on the second door status
// pair, the same gate and field (research/XiEvents/OpCodes/0x008E.md,
// 0x008F.md).
const OP_DOOR_OPEN2: u8 = 0x8E;
const OP_DOOR_CLOSE2: u8 = 0x8F;
// 0x90 writes the event-hide flag (the 0x4E bit, value 1) on the event
// entity, plus a Flags1 bit no tier names (research/XiEvents/OpCodes/0x0090.md).
const OP_EVENT_HIDE_ALWAYS: u8 = 0x90;
const OP_SETBITWORK: u8 = 0x40;
const OP_GETBITWORK: u8 = 0x41;
pub(crate) const OP_SENDTAG: u8 = 0x43;
/// The position-tag opcodes scale their work-slot raw values by this to get
/// the c2s float coordinates (research/XiEvents/OpCodes/0x0047.md).
const XZY_COORD_SCALE: f32 = 0.001;

/// The c2s 0x05C dir byte of a 0x47 heading in 1/4096-turn work units. The
/// reference converts to radians with its literals, wraps into one turn,
/// scales by 256/2pi and truncates, so a heading on an exact byte step lands
/// one below (docs/reference-citation-events-vm2-contracts.json,
/// `c2s_0x05C_heading`). The fold order is load-bearing at the last ulp.
#[allow(clippy::approx_constant, clippy::excessive_precision)]
pub fn heading_wire_byte(work: i32) -> u8 {
    const TURN: f32 = 6.2831855;
    let mut radians = work as f32 * 6.283 * 0.00024414062;
    while radians > TURN {
        radians -= TURN;
    }
    while radians < 0.0 {
        radians += TURN;
    }
    (radians * 256.0 * 0.15915495) as i32 as u8
}
/// s2c PENDINGNUM's num[8] lands in Work_Zone starting at this index
/// (research/XiPackets/world/server/0x005C GP_SERV_PENDINGNUM).
const PENDING_NUM_WORK_ZONE_BASE: usize = 2;
const OP_SLEEP: u8 = 0x6F;
const OP_TURNWAIT: u8 = 0x70;
/// Adds the frame delta in 60 Hz ticks to a work slot.
const OP_FRAME_TICK: u8 = 0x57;
const OP_LOADWAIT: u8 = 0x80;
const OP_TURNCHECK: u8 = 0x76;
const TURNCHECK_ACTOR_OFS: usize = 1;
const OP_ANIMWAIT: u8 = 0x99;
const OP_EMOT: u8 = 0x6E;
const OP_TRANSPAR: u8 = 0x6C;
const OP_MAPLOAD: u8 = 0x34;
const OP_MAPLOAD_KEEP: u8 = 0x35;
const OP_MUSICREADWAIT: u8 = 0x9A;
const OP_YIELD: u8 = 0x58;
const OP_PLAYANIM: u8 = 0x63;
const OP_BITTEST: u8 = 0x3E;
const OP_QUERYWAIT2: u8 = 0x7F;

// The widths of 0x80, 0x76 and 0x6C. Each op also advances by its width when its
// entity does not resolve (docs/reference-citation-events-vm-contracts.json).
const LOADWAIT_SIZE: usize = 5;
const LOADWAIT_ACTOR_OFS: usize = 1;
const TRANSPAR_SIZE: usize = 9;
const TRANSPAR_ACTOR_OFS: usize = 1;
const TRANSPAR_ALPHA_OFS: usize = 5;
const TRANSPAR_FRAMES_OFS: usize = 7;
/// 0x0058.md is `ExecPointer++; RetFlag = 1`; 0x009A.md yields only while the
/// music server is mid-read, which [`MUSIC_LOAD_UNITS`] models.
const YIELD_SIZE: usize = 1;
/// 0x0025.md / 0x007F.md: one byte, `ExecPointer += 1` on every exit that
/// advances (selection taken, or no talk window open).
const QUERYWAIT_SIZE: usize = 1;

// 0x003E BITTEST operand layout (research/XiEvents/OpCodes/0x003E.md): the bit
// index at +3 selects a work slot `bit >> 5` past the one named at +1, and the
// branch target at +5 is taken when the bit is clear.
const BIT_TEST_INDEX_OFS: usize = 3;
const BIT_TEST_WORD_OFS: usize = 1;
const BIT_TEST_TARGET_OFS: usize = 5;
const BIT_TEST_WORD_SHIFT: i32 = 5;
const BIT_TEST_BIT_MASK: i32 = 0x1F;

const IF_KIND_MASK: u8 = 0x0F;

const MESSAGE_OPEN_NONE: u8 = 0;
const MESSAGE_OPEN_AWAITING: u8 = 1;
// CliEventMessOpenFlag = 2 is the invalid-open state MESWAIT force-cancels on
// (research/XiEvents/OpCodes/0x0023.md).
const MESSAGE_OPEN_INVALID: u8 = 2;

// Operand offsets from the opcode byte, per research/XiEvents/OpCodes/*.md.
const MESSAGE_ID_OFS: usize = 1; // 0x001D, 0x0048
const ACTOR_LOOKUP_OFS: usize = 1; // 0x002B, 0x0049
const ACTOR_MESSAGE_ID_OFS: usize = 5; // 0x002B, 0x0049
const ACTOR_PAIR_STALL_FLAG_OFS: usize = 1; // 0x00B0
const ACTOR_PAIR_SPEAKER_OFS: usize = 2;
// The listener selects the mouth-animation entity. Only the actor gate reads it until
// the renderer models lip-sync (research/XiEvents/OpCodes/0x00B0.md).
const ACTOR_PAIR_LISTENER_OFS: usize = 6;
const ACTOR_PAIR_MESSAGE_ID_OFS: usize = 10;

// Choreography operand offsets from the opcode byte, per
// research/XiEvents/OpCodes/*.md.
const SCHEDULOR_ACTOR1_OFS: usize = 1; // 0x002C
const SCHEDULOR_ACTOR2_OFS: usize = 5;
const SCHEDULOR_KEY_OFS: usize = 9;
const LOADEVENTSCHEDULER2_FILE_OFS: usize = 1; // 0x0045
const LOADEVENTSCHEDULER2_ACTOR1_OFS: usize = 3;
const LOADEVENTSCHEDULER2_ACTOR2_OFS: usize = 7;
const LOADEVENTSCHEDULER2_TAG_OFS: usize = 11;
const LOADEVENTSCHEDULER2_DURATION_OFS: usize = 15;
// 0x0073: work operand at +1 (`getworkofs(param1 + 1)`, param1 = 0), the two
// actor lookups at +3 and +7 (`eventgetcode2(3)`, `eventgetcode2(7 + param1)`),
// research/XiEvents/OpCodes/0x0073.md.
const MAGICSCHEDULOR_KEY_OFS: usize = 1;
const MAGICSCHEDULOR_ACTOR1_OFS: usize = 3;
const MAGICSCHEDULOR_ACTOR2_OFS: usize = 7;
// 0xAD: the sub byte at +1, the effect number as a work operand at +2, and the
// two actors at +4 and +8. A sub with a high nibble does nothing
// (docs/event-actor-effect-and-rotation-20261222.json).
const ACTOR_EFFECT_KEY_OFS: usize = 2;
const ACTOR_EFFECT_ACTOR1_OFS: usize = 4;
const ACTOR_EFFECT_ACTOR2_OFS: usize = 8;
// 0xD8: the sub byte at +1, the actor at +2 and one work operand per written
// axis from +6.
const ROTATION_ACTOR_OFS: usize = 2;
const ROTATION_VALUE_OFS: usize = 6;
// 0x0050/0x0051: actor1 at +1, the tag at +9 (research/XiEvents/OpCodes/
// 0x0050.md, 0x0051.md).
const ENDSCHEDULOR_ACTOR1_OFS: usize = 1;
const ENDSCHEDULOR_TAG_OFS: usize = 9;
/// [`OP_B7`] case 1 and its operands: the work string at +2 and the actor at +4.
const ACTOR_NAME_READ: u8 = 0x01;
const ACTOR_NAME_WORK_OFS: usize = 2;
const ACTOR_NAME_TARGET_OFS: usize = 4;

/// An entity name as an event work string: NUL padded, cut to 15 bytes.
fn name_work_string(name: &str) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    let len = name.len().min(bytes.len() - 1);
    bytes[..len].copy_from_slice(&name.as_bytes()[..len]);
    bytes
}

/// The stop family's tag operand values that name no routine slot: zero and
/// four spaces. Partial contract: retail's 0x5E writes the spaces to a second model
/// field when it stores a tag, not over a cleared one, and no reader that treats them
/// as empty is traced (docs/reference-citation-events-vm-contracts.json).
/// research/XiEvents/OpCodes/0x005E.md `Unknown0001 = 0x20202020`.
const STOP_TAG_ZERO: FourCc = [0, 0, 0, 0];
const STOP_TAG_SPACES: FourCc = *b"    ";

/// The sub-table cases whose reference handler advances and then yields:
/// 0xB4 cases 0, 1 and 0x13, and 0xB5 case 0
/// (docs/reference-citation-events-vm3-contracts.json). 0xB4 case 0x15 yields
/// too: it waits in place while the event map window is still there, and yields
/// once it is gone (docs/reference-citation-events-vm2-contracts.json).
fn sub_yields(op: u8, sub: u8) -> bool {
    matches!(
        (op, sub),
        (OP_WINDOW, 0x00 | 0x01 | 0x13 | MAP_CLOSE_WAIT) | (OP_NAMESET, 0x00)
    )
}

/// The stop family's tag operand as the cue's `key`.
fn stop_action_key(tag: FourCc) -> Option<FourCc> {
    (tag != STOP_TAG_ZERO && tag != STOP_TAG_SPACES).then_some(tag)
}
// FFXiMain.dll retail-2026-09 RVA 0xB4550 passes shift 1 to RVA 0xB4590;
// actor lookups are shift+3 and shift+7, work is shift+1, width is shift+11.

const MAGIC_TWIN_CASE_OFS: usize = 1;
const MAGIC_TWIN_KEY_OFS: usize = 2;
const MAGIC_TWIN_ACTOR1_OFS: usize = 4;
const MAGIC_TWIN_ACTOR2_OFS: usize = 8;
const MAGIC_TWIN_SIZE: usize = 12;
// 0x007D: the work operand at +1 (research/XiEvents/OpCodes/0x007D.md).
const LOCAL_PLAYER_SCHEDULER_FILE_OFS: usize = 1;
// 0x0032 MainSpeed: the speed operand at +1 (research/XiEvents/OpCodes/0x0032.md).
const MAIN_SPEED_OFS: usize = 1;
// 0x0039 SetFacing: the heading operand at +1 (research/XiEvents/OpCodes/0x0039.md).
const SET_FACING_OFS: usize = 1;
// 0x004B yaw: the named actor at +1, the heading at +5
// (research/XiEvents/OpCodes/0x004B.md).
const YAW_ACTOR_OFS: usize = 1;
const YAW_HEADING_OFS: usize = 5;
// 0x0036 / 0x00BA position: x, z, y at +1/+3/+5 (0x36) and +5/+7/+9 with the
// heading at +11 (0xBA); the goal of 0x1F case 0 sits at +2/+4/+6
// (research/XiEvents/OpCodes/0x0036.md, 0x00BA.md, 0x001F.md).
const SET_EVENT_POS_X_OFS: usize = 1;
const SET_ACTOR_POS_ACTOR_OFS: usize = 1;
const SET_ACTOR_POS_X_OFS: usize = 5;
const MOVE_GOAL_X_OFS: usize = 2;
/// The case of [`OP_SUBSCHED`] that stops an actor's actions as 0xC1 does.
const SUBSCHED_KILL_LAST_ACTION: u8 = 2;
/// The case of [`OP_SUBSCHED`] that loads and plays an event motion as 0x5B does.
const SUBSCHED_EXT_SCHEDULER: u8 = 3;
/// The case of [`OP_SUBSCHED`] that loads and plays a motion package as 0x66 does.
const SUBSCHED_EXT_SCHEDULER2: u8 = 4;
/// [`SUBSCHED_EXT_SCHEDULER`] that also sets a timer on the actor.
const SUBSCHED_EXT_SCHEDULER_TIMED: u8 = 5;
/// [`SUBSCHED_EXT_SCHEDULER2`] that also sets a timer on the actor.
const SUBSCHED_EXT_SCHEDULER2_TIMED: u8 = 6;
/// The case of [`OP_SUBSCHED`] that waits for such a timer.
const SUBSCHED_WAIT_TIMER: u8 = 7;
/// The timer length of the two timed cases.
const SUBSCHED_TIMER_UNITS_OFS: usize = 16;
/// The two actors and the routine name of [`SUBSCHED_WAIT_TIMER`].
const SUBSCHED_ACTORS_OFS: usize = 2;
const SUBSCHED_TIMER_KEY_OFS: usize = 10;
/// The case of [`OP_STATUSSET`] that writes the event entity's `StatusEvent`.
const STATUSSET_EVENT_STATUS: u8 = 1;
const LOADEXTSCHEDULER_FILE_OFS: usize = 1; // 0x005B / 0x0066
const LOADEXTSCHEDULER_ACTOR1_OFS: usize = 3;
const LOADEXTSCHEDULER_ACTOR2_OFS: usize = 7;
const LOADEXTSCHEDULER_KEY_OFS: usize = 11;
// The WAIT* family's host-armed hold matches on (actor1, key) only; retail's
// IsMovingAction also takes actor2, but the partner does not change which armed
// hold a wait parks on (research/XiEvents/OpCodes/0x0053.md, 0x0054.md).
// Partial contract: docs/reference-citation-events-vm-contracts.json.
const WAITSCHEDULOR_ACTOR1_OFS: usize = 1;
const WAITSCHEDULOR_KEY_OFS: usize = 9;
// 0x0044: the work operand at +1 names the entity to test, the else-target
// at +3 (research/XiEvents/OpCodes/0x0044.md).
const ENTITY_VALID_ID_OFS: usize = 1;
const ENTITY_VALID_TARGET_OFS: usize = 3;
// 0x0056: the actor at +1, read and discarded (research/XiEvents/OpCodes/0x0056.md).
const ACTOR_NOP_ACTOR_OFS: usize = 1;
// 0x00C1: the actor at +1 (research/XiEvents/OpCodes/0x00C1.md).
const KILL_LAST_ACTION_ACTOR_OFS: usize = 1;
// 0x006E: the actor at +1 and the emote work operand at +5; 0x0099: the actor
// at +1. Read from the gathering events 901 of zones 101, 115 and 117
// (docs/gathering-event-emote-observations-20261215.json).
const EMOT_ACTOR_OFS: usize = 1;
const EMOT_VALUE_OFS: usize = 5;
const ANIMWAIT_ACTOR_OFS: usize = 1;
const MAPSCHEDULOR_KEY_OFS: usize = 9; // 0x002D, same layout as the WAIT family
const MAPSCHEDULOR_ACTOR2_OFS: usize = 5; // 0x002D partner slot of that layout
                                          // 0x0020: the flag byte at +1 (research/XiEvents/OpCodes/0x0020.md).

const PLAYER_CONTROL_FLAG_OFS: usize = 1;

/// 0x9C: the client's language code into the +1 operand.
const OP_LANGUAGE_CODE: u8 = 0x9C;
/// What 0x9C stores for the English client, whose region value is 1
/// (reference handler 0x100ba100; runtime/portable/gamecore_slots.c slot 421).
const LANGUAGE_CODE_ENGLISH: i32 = 2;
/// 0xB1: a value from the client's settings word into the +2 operand, picked by the sub byte.
/// Subs 0 and 1 read setting bits that are clear in the reference baseline, so they store 0
/// (docs/audio-particle-blink-live-checks-implement-084c-w603-20261226.json).
const OP_CLIENT_WORD: u8 = 0xB1;
/// The 0xB1 sub that stores 1 whatever the client's settings are.
const CLIENT_WORD_CONSTANT: u8 = 2;
const CLIENT_WORD_SETTINGS: std::ops::RangeInclusive<u8> = 0..=1;
const CLIENT_WORD_DEST_OFS: usize = 2;
const DEFCAMERA_CASE_OFS: usize = 1; // 0x0046
const LOOKSET_WORD_FIRST: u8 = 0x01;
const LOOKSET_WORD_LAST: u8 = 0x0A;
const LOOKSET_ACTOR_LOOK: u8 = 0x0B;
const LOOKSET_ACTOR_INITIALIZED_MODEL: u8 = 0x0C;
const LOOKSET_ACTOR_CHOCOBO_LOOK: u8 = 0x0D;
/// Case 0x0D with a legs word after its last operand.
const LOOKSET_ACTOR_CHOCOBO_LOOK_LEGS: u8 = 0x0E;
/// The race word of a yellow chocobo. 0xB6 cases 0x0D and 0x0E add the colour to it.
const CHOCOBO_RACE: i32 = 32;
const LOOKSET_ACTOR_SCALE: u8 = 0x0F;
const LOOKSET_FURNISHING: u8 = 0x11;
/// 0xB6 subs that accept and refuse the named actor as a target
/// ([`EventActorFlag::TargetRefused`]).
const LOOKSET_TARGET_ACCEPT: u8 = 0x14;
const LOOKSET_TARGET_REFUSE: u8 = 0x15;
const LOOKSET_PLAYER_LOOK: u8 = 0x16;
const LOOKSET_PLAYER_SCALE: u8 = 0x17;
const DEFCAMERA_CASE_UNLOCK: u8 = 0;
const DEFCAMERA_CASE_LOCK: u8 = 1;
const DEFCAMERA_CASE_QUERY: u8 = 2;
const DEFCAMERA_CASE_OFFSET: u8 = 3;
const DEFCAMERA_QUERY_DEST_OFS: usize = 2;
const EVENTHIDE_FLAG_OFS: usize = 1; // 0x004E
const EVENTHIDE_FLAG_MASK: u8 = 1;
const EVENTHIDE_TARGET_OFS: usize = 2;
// 0x33, 0x92, 0x94: the flag value is bit 0 of the byte after the opcode; 0x92
// and 0x94 name their target at +2 like 0x4E, and 0x33 acts on the event entity.
const ACTOR_FLAG_VALUE_OFS: usize = 1;
const ACTOR_FLAG_TARGET_OFS: usize = 2;
// 0x2F, 0x7C and 0x86 take the target at +2 and the value at +1 like 0x92;
// 0x7C sets on any nonzero byte, the others on bit 0. 0x61, 0xA4
// and 0xA5 take bit 0 of the byte at +1 on the event actor. 0xC0 takes bit 0 of
// work operand +1 and 0x95 takes bits 0-1 of it; 0x84 and 0x96 take no operand.
const ACTOR_FLAG_WORK_OFS: usize = 1;
// 0x97: the wind base is work operand +1 and the wind width work operand +3.
const WIND_BASE_OFS: usize = 1;
const WIND_WIDTH_OFS: usize = 3;
// 0x0059 cases 1, 3 and 4: the actor at +2 and its rate or event speed, a value operand at +6
// (docs/cs955-amaura-speed-source-20261221.json).
const ACTOR_SPEED_TARGET_OFS: usize = 2;
const ACTOR_SPEED_VALUE_OFS: usize = 6;
// 0x0059 cases 0 to 3: an even case acts on the event entity and takes its value operand at +2.
const TURN_RATE_OWN: u8 = 0;
const TURN_RATE_NAMED: u8 = 1;
const HEAD_LOOK_RATE_OWN: u8 = 2;
const HEAD_LOOK_RATE_NAMED: u8 = 3;
const OWN_RATE_VALUE_OFS: usize = 2;
const SNAP_HOLD_TARGET_OFS: usize = 2; // 0x0059 case 5
const SNAP_HOLD_VALUE_OFS: usize = 6;
const MUSICVOLUME_LEVEL_OFS: usize = 1; // 0x005D
const MUSICVOLUME_FADE_OFS: usize = 3;
// 0x005C: the low band (0x00-0x07) is 4 bytes, the 0x80-0x87 and 0xA0/0xA1
// bands are 6; the song id is the +2 work selector in both song bands
// (research/XiEvents/OpCodes/0x005C.md).
const MUSIC_SONG_TRACK_OFS: usize = 2;
const MUSIC_SONG_VOLUME_OFS: usize = 4;
// 0x005C's 0x80-0x87 band: the slot is the sub-byte's low three bits
// (research/XiEvents/OpCodes/0x005C.md).
const MUSIC_SONG_SLOT_MASK: u8 = 0x07;
const MUSIC_SUB_QUERY_PLAYING: u8 = 0xB0;
const MUSIC_SUB_RESTART: u8 = 0xB1;
/// The 0xB0 answer with no music player.
const MUSIC_QUERY_NO_PLAYER: i32 = -1;

/// The volume level of a 0x5D or 0x5C 0xA0 operand: its value modulo 128.
fn music_level(operand: i32) -> u8 {
    (operand as u32 & u32::from(MUSIC_VOLUME_MAX)) as u8
}
const MUSIC_QUERY_RESULT_OFS: usize = 2;

/// 0x77's hour and weather work operands (research/XiEvents/OpCodes/0x0077.md).
const STOP_CLOCK_HOUR_OFS: usize = 1;
const STOP_CLOCK_WEATHER_OFS: usize = 3;
/// `OP_STOP_CLOCK`'s "no change" sentinel for either operand.
const STOP_CLOCK_NO_CHANGE: i32 = 255;
/// 0xAE sub 0: the weather number is work operand +2 and the fade, in
/// Vana'diel seconds, work operand +4. Subs 1 to 8 name an actor by the 32-bit operand at +2;
/// subs 1 and 3 read a work operand at +6, sub 5 a second actor and sub 7 a raw word there.
const EVENT_WEATHER_SUB: u8 = 0;
const AE_NAME_COLOUR_SUB: u8 = 1;
const AE_NAME_COLOUR_RESET_SUB: u8 = 2;
const AE_MOTION_TAG_SUB: u8 = 3;
const AE_MOTION_TAG_RESET_SUB: u8 = 4;
const AE_FOLLOW_SUB: u8 = 5;
const AE_UNFOLLOW_SUB: u8 = 6;
const AE_WORD_20C_SUB: u8 = 7;
const AE_WORD_20C_CLEAR_SUB: u8 = 8;
const AE_ACTOR_OFS: usize = 2;
const AE_VALUE_OFS: usize = 6;
/// The motion tags sub 3 picks by operand; larger operands write nothing.
const AE_MOTION_TAGS: [FourCc; 2] = [*b"mou4", *b"kut4"];
const EVENT_WEATHER_NUMBER_OFS: usize = 2;
const EVENT_WEATHER_FADE_OFS: usize = 4;
/// 0x81 names its target at +2 and takes the byte at +1 (zero holds the
/// blink); 0x7B names its target at +1.
const ACTOR_BLINK_TARGET_OFS: usize = 2;
const ACTOR_BLINK_VALUE_OFS: usize = 1;
const ACTOR_TALK_STOP_TARGET_OFS: usize = 1;
/// Talk start writes this to actor +0x148 for 0x1E, 0x4A and 0x79 sub 0.
const TALK_START_WORD: u16 = 6;
/// 0x1E names the listener at +1. 0x4A names the talking actor at +1 and the
/// listener at +5. 0x79 takes its sub at +1, names the talking actor at +2 and
/// the listener at +6. Sub 1 takes its +0x148 word from the work operand at
/// +10. Sub 2 takes the look angles from the work operands at +6 and +8.
const TALK_LOOK_AND_TALK_LISTENER_OFS: usize = 1;
const TALK_DTURA_ACTOR_OFS: usize = 1;
const TALK_DTURA_LISTENER_OFS: usize = 5;
const TALK_LOOKAT_SUB_OFS: usize = 1;
const TALK_LOOKAT_ACTOR_OFS: usize = 2;
const TALK_LOOKAT_LISTENER_OFS: usize = 6;
const TALK_LOOKAT_WORD_OFS: usize = 10;
const TALK_LOOKAT_PITCH_OFS: usize = 6;
const TALK_LOOKAT_YAW_OFS: usize = 8;
/// 0xA9's day operand: the clock jumps to Vana day `7 * work[1]` at 00:30
/// (research/XiEvents/OpCodes/0x00A9.md).
const SET_CLOCK_DATE_DAY_OFS: usize = 1;
/// 0xA9's authored minute and hour (the local time is zeroed before the day
/// jump, so the clock lands at 00:30; research/XiEvents/OpCodes/0x00A9.md).
const SET_CLOCK_DATE_MINUTE: u8 = 30;
const SET_CLOCK_DATE_HOUR: u32 = 0;
const MAP_OPEN_ID_OFS: usize = 1; // 0x00C8
const MAP_OPEN_SUBMAP_OFS: usize = 3;
const MAP_OPEN_TUTORIAL_OFS: usize = 5;
const MAP_VIEW: u8 = 0x14;
const MAP_CLOSE_WAIT: u8 = 0x15;
const MAP_VIEW_X_OFS: usize = 2;
const MAP_VIEW_Y_OFS: usize = 4;
const MAP_VIEW_ZOOM_OFS: usize = 6;
const MAP_VIEW_RATE_OFS: usize = 8;
const MAP_VIEW_CURVE_OFS: usize = 10;
const MAP_MARKER_ID_OFS: usize = 1; // 0x008B, 0x00B8
/// 0x8B's slot operand. 0xB8 puts its page operand here and its slot two bytes later.
const MAP_MARKER_SLOT_OFS: usize = 3;
const MAP_PAGE_MARKER_SLOT_OFS: usize = 5; // 0x00B8
/// 0x8B's operands after the slot, measured from the slot: x, y, then the 16-byte name.
const MAP_MARKER_X_FROM_SLOT: usize = 2;
const MAP_MARKER_Y_FROM_SLOT: usize = 4;
const MAP_MARKER_NAME_FROM_SLOT: usize = 6;
const OPEN_MAP_ID_OFS: usize = 1; // 0x0089, 0x008D
const OPEN_MAP_PAGE_OFS: usize = 3; // 0x008D
/// 0xB9 operands: the case byte, then zone, page and slot work operands.
const MAP_MARKER_REMOVE_CASE_OFS: usize = 1;
const MAP_MARKER_REMOVE_ID_OFS: usize = 2;
const MAP_MARKER_REMOVE_SLOT_OFS: usize = 6;
/// 0xA8 operands: the case byte, then zone and slot work operands
/// (docs/event-map-slot-reset-static-research-implement-084c-w51-20261224.json).
const MAP_SLOT_RESET_CASE_OFS: usize = 1;
const MAP_SLOT_RESET_ID_OFS: usize = 2;
const MAP_SLOT_RESET_SLOT_OFS: usize = 4;
const CHOCOBO_CASE_OFS: usize = 1; // 0x007E
const CHOCOBO_TARGET_OFS: usize = 2;
const CHOCOBO_MOUNT_ID_OFS: usize = 6;
/// 0x7E cases that write a `StatusEvent`, by the value they write
/// (research/XiEvents/OpCodes/0x007E.md). Case 2 writes nothing: it waits for the
/// mount model. Case 4 writes nothing either.
const CHOCOBO_CASES_IDLE: [u8; 2] = [0, 5];
const CHOCOBO_CASES_CHOCOBO: [u8; 3] = [1, 3, 6];
const CHOCOBO_CASE_MOUNT: u8 = 7;
const CHOCOBO_CASE_UNMOUNT: u8 = 8;
/// Waits until the actor's mount model is resident.
const CHOCOBO_CASE_MOUNT_WAIT: u8 = 2;
/// `entity->MountId = getworkofs(6) + 1` — the id is stored biased by one.
const CHOCOBO_MOUNT_ID_BIAS: u16 = 1;
const CHOCOBO_UNMOUNT_ID: u16 = 0;
/// The 0x7E cases that name the chocobo's colour and parts. Case 6 adds a legs
/// word.
const CHOCOBO_CASE_PARTS: u8 = 3;
const CHOCOBO_CASE_PARTS_LEGS: u8 = 6;
const CHOCOBO_COLOUR_OFS: usize = 6;
const CHOCOBO_BODY_OFS: usize = 8;
const CHOCOBO_HEAD_OFS: usize = 10;
const CHOCOBO_FEET_OFS: usize = 12;
const CHOCOBO_HANDS_OFS: usize = 14;
const CHOCOBO_LEGS_OFS: usize = 16;
/// 0x4F's work operand, the value added to `STATUS_EVENT_MOTION_BASE`
/// (research/XiEvents/OpCodes/0x004F.md).
const STATUS_EVENT_VALUE_OFS: usize = 1;

const WORK_LOCAL_LEN: usize = 80;
// `XiEvent::setworkstrofs` refuses string writes at slot 64 and up: a 16-byte
// store must stay inside the WorkLocal table (research/XiEvents/Event VM
// Functions.md; the int view bounds the same table at 80 slots).
const WORK_STR_WRITE_LEN: usize = 64;
const WORK_ZONE_LEN: usize = 96;
/// String writes start below this zone word, as the reference limits them.
const WORK_ZONE_STR_WRITE_LEN: usize = 0x50;
/// String writes start below this word of the 0x1700 band, though reads and integer stores
/// reach all of it (docs/event-text-name-slot-codes-implement-1462-w47-20261222.json,
/// `string_banks`).
const PARAM_EXT_STR_WRITE_LEN: usize = 0x10;

/// Alliance member slots of the reference's party table.
pub const MOG_VISIT_SLOTS: usize = 20;

/// The server id of each member with an open Mog House, by alliance display slot. The local
/// player's slot stays `None`.
pub type MogVisitMembers = [Option<u32>; MOG_VISIT_SLOTS];

const MOG_VISIT_MASK: u8 = 1;
const MOG_VISIT_PICK: u8 = 2;
const MOG_VISIT_MASK_OFS: usize = 2;
const MOG_VISIT_CHOICE_OFS: usize = 2;
const MOG_VISIT_ID_OFS: usize = 4;

const WORK_ZONE_BASE: u32 = 4096;
/// [`OP_WINDOW`] case 9: read the Casting Time pane's remaining units.
const CASTING_TIME_READ: u8 = 0x09;
/// [`OP_WINDOW`] cases 0x0A, 0x0B and 0x0C: open the countdown window at the
/// +2 operand, close it, and read the units left into the +2 destination.
const TIMER_OPEN: u8 = 0x0A;
const TIMER_CLOSE: u8 = 0x0B;
const TIMER_READ: u8 = 0x0C;

/// [`OP_WINDOW`] case 6 `<p>`: parameter 0 makes the selection window confirm
/// itself once, 1 stops that, and 2 keeps it on for each later window.
const QUERY_CONFIRM: u8 = 0x06;

/// [`OP_WINDOW`] case 5 `<p>`: parameter 0 turns on the message windows'
/// auto-confirm flag and parameter 1 clears it.
const AUTO_CONFIRM: u8 = 0x05;
/// 0xAB subs that hold the Config Weather Effects factor at full, and release it
/// (static reading of the 30261102_0 handler).
const WEATHER_FACTOR_HOLD: u8 = 0x09;
const WEATHER_FACTOR_RELEASE: u8 = 0x0A;
/// 0xAB sub that releases the actor models at the event end. The value of its operand is not used.
const ACTOR_MODELS_RELEASE: u8 = 0x11;
/// 0xAB subs that hold and free the light area of an actor
/// ([`ActorFieldChange::LightAreaHeld`]): the event entity, then the actor at +2.
const LIGHT_AREA_HOLD: u8 = 0x19;
const LIGHT_AREA_FREE: u8 = 0x1A;
const LIGHT_AREA_HOLD_NAMED: u8 = 0x1B;
const LIGHT_AREA_FREE_NAMED: u8 = 0x1C;
const LIGHT_AREA_ACTOR_OFS: usize = 2;
/// 0xAB subs that clear and set the event actor's idle-step flag
/// ([`EventActorFlag::IdleSteps`]).
const IDLE_STEPS_CLEAR: u8 = 0x07;
const IDLE_STEPS_SET: u8 = 0x08;
/// Message parameters 8..39 live in their own work range. Event bytecode
/// fills them before a query whose rows need more than the eight packet
/// parameters (docs/event-map-query-observations.md).
const PARAM_EXT_BASE: u32 = 0x1700;
const PARAM_EXT_LEN: usize = 32;
/// The script words, client memory that only event scripts write and that outlives the event
/// (docs/charts/content-garden-node-model.md: Mog Garden keeps its node bits at 0x1100 and 0x1108).
const SCRIPT_WORD_BASE: u32 = 0x1100;
const SCRIPT_WORD_LEN: usize = 64;
/// The shared cell holds Work_Zone, then the parameter extension, then one
/// flag that is nonzero after the first extension write, then the script words.
const WORK_STORE_LEN: usize = SCRIPT_WORD_STORE + SCRIPT_WORD_LEN;
const PARAM_EXT_STORE: usize = WORK_ZONE_LEN;
const PARAM_EXT_WRITTEN: usize = WORK_ZONE_LEN + PARAM_EXT_LEN;
const SCRIPT_WORD_STORE: usize = PARAM_EXT_WRITTEN + 1;
/// Option rows a query window can describe.
const QUERY_ROW_SLOTS: u32 = 32;
/// 0x9D cases that read or write a work operand through a table in the event
/// data. The bounded forms carry a bound operand and are two bytes longer.
const INDEXED_GET: u8 = 0x00;
const INLINE_STRING_READ: u8 = 0x01;
/// 0x9D case that compares a work string with the 16 bytes in the instruction. The low
/// four bits of the mode byte choose the answer that runs on: 0 equal, 1 different.
/// Every other answer or mode takes the jump.
const STRING_COMPARE: u8 = 0x08;
const STRING_COMPARE_MODE_OFS: usize = 4;
const STRING_COMPARE_TEXT_OFS: usize = 5;
const STRING_COMPARE_JUMP_OFS: usize = 21;
const STRING_COMPARE_SIZE: usize = 23;
/// 0x60 case that starts a zone routine by its key alone.
const SUB60_ZONE_ROUTINE: u8 = 0x02;
const INDEXED_SET: u8 = 0x05;
const INDEXED_GET_BOUNDED: u8 = 0x0A;
const INDEXED_SET_BOUNDED: u8 = 0x0F;
/// 0x9D case 7: call the code offset a table in the event data holds at an
/// index. The 6-byte instruction is also the return width.
const INDEXED_CALL: u8 = 0x07;
const INDEXED_CALL_TABLE_OFS: usize = 2;
const INDEXED_CALL_INDEX_OFS: usize = 4;
const INDEXED_CALL_SIZE: usize = 6;
/// 0x71 case 0x40 opens a list window over the concierge records and case 0x41
/// polls its pick (docs/linkshell-concierge-listing-paired-observations-20261206-w275.json).
/// The open case's operand belongs to the language filter window, and the poll
/// does not return it
/// (docs/linkshell-concierge-pick-exchange-static-read-implement-084c-w291-20261225.json).
const LIST_WINDOW_OPEN: u8 = 0x40;
const LIST_WINDOW_POLL: u8 = 0x41;
/// The poll's destinations for the slot, the group id and the attribute word.
const LIST_WINDOW_RESULT_OFS: [usize; 3] = [2, 4, 6];
/// 0x71 case 0x20 shows a Maze tabula view only; case 0x21 closes it
/// (docs/maze-monger-research-20261202.md, F3).
const MAZE_VIEW_OPEN: u8 = 0x20;
const MAZE_VIEW_CLOSE: u8 = 0x21;
/// Case 0x20 reads the tabula item id and six extdata dwords from u16 operands
/// at +2, +4, ... +0xE.
const MAZE_VIEW_ITEM_OFS: usize = 2;
const MAZE_VIEW_EXDATA_DWORDS: usize = 6;
/// 0x71 cases of the text roll (docs/charts/npc-event-text-roll.md).
const TEXT_ROLL_OPEN: u8 = 0x50;
const TEXT_ROLL_CLOSE: u8 = 0x51;
const TEXT_ROLL_START: u8 = 0x52;
const TEXT_ROLL_WAIT: u8 = 0x53;
const TEXT_ROLL_RECT: u8 = 0x54;
const TEXT_ROLL_COLOUR: u8 = 0x55;

/// The tabula an event shows view only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MazeTabulaView {
    pub item: u16,
    pub exdata: [u8; MAZE_VIEW_EXDATA_DWORDS * 4],
}

/// 0x71 cases that open the numeric text-input window: 0x10 with a fixed
/// limit, 0x12 with a limit operand. Cases 0x11 and 0x13 poll it.
const TEXT_INPUT_OPEN: u8 = 0x10;
const TEXT_INPUT_OPEN_LIMITED: u8 = 0x12;
const TEXT_INPUT_POLL: u8 = 0x11;
const TEXT_INPUT_POLL_ALT: u8 = 0x13;
/// The type operand of the open cases, and the destination of the polls.
const TEXT_INPUT_WORK_OFS: usize = 2;
const TEXT_INPUT_LIMIT_OFS: usize = 4;
const TEXT_INPUT_FIXED_LIMIT: i32 = 8;
/// The reply buffer the window callback fills: 16 bytes.
const TEXT_INPUT_LEN: usize = 16;
/// 0x71 cases of the string window: 0x00 opens type 0 with limit 16, 0x01
/// sends the reply as c2s 0x060 PASSWARDS, 0x02 waits for s2c 0x052 case 3,
/// and 0x03 stores the vulgar-name check result.
const TEXT_STRING_OPEN: u8 = 0x00;
const TEXT_STRING_SEND: u8 = 0x01;
const TEXT_STRING_WAIT: u8 = 0x02;
const TEXT_STRING_NAME_CHECK: u8 = 0x03;
/// 0x71 cases of the typed string window: 0x30 opens a type from the work
/// operand + 3 with limit 16, 0x32 adds a limit operand, and 0x31 copies the
/// reply to a work string.
const TEXT_STRING_OPEN_TYPED: u8 = 0x30;
const TEXT_STRING_READ: u8 = 0x31;
const TEXT_STRING_OPEN_TYPED_LIMITED: u8 = 0x32;
/// 0x9D case 2 `<code offset u16> <t>` registers string table t; case 4
/// `<t> <ws> <i>` copies its 16-byte entry i into work string ws.
/// Case 0x0C adds a bound operand: a table index at or over a bound that is not 0
/// registers table 0.
const STRING_TABLE_REGISTER: u8 = 0x02;
const STRING_TABLE_REGISTER_BOUNDED: u8 = 0x0C;
const STRING_TABLE_READ: u8 = 0x04;
/// 0x9D case 3 `<t> <w> <i>` reads entry i of table t as an operand word into
/// work w. Case 0x0D adds a bound operand.
const TABLE_OPERAND_READ: u8 = 0x03;
const TABLE_OPERAND_READ_BOUNDED: u8 = 0x0D;
const TABLE_OPERAND_LEN: usize = 2;
const STRING_TABLE_COUNT: usize = 64;
const STRING_TABLE_ENTRY_LEN: usize = 16;
/// [`OP_WINDOW`] case 4 `<ws> <n>` writes work string ws to event string
/// slot n; an n outside the slots writes slot 0.
const EVENT_STRING_WRITE: u8 = 0x04;
/// [`OP_WINDOW`] case 2 `<ws> <n>` shows work string ws and a gauge of n percent in the
/// target window, and case 3 closes that window. An n outside 0 to 100 changes nothing.
const TARGET_GAUGE_OPEN: u8 = 0x02;
const TARGET_GAUGE_CLOSE: u8 = 0x03;
const TARGET_GAUGE_PERCENT: std::ops::RangeInclusive<i16> = 0..=100;
const EVENT_STRING_SLOTS: usize = 4;

/// C `atoi` over a NUL-padded reply: leading white space, an optional sign,
/// then decimal digits up to the first other byte. No digits give 0. An
/// overflow saturates; the reference's overflow result is not observed, and
/// the case 0x10 limit of 8 characters cannot reach it.
fn leading_int(text: &[u8]) -> i32 {
    let mut bytes = text
        .iter()
        .copied()
        .take_while(|&b| b != 0)
        .skip_while(|b| matches!(b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r'))
        .peekable();
    let negative = match bytes.peek() {
        Some(b'-') => {
            bytes.next();
            true
        }
        Some(b'+') => {
            bytes.next();
            false
        }
        _ => false,
    };
    let limit = i64::from(i32::MAX) + 1;
    let magnitude = bytes
        .take_while(u8::is_ascii_digit)
        .fold(0i64, |n, d| (n * 10 + i64::from(d - b'0')).min(limit));
    let value = if negative { -magnitude } else { magnitude };
    value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}
/// 0x83: store the client game clock to the work operand at +1.
const OP_GAME_CLOCK: u8 = 0x83;
const GAME_CLOCK_SIZE: usize = 3;

/// The client game clock: the server `GameTime` from the zone-in packet,
/// advanced by elapsed wall-clock seconds.
#[derive(Clone, Copy, Debug)]
pub struct ClientGameClock {
    synced_seconds: u32,
    synced_at: Option<std::time::Instant>,
}

impl ClientGameClock {
    /// A clock that read `game_time` at `at` and keeps counting.
    pub fn synced(game_time: u32, at: std::time::Instant) -> Self {
        Self {
            synced_seconds: game_time,
            synced_at: Some(at),
        }
    }

    /// A clock frozen at `game_time`.
    pub fn frozen(game_time: u32) -> Self {
        Self {
            synced_seconds: game_time,
            synced_at: None,
        }
    }

    /// The Vana'diel hour of the day at `at`.
    pub fn vana_hour(&self, at: std::time::Instant) -> u32 {
        self.now(at) % VANA_DAY_SECS / VANA_HOUR_SECS
    }

    fn now(&self, at: std::time::Instant) -> u32 {
        let elapsed = self
            .synced_at
            .map_or(0, |synced| at.saturating_duration_since(synced).as_secs());
        self.synced_seconds.wrapping_add(elapsed as u32)
    }
}

/// 0xAA: split the seconds operand at +1 into seven calendar fields, written
/// to the work operands at +3, +5, ... +15.
const OP_CALENDAR_SPLIT: u8 = 0xAA;
const CALENDAR_SECONDS_OFS: usize = 1;
const CALENDAR_FIELDS_OFS: usize = 3;
const CALENDAR_SPLIT_SIZE: usize = 17;
/// Earth seconds per Vana'diel hour, day, 8-day week, 30-day month and
/// 360-day year.
const VANA_HOUR_SECS: u32 = 144;
const VANA_DAY_SECS: u32 = 24 * VANA_HOUR_SECS;
const VANA_WEEK_SECS: u32 = 8 * VANA_DAY_SECS;
const VANA_MONTH_SECS: u32 = 30 * VANA_DAY_SECS;
const VANA_YEAR_SECS: u32 = 12 * VANA_MONTH_SECS;
/// The Vana'diel year at the epoch.
const VANA_EPOCH_YEAR: u32 = 886;
/// Days per moon step; the cycle has 12 steps.
const VANA_MOON_STEP_DAYS: u32 = 7;
const VANA_MOON_STEPS: u32 = 12;

/// 0xAA's fields for `seconds`, Earth seconds since the Vana'diel epoch, in
/// operand order: year, month (1-12), day (1-30), weekday (0-7), hour, minute
/// and moon step (0-11). Every division rounds down
/// (docs/chocobo-raising-research-20261202.md section 10).
fn vana_calendar(seconds: u32) -> [u32; 7] {
    [
        seconds / VANA_YEAR_SECS + VANA_EPOCH_YEAR,
        seconds % VANA_YEAR_SECS / VANA_MONTH_SECS + 1,
        seconds % VANA_MONTH_SECS / VANA_DAY_SECS + 1,
        seconds % VANA_WEEK_SECS / VANA_DAY_SECS,
        seconds % VANA_DAY_SECS / VANA_HOUR_SECS,
        seconds % VANA_HOUR_SECS * 60 / VANA_HOUR_SECS,
        seconds / VANA_DAY_SECS / VANA_MOON_STEP_DAYS % VANA_MOON_STEPS,
    ]
}
/// The trigger packet's num fields land in Work_Zone at this offset: Selbina's
/// Lucia event 221 reads num[0] as Work_Zone[2] and Southern San d'Oria event
/// 599 reads num[1..2] as Work_Zone[3..4], both in the retail event DATs.
const EVENT_PARAM_WORK_BASE: usize = 2;
const EVENT_PARAM_COUNT: usize = 8;
const JUMP_STACK_LEN: usize = 8;
// References-table index marker; low bits index it (XiEvents Event VM Functions.md).
const REFERENCE_FLAG: u32 = 0x8000;
const REFERENCE_INDEX_MASK: u32 = 0x7FFF;
/// `getworkofs` operand for the local player's race code (1..8), read by event
/// 710 to choose race-specific Gold World Pass item ids
/// (research/XiEvents/Event VM Functions.md; docs/gold-world-pass-rewards-paired-observations-20261202.json).
const PLAYER_RACE_OPERAND: u32 = 0x7F87;
/// `getworkofs` operand for the event entity's race. On the zone player
/// block that entity is the local player, so it reads [`PLAYER_RACE_OPERAND`]'s
/// value; zone 230 event 955 derives its player 0x66 talk-motion package from it
/// (research/XiEvents/Event VM Functions.md;
/// docs/cs955-player-talk-motion-paired-implement-846d-w56-20261221.json).
const ENTITY_RACE_OPERAND: u32 = 0x7F07;
/// QUERYWAIT stores this in `Work_Zone[0]` when the player cancels the menu.
const CHOICE_CANCELLED: u32 = 254;
/// QUERYWAIT2 (0x7F) stores 255 for the same cancel and runs on
/// (research/XiEvents/OpCodes/0x007F.md).
const CHOICE_CANCELLED_QUERYWAIT2: u32 = 255;
/// Opcodes one [`EventVm::step`] may run before it gives up — see the check
/// itself. Far above any authored run between yields, so it only ever fires on
/// a loop this VM cannot leave.
pub const OPCODE_BUDGET_PER_STEP: u32 = 100_000;

/// Work_Zone is one shared global array across every entity VM in the event
/// (research/XiEvents/Event VM Functions.md getworkofs: "Work_Zone is a shared
/// global array in FFXiMain.dll for the zone to use for all events"). Every VM
/// in a scene aliases the same cell, so a setworkofs, choice selection or
/// PENDINGNUM write in one VM is visible to the master and to siblings with no
/// copy. Arc<Mutex> rather than Rc<RefCell>: the session holds a VM across an
/// await in a spawned task, so the VM must stay Send.
type SharedWorkZone = Arc<Mutex<[u32; WORK_STORE_LEN]>>;

/// State retained by an actor context when its selected task changes.
#[derive(Debug)]
struct ActorExecutionState {
    work_local: [u32; WORK_LOCAL_LEN],
    jump_table: [u16; JUMP_STACK_LEN],
    jump_index: usize,
    movement: ActorMovement,
}

impl Default for ActorExecutionState {
    fn default() -> Self {
        Self {
            work_local: [0; WORK_LOCAL_LEN],
            jump_table: [0; JUMP_STACK_LEN],
            jump_index: 0,
            movement: ActorMovement::default(),
        }
    }
}

/// Actor movement persists while task-local goals are preempted or retired.
/// `scene` supplies its `Default`, which carries the initial speed.
#[derive(Debug)]
struct ActorMovement {
    position: Option<scene::EventPosition>,
    /// Authored MainSpeed units; movement converts these with EVENT_SPEED_SCALE.
    speed: i32,
    /// The actor's latest scripted walk is a 0x5A walk. Collision can hold the player's.
    /// Another actor's is drawn at its work height, so the ground pass publishes that height.
    walk_spatial: bool,
    /// The 0x33 floor-snap hold: the actor keeps its height over the ground pass.
    floor_snap_hold: bool,
    /// The last walk step asks the next ground pass to leave the height alone.
    skip_ground: bool,
    /// The latest 0x1F step is over no floor and is not committed.
    floorless_step: Option<scene::FloorlessStep>,
    /// The latest committed-walk step, for the ground pass of the next frame.
    step_origin: Option<scene::StepOrigin>,
}

type SharedActorState = Arc<Mutex<ActorExecutionState>>;

/// Ordinary dispatch around staged initialization
/// (`docs/event-global-init-observations.json`, `readiness_handoff`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DispatchGate {
    Open,
    /// Initialization ran; the next update dispatches nothing.
    Held,
    /// The held update ran; the next update dispatches.
    Opening,
}

/// Event interpreter with actor-local work and one scene task scheduler.
pub struct EventVm {
    scene: Option<scene::Scene>,
    scene_cancelled: bool,
    scene_actions: Vec<scene::SceneAction>,
    event_data: Vec<u8>,
    references: Vec<u32>,
    actor_state: SharedActorState,
    work_zone: SharedWorkZone,
    /// Alias the local player's canonical actor state, including from non-player tasks.
    shared_player: Option<SharedActorState>,
    exec_pointer: usize,
    speaker_index: u16,
    param_len: usize,
    /// Event-wide instruction signals; frame payloads retain their presentation owner.
    event_signals: Arc<Mutex<EventSignals>>,
    pending_message: Option<EventMessage>,
    message_publications: Vec<EventMessage>,
    /// Qualified MESSAGE publishes independently; other message families retain their existing bridge.
    message_uses_outbox: bool,
    pending_choice: Option<EventChoice>,
    /// Row descriptors written by 0xD4 cases 1, 3, 4 and 5 for the next
    /// query, by slot. The answer to that query clears them.
    query_rows: Vec<(u8, QuerySlot)>,
    selection_made: bool,
    /// Choreography cues emitted since the host last drained them — see
    /// [`Self::take_cues`].
    cues: Vec<EventCue>,
    /// 0x73 casts waiting out [`MAGIC_CAST_START_DELAY_SECS`] before they join `cues`.
    delayed_casts: Vec<(f32, EventCue)>,
    finished: bool,
    /// Set by the last [`step`](Self::step): whether it yielded
    /// [`StepResult::Waiting`] with none of the state [`Self::park`] names,
    /// the Park::Dead half of the host's liveness check.
    last_waiting: bool,
    /// The host force-cancelled the event (the liveness stall): the next
    /// [`step`](Self::step) reports [`StepResult::Cancelled`] whatever the VM
    /// was parked on.
    force_cancelled: bool,
    /// A fresh press of the event cancel input that the next owner
    /// [`step`](Self::step) reads after its actor pass, then drops.
    cancel_input: bool,
    /// The event took a cancel input press; see [`Self::take_cancel_input_taken`].
    cancel_input_taken: bool,
    /// Diagnostics: execution ran off the end of the bytecode without an
    /// END/EXECEND opcode. Kuluu ends the event here as a safety policy; it
    /// usually signals a decode or entry-point bug — see [`Self::ran_past_end`].
    ran_past_end: bool,
    /// Diagnostics: count of [`Self::eventgetcode`] operand reads that fell
    /// (fully or partly) past the end of the bytecode; each read yields 0 under
    /// Kuluu's bounded-read policy.
    /// `Cell` because reads happen through `&self` accessors.
    oob_reads: std::cell::Cell<u32>,
    /// Wait liveness; canonical scene records own WAIT/SLEEP and 0xB2 mode 0 time.
    wait: Option<Wait>,
    initial_tag: u8,
    /// The startup clock sample shared by all participants before ordinary dispatch.
    bootstrap_elapsed_secs: f32,
    /// Entry-zero passes held until every admitted participant context exists.
    staged_bootstrap: Option<Vec<scene::StagedInit>>,
    /// The readiness gate for ordinary dispatch after staged initialization.
    dispatch_gate: DispatchGate,
    standalone_wait_remaining: f32,
    step_elapsed: Option<f32>,
    /// Elapsed seconds at `step_inner` entry, kept after `arm_wait` takes `step_elapsed`.
    run_elapsed: f32,
    /// The last routine this run started makes the reference run its event pass twice in this
    /// frame, so a 0x1C WAIT armed later in the run loses two frame deltas (`routine_start`).
    event_pass_repeats: bool,
    routine_starts: routine_start::RoutineStarts,
    update_yielded: bool,
    /// Transport payload metadata; the shared SENDTAG marker owns its instruction gate.
    pending_ack: Option<PendingTag>,
    // research/XiPackets/world/server/0x00BF Result.
    a7_result: u32,
    /// 0xA6's response result: the MapNum the 0x10E s2c carried, which case 2
    /// writes into its work slot
    /// (research/XiEvents/OpCodes/0x00A6.md).
    a6_submap_num: u32,
    /// The selected task yielded on request admission or status, without a host timeout.
    parked_on_request: bool,
    /// Host-armed action holds the WAIT* family parks on; see [`ActionHold`].
    action_holds: Vec<ActionHold>,
    /// Host-armed move holds a non-player MOVE case 1 parks on; see
    /// [`MoveHold`].
    move_holds: Vec<MoveHold>,
    /// The retail entity Type byte of the actors this VM's
    /// `OP_LOADEXTSCHEDULER`/`OP_LOADEXTSCHEDULER2` opcodes name, keyed by the
    /// actor's server id and target index: the gate both motion resource
    /// readers apply before loading. An absent entry is Type 0 — retail's
    /// value when the entity has no back-ptr.
    /// Contract observed (static): the Type read defaults to 0,
    /// docs/reference-citation-events-vm-contracts.json.
    actor_types: std::collections::HashMap<u32, u8>,
    entity_positions: std::collections::HashMap<u32, scene::EventPosition>,
    /// Session publication mode, separate from raw scripts and explicit provider fixtures.
    identity_provider_attached: bool,
    /// Actions this VM's own `OP_LOADEVENTSCHEDULER2`/`OP_LOADEXTSCHEDULER`
    /// opcodes started within the current step, before the host has drained the
    /// cues and armed their holds. They bridge a loader to its WAIT* when both
    /// run in one pass; [`Self::take_cues`] and the start of each later
    /// [`step`](Self::step) clear them, so an action whose DAT the host cannot
    /// read falls through instead of holding forever.
    pending_action_starts: Vec<(ActorLookup, FourCc)>,
    /// Actions that the root or an earlier task started in the current scene
    /// pass. The scene step copies them into a task VM so a WAIT* in a later
    /// task holds on a motion a sibling started before the host armed it.
    sibling_action_starts: Vec<(ActorLookup, FourCc)>,
    /// Moves this VM's own MOVE case 0 started within the current step, before
    /// the host has drained the cue and armed its hold. They bridge a MOVE case 0
    /// to its case 1 when both run in one pass, with the lifetime of
    /// [`Self::pending_action_starts`].
    pending_move_starts: Vec<ActorLookup>,
    /// Motion holds the renderer's finish report releases instead of a timer:
    /// every routine the host plays and reports (`OP_SCHEDULOR`,
    /// `OP_LOADEVENTSCHEDULER2` non-fade, `OP_LOADEXTSCHEDULER`/
    /// `OP_LOADEXTSCHEDULER2`, `OP_MAPSCHEDULOR`) parks here while it runs. See
    /// [`Self::hold_action_pending`].
    pending_action_holds: Vec<(ActorLookup, FourCc)>,
    /// Set while execution is parked on a WAIT* opcode whose hold still has
    /// frames left, so [`Self::is_waiting`] keeps the host ticking it down.
    parked_on_action_hold: bool,
    /// The same for a non-player MOVE case 1 parked on its move hold.
    parked_on_move_hold: bool,
    /// The global weather forecast table 0x72 GETWEATHER reads
    /// (research/XiEvents/OpCodes/0x0072.md). The host loads it once from the
    /// forecast DATs and shares one copy across every VM it drives; `None` in a
    /// host that never injects it, where 0x72 advances without writing.
    weather_forecast: Option<Arc<ffxi_dat::weather::WeatherForecast>>,
    /// This task's accepted GETWEATHER request, consumed by its own next read.
    forecast: ForecastResource,
    /// The client game clock 0x83 reads. `None` in a host that never syncs
    /// it, where 0x83 advances without writing.
    game_clock: Option<ClientGameClock>,
    /// The local player's race code for [`PLAYER_RACE_OPERAND`]. `None` before
    /// the session knows the character's look, where the operand reads 0.
    player_race: Option<u8>,
    /// The local player's display name, NUL padded.
    player_name: Option<[u8; 16]>,
    /// Display names of the other actors by target index, for [`OP_B7`] case 1.
    actor_names: Arc<std::collections::HashMap<u16, String>>,
    /// Event-data provider entry 67, read by 0xDA. `None` means the provider or entry is absent.
    event_data_entry_67: Option<u32>,
    /// Alliance members with an open Mog House, read by [`OP_MOGHOUSE_VISIT`].
    mog_visit_members: MogVisitMembers,
    /// The shared Casting Time pane that [`OP_WINDOW`] case 9 reads. `None` in
    /// a host that never installs it, where case 9 writes 0 as for a closed pane.
    casting_time: Option<crate::CastingTimeReadout>,
    /// The race data opcode 0xBF reads. `None` in a host without
    /// a provider, where every read writes 0.
    chocobo_race_data: Option<crate::ChocoboRaceData>,
    /// The zone's range rects 0x82 RANGE_RECT hit-tests against
    /// (research/XiEvents/OpCodes/0x0082.md): every RID chunk of the event
    /// zone's resource DAT (ffxi-dat zone_interaction). The host loads it once
    /// per zone and shares one copy across every VM; empty when the host has no
    /// install, where 0x82 misses and jumps.
    zone_rects: Arc<Vec<ffxi_dat::zone_interaction::ZoneInteraction>>,
    /// The floor query the scene owner grounds its actors with. Only the VM that owns the
    /// scheduler reads it: actor work positions are shared, so task VMs need no copy.
    event_ground: Option<Arc<dyn scene::EventGround>>,
    /// Server ids of the actors that keep their server height. The scene owner reads it.
    server_height_holds: Arc<std::collections::HashSet<u32>>,
    /// The zone number 0xD4 case 0 opens the map on: retail's
    /// `pGlobalNowZone->ZoneNo`, injected by the host via
    /// [`Self::set_current_zone`] before driving
    /// (research/XiEvents/OpCodes/0x00D4.md).
    /// Contract observed (static): the reference reads the zone itself,
    /// docs/reference-citation-events-vm-contracts.json.
    current_zone: i32,
    /// The install's DAT root the VM resolves motion DATs against to read the
    /// authored routine lengths its WAIT* holds wait out: retail times those
    /// holds off the routine still running on the actor, and the routine's
    /// authored length is the one number the DATs pin down. Injected by the
    /// host via [`Self::set_dat_root`]; `None` in a host that never injects it,
    /// where [`Self::routine_length`] returns nothing and the WAIT* hold falls
    /// through instead of holding on a guessed length.
    /// Partial contract for the live WAIT* queries:
    /// docs/reference-citation-events-vm2-contracts.json.
    dat_root: Option<Arc<ffxi_dat::DatRoot>>,
    /// Authored routine lengths keyed by `(dat_id, tag, duration_override)`,
    /// misses included so a re-issued routine does not re-read its file. The
    /// `duration_override` is part of the key: the 0x45 operand 0/1 means
    /// "play the authored timing" while any other value IS the total frame
    /// count, so the same `(dat_id, tag)` can measure two different lengths.
    routine_lengths: std::collections::HashMap<(u32, FourCc, u16), Option<u32>>,
}

/// One event name slot: a name for `{SlotName:N}` text and a number that picks a
/// `{SlotChoice:N}` alternative
/// (docs/event-text-name-slot-codes-implement-1462-w47-20261222.json).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NameSlot {
    pub name: [u8; 16],
    pub number: i32,
}

struct EventSignals {
    completion: EventCompletion,
    /// The camera follows the player. 0x46 case 1 clears it, cases 0 and 3 set it, and case 2
    /// reads it. The host gives the camera back at event end, so each event starts with it set
    /// (docs/charts/npc-event-opcodes-stepped-over.md).
    camera_follows: bool,
    /// The integer delivery clock one update published; every task reads the same value.
    delivery_clock: DeliveryClockTicks,
    /// When the open countdown window reaches zero.
    timer_ends: Option<std::time::Instant>,
    /// The delivery-service readiness one update published.
    delivery_readiness: DeliveryReadiness,
    /// The host loader's motion residency for this update.
    motion_residency: MotionResidency,
    /// Motion resources a 0x5B or 0x66 found not resident, for the host loader.
    motion_requests: Vec<ExtSchedulerMotion>,
    /// The host loader's model residency for this update.
    model_residency: ModelResidency,
    /// Model loads the event's tasks started, for the host loader.
    model_requests: Vec<ModelRequest>,
    message_open: u8,
    send_tag_pending: bool,
    /// One enable state for all actor tasks. Kuluu completes setup when the VM starts.
    cancel_enable: CancelEnable,
    /// The current 16-bit event key that 0x52 case 2 must match.
    event_key: u16,
    /// A 0x52 case 2 request that waits for the post-actor check.
    server_cancel: ServerCancel,
    /// The open text-input window. The reference keeps one window flag and
    /// one reply buffer for the whole client, so every task reads the same.
    text_input: Option<EventTextInput>,
    /// The last reply, NUL-padded; a cancelled window leaves it zeroed.
    text_reply: [u8; TEXT_INPUT_LEN],
    /// The open window still waits for the player. Cases 0x01 and 0x31 hold
    /// on this flag; the answer clears it.
    text_input_pending: bool,
    /// A 0x71 string window waits for the server. Case 0x02 holds on this
    /// flag; s2c 0x052 case 3 (CancelInput) clears it.
    text_server_wait: bool,
    /// The 0x71 0x40 list window is open.
    list_window: bool,
    /// The pick 0x71 0x41 stores once the window closes. Zero after a cancel.
    list_pick: ListSelection,
    /// The open 0xCC 0x10 zone window.
    area_picker: Option<AreaPicker>,
    /// The closed zone window's result, which case 0x11 stores. 0 is a cancel.
    area_pick: i16,
    /// The four event string slots (identified binary at pin 4cb22de,
    /// `FFXiMain.unpacked.dll` sha256 `9ffe724c...`, table `0x10489eb8`,
    /// stride `0x100`). s2c 0x033 and 0x05D fill all four, s2c 0x059 fills
    /// slot 0 and zeroes the next slot's first byte, [`OP_WINDOW`] case 4
    /// writes one, and a `<1c><n>` text code prints slot n. Every task of the
    /// event shares the table
    /// (docs/packet-audit-pending-str-tables-implement-5f9d-w58-20261228.json).
    event_strings: [[u8; 16]; EVENT_STRING_SLOTS],
    /// The four pending-string slots (same build, table `0x10489468`, stride
    /// `0x100`). s2c 0x033, s2c 0x05D and [`OP_WINDOW`] case 4 write it, and
    /// case 1 reads it. s2c 0x059 does not write it, so case 1 keeps the old
    /// pending string after a World Pass reply
    /// (docs/packet-audit-pending-str-tables-implement-5f9d-w58-20261228.json).
    pending_strings: [[u8; 16]; EVENT_STRING_SLOTS],
    /// The slots [`OP_NAME_SLOT`] writes. The reference keeps them across
    /// events; Kuluu starts each event clear, and each traced event writes a
    /// slot before it prints it.
    name_slots: [NameSlot; NAME_SLOTS],
    /// The 0x9D case 2 tables. The master and its request tasks share them;
    /// event start clears them.
    string_tables: [Option<RegisteredTable>; STRING_TABLE_COUNT],
    /// The song that plays: the host's song at event start, then the last one
    /// an 0x5C MUSIC case set. `None` when the host named none. The reference
    /// has one music server for the client, so every actor task sees the same
    /// song. It starts a load only when the song changes.
    music_track: Option<u16>,
    /// The host's music player. `None` when the host installs no readout.
    music: Option<crate::MusicReadout>,
    /// The item the event's item-information card shows, or `None` when it
    /// is closed. 0x93 and 0xCC cases 0/1/3 write it; the reference keeps one
    /// item-info window for the whole client, so every task shares it.
    item_card: Option<u16>,
    /// The 0x67 message position, until 0x68 or event end.
    message_position: MessagePosition,
    /// The tabula view 0x71 case 0x20 opened, until case 0x21 or event end.
    maze_view: Option<MazeTabulaView>,
    /// Wait units left on the music load the last song change started.
    /// 0x9A MUSICREADWAIT holds every task that reaches it until zero.
    music_load_units: f32,
    routine_timers: routine_timer::RoutineTimers,
    /// The pass counter that 0x34 and 0x35 share. Event start resets it with the signals.
    map_load_passes: u16,
    /// The abort marker of the current actor pass; see [`ActorPass`].
    actor_pass: ActorPass,
    /// Set by a sending 0x8C case and cleared by the s2c 0x031 reply. The
    /// reference keeps it across events; Kuluu starts each event clear.
    recipe_pending: bool,
    /// Set by a sending 0x87/0x88 case and cleared by the s2c 0x059 reply or
    /// event start. Kuluu clears it at event start with the other signals.
    world_pass_pending: bool,
    /// The 0xB3 descriptor and ranking window flags shared by the event's tasks.
    ranking: ranking::RankingState,
    /// The source 0x12 and 0x13 draw from, one sequence for all the event's tasks.
    random: EventRandom,
    /// The one text roll of the client, from 0x71 case 0x50 until case 0x51.
    text_roll: Option<TextRoll>,
    /// The host reported that the last line of the roll left the screen.
    text_roll_ended: bool,
}

/// A 0x9D case 2 table: the registering block's event data from the
/// registered offset on, and that block's References. Case 3 resolves an
/// entry's operand word through these References, not the reader's.
#[derive(Clone)]
struct RegisteredTable {
    data: Arc<[u8]>,
    references: Arc<[u32]>,
}

impl Default for EventSignals {
    fn default() -> Self {
        Self {
            completion: EventCompletion::default(),
            camera_follows: true,
            delivery_clock: DeliveryClockTicks::default(),
            timer_ends: None,
            delivery_readiness: DeliveryReadiness::default(),
            motion_residency: MotionResidency::default(),
            motion_requests: Vec::new(),
            model_residency: ModelResidency::default(),
            model_requests: Vec::new(),
            message_open: 0,
            send_tag_pending: false,
            cancel_enable: CancelEnable::started(),
            event_key: 0,
            server_cancel: ServerCancel::default(),
            text_input: None,
            text_reply: [0; TEXT_INPUT_LEN],
            text_input_pending: false,
            text_server_wait: false,
            list_window: false,
            list_pick: ListSelection::default(),
            area_picker: None,
            area_pick: 0,
            event_strings: [[0; 16]; EVENT_STRING_SLOTS],
            pending_strings: [[0; 16]; EVENT_STRING_SLOTS],
            name_slots: [NameSlot::default(); NAME_SLOTS],
            string_tables: std::array::from_fn(|_| None),
            item_card: None,
            message_position: MessagePosition::default(),
            maze_view: None,
            text_roll: None,
            text_roll_ended: false,
            music_track: None,
            music: None,
            music_load_units: 0.0,
            routine_timers: routine_timer::RoutineTimers::default(),
            map_load_passes: 0,
            actor_pass: ActorPass::Continue,
            recipe_pending: false,
            world_pass_pending: false,
            ranking: ranking::RankingState::default(),
            random: EventRandom::default(),
        }
    }
}

// The resident cache outlives requests; each task owns its own consumable result.
#[derive(Default)]
enum ForecastResource {
    /// No request is outstanding: a read has nothing to consume.
    #[default]
    Unavailable,
    Ready {
        forecast: Arc<ffxi_dat::weather::WeatherForecast>,
        bank: ffxi_dat::weather::ForecastBank,
    },
}

/// Whole sixtieths of a second the host published for the last update, with its
/// fractional carry already folded in. Zero is a valid value; it is never floored or capped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeliveryClockTicks(pub u32);

/// What the delivery service answers a 0xB2 mode 1 poll.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DeliveryReadiness {
    /// No delivery service exists; the poll holds.
    #[default]
    ServiceAbsent,
    /// The service exists but is busy or its other facts block; the poll holds.
    NotReady,
    /// The poll releases.
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Wait {
    remaining_units: f32,
}

/// A running action the host told the VM about, so the WAIT* family can hold
/// the way retail's IsMovingAction does. Armed by the host from the
/// DAT-authored routine length when it publishes a motion cue the renderer
/// plays without a finish report (the `OP_LOADEVENTSCHEDULER2` fades); the VM
/// invents no hold of its own, so an un-armed wait falls through.
/// Partial contract for IsMovingAction: docs/reference-citation-events-vm2-contracts.json.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ActionHold {
    actor: ActorLookup,
    key: FourCc,
    remaining_units: f32,
}

/// A running move the host told the VM about, so a non-player MOVE case 1 can
/// hold the way retail's arrival test does. Armed by the host from its own
/// distance and speed when it publishes an [`EventCue::ActorMove`]; with none
/// armed the case falls through.
/// Partial contract for the 0x1F arrival test: docs/reference-citation-events-vm-contracts.json.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MoveHold {
    actor: ActorLookup,
    remaining_units: f32,
}

/// `WaitTime` decrements by `GetFrameDelay()`, which counts 1/60ths of a
/// second: research/XiEvents/OpCodes/0x005A.md scales it by `0.016666668` and
/// 0x0031.md divides it by 60.0 for per-second motion.
const WAIT_UNITS_PER_SEC: f32 = 60.0;

/// Absorbs the f32 residue when whole frame steps sum to a hold's length.
const HOLD_EXPIRED_UNITS: f32 = 1.0e-3;

/// The wait clock of one frame: the whole sixtieths of its time, at least one.
/// A 34 ms frame is 2.04 sixtieths and counts 2, as the reference counter does.
/// A frame with no time passed counts nothing.
fn whole_wait_units(elapsed: f32) -> f32 {
    if elapsed > 0.0 {
        (elapsed * WAIT_UNITS_PER_SEC).floor().max(1.0)
    } else {
        0.0
    }
}

/// Reference observation (docs/music-read-wait-load-hold-20261214.json): after
/// a song change, the music server's loaded song caught up with the requested
/// one 38 frames later at the 30 fps baseline, three times in Southern San
/// d'Oria event 908. 0x9A MUSICREADWAIT held the closing fade to black for
/// that load. It is the longest hold: a clock ends it, whatever the player's
/// mute, volume or audio device.
const MUSIC_LOAD_UNITS: f32 = 38.0 / 30.0 * WAIT_UNITS_PER_SEC;

/// Reference observation (docs/survival-guide-departure-vm-wait-20261214.json):
/// a 0x73 cast's `main` routine starts 4 frames at 30 fps after the opcode runs,
/// while a 0x45 scheduler on a resident event DAT starts the same frame. The VM
/// does not wait for it: a following 0x1C WAIT counts from the opcode.
const MAGIC_CAST_START_DELAY_SECS: f32 = 4.0 / 30.0;

/// `0x6F` SLEEP authors no operand and loads this fixed duration
/// (research/XiEvents/OpCodes/0x006F.md).
const SLEEP_WAIT_UNITS: f32 = 16.0;

/// The event random number source. It is seeded from the host's hash
/// randomness unless [`EventVm::seed_random`] replaces the seed.
struct EventRandom(u64);

impl Default for EventRandom {
    fn default() -> Self {
        use std::hash::{BuildHasher, Hasher};
        let hasher = std::collections::hash_map::RandomState::new().build_hasher();
        Self(hasher.finish())
    }
}

impl EventRandom {
    /// A SplitMix64 step, cut to 0..=[`EVENT_RAND_MAX`].
    fn draw(&mut self) -> i32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (mixed ^ (mixed >> 31)) as i32 & EVENT_RAND_MAX
    }
}

impl EventVm {
    /// Start `event_id` from `block` (the actor's event block), with
    /// `speaker_index` as the talking entity's target index and `params` the
    /// trigger packet's numeric parameters (`num[8]`; empty for a 0x32 trigger).
    /// `None` if the block has no such event.
    pub fn start(
        block: &EventBlock,
        event_id: u16,
        speaker_index: u16,
        params: Vec<i32>,
    ) -> Option<Self> {
        Self::start_with_elapsed(block, event_id, speaker_index, params, Duration::ZERO)
    }

    pub(crate) fn start_with_elapsed(
        block: &EventBlock,
        event_id: u16,
        speaker_index: u16,
        params: Vec<i32>,
        elapsed: Duration,
    ) -> Option<Self> {
        let mut vm = Self::prepare(block, event_id, speaker_index, params, elapsed)?;
        vm.run_initial_entry(block);
        Some(vm)
    }

    pub(crate) fn prepare(
        block: &EventBlock,
        event_id: u16,
        speaker_index: u16,
        params: Vec<i32>,
        elapsed: Duration,
    ) -> Option<Self> {
        let ordinal = block.event_ordinal(event_id)?;
        let exec_pointer = usize::from(block.event_offsets[ordinal]);
        let mut vm = Self::start_at(block, exec_pointer, speaker_index, params);
        vm.initial_tag = ordinal as u8;
        vm.bootstrap_elapsed_secs = elapsed.as_secs_f32();
        vm.event_signals.lock().unwrap().event_key = event_id;
        Some(vm)
    }

    /// Entry zero uses this participant's providers, actor work, timer and event-wide outputs.
    /// Selected dispatch restarts at its directory offset with fresh task-local yield state.
    pub(crate) fn run_initial_entry(&mut self, block: &EventBlock) {
        let Some(&entry) = block.event_offsets.first() else {
            return;
        };
        let selected_entry = std::mem::replace(&mut self.exec_pointer, usize::from(entry));
        let selected_speaker = self.speaker_index;
        self.speaker_index = ActorLookup(block.actor)
            .target_index()
            .unwrap_or(selected_speaker);
        self.step_elapsed = Some(self.bootstrap_elapsed_secs);
        self.step_inner();
        self.step_elapsed = None;
        self.exec_pointer = selected_entry;
        self.speaker_index = selected_speaker;
        self.finished = false;
        self.wait = None;
        self.parked_on_request = false;
        self.update_yielded = false;
    }

    pub fn driving_block(
        dat: &ffxi_dat::event_dat::EventDat,
        actor: u32,
        event_id: u16,
    ) -> Option<(&EventBlock, ffxi_dat::event_dat::EventBlockSource)> {
        let resolved = dat.block_for_event(actor, event_id)?;
        let entry = resolved.0.event_entry(event_id)?;
        if resolved.0.event_data.get(entry) != Some(&OP_END) {
            return Some(resolved);
        }
        // research/XiEvents/Event VM Functions.md InitEvent2 initializes all
        // participants. A sole non-END participant can drive an otherwise empty trigger.
        let mut driver = None;
        for block in &dat.blocks {
            let Some(entry) = block.event_entry(event_id) else {
                continue;
            };
            match block.event_data.get(entry) {
                Some(&OP_END) => {}
                Some(_) if block.event_entry_exact(event_id).is_some() && driver.is_none() => {
                    driver = Some(block)
                }
                _ => return Some(resolved),
            }
        }
        Some(
            driver
                .map(|block| {
                    (
                        block,
                        ffxi_dat::event_dat::EventBlockSource::SoleOwnerElsewhere,
                    )
                })
                .unwrap_or(resolved),
        )
    }

    /// Plan matching participants in DAT order, retaining their full directory ordinals.
    /// Wildcard and selected-END entries still require actor contexts and initialization.
    pub fn owner_blocks(
        dat: &ffxi_dat::event_dat::EventDat,
        event_id: u16,
    ) -> Vec<(&EventBlock, usize)> {
        dat.blocks
            .iter()
            .filter_map(|block| {
                block
                    .event_ordinal(event_id)
                    .map(|ordinal| (block, ordinal))
            })
            .collect()
    }

    fn start_at(
        block: &EventBlock,
        exec_pointer: usize,
        speaker_index: u16,
        params: Vec<i32>,
    ) -> Self {
        let mut work_zone = [0; WORK_STORE_LEN];
        for (slot, value) in work_zone[EVENT_PARAM_WORK_BASE..][..EVENT_PARAM_COUNT]
            .iter_mut()
            .zip(&params)
        {
            *slot = *value as u32;
        }
        Self::start_at_shared(
            block,
            exec_pointer,
            speaker_index,
            params,
            Arc::new(Mutex::new(work_zone)),
        )
    }

    /// [`Self::start_at`] over the event's shared Work_Zone cell: owner and
    /// REQSET children alias the master's cell instead of snapshotting it
    /// (retail keeps one global Work_Zone that every sibling VM reads,
    /// docs/reference-citation-events-vm3-contracts.json; see
    /// [`SharedWorkZone`]).
    fn start_at_shared(
        block: &EventBlock,
        exec_pointer: usize,
        speaker_index: u16,
        params: Vec<i32>,
        work_zone: SharedWorkZone,
    ) -> Self {
        Self {
            scene: None,
            scene_cancelled: false,
            scene_actions: Vec::new(),
            event_data: block.event_data.clone(),
            references: block.references.clone(),
            actor_state: Arc::new(Mutex::new(ActorExecutionState::default())),
            work_zone,
            shared_player: None,
            exec_pointer,
            speaker_index,
            param_len: params.len().min(EVENT_PARAM_COUNT),
            event_signals: Arc::new(Mutex::new(EventSignals::default())),
            pending_message: None,
            message_publications: Vec::new(),
            message_uses_outbox: false,
            pending_choice: None,
            query_rows: Vec::new(),
            selection_made: false,
            cues: Vec::new(),
            delayed_casts: Vec::new(),
            finished: false,
            last_waiting: false,
            force_cancelled: false,
            cancel_input: false,
            cancel_input_taken: false,
            ran_past_end: false,
            wait: None,
            initial_tag: 0,
            bootstrap_elapsed_secs: 0.0,
            staged_bootstrap: None,
            dispatch_gate: DispatchGate::Open,
            standalone_wait_remaining: -1.0,
            step_elapsed: None,
            run_elapsed: 0.0,
            event_pass_repeats: false,
            routine_starts: Default::default(),
            update_yielded: false,
            pending_ack: None,
            a7_result: 0,
            a6_submap_num: 0,
            parked_on_request: false,
            action_holds: Vec::new(),
            move_holds: Vec::new(),
            actor_types: std::collections::HashMap::new(),
            entity_positions: std::collections::HashMap::new(),
            identity_provider_attached: false,
            pending_action_starts: Vec::new(),
            sibling_action_starts: Vec::new(),
            pending_move_starts: Vec::new(),
            pending_action_holds: Vec::new(),
            parked_on_action_hold: false,
            parked_on_move_hold: false,
            weather_forecast: None,
            forecast: ForecastResource::default(),
            game_clock: None,
            player_race: None,
            player_name: None,
            actor_names: Arc::default(),
            event_data_entry_67: None,
            mog_visit_members: [None; MOG_VISIT_SLOTS],
            casting_time: None,
            zone_rects: Arc::new(Vec::new()),
            event_ground: None,
            server_height_holds: Arc::default(),
            current_zone: 0,
            dat_root: None,
            chocobo_race_data: None,
            routine_lengths: std::collections::HashMap::new(),
            oob_reads: std::cell::Cell::new(0),
        }
    }

    /// The message parameters: the packet parameters, then the extension
    /// when the event wrote one. The extension starts at index 8.
    fn params(&self) -> Vec<i32> {
        let store = self.work_zone.lock().unwrap();
        let signed = |values: &[u32]| values.iter().map(|&value| value as i32).collect::<Vec<_>>();
        if store[PARAM_EXT_WRITTEN] == 0 {
            return signed(&store[EVENT_PARAM_WORK_BASE..][..self.param_len]);
        }
        let mut params = signed(&store[EVENT_PARAM_WORK_BASE..][..EVENT_PARAM_COUNT]);
        params.extend(signed(&store[PARAM_EXT_STORE..][..PARAM_EXT_LEN]));
        params
    }

    /// Drain MESSAGE publications without running or retaining their producing tasks.
    pub fn take_message_publications(&mut self) -> Vec<EventMessage> {
        std::mem::take(&mut self.message_publications)
    }

    /// Clear the shared message marker and this task's retained payload after dismissal.
    /// Legacy frame-holder routing also delivers dismissal to its producing child.
    /// Shared-marker evidence: docs/event-message-publication-observations.json.
    /// Legacy notes: research/XiEvents/OpCodes/0x001D.md and 0x0023.md.
    pub fn dismiss_message(&mut self) {
        self.event_signals.lock().unwrap().message_open = MESSAGE_OPEN_NONE;
        self.pending_message = None;
        if let Some(key) = self.open_frame_holder() {
            self.with_task_vm(key, |vm| vm.dismiss_message());
            self.clear_frame_holder();
        }
    }

    fn message_open(&self) -> u8 {
        self.event_signals.lock().unwrap().message_open
    }

    /// A message frame the host has not dismissed yet: retail's
    /// `PTR_TalkWinFlag` for the message half of the talk window. The menu
    /// half is `pending_choice`, checked by the QUERYWAIT arms themselves.
    /// The retail flag is unverified: no pinned read of that name is recorded.
    fn message_frame_open(&self) -> bool {
        (!self.message_uses_outbox && self.pending_message.is_some())
            || self.message_open() == MESSAGE_OPEN_AWAITING
    }

    /// Step past an instruction of `width` bytes and end this task's pass, the
    /// way the reference handlers that advance and then set the yield flag do.
    fn advance_and_yield(&mut self, width: usize) -> StepResult {
        self.exec_pointer += width;
        self.update_yielded = true;
        StepResult::Waiting
    }

    /// The 0x25 and 0x7F path with no menu armed: close the talk window, step
    /// past the opcode and yield. An open message frame is closed, not waited on.
    fn querywait_without_menu(&mut self) -> StepResult {
        if self.message_frame_open() {
            self.dismiss_message();
        }
        self.advance_and_yield(QUERYWAIT_SIZE)
    }

    /// Mark the open message invalid so the next MESWAIT force-cancels the
    /// event (research/XiEvents/OpCodes/0x0023.md) — the Esc-on-message path.
    pub fn cancel_message(&mut self) {
        if self.scene_waiting() {
            self.scene = None;
            self.scene_actions.clear();
            self.scene_cancelled = true;
        }
        self.event_signals.lock().unwrap().message_open = MESSAGE_OPEN_INVALID;
    }

    /// The open text-input window, if a 0x71 case opened one and the host has
    /// not answered it yet.
    pub fn text_input(&self) -> Option<EventTextInput> {
        self.event_signals.lock().unwrap().text_input
    }

    /// The item the event's item-information card shows (0x93 and 0xCC cases
    /// 0, 1 and 3), or `None` when the card is closed.
    pub fn item_card(&self) -> Option<u16> {
        self.event_signals.lock().unwrap().item_card
    }

    /// Open the item-information card for `item`, or close it when `item` is 0.
    fn set_item_card(&self, item: u16) {
        self.event_signals.lock().unwrap().item_card = (item != 0).then_some(item);
    }

    /// The Maze tabula view the event has open.
    pub fn maze_view(&self) -> Option<MazeTabulaView> {
        self.event_signals.lock().unwrap().maze_view
    }

    /// 0x71 case 0x20: read the seven operands and open the view.
    fn open_maze_view(&self) {
        let item = self.getworkofs(MAZE_VIEW_ITEM_OFS, 0) as u16;
        let mut exdata = [0u8; MAZE_VIEW_EXDATA_DWORDS * 4];
        for (i, chunk) in exdata.chunks_mut(4).enumerate() {
            let value = self.getworkofs(MAZE_VIEW_ITEM_OFS + 2 * (i + 1), 0);
            chunk.copy_from_slice(&value.to_le_bytes());
        }
        self.event_signals.lock().unwrap().maze_view = Some(MazeTabulaView { item, exdata });
    }

    /// Answer the open text-input window. `Some` stores the first 16 bytes
    /// of the typed text; `None` is the cancel path, which zeroes the buffer
    /// as the window callback does. Either way the window closes, the player
    /// answer flag clears, and the next step lets the poll advance.
    pub fn submit_text_input(&mut self, text: Option<&str>) {
        let mut signals = self.event_signals.lock().unwrap();
        signals.text_reply = [0; TEXT_INPUT_LEN];
        if let Some(text) = text {
            let bytes = text.as_bytes();
            let len = bytes.len().min(TEXT_INPUT_LEN);
            signals.text_reply[..len].copy_from_slice(&bytes[..len]);
        }
        signals.text_input = None;
        signals.text_input_pending = false;
    }

    /// Whether 0x71 0x40 has a list window open that the player has not
    /// answered.
    pub fn list_window_open(&self) -> bool {
        self.event_signals.lock().unwrap().list_window
    }

    /// Close the open list window. `None` is the cancel path, which leaves the
    /// three destinations zero.
    pub fn submit_list_selection(&mut self, pick: Option<ListSelection>) {
        let mut signals = self.event_signals.lock().unwrap();
        if std::mem::take(&mut signals.list_window) {
            signals.list_pick = pick.unwrap_or_default();
        }
    }

    /// The zone window the player has not answered.
    pub fn area_picker(&self) -> Option<AreaPicker> {
        self.event_signals.lock().unwrap().area_picker
    }

    /// Close the open zone window with the picked zone id. 0 is the cancel
    /// path.
    pub fn answer_area_picker(&mut self, zone: i16) {
        let mut signals = self.event_signals.lock().unwrap();
        if signals.area_picker.take().is_some() {
            signals.area_pick = zone;
        }
    }

    /// s2c 0x052 case 3 (CancelInput) clears the string window's server wait
    /// that 0x71 case 0x02 polls.
    pub fn acknowledge_text_server_wait(&mut self) {
        self.event_signals.lock().unwrap().text_server_wait = false;
        self.for_each_child_vm(&mut |vm| vm.acknowledge_text_server_wait());
    }

    /// Record the player's menu selection (0-based, or [`u32::MAX`] to cancel)
    /// into `Work_Zone[0]` — the slot QUERYWAIT writes and subsequent `if`
    /// opcodes branch on — so the next [`step`](Self::step) advances past
    /// QUERYWAIT. When a child request holds the open menu frame, the selection
    /// lands in that child's Work_Zone instead (see
    /// [`Self::dismiss_message`]).
    /// The answer closes presentation even when task preemption delays QUERYWAIT.
    pub fn select_choice(&mut self, index: Option<u32>) {
        // The answered query closes the talk window even when an outbox
        // MESSAGE line left the shared marker open; otherwise the query
        // stays drawn over the cutscene until the next dialogue line.
        self.event_signals.lock().unwrap().message_open = MESSAGE_OPEN_NONE;
        self.pending_message = None;
        if let Some(key) = self.open_frame_holder() {
            self.with_task_vm(key, |vm| vm.select_choice(index));
            self.clear_frame_holder();
            return;
        }
        self.work_zone.lock().unwrap()[0] = index.unwrap_or(CHOICE_CANCELLED);
        self.selection_made = true;
    }

    pub fn exec_pointer(&self) -> usize {
        self.exec_pointer
    }

    /// The opcode byte the VM is parked on, for the host's stall diagnostics;
    /// 0 (a Kuluu placeholder, not an original value) when the pointer ran past
    /// the end of the bytecode.
    pub fn current_opcode(&self) -> u8 {
        self.event_data.get(self.exec_pointer).copied().unwrap_or(0)
    }

    /// Whether the instruction at the exec pointer pushes a return address:
    /// 0x1A, or the 0x9D case 7 indexed call. Both share the per-actor jump
    /// stack, so both yield in place when it is full.
    fn at_call(&self) -> bool {
        match self.current_opcode() {
            OP_JUMP => true,
            OP_STRINGOPS => self.event_data.get(self.exec_pointer + 1) == Some(&INDEXED_CALL),
            _ => false,
        }
    }

    /// The timed wait's remaining units (1/60 s, the [`Self::tick`] clock),
    /// 0 when no wait is held: the host's liveness check watches it move.
    pub fn wait_units_remaining(&self) -> f32 {
        self.wait.as_ref().map_or(0.0, |w| w.remaining_units)
    }

    /// The remaining units (1/60 s, the [`Self::tick`] clock) of a move this
    /// VM or one of its descendants is parked on, 0 when no move is running:
    /// the host's liveness check watches it move the way it watches the timed
    /// wait's. A scene-latched player walk and a host-armed move hold both
    /// count (research/XiEvents/OpCodes/0x001F.md: case 1 holds while the
    /// move still has frames left).
    pub fn move_units_remaining(&self) -> f32 {
        let holds = self
            .move_holds
            .iter()
            .map(|h| h.remaining_units)
            .fold(0.0f32, f32::max);
        self.scene_move_units().max(holds)
    }

    /// Classify completed updates and remaining holds for the host's liveness check.
    /// Completed updates resume without a clock. Timed waits require ticking, and external holds require release.
    /// A nonadvancing yield with no release source is stale immediately.
    pub fn park(&self) -> Park {
        if self.force_cancelled {
            return Park::None;
        }
        if self.frame_displayed() || self.text_input().is_some() || self.area_picker().is_some() {
            return Park::Frame;
        }
        if self.completion_pending() {
            return Park::EventCompletion;
        }
        if self.wait.is_some() {
            return Park::TimedWait;
        }
        if let Some(park) = self.recipe_park() {
            return park;
        }
        if let Some(park) = self.world_pass_park() {
            return park;
        }
        if let Some(park) = self.ranking_park() {
            return park;
        }
        if self.update_yielded {
            return Park::Yield;
        }
        if self.parked_on_action_hold || self.parked_on_move_hold {
            return Park::Hold;
        }
        let full_stack_yield = self.last_waiting
            && !self.finished
            && self.return_stack().lock().unwrap().jump_index == JUMP_STACK_LEN
            && self.at_call();
        if self.parked_on_request && !self.owns_scheduler() {
            return Park::RequestWait;
        }
        if self.scene_holding() {
            return if self.scene_requests_call_stack_full(full_stack_yield) {
                Park::CallStackFull
            } else if self.scene_requests_waiting() {
                Park::RequestWait
            } else if self.position_reply_pending() {
                Park::PositionReply
            } else {
                Park::Hold
            };
        }
        if self.pending_tag().is_some() {
            return Park::ServerAck;
        }
        if full_stack_yield {
            return Park::CallStackFull;
        }
        if self.completion_pending() || self.event_tasks_idle() {
            return Park::EventCompletion;
        }
        if self.last_waiting {
            return Park::Dead;
        }
        Park::None
    }

    /// End the event from the host side (the liveness stall): the next
    /// [`step`](Self::step) reports [`StepResult::Cancelled`] whatever the VM
    /// was parked on, and the pending tag, holds and children are dropped
    /// with it (research/XiPackets/world/client/0x005B).
    pub fn force_cancel(&mut self) {
        self.force_cancelled = true;
        {
            let mut signals = self.event_signals.lock().unwrap();
            signals.completion.request(true);
            signals.completion.phase = CompletionPhase::Running;
        }
        self.forecast = ForecastResource::Unavailable;
        self.finished = true;
        self.pending_ack = None;
        self.scene_actions.clear();
        self.message_publications.clear();
        self.event_signals.lock().unwrap().send_tag_pending = false;
        self.wait = None;
        self.action_holds.clear();
        self.move_holds.clear();
        self.pending_action_holds.clear();
        self.parked_on_action_hold = false;
        self.parked_on_move_hold = false;
        self.pending_message = None;
        self.pending_choice = None;
        self.selection_made = false;
        self.event_signals.lock().unwrap().message_open = MESSAGE_OPEN_NONE;
        self.event_signals.lock().unwrap().item_card = None;
        self.event_signals.lock().unwrap().maze_view = None;
        self.event_signals
            .lock()
            .unwrap()
            .message_position
            .set(None);
        let mut cancel = |child: &mut EventVm| child.force_cancel();
        self.for_each_child_vm(&mut cancel);
    }

    /// Drain the [`EventCue`]s the staging opcodes emitted, in execution order.
    /// They accumulate across [`step`](Self::step) calls (one step can emit
    /// several), so the host drains after each step rather than reading a
    /// per-step return value.
    pub fn take_cues(&mut self) -> Vec<EventCue> {
        // No tick reaches a finished VM, so a cast still in its start delay goes out now.
        if self.finished {
            self.release_delayed_casts(f32::INFINITY);
        }
        let cues = std::mem::take(&mut self.cues);
        self.pending_action_starts.clear();
        self.pending_move_starts.clear();
        if let Some(scene) = &self.scene {
            cues.into_iter()
                .map(|cue| cue.resolve_event_actor(ActorLookup(scene.actor)))
                .map(|cue| cue.map_actors(|target| self.resolve_member_lookup(target)))
                .collect()
        } else {
            cues
        }
    }

    /// True if the program counter ran off the end of the bytecode without an
    /// END/EXECEND opcode. As a Kuluu safety policy the event still finishes
    /// with [`StepResult::Done`]; the flag distinguishes this from a normal END.
    /// The original's behavior past the end of its allocation is not recorded
    /// and is not assumed to be zero or otherwise defined.
    pub fn ran_past_end(&self) -> bool {
        self.ran_past_end
    }

    /// Number of `eventgetcode` operand reads that fell (fully or partly) past
    /// the end of the bytecode; each such read yielded 0 by Kuluu policy.
    pub fn oob_reads(&self) -> u32 {
        self.oob_reads.get()
    }

    /// `Work_Zone[index]` as a signed value. `Work_Zone[1]` is the event-end
    /// result the client returns in the 0x05B `EndPara`
    /// (research/XiPackets/world/client/0x005B).
    pub fn work_zone(&self, index: usize) -> i32 {
        self.work_zone
            .lock()
            .unwrap()
            .get(index)
            .copied()
            .unwrap_or(0) as i32
    }

    /// Arm a hold for `key` on `actor` lasting `units` (1/60 s, the same clock
    /// as [`Self::tick`]). Replaces an existing hold for the same pair, timed
    /// or pending: last arm wins both ways. The event-entity selector resolves
    /// against the running scene's actor, the way
    /// [`EventCue::resolve_event_actor`] does, so the host passes the
    /// unresolved lookup it got from the cue.
    pub fn hold_action(&mut self, actor: ActorLookup, key: FourCc, units: f32) {
        let actor = self.resolve_hold_actor(actor);
        self.action_holds
            .retain(|h| !(h.actor == actor && h.key == key));
        self.pending_action_holds
            .retain(|(a, k)| !(a == &actor && k == &key));
        self.action_holds.push(ActionHold {
            actor,
            key,
            remaining_units: units,
        });
    }

    /// Arm a motion hold with no length of its own: the host plays the routine
    /// in the renderer and releases it via [`Self::release_action_hold`] when
    /// the renderer reports the routine finished, instead of by a timer.
    /// Replaces any timed or pending hold for the same pair, the way
    /// [`Self::hold_action`] does.
    pub fn hold_action_pending(&mut self, actor: ActorLookup, key: FourCc) {
        let actor = self.resolve_hold_actor(actor);
        self.action_holds
            .retain(|h| !(h.actor == actor && h.key == key));
        self.pending_action_holds
            .retain(|(a, k)| !(a == &actor && k == &key));
        self.pending_action_holds.push((actor, key));
    }

    /// Release the motion hold the renderer's finish report names.
    /// No-op when nothing is pending for the pair, so a report for a routine
    /// outside the pending set (stopped, superseded, event ended) is safe.
    pub fn release_action_hold(&mut self, actor: ActorLookup, key: FourCc) {
        if key == TEXT_ROLL_HOLD_KEY {
            self.end_text_roll_movement();
        }
        let actor = self.resolve_hold_actor(actor);
        self.pending_action_holds
            .retain(|(a, k)| !(a == &actor && k == &key));
    }

    /// Drop every hold and same-pass start of the zone routine `key`, the
    /// state 0x54 polls, after a 0x51 stopped that routine.
    pub(crate) fn release_zone_routine(&mut self, key: FourCc) {
        let zone_routine =
            |actor: &ActorLookup, k: &FourCc| *actor == ActorLookup::ZONE && *k == key;
        self.action_holds
            .retain(|h| !zone_routine(&h.actor, &h.key));
        self.pending_action_holds
            .retain(|(a, k)| !zone_routine(a, k));
        self.pending_action_starts
            .retain(|(a, k)| !zone_routine(a, k));
        self.sibling_action_starts
            .retain(|(a, k)| !zone_routine(a, k));
    }

    /// Replace the entity Type table the `OP_LOADEXTSCHEDULER`/
    /// `OP_LOADEXTSCHEDULER2` gate reads (see [`Self::actor_type`]). The session
    /// calls this with its current map before every drive, so a late entity
    /// update lands before the next step.
    pub fn set_actor_types(&mut self, types: &std::collections::HashMap<u32, u8>) {
        self.actor_types = types.clone();
        let mut update = |child: &mut EventVm| child.set_actor_types(types);
        self.for_each_child_vm(&mut update);
    }

    pub fn set_entity_positions(
        &mut self,
        positions: &std::collections::HashMap<u32, scene::EventPosition>,
    ) {
        self.entity_positions.clone_from(positions);
        let mut update = |child: &mut EventVm| child.set_entity_positions(positions);
        self.for_each_child_vm(&mut update);
    }

    /// Install the shared resident forecast cache for this VM and its children.
    /// Existing requests retain their snapshot until consumption, replacement, or event disposal.
    pub fn set_weather_forecast(
        &mut self,
        forecast: std::sync::Arc<ffxi_dat::weather::WeatherForecast>,
    ) {
        self.weather_forecast = Some(forecast.clone());
        let mut land = |child: &mut EventVm| child.set_weather_forecast(forecast.clone());
        self.for_each_child_vm(&mut land);
    }

    /// Install the client game clock 0x83 stores. The host syncs it only where
    /// the reference does, at zone-in (docs/airship-attendant-research-20261202.md).
    pub fn set_game_clock(&mut self, clock: ClientGameClock) {
        self.game_clock = Some(clock);
        let mut land = |child: &mut EventVm| child.set_game_clock(clock);
        self.for_each_child_vm(&mut land);
    }

    /// Install the local player's display name for [`OP_B7`] case 1. A name
    /// longer than 15 bytes is cut. Child VMs read the same name.
    pub fn set_player_name(&mut self, name: &str) {
        self.player_name = Some(name_work_string(name));
        let mut land = |child: &mut EventVm| child.set_player_name(name);
        self.for_each_child_vm(&mut land);
    }

    /// Install the display names of the zone's actors, keyed by target index,
    /// for [`OP_B7`] case 1. Child VMs read the same table.
    pub fn set_actor_names(&mut self, names: Arc<std::collections::HashMap<u16, String>>) {
        let mut land = |child: &mut EventVm| child.set_actor_names(names.clone());
        self.for_each_child_vm(&mut land);
        self.actor_names = names;
    }

    /// Install the local player's race code (1 Hume M .. 8 Galka) for
    /// [`PLAYER_RACE_OPERAND`]. Child VMs read the same race.
    pub fn set_player_race(&mut self, race: u8) {
        self.player_race = Some(race);
        let mut land = |child: &mut EventVm| child.set_player_race(race);
        self.for_each_child_vm(&mut land);
    }

    /// Install the members that [`OP_MOGHOUSE_VISIT`] offers. Child VMs read the same list.
    pub fn set_mog_visit_members(&mut self, members: MogVisitMembers) {
        self.mog_visit_members = members;
        let mut land = |child: &mut EventVm| child.set_mog_visit_members(members);
        self.for_each_child_vm(&mut land);
    }

    /// Install event-data provider entry 67, the value 0xDA stores. Without it
    /// 0xDA stores 0xFFFFFFFF.
    pub fn set_event_data_entry_67(&mut self, value: Option<u32>) {
        self.event_data_entry_67 = value;
        let mut land = |child: &mut EventVm| child.set_event_data_entry_67(value);
        self.for_each_child_vm(&mut land);
    }

    /// Install the Casting Time pane readout that [`OP_WINDOW`] case 9 reads.
    /// Child VMs read the same handle.
    pub fn set_casting_time_readout(&mut self, readout: crate::CastingTimeReadout) {
        self.casting_time = Some(readout.clone());
        let mut land = |child: &mut EventVm| child.set_casting_time_readout(readout.clone());
        self.for_each_child_vm(&mut land);
    }

    /// Typed event-data provider query: the value of entry `entry`, or `None`
    /// for an unknown entry or an absent provider.
    fn event_data_entry(&self, entry: u8) -> Option<u32> {
        match entry {
            OP_DA_PROVIDER_ENTRY => self.event_data_entry_67,
            _ => None,
        }
    }

    /// Install the zone's range rects 0x82 RANGE_RECT hit-tests against
    /// (research/XiEvents/OpCodes/0x0082.md). The host loads the event zone's
    /// RID table once and shares the same `Arc` across every VM it drives, so
    /// the table is read, not copied, per event. An empty install leaves the
    /// default empty table, where 0x82 always misses.
    pub fn set_zone_rects(
        &mut self,
        rects: std::sync::Arc<Vec<ffxi_dat::zone_interaction::ZoneInteraction>>,
    ) {
        self.zone_rects = rects.clone();
        let mut land = |child: &mut EventVm| child.set_zone_rects(rects.clone());
        self.for_each_child_vm(&mut land);
    }

    /// Install the zone number 0xD4 case 0 opens the map on
    /// (research/XiEvents/OpCodes/0x00D4.md). The host injects the event zone
    /// before driving; a host that never does leaves the default 0, where
    /// case 0 opens the map on zone 0.
    pub fn set_current_zone(&mut self, zone: i32) {
        self.current_zone = zone;
        let mut land = |child: &mut EventVm| child.set_current_zone(zone);
        self.for_each_child_vm(&mut land);
    }

    /// Install the install's DAT root the VM resolves motion DATs against to
    /// read authored routine lengths ([`Self::routine_length`]). The host loads
    /// it once and shares the same `Arc` across every VM it drives, so the root
    /// is read, not copied, per event. Child VMs inherit it, so a REQSET child
    /// reads the same install as its master. A host that never injects a root
    /// leaves the default `None`, where [`Self::routine_length`] returns nothing
    /// and the WAIT* holds fall through instead of holding on a guessed length.
    pub fn set_dat_root(&mut self, root: Option<Arc<ffxi_dat::DatRoot>>) {
        self.dat_root = root.clone();
        let mut land = |child: &mut EventVm| child.set_dat_root(root.clone());
        self.for_each_child_vm(&mut land);
    }

    /// The authored length of scheduler `tag` in DAT file `dat_id`, in WAIT*
    /// hold units (1/60 s each; the routine clock and the VM's wait clock are
    /// both 60 fps): the routine's `end_frame`, the half-open bound at which
    /// its effects finish. `duration_override` is the 0x45 operand: 0 or 1
    /// means play the authored timing, anything else IS the total frame count
    /// (research/XiEvents/OpCodes/0x0045.md). Cached per
    /// `(dat_id, tag, duration_override)` with misses included, so a re-issued
    /// routine does not re-read its file. `None` when the host injected no DAT
    /// root, the file id does not resolve, the file or its scheduler chunk is
    /// unreadable, or the tag is absent — the caller's WAIT* hold then falls
    /// through instead of holding on a guessed length.
    pub fn routine_length(
        &mut self,
        dat_id: u32,
        tag: FourCc,
        duration_override: u16,
    ) -> Option<u32> {
        let key = (dat_id, tag, duration_override);
        let units = match self.routine_lengths.get(&key) {
            Some(&units) => units,
            None => {
                let units = self.routine_length_uncached(dat_id, tag, duration_override);
                self.routine_lengths.insert(key, units);
                units
            }
        };
        if let Some(units) = units {
            tracing::debug!(
                dat_id,
                tag = %String::from_utf8_lossy(&tag),
                units,
                "read the DAT-authored routine length the WAIT* hold arms from"
            );
        }
        units
    }

    /// The uncached half of [`Self::routine_length`]: resolve `dat_id` under the
    /// injected root, read the file, find the scheduler chunk named `tag`, and
    /// measure its authored length. `None` on any miss, logged so a WAIT* hold
    /// that falls through to its deadline names the reason.
    fn routine_length_uncached(
        &self,
        dat_id: u32,
        tag: FourCc,
        duration_override: u16,
    ) -> Option<u32> {
        let root = self.dat_root.as_deref()?;
        let loc = match root.resolve(dat_id) {
            Ok(loc) => loc,
            Err(e) => {
                tracing::debug!(
                    dat_id,
                    tag = %String::from_utf8_lossy(&tag),
                    error = %e,
                    "failed to resolve the motion DAT; the WAIT* hold falls through"
                );
                return None;
            }
        };
        let path = loc.path_under(root);
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                tracing::debug!(
                    dat_id,
                    tag = %String::from_utf8_lossy(&tag),
                    path = %path.display(),
                    error = %e,
                    "failed to read the motion DAT; the WAIT* hold falls through"
                );
                return None;
            }
        };
        let chunk = ffxi_dat::chunk::walk(&bytes).find_map(|c| match c {
            Ok(c) if c.kind == ffxi_dat::kind::ChunkKind::Scheduler as u8 && c.name == tag => {
                Some(c)
            }
            Ok(_) => None,
            Err(e) => {
                tracing::debug!(
                    dat_id,
                    error = %e,
                    "truncated chunk while scanning the motion DAT"
                );
                None
            }
        })?;
        let scheduler = match ffxi_dat::scheduler::Scheduler::parse(chunk.name, chunk.data) {
            Ok(s) => s,
            Err(e) => {
                tracing::debug!(
                    dat_id,
                    tag = %String::from_utf8_lossy(&tag),
                    error = %e,
                    "failed to parse the scheduler chunk; the WAIT* hold falls through"
                );
                return None;
            }
        };
        // 0 and 1 both mean "play the authored timing" (the 0x45 duration
        // operand); anything else is the total frame count the host overrides.
        Some(if duration_override <= 1 {
            scheduler.end_frame()
        } else {
            u32::from(duration_override)
        })
    }

    /// 0x82's hit test: whether the event entity's tracked position falls inside
    /// the zone range rect named by `rect_id`. `false` when no scene tracks a
    /// position (retail's null-entity early return) or no rect matches
    /// (research/XiEvents/OpCodes/0x0082.md).
    /// Contract observed (static): docs/reference-citation-events-vm-contracts.json.
    fn range_rect_hit(&self, rect_id: u32) -> bool {
        let Some(pos) = self.event_entity_rid_position() else {
            return false;
        };
        self.zone_rects
            .iter()
            .any(|r| r.rect_id() == rect_id && r.contains(pos))
    }

    /// 0x9D cases 0 and 5 and their bounded forms: read or write the work
    /// operand that a table in the event data holds at an index. The table
    /// operand is a byte offset into the event data and each entry is one
    /// 2-byte work operand, so an entry can name a local, a constant or a
    /// message parameter (docs/event-map-query-observations.md).
    fn indexed_work_access(&mut self) {
        let sub = self.byte_at(1);
        let bounded = matches!(sub, INDEXED_GET_BOUNDED | INDEXED_SET_BOUNDED);
        let table = self.eventgetcode(2) as usize;
        let mut index = self.getworkofs(6, 0) as i16;
        if bounded {
            // An index at or past a nonzero bound reads entry 0.
            let bound = self.getworkofs(8, 0);
            if bound != 0 && i32::from(index) >= bound {
                index = 0;
            }
        }
        let at = self.exec_pointer;
        let entry = table as isize + isize::from(index) * 2;
        let in_data = usize::try_from(entry)
            .ok()
            .filter(|entry| entry + 2 <= self.event_data.len());
        if matches!(sub, INDEXED_GET | INDEXED_GET_BOUNDED) {
            let value = in_data.map_or(0, |entry| {
                self.exec_pointer = entry;
                self.getworkofs(0, 0)
            });
            self.exec_pointer = at;
            self.setworkofs(4, value, 0);
        } else {
            let value = self.getworkofs(4, 0);
            if let Some(entry) = in_data {
                self.exec_pointer = entry;
                self.setworkofs(0, value, 0);
            }
        }
        self.exec_pointer = at + if bounded { 10 } else { 8 };
    }

    /// Push `ret` on the per-actor jump stack and jump to `target`, the call
    /// step 0x1A and 0x9D case 7 share. A full stack leaves the exec pointer
    /// on the call and returns `false`, so the caller yields and retries.
    fn push_call(&mut self, target: usize, ret: usize) -> bool {
        let mut actor = self.return_stack().lock().unwrap();
        if actor.jump_index == JUMP_STACK_LEN {
            return false;
        }
        let index = actor.jump_index;
        actor.jump_table[index] = ret as u16;
        actor.jump_index += 1;
        drop(actor);
        self.exec_pointer = target;
        true
    }

    /// 0x9D case 7's callee: the u16 code offset at entry `index` of the
    /// table. The table operand at +2 is a raw byte offset into the event
    /// data; the index at +4 is a work operand, read signed, and each entry
    /// is 2 bytes (docs/ancestry-moogle-research-20261202.md section 13).
    /// `None` when the entry lies outside the event data. The reference reads
    /// whatever memory is there; this VM stops instead of jumping to a guess.
    fn indexed_call_target(&mut self) -> Option<usize> {
        let table = self.eventgetcode(INDEXED_CALL_TABLE_OFS) as isize;
        let index = self.getworkofs(INDEXED_CALL_INDEX_OFS, 0) as i16;
        let entry = usize::try_from(table + isize::from(index) * 2).ok()?;
        let bytes = self.event_data.get(entry..entry + 2)?;
        Some(u16::from_le_bytes([bytes[0], bytes[1]]) as usize)
    }

    /// Store a 0xD4 row descriptor in the slot named by the +2 operand. A
    /// slot of 32 or above is ignored.
    fn write_query_slot(&mut self, row: QuerySlot) {
        let slot = self.getworkofs(2, 0) as u32;
        if slot < QUERY_ROW_SLOTS {
            self.query_rows.retain(|(held, _)| u32::from(*held) != slot);
            self.query_rows.push((slot as u8, row));
        }
    }

    /// The item data of 0xD4 cases 4 and 5
    /// (docs/charts/npc-event-opcodes-stepped-over.md, "The item rows of 0xD4 cases 4 and 5").
    fn item_row_data(&self, opens_at_augments: bool) -> Option<ItemRowData> {
        let mut extdata = [0u8; ITEM_ROW_WORDS * 4];
        for (word, bytes) in extdata.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            bytes.copy_from_slice(&self.getworkofs(6 + 2 * word, 0).to_le_bytes());
        }
        (extdata[..2] != NO_ITEM_DATA).then_some(ItemRowData {
            extdata,
            opens_at_augments,
        })
    }

    /// Arm the 0x24-style choice the 0xD4 cases 0/2 open. The embedded 0x24
    /// helper is entered one byte past the opcode start, so its message and
    /// default-cursor selectors sit at +2 and +4 here, not +1 and +3 as on a
    /// standalone 0x24 (research/XiEvents/OpCodes/0x00D4.md, 0x0024.md).
    fn arm_map_query_choice(&mut self, map_preview: bool) {
        let map_rows = self
            .query_rows
            .iter()
            .filter_map(|&(slot, row)| match row {
                QuerySlot::Marker(marker) => Some((slot, marker)),
                _ => None,
            })
            .collect();
        // Only case 2's row-hover callback reads the item word; case 0's
        // callback reads the slot as a map marker (R6, R7).
        let item_rows = self
            .query_rows
            .iter()
            .filter(|_| !map_preview)
            .filter_map(|&(slot, row)| match row {
                QuerySlot::Item(row) if row.item != NO_ITEM => Some((slot, row)),
                _ => None,
            })
            .collect();
        self.pending_choice = Some(EventChoice {
            message_id: self.getworkofs(2, 0) as u32,
            speaker_index: self.speaker_index,
            default_index: self.getworkofs(4, 0) as u32,
            params: self.params(),
            hide_mask: self.getworkofs(6, 0) as u32,
            map_preview,
            map_rows,
            item_rows,
        });
        self.selection_made = false;
    }

    /// The retail entity Type byte the `OP_LOADEXTSCHEDULER`/
    /// `OP_LOADEXTSCHEDULER2` gate applies to `actor`: the former loads only
    /// for Type {1,2,7,8}, the latter only for {0,1,6}. Resolution stays in
    /// the hold-actor space: the local player is CHAR_PC (Type 0), the
    /// event-entity selector and the default-handler fallback resolve to the
    /// running scene's actor (falling back to the speaker's target index when
    /// no scene is attached), and a literal server id resolves to its target
    /// index. Anything else — party/alliance selectors, an entity the host
    /// has not published — is Type 0, retail's value when the entity has no
    /// back-ptr.
    /// Contract observed (static) for the Type default:
    /// docs/reference-citation-events-vm-contracts.json.
    fn actor_type(&self, actor: ActorLookup) -> u8 {
        // On the zone player block the event entity is the local player, whoever spoke. The
        // Runic Portal departure loads its kneel there (zone 50 event 101, request ordinal 24).
        let on_player_block = self
            .scene
            .as_ref()
            .is_some_and(|scene| scene.actor == ffxi_dat::event_dat::ZONE_PLAYER_ACTOR);
        if actor.is_local_player() || (actor.is_event_entity() && on_player_block) {
            return 0;
        }
        if actor.is_event_entity() {
            return self
                .scene
                .as_ref()
                .and_then(|s| self.actor_types.get(&s.actor).copied())
                .or_else(|| self.actor_types.get(&(self.speaker_index as u32)).copied())
                .unwrap_or(0);
        }
        actor
            .target_index()
            .and_then(|t| self.actor_types.get(&(t as u32)).copied())
            .unwrap_or(0)
    }

    /// Arm a move hold on `actor` lasting `units` (1/60 s, the same clock as
    /// [`Self::tick`]). Replaces an existing hold for the same actor. Only a
    /// scene-less VM parks a non-player MOVE on this hold. A scene VM walks the
    /// actor work position and holds on arrival instead.
    pub fn hold_move(&mut self, actor: ActorLookup, units: f32) {
        let actor = self.resolve_hold_actor(actor);
        self.move_holds.retain(|h| h.actor != actor);
        self.move_holds.push(MoveHold {
            actor,
            remaining_units: units,
        });
    }

    /// True while a host-armed move hold for `actor` still has frames left, or
    /// this VM started the move in the current pass and the host has not armed
    /// its hold yet.
    fn move_running(&self, actor: ActorLookup) -> bool {
        let actor = self.resolve_hold_actor(actor);
        self.move_holds
            .iter()
            .any(|h| h.actor == actor && h.remaining_units > 0.0)
            || self.pending_move_starts.contains(&actor)
    }

    /// True while a host-armed timed hold for `(actor, key)` still exists,
    /// a motion hold is still pending its renderer finish report, or the
    /// action was started by this VM's own loader in the current batch, before
    /// the host armed its hold from the cue.
    fn action_running(&self, actor: ActorLookup, key: FourCc) -> bool {
        let actor = self.resolve_hold_actor(actor);
        if self
            .action_holds
            .iter()
            .any(|h| h.actor == actor && h.key == key)
        {
            return true;
        }
        if self
            .pending_action_holds
            .iter()
            .any(|(a, k)| *a == actor && *k == key)
        {
            return true;
        }
        self.pending_action_starts
            .iter()
            .chain(&self.sibling_action_starts)
            .any(|(a, k)| *a == actor && *k == key)
    }

    /// Resolve a hold's actor the way [`Self::take_cues`] resolves cue actors:
    /// the event-entity selector maps to the running scene's actor, everything
    /// else is identity.
    fn resolve_hold_actor(&self, actor: ActorLookup) -> ActorLookup {
        if actor.is_event_entity() {
            if let Some(scene) = &self.scene {
                return ActorLookup(scene.actor);
            }
        }
        actor
    }

    /// The work string [`OP_B7`] case 1 reads for `actor`. A literal server id
    /// resolves to its target index, and the event entity to the running
    /// scene's actor, or to the speaker when no scene is attached
    /// (research/XiEvents/Event VM Functions.md GetActorIndex). `None` for an
    /// actor the host has no name for and for a party or alliance selector.
    fn actor_name_string(&self, actor: ActorLookup) -> Option<[u8; 16]> {
        let actor = self.resolve_hold_actor(actor);
        if actor.is_local_player() {
            return self.player_name;
        }
        let index = if actor.is_event_entity() {
            self.speaker_index
        } else {
            actor.target_index()?
        };
        self.actor_names
            .get(&index)
            .map(|name| name_work_string(name))
    }

    // research/XiEvents/OpCodes/0x0044.md FUNC_SearchUniqueID.
    fn entity_in_pool(&self, server_id: u32) -> bool {
        ActorLookup(server_id).server_id().is_some() && self.actor_types.contains_key(&server_id)
    }

    /// Whether retail's `GetActorIndex` would succeed for `actor` in this
    /// model (research/XiEvents/Event VM Functions.md GetActorIndex): the
    /// reserved selectors the host always stands in for, or a literal server
    /// id the host has published.
    /// Partial contract: docs/reference-citation-events-vm2-contracts.json.
    fn actor_resolved(&self, actor: ActorLookup) -> bool {
        actor.is_local_player()
            || actor == ActorLookup::EVENT_ENTITY
            || self.entity_in_pool(actor.0)
    }

    /// Lets a wait of this pass see the state `key` of `actor` before the host arms its hold
    /// from the cue.
    fn start_hold(&mut self, actor: ActorLookup, key: FourCc) {
        let actor = self.resolve_hold_actor(actor);
        self.pending_action_starts.push((actor, key));
    }

    /// True while any host-armed or this-pass started action holds the event
    /// entity: retail's `AnimationPlay` is a per-entity "any animation" flag
    /// (research/XiEvents/OpCodes/0x009B.md), not a routine slot.
    /// Partial contract: docs/reference-citation-events-vm2-contracts.json.
    fn entity_animation_running(&self) -> bool {
        let actor = self.resolve_hold_actor(ActorLookup::EVENT_ENTITY);
        let animates = |a: &ActorLookup, k: &FourCc| *a == actor && is_routine_hold_key(*k);
        self.action_holds.iter().any(|h| animates(&h.actor, &h.key))
            || self
                .pending_action_holds
                .iter()
                .any(|(a, k)| animates(a, k))
            || self
                .pending_action_starts
                .iter()
                .any(|(a, k)| animates(a, k))
    }

    /// Whether an emote of `actor` holds a 0x99, which waits for nothing else the actor plays
    /// (docs/event-emote-wait-rule-implement-084c-w256-20261225.json). The host arms this hold
    /// under [`EMOTE_ANIMATION_KEY`] and releases it when the emote stops holding its actor.
    fn emote_running(&self, actor: ActorLookup) -> bool {
        self.action_running(actor, EMOTE_ANIMATION_KEY)
    }

    fn arm_pending_tag(&mut self, tag: PendingTag) {
        self.scene_actions
            .push(scene::SceneAction::PendingTag(tag.clone()));
        self.pending_ack = Some(tag);
    }

    /// `charge_repeated_pass` is true only for 0x1C: the measured sites behind
    /// [`Self::event_pass_repeats`] cover 0x1C alone, so 0x6F keeps one delta
    /// until a record covers it.
    fn arm_wait(
        &mut self,
        initial: impl FnOnce(&Self) -> f32,
        advance: usize,
        charge_repeated_pass: bool,
    ) -> StepResult {
        let mut remaining = self.task_wait_remaining();
        if remaining < 0.0 {
            remaining = initial(self);
        }
        if let Some(elapsed) = self.step_elapsed.take() {
            let deltas = if charge_repeated_pass && self.event_pass_repeats {
                2.0
            } else {
                1.0
            };
            remaining -= whole_wait_units(elapsed) * deltas;
        }
        self.set_task_wait_remaining(remaining);
        self.update_yielded = true;
        if remaining < 0.0 {
            self.exec_pointer += advance;
            self.wait = None;
        } else {
            self.wait = Some(Wait {
                remaining_units: remaining,
            });
        }
        StepResult::Waiting
    }

    /// Name the song that plays when the event starts, so the first 0x5C with
    /// another song starts a music load. Call it before the first step.
    pub fn set_playing_song(&mut self, track: u16) {
        self.event_signals.lock().unwrap().music_track = Some(track);
    }

    /// Install the host's music player, whose song replaces the one
    /// [`set_playing_song`](Self::set_playing_song) named. An installed readout
    /// that nothing published means no player, and then no load starts. Call
    /// it before the first step.
    pub fn set_music_readout(&mut self, readout: crate::MusicReadout) {
        let mut signals = self.event_signals.lock().unwrap();
        if let Some(track) = readout.state().and_then(|state| state.track) {
            signals.music_track = Some(track);
        }
        signals.music = Some(readout);
    }

    /// Record the song an 0x5C MUSIC case sets on `slot`, and start a music
    /// load when it changes the song that plays. The player reselects its
    /// audible slot each frame, so a song set on another slot changes nothing
    /// (docs/event-music-research-20261202.md F3, F5).
    fn start_music_load(&mut self, slot: u8, track: u16) {
        let mut signals = self.event_signals.lock().unwrap();
        if let Some(music) = &signals.music {
            let Some(state) = music.state() else {
                return;
            };
            if state.slot.is_some_and(|audible| audible != slot) {
                return;
            }
        }
        if signals.music_track.is_some_and(|last| last != track) {
            signals.music_load_units = MUSIC_LOAD_UNITS;
        }
        signals.music_track = Some(track);
    }

    /// 0xB2 mode 0: the record timer shared with WAIT/SLEEP counts down the integer
    /// delivery clock. It reloads only while negative, releases below zero (exact
    /// zero holds) and yields on every execution. No `wait` is armed, so the host
    /// liveness check sees a plain yield rather than a stalled timed wait.
    fn step_delivery_timer(&mut self) -> StepResult {
        let mut remaining = self.task_wait_remaining();
        if remaining < 0.0 {
            remaining = self.getworkofs(1, 0) as f32;
        }
        let ticks = self.event_signals.lock().unwrap().delivery_clock.0;
        remaining -= ticks as f32;
        self.set_task_wait_remaining(remaining);
        self.update_yielded = true;
        self.wait = None;
        if remaining < 0.0 {
            self.exec_pointer += 4;
        }
        StepResult::Waiting
    }

    /// 0xB2 mode 1: poll the delivery service readiness. Only `Ready` advances;
    /// the opcode never opens a delivery box and always yields.
    fn step_delivery_poll(&mut self) -> StepResult {
        let readiness = self.event_signals.lock().unwrap().delivery_readiness;
        self.update_yielded = true;
        if readiness == DeliveryReadiness::Ready {
            self.exec_pointer += 2;
        }
        StepResult::Waiting
    }

    /// Publish the integer delivery clock every 0xB2 mode 0 execution reads.
    /// The host sets it once per update, after the event pass.
    pub fn set_delivery_clock(&mut self, ticks: DeliveryClockTicks) {
        self.event_signals.lock().unwrap().delivery_clock = ticks;
    }

    /// Publish the delivery-service readiness every 0xB2 mode 1 execution reads.
    /// The host sets it once per update, before the event pass.
    pub fn set_delivery_readiness(&mut self, readiness: DeliveryReadiness) {
        self.event_signals.lock().unwrap().delivery_readiness = readiness;
    }

    /// Move each 0x73 cast whose start delay has run out into `cues`, in issue order.
    fn release_delayed_casts(&mut self, dt_secs: f32) {
        for (remaining, _) in &mut self.delayed_casts {
            *remaining -= dt_secs;
        }
        // The slack absorbs f32 rounding when whole frames sum to the delay.
        let ready = self
            .delayed_casts
            .iter()
            .take_while(|(r, _)| *r <= 1.0e-4)
            .count();
        self.cues
            .extend(self.delayed_casts.drain(..ready).map(|(_, cue)| cue));
    }

    /// Supply host elapsed time; WAIT/SLEEP consume it during interpreter dispatch.
    /// Player movement and external action holds retain their separate host-clock policy.
    pub fn tick(&mut self, dt_secs: f32) {
        self.follow_acting_actor();
        let regrounded = self.ground_event_actors();
        let selected = self.interpreter_clock_selected();
        if selected {
            self.tick_scene(dt_secs);
        }
        self.tick_tasks(dt_secs);
        self.publish_regrounded(regrounded);
        self.release_delayed_casts(dt_secs);
        let hold_dt = dt_secs * WAIT_UNITS_PER_SEC;
        // Child task VMs tick too; only the scheduler owner drains the shared
        // load and timers, so they drain once a frame.
        if self.scene.is_none() || self.owns_scheduler() {
            let mut signals = self.event_signals.lock().unwrap();
            signals.music_load_units = (signals.music_load_units - hold_dt).max(0.0);
            signals.routine_timers.tick(hold_dt);
        }
        // A routine outlives the update in which its wait reaches 0 by one
        // more, so a hold that expired on the previous update goes now.
        // docs/event-0x55-wait-count-static-trace-implement-0e8f-w23-20261224.json
        self.action_holds
            .retain(|h| h.remaining_units > HOLD_EXPIRED_UNITS);
        for hold in &mut self.action_holds {
            hold.remaining_units -= hold_dt;
        }
        for hold in &mut self.move_holds {
            hold.remaining_units -= hold_dt;
        }
        self.move_holds.retain(|h| h.remaining_units > 0.0);
        if self.scene.is_none() {
            self.step_elapsed = Some(self.step_elapsed.unwrap_or_default() + dt_secs);
        } else {
            self.supply_scene_elapsed(dt_secs);
        }
    }

    /// Whether the readiness update after staged initialization has yet to run.
    pub(crate) fn readiness_pending(&self) -> bool {
        self.dispatch_gate != DispatchGate::Open
    }

    pub fn is_waiting(&self) -> bool {
        if !self.event_signals.lock().unwrap().completion.active {
            return false;
        }
        self.completion_pending()
            || self.event_tasks_idle()
            || self.wait.is_some()
            || self.message_open() == MESSAGE_OPEN_AWAITING
            || self.update_yielded
            || self.scene_waiting()
            || self.parked_on_action_hold
            || self.parked_on_move_hold
            || matches!(self.park(), Park::CallStackFull | Park::RequestWait)
    }

    /// The whole enable state, for the session that keeps it across events.
    pub fn cancel_enable(&self) -> CancelEnable {
        self.event_signals.lock().unwrap().cancel_enable
    }

    /// Replace the enable state with the session's value at event start.
    pub fn set_cancel_enable(&self, state: CancelEnable) {
        self.event_signals.lock().unwrap().cancel_enable = state;
    }

    /// The current cancellation enable that window cancel reads.
    pub fn cancel_armed(&self) -> bool {
        self.event_signals.lock().unwrap().cancel_enable.current()
    }

    /// True while a dialog frame is displayed and unanswered: a message parked
    /// on its MESWAIT with retail's CliEventMessOpenFlag up
    /// (research/XiEvents/OpCodes/0x0023.md), or a menu parked on its QUERYWAIT
    /// (0x0024.md). The host shows the box exactly for this span, so both kinds
    /// must count — an answered menu closes its frame just as a dismissed
    /// message does. A child request holding the open frame counts too (retail's
    /// one global flag is shared by every entity's VM).
    /// Contract observed (static): docs/reference-citation-events-vm2-contracts.json.
    pub fn frame_displayed(&self) -> bool {
        if !self.event_signals.lock().unwrap().completion.active {
            return false;
        }
        self.open_frame_holder().is_some()
            || self.message_open() == MESSAGE_OPEN_AWAITING
            || (self.pending_choice.is_some() && !self.selection_made)
    }

    /// True while a menu is displayed and unanswered, parked on its
    /// QUERYWAIT. A message frame does not count.
    pub fn menu_displayed(&self) -> bool {
        self.event_signals.lock().unwrap().completion.active
            && self.pending_choice.is_some()
            && !self.selection_made
    }

    /// Clear SENDTAG state; its selected poll owns advancement and the final yield.
    /// Other service workflows retain their legacy acknowledgement advancement.
    pub fn ack_server(&mut self) {
        self.event_signals.lock().unwrap().send_tag_pending = false;
        if let Some(tag) = self.pending_ack.take() {
            if !matches!(tag, PendingTag::SendTag { .. }) {
                self.exec_pointer += 2;
            }
        }
        let mut release = |child: &mut EventVm| child.ack_server();
        self.for_each_child_vm(&mut release);
    }

    /// s2c PENDINGNUM's num[8] copied into Work_Zone starting at index 2
    /// (research/XiPackets/world/server/0x005C GP_SERV_PENDINGNUM). The event
    /// system reads these slots as its loop conditions, so the write lands
    /// before the next step even while a tag is held. Work_Zone is the
    /// event's shared cell ([`SharedWorkZone`]), so the write is visible to
    /// every VM in the scene at once.
    pub fn apply_pending_num(&mut self, num: &[i32; 8]) {
        for (slot, value) in num.iter().enumerate() {
            if let Some(cell) = self
                .work_zone
                .lock()
                .unwrap()
                .get_mut(PENDING_NUM_WORK_ZONE_BASE + slot)
            {
                *cell = *value as u32;
            }
        }
    }

    /// s2c 0x005D PENDINGSTR's four 16-byte strings. The reference copies them
    /// into both string tables, the event string table and the pending-string
    /// table 0xB4 case 1 reads (identified binary at pin 4cb22de,
    /// `FFXiMain.unpacked.dll` sha256 `9ffe724c...`, handler `0x100a0110`;
    /// docs/packet-audit-pending-str-tables-implement-5f9d-w58-20261228.json).
    /// The start strings of an s2c 0x033 trigger land the same way. Lands
    /// before the next step even while a tag is held, like
    /// [`Self::apply_pending_num`], and every task of the event shares both
    /// tables.
    pub fn apply_pending_str(&mut self, strings: &[[u8; 16]; 4]) {
        self.event_strings_mut(|slots| *slots = *strings);
        self.pending_strings_mut(|slots| *slots = *strings);
    }

    /// Restore the event string table from the host's saved copy at event
    /// start. The pending-string table has its own setter because the two
    /// tables can hold different strings.
    pub fn set_event_strings(&mut self, strings: &[[u8; 16]; 4]) {
        self.event_strings_mut(|slots| *slots = *strings);
    }

    /// Restore the pending-string table from the host's saved copy at event
    /// start.
    pub fn set_pending_strings(&mut self, strings: &[[u8; 16]; 4]) {
        self.pending_strings_mut(|slots| *slots = *strings);
    }

    /// The four event string slots as they stand now; a `<1c><n>` text code
    /// prints slot n up to its first NUL.
    pub fn event_strings(&self) -> [[u8; 16]; EVENT_STRING_SLOTS] {
        self.event_signals.lock().unwrap().event_strings
    }

    /// The four pending-string slots as they stand now; 0xB4 case 1 reads
    /// slot n.
    pub fn pending_strings(&self) -> [[u8; 16]; EVENT_STRING_SLOTS] {
        self.event_signals.lock().unwrap().pending_strings
    }

    pub fn name_slots(&self) -> [NameSlot; NAME_SLOTS] {
        self.event_signals.lock().unwrap().name_slots
    }

    fn event_strings_mut(&self, f: impl FnOnce(&mut [[u8; 16]; EVENT_STRING_SLOTS])) {
        f(&mut self.event_signals.lock().unwrap().event_strings);
    }

    fn pending_strings_mut(&self, f: impl FnOnce(&mut [[u8; 16]; EVENT_STRING_SLOTS])) {
        f(&mut self.event_signals.lock().unwrap().pending_strings);
    }

    /// Entry `entry` of 0x9D string table `table`, or `None` when the table
    /// is not registered or either index is negative. An entry past the end
    /// of the block reads as NUL bytes; the reference reads on into memory
    /// there, which is not observed.
    fn string_table_entry(&self, table: i32, entry: i32) -> Option<[u8; 16]> {
        let signals = self.event_signals.lock().unwrap();
        let data = &signals
            .string_tables
            .get(usize::try_from(table).ok()?)?
            .as_ref()?
            .data;
        let start = usize::try_from(entry).ok()? * STRING_TABLE_ENTRY_LEN;
        let mut text = [0u8; 16];
        let bytes = data.get(start..).unwrap_or(&[]);
        let len = bytes.len().min(STRING_TABLE_ENTRY_LEN);
        text[..len].copy_from_slice(&bytes[..len]);
        Some(text)
    }

    /// 0x9D case 3, or bounded case 0x0D: entry `i` of table `t` is an
    /// operand word, resolved through the registering block's References and
    /// stored in work `w`. An index at or past a nonzero bound reads entry 0.
    /// An unregistered table writes nothing. An entry past the table's data
    /// reads 0; the reference reads on into memory there, which is not observed.
    fn table_operand_read(&mut self, bounded: bool) {
        let table = usize::try_from(self.getworkofs(2, 0)).ok();
        let mut index = self.getworkofs(6, 0) as i16;
        if bounded {
            let bound = self.getworkofs(8, 0);
            if bound != 0 && i32::from(index) >= bound {
                index = 0;
            }
        }
        let registered = table.and_then(|table| {
            self.event_signals
                .lock()
                .unwrap()
                .string_tables
                .get(table)
                .cloned()
                .flatten()
        });
        let Some(registered) = registered else {
            return;
        };
        let value = usize::try_from(index)
            .ok()
            .map(|index| index * TABLE_OPERAND_LEN)
            .and_then(|start| registered.data.get(start..start + TABLE_OPERAND_LEN))
            .map_or(0, |word| {
                let operand = u16::from_le_bytes([word[0], word[1]]);
                self.operand_value(u32::from(operand), &registered.references)
            });
        self.setworkofs(4, value, 0);
    }

    pub fn set_registration_result(&mut self, result: u16) {
        self.a7_result = u32::from(result);
        let mut land = |child: &mut EventVm| child.set_registration_result(result);
        self.for_each_child_vm(&mut land);
    }

    /// s2c 0x10E REQSUBMAPNUM's MapNum into the 0xA6 result slot case 2 reads;
    /// lands before the next step even while the SubMapNum tag is held, like
    /// [`Self::apply_pending_num`]. The tag is one global per event, so the
    /// value lands in every VM's copy at once
    /// (research/XiEvents/OpCodes/0x00A6.md).
    pub fn set_submap_num(&mut self, num: u32) {
        self.a6_submap_num = num;
        let mut land = |child: &mut EventVm| child.set_submap_num(num);
        self.for_each_child_vm(&mut land);
    }

    /// Whether the cancel input is dead because the event waits for a server
    /// answer: a pending tag, or a World Pass or recipe reply (scorecard npc
    /// "Event wait with no server reply: World Pass request (0x87, 0x88)" and
    /// "Event wait with no server reply: recipe request (0x8C)"). The 0xB3
    /// ranking hold is not included: no trial shows Kuluu differing there
    /// (scorecard npc "Fish Ranking: Escape while the ranking request is
    /// unanswered").
    pub fn held_for_server_reply(&self) -> bool {
        self.pending_tag().is_some()
            || self.world_pass_reply_held()
            || self.recipe_reply_held()
            || self.any_child_vm(|vm| vm.world_pass_reply_held() || vm.recipe_reply_held())
    }

    /// Snapshot a pending server tag without retaining a queued task.
    /// The host owns transport submission and acknowledgement.
    pub fn pending_tag(&self) -> Option<PendingTag> {
        self.pending_ack
            .clone()
            .or_else(|| self.child_pending_tag())
    }

    /// A standalone interpreter reports task retirement; its host owns event completion.
    fn finish_result(&self) -> StepResult {
        if self.scene_waiting() {
            StepResult::Waiting
        } else {
            StepResult::Done
        }
    }

    /// Request global completion independently of task retirement.
    /// Live external-condition providers require their own admission contract.
    pub fn request_completion(&mut self, cancelled: bool) {
        self.event_signals
            .lock()
            .unwrap()
            .completion
            .request(cancelled);
    }

    /// Report an idle active scope that still needs a global completion request.
    pub fn waiting_for_completion_request(&self) -> bool {
        let completion = self.event_signals.lock().unwrap().completion;
        completion.active && !completion.requested && self.event_tasks_idle()
    }

    /// Return the eligible result without consuming its submission intent.
    pub fn completion_result(&self) -> Option<u32> {
        let completion = self.event_signals.lock().unwrap().completion;
        completion.ready().then(|| {
            if completion.cancelled {
                crate::EVENT_CANCELLED_END_PARA
            } else {
                self.work_zone(1) as u32
            }
        })
    }

    /// Consume completion only after its transport owner reports successful local submission.
    pub fn acknowledge_completion(&mut self) -> bool {
        let mut signals = self.event_signals.lock().unwrap();
        let acknowledged = signals.completion.acknowledge();
        drop(signals);
        if acknowledged {
            self.release_forecast_results();
        }
        acknowledged
    }

    /// Release this task's and every child task's owned forecast result once.
    fn release_forecast_results(&mut self) {
        self.forecast = ForecastResource::Unavailable;
        self.for_each_child_vm(&mut |child| child.release_forecast_results());
    }

    fn completion_pending(&self) -> bool {
        let completion = self.event_signals.lock().unwrap().completion;
        completion.active && completion.requested
    }

    /// Incoming 0x52 case 2 with its 24-bit event key. Receipt only stores the
    /// request; the owner's next [`Self::step`] decides it after the actor pass.
    /// Returns whether the request was admitted.
    pub fn receive_server_cancel(&mut self, incoming_key: u32) -> bool {
        let mut signals = self.event_signals.lock().unwrap();
        let active = signals.completion.active;
        let key = signals.event_key;
        signals.server_cancel.receive(active, key, incoming_key)
    }

    /// Whether an admitted 0x52 case 2 still waits for the post-actor check.
    pub fn server_cancel_pending(&self) -> bool {
        self.event_signals
            .lock()
            .unwrap()
            .server_cancel
            .is_pending()
    }

    /// The post-actor check of a stored server cancellation.
    /// A match starts the reset phase from any phase, including a deferred one;
    /// a later pass then reports the cancelled result for submission.
    fn apply_server_cancel(&mut self) {
        let ready = self.staged_bootstrap.is_none() && self.dispatch_gate != DispatchGate::Held;
        let mut signals = self.event_signals.lock().unwrap();
        let active = signals.completion.active;
        let ready = ready && signals.cancel_enable.bootstrap_ready();
        let key = signals.event_key;
        if signals.server_cancel.evaluate(active, ready, key) == ServerCancelOutcome::Cancel {
            signals.completion.request(true);
            signals.completion.phase = CompletionPhase::Reset;
        }
    }

    /// A fresh press of the event cancel input, logical binding 15.
    /// The next owner [`Self::step`] reads it after the actor pass and drops it.
    /// While the event is [held for a server
    /// reply](Self::held_for_server_reply), the press is dropped at once: the
    /// reference ignores Escape until the answer arrives
    /// (`docs/parity-scorecard/npc.json` "NPC event with an unacknowledged
    /// update: Escape").
    pub fn press_cancel_input(&mut self) {
        if self.held_for_server_reply() {
            return;
        }
        if !self.dismiss_ranking_window() {
            self.cancel_input = true;
        }
    }

    /// Whether a cancel input press waits for the next owner pass.
    pub fn cancel_input_pending(&self) -> bool {
        self.cancel_input
    }

    /// Whether a cancel input press cancelled the event since the last call. A press that the
    /// event dropped does not count.
    pub fn take_cancel_input_taken(&mut self) -> bool {
        std::mem::take(&mut self.cancel_input_taken)
    }

    /// The late input branch after the actor pass.
    /// It reads the input only for an active event with cancellation enabled,
    /// bootstrap ready, no message open and no
    /// [server reply hold](Self::held_for_server_reply). A press
    /// cancels from any phase and consumes a stored server cancellation.
    /// Without a press nothing changes. A reply hold drops the press.
    /// Specification: `docs/event-external-provider-observations.json`,
    /// `late_input_cancellation`.
    fn apply_cancel_input(&mut self) {
        let pressed = std::mem::take(&mut self.cancel_input);
        let staged = self.staged_bootstrap.is_some() || self.dispatch_gate == DispatchGate::Held;
        let reply_held = self.held_for_server_reply();
        let mut signals = self.event_signals.lock().unwrap();
        let queried = signals.completion.active
            && signals.cancel_enable.allows_late_query()
            && signals.message_open == MESSAGE_OPEN_NONE
            && !staged
            && !reply_held;
        if pressed {
            tracing::debug!(
                queried,
                active = signals.completion.active,
                cancel_enabled = signals.cancel_enable.current(),
                bootstrap_ready = signals.cancel_enable.bootstrap_ready(),
                message_open = signals.message_open,
                staged,
                reply_held,
                "event cancel input read after the actor pass"
            );
        }
        if queried && pressed {
            signals.completion.request(true);
            signals.completion.phase = CompletionPhase::Reset;
            signals.server_cancel.clear();
            self.cancel_input_taken = true;
        }
    }

    /// Run one actor pass, applying completion control before task selection.
    /// Drain [`Self::take_message_publications`] after every pass, including terminal results.
    pub fn step(&mut self) -> StepResult {
        self.update_yielded = false;
        let owner = self.scene.is_none() || self.owns_scheduler();
        if owner {
            self.clear_actor_pass_abort();
            if !self.event_signals.lock().unwrap().completion.active {
                self.apply_server_cancel();
                self.apply_cancel_input();
                return StepResult::Idle;
            }
            self.advance_completion_phase();
        }
        // The update that ran initialization returns not ready, so no actor dispatches.
        let mut result = if owner && self.dispatch_gate == DispatchGate::Held {
            StepResult::Waiting
        } else if self.owns_scheduler() {
            self.step_scene()
        } else {
            self.step_inner()
        };
        if owner && matches!(result, StepResult::Cancelled) {
            let mut signals = self.event_signals.lock().unwrap();
            signals.completion.request(true);
            signals.completion.phase = CompletionPhase::Running;
        }
        // An aborted pass skips the post-actor checks and completion
        // submission. Their pending inputs wait for the next pass.
        let aborted = owner && self.actor_pass_aborted();
        if owner && !aborted {
            self.apply_server_cancel();
            self.apply_cancel_input();
        }
        if owner {
            // The next update finds no new initialization and opens dispatch.
            self.dispatch_gate = match self.dispatch_gate {
                DispatchGate::Held => DispatchGate::Opening,
                _ => DispatchGate::Open,
            };
        }
        if owner && !aborted && self.completion_result().is_some() {
            self.release_forecast_results();
            let signals = self.event_signals.lock().unwrap();
            result = if signals.completion.cancelled {
                StepResult::Cancelled
            } else {
                StepResult::Done
            };
        }
        // A child task that finishes leaves the event running and its card
        // open; only the event's own end closes the card.
        if matches!(result, StepResult::Done | StepResult::Cancelled)
            && (self.scene.is_none() || self.completion_result().is_some())
        {
            let mut signals = self.event_signals.lock().unwrap();
            signals.item_card = None;
            signals.maze_view = None;
            signals.message_position.set(None);
        }
        self.step_elapsed = None;
        self.last_waiting = matches!(result, StepResult::Waiting);
        result
    }

    /// The yield loop [`step`](Self::step) runs.
    fn step_inner(&mut self) -> StepResult {
        self.follow_acting_actor();
        self.update_yielded = false;
        self.run_elapsed = self.step_elapsed.unwrap_or_default();
        if self.event_signals.lock().unwrap().completion.ready() {
            return StepResult::Waiting;
        }
        if self.force_cancelled {
            return StepResult::Cancelled;
        }
        if self.scene_cancelled {
            return StepResult::Cancelled;
        }
        // A new EventIdle tick: retail re-queries IsMovingAction from live
        // render state, so the same-pass bridge (this VM's own loader cues not
        // yet armed by the host) spans only the pass that emitted them
        // (research/XiEvents/OpCodes/0x0053.md).
        // Partial contract for the live query: docs/reference-citation-events-vm2-contracts.json.
        // The bridge itself has no reference counterpart.
        self.pending_action_starts.clear();
        self.pending_move_starts.clear();
        self.parked_on_request = false;
        self.event_pass_repeats = false;
        self.routine_starts.begin_update();
        if self.finished {
            return self.finish_result();
        }
        // A displayed frame holds execution at its MESWAIT until dismissal:
        // retail yields every tick with the open flag up and runs nothing else,
        // so re-stepping here must not reach the opcode again
        // (research/XiEvents/OpCodes/0x0023.md).
        // Contract observed (static): docs/reference-citation-events-vm2-contracts.json.
        if self.current_opcode() == OP_MESWAIT
            && self.message_open() == MESSAGE_OPEN_AWAITING
            && self.pending_message.is_some()
        {
            return StepResult::Waiting;
        }
        self.resume_scene();
        let mut budget = OPCODE_BUDGET_PER_STEP;
        loop {
            let Some(&op) = self.event_data.get(self.exec_pointer) else {
                // Kuluu safety policy: end instead of reading outside the
                // script. The original's unchecked fetch has no recorded
                // out-of-bounds behavior. Flag it because a well-formed event
                // terminates via END/EXECEND, so this usually means a bad
                // entry point or a decode bug.
                self.finished = true;
                self.ran_past_end = true;
                tracing::debug!(
                    exec_pointer = self.exec_pointer,
                    bytecode_len = self.event_data.len(),
                    "event VM ran past end of bytecode without END opcode"
                );
                return self.finish_result();
            };
            // Retail runs the program each frame until an opcode sets RetFlag,
            // and authored events reach one. Ours can miss it, because the
            // opcodes it steps over blind include the ones that would have
            // moved a loop's condition along; without a budget that is a hung
            // client rather than a dropped scene
            // (research/XiEvents/Event VM Functions.md EventIdle).
            // Static read of the dispatcher: docs/reference-citation-events-vm2-contracts.json.
            // The budget is Kuluu's own.
            budget -= 1;
            if budget == 0 {
                self.finished = true;
                tracing::warn!(
                    exec_pointer = self.exec_pointer,
                    op = format!("0x{op:02X}"),
                    "event VM exceeded its opcode budget; the script is looping \
                     on state this VM does not model"
                );
                return StepResult::Spun(op);
            }
            if crate::op_trace::active() {
                let (actor, thread) = self.trace_task();
                crate::op_trace::record(actor, thread, self.exec_pointer, op);
            }
            if let Some(cue) = self.talk_start_cue(op) {
                self.cues.push(cue);
            }
            if self.handles_scene_opcode(op) {
                if let Some(result) = self.scene_opcode(op) {
                    return result;
                }
                continue;
            }
            match op {
                OP_ITEM_CARD => {
                    self.set_item_card(self.getworkofs(ITEM_CARD_WORK_OFS, 0) as u16);
                    self.advance(op);
                }
                // A slot outside the table leaves the script on the instruction,
                // as the reference does.
                OP_NAME_SLOT => {
                    let slot = usize::try_from(self.getworkofs(1, 0))
                        .ok()
                        .filter(|&n| n < NAME_SLOTS);
                    let Some(slot) = slot else {
                        self.update_yielded = true;
                        return StepResult::Waiting;
                    };
                    let mut name = self.getworkstr(3);
                    name[15] = 0;
                    let number = self.getworkofs(5, 0);
                    self.event_signals.lock().unwrap().name_slots[slot] = NameSlot { name, number };
                    self.advance(op);
                }
                OP_END | 0xCA | 0xCB => {
                    self.finished = true;
                    return self.finish_result();
                }
                OP_EXECEND => {
                    self.request_completion(false);
                    self.update_yielded = true;
                    return StepResult::Waiting;
                }
                // 0x22 sets/clears the event-hide render flag on the event's own entity
                // (EntityTargetIndex[1], no target operand) — research/XiEvents/OpCodes/0x0022.md.
                // It rides the same cue as 0x4E; retail stops consulting the flag when the
                // event ends, so release_cutscene_actors owns the unhide.
                // Partial contract: docs/reference-citation-events-vm2-contracts.json.
                // That retail stops consulting the flag at event end is unverified.
                OP_EVENT_HIDE_SELF => {
                    self.cues.push(EventCue::ActorHide {
                        target: ActorLookup::EVENT_ENTITY,
                        hide: self.byte_at(EVENTHIDE_FLAG_OFS) & EVENTHIDE_FLAG_MASK != 0,
                    });
                    self.advance(op);
                }
                // The event's mode word is the operand's low word with 0x2000
                // forced. The pinned reference reads the low word, not the
                // high byte that research/XiEvents/OpCodes/0x0038.md gives.
                OP_LOCAL_MODE => {
                    let val = self.getworkofs(1, 0) as u32;
                    self.cues.push(EventCue::LocalMode {
                        mode: (val & LOCAL_MODE_WORD_MASK) as u16 | LOCAL_MODE_FORCED_BIT,
                    });
                    self.advance(op);
                }
                OP_GOTO => self.exec_pointer = self.eventgetcode(1) as usize,
                OP_IF => self.op_if(),
                OP_GET_STORE => {
                    let val = self.getworkofs(3, 0);
                    self.setworkofs(1, val, 0);
                    self.exec_pointer += 5;
                }
                // The work-slot arithmetic family (XiEvents OpCodes/0x0005-0x0019).
                // Pure integer math on the work stores, no host state — but a
                // counter these advance is what an authored loop tests, so
                // skipping them by width is what turns a `for` into a spin
                // (kuluu-cjct). Wrapping throughout: retail is C++ `int` on x86,
                // and a panicking client is worse than a wrong scene.
                // Contract observed (static) for 0x07-0x15:
                // docs/reference-citation-events-vm3-contracts.json.
                OP_SET_ONE => self.store_unary(1, 3),
                OP_SET_ZERO => self.store_unary(0, 3),
                OP_INC => {
                    let val = self.getworkofs(1, 0);
                    self.store_unary(val.wrapping_add(1), 3);
                }
                OP_DEC => {
                    let val = self.getworkofs(1, 0);
                    self.store_unary(val.wrapping_sub(1), 3);
                }
                OP_ADD => self.store_binary(|a, b| a.wrapping_add(b)),
                OP_SUB => self.store_binary(|a, b| a.wrapping_sub(b)),
                OP_MUL => self.store_binary(|a, b| a.wrapping_mul(b)),
                // Retail guards on both operands, so a zero numerator yields 0
                // rather than dividing
                // (research/XiEvents/OpCodes/0x0015.md); wrapping_div
                // additionally spares us the i32::MIN / -1 panic where x86
                // idiv would trap.
                // Contract observed (static): docs/reference-citation-events-vm2-contracts.json.
                OP_DIV => self.store_binary(|a, b| {
                    if a != 0 && b != 0 {
                        a.wrapping_div(b)
                    } else {
                        0
                    }
                }),
                OP_AND => self.store_binary(|a, b| a & b),
                OP_OR => self.store_binary(|a, b| a | b),
                OP_XOR => self.store_binary(|a, b| a ^ b),
                // The magnitude operand times the sine or cosine of the angle
                // operand, truncated toward zero; the sine is negated.
                OP_SIN => self.store_trig(|angle| -angle.sin()),
                OP_COS => self.store_trig(f64::cos),
                OP_RAND => {
                    let value = self.draw_random();
                    self.store_unary(value, 3);
                }
                // Operand 3 is the highest result.
                OP_RAND_BELOW => {
                    let count = self.getworkofs(3, 0).wrapping_add(1);
                    let value = if count == 0 {
                        0
                    } else {
                        self.draw_random().wrapping_rem(count)
                    };
                    self.store_unary(value, 5);
                }
                // The heading of the vector (operand 5, negated operand 3).
                OP_ATAN2 => {
                    let across = f64::from(self.getworkofs(3, 0).wrapping_neg());
                    let along = f64::from(self.getworkofs(5, 0) as f32);
                    let units = across.atan2(along) * ATAN2_UNITS_PER_RADIAN;
                    self.store_unary(units as i32, 7);
                }
                // From the point in operands 3 and 5 to the one in 7 and 9.
                OP_DISTANCE_2D => {
                    let square = |to: i32, from: i32| {
                        let step = to.wrapping_sub(from);
                        f64::from(step.wrapping_mul(step))
                    };
                    let sum = square(self.getworkofs(7, 0), self.getworkofs(3, 0))
                        + square(self.getworkofs(9, 0), self.getworkofs(5, 0));
                    self.store_unary(sum.sqrt() as i32, 11);
                }
                // `wrapping_shl`/`shr` mask the shift to 5 bits, which is what
                // the x86 shift retail compiles to already does
                // (research/XiEvents/OpCodes/0x0010.md, 0x0011.md).
                // Contract observed (static): docs/reference-citation-events-vm2-contracts.json.
                OP_SHL => self.store_binary(|a, b| a.wrapping_shl(b as u32)),
                OP_SHR => self.store_binary(|a, b| a.wrapping_shr(b as u32)),
                OP_BIT_SET => self.store_binary(|a, b| 1i32.wrapping_shl(b as u32) | a),
                OP_BIT_CLEAR => self.store_binary(|a, b| !1i32.wrapping_shl(b as u32) & a),
                OP_SWAP => {
                    let v1 = self.getworkofs(1, 0);
                    let v2 = self.getworkofs(3, 0);
                    self.setworkofs(1, v2, 0);
                    self.setworkofs(3, v1, 0);
                    self.exec_pointer += 5;
                }
                // Sets one bit in a work-slot bit array: operand 3 is the flat
                // bit index, split into slot and bit the same way as BITTEST, and
                // operand 5 bounds the array (research/XiEvents/OpCodes/0x003C.md).
                OP_BITARRAY_SET => self.op_bitarray_write(true),
                OP_BITARRAY_CLEAR => self.op_bitarray_write(false),
                // Signed remainder into the destination; zero when either
                // operand is zero (docs/event-map-query-observations.md).
                OP_MOD => {
                    let (a, b) = (self.getworkofs(3, 0), self.getworkofs(5, 0));
                    let value = if a == 0 || b == 0 {
                        0
                    } else {
                        a.wrapping_rem(b)
                    };
                    self.setworkofs(1, value, 0);
                    self.exec_pointer += 7;
                }
                // The seconds operand is read once, unsigned; each field goes
                // to its own work operand in order.
                OP_CALENDAR_SPLIT => {
                    let seconds = self.getworkofs(CALENDAR_SECONDS_OFS, 0) as u32;
                    for (n, field) in vana_calendar(seconds).into_iter().enumerate() {
                        self.setworkofs(CALENDAR_FIELDS_OFS + 2 * n, field as i32, 0);
                    }
                    self.exec_pointer += CALENDAR_SPLIT_SIZE;
                }
                // Stores the client game clock, in Earth seconds since the
                // Vana'diel epoch, to the operand at +1.
                OP_GAME_CLOCK => {
                    if let Some(clock) = self.game_clock {
                        let seconds = clock.now(std::time::Instant::now());
                        self.setworkofs(1, seconds as i32, 0);
                    }
                    self.exec_pointer += GAME_CLOCK_SIZE;
                }
                OP_SETBITWORK => {
                    self.op_bitwork(true);
                    self.exec_pointer += 9;
                }
                OP_GETBITWORK => {
                    self.op_bitwork(false);
                    self.exec_pointer += 9;
                }
                // The 0x76 wait, for the event entity.
                OP_TURNWAIT => {
                    if self.turn_wait_holds(self.resolve_hold_actor(ActorLookup::EVENT_ENTITY)) {
                        return StepResult::Waiting;
                    }
                    self.advance(op);
                }
                OP_FRAME_TICK => self.op_frame_tick(),
                OP_SLEEP => return self.arm_wait(|_| SLEEP_WAIT_UNITS, 1, false),
                OP_WAIT => return self.arm_wait(|vm| vm.getworkofs(1, 0) as f32, 3, true),
                // Case 0 sends the pending EVENTEND tag (EndPara = Work_Zone[1])
                // and sets RecPendingFlag; execution continues into the following
                // case-1 poll, which yields until the server acks. Case 1 with no
                // outstanding tag advances and yields; retail spins on any other case
                // byte, so authored data cannot hold one (research/XiEvents/OpCodes/0x0043.md).
                // Partial contract: docs/reference-citation-events-vm2-contracts.json.
                OP_SENDTAG => match self.byte_at(1) {
                    0 => {
                        self.event_signals.lock().unwrap().send_tag_pending = true;
                        self.arm_pending_tag(PendingTag::SendTag {
                            end_para: self.work_zone(1) as u32,
                        });
                        self.exec_pointer += 2;
                    }
                    1 => {
                        if self.event_signals.lock().unwrap().send_tag_pending {
                            return match &self.pending_ack {
                                Some(tag) => StepResult::AwaitServerAck(tag.clone()),
                                None => StepResult::Waiting,
                            };
                        }
                        self.exec_pointer += 2;
                        self.update_yielded = true;
                        return StepResult::Waiting;
                    }
                    _ => self.exec_pointer += 2,
                },
                // Case 0 sends the position tag: c2s EVENTENDXZY with x/y/z
                // scaled from work-slot raw values and the heading byte of
                // [`heading_wire_byte`] (research/XiEvents/OpCodes/0x0047.md).
                // Execution continues into the following case-1 poll, which
                // always yields: in place until the server acks, then past
                // itself (docs/reference-citation-events-vm2-contracts.json).
                OP_EVENTPOSSET => match self.byte_at(1) {
                    0 => {
                        self.arm_pending_tag(PendingTag::SendXzy {
                            x: self.getworkofs(2, 0) as f32 * XZY_COORD_SCALE,
                            // Wire order: the height is operand word 6 and z is
                            // word 4, as in `position_operands`.
                            y: self.getworkofs(6, 0) as f32 * XZY_COORD_SCALE,
                            z: self.getworkofs(4, 0) as f32 * XZY_COORD_SCALE,
                            dir: heading_wire_byte(self.getworkofs(8, 0)),
                            end_para: self.work_zone(1) as u32,
                        });
                        self.exec_pointer += 10;
                    }
                    1 => match &self.pending_ack {
                        Some(tag) => return StepResult::AwaitServerAck(tag.clone()),
                        None => return self.advance_and_yield(2),
                    },
                    _ => self.exec_pointer += 2,
                },
                // research/XiEvents/OpCodes/0x00A7.md; research/XiPackets/world/server/0x00BF.
                OP_A7_WAIT => match self.byte_at(1) {
                    0 => {
                        if self.pending_ack.is_none() {
                            self.a7_result = 0;
                            self.arm_pending_tag(PendingTag::Registration {
                                end_para: self.work_zone(1) as u32,
                            });
                        }
                        let tag = self.pending_ack.clone().expect("armed above");
                        return StepResult::AwaitServerAck(tag);
                    }
                    1 => {
                        self.setworkofs(2, self.a7_result as i32, 0);
                        self.exec_pointer += 4;
                    }
                    _ => self.exec_pointer += 2,
                },
                // 0xA6: case 0 sends the header-only 0x0EB REQSUBMAPNUM and
                // holds on the 0x10E answer; case 1 yields until it lands, then
                // steps past itself and yields; case 2 writes the answered
                // MapNum into the work slot its +2 operand selects and yields.
                // The server answers 0 when the char is npc-locked and nothing
                // otherwise; the session cancels an unanswered request
                // (research/XiEvents/OpCodes/0x00A6.md,
                // docs/reference-citation-events-vm2-contracts.json). The
                // reference holds on any other case byte; no event DAT authors
                // one, and this arm steps past it.
                OP_A6_SUBMAP => match self.byte_at(1) {
                    0 => {
                        if self.pending_ack.is_none() {
                            self.arm_pending_tag(PendingTag::SubMapNum);
                        }
                        let tag = self.pending_ack.clone().expect("armed above");
                        return StepResult::AwaitServerAck(tag);
                    }
                    1 => match &self.pending_ack {
                        Some(PendingTag::SubMapNum) => {
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                        _ => return self.advance_and_yield(2),
                    },
                    2 => {
                        self.setworkofs(2, self.a6_submap_num as i32, 0);
                        return self.advance_and_yield(4);
                    }
                    _ => self.exec_pointer += 2,
                },
                // 0xB2: mode 0 counts the shared record timer down by the integer
                // delivery clock; mode 1 polls the delivery service. Other modes
                // keep the PC and the yield flag, so the per-step budget ends them
                // (docs/event-delivery-clock-readiness-providers-20261220.md).
                OP_B2_DELIVERY => match self.byte_at(1) {
                    0 => return self.step_delivery_timer(),
                    1 => return self.step_delivery_poll(),
                    _ => {}
                },
                OP_RECIPE => return self.step_recipe(),
                OP_FRIENDPASS_87 | OP_FRIENDPASS_88 => return self.step_world_pass(op),
                OP_RANKING => {
                    if let Some(result) = self.step_ranking() {
                        return result;
                    }
                }
                OP_JUMP => {
                    let target = self.eventgetcode(1) as usize;
                    if !self.push_call(target, self.exec_pointer + 3) {
                        return StepResult::Waiting;
                    }
                }
                OP_RETURN => {
                    let target = {
                        let mut actor = self.return_stack().lock().unwrap();
                        if actor.jump_index == 0 {
                            None
                        } else {
                            actor.jump_index -= 1;
                            Some(actor.jump_table[actor.jump_index])
                        }
                    };
                    let Some(target) = target else {
                        self.finished = true;
                        return self.finish_result();
                    };
                    self.exec_pointer = target as usize;
                }
                OP_MESSAGE => {
                    let message_id = self.getworkofs(MESSAGE_ID_OFS, 0) as u32;
                    let speaker = self
                        .scene
                        .as_ref()
                        .and_then(|scene| ActorLookup(scene.actor).target_index())
                        .unwrap_or(self.speaker_index);
                    self.open_message(message_id, Some(speaker));
                    self.message_uses_outbox = true;
                    self.message_publications
                        .push(self.pending_message.clone().unwrap());
                    self.advance(op);
                }
                OP_MESSAGE_ACTOR => {
                    let speaker = self.actor_index(self.eventgetcode2(ACTOR_LOOKUP_OFS));
                    let message_id = self.getworkofs(ACTOR_MESSAGE_ID_OFS, 0) as u32;
                    self.open_message(message_id, Some(speaker));
                    self.advance(op);
                    return self.emit_open_message();
                }
                OP_MESSAGE_UNNAMED => {
                    let message_id = self.getworkofs(MESSAGE_ID_OFS, 0) as u32;
                    self.open_message(message_id, None);
                    if let Some(message) = self.pending_message.as_mut() {
                        message.narration = true;
                    }
                    self.advance(op);
                    return self.emit_open_message();
                }
                // 0x49 resolves an actor into MESCASNAMEINDEX/MESTARNAMEINDEX but
                // prints through the nameless EventMessDecodePut, so the line
                // carries no speaker (research/XiEvents/OpCodes/0x0049.md). An actor that
                // does not resolve opens no message.
                OP_MESSAGE_UNNAMED_ACTOR if !self.operand_resolves(ACTOR_LOOKUP_OFS) => {
                    self.advance(op);
                }
                OP_MESSAGE_UNNAMED_ACTOR => {
                    let message_id = self.getworkofs(ACTOR_MESSAGE_ID_OFS, 0) as u32;
                    self.open_message(message_id, None);
                    self.advance(op);
                    return self.emit_open_message();
                }
                OP_MESSAGE_ACTOR_PAIR => {
                    // Retail returns from the handler without advancing when this
                    // byte is set — a hang unless it is always 0, so treat a set
                    // byte as bytecode we cannot run
                    // (research/XiEvents/OpCodes/0x00B0.md).
                    // Partial contract: docs/reference-citation-events-vm2-contracts.json.
                    if self.byte_at(ACTOR_PAIR_STALL_FLAG_OFS) != 0 {
                        return StepResult::Unimplemented(op);
                    }
                    if !self.operand_resolves(ACTOR_PAIR_SPEAKER_OFS)
                        || !self.operand_resolves(ACTOR_PAIR_LISTENER_OFS)
                    {
                        self.advance(op);
                        continue;
                    }
                    let speaker = self.actor_index(self.eventgetcode2(ACTOR_PAIR_SPEAKER_OFS));
                    let message_id = self.getworkofs(ACTOR_PAIR_MESSAGE_ID_OFS, 0) as u32;
                    self.open_message(message_id, Some(speaker));
                    self.advance(op);
                    return self.emit_open_message();
                }
                OP_MESWAIT => match self.message_open() {
                    MESSAGE_OPEN_NONE => self.exec_pointer += 1,
                    MESSAGE_OPEN_INVALID => {
                        self.request_completion(true);
                        self.update_yielded = true;
                        return StepResult::Waiting;
                    }
                    _ => {
                        // The shared frame stays open; only this poll holds its selected instruction.
                        // Another actor can wait without owning the frame payload.
                        // The opening instruction already emitted the frame. A second
                        // emission restarts the host's automatic advance clock.
                        return StepResult::Waiting;
                    }
                },
                OP_STRINGOPS if self.byte_at(1) == INDEXED_CALL => {
                    let Some(target) = self.indexed_call_target() else {
                        return StepResult::Unimplemented(op);
                    };
                    if !self.push_call(target, self.exec_pointer + INDEXED_CALL_SIZE) {
                        return StepResult::Waiting;
                    }
                }
                OP_STRINGOPS if self.byte_at(1) == INLINE_STRING_READ => {
                    let base = usize::from(self.eventgetcode(2));
                    let row = self.getworkofs(6, 0);
                    if let Ok(row) = usize::try_from(row) {
                        let start = base.saturating_add(row.saturating_mul(STRING_TABLE_ENTRY_LEN));
                        if let Some(bytes) =
                            self.event_data.get(start..).and_then(|b| b.first_chunk())
                        {
                            self.setworkstr(4, *bytes);
                        }
                    }
                    self.exec_pointer += 8;
                }
                OP_STRINGOPS
                    if matches!(
                        self.byte_at(1),
                        INDEXED_GET | INDEXED_SET | INDEXED_GET_BOUNDED | INDEXED_SET_BOUNDED
                    ) =>
                {
                    self.indexed_work_access();
                }
                OP_QUERY => {
                    self.pending_choice = Some(EventChoice {
                        message_id: self.getworkofs(1, 0) as u32,
                        speaker_index: self.speaker_index,
                        default_index: self.getworkofs(3, 0) as u32,
                        params: self.params(),
                        hide_mask: self.getworkofs(5, 0) as u32,
                        map_preview: false,
                        map_rows: Vec::new(),
                        item_rows: Vec::new(),
                    });
                    self.selection_made = false;
                    self.exec_pointer += 7;
                }
                // QUERYWAIT: hold while the armed menu waits for the player. A
                // made selection and the path with no menu both step past the
                // opcode and yield. The no-menu path closes the talk window
                // and makes no message-frame test, so Work_Zone[0] keeps the
                // last selection (docs/reference-citation-events-vm2-contracts.json,
                // 0x25 and 0x7F).
                OP_QUERYWAIT => {
                    if !self.selection_made {
                        if let Some(choice) = self.pending_choice.clone() {
                            return StepResult::AwaitChoice(choice);
                        }
                        return self.querywait_without_menu();
                    }
                    self.selection_made = false;
                    self.pending_choice = None;
                    if self.work_zone.lock().unwrap()[0] == CHOICE_CANCELLED {
                        self.finished = true;
                        return StepResult::Cancelled;
                    }
                    return self.advance_and_yield(QUERYWAIT_SIZE);
                }
                // XiEvent ReqSet/GetReqStatus family (research/XiEvents/OpCodes/
                // 0x0027.md, 0x0028.md, 0x0029.md, 0x002A.md): actor-choreography
                // sync points. Without a scene there are no actor stacks to push
                // onto or wait on, so they complete instantly; explicit arms
                // because the fallback refuses sets_ret.
                OP_REQSET | OP_REQSET_CHECKED | OP_REQSET_PRIORITY | OP_REQWAIT => {
                    self.exec_pointer += OPCODE_META[op as usize].size as usize;
                }
                // XiEvent LOADEXTSCHEDULER (research/XiEvents/OpCodes/0x005B.md,
                // 0x0066.md): load an event motion resource into actor1, then
                // SetAction(actor1, key, actor2) unless the key is empty.
                // 0x66 is the Tpc form: the package number names two containers
                // (A + a CIB-waist-selected B) instead of one banded file id, and
                // an out-of-range package loads nothing. Each load is additionally
                // gated on actor1's entity Type byte (0x5B: {1,2,7,8}, 0x66:
                // {0,1,6}). A refused load loads nothing and arms nothing, but the
                // action still starts on the actor's own resources: the model
                // finds `key` in its own tree or plays nothing
                // (docs/s2c-038-routine-lookup-research-20261206.md Rules 3 and 4).
                // An accepted load holds
                // at the op until the host loader reports its motion resident,
                // and the cue leaves when the op advances (see `motion_load`).
                // For 0x5B and 0x66 a ready or refused load still ends the frame after the
                // op: event 821 stopped one frame after each
                // (docs/event-start-pass-model-wait-20261215.json).
                // 0x5F cases 3 and 4 are 0x5B and 0x66 with the case byte before the operands
                // (docs/event36-end-scene-and-opcode-ac-static-implement-084c-w196-20261224.json).
                // Cases 5 and 6 add a timer to them ([`routine_timer`]).
                // A ready or refused 0x5F load runs on to the next op in the same update
                // (docs/event36-clip-start-drift-analysis-implement-084c-w300-20261225.json).
                OP_LOADEXTSCHEDULER | OP_LOADEXTSCHEDULER2 | OP_SUBSCHED
                    if op != OP_SUBSCHED
                        || matches!(
                            self.event_data.get(self.exec_pointer + 1),
                            Some(
                                &(SUBSCHED_EXT_SCHEDULER
                                    | SUBSCHED_EXT_SCHEDULER2
                                    | SUBSCHED_EXT_SCHEDULER_TIMED
                                    | SUBSCHED_EXT_SCHEDULER2_TIMED)
                            )
                        ) =>
                {
                    let shift = usize::from(op == OP_SUBSCHED);
                    let case = (op == OP_SUBSCHED).then(|| self.byte_at(1));
                    let tpc = op == OP_LOADEXTSCHEDULER2
                        || matches!(
                            case,
                            Some(SUBSCHED_EXT_SCHEDULER2 | SUBSCHED_EXT_SCHEDULER2_TIMED)
                        );
                    let operand = self.getworkofs(LOADEXTSCHEDULER_FILE_OFS + shift, 0);
                    let motion = if tpc {
                        tpc_motion_packages(operand).map(ExtSchedulerMotion::Tpc)
                    } else {
                        Some(ExtSchedulerMotion::Event(event_motion_dat_id(operand)))
                    };
                    let key = self.fourcc_at(LOADEXTSCHEDULER_KEY_OFS + shift);
                    let actor1 =
                        ActorLookup(self.eventgetcode2(LOADEXTSCHEDULER_ACTOR1_OFS + shift));
                    let accepted = if tpc {
                        matches!(self.actor_type(actor1), 0 | 1 | 6)
                    } else {
                        matches!(self.actor_type(actor1), 1 | 2 | 7 | 8)
                    };
                    if let Some(motion) = motion.filter(|_| accepted) {
                        if !self.motion_load_ready(motion) {
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                    }
                    if key != [0; 4] && key != NO_ACTION_KEY {
                        // A refused load leaves the start in place: the action
                        // plays only when the actor's own resources hold `key`,
                        // which the VM cannot know, so it arms no hold.
                        if accepted {
                            self.event_pass_repeats = false;
                            self.pending_action_starts
                                .push((self.resolve_hold_actor(actor1), key));
                        }
                        self.cues.push(EventCue::ExtScheduler {
                            motion: motion.filter(|_| accepted),
                            actor1,
                            actor2: ActorLookup(
                                self.eventgetcode2(LOADEXTSCHEDULER_ACTOR2_OFS + shift),
                            ),
                            key,
                        });
                    }
                    if let Some(case) = case {
                        if accepted
                            && matches!(
                                case,
                                SUBSCHED_EXT_SCHEDULER_TIMED | SUBSCHED_EXT_SCHEDULER2_TIMED
                            )
                        {
                            let units = self.getworkofs(SUBSCHED_TIMER_UNITS_OFS, 0);
                            self.start_routine_timer(actor1, key, units);
                        }
                        self.exec_pointer += crate::opcode_meta::sub_size(OP_SUBSCHED, case)
                            .expect("the load cases of 0x5F have a width")
                            as usize;
                    } else {
                        self.exec_pointer += OPCODE_META[op as usize].size as usize;
                        self.update_yielded = true;
                        return StepResult::Waiting;
                    }
                }
                // XiEvent WAITSCHEDULOR (research/XiEvents/OpCodes/0x0053.md):
                // hold while IsMovingAction(key, actor1, actor2) is true on
                // actor1. The host arms that state as a pending hold the
                // renderer's finish report releases; with nothing armed the
                // wait falls through, which is also retail's path when either
                // actor fails to resolve.
                // Partial contract: docs/reference-citation-events-vm2-contracts.json.
                OP_WAITSCHEDULOR => {
                    if self.routine_wait_holds(ROUTINE_OPERANDS) {
                        return StepResult::Waiting;
                    }
                    self.exec_pointer += OPCODE_META[op as usize].size as usize;
                }
                // XiEvent WAITMAPSCHEDULOR (research/XiEvents/OpCodes/0x0054.md):
                // retail polls the zone object for the 0x2D routine, not an
                // actor, so this parks on the host's hold for the zone sentinel.
                // Partial contract: docs/reference-citation-events-vm2-contracts.json.
                OP_WAITMAPSCHEDULOR => {
                    let key = self.fourcc_at(WAITSCHEDULOR_KEY_OFS);
                    if self.action_running(ActorLookup::ZONE, key) {
                        self.parked_on_action_hold = true;
                        return StepResult::Waiting;
                    }
                    self.parked_on_action_hold = false;
                    self.exec_pointer += OPCODE_META[op as usize].size as usize;
                }
                // XiEvent WAITLOADSCHEDULER (research/XiEvents/OpCodes/0x0055.md):
                // same hold, keyed on the actor1/key pair a 0x45 or 0x5B started.
                // The seven twins run the identical hold on their own scheduler
                // DAT base, which names no file in this model: the loader that
                // armed the hold already chose the DAT and the routine
                // (research/XiEvents/OpCodes/0x00A0.md and kin).
                OP_WAITLOADSCHEDULER
                | OP_WAITLOADSCHED_TWIN_A0
                | OP_WAITLOADSCHED_TWIN_A2
                | OP_WAITLOADSCHED_TWIN_BC
                | OP_WAITLOADSCHED_TWIN_C6
                | OP_WAITLOADSCHED_TWIN_CE
                | OP_WAITLOADSCHED_TWIN_D1
                | OP_WAITLOADSCHED_TWIN_D6 => {
                    if self.routine_wait_holds(LOADED_ROUTINE_OPERANDS) {
                        return StepResult::Waiting;
                    }
                    self.exec_pointer += OPCODE_META[op as usize].size as usize;
                }
                // Actor early-exit advances before yielding and does not consume record time.
                OP_ACTOR_NOP => {
                    self.eventgetcode2(ACTOR_NOP_ACTOR_OFS);
                    self.advance(op);
                    self.update_yielded = true;
                    return StepResult::Waiting;
                }
                // 0xC1 kills the named entity's last action and returns it to
                // idle, then yields (research/XiEvents/OpCodes/0x00C1.md): the
                // stop-all the ActorStopAction cue already carries, on the
                // resolved actor, no key. An actor retail's GetActorIndex would
                // drop emits nothing.
                // Partial contract: docs/reference-citation-events-vm2-contracts.json.
                OP_KILL_LAST_ACTION => {
                    let actor = ActorLookup(self.eventgetcode2(KILL_LAST_ACTION_ACTOR_OFS));
                    // The stop waits in place for the actor's model, as 0x80 does.
                    if self.actor_resolved(self.resolve_member_lookup(actor))
                        && self.actor_model_loading(actor)
                    {
                        self.update_yielded = true;
                        return StepResult::Waiting;
                    }
                    if self.actor_resolved(actor) {
                        self.cues
                            .push(EventCue::ActorStopAction { actor, key: None });
                    }
                    return self.advance_and_yield(OPCODE_META[op as usize].size as usize);
                }
                // 0x6E plays an emote on the named actor. The gathering events
                // run it on the player and then wait with 0x99; the emote's
                // routine is the motion the player sees. The same-pass bridge
                // lets a 0x99 in this pass see the emote as running before the
                // host arms its hold from the drained cue.
                OP_EMOT => {
                    let actor = ActorLookup(self.eventgetcode2(EMOT_ACTOR_OFS));
                    // Like 0x99, it yields while the actor's one animation slot is busy.
                    if self.actor_resolved(actor) && self.emote_running(actor) {
                        self.parked_on_action_hold = true;
                        return StepResult::Waiting;
                    }
                    self.parked_on_action_hold = false;
                    if self.actor_resolved(actor) {
                        // The gathering events hold the emote id in the low
                        // byte and 0 above it. Reading the next byte as the
                        // emote param is unverified.
                        let value = self.getworkofs(EMOT_VALUE_OFS, 0) as u32;
                        self.pending_action_starts
                            .push((self.resolve_hold_actor(actor), EMOTE_ANIMATION_KEY));
                        self.cues.push(EventCue::Emote {
                            actor,
                            emote_id: (value & 0xFF) as u16,
                            param: ((value >> 8) & 0xFF) as u16,
                        });
                    }
                    self.advance(op);
                }
                // 0x99 yields while an emote of the named actor holds it.
                OP_ANIMWAIT => {
                    let actor = ActorLookup(self.eventgetcode2(ANIMWAIT_ACTOR_OFS));
                    if self.emote_running(actor) {
                        self.parked_on_action_hold = true;
                        return StepResult::Waiting;
                    }
                    self.parked_on_action_hold = false;
                    self.advance(op);
                }
                // 0x63 yields while the event entity's animation slot is busy. It
                // then stores its work value as a motion package number and plays
                // that package's `emot` routine, not an emote id, so it emits no
                // [`EventCue::Emote`]. No shipped event reaches it.
                OP_PLAYANIM => {
                    if self.emote_running(ActorLookup::EVENT_ENTITY) {
                        self.parked_on_action_hold = true;
                        return StepResult::Waiting;
                    }
                    self.parked_on_action_hold = false;
                    self.advance(op);
                }

                // XiEvent MAPSCHEDULOR (research/XiEvents/OpCodes/0x002D.md): start the
                // zone-level routine `key`, waited on by 0x54. Kuluu resolves `key` out
                // of the current zone's own model DAT (ffxi-dat
                // scheduler::zone_scene_file_id, with the entrance/instance partner and
                // non-model carriers as fallbacks); retail runs it out of the same file
                // via the zone object. The host parks that wait on a pending hold the
                // renderer's finish report releases (the routine's authored length in the
                // file is its deadline); the same-batch bridge covers a 0x54 that runs
                // before this cue drains.
                // Partial contract: docs/reference-citation-events-vm2-contracts.json.
                // That retail reads the same file is unverified.
                OP_MAPSCHEDULOR if !self.routine_actors_resolve(ROUTINE_OPERANDS) => {
                    self.advance(op);
                }
                OP_MAPSCHEDULOR => {
                    let key = self.fourcc_at(MAPSCHEDULOR_KEY_OFS);
                    self.pending_action_starts.push((ActorLookup::ZONE, key));
                    self.cues.push(EventCue::ZoneScheduler {
                        key,
                        actor1: ActorLookup(self.eventgetcode2(WAITSCHEDULOR_ACTOR1_OFS)),
                        actor2: ActorLookup(self.eventgetcode2(MAPSCHEDULOR_ACTOR2_OFS)),
                    });
                    self.exec_pointer += OPCODE_META[op as usize].size as usize;
                }
                OP_SCHEDULOR => {
                    let actor1 = ActorLookup(self.eventgetcode2(SCHEDULOR_ACTOR1_OFS));
                    let key = self.fourcc_at(SCHEDULOR_KEY_OFS);
                    // The same-pass bridge the other loaders use: a 0x53 that
                    // follows the 0x2C in one pass must see the routine as
                    // running, the way retail's IsMovingAction does
                    // (research/XiEvents/OpCodes/0x0053.md). The host's pending hold from
                    // the drained cue takes over from the bridge.
                    // Partial contract: docs/reference-citation-events-vm2-contracts.json.
                    self.pending_action_starts
                        .push((self.resolve_hold_actor(actor1), key));
                    self.event_pass_repeats = false;
                    self.cues.push(EventCue::ActorMotion {
                        actor1,
                        actor2: ActorLookup(self.eventgetcode2(SCHEDULOR_ACTOR2_OFS)),
                        key,
                    });
                    self.advance(op);
                }
                // 0xDA: store provider entry 67, or 0xFFFFFFFF when the
                // provider or its entry is absent.
                OP_DA => {
                    let value = self
                        .event_data_entry(OP_DA_PROVIDER_ENTRY)
                        .unwrap_or(OP_DA_MISSING);
                    self.store_unary(value as i32, OPCODE_META[op as usize].size as usize);
                }
                OP_LOADEVENTSCHEDULER2 => {
                    let file = dat_id_helper(self.getworkofs(LOADEVENTSCHEDULER2_FILE_OFS, 0));
                    let actor1 = ActorLookup(self.eventgetcode2(LOADEVENTSCHEDULER2_ACTOR1_OFS));
                    let tag = self.fourcc_at(LOADEVENTSCHEDULER2_TAG_OFS);
                    let dat_id = SCHEDULER_DAT_ID_BASE.wrapping_add(file as u32);
                    self.pending_action_starts
                        .push((self.resolve_hold_actor(actor1), tag));
                    self.cues.push(EventCue::Scheduler {
                        dat_id,
                        actor1,
                        actor2: ActorLookup(self.eventgetcode2(LOADEVENTSCHEDULER2_ACTOR2_OFS)),
                        tag,
                        duration: self.getworkofs(LOADEVENTSCHEDULER2_DURATION_OFS, 0) as u16,
                    });
                    self.note_routine_start(dat_id, tag);
                    self.advance(op);
                }
                // The 0x45 twins: the same helper and layout, but each on its
                // own DAT base and with the work value used raw — the
                // `dat_id_helper` remap is the 0x45-only branch of the helper
                // (research/XiEvents/OpCodes/0x0045.md, 0x0062.md and kin).
                OP_SCHED_TWIN_62 | OP_SCHED_TWIN_9F | OP_SCHED_TWIN_BB | OP_SCHED_TWIN_C5
                | OP_SCHED_TWIN_CD | OP_SCHED_TWIN_D0 | OP_SCHED_TWIN_D5 => {
                    let base = scheduler_twin_base(op).expect("matched a 0x45 twin");
                    let dat_id = base + self.getworkofs(LOADEVENTSCHEDULER2_FILE_OFS, 0) as u32;
                    let actor1 = ActorLookup(self.eventgetcode2(LOADEVENTSCHEDULER2_ACTOR1_OFS));
                    let tag = self.fourcc_at(LOADEVENTSCHEDULER2_TAG_OFS);
                    self.pending_action_starts
                        .push((self.resolve_hold_actor(actor1), tag));
                    self.cues.push(EventCue::Scheduler {
                        dat_id,
                        actor1,
                        actor2: ActorLookup(self.eventgetcode2(LOADEVENTSCHEDULER2_ACTOR2_OFS)),
                        tag,
                        duration: self.getworkofs(LOADEVENTSCHEDULER2_DURATION_OFS, 0) as u16,
                    });
                    self.note_routine_start(dat_id, tag);
                    self.advance(op);
                }
                // 0x50 kills the tag-named action on actor1
                // (research/XiEvents/OpCodes/0x0050.md).
                OP_ENDSCHEDULOR => {
                    self.stop_named_routine(ROUTINE_OPERANDS);
                    self.advance(op);
                }
                // 0x51 stops the zone routine that a 0x2D started under the +9
                // key, through the zone rather than actor1's motion. It makes
                // the same actor gates as 0x50 and skips the stop when either
                // actor does not resolve (docs/reference-citation-events-vm2-contracts.json).
                OP_ENDMAPSCHEDULOR => {
                    let actor1 = ActorLookup(self.eventgetcode2(ENDSCHEDULOR_ACTOR1_OFS));
                    let actor2 = ActorLookup(self.eventgetcode2(MAPSCHEDULOR_ACTOR2_OFS));
                    if self.actor_resolved(actor1) && self.actor_resolved(actor2) {
                        let key = self.fourcc_at(ENDSCHEDULOR_TAG_OFS);
                        self.release_zone_routine(key);
                        self.cues.push(EventCue::ZoneSchedulerStop { key });
                    }
                    self.advance(op);
                }
                OP_ENDLOADSCHEDULER_MAIN
                | OP_ENDLOADSCHED_TWIN_A1
                | OP_ENDLOADSCHED_TWIN_A3
                | OP_ENDLOADSCHED_TWIN_BD
                | OP_ENDLOADSCHED_TWIN_C7
                | OP_ENDLOADSCHED_TWIN_CF
                | OP_ENDLOADSCHED_TWIN_D2
                | OP_ENDLOADSCHED_TWIN_D7 => {
                    self.stop_named_routine(LOADED_ROUTINE_OPERANDS);
                    self.advance(op);
                }
                // The cast is the spell effect DAT for the work operand's
                // animation index, its `main` routine on actor1 with actor2 as
                // the target: the same file and routine a 0x028 magic finish
                // plays, so the 0x45 cue carries it unchanged. No hold entry:
                // retail's 0x73 arms no wait of its own and the scripts that
                // author it cover the cast with a 0x1C WAIT
                // (research/XiEvents/OpCodes/0x0073.md). A work operand outside
                // u16 names no file and plays nothing, like retail's
                // unresolved-actor early return.
                // Partial contract: docs/reference-citation-events-vm2-contracts.json.
                OP_MAGICSCHEDULOR => {
                    let actor1 = ActorLookup(self.eventgetcode2(MAGICSCHEDULOR_ACTOR1_OFS));
                    let actor2 = ActorLookup(self.eventgetcode2(MAGICSCHEDULOR_ACTOR2_OFS));
                    if let Ok(animation) = u16::try_from(self.getworkofs(MAGICSCHEDULOR_KEY_OFS, 0))
                    {
                        let cast = EventCue::Scheduler {
                            dat_id: MAGIC_DAT_ID_BASE + u32::from(animation),
                            actor1,
                            actor2,
                            tag: MAGIC_ROUTINE_TAG,
                            duration: SCHEDULER_DURATION_FROM_DAT,
                        };
                        self.delayed_casts.push((MAGIC_CAST_START_DELAY_SECS, cast));
                    }
                    self.advance(op);
                }
                OP_ACTOR_EFFECT => {
                    if let Some(cue) = self.actor_effect_cue() {
                        self.cues.push(cue);
                    }
                    self.advance(op);
                }
                // With an actor that is not loaded, the pinned executable's handlers step
                // this opcode 6 whatever the sub and do not step 0xD3 at all, so it runs
                // an operand as an opcode or repeats 0xD3 without end (static read, not
                // observed). Kuluu keeps the full width for both on purpose, as a
                // reference defect:
                // docs/event-vm-list-b-width-check-implement-c399-w21-20261223.json.
                OP_ACTOR_ROTATION => {
                    if let Some(cue) = self.actor_rotation_cue() {
                        self.cues.push(cue);
                    }
                    self.advance(op);
                }
                // Operand 0 raises the sound-effect limit; any other value restores it
                // (docs/se-mixer-reference-observations-20261201.md, Voice limit).
                OP_SOUND_LIMIT => {
                    self.cues.push(EventCue::SoundEffectLimit {
                        raised: self.byte_at(1) == 0,
                    });
                    self.advance(op);
                }
                // Unsupported cases skip the declared width to avoid decoding operands as
                // opcodes; this fallback is not retail's non-advancing unknown-case path.
                // Contract observed (static): docs/reference-citation-events-vm-contracts.json.
                OP_MAGIC_TWIN => {
                    let case = self.byte_at(MAGIC_TWIN_CASE_OFS);
                    let actor1 = ActorLookup(self.eventgetcode2(MAGIC_TWIN_ACTOR1_OFS));
                    let actor2 = ActorLookup(self.eventgetcode2(MAGIC_TWIN_ACTOR2_OFS));
                    if case <= 2 {
                        if let Ok(animation) = u16::try_from(self.getworkofs(MAGIC_TWIN_KEY_OFS, 0))
                        {
                            self.cues.push(EventCue::Scheduler {
                                dat_id: MAGIC_DAT_ID_BASE + u32::from(animation),
                                actor1,
                                actor2,
                                tag: MAGIC_ROUTINE_TAG,
                                duration: SCHEDULER_DURATION_FROM_DAT,
                            });
                        }
                    }
                    self.exec_pointer += MAGIC_TWIN_SIZE;
                }
                // 0x7D runs the work-operand scheduler on the local player with
                // the player as its own target — the rank-up animations
                // (research/XiEvents/OpCodes/0x007D.md).
                OP_LOCAL_PLAYER_SCHEDULER => {
                    let file = self.getworkofs(LOCAL_PLAYER_SCHEDULER_FILE_OFS, 0) as u32;
                    self.cues.push(EventCue::Scheduler {
                        dat_id: LOCAL_PLAYER_SCHEDULER_DAT_ID_BASE + file,
                        actor1: ActorLookup::LOCAL_PLAYER,
                        actor2: ActorLookup::LOCAL_PLAYER,
                        tag: MAGIC_ROUTINE_TAG,
                        duration: SCHEDULER_DURATION_FROM_DAT,
                    });
                    self.advance(op);
                }
                // Scene and non-scene movement read the same actor-owned speed.
                OP_MAIN_SPEED => {
                    self.set_movement_speed(self.getworkofs(MAIN_SPEED_OFS, 0));
                    self.advance(op);
                }
                OP_ANIMATION_SPEED => {
                    let speed = self.getworkofs(ANIMATION_SPEED_OFS, 0);
                    self.cues.push(EventCue::ActorAnimationSpeed {
                        actor: ActorLookup::EVENT_ENTITY,
                        speed,
                    });
                    self.advance(op);
                }
                OP_SMOVE => return StepResult::Unimplemented(op),
                // Resource readiness yields independently of the task clock, including immediately resident results.
                OP_GETWEATHER => {
                    match self.byte_at(1) {
                        0x00 => {
                            let region = self.getworkofs(2, 0);
                            let result = u32::try_from(region).ok().and_then(|region| {
                                let bank = ffxi_dat::weather::ForecastBank::for_region(region);
                                self.weather_forecast
                                    .as_ref()
                                    .filter(|data| data.has_bank(bank))
                                    .map(|forecast| ForecastResource::Ready {
                                        forecast: forecast.clone(),
                                        bank,
                                    })
                            });
                            self.exec_pointer += if result.is_some() { 4 } else { 10 };
                            self.forecast = result.unwrap_or(ForecastResource::Unavailable);
                        }
                        0x01 => {
                            let resource = std::mem::replace(
                                &mut self.forecast,
                                ForecastResource::Unavailable,
                            );
                            if let ForecastResource::Ready { forecast, bank } = resource {
                                let region = u32::try_from(self.getworkofs(2, 0)).ok();
                                let day = u32::try_from(self.getworkofs(4, 0)).ok();
                                if let Some(values) = region.zip(day).and_then(|(region, day)| {
                                    forecast.values_from_bank(bank, region, day)
                                }) {
                                    self.work_zone.lock().unwrap()[2..5].copy_from_slice(&values);
                                }
                            }
                            // Failed, consumed, or malformed results never read stale storage.
                            self.exec_pointer += 6;
                        }
                        _ => {}
                    }
                    self.update_yielded = true;
                    return StepResult::Waiting;
                }
                // 0x82 RANGE_RECT: find the zone range rect named by the u32 at
                // +1 and hit-test the event entity's tracked position against it;
                // a hit advances 7, a miss (no rect, no position, or outside) jumps
                // to the u16 at +5 (research/XiEvents/OpCodes/0x0082.md).
                OP_RANGE_RECT => {
                    let rect_id = self.eventgetcode2(1);
                    if self.range_rect_hit(rect_id) {
                        self.exec_pointer += 7;
                    } else {
                        self.exec_pointer = self.eventgetcode(5) as usize;
                    }
                }
                // 0x39 SetFacing: set the event entity's facing, the raw work
                // value on the 0..4095 heading scale (research/XiEvents/OpCodes/
                // 0x0039.md).
                OP_SET_FACING => {
                    let heading = self.getworkofs(SET_FACING_OFS, 0);
                    self.cues.push(EventCue::ActorFace {
                        actor: ActorLookup::EVENT_ENTITY,
                        heading,
                    });
                    self.advance(op);
                }
                // 0x4B: turn the named actor to the work-operand yaw
                // (research/XiEvents/OpCodes/0x004B.md).
                OP_YAW => {
                    let actor = ActorLookup(self.eventgetcode2(YAW_ACTOR_OFS));
                    let heading = self.getworkofs(YAW_HEADING_OFS, 0);
                    self.set_work_heading(actor, heading);
                    self.start_hold(actor, TURN_HOLD_KEY);
                    self.cues.push(EventCue::ActorTurn { actor, heading });
                    self.advance(op);
                }
                // 0x36: place the event entity at the work-operand position, no
                // heading (research/XiEvents/OpCodes/0x0036.md). The player draws
                // at the place, so later walks start there
                // (docs/event-vm-opcode-paired-implement-c399-w13-20261223.json).
                OP_SET_EVENT_POS => {
                    let mut position = self.position_operands(SET_EVENT_POS_X_OFS, false);
                    if let Some(heading) = self.event_entity_heading() {
                        position.heading = heading;
                    }
                    if !self.snap_placed_player(ActorLookup::EVENT_ENTITY, position) {
                        self.record_actor_placement(ActorLookup::EVENT_ENTITY, position);
                    }
                    self.cues.push(EventCue::ActorPlace {
                        actor: ActorLookup::EVENT_ENTITY,
                        position,
                    });
                    self.advance(op);
                }
                // 0xBA: place the named actor at the work-operand position and
                // heading (research/XiEvents/OpCodes/0x00BA.md).
                OP_SET_ACTOR_POS => {
                    let actor = ActorLookup(self.eventgetcode2(SET_ACTOR_POS_ACTOR_OFS));
                    let position = self.position_operands(SET_ACTOR_POS_X_OFS, true);
                    if !self.snap_placed_player(actor, position) {
                        self.record_actor_placement(actor, position);
                    }
                    self.cues.push(EventCue::ActorPlace { actor, position });
                    self.advance(op);
                }
                // Case 2 writes 1 to its work operand while the camera follows the
                // player, else 0. Every case above 3 only advances.
                // Partial contract: docs/reference-citation-events-vm2-contracts.json.
                OP_DEFCAMERA => {
                    self.define_camera();
                    self.advance(op);
                }
                // 0x20 writes retail's CliEventUcFlag; while it holds, the
                // player's CanIMove is false (research/XiEvents/OpCodes/0x0020.md).
                // Partial contract: docs/reference-citation-events-vm2-contracts.json.
                OP_PLAYER_CONTROL => {
                    self.cues.push(EventCue::PlayerControl {
                        locked: self.byte_at(PLAYER_CONTROL_FLAG_OFS) != 0,
                    });
                    self.advance(op);
                }
                OP_EVENT_FLAG_SNAP_HOLD | OP_ACTOR_FLAG_A | OP_ACTOR_FLAG_B => {
                    let (flag, target) = match op {
                        OP_EVENT_FLAG_SNAP_HOLD => {
                            (EventActorFlag::FloorSnapHold, ActorLookup::EVENT_ENTITY)
                        }
                        OP_ACTOR_FLAG_A => (
                            EventActorFlag::ExtraA,
                            ActorLookup(self.eventgetcode2(ACTOR_FLAG_TARGET_OFS)),
                        ),
                        _ => (
                            EventActorFlag::ExtraB,
                            ActorLookup(self.eventgetcode2(ACTOR_FLAG_TARGET_OFS)),
                        ),
                    };
                    let set = self.byte_at(ACTOR_FLAG_VALUE_OFS) & 1 != 0;
                    if op == OP_EVENT_FLAG_SNAP_HOLD {
                        self.set_floor_snap_hold(target, set);
                    }
                    self.cues.push(EventCue::ActorFlag { target, flag, set });
                    self.advance(op);
                }
                OP_ACTOR_FLAG_2F | OP_ACTOR_FLAG_86 => {
                    let flag = if op == OP_ACTOR_FLAG_2F {
                        EventActorFlag::Op2f
                    } else {
                        EventActorFlag::Op86
                    };
                    self.cues.push(EventCue::ActorFlag {
                        target: ActorLookup(self.eventgetcode2(ACTOR_FLAG_TARGET_OFS)),
                        flag,
                        set: self.byte_at(ACTOR_FLAG_VALUE_OFS) & 1 != 0,
                    });
                    self.advance(op);
                }
                OP_ACTOR_FLAG_7C => {
                    self.cues.push(EventCue::ActorFlag {
                        target: ActorLookup(self.eventgetcode2(ACTOR_FLAG_TARGET_OFS)),
                        flag: EventActorFlag::Op7c,
                        set: self.byte_at(ACTOR_FLAG_VALUE_OFS) != 0,
                    });
                    self.advance(op);
                }
                OP_ACTOR_FLAG_61 | OP_ACTOR_FLAG_A4 | OP_ACTOR_FLAG_A5 => {
                    let flag = match op {
                        OP_ACTOR_FLAG_61 => EventActorFlag::Op61,
                        OP_ACTOR_FLAG_A4 => EventActorFlag::OpA4,
                        _ => EventActorFlag::OpA5,
                    };
                    self.cues.push(EventCue::ActorFlag {
                        target: ActorLookup::EVENT_ENTITY,
                        flag,
                        set: self.byte_at(ACTOR_FLAG_VALUE_OFS) & 1 != 0,
                    });
                    self.advance(op);
                }
                OP_ACTOR_MODEL_REBUILD => {
                    self.cues.push(EventCue::ActorFlag {
                        target: ActorLookup::EVENT_ENTITY,
                        flag: EventActorFlag::ModelRebuild,
                        set: true,
                    });
                    self.advance(op);
                }
                OP_ACTOR_FLAG_C0 => {
                    self.cues.push(EventCue::ActorFlag {
                        target: ActorLookup::EVENT_ENTITY,
                        flag: EventActorFlag::OpC0,
                        set: self.getworkofs(ACTOR_FLAG_WORK_OFS, 0) & 1 != 0,
                    });
                    self.advance(op);
                }
                OP_ACTOR_MODEL_ENTER => {
                    let variant = self.getworkofs(ACTOR_FLAG_WORK_OFS, 0);
                    for (flag, set) in [
                        (EventActorFlag::ModelMode, true),
                        (EventActorFlag::ModelVariantLow, variant & 1 != 0),
                        (EventActorFlag::ModelVariantHigh, variant & 2 != 0),
                    ] {
                        self.cues.push(EventCue::ActorFlag {
                            target: ActorLookup::EVENT_ENTITY,
                            flag,
                            set,
                        });
                    }
                    self.request_look_model();
                    self.advance(op);
                }
                OP_ACTOR_MODEL_LEAVE => {
                    self.cues.push(EventCue::ActorFlag {
                        target: ActorLookup::EVENT_ENTITY,
                        flag: EventActorFlag::ModelMode,
                        set: false,
                    });
                    self.request_look_model();
                    self.advance(op);
                }
                OP_WIND_OVERRIDE => {
                    self.cues.push(EventCue::WindOverride {
                        base: self.getworkofs(WIND_BASE_OFS, 0),
                        width: self.getworkofs(WIND_WIDTH_OFS, 0),
                    });
                    self.advance(op);
                }
                OP_EVENTHIDE => {
                    self.cues.push(EventCue::ActorHide {
                        target: ActorLookup(self.eventgetcode2(EVENTHIDE_TARGET_OFS)),
                        hide: self.byte_at(EVENTHIDE_FLAG_OFS) & EVENTHIDE_FLAG_MASK != 0,
                    });
                    self.advance(op);
                }
                // 0xC8 opens the map window on the work-slot zone id —
                // research/XiEvents/OpCodes/0x00C8.md.
                OP_MAP_TUTORIAL => {
                    self.cues.push(EventCue::MapOpen {
                        map_id: self.getworkofs(MAP_OPEN_ID_OFS, 0),
                        submap: Some(self.getworkofs(MAP_OPEN_SUBMAP_OFS, 0) as i16),
                        tutorial: self.getworkofs(MAP_OPEN_TUTORIAL_OFS, 0) as u16 != 0,
                    });
                    self.advance(op);
                }
                // 0x8B places a named marker on the player's map —
                // research/XiEvents/OpCodes/0x008B.md.
                OP_MAP_MARKER => {
                    self.cues.push(self.map_marker_cue(MAP_MARKER_SLOT_OFS));
                    self.advance(op);
                }
                // 0xB8 is 0x8B with a page operand before the slot. The cue
                // drops the page, so an open event map keeps its current page;
                // the reference switches to the named page. Zelala names the
                // page its 0x8D opened (docs/event-map-page-marker-static-research-implement-ad37-w19-20261216.json).
                OP_MAP_PAGE_MARKER => {
                    self.cues
                        .push(self.map_marker_cue(MAP_PAGE_MARKER_SLOT_OFS));
                    self.advance(op);
                }
                // 0xB9 cases 0 and 1 clear a marker slot; other cases do
                // nothing (docs/event-map-page-marker-static-research-implement-ad37-w19-20261216.json).
                OP_MAP_MARKER_REMOVE => {
                    let slot = self.getworkofs(MAP_MARKER_REMOVE_SLOT_OFS, 0) as u16;
                    match self.byte_at(MAP_MARKER_REMOVE_CASE_OFS) {
                        0 => self.cues.push(EventCue::MapMarkerRemove {
                            map_id: Some(self.getworkofs(MAP_MARKER_REMOVE_ID_OFS, 0)),
                            slot,
                        }),
                        1 => self
                            .cues
                            .push(EventCue::MapMarkerRemove { map_id: None, slot }),
                        _ => {}
                    }
                    self.advance(op);
                }
                // 0xA8 opens no window. Case 0 loads the zone's map page,
                // clears one event marker slot and unloads the page; case 1
                // only clears the slot on the loaded page
                // (docs/event-map-slot-reset-static-research-implement-084c-w51-20261224.json).
                OP_MAP_SLOT_RESET => {
                    let slot = self.getworkofs(MAP_SLOT_RESET_SLOT_OFS, 0) as u16;
                    match self.byte_at(MAP_SLOT_RESET_CASE_OFS) {
                        0 => {
                            let map_id = self.getworkofs(MAP_SLOT_RESET_ID_OFS, 0);
                            self.cues.push(EventCue::MapPageLoad { map_id });
                            self.cues.push(EventCue::MapMarkerRemove {
                                map_id: Some(map_id),
                                slot,
                            });
                        }
                        1 => self
                            .cues
                            .push(EventCue::MapMarkerRemove { map_id: None, slot }),
                        _ => {}
                    }
                    self.advance(op);
                }
                // 0x89 opens the map on the work-slot zone id, sub-menus
                // hidden (research/XiEvents/OpCodes/0x0089.md).
                OP_OPEN_MAP => {
                    self.cues.push(EventCue::MapOpen {
                        map_id: self.getworkofs(OPEN_MAP_ID_OFS, 0),
                        submap: None,
                        tutorial: false,
                    });
                    self.advance(op);
                }
                // 0x8D opens the map like 0x89, on the page its second
                // operand names (docs/event-map-page-marker-static-research-implement-ad37-w19-20261216.json).
                OP_OPEN_MAP_PAGE => {
                    self.cues.push(EventCue::MapOpen {
                        map_id: self.getworkofs(OPEN_MAP_ID_OFS, 0),
                        submap: Some(self.getworkofs(OPEN_MAP_PAGE_OFS, 0) as i16),
                        tutorial: false,
                    });
                    self.advance(op);
                }
                OP_CLOSE_MAP => {
                    self.cues.push(EventCue::MapClose);
                    self.start_hold(ActorLookup::ZONE, MAP_CLOSE_HOLD_KEY);
                    self.advance(op);
                }
                // 0xD4 MAP_QUERY: cases 0 and 2 run the 0x24 query and park on
                // the answer; case 0 also asks for the map preview. Case 1
                // gives an option row its map marker and case 3 its item.
                // Cases 4/5 describe rows for a window that is not modeled.
                // Each row case replaces the slot's descriptor; an unknown
                // case parks (docs/event-map-query-observations.md).
                OP_MAP_QUERY => {
                    let sub = self.byte_at(1);
                    match sub {
                        0 | 2 => {
                            if self.selection_made {
                                self.selection_made = false;
                                self.pending_choice = None;
                                self.query_rows.clear();
                                if self.work_zone.lock().unwrap()[0] == CHOICE_CANCELLED {
                                    self.finished = true;
                                    return StepResult::Cancelled;
                                }
                                self.exec_pointer += 8;
                            } else {
                                self.arm_map_query_choice(sub == 0);
                                return match self.pending_choice.clone() {
                                    Some(choice) => StepResult::AwaitChoice(choice),
                                    None => StepResult::AwaitMessageAck,
                                };
                            }
                        }
                        1 => {
                            let marker = MapMarkerRef {
                                category: self.getworkofs(4, 0) as u16,
                                id: self.getworkofs(6, 0) as u16,
                            };
                            self.write_query_slot(QuerySlot::Marker(marker));
                            self.exec_pointer += 8;
                        }
                        3 => {
                            let item = self.getworkofs(4, 0) as u16;
                            self.write_query_slot(QuerySlot::Item(ItemRow { item, data: None }));
                            self.exec_pointer += 6;
                        }
                        4 | 5 => {
                            let item = self.getworkofs(4, 0) as u16;
                            let data = self.item_row_data(sub == 5);
                            self.write_query_slot(QuerySlot::Item(ItemRow { item, data }));
                            self.exec_pointer += 12;
                        }
                        _ => return StepResult::Unimplemented(op),
                    }
                }
                // 0x67's two operands are the position of the following message lines;
                // 0x68 clears it
                // (docs/event-message-position-0x67-observation-implement-084c-w259-20261225.json).
                OP_HIDE_HUD => {
                    let position = TextPlacement {
                        x: self.getworkofs(HIDE_HUD_X_OFS, 0) as i16,
                        y: self.getworkofs(HIDE_HUD_Y_OFS, 0) as i16,
                    };
                    self.event_signals
                        .lock()
                        .unwrap()
                        .message_position
                        .set(Some(position));
                    self.cues.push(EventCue::HudHide { hide: true });
                    self.advance(op);
                }
                OP_SHOW_HUD => {
                    self.event_signals
                        .lock()
                        .unwrap()
                        .message_position
                        .set(None);
                    self.cues.push(EventCue::HudHide { hide: false });
                    self.advance(op);
                }
                // 0x77 holds the game clock at its authored hour and shows its authored
                // weather at once; 255 in either operand means no change
                // (research/XiEvents/OpCodes/0x0077.md,
                // docs/event-vm-weather-blink-talk-stop-spec-impl-131d-i9-20261208.json).
                OP_STOP_CLOCK => {
                    let hour = self.getworkofs(STOP_CLOCK_HOUR_OFS, 0);
                    if hour != STOP_CLOCK_NO_CHANGE {
                        self.cues.push(EventCue::ClockHold {
                            stop: true,
                            hour: Some(hour.rem_euclid(24) as u32),
                            minute: 0,
                            day_from_epoch: None,
                        });
                    }
                    let weather = self.getworkofs(STOP_CLOCK_WEATHER_OFS, 0);
                    if weather != STOP_CLOCK_NO_CHANGE {
                        self.cues.push(EventCue::WeatherOverride {
                            weather: weather as u16,
                            fade_seconds: 0,
                        });
                    }
                    self.advance(op);
                }
                // 0x78 releases the clock and applies the stored server weather again.
                OP_RESTORE_CLOCK => {
                    self.cues.push(EventCue::ClockHold {
                        stop: false,
                        hour: None,
                        minute: 0,
                        day_from_epoch: None,
                    });
                    self.cues.push(EventCue::WeatherRestore);
                    self.advance(op);
                }
                OP_EVENT_WEATHER_FAMILY if self.byte_at(1) == EVENT_WEATHER_SUB => {
                    self.cues.push(EventCue::WeatherOverride {
                        weather: self.getworkofs(EVENT_WEATHER_NUMBER_OFS, 0) as u16,
                        fade_seconds: self.getworkofs(EVENT_WEATHER_FADE_OFS, 0).max(0) as u32,
                    });
                    self.advance(op);
                }
                OP_EVENT_WEATHER_FAMILY => {
                    if let Some(cue) = self.actor_field_cue() {
                        self.cues.push(cue);
                    }
                    self.advance(op);
                }
                OP_ACTOR_BLINK => {
                    self.cues.push(EventCue::ActorFlag {
                        target: ActorLookup(self.eventgetcode2(ACTOR_BLINK_TARGET_OFS)),
                        flag: EventActorFlag::BlinkHeld,
                        set: self.byte_at(ACTOR_BLINK_VALUE_OFS) == 0,
                    });
                    self.advance(op);
                }
                OP_ACTOR_TALK_STOP => {
                    self.cues.push(EventCue::ActorFlag {
                        target: ActorLookup(self.eventgetcode2(ACTOR_TALK_STOP_TARGET_OFS)),
                        flag: EventActorFlag::TalkStopped,
                        set: true,
                    });
                    self.advance(op);
                }
                // 0xA9 zeros the local time, then jumps the date to Vana day
                // 7 * work[1] at 00:30 (research/XiEvents/OpCodes/0x00A9.md
                // Helper2, SetMinute).
                OP_SET_CLOCK_DATE => {
                    let day = self.getworkofs(SET_CLOCK_DATE_DAY_OFS, 0);
                    self.cues.push(EventCue::ClockHold {
                        stop: true,
                        hour: Some(SET_CLOCK_DATE_HOUR),
                        minute: SET_CLOCK_DATE_MINUTE,
                        day_from_epoch: Some(day.saturating_mul(7).max(0) as u32),
                    });
                    self.advance(op);
                }
                // 0xC9 releases the hold 0x77/0xA9 set
                // (research/XiEvents/OpCodes/0x00C9.md).
                OP_ENABLE_TIMER => {
                    self.cues.push(EventCue::ClockHold {
                        stop: false,
                        hour: None,
                        minute: 0,
                        day_from_epoch: None,
                    });
                    self.advance(op);
                }
                // 0x5C MUSIC: the low band (0x00-0x07) sets BGM slot `sub`'s
                // song to the +2 work selector and starts it at full volume;
                // the 0x80-0x87 band does the same for slot `sub & 7` at the
                // +4 start volume; 0xA0/0xA1 ease the playing track to the +2
                // volume over the +4 frames, the 0x5D shape
                // (research/XiEvents/OpCodes/0x005C.md).
                OP_MUSIC => {
                    let sub = self.byte_at(1);
                    match sub {
                        0x00..=0x07 => {
                            let track = self.getworkofs(MUSIC_SONG_TRACK_OFS, 0) as u16;
                            self.start_music_load(sub, track);
                            self.cues.push(EventCue::MusicSong {
                                slot: sub,
                                track,
                                volume: MUSIC_VOLUME_MAX,
                            });
                            self.exec_pointer += 4;
                        }
                        0x80..=0x87 => {
                            let track = self.getworkofs(MUSIC_SONG_TRACK_OFS, 0) as u16;
                            self.start_music_load(sub & MUSIC_SONG_SLOT_MASK, track);
                            self.cues.push(EventCue::MusicSong {
                                slot: sub & MUSIC_SONG_SLOT_MASK,
                                track,
                                volume: self.getworkofs(MUSIC_SONG_VOLUME_OFS, 0).clamp(0, 255)
                                    as u8,
                            });
                            self.exec_pointer += 6;
                        }
                        0xA0 | 0xA1 => {
                            self.cues.push(EventCue::MusicVolume {
                                volume: music_level(self.getworkofs(MUSIC_SONG_TRACK_OFS, 0)),
                                fade_frames: self.getworkofs(MUSIC_SONG_VOLUME_OFS, 0) as u16,
                            });
                            self.exec_pointer += 6;
                        }
                        // 0xB0 and 0xB1 read and restart the player's stream without
                        // a yield (docs/charts/audio-event-and-zone-in-music.md).
                        MUSIC_SUB_QUERY_PLAYING => {
                            let answer = self
                                .event_signals
                                .lock()
                                .unwrap()
                                .music
                                .as_ref()
                                .and_then(crate::MusicReadout::state)
                                .map_or(MUSIC_QUERY_NO_PLAYER, |state| i32::from(state.playing));
                            self.setworkofs(MUSIC_QUERY_RESULT_OFS, answer, 0);
                            self.exec_pointer += 4;
                        }
                        MUSIC_SUB_RESTART => {
                            self.cues.push(EventCue::MusicRestart);
                            self.exec_pointer += 2;
                        }
                        _ => return StepResult::Unimplemented(op),
                    }
                }
                OP_MUSICVOLUME => {
                    self.cues.push(EventCue::MusicVolume {
                        volume: music_level(self.getworkofs(MUSICVOLUME_LEVEL_OFS, 0)),
                        fade_frames: self.getworkofs(MUSICVOLUME_FADE_OFS, 0) as u16,
                    });
                    self.advance(op);
                }
                // 0x69 picks gain 1.0 (case byte 0) or 0.0 and has no ramp; 0x6A
                // reads a level in thousandths and a frame time, and has no
                // special-chat bit
                // (docs/reference-citation-events-scene-cue-contracts.json).
                OP_SET_SOUND_VOLUME => {
                    let permille = if self.byte_at(SET_SOUND_VOLUME_CASE_OFS) == 0 {
                        SOUND_GAIN_UNITY_PERMILLE
                    } else {
                        0
                    };
                    self.cues.push(EventCue::SoundVolume {
                        mask: self.getworkofs(SET_SOUND_VOLUME_MASK_OFS, 0) as u8,
                        permille,
                        fade_frames: 0,
                    });
                    self.advance(op);
                }
                OP_CHANGE_SOUND_VOLUME => {
                    self.cues.push(EventCue::SoundVolume {
                        mask: self.getworkofs(CHANGE_SOUND_VOLUME_MASK_OFS, 0) as u8
                            & !SOUND_TYPE_SPECIAL_CHAT,
                        permille: self
                            .getworkofs(CHANGE_SOUND_VOLUME_LEVEL_OFS, 0)
                            .clamp(0, i32::from(u16::MAX)) as u16,
                        fade_frames: self
                            .getworkofs(CHANGE_SOUND_VOLUME_FRAMES_OFS, 0)
                            .clamp(0, i32::from(u16::MAX))
                            as u16,
                    });
                    self.advance(op);
                }
                // Status writes: retail-2026-09 RVAs 0xB6950, 0xB6A00, 0xB69B0.
                // Native actor render-bit gating is not represented by VM state.
                OP_DOOR_OPEN => {
                    self.emit_status_event_cue(STATUS_EVENT_DOOR_OPEN);
                    self.advance(op);
                }
                OP_DOOR_CLOSE => {
                    self.emit_status_event_cue(STATUS_EVENT_DOOR_CLOSE);
                    self.advance(op);
                }
                OP_STATUS_EVENT => {
                    let status = self
                        .getworkofs(STATUS_EVENT_VALUE_OFS, 0)
                        .wrapping_add(STATUS_EVENT_MOTION_BASE as i32)
                        as u8;
                    self.emit_status_event_cue(status);
                    self.advance(op);
                }
                OP_DOOR_OPEN2 => {
                    self.emit_status_event_cue(STATUS_EVENT_DOOR_OPEN2);
                    self.advance(op);
                }
                OP_DOOR_CLOSE2 => {
                    self.emit_status_event_cue(STATUS_EVENT_DOOR_CLOSE2);
                    self.advance(op);
                }
                // The Flags1 half of 0x90 has no tier-named meaning, so the cue
                // carries only the hide write (research/XiEvents/OpCodes/0x0090.md).
                OP_EVENT_HIDE_ALWAYS => {
                    self.cues.push(EventCue::ActorHide {
                        target: ActorLookup::EVENT_ENTITY,
                        hide: true,
                    });
                    self.advance(op);
                }
                // No actor belongs to this routine in the reference. The event entity
                // stands in, because the cue names two.
                OP_SUB60 if self.byte_at(1) == SUB60_ZONE_ROUTINE => {
                    let key = self.fourcc_at(2);
                    self.pending_action_starts.push((ActorLookup::ZONE, key));
                    self.cues.push(EventCue::ZoneScheduler {
                        key,
                        actor1: ActorLookup::EVENT_ENTITY,
                        actor2: ActorLookup::EVENT_ENTITY,
                    });
                    self.advance(op);
                }
                OP_STRINGOPS if self.byte_at(1) == STRING_COMPARE => {
                    self.exec_pointer = if self.string_compare_passes() {
                        self.exec_pointer + STRING_COMPARE_SIZE
                    } else {
                        usize::from(self.eventgetcode(STRING_COMPARE_JUMP_OFS))
                    };
                }
                // 0x7E CHOCOBO: puts an actor on or off a mount mid-cutscene
                // (docs/reference-citation-events-vm3-contracts.json). Its width
                // is its case byte's. The reference sets the yield flag when
                // the target resolves, so a valid case ends that pass.
                OP_CHOCOBO => {
                    let Some(width) = self
                        .event_data
                        .get(self.exec_pointer + 1)
                        .and_then(|&sub| crate::opcode_meta::sub_size(op, sub))
                    else {
                        return StepResult::Unimplemented(op);
                    };
                    let target = ActorLookup(self.eventgetcode2(CHOCOBO_TARGET_OFS));
                    if self.byte_at(CHOCOBO_CASE_OFS) == CHOCOBO_CASE_MOUNT_WAIT {
                        let actor = self.resolve_member_lookup(target);
                        if self.actor_resolved(actor) {
                            if self.mount_wait_holds(actor) {
                                return StepResult::Waiting;
                            }
                            return self.advance_and_yield(width as usize);
                        }
                    } else if self.actor_resolved(target) {
                        self.emit_mount_cue(target);
                        return self.advance_and_yield(width as usize);
                    }
                    self.exec_pointer += width as usize;
                }
                OP_LANGUAGE_CODE => {
                    self.setworkofs(1, LANGUAGE_CODE_ENGLISH, 0);
                    self.advance(op);
                }
                OP_CLIENT_WORD => {
                    let sub = self.byte_at(1);
                    if sub == CLIENT_WORD_CONSTANT {
                        self.setworkofs(CLIENT_WORD_DEST_OFS, 1, 0);
                    } else if CLIENT_WORD_SETTINGS.contains(&sub) {
                        self.setworkofs(CLIENT_WORD_DEST_OFS, 0, 0);
                    }
                    self.advance(op);
                }
                crate::opcode_meta::OP_CHOCOBO_RACE_DATA => {
                    if !self.step_chocobo_race_data() {
                        return StepResult::Unimplemented(op);
                    }
                }
                // Holds in place while the named actor's model loads. A resident model
                // costs no update (see `model_load`).
                OP_LOADWAIT => {
                    let actor = ActorLookup(self.eventgetcode2(LOADWAIT_ACTOR_OFS));
                    if self.actor_model_loading(actor) {
                        self.update_yielded = true;
                        return StepResult::Waiting;
                    }
                    self.exec_pointer += LOADWAIT_SIZE;
                }
                // 0x76 yields while the named entity turns, which the host reports through the
                // turn hold. It takes the advance at once for an entity that does not resolve
                // (docs/reference-citation-events-vm-contracts.json).
                OP_TURNCHECK => {
                    let actor = ActorLookup(self.eventgetcode2(TURNCHECK_ACTOR_OFS));
                    if self.turn_wait_holds(actor) {
                        return StepResult::Waiting;
                    }
                    self.exec_pointer += LOADWAIT_SIZE;
                }
                OP_TRANSPAR => {
                    self.cues.push(EventCue::Transpar {
                        actor: ActorLookup(self.eventgetcode2(TRANSPAR_ACTOR_OFS)),
                        end_alpha: self.getworkofs(TRANSPAR_ALPHA_OFS, 0),
                        duration_frames: self.getworkofs(TRANSPAR_FRAMES_OFS, 0).max(1),
                    });
                    self.exec_pointer += TRANSPAR_SIZE;
                }
                OP_MAPLOAD | OP_MAPLOAD_KEEP => return self.map_load_pass(op),
                // 0x9A always yields: in place until the music load runs out,
                // then past itself (docs/reference-citation-events-vm3-contracts.json).
                OP_MUSICREADWAIT if self.event_signals.lock().unwrap().music_load_units > 0.0 => {
                    self.update_yielded = true;
                    return StepResult::Waiting;
                }
                // 0x58 steps past itself and yields
                // (docs/reference-citation-events-vm2-contracts.json).
                OP_MUSICREADWAIT | OP_YIELD => return self.advance_and_yield(YIELD_SIZE),
                // 0x98 yields while the zone is reading ext data; an event
                // never starts before the zone is resident, so only the
                // advance path is reachable (research/XiEvents/OpCodes/0x0098.md).
                OP_ZONE_READ_YIELD => self.exec_pointer += OPCODE_META[op as usize].size as usize,
                // 0x9B yields while the event entity is playing any animation
                // (research/XiEvents/OpCodes/0x009B.md): the same hold the
                // loader waits arm, read for the event entity against every
                // key, retail's AnimationPlay being a per-entity flag, not a
                // routine slot.
                // Partial contract: docs/reference-citation-events-vm2-contracts.json.
                OP_ANIM_YIELD => {
                    if self.entity_animation_running() {
                        self.parked_on_action_hold = true;
                        return StepResult::Waiting;
                    }
                    self.parked_on_action_hold = false;
                    self.exec_pointer += OPCODE_META[op as usize].size as usize;
                }
                // 0x26 sets RetFlag and never advances: a deprecated yield that
                // spins in place until the event ends by another route
                // (research/XiEvents/OpCodes/0x0026.md).
                OP_YIELD_FOREVER => return StepResult::Waiting,
                OP_BITTEST => self.op_bit_test(op),
                // 0x44 tests whether the entity the work operand names is in
                // the pool and branches on it: an if without an else body, the
                // else-target skipping the true side
                // (research/XiEvents/OpCodes/0x0044.md).
                OP_ENTITY_VALID => {
                    let id = self.getworkofs(ENTITY_VALID_ID_OFS, 0) as u32;
                    if self.entity_in_pool(id) {
                        self.exec_pointer += OPCODE_META[op as usize].size as usize;
                    } else {
                        self.exec_pointer = self.eventgetcode(ENTITY_VALID_TARGET_OFS) as usize;
                    }
                }
                // 0x007F is 0x25 QUERYWAIT with one difference: a cancelled
                // menu stores 255 and runs on rather than ending the event
                // (research/XiEvents/OpCodes/0x007F.md).
                OP_QUERYWAIT2 => {
                    if !self.selection_made {
                        if let Some(choice) = self.pending_choice.clone() {
                            return StepResult::AwaitChoice(choice);
                        }
                        return self.querywait_without_menu();
                    }
                    self.selection_made = false;
                    self.pending_choice = None;
                    if self.work_zone.lock().unwrap()[0] == CHOICE_CANCELLED {
                        self.work_zone.lock().unwrap()[0] = CHOICE_CANCELLED_QUERYWAIT2;
                    }
                    return self.advance_and_yield(QUERYWAIT_SIZE);
                }
                // The sub-byte-dispatched families. Their width is the case's,
                // not the table's widest, so an undocumented sub stops the VM
                // rather than falling back and landing mid-instruction.
                OP_LOOKSET | OP_LOADROOM | OP_ITEMINFO | OP_ENTITYSPEED | OP_MOVE | OP_WINDOW
                | OP_MENU | OP_RENDERFLAG | OP_REQRESET | OP_STRINGOPS | OP_NAMESET
                | OP_SUBSCHED | OP_STATUSSET | OP_B7 => {
                    let Some(&sub) = self.event_data.get(self.exec_pointer + 1) else {
                        return StepResult::Unimplemented(op);
                    };
                    // The player-input polls have no width this VM may take —
                    // see [`crate::opcode_meta::is_input_wait`] — except the
                    // text-input polls, which the host answers.
                    let text_poll = op == OP_MENU
                        && matches!(
                            sub,
                            TEXT_INPUT_POLL
                                | TEXT_INPUT_POLL_ALT
                                | TEXT_STRING_SEND
                                | TEXT_STRING_WAIT
                                | TEXT_STRING_READ
                                | LIST_WINDOW_POLL
                        );
                    if crate::opcode_meta::is_input_wait(op, sub) && !text_poll {
                        return StepResult::Unimplemented(op);
                    }
                    let Some(width) = crate::opcode_meta::sub_size(op, sub) else {
                        return StepResult::Unimplemented(op);
                    };
                    match (op, sub) {
                        // 0xB6 case 0: the work operand at +2 becomes the event
                        // entity's NPC model id.
                        (OP_LOOKSET, 0x00) => {
                            self.cues.push(EventCue::ActorModel {
                                actor: ActorLookup::EVENT_ENTITY,
                                model: self.getworkofs(2, 0) as u16,
                            });
                            self.request_look_model();
                        }
                        (OP_LOOKSET, LOOKSET_ACTOR_INITIALIZED_MODEL) => {
                            self.cues.push(EventCue::ActorInitializedModel {
                                actor: ActorLookup::EVENT_ENTITY,
                                model: self.getworkofs(2, 0) as u16,
                            });
                            self.request_look_model();
                        }
                        // The model changes in place, with no model update request.
                        (OP_LOOKSET, LOOKSET_FURNISHING) => {
                            self.cues.push(EventCue::ActorFurnishing {
                                actor: ActorLookup::EVENT_ENTITY,
                                model: self.getworkofs(2, 0) as u16,
                            });
                        }
                        (OP_LOOKSET, sub @ (LOOKSET_TARGET_ACCEPT | LOOKSET_TARGET_REFUSE)) => {
                            self.cues.push(EventCue::ActorFlag {
                                target: ActorLookup(self.eventgetcode2(2)),
                                flag: EventActorFlag::TargetRefused,
                                set: sub == LOOKSET_TARGET_REFUSE,
                            })
                        }
                        // One word of the look the event entity has. Each case asks for
                        // the same model update as case 0.
                        (OP_LOOKSET, LOOKSET_WORD_FIRST..=LOOKSET_WORD_LAST) => {
                            self.cues.push(EventCue::ActorLookWord {
                                actor: ActorLookup::EVENT_ENTITY,
                                case: sub,
                                value: self.getworkofs(2, 0) as u16,
                            });
                            self.request_look_model();
                        }
                        // Race, face word and the look words, one work operand
                        // each from +2. Case 0x0B carries no ranged word.
                        (OP_LOOKSET, LOOKSET_ACTOR_LOOK | LOOKSET_PLAYER_LOOK) => {
                            let (actor, words) = if sub == LOOKSET_PLAYER_LOOK {
                                (ActorLookup::LOCAL_PLAYER, 8)
                            } else {
                                (ActorLookup::EVENT_ENTITY, 7)
                            };
                            let mut equipment = [0u16; 8];
                            for (slot, word) in equipment.iter_mut().take(words).enumerate() {
                                *word = self.getworkofs(6 + 2 * slot, 0) as u16;
                            }
                            self.cues.push(EventCue::ActorLook {
                                actor,
                                race: self.getworkofs(2, 0) as u8,
                                face: self.getworkofs(4, 0) as u8,
                                equipment,
                            });
                        }
                        // A chocobo look from the work operands at +4 to +12: the
                        // colour, then body, head, feet and hands. Case 0x0E takes legs
                        // from +14, and case 0x0D leaves them 0. The face word and the
                        // weapon words are 0. The operand at +2 is no
                        // look word
                        // (docs/chocobo-stall-lookset-words-implement-084c-w73-20261224.json).
                        // The two observed looks fix race and body. The order of
                        // head, feet and hands is from a static read of the
                        // reference handler alone; the record names the build.
                        (
                            OP_LOOKSET,
                            LOOKSET_ACTOR_CHOCOBO_LOOK | LOOKSET_ACTOR_CHOCOBO_LOOK_LEGS,
                        ) => {
                            let mut equipment = [0u16; 8];
                            equipment[0] = self.getworkofs(8, 0) as u16;
                            equipment[1] = self.getworkofs(6, 0) as u16;
                            equipment[2] = self.getworkofs(12, 0) as u16;
                            if sub == LOOKSET_ACTOR_CHOCOBO_LOOK_LEGS {
                                equipment[3] = self.getworkofs(14, 0) as u16;
                            }
                            equipment[4] = self.getworkofs(10, 0) as u16;
                            self.cues.push(EventCue::ActorLook {
                                actor: ActorLookup::EVENT_ENTITY,
                                race: CHOCOBO_RACE.wrapping_add(self.getworkofs(4, 0)) as u8,
                                face: 0,
                                equipment,
                            });
                        }
                        (OP_LOOKSET, LOOKSET_ACTOR_SCALE | LOOKSET_PLAYER_SCALE) => {
                            self.cues.push(EventCue::ActorScale {
                                actor: if sub == LOOKSET_PLAYER_SCALE {
                                    ActorLookup::LOCAL_PLAYER
                                } else {
                                    ActorLookup::EVENT_ENTITY
                                },
                                percent: self.getworkofs(2, 0) as u16,
                            });
                        }
                        // The entity's pose follows this status while the event runs: 1 is
                        // the battle idle, 0 the standing idle. Case 0 writes the server
                        // status, which shows only after the event, so it cues nothing.
                        (OP_STATUSSET, STATUSSET_EVENT_STATUS) => {
                            self.emit_status_event_cue(self.getworkofs(2, 0) as u8);
                        }
                        (OP_STATUSSET, 2..=4) => self.update_actor_retention(sub),
                        (OP_SUBSCHED, SUBSCHED_WAIT_TIMER) if self.routine_timer_holds() => {
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                        // 0xC1 one byte later, without its frame yield.
                        (OP_SUBSCHED, SUBSCHED_KILL_LAST_ACTION) => {
                            let actor =
                                ActorLookup(self.eventgetcode2(KILL_LAST_ACTION_ACTOR_OFS + 1));
                            if self.actor_resolved(actor) {
                                self.cues
                                    .push(EventCue::ActorStopAction { actor, key: None });
                            }
                        }
                        (OP_MENU, LIST_WINDOW_OPEN) => {
                            {
                                let mut signals = self.event_signals.lock().unwrap();
                                signals.list_window = true;
                                signals.list_pick = ListSelection::default();
                            }
                            self.exec_pointer += width as usize;
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                        // Holds until the window closes, then writes the
                        // picked slot, group id and attribute word to the
                        // three destinations; a cancel writes zeros.
                        (OP_MENU, LIST_WINDOW_POLL) => {
                            let pick = {
                                let mut signals = self.event_signals.lock().unwrap();
                                (!signals.list_window)
                                    .then(|| std::mem::take(&mut signals.list_pick))
                            };
                            let Some(pick) = pick else {
                                self.update_yielded = true;
                                return StepResult::Waiting;
                            };
                            let [slot_ofs, group_ofs, attributes_ofs] = LIST_WINDOW_RESULT_OFS;
                            self.setworkofs(slot_ofs, i32::from(pick.slot), 0);
                            self.setworkofs(group_ofs, pick.group_id as i32, 0);
                            self.setworkofs(attributes_ofs, pick.attributes as i32, 0);
                            self.exec_pointer += width as usize;
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                        // Every case ends the update. Case 0x53 stays until
                        // the host reports the end of the roll.
                        (OP_MENU, TEXT_ROLL_OPEN..=TEXT_ROLL_COLOUR) => {
                            if self.step_text_roll(sub) {
                                self.exec_pointer += width as usize;
                            }
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                        (OP_MENU, MAZE_VIEW_OPEN) => self.open_maze_view(),
                        (OP_MENU, MAZE_VIEW_CLOSE) => {
                            self.event_signals.lock().unwrap().maze_view = None;
                        }
                        // 0x71 numeric open: type is the work operand + 1.
                        (OP_MENU, TEXT_INPUT_OPEN | TEXT_INPUT_OPEN_LIMITED) => {
                            let window = self.getworkofs(TEXT_INPUT_WORK_OFS, 0).wrapping_add(1);
                            let max_len = if sub == TEXT_INPUT_OPEN {
                                TEXT_INPUT_FIXED_LIMIT
                            } else {
                                self.getworkofs(TEXT_INPUT_LIMIT_OFS, 0)
                            };
                            {
                                let mut signals = self.event_signals.lock().unwrap();
                                signals.text_input = Some(EventTextInput {
                                    kind: EventTextInputKind::Number,
                                    window,
                                    max_len,
                                });
                                signals.text_input_pending = true;
                                signals.text_server_wait = true;
                            }
                            self.exec_pointer += width as usize;
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                        // 0x71 string open: case 0x00 passes type -1 (stored as
                        // 0) and limit 16; cases 0x30/0x32 pass work +3 and
                        // limit 16 or the +4 operand.
                        (
                            OP_MENU,
                            TEXT_STRING_OPEN
                            | TEXT_STRING_OPEN_TYPED
                            | TEXT_STRING_OPEN_TYPED_LIMITED,
                        ) => {
                            let max_len = if sub == TEXT_STRING_OPEN_TYPED_LIMITED {
                                self.getworkofs(TEXT_INPUT_LIMIT_OFS, 0)
                            } else {
                                TEXT_INPUT_LEN as i32
                            };
                            let window = if sub == TEXT_STRING_OPEN {
                                0
                            } else {
                                self.getworkofs(TEXT_INPUT_WORK_OFS, 0).wrapping_add(3)
                            };
                            {
                                let mut signals = self.event_signals.lock().unwrap();
                                signals.text_input = Some(EventTextInput {
                                    kind: EventTextInputKind::Text,
                                    window,
                                    max_len,
                                });
                                signals.text_input_pending = true;
                                signals.text_server_wait = true;
                            }
                            self.exec_pointer += width as usize;
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                        // Case 0x01 sends the typed reply as c2s 0x060 once the
                        // player answers, then yields.
                        (OP_MENU, TEXT_STRING_SEND) => {
                            let signals = self.event_signals.lock().unwrap();
                            if signals.text_input_pending {
                                drop(signals);
                                self.update_yielded = true;
                                return StepResult::Waiting;
                            }
                            let reply = signals.text_reply;
                            drop(signals);
                            self.scene_actions
                                .push(scene::SceneAction::TextReply(reply));
                            self.exec_pointer += width as usize;
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                        // Case 0x02 holds until s2c 0x052 case 3 clears the
                        // server wait, then advances and yields.
                        (OP_MENU, TEXT_STRING_WAIT) => {
                            let waiting = self.event_signals.lock().unwrap().text_server_wait;
                            if !waiting {
                                self.exec_pointer += width as usize;
                            }
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                        // Case 0x03 checks the reply against the client's
                        // vulgar-name dictionaries and stores 1 when flagged.
                        // This VM loads no dictionary, so the name reads valid.
                        (OP_MENU, TEXT_STRING_NAME_CHECK) => {
                            self.setworkofs(TEXT_INPUT_WORK_OFS, 0, 0);
                            self.exec_pointer += width as usize;
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                        // Case 0x31 holds for the answer, then copies the reply
                        // into the work string the +2 operand selects.
                        (OP_MENU, TEXT_STRING_READ) => {
                            let signals = self.event_signals.lock().unwrap();
                            if signals.text_input_pending {
                                drop(signals);
                                self.update_yielded = true;
                                return StepResult::Waiting;
                            }
                            let reply = signals.text_reply;
                            drop(signals);
                            self.setworkstr(TEXT_INPUT_WORK_OFS, reply);
                            self.exec_pointer += width as usize;
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                        // Without an open window the poll reads the buffer at
                        // once, as the reference does.
                        (OP_MENU, TEXT_INPUT_POLL | TEXT_INPUT_POLL_ALT) => {
                            let signals = self.event_signals.lock().unwrap();
                            if signals.text_input.is_some() {
                                return StepResult::Waiting;
                            }
                            let value = leading_int(&signals.text_reply);
                            drop(signals);
                            self.setworkofs(TEXT_INPUT_WORK_OFS, value, 0);
                        }
                        // 0xB4 cases 0 and 0x13: the inline 16-byte string at
                        // +4 becomes the work string the +2 operand selects,
                        // with byte 15 forced to NUL. Case 0x13 also turns each
                        // '@' into a space, so a literal can carry a two-word
                        // name (Bead kuluu-next-yxn4.13 notes).
                        (OP_WINDOW, 0x00 | 0x13) => {
                            let mut name = [0u8; 16];
                            let start = (self.exec_pointer + 4).min(self.event_data.len());
                            let end = (start + 16).min(self.event_data.len());
                            name[..end - start].copy_from_slice(&self.event_data[start..end]);
                            name[15] = 0;
                            if sub == 0x13 {
                                for b in &mut name[..15] {
                                    if *b == b'@' {
                                        *b = b' ';
                                    }
                                }
                            }
                            self.setworkstr(2, name);
                        }
                        // [`OP_WINDOW`] case 1: the pending-string table entry
                        // the +4 work operand selects becomes that work string,
                        // with byte 15 forced to NUL; an out-of-range index
                        // reads slot 0 (docs/reference-citation-events-vm2-contracts.json).
                        // The reference reads table 0x10489468, not the event
                        // string table 0x10489eb8
                        // (docs/packet-audit-pending-str-tables-implement-5f9d-w58-20261228.json).
                        (OP_WINDOW, 0x01) => {
                            let idx = self.getworkofs(4, 0);
                            let idx = if (0..4).contains(&idx) {
                                idx as usize
                            } else {
                                0
                            };
                            let mut name = self.pending_strings()[idx];
                            name[15] = 0;
                            self.setworkstr(2, name);
                        }
                        // The countdown cases advance, then end the update. A
                        // script polls the clock in a loop with no other wait.
                        (OP_WINDOW, CASTING_TIME_READ | TIMER_OPEN | TIMER_CLOSE | TIMER_READ) => {
                            self.step_countdown_window(sub, std::time::Instant::now());
                            self.exec_pointer += width as usize;
                            self.update_yielded = true;
                            return StepResult::Waiting;
                        }
                        // Case 0x14 moves the open map window's view
                        // (docs/event-picture-view-implement-b978-w36-20261223.json).
                        (OP_WINDOW, MAP_VIEW) => {
                            self.cues.push(EventCue::MapView {
                                x_milli: self.getworkofs(MAP_VIEW_X_OFS, 0),
                                y_milli: self.getworkofs(MAP_VIEW_Y_OFS, 0),
                                zoom_milli: self.getworkofs(MAP_VIEW_ZOOM_OFS, 0),
                                rate_milli: self.getworkofs(MAP_VIEW_RATE_OFS, 0),
                                curve: self.getworkofs(MAP_VIEW_CURVE_OFS, 0) as u8,
                            });
                        }
                        (OP_WINDOW, QUERY_CONFIRM) => {
                            let mode = match self.event_data.get(self.exec_pointer + 2) {
                                Some(0) => Some(QueryConfirm::Once),
                                Some(1) => Some(QueryConfirm::Off),
                                Some(2) => Some(QueryConfirm::Held),
                                _ => None,
                            };
                            self.cues.extend(mode.map(EventCue::QueryConfirm));
                        }
                        (OP_RENDERFLAG, WEATHER_FACTOR_HOLD) => {
                            self.cues.push(EventCue::WeatherFactorHold { hold: true })
                        }
                        (OP_RENDERFLAG, WEATHER_FACTOR_RELEASE) => {
                            self.cues.push(EventCue::WeatherFactorHold { hold: false })
                        }
                        (OP_RENDERFLAG, ACTOR_MODELS_RELEASE) => {
                            self.cues.push(EventCue::ActorModelsReleased)
                        }
                        (OP_RENDERFLAG, sub @ LIGHT_AREA_HOLD..=LIGHT_AREA_FREE_NAMED) => {
                            let actor = match sub {
                                LIGHT_AREA_HOLD | LIGHT_AREA_FREE => ActorLookup::EVENT_ENTITY,
                                _ => ActorLookup(self.eventgetcode2(LIGHT_AREA_ACTOR_OFS)),
                            };
                            let held = matches!(sub, LIGHT_AREA_HOLD | LIGHT_AREA_HOLD_NAMED);
                            self.cues.push(EventCue::ActorEventField {
                                actor,
                                change: ActorFieldChange::LightAreaHeld(held),
                            });
                        }
                        (OP_RENDERFLAG, sub @ (IDLE_STEPS_CLEAR | IDLE_STEPS_SET)) => {
                            self.cues.push(EventCue::ActorFlag {
                                target: ActorLookup::EVENT_ENTITY,
                                flag: EventActorFlag::IdleSteps,
                                set: sub == IDLE_STEPS_SET,
                            })
                        }
                        (OP_WINDOW, AUTO_CONFIRM) => {
                            match self.event_data.get(self.exec_pointer + 2) {
                                Some(0) => self.cues.push(EventCue::AutoConfirm { on: true }),
                                Some(1) => self.cues.push(EventCue::AutoConfirm { on: false }),
                                _ => {}
                            }
                        }
                        (OP_WINDOW, TARGET_GAUGE_OPEN) => {
                            let percent = self.getworkofs(4, 0) as i16;
                            if TARGET_GAUGE_PERCENT.contains(&percent) {
                                let mut name = self.getworkstr(2);
                                name[15] = 0;
                                self.cues.push(EventCue::TargetGauge {
                                    gauge: Some((name, percent as u8)),
                                });
                            }
                        }
                        (OP_WINDOW, TARGET_GAUGE_CLOSE) => {
                            self.cues.push(EventCue::TargetGauge { gauge: None });
                        }
                        (OP_WINDOW, EVENT_STRING_WRITE) => {
                            let slot = usize::try_from(self.getworkofs(4, 0))
                                .ok()
                                .filter(|&n| n < EVENT_STRING_SLOTS)
                                .unwrap_or(0);
                            let mut text = self.getworkstr(2);
                            text[15] = 0;
                            // Case 4 writes both reference tables
                            // (docs/packet-audit-pending-str-tables-implement-5f9d-w58-20261228.json).
                            self.event_strings_mut(|slots| slots[slot] = text);
                            self.pending_strings_mut(|slots| slots[slot] = text);
                        }
                        (
                            OP_WINDOW,
                            chocobet::TOTEBOARD_OPEN
                            | chocobet::TOTEBOARD_CLOSE
                            | chocobet::RACECARD_OPEN
                            | chocobet::RACECARD_CLOSE,
                        ) => self.step_chocobet_window(sub),
                        // A table index outside the 64 registers nothing;
                        // the reference's result there is not observed.
                        (OP_STRINGOPS, STRING_TABLE_REGISTER | STRING_TABLE_REGISTER_BOUNDED) => {
                            let offset = usize::from(self.eventgetcode(2));
                            let mut table = self.getworkofs(4, 0);
                            if sub == STRING_TABLE_REGISTER_BOUNDED {
                                let bound = self.getworkofs(6, 0);
                                if bound != 0 && table >= bound {
                                    table = 0;
                                }
                            }
                            let table = usize::try_from(table).ok();
                            if let Some(table) = table.filter(|&t| t < STRING_TABLE_COUNT) {
                                let registered = RegisteredTable {
                                    data: self.event_data.get(offset..).unwrap_or(&[]).into(),
                                    references: self.references.as_slice().into(),
                                };
                                self.event_signals.lock().unwrap().string_tables[table] =
                                    Some(registered);
                            }
                        }
                        (OP_STRINGOPS, TABLE_OPERAND_READ | TABLE_OPERAND_READ_BOUNDED) => {
                            self.table_operand_read(sub == TABLE_OPERAND_READ_BOUNDED);
                        }
                        (OP_STRINGOPS, STRING_TABLE_READ) => {
                            let table = self.getworkofs(2, 0);
                            let entry = self.getworkofs(6, 0);
                            if let Some(mut text) = self.string_table_entry(table, entry) {
                                text[15] = 0;
                                self.setworkstr(4, text);
                            }
                        }
                        // 0xB7 case 1: the display name of the actor at +4
                        // becomes the work string the +2 operand selects. An
                        // actor without a known name leaves the string unwritten
                        // (docs/event-actor-name-colour-paired-implement-b978-w24-20261222.json,
                        // docs/event-vm-opcode-paired-implement-c399-w19-20261223.json).
                        (OP_B7, ACTOR_NAME_READ) => {
                            let target = ActorLookup(self.eventgetcode2(ACTOR_NAME_TARGET_OFS));
                            if let Some(name) = self.actor_name_string(target) {
                                self.setworkstr(ACTOR_NAME_WORK_OFS, name);
                            }
                        }
                        // 0xB5 case 0: the event entity's display name becomes
                        // the work string the +2 operand selects
                        // (research/XiEvents/OpCodes/0x00B5.md).
                        (OP_NAMESET, 0x00) => {
                            self.cues.push(EventCue::EntityName {
                                actor: ActorLookup::EVENT_ENTITY,
                                name: self.getworkstr(2),
                            });
                        }
                        // 0x1F case 0: walk the event entity to its goal at the
                        // 0x32 speed; case 1 holds while that move still has
                        // frames left (research/XiEvents/OpCodes/0x001F.md).
                        (OP_MOVE, 0x00) => {
                            let goal = self.position_operands(MOVE_GOAL_X_OFS, false);
                            self.pending_move_starts
                                .push(self.resolve_hold_actor(ActorLookup::EVENT_ENTITY));
                            self.cues.push(EventCue::ActorMove {
                                actor: ActorLookup::EVENT_ENTITY,
                                goal,
                                speed: self.movement_speed(),
                                spatial: false,
                            });
                        }
                        (
                            OP_ENTITYSPEED,
                            TURN_RATE_OWN | TURN_RATE_NAMED | HEAD_LOOK_RATE_OWN
                            | HEAD_LOOK_RATE_NAMED,
                        ) => {
                            let (target, value_ofs) = match sub {
                                TURN_RATE_NAMED | HEAD_LOOK_RATE_NAMED => (
                                    ActorLookup(self.eventgetcode2(ACTOR_SPEED_TARGET_OFS)),
                                    ACTOR_SPEED_VALUE_OFS,
                                ),
                                _ => (ActorLookup::EVENT_ENTITY, OWN_RATE_VALUE_OFS),
                            };
                            let percent = self.getworkofs(value_ofs, 0);
                            let flag = match sub {
                                TURN_RATE_OWN | TURN_RATE_NAMED => {
                                    EventActorFlag::TurnRate { percent }
                                }
                                _ => EventActorFlag::HeadLookRate { percent },
                            };
                            self.cues.push(EventCue::ActorFlag {
                                target,
                                flag,
                                set: true,
                            });
                        }
                        // 0x59 case 4 sets the event speed of the actor at +2, in the units
                        // 0x32 uses. Amaura's cs 955 walk request runs it on the event entity
                        // before her walk; no 0x32 runs on that path.
                        (OP_ENTITYSPEED, 0x04) => {
                            let target = ActorLookup(self.eventgetcode2(ACTOR_SPEED_TARGET_OFS));
                            let speed = self.getworkofs(ACTOR_SPEED_VALUE_OFS, 0);
                            self.set_actor_movement_speed(target, speed);
                        }
                        // 0x59 case 5: the +6 flag byte sets or clears the floor-snap hold
                        // of the actor at +2, the bit 0x33 writes on the event entity
                        // (docs/event-woh-gates-floor-hold-observations-20261221.json).
                        (OP_ENTITYSPEED, 0x05) => {
                            let target = ActorLookup(self.eventgetcode2(SNAP_HOLD_TARGET_OFS));
                            let set = self.byte_at(SNAP_HOLD_VALUE_OFS) & 1 != 0;
                            self.set_floor_snap_hold(target, set);
                            self.cues.push(EventCue::ActorFlag {
                                target,
                                flag: EventActorFlag::FloorSnapHold,
                                set,
                            });
                        }
                        (OP_MOVE, 0x01) => {
                            if self.move_running(ActorLookup::EVENT_ENTITY) {
                                self.parked_on_move_hold = true;
                                return StepResult::Waiting;
                            }
                            self.parked_on_move_hold = false;
                        }
                        // 0x75 case 0: the work operand at +2 names the
                        // sub-area interior to open. Case 1 waits for it;
                        // this VM does not model the load, so it passes.
                        (OP_WINDOW, MAP_CLOSE_WAIT) => {
                            self.parked_on_action_hold =
                                self.action_running(ActorLookup::ZONE, MAP_CLOSE_HOLD_KEY);
                            if self.parked_on_action_hold {
                                return StepResult::Waiting;
                            }
                        }
                        (OP_LOADROOM, 0x00) => {
                            self.cues.push(EventCue::SceneSubArea {
                                sub_area: self.getworkofs(2, 0) as u16,
                            });
                        }
                        (OP_LOADROOM, 0x02) => {
                            if let Some(sub_area) = self.loadroom_opened_id() {
                                self.cues.push(EventCue::SceneSubAreaReport { sub_area });
                            }
                        }
                        // 0xCC cases 0, 1 and 3 share the 0x93 item-information
                        // card: the +2 work operand is the item id, and 0
                        // closes the card. Cases 0 and 1 pass card mode 0 and
                        // case 3 mode 2, with the +4/+6/+8 dwords; their
                        // meaning is open, so only the item id is kept
                        // (docs/limbus-furnace-event-params-20261203.md).
                        (OP_ITEMINFO, 0x00 | 0x01 | 0x03) => {
                            self.set_item_card(self.getworkofs(ITEMINFO_ITEM_OFS, 0) as u16);
                        }
                        (OP_ITEMINFO, ITEMINFO_KEY_ITEM) => {
                            let id = self.getworkofs(ITEMINFO_ITEM_OFS, 0) as u16;
                            let id = (id != 0).then_some(id);
                            self.cues.push(EventCue::KeyItemView { id });
                        }
                        // Opens the zone window and runs on; case 0x11 waits.
                        (OP_ITEMINFO, ITEMINFO_AREA_OPEN) => {
                            let picker = AreaPicker {
                                size: self.getworkofs(AREA_SIZE_OFS, 0),
                                belligerency: self.getworkofs(AREA_MODE_OFS, 0) != 0,
                            };
                            let mut signals = self.event_signals.lock().unwrap();
                            signals.area_picker = Some(picker);
                            signals.area_pick = 0;
                        }
                        (OP_ITEMINFO, ITEMINFO_AREA_WAIT) => {
                            if self.area_picker().is_some() {
                                self.update_yielded = true;
                                return StepResult::Waiting;
                            }
                            let zone = self.event_signals.lock().unwrap().area_pick;
                            self.setworkofs(AREA_RESULT_OFS, i32::from(zone), 0);
                        }
                        _ => {}
                    }
                    if sub_yields(op, sub) {
                        return self.advance_and_yield(width as usize);
                    }
                    self.exec_pointer += width as usize;
                }
                OP_CANCEL_DISARM => {
                    self.event_signals.lock().unwrap().cancel_enable.disable();
                    self.advance(op);
                }
                OP_CANCEL_ARM => {
                    self.event_signals.lock().unwrap().cancel_enable.enable();
                    self.advance(op);
                }
                OP_CANCEL_KEEP => {
                    self.event_signals
                        .lock()
                        .unwrap()
                        .cancel_enable
                        .keep_after_end();
                    self.cues.push(EventCue::PresentationKeep);
                    self.advance(op);
                }
                OP_MOGHOUSE_VISIT => {
                    let Some(&sub) = self.event_data.get(self.exec_pointer + 1) else {
                        return StepResult::Unimplemented(op);
                    };
                    let Some(width) = crate::opcode_meta::sub_size(op, sub) else {
                        return StepResult::Unimplemented(op);
                    };
                    self.run_mog_visit(sub);
                    self.exec_pointer += width as usize;
                }
                op if op as usize >= OPCODE_META.len() => {
                    self.finished = true;
                    return self.finish_result();
                }
                _ => {
                    let meta = OPCODE_META.get(op as usize).copied();
                    match meta {
                        Some(m) if m.valid && !m.jumps && !m.sets_ret && m.size > 0 => {
                            self.exec_pointer += self.op_width(op, m.size) as usize;
                        }
                        _ => return StepResult::Unimplemented(op),
                    }
                }
            }
        }
    }

    /// Bytes to step past `op`, honouring the sub-selector for the opcodes whose
    /// width it decides (see [`crate::opcode_meta::sub_size`]).
    fn op_width(&self, op: u8, fixed: u8) -> u8 {
        self.event_data
            .get(self.exec_pointer + 1)
            .and_then(|&sub| crate::opcode_meta::sub_size(op, sub))
            .unwrap_or(fixed)
    }

    /// Case 1 stores a bit for each open member slot. Case 2 turns the picked slot at +2
    /// into that member's id at +4, or 0.
    fn run_mog_visit(&mut self, sub: u8) {
        match sub {
            MOG_VISIT_MASK => {
                let mask = self
                    .mog_visit_members
                    .iter()
                    .enumerate()
                    .filter(|(_, member)| member.is_some())
                    .fold(0_i32, |mask, (slot, _)| mask | (1 << slot));
                self.setworkofs(MOG_VISIT_MASK_OFS, mask, 0);
            }
            MOG_VISIT_PICK => {
                let member = usize::try_from(self.getworkofs(MOG_VISIT_CHOICE_OFS, 0))
                    .ok()
                    .and_then(|slot| self.mog_visit_members.get(slot).copied().flatten());
                self.setworkofs(MOG_VISIT_ID_OFS, member.unwrap_or(0) as i32, 0);
            }
            _ => {}
        }
    }

    fn advance(&mut self, op: u8) {
        let fixed = OPCODE_META[op as usize].size;
        self.exec_pointer += self.op_width(op, fixed) as usize;
    }

    /// Preserve the legacy frame-result bridge for message families awaiting separate qualification.
    fn emit_open_message(&self) -> StepResult {
        match self.pending_message.clone() {
            Some(msg) => StepResult::AwaitMessage(msg),
            None => StepResult::AwaitMessageAck,
        }
    }

    /// Open the event-wide message marker and retain this task's frame payload.
    fn open_message(&mut self, message_id: u32, speaker_index: Option<u16>) {
        self.message_uses_outbox = false;
        self.event_signals.lock().unwrap().message_open = MESSAGE_OPEN_AWAITING;
        self.pending_message = Some(EventMessage {
            message_id,
            speaker_index,
            narration: false,
            params: self.params(),
            position: self.event_signals.lock().unwrap().message_position,
        });
    }

    /// `XiEvent::GetActorIndex` (research/XiEvents/Event VM Functions.md): the
    /// target index a baked entity lookup selects. In a scene task the event
    /// entity is that task's own actor. The other reserved lookups index a
    /// host entity table (local player, party slots) this dialog-only VM does
    /// not model, so they resolve to the event speaker; retail instead drops
    /// the whole line when a lookup fails, which is the failure mode this VM
    /// exists to avoid.
    /// Static read: the 0x2B and 0x49 handlers print nothing when the lookup fails
    /// (FFXiMain.dll 30261102_0 VA 0x100B1E80, 0x100B1DE0).
    fn actor_index(&self, lookup: u32) -> u16 {
        self.resolve_hold_actor(ActorLookup(lookup))
            .target_index()
            .unwrap_or(self.speaker_index)
    }

    /// The cue of a 0xAE sub 1 to 8 at the program counter, or `None` for a sub that writes
    /// nothing. The reference writes only while the slot of the +2 operand holds that actor, so
    /// the host drops a cue that names no live actor.
    fn actor_field_cue(&self) -> Option<EventCue> {
        let mut actor = ActorLookup(self.eventgetcode2(AE_ACTOR_OFS));
        let change = match self.byte_at(1) {
            AE_NAME_COLOUR_SUB => {
                ActorFieldChange::NameColour(self.getworkofs(AE_VALUE_OFS, 0) as u16)
            }
            AE_NAME_COLOUR_RESET_SUB => ActorFieldChange::ResetNameColour,
            AE_MOTION_TAG_SUB => {
                let choice = usize::try_from(self.getworkofs(AE_VALUE_OFS, 0)).ok()?;
                ActorFieldChange::MotionTag(*AE_MOTION_TAGS.get(choice)?)
            }
            AE_MOTION_TAG_RESET_SUB => ActorFieldChange::MotionTag(AE_MOTION_TAGS[0]),
            AE_FOLLOW_SUB => {
                let leader = actor;
                actor = ActorLookup(self.eventgetcode2(AE_VALUE_OFS));
                ActorFieldChange::Follow(leader)
            }
            AE_UNFOLLOW_SUB => ActorFieldChange::Unfollow,
            AE_WORD_20C_SUB => ActorFieldChange::Word20c(self.eventgetcode2(AE_VALUE_OFS)),
            AE_WORD_20C_CLEAR_SUB => ActorFieldChange::Word20c(0),
            _ => return None,
        };
        Some(EventCue::ActorEventField { actor, change })
    }

    /// The effect a 0xAD plays at the program counter: the `main` routine of the effect
    /// file its sub and number name, from the first actor onto the second.
    fn actor_effect_cue(&self) -> Option<EventCue> {
        let kind = ffxi_vocab::action_anim::event_actor_effect_kind(self.byte_at(1))?;
        let number = u16::try_from(self.getworkofs(ACTOR_EFFECT_KEY_OFS, 0)).ok()?;
        Some(EventCue::Scheduler {
            dat_id: ffxi_vocab::action_anim::magic_schedulor_file_id(kind, number)?,
            actor1: ActorLookup(self.eventgetcode2(ACTOR_EFFECT_ACTOR1_OFS)),
            actor2: ActorLookup(self.eventgetcode2(ACTOR_EFFECT_ACTOR2_OFS)),
            tag: MAGIC_ROUTINE_TAG,
            duration: SCHEDULER_DURATION_FROM_DAT,
        })
    }

    /// The model rotation a 0xD8 writes at the program counter, or `None` for a sub that
    /// writes nothing. Sub 0 returns the actor to its own rotation; subs 1 to 3 write one
    /// axis; sub 4 writes all three.
    fn actor_rotation_cue(&self) -> Option<EventCue> {
        let value = |axis: usize| self.getworkofs(ROTATION_VALUE_OFS + 2 * axis, 0);
        let change = match self.byte_at(1) {
            0 => ActorFieldChange::ResetRotation,
            sub @ 1..=3 => {
                let mut axes = [None; 3];
                axes[usize::from(sub - 1)] = Some(value(0));
                ActorFieldChange::Rotation(axes)
            }
            4 => ActorFieldChange::Rotation([Some(value(0)), Some(value(1)), Some(value(2))]),
            _ => return None,
        };
        Some(EventCue::ActorEventField {
            actor: ActorLookup(self.eventgetcode2(ROTATION_ACTOR_OFS)),
            change,
        })
    }

    /// The four ASCII operand bytes at `ExecPointer + index`, in file order —
    /// the scheduler/action keys are tags, not numbers.
    fn fourcc_at(&self, index: usize) -> FourCc {
        self.eventgetcode2(index).to_le_bytes()
    }

    /// Fix the sequence 0x12 and 0x13 draw, for this VM and its request tasks.
    pub fn seed_random(&mut self, seed: u64) {
        self.event_signals.lock().unwrap().random = EventRandom(seed);
    }

    fn draw_random(&mut self) -> i32 {
        self.event_signals.lock().unwrap().random.draw()
    }

    /// The `StatusEvent` write of the door opcodes and 0xAC case 1, on 0x7E's
    /// Mount cue: same field, so the session and wire paths 0x7E already owns
    /// carry it (research/XiEvents/OpCodes/0x004C.md).
    fn emit_status_event_cue(&mut self, status_event: u8) {
        self.cues.push(EventCue::Mount {
            target: ActorLookup::EVENT_ENTITY,
            status_event,
            mount_id: None,
        });
    }

    fn update_actor_retention(&mut self, sub: u8) {
        use crate::cue::ActorRetention;
        let actor = self.resolve_hold_actor(ActorLookup(self.eventgetcode2(2)));
        if !self.actor_resolved(actor) || actor.is_local_player() {
            return;
        }
        let change = match sub {
            2 => ActorRetention::Keep,
            3 => {
                self.scene_actions
                    .push(scene::SceneAction::RequestActor(actor));
                ActorRetention::Release
            }
            4 if self.getworkofs(6, 0) & 1 != 0 => ActorRetention::LockPosition,
            _ => return,
        };
        self.cues.push(EventCue::ActorRetention { actor, change });
    }

    /// The `StatusEvent` and chocobo-part writes 0x7E's cases perform, as cues
    /// (docs/reference-citation-events-vm3-contracts.json). Case 2 writes
    /// nothing. The reference also sets actor mode bits 24..26 for cases 1,
    /// 3 and 6 (docs/reference-citation-events-vm2-contracts.json).
    fn emit_mount_cue(&mut self, target: ActorLookup) {
        let case = self.byte_at(CHOCOBO_CASE_OFS);
        let (status_event, mount_id) = if CHOCOBO_CASES_IDLE.contains(&case) {
            (STATUS_EVENT_IDLE, None)
        } else if CHOCOBO_CASES_CHOCOBO.contains(&case) {
            (STATUS_EVENT_CHOCOBO, None)
        } else if case == CHOCOBO_CASE_MOUNT {
            let id = self.getworkofs(CHOCOBO_MOUNT_ID_OFS, 0) as u16;
            (
                STATUS_EVENT_MOUNT,
                Some(id.wrapping_add(CHOCOBO_MOUNT_ID_BIAS)),
            )
        } else if case == CHOCOBO_CASE_UNMOUNT {
            (STATUS_EVENT_IDLE, Some(CHOCOBO_UNMOUNT_ID))
        } else {
            return;
        };
        if status_event != STATUS_EVENT_IDLE {
            let rider = self.resolve_member_lookup(target);
            self.start_hold(rider, MOUNT_HOLD_KEY);
        }
        self.cues.push(EventCue::Mount {
            target,
            status_event,
            mount_id,
        });
        if matches!(case, CHOCOBO_CASE_PARTS | CHOCOBO_CASE_PARTS_LEGS) {
            let legs = if case == CHOCOBO_CASE_PARTS_LEGS {
                self.getworkofs(CHOCOBO_LEGS_OFS, 0) as u16
            } else {
                0
            };
            self.cues.push(EventCue::ChocoboMount {
                target,
                race: CHOCOBO_RACE.wrapping_add(self.getworkofs(CHOCOBO_COLOUR_OFS, 0)) as u8,
                models: [
                    self.getworkofs(CHOCOBO_HEAD_OFS, 0) as u16,
                    self.getworkofs(CHOCOBO_BODY_OFS, 0) as u16,
                    self.getworkofs(CHOCOBO_HANDS_OFS, 0) as u16,
                    legs,
                    self.getworkofs(CHOCOBO_FEET_OFS, 0) as u16,
                ],
            });
        }
    }

    /// The marker cue of 0x8B or 0xB8, whose zone operand is at +1 and whose
    /// slot operand is at `slot_ofs`. Both reference handlers rewrite
    /// underscores in the name to spaces (identified binary,
    /// docs/event-map-page-marker-static-research-implement-ad37-w19-20261216.json).
    fn map_marker_cue(&self, slot_ofs: usize) -> EventCue {
        let mut name = [0u8; 16];
        for (index, byte) in name.iter_mut().enumerate() {
            *byte = match self.byte_at(slot_ofs + MAP_MARKER_NAME_FROM_SLOT + index) {
                b'_' => b' ',
                b => b,
            };
        }
        EventCue::MapMarker {
            map_id: self.getworkofs(MAP_MARKER_ID_OFS, 0),
            slot: self.getworkofs(slot_ofs, 0) as u16,
            x_milli: self.getworkofs(slot_ofs + MAP_MARKER_X_FROM_SLOT, 0),
            y_milli: self.getworkofs(slot_ofs + MAP_MARKER_Y_FROM_SLOT, 0),
            name,
        }
    }

    fn byte_at(&self, index: usize) -> u8 {
        self.event_data
            .get(self.exec_pointer + index)
            .copied()
            .unwrap_or(0)
    }

    /// `XiEvent::eventgetcode2`: little-endian u32 at `ExecPointer + index`
    /// (research/XiEvents/Event VM Functions.md). Out-of-bounds bytes read 0 by
    /// Kuluu policy and are counted like [`Self::eventgetcode`]'s.
    fn eventgetcode2(&self, index: usize) -> u32 {
        let at = self.exec_pointer + index;
        if at + 3 >= self.event_data.len() {
            self.count_oob_read(at);
        }
        u32::from_le_bytes([
            self.byte_at(index),
            self.byte_at(index + 1),
            self.byte_at(index + 2),
            self.byte_at(index + 3),
        ])
    }

    fn count_oob_read(&self, at: usize) {
        let seen = self.oob_reads.get();
        self.oob_reads.set(seen.saturating_add(1));
        if seen == 0 {
            tracing::debug!(
                at,
                bytecode_len = self.event_data.len(),
                "operand read past end of bytecode (yields 0; \
                 further out-of-bounds reads counted, not logged)"
            );
        }
    }

    /// `XiEvent::eventgetcode`: little-endian u16 at `ExecPointer + index`.
    /// Reads past the end of the bytecode yield 0. This is a Kuluu safety
    /// policy: the original reads without a length check and its out-of-bounds
    /// values are not recorded, so 0 is only a deterministic, checked stand-in.
    /// Such reads are counted in [`Self::oob_reads`] and the first is logged.
    fn eventgetcode(&self, index: usize) -> u16 {
        let at = self.exec_pointer + index;
        if at + 1 >= self.event_data.len() {
            self.count_oob_read(at);
        }
        u16::from_le_bytes([self.byte_at(index), self.byte_at(index + 1)])
    }

    /// The talk-state cue of a talk start opcode, which runs with or without a
    /// scene; the scene path adds its own turn cues. 0x1E names the event's
    /// own actor as the talker. 0x79 subs above 2 change nothing.
    fn talk_start_cue(&self, op: u8) -> Option<EventCue> {
        let talk = |listener_ofs| EventActorFlag::Talk {
            word: TALK_START_WORD,
            listener: ActorLookup(self.eventgetcode2(listener_ofs)),
        };
        let (target, flag) = match op {
            OP_TALK_LOOK_AND_TALK => (
                ActorLookup::EVENT_ENTITY,
                talk(TALK_LOOK_AND_TALK_LISTENER_OFS),
            ),
            OP_TALK_DTURA => (
                ActorLookup(self.eventgetcode2(TALK_DTURA_ACTOR_OFS)),
                talk(TALK_DTURA_LISTENER_OFS),
            ),
            OP_TALK_LOOKAT => {
                let flag = match self.byte_at(TALK_LOOKAT_SUB_OFS) {
                    0 => talk(TALK_LOOKAT_LISTENER_OFS),
                    1 => EventActorFlag::Talk {
                        word: self.getworkofs(TALK_LOOKAT_WORD_OFS, 0) as u16,
                        listener: ActorLookup(self.eventgetcode2(TALK_LOOKAT_LISTENER_OFS)),
                    },
                    2 => EventActorFlag::LookAtPoint {
                        pitch: self.getworkofs(TALK_LOOKAT_PITCH_OFS, 0) as i16,
                        yaw: self.getworkofs(TALK_LOOKAT_YAW_OFS, 0) as i16,
                    },
                    _ => return None,
                };
                (ActorLookup(self.eventgetcode2(TALK_LOOKAT_ACTOR_OFS)), flag)
            }
            _ => return None,
        };
        Some(EventCue::ActorFlag {
            target,
            flag,
            set: true,
        })
    }

    /// 0x57: add the frame delta in 60 Hz ticks (truncated, at least 1) to the slot at +1.
    fn op_frame_tick(&mut self) {
        let ticks = ((self.run_elapsed * WAIT_UNITS_PER_SEC) as i32).max(1);
        let value = self.getworkofs(1, 0).wrapping_add(ticks);
        self.setworkofs(1, value, 0);
        self.exec_pointer += 3;
    }

    /// The sub-area id of the case 0 and case 1 pair ahead of this 0x75
    /// case 2, which reports that id to the server
    /// (docs/charts/world-render-sub-area-interior.md).
    fn loadroom_opened_id(&self) -> Option<u16> {
        const CASE_0_AND_1_LEN: usize = 6;
        let start = self.exec_pointer.checked_sub(CASE_0_AND_1_LEN)?;
        let case0 = self.event_data.get(start..start + 4)?;
        if case0[..2] != [OP_LOADROOM, 0x00] {
            return None;
        }
        let operand = u32::from(u16::from_le_bytes([case0[2], case0[3]]));
        Some(self.operand_value(operand, &self.references) as u16)
    }

    /// `XiEvent::getworkofs`: route the bytecode value at `ExecPointer +
    /// index`, plus `shift`, to its backing store.
    fn getworkofs(&self, index: usize, shift: i32) -> i32 {
        let val = (self.eventgetcode(index) as i32).wrapping_add(shift) as u32;
        self.operand_value(val, &self.references)
    }

    /// The value operand word `val` selects. A References operand reads
    /// `references`; every other store is this VM's.
    fn operand_value(&self, val: u32, references: &[u32]) -> i32 {
        if let Some(value) = self.scene_operand(val) {
            return value;
        }
        if val == PLAYER_RACE_OPERAND
            || (val == ENTITY_RACE_OPERAND
                && self
                    .scene
                    .as_ref()
                    .is_some_and(|scene| scene.actor == ffxi_dat::event_dat::ZONE_PLAYER_ACTOR))
        {
            return self.player_race.map_or(0, i32::from);
        }
        if val & REFERENCE_FLAG != 0 {
            return references
                .get((val & REFERENCE_INDEX_MASK) as usize)
                .copied()
                .unwrap_or(0) as i32;
        }
        if val < 2048 {
            if val >= WORK_LOCAL_LEN as u32 {
                return 0;
            }
            return self.actor_state.lock().unwrap().work_local[val as usize] as i32;
        }
        if (WORK_ZONE_BASE..WORK_ZONE_BASE + WORK_ZONE_LEN as u32).contains(&val) {
            return self.work_zone.lock().unwrap()[(val - WORK_ZONE_BASE) as usize] as i32;
        }
        if (PARAM_EXT_BASE..PARAM_EXT_BASE + PARAM_EXT_LEN as u32).contains(&val) {
            let index = PARAM_EXT_STORE + (val - PARAM_EXT_BASE) as usize;
            return self.work_zone.lock().unwrap()[index] as i32;
        }
        if let Some(index) = Self::script_word_index(val) {
            return self.work_zone.lock().unwrap()[index] as i32;
        }
        0
    }

    /// The shared-store index of the script word `val` selects.
    fn script_word_index(val: u32) -> Option<usize> {
        let offset = val.checked_sub(SCRIPT_WORD_BASE)? as usize;
        (offset < SCRIPT_WORD_LEN).then_some(SCRIPT_WORD_STORE + offset)
    }

    /// 0x46: takes the camera, gives it back, or reports which of the two holds.
    fn define_camera(&mut self) {
        let case = self.byte_at(DEFCAMERA_CASE_OFS);
        match case {
            DEFCAMERA_CASE_LOCK | DEFCAMERA_CASE_UNLOCK => {
                let lock = case == DEFCAMERA_CASE_LOCK;
                self.event_signals.lock().unwrap().camera_follows = !lock;
                self.cues.push(EventCue::CameraLock { lock });
            }
            DEFCAMERA_CASE_QUERY => {
                let follows = self.event_signals.lock().unwrap().camera_follows;
                self.setworkofs(DEFCAMERA_QUERY_DEST_OFS, i32::from(follows), 0);
            }
            DEFCAMERA_CASE_OFFSET => {
                self.event_signals.lock().unwrap().camera_follows = true;
                self.cues.push(EventCue::CameraOffset {
                    x_milli: self.getworkofs(2, 0),
                    y_milli: self.getworkofs(4, 0),
                    z_milli: self.getworkofs(6, 0),
                });
            }
            _ => {}
        }
    }

    /// `XiEvent::setworkofs`: write `value` to the store the bytecode value at
    /// `ExecPointer + index` selects. Mirrors [`getworkofs`](Self::getworkofs)'
    /// routing; References are read-only and the unmodeled zone/entity stores are
    /// no-ops.
    fn setworkofs(&mut self, index: usize, value: i32, shift: i32) {
        let val = (self.eventgetcode(index) as i32).wrapping_add(shift) as u32;
        if val & REFERENCE_FLAG != 0 {
            return;
        }
        if val < 2048 {
            if (val as usize) < WORK_LOCAL_LEN {
                self.actor_state.lock().unwrap().work_local[val as usize] = value as u32;
            }
            return;
        }
        if (WORK_ZONE_BASE..WORK_ZONE_BASE + WORK_ZONE_LEN as u32).contains(&val) {
            let index = (val - WORK_ZONE_BASE) as usize;
            self.work_zone.lock().unwrap()[index] = value as u32;
            self.note_param_write(index);
        }
        if (PARAM_EXT_BASE..PARAM_EXT_BASE + PARAM_EXT_LEN as u32).contains(&val) {
            let mut store = self.work_zone.lock().unwrap();
            store[PARAM_EXT_STORE + (val - PARAM_EXT_BASE) as usize] = value as u32;
            store[PARAM_EXT_WRITTEN] = 1;
        }
        if let Some(index) = Self::script_word_index(val) {
            self.work_zone.lock().unwrap()[index] = value as u32;
        }
    }

    /// Count a message parameter that a write to zone word `index` fills.
    fn note_param_write(&mut self, index: usize) {
        if (EVENT_PARAM_WORK_BASE..EVENT_PARAM_WORK_BASE + EVENT_PARAM_COUNT).contains(&index) {
            self.param_len = self.param_len.max(index - EVENT_PARAM_WORK_BASE + 1);
        }
    }

    /// West Ronfaure event 76 uses overlapping extension words for the two
    /// parts of a herd name. Keep the trailing flag outside the string.
    fn extension_string_start(val: u32) -> Option<usize> {
        let offset = val.checked_sub(PARAM_EXT_BASE)? as usize;
        (offset < PARAM_EXT_LEN).then_some(PARAM_EXT_STORE + offset)
    }

    /// The shared-store index of the zone word `val` selects.
    fn zone_string_start(val: u32) -> Option<usize> {
        let offset = val.checked_sub(WORK_ZONE_BASE)? as usize;
        (offset < WORK_ZONE_LEN).then_some(offset)
    }

    /// A work string spans four little-endian words in local, zone or extended
    /// parameter storage. See docs/venture-roll-research-20261202.md for local operands.
    /// Unknown operands and bytes beyond either bank read as zero.
    fn getworkstr(&self, index: usize) -> [u8; 16] {
        let val = self.eventgetcode(index) as u32;
        let mut text = [0u8; 16];
        if let Some(start) = Self::extension_string_start(val) {
            let store = self.work_zone.lock().unwrap();
            for (chunk, word) in text
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(&store[start..PARAM_EXT_WRITTEN])
            {
                *chunk = word.to_le_bytes();
            }
        } else if let Some(start) = Self::zone_string_start(val) {
            let store = self.work_zone.lock().unwrap();
            for (chunk, word) in text
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(&store[start..WORK_ZONE_LEN])
            {
                *chunk = word.to_le_bytes();
            }
        } else if val & REFERENCE_FLAG == 0 && (val as usize) < WORK_LOCAL_LEN {
            let state = self.actor_state.lock().unwrap();
            for (chunk, word) in text
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(&state.work_local[val as usize..])
            {
                *chunk = word.to_le_bytes();
            }
        }
        text
    }

    /// Write the words that [`Self::getworkstr`] reads. Only the first
    /// [`WORK_STR_WRITE_LEN`] local slots, [`WORK_ZONE_STR_WRITE_LEN`] zone words
    /// and [`PARAM_EXT_STR_WRITE_LEN`] extension words can start a write.
    fn setworkstr(&mut self, index: usize, src: [u8; 16]) {
        let val = self.eventgetcode(index) as u32;
        if let Some(start) = Self::extension_string_start(val) {
            if start >= PARAM_EXT_STORE + PARAM_EXT_STR_WRITE_LEN {
                return;
            }
            let mut store = self.work_zone.lock().unwrap();
            for (word, chunk) in store[start..PARAM_EXT_WRITTEN]
                .iter_mut()
                .zip(src.as_chunks::<4>().0)
            {
                *word = u32::from_le_bytes(*chunk);
            }
            store[PARAM_EXT_WRITTEN] = 1;
            return;
        }
        if let Some(start) = Self::zone_string_start(val) {
            if start >= WORK_ZONE_STR_WRITE_LEN {
                return;
            }
            let words = src.as_chunks::<4>().0;
            let mut store = self.work_zone.lock().unwrap();
            for (word, chunk) in store[start..].iter_mut().zip(words) {
                *word = u32::from_le_bytes(*chunk);
            }
            drop(store);
            for index in start..start + words.len() {
                self.note_param_write(index);
            }
            return;
        }
        if val & REFERENCE_FLAG != 0 || val as usize >= WORK_STR_WRITE_LEN {
            return;
        }
        let mut state = self.actor_state.lock().unwrap();
        for (word, chunk) in state.work_local[val as usize..]
            .iter_mut()
            .zip(src.as_chunks::<4>().0)
        {
            *word = u32::from_le_bytes(*chunk);
        }
    }

    fn string_compare_passes(&self) -> bool {
        let text =
            |bytes: &[u8]| -> Vec<u8> { bytes.iter().copied().take_while(|&b| b != 0).collect() };
        let inline: Vec<u8> = (0..STRING_TABLE_ENTRY_LEN)
            .map(|i| self.byte_at(STRING_COMPARE_TEXT_OFS + i))
            .collect();
        let equal = text(&self.getworkstr(2)) == text(&inline);
        match self.byte_at(STRING_COMPARE_MODE_OFS) & 0x0F {
            0 => equal,
            1 => !equal,
            _ => false,
        }
    }

    /// Store `value` into the slot operand 1 selects and advance `width`, the
    /// shape every one-operand arithmetic opcode shares.
    fn store_unary(&mut self, value: i32, width: usize) {
        self.setworkofs(1, value, 0);
        self.exec_pointer += width;
    }

    /// Apply `f` to the slots operands 1 and 3 select, store into operand 1, and
    /// advance 5 — the shape every two-operand arithmetic opcode shares.
    fn store_binary(&mut self, f: impl Fn(i32, i32) -> i32) {
        let v1 = self.getworkofs(1, 0);
        let v2 = self.getworkofs(3, 0);
        self.store_unary(f(v1, v2), 5);
    }

    /// 0x16 and 0x17: operand 1 takes operand 5 scaled by `f` of operand 3.
    fn store_trig(&mut self, f: impl Fn(f64) -> f64) {
        let angle = self.getworkofs(3, 0) as f32 * EVENT_ANGLE_RADIANS;
        let magnitude = f64::from(self.getworkofs(5, 0));
        self.setworkofs(1, (magnitude * f(f64::from(angle))) as i32, 0);
        self.exec_pointer += 7;
    }

    /// 0x40 writes and 0x41 reads the bit field `[first, last]` of a work
    /// value (docs/event-map-query-observations.md). The mask holds exactly
    /// those bits and both shifts are logical, so a field that starts at bit 0
    /// drops the bits above `last`.
    fn op_bitwork(&mut self, set: bool) {
        let first = self.getworkofs(1, 0);
        let last = self.getworkofs(3, 0);
        let mask = (0..32i32)
            .filter(|bit| first <= *bit && last >= *bit)
            .fold(0u32, |mask, bit| mask | 1 << bit);
        let shift = (first as u32) & 31;
        if set {
            let kept = self.getworkofs(5, 0) as u32 & !mask;
            let value = (self.getworkofs(7, 0) as u32).wrapping_shl(shift);
            self.setworkofs(5, (kept | (value & mask)) as i32, 0);
        } else {
            let source = self.getworkofs(5, 0) as u32;
            self.setworkofs(7, ((source & mask) >> shift) as i32, 0);
        }
    }

    /// 0x3C sets and 0x3D clears one bit of a bit array that starts at the
    /// destination work operand. The third operand is the array length in
    /// words; a bit past it is ignored.
    fn op_bitarray_write(&mut self, set: bool) {
        let bit = self.getworkofs(3, 0);
        let slot = bit >> BIT_TEST_WORD_SHIFT;
        if slot < self.getworkofs(5, 0) {
            let mask = 1i32.wrapping_shl((bit & BIT_TEST_BIT_MASK) as u32);
            let prev = self.getworkofs(1, slot);
            self.setworkofs(1, if set { prev | mask } else { prev & !mask }, slot);
        }
        self.exec_pointer += 7;
    }

    /// `XiEvent::CodeBITTEST` (0x003E): branch on one bit of a work slot. The
    /// bit index picks both the word (`>> 5`, applied as `getworkofs`' index
    /// shift) and the bit within it (research/XiEvents/OpCodes/0x003E.md).
    fn op_bit_test(&mut self, op: u8) {
        let bit = self.getworkofs(BIT_TEST_INDEX_OFS, 0);
        let word = self.getworkofs(BIT_TEST_WORD_OFS, bit >> BIT_TEST_WORD_SHIFT);
        if word & (1i32 << (bit & BIT_TEST_BIT_MASK)) != 0 {
            self.exec_pointer += OPCODE_META[op as usize].size as usize;
        } else {
            self.exec_pointer = self.eventgetcode(BIT_TEST_TARGET_OFS) as usize;
        }
    }

    /// `XiEvent::CodeIF` (0x0002): conditional branch with 11 comparison kinds.
    /// The taken-branch target at +6 is an absolute offset into EventData, like
    /// GOTO/JUMP: retail assigns `ExecPointer = FUNC_XiEvent_eventgetcode(this, 6)`
    /// (research/XiEvents/OpCodes/0x0002.md pseudo-code; 0x0001.md, 0x001A.md).
    /// The case tables in the same doc print `ExecPointer += val3`; retail
    /// bytecode refutes that reading (ffxi-event/examples/zz-jump-check.rs: across
    /// zones 77, 234 and 241 every IF target lands on an instruction boundary only
    /// when read absolute).
    /// Contract observed (static): docs/reference-citation-events-vm3-contracts.json.
    fn op_if(&mut self) {
        let kind = self.byte_at(5) & IF_KIND_MASK;
        let target = self.eventgetcode(6) as usize;
        let v1 = self.getworkofs(1, 0);
        let v2 = self.getworkofs(3, 0);
        let take = match kind {
            0 => v1 != v2, // case 0 falls through on equal (jump on NOT equal)
            1 | 7 => v1 == v2,
            2 => v1 <= v2,
            3 => v1 >= v2,
            4 => v1 < v2,
            5 => v1 > v2,
            6 | 9 => (v2 as u32 & v1 as u32) == 0,
            8 => (v1 as u32 | v2 as u32) == 0,
            10 => (!(v1 as u32) & v2 as u32) == 0,
            _ => true,
        };
        self.exec_pointer = if take { target } else { self.exec_pointer + 8 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::NPC;
    use ffxi_dat::event_dat::EventBlock;

    /// Build a one-event block: `event_data` bytecode entered at offset 0.
    fn block(event_data: Vec<u8>, references: Vec<u32>) -> EventBlock {
        EventBlock {
            actor: ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            event_ids: vec![7],
            event_offsets: vec![0],
            references,
            event_data,
        }
    }

    /// Execute an instruction fixture independently of event initialization.
    fn vm(event_data: Vec<u8>, references: Vec<u32>) -> EventVm {
        EventVm::start_at(&block(event_data, references), 0, 5, vec![])
    }

    /// Step until a result other than a yield, for tests about what a run
    /// writes rather than where it yields. Bounded so a stuck VM fails.
    fn step_through_yields(e: &mut EventVm) -> StepResult {
        for _ in 0..32 {
            let result = e.step();
            if result != StepResult::Waiting {
                return result;
            }
        }
        panic!("the VM still yields after 32 steps");
    }

    /// The 16-byte string view of WorkLocal at integer slot `slot`.
    fn work_str(e: &EventVm, slot: usize) -> [u8; 16] {
        let state = e.actor_state.lock().unwrap();
        let mut text = [0u8; 16];
        for (chunk, word) in text
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(&state.work_local[slot..])
        {
            *chunk = word.to_le_bytes();
        }
        text
    }

    /// Fill WorkLocal from integer slot `slot` with the 16 bytes of `text`.
    fn set_work_str(e: &EventVm, slot: usize, text: [u8; 16]) {
        let mut state = e.actor_state.lock().unwrap();
        for (word, chunk) in state.work_local[slot..]
            .iter_mut()
            .zip(text.as_chunks::<4>().0)
        {
            *word = u32::from_le_bytes(*chunk);
        }
    }

    #[test]
    fn empty_actor_entry_uses_only_an_unambiguous_executable_participant() {
        use ffxi_dat::event_dat::{EventBlockSource, EventDat};
        let mut empty = block(vec![OP_END], vec![]);
        empty.actor = 1;
        let mut driver = block(vec![OP_MESSAGE, 0, 0x80, OP_END], vec![0]);
        driver.actor = 2;
        let mut dat = EventDat {
            blocks: vec![empty, driver.clone()],
        };
        let (chosen, source) = EventVm::driving_block(&dat, 1, 7).unwrap();
        assert_eq!(chosen.actor, 2);
        assert_eq!(source, EventBlockSource::SoleOwnerElsewhere);
        driver.actor = 3;
        dat.blocks.push(driver);
        assert_eq!(EventVm::driving_block(&dat, 1, 7).unwrap().0.actor, 1);
        dat.blocks.last_mut().unwrap().event_data.clear();
        assert_eq!(EventVm::driving_block(&dat, 1, 7).unwrap().0.actor, 1);
    }

    #[test]
    fn owner_blocks_lists_every_matching_participant() {
        let master = block(vec![OP_END], vec![]);
        let mut owner_a = block(vec![OP_EVENTHIDE, 1, 0, 0, 0, 0, OP_END], vec![]);
        owner_a.actor = NPC_SERVER_ID;
        let mut owner_b = block(vec![OP_END, OP_EVENTHIDE, 1, 0, 0, 0, 0, OP_END], vec![]);
        owner_b.actor = NPC_SERVER_ID + 1;
        owner_b.event_ids = vec![5, 7];
        owner_b.event_offsets = vec![0, 1];
        let mut wildcard_only = block(vec![OP_END], vec![]);
        wildcard_only.actor = NPC_SERVER_ID + 2;
        wildcard_only.event_ids = vec![ffxi_dat::event_dat::EVENT_ID_WILDCARD];
        let mut end_exact = block(vec![OP_END], vec![]);
        end_exact.actor = NPC_SERVER_ID + 3;
        let dat = ffxi_dat::event_dat::EventDat {
            blocks: vec![master, owner_a, owner_b, wildcard_only, end_exact],
        };

        let owners = EventVm::owner_blocks(&dat, 7);
        assert_eq!(
            owners.iter().map(|(b, _)| b.actor).collect::<Vec<_>>(),
            [
                ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
                NPC_SERVER_ID,
                NPC_SERVER_ID + 1,
                NPC_SERVER_ID + 2,
                NPC_SERVER_ID + 3
            ]
        );
        assert_eq!(
            owners.iter().map(|(_, entry)| *entry).collect::<Vec<_>>(),
            [0, 0, 1, 0, 0],
            "ordinals are positional within each participant directory"
        );
    }

    #[test]
    fn owner_task_message_actor_event_entity_speaks_as_the_owner() {
        let mut ops = vec![OP_END, OP_MESSAGE_ACTOR, 0xF8, 0xFF, 0xFF, 0x7F];
        ops.extend([REF0[0], REF0[1], OP_END]);
        let mut owner = block(ops, vec![900]);
        owner.actor = NPC_SERVER_ID;
        owner.event_ids = vec![ffxi_dat::event_dat::EVENT_ID_WILDCARD, 7];
        owner.event_offsets = vec![0, 1];
        let dat = std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
            blocks: vec![block(vec![OP_END], vec![]), owner.clone()],
        });
        let mut e = vm(vec![OP_END], vec![]);
        e.attach_scene(
            dat,
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        e.spawn_owner(&owner, 1);
        let StepResult::AwaitMessage(message) = e.step() else {
            panic!("the owner task prints its message");
        };
        assert_eq!(
            message.speaker_index,
            ActorLookup(NPC_SERVER_ID).target_index()
        );
    }

    #[test]
    fn spawn_owner_runs_owner_blocks_in_parallel_from_event_start() {
        // The master's program is just END, like 531's zone block: the owners'
        // programs are what the event plays. Owner A hides and ends; owner B
        // parks on a one-second wait, so the master's END must stay Waiting
        // until B drains (research/XiEvents/Event VM Functions.md
        // InitEvent2/XiEventInit).
        const ONE_SECOND: u32 = WAIT_UNITS_PER_SEC as u32;
        let mut hide = vec![OP_EVENTHIDE, 1];
        hide.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        hide.push(OP_END);
        let mut owner_a = block(hide, vec![]);
        owner_a.actor = NPC_SERVER_ID;
        let mut owner_b = block(vec![OP_WAIT, REF0[0], REF0[1], OP_END], vec![ONE_SECOND]);
        owner_b.actor = NPC_SERVER_ID + 1;
        let dat = std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
            blocks: vec![block(vec![OP_END], vec![]), owner_a, owner_b],
        });

        let mut e = vm(vec![OP_END], vec![]);
        e.attach_scene(
            dat.clone(),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        for (owner, entry) in EventVm::owner_blocks(&dat, 7) {
            if owner.actor != ffxi_dat::event_dat::ZONE_PLAYER_ACTOR {
                e.spawn_owner(owner, entry);
            }
        }

        let hide_owner = EventCue::ActorHide {
            target: ActorLookup(NPC_SERVER_ID),
            hide: true,
        };
        assert_eq!(e.take_cues(), [hide_owner]);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the master's END must not end the event while an owner is running"
        );
        e.tick(0.5);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "halfway through owner B's wait"
        );
        e.tick(0.6);
        assert_eq!(e.step(), StepResult::Waiting, "timer release yields");
        assert_eq!(
            e.step(),
            StepResult::Idle,
            "every owner block has retired its task"
        );
        assert_eq!(
            e.take_cues(),
            [hide_owner],
            "owner A's cue bubbles up with owner A as the event entity"
        );
    }

    #[test]
    fn staged_bootstrap_runs_entry_zero_in_actor_table_order() {
        let hide_program = |actor: u32| {
            let mut program = vec![OP_EVENTHIDE, 1];
            program.extend_from_slice(&actor.to_le_bytes());
            program.push(OP_END);
            program
        };
        let mut owner_a = block(hide_program(NPC_SERVER_ID), vec![]);
        owner_a.actor = NPC_SERVER_ID;
        let mut owner_b = block(hide_program(NPC_SERVER_ID + 1), vec![]);
        owner_b.actor = NPC_SERVER_ID + 1;
        let dat = std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
            blocks: vec![block(vec![OP_END], vec![]), owner_a, owner_b],
        });
        let mut e = vm(vec![OP_END], vec![]);
        e.attach_scene(
            dat.clone(),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        e.set_actor_presence(NPC_SERVER_ID, Some(9));
        e.set_actor_presence(NPC_SERVER_ID + 1, Some(3));
        e.stage_bootstrap(&dat.blocks[0]);
        for (owner, entry) in EventVm::owner_blocks(&dat, 7) {
            if owner.actor != ffxi_dat::event_dat::ZONE_PLAYER_ACTOR {
                e.spawn_owner(owner, entry);
            }
        }
        assert!(
            e.take_cues().is_empty(),
            "entry zero waits for the staged pass"
        );
        e.finish_bootstrap();
        let hidden: Vec<_> = e
            .take_cues()
            .into_iter()
            .filter_map(|cue| match cue {
                EventCue::ActorHide { target, .. } => Some(target.0),
                _ => None,
            })
            .collect();
        assert_eq!(hidden, [NPC_SERVER_ID + 1, NPC_SERVER_ID]);
    }

    /// The onEventUpdate round trip on an owner child: the child holds the
    /// pending tag (0x43 SENDTAG), the master's pending_tag sees it — the
    /// session's EventRecvPending gate keys on it — and the master's
    /// ack_server releases the child (retail's RecPendingFlag is one global
    /// shared by every entity VM, research/XiEvents/OpCodes/0x0043.md).
    /// Contract observed (static): docs/reference-citation-events-vm3-contracts.json.
    #[test]
    fn owner_childs_pending_tag_is_visible_and_released_through_the_master() {
        let mut owner_a = block(vec![OP_SENDTAG, 0, OP_SENDTAG, 1, OP_END], vec![]);
        owner_a.actor = NPC_SERVER_ID;
        let dat = std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
            blocks: vec![block(vec![OP_END], vec![]), owner_a],
        });

        let mut e = vm(vec![OP_END], vec![]);
        e.attach_scene(
            dat.clone(),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        for (owner, entry) in EventVm::owner_blocks(&dat, 7) {
            if owner.actor != ffxi_dat::event_dat::ZONE_PLAYER_ACTOR {
                e.spawn_owner(owner, entry);
            }
        }

        assert_eq!(
            e.step(),
            StepResult::AwaitServerAck(PendingTag::SendTag { end_para: 0 }),
            "the owner parks on its 0x43 poll"
        );
        assert!(
            e.pending_tag().is_some(),
            "the master must see the child's held tag"
        );
        e.ack_server();
        assert_eq!(e.step(), StepResult::Waiting, "SENDTAG release yields");
        assert!(
            e.pending_tag().is_none(),
            "the release must reach the child"
        );
        assert_eq!(
            e.step(),
            StepResult::Idle,
            "the owner runs past the poll and retires at END"
        );
    }

    /// s2c PENDINGNUM's Work_Zone slots drive the owner child's 0x47: the
    /// child's onEventUpdate loop reads the slots its sibling state wrote
    /// (Work_Zone is one shared global array, research/XiEvents/Event VM
    /// Functions.md getworkofs/setworkofs), and the whole round trip — tag,
    /// PENDINGNUM, position ack — drains to Done.
    #[test]
    fn pending_num_reaches_the_owner_childs_work_zone() {
        let mut owner = vec![OP_SENDTAG, 0, OP_SENDTAG, 1];
        owner.extend_from_slice(&[
            OP_EVENTPOSSET,
            0,
            0x02,
            0x10,
            0x03,
            0x10,
            0x04,
            0x10,
            0x00,
            0x00,
            OP_EVENTPOSSET,
            1,
        ]);
        owner.push(OP_END);
        let mut owner_b = block(owner, vec![]);
        owner_b.actor = NPC_SERVER_ID;
        let dat = std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
            blocks: vec![block(vec![OP_END], vec![]), owner_b],
        });

        let mut e = vm(vec![OP_END], vec![]);
        e.attach_scene(
            dat.clone(),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        for (owner, entry) in EventVm::owner_blocks(&dat, 7) {
            if owner.actor != ffxi_dat::event_dat::ZONE_PLAYER_ACTOR {
                e.spawn_owner(owner, entry);
            }
        }
        assert_eq!(
            e.take_scene_actions(),
            [scene::SceneAction::PendingTag(PendingTag::SendTag {
                end_para: 0
            })]
        );

        assert_eq!(
            e.step(),
            StepResult::AwaitServerAck(PendingTag::SendTag { end_para: 0 }),
            "the owner parks on its 0x43 poll"
        );
        assert_eq!(
            e.take_scene_actions(),
            [scene::SceneAction::PendingTag(PendingTag::SendTag {
                end_para: 0
            })]
        );
        e.apply_pending_num(&[11, 22, 33, 44, 55, 66, 77, 88]);
        e.ack_server();
        assert_eq!(e.step(), StepResult::Waiting, "SENDTAG release yields");
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the owner's 0x47 case 0 holds on the position round trip"
        );
        assert_eq!(
            e.take_scene_actions(),
            [crate::vm::scene::SceneAction::PositionUpdate {
                position: crate::vm::scene::EventPosition {
                    x: 11,
                    y: 33,
                    z: 22,
                    heading: 0,
                },
                end_para: 0,
            }],
            "the 0x47 must read the PENDINGNUM slots the child's copy holds"
        );
        e.acknowledge_position(crate::vm::scene::EventPosition {
            x: 11,
            y: 33,
            z: 22,
            heading: 0,
        });
        e.acknowledge_event();
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the position ack releases 0x47, which steps past and yields"
        );
        assert_eq!(e.step(), StepResult::Idle, "the task then retires");
    }

    #[test]
    fn owner_child_setworkofs_lands_in_master_and_siblings() {
        const NPC2: u32 = 0x0100_02C6;
        const ONE_SECOND: u32 = WAIT_UNITS_PER_SEC as u32;
        let owner_a = vec![
            OP_GET_STORE,
            0x03,
            0x10,
            0x00,
            0x80,
            OP_WAIT,
            0x01,
            0x80,
            OP_END,
        ];
        let owner_b = vec![
            OP_GET_STORE,
            0x00,
            0x00,
            0x03,
            0x10,
            OP_WAIT,
            0x01,
            0x80,
            OP_END,
        ];
        let mut block_a = block(owner_a, vec![0xDEAD, ONE_SECOND]);
        block_a.actor = NPC_SERVER_ID;
        let mut block_b = block(owner_b, vec![0, ONE_SECOND]);
        block_b.actor = NPC2;
        let dat = std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
            blocks: vec![block(vec![OP_END], vec![]), block_a, block_b],
        });

        let mut e = vm(vec![OP_END], vec![]);
        e.attach_scene(
            dat.clone(),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        for (owner, entry) in EventVm::owner_blocks(&dat, 7) {
            if owner.actor != ffxi_dat::event_dat::ZONE_PLAYER_ACTOR {
                e.spawn_owner(owner, entry);
            }
        }

        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "both owners park on their waits"
        );
        assert_eq!(
            e.work_zone.lock().unwrap()[3],
            0xDEAD,
            "the master sees owner A's write"
        );
        assert_eq!(
            e.with_child_vm(NPC_SERVER_ID, 0, |vm| vm.work_zone.lock().unwrap()[3]),
            0xDEAD,
            "owner A sees its own write"
        );
        assert_eq!(
            e.with_child_vm(NPC2, 0, |vm| vm.work_zone.lock().unwrap()[3]),
            0xDEAD,
            "owner B sees owner A's write"
        );
        assert_eq!(
            e.with_child_vm(NPC2, 0, |vm| vm.actor_state.lock().unwrap().work_local[0]),
            0xDEAD,
            "owner B's read went through the shared cell"
        );
    }

    #[test]
    fn trigger_params_seed_all_eight_work_slots_without_overwriting_results() {
        let params = vec![1_300_000, 100, -1, i32::MIN, i32::MAX, 17, 29, 41];
        let event = EventVm::start(&block(vec![OP_END], vec![]), 7, 5, params.clone()).unwrap();
        assert_eq!(event.work_zone(0), 0);
        assert_eq!(event.work_zone(1), 0);
        for (index, expected) in params.iter().enumerate() {
            assert_eq!(event.work_zone(index + EVENT_PARAM_WORK_BASE), *expected);
        }
        assert_eq!(
            event.work_zone(EVENT_PARAM_WORK_BASE + EVENT_PARAM_COUNT),
            0
        );
    }

    /// Master tag 74 of zone 112 loops IF / WAIT 1 / 0x57 / GOTO to count a 60-tick limit.
    #[test]
    fn frame_tick_opcode_ends_a_counted_wait_loop() {
        let data = vec![
            OP_IF,
            DST[0],
            DST[1],
            SRC[0],
            SRC[1],
            3,
            17,
            0,
            OP_WAIT,
            0x00,
            0x80,
            OP_FRAME_TICK,
            DST[0],
            DST[1],
            OP_GOTO,
            0,
            0,
            OP_END,
        ];
        let mut e = vm(data, vec![1, 60]);
        let mut steps = 0;
        while e.step() != StepResult::Done {
            e.tick(1.0 / 60.0);
            steps += 1;
            assert!(steps < 400, "loop never ended at {}", e.exec_pointer());
        }
        assert!(e.work_zone(0) >= 60);
        assert!(steps >= 30, "ended too early: {steps}");
    }

    /// The truncated frame delta adds more than 1 on a slow frame.
    #[test]
    fn frame_tick_opcode_adds_truncated_delta_ticks() {
        let mut e = vm(vec![OP_FRAME_TICK, DST[0], DST[1], OP_END], vec![]);
        e.tick(0.05);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(0), 3);
    }

    /// Operand selecting `work_zone[0]`, little-endian.
    const DST: [u8; 2] = [0x00, 0x10];
    /// Operand selecting `references[1]`, little-endian.
    const SRC: [u8; 2] = [0x01, 0x80];
    /// Filler byte for program regions a taken branch skips over.
    const POISON: u8 = 255;

    /// `work_zone[0] = references[0]`, so a test can seed the destination the
    /// arithmetic opcodes read-modify-write.
    fn seed() -> [u8; 5] {
        [OP_GET_STORE, DST[0], DST[1], 0x00, 0x80]
    }

    /// The two-operand work-slot arithmetic family, against the pseudo-code
    /// bodies in research/XiEvents/OpCodes/. These touch no host state, so a
    /// wrong result is a wrong branch in every event that loops on one.
    #[test]
    fn two_operand_arithmetic_matches_retail() {
        for (op, a, b, want) in [
            (OP_ADD, 7i32, 5i32, 12i32),
            (OP_SUB, 7, 5, 2),
            (OP_MUL, 7, 5, 35),
            (OP_DIV, 30, 5, 6),
            (OP_AND, 0b1100, 0b1010, 0b1000),
            (OP_OR, 0b1100, 0b1010, 0b1110),
            (OP_XOR, 0b1100, 0b1010, 0b0110),
            (OP_SHL, 1, 4, 16),
            (OP_SHR, 16, 4, 1),
            (OP_BIT_SET, 0b0001, 2, 0b0101),
            (OP_BIT_CLEAR, 0b0101, 2, 0b0001),
        ] {
            let mut data = seed().to_vec();
            data.extend_from_slice(&[op, DST[0], DST[1], SRC[0], SRC[1], OP_END]);
            let mut e = vm(data, vec![a as u32, b as u32]);

            assert_eq!(e.step(), StepResult::Done, "op 0x{op:02X} must reach END");
            assert_eq!(e.work_zone(0), want, "op 0x{op:02X}({a}, {b})");
        }
    }

    /// Dangruf Wadi's geyser events compute the player's arc with 0x16 and
    /// 0x17; 4096 angle units are one turn, the sine is negated, and the
    /// result truncates toward zero, so a quarter turn falls just short of the
    /// magnitude through the reference's rounded angle unit.
    #[test]
    fn sine_and_cosine_scale_the_magnitude_by_the_angle() {
        for (op, angle, magnitude, want) in [
            (OP_SIN, 512i32, 120i32, -84i32),
            (OP_SIN, 1024, 120, -119),
            (OP_SIN, 3072, 120, 119),
            (OP_COS, 0, 500, 500),
            (OP_COS, 512, 500, 353),
            (OP_COS, 2048, 500, -499),
        ] {
            let data = vec![op, DST[0], DST[1], 0x00, 0x80, SRC[0], SRC[1], OP_END];
            let mut e = vm(data, vec![angle as u32, magnitude as u32]);

            assert_eq!(e.step(), StepResult::Done);
            assert_eq!(e.work_zone(0), want, "op 0x{op:02X}({angle}, {magnitude})");
        }
    }

    /// The highest result is inclusive, and -1 leaves no result to pick from.
    #[test]
    fn random_numbers_stay_in_their_range() {
        for high in [-1i32, 0, 3, 100_000] {
            let data = vec![OP_RAND_BELOW, DST[0], DST[1], 0x00, 0x80, OP_END];
            let mut seen = std::collections::BTreeSet::new();
            for _ in 0..200 {
                let mut e = vm(data.clone(), vec![high as u32]);
                assert_eq!(e.step(), StepResult::Done);
                seen.insert(e.work_zone(0));
            }
            let top = high.clamp(0, EVENT_RAND_MAX);
            assert!(
                seen.iter().all(|v| (0..=top).contains(v)),
                "{high}: {seen:?}"
            );
            assert_eq!(seen.len() > 1, high > 0, "{high}: {seen:?}");
        }
        let mut e = vm(vec![OP_RAND, DST[0], DST[1], OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert!((0..=EVENT_RAND_MAX).contains(&e.work_zone(0)));
    }

    #[test]
    fn a_seeded_source_repeats_its_random_numbers() {
        let draws = |seed| {
            let mut data = Vec::new();
            for slot in 0..8u8 {
                data.extend_from_slice(&[OP_RAND_BELOW, slot, DST[1], 0x00, 0x80]);
            }
            data.push(OP_END);
            let mut e = vm(data, vec![999]);
            e.seed_random(seed);
            assert_eq!(e.step(), StepResult::Done);
            (0..8).map(|slot| e.work_zone(slot)).collect::<Vec<_>>()
        };
        let first = draws(7);
        assert_eq!(first, draws(7));
        assert_ne!(first, draws(8));
        assert!(first.iter().all(|v| (0..=999).contains(v)), "{first:?}");
    }

    #[test]
    fn arc_tangent_negates_its_first_operand_and_counts_4096_to_a_half_turn() {
        for (across, along, want) in [
            (0i32, 10i32, 0i32),
            (-10, 0, 2048),
            (10, 0, -2048),
            (-10, 10, 1024),
            (0, 0, 0),
        ] {
            let data = vec![OP_ATAN2, DST[0], DST[1], 0x00, 0x80, SRC[0], SRC[1], OP_END];
            let mut e = vm(data, vec![across as u32, along as u32]);
            assert_eq!(e.step(), StepResult::Done);
            assert_eq!(e.work_zone(0), want, "atan2(-{across}, {along})");
        }
    }

    #[test]
    fn point_distance_reads_two_points() {
        let mut data = vec![OP_DISTANCE_2D, DST[0], DST[1]];
        for index in 0u8..4 {
            data.extend([index, 0x80]);
        }
        data.push(OP_END);
        let mut e = vm(data, vec![1_000, (-2_000i32) as u32, 4_000, 2_001]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(0), 5_000);
    }

    /// `OP_DIV` guards on *both* operands, so a zero numerator or a zero
    /// denominator stores 0 rather than dividing
    #[test]
    fn divide_by_zero_and_of_zero_both_store_zero() {
        for (a, b) in [(0i32, 5i32), (30, 0)] {
            let mut data = seed().to_vec();
            data.extend_from_slice(&[OP_DIV, DST[0], DST[1], SRC[0], SRC[1], OP_END]);
            let mut e = vm(data, vec![a as u32, b as u32]);

            assert_eq!(e.step(), StepResult::Done);
            assert_eq!(e.work_zone(0), 0, "{a} / {b}");
        }
    }

    /// The one-operand family. `OP_INC` is the loop counter that, while it was
    /// only being skipped by width, left corpus events spinning until the
    /// opcode budget killed them.
    #[test]
    fn one_operand_arithmetic_matches_retail() {
        for (op, seed_val, want) in [
            (OP_SET_ONE, 9i32, 1i32),
            (OP_SET_ZERO, 9, 0),
            (OP_INC, 9, 10),
            (OP_DEC, 9, 8),
        ] {
            let mut data = seed().to_vec();
            data.extend_from_slice(&[op, DST[0], DST[1], OP_END]);
            let mut e = vm(data, vec![seed_val as u32]);

            assert_eq!(e.step(), StepResult::Done, "op 0x{op:02X} must reach END");
            assert_eq!(e.work_zone(0), want, "op 0x{op:02X}({seed_val})");
        }
    }

    /// `OP_SWAP` swaps the two slots rather than storing a computed value.
    #[test]
    fn endian_swap_exchanges_both_slots() {
        let data = vec![OP_SWAP, DST[0], DST[1], 0x01, 0x10, OP_END];
        let mut e = vm(data, vec![]);
        e.work_zone.lock().unwrap()[0] = 11;
        e.work_zone.lock().unwrap()[1] = 22;

        assert_eq!(e.step(), StepResult::Done);
        assert_eq!((e.work_zone(0), e.work_zone(1)), (22, 11));
    }

    /// `OP_BITARRAY_SET` addresses a bit array: operand 3 is the flat bit
    /// index, so `>> 5` picks the slot and `& 0x1F` the bit within it, and
    /// operand 5 bounds the array. The fixture drives bit 33 (slot 1, bit 1);
    /// bound 2 admits it, bound 1 does not
    /// (research/XiEvents/OpCodes/0x003C.md).
    #[test]
    fn bitarray_set_addresses_slot_and_bit() {
        for (bound, want_slot1) in [(2i32, 0b10i32), (1, 0)] {
            let data = vec![
                OP_BITARRAY_SET,
                DST[0],
                DST[1],
                0x00,
                0x80,
                0x01,
                0x80,
                OP_END,
            ];
            let mut e = vm(data, vec![33, bound as u32]);

            assert_eq!(e.step(), StepResult::Done);
            assert_eq!(e.work_zone(1), want_slot1, "bound {bound}");
            assert_eq!(e.work_zone(0), 0, "bound {bound} must not touch slot 0");
        }
    }

    /// One authored second of wait must cost a second of host clock. Before the
    /// VM had one, a whole scene's worth of cues landed in the tick the player
    /// answered and every fade snapped. The `OP_WAIT` duration goes through
    /// `getworkofs` like any operand, so it rides a Reference here.
    #[test]
    fn a_timed_wait_spends_the_time_it_authors() {
        const ONE_SECOND: u32 = WAIT_UNITS_PER_SEC as u32;
        let mut e = vm(vec![OP_WAIT, 0x00, 0x80, OP_END], vec![ONE_SECOND]);

        assert_eq!(e.step(), StepResult::Waiting);
        e.tick(0.5);
        assert_eq!(e.step(), StepResult::Waiting, "half way is still waiting");
        e.tick(0.6);
        assert_eq!(e.step(), StepResult::Waiting, "timer release yields");
        assert_eq!(e.step(), StepResult::Done);
    }

    /// Retail re-reads `WaitTime` only when it is not already counting, so a
    /// stepped-but-unexpired wait must not restart and strand the scene.
    /// Identified binary (static): FFXiMain.dll 30261102_0, 0x1C handler VA 0x100B0870.
    #[test]
    fn stepping_a_held_wait_does_not_restart_it() {
        let mut e = vm(
            vec![OP_WAIT, 0x00, 0x80, OP_END],
            vec![WAIT_UNITS_PER_SEC as u32],
        );
        assert_eq!(e.step(), StepResult::Waiting);
        for _ in 0..10 {
            e.tick(0.09);
            assert_eq!(e.step(), StepResult::Waiting);
        }
        e.tick(0.2);
        assert_eq!(e.step(), StepResult::Waiting, "timer release yields");
        assert_eq!(e.step(), StepResult::Done, "the clock accumulated");
    }

    /// Southern San d'Oria event 908 sets the zone song back before its fade in,
    /// and the reference holds the black screen on 0x9A until the music load
    /// ends (docs/music-read-wait-load-hold-20261214.json). A repeat of the
    /// same song starts no load.
    #[test]
    fn music_read_wait_holds_for_the_load_a_song_change_starts() {
        const SONG: [u8; 4] = [OP_MUSIC, 0x00, 0x00, 0x80];
        const NEXT: [u8; 4] = [OP_MUSIC, 0x00, 0x01, 0x80];
        let script = [&SONG[..], &NEXT[..], &[OP_MUSICREADWAIT, OP_END]].concat();
        let mut e = vm(script, vec![151, 107]);
        assert_eq!(e.step(), StepResult::Waiting, "the change to 107 loads");
        e.tick(1.0);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "38 frames at 30 fps is 1.27 s"
        );
        e.tick(0.3);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the load ends: step past and yield"
        );
        assert_eq!(e.step(), StepResult::Done);

        let script = [&SONG[..], &SONG[..], &[OP_MUSICREADWAIT, OP_END]].concat();
        let mut e = vm(script, vec![107]);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the same song starts no load"
        );
        assert_eq!(e.exec_pointer(), 9);
        assert_eq!(e.step(), StepResult::Done);
    }

    fn readout(state: crate::MusicState) -> crate::MusicReadout {
        let readout = crate::MusicReadout::default();
        readout.publish(state);
        readout
    }

    fn audible(slot: u8, track: u16) -> crate::MusicState {
        crate::MusicState {
            playing: true,
            slot: Some(slot),
            track: Some(track),
        }
    }

    /// Slot 0 takes the song at immediate 0, then 0x9A.
    fn song_then_wait() -> Vec<u8> {
        vec![OP_MUSIC, 0x00, 0x00, 0x80, OP_MUSICREADWAIT, OP_END]
    }

    /// A player that plays another song on the slot the script sets holds 0x9A
    /// for the load, muted or not; the same song holds nothing.
    #[test]
    fn music_read_wait_follows_the_players_song_and_slot() {
        let held = |state: crate::MusicState| {
            let mut e = vm(song_then_wait(), vec![107]);
            e.set_music_readout(readout(state));
            assert_eq!(e.step(), StepResult::Waiting);
            let waits = e.exec_pointer() == 4;
            e.tick(1.3);
            assert_eq!(
                e.step(),
                if waits {
                    StepResult::Waiting
                } else {
                    StepResult::Done
                }
            );
            waits
        };
        assert!(held(audible(0, 151)), "another song on the audible slot");
        assert!(
            held(crate::MusicState {
                playing: false,
                ..audible(0, 151)
            }),
            "the load is a clock, not the stream"
        );
        assert!(!held(audible(0, 107)), "the song already plays");
        assert!(!held(audible(1, 151)), "slot 0 is not audible");
        assert!(!held(audible(2, 151)), "battle music stays");
    }

    /// A session with no renderer installs a readout that nothing publishes.
    #[test]
    fn music_read_wait_does_not_hold_without_a_player() {
        let mut e = vm(song_then_wait(), vec![107]);
        e.set_playing_song(151);
        e.set_music_readout(crate::MusicReadout::default());
        assert_eq!(e.step(), StepResult::Waiting, "0x9A still yields once");
        assert_eq!(e.exec_pointer(), 5);
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn music_sub_b0_stores_whether_the_stream_plays() {
        let script = vec![OP_MUSIC, MUSIC_SUB_QUERY_PLAYING, 0x02, 0x00, OP_END];
        for playing in [true, false] {
            let mut e = vm(script.clone(), vec![]);
            e.set_music_readout(readout(crate::MusicState {
                playing,
                ..audible(0, 107)
            }));
            e.actor_state.lock().unwrap().work_local[2] = 7;
            assert_eq!(e.step(), StepResult::Done);
            assert_eq!(
                e.actor_state.lock().unwrap().work_local[2],
                u32::from(playing)
            );
        }
        let mut e = vm(script, vec![]);
        e.actor_state.lock().unwrap().work_local[2] = 7;
        assert_eq!(
            e.step(),
            StepResult::Done,
            "no player does not stop the event"
        );
        assert_eq!(e.actor_state.lock().unwrap().work_local[2] as i32, -1);
    }

    #[test]
    fn music_sub_b1_asks_for_a_restart() {
        let mut e = vm(vec![OP_MUSIC, MUSIC_SUB_RESTART, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.take_cues(), [EventCue::MusicRestart]);
    }

    /// A zero-length wait still yields once — retail sets RetFlag before
    /// testing the timer — so the tick cost applies at zero length too.
    /// Expiry is strictly `< 0.0` as in retail, so clearing takes a real
    /// (nonzero) slice of host clock, not the instant it was armed.
    /// Identified binary (static): FFXiMain.dll 30261102_0, 0x1C handler VA 0x100B0870.
    #[test]
    fn a_zero_length_wait_still_costs_a_tick() {
        let mut e = vm(vec![OP_WAIT, 0x00, 0x80, OP_END], vec![0]);
        assert_eq!(e.step(), StepResult::Waiting);
        e.tick(0.0);
        assert_eq!(e.step(), StepResult::Waiting, "no host clock has passed");
        e.tick(0.01);
        assert_eq!(e.step(), StepResult::Waiting, "timer release yields");
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn end_opcode_finishes() {
        let mut e = vm(vec![OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.step(), StepResult::Done);
        assert!(!e.ran_past_end(), "END is a normal finish");
        assert_eq!(e.oob_reads(), 0);
    }

    /// A non-jumping, non-yield opcode (size 1) then off the end.
    #[test]
    fn running_off_the_end_is_done_and_flagged() {
        let mut e = vm(vec![OP_CANCEL_DISARM], vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert!(e.ran_past_end(), "no END opcode was executed");
    }

    #[test]
    fn oob_operand_read_is_counted_and_yields_zero() {
        // GOTO's u16 target has only its low byte in the data; the high byte
        // is past the end and reads as 0, so the jump lands at 2 — which is
        // itself past the end, finishing the event.
        let mut e = vm(vec![OP_GOTO, 2], vec![]);
        assert_eq!(e.oob_reads(), 0);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.oob_reads(), 1);
        assert_eq!(e.exec_pointer(), 2);
        assert!(e.ran_past_end());
    }

    /// Valid scripts that end exactly on a boundary are not flagged: a full
    /// operand ending on the final byte, and END as the final byte.
    #[test]
    fn valid_script_boundaries_are_not_out_of_bounds() {
        let mut e = vm(vec![OP_GOTO, 3, 0, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.oob_reads(), 0);
        assert!(!e.ran_past_end());
        let e = vm(vec![OP_END, 0x34, 0x12], vec![]);
        assert_eq!(e.eventgetcode(1), 0x1234);
        assert_eq!(e.oob_reads(), 0);
        assert_eq!(e.eventgetcode(2), 0x12, "truncated read: bounded policy");
        assert_eq!(e.oob_reads(), 1);
    }

    #[test]
    fn goto_then_end() {
        // 0x01 jumps to offset 4 (the END), skipping a bogus byte at 3.
        let mut e = vm(vec![OP_GOTO, 4, 0, 0xFF, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 4);
    }

    #[test]
    fn reqset_family_skips_by_size_and_continues() {
        for (op, size) in [
            (OP_REQSET, 7usize),
            (OP_REQSET_CHECKED, 7),
            (OP_REQSET_PRIORITY, 7),
            (OP_REQWAIT, 6),
        ] {
            assert_eq!(
                OPCODE_META[op as usize].size as usize, size,
                "op 0x{op:02X} size drifted from research/XiEvents/OpCodes"
            );
            let mut data = vec![op];
            data.extend(std::iter::repeat_n(0u8, size - 1));
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            assert_eq!(
                e.step(),
                StepResult::Done,
                "op 0x{op:02X} should run to END"
            );
            assert_eq!(e.exec_pointer(), size, "op 0x{op:02X} advanced wrong size");
        }
    }

    /// An empty key emits no cue but still advances the full width and ends
    /// the frame, as event 821 did after each 0x5B and 0x66; a real key's cue
    /// is pinned by the dedicated tests below.
    #[test]
    fn loadextscheduler_family_advances_by_size_with_an_empty_key() {
        for op in [OP_LOADEXTSCHEDULER, OP_LOADEXTSCHEDULER2] {
            let size = OPCODE_META[op as usize].size as usize;
            assert_eq!(
                size, 15,
                "op 0x{op:02X} size drifted from research/XiEvents/OpCodes (param3=0 advance)"
            );
            let mut data = vec![op];
            data.extend(std::iter::repeat_n(0u8, size - 1));
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            assert_eq!(
                e.step(),
                StepResult::Waiting,
                "op 0x{op:02X} should end the frame"
            );
            assert_eq!(e.exec_pointer(), size, "op 0x{op:02X} advanced wrong size");
            assert_eq!(e.park(), Park::Yield);
            assert_eq!(
                e.step(),
                StepResult::Done,
                "op 0x{op:02X} should run to END on the next frame"
            );
        }
    }

    /// The bare test VM's event entity has no Type data, so an accepted Type
    /// is installed under the vm() helper's speaker index (5); the
    /// `OP_LOADEXTSCHEDULER` gate loads only for entity Type {1,2,7,8}.
    #[test]
    fn loadextscheduler_emits_ext_cue_and_advances_15() {
        /// Band 0 of the file operand: the event-motion base the VM adds.
        const FILE_OPERAND: u32 = 5;
        let mut o = REF0.to_vec();
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(b"abcd");
        let mut types = std::collections::HashMap::new();
        types.insert(5u32, 2u8);
        assert_eq!(
            cues_of_with_types(OP_LOADEXTSCHEDULER, &o, vec![FILE_OPERAND], &types),
            [EventCue::ExtScheduler {
                motion: Some(ExtSchedulerMotion::Event(event_motion_dat_id(
                    FILE_OPERAND as i32
                ))),
                actor1: ActorLookup::EVENT_ENTITY,
                actor2: ActorLookup::EVENT_ENTITY,
                key: *b"abcd",
            }]
        );
    }

    /// Zone 261 event 36 at 0x1275: `5f 03` plays `sor0` of motion 3604 on actor 17846782, which
    /// the reference shows as ady0 then adz0 at 230 s.
    #[test]
    fn subsched_case_3_plays_an_event_motion() {
        const SOR0_MOTION: u32 = 3604;
        const ACTOR: u32 = 17_846_782;
        let mut o = vec![SUBSCHED_EXT_SCHEDULER];
        o.extend_from_slice(&REF0);
        o.extend_from_slice(&ACTOR.to_le_bytes());
        o.extend_from_slice(&ACTOR.to_le_bytes());
        o.extend_from_slice(b"sor0");
        let index = ActorLookup::member(ACTOR).target_index().unwrap();
        let types = std::collections::HashMap::from([(u32::from(index), 2u8)]);
        assert_eq!(
            cues_of_with_types(OP_SUBSCHED, &o, vec![SOR0_MOTION], &types),
            [EventCue::ExtScheduler {
                motion: Some(ExtSchedulerMotion::Event(event_motion_dat_id(
                    SOR0_MOTION as i32
                ))),
                actor1: ActorLookup::member(ACTOR),
                actor2: ActorLookup::member(ACTOR),
                key: *b"sor0",
            }]
        );
    }

    /// Zone 261 event 36 at 0x2151: `5f 04` plays `slo1` of package 162 on the player.
    #[test]
    fn subsched_case_4_plays_a_motion_package() {
        const PACKAGE: u32 = 162;
        let player = ActorLookup::LOCAL_PLAYER.0.to_le_bytes();
        let mut o = vec![SUBSCHED_EXT_SCHEDULER2];
        o.extend_from_slice(&REF0);
        o.extend_from_slice(&player);
        o.extend_from_slice(&player);
        o.extend_from_slice(b"slo1");
        assert_eq!(
            cues_of(OP_SUBSCHED, &o, vec![PACKAGE]),
            [EventCue::ExtScheduler {
                motion: tpc_motion_packages(PACKAGE as i32).map(ExtSchedulerMotion::Tpc),
                actor1: ActorLookup::LOCAL_PLAYER,
                actor2: ActorLookup::LOCAL_PLAYER,
                key: *b"slo1",
            }]
        );
    }

    /// Zone 261 event 36 at 0x2345: `5f 02` stops the actions of actor 17846796 and the script
    /// runs on in the same frame.
    #[test]
    fn subsched_case_2_stops_the_actor_without_a_yield() {
        const ACTOR: u32 = 17_846_796;
        let mut data = vec![OP_SUBSCHED, SUBSCHED_KILL_LAST_ACTION];
        data.extend_from_slice(&ACTOR.to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        e.set_actor_types(&std::collections::HashMap::from([(ACTOR, 2u8)]));
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(
            e.take_cues(),
            [EventCue::ActorStopAction {
                actor: ActorLookup(ACTOR),
                key: None,
            }]
        );
    }

    /// One `5f 03` load of motion `references[0]`, with `actor` as both actors.
    fn subsched_load(actor: u32, key: FourCc) -> Vec<u8> {
        let mut data = vec![OP_SUBSCHED, SUBSCHED_EXT_SCHEDULER];
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&actor.to_le_bytes());
        data.extend_from_slice(&actor.to_le_bytes());
        data.extend_from_slice(&key);
        data
    }

    /// The Type table that lets the `5f 03` gate accept each of `actors`.
    fn subsched_types(actors: &[u32]) -> std::collections::HashMap<u32, u8> {
        actors
            .iter()
            .map(|&actor| {
                let index = ActorLookup::member(actor).target_index().unwrap();
                (u32::from(index), 2u8)
            })
            .collect()
    }

    /// Zone 261 event 36 from 0x1BB9: a `5f 03` whose motion is resident, or whose load is
    /// refused, runs the next opcode in the same update
    /// (docs/event36-clip-start-drift-analysis-implement-084c-w300-20261225.json).
    #[test]
    fn subsched_load_with_a_ready_motion_does_not_end_the_update() {
        const FRAME: f32 = 0.034;
        const FILE: u32 = 3437;
        const WAIT_UNITS: u32 = 40;
        const FIRST: u32 = 17_846_787;
        const SECOND: u32 = 17_846_796;
        let mut data = subsched_load(FIRST, *b"tou0");
        data.extend(subsched_load(SECOND, *b"tou0"));
        data.push(OP_WAIT);
        data.extend_from_slice(&REF1);
        data.extend(subsched_load(FIRST, *b"kak0"));
        data.push(OP_END);
        let mut e = vm(data, vec![FILE, WAIT_UNITS]);
        e.set_actor_types(&subsched_types(&[FIRST, SECOND]));
        let mut cues = Vec::new();
        let mut done = None;
        for update in 1..=40 {
            e.tick(FRAME);
            let result = e.step();
            for cue in e.take_cues() {
                if let EventCue::ExtScheduler { actor1, key, .. } = cue {
                    cues.push((update, actor1, key));
                }
            }
            if result == StepResult::Done {
                done = Some(update);
                break;
            }
        }
        assert_eq!(
            cues,
            [
                (1, ActorLookup::member(FIRST), *b"tou0"),
                (1, ActorLookup::member(SECOND), *b"tou0"),
                (22, ActorLookup::member(FIRST), *b"kak0"),
            ]
        );
        assert_eq!(done, Some(22));

        let mut data = subsched_load(FIRST, *b"tou0");
        data.push(OP_END);

        let mut refused = vm(data.clone(), vec![FILE]);
        assert_eq!(refused.step(), StepResult::Done);
        assert!(matches!(
            refused.take_cues()[..],
            [EventCue::ExtScheduler { motion: None, .. }]
        ));

        let motion = ExtSchedulerMotion::Event(event_motion_dat_id(FILE as i32));
        let mut late = vm(data, vec![FILE]);
        late.set_actor_types(&subsched_types(&[FIRST]));
        late.set_motion_residency(MotionResidency::Resident(Default::default()));
        for _ in 0..3 {
            assert_eq!(late.step(), StepResult::Waiting);
        }
        late.set_motion_residency(MotionResidency::Resident([motion].into()));
        assert_eq!(late.step(), StepResult::Done);
        assert!(matches!(
            late.take_cues()[..],
            [EventCue::ExtScheduler { .. }]
        ));
    }

    /// 0x5B and 0x66 end the update after a ready load, and a `5f 03` whose motion is not
    /// resident holds at the op.
    #[test]
    fn subsched_load_change_keeps_the_other_loads_yield_and_the_motion_hold() {
        const FILE: u32 = 3437;
        const ACTOR: u32 = 17_846_787;
        for (op, actor) in [
            (OP_LOADEXTSCHEDULER, ACTOR),
            (OP_LOADEXTSCHEDULER2, ActorLookup::LOCAL_PLAYER.0),
        ] {
            let mut data = vec![op];
            data.extend_from_slice(&REF0);
            data.extend_from_slice(&actor.to_le_bytes());
            data.extend_from_slice(&actor.to_le_bytes());
            data.extend_from_slice(b"tou0");
            data.push(OP_END);
            let mut e = vm(data, vec![FILE]);
            e.set_actor_types(&subsched_types(&[ACTOR]));
            assert_eq!(e.step(), StepResult::Waiting, "op 0x{op:02X}");
            assert_eq!(e.park(), Park::Yield, "op 0x{op:02X}");
            assert!(
                matches!(e.take_cues()[..], [EventCue::ExtScheduler { .. }]),
                "op 0x{op:02X}"
            );
            assert_eq!(e.step(), StepResult::Done, "op 0x{op:02X}");
        }

        let motion = ExtSchedulerMotion::Event(event_motion_dat_id(FILE as i32));
        let mut data = subsched_load(ACTOR, *b"tou0");
        let width = data.len();
        data.push(OP_END);
        let mut e = vm(data, vec![FILE]);
        e.set_actor_types(&subsched_types(&[ACTOR]));
        e.set_motion_residency(MotionResidency::Resident(Default::default()));
        for _ in 0..2 {
            assert_eq!(e.step(), StepResult::Waiting);
            assert_eq!(e.exec_pointer(), 0, "the load holds at the op");
            assert_eq!(e.park(), Park::Yield);
            assert_eq!(e.take_motion_requests(), [motion]);
            assert!(e.take_cues().is_empty());
        }
        e.set_motion_residency(MotionResidency::Resident([motion].into()));
        e.step();
        assert_eq!(e.exec_pointer(), width);
        assert!(matches!(e.take_cues()[..], [EventCue::ExtScheduler { .. }]));
    }

    /// Actor 17846786 of zone 261 runs `ac 01` with value 1 at 0x00DD and with value 0 at
    /// 0x00E2. Its reference pose is `btl0` between the two.
    #[test]
    fn statusset_case_1_writes_the_event_status() {
        for (operand, value) in [([0x01, 0x80], 1), ([0x00, 0x80], 0)] {
            let mut o = vec![STATUSSET_EVENT_STATUS];
            o.extend_from_slice(&operand);
            assert_eq!(
                cues_of(OP_STATUSSET, &o, vec![0, 1]),
                [EventCue::Mount {
                    target: ActorLookup::EVENT_ENTITY,
                    status_event: value,
                    mount_id: None,
                }]
            );
        }
        assert!(cues_of(OP_STATUSSET, &[0, 0x01, 0x80], vec![0, 1]).is_empty());
    }

    #[test]
    fn loadextscheduler2_maps_the_tpc_package_to_its_band_ids() {
        /// The Sandy scene's Tpc package.
        const PACKAGE: u32 = 20;
        let mut o = REF0.to_vec();
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(b"abcd");
        assert_eq!(
            cues_of(OP_LOADEXTSCHEDULER2, &o, vec![PACKAGE]),
            [EventCue::ExtScheduler {
                motion: Some(ExtSchedulerMotion::Tpc(TpcMotionPackages {
                    a: 32_732,
                    b_set: 32_802,
                    b_clear: 32_872,
                })),
                actor1: ActorLookup::EVENT_ENTITY,
                actor2: ActorLookup::EVENT_ENTITY,
                key: *b"abcd",
            }]
        );
    }

    #[test]
    fn loadextscheduler2_out_of_range_package_carries_no_motion() {
        /// A package at the range limit: the gate loads nothing.
        const PACKAGE: u32 = TPC_PACKAGE_OUT_OF_RANGE;
        let mut o = REF0.to_vec();
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(b"abcd");
        assert_eq!(
            cues_of(OP_LOADEXTSCHEDULER2, &o, vec![PACKAGE]),
            [EventCue::ExtScheduler {
                motion: None,
                actor1: ActorLookup::EVENT_ENTITY,
                actor2: ActorLookup::EVENT_ENTITY,
                key: *b"abcd",
            }]
        );
    }

    #[test]
    fn loadextscheduler_with_xxxx_key_emits_no_cue() {
        let mut o = REF0.to_vec();
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        for key in [b"xxxx", b"\0\0\0\0"] {
            let mut ops = o.clone();
            ops.extend_from_slice(key);
            assert!(
                cues_of(OP_LOADEXTSCHEDULER, &ops, vec![5]).is_empty(),
                "key {key:?} must not stage a motion"
            );
        }
    }

    /// The `OP_LOADEXTSCHEDULER` gate: ReadEventMotionRes loads only for entity
    /// Type {1,2,7,8}. One accepted and one refused Type, pinned on the cue and
    /// on the same-batch hold a following `OP_WAITSCHEDULOR` parks on; the
    /// Types install under the vm() helper's speaker index.
    #[test]
    fn loadextscheduler_gates_on_the_entity_type() {
        const FILE_OPERAND: u32 = 5;
        let mut o = REF0.to_vec();
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(b"abcd");
        let types = |t: u8| {
            let mut m = std::collections::HashMap::new();
            m.insert(5u32, t);
            m
        };
        assert_eq!(
            cues_of_with_types(OP_LOADEXTSCHEDULER, &o, vec![FILE_OPERAND], &types(2)),
            [EventCue::ExtScheduler {
                motion: Some(ExtSchedulerMotion::Event(event_motion_dat_id(
                    FILE_OPERAND as i32
                ))),
                actor1: ActorLookup::EVENT_ENTITY,
                actor2: ActorLookup::EVENT_ENTITY,
                key: *b"abcd",
            }]
        );
        assert!(
            wait_after_loader_parks(OP_LOADEXTSCHEDULER, &o, &types(2)),
            "an accepted load must arm the same-batch hold"
        );
        assert_eq!(
            cues_of_with_types(OP_LOADEXTSCHEDULER, &o, vec![FILE_OPERAND], &types(0)),
            [refused_start_cue()],
            "a refused Type starts the key on the actor's own resources"
        );
        assert!(
            !wait_after_loader_parks(OP_LOADEXTSCHEDULER, &o, &types(0)),
            "a refused load must arm no hold"
        );
    }

    fn refused_start_cue() -> EventCue {
        EventCue::ExtScheduler {
            motion: None,
            actor1: ActorLookup::EVENT_ENTITY,
            actor2: ActorLookup::EVENT_ENTITY,
            key: *b"abcd",
        }
    }

    /// A refused Type has nothing to load, so a host that still loads does not hold it, and a
    /// host with no loader never holds an accepted one.
    #[test]
    fn a_refused_or_loaderless_load_does_not_wait() {
        for (op, refused) in [(OP_LOADEXTSCHEDULER, 0u8), (OP_LOADEXTSCHEDULER2, 2u8)] {
            let mut data = vec![op];
            data.extend_from_slice(&REF0);
            data.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
            data.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
            data.extend_from_slice(b"abcd");
            data.push(OP_END);
            let mut e = vm(data.clone(), vec![5]);
            e.set_actor_types(&std::collections::HashMap::from([(5u32, refused)]));
            e.set_motion_residency(MotionResidency::Resident(Default::default()));
            assert_eq!(e.step(), StepResult::Waiting, "op 0x{op:02X}");
            assert_eq!(e.exec_pointer(), 15, "op 0x{op:02X}");
            assert!(e.take_motion_requests().is_empty(), "op 0x{op:02X}");
            assert_eq!(e.take_cues(), [refused_start_cue()], "op 0x{op:02X}");

            let accepted = if op == OP_LOADEXTSCHEDULER { 2 } else { 6 };
            let mut e = vm(data, vec![5]);
            e.set_actor_types(&std::collections::HashMap::from([(5u32, accepted)]));
            assert_eq!(e.step(), StepResult::Waiting, "op 0x{op:02X}");
            assert_eq!(e.exec_pointer(), 15, "op 0x{op:02X}");
        }
    }

    /// An actor that no table holds is Type 0. 0x5B refuses it and does not wait; 0x66 admits
    /// it and holds only until the loader reports the package resident.
    #[test]
    fn a_load_on_an_unknown_actor_cannot_hold_forever() {
        const ACTOR: u32 = 17_846_787;
        const PACKAGE: u32 = 20;
        let program = |op: u8| {
            let mut data = vec![op];
            data.extend_from_slice(&REF0);
            data.extend_from_slice(&ACTOR.to_le_bytes());
            data.extend_from_slice(&ACTOR.to_le_bytes());
            data.extend_from_slice(b"abcd");
            data.push(OP_END);
            data
        };
        let mut e = vm(program(OP_LOADEXTSCHEDULER), vec![PACKAGE]);
        e.set_motion_residency(MotionResidency::Resident(Default::default()));
        e.step();
        assert_eq!(e.exec_pointer(), 15);

        let motion =
            ExtSchedulerMotion::Tpc(tpc_motion_packages(PACKAGE as i32).expect("in range"));
        let mut e = vm(program(OP_LOADEXTSCHEDULER2), vec![PACKAGE]);
        e.set_motion_residency(MotionResidency::Resident(Default::default()));
        e.step();
        assert_eq!(e.exec_pointer(), 0);
        assert_eq!(e.take_motion_requests(), [motion]);
        e.set_motion_residency(MotionResidency::Resident([motion].into()));
        e.step();
        assert_eq!(e.exec_pointer(), 15);
    }

    /// A load whose motion the host reports not resident holds at the op,
    /// asks the host for the motion, and sends no cue until it advances.
    #[test]
    fn loadextscheduler_holds_until_the_host_reports_the_motion_resident() {
        const FILE_OPERAND: u32 = 5;
        let motion = ExtSchedulerMotion::Event(event_motion_dat_id(FILE_OPERAND as i32));
        let mut data = vec![OP_LOADEXTSCHEDULER];
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        data.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        data.extend_from_slice(b"abcd");
        data.push(OP_END);
        let mut e = vm(data, vec![FILE_OPERAND]);
        e.set_actor_types(&std::collections::HashMap::from([(5u32, 2u8)]));
        e.set_motion_residency(MotionResidency::Resident(Default::default()));
        for _ in 0..2 {
            assert_eq!(e.step(), StepResult::Waiting);
            assert_eq!(e.exec_pointer(), 0, "the load holds at the op");
            assert_eq!(e.park(), Park::Yield);
            assert_eq!(e.take_motion_requests(), [motion]);
            assert!(
                e.take_cues().is_empty(),
                "no action before the motion is resident"
            );
        }
        e.set_motion_residency(MotionResidency::Resident([motion].into()));
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 15);
        assert!(e.take_motion_requests().is_empty());
        assert!(matches!(e.take_cues()[..], [EventCue::ExtScheduler { .. }]));
    }

    /// The `OP_LOADEXTSCHEDULER2` gate: ReadTpcEventMotionRes loads only for
    /// entity Type {0,1,6}; the Types install under the vm() helper's speaker
    /// index.
    #[test]
    fn loadextscheduler2_gates_on_the_entity_type() {
        const PACKAGE: u32 = 20;
        let mut o = REF0.to_vec();
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(b"abcd");
        let types = |t: u8| {
            let mut m = std::collections::HashMap::new();
            m.insert(5u32, t);
            m
        };
        assert_eq!(
            cues_of_with_types(OP_LOADEXTSCHEDULER2, &o, vec![PACKAGE], &types(6)),
            [EventCue::ExtScheduler {
                motion: Some(ExtSchedulerMotion::Tpc(TpcMotionPackages {
                    a: 32_732,
                    b_set: 32_802,
                    b_clear: 32_872,
                })),
                actor1: ActorLookup::EVENT_ENTITY,
                actor2: ActorLookup::EVENT_ENTITY,
                key: *b"abcd",
            }]
        );
        assert!(
            wait_after_loader_parks(OP_LOADEXTSCHEDULER2, &o, &types(6)),
            "an accepted load must arm the same-batch hold"
        );
        assert_eq!(
            cues_of_with_types(OP_LOADEXTSCHEDULER2, &o, vec![PACKAGE], &types(2)),
            [refused_start_cue()],
            "a refused Type starts the key on the actor's own resources"
        );
        assert!(
            !wait_after_loader_parks(OP_LOADEXTSCHEDULER2, &o, &types(2)),
            "a refused load must arm no hold"
        );
    }

    /// GOTO to its own offset: the tightest loop the bytecode can express.
    /// GOTO is implemented, so this must report as a spin, not as work to do,
    /// and it stays stopped on the next tick.
    #[test]
    fn a_script_that_loops_forever_stops_instead_of_hanging() {
        let mut e = vm(vec![OP_GOTO, 0x00, 0x00], vec![]);
        assert_eq!(e.step(), StepResult::Spun(OP_GOTO));
        assert_eq!(e.step(), StepResult::Done);
    }

    /// Sizes are load-bearing: a wrong width lands mid-instruction. With no
    /// host-armed hold the wait advances immediately; the hold path is pinned
    /// by the dedicated tests below.
    #[test]
    fn scheduler_wait_family_falls_through_without_a_hold() {
        for (op, size) in [
            (OP_WAITSCHEDULOR, 13usize),
            (OP_WAITMAPSCHEDULOR, 13),
            (OP_WAITLOADSCHEDULER, 15),
        ] {
            assert_eq!(
                OPCODE_META[op as usize].size as usize, size,
                "op 0x{op:02X} size drifted from research/XiEvents/OpCodes"
            );
            let mut data = vec![op];
            data.extend(std::iter::repeat_n(0u8, size - 1));
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            assert_eq!(
                e.step(),
                StepResult::Done,
                "op 0x{op:02X} should run to END"
            );
            assert_eq!(e.exec_pointer(), size, "op 0x{op:02X} advanced wrong size");
        }
    }

    #[test]
    fn waitloadsched_twin_falls_through_without_a_hold() {
        for op in [
            OP_WAITLOADSCHED_TWIN_A0,
            OP_WAITLOADSCHED_TWIN_A2,
            OP_WAITLOADSCHED_TWIN_BC,
            OP_WAITLOADSCHED_TWIN_C6,
            OP_WAITLOADSCHED_TWIN_CE,
            OP_WAITLOADSCHED_TWIN_D1,
            OP_WAITLOADSCHED_TWIN_D6,
        ] {
            assert_eq!(
                OPCODE_META[op as usize].size as usize, 15,
                "op 0x{op:02X} size drifted from research/XiEvents/OpCodes"
            );
            let mut data = vec![op];
            data.extend(std::iter::repeat_n(0u8, 14));
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            assert_eq!(
                e.step(),
                StepResult::Done,
                "op 0x{op:02X} should run to END"
            );
            assert_eq!(e.exec_pointer(), 15, "op 0x{op:02X} advanced wrong size");
        }
    }

    #[test]
    fn waitloadsched_twin_parks_on_the_actors_hold() {
        /// A literal server id with no References entry: it resolves to itself.
        const ACTOR: u32 = 0x010E_6032;
        let key: [u8; 4] = *b"abcd";
        for op in [
            OP_WAITLOADSCHED_TWIN_A0,
            OP_WAITLOADSCHED_TWIN_A2,
            OP_WAITLOADSCHED_TWIN_D1,
        ] {
            let mut data = vec![op];
            data.extend(std::iter::repeat_n(0u8, 2));
            data.extend_from_slice(&ACTOR.to_le_bytes());
            data.extend_from_slice(&0u32.to_le_bytes());
            data.extend_from_slice(&key);
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            e.hold_action(ActorLookup(ACTOR), key, WAIT_UNITS_PER_SEC);
            assert_eq!(
                e.step(),
                StepResult::Waiting,
                "op 0x{op:02X} parks on its hold"
            );
            e.tick(1.1);
            e.tick(0.0);
            assert_eq!(
                e.step(),
                StepResult::Done,
                "op 0x{op:02X} falls through after expiry"
            );
            assert_eq!(e.exec_pointer(), 15);
        }
    }

    #[test]
    fn actor_nop_advances_before_yielding() {
        let mut data = vec![OP_ACTOR_NOP];
        data.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the deprecated yield holds the frame"
        );
        assert_eq!(e.exec_pointer(), 5);
        assert_eq!(e.park(), Park::Yield);
        assert_eq!(e.step(), StepResult::Done, "the next dispatch runs past it");
        assert_eq!(e.exec_pointer(), 5);
        assert!(e.take_cues().is_empty());
    }

    /// 0x98 yields while the zone is reading data; this VM starts no zone
    /// read, so it takes the one-byte advance
    /// (research/XiEvents/OpCodes/0x0098.md).
    #[test]
    fn zone_read_yield_advances_past_itself() {
        let mut e = vm(vec![OP_ZONE_READ_YIELD, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 1);
    }

    #[test]
    fn anim_yield_parks_while_the_event_entity_animates() {
        let key: [u8; 4] = *b"abcd";
        let program = || vm(vec![OP_ANIM_YIELD, OP_END], vec![]);
        let mut e = program();
        assert_eq!(
            e.step(),
            StepResult::Done,
            "no animation: the yield falls through"
        );
        assert_eq!(e.exec_pointer(), 1);
        let mut e = program();
        e.hold_action(ActorLookup::EVENT_ENTITY, key, WAIT_UNITS_PER_SEC);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "a running animation parks the yield"
        );
        e.tick(1.1);
        e.tick(0.0);
        assert_eq!(e.step(), StepResult::Done, "an expired hold falls through");
    }

    /// The zone 101 Logging Point event 901 shape: 0x6E plays reference 0
    /// (emote 40, logging) on the player, then 0x99 waits on the player until
    /// the host releases the routine's hold.
    #[test]
    fn gathering_emote_plays_on_the_player_and_waits_for_its_routine() {
        const LOGGING_EMOTE: u32 = 40;
        let player = ActorLookup(0x7FFF_FFF0);
        let mut data = vec![OP_EMOT];
        data.extend_from_slice(&player.0.to_le_bytes());
        data.extend_from_slice(&REF0);
        data.push(OP_ANIMWAIT);
        data.extend_from_slice(&player.0.to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![LOGGING_EMOTE, 1021]);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "0x99 sees the emote this pass started"
        );
        assert_eq!(
            e.take_cues(),
            [EventCue::Emote {
                actor: player,
                emote_id: LOGGING_EMOTE as u16,
                param: 0,
            }]
        );
        e.hold_action_pending(player, EMOTE_ANIMATION_KEY);
        assert_eq!(e.step(), StepResult::Waiting, "the host's hold parks 0x99");
        e.release_action_hold(player, EMOTE_ANIMATION_KEY);
        assert_eq!(
            e.step(),
            StepResult::Done,
            "the routine's end releases 0x99"
        );
    }

    /// Zone 261 event 36 at 404 s: the player's file routine slo1 still runs when 0x6E plays the
    /// wave. The wait at 0x99 is for the emote alone
    /// (docs/event-emote-wait-rule-implement-084c-w256-20261225.json).
    #[test]
    fn animwait_ignores_another_routine_of_the_actor() {
        const WAVE: u32 = 8;
        const FILE_ROUTINE: FourCc = *b"slo1";
        let player = ActorLookup(0x7FFF_FFF0);
        let mut data = vec![OP_EMOT];
        data.extend_from_slice(&player.0.to_le_bytes());
        data.extend_from_slice(&REF0);
        data.push(OP_ANIMWAIT);
        data.extend_from_slice(&player.0.to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![WAVE]);
        e.hold_action_pending(player, FILE_ROUTINE);
        assert_eq!(e.step(), StepResult::Waiting, "the emote has yet to start");
        e.take_cues();
        e.hold_action_pending(player, EMOTE_ANIMATION_KEY);
        assert_eq!(e.step(), StepResult::Waiting, "the emote holds 0x99");
        e.release_action_hold(player, EMOTE_ANIMATION_KEY);
        assert_eq!(
            e.step(),
            StepResult::Done,
            "the file routine still runs, and 0x99 does not wait for it"
        );
    }

    /// A second 0x6E on an actor whose emote still holds it yields until the hold is gone.
    #[test]
    fn a_second_emote_waits_for_the_first() {
        const WAVE: u32 = 8;
        let player = ActorLookup(0x7FFF_FFF0);
        let mut data = vec![];
        for _ in 0..2 {
            data.push(OP_EMOT);
            data.extend_from_slice(&player.0.to_le_bytes());
            data.extend_from_slice(&REF0);
        }
        data.push(OP_END);
        let mut e = vm(data, vec![WAVE]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.take_cues().len(), 1, "only the first emote has started");
        e.hold_action_pending(player, EMOTE_ANIMATION_KEY);
        assert_eq!(e.step(), StepResult::Waiting);
        e.release_action_hold(player, EMOTE_ANIMATION_KEY);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.take_cues().len(), 1);
    }

    /// 0x63 yields on the event entity's busy animation slot, then advances with no cue.
    #[test]
    fn playanim_waits_for_the_event_entitys_emote() {
        let size = OPCODE_META[OP_PLAYANIM as usize].size as usize;
        let mut data = vec![OP_PLAYANIM];
        data.resize(size, 0);
        data.push(OP_END);
        let mut event = vm(data, vec![]);
        event.hold_action_pending(ActorLookup::EVENT_ENTITY, EMOTE_ANIMATION_KEY);
        assert_eq!(event.step(), StepResult::Waiting);
        event.release_action_hold(ActorLookup::EVENT_ENTITY, EMOTE_ANIMATION_KEY);
        assert_eq!(event.step(), StepResult::Done);
        assert!(event.take_cues().is_empty());
    }

    #[test]
    fn emote_on_an_unpublished_actor_plays_nothing_and_does_not_wait() {
        let mut data = vec![OP_EMOT];
        data.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        data.extend_from_slice(&REF0);
        data.push(OP_ANIMWAIT);
        data.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![40]);
        assert_eq!(e.step(), StepResult::Done);
        assert!(e.take_cues().is_empty());
    }

    #[test]
    fn yield_forever_parks_without_advancing() {
        let mut e = vm(vec![OP_YIELD_FOREVER, OP_END], vec![]);
        for frame in 0..3 {
            assert_eq!(
                e.step(),
                StepResult::Waiting,
                "frame {frame}: the deprecated yield never advances"
            );
            assert_eq!(e.exec_pointer(), 0, "frame {frame}: the pointer holds");
            e.tick(1.0 / 60.0);
        }
    }

    /// The liveness classification: one program per Park variant, the input
    /// the host's stall check reads between steps.
    #[test]
    fn park_classifies_each_yield_state() {
        let mut e = vm(vec![OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(
            e.park(),
            Park::EventCompletion,
            "a retired task still awaits event completion"
        );

        let mut e = vm(vec![OP_MESSAGE, 0x00, 0x80, OP_MESWAIT, OP_END], vec![100]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.take_message_publications().len(), 1);
        assert_eq!(
            e.park(),
            Park::Frame,
            "a displayed frame waits on the player"
        );

        let mut e = vm(vec![OP_WAIT, 0x28, 0x01, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.park(), Park::TimedWait, "a timed wait has units left");

        let mut e = vm(
            vec![
                OP_WAITSCHEDULOR,
                0xF8,
                0xFF,
                0xFF,
                0x7F,
                0,
                0,
                0,
                0,
                b'm',
                b'a',
                b'i',
                b'n',
                OP_END,
            ],
            vec![],
        );
        e.hold_action_pending(ActorLookup::EVENT_ENTITY, *b"main");
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.park(),
            Park::Hold,
            "a pending hold is the host's to release"
        );

        // Case 0 sends the tag and runs into its case-1 poll, which yields
        // until the s2c ack (research/XiEvents/OpCodes/0x0043.md).
        let mut e = vm(vec![OP_SENDTAG, 0x00, OP_SENDTAG, 0x01, OP_END], vec![]);
        assert!(matches!(e.step(), StepResult::AwaitServerAck(_)));
        assert_eq!(
            e.park(),
            Park::ServerAck,
            "a pending tag waits on the s2c ack"
        );

        let mut e = vm(vec![OP_YIELD_FOREVER, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.park(),
            Park::Dead,
            "a yield with nothing armed moves on no clock"
        );
    }

    /// force_cancel ends the event from the host side: a VM parked on each
    /// Park variant reports Cancelled from the next step, and reads as
    /// un-parked after.
    #[test]
    fn force_cancel_reports_cancelled_from_every_park() {
        let programs = [
            (vec![OP_END], vec![]),
            (vec![OP_MESSAGE, 0x00, 0x80, OP_MESWAIT, OP_END], vec![100]),
            (vec![OP_WAIT, 0x28, 0x01, OP_END], vec![]),
            (vec![OP_YIELD_FOREVER, OP_END], vec![]),
            (vec![OP_SENDTAG, 0x00, OP_SENDTAG, 0x01, OP_END], vec![]),
        ];
        for (data, references) in programs {
            let mut e = vm(data, references);
            e.step();
            e.force_cancel();
            assert_eq!(
                e.step(),
                StepResult::Cancelled,
                "the force-cancelled VM ends cancelled"
            );
            assert_eq!(e.park(), Park::None, "a cancelled VM is not parked");
        }
        // The Hold variant needs its hold armed before the step.
        let mut e = vm(
            vec![
                OP_WAITSCHEDULOR,
                0xF8,
                0xFF,
                0xFF,
                0x7F,
                0,
                0,
                0,
                0,
                b'm',
                b'a',
                b'i',
                b'n',
                OP_END,
            ],
            vec![],
        );
        e.hold_action_pending(ActorLookup::EVENT_ENTITY, *b"main");
        e.step();
        e.force_cancel();
        assert_eq!(e.step(), StepResult::Cancelled);
    }

    #[test]
    fn entity_valid_branches_on_the_pool() {
        let program = |references: Vec<u32>| {
            let mut data = vec![OP_ENTITY_VALID];
            data.extend_from_slice(&REF0);
            data.extend_from_slice(&8u16.to_le_bytes());
            data.extend_from_slice(&[OP_WAIT, 0x01, 0x80]);
            data.push(OP_END);
            (data, references)
        };
        let (data, references) = program(vec![NPC]);
        let mut e = vm(data, references);
        e.set_actor_types(&bridge_types(NPC));
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "a published entity runs on past the opcode into the wait"
        );
        let (data, references) = program(vec![0x0100_9999]);
        let mut e = vm(data, references);
        assert_eq!(
            e.step(),
            StepResult::Done,
            "an unpublished entity takes the else-target"
        );
        assert_eq!(e.exec_pointer(), 8);
        let (data, references) = program(vec![NPC + (LOOKUP_TARGET_INDEX_MASK + 1)]);
        let mut e = vm(data, references);
        e.set_actor_types(&bridge_types(NPC));
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 8);
        let (data, references) = program(vec![ActorLookup::EVENT_ENTITY.0]);
        let mut e = vm(data, references);
        e.set_actor_types(&bridge_types(NPC));
        assert_eq!(
            e.step(),
            StepResult::Done,
            "a reserved selector names no pool entry"
        );
    }

    /// 0xC1 emits the stop-all for a resolved actor and parks one frame; an
    /// actor retail's GetActorIndex would drop emits nothing but still parks
    /// (research/XiEvents/OpCodes/0x00C1.md).
    /// Partial contract: docs/reference-citation-events-vm3-contracts.json.
    #[test]
    fn kill_last_action_stops_the_resolved_actor_and_yields() {
        let program = |actor: u32| {
            let mut data = vec![OP_KILL_LAST_ACTION];
            data.extend_from_slice(&actor.to_le_bytes());
            data.push(OP_END);
            data
        };
        let mut e = vm(program(NPC), vec![]);
        e.set_actor_types(&bridge_types(NPC));
        assert_eq!(e.step(), StepResult::Waiting, "the kill yields its frame");
        assert_eq!(
            e.take_cues(),
            vec![EventCue::ActorStopAction {
                actor: ActorLookup(NPC),
                key: None,
            }]
        );
        e.tick(1.0 / 60.0);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 5);
        let mut e = vm(program(0x0100_9999), vec![]);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "an unresolved actor still yields"
        );
        assert!(
            e.take_cues().is_empty(),
            "an actor retail would drop emits nothing"
        );
        e.tick(1.0 / 60.0);
        assert_eq!(e.step(), StepResult::Done);
    }

    /// `OP_MAPSCHEDULOR` starts the zone-level routine (kuluu resolves the key
    /// out of the current zone's own model DAT); the key sits at @9 like the
    /// WAIT family's, and both actors ride along for the host
    /// (research/XiEvents/OpCodes/0x002D.md).
    #[test]
    fn opcode_60_case_2_starts_the_zone_routine() {
        let key: [u8; 4] = *b"abcd";
        let mut data = vec![OP_SUB60, SUB60_ZONE_ROUTINE];
        data.extend_from_slice(&key);
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 6);
        assert_eq!(
            e.take_cues(),
            vec![EventCue::ZoneScheduler {
                key,
                actor1: ActorLookup::EVENT_ENTITY,
                actor2: ActorLookup::EVENT_ENTITY,
            }]
        );
    }

    /// The work string is empty at the start of an event.
    #[test]
    fn string_compare_runs_on_or_jumps_by_its_mode() {
        const JUMP: u16 = 24;
        for (mode, text, runs_on) in [
            (0, "", true),
            (0, "open", false),
            (1, "", false),
            (1, "open", true),
            (2, "", false),
        ] {
            let mut data = vec![OP_STRINGOPS, STRING_COMPARE, 0, 0, mode];
            let mut inline = [0u8; 16];
            inline[..text.len()].copy_from_slice(text.as_bytes());
            data.extend_from_slice(&inline);
            data.extend_from_slice(&JUMP.to_le_bytes());
            data.extend_from_slice(&[OP_END, OP_END]);
            let mut e = vm(data, vec![]);
            assert_eq!(e.step(), StepResult::Done);
            let end = if runs_on {
                STRING_COMPARE_SIZE
            } else {
                JUMP.into()
            };
            assert_eq!(e.exec_pointer(), end, "mode {mode}, text {text:?}");
        }
    }

    #[test]
    fn mapschedulor_emits_the_zone_routine_cue() {
        /// A literal server id with no References entry: it resolves to itself.
        const ACTOR1: u32 = 0x010E_6032;
        let key: [u8; 4] = *b"abcd";
        let mut data = vec![OP_MAPSCHEDULOR];
        data.extend_from_slice(&ACTOR1.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&key);
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 13);
        assert_eq!(
            e.take_cues(),
            vec![EventCue::ZoneScheduler {
                key,
                actor1: ActorLookup(ACTOR1),
                actor2: ActorLookup(0),
            }]
        );
    }

    #[test]
    fn waitmapschedulor_parks_on_the_zone_hold() {
        let key: [u8; 4] = *b"abcd";
        let program = || {
            let mut data = vec![OP_WAITMAPSCHEDULOR];
            data.extend_from_slice(&0u32.to_le_bytes());
            data.extend_from_slice(&0u32.to_le_bytes());
            data.extend_from_slice(&key);
            data.push(OP_END);
            vm(data, vec![])
        };
        let mut e = program();
        assert_eq!(
            e.step(),
            StepResult::Done,
            "no zone hold: the wait falls through"
        );
        let mut e = program();
        e.hold_action(ActorLookup::ZONE, key, WAIT_UNITS_PER_SEC);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the zone hold parks the wait"
        );
        e.tick(1.1);
        e.tick(0.0);
        assert_eq!(
            e.step(),
            StepResult::Done,
            "an expired hold falls through to END"
        );
    }

    /// The same-batch bridge parks the wait until the host arms the hold from
    /// the drained cue; the armed hold then takes over from the bridge.
    #[test]
    fn mapschedulor_and_its_wait_in_one_batch_bridge_until_the_cues_drain() {
        let key: [u8; 4] = *b"abcd";
        let mut data = vec![OP_MAPSCHEDULOR];
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&key);
        data.push(OP_WAITMAPSCHEDULOR);
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&key);
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the wait parks on the zone routine its own loader just started"
        );
        assert_eq!(e.take_cues().len(), 1);
        e.hold_action(ActorLookup::ZONE, key, WAIT_UNITS_PER_SEC);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the armed hold keeps the wait parked"
        );
    }

    #[test]
    fn waitschedulor_holds_while_action_runs_then_falls_through() {
        /// A literal server id with no References entry: it resolves to itself.
        const ACTOR: u32 = 0x010E_6032;
        let key: [u8; 4] = *b"abcd";
        let mut data = vec![OP_WAITSCHEDULOR];
        data.extend_from_slice(&ACTOR.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&key);
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        e.hold_action(ActorLookup(ACTOR), key, WAIT_UNITS_PER_SEC);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "an armed hold parks the wait"
        );
        e.tick(0.5);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "half a second in still holds"
        );
        e.tick(0.6);
        e.tick(0.0);
        assert_eq!(
            e.step(),
            StepResult::Done,
            "an expired hold falls through to END"
        );
    }

    /// No hold armed: the wait advances immediately instead of parking.
    #[test]
    fn waitschedulor_with_no_hold_falls_through() {
        const ACTOR: u32 = 0x010E_6032;
        let key: [u8; 4] = *b"abcd";
        let mut data = vec![OP_WAITSCHEDULOR];
        data.extend_from_slice(&ACTOR.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&key);
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Done);
    }

    fn waitschedulor_program(actor: u32, key: [u8; 4]) -> Vec<u8> {
        let mut data = vec![OP_WAITSCHEDULOR];
        data.extend_from_slice(&actor.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&key);
        data.push(OP_END);
        data
    }

    /// The pending hold has no length: no amount of host clock releases it;
    /// only the renderer's finish report does.
    #[test]
    fn waitschedulor_parks_on_a_pending_hold_until_the_renderer_reports() {
        /// A literal server id with no References entry: it resolves to itself.
        const ACTOR: u32 = 0x010E_6032;
        let key: [u8; 4] = *b"kue0";
        let mut e = vm(waitschedulor_program(ACTOR, key), vec![]);
        e.hold_action_pending(ActorLookup(ACTOR), key);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "a pending 0x2C hold parks the wait"
        );
        e.tick(3600.0);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the pending hold does not decay on the VM's clock"
        );
        e.release_action_hold(ActorLookup(ACTOR), key);
        assert_eq!(
            e.step(),
            StepResult::Done,
            "the renderer's finish report releases the hold"
        );
    }

    /// A stray report (the routine was stopped or the event ended) must not
    /// panic or touch a timed hold for the same pair.
    #[test]
    fn release_action_hold_is_a_noop_when_nothing_is_pending() {
        const ACTOR: u32 = 0x010E_6032;
        let key: [u8; 4] = *b"abcd";
        let mut e = vm(waitschedulor_program(ACTOR, key), vec![]);
        e.release_action_hold(ActorLookup(ACTOR), key);
        e.hold_action(ActorLookup(ACTOR), key, WAIT_UNITS_PER_SEC);
        e.release_action_hold(ActorLookup(ACTOR), key);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the timed hold survives a stray release"
        );
    }

    #[test]
    fn a_timed_hold_supersedes_a_pending_hold_for_the_same_pair() {
        const ACTOR: u32 = 0x010E_6032;
        let key: [u8; 4] = *b"abcd";
        let mut e = vm(waitschedulor_program(ACTOR, key), vec![]);
        e.hold_action_pending(ActorLookup(ACTOR), key);
        e.hold_action(ActorLookup(ACTOR), key, WAIT_UNITS_PER_SEC);
        e.tick(1.1);
        e.tick(0.0);
        assert_eq!(
            e.step(),
            StepResult::Done,
            "last-arm-wins: the timed hold expired and nothing pending remains"
        );
    }

    #[test]
    fn a_pending_hold_supersedes_a_timed_hold_for_the_same_pair() {
        const ACTOR: u32 = 0x010E_6032;
        let key: [u8; 4] = *b"abcd";
        let mut e = vm(waitschedulor_program(ACTOR, key), vec![]);
        e.hold_action(ActorLookup(ACTOR), key, WAIT_UNITS_PER_SEC);
        e.hold_action_pending(ActorLookup(ACTOR), key);
        e.tick(1.1);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "last-arm-wins: only the pending hold remains"
        );
        e.release_action_hold(ActorLookup(ACTOR), key);
        assert_eq!(e.step(), StepResult::Done);
    }

    fn turncheck_program(actor: u32) -> Vec<u8> {
        let mut data = vec![OP_TURNCHECK];
        data.extend_from_slice(&actor.to_le_bytes());
        data.push(OP_END);
        data
    }

    #[test]
    fn turncheck_holds_while_the_host_reports_a_turn() {
        const ACTOR: u32 = 0x010E_6102;
        let mut e = vm(turncheck_program(ACTOR), vec![]);
        e.set_actor_types(&std::collections::HashMap::from([(ACTOR, 0)]));
        e.hold_action_pending(ActorLookup(ACTOR), TURN_HOLD_KEY);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer, 0, "0x76 holds in place");
        e.tick(3600.0);
        assert_eq!(e.step(), StepResult::Waiting, "no clock releases it");
        e.release_action_hold(ActorLookup(ACTOR), TURN_HOLD_KEY);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer, LOADWAIT_SIZE);
    }

    #[test]
    fn turnwait_holds_while_the_event_entity_turns() {
        let mut e = vm(vec![OP_TURNWAIT, OP_END], vec![]);
        e.hold_action_pending(ActorLookup::EVENT_ENTITY, TURN_HOLD_KEY);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer, 0, "0x70 holds in place");
        e.release_action_hold(ActorLookup::EVENT_ENTITY, TURN_HOLD_KEY);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer, 1);
    }

    #[test]
    fn turnwait_ignores_the_turn_of_another_actor() {
        const ACTOR: u32 = 0x010E_6102;
        let mut e = vm(vec![OP_TURNWAIT, OP_END], vec![]);
        e.set_actor_types(&std::collections::HashMap::from([(ACTOR, 0)]));
        e.hold_action_pending(ActorLookup(ACTOR), TURN_HOLD_KEY);
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn turncheck_passes_an_actor_that_does_not_turn() {
        const ACTOR: u32 = 0x010E_6102;
        let mut e = vm(turncheck_program(ACTOR), vec![]);
        e.set_actor_types(&std::collections::HashMap::from([(ACTOR, 0)]));
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn turncheck_passes_an_actor_that_does_not_resolve() {
        const ACTOR: u32 = 0x010E_6102;
        let mut e = vm(turncheck_program(ACTOR), vec![]);
        e.hold_action_pending(ActorLookup(ACTOR), TURN_HOLD_KEY);
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn turncheck_holds_for_the_yaw_of_the_same_pass() {
        const ACTOR: u32 = 0x010E_6102;
        let mut data = vec![OP_YAW];
        data.extend_from_slice(&ACTOR.to_le_bytes());
        data.extend_from_slice(&REF0);
        data.extend(turncheck_program(ACTOR));
        let mut e = vm(data, vec![2700]);
        e.set_actor_types(&std::collections::HashMap::from([(ACTOR, 0)]));
        assert_eq!(e.step(), StepResult::Waiting);
    }

    #[test]
    fn a_cancelled_event_ends_a_turn_check() {
        const ACTOR: u32 = 0x010E_6102;
        let mut e = vm(turncheck_program(ACTOR), vec![]);
        e.set_actor_types(&std::collections::HashMap::from([(ACTOR, 0)]));
        e.hold_action_pending(ActorLookup(ACTOR), TURN_HOLD_KEY);
        assert_eq!(e.step(), StepResult::Waiting);
        e.force_cancel();
        assert_eq!(e.step(), StepResult::Cancelled);
    }

    #[test]
    fn a_turn_hold_is_no_animation_of_the_event_entity() {
        let mut e = vm(vec![OP_ANIM_YIELD, OP_END], vec![]);
        e.hold_action_pending(ActorLookup::EVENT_ENTITY, TURN_HOLD_KEY);
        assert_eq!(e.step(), StepResult::Done);
    }

    fn loadextscheduler_then_wait_program(actor: u32, key: [u8; 4]) -> Vec<u8> {
        let mut data = vec![OP_LOADEXTSCHEDULER];
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&actor.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&key);
        data.push(OP_WAITSCHEDULOR);
        data.extend_from_slice(&actor.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&key);
        data.push(OP_END);
        data
    }

    /// The `OP_LOADEXTSCHEDULER` gate's accepted Type for the bridge tests'
    /// literal actor, installed under the target index retail's GetActorIndex
    /// resolves it to.
    /// Partial contract: docs/reference-citation-events-vm2-contracts.json.
    fn bridge_types(actor: u32) -> std::collections::HashMap<u32, u8> {
        let mut m = std::collections::HashMap::new();
        m.insert(actor, 2u8);
        m.insert(actor & LOOKUP_TARGET_INDEX_MASK, 2u8);
        m
    }

    /// The 0x5B and its 0x53 run in two request tasks of one block, so the
    /// host arms the motion hold on the root VM only. The master must stay
    /// parked on the 0x53 task until the renderer's release reaches the task.
    #[test]
    fn a_wait_in_a_request_task_holds_on_a_motion_another_task_started() {
        const ACTOR: u32 = NPC_SERVER_ID;
        let key: [u8; 4] = *b"sel3";
        let mut loader = vec![OP_LOADEXTSCHEDULER];
        loader.extend_from_slice(&REF0);
        loader.extend_from_slice(&ACTOR.to_le_bytes());
        loader.extend_from_slice(&0u32.to_le_bytes());
        loader.extend_from_slice(&key);
        loader.push(OP_END);
        let mut waiter = vec![OP_WAITSCHEDULOR];
        waiter.extend_from_slice(&ACTOR.to_le_bytes());
        waiter.extend_from_slice(&0u32.to_le_bytes());
        waiter.extend_from_slice(&key);
        waiter.push(OP_END);
        let mut npc = loader.clone();
        npc.extend_from_slice(&waiter);
        let mut master = vec![OP_REQSET_PRIORITY];
        master.extend_from_slice(&reqset_operands(0, ACTOR, 1));
        master.push(OP_REQSET_PRIORITY);
        master.extend_from_slice(&reqset_operands(0, ACTOR, 2));
        master.extend_from_slice(&[OP_EVENTHIDE, 1]);
        master.extend_from_slice(&ACTOR.to_le_bytes());
        master.push(OP_END);
        let mut dat = ffxi_dat::event_dat::EventDat {
            blocks: vec![block(master.clone(), vec![])],
        };
        dat.blocks.push(EventBlock {
            actor: ACTOR,
            event_ids: vec![7; 3],
            event_offsets: vec![0, 0, loader.len() as u16],
            references: vec![5],
            event_data: npc,
        });
        let mut e = vm(master, vec![]);
        e.attach_scene(
            std::sync::Arc::new(dat),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        e.set_actor_types(&bridge_types(ACTOR));
        let drain = |e: &mut EventVm| {
            let mut hide = false;
            for cue in e.take_cues() {
                match cue {
                    EventCue::ExtScheduler { actor1, key, .. } => {
                        e.hold_action_pending(actor1, key)
                    }
                    EventCue::ActorHide { .. } => hide = true,
                    _ => {}
                }
            }
            hide
        };
        let mut hidden = false;
        for _ in 0..12 {
            e.step();
            hidden |= drain(&mut e);
        }
        assert!(
            !hidden,
            "the master ran on while the motion was still playing"
        );
        e.release_action_hold(ActorLookup(ACTOR), key);
        for _ in 0..12 {
            e.step();
            hidden |= drain(&mut e);
        }
        assert!(hidden, "the master resumes once the motion releases");
    }

    #[test]
    fn loadextscheduler_and_its_wait_in_one_batch_bridge_until_the_cues_drain() {
        /// A literal server id with no References entry: it resolves to itself.
        const ACTOR: u32 = 0x010E_6032;
        let key: [u8; 4] = *b"abcd";
        let mut e = vm(loadextscheduler_then_wait_program(ACTOR, key), vec![5]);
        e.set_actor_types(&bridge_types(ACTOR));
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the wait parks on the action its own loader just started"
        );
        assert_eq!(e.take_cues().len(), 1);
        assert_eq!(
            e.step(),
            StepResult::Done,
            "draining without a confirming hold spends the bridge; the wait falls through"
        );
    }

    /// The host arms the hold from the drained cue; it takes over from the
    /// bridge.
    #[test]
    fn loadextscheduler_bridge_hands_off_to_the_host_armed_hold() {
        const ACTOR: u32 = 0x010E_6032;
        let key: [u8; 4] = *b"abcd";
        let mut e = vm(loadextscheduler_then_wait_program(ACTOR, key), vec![5]);
        e.set_actor_types(&bridge_types(ACTOR));
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.take_cues().len(), 1);
        e.hold_action(ActorLookup(ACTOR), key, WAIT_UNITS_PER_SEC);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the armed hold keeps the wait parked"
        );
        e.tick(1.1);
        e.tick(0.0);
        assert_eq!(
            e.step(),
            StepResult::Done,
            "an expired hold falls through to END"
        );
    }

    /// `OP_WAITLOADSCHEDULER` layout: file @1, actor1 @3, actor2 @7, key @11.
    #[test]
    fn waitloadscheduler_reads_actor_at_3_and_key_at_11() {
        const ACTOR: u32 = 0x010E_6032;
        let key: [u8; 4] = *b"abcd";
        let mut data = vec![OP_WAITLOADSCHEDULER];
        data.extend_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(&ACTOR.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&key);
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        e.hold_action(ActorLookup(ACTOR), key, WAIT_UNITS_PER_SEC);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "0x55 must read actor @3 and key @11"
        );
    }

    #[test]
    fn a_timed_hold_releases_the_update_after_its_wait_reaches_zero() {
        const ACTOR: u32 = 0x010E_6032;
        let key: [u8; 4] = *b"abcd";
        for (dt, units, advances_on) in [
            (0.034_f32, 60.0, 31),
            (1.0 / 15.0, 60.0, 16),
            (1.0 / 60.0, 60.0, 61),
            (0.034, 30.0, 16),
        ] {
            let mut data = vec![OP_WAITLOADSCHEDULER];
            data.extend_from_slice(&0u16.to_le_bytes());
            data.extend_from_slice(&ACTOR.to_le_bytes());
            data.extend_from_slice(&0u32.to_le_bytes());
            data.extend_from_slice(&key);
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            e.hold_action(ActorLookup(ACTOR), key, units);
            assert_eq!(e.step(), StepResult::Waiting);
            let mut updates = 1;
            loop {
                e.tick(dt);
                if e.step() == StepResult::Done {
                    break;
                }
                updates += 1;
                assert!(updates < 200, "the hold never released at dt {dt}");
            }
            assert_eq!(updates, advances_on, "dt {dt} units {units}");
        }
    }

    #[test]
    fn scheduler_load_folds_a_file_of_900_into_the_top_band() {
        let mut data = vec![OP_LOADEVENTSCHEDULER2, 0x00, 0x80];
        data.extend_from_slice(&[0; 8]);
        data.extend_from_slice(b"abcd");
        data.extend_from_slice(&[0x01, 0x80, OP_END]);
        let mut e = vm(data, vec![900, 0]);
        e.step();
        let cues = e.take_cues();
        assert!(
            matches!(cues[..], [EventCue::Scheduler { dat_id, .. }] if dat_id == 30704 + 900 + 77797),
            "{cues:?}"
        );
    }

    /// 0x9F starts a routine and 0xA2 waits for it in the same pass.
    #[test]
    fn a_9f_load_holds_the_following_a2_wait() {
        const ACTOR: u32 = 0x010E_6032;
        let operands = |op: u8| {
            let mut data = vec![op];
            data.extend_from_slice(&[0x00, 0x80]);
            data.extend_from_slice(&ACTOR.to_le_bytes());
            data.extend_from_slice(&ACTOR.to_le_bytes());
            data.extend_from_slice(b"abcd");
            data
        };
        let mut data = operands(OP_SCHED_TWIN_9F);
        data.extend_from_slice(&[0x01, 0x80]);
        data.extend(operands(OP_WAITLOADSCHED_TWIN_A2));
        data.push(OP_END);
        let mut e = vm(data, vec![0, 0]);
        assert_eq!(e.step(), StepResult::Waiting);
    }

    /// A `OP_MESSAGE` whose ref index selects References[0] (900), then
    /// `OP_MESWAIT`, END.
    #[test]
    fn message_then_meswait_yields_then_resumes() {
        let mut e = vm(vec![OP_MESSAGE, 0x00, 0x80, OP_MESWAIT, OP_END], vec![900]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.take_message_publications(),
            [EventMessage {
                narration: false,
                message_id: 900,
                speaker_index: Some(5),
                params: vec![],
                position: MessagePosition::default(),
            }]
        );
        // Still parked on MESWAIT until dismissed: retail yields every tick
        // with the open flag up, so a re-step reports Waiting rather than an
        // ack that would dismiss the displayed frame
        // (research/XiEvents/OpCodes/0x0023.md).
        // Contract observed (static): docs/reference-citation-events-vm2-contracts.json.
        assert_eq!(e.step(), StepResult::Waiting);
        e.dismiss_message();
        assert_eq!(e.step(), StepResult::Done);
    }

    /// Event 1037's shape: `0x93` opens the item card for p2 before the
    /// message wait, and a later `0x93` with reference 1 (0) closes it
    /// (docs/event-opcode-witness-runsheet-survey-131d-w245-20261206.md).
    #[test]
    fn item_card_opens_before_the_message_wait_and_closes_on_zero() {
        let data = vec![
            OP_ITEM_CARD,
            0x04,
            0x10,
            OP_MESSAGE,
            0x00,
            0x80,
            OP_MESWAIT,
            OP_ITEM_CARD,
            0x01,
            0x80,
            OP_END,
        ];
        let mut e = EventVm::start_at(&block(data, vec![900, 0]), 0, 5, vec![10018, 10019, 10022]);
        assert_eq!(e.item_card(), None);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.item_card(), Some(10022), "p2 opens the card");
        assert_eq!(e.take_message_publications().len(), 1);
        e.dismiss_message();
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.item_card(), None, "reference 1 = 0 closes the card");
    }

    /// Event 6003's close operand `93 00 80` is reference 0; its value 0
    /// closes the card (docs/voidwatch-6003-params-20261203.md).
    /// 0x71 sub 0x20 resolves the tabula item and six extdata dwords and opens
    /// the view; sub 0x21 closes it (Shopfront event 20001).
    #[test]
    fn maze_view_opens_with_resolved_operands_and_closes() {
        let mut data = vec![OP_MENU, 0x20];
        for i in 0u8..7 {
            data.extend([i, 0x80]);
        }
        data.extend([OP_MESSAGE, 0x07, 0x80, OP_MESWAIT, OP_MENU, 0x21]);
        data.extend([OP_MESSAGE, 0x07, 0x80, OP_MESWAIT, OP_END]);
        let references = vec![28672, 0x0100_0201, 0, 0, 0, 0, 0, 0];
        let mut e = vm(data, references);
        assert_eq!(e.step(), StepResult::Waiting);
        let view = e.maze_view().expect("the view is open at the message");
        assert_eq!(view.item, 28672);
        assert_eq!(view.exdata[..4], [0x01, 0x02, 0x00, 0x01]);
        assert_eq!(view.exdata[4..], [0; 20]);
        e.dismiss_message();
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.maze_view(), None);
    }

    #[test]
    fn item_card_high_byte_0x80_is_a_reference_index() {
        let data = vec![
            OP_ITEM_CARD,
            0x02,
            0x80,
            OP_MESSAGE,
            0x00,
            0x80,
            OP_MESWAIT,
            OP_ITEM_CARD,
            0x00,
            0x80,
            OP_END,
        ];
        // Reference 2 is the item; reference 0 is 0.
        let mut e = EventVm::start_at(&block(data, vec![0, 0, 11856]), 0, 5, vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.item_card(), Some(11856));
        e.dismiss_message();
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.item_card(), None);
    }

    /// The event end closes the card when the script leaves it open.
    #[test]
    fn item_card_closes_at_event_end() {
        let data = vec![
            OP_ITEM_CARD,
            0x04,
            0x10,
            OP_MESSAGE,
            0x00,
            0x80,
            OP_MESWAIT,
            OP_END,
        ];
        let mut e = EventVm::start_at(&block(data, vec![900]), 0, 5, vec![10018, 10019, 10022]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.item_card(), Some(10022));
        e.dismiss_message();
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.item_card(), None);
    }

    /// 0xCC cases 0, 1 and 3 share the 0x93 card: the work operand at +2
    /// names the item id, and 0 closes the card
    /// (docs/limbus-furnace-event-params-20261203.md).
    #[test]
    fn iteminfo_cases_open_and_close_the_shared_item_card() {
        let data = vec![
            OP_ITEMINFO,
            0x01,
            0x04,
            0x10,
            0,
            0,
            0,
            0,
            0,
            0,
            OP_MESSAGE,
            0x00,
            0x80,
            OP_MESWAIT,
            OP_ITEMINFO,
            0x03,
            0x01,
            0x80,
            0,
            0,
            0,
            0,
            0,
            0,
            OP_END,
        ];
        let mut e = EventVm::start_at(&block(data, vec![900, 0]), 0, 5, vec![10018, 10019, 10014]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.item_card(), Some(10014), "0xCC case 1 opens the card");
        e.dismiss_message();
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.item_card(), None, "0xCC case 3 with item 0 closes it");
    }

    /// 0xCC case 0x20 shows the page of a key item, runs on without a wait, and closes on 0.
    #[test]
    fn iteminfo_case_0x20_shows_and_closes_a_key_item_page() {
        let data = vec![
            OP_ITEMINFO,
            ITEMINFO_KEY_ITEM,
            0x00,
            0x80,
            OP_ITEMINFO,
            ITEMINFO_KEY_ITEM,
            0x01,
            0x80,
            OP_END,
        ];
        let mut e = vm(data, vec![2842, 0]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(
            e.take_cues(),
            [
                EventCue::KeyItemView { id: Some(2842) },
                EventCue::KeyItemView { id: None },
            ]
        );
        assert_eq!(e.item_card(), None, "the item card is another window");
    }

    /// `0x93` is a three-byte instruction: opcode and one work operand.
    #[test]
    fn item_card_advances_three_bytes() {
        let data = vec![OP_ITEM_CARD, 0x04, 0x10, OP_END];
        let mut e = EventVm::start_at(&block(data, vec![]), 0, 5, vec![10018, 10019, 10022]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 3);
    }

    /// The trigger packet's num[8] rides along on both yield kinds.
    #[test]
    fn params_flow_through_message_and_choice() {
        let params = vec![7, -1, 42];
        let data = vec![
            OP_MESSAGE,
            0x00,
            0x80,
            OP_MESWAIT,
            OP_QUERY,
            0x00,
            0x80,
            0x01,
            0x80,
            0x00,
            0x00,
            OP_QUERYWAIT,
            OP_END,
        ];
        let mut e = EventVm::start_at(&block(data, vec![900, 0]), 0, 5, params.clone());
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.take_message_publications(),
            [EventMessage {
                narration: false,
                message_id: 900,
                speaker_index: Some(5),
                params: params.clone(),
                position: MessagePosition::default(),
            }]
        );
        e.dismiss_message();
        assert_eq!(
            e.step(),
            StepResult::AwaitChoice(EventChoice {
                message_id: 900,
                speaker_index: 5,
                default_index: 0,
                params,
                hide_mask: 0,
                map_preview: false,
                map_rows: vec![],
                item_rows: vec![],
            })
        );
    }

    #[test]
    fn message_id_from_work_local_zero_until_set() {
        // ref index 5 (a WorkLocal slot, unset) -> message_id 0.
        let mut e = vm(vec![OP_MESSAGE, 5, 0, OP_MESWAIT, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.take_message_publications(),
            [EventMessage {
                narration: false,
                message_id: 0,
                speaker_index: Some(5),
                params: vec![],
                position: MessagePosition::default(),
            }]
        );
    }

    /// Case 1 jumps to target when references[0] equals references[0]. Layout:
    /// [0] = `OP_IF`, [1..3] = v1 (ref index 0), [3..5] = v2 (ref index 0),
    /// [5] = kind 1, [6..8] = val3 = 9 (absolute into EventData), [8] = a
    /// filler byte the jump skips, [9] = END.
    #[test]
    fn if_equal_case1_branches_to_target() {
        let data = vec![OP_IF, 0, 128, 0, 128, 1, 9, 0, POISON, OP_END];
        let mut e = vm(data, vec![42]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 9);
    }

    /// The taken-branch target is absolute into EventData, not relative to the
    /// IF: with the IF at 5 and val3 = 20, retail lands on 20; a relative read
    /// would land on 25, past this program's END. Layout: [0..5] WZ[0] =
    /// ref[0] (=5); [5..13] IF case 1 (jump when equal), v1 = WZ[0], v2 =
    /// ref[1] (=5), val3 = 20; [13..20) filler; [20..23] WZ[2] = 1; [23] END.
    /// Contract observed (static): docs/reference-citation-events-vm3-contracts.json.
    #[test]
    fn if_taken_branch_target_is_absolute_into_event_data() {
        let mut data = seed().to_vec();
        data.extend_from_slice(&[OP_IF, DST[0], DST[1], SRC[0], SRC[1], 1, 20, 0]);
        data.extend_from_slice(&[POISON; 7]);
        data.extend_from_slice(&[OP_SET_ONE, 0x02, 0x10]);
        data.push(OP_END);
        let mut e = vm(data, vec![5, 5]);

        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 23, "must land on END past the SET_ONE");
        assert_eq!(
            e.work_zone(2),
            1,
            "the absolute target's instruction must run"
        );
    }

    #[test]
    fn if_equal_case1_falls_through_when_unequal() {
        // references[0]=1 vs references[1]=2 -> not equal -> fall through (+8) to END at 8.
        let data = vec![OP_IF, 0x00, 0x80, 0x01, 0x80, 0x01, 0xFF, 0x00, OP_END];
        let mut e = vm(data, vec![1, 2]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 8);
    }

    #[test]
    fn call_stack_capacity_preserves_state_and_wraps_saved_returns() {
        for pc in [3, 0x7fff, 0xffff] {
            for depth in 0..=JUMP_STACK_LEN {
                let mut data = vec![OP_YIELD_FOREVER; pc + 3];
                data[pc..pc + 3].copy_from_slice(&[OP_JUMP, 0, 0]);
                let mut e = vm(data, vec![]);
                e.exec_pointer = pc;
                e.actor_state.lock().unwrap().jump_index = depth;
                e.actor_state.lock().unwrap().jump_table =
                    std::array::from_fn(|i| 0x1230 + i as u16);
                let saved = e.actor_state.lock().unwrap().jump_table;
                assert_eq!(e.step(), StepResult::Waiting);
                assert!(!e.finished);
                if depth == JUMP_STACK_LEN {
                    assert_eq!(e.exec_pointer, pc);
                    assert_eq!(e.actor_state.lock().unwrap().jump_index, depth);
                    assert_eq!(e.actor_state.lock().unwrap().jump_table, saved);
                    assert_eq!(e.park(), Park::CallStackFull);
                    assert!(e.is_waiting());
                    for _ in 0..10 {
                        e.tick(1.0);
                        assert_eq!(e.step(), StepResult::Waiting);
                        assert_eq!(e.exec_pointer, pc);
                        assert_eq!(e.actor_state.lock().unwrap().jump_index, depth);
                        assert_eq!(e.actor_state.lock().unwrap().jump_table, saved);
                        assert!(e.take_cues().is_empty());
                        assert_eq!(e.park(), Park::CallStackFull);
                    }
                    e.force_cancel();
                    assert_eq!(e.step(), StepResult::Cancelled);
                    assert_eq!(e.park(), Park::None);
                } else {
                    assert_eq!(e.exec_pointer, 0);
                    assert_eq!(e.actor_state.lock().unwrap().jump_index, depth + 1);
                    assert_eq!(
                        e.actor_state.lock().unwrap().jump_table[depth],
                        (pc + 3) as u16
                    );
                    assert_eq!(
                        &e.actor_state.lock().unwrap().jump_table[..depth],
                        &saved[..depth]
                    );
                    assert_eq!(e.park(), Park::Dead);
                }
            }
        }
    }

    fn nested_calls(count: usize) -> Vec<u8> {
        let mut data = Vec::new();
        for i in 0..count {
            data.push(OP_JUMP);
            data.extend_from_slice(&((i + 1) as u16 * 4).to_le_bytes());
            data.push(if i == 0 { OP_END } else { OP_RETURN });
        }
        data.push(OP_RETURN);
        data
    }

    #[test]
    fn eight_nested_calls_return_but_the_ninth_yields() {
        for count in 1..=JUMP_STACK_LEN {
            let mut e = vm(nested_calls(count), vec![]);
            assert_eq!(e.step(), StepResult::Done);
            assert_eq!(e.actor_state.lock().unwrap().jump_index, 0);
            assert_eq!(e.exec_pointer, 3);
        }
        let mut e = vm(nested_calls(JUMP_STACK_LEN + 1), vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer, 32);
        assert_eq!(e.actor_state.lock().unwrap().jump_index, 8);
        assert_eq!(e.park(), Park::CallStackFull);
    }

    #[test]
    fn full_stack_child_survives_while_siblings_finish() {
        use ffxi_dat::event_dat::EventDat;
        use std::sync::Arc;
        let mut full = block(nested_calls(9), vec![]);
        full.actor = NPC_SERVER_ID;
        let mut sibling = block(vec![OP_WAIT, REF0[0], REF0[1], OP_END], vec![60]);
        sibling.actor = NPC_SERVER_ID + 1;
        let dat = Arc::new(EventDat {
            blocks: vec![block(vec![OP_END], vec![]), full, sibling],
        });
        let mut e = vm(vec![OP_END], vec![]);
        e.attach_scene(
            dat.clone(),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            Default::default(),
        );
        for owner in &dat.blocks[1..] {
            e.spawn_owner(owner, 0);
        }
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.park(), Park::Hold);
        e.tick(2.0);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.park(), Park::Hold);
        for _ in 0..10 {
            assert_eq!(e.step(), StepResult::Waiting);
            assert_eq!(e.park(), Park::CallStackFull);
            assert!(e.scene_waiting());
        }
        e.force_cancel();
        assert_eq!(e.step(), StepResult::Cancelled);
        assert_eq!(e.park(), Park::None);
    }

    #[test]
    fn request_waits_preserve_a_full_stack_child() {
        use ffxi_dat::event_dat::EventDat;
        use std::sync::Arc;
        for opcode in [0x29, 0x2A] {
            let mut child = block(nested_calls(9), vec![]);
            child.actor = NPC_SERVER_ID;
            child.event_ids.push(7);
            child.event_offsets.push(0);
            let dat = Arc::new(EventDat {
                blocks: vec![child],
            });
            let mut data = vec![opcode, 16];
            data.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
            if opcode == 0x29 {
                data.push(1);
            }
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            e.attach_scene(
                dat.clone(),
                ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
                Default::default(),
            );
            if opcode == 0x2A {
                e.spawn_owner(&dat.blocks[0], 0);
            }
            for _ in 0..10 {
                assert_eq!(e.step(), StepResult::Waiting);
            }
            assert_eq!(e.park(), Park::CallStackFull);
            assert!(!e.finished);
        }
    }

    #[test]
    fn full_stack_child_does_not_hide_an_unrelated_dead_master() {
        use ffxi_dat::event_dat::EventDat;
        use std::sync::Arc;
        let mut child = block(nested_calls(9), vec![]);
        child.actor = NPC_SERVER_ID;
        let dat = Arc::new(EventDat {
            blocks: vec![child.clone()],
        });
        let mut e = vm(vec![OP_YIELD_FOREVER], vec![]);
        e.attach_scene(
            dat,
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            Default::default(),
        );
        e.spawn_owner(&child, 0);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.park(), Park::Hold);
    }

    #[test]
    fn jump_and_return() {
        // 0x1A jump to subroutine at 6, which is 0x1B return -> back to offset 3 -> END.
        let data = vec![OP_JUMP, 0x06, 0x00, OP_END, 0xFF, 0xFF, OP_RETURN];
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 3);
    }

    /// 0x82 RANGE_RECT hit-tests the event entity's tracked position against the
    /// zone range rect named by the u32 at +1: a hit advances 7, a miss (outside
    /// the box, or no rect) jumps to the u16 at +5
    /// (research/XiEvents/OpCodes/0x0082.md).
    #[test]
    fn range_rect_hit_tests_the_event_entity() {
        use ffxi_dat::datid::DatId;
        use ffxi_dat::zone_interaction::ZoneInteraction;
        fn box_rect(source: [u8; 4]) -> ZoneInteraction {
            ZoneInteraction {
                position: [0.0, 0.0, 0.0],
                rect_class: 0,
                orientation: [0.0, 0.0, 0.0],
                size: [10.0, 10.0, 10.0],
                source_id: DatId(source),
                dest_id: None,
                param: 0,
                terrain_flags: 0,
                map_id: 0,
                elevator_bottom_y: 0.0,
                elevator_top_y: 0.0,
            }
        }
        let source: [u8; 4] = *b"test";
        let rect_id = u32::from_le_bytes(source);
        let rects = std::sync::Arc::new(vec![box_rect(source)]);

        let mut data = vec![OP_RANGE_RECT];
        data.extend_from_slice(&rect_id.to_le_bytes());
        data.extend_from_slice(&10u16.to_le_bytes());
        data.push(OP_END);
        data.push(0xFF);
        data.push(0xFF);
        data.push(OP_END);
        let dat = std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
            blocks: vec![block(vec![OP_END], vec![])],
        });

        let mut e = vm(data.clone(), vec![]);
        e.set_zone_rects(rects.clone());
        e.attach_scene(
            dat.clone(),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition {
                x: 0,
                y: 0,
                z: 0,
                heading: 0,
            },
        );
        assert_eq!(e.step(), StepResult::Idle);
        assert_eq!(e.exec_pointer(), 7, "a hit advances 7");

        let mut e = vm(data.clone(), vec![]);
        e.set_zone_rects(rects.clone());
        e.attach_scene(
            dat.clone(),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition {
                x: 6000,
                y: 0,
                z: 0,
                heading: 0,
            },
        );
        assert_eq!(e.step(), StepResult::Idle);
        assert_eq!(e.exec_pointer(), 10, "a miss jumps to the u16 at +5");

        let mut e = vm(data.clone(), vec![]);
        e.attach_scene(
            dat.clone(),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition {
                x: 0,
                y: 0,
                z: 0,
                heading: 0,
            },
        );
        assert_eq!(e.step(), StepResult::Idle);
        assert_eq!(e.exec_pointer(), 10, "no rect table misses");

        let mut asymmetric = box_rect(source);
        asymmetric.position = [1.0, 2.0, 30.0];
        asymmetric.size = [1.0; 3];
        for owner in [ffxi_dat::event_dat::ZONE_PLAYER_ACTOR, NPC_SERVER_ID] {
            let mut e = vm(data.clone(), vec![]);
            e.set_zone_rects(Arc::new(vec![asymmetric]));
            let position = crate::vm::scene::EventPosition {
                x: 1000,
                y: 2000,
                z: 30000,
                heading: 0,
            };
            e.set_entity_positions(&std::collections::HashMap::from([(
                NPC_SERVER_ID,
                position,
            )]));
            e.attach_scene(
                dat.clone(),
                owner,
                if owner == NPC_SERVER_ID {
                    crate::vm::scene::EventPosition::default()
                } else {
                    position
                },
            );
            assert_eq!(e.step(), StepResult::Idle);
            assert_eq!(
                e.exec_pointer(),
                7,
                "owner {owner}: native height and north must not swap"
            );
        }
    }

    /// With no host loader and no actors, each op takes its plain advance. The width
    /// is load-bearing: a wrong one lands the VM inside the next instruction.
    #[test]
    fn actor_early_exit_opcodes_skip_by_size_and_continue() {
        for (op, size) in [
            (OP_LOADWAIT, LOADWAIT_SIZE),
            (OP_TURNCHECK, LOADWAIT_SIZE),
            (OP_TRANSPAR, TRANSPAR_SIZE),
            (OP_MUSICREADWAIT, YIELD_SIZE),
            (OP_YIELD, YIELD_SIZE),
        ] {
            assert_eq!(
                OPCODE_META[op as usize].size as usize, size,
                "op 0x{op:02X} size drifted from research/XiEvents/OpCodes"
            );
            let mut data = vec![op];
            data.extend(std::iter::repeat_n(0u8, size - 1));
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            if matches!(op, OP_MUSICREADWAIT | OP_YIELD) {
                assert_eq!(e.step(), StepResult::Waiting, "op 0x{op:02X} yields");
                assert_eq!(e.exec_pointer(), size, "op 0x{op:02X} steps past first");
            }
            assert_eq!(
                e.step(),
                StepResult::Done,
                "op 0x{op:02X} should run to END"
            );
            assert_eq!(e.exec_pointer(), size, "op 0x{op:02X} advanced wrong size");
        }
    }

    /// 0x75 case 0 opens the sub-area its operand reads and takes 4 bytes;
    /// the case 1 poll after it takes 2 and opens nothing.
    #[test]
    fn load_room_opens_the_sub_area_its_operand_reads() {
        let mut data = vec![OP_LOADROOM, 0x00];
        data.extend_from_slice(&0x8001u16.to_le_bytes());
        data.extend_from_slice(&[OP_LOADROOM, 0x01, OP_END]);
        let mut event = vm(data, vec![0, 329]);
        assert_eq!(event.step(), StepResult::Done);
        assert_eq!(event.exec_pointer(), 6);
        assert_eq!(
            event.take_cues(),
            [EventCue::SceneSubArea { sub_area: 329 }]
        );
    }

    /// The case 2 that follows the open and its poll reports the same id once.
    #[test]
    fn load_room_case_2_reports_the_opened_sub_area() {
        let mut data = vec![OP_LOADROOM, 0x00];
        data.extend_from_slice(&0x8001u16.to_le_bytes());
        data.extend_from_slice(&[OP_LOADROOM, 0x01, OP_LOADROOM, 0x02, OP_END]);
        let mut event = vm(data, vec![0, 329]);
        assert_eq!(event.step(), StepResult::Done);
        assert_eq!(
            event.take_cues(),
            [
                EventCue::SceneSubArea { sub_area: 329 },
                EventCue::SceneSubAreaReport { sub_area: 329 }
            ]
        );
    }

    /// 0x6C fades its actor and does not park the script: the Ancestry Moogle
    /// "Display translucently" row writes 48 over 30 frames.
    #[test]
    fn transparency_emits_its_fade_without_wait() {
        let mut data = vec![OP_TRANSPAR];
        data.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&REF1);
        data.push(OP_END);
        let mut event = vm(data, vec![48, 30]);
        assert_eq!(event.step(), StepResult::Done);
        assert_eq!(
            event.take_cues(),
            [EventCue::Transpar {
                actor: ActorLookup(NPC_SERVER_ID),
                end_alpha: 48,
                duration_frames: 30,
            }]
        );
    }

    /// 0x3E BITTEST program: bit index from References[1], work word named by
    /// `word_operand`, branch target `target`.
    fn bit_test_program(word_operand: [u8; 2], target: u8) -> Vec<u8> {
        let mut data = vec![OP_BITTEST];
        data.extend_from_slice(&word_operand);
        data.extend_from_slice(&[0x01, 0x80]); // bit index: References[1]
        data.extend_from_slice(&[target, 0x00]);
        data
    }

    #[test]
    fn op_3e_bit_test_takes_the_set_branch() {
        // WorkLocal[10] = References[0] = 1, then test its bit 0 (References[1]).
        let mut data = vec![OP_GET_STORE, 0x0A, 0x00, 0x00, 0x80];
        data.extend_from_slice(&bit_test_program([0x0A, 0x00], 13));
        data.push(OP_END); // 12: the set branch
        data.push(0xFF); // 13: the clear branch must not run
        let mut e = vm(data, vec![1, 0]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 12);
    }

    #[test]
    fn op_3e_bit_test_jumps_when_clear() {
        // WorkLocal[10] is unset, so bit 0 is clear and the u16 target is taken.
        let mut data = bit_test_program([0x0A, 0x00], 8);
        data.push(0xFF); // 7: the set branch must not run
        data.push(OP_END); // 8: the branch target
        let mut e = vm(data, vec![0, 0]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 8);
    }

    /// Bit 32 lives in the NEXT work slot: the index shift is what selects it,
    /// so dropping `getworkofs`' shift argument would read slot 10 and branch
    /// the other way.
    #[test]
    fn op_3e_bit_test_index_selects_the_next_work_word() {
        // WorkLocal[11] = References[0] = 1; test bit 32 (References[1]) of the
        // slot named as WorkLocal[10].
        let mut data = vec![OP_GET_STORE, 0x0B, 0x00, 0x00, 0x80];
        data.extend_from_slice(&bit_test_program([0x0A, 0x00], 13));
        data.push(OP_END); // 12: the set branch
        data.push(0xFF); // 13: the clear branch must not run
        let mut e = vm(data, vec![1, 32]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 12);
    }

    /// 0x7F yields for a selection exactly like 0x25.
    #[test]
    fn op_7f_querywait2_yields_then_resumes() {
        let data = vec![
            OP_QUERY,
            0x00,
            0x80,
            0x01,
            0x80,
            0x00,
            0x00,
            OP_QUERYWAIT2,
            OP_END,
        ];
        let expected = StepResult::AwaitChoice(EventChoice {
            message_id: 500,
            speaker_index: 5,
            default_index: 0,
            params: vec![],
            hide_mask: 0,
            map_preview: false,
            map_rows: vec![],
            item_rows: vec![],
        });
        let mut e = vm(data, vec![500, 0]);
        assert_eq!(e.step(), expected);
        assert_eq!(e.step(), expected, "still awaiting until a choice is made");
        e.select_choice(Some(1));
        assert_eq!(e.step(), StepResult::Waiting, "a taken choice yields");
        assert_eq!(e.exec_pointer(), 8);
        assert_eq!(e.step(), StepResult::Done);
    }

    /// 8700's favorites branch: a bare 0x25 after the menu that answered the
    /// previous 0x25. The reference steps past it and yields, and the IF
    /// behind it reads the slot the player already picked
    /// (docs/reference-citation-events-vm2-contracts.json). Layout: [0..7] QUERY,
    /// [7] QUERYWAIT, [8] QUERYWAIT (bare), [9] END.
    #[test]
    fn op_25_querywait_with_no_menu_open_skips_and_keeps_the_last_selection() {
        let data = vec![
            OP_QUERY,
            0x00,
            0x80,
            0x01,
            0x80,
            0x00,
            0x00,
            OP_QUERYWAIT,
            OP_QUERYWAIT,
            OP_END,
        ];
        let mut e = vm(data, vec![500, 0]);
        assert!(matches!(e.step(), StepResult::AwaitChoice(_)));
        e.select_choice(Some(2));
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 8);
        assert_eq!(e.step(), StepResult::Waiting, "the bare QUERYWAIT yields");
        assert_eq!(e.exec_pointer(), 9, "the bare QUERYWAIT is one byte");
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(0), 2, "the earlier selection survives the skip");
    }

    /// A 0x25 with nothing armed at all: the event starts on it, steps past it
    /// and yields once, then runs on.
    #[test]
    fn op_25_querywait_as_the_first_opcode_yields_once() {
        let mut e = vm(vec![OP_QUERYWAIT, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 1);
        assert_eq!(e.step(), StepResult::Done);
    }

    /// A message frame with no MESWAIT behind it, then a bare 0x25. The 0x25
    /// tests the menu, not the message frame: it closes the frame, steps past
    /// and yields, with no message ack
    /// (docs/reference-citation-events-vm2-contracts.json).
    #[test]
    fn op_25_querywait_after_an_open_message_closes_it_and_yields() {
        let data = vec![OP_MESSAGE, 0x00, 0x80, OP_QUERYWAIT, OP_END];
        let mut e = vm(data, vec![900]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.take_message_publications().len(), 1);
        assert_eq!(e.exec_pointer(), 4);
        assert!(!e.message_frame_open(), "the no-menu path closes the frame");
        assert_eq!(e.step(), StepResult::Done);
    }

    /// 0x7F takes the same no-menu exit as 0x25.
    #[test]
    fn op_7f_querywait2_with_no_menu_open_yields_once() {
        let mut e = vm(vec![OP_QUERYWAIT2, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 1);
        assert_eq!(e.step(), StepResult::Done);
    }

    /// Unlike 0x25, a cancelled menu stores 255 and the event runs on.
    #[test]
    fn op_7f_querywait2_does_not_cancel_on_a_cancelled_choice() {
        let data = vec![
            OP_QUERY,
            0x00,
            0x80,
            0x01,
            0x80,
            0x00,
            0x00,
            OP_QUERYWAIT2,
            OP_END,
        ];
        let mut e = vm(data, vec![500, 0]);
        assert!(matches!(e.step(), StepResult::AwaitChoice(_)));
        e.select_choice(None);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 8);
        assert_eq!(e.work_zone(0), CHOICE_CANCELLED_QUERYWAIT2 as i32);
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn actor_retention_uses_the_lock_operand_and_requests_the_released_actor() {
        use crate::cue::ActorRetention::*;
        let mut program = Vec::new();
        for (case, operand) in [
            (2, None),
            (4, Some(0x8000u16)),
            (4, Some(0x8001)),
            (3, None),
        ] {
            program.extend([OP_STATUSSET, case]);
            program.extend(NPC.to_le_bytes());
            if let Some(operand) = operand {
                program.extend(operand.to_le_bytes());
            }
        }
        program.push(OP_END);
        let mut vm = vm(program, vec![2, 3]);
        vm.set_actor_types(&bridge_types(NPC));
        assert_eq!(vm.step(), StepResult::Done);
        assert_eq!(
            vm.take_cues(),
            [Keep, LockPosition, Release].map(|change| EventCue::ActorRetention {
                actor: ActorLookup(NPC),
                change
            })
        );
        assert_eq!(
            vm.take_scene_actions(),
            [scene::SceneAction::RequestActor(ActorLookup(NPC))]
        );
    }

    /// A sub byte with no documented width must stop the VM, not fall back to
    /// the table's widest case — that would advance 0xB6 by 20 over a 2-byte
    /// instruction and start executing operands as opcodes.
    #[test]
    fn sub_width_opcodes_stop_rather_than_falling_back_to_the_fixed_size() {
        for (op, sub) in [(OP_LOOKSET, 0x18u8), (OP_STRINGOPS, 0x11)] {
            let mut data = vec![op, sub];
            data.extend(std::iter::repeat_n(
                0u8,
                OPCODE_META[op as usize].size as usize,
            ));
            let mut e = vm(data, vec![]);
            assert_eq!(
                e.step(),
                StepResult::Unimplemented(op),
                "op 0x{op:02X} sub 0x{sub:02X} must stop"
            );
            assert_eq!(e.exec_pointer(), 0, "op 0x{op:02X} must not advance");
        }
    }

    /// The sub-byte families advance by their case's width, and reach END.
    #[test]
    fn sub_width_opcodes_advance_by_their_case_width() {
        for (op, sub, width) in [
            (OP_LOOKSET, 0x0Bu8, 20usize),
            (OP_LOOKSET, 0x16, 22),
            (OP_LOOKSET, 0x17, 4),
            (OP_EVENTPOSSET, 0x01, 2),
            (OP_LOADROOM, 0x00, 4),
            (OP_ITEMINFO, 0x01, 10),
            (OP_ITEMINFO, 0x02, 14),
            (OP_ITEMINFO, 0x03, 10),
            (OP_ENTITYSPEED, 0x05, 7),
            (OP_MOVE, 0x00, 8),
            (OP_WINDOW, 0x14, 12),
            (OP_MENU, 0x20, 16),
            (OP_RENDERFLAG, 0x1B, 6),
            (OP_REQRESET, 0x01, 7),
            (OP_NAMESET, 0x00, 4),
            (OP_SUBSCHED, 0x05, 18),
            (OP_STRINGOPS, 0x08, 23),
            (OP_STATUSSET, 0x04, 8),
        ] {
            let mut data = vec![op, sub];
            data.extend(std::iter::repeat_n(0u8, width - 2));
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            if matches!((op, sub), (OP_EVENTPOSSET, 0x01) | (OP_NAMESET, 0x00)) {
                assert_eq!(
                    e.step(),
                    StepResult::Waiting,
                    "op 0x{op:02X} sub 0x{sub:02X} steps past and yields"
                );
            }
            assert_eq!(
                e.step(),
                StepResult::Done,
                "op 0x{op:02X} sub 0x{sub:02X} should run to END"
            );
            assert_eq!(
                e.exec_pointer(),
                width,
                "op 0x{op:02X} sub 0x{sub:02X} advanced wrong size"
            );
        }
    }

    /// The player-input polls must stop the VM. Retail leaves `ExecPointer`
    /// where it is until the player has typed a value or picked an entry, then
    /// advances while storing the answer; skipping by the case width instead
    /// runs the script on as if the player had answered, with the destination
    /// work slot holding 0 (research/XiEvents/OpCodes/0x0071.md, 0x00CC.md,
    /// 0x00B4.md). The string cases 0x01, 0x02 and 0x31 have typed steps;
    /// the `text_input` tests cover them.
    /// Partial contract: docs/reference-citation-events-vm3-contracts.json.
    #[test]
    fn a_list_window_holds_until_the_pick_and_stores_it() {
        let mut data = vec![OP_MENU, LIST_WINDOW_OPEN, 0x00, 0x80];
        data.extend_from_slice(&[OP_MENU, LIST_WINDOW_POLL, 1, 0, 2, 0, 3, 0, OP_END]);
        let mut e = vm(data.clone(), vec![7]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert!(e.list_window_open());
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 4);
        e.submit_list_selection(Some(ListSelection {
            slot: 1,
            group_id: 101,
            attributes: 0x0005_00C5,
        }));
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.step(), StepResult::Done);
        let local = e.actor_state.lock().unwrap().work_local;
        assert_eq!([local[1], local[2], local[3]], [1, 101, 0x0005_00C5]);

        let mut e = vm(data, vec![7]);
        e.actor_state.lock().unwrap().work_local[1..=3].fill(9);
        assert_eq!(e.step(), StepResult::Waiting);
        e.submit_list_selection(None);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.actor_state.lock().unwrap().work_local[1..=3], [0, 0, 0]);
    }

    /// Case 0x10 opens the window without a yield; case 0x11 holds at its own
    /// offset until the pick, then stores it over the size operand.
    #[test]
    fn a_zone_window_holds_until_the_pick_and_stores_it() {
        let mut data = vec![OP_ITEMINFO, 0x10, 0, 0, 1, 0];
        data.extend_from_slice(&[OP_ITEMINFO, 0x11, 2, 0, OP_END]);
        let mut e = vm(data, vec![]);
        {
            let mut actor = e.actor_state.lock().unwrap();
            actor.work_local[0] = 2;
            actor.work_local[1] = 1;
            actor.work_local[2] = 77;
        }
        for _ in 0..3 {
            assert_eq!(e.step(), StepResult::Waiting);
            assert_eq!(e.exec_pointer(), 6);
            assert_eq!(e.park(), Park::Frame);
        }
        assert_eq!(
            e.area_picker(),
            Some(AreaPicker {
                size: 2,
                belligerency: true
            })
        );
        assert_eq!(e.actor_state.lock().unwrap().work_local[2], 77);
        e.answer_area_picker(100);
        assert_eq!(e.area_picker(), None);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.actor_state.lock().unwrap().work_local[2], 100);
    }

    #[test]
    fn a_cancelled_zone_window_stores_zero() {
        let mut data = vec![OP_ITEMINFO, 0x10, 0, 0, 1, 0];
        data.extend_from_slice(&[OP_ITEMINFO, 0x11, 2, 0, OP_END]);
        let mut e = vm(data, vec![]);
        e.actor_state.lock().unwrap().work_local[2] = 77;
        assert_eq!(e.step(), StepResult::Waiting);
        e.answer_area_picker(0);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.actor_state.lock().unwrap().work_local[2], 0);
    }

    /// An unhandled non-jumping opcode of size 1 is skipped by its size and
    /// reaches END.
    #[test]
    fn unknown_nonjump_opcode_skipped_by_size() {
        let mut e = vm(vec![0x85, 0x85, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Done);
    }

    /// 0x30 clears the end-of-event reset of the cancel enable and tells the
    /// presentation to keep its screen colour.
    #[test]
    fn keep_opcode_survives_event_end() {
        let mut e = vm(vec![OP_CANCEL_KEEP, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.take_cues(), [EventCue::PresentationKeep]);
        let mut kept = e.cancel_enable();
        kept.end();
        assert!(kept.current());
        let mut plain = vm(vec![OP_END], vec![]);
        assert_eq!(plain.step(), StepResult::Done);
        let mut cleared = plain.cancel_enable();
        cleared.end();
        assert!(!cleared.current());
    }

    /// Armed at event start; `OP_CANCEL_DISARM` (event 503's second opcode)
    /// locks the event in, and `OP_CANCEL_ARM` re-arms it for interactive
    /// beats.
    #[test]
    fn cancel_flag_disarms_and_rearms() {
        let mut e = vm(vec![OP_CANCEL_DISARM, OP_END], vec![]);
        assert!(e.cancel_armed(), "armed at start");
        assert_eq!(e.step(), StepResult::Done);
        assert!(!e.cancel_armed(), "0x42 disarms ESC-cancel");

        let mut e = vm(vec![OP_CANCEL_DISARM, OP_CANCEL_ARM, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert!(e.cancel_armed(), "0x2E re-arms after 0x42");
    }

    #[test]
    fn query_then_querywait_yields_choice_then_resumes() {
        // QUERY(msg=ref0=500, default=ref1=0) -> QUERYWAIT -> END.
        let data = vec![
            OP_QUERY,
            0x00,
            0x80,
            0x01,
            0x80,
            0x00,
            0x00,
            OP_QUERYWAIT,
            OP_END,
        ];
        let expected = StepResult::AwaitChoice(EventChoice {
            message_id: 500,
            speaker_index: 5,
            default_index: 0,
            params: vec![],
            hide_mask: 0,
            map_preview: false,
            map_rows: vec![],
            item_rows: vec![],
        });
        let mut e = vm(data, vec![500, 0]);
        assert_eq!(e.step(), expected);
        assert_eq!(e.step(), expected, "still awaiting until a choice is made");
        e.select_choice(Some(1));
        assert_eq!(e.step(), StepResult::Waiting, "a taken choice yields");
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn cancelled_message_ends_event_at_meswait() {
        let mut e = vm(vec![OP_MESSAGE, 0x00, 0x80, OP_MESWAIT, OP_END], vec![900]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.take_message_publications().len(), 1);
        e.cancel_message();
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.step(), StepResult::Cancelled);
    }

    #[test]
    fn cancelled_choice_ends_event() {
        let data = vec![
            OP_QUERY,
            0x00,
            0x80,
            0x01,
            0x80,
            0x00,
            0x00,
            OP_QUERYWAIT,
            OP_END,
        ];
        let mut e = vm(data, vec![500, 0]);
        assert!(matches!(e.step(), StepResult::AwaitChoice(_)));
        e.select_choice(None);
        assert_eq!(e.step(), StepResult::Cancelled);
    }

    #[test]
    fn op_03_get_store_copies_value() {
        // 0x03: copy References[0]=55 into WorkLocal[10], then MESSAGE reads it.
        let data = vec![
            OP_GET_STORE,
            0x0A,
            0x00, // dst: WorkLocal[10]
            0x00,
            0x80, // src: References[0]
            OP_MESSAGE,
            0x0A,
            0x00, // msg id from WorkLocal[10]
            OP_MESWAIT,
            OP_END,
        ];
        let mut e = vm(data, vec![55]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.take_message_publications(),
            [EventMessage {
                narration: false,
                message_id: 55,
                speaker_index: Some(5),
                params: vec![],
                position: MessagePosition::default(),
            }]
        );
    }

    #[test]
    fn op_21_execend_finishes() {
        let mut e = vm(vec![OP_EXECEND], vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn sleep_wait_turn_opcodes_advance() {
        // 0x6F (+1), 0x70 (+1), 0x1C (+3 over its 2 operand bytes) then END.
        // The timers each cost a slice of host clock before advancing.
        let data = vec![OP_SLEEP, OP_TURNWAIT, OP_WAIT, 0x00, 0x00, OP_END];
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Waiting, "0x6F arms its fixed 16");
        e.tick(1.0);
        assert_eq!(e.step(), StepResult::Waiting, "SLEEP release yields");
        assert_eq!(e.exec_pointer(), 1);
        assert_eq!(e.step(), StepResult::Waiting, "WAIT arms at zero");
        e.tick(1.0);
        assert_eq!(e.step(), StepResult::Waiting, "WAIT release yields");
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 5);
    }

    #[test]
    fn a_bit_field_read_drops_the_bits_above_the_field() {
        // Bits 0..=15 of 0x1000B go to WorkLocal[10], which MESSAGE then reads.
        let data = vec![
            OP_GETBITWORK,
            0x01,
            0x80,
            0x02,
            0x80,
            0x03,
            0x80,
            0x0A,
            0x00,
            OP_MESSAGE,
            0x0A,
            0x00,
            OP_MESWAIT,
            OP_END,
        ];
        let mut e = vm(data, vec![0, 0, 15, 0x1000B]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.take_message_publications()[0].message_id, 11);
    }

    #[test]
    fn setbitwork_matches_xievents_example() {
        // research/XiEvents/OpCodes/0x0040.md, "Call 1": v1=0, v2=0x0F, src(5)=0,
        // v4(7)=0x0008 -> Set(5)=0x0008. idx5 is WorkLocal[10] (read 0, written
        // back), then MESSAGE reads it.
        let data = vec![
            OP_SETBITWORK,
            0x01,
            0x80, // v1: References[1]=0
            0x02,
            0x80, // v2: References[2]=15
            0x0A,
            0x00, // src/dst: WorkLocal[10]
            0x03,
            0x80, // v4: References[3]=8
            OP_MESSAGE,
            0x0A,
            0x00,
            OP_MESWAIT,
            OP_END,
        ];
        let mut e = vm(data, vec![0, 0, 15, 8]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.take_message_publications(),
            [EventMessage {
                narration: false,
                message_id: 8,
                speaker_index: Some(5),
                params: vec![],
                position: MessagePosition::default(),
            }]
        );
    }

    #[test]
    fn choice_result_drives_if_branch() {
        // QUERY -> QUERYWAIT -> IF(work_zone[0] == ref2) jump to END at 19.
        // ref0=500 msg, ref1=0 default, ref2=1 compare value.
        let data = vec![
            OP_QUERY,
            0x00,
            0x80,
            0x01,
            0x80,
            0x00,
            0x00,         // 0..6: QUERY
            OP_QUERYWAIT, // 7
            OP_IF,
            0x00,
            0x10,
            0x02,
            0x80,
            0x07,
            0x13,
            0x00, // 8..15: if work_zone[0]==ref2 -> END at 19 (absolute target)
            0xFF,
            0xFF,
            0xFF,   // 16..18: fall-through poison (must not run)
            OP_END, // 19
        ];
        let mut e = vm(data, vec![500, 0, 1]);
        assert!(matches!(e.step(), StepResult::AwaitChoice(_)));
        e.select_choice(Some(1)); // work_zone[0] = 1, matching ref2
        assert_eq!(e.step(), StepResult::Waiting, "a taken choice yields");
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 19);
    }

    /// Server id of a synthetic NPC; `& 0x3FF` is its target index.
    const NPC_SERVER_ID: u32 = 0x0100_02C5;
    const NPC_TARGET_INDEX: u16 = 0x2C5;
    /// `XiEvent::GetActorIndex` lookup selecting the event entity
    /// (research/XiEvents/Event VM Functions.md).
    const LOOKUP_EVENT_ENTITY: u32 = 0x7FFF_FFF8;
    /// References[0] in the message tests below.
    const MSG_ID: u32 = 900;
    /// Operand selecting References[0] (the [`REFERENCE_FLAG`] marker).
    const REF0: [u8; 2] = [0x00, 0x80];
    /// Operand selecting References[1].
    const REF1: [u8; 2] = [0x01, 0x80];
    /// Operand selecting References[2].
    const REF2: [u8; 2] = [0x02, 0x80];
    /// Operand selecting References[3].
    const REF3: [u8; 2] = [0x03, 0x80];
    /// Operand selecting References[7].
    const REF7: [u8; 2] = [7, (REFERENCE_FLAG >> 8) as u8];

    /// Bytecode for one message opcode followed by MESWAIT + END.
    fn message_program(op: u8, operands: &[u8]) -> Vec<u8> {
        let mut data = vec![op];
        data.extend_from_slice(operands);
        assert_eq!(
            data.len(),
            OPCODE_META[op as usize].size as usize,
            "op 0x{op:02X} operands must fill its documented size"
        );
        data.extend_from_slice(&[OP_MESWAIT, OP_END]);
        data
    }

    fn await_message(op: u8, operands: &[u8], speaker_index: Option<u16>) {
        let mut e = vm(message_program(op, operands), vec![MSG_ID]);
        assert_eq!(
            e.step(),
            StepResult::AwaitMessage(EventMessage {
                narration: op == OP_MESSAGE_UNNAMED,
                message_id: MSG_ID,
                speaker_index,
                params: vec![],
                position: MessagePosition::default(),
            }),
            "op 0x{op:02X} must emit a dialog frame"
        );
        assert_eq!(
            e.exec_pointer(),
            OPCODE_META[op as usize].size as usize,
            "op 0x{op:02X} must park on the following MESWAIT"
        );
        e.dismiss_message();
        assert_eq!(e.step(), StepResult::Done);
    }

    /// Sizes the message opcodes advance by, against research/XiEvents/OpCodes.
    #[test]
    fn message_opcode_meta_matches_xievents_docs() {
        for (op, size) in [
            (OP_MESSAGE, 3u8),
            (OP_MESSAGE_ACTOR, 7),
            (OP_MESSAGE_UNNAMED, 3),
            (OP_MESSAGE_UNNAMED_ACTOR, 7),
            (OP_MESSAGE_ACTOR_PAIR, 12),
        ] {
            let meta = OPCODE_META[op as usize];
            assert_eq!(meta.size, size, "op 0x{op:02X} size drifted");
            assert!(!meta.sets_ret, "op 0x{op:02X} does not set RetFlag");
            assert!(!meta.jumps, "op 0x{op:02X} advances linearly");
        }
    }

    /// 0x2B carries its own speaker: a raw server id resolves to its low bits.
    #[test]
    fn actor_message_attributes_resolved_speaker() {
        let mut operands = NPC_SERVER_ID.to_le_bytes().to_vec();
        operands.extend_from_slice(&REF0);
        await_message(OP_MESSAGE_ACTOR, &operands, Some(NPC_TARGET_INDEX));
    }

    /// The event-entity lookup falls back to the VM's own speaker.
    #[test]
    fn actor_message_event_entity_lookup_uses_event_speaker() {
        let mut operands = LOOKUP_EVENT_ENTITY.to_le_bytes().to_vec();
        operands.extend_from_slice(&REF0);
        await_message(OP_MESSAGE_ACTOR, &operands, Some(5));
    }

    /// 0x48 prints with no speaker at all.
    #[test]
    fn unnamed_message_has_no_speaker() {
        await_message(OP_MESSAGE_UNNAMED, &REF0, None);
    }

    /// 0x49 resolves an actor but still prints unnamed.
    #[test]
    fn unnamed_actor_message_has_no_speaker() {
        let mut operands = NPC_SERVER_ID.to_le_bytes().to_vec();
        operands.extend_from_slice(&REF0);
        await_message(OP_MESSAGE_UNNAMED_ACTOR, &operands, None);
    }

    /// 0xB0's first entity is the speaker; the second is the listener.
    #[test]
    fn actor_pair_message_attributes_first_entity() {
        let mut operands = vec![0];
        operands.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        operands.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        operands.extend_from_slice(&REF0);
        await_message(OP_MESSAGE_ACTOR_PAIR, &operands, Some(NPC_TARGET_INDEX));
    }

    /// A set stall flag makes retail return without advancing `ExecPointer`;
    /// stop instead of spinning (research/XiEvents/OpCodes/0x00B0.md).
    /// Partial contract: docs/reference-citation-events-vm3-contracts.json.
    #[test]
    fn actor_pair_message_with_stall_flag_stops() {
        let mut operands = vec![1];
        operands.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        operands.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        operands.extend_from_slice(&REF0);
        let mut e = vm(message_program(OP_MESSAGE_ACTOR_PAIR, &operands), vec![]);
        assert_eq!(e.step(), StepResult::Unimplemented(OP_MESSAGE_ACTOR_PAIR));
        assert_eq!(e.exec_pointer(), 0);
    }

    use crate::cue::{
        ExtSchedulerMotion, FourCc, TpcMotionPackages, EVENT_MOTION_BAND_4,
        LOOKUP_TARGET_INDEX_MASK, SCHEDULER_DURATION_FROM_DAT, SCHEDULER_FADE_DAT_ID,
        SCHEDULER_TAG_FADE_IN, SCHEDULER_TAG_FADE_OUT, TPC_PACKAGE_OUT_OF_RANGE,
    };

    /// Run one choreography opcode (padded to its documented width) to END and
    /// return the cues it emitted.
    fn cues_of(op: u8, operands: &[u8], references: Vec<u32>) -> Vec<EventCue> {
        cues_of_with_types(op, operands, references, &std::collections::HashMap::new())
    }

    /// [`cues_of`] with the entity Type table the `OP_LOADEXTSCHEDULER`/
    /// `OP_LOADEXTSCHEDULER2` gate reads installed before the step: a bare VM
    /// has no Type data, and an absent entry is Type 0 — retail's no-back-ptr
    /// value, which refuses `OP_LOADEXTSCHEDULER`.
    /// Contract observed (static) for the Type default:
    /// docs/reference-citation-events-vm-contracts.json.
    fn cues_of_with_types(
        op: u8,
        operands: &[u8],
        references: Vec<u32>,
        types: &std::collections::HashMap<u32, u8>,
    ) -> Vec<EventCue> {
        let mut data = vec![op];
        data.extend_from_slice(operands);
        let width = crate::opcode_meta::sub_size(op, data.get(1).copied().unwrap_or(0))
            .unwrap_or(OPCODE_META[op as usize].size) as usize;
        assert_eq!(
            data.len(),
            width,
            "op 0x{op:02X} operands must fill its width"
        );
        data.push(OP_END);
        let mut e = vm(data, references);
        e.set_actor_types(types);
        let mut result = e.step();
        if matches!(op, OP_LOADEXTSCHEDULER | OP_LOADEXTSCHEDULER2) {
            assert_eq!(result, StepResult::Waiting, "op 0x{op:02X} ends the frame");
            result = e.step();
        } else if op == OP_CHOCOBO && result == StepResult::Waiting {
            assert_eq!(e.park(), Park::Yield, "0x7E yields after it advances");
            result = e.step();
        }
        assert_eq!(result, StepResult::Done, "op 0x{op:02X} must run to END");
        assert_eq!(e.exec_pointer(), width, "op 0x{op:02X} advanced wrong size");
        e.take_cues()
    }

    /// True when an `OP_WAITSCHEDULOR` after `loader` (with
    /// `loader_operands`, `loader`'s width, and `FILE_OFS`-style padding)
    /// parks on the loader's same-batch start instead of falling through to
    /// END.
    fn wait_after_loader_parks(
        loader: u8,
        loader_operands: &[u8],
        types: &std::collections::HashMap<u32, u8>,
    ) -> bool {
        let mut data = vec![loader];
        data.extend_from_slice(loader_operands);
        data.push(OP_WAITSCHEDULOR);
        data.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        data.extend_from_slice(&[0u8; 4]);
        data.extend_from_slice(b"abcd");
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        e.set_actor_types(types);
        assert_eq!(e.step(), StepResult::Waiting, "the loader ends the frame");
        // The loader's frame ends before the wait runs, so the wait sees only
        // the hold the host arms from the drained cue.
        for cue in e.take_cues() {
            // As the session does, arm nothing for a cue that carries no motion.
            if let EventCue::ExtScheduler {
                actor1,
                key,
                motion: Some(_),
                ..
            } = cue
            {
                e.hold_action_pending(actor1, key);
            }
        }
        e.step() == StepResult::Waiting
    }

    /// Operand bytes for the 0x45 fade sites the whole retail corpus authors:
    /// work operand -> References[0], both actors the event entity, the fade
    /// tag raw, duration -> References[1].
    fn fade_operands(tag: FourCc) -> Vec<u8> {
        let mut o = REF0.to_vec();
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        o.extend_from_slice(&tag);
        o.extend_from_slice(&[0x01, 0x80]);
        o
    }

    /// Zone 230 event 821 arms both 0x1C waits after a 0x45, and the reference
    /// releases each one a frame sooner than a wait armed after another opcode
    /// (docs/event-wait-arm-after-scheduler-20261215.json). With half-second
    /// updates, a one-second wait then ends an update sooner.
    #[test]
    fn a_wait_armed_after_a_scheduler_in_the_same_run_counts_one_more_update() {
        let updates_to_finish = |mut e: EventVm| {
            (1..=8)
                .find(|_| {
                    e.tick(0.5);
                    e.step() == StepResult::Done
                })
                .expect("the wait ends")
        };
        let one_second = WAIT_UNITS_PER_SEC as u32;
        let plain = vm(vec![OP_WAIT, 0x00, 0x80, OP_END], vec![one_second]);
        let mut script = vec![OP_LOADEVENTSCHEDULER2];
        script.extend(fade_operands(*b"s220"));
        script.extend([OP_WAIT, 0x02, 0x80, OP_END]);
        let after_scheduler = vm(script, vec![200, 0, one_second]);

        assert_eq!(updates_to_finish(plain), 4, "arm, hold, release, end");
        assert_eq!(updates_to_finish(after_scheduler), 3, "arm, release, end");
    }

    /// The event frame is 34 ms, which is 2.04 sixtieths and counts as 2: WAIT
    /// 100 releases on the 51st update (the 50th after a 0x45) and the next
    /// opcode runs one update later, as the reference counter does.
    #[test]
    fn wait_100_at_the_34_ms_frame_releases_on_the_51st_update() {
        const FRAME: f32 = 0.034;
        let updates_to_finish = |mut e: EventVm| {
            (1..=120)
                .find(|_| {
                    e.tick(FRAME);
                    e.step() == StepResult::Done
                })
                .expect("the wait ends")
        };
        let plain = vm(vec![OP_WAIT, 0x00, 0x80, OP_END], vec![100]);
        let mut script = vec![OP_LOADEVENTSCHEDULER2];
        script.extend(fade_operands(*b"s220"));
        script.extend([OP_WAIT, 0x02, 0x80, OP_END]);
        let after_scheduler = vm(script, vec![200, 0, 100]);
        assert_eq!(updates_to_finish(plain), 51 + 1);
        assert_eq!(updates_to_finish(after_scheduler), 50 + 1);
        let long = vm(vec![OP_WAIT, 0x00, 0x80, OP_END], vec![150]);
        assert_eq!(updates_to_finish(long), 76 + 1, "a whole 2 units per frame");
    }

    /// The two-delta record covers 0x1C only, so a 0x6F SLEEP armed after a
    /// 0x45 in the same run keeps the one-delta charge.
    #[test]
    fn a_sleep_armed_after_a_scheduler_keeps_the_one_delta_charge() {
        /// Under `SLEEP_WAIT_UNITS` but over half of it: a second charge
        /// would release the sleep in the update that arms it.
        const UPDATE_UNITS: f32 = 10.0;
        let updates_to_finish = |mut e: EventVm| {
            (1..=8)
                .find(|_| {
                    e.tick(UPDATE_UNITS / WAIT_UNITS_PER_SEC);
                    e.step() == StepResult::Done
                })
                .expect("the sleep ends")
        };
        let plain = vm(vec![OP_SLEEP, OP_END], vec![]);
        let mut script = vec![OP_LOADEVENTSCHEDULER2];
        script.extend(fade_operands(*b"s220"));
        script.extend([OP_SLEEP, OP_END]);
        let after_scheduler = vm(script, vec![200, 0]);

        assert_eq!(updates_to_finish(after_scheduler), updates_to_finish(plain));
    }

    /// Guard for the emitter/matcher contract: 0x45's tag operand is four raw
    /// ASCII bytes in file order, and the fade pair the host matches on is
    /// exactly what the VM emits from that bytecode.
    #[test]
    fn fade_scheduler_opcode_emits_the_exported_tags_and_dat_id() {
        /// References[0]: the work operand every authored fade site passes.
        const FADE_WORK_OPERAND: u32 = 200;
        for tag in [SCHEDULER_TAG_FADE_OUT, SCHEDULER_TAG_FADE_IN] {
            assert_eq!(
                cues_of(
                    OP_LOADEVENTSCHEDULER2,
                    &fade_operands(tag),
                    vec![FADE_WORK_OPERAND, SCHEDULER_DURATION_FROM_DAT as u32],
                ),
                [EventCue::Scheduler {
                    dat_id: SCHEDULER_FADE_DAT_ID,
                    actor1: ActorLookup::EVENT_ENTITY,
                    actor2: ActorLookup::EVENT_ENTITY,
                    tag,
                    duration: SCHEDULER_DURATION_FROM_DAT,
                }]
            );
        }
    }

    /// 0x73's work operand is a spell animation index; the cue is the spell
    /// effect DAT's `main` on actor1 with actor2 as the target, the gate guard's
    /// Signet (497) and home point (504) casts being the authored cases
    /// (research/XiEvents/OpCodes/0x0073.md).
    #[test]
    fn magic_schedulor_opcode_emits_the_spell_dat_main_routine() {
        const SIGNET_ANIMATION: u32 = 497;
        const HOME_POINT_ANIMATION: u32 = 504;
        for animation in [SIGNET_ANIMATION, HOME_POINT_ANIMATION] {
            let mut operands = REF0.to_vec();
            operands.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
            operands.extend_from_slice(&ActorLookup::LOCAL_PLAYER.0.to_le_bytes());
            assert_eq!(
                cues_of(OP_MAGICSCHEDULOR, &operands, vec![animation]),
                [EventCue::Scheduler {
                    dat_id: MAGIC_DAT_ID_BASE + animation,
                    actor1: ActorLookup::EVENT_ENTITY,
                    actor2: ActorLookup::LOCAL_PLAYER,
                    tag: MAGIC_ROUTINE_TAG,
                    duration: SCHEDULER_DURATION_FROM_DAT,
                }]
            );
        }
    }

    /// The Survival Guide departure shape: 0x73 then a 0x1C WAIT. The cast joins
    /// the cues after its 4-frame start delay, and the WAIT still counts from
    /// the opcode (docs/survival-guide-departure-vm-wait-20261214.json).
    #[test]
    fn magic_schedulor_cast_starts_four_frames_after_the_opcode() {
        const TELEPORT_ANIMATION: u32 = 0x7A;
        const WAIT_UNITS: u32 = 0x104;
        let frame = 1.0 / 30.0;
        let mut data = vec![OP_MAGICSCHEDULOR];
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        data.extend_from_slice(&ActorLookup::LOCAL_PLAYER.0.to_le_bytes());
        let wait_at = data.len();
        data.push(OP_WAIT);
        data.extend_from_slice(&REF1);
        data.push(OP_END);
        let mut e = vm(data, vec![TELEPORT_ANIMATION, WAIT_UNITS]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), wait_at);
        for _ in 0..3 {
            e.tick(frame);
            e.step();
            assert!(e.take_cues().is_empty(), "the cast is still loading");
        }
        e.tick(frame);
        e.step();
        assert_eq!(
            e.take_cues(),
            [EventCue::Scheduler {
                dat_id: MAGIC_DAT_ID_BASE + TELEPORT_ANIMATION,
                actor1: ActorLookup::EVENT_ENTITY,
                actor2: ActorLookup::LOCAL_PLAYER,
                tag: MAGIC_ROUTINE_TAG,
                duration: SCHEDULER_DURATION_FROM_DAT,
            }]
        );
        // The reference held this 260-unit WAIT 130 frames from the opcode. Counting
        // from the cast start instead would end it at frame 134 or later.
        let mut frames = 4;
        while e.step() != StepResult::Done {
            assert!(frames < 134, "the WAIT counted from the cast start");
            e.tick(frame);
            frames += 1;
        }
        assert!(
            (130..=132).contains(&frames),
            "WAIT ended after {frames} frames"
        );
    }

    /// A work operand that is not a u16 names no spell DAT: the opcode is
    /// stepped over with no cue, and the program continues.
    #[test]
    fn magic_schedulor_opcode_with_no_animation_emits_nothing() {
        let mut operands = REF0.to_vec();
        operands.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        operands.extend_from_slice(&ActorLookup::LOCAL_PLAYER.0.to_le_bytes());
        assert!(cues_of(OP_MAGICSCHEDULOR, &operands, vec![u32::MAX]).is_empty());
    }

    /// 0x50 ENDSCHEDULOR: kill the tag-named action on actor1, actor2 riding
    /// along; a zero word or four spaces names no routine slot
    /// (research/XiEvents/OpCodes/0x0050.md).
    #[test]
    fn end_schedulor_emits_the_stop_action_cue() {
        let operands = |tag: FourCc| {
            let mut o = NPC.to_le_bytes().to_vec();
            o.extend_from_slice(&NPC.to_le_bytes());
            o.extend_from_slice(&tag);
            o
        };
        assert_eq!(
            cues_of(OP_ENDSCHEDULOR, &operands(*b"sswh"), vec![]),
            [EventCue::ActorStopAction {
                actor: ActorLookup(NPC),
                key: Some(*b"sswh"),
            }]
        );
        for tag in [STOP_TAG_ZERO, STOP_TAG_SPACES] {
            assert_eq!(
                cues_of(OP_ENDSCHEDULOR, &operands(tag), vec![]),
                [EventCue::ActorStopAction {
                    actor: ActorLookup(NPC),
                    key: None,
                }]
            );
        }
    }

    /// A 0x2D, 0x51 or 0x54 instruction: `op`, actor1, actor2, then the key at +9.
    fn zone_routine_op(op: u8, actor1: ActorLookup, actor2: ActorLookup, key: FourCc) -> Vec<u8> {
        let mut data = vec![op];
        data.extend_from_slice(&actor1.0.to_le_bytes());
        data.extend_from_slice(&actor2.0.to_le_bytes());
        data.extend_from_slice(&key);
        data
    }

    /// 0x51 stops the zone routine that the 0x2D in the same pass started
    /// under the same key, so the 0x54 behind it does not park. Its actor1 is
    /// another actor, as in zone 170 event 42, and no actor stop goes out
    /// (docs/reference-citation-events-vm2-contracts.json).
    #[test]
    fn end_map_schedulor_stops_the_zone_routine_not_an_actor_action() {
        let key = *b"hshi";
        let player = ActorLookup::LOCAL_PLAYER;
        let entity = ActorLookup::EVENT_ENTITY;
        let data = [
            zone_routine_op(OP_MAPSCHEDULOR, entity, entity, key),
            zone_routine_op(OP_ENDMAPSCHEDULOR, player, entity, key),
            zone_routine_op(OP_WAITMAPSCHEDULOR, entity, entity, key),
            vec![OP_END],
        ]
        .concat();
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Done, "the 0x54 finds no routine");
        assert_eq!(e.exec_pointer(), 39);
        assert_eq!(
            e.take_cues(),
            [
                EventCue::ZoneScheduler {
                    key,
                    actor1: entity,
                    actor2: entity,
                },
                EventCue::ZoneSchedulerStop { key },
            ]
        );
    }

    /// The stop also drops a zone hold the host armed, and only the hold of
    /// its own key.
    #[test]
    fn end_map_schedulor_releases_only_the_armed_zone_hold_of_its_key() {
        let entity = ActorLookup::EVENT_ENTITY;
        let program = |stop: FourCc| {
            let data = [
                zone_routine_op(OP_ENDMAPSCHEDULOR, entity, entity, stop),
                zone_routine_op(OP_WAITMAPSCHEDULOR, entity, entity, *b"kika"),
                vec![OP_END],
            ]
            .concat();
            let mut e = vm(data, vec![]);
            e.hold_action(ActorLookup::ZONE, *b"kika", WAIT_UNITS_PER_SEC);
            e
        };
        let mut e = program(*b"kika");
        assert_eq!(e.step(), StepResult::Done);
        let mut e = program(*b"izum");
        assert_eq!(e.step(), StepResult::Waiting, "another key leaves the hold");
        assert_eq!(e.exec_pointer(), 13);
    }

    /// The reference makes the stop only when both actors resolve; an actor
    /// outside the pool skips it, and the 0x51 still steps past its 13 bytes.
    #[test]
    fn end_map_schedulor_with_an_unresolved_actor_skips_the_stop() {
        /// A literal server id that no entity in the pool has.
        const ABSENT: ActorLookup = ActorLookup(0x010E_6032);
        let key = *b"kbas";
        let entity = ActorLookup::EVENT_ENTITY;
        for (actor1, actor2) in [(ABSENT, entity), (entity, ABSENT)] {
            let data = [
                zone_routine_op(OP_ENDMAPSCHEDULOR, actor1, actor2, key),
                zone_routine_op(OP_WAITMAPSCHEDULOR, entity, entity, key),
                vec![OP_END],
            ]
            .concat();
            let mut e = vm(data, vec![]);
            e.hold_action(ActorLookup::ZONE, key, WAIT_UNITS_PER_SEC);
            assert_eq!(e.step(), StepResult::Waiting, "the zone hold stays");
            assert_eq!(e.exec_pointer(), 13);
            assert!(e.take_cues().is_empty());
        }
    }

    /// Hantileon event 823 at its start: event string 0 to zone words
    /// 0x103F..0x1042, parameter 2 to word 0x1043, then both to name slot 0.
    #[test]
    fn a_name_slot_takes_its_name_through_the_zone_words() {
        let mut data = vec![OP_WINDOW, 0x01, 0x3F, 0x10, 0x00, 0x80];
        data.extend_from_slice(&[0x03, 0x43, 0x10, 0x04, 0x10]);
        data.extend_from_slice(&[OP_NAME_SLOT, 0x00, 0x80, 0x3F, 0x10, 0x43, 0x10]);
        data.push(OP_END);
        let mut pending = [[0u8; 16]; 4];
        pending[0][..3].copy_from_slice(b"Ace");
        let mut e = EventVm::start_at(&block(data, vec![0]), 0, 5, vec![0, 0, 1]);
        e.apply_pending_str(&pending);
        assert_eq!(step_through_yields(&mut e), StepResult::Done);
        let mut expected = [NameSlot::default(); NAME_SLOTS];
        expected[0].name[..3].copy_from_slice(b"Ace");
        expected[0].number = 1;
        assert_eq!(e.name_slots(), expected);
        assert_eq!(
            e.work_zone.lock().unwrap()[0x3F],
            u32::from_le_bytes(*b"Ace\0")
        );
    }

    #[test]
    fn a_name_slot_past_the_table_holds_the_script() {
        let mut data = vec![OP_NAME_SLOT, 0x00, 0x80, 0x17, 0x00, 0x01, 0x80];
        data.push(OP_END);
        let mut e = vm(data.clone(), vec![5, 7]);
        set_work_str(&e, 0x17, *b"Rival\0\0\0\0\0\0\0\0\0\0\0");
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(&e.name_slots()[5].name[..6], b"Rival\0");
        assert_eq!(e.name_slots()[5].number, 7);

        let mut e = vm(data, vec![NAME_SLOTS as u32, 7]);
        for _ in 0..3 {
            assert_eq!(e.step(), StepResult::Waiting);
        }
        assert_eq!(e.exec_pointer, 0);
        assert_eq!(e.name_slots(), [NameSlot::default(); NAME_SLOTS]);
    }

    /// 0xB4 case 1 copies the PENDINGSTR entry and forces its byte 15 to NUL,
    /// like case 0 (docs/reference-citation-events-vm3-contracts.json).
    #[test]
    fn window_case_one_forces_the_sixteenth_byte_to_nul() {
        let mut data = vec![OP_WINDOW, 0x01];
        data.extend_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(&0u16.to_le_bytes());
        data.push(OP_END);
        let mut pending = [[0u8; 16]; 4];
        pending[0] = *b"Invincible@Shiel";
        let mut e = vm(data, vec![]);
        e.apply_pending_str(&pending);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(&work_str(&e, 0), b"Invincible@Shie\0");
    }

    /// The string sub-table cases 0xB4 0, 1 and 0x13 and 0xB5 0 step past
    /// their width and yield in the same step; the next instruction runs on
    /// the next step (docs/reference-citation-events-vm3-contracts.json).
    #[test]
    fn string_sub_cases_step_past_and_yield() {
        for (op, sub, width) in [
            (OP_WINDOW, 0x00u8, 20usize),
            (OP_WINDOW, 0x01, 6),
            (OP_WINDOW, 0x13, 20),
            (OP_NAMESET, 0x00, 4),
        ] {
            let mut data = vec![op, sub];
            data.extend(std::iter::repeat_n(0u8, width - 2));
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            assert_eq!(
                e.step(),
                StepResult::Waiting,
                "op 0x{op:02X} sub 0x{sub:02X}"
            );
            assert_eq!(e.exec_pointer(), width, "op 0x{op:02X} sub 0x{sub:02X}");
            assert_eq!(e.step(), StepResult::Done);
        }
    }

    /// 0xA6 case 1 with no request outstanding steps past and yields
    /// (docs/reference-citation-events-vm2-contracts.json).
    #[test]
    fn a6_case1_without_a_request_steps_past_and_yields() {
        let mut e = vm(vec![OP_A6_SUBMAP, 0x01, OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 2);
        assert_eq!(e.step(), StepResult::Done);
    }

    /// 0x52 ENDLOADSCHEDULER_Main: the same kill with the DAT-selector work
    /// operand at +1, which the stop cue does not carry (the arm does not read
    /// it), actor1 at +3, the tag at +11
    /// (research/XiEvents/OpCodes/0x0052.md).
    #[test]
    fn end_loads_scheduler_main_emits_the_stop_action_cue() {
        let mut operands = REF0.to_vec();
        operands.extend_from_slice(&NPC.to_le_bytes());
        operands.extend_from_slice(&NPC.to_le_bytes());
        operands.extend_from_slice(b"sswh");
        assert_eq!(
            cues_of(OP_ENDLOADSCHEDULER_MAIN, &operands, vec![0]),
            [EventCue::ActorStopAction {
                actor: ActorLookup(NPC),
                key: Some(*b"sswh"),
            }]
        );
    }

    /// The 0x52 twins share the layout and the cue, each on its own DAT base
    /// (research/XiEvents/OpCodes/0x00A3.md).
    #[test]
    fn end_loads_scheduler_twin_emits_the_stop_action_cue() {
        let mut operands = REF0.to_vec();
        operands.extend_from_slice(&NPC.to_le_bytes());
        operands.extend_from_slice(&NPC.to_le_bytes());
        operands.extend_from_slice(b"sswh");
        assert_eq!(
            cues_of(OP_ENDLOADSCHED_TWIN_A3, &operands, vec![0]),
            [EventCue::ActorStopAction {
                actor: ActorLookup(NPC),
                key: Some(*b"sswh"),
            }]
        );
    }

    /// The 0x45 twins load their scheduler DAT from their own base plus the raw
    /// work value — the `dat_id_helper` remap is the 0x45-only branch, so a
    /// mid-band reference (400) must land at `base + 400`, not `base + 25937 + 400`
    /// (research/XiEvents/OpCodes/0x0045.md).
    #[test]
    fn scheduler_twin_uses_its_base_without_the_dat_id_helper() {
        const WORK: u32 = 400;
        for (op, base) in [
            (OP_SCHED_TWIN_62, 5012u32),
            (OP_SCHED_TWIN_9F, 51183),
            (OP_SCHED_TWIN_BB, 56685),
            (OP_SCHED_TWIN_C5, 67355),
            (OP_SCHED_TWIN_CD, 70435),
            (OP_SCHED_TWIN_D0, 70691),
            (OP_SCHED_TWIN_D5, 102449),
        ] {
            let mut operands = REF0.to_vec();
            operands.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
            operands.extend_from_slice(&ActorLookup::LOCAL_PLAYER.0.to_le_bytes());
            operands.extend_from_slice(&MAGIC_ROUTINE_TAG);
            operands.extend_from_slice(&REF1);
            assert_eq!(
                cues_of(
                    op,
                    &operands,
                    vec![WORK, SCHEDULER_DURATION_FROM_DAT as u32]
                ),
                [EventCue::Scheduler {
                    dat_id: base + WORK,
                    actor1: ActorLookup::EVENT_ENTITY,
                    actor2: ActorLookup::LOCAL_PLAYER,
                    tag: MAGIC_ROUTINE_TAG,
                    duration: SCHEDULER_DURATION_FROM_DAT,
                }],
                "op 0x{op:02X}"
            );
        }
    }

    #[test]
    fn magic_twin_0xc4_casts_and_advances_twelve() {
        const ANIMATION: u32 = 497;
        const ACTOR1: u32 = 0x0100_0081;
        for case in 0..=2 {
            let mut data = vec![OP_MAGIC_TWIN, case];
            data.extend_from_slice(&REF0);
            data.extend_from_slice(&ACTOR1.to_le_bytes());
            data.extend_from_slice(&ActorLookup::LOCAL_PLAYER.0.to_le_bytes());
            data.push(OP_END);
            let mut e = vm(data, vec![ANIMATION]);
            assert_eq!(e.step(), StepResult::Done);
            assert_eq!(e.exec_pointer(), MAGIC_TWIN_SIZE);
            assert_eq!(
                e.take_cues(),
                [EventCue::Scheduler {
                    dat_id: MAGIC_DAT_ID_BASE + ANIMATION,
                    actor1: ActorLookup(ACTOR1),
                    actor2: ActorLookup::LOCAL_PLAYER,
                    tag: MAGIC_ROUTINE_TAG,
                    duration: SCHEDULER_DURATION_FROM_DAT,
                }],
                "case {case}",
            );
        }
    }

    /// Without scene data, 0x32 arms the speed and 0x1F case 0 walks the event
    /// entity to its goal; the goal reads x@2, z@4, y@6
    /// (research/XiEvents/OpCodes/0x001F.md, research/XiEvents/OpCodes/0x0032.md).
    #[test]
    fn main_speed_arms_the_non_scene_move() {
        const MOVE_CASE_WALK: u8 = 0x00;
        let mut data = vec![OP_MAIN_SPEED];
        data.extend_from_slice(&REF0);
        data.push(crate::opcode_meta::OP_MOVE);
        data.push(MOVE_CASE_WALK);
        data.extend_from_slice(&REF1);
        data.extend_from_slice(&REF2);
        data.extend_from_slice(&REF3);
        data.push(OP_END);
        let mut e = vm(data, vec![10, 20, 40, (-5_i32) as u32]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(
            e.take_cues(),
            [EventCue::ActorMove {
                actor: ActorLookup::EVENT_ENTITY,
                goal: crate::vm::scene::EventPosition {
                    x: 20,
                    z: 40,
                    y: -5,
                    heading: 0,
                },
                speed: 10,
                spatial: false,
            }]
        );
    }

    /// Zone 261 event 36 runs `91 01 80` in entry 23 of actor 0x1105202, where
    /// reference 1 is 1.
    #[test]
    fn animation_speed_names_the_executing_actor() {
        assert_eq!(
            cues_of(OP_ANIMATION_SPEED, &[0x01, 0x80], vec![0, 1]),
            [EventCue::ActorAnimationSpeed {
                actor: ActorLookup::EVENT_ENTITY,
                speed: 1,
            }]
        );
    }

    /// A MOVE case 1 that runs in the same pass as its case 0 waits for the host
    /// to arm the hold. Without a hold it falls through on the next pass.
    #[test]
    fn move_case1_waits_for_the_host_to_arm_a_same_pass_move() {
        let program = || {
            let mut data = vec![crate::opcode_meta::OP_MOVE, 0x00];
            data.extend_from_slice(&REF0);
            data.extend_from_slice(&REF1);
            data.extend_from_slice(&REF2);
            data.extend_from_slice(&[crate::opcode_meta::OP_MOVE, 0x01, OP_END]);
            data
        };
        let mut armed = vm(program(), vec![1, 2, 3]);
        assert_eq!(armed.step(), StepResult::Waiting, "the move just started");
        assert_eq!(armed.take_cues().len(), 1);
        armed.hold_move(ActorLookup::EVENT_ENTITY, 5.0);
        assert_eq!(
            armed.step(),
            StepResult::Waiting,
            "the armed move is running"
        );
        armed.tick(5.0 / WAIT_UNITS_PER_SEC);
        assert_eq!(armed.step(), StepResult::Done);

        let mut unarmed = vm(program(), vec![1, 2, 3]);
        assert_eq!(unarmed.step(), StepResult::Waiting);
        unarmed.take_cues();
        assert_eq!(
            unarmed.step(),
            StepResult::Done,
            "no hold: the wait falls through"
        );
    }

    /// 0x1F case 1 parks on the host-armed move hold and advances once it is
    /// released (research/XiEvents/OpCodes/0x001F.md).
    #[test]
    fn non_scene_move_case1_holds_on_the_move_hold() {
        let program = || vec![crate::opcode_meta::OP_MOVE, 0x01, OP_END];
        let mut e = vm(program(), vec![]);
        e.hold_move(ActorLookup::EVENT_ENTITY, 5.0);
        assert_eq!(e.step(), StepResult::Waiting, "the move is running");
        e.tick(5.0 / WAIT_UNITS_PER_SEC);
        assert_eq!(e.step(), StepResult::Done, "the move is over");
    }

    #[test]
    fn smove_stops_without_emitting_incomplete_motion() {
        for mode in [0, 1, 2] {
            let mut e = vm(vec![OP_SMOVE, mode], vec![]);
            assert_eq!(e.step(), StepResult::Unimplemented(OP_SMOVE));
            assert!(e.take_cues().is_empty());
        }
    }

    #[test]
    fn getweather_reads_the_forecast_into_work_zone() {
        let mut data = vec![OP_GETWEATHER, 0x00];
        data.extend_from_slice(&REF0);
        data.push(OP_GETWEATHER);
        data.push(0x01);
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&REF1);
        data.push(OP_END);
        let mut head_low = [0u8; ffxi_dat::weather::FORECAST_HEADS_LOW];
        head_low[17] = 5;
        let base = 5 * ffxi_dat::weather::FORECAST_BYTES_PER_HEAD
            + 100 * ffxi_dat::weather::FORECAST_VALUES_PER_DAY;
        let mut data_low = vec![0; base + ffxi_dat::weather::FORECAST_VALUES_PER_DAY];
        data_low[base..base + 3].copy_from_slice(&[111, 222, 255]);
        let forecast = ffxi_dat::weather::WeatherForecast::from_parts(
            head_low,
            data_low,
            [0u8; ffxi_dat::weather::FORECAST_HEADS_HIGH],
            Vec::new(),
        );
        let mut e = vm(data, vec![17, 100]);
        e.set_weather_forecast(std::sync::Arc::new(forecast));
        assert_eq!(e.step(), StepResult::Waiting, "mode 0 yields on the read");
        assert_eq!(e.exec_pointer, 4);
        assert!(e.wait.is_none());
        assert_eq!(e.step(), StepResult::Waiting, "mode 1 yields after reading");
        assert_eq!(e.exec_pointer, 10);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(2), 111);
        assert_eq!(e.work_zone(3), 222);
        assert_eq!(e.work_zone(4), 255);
        assert!(e.take_cues().is_empty(), "0x72 writes work, not cues");
    }

    #[test]
    fn getweather_without_the_forecast_advances_without_writing() {
        let mut data = vec![OP_GETWEATHER, 0x00];
        data.extend_from_slice(&REF0);
        data.push(OP_GETWEATHER);
        data.push(0x01);
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&REF1);
        data.push(OP_END);
        let mut e = vm(data, vec![17, 100]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer, 10, "rejection skips the read");
        assert!(e.wait.is_none());
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(2), 0);
        assert_eq!(e.work_zone(3), 0);
        assert_eq!(e.work_zone(4), 0);
    }

    #[test]
    fn getweather_unknown_sub_byte_holds_and_yields() {
        for mode in [2, 127, 255] {
            let mut e = vm(vec![OP_GETWEATHER, mode, OP_END], vec![]);
            assert_eq!(e.step(), StepResult::Waiting);
            assert_eq!(e.exec_pointer, 0);
            assert!(e.wait.is_none());
        }
    }

    /// 0x39 sets the event entity's facing from the raw work value
    /// (research/XiEvents/OpCodes/0x0039.md).
    #[test]
    fn set_facing_faces_the_event_entity() {
        assert_eq!(
            cues_of(OP_SET_FACING, &REF0, vec![2048]),
            [EventCue::ActorFace {
                actor: ActorLookup::EVENT_ENTITY,
                heading: 2048,
            }]
        );
    }

    /// 0x4B turns the named actor to the work-operand yaw
    /// (research/XiEvents/OpCodes/0x004B.md).
    #[test]
    fn yaw_turns_the_named_actor() {
        let mut operands = NPC_SERVER_ID.to_le_bytes().to_vec();
        operands.extend_from_slice(&REF0);
        assert_eq!(
            cues_of(OP_YAW, &operands, vec![100]),
            [EventCue::ActorTurn {
                actor: ActorLookup(NPC_SERVER_ID),
                heading: 100,
            }]
        );
    }

    /// 0x36 places the event entity at the work-operand position, no heading
    /// (research/XiEvents/OpCodes/0x0036.md).
    #[test]
    fn set_event_pos_places_the_event_entity() {
        let mut operands = Vec::new();
        operands.extend_from_slice(&REF0);
        operands.extend_from_slice(&REF1);
        operands.extend_from_slice(&REF2);
        assert_eq!(
            cues_of(OP_SET_EVENT_POS, &operands, vec![20, 40, 3]),
            [EventCue::ActorPlace {
                actor: ActorLookup::EVENT_ENTITY,
                position: crate::vm::scene::EventPosition {
                    x: 20,
                    z: 40,
                    y: 3,
                    heading: 0,
                },
            }]
        );
    }

    /// 0xBA places the named actor at the work-operand position and heading
    /// (research/XiEvents/OpCodes/0x00BA.md).
    #[test]
    fn set_actor_pos_places_the_named_actor() {
        let mut operands = NPC_SERVER_ID.to_le_bytes().to_vec();
        operands.extend_from_slice(&REF0);
        operands.extend_from_slice(&REF1);
        operands.extend_from_slice(&REF2);
        operands.extend_from_slice(&REF3);
        assert_eq!(
            cues_of(OP_SET_ACTOR_POS, &operands, vec![20, 40, 3, 512]),
            [EventCue::ActorPlace {
                actor: ActorLookup(NPC_SERVER_ID),
                position: crate::vm::scene::EventPosition {
                    x: 20,
                    z: 40,
                    y: 3,
                    heading: 512,
                },
            }]
        );
    }

    /// 0x7D runs the work-operand scheduler on the local player with the player
    /// as its own target — the rank-up animations, tag `main`, no helper remap
    /// (research/XiEvents/OpCodes/0x007D.md).
    #[test]
    fn local_player_scheduler_runs_on_the_player() {
        const WORK: u32 = 100;
        assert_eq!(
            cues_of(OP_LOCAL_PLAYER_SCHEDULER, &REF0, vec![WORK]),
            [EventCue::Scheduler {
                dat_id: LOCAL_PLAYER_SCHEDULER_DAT_ID_BASE + WORK,
                actor1: ActorLookup::LOCAL_PLAYER,
                actor2: ActorLookup::LOCAL_PLAYER,
                tag: MAGIC_ROUTINE_TAG,
                duration: SCHEDULER_DURATION_FROM_DAT,
            }]
        );
    }

    #[test]
    fn magic_twin_0xc4_case_past_two_casts_nothing() {
        let mut data = vec![OP_MAGIC_TWIN, 0x03];
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&ActorLookup::EVENT_ENTITY.0.to_le_bytes());
        data.extend_from_slice(&ActorLookup::LOCAL_PLAYER.0.to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![497]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), MAGIC_TWIN_SIZE);
        assert!(e.take_cues().is_empty());
    }

    #[test]
    fn playanim_still_advances_without_a_cue() {
        let size = OPCODE_META[OP_PLAYANIM as usize].size as usize;
        let mut data = vec![OP_PLAYANIM];
        data.resize(size, 0);
        data.push(OP_END);
        let mut event = vm(data, vec![]);
        assert_eq!(event.step(), StepResult::Done);
        assert!(event.take_cues().is_empty());
    }

    /// 0x2C's third operand is an ASCII action key, not a numeric id
    /// (research/XiEvents/OpCodes/0x002C.md).
    #[test]
    fn actor_motion_opcode_emits_its_ascii_action_key() {
        const KNEEL: FourCc = *b"kue0";
        let mut operands = NPC_SERVER_ID.to_le_bytes().to_vec();
        operands.extend_from_slice(&LOOKUP_EVENT_ENTITY.to_le_bytes());
        operands.extend_from_slice(&KNEEL);
        assert_eq!(
            cues_of(OP_SCHEDULOR, &operands, vec![]),
            [EventCue::ActorMotion {
                actor1: ActorLookup(NPC_SERVER_ID),
                actor2: ActorLookup::EVENT_ENTITY,
                key: KNEEL,
            }]
        );
    }

    /// 0x4E's hide flag is bit 0 of the byte after the opcode; the target is the
    /// lookup at +2 and the cue is event-scoped either way
    /// (research/XiEvents/OpCodes/0x004E.md).
    #[test]
    fn event_hide_opcode_emits_both_directions() {
        for (flag, hide) in [(1u8, true), (0, false)] {
            let mut operands = vec![flag];
            operands.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
            assert_eq!(
                cues_of(OP_EVENTHIDE, &operands, vec![]),
                [EventCue::ActorHide {
                    target: ActorLookup(NPC_SERVER_ID),
                    hide,
                }]
            );
        }
    }

    /// 0x59 cases 0 and 1 set the turn rate, and cases 2 and 3 the head look rate. The even case
    /// acts on the event entity and the odd case on the actor at +2.
    #[test]
    fn actor_rate_cases_name_their_actor_and_rate() {
        const PERCENT: i32 = 5;
        for (case, named, flag) in [
            (0u8, false, EventActorFlag::TurnRate { percent: PERCENT }),
            (1, true, EventActorFlag::TurnRate { percent: PERCENT }),
            (2, false, EventActorFlag::HeadLookRate { percent: PERCENT }),
            (3, true, EventActorFlag::HeadLookRate { percent: PERCENT }),
        ] {
            let mut operands = vec![case];
            if named {
                operands.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
            }
            operands.extend_from_slice(&[0, 0x80]);
            let target = if named {
                ActorLookup(NPC_SERVER_ID)
            } else {
                ActorLookup::EVENT_ENTITY
            };
            assert_eq!(
                cues_of(OP_ENTITYSPEED, &operands, vec![PERCENT as u32]),
                [EventCue::ActorFlag {
                    target,
                    flag,
                    set: true,
                }],
                "case {case}"
            );
        }
    }

    /// 0x59 case 5 sets or clears the floor-snap hold of the actor at +2. Woh Gates event 7 sets it
    /// on Arciela and Darrcuiln and the reference draws both while it holds.
    #[test]
    fn actor_floor_hold_case_sets_and_clears_the_snap_hold() {
        for (value, set) in [(1u8, true), (0, false)] {
            let mut operands = vec![0x05];
            operands.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
            operands.push(value);
            assert_eq!(
                cues_of(OP_ENTITYSPEED, &operands, vec![]),
                [EventCue::ActorFlag {
                    target: ActorLookup(NPC_SERVER_ID),
                    flag: EventActorFlag::FloorSnapHold,
                    set,
                }]
            );
        }
    }

    #[test]
    fn actor_event_field_subs_emit_their_cues_and_advance_by_reference_width() {
        const LEADER: u32 = NPC_SERVER_ID + 1;
        let actor = ActorLookup(NPC_SERVER_ID);
        let id = NPC_SERVER_ID.to_le_bytes();
        let ops = |sub: u8, tail: &[u8]| [&[sub][..], &id, tail].concat();
        let field = |actor, change| vec![EventCue::ActorEventField { actor, change }];
        let cases = [
            (
                1,
                ops(1, &REF0),
                vec![5],
                field(actor, ActorFieldChange::NameColour(5)),
            ),
            (
                2,
                ops(2, &REF0),
                vec![5],
                field(actor, ActorFieldChange::ResetNameColour),
            ),
            (
                3,
                ops(3, &REF0),
                vec![1],
                field(actor, ActorFieldChange::MotionTag(*b"kut4")),
            ),
            (3, ops(3, &REF0), vec![2], vec![]),
            (
                4,
                ops(4, &REF0),
                vec![1],
                field(actor, ActorFieldChange::MotionTag(*b"mou4")),
            ),
            (
                5,
                ops(5, &LEADER.to_le_bytes()),
                vec![],
                field(ActorLookup(LEADER), ActorFieldChange::Follow(actor)),
            ),
            (
                6,
                ops(6, &[]),
                vec![],
                field(actor, ActorFieldChange::Unfollow),
            ),
            (
                7,
                ops(7, &0x8000_0001u32.to_le_bytes()),
                vec![],
                field(actor, ActorFieldChange::Word20c(0x8000_0001)),
            ),
            (
                8,
                ops(8, &[]),
                vec![],
                field(actor, ActorFieldChange::Word20c(0)),
            ),
        ];
        for (sub, operands, refs, expected) in cases {
            assert_eq!(
                cues_of(OP_EVENT_WEATHER_FAMILY, &operands, refs),
                expected,
                "sub {sub}"
            );
        }
    }

    /// 0x97 carries the wind base at work operand +1 and the width at +3.
    #[test]
    fn wind_override_opcode_carries_both_operands() {
        let mut operands = REF0.to_vec();
        operands.extend_from_slice(&REF1);
        assert_eq!(
            cues_of(OP_WIND_OVERRIDE, &operands, vec![0, 1]),
            [EventCue::WindOverride { base: 0, width: 1 }]
        );
    }

    /// Whether `actor` is loaded or not, the VM steps the whole instruction.
    fn assert_width_kept(instruction: &[u8], references: Vec<u32>) {
        let op = instruction[0];
        for loaded in [true, false] {
            let mut data = instruction.to_vec();
            data.push(OP_END);
            let mut e = vm(data, references.clone());
            if loaded {
                e.set_actor_types(&bridge_types(NPC_SERVER_ID));
            }
            assert_eq!(e.actor_resolved(ActorLookup(NPC_SERVER_ID)), loaded);
            assert_eq!(e.step(), StepResult::Done, "op 0x{op:02X} loaded {loaded}");
            assert_eq!(
                e.exec_pointer(),
                instruction.len(),
                "op 0x{op:02X} loaded {loaded}"
            );
        }
    }

    /// 0xD8 sub 3, the shape at offset 0x75E of zone 51 event 519.
    #[test]
    fn actor_rotation_keeps_its_width_for_an_actor_that_is_not_loaded() {
        let mut instruction = vec![OP_ACTOR_ROTATION, 3];
        instruction.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        instruction.extend_from_slice(&REF0);
        assert_width_kept(&instruction, vec![1024]);
    }

    /// 0xD3 sub 0, the shape at offset 0x1B12 of zone 25 event 17.
    #[test]
    fn op_d3_keeps_its_width_for_an_actor_that_is_not_loaded() {
        const OP_D3: u8 = 0xD3;
        let mut instruction = vec![OP_D3, 0];
        instruction.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        assert_width_kept(&instruction, vec![]);
    }

    /// 0x33 acts on the event entity and takes its value from bit 0.
    #[test]
    fn snap_hold_opcode_sets_and_clears_on_the_event_entity() {
        for (value, set) in [(1u8, true), (0, false), (2, false)] {
            assert_eq!(
                cues_of(OP_EVENT_FLAG_SNAP_HOLD, &[value], vec![]),
                [EventCue::ActorFlag {
                    target: ActorLookup::EVENT_ENTITY,
                    flag: EventActorFlag::FloorSnapHold,
                    set,
                }]
            );
        }
    }

    /// 0x92 and 0x94 name their target at +2 and edit their own bit.
    #[test]
    fn extra_flag_opcodes_target_the_named_actor() {
        for (op, flag) in [
            (OP_ACTOR_FLAG_A, EventActorFlag::ExtraA),
            (OP_ACTOR_FLAG_B, EventActorFlag::ExtraB),
        ] {
            let mut operands = vec![1u8];
            operands.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
            assert_eq!(
                cues_of(op, &operands, vec![]),
                [EventCue::ActorFlag {
                    target: ActorLookup(NPC_SERVER_ID),
                    flag,
                    set: true,
                }]
            );
        }
    }

    /// 0x2F and 0x86 name their target at +2; the rest act on the event actor.
    #[test]
    fn render_flag_opcodes_set_their_own_bit() {
        for (op, flag) in [
            (OP_ACTOR_FLAG_2F, EventActorFlag::Op2f),
            (OP_ACTOR_FLAG_86, EventActorFlag::Op86),
        ] {
            let mut operands = vec![1u8];
            operands.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
            assert_eq!(
                cues_of(op, &operands, vec![]),
                [EventCue::ActorFlag {
                    target: ActorLookup(NPC_SERVER_ID),
                    flag,
                    set: true,
                }]
            );
        }
        for (op, flag) in [
            (OP_ACTOR_FLAG_61, EventActorFlag::Op61),
            (OP_ACTOR_FLAG_A4, EventActorFlag::OpA4),
            (OP_ACTOR_FLAG_A5, EventActorFlag::OpA5),
        ] {
            for (value, set) in [(1u8, true), (0, false), (2, false)] {
                assert_eq!(
                    cues_of(op, &[value], vec![]),
                    [EventCue::ActorFlag {
                        target: ActorLookup::EVENT_ENTITY,
                        flag,
                        set,
                    }]
                );
            }
        }
    }

    /// 0x7C names its target at +2 like 0x2F, but any nonzero sub byte sets.
    #[test]
    fn op_7c_sets_on_a_nonzero_sub_byte() {
        for (value, set) in [(1u8, true), (0, false), (2, true)] {
            let mut operands = vec![value];
            operands.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
            assert_eq!(
                cues_of(OP_ACTOR_FLAG_7C, &operands, vec![]),
                [EventCue::ActorFlag {
                    target: ActorLookup(NPC_SERVER_ID),
                    flag: EventActorFlag::Op7c,
                    set,
                }]
            );
        }
    }

    /// 0x84 always sends the rebuild request; 0xC0 takes bit 0 of work operand +1.
    #[test]
    fn set_only_and_work_operand_flag_opcodes() {
        assert_eq!(
            cues_of(OP_ACTOR_MODEL_REBUILD, &[], vec![]),
            [EventCue::ActorFlag {
                target: ActorLookup::EVENT_ENTITY,
                flag: EventActorFlag::ModelRebuild,
                set: true,
            }]
        );
        for (value, set) in [(1u32, true), (0, false), (2, false)] {
            assert_eq!(
                cues_of(OP_ACTOR_FLAG_C0, &REF0, vec![value]),
                [EventCue::ActorFlag {
                    target: ActorLookup::EVENT_ENTITY,
                    flag: EventActorFlag::OpC0,
                    set,
                }]
            );
        }
    }

    /// 0x95 enters event-model mode with a two-bit variant; 0x96 leaves it.
    #[test]
    fn model_mode_opcodes_carry_the_variant() {
        let cue = |flag, set| EventCue::ActorFlag {
            target: ActorLookup::EVENT_ENTITY,
            flag,
            set,
        };
        assert_eq!(
            cues_of(OP_ACTOR_MODEL_ENTER, &REF0, vec![3]),
            [
                cue(EventActorFlag::ModelMode, true),
                cue(EventActorFlag::ModelVariantLow, true),
                cue(EventActorFlag::ModelVariantHigh, true),
            ]
        );
        assert_eq!(
            cues_of(OP_ACTOR_MODEL_ENTER, &REF0, vec![2]),
            [
                cue(EventActorFlag::ModelMode, true),
                cue(EventActorFlag::ModelVariantLow, false),
                cue(EventActorFlag::ModelVariantHigh, true),
            ]
        );
        assert_eq!(
            cues_of(OP_ACTOR_MODEL_LEAVE, &[], vec![]),
            [cue(EventActorFlag::ModelMode, false)]
        );
    }

    /// `OP_EVENT_HIDE_SELF` carries no target operand: it hides/shows the
    /// event's own entity.
    #[test]
    fn event_hide_self_opcode_targets_the_event_entity() {
        for (flag, hide) in [(1u8, true), (0, false)] {
            assert_eq!(
                cues_of(OP_EVENT_HIDE_SELF, &[flag], vec![]),
                [EventCue::ActorHide {
                    target: ActorLookup::EVENT_ENTITY,
                    hide,
                }]
            );
        }
    }

    #[test]
    fn map_tutorial_opcode_resolves_its_work_operands() {
        let mut ops = vec![OP_MAP_TUTORIAL];
        for sel in [0x8001u16, 0x8002, 0x8003] {
            ops.extend_from_slice(&sel.to_le_bytes());
        }
        assert_eq!(
            cues_of(OP_MAP_TUTORIAL, &ops[1..], vec![0, 230, 3, 0x100]),
            [EventCue::MapOpen {
                map_id: 230,
                submap: Some(3),
                tutorial: true
            }]
        );
    }

    /// `OP_MAP_MARKER` carries the marker's zone id and milli-unit position in
    /// work slots and its 16-byte name inline; underscores become spaces.
    #[test]
    fn map_marker_opcode_carries_position_and_rewritten_name() {
        let mut ops = vec![OP_MAP_MARKER];
        for sel in [0x8001u16, 0x8002, 0x8003, 0x8004] {
            ops.extend_from_slice(&sel.to_le_bytes());
        }
        let mut name = [0u8; 16];
        name[..7].copy_from_slice(b"Ailevia");
        ops.extend_from_slice(&name);
        assert_eq!(
            cues_of(
                OP_MAP_MARKER,
                &ops[1..],
                vec![0, 230, 7, (-10264i32) as u32, (-363i32) as u32]
            ),
            [EventCue::MapMarker {
                map_id: 230,
                slot: 7,
                x_milli: -10264,
                y_milli: -363,
                name: *b"Ailevia\0\0\0\0\0\0\0\0\0",
            }]
        );

        let mut underscored = [0u8; 16];
        underscored[..9].copy_from_slice(b"some_name");
        let mut ops2 = vec![OP_MAP_MARKER];
        for sel in [0x8001u16, 0x8002, 0x8003, 0x8004] {
            ops2.extend_from_slice(&sel.to_le_bytes());
        }
        ops2.extend_from_slice(&underscored);
        assert_eq!(
            cues_of(
                OP_MAP_MARKER,
                &ops2[1..],
                vec![0, 230, 7, (-10264i32) as u32, (-363i32) as u32]
            ),
            [EventCue::MapMarker {
                map_id: 230,
                slot: 7,
                x_milli: -10264,
                y_milli: -363,
                name: *b"some name\0\0\0\0\0\0\0",
            }]
        );
    }

    /// 0x8D opens the map on its zone and page operands, help off.
    #[test]
    fn open_map_page_opcode_names_its_page() {
        let mut ops = REF1.to_vec();
        ops.extend_from_slice(&REF2);
        assert_eq!(
            cues_of(OP_OPEN_MAP_PAGE, &ops, vec![0, 238, 1]),
            [EventCue::MapOpen {
                map_id: 238,
                submap: Some(1),
                tutorial: false
            }]
        );
    }

    /// 0xA8 case 0 loads the named zone's page and clears the slot, case 1
    /// clears it on the loaded page, and another case only advances.
    #[test]
    fn map_slot_reset_loads_the_page_and_clears_the_slot() {
        for (case, expected) in [
            (
                0,
                vec![
                    EventCue::MapPageLoad { map_id: 111 },
                    EventCue::MapMarkerRemove {
                        map_id: Some(111),
                        slot: 2,
                    },
                ],
            ),
            (
                1,
                vec![EventCue::MapMarkerRemove {
                    map_id: None,
                    slot: 2,
                }],
            ),
            (2, vec![]),
        ] {
            let data = vec![OP_MAP_SLOT_RESET, case, 0x00, 0x80, 0x01, 0x80, OP_END];
            let mut e = vm(data, vec![111, 2]);
            assert_eq!(step_through_yields(&mut e), StepResult::Done);
            assert_eq!(e.take_cues(), expected, "case {case}");
        }
    }

    /// 0xB8 reads 0x8B's operands two bytes later, after its page operand.
    /// Zelala's first Windurst Waters marker (zone 238 event 960).
    #[test]
    fn page_marker_opcode_skips_the_page_and_rewrites_the_name() {
        let mut ops = Vec::new();
        for sel in [0x8001u16, 0x8002, 0x8003, 0x8004, 0x8005] {
            ops.extend_from_slice(&sel.to_le_bytes());
        }
        let mut name = [0u8; 16];
        name[..15].copy_from_slice(b"Melody_Minstrel");
        ops.extend_from_slice(&name);
        assert_eq!(
            cues_of(
                OP_MAP_PAGE_MARKER,
                &ops,
                vec![0, 238, 1, 1, (-46430i32) as u32, 212363]
            ),
            [EventCue::MapMarker {
                map_id: 238,
                slot: 1,
                x_milli: -46430,
                y_milli: 212363,
                name: *b"Melody Minstrel\0",
            }]
        );
    }

    /// 0xB9 case 0 names the zone, case 1 the open map; other cases emit
    /// nothing. Every case is 8 bytes wide.
    #[test]
    fn marker_remove_opcode_clears_by_case() {
        let operands = |case: u8| {
            let mut ops = vec![case];
            for sel in [REF1, REF2, REF3] {
                ops.extend_from_slice(&sel);
            }
            ops
        };
        let refs = vec![0, 239, 0, 8];
        assert_eq!(
            cues_of(OP_MAP_MARKER_REMOVE, &operands(0), refs.clone()),
            [EventCue::MapMarkerRemove {
                map_id: Some(239),
                slot: 8
            }]
        );
        assert_eq!(
            cues_of(OP_MAP_MARKER_REMOVE, &operands(1), refs.clone()),
            [EventCue::MapMarkerRemove {
                map_id: None,
                slot: 8
            }]
        );
        assert!(cues_of(OP_MAP_MARKER_REMOVE, &operands(2), refs).is_empty());
    }

    /// `OP_OPEN_MAP` opens the map on the work-slot zone id, sub-menus
    /// hidden (research/XiEvents/OpCodes/0x0089.md).
    #[test]
    fn open_map_opcode_emits_the_open_cue() {
        assert_eq!(
            cues_of(OP_OPEN_MAP, &REF1, vec![0, 230]),
            [EventCue::MapOpen {
                map_id: 230,
                submap: None,
                tutorial: false
            }]
        );
    }

    /// 0xD4 case 0 runs the 0x24 query with its operands one byte later: the
    /// message at +2, the default option at +4 and the hide mask at +6. It
    /// asks for the map preview and opens no interactive map.
    #[test]
    fn map_query_case0_asks_for_the_preview_and_parks_on_the_answer() {
        let mut data = vec![OP_MAP_QUERY, 0x00];
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&REF1);
        data.extend_from_slice(&REF2);
        data.push(OP_END);
        let mut e = vm(data, vec![500, 0, 0b101]);
        e.set_current_zone(283);
        assert_eq!(
            e.step(),
            StepResult::AwaitChoice(EventChoice {
                message_id: 500,
                speaker_index: 5,
                default_index: 0,
                params: vec![],
                hide_mask: 0b101,
                map_preview: true,
                map_rows: vec![],
                item_rows: vec![],
            })
        );
        assert!(
            e.take_cues().is_empty(),
            "the preview is not a map open cue"
        );
        e.select_choice(Some(1));
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 8, "case 0 advances its 8-byte width");
    }

    /// 0xD4 case 1 gives an option row its map marker. The next map query
    /// carries the rows, and its answer clears them.
    #[test]
    fn map_query_case1_gives_a_row_its_marker() {
        // Row References[3] = 2 gets marker (category References[1] = 0, id References[4] = 11).
        let mut data = vec![OP_MAP_QUERY, 0x01];
        data.extend_from_slice(&REF3);
        data.extend_from_slice(&REF1);
        data.extend_from_slice(&[0x04, 0x80]);
        for _ in 0..2 {
            data.extend_from_slice(&[OP_MAP_QUERY, 0x00]);
            data.extend_from_slice(&REF0);
            data.extend_from_slice(&REF1);
            data.extend_from_slice(&REF1);
        }
        data.push(OP_END);
        let mut e = vm(data, vec![500, 0, 0, 2, 11]);
        let rows = |step| match step {
            StepResult::AwaitChoice(choice) => choice.map_rows,
            other => panic!("not a query: {other:?}"),
        };
        assert_eq!(
            rows(e.step()),
            [(
                2,
                MapMarkerRef {
                    category: 0,
                    id: 11
                }
            )]
        );
        e.select_choice(Some(0));
        assert!(rows(e.step()).is_empty(), "the answer cleared the rows");
    }

    /// 0x3D clears a bit that 0x3C set, and 0x3F stores a signed remainder.
    #[test]
    fn bit_clear_and_remainder_write_their_destination() {
        let work_zone = |slot: u16| (WORK_ZONE_BASE as u16 + slot).to_le_bytes();
        let mut data = Vec::new();
        for (op, bit) in [
            (OP_BITARRAY_SET, REF1),
            (OP_BITARRAY_SET, REF2),
            (OP_BITARRAY_CLEAR, REF1),
        ] {
            data.push(op);
            data.extend_from_slice(&work_zone(5));
            data.extend_from_slice(&bit);
            data.extend_from_slice(&REF3); // one word
        }
        data.push(OP_MOD);
        data.extend_from_slice(&work_zone(6));
        data.extend_from_slice(&[0x04, 0x80]); // -7
        data.extend_from_slice(&REF1); // 3
        data.push(OP_END);
        let mut e = vm(data, vec![0, 3, 5, 1, -7i32 as u32]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(5), 1 << 5, "bit 3 is clear and bit 5 stays set");
        assert_eq!(
            e.work_zone(6),
            -1,
            "the remainder keeps the sign of the dividend"
        );
    }

    #[test]
    fn language_code_stores_the_english_value() {
        let dest = (WORK_ZONE_BASE as u16 + 2).to_le_bytes();
        let mut e = vm(vec![OP_LANGUAGE_CODE, dest[0], dest[1], OP_END], vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(2), LANGUAGE_CODE_ENGLISH);
    }

    /// 0xB1 sub 2 stores 1, subs 0 and 1 store 0, and another sub leaves the operand alone.
    /// All step 4.
    #[test]
    fn client_word_stores_the_baseline_settings() {
        const BEFORE: i32 = 7;
        let dest = (WORK_ZONE_BASE as u16 + 2).to_le_bytes();
        for (sub, stored) in [(CLIENT_WORD_CONSTANT, 1), (0, 0), (1, 0), (3, BEFORE)] {
            let mut e = vm(vec![OP_CLIENT_WORD, sub, dest[0], dest[1], OP_END], vec![]);
            e.work_zone.lock().unwrap()[2] = BEFORE as _;
            assert_eq!(e.step(), StepResult::Done);
            assert_eq!(e.work_zone(2), stored, "sub {sub}");
            assert_eq!(e.exec_pointer(), 4, "sub {sub}");
        }
    }

    /// 0x9D case 5 writes through a table of work operands in the event data
    /// and case 0 reads through it. The table operand is a byte offset.
    #[test]
    fn indexed_work_access_goes_through_a_table_of_operands() {
        const TABLE: u16 = 17;
        let work_zone = |slot: u16| (WORK_ZONE_BASE as u16 + slot).to_le_bytes();
        let mut data = vec![OP_STRINGOPS, INDEXED_SET];
        data.extend_from_slice(&TABLE.to_le_bytes());
        data.extend_from_slice(&REF1); // value 77
        data.extend_from_slice(&REF2); // index 1
        data.extend_from_slice(&[OP_STRINGOPS, INDEXED_GET]);
        data.extend_from_slice(&TABLE.to_le_bytes());
        data.extend_from_slice(&work_zone(7)); // destination
        data.extend_from_slice(&REF2); // index 1
        data.push(OP_END);
        assert_eq!(data.len(), usize::from(TABLE));
        data.extend_from_slice(&work_zone(5));
        data.extend_from_slice(&work_zone(6));
        let mut e = vm(data, vec![0, 77, 1]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(5), 0, "entry 0 is not written");
        assert_eq!(e.work_zone(6), 77, "the write went to entry 1");
        assert_eq!(e.work_zone(7), 77, "the read came from entry 1");
    }

    /// 0x9D case 7 calls the code offset at entry `index` of a table in the
    /// event data and returns past its own 6 bytes. Layout: [0..6] the call
    /// with index ref[0] (=1); [6] END; [7..11] entry 0's body; [11..15]
    /// entry 1's body; [15..19] the table.
    #[test]
    fn indexed_call_runs_the_table_entry_and_returns_past_the_call() {
        const TABLE: u16 = 15;
        let work_zone = |slot: u16| (WORK_ZONE_BASE as u16 + slot).to_le_bytes();
        let mut data = vec![OP_STRINGOPS, INDEXED_CALL];
        data.extend_from_slice(&TABLE.to_le_bytes());
        data.extend_from_slice(&REF0);
        data.push(OP_END);
        for slot in [3, 4] {
            data.push(OP_SET_ONE);
            data.extend_from_slice(&work_zone(slot));
            data.push(OP_RETURN);
        }
        assert_eq!(data.len(), usize::from(TABLE));
        data.extend_from_slice(&7u16.to_le_bytes());
        data.extend_from_slice(&11u16.to_le_bytes());
        let mut e = vm(data, vec![1]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 6, "the return lands past the call");
        assert_eq!(e.work_zone(3), 0, "entry 0 does not run");
        assert_eq!(e.work_zone(4), 1, "entry 1 runs");
        assert_eq!(e.actor_state.lock().unwrap().jump_index, 0);
    }

    /// 0x83 stores the zone-in synced clock and steps 3; with param 0 left at
    /// zero, `MOD 864` still yields the clock phase (the port attendants).
    #[test]
    fn game_clock_store_feeds_the_attendant_phase() {
        let z2 = (WORK_ZONE_BASE as u16 + 2).to_le_bytes();
        let mut data = vec![OP_GAME_CLOCK];
        data.extend_from_slice(&z2);
        data.push(OP_MOD);
        data.extend_from_slice(&(WORK_ZONE_BASE as u16 + 3).to_le_bytes());
        data.extend_from_slice(&z2);
        data.extend_from_slice(&REF1); // 864
        data.push(OP_END);
        let mut e = vm(data.clone(), vec![0, 864]);
        e.set_game_clock(ClientGameClock::frozen(1_000_000));
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(2), 1_000_000);
        assert_eq!(e.work_zone(3), 1_000_000 % 864);

        let mut unsynced = vm(data, vec![0, 864]);
        assert_eq!(unsynced.step(), StepResult::Done);
        assert_eq!(unsynced.work_zone(2), 0, "no clock leaves the operand");
    }

    /// 0xAA at the epoch, and at year 888, month 4, day 5, 05:30 (day 814,
    /// weekday 814 mod 8 = 6, moon step 814 / 7 mod 12 = 8).
    #[test]
    fn calendar_split_writes_the_seven_fields_and_steps_17() {
        assert_eq!(vana_calendar(0), [886, 1, 1, 0, 0, 0, 0]);
        let seconds =
            2 * VANA_YEAR_SECS + 3 * VANA_MONTH_SECS + 4 * VANA_DAY_SECS + 5 * VANA_HOUR_SECS + 72;
        assert_eq!(vana_calendar(seconds), [888, 4, 5, 6, 5, 30, 8]);
        assert_eq!(vana_calendar(VANA_DAY_SECS - 1)[4..6], [23, 59]);

        let work_zone = |slot: u16| (WORK_ZONE_BASE as u16 + slot).to_le_bytes();
        let mut data = vec![OP_CALENDAR_SPLIT];
        data.extend_from_slice(&REF0);
        for slot in 3..10 {
            data.extend_from_slice(&work_zone(slot));
        }
        data.push(OP_END);
        assert_eq!(data.len(), CALENDAR_SPLIT_SIZE + 1);
        let mut e = vm(data, vec![seconds]);
        assert_eq!(e.step(), StepResult::Done);
        let fields: Vec<i32> = (3..10).map(|slot| e.work_zone(slot)).collect();
        assert_eq!(fields, [888, 4, 5, 6, 5, 30, 8]);
    }

    /// `71 12 <type> <limit>` then `71 11 <dest>`, the Chocobet casket shape.
    fn text_input_script() -> Vec<u8> {
        let mut data = vec![OP_MENU, TEXT_INPUT_OPEN_LIMITED];
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&[1, 0x80]);
        data.extend_from_slice(&[OP_MENU, TEXT_INPUT_POLL]);
        data.extend_from_slice(&(WORK_ZONE_BASE as u16 + 3).to_le_bytes());
        data.push(OP_END);
        data
    }

    /// Case 0x12 opens the window with type operand + 1 and the limit
    /// operand; the poll holds in place, and the task parks as a frame.
    #[test]
    fn text_input_open_holds_the_poll_until_answered() {
        let mut e = vm(text_input_script(), vec![0, 4]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.text_input(),
            Some(EventTextInput {
                kind: EventTextInputKind::Number,
                window: 1,
                max_len: 4
            })
        );
        assert_eq!(e.exec_pointer(), 6);
        assert_eq!(e.park(), Park::Frame);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 6);

        e.submit_text_input(Some("47"));
        assert_eq!(e.text_input(), None);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(3), 47);
    }

    /// The cancel path zeroes the reply, so the poll writes 0 even after an
    /// earlier answer. Case 0x10 has the fixed limit of 8.
    #[test]
    fn text_input_cancel_writes_zero_and_case_0x10_limits_to_8() {
        let mut data = vec![OP_MENU, TEXT_INPUT_OPEN];
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&[OP_MENU, TEXT_INPUT_POLL]);
        data.extend_from_slice(&(WORK_ZONE_BASE as u16 + 3).to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![u32::MAX]);
        e.submit_text_input(Some("12"));
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.text_input(),
            Some(EventTextInput {
                kind: EventTextInputKind::Number,
                window: 0,
                max_len: TEXT_INPUT_FIXED_LIMIT
            })
        );
        e.submit_text_input(None);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(3), 0);
    }

    /// A poll with no open window reads the last reply at once and steps 4.
    #[test]
    fn text_input_poll_without_a_window_reads_the_buffer() {
        let mut data = vec![OP_MENU, TEXT_INPUT_POLL_ALT];
        data.extend_from_slice(&(WORK_ZONE_BASE as u16 + 3).to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        e.submit_text_input(Some(" -305x"));
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(3), -305);
    }

    /// `71 00` opens a 16-byte string window (type 0); `71 01` sends the reply
    /// as a TextReply scene action; `71 02` holds for s2c 0x052 case 3.
    #[test]
    fn string_text_input_sends_the_reply_and_waits_for_the_server() {
        let data = vec![
            OP_MENU,
            TEXT_STRING_OPEN,
            OP_MENU,
            TEXT_STRING_SEND,
            OP_MENU,
            TEXT_STRING_WAIT,
            OP_END,
        ];
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.text_input(),
            Some(EventTextInput {
                kind: EventTextInputKind::Text,
                window: 0,
                max_len: 16
            })
        );
        assert_eq!(e.exec_pointer(), 2);
        // The send holds while the player has not answered.
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 2);
        assert!(e.take_scene_actions().is_empty());

        e.submit_text_input(Some("Surveytwon"));
        assert_eq!(e.text_input(), None);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 4);
        let mut reply = [0u8; 16];
        reply[..10].copy_from_slice(b"Surveytwon");
        assert_eq!(
            e.take_scene_actions(),
            [scene::SceneAction::TextReply(reply)]
        );
        // The server wait holds until 0x052 case 3 clears it.
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 4);
        assert_eq!(e.park(), Park::Yield);
        e.acknowledge_text_server_wait();
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 6);
        assert_eq!(e.step(), StepResult::Done);
    }

    /// `71 30` opens a typed string window with the work operand + 3; `71 31`
    /// copies the reply into the work string its +2 operand selects.
    #[test]
    fn typed_string_input_writes_the_reply_to_a_work_string() {
        let mut data = vec![OP_MENU, TEXT_STRING_OPEN_TYPED];
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&[OP_MENU, TEXT_STRING_READ, 0x00, 0x00]);
        data.push(OP_END);
        let mut e = vm(data, vec![0]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.text_input(),
            Some(EventTextInput {
                kind: EventTextInputKind::Text,
                window: 3,
                max_len: 16
            })
        );
        assert_eq!(e.exec_pointer(), 4);
        assert_eq!(e.step(), StepResult::Waiting);
        e.submit_text_input(Some("Kurou-Morou"));
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 8);
        let mut reply = [0u8; 16];
        reply[..11].copy_from_slice(b"Kurou-Morou");
        assert_eq!(work_str(&e, 0), reply);
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn inline_herd_names_use_overlapping_extension_words() {
        let mut data = Vec::new();
        for (word, row) in [(3, 1), (6, 2)] {
            data.extend_from_slice(&[
                OP_STRINGOPS,
                INLINE_STRING_READ,
                29,
                0,
                word,
                0x17,
                row,
                0x80,
            ]);
        }
        for (word, slot) in [(3, 0), (6, 1)] {
            data.extend_from_slice(&[OP_WINDOW, EVENT_STRING_WRITE, word, 0x17, slot, 0x80]);
        }
        data.push(OP_END);
        for name in ["Bull", "Cow", "[Herd1]"] {
            let mut bytes = [0; 16];
            bytes[..name.len()].copy_from_slice(name.as_bytes());
            data.extend_from_slice(&bytes);
        }
        let mut e = vm(data, vec![0, 1, 2]);
        assert_eq!(e.step(), StepResult::Done);
        let slots = e.event_strings();
        assert_eq!(&slots[0][..4], b"Cow\0");
        assert_eq!(&slots[1][..8], b"[Herd1]\0");
    }

    #[test]
    fn leading_int_reads_like_c_atoi() {
        assert_eq!(leading_int(b" 12a"), 12);
        assert_eq!(leading_int(b"-5\0\0"), -5);
        assert_eq!(leading_int(b"+7"), 7);
        assert_eq!(leading_int(b""), 0);
        assert_eq!(leading_int(b"abc"), 0);
        assert_eq!(leading_int(b"1\x002"), 1);
        assert_eq!(leading_int(b"99999999999"), i32::MAX);
    }

    /// 16-byte string table entries, as block 226 of the zone 230 event DAT
    /// holds them: "G", then "Ace" with a 16th byte that must not survive.
    fn word_table() -> Vec<u8> {
        let mut table = vec![0u8; 32];
        table[0] = b'G';
        table[16..19].copy_from_slice(b"Ace");
        table[31] = b'!';
        table
    }

    /// 0x9D case 2 registers table 0 at the block's event data + 27; case 4
    /// copies entry 1 into work string 0x37 with byte 15 cleared; 0xB4 case 4
    /// writes it to slot 1, and slot 9 lands in slot 0.
    #[test]
    fn string_tables_feed_work_strings_and_slot_writes() {
        let mut data = vec![OP_STRINGOPS, STRING_TABLE_REGISTER, 27, 0, 0x00, 0x80];
        data.extend_from_slice(&[OP_STRINGOPS, STRING_TABLE_READ, 0x00, 0x80, 0x37, 0x00]);
        data.extend_from_slice(&[0x01, 0x80]);
        data.extend_from_slice(&[OP_WINDOW, EVENT_STRING_WRITE, 0x37, 0x00, 0x01, 0x80]);
        data.extend_from_slice(&[OP_WINDOW, EVENT_STRING_WRITE, 0x37, 0x00, 0x02, 0x80]);
        data.push(OP_END);
        assert_eq!(data.len(), 27);
        data.extend_from_slice(&word_table());
        let mut e = vm(data, vec![0, 1, 9]);
        assert_eq!(e.step(), StepResult::Done);
        let mut ace = [0u8; 16];
        ace[..3].copy_from_slice(b"Ace");
        assert_eq!(work_str(&e, 0x37), ace);
        let slots = e.event_strings();
        assert_eq!(slots[1], ace);
        assert_eq!(slots[0], ace);
    }

    /// Case 4 on a table nobody registered leaves the work string as it was.
    #[test]
    fn an_unregistered_string_table_writes_nothing() {
        let mut data = vec![OP_STRINGOPS, STRING_TABLE_READ, 0x00, 0x80, 0x37, 0x00];
        data.extend_from_slice(&[0x00, 0x80, OP_END]);
        let mut e = vm(data, vec![5]);
        set_work_str(&e, 0x37, *b"keep\0\0\0\0\0\0\0\0\0\0\0\0");
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(&work_str(&e, 0x37)[..4], b"keep");
    }

    /// A request task registers the table in its own block, and the master
    /// that waited on it (0x29) reads the entry: the event 823 word fetch.
    #[test]
    fn a_request_task_registers_the_table_the_master_reads() {
        let mut master = vec![OP_REQSET_PRIORITY];
        master.extend_from_slice(&reqset_operands(0, NPC_SERVER_ID, 1));
        master.extend_from_slice(&[OP_STRINGOPS, STRING_TABLE_READ, 0x00, 0x10, 0x37, 0x00]);
        master.extend_from_slice(&[0x01, 0x10]);
        master.extend_from_slice(&[OP_WINDOW, EVENT_STRING_WRITE, 0x37, 0x00, 0x00, 0x10]);
        master.push(OP_END);
        let mut npc = vec![
            OP_STRINGOPS,
            STRING_TABLE_REGISTER,
            7,
            0,
            0x00,
            0x80,
            OP_END,
        ];
        npc.extend_from_slice(&word_table());
        let mut e = scene_vm_refs(master, npc, vec![0]);
        e.work_zone.lock().unwrap()[1] = 1;
        for _ in 0..8 {
            if e.step() == StepResult::Idle {
                break;
            }
        }
        assert_eq!(&e.event_strings()[0][..4], b"Ace\0");
    }

    /// Case 3 reads an entry as an operand word through the registering
    /// block's References: the Porter Moogle slip list (zone 231 event 874),
    /// whose request task registers item ids the master counts.
    #[test]
    fn an_operand_table_entry_resolves_through_the_registering_block() {
        let mut master = vec![OP_REQSET_PRIORITY];
        master.extend_from_slice(&reqset_operands(0, NPC_SERVER_ID, 1));
        master.extend_from_slice(&[OP_STRINGOPS, TABLE_OPERAND_READ, 0x00, 0x10, 0x05, 0x10]);
        master.extend_from_slice(&[0x01, 0x10, OP_END]);
        let mut npc = vec![
            OP_STRINGOPS,
            STRING_TABLE_REGISTER,
            7,
            0,
            0x00,
            0x80,
            OP_END,
        ];
        npc.extend_from_slice(&[0x01, 0x80, 0x02, 0x80]);
        let mut e = scene_vm_refs(master, npc, vec![0, 111, 16084]);
        e.work_zone.lock().unwrap()[1] = 1;
        for _ in 0..8 {
            if e.step() == StepResult::Idle {
                break;
            }
        }
        assert_eq!(e.work_zone(5), 16084);
    }

    /// Case 0x0D reads entry 0 for an index at or past its bound; case 3 reads
    /// the index it names.
    #[test]
    fn a_bounded_operand_table_read_falls_back_to_entry_zero() {
        const TABLE: u8 = 25;
        let mut data = vec![OP_STRINGOPS, STRING_TABLE_REGISTER, TABLE, 0, 0x00, 0x80];
        data.extend_from_slice(&[OP_STRINGOPS, TABLE_OPERAND_READ_BOUNDED, 0x00, 0x80]);
        data.extend_from_slice(&[0x05, 0x10, 0x01, 0x80, 0x02, 0x80]);
        data.extend_from_slice(&[OP_STRINGOPS, TABLE_OPERAND_READ, 0x00, 0x80, 0x06, 0x10]);
        data.extend_from_slice(&[0x05, 0x80, OP_END]);
        assert_eq!(data.len(), usize::from(TABLE));
        data.extend_from_slice(&[0x03, 0x80, 0x04, 0x80]);
        let mut e = vm(data, vec![0, 3, 2, 77, 88, 1]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(5), 77);
        assert_eq!(e.work_zone(6), 88);
    }

    /// Case 0x0C is the only registration in four events, such as zone 230 event 3610, whose
    /// menu rows then come from the table.
    #[test]
    fn a_bounded_table_registration_falls_back_to_table_zero() {
        const TABLE: u8 = 17;
        for (index, bound, read) in [(0, 0, 77), (0, 2, 77), (2, 2, 77), (1, 2, 42), (1, 0, 42)] {
            let mut data = vec![OP_STRINGOPS, STRING_TABLE_REGISTER_BOUNDED, TABLE, 0];
            data.extend_from_slice(&[0x01, 0x80, 0x02, 0x80]);
            data.extend_from_slice(&[OP_STRINGOPS, TABLE_OPERAND_READ, 0x00, 0x80, 0x05, 0x10]);
            data.extend_from_slice(&[0x00, 0x80, OP_END]);
            assert_eq!(data.len(), usize::from(TABLE));
            data.extend_from_slice(&[0x03, 0x80]);
            let mut e = vm(data, vec![0, index, bound, 77]);
            e.work_zone.lock().unwrap()[5] = 42;
            assert_eq!(e.step(), StepResult::Done);
            assert_eq!(e.work_zone(5), read, "index {index} bound {bound}");
        }
    }

    /// Case 3 on a table nobody registered leaves its destination as it was.
    #[test]
    fn an_unregistered_operand_table_writes_nothing() {
        let mut data = vec![OP_STRINGOPS, TABLE_OPERAND_READ, 0x00, 0x80, 0x05, 0x10];
        data.extend_from_slice(&[0x00, 0x80, OP_END]);
        let mut e = vm(data, vec![0]);
        e.work_zone.lock().unwrap()[5] = 42;
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(5), 42);
    }

    /// 0x9D case 7 shares 0x1A's jump stack: a full stack yields in place
    /// and parks as CallStackFull, and an entry outside the event data stops
    /// the VM rather than jumping to a guessed offset.
    #[test]
    fn indexed_call_yields_on_a_full_stack_and_stops_outside_the_data() {
        let call = |table: u16| {
            let mut data = vec![OP_STRINGOPS, INDEXED_CALL];
            data.extend_from_slice(&table.to_le_bytes());
            data.extend_from_slice(&REF0);
            data.extend_from_slice(&[OP_END, 0, 0]);
            data
        };
        let mut e = vm(call(6), vec![0]);
        e.actor_state.lock().unwrap().jump_index = JUMP_STACK_LEN;
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 0);
        assert_eq!(e.park(), Park::CallStackFull);

        let mut e = vm(call(8), vec![0]);
        assert_eq!(e.step(), StepResult::Unimplemented(OP_STRINGOPS));
        assert_eq!(e.exec_pointer(), 0);
        assert_eq!(e.actor_state.lock().unwrap().jump_index, 0);
    }

    /// Work operands 0x1700..0x171F are message parameters 8..39. A query
    /// after a write there carries all forty parameters.
    #[test]
    fn the_parameter_extension_follows_the_packet_parameters() {
        // The store opcode: destination operand, then source operand.
        let mut data = vec![OP_GET_STORE];
        data.extend_from_slice(&(PARAM_EXT_BASE as u16 + 9).to_le_bytes());
        data.extend_from_slice(&REF1);
        data.push(OP_QUERY);
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);
        data.push(OP_QUERYWAIT);
        data.push(OP_END);
        let mut e = EventVm::start(&block(data, vec![500, 230]), 7, 5, vec![4]).unwrap();
        let StepResult::AwaitChoice(choice) = e.step() else {
            panic!("not a query");
        };
        assert_eq!(choice.params.len(), EVENT_PARAM_COUNT + PARAM_EXT_LEN);
        assert_eq!(choice.params[0], 4);
        assert_eq!(choice.params[17], 230);
    }

    /// 0xD4 case 2 runs the 0x24 query helper without the map, parking on the
    /// answer (research/XiEvents/OpCodes/0x00D4.md).
    #[test]
    fn map_query_case2_parks_on_the_answer_without_the_map() {
        let mut data = vec![OP_MAP_QUERY, 0x02];
        data.extend_from_slice(&REF0);
        data.extend_from_slice(&REF1);
        data.extend_from_slice(&[0x00, 0x00]);
        data.push(OP_END);
        let mut e = vm(data, vec![500, 0]);
        e.set_current_zone(283);
        assert_eq!(
            e.step(),
            StepResult::AwaitChoice(EventChoice {
                message_id: 500,
                speaker_index: 5,
                default_index: 0,
                params: vec![],
                hide_mask: 0,
                map_preview: false,
                map_rows: vec![],
                item_rows: vec![],
            })
        );
        assert!(e.take_cues().is_empty(), "case 2 opens no map");
        e.select_choice(Some(1));
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 8);
    }

    /// 0xD4 case 3 gives an option row its item: `D4 03 <slot> <item>`, two
    /// work operands (docs/event-map-query-observations.md R1, R3). The
    /// item-aware query (case 2) carries the items, and its answer clears
    /// them, as on the Dremi temporary-item menu
    /// (docs/event-item-row-descriptors-dremi-survey-131d-w340-20261208.json).
    #[test]
    fn map_query_case3_gives_a_row_its_item() {
        let imm = |index: u8| [index, 0x80];
        // References: 0 = message 7604, 1 = row 0, 2 = row 1, 3 = row 2,
        // 4 and 5 = items, 6 = slot 40, 7 = the hidden-help word.
        let refs = vec![7604, 0, 1, 2, 4181, 4202, 40, 0xFFFF];
        let mut data = Vec::new();
        for (slot, item) in [(2, 4), (3, 5), (6, 4), (1, 7)] {
            data.extend_from_slice(&[OP_MAP_QUERY, 0x03]);
            data.extend_from_slice(&imm(slot));
            data.extend_from_slice(&imm(item));
        }
        assert_eq!(data.len(), 4 * 6, "case 3 is six bytes wide");
        for _ in 0..2 {
            data.extend_from_slice(&[OP_MAP_QUERY, 0x02]);
            data.extend_from_slice(&imm(0));
            data.extend_from_slice(&imm(1));
            data.extend_from_slice(&imm(1));
        }
        data.push(OP_END);
        let mut e = vm(data, refs);
        let items = |step| match step {
            StepResult::AwaitChoice(choice) => choice
                .item_rows
                .iter()
                .map(|(slot, row)| (*slot, row.item))
                .collect::<Vec<_>>(),
            other => panic!("not a query: {other:?}"),
        };
        // Slot 40 is past the window's 32 slots; the 0xFFFF word hides the
        // help window, so row 0 has no item.
        assert_eq!(items(e.step()), [(1, 4181), (2, 4202)]);
        e.select_choice(Some(1));
        assert!(items(e.step()).is_empty(), "the answer cleared the rows");
    }

    /// 0xD4 cases 4 and 5 give a row its item and three words of item data. Only case 5 opens the
    /// card at its augments, and data that starts with 0xFFFF is none.
    #[test]
    fn map_query_cases_four_and_five_give_a_row_item_data() {
        let imm = |index: u8| [index, 0x80];
        // References: 0 = message, 1 to 3 = rows, 4 = item, 5 to 7 = data, 8 = no data.
        let refs = vec![500, 0, 1, 2, 4181, 0x0102_0302, 0x0506_0708, 9, 0xFFFF];
        let mut data = Vec::new();
        for (case, slot, first) in [(4, 1, 5), (5, 2, 5), (5, 3, 8)] {
            data.extend_from_slice(&[OP_MAP_QUERY, case]);
            for operand in [slot, 4, first, 6, 7] {
                data.extend_from_slice(&imm(operand));
            }
        }
        assert_eq!(data.len(), 3 * 12, "each case is twelve bytes wide");
        data.extend_from_slice(&[OP_MAP_QUERY, 0x02]);
        for operand in [0, 1, 1] {
            data.extend_from_slice(&imm(operand));
        }
        data.push(OP_END);
        let mut e = vm(data, refs);
        let StepResult::AwaitChoice(choice) = e.step() else {
            panic!("not a query");
        };
        let row = |opens_at_augments| ItemRow {
            item: 4181,
            data: Some(ItemRowData {
                extdata: [2, 3, 2, 1, 8, 7, 6, 5, 9, 0, 0, 0],
                opens_at_augments,
            }),
        };
        let bare = ItemRow {
            item: 4181,
            data: None,
        };
        assert_eq!(
            choice.item_rows,
            [(0, row(false)), (1, row(true)), (2, bare)]
        );
    }

    /// Each row case replaces the slot's descriptor. Only the item-aware
    /// query reads items; the map query reads markers.
    #[test]
    fn map_query_row_cases_replace_the_slot() {
        let imm = |index: u8| [index, 0x80];
        // References: 0 = message, 1 = row 0 / category 0, 2 = row 1, 3 = id 11,
        // 4 = item.
        let refs = vec![500, 0, 1, 11, 4181];
        let mut data = vec![OP_MAP_QUERY, 0x01];
        data.extend_from_slice(&imm(1));
        data.extend_from_slice(&imm(1));
        data.extend_from_slice(&imm(3));
        data.extend_from_slice(&[OP_MAP_QUERY, 0x03]);
        data.extend_from_slice(&imm(1));
        data.extend_from_slice(&imm(4));
        data.extend_from_slice(&[OP_MAP_QUERY, 0x03]);
        data.extend_from_slice(&imm(2));
        data.extend_from_slice(&imm(4));
        data.extend_from_slice(&[OP_MAP_QUERY, 0x04]);
        data.extend_from_slice(&imm(2));
        data.extend_from_slice(&[0; 8]);
        data.extend_from_slice(&[OP_MAP_QUERY, 0x00]);
        data.extend_from_slice(&imm(0));
        data.extend_from_slice(&imm(1));
        data.extend_from_slice(&imm(1));
        data.push(OP_END);
        let mut e = vm(data, refs);
        let StepResult::AwaitChoice(choice) = e.step() else {
            panic!("not a query");
        };
        assert!(choice.map_rows.is_empty(), "case 3 replaced the marker");
        assert!(choice.item_rows.is_empty(), "a map query shows no item");
    }

    /// 0xD4 cases 1/3/4/5 write a row descriptor, advance by their width and
    /// emit no cue (research/XiEvents/OpCodes/0x00D4.md).
    #[test]
    fn map_query_data_cases_advance_by_their_width() {
        for (sub, width) in [(1u8, 8usize), (3, 6), (5, 12)] {
            let mut data = vec![OP_MAP_QUERY, sub];
            data.extend(std::iter::repeat_n(0, width - 2));
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            assert_eq!(e.step(), StepResult::Done, "case {sub}");
            assert_eq!(e.exec_pointer(), width, "case {sub} advances {width}");
            assert!(e.take_cues().is_empty(), "case {sub} emits no cue");
        }
    }

    /// 0xD4's unknown cases stop the VM: it is a jumping opcode, so the
    /// default arm's rule applies — no size-skip that would desync ExecPointer
    /// (research/XiEvents/OpCodes/0x00D4.md).
    #[test]
    fn map_query_unknown_case_stops() {
        let mut data = vec![OP_MAP_QUERY, 0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Unimplemented(OP_MAP_QUERY));
        assert_eq!(e.exec_pointer(), 0, "an unknown case does not advance");
    }

    #[test]
    fn close_map_opcode_emits_the_close_cue() {
        assert_eq!(cues_of(OP_CLOSE_MAP, &[], vec![]), [EventCue::MapClose]);
    }

    /// Event 503's epilogue beat (master +045D9..+04606): MAP_TUTORIAL,
    /// MAP_MARKER, the coupon line, MESWAIT, CLOSE_MAP. Retail parks at MESWAIT
    /// with the map window still open — 0x8A only runs after the player answers
    /// (research/XiEvents/OpCodes/0x0023.md: RetFlag up until dismissal).
    /// Contract observed (static): docs/reference-citation-events-vm3-contracts.json.
    #[test]
    fn close_map_holds_until_the_player_answers_the_line() {
        let mut data = vec![OP_MAP_TUTORIAL];
        for sel in [0x8001u16, 0x8002, 0x8003] {
            data.extend_from_slice(&sel.to_le_bytes());
        }
        data.push(OP_MESSAGE);
        data.extend_from_slice(&REF0);
        data.push(OP_MESWAIT);
        data.push(OP_CLOSE_MAP);
        data.push(OP_END);
        let mut e = vm(data, vec![900, 230, 0, 7]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(
            e.take_message_publications(),
            [EventMessage {
                narration: false,
                message_id: 900,
                speaker_index: Some(5),
                params: vec![],
                position: MessagePosition::default(),
            }]
        );
        let cues = e.take_cues();
        assert!(
            cues.contains(&EventCue::MapOpen {
                map_id: 230,
                submap: Some(0),
                tutorial: true
            }),
            "the beat opens the map before its line"
        );
        assert!(
            !cues.iter().any(|c| matches!(c, EventCue::MapClose)),
            "CLOSE_MAP must not run while the line is up: {cues:?}"
        );
        // Re-step stays parked on MESWAIT (retail yields every tick with the
        // open flag up); the map still does not close
        // (research/XiEvents/OpCodes/0x0023.md).
        // Contract observed (static): docs/reference-citation-events-vm3-contracts.json.
        assert_eq!(e.step(), StepResult::Waiting);
        assert!(!e
            .take_cues()
            .iter()
            .any(|c| matches!(c, EventCue::MapClose)));
        e.dismiss_message();
        assert_eq!(e.step(), StepResult::Done);
        let cues = e.take_cues();
        assert!(
            cues.contains(&EventCue::MapClose),
            "CLOSE_MAP runs only after dismissal: {cues:?}"
        );
    }

    /// Zone 102 event 225 closes its picture, runs 0xB4 case 0x15 and then
    /// starts the fade in. The close leaves one update ahead of what follows.
    #[test]
    fn the_map_close_wait_ends_the_update_between_the_close_and_what_follows() {
        let mut e = vm(
            vec![
                OP_CLOSE_MAP,
                OP_WINDOW,
                MAP_CLOSE_WAIT,
                OP_CLOSE_MAP,
                OP_END,
            ],
            vec![],
        );
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.take_cues(), [EventCue::MapClose]);
        assert_eq!(e.exec_pointer(), 1);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 3, "a host with no window passes");
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.take_cues(), [EventCue::MapClose]);
    }

    #[test]
    fn a_map_close_wait_holds_while_the_host_still_shows_the_window() {
        let mut e = vm(
            vec![OP_CLOSE_MAP, OP_WINDOW, MAP_CLOSE_WAIT, OP_END],
            vec![],
        );
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.take_cues(), [EventCue::MapClose]);
        e.hold_action_pending(ActorLookup::ZONE, MAP_CLOSE_HOLD_KEY);
        for _ in 0..3 {
            assert_eq!(e.step(), StepResult::Waiting);
            assert_eq!(e.exec_pointer(), 1);
        }
        e.release_action_hold(ActorLookup::ZONE, MAP_CLOSE_HOLD_KEY);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 3);
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn a_cancelled_event_ends_a_map_close_wait() {
        let mut e = vm(vec![OP_WINDOW, MAP_CLOSE_WAIT, OP_END], vec![]);
        e.hold_action_pending(ActorLookup::ZONE, MAP_CLOSE_HOLD_KEY);
        assert_eq!(e.step(), StepResult::Waiting);
        e.force_cancel();
        assert_eq!(e.step(), StepResult::Cancelled);
    }

    /// `OP_HIDE_HUD`/`OP_SHOW_HUD` stage the whole-HUD hide/show; the hide
    /// operands position the message lines and carry no cue payload.
    #[test]
    fn hud_opcodes_emit_the_hide_and_show_cues() {
        // Southern San d'Oria event 503 authors these operand bytes
        // (research/XiEvents/OpCodes/0x0067.md).
        assert_eq!(
            cues_of(OP_HIDE_HUD, &[0x91, 0x80, 0xA7, 0x81], vec![]),
            [EventCue::HudHide { hide: true }]
        );
        assert_eq!(
            cues_of(OP_SHOW_HUD, &[], vec![]),
            [EventCue::HudHide { hide: false }]
        );
    }

    /// 0xAB subs 9 and 10 hold the Weather Effects factor and release it.
    #[test]
    fn render_flag_subs_hold_and_release_the_weather_factor() {
        for (sub, hold) in [(WEATHER_FACTOR_HOLD, true), (WEATHER_FACTOR_RELEASE, false)] {
            assert_eq!(
                cues_of(OP_RENDERFLAG, &[sub], vec![]),
                [EventCue::WeatherFactorHold { hold }]
            );
        }
    }

    /// The Mog Garden scripts refuse the Flotsam (0x01118036) once its marker effect is off.
    #[test]
    fn look_set_subs_20_and_21_accept_and_refuse_an_actor_as_a_target() {
        for (sub, set) in [
            (LOOKSET_TARGET_ACCEPT, false),
            (LOOKSET_TARGET_REFUSE, true),
        ] {
            assert_eq!(
                cues_of(OP_LOOKSET, &[sub, 0x36, 0x80, 0x11, 0x01], vec![]),
                [EventCue::ActorFlag {
                    target: ActorLookup(0x0111_8036),
                    flag: EventActorFlag::TargetRefused,
                    set,
                }]
            );
        }
    }

    /// Zone 72 event 124 holds the light area of seven named actors and frees them again.
    #[test]
    fn render_flag_subs_25_to_28_hold_and_free_the_light_area() {
        const NAMED: u32 = 0x0104_80F7;
        for (sub, actor, held) in [
            (LIGHT_AREA_HOLD, ActorLookup::EVENT_ENTITY, true),
            (LIGHT_AREA_FREE, ActorLookup::EVENT_ENTITY, false),
            (LIGHT_AREA_HOLD_NAMED, ActorLookup(NAMED), true),
            (LIGHT_AREA_FREE_NAMED, ActorLookup(NAMED), false),
        ] {
            let mut operands = vec![sub];
            if actor.0 == NAMED {
                operands.extend_from_slice(&NAMED.to_le_bytes());
            }
            assert_eq!(
                cues_of(OP_RENDERFLAG, &operands, vec![]),
                [EventCue::ActorEventField {
                    actor,
                    change: ActorFieldChange::LightAreaHeld(held),
                }],
                "sub {sub:#04x}"
            );
        }
    }

    /// Zone 230 event 823 shows the name and the energy of the chocobo while its care menu is open.
    #[test]
    fn window_subs_2_and_3_show_and_close_the_target_gauge() {
        let open = |percent: u32| {
            let mut data = vec![OP_WINDOW, TARGET_GAUGE_OPEN, 0x03, 0x00, 0x00, 0x80];
            data.push(OP_END);
            let mut e = vm(data, vec![percent]);
            set_work_str(&e, 3, *b"Boko\0\0\0\0\0\0\0\0\0\0\0\0");
            assert_eq!(step_through_yields(&mut e), StepResult::Done);
            e.take_cues()
        };
        for percent in [0, 63, 100] {
            assert_eq!(
                open(percent),
                [EventCue::TargetGauge {
                    gauge: Some((*b"Boko\0\0\0\0\0\0\0\0\0\0\0\0", percent as u8)),
                }]
            );
        }
        assert!(open(101).is_empty(), "out of range");
        assert!(open(0xFFFF).is_empty(), "negative");
        assert_eq!(
            cues_of(OP_WINDOW, &[TARGET_GAUGE_CLOSE], vec![]),
            [EventCue::TargetGauge { gauge: None }]
        );
    }

    #[test]
    fn render_flag_sub_17_releases_the_actor_models() {
        assert_eq!(
            cues_of(OP_RENDERFLAG, &[ACTOR_MODELS_RELEASE, 0x00, 0x80], vec![0]),
            [EventCue::ActorModelsReleased]
        );
    }

    /// 0xAB subs 8 and 7 set and clear the idle-step flag of the event actor.
    #[test]
    fn render_flag_subs_set_and_clear_the_idle_step_flag() {
        for (sub, set) in [(IDLE_STEPS_SET, true), (IDLE_STEPS_CLEAR, false)] {
            assert_eq!(
                cues_of(OP_RENDERFLAG, &[sub], vec![]),
                [EventCue::ActorFlag {
                    target: ActorLookup::EVENT_ENTITY,
                    flag: EventActorFlag::IdleSteps,
                    set,
                }]
            );
        }
    }

    /// `OP_STOP_CLOCK`'s hour operand resolves through References and wraps
    /// the Vana'diel day; the sentinel means no time change. Hour -> refs[1],
    /// weather -> refs[3].
    #[test]
    fn stop_clock_opcode_carries_the_authored_hour() {
        let ops = [0x01u8, 0x80, 0x03, 0x80];
        assert_eq!(
            cues_of(OP_STOP_CLOCK, &ops, vec![0, 8, 0, 255]),
            [EventCue::ClockHold {
                stop: true,
                hour: Some(8),
                minute: 0,
                day_from_epoch: None
            }]
        );
        assert_eq!(
            cues_of(OP_STOP_CLOCK, &ops, vec![0, 30, 0, 255]),
            [EventCue::ClockHold {
                stop: true,
                hour: Some(6),
                minute: 0,
                day_from_epoch: None
            }]
        );
        assert!(cues_of(OP_STOP_CLOCK, &ops, vec![0, 255, 0, 255]).is_empty());
    }

    /// 0x77's weather operand shows that weather at once; the clock and the
    /// weather halves are independent.
    #[test]
    fn stop_clock_opcode_carries_the_authored_weather() {
        let ops = [0x01u8, 0x80, 0x03, 0x80];
        assert_eq!(
            cues_of(OP_STOP_CLOCK, &ops, vec![0, 255, 0, 19]),
            [EventCue::WeatherOverride {
                weather: 19,
                fade_seconds: 0
            }]
        );
        assert_eq!(cues_of(OP_STOP_CLOCK, &ops, vec![0, 8, 0, 19]).len(), 2);
    }

    #[test]
    fn restore_clock_opcode_releases_the_hold_and_the_weather() {
        assert_eq!(
            cues_of(OP_RESTORE_CLOCK, &[], vec![]),
            [
                EventCue::ClockHold {
                    stop: false,
                    hour: None,
                    minute: 0,
                    day_from_epoch: None
                },
                EventCue::WeatherRestore
            ]
        );
    }

    /// 0xAE sub 0 takes the weather from work operand +2 and the fade from +4;
    /// other subs emit no weather cue.
    #[test]
    fn event_weather_sub_zero_sets_the_weather_with_its_fade() {
        let ops = [0x00u8, 0x01, 0x80, 0x02, 0x80];
        assert_eq!(
            cues_of(OP_EVENT_WEATHER_FAMILY, &ops, vec![0, 2, 30]),
            [EventCue::WeatherOverride {
                weather: 2,
                fade_seconds: 30
            }]
        );
        let other = [0x06u8, 0x01, 0x80, 0x02, 0x80];
        assert!(!cues_of(OP_EVENT_WEATHER_FAMILY, &other, vec![0, 2, 30])
            .iter()
            .any(|cue| matches!(cue, EventCue::WeatherOverride { .. })));
    }

    /// 0x81 names its target at +2; a zero byte at +1 holds the blink and a
    /// nonzero byte releases it. 0x7B names its target at +1.
    #[test]
    fn blink_and_talk_stop_opcodes_set_their_actor_bits() {
        for (value, held) in [(0u8, true), (1, false), (2, false)] {
            let mut operands = vec![value];
            operands.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
            assert_eq!(
                cues_of(OP_ACTOR_BLINK, &operands, vec![]),
                [EventCue::ActorFlag {
                    target: ActorLookup(NPC_SERVER_ID),
                    flag: EventActorFlag::BlinkHeld,
                    set: held,
                }]
            );
        }
        assert_eq!(
            cues_of(OP_ACTOR_TALK_STOP, &NPC_SERVER_ID.to_le_bytes(), vec![]),
            [EventCue::ActorFlag {
                target: ActorLookup(NPC_SERVER_ID),
                flag: EventActorFlag::TalkStopped,
                set: true,
            }]
        );
    }

    /// 0x1E, 0x4A and 0x79 sub 0 start the talk state with word 6, 0x79 sub 1
    /// takes the word from its work operand and sub 2 looks at a point. Each
    /// talk start names its listener; sub 2 carries two signed work angles.
    #[test]
    fn talk_start_opcodes_set_the_talk_state() {
        let npc = NPC_SERVER_ID.to_le_bytes();
        let other = [0x22, 0x01, 0x00, 0x01];
        let other_lookup = ActorLookup(0x0100_0122);
        let talk = |target, word, listener| {
            vec![EventCue::ActorFlag {
                target,
                flag: EventActorFlag::Talk { word, listener },
                set: true,
            }]
        };
        assert_eq!(
            cues_of(OP_TALK_LOOK_AND_TALK, &npc, vec![]),
            talk(ActorLookup::EVENT_ENTITY, 6, ActorLookup(NPC_SERVER_ID))
        );
        let dtura: Vec<u8> = [npc, other].concat();
        assert_eq!(
            cues_of(OP_TALK_DTURA, &dtura, vec![]),
            talk(ActorLookup(NPC_SERVER_ID), 6, other_lookup)
        );
        let lookat = |sub: u8, tail: &[u8], references: Vec<u32>| {
            let mut operands = vec![sub];
            operands.extend_from_slice(&npc);
            operands.extend_from_slice(tail);
            cues_of(OP_TALK_LOOKAT, &operands, references)
        };
        assert_eq!(
            lookat(0, &other, vec![9]),
            talk(ActorLookup(NPC_SERVER_ID), 6, other_lookup)
        );
        assert_eq!(
            lookat(1, &[0x22, 0x01, 0x00, 0x01, 0x00, 0x80], vec![9]),
            talk(ActorLookup(NPC_SERVER_ID), 9, other_lookup)
        );
        assert_eq!(
            lookat(2, &[0x00, 0x80, 0x01, 0x80], vec![256, (-512i32) as u32]),
            [EventCue::ActorFlag {
                target: ActorLookup(NPC_SERVER_ID),
                flag: EventActorFlag::LookAtPoint {
                    pitch: 256,
                    yaw: -512
                },
                set: true,
            }]
        );
    }

    /// 0xA9's day operand is multiplied by seven: work slot 1 of 2 lands on
    /// Vana day 14 at 00:30 (research/XiEvents/OpCodes/0x00A9.md).
    #[test]
    fn set_clock_date_opcode_jumps_seven_days_per_work_unit() {
        let ops = [0x01u8, 0x80];
        assert_eq!(
            cues_of(OP_SET_CLOCK_DATE, &ops, vec![0, 2]),
            [EventCue::ClockHold {
                stop: true,
                hour: Some(0),
                minute: 30,
                day_from_epoch: Some(14)
            }]
        );
        assert_eq!(
            cues_of(OP_SET_CLOCK_DATE, &ops, vec![0, 0]),
            [EventCue::ClockHold {
                stop: true,
                hour: Some(0),
                minute: 30,
                day_from_epoch: Some(0)
            }]
        );
    }

    /// 0xC9 releases the game-timer hold, the same cue 0x78 emits
    /// (research/XiEvents/OpCodes/0x00C9.md, 0x0078.md).
    #[test]
    fn enable_timer_opcode_releases_the_hold() {
        assert_eq!(
            cues_of(OP_ENABLE_TIMER, &[], vec![]),
            [EventCue::ClockHold {
                stop: false,
                hour: None,
                minute: 0,
                day_from_epoch: None
            }]
        );
    }

    /// 0x69: case byte, then the mask work operand. Case 0 is unity, any other case mutes.
    #[test]
    fn set_sound_volume_steps_to_mute_or_unity() {
        // A references operand, `0x8000 | 0`, names the first reference word.
        const MASK_REF: [u8; 2] = [0x00, 0x80];
        for (case, permille) in [(0u8, SOUND_GAIN_UNITY_PERMILLE), (1, 0), (2, 0)] {
            assert_eq!(
                cues_of(
                    OP_SET_SOUND_VOLUME,
                    &[case, MASK_REF[0], MASK_REF[1]],
                    vec![0x15]
                ),
                [EventCue::SoundVolume {
                    mask: 0x15,
                    permille,
                    fade_frames: 0
                }]
            );
        }
    }

    /// 0x6A: level, time and mask work operands. The special-chat bit is not one of its channels.
    #[test]
    fn change_sound_volume_carries_level_frames_and_mask() {
        let operands = [0x00, 0x80, 0x01, 0x80, 0x02, 0x80];
        assert_eq!(
            cues_of(OP_CHANGE_SOUND_VOLUME, &operands, vec![300, 120, 0x15]),
            [EventCue::SoundVolume {
                mask: 0x05,
                permille: 300,
                fade_frames: 120
            }]
        );
    }

    /// 0x46 case 2 followed by the branch of zone 6 event 32000: the script gives the camera back
    /// with case 0 only when the query stored 0.
    #[test]
    fn camera_query_steers_the_script_past_a_needless_give_back() {
        const QUERY: [u8; 4] = [OP_DEFCAMERA, DEFCAMERA_CASE_QUERY, 0x0A, 0x00];
        let give_backs = |before: &[u8]| {
            let mut data = before.to_vec();
            data.extend_from_slice(&QUERY);
            let past_give_back = (data.len() + 10) as u16;
            data.extend_from_slice(&[0x02, 0x0A, 0x00, 0x00, 0x80, 0x00]);
            data.extend_from_slice(&past_give_back.to_le_bytes());
            data.extend_from_slice(&[OP_DEFCAMERA, DEFCAMERA_CASE_UNLOCK, OP_END]);
            let mut e = vm(data, vec![0]);
            assert_eq!(step_through_yields(&mut e), StepResult::Done);
            e.take_cues()
                .into_iter()
                .filter(|cue| *cue == EventCue::CameraLock { lock: false })
                .count()
        };
        const LOCK: [u8; 2] = [OP_DEFCAMERA, DEFCAMERA_CASE_LOCK];
        const UNLOCK: [u8; 2] = [OP_DEFCAMERA, DEFCAMERA_CASE_UNLOCK];
        const OFFSET: [u8; 8] = [
            OP_DEFCAMERA,
            DEFCAMERA_CASE_OFFSET,
            0,
            0x80,
            0,
            0x80,
            0,
            0x80,
        ];
        assert_eq!(give_backs(&[]), 0, "the camera follows at event start");
        assert_eq!(give_backs(&LOCK), 1);
        assert_eq!(give_backs(&[LOCK, UNLOCK].concat()), 1, "only the first");
        assert_eq!(give_backs(&[&LOCK[..], &OFFSET].concat()), 0);
    }

    /// `OP_DEFCAMERA` case 1 takes the camera, case 0 gives it back; case 2
    /// only queries the current state, so it stages nothing.
    #[test]
    fn camera_opcode_emits_only_its_lock_and_unlock_cases() {
        assert_eq!(
            cues_of(OP_DEFCAMERA, &[DEFCAMERA_CASE_LOCK], vec![]),
            [EventCue::CameraLock { lock: true }]
        );
        assert_eq!(
            cues_of(OP_DEFCAMERA, &[DEFCAMERA_CASE_UNLOCK], vec![]),
            [EventCue::CameraLock { lock: false }]
        );
        assert!(cues_of(OP_DEFCAMERA, &[2, 0x0A, 0x00], vec![]).is_empty());
        // The Ancestry Moogle camera row: R31 = 4000, R32 = -1200 as a u32, R1 = 0.
        assert_eq!(
            cues_of(
                OP_DEFCAMERA,
                &[3, 0, 0x80, 1, 0x80, 2, 0x80],
                vec![4000, (-1200i32) as u32, 0]
            ),
            [EventCue::CameraOffset {
                x_milli: 4000,
                y_milli: -1200,
                z_milli: 0,
            }]
        );
    }

    /// 0x38 keeps the operand's low word with 0x2000 forced. Zone 53 event
    /// 300 stores 0x0013, which applies as 0x2013; bits above the low word
    /// drop.
    #[test]
    fn local_mode_opcode_keeps_the_low_word_with_the_event_bit() {
        for (stored, applied) in [
            (0x2003u32, 0x2003u16),
            (0x0013, 0x2013),
            (0x8413, 0xa413),
            (0x0001_0002, 0x2002),
            (0, 0x2000),
        ] {
            assert_eq!(
                cues_of(OP_LOCAL_MODE, &[0x01, 0x80], vec![0, stored]),
                [EventCue::LocalMode { mode: applied }]
            );
        }
    }

    /// 0x20 writes retail's CliEventUcFlag: any nonzero byte locks the
    /// player, zero releases it (research/XiEvents/OpCodes/0x0020.md).
    /// Contract observed (static): docs/reference-citation-events-dialog-contracts.json.
    /// One other reader compares with 1 (docs/reference-citation-events-vm2-contracts.json).
    #[test]
    fn player_control_opcode_writes_the_flag() {
        assert_eq!(
            cues_of(OP_PLAYER_CONTROL, &[1], vec![]),
            [EventCue::PlayerControl { locked: true }]
        );
        assert_eq!(
            cues_of(OP_PLAYER_CONTROL, &[0], vec![]),
            [EventCue::PlayerControl { locked: false }]
        );
    }

    /// `OP_MUSICVOLUME`'s first operand is a volume *table index*, its second
    /// a frame count.
    #[test]
    fn music_volume_opcode_emits_table_index_and_frame_count() {
        const DUCKED: u32 = 32;
        const FADE_FRAMES: u32 = 120;
        let operands = [0x00, 0x80, 0x01, 0x80];
        assert_eq!(
            cues_of(OP_MUSICVOLUME, &operands, vec![DUCKED, FADE_FRAMES]),
            [EventCue::MusicVolume {
                volume: DUCKED as u8,
                fade_frames: FADE_FRAMES as u16,
            }]
        );
        assert_eq!(
            cues_of(OP_MUSICVOLUME, &operands, vec![128 + DUCKED, 0]),
            [EventCue::MusicVolume {
                volume: DUCKED as u8,
                fade_frames: 0,
            }],
            "the level is taken modulo 128"
        );
    }

    /// 0x5C's low band sets the BGM slot's song from the +2 work selector and
    /// starts it at full volume; the 0x80 band names the slot in its high
    /// nibble and carries the start volume at +4; 0xA0/0xA1 ride 0x5D's shape
    /// (research/XiEvents/OpCodes/0x005C.md).
    #[test]
    fn music_opcode_sets_the_slot_song_and_start_volume() {
        let low = [0x00u8, 0x01, 0x80];
        assert_eq!(
            cues_of(OP_MUSIC, &low, vec![0, 101]),
            [EventCue::MusicSong {
                slot: 0,
                track: 101,
                volume: MUSIC_VOLUME_MAX
            }]
        );
        let vol = [0x83u8, 0x01, 0x80, 0x02, 0x80];
        assert_eq!(
            cues_of(OP_MUSIC, &vol, vec![0, 99, 40]),
            [EventCue::MusicSong {
                slot: 3,
                track: 99,
                volume: 40
            }]
        );
        let fade = [0xA0u8, 0x01, 0x80, 0x02, 0x80];
        assert_eq!(
            cues_of(OP_MUSIC, &fade, vec![0, 32, 60]),
            [EventCue::MusicVolume {
                volume: 32,
                fade_frames: 60
            }]
        );
    }

    /// 0x7E's mount cases, and case 2, which stages nothing: with no mount
    /// model loading it advances and ends its update.
    #[test]
    fn mount_opcode_emits_per_case_status_events() {
        let player = ActorLookup::LOCAL_PLAYER.0.to_le_bytes();
        let case = |sub: u8| {
            let mut o = vec![sub];
            o.extend_from_slice(&player);
            o
        };
        let mount = |status_event, mount_id| {
            [EventCue::Mount {
                target: ActorLookup::LOCAL_PLAYER,
                status_event,
                mount_id,
            }]
        };
        assert_eq!(
            cues_of(OP_CHOCOBO, &case(1), vec![]),
            mount(STATUS_EVENT_CHOCOBO, None)
        );
        for sub in CHOCOBO_CASES_IDLE {
            assert_eq!(
                cues_of(OP_CHOCOBO, &case(sub), vec![]),
                mount(STATUS_EVENT_IDLE, None),
                "0x7E case {sub}"
            );
        }
        let mut wait = vec![OP_CHOCOBO];
        wait.extend(case(CHOCOBO_CASE_MOUNT_WAIT));
        let width = wait.len();
        wait.push(OP_END);
        let mut e = vm(wait, vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), width);
        assert!(e.take_cues().is_empty());
        assert_eq!(e.step(), StepResult::Done);

        // Case 7's mount id is its work operand biased by one.
        const MOUNT_WORK: u32 = 3;
        let mut seven = case(CHOCOBO_CASE_MOUNT);
        seven.extend_from_slice(&REF0);
        assert_eq!(
            cues_of(OP_CHOCOBO, &seven, vec![MOUNT_WORK]),
            mount(STATUS_EVENT_MOUNT, Some(MOUNT_WORK as u16 + 1))
        );
        assert_eq!(
            cues_of(OP_CHOCOBO, &case(CHOCOBO_CASE_UNMOUNT), vec![]),
            mount(STATUS_EVENT_IDLE, Some(CHOCOBO_UNMOUNT_ID))
        );
    }

    /// A resolved 0x7E target sets the reference yield flag, so the opcode
    /// advances its width and ends that pass; an unresolved target only
    /// advances. The reference also requires the target's model-built bit,
    /// which this VM does not model.
    #[test]
    fn mount_opcode_yields_once_after_advancing_a_resolved_target() {
        let mut data = vec![OP_CHOCOBO, 1];
        data.extend_from_slice(&ActorLookup::LOCAL_PLAYER.0.to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.park(), Park::Yield);
        assert_eq!(e.exec_pointer(), 6);
        assert_eq!(
            e.take_cues(),
            [EventCue::Mount {
                target: ActorLookup::LOCAL_PLAYER,
                status_event: STATUS_EVENT_CHOCOBO,
                mount_id: None,
            }]
        );
        assert_eq!(e.step(), StepResult::Done);

        const ABSENT: u32 = 0x1234_5678;
        let mut data = vec![OP_CHOCOBO, 1];
        data.extend_from_slice(&ABSENT.to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert!(!e.update_yielded);
        assert_eq!(e.exec_pointer(), 6);
        assert!(e.take_cues().is_empty());
    }

    /// Distinct reference values show which operand each part word takes.
    #[test]
    fn mount_cases_three_and_six_name_the_chocobo_colour_and_parts() {
        const COLOUR: u32 = 2;
        let references = vec![COLOUR, 11, 12, 13, 14, 15];
        for (sub, words, legs) in [
            (CHOCOBO_CASE_PARTS, 5u8, 0),
            (CHOCOBO_CASE_PARTS_LEGS, 6, 15),
        ] {
            let mut operands = vec![sub];
            operands.extend_from_slice(&ActorLookup::EVENT_ENTITY.0.to_le_bytes());
            for reference in 0..words {
                operands.extend_from_slice(&[reference, 0x80]);
            }
            assert_eq!(
                cues_of(OP_CHOCOBO, &operands, references.clone()),
                [
                    EventCue::Mount {
                        target: ActorLookup::EVENT_ENTITY,
                        status_event: STATUS_EVENT_CHOCOBO,
                        mount_id: None,
                    },
                    EventCue::ChocoboMount {
                        target: ActorLookup::EVENT_ENTITY,
                        race: 34,
                        models: [12, 11, 14, legs, 13],
                    },
                ],
                "0x7E case {sub}"
            );
        }
    }

    #[test]
    fn door_status_opcodes_write_the_event_entity_status() {
        let door = |status_event| {
            [EventCue::Mount {
                target: ActorLookup::EVENT_ENTITY,
                status_event,
                mount_id: None,
            }]
        };
        assert_eq!(
            cues_of(OP_DOOR_OPEN, &[], vec![]),
            door(STATUS_EVENT_DOOR_OPEN)
        );
        assert_eq!(
            cues_of(OP_DOOR_CLOSE, &[], vec![]),
            door(STATUS_EVENT_DOOR_CLOSE)
        );
        assert_eq!(
            cues_of(OP_DOOR_OPEN2, &[], vec![]),
            door(STATUS_EVENT_DOOR_OPEN2)
        );
        assert_eq!(
            cues_of(OP_DOOR_CLOSE2, &[], vec![]),
            door(STATUS_EVENT_DOOR_CLOSE2)
        );
        assert_eq!(
            cues_of(OP_STATUS_EVENT, &REF1, vec![0, 3]),
            door(STATUS_EVENT_MOTION_BASE as u8 + 3)
        );
    }

    /// 0x90 hides the event entity: the 0x4E bit with the value fixed at 1
    /// (research/XiEvents/OpCodes/0x0090.md, 0x004E.md).
    #[test]
    fn event_hide_always_opcode_hides_the_event_entity() {
        assert_eq!(
            cues_of(OP_EVENT_HIDE_ALWAYS, &[], vec![]),
            [EventCue::ActorHide {
                target: ActorLookup::EVENT_ENTITY,
                hide: true,
            }]
        );
    }

    /// Cues accumulate across a step in execution order and drain exactly once.
    #[test]
    fn take_cues_drains_in_execution_order() {
        let mut data = vec![OP_DEFCAMERA, DEFCAMERA_CASE_LOCK, OP_EVENTHIDE, 1];
        data.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(
            e.take_cues(),
            [
                EventCue::CameraLock { lock: true },
                EventCue::ActorHide {
                    target: ActorLookup(NPC_SERVER_ID),
                    hide: true,
                },
            ]
        );
        assert!(e.take_cues().is_empty(), "a drained cue is not replayed");
    }

    /// The send-tag pair: case 0 sends the tag with EndPara = Work_Zone[1],
    /// which the program seeds from refs[1], and holds execution on the
    /// following case-1 poll; ack_server releases it past the pair
    /// (research/XiEvents/OpCodes/0x0043.md).
    #[test]
    fn sendtag_pair_holds_until_ack() {
        let mut data = vec![OP_GET_STORE, 0x01, 0x10, SRC[0], SRC[1]];
        data.extend_from_slice(&[OP_SENDTAG, 0x00, OP_SENDTAG, 0x01, OP_END]);
        let mut e = vm(data, vec![0, 42]);

        assert_eq!(
            e.step(),
            StepResult::AwaitServerAck(PendingTag::SendTag { end_para: 42 })
        );
        assert_eq!(
            e.step(),
            StepResult::AwaitServerAck(PendingTag::SendTag { end_para: 42 }),
            "a second step must not resend"
        );

        e.ack_server();
        assert_eq!(e.step(), StepResult::Waiting, "SENDTAG release yields");
        assert_eq!(e.step(), StepResult::Done);
    }

    /// A cleared SENDTAG poll advances and yields before the following opcode.
    #[test]
    fn sendtag_poll_without_pending_tag_skips() {
        let data = vec![OP_SENDTAG, 0x01, OP_END];
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 2);
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn a7_waits_for_the_registration_result_instead_of_echoing_the_request() {
        let mut data = vec![OP_GET_STORE, 0x01, 0x10, SRC[0], SRC[1]];
        data.extend_from_slice(&[OP_A7_WAIT, 0x00]);
        data.extend_from_slice(&[OP_A7_WAIT, 0x01, 0x03, 0x10]);
        data.push(OP_END);
        let mut e = vm(data, vec![0, 42]);
        assert_eq!(
            e.step(),
            StepResult::AwaitServerAck(PendingTag::Registration { end_para: 42 })
        );
        e.set_registration_result(4);
        e.ack_server();
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.work_zone(3), 4);
    }

    /// A bare 0xA7 case-1 poll with no outstanding tag writes the zero result
    /// and advances its width, matching retail's acknowledged path
    /// (research/XiEvents/OpCodes/0x00A7.md).
    /// Contract observed (static): docs/reference-citation-events-vm3-contracts.json.
    #[test]
    fn a7_case1_without_a_tag_writes_the_zero_result() {
        let data = vec![OP_A7_WAIT, 0x01, 0x03, 0x10, OP_END];
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 4, "case 1 advances its 4-byte width");
        assert_eq!(e.work_zone(3), 0, "no tag means the zero result");
    }

    /// 0xA6 pair: case 0 sends the 0x0EB request and holds on the 0x10E
    /// answer, case 1 yields until it lands, and case 2 writes the answered
    /// MapNum into the work slot its +2 operand selects. Cases 1 and 2 each
    /// step past and yield (docs/reference-citation-events-vm2-contracts.json).
    #[test]
    fn a6_pair_requests_and_writes_the_submap_num() {
        let mut data = vec![OP_A6_SUBMAP, 0x00, OP_A6_SUBMAP, 0x01, OP_A6_SUBMAP, 0x02];
        data.extend_from_slice(&DST);
        data.push(OP_END);
        let mut e = vm(data, vec![]);

        assert_eq!(e.step(), StepResult::AwaitServerAck(PendingTag::SubMapNum));
        assert_eq!(
            e.step(),
            StepResult::AwaitServerAck(PendingTag::SubMapNum),
            "a second step must not resend"
        );

        e.set_submap_num(77);
        e.ack_server();
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "case 1 steps past and yields"
        );
        assert_eq!(e.exec_pointer(), 4);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "case 2 steps past and yields"
        );
        assert_eq!(e.exec_pointer(), 8);
        assert_eq!(e.work_zone(0), 77, "case 2 writes the answered MapNum");
        assert_eq!(e.step(), StepResult::Done);
    }

    /// A bare 0xA6 case-2 read with no outstanding request writes the zero
    /// MapNum and advances its width, like retail's unanswered path
    /// (research/XiEvents/OpCodes/0x00A6.md).
    /// Partial contract: docs/reference-citation-events-vm3-contracts.json.
    #[test]
    fn a6_case2_without_a_request_writes_the_zero_result() {
        let mut data = vec![OP_A6_SUBMAP, 0x02];
        data.extend_from_slice(&DST);
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 4, "case 2 advances its 4-byte width");
        assert_eq!(e.work_zone(0), 0, "no answer means the zero MapNum");
        assert_eq!(e.step(), StepResult::Done);
    }

    /// A program that seeds work_zone[0] from refs[1], then runs 0xB2 mode 0.
    /// The mode byte and first operand byte form the u16 operand, so the
    /// authored 0x10 steers it to work_zone[0].
    fn b2_timer_vm(operand: u32) -> EventVm {
        let mut data = vec![OP_GET_STORE, DST[0], DST[1], SRC[0], SRC[1]];
        data.extend_from_slice(&[OP_B2_DELIVERY, 0x00, 0x10, 0x00, OP_END]);
        vm(data, vec![0, operand])
    }

    fn step_with_clock(e: &mut EventVm, ticks: u32) -> StepResult {
        e.set_delivery_clock(DeliveryClockTicks(ticks));
        e.step()
    }

    /// Mode 0 loads the operand while the record timer is negative, subtracts
    /// the integer clock, holds at exact zero and releases below it. Every
    /// execution yields, including the releasing one.
    #[test]
    fn b2_mode0_loads_subtracts_and_releases_below_zero() {
        let mut e = b2_timer_vm(10);
        assert_eq!(step_with_clock(&mut e, 4), StepResult::Waiting);
        assert_eq!(e.task_wait_remaining(), 6.0, "loaded 10, spent 4");
        assert!(e.update_yielded);
        assert_eq!(e.exec_pointer(), 5, "held on the opcode");
        assert_eq!(step_with_clock(&mut e, 6), StepResult::Waiting);
        assert_eq!(e.task_wait_remaining(), 0.0);
        assert_eq!(e.exec_pointer(), 5, "exact zero keeps waiting");
        assert_eq!(step_with_clock(&mut e, 1), StepResult::Waiting);
        assert!(e.update_yielded, "the release also yields");
        assert_eq!(e.exec_pointer(), 9, "mode 0 advances its 4-byte width");
        assert!(
            e.task_wait_remaining() < 0.0,
            "a release leaves a negative timer"
        );
        assert_eq!(e.step(), StepResult::Done);
    }

    /// An integer clock of zero spends nothing and never advances; no floor of one applies.
    #[test]
    fn b2_mode0_clock_zero_spends_nothing() {
        let mut e = b2_timer_vm(2);
        for _ in 0..5 {
            assert_eq!(step_with_clock(&mut e, 0), StepResult::Waiting);
            assert_eq!(e.task_wait_remaining(), 2.0);
            assert_eq!(e.exec_pointer(), 5);
        }
        assert_eq!(step_with_clock(&mut e, 3), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 9, "a clock above the timer releases");
    }

    /// A zero operand holds on its first execution (0 - 0 is not below zero)
    /// and no 20-unit cap limits a large clock.
    #[test]
    fn b2_mode0_zero_operand_holds_and_large_clock_is_uncapped() {
        let mut e = b2_timer_vm(0);
        assert_eq!(step_with_clock(&mut e, 0), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 5, "exactly zero holds");
        let mut e = b2_timer_vm(1000);
        assert_eq!(step_with_clock(&mut e, 999), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 5);
        assert_eq!(step_with_clock(&mut e, 2), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 9);
    }

    /// The timer is the storage WAIT/SLEEP use: an active timer is not reloaded
    /// from the operand, whatever the operand now says.
    #[test]
    fn b2_mode0_shares_the_wait_timer_and_never_reloads_while_active() {
        let mut e = b2_timer_vm(100);
        e.set_task_wait_remaining(7.0);
        assert_eq!(step_with_clock(&mut e, 3), StepResult::Waiting);
        assert_eq!(
            e.task_wait_remaining(),
            4.0,
            "WAIT's timer, not the 100 operand"
        );
        assert_eq!(e.exec_pointer(), 5);
    }

    /// Mode 0 arms no timed-wait state, so the host liveness check sees a yield
    /// and no five-second stall applies to a held record.
    #[test]
    fn b2_mode0_hold_is_a_yield_not_a_timed_wait() {
        let mut e = b2_timer_vm(50);
        assert_eq!(step_with_clock(&mut e, 0), StepResult::Waiting);
        assert_eq!(e.park(), Park::Yield);
    }

    /// Mode 1 holds with the service absent or not ready and advances 2 when
    /// ready. It yields every time and sends no request.
    #[test]
    fn b2_mode1_follows_the_delivery_readiness() {
        let mut e = vm(vec![OP_B2_DELIVERY, 0x01, OP_END], vec![]);
        for readiness in [
            DeliveryReadiness::ServiceAbsent,
            DeliveryReadiness::NotReady,
        ] {
            e.set_delivery_readiness(readiness);
            assert_eq!(e.step(), StepResult::Waiting);
            assert!(e.update_yielded);
            assert_eq!(e.exec_pointer(), 0, "{readiness:?} holds");
            assert_eq!(e.pending_tag(), None, "no delivery open request");
        }
        e.set_delivery_readiness(DeliveryReadiness::Ready);
        assert_eq!(e.step(), StepResult::Waiting);
        assert!(e.update_yielded, "the release yields");
        assert_eq!(e.exec_pointer(), 2, "mode 1 advances its 2-byte width");
        assert_eq!(e.pending_tag(), None);
        assert_eq!(e.step(), StepResult::Done);
    }

    /// An unknown mode neither advances nor yields; the per-step budget ends it.
    #[test]
    fn b2_unknown_modes_hold_without_a_yield() {
        let mut e = vm(vec![OP_B2_DELIVERY, 0x02, OP_END], vec![]);
        e.set_delivery_readiness(DeliveryReadiness::Ready);
        let _ = e.step();
        assert_eq!(e.exec_pointer(), 0, "the PC never moves");
        assert!(!e.update_yielded, "the yield flag stays unset");
    }

    /// The position-tag pair: case 0 scales its work-slot raw values into the
    /// c2s payload (coordinates times 0.001; heading through LSB's
    /// radianToRotation scale) and holds on the following case-1 poll until
    /// ack_server releases it (research/XiEvents/OpCodes/0x0047.md).
    /// refs[1..5] hold the raw work values: x, z, height, dir (1/4096-turn units);
    /// each is a refs[i] operand, the index with the REFERENCE_FLAG marker
    /// byte. A quarter turn lands at 63.998 on the wire's 0..=255 scale:
    /// retail's f32 literals fall just short of exactly a quarter and the
    /// conversion truncates rather than rounds.
    /// Partial contract: docs/reference-citation-events-vm3-contracts.json.
    #[test]
    fn xzy_tag_pair_scales_work_slots_and_holds_until_ack() {
        let mut data = vec![OP_EVENTPOSSET, 0x00];
        for i in 1u16..=4 {
            data.extend_from_slice(&[i as u8, (REFERENCE_FLAG >> 8) as u8]);
        }
        data.extend_from_slice(&[OP_EVENTPOSSET, 0x01, OP_END]);
        let mut e = vm(data, vec![0, 2048, (-512i32) as u32, 4096, 1024]);

        assert_eq!(
            e.step(),
            StepResult::AwaitServerAck(PendingTag::SendXzy {
                x: 2.048,
                y: 4.096,
                z: -0.512,
                dir: 63,
                end_para: 0,
            })
        );

        e.ack_server();
        assert_eq!(e.step(), StepResult::Done);
    }

    /// Exact byte steps land one below them: the Dremi teleport's work value
    /// 3072 is the recorded reference byte 191 against Kuluu's former 192
    /// (docs/domain-invasion-dremi-teleport-survey-67d9-p53-20261205.json).
    /// Values off a step keep their byte, and work outside one turn wraps.
    #[test]
    fn heading_wire_byte_follows_the_reference_conversion() {
        assert_eq!(heading_wire_byte(0), 0);
        assert_eq!(heading_wire_byte(3072), 191);
        assert_eq!(heading_wire_byte(1024), 63);
        assert_eq!(heading_wire_byte(1032), 64);
        assert_eq!(heading_wire_byte(3080), 192);
        assert_eq!(heading_wire_byte(-1024), 192);
        assert_eq!(heading_wire_byte(5120), 63);
        assert_eq!(heading_wire_byte(4095), 255);
        assert_eq!(heading_wire_byte(4096), 255);
        assert_eq!(heading_wire_byte(8192), 255);
    }

    /// PENDINGNUM's num[8] lands in Work_Zone from index 2 and a later read
    /// sees it (research/XiPackets/world/server/0x005C).
    #[test]
    fn pending_num_writes_work_zone_from_index_two() {
        let mut e = vm(vec![OP_END], vec![]);
        e.apply_pending_num(&[7, 8, 9, 10, 11, 12, 13, 14]);
        for (index, value) in (2..10).zip([7, 8, 9, 10, 11, 12, 13, 14]) {
            assert_eq!(e.work_zone(index), value);
        }
        assert_eq!(e.work_zone(0), 0);
        assert_eq!(e.work_zone(1), 0);
    }

    /// The full pending-tag round trip as the signet scripts use it: case 0
    /// sends the tag and holds; s2c PENDINGNUM updates Work_Zone[2] while still
    /// held; ack_server releases past the pair, and the script's loop test reads
    /// the updated value (research/XiPackets/world/server/0x005C). Layout:
    /// [0..5) WZ[1] = refs[0]; [5..7) send-tag send+hold; [7..9) poll; [9..17)
    /// IF case 1: jump when WZ[2] == refs[1], target absolute 20; [17..20)
    /// filler; [20..23) WZ[3] = 1; [23] END.
    #[test]
    fn pending_num_lands_while_held_and_ack_runs_on() {
        let mut data = vec![OP_GET_STORE, 0x01, 0x10, REF0[0], REF0[1]];
        data.extend_from_slice(&[OP_SENDTAG, 0x00, OP_SENDTAG, 0x01]);
        data.extend_from_slice(&[OP_IF, 2, 0x10, SRC[0], SRC[1], 1, 20, 0]);
        data.extend_from_slice(&[POISON; 3]);
        data.extend_from_slice(&[OP_SET_ONE, 0x03, 0x10]);
        data.push(OP_END);
        let mut e = vm(data, vec![42, 7]);

        assert_eq!(
            e.step(),
            StepResult::AwaitServerAck(PendingTag::SendTag { end_para: 42 })
        );
        let mut num = [0i32; 8];
        num[0] = 7;
        e.apply_pending_num(&num);
        assert_eq!(
            e.work_zone(2),
            7,
            "the loop condition must see it before the next step"
        );

        e.ack_server();
        assert_eq!(e.step(), StepResult::Waiting, "SENDTAG release yields");
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 23, "must land on END past the SET_ONE");
        assert_eq!(
            e.work_zone(3),
            1,
            "the branch must have taken the updated value"
        );
    }

    /// A bare case-1 poll of the position-tag opcode with no outstanding tag
    /// steps past and yields (docs/reference-citation-events-vm2-contracts.json).
    #[test]
    fn xzy_tag_poll_without_pending_tag_skips() {
        let data = vec![OP_EVENTPOSSET, 0x01, OP_END];
        let mut e = vm(data, vec![]);
        assert_eq!(e.step(), StepResult::Waiting, "case 1 always yields");
        assert_eq!(e.exec_pointer(), 2);
        assert_eq!(e.step(), StepResult::Done);
    }

    // 0x1F MOVE and 0x32 MainSpeed are owned by scene.rs when a scene exists;
    // these literals keep the fixture bytecode readable without importing them.
    const OP_MOVE_TEST: u8 = 0x1F;
    const OP_SPEED_TEST: u8 = 0x32;

    /// A zone DAT with the master block (event 7 at offset 0) and one NPC
    /// block whose tag index `tag` starts at offset 0 of its own bytecode.
    fn scene_dat(
        master: Vec<u8>,
        npc_data: Vec<u8>,
        npc_refs: Vec<u32>,
    ) -> std::sync::Arc<ffxi_dat::event_dat::EventDat> {
        let mut dat = ffxi_dat::event_dat::EventDat {
            blocks: vec![block(master, vec![])],
        };
        dat.blocks.push(EventBlock {
            actor: NPC_SERVER_ID,
            event_ids: vec![7, 7],
            event_offsets: vec![0, 0],
            references: npc_refs,
            event_data: npc_data,
        });
        std::sync::Arc::new(dat)
    }

    fn scene_vm(master: Vec<u8>, npc_data: Vec<u8>) -> EventVm {
        scene_vm_refs(master, npc_data, vec![])
    }

    /// [`scene_vm`] with the NPC block's references table set.
    fn scene_vm_refs(master: Vec<u8>, npc_data: Vec<u8>, npc_refs: Vec<u32>) -> EventVm {
        let mut e = vm(master.clone(), vec![]);
        e.attach_scene(
            scene_dat(master, npc_data, npc_refs),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        e
    }

    /// REQSET operand bytes: priority @1, target actor @2, tag @6.
    fn reqset_operands(priority: u8, actor: u32, tag: u8) -> Vec<u8> {
        let mut o = vec![priority];
        o.extend_from_slice(&actor.to_le_bytes());
        o.push(tag);
        o
    }

    /// REQWAIT operand bytes: priority @1, target actor @2.
    fn reqwait_operands(priority: u8, actor: u32) -> Vec<u8> {
        let mut o = vec![priority];
        o.extend_from_slice(&actor.to_le_bytes());
        o
    }

    /// Master: `OP_REQSET` the NPC's tag 1 at priority 0, then END; the NPC
    /// block hides itself and ends (research/XiEvents/OpCodes/0x0027.md).
    /// The child's first frame runs on the next step; its cue bubbles up with
    /// the NPC as event entity.
    #[test]
    fn reqset_spawns_child_on_target_block_at_tag_index() {
        let mut master = vec![OP_REQSET];
        master.extend_from_slice(&reqset_operands(0, NPC_SERVER_ID, 1));
        master.push(OP_END);
        let mut npc = vec![OP_EVENTHIDE, 1];
        npc.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        npc.push(OP_END);

        let mut e = scene_vm(master, npc);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the master ends but its request stack still holds work"
        );
        assert_eq!(e.step(), StepResult::Idle);
        assert_eq!(
            e.take_cues(),
            [EventCue::ActorHide {
                target: ActorLookup(NPC_SERVER_ID),
                hide: true,
            }]
        );
    }

    /// Master: `OP_REQSET` the NPC's tag 1 at priority 3, then `OP_REQWAIT`
    /// priority 3; the NPC parks on a ten-second timed wait. A numerically
    /// higher priority on the stack does not hold a lower REQWAIT byte
    /// (research/XiEvents/OpCodes/0x002A.md).
    #[test]
    fn reqwait_holds_until_target_stack_drains_at_or_below_priority() {
        let mut master = vec![OP_REQSET];
        master.extend_from_slice(&reqset_operands(3, NPC_SERVER_ID, 1));
        master.push(OP_REQWAIT);
        master.extend_from_slice(&reqwait_operands(3, NPC_SERVER_ID));
        master.push(OP_END);
        const TEN_SECONDS: u32 = 10 * WAIT_UNITS_PER_SEC as u32;
        let npc = vec![OP_WAIT, REF0[0], REF0[1]];

        let mut e = scene_vm_refs(master, npc.clone(), vec![TEN_SECONDS]);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the REQWAIT parks on its own push"
        );
        assert_eq!(e.step(), StepResult::Waiting);
        e.tick(5.0);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "halfway through the child's wait"
        );
        e.tick(5.1);
        assert_eq!(e.step(), StepResult::Waiting, "timer release yields");
        assert_eq!(
            e.step(),
            StepResult::Idle,
            "the drained stack releases the REQWAIT"
        );

        let mut master = vec![OP_REQSET];
        master.extend_from_slice(&reqset_operands(110, NPC_SERVER_ID, 1));
        master.push(OP_REQWAIT);
        master.extend_from_slice(&reqwait_operands(3, NPC_SERVER_ID));
        master.push(OP_END);
        let mut e = scene_vm_refs(master, npc, vec![TEN_SECONDS]);
        assert_eq!(e.step(), StepResult::Waiting, "the stack still holds work");
        assert_eq!(e.step(), StepResult::Waiting, "the child arms its wait");
        e.tick(10.5);
        assert_eq!(e.step(), StepResult::Waiting, "timer release yields");
        assert_eq!(e.step(), StepResult::Idle);
    }

    /// Master: `OP_REQSET_PRIORITY` the NPC's tag 1, then END; the NPC parks on
    /// a one-second timed wait (research/XiEvents/OpCodes/0x0029.md).
    #[test]
    fn reqew_pushes_then_waits_for_that_tag() {
        let mut master = vec![OP_REQSET_PRIORITY];
        master.extend_from_slice(&reqset_operands(5, NPC_SERVER_ID, 1));
        master.push(OP_END);
        const ONE_SECOND: u32 = WAIT_UNITS_PER_SEC as u32;
        let npc = vec![OP_WAIT, REF0[0], REF0[1]];

        let mut e = scene_vm_refs(master, npc, vec![ONE_SECOND]);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "REQEW holds while its tag still sits on the stack"
        );
        assert_eq!(e.step(), StepResult::Waiting);
        e.tick(1.5);
        assert_eq!(e.step(), StepResult::Waiting, "timer release yields");
        assert_eq!(
            e.step(),
            StepResult::Idle,
            "the tag leaves the stack when its request ends"
        );
    }

    /// One NPC block, four tags: tag 2 is a one-second wait, tag 3 hides and
    /// ends. The master REQSETs both; the lower number runs first, and the
    /// other starts only when it drains (research/XiEvents/OpCodes/0x0027.md).
    /// NPC block: [0..3) tag 2: one-second wait; [3..10) tag 3: hide + END.
    #[test]
    fn lower_priority_number_preempts_and_the_other_resumes() {
        let mut master = vec![OP_REQSET];
        master.extend_from_slice(&reqset_operands(9, NPC_SERVER_ID, 2));
        master.push(OP_REQSET);
        master.extend_from_slice(&reqset_operands(1, NPC_SERVER_ID, 3));
        master.push(OP_END);
        let mut npc = vec![OP_WAIT, REF0[0], REF0[1], OP_EVENTHIDE, 1];
        npc.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        npc.push(OP_END);

        const ONE_SECOND: u32 = WAIT_UNITS_PER_SEC as u32;
        let mut dat = ffxi_dat::event_dat::EventDat {
            blocks: vec![block(master.clone(), vec![])],
        };
        dat.blocks.push(EventBlock {
            actor: NPC_SERVER_ID,
            event_ids: vec![7; 4],
            event_offsets: vec![0, 0, 0, 3],
            references: vec![ONE_SECOND],
            event_data: npc,
        });

        let mut e = vm(master, vec![]);
        e.attach_scene(
            std::sync::Arc::new(dat),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        assert_eq!(e.step(), StepResult::Waiting, "both requests are queued");
        assert_eq!(
            e.take_cues().len(),
            0,
            "the higher-numbered request has not run yet"
        );
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "tag 1 ends; tag 0 still queued"
        );
        assert_eq!(
            e.take_cues(),
            [EventCue::ActorHide {
                target: ActorLookup(NPC_SERVER_ID),
                hide: true,
            }],
            "the lower-numbered request ran first, from its saved pointer"
        );
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "tag 0 starts and arms its one-second wait"
        );
        e.tick(1.5);
        assert_eq!(e.step(), StepResult::Waiting, "timer release yields");
        assert_eq!(
            e.step(),
            StepResult::Idle,
            "the drained stack leaves the event idle"
        );
    }

    /// Fill sixteen active requests, then retry a new tag-zero request.
    /// The full queue yields without advancing the requesting opcode.
    /// Historical fixture: research/XiEvents/OpCodes/0x0028.md.
    #[test]
    fn stack_full_makes_reqset_yield() {
        let mut dat = ffxi_dat::event_dat::EventDat {
            blocks: vec![block(vec![], vec![])],
        };
        let npc_block = EventBlock {
            actor: NPC_SERVER_ID,
            event_ids: vec![7; 17],
            event_offsets: vec![0; 17],
            references: vec![WAIT_UNITS_PER_SEC as u32],
            event_data: vec![OP_WAIT, REF0[0], REF0[1]],
        };
        dat.blocks.push(npc_block);

        let mut master = Vec::new();
        for tag in 1u8..17 {
            master.push(OP_REQSET_CHECKED);
            master.extend_from_slice(&reqset_operands(0, NPC_SERVER_ID, tag));
        }
        master.push(OP_REQSET);
        master.extend_from_slice(&reqset_operands(0, NPC_SERVER_ID, 0));
        master.push(OP_END);

        let mut e = vm(master, vec![]);
        e.attach_scene(
            std::sync::Arc::new(dat),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the tag-0 push finds a full stack and yields"
        );
    }

    /// Entry zero on an idle actor executes once and publishes its cue.
    /// Historical fixture: research/XiEvents/OpCodes/0x0027.md.
    #[test]
    fn reqset_tag_zero_executes_on_an_idle_actor() {
        for opcode in [OP_REQSET, OP_REQSET_CHECKED] {
            let mut master = vec![opcode];
            master.extend_from_slice(&reqset_operands(0, NPC_SERVER_ID, 0));
            master.push(OP_END);
            let mut npc = vec![OP_EVENTHIDE, 1];
            npc.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
            npc.push(OP_END);
            let mut e = scene_vm(master, npc);
            assert_eq!(e.step(), StepResult::Waiting);
            assert!(e.scene_waiting());
            assert!(e.take_cues().is_empty());
            assert_eq!(e.step(), StepResult::Idle);
            assert!(!e.scene_waiting());
            assert_eq!(
                e.take_cues(),
                [EventCue::ActorHide {
                    target: ActorLookup(NPC_SERVER_ID),
                    hide: true,
                }]
            );
            assert_eq!(e.step(), StepResult::Idle);
            assert!(e.take_cues().is_empty());
        }
    }

    #[test]
    fn tag_zero_priority_waits_release_but_presence_waits_retain_retired_tags() {
        for enqueue_and_wait in [false, true] {
            let mut master = vec![if enqueue_and_wait {
                OP_REQSET_PRIORITY
            } else {
                OP_REQSET
            }];
            master.extend_from_slice(&reqset_operands(8, NPC_SERVER_ID, 0));
            if !enqueue_and_wait {
                master.push(OP_REQWAIT);
                master.extend_from_slice(&reqwait_operands(8, NPC_SERVER_ID));
            }
            master.push(OP_END);
            let mut npc = vec![OP_WAIT, REF0[0], REF0[1], OP_EVENTHIDE, 1];
            npc.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
            npc.push(OP_END);
            let mut e = scene_vm_refs(master, npc, vec![WAIT_UNITS_PER_SEC as u32]);
            assert_eq!(e.step(), StepResult::Waiting);
            assert_eq!(e.exec_pointer(), if enqueue_and_wait { 0 } else { 7 });
            assert_eq!(e.step(), StepResult::Waiting);
            assert!(e.take_cues().is_empty());
            e.tick(1.1);
            assert_eq!(e.step(), StepResult::Waiting, "timer release yields");
            if enqueue_and_wait {
                assert_eq!(e.step(), StepResult::Waiting);
                assert_eq!(e.request_phase(), scene::RequestPhase::AwaitAbsence);
                assert_eq!(e.park(), Park::RequestWait);
                for _ in 0..3 {
                    assert_eq!(e.step(), StepResult::Waiting);
                }
            } else {
                assert_eq!(e.step(), StepResult::Idle);
                assert_eq!(e.request_phase(), scene::RequestPhase::New);
                assert!(!e.scene_waiting());
            }
            assert_eq!(
                e.take_cues(),
                [EventCue::ActorHide {
                    target: ActorLookup(NPC_SERVER_ID),
                    hide: true,
                }]
            );
        }
    }

    /// The NPC block's second entry carries the placeholder event id; REQSET
    /// by tag index still reaches it, because ReqSet indexes TagOffset
    /// directly (research/XiEvents/OpCodes/0x0027.md).
    #[test]
    fn placeholder_tag_entries_are_reqset_entry_points() {
        let mut master = vec![OP_REQSET];
        master.extend_from_slice(&reqset_operands(0, NPC_SERVER_ID, 1));
        master.push(OP_END);
        let mut npc_data = vec![OP_EVENTHIDE, 1];
        npc_data.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        npc_data.push(OP_END);
        let npc_block = EventBlock {
            actor: NPC_SERVER_ID,
            event_ids: vec![7, ffxi_dat::event_dat::EVENT_ID_PLACEHOLDER],
            event_offsets: vec![0, 0],
            references: vec![],
            event_data: npc_data,
        };
        let mut dat = ffxi_dat::event_dat::EventDat {
            blocks: vec![block(master.clone(), vec![])],
        };
        dat.blocks.push(npc_block);

        let mut e = vm(master, vec![]);
        e.attach_scene(
            std::sync::Arc::new(dat),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the master ends; the child is queued"
        );
        assert_eq!(e.step(), StepResult::Idle);
        assert_eq!(
            e.take_cues(),
            [EventCue::ActorHide {
                target: ActorLookup(NPC_SERVER_ID),
                hide: true,
            }]
        );
    }

    /// Master: `OP_REQSET` the NPC's tag 0, then END. The NPC sets its speed,
    /// walks to a goal (case 0), and holds on the arrival test (case 1)
    /// (research/XiEvents/OpCodes/0x001F.md). NPC block: [0..3) speed =
    /// refs[0] * 0.1; [3..11) MOVE case 0 goal: x @2, z @4 and y @6 as work
    /// operands, all through the References table because a plain bytecode
    /// value is a work-store index; [11..13) MOVE case 1; [13] END. With no
    /// known start position case 1 falls through. A placed actor holds case 1
    /// while the VM walks it, and each step reports a reached transform.
    #[test]
    fn npc_move_emits_actor_move_and_case1_holds_while_the_vm_walks() {
        let npc = vec![
            OP_SPEED_TEST,
            REF0[0],
            REF0[1],
            OP_MOVE_TEST,
            0,
            REF2[0],
            REF2[1],
            REF3[0],
            REF3[1],
            REF1[0],
            REF1[1],
            OP_MOVE_TEST,
            1,
            OP_END,
        ];

        /// References[0]: the raw speed operand; * EVENT_SPEED_SCALE it is 1.0 yalm/s.
        const MOVE_SPEED_REF: u32 = 10;
        /// References[1]: the y goal -5 (a bytecode literal cannot carry it).
        const NEG_FIVE_REF: u32 = (-5_i32) as u32;
        /// References[2]: the x goal.
        const GOAL_X_REF: u32 = 20;
        /// References[3]: the z goal.
        const GOAL_Z_REF: u32 = 40;

        let mut master = vec![OP_REQSET];
        master.extend_from_slice(&reqset_operands(0, NPC_SERVER_ID, 1));
        master.push(OP_END);
        let mut dat = ffxi_dat::event_dat::EventDat {
            blocks: vec![block(master.clone(), vec![])],
        };
        dat.blocks.push(EventBlock {
            actor: NPC_SERVER_ID,
            event_ids: vec![7, 7],
            event_offsets: vec![0, 0],
            references: vec![MOVE_SPEED_REF, NEG_FIVE_REF, GOAL_X_REF, GOAL_Z_REF],
            event_data: npc.clone(),
        });

        let mut e = vm(master, vec![]);
        e.attach_scene(
            std::sync::Arc::new(dat),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the master ends; the child is queued"
        );
        let mut cues = Vec::new();
        let mut idle = false;
        for _ in 0..3 {
            let result = e.step();
            cues.extend(e.take_cues());
            if result == StepResult::Idle {
                idle = true;
                break;
            }
        }
        assert!(idle, "no start position: the wait falls through");
        assert_eq!(
            cues,
            [EventCue::ActorMove {
                actor: ActorLookup(NPC_SERVER_ID),
                goal: crate::vm::scene::EventPosition {
                    x: 20,
                    y: -5,
                    z: 40,
                    heading: 0,
                },
                speed: MOVE_SPEED_REF as i32,
                spatial: false,
            }]
        );

        let mut master = vec![OP_REQSET];
        master.extend_from_slice(&reqset_operands(0, NPC_SERVER_ID, 1));
        master.push(OP_END);
        let mut dat = ffxi_dat::event_dat::EventDat {
            blocks: vec![block(master.clone(), vec![])],
        };
        dat.blocks.push(EventBlock {
            actor: NPC_SERVER_ID,
            event_ids: vec![7, 7],
            event_offsets: vec![0, 0],
            references: vec![MOVE_SPEED_REF, NEG_FIVE_REF, GOAL_X_REF, GOAL_Z_REF],
            event_data: npc,
        });

        let mut e = placed_npc_vm(master, dat);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the master ends; the child is queued"
        );
        assert_eq!(e.step(), StepResult::Waiting, "case 1 holds the walk");
        assert_eq!(e.take_cues().len(), 1, "the move cue went out with case 0");
        e.tick(0.02);
        assert_eq!(e.step(), StepResult::Waiting, "the walk has not arrived");
        let [EventCue::ActorTransform { actor, position }] = e.take_cues()[..] else {
            panic!("one walk step");
        };
        assert_eq!(actor, ActorLookup(NPC_SERVER_ID));
        assert!(position.x > 0 && position.x < 20 && position.y == -5);
        e.tick(1.5);
        assert_eq!(e.step(), StepResult::Idle, "arrival releases the poll");
        let [EventCue::ActorTransform { actor, position }] = e.take_cues()[..] else {
            panic!("one arrival step");
        };
        assert_eq!(actor, ActorLookup(NPC_SERVER_ID));
        assert_eq!((position.x, position.y, position.z), (20, -5, 40));
    }

    /// A scene VM whose NPC_SERVER_ID entity starts at the event origin.
    fn placed_npc_vm(master: Vec<u8>, dat: ffxi_dat::event_dat::EventDat) -> EventVm {
        let mut e = vm(master, vec![]);
        e.set_entity_positions(&std::collections::HashMap::from([(
            NPC_SERVER_ID,
            crate::vm::scene::EventPosition::default(),
        )]));
        e.attach_scene(
            std::sync::Arc::new(dat),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        e
    }

    /// Event 503's guard tag[2] shape: the master REQSETs a one-line sub-script
    /// (speakerless PRINT_MSG + MESWAIT + END) onto an NPC and then REQWAITs on
    /// that actor. The child's line must surface to the host, the dismissal must
    /// reach the child, and its END must drain the stack so the REQWAIT passes.
    /// The child's first frame opens its line with the message id from the NPC
    /// block's references table; the re-step parks while the frame is up, and
    /// the master's REQWAIT still holds because the child request has not
    /// drained.
    #[test]
    fn child_dialog_frame_surfaces_and_dismissal_releases_the_reqwait() {
        let mut master = vec![OP_REQSET];
        master.extend_from_slice(&reqset_operands(110, NPC_SERVER_ID, 1));
        master.push(OP_REQWAIT);
        master.extend_from_slice(&reqwait_operands(110, NPC_SERVER_ID));
        master.push(OP_END);
        let npc = vec![OP_MESSAGE_UNNAMED, REF0[0], REF0[1], OP_MESWAIT, OP_END];

        let mut e = scene_vm_refs(master, npc, vec![MSG_ID]);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the master ends; the child is queued behind its REQWAIT"
        );
        let StepResult::AwaitMessage(m) = e.step() else {
            panic!("the child's dialog frame did not surface");
        };
        assert_eq!(m.message_id, MSG_ID);
        assert_eq!(
            m.speaker_index, None,
            "0x48 prints through the nameless path"
        );
        assert_eq!(e.step(), StepResult::Waiting);
        e.dismiss_message();
        assert_eq!(
            e.step(),
            StepResult::Idle,
            "the dismissal reaches the child; its END drains the stack and releases the REQWAIT"
        );
    }

    /// Two children that both park on a dialog in one pass: retail's single
    /// global open flag holds one frame at a time, so only the first surfaces;
    /// the second is dropped rather than stalling its own stack behind it.
    /// The one global flag is a static read (docs/reference-citation-events-vm3-contracts.json).
    /// What retail does with the second message is unverified.
    #[test]
    fn second_child_parking_on_a_dialog_is_dropped_while_the_first_frame_stays_up() {
        const NPC2_SERVER_ID: u32 = 0x0100_02C6;
        let line = vec![OP_MESSAGE_UNNAMED, REF0[0], REF0[1], OP_MESWAIT, OP_END];

        let mut master = vec![OP_REQSET];
        master.extend_from_slice(&reqset_operands(1, NPC_SERVER_ID, 1));
        master.push(OP_REQSET);
        master.extend_from_slice(&reqset_operands(1, NPC2_SERVER_ID, 1));
        master.push(OP_END);

        let mut dat = ffxi_dat::event_dat::EventDat {
            blocks: vec![block(master.clone(), vec![])],
        };
        for actor in [NPC_SERVER_ID, NPC2_SERVER_ID] {
            dat.blocks.push(EventBlock {
                actor,
                event_ids: vec![7, 7],
                event_offsets: vec![0, 0],
                references: vec![MSG_ID],
                event_data: line.clone(),
            });
        }

        let mut e = vm(master, vec![]);
        e.attach_scene(
            std::sync::Arc::new(dat),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        assert_eq!(e.step(), StepResult::Waiting, "both requests are queued");
        let StepResult::AwaitMessage(_) = e.step() else {
            panic!("the first child's dialog frame did not surface");
        };
        e.dismiss_message();
        assert_eq!(
            e.step(),
            StepResult::Idle,
            "only the surfaced child remains; its END drains the last stack"
        );
    }

    /// A child that stops on an opcode this VM does not run must actually leave
    /// its actor's stack: a zombie request would keep the master's REQWAIT
    /// parked forever. Event 503's party walk-in children hit exactly this at
    /// their CodeMOVE2 pair, which stalled the event between E3 and E4. The
    /// `OP_LOADROOM` with an undocumented sub stops the VM (sub_size has no
    /// width for it), so the child cannot drain on its own; the first frame
    /// stops there and is dropped, and the REQWAIT sees an empty stack so the
    /// event can finish.
    #[test]
    fn child_stopped_on_unrunnable_opcode_is_dropped_and_releases_the_reqwait() {
        let mut master = vec![OP_REQSET];
        master.extend_from_slice(&reqset_operands(3, NPC_SERVER_ID, 1));
        master.push(OP_REQWAIT);
        master.extend_from_slice(&reqwait_operands(3, NPC_SERVER_ID));
        master.push(OP_END);
        let npc = vec![OP_LOADROOM, 0xFF, 0, 0, OP_END];

        let mut e = scene_vm_refs(master, npc, vec![]);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the master ends; the child is queued behind its REQWAIT"
        );
        assert_eq!(
            e.step(),
            StepResult::Idle,
            "the unrunnable child is dropped; its REQWAIT releases"
        );
    }

    /// CodeMOVE2 is retail's uncalibrated twin of MOVE: case 0 emits the walk
    /// cue, case 1 holds while the VM walks the actor and advances exactly two
    /// bytes so the next opcode still runs. Event 503's party children open
    /// their tag[2] walk-in with this pair. NPC block: [0..3) speed = refs[0] * EVENT_SPEED_SCALE;
    /// [3..11) CodeMOVE2 case 0 goal: x @2, z @4 and y @6 through the
    /// References table; [11..13) CodeMOVE2 case 1; then an EVENTHIDE cue that
    /// only runs if case 1 advanced two bytes instead of the table's widest
    /// eight. A placed actor holds case 1 until the walk arrives.
    /// 0x5A as the three-axis twin of 0x1F is a static read:
    /// docs/reference-citation-events-scene-cue-contracts.json.
    #[test]
    fn code_move2_walks_like_move_on_an_npc_child() {
        const CODE_MOVE2: u8 = 0x5A;
        let mut npc = vec![OP_SPEED_TEST, REF0[0], REF0[1]];
        npc.extend_from_slice(&[CODE_MOVE2, 0]);
        npc.extend_from_slice(&REF2);
        npc.extend_from_slice(&REF3);
        npc.extend_from_slice(&REF1);
        npc.extend_from_slice(&[CODE_MOVE2, 1]);
        npc.push(OP_EVENTHIDE);
        npc.push(1);
        npc.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        npc.push(OP_END);

        /// References[0]: the raw speed operand; * EVENT_SPEED_SCALE it is 1.0 yalm/s.
        const SPEED_REF: u32 = 10;
        /// References[1]: the y goal -5 (a bytecode literal cannot carry it).
        const NEG_FIVE_REF: u32 = (-5_i32) as u32;
        /// References[2]: the x goal.
        const GOAL_X_REF: u32 = 20;
        /// References[3]: the z goal.
        const GOAL_Z_REF: u32 = 40;

        let mut master = vec![OP_REQSET];
        master.extend_from_slice(&reqset_operands(0, NPC_SERVER_ID, 1));
        master.push(OP_END);
        let mut dat = ffxi_dat::event_dat::EventDat {
            blocks: vec![block(master.clone(), vec![])],
        };
        dat.blocks.push(EventBlock {
            actor: NPC_SERVER_ID,
            event_ids: vec![7, 7],
            event_offsets: vec![0, 0],
            references: vec![SPEED_REF, NEG_FIVE_REF, GOAL_X_REF, GOAL_Z_REF],
            event_data: npc.clone(),
        });

        let mut e = vm(master.clone(), vec![]);
        e.attach_scene(
            std::sync::Arc::new(dat),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the master ends; the child is queued"
        );
        let mut cues = Vec::new();
        let mut idle = false;
        for _ in 0..3 {
            let result = e.step();
            cues.extend(e.take_cues());
            if result == StepResult::Idle {
                idle = true;
                break;
            }
        }
        assert!(idle, "no start position: the wait falls through");
        assert_eq!(
            cues,
            [
                EventCue::ActorMove {
                    actor: ActorLookup(NPC_SERVER_ID),
                    goal: crate::vm::scene::EventPosition {
                        x: 20,
                        y: -5,
                        z: 40,
                        heading: 0,
                    },
                    speed: SPEED_REF as i32,
                    spatial: true,
                },
                EventCue::ActorHide {
                    target: ActorLookup(NPC_SERVER_ID),
                    hide: true,
                }
            ],
            "the hide follows the wait"
        );

        let mut dat = ffxi_dat::event_dat::EventDat {
            blocks: vec![block(master.clone(), vec![])],
        };
        dat.blocks.push(EventBlock {
            actor: NPC_SERVER_ID,
            event_ids: vec![7, 7],
            event_offsets: vec![0, 0],
            references: vec![SPEED_REF, NEG_FIVE_REF, GOAL_X_REF, GOAL_Z_REF],
            event_data: npc,
        });

        let mut e = placed_npc_vm(master.clone(), dat);
        assert_eq!(
            e.step(),
            StepResult::Waiting,
            "the master ends; the child is queued"
        );
        assert_eq!(e.step(), StepResult::Waiting, "case 1 holds the walk");
        assert_eq!(e.take_cues().len(), 1, "the move cue went out with case 0");
        e.tick(1.5);
        assert_eq!(e.step(), StepResult::Idle, "arrival releases the poll");
        let cues = e.take_cues();
        assert!(
            matches!(cues[0], EventCue::ActorTransform { position, .. }
                if (position.x, position.y, position.z) == (20, -5, 40)),
            "{cues:?}"
        );
        assert!(matches!(cues[1], EventCue::ActorHide { hide: true, .. }));
    }

    /// Trigger-packet parameters ride along on every message opcode.
    #[test]
    fn params_flow_through_every_message_opcode() {
        let params = vec![3, 4];
        for (op, operands) in [
            (OP_MESSAGE, REF0.to_vec()),
            (OP_MESSAGE_UNNAMED, REF0.to_vec()),
            (OP_MESSAGE_ACTOR, {
                let mut o = NPC_SERVER_ID.to_le_bytes().to_vec();
                o.extend_from_slice(&REF0);
                o
            }),
        ] {
            let data = message_program(op, &operands);
            let mut e = EventVm::start(&block(data, vec![MSG_ID]), 7, 5, params.clone()).unwrap();
            let result = e.step();
            let m = if op == OP_MESSAGE {
                assert_eq!(result, StepResult::Waiting);
                e.take_message_publications().pop().unwrap()
            } else {
                let StepResult::AwaitMessage(m) = result else {
                    panic!("missing legacy message");
                };
                m
            };
            assert_eq!(m.params, params, "op 0x{op:02X} dropped event params");
        }
    }

    /// 0xB6 case 0x16 gives the local player a whole look and case 0x17 a
    /// scale. The Ancestry Moogle preview runs them with a Mithra (race 7),
    /// face 3 and hair 1 (face word 7), armour words 8, weapon words 0 and
    /// 93 percent.
    #[test]
    fn lookset_player_cases_set_the_local_player_look_and_scale() {
        // References: 0 = race, 1 = face word, 2 = armour, 3 = weapon, 4 = percent.
        let refs = vec![7, 7, 8, 0, 93];
        let mut data = vec![OP_LOOKSET, LOOKSET_PLAYER_LOOK, 0, 0x80, 1, 0x80];
        for _ in 0..5 {
            data.extend_from_slice(&[2, 0x80]);
        }
        for _ in 0..3 {
            data.extend_from_slice(&[3, 0x80]);
        }
        data.extend_from_slice(&[OP_LOOKSET, LOOKSET_PLAYER_SCALE, 4, 0x80]);
        data.push(OP_END);
        let mut e = vm(data, refs);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 26);
        assert_eq!(
            e.take_cues(),
            vec![
                EventCue::ActorLook {
                    actor: ActorLookup::LOCAL_PLAYER,
                    race: 7,
                    face: 7,
                    equipment: [8, 8, 8, 8, 8, 0, 0, 0],
                },
                EventCue::ActorScale {
                    actor: ActorLookup::LOCAL_PLAYER,
                    percent: 93,
                },
            ]
        );
    }

    /// 0xB6 cases 0x0B and 0x0F set the event actor's own look and scale; the
    /// Previous Race ghost runs them from its request routine. Case 0x0B has no
    /// ranged word.
    #[test]
    fn lookset_actor_cases_set_the_event_actor_look_and_scale() {
        let refs = vec![2, 3, 8, 0, 100];
        let mut data = vec![OP_LOOKSET, LOOKSET_ACTOR_LOOK, 0, 0x80, 1, 0x80];
        for _ in 0..5 {
            data.extend_from_slice(&[2, 0x80]);
        }
        for _ in 0..2 {
            data.extend_from_slice(&[3, 0x80]);
        }
        data.extend_from_slice(&[OP_LOOKSET, LOOKSET_ACTOR_SCALE, 4, 0x80]);
        data.push(OP_END);
        let mut e = vm(data, refs);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 24);
        assert_eq!(
            e.take_cues(),
            vec![
                EventCue::ActorLook {
                    actor: ActorLookup::EVENT_ENTITY,
                    race: 2,
                    face: 3,
                    equipment: [8, 8, 8, 8, 8, 0, 0, 0],
                },
                EventCue::ActorScale {
                    actor: ActorLookup::EVENT_ENTITY,
                    percent: 100,
                },
            ]
        );
    }

    /// 0xB6 case 0x0D builds the event actor's chocobo look: race 32 plus the
    /// colour operand, then body, head, feet and hands from the next four. The
    /// first operand is no look word. Distinct values show which operand each
    /// word takes
    /// (docs/chocobo-stall-lookset-words-implement-084c-w73-20261224.json).
    #[test]
    fn lookset_case_thirteen_builds_the_event_actor_chocobo_look() {
        let refs = vec![9, 1, 5, 6, 7, 8];
        let mut data = vec![OP_LOOKSET, LOOKSET_ACTOR_CHOCOBO_LOOK];
        for reference in 0u8..6 {
            data.extend_from_slice(&[reference, 0x80]);
        }
        data.push(OP_END);
        let mut e = vm(data, refs);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 14);
        assert_eq!(
            e.take_cues(),
            vec![EventCue::ActorLook {
                actor: ActorLookup::EVENT_ENTITY,
                race: 33,
                face: 0,
                equipment: [6, 5, 8, 0, 7, 0, 0, 0],
            }]
        );
    }

    /// 0xB6 case 0x11 names a furnishing model. The Mog Garden plant pots of zone 280 event 1000
    /// take it from a local work value.
    #[test]
    fn lookset_case_seventeen_sets_the_furnishing_of_the_event_entity() {
        let data = vec![OP_LOOKSET, LOOKSET_FURNISHING, 0, 0x80, OP_END];
        let mut e = vm(data, vec![0x5A]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 4);
        assert_eq!(
            e.take_cues(),
            vec![EventCue::ActorFurnishing {
                actor: ActorLookup::EVENT_ENTITY,
                model: 0x5A,
            }]
        );
    }

    /// 0xB6 case 0x0E is case 0x0D with the legs word in a seventh operand.
    #[test]
    fn lookset_case_fourteen_adds_legs_to_the_chocobo_look() {
        let mut data = vec![OP_LOOKSET, LOOKSET_ACTOR_CHOCOBO_LOOK_LEGS];
        for reference in 0u8..7 {
            data.extend_from_slice(&[reference, 0x80]);
        }
        data.push(OP_END);
        let mut e = vm(data, vec![9, 1, 5, 6, 7, 8, 4]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 16);
        assert_eq!(
            e.take_cues(),
            vec![EventCue::ActorLook {
                actor: ActorLookup::EVENT_ENTITY,
                race: 33,
                face: 0,
                equipment: [6, 5, 8, 4, 7, 0, 0, 0],
            }]
        );
    }

    /// Zone 112 event 68 gives actor 0x10701B8 model 1710 through entry 2.
    #[test]
    fn lookset_case_twelve_names_an_initialized_model() {
        assert_eq!(
            cues_of(
                OP_LOOKSET,
                &[LOOKSET_ACTOR_INITIALIZED_MODEL, 0x00, 0x80],
                vec![1710]
            ),
            [EventCue::ActorInitializedModel {
                actor: ActorLookup::EVENT_ENTITY,
                model: 1710,
            }]
        );
    }

    /// 0xB6 cases 1 to 0x0A each write one word of the event entity's look.
    #[test]
    fn lookset_word_cases_write_one_look_word_each() {
        for case in LOOKSET_WORD_FIRST..=LOOKSET_WORD_LAST {
            let data = vec![OP_LOOKSET, case, 0, 0x80, OP_END];
            let mut e = vm(data, vec![0x13D]);
            assert_eq!(e.step(), StepResult::Done);
            assert_eq!(e.exec_pointer(), 4);
            assert_eq!(
                e.take_cues(),
                vec![EventCue::ActorLookWord {
                    actor: ActorLookup::EVENT_ENTITY,
                    case,
                    value: 0x13D,
                }]
            );
        }
    }

    /// 0xB4 case 5 parameter 0 turns auto-confirm on, parameter 1 clears it,
    /// and other parameters change nothing (docs/event-prompt-codes-research-20261202.md).
    #[test]
    fn window_case_five_toggles_auto_confirm() {
        assert_eq!(
            cues_of(OP_WINDOW, &[0x05, 0x00], vec![]),
            [EventCue::AutoConfirm { on: true }]
        );
        assert_eq!(
            cues_of(OP_WINDOW, &[0x05, 0x01], vec![]),
            [EventCue::AutoConfirm { on: false }]
        );
        assert_eq!(cues_of(OP_WINDOW, &[0x05, 0x02], vec![]), []);
    }

    #[test]
    fn window_case_six_sets_the_query_confirm_mode() {
        for (parameter, mode) in [
            (0, QueryConfirm::Once),
            (1, QueryConfirm::Off),
            (2, QueryConfirm::Held),
        ] {
            assert_eq!(
                cues_of(OP_WINDOW, &[0x06, parameter], vec![]),
                [EventCue::QueryConfirm(mode)]
            );
        }
        assert_eq!(cues_of(OP_WINDOW, &[0x06, 0x03], vec![]), []);
    }

    /// 0xB4 case 0: the inline 16-byte literal at +4 fills the work string the
    /// +2 operand selects (research/XiEvents/OpCodes/0x00B4.md).
    #[test]
    fn window_case_zero_copies_the_inline_literal_into_the_work_string() {
        let literal: [u8; 16] = *b"Sajj'aka\0\0\0\0\0\0\0\0";
        let mut data = vec![OP_WINDOW, 0x00];
        data.extend_from_slice(&3u16.to_le_bytes());
        data.extend_from_slice(&literal);
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(step_through_yields(&mut e), StepResult::Done);
        assert_eq!(e.exec_pointer(), 20);
        assert_eq!(work_str(&e, 3), literal);
    }

    /// 0xB6 case 0 sets the event entity's NPC model id from its work operand.
    /// Rabao event 2001 runs it on the Pilgrim Moogle with the value 82.
    #[test]
    fn lookset_case_zero_sets_the_event_entity_model() {
        let mut data = vec![OP_LOOKSET, 0x00];
        data.extend_from_slice(&0x8003u16.to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![0, 0, 0, 82]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 4);
        assert_eq!(
            e.take_cues(),
            vec![EventCue::ActorModel {
                actor: ActorLookup::EVENT_ENTITY,
                model: 82,
            }]
        );
    }

    /// 0xB4 case 0 keeps at most 15 visible bytes: byte 15 of the literal is
    /// forced to NUL (Bead kuluu-next-yxn4.13 notes).
    #[test]
    fn window_case_zero_forces_the_sixteenth_byte_to_nul() {
        let literal: [u8; 16] = *b"Invincible@Shiel";
        let mut data = vec![OP_WINDOW, 0x00];
        data.extend_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(&literal);
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(step_through_yields(&mut e), StepResult::Done);
        assert_eq!(&work_str(&e, 0), b"Invincible@Shie\0");
    }

    /// 0xB4 case 0x13: as case 0, and each '@' in the 15 visible bytes becomes
    /// a space. Zone 230 block 298 tag 9 stores "Jakoh@Wahcondalo" this way
    /// (Bead kuluu-next-yxn4.13 notes).
    #[test]
    fn window_case_0x13_turns_at_signs_into_spaces_and_caps_at_fifteen() {
        let literal: [u8; 16] = *b"Jakoh@Wahcondalo";
        let mut data = vec![OP_WINDOW, 0x13];
        data.extend_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(&literal);
        data.extend_from_slice(&[OP_NAMESET, 0x00]);
        data.extend_from_slice(&0u16.to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(step_through_yields(&mut e), StepResult::Done);
        assert_eq!(e.exec_pointer(), 24);
        assert_eq!(
            e.take_cues(),
            vec![EventCue::EntityName {
                actor: ActorLookup::EVENT_ENTITY,
                name: *b"Jakoh Wahcondal\0",
            }]
        );
    }

    /// 0xB4 case 1: the +4 work operand is the PENDINGSTR index, routed through
    /// the same getworkofs as every other operand — here a References-flagged
    /// value naming refs[7] (research/XiEvents/OpCodes/0x00B4.md).
    #[test]
    fn window_case_one_reads_the_pending_str_entry_the_work_operand_selects() {
        let mut data = vec![OP_WINDOW, 0x01];
        data.extend_from_slice(&3u16.to_le_bytes());
        data.extend_from_slice(&REF7);
        data.push(OP_END);
        let mut pending = [[0u8; 16]; 4];
        pending[2] = *b"pending-two\0\0\0\0\0";
        let mut e = vm(data, vec![0, 0, 0, 0, 0, 0, 0, 2]);
        e.apply_pending_str(&pending);
        assert_eq!(step_through_yields(&mut e), StepResult::Done);
        assert_eq!(work_str(&e, 3), pending[2]);
    }

    /// The `OP_WINDOW` case 1 with a literal index past the four-entry table:
    /// retail lands on entry 0, not the clamped last entry.
    /// Contract observed (static): docs/reference-citation-events-vm3-contracts.json.
    #[test]
    fn window_case_one_out_of_range_index_reads_slot_zero() {
        let mut data = vec![OP_WINDOW, 0x01];
        data.extend_from_slice(&3u16.to_le_bytes());
        data.extend_from_slice(&9u16.to_le_bytes());
        data.push(OP_END);
        let mut pending = [[0u8; 16]; 4];
        pending[0] = *b"zero\0\0\0\0\0\0\0\0\0\0\0\0";
        pending[3] = *b"three\0\0\0\0\0\0\0\0\0\0\0";
        let mut e = vm(data, vec![]);
        e.apply_pending_str(&pending);
        assert_eq!(step_through_yields(&mut e), StepResult::Done);
        assert_eq!(work_str(&e, 3), pending[0], "out of range lands on entry 0");
    }

    /// 0xB4 case 1 reads the pending-string table. s2c 0x059 writes only the
    /// event string table, so the case keeps the earlier pending string
    /// (docs/packet-audit-pending-str-tables-implement-5f9d-w58-20261228.json).
    #[test]
    fn window_case_one_ignores_the_world_pass_string_slot() {
        let mut data = vec![OP_WINDOW, 0x01];
        data.extend_from_slice(&3u16.to_le_bytes());
        data.extend_from_slice(&0u16.to_le_bytes());
        data.push(OP_END);
        let mut pending = [[0u8; 16]; 4];
        pending[0] = *b"old-pending\0\0\0\0\0";
        let mut e = vm(data, vec![]);
        e.apply_pending_str(&pending);
        e.apply_world_pass_reply(&crate::vm::WorldPassReply {
            code: *b"4082293717\0\0\0\0\0\0",
            ..Default::default()
        });
        assert_eq!(step_through_yields(&mut e), StepResult::Done);
        assert_eq!(work_str(&e, 3), pending[0]);
        assert_eq!(&e.event_strings()[0][..10], b"4082293717");
    }

    /// 0xB4 case 4 writes the work string into both string tables.
    #[test]
    fn window_case_four_writes_both_string_tables() {
        let mut data = vec![OP_WINDOW, EVENT_STRING_WRITE];
        data.extend_from_slice(&0x37u16.to_le_bytes());
        data.extend_from_slice(&REF7);
        data.push(OP_END);
        let mut e = vm(data, vec![0, 0, 0, 0, 0, 0, 0, 2]);
        set_work_str(&e, 0x37, *b"Rival\0\0\0\0\0\0\0\0\0\0\0");
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(&e.event_strings()[2][..5], b"Rival");
        assert_eq!(&e.pending_strings()[2][..5], b"Rival");
    }

    /// 0xB7 case 1 reads the player's name into a work string, and the 0xB5
    /// that follows renames the event entity with it (zone 237 event 930).
    #[test]
    fn player_name_read_renames_the_event_entity() {
        let mut data = vec![OP_B7, ACTOR_NAME_READ, 0x00, 0x00];
        data.extend_from_slice(&0x7FFF_FFF0u32.to_le_bytes());
        data.extend_from_slice(&[OP_NAMESET, 0x00, 0x00, 0x00]);
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        e.set_player_name("Surveyfour");
        assert_eq!(step_through_yields(&mut e), StepResult::Done);
        assert_eq!(
            e.take_cues(),
            vec![EventCue::EntityName {
                actor: ActorLookup::EVENT_ENTITY,
                name: *b"Surveyfour\0\0\0\0\0\0",
            }]
        );
    }

    /// 0xB7 case 1 on an NPC writes its name into the work string at +2
    /// (zone 256 event 5204). The lookup's low bits are the target index.
    #[test]
    fn actor_name_read_writes_an_npc_name() {
        let names = Arc::new(std::collections::HashMap::from([
            (0x0DA_u16, "Tuffle-Buffle".to_string()),
            (5, "A name past fifteen bytes".to_string()),
        ]));
        for (lookup, expected) in [
            (0x0100_00DA_u32, *b"Tuffle-Buffle\0\0\0"),
            (ActorLookup::EVENT_ENTITY.0, *b"A name past fif\0"),
        ] {
            let mut data = vec![OP_B7, ACTOR_NAME_READ, 0x03, 0x00];
            data.extend_from_slice(&lookup.to_le_bytes());
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            e.set_actor_names(names.clone());
            assert_eq!(step_through_yields(&mut e), StepResult::Done);
            assert_eq!(work_str(&e, 3), expected, "lookup {lookup:#010x}");
        }
    }

    /// An actor without a name and the other 0xB7 cases leave the string as it was.
    #[test]
    fn actor_name_read_leaves_other_strings_unwritten() {
        let before: [u8; 16] = *b"before\0\0\0\0\0\0\0\0\0\0";
        for (case, lookup) in [
            (ACTOR_NAME_READ, 0x0100_00E8_u32),
            (0x02, 0x0100_00DA),
            (0x03, 0x0100_00DA),
            (0x04, 0x0100_00DA),
        ] {
            let mut data = vec![OP_B7, case, 0x03, 0x00];
            data.extend_from_slice(&lookup.to_le_bytes());
            data.push(OP_END);
            let mut e = vm(data, vec![]);
            e.set_actor_names(Arc::new(std::collections::HashMap::from([(
                0x0DA,
                "Tuffle-Buffle".to_string(),
            )])));
            set_work_str(&e, 3, before);
            assert_eq!(step_through_yields(&mut e), StepResult::Done);
            assert_eq!(work_str(&e, 3), before, "case {case}");
        }
    }

    /// 0xC2: case 1 marks each open member slot, and case 2 turns the picked slot into the id.
    #[test]
    fn mog_house_visit_writes_the_member_mask_and_the_picked_id() {
        const MASK: usize = 1;
        const CHOICE: usize = 2;
        const PICK: usize = 3;
        let data = vec![
            OP_MOGHOUSE_VISIT,
            MOG_VISIT_MASK,
            MASK as u8,
            0,
            OP_MOGHOUSE_VISIT,
            MOG_VISIT_PICK,
            CHOICE as u8,
            0,
            PICK as u8,
            0,
            OP_END,
        ];
        let mut members: MogVisitMembers = [None; MOG_VISIT_SLOTS];
        members[1] = Some(0x0101);
        members[3] = Some(0x0303);
        for (open, choice, mask, id) in [
            (members, 1, 0b1010, 0x0101),
            (members, 3, 0b1010, 0x0303),
            (members, 0, 0b1010, 0),
            (members, 2, 0b1010, 0),
            (members, 20, 0b1010, 0),
            ([None; MOG_VISIT_SLOTS], 1, 0, 0),
        ] {
            let mut e = vm(data.clone(), vec![]);
            e.set_mog_visit_members(open);
            e.actor_state.lock().unwrap().work_local[CHOICE] = choice;
            assert_eq!(e.step(), StepResult::Done);
            let work = e.actor_state.lock().unwrap().work_local;
            assert_eq!([work[MASK], work[PICK]], [mask, id], "choice {choice}");
            assert_eq!(e.exec_pointer(), 10);
        }
    }

    /// 0xB5 case 0: the event entity's display name becomes the work string the
    /// +2 operand selects; the canonical rename is a 0xB4 case 0 right before
    /// it (research/XiEvents/OpCodes/0x00B5.md).
    #[test]
    fn nameset_case_zero_emits_the_event_entity_name_cue() {
        let literal: [u8; 16] = *b"Sajj'aka\0\0\0\0\0\0\0\0";
        let mut data = vec![OP_WINDOW, 0x00];
        data.extend_from_slice(&5u16.to_le_bytes());
        data.extend_from_slice(&literal);
        data.extend_from_slice(&[OP_NAMESET, 0x00]);
        data.extend_from_slice(&5u16.to_le_bytes());
        data.push(OP_END);
        let mut e = vm(data, vec![]);
        assert_eq!(step_through_yields(&mut e), StepResult::Done);
        assert_eq!(e.exec_pointer(), 24);
        assert_eq!(
            e.take_cues(),
            vec![EventCue::EntityName {
                actor: ActorLookup::EVENT_ENTITY,
                name: literal,
            }]
        );
    }

    /// A string at slot n shares WorkLocal with integer slots n..n+4. Zone 104
    /// event 31 clears integer slot 4, writes a name literal to string slot 4,
    /// and renames the actor only when integer slot 4 is then nonzero.
    #[test]
    fn work_string_fills_the_integer_slots_a_rename_guard_tests() {
        let literal: [u8; 16] = *b"Feliz\0\0\0\0\0\0\0\0\0\0\0";
        let mut data = vec![OP_GET_STORE, 0x04, 0x00, 0x00, 0x80];
        data.extend_from_slice(&[OP_WINDOW, 0x00, 0x04, 0x00]);
        data.extend_from_slice(&literal);
        data.extend_from_slice(&[OP_IF, 0x04, 0x00, 0x00, 0x80, 0x01, 37, 0x00]);
        data.extend_from_slice(&[OP_NAMESET, 0x00, 0x04, 0x00]);
        assert_eq!(data.len(), 37);
        data.push(OP_END);
        let mut e = vm(data, vec![0]);
        assert_eq!(step_through_yields(&mut e), StepResult::Done);
        let work_local = e.actor_state.lock().unwrap().work_local;
        assert_eq!(
            &work_local[4..8],
            &[u32::from_le_bytes(*b"Feli"), u32::from(b'z'), 0, 0]
        );
        assert_eq!(
            e.take_cues(),
            vec![EventCue::EntityName {
                actor: ActorLookup::EVENT_ENTITY,
                name: literal,
            }]
        );
    }

    /// An integer store inside a string slot changes the string read there.
    #[test]
    fn integer_store_shows_through_the_string_view() {
        let mut e = vm(
            vec![OP_GET_STORE, 0x05, 0x00, 0x00, 0x80, OP_END],
            vec![u32::from_le_bytes(*b"abcd")],
        );
        set_work_str(&e, 4, *b"0123456789ABCDE\0");
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(&work_str(&e, 4), b"0123abcd89ABCDE\0");
    }

    /// 0xDA stores provider entry 67 through the operand at +1 and advances 3.
    #[test]
    fn da_stores_provider_entry_67_and_advances_three() {
        for (provider, expected) in [(Some(0x8000_0001u32), 0x8000_0001u32), (None, u32::MAX)] {
            let mut e = vm(vec![0xDA, 0x02, 0x00, OP_END], vec![]);
            e.set_event_data_entry_67(provider);
            assert_eq!(e.step(), StepResult::Done);
            assert_eq!(e.exec_pointer(), 3);
            assert!(e.take_cues().is_empty());
            assert_eq!(e.actor_state.lock().unwrap().work_local[2], expected);
        }
    }

    /// 0xB4 case 9 writes the open pane's remaining units to a WorkLocal or
    /// Work_Zone destination, and 0 when the pane is closed or not installed.
    #[test]
    fn window_case_9_reads_casting_time_remaining() {
        let readout = crate::CastingTimeReadout::default();
        // (installed, published, destination operand, expected)
        for (installed, published, dest, expected) in [
            (false, None, [0x03, 0x00], 0u32),
            (true, None, [0x03, 0x00], 0),
            (true, Some(437), [0x03, 0x00], 437),
            (true, Some(437), [0x05, 0x10], 437),
        ] {
            readout.publish(published);
            let mut e = vm(vec![OP_WINDOW, 0x09, dest[0], dest[1], OP_END], vec![]);
            e.actor_state.lock().unwrap().work_local[3] = 99;
            e.work_zone.lock().unwrap()[5] = 99;
            if installed {
                e.set_casting_time_readout(readout.clone());
            }
            assert_eq!(e.step(), StepResult::Waiting, "the read ends the update");
            assert_eq!(e.exec_pointer(), 4);
            let written = if dest[1] == 0x10 {
                e.work_zone.lock().unwrap()[5]
            } else {
                e.actor_state.lock().unwrap().work_local[3]
            };
            assert_eq!(written, expected, "installed {installed}, {published:?}");
        }
    }

    /// A References-flagged destination is read-only, so 0xDA stores nothing.
    #[test]
    fn da_honors_read_only_destination() {
        let mut e = vm(vec![0xDA, 0x00, 0x80, OP_END], vec![0]);
        e.set_event_data_entry_67(Some(5));
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.exec_pointer(), 3);
        assert!(e
            .actor_state
            .lock()
            .unwrap()
            .work_local
            .iter()
            .all(|&v| v == 0));
    }

    /// Zone 112 event 68, actor 17236375, offset 39905: 0xDA is a three-byte
    /// instruction, not a batch motion loader; the next instruction is 0x02.
    #[test]
    fn da_in_zone_112_event_68_emits_no_motion_cues() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(ffxi_dat::event_locate::event_dat_file_id(112)) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let Ok(dat) = ffxi_dat::event_dat::EventDat::parse(&bytes) else {
            return;
        };
        let Some(src) = dat.block_for_actor(17_236_375) else {
            return;
        };
        if src.event_data.get(39905) != Some(&0xDA) {
            return;
        }
        assert_eq!(src.event_data[39908], 0x02);
        let mut b = src.clone();
        // Cut the bytecode before the 0x02 so the step ends where 0xDA left the cursor.
        b.event_data.truncate(39908);
        b.event_ids = vec![68];
        b.event_offsets = vec![39905];
        let mut e = EventVm::start_at(&b, 39905, 5, vec![]);
        let _ = e.step();
        assert!(e
            .take_cues()
            .iter()
            .all(|c| !matches!(c, EventCue::ActorMotion { .. })));
        assert_eq!(e.exec_pointer(), 39908);
    }

    /// Zone 104 event 31: actor 17203881's entry at offset 17 names the actor
    /// "Feliz" when parameter 7 is zero. Its guard reads the name back through
    /// integer slot 4, so the rename needs the shared WorkLocal view.
    #[test]
    fn zone_104_event_31_actor_entry_renames_the_actor_feliz() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(ffxi_dat::event_locate::event_dat_file_id(104)) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let Ok(dat) = ffxi_dat::event_dat::EventDat::parse(&bytes) else {
            return;
        };
        let Some(src) = dat.block_for_actor(17_203_881) else {
            return;
        };
        if src.event_offsets.get(2) != Some(&17) {
            return;
        }
        let mut e = EventVm::start_at(src, 17, 5, vec![]);
        let _ = step_through_yields(&mut e);
        let mut feliz = [0u8; 16];
        feliz[..5].copy_from_slice(b"Feliz");
        assert!(e.take_cues().contains(&EventCue::EntityName {
            actor: ActorLookup::EVENT_ENTITY,
            name: feliz,
        }));
    }

    /// setworkstrofs refuses both stores: a References-flagged operand is
    /// read-only, and the write bound is slot 64 even though the int view runs
    /// to 80 (research/XiEvents/Event VM Functions.md).
    #[test]
    fn window_case_zero_refuses_ref_flagged_and_over_bound_destinations() {
        let literal: [u8; 16] = *b"Sajj'aka\0\0\0\0\0\0\0\0";
        for dest in [0x8003u16, 64] {
            let mut data = vec![OP_WINDOW, 0x00];
            data.extend_from_slice(&dest.to_le_bytes());
            data.extend_from_slice(&literal);
            data.push(OP_END);
            let mut e = vm(data, vec![0, 0, 0, 0]);
            assert_eq!(step_through_yields(&mut e), StepResult::Done);
            assert_eq!(
                e.actor_state.lock().unwrap().work_local,
                [0; WORK_LOCAL_LEN],
                "dest 0x{dest:04X} must not store"
            );
        }
    }

    /// The 0xB4 case 0 program that writes `literal` to the work string `dest` selects.
    fn literal_to_work_string(dest: u16, literal: [u8; 16]) -> Vec<u8> {
        let mut data = vec![OP_WINDOW, 0x00];
        data.extend_from_slice(&dest.to_le_bytes());
        data.extend_from_slice(&literal);
        data.push(OP_END);
        data
    }

    /// The name 0xB5 case 0 reads from the work string `src` selects.
    fn name_read_from(e: &EventVm, src: u16) -> [u8; 16] {
        let mut data = vec![OP_NAMESET, 0x00];
        data.extend_from_slice(&src.to_le_bytes());
        data.push(OP_END);
        let mut reader = vm(data, vec![0, 0, 0, 0]);
        reader.actor_state = e.actor_state.clone();
        reader.work_zone = e.work_zone.clone();
        assert_eq!(step_through_yields(&mut reader), StepResult::Done);
        match reader.take_cues()[..] {
            [EventCue::EntityName { name, .. }] => name,
            ref cues => panic!("expected one rename, got {cues:?}"),
        }
    }

    /// A Work_Zone string is the four zone words at its index, and a VM sharing the zone table
    /// reads it.
    #[test]
    fn a_zone_work_string_is_shared_with_a_sibling_vm() {
        let literal: [u8; 16] = *b"Sajj'aka\0\0\0\0\0\0\0\0";
        let mut e = vm(
            literal_to_work_string(WORK_ZONE_BASE as u16 + 2, literal),
            vec![],
        );
        assert_eq!(step_through_yields(&mut e), StepResult::Done);
        let words = [2, 3, 4, 5].map(|index| e.work_zone(index).to_le_bytes());
        assert_eq!(words.concat(), literal);
        assert_eq!(name_read_from(&e, WORK_ZONE_BASE as u16 + 2), literal);
    }

    #[test]
    fn work_string_writes_past_a_band_bound_change_nothing() {
        let literal: [u8; 16] = *b"Sajj'aka\0\0\0\0\0\0\0\0";
        for dest in [
            WORK_ZONE_BASE as u16 + WORK_ZONE_STR_WRITE_LEN as u16,
            PARAM_EXT_BASE as u16 + PARAM_EXT_STR_WRITE_LEN as u16,
        ] {
            let mut e = vm(literal_to_work_string(dest, literal), vec![]);
            assert_eq!(step_through_yields(&mut e), StepResult::Done);
            assert_eq!(name_read_from(&e, dest), [0; 16], "dest {dest:#06X}");
        }
    }

    #[test]
    fn a_references_operand_and_an_unserved_value_read_an_empty_string() {
        for src in [0x8003u16, 0x1800] {
            let e = vm(vec![OP_END], vec![]);
            set_work_str(&e, 3, *b"0123456789ABCDE\0");
            assert_eq!(name_read_from(&e, src), [0; 16], "src {src:#06X}");
        }
    }

    /// Copy event params 0..4 into work_local 0..4 (0x03 GET_STORE, 5-byte
    /// width): the 0x37/0x39 tests read their operands from work slots the
    /// way the authored programs do.
    fn store_params_to_work_local(data: &mut Vec<u8>) {
        for i in 0..4u16 {
            data.push(OP_GET_STORE);
            data.extend_from_slice(&i.to_le_bytes());
            data.extend_from_slice(&(4098u16 + i).to_le_bytes());
        }
    }

    fn scene_player_vm(
        data: Vec<u8>,
        params: Vec<i32>,
        start: crate::vm::scene::EventPosition,
    ) -> EventVm {
        let block = block(data, vec![]);
        let mut e = EventVm::start(&block, 7, 5, params).unwrap();
        e.attach_scene(
            std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
                blocks: vec![block],
            }),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            start,
        );
        e
    }

    /// 0x37 on the player: the authored position and facing become the
    /// tracked player position at once, published as one PlayerSnap scene
    /// action (the host's presentation only; the real position and the c2s POS
    /// stay put); the walks that follow start from here.
    #[test]
    fn set_event_pos_on_the_player_snaps_the_tracked_position() {
        let authored = crate::vm::scene::EventPosition {
            x: -56_030,
            y: 8_000,
            z: 109_070,
            heading: 1590,
        };
        let mut data = Vec::new();
        store_params_to_work_local(&mut data);
        data.push(0x37);
        for i in 0..4u16 {
            data.extend_from_slice(&i.to_le_bytes());
        }
        data.push(OP_END);
        let mut e = scene_player_vm(
            data,
            vec![authored.x, authored.z, authored.y, authored.heading],
            crate::vm::scene::EventPosition::default(),
        );
        assert_eq!(e.step(), StepResult::Idle);
        assert_eq!(
            e.take_scene_actions(),
            [crate::vm::scene::SceneAction::PlayerSnap(authored)]
        );
        assert_eq!(e.controlled_position(), Some(authored));
    }

    /// 0xBA naming the local player snaps the player like 0x37 does. The
    /// place moves the shared cell, publishes one PlayerSnap, and keeps the
    /// ActorPlace cue. A later walk then starts from the place, so the walk
    /// stays a drawn move and never a server move from the start pose.
    #[test]
    fn set_actor_pos_on_the_player_snaps_the_shared_cell() {
        let placed = crate::vm::scene::EventPosition {
            x: 93_860,
            y: 0,
            z: 110_065,
            heading: 2800,
        };
        let start = crate::vm::scene::EventPosition {
            x: 149_960,
            y: -2_000,
            z: 116_000,
            heading: 0,
        };
        let mut data = Vec::new();
        store_params_to_work_local(&mut data);
        data.push(OP_SET_ACTOR_POS);
        data.extend_from_slice(&ffxi_dat::event_dat::ZONE_PLAYER_ACTOR.to_le_bytes());
        for i in 0..4u16 {
            data.extend_from_slice(&i.to_le_bytes());
        }
        data.push(OP_END);
        let mut e = scene_player_vm(
            data,
            vec![placed.x, placed.z, placed.y, placed.heading],
            start,
        );
        assert_eq!(e.step(), StepResult::Idle);
        assert_eq!(
            e.take_scene_actions(),
            [crate::vm::scene::SceneAction::PlayerSnap(placed)]
        );
        assert_eq!(e.shared_player_position(), Some(placed));
        assert_eq!(e.controlled_position(), Some(placed));
        assert!(e.take_cues().contains(&EventCue::ActorPlace {
            actor: ActorLookup(ffxi_dat::event_dat::ZONE_PLAYER_ACTOR),
            position: placed,
        }));
    }

    /// 0x37 on the player moves the shared local-player cell every sibling VM
    /// reads: a walk child spawned after the snap starts from the snapped
    /// position, not its own zeroed scene
    /// (research/XiEvents/Event VM Functions.md).
    #[test]
    fn set_event_pos_on_the_player_moves_the_shared_cell_a_walk_child_reads() {
        let authored = crate::vm::scene::EventPosition {
            x: -365_250,
            y: -10_501,
            z: -184_858,
            heading: 3584,
        };
        let mut data = Vec::new();
        store_params_to_work_local(&mut data);
        data.push(0x37);
        for i in 0..4u16 {
            data.extend_from_slice(&i.to_le_bytes());
        }
        data.push(OP_END);
        let mut e = scene_player_vm(
            data,
            vec![authored.x, authored.z, authored.y, authored.heading],
            crate::vm::scene::EventPosition::default(),
        );
        assert_eq!(e.step(), StepResult::Idle);
        assert_eq!(
            e.shared_player_position(),
            Some(authored),
            "the snap moves the shared cell a later walk child reads"
        );
    }

    /// A player walk asks the host for its ground. A blocked report cannot move a 0x1F walk
    /// off its line, and it holds a 0x5A walk where collision left it.
    #[test]
    fn only_a_spatial_player_walk_steps_from_where_the_host_left_it() {
        use crate::vm::scene::EventPosition;
        const P: EventPosition = EventPosition {
            x: 10_000,
            y: 0,
            z: 0,
            heading: 0,
        };
        const G: EventPosition = EventPosition {
            x: 20_000,
            y: 0,
            z: 0,
            heading: 0,
        };
        let wall = EventPosition { x: 10_100, ..P };
        for (op, spatial) in [
            (crate::opcode_meta::OP_MOVE, false),
            (crate::opcode_meta::OP_CODE_MOVE2, true),
        ] {
            let mut e = snapped_player_walk_vm(op, P, G, 40);
            e.step();
            let mut cues = e.take_cues();
            for _ in 0..5 {
                e.tick(0.1);
                e.step();
                cues.extend(e.take_cues());
            }
            assert!(
                cues.iter().any(|cue| matches!(
                    cue,
                    EventCue::ActorMove {
                        actor: ActorLookup::LOCAL_PLAYER,
                        ..
                    }
                )),
                "the walk tells the host it began"
            );
            for _ in 0..5 {
                e.correct_player_walk(wall, true);
                e.tick(0.1);
                e.step();
            }
            let at = e.shared_player_position().expect("the walk is running");
            if spatial {
                assert!(at.x < 11_000, "the wall holds the walk, not {at:?}");
            } else {
                assert!(at.x > 13_000, "the walk keeps its own line, not {at:?}");
            }

            e.correct_player_walk(EventPosition { y: 500, ..P }, false);
            let lifted = e.shared_player_position().expect("the walk is running");
            assert_eq!((lifted.x, lifted.y), (at.x, 500));
        }
    }

    /// A master script that snaps the player to `p` and then REQSETs a child
    /// that walks the player to `g`.
    fn snapped_player_walk_vm(
        move_op: u8,
        p: crate::vm::scene::EventPosition,
        g: crate::vm::scene::EventPosition,
        speed: u32,
    ) -> EventVm {
        let ref16 = |i: u32| ((i | 0x8000) as u16).to_le_bytes();
        let mut event0 = vec![
            0x37,
            ref16(0)[0],
            ref16(0)[1],
            ref16(1)[0],
            ref16(1)[1],
            ref16(2)[0],
            ref16(2)[1],
            ref16(3)[0],
            ref16(3)[1],
        ];
        event0.push(0x27);
        event0.extend_from_slice(&reqset_operands(
            0,
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            3,
        ));
        event0.push(OP_END);
        let walk_offset = event0.len();
        let walk = vec![
            0x32,
            ref16(4)[0],
            ref16(4)[1],
            move_op,
            0x00,
            ref16(5)[0],
            ref16(5)[1],
            ref16(6)[0],
            ref16(6)[1],
            ref16(7)[0],
            ref16(7)[1],
            move_op,
            0x01,
            OP_END,
        ];
        let mut event_data = event0;
        event_data.extend_from_slice(&walk);
        let block = EventBlock {
            actor: ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            event_ids: vec![0, 0, 0, 0],
            event_offsets: vec![0, 0, 0, walk_offset as u16],
            references: vec![
                p.x as u32,
                p.z as u32,
                p.y as u32,
                p.heading as u32,
                speed,
                g.x as u32,
                g.z as u32,
                g.y as u32,
            ],
            event_data,
        };
        let mut e = EventVm::start(&block, 0, 0, vec![]).expect("event 0 entry");
        e.attach_scene(
            std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
                blocks: vec![block],
            }),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        e
    }

    /// A walk child REQSET'd after a 0x37 snap starts from the snapped
    /// position (the shared cell), not the zeroed origin its sibling owner
    /// scene carries: the first lerp step is a small move off the snap, not a
    /// jump from the world origin (research/XiEvents/Event VM Functions.md).
    #[test]
    fn a_reqset_walk_child_starts_from_the_snapped_shared_position() {
        use crate::vm::scene::SceneAction;
        const P: crate::vm::scene::EventPosition = crate::vm::scene::EventPosition {
            x: -365_250,
            y: -10_501,
            z: -184_858,
            heading: 3584,
        };
        const G: crate::vm::scene::EventPosition = crate::vm::scene::EventPosition {
            x: -356_714,
            y: -10_000,
            z: -176_372,
            heading: 0,
        };
        const SPEED: u32 = 13;
        // The 0x8000 reference flag selects the block's References table.
        let mut e = snapped_player_walk_vm(crate::opcode_meta::OP_MOVE, P, G, SPEED);
        // Master: 0x37 snap (shared cell -> P), REQSET (walk child starts at P), END.
        e.step();
        // Tick the walk child: it lerps one step off the snapped start.
        e.tick(0.1);
        let first = e
            .take_scene_actions()
            .into_iter()
            .find_map(|a| match a {
                SceneAction::PlayerPosition(p) | SceneAction::PlayerSnap(p) => Some(p),
                _ => None,
            })
            .expect("the walk publishes its position");
        let dx = (first.x - P.x).abs();
        let dz = (first.z - P.z).abs();
        assert!(
            dx < 1_000 && dz < 1_000,
            "the walk starts at the snap ({first:?}), not the origin"
        );
        for _ in 0..400 {
            e.tick(0.1);
            e.step();
        }
        let final_position = e.controlled_position().expect("the child moved the player");
        assert_eq!(
            [final_position.x, final_position.y, final_position.z],
            [G.x, G.y, G.z]
        );
        assert_eq!(e.shared_player_position(), Some(final_position));
    }

    /// 0x39 on the player: the authored facing becomes the tracked heading and
    /// the position is republished so the rendered body turns onto it.
    #[test]
    fn set_facing_on_the_player_republishes_the_heading() {
        let mut data = Vec::new();
        store_params_to_work_local(&mut data);
        data.push(0x39);
        data.extend_from_slice(&3u16.to_le_bytes());
        data.push(OP_END);
        let start = crate::vm::scene::EventPosition {
            x: -56_030,
            y: 8_000,
            z: 109_070,
            heading: 0,
        };
        let mut e = scene_player_vm(
            data,
            vec![start.x, start.z, start.y, EVENT_MOTION_BAND_4],
            start,
        );
        assert_eq!(e.step(), StepResult::Idle);
        let expected = crate::vm::scene::EventPosition {
            x: -56_030,
            y: 8_000,
            z: 109_070,
            heading: EVENT_MOTION_BAND_4,
        };
        assert_eq!(
            e.take_scene_actions(),
            [crate::vm::scene::SceneAction::PlayerSnap(expected)]
        );
        assert_eq!(e.controlled_position(), Some(expected));
    }
    #[test]
    fn message_publication_runs_timer_in_the_opening_pass() {
        for units in [0, 1, 2, 60] {
            let mut e = vm(
                vec![OP_MESSAGE, 0, 0x80, OP_WAIT, 1, 0x80, OP_END],
                vec![123, units],
            );
            e.tick(1.0 / 60.0);
            assert_eq!(e.step(), StepResult::Waiting);
            assert_eq!(e.exec_pointer(), if units == 0 { 6 } else { 3 });
            assert_eq!(e.task_wait_remaining(), units as f32 - 1.0);
            assert_eq!(
                e.take_message_publications()
                    .iter()
                    .map(|m| m.message_id)
                    .collect::<Vec<_>>(),
                [123]
            );
        }
    }

    #[test]
    fn message_publication_reaches_actor_early_exit_before_returning() {
        let mut program = vec![OP_MESSAGE, 0, 0x80, 0x56];
        program.extend_from_slice(&NPC_SERVER_ID.to_le_bytes());
        program.push(OP_END);
        let mut e = vm(program, vec![123]);
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 8);
        assert_eq!(e.take_message_publications().len(), 1);
        assert!(e.frame_displayed());
    }

    #[test]
    fn message_publication_and_pending_command_share_an_execution_pass() {
        let mut e = vm(
            vec![OP_MESSAGE, 0, 0x80, OP_SENDTAG, 0, OP_SENDTAG, 1, OP_END],
            vec![123],
        );
        e.work_zone.lock().unwrap()[1] = 42;
        assert_eq!(
            e.step(),
            StepResult::AwaitServerAck(PendingTag::SendTag { end_para: 42 })
        );
        assert_eq!(e.take_message_publications().len(), 1);
        assert_eq!(
            e.take_scene_actions(),
            [scene::SceneAction::PendingTag(PendingTag::SendTag {
                end_para: 42
            })]
        );
        assert!(matches!(e.step(), StepResult::AwaitServerAck(_)));
        assert!(e.take_message_publications().is_empty());
        assert!(e.take_scene_actions().is_empty());
    }

    #[test]
    fn message_publication_keeps_consecutive_calls_in_instruction_order() {
        let mut e = vm(
            vec![OP_MESSAGE, 0, 0x80, OP_MESSAGE, 1, 0x80, OP_MESWAIT, OP_END],
            vec![123, 456],
        );
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 6);
        assert_eq!(
            e.take_message_publications()
                .iter()
                .map(|m| m.message_id)
                .collect::<Vec<_>>(),
            [123, 456]
        );
        assert_eq!(e.step(), StepResult::Waiting);
        assert!(e.take_message_publications().is_empty());
        e.dismiss_message();
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn message_publication_survives_its_producing_task_retirement() {
        let mut e = vm(vec![OP_MESSAGE, 0, 0x80, OP_END], vec![123]);
        assert_eq!(e.step(), StepResult::Done);
        assert_eq!(e.take_message_publications().len(), 1);
        assert!(e.frame_displayed());
    }

    #[test]
    fn message_publication_preserves_shared_state_during_selected_entry_reseed() {
        let mut program = vec![OP_MESSAGE, 0, 0x80, OP_MESWAIT];
        program.resize(16, OP_END);
        program.extend([OP_MESWAIT, OP_END]);
        let mut e = vm(program, vec![123]);
        assert_eq!(e.step(), StepResult::Waiting);
        e.exec_pointer = 16;
        assert_eq!(e.step(), StepResult::Waiting);
        assert_eq!(e.exec_pointer(), 16);
        assert_eq!(e.take_message_publications().len(), 1);
        e.dismiss_message();
        assert_eq!(e.step(), StepResult::Done);
    }

    #[test]
    fn message_publication_force_cancel_discards_unsubmitted_output() {
        let mut e = vm(vec![OP_MESSAGE, 0, 0x80, OP_MESWAIT, OP_END], vec![123]);
        assert_eq!(e.step(), StepResult::Waiting);
        e.force_cancel();
        assert!(e.take_message_publications().is_empty());
        assert_eq!(e.step(), StepResult::Cancelled);
    }

    #[test]
    fn message_publication_keeps_both_actor_tasks_until_shared_dismissal() {
        let root = block(vec![OP_END], vec![]);
        let message_actor = |actor, message, result_slot| {
            let mut program = vec![OP_MESSAGE, 0, 0x80, OP_MESWAIT, OP_SET_ONE];
            program.extend(u16::to_le_bytes(result_slot));
            program.push(OP_END);
            let mut owner = block(program, vec![message]);
            owner.actor = actor;
            owner
        };
        let first = message_actor(NPC_SERVER_ID, 123, 0x1002);
        let second = message_actor(NPC_SERVER_ID + 1, 456, 0x1003);
        let mut e = vm(vec![OP_END], vec![]);
        e.attach_scene(
            std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
                blocks: vec![root, first.clone(), second.clone()],
            }),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            scene::EventPosition::default(),
        );
        e.spawn_owner(&first, 0);
        e.spawn_owner(&second, 0);
        assert_eq!(
            e.take_message_publications()
                .iter()
                .map(|m| m.message_id)
                .collect::<Vec<_>>(),
            [123, 456]
        );
        assert_eq!(e.step(), StepResult::Waiting);
        let messages = e.take_message_publications();
        assert_eq!(
            messages.iter().map(|m| m.message_id).collect::<Vec<_>>(),
            [123, 456]
        );
        assert_eq!(
            messages.iter().map(|m| m.speaker_index).collect::<Vec<_>>(),
            [
                ActorLookup(first.actor).target_index(),
                ActorLookup(second.actor).target_index()
            ]
        );
        assert_eq!(e.step(), StepResult::Waiting);
        assert!(e.take_message_publications().is_empty());
        for actor in [first.actor, second.actor] {
            assert_eq!(e.with_child_vm(actor, 0, |child| child.exec_pointer()), 3);
        }
        assert_eq!([e.work_zone(2), e.work_zone(3)], [0, 0]);
        e.dismiss_message();
        assert_eq!(e.step(), StepResult::Idle);
        assert_eq!([e.work_zone(2), e.work_zone(3)], [1, 1]);
    }

    /// On an NPC block 0x7F00 to 0x7F03 read that NPC, not the player.
    #[test]
    fn entity_position_operands_read_the_npc_blocks_own_actor() {
        use crate::vm::scene::EventPosition;
        let dat = std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
            blocks: vec![block(vec![OP_END], vec![])],
        });
        let player = EventPosition {
            x: 1,
            y: 2,
            z: 3,
            heading: 4,
        };
        let npc = EventPosition {
            x: 5,
            y: 6,
            z: 7,
            heading: 8,
        };
        let mut e = vm(vec![OP_END], vec![]);
        e.attach_scene(dat, NPC, player);
        assert_eq!(e.operand_value(0x7F00, &[]), 0, "position unknown");
        e.set_entity_positions(&std::collections::HashMap::from([(NPC, npc)]));
        let read = |base: u32| [0, 1, 2, 3, 4].map(|i| e.operand_value(base + i, &[]));
        assert_eq!(read(0x7F00), [5, 6, 7, 8, 0]);
        assert_eq!(read(0x7F80), [1, 2, 3, 4, 0]);
    }

    /// 0x7F07 reads the event entity's race. On the zone player block that
    /// entity is the local player; zone 230 event 955 builds its player 0x66
    /// talk-motion package from it.
    #[test]
    fn entity_race_operand_reads_the_player_race_on_the_zone_player_block() {
        let dat = std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
            blocks: vec![block(vec![OP_END], vec![])],
        });
        let mut e = vm(vec![OP_END], vec![]);
        e.set_player_race(3);
        assert_eq!(e.operand_value(ENTITY_RACE_OPERAND, &[]), 0, "no scene");
        e.attach_scene(
            dat.clone(),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        assert_eq!(e.operand_value(ENTITY_RACE_OPERAND, &[]), 3);
        e.attach_scene(dat, NPC, crate::vm::scene::EventPosition::default());
        assert_eq!(e.operand_value(ENTITY_RACE_OPERAND, &[]), 0, "NPC block");
    }

    /// The 0x5B/0x66 load gate reads the event entity's Type. On the zone player block that is
    /// the local player's 0, not the Type of the NPC that started the event: a standard-look
    /// NPC is Type 2, which 0x66 refuses.
    #[test]
    fn the_event_entity_on_the_zone_player_block_has_the_player_type() {
        const STANDARD_NPC_TYPE: u8 = 2;
        let dat = std::sync::Arc::new(ffxi_dat::event_dat::EventDat {
            blocks: vec![block(vec![OP_END], vec![])],
        });
        let mut e = vm(vec![OP_END], vec![]);
        e.set_actor_types(&std::collections::HashMap::from([
            (u32::from(e.speaker_index), STANDARD_NPC_TYPE),
            (NPC, STANDARD_NPC_TYPE),
        ]));
        e.attach_scene(
            dat.clone(),
            ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            crate::vm::scene::EventPosition::default(),
        );
        assert_eq!(e.actor_type(ActorLookup::EVENT_ENTITY), 0);
        e.attach_scene(dat, NPC, crate::vm::scene::EventPosition::default());
        assert_eq!(e.actor_type(ActorLookup::EVENT_ENTITY), STANDARD_NPC_TYPE);
    }
}
