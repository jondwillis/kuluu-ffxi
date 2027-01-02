//! The routine model: routines compiled into running timelines, the routines each entity runs,
//! and the clock that advances them.

use std::collections::HashMap;

use bevy::prelude::*;
use ffxi_dat::scheduler::{BusyHold, Scheduler, StageKind, TimedStage};

use kuluu_render_core::frame_clock::{REFERENCE_FRAME_DIVISOR, RETAIL_FPS, ROUTINE_FPS};
use kuluu_render_core::lcg::lcg_next;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::vana_time::VanaClock;
use kuluu_render_gfx::action_assets::{ActionAssets, RoutineTree};

mod action_targets;
pub mod census;
mod clock_gate;
#[cfg(test)]
mod clock_gate_tests;
pub mod control_flow;
#[cfg(test)]
mod model_condition_tests;
mod paced_clock;
mod proxy_scope;
pub mod routine_tasks;

use action_targets::TargetCursor;
pub use action_targets::{ActionTargetEntry, ActionTargets};
use clock_gate::{clock_ticks, CompiledStage, HeldPass, RoutineBody};
use control_flow::{Branches, Guard};
pub use paced_clock::{
    advance_routine_clock, routine_delta_secs, BaselineRoutineClockPlugin, PacedRoutineClock,
    RoutineClock,
};
use proxy_scope::ProxyScope;

/// The parts a 0x75 stage can address: the reference tags them `wep0` to `wep9`.
pub const VISIBILITY_SLOTS: usize = 10;

/// The frames from one pass of a looping routine to the next, for a pass that ends at `end_frame`.
/// The reference counts whole updates. The restart takes one update, and the update that then
/// starts the first stages also counts toward the pass
/// (docs/routine-loop-pass-length-implement-2d89-w218-20261229.json).
fn loop_pass_frames(end_frame: u32) -> f32 {
    const RESTART_UPDATES: f32 = 1.0;
    let updates = (end_frame as f32 / REFERENCE_FRAME_DIVISOR).ceil().max(1.0) + RESTART_UPDATES;
    updates * REFERENCE_FRAME_DIVISOR
}

/// The routine frame at which a timed 0x75 stage expires, `None` for duration 0 (no task, the
/// value applies at once and never reverts). The stored duration counts frames of the reference
/// rate times the routine time scale; the routine clock runs at [`ROUTINE_FPS`]. The task is
/// 0x10061960, allocated only for a duration above zero.
fn visibility_timed_end(start: u32, duration: i16, time_scale: f32) -> Option<u32> {
    if duration <= 0 {
        return None;
    }
    let frames = f32::from(duration) * time_scale * (ROUTINE_FPS / RETAIL_FPS);
    Some(start.saturating_add(frames.round() as u32))
}

/// Model state already published by the actor pose owner, rather than a pending wire request.
#[derive(Clone, Copy, Debug, Default)]
pub struct ModelRoutineContext {
    pub displayed_mode: u8,

    /// The special mode applied before the current one, `None` before any change (reads as 8,
    /// as for a freshly spawned entity in the reference).
    pub previous_mode: Option<u8>,

    /// The caster's target index, for the ready-spark field. `None` when the routine runs on an
    /// entity without a world identity.
    pub act_index: Option<u16>,

    /// The caster is a trust (s2c 0x00E `Flags3.TrustFlag`). An entity without a snapshot record
    /// is not one.
    pub trust: bool,
}

// Condition field selectors a model routine reads from its caster
// (docs/model-routine-condition-observations.json `fields`).
const MODEL_FIELD_MODE: u32 = 0x3a;
const MODEL_FIELD_PREVIOUS_MODE: u32 = 0x3c;
// FFXiMain.dll 30261102_0 condition field 0x3D (read at VA 0x100629CD): 1 suppresses the global
// `nrm0` ready sparks. It reads 1 for a caster whose target index is 0x700 or above (pets and
// trusts). The reference also sets it for non-players with entity+0x12C bit 13 and exempts model
// 2348; neither condition has an identified meaning yet, so Kuluu reads only the index.
pub const MODEL_FIELD_READY_SPARKS_SUPPRESSED: u32 = 0x3d;
const FIRST_DYNAMIC_ACT_INDEX: u16 = 0x700;
// FFXiMain.dll 30261102_0 condition field 0x3E (read at VA 0x10062A21): 1 for a trust caster, else
// 0. It tests entity +0x12C bit 22, which the entity packet handlers (stores at VA 0x1009A8AF and
// 0x1009C576) copy from bit 0 of packet byte 0x28. A skill DAT's `fai0` picks `ft10` for a trust
// and `ft00` for any other caster with it.
pub const MODEL_FIELD_TRUST: u32 = 0x3e;
// The value the previous-mode field reads when no mode was applied before.
const MODEL_NO_PREVIOUS_MODE: u32 = 8;

// Condition field selectors an action-started routine reads from its action request's target
// result. FFXiMain.dll 30261102_0 reads the result entry its target index names (VA 0x10062900,
// entry lookup VA 0x1018CEC0): 0x2B is the 5-bit result info (VA 0x10062BF7) and 0x2D the result
// value (VA 0x10062C1F). The COR roll effect DATs pick their card and roll-total routines with
// these two fields.
pub const ACTION_FIELD_INFO: u32 = 0x2b;
pub const ACTION_FIELD_PARAM: u32 = 0x2d;
/// The target result's resolution: 0 hit, 1 miss, 2 guard, 3 parry, 4 block. A mob skill DAT's
/// `dami` switch picks its hit burst (`tgt0`) or a target reaction with it.
pub const ACTION_FIELD_RESOLUTION: u32 = 0x28;
/// The selector `dami` and `dam0` test before the resolution: the result's spikes kind
/// (docs/reaction-effect-lookup-implement-084c-w519-20261225.json). An action routine's result
/// fields do not carry it, so here it reads as [`ACTION_UNRESOLVED_FIELD_VALUE`] and its counter
/// blocks stay off.
pub const ACTION_FIELD_UNIDENTIFIED: u32 = 0x33;
pub const ACTION_UNRESOLVED_FIELD_VALUE: u32 = 0;
/// The result's add-effect kind, which the global `atpr` switch behind a hit tests
/// (docs/reaction-effect-lookup-implement-084c-w519-20261225.json).
pub const ACTION_FIELD_ADD_EFFECT_KIND: u32 = 0x2f;
/// The global `crtl` switch picks the critical spark by it: `hi14` for a player, `hi29` else.
pub const ACTION_FIELD_ATTACKER_IS_PLAYER: u32 = 0x38;

/// The value of [`ACTION_FIELD_ATTACKER_IS_PLAYER`] for the entity `attacker_id`.
// Unverified: read condition field 0x38 for a player and a mob attacker.
pub fn attacker_is_player_value(attacker_id: u32) -> u32 {
    u32::from(attacker_id.to_be_bytes()[0] == 0)
}

/// The reaction level of a routine that runs with no action request.
pub const DEFAULT_FLINCH_LEVEL: u8 = 1;

/// The action-result fields a routine started by an s2c 0x028 action reads. `None` marks a
/// field the packet did not carry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionResultFields {
    pub info: Option<u32>,
    pub param: Option<u32>,
    pub resolution: Option<u32>,
    /// The result's hit distortion, the reaction level of its finish. It answers no selector.
    pub hit_distortion: Option<u8>,
    /// Filled only for a ranged shot, whose `ldad` runs `atpr` and `crtl` inside its own
    /// timeline. Every other action leaves both open, so those calls stay markers there.
    pub add_effect_kind: Option<u32>,
    pub attacker_is_player: Option<u32>,
}

impl ActionResultFields {
    pub fn field(self, selector: u32) -> Option<u32> {
        match selector {
            ACTION_FIELD_INFO => self.info,
            ACTION_FIELD_PARAM => self.param,
            ACTION_FIELD_RESOLUTION => self.resolution,
            ACTION_FIELD_UNIDENTIFIED => self.resolution.map(|_| ACTION_UNRESOLVED_FIELD_VALUE),
            ACTION_FIELD_ADD_EFFECT_KIND => self.add_effect_kind,
            ACTION_FIELD_ATTACKER_IS_PLAYER => self.attacker_is_player,
            _ => None,
        }
    }

    fn answers(self, selector: u32) -> bool {
        self.field(selector).is_some()
    }
}

/// Which condition fields a routine's compiler can decide when it inlines a called
/// control-flow routine.
#[derive(Clone, Copy, Debug, Default)]
struct DecidableFields {
    model: bool,
    action_result: ActionResultFields,
}

impl DecidableFields {
    const MODEL: Self = Self {
        model: true,
        action_result: ActionResultFields {
            info: None,
            param: None,
            resolution: None,
            hit_distortion: None,
            add_effect_kind: None,
            attacker_is_player: None,
        },
    };

    fn answers(self, selector: u32) -> bool {
        (self.model && ModelRoutineContext::answers(selector))
            || self.action_result.answers(selector)
    }

    /// Whether `routine` tests at least one condition and every one reads a field this scope
    /// answers, so its branches can be decided where it is inlined. A condition word without a
    /// readable operand counts as an unknown field.
    fn decides(self, routine: &Scheduler) -> bool {
        use ffxi_dat::scheduler::{CF_FIELD_SELECTOR_OP, CONTROL_FLOW_CONDITION};
        let mut selectors = routine
            .stages
            .iter()
            .filter(|timed| timed.stage.raw_type == CONTROL_FLOW_CONDITION)
            .filter_map(|timed| match timed.stage.control_flow {
                Some(arg) if arg.op == CF_FIELD_SELECTOR_OP => Some(arg.operand),
                Some(_) => None,
                None => Some(None),
            })
            .peekable();
        selectors.peek().is_some()
            && selectors.all(|selector| selector.is_some_and(|s| self.answers(s)))
    }
}

impl ModelRoutineContext {
    fn answers(selector: u32) -> bool {
        matches!(
            selector,
            MODEL_FIELD_MODE
                | MODEL_FIELD_PREVIOUS_MODE
                | MODEL_FIELD_READY_SPARKS_SUPPRESSED
                | MODEL_FIELD_TRUST
        )
    }

    /// The mode state the actor pose owner published for the routines running on it.
    #[cfg(not(target_arch = "wasm32"))]
    fn of_actor(actor: &crate::ffxi_actor_render::FfxiRenderActor) -> Self {
        Self {
            displayed_mode: actor.inputs.special.sub,
            previous_mode: actor.inputs.special.previous_mode,
            act_index: None,
            trust: false,
        }
    }

    pub fn field(self, selector: u32) -> Option<u32> {
        match selector {
            MODEL_FIELD_MODE => Some(u32::from(self.displayed_mode & 3)),
            MODEL_FIELD_PREVIOUS_MODE => Some(
                self.previous_mode
                    .map_or(MODEL_NO_PREVIOUS_MODE, |mode| u32::from(mode & 3)),
            ),
            MODEL_FIELD_READY_SPARKS_SUPPRESSED => self
                .act_index
                .map(|index| u32::from(index >= FIRST_DYNAMIC_ACT_INDEX)),
            MODEL_FIELD_TRUST => Some(u32::from(self.trust)),
            _ => None,
        }
    }
}

/// How one running routine reads its condition fields.
#[derive(Clone, Copy, Debug, Default)]
pub struct ConditionReader {
    no_action_request: bool,
    action_result: ActionResultFields,
}

impl ConditionReader {
    /// The value condition field `selector` reads, `None` when Kuluu cannot answer it.
    /// `context` answers the caster's own fields. FFXiMain.dll 30261102_0 reads the hit fields
    /// from the routine's action request (VA 0x10062A57) and pushes 0 without one
    /// (VA 0x10062CF6). A routine started by an s2c 0x028 action answers them from that
    /// action's target result. A routine without a request reads every field `context` leaves
    /// open as 0, the caster query 0x3B included: s2c 0x038 `dam0` then plays `damg`, as in the
    /// reference (docs/scheduler-branches-survey-131d-w524-20261209.json).
    pub fn condition_field(self, context: ModelRoutineContext, selector: u32) -> Option<u32> {
        context
            .field(selector)
            .or_else(|| self.action_result.field(selector))
            .or_else(|| self.no_action_request.then_some(0))
    }
}

/// Whether routine `name`, with its sub-routines resolved in the model's own `routines`, reaches
/// an admitted Motion stage when the actor shows `mode`. A routine whose model-condition branches
/// all fall away for that mode plays no clip.
pub fn routine_plays_motion(
    routines: &HashMap<ffxi_dat::datid::DatId, Scheduler>,
    name: &[u8; 4],
    mode: u8,
) -> bool {
    routine_reaches_stage(routines, name, mode, |stage| {
        stage.kind == StageKind::Motion
    })
}

/// Whether routine `name` reaches an admitted Motion stage for `mode` that names a clip
/// `has_clip` accepts. A stage that names a clip the model does not ship starts nothing.
pub fn routine_plays_shipped_clip(
    routines: &HashMap<ffxi_dat::datid::DatId, Scheduler>,
    name: &[u8; 4],
    mode: u8,
    has_clip: impl Fn(ffxi_dat::datid::DatId) -> bool,
) -> bool {
    routine_reaches_stage(routines, name, mode, |stage| {
        stage.kind == StageKind::Motion && has_clip(ffxi_dat::datid::DatId::from_name(&stage.id))
    })
}

/// Whether routine `name` reaches an admitted SpellEffect stage for `mode`. The clips of such a
/// routine come from the spell-effect DAT, not from a Motion stage of the model.
pub fn routine_plays_spell_effect(
    routines: &HashMap<ffxi_dat::datid::DatId, Scheduler>,
    name: &[u8; 4],
    mode: u8,
) -> bool {
    routine_reaches_stage(routines, name, mode, |stage| {
        stage.kind == StageKind::SpellEffect
    })
}

fn routine_reaches_stage(
    routines: &HashMap<ffxi_dat::datid::DatId, Scheduler>,
    name: &[u8; 4],
    mode: u8,
    wanted: impl Fn(&ffxi_dat::scheduler::SchedulerStage) -> bool,
) -> bool {
    let lookup = RoutineLookup::new().with_actor(routines);
    let Some(mut routine) = ActiveScheduler::from_routine(&lookup, name) else {
        return false;
    };
    let context = ModelRoutineContext {
        displayed_mode: mode,
        previous_mode: None,
        act_index: None,
        trust: false,
    };
    for frame in 0..=routine.end_frame() {
        routine.branches.decide_with(frame, |test| {
            context.field(test.field).map(|value| test.matches(value))
        });
    }
    routine.stages.iter().enumerate().any(|(index, timed)| {
        wanted(&timed.stage) && routine.branches.stage_admitted(index) == Some(true)
    })
}

pub const POST_FINISH_TTL_SECS: f32 = 2.0;

// The entity the running routines are aimed at. A single entity-level component (first writer
// wins; retail's per-sequence target context is out of scope here), written in the same commands
// chain as `ActiveSchedulers` by every routine dispatcher and stripped with it at the post-finish
// TTL, so a routine never reads a predecessor's target.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ActionTarget(pub Option<Entity>);

// research/xim EffectRoutineInstance.kt appendChildSequences findResource — a routine id resolves against the
// routine's own DAT, then the actor's own dirs, then the global dir.
pub enum RoutineSource<'a> {
    Dat(&'a [Scheduler]),
    Actor(&'a HashMap<ffxi_dat::datid::DatId, Scheduler>),
}

#[derive(Default)]
pub struct RoutineLookup<'a> {
    tiers: Vec<RoutineSource<'a>>,
}

impl<'a> RoutineLookup<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_dat(mut self, schedulers: &'a [Scheduler]) -> Self {
        self.tiers.push(RoutineSource::Dat(schedulers));
        self
    }

    pub fn with_actor(mut self, routines: &'a HashMap<ffxi_dat::datid::DatId, Scheduler>) -> Self {
        self.tiers.push(RoutineSource::Actor(routines));
        self
    }

    /// A lookup that tries `first`'s tiers, then this one's. A 0x3C child's hold resolves its
    /// root on the caster and the links beneath it through the file and global dir as well.
    fn after(&self, first: &RoutineLookup<'a>) -> RoutineLookup<'a> {
        let copy = |tier: &RoutineSource<'a>| match tier {
            RoutineSource::Dat(list) => RoutineSource::Dat(list),
            RoutineSource::Actor(map) => RoutineSource::Actor(map),
        };
        RoutineLookup {
            tiers: first.tiers.iter().chain(&self.tiers).map(copy).collect(),
        }
    }

    pub fn get(&self, name: &[u8; 4]) -> Option<&'a Scheduler> {
        self.tiers.iter().find_map(|tier| match tier {
            RoutineSource::Dat(list) => list.iter().find(|s| &s.name == name),
            RoutineSource::Actor(map) => map.get(&ffxi_dat::datid::DatId::from_name(name)),
        })
    }

    /// Whether `root` or a routine it links on the same actor has a Motion stage.
    pub fn plays_motion(&self, root: [u8; 4]) -> bool {
        let mut seen = std::collections::HashSet::new();
        let mut pending = vec![root];
        while let Some(name) = pending.pop() {
            if !seen.insert(name) {
                continue;
            }
            for timed in self.get(&name).into_iter().flat_map(|r| &r.stages) {
                match timed.stage.kind {
                    StageKind::Motion => return true,
                    StageKind::SubRoutine | StageKind::BlockingSubRoutine => {
                        pending.push(timed.stage.id)
                    }
                    _ => {}
                }
            }
        }
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionStages {
    Play,

    // The caster's looping cast pose is owned by ffxi_actor_render::dispatch_action_overlay; a
    // cast routine's own Motion stage would replace it with a one-shot.
    Suppress,
}

// Monotonic so no two running routines — even two instances of the same file — ever share an id,
// which is what lets a LockLookAt task tell its own stage from another routine's identical one.
static NEXT_ROUTINE_INSTANCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// One routine a flatten compiled into a timeline: the routine itself (`parent` is `None`) or a
/// child it calls. A child gets no running entry of its own, so [`census`] reads its span here.
#[derive(Debug, Clone)]
pub struct RoutineCall {
    pub name: [u8; 4],
    /// The routine that called this one.
    pub parent: Option<[u8; 4]>,
    pub start_frame: u32,
    /// The authored end of the routine's own stages, including the calls it makes but not what
    /// those children run.
    pub end_frame: u32,
    /// The frame on which the routine has waited through its last record. A stage it started, or a
    /// child it calls, can run on past this frame.
    pub waits_end_frame: u32,
    /// The branches that must hold for the call to run.
    pub guards: Vec<Guard>,
}

// One running routine. Not a component on its own anymore: an entity can run several routines at
// once - retail runs a hit reaction alongside the swing that caused it (ActionTimer1 counted 2 and
// 3) - so the runtime keeps them in `ActiveSchedulers`, one entry per routine with its own
// frame clock.
#[derive(Debug, Clone)]
pub struct ActiveScheduler {
    pub stages: Vec<TimedStage>,

    /// One id for this running routine in [`crate::look_at_gates::LockLookAtInterval`] keys. The stages
    /// never change after construction, so `(instance, slot)` names one stage for the routine's life; the
    /// id itself belongs to the run, so it is taken (and re-taken) when an entry starts running.
    pub instance: u64,

    /// The routine's wire target (spell/victim/cutscene partner the actor acted on),
    /// resolved to an Entity when tracked; sound-origin and attach resolution fall
    /// back to the caster when None.
    pub target: Option<Entity>,

    pub elapsed: f32,

    pub cursor: usize,

    pub name: [u8; 4],

    /// The cutscene motion actor this routine was started for, as the wire value the
    /// cue named (the session matches the report against the same value it resolved
    /// the cue with): the SCHEDULOR and the file-routine motions (LOADEVENTSCHEDULER2
    /// non-fade, LOADEXTSCHEDULER, MAPSCHEDULOR; ffxi-event/src/cue.rs). `None` for
    /// routines no WAIT* hold waits on, so they do not report.
    pub cutscene_motion_actor: Option<kuluu_snapshot::CutsceneActor>,

    /// The key the finish report names when it is not `name`. An event emote plays its
    /// weapon routine but reports under the weapon-free routine
    /// (`ffxi_vocab::emote_anim::emote_routine`), the key kuluu-session arms its hold with.
    /// Only an emote sets it, so it also selects when the report goes out.
    pub cutscene_motion_key: Option<[u8; 4]>,

    /// Set once the finish report went out: the routine lingers past the report
    /// (for the post-finish TTL, or an emote for its clip), so it fires once.
    pub done_reported: bool,

    /// The control-flow decisions that admit or skip each stage, made at the routine's clock.
    pub branches: Branches,

    /// The per-routine task graph when this entry runs a spell or item completion. Its stages
    /// are appended to `stages` as they dispatch, so stage queries read the same timeline.
    pub tasks: Option<routine_tasks::RoutineTasks>,

    /// True for an item completion task graph, whose Motion stages play on their authored clock.
    item_motion: bool,

    /// True when each Motion stage fits one loop of its clip into the stage duration (see
    /// [`Self::fitting_motion_loops`]).
    fitted_motion: bool,

    /// Routine frames per frame of game time: each delay lasts its authored frames over this,
    /// and each Motion stage's clip plays this much faster. 1.0 except for the swings of a
    /// multi-swing attack round ([`crate::melee_swing::follow_up_swing::round_swing_speed`]).
    speed: f32,

    /// True when a held look change that this routine releases also ends it
    /// ([`crate::held_look_change`]). Only the job-change caller sets it: the pinned install has
    /// spell and ability routines with the same busy stage and later fade-in.
    ends_on_held_look: bool,

    /// True when s2c 0x038 started this routine under a name other than `hov1`. The Config >
    /// Effects relation rows then leave its particles alone: a paired trial drew `hit2` with
    /// You -> you ON, and removed `hov1` under the same row.
    relation_exempt: bool,

    /// Whether a linked actor was event-hidden when an event cue started this routine, read
    /// from the entity table before that frame's show or hide cue applied. The reference's
    /// routine generator-start command reads actor state byte +0xb2 bit 0x2 at that point.
    /// `None` when no event cue started the routine; the effect gate then reads the model state.
    pub event_hidden_at_start: Option<bool>,

    /// The reaction level of the action request the routine runs under. It sets how strongly the
    /// flinch stages move the body, and level 0 plays no clip: s2c 0x03A types 6 and 9 build a
    /// request with no result. A routine with no request has level 1
    /// (docs/melee-reaction-motion-20261217.json `strength`).
    flinch_level: u8,

    /// True when the routine runs with no action request: s2c 0x038 starts it with a null one.
    /// Condition fields other than the caster's own then read 0 (see [`ConditionReader`]).
    no_action_request: bool,

    /// The action-result fields this routine reads from the s2c 0x028 action that started it
    /// (see [`ActionResultFields`]). Empty for every other routine.
    action_result: ActionResultFields,

    /// The targets of an area action. Empty for a routine with one target.
    targets: ActionTargets,

    /// The action whose routine started this one on another actor, or `None`.
    started_by: Option<StartingAction>,

    /// True when the routine was compiled with [`MotionStages::Suppress`]: the pose selector owns
    /// the actor's motion while it runs, so a routine it names plays its effects only.
    motion_suppressed: bool,

    /// A later event routine with a Motion stage started on the actor, so the Motion stages
    /// this one has left play nothing ([`ActiveSchedulers::supersede_event_motions`]).
    event_motions_superseded: bool,

    /// True for a routine cut down to its first Motion stages ([`Self::opening_motions`]).
    opening_motions_only: bool,

    /// The asset set of the effect DAT this routine came from. Stage consumers resolve against
    /// it before the entity's [`ActionAssets`], which keeps only its first writer: a Cure that
    /// starts while a Stone routine still runs must find its sounds in the Cure DAT.
    pub assets: Option<std::sync::Arc<ActionAssets>>,

    /// The actor root whose model DAT this routine came from, for the `init` and special-pose
    /// routines [`crate::ffxi_actor_render::tick_live_ffxi_actors`] starts on a tracked entity. A look
    /// rebuild replaces that root, and the reference releases the old model's routines with it.
    /// `None` for every other routine.
    pub model_root: Option<Entity>,

    /// True until the first tick of a routine that [`Self::ticking_this_update`] marked.
    first_tick_due: bool,

    /// The first frame of a looping routine (see [`Self::looping`]), copied back in when a
    /// pass ends. `None` for a routine that runs once.
    loop_start: Option<Box<ActiveScheduler>>,

    /// How this routine holds its caster and target busy, which holds the player's battle status
    /// ([`crate::self_battle_status`]).
    busy: RoutineBusy,

    /// The routines the flatten compiled into `stages`. Empty for a task graph and for a
    /// timeline built from one scheduler without its calls.
    pub calls: Vec<RoutineCall>,

    /// The stages that wait behind the routine's clock gates, which `stages` leaves out. Empty
    /// for a task graph and for a timeline built from one scheduler without its calls.
    gates: Vec<HeldPass>,
}

impl ActiveScheduler {
    /// Whether any stage starts or ends a camera route, which the camera tasks run instead.
    pub fn has_camera_route(&self) -> bool {
        self.stages.iter().any(|t| t.stage.kind.is_camera_route())
    }

    /// Identity belongs to the running routine, not to the data it was built from. An entry enqueued here
    /// may already carry an id handed out elsewhere - a clone, or a scheduler built before its turn - and
    /// two entries sharing one id also share `(instance, slot)`, so their look-lock tasks merge into one
    /// another's. Retail gives every fired stage its own task (FFXiMain.dll retail-2026-09: per-stage task
    /// constructors at RVA 0x5F4BC / RVA 0x5F4D2).
    fn stamp_running_instance(&mut self) {
        self.instance = NEXT_ROUTINE_INSTANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn from_scheduler(s: &Scheduler) -> Self {
        let mut branches = Branches::default();
        let mut compiled = if s.has_control_flow() {
            branches.parse(selected_stages(s).copied())
        } else {
            selected_stages(s)
                .copied()
                .map(|stage| (stage, Vec::new()))
                .collect()
        };
        compiled.sort_by_key(|(stage, _)| stage.frame);
        let (stages, guards) = compiled.into_iter().unzip();
        branches.stage_guards = guards;
        Self {
            instance: NEXT_ROUTINE_INSTANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            stages,
            elapsed: 0.0,
            cursor: 0,
            name: s.name,
            target: None,
            cutscene_motion_actor: None,
            cutscene_motion_key: None,
            done_reported: false,
            branches,
            tasks: None,
            item_motion: false,
            fitted_motion: false,
            speed: 1.0,
            ends_on_held_look: false,
            relation_exempt: false,
            event_hidden_at_start: None,
            flinch_level: DEFAULT_FLINCH_LEVEL,
            no_action_request: false,
            action_result: ActionResultFields::default(),
            targets: ActionTargets::default(),
            started_by: None,
            motion_suppressed: false,
            event_motions_superseded: false,
            opening_motions_only: false,
            assets: None,
            model_root: None,
            first_tick_due: false,
            loop_start: None,
            busy: RoutineBusy::None,
            calls: Vec::new(),
            gates: Vec::new(),
        }
    }

    // A retail effect routine's "main" scheduler delegates to sub-routines via 0x03 stages
    // (id = sub-scheduler name) — e.g. Cure's main calls tgt0, which holds the particle
    // spawns. Inline them at their call frame into one flat timeline.
    pub fn from_main(schedulers: &[Scheduler], name: &[u8; 4]) -> Option<Self> {
        Self::from_routine(&RoutineLookup::new().with_dat(schedulers), name)
    }

    pub fn from_routine(lookup: &RoutineLookup, name: &[u8; 4]) -> Option<Self> {
        Self::flatten(lookup, name, MotionStages::Play, None)
    }

    /// [`Self::from_routine`] for a routine that an s2c 0x028 action started, whose condition
    /// fields also answer that action's result for its target ([`ActionResultFields`]). A call
    /// into a switch on those fields then inlines, as the COR roll effect DATs do.
    pub fn from_action_routine(
        lookup: &RoutineLookup,
        name: &[u8; 4],
        action_result: ActionResultFields,
    ) -> Option<Self> {
        Self::from_area_action_routine(lookup, name, action_result, ActionTargets::default())
    }

    /// [`Self::from_action_routine`] with its Motion stages played or suppressed as `motion`
    /// says. An empty `action_result` compiles as [`Self::from_routine`] or
    /// [`Self::effects_only`] do.
    pub fn from_action_routine_with_motion(
        lookup: &RoutineLookup,
        name: &[u8; 4],
        motion: MotionStages,
        action_result: ActionResultFields,
    ) -> Option<Self> {
        Self::compile(
            lookup,
            name,
            motion,
            None,
            false,
            action_result,
            ActionTargets::default(),
        )
    }

    /// [`Self::from_action_routine`] for an action on `targets`.
    pub fn from_area_action_routine(
        lookup: &RoutineLookup,
        name: &[u8; 4],
        action_result: ActionResultFields,
        targets: ActionTargets,
    ) -> Option<Self> {
        Self::compile(
            lookup,
            name,
            MotionStages::Play,
            None,
            false,
            action_result,
            targets,
        )
    }

    /// [`Self::from_routine`] for a routine that runs with no action request, as s2c 0x038
    /// starts one. Every condition then decides (see [`ConditionReader`]), so its calls into
    /// switches such as `dada` -> `dam0` inline like any other call.
    pub fn without_action_request(lookup: &RoutineLookup, name: &[u8; 4]) -> Option<Self> {
        let mut active = Self::compile(
            lookup,
            name,
            MotionStages::Play,
            None,
            true,
            ActionResultFields::default(),
            ActionTargets::default(),
        )?;
        active.no_action_request = true;
        Some(active)
    }

    /// [`Self::from_routine`] for a file routine whose caster is known, with `caster` the
    /// caster's own routines. A 0x3C link then resolves only there and holds this routine
    /// until its child ends (see [`CASTER_BLOCKING_LINK_OPCODE`]).
    pub fn from_routine_with_caster(
        lookup: &RoutineLookup,
        caster: &RoutineLookup,
        name: &[u8; 4],
    ) -> Option<Self> {
        Self::flatten(lookup, name, MotionStages::Play, Some(caster))
    }

    /// The routine named `name` in `tree`, resolved from `from` and flattened to run. Its
    /// sub-routine calls resolve the same way from the routine's own directory.
    pub fn from_tree(tree: &RoutineTree, from: &[[u8; 4]], name: &[u8; 4]) -> Option<Self> {
        let scope = tree.scope(from, name)?;
        Self::from_routine(&RoutineLookup::new().with_dat(&scope), name)
    }

    pub fn effects_only(lookup: &RoutineLookup, name: &[u8; 4]) -> Option<Self> {
        Self::flatten(lookup, name, MotionStages::Suppress, None)
    }

    // research/xim Actor.kt displayAutoAttack — one swing enqueues TWO routines on the attacker: the
    // self-targeted voice routine (`atk0`) and the weapon swing (`ati0`/`bti0`/…). Their timelines
    // are merged into one entry so the swing's DamageCallback reports a single scheduler
    // name - the value PendingHitReaction arms with.
    pub fn effects_only_merged(lookup: &RoutineLookup, names: &[[u8; 4]]) -> Option<Self> {
        Self::merged_effects(lookup, names, None)
    }

    /// [`Self::effects_only_merged`] for a melee swing: the stages of `swing` start
    /// `SWING_BIRTH_TICKS` earlier. The other names keep their authored frames.
    pub fn effects_only_swing(
        lookup: &RoutineLookup,
        names: &[[u8; 4]],
        swing: [u8; 4],
    ) -> Option<Self> {
        Self::merged_effects(lookup, names, Some(swing))
    }

    fn merged_effects(
        lookup: &RoutineLookup,
        names: &[[u8; 4]],
        swing: Option<[u8; 4]>,
    ) -> Option<Self> {
        let first = *names.iter().find(|n| lookup.get(n).is_some())?;
        let mut body = RoutineBody::default();
        let mut compiled = Vec::new();
        for name in names {
            let birth_ticks = if swing == Some(*name) {
                SWING_BIRTH_TICKS
            } else {
                0
            };
            compile_root(
                lookup,
                None,
                name,
                birth_ticks,
                MotionStages::Suppress,
                &mut body,
                &mut compiled,
            );
        }
        let RoutineBody {
            stages,
            branches,
            calls,
            gates,
            ..
        } = body.with_stages(compiled);
        Some(Self {
            instance: NEXT_ROUTINE_INSTANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            stages,
            elapsed: 0.0,
            cursor: 0,
            name: first,
            target: None,
            cutscene_motion_actor: None,
            cutscene_motion_key: None,
            done_reported: false,
            branches,
            tasks: None,
            item_motion: false,
            fitted_motion: false,
            speed: 1.0,
            ends_on_held_look: false,
            relation_exempt: false,
            event_hidden_at_start: None,
            flinch_level: DEFAULT_FLINCH_LEVEL,
            no_action_request: false,
            action_result: ActionResultFields::default(),
            targets: ActionTargets::default(),
            started_by: None,
            motion_suppressed: true,
            event_motions_superseded: false,
            opening_motions_only: false,
            assets: None,
            model_root: None,
            first_tick_due: false,
            loop_start: None,
            busy: RoutineBusy::None,
            calls,
            gates,
        })
    }

    fn flatten(
        lookup: &RoutineLookup,
        name: &[u8; 4],
        motion: MotionStages,
        caster: Option<&RoutineLookup>,
    ) -> Option<Self> {
        Self::compile(
            lookup,
            name,
            motion,
            caster,
            false,
            ActionResultFields::default(),
            ActionTargets::default(),
        )
    }

    fn compile(
        lookup: &RoutineLookup,
        name: &[u8; 4],
        motion: MotionStages,
        caster: Option<&RoutineLookup>,
        inline_switches: bool,
        action_result: ActionResultFields,
        mut targets: ActionTargets,
    ) -> Option<Self> {
        lookup.get(name)?;
        let mut body = RoutineBody::default();
        let mut compiled = Vec::new();
        RoutineCompiler {
            lookup,
            caster,
            motion,
            inline_switches,
            fields: DecidableFields {
                model: true,
                action_result,
            },
            path: Vec::new(),
            scope: ProxyScope::default(),
            cursor: targets.cursor(),
            steps: &mut targets.steps,
            target: 0,
            branches: &mut body.branches,
            out: &mut compiled,
            calls: &mut body.calls,
            gates: &mut body.gates,
        }
        .inline(name, 0, 0, &[]);
        let RoutineBody {
            stages,
            stage_targets,
            branches,
            calls,
            gates,
        } = body.with_stages(compiled);
        targets.of_stage = stage_targets;
        Some(Self {
            instance: NEXT_ROUTINE_INSTANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            stages,
            elapsed: 0.0,
            cursor: 0,
            name: *name,
            target: None,
            cutscene_motion_actor: None,
            cutscene_motion_key: None,
            done_reported: false,
            branches,
            tasks: None,
            item_motion: false,
            fitted_motion: false,
            speed: 1.0,
            ends_on_held_look: false,
            relation_exempt: false,
            event_hidden_at_start: None,
            flinch_level: DEFAULT_FLINCH_LEVEL,
            no_action_request: false,
            action_result,
            targets,
            started_by: None,
            motion_suppressed: motion == MotionStages::Suppress,
            event_motions_superseded: false,
            opening_motions_only: false,
            assets: None,
            model_root: None,
            first_tick_due: false,
            loop_start: None,
            busy: RoutineBusy::None,
            calls,
            gates,
        })
    }

    /// An item completion `main` run by [`Self::task_graph`]. Its Motion stages play on their
    /// authored clock (docs/item-use-blocking-observations.json `item_motion_contract`).
    pub fn item_completion(lookup: &RoutineLookup) -> Option<Self> {
        Self::area_item_completion(lookup, ActionTargets::default())
    }

    /// [`Self::item_completion`] for an item used on `targets`.
    pub fn area_item_completion(lookup: &RoutineLookup, targets: ActionTargets) -> Option<Self> {
        let mut active = Self::area_task_graph(lookup, targets)?;
        active.item_motion = active.tasks.is_some();
        Some(active)
    }

    /// A completion `main` that runs its links as separate tasks, so blocking links hold their
    /// callers (see [`routine_tasks`]). Falls back to the flatten when the graph needs a feature
    /// the task executor does not model.
    pub fn task_graph(lookup: &RoutineLookup) -> Option<Self> {
        Self::area_task_graph(lookup, ActionTargets::default())
    }

    /// [`Self::task_graph`] for an action on `targets`.
    pub fn area_task_graph(lookup: &RoutineLookup, targets: ActionTargets) -> Option<Self> {
        Self::named_task_graph(lookup, b"main", targets)
    }

    /// A model routine that runs its links as separate tasks, as [`Self::task_graph`] does for a
    /// completion. Each call picks the random members again.
    pub fn model_task_graph(lookup: &RoutineLookup, name: &[u8; 4]) -> Option<Self> {
        Self::named_task_graph(lookup, name, ActionTargets::default())
    }

    fn named_task_graph(
        lookup: &RoutineLookup,
        name: &[u8; 4],
        targets: ActionTargets,
    ) -> Option<Self> {
        let Some(tasks) = routine_tasks::RoutineTasks::from_root(lookup, *name) else {
            return Self::from_area_action_routine(
                lookup,
                name,
                ActionResultFields::default(),
                targets,
            );
        };
        let mut active = Self::from_scheduler(&Scheduler {
            name: *name,
            stages: Vec::new(),
        });
        active.tasks = Some(tasks.on_targets(targets.cursor()));
        active.targets = targets;
        Some(active)
    }

    /// Marks a routine that a stage of a running routine starts, so [`tick_started_routines`]
    /// runs its first tick in the update of that stage. The reference runs a started routine's
    /// first update inside the start call (docs/charts/combat-counter-swing-start.md).
    pub fn ticking_this_update(mut self) -> Self {
        self.first_tick_due = true;
        self
    }

    /// Cuts a flattened routine down to the Motion stages of its first update, those before any
    /// delay. No later stage ends their clips. `None` when the first update starts no motion.
    pub fn opening_motions(mut self) -> Option<Self> {
        let keep: Vec<usize> = self
            .stages
            .iter()
            .enumerate()
            .filter(|(_, timed)| timed.frame == 0 && timed.stage.kind == StageKind::Motion)
            .map(|(index, _)| index)
            .collect();
        if keep.is_empty() {
            return None;
        }
        self.stages = keep.iter().map(|&index| self.stages[index]).collect();
        self.branches.stage_guards = keep
            .iter()
            .map(|&index| {
                self.branches
                    .stage_guards
                    .get(index)
                    .cloned()
                    .unwrap_or_default()
            })
            .collect();
        self.targets.of_stage = keep
            .iter()
            .map(|&index| self.targets.of_stage.get(index).copied().unwrap_or(0))
            .collect();
        self.targets.steps.clear();
        self.calls.clear();
        self.gates.clear();
        self.opening_motions_only = true;
        Some(self)
    }

    /// Attaches the asset set of the effect DAT this routine was read from.
    pub fn with_assets(mut self, assets: std::sync::Arc<ActionAssets>) -> Self {
        self.assets = Some(assets);
        self
    }

    /// Records the actor root whose model DAT this routine came from (see [`Self::model_root`]).
    pub fn with_model_root(mut self, root: Entity) -> Self {
        self.model_root = Some(root);
        self
    }

    /// Advances the task graph by `dt` seconds and returns the stages it dispatched, each
    /// stamped with the routine frame it dispatched on and appended to the timeline.
    pub fn tick_tasks(&mut self, dt: f32) -> Vec<(usize, TimedStage)> {
        let Some(tasks) = self.tasks.as_mut() else {
            return Vec::new();
        };
        let dispatched = tasks.tick(dt * ROUTINE_FPS);
        let frame = self.current_frame();
        dispatched
            .into_iter()
            .map(|(mut stage, target)| {
                stage.frame = frame;
                self.stages.push(stage);
                if !self.targets.is_empty() {
                    self.targets.of_stage.push(target);
                }
                self.cursor = self.stages.len();
                (self.stages.len() - 1, stage)
            })
            .collect()
    }

    /// Names the action that started this routine on another actor.
    pub fn with_starting_action(mut self, action: Option<StartingAction>) -> Self {
        self.started_by = action;
        self
    }

    /// The event of one due stage. A damage callback reports as the starting action's own.
    fn stage_event(
        &self,
        entity: Entity,
        stage_slot: usize,
        stage: TimedStage,
    ) -> SchedulerStageEvent {
        let (actor, target, scheduler) = match self.started_by {
            Some(action) if stage.stage.kind == StageKind::DamageCallback => {
                (action.caster, action.target, action.scheduler)
            }
            _ => (entity, self.stage_target(stage_slot), self.name),
        };
        SchedulerStageEvent {
            identity: RoutineStageIdentity {
                routine_instance: self.instance,
                stage_slot,
            },
            actor,
            target,
            stage: self.sent_stage(stage),
            scheduler,
        }
    }

    pub fn with_target(mut self, target: Option<Entity>) -> Self {
        self.target = target;
        self
    }

    /// Marks the routine as one that a released held look ends (see `ends_on_held_look`).
    pub fn ending_on_held_look(mut self) -> Self {
        self.ends_on_held_look = true;
        self
    }

    pub fn ends_on_held_look(&self) -> bool {
        self.ends_on_held_look
    }

    /// Marks the routine as started by s2c 0x038, so the Effects relation rows leave it alone.
    pub fn relation_exempt(mut self, exempt: bool) -> Self {
        self.relation_exempt = exempt;
        self
    }

    /// Marks the routine as one that an s2c 0x028 action started and that holds its caster and
    /// target busy until it ends ([`RoutineBusy::WholeRoutine`]).
    pub fn holding_busy(mut self) -> Self {
        self.busy = RoutineBusy::WholeRoutine;
        self
    }

    /// [`Self::holding_busy`] for a routine that also blocks its actor's standing swing
    /// ([`RoutineBusy::WholeRoutineBlockingSwing`]).
    pub fn holding_busy_and_swings(mut self) -> Self {
        self.busy = RoutineBusy::WholeRoutineBlockingSwing;
        self
    }

    /// Marks the routine as a melee swing whose busy stages hold its caster and target
    /// ([`RoutineBusy::Stages`]).
    pub fn holding_busy_by_stages(mut self) -> Self {
        self.busy = RoutineBusy::Stages;
        self
    }

    /// Marks the routine as a spell finish whose busy stages hold its caster and targets
    /// ([`RoutineBusy::FinishStages`]).
    pub fn holding_busy_by_finish_stages(mut self) -> Self {
        self.busy = RoutineBusy::FinishStages;
        self
    }

    /// Marks the routine as a mob skill finish whose busy stages hold its caster and targets
    /// ([`RoutineBusy::SkillStages`]).
    pub fn holding_busy_by_skill_stages(mut self) -> Self {
        self.busy = RoutineBusy::SkillStages;
        self
    }

    /// Whether this routine keeps the actor that runs it busy now. The time a finished routine
    /// lingers for its post-finish TTL does not count.
    pub fn holds_actor_busy(&self) -> bool {
        self.holds_busy(Self::actor_in_busy_stage)
    }

    /// Whether this routine keeps `target`, one of [`Self::all_targets`], busy now.
    pub fn holds_target_busy(&self, target: Entity) -> bool {
        self.holds_busy(|routine| routine.target_in_busy_stage(target))
    }

    fn holds_busy(&self, in_busy_stage: impl Fn(&Self) -> bool) -> bool {
        match self.busy {
            RoutineBusy::None => false,
            RoutineBusy::WholeRoutine | RoutineBusy::WholeRoutineBlockingSwing => {
                !self.finished() || self.current_frame() < self.end_frame()
            }
            RoutineBusy::Stages => in_busy_stage(self),
            RoutineBusy::FinishStages | RoutineBusy::SkillStages => {
                self.elapsed == 0.0 || in_busy_stage(self)
            }
        }
    }

    /// The authored busy stages that run now, whatever started the routine: each stage's slot and
    /// whom it holds.
    fn busy_stages_now(&self) -> impl Iterator<Item = (usize, BusyHold)> + '_ {
        let frame = self.current_frame();
        self.stages
            .iter()
            .enumerate()
            .filter(move |(slot, t)| {
                self.branches.stage_admitted(*slot) == Some(true)
                    && t.frame <= frame
                    && frame < t.frame + t.stage.duration_u32()
            })
            .filter_map(|(slot, t)| Some((slot, t.stage.busy_hold()?)))
    }

    /// Whether an authored busy stage holds the actor that runs this routine now.
    pub fn actor_in_busy_stage(&self) -> bool {
        self.busy_stages_now()
            .any(|(_, hold)| hold == BusyHold::Actor)
    }

    /// Whether an authored busy stage holds `target`, one of [`Self::all_targets`], now.
    pub fn target_in_busy_stage(&self, target: Entity) -> bool {
        self.busy_stages_now().any(|(slot, hold)| match hold {
            BusyHold::Actor => false,
            BusyHold::Target => self.stage_target(slot) == Some(target),
            BusyHold::EveryTarget => true,
        })
    }

    /// The frame on which this routine has waited through its own last record. The stages it
    /// started and the routines it calls do not extend it, so it can come before
    /// [`Self::end_frame`].
    fn waits_end_frame(&self) -> u32 {
        self.calls
            .iter()
            .filter(|call| call.parent.is_none())
            .map(|call| call.waits_end_frame)
            .max()
            .unwrap_or_else(|| {
                self.stages
                    .iter()
                    .map(|t| t.frame + t.stage.delay_u32())
                    .max()
                    .unwrap_or(0)
            })
    }

    /// The routine frame on which the busy stages that hold `who` have all ended, or None when
    /// none holds `who`. Logged so a trial can tell which stage ends a melee swing's hold.
    pub fn busy_end_frame(&self, who: BusyHold) -> Option<u32> {
        self.stages
            .iter()
            .enumerate()
            .filter(|(index, t)| {
                self.branches.stage_admitted(*index) != Some(false)
                    && t.stage.busy_hold() == Some(who)
            })
            .map(|(_, t)| t.frame + t.stage.duration_u32())
            .max()
    }

    /// Sets the reaction level the routine's flinch stages play at (see `flinch_level`).
    pub fn with_flinch_level(mut self, level: u8) -> Self {
        self.flinch_level = level;
        self
    }

    /// Marks the routine as one whose flinch stages play no clip.
    pub fn without_flinch(self) -> Self {
        self.with_flinch_level(0)
    }

    /// Marks a routine that was compiled as usual as one with no action request, as s2c 0x03A
    /// casts other than types 6 and 9 are. Its open condition fields then read 0, and its
    /// knockback stage takes level 1.
    pub fn marked_without_action_request(mut self) -> Self {
        self.no_action_request = true;
        self
    }

    /// Marks the routine as started by an s2c 0x028 action with these result fields. A routine
    /// compiled through [`Self::from_action_routine`] already carries them.
    pub fn with_action_result(mut self, action_result: ActionResultFields) -> Self {
        self.action_result = action_result;
        self
    }

    /// How this routine's condition fields read.
    pub fn condition_reader(&self) -> ConditionReader {
        ConditionReader {
            no_action_request: self.no_action_request,
            action_result: self.current_result(),
        }
    }

    /// Runs the routine `speed` times faster than its authored clock, Motion clips included.
    pub fn at_speed(mut self, speed: f32) -> Self {
        self.speed = speed;
        self
    }

    /// Starts the routine `frames` into its timeline, by the rule the reference has for a ship
    /// sequence that began long ago
    /// (docs/ship-sequence-seek-static-implement-084c-w610-20261226.json). Every stage before
    /// that frame runs at once, and only the kinds that leave something running act:
    ///
    /// - A Particle stage whose elements would all have expired starts nothing. For an auto-run
    ///   generator it still ends the instance that the model load started.
    /// - Stop, sound and pose stages do nothing.
    ///
    /// `assets` holds the generators of the routine's file.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn started_at_frame(mut self, frames: u32, assets: &ActionAssets) -> Self {
        for timed in self.stages.iter_mut().filter(|t| t.frame < frames) {
            let overshoot = (frames - timed.frame) as f32;
            let stage = &mut timed.stage;
            stage.kind = match stage.kind {
                StageKind::Particle => {
                    let (auto_run, continuous, life) = assets
                        .particle_def(stage.local_dir, &stage.id)
                        .map(|def| (def.auto_run, def.continuous, def.max_life_frames))
                        .or_else(|| {
                            assets
                                .sound_defs
                                .get(&stage.id)
                                .map(|def| (false, def.continuous, def.max_life_frames))
                        })
                        .unwrap_or((false, true, 0.0));
                    let endless = continuous || life == 0.0;
                    if endless || stage.duration_u32() as f32 + life >= overshoot {
                        StageKind::Particle
                    } else if auto_run {
                        StageKind::StopParticle
                    } else {
                        StageKind::Unknown
                    }
                }
                kind @ (StageKind::ParticleDampen
                | StageKind::GeneratorHandOff
                | StageKind::StartLoopingRoutine
                | StageKind::StopLinkedRoutine) => kind,
                _ => StageKind::Unknown,
            };
        }
        // Past its end the routine would be removed before its last starts read its assets.
        self.elapsed = frames.min(self.end_frame()) as f32 / ROUTINE_FPS;
        self
    }

    /// Makes every Motion stage of this routine play one loop of its primary clip in the stage
    /// duration, as [`crate::ffxi_actor_render::FfxiRenderActor::begin_fitted_motion`] does.
    pub fn fitting_motion_loops(mut self) -> Self {
        self.fitted_motion = true;
        self
    }

    /// Makes the routine restart from its first frame after each pass ([`loop_pass_frames`]),
    /// until a StopRoutine stage names it. This is the loop flag a stage 0x73 start sets
    /// (FFXiMain.dll 30261102_0 VA 0x10057C20,
    /// docs/door-type-lamp-light-routines-static-research-20261205.md rule 4). Call it after
    /// [`Self::with_target`] and [`Self::with_assets`]: every pass keeps both.
    pub fn looping(mut self) -> Self {
        self.loop_start = Some(Box::new(self.clone()));
        self
    }

    pub fn is_looping(&self) -> bool {
        self.loop_start.is_some()
    }

    /// Starts the next pass of a looping routine whose current pass has dispatched every stage
    /// and lasted [`loop_pass_frames`]. The time past that carries into the new pass, and the new
    /// pass is a new running instance. Returns whether a pass started.
    fn restart_if_ended(&mut self) -> bool {
        let Some(start) = self.loop_start.take() else {
            return false;
        };
        let period = loop_pass_frames(self.end_frame()) / ROUTINE_FPS;
        if !self.finished() || self.elapsed < period {
            self.loop_start = Some(start);
            return false;
        }
        let overrun = self.elapsed - period;
        *self = (*start).clone();
        self.loop_start = Some(start);
        self.elapsed = overrun;
        self.stamp_running_instance();
        true
    }

    pub fn name(&self) -> [u8; 4] {
        self.name
    }

    pub fn finished(&self) -> bool {
        !self.holds_clock_gate()
            && self.cursor >= self.stages.len()
            && !self.branches.pending()
            && self.tasks.as_ref().is_none_or(|tasks| tasks.is_empty())
    }

    /// Whether the routine's own records are done. A task graph ends here while a routine it
    /// started without blocking still runs; any other routine ends when it is [`Self::finished`].
    pub fn root_ended(&self) -> bool {
        self.tasks
            .as_ref()
            .map_or_else(|| self.finished(), |tasks| tasks.root_ended())
    }

    /// Whether this run still holds the context of the action that started it: a routine in it has
    /// a record left to wait through, or a task of its graph is alive. A stage that a record
    /// started does not hold it, and neither does [`POST_FINISH_TTL_SECS`].
    pub fn holds_action_context(&self) -> bool {
        if self.is_looping() {
            return false;
        }
        if self.holds_clock_gate() || self.branches.pending() {
            return true;
        }
        if self.tasks.is_some() {
            return !self.finished();
        }
        let waits_end = self
            .calls
            .iter()
            .filter(|call| self.branches.admitted(&call.guards) == Some(true))
            .map(|call| call.waits_end_frame)
            .max()
            .unwrap_or_else(|| self.waits_end_frame());
        self.current_frame() < waits_end
    }

    /// Whether the clock of this routine has passed one of its Motion stages.
    pub fn has_played_motion(&self) -> bool {
        self.stages
            .iter()
            .enumerate()
            .take(self.cursor)
            .any(|(index, t)| {
                t.stage.kind == StageKind::Motion
                    && self.branches.stage_admitted(index) != Some(false)
            })
    }

    /// Whether the event script that waits on this routine goes on. A routine wait ends with the
    /// routine's own records: a routine that it calls without blocking is a task of its own and
    /// can run on, as the 60 s light of the cast pose `cabk` does. The wait after an emote (0x99)
    /// ends once the emote has started and no busy stage of it holds the actor, even while its
    /// clip plays
    /// (docs/event-emote-wait-rule-implement-084c-w256-20261225.json).
    fn event_wait_over(&self) -> bool {
        if self.cutscene_motion_key.is_some() {
            self.current_frame() >= self.busy_end_frame(BusyHold::Actor).unwrap_or(0)
        } else {
            self.finished()
                || (self.tasks.is_none()
                    && self.calls.len() > 1
                    && !self.holds_clock_gate()
                    && self.current_frame() >= self.waits_end_frame())
        }
    }

    pub fn current_frame(&self) -> u32 {
        (self.elapsed * ROUTINE_FPS) as u32
    }

    /// True while this routine's AnimationLock interval covers `frame`: any AnimationLock stage with
    /// `stage.frame <= frame < stage.frame + duration_frames`. A routine with no
    /// lock stage locks nothing.
    pub fn locks_at(&self, frame: u32) -> bool {
        self.stages.iter().enumerate().any(|(index, t)| {
            self.branches.stage_admitted(index) == Some(true)
                && t.stage.kind == StageKind::AnimationLock
                && t.frame <= frame
                && frame < t.frame + t.stage.duration_u32()
        })
    }

    /// The target twin of [`Self::locks_at`]: true while a 0x08 interval covers `frame`, which locks the
    /// routine's targets and not the actor that runs it.
    pub fn locks_target_at(&self, frame: u32) -> bool {
        self.stages.iter().enumerate().any(|(index, t)| {
            self.branches.stage_admitted(index) == Some(true)
                && t.stage.kind == StageKind::TargetAnimationLock
                && t.frame <= frame
                && frame < t.frame + t.stage.duration_u32()
        })
    }

    /// The MovementLock twin of [`Self::locks_at`]: true while a 0x2E interval covers `frame`.
    /// A cast or a ranged aim never movement-locks a player (Unverified: hold a movement key
    /// through both in the reference and read the position), so only
    /// [`ActiveSchedulers::item_movement_locked_now`] holds one.
    pub fn movement_locks_at(&self, frame: u32) -> bool {
        self.stages.iter().enumerate().any(|(index, t)| {
            self.branches.stage_admitted(index) == Some(true)
                && t.stage.kind == StageKind::MovementLock
                && t.frame <= frame
                && frame < t.frame + t.stage.duration_u32()
        })
    }

    /// The 0x89 LockLookAt intervals covering `frame`, each identifying the stage that owns it: its slot
    /// in this routine's stages and this routine's instance. Retail runs one suppression task per fired
    /// stage (FFXiMain.dll retail-2026-09 RVA 0x5B14C), so callers need to tell two instances of the
    /// same stage apart, not just read frames.
    pub fn lock_look_at_intervals_at(
        &self,
        frame: u32,
    ) -> impl Iterator<Item = crate::look_at_gates::LockLookAtInterval> + '_ {
        self.stages
            .iter()
            .enumerate()
            .filter(move |(index, t)| {
                self.branches.stage_admitted(*index) == Some(true)
                    && t.stage.kind == StageKind::LockLookAt
                    && t.frame <= frame
                    && frame < t.frame + t.stage.duration_u32()
            })
            .map(
                move |(stage_slot, t)| crate::look_at_gates::LockLookAtInterval {
                    routine_instance: self.instance,
                    stage_slot,
                    fire_frame: t.frame,
                    end_frame: t.frame + t.stage.duration_u32(),
                },
            )
    }

    /// Whether a 0xB5 stage covers `frame`, so the routine's actor starts no blink on it.
    pub fn blink_held_at(&self, frame: u32) -> bool {
        self.stages.iter().enumerate().any(|(index, t)| {
            self.branches.stage_admitted(index) == Some(true)
                && t.stage.kind == StageKind::BlinkHold
                && t.frame <= frame
                && frame < t.frame + t.stage.duration_u32()
        })
    }

    /// The 0x7A stage that holds this routine's actor on `frame`, with the actor that it holds to.
    /// The stage that fired last wins. A stage without a target holds nothing.
    fn target_point_at(&self, frame: u32) -> Option<(Entity, ffxi_dat::scheduler::TargetPoint)> {
        self.stages
            .iter()
            .enumerate()
            .filter(|(index, t)| {
                self.branches.stage_admitted(*index) == Some(true)
                    && t.frame <= frame
                    && frame < t.frame + t.stage.duration_u32()
            })
            .filter_map(|(index, t)| match t.stage.kind {
                StageKind::TargetPointHold(point) => {
                    Some((t.frame, self.stage_target(index)?, point))
                }
                _ => None,
            })
            .max_by_key(|(fired, ..)| *fired)
            .map(|(_, target, point)| (target, point))
    }

    pub fn actor_rotation_intervals_at(
        &self,
        frame: u32,
    ) -> impl Iterator<Item = (RoutineStageIdentity, u32, u32)> + '_ {
        self.stages
            .iter()
            .enumerate()
            .filter(move |(index, t)| {
                self.branches.stage_admitted(*index) == Some(true)
                    && t.stage.kind == StageKind::ActorRotation
                    && t.frame <= frame
                    && frame < t.frame + t.stage.duration_u32()
            })
            .map(move |(stage_slot, t)| {
                (
                    RoutineStageIdentity {
                        routine_instance: self.instance,
                        stage_slot,
                    },
                    t.frame,
                    t.frame + t.stage.duration_u32(),
                )
            })
    }

    /// Fold the 0x75 SetModelVisibility stages that have started by `frame` onto `state`, in
    /// timeline order, the later stage winning a slot (handler 0x1005BE14, pin 4cb22de). A
    /// duration-0 stage sets its slot for good: any nonzero value hides it. A timed stage hides
    /// the slot at its start; at expiry a zero value shows it and a nonzero value leaves it
    /// hidden. The duration is in reference frames times `time_scale`. An `if_engaged` stage
    /// applies only to an engaged actor, and a slot of [`VISIBILITY_SLOTS`] or more, or a
    /// negative one, has no part.
    pub fn fold_visibility_state_at(
        &self,
        frame: u32,
        engaged: bool,
        time_scale: f32,
        state: &mut [Option<bool>; VISIBILITY_SLOTS],
    ) {
        for (index, t) in self.stages.iter().enumerate() {
            if self.branches.stage_admitted(index) != Some(true)
                || t.stage.kind != StageKind::SetModelVisibility
                || t.frame > frame
            {
                continue;
            }
            let Some(mv) = t.stage.model_visibility else {
                continue;
            };
            if (mv.if_engaged && !engaged) || mv.slot as usize >= VISIBILITY_SLOTS {
                continue;
            }
            let timed_end = visibility_timed_end(t.frame, t.stage.duration_frames, time_scale);
            let hidden = match timed_end {
                None => mv.hidden,
                Some(end) => mv.hidden || frame < end,
            };
            state[mv.slot as usize] = Some(hidden);
        }
    }

    /// Fold the 0xA3 slot-hide stages that have started by `frame` onto `state`, the later stage
    /// winning a slot (handler 0x1005BEF4). The flag is separate from the 0x75 state: it acts at
    /// once, has no duration and no engaged gate, and a nonzero value hides while zero shows.
    pub fn fold_slot_hide_state_at(
        &self,
        frame: u32,
        state: &mut [Option<bool>; VISIBILITY_SLOTS],
    ) {
        for (index, t) in self.stages.iter().enumerate() {
            if self.branches.stage_admitted(index) != Some(true)
                || t.stage.kind != StageKind::SetModelSlotHide
                || t.frame > frame
            {
                continue;
            }
            let Some(mv) = t.stage.model_visibility else {
                continue;
            };
            if let Some(slot) = state.get_mut(mv.slot as usize) {
                *slot = Some(mv.hidden);
            }
        }
    }

    /// The routine timeline ends when its last stage ends, not when it starts: a trailing
    /// AnimationLock must keep the routine alive for its whole `duration_frames`.
    pub fn last_frame(&self) -> u32 {
        self.end_frame()
    }

    /// The frame at which this routine's effects end: the max over all stages of
    /// `stage.frame + stage.duration_frames`, a half-open bound like `locks_at`'s. A plain
    /// stage ends on its own fire frame; an AnimationLock keeps holding until
    /// `frame + duration_frames`, so retiring on the last stage's fire time would drop a long
    /// lock early (the post-finish TTL then counts from the wrong start). Measured over this
    /// entry's flattened stages, so inlined sub-routine calls count toward it.
    pub fn end_frame(&self) -> u32 {
        self.stages
            .iter()
            .enumerate()
            .filter(|(index, _)| self.branches.stage_admitted(*index) != Some(false))
            .map(|(_, stage)| stage.frame + stage.stage.duration_u32())
            .max()
            .unwrap_or(0)
            .max(self.branches.last_decision_frame())
    }
}

/// How a routine holds the busy count of its caster and target.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RoutineBusy {
    /// It holds nobody.
    #[default]
    None,
    /// It holds both from its start until its stages have all ended. Ability and item routines
    /// that an s2c 0x028 action started keep this until an observation of their own busy stages
    /// replaces it.
    WholeRoutine,
    /// [`Self::WholeRoutine`] for a weapon skill, dance or rune finish. Its actor draws no
    /// standing swing until the finish has waited through its own last record. The reference drops
    /// the block there, while called routines and started stages can still run
    /// (docs/finish-swing-block-and-busy-look-hold-implement-084c-w670-20261226.json).
    WholeRoutineBlockingSwing,
    /// Each busy stage holds its actor while its interval covers the routine's current frame
    /// ([`ffxi_dat::scheduler::SchedulerStage::busy_hold`]). Stage times are on the routine
    /// clock, so the hold ends on the same clip frame at any swing tempo. A melee swing holds so.
    Stages,
    /// [`Self::Stages`] for a spell finish. Its particles and sounds outlast its busy stages: a
    /// self Cure lets go after 1.9 s and ends after 5.2 s
    /// (docs/cure-finish-busy-hold-implement-2d89-w236-20261229.json). It also holds from the
    /// moment it is queued to its first update, as the reference does from the action packet to
    /// the start of the routine.
    FinishStages,
    /// [`Self::FinishStages`] for a mob skill finish, which plays no spell motion. The hold
    /// includes the stages of the routines it calls: a Forest Hare Dust Cloud lets go of its
    /// target after its called reaction's stage, 3.8 s, not after its own 0x56
    /// (docs/mob-skill-busy-hold-paired-implement-ae58-w17-20270102.json).
    SkillStages,
}

/// The routines an entity is running right now - one entry per routine. Retail's
/// AnimationLock is a refcount across overlapping routines, so the lock test is "any entry holds
/// its interval at its own current frame" rather than a separate counter. Stripped with
/// `ActionAssets`/`ActionTarget` when the last entry finishes.
#[derive(Component, Debug, Clone, Default)]
pub struct ActiveSchedulers {
    /// The running routines in the order they were queued.
    pub routines: Vec<ActiveScheduler>,
}

impl ActiveSchedulers {
    pub fn one(mut active: ActiveScheduler) -> Self {
        active.stamp_running_instance();
        Self {
            routines: vec![active],
        }
    }

    /// Multiple queued routines at once - the flush path for a batch of inserts that landed on
    /// an entity with no ActiveSchedulers yet (see `run_routine_on`'s pending-insert buffer):
    /// one component holding every routine instead of N deferred inserts where the last would
    /// have overwritten the rest.
    pub fn many(mut entries: Vec<ActiveScheduler>) -> Self {
        for entry in &mut entries {
            entry.stamp_running_instance();
        }
        Self { routines: entries }
    }

    /// Enqueue a routine alongside the running ones instead of replacing them.
    pub fn push(&mut self, mut active: ActiveScheduler) {
        active.stamp_running_instance();
        self.routines.push(active);
    }

    /// Whether any of these routines still holds an action context
    /// ([`ActiveScheduler::holds_action_context`]).
    pub fn holds_action_context(&self) -> bool {
        self.routines
            .iter()
            .any(ActiveScheduler::holds_action_context)
    }

    /// Whether the routine instance `instance` runs as an item task graph.
    /// Its Motion stages play on their authored clock, not at natural clip length.
    pub fn runs_item_tasks(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && r.item_motion)
    }

    /// Whether a routine still blocks its actor's standing swing
    /// ([`RoutineBusy::WholeRoutineBlockingSwing`]).
    pub fn blocks_standing_swing(&self) -> bool {
        self.routines.iter().any(|r| {
            r.busy == RoutineBusy::WholeRoutineBlockingSwing
                && r.current_frame() < r.waits_end_frame()
        })
    }

    /// Whether the routine instance `instance` holds only the first Motion stages of its file
    /// routine ([`ActiveScheduler::opening_motions`]).
    pub fn runs_opening_motions(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && r.opening_motions_only)
    }

    /// Whether an authored busy stage of a running routine holds this actor.
    pub fn in_busy_stage(&self) -> bool {
        self.routines
            .iter()
            .any(ActiveScheduler::actor_in_busy_stage)
    }

    /// Whether the routine instance `instance` is a melee swing
    /// ([`ActiveScheduler::holding_busy_by_stages`]).
    pub fn runs_melee_swing(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && r.busy == RoutineBusy::Stages)
    }

    /// Whether the routine instance `instance` is a spell finish
    /// ([`ActiveScheduler::holding_busy_by_finish_stages`]).
    pub fn runs_spell_finish(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && r.busy == RoutineBusy::FinishStages)
    }

    /// The clock speed of routine instance `instance` ([`ActiveScheduler::at_speed`]), or 1.0
    /// when no such routine runs.
    pub fn routine_speed(&self, instance: u64) -> f32 {
        self.routines
            .iter()
            .find(|r| r.instance == instance)
            .map_or(1.0, |r| r.speed)
    }

    /// Whether the routine instance `instance` fits its Motion loops to their stage durations.
    pub fn runs_fitted_motion(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && r.fitted_motion)
    }

    /// The stage id of the first Motion stage routine instance `instance` can play, skipping
    /// stages its branches have ruled out.
    pub fn first_motion_id(&self, instance: u64) -> Option<[u8; 4]> {
        let routine = self.routines.iter().find(|r| r.instance == instance)?;
        routine
            .stages
            .iter()
            .enumerate()
            .find(|(index, t)| {
                t.stage.kind == StageKind::Motion
                    && routine.branches.stage_admitted(*index) != Some(false)
            })
            .map(|(_, t)| t.stage.id)
    }

    /// Whether routine instance `instance` leaves its actor on the last frame of its final
    /// one-shot Motion stage: the last 0xBA stage it plays asks for the hold. The stage fires
    /// before the clip ends or on the same routine frame, so the caller decides when the motion
    /// starts.
    pub fn holds_motion_end(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .find(|r| r.instance == instance)
            .and_then(|r| {
                r.stages
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| r.branches.stage_admitted(*index) != Some(false))
                    .map(|(_, t)| t.stage.kind)
                    .rfind(|kind| {
                        matches!(kind, StageKind::MotionEndHold | StageKind::MotionEndRelease)
                    })
            })
            == Some(StageKind::MotionEndHold)
    }

    /// Whether the stage at `slot` is the last Motion stage routine instance `instance` will
    /// play: no later Motion stage remains that its branches have not ruled out.
    pub fn plays_final_motion(&self, instance: u64, slot: usize) -> bool {
        self.routines
            .iter()
            .find(|r| r.instance == instance)
            .is_some_and(|r| {
                r.stages
                    .iter()
                    .enumerate()
                    .skip(slot + 1)
                    .all(|(index, t)| {
                        t.stage.kind != StageKind::Motion
                            || r.branches.stage_admitted(index) == Some(false)
                    })
            })
    }

    /// Ends the Motion stages that older event routines have left once event routine `instance`,
    /// which must play a motion of its own, starts. Their other stages still run
    /// (docs/event36-gesture-handover-static-implement-084c-w189-20261224.json).
    pub fn supersede_event_motions(&mut self, instance: u64) {
        if self.first_motion_id(instance).is_none() {
            return;
        }
        for routine in &mut self.routines {
            if routine.instance < instance && routine.cutscene_motion_actor.is_some() {
                routine.event_motions_superseded = true;
            }
        }
    }

    /// Whether a later event routine took over the motion of routine instance `instance`.
    pub fn event_motions_superseded(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && r.event_motions_superseded)
    }

    /// Whether the routine instance `instance` was started by an event cue.
    pub fn runs_event_cue(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && r.cutscene_motion_actor.is_some())
    }

    /// Drop every routine an event cue started and report whether none remain.
    pub fn drop_event_routines(&mut self) -> bool {
        self.routines.retain(|r| r.cutscene_motion_actor.is_none());
        self.routines.is_empty()
    }

    /// Whether routine instance `instance` runs with no action request.
    pub fn routine_without_action_request(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && r.no_action_request)
    }

    /// Whether routine instance `instance` suppresses its Motion stages
    /// ([`ActiveScheduler::effects_only`]).
    pub fn routine_motion_suppressed(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && r.motion_suppressed)
    }

    /// The action result that routine instance `instance` reads, empty for one that no action
    /// started. A routine that one of its stages starts on the same actor reads the same one.
    pub fn routine_action_result(&self, instance: u64) -> ActionResultFields {
        self.routines
            .iter()
            .find(|r| r.instance == instance)
            .map_or_else(ActionResultFields::default, |r| r.current_result())
    }

    /// The reaction level the flinch stages of routine instance `instance` play at. An area
    /// action plays each target's own level.
    pub fn routine_flinch_level(&self, instance: u64) -> u8 {
        self.routines
            .iter()
            .find(|r| r.instance == instance)
            .map_or(DEFAULT_FLINCH_LEVEL, |r| {
                let target_level = (!r.targets.is_empty())
                    .then(|| r.current_result().hit_distortion)
                    .flatten();
                target_level.unwrap_or(r.flinch_level)
            })
    }

    pub fn runs_instance(&self, instance: u64) -> bool {
        self.routines.iter().any(|r| r.instance == instance)
    }

    /// Whether routine instance `instance` is exempt from the Effects relation rows.
    pub fn routine_relation_exempt(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && r.relation_exempt)
    }

    /// The effect DAT assets of the routine instance `instance`, when it was dispatched with them.
    pub fn routine_assets(&self, instance: u64) -> Option<&ActionAssets> {
        self.routines
            .iter()
            .find(|r| r.instance == instance)
            .and_then(|r| r.assets.as_deref())
    }

    /// The model root that routine instance `instance` plays on, when it has one.
    fn model_root_of(&self, instance: u64) -> Option<Entity> {
        self.routines
            .iter()
            .find(|r| r.instance == instance)
            .and_then(|r| r.model_root)
    }

    /// A shared handle to the same assets, for a routine started from one of its stages.
    fn routine_assets_handle(&self, instance: u64) -> Option<std::sync::Arc<ActionAssets>> {
        self.routines
            .iter()
            .find(|r| r.instance == instance)
            .and_then(|r| r.assets.clone())
    }

    /// True while any entry's AnimationLock interval covers its own current frame - the refcount>0
    /// test itself (ActionTimer1 reached 2 and 3 when a hit reaction overlapped a swing).
    pub fn is_locked_now(&self) -> bool {
        self.routines.iter().any(|r| r.locks_at(r.current_frame()))
    }

    /// The targets that these routines lock now ([`ActiveScheduler::locks_target_at`]). The reference counts
    /// that lock on the target, so ask every running actor, not only the target's own routines.
    pub fn locked_targets_now(&self) -> impl Iterator<Item = Entity> + '_ {
        self.routines
            .iter()
            .filter(|r| r.locks_target_at(r.current_frame()))
            .flat_map(|r| r.all_targets())
    }

    /// True while an item task graph's MovementLock interval covers its current frame. A user
    /// who runs through the finish stops there
    /// (docs/motion-standup-turn-ready-paired-implement-084c-w422-20261225.json
    /// `item_use_move_during_ready_pose`). Whether the lock stages of other routine kinds hold a
    /// player is not observed.
    pub fn item_movement_locked_now(&self) -> bool {
        self.routines
            .iter()
            .any(|r| r.item_motion && r.movement_locks_at(r.current_frame()))
    }

    /// Whether a running routine holds this entity's eye blink ([`ActiveScheduler::blink_held_at`]).
    /// The hold lasts only while its routine runs, so a stopped or replaced routine releases it.
    pub fn holds_blink_now(&self) -> bool {
        self.routines
            .iter()
            .any(|r| r.blink_held_at(r.current_frame()))
    }

    /// The 0x7A hold on this entity ([`ActiveScheduler::target_point_at`]), from the routine that
    /// was queued last. The hold lasts only while its routine runs.
    pub fn target_point_now(&self) -> Option<(Entity, ffxi_dat::scheduler::TargetPoint)> {
        self.routines
            .iter()
            .rev()
            .find_map(|r| r.target_point_at(r.current_frame()))
    }

    /// Every 0x89 LockLookAt interval this entity's running routines cover, each read at its own
    /// routine clock.
    pub fn lock_look_at_intervals_now(&self) -> Vec<crate::look_at_gates::LockLookAtInterval> {
        self.routines
            .iter()
            .flat_map(|r| r.lock_look_at_intervals_at(r.current_frame()))
            .collect()
    }

    /// Every 0xA9/0xAA ActorRotation interval this entity's running routines cover, each read at its
    /// own routine clock.
    pub fn actor_rotation_intervals_now(&self) -> Vec<(RoutineStageIdentity, u32, u32)> {
        self.routines
            .iter()
            .flat_map(|r| r.actor_rotation_intervals_at(r.current_frame()))
            .collect()
    }

    /// The hidden model-slot set this entity's running routines produce at their own current
    /// frame: the ranged slot (2) starts hidden - retail's default (research/xim ActorModel.kt
    /// getHiddenSlotIds: "Ranged is hidden by default") - then each routine's 0x75 stages apply
    /// in queue order, the last one on a slot winning ([`Self::fold_slot_toggles`]).
    pub fn hidden_model_slots_now(&self, engaged: bool) -> [bool; VISIBILITY_SLOTS] {
        let mut state = [None; VISIBILITY_SLOTS];
        self.fold_slot_toggles(engaged, &mut state);
        let mut hidden = [false; VISIBILITY_SLOTS];
        hidden[2] = true;
        for (slot, set) in state.iter().enumerate() {
            if let Some(h) = set {
                hidden[slot] = *h;
            }
        }
        hidden
    }

    /// Fold the 0x75 slot state of every running routine onto `state`, the newest routine last.
    pub fn fold_slot_toggles(&self, engaged: bool, state: &mut [Option<bool>; VISIBILITY_SLOTS]) {
        for r in &self.routines {
            r.fold_visibility_state_at(r.current_frame(), engaged, 1.0, state);
        }
    }

    /// Fold the 0xA3 slot-hide state of every running routine onto `state`, the newest routine last.
    pub fn fold_slot_hides(&self, state: &mut [Option<bool>; VISIBILITY_SLOTS]) {
        for r in &self.routines {
            r.fold_slot_hide_state_at(r.current_frame(), state);
        }
    }

    /// StopRoutine: drop every entry named `name`. xim stops each matching sequence on the
    /// same actor (EffectRoutineInstance.kt handleStopRoutineEffect); stop() just clears the remaining queue - it
    /// does not run the stopped routine's StopParticle stages, so no particle
    /// cleanup happens here either.
    pub fn remove_routine_named(&mut self, name: &[u8; 4]) {
        self.routines.retain(|r| r.name != *name);
    }

    /// Routine frames until the latest entry named `name` ends, or `None` when none runs.
    pub fn remaining_frames_named(&self, name: &[u8; 4]) -> Option<f32> {
        self.routines
            .iter()
            .filter(|r| r.name == *name)
            .map(|r| r.end_frame() as f32 - r.elapsed * ROUTINE_FPS)
            .reduce(f32::max)
            .map(|frames| frames.max(0.0))
    }

    /// 0x5E/0x6B stop action with no tag: clear the whole queue so the actor's pose
    /// falls back to its idle path (research/XiEvents/OpCodes/0x005E.md).
    pub fn stop_all(&mut self) {
        self.routines.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.routines.is_empty()
    }

    /// Read-only view of the queued routine names - the offline harnesses (and the rabbit
    /// tester's integration test) assert which reaction a victim actually got without needing
    /// to reach into the private vec.
    pub fn routine_names(&self) -> impl Iterator<Item = [u8; 4]> + '_ {
        self.routines.iter().map(|r| r.name)
    }

    /// True while an entry named `dead` has a Motion stage in its timeline but none has fired
    /// yet (the cursor has not passed the first one): the gap between the Defeated latch and
    /// the ded? fall-over starting. The pose pass holds idle across that window instead of
    /// flashing cor?. A `dead` routine with no Motion stage reports nothing.
    pub fn dead_fall_over_pending(&self) -> bool {
        self.routines.iter().any(|r| {
            ffxi_actor::actor_state::is_death_routine(r.name)
                && r.stages
                    .iter()
                    .position(|t| t.stage.kind == StageKind::Motion)
                    .is_some_and(|i| r.cursor <= i)
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct RoutineStageIdentity {
    pub routine_instance: u64,
    pub stage_slot: usize,
}

/// The action routine behind a routine that a 0x09 stage started. The results of an action belong
/// to its routines, not to an actor, so a damage callback of the started routine releases the
/// results of this one. 101 spell and monster skill files start the global `mdam` this way
/// (docs/charts/effects-target-damage-callback.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartingAction {
    pub caster: Entity,
    pub target: Option<Entity>,
    pub scheduler: [u8; 4],
}

#[derive(Message, Debug, Clone, Copy)]
pub struct SchedulerStageEvent {
    pub identity: RoutineStageIdentity,
    pub actor: Entity,

    /// The running routine's target, carried so consumers can resolve on-target
    /// semantics without a component read (and gate 0x4A player-only sounds).
    pub target: Option<Entity>,

    pub stage: TimedStage,

    pub scheduler: [u8; 4],
}

impl SchedulerStageEvent {
    /// The routine's target object. A routine that names no target acts on its own actor.
    pub fn routine_target(&self) -> Entity {
        self.target.unwrap_or(self.actor)
    }
}

/// The routine-DAT asset tier for `ev`: the emitting routine's own effect DAT assets when it
/// carries them, else the entity's [`ActionAssets`].
pub fn stage_dat_assets<'a>(
    ev: &SchedulerStageEvent,
    scheds: Option<&'a ActiveSchedulers>,
    entity_assets: Option<&'a ActionAssets>,
) -> Option<&'a ActionAssets> {
    scheds
        .and_then(|s| s.routine_assets(ev.identity.routine_instance))
        .or(entity_assets)
}

/// A cutscene motion routine the cue `(actor, key)` named has finished - or
/// could not be started at all: the host releases the event VM's pending hold
/// on the pair so the WAIT* past it advances. The actor is the wire value the
/// cue named, the same one the session resolved it against.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct CutsceneMotionDone {
    pub actor: kuluu_snapshot::CutsceneActor,

    pub key: [u8; 4],
}

/// A wire entity whose next model is still being built.
#[derive(Component, Debug, Clone, Copy)]
pub struct ActorBuildPending;

impl ActiveScheduler {
    /// Whether a script or an emote asked for this routine and its clock has not started. Such a
    /// request waits for a model that is being built, so the rebuild cannot drop its motion.
    /// Identified binary 30261102_0: the model teardown (0x10092900) keeps the actor's pending
    /// motion slot (+0x1BC).
    fn waits_for_model(&self) -> bool {
        self.elapsed == 0.0
            && (self.cutscene_motion_actor.is_some() || self.cutscene_motion_key.is_some())
    }
}

pub fn tick_active_schedulers(
    time: Res<Time>,
    routine_clock: Option<Res<RoutineClock>>,
    vana_clock: Option<Res<VanaClock>>,
    mut q: Query<(Entity, &mut ActiveSchedulers)>,
    mut writer: MessageWriter<SchedulerStageEvent>,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
    mut commands: Commands,
    #[cfg(not(target_arch = "wasm32"))] q_children: Query<&Children>,
    #[cfg(not(target_arch = "wasm32"))] q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    q_world: Query<&kuluu_render_core::components::WorldEntity>,
    q_building: Query<(), With<ActorBuildPending>>,
    scene: Option<Res<SceneState>>,
) {
    let dt = routine_delta_secs(&time, routine_clock.as_deref());
    for (entity, mut scheds) in &mut q {
        #[cfg(not(target_arch = "wasm32"))]
        let mut context = q_children
            .get(entity)
            .ok()
            .and_then(|children| children.iter().find_map(|child| q_render.get(child).ok()))
            .map_or_else(ModelRoutineContext::default, ModelRoutineContext::of_actor);
        #[cfg(target_arch = "wasm32")]
        let mut context = ModelRoutineContext::default();
        add_world_fields(&mut context, q_world.get(entity).ok(), scene.as_deref());
        let mut passes = Vec::new();
        let building = q_building.contains(entity);
        for sched in &mut scheds.routines {
            if building && sched.waits_for_model() {
                continue;
            }
            tick_routine(sched, entity, dt, context, &mut writer, &mut motion_done);
            if let Some(clock) = vana_clock.as_deref().filter(|_| sched.holds_clock_gate()) {
                passes.extend(sched.open_clock_gates(clock_ticks(clock)));
            }
        }
        for pass in passes {
            scheds.push(pass);
        }

        scheds.routines.retain(|sched| {
            if !sched.finished() || sched.is_looping() {
                return true;
            }
            let finish_secs = sched.end_frame() as f32 / ROUTINE_FPS;
            sched.elapsed < finish_secs + POST_FINISH_TTL_SECS
        });
        if scheds.routines.is_empty() {
            commands
                .entity(entity)
                .remove::<(ActiveSchedulers, ActionAssets, ActionTarget)>();
        }
    }
}

fn add_world_fields(
    context: &mut ModelRoutineContext,
    world: Option<&kuluu_render_core::components::WorldEntity>,
    scene: Option<&SceneState>,
) {
    let Some(world) = world else {
        return;
    };
    context.act_index = Some(world.act_index);
    context.trust = scene.is_some_and(|scene| {
        scene
            .snapshot
            .entities
            .iter()
            .any(|record| record.id == world.id && record.char_flags.trust)
    });
}

/// Advances one routine by `dt` routine seconds at its own speed and writes its due stages.
fn tick_routine(
    sched: &mut ActiveScheduler,
    entity: Entity,
    dt: f32,
    context: ModelRoutineContext,
    writer: &mut MessageWriter<SchedulerStageEvent>,
    motion_done: &mut MessageWriter<CutsceneMotionDone>,
) {
    sched.first_tick_due = false;
    let dt = dt * sched.speed;
    sched.elapsed += dt;
    let frame_now = sched.current_frame();
    let reader = sched.condition_reader();
    sched.branches.decide_with(frame_now, |test| {
        reader
            .condition_field(context, test.field)
            .map(|value| test.matches(value))
    });

    let scheduler_name = sched.name;
    for (stage_slot, stage) in sched.tick_tasks(dt) {
        writer.write(sched.stage_event(entity, stage_slot, stage));
    }
    dispatch_due_stages(sched, entity, writer);
    if sched.restart_if_ended() {
        sched.branches.decide_with(sched.current_frame(), |test| {
            reader
                .condition_field(context, test.field)
                .map(|value| test.matches(value))
        });
        dispatch_due_stages(sched, entity, writer);
    }
    if !sched.done_reported && sched.event_wait_over() {
        if let Some(actor) = sched.cutscene_motion_actor {
            motion_done.write(CutsceneMotionDone {
                actor,
                key: sched.cutscene_motion_key.unwrap_or(scheduler_name),
            });
            sched.done_reported = true;
        }
    }
}

/// Gives each routine that [`ActiveScheduler::ticking_this_update`] marked its first tick. It runs
/// after each step that starts such routines, in the update of the starting stage.
pub fn tick_started_routines(
    time: Res<Time>,
    routine_clock: Option<Res<RoutineClock>>,
    mut q: Query<(Entity, &mut ActiveSchedulers)>,
    mut writer: MessageWriter<SchedulerStageEvent>,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
    #[cfg(not(target_arch = "wasm32"))] q_children: Query<&Children>,
    #[cfg(not(target_arch = "wasm32"))] q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    q_world: Query<&kuluu_render_core::components::WorldEntity>,
    scene: Option<Res<SceneState>>,
) {
    let dt = routine_delta_secs(&time, routine_clock.as_deref());
    for (entity, mut scheds) in &mut q {
        // A read first, so an entity with no new routine is not marked changed.
        if !scheds.routines.iter().any(|sched| sched.first_tick_due) {
            continue;
        }
        #[cfg(not(target_arch = "wasm32"))]
        let mut context = q_children
            .get(entity)
            .ok()
            .and_then(|children| children.iter().find_map(|child| q_render.get(child).ok()))
            .map_or_else(ModelRoutineContext::default, ModelRoutineContext::of_actor);
        #[cfg(target_arch = "wasm32")]
        let mut context = ModelRoutineContext::default();
        add_world_fields(&mut context, q_world.get(entity).ok(), scene.as_deref());
        for sched in &mut scheds.routines {
            if sched.first_tick_due {
                tick_routine(sched, entity, dt, context, &mut writer, &mut motion_done);
            }
        }
    }
}

/// Writes every stage of `sched` that is due at its current frame and admitted by its
/// branches, in timeline order.
fn dispatch_due_stages(
    sched: &mut ActiveScheduler,
    entity: Entity,
    writer: &mut MessageWriter<SchedulerStageEvent>,
) {
    let frame_now = sched.current_frame();
    while sched.cursor < sched.stages.len() {
        if sched.branches.stage_admitted(sched.cursor) == Some(false) {
            sched.cursor += 1;
            continue;
        }
        let next = sched.stages[sched.cursor];
        if sched.branches.stage_admitted(sched.cursor).is_none() || next.frame > frame_now {
            break;
        }
        writer.write(sched.stage_event(entity, sched.cursor, next));
        sched.cursor += 1;
    }
}

/// The stages that start and end routines on their own actor, applied in the order they were
/// written. A weapon DAT's draw routine ends its loop and starts it again on one frame, so a
/// start applied before that frame's stop would be removed by it.
///
/// Stage 0x73 starts the routine the stage names as a separate looping entry on the same
/// actor and target. The name resolves nearest-first from the directory the stage was
/// authored in, through the [`RoutineTree`] of the emitting routine's assets, else the
/// entity's. The new entry shares the emitting routine's assets. A tree without the name
/// starts nothing (docs/door-type-lamp-light-routines-static-research-20261205.md rule 4).
/// The new entry is pushed directly, so its frame-0 stages dispatch on the next tick.
///
/// 0x5F StopRoutine - the worm's dig (`ini1`) stops `init` and its pop-up stops `ini1` this way.
/// xim stops every sequence named by the stage on the same actor; here that is a plain removal
/// from the vec. The stopped routine's remaining stages simply never fire - including any 0x2D
/// StopParticle, which retail does not run for a stopped sequence either (research/xim
/// EffectRoutineInstance.kt EffectSequence.stop). A 0x85 StopLinkedRoutine stops the named
/// routine on the same actor the same way; the Amaranth's death `kil1` ends its looping `lop1`.
pub fn dispatch_routine_control_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    mut q: Query<(&mut ActiveSchedulers, Option<&ActionAssets>)>,
) {
    for ev in events.read() {
        let kind = ev.stage.stage.kind;
        if !matches!(
            kind,
            StageKind::StartLoopingRoutine | StageKind::StopRoutine | StageKind::StopLinkedRoutine
        ) {
            continue;
        }
        let Ok((mut scheds, entity_assets)) = q.get_mut(ev.actor) else {
            continue;
        };
        if kind != StageKind::StartLoopingRoutine {
            scheds.remove_routine_named(&ev.stage.stage.id);
            continue;
        }
        let routine_assets = scheds.routine_assets_handle(ev.identity.routine_instance);
        let Some(tree) = routine_assets
            .as_deref()
            .or(entity_assets)
            .map(|assets| &assets.routine_tree)
        else {
            continue;
        };
        let from = tree
            .dir_of(&ev.scheduler, ev.stage.stage.local_dir)
            .unwrap_or_default();
        let Some(mut active) = ActiveScheduler::from_tree(tree, from, &ev.stage.stage.id) else {
            continue;
        };
        active = active.with_target(ev.target);
        if let Some(assets) = routine_assets {
            active = active.with_assets(assets);
        }
        // A loop belongs to the model whose routine started it, so a model rebuild ends it too.
        active.model_root = scheds.model_root_of(ev.identity.routine_instance);
        scheds.push(active.looping());
    }
}

const MAX_SUBROUTINE_DEPTH: usize = 6;

/// The global effect dir's `dada` is the swing impact carrier: every melee swing calls it at its
/// impact frame, and it holds the DamageCallback that hands off to the victim reaction.
/// When flattening cannot inline it (the global dir degraded to empty), the CALL survives as a
/// marker stage so `dispatch_damage_callback_stages` still fires on that frame.
pub const DADA_IMPACT_MARKER: [u8; 4] = *b"dada";

/// Account and install expansion masks a random block's gate tests. Bit `n` is an expansion
/// the player owns on the account and the installed client carries. Both default to the
/// recorded reference install mask `0x0FFF`.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExpansionEntitlement {
    pub account_mask: u32,
    pub install_mask: u32,
}

impl Default for ExpansionEntitlement {
    fn default() -> Self {
        Self {
            account_mask: 0x0FFF,
            install_mask: 0x0FFF,
        }
    }
}

impl ExpansionEntitlement {
    /// A gate bit opens when both the account and the install carry it.
    pub fn permits(self, bit: u32) -> bool {
        bit < 32
            && (self.account_mask & (1u32 << bit)) != 0
            && (self.install_mask & (1u32 << bit)) != 0
    }
}

/// The resource copy most recently synced, read by schedulers built outside a world.
static EXPANSION_ENTITLEMENT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(((0x0FFF_u64) << 32) | 0x0FFF_u64);

fn stored_entitlement() -> ExpansionEntitlement {
    let raw = EXPANSION_ENTITLEMENT.load(std::sync::atomic::Ordering::Relaxed);
    ExpansionEntitlement {
        account_mask: raw as u32,
        install_mask: (raw >> 32) as u32,
    }
}

pub fn sync_expansion_entitlement(entitlement: Res<ExpansionEntitlement>) {
    let raw = ((u64::from(entitlement.install_mask)) << 32) | u64::from(entitlement.account_mask);
    EXPANSION_ENTITLEMENT.store(raw, std::sync::atomic::Ordering::Relaxed);
}

// research/xim EffectRoutineParser.kt parseSection2 — a random block runs exactly one of its children
// per activation, and which one is not authored in the DAT.
static RANDOM_PICK_STATE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub fn next_random_pick(len: usize) -> usize {
    use std::sync::atomic::Ordering;
    let next = RANDOM_PICK_STATE
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |s| Some(lcg_next(s)))
        .unwrap_or(1);
    if len == 0 {
        0
    } else {
        ((next >> 33) as usize) % len
    }
}

fn selected_stages(s: &Scheduler) -> impl Iterator<Item = &TimedStage> {
    selected_stages_with(s, stored_entitlement())
}

/// One member per random block whose gate permits its expansion bit. A failed gate drops
/// every member of the block; the closer delay is already in the later stages' frames.
pub fn selected_stages_with(
    s: &Scheduler,
    entitlement: ExpansionEntitlement,
) -> impl Iterator<Item = &TimedStage> {
    let permitted = move |t: &TimedStage| {
        t.stage
            .random_gate_bit
            .is_none_or(|bit| entitlement.permits(bit))
    };
    let mut chosen: HashMap<u16, usize> = HashMap::new();
    let mut seen_in_group: HashMap<u16, usize> = HashMap::new();
    for t in s.stages.iter().filter(|t| permitted(t)) {
        if let Some(g) = t.stage.random_group {
            *seen_in_group.entry(g).or_insert(0) += 1;
        }
    }
    for (&g, &count) in &seen_in_group {
        chosen.insert(g, next_random_pick(count));
    }
    let mut index_in_group: HashMap<u16, usize> = HashMap::new();

    s.stages.iter().filter(move |t| {
        if !permitted(t) {
            return false;
        }
        let Some(group) = t.stage.random_group else {
            return true;
        };
        let index = index_in_group.entry(group).or_insert(0);
        let selected = chosen.get(&group) == Some(&*index);
        *index += 1;
        selected
    })
}

/// The ticks a routine's own waits have lost to the routines it started, carried as the walker
/// carries a deficit: each takes from the next wait, so a stage at the call's frame does not move.
struct CallCharge {
    /// The last stage frame before any charge.
    previous: u32,
    owed: u32,
    paid: u32,
}

impl CallCharge {
    fn starting_at(frame: u32) -> Self {
        Self {
            previous: frame,
            owed: 0,
            paid: 0,
        }
    }

    /// The frame a stage authored at `frame` runs on.
    fn apply(&mut self, frame: u32) -> u32 {
        let paid = frame.saturating_sub(self.previous).min(self.owed);
        self.previous = self.previous.max(frame);
        self.owed -= paid;
        self.paid += paid;
        frame.saturating_sub(self.paid)
    }

    fn add_call(&mut self) {
        self.owed += UPDATE_TICKS;
    }
}

/// Whether `name`, or a routine it starts in turn, places a generator or a sound in its first
/// update. After a caller's first update, the reference takes one update from the caller for each
/// such start and none for a start that places nothing
/// (docs/charts/combat-counter-swing-start.md). A routine the lookup lacks starts nothing.
/// `reaction_places` also counts a damage callback, whose reaction routine the call starts.
fn creates_in_first_update(
    lookup: &RoutineLookup,
    name: &[u8; 4],
    depth: usize,
    reaction_places: bool,
) -> bool {
    depth <= MAX_SUBROUTINE_DEPTH
        && lookup.get(name).is_some_and(|routine| {
            selected_stages(routine)
                .filter(|t| t.frame <= CALL_BIRTH_TICKS)
                .any(|t| match t.stage.kind {
                    StageKind::Particle | StageKind::SoundOnCaster | StageKind::SoundOnTarget => {
                        true
                    }
                    StageKind::SubRoutine | StageKind::SubRoutineOnTarget => {
                        creates_in_first_update(lookup, &t.stage.id, depth + 1, reaction_places)
                    }
                    StageKind::DamageCallback => reaction_places,
                    _ => false,
                })
        })
}

fn compile_root(
    lookup: &RoutineLookup,
    caster: Option<&RoutineLookup>,
    name: &[u8; 4],
    birth_ticks: u32,
    motion: MotionStages,
    body: &mut RoutineBody,
    out: &mut Vec<CompiledStage>,
) {
    let scope = ProxyScope::of_call(body.calls.len() as u32);
    RoutineCompiler {
        lookup,
        caster,
        motion,
        inline_switches: false,
        fields: DecidableFields::MODEL,
        path: Vec::new(),
        scope,
        cursor: TargetCursor::default(),
        steps: &mut Vec::new(),
        target: 0,
        branches: &mut body.branches,
        out,
        calls: &mut body.calls,
        gates: &mut body.gates,
    }
    .inline(name, 0, birth_ticks, &[]);
}

/// Opcodes 0x03 and 0x57 start the named routine as a new task and run its first update at
/// once, in the caller's frame, with that frame's full time step. In the pinned game
/// (30261102_0) the start path is 0x10056BB0 or 0x10056C70, then 0x100748C0, which calls the
/// task's update slot.
const CALL_START_OPCODES: [u8; 2] = [0x03, START_SUBROUTINE_OPCODE];

/// Ticks a called child has run by the end of its birth frame. Reference observation
/// (docs/melee-0x2b-frame-after-call-implement-ad37-w35-20261216.json): `dada` is first seen
/// at elapsed 6 in the frame after its call, so it ran 4 ticks (two frames of the 2-tick clock)
/// in the call frame. With 4, Kuluu's melee 0x2B frame matches the reference on every measured
/// player and Forest Hare row (docs/melee-0x2b-steady30-implement-ad37-w36-20261216.json).
pub(crate) const CALL_BIRTH_TICKS: u32 = 4;

/// The routine ticks of one update at 30 FPS with even frames.
const UPDATE_TICKS: u32 = 2;

/// Ticks a swing routine (`ati?` and its travel variants) has run by the end of its first frame,
/// beyond the one update that [`tick_active_schedulers`] gives it there. The reference starts it
/// from the voice routine, as a call, and first shows it with 4 ticks
/// (docs/charts/combat-counter-swing-start.md).
pub(crate) const SWING_BIRTH_TICKS: u32 = CALL_BIRTH_TICKS - UPDATE_TICKS;

/// Opcode 0x57 starts its named routine as a child task with the caller's caster and target, and
/// the caller continues on the same frame. The child evaluates its own conditions against that
/// caster (docs/model-routine-condition-observations.json `0x57_subroutine`), so a condition
/// routine it starts is inlined with its branches kept live.
const START_SUBROUTINE_OPCODE: u8 = 0x57;

/// Opcode 0x3C is a blocking link resolved on the caster actor. The pinned handler (game
/// 30261102_0, 0x1005D9C5) looks the name up through the actor that the 0x29 caster fade
/// colours, not the routine's file and not the target. An unresolved name runs nothing and
/// holds nothing; a resolved child holds the caller like 0x3B
/// (docs/survival-guide-departure-routine-hold-20261214.json). The handler also swaps caster
/// and target for the child; the flatten keeps the child on the caster.
pub const CASTER_BLOCKING_LINK_OPCODE: u8 = 0x3C;

struct RoutineCompiler<'a, 'd> {
    lookup: &'a RoutineLookup<'d>,
    /// The caster's own routines. When present, a 0x3C link resolves only there and holds the
    /// caller; when absent, the link inlines through `lookup` as every other link does.
    caster: Option<&'a RoutineLookup<'d>>,
    motion: MotionStages,
    /// True when every condition decides without a hit result, so calls into switches inline.
    inline_switches: bool,
    /// The condition fields this routine answers, which decide whether a called switch inlines.
    fields: DecidableFields,
    path: Vec<[u8; 4]>,
    /// The scope of the routine that is being inlined.
    scope: ProxyScope,
    /// The action's target cursor, and the frames at which it stepped.
    cursor: TargetCursor,
    steps: &'a mut Vec<(u32, usize)>,
    /// The target index of the routine that is being inlined.
    target: u8,
    branches: &'a mut Branches,
    out: &'a mut Vec<CompiledStage>,
    calls: &'a mut Vec<RoutineCall>,
    gates: &'a mut Vec<HeldPass>,
}

impl RoutineCompiler<'_, '_> {
    /// Compiles `routine` into a timeline of its own, with the settings and call path of this
    /// one.
    fn compile_apart(&self, name: &[u8; 4], routine: &Scheduler) -> RoutineBody {
        let mut body = RoutineBody::default();
        let mut compiled = Vec::new();
        RoutineCompiler {
            lookup: self.lookup,
            caster: self.caster,
            motion: self.motion,
            inline_switches: self.inline_switches,
            fields: self.fields,
            path: self.path.clone(),
            scope: self.scope,
            cursor: self.cursor.clone(),
            steps: &mut Vec::new(),
            target: self.target,
            branches: &mut body.branches,
            out: &mut compiled,
            calls: &mut body.calls,
            gates: &mut body.gates,
        }
        .inline_routine(name, routine, 0, 0, &[]);
        body.with_stages(compiled)
    }

    /// Enters the scope of a child that `link` starts and returns the caller's, which the call
    /// site puts back. Every routine inlined so far is in `calls` or still open in `path`.
    fn enter_child(&mut self, link: &TimedStage, guards: &[Guard]) -> ProxyScope {
        let call = (self.calls.len() + self.path.len()) as u32;
        let (child, inherit) = self.scope.of_child(&link.stage, call);
        if let Some(stage) = inherit {
            let inherit = TimedStage {
                stage,
                frame: link.frame,
            };
            self.out.push((inherit, guards.to_vec(), self.target));
        }
        std::mem::replace(&mut self.scope, child)
    }

    /// The stages of a routine in dispatch order, each with its target. The stages of a target
    /// block repeat for each target, one block length apart. The whole block runs here, before
    /// any routine it starts: the shipped blocks step to their last target before such a
    /// routine reaches a block of its own. A block without a label starts at the first stage.
    fn run_target_block(
        &mut self,
        stages: impl Iterator<Item = TimedStage>,
    ) -> Vec<(TimedStage, u8)> {
        let mut out: Vec<(TimedStage, u8)> = Vec::new();
        let mut label = None;
        let mut target = self.target;
        let mut shift = 0;
        for mut timed in stages {
            timed.frame += shift;
            match timed.stage.kind {
                StageKind::TargetLoopLabel => label = Some(out.len()),
                StageKind::TargetLoopNext => {
                    let first = label.map_or(0, |label| label + 1);
                    let block: Vec<_> = out[first..].iter().map(|(t, _)| *t).collect();
                    let start = label.map_or(0, |label: usize| out[label].0.frame);
                    let length = timed.frame - start;
                    let mut passed = 0;
                    loop {
                        let next = self.cursor.advance();
                        self.steps.push((timed.frame, self.cursor.at()));
                        let Some(next) = next else { break };
                        target = next;
                        passed += length;
                        out.extend(block.iter().map(|t| {
                            let frame = t.frame + passed;
                            (TimedStage { frame, ..*t }, target)
                        }));
                        timed.frame += length;
                        shift += length;
                    }
                }
                _ => {}
            }
            out.push((timed, target));
        }
        out
    }

    // Inlines `name` at `base_frame` into one timeline. Every stage carries the guards of the
    // branches that must hold for it to run: `outer` from the callers, then the routine's own.
    // A child started by a call has already run `birth_ticks` of its own time in the call frame.
    fn inline(&mut self, name: &[u8; 4], base_frame: u32, birth_ticks: u32, outer: &[Guard]) {
        if let Some(routine) = self.lookup.get(name) {
            self.inline_routine(name, routine, base_frame, birth_ticks, outer);
        }
    }

    fn inline_routine(
        &mut self,
        name: &[u8; 4],
        routine: &Scheduler,
        base_frame: u32,
        birth_ticks: u32,
        outer: &[Guard],
    ) {
        if self.path.len() > MAX_SUBROUTINE_DEPTH || self.path.contains(name) {
            return;
        }
        // A gate under a caller's branch stays an inert stage: the pass would outlive the
        // decision, and no shipped routine has one.
        if let Some(gated) = outer
            .is_empty()
            .then(|| routine.split_at_clock_gate())
            .flatten()
        {
            let body = self.compile_apart(name, &gated.after);
            self.gates.push(HeldPass {
                frame: base_frame + gated.gate_frame.saturating_sub(birth_ticks),
                window: gated.window,
                body,
                next_check: None,
            });
            self.inline_routine(name, &gated.before, base_frame, birth_ticks, outer);
            return;
        }
        let parent = self.path.last().copied();
        self.path.push(*name);
        let mut end_frame = base_frame;
        let mut waits_end_frame = base_frame;
        let caller_target = self.target;
        let place = |t: TimedStage| TimedStage {
            frame: base_frame + t.frame.saturating_sub(birth_ticks),
            stage: t.stage,
        };
        // No shipped routine has both control flow and a target block.
        let items: Vec<CompiledStage> = if routine.has_control_flow() {
            let stages = selected_stages(routine).copied().map(place);
            self.branches
                .parse_within(stages, outer)
                .into_iter()
                .map(|(t, guards)| (t, guards, caller_target))
                .collect()
        } else {
            let first_step = self.steps.len();
            let stages = self.run_target_block(selected_stages(routine).copied());
            for (frame, _) in &mut self.steps[first_step..] {
                *frame = base_frame + frame.saturating_sub(birth_ticks);
            }
            stages
                .into_iter()
                .map(|(t, target)| (place(t), outer.to_vec(), target))
                .collect()
        };
        // Frames a 0x3C link holds this routine. Every later record waits for it.
        let mut hold = 0;
        let mut charge = CallCharge::starting_at(base_frame);
        // A called child spends its birth ticks in the call frame, so its next update can charge.
        let first_update = base_frame + CALL_BIRTH_TICKS.saturating_sub(birth_ticks);
        for (mut timed, guards, target) in items {
            self.target = target;
            timed.frame = charge.apply(timed.frame + hold);
            self.scope.stamp(&mut timed.stage);
            end_frame = end_frame.max(timed.frame + timed.stage.duration_u32());
            waits_end_frame = waits_end_frame.max(timed.frame + timed.stage.delay_u32());
            if let Some(caster) = self.caster.filter(|_| {
                timed.stage.kind == StageKind::BlockingSubRoutine
                    && timed.stage.raw_type == CASTER_BLOCKING_LINK_OPCODE
            }) {
                // An unresolved link takes the no-child path: nothing runs and nothing holds. The
                // child body and its hold come from the caster tier, so a file routine of the same
                // name does not replace it. The child's own links reach past the caster, so they
                // inline through `lookup`.
                if let Some(child) = caster.get(&timed.stage.id) {
                    let caller = self.enter_child(&timed, &guards);
                    self.inline_routine(&timed.stage.id, child, timed.frame, 0, &guards);
                    self.scope = caller;
                    let reach = self.lookup.after(caster);
                    hold +=
                        routine_tasks::RoutineTasks::blocking_hold_frames(&reach, timed.stage.id)
                            .unwrap_or(0);
                }
                continue;
            }
            match timed.stage.kind {
                StageKind::SubRoutine | StageKind::BlockingSubRoutine => {
                    // A call under a branch of this routine is one case of a switch, which the
                    // flatten cannot decide.
                    if guards.len() == outer.len()
                        && timed.stage.kind == StageKind::SubRoutine
                        && CALL_START_OPCODES.contains(&timed.stage.raw_type)
                        && timed.frame > first_update
                        && creates_in_first_update(self.lookup, &timed.stage.id, 0, false)
                    {
                        charge.add_call();
                    }
                    // Other calls into a control-flow routine are switches whose conditions read
                    // per-hit results (ffxi-dat/src/scheduler.rs has_control_flow): inlining one
                    // here would leave every branch undecided, so the CALL survives as a marker
                    // stage. `dada`, the swing's impact carrier, tail-calls such switches, and
                    // with a degraded global dir its DamageCallback would otherwise vanish.
                    // A switch on caster fields alone, such as the `nrm0` ready sparks, is inlined.
                    match self.lookup.get(&timed.stage.id) {
                        Some(child)
                            if !self.inline_switches
                                && child.has_control_flow()
                                && timed.stage.raw_type != START_SUBROUTINE_OPCODE
                                && !self.fields.decides(child) =>
                        {
                            self.out.push((timed, guards, target))
                        }
                        None if timed.stage.id == DADA_IMPACT_MARKER => {
                            self.out.push((timed, guards, target))
                        }
                        _ => {
                            let birth = if timed.stage.kind == StageKind::SubRoutine
                                && CALL_START_OPCODES.contains(&timed.stage.raw_type)
                            {
                                CALL_BIRTH_TICKS
                            } else {
                                0
                            };
                            let caller = self.enter_child(&timed, &guards);
                            self.inline(&timed.stage.id, timed.frame, birth, &guards);
                            self.scope = caller;
                        }
                    }
                }
                StageKind::Motion if self.motion == MotionStages::Suppress => {}
                _ => self.out.push((timed, guards, target)),
            }
        }
        self.calls.push(RoutineCall {
            name: *name,
            parent,
            start_frame: base_frame,
            end_frame,
            waits_end_frame,
            guards: outer.to_vec(),
        });
        self.target = caller_target;
        self.path.pop();
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Queue a routine on an entity through commands so two routines landing on a not-yet-scheduled
/// entity in one system both survive: a deferred `insert(ActiveSchedulers::one)` would let the
/// second overwrite the first. Commands apply in order, so the push sees the component.
pub fn enqueue_routine(commands: &mut Commands, entity: Entity, active: ActiveScheduler) {
    commands
        .entity(entity)
        .entry::<ActiveSchedulers>()
        .or_default()
        .and_modify(move |mut scheds| scheds.push(active));
}

#[cfg(not(target_arch = "wasm32"))]
/// Ends every routine of `entity` that `names` lists, as a [`StageKind::StopRoutine`] stage does.
/// The removal is a command like [`enqueue_routine`], so it also ends a routine that an earlier
/// command of the same system queued, and never one queued after it.
pub fn end_routines(commands: &mut Commands, entity: Entity, names: &'static [[u8; 4]]) {
    if names.is_empty() {
        return;
    }
    commands
        .entity(entity)
        .entry::<ActiveSchedulers>()
        .and_modify(move |mut scheds| {
            for name in names {
                scheds.remove_routine_named(name);
            }
        });
}

/// Insert-or-push an ActiveScheduler onto `entity`. Push when the component already exists;
/// otherwise buffer into `pending_inserts` instead of issuing a deferred insert: two routines
/// queued on the same fresh entity in one batch would overwrite each other (last insert wins),
/// which would drop a queued knockback hit's damage reaction to the sway insert. The caller
/// must run [`flush_active_scheduler_inserts`] after all of its queueing.
///
/// Returns true when `entity` had no ActiveSchedulers yet (the insert was buffered), so sites
/// that attach entity-level side components can keep first-writer-wins for them.
pub fn queue_active_scheduler(
    entity: Entity,
    active: ActiveScheduler,
    q_scheds: &mut Query<&mut ActiveSchedulers>,
    pending_inserts: &mut HashMap<Entity, Vec<ActiveScheduler>>,
) -> bool {
    match q_scheds.get_mut(entity) {
        Ok(mut scheds) => {
            scheds.push(active);
            false
        }
        Err(_) => {
            pending_inserts.entry(entity).or_default().push(active);
            true
        }
    }
}

/// Apply the inserts buffered by `queue_active_scheduler` (see there for why): re-check for an
/// ActiveSchedulers that appeared since the call and merge into it, otherwise insert every
/// queued routine at once so none is lost to a deferred-command overwrite. Commands apply per
/// system, so within one batch only our own buffered inserts can change the answer between the
/// call and this flush.
pub fn flush_active_scheduler_inserts(
    pending: &mut HashMap<Entity, Vec<ActiveScheduler>>,
    q_active: &mut Query<&mut ActiveSchedulers>,
    commands: &mut Commands,
) {
    for (entity, entries) in std::mem::take(pending) {
        match q_active.get_mut(entity) {
            Ok(mut scheds) => {
                for entry in entries {
                    scheds.push(entry);
                }
            }
            Err(_) => {
                commands
                    .entity(entity)
                    .insert(ActiveSchedulers::many(entries));
            }
        }
    }
}
