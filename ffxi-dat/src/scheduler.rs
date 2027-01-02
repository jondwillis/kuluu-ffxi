use crate::{DatError, DatRoot, Result};

mod body_stage;
mod clock_gate;
mod target_point;
mod weapon_trace;

pub use body_stage::{routine_body_size, BodyStage, StageFloat};
pub use clock_gate::{
    ClockGateCheck, ClockGatedRoutine, ClockWindow, CLOCK_TICKS_PER_DAY,
    CLOCK_TICKS_PER_VANA_SECOND,
};
use clock_gate::{CLOCK_GATE_OPCODE, CLOCK_GATE_PAYLOAD_LEN};
pub use target_point::TargetPoint;
use target_point::{TARGET_POINT_HOLD_OPCODE, TARGET_POINT_HOLD_PAYLOAD_LEN};
pub use weapon_trace::{TraceFade, WeaponTraceStage};
use weapon_trace::{WEAPON_TRACE_OPCODE, WEAPON_TRACE_PAYLOAD_LEN};

// The effect list of a routine whose control-flow section (section 1) is empty. Kept as the
// fallback for chunks whose section table reads implausibly — see `effect_section_start`.
pub const SCHEDULER_HEADER_LEN: usize = 64;

// research/xim EffectRoutineParser.kt read — after four zero dwords the routine header holds
// three u32 section offsets (section 1 = control-flow setup, 2 = the effect list, 3 = trailer),
// each measured from the CHUNK header, which begins `CHUNK_HEADER_LEN` before `body`.
const SECTION_TABLE_OFFSET: usize = 0x10;
const SECTION2_SLOT: usize = SECTION_TABLE_OFFSET + 4;
const CHUNK_HEADER_LEN: usize = 0x10;
// Three section offsets plus `totalDelay` (EffectRoutineParser.kt read sec1Offset).
const SECTION_TABLE_LEN: usize = 0x10;

// research/xim EffectRoutineParser.kt — `numInputs = (unkCombo and 0x1F) - 1`, counted from
// the dword that carries the opcode, so the stage spans `unkCombo & 0x1F` dwords in total.
const STAGE_LENGTH_MASK: u16 = 0x1F;

// research/xim EffectRoutineParser.kt parseSection,96-98 / :275-285.
const END_ROUTINE_OPCODE: u8 = 0x00;

// FFXiMain.dll retail-2026-09 RVA 0x5B5DA gates playback through the control-actor predicate.
pub const PLAYER_ONLY_SOUND_OPCODE: u8 = 0x4A;

/// Stage 0xB3 of the Dream Bell's `em0N` emote routines: 8 words laid out as the 32-byte sound
/// emitter, naming a `be0N` Sep (kuluu-next-i828). The reference plays it
/// only while the bell-sound switch is on.
pub const BELL_SOUND_OPCODE: u8 = 0xB3;

// FFXiMain.dll 30261102_0 handler 0x1005BF72: composes the zone footstep entry for terrain
// nibble `a` with the actor's feet material and size, and plays it at the actor. The race
// skeleton's `dead` routine carries it.
pub const FOOTSTEP_SOUND_OPCODE: u8 = 0x78;
const RANDOM_BLOCK_OPEN: u8 = 0x3D;
const RANDOM_BLOCK_CLOSE: u8 = 0x3E;
// FFXiMain.dll 30261102_0 handler 0x1005D7D9 serves 0x3D and this byte. It opens a random
// block gated on bit u32 [stage+8] of both the account and install expansion masks.
pub const RANDOM_BLOCK_GATED_OPEN: u8 = 0xAF;

// research/xim EffectRoutineParser.kt parseSection2 — 0x64/0x67 ControlFlowBranch, 0x69/0x6A
// ControlFlowBlock, 0x6B ControlFlowCondition.
pub const CONTROL_FLOW_BRANCH_TRUE: u8 = 0x64;
pub const CONTROL_FLOW_BRANCH_FALSE: u8 = 0x67;
pub const CONTROL_FLOW_BLOCK_OPEN: u8 = 0x69;
pub const CONTROL_FLOW_BLOCK_CLOSE: u8 = 0x6A;
pub const CONTROL_FLOW_CONDITION: u8 = 0x6B;
// FFXiMain.dll 30261102_0 handler VA 0x1005AA0F: an argument-less stage of a model's `atk0`
// routine; see `StageKind::BearingSwing`.
const BEARING_SWING_OPCODE: u8 = 0x5D;
const ANIMATION_LOCK_OPCODE: u8 = 0x07;
const ANIMATION_LOCK_MAGIC_OPCODE: u8 = 0x59;
// FFXiMain.dll 30261102_0: the 0x08 case (VA 0x1005A2CD) builds the 0x07 lock task on the routine's target.
const TARGET_ANIMATION_LOCK_OPCODE: u8 = 0x08;
// research/xim EffectRoutineParser.kt parseSection2 — the argument-less stages: StartRoutineMarker,
// the frozen position proxies (0x15, 0x16) and their ends (0x17, 0x18), MovementLockEffect, FacingLockEffect, and
// the 0x31/0x32 pair (xim's ToggleBroadcastEffect; see `StageKind::TargetLoopLabel` for the observed meaning).
const START_ROUTINE_MARKER_OPCODE: u8 = 0x01;
// The position proxy stages replace the routine's caster or target with a copy of that actor
// (docs/scheduler-position-proxy-stages-implement-d433-w189-20261226.json).
const CASTER_FROZEN_PROXY_OPCODE: u8 = 0x15;
const TARGET_FROZEN_PROXY_OPCODE: u8 = 0x16;
const CASTER_PROXY_END_OPCODE: u8 = 0x17;
const TARGET_PROXY_END_OPCODE: u8 = 0x18;
const MOVEMENT_LOCK_OPCODE: u8 = 0x2E;
pub const FACING_LOCK_OPCODE: u8 = 0x2F;
pub const TARGET_LOOP_LABEL_OPCODE: u8 = 0x31;
pub const TARGET_LOOP_NEXT_OPCODE: u8 = 0x32;
const FLINCH_CASTER_OPCODE: u8 = 0x21;
const FLINCH_TARGET_OPCODE: u8 = 0x25;
// FFXiMain.dll retail-2026-09 jump-table cells RVA 0x5DD7C and 0x5DD80 send these bytes to handlers RVA 0x5A778 and
// 0x5A7FB. Both play one guard or parry pose. The first plays it on the routine's actor and the second on its target.
const DEFEND_POSE_CASTER_OPCODE: u8 = 0x5A;
const DEFEND_POSE_TARGET_OPCODE: u8 = 0x5B;
const TRANSITION_TO_IDLE_OPCODE: u8 = 0x28;
const ACTOR_FADE_CASTER_OPCODE: u8 = 0x29;
const ACTOR_FADE_TARGET_OPCODE: u8 = 0x2A;
// FFXiMain.dll 30261102_0 handlers 0x1005B2EE and 0x1005B34C: the two fades above, with the colour
// task's finish-on-end argument set (docs/charts/effects-routine-colour-stage.md).
const ACTOR_FADE_FINISH_CASTER_OPCODE: u8 = 0xA0;
const ACTOR_FADE_FINISH_TARGET_OPCODE: u8 = 0xA1;
// The colour lock and the neutral resets (docs/charts/effects-routine-colour-stage.md).
const ACTOR_COLOUR_LOCK_OPCODE: u8 = 0x88;
const ACTOR_COLOUR_RESET_CASTER_OPCODE: u8 = 0xB1;
const ACTOR_COLOUR_RESET_TARGET_OPCODE: u8 = 0xB2;
const KNOCKBACK_OPCODE: u8 = 0x5E;
const KNOCKBACK_ALT_OPCODE: u8 = 0xBF;
const STOP_ROUTINE_OPCODE: u8 = 0x5F;
// FFXiMain.dll 30261102_0 handler VA 0x100596CA serves 0x57 and this byte. 0x57 starts the named
// routine; this byte stops its running instance on the same actor pair
// (docs/reference-citation-formats-scheduler-contracts.json, `links`).
const STOP_LINKED_ROUTINE_OPCODE: u8 = 0x85;
// FFXiMain.dll 30261102_0 (sha256 d809ebe3...) handler VA 0x1005946D
// (docs/door-type-lamp-light-routines-static-research-20261205.md, rule 4).
const START_LOOPING_ROUTINE_OPCODE: u8 = 0x73;
// FFXiMain.dll 30261102_0 (sha256 d809ebe3...) jump-table entry `0x10 - 2` at VA 0x1005DC54 points to
// VA 0x10058C72. That handler reads only the signed duration word `[record+6]`, scaled by the
// routine's speed ratio, so the stage is complete at two dwords.
pub const SHOT_DISSOLVE_OPCODE: u8 = 0x10;
// FFXiMain.dll 30261102_0 handler VA 0x10058D94 (jump-table cell for `0x0E - 2` at 0x1005DC1C).
// The handler reads the four colour bytes at +8 and the f32 zoom at +12. All 8553 shipped stages
// are five dwords; the record contract names no field in the fifth
// (docs/effect-stage-0x0e-research-implement-9e1d-r18-20261215.json `stage_record_contract`).
pub const AFTERIMAGE_OPCODE: u8 = 0x0E;
const AFTERIMAGE_ZOOM_OFFSET: usize = 12;
const AFTERIMAGE_PAYLOAD_LEN: usize = AFTERIMAGE_ZOOM_OFFSET + 4;
// FFXiMain.dll retail-2026-09 dispatches stages as `case = byte - 2` (`lea edx,[eax-2]` at RVA
// 0x57FC9, jump table RVA 0x5DC1C); this byte's handler allocates its task at `0x80` bytes (RVA
// 0x5B15B) and builds it at RVA 0x5F450. The operand comes from the shared stage reader at RVA
// 0x5E590: signed word `[record+6]`, scaled by the routine context's timing scale.
const LOCK_LOOK_AT_OPCODE: u8 = 0x89;
// Both bytes build the same task class and read the same record layout; they differ only in which
// resolver gates construction. Stage 0xA9 (case 167, handler RVA 0x5B392) calls the gate at RVA
// 0x10062770 and jumps onto the shared argument tail from RVA 0x5B3DD; stage 0xAA (case 168,
// handler RVA 0x5B3DF) calls the gate at RVA 0x100627D0. Each allocates 0xA0 bytes (`push 0xa0`:
// RVA 0x5B3A1 / RVA 0x5B3EE) for `CMoActorRotationDriveTask`, whose constructor is at
// FFXiMain.dll retail-2026-09 RVA 0x5FA20. Only stage 0xA9 occurs in the shipped DATs.
pub const ACTOR_ROTATION_OPCODE: u8 = 0xA9;
const ACTOR_ROTATION_ALT_OPCODE: u8 = 0xAA;
// The constructor reads three degree floats at record +8/+0xC/+0x10 (each multiplied by pi/180 at
// FFXiMain.dll retail-2026-09 RVA 0x5FA95 / RVA 0x5FABB / RVA 0x5FACB) and one byte at record
// +0x14, after the shared delay/duration word pair - a six-dword stage with no DatId.
const ACTOR_ROTATION_PAYLOAD_LEN: usize = 24;
const ACTOR_ROTATION_ANGLES_OFFSET: usize = ID_OFFSET;
const ACTOR_ROTATION_MODE_OFFSET: usize = ID_OFFSET + 12;
// FFXiMain.dll retail-2026-09 dispatch case 96 (jump-table cell RVA 0x5DD9C, handler RVA 0x5AF2C):
// the stage queues a bounded yaw turn of its actor toward the routine's target. Both objects come
// from the routine context - the turning actor through RVA 0x10062770 and the object to face through
// RVA 0x100627D0 - and if either fails to resolve, nothing is stored at all (both branches go to RVA
// 0x5AC96). Positions come from vtable slot byte `0x1BC` and the heading being corrected from slot
// byte `0x1C0`. The authored float after delay/duration becomes radians with the same factor
// ActorRotation uses (multiplied at RVA 0x5B019 reading `.rdata 0x32A9F4`) and is stored on the actor,
// sign-matched to the geometric difference, as the turn's per-frame step. Its duration word is read by
// the shared stage reader (RVA 0x1005E590) but - unlike every lock task - never rounded down first, so
// the fetch keeps its fraction; it feeds the companion task at RVA 0x60F80, which releases its bump of
// the actor's turn-enable counter when that countdown runs out (destructor RVA 0x60F40).
pub const TURN_TOWARD_OPCODE: u8 = 0x62;
// The step is the only payload word: a three-dword stage, so the slot other kinds read as DatId holds
// it (`FFXiMain.dll retail-2026-09`: the load at RVA 0x5B016 sits on the record's +8 offset, which the
// shared delay/duration pair occupies two dwords earlier).
const TURN_TOWARD_PAYLOAD_LEN: usize = STAGE_WITH_ID_LEN;
const TURN_TOWARD_STEP_OFFSET: usize = ID_OFFSET;
// research/xim EffectRoutineParser.kt parseSection2 0x75 SetModelVisibilityRoutine: the payload
// after delay/duration is hidden (u32 == 1), slot (u16), ifEngaged (u16 == 1) - a 4-dword
// stage, no DatId.
const SET_MODEL_VISIBILITY_OPCODE: u8 = 0x75;
const SET_MODEL_VISIBILITY_PAYLOAD_LEN: usize = 16;
// Handler 0x1005BEF4 (pin 4cb22de): the stage reads a u32 at +8 and an s16 slot at +0xC and
// sets a hide flag on every mesh of that slot; it carries no engaged gate and no duration.
const SET_MODEL_SLOT_HIDE_OPCODE: u8 = 0xA3;
const CASTER_FOLLOWING_PROXY_OPCODE: u8 = 0x22;
const TARGET_FOLLOWING_PROXY_OPCODE: u8 = 0x23;
const CASTER_FIXED_HEIGHT_PROXY_OPCODE: u8 = 0x9C;
const TARGET_FIXED_HEIGHT_PROXY_OPCODE: u8 = 0x9D;
// research/xim EffectRoutineParser.kt parseSection2 0x1E ParticleDampenRoutine: genRef
// (DatId) + zero32 after delay/duration - a 4-dword stage.
pub const PARTICLE_DAMPEN_OPCODE: u8 = 0x1E;
// research/xim EffectRoutineParser.kt parseSection2 0x19 SpellEffect: the u32 after
// delay/duration is the spell animation index, not a DatId - the handler resolves the
// spell file-table offset plus the index to the effect DAT and runs its `main` routine
// on the actor (EffectRoutineInstance.kt handleSpellEffect).
const SPELL_EFFECT_OPCODE: u8 = 0x19;
const ELEVATOR_TRAVEL_OPCODE: u8 = 0x1D;
pub const WEATHER_TABLE_OPCODE: u8 = 0xAE;
const WEATHER_TABLE_BLEND_OFFSET: usize = 12;
const WEATHER_TABLE_WORDS: usize = 4;
const WEATHER_TABLE_SUFFIXED: u32 = 1;
// The three stages that move one hand's weapon-hold override, the byte pair at actor +0x83E (main) / +0x83F (sub) the
// PC actor class writes through vtable slot byte `0x324` (FFXiMain.dll retail-2026-09 RVA 0xA4A70) and reads through
// slot byte `0x328` (RVA 0xA4A60). Each takes the hand from the dword after delay/duration and sends 2 and up to the main
// hand (`cmp 2 / jl / xor`: RVA 0x5C6AC..0x5C6B4, RVA 0x5C6E5..0x5C6ED, RVA 0x61E48..0x61E4D). 0x9B (case 0x99, handler
// RVA 0x5C647) builds a 0x7C-byte task whose constructor (RVA 0x61E00) raises the override and whose destructor (RVA
// 0x61DB0) drops it, so the hand holds for the stage's duration; 0xA7 (case 0xA5, RVA 0x5C697) raises it and 0xA8 (case
// 0xA6, RVA 0x5C6D0) drops it, each at once.
// The stage that holds its actor's eye blink for its duration. Every shipped record is two dwords
// (header, delay and duration).
const BLINK_HOLD_OPCODE: u8 = 0xB5;
const WEAPON_HOLD_FOR_OPCODE: u8 = 0x9B;
const WEAPON_HOLD_OPCODE: u8 = 0xA7;
const WEAPON_RELEASE_OPCODE: u8 = 0xA8;
// FFXiMain.dll retail-2026-09 case 0x82, handler RVA 0x5AA93: start one hand's draw or sheathe routine. The record's
// signed word at +8 picks draw (0) or sheathe (1) and the word at +0xA the hand (0 main, 1 sub); `draw | hand * 2`
// indexes `in10` / `ot10` / `in20` / `ot20` (built at RVA 0x5AA96..0x5AAB0, indexed at RVA 0x5AAE3..0x5AAED), so only
// 0 and 1 name an entry. The id's last byte takes that hand's Info byte 0x04 as a digit (main +0x87C through RVA
// 0x5E2B0, sub +0x87F through RVA 0x5E2C0, a negative byte reading as 0 at RVA 0x5AB08..0x5AB0C); it is looked up as a
// routine on the actor (RVA 0x5AB26) and run as a child (RVA 0x5AB5E).
const HAND_ROUTINE_OPCODE: u8 = 0x84;
const HAND_ROUTINE_SHEATHE_OFFSET: usize = ID_OFFSET;
const HAND_ROUTINE_HAND_OFFSET: usize = ID_OFFSET + 2;
// FFXiMain.dll retail-2026-09 case 0x1D (jump-table cell RVA 0x5DC90, handler RVA 0x5A31A): keep the routine's actor
// busy for the stage's duration. The handler builds a 0x78-byte task (constructor RVA 0x601F0) that raises the actor's
// busy count, the word at entity +0x11C, as it is built (through RVA 0x83300, `inc` at RVA 0xA4140), counts the
// duration down on the routine clock (RVA 0x602A0) and drops the count in its destructor (RVA 0x602D0, through RVA
// 0x83310). The engage machine does not step while that count is up (RVA 0x8B49B..0x8B4C1 reads it through RVA
// 0x83320). The handler reads nothing past delay/duration; Hume M's draw and sheathe routines (ROM/32/13 `in 0`,
// `in 1`, `out0`, `out1`) carry the stage as three dwords, the third zero.
const BUSY_FOR_OPCODE: u8 = 0x1F;
// FFXiMain.dll 30261102_0 jump-table cell for 0x20 (table VA 0x1005DC1C, handler VA 0x1005A367): the 0x1F task
// (constructor VA 0x100601F0) built on the routine's target (VA 0x100627D0) instead of its actor. It raises the
// target's busy count for the stage's duration.
const TARGET_BUSY_FOR_OPCODE: u8 = 0x20;
// FFXiMain.dll 30261102_0 handler VA 0x1005A3B4: one 0x1F task on each target of the action, or the 0x20 stage when
// the routine has no action (docs/effect-scheduler-opcodes-20-b2-56-20261221.json).
const EVERY_TARGET_BUSY_FOR_OPCODE: u8 = 0x56;
// Its dword is 1 in 521 event motion routines and 0 in 9, of 30261102_0. All ten one-shot gestures
// of zone 261 event 36 whose routine carries a 1 hold their last frame; the ones without return to
// idle (docs/event36-input-schedule-and-end-hold-implement-084c-w205-20261224.json).
pub const MOTION_END_HOLD_OPCODE: u8 = 0xBA;
// Its dword is 1 in `tou0` of motion DAT 3437 and `cmon` of 3430, and 0 in `cmof` of 3430. Between
// the two values the camera of zone 261 event 36 follows the routine's actor
// (docs/event36-walk-gait-and-408s-camera-implement-084c-w218-20261224.json).
pub const ACTOR_CAMERA_OPCODE: u8 = 0xB9;
// FFXiMain.dll 30261102_0 jump-table cell for 0x80 (table VA 0x1005DC1C, handler VA 0x1005BAA0): start the action's
// additional-effect effect when the action's first result carries a non-zero add-effect kind. No installed DAT
// authors this byte. The client writes it over the first stage of the global `proc` routine at startup
// (VA 0x1006B31B..0x1006B345), so every routine that links `proc` reaches it. See
// [`arm_additional_effect_routine`].
pub const ADDITIONAL_EFFECT_OPCODE: u8 = 0x80;
/// The global routine whose first stage the client turns into [`ADDITIONAL_EFFECT_OPCODE`]. ROM/0/0.DAT
/// ships it as one 0x01 stage; weapon-skill and spell `main` routines link it after their hit.
pub const ADDITIONAL_EFFECT_ROUTINE: [u8; 4] = *b"proc";
// FFXiMain.dll 4cb22de1 recomp (unpacked sha256 5c6c462b...) handlers VA 0x1005C22B + 0x30 * n, recorded in
// docs/scheduler-look-opcodes-20261212.json: 0x8D sets the routine actor's look race and 0x8E..0x96 set look slots
// 0 face .. 8 ranged, each from the +8 dword. NPC models with no skeleton of their own build a PC look this way in
// their `init` routine. 0x97 sits in the same handler run and does nothing.
const LOOK_RACE_OPCODE: u8 = 0x8D;
const LOOK_FIRST_SLOT_OPCODE: u8 = 0x8E;
const LOOK_LAST_SLOT_OPCODE: u8 = 0x96;
// FFXiMain.dll 4cb22de1 recomp: case 0x98 (jump table 0x1005DC1C, handler 0x1005C43B) reaches the same slot-0 setter as
// 0x8E through the actor's vtable. A monster's slot 0 is its model id, so the stage turns the actor into that model.
const MODEL_REDIRECT_OPCODE: u8 = 0x98;
/// The face, head, body, hands, legs, feet, main, sub and ranged look slots, in opcode order.
pub const LOOK_SLOT_COUNT: usize = (LOOK_LAST_SLOT_OPCODE - LOOK_FIRST_SLOT_OPCODE + 1) as usize;
// The slot setter keeps a bare 12-bit model id; the slot comes from the opcode, not from a high nibble.
const LOOK_MODEL_ID_MASK: u32 = 0x0FFF;
// Same recomp, handler VA 0x1005CAEF: set (nonzero +8 dword) or clear (zero) a per-actor flag that model creation
// sets. Only the 0x05 Motion handler reads it, for the wildcard ids `ded?` and `cor?`; see
// `StageKind::DeathMotionScope`.
const DEATH_MOTION_SCOPE_OPCODE: u8 = 0xBE;
// FFXiMain.dll 4cb22de1 recomp: case 0x9F (jump table 0x1005DC1C index 0x9D, handler 0x1005C739) stores the +8 byte as
// the actor's nameplate reference id; see `StageKind::PlateReference`.
const PLATE_REFERENCE_OPCODE: u8 = 0x9F;
// FFXiMain.dll 30261102_0: stage jump table 0x1005DC1C sends 0x6F and 0x70 to one handler,
// 0x10059DA7. See `StageKind::PointLightThetaRamp`.
const POINT_LIGHT_THETA_RAMP_OPCODE: u8 = 0x6F;
const POINT_LIGHT_RANGE_RAMP_OPCODE: u8 = 0x70;
const LIGHT_RAMP_MULTIPLIER_OFFSET: usize = 16;
const LIGHT_RAMP_PAYLOAD_LEN: usize = LIGHT_RAMP_MULTIPLIER_OFFSET + 4;
// The body overlay stages of the routine's actor. In the FFXiMain.dll retail-2026-09 jump table
// (RVA 0x5DC1C, case = byte - 2), 0x42 and 0x43 share handler RVA 0x5BB38, 0x46 goes to RVA
// 0x5B22B and 0x54 to RVA 0x5BC28. See `StageKind::OverlayTexture`.
pub const OVERLAY_U_OPCODE: u8 = 0x42;
pub const OVERLAY_V_OPCODE: u8 = 0x43;
pub const OVERLAY_COLOUR_OPCODE: u8 = 0x46;
pub const OVERLAY_TEXTURE_OPCODE: u8 = 0x54;
// FFXiMain.dll 4cb22de1 recomp: 0x40 goes to handler VA 0x1005BC51, which joins the 0x54 handler with the fixed
// dword 0x48 and the same routine-actor lookup. The Shinryu death cast (ROM/258/122.DAT `cst0`) uses it.
pub const OVERLAY_TEXTURE_DEFAULT_OPCODE: u8 = 0x40;
// The same overlay stages on the routine's target. FFXiMain.dll 30261102_0 jump-table cells (table VA
// 0x1005DC1C): 0x41 VA 0x1005BC43, 0x44 and 0x45 VA 0x1005BB84, 0x47 VA 0x1005B2A4, 0x55 VA 0x1005BBFF.
// See docs/target-side-overlay-stages-implement-084c-w74-20261224.json.
pub const TARGET_OVERLAY_TEXTURE_DEFAULT_OPCODE: u8 = 0x41;
pub const TARGET_OVERLAY_U_OPCODE: u8 = 0x44;
pub const TARGET_OVERLAY_V_OPCODE: u8 = 0x45;
pub const TARGET_OVERLAY_COLOUR_OPCODE: u8 = 0x47;
pub const TARGET_OVERLAY_TEXTURE_OPCODE: u8 = 0x55;

// research/xim EffectRoutineParser.kt — parseSection2 reads delay(+4) and duration(+6)
// for EVERY opcode before dispatching, so the shortest stage the encoding admits is 8 bytes.
// Opcodes that take an id argument (+8) are 12 bytes or longer.
const STAGE_HEADER_LEN: usize = 8;
const STAGE_WITH_ID_LEN: usize = 12;
const DELAY_OFFSET: usize = 4;
const DURATION_OFFSET: usize = 6;
const ID_OFFSET: usize = 8;

// research/xim EffectRoutineParser.kt parseSection2: after id(+8), a zero32(+12) and two floats
// (+16,+20), the 0x05 motion payload carries transitionIn(+24), a zero u16(+26),
// transitionOut(+28), loop byte(+30) and the clip range mode nibble(+31).
const MOTION_PAYLOAD_LEN: usize = 32;
const MOTION_TRANSITION_IN_OFFSET: usize = 24;
const MOTION_TRANSITION_OUT_OFFSET: usize = 28;
const MOTION_LOOP_OFFSET: usize = 30;
const MOTION_CLIP_RANGE_OFFSET: usize = 31;
const MOTION_LOOP_MASK: u8 = 0x7F;

/// Stage 0x3F names two generators of the routine's own directory: the live one to replace at
/// +8 and its replacement at +16, each followed by a zero dword the original uses as a lookup
/// cache. The shipped form is seven dwords; a stage too short to reach the second name stays
/// [`StageKind::Unknown`]
/// (docs/waypoint-activation-scheduler-observations-20261129.json `dat_contracts.stage_0x3F`).
pub const GENERATOR_HAND_OFF_OPCODE: u8 = 0x3F;
const GENERATOR_HAND_OFF_TO_OFFSET: usize = 16;
const GENERATOR_HAND_OFF_PAYLOAD_LEN: usize = GENERATOR_HAND_OFF_TO_OFFSET + 4;

// research/xim EffectRoutineParser.kt parseSection2, opcodes 0x0C/0x0D: a Vector3f then a u32
// index, read straight after duration. Verified against the shipped DATs rather than trusted:
// every one of the 18829 0x0C/0x0D stages across the 85962 resolvable files is exactly six
// dwords long, none carries a byte past +24, and the +20 dword is only ever 0..=3.
const MODEL_TRANSFORM_PAYLOAD_LEN: usize = 24;
const MODEL_TRANSFORM_VECTOR_OFFSET: usize = 8;
const MODEL_TRANSFORM_SUBCHUNK_OFFSET: usize = 20;

// The flinch payload after delay/duration is f32, f32, u32, f32, f32 animationDuration, u32, u32 - a 9-dword
// stage, matching the shipped DATs: Rarab's `damg` carries 10.0 here and its stage is exactly nine dwords.
// Unverified: that the duration drives the flinch transition times (animationDuration/2 each side); the
// identified binary's consumer of it was not traced (docs/reference-citation-formats-scheduler-contracts.json).
const FLINCH_LOOP_OFFSET: usize = 16;
const FLINCH_STRENGTH_OFFSET: usize = 8;
const FLINCH_BLEND_IN_OFFSET: usize = 20;
const DEFEND_LOOP_OFFSET: usize = 12;
const FLINCH_ANIMATION_DURATION_OFFSET: usize = 24;
const FLINCH_SIDE_OFFSET: usize = 28;
const FLINCH_PAYLOAD_LEN: usize = FLINCH_SIDE_OFFSET + 4;

// The defend-pose handlers (RVA 0x5A778 and 0x5A7FB) test the word at +14: zero plays the guard pose (RVA
// 0xCDE70), nonzero the parry pose (RVA 0xCDF00). They pass the dword at +20 to the pose player where the flinch
// passes its animationDuration. The guard routines of the shipped PC battle DATs carry 16.0 there.
const DEFEND_POSE_PARRY_OFFSET: usize = 14;
const DEFEND_POSE_BLEND_IN_OFFSET: usize = 16;
const DEFEND_POSE_ANIMATION_DURATION_OFFSET: usize = 20;
const DEFEND_POSE_PAYLOAD_LEN: usize = DEFEND_POSE_ANIMATION_DURATION_OFFSET + 4;

// research/xim EffectRoutineParser.kt parseSoundEffectEmitter — after id(+8) come a zero32(+12),
// an unused u32(+16), far f32(+20), near f32(+24) and an unused f32(+28): the emitter's own
// AudioRangeSetup. A stage shorter than this ships no authored range; Calc3D substitutes its
// class defaults for a 0.0 (CYySepRes.cpp CYySepRes::Calc3D).
const SOUND_FAR_OFFSET: usize = ID_OFFSET + 12;
const SOUND_NEAR_OFFSET: usize = ID_OFFSET + 16;
const SOUND_EMITTER_PAYLOAD_LEN: usize = SOUND_NEAR_OFFSET + 4;

// The fields of a 0x5E / 0xBF payload
// (docs/knockback-event-door-trigger-map-static-research-20261202.md, dwfc.7.7).
const KNOCKBACK_MODE_OFFSET: usize = ID_OFFSET;
const KNOCKBACK_VELOCITY_OFFSET: usize = ID_OFFSET + 4;
const KNOCKBACK_DAMPER_OFFSET: usize = ID_OFFSET + 8;
const KNOCKBACK_TIMER_OFFSET: usize = ID_OFFSET + 12;
const KNOCKBACK_PAYLOAD_END: usize = KNOCKBACK_TIMER_OFFSET + 4;

const CONTROL_FLOW_OPERAND_OFFSET: usize = ID_OFFSET + 4;
const CONTROL_FLOW_OPERAND_PAYLOAD_LEN: usize = CONTROL_FLOW_OPERAND_OFFSET + 4;

// A stage addresses a slot of the group `mzb::underscore_at_groups` builds, so the bound is
// that builder's rather than a second reading of the same array.
pub const MODEL_TRANSFORM_SUBCHUNK_SLOTS: u32 =
    crate::mzb::UNDERSCORE_AT_GROUP_MAX_SUBCHUNKS as u32;

pub const NO_STAGE_ID: [u8; 4] = [0; 4];

/// The MODULATE2X argument that leaves the scene untinted. research/XIClient
/// `GameManager::RenderSomething` composites the persistent screen colour with
/// `D3DTOP_MODULATE2X`, whose identity is 0x80 — which is why the authored
/// fade-in destination is 128,128,128 rather than 255,255,255.
pub const SCREEN_COLOR_UNIT: u8 = 0x80;

/// The untinted actor colour an ActorFade stage returns to: the modulate-2x
/// identity in every channel (the worm's `init` fades back to it).
pub const ACTOR_FADE_NEUTRAL: [u8; 4] = [SCREEN_COLOR_UNIT; 4];

/// A [`StageKind::ScreenColorDrive`] destination, in the DAT's own byte scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenColor {
    pub rgba: [u8; 4],
}

/// A [`StageKind::AfterimageDrive`] target: the colour, strength and zoom of the afterimage
/// pass.
///
/// The reference copies the four colour bytes into a D3DCOLOR without a swap, so byte +8 is
/// drawn as blue and byte +10 as red. [`ScreenColor`] reads +8 as red, which is why this stage
/// has its own type.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Afterimage {
    /// Bytes +8..+11 in stage order: blue, green, red, then the strength A. Each colour
    /// channel scales the previous frame by `byte / 128`; A 0 turns the pass off.
    pub bgra: [u8; 4],
    /// The history texture is sampled in the UV window `[1 - zoom, zoom]`. 1.0 is no zoom.
    pub zoom: f32,
}

impl Afterimage {
    /// The state with no afterimage: neutral colour, strength 0, no zoom.
    pub const NONE: Self = Self {
        bgra: [SCREEN_COLOR_UNIT, SCREEN_COLOR_UNIT, SCREEN_COLOR_UNIT, 0],
        zoom: 1.0,
    };

    pub fn strength(self) -> u8 {
        self.bgra[3]
    }

    /// Reads the target of an afterimage stage from its record, which [`StageKind::from_stage`]
    /// admits only when it holds the zoom.
    fn of_stage(kind: StageKind, record: &[u8]) -> Option<Self> {
        if kind != StageKind::AfterimageDrive {
            return None;
        }
        let dword = |off: usize| {
            [
                record[off],
                record[off + 1],
                record[off + 2],
                record[off + 3],
            ]
        };
        Some(Self {
            bgra: dword(ID_OFFSET),
            zoom: f32::from_le_bytes(dword(AFTERIMAGE_ZOOM_OFFSET)),
        })
    }
}

impl ScreenColor {
    /// The destination as a multiplier of the untinted scene: 1.0 leaves it
    /// alone, 0.0 drives the channel to black.
    pub fn tint(self) -> [f32; 4] {
        self.rgba
            .map(|c| f32::from(c) / f32::from(SCREEN_COLOR_UNIT))
    }

    /// A [`StageKind::ScreenColorAdd`] destination as the RGB added to the scene,
    /// 0.0 to 1.0 per unit of colour: each channel times alpha over
    /// [`SCREEN_COLOR_UNIT`]. Values above 1.0 are kept; the screen clamps the sum.
    pub fn added(self) -> [f32; 3] {
        let [r, g, b, a] = self.rgba.map(f32::from);
        let scale = a / f32::from(SCREEN_COLOR_UNIT) / f32::from(u8::MAX);
        [r * scale, g * scale, b * scale]
    }
}

fn effect_section_start(body: &[u8]) -> usize {
    section_start(body, SECTION2_SLOT).unwrap_or(SCHEDULER_HEADER_LEN)
}

/// The body offset of the section whose chunk-relative offset sits at `slot`, or `None` when
/// the slot reads implausibly.
fn section_start(body: &[u8], slot: usize) -> Option<usize> {
    let raw = body
        .get(slot..slot + 4)
        .and_then(|b| b.try_into().ok())
        .map(u32::from_le_bytes)? as usize;
    let start = raw.saturating_sub(CHUNK_HEADER_LEN);
    // A section can never begin inside the header that describes it, and a truncated
    // chunk must not send the cursor past the end of the body.
    let first_body_offset = SECTION_TABLE_OFFSET + SECTION_TABLE_LEN;
    (raw >= CHUNK_HEADER_LEN + first_body_offset && start < body.len()).then_some(start)
}

/// The opcodes of the section that starts at body offset `start`, up to its end stage. A
/// stage whose length is zero or runs past the body ends the walk.
fn section_opcodes(body: &[u8], start: usize) -> impl Iterator<Item = u8> + '_ {
    let mut cursor = Some(start);
    std::iter::from_fn(move || {
        let at = cursor?;
        let header = body.get(at..at + 4)?;
        let length_words =
            (u16::from_le_bytes([header[1], header[2]]) & STAGE_LENGTH_MASK) as usize;
        let next = at + length_words * 4;
        if length_words == 0 || next > body.len() || header[0] == END_ROUTINE_OPCODE {
            cursor = None;
            return None;
        }
        cursor = Some(next);
        Some(header[0])
    })
}

// Section 3 is the routine's end list (docs/zone-ambient-routine-autostart-research-20261206.md).
const SECTION3_SLOT: usize = SECTION_TABLE_OFFSET + 8;
// FFXiMain.dll 30261102_0 auto-start predicate VA 0x10056E80.
const NO_AUTO_START_OPCODE: u8 = 0xA2;

/// How a routine repeats and whether loading its DAT starts it, read from its section 2
/// effect list and its section 3 end list
/// (docs/zone-ambient-routine-autostart-research-20261206.md rules 2 to 6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RoutineActivation {
    loops: bool,
    auto_starts: bool,
}

impl RoutineActivation {
    /// Reads the flags from a routine chunk body, the same bytes [`Scheduler::parse`] takes.
    /// A body with an implausible section table neither loops nor auto-starts.
    pub fn parse(body: &[u8]) -> Self {
        let Some(effects) = section_start(body, SECTION2_SLOT) else {
            return Self::default();
        };
        let (mut clock_gate, mut blocks_auto_start) = (false, false);
        for opcode in section_opcodes(body, effects) {
            clock_gate |= opcode == CLOCK_GATE_OPCODE;
            blocks_auto_start |= opcode == NO_AUTO_START_OPCODE;
        }
        let restarts = section_start(body, SECTION3_SLOT).is_some_and(|end_list| {
            section_opcodes(body, end_list).any(|op| op == START_ROUTINE_MARKER_OPCODE)
        });
        let loops = restarts || clock_gate;
        Self {
            loops,
            auto_starts: loops && !blocks_auto_start,
        }
    }

    /// True when the routine repeats: a 0x01 stage in section 3 restarts the same instance from
    /// its first stage at the end of each pass, or section 2 holds a [`StageKind::ClockGate`],
    /// where the instance stays and starts a pass at each opening. Only a StopRoutine (0x5F), a
    /// StopLinkedRoutine (0x85) or the release of the resource ends it.
    pub fn loops(self) -> bool {
        self.loops
    }

    /// True when loading the routine's DAT starts one instance of it with no caster and no
    /// target: the routine [loops](Self::loops) and section 2 holds no 0xA2 stage.
    pub fn auto_starts(self) -> bool {
        self.auto_starts
    }
}

// research/xim EffectRoutineEffects.kt ModelTransformEffect. `final_value` is an OFFSET FROM
// the placement's authored transform, reached across the stage's `duration_frames`; rotation
// is radians about each axis, translation yalms. Read as absolute it would fling every shut
// door in the game to yaw 0: the DAT closes doors authored at 90°, 180°, 225° and 315° with
// the same `clos` value of 0,0,0, and parks Mea's `_pmd` lift at the world origin. XIClient's
// HandleTag0x0C/0x0D are undecompiled, so the DAT is the authority here, not the disassembly.
// `subchunk` selects one placement of the routine directory's BlockID group.
const FOLLOW_POINTS_PAYLOAD_LEN: usize = 40;
const FOLLOW_POINTS_FLAGS_OFFSET: usize = 16;
const FOLLOW_POINTS_ROTATION_OFFSET: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FollowPoints {
    pub flags: u32,
    pub easing: u32,
    pub rotation: f32,
}

/// The overlay axis an overlay offset stage moves: 0x42 and 0x44 are U, 0x43 and 0x45 are V.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayAxis {
    U,
    V,
}

/// The +8 payload of an overlay colour or offset stage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OverlayStage {
    /// [`StageKind::OverlayColour`] and [`StageKind::OverlayColourOnTarget`]: the final colour as
    /// `[r, g, b, a]`. The record stores a D3DCOLOR, so its bytes are B, G, R, A in memory.
    Colour([u8; 4]),
    /// [`StageKind::OverlayOffset`] and [`StageKind::OverlayOffsetOnTarget`]: the final texture
    /// offset on `axis`, an LE f32.
    Offset { axis: OverlayAxis, value: f32 },
}

/// Authored orientation for a [`StageKind::ActorRotation`] stage: three angles in degrees at the
/// record order retail passes them to its constructor, and the mode byte that selects which of the
/// two write paths the task takes (its tick branches on it at FFXiMain.dll retail-2026-09 RVA
/// 0x5FBCF..0x5FBDC).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ActorRotation {
    pub angles_degrees: [f32; 3],
    pub mode: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelTransform {
    pub final_value: [f32; 3],
    pub subchunk: u32,
}

/// 0x75 SetModelVisibility payload (handler 0x1005BE14, pin 4cb22de): hide or show one model
/// slot of the actor. Any nonzero value hides and zero shows. `if_engaged` is any nonzero
/// u16 and limits the stage to an actor in the engaged status. `slot` is the raw u16 of an
/// s16 field: a value of 0x8000 or more is a negative slot, which no part carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelVisibility {
    pub hidden: bool,
    pub slot: u16,
    pub if_engaged: bool,
}

/// The [`ModelVisibility`] of a [`StageKind::SetModelVisibility`] stage `record`.
fn model_visibility_payload(kind: StageKind, record: &[u8]) -> Option<ModelVisibility> {
    if !matches!(
        kind,
        StageKind::SetModelVisibility | StageKind::SetModelSlotHide
    ) {
        return None;
    }
    // research/xim EffectRoutineParser.kt parseSection2 0x75 - the payload is
    // hidden u32, slot u16, ifEngaged u16 straight after delay/duration.
    let payload = record.get(ID_OFFSET..SET_MODEL_VISIBILITY_PAYLOAD_LEN)?;
    Some(ModelVisibility {
        hidden: u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]) != 0,
        slot: u16::from_le_bytes([payload[4], payload[5]]),
        // 0xA3 has no engaged gate: the word at +0xE is not read.
        if_engaged: kind == StageKind::SetModelVisibility
            && u16::from_le_bytes([payload[6], payload[7]]) != 0,
    })
}

/// The payload of a [`StageKind::LookRace`] or [`StageKind::LookSlot`] stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookStage {
    /// The PC look race byte, 1 Hume male .. 8 Galka.
    Race(u8),
    /// `slot` 0 face, 1 head .. 8 ranged; `model_id` is that slot's bare 12-bit model id.
    Slot { slot: u8, model_id: u16 },
    /// A [`StageKind::PlateReference`] stage: the skeleton reference point id the nameplate hangs on.
    PlateReference(u8),
}

/// The [`SchedulerStage::look`] and [`SchedulerStage::death_motion_file_scope`] of a stage whose opcode is
/// `raw_type` and whose +8 dword is `payload`.
fn look_payload(
    kind: StageKind,
    raw_type: u8,
    payload: Option<[u8; 4]>,
) -> (Option<LookStage>, Option<bool>) {
    let Some(value) = payload.map(u32::from_le_bytes) else {
        return (None, None);
    };
    match kind {
        // The race setter stores a byte; the slot setters keep the low 12 bits.
        StageKind::LookRace => (Some(LookStage::Race(value as u8)), None),
        StageKind::LookSlot => {
            let slot = raw_type - LOOK_FIRST_SLOT_OPCODE;
            let model_id = (value & LOOK_MODEL_ID_MASK) as u16;
            (Some(LookStage::Slot { slot, model_id }), None)
        }
        StageKind::ModelRedirect => (
            Some(LookStage::Slot {
                slot: 0,
                model_id: (value & LOOK_MODEL_ID_MASK) as u16,
            }),
            None,
        ),
        StageKind::DeathMotionScope => (None, Some(value != 0)),
        StageKind::PlateReference => (Some(LookStage::PlateReference(value as u8)), None),
        _ => (None, None),
    }
}

impl SchedulerStage {
    /// The model id this stage sets: a [`StageKind::ModelRedirect`] stage, or a [`StageKind::LookSlot`] stage on
    /// slot 0. `None` for any other stage and for a zero id. A slot-0 stage in a routine that sets a race is a PC
    /// face; use [`routine_model_redirect`] to tell the two apart.
    pub fn model_redirect(&self) -> Option<u16> {
        match (self.kind, self.look) {
            (StageKind::ModelRedirect, Some(LookStage::Slot { model_id, .. }))
            | (StageKind::LookSlot, Some(LookStage::Slot { slot: 0, model_id })) => {
                (model_id != 0).then_some(model_id)
            }
            _ => None,
        }
    }
}

/// The monster model id one routine's stages set: the last [`StageKind::ModelRedirect`] stage, or the last slot-0
/// [`StageKind::LookSlot`] stage when the routine sets no race. With a race stage, slot 0 is the face of a PC look,
/// not a model redirect, so only 0x98 stages count.
pub fn routine_model_redirect<'a>(
    stages: impl IntoIterator<Item = &'a SchedulerStage> + Clone,
) -> Option<u16> {
    let sets_race = stages
        .clone()
        .into_iter()
        .any(|stage| stage.kind == StageKind::LookRace);
    stages
        .into_iter()
        .filter(|stage| !sets_race || stage.kind == StageKind::ModelRedirect)
        .filter_map(SchedulerStage::model_redirect)
        .last()
}

/// The nameplate reference id the last [`StageKind::PlateReference`] stage of a routine sets, in timeline order.
/// An actor starts with [`DEFAULT_PLATE_REFERENCE`] until such a stage runs.
pub fn routine_plate_reference<'a>(
    stages: impl IntoIterator<Item = &'a SchedulerStage>,
) -> Option<u8> {
    stages
        .into_iter()
        .filter_map(|stage| match stage.look {
            Some(LookStage::PlateReference(id)) => Some(id),
            _ => None,
        })
        .last()
}

/// The nameplate reference id an actor holds at creation: the above-head reference.
pub const DEFAULT_PLATE_REFERENCE: u8 = 2;

/// The PC-style look a routine builds with [`LookStage`] stages, folded in timeline order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoutineLook {
    pub race: u8,
    /// Face, head, body, hands, legs, feet, main, sub, ranged. A slot no stage sets keeps model 0,
    /// which renders like an empty PC slot.
    pub slots: [u16; LOOK_SLOT_COUNT],
    /// The last [`StageKind::DeathMotionScope`] value; model creation starts it set.
    pub death_motion_file_scope: bool,
}

impl RoutineLook {
    /// Folds the look stages of one timeline. `None` when no stage sets the race: a routine that
    /// only sets slots does not describe a whole look.
    pub fn from_stages<'a>(stages: impl IntoIterator<Item = &'a SchedulerStage>) -> Option<Self> {
        let mut race = None;
        let mut slots = [0; LOOK_SLOT_COUNT];
        let mut death_motion_file_scope = true;
        for stage in stages {
            match stage.look {
                Some(LookStage::Race(value)) => race = Some(value),
                Some(LookStage::Slot { slot, model_id }) => slots[usize::from(slot)] = model_id,
                Some(LookStage::PlateReference(_)) | None => {}
            }
            if let Some(value) = stage.death_motion_file_scope {
                death_motion_file_scope = value;
            }
        }
        Some(Self {
            race: race?,
            slots,
            death_motion_file_scope,
        })
    }
}

/// The part of a clip a Motion stage plays. The high nibble of byte +0x1F selects it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MotionClipRange {
    #[default]
    Whole,
    FirstHalf,
    SecondHalf,
}

impl MotionClipRange {
    /// The mode nibble's meaning: 0 whole, 1 first half, 2 second half. Other nibbles keep the
    /// whole clip.
    pub const fn from_nibble(nibble: u8) -> Self {
        match nibble {
            1 => Self::FirstHalf,
            2 => Self::SecondHalf,
            _ => Self::Whole,
        }
    }
}

/// The pose family a [`StageKind::DefendPoseOnCaster`] or [`StageKind::DefendPoseOnTarget`] stage plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefendMotion {
    /// The `gd` clips (`gdm?` for a PC model, `gdi?` otherwise).
    Guard,
    /// The `py` clips (`pym?` for a PC model, `pyi?` otherwise).
    Parry,
}

/// The payload of a knockback stage
/// (docs/knockback-event-door-trigger-map-static-research-20261202.md, dwfc.7.7).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KnockbackStage {
    /// `Some` when the u16 at +8 is nonzero: the stage moves the victim by its own
    /// values instead of the wire level's table row.
    pub authored: Option<AuthoredShove>,
    /// The s16 at +0xA is nonzero: the shove pulls toward the source.
    pub reverse: bool,
}

/// The authored shove of a [`KnockbackStage`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AuthoredShove {
    /// The f32 at +0xC, yalms per second.
    pub velocity: f32,
    /// The f32 at +0x10: the share of the speed each ease-out tick removes.
    pub damper: f32,
    /// The f32 at +0x14: ticks of constant speed.
    pub timer: f32,
}

/// The side of its victim that a flinch stage plays
/// (docs/charts/combat-flinch-clip-family.md).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HitSide {
    /// The stage names no side; the other actor of the stage decides.
    #[default]
    BySource,
    Front,
    Back,
}

impl HitSide {
    fn from_wire(value: u32) -> Self {
        match value {
            1 => Self::Front,
            2 => Self::Back,
            _ => Self::BySource,
        }
    }
}

/// How strongly and how fast the clip of a flinch stage blends in
/// (docs/melee-reaction-motion-20261217.json `strength`), and the side it plays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlinchBlend {
    /// The f32 at +8, a factor on the strength of the reaction level.
    pub strength: f32,
    /// The f32 at +20, in routine units.
    pub blend_in: f32,
    /// The u32 at +28.
    pub side: HitSide,
}

/// The payload of a defend-pose stage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DefendPose {
    pub motion: DefendMotion,
    /// The f32 at +16, in routine units.
    pub blend_in: f32,
    /// The f32 the stage passes in the flinch's animationDuration position.
    pub animation_duration: f32,
}

fn motion_timing(
    kind: StageKind,
    record: &[u8],
    read: impl Fn(usize) -> u16,
) -> (u16, u16, u16, MotionClipRange) {
    let len = record.len();
    match kind {
        StageKind::Motion if len >= MOTION_PAYLOAD_LEN => (
            u16::from(record[MOTION_LOOP_OFFSET] & MOTION_LOOP_MASK),
            read(MOTION_TRANSITION_IN_OFFSET),
            read(MOTION_TRANSITION_OUT_OFFSET),
            MotionClipRange::from_nibble(record[MOTION_CLIP_RANGE_OFFSET] >> 4),
        ),
        StageKind::DefendPoseOnCaster | StageKind::DefendPoseOnTarget
            if len >= DEFEND_POSE_PAYLOAD_LEN =>
        {
            (read(DEFEND_LOOP_OFFSET), 0, 0, MotionClipRange::Whole)
        }
        StageKind::FlinchOnCaster | StageKind::FlinchOnTarget if len >= FLINCH_PAYLOAD_LEN => {
            (read(FLINCH_LOOP_OFFSET), 0, 0, MotionClipRange::Whole)
        }
        _ => (0, 0, 0, MotionClipRange::Whole),
    }
}

fn knockback_payload(kind: StageKind, record: &[u8]) -> Option<KnockbackStage> {
    if kind != StageKind::Knockback || record.len() < KNOCKBACK_PAYLOAD_END {
        return None;
    }
    let read_u32 = |off: usize| {
        u32::from_le_bytes([
            record[off],
            record[off + 1],
            record[off + 2],
            record[off + 3],
        ])
    };
    let mode = read_u32(KNOCKBACK_MODE_OFFSET);
    Some(KnockbackStage {
        authored: (mode & 0xFFFF != 0).then(|| AuthoredShove {
            velocity: f32::from_bits(read_u32(KNOCKBACK_VELOCITY_OFFSET)),
            damper: f32::from_bits(read_u32(KNOCKBACK_DAMPER_OFFSET)),
            timer: f32::from_bits(read_u32(KNOCKBACK_TIMER_OFFSET)),
        }),
        reverse: mode >> 16 != 0,
    })
}

/// Decodes a defend-pose stage record, header included. `None` for any other kind or a short record.
fn defend_pose_payload(kind: StageKind, record: &[u8]) -> Option<DefendPose> {
    if !matches!(
        kind,
        StageKind::DefendPoseOnCaster | StageKind::DefendPoseOnTarget
    ) {
        return None;
    }
    let selector = record.get(DEFEND_POSE_PARRY_OFFSET..DEFEND_POSE_PARRY_OFFSET + 2)?;
    let blend_in =
        record.get(DEFEND_POSE_BLEND_IN_OFFSET..DEFEND_POSE_ANIMATION_DURATION_OFFSET)?;
    let duration = record.get(DEFEND_POSE_ANIMATION_DURATION_OFFSET..DEFEND_POSE_PAYLOAD_LEN)?;
    Some(DefendPose {
        motion: if selector == [0, 0] {
            DefendMotion::Guard
        } else {
            DefendMotion::Parry
        },
        blend_in: f32::from_le_bytes(blend_in.try_into().ok()?),
        animation_duration: f32::from_le_bytes(duration.try_into().ok()?),
    })
}

/// Which family a model resolves its motion ids against, as switched by
/// [`StageKind::AnimationMode`] (research/xim EffectRoutineInstance.kt handleAdjustAnimationModeRoutine:
/// case 0 battle, 1 idle, 2 walking, 3 running).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimModeSlot {
    Battle,
    Idle,
    Walking,
    Running,
}

impl AnimModeSlot {
    /// The handler's case number, which is also the index a consumer stores these by.
    pub fn index(self) -> usize {
        match self {
            Self::Battle => 0,
            Self::Idle => 1,
            Self::Walking => 2,
            Self::Running => 3,
        }
    }
}

/// Payload of the four animation-mode stages: one dword (`research/xim EffectRoutineParser.kt
/// parseSection2`) naming the variant the actor's later motion ids take, with the unmarked id kept as the
/// fallback (`Actor.kt getAnimationModeVariant`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimationMode {
    pub slot: AnimModeSlot,
    pub variant: u32,
}

/// The hand a hand stage acts on: the main-hand weapon (equipment slot 6, held in the right hand) or the sub weapon
/// (slot 7, left hand).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeaponHand {
    Main,
    Sub,
}

impl WeaponHand {
    /// The index of per-hand state: +0 main, +1 sub (identified binary: `FFXiMain.dll retail-2026-09` keeps the
    /// hold overrides at actor +0x83E and +0x83F).
    pub fn index(self) -> usize {
        match self {
            Self::Main => 0,
            Self::Sub => 1,
        }
    }
}

/// Payload of the four hand stages ([`StageKind::WeaponHoldFor`], [`StageKind::WeaponHold`],
/// [`StageKind::WeaponRelease`], [`StageKind::HandRoutine`]). `sheathe` is the hand routine's draw/sheathe word and
/// is false on the three hold stages, which carry only a hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandStage {
    pub hand: WeaponHand,
    pub sheathe: bool,
}

impl HandStage {
    /// The routine a [`StageKind::HandRoutine`] stage starts, given each hand's Info byte 0x04: `in1` / `ot1` plus the
    /// main hand's byte, `in2` / `ot2` plus the sub hand's, a negative byte reading as 0 (see `HAND_ROUTINE_OPCODE`).
    pub fn routine_name(self, main_option: u8, sub_option: u8) -> [u8; 4] {
        let (hand_digit, option) = match self.hand {
            WeaponHand::Main => (b'1', main_option),
            WeaponHand::Sub => (b'2', sub_option),
        };
        let digit = b'0' + (option as i8).max(0) as u8;
        if self.sheathe {
            [b'o', b't', hand_digit, digit]
        } else {
            [b'i', b'n', hand_digit, digit]
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SchedulerStage {
    pub kind: StageKind,

    pub raw_type: u8,

    /// `unkCombo & STAGE_LENGTH_MASK`, the dword count the stage spans. `StageKind::from_stage`
    /// is length-conditional for several opcodes, so a consumer that wants to re-classify a
    /// stage needs the same length the parser used.
    pub stage_words: u8,

    /// Signed stage delay, as the reference reads it (`movsx` s16 [stage+4]).
    pub delay_frames: i16,

    /// Signed stage duration, as the reference reads it (`movsx` s16 [stage+6]).
    pub duration_frames: i16,

    pub id: [u8; 4],

    /// Motion and reaction stages carry loop counts at different offsets.
    /// See docs/melee-reaction-motion-20261217.json. A Motion stage uses byte +0x1E & 0x7F.
    pub max_loops: u16,
    /// Motion stage transitions use half-frame units.
    pub transition_in: u16,
    pub transition_out: u16,
    /// The clip part a Motion stage plays, from the high nibble of byte +0x1F.
    pub motion_clip_range: MotionClipRange,

    // `Some` exactly for the two model-transform kinds, whose payload occupies the dwords the
    // generic decoder reads `id` from; `id` is `NO_STAGE_ID` on those stages so a consumer can
    // never take rotation.x for a DatId.
    pub model_transform: Option<ModelTransform>,
    pub follow_points: Option<FollowPoints>,

    // `Some` exactly for `ScreenColorDrive`, `ScreenColorAdd` and `FrameColorDrive`: research/XIClient
    // HandleTag0x0F reads destination{Red,Green,Blue,Alpha} out of the dword the generic
    // decoder takes `id` from, and stage 0x72 carries its colour in the same dword, so `id`
    // is `NO_STAGE_ID` there for the same reason as a model transform.
    pub screen_color: Option<ScreenColor>,

    /// `Some` exactly for [`StageKind::AfterimageDrive`]: the +8 and +12 dwords are colour and
    /// zoom, so `id` is `NO_STAGE_ID` there.
    pub afterimage: Option<Afterimage>,

    // `Some` exactly for the two actor-fade kinds, whose +8 dword is an RGBA destination rather
    // than a DatId (research/xim EffectRoutineParser.kt parseSection2); `id` is `NO_STAGE_ID` there.
    pub actor_fade: Option<[u8; 4]>,

    // `Some` exactly for `TransitionToIdle`, whose +8 dword is an f32 transition time (research/
    // xim EffectRoutineParser.kt parseSection2); `id` is `NO_STAGE_ID` there.
    pub idle_transition_time: Option<f32>,

    // The stage's animationDuration. `Some` for the two flinch kinds when the stage carries
    // the full 9-dword payload (the f32 at +24; unverified that the dfi?/dfm? flinch clip takes transition
    // in/out of animationDuration/2 frames each).
    pub flinch_duration: Option<f32>,

    /// `Some` for the two flinch kinds when the stage carries the full payload.
    pub flinch_blend: Option<FlinchBlend>,

    /// `Some` for [`StageKind::Knockback`] stages that carry the full four-dword payload.
    pub knockback: Option<KnockbackStage>,

    /// `Some` for the two defend-pose kinds when the stage carries the full payload. Their +8 dword is a float, not a
    /// DatId, so `id` is `NO_STAGE_ID` there.
    pub defend_pose: Option<DefendPose>,

    // `Some` exactly for `SetModelVisibility`, whose payload (hidden u32, slot u16, ifEngaged
    // u16) occupies the dwords the generic decoder reads `id` from (research/xim
    // EffectRoutineParser.kt parseSection2); `id` is `NO_STAGE_ID` there.
    pub model_visibility: Option<ModelVisibility>,

    /// `Some` exactly for [`StageKind::LookRace`], [`StageKind::LookSlot`] and [`StageKind::ModelRedirect`]: the +8
    /// dword is a race or a
    /// model id, not a DatId.
    pub look: Option<LookStage>,

    /// `Some` exactly for [`StageKind::DeathMotionScope`]: `true` when the +8 dword is nonzero.
    pub death_motion_file_scope: Option<bool>,

    /// `Some` for [`StageKind::ActorRotation`] stages that carry the full six-dword payload; the
    /// angles are degrees, as authored.
    pub actor_rotation: Option<ActorRotation>,

    /// `Some` for [`StageKind::TurnToward`] stages carrying their one payload dword: the turn's
    /// per-frame step in degrees, as authored. Retail reads that dword as a float (load at RVA 0x5B016,
    /// converted at RVA 0x5B019), so the slot is not a DatId (`FFXiMain.dll retail-2026-09`).
    pub turn_toward_step_degrees: Option<f32>,

    /// `Some` exactly for [`StageKind::AnimationMode`]: the +8 dword is the variant value, not a DatId.
    pub animation_mode: Option<AnimationMode>,

    /// `Some` exactly for the overlay colour and offset kinds of either actor: the +8 dword is a
    /// colour or a float, so `id` is `NO_STAGE_ID` there. An overlay texture stage keeps its
    /// texture name in `id`.
    pub overlay: Option<OverlayStage>,

    /// `Some` for the four hand kinds when their +8 payload names a hand the client can act on (identified binary,
    /// see the hand opcode constants): the dword is a hand
    /// (or, for [`StageKind::HandRoutine`], two words), not a DatId.
    pub hand: Option<HandStage>,

    // `Some` exactly for `SpellEffect`: the +8 dword is the spell animation index, not a
    // DatId (research/xim EffectRoutineParser.kt parseSection2 0x19); `id` is
    // `NO_STAGE_ID` there.
    pub spell_effect: Option<u32>,

    /// `Some` exactly for the two point-light ramp kinds: the multiplier the ramp ends at.
    pub light_multiplier: Option<f32>,

    // `Some` for the sound-emitter kinds when the stage carries the full emitter payload:
    // the authored AudioRangeSetup `(far, near)` floats (research/xim EffectRoutineParser.kt
    // parseSoundEffectEmitter). A shipped 0.0 is not "silent" — Calc3D substitutes its class
    // defaults for it (CYySepRes.cpp CYySepRes::Calc3D).
    pub sound_range: Option<(f32, f32)>,

    /// `Some` for [`StageKind::ClockGate`] stages with a usable period: the times it opens.
    pub clock_window: Option<ClockWindow>,

    /// `Some` exactly for [`StageKind::GeneratorHandOff`]: the generator that replaces `id`.
    pub hand_off_to: Option<[u8; 4]>,

    /// The routine call a flattened timeline took the stage from, unique within that timeline. A
    /// [`StageKind::PositionProxy`] covers only the stages of its own call. The parser writes 0.
    pub routine_call: u32,

    // `Some` for CONTROL_FLOW_CONDITION stages (ROM/0/0.DAT dam0/daml/crtl switch tests); payload, not a DatId.
    pub control_flow: Option<ControlFlowArg>,

    // Stages between a 0x3D and its 0x3E are alternatives of one random block, not siblings on the timeline:
    // one of them runs per activation (`vatk`'s four atk1..atk4 grunts; identified binary handler
    // 0x1005D7D9, docs/reference-citation-formats-scheduler-contracts.json). Members of the same block
    // share a group index; `None` is an ordinary unconditional stage.
    pub random_group: Option<u16>,

    /// The expansion bit a random block requires in both the account and install masks. The
    /// 0x3D opener tests bit 0; the 0xAF opener tests bit u32 [stage+8]. The opener and its
    /// members carry it; `None` is not part of a gated block.
    pub random_gate_bit: Option<u32>,

    // A stage's ids resolve against the chunk directory the routine itself lives in, BEFORE any wider
    // scope (identified binary lookup chain 0x100597EF, docs/reference-citation-formats-scheduler-contracts.json).
    // The DATs rely on that: ROM/0/0.DAT holds four generators named `g010` in four different directories, and only
    // the one beside the routine that names it is meant. Carried on the stage because a flatten merges many
    // routines into one timeline. All-zero when the routine was parsed without directory context.
    pub local_dir: [u8; 4],
}

impl SchedulerStage {
    /// The signed delay as a frame count that never runs backward: a negative delay is zero.
    pub fn delay_u32(self) -> u32 {
        self.delay_frames.max(0) as u32
    }

    /// The signed duration as a frame count. A negative duration is already expired, so it is zero.
    pub fn duration_u32(self) -> u32 {
        self.duration_frames.max(0) as u32
    }

    /// The signed duration as a u16 frame count for consumers that keep u16.
    pub fn duration_u16(self) -> u16 {
        self.duration_frames.max(0) as u16
    }

    /// Whether this colour fade writes its `actor_fade` colour when its task is destroyed, so a
    /// replaced or blocked fade jumps to that colour.
    pub fn finishes_colour_on_end(self) -> bool {
        matches!(
            self.raw_type,
            ACTOR_FADE_FINISH_CASTER_OPCODE | ACTOR_FADE_FINISH_TARGET_OPCODE
        )
    }

    /// The actor whose busy count this stage holds up for its `duration_frames`, if any.
    ///
    /// FFXiMain.dll 30261102_0: three stage tasks raise an actor's busy count (+0x11C, through VA 0x10083300) when
    /// they are built and lower it when they end (VA 0x10083310). The 0x59 lock (constructor VA 0x10062650) and the
    /// 0x1F busy stage hold the routine's actor; the 0x20 busy stage holds its target, and the 0x56 busy stage every
    /// target of the action. The 0x07 lock (constructor
    /// VA 0x100607E0) locks the actor but leaves the count alone. The client applies a status change only while
    /// the count is zero, so these stages decide when a melee swing stops holding battle end
    /// (docs/battle-end-swing-busy-stages-20261220-w110.json).
    pub fn busy_hold(self) -> Option<BusyHold> {
        match (self.kind, self.raw_type) {
            (StageKind::BusyFor, _) | (StageKind::AnimationLock, ANIMATION_LOCK_MAGIC_OPCODE) => {
                Some(BusyHold::Actor)
            }
            (StageKind::TargetBusyFor, _) => Some(BusyHold::Target),
            (StageKind::EveryTargetBusyFor, _) => Some(BusyHold::EveryTarget),
            _ => None,
        }
    }
}

/// The actor a busy stage holds ([`SchedulerStage::busy_hold`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusyHold {
    /// The actor that runs the routine.
    Actor,
    /// The routine's target.
    Target,
    /// Every target of the action.
    EveryTarget,
}

// ROM/0/0.DAT dam0 switch-test word ops (LE u32s of the byte runs `1C 00 03 00` / `1C 00 01 00`).
pub const CF_FIELD_SELECTOR_OP: u32 = 0x0003_001C;
pub const CF_COMPARE_VALUE_OP: u32 = 0x0001_001C;
// The authored mask test of a `crtl` condition.
pub const CF_MASK_TEST_OP: u32 = 0x11;

/// Which of a routine's two actors a position proxy stands in for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProxySide {
    Caster,
    Target,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControlFlowArg {
    pub op: u32,
    pub operand: Option<u32>,
}

/// A proxy height in FFXI axes, where height grows downward. It keeps the authored bits, so
/// [`StageKind`] stays `Eq`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FixedHeight(u32);

impl FixedHeight {
    pub fn new(height: f32) -> Self {
        Self(height.to_bits())
    }

    pub fn get(self) -> f32 {
        f32::from_bits(self.0)
    }
}

/// The blend time of a weather table stage, in Vana'diel minutes: the unit of the fade length of
/// s2c 0x057. It keeps the authored bits, so [`StageKind`] stays `Eq`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WeatherBlend(u32);

impl WeatherBlend {
    pub fn new(minutes: f32) -> Self {
        Self(minutes.to_bits())
    }

    pub fn minutes(self) -> f32 {
        f32::from_bits(self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageKind {
    Motion,

    /// 0xAE - the weather record-name table the zone draws: the `1`-suffixed one when the u32 at
    /// +8 is 1, else the plain one. The weather shown moves to the same weather of that table
    /// over the f32 at +0xC. FFXiMain.dll 30261102_0 multiplies that float by 3600 (handler VA
    /// 0x1005D01F), as the 0x057 apply does with its fade length (VA 0x1009F2F0).
    WeatherTable {
        suffixed: bool,
        blend: WeatherBlend,
    },

    /// Stage 0x6F: over `duration_frames`, the point light of generator `id` moves its theta
    /// multiplier linearly from its current value to `light_multiplier`. A duration of 0 sets it
    /// at once (docs/door-routine-light-stage-research-implement-8d80-w28-20261223.json).
    PointLightThetaRamp,
    /// Stage 0x70: the same ramp on the light's range multiplier.
    PointLightRangeRamp,

    /// The attacker's swing is one of the eight `at??` routines, picked by the target's bearing
    /// from the attacker, not a draw over the `ati?` routines
    /// (docs/actor-swing-and-gait-rules-implement-b978-w6-20261221.json).
    BearingSwing,

    // Opcodes 0x0C (translation) and 0x0D (rotation), identified binary handlers 0x1005A21F and 0x1005A1BE
    // (docs/reference-citation-formats-scheduler-contracts.json). Swinging doors are these: `door/<BlockID>/open`
    // rotates the group's leaves to 80 degrees about Y, `clos` back to 0.
    ModelTranslation,
    ModelRotation,

    /// research/XIClient `Game::Scheduler::HandleTag0x0F` — drive the persistent
    /// full-screen colour linearly to [`SchedulerStage::screen_color`] over
    /// `duration_frames`, then latch there (`ScreenColorDriveTask`'s destructor
    /// snaps the field to the destination). The screen fade is one of these.
    ScreenColorDrive,

    /// Stage 0x72: drive a persistent colour added over the whole screen linearly to
    /// [`ScreenColor::added`] of [`SchedulerStage::screen_color`] over `duration_frames`,
    /// then latch there, like [`StageKind::ScreenColorDrive`]. Event DAT 30905 `who0`
    /// flashes the screen white with it and `whi1` clears it. The reference adds the
    /// colour and clamps
    /// (docs/event-entrance-cs205-carbuncle-implement-6f5f-w16-20261214.json).
    ScreenColorAdd,

    /// Stage 0x51: drive a second persistent screen colour, laid over the finished frame with
    /// the HUD, chat and windows in it, linearly to [`SchedulerStage::screen_color`] over
    /// `duration_frames`, then latch there. Event DAT 30904 `fdos` blacks the whole frame with
    /// it and `fdis` clears it, around event pictures
    /// (docs/event-frame-colour-stage-implement-084c-w564-20261225.json).
    FrameColorDrive,

    /// Stage 0x0E: drive the global afterimage state to [`SchedulerStage::afterimage`] over
    /// `duration_frames`, then latch there. While the strength is above zero, the pass draws
    /// the previous displayed frame, tinted and zoomed, over the scene.
    AfterimageDrive,

    SoundOnTarget,

    SoundOnCaster,

    /// A global sound without a world emitter.
    SoundNonPositional,
    /// 0x8A - [`Self::SoundNonPositional`] whose voice a numbered slot holds, so that
    /// [`Self::SceneSoundStop`] can end it. A slot at or above [`SCENE_SOUND_SLOTS`] makes the
    /// stage [`Self::Unknown`]
    /// (docs/charts/effects-routine-camera-end-and-scene-sounds.md).
    SceneSound {
        slot: u8,
    },
    /// 0x8B - end the voice that the slot holds, at once. `id` must name a sound, but the slot
    /// alone picks the voice.
    SceneSoundStop {
        slot: u8,
    },
    /// [`FOOTSTEP_SOUND_OPCODE`] - the body-fall footstep: the actor's feet entry of the zone
    /// footstep table on terrain [`crate::footstep::BODY_FALL_TERRAIN`].
    FootstepSound,

    Particle,

    SubRoutine,

    // research/xim EffectRoutineParser.kt parseSection2 — LinkedEffectRoutine(useTarget = true): the
    // child sequence's source actor is the primary target, so it resolves its ids against the
    // TARGET's resource dirs (the victim's own hit grunt / flinch), not the caster's.
    SubRoutineOnTarget,

    BlockingSubRoutine,

    StopParticle,

    /// 0x3F - replace every live instance of generator `id` on the routine's source actor with
    /// one new instance of [`SchedulerStage::hand_off_to`]. The new generator emits once for each
    /// element the old instances still hold, then stops; the old elements and instances go in
    /// the same step. With no live instance, nothing appears
    /// (docs/waypoint-activation-scheduler-observations-20261129.json rule 1).
    GeneratorHandOff,

    /// 0x52 - holds the routine and starts the stages after it at the clock times in
    /// [`SchedulerStage::clock_window`]. See [`Scheduler::split_at_clock_gate`].
    ClockGate,

    /// 0x1E - ParticleDampen: `id` names the generator; emission stops and the already-live
    /// particles are force-expired at once (research/xim EffectRoutineInstance.kt
    /// handleParticleEffectDampen: stopEmitting plus forceExpire, with the looping audio
    /// faded out).
    ParticleDampen,

    DamageCallback,

    FollowPoints,

    /// 0x07 / 0x59 - AnimationLock for `duration_frames` frames of the routine clock
    /// (SE: `BondageActor` /
    /// `LockCasterMagic`; identified binary handlers 0x1005A280 and 0x1005C907 build a lock task each,
    /// docs/reference-citation-formats-scheduler-contracts.json). Unverified: that this is the ActionTimer1 lock,
    /// refcounted across overlapping routines, and that a routine without a lock stage does not lock.
    AnimationLock,

    /// 0x08 - the [`StageKind::AnimationLock`] of the routine's target. The same task as 0x07 on the other actor
    /// (FFXiMain.dll 30261102_0, VA 0x1005A2CD calls the constructor at VA 0x100607E0 with the target). It holds no
    /// busy count. The Raise effects use it to keep the raised actor in its finished get-up pose.
    TargetAnimationLock,

    /// 0x2E - MovementLock for `duration_frames` frames of the routine clock (research/xim
    /// EffectRoutineParser.kt parseSection2 MovementLockEffect): the actor's movement is
    /// withheld for the interval, the pose is untouched - facing is the separate 0x2F lock.
    MovementLock,

    /// 0x2F - HoldRotation (research/xim EffectRoutineParser.kt parseSection2 FacingLockEffect):
    /// for `duration_frames` retail stops copying the wire orientation onto the actor, so whatever a
    /// drive-task wrote stays. Retail's task takes one refcount on the actor's orientation
    /// (`FFXiMain.dll retail-2026-09`): handler RVA 0x5C8BA allocates it and its constructor at
    /// RVA 0x624B0 acquires through vtable
    /// slot byte `0x314` (RVA 0x62508), releasing in its destructor at RVA 0x6248B; the per-entity
    /// update tests that count at RVA 0x8FC08 and skips both the orientation copy and its angle wrap
    /// while it is non-zero. The hold length is the generic duration word, read by the shared stage
    /// reader (RVA 0x5E590), so the stage carries nothing past delay/duration.
    HoldRotation,

    /// 0x89 - LockLookAt: while it runs, the actor behaves as if it has no look-at target. The task
    /// sets bit 1 of `[actor+0x840]` when it is built and clears it when it ends (`FFXiMain.dll
    /// retail-2026-09` RVA 0x5F4A2..0x5F4AB / RVA 0x5F67E..0x5F68B), and the look-at owner tests that
    /// bit at RVA 0xD5B90..0xD5B9A, where a set bit throws away the target it just resolved. The task
    /// also ends itself once the actor stands `1.0f` yalm or more horizontally from where the stage
    /// fired (anchor written at RVA 0x5F4BC / RVA 0x5F4D2, compared at RVA 0x5F5AA / RVA 0x5F60F), so
    /// `duration_frames` is a bound rather than a promise.
    LockLookAt,

    /// 0xA9 / 0xAA - ActorRotation: drive one actor's three orientation angles from whatever they
    /// are when the stage fires to the authored absolute euler, over `duration_frames` (the task's
    /// tick interpolates between a start captured in its constructor and the authored target:
    /// FFXiMain.dll retail-2026-09 RVA 0x5FB67..0x5FBBa; progress is
    /// `1 - remaining / duration`, computed at RVA 0x5FCDC..0x5FCE5 against the countdown it keeps
    /// at task+0x74/+0x78). The payload is [`SchedulerStage::actor_rotation`]; axis identity of the
    /// three authored floats follows the record order, which is what retail feeds the lerp.
    ActorRotation,

    /// 0x62 - TurnToward: turn this actor's heading toward the routine target at the authored rate,
    /// for as long as the stage lasts. Retail does it in two halves, both fired by handler RVA 0x5AF2C.
    /// Once, on the spot: the angle between the direction to the target and the heading the actor holds
    /// right now is measured (positions through vtable slot byte `0x1BC`, current heading through slot
    /// byte `0x1C0` component 1) and stored as a remaining magnitude plus a signed per-frame step taken
    /// from this stage's float - magnitude via the setter at RVA 0x5E7C0 (call site RVA 0x5B08F), step
    /// through RVA 0x5E7D0 (RVA 0x5B0B6). Then per frame: while a turn is enabled, the actor's own update
    /// adds one signed step to its heading accumulator and shortens the magnitude by `|step|`, backing the
    /// heading off again by the leftover when a step overshoots so the net travel is exactly the angle it
    /// measured (`FFXiMain.dll retail-2026-09` RVA 0xC66CA..0xC67DA). Consumption needs four things true of
    /// the actor: no orientation refcount, `[actor+0x102] == 0`, `[actor+0x7A4] == -1` and a non-zero
    /// turn-enable nesting count `[actor+0x86C]`; this stage supplies that last one itself (bumped at RVA
    /// 0x5AF7D, released by its companion task's destructor at RVA 0x60F40), which is what bounds the turn
    /// to `duration_frames`. A fifth condition ends it early on any frame where the remaining magnitude is
    /// not strictly positive (RVA 0xC66CA..0xC66DD).
    TurnToward,

    /// 0x7A - for `duration_frames`, the routine's actor stands at a point of the routine's target
    /// and faces against the target's yaw. It has no effect without a target, or when the actor is
    /// its own target.
    TargetPointHold(TargetPoint),

    /// 0x2C - draw the ribbon of the weapon trace that `id` names. The first three characters
    /// select it, because the fourth is a `?` in most records. `duration_frames` sets the speed
    /// of the path, not the life of the ribbon.
    WeaponTrace(WeaponTraceStage),

    /// 0x79 (battle) / 0x8C (idle) / 0xA4 (walking) / 0xA5 (running) — AdjustAnimationModeRoutine
    /// (`research/xim EffectRoutineParser.kt parseSection2`): from this stage on the actor resolves that
    /// slot's motion ids against a variant family and keeps the unmarked id as fallback, so `btl?` becomes
    /// e.g. `3tl?` with `btl?` still tried (`ActorModel.kt battleAnimationMode`, `Actor.kt
    /// getIdleAnimationId`). It is how an equipped weapon's motion group reaches the pose: the weapon-anchor
    /// bones are keyed only by that family's clips.
    AnimationMode,

    /// 0x8D - set the actor's PC look race ([`SchedulerStage::look`]). A changed race rebuilds the look.
    LookRace,

    /// 0x8E..0x96 - set one PC look slot to a model id ([`SchedulerStage::look`]). A changed slot rebuilds
    /// that part.
    LookSlot,

    /// 0x98 - set the monster model id (look slot 0) to the stage value; the actor is rebuilt as that model. The
    /// value is [`SchedulerStage::model_redirect`]. A `LookSlot` stage with slot 0 sets the same word.
    ModelRedirect,

    /// 0xBE - set or clear the actor flag [`SchedulerStage::death_motion_file_scope`]. While it is set, a
    /// Motion stage with wildcard id `ded?` or `cor?` takes the clip from the routine's own file; while it
    /// is clear, from the actor's own race motions. Model creation sets it; every shipped stage clears it.
    /// It does not affect drawing.
    DeathMotionScope,

    /// 0x9F - set the actor's nameplate reference id from the +8 byte ([`LookStage::PlateReference`]). The plate
    /// is drawn at that skeleton reference point plus the actor's height add; actors start at
    /// [`DEFAULT_PLATE_REFERENCE`]. Model 1154 sets 47, a point under its ground.
    PlateReference,

    /// 0x75 - SetModelVisibility: show or hide one model slot of the actor for the stage's
    /// duration (research/xim EffectRoutineParser.kt parseSection2 SetModelVisibilityRoutine);
    /// the payload is [`SchedulerStage::model_visibility`].
    SetModelVisibility,

    /// 0xA3 - set the second per-slot hide flag of the actor's `wep<slot>` meshes: a nonzero value hides
    /// them, zero shows them. It acts at once, persists, and is separate from the 0x75 flag, so a 0x75 show
    /// does not undo it. The payload is [`SchedulerStage::model_visibility`] with `if_engaged` false.
    SetModelSlotHide,

    /// 0x9B - the hand in [`SchedulerStage::hand`] holds its weapon for `duration_frames`, whatever the actor's
    /// engaged state says (see `WEAPON_HOLD_FOR_OPCODE`).
    WeaponHoldFor,

    /// 0xA7 / 0xA8 - the hand in [`SchedulerStage::hand`] takes its weapon from here on, or lets it go.
    WeaponHold,
    WeaponRelease,

    /// 0x84 - run one hand's own draw or sheathe routine (`in1n` / `in2n` / `ot1n` / `ot2n`, see
    /// [`HandStage::routine_name`]) as a child of this one; how a weapon in each hand draws and sheathes.
    HandRoutine,

    /// 0x1F - the routine's actor is busy for `duration_frames` (see `BUSY_FOR_OPCODE`). The engage machine does not
    /// step while any of these runs, so a draw raises the engaged flag only as its own busy stages end.
    BusyFor,

    /// 0xB5 - the routine's actor starts no eye blink for `duration_frames`; the blink timer keeps drawing its
    /// gaps (see `BLINK_HOLD_OPCODE`).
    BlinkHold,

    /// 0x20 - the routine's target is busy for `duration_frames` (see `TARGET_BUSY_FOR_OPCODE`): the 0x1F hold on the
    /// target instead of the actor.
    TargetBusyFor,

    /// 0x56 - every target of the action is busy for `duration_frames` (see `EVERY_TARGET_BUSY_FOR_OPCODE`).
    EveryTargetBusyFor,

    /// 0xBA with a non-zero dword - the actor keeps the last frame of its one-shot Motion stage
    /// (see `MOTION_END_HOLD_OPCODE`).
    MotionEndHold,

    /// 0xBA with a zero dword - ends [`Self::MotionEndHold`]. No recorded event plays it.
    MotionEndRelease,

    /// 0xB9 with a non-zero dword - the actor drives the camera from its attachment points
    /// (see `ACTOR_CAMERA_OPCODE`).
    ActorCamera,

    /// 0xB9 with a zero dword - ends [`Self::ActorCamera`].
    ActorCameraRelease,

    /// 0x15, 0x16, 0x22 and 0x23: from here on the routine's effects take `side` from a copy of
    /// that actor. The copy keeps the facing and pose of this frame. With `follows_position`
    /// (0x22, 0x23) it moves with the actor; without it, it stays where it was made. Motion
    /// stages keep the real actor. The +8 dword of the 0x22 and 0x23 stages is unused.
    ///
    /// 0x9C and 0x9D are 0x22 and 0x23 with a `fixed_height`, the f32 at +8: the copy follows
    /// its actor's x and z only and stands at that height. Al'Taieu's `spec/on00` holds its two
    /// horizon disks at height 0 this way
    /// (docs/charts/effects-position-proxy.md#commands-0x9c-and-0x9d-fixed-height-proxy).
    PositionProxy {
        side: ProxySide,
        follows_position: bool,
        fixed_height: Option<FixedHeight>,
    },
    /// 0x17 and 0x18: the routine takes `side` from the real actor again.
    PositionProxyEnd {
        side: ProxySide,
    },
    /// Not a DAT stage. The timeline puts it before the first stage of a routine that a link
    /// starts on its caller's proxies. The routine then has copies of its own, so its proxy
    /// stages do not reach the caller. `caller` is the caller's
    /// [`SchedulerStage::routine_call`].
    PositionProxyInherit {
        caller: u32,
    },

    /// 0x19 - SpellEffect: `spell_effect` is the spell animation index; the handler loads
    /// the effect DAT at the spell file-table offset plus the index and runs its `main`
    /// routine on the actor as a child sequence (research/xim EffectRoutineInstance.kt
    /// handleSpellEffect).
    SpellEffect,

    /// [`SHOT_DISSOLVE_OPCODE`] - dissolve from the frame on screen to the next one over
    /// `duration_frames`. Retail's handler (FFXiMain.dll 30261102_0 VA 0x10058C72) replaces any
    /// running dissolve. It captures the frame into a half-size render target, then
    /// draws that capture over the new frame, its alpha falling linearly from 1 to 0
    /// (VA 0x1005FFD0, VA 0x100131CE). The event camera routines of ROM/123/107.DAT open
    /// every shot with one.
    ShotDissolve,

    /// [`ADDITIONAL_EFFECT_OPCODE`] - play the effect of the action's additional effect, such
    /// as a skillchain, argument-less. The host reads the add-effect kind of the action's
    /// first result. Zero plays nothing.
    AdditionalEffect,

    /// 0x01 - StartRoutineMarker: argument-less and a no-op in the identified binary's dispatcher
    /// (docs/reference-citation-formats-scheduler-contracts.json), so the stage only marks the routine's start on
    /// the timeline. The same byte in section 3, which this parser does not read as stages, makes the routine loop
    /// ([`RoutineActivation::loops`]).
    StartRoutineMarker,

    /// 0x31 - the start of a per-target block, argument-less. The pinned reference's stage
    /// dispatcher (FFXiMain.dll reference-november, jump table 0x1005DC1C) sends this byte
    /// to its default exit, so the stage itself does nothing. It is the jump target of the
    /// next [`StageKind::TargetLoopNext`].
    TargetLoopLabel,

    /// 0x32 - the end of a per-target block, argument-less. The reference handler (VA
    /// 0x1005D8DD) advances the routine's cursor over the action's targets. While a target
    /// remains, it makes that target the routine's target and jumps back to the last
    /// [`StageKind::TargetLoopLabel`] before it, rewinding the routine clock by the skipped
    /// delays. When every target is done, the routine continues past the stage. With one
    /// target the block runs once, so the stage changes nothing. Effect DAT 3431 `main`
    /// wraps its `tgt0` call this way.
    /// Evidence: docs/action-target-loop-implement-d433-w204-20261227.json.
    TargetLoopNext,

    /// 0x5F - StopRoutine: stop the running routine named by `id` (research/xim
    /// EffectRoutineParser.kt parseSection2 StopRoutineEffect). The worm's `ini1` stops `init`
    /// and `init` stops `ini1` this way.
    StopRoutine,

    /// 0x85 - stop the running instance of the routine named by `id` on the routine's actor.
    /// It shares its handler with the 0x57 [`StageKind::SubRoutine`] start. The Amaranth's
    /// `efkl` and `kil1` stop its looping `lop1` this way.
    StopLinkedRoutine,

    /// 0x73 - start the routine named by `id` on the same actor and target as a separate
    /// entry with the loop flag set. The name resolves nearest-first from the running
    /// routine's directory. A looping routine restarts at its end until a
    /// [`StageKind::StopRoutine`] or [`StageKind::StopLinkedRoutine`] names it. A street lamp's `evst` starts its
    /// `lton` this way (docs/door-type-lamp-light-routines-static-research-20261205.md).
    StartLoopingRoutine,

    /// `FLINCH_CASTER_OPCODE` / `FLINCH_TARGET_OPCODE` - flinch (research/xim
    /// EffectRoutineParser.kt parseFlinchEffect); SE `GetDamageDirId` picks the dfi/dbi/dfm/dbm
    /// front/back clip by hit direction.
    FlinchOnCaster,
    FlinchOnTarget,

    /// 0x5A (the routine's actor) / 0x5B (its target) - one guard or parry pose. The PC `gurd` (Guard), `gur1`
    /// (Block) and `pary` (Parry) routines carry the caster form. See [`DefendPose`].
    DefendPoseOnCaster,
    DefendPoseOnTarget,

    /// 0x5E / 0xBF - knockback (research/xim EffectRoutineParser.kt parseSection2
    /// KnockBackRoutine).
    Knockback,

    /// 0x28 - TransitionToIdle (research/xim EffectRoutineParser.kt parseSection2
    /// TransitionToIdleEffect); `idle_transition_time` holds the payload's f32 transition time
    /// when present.
    TransitionToIdle,

    /// 0x29 (caster) / 0x2A (target) - ActorFade to `actor_fade` over `duration_frames`. 0xA0 and
    /// 0xA1 are the same fades; see [`SchedulerStage::finishes_colour_on_end`].
    /// (SE `ActorColorDriveTask`; research/xim EffectRoutineParser.kt parseSection2
    /// ActorFadeRoutine). 0x80808080 is the neutral tint the worm's `init` uses.
    ActorFadeOnCaster,
    ActorFadeOnTarget,

    /// 0x88 - for `duration_frames`, a colour stage of another routine does nothing to the
    /// routine's actor. Its colour returns to neutral when the lock ends.
    ActorColourLock,

    /// 0xB1 (caster) / 0xB2 (target) - write the neutral colour to a defeated actor.
    ActorColourResetCaster,
    ActorColourResetTarget,

    /// 0x54, or 0x40 which omits the record's trailing dword - attach the texture named by the
    /// stage's [`SchedulerStage::id`] to the routine's actor as its
    /// body overlay for `duration_frames`. While a texture is attached, each body mesh is drawn
    /// again, unlit and additive, with texture coordinates from its view-space normal. At expiry
    /// the stage removes the overlay only if the actor still holds the texture it attached. The
    /// 20-byte shipped record has a zero dword and the dword 0x48 after the name; they are not read.
    OverlayTexture,

    /// 0x46 - move the actor's overlay colour from its current value to
    /// [`OverlayStage::Colour`] over `duration_frames`, each channel truncated to an integer.
    /// 0 frames sets it at once. The colour at rest is all zero.
    OverlayColour,

    /// 0x42 (U) / 0x43 (V) - move the overlay texture offset on one axis from its current value
    /// to [`OverlayStage::Offset`] over `duration_frames`, wrapped with `fmod(v, 2.0)`. A stage
    /// with 0 frames sets the offset to its value at once. Nothing resets the offset at expiry;
    /// a routine restarts its scroll with a 0-frame stage of value 0. The offset at rest is 0.
    OverlayOffset,

    /// 0x55, or 0x41 which omits the record's trailing dword - [`Self::OverlayTexture`] on the
    /// routine's target. The texture is still looked up from the routine. The trailing dword of
    /// a shipped 0x55 record is 0x44 or 0x48; it is not read, because no effect of it is known.
    OverlayTextureOnTarget,

    /// 0x47 - [`Self::OverlayColour`] on the routine's target.
    OverlayColourOnTarget,

    /// 0x44 (U) / 0x45 (V) - [`Self::OverlayOffset`] on the routine's target.
    OverlayOffsetOnTarget,

    /// 0x04 - drive the camera along the kind 0x06 route named by `id` for the stage's scaled
    /// duration (research/XIClient Game/Scheduler/Tags/0x04.cpp HandleTag0x04 looks the
    /// resource up by the tag's four-char name and calls CameraResource::CreateCameraTask).
    CameraRoute,

    /// 0xB0 - end the camera route named by `id` before its scaled duration is over. A route of
    /// another name keeps the camera
    /// (docs/charts/effects-routine-camera-end-and-scene-sounds.md).
    CameraRouteEnd,

    /// 0x1D - a lift platform's travel between the two floor heights its zone-DAT
    /// RID entry states, over `duration_frames`. The `@`-group routines
    /// research/xim/src/jsMain/kotlin/xim/poc/Actor.kt updateElevatorDisplay names
    /// (`mv01` up, `mv10` down, `mv00`/`mv11` settle) each carry exactly one;
    /// in the shipped zone DATs its length is the lift's travel time (480 frames
    /// for the Metalworks lifts, 720 for Pso'Xja's three tall shafts).
    ElevatorTravel,

    /// A value that the routine sets on its actor; the operands are in the [`BodyStage`].
    Body(BodyStage),

    Unknown,
}

// research/xim EffectRoutineParser.kt parseSection numInputs,141-154 — opcode 0x0A is overloaded: a
// 32-byte stage (length_words 8, XIM numArgs 7) is a Source (caster) sound emitter,
// while any other length is a LinkedEffectRoutine sub-routine. Disambiguate by length.
const SOUND_EMITTER_LENGTH_WORDS: usize = 8;

// The opcodes `Scheduler::parse` acts on structurally — it opens/closes a random block, ends the
// section, or marks a control-flow branch the caller evaluates — rather than turning into a
// StageKind. Their `Unknown` kind is the parser's design, not an unhandled instruction, so a
// coverage census must not count them as a gap.
pub const fn is_structural_opcode(raw_type: u8) -> bool {
    is_control_flow_opcode(raw_type)
        || matches!(
            raw_type,
            END_ROUTINE_OPCODE | RANDOM_BLOCK_OPEN | RANDOM_BLOCK_CLOSE | RANDOM_BLOCK_GATED_OPEN
        )
}

pub const fn is_control_flow_opcode(raw_type: u8) -> bool {
    matches!(
        raw_type,
        CONTROL_FLOW_BRANCH_TRUE
            | CONTROL_FLOW_BRANCH_FALSE
            | CONTROL_FLOW_BLOCK_OPEN
            | CONTROL_FLOW_BLOCK_CLOSE
            | CONTROL_FLOW_CONDITION
    )
}

// Opcodes whose stage carries only delay/duration — two dwords, no id/payload dword after them.
// research/xim EffectRoutineParser.kt parseSection2: each of these arms reads nothing past
// delay/duration, so the id-dword gate must not require the +8 slot for them. The id-carrying
// AnimationLock form is not listed: it reads a zero dword, so its stage is three dwords.
pub const fn argless_stage_opcode(raw_type: u8) -> bool {
    matches!(
        raw_type,
        START_ROUTINE_MARKER_OPCODE
            | CASTER_FROZEN_PROXY_OPCODE
            | TARGET_FROZEN_PROXY_OPCODE
            | CASTER_PROXY_END_OPCODE
            | TARGET_PROXY_END_OPCODE
            | MOVEMENT_LOCK_OPCODE
            | FACING_LOCK_OPCODE
            | TARGET_LOOP_LABEL_OPCODE
            | TARGET_LOOP_NEXT_OPCODE
            | ANIMATION_LOCK_MAGIC_OPCODE
            | SHOT_DISSOLVE_OPCODE
            | ADDITIONAL_EFFECT_OPCODE
            | BEARING_SWING_OPCODE
            | BLINK_HOLD_OPCODE
            | ACTOR_COLOUR_RESET_CASTER_OPCODE
            | ACTOR_COLOUR_RESET_TARGET_OPCODE
    )
}

/// The shortest stage `from_stage` can be asked about, and the longest the length field can
/// express: sweeping this range is how a consumer discovers the handled opcode set without
/// restating the match arms.
pub const STAGE_WORDS_RANGE: std::ops::RangeInclusive<usize> = 1..=STAGE_LENGTH_MASK as usize;

/// The additive screen colour stage; see [`StageKind::ScreenColorAdd`].
pub const SCREEN_COLOR_ADD_OPCODE: u8 = 0x72;

/// The whole-frame screen colour stage; see [`StageKind::FrameColorDrive`].
pub const FRAME_COLOR_OPCODE: u8 = 0x51;

/// The stages that start and stop a sound in a slot; see [`StageKind::SceneSound`].
pub const SCENE_SOUND_OPCODE: u8 = 0x8A;
pub const SCENE_SOUND_STOP_OPCODE: u8 = 0x8B;
/// The sound slots of the client. A stage with a slot number outside them does nothing.
pub const SCENE_SOUND_SLOTS: usize = 8;
const SCENE_SOUND_SLOT_OFFSET: usize = 0x20;
const SCENE_SOUND_PAYLOAD_LEN: usize = SCENE_SOUND_SLOT_OFFSET + 4;

/// The stage that ends a camera route; see [`StageKind::CameraRouteEnd`].
pub const CAMERA_ROUTE_END_OPCODE: u8 = 0xB0;

impl StageKind {
    /// Whether the stage's id dword is a [`ScreenColor`].
    pub const fn stages_screen_color(self) -> bool {
        matches!(
            self,
            Self::ScreenColorDrive | Self::ScreenColorAdd | Self::FrameColorDrive
        )
    }

    pub fn from_stage(b: u8, length_words: usize) -> Self {
        match b {
            // Opcodes empirically confirmed against the shipped spell DATs (e.g. Cure = file 0xAF1):
            // 0x02 spawns a particle generator, 0x03 calls a sub-routine, 0x05 plays motion,
            // 0x0B/0x53 play sound on target/caster.
            0x02 => Self::Particle,
            0x03 => Self::SubRoutine,
            // research/XIClient Game/Scheduler/Tags/0x04.cpp HandleTag0x04 - the camera route
            // stage; `id` is the kind 0x06 chunk name in the same file.
            0x04 => Self::CameraRoute,
            CAMERA_ROUTE_END_OPCODE => Self::CameraRouteEnd,
            0x05 => Self::Motion,
            BEARING_SWING_OPCODE => Self::BearingSwing,
            // research/xim EffectRoutineParser.kt parseSection2.
            0x09 => Self::SubRoutineOnTarget,
            0x0A if length_words == SOUND_EMITTER_LENGTH_WORDS => Self::SoundOnCaster,
            0x0A => Self::SubRoutine,
            0x0B => Self::SoundOnTarget,
            0x0C if length_words * 4 >= MODEL_TRANSFORM_PAYLOAD_LEN => Self::ModelTranslation,
            0x0D if length_words * 4 >= MODEL_TRANSFORM_PAYLOAD_LEN => Self::ModelRotation,
            AFTERIMAGE_OPCODE if length_words * 4 >= AFTERIMAGE_PAYLOAD_LEN => {
                Self::AfterimageDrive
            }
            0x0F => Self::ScreenColorDrive,
            SCREEN_COLOR_ADD_OPCODE => Self::ScreenColorAdd,
            FRAME_COLOR_OPCODE => Self::FrameColorDrive,
            0x27 if length_words * 4 >= FOLLOW_POINTS_PAYLOAD_LEN => Self::FollowPoints,
            // research/xim EffectRoutineParser.kt parseSection2 — StopParticleGeneratorRoutine, id =
            // the generator DatId to stop (ROM/0/0.DAT `stbk` stops the cast aura's gn10..gn13).
            0x2D => Self::StopParticle,
            GENERATOR_HAND_OFF_OPCODE if length_words * 4 >= GENERATOR_HAND_OFF_PAYLOAD_LEN => {
                Self::GeneratorHandOff
            }
            CLOCK_GATE_OPCODE if length_words * 4 >= CLOCK_GATE_PAYLOAD_LEN => Self::ClockGate,
            // research/xim EffectRoutineParser.kt parseSection2 - ParticleDampenRoutine:
            // genRef + zero32; the handler force-expires the generator's live particles as
            // well as stopping emission (EffectRoutineInstance.kt handleParticleEffectDampen).
            PARTICLE_DAMPEN_OPCODE => Self::ParticleDampen,
            // research/xim EffectRoutineParser.kt parseSection2 — DamageCallbackRoutine, the stage the
            // damage/battle-message callback is invoked on (EffectRoutineInstance.kt handleDamageCallbackRoutine).
            // Every spell routine tail-calls a `mdam` sub-routine that holds exactly this stage.
            0x2B => Self::DamageCallback,
            // AnimationLock, SE `BondageActor` / `LockCasterMagic`. The first
            // form carries a zero dword after delay/duration; the magic form is argument-less (DAT scan,
            // docs/reference-citation-formats-scheduler-contracts.json). Unverified: that both are one ActionTimer1
            // animation lock, refcounted across overlapping routines.
            ANIMATION_LOCK_OPCODE | ANIMATION_LOCK_MAGIC_OPCODE => Self::AnimationLock,
            TARGET_ANIMATION_LOCK_OPCODE => Self::TargetAnimationLock,
            // research/xim EffectRoutineParser.kt parseSection2 - MovementLockEffect, argument-less.
            MOVEMENT_LOCK_OPCODE => Self::MovementLock,
            // FFXiMain.dll retail-2026-09 dispatch case 45 (jump-table cell RVA 0x5DCD0) holds the
            // actor's orientation for its duration; see `StageKind::HoldRotation`.
            FACING_LOCK_OPCODE => Self::HoldRotation,
            TURN_TOWARD_OPCODE => Self::TurnToward,
            WEAPON_TRACE_OPCODE if length_words * 4 >= WEAPON_TRACE_PAYLOAD_LEN => {
                Self::WeaponTrace(WeaponTraceStage::default())
            }
            TARGET_POINT_HOLD_OPCODE if length_words * 4 >= TARGET_POINT_HOLD_PAYLOAD_LEN => {
                Self::TargetPointHold(TargetPoint::default())
            }
            // research/xim EffectRoutineParser.kt parseSection2 - SetModelVisibilityRoutine:
            // hidden u32, slot u16, ifEngaged u16 after delay/duration; no DatId.
            SET_MODEL_VISIBILITY_OPCODE if length_words * 4 >= SET_MODEL_VISIBILITY_PAYLOAD_LEN => {
                Self::SetModelVisibility
            }
            SET_MODEL_SLOT_HIDE_OPCODE if length_words * 4 >= SET_MODEL_VISIBILITY_PAYLOAD_LEN => {
                Self::SetModelSlotHide
            }
            CASTER_FROZEN_PROXY_OPCODE => Self::PositionProxy {
                side: ProxySide::Caster,
                follows_position: false,
                fixed_height: None,
            },
            TARGET_FROZEN_PROXY_OPCODE => Self::PositionProxy {
                side: ProxySide::Target,
                follows_position: false,
                fixed_height: None,
            },
            CASTER_FOLLOWING_PROXY_OPCODE => Self::PositionProxy {
                side: ProxySide::Caster,
                follows_position: true,
                fixed_height: None,
            },
            TARGET_FOLLOWING_PROXY_OPCODE => Self::PositionProxy {
                side: ProxySide::Target,
                follows_position: true,
                fixed_height: None,
            },
            CASTER_FIXED_HEIGHT_PROXY_OPCODE => Self::PositionProxy {
                side: ProxySide::Caster,
                follows_position: true,
                fixed_height: Some(FixedHeight::default()),
            },
            TARGET_FIXED_HEIGHT_PROXY_OPCODE => Self::PositionProxy {
                side: ProxySide::Target,
                follows_position: true,
                fixed_height: Some(FixedHeight::default()),
            },
            CASTER_PROXY_END_OPCODE => Self::PositionProxyEnd {
                side: ProxySide::Caster,
            },
            TARGET_PROXY_END_OPCODE => Self::PositionProxyEnd {
                side: ProxySide::Target,
            },
            // research/xim EffectRoutineParser.kt parseSection2 - SpellEffect: the +8 u32 is
            // the spell animation index, not a DatId.
            SPELL_EFFECT_OPCODE => Self::SpellEffect,
            // StartRoutineMarker: argument-less; a no-op in the identified binary's dispatcher
            // (docs/reference-citation-formats-scheduler-contracts.json).
            START_ROUTINE_MARKER_OPCODE => Self::StartRoutineMarker,
            ADDITIONAL_EFFECT_OPCODE => Self::AdditionalEffect,
            TARGET_LOOP_LABEL_OPCODE => Self::TargetLoopLabel,
            TARGET_LOOP_NEXT_OPCODE => Self::TargetLoopNext,
            SHOT_DISSOLVE_OPCODE => Self::ShotDissolve,
            // research/xim EffectRoutineParser.kt parseSection2 - FlinchRoutine (SE `GetDamageDirId`
            // picks the dfi/dbi/dfm/dbm front/back clip by hit direction).
            FLINCH_CASTER_OPCODE => Self::FlinchOnCaster,
            FLINCH_TARGET_OPCODE => Self::FlinchOnTarget,
            DEFEND_POSE_CASTER_OPCODE => Self::DefendPoseOnCaster,
            DEFEND_POSE_TARGET_OPCODE => Self::DefendPoseOnTarget,
            // research/xim EffectRoutineParser.kt parseSection2 - TransitionToIdleEffect; the f32 at
            // +8 is the transition time.
            TRANSITION_TO_IDLE_OPCODE => Self::TransitionToIdle,
            // research/xim EffectRoutineParser.kt parseSection2 - ActorFadeRoutine to the RGBA at +8
            // over `duration_frames` (SE `ActorColorDriveTask`).
            ACTOR_FADE_CASTER_OPCODE | ACTOR_FADE_FINISH_CASTER_OPCODE => Self::ActorFadeOnCaster,
            ACTOR_FADE_TARGET_OPCODE | ACTOR_FADE_FINISH_TARGET_OPCODE => Self::ActorFadeOnTarget,
            ACTOR_COLOUR_LOCK_OPCODE => Self::ActorColourLock,
            ACTOR_COLOUR_RESET_CASTER_OPCODE => Self::ActorColourResetCaster,
            ACTOR_COLOUR_RESET_TARGET_OPCODE => Self::ActorColourResetTarget,
            // research/xim EffectRoutineParser.kt parseSection2 - KnockBackEffect (SE tag table);
            // the alternate opcode dispatches the same payload.
            KNOCKBACK_OPCODE | KNOCKBACK_ALT_OPCODE => Self::Knockback,
            // research/xim EffectRoutineParser.kt parseSection2 - StopRoutineEffect: stop the running
            // routine named by `id`. The worm's `ini1` stops `init` and `init` stops `ini1`
            // this way.
            STOP_ROUTINE_OPCODE => Self::StopRoutine,
            STOP_LINKED_ROUTINE_OPCODE => Self::StopLinkedRoutine,
            START_LOOPING_ROUTINE_OPCODE => Self::StartLoopingRoutine,
            ELEVATOR_TRAVEL_OPCODE => Self::ElevatorTravel,
            WEATHER_TABLE_OPCODE if length_words >= WEATHER_TABLE_WORDS => Self::WeatherTable {
                suffixed: false,
                blend: WeatherBlend::default(),
            },
            // research/xim EffectRoutineParser.kt parseSection2 — LinkedEffectRoutine with
            // `blocking = true`: the same sub-routine call as 0x03, except the parent stalls
            // until the child finishes (EffectRoutineInstance.kt createChild `blockers += newSequences`).
            0x3B | 0x3C => Self::BlockingSubRoutine,
            0x53 => Self::SoundOnCaster,
            // The bell note's Sep, sited on the routine's actor like 0x53. The player's
            // bell-sound switch gates it at playback.
            BELL_SOUND_OPCODE => Self::SoundOnCaster,
            // The local-player gate changes who hears this target-sited sound.
            PLAYER_ONLY_SOUND_OPCODE => Self::SoundOnTarget,
            0x60 => Self::SoundNonPositional,
            SCENE_SOUND_OPCODE if length_words * 4 >= SCENE_SOUND_PAYLOAD_LEN => {
                Self::SceneSound { slot: 0 }
            }
            SCENE_SOUND_STOP_OPCODE if length_words * 4 >= SCENE_SOUND_PAYLOAD_LEN => {
                Self::SceneSoundStop { slot: 0 }
            }
            FOOTSTEP_SOUND_OPCODE => Self::FootstepSound,
            // research/xim EffectRoutineParser.kt parseSection2 — a plain LinkedEffectRoutine, the
            // form every melee routine uses (`ati0` links the weapon's `skaz` whoosh, `atk0`
            // the race/face `vatk` grunt).
            0x57 => Self::SubRoutine,
            // research/xim EffectRoutineParser.kt parseSection2 - AdjustAnimationModeRoutine, one opcode
            // per slot; its +8 dword is the variant value, not a DatId.
            ADJUST_ANIM_MODE_BATTLE_OPCODE
            | ADJUST_ANIM_MODE_IDLE_OPCODE
            | ADJUST_ANIM_MODE_WALKING_OPCODE
            | ADJUST_ANIM_MODE_RUNNING_OPCODE => Self::AnimationMode,
            LOCK_LOOK_AT_OPCODE => Self::LockLookAt,
            WEAPON_HOLD_FOR_OPCODE => Self::WeaponHoldFor,
            WEAPON_HOLD_OPCODE => Self::WeaponHold,
            WEAPON_RELEASE_OPCODE => Self::WeaponRelease,
            HAND_ROUTINE_OPCODE => Self::HandRoutine,
            BUSY_FOR_OPCODE => Self::BusyFor,
            BLINK_HOLD_OPCODE => Self::BlinkHold,
            TARGET_BUSY_FOR_OPCODE => Self::TargetBusyFor,
            EVERY_TARGET_BUSY_FOR_OPCODE => Self::EveryTargetBusyFor,
            MOTION_END_HOLD_OPCODE => Self::MotionEndHold,
            ACTOR_CAMERA_OPCODE => Self::ActorCamera,
            ACTOR_ROTATION_OPCODE | ACTOR_ROTATION_ALT_OPCODE
                if length_words * 4 >= ACTOR_ROTATION_PAYLOAD_LEN =>
            {
                Self::ActorRotation
            }
            LOOK_RACE_OPCODE => Self::LookRace,
            LOOK_FIRST_SLOT_OPCODE..=LOOK_LAST_SLOT_OPCODE => Self::LookSlot,
            MODEL_REDIRECT_OPCODE => Self::ModelRedirect,
            POINT_LIGHT_THETA_RAMP_OPCODE if length_words * 4 >= LIGHT_RAMP_PAYLOAD_LEN => {
                Self::PointLightThetaRamp
            }
            POINT_LIGHT_RANGE_RAMP_OPCODE if length_words * 4 >= LIGHT_RAMP_PAYLOAD_LEN => {
                Self::PointLightRangeRamp
            }
            DEATH_MOTION_SCOPE_OPCODE => Self::DeathMotionScope,
            PLATE_REFERENCE_OPCODE => Self::PlateReference,
            OVERLAY_TEXTURE_OPCODE | OVERLAY_TEXTURE_DEFAULT_OPCODE => Self::OverlayTexture,
            OVERLAY_COLOUR_OPCODE => Self::OverlayColour,
            OVERLAY_U_OPCODE | OVERLAY_V_OPCODE => Self::OverlayOffset,
            TARGET_OVERLAY_TEXTURE_OPCODE | TARGET_OVERLAY_TEXTURE_DEFAULT_OPCODE => {
                Self::OverlayTextureOnTarget
            }
            TARGET_OVERLAY_COLOUR_OPCODE => Self::OverlayColourOnTarget,
            TARGET_OVERLAY_U_OPCODE | TARGET_OVERLAY_V_OPCODE => Self::OverlayOffsetOnTarget,
            _ => Self::Unknown,
        }
    }

    /// The kind after its +8 dword, for the kinds that the opcode alone does not settle.
    /// `operand` reads that dword; it is called only for those kinds.
    fn with_operand(self, operand: impl Fn() -> u32) -> Self {
        match self {
            Self::MotionEndHold if operand() == 0 => Self::MotionEndRelease,
            Self::ActorCamera if operand() == 0 => Self::ActorCameraRelease,
            Self::PositionProxy {
                side,
                follows_position,
                fixed_height: Some(_),
            } => Self::PositionProxy {
                side,
                follows_position,
                fixed_height: Some(FixedHeight::new(f32::from_bits(operand()))),
            },
            Self::WeatherTable { blend, .. } => Self::WeatherTable {
                suffixed: operand() == WEATHER_TABLE_SUFFIXED,
                blend,
            },
            kind => kind,
        }
    }

    fn with_weather_blend(self, minutes: impl Fn() -> u32) -> Self {
        match self {
            Self::WeatherTable { suffixed, .. } => Self::WeatherTable {
                suffixed,
                blend: WeatherBlend::new(f32::from_bits(minutes())),
            },
            kind => kind,
        }
    }

    /// The scene sound kinds take their slot from the dword at +0x20.
    fn with_scene_slot(self, slot: impl Fn() -> u32) -> Self {
        let in_range = || {
            u8::try_from(slot())
                .ok()
                .filter(|slot| usize::from(*slot) < SCENE_SOUND_SLOTS)
        };
        match self {
            Self::SceneSound { .. } => {
                in_range().map_or(Self::Unknown, |slot| Self::SceneSound { slot })
            }
            Self::SceneSoundStop { .. } => {
                in_range().map_or(Self::Unknown, |slot| Self::SceneSoundStop { slot })
            }
            kind => kind,
        }
    }

    /// Whether the camera tasks run the stage instead of the routine's own consumers.
    pub const fn is_camera_route(self) -> bool {
        matches!(self, Self::CameraRoute | Self::CameraRouteEnd)
    }

    pub fn is_model_transform(self) -> bool {
        matches!(self, Self::ModelTranslation | Self::ModelRotation)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Scheduler {
    pub name: [u8; 4],
    pub stages: Vec<TimedStage>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimedStage {
    pub frame: u32,
    pub stage: SchedulerStage,
}

/// The four AdjustAnimationModeRoutine opcodes, one per [`AnimModeSlot`] (research/xim
/// EffectRoutineParser.kt parseSection2).
pub const ADJUST_ANIM_MODE_BATTLE_OPCODE: u8 = 0x79;
pub const ADJUST_ANIM_MODE_IDLE_OPCODE: u8 = 0x8C;
pub const ADJUST_ANIM_MODE_WALKING_OPCODE: u8 = 0xA4;
pub const ADJUST_ANIM_MODE_RUNNING_OPCODE: u8 = 0xA5;

/// Starts the `lc??` charge routine named by the actor's ranged Info byte. `calg`, `caso` and
/// `cage` carry it; the stage's +8 dword (decoded into `id`) is the selection mode.
pub const EQUIPMENT_CHARGE_OPCODE: u8 = 0x76;
/// Starts the matching `ls??` release routine; `shlg`, `shso` and `shge` carry it.
pub const EQUIPMENT_RELEASE_OPCODE: u8 = 0x77;

/// Starts the actor's own counter routine for its movement. Every shipped record is the first stage
/// of a `cnt0`, and its operand is 0.
pub const COUNTER_SWING_OPCODE: u8 = 0x5C;

/// Releases one held result number of the action; the +8 dword names its result slot. `sb00` to
/// `sb09` carry it for spikes and `dcnt` for a counter or a retaliation
/// (docs/combat-popup-rule-reference-research-implement-d433-w220-20261227.json). `mprc`, which
/// every chain effect's `main` links, carries it for the additional effect
/// (docs/charts/combat-skillchain-number.md).
pub const RESULT_RELEASE_OPCODE: u8 = 0x71;
/// The [`RESULT_RELEASE_OPCODE`] slot of the additional effect.
pub const RESULT_RELEASE_ADDITIONAL_SLOT: u32 = 1;
/// The [`RESULT_RELEASE_OPCODE`] slot of the spikes block.
pub const RESULT_RELEASE_SPIKES_SLOT: u32 = 2;

/// Which slot an animation-mode opcode switches, or `None` for any other opcode.
pub fn anim_mode_slot_of_opcode(raw_type: u8) -> Option<AnimModeSlot> {
    match raw_type {
        ADJUST_ANIM_MODE_BATTLE_OPCODE => Some(AnimModeSlot::Battle),
        ADJUST_ANIM_MODE_IDLE_OPCODE => Some(AnimModeSlot::Idle),
        ADJUST_ANIM_MODE_WALKING_OPCODE => Some(AnimModeSlot::Walking),
        ADJUST_ANIM_MODE_RUNNING_OPCODE => Some(AnimModeSlot::Running),
        _ => None,
    }
}

pub const NO_LOCAL_DIR: [u8; 4] = [0; 4];

// A stage built in code rather than decoded from a DAT spans no dwords at all, and a length the
// encoding cannot produce (`STAGE_LENGTH_MASK` counts the opcode's own dword) says so.
pub const SYNTHESIZED_STAGE_WORDS: u8 = 0;

/// Turns the first stage of the first [`ADDITIONAL_EFFECT_ROUTINE`] in `schedulers` into the
/// additional-effect stage, as the client does to the global effect directory at startup.
/// Returns whether a stage changed. Run it on ROM/0/0.DAT's schedulers only.
pub fn arm_additional_effect_routine(schedulers: &mut [Scheduler]) -> bool {
    let Some(first) = schedulers
        .iter_mut()
        .find(|s| s.name == ADDITIONAL_EFFECT_ROUTINE)
        .and_then(|s| s.stages.first_mut())
    else {
        return false;
    };
    first.stage.raw_type = ADDITIONAL_EFFECT_OPCODE;
    first.stage.kind = StageKind::AdditionalEffect;
    true
}

/// Scans the stages after a random-block opener for its 0x3E closer. Returns the closer's
/// signed delay, or `None` when the routine ends first.
fn random_block_closer_delay(body: &[u8], mut cursor: usize) -> Option<i16> {
    while cursor + 4 <= body.len() {
        let raw_type = body[cursor];
        let length_words =
            (u16::from_le_bytes([body[cursor + 1], body[cursor + 2]]) & STAGE_LENGTH_MASK) as usize;
        let stage_bytes = length_words.saturating_mul(4);
        if stage_bytes < 4 || cursor + stage_bytes > body.len() {
            return None;
        }
        if raw_type == RANDOM_BLOCK_CLOSE {
            return Some(if stage_bytes >= STAGE_HEADER_LEN {
                i16::from_le_bytes([body[cursor + DELAY_OFFSET], body[cursor + DELAY_OFFSET + 1]])
            } else {
                0
            });
        }
        if raw_type == END_ROUTINE_OPCODE {
            return None;
        }
        cursor += stage_bytes;
    }
    None
}

fn parse_stage_fields(
    body: &[u8],
    cursor: usize,
    stage_bytes: usize,
    raw_type: u8,
    member_of_group: Option<u16>,
    member_gate_bit: Option<u32>,
    local_dir: [u8; 4],
) -> (i16, i16, Option<u32>, SchedulerStage) {
    let length_words = stage_bytes / 4;
    let read_u16 = |off: usize| u16::from_le_bytes([body[cursor + off], body[cursor + off + 1]]);
    let read_u32 = |off: usize| {
        u32::from_le_bytes([
            body[cursor + off],
            body[cursor + off + 1],
            body[cursor + off + 2],
            body[cursor + off + 3],
        ])
    };
    let read_i16 = |off: usize| i16::from_le_bytes([body[cursor + off], body[cursor + off + 1]]);
    // research/xim EffectRoutineParser.kt parseSection2 — ControlFlowBlock is constructed
    // with `delay = 0` whatever the bytes say.
    let delay = match raw_type {
        CONTROL_FLOW_BLOCK_OPEN | CONTROL_FLOW_BLOCK_CLOSE => 0,
        _ => read_i16(DELAY_OFFSET),
    };
    let duration = read_i16(DURATION_OFFSET);
    let has_id = stage_bytes >= STAGE_WITH_ID_LEN;
    // Argument-less opcodes are complete at two dwords; every other opcode needs the
    // +8 id/payload dword present to map, so a short stage of an id opcode stays
    // Unknown rather than misreading a neighbour's bytes as its id. The lift travel
    // stage is the one other id-less opcode with a meaning of its own: eight bytes,
    // delay and duration both the leg length.
    let kind = if has_id || argless_stage_opcode(raw_type) {
        StageKind::from_stage(raw_type, length_words)
    } else if raw_type == ELEVATOR_TRAVEL_OPCODE {
        StageKind::ElevatorTravel
    } else {
        StageKind::Unknown
    };
    let kind = kind
        .with_operand(|| read_u32(ID_OFFSET))
        .with_weather_blend(|| read_u32(WEATHER_TABLE_BLEND_OFFSET))
        .with_scene_slot(|| read_u32(SCENE_SOUND_SLOT_OFFSET))
        .with_record(raw_type, &body[cursor..cursor + stage_bytes]);
    let model_transform = kind.is_model_transform().then(|| {
        let component = |i: usize| f32::from_bits(read_u32(MODEL_TRANSFORM_VECTOR_OFFSET + i * 4));
        ModelTransform {
            final_value: [component(0), component(1), component(2)],
            subchunk: read_u32(MODEL_TRANSFORM_SUBCHUNK_OFFSET),
        }
    });
    let payload = has_id.then(|| {
        [
            body[cursor + ID_OFFSET],
            body[cursor + ID_OFFSET + 1],
            body[cursor + ID_OFFSET + 2],
            body[cursor + ID_OFFSET + 3],
        ]
    });
    let screen_color = payload
        .filter(|_| kind.stages_screen_color())
        .map(|rgba| ScreenColor { rgba });
    let afterimage = Afterimage::of_stage(kind, &body[cursor..]);
    // research/xim EffectRoutineParser.kt parseSection2 - the +8 dword of these
    // kinds is a colour or a transition time, not a DatId.
    let actor_fade = payload.filter(|_| {
        matches!(
            kind,
            StageKind::ActorFadeOnCaster | StageKind::ActorFadeOnTarget
        )
    });
    let idle_transition_time = payload
        .filter(|_| kind == StageKind::TransitionToIdle)
        .map(f32::from_le_bytes);
    let model_visibility = body
        .get(cursor..cursor + stage_bytes)
        .and_then(|record| model_visibility_payload(kind, record));
    let (look, death_motion_file_scope) = look_payload(kind, raw_type, payload);
    let actor_rotation = (kind == StageKind::ActorRotation
        && stage_bytes >= ACTOR_ROTATION_PAYLOAD_LEN)
        .then(|| ActorRotation {
            angles_degrees: [
                f32::from_bits(read_u32(ACTOR_ROTATION_ANGLES_OFFSET)),
                f32::from_bits(read_u32(ACTOR_ROTATION_ANGLES_OFFSET + 4)),
                f32::from_bits(read_u32(ACTOR_ROTATION_ANGLES_OFFSET + 8)),
            ],
            mode: body[cursor + ACTOR_ROTATION_MODE_OFFSET],
        });
    // FFXiMain.dll retail-2026-09 handler RVA 0x5AF2C takes this kind's +8 dword as a float:
    // the turn's per-frame step in degrees, converted by `.rdata 0x32A9F4` before it is stored
    // on the actor. It is payload, not a DatId.
    let turn_toward_step_degrees = (kind == StageKind::TurnToward
        && stage_bytes >= TURN_TOWARD_PAYLOAD_LEN)
        .then(|| f32::from_bits(read_u32(TURN_TOWARD_STEP_OFFSET)));
    let animation_mode = anim_mode_slot_of_opcode(raw_type)
        .filter(|_| kind == StageKind::AnimationMode)
        .map(|slot| AnimationMode {
            slot,
            variant: read_u32(ID_OFFSET),
        });
    // The hold stages read their hand as a signed dword and send 2 and up to the main hand; a negative
    // hand would index outside the pair, so it acts on nothing here. The hand routine takes two words
    // that index a four-entry table, so only 0 and 1 in each name a routine (`HAND_ROUTINE_OPCODE`).
    let hand = match kind {
        StageKind::WeaponHoldFor | StageKind::WeaponHold | StageKind::WeaponRelease => {
            match read_u32(ID_OFFSET) as i32 {
                1 => Some(WeaponHand::Sub),
                n if n >= 0 => Some(WeaponHand::Main),
                _ => None,
            }
            .map(|hand| HandStage {
                hand,
                sheathe: false,
            })
        }
        StageKind::HandRoutine => {
            let sheathe = read_u16(HAND_ROUTINE_SHEATHE_OFFSET);
            let hand = read_u16(HAND_ROUTINE_HAND_OFFSET);
            (sheathe <= 1 && hand <= 1).then_some(HandStage {
                hand: if hand == 0 {
                    WeaponHand::Main
                } else {
                    WeaponHand::Sub
                },
                sheathe: sheathe == 1,
            })
        }
        _ => None,
    };
    // research/xim EffectRoutineParser.kt parseSection2 0x19 - the +8 dword is
    // the spell animation index, not a DatId.
    let spell_effect = payload
        .filter(|_| kind == StageKind::SpellEffect)
        .map(u32::from_le_bytes);
    let light_multiplier = matches!(
        kind,
        StageKind::PointLightThetaRamp | StageKind::PointLightRangeRamp
    )
    .then(|| f32::from_bits(read_u32(LIGHT_RAMP_MULTIPLIER_OFFSET)));
    let clock_window = ClockWindow::of_stage(kind, &body[cursor..]);
    let hand_off_to = (kind == StageKind::GeneratorHandOff)
        .then(|| read_u32(GENERATOR_HAND_OFF_TO_OFFSET).to_le_bytes());
    // research/xim EffectRoutineParser.kt parseSoundEffectEmitter — id(+8),
    // zero32(+12), unused u32(+16), far f32(+20), near f32(+24). A short stage
    // ships no range; Calc3D substitutes the class defaults for a 0.0.
    let sound_range = (stage_bytes >= SOUND_EMITTER_PAYLOAD_LEN
        && matches!(
            kind,
            StageKind::SoundOnCaster | StageKind::SoundOnTarget | StageKind::SoundNonPositional
        ))
    .then(|| {
        (
            f32::from_bits(read_u32(SOUND_FAR_OFFSET)),
            f32::from_bits(read_u32(SOUND_NEAR_OFFSET)),
        )
    });
    let overlay = payload.and_then(|bytes| match kind {
        StageKind::OverlayColour | StageKind::OverlayColourOnTarget => {
            let [b, g, r, a] = bytes;
            Some(OverlayStage::Colour([r, g, b, a]))
        }
        StageKind::OverlayOffset | StageKind::OverlayOffsetOnTarget => Some(OverlayStage::Offset {
            axis: match raw_type {
                OVERLAY_U_OPCODE | TARGET_OVERLAY_U_OPCODE => OverlayAxis::U,
                _ => OverlayAxis::V,
            },
            value: f32::from_le_bytes(bytes),
        }),
        _ => None,
    });
    // Switch-test words are payload, not a DatId.
    let control_flow = (raw_type == CONTROL_FLOW_CONDITION && has_id).then(|| ControlFlowArg {
        op: read_u32(ID_OFFSET),
        operand: (stage_bytes >= CONTROL_FLOW_OPERAND_PAYLOAD_LEN)
            .then(|| read_u32(CONTROL_FLOW_OPERAND_OFFSET)),
    });
    let flinch_duration = match kind {
        StageKind::FlinchOnCaster | StageKind::FlinchOnTarget
            if stage_bytes >= FLINCH_PAYLOAD_LEN =>
        {
            Some(f32::from_bits(read_u32(FLINCH_ANIMATION_DURATION_OFFSET)))
        }
        _ => None,
    };
    let flinch_blend = (matches!(kind, StageKind::FlinchOnCaster | StageKind::FlinchOnTarget)
        && stage_bytes >= FLINCH_PAYLOAD_LEN)
        .then(|| FlinchBlend {
            strength: f32::from_bits(read_u32(FLINCH_STRENGTH_OFFSET)),
            blend_in: f32::from_bits(read_u32(FLINCH_BLEND_IN_OFFSET)),
            side: HitSide::from_wire(read_u32(FLINCH_SIDE_OFFSET)),
        });
    let record = &body[cursor..cursor + stage_bytes];
    let knockback = knockback_payload(kind, record);
    let defend_pose = defend_pose_payload(kind, record);
    // Flinch and knockback payloads are floats/ints from +8 on (research/xim
    // EffectRoutineParser.kt parseSection2), so their id slot is not a DatId either.
    let non_id_payload = matches!(kind, StageKind::WeatherTable { .. })
        || model_transform.is_some()
        || screen_color.is_some()
        || afterimage.is_some()
        || actor_fade.is_some()
        || idle_transition_time.is_some()
        || model_visibility.is_some()
        || look.is_some()
        || death_motion_file_scope.is_some()
        || actor_rotation.is_some()
        || turn_toward_step_degrees.is_some()
        || animation_mode.is_some()
        || control_flow.is_some()
        || overlay.is_some()
        || matches!(
            kind,
            StageKind::FlinchOnCaster
                | StageKind::FlinchOnTarget
                | StageKind::DefendPoseOnCaster
                | StageKind::DefendPoseOnTarget
                | StageKind::Knockback
                | StageKind::PositionProxy { .. }
                | StageKind::TargetPointHold(_)
                | StageKind::SpellEffect
                | StageKind::WeaponHoldFor
                | StageKind::WeaponHold
                | StageKind::WeaponRelease
                | StageKind::HandRoutine
                | StageKind::MotionEndHold
                | StageKind::MotionEndRelease
                | StageKind::ActorCamera
                | StageKind::ActorCameraRelease
                | StageKind::ClockGate
                | StageKind::ActorColourLock
        );
    let id = match payload {
        Some(bytes) if !non_id_payload => bytes,
        _ => NO_STAGE_ID,
    };
    let (max_loops, transition_in, transition_out, motion_clip_range) =
        motion_timing(kind, &body[cursor..cursor + stage_bytes], read_u16);
    let random_gate_bit = if raw_type == RANDOM_BLOCK_OPEN {
        Some(0)
    } else if raw_type == RANDOM_BLOCK_GATED_OPEN {
        Some(if has_id { read_u32(ID_OFFSET) } else { 0 })
    } else if member_of_group.is_some() {
        member_gate_bit
    } else {
        None
    };
    (
        delay,
        duration,
        random_gate_bit,
        SchedulerStage {
            kind,
            raw_type,
            stage_words: length_words as u8,
            delay_frames: delay,
            duration_frames: duration,
            id,
            max_loops,
            transition_in,
            transition_out,
            motion_clip_range,
            follow_points: (kind == StageKind::FollowPoints).then(|| FollowPoints {
                flags: read_u32(FOLLOW_POINTS_FLAGS_OFFSET),
                easing: read_u32(FOLLOW_POINTS_FLAGS_OFFSET + 4),
                rotation: f32::from_bits(read_u32(FOLLOW_POINTS_ROTATION_OFFSET)),
            }),
            model_transform,
            screen_color,
            afterimage,
            actor_fade,
            idle_transition_time,
            flinch_duration,
            flinch_blend,
            knockback,
            defend_pose,
            model_visibility,
            look,
            death_motion_file_scope,
            actor_rotation,
            turn_toward_step_degrees,
            animation_mode,
            overlay,
            hand,
            spell_effect,
            light_multiplier,
            clock_window,
            hand_off_to,
            routine_call: 0,
            sound_range,
            control_flow,
            random_group: member_of_group,
            random_gate_bit,
            local_dir,
        },
    )
}

impl Scheduler {
    pub fn parse(name: [u8; 4], body: &[u8]) -> Result<Self> {
        Self::parse_in_dir(NO_LOCAL_DIR, name, body)
    }

    pub fn parse_in_dir(local_dir: [u8; 4], name: [u8; 4], body: &[u8]) -> Result<Self> {
        if body.len() < SCHEDULER_HEADER_LEN {
            return Err(DatError::TruncatedChunk {
                offset: 0,
                needed: SCHEDULER_HEADER_LEN,
                available: body.len(),
            });
        }
        let mut stages = Vec::new();
        let mut cursor = effect_section_start(body);
        // Walker 0x10057E10 frame accounting: `frame` is the fire frame, `balance` the frames
        // left until the next fire, and `carry` the deficit a negative delay leaves for later
        // delays to absorb.
        let mut frame: i64 = 0;
        let mut balance: i64 = 0;
        let mut carry: i64 = 0;
        let mut open_group: Option<u16> = None;
        let mut block_gate_bit: Option<u32> = None;
        let mut block_frame: u32 = 0;
        let mut next_group: u16 = 0;

        while cursor + 4 <= body.len() {
            let raw_type = body[cursor];
            // research/xim EffectRoutineParser.kt parseSection — opcode(8), unkCombo(16), unk0(8); the
            // stage spans `(unkCombo & 0x1F)` dwords including the opcode dword itself.
            let length_words = (u16::from_le_bytes([body[cursor + 1], body[cursor + 2]])
                & STAGE_LENGTH_MASK) as usize;
            let stage_bytes = length_words.saturating_mul(4);
            if stage_bytes < 4 || cursor + stage_bytes > body.len() {
                break;
            }

            let is_gated_open = raw_type == RANDOM_BLOCK_GATED_OPEN;
            let is_open = raw_type == RANDOM_BLOCK_OPEN || is_gated_open;
            let closes_block = raw_type == RANDOM_BLOCK_CLOSE && open_group.is_some();
            // research/xim EffectRoutineParser.kt parseSection2 — the closer is not a member of the
            // block it ends (`addEffectRoutine` is never called for it), so `open_group` must
            // already be cleared when the stage below is pushed.
            let member_of_group = if raw_type == RANDOM_BLOCK_CLOSE {
                None
            } else {
                open_group
            };
            let member_gate_bit = if raw_type == RANDOM_BLOCK_CLOSE {
                None
            } else {
                block_gate_bit
            };
            if raw_type == RANDOM_BLOCK_CLOSE {
                open_group = None;
                block_gate_bit = None;
            }

            if stage_bytes >= STAGE_HEADER_LEN {
                let opener_closer_delay = if is_open {
                    random_block_closer_delay(body, cursor + stage_bytes)
                } else {
                    None
                };
                let (delay, _duration, random_gate_bit, stage) = parse_stage_fields(
                    body,
                    cursor,
                    stage_bytes,
                    raw_type,
                    member_of_group,
                    member_gate_bit,
                    local_dir,
                );
                let in_block_member = member_of_group.is_some();
                // A random block's opener and members dispatch at the opener's frame. The block
                // charges only the closer delay, added when the opener dispatches; member delays
                // are never charged and the closer is never dispatched.
                if !in_block_member && !closes_block && balance > 0 {
                    frame += balance;
                    balance = 0;
                }
                let stage_frame = if in_block_member || closes_block {
                    block_frame
                } else {
                    frame.clamp(0, i64::from(u32::MAX)) as u32
                };
                stages.push(TimedStage {
                    frame: stage_frame,
                    stage,
                });
                if !in_block_member && !closes_block {
                    let effective_delay = opener_closer_delay
                        .map(i64::from)
                        .unwrap_or(i64::from(delay));
                    balance += effective_delay;
                    if balance != 0 {
                        balance -= carry;
                        carry = (-balance).max(0);
                        balance = balance.max(0);
                    }
                }
                if is_open && opener_closer_delay.is_some() {
                    open_group = Some(next_group);
                    block_gate_bit = random_gate_bit;
                    block_frame = stage_frame;
                    next_group = next_group.saturating_add(1);
                }
            }
            cursor += stage_bytes;
            // EffectRoutineParser.kt parseSection — opcode 0x00 ends the section; section 3 follows it in
            // the same chunk and would otherwise be misread as more effect stages. Section 3 is read
            // by `RoutineActivation` instead.
            if raw_type == END_ROUTINE_OPCODE {
                break;
            }
        }
        Ok(Self { name, stages })
    }

    /// The frame at which this routine's effects end: the max over all stages of
    /// `stage.frame + stage.duration_frames`, a half-open bound. A plain stage ends on its own
    /// fire frame; an AnimationLock keeps holding until `frame + duration_frames`.
    pub fn end_frame(&self) -> u32 {
        Self::end_frame_for(&self.stages)
    }

    /// The same bound over an arbitrary stage list, for hosts that flatten sub-routine calls
    /// into one timeline before measuring it (kuluu-render's ActiveScheduler).
    pub fn end_frame_for(stages: &[TimedStage]) -> u32 {
        stages
            .iter()
            .map(|t| t.frame.saturating_add(t.stage.duration_u32()))
            .max()
            .unwrap_or(0)
    }

    // A routine built out of these is a switch (`daml` picks one hit reaction, `dam0` one
    // additional effect), so inlining it whole would run every branch at once. We do not
    // evaluate the conditions; callers pick the branch.
    pub fn has_control_flow(&self) -> bool {
        self.stages
            .iter()
            .any(|t| is_control_flow_opcode(t.stage.raw_type))
    }

    pub fn sound_events(&self) -> impl Iterator<Item = SoundEvent> + '_ {
        self.stages.iter().filter_map(|t| match t.stage.kind {
            StageKind::SoundOnCaster => Some(SoundEvent {
                frame: t.frame,
                id: t.stage.id,
                on_caster: true,
            }),
            StageKind::SoundOnTarget => Some(SoundEvent {
                frame: t.frame,
                id: t.stage.id,
                on_caster: false,
            }),
            _ => None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundEvent {
    pub frame: u32,
    pub id: [u8; 4],
    pub on_caster: bool,
}

/// The entrance/instance zone pairs whose MAPSCHEDULOR scene keys resolve in
/// the partner zone's model DAT rather than their own: (242, 170) Heavens'
/// Tower -> Full Moon Fountain, (194, 192) Outer Horutoto Ruins -> Inner
/// Horutoto Ruins, (31, 34) Monarch's Linn -> Grand Palace of Hu'Xzoi,
/// (32, 11) Sealion's Den -> Oldton Movalpolos, (32, 8) Sealion's Den ->
/// Boneyard Gully. Hand-built; unverified: the client's loader rule for the partner fallback is
/// unknown, and these five are the observed clean instance/entrance cases.
const ZONE_SCENE_PARTNERS: [(u16, u16); 5] = [(242, 170), (194, 192), (31, 34), (32, 11), (32, 8)];

/// The handful of non-model files that carry MAPSCHEDULOR scene keys no
/// per-zone slot owns: the Spire of Holla/Dem/Mea, Sealion's Den and Al'Taieu
/// scene families (`sc11..sc41` / `kc51..kc54` / `kci1..kci4`), file ids 641
/// (ROM/3/48.DAT), 30705 (ROM/123/85.DAT), 57075 (ROM/213/92.DAT), 57082
/// (ROM/216/12.DAT), 57204 (ROM/241/3.DAT). Hand-built; unverified: the client's loader rule
/// for these is unknown. `zz-walk-errors` re-checks that all five walk clean.
pub const NON_MODEL_SCENE_CARRIERS: [u32; 5] = [641, 30705, 57075, 57082, 57204];

/// Resolve a MAPSCHEDULOR key (the `ffxi_event::vm` scene opcode) to the DAT file
/// that carries its routine, following a per-zone rule seen in the DATs (unverified as the client's loader
/// rule): the routine lives in the
/// CURRENT zone's own model DAT (already loaded for rendering via
/// [`zone_dat::zone_id_to_mzb_file_id`]); on a miss, the entrance/instance partner
/// zone's model DAT; on a further miss, the non-model scene carriers. Returns the
/// file id, or `None` when no candidate file carries the key. The host arms the
/// WAITMAPSCHEDULOR hold from the file the key resolved in; the renderer plays
/// it from the same file.
///
/// Memoized per process: the result is a pure function of the install's DATs,
/// while deriving it costs up to eight full DAT reads plus parses per call (the
/// zone's model DAT is a large MZB file) on every MAPSCHEDULOR cue. One install
/// per process (the renderer and the session are separate processes, each with
/// its own memo), so the memo keys on (zone, key) alone. An overlay swap changes
/// which file a resolve reads, so [`DatRoot::set_overlays`] clears it.
pub fn zone_scene_file_id(root: &DatRoot, zone: u16, key: [u8; 4]) -> Option<u32> {
    let cache = ZONE_SCENE_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&hit) = cache.get(&(zone, key)) {
        return hit;
    }
    drop(cache);
    let resolved = zone_scene_file_id_uncached(root, zone, key);
    #[cfg(test)]
    {
        *ZONE_SCENE_RESOLVE_COUNTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry((zone, key))
            .or_insert(0) += 1;
    }
    ZONE_SCENE_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert((zone, key), resolved);
    resolved
}

/// Process-local memo for [`zone_scene_file_id`]; see its doc for the keying
/// and invalidation rules.
type ZoneSceneMemo = std::collections::HashMap<(u16, [u8; 4]), Option<u32>>;
static ZONE_SCENE_CACHE: std::sync::LazyLock<std::sync::Mutex<ZoneSceneMemo>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(ZoneSceneMemo::new()));

/// Drop the [`zone_scene_file_id`] memo: called from `DatRoot::set_overlays`,
/// because the swap changes which file a later resolve reads. A lookup racing
/// the swap may re-memoize a pre-swap result until the next swap; the memo
/// holds only MAPSCHEDULOR answers, so the exposure is one stale zone-scene file id.
pub(crate) fn clear_zone_scene_cache() {
    ZONE_SCENE_CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}

/// Per-(zone, key) count of full resolves, test-only: a monotonic observation
/// point the memoization test reads, immune to parallel memo clears.
#[cfg(test)]
type ZoneSceneResolveCounts = std::collections::HashMap<(u16, [u8; 4]), u64>;
#[cfg(test)]
static ZONE_SCENE_RESOLVE_COUNTS: std::sync::LazyLock<std::sync::Mutex<ZoneSceneResolveCounts>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(ZoneSceneResolveCounts::new()));

#[cfg(test)]
fn zone_scene_resolve_count(zone: u16, key: [u8; 4]) -> u64 {
    ZONE_SCENE_RESOLVE_COUNTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&(zone, key))
        .copied()
        .unwrap_or(0)
}

fn zone_scene_file_id_uncached(root: &DatRoot, zone: u16, key: [u8; 4]) -> Option<u32> {
    if let Some(file) = crate::zone_dat::zone_id_to_mzb_file_id(zone) {
        if scheduler_key_in_file(root, file, key) {
            return Some(file);
        }
    }
    for &(scene_zone, partner) in &ZONE_SCENE_PARTNERS {
        if scene_zone != zone {
            continue;
        }
        if let Some(file) = crate::zone_dat::zone_id_to_mzb_file_id(partner) {
            if scheduler_key_in_file(root, file, key) {
                return Some(file);
            }
        }
    }
    NON_MODEL_SCENE_CARRIERS
        .iter()
        .copied()
        .find(|&file| scheduler_key_in_file(root, file, key))
}

/// True when `key` names a cleanly-parsed scheduler chunk in DAT file `file_id` —
/// the same set the renderer's action cache can play (a broken chunk resolves to
/// nothing, so a miss here is a miss there too).
fn scheduler_key_in_file(root: &DatRoot, file_id: u32, key: [u8; 4]) -> bool {
    let loc = match root.resolve(file_id) {
        Ok(loc) => loc,
        Err(_) => return false,
    };
    let bytes = match std::fs::read(loc.path_under(root)) {
        Ok(bytes) => bytes,
        Err(_) => return false,
    };
    crate::resource_dir::ResourceDir::from_bytes(bytes)
        .collect_schedulers()
        .iter()
        .any(|s| s.name == key)
}

// The camera route names in the title-screen scene DAT (ROM/0/23.DAT, magic `titl`)
// run two lowercase hex digits plus a two-digit decimal index
// (research/cexi-docs/dats/ROM_0_23.md node naming conventions).
const ROUTE_NAME_HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
/// Two hex digits of the zone id fit this bound.
const ROUTE_NAME_ZONE_MAX: u16 = 0xFF;
/// A two-digit decimal index fits this bound.
const ROUTE_NAME_INDEX_MAX: u8 = 99;
/// The zone id's upper or lower hex digit.
const ROUTE_NAME_NIBBLE: u16 = 0xF;

/// The zone-coded camera route name in the title-screen scene DAT (ROM/0/23.DAT):
/// `zone_id` as two lowercase hex digits followed by a two-digit decimal `index`
/// (research/cexi-docs/dats/ROM_0_23.md).
pub fn zone_camera_route_name(zone_id: u16, index: u8) -> [u8; 4] {
    debug_assert!(zone_id <= ROUTE_NAME_ZONE_MAX && index <= ROUTE_NAME_INDEX_MAX);
    let mut name = [0u8; 4];
    name[0] = ROUTE_NAME_HEX_DIGITS[(zone_id >> 4 & ROUTE_NAME_NIBBLE) as usize];
    name[1] = ROUTE_NAME_HEX_DIGITS[(zone_id & ROUTE_NAME_NIBBLE) as usize];
    name[2] = b'0' + index / 10;
    name[3] = b'0' + index % 10;
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_proxy_stages_name_their_side_and_whether_they_follow() {
        let proxy = |side, follows_position| StageKind::PositionProxy {
            side,
            follows_position,
            fixed_height: None,
        };
        let end = |side| StageKind::PositionProxyEnd { side };
        let cases = [
            (0x15, 2, proxy(ProxySide::Caster, false)),
            (0x16, 2, proxy(ProxySide::Target, false)),
            (0x17, 2, end(ProxySide::Caster)),
            (0x18, 2, end(ProxySide::Target)),
            (0x22, 3, proxy(ProxySide::Caster, true)),
            (0x23, 3, proxy(ProxySide::Target, true)),
        ];
        for (opcode, words, kind) in cases {
            assert_eq!(StageKind::from_stage(opcode, words), kind, "{opcode:#04x}");
            // A two-word stage reaches `from_stage` only through the argument-less gate.
            assert!(words > 2 || argless_stage_opcode(opcode), "{opcode:#04x}");
        }
    }

    #[test]
    fn motion_payload_recovers_loop_and_transition() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        // 40-byte (10-word) motion opcode: header, delay, duration, id, then the 0x05 tail.
        body.extend_from_slice(&[0x05, 0x0A, 0, 0]); // opcode, length=10 words
        body.extend_from_slice(&0u16.to_le_bytes()); // +4 delay
        body.extend_from_slice(&64u16.to_le_bytes()); // +6 duration
        body.extend_from_slice(b"mae0"); // +8 id
        body.extend_from_slice(&0u32.to_le_bytes()); // +12 zero32
        body.extend_from_slice(&1.0f32.to_le_bytes()); // +16 float
        body.extend_from_slice(&1.0f32.to_le_bytes()); // +20 float
        body.extend_from_slice(&8u16.to_le_bytes()); // +24 transitionIn
        body.extend_from_slice(&0u16.to_le_bytes()); // +26 zero
        body.extend_from_slice(&12u16.to_le_bytes()); // +28 transitionOut
        body.extend_from_slice(&3u16.to_le_bytes()); // +30 maxLoop
        body.extend_from_slice(&0u32.to_le_bytes()); // +32 unk0
        body.extend_from_slice(&0u32.to_le_bytes()); // +36 unk1

        let s = Scheduler::parse(*b"mae0", &body).unwrap();
        assert_eq!(s.stages.len(), 1);
        let st = s.stages[0].stage;
        assert_eq!(st.kind, StageKind::Motion);
        assert_eq!(&st.id, b"mae0");
        assert_eq!(st.transition_in, 8);
        assert_eq!(st.transition_out, 12);
        assert_eq!(st.max_loops, 3);
    }

    #[test]
    fn short_motion_stage_has_zero_tail() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[0x05, 0x03, 0, 0]);
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&20u16.to_le_bytes());
        body.extend_from_slice(b"mot0");
        let s = Scheduler::parse(*b"sdam", &body).unwrap();
        let st = s.stages[0].stage;
        assert_eq!(st.max_loops, 0);
        assert_eq!(st.transition_in, 0);
        assert_eq!(st.transition_out, 0);
    }

    // research/xim EffectRoutineParser.kt parseFlinchEffect: the flinch payload is
    // f32, f32, u32, f32, f32 animationDuration, u32, u32 after delay/duration - a 9-dword
    // stage. The bytes mirror Rarab's `damg` flinch (ROM/4/109.DAT): delay 2, duration 10.0.
    #[test]
    fn flinch_stage_captures_animation_duration_at_offset_24() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        for op in [FLINCH_CASTER_OPCODE, FLINCH_TARGET_OPCODE] {
            body.extend_from_slice(&[op, FLINCH_STAGE_WORDS, 0, 0]);
            body.extend_from_slice(&2u16.to_le_bytes());
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(&0.75f32.to_le_bytes());
            body.extend_from_slice(&1.0f32.to_le_bytes());
            body.extend_from_slice(&2u32.to_le_bytes());
            body.extend_from_slice(&3.0f32.to_le_bytes());
            body.extend_from_slice(&10.0f32.to_le_bytes());
            body.extend_from_slice(&0u32.to_le_bytes());
            body.extend_from_slice(&0u32.to_le_bytes());
        }

        let s = Scheduler::parse(*b"damg", &body).unwrap();
        assert_eq!(s.stages.len(), 2);
        for (i, want_kind) in [StageKind::FlinchOnCaster, StageKind::FlinchOnTarget]
            .into_iter()
            .enumerate()
        {
            let st = s.stages[i].stage;
            assert_eq!(st.kind, want_kind, "opcode of stage {i}");
            assert_eq!(st.max_loops, 2);
            assert_eq!(st.flinch_duration, Some(10.0), "animationDuration at +24");
            assert_eq!(
                st.flinch_blend,
                Some(FlinchBlend {
                    strength: 0.75,
                    blend_in: 3.0,
                    side: HitSide::BySource,
                })
            );
            assert_eq!(&st.id, &[0; 4]);
        }
    }

    #[test]
    fn a_flinch_stage_reads_its_authored_side() {
        for (wire, side) in [
            (0u32, HitSide::BySource),
            (1, HitSide::Front),
            (2, HitSide::Back),
        ] {
            let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
            body.extend(timed_stage_bytes(
                FLINCH_TARGET_OPCODE,
                FLINCH_STAGE_WORDS,
                2,
                0,
            ));
            body.extend_from_slice(&1.0f32.to_le_bytes());
            body.extend_from_slice(&1.0f32.to_le_bytes());
            body.extend_from_slice(&1u32.to_le_bytes());
            body.extend_from_slice(&3.0f32.to_le_bytes());
            body.extend_from_slice(&10.0f32.to_le_bytes());
            body.extend_from_slice(&wire.to_le_bytes());
            body.extend_from_slice(&0u32.to_le_bytes());

            let stage = Scheduler::parse(*b"damg", &body).unwrap().stages[0].stage;
            assert_eq!(stage.flinch_blend.map(|blend| blend.side), Some(side));
        }
    }

    /// Stone III authors the front on its target and Aspir the back.
    #[test]
    fn installed_spells_author_their_flinch_side() {
        const STONE_III_FILE: u32 = 2961;
        const ASPIR_FILE: u32 = 3047;
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        for (file, routine, side) in [
            (STONE_III_FILE, b"main", HitSide::Front),
            (ASPIR_FILE, b"tgt0", HitSide::Back),
        ] {
            let loc = root.resolve(file).expect("the spell file resolves");
            let bytes = std::fs::read(loc.path_under(&root)).expect("the spell file reads");
            let sides: Vec<HitSide> = crate::resource_dir::ResourceDir::from_bytes(bytes)
                .collect_schedulers()
                .iter()
                .filter(|s| &s.name == routine)
                .flat_map(|s| &s.stages)
                .filter_map(|t| t.stage.flinch_blend.map(|blend| blend.side))
                .collect();
            assert!(!sides.is_empty(), "file {file}");
            assert!(sides.iter().all(|s| *s == side), "file {file}: {sides:?}");
        }
    }

    // The bytes mirror the HumeM `gur1` (guard pose, delay 2) and `pary` (parry pose) stages:
    // f32 1.0, i16 4, u16 pose selector, f32 1.0, f32 16.0, u32 0.
    #[test]
    fn defend_pose_stage_reads_its_motion_and_animation_duration() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        let cases = [
            (
                DEFEND_POSE_CASTER_OPCODE,
                0u16,
                StageKind::DefendPoseOnCaster,
                DefendMotion::Guard,
            ),
            (
                DEFEND_POSE_TARGET_OPCODE,
                1u16,
                StageKind::DefendPoseOnTarget,
                DefendMotion::Parry,
            ),
        ];
        for (op, selector, _, _) in cases {
            body.extend_from_slice(&[op, 7, 0, 0]);
            body.extend_from_slice(&2u16.to_le_bytes());
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(&1.0f32.to_le_bytes());
            body.extend_from_slice(&4i16.to_le_bytes());
            body.extend_from_slice(&selector.to_le_bytes());
            body.extend_from_slice(&1.0f32.to_le_bytes());
            body.extend_from_slice(&16.0f32.to_le_bytes());
            body.extend_from_slice(&0u32.to_le_bytes());
        }

        let s = Scheduler::parse(*b"gur1", &body).unwrap();
        assert_eq!(s.stages.len(), 2);
        for (i, (_, _, kind, motion)) in cases.into_iter().enumerate() {
            let st = s.stages[i].stage;
            assert_eq!(st.kind, kind, "opcode of stage {i}");
            assert_eq!(st.max_loops, 4);
            assert_eq!(
                st.defend_pose,
                Some(DefendPose {
                    motion,
                    blend_in: 1.0,
                    animation_duration: 16.0
                })
            );
            assert_eq!(st.id, NO_STAGE_ID, "the +8 float is not a DatId");
        }
    }

    /// A flinch stage shorter than the full payload carries no animationDuration: the
    /// consumer falls back to its default transitions rather than reading past the stage.
    #[test]
    fn short_flinch_stage_has_no_animation_duration() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[FLINCH_CASTER_OPCODE, ARGLESS_STAGE_WORDS + 1, 0, 0]);
        body.extend_from_slice(&2u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&[0u8; 4]);

        let s = Scheduler::parse(*b"damg", &body).unwrap();
        assert_eq!(s.stages[0].stage.kind, StageKind::FlinchOnCaster);
        assert_eq!(s.stages[0].stage.flinch_duration, None);
    }

    #[test]
    fn parses_motion_then_sound_caster() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];

        body.extend_from_slice(&[0x05, 0x03, 0, 0]);
        body.extend_from_slice(&30u16.to_le_bytes());
        body.extend_from_slice(&20u16.to_le_bytes());
        body.extend_from_slice(b"mot0");

        body.extend_from_slice(&[0x53, 0x03, 0, 0]);
        body.extend_from_slice(&15u16.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(b"snd0");

        let s = Scheduler::parse(*b"sdam", &body).unwrap();
        assert_eq!(s.stages.len(), 2);
        assert_eq!(s.stages[0].stage.kind, StageKind::Motion);
        assert_eq!(
            s.stages[0].frame, 0,
            "first stage fires at 0 despite its own delay"
        );
        assert_eq!(s.stages[0].stage.delay_frames, 30);
        assert_eq!(s.stages[1].stage.kind, StageKind::SoundOnCaster);
        assert_eq!(
            s.stages[1].frame, 30,
            "second stage fires after the first stage's delay"
        );
        assert_eq!(&s.stages[1].stage.id, b"snd0");

        let snd: Vec<_> = s.sound_events().collect();
        assert_eq!(snd.len(), 1);
        assert!(snd[0].on_caster);
        assert_eq!(snd[0].frame, 30);
    }

    #[test]
    fn a_scene_sound_stage_reads_its_slot_and_refuses_a_ninth() {
        let kind_of = |op: u8, words: u8, slot: u32| {
            let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
            body.extend_from_slice(&[op, words, 0, 0, 0, 0, 0, 0]);
            body.extend_from_slice(b"6040");
            body.extend_from_slice(&[0; 20]);
            if words > 8 {
                body.extend_from_slice(&slot.to_le_bytes());
            }
            let s = Scheduler::parse(*b"6040", &body).unwrap();
            assert_eq!(&s.stages[0].stage.id, b"6040");
            s.stages[0].stage.kind
        };
        for slot in 0..SCENE_SOUND_SLOTS as u8 {
            let word = u32::from(slot);
            assert_eq!(
                kind_of(SCENE_SOUND_OPCODE, 9, word),
                StageKind::SceneSound { slot }
            );
            assert_eq!(
                kind_of(SCENE_SOUND_STOP_OPCODE, 9, word),
                StageKind::SceneSoundStop { slot }
            );
        }
        for op in [SCENE_SOUND_OPCODE, SCENE_SOUND_STOP_OPCODE] {
            assert_eq!(kind_of(op, 9, SCENE_SOUND_SLOTS as u32), StageKind::Unknown);
            assert_eq!(kind_of(op, 9, u32::MAX), StageKind::Unknown);
            assert_eq!(kind_of(op, 8, 0), StageKind::Unknown);
        }
    }

    #[test]
    fn a_camera_route_end_names_the_route_it_ends() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        for (op, delay) in [(0x04u8, 40u16), (CAMERA_ROUTE_END_OPCODE, 0)] {
            body.extend_from_slice(&[op, 0x06, 0, 0]);
            body.extend_from_slice(&delay.to_le_bytes());
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(b"rm00");
            body.extend_from_slice(&[0; 12]);
        }
        let s = Scheduler::parse(*b"kc00", &body).unwrap();
        let read: Vec<_> = s
            .stages
            .iter()
            .map(|t| (t.stage.kind, t.stage.id, t.frame))
            .collect();
        assert_eq!(
            read,
            [
                (StageKind::CameraRoute, *b"rm00", 0),
                (StageKind::CameraRouteEnd, *b"rm00", 40),
            ]
        );
        assert!(s.stages.iter().all(|t| t.stage.kind.is_camera_route()));
    }

    #[test]
    fn player_only_sound_is_target_sited_and_global_sound_is_dry() {
        for (op, expected) in [
            (PLAYER_ONLY_SOUND_OPCODE, StageKind::SoundOnTarget),
            (0x60, StageKind::SoundNonPositional),
        ] {
            let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
            body.extend_from_slice(&[op, 0x08, 0, 0]);
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(b"4063");
            body.extend(std::iter::repeat_n(0u8, 20));

            let s = Scheduler::parse(*b"main", &body).unwrap();
            assert_eq!(s.stages[0].stage.kind, expected, "opcode {op:#04X}");
            assert_eq!(s.stages[0].stage.raw_type, op, "raw opcode is preserved");
            assert_eq!(&s.stages[0].stage.id, b"4063");
        }
    }

    #[test]
    fn opcode_ae_selects_a_weather_table_and_states_its_blend() {
        const BLEND_MINUTES: f32 = 30.0;
        for (table, suffixed) in [(0u32, false), (1, true), (2, false)] {
            let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
            body.extend_from_slice(&[WEATHER_TABLE_OPCODE, 0x04, 0, 0]);
            body.extend_from_slice(&[0; 4]);
            body.extend_from_slice(&table.to_le_bytes());
            body.extend_from_slice(&BLEND_MINUTES.to_le_bytes());
            let s = Scheduler::parse(*b"evst", &body).unwrap();
            assert_eq!(
                s.stages[0].stage.kind,
                StageKind::WeatherTable {
                    suffixed,
                    blend: WeatherBlend::new(BLEND_MINUTES),
                },
                "table word {table}"
            );
            assert_eq!(s.stages[0].stage.id, NO_STAGE_ID);
        }
    }

    /// The seven zone DATs that ship the stage, with whether the open door selects the suffixed
    /// table. Zone 59 alone selects it on the closed door.
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the zone DATs of zones 58, 59 and 73-77"]
    fn the_weather_doors_of_seven_zones_select_their_tables() {
        const ZONES: [(&str, [u8; 4], bool); 7] = [
            ("ROM4/0/11.DAT", *b"_1m6", true),
            ("ROM4/0/12.DAT", *b"_1n6", false),
            ("ROM4/0/26.DAT", *b"_21j", true),
            ("ROM4/0/27.DAT", *b"_22j", true),
            ("ROM4/0/28.DAT", *b"_23y", true),
            ("ROM4/0/29.DAT", *b"_24y", true),
            ("ROM4/0/30.DAT", *b"_k5y", true),
        ];
        fn find<'a>(
            node: &'a crate::chunk::ChunkNode<'a>,
            name: [u8; 4],
        ) -> Option<&'a crate::chunk::ChunkNode<'a>> {
            node.children.iter().find_map(|child| {
                if child.chunk.name == name {
                    Some(child)
                } else {
                    find(child, name)
                }
            })
        }
        let root =
            std::path::PathBuf::from(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"));
        for (path, door, open_suffixed) in ZONES {
            let bytes = std::fs::read(root.join(path)).expect("read zone DAT");
            let tree = crate::chunk::walk_tree(&bytes);
            let dir = find(&tree, door).unwrap_or_else(|| panic!("{path} holds its door"));
            for (routine, suffixed) in [
                (*b"evst", open_suffixed),
                (*b"ints", open_suffixed),
                (*b"eved", !open_suffixed),
                (*b"inte", !open_suffixed),
            ] {
                let chunk = dir
                    .children
                    .iter()
                    .find(|c| c.chunk.name == routine)
                    .expect("door routine");
                let parsed = Scheduler::parse(routine, chunk.chunk.data).unwrap();
                let selected: Vec<bool> = parsed
                    .stages
                    .iter()
                    .filter_map(|t| match t.stage.kind {
                        StageKind::WeatherTable { suffixed, .. } => Some(suffixed),
                        _ => None,
                    })
                    .collect();
                assert_eq!(selected, [suffixed], "{path} {routine:?}");
            }
        }
    }

    #[test]
    fn opcode_1d_is_the_lift_travel_stage() {
        const TRAVEL_FRAMES: u16 = 480;
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[ELEVATOR_TRAVEL_OPCODE, 0x02, 0, 0]);
        body.extend_from_slice(&TRAVEL_FRAMES.to_le_bytes());
        body.extend_from_slice(&TRAVEL_FRAMES.to_le_bytes());
        let s = Scheduler::parse(*b"mv01", &body).unwrap();
        assert_eq!(s.stages[0].stage.kind, StageKind::ElevatorTravel);
        assert_eq!(s.stages[0].stage.duration_frames, TRAVEL_FRAMES as i16);
    }

    // Boost's effect DAT (ROM/16/0.DAT) plays its caster sound via opcode 0x0A with
    // length_words 8 (32-byte stage); a 0x0A of any other length is a sub-routine link.
    #[test]
    fn opcode_0a_len8_is_sound_else_subroutine() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        // 0x0A, length 8 words (32 bytes): a caster sound emitter.
        body.extend_from_slice(&[0x0A, 0x08, 0, 0]);
        body.extend_from_slice(&0u16.to_le_bytes()); // +4 delay
        body.extend_from_slice(&0u16.to_le_bytes()); // +6 duration
        body.extend_from_slice(b"7047"); // +8 id -> se_id 7047
        body.extend(std::iter::repeat_n(0u8, 20)); // pad to 32 bytes
                                                   // 0x0A, length 3 words (12 bytes): a sub-routine link, not a sound.
        body.extend_from_slice(&[0x0A, 0x03, 0, 0]);
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(b"sub0");

        let s = Scheduler::parse(*b"main", &body).unwrap();
        assert_eq!(s.stages[0].stage.kind, StageKind::SoundOnCaster);
        assert_eq!(&s.stages[0].stage.id, b"7047");
        assert_eq!(s.stages[1].stage.kind, StageKind::SubRoutine);
    }

    /// A lone Motion stage with a large delay (the emote-DAT shape, e.g. HumeM
    /// bow = `Motion delay=152`) fires at frame 0 — the delay only pads the
    /// routine tail (research/xim EffectRoutineInstance.kt runEffects).
    #[test]
    fn lone_delayed_motion_fires_immediately() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[0x05, 0x03, 0, 0]);
        body.extend_from_slice(&152u16.to_le_bytes());
        body.extend_from_slice(&152u16.to_le_bytes());
        body.extend_from_slice(b"bow?");
        let s = Scheduler::parse(*b"em00", &body).unwrap();
        assert_eq!(s.stages[0].frame, 0);
        assert_eq!(s.stages[0].stage.duration_frames, 152);
    }

    // ROM/0/0.DAT `proc`: one 0x01 stage, then the end stage. Arming turns that first stage
    // into the additional-effect stage and leaves other routines alone.
    #[test]
    fn arming_turns_the_global_proc_start_into_the_additional_effect_stage() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[START_ROUTINE_MARKER_OPCODE, 0x02, 0, 0, 0, 0, 0, 0]);
        body.extend_from_slice(&[END_ROUTINE_OPCODE, 0x02, 0, 0, 0, 0, 0, 0]);
        let other = Scheduler::parse(*b"mdam", &body).unwrap();
        let proc = Scheduler::parse(ADDITIONAL_EFFECT_ROUTINE, &body).unwrap();
        assert_eq!(proc.stages[0].stage.kind, StageKind::StartRoutineMarker);
        let mut schedulers = vec![other, proc];

        assert!(arm_additional_effect_routine(&mut schedulers));
        let armed = &schedulers[1].stages[0].stage;
        assert_eq!(armed.kind, StageKind::AdditionalEffect);
        assert_eq!(armed.raw_type, ADDITIONAL_EFFECT_OPCODE);
        assert_eq!(
            schedulers[0].stages[0].stage.kind,
            StageKind::StartRoutineMarker
        );
        assert!(!arm_additional_effect_routine(&mut schedulers[..1]));
    }

    #[test]
    fn opcode_0x80_stage_is_the_additional_effect_stage() {
        assert_eq!(
            StageKind::from_stage(ADDITIONAL_EFFECT_OPCODE, 2),
            StageKind::AdditionalEffect
        );
        assert!(argless_stage_opcode(ADDITIONAL_EFFECT_OPCODE));
    }

    #[test]
    fn opcode_3c_is_blocking_subroutine_and_2d_is_stop_particle() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[0x3C, 0x04, 0, 0]);
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(b"shbk");
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&[0x3B, 0x04, 0, 0]);
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(b"wash");
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&[0x2D, 0x04, 0, 0]);
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(b"gn13");
        body.extend_from_slice(&0u32.to_le_bytes());

        let s = Scheduler::parse(*b"main", &body).unwrap();
        assert_eq!(s.stages[0].stage.kind, StageKind::BlockingSubRoutine);
        assert_eq!(&s.stages[0].stage.id, b"shbk");
        assert_eq!(s.stages[1].stage.kind, StageKind::BlockingSubRoutine);
        assert_eq!(&s.stages[1].stage.id, b"wash");
        assert_eq!(s.stages[2].stage.kind, StageKind::StopParticle);
        assert_eq!(&s.stages[2].stage.id, b"gn13");
    }

    // Retail-byte guard (skips without an install): Poison's effect DAT links the caster's
    // cast-complete routine with 0x3C, and the global system-effect dir stops the cast aura's
    // four generators with 0x2D. Both were dropped as Unknown before kuluu-ky8c.
    #[test]
    fn real_dat_spell_main_links_caster_finish_routine() {
        const POISON_FILE: u32 = 3020;
        const GLOBAL_EFFECT_DIR_FILE: u32 = 0;
        const BLOCKING_LINK_OPCODE: u8 = 0x3C;

        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let read = |id: u32| -> Option<Vec<u8>> {
            let loc = root.resolve(id).ok()?;
            std::fs::read(loc.path_under(&root)).ok()
        };
        let Some(poison) = read(POISON_FILE) else {
            return;
        };
        let scheds = |bytes: &[u8]| -> Vec<Scheduler> {
            crate::resource_dir::ResourceDir::from_bytes(bytes.to_vec()).collect_schedulers()
        };
        let main = scheds(&poison)
            .into_iter()
            .find(|s| &s.name == b"main")
            .expect("poison DAT has a main routine");
        let link = main
            .stages
            .iter()
            .find(|t| t.stage.raw_type == BLOCKING_LINK_OPCODE)
            .expect("main links a caster routine with 0x3C");
        assert_eq!(link.stage.kind, StageKind::BlockingSubRoutine);
        assert_eq!(&link.stage.id, b"shbk");

        let Some(global) = read(GLOBAL_EFFECT_DIR_FILE) else {
            return;
        };
        let stbk = scheds(&global)
            .into_iter()
            .find(|s| &s.name == b"stbk")
            .expect("global effect dir has the stbk stop routine");
        let stopped: Vec<[u8; 4]> = stbk
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::StopParticle)
            .map(|t| t.stage.id)
            .collect();
        for gen_id in [b"gn10", b"gn11", b"gn12", b"gn13"] {
            assert!(
                stopped.contains(gen_id),
                "stbk stops {}",
                String::from_utf8_lossy(gen_id)
            );
        }
    }

    // research/xim EffectRoutineParser.kt parseSection2 (0x2B DamageCallbackRoutine) and :270-274
    // (0x3B/0x3C LinkedEffectRoutine with blocking = true, unlike the 0x03 link).
    #[test]
    fn damage_callback_and_blocking_subroutine_opcodes() {
        assert_eq!(StageKind::from_stage(0x2B, 3), StageKind::DamageCallback);
        assert_eq!(
            StageKind::from_stage(0x3C, 4),
            StageKind::BlockingSubRoutine
        );
        assert_eq!(
            StageKind::from_stage(0x3B, 4),
            StageKind::BlockingSubRoutine
        );
        assert_eq!(StageKind::from_stage(0x03, 3), StageKind::SubRoutine);
        assert_ne!(
            StageKind::from_stage(0x3C, 4),
            StageKind::from_stage(0x03, 3)
        );
    }

    // Retail-byte guard (skips without an install): the global effect dir's `mdam` routine —
    // the sub-routine every spell's target routine tail-calls — IS the damage callback, a
    // single 0x2B stage. It decoded as Unknown before kuluu-k6tz.
    /// The Venture Roll event plays `m<face><total>` from the dice file on the
    /// local player, `m<face>12` for a bust, and `qstc` for a win.
    #[test]
    fn real_dat_venture_roll_dice_and_fanfare_routines_resolve() {
        const DICE_FILE: u32 = 56685 + 60;
        const FANFARE_FILE: u32 = 30704 + 201;
        const HIGHEST_FACE: u32 = 6;
        const BUST_TOTAL: u32 = 12;

        let Some(root) = crate::archive::open_retail_test_install() else {
            return;
        };
        let names = |file: u32| -> Vec<[u8; 4]> {
            let loc = root.resolve(file).expect("the event's scheduler file");
            let bytes = std::fs::read(loc.path_under(&root)).expect("scheduler file bytes");
            crate::resource_dir::ResourceDir::from_bytes(bytes)
                .collect_schedulers()
                .into_iter()
                .map(|scheduler| scheduler.name)
                .collect()
        };
        let dice = names(DICE_FILE);
        for face in 1..=HIGHEST_FACE {
            let bust = (face > 1).then_some(BUST_TOTAL);
            for total in (face..BUST_TOTAL).chain(bust) {
                let name = format!("m{face}{total:02}");
                assert!(
                    dice.iter().any(|n| n == name.as_bytes()),
                    "{name} is absent from the dice file"
                );
            }
        }
        assert!(names(FANFARE_FILE).contains(b"qstc"));
    }

    #[test]
    fn real_dat_global_mdam_routine_is_a_damage_callback() {
        const GLOBAL_EFFECT_DIR_FILE: u32 = 0;

        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(GLOBAL_EFFECT_DIR_FILE) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let mdam = crate::resource_dir::ResourceDir::from_bytes(bytes)
            .collect_schedulers()
            .into_iter()
            .find(|s| &s.name == b"mdam")
            .expect("global effect dir has the mdam routine");
        assert!(
            mdam.stages
                .iter()
                .any(|t| t.stage.kind == StageKind::DamageCallback),
            "mdam holds the 0x2B damage callback"
        );
    }

    // Retail-byte guard (skips without an install): ROM/0/0.DAT ships `proc` as a lone 0x01
    // stage, so arming it is what gives weapon-skill routines their additional-effect stage.
    #[test]
    fn real_dat_global_proc_routine_arms_into_the_additional_effect_stage() {
        const GLOBAL_EFFECT_DIR_FILE: u32 = 0;

        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(GLOBAL_EFFECT_DIR_FILE) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let mut schedulers =
            crate::resource_dir::ResourceDir::from_bytes(bytes).collect_schedulers();
        let proc = schedulers
            .iter()
            .find(|s| s.name == ADDITIONAL_EFFECT_ROUTINE)
            .expect("global effect dir has the proc routine");
        assert_eq!(proc.stages[0].stage.raw_type, START_ROUTINE_MARKER_OPCODE);

        assert!(arm_additional_effect_routine(&mut schedulers));
        let proc = schedulers
            .iter()
            .find(|s| s.name == ADDITIONAL_EFFECT_ROUTINE)
            .unwrap();
        assert_eq!(proc.stages[0].stage.kind, StageKind::AdditionalEffect);
    }

    const MODEL_TRANSFORM_WORDS: u8 = (MODEL_TRANSFORM_PAYLOAD_LEN / 4) as u8;

    fn model_transform_stage_bytes(
        opcode: u8,
        delay: u16,
        duration: u16,
        value: [f32; 3],
        subchunk: u32,
    ) -> Vec<u8> {
        let mut b = timed_stage_bytes(opcode, MODEL_TRANSFORM_WORDS, delay, duration);
        for v in value {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&subchunk.to_le_bytes());
        assert_eq!(b.len(), MODEL_TRANSFORM_PAYLOAD_LEN);
        b
    }

    // Layout pin, decoded by hand out of ROM zone DAT 330 `t_sa/door/_6ey/open`: the six-dword
    // stage puts delay at +4, duration at +6, three floats at +8/+12/+16 and the subchunk slot at
    // +20. The dwords at +8..+20 are exactly what the generic decoder would have handed back as a
    // DatId, so `id` must come back blank.
    #[test]
    fn model_transform_payload_is_a_vector_at_8_and_a_subchunk_at_20() {
        const SWING: f32 = 1.3962256;
        const DURATION: u16 = 70;
        for (opcode, kind) in [
            (0x0Cu8, StageKind::ModelTranslation),
            (0x0D, StageKind::ModelRotation),
        ] {
            let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
            body.extend(model_transform_stage_bytes(
                opcode,
                0,
                DURATION,
                [0.0, SWING, 0.0],
                1,
            ));
            assert_eq!(
                &body[SCHEDULER_HEADER_LEN + MODEL_TRANSFORM_VECTOR_OFFSET + 4
                    ..SCHEDULER_HEADER_LEN + MODEL_TRANSFORM_VECTOR_OFFSET + 8],
                &SWING.to_le_bytes(),
                "the y component sits at +12"
            );

            let s = Scheduler::parse(*b"open", &body).unwrap();
            let st = s.stages[0].stage;
            assert_eq!(st.kind, kind);
            assert_eq!(st.raw_type, opcode);
            assert_eq!(st.duration_frames, DURATION as i16);
            assert_eq!(
                st.model_transform,
                Some(ModelTransform {
                    final_value: [0.0, SWING, 0.0],
                    subchunk: 1,
                })
            );
            assert_eq!(
                st.id, NO_STAGE_ID,
                "the transform payload must never surface as a DatId"
            );
        }
    }

    // A transform stage shorter than the payload cannot be decoded, and half a vector is worse
    // than none: it stays Unknown rather than claiming a garbage transform.
    #[test]
    fn model_transform_opcode_shorter_than_the_payload_stays_unknown() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(0x0D, 0x03, 0, 0));
        body.extend_from_slice(&0u32.to_le_bytes());
        let s = Scheduler::parse(*b"open", &body).unwrap();
        assert_eq!(s.stages[0].stage.kind, StageKind::Unknown);
        assert_eq!(s.stages[0].stage.model_transform, None);
    }

    // The two-leaf door shape, and the answer to whether the halves swing together: in
    // research/xim EffectRoutineInstance runEffects the `while (storedFrames >= 0f)` test is made
    // BEFORE `storedFrames -= head.delay`, so a stage always runs in the iteration that charges
    // its own delay. Leaf 1's delay of a whole swing gates only what comes after it — both leaves
    // start at frame 0 and swing together.
    #[test]
    fn both_door_leaves_start_on_the_same_frame() {
        const LEAF_FRAMES: u16 = 70;
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(model_transform_stage_bytes(
            0x0D,
            0,
            LEAF_FRAMES,
            [0.0, 1.0, 0.0],
            0,
        ));
        body.extend(model_transform_stage_bytes(
            0x0D,
            LEAF_FRAMES,
            LEAF_FRAMES,
            [0.0, 1.0, 0.0],
            1,
        ));
        body.extend(timed_stage_bytes(0x53, 0x03, 0, 0));
        body.extend_from_slice(b"snd0");

        let s = Scheduler::parse(*b"open", &body).unwrap();
        assert_eq!(s.stages[0].frame, 0);
        assert_eq!(s.stages[1].frame, 0);
        assert_eq!(
            s.stages[2].frame,
            u32::from(LEAF_FRAMES),
            "leaf 1's delay holds back the stage after it, not leaf 1 itself"
        );
    }

    // vendor/server/src/map/zone.h ZONE_SOUTHERN_SANDORIA.
    const SOUTHERN_SANDORIA: u16 = 230;
    // The BlockID of the two `door03` placements outside the S. San d'Oria stables, and the name
    // of the routine directory that swings them.
    const STABLE_DOOR_GROUP: [u8; 4] = *b"_6ey";

    fn zone_schedulers(zone_id: u16) -> Option<Vec<Scheduler>> {
        schedulers_in_file(crate::zone_dat::zone_id_to_mzb_file_id(zone_id)?)
    }

    // Retail-byte guard (skips without an install). Both leaves of the S. San d'Oria stable door
    // rotate about Y to the same angle and back to zero, addressed to subchunk 0 and 1 of the
    // `_6ey` placement group. Before the 0x0D arm existed this decoded as an Unknown stage whose
    // `id` was the four zero bytes of rotation.x.
    #[test]
    fn real_dat_ssandy_stable_door_rotates_two_subchunks() {
        // The DAT stores 1.3962256 rad, the round degree figure.
        const SWING_DEGREES: f32 = 80.0;
        // f32 radians round-tripped through degrees land ~0.003 deg off the authored value.
        const DEGREE_TOLERANCE: f32 = 0.01;
        const SWING_FRAMES: u16 = 70;

        let Some(scheds) = zone_schedulers(SOUTHERN_SANDORIA) else {
            return;
        };
        let routine = |name: &[u8; 4]| {
            scheds
                .iter()
                .find(|s| {
                    &s.name == name
                        && s.stages
                            .first()
                            .is_some_and(|t| t.stage.local_dir == STABLE_DOOR_GROUP)
                })
                .unwrap_or_else(|| {
                    panic!("{} has a {} routine", "_6ey", String::from_utf8_lossy(name))
                })
        };

        let open: Vec<ModelTransform> = routine(b"open")
            .stages
            .iter()
            .filter_map(|t| t.stage.model_transform)
            .collect();
        assert_eq!(open.len(), 2, "one stage per door leaf");
        for (slot, mt) in open.iter().enumerate() {
            assert_eq!(mt.subchunk, slot as u32);
            assert_eq!(mt.final_value[0], 0.0, "no pitch");
            assert_eq!(mt.final_value[2], 0.0, "no roll");
            assert!(
                (mt.final_value[1].to_degrees().abs() - SWING_DEGREES).abs() < DEGREE_TOLERANCE,
                "leaf {slot} swings {} deg",
                mt.final_value[1].to_degrees()
            );
        }

        let open_stages = &routine(b"open").stages;
        let rotations: Vec<&TimedStage> = open_stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::ModelRotation)
            .collect();
        assert!(rotations.iter().all(|t| t.stage.id == NO_STAGE_ID));
        for t in &rotations {
            assert_eq!(t.stage.duration_frames, SWING_FRAMES as i16);
            assert_eq!(
                t.frame, 0,
                "both leaves start together — leaf 1's authored delay gates what follows it"
            );
        }
        assert!(
            open_stages
                .iter()
                .any(|t| t.stage.kind == StageKind::SoundOnTarget && &t.stage.id == b"9021"),
            "the swing plays the door's SEP sound"
        );

        let clos: Vec<ModelTransform> = routine(b"clos")
            .stages
            .iter()
            .filter_map(|t| t.stage.model_transform)
            .collect();
        assert_eq!(clos.len(), 2);
        for (slot, mt) in clos.iter().enumerate() {
            assert_eq!(mt.subchunk, slot as u32);
            assert_eq!(
                mt.final_value, [0.0; 3],
                "closing drives the leaves back to the authored rest pose, not by a delta"
            );
        }
    }

    // Retail-byte guard (skips without an install). Pso'Xja's sliding stone blocks are the
    // translation opcode and Tavnazian Safehold's doors the rotation one, so between them these
    // three zones exercise both. Every transform stage in them must fit the same layout: a
    // subchunk inside the four slots of the group (unverified lead for the client), and a rotation inside one turn.
    #[test]
    fn real_dat_model_transform_layout_holds_across_zones() {
        // vendor/server/src/map/zone.h ZONE_PSOXJA / ZONE_TAVNAZIAN_SAFEHOLD.
        const PSOXJA: u16 = 9;
        const TAVNAZIAN_SAFEHOLD: u16 = 26;

        let mut translations = 0usize;
        let mut rotations = 0usize;
        for zone_id in [PSOXJA, TAVNAZIAN_SAFEHOLD, SOUTHERN_SANDORIA] {
            let Some(scheds) = zone_schedulers(zone_id) else {
                return;
            };
            for stage in scheds.iter().flat_map(|s| s.stages.iter()).map(|t| t.stage) {
                let Some(mt) = stage.model_transform else {
                    continue;
                };
                assert!(
                    mt.subchunk < MODEL_TRANSFORM_SUBCHUNK_SLOTS,
                    "zone {zone_id} addresses subchunk {}",
                    mt.subchunk
                );
                assert_eq!(stage.id, NO_STAGE_ID);
                match stage.kind {
                    StageKind::ModelTranslation => translations += 1,
                    StageKind::ModelRotation => {
                        rotations += 1;
                        for v in mt.final_value {
                            assert!(
                                v.abs() <= std::f32::consts::TAU,
                                "zone {zone_id} rotates {v} rad — past a full turn, so the field
                                 is not an angle"
                            );
                        }
                    }
                    other => panic!("a transform payload on {other:?}"),
                }
            }
        }
        assert!(translations > 0 && rotations > 0);
    }

    // The shape of zone 16 `_0g1/wg01/ws01`: stage 0x70, delay 40, duration 5, target 1.0.
    #[test]
    fn point_light_ramp_stages_decode_their_target_multiplier() {
        for (opcode, kind) in [
            (0x6F, StageKind::PointLightThetaRamp),
            (0x70, StageKind::PointLightRangeRamp),
        ] {
            let mut stage = timed_stage_bytes(opcode, 5, 40, 5);
            stage.resize(20, 0);
            stage[8..12].copy_from_slice(b"f010");
            stage[16..20].copy_from_slice(&1.0f32.to_le_bytes());
            let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
            body.extend_from_slice(&stage);
            let parsed = Scheduler::parse(*b"ws01", &body).unwrap().stages[0].stage;
            assert_eq!(parsed.kind, kind);
            assert_eq!(parsed.id, *b"f010");
            assert_eq!(parsed.delay_frames, 40);
            assert_eq!(parsed.duration_frames, 5);
            assert_eq!(parsed.light_multiplier, Some(1.0));
        }
    }

    #[test]
    fn unknown_type_is_preserved() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[0xAB, 0x03, 0, 0]);
        body.extend_from_slice(&5u16.to_le_bytes());
        body.extend_from_slice(&5u16.to_le_bytes());
        body.extend_from_slice(b"????");
        let s = Scheduler::parse(*b"sch0", &body).unwrap();
        assert_eq!(s.stages[0].stage.kind, StageKind::Unknown);
        assert_eq!(s.stages[0].stage.raw_type, 0xAB);
    }

    #[test]
    fn truncated_stage_stops_scan_without_panic() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];

        // STAGE_LENGTH_MASK words is the longest stage the encoding can express (124 bytes),
        // far past this 12-byte tail.
        body.extend_from_slice(&[0x05, STAGE_LENGTH_MASK as u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let s = Scheduler::parse(*b"trun", &body).unwrap();
        assert_eq!(s.stages.len(), 0);
    }

    // research/xim EffectRoutineParser.kt read — the effect list starts where the section-2
    // offset at body +0x14 says it does. Routines with a populated control-flow section put it
    // at raw 0x3C (body 0x2C); the old fixed 64-byte start read past it and found nothing.
    #[test]
    fn section_table_start_beats_fixed_64_byte_header() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        const SEC2_RAW: u32 = 0x3C;
        let sec2_body = SEC2_RAW as usize - CHUNK_HEADER_LEN;
        body[SECTION2_SLOT..SECTION2_SLOT + 4].copy_from_slice(&SEC2_RAW.to_le_bytes());
        body[sec2_body..sec2_body + 4].copy_from_slice(&[0x57, 0x03, 0, 0]);
        body[sec2_body + 4..sec2_body + 6].copy_from_slice(&0u16.to_le_bytes());
        body[sec2_body + 6..sec2_body + 8].copy_from_slice(&0u16.to_le_bytes());
        body[sec2_body + 8..sec2_body + 12].copy_from_slice(b"skaz");

        let s = Scheduler::parse(*b"ati0", &body).unwrap();
        assert_eq!(s.stages.len(), 1);
        assert_eq!(&s.stages[0].stage.id, b"skaz");
        assert!(
            body[SCHEDULER_HEADER_LEN..].iter().all(|&b| b == 0),
            "nothing lives at the fixed 64-byte start — the table is the only way in"
        );
    }

    // research/xim EffectRoutineParser.kt parseSection2 (0x09 useTarget) and :371-375 (0x57). Both were
    // dropped as Unknown, which is what muted every melee routine's linked sound.
    #[test]
    fn opcode_57_and_09_are_subroutine_links() {
        assert_eq!(StageKind::from_stage(0x57, 3), StageKind::SubRoutine);
        assert_eq!(
            StageKind::from_stage(0x09, 3),
            StageKind::SubRoutineOnTarget
        );
        assert_ne!(
            StageKind::from_stage(0x09, 3),
            StageKind::from_stage(0x57, 3),
            "a target-linked child resolves its ids against the victim, not the caster"
        );
    }

    // research/xim EffectRoutineParser.kt parseSection numInputs — the stage length is `unkCombo & 0x1F` dwords, so
    // the high bits of the u16 must not be read as length.
    #[test]
    fn stage_length_masks_the_high_combo_bits() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[0x57, 0x03, 0xE0, 0]);
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(b"vatk");
        body.extend_from_slice(&[0x57, 0x03, 0xE0, 0]);
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(b"skaz");

        let s = Scheduler::parse(*b"atk0", &body).unwrap();
        assert_eq!(s.stages.len(), 2);
        assert_eq!(&s.stages[1].stage.id, b"skaz");
    }

    // 0x3D opens a block whose children are alternatives, not siblings; one runs per activation
    // (identified binary handler 0x1005D7D9, docs/reference-citation-formats-scheduler-contracts.json).
    #[test]
    fn random_block_tags_its_children_with_one_group() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[RANDOM_BLOCK_OPEN, 0x02, 0, 0, 0, 0, 0, 0]);
        for id in [b"atk1", b"atk2"] {
            body.extend_from_slice(&[0x0A, 0x03, 0, 0]);
            body.extend_from_slice(&7u16.to_le_bytes());
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(id);
        }
        body.extend_from_slice(&[RANDOM_BLOCK_CLOSE, 0x02, 0, 0, 0, 0, 0, 0]);
        body.extend_from_slice(&[0x57, 0x03, 0, 0]);
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(b"skaz");

        let s = Scheduler::parse(*b"vatk", &body).unwrap();
        let grouped: Vec<_> = s
            .stages
            .iter()
            .filter(|t| t.stage.random_group == Some(0))
            .map(|t| t.stage.id)
            .collect();
        assert_eq!(grouped, vec![*b"atk1", *b"atk2"]);
        let after = s
            .stages
            .iter()
            .find(|t| &t.stage.id == b"skaz")
            .expect("the stage after the block survives");
        assert_eq!(after.stage.random_group, None);
        assert_eq!(
            after.frame, 0,
            "an alternative's delay must not advance the parent timeline"
        );
    }

    // Retail-byte guard (skips without an install). `daml` in the global effect dir is the hit
    // reaction switch: four `context.hitTypeFlag` cases whose branch order the DAT gives as ActionResolution
    // Hit/Miss/Guard/Parry (vendor/server/src/map/enums/action/resolution.h names; unverified that the client
    // maps its hit-type value that way).
    // Parsed to ZERO stages before the section table was read.
    #[test]
    fn real_dat_daml_switches_hit_type_to_reaction_routines() {
        let Some(scheds) = global_effect_schedulers() else {
            return;
        };
        let daml = scheds
            .iter()
            .find(|s| &s.name == b"daml")
            .expect("global effect dir has the daml hit-type switch");
        assert!(daml.has_control_flow(), "daml is a conditional switch");
        let branches: Vec<[u8; 4]> = daml
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::SubRoutineOnTarget)
            .map(|t| t.stage.id)
            .collect();
        assert_eq!(branches, vec![*b"ldam", *b"sway", *b"gurd", *b"pary"]);
    }

    // Retail-byte guard (skips without an install). `dam0` is the MELEE hit-reaction switch
    // (`dada` tail-calls it; `daml` above is the ranged `ldad` chain). Its `context.hitTypeFlag`
    // cases dispatch, in ActionResolution order (vendor/server/src/map/enums/action/resolution.h),
    // Hit -> damh|damg, Miss -> sway, Guard -> gurd, Parry -> pary, Block -> gur1 — the only
    // authority for the Block branch, which `daml` does not carry. The `sb00`..`sb09` additional
    // effects and the `cnt0` counter switch on a different variable and precede all of them.
    #[test]
    fn real_dat_dam0_switches_hit_type_to_melee_reaction_routines() {
        let Some(scheds) = global_effect_schedulers() else {
            return;
        };
        let dam0 = scheds
            .iter()
            .find(|s| &s.name == b"dam0")
            .expect("global effect dir has the dam0 melee hit switch");
        assert!(dam0.has_control_flow(), "dam0 is a conditional switch");
        let branches: Vec<[u8; 4]> = dam0
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::SubRoutineOnTarget)
            .map(|t| t.stage.id)
            .skip_while(|id| id.starts_with(b"sb") || id == b"cnt0")
            .collect();
        assert_eq!(
            branches,
            vec![*b"damh", *b"damg", *b"sway", *b"gurd", *b"pary", *b"gur1"]
        );
    }

    // Retail-byte guard: the global `ldam` (ActionResolution::Hit) routine is where the impact
    // sound and the victim's hurt grunt live, both behind opcode 0x57.
    #[test]
    fn real_dat_ldam_links_impact_and_hurt_sounds() {
        let Some(scheds) = global_effect_schedulers() else {
            return;
        };
        let ldam = scheds
            .iter()
            .find(|s| &s.name == b"ldam")
            .expect("global effect dir has the ldam hit reaction");
        let links: Vec<[u8; 4]> = ldam
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::SubRoutine)
            .map(|t| t.stage.id)
            .collect();
        assert!(links.contains(b"sdam"), "impact sound, got {links:?}");
        assert!(links.contains(b"vdam"), "hurt grunt, got {links:?}");
        assert!(
            ldam.stages
                .iter()
                .any(|t| t.stage.kind == StageKind::SubRoutineOnTarget && &t.stage.id == b"chit"),
            "the hit flash runs on the victim"
        );
    }

    // Retail-byte guard on ROM/32/13.DAT (HumeM weapon-motion base): the main-hand swing links
    // the weapon's `skaz` whoosh and the `dada` damage routine. Both were Unknown before.
    #[test]
    fn real_dat_ati0_links_swing_sound_and_damage_routine() {
        const HUME_M_WEAPON_MOTION_FILE: u32 = 9672;
        let Some(scheds) = schedulers_in_file(HUME_M_WEAPON_MOTION_FILE) else {
            return;
        };
        let ati0 = scheds
            .iter()
            .find(|s| &s.name == b"ati0")
            .expect("weapon-motion DAT has the main-hand swing");
        let link = |id: &[u8; 4]| ati0.stages.iter().find(|t| &t.stage.id == id);
        let skaz = link(b"skaz").expect("ati0 links the swing whoosh");
        assert_eq!(skaz.stage.kind, StageKind::SubRoutine);
        assert_eq!(skaz.stage.raw_type, 0x57);
        let dada = link(b"dada").expect("ati0 links the damage routine");
        assert_eq!(dada.stage.kind, StageKind::SubRoutine);
        assert!(
            skaz.frame < dada.frame,
            "the whoosh leads the impact: {} then {}",
            skaz.frame,
            dada.frame
        );
        let atk0 = scheds
            .iter()
            .find(|s| &s.name == b"atk0")
            .expect("weapon-motion DAT has the voice routine");
        assert!(
            atk0.stages
                .iter()
                .any(|t| t.stage.kind == StageKind::SubRoutine && &t.stage.id == b"vatk"),
            "atk0 links the attack grunt"
        );
    }

    // Retail-byte guard on ROM/27/87.DAT (HumeM face 0): `vatk` is a random block of four
    // grunts. The client plays ONE (identified binary handler 0x1005D7D9,
    // docs/reference-citation-formats-scheduler-contracts.json); without the block they would all fire at frame 0.
    #[test]
    fn real_dat_vatk_random_block_holds_the_four_grunts() {
        const HUME_M_FACE_FILE: u32 = 7080;
        let Some(scheds) = schedulers_in_file(HUME_M_FACE_FILE) else {
            return;
        };
        let vatk = scheds
            .iter()
            .find(|s| &s.name == b"vatk")
            .expect("face DAT has the attack voice routine");
        let mut grouped: Vec<[u8; 4]> = vatk
            .stages
            .iter()
            .filter(|t| t.stage.random_group == Some(0) && t.stage.kind == StageKind::SoundOnCaster)
            .map(|t| t.stage.id)
            .collect();
        grouped.sort();
        assert_eq!(grouped, vec![*b"atk1", *b"atk2", *b"atk3", *b"atk4"]);
        // The routine opens with an unconditional `START_ROUTINE_MARKER_OPCODE` marker
        // whose handler in the identified binary is a no-op, so the inert stages are the unknowns plus
        // that marker.
        assert!(
            vatk.stages.iter().all(|t| {
                t.stage.random_group.is_some()
                    || t.stage.kind == StageKind::Unknown
                    || t.stage.kind == StageKind::StartRoutineMarker
            }),
            "every sound in vatk is an alternative, not an unconditional stage"
        );
    }

    // The first record holds the shipped bytes of zone 33 `f_si/effe/spec/on00`
    // (docs/altaieu-doll-target-creators-static-implement-d433-w130-20261226.json).
    #[test]
    fn the_fixed_height_commands_are_following_proxies_at_their_operand() {
        let shipped = [0x9D, 3, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(shipped);
        let mut raised = timed_stage_bytes(CASTER_FIXED_HEIGHT_PROXY_OPCODE, 3, 0, 0);
        raised.extend(5.0f32.to_le_bytes());
        body.extend(raised);
        let kinds: Vec<_> = Scheduler::parse(*b"on00", &body)
            .unwrap()
            .stages
            .iter()
            .map(|t| t.stage.kind)
            .collect();
        let proxy = |side, height| StageKind::PositionProxy {
            side,
            follows_position: true,
            fixed_height: Some(FixedHeight::new(height)),
        };
        assert_eq!(
            kinds,
            [proxy(ProxySide::Target, 0.0), proxy(ProxySide::Caster, 5.0)]
        );
    }

    // research/xim EffectRoutineParser.kt parseSection2 AnimationLockEffect — an argument-less opcode,
    // so the stage is 8 bytes and carries only delay/duration.
    const ARGLESS_STAGE_WORDS: u8 = (STAGE_HEADER_LEN / 4) as u8;
    /// The shipped flinch stage is nine words.
    const FLINCH_STAGE_WORDS: u8 = 9;
    const KNOCKBACK_PAYLOAD_LEN: usize = 16;
    const KNOCKBACK_STAGE_WORDS: u8 = ((STAGE_HEADER_LEN + KNOCKBACK_PAYLOAD_LEN) / 4) as u8;

    fn timed_stage_bytes(opcode: u8, length_words: u8, delay: u16, duration: u16) -> Vec<u8> {
        let mut b = vec![opcode, length_words, 0, 0];
        b.extend_from_slice(&delay.to_le_bytes());
        b.extend_from_slice(&duration.to_le_bytes());
        b
    }

    // The overlay stages of the level-up routine `main` (ROM/13/35.DAT), as shipped.
    #[test]
    fn overlay_stages_decode_colour_offset_and_texture() {
        const COLOUR_WORDS: u8 = ARGLESS_STAGE_WORDS + 2;
        const TEXTURE_WORDS: u8 = ARGLESS_STAGE_WORDS + 3;
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            OVERLAY_COLOUR_OPCODE,
            COLOUR_WORDS,
            5,
            20,
        ));
        body.extend_from_slice(&[0x80, 0x63, 0x47, 0x80, 0, 0, 0, 0]);
        body.extend(timed_stage_bytes(OVERLAY_V_OPCODE, COLOUR_WORDS, 0, 90));
        body.extend_from_slice(&0.5f32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend(timed_stage_bytes(OVERLAY_U_OPCODE, COLOUR_WORDS, 0, 0));
        body.extend_from_slice(&1.25f32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend(timed_stage_bytes(
            OVERLAY_TEXTURE_OPCODE,
            TEXTURE_WORDS,
            0,
            90,
        ));
        body.extend_from_slice(b"hit3");
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0x48u32.to_le_bytes());
        body.extend(timed_stage_bytes(
            OVERLAY_TEXTURE_DEFAULT_OPCODE,
            COLOUR_WORDS,
            0,
            480,
        ));
        body.extend_from_slice(b"un  ");
        body.extend_from_slice(&0u32.to_le_bytes());

        let s = Scheduler::parse(*b"main", &body).unwrap();
        let stages: Vec<_> = s.stages.iter().map(|t| t.stage).collect();
        assert_eq!(stages.len(), 5);
        assert_eq!(stages[0].kind, StageKind::OverlayColour);
        assert_eq!(stages[0].delay_frames, 5);
        assert_eq!(stages[0].duration_frames, 20);
        assert_eq!(
            stages[0].overlay,
            Some(OverlayStage::Colour([0x47, 0x63, 0x80, 0x80]))
        );
        assert_eq!(stages[0].id, NO_STAGE_ID);
        assert_eq!(stages[1].kind, StageKind::OverlayOffset);
        assert_eq!(
            stages[1].overlay,
            Some(OverlayStage::Offset {
                axis: OverlayAxis::V,
                value: 0.5
            })
        );
        assert_eq!(stages[1].id, NO_STAGE_ID);
        assert_eq!(
            stages[2].overlay,
            Some(OverlayStage::Offset {
                axis: OverlayAxis::U,
                value: 1.25
            })
        );
        assert_eq!(stages[3].kind, StageKind::OverlayTexture);
        assert_eq!(stages[3].duration_frames, 90);
        assert_eq!(&stages[3].id, b"hit3");
        assert_eq!(stages[3].overlay, None);
        assert_eq!(stages[4].kind, StageKind::OverlayTexture);
        assert_eq!(stages[4].duration_frames, 480);
        assert_eq!(&stages[4].id, b"un  ");
    }

    // Shipped stage payloads: `tkm0` in ROM/172/78.DAT (Thunder IV) for 0x47 and 0x41, `tsp0` in
    // ROM/11/25.DAT (Blizzard IV) for 0x55, `hit1` in ROM/12/53.DAT for 0x45. The 0x44 value is
    // from `tag1`, file 4985.
    #[test]
    fn target_overlay_stages_decode_to_the_on_target_kinds() {
        const VALUE_WORDS: u8 = ARGLESS_STAGE_WORDS + 2;
        const TEXTURE_WORDS: u8 = ARGLESS_STAGE_WORDS + 3;
        let stage = |opcode, words, delay, duration, payload: &[u8; 4], trailer: &[u32]| {
            let mut bytes = timed_stage_bytes(opcode, words, delay, duration);
            bytes.extend_from_slice(payload);
            for dword in trailer {
                bytes.extend_from_slice(&dword.to_le_bytes());
            }
            bytes
        };
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(stage(
            TARGET_OVERLAY_COLOUR_OPCODE,
            VALUE_WORDS,
            1,
            5,
            &[3, 10, 30, 30],
            &[0],
        ));
        body.extend(stage(
            TARGET_OVERLAY_TEXTURE_DEFAULT_OPCODE,
            VALUE_WORDS,
            5,
            22,
            b"kn1 ",
            &[0],
        ));
        body.extend(stage(
            TARGET_OVERLAY_TEXTURE_OPCODE,
            TEXTURE_WORDS,
            73,
            134,
            b"ice ",
            &[0, 0x44],
        ));
        body.extend(stage(
            TARGET_OVERLAY_U_OPCODE,
            VALUE_WORDS,
            0,
            135,
            &(-0.3f32).to_le_bytes(),
            &[0],
        ));
        body.extend(stage(
            TARGET_OVERLAY_V_OPCODE,
            VALUE_WORDS,
            0,
            100,
            &1.0f32.to_le_bytes(),
            &[0],
        ));

        let s = Scheduler::parse(*b"tkm0", &body).unwrap();
        let stages: Vec<_> = s.stages.iter().map(|t| t.stage).collect();
        assert_eq!(stages.len(), 5);
        assert_eq!(stages[0].kind, StageKind::OverlayColourOnTarget);
        assert_eq!(
            stages[0].overlay,
            Some(OverlayStage::Colour([30, 10, 3, 30]))
        );
        assert_eq!(stages[0].id, NO_STAGE_ID);
        assert_eq!(stages[1].kind, StageKind::OverlayTextureOnTarget);
        assert_eq!(&stages[1].id, b"kn1 ");
        assert_eq!(stages[1].duration_frames, 22);
        assert_eq!(stages[1].overlay, None);
        assert_eq!(stages[2].kind, StageKind::OverlayTextureOnTarget);
        assert_eq!(&stages[2].id, b"ice ");
        assert_eq!(stages[2].duration_frames, 134);
        assert_eq!(stages[3].kind, StageKind::OverlayOffsetOnTarget);
        assert_eq!(
            stages[3].overlay,
            Some(OverlayStage::Offset {
                axis: OverlayAxis::U,
                value: -0.3
            })
        );
        assert_eq!(stages[3].id, NO_STAGE_ID);
        assert_eq!(stages[4].kind, StageKind::OverlayOffsetOnTarget);
        assert_eq!(
            stages[4].overlay,
            Some(OverlayStage::Offset {
                axis: OverlayAxis::V,
                value: 1.0
            })
        );
    }

    // Opcodes cross-checked against research/xim EffectRoutineParser.kt parseSection2 on a
    // synthetic body: a lock, a stop of the routine named `init`, and a fade to neutral.
    #[test]
    fn mob_routine_opcodes_decode_lock_stop_and_fade() {
        const LOCK_TICKS: u16 = 112;
        const FADE_TICKS: u16 = 60;
        const LOCK_STAGE_WORDS: u8 = ARGLESS_STAGE_WORDS + 1;
        const NAMED_STAGE_WORDS: u8 = ARGLESS_STAGE_WORDS + 2;
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            ANIMATION_LOCK_OPCODE,
            LOCK_STAGE_WORDS,
            0,
            LOCK_TICKS,
        ));
        body.extend_from_slice(&0u32.to_le_bytes()); // xim expectZero32
        body.extend(timed_stage_bytes(
            STOP_ROUTINE_OPCODE,
            NAMED_STAGE_WORDS,
            0,
            0,
        ));
        body.extend_from_slice(b"init");
        body.extend_from_slice(&0u32.to_le_bytes()); // xim expectZero32
        body.extend(timed_stage_bytes(
            ACTOR_FADE_CASTER_OPCODE,
            NAMED_STAGE_WORDS,
            0,
            FADE_TICKS,
        ));
        body.extend_from_slice(&ACTOR_FADE_NEUTRAL);
        body.extend_from_slice(&0u32.to_le_bytes()); // xim expectZero32

        let s = Scheduler::parse(*b"ini1", &body).unwrap();
        assert_eq!(s.stages.len(), 3);
        let lock = s.stages[0].stage;
        assert_eq!(lock.kind, StageKind::AnimationLock);
        assert_eq!(lock.duration_frames, LOCK_TICKS as i16);
        assert_eq!(lock.id, NO_STAGE_ID);
        let stop = s.stages[1].stage;
        assert_eq!(stop.kind, StageKind::StopRoutine);
        assert_eq!(&stop.id, b"init");
        let fade = s.stages[2].stage;
        assert_eq!(fade.kind, StageKind::ActorFadeOnCaster);
        assert_eq!(fade.duration_frames, FADE_TICKS as i16);
        assert_eq!(fade.actor_fade, Some(ACTOR_FADE_NEUTRAL));
        assert_eq!(
            fade.id, NO_STAGE_ID,
            "the fade destination must not read as a DatId"
        );
    }

    /// The Amaranth's `kil1` (model 2825, `obj_/mgat/kil1`) opens with a four-word 0x85
    /// stage naming `lop1`, the routine its `efon` starts as a loop.
    #[test]
    fn linked_stop_stage_names_its_routine() {
        const NAMED_STAGE_WORDS: u8 = ARGLESS_STAGE_WORDS + 2;
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            STOP_LINKED_ROUTINE_OPCODE,
            NAMED_STAGE_WORDS,
            0,
            0,
        ));
        body.extend_from_slice(b"lop1");
        body.extend_from_slice(&0u32.to_le_bytes());

        let s = Scheduler::parse(*b"kil1", &body).unwrap();
        assert_eq!(s.stages.len(), 1);
        let stop = s.stages[0].stage;
        assert_eq!(stop.kind, StageKind::StopLinkedRoutine);
        assert_eq!(&stop.id, b"lop1");
    }

    /// A street lamp's `evst` (zone DAT 345, `_l00/ligh/evst`) holds one five-word stage 0x73
    /// naming `lton`, then its end record at frame 60.
    #[test]
    fn looping_start_stage_names_its_routine() {
        const LOOPING_START_WORDS: u8 = ARGLESS_STAGE_WORDS + 3;
        const LAMP_PERIOD: u16 = 60;
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            START_LOOPING_ROUTINE_OPCODE,
            LOOPING_START_WORDS,
            LAMP_PERIOD,
            0,
        ));
        body.extend_from_slice(b"lton");
        body.extend_from_slice(&[0u8; 8]);
        body.extend(timed_stage_bytes(
            END_ROUTINE_OPCODE,
            ARGLESS_STAGE_WORDS,
            0,
            0,
        ));

        let s = Scheduler::parse(*b"evst", &body).unwrap();
        let start = s.stages[0];
        assert_eq!(start.stage.kind, StageKind::StartLoopingRoutine);
        assert_eq!(&start.stage.id, b"lton");
        assert_eq!(start.frame, 0);
        assert_eq!(s.stages.last().unwrap().frame, u32::from(LAMP_PERIOD));
    }

    /// The event camera DAT opens a shot with a dissolve: `lc05` over 30 frames and `lc06`
    /// over 15, both at the routine's first frame (ROM/123/107.DAT in game 30261102_0 and in
    /// the 2023 HorizonXI install).
    #[test]
    fn real_dat_event_camera_routines_open_with_a_shot_dissolve() {
        const EVENT_CAMERA_FILE: u32 = 30734;
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(EVENT_CAMERA_FILE) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let dissolve = |name: &[u8; 4]| {
            crate::walk(&bytes)
                .flatten()
                .filter(|c| c.kind == crate::kind::ChunkKind::Scheduler as u8 && &c.name == name)
                .find_map(|c| Scheduler::parse(c.name, c.data).ok())
                .and_then(|s| {
                    s.stages
                        .into_iter()
                        .find(|t| t.stage.kind == StageKind::ShotDissolve)
                })
                .map(|t| (t.frame, t.stage.duration_frames))
        };
        assert_eq!(dissolve(b"lc05"), Some((0, 30)));
        assert_eq!(dissolve(b"lc06"), Some((0, 15)));
    }

    #[test]
    fn mob_routine_opcodes_map_to_their_kinds() {
        for (opcode, words, kind) in [
            (ANIMATION_LOCK_MAGIC_OPCODE, 2, StageKind::AnimationLock),
            (MOVEMENT_LOCK_OPCODE, 2, StageKind::MovementLock),
            (LOCK_LOOK_AT_OPCODE, 3, StageKind::LockLookAt),
            (
                SET_MODEL_VISIBILITY_OPCODE,
                4,
                StageKind::SetModelVisibility,
            ),
            (SPELL_EFFECT_OPCODE, 3, StageKind::SpellEffect),
            (
                START_ROUTINE_MARKER_OPCODE,
                2,
                StageKind::StartRoutineMarker,
            ),
            (TARGET_LOOP_LABEL_OPCODE, 2, StageKind::TargetLoopLabel),
            (TARGET_LOOP_NEXT_OPCODE, 2, StageKind::TargetLoopNext),
            (PARTICLE_DAMPEN_OPCODE, 4, StageKind::ParticleDampen),
            (SHOT_DISSOLVE_OPCODE, 2, StageKind::ShotDissolve),
            (FLINCH_CASTER_OPCODE, 3, StageKind::FlinchOnCaster),
            (FLINCH_TARGET_OPCODE, 3, StageKind::FlinchOnTarget),
            (
                KNOCKBACK_OPCODE,
                KNOCKBACK_STAGE_WORDS as usize,
                StageKind::Knockback,
            ),
            (
                KNOCKBACK_ALT_OPCODE,
                KNOCKBACK_STAGE_WORDS as usize,
                StageKind::Knockback,
            ),
            (
                ACTOR_ROTATION_OPCODE,
                ACTOR_ROTATION_STAGE_WORDS,
                StageKind::ActorRotation,
            ),
            (
                ACTOR_ROTATION_ALT_OPCODE,
                ACTOR_ROTATION_STAGE_WORDS,
                StageKind::ActorRotation,
            ),
            (FOOTSTEP_SOUND_OPCODE, 5, StageKind::FootstepSound),
            (BELL_SOUND_OPCODE, 8, StageKind::SoundOnCaster),
            (TRANSITION_TO_IDLE_OPCODE, 3, StageKind::TransitionToIdle),
            (ACTOR_FADE_TARGET_OPCODE, 4, StageKind::ActorFadeOnTarget),
            (ACTOR_COLOUR_LOCK_OPCODE, 3, StageKind::ActorColourLock),
            (
                ACTOR_COLOUR_RESET_CASTER_OPCODE,
                2,
                StageKind::ActorColourResetCaster,
            ),
            (
                ACTOR_COLOUR_RESET_TARGET_OPCODE,
                2,
                StageKind::ActorColourResetTarget,
            ),
        ] {
            assert_eq!(
                StageKind::from_stage(opcode, words),
                kind,
                "opcode {opcode:#x}"
            );
        }
    }

    #[test]
    fn finishing_fades_decode_as_the_fades_with_the_finish_flag() {
        const BLACK: [u8; 4] = [0, 0, 0, 128];
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        for opcode in [
            ACTOR_FADE_FINISH_CASTER_OPCODE,
            ACTOR_FADE_FINISH_TARGET_OPCODE,
            ACTOR_FADE_TARGET_OPCODE,
        ] {
            body.extend(timed_stage_bytes(opcode, 4, 8, 8));
            body.extend_from_slice(&BLACK);
            body.extend_from_slice(&0u32.to_le_bytes());
        }
        let s = Scheduler::parse(*b"clor", &body).unwrap();
        let got: Vec<_> = s
            .stages
            .iter()
            .map(|t| {
                (
                    t.stage.kind,
                    t.stage.finishes_colour_on_end(),
                    t.stage.actor_fade,
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                (StageKind::ActorFadeOnCaster, true, Some(BLACK)),
                (StageKind::ActorFadeOnTarget, true, Some(BLACK)),
                (StageKind::ActorFadeOnTarget, false, Some(BLACK)),
            ]
        );
    }

    #[test]
    fn colour_lock_and_neutral_reset_decode_with_no_id() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(ACTOR_COLOUR_LOCK_OPCODE, 3, 0, 10));
        body.extend_from_slice(&[1, 0, 0, 0]);
        body.extend(timed_stage_bytes(ACTOR_COLOUR_RESET_TARGET_OPCODE, 2, 0, 0));
        body.extend(timed_stage_bytes(END_ROUTINE_OPCODE, 2, 0, 0));
        let s = Scheduler::parse(*b"main", &body).unwrap();
        let kinds: Vec<_> = s.stages.iter().map(|t| t.stage.kind).take(2).collect();
        assert_eq!(
            kinds,
            [
                StageKind::ActorColourLock,
                StageKind::ActorColourResetTarget
            ]
        );
        assert_eq!(s.stages[0].stage.duration_u16(), 10);
        assert_eq!(s.stages[0].stage.id, NO_STAGE_ID);
    }

    // Effect DAT 3431 `main` ends `31 02 00 00 | 01 00 00 00`, a `tgt0` call, then
    // `32 02 00 00 | 11 00 00 00`: the two-dword target-loop pair keeps its delays and the
    // stages around it keep their fire frames.
    #[test]
    fn target_loop_pair_decodes_as_two_dword_stages() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(TARGET_LOOP_LABEL_OPCODE, 2, 1, 0));
        body.extend(timed_stage_bytes(0x03, 4, 8, 0));
        body.extend_from_slice(b"tgt0");
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend(timed_stage_bytes(TARGET_LOOP_NEXT_OPCODE, 2, 0x11, 0));
        body.extend(timed_stage_bytes(END_ROUTINE_OPCODE, 2, 0, 0));

        let s = Scheduler::parse(*b"main", &body).unwrap();
        let kinds: Vec<_> = s.stages.iter().map(|t| (t.stage.kind, t.frame)).collect();
        assert_eq!(kinds[0], (StageKind::TargetLoopLabel, 0));
        assert_eq!(kinds[1], (StageKind::SubRoutine, 1));
        assert_eq!(s.stages[1].stage.id, *b"tgt0");
        assert_eq!(kinds[2], (StageKind::TargetLoopNext, 9));
        assert_eq!(s.stages[2].stage.id, NO_STAGE_ID);
    }

    // The 0x75 payload is hidden u32, slot u16, ifEngaged u16 (research/xim
    // EffectRoutineParser.kt parseSection2), so its id slot must not surface as a DatId.
    #[test]
    fn set_model_visibility_payload_is_not_a_datid() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(SET_MODEL_VISIBILITY_OPCODE, 4, 0, 0));
        body.extend_from_slice(&1u32.to_le_bytes());
        body.extend_from_slice(&2u16.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());

        let s = Scheduler::parse(*b"splg", &body).unwrap();
        let stage = &s.stages[0].stage;
        assert_eq!(stage.kind, StageKind::SetModelVisibility);
        assert_eq!(
            stage.model_visibility,
            Some(ModelVisibility {
                hidden: true,
                slot: 2,
                if_engaged: true
            })
        );
        assert_eq!(stage.id, NO_STAGE_ID);
    }

    // Handler 0x1005BEF4: u32 at +8 and s16 slot at +0xC; the word at +0xE is ignored.
    #[test]
    fn set_model_slot_hide_decodes_value_and_slot() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(SET_MODEL_SLOT_HIDE_OPCODE, 4, 0, 0));
        body.extend_from_slice(&1u32.to_le_bytes());
        body.extend_from_slice(&3u16.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        let s = Scheduler::parse(*b"splg", &body).unwrap();
        let stage = &s.stages[0].stage;
        assert_eq!(stage.kind, StageKind::SetModelSlotHide);
        assert_eq!(
            stage.model_visibility,
            Some(ModelVisibility {
                hidden: true,
                slot: 3,
                if_engaged: false
            })
        );
        assert_eq!(stage.id, NO_STAGE_ID);
    }

    // Handler 0x1005BE14 treats any nonzero value and any nonzero if_engaged as set.
    #[test]
    fn set_model_visibility_nonzero_value_and_engaged_flag_count_as_set() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(SET_MODEL_VISIBILITY_OPCODE, 4, 0, 0));
        body.extend_from_slice(&7u32.to_le_bytes());
        body.extend_from_slice(&9u16.to_le_bytes());
        body.extend_from_slice(&2u16.to_le_bytes());
        let s = Scheduler::parse(*b"splg", &body).unwrap();
        assert_eq!(
            s.stages[0].stage.model_visibility,
            Some(ModelVisibility {
                hidden: true,
                slot: 9,
                if_engaged: true
            })
        );
    }

    // The 0x19 payload is the spell animation index (research/xim EffectRoutineParser.kt
    // parseSection2), so its id slot must not surface as a DatId.
    #[test]
    fn spell_effect_payload_is_not_a_datid() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(SPELL_EFFECT_OPCODE, 3, 0, 0));
        body.extend_from_slice(&617u32.to_le_bytes());

        let s = Scheduler::parse(*b"sdep", &body).unwrap();
        let stage = &s.stages[0].stage;
        assert_eq!(stage.kind, StageKind::SpellEffect);
        assert_eq!(stage.spell_effect, Some(617));
        assert_eq!(stage.id, NO_STAGE_ID);
    }

    // The flinch and knockback payloads are floats/ints from +8 on (research/xim
    // EffectRoutineParser.kt parseSection2), so their id slot must not surface as a DatId.
    // Knockback: u16 u16 f32 f32 u32.
    #[test]
    fn flinch_and_knockback_payloads_are_not_datids() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            FLINCH_CASTER_OPCODE,
            FLINCH_STAGE_WORDS,
            0,
            0,
        ));
        body.extend(std::iter::repeat_n(
            0u8,
            usize::from(FLINCH_STAGE_WORDS) * 4 - STAGE_HEADER_LEN,
        ));
        body.extend(timed_stage_bytes(
            KNOCKBACK_OPCODE,
            KNOCKBACK_STAGE_WORDS,
            0,
            0,
        ));
        body.extend(std::iter::repeat_n(0u8, KNOCKBACK_PAYLOAD_LEN));

        let s = Scheduler::parse(*b"damg", &body).unwrap();
        assert_eq!(s.stages[0].stage.kind, StageKind::FlinchOnCaster);
        assert_eq!(s.stages[0].stage.id, NO_STAGE_ID);
        assert_eq!(s.stages[1].stage.kind, StageKind::Knockback);
        assert_eq!(s.stages[1].stage.id, NO_STAGE_ID);
    }

    #[test]
    fn knockback_stage_reads_its_shove_fields() {
        let parse = |mode: u16, reverse: u16| {
            let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
            body.extend(timed_stage_bytes(
                KNOCKBACK_OPCODE,
                KNOCKBACK_STAGE_WORDS,
                0,
                0,
            ));
            body.extend_from_slice(&mode.to_le_bytes());
            body.extend_from_slice(&reverse.to_le_bytes());
            body.extend_from_slice(&6.0f32.to_le_bytes());
            body.extend_from_slice(&0.5f32.to_le_bytes());
            body.extend_from_slice(&10.0f32.to_le_bytes());
            Scheduler::parse(*b"kb00", &body).unwrap().stages[0]
                .stage
                .knockback
        };

        assert_eq!(
            parse(0, 0),
            Some(KnockbackStage {
                authored: None,
                reverse: false
            })
        );
        assert_eq!(
            parse(1, u16::MAX),
            Some(KnockbackStage {
                authored: Some(AuthoredShove {
                    velocity: 6.0,
                    damper: 0.5,
                    timer: 10.0
                }),
                reverse: true
            })
        );
    }

    // Motion DAT 3756 `kak0` ends with `ba 03 00 00 | f0 00 00 00 | 01 00 00 00`; 3596 `unlk` is
    // the same stage with a zero dword.
    #[test]
    fn the_motion_end_hold_stage_reads_its_dword_as_a_switch() {
        for (value, kind) in [
            (1u32, StageKind::MotionEndHold),
            (0, StageKind::MotionEndRelease),
        ] {
            let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
            body.extend(timed_stage_bytes(MOTION_END_HOLD_OPCODE, 0x03, 0, 0));
            body.extend_from_slice(&value.to_le_bytes());

            let s = Scheduler::parse(*b"kak0", &body).unwrap();
            let st = s.stages[0].stage;
            assert_eq!(st.kind, kind);
            assert_eq!(st.id, NO_STAGE_ID);
        }
    }

    // Motion DAT 3437 `tou0` ends with `b9 03 00 00 | 28 00 00 00 | 01 00 00 00`; 3430 `cmof` is
    // the same stage with a zero dword.
    #[test]
    fn the_actor_camera_stage_reads_its_dword_as_a_switch() {
        for (value, kind) in [
            (1u32, StageKind::ActorCamera),
            (0, StageKind::ActorCameraRelease),
        ] {
            let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
            body.extend(timed_stage_bytes(ACTOR_CAMERA_OPCODE, 0x03, 0, 0));
            body.extend_from_slice(&value.to_le_bytes());

            let s = Scheduler::parse(*b"cmon", &body).unwrap();
            let st = s.stages[0].stage;
            assert_eq!(st.kind, kind);
            assert_eq!(st.id, NO_STAGE_ID);
        }
    }

    // The 0x28 payload is an f32 transition time in the id slot (research/xim
    // EffectRoutineParser.kt parseSection2).
    #[test]
    fn transition_to_idle_reads_the_f32_payload() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(0x28, 0x03, 0, 0));
        body.extend_from_slice(&1.5f32.to_le_bytes());

        let s = Scheduler::parse(*b"dead", &body).unwrap();
        let st = s.stages[0].stage;
        assert_eq!(st.kind, StageKind::TransitionToIdle);
        assert_eq!(st.idle_transition_time, Some(1.5));
        assert_eq!(st.id, NO_STAGE_ID);
    }

    // research/xim EffectRoutineParser.kt parseSection2 — the magic lock form is two dwords total, so
    // it must map without the +8 id dword: the blanket gate read every shipped two-dword lock
    // stage as Unknown.
    #[test]
    fn magic_animation_lock_maps_at_two_dwords() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            ANIMATION_LOCK_MAGIC_OPCODE,
            ARGLESS_STAGE_WORDS,
            0,
            112,
        ));

        let s = Scheduler::parse(*b"waso", &body).unwrap();
        let st = s.stages[0].stage;
        assert_eq!(st.kind, StageKind::AnimationLock);
        assert_eq!(st.duration_frames, 112);
        assert_eq!(st.id, NO_STAGE_ID);
    }

    // The look-at suppression stage carries one operand, the duration word at `[record+6]`; the dword
    // after it is zero in every shipped record of this install, so it must not surface as a DatId.
    #[test]
    fn lock_look_at_reads_its_duration_operand_and_no_id() {
        const LOCK_LOOK_AT_DURATION_FRAMES: u16 = 192;
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            LOCK_LOOK_AT_OPCODE,
            ARGLESS_STAGE_WORDS + 1,
            0,
            LOCK_LOOK_AT_DURATION_FRAMES,
        ));
        body.extend_from_slice(&0u32.to_le_bytes());

        let s = Scheduler::parse(*b"lkla", &body).unwrap();
        let st = s.stages[0].stage;
        assert_eq!(st.kind, StageKind::LockLookAt);
        assert_eq!(st.duration_frames, LOCK_LOOK_AT_DURATION_FRAMES as i16);
        assert_eq!(st.id, NO_STAGE_ID);
    }

    const ACTOR_ROTATION_STAGE_WORDS: usize = ACTOR_ROTATION_PAYLOAD_LEN / 4;

    /// The shipped rotation records all hold a zero first/third angle, the turn on the middle one,
    /// and mode byte 0. A stage shorter than the payload is not a rotation: it would read past its
    /// own bytes.
    #[test]
    fn actor_rotation_reads_its_euler_and_mode_and_is_not_a_datid() {
        const TURN_DEGREES: f32 = -135.0;
        const ROTATION_FRAMES: u16 = 24;
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            ACTOR_ROTATION_OPCODE,
            ACTOR_ROTATION_STAGE_WORDS as u8,
            0,
            ROTATION_FRAMES,
        ));
        for angle in [0.0f32, TURN_DEGREES, 0.0] {
            body.extend_from_slice(&angle.to_le_bytes());
        }
        body.extend_from_slice(&[1, 0, 0, 0]);

        let s = Scheduler::parse(*b"rota", &body).unwrap();
        let st = s.stages[0].stage;
        assert_eq!(st.kind, StageKind::ActorRotation);
        assert_eq!(st.duration_frames, ROTATION_FRAMES as i16);
        assert_eq!(
            st.actor_rotation,
            Some(ActorRotation {
                angles_degrees: [0.0, TURN_DEGREES, 0.0],
                mode: 1,
            })
        );
        assert_eq!(
            st.id, NO_STAGE_ID,
            "the euler and mode dwords must not read as a DatId"
        );
    }

    #[test]
    fn actor_rotation_needs_its_whole_payload_to_map() {
        for words in 3..ACTOR_ROTATION_STAGE_WORDS {
            assert_eq!(
                StageKind::from_stage(ACTOR_ROTATION_OPCODE, words),
                StageKind::Unknown,
                "{words} dwords cannot hold three angles and a mode"
            );
        }
    }

    // research/xim EffectRoutineParser.kt parseSection2 — delay is read for EVERY opcode, so an 8-byte
    // argument-less stage still advances the routine clock for the stages after it.
    #[test]
    fn argless_stage_still_advances_the_routine_clock() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(0x05, 0x03, 10, 20));
        body.extend_from_slice(b"mot0");
        body.extend(timed_stage_bytes(
            ANIMATION_LOCK_OPCODE,
            ARGLESS_STAGE_WORDS,
            25,
            0,
        ));
        body.extend(timed_stage_bytes(0x53, 0x03, 0, 1));
        body.extend_from_slice(b"snd0");

        let s = Scheduler::parse(*b"main", &body).unwrap();
        assert_eq!(s.stages.len(), 3);
        assert_eq!(s.stages[1].stage.raw_type, ANIMATION_LOCK_OPCODE);
        assert_eq!(s.stages[1].frame, 10);
        assert_eq!(s.stages[1].stage.delay_frames, 25);
        assert_eq!(&s.stages[1].stage.id, &NO_STAGE_ID);
        assert_eq!(
            s.stages[2].frame, 35,
            "the sound waits out the animation lock's delay too"
        );
    }

    // research/XIClient HandleTag0x0F: opcode 0x0F, three dwords, destination RGBA in the third.
    const SCREEN_COLOR_OPCODE: u8 = 0x0F;
    const SCREEN_COLOR_STAGE_WORDS: u8 = (STAGE_WITH_ID_LEN / 4) as u8;

    #[test]
    fn screen_color_drive_takes_the_id_dword_as_its_destination() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            SCREEN_COLOR_OPCODE,
            SCREEN_COLOR_STAGE_WORDS,
            30,
            30,
        ));
        body.extend_from_slice(&[0x00, 0x00, 0x00, SCREEN_COLOR_UNIT]);

        let s = Scheduler::parse(*b"fdo0", &body).unwrap();
        let stage = s.stages[0].stage;
        assert_eq!(stage.kind, StageKind::ScreenColorDrive);
        assert_eq!(stage.duration_frames, 30);
        assert_eq!(
            stage.screen_color,
            Some(ScreenColor {
                rgba: [0x00, 0x00, 0x00, SCREEN_COLOR_UNIT]
            })
        );
        assert_eq!(
            stage.id, NO_STAGE_ID,
            "the destination bytes must not be readable as a DatId"
        );
    }

    #[test]
    fn stage_0x51_drives_the_frame_colour() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            FRAME_COLOR_OPCODE,
            SCREEN_COLOR_STAGE_WORDS,
            60,
            60,
        ));
        body.extend_from_slice(&[0x00, 0x00, 0x00, SCREEN_COLOR_UNIT]);

        let stage = Scheduler::parse(*b"fdos", &body).unwrap().stages[0].stage;
        assert_eq!(stage.kind, StageKind::FrameColorDrive);
        assert_eq!(stage.duration_frames, 60);
        assert_eq!(
            stage.screen_color,
            Some(ScreenColor {
                rgba: [0x00, 0x00, 0x00, SCREEN_COLOR_UNIT]
            })
        );
    }

    const AFTERIMAGE_STAGE_WORDS: u8 = (AFTERIMAGE_PAYLOAD_LEN / 4) as u8;

    #[test]
    fn afterimage_drive_keeps_its_colour_bytes_in_stage_order_and_its_zoom() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            AFTERIMAGE_OPCODE,
            AFTERIMAGE_STAGE_WORDS,
            15,
            15,
        ));
        body.extend_from_slice(&[0x40, 0xA0, 0xC0, 0x30]);
        body.extend_from_slice(&0.98f32.to_le_bytes());

        let s = Scheduler::parse(*b"blon", &body).unwrap();
        let stage = s.stages[0].stage;
        assert_eq!(stage.kind, StageKind::AfterimageDrive);
        assert_eq!(
            stage.afterimage,
            Some(Afterimage {
                bgra: [0x40, 0xA0, 0xC0, 0x30],
                zoom: 0.98,
            })
        );
        assert_eq!(
            stage.screen_color, None,
            "byte +8 is blue, not ScreenColor red"
        );
        assert_eq!(stage.id, NO_STAGE_ID);
    }

    #[test]
    fn a_short_afterimage_stage_stays_unknown() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            AFTERIMAGE_OPCODE,
            (STAGE_WITH_ID_LEN / 4) as u8,
            15,
            15,
        ));
        body.extend_from_slice(&[0x80, 0x80, 0x80, 0x30]);
        let s = Scheduler::parse(*b"blon", &body).unwrap();
        assert_eq!(s.stages[0].stage.kind, StageKind::Unknown);
        assert_eq!(s.stages[0].stage.afterimage, None);
    }

    /// Event DAT 30904 `blon` and `blof` (docs/effect-stage-0x0e-research-implement-9e1d-r18-20261215.json).
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with event DAT 30904"]
    fn event_dat_30904_blon_and_blof_drive_the_afterimage() {
        const EVENT_EFFECT_FILE: u32 = 30904;
        const SHIPPED_AFTERIMAGE_STAGE_WORDS: u8 = 5;
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .expect("open DAT root");
        let loc = root.resolve(EVENT_EFFECT_FILE).expect("resolve 30904");
        let bytes = std::fs::read(loc.path_under(&root)).expect("read 30904");
        let schedulers = crate::resource_dir::ResourceDir::from_bytes(bytes).collect_schedulers();
        let drive = |name: &[u8; 4]| {
            let routine = schedulers
                .iter()
                .find(|s| &s.name == name)
                .unwrap_or_else(|| panic!("{} is in 30904", String::from_utf8_lossy(name)));
            let stages: Vec<SchedulerStage> = routine
                .stages
                .iter()
                .map(|t| t.stage)
                .filter(|st| st.raw_type == AFTERIMAGE_OPCODE)
                .collect();
            assert_eq!(stages.len(), 1, "one 0x0E stage");
            stages[0]
        };

        let blon = drive(b"blon");
        assert_eq!(blon.kind, StageKind::AfterimageDrive);
        assert_eq!(
            blon.stage_words, SHIPPED_AFTERIMAGE_STAGE_WORDS,
            "the shipped record carries a fifth dword after the zoom"
        );
        assert_eq!(blon.delay_frames, 15);
        assert_eq!(blon.duration_frames, 15);
        assert_eq!(
            blon.afterimage,
            Some(Afterimage {
                bgra: [160, 160, 160, 48],
                zoom: 0.98,
            })
        );

        let blof = drive(b"blof");
        assert_eq!(blof.kind, StageKind::AfterimageDrive);
        assert_eq!(blof.duration_frames, 15);
        assert_eq!(blof.afterimage, Some(Afterimage::NONE));
    }

    #[test]
    fn screen_color_add_takes_the_id_dword_as_its_colour() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            SCREEN_COLOR_ADD_OPCODE,
            SCREEN_COLOR_STAGE_WORDS,
            15,
            15,
        ));
        body.extend_from_slice(&[0xFF, 0xFF, 0xFF, SCREEN_COLOR_UNIT]);

        let s = Scheduler::parse(*b"who0", &body).unwrap();
        let stage = s.stages[0].stage;
        assert_eq!(stage.kind, StageKind::ScreenColorAdd);
        assert_eq!(stage.duration_frames, 15);
        let color = stage.screen_color.expect("the colour dword decodes");
        assert_eq!(color.added(), [1.0; 3], "who0's colour adds full white");
        assert_eq!(stage.id, NO_STAGE_ID);
    }

    #[test]
    fn screen_color_add_scales_rgb_by_alpha_over_the_unit() {
        assert_eq!(
            ScreenColor {
                rgba: [0, 0, 0, 0x80]
            }
            .added(),
            [0.0; 3]
        );
        let half = ScreenColor {
            rgba: [0xFF, 0x00, 0xFF, 0x40],
        }
        .added();
        assert_eq!(half, [0.5, 0.0, 0.5]);
    }

    #[test]
    fn screen_color_unit_is_the_untinted_multiplier() {
        let identity = ScreenColor {
            rgba: [SCREEN_COLOR_UNIT; 4],
        };
        assert_eq!(identity.tint(), [1.0; 4]);
        assert_eq!(ScreenColor { rgba: [0; 4] }.tint(), [0.0; 4]);
    }

    // research/xim EffectRoutineParser.kt parseSection2 — ControlFlowBranch takes no argument, so a
    // switch is built entirely out of 8-byte stages.
    #[test]
    fn control_flow_is_seen_through_argless_branch_opcodes() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            CONTROL_FLOW_BRANCH_TRUE,
            ARGLESS_STAGE_WORDS,
            0,
            0,
        ));
        body.extend(timed_stage_bytes(0x09, 0x03, 0, 0));
        body.extend_from_slice(b"ldam");

        let s = Scheduler::parse(*b"daml", &body).unwrap();
        assert!(s.has_control_flow());
        assert_eq!(s.stages[1].stage.kind, StageKind::SubRoutineOnTarget);
    }

    #[test]
    fn short_control_flow_condition_at_end_of_body_carries_no_op() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            CONTROL_FLOW_CONDITION,
            ARGLESS_STAGE_WORDS,
            0,
            0,
        ));

        let s = Scheduler::parse(*b"dam0", &body).unwrap();
        assert_eq!(s.stages[0].stage.raw_type, CONTROL_FLOW_CONDITION);
        assert_eq!(s.stages[0].stage.control_flow, None);
        assert_eq!(s.stages[0].stage.id, NO_STAGE_ID);
    }

    // research/xim EffectRoutineParser.kt parseSection2 — ControlFlowBlock is built with `delay = 0`.
    #[test]
    fn control_flow_block_delay_is_forced_to_zero() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            CONTROL_FLOW_BLOCK_OPEN,
            ARGLESS_STAGE_WORDS,
            99,
            0,
        ));
        body.extend(timed_stage_bytes(0x53, 0x03, 0, 0));
        body.extend_from_slice(b"snd0");

        let s = Scheduler::parse(*b"blk0", &body).unwrap();
        assert_eq!(s.stages[0].stage.delay_frames, 0);
        assert_eq!(s.stages[1].frame, 0);
    }

    // research/xim EffectRoutineParser.kt parseSection2 — the closer calls no `addEffectRoutine`, so it
    // is not one of the block's alternatives. Tagged as a member it could be the pick, and the
    // whole block would run nothing.
    #[test]
    fn random_block_close_is_not_a_member() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(timed_stage_bytes(
            RANDOM_BLOCK_OPEN,
            ARGLESS_STAGE_WORDS,
            0,
            0,
        ));
        for id in [b"atk1", b"atk2"] {
            body.extend(timed_stage_bytes(0x0A, 0x03, 7, 0));
            body.extend_from_slice(id);
        }
        // Id-bearing closer: the >= 12-byte variant, distinct from the 8-byte argless form.
        body.extend(timed_stage_bytes(RANDOM_BLOCK_CLOSE, 0x03, 0, 0));
        body.extend_from_slice(&NO_STAGE_ID);

        let s = Scheduler::parse(*b"vatk", &body).unwrap();
        let closer = s
            .stages
            .iter()
            .find(|t| t.stage.raw_type == RANDOM_BLOCK_CLOSE)
            .expect("the closer is a stage");
        assert_eq!(closer.stage.random_group, None);
        assert_eq!(
            s.stages
                .iter()
                .filter(|t| t.stage.random_group == Some(0))
                .count(),
            2,
            "only the two alternatives belong to the block"
        );
    }

    // Retail-byte guard (skips without an install). These eight effect DATs carry
    // no 0x0A/0x0B/0x53 stage at all — every sound they play is a 0x4A or 0x60, so
    // before those opcodes were recognised each one was completely silent.
    #[test]
    fn real_dat_effects_contain_only_player_or_global_sound_stages() {
        const SILENT_WITHOUT_4A_60: [u32; 8] = [3108, 3109, 3110, 3115, 3116, 3117, 3118, 3119];
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let schedulers_in = |file_id: u32| -> Option<Vec<Scheduler>> {
            let loc = root.resolve(file_id).ok()?;
            let bytes = std::fs::read(loc.path_under(&root)).ok()?;
            Some(crate::resource_dir::ResourceDir::from_bytes(bytes).collect_schedulers())
        };
        for file_id in SILENT_WITHOUT_4A_60 {
            let Some(scheds) = schedulers_in(file_id) else {
                continue;
            };
            let opcodes: Vec<_> = scheds
                .iter()
                .flat_map(|s| &s.stages)
                .filter(|t| {
                    matches!(
                        t.stage.kind,
                        StageKind::SoundOnCaster
                            | StageKind::SoundOnTarget
                            | StageKind::SoundNonPositional
                    )
                })
                .map(|t| t.stage.raw_type)
                .collect();
            assert!(!opcodes.is_empty(), "file {file_id} has no sound stages");
            assert!(
                opcodes
                    .iter()
                    .all(|op| matches!(*op, PLAYER_ONLY_SOUND_OPCODE | 0x60)),
                "file {file_id} contains other sound opcodes: {opcodes:?}"
            );
        }
    }

    // Retail-byte guard (skips without an install): the Hume male skeleton's `dead` routine
    // carries the body-fall footstep stage.
    #[test]
    fn real_dat_hume_male_dead_routine_requests_a_footstep() {
        const HUME_MALE_SKELETON: u32 = 7072;
        let Some(routines) = schedulers_in_file(HUME_MALE_SKELETON) else {
            return;
        };
        let dead = routines
            .iter()
            .find(|s| &s.name == b"dead")
            .expect("the race skeleton carries `dead`");
        assert!(dead
            .stages
            .iter()
            .any(|t| t.stage.kind == StageKind::FootstepSound));
    }

    fn schedulers_in_file(file_id: u32) -> Option<Vec<Scheduler>> {
        let root = crate::archive::open_test_install()?;
        let loc = root.resolve(file_id).ok()?;
        let bytes = std::fs::read(loc.path_under(&root)).ok()?;
        Some(crate::resource_dir::ResourceDir::from_bytes(bytes).collect_schedulers())
    }

    fn global_effect_schedulers() -> Option<Vec<Scheduler>> {
        schedulers_in_file(0)
    }

    /// A routine body with `effects` as section 2 and `end_list` as section 3, each closed by
    /// an end stage, laid out after the 0x40-byte header the way the shipped chunks are.
    fn sectioned_body(effects: &[(u8, u8)], end_list: &[u8]) -> Vec<u8> {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        let sec2 = body.len();
        for &(opcode, words) in effects {
            body.extend(timed_stage_bytes(opcode, words, 30, 0));
            body.resize(body.len() + (usize::from(words) - 2) * 4, 0);
        }
        body.extend(timed_stage_bytes(END_ROUTINE_OPCODE, 2, 0, 0));
        let sec3 = body.len();
        for &opcode in end_list.iter().chain([&END_ROUTINE_OPCODE]) {
            body.extend([opcode, 1, 0, 0]);
        }
        let chunk_offset = |at: usize| ((at + CHUNK_HEADER_LEN) as u32).to_le_bytes();
        body[SECTION2_SLOT..SECTION2_SLOT + 4].copy_from_slice(&chunk_offset(sec2));
        body[SECTION3_SLOT..SECTION3_SLOT + 4].copy_from_slice(&chunk_offset(sec3));
        body
    }

    #[test]
    fn a_section_3_restart_stage_makes_a_routine_loop_and_auto_start() {
        let flags = RoutineActivation::parse(&sectioned_body(&[(0x02, 3)], &[0x01]));
        assert!(flags.loops() && flags.auto_starts());
        let once = RoutineActivation::parse(&sectioned_body(&[(0x02, 3)], &[]));
        assert!(!once.loops() && !once.auto_starts());
        // The effect list stops before section 3, so the restart byte adds no stage.
        let parsed =
            Scheduler::parse(*b"nam1", &sectioned_body(&[(0x02, 3)], &[0x01])).expect("parses");
        assert_eq!(parsed.stages.len(), 2);
    }

    #[test]
    fn a_0x52_stage_loops_and_a_0xa2_stage_blocks_the_auto_start() {
        let flags = RoutineActivation::parse(&sectioned_body(&[(CLOCK_GATE_OPCODE, 2)], &[]));
        assert!(flags.loops() && flags.auto_starts());
        let blocked = RoutineActivation::parse(&sectioned_body(
            &[(0x02, 3), (NO_AUTO_START_OPCODE, 2)],
            &[0x01],
        ));
        assert!(blocked.loops() && !blocked.auto_starts());
    }

    #[test]
    fn an_implausible_section_table_neither_loops_nor_auto_starts() {
        let mut body = sectioned_body(&[(0x02, 3)], &[0x01]);
        body[SECTION3_SLOT..SECTION3_SLOT + 4].copy_from_slice(&0u32.to_le_bytes());
        assert!(!RoutineActivation::parse(&body).loops());
        body[SECTION2_SLOT..SECTION2_SLOT + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(
            RoutineActivation::parse(&body),
            RoutineActivation::default()
        );
    }

    /// The Foret de Hennetiel sea routines: `nam1`..`nam4` restart from section 3 and so start at
    /// zone load, while the `kil1`..`kil4` routines that stop them run once.
    /// Self-skips without a real install.
    #[test]
    fn zone_262_sea_routines_auto_start_and_their_stoppers_do_not() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Some(file) = crate::zone_dat::zone_id_to_mzb_file_id(262) else {
            return;
        };
        let Ok(loc) = root.resolve(file) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let mut flags = std::collections::HashMap::new();
        crate::resource_dir::collect_in_dir(
            &crate::chunk::walk_tree(&bytes),
            NO_LOCAL_DIR,
            crate::kind::ChunkKind::Scheduler as u8,
            &mut |_, node| {
                flags.insert(node.chunk.name, RoutineActivation::parse(node.chunk.data));
            },
        );
        for n in b'1'..=b'4' {
            let nam = flags[&[b'n', b'a', b'm', n]];
            assert!(nam.loops() && nam.auto_starts(), "nam{}", n as char);
            let kil = flags[&[b'k', b'i', b'l', n]];
            assert!(!kil.loops() && !kil.auto_starts(), "kil{}", n as char);
        }
        let auto: Vec<_> = flags.iter().filter(|(_, f)| f.auto_starts()).collect();
        assert_eq!(
            auto.len(),
            4,
            "only the nam routines auto-start in this file"
        );
    }
}

#[cfg(test)]
mod vehicle_contract_tests {
    use super::*;

    const FOLLOW_POINTS_TAG: u8 = 0x27;
    const ABSOLUTE_FORWARD_HEADING: u32 = 11;
    const COSINE_EASING: u32 = 2;
    const NEXT_STAGE_DELAY: u16 = 600;
    const PATH_DURATION: u16 = 1800;

    fn stage() -> Vec<u8> {
        let mut bytes = vec![0; FOLLOW_POINTS_PAYLOAD_LEN];
        bytes[0] = FOLLOW_POINTS_TAG;
        bytes[1] = (FOLLOW_POINTS_PAYLOAD_LEN / 4) as u8;
        bytes[DELAY_OFFSET..DELAY_OFFSET + 2].copy_from_slice(&NEXT_STAGE_DELAY.to_le_bytes());
        bytes[DURATION_OFFSET..DURATION_OFFSET + 2].copy_from_slice(&PATH_DURATION.to_le_bytes());
        bytes[ID_OFFSET..ID_OFFSET + 4].copy_from_slice(b"pat1");
        bytes[FOLLOW_POINTS_FLAGS_OFFSET..FOLLOW_POINTS_FLAGS_OFFSET + 4]
            .copy_from_slice(&ABSOLUTE_FORWARD_HEADING.to_le_bytes());
        bytes[FOLLOW_POINTS_FLAGS_OFFSET + 4..FOLLOW_POINTS_FLAGS_OFFSET + 8]
            .copy_from_slice(&COSINE_EASING.to_le_bytes());
        bytes[FOLLOW_POINTS_ROTATION_OFFSET..FOLLOW_POINTS_ROTATION_OFFSET + 4]
            .copy_from_slice(&(-std::f32::consts::FRAC_PI_2).to_le_bytes());
        bytes
    }

    #[test]
    fn follow_points_preserves_direction_easing_rotation_and_prior_delay_timing() {
        let mut bytes = vec![0; SCHEDULER_HEADER_LEN];
        bytes.extend(stage());
        bytes.extend(stage());
        let scheduler = Scheduler::parse(*b"seq1", &bytes).unwrap();
        assert_eq!(scheduler.stages.len(), 2);
        assert_eq!(scheduler.stages[0].frame, 0);
        assert_eq!(scheduler.stages[1].frame, u32::from(NEXT_STAGE_DELAY));
        for stage in scheduler.stages {
            assert_eq!(stage.stage.kind, StageKind::FollowPoints);
            assert_eq!(stage.stage.id, *b"pat1");
            assert_eq!(stage.stage.duration_frames, PATH_DURATION as i16);
            assert_eq!(
                stage.stage.follow_points,
                Some(FollowPoints {
                    flags: ABSOLUTE_FORWARD_HEADING,
                    easing: COSINE_EASING,
                    rotation: -std::f32::consts::FRAC_PI_2,
                })
            );
        }
    }

    #[test]
    fn short_follow_points_payload_cannot_become_a_motion_command() {
        let mut bytes = vec![0; SCHEDULER_HEADER_LEN];
        let mut short = stage();
        short.truncate(FOLLOW_POINTS_ROTATION_OFFSET);
        short[1] = (short.len() / 4) as u8;
        bytes.extend(short);
        let scheduler = Scheduler::parse(*b"seq1", &bytes).unwrap();
        assert_eq!(scheduler.stages.len(), 1);
        assert_eq!(scheduler.stages[0].stage.kind, StageKind::Unknown);
        assert_eq!(scheduler.stages[0].stage.follow_points, None);
    }

    /// Route anchors: ex1a plays the 1c* routes, ex1b the 2c* routes, mov2 the
    /// c1* through c4* routes; each assert's zone id is that route's hex prefix.
    #[test]
    fn zone_camera_route_name_spells_the_hex_zone_prefix_and_decimal_index() {
        assert_eq!(zone_camera_route_name(0x1C, 1), *b"1c01");
        assert_eq!(zone_camera_route_name(0x2C, 14), *b"2c14");
        assert_eq!(zone_camera_route_name(0xC1, 7), *b"c107");
        assert_eq!(zone_camera_route_name(0xC4, 99), *b"c499");
        assert_eq!(zone_camera_route_name(0, 0), *b"0000");
    }

    /// Retail-byte guard (skips without an install). The MAPSCHEDULOR keys of the
    /// Chamber of Oracles (168) live in zone 168's own model DAT (ROM/2/11.DAT),
    /// the dominant resolution rule.
    #[test]
    fn zone_scene_resolves_in_the_zones_own_model_dat() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let file =
            crate::zone_dat::zone_id_to_mzb_file_id(168).expect("zone 168 maps to a model DAT");
        for key in [b"215s", b"220a"] {
            assert_eq!(
                zone_scene_file_id(&root, 168, *key),
                Some(file),
                "{key:?} resolves in zone 168's own model DAT"
            );
        }
    }

    /// Retail-byte guard (skips without an install). Sealion's Den (32) event 100
    /// runs `lwon` out of zone 32's own model DAT (ROM/3/98.DAT).
    #[test]
    fn zone_scene_resolves_sealions_den_lwon_in_its_own_model_dat() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let file =
            crate::zone_dat::zone_id_to_mzb_file_id(32).expect("zone 32 maps to a model DAT");
        assert_eq!(zone_scene_file_id(&root, 32, *b"lwon"), Some(file));
    }

    /// Retail-byte guard (skips without an install). A repeated MAPSCHEDULOR lookup
    /// for the same (zone, key) is served from the memo instead of re-reading the
    /// zone's model DAT; an overlay-swap clear forces one re-resolve. The probe key
    /// is unique to this test so parallel tests resolving real keys leave its
    /// per-key counter alone.
    #[test]
    fn zone_scene_lookups_are_memoized_and_cleared() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let key = *b"zz99";
        let before = zone_scene_resolve_count(168, key);
        assert_eq!(zone_scene_file_id(&root, 168, key), None);
        assert_eq!(
            zone_scene_resolve_count(168, key),
            before + 1,
            "the first lookup resolves"
        );
        assert_eq!(zone_scene_file_id(&root, 168, key), None);
        assert_eq!(
            zone_scene_resolve_count(168, key),
            before + 1,
            "the repeat lookup is served from the memo"
        );
        clear_zone_scene_cache();
        assert_eq!(zone_scene_file_id(&root, 168, key), None);
        assert_eq!(
            zone_scene_resolve_count(168, key),
            before + 2,
            "the clear forces a re-resolve"
        );
    }

    /// Retail-byte guard (skips without an install). Heavens' Tower (242) carries no
    /// `hshi` in its own model DAT; the key resolves in the partner zone Full Moon
    /// Fountain (170)'s model DAT: a ZONE_SCENE_PARTNERS instance/entrance pair.
    #[test]
    fn zone_scene_falls_back_to_the_partner_zone_model_dat() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let own =
            crate::zone_dat::zone_id_to_mzb_file_id(242).expect("zone 242 maps to a model DAT");
        let partner =
            crate::zone_dat::zone_id_to_mzb_file_id(170).expect("zone 170 maps to a model DAT");
        assert_ne!(own, partner, "242 and 170 are distinct zones");
        assert_eq!(
            zone_scene_file_id(&root, 242, *b"hshi"),
            Some(partner),
            "242's hshi resolves in partner zone 170's model DAT"
        );
    }

    /// One three-dword stage: opcode and length, delay and duration, then the payload dword.
    fn three_word_stage(opcode: u8, delay: u16, duration: u16, payload: [u8; 4]) -> Vec<u8> {
        let mut stage = vec![opcode, 0x03, 0, 0];
        stage.extend_from_slice(&delay.to_le_bytes());
        stage.extend_from_slice(&duration.to_le_bytes());
        stage.extend_from_slice(&payload);
        stage
    }

    #[test]
    fn a_two_dword_blink_hold_stage_decodes_with_its_duration() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend([BLINK_HOLD_OPCODE, 0x02, 0, 0]);
        body.extend(0u16.to_le_bytes());
        body.extend(298u16.to_le_bytes());

        let s = Scheduler::parse(*b"dead", &body).unwrap();
        let stage = &s.stages[0];
        assert_eq!(
            (
                stage.frame,
                stage.stage.kind,
                stage.stage.duration_u32(),
                stage.stage.id
            ),
            (0, StageKind::BlinkHold, 298, NO_STAGE_ID)
        );
    }

    #[test]
    fn the_hold_stages_carry_a_hand_and_no_dat_id() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(three_word_stage(0x9B, 4, 30, 1u32.to_le_bytes()));
        body.extend(three_word_stage(0xA7, 6, 0, 0u32.to_le_bytes()));
        // The client sends 2 and up to the main hand (identified binary, `FFXiMain.dll retail-2026-09` RVA
        // 0x5C6AC..0x5C6B4); a negative hand indexes outside the pair.
        body.extend(three_word_stage(0xA8, 0, 0, 5u32.to_le_bytes()));
        body.extend(three_word_stage(0xA7, 0, 0, (-1i32).to_le_bytes()));

        let s = Scheduler::parse(*b"ot13", &body).unwrap();
        let got: Vec<_> = s
            .stages
            .iter()
            .map(|t| (t.frame, t.stage.kind, t.stage.hand, t.stage.id))
            .collect();
        let held = |hand| {
            Some(HandStage {
                hand,
                sheathe: false,
            })
        };
        assert_eq!(
            got,
            vec![
                (
                    0,
                    StageKind::WeaponHoldFor,
                    held(WeaponHand::Sub),
                    NO_STAGE_ID
                ),
                (
                    4,
                    StageKind::WeaponHold,
                    held(WeaponHand::Main),
                    NO_STAGE_ID
                ),
                (
                    10,
                    StageKind::WeaponRelease,
                    held(WeaponHand::Main),
                    NO_STAGE_ID
                ),
                (10, StageKind::WeaponHold, None, NO_STAGE_ID),
            ]
        );
        assert_eq!(s.stages[0].stage.duration_frames, 30);
    }

    #[test]
    fn a_hand_routine_names_its_hands_draw_or_sheathe() {
        let words = |sheathe: u16, hand: u16| {
            let mut payload = [0u8; 4];
            payload[..2].copy_from_slice(&sheathe.to_le_bytes());
            payload[2..].copy_from_slice(&hand.to_le_bytes());
            payload
        };
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(three_word_stage(0x84, 0, 0, words(0, 0)));
        body.extend(three_word_stage(0x84, 0, 0, words(1, 1)));
        // Only 0 and 1 index the client's four-entry table.
        body.extend(three_word_stage(0x84, 0, 0, words(2, 0)));

        let s = Scheduler::parse(*b"in 3", &body).unwrap();
        let hands: Vec<_> = s.stages.iter().map(|t| t.stage.hand).collect();
        assert!(s
            .stages
            .iter()
            .all(|t| t.stage.kind == StageKind::HandRoutine && t.stage.id == NO_STAGE_ID));
        let draw_main = hands[0].unwrap();
        let sheathe_sub = hands[1].unwrap();
        assert_eq!(hands[2], None);

        // Main hand's Info byte 0x04 = 3, sub hand's = 1; a negative byte reads as 0.
        assert_eq!(&draw_main.routine_name(3, 1), b"in13");
        assert_eq!(&sheathe_sub.routine_name(3, 1), b"ot21");
        assert_eq!(&sheathe_sub.routine_name(3, 0xFF), b"ot20");
    }

    /// The busy stage as Hume M's `in 1` carries it: busy for 72 frames from the routine's start.
    #[test]
    fn a_busy_stage_keeps_its_duration() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(three_word_stage(0x1F, 36, 72, [0; 4]));

        let s = Scheduler::parse(*b"in 1", &body).unwrap();
        let busy = s.stages[0];
        assert_eq!(
            (
                busy.frame,
                busy.stage.kind,
                busy.stage.duration_frames,
                busy.stage.id
            ),
            (0, StageKind::BusyFor, 72, NO_STAGE_ID)
        );
    }

    /// Hume M's unarmed `bti1` holds its actor through the 0x59 lock and its target through the 0x20 stage. The
    /// 0x07 lock holds no busy count. The 0x56 stage is the one of the white magic finish `eis4`.
    #[test]
    fn busy_stages_name_the_actor_they_hold() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(three_word_stage(TARGET_BUSY_FOR_OPCODE, 0, 44, [0; 4]));
        body.extend(three_word_stage(ANIMATION_LOCK_MAGIC_OPCODE, 0, 56, [0; 4]));
        body.extend(three_word_stage(ANIMATION_LOCK_OPCODE, 0, 30, [0; 4]));
        body.extend(three_word_stage(BUSY_FOR_OPCODE, 0, 20, [0; 4]));
        body.extend(three_word_stage(
            EVERY_TARGET_BUSY_FOR_OPCODE,
            0,
            110,
            [0; 4],
        ));

        let s = Scheduler::parse(*b"bti1", &body).unwrap();
        let holds: Vec<_> = s
            .stages
            .iter()
            .map(|t| (t.stage.busy_hold(), t.stage.duration_frames))
            .collect();
        assert_eq!(
            holds,
            [
                (Some(BusyHold::Target), 44),
                (Some(BusyHold::Actor), 56),
                (None, 30),
                (Some(BusyHold::Actor), 20),
                (Some(BusyHold::EveryTarget), 110)
            ]
        );
    }

    /// The main routine of the Raise III effect (ROM/13/37.DAT) locks its target for 320 routine frames.
    #[test]
    fn the_target_lock_stage_locks_the_target_and_holds_no_busy_count() {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(three_word_stage(
            TARGET_ANIMATION_LOCK_OPCODE,
            0,
            320,
            [0; 4],
        ));

        let s = Scheduler::parse(*b"main", &body).unwrap();
        let stage = &s.stages[0].stage;
        assert_eq!(stage.kind, StageKind::TargetAnimationLock);
        assert_eq!(stage.duration_frames, 320);
        assert_eq!(stage.busy_hold(), None);
    }

    fn look_body(stages: &[(u8, u32)]) -> Vec<u8> {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        for &(opcode, value) in stages {
            // Three dwords: opcode and length, zero delay and duration, the value.
            body.extend_from_slice(&[opcode, (STAGE_WITH_ID_LEN / 4) as u8, 0, 0, 0, 0, 0, 0]);
            body.extend_from_slice(&value.to_le_bytes());
        }
        body
    }

    #[test]
    fn stage_0x9f_sets_the_plate_reference_id() {
        let body = look_body(&[
            (PLATE_REFERENCE_OPCODE, 47),
            (PLATE_REFERENCE_OPCODE, 0x1_0005),
        ]);
        let s = Scheduler::parse(*b"init", &body).unwrap();
        let stages: Vec<_> = s.stages.iter().map(|t| t.stage).collect();
        assert_eq!(stages[0].kind, StageKind::PlateReference);
        assert_eq!(stages[0].look, Some(LookStage::PlateReference(47)));
        assert_eq!(stages[0].id, NO_STAGE_ID);
        assert_eq!(routine_plate_reference(&stages[..1]), Some(47));
        assert_eq!(routine_plate_reference(&stages), Some(5));
        assert_eq!(routine_plate_reference(&stages[..0]), None);
    }

    // The slot comes from the opcode and the value keeps its low 12 bits, so a high nibble in the dword
    // does not move the model to another slot. 0xBE carries its flag, and none of the three is a DatId.
    #[test]
    fn look_stages_carry_race_slot_and_death_motion_flag() {
        let body = look_body(&[
            (DEATH_MOTION_SCOPE_OPCODE, 0),
            (LOOK_RACE_OPCODE, 3),
            (LOOK_FIRST_SLOT_OPCODE, 28),
            (LOOK_FIRST_SLOT_OPCODE + 6, 0x6000 | 0x0C9),
            (LOOK_LAST_SLOT_OPCODE, 82),
        ]);
        let s = Scheduler::parse(*b"init", &body).unwrap();
        let stages: Vec<_> = s.stages.iter().map(|t| t.stage).collect();
        assert_eq!(stages[0].kind, StageKind::DeathMotionScope);
        assert_eq!(stages[0].death_motion_file_scope, Some(false));
        assert_eq!(stages[1].kind, StageKind::LookRace);
        assert_eq!(stages[1].look, Some(LookStage::Race(3)));
        assert_eq!(stages[3].kind, StageKind::LookSlot);
        assert_eq!(
            stages[3].look,
            Some(LookStage::Slot {
                slot: 6,
                model_id: 0x0C9
            })
        );
        assert!(stages.iter().all(|st| st.id == NO_STAGE_ID));

        let look = RoutineLook::from_stages(&stages).expect("race set");
        assert_eq!(look.race, 3);
        assert_eq!(look.slots, [28, 0, 0, 0, 0, 0, 0x0C9, 0, 82]);
        assert!(!look.death_motion_file_scope);

        let set =
            Scheduler::parse(*b"init", &look_body(&[(DEATH_MOTION_SCOPE_OPCODE, 1)])).unwrap();
        assert_eq!(set.stages[0].stage.death_motion_file_scope, Some(true));
        let slots_only = look_body(&[(LOOK_FIRST_SLOT_OPCODE + 1, 5)]);
        let slots_only = Scheduler::parse(*b"init", &slots_only).unwrap();
        assert_eq!(
            RoutineLook::from_stages(slots_only.stages.iter().map(|t| &t.stage)),
            None,
            "slots without a race are not a whole look"
        );
    }

    #[test]
    fn a_race_stage_makes_slot_zero_a_face_not_a_redirect() {
        let stages = |ops: &[(u8, u32)]| -> Vec<SchedulerStage> {
            let s = Scheduler::parse(*b"init", &look_body(ops)).unwrap();
            s.stages.iter().map(|t| t.stage).collect()
        };
        let face = stages(&[(LOOK_RACE_OPCODE, 1), (LOOK_FIRST_SLOT_OPCODE, 29)]);
        assert_eq!(routine_model_redirect(&face), None);
        let both = stages(&[
            (LOOK_RACE_OPCODE, 1),
            (LOOK_FIRST_SLOT_OPCODE, 29),
            (MODEL_REDIRECT_OPCODE, 1600),
        ]);
        assert_eq!(routine_model_redirect(&both), Some(1600));
        let monster = stages(&[(LOOK_FIRST_SLOT_OPCODE, 1554)]);
        assert_eq!(routine_model_redirect(&monster), Some(1554));
    }

    #[test]
    fn model_redirect_stage_and_look_slot_zero_set_the_model_id() {
        let body = look_body(&[
            (MODEL_REDIRECT_OPCODE, 1600),
            (LOOK_FIRST_SLOT_OPCODE, 1554),
            (LOOK_FIRST_SLOT_OPCODE + 1, 7),
            (MODEL_REDIRECT_OPCODE, 0),
        ]);
        let s = Scheduler::parse(*b"init", &body).unwrap();
        let redirects: Vec<_> = s.stages.iter().map(|t| t.stage.model_redirect()).collect();
        assert_eq!(s.stages[0].stage.kind, StageKind::ModelRedirect);
        assert_eq!(redirects, [Some(1600), Some(1554), None, None]);
    }

    // Retail-byte guard (skips without an install). Model ids 1500..3000 live in file `model + 50295`
    // (`look_resolver::npc_dat_id`). Each model's init or spop routine redirects to its base model.
    #[test]
    fn retail_monster_models_redirect_in_init() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        for (model, target) in [(1620u32, 1600u16), (1615, 1601), (1564, 1554)] {
            let loc = root.resolve(model + 50295).expect("file resolves");
            let bytes = std::fs::read(loc.path_under(&root)).expect("file reads");
            let schedulers =
                crate::resource_dir::ResourceDir::from_bytes(bytes).collect_schedulers();
            let redirect = schedulers
                .iter()
                .filter(|s| s.name == *b"init" || s.name == *b"spop")
                .flat_map(|s| s.stages.iter())
                .filter_map(|t| t.stage.model_redirect())
                .next_back();
            assert_eq!(redirect, Some(target), "model {model}");
        }
    }

    // Retail-byte guard (skips without an install). Model 1012 (file 2312) has no skeleton; its `init` clears the
    // death-motion flag, calls the common `hwpc`, and builds a Hume male look (docs/scheduler-look-opcodes-20261212.json
    // `model_1012`). `hwpc` is defined only in file 0, as one permanent hide of model slot 2.
    #[test]
    fn model_1012_init_builds_a_hume_male_look_and_calls_file_zero_hwpc() {
        const MODEL_1012_FILE: u32 = 2312;
        const HWPC: [u8; 4] = *b"hwpc";
        const GLOBAL_EFFECT_DIR_FILE: u32 = 0;
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let schedulers = |id: u32| -> Vec<Scheduler> {
            let loc = root.resolve(id).expect("file resolves");
            let bytes = std::fs::read(loc.path_under(&root)).expect("file reads");
            crate::resource_dir::ResourceDir::from_bytes(bytes).collect_schedulers()
        };
        let model = schedulers(MODEL_1012_FILE);
        let init = model
            .iter()
            .find(|s| s.name == *b"init")
            .expect("model 1012 init");
        let look = RoutineLook::from_stages(init.stages.iter().map(|t| &t.stage)).expect("look");
        assert_eq!(look.race, 1);
        assert_eq!(look.slots, [29, 1, 0x11, 0x32, 0x17, 0x11, 0x9B, 0, 0]);
        assert!(!look.death_motion_file_scope);
        assert!(init
            .stages
            .iter()
            .any(|t| t.stage.kind == StageKind::SubRoutine && t.stage.id == HWPC));
        assert!(
            model.iter().all(|s| s.name != HWPC),
            "the model DAT lacks hwpc"
        );

        let global = schedulers(GLOBAL_EFFECT_DIR_FILE);
        let hwpc = global.iter().find(|s| s.name == HWPC).expect("file 0 hwpc");
        let hides: Vec<_> = hwpc
            .stages
            .iter()
            .filter_map(|t| {
                t.stage
                    .model_visibility
                    .map(|mv| (t.stage.duration_frames, mv))
            })
            .collect();
        assert_eq!(
            hides,
            [(
                0,
                ModelVisibility {
                    hidden: true,
                    slot: 2,
                    if_engaged: false
                }
            )]
        );
    }

    fn signed_stage(op: u8, delay: i16, duration: i16) -> Vec<u8> {
        let mut stage = vec![op, 2, 0, 0];
        stage.extend_from_slice(&delay.to_le_bytes());
        stage.extend_from_slice(&duration.to_le_bytes());
        stage
    }

    fn motion_stage_bytes(
        delay: i16,
        duration: i16,
        id: [u8; 4],
        loop_byte: u8,
        mode: u8,
    ) -> Vec<u8> {
        let mut stage = vec![0x05, 10, 0, 0];
        stage.extend_from_slice(&delay.to_le_bytes());
        stage.extend_from_slice(&duration.to_le_bytes());
        stage.extend_from_slice(&id);
        stage.extend_from_slice(&0u32.to_le_bytes());
        stage.extend_from_slice(&1.0f32.to_le_bytes());
        stage.extend_from_slice(&1.0f32.to_le_bytes());
        stage.extend_from_slice(&0u16.to_le_bytes()); // transition in
        stage.extend_from_slice(&0u16.to_le_bytes());
        stage.extend_from_slice(&0u16.to_le_bytes()); // transition out
        stage.push(loop_byte);
        stage.push(mode);
        stage.extend_from_slice(&0u32.to_le_bytes());
        stage.extend_from_slice(&0u32.to_le_bytes());
        stage
    }

    fn body_of(stages: &[Vec<u8>]) -> Vec<u8> {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        for stage in stages {
            body.extend_from_slice(stage);
        }
        body
    }

    #[test]
    fn signed_delay_deficit_carries_to_later_stages() {
        let body = body_of(&[
            signed_stage(0x01, 10, 0),
            signed_stage(0x01, -4, 0),
            signed_stage(0x01, 3, 0),
            signed_stage(0x01, 0, 0),
        ]);
        let s = Scheduler::parse(*b"test", &body).unwrap();
        let frames: Vec<u32> = s.stages.iter().map(|t| t.frame).collect();
        assert_eq!(frames, [0, 10, 10, 10]);
        assert_eq!(s.stages[1].stage.delay_frames, -4);
    }

    #[test]
    fn signed_duration_is_kept_negative() {
        let body = body_of(&[signed_stage(0x02, 0, -5400)]);
        let s = Scheduler::parse(*b"test", &body).unwrap();
        assert_eq!(s.stages[0].stage.duration_frames, -5400);
        assert_eq!(s.stages[0].stage.duration_u16(), 0);
    }

    #[test]
    fn random_block_charges_only_closer_delay_and_marks_members() {
        let mut opener = vec![0x3D, 3, 0, 0];
        opener.extend_from_slice(&1i16.to_le_bytes());
        opener.extend_from_slice(&0i16.to_le_bytes());
        opener.extend_from_slice(&0u32.to_le_bytes());
        let mut member_a = vec![0x01, 2, 0, 0];
        member_a.extend_from_slice(&1i16.to_le_bytes());
        member_a.extend_from_slice(&0i16.to_le_bytes());
        let mut member_b = vec![0x01, 2, 0, 0];
        member_b.extend_from_slice(&1i16.to_le_bytes());
        member_b.extend_from_slice(&0i16.to_le_bytes());
        let mut closer = vec![0x3E, 3, 0, 0];
        closer.extend_from_slice(&2i16.to_le_bytes());
        closer.extend_from_slice(&0i16.to_le_bytes());
        closer.extend_from_slice(&0u32.to_le_bytes());
        let trailing = signed_stage(0x01, 0, 0);
        let body = body_of(&[opener, member_a, member_b, closer, trailing]);
        let s = Scheduler::parse(*b"test", &body).unwrap();
        let frames: Vec<u32> = s.stages.iter().map(|t| t.frame).collect();
        assert_eq!(frames, [0, 0, 0, 0, 2]);
        assert_eq!(s.stages[1].stage.random_group, Some(0));
        assert_eq!(s.stages[2].stage.random_group, Some(0));
        assert_eq!(s.stages[3].stage.random_group, None);
        assert_eq!(s.stages[1].stage.random_gate_bit, Some(0));
        assert_eq!(s.stages[2].stage.random_gate_bit, Some(0));
    }

    #[test]
    fn random_opener_without_closer_runs_members_as_plain_stages() {
        let mut opener = vec![0x3D, 3, 0, 0];
        opener.extend_from_slice(&1i16.to_le_bytes());
        opener.extend_from_slice(&0i16.to_le_bytes());
        opener.extend_from_slice(&0u32.to_le_bytes());
        let mut member = vec![0x01, 2, 0, 0];
        member.extend_from_slice(&1i16.to_le_bytes());
        member.extend_from_slice(&0i16.to_le_bytes());
        let trailing = signed_stage(0x01, 0, 0);
        let body = body_of(&[opener, member, trailing]);
        let s = Scheduler::parse(*b"test", &body).unwrap();
        let frames: Vec<u32> = s.stages.iter().map(|t| t.frame).collect();
        assert_eq!(frames, [0, 1, 2]);
        assert!(s.stages.iter().all(|t| t.stage.random_group.is_none()));
    }

    #[test]
    fn gated_opener_carries_its_bit_to_members() {
        let mut opener = vec![0xAF, 3, 0, 0];
        opener.extend_from_slice(&1i16.to_le_bytes());
        opener.extend_from_slice(&0i16.to_le_bytes());
        opener.extend_from_slice(&3u32.to_le_bytes());
        let mut member = vec![0x01, 2, 0, 0];
        member.extend_from_slice(&1i16.to_le_bytes());
        member.extend_from_slice(&0i16.to_le_bytes());
        let mut closer = vec![0x3E, 3, 0, 0];
        closer.extend_from_slice(&2i16.to_le_bytes());
        closer.extend_from_slice(&0i16.to_le_bytes());
        closer.extend_from_slice(&0u32.to_le_bytes());
        let body = body_of(&[opener, member, closer]);
        let s = Scheduler::parse(*b"test", &body).unwrap();
        assert_eq!(s.stages[0].stage.random_gate_bit, Some(3));
        assert_eq!(s.stages[1].stage.random_gate_bit, Some(3));
        assert_eq!(s.stages[1].stage.random_group, Some(0));
    }

    #[test]
    fn motion_loop_byte_masks_bit_seven_and_reads_mode_nibble() {
        let body = body_of(&[
            motion_stage_bytes(0, 56, *b"wlk?", 0x01, 0x10),
            motion_stage_bytes(0, 56, *b"wlk?", 0x81, 0x00),
            motion_stage_bytes(0, 56, *b"wlk?", 0x80, 0x00),
        ]);
        let s = Scheduler::parse(*b"test", &body).unwrap();
        assert_eq!(s.stages[0].stage.max_loops, 1);
        assert_eq!(
            s.stages[0].stage.motion_clip_range,
            MotionClipRange::FirstHalf
        );
        assert_eq!(s.stages[1].stage.max_loops, 1);
        assert_eq!(s.stages[1].stage.motion_clip_range, MotionClipRange::Whole);
        assert_eq!(s.stages[2].stage.max_loops, 0);
        assert_eq!(s.stages[2].stage.motion_clip_range, MotionClipRange::Whole);
    }

    // docs/reference-citation-formats-scheduler-contracts.json: a negative balance is carried
    // once, into the next positive one.
    #[test]
    fn a_negative_delay_is_absorbed_once() {
        let frames = |delays: &[i16]| -> Vec<u32> {
            let stages: Vec<_> = delays
                .iter()
                .map(|&delay| motion_stage_bytes(delay, 1, *b"wlk?", 0x01, 0))
                .collect();
            let routine = Scheduler::parse(*b"test", &body_of(&stages)).unwrap();
            routine.stages.iter().map(|stage| stage.frame).collect()
        };
        assert_eq!(frames(&[10, -4, 3, 0]), [0, 10, 10, 10]);
        assert_eq!(frames(&[10, -4, 6, 5, 0]), [0, 10, 10, 12, 17]);
    }

    fn schedulers_of(root: &DatRoot, file_id: u32) -> Vec<Scheduler> {
        let loc = root.resolve(file_id).expect("file resolves");
        let bytes = std::fs::read(loc.path_under(root)).expect("file reads");
        crate::resource_dir::ResourceDir::from_bytes(bytes).collect_schedulers()
    }

    #[test]
    fn into_routine_in_file_147_keeps_negative_delay() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let schedulers = schedulers_of(&root, 147);
        let mut found = false;
        for sched in schedulers.iter().filter(|s| s.name == *b"into") {
            if sched.stages.iter().any(|t| t.stage.delay_frames == -5400) {
                found = true;
                assert!(sched.stages.iter().any(|t| {
                    t.stage.kind == StageKind::ModelRotation && t.stage.delay_frames == -5400
                }));
            }
        }
        assert!(found, "file 147 into carries a -5400 ModelRotation delay");
    }

    #[test]
    fn title_loop_in_file_23_parses_three_gated_groups() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let schedulers = schedulers_of(&root, 23);
        let loop_routine = schedulers
            .iter()
            .find(|s| s.name == *b"loop")
            .expect("file 23 loop routine");
        let mut bits: Vec<u32> = loop_routine
            .stages
            .iter()
            .filter(|t| t.stage.raw_type == RANDOM_BLOCK_GATED_OPEN)
            .filter_map(|t| t.stage.random_gate_bit)
            .collect();
        bits.sort_unstable();
        assert_eq!(bits, [1, 2, 3]);
        let groups: std::collections::HashSet<u16> = loop_routine
            .stages
            .iter()
            .filter(|t| bits.contains(&t.stage.random_gate_bit.unwrap_or(u32::MAX)))
            .filter_map(|t| t.stage.random_group)
            .collect();
        assert_eq!(groups.len(), 3);
    }

    #[test]
    fn turn_routines_in_model_2712_parse_half_clip_modes() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let schedulers = schedulers_of(&root, 53007);
        let find = |name: &[u8; 4]| -> Scheduler {
            schedulers
                .iter()
                .find(|s| s.name == *name)
                .unwrap_or_else(|| panic!("routine {:?}", String::from_utf8_lossy(name)))
                .clone()
        };
        let tl0 = find(b"@tl0");
        let first = tl0
            .stages
            .iter()
            .find(|t| t.stage.kind == StageKind::Motion)
            .expect("motion stage");
        assert_eq!(first.stage.motion_clip_range, MotionClipRange::FirstHalf);
        assert_eq!(first.stage.max_loops, 1);
        let tr0 = find(b"@tr0");
        let first = tr0
            .stages
            .iter()
            .find(|t| t.stage.kind == StageKind::Motion)
            .expect("motion stage");
        assert_eq!(first.stage.motion_clip_range, MotionClipRange::SecondHalf);
        assert_eq!(first.stage.max_loops, 1);
    }
}
