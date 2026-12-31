//! FFXI client event/cutscene **bytecode VM**.
//!
//! FFXI cutscenes and NPC dialog are compiled bytecode shipped in per-zone event
//! DATs ([`ffxi_dat::event_dat`]); the server only sends a trigger (map packet
//! 0x32) and the client runs the local bytecode. This crate is the interpreter:
//! it reproduces the `XiEvent` VM (atom0s/XiEvents) as a steppable coroutine so
//! the async session can drive it, satisfying each yield (show a message, wait
//! for the player, …) against real dialog strings ([`ffxi_dat::dmsg`]).
//!
//! Opcode semantics are ported from `research/XiEvents/OpCodes/*.md` and the VM
//! function docs (a studied reference, not a build input). The implemented set
//! is the minimal dialog flow; unimplemented opcodes are skipped by their
//! documented size when safe, or stop the VM ([`StepResult::Unimplemented`])
//! when they would otherwise desync the exec pointer. The staging opcodes that
//! do not yield (fade, actor motion, camera lock, …) report through
//! [`EventCue`] instead; see [`cue`]. Mid-event server round-trips (the
//! send-tag and position-tag opcode pairs) hold execution on their case-1 poll
//! opcode until the host acks via [`EventVm::ack_server`], carrying the c2s
//! payload in [`PendingTag`].

pub mod cancel_enable;
pub mod cue;
mod dialog_text;
pub mod op_trace;
pub mod opcode_meta;
pub mod runner;
pub mod server_cancel;
pub mod vm;

#[cfg(test)]
mod test_support;

pub use cancel_enable::{CancelEnable, RELEASE_BLOCK_FLAG};
pub use cue::{
    dat_id_helper, event_motion_dat_id, is_routine_hold_key, tpc_b_for_waist, tpc_motion_packages,
    ActorLookup, EventActorFlag, EventCue, ExtSchedulerMotion, FourCc, QueryConfirm, TextRoll,
    TpcMotionPackages, EMOTE_ANIMATION_KEY, MAP_CLOSE_HOLD_KEY, MOUNT_HOLD_KEY, MUSIC_VOLUME_MAX,
    NO_ACTION_KEY, SCHEDULER_DAT_ID_BASE, SCHEDULER_DURATION_FROM_DAT, SCHEDULER_FADE_DAT_ID,
    SCHEDULER_TAG_FADE_IN, SCHEDULER_TAG_FADE_OUT, SOUND_GAIN_UNITY_PERMILLE, SOUND_TYPE_EFFECT,
    SOUND_TYPE_MASTER, SOUND_TYPE_SPECIAL_CHAT, SOUND_TYPE_SYSTEM, SOUND_TYPE_ZONE,
    STATUS_EVENT_CHOCOBO, STATUS_EVENT_IDLE, STATUS_EVENT_MOUNT, TEXT_ROLL_HOLD_KEY,
    TPC_PACKAGE_OUT_OF_RANGE, TURN_HOLD_KEY,
};
pub use dialog_text::{
    clean_display, clean_log_line, color_mark, message_sounds, name_slot, resolve_gender_brackets,
    resolve_slot_choice_brackets, split_color_runs, text_color_code, ColorRun, NAME_SLOT_PARAMS,
};
pub use ffxi_vocab::casting_time_readout::CastingTimeReadout;
pub use ffxi_vocab::chocobo_race_data::ChocoboRaceData;
pub use ffxi_vocab::music_readout::{MusicReadout, MusicState};
pub use runner::{DialogFrame, DialogRunner, DialogStep, FrameSegment, EVENT_CANCELLED_END_PARA};
pub use server_cancel::{EventControl, SERVER_CANCEL_CASE};
pub use vm::{ModelRequest, ModelResidency};

pub use vm::{
    heading_wire_byte, AreaPicker, ChocobetKind, ChocobetWindow, DeliveryClockTicks,
    DeliveryReadiness, EventChoice, EventMessage, EventTextInput, EventTextInputKind, EventVm,
    EventWork, ItemRow, ItemRowData, ListSelection, MapMarkerRef, MessagePosition, MotionResidency,
    NameSlot, Park, PendingTag, RankingEntry, RankingReply, RankingRequest, RankingView,
    RecipeReply, RecipeRequest, StepResult, WorldPassReply, WorldPassRequest, NAME_SLOTS,
    OPCODE_BUDGET_PER_STEP,
};
