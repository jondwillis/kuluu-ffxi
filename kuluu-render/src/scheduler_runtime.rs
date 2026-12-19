use std::collections::{HashMap, HashSet};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use crate::components::{IsSelf, WorldEntity};
#[cfg(not(target_arch = "wasm32"))]
use crate::cutscene_camera::CutsceneCameraTasks;
#[cfg(not(target_arch = "wasm32"))]
use crate::rotation_drives::{
    heading_of, ActorAirborne, ActorRotationDrive, PendingTurn, PlanTurn, SelfAuthoredHeading,
};
#[cfg(not(target_arch = "wasm32"))]
use crate::scene::BakedActor;
use crate::snapshot::EVENT_LOG_CAP;
use bevy::prelude::*;
use ffxi_actor::actor_state;
use ffxi_dat::generator::Generator;
use ffxi_dat::kind::ChunkKind;
use ffxi_dat::scheduler::{ModelVisibility, Scheduler, StageKind, TimedStage};
#[cfg(test)]
use ffxi_dat::scheduler::{
    CF_COMPARE_VALUE_OP, CF_FIELD_SELECTOR_OP, CF_MASK_TEST_OP, CONTROL_FLOW_BLOCK_CLOSE,
    CONTROL_FLOW_BLOCK_OPEN, CONTROL_FLOW_BRANCH_FALSE, CONTROL_FLOW_BRANCH_TRUE,
    CONTROL_FLOW_CONDITION,
};
use ffxi_dat::sep::Sep;
#[cfg(not(target_arch = "wasm32"))]
use ffxi_event::vm::scene::{EVENT_COORD_UNITS, EVENT_HEADING_UNITS};
#[cfg(not(target_arch = "wasm32"))]
use kuluu_snapshot::{CutsceneCue, ExtSchedulerMotion};

#[cfg(not(target_arch = "wasm32"))]
pub mod additional_effect;
mod control_flow;
#[cfg(not(target_arch = "wasm32"))]
mod death;
pub mod follow_up_swing;
mod job_change;
pub use job_change::JobChangeEffectPlugin;
#[cfg(test)]
mod event_routine_tests;
#[cfg(not(target_arch = "wasm32"))]
mod object_close;
#[cfg(not(target_arch = "wasm32"))]
pub use object_close::close_opened_objects;
mod paced_clock;
pub use paced_clock::{
    advance_routine_clock, routine_delta_secs, BaselineRoutineClockPlugin, PacedRoutineClock,
    RoutineClock,
};
#[cfg(all(test, not(target_arch = "wasm32")))]
mod caster_link_tests;
#[cfg(test)]
mod model_condition_tests;
#[cfg(not(target_arch = "wasm32"))]
mod routine_colour;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod routine_colour_tests;
mod routine_tasks;
#[cfg(not(target_arch = "wasm32"))]
pub use routine_colour::{RoutineActorColour, RoutineColourSystems};
pub mod routine_tree;
mod server_routine;
#[cfg(not(target_arch = "wasm32"))]
pub use server_routine::dispatch_server_actor_routines;
pub use server_routine::ServerActorRoutinePlugin;
mod zone_ambient;
use control_flow::{Branches, Guard};
pub use routine_tree::RoutineTree;
#[cfg(not(target_arch = "wasm32"))]
pub use zone_ambient::ZoneAmbientRoutineHost;
pub use zone_ambient::ZoneAmbientRoutinePlugin;

/// Model state already published by the actor pose owner, rather than a pending wire request.
#[derive(Clone, Copy, Debug, Default)]
struct ModelRoutineContext {
    displayed_mode: u8,

    /// The special mode applied before the current one, `None` before any change (reads as 8,
    /// as for a freshly spawned entity in the reference).
    previous_mode: Option<u8>,

    /// The caster's target index, for the ready-spark field. `None` when the routine runs on an
    /// entity without a world identity.
    act_index: Option<u16>,
}

// Condition field selectors a model routine reads from its caster
// (docs/model-routine-condition-observations.json `fields`).
const MODEL_FIELD_MODE: u32 = 0x3a;
const MODEL_FIELD_PREVIOUS_MODE: u32 = 0x3c;
// FFXiMain.dll 30261102_0 condition field 0x3D (read at VA 0x100629CD): 1 suppresses the global
// `nrm0` ready sparks. It reads 1 for a caster whose target index is 0x700 or above (pets and
// trusts). The reference also sets it for non-players with entity+0x12C bit 13 and exempts model
// 2348; neither condition has an identified meaning yet, so Kuluu reads only the index.
const MODEL_FIELD_READY_SPARKS_SUPPRESSED: u32 = 0x3d;
const FIRST_DYNAMIC_ACT_INDEX: u16 = 0x700;
// The value the previous-mode field reads when no mode was applied before.
const MODEL_NO_PREVIOUS_MODE: u32 = 8;

impl ModelRoutineContext {
    /// Whether `routine` tests at least one condition and every one reads a field of its caster
    /// that this context answers, so its branches can be decided where it is inlined. A
    /// condition word without a readable operand counts as an unknown field.
    fn decides(routine: &Scheduler) -> bool {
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
            && selectors.all(|selector| {
                matches!(
                    selector,
                    Some(
                        MODEL_FIELD_MODE
                            | MODEL_FIELD_PREVIOUS_MODE
                            | MODEL_FIELD_READY_SPARKS_SUPPRESSED
                    )
                )
            })
    }

    /// The mode state the actor pose owner published for the routines running on it.
    #[cfg(not(target_arch = "wasm32"))]
    fn of_actor(actor: &crate::ffxi_actor_render::FfxiRenderActor) -> Self {
        Self {
            displayed_mode: actor.inputs.special.sub,
            previous_mode: actor.inputs.special.previous_mode,
            act_index: None,
        }
    }

    fn field(self, selector: u32) -> Option<u32> {
        match selector {
            MODEL_FIELD_MODE => Some(u32::from(self.displayed_mode & 3)),
            MODEL_FIELD_PREVIOUS_MODE => Some(
                self.previous_mode
                    .map_or(MODEL_NO_PREVIOUS_MODE, |mode| u32::from(mode & 3)),
            ),
            MODEL_FIELD_READY_SPARKS_SUPPRESSED => self
                .act_index
                .map(|index| u32::from(index >= FIRST_DYNAMIC_ACT_INDEX)),
            _ => None,
        }
    }
}

// research/xim util/Fps.kt — `internalFps = 60.0` is the clock every effect routine and
// particle generator is authored against (poc/MainTool.kt internalLoop feeds the raw elapsed frames to
// EffectManager). Only the skeleton domain is halved: poc/ActorManager.kt updateAll "In game,
// skeletal animations are only updated every other frame", see SKELETON_FRAME_DIVISOR. DAT stage
// durations count whole frames of this clock; DAT transition fields (CompletionMotion's HalfFrames)
// count half-frames, so a stored V plays as V/2 whole frames at ROUTINE_FPS.
pub const ROUTINE_FPS: f32 = 60.0;

// research/xim poc/ActorManager.kt updateAll — `elapsedFrames / 2f` into updateAnimation.
pub const SKELETON_FRAME_DIVISOR: f32 = 2.0;

// The rate the retail/vanilla client renders at, distinct from the 60 fps routine clock above.
// Anything authored per *rendered* frame — cloud texture-coordinate velocities, the targeted
// nameplate pulse — advances on this one.
pub const RETAIL_FPS: f32 = 30.0;

const POST_FINISH_TTL_SECS: f32 = 2.0;

// The entity the running routines are aimed at. A single entity-level component (first writer
// wins; retail's per-sequence target context is out of scope here), written in the same commands
// chain as `ActiveSchedulers` by every routine dispatcher and stripped with it at the post-finish
// TTL, so a routine never reads a predecessor's target.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ActionTarget(pub Option<Entity>);

// ffxi-dat/src/action.rs::resolve_stage_to_se yields `on_caster` straight from the stage kind:
// a 0x0A/0x53 SoundOnCaster emits at the source actor, a 0x0B SoundOnTarget at the primary
// target. `None` falls back to the caster so an untracked target never silences the SE.
pub fn sound_origin_entity(on_caster: bool, caster: Entity, target: Option<Entity>) -> Entity {
    if on_caster {
        caster
    } else {
        target.unwrap_or(caster)
    }
}

// research/xim poc/MainTool.kt resourceDependenciesLoaded systemEffects — ROM/0/0.DAT is loaded as XIM's `GlobalDirectory`, the
// system-effect resource dir every routine falls back to (the cast aura `ner1` and its `stbk`
// stop live there, not in the caster's DAT). `DatRoot::resolve(0)` yields exactly that file.
pub const GLOBAL_EFFECT_DIR_FILE_ID: u32 = 0;

// Install layouts whose VTABLE spreads the shared effect directories across ROM subdirectories
// keep a second half of that tree at id 216 (ROM/1/0.DAT) — `syst/effe`, home of the campfire
// flame sheets (`hi12`) zone generators link. Both halves load into one asset tier.
pub const GLOBAL_EFFECT_DIR_SECONDARY_FILE_ID: u32 = 216;

// The level-up effect DAT (s2c 0x029 BATTLE_MESSAGE msg_num=9): its type-0x01 marker is `lvup`,
// but the routine itself is named `main` — the effect-DAT pattern spell effects run, not a
// named-routine lookup. The sibling lvdw lives in ROM/13/34.DAT (file id 3309).
// .agents/skills/retail-observe/references/2026-09-26-level-up-effect-dat.md
pub const LEVEL_UP_EFFECT_DAT_ID: u32 = 3310;

#[derive(Resource, Default)]
pub struct GlobalEffectDir {
    pub schedulers: Vec<Scheduler>,
    pub assets: ActionAssets,
    /// ROM/0/0.DAT's folder tree, the global scope of a zone generator's resource links
    /// (`crate::mesh_link`). `None` when the file could not be read.
    #[cfg(not(target_arch = "wasm32"))]
    pub resource_tree: Option<Arc<crate::mesh_link::DatResourceTree>>,
}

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

    pub fn get(&self, name: &[u8; 4]) -> Option<&'a Scheduler> {
        self.tiers.iter().find_map(|tier| match tier {
            RoutineSource::Dat(list) => list.iter().find(|s| &s.name == name),
            RoutineSource::Actor(map) => map.get(&ffxi_dat::datid::DatId::from_name(name)),
        })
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
    instance: u64,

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

    /// Set once the finish report went out: the routine lingers past its last
    /// stage for the post-finish TTL, so the report fires exactly once.
    pub done_reported: bool,

    branches: Branches,

    /// The per-routine task graph when this entry runs a spell or item completion. Its stages
    /// are appended to `stages` as they dispatch, so stage queries read the same timeline.
    tasks: Option<routine_tasks::RoutineTasks>,

    /// True for an item completion task graph, whose Motion stages play on their authored clock.
    item_motion: bool,

    /// True when each Motion stage fits one loop of its clip into the stage duration (see
    /// [`Self::fitting_motion_loops`]).
    fitted_motion: bool,

    /// Routine frames per frame of game time: each delay lasts its authored frames over this,
    /// and each Motion stage's clip plays this much faster. 1.0 except for the swings of a
    /// multi-swing attack round ([`follow_up_swing::round_swing_speed`]).
    speed: f32,

    /// True when s2c 0x038 started this routine under a name other than `hov1`. The Config >
    /// Effects relation rows then leave its particles alone: a paired trial drew `hit2` with
    /// You -> you ON, and removed `hov1` under the same row.
    relation_exempt: bool,

    /// The asset set of the effect DAT this routine came from. Stage consumers resolve against
    /// it before the entity's [`ActionAssets`], which keeps only its first writer: a Cure that
    /// starts while a Stone routine still runs must find its sounds in the Cure DAT.
    assets: Option<std::sync::Arc<ActionAssets>>,

    /// The first frame of a looping routine (see [`Self::looping`]), copied back in when a
    /// pass ends. `None` for a routine that runs once.
    loop_start: Option<Box<ActiveScheduler>>,
}

impl ActiveScheduler {
    /// Whether any stage is a camera route, which the camera tasks run instead.
    fn has_camera_route(&self) -> bool {
        self.stages
            .iter()
            .any(|t| t.stage.kind == StageKind::CameraRoute)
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
            done_reported: false,
            branches,
            tasks: None,
            item_motion: false,
            fitted_motion: false,
            speed: 1.0,
            relation_exempt: false,
            assets: None,
            loop_start: None,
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

    pub fn effects_only(lookup: &RoutineLookup, name: &[u8; 4]) -> Option<Self> {
        Self::flatten(lookup, name, MotionStages::Suppress, None)
    }

    // research/xim Actor.kt displayAutoAttack — one swing enqueues TWO routines on the attacker: the
    // self-targeted voice routine (`atk0`) and the weapon swing (`ati0`/`bti0`/…). Their timelines
    // are merged into one entry so the swing's DamageCallback reports a single scheduler
    // name - the value PendingHitReaction arms with.
    pub fn effects_only_merged(lookup: &RoutineLookup, names: &[[u8; 4]]) -> Option<Self> {
        let first = *names.iter().find(|n| lookup.get(n).is_some())?;
        let mut branches = Branches::default();
        let mut compiled = Vec::new();
        for name in names {
            compile_root(
                lookup,
                None,
                name,
                MotionStages::Suppress,
                &mut branches,
                &mut compiled,
            );
        }
        compiled.sort_by_key(|(stage, _)| stage.frame);
        let (stages, guards) = compiled.into_iter().unzip();
        branches.stage_guards = guards;
        Some(Self {
            instance: NEXT_ROUTINE_INSTANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            stages,
            elapsed: 0.0,
            cursor: 0,
            name: first,
            target: None,
            cutscene_motion_actor: None,
            done_reported: false,
            branches,
            tasks: None,
            item_motion: false,
            fitted_motion: false,
            speed: 1.0,
            relation_exempt: false,
            assets: None,
            loop_start: None,
        })
    }

    fn flatten(
        lookup: &RoutineLookup,
        name: &[u8; 4],
        motion: MotionStages,
        caster: Option<&RoutineLookup>,
    ) -> Option<Self> {
        lookup.get(name)?;
        let mut branches = Branches::default();
        let mut compiled = Vec::new();
        compile_root(lookup, caster, name, motion, &mut branches, &mut compiled);
        compiled.sort_by_key(|(stage, _)| stage.frame);
        let (stages, guards) = compiled.into_iter().unzip();
        branches.stage_guards = guards;
        Some(Self {
            instance: NEXT_ROUTINE_INSTANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            stages,
            elapsed: 0.0,
            cursor: 0,
            name: *name,
            target: None,
            cutscene_motion_actor: None,
            done_reported: false,
            branches,
            tasks: None,
            item_motion: false,
            fitted_motion: false,
            speed: 1.0,
            relation_exempt: false,
            assets: None,
            loop_start: None,
        })
    }

    /// An item completion `main` run by [`Self::task_graph`]. Its Motion stages play on their
    /// authored clock (docs/item-use-blocking-observations.json `item_motion_contract`).
    pub fn item_completion(lookup: &RoutineLookup) -> Option<Self> {
        let mut active = Self::task_graph(lookup)?;
        active.item_motion = active.tasks.is_some();
        Some(active)
    }

    /// A completion `main` that runs its links as separate tasks, so blocking links hold their
    /// callers (see [`routine_tasks`]). Falls back to the flatten when the graph needs a feature
    /// the task executor does not model.
    pub fn task_graph(lookup: &RoutineLookup) -> Option<Self> {
        let Some(tasks) = routine_tasks::RoutineTasks::from_main(lookup) else {
            return Self::from_routine(lookup, b"main");
        };
        let mut active = Self::from_scheduler(&Scheduler {
            name: *b"main",
            stages: Vec::new(),
        });
        active.tasks = Some(tasks);
        Some(active)
    }

    /// Attaches the asset set of the effect DAT this routine was read from.
    pub fn with_assets(mut self, assets: std::sync::Arc<ActionAssets>) -> Self {
        self.assets = Some(assets);
        self
    }

    /// Advances the task graph by `dt` seconds and returns the stages it dispatched, each
    /// stamped with the routine frame it dispatched on and appended to the timeline.
    fn tick_tasks(&mut self, dt: f32) -> Vec<(usize, TimedStage)> {
        let Some(tasks) = self.tasks.as_mut() else {
            return Vec::new();
        };
        let dispatched = tasks.tick(dt * ROUTINE_FPS);
        let frame = self.current_frame();
        dispatched
            .into_iter()
            .map(|mut stage| {
                stage.frame = frame;
                self.stages.push(stage);
                self.cursor = self.stages.len();
                (self.stages.len() - 1, stage)
            })
            .collect()
    }

    pub fn with_target(mut self, target: Option<Entity>) -> Self {
        self.target = target;
        self
    }

    /// Marks the routine as started by s2c 0x038, so the Effects relation rows leave it alone.
    pub fn relation_exempt(mut self, exempt: bool) -> Self {
        self.relation_exempt = exempt;
        self
    }

    /// Runs the routine `speed` times faster than its authored clock, Motion clips included.
    pub fn at_speed(mut self, speed: f32) -> Self {
        self.speed = speed;
        self
    }

    /// Makes every Motion stage of this routine play one loop of its primary clip in the stage
    /// duration, as [`crate::ffxi_actor_render::FfxiRenderActor::begin_fitted_motion`] does.
    pub fn fitting_motion_loops(mut self) -> Self {
        self.fitted_motion = true;
        self
    }

    /// Makes the routine restart from its first frame each time it reaches its end frame,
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
    /// and reached its end frame. The time past the end carries into the new pass, and the new
    /// pass is a new running instance. Returns whether a pass started.
    fn restart_if_ended(&mut self) -> bool {
        let Some(start) = self.loop_start.take() else {
            return false;
        };
        // A routine with no length would restart on every tick; one frame is the shortest pass.
        let period = self.end_frame().max(1) as f32 / ROUTINE_FPS;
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
        self.cursor >= self.stages.len()
            && !self.branches.pending()
            && self.tasks.as_ref().is_none_or(|tasks| tasks.is_empty())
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

    /// The MovementLock twin of [`Self::locks_at`]: true while a 0x2E interval covers `frame`.
    /// Parsed as data; players are never movement-locked by a routine (record:
    /// .agents/skills/retail-observe/references/2026-09-21-action-confirm-and-locks.md,
    /// "Players are never movement-locked by a cast or a ranged aim").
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

    /// The 0x75 SetModelVisibility overrides live at `frame`
    /// (`stage.frame <= frame < stage.frame + duration_frames`), in timeline order. The render
    /// layer folds them into the actor's hidden-slot set (research/xim EffectRoutineInstance.kt
    /// handleSetModelVisibilityRoutine: each stage sets one model slot's visibility for the
    /// stage's duration).
    pub fn for_each_visibility_override_at(&self, frame: u32, mut f: impl FnMut(&ModelVisibility)) {
        for (index, t) in self.stages.iter().enumerate() {
            if self.branches.stage_admitted(index) == Some(true)
                && t.stage.kind == StageKind::SetModelVisibility
                && t.frame <= frame
                && frame < t.frame + t.stage.duration_u32()
            {
                if let Some(mv) = t.stage.model_visibility {
                    f(&mv);
                }
            }
        }
    }

    /// The one-frame 0x75 SetModelVisibility stages that have started by `frame`, in timeline
    /// order. A stage that lasts one frame sets a slot's state and does not expire with the
    /// routine: a model's `init` calls `wof4` (one frame) to hide its slot 4 prop until an event
    /// routine calls `won4`. Longer stages are intervals and are left to
    /// [`Self::for_each_visibility_override_at`].
    pub fn for_each_started_slot_toggle(&self, frame: u32, mut f: impl FnMut(&ModelVisibility)) {
        for (index, t) in self.stages.iter().enumerate() {
            if self.branches.stage_admitted(index) == Some(true)
                && t.stage.kind == StageKind::SetModelVisibility
                && t.stage.duration_u32() <= 1
                && t.frame <= frame
            {
                if let Some(mv) = t.stage.model_visibility {
                    f(&mv);
                }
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

/// The routines an entity is running right now - one entry per routine. Retail's
/// AnimationLock is a refcount across overlapping routines, so the lock test is "any entry holds
/// its interval at its own current frame" rather than a separate counter. Stripped with
/// `ActionAssets`/`ActionTarget` when the last entry finishes.
#[derive(Component, Debug, Clone, Default)]
pub struct ActiveSchedulers {
    routines: Vec<ActiveScheduler>,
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

    /// Whether the routine instance `instance` runs as an item task graph.
    /// Its Motion stages play on their authored clock, not at natural clip length.
    pub fn runs_item_tasks(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && r.item_motion)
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

    /// Whether the routine instance `instance` was started by an event cue.
    pub fn runs_event_cue(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && r.cutscene_motion_actor.is_some())
    }

    /// Drop every routine an event cue started and report whether none remain.
    pub(crate) fn drop_event_routines(&mut self) -> bool {
        self.routines.retain(|r| r.cutscene_motion_actor.is_none());
        self.routines.is_empty()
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
    /// getHiddenSlotIds: "Ranged is hidden by default") - then each routine's active 0x75
    /// overrides apply in queue order, the last one on a slot winning. An override with
    /// `if_engaged` only applies while the actor is engaged (research/xim ActorModel.kt
    /// getHiddenSlotIds ifEngaged gate); slots outside 0..5 are ignored (research/xim
    /// ActorModel.kt getHiddenModelSlots).
    pub fn hidden_model_slots_now(&self, engaged: bool) -> [bool; 5] {
        let mut hidden = [false, false, true, false, false];
        for r in &self.routines {
            r.for_each_visibility_override_at(r.current_frame(), |mv| {
                if mv.if_engaged && !engaged {
                    return;
                }
                if (mv.slot as usize) < hidden.len() {
                    hidden[mv.slot as usize] = mv.hidden;
                }
            });
        }
        hidden
    }

    /// Fold the slot toggles of every running routine onto `state`, the newest routine last.
    pub fn fold_slot_toggles(&self, state: &mut [Option<bool>; 5]) {
        for r in &self.routines {
            r.for_each_started_slot_toggle(r.current_frame(), |mv| {
                if let Some(entry) = state.get_mut(mv.slot as usize) {
                    *entry = Some(mv.hidden);
                }
            });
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
            r.name == *b"dead"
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

pub fn tick_active_schedulers(
    time: Res<Time>,
    routine_clock: Option<Res<RoutineClock>>,
    mut q: Query<(Entity, &mut ActiveSchedulers)>,
    mut writer: MessageWriter<SchedulerStageEvent>,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
    mut commands: Commands,
    #[cfg(not(target_arch = "wasm32"))] q_children: Query<&Children>,
    #[cfg(not(target_arch = "wasm32"))] q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    q_world: Query<&crate::components::WorldEntity>,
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
        context.act_index = q_world.get(entity).ok().map(|w| w.act_index);
        for sched in &mut scheds.routines {
            let dt = dt * sched.speed;
            sched.elapsed += dt;
            let frame_now = sched.current_frame();
            sched.branches.decide_with(frame_now, |test| {
                context.field(test.field).map(|value| test.matches(value))
            });

            let scheduler_name = sched.name;
            for (stage_slot, stage) in sched.tick_tasks(dt) {
                writer.write(SchedulerStageEvent {
                    identity: RoutineStageIdentity {
                        routine_instance: sched.instance,
                        stage_slot,
                    },
                    actor: entity,
                    target: sched.target,
                    stage,
                    scheduler: scheduler_name,
                });
            }
            dispatch_due_stages(sched, entity, &mut writer);
            if sched.restart_if_ended() {
                sched.branches.decide_with(sched.current_frame(), |test| {
                    context.field(test.field).map(|value| test.matches(value))
                });
                dispatch_due_stages(sched, entity, &mut writer);
            }
            if !sched.done_reported && sched.finished() {
                if let Some(actor) = sched.cutscene_motion_actor {
                    motion_done.write(CutsceneMotionDone {
                        actor,
                        key: scheduler_name,
                    });
                    sched.done_reported = true;
                }
            }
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
        writer.write(SchedulerStageEvent {
            identity: RoutineStageIdentity {
                routine_instance: sched.instance,
                stage_slot: sched.cursor,
            },
            actor: entity,
            target: sched.target,
            stage: next,
            scheduler: sched.name,
        });
        sched.cursor += 1;
    }
}

/// Stage 0x73: starts the routine the stage names as a separate looping entry on the same
/// actor and target. The name resolves nearest-first from the directory the stage was
/// authored in, through the [`RoutineTree`] of the emitting routine's assets, else the
/// entity's. The new entry shares the emitting routine's assets. A tree without the name
/// starts nothing (docs/door-type-lamp-light-routines-static-research-20261205.md rule 4).
///
/// The new entry is pushed directly, so its frame-0 stages dispatch on the next tick.
pub fn dispatch_start_looping_routine_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    mut q: Query<(&mut ActiveSchedulers, Option<&ActionAssets>)>,
) {
    for ev in events.read() {
        if ev.stage.stage.kind != StageKind::StartLoopingRoutine {
            continue;
        }
        let Ok((mut scheds, entity_assets)) = q.get_mut(ev.actor) else {
            continue;
        };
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
        let Some(mut active) = tree.active(from, &ev.stage.stage.id) else {
            continue;
        };
        active = active.with_target(ev.target);
        if let Some(assets) = routine_assets {
            active = active.with_assets(assets);
        }
        scheds.push(active.looping());
    }
}

// 0x5F StopRoutine - the worm's dig (`ini1`) stops `init` and its pop-up stops `ini1` this way.
// xim stops every sequence named by the stage on the same actor; here that is a plain removal
// from the vec. The stopped routine's remaining stages simply never fire - including any 0x2D
// StopParticle, which retail does not run for a stopped sequence either (research/xim
// EffectRoutineInstance.kt EffectSequence.stop). A 0x85 StopLinkedRoutine stops the named
// routine on the same actor the same way; the Amaranth's death `kil1` ends its looping `lop1`.
pub fn dispatch_stop_routine_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    mut q: Query<&mut ActiveSchedulers>,
) {
    for ev in events.read() {
        if !matches!(
            ev.stage.stage.kind,
            StageKind::StopRoutine | StageKind::StopLinkedRoutine
        ) {
            continue;
        }
        let Ok(mut scheds) = q.get_mut(ev.actor) else {
            continue;
        };
        scheds.remove_routine_named(&ev.stage.stage.id);
    }
}

// A zone-spray generator (e.g. Bastok "abuk", Port Windurst "rivsea") links an MMB
// mesh by its 4-byte DatId, not a D3M. Flattened here to sprite geometry so the
// particle sim can build a SpriteTemplate without re-parsing the MMB.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Default)]
pub struct MmbSpriteMesh {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    // Stage 0's D argument per `positions` entry, raw D3DCOLOR byte/255 — DoD3mDraw runs its
    // tables against the un-doubled upload colour (unlike the D3m path, whose /128 normalise
    // folds stage 0's MODULATE2X in), so ffxi_particle.wesl's MMB tables expect this scale.
    pub colors: Vec<[f32; 4]>,
    /// Per `positions` entry, for elements drawn with D3D lighting.
    pub normals: Vec<[f32; 3]>,

    pub texture_name: String,
    /// Half the model-local bounding box from the MMB header, zero when the header has none.
    /// Its length is the radius the particle distance fade adds to the camera distance.
    pub bounds_half_extent: [f32; 3],
}

#[derive(Component, Debug, Clone, Default)]
pub struct ActionAssets {
    pub generators: HashMap<[u8; 4], Generator>,
    #[cfg(not(target_arch = "wasm32"))]
    pub d3ms: HashMap<[u8; 4], ffxi_dat::d3m::D3m>,
    /// The same meshes keyed by (containing directory, name), the tier a generator's linked
    /// mesh resolves against before the flat, last-writer-wins map.
    #[cfg(not(target_arch = "wasm32"))]
    pub d3ms_by_dir: HashMap<([u8; 4], [u8; 4]), ffxi_dat::d3m::D3m>,
    #[cfg(not(target_arch = "wasm32"))]
    pub mmbs: HashMap<[u8; 4], MmbSpriteMesh>,
    // SpriteSheet (0x0E) particle meshes, keyed by the 0x21 chunk DatId a generator's
    // mesh_id references (e.g. Poison's `fir ` → 0x21 `fir`).
    #[cfg(not(target_arch = "wasm32"))]
    pub sprite_sheets: HashMap<[u8; 4], ffxi_dat::sprite_sheet::ParticleSpriteSheet>,
    #[cfg(not(target_arch = "wasm32"))]
    pub sprite_sheets_by_dir:
        HashMap<([u8; 4], [u8; 4]), ffxi_dat::sprite_sheet::ParticleSpriteSheet>,
    pub seps: HashMap<[u8; 4], Sep>,
    pub animations: Vec<ffxi_dat::skel_anim::SkeletonAnimation>,
    #[cfg(not(target_arch = "wasm32"))]
    pub images: HashMap<[u8; 4], ffxi_dat::texture::DecodedTexture>,
    // Img chunks keyed by their INTERNAL name (bytes 0x09..0x11), which is what an
    // MMB model's texture_name references — distinct from the Img chunk's DatId.
    #[cfg(not(target_arch = "wasm32"))]
    pub images_by_name: HashMap<String, ffxi_dat::texture::DecodedTexture>,
    // Img chunks keyed by their fully qualified (namespace, local) name pair — the tier a
    // 0x21 sprite sheet's own 16-byte name field resolves against.
    #[cfg(not(target_arch = "wasm32"))]
    pub images_by_qualified_name: HashMap<(String, String), ffxi_dat::texture::DecodedTexture>,
    pub emitters: HashMap<[u8; 4], ffxi_dat::generator::ParticleEmitter>,
    pub particle_defs: HashMap<[u8; 4], ffxi_dat::particle_gen::ParticleGeneratorDef>,
    /// Generators whose setup links a Sep instead of a mesh (the Home Point's `snd0` ambient
    /// loop).
    pub sound_defs: HashMap<[u8; 4], ffxi_dat::particle_gen::SoundGeneratorDef>,
    /// Generators whose setup links a Distortion (0x22) — a screen-space haze/smear element.
    pub distortion_defs: HashMap<[u8; 4], ffxi_dat::particle_gen::DistortionGeneratorDef>,
    /// Generators of kind 0x23, 0x2C, 0x5A or 0x5C. A Particle stage that names one draws
    /// nothing; [`ffxi_dat::particle_gen::ElementClass::outcome`] gives the reason.
    pub element_defs: HashMap<[u8; 4], ffxi_dat::particle_gen::ElementGeneratorDef>,
    // The same defs keyed by (containing directory, name). ROM/0/0.DAT defines four different
    // generators called `g010`, one per effect directory; the flat map keeps only the last.
    pub particle_defs_by_dir:
        HashMap<([u8; 4], [u8; 4]), ffxi_dat::particle_gen::ParticleGeneratorDef>,
    /// The directory each entry of the flat `particle_defs` map came from, so a def that only
    /// resolves through that last-writer-wins tier still knows the scope its own linked mesh,
    /// sprite sheet and texture resolve in.
    pub particle_def_dirs: HashMap<[u8; 4], [u8; 4]>,
    pub weighted_meshes:
        HashMap<([u8; 4], [u8; 4]), std::sync::Arc<ffxi_dat::weighted_mesh::WeightedMesh>>,
    pub point_lists: HashMap<([u8; 4], [u8; 4]), std::sync::Arc<ffxi_dat::vehicle::Spline>>,
    pub keyframes: HashMap<[u8; 4], ffxi_dat::particle_gen::KeyFrameTrack>,
    /// The same tracks keyed by (containing directory, name). Each key keeps the FIRST copy in
    /// file order: FFXiMain.dll links a generator's track name by scanning the generator's own
    /// directory in file order and taking the first chunk of that kind and name. ROM/0/0.DAT
    /// repeats nine names with different curves across effect directories, and `hit8` holds
    /// two different `k083` tracks; the flat map above keeps only the last. The key holds the
    /// directory name, not the node: ROM/0/0.DAT has seven directories named `hit2`, but no two
    /// of them share a track name.
    pub keyframes_by_dir: HashMap<([u8; 4], [u8; 4]), ffxi_dat::particle_gen::KeyFrameTrack>,
    /// The Sph rail chunk names (kind 0x4A) — a sound generator's sec2 0x6B path reference
    /// resolves against these. No parser for the chunk body exists yet, so only the names are
    /// kept and diagnostics can tell "absent" from "present but unparsed".
    pub sph_names: HashSet<[u8; 4]>,
    /// The routines of the directory tree this set was read from, for stage 0x73's
    /// nearest-first lookup. Empty for sets whose routines resolve by name alone.
    pub routine_tree: RoutineTree,
    /// The set's unattached generators state their position in zone coordinates, not as an
    /// offset from the routine's actor. Set for zone-DAT door directories: a street lamp's
    /// generators sit at the lantern's zone position
    /// (docs/door-type-lamp-light-routines-static-research-20261205.md, Generator parameters).
    pub zone_space_unattached: bool,
}

/// When the client reads the resource file an asset set came from. This decides the scale of
/// its D3m vertex colours.
///
/// FFXiMain.dll (reference-november) doubles D3m vertex colour bytes in place, clamped at
/// 0xFF, only while its zone loader reads the zone DAT. Guest-memory readbacks agree: Al
/// Zahbi's zone meshes authored at `40404040` are resident as `80808080`. The ROM/0/0.DAT
/// meshes and Wasp Sting's effect DAT 0x81EA meshes keep their authored bytes.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectFileLoad {
    /// Part of the zone load: the zone DAT and the weather and sky meshes it carries. Its
    /// meshes keep the doubled form that [`ffxi_dat::d3m::D3m::parse`] produces.
    ZoneLoad,
    /// Read at any other time: the global effect files at startup, and the per-action effect
    /// DATs and actor model DATs on demand. Its meshes get the raw D3DCOLOR scale.
    OutsideZoneLoad,
}

#[cfg(not(target_arch = "wasm32"))]
impl ActionAssets {
    /// Gives every mesh the vertex colour scale of a file read in the `load` context. Call it
    /// once, on the assets of one freshly parsed file, before it merges into another tier.
    pub(crate) fn apply_d3m_load_context(&mut self, load: EffectFileLoad) {
        if load == EffectFileLoad::ZoneLoad {
            return;
        }
        for d3m in self.d3ms.values_mut().chain(self.d3ms_by_dir.values_mut()) {
            d3m.keep_raw_vertex_colors();
        }
    }

    /// Fold `lower`'s entries in for keys this set does not already own (first tier wins), so an
    /// overlay's copy shadows the base while names only the lower tier ships survive. Schedulers
    /// and skeleton animations are deliberately not merged: they are per-file timelines, and the
    /// global dir's spell lookup needs only the mesh/texture/keyframe maps.
    pub(crate) fn extend_missing_from(&mut self, lower: &ActionAssets) {
        macro_rules! merge_map {
            ($field:ident) => {
                for (k, v) in &lower.$field {
                    if !self.$field.contains_key(k) {
                        self.$field.insert(k.clone(), v.clone());
                    }
                }
            };
        }
        merge_map!(generators);
        merge_map!(d3ms);
        merge_map!(d3ms_by_dir);
        merge_map!(mmbs);
        merge_map!(sprite_sheets);
        merge_map!(sprite_sheets_by_dir);
        merge_map!(seps);
        merge_map!(images);
        merge_map!(images_by_name);
        merge_map!(images_by_qualified_name);
        merge_map!(emitters);
        merge_map!(particle_defs);
        merge_map!(sound_defs);
        merge_map!(distortion_defs);
        merge_map!(element_defs);
        merge_map!(particle_defs_by_dir);
        merge_map!(particle_def_dirs);
        merge_map!(weighted_meshes);
        merge_map!(point_lists);
        merge_map!(keyframes);
        merge_map!(keyframes_by_dir);
        self.sph_names.extend(lower.sph_names.iter().copied());
    }
}

impl ActionAssets {
    // research/xim EffectRoutineInstance.kt appendChildSequences — `resource.localDir` first, wider scopes
    // after. `local_dir` is the directory of the routine the stage was authored in, carried on
    // the stage because flattening merges routines from several directories into one timeline.
    pub fn particle_def(
        &self,
        local_dir: [u8; 4],
        id: &[u8; 4],
    ) -> Option<&ffxi_dat::particle_gen::ParticleGeneratorDef> {
        self.particle_def_scoped(local_dir, id).map(|(_, d)| d)
    }

    // research/xim ParticleInitializers.kt apply — a generator's linked mesh resolves against
    // `particle.creator.localDir`, the directory the GENERATOR was authored in, which is the
    // caller's routine dir only when the def resolved through the dir-scoped tier.
    pub fn particle_def_scoped(
        &self,
        local_dir: [u8; 4],
        id: &[u8; 4],
    ) -> Option<([u8; 4], &ffxi_dat::particle_gen::ParticleGeneratorDef)> {
        if let Some(def) = self.particle_defs_by_dir.get(&(local_dir, *id)) {
            return Some((local_dir, def));
        }
        let def = self.particle_defs.get(id)?;
        let dir = self
            .particle_def_dirs
            .get(id)
            .copied()
            .unwrap_or(ffxi_dat::scheduler::NO_LOCAL_DIR);
        Some((dir, def))
    }

    /// The keyframe track a generator authored in `local_dir` binds for `id`: its own
    /// directory's first copy, then the file-wide tier.
    ///
    /// FFXiMain.dll resolves the name once, while it links the generator, by scanning the
    /// generator's directory in file order and then each enclosing directory. The file-wide
    /// fallback here keeps the last copy instead of the first copy of the nearest enclosing
    /// directory. Every ROM/0/0.DAT generator that names a repeated track has its own copy.
    pub fn keyframe(
        &self,
        local_dir: [u8; 4],
        id: &[u8; 4],
    ) -> Option<&ffxi_dat::particle_gen::KeyFrameTrack> {
        self.keyframes_by_dir
            .get(&(local_dir, *id))
            .or_else(|| self.keyframes.get(id))
    }

    // research/xim ParticleLinkedDataProviders.kt getParticleMesh resolveStaticMeshLink — the effect
    // directory first, wider scopes after.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn d3m(&self, local_dir: [u8; 4], id: &[u8; 4]) -> Option<&ffxi_dat::d3m::D3m> {
        self.d3ms_by_dir
            .get(&(local_dir, *id))
            .or_else(|| self.d3ms.get(id))
    }

    // research/xim ParticleLinkedDataProviders.kt resolveStaticMeshLink resolveSpriteSheetLink — same order.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn sprite_sheet(
        &self,
        local_dir: [u8; 4],
        id: &[u8; 4],
    ) -> Option<&ffxi_dat::sprite_sheet::ParticleSpriteSheet> {
        self.sprite_sheets_by_dir
            .get(&(local_dir, *id))
            .or_else(|| self.sprite_sheets.get(id))
    }
}

const MAX_SUBROUTINE_DEPTH: usize = 6;

/// The global effect dir's `dada` is the swing impact carrier: every melee swing calls it at its
/// impact frame, and it holds the DamageCallback that hands off to the victim reaction.
/// When flattening cannot inline it (the global dir degraded to empty), the CALL survives as a
/// marker stage so `dispatch_damage_callback_stages` still fires on that frame.
pub(crate) const DADA_IMPACT_MARKER: [u8; 4] = *b"dada";

// Knuth's MMIX LCG. Every DAT-driven choice the format leaves unauthored (random routine
// branches, particle spawn spread, sound-emitter jitter) advances this same recurrence, so the
// pair lives here once rather than being retyped per consumer.
pub const LCG_MULTIPLIER: u64 = 6364136223846793005;
pub const LCG_INCREMENT: u64 = 1442695040888963407;

/// splitmix64's increment (Steele et al., "Fast Splittable Pseudorandom Number
/// Generators"): the shared deterministic seed multiplier for the pseudo-random
/// spreads each system derives on its own (per-owner particle and sfx seeds,
/// lightning jitter, launcher vantage sequence).
pub const SPLITMIX64_GOLDEN_RATIO: u64 = 0x9E37_79B9_7F4A_7C15;

pub fn lcg_next(state: u64) -> u64 {
    state
        .wrapping_mul(LCG_MULTIPLIER)
        .wrapping_add(LCG_INCREMENT)
}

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

fn sync_expansion_entitlement(entitlement: Res<ExpansionEntitlement>) {
    let raw = ((u64::from(entitlement.install_mask)) << 32) | u64::from(entitlement.account_mask);
    EXPANSION_ENTITLEMENT.store(raw, std::sync::atomic::Ordering::Relaxed);
}

// research/xim EffectRoutineParser.kt parseSection2 — a random block runs exactly one of its children
// per activation, and which one is not authored in the DAT.
static RANDOM_PICK_STATE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_random_pick(len: usize) -> usize {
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
fn selected_stages_with(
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

fn compile_root(
    lookup: &RoutineLookup,
    caster: Option<&RoutineLookup>,
    name: &[u8; 4],
    motion: MotionStages,
    branches: &mut Branches,
    out: &mut Vec<(TimedStage, Vec<Guard>)>,
) {
    RoutineCompiler {
        lookup,
        caster,
        motion,
        path: Vec::new(),
        branches,
        out,
    }
    .inline(name, 0, 0, &[]);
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
const CALL_BIRTH_TICKS: u32 = 4;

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
pub(crate) const CASTER_BLOCKING_LINK_OPCODE: u8 = 0x3C;

struct RoutineCompiler<'a, 'd> {
    lookup: &'a RoutineLookup<'d>,
    /// The caster's own routines. When present, a 0x3C link resolves only there and holds the
    /// caller; when absent, the link inlines through `lookup` as every other link does.
    caster: Option<&'a RoutineLookup<'d>>,
    motion: MotionStages,
    path: Vec<[u8; 4]>,
    branches: &'a mut Branches,
    out: &'a mut Vec<(TimedStage, Vec<Guard>)>,
}

impl RoutineCompiler<'_, '_> {
    // Inlines `name` at `base_frame` into one timeline. Every stage carries the guards of the
    // branches that must hold for it to run: `outer` from the callers, then the routine's own.
    // A child started by a call has already run `birth_ticks` of its own time in the call frame.
    fn inline(&mut self, name: &[u8; 4], base_frame: u32, birth_ticks: u32, outer: &[Guard]) {
        if self.path.len() > MAX_SUBROUTINE_DEPTH || self.path.contains(name) {
            return;
        }
        let Some(routine) = self.lookup.get(name) else {
            return;
        };
        self.path.push(*name);
        let stages = selected_stages(routine).map(|t| TimedStage {
            frame: base_frame + t.frame.saturating_sub(birth_ticks),
            stage: t.stage,
        });
        let items = if routine.has_control_flow() {
            self.branches.parse_within(stages, outer)
        } else {
            stages.map(|t| (t, outer.to_vec())).collect()
        };
        // Frames a 0x3C link holds this routine. Every later record waits for it.
        let mut hold = 0;
        for (mut timed, guards) in items {
            timed.frame += hold;
            if let Some(caster) = self.caster.filter(|_| {
                timed.stage.kind == StageKind::BlockingSubRoutine
                    && timed.stage.raw_type == CASTER_BLOCKING_LINK_OPCODE
            }) {
                // An unresolved link takes the no-child path: nothing runs and nothing holds. A
                // resolved child's own links reach past the caster, so it runs through `lookup`.
                if caster.get(&timed.stage.id).is_some() {
                    self.inline(&timed.stage.id, timed.frame, 0, &guards);
                    hold += routine_tasks::RoutineTasks::blocking_hold_frames(
                        self.lookup,
                        timed.stage.id,
                    )
                    .unwrap_or(0);
                }
                continue;
            }
            match timed.stage.kind {
                StageKind::SubRoutine | StageKind::BlockingSubRoutine => {
                    // Other calls into a control-flow routine are switches whose conditions read
                    // per-hit results (ffxi-dat/src/scheduler.rs has_control_flow): inlining one
                    // here would leave every branch undecided, so the CALL survives as a marker
                    // stage. `dada`, the swing's impact carrier, tail-calls such switches, and
                    // with a degraded global dir its DamageCallback would otherwise vanish.
                    // A switch on caster fields alone, such as the `nrm0` ready sparks, is inlined.
                    match self.lookup.get(&timed.stage.id) {
                        Some(child)
                            if child.has_control_flow()
                                && timed.stage.raw_type != START_SUBROUTINE_OPCODE
                                && !ModelRoutineContext::decides(child) =>
                        {
                            self.out.push((timed, guards))
                        }
                        None if timed.stage.id == DADA_IMPACT_MARKER => {
                            self.out.push((timed, guards))
                        }
                        _ => {
                            let birth = if timed.stage.kind == StageKind::SubRoutine
                                && CALL_START_OPCODES.contains(&timed.stage.raw_type)
                            {
                                CALL_BIRTH_TICKS
                            } else {
                                0
                            };
                            self.inline(&timed.stage.id, timed.frame, birth, &guards)
                        }
                    }
                }
                StageKind::Motion if self.motion == MotionStages::Suppress => {}
                _ => self.out.push((timed, guards)),
            }
        }
        self.path.pop();
    }
}

// A generator and the mesh/sheet/texture it references always ship in the same DAT, so a stage
// resolves against whichever single ActionAssets actually holds it, in retail's search order
// (research/xim EffectRoutineInstance.kt appendChildSequences): the routine DAT's own assets on
// the tracked entity, then the actor model's, then the global effect dir's. The Home Point's
// `bind` routine is an actor-tier case: its `tub0` is also a global-dir name, so skipping the
// actor tier drew ROM/0/0's hit spark in place of the crystal's `tubu` card.
pub fn assets_holding<'a>(
    local: Option<&'a ActionAssets>,
    actor: Option<&'a ActionAssets>,
    global: Option<&'a ActionAssets>,
    has: impl Fn(&ActionAssets) -> bool,
) -> Option<&'a ActionAssets> {
    [local, actor, global]
        .into_iter()
        .flatten()
        .find(|a| has(a))
}

/// One enclosing directory of a visited chunk: its name and raw header word.
#[derive(Debug, Clone, Copy)]
struct ResourceAncestor {
    name: [u8; 4],
    packed_header: u32,
}

// A routine and the generators it names share a chunk directory, and those names are only unique
// within it, so the walk carries the enclosing directory alongside each chunk. The visitor also
// receives every enclosing directory, innermost last.
fn walk_with_dirs(
    node: &ffxi_dat::chunk::ChunkNode<'_>,
    visit: &mut dyn FnMut([u8; 4], &[ResourceAncestor], &ffxi_dat::chunk::Chunk<'_>),
) {
    fn rec<'a>(
        node: &ffxi_dat::chunk::ChunkNode<'a>,
        dir: [u8; 4],
        ancestry: &mut Vec<ResourceAncestor>,
        visit: &mut dyn FnMut([u8; 4], &[ResourceAncestor], &ffxi_dat::chunk::Chunk<'a>),
    ) {
        let is_dir = node.chunk.kind == ChunkKind::Rmp as u8;
        let dir = if is_dir {
            ancestry.push(ResourceAncestor {
                name: node.chunk.name,
                packed_header: node.chunk.packed_header,
            });
            node.chunk.name
        } else {
            visit(dir, ancestry, &node.chunk);
            dir
        };
        for child in &node.children {
            rec(child, dir, ancestry, visit);
        }
        if is_dir {
            ancestry.pop();
        }
    }
    rec(
        node,
        ffxi_dat::scheduler::NO_LOCAL_DIR,
        &mut Vec::new(),
        visit,
    );
}

// docs/item-use-particle-lifetime-observations.json density_ancestry_contract: the generator and
// each enclosing directory up to the loaded root are checked. A `weat` name or header bit 31 on
// any of them sets the density bits. A generator outside any directory has no checked root.
const DENSITY_HEADER_BIT: u32 = 0x8000_0000;
const DENSITY_ANCESTOR_NAME: [u8; 4] = *b"weat";

fn particle_resource_scope(
    ancestry: &[ResourceAncestor],
    generator: &ffxi_dat::chunk::Chunk<'_>,
) -> ffxi_dat::particle_gen::ParticleResourceScope {
    use ffxi_dat::particle_gen::ParticleResourceScope;
    if ancestry.is_empty() {
        return ParticleResourceScope::Unknown;
    }
    let density = |name: [u8; 4], header: u32| {
        name == DENSITY_ANCESTOR_NAME || header & DENSITY_HEADER_BIT != 0
    };
    if density(generator.name, generator.packed_header)
        || ancestry.iter().any(|a| density(a.name, a.packed_header))
    {
        ParticleResourceScope::Environment
    } else {
        ParticleResourceScope::Ordinary
    }
}

/// The kind 0x06 camera routes of one action DAT, keyed by four-char name; a scheduler's
/// CameraRoute stage names one of these (research/XIClient Game/Scheduler/Tags/0x04.cpp).
pub type ActionDatCameras = HashMap<[u8; 4], ffxi_dat::camera::CameraResource>;

pub fn parse_action_bytes(bytes: &[u8]) -> (Vec<Scheduler>, ActionAssets, ActionDatCameras) {
    let (schedulers, assets, _report, cameras) = parse_action_bytes_reporting(bytes);
    (schedulers, assets, cameras)
}

pub fn parse_action_bytes_reporting(
    bytes: &[u8],
) -> (
    Vec<Scheduler>,
    ActionAssets,
    EffectCoverageReport,
    ActionDatCameras,
) {
    parse_action_tree_reporting(&ffxi_dat::chunk::walk_tree(bytes))
}

/// The raw payload of one generator block no section arm decoded — what an unknown opcode
/// actually carried. `args_sample` is capped so a corpus-wide walk stays bounded; the full
/// length is `size_words * 4 - 4`.
pub const DROPPED_ARGS_SAMPLE_BYTES: usize = 32;

#[derive(Debug, Clone)]
pub struct DroppedOpcodeDetail {
    pub name: [u8; 4],
    pub dir: [u8; 4],
    pub section: ffxi_dat::particle_gen::GeneratorSection,
    pub opcode: u8,
    /// The block's size in 4-byte words, header word included.
    pub size_words: usize,
    /// The payload after the header word, capped at DROPPED_ARGS_SAMPLE_BYTES.
    pub args_sample: Vec<u8>,
}

/// What one effect-DAT parse understood nothing of: scheduler stages whose opcode reaches no
/// `StageKind` arm, and generator blocks no section arm decoded. Both are silent degradations —
/// the routine still runs, missing whatever the instruction said — so they are counted rather
/// than dropped.
#[derive(Default, Debug, Clone)]
pub struct EffectCoverageReport {
    /// (routine name, raw opcode, stage length in dwords)
    pub unknown_stages: Vec<([u8; 4], u8, u8)>,
    /// (generator chunk name, section, opcode, outcome) for every generator block walked.
    pub generator_opcodes: Vec<(
        [u8; 4],
        ffxi_dat::particle_gen::GeneratorSection,
        u8,
        ffxi_dat::particle_gen::GeneratorOpcodeOutcome,
    )>,
    /// The raw payload of every Dropped block, for the unknown-opcode table.
    pub dropped_opcode_details: Vec<DroppedOpcodeDetail>,
    /// (generator name, raw kind byte, linked data id, directory) for chunks whose
    /// StandardParticleSetup names a kind the reader does not recognise — refused outright,
    /// nothing renders.
    pub unknown_linked_data_kinds: Vec<([u8; 4], u8, [u8; 4], [u8; 4])>,
}

impl EffectCoverageReport {
    pub fn dropped_generator_opcodes(
        &self,
    ) -> impl Iterator<Item = ([u8; 4], ffxi_dat::particle_gen::GeneratorSection, u8)> + '_ {
        self.generator_opcodes
            .iter()
            .filter(|(.., outcome)| {
                *outcome == ffxi_dat::particle_gen::GeneratorOpcodeOutcome::Dropped
            })
            .map(|&(name, section, opcode, _)| (name, section, opcode))
    }
}

// Chunk ids are only unique within a directory, and a zone DAT repeats them across weat/ subtrees
// (zone 123 carries `clod` and `hm01..hm15` under both weat/rain and weat/squl), so a consumer
// that owns one subtree must build its assets from that subtree alone or it binds the wrong
// mesh/texture/keyframe.
pub fn parse_action_tree(
    node: &ffxi_dat::chunk::ChunkNode<'_>,
) -> (Vec<Scheduler>, ActionAssets, ActionDatCameras) {
    let (schedulers, assets, _report, cameras) = parse_action_tree_reporting(node);
    (schedulers, assets, cameras)
}

pub fn parse_action_tree_reporting(
    node: &ffxi_dat::chunk::ChunkNode<'_>,
) -> (
    Vec<Scheduler>,
    ActionAssets,
    EffectCoverageReport,
    ActionDatCameras,
) {
    let mut schedulers = Vec::new();
    let mut assets = ActionAssets::default();
    let mut report = EffectCoverageReport::default();
    let mut cameras = ActionDatCameras::new();
    walk_with_dirs(node, &mut |dir, ancestry, c| {
        let Some(kind) = ChunkKind::from_u8(c.kind) else {
            return;
        };
        match kind {
            ChunkKind::Scheduler => {
                if let Ok(s) = Scheduler::parse_in_dir(dir, c.name, c.data) {
                    report.unknown_stages.extend(
                        s.stages
                            .iter()
                            .map(|t| t.stage)
                            .filter(|st| {
                                st.kind == StageKind::Unknown
                                    && !ffxi_dat::scheduler::is_structural_opcode(st.raw_type)
                            })
                            .map(|st| (s.name, st.raw_type, st.stage_words)),
                    );
                    // Stage 0x73 resolves its routine name nearest-first through the directory
                    // path the scheduler was read from, so an entity's own tree must hold every
                    // scheduler with that path, not only the flat by-name list.
                    assets
                        .routine_tree
                        .push(ancestry.iter().map(|a| a.name).collect(), s.clone());
                    schedulers.push(s);
                }
            }
            ChunkKind::Generator => {
                let mut sink = |section, opcode, size_words, args: &[u8], outcome| {
                    report
                        .generator_opcodes
                        .push((c.name, section, opcode, outcome));
                    if outcome == ffxi_dat::particle_gen::GeneratorOpcodeOutcome::Dropped {
                        report.dropped_opcode_details.push(DroppedOpcodeDetail {
                            name: c.name,
                            dir,
                            section,
                            opcode,
                            size_words,
                            args_sample: args
                                .iter()
                                .take(DROPPED_ARGS_SAMPLE_BYTES)
                                .copied()
                                .collect(),
                        });
                    }
                };
                if let Ok(Some(g)) = Generator::parse(c.name, c.data) {
                    assets.generators.insert(c.name, g);
                }
                if let Ok(Some(e)) = Generator::parse_particle_emitter(c.data) {
                    assets.emitters.insert(c.name, e);
                }
                match ffxi_dat::particle_gen::ParticleGeneratorDef::parse_detailed(
                    c.data, &mut sink,
                ) {
                    Ok(Some(mut d)) => {
                        d.resource_scope = particle_resource_scope(ancestry, c);
                        assets.particle_defs.insert(c.name, d);
                        assets.particle_def_dirs.insert(c.name, dir);
                        assets.particle_defs_by_dir.insert((dir, c.name), d);
                    }
                    Err(ffxi_dat::DatError::UnknownLinkedDataType {
                        name,
                        kind,
                        linked_id,
                    }) => {
                        // Hard error per the reader contract: refuse the chunk and say exactly
                        // what it was — no stand-in render, no silent drop.
                        report
                            .unknown_linked_data_kinds
                            .push((name, kind, linked_id, dir));
                        tracing::error!(
                            "generator {:?}: unknown linked_data_type {kind:#04x} (linked id {:?}) — chunk refused",
                            name, linked_id,
                        );
                    }
                    _ => {}
                }
                if let Ok(Some(d)) =
                    ffxi_dat::particle_gen::SoundGeneratorDef::parse_detailed(c.data, &mut sink)
                {
                    assets.sound_defs.insert(c.name, d);
                }
                if let Ok(Some(d)) = ffxi_dat::particle_gen::DistortionGeneratorDef::parse_detailed(
                    c.data, &mut sink,
                ) {
                    assets.distortion_defs.insert(c.name, d);
                }
                if let Ok(Some(d)) =
                    ffxi_dat::particle_gen::ElementGeneratorDef::parse_detailed(c.data, &mut sink)
                {
                    assets.element_defs.insert(c.name, d);
                }
            }
            ChunkKind::WeightedMesh => {
                if let Some(mesh) = ffxi_dat::weighted_mesh::WeightedMesh::parse(c.data) {
                    assets
                        .weighted_meshes
                        .entry((dir, c.name))
                        .or_insert_with(|| mesh.into());
                }
            }
            ChunkKind::PointList => {
                if let Some(path) = ffxi_dat::vehicle::PointList::parse(c.data)
                    .and_then(|points| ffxi_dat::vehicle::Spline::new(points.0))
                {
                    assets
                        .point_lists
                        .entry((dir, c.name))
                        .or_insert_with(|| path.into());
                }
            }
            ChunkKind::KeyFrame => {
                let track = ffxi_dat::particle_gen::KeyFrameTrack::parse(c.data);
                assets
                    .keyframes_by_dir
                    .entry((dir, c.name))
                    .or_insert_with(|| track.clone());
                assets.keyframes.insert(c.name, track);
            }
            #[cfg(not(target_arch = "wasm32"))]
            ChunkKind::D3m => {
                if let Ok(d) = ffxi_dat::d3m::D3m::parse(c.name, c.data) {
                    assets.d3ms_by_dir.insert((dir, c.name), d.clone());
                    assets.d3ms.insert(c.name, d);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            ChunkKind::Mmb => {
                if let Some(mesh) = mmb_sprite_mesh(c.data) {
                    assets.mmbs.insert(c.name, mesh);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            ChunkKind::SpriteSheet => {
                if let Some(ss) = ffxi_dat::sprite_sheet::ParticleSpriteSheet::parse(c.data) {
                    assets
                        .sprite_sheets_by_dir
                        .insert((dir, c.name), ss.clone());
                    assets.sprite_sheets.insert(c.name, ss);
                }
            }
            ChunkKind::Sep => {
                if let Ok(s) = Sep::parse(c.name, c.data) {
                    assets.seps.insert(c.name, s);
                }
            }
            // research/XIClient ResourceType.h `Sph = 74` — the rail a sound generator's sec2
            // 0x6B path reference resolves against; name only, no body parser yet.
            ChunkKind::Path => {
                assets.sph_names.insert(c.name);
            }
            // research/XIClient include/World/Camera/CameraFormat.h - the camera route a
            // scheduler's 0x04 stage drives; keyed by name like every other chunk here.
            ChunkKind::Camera => {
                if let Ok(cam) = ffxi_dat::camera::CameraResource::parse(c.name, c.data) {
                    cameras.insert(c.name, cam);
                }
            }
            ChunkKind::AnimMo2 => {
                let id = ffxi_dat::datid::DatId::from_name(&c.name);
                assets
                    .animations
                    .push(ffxi_dat::skel_anim::parse(id, c.data));
            }
            #[cfg(not(target_arch = "wasm32"))]
            ChunkKind::Img => {
                if let Ok(tex) = ffxi_dat::texture::decode_texture(c.data) {
                    if let Some((category, id)) = ffxi_dat::texture::extract_texture_tokens(c.data)
                    {
                        assets
                            .images_by_qualified_name
                            .insert((category, id.clone()), tex.clone());
                        assets.images_by_name.insert(id, tex.clone());
                    }
                    assets.images.insert(c.name, tex);
                }
            }
            _ => {}
        }
    });
    (schedulers, assets, report, cameras)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn mmb_sprite_mesh(data: &[u8]) -> Option<MmbSpriteMesh> {
    let dec = ffxi_dat::mmb::decrypt(data).ok()?;
    let models = ffxi_dat::mmb::parse_models(&dec);
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    let mut colors = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    let mut texture_name = String::new();
    for m in &models {
        if m.vertices.is_empty() || m.indices.is_empty() {
            continue;
        }
        if texture_name.is_empty() && !m.texture_name.is_empty() {
            texture_name = m.texture_name.clone();
        }
        let base = positions.len() as u32;
        let vert_count = m.vertices.len() as u16;
        for v in &m.vertices {
            positions.push(v.pos);
            uvs.push(v.uv);
            normals.push(v.normal);
            colors.push(
                v.rgba
                    .map(|c| c as f32 / ffxi_dat::mmb::VERTEX_COLOR_DIVISOR),
            );
        }
        for tri in m.indices.as_chunks::<3>().0 {
            if tri.iter().all(|&i| i < vert_count) {
                indices.extend(tri.iter().map(|&i| base + i as u32));
            }
        }
    }
    if positions.is_empty() || indices.is_empty() {
        return None;
    }
    let bounds_half_extent = ffxi_dat::mmb::MmbHeader::parse(&dec)
        .ok()
        .and_then(|header| header.local_bounds())
        .map_or([0.0; 3], |(lo, hi)| {
            std::array::from_fn(|i| (hi[i] - lo[i]) / 2.0)
        });
    Some(MmbSpriteMesh {
        positions,
        uvs,
        colors,
        normals,
        indices,
        texture_name,
        bounds_half_extent,
    })
}

/// Every action/emote DAT read resolves through one shared root: `DatRoot::open` re-reads and
/// re-parses all 20 VTABLE/FTABLE files (3.3 MB on a retail install), so opening one per event or
/// per cache miss is pure repeat work. Wired by kuluu's `insert_dat_roots` like every other
/// `*DatRoot`.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource, Default, Clone)]
pub struct ActionDatRoot(pub Option<Arc<ffxi_dat::DatRoot>>);

/// A `None` root is the host saying it has no install (kuluu wires one either way), so there is
/// deliberately no env re-open here: the wired root carries the launcher's overlays and DAT-path
/// setting, and a root opened behind the host's back would not.
#[cfg(not(target_arch = "wasm32"))]
fn read_dat_bytes(root: Option<Arc<ffxi_dat::DatRoot>>, file_id: u32) -> Vec<u8> {
    root.and_then(|root| {
        let loc = root.resolve(file_id).ok()?;
        std::fs::read(loc.path_under(&root)).ok()
    })
    .unwrap_or_default()
}

/// Reads one global-effect file into `assets`, earlier files winning name ties; `primary` also
/// takes its schedulers (the secondary half is asset content for zone generators, not spell
/// timelines). Returns the path read and the file bytes, or why the file could not be read.
#[cfg(not(target_arch = "wasm32"))]
fn read_global_effect_file(
    root: &ffxi_dat::DatRoot,
    file_id: u32,
    primary: bool,
    schedulers: &mut Vec<Scheduler>,
    assets: &mut ActionAssets,
) -> Result<(std::path::PathBuf, Vec<u8>), String> {
    let loc = root
        .resolve(file_id)
        .map_err(|e| format!("file id {file_id} does not resolve: {e}"))?;
    let path = loc.path_under(root);
    let bytes = std::fs::read(&path)
        .map_err(|e| format!("file id {file_id} at {} is unreadable: {e}", path.display()))?;
    let (mut scheds, mut file_assets, report, _cameras) = parse_action_bytes_reporting(&bytes);
    if primary {
        // The client arms the global `proc` routine as it loads this directory.
        ffxi_dat::scheduler::arm_additional_effect_routine(&mut scheds);
        schedulers.extend(scheds);
    }
    // Both halves load at startup, never inside a zone load.
    file_assets.apply_d3m_load_context(EffectFileLoad::OutsideZoneLoad);
    assets.extend_missing_from(&file_assets);
    report_effect_coverage(file_id, &report);
    Ok((path, bytes))
}

/// What the startup read of the primary global effect file produced. `failure` says why it
/// supplied no schedulers; a `None` root is the host having no install, not a failure.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(crate) struct GlobalEffectDirLoad {
    schedulers: Vec<Scheduler>,
    assets: ActionAssets,
    resource_tree: Option<Arc<crate::mesh_link::DatResourceTree>>,
    failure: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
fn read_global_effect_dir(root: Option<&ffxi_dat::DatRoot>) -> GlobalEffectDirLoad {
    let mut load = GlobalEffectDirLoad::default();
    let Some(root) = root else { return load };
    match read_global_effect_file(
        root,
        GLOBAL_EFFECT_DIR_FILE_ID,
        true,
        &mut load.schedulers,
        &mut load.assets,
    ) {
        Err(reason) => load.failure = Some(reason),
        Ok((path, bytes)) => {
            if load.schedulers.is_empty() {
                load.failure = Some(format!("{} holds no schedulers", path.display()));
            }
            // Only this file's `syst` folder is a resource-link scope. The secondary file
            // tops up the asset tier alone.
            load.resource_tree = Some(Arc::new(crate::mesh_link::DatResourceTree::new(bytes)));
        }
    }
    load
}

/// The secondary half contributes no routines: it only tops up the asset tier.
#[cfg(not(target_arch = "wasm32"))]
fn read_global_effect_secondary(root: Option<&ffxi_dat::DatRoot>) -> ActionAssets {
    let mut assets = ActionAssets::default();
    let Some(root) = root else { return assets };
    if let Err(reason) = read_global_effect_file(
        root,
        GLOBAL_EFFECT_DIR_SECONDARY_FILE_ID,
        false,
        &mut Vec::new(),
        &mut assets,
    ) {
        tracing::debug!("secondary global effect file skipped: {reason}");
    }
    assets
}

/// Present when the global effect directory failed to load: every spell effect falls back and
/// melee hits play no `dam0`/`crtl` reaction.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct GlobalEffectDirFailure(pub String);

#[cfg(not(target_arch = "wasm32"))]
// The two halves of the global effect tree load as separate tasks so the primary
// (ROM/0/0.DAT - every combat reaction routine) can serve lookups while the secondary
// asset-only half still parses.
#[derive(Resource)]
pub(crate) struct GlobalEffectDirPrimaryTask(bevy::tasks::Task<GlobalEffectDirLoad>);

#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource)]
pub(crate) struct GlobalEffectDirSecondaryTask(bevy::tasks::Task<ActionAssets>);

// ROM/0/0.DAT is ~540 KB of ~1000 chunks including many Img decodes; parsing it on the render
// thread reproduces the actor-load hitch, so each half loads off-thread and every lookup falls
// back to the pre-global behaviour until its half lands.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn load_global_effect_dir(root: Res<ActionDatRoot>, mut commands: Commands) {
    let pool = bevy::tasks::AsyncComputeTaskPool::get();
    // The global effect dir is spell effects, not cutscene camera routes
    // (ffxi-dat/src/scheduler.rs StageKind::CameraRoute); the parse's camera value does not
    // land here.
    let primary = {
        let root = root.0.clone();
        pool.spawn(async move { read_global_effect_dir(root.as_deref()) })
    };
    let secondary = {
        let root = root.0.clone();
        pool.spawn(async move { read_global_effect_secondary(root.as_deref()) })
    };
    commands.insert_resource(GlobalEffectDirPrimaryTask(primary));
    commands.insert_resource(GlobalEffectDirSecondaryTask(secondary));
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn poll_global_effect_dir(
    mut primary: Option<ResMut<GlobalEffectDirPrimaryTask>>,
    mut secondary: Option<ResMut<GlobalEffectDirSecondaryTask>>,
    global: Option<ResMut<GlobalEffectDir>>,
    mut commands: Commands,
) {
    use bevy::tasks::futures_lite::future;
    if let Some(task) = primary.as_mut() {
        if let Some(load) = future::block_on(future::poll_once(&mut task.0)) {
            commands.remove_resource::<GlobalEffectDirPrimaryTask>();
            match load.failure {
                Some(reason) => {
                    warn!("global effect directory unavailable, spell effects and melee hit reactions fall back: {reason}");
                    commands.insert_resource(GlobalEffectDirFailure(reason));
                }
                None => commands.remove_resource::<GlobalEffectDirFailure>(),
            }
            commands.insert_resource(GlobalEffectDir {
                schedulers: load.schedulers,
                assets: load.assets,
                resource_tree: load.resource_tree,
            });
            // The secondary result can only extend a resource that exists on a later frame:
            // this frame's insert is not visible to ResMut yet.
            return;
        }
    }
    let Some(assets) = secondary
        .as_mut()
        .and_then(|task| future::block_on(future::poll_once(&mut task.0)))
    else {
        return;
    };
    commands.remove_resource::<GlobalEffectDirSecondaryTask>();
    // Same shared tier the primary folded into: earlier files win name ties. A
    // scenario that dropped GlobalEffectDir (routine-availability tests) simply loses
    // the top-up.
    if let Some(mut global) = global {
        global.assets.extend_missing_from(&assets);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct ParsedActionDat {
    pub schedulers: Vec<Scheduler>,
    pub assets: Arc<ActionAssets>,

    /// The kind 0x06 camera routes of the file, keyed by four-char name; a scheduler's
    /// CameraRoute stage names one of these (research/XIClient Game/Scheduler/Tags/0x04.cpp).
    pub cameras: ActionDatCameras,

    /// The routines a zone or Mog House model DAT starts at load. Empty for any other file.
    /// See [`zone_ambient`].
    pub auto_starts: Vec<ActiveScheduler>,
}

// Populated Jeuno fires several casts/WS per second and each re-visits a handful of files, so a
// small window over the recently seen action DATs already turns repeat casts into pure hits.
#[cfg(not(target_arch = "wasm32"))]
const ACTION_DAT_CACHE_CAP: usize = 32;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(crate) struct ActionDatLru {
    map: HashMap<u32, Arc<ParsedActionDat>>,
    order: std::collections::VecDeque<u32>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ActionDatLru {
    pub(crate) fn get_and_promote(&mut self, file_id: u32) -> Option<Arc<ParsedActionDat>> {
        let hit = self.map.get(&file_id).cloned()?;
        self.order.retain(|k| *k != file_id);
        self.order.push_back(file_id);
        Some(hit)
    }

    pub(crate) fn insert(&mut self, file_id: u32, parsed: Arc<ParsedActionDat>) {
        if self.map.insert(file_id, parsed).is_some() {
            self.order.retain(|k| *k != file_id);
        }
        self.order.push_back(file_id);
        while self.map.len() > ACTION_DAT_CACHE_CAP {
            let Some(evict) = self.order.pop_front() else {
                break;
            };
            self.map.remove(&evict);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
enum PendingActionDispatch {
    Action {
        actor_id: u32,
        actor_entity: Entity,
        target_id: Option<u32>,
        /// How the completion `main` runs.
        executor: CompletionExecutor,
    },
    /// A named routine out of a file, on an actor, with a partner. Emotes and cutscene
    /// motions (the SCHEDULOR, LOADEVENTSCHEDULER2, LOADEXTSCHEDULER and MAPSCHEDULOR cues,
    /// ffxi-event/src/cue.rs) both dispatch through this; the name describes the operation,
    /// not one caller.
    Routine {
        actor_id: u32,
        target_id: u32,
        routine: [u8; 4],
        /// The Scheduler cue's duration operand (ffxi_event::SCHEDULER_DURATION_FROM_DAT when
        /// the cue carries none): it scales a CameraRoute stage's authored length against the
        /// routine's end frame, the way kuluu-session arms its WAIT* holds.
        duration: u16,
        /// The cue's wire actor when this dispatch is a motion the session's pending
        /// hold waits on; the miss paths report it done. `None` for emotes.
        cutscene_actor: Option<kuluu_snapshot::CutsceneActor>,
        /// Whether each Motion stage fits one loop of its clip into the stage duration
        /// ([`ActiveScheduler::fitting_motion_loops`]). True for emotes.
        fit_motion: bool,
    },
    /// A Tpc routine (the LOADEXTSCHEDULER cue, ffxi-event/src/cue.rs): the routine's
    /// schedulers live in container A (the pending vec's file id); container B's clips join
    /// A's assets before the routine queues so its Motion stages can resolve the waist clip -
    /// the merge happens up front because the entity's ActionAssets is first-writer-wins, so a
    /// second DAT could not attach separately (A's clips keep any name B also ships). `b`
    /// is None when the actor's CIB waist byte loads A only.
    TpcRoutine {
        actor_id: u32,
        target_id: u32,
        b: Option<u32>,
        routine: [u8; 4],
        duration: u16,
        /// The cue's wire actor; the miss paths report it done.
        cutscene_actor: Option<kuluu_snapshot::CutsceneActor>,
    },
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource, Default)]
pub struct ActionDatCache {
    root: Option<Arc<ffxi_dat::DatRoot>>,
    lru: ActionDatLru,
    tasks: HashMap<u32, bevy::tasks::Task<ParsedActionDat>>,
    pending: Vec<(u32, PendingActionDispatch)>,
}

#[cfg(not(target_arch = "wasm32"))]
impl ActionDatCache {
    /// Every cached parse, in-flight load and deferred dispatch belongs to the install it was
    /// read from, so a launcher DAT-path change drops all three rather than serving the next
    /// cast from a stale install.
    fn adopt_root(&mut self, root: Option<Arc<ffxi_dat::DatRoot>>) {
        self.root = root;
        self.lru = ActionDatLru::default();
        self.tasks.clear();
        self.pending.clear();
    }

    fn request(&mut self, file_id: u32) {
        if self.tasks.contains_key(&file_id) {
            return;
        }
        let root = self.root.clone();
        let task = bevy::tasks::AsyncComputeTaskPool::get()
            .spawn(async move { load_action_dat(root, file_id) });
        self.tasks.insert(file_id, task);
    }

    fn defer(&mut self, file_id: u32, dispatch: PendingActionDispatch) {
        self.request(file_id);
        if let PendingActionDispatch::TpcRoutine { b: Some(b), .. } = &dispatch {
            self.request(*b);
        }
        self.pending.push((file_id, dispatch));
    }

    fn cancel_pending_item_actor(&mut self, id: u32) {
        self.pending.retain(|(_, dispatch)| {
            !matches!(dispatch, PendingActionDispatch::Action {
                actor_id, executor: CompletionExecutor::ItemTasks, ..
            } if *actor_id == id)
        });
    }
}

// An unresolvable/unreadable file caches as an empty parse, so a broken DAT path degrades to the
// pre-existing "no effect" behaviour instead of re-spawning a load per cast.
#[cfg(not(target_arch = "wasm32"))]
fn load_action_dat(root: Option<Arc<ffxi_dat::DatRoot>>, file_id: u32) -> ParsedActionDat {
    let bytes = read_dat_bytes(root, file_id);
    let tree = ffxi_dat::chunk::walk_tree(&bytes);
    let (schedulers, mut assets, report, cameras) = parse_action_tree_reporting(&tree);
    let auto_starts = if ffxi_dat::zone_dat::is_zone_model_file(file_id)
        || ffxi_dat::zone_dat::is_moghouse_model_file(file_id)
    {
        zone_ambient::zone_auto_start_routines(&tree, &assets)
    } else {
        Vec::new()
    };
    if ffxi_dat::zone_dat::is_zone_model_file(file_id) {
        // A zone routine (s2c 0x038, the MAPSCHEDULOR cue) reads the zone's model DAT, which
        // the zone load already read. Its unattached generators sit at their zone position,
        // as the zone-DAT door directories' do.
        assets.zone_space_unattached = true;
        assets.apply_d3m_load_context(EffectFileLoad::ZoneLoad);
    } else {
        // An action requests its effect DAT on demand, after the zone load has finished.
        assets.apply_d3m_load_context(EffectFileLoad::OutsideZoneLoad);
    }
    report_effect_coverage(file_id, &report);
    ParsedActionDat {
        schedulers,
        assets: Arc::new(assets),
        cameras,
        auto_starts,
    }
}

#[cfg(not(target_arch = "wasm32"))]
type CoverageKey = (Option<ffxi_dat::particle_gen::GeneratorSection>, u8);

#[cfg(not(target_arch = "wasm32"))]
static REPORTED_COVERAGE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashSet<CoverageKey>>,
> = std::sync::OnceLock::new();

/// One warn per (stream, opcode) for the whole process, naming the first effect DAT it was seen
/// in. The rate limit is the set, not a clock — a reload after a cache eviction or a DAT-root
/// switch stays quiet. Keying on the file as well would be a line per opcode per DAT, and the
/// corpus census (kuluu-render/tests/effect_instruction_census.rs) measures ~200 distinct codes
/// spread across nearly every file, so that key would flood a session's log rather than report.
#[cfg(not(target_arch = "wasm32"))]
fn report_effect_coverage(file_id: u32, report: &EffectCoverageReport) {
    let Ok(mut seen) = REPORTED_COVERAGE.get_or_init(Default::default).lock() else {
        return;
    };
    for &(routine, opcode, words) in &report.unknown_stages {
        if seen.insert((None, opcode)) {
            warn!(
                "effect DAT {file_id}: routine {} stage opcode {opcode:#04x} ({words} dwords) has no handler; the instruction is skipped",
                String::from_utf8_lossy(&routine)
            );
        }
    }
    for (chunk, section, opcode) in report.dropped_generator_opcodes() {
        if seen.insert((Some(section), opcode)) {
            warn!(
                "effect DAT {file_id}: generator {} {section:?} opcode {opcode:#04x} is dropped",
                String::from_utf8_lossy(&chunk)
            );
        }
    }
}

/// How a completion effect DAT's `main` runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionExecutor {
    /// Every link is inlined at its call frame.
    Flatten,
    /// Links run as tasks, so blocking links hold their callers.
    Tasks,
    /// [`Self::Tasks`] with the item motion contract.
    ItemTasks,
}

impl CompletionExecutor {
    /// Spell and item completions run as task graphs. A spell `main` blocks on the caster's
    /// finish routine (0x3C `shbk`), which blocks on the global `wash`, so the spell's own
    /// sounds wait for the finish motion. Weapon skills, abilities and mob skills keep the
    /// flatten.
    pub fn for_category(action_kind: u8) -> Self {
        match action_kind {
            ffxi_proto::melee::CATEGORY_ITEM_FINISH => Self::ItemTasks,
            ffxi_proto::melee::CATEGORY_MAGIC_FINISH => Self::Tasks,
            _ => Self::Flatten,
        }
    }
}

/// Queue the spell's `main` routine on the caster with its assets and target. A completion
/// effect alongside a running cast (or vice versa) is normal retail behaviour: the routine
/// pushes instead of replacing, and the first writer's ActionAssets/ActionTarget stay put
/// (the `_if_new` inserts keep them when the component was already present). The routine
/// carries its own DAT's assets, so its stages still resolve against this DAT.
#[cfg(not(target_arch = "wasm32"))]
fn apply_action_dispatch(
    parsed: &ParsedActionDat,
    actor_routines: Option<&HashMap<ffxi_dat::datid::DatId, Scheduler>>,
    global: Option<&GlobalEffectDir>,
    actor_entity: Entity,
    target_entity: Option<Entity>,
    executor: CompletionExecutor,
    commands: &mut Commands,
) {
    // A spell DAT's `main` links the caster's own finish routine (0x3C `shbk`), which in turn
    // links global-dir routines — so the lookup must span all three tiers.
    let mut lookup = RoutineLookup::new().with_dat(&parsed.schedulers);
    if let Some(r) = actor_routines {
        lookup = lookup.with_actor(r);
    }
    if let Some(g) = global {
        lookup = lookup.with_dat(&g.schedulers);
    }
    let active = match executor {
        CompletionExecutor::ItemTasks => ActiveScheduler::item_completion(&lookup),
        CompletionExecutor::Tasks => ActiveScheduler::task_graph(&lookup),
        CompletionExecutor::Flatten => ActiveScheduler::from_routine(&lookup, b"main"),
    };
    let active = active.or_else(|| {
        parsed
            .schedulers
            .first()
            .map(ActiveScheduler::from_scheduler)
    });
    let Some(active) = active else { return };
    enqueue_routine(
        commands,
        actor_entity,
        active
            .with_target(target_entity)
            .with_assets(Arc::clone(&parsed.assets)),
    );
    commands
        .entity(actor_entity)
        .try_insert_if_new((*parsed.assets).clone())
        .try_insert_if_new(ActionTarget(target_entity));
}

/// Queues an emote routine out of a cached emote file. Each Motion stage fits one loop of its
/// clip into the stage duration, as the reference emote traces show
/// (docs/emote-motion-routine-observations-20261215-implement-e684-w37.json `paired_check`).
#[cfg(not(target_arch = "wasm32"))]
fn apply_routine_dispatch(
    parsed: &ParsedActionDat,
    routine: &[u8; 4],
    actor_entity: Entity,
    target_entity: Option<Entity>,
    cutscene_actor: Option<kuluu_snapshot::CutsceneActor>,
    q_scheds: &mut Query<&mut ActiveSchedulers>,
    pending_inserts: &mut HashMap<Entity, Vec<ActiveScheduler>>,
    commands: &mut Commands,
) -> bool {
    let Some(mut active) = ActiveScheduler::from_main(&parsed.schedulers, routine)
        .map(ActiveScheduler::fitting_motion_loops)
    else {
        return false;
    };
    active.cutscene_motion_actor = cutscene_actor;
    queue_routine_on_actor(
        parsed,
        active,
        actor_entity,
        target_entity,
        q_scheds,
        pending_inserts,
        commands,
    );
    true
}

/// Same insert-or-push as apply_action_dispatch: a second routine (an emote or cutscene
/// motion) mid-cast runs alongside the other instead of replacing it.
#[cfg(not(target_arch = "wasm32"))]
fn queue_routine_on_actor(
    parsed: &ParsedActionDat,
    active: ActiveScheduler,
    actor_entity: Entity,
    target_entity: Option<Entity>,
    q_scheds: &mut Query<&mut ActiveSchedulers>,
    pending_inserts: &mut HashMap<Entity, Vec<ActiveScheduler>>,
    commands: &mut Commands,
) {
    queue_routine_on_actor_assets(
        &parsed.assets,
        active,
        actor_entity,
        target_entity,
        q_scheds,
        pending_inserts,
        commands,
    );
}

/// The Tpc form of the above (the LOADEXTSCHEDULER cue, ffxi-event/src/cue.rs): the assets are
/// the two containers' merged set, not one file's.
#[cfg(not(target_arch = "wasm32"))]
fn queue_routine_on_actor_assets(
    assets: &ActionAssets,
    active: ActiveScheduler,
    actor_entity: Entity,
    target_entity: Option<Entity>,
    q_scheds: &mut Query<&mut ActiveSchedulers>,
    pending_inserts: &mut HashMap<Entity, Vec<ActiveScheduler>>,
    commands: &mut Commands,
) {
    let fresh = queue_active_scheduler(
        actor_entity,
        active.with_target(target_entity),
        q_scheds,
        pending_inserts,
    );
    if fresh {
        commands
            .entity(actor_entity)
            .insert_if_new(assets.clone())
            .insert_if_new(ActionTarget(target_entity));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn actor_routines_via_mut<'a>(
    entity: Entity,
    q_children: &Query<&Children>,
    q_actors: &'a Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
) -> Option<&'a HashMap<ffxi_dat::datid::DatId, Scheduler>> {
    q_children
        .get(entity)
        .ok()?
        .iter()
        .find_map(|child| q_actors.get(child).ok())
        .map(|actor| actor.routines())
}

/// Flattens an event or emote file routine for `caster`.
///
/// Links resolve through the file, then the caster's own routines, then the global effect dir.
/// A spell DAT's `main`, for example, links the caster's invoke routine out of its skeleton DAT.
/// A 0x3C link resolves only in the caster's own routines. The Survival Guide departure's guide
/// carries no `shwh`, so that link runs nothing and holds nothing.
#[cfg(not(target_arch = "wasm32"))]
fn flatten_file_routine(
    file: &[Scheduler],
    routine: &[u8; 4],
    caster: Entity,
    q_children: &Query<&Children>,
    q_actors: &Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
    global: Option<&GlobalEffectDir>,
) -> Option<ActiveScheduler> {
    let mut own = RoutineLookup::new();
    let mut lookup = RoutineLookup::new().with_dat(file);
    if let Some(r) = actor_routines_via_mut(caster, q_children, q_actors) {
        own = own.with_actor(r);
        lookup = lookup.with_actor(r);
    }
    if let Some(g) = global {
        lookup = lookup.with_dat(&g.schedulers);
    }
    ActiveScheduler::from_routine_with_caster(&lookup, &own, routine)
}

/// Scales each shot-dissolve stage of a cue-started routine by the cue's 0x45 duration
/// operand, as the camera routes are. Retail scales the dissolve's `[record+6]` frames by
/// the routine's speed ratio (FFXiMain.dll 30261102_0 VA 0x10058CAB), and the stage
/// event carries only the raw frames. The afterimage drive's duration is scaled the same
/// way (handler VA 0x10058D94).
#[cfg(not(target_arch = "wasm32"))]
fn scale_shot_dissolves(
    schedulers: &[Scheduler],
    routine: [u8; 4],
    duration_override: u16,
    stages: &mut [TimedStage],
) {
    let Some(named) = schedulers.iter().find(|s| s.name == routine) else {
        return;
    };
    let ratio = crate::cutscene::scheduler_speed_ratio(duration_override, named.end_frame());
    if ratio == 1.0 {
        return;
    }
    for timed in stages.iter_mut().filter(|t| {
        matches!(
            t.stage.kind,
            StageKind::ShotDissolve | StageKind::AfterimageDrive
        )
    }) {
        timed.stage.duration_frames = (timed.stage.duration_frames as f32 * ratio)
            .round()
            .clamp(0.0, f32::from(i16::MAX)) as i16;
    }
}

// A CameraRoute stage drives the operator camera instead of the skeleton (research/XIClient
// Game/Scheduler/Tags/0x04.cpp HandleTag0x04): one task per such stage, each scaled by the 0x45
// duration operand against the routine's authored end frame - the same ratio kuluu-session
// applies when it arms the WAIT* hold for this cue. The endpoints a route substitutes come from
// the held cutscene frame or, without one, the operator camera's live state
// (START_AT_CURRENT_POS) and the player's default chase state (END_AT_CURRENT_POS), both
// captured at start time.
#[cfg(not(target_arch = "wasm32"))]
fn start_cutscene_camera_tasks(
    parsed: &ParsedActionDat,
    active: &ActiveScheduler,
    duration_override: u16,
    q_cam: &Query<(&Transform, &Projection), With<crate::view_camera::OperatorCamera>>,
    q_self: &Query<
        (&Transform, Option<&BakedActor>),
        (With<IsSelf>, Without<crate::view_camera::OperatorCamera>),
    >,
    mode: &crate::view_camera::CameraMode,
    tasks: &mut ResMut<CutsceneCameraTasks>,
    actor_entity: Entity,
    target_entity: Option<Entity>,
    self_attach: Transform,
    q_attach: &Query<
        (&Transform, Option<&BakedActor>),
        (
            With<crate::components::WorldEntity>,
            Without<crate::view_camera::OperatorCamera>,
        ),
    >,
    q_children: &Query<&Children>,
    q_render: &Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
) {
    let Some(named) = parsed.schedulers.iter().find(|s| s.name == active.name()) else {
        return;
    };
    let ratio = crate::cutscene::scheduler_speed_ratio(duration_override, named.end_frame());

    let Some((cam_t, cam_proj)) = q_cam.single().ok() else {
        tracing::debug!(
            target: "kuluu_render::scheduler_runtime",
            routine = %fourcc(active.name()),
            "no operator camera to start the cutscene route from; its stages are dropped"
        );
        return;
    };
    // A held cutscene frame is the camera's current state. The chase camera can write
    // the operator transform earlier in the frame, before the hold is applied again.
    let held = tasks
        .held()
        .map(crate::cutscene_camera::CurrentCameraState::from);
    let Some(current) =
        held.or_else(|| crate::cutscene_camera::capture_current_camera(cam_t, cam_proj))
    else {
        tracing::debug!(
            target: "kuluu_render::scheduler_runtime",
            routine = %fourcc(active.name()),
            "the operator camera is not a perspective projection; the route stages are dropped"
        );
        return;
    };
    let default_chase = q_self.single().ok().map(|(self_t, baked)| {
        crate::cutscene_camera::default_chase_endpoint(
            self_t,
            baked,
            matches!(*mode, crate::view_camera::CameraMode::FirstPerson),
        )
    });

    for stage in active
        .stages
        .iter()
        .filter(|t| t.stage.kind == StageKind::CameraRoute)
    {
        let Some(cam) = parsed.cameras.get(&stage.stage.id) else {
            tracing::debug!(
                target: "kuluu_render::scheduler_runtime",
                routine = %fourcc(active.name()),
                camera = %String::from_utf8_lossy(&stage.stage.id),
                "camera route stage names no kind 0x06 chunk in the file; the stage is dropped"
            );
            continue;
        };
        let Some(default_chase) = default_chase else {
            tracing::debug!(
                target: "kuluu_render::scheduler_runtime",
                routine = %fourcc(active.name()),
                camera = %String::from_utf8_lossy(&stage.stage.id),
                "no player entity for the route's end point; the stage is dropped"
            );
            continue;
        };
        let total_frames = stage.stage.duration_u32() as f32 * ratio;
        let attach_frame = match cutscene_attach_frame(cam, actor_entity, target_entity) {
            Ok(frame) => frame,
            Err(miss) => {
                tracing::debug!(
                    target: "kuluu_render::scheduler_runtime",
                    routine = %fourcc(active.name()),
                    camera = %String::from_utf8_lossy(&stage.stage.id),
                    attachment_info = cam.attachment_info,
                    "{miss}; the route plays in world space"
                );
                None
            }
        };
        let mut attach = None;
        if let Some(frame) = attach_frame {
            let resolved = frame.matrix(|at| {
                let (xform, baked) = q_attach.get(at.actor).map_err(|_| AttachMiss::ActorGone)?;
                let render = q_children.get(at.actor).ok().and_then(|children| {
                    children.iter().find_map(|child| q_render.get(child).ok())
                });
                let point = crate::cutscene_camera::eid_model_point(at.locator, baked, render)
                    .ok_or(AttachMiss::LocatorUnresolved)?;
                // The local player's rendered Transform lags its pose, and a
                // zero-interp attach freezes the matrix at start, so the player
                // attaches at `self_attach` instead (see self_attach_transform).
                let xform = if q_self.get(at.actor).is_ok() {
                    self_attach
                } else {
                    *xform
                };
                tracing::debug!(
                    camera = %String::from_utf8_lossy(&stage.stage.id),
                    actor = ?at.actor,
                    locator = at.locator,
                    translation = ?xform.translation,
                    rotation = ?xform.rotation,
                    model_point = ?point,
                    world_point = ?crate::cutscene_camera::eid_world_point(&xform, point),
                    "camera route attach locator"
                );
                Ok((xform, point))
            });
            match resolved {
                Ok(initial_matrix) => {
                    tracing::debug!(
                        camera = %String::from_utf8_lossy(&stage.stage.id),
                        attachment_info = cam.attachment_info,
                        matrix = ?initial_matrix,
                        "camera route attach matrix"
                    );
                    attach = Some(crate::cutscene_camera::AttachStart {
                        frame,
                        interp: cam.interp_factor as f32 / ffxi_dat::camera::INTERP_FACTOR_SCALE,
                        initial_matrix,
                    });
                }
                Err(AttachMiss::LocatorUnresolved) => {
                    tracing::debug!(
                        target: "kuluu_render::scheduler_runtime",
                        routine = %fourcc(active.name()),
                        camera = %String::from_utf8_lossy(&stage.stage.id),
                        attachment_info = cam.attachment_info,
                        "camera route attach locator does not resolve; the stage is dropped"
                    );
                    continue;
                }
                // A required actor is gone: the reference takes the identity matrix, so the
                // route plays in world space.
                Err(miss) => tracing::debug!(
                    target: "kuluu_render::scheduler_runtime",
                    routine = %fourcc(active.name()),
                    camera = %String::from_utf8_lossy(&stage.stage.id),
                    attachment_info = cam.attachment_info,
                    "{miss}; the route plays in world space"
                ),
            }
        }
        let task = crate::cutscene_camera::CutsceneCameraTask::start(
            cam,
            total_frames,
            current,
            default_chase,
            attach,
        );
        tracing::debug!(
            target: "kuluu_render::scheduler_runtime",
            routine = %fourcc(active.name()),
            camera = %String::from_utf8_lossy(&stage.stage.id),
            total_frames,
            attached = attach.is_some(),
            "cutscene camera route started"
        );
        tasks.start(task);
    }
}

/// Why a camera route plays in world space or is dropped instead of attaching.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AttachMiss {
    Unported(u32),
    ActorGone,
    LocatorUnresolved,
}

#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Display for AttachMiss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AttachMiss::Unported(mode) => {
                write!(f, "camera route attach mode {mode} is not ported")
            }
            AttachMiss::ActorGone => f.write_str("camera route attach actor is gone"),
            AttachMiss::LocatorUnresolved => {
                f.write_str("camera route attach locator does not resolve")
            }
        }
    }
}

/// The actors and locators a camera route attaches to. The caster is the cue's actor and the
/// target is its partner. `Ok(None)` is world space (mode 0). A mode that needs the target
/// fails with `ActorGone` when the partner is not tracked.
#[cfg(not(target_arch = "wasm32"))]
fn cutscene_attach_frame(
    cam: &ffxi_dat::camera::CameraResource,
    caster: Entity,
    target: Option<Entity>,
) -> Result<Option<crate::cutscene_camera::AttachFrame>, AttachMiss> {
    use crate::cutscene_camera::{ActorLocator, AttachFrame};
    use ffxi_dat::camera::CameraAttachFrame;
    let on_caster = |locator| ActorLocator {
        actor: caster,
        locator,
    };
    let on_target = |locator| {
        target
            .map(|actor| ActorLocator { actor, locator })
            .ok_or(AttachMiss::ActorGone)
    };
    Ok(Some(match cam.attach_frame() {
        CameraAttachFrame::World => return Ok(None),
        CameraAttachFrame::Unported { mode } => return Err(AttachMiss::Unported(mode)),
        CameraAttachFrame::Caster { locator } => AttachFrame::Actor(on_caster(locator)),
        CameraAttachFrame::Target { locator } => AttachFrame::Actor(on_target(locator)?),
        CameraAttachFrame::CasterTowardTarget {
            caster_locator,
            target_locator,
        } => AttachFrame::Toward {
            origin: on_caster(caster_locator),
            facing: on_target(target_locator)?,
        },
        CameraAttachFrame::TargetTowardCaster {
            target_locator,
            caster_locator,
        } => AttachFrame::Toward {
            origin: on_target(target_locator)?,
            facing: on_caster(caster_locator),
        },
    }))
}

/// The local player's frame for a camera route that attaches to it.
///
/// An event placement (0xBA) is where the player is drawn, so it wins. The
/// Ancestry Moogle scene map places the player at the scene origin, far from
/// the server pose, and its routes frame that spot
/// (docs/ancestry-moogle-ghost-display-impl-anc-ghost-20261208.json).
/// Otherwise the snapshot pose is the event's position and heading at this
/// instant. The rendered Transform still lags it: the walker walks to it and
/// the heading slerps at SELF_VISUAL_YAW_RATE.
#[cfg(not(target_arch = "wasm32"))]
fn self_attach_transform(
    placement: Option<&crate::cutscene_self_placement::CutsceneSelfPlacement>,
    self_pos: &kuluu_snapshot::Position,
) -> Transform {
    match placement.and_then(|p| p.held()) {
        Some((translation, rotation)) => Transform {
            translation,
            rotation,
            ..Default::default()
        },
        None => Transform {
            translation: crate::coords::ffxi_to_bevy(self_pos.pos),
            rotation: crate::coords::heading_to_quat(self_pos.heading),
            ..Default::default()
        },
    }
}

// Applies dispatches whose action-DAT parse has landed. A cache miss therefore delays the
// completion effect by the load's frames-in-flight instead of stalling the frame it arrived on;
// the routine's internal timeline (motion + particles + SE) shifts as one unit.
#[cfg(not(target_arch = "wasm32"))]
pub fn poll_action_dat_tasks(
    mut cache: ResMut<ActionDatCache>,
    tracked: Res<crate::scene::TrackedEntities>,
    q_children: Query<&Children>,
    mut q_actors: Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
    global: Option<Res<GlobalEffectDir>>,
    mut tasks: ResMut<CutsceneCameraTasks>,
    q_cam: Query<(&Transform, &Projection), With<crate::view_camera::OperatorCamera>>,
    q_self: Query<
        (&Transform, Option<&BakedActor>),
        (With<IsSelf>, Without<crate::view_camera::OperatorCamera>),
    >,
    q_attach: Query<
        (&Transform, Option<&BakedActor>),
        (
            With<crate::components::WorldEntity>,
            Without<crate::view_camera::OperatorCamera>,
        ),
    >,
    (mode, placement): (
        Res<crate::view_camera::CameraMode>,
        Option<Res<crate::cutscene_self_placement::CutsceneSelfPlacement>>,
    ),
    state: Res<crate::snapshot::SceneState>,
    trace: Option<Res<VfxTrace>>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
) {
    use bevy::tasks::futures_lite::future;
    let tracing = trace.is_some_and(|t| t.0);
    let self_attach = self_attach_transform(placement.as_deref(), &state.snapshot.self_pos);
    if cache.tasks.is_empty() && cache.pending.is_empty() {
        return;
    }
    let mut landed = Vec::new();
    cache.tasks.retain(
        |file_id, task| match future::block_on(future::poll_once(task)) {
            Some(parsed) => {
                landed.push((*file_id, Arc::new(parsed)));
                false
            }
            None => true,
        },
    );
    for (file_id, parsed) in landed {
        cache.lru.insert(file_id, parsed);
    }
    if cache.pending.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut cache.pending);
    for (file_id, dispatch) in pending {
        let b_file = match &dispatch {
            PendingActionDispatch::TpcRoutine { b: Some(b), .. } => Some(*b),
            _ => None,
        };
        let Some(parsed) = cache.lru.get_and_promote(file_id) else {
            // Still in flight — or evicted before this entry drained, in which case re-request.
            cache.defer(file_id, dispatch);
            continue;
        };
        let parsed_b = b_file.and_then(|b| cache.lru.get_and_promote(b));
        if b_file.is_some() && parsed_b.is_none() {
            cache.defer(file_id, dispatch);
            continue;
        }
        match dispatch {
            PendingActionDispatch::Action {
                actor_id,
                actor_entity,
                target_id,
                executor,
            } => {
                let Some(&current_actor) = tracked.by_id.get(&actor_id) else {
                    continue;
                };
                // A server ID can identify a new actor by the time this item DAT loads.
                if executor == CompletionExecutor::ItemTasks && current_actor != actor_entity {
                    continue;
                }
                let actor_entity = current_actor;
                let target_entity = target_id.and_then(|id| tracked.by_id.get(&id).copied());
                let actor_routines = actor_routines_via_mut(actor_entity, &q_children, &q_actors);
                apply_action_dispatch(
                    &parsed,
                    actor_routines,
                    global.as_deref(),
                    actor_entity,
                    target_entity,
                    executor,
                    &mut commands,
                );
            }
            PendingActionDispatch::Routine {
                actor_id,
                target_id,
                routine,
                duration,
                cutscene_actor,
                fit_motion,
            } => {
                let Some(&actor_entity) = tracked.by_id.get(&actor_id) else {
                    // Report even when the actor is not tracked: the session's pending hold
                    // releases on this message (kuluu-session/src/state.rs
                    // AgentCommand::CutsceneMotionDone); a miss would wait out the deadline.
                    if let Some(actor) = cutscene_actor {
                        motion_done.write(CutsceneMotionDone {
                            actor,
                            key: routine,
                        });
                    } else if tracing {
                        info!(
                            "animationtest trace: file {} `{}` unresolved — actor 0x{actor_id:08X} not tracked",
                            file_id,
                            String::from_utf8_lossy(&routine),
                        );
                    }
                    continue;
                };
                let target_entity = tracked.by_id.get(&target_id).copied();
                let Some(mut active) = flatten_file_routine(
                    &parsed.schedulers,
                    &routine,
                    actor_entity,
                    &q_children,
                    &q_actors,
                    global.as_deref(),
                ) else {
                    // A cutscene motion's key is not an emote name: report the miss so the
                    // session's hold releases (kuluu-session/src/state.rs
                    // AgentCommand::CutsceneMotionDone), instead of playing a local clip.
                    if let Some(actor) = cutscene_actor {
                        motion_done.write(CutsceneMotionDone {
                            actor,
                            key: routine,
                        });
                    } else {
                        play_local_emote_clip(&routine, actor_entity, &q_children, &mut q_actors);
                    }
                    continue;
                };
                if active.has_camera_route() {
                    start_cutscene_camera_tasks(
                        &parsed,
                        &active,
                        duration,
                        &q_cam,
                        &q_self,
                        &mode,
                        &mut tasks,
                        actor_entity,
                        target_entity,
                        self_attach,
                        &q_attach,
                        &q_children,
                        &q_actors,
                    );
                    active
                        .stages
                        .retain(|t| t.stage.kind != StageKind::CameraRoute);
                }
                scale_shot_dissolves(&parsed.schedulers, routine, duration, &mut active.stages);
                active.cutscene_motion_actor = cutscene_actor;
                if fit_motion {
                    active = active.fitting_motion_loops();
                }
                // Own DAT assets: the entity keeps its first ActionAssets while `dead` runs.
                active.assets = Some(Arc::clone(&parsed.assets));
                if !active.stages.is_empty() {
                    if tracing {
                        info!(
                            "animationtest trace: file {} `{}` resolved — {} stages ({} particle) on actor 0x{actor_id:08X}",
                            file_id,
                            String::from_utf8_lossy(&routine),
                            active.stages.len(),
                            active
                                .stages
                                .iter()
                                .filter(|t| t.stage.kind == StageKind::Particle)
                                .count(),
                        );
                    }
                    queue_routine_on_actor(
                        &parsed,
                        active,
                        actor_entity,
                        target_entity,
                        &mut q_scheds,
                        &mut pending_inserts,
                        &mut commands,
                    );
                }
            }
            PendingActionDispatch::TpcRoutine {
                actor_id,
                target_id,
                routine,
                duration,
                cutscene_actor,
                ..
            } => {
                let Some(&actor_entity) = tracked.by_id.get(&actor_id) else {
                    // Report even when the actor is not tracked: the session's pending hold
                    // releases on this message (kuluu-session/src/state.rs
                    // AgentCommand::CutsceneMotionDone); a silent miss would sit it out its
                    // whole DAT-length deadline.
                    if let Some(actor) = cutscene_actor {
                        motion_done.write(CutsceneMotionDone {
                            actor,
                            key: routine,
                        });
                    }
                    continue;
                };
                let target_entity = tracked.by_id.get(&target_id).copied();
                let Some(mut active) = flatten_file_routine(
                    &parsed.schedulers,
                    &routine,
                    actor_entity,
                    &q_children,
                    &q_actors,
                    global.as_deref(),
                ) else {
                    // A cutscene motion's key is not an emote name: report the miss so the
                    // session's hold releases (kuluu-session/src/state.rs
                    // AgentCommand::CutsceneMotionDone), instead of playing a local clip.
                    if let Some(actor) = cutscene_actor {
                        motion_done.write(CutsceneMotionDone {
                            actor,
                            key: routine,
                        });
                    } else {
                        if tracing {
                            info!(
                                "animationtest trace: file {} `{}` unresolved for actor 0x{actor_id:08X} — falling back to a local clip",
                                file_id,
                                String::from_utf8_lossy(&routine),
                            );
                        }
                        play_local_emote_clip(&routine, actor_entity, &q_children, &mut q_actors);
                    }
                    continue;
                };
                let assets = if let Some(parsed_b) = &parsed_b {
                    let mut merged = (*parsed.assets).clone();
                    let mut a_ids: std::collections::HashSet<ffxi_dat::datid::DatId> =
                        merged.animations.iter().map(|an| an.id).collect();
                    merged.animations.extend(
                        parsed_b
                            .assets
                            .animations
                            .iter()
                            .filter(|an| a_ids.insert(an.id))
                            .cloned(),
                    );
                    merged
                } else {
                    (*parsed.assets).clone()
                };
                if active.has_camera_route() {
                    start_cutscene_camera_tasks(
                        &parsed,
                        &active,
                        duration,
                        &q_cam,
                        &q_self,
                        &mode,
                        &mut tasks,
                        actor_entity,
                        target_entity,
                        self_attach,
                        &q_attach,
                        &q_children,
                        &q_actors,
                    );
                    active
                        .stages
                        .retain(|t| t.stage.kind != StageKind::CameraRoute);
                }
                active.cutscene_motion_actor = cutscene_actor;
                if !active.stages.is_empty() {
                    queue_routine_on_actor_assets(
                        &assets,
                        active,
                        actor_entity,
                        target_entity,
                        &mut q_scheds,
                        &mut pending_inserts,
                        &mut commands,
                    );
                }
            }
        }
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_scheds, &mut commands);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_sound_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_actors: Query<&ActionAssets>,
    q_scheds: Query<&ActiveSchedulers>,
    q_children: Query<&Children>,
    q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    q_target: Query<&ActionTarget>,
    q_self: Query<(), With<IsSelf>>,
    // `Transform`, not `GlobalTransform`, for the same reason spawn_particle_generators reads
    // it: world entities are roots, and a frame-0 stage fires on the insert frame, before
    // PostUpdate has propagated anything — a `GlobalTransform` read there is Ok-but-identity,
    // which would place the emitter at the world origin and get it culled to silence.
    q_transform: Query<&Transform>,
    global: Option<Res<GlobalEffectDir>>,
    mut sfx_writer: MessageWriter<crate::audio::SfxEvent>,
) {
    for ev in events.read() {
        let kind = ev.stage.stage.kind;
        if !matches!(
            kind,
            StageKind::SoundOnCaster | StageKind::SoundOnTarget | StageKind::SoundNonPositional
        ) {
            continue;
        }
        // A 0x4A sound plays only for its routine's local player: retail gates
        // playback through the control-actor predicate (FFXiMain.dll retail-2026-09
        // RVA 0x5B5DA; ffxi-dat/src/scheduler.rs PLAYER_ONLY_SOUND_OPCODE).
        if ev.stage.stage.raw_type == ffxi_dat::scheduler::PLAYER_ONLY_SOUND_OPCODE
            && ev.target.is_none_or(|target| q_self.get(target).is_err())
        {
            continue;
        }

        // research/xim EffectRoutineInstance.kt appendChildSequences,592-604 — routine DAT, then the actor's
        // own resource dirs (weapon `skaz`, face `atk1..4`), then the global dir.
        let actor_assets = q_children
            .get(ev.actor)
            .ok()
            .and_then(|c| c.iter().find_map(|child| q_render.get(child).ok()))
            .map(|a| a.action_assets());
        let tiers = [
            stage_dat_assets(ev, q_scheds.get(ev.actor).ok(), q_actors.get(ev.actor).ok()),
            actor_assets,
            global.as_ref().map(|g| &g.assets),
        ];
        let Some(res) = tiers.into_iter().flatten().find_map(|a| {
            ffxi_dat::action::resolve_stage_to_se(
                &ev.stage.stage.id,
                kind,
                &a.generators,
                &a.sound_defs,
                &a.seps,
                ev.stage.stage.sound_range,
            )
        }) else {
            continue;
        };

        if kind == StageKind::SoundNonPositional {
            sfx_writer.write(crate::audio::SfxEvent::new(res.se_id));
            continue;
        }
        // The routine's own target first: the entity's ActionTarget keeps its first writer, so
        // a self-cast Cure that starts during a Stone on a mob would site at the mob.
        let target = ev
            .target
            .or_else(|| q_target.get(ev.actor).ok().and_then(|t| t.0));
        let origin = sound_origin_entity(res.on_caster, ev.actor, target);
        // The emitter's authored AudioRangeSetup (stage payload or the generator's 0x4C
        // block) drives the retail Calc3D law; an unauthored range falls to its class
        // defaults inside that function.
        let weight = if res.attached {
            crate::audio::ATTACHED_VERTICAL_WEIGHT
        } else {
            crate::audio::UNATTACHED_VERTICAL_WEIGHT
        };
        sfx_writer.write(match q_transform.get(origin) {
            Ok(xf) => crate::audio::SfxEvent::at_ranged(
                res.se_id,
                xf.translation,
                res.near,
                res.far,
                weight,
            ),
            Err(_) => crate::audio::SfxEvent::new(res.se_id),
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_motion_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_children: Query<&Children>,
    q_assets: Query<&ActionAssets>,
    q_scheds: Query<&ActiveSchedulers>,
    global: Option<Res<GlobalEffectDir>>,
    mut q_actors: Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
) {
    for ev in events.read() {
        let event_routine = || {
            q_scheds
                .get(ev.actor)
                .is_ok_and(|s| s.runs_event_cue(ev.identity.routine_instance))
        };
        // An event routine that starts on an actor ends the hold an earlier one left on it: the
        // Waypoint's held activation pose blends back to idle when `stp0` starts, 40 frames
        // before `stp0` plays its own motion
        // (docs/waypoint-activation-scheduler-observations-20261129.json rule 4). The first stage
        // of a flattened routine is its own start marker.
        if ev.stage.stage.kind == StageKind::StartRoutineMarker
            && ev.identity.stage_slot == 0
            && event_routine()
        {
            for &child in q_children.get(ev.actor).into_iter().flatten() {
                if let Ok(mut actor) = q_actors.get_mut(child) {
                    actor.release_unlimited_motion();
                }
            }
            continue;
        }
        if ev.stage.stage.kind != StageKind::Motion {
            continue;
        }
        // Only item task graphs have a recorded authored-duration contract
        // (docs/item-use-blocking-observations.json `item_motion_contract`).
        let item_motion = q_scheds
            .get(ev.actor)
            .is_ok_and(|s| s.runs_item_tasks(ev.identity.routine_instance));
        let fitted_motion = q_scheds
            .get(ev.actor)
            .is_ok_and(|s| s.runs_fitted_motion(ev.identity.routine_instance));
        let speed = q_scheds
            .get(ev.actor)
            .map_or(1.0, |s| s.routine_speed(ev.identity.routine_instance));
        let event_motion = event_routine();
        // The `dead` routine's last Motion stage is the corpse pose a dead actor keeps
        // (actor_state::corpse_idle): `cor?` for a PC, `1cr?` for a mode-0 iron giant.
        let corpse_motion = ev.scheduler == actor_state::death_routine_id().0
            && q_scheds.get(ev.actor).is_ok_and(|s| {
                s.plays_final_motion(ev.identity.routine_instance, ev.identity.stage_slot)
            });
        // research/xim EffectRoutineInterpolatedEffects.kt SkeletonAnimationInstance animationDirs — a skill's body motion is
        // resolved against the skill DAT's own clips first, then the caster's animation
        // directories. The skill DAT's clips ride on the routine (or on the tracked entity's
        // ActionAssets); the render actor is the entity's child.
        let stage = ev.stage.stage;
        let clip = ffxi_dat::datid::DatId::from_name(&stage.id);
        let local_clips: &[ffxi_dat::skel_anim::SkeletonAnimation] = assets_holding(
            stage_dat_assets(ev, q_scheds.get(ev.actor).ok(), q_assets.get(ev.actor).ok()),
            None,
            global.as_ref().map(|g| &g.assets),
            |a| {
                a.animations
                    .iter()
                    .any(|an| an.id.parameterized_match(&clip))
            },
        )
        .map(|a| a.animations.as_slice())
        .unwrap_or(&[]);
        let Ok(children) = q_children.get(ev.actor) else {
            continue;
        };
        for &child in children {
            if let Ok(mut actor) = q_actors.get_mut(child) {
                let motion = crate::ffxi_actor_render::CompletionMotion {
                    local_clips,
                    duration_frames: stage.duration_u32() as f32,
                    max_loops: stage.max_loops,
                    transition_in: crate::ffxi_actor_render::HalfFrames::from_dat(
                        stage.transition_in,
                    ),
                    transition_out: crate::ffxi_actor_render::HalfFrames::from_dat(
                        stage.transition_out,
                    ),
                    clip_range: stage.motion_clip_range,
                };
                if item_motion {
                    actor.begin_item_motion(clip, motion);
                } else if fitted_motion {
                    actor.begin_fitted_motion(clip, motion);
                } else if event_motion {
                    actor.begin_event_motion(clip, motion);
                } else if corpse_motion {
                    actor.begin_corpse_motion(clip, motion);
                } else {
                    actor.begin_completion_motion(clip, motion);
                }
                actor.speed_up_action(speed);
            }
        }
    }
}

// research/xim EffectRoutineInterpolatedEffects.kt FlinchAnimationInstance - the 0x21/0x25 flinch stage plays the
// model's flinch clip ONCE (dfm? for PCs, dfi? otherwise), overwriting idle clips only and
// skipping when the model is animation-locked. This is the visual half of a hit reaction: the
// victim's `damg`/`ldam` routines are sound-only, so without this consumer a hit lands as SE +
// attacker-side sparks while the victim stands still.
// The 0x5A/0x5B defend-pose stage of a PC's `gurd` (Guard), `gur1` (Block) and `pary` (Parry) routines is the same
// reaction with the guard or parry clip. FFXiMain.dll retail-2026-09 sends both to one pose player (RVA 0xCD920):
// the flinch through RVA 0xCDD60, the guard and parry poses through RVA 0xCDE70 and 0xCDF00. The defend
// callers keep the flinch's lock tests and pass their own animationDuration, so this system plays both.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_flinch_stages(
    state: Option<Res<crate::snapshot::SceneState>>,
    prediction: Option<Res<crate::combat_stance::EntityPrediction>>,
    positions: Query<&Transform>,
    mut events: MessageReader<SchedulerStageEvent>,
    q_children: Query<&Children>,
    mut q_render: Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
    q_scheds: Query<&ActiveSchedulers>,
    q_kind: Query<&crate::components::WorldEntity>,
    q_target: Query<&ActionTarget>,
) {
    for ev in events.read() {
        let stage = &ev.stage.stage;
        let host = match stage.kind {
            StageKind::FlinchOnCaster => Some(ev.actor),
            StageKind::FlinchOnTarget => q_target.get(ev.actor).ok().and_then(|t| t.0),
            StageKind::DefendPoseOnCaster if stage.defend_pose.is_some() => Some(ev.actor),
            StageKind::DefendPoseOnTarget if stage.defend_pose.is_some() => {
                q_target.get(ev.actor).ok().and_then(|t| t.0)
            }
            _ => continue,
        };
        let Some(host) = host else { continue };
        // retail skips the flinch when the model is animation-locked or not currentlyIdle
        // (research/xim EffectRoutineInterpolatedEffects.kt) - a swing/cast/death clip owns the
        // pose then, and overwriting it would fight the lock.
        if q_scheds.get(host).is_ok_and(|s| s.is_locked_now()) {
            tracing::debug!(target: "combat", "COMBAT_FLINCH host={} skip-locked", host.index());
            continue;
        }
        let pc = q_kind
            .get(host)
            .is_ok_and(|w| w.kind == kuluu_snapshot::EntityKind::Pc);
        let Ok(children) = q_children.get(host) else {
            continue;
        };
        for &child in children {
            let Ok(mut actor) = q_render.get_mut(child) else {
                continue;
            };
            if !actor.is_pose_idle() {
                tracing::debug!(target: "combat", "COMBAT_FLINCH host={} skip-not-idle", host.index());
                continue;
            }
            if actor.prepared_motions().is_some() {
                let source = if host == ev.actor {
                    ev.target.or_else(|| q_target.get(host).ok()?.0)
                } else {
                    Some(ev.actor)
                };
                let rear = source.is_some_and(|source| {
                    let (Ok(from), Ok(to), Ok(world), Some(state)) = (
                        positions.get(source),
                        positions.get(host),
                        q_kind.get(host),
                        state.as_deref(),
                    ) else {
                        return false;
                    };
                    live_actor_heading(state, prediction.as_deref(), world.id).is_some_and(
                        |angle| {
                            crate::combat_stance::forward_from_rad(angle)
                                .dot(from.translation - to.translation)
                                <= 0.0
                        },
                    )
                });
                let reaction = match stage.defend_pose {
                    Some(pose) if pose.motion == ffxi_dat::scheduler::DefendMotion::Guard => {
                        Some((true, pose.animation_duration))
                    }
                    None => stage.flinch_duration.map(|duration| (false, duration)),
                    _ => None,
                };
                if reaction.is_some_and(|(guard, duration)| {
                    actor.request_reaction(rear, guard, stage.max_loops, duration)
                }) {
                    continue;
                }
            }
            let (clip, anim_dur) = match stage.defend_pose {
                Some(pose) => (actor.defend_clip(pose.motion, pc), pose.animation_duration),
                None => (actor.flinch_clip(pc), stage.flinch_duration.unwrap_or(0.0)),
            };
            let Some(clip) = clip else {
                tracing::debug!(target: "combat", "COMBAT_FLINCH host={} no-reaction-clip kind={:?} pc={pc}", host.index(), stage.kind);
                continue;
            };
            // animationDuration drives the transition in/out in half-frame u16 units
            // (research/xim EffectRoutineInterpolatedEffects.kt), so passing it whole yields
            // animationDuration/2 frames each side; no payload means no transition window.
            let anim_dur = anim_dur.max(0.0);
            tracing::debug!(target: "combat", "COMBAT_FLINCH host={} clip={} pc={pc} dur={anim_dur}",
                    host.index(),
                    clip.as_str());
            actor.begin_completion_motion(
                clip,
                crate::ffxi_actor_render::CompletionMotion {
                    local_clips: &[],
                    duration_frames: anim_dur,
                    max_loops: 1,
                    transition_in: crate::ffxi_actor_render::HalfFrames::from_flinch_total(
                        anim_dur,
                    ),
                    transition_out: crate::ffxi_actor_render::HalfFrames::from_flinch_total(
                        anim_dur,
                    ),
                    clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                },
            );
        }
    }
}

/// How long a 0x028's knockback levels wait on the attacker for the skill
/// routine's knockback stage. The stage's own delay is authored in the
/// routine and is at most a few seconds; a skill whose routine has no
/// knockback stage never fires one, and its levels expire here instead of
/// piling up.
const KNOCKBACK_PENDING_TTL_SECS: f32 = 3.0;

/// The knockback levels of the 0x028s whose routines have not reached their
/// knockback stage yet, keyed by attacker id (research/xim
/// EffectRoutineInstance.kt handleKnockBackRoutine reads the magnitude off the
/// attack context when the stage fires, not when the packet lands).
#[derive(Resource, Default, Debug, PartialEq)]
pub struct PendingKnockbacks {
    by_actor: HashMap<u32, (Vec<(u32, u8)>, f32)>,
}

/// Parks each `ViewerEvent::Knockbacks` on its attacker until the routine
/// stage consumes it, and drops the ones no stage ever claimed.
#[cfg(not(target_arch = "wasm32"))]
pub fn collect_knockback_hits(
    time: Res<Time>,
    events: Res<crate::snapshot::EventLog>,
    mut pending: ResMut<PendingKnockbacks>,
    mut last_seen: Local<u64>,
) {
    let now = time.elapsed_secs();
    pending
        .by_actor
        .retain(|_, (_, expires_at)| *expires_at > now);

    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::Knockbacks { actor_id, hits } = ev else {
            continue;
        };
        pending
            .by_actor
            .insert(*actor_id, (hits.clone(), now + KNOCKBACK_PENDING_TTL_SECS));
    }
}

/// FFXI x/y of a snapshot entity; the self entity reads the self position.
fn knockback_xy(snap: &kuluu_snapshot::SceneSnapshot, id: u32) -> Option<Vec2> {
    if snap.self_char_id == Some(id) {
        return Some(Vec2::new(snap.self_pos.pos.x, snap.self_pos.pos.y));
    }
    snap.entities
        .iter()
        .find(|e| e.id == id)
        .map(|e| Vec2::new(e.pos.x, e.pos.y))
}

/// The routine's knockback stage (ffxi-dat StageKind::Knockback, xim 0x5E /
/// 0xBF): every victim the 0x028 marked shoves away from the attacker, faces
/// it, and plays the knock-down (EffectRoutineInstance.kt
/// handleKnockBackRoutine, KnockBackInstance). The self victim's facing goes
/// to the walker through SelfKnockback so it rides the next Move.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_knockback_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    state: Res<crate::snapshot::SceneState>,
    tracked: Res<crate::scene::TrackedEntities>,
    mut pending: ResMut<PendingKnockbacks>,
    mut self_kb: ResMut<crate::ffxi_actor_render::SelfKnockback>,
    q_kind: Query<&crate::components::WorldEntity>,
    q_roots: Query<&crate::ffxi_actor_render::FfxiRenderRoot>,
    mut q_render: Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
) {
    for ev in events.read() {
        if ev.stage.stage.kind != StageKind::Knockback {
            continue;
        }
        let Ok(caster) = q_kind.get(ev.actor) else {
            continue;
        };
        let Some((hits, _)) = pending.by_actor.remove(&caster.id) else {
            tracing::debug!(target: "combat", "KNOCKBACK stage caster={} no-pending-levels", caster.id);
            continue;
        };
        let snap = &state.snapshot;
        let Some(source) = knockback_xy(snap, caster.id) else {
            continue;
        };
        let animation_frames = ev.stage.stage.flinch_duration.unwrap_or(0.0);
        for (target_id, level) in hits {
            let Some(target) = knockback_xy(snap, target_id) else {
                continue;
            };
            let dir = target - source;
            if dir.length_squared() <= f32::EPSILON {
                continue;
            }
            let Some(&wire) = tracked.by_id.get(&target_id) else {
                continue;
            };
            let Ok(root) = q_roots.get(wire) else {
                continue;
            };
            let Ok(mut actor) = q_render.get_mut(root.0) else {
                continue;
            };
            tracing::debug!(target: "combat", "KNOCKBACK caster={} target={} level={} frames={}", caster.id, target_id, level, animation_frames);
            actor.begin_knockback(dir.normalize(), level, animation_frames);
            if snap.self_char_id == Some(target_id) {
                self_kb.face_toward = Some(source);
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn self_knockback_travels(settings: &crate::graphics_settings::GraphicsSettings) -> bool {
    !(cfg!(feature = "enhanced-ignore-knockback-self") && settings.ignore_knockback_self)
}

/// Applies a routine's animation-mode stage (`StageKind::AnimationMode`: xim opcodes 0x79/0x8C/0xA4/0xA5,
/// `research/xim EffectRoutineInstance.kt handleAdjustAnimationModeRoutine`) to the actor whose routine
/// fired it. That switch selects which family the actor's motion ids resolve against, and a drawn weapon's
/// anchor bones are keyed only inside its own family.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_animation_mode_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_children: Query<&Children>,
    mut q_render: Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
) {
    for ev in events.read() {
        let Some(mode) = ev.stage.stage.animation_mode else {
            continue;
        };
        // The stage belongs to the routine's owner, whose render actor sits among its children (the same
        // walk `actor_routines_via_mut` uses).
        let Ok(children) = q_children.get(ev.actor) else {
            continue;
        };
        for child in children.iter() {
            if let Ok(mut actor) = q_render.get_mut(child) {
                actor.set_animation_mode(mode.slot, mode.variant as u8);
                break;
            }
        }
    }
}
/// Integrates every running knockback on the routine clock and hands the
/// self actor's shove and lock to the walker (KnockBackInstance updateEffect
/// adds the velocity after the movement-lock zeroing; here the walker adds
/// SelfKnockback.pending after zeroing the keys).
#[cfg(not(target_arch = "wasm32"))]
pub fn tick_knockbacks(
    time: Res<Time>,
    state: Res<crate::snapshot::SceneState>,
    // Minimal harness apps (and any pre-settings boot frame) have no GraphicsSettings
    // resource; the field default means "knockback travels", which is what those
    // harnesses pin, so absence keeps current behaviour rather than panicking.
    settings: Option<Res<crate::graphics_settings::GraphicsSettings>>,
    mut self_kb: ResMut<crate::ffxi_actor_render::SelfKnockback>,
    mut q_render: Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
) {
    let elapsed_frames = time.delta_secs() * ROUTINE_FPS;
    let self_id = state.snapshot.self_char_id;
    let mut self_active = false;
    for mut actor in &mut q_render {
        let Some(shove) = actor.advance_knockback(elapsed_frames) else {
            continue;
        };
        if Some(actor.world_id) == self_id {
            // Retail+ Ignore_knockback_self: the flinch, facing and movement lock
            // still play; only the travel is dropped. Absent settings = field default
            // (knockback travels).
            if settings.as_deref().is_none_or(self_knockback_travels) {
                self_kb.pending += shove;
            }
            self_active |= actor.knockback_active();
        }
    }
    if self_kb.active != self_active {
        self_kb.active = self_active;
    }
}

/// The ActorRotation drive-tasks one entity has running: retail keeps a task per fired stage and ends
/// it with the routine that spawned it (`crate::rotation_drives`).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Component, Default)]
pub struct ActorRotationDrives {
    drives: Vec<ActorRotationDrive>,
}

/// A fired 0xA9/0xAA stage spawns its drive-task, and retail's constructor reads the actor's angle
/// record at that instant (`FFXiMain.dll retail-2026-09` RVA 0x5FA64..0x5FA8B) rather than starting
/// from the authored value: a re-fired stage turns from wherever the last turn left the actor.
#[cfg(not(target_arch = "wasm32"))]
pub fn spawn_actor_rotation_drives(
    mut events: MessageReader<SchedulerStageEvent>,
    state: Res<crate::snapshot::SceneState>,
    // The harnesses that run the scheduler without the prediction pass have no sample to capture for
    // a remote; those drives are skipped, exactly as before this system existed.
    prediction: Option<Res<crate::combat_stance::EntityPrediction>>,
    q_kind: Query<&WorldEntity>,
    mut q_drives: Query<Option<&mut ActorRotationDrives>>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActorRotationDrive>>>,
    mut commands: Commands,
) {
    for ev in events.read() {
        let Some(rotation) = ev.stage.stage.actor_rotation else {
            continue;
        };
        let Ok(world) = q_kind.get(ev.actor) else {
            continue;
        };
        // The capture needs something rendered to capture from: a remote entity no prediction sample
        // has ever seen has no facing for the drive to turn, and retail would have had the actor's
        // own record there.
        let Some(live_heading_rad) = live_actor_heading(&state, prediction.as_deref(), world.id)
        else {
            continue;
        };
        let end_frame = ev.stage.frame + ev.stage.stage.duration_u32();
        let drive = ActorRotationDrive::fired_at(
            ev.identity,
            ev.stage.frame,
            end_frame,
            ev.stage.stage.duration_u16(),
            &rotation,
            [0.0, live_heading_rad, 0.0],
        );
        match q_drives.get_mut(ev.actor) {
            Ok(Some(mut held)) => held.drives.push(drive),
            // Buffered like the scheduler inserts above: two stages firing at one entity without
            // drives yet merge into a single insert instead of overwriting each other.
            Ok(None) => pending_inserts.entry(ev.actor).or_default().push(drive),
            Err(_) => {}
        }
    }
    for (entity, drives) in std::mem::take(&mut *pending_inserts) {
        commands
            .entity(entity)
            .insert(ActorRotationDrives { drives });
    }
}

/// A fired 0x2F HoldRotation stage puts its duration on the actor as a hold on its facing. Retail buys
/// that with an orientation refcount (`FFXiMain.dll retail-2026-09`: handler RVA 0x5C8BA, task
/// constructor at RVA 0x624B0 acquires through vtable slot byte `0x314`, its destructor at RVA 0x6248B
/// releases), and the per-entity update skips the wire orientation copy while the count is non-zero (RVA
/// 0x8FC08). Overlapping holds extend the countdown rather than nest: kuluu keeps one number, and only a
/// routine that fires a second hold before the first expires can tell them apart.
///
/// Remote actors only. The local player's facing is produced by the local-player walker
/// rather than copied from the wire, so there is no copy of theirs to skip.
#[cfg(not(target_arch = "wasm32"))]
pub fn hold_orientations_from_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    mut prediction: Option<ResMut<crate::combat_stance::EntityPrediction>>,
    q_kind: Query<&WorldEntity>,
) {
    let Some(prediction) = prediction.as_mut() else {
        return;
    };
    for ev in events.read() {
        if ev.stage.stage.kind != StageKind::HoldRotation {
            continue;
        }
        let Ok(world) = q_kind.get(ev.actor) else {
            continue;
        };
        let Some(sample) = prediction.by_id.get_mut(&world.id) else {
            continue;
        };
        let hold = ev.stage.stage.duration_u32() as f32;
        sample.orientation_hold_frames = sample.orientation_hold_frames.max(hold);
    }
}

/// A fired 0x62 TurnToward stage measures the angle from its actor to the routine's target and stores it,
/// with this stage's authored rate, as owed travel. Retail applies nothing when either object fails to
/// resolve: handler RVA 0x5AF2C reads the turning actor through RVA 0x10062770 and the object to face
/// through RVA 0x100627D0, and both failures branch away (FFXiMain.dll retail-2026-09). A routine with no
/// target component is that case in kuluu, so the stage passes by. The angle itself is measured by
/// [`crate::rotation_drives::measured_turn`]; each firing re-stores the pair and buys one more companion
/// countdown, exactly as retail overwrites `actor+0x870`/`actor+0x874` while bumping its nesting counter.
#[cfg(not(target_arch = "wasm32"))]
pub fn queue_turns_from_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    state: Res<crate::snapshot::SceneState>,
    prediction: Option<Res<crate::combat_stance::EntityPrediction>>,
    q_kind: Query<&WorldEntity>,
    q_place: Query<&Transform>,
    mut q_turns: Query<Option<&mut PendingTurn>>,
    mut pending_inserts: Local<HashMap<Entity, PendingTurn>>,
    mut commands: Commands,
) {
    for ev in events.read() {
        let Some(step_degrees) = ev.stage.stage.turn_toward_step_degrees else {
            continue;
        };
        let Ok(world) = q_kind.get(ev.actor) else {
            continue;
        };
        let Some(target) = ev.target else {
            continue;
        };
        let (Ok(from), Ok(toward)) = (q_place.get(ev.actor), q_place.get(target)) else {
            continue;
        };
        // The heading retail corrects is the one on screen, so a turn starts from there: the walker's own
        // angle for self, the predicted yaw for anyone else.
        let Some(current_heading_rad) = live_actor_heading(&state, prediction.as_deref(), world.id)
        else {
            continue;
        };
        let plan = PlanTurn {
            step_degrees,
            duration_frames: ev.stage.stage.duration_u32() as f32,
        };
        match q_turns.get_mut(ev.actor) {
            Ok(Some(mut held)) => held.arm(
                from.translation,
                toward.translation,
                current_heading_rad,
                &plan,
            ),
            // Buffered like the drive inserts above, and carried across firings so a second stage in the
            // same frame adds its companion as well as re-measuring.
            Ok(None) => {
                let mut fresh = pending_inserts.remove(&ev.actor).unwrap_or_default();
                fresh.arm(
                    from.translation,
                    toward.translation,
                    current_heading_rad,
                    &plan,
                );
                pending_inserts.insert(ev.actor, fresh);
            }
            Err(_) => {}
        }
    }
    for (entity, turn) in std::mem::take(&mut *pending_inserts) {
        commands.entity(entity).insert(turn);
    }
}

/// Steps every queued turn and hands the heading on. Retail's consumer lives in the actor's own update
/// (`FFXiMain.dll retail-2026-09` RVA 0xC63D0 body; law at RVA 0xC66CA..0xC67DA) behind four gates, in this
/// order: no orientation refcount (RVA 0xC6693), `[actor+0x102] == 0` (RVA 0xC66A1), `[actor+0x7A4] == -1`
/// (RVA 0xC66AF) and the turn-enable counter `[actor+0x86C] != 0` (RVA 0xC66BC). Three are modelled here: a
/// live HoldRotation blocks stepping (its kuluu stand-in is `orientation_hold_frames`), an in-flight
/// knock-back blocks it as [`ActorAirborne`], and the enable counter is the companion list. `[actor+0x7A4]`
/// is authored by stage `0x7A`, which kuluu does not run, so that one stays at its constructor `-1`. Which of
/// this and the walker's facing update runs last each frame is unread in this build, as it is for ActorRotation.
#[cfg(not(target_arch = "wasm32"))]
pub fn step_pending_turns(
    time: Res<Time>,
    state: Res<crate::snapshot::SceneState>,
    mut prediction: Option<ResMut<crate::combat_stance::EntityPrediction>>,
    mut q_turns: Query<(Entity, &WorldEntity, &mut PendingTurn)>,
    q_airborne: Query<(), With<ActorAirborne>>,
    mut self_heading: ResMut<SelfAuthoredHeading>,
    mut commands: Commands,
) {
    let elapsed_retail_frames = time.delta_secs() * RETAIL_FPS;
    let self_id = state.snapshot.self_char_id;
    for (entity, world, mut turn) in &mut q_turns {
        let is_self = Some(world.id) == self_id;
        // Retail jumps clean out of the facing update while an orientation hold runs.
        if !is_self
            && prediction
                .as_ref()
                .and_then(|p| p.by_id.get(&world.id))
                .is_some_and(|sample| sample.orientation_hold_frames > 0.0)
        {
            continue;
        }
        // In the air retail takes no step at all of the queued turn.
        if q_airborne.get(entity).is_ok() {
            continue;
        }
        let Some(current_heading_rad) = live_actor_heading(&state, prediction.as_deref(), world.id)
        else {
            continue;
        };
        if let Some(stepped) = turn.advance(current_heading_rad, elapsed_retail_frames) {
            if is_self {
                // Same hand-off as a rotation drive: the walker takes this as its base facing for the
                // tick, so travel still re-aims the body on a tick where the player travels.
                self_heading.publish(stepped);
            } else if let Some(sample) =
                prediction.as_mut().and_then(|p| p.by_id.get_mut(&world.id))
            {
                sample.target_heading = crate::combat_stance::heading_byte_for_rad(stepped);
                // The integrator writes the orientation accumulator itself, with no ease between it
                // and what is on screen - retail's consumer has one target: that record.
                sample.rendered_heading_rad = stepped;
            }
        }
        if turn.is_spent() || !turn.enabled() {
            // Nothing can travel any more, and only this stage's handler ever re-enables a queue.
            commands.entity(entity).remove::<PendingTurn>();
        }
    }
}

/// Puts the airborne gate on an actor for as long as its knock-back runs. Retail raises the flag in jump
/// start and drops it on the landing test (`FFXiMain.dll retail-2026-09` RVA 0xAAACE / RVA 0xAAD1D, where the
/// clear waits for the vector at `actor+0x130` to collapse below `.rdata 0x32E83C`); kuluu has no jump state
/// from the wire, so the knock-back run that the same stage byte starts is what holds it up, and that run's
/// last frame drops it.
#[cfg(not(target_arch = "wasm32"))]
pub fn sync_actor_airborne(
    tracked: Res<crate::scene::TrackedEntities>,
    q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    mut held: Query<Option<&mut ActorAirborne>>,
    mut commands: Commands,
) {
    for actor in &q_render {
        let Some(&wire) = tracked.by_id.get(&actor.world_id) else {
            continue;
        };
        let Ok(current) = held.get_mut(wire) else {
            continue;
        };
        match (actor.knockback_active(), current) {
            (true, None) => {
                commands.entity(wire).insert(ActorAirborne);
            }
            (false, Some(_)) => {
                commands.entity(wire).remove::<ActorAirborne>();
            }
            _ => {}
        }
    }
}

/// Ticks every live drive and writes what it produced into the entity's facing. Retail's task holds the
/// actor's own orientation record, which is also what its facing is derived from, so driving one has to
/// go through the same field travel uses - not a parallel heading. A mode-0 drive re-writes the record
/// every tick it lives; that is retail's law (its `k` is 1 while the task runs), and which of this task
/// and the walker's facing update lands last per frame is unread in this build.
#[cfg(not(target_arch = "wasm32"))]
pub fn tick_actor_rotation_drives(
    time: Res<Time>,
    state: Res<crate::snapshot::SceneState>,
    mut prediction: Option<ResMut<crate::combat_stance::EntityPrediction>>,
    q_scheds: Query<&ActiveSchedulers>,
    mut q_drives: Query<(Entity, &WorldEntity, &mut ActorRotationDrives)>,
    mut self_heading: ResMut<SelfAuthoredHeading>,
    mut commands: Commands,
) {
    let elapsed_frames = time.delta_secs() * ROUTINE_FPS;
    let self_id = state.snapshot.self_char_id;
    for (entity, world, mut held) in &mut q_drives {
        let open = q_scheds
            .get(entity)
            .map(|scheds| scheds.actor_rotation_intervals_now())
            .unwrap_or_default();
        held.drives.retain(|drive| open.contains(&drive.stage()));
        if held.drives.is_empty() {
            commands.entity(entity).remove::<ActorRotationDrives>();
            continue;
        }
        let mut heading_rad = None;
        for drive in &mut held.drives {
            heading_rad = Some(heading_of(drive.advance(elapsed_frames)));
        }
        let Some(heading_rad) = heading_rad else {
            continue;
        };
        if Some(world.id) == self_id {
            // The local player has no orientation record to write: the walker owns that facing, so this
            // hands the drive's angle over for the tick and lets travel re-aims win afterwards.
            self_heading.publish(heading_rad);
        } else if let Some(sample) = prediction
            .as_mut()
            .and_then(|pred| pred.by_id.get_mut(&world.id))
        {
            sample.target_heading = crate::combat_stance::heading_byte_for_rad(heading_rad);
            // Retail's mode-0 write is on the spot, so the rendered yaw joins it without easing; a
            // counting-down drive writes its in-progress angle here too.
            sample.rendered_heading_rad = heading_rad;
        }
    }
}

/// The heading an actor's drive-task captures when its stage fires: what is currently on screen —
/// the predicted yaw for a remote entity, the walker's own heading for self.
#[cfg(not(target_arch = "wasm32"))]
fn live_actor_heading(
    state: &crate::snapshot::SceneState,
    prediction: Option<&crate::combat_stance::EntityPrediction>,
    id: u32,
) -> Option<f32> {
    if state.snapshot.self_char_id == Some(id) {
        return Some(crate::combat_stance::heading_to_rad(
            state.snapshot.self_pos.heading,
        ));
    }
    prediction?
        .by_id
        .get(&id)
        .map(|sample| sample.rendered_heading_rad)
}

pub fn action_dat_file_id(
    action_id: u32,
    animation: Option<u16>,
    action_kind: u8,
    race: Option<u8>,
    main_dll: Option<&ffxi_dat::main_dll::MainDll>,
) -> Option<u32> {
    // research/xim EffectDisplayer.displaySkill: the completion effect routine for a
    // skill lives in the file-table DAT keyed by the skill's animation index, which s2c 0x028
    // carries per result. Only the "finish" action categories carry that completed skill —
    // start categories drive the caster's cast-loop motion instead (see
    // ffxi_actor_render::action_routine). vendor/server enums/action/category.h:
    // 3 = weaponskill finish, 4 = magic finish, 5 = item finish, 6 = job-ability finish.
    use ffxi_proto::melee::{
        CATEGORY_ABILITY_FINISH, CATEGORY_DANCE_FINISH, CATEGORY_ITEM_FINISH,
        CATEGORY_MAGIC_FINISH, CATEGORY_MOB_SKILL_FINISH, CATEGORY_PET_SKILL_FINISH,
        CATEGORY_SKILL_FINISH,
    };
    match action_kind {
        // `race` is the skeleton actor's race byte (see `skeleton_race_byte`); `None` is an
        // actor without a skeleton. A race past the per-race table loads no effect DAT.
        CATEGORY_SKILL_FINISH => match race {
            Some(race) if race < WEAPON_SKILL_RACE_ROWS => {
                weapon_skill_file_id(animation?, race, main_dll?)
            }
            Some(_) => None,
            None => Some(non_race_weapon_skill_file_id(animation?)),
        },
        // A category 14 finish keys its own per-race table by the result animation. The
        // reference loads file 58829 for an Elvaan male with animation 20; that DAT's `main`
        // plays the caster's e20? then e22? clips once each
        // (docs/motion-trace-paired-observations-20261204-w33.json). No actor without a
        // skeleton has been observed with this category, so it loads nothing.
        CATEGORY_DANCE_FINISH => match race {
            Some(race) if race < WEAPON_SKILL_RACE_ROWS => {
                let base = main_dll?.base_dance_skill_index(race)?;
                Some(u32::from(base) + u32::from(animation?))
            }
            _ => None,
        },
        CATEGORY_ITEM_FINISH => item_file_id(animation?),
        CATEGORY_MAGIC_FINISH => ffxi_vocab::action_anim::spell_file_id(action_id, animation),
        CATEGORY_ABILITY_FINISH => ffxi_vocab::action_anim::ability_file_id(action_id, animation),
        // Mob skills (category 11) and pet skills (category 13) key the effect DAT by the
        // result's animation index on separate bases; that DAT's `main` plays the caster's own
        // sp?? clip.
        CATEGORY_MOB_SKILL_FINISH => Some(ffxi_vocab::action_anim::mob_skill_file_id(animation?)),
        CATEGORY_PET_SKILL_FINISH => Some(ffxi_vocab::action_anim::pet_skill_file_id(animation?)),
        // RangedFinish (2) carries no effect DAT: research/xim EffectDisplayer.kt
        // displaySkill returns early for the ranged attack ("Displayed as an
        // auto-attack"); the shot is the actor's own `ls??` routine, which "shlg"
        // names from the ranged model (crate::ranged_motion).
        _ => None,
    }
}

// An item finish keys its effect DAT by the received result animation, never by the item id:
// selectors below 100 sit on one file-table base and the rest on a second one
// (docs/item-use-motion-observations.json). That DAT's `main` links the caster's own finish
// routine, so the drink or eat completion plays through the same flatten as a spell.
fn item_file_id(animation: u16) -> Option<u32> {
    const LOW_BANK: u32 = 0x1330;
    const HIGH_BANK: u32 = 0xDCA5;
    let animation = u32::from(animation);
    Some(
        if animation >= 100 {
            HIGH_BANK
        } else {
            LOW_BANK
        } + animation,
    )
}

/// Rows of the FFXiMain.dll per-race weapon-skill table: row 0 plus HumeM=1..Galka=8. The pinned
/// reference loads no weapon-skill effect DAT for a skeleton actor whose race byte is 9 or more.
const WEAPON_SKILL_RACE_ROWS: u8 = 9;

/// The race byte a skeleton actor keys the weapon-skill table with, or `None` for an actor the
/// reference does not build as a skeleton actor.
///
/// The pinned reference reads the byte after the look's face byte. An equipped look carries the
/// race there. A model look stores its model id in the same two bytes (little-endian), so the
/// race byte is the model id's high byte. A Huge Wasp (model 272 = 0x0110) therefore keys row 1
/// and plays the Hume dagger Wasp Sting effect for its category-3 Wasp Sting.
/// Kuluu treats only equipped and plain model looks as skeleton actors; doors, transports and
/// the appearance variants take the shared non-skeleton base.
#[cfg(not(target_arch = "wasm32"))]
fn skeleton_race_byte(look: &kuluu_snapshot::EntityLook) -> Option<u8> {
    match look {
        kuluu_snapshot::EntityLook::Equipped { race, .. } => Some(*race),
        kuluu_snapshot::EntityLook::Standard { modelid } => Some(modelid.to_le_bytes()[1]),
        _ => None,
    }
}

// A weapon-skill finish from an actor without a skeleton keys one shared file-table base by the
// result animation, unbanded. In the pinned reference only skeleton actors take the per-race
// table; every other actor falls through to this base.
fn non_race_weapon_skill_file_id(animation: u16) -> u32 {
    const NON_RACE_WEAPON_SKILL_BASE: u32 = 0xD48;
    NON_RACE_WEAPON_SKILL_BASE + u32::from(animation)
}

// research/xim AbilityTable.kt getAnimationId — WS file id = race base (FFXiMain.dll) + per-skill index.
// `race` is the FFXI look race byte (HumeM=1..Galka=8), which is XIM's RaceGenderConfig.index.
// Animations from 0x100 up key a second per-race table at the animation minus 0x100. The
// reference loads file 61562 for an Elvaan male category 3 finish with animation 271, not the
// low-table file 35034 (docs/motion-loop-live-check-implement-e595-w4-20261219.json). That
// DAT's `main` plays the caster's ma0? clips with loop limit 2
// (docs/motion-trace-paired-observations-20261204-w33.json).
fn weapon_skill_file_id(
    animation: u16,
    race: u8,
    main_dll: &ffxi_dat::main_dll::MainDll,
) -> Option<u32> {
    const HIGH_TABLE_FIRST_ANIMATION: u16 = 0x100;
    if let Some(high) = animation.checked_sub(HIGH_TABLE_FIRST_ANIMATION) {
        let base = main_dll.base_high_weapon_skill_index(race)?;
        return Some(u32::from(base) + u32::from(high));
    }
    let base = main_dll.base_weapon_skill_index(race)?;
    Some(u32::from(base) + u32::from(animation))
}

// FFXiMain.dll is ~2.8 MB read whole and then scanned for several table markers
// (ffxi-dat/src/main_dll.rs::load), which is why it loads off-thread once per DAT root instead
// of on the first weaponskill or emote to reach the render thread.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource, Default)]
pub struct ActionMainDll(pub Option<Arc<ffxi_dat::main_dll::MainDll>>);

#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource)]
pub(crate) struct ActionMainDllTask(bevy::tasks::Task<Option<Arc<ffxi_dat::main_dll::MainDll>>>);

#[cfg(not(target_arch = "wasm32"))]
type MainDllCache =
    std::sync::Mutex<HashMap<std::path::PathBuf, Option<Arc<ffxi_dat::main_dll::MainDll>>>>;

#[cfg(not(target_arch = "wasm32"))]
static MAIN_DLLS: std::sync::OnceLock<MainDllCache> = std::sync::OnceLock::new();

/// The parsed FFXiMain.dll of one install root, shared by every consumer (action
/// dispatch, the actor loader, the look resolver, the minimap calibration). One
/// load per root; a root whose dll is unreadable is remembered as `None` so a
/// broken install is not re-read per actor. A different root is a different
/// entry, which is how a launcher install switch reaches every holder.
#[cfg(not(target_arch = "wasm32"))]
pub fn main_dll_for_root(root: &std::path::Path) -> Option<Arc<ffxi_dat::main_dll::MainDll>> {
    let cache = MAIN_DLLS.get_or_init(Default::default);
    let mut guard = cache.lock().ok()?;
    if let Some(entry) = guard.get(root) {
        return entry.clone();
    }
    let loaded = ffxi_dat::main_dll::MainDll::load(root)
        .inspect_err(|e| warn!("FFXiMain.dll unreadable under {}: {e}", root.display()))
        .ok()
        .map(Arc::new);
    guard.insert(root.to_path_buf(), loaded.clone());
    loaded
}

/// Drop the cached parse of `root` and read it again: a launcher setup or patch
/// rewrites FFXiMain.dll in place under the same path.
#[cfg(not(target_arch = "wasm32"))]
pub fn reload_main_dll_for_root(
    root: &std::path::Path,
) -> Option<Arc<ffxi_dat::main_dll::MainDll>> {
    if let Some(mut guard) = MAIN_DLLS.get().and_then(|cache| cache.lock().ok()) {
        guard.remove(root);
    }
    main_dll_for_root(root)
}

/// The install [`ffxi_dat::install::resolve`] names, without opening it:
/// callers that only need the dll must not pay the VTABLE/FTABLE parse a
/// `DatRoot` costs.
#[cfg(not(target_arch = "wasm32"))]
pub fn install_root_from_env() -> Option<std::path::PathBuf> {
    ffxi_dat::install::resolve().ok().map(|r| r.path)
}

/// [`main_dll_for_root`] for [`install_root_from_env`]; the entry point for
/// code paths that open their `DatRoot` from the environment.
#[cfg(not(target_arch = "wasm32"))]
pub fn main_dll_from_env() -> Option<Arc<ffxi_dat::main_dll::MainDll>> {
    main_dll_for_root(&install_root_from_env()?)
}

// Both halves of a DAT-root change: the parsed-DAT cache re-keys onto the new install and the
// dll is re-read from it (its per-root cache entry is evicted first, since a launcher setup or
// patch rewrites FFXiMain.dll in place under the same path). The dll is what turns an action
// into a *file id* -- serving the previous install's base tables while resolving them through
// the new root mixes the two installs -- so until the new one lands the dispatchers take their
// existing no-dll paths.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn adopt_action_dat_root(
    root: Res<ActionDatRoot>,
    mut cache: ResMut<ActionDatCache>,
    mut commands: Commands,
) {
    cache.adopt_root(root.0.clone());
    let root = root.0.clone();
    let task = bevy::tasks::AsyncComputeTaskPool::get()
        .spawn(async move { root.and_then(|root| reload_main_dll_for_root(root.root())) });
    commands.remove_resource::<ActionMainDll>();
    commands.insert_resource(ActionMainDllTask(task));
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn poll_action_main_dll(
    task: Option<ResMut<ActionMainDllTask>>,
    root: Res<ActionDatRoot>,
    mut commands: Commands,
) {
    use bevy::tasks::futures_lite::future;
    let Some(mut task) = task else { return };
    let Some(dll) = future::block_on(future::poll_once(&mut task.0)) else {
        return;
    };
    if let Some(gap) = root
        .0
        .as_deref()
        .and_then(|root| offhand_rule_gap(root.profile(), dll.is_some()))
    {
        warn!(target: "combat", "left-swing dam0 reaction (damh/damg) is picked at random: {gap}");
    }
    commands.remove_resource::<ActionMainDllTask>();
    commands.insert_resource(ActionMainDll(dll));
}

// The install-level reasons resolved_offhand_context cannot classify a left swing
// (.agents/skills/retail-observe/references/2026-10-04-dam0-offhand-context.md Offhand appearance
// classification is build-scoped). A non-Equipped look is the ordinary mob/NPC path, not a gap.
#[cfg(not(target_arch = "wasm32"))]
fn offhand_rule_gap(
    profile: &ffxi_dat::client_profile::ClientProfile,
    dll_loaded: bool,
) -> Option<String> {
    let Some(client) = profile.known else {
        return Some(format!(
            "unrecognised client (FFXiMain.dll SHA-256 {})",
            profile.ffximain_sha256.as_deref().unwrap_or("unavailable")
        ));
    };
    if client.offhand_model_rule.is_none() {
        return Some(format!(
            "{} has no measured offhand model rule",
            client.name
        ));
    }
    (!dll_loaded).then(|| format!("{}: FFXiMain.dll did not load", client.name))
}

#[cfg(not(target_arch = "wasm32"))]
fn look_race(look: &kuluu_snapshot::EntityLook) -> Option<u8> {
    match look {
        kuluu_snapshot::EntityLook::Equipped { race, .. } => Some(*race),
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_action_started(
    events: Res<crate::snapshot::EventLog>,
    tracked: Res<crate::scene::TrackedEntities>,
    q_look: Query<&crate::components::LookComp>,
    q_children: Query<&Children>,
    q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    global: Option<Res<GlobalEffectDir>>,
    dll: Option<Res<ActionMainDll>>,
    mut cache: ResMut<ActionDatCache>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    for ev in events.recent.iter().rev().take(new_count).rev() {
        match ev {
            kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
            | kuluu_snapshot::ViewerEvent::Disconnected { .. } => {
                cache.pending.retain(|(_, dispatch)| {
                    !matches!(
                        dispatch,
                        PendingActionDispatch::Action {
                            executor: CompletionExecutor::ItemTasks,
                            ..
                        }
                    )
                });
                continue;
            }
            kuluu_snapshot::ViewerEvent::EntityRemoved { id } => {
                cache.cancel_pending_item_actor(*id);
                continue;
            }
            _ => {}
        }
        let kuluu_snapshot::ViewerEvent::ActionStarted {
            actor_id,
            action_id,
            action_kind,
            target_id,
            animation,
            ..
        } = *ev
        else {
            continue;
        };
        let Some(&actor_entity) = tracked.by_id.get(&actor_id) else {
            continue;
        };
        let target_entity = target_id.and_then(|id| tracked.by_id.get(&id).copied());
        let race = q_look
            .get(actor_entity)
            .ok()
            .and_then(|l| skeleton_race_byte(&l.0));
        let executor = CompletionExecutor::for_category(action_kind);
        let Some(file_id) = action_dat_file_id(
            action_id,
            animation,
            action_kind,
            race,
            dll.as_ref().and_then(|d| d.0.as_deref()),
        ) else {
            continue;
        };
        tracing::debug!(
            target: "kuluu_render::scheduler_runtime",
            file_id,
            action_kind,
            ?animation,
            "action effect DAT"
        );

        match cache.lru.get_and_promote(file_id) {
            Some(parsed) => {
                let actor_routines = actor_render_routines(actor_entity, &q_children, &q_render);
                apply_action_dispatch(
                    &parsed,
                    actor_routines,
                    global.as_deref(),
                    actor_entity,
                    target_entity,
                    executor,
                    &mut commands,
                );
            }
            None => cache.defer(
                file_id,
                PendingActionDispatch::Action {
                    actor_id,
                    actor_entity,
                    target_id,
                    executor,
                },
            ),
        }
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_scheds, &mut commands);
}

#[cfg(not(target_arch = "wasm32"))]
fn actor_render_routines<'a>(
    entity: Entity,
    q_children: &'a Query<&Children>,
    q_render: &'a Query<&crate::ffxi_actor_render::FfxiRenderActor>,
) -> Option<&'a HashMap<ffxi_dat::datid::DatId, Scheduler>> {
    q_children
        .get(entity)
        .ok()?
        .iter()
        .find_map(|child| q_render.get(child).ok())
        .map(|actor| actor.routines())
}

/// The server id a cutscene cue's actor operand names: the local player resolves
/// against the entity table's self id (None until it is known), everything else
/// is already a literal.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn cutscene_actor_server_id(
    self_id: Option<u32>,
    actor: kuluu_snapshot::CutsceneActor,
) -> Option<u32> {
    match actor {
        kuluu_snapshot::CutsceneActor::LocalPlayer => self_id,
        kuluu_snapshot::CutsceneActor::Entity { server_id } => Some(server_id),
    }
}

/// The CIB waist byte of the actor's render component (0 when the actor has no
/// render child or no CIB): which of a Tpc package's two tag-2 containers (the
/// LOADEXTSCHEDULER cue, ffxi-event/src/cue.rs) the renderer loads.
#[cfg(not(target_arch = "wasm32"))]
fn actor_waist_byte(
    entity: Entity,
    q_children: &Query<&Children>,
    q_render: &Query<&crate::ffxi_actor_render::FfxiRenderActor>,
) -> u8 {
    q_children
        .get(entity)
        .ok()
        .and_then(|children| children.iter().find_map(|child| q_render.get(child).ok()))
        .map(|actor| actor.body_armour_waist())
        .unwrap_or(0)
}

/// Whether a LOADEXTSCHEDULER cue plays a routine the actor owns under its key
/// before the routine in its motion source.
///
/// A 0x5B event motion file wins: the reference ran DAT 32512 `pop0` (clip pp00)
/// on Carbuncle in zone 102 cs 205, not Carbuncle's own `pop0`
/// (docs/event-entrance-cs205-carbuncle-implement-6f5f-w16-20261214.json). The
/// deferred lookup still falls back to the actor's routines when the file lacks the key.
///
/// A 0x66 package, or a cue with no source, tries the actor's routine first. This
/// rests on an unverified lead (research/cexi-docs/cutscene_authoring.md, Dialogue +
/// gestures): bank motion binds by joint index, which distorts fixed-model rigs.
/// No reference observation covers that case yet.
#[cfg(not(target_arch = "wasm32"))]
fn ext_scheduler_tries_owned_first(motion: Option<ExtSchedulerMotion>) -> bool {
    !matches!(motion, Some(ExtSchedulerMotion::Event(_)))
}

// Cutscene motion cues (research/XiEvents/OpCodes/0x002C.md, 0x0045.md, 0x005B.md):
// the event script's actor choreography. 0x2C names a routine in the actor's own model DAT,
// so it plays straight off the render component; 0x45 (non-fade) and 0x5B/0x66 name a
// routine out of an event motion resource file, which loads through the action cache like
// an emote. The session parks the VM's WAIT* on a pending hold this system's finish
// report releases (the DAT-authored length is the hold's deadline), so every path that
// cannot start a motion reports done; fades stay in cutscene.rs.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_cutscene_motion(
    events: Res<crate::snapshot::EventLog>,
    tracked: Res<crate::scene::TrackedEntities>,
    table: Res<crate::entity_table::EntityTable>,
    q_children: Query<&Children>,
    q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    mut cache: ResMut<ActionDatCache>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    let self_id = table.self_id();
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::Cutscene { cue } = *ev else {
            continue;
        };
        let resolve = |a: kuluu_snapshot::CutsceneActor| -> Option<u32> {
            cutscene_actor_server_id(self_id, a)
        };
        match cue {
            // The SCHEDULOR cue (ffxi-event/src/cue.rs): the routine is in the actor's own
            // model DAT. Every path that cannot start it reports done immediately: the
            // session's pending hold must not wait for a finish that does not come.
            CutsceneCue::ActorMotion {
                actor,
                partner,
                key,
            } => {
                let (Some(actor_id), Some(partner_id)) = (resolve(actor), resolve(partner)) else {
                    motion_done.write(CutsceneMotionDone { actor, key });
                    continue;
                };
                let Some(&actor_entity) = tracked.by_id.get(&actor_id) else {
                    motion_done.write(CutsceneMotionDone { actor, key });
                    continue;
                };
                let Some(routines) = actor_render_routines(actor_entity, &q_children, &q_render)
                else {
                    motion_done.write(CutsceneMotionDone { actor, key });
                    continue;
                };
                let lookup = RoutineLookup::new().with_actor(routines);
                let Some(mut active) = ActiveScheduler::from_routine(&lookup, &key) else {
                    tracing::debug!(
                        target: "kuluu_render::scheduler_runtime",
                        key = %fourcc(key),
                        "cutscene actor motion has no routine on the actor"
                    );
                    motion_done.write(CutsceneMotionDone { actor, key });
                    continue;
                };
                active.cutscene_motion_actor = Some(actor);
                let target_entity = tracked.by_id.get(&partner_id).copied();
                if queue_active_scheduler(
                    actor_entity,
                    active.with_target(target_entity),
                    &mut q_scheds,
                    &mut pending_inserts,
                ) {
                    commands
                        .entity(actor_entity)
                        .insert_if_new(ActionTarget(target_entity));
                }
            }
            // The LOADEVENTSCHEDULER2 cue with a non-fade DAT (ffxi-event/src/cue.rs): a
            // named routine out of a file, on an actor, with a partner. Same dispatch shape
            // the emote path uses; the duration operand scales any CameraRoute stage it carries.
            CutsceneCue::Scheduler {
                dat_id,
                actor,
                partner,
                tag,
                duration,
            } if dat_id != ffxi_event::SCHEDULER_FADE_DAT_ID => {
                let (Some(actor_id), Some(target_id)) = (resolve(actor), resolve(partner)) else {
                    continue;
                };
                cache.defer(
                    dat_id,
                    PendingActionDispatch::Routine {
                        actor_id,
                        target_id,
                        routine: tag,
                        duration,
                        cutscene_actor: Some(actor),
                        fit_motion: false,
                    },
                );
            }
            // 0x5B event motion file and 0x66 package: see ext_scheduler_tries_owned_first for
            // which source wins when the actor owns a routine under the same key.
            CutsceneCue::ExtScheduler {
                motion,
                actor,
                partner,
                key,
            } => {
                let (Some(actor_id), Some(target_id)) = (resolve(actor), resolve(partner)) else {
                    tracing::debug!(
                        target: "kuluu_render::scheduler_runtime",
                        key = %fourcc(key),
                        ?actor,
                        ?partner,
                        "ext scheduler cue: actor or partner does not resolve"
                    );
                    continue;
                };
                let Some(&actor_entity) = tracked.by_id.get(&actor_id) else {
                    tracing::debug!(
                        target: "kuluu_render::scheduler_runtime",
                        key = %fourcc(key),
                        actor_id,
                        "ext scheduler cue: actor has no tracked entity"
                    );
                    continue;
                };
                let owned = ext_scheduler_tries_owned_first(motion)
                    .then(|| actor_render_routines(actor_entity, &q_children, &q_render))
                    .flatten()
                    .and_then(|routines| {
                        ActiveScheduler::from_routine(
                            &RoutineLookup::new().with_actor(routines),
                            &key,
                        )
                    });
                match (owned, motion) {
                    (Some(mut active), _) => {
                        tracing::debug!(
                            target: "kuluu_render::scheduler_runtime",
                            key = %fourcc(key),
                            actor_id,
                            "ext scheduler cue: actor owns the routine"
                        );
                        let target_entity = tracked.by_id.get(&target_id).copied();
                        active.cutscene_motion_actor = Some(actor);
                        if queue_active_scheduler(
                            actor_entity,
                            active.with_target(target_entity),
                            &mut q_scheds,
                            &mut pending_inserts,
                        ) {
                            commands
                                .entity(actor_entity)
                                .insert_if_new(ActionTarget(target_entity));
                        }
                    }
                    (None, None) => {
                        tracing::debug!(
                            target: "kuluu_render::scheduler_runtime",
                            key = %fourcc(key),
                            "0x66 out-of-range package: no container and no owned routine; nothing to play"
                        );
                    }
                    (None, Some(ExtSchedulerMotion::Event(file_id))) => {
                        tracing::debug!(
                            target: "kuluu_render::scheduler_runtime",
                            file_id,
                            key = %fourcc(key),
                            "cutscene motion from event motion resource"
                        );
                        cache.defer(
                            file_id,
                            PendingActionDispatch::Routine {
                                actor_id,
                                target_id,
                                routine: key,
                                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                                cutscene_actor: Some(actor),
                                fit_motion: false,
                            },
                        );
                    }
                    (None, Some(ExtSchedulerMotion::Tpc { a, b_set, b_clear })) => {
                        let b = ffxi_event::tpc_b_for_waist(
                            b_set,
                            b_clear,
                            actor_waist_byte(actor_entity, &q_children, &q_render),
                        );
                        tracing::debug!(
                            target: "kuluu_render::scheduler_runtime",
                            a,
                            b,
                            key = %fourcc(key),
                            "cutscene motion from Tpc package"
                        );
                        cache.defer(
                            a,
                            PendingActionDispatch::TpcRoutine {
                                actor_id,
                                target_id,
                                b,
                                routine: key,
                                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                                cutscene_actor: Some(actor),
                            },
                        );
                    }
                }
            }
            // The MAPSCHEDULOR cue (ffxi-event/src/cue.rs): the zone-level routine out of the
            // current zone's own model DAT (the cue carries the zone id); on a miss, the
            // entrance/instance partner zone's model DAT, then the non-model scene carriers.
            // Defer the file the key resolved in; its camera stages drive the operator
            // camera like any other routine's.
            CutsceneCue::ZoneScheduler {
                key,
                actor,
                partner,
                zone_id,
            } => {
                let (Some(actor_id), Some(target_id)) = (resolve(actor), resolve(partner)) else {
                    continue;
                };
                let Some(file_id) = cache
                    .root
                    .as_ref()
                    .and_then(|root| ffxi_dat::scheduler::zone_scene_file_id(root, zone_id, key))
                else {
                    // No install, or the key is in no candidate file: report done so the
                    // session's pending hold releases (kuluu-session/src/state.rs
                    // AgentCommand::CutsceneMotionDone) instead of sitting out its deadline.
                    motion_done.write(CutsceneMotionDone { actor, key });
                    continue;
                };
                cache.defer(
                    file_id,
                    PendingActionDispatch::Routine {
                        actor_id,
                        target_id,
                        routine: key,
                        duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                        cutscene_actor: Some(actor),
                        fit_motion: false,
                    },
                );
            }
            _ => {}
        }
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_scheds, &mut commands);
}

/// The 0x6C TRANSPAR value that draws an actor opaque.
const TRANSPAR_OPAQUE: f32 = 128.0;

/// Tracks actors changed by the event VM. At event end, the session snapshot
/// supplies each actor's retained event pose or its server pose.
#[derive(Resource, Debug, Default)]
pub struct CutsceneActorState {
    touched: std::collections::HashSet<u32>,
    /// Server ids hidden by a running cutscene's EVENT_HIDE cue; cleared at CutsceneEnded.
    hidden: std::collections::HashSet<u32>,
    /// Server ids whose model a running cutscene holds undrawn (the 0x59 case 5
    /// cue, ffxi-event/src/cue.rs ActorModelHidden); cleared at CutsceneEnded.
    model_held: std::collections::HashSet<u32>,
    /// Server ids a running cutscene faded with 0x6C TRANSPAR (the
    /// crate::ffxi_actor_render::CutsceneTranspar and CutsceneOpacity
    /// components); cleared at CutsceneEnded.
    faded: std::collections::HashSet<u32>,
    /// Event flag bits the running cutscene set, by server id. The session's
    /// `event_actor_flags` is the readout owner, but its snapshot reaches the
    /// renderer on a separate channel from the cues. This copy applies the
    /// ActorFlag cues in stream order, so a placement reads the floor-snap hold
    /// as of its own opcode. Cleared at CutsceneEnded.
    event_flags: HashMap<u32, kuluu_snapshot::EventActorFlags>,
    /// Server ids whose current event walk is an 0x5A spatial move. That handler
    /// runs no ground query, so its steps keep their height. Cleared at CutsceneEnded.
    spatial_walk: HashSet<u32>,
}

/// A model root hidden by a running cutscene's ActorHide cue (ffxi-event/src/cue.rs).
/// Distance-culling and the entity sync respect it the way they already respect
/// server-invisible entities, so an in-range hide is not re-shown on the next cull
/// pass; release_cutscene_actors removes it at CutsceneEnded.
#[derive(Component, Debug, Default)]
pub struct CutsceneHidden;

impl CutsceneActorState {
    pub fn is_touched(&self, id: u32) -> bool {
        self.touched.contains(&id)
    }

    pub fn touch(&mut self, id: u32) {
        self.touched.insert(id);
    }

    pub fn hide(&mut self, id: u32) {
        self.hidden.insert(id);
    }

    pub fn unhide(&mut self, id: u32) {
        self.hidden.remove(&id);
    }

    pub fn hold_model(&mut self, id: u32, held: bool) {
        if held {
            self.model_held.insert(id);
        } else {
            self.model_held.remove(&id);
        }
    }

    /// Whether the event hide flag or the model hold keeps `id` undrawn.
    pub fn keeps_hidden(&self, id: u32) -> bool {
        self.hidden.contains(&id) || self.model_held.contains(&id)
    }

    pub fn fade(&mut self, id: u32) {
        self.faded.insert(id);
    }

    pub fn unfade(&mut self, id: u32) {
        self.faded.remove(&id);
    }

    pub fn is_empty(&self) -> bool {
        self.touched.is_empty()
            && self.hidden.is_empty()
            && self.model_held.is_empty()
            && self.faded.is_empty()
            && self.event_flags.is_empty()
            && self.spatial_walk.is_empty()
    }

    /// Apply one ActorFlag cue to the cutscene's flag copy for `id`.
    pub fn assign_event_flag(&mut self, id: u32, flag: kuluu_snapshot::EventActorFlag, set: bool) {
        self.event_flags
            .entry(id)
            .or_insert_with(|| kuluu_snapshot::EventActorFlags {
                id,
                ..Default::default()
            })
            .assign(flag, set);
    }

    /// The flag bits the running cutscene's ActorFlag cues left on `id`, if any.
    pub fn event_flags_of(&self, id: u32) -> Option<kuluu_snapshot::EventActorFlags> {
        self.event_flags.get(&id).copied()
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Hides `entity` while the event hide flag or the model hold applies, and otherwise
/// leaves Visibility to culling and the entity sync (scene.rs apply_invis_flag_system).
/// The next frame then draws it when in range and not server-invisible, so an
/// out-of-range or buried actor is not force-shown.
///
/// The reference keeps the two flags apart. The second Mog House Moogle is shown by
/// the hide flag but held by the model hold through the black raindrop shot, and
/// the reference draws only its ripple there
/// (docs/event-mog-house-first-talk-observations.json).
fn apply_cutscene_hidden(
    commands: &mut Commands,
    q_vis: &mut Query<&mut Visibility, With<WorldEntity>>,
    state: &CutsceneActorState,
    entity: Entity,
    id: u32,
) {
    if state.keeps_hidden(id) {
        commands.entity(entity).insert(CutsceneHidden);
        if let Ok(mut v) = q_vis.get_mut(entity) {
            *v = Visibility::Hidden;
        }
        tracing::debug!(target: "kuluu_render::scheduler_runtime", id, "cutscene actor hide");
    } else {
        commands.entity(entity).remove::<CutsceneHidden>();
        tracing::debug!(target: "kuluu_render::scheduler_runtime", id, "cutscene actor show");
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Event-coordinate position to Bevy world units: event y is height and x/z are the ground
/// plane (research/XiEvents/OpCodes/0x001F.md MOVE integrates [0]/[2] and snaps [1]), so the
/// vertical lands on Bevy's up axis, negated like every other placed asset.
pub(crate) fn event_to_world(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3::new(
        x as f32 / EVENT_COORD_UNITS,
        -(y as f32 / EVENT_COORD_UNITS),
        -(z as f32 / EVENT_COORD_UNITS),
    )
}

#[cfg(not(target_arch = "wasm32"))]
/// Event-coordinate heading (4096 steps per full circle) to a Bevy yaw: the inverse of
/// scene.rs's wire-heading convention (heading_to_quat over the 1/256-step wire byte).
pub(crate) fn event_heading_to_quat(heading: i32) -> Quat {
    Quat::from_rotation_y(-std::f32::consts::TAU * heading as f32 / EVENT_HEADING_UNITS)
}

/// The rotation that points an actor's +X forward along the Bevy-space
/// horizontal offset `(dx, dz)` to its target. Same basis as
/// `crate::coords::heading_to_quat` and `event_heading_to_quat`: a rotation of
/// `-theta` about Y sends +X to `(cos theta, 0, sin theta)`
/// (combat_stance::heading_forward), so the yaw is the negated atan2.
pub(crate) fn look_at_rotation(dx: f32, dz: f32) -> Quat {
    Quat::from_rotation_y(-dz.atan2(dx))
}

/// Where an event placement leaves a non-player actor. Placement and walk-step opcodes
/// (0x1F, 0x31, 0x36, 0x37, 0xBA) snap the height to the floor a remote-actor ground query
/// finds at the new position, starting from the placed height. The 0x33 floor-snap hold
/// keeps the placed height, and so does a query that finds no floor. The reference hold
/// has two more terms whose source is unknown; Kuluu does not model them, so an actor
/// that only they hold snaps here.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn event_placed_translation(
    collision: Option<&crate::dat_mzb::MzbCollisionGeometry>,
    window: crate::dat_mzb::RemoteGroundWindow,
    flags: kuluu_snapshot::EventActorFlags,
    placed: Vec3,
) -> Vec3 {
    let floor = collision
        .filter(|_| !flags.floor_snap_hold)
        .and_then(|geometry| geometry.ground_remote(placed.xz(), placed.y, window));
    Vec3::new(placed.x, flags.placed_height(placed.y, floor), placed.z)
}

/// Where a running event draws the local player (0xBA), for look-at cues that target it.
///
/// The player's Transform still holds the server walker's position when the actor cues apply.
/// Zone 53 event 300 places the player about a yalm from its server pose, and aiming at that
/// pose left Halshaob about 45 degrees short of facing it
/// (docs/event-head-look-0x79-2-survey-8d0c-w122-20261209.json).
/// [`crate::cutscene_self_placement`] holds a placement from an earlier frame. A place cue in
/// this frame reaches it only after [`apply_cutscene_actor_cues`], so this keeps its own copy.
#[cfg(not(target_arch = "wasm32"))]
struct SelfLookTarget(Option<Vec3>);

#[cfg(not(target_arch = "wasm32"))]
impl SelfLookTarget {
    fn new(
        placement: Option<&crate::cutscene_self_placement::CutsceneSelfPlacement>,
        snapshot: Option<&kuluu_snapshot::SceneSnapshot>,
    ) -> Self {
        Self(
            placement
                .zip(snapshot)
                .and_then(|(p, s)| p.held_for_pose(&s.self_pos))
                .map(|(translation, _)| translation),
        )
    }

    /// Follows one event-log entry and returns its cue, if it carries one. The placement ends
    /// where [`crate::cutscene_self_placement`] drops it.
    fn observe(
        &mut self,
        ev: &kuluu_snapshot::ViewerEvent,
        self_id: Option<u32>,
    ) -> Option<CutsceneCue> {
        use kuluu_snapshot::ViewerEvent;
        match *ev {
            ViewerEvent::Cutscene { cue } => {
                match cue {
                    CutsceneCue::SceneMapRestore => self.0 = None,
                    CutsceneCue::ActorPlace { actor, x, y, z, .. }
                        if crate::cutscene_self_placement::names_local_player(actor, self_id) =>
                    {
                        self.0 = Some(event_to_world(x, y, z));
                    }
                    _ => {}
                }
                Some(cue)
            }
            ViewerEvent::CutsceneEnded
            | ViewerEvent::ZoneChanged { .. }
            | ViewerEvent::Disconnected { .. } => {
                self.0 = None;
                None
            }
            _ => None,
        }
    }

    /// The point a look-at toward `target_id` aims at: the placement for the local player,
    /// otherwise the target's Transform.
    fn aim(&self, target_id: u32, self_id: Option<u32>, transform: Vec3) -> Vec3 {
        self.0
            .filter(|_| Some(target_id) == self_id)
            .unwrap_or(transform)
    }
}

// The five client-side actor cues (research/XiEvents/OpCodes/0x001F.md, 0x0037.md, 0x0039.md,
// 0x004A.md, 0x005E.md): the event script's NPC choreography. Every write is client-side
// transform state scoped to the running cutscene. At event end each actor uses its snapshot pose.
#[cfg(not(target_arch = "wasm32"))]
pub fn apply_cutscene_actor_cues(
    events: Res<crate::snapshot::EventLog>,
    tracked: Res<crate::scene::TrackedEntities>,
    mut table: ResMut<crate::entity_table::EntityTable>,
    mut state: ResMut<CutsceneActorState>,
    mut q_xform: Query<&mut Transform, With<WorldEntity>>,
    mut q_vis: Query<&mut Visibility, With<WorldEntity>>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    q_children: Query<&Children>,
    mut q_actors: Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
    collision: Option<Res<crate::dat_mzb::MzbCollisionGeometry>>,
    scene: Option<Res<crate::snapshot::SceneState>>,
    self_placement: Option<Res<crate::cutscene_self_placement::CutsceneSelfPlacement>>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    let self_id = table.self_id();
    let snapshot = scene.as_ref().map(|scene| &scene.snapshot);
    let window = crate::dat_mzb::RemoteGroundWindow::for_zone(snapshot.and_then(|s| s.zone_id));
    // The snapshot reaches the renderer on a separate channel from the cues and can lag
    // them. So the flags an ActorFlag cue of this cutscene set come from the cue-ordered
    // copy, and the snapshot supplies only the flags of actors no cue has touched yet.
    let placed = |state: &CutsceneActorState, id: u32, x: i32, y: i32, z: i32| {
        let flags = state.event_flags_of(id).unwrap_or_else(|| {
            snapshot.map_or_else(
                || kuluu_snapshot::EventActorFlags {
                    id,
                    ..Default::default()
                },
                |s| s.event_actor_flags_of(id),
            )
        });
        event_placed_translation(collision.as_deref(), window, flags, event_to_world(x, y, z))
    };
    let mut self_target = SelfLookTarget::new(self_placement.as_deref(), snapshot);
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let Some(cue) = self_target.observe(ev, self_id) else {
            continue;
        };
        // The local player's movement is the session's own scene lerp
        // (kuluu-session/src/event_dialog.rs), not a cue: driving it here would fight
        // first-person input and prediction. Look-at targets may still be the player
        // (an NPC turning to face you). crate::cutscene_self_placement draws the player
        // where an event places it.
        let moved = |a: kuluu_snapshot::CutsceneActor| -> Option<u32> {
            cutscene_actor_server_id(self_id, a).filter(|id| Some(*id) != self_id)
        };
        match cue {
            // A move request carries the task's goal, not a position the actor has
            // reached. The event VM walks the actor and reports each step as an
            // ActorTransform cue, so the renderer starts no walk of its own.
            CutsceneCue::ActorMove {
                actor,
                speed,
                spatial,
                ..
            } => {
                if let Some(id) = moved(actor) {
                    if spatial {
                        state.spatial_walk.insert(id);
                    } else {
                        state.spatial_walk.remove(&id);
                    }
                    tracing::debug!(
                        target: "kuluu_render::scheduler_runtime",
                        id,
                        speed,
                        "cutscene actor move request"
                    );
                }
            }
            CutsceneCue::ActorFlag { target, flag, set } => {
                if let Some(id) = moved(target) {
                    state.assign_event_flag(id, flag, set);
                }
            }
            CutsceneCue::ActorTransform {
                actor,
                x,
                y,
                z,
                heading,
            } => {
                let Some(id) = moved(actor) else {
                    continue;
                };
                let Some(&entity) = tracked.by_id.get(&id) else {
                    continue;
                };
                // An 0x5A spatial walk runs no ground query, so its steps keep their height.
                let translation = if state.spatial_walk.contains(&id) {
                    event_to_world(x, y, z)
                } else {
                    placed(&state, id, x, y, z)
                };
                if let Ok(mut t) = q_xform.get_mut(entity) {
                    t.translation = translation;
                    t.rotation = event_heading_to_quat(heading);
                    state.touch(id);
                }
            }
            CutsceneCue::ActorPlace {
                actor,
                x,
                y,
                z,
                heading,
            } => {
                let Some(id) = moved(actor) else {
                    continue;
                };
                let Some(&entity) = tracked.by_id.get(&id) else {
                    continue;
                };
                let translation = placed(&state, id, x, y, z);
                if let Ok(mut t) = q_xform.get_mut(entity) {
                    t.translation = translation;
                    t.rotation = event_heading_to_quat(heading);
                    state.touch(id);
                    tracing::debug!(
                        target: "kuluu_render::scheduler_runtime",
                        id,
                        heading,
                        "cutscene actor place"
                    );
                }
            }
            CutsceneCue::ActorFace { actor, heading } => {
                let Some(id) = moved(actor) else {
                    continue;
                };
                let Some(&entity) = tracked.by_id.get(&id) else {
                    continue;
                };
                if let Ok(mut t) = q_xform.get_mut(entity) {
                    t.rotation = event_heading_to_quat(heading);
                    state.touch(id);
                    tracing::debug!(
                        target: "kuluu_render::scheduler_runtime",
                        id,
                        heading,
                        "cutscene actor face"
                    );
                }
            }
            CutsceneCue::ActorLookAt { actor, target } => {
                let Some(id) = moved(actor) else {
                    continue;
                };
                let Some(target_id) = cutscene_actor_server_id(self_id, target) else {
                    continue;
                };
                let (Some(&entity), Some(&target_entity)) =
                    (tracked.by_id.get(&id), tracked.by_id.get(&target_id))
                else {
                    continue;
                };
                // The look-at yaw inverts scene.rs's travel-heading formula, and this system keeps
                // one exclusive Transform query (a second shared one trips B0001), so both
                // positions are read via .get() before the write.
                let (Ok(from), Ok(to)) = (q_xform.get(entity), q_xform.get(target_entity)) else {
                    continue;
                };
                let to = self_target.aim(target_id, self_id, to.translation);
                let dx = to.x - from.translation.x;
                let dz = to.z - from.translation.z;
                if dx.abs() <= f32::EPSILON && dz.abs() <= f32::EPSILON {
                    continue;
                }
                if let Ok(mut t) = q_xform.get_mut(entity) {
                    t.rotation = look_at_rotation(dx, dz);
                    state.touch(id);
                    tracing::debug!(
                        target: "kuluu_render::scheduler_runtime",
                        id,
                        target_id,
                        "cutscene actor look-at"
                    );
                }
            }
            CutsceneCue::ActorStopAction { actor, key } => {
                let Some(id) = moved(actor) else {
                    continue;
                };
                let Some(&entity) = tracked.by_id.get(&id) else {
                    continue;
                };
                let queue_now_empty = if let Ok(mut scheds) = q_scheds.get_mut(entity) {
                    match key {
                        Some(name) => scheds.remove_routine_named(&name),
                        None => scheds.stop_all(),
                    }
                    scheds.is_empty()
                } else {
                    false
                };
                // The killed routine's Motion stage owns the caster's pose
                // (the gate guard's Signet arm-raise, research/XiEvents/OpCodes/0x0073.md):
                // dropping the queue entry leaves the held action, so clear it on the
                // render actor and let the pose path fall back to idle.
                if let Ok(children) = q_children.get(entity) {
                    for &child in children {
                        if let Ok(mut render) = q_actors.get_mut(child) {
                            render.clear_cutscene_action();
                        }
                    }
                }
                // The same strip tick_active_schedulers does when the last entry
                // retires: an entity with no running routines keeps no action components.
                if queue_now_empty {
                    commands
                        .entity(entity)
                        .remove::<(ActiveSchedulers, ActionAssets, ActionTarget)>();
                }
                tracing::debug!(
                    target: "kuluu_render::scheduler_runtime",
                    id,
                    key = %key.map(fourcc).unwrap_or_default(),
                    "cutscene actor stop action"
                );
            }
            CutsceneCue::ActorHide { target, hide } => {
                // Hiding the local player model is a valid ask (the EVENT_HIDE_SELF opcode
                // routes here too, ffxi-event/src/vm.rs OP_EVENT_HIDE_SELF), so resolve
                // without excluding self.
                let Some(id) = cutscene_actor_server_id(self_id, target) else {
                    continue;
                };
                let Some(&entity) = tracked.by_id.get(&id) else {
                    continue;
                };
                table.set_cutscene_shown(id, !hide);
                if hide {
                    state.hide(id);
                } else {
                    state.unhide(id);
                }
                apply_cutscene_hidden(&mut commands, &mut q_vis, &state, entity, id);
            }
            CutsceneCue::ActorModelHidden { target, hidden } => {
                let Some(id) = cutscene_actor_server_id(self_id, target) else {
                    continue;
                };
                let Some(&entity) = tracked.by_id.get(&id) else {
                    continue;
                };
                state.hold_model(id, hidden);
                apply_cutscene_hidden(&mut commands, &mut q_vis, &state, entity, id);
            }
            // 0x6C: drive the target's opacity to the authored value over the
            // authored frames. The value is on a 128 scale: the Ancestry Moogle
            // event uses 128 for normal and 48 for translucent
            // (docs/ancestry-moogle-event832-operand-trace-survey-131d-w259-20261206.md,
            // "Ghost display modes"). Values above 128 clamp to opaque.
            CutsceneCue::Transpar {
                target,
                end_alpha,
                duration_frames,
            } => {
                // The same event fades the local player on its "Display edits"
                // rows, so resolve without excluding self.
                let Some(id) = cutscene_actor_server_id(self_id, target) else {
                    continue;
                };
                let Some(&entity) = tracked.by_id.get(&id) else {
                    continue;
                };
                commands
                    .entity(entity)
                    .insert(crate::ffxi_actor_render::CutsceneTranspar::new(
                        (end_alpha as f32 / TRANSPAR_OPAQUE).clamp(0.0, 1.0),
                        (duration_frames as f32).max(1.0) / 60.0,
                    ));
                state.fade(id);
                tracing::debug!(
                    target: "kuluu_render::scheduler_runtime",
                    id,
                    end_alpha,
                    duration_frames,
                    "cutscene actor transpar"
                );
            }
            _ => {}
        }
    }
}

/// CutsceneEnded (and the zone/disconnect belt-and-braces, mirroring drain_cutscene_events):
/// release every entity this cutscene moved back to its last server-authored position.
///
/// The event end does not cut an event routine that is still running: the Waypoint's `stp0`
/// starts when the menu result is chosen, before the end, and plays on after it
/// (docs/waypoint-activation-scheduler-observations-20261129.json rule 4). A cue's place in the
/// event log does not separate the two cases, because `stp0`'s cue precedes the end there too.
/// So CutsceneEnded removes only the event routines that have run their last stage, and drops
/// the held pose only of an actor that no running event routine owns. A zone change or a
/// disconnect removes every event routine and pose.
#[cfg(not(target_arch = "wasm32"))]
pub fn release_cutscene_actors(
    events: Res<crate::snapshot::EventLog>,
    scene_state: Res<crate::snapshot::SceneState>,
    tracked: Res<crate::scene::TrackedEntities>,
    mut state: ResMut<CutsceneActorState>,
    mut cursor: Local<u64>,
    mut q_xform: Query<&mut Transform, With<WorldEntity>>,
    mut table: ResMut<crate::entity_table::EntityTable>,
    q_hidden: Query<Entity, With<CutsceneHidden>>,
    q_faded: Query<
        Entity,
        Or<(
            With<crate::ffxi_actor_render::CutsceneTranspar>,
            With<crate::ffxi_actor_render::CutsceneOpacity>,
        )>,
    >,
    mut q_scheds: Query<(Entity, &mut ActiveSchedulers), With<WorldEntity>>,
    q_children: Query<&Children>,
    mut q_actors: Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
    mut commands: Commands,
) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    let mut ended = false;
    let mut reset = false;
    for g in (*cursor).max(first_global)..total {
        match &events.recent[(g - first_global) as usize] {
            kuluu_snapshot::ViewerEvent::CutsceneEnded => ended = true,
            kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
            | kuluu_snapshot::ViewerEvent::Disconnected { .. } => reset = true,
            _ => {}
        }
    }
    *cursor = total;
    if !ended && !reset {
        return;
    }
    table.clear_cutscene_shown();
    // A cutscene cast's Motion stage owns the caster's pose (the gate guard's
    // Signet arm-raise, research/XiEvents/OpCodes/0x0073.md, unverified). When
    // the event ends with its routine finished, the held action goes and the
    // pose pass falls back to idle on its next run. This runs even when no
    // entity was touched (the cast does not move the guard), so it precedes the
    // touched-only position reset below.
    for (entity, mut scheds) in q_scheds.iter_mut() {
        if !scheds
            .routines
            .iter()
            .any(|r| r.cutscene_motion_actor.is_some())
        {
            continue;
        }
        if reset {
            commands
                .entity(entity)
                .remove::<(ActiveSchedulers, ActionAssets, ActionTarget)>();
        } else {
            // The component stays even when this empties it: a routine an event cue queued this
            // frame may still land in it, and `tick_active_schedulers` removes an empty one.
            scheds
                .routines
                .retain(|r| r.cutscene_motion_actor.is_none() || !r.finished());
        }
        let event_routine_runs = !reset
            && scheds
                .routines
                .iter()
                .any(|r| r.cutscene_motion_actor.is_some());
        if event_routine_runs {
            continue;
        }
        if let Ok(children) = q_children.get(entity) {
            for &child in children {
                if let Ok(mut actor) = q_actors.get_mut(child) {
                    actor.clear_cutscene_action();
                }
            }
        }
    }
    release_orphaned_event_holds(reset, &tracked, &q_scheds, &q_children, &mut q_actors);
    if state.is_empty() {
        return;
    }
    for wire in &scene_state.snapshot.entities {
        if !state.is_touched(wire.id) {
            continue;
        }
        let Some(&entity) = tracked.by_id.get(&wire.id) else {
            continue;
        };
        if let Ok(mut t) = q_xform.get_mut(entity) {
            t.translation = crate::coords::ffxi_to_bevy(wire.pos);
            t.rotation = crate::coords::heading_to_quat(wire.heading);
        }
    }
    // Release every cutscene-hidden model so it reappears on its last server-authored
    // visibility (scene.rs apply_invis_flag_system owns Visibility from the next frame
    // once the marker is gone).
    for e in q_hidden.iter() {
        commands.entity(e).remove::<CutsceneHidden>();
    }
    // Drop every 0x6C fade and the opacity it set, so the actors draw opaque
    // again, as the session drops the event look and scale overrides. The
    // reference opacity after an event ends is not observed yet.
    for e in q_faded.iter() {
        commands.entity(e).remove::<(
            crate::ffxi_actor_render::CutsceneTranspar,
            crate::ffxi_actor_render::CutsceneOpacity,
        )>();
    }
    state.touched.clear();
    state.hidden.clear();
    state.model_held.clear();
    state.faded.clear();
    state.event_flags.clear();
    state.spatial_walk.clear();
}

/// At the event end, release every loop-count-0 event motion that no running event routine owns.
///
/// Such a Motion stage completes at once and its hold outlives the routine
/// (`FfxiRenderActor::begin_event_motion`). The routine is then pruned after
/// `POST_FINISH_TTL_SECS`, so the routine pass in [`release_cutscene_actors`] cannot see it.
/// Zone 230 Daggao event 60 plays `tlk0` (`tlk?`, loop count 0, 173 frames) at its start and
/// ends on a message wait. The reference stands idle 2 s after that end; Kuluu held the loop.
/// Where retail releases the hold inside those 2 s is not observed.
/// The release blends to idle through the same handover as a motion that ran out.
#[cfg(not(target_arch = "wasm32"))]
fn release_orphaned_event_holds(
    reset: bool,
    tracked: &crate::scene::TrackedEntities,
    q_scheds: &Query<(Entity, &mut ActiveSchedulers), With<WorldEntity>>,
    q_children: &Query<&Children>,
    q_actors: &mut Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
) {
    for &entity in tracked.by_id.values() {
        let owned = !reset
            && q_scheds.get(entity).is_ok_and(|(_, scheds)| {
                scheds
                    .routines
                    .iter()
                    .any(|r| r.cutscene_motion_actor.is_some())
            });
        if owned {
            continue;
        }
        for &child in q_children.get(entity).into_iter().flatten() {
            if let Ok(mut actor) = q_actors.get_mut(child) {
                actor.release_unlimited_motion();
            }
        }
    }
}

// The routine the caster's cast-start effects were flattened from, so an interrupt can stop the
// generators it spawned. research/xim Actor.kt startCasting enqueues the whole model
// routine, not just its Motion stage.
// `posed` latches once the caster is observed in the looping cast pose. Cast routines with no
// Motion stage (retail `caso`/`calg`/`cage`) never set it, so the heuristic teardown below must
// not read "not posing" as "cast over" — for those the 0x2D stops and the interrupt signal are
// the only correct ends.
#[derive(Component, Debug, Clone, Copy)]
pub struct CastRoutine {
    pub routine: [u8; 4],
    pub posed: bool,
}

/// The `ca??` FourCC a monster's readying (category 7) started, held until the finish or the next
/// ready stops it. FFXiMain.dll 30261102_0 keeps one such FourCC per actor (actor+0xA0, stored by
/// VA 0x10085450).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadyRoutine(pub [u8; 4]);

/// What one category 7 or 11 event plays, in order, and the FourCC it leaves stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReadyRoutinePlan {
    routines: [Option<[u8; 4]>; 2],
    store: Option<[u8; 4]>,
}

/// `start` is the category 7 FourCC, or `None` for the category 11 finish.
fn ready_routine_plan(
    stored: Option<[u8; 4]>,
    start: Option<ffxi_vocab::magic::MagicRoutine>,
) -> ReadyRoutinePlan {
    match start {
        Some(m) if m.interrupt => ReadyRoutinePlan {
            routines: [Some(m.id), None],
            store: stored,
        },
        Some(m) => ReadyRoutinePlan {
            routines: [stored.map(ready_stop_routine), Some(m.id)],
            store: Some(m.id),
        },
        None => ReadyRoutinePlan {
            routines: [stored.map(ready_stop_routine), None],
            store: None,
        },
    }
}

/// The routine that stops a ready: the stored FourCC with its first two bytes replaced by `st`
/// (`cate` becomes `stte`), as FFXiMain.dll 30261102_0 VA 0x10085450 builds it.
fn ready_stop_routine(ready: [u8; 4]) -> [u8; 4] {
    [b's', b't', ready[2], ready[3]]
}

// research/xim Actor.kt startCasting — a cast start runs the caster's full `ca<suffix>` model routine
// (the `ner1` aura, its sounds, its sub-routines). Only the magic-start category and a skill
// readying with its mob-skill finish are routed here: the melee `ati0` routine carries its own
// sub-routines and would change every auto-attack swing.
//
// A readying (category 7) plays its cmd_arg routine the way FFXiMain.dll 30261102_0 does (start case
// VA 0x1009E5A8): the actor's own DATs first, then the global effect directory. A monster's `cate`
// reaches the global `nerm` ready sparks that way. A `ca??` start first stops a still-stored ready;
// an `sp??` interrupt plays its own routine (`spte` stops the sparks) and leaves the stored FourCC;
// the mob-skill finish (category 11) plays the stop routine and clears it (VA 0x100A8FE7). Item,
// ability and ranged starts (9, 10, 12) share that reference path but are not routed here yet.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_cast_routine_started(
    events: Res<crate::snapshot::EventLog>,
    tracked: Res<crate::scene::TrackedEntities>,
    q_children: Query<&Children>,
    q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    global: Option<Res<GlobalEffectDir>>,
    q_cast: Query<&CastRoutine>,
    q_ready: Query<&ReadyRoutine>,
    mut sim: ResMut<crate::particle_sim::ParticleSimulator>,
    mut spell_suffix: ResMut<crate::ffxi_actor_render::SpellSuffixCache>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    actor_root: Res<crate::ffxi_actor_render::ActorDatRoot>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::ActionStarted {
            actor_id,
            action_id,
            action_kind,
            target_id,
            ..
        } = *ev
        else {
            continue;
        };
        use ffxi_proto::melee::{CATEGORY_MOB_SKILL_FINISH, CATEGORY_SKILL_START};
        let routed = matches!(
            action_kind,
            crate::ffxi_actor_render::MAGIC_START_CATEGORY
                | CATEGORY_SKILL_START
                | CATEGORY_MOB_SKILL_FINISH
        );
        if !routed {
            continue;
        }
        let Some(&actor_entity) = tracked.by_id.get(&actor_id) else {
            continue;
        };
        if matches!(
            action_kind,
            CATEGORY_SKILL_START | CATEGORY_MOB_SKILL_FINISH
        ) {
            let target = target_id.and_then(|id| tracked.by_id.get(&id).copied());
            let stored = q_ready.get(actor_entity).ok().map(|r| r.0);
            // A category 7 cmd_arg that is no `ca??`/`sp??` FourCC names nothing to play.
            let start = if action_kind == CATEGORY_SKILL_START {
                match ffxi_vocab::magic::magic_start_routine(action_id) {
                    Some(m) => Some(m),
                    None => continue,
                }
            } else {
                None
            };
            let plan = ready_routine_plan(stored, start);
            if plan.routines.iter().all(Option::is_none) && plan.store == stored {
                continue;
            }
            if let Some(actor_routines) =
                actor_render_routines(actor_entity, &q_children, &q_render)
            {
                let mut lookup = RoutineLookup::new().with_actor(actor_routines);
                if let Some(g) = global.as_ref() {
                    lookup = lookup.with_dat(&g.schedulers);
                }
                for name in plan.routines.iter().flatten() {
                    if let Some(active) = ActiveScheduler::effects_only(&lookup, name) {
                        enqueue_routine(&mut commands, actor_entity, active.with_target(target));
                    }
                }
            }
            match plan.store {
                Some(ready) => {
                    commands
                        .entity(actor_entity)
                        .try_insert(ReadyRoutine(ready));
                }
                None => {
                    commands.entity(actor_entity).remove::<ReadyRoutine>();
                }
            }
            continue;
        }
        // cmd_arg is the routine FourCC, not a spell id (magic_state.cpp CState); an "sp*" FourCC is
        // an interrupt on the same category (interrupts.cpp MagicInterrupt) and must tear the cast down.
        let magic = ffxi_vocab::magic::magic_start_routine(action_id);
        if magic.is_some_and(|m| m.interrupt) {
            if let Ok(cast) = q_cast.get(actor_entity) {
                sim.stop_routine(actor_entity, cast.routine);
            }
            commands.entity(actor_entity).remove::<CastRoutine>();
            continue;
        }
        let routine = match magic {
            Some(m) => ffxi_dat::datid::DatId::from_name(&m.id),
            None => {
                let suffix = spell_suffix.suffix(actor_root.0.as_deref(), action_id);
                match crate::ffxi_actor_render::action_routine(action_kind, action_id, suffix, None)
                {
                    Some((routine, _looping)) => routine,
                    None => continue,
                }
            }
        };
        let Some(actor_routines) = actor_render_routines(actor_entity, &q_children, &q_render)
        else {
            continue;
        };
        let mut lookup = RoutineLookup::new().with_actor(actor_routines);
        if let Some(g) = global.as_ref() {
            lookup = lookup.with_dat(&g.schedulers);
        }
        let name = routine.0;
        let Some(active) = ActiveScheduler::effects_only(&lookup, &name) else {
            continue;
        };
        enqueue_routine(
            &mut commands,
            actor_entity,
            active.with_target(target_id.and_then(|id| tracked.by_id.get(&id).copied())),
        );
        commands
            .entity(actor_entity)
            .try_insert(CastRoutine {
                routine: name,
                posed: false,
            })
            .try_insert(ActionTarget(
                target_id.and_then(|id| tracked.by_id.get(&id).copied()),
            ));
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_scheds, &mut commands);
}

// The victim reaction the attacker's routine will hand off at its 0x2B DamageCallback stage.
// Held on the attacker between the swing dispatch and that stage so the flinch, the impact SE
// and the hurt grunt land on the frame retail invokes the damage callback, not on packet
// arrival (research/xim EffectRoutineInstance.kt handleDamageCallbackRoutine). The outcome is
// stored raw because the reaction is only decidable at callback time: `shld`/`gur1` selection
// depends on what the VICTIM's model ships.
#[derive(Component, Debug, Clone, Copy)]
pub struct PendingHitReaction {
    pub resolution: ffxi_proto::melee::ActionResolution,
    pub outcome: ffxi_proto::melee::ResultOutcome,
    pub offhand_context: Option<bool>,
    /// The scheduler whose DamageCallback stage is allowed to fire this reaction. Every
    /// completion routine ends at its DamageCallback stage (a spell's `mdam` among them), so an
    /// unqualified pending reaction would be consumed by whichever routine reached its callback
    /// first.
    pub armed_by: [u8; 4],
}

// When the result's info bit carries Defeated, retail flips StatusServer on the same frame as the
// HP packet (.agents/skills/retail-observe/references/2026-09-09-wormwatch-runtime.md "First non-burrow routines"): the victim's death path starts immediately instead of waiting for the next
// 0x0E to report hp_pct 0. Latched on the render-actor child (the pose pass reads it there); it
// dies with the model on despawn/zone change, which is when a fresh `init` would run anyway.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeadFromAction {
    /// Set once the snapshot has caught up (hp_pct 0); the latch is released when the snapshot
    /// then reports the entity alive again (a Raise), so a revived actor stands back up.
    pub snapshot_confirmed: bool,
}

pub fn settle_dead_from_action(
    state: Res<crate::snapshot::SceneState>,
    q_world: Query<&crate::components::WorldEntity>,
    mut q_dead: Query<(Entity, &ChildOf, &mut DeadFromAction)>,
    mut commands: Commands,
) {
    for (child, child_of, mut latch) in &mut q_dead {
        let Ok(world) = q_world.get(child_of.parent()) else {
            continue;
        };
        let Some(snap) = state.snapshot.entities.iter().find(|e| e.id == world.id) else {
            continue;
        };
        match (snap.hp_pct == Some(0), latch.snapshot_confirmed) {
            (true, false) => latch.snapshot_confirmed = true,
            (false, true) => {
                commands.entity(child).remove::<DeadFromAction>();
            }
            _ => {}
        }
    }
}

// ROM/0/0.DAT dam0/daml switch-test field selectors, as carried by CF_FIELD_SELECTOR_OP words.
pub const HIT_FIELD_RESOLUTION: u32 = 0x28;
// dam0's sb00..sb09 / cnt0 selector. No record establishes its client input, and the swing
// animation is not it: a left swing reaches dam0 through HIT_FIELD_OFFHAND_CONTEXT. It reads as
// HIT_FIELD_UNRESOLVED_VALUE so those blocks stay off instead of firing on the random fallback.
pub const HIT_FIELD_DAM0_BLOCK_SELECTOR: u32 = 0x33;
pub const HIT_FIELD_UNRESOLVED_VALUE: u32 = 0;
// .agents/skills/retail-observe/references/2026-10-04-melee-recoil-and-result-fields.md Result information and recoil inputs
pub const HIT_FIELD_INFO: u32 = 0x2B;
// .agents/skills/retail-observe/references/2026-10-04-dam0-offhand-context.md Supported rule
pub const HIT_FIELD_OFFHAND_CONTEXT: u32 = 0x3B;
pub const HIT_FIELD_ATTACKER_IS_PLAYER: u32 = 0x38;

// Per-result fields a control-flow switch (ROM/0/0.DAT dam0/daml) can test, keyed by the selector
// word its condition stages carry.
pub struct HitContext {
    pub resolution: u32,
    pub info: u32,
    pub attacker_id: u32,
    pub offhand_context: Option<bool>,
}

impl HitContext {
    pub fn from_pending(pending: &PendingHitReaction, attacker_id: u32) -> Self {
        Self {
            resolution: pending.resolution.to_wire() as u32,
            info: pending.outcome.info as u32,
            attacker_id,
            offhand_context: pending.offhand_context,
        }
    }

    pub fn field(&self, selector: u32) -> Option<u32> {
        Some(match selector {
            HIT_FIELD_RESOLUTION => self.resolution,
            HIT_FIELD_DAM0_BLOCK_SELECTOR => HIT_FIELD_UNRESOLVED_VALUE,
            HIT_FIELD_INFO => self.info,
            HIT_FIELD_OFFHAND_CONTEXT => u32::from(self.offhand_context?),
            // .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Conditions selecting reactions
            HIT_FIELD_ATTACKER_IS_PLAYER => u32::from(self.attacker_id.to_be_bytes()[0] == 0),
            _ => return None,
        })
    }
}

// Unresolved actor-state selectors use the caller's fallback, not packet result information.
#[derive(Clone, Copy, Debug)]
pub enum UnknownFieldPolicy {
    Random,
    Match,
}

// Runs one control-flow switch routine from its own DAT stages and returns the sub-routine names
// its matched blocks call, in order. The grammar is byte-for-byte what dam0/daml/crtl ship
// (ROM/0/0.DAT): a test is a run of CONTROL_FLOW_CONDITION words (CF_FIELD_SELECTOR_OP,
// optional CF_COMPARE_VALUE_OP, terminator word) and the following BranchTrue pushes that
// test's frame;
// the next BlockOpen opens that same frame as its body rather than pushing. A bare BlockOpen
// after an inner test's close is that test's ELSE (dam0's Hit arm:
// BranchTrue/BlockOpen/damh/BlockClose/BranchFalse/BlockOpen/damg) and runs only when the test
// failed. Blocks are independent - every matching block fires, so a hit plays both its swing
// effect and its reaction. The compiled switch emits more
// BlockClose words than opens (dam0: eight after sb09, six at the end); extra closes no-op.
pub fn evaluate_switch(
    lookup: &RoutineLookup,
    name: &[u8; 4],
    ctx: &HitContext,
    unknown_fields: UnknownFieldPolicy,
) -> Vec<[u8; 4]> {
    let Some(sched) = lookup.get(name) else {
        return Vec::new();
    };

    let mut branches = Branches::default();
    let content = branches.parse(sched.stages.iter().copied());
    branches.decide_all_with(|test| {
        Some(match ctx.field(test.field) {
            Some(value) => test.matches(value),
            None => match unknown_fields {
                UnknownFieldPolicy::Match => true,
                UnknownFieldPolicy::Random => {
                    let want = test
                        .value
                        .map(|value| value as usize)
                        .unwrap_or_else(|| next_random_pick(2));
                    next_random_pick(4) == want
                }
            },
        })
    });
    let mut out = Vec::new();
    for (timed, guards) in content {
        if branches.admitted(&guards) == Some(true)
            && matches!(
                timed.stage.kind,
                StageKind::SubRoutine
                    | StageKind::BlockingSubRoutine
                    | StageKind::SubRoutineOnTarget
            )
        {
            out.push(timed.stage.id);
        }
    }
    out
}

// research/xim Actor.kt displayAutoAttack: the swing routine is chosen by which limb struck - the
// standing form of it, which is also what a travelling attacker falls back to when its model does
// not carry the direction-of-travel variant `moving_swing_routine` names. No attacker-side crit
// swing exists on purpose: LSB flags the crit only in the VICTIM's result block
// (CBattleEntity::OnAttack sets info CriticalHit + hitDistortion Heavy from one bool;
// vendor/server/src/map/entities/battle_entity.cpp) and this `animation` field is limb-selected,
// never crit-selected - do not re-add a crit variant here.
pub fn swing_routine(animation: ffxi_proto::melee::AttackAnimation) -> Option<[u8; 4]> {
    use ffxi_proto::melee::AttackAnimation;
    Some(match animation {
        AttackAnimation::RightAttack => *b"ati0",
        AttackAnimation::LeftAttack => *b"bti0",
        AttackAnimation::RightKick => *b"cti0",
        AttackAnimation::LeftKick => *b"dti0",
        AttackAnimation::Throw => return None,
    })
}

// .agents/skills/retail-observe/references/2026-10-04-dam0-offhand-context.md Supported rule
#[cfg(not(target_arch = "wasm32"))]
fn resolved_offhand_context(
    routine: Option<[u8; 4]>,
    look: Option<&kuluu_snapshot::EntityLook>,
    root: Option<&ffxi_dat::DatRoot>,
    dll: Option<&ffxi_dat::main_dll::MainDll>,
) -> Option<bool> {
    if routine.is_none_or(|name| name[0] != b'b') {
        return Some(false);
    }
    let kuluu_snapshot::EntityLook::Equipped { race, sub, .. } = look? else {
        return None;
    };
    let rule = root?.profile().known?.offhand_model_rule?;
    let model = crate::look_resolver::offhand_model_id(dll?, *sub, *race)?;
    Some(rule.qualifies(model))
}

/// research/xim Actor.kt onAttackMainHand / onAttackSubHand: an attacker that is travelling takes the
/// direction-of-travel routine - `atf0/atl0/atr0/atb0` main hand, `btf0/btl0/btr0/btb0` off-hand - and
/// only a standing attack takes the limb's `ati?`/`bti?`. The H2H kicks have no directional form in
/// xim's selection, so they answer `None` here and keep the limb routine. Whether such a routine is
/// on this model is the caller's question; `real_dat_moving_swings_name_their_clips` pins which clip
/// each one names in the race weapon-motion DAT.
pub fn moving_swing_routine(
    animation: ffxi_proto::melee::AttackAnimation,
    direction: actor_state::Direction,
) -> Option<[u8; 4]> {
    use ffxi_proto::melee::AttackAnimation;
    if direction == actor_state::Direction::None {
        return None;
    }
    Some(match (animation, direction) {
        (AttackAnimation::RightAttack, actor_state::Direction::Forward) => *b"atf0",
        (AttackAnimation::RightAttack, actor_state::Direction::Left) => *b"atl0",
        (AttackAnimation::RightAttack, actor_state::Direction::Right) => *b"atr0",
        (AttackAnimation::RightAttack, actor_state::Direction::Backward) => *b"atb0",
        (AttackAnimation::LeftAttack, actor_state::Direction::Forward) => *b"btf0",
        (AttackAnimation::LeftAttack, actor_state::Direction::Left) => *b"btl0",
        (AttackAnimation::LeftAttack, actor_state::Direction::Right) => *b"btr0",
        (AttackAnimation::LeftAttack, actor_state::Direction::Backward) => *b"btb0",
        _ => return None,
    })
}

/// The routine one swing takes, answered once so both consumers of a single BATTLE2 melee start agree: this
/// module's arm (which queues the voice routine, its SE subroutines and the damage callback) and the pose pass
/// (`ffxi_actor_render::dispatch_action_overlay`, which poses the body). A live RNG here would arm one swing's
/// sounds over another swing's animation, so the standing draw is keyed to `seed` — the swing's position in the
/// event log, which each consumer derives identically from its own drain cursor.
///
/// Standing swings vary across the limb's authored variants: research/xim Actor.kt onAttackMainHand takes
/// `getMainAttackIds(...)?.randomOrNull() ?: DatId("ati0")`, so a round may draw any authored `ati?` while kuluu
/// has always drawn `ati0`. Whether retail randomises is unread — [I] sticks to xim, not the DLL. Only variants
/// this model actually carries are candidates (`carried`), preserving what a model with no off-hand routines got:
/// the limb routine, then `ati0`, rather than nothing.
pub fn swing_routine_for(
    animation: ffxi_proto::melee::AttackAnimation,
    travel: actor_state::Direction,
    seed: u64,
    last_swing: Option<[u8; 4]>,
    carried: &impl Fn([u8; 4]) -> bool,
) -> [u8; 4] {
    if let Some(moving) = moving_swing_routine(animation, travel).filter(|r| carried(*r)) {
        return moving;
    }
    standing_swing_routine(animation, seed, last_swing, carried).unwrap_or(*b"ati0")
}

/// A Kuluu-owned uniform draw from a swing's event index (splitmix64 finaliser). The reference draws from a
/// process-wide C `rand`; only the distribution is observable, so a keyed hash stands in and lets both
/// consumers of one swing agree without a shared generator.
fn swing_draw(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The limb's standing routine drawn across its authored variants (`ati?`, `bt?`, `ct?`, `dt?`), lowest digit
/// first. An empty candidate set answers `None`, which is where a limb the model does not ship falls through to
/// the caller's fallback.
fn standing_swing_routine(
    animation: ffxi_proto::melee::AttackAnimation,
    seed: u64,
    last_swing: Option<[u8; 4]>,
    carried: &impl Fn([u8; 4]) -> bool,
) -> Option<[u8; 4]> {
    let limb = swing_limb_prefix(animation)?;
    let variants: Vec<[u8; 4]> = (b'0'..=b'9')
        .map(|digit| [limb[0], limb[1], limb[2], digit])
        .filter(|r| carried(*r))
        .collect();
    let first = *variants.first()?;
    if variants.len() == 1 {
        return Some(first);
    }
    // The reference draws over one fewer routine once the actor has swung, then steps past the previous swing:
    // two routines alternate strictly and three never repeat.
    let span = variants.len() - usize::from(last_swing.is_some());
    let idx = (swing_draw(seed) % span as u64) as usize;
    if Some(variants[idx]) == last_swing {
        return Some(variants[(idx + 1) % variants.len()]);
    }
    Some(variants[idx])
}

/// The three letters of a limb's standing routine name (`ati`/`bti`/`cti`/`dti`), digit slot free.
fn swing_limb_prefix(animation: ffxi_proto::melee::AttackAnimation) -> Option<[u8; 3]> {
    use ffxi_proto::melee::AttackAnimation;
    Some(match animation {
        AttackAnimation::RightAttack => *b"ati",
        AttackAnimation::LeftAttack => *b"bti",
        AttackAnimation::RightKick => *b"cti",
        AttackAnimation::LeftKick => *b"dti",
        AttackAnimation::Throw => return None,
    })
}

/// One direction-of-travel answer per BATTLE2 melee start, shared by the two consumers of that event.
/// The scheduler arm and the pose pass drain the action EventLog on opposite sides of the pose pass,
/// and `track_entity_motion_system` re-integrates motion samples between them: measured live on a
/// strafe hold, one swing read velocity 0.0 at one consumer (`Direction::None`, so it posed the
/// standing limb clip) and 0.02 four tenths of a millisecond later at the other (`Right`, so `atr0`'s
/// sounds and damage went over that body). Retail cannot fork — there is one motion state per frame —
/// so kuluu classifies once and replays the answer, keyed on the EventLog index both cursors use.
#[derive(Resource, Default)]
pub struct MeleeTravel {
    answered: std::collections::VecDeque<(u64, actor_state::Direction)>,
    swings: std::collections::VecDeque<(u64, [u8; 4])>,
    last_swing: std::collections::HashMap<u32, [u8; 4]>,
}

/// Actors whose last swing is remembered; a full map resets, so departed actors do not accumulate.
const LAST_SWING_CAP: usize = 256;

impl MeleeTravel {
    /// The swing routine for one melee start: picked on first sight with the actor's previous swing, replayed
    /// to the other consumer, and recorded as that actor's last swing. The last swing outlives engage and
    /// disengage, as the reference keeps it on the actor object.
    pub fn swing_for_event(
        &mut self,
        event_index: u64,
        actor_id: u32,
        pick: impl FnOnce(Option<[u8; 4]>) -> [u8; 4],
    ) -> [u8; 4] {
        if let Some((_, routine)) = self.swings.iter().find(|(index, _)| *index == event_index) {
            return *routine;
        }
        let routine = pick(self.last_swing.get(&actor_id).copied());
        if self.last_swing.len() >= LAST_SWING_CAP && !self.last_swing.contains_key(&actor_id) {
            self.last_swing.clear();
        }
        self.last_swing.insert(actor_id, routine);
        self.swings.push_back((event_index, routine));
        while self.swings.len() > EVENT_LOG_CAP {
            self.swings.pop_front();
        }
        routine
    }

    /// The travel bucket for one melee start: classified on first sight and replayed thereafter, so
    /// `swing_routine_for` cannot be handed two different answers for the same swing.
    pub fn for_event(
        &mut self,
        event_index: u64,
        classify: impl FnOnce() -> actor_state::Direction,
    ) -> actor_state::Direction {
        if let Some((_, direction)) = self
            .answered
            .iter()
            .find(|(index, _)| *index == event_index)
        {
            return *direction;
        }
        let direction = classify();
        self.answered.push_back((event_index, direction));
        while self.answered.len() > EVENT_LOG_CAP {
            self.answered.pop_front();
        }
        direction
    }
}

/// The travel bucket both consumers of a BATTLE2 melee start must agree on: memoised per EventLog
/// index, and logged with its inputs on the one frame it is classified (a per-consumer line would let
/// two different answers look like one swing).
pub fn melee_travel_for_event(
    memo: &mut MeleeTravel,
    motion: &crate::combat_stance::EntityMotion,
    event_index: u64,
    attacker_id: u32,
    victim_id: Option<u32>,
) -> actor_state::Direction {
    memo.for_event(event_index, || {
        let direction = swing_travel_direction(motion, attacker_id, victim_id);
        let samples = (motion.sample(attacker_id), victim_id.and_then(|id| motion.sample(id)));
        if let (Some(attacker), Some(victim)) = samples {
            tracing::debug!(target: "combat", "COMBAT_TRAVEL actor={} event={} vel=({:.2},{:.2}) bearing=({:.2},{:.2}) bucket={:?}",
                attacker_id,
                event_index,
                attacker.smooth_vx,
                attacker.smooth_vz,
                victim.last_pos.x - attacker.last_pos.x,
                victim.last_pos.z - attacker.last_pos.z,
                direction,
            );
        }
        direction
    })
}

/// How an attacker is travelling relative to the thing it attacks. Both consumers reach it through
/// [`melee_travel_for_event`], so it reads motion samples only: `MotionSample::last_pos` is where that
/// entity was rendered, which is what its smoothed velocity moved along. An attacker or victim with no
/// sample answers `Direction::None`, leaving the limb's standing routine.
pub fn swing_travel_direction(
    motion: &crate::combat_stance::EntityMotion,
    attacker_id: u32,
    victim_id: Option<u32>,
) -> actor_state::Direction {
    let (Some(attacker), Some(victim)) = (
        motion.sample(attacker_id),
        victim_id.and_then(|id| motion.sample(id)),
    ) else {
        return actor_state::Direction::None;
    };
    actor_state::movement_direction_toward(
        attacker.smooth_vx,
        attacker.smooth_vz,
        victim.last_pos.x - attacker.last_pos.x,
        victim.last_pos.z - attacker.last_pos.z,
    )
}
// vendor/server/src/map/enums/four_cc.h — BasicAttack's FourCC is "atk0", the self-targeted
// voice routine research/xim Actor.kt displayAutoAttack enqueues alongside the swing.
#[cfg(not(target_arch = "wasm32"))]
const MELEE_VOICE_ROUTINE: [u8; 4] = *b"atk0";

/// KULUU_COMBAT_LOG=1 - live trace of which BATTLE2 results reach the
/// render, what gets armed on the attacker, whether the DamageCallback fires and where the
/// victim's reaction routine resolves. Read-only; no state, no behaviour change (same pattern
/// as KULUU_MOTION_LOG).
#[cfg(not(target_arch = "wasm32"))]
fn combat_log_enabled() -> bool {
    static ONCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    crate::env_flags::env_flag(&ONCE, "KULUU_COMBAT_LOG")
}

/// Printable form of a FourCC for COMBAT_ log lines.
#[cfg(not(target_arch = "wasm32"))]
fn fourcc(name: [u8; 4]) -> String {
    ffxi_dat::datid::DatId::from_name(&name).as_str()
}

// A basic attack's routines live in the attacker's own battle/equipment dirs and the global effect
// dir, keyed by the swing animation rather than by a DAT file id, which is why the category is
// dispatched here rather than through `action_dat_file_id`. BATTLE2 cmd_arg does carry a FourCC —
// vendor/server/src/map/action/action.cpp action_t::normalize normalize() sets actionid = FourCC::BasicAttack —
// but it is the same constant for every swing, so it selects nothing.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_melee_action_started(
    mut q_scheds: Query<&mut ActiveSchedulers>,
    events: Res<crate::snapshot::EventLog>,
    tracked: Res<crate::scene::TrackedEntities>,
    motion: Res<crate::combat_stance::EntityMotion>,
    mut melee_travel: ResMut<MeleeTravel>,
    q_children: Query<&Children>,
    q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    q_look: Query<&crate::components::LookComp>,
    root: Res<ActionDatRoot>,
    dll: Option<Res<ActionMainDll>>,
    global: Option<Res<GlobalEffectDir>>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
    time: Res<Time>,
    mut follow_ups: ResMut<follow_up_swing::FollowUpSwings>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    for (event_index, ev) in events.recent_with_index().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::ActionStarted {
            actor_id,
            action_kind,
            target_id,
            result,
            outcome,
            ..
        } = *ev
        else {
            continue;
        };
        let outcome = outcome
            .map(|(info, hit_distortion, knockback)| {
                ffxi_proto::melee::ResultOutcome::from_wire(info, hit_distortion, knockback)
            })
            .unwrap_or_default();
        tracing::debug!(target: "combat", "COMBAT_ACT kind={} actor={} target={:?} result={:?} outcome={:?}",
                action_kind, actor_id, target_id, result, outcome);
        if action_kind != ffxi_proto::melee::CATEGORY_BASIC_ATTACK {
            continue;
        }
        let Some(&actor_entity) = tracked.by_id.get(&actor_id) else {
            tracing::debug!(target: "combat", "COMBAT_DROP actor={} not-tracked", actor_id);
            continue;
        };
        let Some(actor_routines) = actor_render_routines(actor_entity, &q_children, &q_render)
        else {
            tracing::debug!(target: "combat", "COMBAT_DROP actor={} no-actor-routines", actor_id);
            continue;
        };
        let mut lookup = RoutineLookup::new().with_actor(actor_routines);
        if let Some(g) = global.as_ref() {
            lookup = lookup.with_dat(&g.schedulers);
        }
        let raw_result = result;
        let result = raw_result.and_then(|(resolution, animation)| {
            Some((
                ffxi_proto::melee::ActionResolution::from_wire(resolution)?,
                ffxi_proto::melee::AttackAnimation::from_wire(animation)?,
            ))
        });
        if result.is_none() {
            tracing::debug!(target: "combat", "COMBAT_DROP actor={} result-none raw={:?}",
                actor_id, raw_result);
        }
        let resolution = result.map(|(r, _)| r);
        // A travelling attacker swings the direction-of-travel routine when its own model carries it
        // (research/xim Actor.kt onAttackMainHand). A routine this model does not ship asks for a
        // resource that is not there, and retail answers that by doing nothing; falling through to
        // `ati0` keeps the swing's sounds and damage callback rather than inventing an animation SE
        // never authored for this weapon.
        let travel =
            melee_travel_for_event(&mut melee_travel, &motion, event_index, actor_id, target_id);
        let swing_seed = event_index;
        let swing = result
            .map(|(_, animation)| {
                melee_travel.swing_for_event(event_index, actor_id, |last| {
                    swing_routine_for(animation, travel, swing_seed, last, &|r| {
                        lookup.get(&r).is_some()
                    })
                })
            })
            .unwrap_or(*b"ati0");
        // The voice routine starts once per round, with its first swing.
        let merged: &[[u8; 4]] = if follow_ups.is_follow_up(event_index) {
            &[swing]
        } else {
            &[MELEE_VOICE_ROUTINE, swing]
        };
        let offhand_context = resolved_offhand_context(
            lookup.get(&swing).map(|routine| routine.name),
            q_look.get(actor_entity).ok().map(|look| &look.0),
            root.0.as_deref(),
            dll.as_ref().and_then(|dll| dll.0.as_deref()),
        );
        let speed = follow_up_swing::round_swing_speed(
            follow_ups.in_multi_swing_round(actor_id, event_index),
        );
        if let Some(swing_only) = ActiveScheduler::effects_only(&lookup, &swing) {
            let swing_secs = follow_up_swing::swing_duration_secs(swing_only.end_frame(), speed);
            follow_ups.swing_armed(actor_id, time.elapsed_secs() + swing_secs);
        }
        let Some(active) = ActiveScheduler::effects_only_merged(&lookup, merged)
            .map(|active| active.at_speed(speed))
        else {
            tracing::debug!(target: "combat", "COMBAT_DROP actor={} merged-none swing={}",
                    actor_id,
                    fourcc(swing));
            continue;
        };
        let armed_by = active.name();
        let victim = target_id.and_then(|id| tracked.by_id.get(&id).copied());
        enqueue_routine(&mut commands, actor_entity, active.with_target(victim));
        let mut entity = commands.entity(actor_entity);
        entity.try_insert(ActionTarget(victim));
        match resolution {
            Some(resolution) => {
                entity.try_insert(PendingHitReaction {
                    resolution,
                    outcome,
                    offhand_context,
                    armed_by,
                });
            }
            None => {
                entity.remove::<PendingHitReaction>();
            }
        }
        if resolution.is_some() {
            // The log names the seed because both consumers of one melee start key their swing selection to
            // it: without it the pose pass's drawn variant could not be checked against these sound lines.
            tracing::debug!(
                target: "combat",
                "COMBAT_ARM actor={} target={:?} outcome={:?} swing={} travel={:?} swing_seed={} armed_by={} offhand={:?}",
                actor_id,
                victim,
                outcome,
                fourcc(swing),
                travel,
                swing_seed,
                fourcc(armed_by),
                offhand_context);
        }
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_scheds, &mut commands);
}

/// Latch the victim's death path on its render-actor child (see DeadFromAction). No-op when
/// the victim has no loaded model yet - the entity hp_pct will still take over later. Only
/// caller is the native death admission system.
#[cfg(not(target_arch = "wasm32"))]
fn latch_dead_from_action(
    victim: Option<Entity>,
    q_children: &Query<&Children>,
    q_render: &Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    commands: &mut Commands,
) {
    let Some(victim) = victim else { return };
    let Ok(children) = q_children.get(victim) else {
        return;
    };
    let mut latched = false;
    for &child in children {
        if q_render.get(child).is_ok() {
            commands.entity(child).insert(DeadFromAction::default());
            latched = true;
        }
    }
    if latched {
        tracing::debug!(target: "combat", "COMBAT_DEAD_LATCH victim={}", victim.index());
    }
}

/// The spark routines a killing blow keeps once the flinch is dropped: `damg` links `chit`.
fn killing_blow_spark_routines(selected: &[[u8; 4]]) -> Vec<[u8; 4]> {
    selected
        .iter()
        .filter(|routine| *routine == b"damg")
        .map(|_| *b"chit")
        .collect()
}

// The frame the damage callback fires: run whatever ROM/0/0.DAT's `dam0` switch selects for this
// result on the VICTIM with target = attacker (the victim's own damg shadows the global one and
// links chit back onto the attacker, whose ef h sparks land on the victim again), plus crtl's
// spark on the ATTACKER for a crit.
#[cfg(not(target_arch = "wasm32"))]
fn fire_hit_reaction(
    attacker: Entity,
    victim: Entity,
    ctx: &HitContext,
    q_children: &Query<&Children>,
    q_render: &Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    q_active: &mut Query<&mut ActiveSchedulers>,
    pending_inserts: &mut HashMap<Entity, Vec<ActiveScheduler>>,
    global: Option<&GlobalEffectDir>,
    commands: &mut Commands,
    death_path_started: bool,
) {
    let Some(victim_routines) = actor_render_routines(victim, q_children, q_render) else {
        return;
    };
    let mut lookup = RoutineLookup::new().with_actor(victim_routines);
    if let Some(g) = global {
        lookup = lookup.with_dat(&g.schedulers);
    }
    if death_path_started {
        // The victim's death path is already running (DeadFromAction latched + snapshot hp 0):
        // the corpse is collapsing, so a late DamageCallback must not pull it back up for its
        // flinch frames. The attacker-side crtl spark below still fires.
        tracing::debug!(target: "combat", "COMBAT_RX_SKIP victim={} death path already running — no flinch over the corpse",
                victim.index());
        // The reference still draws the hit spark on the killing blow, so the attacker-side
        // `chit` that `damg` links runs without the victim's flinch routine.
        for routine in &killing_blow_spark_routines(&evaluate_switch(
            &lookup,
            b"dam0",
            ctx,
            UnknownFieldPolicy::Random,
        )) {
            run_routine_on(
                attacker,
                routine,
                Some(victim),
                q_children,
                q_render,
                q_active,
                pending_inserts,
                global,
                commands,
            );
        }
    } else {
        for routine in &evaluate_switch(&lookup, b"dam0", ctx, UnknownFieldPolicy::Random) {
            tracing::debug!(target: "combat", "COMBAT_RX victim={} res={} info=0x{:X} routine={} found={}",
                    victim.index(),
                    ctx.resolution,
                    ctx.info,
                    fourcc(*routine),
                    lookup.get(routine).is_some());
            run_routine_on(
                victim,
                routine,
                Some(attacker),
                q_children,
                q_render,
                q_active,
                pending_inserts,
                global,
                commands,
            );
        }
    }
    // `crtl` is a SubRoutine of `dada`, so retail runs it under the swing's ATTACKER-side
    // context (target = victim): its g14*/g29* spark defs are TargetActor-attached and land
    // on the struck actor only when the spark's target IS the victim.
    if ctx.info & ffxi_proto::melee::INFO_CRITICAL_HIT as u32 != 0 {
        for routine in evaluate_switch(&lookup, b"crtl", ctx, UnknownFieldPolicy::Match) {
            tracing::debug!(target: "combat", "COMBAT_RX_CRIT attacker={} routine={}",
                    attacker.index(), fourcc(routine));
            run_routine_on(
                attacker,
                &routine,
                Some(victim),
                q_children,
                q_render,
                q_active,
                pending_inserts,
                global,
                commands,
            );
        }
    }
}

// research/xim EffectRoutineInstance.kt handleDamageCallbackRoutine — the 0x2B stage is where retail hands control
// to the damage callback. That is the frame the victim's reaction routine starts, so the flinch
// and impact SE line up with the swing instead of with packet arrival.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_damage_callback_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_pending: Query<(&PendingHitReaction, &ActionTarget, &WorldEntity)>,
    q_children: Query<&Children>,
    q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    q_dead_latch: Query<Option<&DeadFromAction>>,
    state: Res<crate::snapshot::SceneState>,
    mut q_active: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    global: Option<Res<GlobalEffectDir>>,
    mut commands: Commands,
) {
    for ev in events.read() {
        let stage = &ev.stage.stage;
        if !(stage.kind == StageKind::DamageCallback
            || matches!(
                stage.kind,
                StageKind::SubRoutine | StageKind::BlockingSubRoutine
            ) && stage.id == DADA_IMPACT_MARKER)
        {
            continue;
        }
        let Ok((pending, target, world)) = q_pending.get(ev.actor) else {
            tracing::debug!(target: "combat", "COMBAT_CB actor={} sched={} no-pending",
                    ev.actor.index(),
                    fourcc(ev.scheduler));
            continue;
        };
        if pending.armed_by != ev.scheduler {
            tracing::debug!(target: "combat", "COMBAT_CB actor={} sched={} armed_by={} mismatch",
                    ev.actor.index(),
                    fourcc(ev.scheduler),
                    fourcc(pending.armed_by));
            continue;
        }
        commands.entity(ev.actor).remove::<PendingHitReaction>();
        let Some(victim) = target.0 else {
            tracing::debug!(target: "combat", "COMBAT_CB actor={} no-victim", ev.actor.index());
            continue;
        };
        let death_path_started = q_children.get(victim).is_ok_and(|children| {
            children.iter().any(|child| {
                q_dead_latch.get(child).ok().flatten().is_some()
                    && q_render.get(child).ok().is_some_and(|render| {
                        state
                            .snapshot
                            .entities
                            .iter()
                            .any(|e| e.id == render.world_id && e.hp_pct == Some(0))
                    })
            })
        });
        fire_hit_reaction(
            ev.actor,
            victim,
            &HitContext::from_pending(pending, world.id),
            &q_children,
            &q_render,
            &mut q_active,
            &mut pending_inserts,
            global.as_deref(),
            &mut commands,
            death_path_started,
        );
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_active, &mut commands);
}

// research/xim EffectRoutineParser.kt parseSection2 + EffectRoutineInstance.kt createChild newSequences — a 0x09 link
// runs its child ON the primary target, under a context flipped by `cloneWithOverrideTarget`:
// the parent becomes the child's target. Resource lookup follows that flip
// (EffectRoutineInstance.kt appendChildSequences,592-604 searchAssociatedDir), which is the only reason the
// melee hit chain resolves at all — the victim's `damg` links `chit` back onto the ATTACKER, so
// `ef h` is found in the attacker's equipped-weapon DAT and its `hit1` sparks, being
// AttachType::TargetActor, land on the victim again.
// Returns (entity the child runs on, the child's flipped target). A routine with no target of
// its own keeps its child where it is and never flips a context onto itself.
pub fn target_link_context(actor: Entity, target: Option<Entity>) -> (Entity, Option<Entity>) {
    match target {
        Some(t) if t != actor => (t, Some(actor)),
        _ => (actor, None),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_target_routine_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_target: Query<&ActionTarget>,
    q_children: Query<&Children>,
    q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    mut q_active: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    global: Option<Res<GlobalEffectDir>>,
    trace: Option<Res<VfxTrace>>,
    mut commands: Commands,
) {
    let tracing = trace.is_some_and(|t| t.0);
    for ev in events.read() {
        if ev.stage.stage.kind != StageKind::SubRoutineOnTarget {
            continue;
        }
        let (host, flipped_target) =
            target_link_context(ev.actor, q_target.get(ev.actor).ok().and_then(|t| t.0));
        match run_routine_on(
            host,
            &ev.stage.stage.id,
            flipped_target,
            &q_children,
            &q_render,
            &mut q_active,
            &mut pending_inserts,
            global.as_deref(),
            &mut commands,
        ) {
            Some(summary) => {
                if tracing {
                    info!(
                        "animationtest trace: target-link `{}` on actor {:#X}: {}",
                        fourcc(ev.stage.stage.id),
                        host.to_bits(),
                        summary
                    );
                }
            }
            None => {
                if tracing {
                    info!(
                        "animationtest trace: target-link `{}` UNRESOLVED for actor {:#X}",
                        fourcc(ev.stage.stage.id),
                        host.to_bits()
                    );
                }
            }
        }
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_active, &mut commands);
}

#[cfg(not(target_arch = "wasm32"))]
fn run_routine_on(
    entity: Entity,
    routine: &[u8; 4],
    flipped_target: Option<Entity>,
    q_children: &Query<&Children>,
    q_render: &Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    q_active: &mut Query<&mut ActiveSchedulers>,
    pending_inserts: &mut HashMap<Entity, Vec<ActiveScheduler>>,
    global: Option<&GlobalEffectDir>,
    commands: &mut Commands,
) -> Option<String> {
    let routines = actor_render_routines(entity, q_children, q_render)?;
    let mut lookup = RoutineLookup::new().with_actor(routines);
    if let Some(g) = global {
        lookup = lookup.with_dat(&g.schedulers);
    }
    let active = ActiveScheduler::from_routine(&lookup, routine)?;
    let summary = stage_summary(&active);
    match q_active.get_mut(entity) {
        Ok(mut scheds) => scheds.push(active.with_target(flipped_target)),
        Err(_) => pending_inserts
            .entry(entity)
            .or_default()
            .push(active.with_target(flipped_target)),
    }
    // ActionTarget stays a single entity-level component: first writer wins, stripped
    // when the last routine finishes. Retail's per-sequence target context
    // (research/xim EffectRoutineInstance.kt cloneWithOverrideTarget) is a known
    // simplification here.
    commands
        .entity(entity)
        .try_insert(ActionTarget(flipped_target));
    Some(summary)
}

// The VFX-relevant stages of a resolved routine (the kuluu animation_test_scene box's trace):
// particle generator names plus their sound/flinch companions.
#[cfg(not(target_arch = "wasm32"))]
pub fn stage_summary(active: &ActiveScheduler) -> String {
    let mut parts = Vec::new();
    for t in &active.stages {
        match t.stage.kind {
            StageKind::Particle => parts.push(fourcc(t.stage.id)),
            StageKind::SoundOnCaster | StageKind::SoundOnTarget => {
                parts.push(format!("sfx {}", fourcc(t.stage.id)))
            }
            StageKind::FlinchOnCaster | StageKind::FlinchOnTarget => parts.push("flinch".into()),
            _ => {}
        }
    }
    if parts.is_empty() {
        "no particle/sound/flinch stages".to_string()
    } else {
        parts.join(", ")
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

// Belt-and-braces stop for the case retail's 0x2D StopParticle stages cannot reach: an
// interrupted cast never runs the spell DAT's `main`. Only a cast that was OBSERVED posing and
// then stopped counts as ended — see CastRoutine::posed.
#[cfg(not(target_arch = "wasm32"))]
pub fn stop_cast_effects_when_cast_ends(
    mut q_cast: Query<(Entity, &mut CastRoutine, &Children)>,
    q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    mut sim: ResMut<crate::particle_sim::ParticleSimulator>,
    mut commands: Commands,
) {
    for (entity, mut cast, children) in &mut q_cast {
        let Some(actor) = children.iter().find_map(|c| q_render.get(c).ok()) else {
            continue;
        };
        if actor.cast_posing() {
            cast.posed = true;
            continue;
        }
        if !cast.posed {
            continue;
        }
        sim.stop_routine(entity, cast.routine);
        commands.entity(entity).remove::<CastRoutine>();
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_stop_particle_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    mut sim: ResMut<crate::particle_sim::ParticleSimulator>,
) {
    for (ev, message) in events.read_with_id() {
        if ev.stage.stage.kind != StageKind::StopParticle {
            continue;
        }
        sim.stop_generator_before(ev.actor, ev.stage.stage.id, message.id);
    }
}

// 0x1E ParticleDampen: emission stops and the already-live particles are force-expired at
// once (research/xim EffectRoutineInstance.kt handleParticleEffectDampen).
#[cfg(not(target_arch = "wasm32"))]
// The haze field a 0x22 element armed is part of the same effect as its particles: the stage names
// `(actor, generator id)`, and both halves answer to it. Stop stages deliberately leave fields alone,
// as they leave live particles to play out; only dampen force-expires them.
pub fn dispatch_particle_dampen_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    mut sim: ResMut<crate::particle_sim::ParticleSimulator>,
    mut distortion: ResMut<crate::distortion_pass::ActiveDistortion>,
) {
    for (ev, message) in events.read_with_id() {
        if ev.stage.stage.kind != StageKind::ParticleDampen {
            continue;
        }
        sim.dampen_generator_before(ev.actor, ev.stage.stage.id, message.id);
        distortion.dampen_owned_by(ev.actor, ev.stage.stage.id);
    }
}

// 0x19 SpellEffect: the spell animation index resolves to the effect DAT at the spell
// file-table offset plus the index; its `main` routine runs on the actor as a child
// sequence (research/xim EffectRoutineInstance.kt handleSpellEffect). The shipped DATs
// carry it only in the summon deploy/pop routines, which no trigger fires yet.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_spell_effect_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_id: Query<&crate::components::WorldEntity>,
    q_target: Query<&ActionTarget>,
    mut cache: ResMut<ActionDatCache>,
) {
    for ev in events.read() {
        let Some(spell_index) = ev.stage.stage.spell_effect else {
            continue;
        };
        let Some(world) = q_id.get(ev.actor).ok() else {
            continue;
        };
        let target_id = q_target
            .get(ev.actor)
            .ok()
            .and_then(|t| t.0)
            .and_then(|target| q_id.get(target).ok())
            .map(|world| world.id)
            .unwrap_or(0);
        cache.defer(
            ffxi_vocab::action_anim::SPELL_FILE_TABLE_OFFSET + spell_index,
            PendingActionDispatch::Routine {
                actor_id: world.id,
                target_id,
                routine: *b"main",
                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                cutscene_actor: None,
                fit_motion: false,
            },
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_entity_emoted(
    events: Res<crate::snapshot::EventLog>,
    tracked: Res<crate::scene::TrackedEntities>,
    q_look: Query<&crate::components::LookComp>,
    q_children: Query<&Children>,
    mut q_actors: Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
    dll: Option<Res<ActionMainDll>>,
    mut cache: ResMut<ActionDatCache>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
    mut last_seen: Local<u64>,
) {
    use ffxi_proto::map::emote;

    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::EntityEmoted {
            actor_id,
            target_id,
            emote_id,
            param,
            mode,
            event_actor,
        } = *ev
        else {
            continue;
        };
        if mode == emote::mode::TEXT {
            continue;
        }
        // Job emotes (MesNum 74..=95) live in a separate per-job file range
        // not yet mapped (bead kuluu-d4u retail_unknowns) — text only for now.
        if (emote::JOB_MESNUM_BASE..=emote::JOB_MESNUM_MAX).contains(&emote_id) {
            continue;
        }
        let actor_entity = tracked.by_id.get(&actor_id).copied();
        let main_weapon = actor_entity
            .and_then(|entity| main_weapon_motion_index(entity, &q_look, &q_children, &q_actors));
        let Some((file_offset, routine)) =
            ffxi_vocab::emote_anim::emote_routine_with_weapon(emote_id, param, main_weapon)
        else {
            continue;
        };
        // An event emote's ANIMWAIT holds until this end report. A routine that
        // cannot run reports at once, so the event does not wait out its deadline.
        let report_now = |motion_done: &mut MessageWriter<CutsceneMotionDone>| {
            if let Some(actor) = event_actor {
                motion_done.write(CutsceneMotionDone {
                    actor,
                    key: routine,
                });
            }
        };
        let Some(actor_entity) = actor_entity else {
            report_now(&mut motion_done);
            continue;
        };
        let race = q_look.get(actor_entity).ok().and_then(|l| look_race(&l.0));

        if let Some(race) = race {
            let base = dll
                .as_ref()
                .and_then(|d| d.0.as_deref())
                .and_then(|d| d.base_emote_index(race));
            if let Some(base) = base {
                let file_id = base as u32 + file_offset;
                match cache.lru.get_and_promote(file_id) {
                    Some(parsed) => {
                        if apply_routine_dispatch(
                            &parsed,
                            &routine,
                            actor_entity,
                            tracked.by_id.get(&target_id).copied(),
                            event_actor,
                            &mut q_scheds,
                            &mut pending_inserts,
                            &mut commands,
                        ) {
                            continue;
                        }
                    }
                    // The DAT-vs-local-clip decision needs the parse, so it is deferred with it.
                    None => {
                        cache.defer(
                            file_id,
                            PendingActionDispatch::Routine {
                                actor_id,
                                target_id,
                                routine,
                                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                                cutscene_actor: event_actor,
                                fit_motion: true,
                            },
                        );
                        continue;
                    }
                }
            }
        }

        // The local clip has no end the scheduler can see.
        play_local_emote_clip(&routine, actor_entity, &q_children, &mut q_actors);
        report_now(&mut motion_done);
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_scheds, &mut commands);
}

// s2c 0x029 BATTLE_MESSAGE msg_num=9 (kuluu-session battle_message_audio_event) plays the
// level-up effect on the player who leveled up. The session holds the event and its chat line
// for the reference wait (kuluu-session level_up_hold), so this plays on arrival of the event.
// ROM/13/35.DAT's `main` runs as an effect DAT —
// VFX generators plus a linked `mdam`, resolved through the same tiers spell effects use. The SFX
// half rides the same event in audio.rs.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_level_up(
    events: Res<crate::snapshot::EventLog>,
    tracked: Res<crate::scene::TrackedEntities>,
    mut cache: ResMut<ActionDatCache>,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::LevelUp { player_id } = *ev else {
            continue;
        };
        if !tracked.by_id.contains_key(&player_id) {
            continue;
        }
        cache.defer(
            LEVEL_UP_EFFECT_DAT_ID,
            PendingActionDispatch::Routine {
                actor_id: player_id,
                target_id: player_id,
                routine: *b"main",
                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                cutscene_actor: None,
                fit_motion: false,
            },
        );
    }
}

/// Armed while the kuluu animation_test_scene box runs; the dispatch funnel logs at info!
/// instead of staying silent on a miss. The box inserts and clears it.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct VfxTrace(pub bool);

// One trace line per spawned particle generator (route + timing), mirrored out of the render
// crate so the pre-server test box can show it in its on-screen panel next to stderr.
#[derive(Message, Debug, Clone)]
pub struct ParticleSpawnTrace(pub String);

/// The main-hand weapon motion index of the model under `actor_entity`, None with no weapon or no model yet.
///
/// Main-hand look model 0 is the bare hand. It still resolves to a model file whose Info names motion index 10, but
/// the reference plays the unarmed /hurray for it, seen from both an own and an observer view
/// (`docs/emote-motion-routine-observations-20261215-implement-e684-w37.json`).
#[cfg(not(target_arch = "wasm32"))]
fn main_weapon_motion_index(
    actor_entity: Entity,
    q_look: &Query<&crate::components::LookComp>,
    q_children: &Query<&Children>,
    q_actors: &Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
) -> Option<u8> {
    let Ok(crate::components::LookComp(kuluu_snapshot::EntityLook::Equipped { main, .. })) =
        q_look.get(actor_entity)
    else {
        return None;
    };
    if main & crate::look_resolver::EQUIP_SLOT_ID_MODEL_MASK == 0 {
        return None;
    }
    q_children
        .get(actor_entity)
        .ok()?
        .iter()
        .find_map(|child| q_actors.get(child).ok())
        .and_then(|actor| actor.main_weapon_motion_index())
}

// NPC casters (lua sendEmote) and PCs whose emote DAT lacks the routine:
// play the actor's own em0N clip when it has one; silent no-op
// otherwise (XIM findLocalAnimationRoutine, Actor.kt).
#[cfg(not(target_arch = "wasm32"))]
fn play_local_emote_clip(
    routine: &[u8; 4],
    actor_entity: Entity,
    q_children: &Query<&Children>,
    q_actors: &mut Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
) {
    let clip = ffxi_dat::datid::DatId::from_name(routine);
    let Ok(children) = q_children.get(actor_entity) else {
        return;
    };
    for &child in children {
        if let Ok(mut actor) = q_actors.get_mut(child) {
            actor.begin_completion_motion(
                clip,
                crate::ffxi_actor_render::CompletionMotion {
                    local_clips: &[],
                    duration_frames: 0.0,
                    max_loops: 1,
                    transition_in: crate::ffxi_actor_render::HalfFrames::ZERO,
                    transition_out: crate::ffxi_actor_render::HalfFrames::ZERO,
                    clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                },
            );
        }
    }
}

pub struct SchedulerRuntimePlugin;

impl Plugin for SchedulerRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SchedulerStageEvent>();
        app.add_message::<CutsceneMotionDone>();
        // The test box's panel mirrors these lines (kuluu animation_test_scene collect_spawn_traces).
        app.add_message::<ParticleSpawnTrace>();
        // Prediction and grounding read this on every target (combat_stance.rs
        // predict_entities_system, ground_remote_movers_system); only the native cutscene
        // systems write it.
        app.init_resource::<CutsceneActorState>();
        app.init_resource::<ExpansionEntitlement>();

        #[cfg(target_arch = "wasm32")]
        app.add_systems(
            Update,
            (
                sync_expansion_entitlement,
                tick_active_schedulers,
                dispatch_start_looping_routine_stages,
                dispatch_stop_routine_stages,
            )
                .chain(),
        );

        #[cfg(not(target_arch = "wasm32"))]
        {
            app.init_resource::<crate::particle_sim::ParticleSimulator>();
            // spawn_particle_generators and tick_particle_simulator hold this as `ResMut`, so every
            // app that schedules them owns it: a haze field is armed while the generator runs, not by
            // a lazy command. The render world gets its own copy from DistortionPassPlugin.
            app.init_resource::<crate::distortion_pass::ActiveDistortion>();
            app.init_resource::<ActionDatCache>();
            app.init_resource::<VfxTrace>();
            // The running cutscene camera route; the advance system
            // (advance_cutscene_camera_task) registers in the client's view module
            // after resolve_camera.
            app.init_resource::<CutsceneCameraTasks>();
            app.init_resource::<ActionDatRoot>();
            app.init_resource::<PendingKnockbacks>();
            app.init_resource::<MeleeTravel>();
            app.init_resource::<follow_up_swing::FollowUpSwings>();
            // The one-frame hand-off of an authored heading to the local walker. It is taken by
            // the client's movement dispatch whichever way that tick goes,
            // and reset with the other transient actor state when in-game entities despawn.
            app.init_resource::<crate::rotation_drives::SelfAuthoredHeading>();
            app.init_resource::<crate::ffxi_actor_render::SelfKnockback>();
            app.add_systems(Startup, load_global_effect_dir);
            app.add_systems(
                Update,
                follow_up_swing::release_follow_up_swings
                    .before(crate::ffxi_actor_render::dispatch_action_overlay),
            );
            // Ordered ahead of the poll so a root change landing on the same frame as an
            // in-flight dll cannot have the poll's `remove_resource::<ActionMainDllTask>`
            // applied over the freshly spawned one (Bevy applies commands per system,
            // bevy_ecs schedule/config.rs), which has no retry path.
            app.add_systems(
                Update,
                adopt_action_dat_root
                    .run_if(resource_exists_and_changed::<ActionDatRoot>)
                    .before(poll_action_main_dll),
            );
            app.add_systems(
                Update,
                (
                    sync_expansion_entitlement,
                    poll_global_effect_dir,
                    poll_action_main_dll,
                    dispatch_action_started,
                    dispatch_cast_routine_started,
                    dispatch_melee_action_started,
                    death::dispatch_death_transitions
                        .before(crate::ffxi_actor_render::tick_live_ffxi_actors),
                    dispatch_entity_emoted,
                    dispatch_level_up,
                    dispatch_cutscene_motion,
                    poll_action_dat_tasks,
                )
                    .chain()
                    // The overlay and this chain both drain EventLog with private cursors; the
                    // overlay's "no routine for this action" branch clears the looping action
                    // (ffxi_actor_render.rs dispatch_action_overlay), so it runs before a
                    // completion routine's Motion stage begins here.
                    .after(crate::ffxi_actor_render::dispatch_action_overlay)
                    // Bevy chains tuples of at most 20 systems (bevy_ecs schedule/config.rs,
                    // IntoScheduleConfigs tuple impls), so the inserters and the stage
                    // consumers are two chained halves pinned together: every inserter runs
                    // before tick_active_schedulers, which keeps a routine's frame-0 stages
                    // firing on the frame it is inserted.
                    .before(tick_active_schedulers),
            );
            app.add_systems(
                Update,
                (
                    // Chained after the inserter half so every stage is consumed the same
                    // frame it is written. StopRoutine removal runs right after the tick that
                    // emits its StopRoutine stage (ffxi-dat/src/scheduler.rs StageKind).
                    tick_active_schedulers.after(crate::ffxi_actor_render::tick_live_ffxi_actors),
                    (
                        dispatch_start_looping_routine_stages,
                        dispatch_stop_routine_stages,
                    )
                        .chain(),
                    crate::particle_sim::spawn_actor_auto_run_particles,
                    crate::particle_sim::spawn_particle_generators,
                    dispatch_stop_particle_stages,
                    dispatch_particle_dampen_stages,
                    dispatch_spell_effect_stages,
                    crate::particle_sim::stop_generators_for_despawned_owners,
                    crate::particle_sim::track_attached_origins,
                    crate::particle_sim::tick_particle_simulator,
                    crate::particle_sim::sync_particle_meshes,
                    dispatch_sound_stages,
                    dispatch_motion_stages,
                    dispatch_flinch_stages,
                    collect_knockback_hits,
                    dispatch_knockback_stages,
                    tick_knockbacks,
                    (dispatch_damage_callback_stages, settle_dead_from_action).chain(),
                    dispatch_target_routine_stages,
                )
                    .chain(),
            );
            // The actor's own authored motion, stored as it is fired. Animation mode first: it selects the
            // family every later id in that routine resolves against, then come the orientation hold and
            // the queued turn and rotation drive each actor collects — none of these integrates anything
            // per frame, which is what the block below does. A tuple of its own because Bevy chains at
            // most 20 systems into one (`bevy_ecs schedule/config.rs` IntoScheduleConfigs impls), and this
            // schedule's consumer chain was already at that ceiling.
            app.add_systems(
                Update,
                (
                    dispatch_animation_mode_stages,
                    hold_orientations_from_stages,
                    spawn_actor_rotation_drives,
                    queue_turns_from_stages,
                )
                    .chain()
                    .after(dispatch_target_routine_stages),
            );
            // The authored-facing integrators, and the control order they run in.
            //
            // Retail's own walker/drive order is unread in this build (the stage handlers say what each
            // task stores, not which lands last per frame), so the order below is this project's explicit
            // policy rather than a reconstructed retail sequence — and it is pinned here because the
            // alternative is whatever Bevy happens to schedule first:
            //   1. the airborne gate before anything that consults it (a knock-back blocks a queued turn);
            //   2. a drive's angle over a queued turn's, since a running ActorRotation task owns the
            //      actor's orientation record while it lives and a turn cannot claim facing underneath it;
            //   3. everything after the prediction/grounding pass, so an authored heading is not clobbered
            //      by the wire copy in the same frame;
            //   4. all of it inside Update, which Bevy runs after FixedUpdate (`bevy_app main_schedule.rs`
            //      `Default for MainScheduleOrder`), and the local walker lives in FixedUpdate: an authored
            //      heading published this frame is taken by the walker's next tick, where any travel the
            //      player is doing re-aims over it. That is what makes the hand-off self-clearing — see
            //      `crate::rotation_drives::SelfAuthoredHeading`.
            // The colour tasks follow the stage dispatch of the same frame. The actor fade
            // composition runs after them, so a stage and its first draw share a frame.
            app.add_systems(
                Update,
                (
                    routine_colour::dispatch_routine_colour_stages,
                    routine_colour::tick_routine_colour,
                    routine_colour::clear_revived_routine_colour,
                )
                    .chain()
                    .in_set(RoutineColourSystems)
                    .after(tick_active_schedulers),
            );
            app.add_systems(
                Update,
                (
                    sync_actor_airborne,
                    step_pending_turns,
                    tick_actor_rotation_drives,
                )
                    .chain()
                    .after(crate::combat_stance::predict_entities_system)
                    .after(crate::combat_stance::ground_remote_movers_system)
                    .after(hold_orientations_from_stages)
                    .after(spawn_actor_rotation_drives)
                    .after(queue_turns_from_stages),
            );
            app.add_systems(
                Update,
                (
                    apply_cutscene_actor_cues,
                    close_opened_objects,
                    release_cutscene_actors,
                )
                    .chain()
                    // An event routine whose cue arrived with the end must be in place before
                    // the end decides what to remove.
                    .after(poll_action_dat_tasks)
                    .after(crate::combat_stance::predict_entities_system)
                    .after(crate::combat_stance::ground_remote_movers_system),
            );
            app.add_systems(
                Update,
                stop_cast_effects_when_cast_ends
                    .after(crate::ffxi_actor_render::tick_live_ffxi_actors),
            );
            app.add_systems(Last, trace_actor_yaw);
        }
    }
}

/// Read-only readback: with `KULUU_TRACE_YAW=<server id>` set, logs that actor's drawn yaw each frame.
#[cfg(not(target_arch = "wasm32"))]
fn trace_actor_yaw(
    tracked: Res<crate::scene::TrackedEntities>,
    q: Query<&Transform, With<WorldEntity>>,
    mut want: Local<Option<Option<u32>>>,
    mut last: Local<Option<f32>>,
) {
    let id = *want.get_or_insert_with(|| {
        std::env::var("KULUU_TRACE_YAW")
            .ok()
            .and_then(|v| v.parse().ok())
    });
    let Some(id) = id else { return };
    let Some(&entity) = tracked.by_id.get(&id) else {
        return;
    };
    let Ok(t) = q.get(entity) else { return };
    let (yaw, _, _) = t.rotation.to_euler(EulerRot::YXZ);
    if *last != Some(yaw) {
        *last = Some(yaw);
        tracing::info!(target: "yaw_trace", id, yaw, x = t.translation.x, z = t.translation.z, "actor yaw");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::scheduler::{SchedulerStage, StageKind};

    #[test]
    fn relation_exemption_follows_the_routine_instance() {
        let sched = Scheduler {
            name: *b"hit2",
            stages: Vec::new(),
        };
        let plain = ActiveScheduler::from_scheduler(&sched);
        let exempt = ActiveScheduler::from_scheduler(&sched).relation_exempt(true);
        let mut running = ActiveSchedulers::one(plain);
        running.push(exempt);
        let (plain_id, exempt_id) = (running.routines[0].instance, running.routines[1].instance);
        assert!(!running.routine_relation_exempt(plain_id));
        assert!(running.routine_relation_exempt(exempt_id));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn ext_scheduler_event_file_outranks_an_owned_routine() {
        assert!(!ext_scheduler_tries_owned_first(Some(
            ExtSchedulerMotion::Event(32_512)
        )));
        assert!(ext_scheduler_tries_owned_first(Some(
            ExtSchedulerMotion::Tpc {
                a: 32_732,
                b_set: 0,
                b_clear: 0,
            }
        )));
        assert!(ext_scheduler_tries_owned_first(None));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn persisted_ignore_knockback_self_follows_its_feature() {
        let settings = crate::graphics_settings::GraphicsSettings {
            ignore_knockback_self: true,
            ..Default::default()
        };
        assert_eq!(
            self_knockback_travels(&settings),
            !cfg!(feature = "enhanced-ignore-knockback-self")
        );
        assert!(self_knockback_travels(
            &crate::graphics_settings::GraphicsSettings::default()
        ));
    }

    /// A look-at must send the actor's +X forward along the offset to its
    /// target, on the same basis every other heading in the renderer uses.
    #[test]
    fn look_at_rotation_faces_the_offset() {
        for (dx, dz) in [
            (1.0, 0.0),
            (0.0, 1.0),
            (-1.0, 0.0),
            (0.0, -1.0),
            (0.6, -0.8),
        ] {
            let forward = look_at_rotation(dx, dz) * Vec3::X;
            let want = Vec3::new(dx, 0.0, dz).normalize();
            assert!(
                (forward - want).length() < 1e-5,
                "offset ({dx}, {dz}): forward {forward:?}, want {want:?}"
            );
        }
        let quarter = (EVENT_HEADING_UNITS / 4.0) as i32;
        let a = event_heading_to_quat(quarter) * Vec3::X;
        let b = look_at_rotation(0.0, 1.0) * Vec3::X;
        assert!((a - b).length() < 1e-4, "{a:?} vs {b:?}");
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn event_coordinates_and_heading_convert_to_bevy_space() {
        // Event y is height; Bevy's up axis is -native-y (scene.rs ffxi_to_bevy
        // convention) like every other placed asset.
        assert_eq!(event_to_world(2000, -500, 400), Vec3::new(2.0, 0.5, -0.4));
        // A quarter circle of event heading steps is a quarter Bevy yaw, signed the way
        // scene.rs's wire-heading convention (heading_to_quat) signs it.
        let q = event_heading_to_quat(1024);
        assert_eq!(
            q,
            Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
            "-TAU * 1024 / 4096 rounds to exactly -FRAC_PI_2 in f32; angle_between's dot of two identical quaternions rounds just under 1.0 and reports about 7e-4 radians for zero rotation"
        );
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn cutscene_actor_server_id_resolves_local_player_and_entities() {
        assert_eq!(
            cutscene_actor_server_id(None, kuluu_snapshot::CutsceneActor::LocalPlayer),
            None
        );
        assert_eq!(
            cutscene_actor_server_id(Some(7), kuluu_snapshot::CutsceneActor::LocalPlayer),
            Some(7)
        );
        assert_eq!(
            cutscene_actor_server_id(
                None,
                kuluu_snapshot::CutsceneActor::Entity {
                    server_id: 0x010E_6001
                }
            ),
            Some(0x010E_6001)
        );
    }

    // Whirl Claws (mob skill 259) arrives as category 11 with animation 3 and keys the banded
    // mob-skill base. A category 13 pet skill with the same animation keys the pet-skill base.
    #[test]
    fn mob_skill_categories_key_the_effect_dat_by_animation() {
        assert_eq!(
            action_dat_file_id(259, Some(3), 11, None, None),
            Some(0x0F3C + 3)
        );
        assert_eq!(
            action_dat_file_id(259, Some(3), 13, None, None),
            Some(0xC0EF + 3)
        );
        assert_eq!(
            action_dat_file_id(259, None, 11, None, None),
            None,
            "a result-less body carries no animation index and resolves to nothing"
        );
    }

    // An actor without a skeleton skips the per-race table and keys the shared base by the
    // result animation, without the FFXiMain.dll race table.
    #[test]
    fn a_non_skeleton_weapon_skill_finish_keys_the_shared_base_by_animation() {
        const SKILL: u8 = ffxi_proto::melee::CATEGORY_SKILL_FINISH;
        assert_eq!(
            action_dat_file_id(16, Some(31), SKILL, None, None),
            Some(0xD48 + 31)
        );
        assert_eq!(
            action_dat_file_id(254, Some(254), SKILL, None, None),
            Some(0xD48 + 254)
        );
        assert_eq!(action_dat_file_id(16, None, SKILL, None, None), None);
        assert_eq!(
            action_dat_file_id(16, Some(31), SKILL, Some(1), None),
            None,
            "a skeleton actor still needs the per-race table"
        );
    }

    // The reference loads no weapon-skill effect for a skeleton actor whose race byte is past
    // the nine table rows, even when the table could be read.
    #[test]
    fn a_skeleton_race_past_the_table_resolves_no_weapon_skill_effect() {
        const SKILL: u8 = ffxi_proto::melee::CATEGORY_SKILL_FINISH;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            assert_eq!(action_dat_file_id(16, Some(31), SKILL, Some(9), None), None);
            return;
        };
        let Ok(dll) = ffxi_dat::main_dll::MainDll::load(root.root()) else {
            return;
        };
        assert_eq!(
            action_dat_file_id(16, Some(31), SKILL, Some(9), Some(&dll)),
            None
        );
        assert_eq!(
            action_dat_file_id(16, Some(31), SKILL, Some(0x30), Some(&dll)),
            None
        );
        assert!(action_dat_file_id(16, Some(31), SKILL, Some(8), Some(&dll)).is_some());
    }

    // A model look keeps its model id where an equipped look keeps face and race, so the race
    // byte is the model id's high byte. Doors and transports are not skeleton actors.
    #[test]
    fn skeleton_race_byte_reads_the_model_id_high_byte() {
        use kuluu_snapshot::EntityLook;
        assert_eq!(
            skeleton_race_byte(&EntityLook::Standard { modelid: 272 }),
            Some(1),
            "Huge Wasp model 0x0110"
        );
        assert_eq!(
            skeleton_race_byte(&EntityLook::Standard { modelid: 0x0A05 }),
            Some(0x0A)
        );
        assert_eq!(
            skeleton_race_byte(&EntityLook::Door {
                size: 0,
                door_id: None
            }),
            None
        );
    }

    /// The clip, loop limit and clip range of each Motion stage in a DAT's `main`, in order.
    fn main_motion_stages(
        file_id: u32,
    ) -> Vec<([u8; 4], u16, ffxi_dat::scheduler::MotionClipRange)> {
        let bytes = read_dat(file_id).expect("finish DAT is installed");
        let (schedulers, _, _) = parse_action_bytes(&bytes);
        let main = schedulers
            .iter()
            .find(|s| &s.name == b"main")
            .expect("finish DAT has a main routine");
        main.stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::Motion)
            .map(|t| (t.stage.id, t.stage.max_loops, t.stage.motion_clip_range))
            .collect()
    }

    // The reference plays e200/e201 then e220/e221, one whole loop each, for an Elvaan male
    // category 14 finish with animation 20 (docs/motion-trace-paired-observations-20261204-w33.json).
    #[test]
    fn installed_elvaan_male_dance_finish_queues_e20_then_e22_once_each() {
        use ffxi_dat::scheduler::MotionClipRange::Whole;
        const DANCE: u8 = ffxi_proto::melee::CATEGORY_DANCE_FINISH;
        const ELVAAN_M: u8 = 3;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(dll) = ffxi_dat::main_dll::MainDll::load(root.root()) else {
            return;
        };
        let file_id = action_dat_file_id(0, Some(20), DANCE, Some(ELVAAN_M), Some(&dll));
        assert_eq!(file_id, Some(58829));
        assert_eq!(
            main_motion_stages(58829),
            [(*b"e20?", 1, Whole), (*b"e22?", 1, Whole)]
        );
        assert_eq!(
            action_dat_file_id(0, Some(20), DANCE, None, Some(&dll)),
            None,
            "no actor without a skeleton is observed with this category"
        );
    }

    // The reference plays ma00/ma01 with loop limit 2 for an Elvaan male category 3 finish with
    // animation 271, from the high weapon-skill table rather than the low-table file 35034.
    #[test]
    fn installed_elvaan_male_high_weapon_skill_queues_ma0_twice() {
        use ffxi_dat::scheduler::MotionClipRange::Whole;
        const SKILL: u8 = ffxi_proto::melee::CATEGORY_SKILL_FINISH;
        const ELVAAN_M: u8 = 3;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(dll) = ffxi_dat::main_dll::MainDll::load(root.root()) else {
            return;
        };
        let file_id = action_dat_file_id(0, Some(271), SKILL, Some(ELVAAN_M), Some(&dll));
        assert_eq!(file_id, Some(61562));
        assert_eq!(main_motion_stages(61562), [(*b"ma0?", 2, Whole)]);
        assert_eq!(
            action_dat_file_id(0, Some(255), SKILL, Some(ELVAAN_M), Some(&dll)),
            Some(35018),
            "animation 255 stays on the low table"
        );
    }

    // Huge Wasp (model 272, race byte 1) finishing Wasp Sting (category 3, animation 31) plays
    // the Hume dagger Wasp Sting file 0x81CB + 31, not the shared-base file 0xD67.
    #[test]
    fn installed_huge_wasp_sting_resolves_the_hume_weapon_skill_dat() {
        const SKILL: u8 = ffxi_proto::melee::CATEGORY_SKILL_FINISH;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(dll) = ffxi_dat::main_dll::MainDll::load(root.root()) else {
            return;
        };
        let race = skeleton_race_byte(&kuluu_snapshot::EntityLook::Standard { modelid: 272 });
        let file_id = action_dat_file_id(16, Some(31), SKILL, race, Some(&dll))
            .expect("a skeleton wasp resolves an effect DAT");
        assert_eq!(file_id, 0x81CB + 31);
        let bytes = read_dat(file_id).expect("Hume Wasp Sting DAT is installed");
        let (schedulers, _, _) = parse_action_bytes(&bytes);
        assert!(schedulers.iter().any(|s| &s.name == b"main"));
    }

    /// Pet skill animations 0..=185 name installed effect DATs with a `main` routine on the
    /// pet-skill base, so a category 13 finish in that block draws its effect.
    #[test]
    fn installed_pet_skill_effects_carry_a_main_routine() {
        const PET_SKILL: u8 = ffxi_proto::melee::CATEGORY_PET_SKILL_FINISH;
        if read_dat(GLOBAL_EFFECT_DIR_FILE_ID).is_none() {
            return;
        }
        let missing: Vec<u16> = (0..=185u16)
            .filter(|&animation| {
                let file_id =
                    action_dat_file_id(0, Some(animation), PET_SKILL, None, None).unwrap();
                let Some(bytes) = read_dat(file_id) else {
                    return true;
                };
                let (schedulers, _, _) = parse_action_bytes(&bytes);
                !schedulers.iter().any(|s| &s.name == b"main")
            })
            .collect();
        assert!(
            missing.is_empty(),
            "pet animations without a main: {missing:?}"
        );
    }

    /// Every animation 1..=254 names an installed effect DAT with a `main` routine on the shared
    /// base, so the non-skeleton path draws something for each of them.
    #[test]
    fn installed_non_skeleton_weapon_skill_effects_carry_a_main_routine() {
        const SKILL: u8 = ffxi_proto::melee::CATEGORY_SKILL_FINISH;
        if read_dat(GLOBAL_EFFECT_DIR_FILE_ID).is_none() {
            return;
        }
        let missing: Vec<u16> = (1..=254u16)
            .filter(|&animation| {
                let file_id = action_dat_file_id(0, Some(animation), SKILL, None, None).unwrap();
                let Some(bytes) = read_dat(file_id) else {
                    return true;
                };
                let (schedulers, _, _) = parse_action_bytes(&bytes);
                !schedulers.iter().any(|s| &s.name == b"main")
            })
            .collect();
        assert!(missing.is_empty(), "animations without a main: {missing:?}");
    }

    // The received Potion (30) and Apple Pie (26) selectors name ROM/16/70 and ROM/16/66
    // (docs/item-use-motion-observations.json); the item id never selects the file.
    #[test]
    fn item_finish_keys_the_effect_dat_by_the_received_animation() {
        const ITEM: u8 = ffxi_proto::melee::CATEGORY_ITEM_FINISH;
        assert_eq!(
            action_dat_file_id(4112, Some(30), ITEM, None, None),
            Some(4942)
        );
        assert_eq!(
            action_dat_file_id(4413, Some(26), ITEM, None, None),
            Some(4938)
        );
        assert_eq!(
            action_dat_file_id(4413, Some(30), ITEM, None, None),
            Some(4942),
            "the selector, not the item id, picks the file"
        );
        assert_eq!(
            action_dat_file_id(0, Some(99), ITEM, None, None),
            Some(0x1330 + 99)
        );
        assert_eq!(
            action_dat_file_id(0, Some(100), ITEM, None, None),
            Some(0xDCA5 + 100)
        );
        assert_eq!(action_dat_file_id(4112, None, ITEM, None, None), None);
        assert_eq!(
            action_dat_file_id(
                4112,
                Some(30),
                ffxi_proto::melee::CATEGORY_ITEM_START,
                None,
                None
            ),
            None,
            "the start only poses the caster"
        );
    }

    /// The installed Potion and Apple Pie effects play the caster's authored finish motion and a
    /// particle burst through the same flatten a spell finish uses.
    #[test]
    fn installed_item_effects_link_the_caster_finish_motion_and_burst() {
        const HUME_M_ACTOR_FILE: u32 = 7072;
        let (Some(actor), Some(global)) = (
            read_dat(HUME_M_ACTOR_FILE),
            read_dat(GLOBAL_EFFECT_DIR_FILE_ID),
        ) else {
            return;
        };
        let (actor, _, _) = parse_action_bytes(&actor);
        let actor: HashMap<_, _> = actor
            .into_iter()
            .map(|s| (ffxi_dat::datid::DatId::from_name(&s.name), s))
            .collect();
        let (global, _, _) = parse_action_bytes(&global);
        for (item, file_id) in [("potion", 4942), ("apple pie", 4938)] {
            let bytes = read_dat(file_id).unwrap_or_else(|| panic!("{item} effect DAT"));
            let (effect, _, _) = parse_action_bytes(&bytes);
            let lookup = RoutineLookup::new()
                .with_dat(&effect)
                .with_actor(&actor)
                .with_dat(&global);
            let active = ActiveScheduler::from_routine(&lookup, b"main")
                .unwrap_or_else(|| panic!("{item} main flattens"));
            let has = |kind| active.stages.iter().any(|s| s.stage.kind == kind);
            assert!(has(StageKind::Motion), "{item}: caster finish motion");
            assert!(has(StageKind::Particle), "{item}: effect burst");
        }
    }

    /// Installed Potion and Apple Pie `main` block on the caster's `shit`, which blocks on the
    /// global `wash` for 60 units (docs/item-use-blocking-observations.json). The item's own
    /// `tgt0` burst therefore starts at least 60 routine frames later than the flatten starts it.
    #[test]
    fn installed_item_effects_wait_for_the_blocking_caster_routine() {
        const HUME_M_ACTOR_FILE: u32 = 7072;
        let (Some(actor), Some(global)) = (
            read_dat(HUME_M_ACTOR_FILE),
            read_dat(GLOBAL_EFFECT_DIR_FILE_ID),
        ) else {
            return;
        };
        let (actor, _, _) = parse_action_bytes(&actor);
        let actor: HashMap<_, _> = actor
            .into_iter()
            .map(|s| (ffxi_dat::datid::DatId::from_name(&s.name), s))
            .collect();
        let (global, _, _) = parse_action_bytes(&global);
        for (item, file_id) in [("potion", 4942), ("apple pie", 4938)] {
            let bytes = read_dat(file_id).unwrap_or_else(|| panic!("{item} effect DAT"));
            let (effect, _, _) = parse_action_bytes(&bytes);
            let lookup = RoutineLookup::new()
                .with_dat(&effect)
                .with_actor(&actor)
                .with_dat(&global);
            let burst: HashSet<[u8; 4]> = lookup
                .get(b"tgt0")
                .unwrap_or_else(|| panic!("{item} tgt0"))
                .stages
                .iter()
                .filter(|s| s.stage.kind == StageKind::Particle)
                .map(|s| s.stage.id)
                .collect();
            let first_burst = |active: &ActiveScheduler| {
                active
                    .stages
                    .iter()
                    .filter(|s| burst.contains(&s.stage.id))
                    .map(|s| s.frame)
                    .min()
            };
            let flat = ActiveScheduler::from_routine(&lookup, b"main").unwrap();
            let mut tasks = ActiveScheduler::item_completion(&lookup).unwrap();
            assert!(tasks.tasks.is_some(), "{item}: the graph runs as tasks");
            let mut motion_frame = None;
            for _ in 0..(10.0 * ROUTINE_FPS) as usize {
                tasks.elapsed += 1.0 / ROUTINE_FPS;
                for (_, stage) in tasks.tick_tasks(1.0 / ROUTINE_FPS) {
                    if stage.stage.kind == StageKind::Motion && motion_frame.is_none() {
                        motion_frame = Some(stage.frame);
                    }
                }
            }
            assert!(tasks.finished(), "{item}: every task retires");
            let flat_burst = first_burst(&flat).unwrap();
            let task_burst = first_burst(&tasks).unwrap();
            assert!(
                motion_frame.is_some_and(|f| f <= 2),
                "{item}: the finish motion starts at once ({motion_frame:?})"
            );
            assert!(
                task_burst >= flat_burst + 60,
                "{item}: burst waits for wash ({flat_burst} -> {task_burst})"
            );
        }
    }

    fn item_dispatch_app() -> (App, Entity) {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.init_resource::<crate::snapshot::EventLog>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<ActionDatCache>()
            .add_systems(Update, dispatch_action_started);
        let actor = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(ITEM_USER, actor);
        (app, actor)
    }

    const ITEM_USER: u32 = 9;

    fn push_item_action(app: &mut App, action_kind: u8, action_id: u32, animation: u16) {
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id: ITEM_USER,
                action_id,
                action_kind,
                target_id: Some(ITEM_USER),
                result: None,
                animation: Some(animation),
                outcome: None,
                first_value: Some(0),
            });
    }

    // A movement interruption delivers category 9 `spit` and no finish
    // (docs/item-use-motion-observations.json): nothing is loaded or scheduled.
    #[test]
    fn item_interrupt_after_start_leaves_no_effect() {
        let (mut app, actor) = item_dispatch_app();
        push_item_action(&mut app, 9, u32::from_le_bytes(*b"cait"), 0);
        push_item_action(&mut app, 9, u32::from_le_bytes(*b"spit"), 0);
        app.update();
        assert!(app.world().resource::<ActionDatCache>().pending.is_empty());
        assert!(app.world().resource::<ActionDatCache>().tasks.is_empty());
        assert!(!app.world().entity(actor).contains::<ActiveSchedulers>());
    }

    #[test]
    fn item_finish_after_start_requests_the_selected_effect() {
        let (mut app, _) = item_dispatch_app();
        push_item_action(&mut app, 9, u32::from_le_bytes(*b"cait"), 0);
        push_item_action(&mut app, 5, 4112, 30);
        app.update();
        let cache = app.world().resource::<ActionDatCache>();
        let files: Vec<u32> = cache.pending.iter().map(|(file, _)| *file).collect();
        assert_eq!(files, [4942]);
        assert!(cache.tasks.contains_key(&4942));
    }

    #[test]
    fn item_finish_after_zone_or_disconnect_does_not_reuse_old_pending_effects() {
        for boundary in [
            kuluu_snapshot::ViewerEvent::ZoneChanged {
                from: Some(1),
                to: 2,
            },
            kuluu_snapshot::ViewerEvent::Disconnected {
                reason: String::new(),
            },
        ] {
            let (mut app, _) = item_dispatch_app();
            push_item_action(&mut app, 5, 4112, 30);
            app.world_mut()
                .resource_mut::<crate::snapshot::EventLog>()
                .push(boundary);
            push_item_action(&mut app, 5, 4112, 31);
            app.update();
            let cache = app.world().resource::<ActionDatCache>();
            let files: Vec<_> = cache.pending.iter().map(|(file, _)| *file).collect();
            assert_eq!(files, [4943]);
        }
    }

    #[test]
    fn removing_actor_clears_only_its_pending_item_effects() {
        let (mut app, actor) = item_dispatch_app();
        let mut cache = app.world_mut().resource_mut::<ActionDatCache>();
        for (actor_id, executor) in [
            (ITEM_USER, CompletionExecutor::ItemTasks),
            (ITEM_USER + 1, CompletionExecutor::ItemTasks),
            (ITEM_USER, CompletionExecutor::Flatten),
        ] {
            cache.pending.push((
                4942,
                PendingActionDispatch::Action {
                    actor_id,
                    actor_entity: actor,
                    target_id: None,
                    executor,
                },
            ));
        }
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::EntityRemoved { id: ITEM_USER });
        app.update();
        let cache = app.world().resource::<ActionDatCache>();
        assert_eq!(cache.pending.len(), 2);
        assert!(cache.pending.iter().any(|(_, dispatch)| matches!(dispatch,
            PendingActionDispatch::Action { actor_id, executor: CompletionExecutor::ItemTasks, .. }
            if *actor_id == ITEM_USER + 1
        )));
        assert!(cache.pending.iter().any(|(_, dispatch)| matches!(dispatch,
            PendingActionDispatch::Action { actor_id, executor: CompletionExecutor::Flatten, .. }
            if *actor_id == ITEM_USER
        )));
    }

    #[test]
    fn deferred_item_finish_does_not_follow_a_replaced_actor() {
        let mut app = App::new();
        app.add_message::<CutsceneMotionDone>()
            .init_resource::<ActionDatCache>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<CutsceneCameraTasks>()
            .init_resource::<crate::view_camera::CameraMode>()
            .init_resource::<crate::snapshot::SceneState>()
            .add_systems(Update, poll_action_dat_tasks);
        let original = app.world_mut().spawn_empty().id();
        let replacement = app.world_mut().spawn_empty().id();
        let valid = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(ITEM_USER, replacement);
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(ITEM_USER + 1, valid);
        let mut cache = app.world_mut().resource_mut::<ActionDatCache>();
        cache.lru.insert(
            4942,
            Arc::new(ParsedActionDat {
                schedulers: vec![make_scheduler(
                    *b"main",
                    vec![stage(0, StageKind::Particle, 2, *b"test")],
                )],
                assets: Arc::new(ActionAssets::default()),
                cameras: Default::default(),
                auto_starts: Vec::new(),
            }),
        );
        cache.pending.push((
            4942,
            PendingActionDispatch::Action {
                actor_id: ITEM_USER,
                actor_entity: original,
                target_id: None,
                executor: CompletionExecutor::ItemTasks,
            },
        ));
        cache.pending.push((
            4942,
            PendingActionDispatch::Action {
                actor_id: ITEM_USER + 1,
                actor_entity: valid,
                target_id: None,
                executor: CompletionExecutor::ItemTasks,
            },
        ));
        app.update();
        assert!(app.world().resource::<ActionDatCache>().pending.is_empty());
        assert!(!app
            .world()
            .entity(replacement)
            .contains::<ActiveSchedulers>());
        assert!(app.world().entity(valid).contains::<ActiveSchedulers>());
    }

    // A K.O. leveller keeps the assets of its running `dead` routine on the entity, which
    // `try_insert_if_new` never replaces. The deferred lvup routine must carry its own DAT's
    // assets, or its sound stages resolve against `dead`'s and stay silent.
    #[test]
    fn deferred_routine_carries_its_own_assets_on_an_actor_that_already_has_some() {
        const PLAYER: u32 = 0x010E_704F;
        let mut app = App::new();
        app.add_message::<CutsceneMotionDone>()
            .init_resource::<ActionDatCache>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<CutsceneCameraTasks>()
            .init_resource::<crate::view_camera::CameraMode>()
            .init_resource::<crate::snapshot::SceneState>()
            .add_systems(Update, poll_action_dat_tasks);
        let dead_assets = sep_assets(*b"dead", 1);
        let actor = app.world_mut().spawn(dead_assets).id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(PLAYER, actor);
        let lvup_assets = Arc::new(sep_assets(*b"lvup", 2));
        let mut cache = app.world_mut().resource_mut::<ActionDatCache>();
        cache.lru.insert(
            LEVEL_UP_EFFECT_DAT_ID,
            Arc::new(ParsedActionDat {
                schedulers: vec![make_scheduler(
                    *b"main",
                    vec![stage(0, StageKind::SoundOnCaster, 0x53, *b"lvup")],
                )],
                assets: Arc::clone(&lvup_assets),
                cameras: Default::default(),
                auto_starts: Vec::new(),
            }),
        );
        cache.pending.push((
            LEVEL_UP_EFFECT_DAT_ID,
            PendingActionDispatch::Routine {
                actor_id: PLAYER,
                target_id: PLAYER,
                routine: *b"main",
                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                cutscene_actor: None,
                fit_motion: false,
            },
        ));
        app.update();
        let scheds = app
            .world()
            .get::<ActiveSchedulers>(actor)
            .expect("the routine started");
        let carried = scheds.routines[0].assets.as_ref().expect("own assets");
        assert!(Arc::ptr_eq(carried, &lvup_assets));
    }

    // A 0x0B SoundOnTarget is the victim's impact, a 0x53 SoundOnCaster the attacker's whoosh;
    // resolve_stage_to_se hands the flag over and the dispatcher must mix them from different
    // world positions.
    #[test]
    fn sound_origin_entity_routes_by_on_caster_flag() {
        let caster = Entity::from_raw_u32(1).unwrap();
        let target = Entity::from_raw_u32(2).unwrap();

        assert_eq!(sound_origin_entity(true, caster, Some(target)), caster);
        assert_eq!(sound_origin_entity(true, caster, None), caster);
        assert_eq!(sound_origin_entity(false, caster, Some(target)), target);
        assert_eq!(
            sound_origin_entity(false, caster, None),
            caster,
            "an untracked target falls back to the caster instead of silencing the SE"
        );
    }

    // The flag the dispatcher routes on comes straight from the stage kind, so a parser change
    // that stopped distinguishing the two opcodes would silently collapse both to the caster.
    #[test]
    fn resolve_stage_to_se_reports_on_caster_from_the_stage_kind() {
        let seps = HashMap::from([(*b"se01", Sep::parse(*b"se01", &[0u8; 12]).unwrap())]);
        let generators = HashMap::new();
        let sound_defs: HashMap<[u8; 4], ffxi_dat::particle_gen::SoundGeneratorDef> =
            HashMap::new();

        assert_eq!(
            ffxi_dat::action::resolve_stage_to_se(
                b"se01",
                StageKind::SoundOnCaster,
                &generators,
                &sound_defs,
                &seps,
                None
            ),
            Some(ffxi_dat::action::ResolvedSe {
                se_id: 0,
                on_caster: true,
                far: 0.0,
                near: 0.0,
                attached: true,
            })
        );
        assert_eq!(
            ffxi_dat::action::resolve_stage_to_se(
                b"se01",
                StageKind::SoundOnTarget,
                &generators,
                &sound_defs,
                &seps,
                Some((50.0, 2.0))
            ),
            Some(ffxi_dat::action::ResolvedSe {
                se_id: 0,
                on_caster: false,
                far: 50.0,
                near: 2.0,
                attached: true,
            })
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[derive(Resource, Default)]
    struct CapturedSfx(Vec<crate::audio::SfxEvent>);

    #[cfg(not(target_arch = "wasm32"))]
    fn capture_sfx(
        mut reader: MessageReader<crate::audio::SfxEvent>,
        mut out: ResMut<CapturedSfx>,
    ) {
        out.0.extend(reader.read().copied());
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn sep_assets(stage_id: [u8; 4], se_id: u32) -> ActionAssets {
        let mut body = [0u8; 12];
        body[8..12].copy_from_slice(&se_id.to_le_bytes());
        ActionAssets {
            seps: HashMap::from([(stage_id, Sep::parse(stage_id, &body).unwrap())]),
            ..Default::default()
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn run_sound_stage(
        kind: StageKind,
        stage_id: [u8; 4],
        assets: ActionAssets,
        caster_pos: Option<Vec3>,
        target: Option<Vec3>,
    ) -> Vec<crate::audio::SfxEvent> {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<crate::audio::SfxEvent>()
            .init_resource::<CapturedSfx>()
            .add_systems(Update, (dispatch_sound_stages, capture_sfx).chain());

        let target_entity =
            target.map(|p| app.world_mut().spawn(Transform::from_translation(p)).id());
        let mut caster = app.world_mut().spawn((assets, ActionTarget(target_entity)));
        if let Some(p) = caster_pos {
            caster.insert(Transform::from_translation(p));
        }
        let caster = caster.id();

        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor: caster,
            target: None,
            stage: stage(0, kind, 0, stage_id),
            scheduler: *b"test",
        });
        app.update();
        std::mem::take(&mut app.world_mut().resource_mut::<CapturedSfx>().0)
    }

    /// A Cure completion that starts while a Stone routine still runs on the caster: the entity's
    /// ActionAssets still hold the Stone DAT, which has no `0303` sep. The Cure routine's own
    /// DAT assets resolve its se003037 on the caster and on its own target, not Stone's.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_routine_resolves_sounds_in_its_own_dat_over_the_entitys_first_writer() {
        const STONE_SEP: [u8; 4] = *b"0301";
        const CURE_SEP: [u8; 4] = *b"0303";
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .add_message::<crate::audio::SfxEvent>()
            .init_resource::<Time>()
            .init_resource::<CapturedSfx>()
            .add_systems(
                Update,
                (tick_active_schedulers, dispatch_sound_stages, capture_sfx).chain(),
            );
        let mob_pos = Vec3::new(5.0, 0.0, 0.0);
        let caster_pos = Vec3::new(0.0, 0.0, 1.0);
        let mob = app
            .world_mut()
            .spawn(Transform::from_translation(mob_pos))
            .id();
        let cure = ActiveScheduler::from_scheduler(&make_scheduler(
            *b"main",
            vec![
                stage(0, StageKind::SoundOnCaster, 0x53, CURE_SEP),
                stage(0, StageKind::SoundOnTarget, 0x0b, CURE_SEP),
            ],
        ));
        let caster = app
            .world_mut()
            .spawn((
                Transform::from_translation(caster_pos),
                sep_assets(STONE_SEP, 3015),
                ActionTarget(Some(mob)),
            ))
            .id();
        app.world_mut()
            .entity_mut(caster)
            .insert(ActiveSchedulers::one(
                cure.with_target(Some(caster))
                    .with_assets(Arc::new(sep_assets(CURE_SEP, 3037))),
            ));
        app.update();
        let played = std::mem::take(&mut app.world_mut().resource_mut::<CapturedSfx>().0);
        assert_eq!(
            played.iter().map(|ev| ev.se_id).collect::<Vec<_>>(),
            [3037, 3037]
        );
        assert!(
            played.iter().all(|ev| ev.emitter == Some(caster_pos)),
            "a self-target routine sites both sounds on the caster: {played:?}"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn overlapping_player_only_sounds_keep_each_routines_target() {
        const OWNER_SOUND: [u8; 4] = *b"ownr";
        const TARGET_SOUND: [u8; 4] = *b"targ";
        const GLOBAL_SOUND: [u8; 4] = *b"glob";
        const OWNER_SE_ID: u32 = 555_001;
        const TARGET_SE_ID: u32 = 555_002;
        const GLOBAL_SE_ID: u32 = 555_003;
        const GLOBAL_SOUND_OPCODE: u8 = 0x60;
        for owner_is_self in [false, true] {
            for owner_first in [false, true] {
                let mut app = App::new();
                app.init_resource::<Time>()
                    .add_message::<SchedulerStageEvent>()
                    .add_message::<CutsceneMotionDone>()
                    .add_message::<crate::audio::SfxEvent>()
                    .init_resource::<CapturedSfx>();
                let target = app.world_mut().spawn_empty().id();
                if !owner_is_self {
                    app.world_mut().entity_mut(target).insert(IsSelf);
                }
                let mut assets = sep_assets(OWNER_SOUND, OWNER_SE_ID);
                assets
                    .seps
                    .extend(sep_assets(TARGET_SOUND, TARGET_SE_ID).seps);
                assets
                    .seps
                    .extend(sep_assets(GLOBAL_SOUND, GLOBAL_SE_ID).seps);
                let owner =
                    app.world_mut()
                        .spawn((
                            assets.clone(),
                            ActiveSchedulers::one(ActiveScheduler::from_scheduler(
                                &make_scheduler(*b"hold", Vec::new()),
                            )),
                            ActionTarget(Some(target)),
                        ))
                        .id();
                if owner_is_self {
                    app.world_mut().entity_mut(owner).insert(IsSelf);
                }
                let sound_stage = |id| {
                    stage(
                        0,
                        StageKind::SoundOnTarget,
                        ffxi_dat::scheduler::PLAYER_ONLY_SOUND_OPCODE,
                        id,
                    )
                };
                let mut queued = vec![
                    (
                        ActiveScheduler::from_scheduler(&make_scheduler(
                            *b"atk0",
                            vec![sound_stage(TARGET_SOUND)],
                        )),
                        Some(target),
                    ),
                    (
                        ActiveScheduler::from_scheduler(&make_scheduler(
                            *b"main",
                            vec![
                                sound_stage(OWNER_SOUND),
                                stage(
                                    0,
                                    StageKind::SoundNonPositional,
                                    GLOBAL_SOUND_OPCODE,
                                    GLOBAL_SOUND,
                                ),
                            ],
                        )),
                        Some(owner),
                    ),
                ];
                if owner_first {
                    queued.reverse();
                }
                app.add_systems(
                    Update,
                    (
                        move |mut commands: Commands, mut scheds: Query<&mut ActiveSchedulers>| {
                            let mut pending = HashMap::new();
                            for (active, target) in std::mem::take(&mut queued) {
                                queue_routine_on_actor_assets(
                                    &assets,
                                    active,
                                    owner,
                                    target,
                                    &mut scheds,
                                    &mut pending,
                                    &mut commands,
                                );
                            }
                            flush_active_scheduler_inserts(
                                &mut pending,
                                &mut scheds,
                                &mut commands,
                            );
                        },
                        tick_active_schedulers,
                        dispatch_sound_stages,
                        capture_sfx,
                    )
                        .chain(),
                );
                app.update();
                let mut heard: Vec<_> = app
                    .world()
                    .resource::<CapturedSfx>()
                    .0
                    .iter()
                    .map(|s| s.se_id)
                    .collect();
                heard.sort_unstable();
                let expected = if owner_is_self {
                    OWNER_SE_ID
                } else {
                    TARGET_SE_ID
                };
                assert_eq!(heard, vec![expected, GLOBAL_SE_ID]);
                assert_eq!(
                    app.world().get::<ActionTarget>(owner).unwrap().0,
                    Some(target)
                );
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn player_only_sound_uses_the_local_target_without_gating_global_sounds() {
        const STAGE_ID: [u8; 4] = *b"se01";
        const SE_ID: u32 = 4242;
        const GLOBAL_SOUND_OPCODE: u8 = 0x60;
        for (raw_type, target_is_self, target_bound, expected_count) in [
            (ffxi_dat::scheduler::PLAYER_ONLY_SOUND_OPCODE, true, true, 1),
            (
                ffxi_dat::scheduler::PLAYER_ONLY_SOUND_OPCODE,
                false,
                true,
                0,
            ),
            (
                ffxi_dat::scheduler::PLAYER_ONLY_SOUND_OPCODE,
                true,
                false,
                0,
            ),
            (GLOBAL_SOUND_OPCODE, false, true, 1),
            (GLOBAL_SOUND_OPCODE, false, false, 1),
        ] {
            let mut app = App::new();
            app.add_message::<SchedulerStageEvent>()
                .add_message::<crate::audio::SfxEvent>()
                .init_resource::<CapturedSfx>()
                .add_systems(Update, (dispatch_sound_stages, capture_sfx).chain());
            let position = Vec3::new(3.0, 0.0, 7.0);
            let target = app
                .world_mut()
                .spawn(Transform::from_translation(position))
                .id();
            if target_is_self {
                app.world_mut().entity_mut(target).insert(IsSelf);
            }
            let actor = app
                .world_mut()
                .spawn((
                    sep_assets(STAGE_ID, SE_ID),
                    ActionTarget(Some(target)),
                    IsSelf,
                ))
                .id();
            app.world_mut().write_message(SchedulerStageEvent {
                identity: Default::default(),
                actor,
                target: target_bound.then_some(target),
                stage: stage(0, StageKind::from_stage(raw_type, 8), raw_type, STAGE_ID),
                scheduler: *b"test",
            });
            app.update();
            let got = &app.world().resource::<CapturedSfx>().0;
            assert_eq!(
                got.len(),
                expected_count,
                "opcode {raw_type:#x}, self={target_is_self}"
            );
            if let Some(sound) = got.first() {
                assert_eq!(sound.se_id, SE_ID);
                let positional = raw_type == ffxi_dat::scheduler::PLAYER_ONLY_SOUND_OPCODE;
                assert_eq!(sound.emitter, positional.then_some(position));
                assert_eq!(sound.range, positional.then_some((0.0, 0.0)));
            }
        }
    }

    /// The spatial SE path: an impact mixes from where the victim is standing, not from the
    /// attacker, and neither may fall back to a 2D cue.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn dispatch_sound_stages_emits_each_stage_kind_from_its_own_actor() {
        const STAGE_ID: [u8; 4] = *b"se01";
        const SE_ID: u32 = 4242;
        let caster_pos = Vec3::new(10.0, 2.0, -40.0);
        let target_pos = Vec3::new(-25.0, 6.0, 120.0);

        for (kind, expected) in [
            (StageKind::SoundOnTarget, target_pos),
            (StageKind::SoundOnCaster, caster_pos),
        ] {
            let got = run_sound_stage(
                kind,
                STAGE_ID,
                sep_assets(STAGE_ID, SE_ID),
                Some(caster_pos),
                Some(target_pos),
            );
            assert_eq!(got.len(), 1, "{kind:?} produced {got:?}");
            assert_eq!(got[0].se_id, SE_ID, "{kind:?}");
            assert_eq!(
                got[0].emitter,
                Some(expected),
                "{kind:?} must mix from {expected:?}"
            );
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn dispatch_sound_stages_falls_back_to_the_caster_and_then_to_a_dry_cue() {
        const STAGE_ID: [u8; 4] = *b"se01";
        const SE_ID: u32 = 4242;
        let caster_pos = Vec3::new(10.0, 2.0, -40.0);

        let untracked_target = run_sound_stage(
            StageKind::SoundOnTarget,
            STAGE_ID,
            sep_assets(STAGE_ID, SE_ID),
            Some(caster_pos),
            None,
        );
        assert_eq!(
            untracked_target.first().map(|e| e.emitter),
            Some(Some(caster_pos)),
            "an untracked target falls back to the caster, not to silence"
        );

        let unpositioned = run_sound_stage(
            StageKind::SoundOnCaster,
            STAGE_ID,
            sep_assets(STAGE_ID, SE_ID),
            None,
            None,
        );
        assert_eq!(
            unpositioned.first().map(|e| e.emitter),
            Some(None),
            "an actor with no transform yet mixes dry rather than from the world origin"
        );
    }

    pub(super) fn stage(frame: u32, kind: StageKind, raw_type: u8, id: [u8; 4]) -> TimedStage {
        TimedStage {
            frame,
            stage: SchedulerStage {
                hand_off_to: None,
                animation_mode: None,
                hand: None,
                stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                kind,
                raw_type,
                delay_frames: 0,
                duration_frames: 0,
                id,
                max_loops: 0,
                transition_in: 0,
                transition_out: 0,
                random_group: None,
                local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                model_transform: None,
                follow_points: None,
                screen_color: None,
                afterimage: None,
                actor_fade: None,
                idle_transition_time: None,
                flinch_duration: None,
                defend_pose: None,
                model_visibility: None,
                look: None,
                death_motion_file_scope: None,
                actor_rotation: None,
                turn_toward_step_degrees: None,
                spell_effect: None,
                sound_range: None,
                control_flow: None,
                motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                random_gate_bit: None,
            },
        }
    }

    // One control-flow stage of a switch routine: CONTROL_FLOW_CONDITION carries the condition
    // word (op + optional operand); the branch/block opcodes are argument-less markers.
    fn cf_stage(
        frame: u32,
        raw_type: u8,
        op: Option<u32>,
        operand: Option<Option<u32>>,
    ) -> TimedStage {
        let mut t = stage(
            frame,
            StageKind::Unknown,
            raw_type,
            ffxi_dat::scheduler::NO_STAGE_ID,
        );
        if let Some(op) = op {
            t.stage.control_flow = Some(ffxi_dat::scheduler::ControlFlowArg {
                op,
                operand: operand.flatten(),
            });
        }
        t
    }

    fn make_scheduler(name: [u8; 4], stages: Vec<TimedStage>) -> Scheduler {
        Scheduler { name, stages }
    }

    /// ActionAssets holds a routine's decoded textures/meshes and ActionTarget its aim; both
    /// leave with ActiveSchedulers at the post-finish TTL or every actor that ever ran an
    /// action retains one action DAT's decoded asset set (and a stale target) until despawn.
    #[test]
    fn tick_active_schedulers_strips_action_components_after_ttl() {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .add_systems(Update, tick_active_schedulers);

        let actor = app
            .world_mut()
            .spawn((
                ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
                    *b"test",
                    Vec::new(),
                ))),
                ActionAssets::default(),
                ActionTarget(None),
            ))
            .id();

        let half_ttl = std::time::Duration::from_secs_f32(POST_FINISH_TTL_SECS / 2.0);
        app.world_mut().resource_mut::<Time>().advance_by(half_ttl);
        app.update();
        let entity = app.world().entity(actor);
        assert!(entity.contains::<ActiveSchedulers>());
        assert!(entity.contains::<ActionAssets>());
        assert!(entity.contains::<ActionTarget>());

        app.world_mut().resource_mut::<Time>().advance_by(half_ttl);
        app.update();
        let entity = app.world().entity(actor);
        assert!(!entity.contains::<ActiveSchedulers>());
        assert!(!entity.contains::<ActionAssets>());
        assert!(!entity.contains::<ActionTarget>());
    }

    /// A task-graph entry dispatches through the shared stage message, holds its caller across
    /// a blocking link, and retires once its last task is destroyed and the post-finish window
    /// passes.
    #[test]
    fn item_task_entries_dispatch_stage_events_and_retire() {
        let mut wait_link = stage(0, StageKind::BlockingSubRoutine, 0x3c, *b"wait");
        wait_link.stage.delay_frames = 1;
        let mut held = stage(0, StageKind::Particle, 0x02, *b"held");
        held.stage.delay_frames = 30;
        let schedulers = vec![
            make_scheduler(
                *b"main",
                vec![wait_link, stage(0, StageKind::Particle, 0x02, *b"brst")],
            ),
            make_scheduler(*b"wait", vec![held]),
        ];
        let active =
            ActiveScheduler::item_completion(&RoutineLookup::new().with_dat(&schedulers)).unwrap();
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CapturedStages>()
            .add_systems(Update, (tick_active_schedulers, capture_stages).chain());
        let actor = app.world_mut().spawn(ActiveSchedulers::one(active)).id();
        let step = std::time::Duration::from_secs_f32(1.0 / ROUTINE_FPS);
        let mut burst_update = None;
        for update in 0..300 {
            app.world_mut().resource_mut::<Time>().advance_by(step);
            app.update();
            let captured = &app.world().resource::<CapturedStages>().0;
            if burst_update.is_none() && captured.iter().any(|e| e.stage.stage.id == *b"brst") {
                burst_update = Some(update);
            }
        }
        let ids: Vec<_> = app
            .world()
            .resource::<CapturedStages>()
            .0
            .iter()
            .map(|e| e.stage.stage.id)
            .collect();
        assert_eq!(ids, [*b"held", *b"brst"]);
        let burst_update = burst_update.unwrap();
        assert!(
            (30..40).contains(&burst_update),
            "the caller waits for the child's 30-frame delay ({burst_update})"
        );
        assert!(!app.world().entity(actor).contains::<ActiveSchedulers>());
    }

    /// Stopping every routine on the actor drops the item task graph with it.
    #[test]
    fn stopping_the_actor_routines_retires_item_tasks() {
        let mut held = stage(0, StageKind::Particle, 0x02, *b"held");
        held.stage.delay_frames = 30;
        let schedulers = vec![
            make_scheduler(
                *b"main",
                vec![stage(0, StageKind::BlockingSubRoutine, 0x3c, *b"wait")],
            ),
            make_scheduler(*b"wait", vec![held]),
        ];
        let active =
            ActiveScheduler::item_completion(&RoutineLookup::new().with_dat(&schedulers)).unwrap();
        let mut scheds = ActiveSchedulers::one(active);
        assert!(!scheds.routines[0].finished());
        scheds.stop_all();
        assert!(scheds.is_empty());
    }

    /// Only an item task-graph instance selects authored-duration Motion playback.
    #[test]
    fn only_item_task_instances_select_authored_motion_timing() {
        let schedulers = vec![make_scheduler(
            *b"main",
            vec![stage(0, StageKind::Motion, 0x01, *b"mi3?")],
        )];
        let item =
            ActiveScheduler::item_completion(&RoutineLookup::new().with_dat(&schedulers)).unwrap();
        let mut scheds = ActiveSchedulers::one(item);
        scheds.push(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"cast",
            vec![stage(0, StageKind::Motion, 0x01, *b"mw2?")],
        )));
        let item_instance = scheds.routines[0].instance;
        let generic_instance = scheds.routines[1].instance;
        assert!(scheds.runs_item_tasks(item_instance));
        assert!(!scheds.runs_item_tasks(generic_instance));
        assert!(!scheds.runs_item_tasks(u64::MAX));
    }

    #[derive(Resource, Default)]
    struct CapturedStages(Vec<SchedulerStageEvent>);

    fn capture_stages(
        mut reader: MessageReader<SchedulerStageEvent>,
        mut out: ResMut<CapturedStages>,
    ) {
        out.0.extend(reader.read().copied());
    }

    // The whole point of the vec: a hit reaction that lands mid-swing runs on the same entity
    // without touching the swing's cursor or frame (retail's ActionTimer1 counted 2 and 3;
    // .agents/skills/retail-observe/references/2026-09-09-wormwatch-runtime.md "First non-burrow routines"
    // and "Target-side reactions"). Each entry keeps its own clock; entries retire on their OWN
    // finish+TTL, so a short
    // reaction can lapse while the swing still runs.
    #[test]
    fn concurrent_routines_keep_separate_cursors_and_strip_together() {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CapturedStages>()
            .add_systems(Update, (tick_active_schedulers, capture_stages).chain());

        let swing = make_scheduler(
            *b"ati0",
            vec![stage(59, StageKind::SoundOnCaster, 0x53, *b"snd1")],
        );
        let reaction = make_scheduler(
            *b"damg",
            vec![stage(19, StageKind::SoundOnCaster, 0x53, *b"snd2")],
        );
        let mut scheds = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&swing));
        scheds.push(ActiveScheduler::from_scheduler(&reaction));
        let actor = app.world_mut().spawn(scheds).id();

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.5));
        app.update();
        let fired: Vec<[u8; 4]> =
            std::mem::take(&mut app.world_mut().resource_mut::<CapturedStages>().0)
                .iter()
                .map(|e| e.scheduler)
                .collect();
        assert_eq!(
            fired,
            vec![*b"damg"],
            "only the reaction's stage has fired yet"
        );

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.5));
        app.update();
        assert!(
            app.world().entity(actor).contains::<ActiveSchedulers>(),
            "both are finished but neither is past its finish+TTL yet"
        );

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(1.5));
        app.update();
        let entity = app.world().entity(actor);
        assert!(entity.contains::<ActiveSchedulers>());
        let scheds = entity.get::<ActiveSchedulers>().unwrap();
        assert_eq!(
            scheds.routines.len(),
            1,
            "the swing outlives the reaction's TTL"
        );
        assert_eq!(scheds.routines[0].name, *b"ati0");

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.6));
        app.update();
        assert!(
            !app.world().entity(actor).contains::<ActiveSchedulers>(),
            "past the swing's own finish+TTL, everything is stripped"
        );
    }

    #[derive(Resource, Default)]
    struct CapturedMotionDone(Vec<CutsceneMotionDone>);

    fn capture_motion_done(
        mut reader: MessageReader<CutsceneMotionDone>,
        mut out: ResMut<CapturedMotionDone>,
    ) {
        out.0.extend(reader.read().copied());
    }

    /// Only the scheduler plugin's own resources and messages: no event-dialog
    /// state, as in a profile without that plugin.
    fn emote_dispatch_app() -> App {
        let mut app = App::new();
        app.add_message::<CutsceneMotionDone>()
            .init_resource::<crate::snapshot::EventLog>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<ActionDatCache>()
            .init_resource::<CapturedMotionDone>()
            .add_systems(
                Update,
                (dispatch_entity_emoted, capture_motion_done).chain(),
            );
        app
    }

    fn push_emote(
        app: &mut App,
        actor_id: u32,
        event_actor: Option<kuluu_snapshot::CutsceneActor>,
    ) {
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::EntityEmoted {
                actor_id,
                target_id: 0,
                emote_id: 40,
                param: 0,
                mode: ffxi_proto::map::emote::mode::MOTION,
                event_actor,
            });
    }

    /// An event emote that cannot start a scheduler routine reports its end at
    /// once, so the event's ANIMWAIT does not wait out the session deadline.
    /// A 0x05A emote carries no event actor and reports nothing.
    #[test]
    fn an_event_emote_that_cannot_run_reports_done_at_once() {
        const PLAYER: u32 = 0x010E_0001;
        let mut app = emote_dispatch_app();
        let (_, routine) = ffxi_vocab::emote_anim::emote_routine(40, 0).unwrap();
        let player = kuluu_snapshot::CutsceneActor::LocalPlayer;

        push_emote(&mut app, PLAYER, Some(player));
        app.update();
        let done = std::mem::take(&mut app.world_mut().resource_mut::<CapturedMotionDone>().0);
        assert_eq!(
            done,
            vec![CutsceneMotionDone {
                actor: player,
                key: routine
            }],
            "untracked actor"
        );

        let entity = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(PLAYER, entity);
        push_emote(&mut app, PLAYER, Some(player));
        app.update();
        let done = std::mem::take(&mut app.world_mut().resource_mut::<CapturedMotionDone>().0);
        assert_eq!(
            done,
            vec![CutsceneMotionDone {
                actor: player,
                key: routine
            }],
            "no race look: the local clip plays, with no end to wait on"
        );

        push_emote(&mut app, PLAYER, None);
        app.update();
        assert!(app.world().resource::<CapturedMotionDone>().0.is_empty());
    }

    /// The WAITSCHEDULOR past a SCHEDULOR cue (ffxi-event/src/vm.rs OP_WAITSCHEDULOR)
    /// parks on this report: it fires the frame the routine's last stage lands,
    /// exactly once, carrying the wire actor and key the cue named.
    #[test]
    fn a_marked_routine_reports_done_exactly_once_on_finish() {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CapturedMotionDone>()
            .add_systems(
                Update,
                (tick_active_schedulers, capture_motion_done).chain(),
            );

        let actor = kuluu_snapshot::CutsceneActor::Entity {
            server_id: 0x010E_6032,
        };
        let mut sched = ActiveScheduler::from_scheduler(&make_scheduler(
            *b"kue0",
            vec![stage(30, StageKind::SoundOnCaster, 0x53, *b"snd1")],
        ));
        sched.cutscene_motion_actor = Some(actor);
        let entity = app.world_mut().spawn(ActiveSchedulers::one(sched)).id();

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.1));
        app.update();
        assert!(
            app.world().resource::<CapturedMotionDone>().0.is_empty(),
            "an unfinished routine does not report"
        );

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.5));
        app.update();
        let done = std::mem::take(&mut app.world_mut().resource_mut::<CapturedMotionDone>().0);
        assert_eq!(
            done,
            vec![CutsceneMotionDone {
                actor,
                key: *b"kue0"
            }],
            "the routine finished on this frame; the report carries the wire actor and key"
        );

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.5));
        app.update();
        assert!(app.world().entity(entity).contains::<ActiveSchedulers>());
        assert!(
            app.world().resource::<CapturedMotionDone>().0.is_empty(),
            "the report fires exactly once"
        );
    }

    #[test]
    fn unmarked_routines_never_report_done() {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CapturedMotionDone>()
            .add_systems(
                Update,
                (tick_active_schedulers, capture_motion_done).chain(),
            );

        let actor = app
            .world_mut()
            .spawn(ActiveSchedulers::one(ActiveScheduler::from_scheduler(
                &make_scheduler(
                    *b"em01",
                    vec![stage(5, StageKind::SoundOnCaster, 0x53, *b"snd1")],
                ),
            )))
            .id();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.5));
        app.update();
        assert!(
            app.world().entity(actor).contains::<ActiveSchedulers>(),
            "the routine is finished but still within its TTL"
        );
        assert!(
            app.world().resource::<CapturedMotionDone>().0.is_empty(),
            "only a 0x2C-marked routine reports"
        );
    }

    // 0x5F StopRoutine drops the named entry and only that one (xim EffectRoutineInstance.kt:
    // 910-915 stops each matching sequence on the same actor).
    #[test]
    fn stop_routine_stage_removes_only_the_named_entry() {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .add_systems(
                Update,
                (tick_active_schedulers, dispatch_stop_routine_stages).chain(),
            );

        let init = make_scheduler(
            *b"init",
            vec![stage(59, StageKind::SoundOnCaster, 0x53, *b"snd0")],
        );
        let dig = make_scheduler(
            *b"ini1",
            vec![stage(0, StageKind::StopRoutine, 0x5F, *b"init")],
        );
        let mut scheds = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&init));
        scheds.push(ActiveScheduler::from_scheduler(&dig));
        let actor = app.world_mut().spawn(scheds).id();

        app.update();
        let scheds = app.world().entity(actor).get::<ActiveSchedulers>().unwrap();
        assert_eq!(scheds.routines.len(), 1);
        assert_eq!(
            scheds.routines[0].name, *b"ini1",
            "the stopper survives its own stage"
        );
    }

    // The Amaranth (model 2825) starts `lop1` as a loop from `efon`. Its death `kil1` opens with a
    // 0x85 stage naming `lop1`; without the stop, the loop's sound and sparks outlive the orb.
    #[test]
    fn linked_stop_stage_ends_a_looping_routine() {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .add_systems(
                Update,
                (tick_active_schedulers, dispatch_stop_routine_stages).chain(),
            );

        let lop1 = make_scheduler(
            *b"lop1",
            vec![stage(80, StageKind::Particle, 0x02, *b"t001")],
        );
        let kil1 = make_scheduler(
            *b"kil1",
            vec![stage(0, StageKind::StopLinkedRoutine, 0x85, *b"lop1")],
        );
        let mut scheds = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&lop1).looping());
        scheds.push(ActiveScheduler::from_scheduler(&kil1));
        let actor = app.world_mut().spawn(scheds).id();

        app.update();
        let scheds = app.world().entity(actor).get::<ActiveSchedulers>().unwrap();
        assert!(
            scheds.routines.iter().all(|r| r.name != *b"lop1"),
            "the looping routine must stop"
        );
    }

    #[derive(Resource, Default)]
    struct LoopedParticles(u32);

    fn count_looped_particles(
        mut events: MessageReader<SchedulerStageEvent>,
        mut count: ResMut<LoopedParticles>,
    ) {
        count.0 += events
            .read()
            .filter(|ev| ev.stage.stage.kind == StageKind::Particle)
            .count() as u32;
    }

    // A zone DAT parsed for a 0x039 effect keeps each scheduler under the directory path it was
    // read from, so a stage 0x73 in `up10` finds `lop1` in its enclosing directory
    // (docs/outer-rakaznar-d1kl-paired-survey-84df-w6.json members.d1s0_activation).
    #[test]
    fn parsed_action_tree_resolves_routines_by_authored_directory() {
        let body = vec![0u8; ffxi_dat::scheduler::SCHEDULER_HEADER_LEN];
        let node = |name: &[u8; 4], kind: ChunkKind, children| ffxi_dat::chunk::ChunkNode {
            chunk: ffxi_dat::chunk::Chunk {
                name: *name,
                kind: kind as u8,
                data: &body,
                offset: 0,
                packed_header: 0,
            },
            children,
        };
        let sched = |name: &[u8; 4]| node(name, ChunkKind::Scheduler, Vec::new());
        let root = node(
            b"d1s0",
            ChunkKind::Rmp,
            vec![
                sched(b"lop1"),
                node(b"gen1", ChunkKind::Rmp, vec![sched(b"up10")]),
                node(b"gen2", ChunkKind::Rmp, vec![sched(b"up20")]),
            ],
        );
        let (flat, assets, _cameras) = parse_action_tree(&root);
        assert_eq!(flat.len(), 3);
        let tree = &assets.routine_tree;
        let from = tree.dir_of(b"up10", *b"gen1").expect("up10 directory");
        assert_eq!(from, [*b"d1s0", *b"gen1"]);
        assert!(tree.resolve(from, b"lop1").is_some(), "enclosing lop1");
        assert!(tree.resolve(from, b"up20").is_some(), "sibling subtree");
        assert!(tree.active(from, b"lop1").is_some());
    }

    // Stage 0x73 starts the routine it names as a looping entry that restarts at its end
    // frame, and 0x5F ends the loop (docs/door-type-lamp-light-routines-static-research-20261205.md
    // rules 4 and 6). The name resolves through the entity's routine tree here.
    #[test]
    fn looping_start_stage_repeats_its_routine_until_stopped() {
        const PERIOD: u32 = 10;
        const PASSES: u32 = 4;
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<LoopedParticles>()
            .add_systems(
                Update,
                (
                    tick_active_schedulers,
                    dispatch_start_looping_routine_stages,
                    dispatch_stop_routine_stages,
                    count_looped_particles,
                )
                    .chain(),
            );
        let step = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / ROUTINE_FPS));
            app.update();
        };
        let mut assets = ActionAssets::default();
        assets.routine_tree.push(
            vec![*b"_l00", *b"lt08"],
            make_scheduler(
                *b"lton",
                vec![
                    stage(0, StageKind::Particle, 0x02, *b"RR09"),
                    stage(PERIOD, StageKind::Unknown, 0x00, [0; 4]),
                ],
            ),
        );
        let start = make_scheduler(
            *b"evst",
            vec![stage(0, StageKind::StartLoopingRoutine, 0x73, *b"lton")],
        );
        let actor = app
            .world_mut()
            .spawn((
                assets,
                ActiveSchedulers::one(ActiveScheduler::from_scheduler(&start)),
            ))
            .id();
        let running = |app: &App| -> Vec<[u8; 4]> {
            app.world()
                .entity(actor)
                .get::<ActiveSchedulers>()
                .map(|s| s.routine_names().collect())
                .unwrap_or_default()
        };

        for _ in 0..PASSES * PERIOD - 1 {
            step(&mut app);
        }
        assert!(
            running(&app).contains(b"lton"),
            "the loop outlives its length"
        );
        assert_eq!(
            app.world().resource::<LoopedParticles>().0,
            PASSES,
            "each pass dispatches the particle stage once"
        );

        let stop = make_scheduler(
            *b"eved",
            vec![stage(0, StageKind::StopRoutine, 0x5F, *b"lton")],
        );
        app.world_mut()
            .entity_mut(actor)
            .get_mut::<ActiveSchedulers>()
            .unwrap()
            .push(ActiveScheduler::from_scheduler(&stop));
        step(&mut app);
        assert!(
            !running(&app).contains(b"lton"),
            "0x5F ends the loop: {:?}",
            running(&app)
        );
        let after_stop = app.world().resource::<LoopedParticles>().0;
        for _ in 0..2 * PERIOD {
            step(&mut app);
        }
        assert_eq!(app.world().resource::<LoopedParticles>().0, after_stop);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn stopped_rotation_with_a_matching_interval_cannot_keep_publishing() {
        use crate::test_support::SELF_ID;
        const FIRST_ANGLE: f32 = 30.0;
        const SECOND_ANGLE: f32 = -90.0;
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<crate::snapshot::SceneState>()
            .init_resource::<SelfAuthoredHeading>()
            .add_systems(
                Update,
                (
                    tick_active_schedulers,
                    dispatch_stop_routine_stages,
                    spawn_actor_rotation_drives,
                    tick_actor_rotation_drives,
                )
                    .chain(),
            );
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .self_char_id = Some(SELF_ID);
        let rotation = |angle| {
            let mut timed = stage(
                0,
                StageKind::ActorRotation,
                0,
                ffxi_dat::scheduler::NO_STAGE_ID,
            );
            timed.stage.duration_frames = ROUTINE_FPS as u16 as i16;
            timed.stage.actor_rotation = Some(ffxi_dat::scheduler::ActorRotation {
                angles_degrees: [0.0, angle, 0.0],
                mode: 0,
            });
            timed
        };
        let first = rotation(FIRST_ANGLE);
        let mut scheds = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"one1",
            vec![first],
        )));
        scheds.push(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"two2",
            vec![rotation(SECOND_ANGLE)],
        )));
        let actor = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: SELF_ID,
                    act_index: SELF_ID as u16,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                scheds,
            ))
            .id();
        app.update();
        assert_eq!(
            app.world()
                .get::<ActorRotationDrives>(actor)
                .unwrap()
                .drives
                .len(),
            2
        );
        let stop = make_scheduler(
            *b"stop",
            vec![stage(0, StageKind::StopRoutine, 0, *b"two2")],
        );
        app.world_mut()
            .get_mut::<ActiveSchedulers>(actor)
            .unwrap()
            .push(ActiveScheduler::from_scheduler(&stop));
        app.update();
        assert_eq!(
            app.world()
                .get::<ActorRotationDrives>(actor)
                .unwrap()
                .drives
                .len(),
            1
        );
        let expected = heading_of(crate::rotation_drives::authored_radians(
            first.stage.actor_rotation.as_ref().unwrap(),
        ));
        assert_eq!(
            app.world().resource::<SelfAuthoredHeading>().0,
            Some(expected)
        );
    }

    #[test]
    fn rotation_events_distinguish_cloned_instances_and_same_frame_slots() {
        let mut turn = stage(
            0,
            StageKind::ActorRotation,
            0,
            ffxi_dat::scheduler::NO_STAGE_ID,
        );
        turn.stage.duration_frames = ROUTINE_FPS as u16 as i16;
        let active = ActiveScheduler::from_scheduler(&make_scheduler(*b"turn", vec![turn, turn]));
        let mut scheds = ActiveSchedulers::one(active.clone());
        scheds.push(active);
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CapturedStages>()
            .add_systems(Update, (tick_active_schedulers, capture_stages).chain());
        let actor = app.world_mut().spawn(scheds).id();
        app.update();
        let captured = &app.world().resource::<CapturedStages>().0;
        assert_eq!(captured.len(), 4);
        let identities = captured
            .iter()
            .map(|e| e.identity)
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(identities.len(), captured.len());
        let open = app
            .world()
            .get::<ActiveSchedulers>(actor)
            .unwrap()
            .actor_rotation_intervals_now();
        assert_eq!(
            open.iter()
                .map(|i| i.0)
                .collect::<std::collections::HashSet<_>>(),
            identities
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn turn_toward_uses_its_routine_target_instead_of_another_actions_target() {
        use crate::test_support::SELF_ID;
        const STEP_DEGREES: f32 = 45.0;
        for has_target in [true, false] {
            let mut app = App::new();
            app.add_message::<SchedulerStageEvent>()
                .add_message::<CutsceneMotionDone>()
                .init_resource::<Time>()
                .init_resource::<crate::snapshot::SceneState>()
                .add_systems(
                    Update,
                    (tick_active_schedulers, queue_turns_from_stages).chain(),
                );
            app.world_mut()
                .resource_mut::<crate::snapshot::SceneState>()
                .snapshot
                .self_char_id = Some(SELF_ID);
            let stale = app
                .world_mut()
                .spawn(Transform::from_xyz(5.0, 0.0, -5.0))
                .id();
            let correct = app
                .world_mut()
                .spawn(Transform::from_xyz(5.0, 0.0, 5.0))
                .id();
            let mut timed = stage(
                0,
                StageKind::TurnToward,
                0,
                ffxi_dat::scheduler::NO_STAGE_ID,
            );
            timed.stage.duration_frames = ROUTINE_FPS as u16 as i16;
            timed.stage.turn_toward_step_degrees = Some(STEP_DEGREES);
            let routine = ActiveScheduler::from_scheduler(&make_scheduler(*b"turn", vec![timed]))
                .with_target(has_target.then_some(correct));
            let actor = app
                .world_mut()
                .spawn((
                    WorldEntity {
                        id: SELF_ID,
                        act_index: SELF_ID as u16,
                        kind: kuluu_snapshot::EntityKind::Pc,
                    },
                    Transform::default(),
                    ActionTarget(Some(stale)),
                    ActiveSchedulers::one(routine),
                ))
                .id();
            app.update();
            if has_target {
                let heading = app
                    .world_mut()
                    .get_mut::<PendingTurn>(actor)
                    .unwrap()
                    .advance(0.0, 1.0)
                    .unwrap();
                assert!(
                    heading < 0.0,
                    "must face the routine target on +Z, got {heading}"
                );
            } else {
                assert!(
                    app.world().get::<PendingTurn>(actor).is_none(),
                    "a targetless routine must not borrow the shared target"
                );
            }
        }
    }

    /// The lock test is per-routine and interval-based: a routine with no AnimationLock stage
    /// does not lock, and an overlapping second routine keeps the entity locked past either one's
    /// own interval end - the refcount>0 behaviour retail measured on ActionTimer1.
    #[test]
    fn animation_lock_is_refcounted_across_concurrent_routines() {
        let lock_stage = |frame: u32, raw: u8, dur: u16| -> TimedStage {
            let mut t = stage(frame, StageKind::AnimationLock, raw, *b"    ");
            t.stage.duration_frames = dur as i16;
            t
        };
        let swing = ActiveScheduler::from_scheduler(&make_scheduler(
            *b"ati0",
            vec![lock_stage(0, 0x07, 50)],
        ));
        let reaction = ActiveScheduler::from_scheduler(&make_scheduler(
            *b"damg",
            vec![lock_stage(28, 0x59, 30)],
        ));

        assert!(swing.locks_at(10), "the swing locks from its frame-0 stage");
        assert!(
            !swing.locks_at(50),
            "the swing's interval is half-open at the end"
        );
        let plain = ActiveScheduler::from_scheduler(&make_scheduler(
            *b"cate",
            vec![stage(0, StageKind::SoundOnCaster, 0x53, *b"snd1")],
        ));
        assert!(
            !plain.locks_at(10),
            "a routine with no lock stage never locks"
        );

        let mut both = ActiveSchedulers::one(swing);
        both.push(reaction);
        for (frame, locked) in [(10u32, true), (49, true), (57, true), (58, false)] {
            let mut probe = both.clone();
            for r in &mut probe.routines {
                r.elapsed = frame as f32 / ROUTINE_FPS;
            }
            assert_eq!(probe.is_locked_now(), locked, "frame {frame}");
        }
    }

    /// The intervals carry what makes them *that* stage — `(routine instance, slot)` plus the
    /// half-open frames — so look_at_gates can tell two instances of one routine's stage apart instead
    /// of merging tasks on a shared frame pair.
    #[test]
    fn lock_look_at_intervals_carry_their_stage_identities() {
        let suppress = || {
            let mut t = stage(6, StageKind::LockLookAt, 0x89, *b"    ");
            t.stage.duration_frames = 24;
            t
        };
        let cast = ActiveScheduler::from_scheduler(&make_scheduler(*b"atk1", vec![suppress()]));
        assert_eq!(
            cast.lock_look_at_intervals_at(5).count(),
            0,
            "a stage covers nothing before it fires"
        );
        let fired = cast.lock_look_at_intervals_at(6).collect::<Vec<_>>();
        assert_eq!(
            fired
                .iter()
                .map(|i| (i.fire_frame, i.end_frame))
                .collect::<Vec<_>>(),
            vec![(6, 30)],
            "the operand is the interval length"
        );
        assert_eq!(cast.lock_look_at_intervals_at(29).count(), 1);
        assert_eq!(
            cast.lock_look_at_intervals_at(30).count(),
            0,
            "half-open at the end"
        );

        let mut not_a_suppression = stage(0, StageKind::AnimationLock, 0x59, *b"    ");
        not_a_suppression.stage.duration_frames = 60;
        let swing =
            ActiveScheduler::from_scheduler(&make_scheduler(*b"damg", vec![not_a_suppression]));
        assert_eq!(swing.lock_look_at_intervals_at(10).count(), 0);

        // Two instances of the same routine file produce identical frames and must not collide.
        let other = ActiveScheduler::from_scheduler(&make_scheduler(*b"atk1", vec![suppress()]));
        let other_fired = other.lock_look_at_intervals_at(6).collect::<Vec<_>>();
        assert_eq!(other_fired.len(), 1);
        assert_ne!(fired[0], other_fired[0]);
        assert_eq!(
            (fired[0].stage_slot, other_fired[0].stage_slot),
            (0, 0),
            "the slot is the stage index in each routine's own timeline"
        );

        let mut probe = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"atk1",
            vec![suppress()],
        )));
        for r in &mut probe.routines {
            r.elapsed = 6.0 / ROUTINE_FPS;
        }
        let now = probe.lock_look_at_intervals_now();
        assert_eq!(now.len(), 1);
        assert_eq!((now[0].fire_frame, now[0].end_frame), (6, 30));
    }

    /// Two instances of one routine running at once must keep separate look-lock identities: retiring
    /// the older one cannot disable the newer one's interval, and a later run gets fresh state rather
    /// than inheriting a released anchor.
    #[test]
    fn overlapping_look_locks_keep_instance_identity_after_retirement() {
        use crate::look_at_gates::{advance_look_at_locks, LOCK_WATCHDOG_DISTANCE_YALMS};
        const END_FRAME: u16 = 600;
        let mut lock = stage(0, StageKind::LockLookAt, 0x89, *b"    ");
        lock.stage.duration_frames = END_FRAME as i16;
        let active = ActiveScheduler::from_scheduler(&make_scheduler(*b"lock", vec![lock]));
        let mut scheds = ActiveSchedulers::one(active.clone());
        let mut tasks = Vec::new();
        assert!(advance_look_at_locks(
            &mut tasks,
            &scheds.lock_look_at_intervals_now(),
            Vec2::ZERO
        ));
        assert!(!advance_look_at_locks(
            &mut tasks,
            &scheds.lock_look_at_intervals_now(),
            Vec2::X * LOCK_WATCHDOG_DISTANCE_YALMS
        ));
        scheds.push(active.clone());
        let open = scheds.lock_look_at_intervals_now();
        assert_ne!(open[0].routine_instance, open[1].routine_instance);
        assert!(advance_look_at_locks(&mut tasks, &open, Vec2::ZERO));
        assert_eq!(tasks.len(), 2);
        let survivor = open[1];
        scheds.routines.remove(0);
        assert_eq!(scheds.lock_look_at_intervals_now(), vec![survivor]);
        assert!(advance_look_at_locks(
            &mut tasks,
            &scheds.lock_look_at_intervals_now(),
            Vec2::ZERO
        ));
        assert_eq!(tasks.len(), 1);
        scheds.routines.clear();
        assert!(!advance_look_at_locks(
            &mut tasks,
            &scheds.lock_look_at_intervals_now(),
            Vec2::ZERO
        ));
        assert!(tasks.is_empty());
        scheds.push(active);
        assert_ne!(
            scheds.lock_look_at_intervals_now()[0].routine_instance,
            survivor.routine_instance
        );
        assert!(advance_look_at_locks(
            &mut tasks,
            &scheds.lock_look_at_intervals_now(),
            Vec2::ZERO
        ));
    }

    /// Two lock stages firing on the same frame of one routine are two locks: sharing their frames must
    /// not merge them into a single task.
    #[test]
    fn same_frame_look_locks_keep_distinct_stage_identity() {
        const END_FRAME: u16 = 600;
        let mut lock = stage(0, StageKind::LockLookAt, 0x89, *b"    ");
        lock.stage.duration_frames = END_FRAME as i16;
        let active = ActiveScheduler::from_scheduler(&make_scheduler(*b"lock", vec![lock, lock]));
        let scheds = ActiveSchedulers::one(active);
        let open = scheds.lock_look_at_intervals_now();
        assert_eq!(open.len(), 2);
        assert_eq!(open[0].routine_instance, open[1].routine_instance);
        assert_ne!(open[0].stage_slot, open[1].stage_slot);
        let mut tasks = Vec::new();
        assert!(crate::look_at_gates::advance_look_at_locks(
            &mut tasks,
            &open,
            Vec2::ZERO
        ));
        assert_eq!(tasks.len(), 2);
    }

    // 0x2E is the movement twin of 0x59: same interval rules, a different lock. The 0x2E
    // parse stays data even though no routine locks a player's movement (record:
    // "Players are never movement-locked by a cast or a ranged aim").
    #[test]
    fn movement_lock_interval_is_independent_of_the_animation_lock() {
        let lock_stage = |frame: u32, kind: StageKind, raw: u8, dur: u16| -> TimedStage {
            let mut t = stage(frame, kind, raw, *b"    ");
            t.stage.duration_frames = dur as i16;
            t
        };
        let cast = ActiveScheduler::from_scheduler(&make_scheduler(
            *b"cate",
            vec![
                lock_stage(0, StageKind::AnimationLock, 0x59, 60),
                lock_stage(4, StageKind::MovementLock, 0x2E, 50),
            ],
        ));

        assert!(cast.locks_at(10), "the animation lock holds from frame 0");
        assert!(
            !cast.movement_locks_at(2),
            "the movement lock starts on its own frame"
        );
        assert!(cast.movement_locks_at(4));
        assert!(cast.movement_locks_at(53));
        assert!(
            !cast.movement_locks_at(54),
            "the movement interval is half-open at the end"
        );
        assert!(
            cast.locks_at(54),
            "the animation lock outlives the movement lock"
        );

        let anim_only = ActiveScheduler::from_scheduler(&make_scheduler(
            *b"ini1",
            vec![lock_stage(0, StageKind::AnimationLock, 0x07, 30)],
        ));
        assert!(
            !anim_only.movement_locks_at(10),
            "an animation-only routine never reads as a movement lock"
        );
    }

    // 0x75 SetModelVisibility: the hidden-slot set starts ranged-only (slot 2) - retail's
    // default (research/xim ActorModel.kt getHiddenSlotIds) - and each active stage sets its
    // slot for the interval, the later stage winning while both are live.
    #[test]
    fn hidden_model_slots_fold_the_ranged_default_with_the_active_overrides() {
        let vis_stage =
            |frame: u32, hidden: bool, slot: u16, if_engaged: bool, dur: u16| -> TimedStage {
                let mut t = stage(frame, StageKind::SetModelVisibility, 0x75, *b"    ");
                t.stage.duration_frames = dur as i16;
                t.stage.model_visibility = Some(ModelVisibility {
                    hidden,
                    slot,
                    if_engaged,
                });
                t
            };

        let idle = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"ini1",
            vec![stage(0, StageKind::AnimationLock, 0x59, *b"    ")],
        )));
        assert_eq!(
            idle.hidden_model_slots_now(false),
            [false, false, true, false, false]
        );

        let cast = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"cate",
            vec![
                vis_stage(0, true, 0, false, 30),
                vis_stage(10, false, 0, false, 30),
            ],
        )));
        for (frame, main_hidden) in [(0u32, true), (10, false), (30, false), (39, false)] {
            let mut probe = cast.clone();
            for r in &mut probe.routines {
                r.elapsed = frame as f32 / ROUTINE_FPS;
            }
            assert_eq!(
                probe.hidden_model_slots_now(false),
                [main_hidden, false, true, false, false],
                "frame {frame}"
            );
        }

        // An ifEngaged override applies only to an engaged actor (research/xim ActorModel.kt
        // getHiddenSlotIds ifEngaged gate).
        let engaged_only = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"atkr",
            vec![vis_stage(0, false, 2, true, 60)],
        )));
        assert_eq!(
            engaged_only.hidden_model_slots_now(false),
            [false, false, true, false, false]
        );
        assert_eq!(
            engaged_only.hidden_model_slots_now(true),
            [false, false, false, false, false]
        );

        let mut both = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"cate",
            vec![vis_stage(0, true, 1, false, 60)],
        )));
        both.push(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"damg",
            vec![vis_stage(0, false, 1, false, 60)],
        )));
        assert_eq!(
            both.hidden_model_slots_now(false),
            [false, false, true, false, false],
            "the later routine re-shows sub"
        );
    }

    // A one-frame 0x75 stage sets a slot's state (Gumbah's `init` calls `wof4` to hide the
    // slot 4 coupon); a longer stage is an interval and never latches.
    #[test]
    fn one_frame_visibility_stages_fold_into_slot_state() {
        let vis_stage = |frame: u32, hidden: bool, slot: u16, dur: u16| -> TimedStage {
            let mut t = stage(frame, StageKind::SetModelVisibility, 0x75, *b"    ");
            t.stage.duration_frames = dur as i16;
            t.stage.model_visibility = Some(ModelVisibility {
                hidden,
                slot,
                if_engaged: false,
            });
            t
        };
        let mut scheds = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"wof4",
            vec![vis_stage(0, true, 4, 1), vis_stage(0, true, 0, 30)],
        )));
        let mut state = [None; 5];
        scheds.fold_slot_toggles(&mut state);
        assert_eq!(state, [None, None, None, None, Some(true)]);

        scheds.push(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"won4",
            vec![vis_stage(0, false, 4, 1)],
        )));
        scheds.fold_slot_toggles(&mut state);
        assert_eq!(state[4], Some(false), "the newer routine shows the prop");
    }

    /// A routine's timeline ends when its last stage ends: a trailing AnimationLock longer than
    /// the post-finish TTL must not be retired (and its lock released) while it still holds.
    #[test]
    fn last_frame_covers_a_trailing_lock_duration() {
        let mut lock = stage(0, StageKind::AnimationLock, 0x07, *b"    ");
        lock.stage.duration_frames = 300;
        let held = ActiveScheduler::from_scheduler(&make_scheduler(
            *b"ini1",
            vec![
                stage(0, StageKind::SoundOnCaster, 0x53, *b"snd1"),
                lock,
                stage(40, StageKind::SoundOnCaster, 0x53, *b"snd2"),
            ],
        ));
        assert_eq!(held.last_frame(), 300);
        assert!(held.locks_at(299));
        assert!(!held.locks_at(300));
    }

    // Every completion routine ends in a 0x2B DamageCallback (a spell's `mdam`), so a melee
    // reaction armed by the swing must not be consumed by an unrelated routine reaching its
    // callback first. The DamageCallback dispatcher gates on this pairing.
    #[test]
    fn pending_hit_reaction_is_bound_to_the_scheduler_that_armed_it() {
        let pending = PendingHitReaction {
            resolution: ffxi_proto::melee::ActionResolution::Hit,
            outcome: ffxi_proto::melee::ResultOutcome::default(),
            offhand_context: Some(false),
            armed_by: *b"atk0",
        };
        assert_eq!(pending.armed_by, *b"atk0");
        assert_ne!(
            pending.armed_by, *b"mdam",
            "a spell's mdam must not match a melee-armed reaction"
        );
    }

    /// The fall-over window: pending from insertion until the first Motion stage fires; routines
    /// without a Motion stage (instant-corpse fallback models) are not reported, nor are routines
    /// under any other name.
    #[test]
    fn dead_fall_over_pending_tracks_the_first_motion() {
        let mut scheds = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"dead",
            vec![
                stage(0, StageKind::SoundOnCaster, 0x53, *b"vded"),
                stage(0, StageKind::Motion, 0x05, *b"ded?"),
                stage(100, StageKind::Motion, 0x05, *b"cor0"),
            ],
        )));
        assert!(
            scheds.dead_fall_over_pending(),
            "queued with the fall-over unfired"
        );

        scheds.routines[0].cursor = 2;
        assert!(
            !scheds.dead_fall_over_pending(),
            "the frame-0 tick fired both stages, so the fall-over has started"
        );

        let bare = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"dead",
            vec![stage(0, StageKind::SoundOnCaster, 0x53, *b"vded")],
        )));
        assert!(
            !bare.dead_fall_over_pending(),
            "no Motion stage, never pending"
        );

        let other = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"damg",
            vec![stage(0, StageKind::Motion, 0x05, *b"gud?")],
        )));
        assert!(
            !other.dead_fall_over_pending(),
            "only the `dead` routine reports"
        );
    }

    // The switch grammar daml ships (ROM/0/0.DAT @0x80be0): one wrapper open, then sibling
    // cases of [field word, value word, terminator, BranchTrue, body open, call, close,
    // endmark], trailing over-closes. evaluate_switch must pick exactly the matching case's
    // call.
    #[test]
    fn a_killing_blow_keeps_only_the_hit_spark() {
        assert_eq!(
            killing_blow_spark_routines(&[*b"damg"]),
            vec![*b"chit"],
            "a hit result keeps the spark chain"
        );
        assert!(killing_blow_spark_routines(&[*b"mis0"]).is_empty());
        assert!(killing_blow_spark_routines(&[]).is_empty());
    }

    #[test]
    fn evaluate_switch_runs_the_dat_branch_table() {
        let mut stages = vec![cf_stage(0, CONTROL_FLOW_BLOCK_OPEN, None, None)];
        for (value, name) in [
            (0u32, *b"ldam"),
            (1, *b"sway"),
            (2, *b"gurd"),
            (3, *b"pary"),
        ] {
            stages.push(cf_stage(
                0,
                CONTROL_FLOW_CONDITION,
                Some(CF_FIELD_SELECTOR_OP),
                Some(Some(HIT_FIELD_RESOLUTION)),
            ));
            stages.push(cf_stage(
                0,
                CONTROL_FLOW_CONDITION,
                Some(CF_COMPARE_VALUE_OP),
                Some(Some(value)),
            ));
            stages.push(cf_stage(
                0,
                CONTROL_FLOW_CONDITION,
                Some(EQUALITY_TERMINATOR),
                None,
            ));
            stages.push(cf_stage(0, CONTROL_FLOW_BRANCH_TRUE, None, None));
            stages.push(cf_stage(0, CONTROL_FLOW_BLOCK_OPEN, None, None));
            stages.push(stage(0, StageKind::SubRoutineOnTarget, 0x09, name));
            stages.push(cf_stage(0, CONTROL_FLOW_BLOCK_CLOSE, None, None));
            stages.push(cf_stage(0, CONTROL_FLOW_BRANCH_FALSE, None, None));
        }
        for _ in 0..5 {
            stages.push(cf_stage(0, CONTROL_FLOW_BLOCK_CLOSE, None, None)); // trailing closes
        }
        let scheds = vec![make_scheduler(*b"daml", stages)];
        let lookup = RoutineLookup::new().with_dat(&scheds);
        let ctx = |resolution: u32| HitContext {
            resolution,
            info: 0,
            attacker_id: 0,
            offhand_context: Some(false),
        };

        assert_eq!(
            evaluate_switch(&lookup, b"daml", &ctx(0), UnknownFieldPolicy::Random),
            vec![*b"ldam"]
        );
        assert_eq!(
            evaluate_switch(&lookup, b"daml", &ctx(1), UnknownFieldPolicy::Random),
            vec![*b"sway"]
        );
        assert_eq!(
            evaluate_switch(&lookup, b"daml", &ctx(2), UnknownFieldPolicy::Random),
            vec![*b"gurd"]
        );
        assert_eq!(
            evaluate_switch(&lookup, b"daml", &ctx(3), UnknownFieldPolicy::Random),
            vec![*b"pary"]
        );
        // No case matches: an out-of-range resolution plays nothing.
        assert!(evaluate_switch(&lookup, b"daml", &ctx(7), UnknownFieldPolicy::Random).is_empty());
    }

    #[test]
    fn evaluate_switch_nested_test_with_else() {
        let mut stages = vec![cf_stage(0, CONTROL_FLOW_BLOCK_OPEN, None, None)];
        stages.push(cf_stage(
            0,
            CONTROL_FLOW_CONDITION,
            Some(CF_FIELD_SELECTOR_OP),
            Some(Some(HIT_FIELD_RESOLUTION)),
        ));
        stages.push(cf_stage(
            0,
            CONTROL_FLOW_CONDITION,
            Some(CF_COMPARE_VALUE_OP),
            Some(Some(0)), // resolution == Hit
        ));
        stages.push(cf_stage(
            0,
            CONTROL_FLOW_CONDITION,
            Some(EQUALITY_TERMINATOR),
            None,
        ));
        stages.push(cf_stage(0, CONTROL_FLOW_BRANCH_TRUE, None, None));
        stages.push(cf_stage(0, CONTROL_FLOW_BLOCK_OPEN, None, None));
        stages.push(cf_stage(
            0,
            CONTROL_FLOW_CONDITION,
            Some(CF_FIELD_SELECTOR_OP),
            Some(Some(HIT_FIELD_INFO)),
        ));
        stages.push(cf_stage(
            0,
            CONTROL_FLOW_CONDITION,
            Some(CF_COMPARE_VALUE_OP),
            Some(Some(1)), // info == Defeated
        ));
        stages.push(cf_stage(
            0,
            CONTROL_FLOW_CONDITION,
            Some(EQUALITY_TERMINATOR),
            None,
        ));
        stages.push(cf_stage(0, CONTROL_FLOW_BRANCH_TRUE, None, None));
        stages.push(cf_stage(0, CONTROL_FLOW_BLOCK_OPEN, None, None));
        stages.push(stage(0, StageKind::SubRoutineOnTarget, 0x09, *b"damh"));
        stages.push(cf_stage(0, CONTROL_FLOW_BLOCK_CLOSE, None, None));
        stages.push(cf_stage(0, CONTROL_FLOW_BRANCH_FALSE, None, None));
        stages.push(cf_stage(0, CONTROL_FLOW_BLOCK_OPEN, None, None)); // ELSE of the inner test
        stages.push(stage(0, StageKind::SubRoutineOnTarget, 0x09, *b"damg"));
        stages.push(cf_stage(0, CONTROL_FLOW_BLOCK_CLOSE, None, None));
        for _ in 0..3 {
            stages.push(cf_stage(0, CONTROL_FLOW_BLOCK_CLOSE, None, None));
        }
        let scheds = vec![make_scheduler(*b"dam0", stages)];
        let lookup = RoutineLookup::new().with_dat(&scheds);

        assert_eq!(
            evaluate_switch(
                &lookup,
                b"dam0",
                &HitContext {
                    resolution: 0,
                    info: 1,
                    attacker_id: 0,
                    offhand_context: Some(false),
                },
                UnknownFieldPolicy::Random
            ),
            vec![*b"damh"]
        );
        assert_eq!(
            evaluate_switch(
                &lookup,
                b"dam0",
                &HitContext {
                    resolution: 0,
                    info: 0,
                    attacker_id: 0,
                    offhand_context: Some(false),
                },
                UnknownFieldPolicy::Random
            ),
            vec![*b"damg"]
        );
        // A non-Hit resolution skips the whole arm.
        assert!(evaluate_switch(
            &lookup,
            b"dam0",
            &HitContext {
                resolution: 1,
                info: 0,
                attacker_id: 0,
                offhand_context: Some(false),
            },
            UnknownFieldPolicy::Random
        )
        .is_empty());
    }

    const EQUALITY_TERMINATOR: u32 = 0x0C;

    // One sibling case of a switch: [field, value, operator] BranchTrue, body open, call,
    // close, endmark.
    fn switch_case(field: u32, value: u32, operator: u32, call: [u8; 4]) -> Vec<TimedStage> {
        vec![
            cf_stage(
                0,
                CONTROL_FLOW_CONDITION,
                Some(CF_FIELD_SELECTOR_OP),
                Some(Some(field)),
            ),
            cf_stage(
                0,
                CONTROL_FLOW_CONDITION,
                Some(CF_COMPARE_VALUE_OP),
                Some(Some(value)),
            ),
            cf_stage(0, CONTROL_FLOW_CONDITION, Some(operator), None),
            cf_stage(0, CONTROL_FLOW_BRANCH_TRUE, None, None),
            cf_stage(0, CONTROL_FLOW_BLOCK_OPEN, None, None),
            stage(0, StageKind::SubRoutine, 0x03, call),
            cf_stage(0, CONTROL_FLOW_BLOCK_CLOSE, None, None),
            cf_stage(0, CONTROL_FLOW_BRANCH_FALSE, None, None),
        ]
    }

    fn wrapped_switch(name: [u8; 4], cases: Vec<Vec<TimedStage>>) -> Scheduler {
        let mut stages = vec![cf_stage(0, CONTROL_FLOW_BLOCK_OPEN, None, None)];
        stages.extend(cases.into_iter().flatten());
        stages.push(cf_stage(0, CONTROL_FLOW_BLOCK_CLOSE, None, None));
        make_scheduler(name, stages)
    }

    fn info_ctx(info: u32) -> HitContext {
        HitContext {
            resolution: 0,
            info,
            attacker_id: 0,
            offhand_context: Some(false),
        }
    }

    // .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Conditions selecting reactions
    // crtl's gate is a mask test on result information; the equality case after it pins that the
    // mask operator does not leak into the next test.
    #[test]
    fn evaluate_switch_mask_test_matches_any_set_bit() {
        const MASKED: [u8; 4] = *b"msk0";
        const EQUAL: [u8; 4] = *b"equ0";
        let critical = u32::from(ffxi_proto::melee::INFO_CRITICAL_HIT);
        let defeated = u32::from(ffxi_proto::melee::INFO_DEFEATED);
        let scheds = vec![wrapped_switch(
            *b"crtl",
            vec![
                switch_case(HIT_FIELD_INFO, critical, CF_MASK_TEST_OP, MASKED),
                switch_case(HIT_FIELD_INFO, critical, EQUALITY_TERMINATOR, EQUAL),
            ],
        )];
        let lookup = RoutineLookup::new().with_dat(&scheds);
        for (info, expected) in [
            (0, vec![]),
            (defeated, vec![]),
            (critical, vec![MASKED, EQUAL]),
            (critical | defeated, vec![MASKED]),
        ] {
            for policy in [UnknownFieldPolicy::Match, UnknownFieldPolicy::Random] {
                assert_eq!(
                    evaluate_switch(&lookup, b"crtl", &info_ctx(info), policy),
                    expected,
                    "info={info:#X}"
                );
            }
        }
    }

    // .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Conditions selecting reactions
    #[test]
    fn evaluate_switch_offhand_selector_routes_damh_vs_damg() {
        let mut stages = vec![
            cf_stage(
                0,
                CONTROL_FLOW_CONDITION,
                Some(CF_FIELD_SELECTOR_OP),
                Some(Some(HIT_FIELD_OFFHAND_CONTEXT)),
            ),
            cf_stage(
                0,
                CONTROL_FLOW_CONDITION,
                Some(CF_COMPARE_VALUE_OP),
                Some(Some(u32::from(true))),
            ),
            cf_stage(0, CONTROL_FLOW_CONDITION, Some(EQUALITY_TERMINATOR), None),
            cf_stage(0, CONTROL_FLOW_BRANCH_TRUE, None, None),
            cf_stage(0, CONTROL_FLOW_BLOCK_OPEN, None, None),
            stage(0, StageKind::SubRoutineOnTarget, 0x09, *b"damh"),
            cf_stage(0, CONTROL_FLOW_BLOCK_CLOSE, None, None),
            cf_stage(0, CONTROL_FLOW_BRANCH_FALSE, None, None),
            cf_stage(0, CONTROL_FLOW_BLOCK_OPEN, None, None),
            stage(0, StageKind::SubRoutineOnTarget, 0x09, *b"damg"),
            cf_stage(0, CONTROL_FLOW_BLOCK_CLOSE, None, None),
        ];
        stages.insert(0, cf_stage(0, CONTROL_FLOW_BLOCK_OPEN, None, None));
        stages.push(cf_stage(0, CONTROL_FLOW_BLOCK_CLOSE, None, None));
        let scheds = vec![make_scheduler(*b"dam0", stages)];
        let lookup = RoutineLookup::new().with_dat(&scheds);
        let ctx = |offhand_context| HitContext {
            resolution: 0,
            info: 0,
            attacker_id: 0,
            offhand_context,
        };
        for policy in [UnknownFieldPolicy::Match, UnknownFieldPolicy::Random] {
            assert_eq!(
                evaluate_switch(&lookup, b"dam0", &ctx(Some(true)), policy),
                vec![*b"damh"]
            );
            assert_eq!(
                evaluate_switch(&lookup, b"dam0", &ctx(Some(false)), policy),
                vec![*b"damg"]
            );
        }
        assert_eq!(
            evaluate_switch(&lookup, b"dam0", &ctx(None), UnknownFieldPolicy::Match),
            vec![*b"damh"],
            "an unclassified offhand context takes the caller's Match fallback"
        );
        let random = evaluate_switch(&lookup, b"dam0", &ctx(None), UnknownFieldPolicy::Random);
        assert!(
            random == vec![*b"damh"] || random == vec![*b"damg"],
            "the Random fallback still picks exactly one arm: {random:?}"
        );
    }

    // .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Conditions selecting reactions
    #[test]
    fn attacker_class_selector_reads_the_server_id_high_byte() {
        let ctx = |attacker_id| HitContext {
            resolution: 0,
            info: 0,
            attacker_id,
            offhand_context: Some(false),
        };
        assert_eq!(ctx(0).field(HIT_FIELD_ATTACKER_IS_PLAYER), Some(1));
        assert_eq!(
            ctx(ffxi_dat::npc_names::compose_id(0, 1)).field(HIT_FIELD_ATTACKER_IS_PLAYER),
            Some(0)
        );
    }

    // No swing - a left swing or kick included - may open dam0's sbNN blocks, under either
    // fallback: the selector has no established input.
    #[test]
    fn dam0_block_selector_never_opens_an_sb_block() {
        let blocks: Vec<([u8; 4], u32)> = (1..=3)
            .map(|value| ([b's', b'b', b'0', b'0' + value as u8 - 1], value))
            .collect();
        let scheds = vec![wrapped_switch(
            *b"dam0",
            blocks
                .iter()
                .map(|&(name, value)| {
                    switch_case(
                        HIT_FIELD_DAM0_BLOCK_SELECTOR,
                        value,
                        EQUALITY_TERMINATOR,
                        name,
                    )
                })
                .collect(),
        )];
        let lookup = RoutineLookup::new().with_dat(&scheds);
        for offhand_context in [Some(true), Some(false), None] {
            let ctx = HitContext {
                resolution: 0,
                info: 0,
                attacker_id: 0,
                offhand_context,
            };
            assert_eq!(
                ctx.field(HIT_FIELD_DAM0_BLOCK_SELECTOR),
                Some(HIT_FIELD_UNRESOLVED_VALUE)
            );
            assert!(evaluate_switch(&lookup, b"dam0", &ctx, UnknownFieldPolicy::Match).is_empty());
            for _ in 0..64 {
                assert!(
                    evaluate_switch(&lookup, b"dam0", &ctx, UnknownFieldPolicy::Random).is_empty()
                );
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn offhand_rule_gap_names_only_install_level_causes() {
        use ffxi_dat::client_profile::{ClientProfile, KNOWN_CLIENTS};
        let unknown = offhand_rule_gap(&ClientProfile::default(), true).expect("unknown client");
        assert!(unknown.contains("unrecognised"), "{unknown}");
        let profile = |row| ClientProfile {
            known: Some(row),
            ..ClientProfile::default()
        };
        let ruleless = KNOWN_CLIENTS
            .iter()
            .find(|c| c.offhand_model_rule.is_none())
            .expect("a row without a measured offhand rule");
        let gap = offhand_rule_gap(&profile(ruleless), true).expect("rule-less row");
        assert!(gap.contains(ruleless.name), "{gap}");
        let ruled = KNOWN_CLIENTS
            .iter()
            .find(|c| c.offhand_model_rule.is_some())
            .expect("a row with a measured offhand rule");
        assert_eq!(offhand_rule_gap(&profile(ruled), true), None);
        let gap = offhand_rule_gap(&profile(ruled), false).expect("missing dll");
        assert!(gap.contains(ruled.name), "{gap}");
    }

    // A minimal install: base VTABLE/FTABLE claiming file id 0 for ROM/0/0.DAT (ffxi-dat
    // vtable.rs / ftable.rs layouts), removed on drop.
    #[cfg(not(target_arch = "wasm32"))]
    struct SynthInstall {
        dir: std::path::PathBuf,
        root: Arc<ffxi_dat::DatRoot>,
    }

    #[cfg(not(target_arch = "wasm32"))]
    impl SynthInstall {
        const FTABLE: &'static str = "FTABLE.DAT";

        fn new(tag: &str, claims_global_dir: bool, global_dir: Option<&[u8]>) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "kuluu-render-{tag}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let base_rom = u8::from(claims_global_dir);
            std::fs::write(
                dir.join(ffxi_dat::install_detect::VTABLE_MARKER),
                [base_rom],
            )
            .unwrap();
            std::fs::write(dir.join(Self::FTABLE), 0u16.to_le_bytes()).unwrap();
            if let Some(body) = global_dir {
                let loc_dir = dir.join("ROM").join("0");
                std::fs::create_dir_all(&loc_dir).unwrap();
                std::fs::write(loc_dir.join("0.DAT"), body).unwrap();
            }
            let root = Arc::new(ffxi_dat::DatRoot::open(&dir).expect("synthetic install opens"));
            Self { dir, root }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    impl Drop for SynthInstall {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn global_effect_dir_reports_every_primary_failure() {
        assert_eq!(read_global_effect_dir(None).failure, None);
        for (tag, claims, body, reason) in [
            ("unresolved", false, None, "does not resolve"),
            ("unreadable", true, None, "is unreadable"),
            ("empty", true, Some(&[][..]), "holds no schedulers"),
        ] {
            let install = SynthInstall::new(tag, claims, body);
            let load = read_global_effect_dir(Some(install.root.as_ref()));
            assert!(load.schedulers.is_empty(), "{tag}");
            let failure = load
                .failure
                .unwrap_or_else(|| panic!("{tag} must be reported"));
            assert!(failure.contains(reason), "{tag}: {failure}");
        }
    }

    // The weapon-skill ready cylinder `eisy/ei31` authors 0x80 at its base ring. The resident
    // reference copy keeps that byte, so the loaded mesh carries 0x80/255, not the doubled 1.0.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn installed_primary_global_meshes_keep_raw_vertex_colors() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let load = read_global_effect_dir(Some(&root));
        let mesh = load
            .assets
            .d3m(*b"eisy", b"ei31")
            .expect("ROM/0/0 eisy holds ei31");
        let base = mesh.vertices[0].color;
        let raw = 128.0 / 255.0;
        for c in base {
            assert!((c - raw).abs() < 1e-6, "{base:?}");
        }
        let far = mesh.vertices[2].color;
        assert_eq!(far[..3], [0.0; 3]);
        assert!((far[3] - raw).abs() < 1e-6, "{far:?}");
    }

    // Wasp Sting's effect DAT 0x81EA authors its `2111` mesh at 80808080. The reference reads
    // the file on demand and keeps that byte, so the loaded mesh carries 0x80/255.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn installed_action_dat_meshes_keep_raw_vertex_colors() {
        const WASP_STING_EFFECT_DAT: u32 = 0x81EA;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let parsed = load_action_dat(Some(Arc::new(root)), WASP_STING_EFFECT_DAT);
        let mesh = parsed
            .assets
            .d3ms
            .get(b"2111")
            .expect("0x81EA holds mesh 2111");
        let raw = 128.0 / 255.0;
        for v in &mesh.vertices {
            for c in v.color {
                assert!((c - raw).abs() < 1e-6, "{:?}", v.color);
            }
        }
    }

    // The secondary global file (ROM/1/0.DAT) is read at startup like the primary, and it holds
    // no D3m mesh at all, so it has no vertex colours to scale.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn installed_secondary_global_file_carries_no_d3m_meshes() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let assets = read_global_effect_secondary(Some(&root));
        assert!(!assets.mmbs.is_empty(), "the secondary half did not load");
        assert!(assets.d3ms.is_empty() && assets.d3ms_by_dir.is_empty());
    }

    // A zone-load file keeps the doubled byte/128 form; any other file gets byte/255.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn d3m_load_context_doubles_only_zone_load_meshes() {
        const MESH: [u8; 4] = *b"arf1";
        let authored = 0x40 as f32 / ffxi_dat::d3m::VERTEX_COLOR_DIVISOR;
        let mesh = ffxi_dat::d3m::D3m {
            name: MESH,
            num_triangles: 1,
            texture_name: [b' '; 16],
            vertices: vec![
                ffxi_dat::d3m::D3mVertex {
                    pos: [0.0; 3],
                    normal: [0.0, 1.0, 0.0],
                    color: [authored; 4],
                    uv: [0.0; 2],
                };
                3
            ],
        };
        let assets_for = |load| {
            let mut assets = ActionAssets::default();
            assets.d3ms.insert(MESH, mesh.clone());
            assets.d3ms_by_dir.insert((*b"soke", MESH), mesh.clone());
            assets.apply_d3m_load_context(load);
            assets
        };
        let zone = assets_for(EffectFileLoad::ZoneLoad);
        let other = assets_for(EffectFileLoad::OutsideZoneLoad);
        for (assets, want) in [(&zone, 0x40 as f32 / 128.0), (&other, 0x40 as f32 / 255.0)] {
            for d3m in [&assets.d3ms[&MESH], &assets.d3ms_by_dir[&(*b"soke", MESH)]] {
                for c in d3m.vertices[0].color {
                    assert!((c - want).abs() < 1e-6, "{c} != {want}");
                }
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn unreadable_global_effect_dir_leaves_a_failure_resource() {
        const POLL_UPDATES: usize = 1000;
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let install = SynthInstall::new("failure-resource", true, None);
        let mut app = App::new();
        app.insert_resource(ActionDatRoot(Some(install.root.clone())))
            .add_systems(Startup, load_global_effect_dir)
            .add_systems(Update, poll_global_effect_dir);
        for _ in 0..POLL_UPDATES {
            app.update();
            if app.world().contains_resource::<GlobalEffectDir>() {
                break;
            }
            std::thread::yield_now();
        }
        assert!(app.world().contains_resource::<GlobalEffectDir>());
        let failure = app
            .world()
            .get_resource::<GlobalEffectDirFailure>()
            .expect("the failed load stays observable");
        assert!(failure.0.contains("is unreadable"), "{}", failure.0);
    }

    // .agents/skills/retail-observe/references/2026-10-04-dam0-offhand-context.md Offhand appearance classification is build-scoped
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn offhand_context_is_unclassified_on_an_unmeasured_install() {
        let install = SynthInstall::new("ruleless", true, None);
        assert!(install.root.profile().known.is_none());
        let look = kuluu_snapshot::EntityLook::Equipped {
            face: 0,
            race: *crate::look_resolver::PC_LOOK_RACES.start(),
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        assert_eq!(
            resolved_offhand_context(
                Some(*b"bti0"),
                Some(&look),
                Some(install.root.as_ref()),
                None
            ),
            None
        );
        assert_eq!(
            resolved_offhand_context(
                Some(*b"ati0"),
                Some(&look),
                Some(install.root.as_ref()),
                None
            ),
            Some(false)
        );
    }

    #[test]
    fn real_dat_dam0_selects_reaction_from_offhand_context() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loc = root.resolve(GLOBAL_EFFECT_DIR_FILE_ID).expect("global DAT");
        let bytes = std::fs::read(loc.path_under(&root)).expect("global DAT bytes");
        let (schedulers, _assets, _report, _cameras) = parse_action_bytes_reporting(&bytes);
        let lookup = RoutineLookup::new().with_dat(&schedulers);

        // .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Conditions selecting reactions
        let critical = u32::from(ffxi_proto::melee::INFO_CRITICAL_HIT);
        let defeated = u32::from(ffxi_proto::melee::INFO_DEFEATED);
        for offhand in [false, true] {
            for info in [0, critical, defeated, critical | defeated] {
                let ctx = HitContext {
                    resolution: 0,
                    info,
                    attacker_id: 0,
                    offhand_context: Some(offhand),
                };
                for policy in [UnknownFieldPolicy::Match, UnknownFieldPolicy::Random] {
                    assert_eq!(
                        evaluate_switch(&lookup, b"dam0", &ctx, policy),
                        vec![if offhand { *b"damh" } else { *b"damg" }],
                        "offhand={offhand} info={info}"
                    );
                }
            }
        }
        // Miss/Guard/Parry/Block -> sway/gurd/pary/gur1.
        assert_eq!(
            evaluate_switch(
                &lookup,
                b"dam0",
                &HitContext {
                    resolution: 1,
                    info: 0,
                    attacker_id: 0,
                    offhand_context: Some(false),
                },
                UnknownFieldPolicy::Random
            ),
            vec![*b"sway"]
        );
        assert_eq!(
            evaluate_switch(
                &lookup,
                b"dam0",
                &HitContext {
                    resolution: 2,
                    info: 0,
                    attacker_id: 0,
                    offhand_context: Some(false),
                },
                UnknownFieldPolicy::Random
            ),
            vec![*b"gurd"]
        );
        assert_eq!(
            evaluate_switch(
                &lookup,
                b"dam0",
                &HitContext {
                    resolution: 3,
                    info: 0,
                    attacker_id: 0,
                    offhand_context: Some(false),
                },
                UnknownFieldPolicy::Random
            ),
            vec![*b"pary"]
        );
        assert_eq!(
            evaluate_switch(
                &lookup,
                b"dam0",
                &HitContext {
                    resolution: 4,
                    info: 0,
                    attacker_id: 0,
                    offhand_context: Some(false),
                },
                UnknownFieldPolicy::Random
            ),
            vec![*b"gur1"]
        );
        // .agents/skills/retail-observe/references/2026-10-04-melee-damage-dispatch.md Conditions selecting reactions
        for (attacker_id, expected) in [
            (0, *b"hi14"),
            (ffxi_dat::npc_names::compose_id(0, 1), *b"hi29"),
        ] {
            assert_eq!(
                evaluate_switch(
                    &lookup,
                    b"crtl",
                    &HitContext {
                        resolution: 0,
                        info: ffxi_proto::melee::INFO_CRITICAL_HIT.into(),
                        attacker_id,
                        offhand_context: Some(false),
                    },
                    UnknownFieldPolicy::Match,
                ),
                vec![expected],
                "critical effect for attacker {attacker_id:#X}"
            );
        }
    }

    // .agents/skills/retail-observe/references/2026-10-04-dam0-offhand-context.md Supported rule
    #[test]
    fn real_install_offhand_context_uses_resolved_name_and_validated_look() {
        const OFFHAND_PINNED_QUALIFYING_MODEL: u16 = 64;
        const OFFHAND_PINNED_TAGGED_MODEL: u16 = 0x7040;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        if let Some(gap) = offhand_rule_gap(root.profile(), true) {
            eprintln!("SKIP (offhand rule): {}: {gap}", root.root().display());
            return;
        }
        let dll = main_dll_for_root(root.root()).expect("installed equipment tables");
        let race = *crate::look_resolver::PC_LOOK_RACES.start();
        let look = |sub| kuluu_snapshot::EntityLook::Equipped {
            face: 0,
            race,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub,
            ranged: 0,
        };
        let qualifying = look(OFFHAND_PINNED_TAGGED_MODEL);
        assert_eq!(
            crate::look_resolver::offhand_model_id(&dll, OFFHAND_PINNED_TAGGED_MODEL, race),
            Some(OFFHAND_PINNED_QUALIFYING_MODEL)
        );
        assert_eq!(
            resolved_offhand_context(Some(*b"bti0"), Some(&qualifying), Some(&root), Some(&dll)),
            Some(true)
        );
        assert_eq!(
            resolved_offhand_context(Some(*b"ati0"), Some(&qualifying), Some(&root), Some(&dll)),
            Some(false)
        );
        assert_eq!(
            resolved_offhand_context(None, Some(&qualifying), Some(&root), Some(&dll)),
            Some(false)
        );
        assert_eq!(
            resolved_offhand_context(Some(*b"bti0"), Some(&look(0)), Some(&root), Some(&dll)),
            Some(false)
        );
        assert_eq!(
            resolved_offhand_context(
                Some(*b"bti0"),
                Some(&look(u16::MAX)),
                Some(&root),
                Some(&dll)
            ),
            Some(false)
        );
        assert_eq!(
            resolved_offhand_context(Some(*b"bti0"), None, Some(&root), Some(&dll)),
            None
        );
        assert_eq!(
            resolved_offhand_context(Some(*b"bti0"), Some(&qualifying), Some(&root), None),
            None
        );
    }

    // .agents/skills/retail-observe/references/2026-10-04-crtl-condition-grammar.md Required outcomes
    #[test]
    fn real_dat_crtl_respects_critical_mask_for_both_attacker_classes() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let location = root.resolve(GLOBAL_EFFECT_DIR_FILE_ID).expect("global DAT");
        let bytes = std::fs::read(location.path_under(&root)).expect("global DAT bytes");
        let (schedulers, _, _, _) = parse_action_bytes_reporting(&bytes);
        let lookup = RoutineLookup::new().with_dat(&schedulers);
        let critical = u32::from(ffxi_proto::melee::INFO_CRITICAL_HIT);
        let defeated = u32::from(ffxi_proto::melee::INFO_DEFEATED);
        for (attacker_id, expected) in [
            (0, *b"hi14"),
            (ffxi_dat::npc_names::compose_id(0, 1), *b"hi29"),
        ] {
            for info in [0, defeated, critical, critical | defeated] {
                for policy in [UnknownFieldPolicy::Match, UnknownFieldPolicy::Random] {
                    let actual = evaluate_switch(
                        &lookup,
                        b"crtl",
                        &HitContext {
                            resolution: 0,
                            info,
                            attacker_id,
                            offhand_context: Some(false),
                        },
                        policy,
                    );
                    let expected = if info & critical != 0 {
                        vec![expected]
                    } else {
                        Vec::new()
                    };
                    assert_eq!(actual, expected, "attacker={attacker_id:#X} info={info}");
                }
            }
        }
    }

    // effects_only_merged names the merged timeline after the first routine that resolved, which
    // is what a stage event reports as its scheduler — the value the reaction is armed with.
    #[test]
    fn merged_scheduler_reports_its_first_resolved_routine_as_its_name() {
        let voice = make_scheduler(*b"atk0", vec![stage(0, StageKind::Motion, 0x01, *b"at0?")]);
        let swing = make_scheduler(*b"ati0", vec![stage(2, StageKind::Motion, 0x01, *b"ati?")]);
        let dat = [voice, swing];
        let lookup = RoutineLookup::new().with_dat(&dat);

        let merged = ActiveScheduler::effects_only_merged(&lookup, &[*b"atk0", *b"ati0"]).unwrap();
        assert_eq!(merged.name(), *b"atk0");

        let only_swing =
            ActiveScheduler::effects_only_merged(&lookup, &[*b"zzzz", *b"ati0"]).unwrap();
        assert_eq!(
            only_swing.name(),
            *b"ati0",
            "an absent voice routine leaves the swing as the merged name"
        );
    }

    #[test]
    fn current_frame_advances_by_fps() {
        let sched = make_scheduler(*b"main", vec![]);
        let mut a = ActiveScheduler::from_scheduler(&sched);
        a.elapsed = 0.5;
        assert_eq!(a.current_frame(), 30);
        a.elapsed = 1.0;
        assert_eq!(a.current_frame(), 60);
    }

    // research/xim util/Fps.kt `internalFps = 60.0` is the clock effect routines and particle
    // generators are authored against; poc/ActorManager.kt updateAll halves it — and only it — for
    // skeletal animation. Neither constant may be "fixed" without the other.
    #[test]
    fn routine_clock_is_double_the_skeleton_clock() {
        assert_eq!(ROUTINE_FPS, 60.0);
        assert_eq!(crate::ffxi_actor_render::FRAME_RATE, 30.0);
        assert_eq!(
            ROUTINE_FPS,
            SKELETON_FRAME_DIVISOR * crate::ffxi_actor_render::FRAME_RATE
        );
    }

    // A stage authored 60 frames after its predecessor lands one second later, not two.
    #[test]
    fn stage_delay_60_fires_after_one_second() {
        const DELAY_FRAMES: u32 = 60;
        let sched = make_scheduler(
            *b"main",
            vec![
                stage(0, StageKind::SoundOnCaster, 0x53, *b"snd0"),
                stage(DELAY_FRAMES, StageKind::SoundOnCaster, 0x53, *b"snd1"),
            ],
        );
        let mut a = ActiveScheduler::from_scheduler(&sched);

        a.elapsed = 0.9;
        assert_eq!(a.current_frame(), 54);
        assert!(a.current_frame() < DELAY_FRAMES);

        a.elapsed = 1.05;
        assert!(a.current_frame() >= DELAY_FRAMES);
    }

    // Retail-byte fixture (skips without an install): Cure's effect DAT (file 2801 = 0xAF1) runs
    // its target routine `tgt0` out to frame 239 — 3.98 s at the authored 60 fps. That frame is
    // the routine's own `totalDelay` header field (research/xim EffectRoutineParser.kt read), the
    // DAT's independent statement of its length, which the summed stage delays must reproduce.
    #[test]
    fn real_dat_cure_target_routine_completes_in_retail_wall_time() {
        const CURE_FILE: u32 = 2801;
        const TGT0_LAST_FRAME: u32 = 239;
        const TGT0_SECS: f32 = 3.983;

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(CURE_FILE) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let (schedulers, _, _) = parse_action_bytes(&bytes);
        let tgt0 = schedulers
            .iter()
            .find(|s| &s.name == b"tgt0")
            .expect("cure DAT has a tgt0 routine");
        let last = tgt0.stages.last().expect("tgt0 has stages").frame;
        assert_eq!(last, TGT0_LAST_FRAME);
        let secs = last as f32 / ROUTINE_FPS;
        assert!(
            (secs - TGT0_SECS).abs() < 0.1,
            "cure tgt0 runs {secs}s, retail authors {TGT0_SECS}s"
        );
    }

    /// A level-up event defers the lvup effect DAT's `main` on the leveling player; an untracked
    /// id defers nothing (the miss path would load a file for no entity).
    #[test]
    fn level_up_event_defers_the_lvup_effect_on_the_leveling_player() {
        const PLAYER: u32 = 0x010E_704F;
        const UNTRACKED: u32 = 0x010E_9999;

        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.init_resource::<crate::snapshot::EventLog>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<ActionDatCache>()
            .add_systems(Update, dispatch_level_up);

        let player = app.world_mut().spawn(Transform::default()).id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(PLAYER, player);

        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::LevelUp { player_id: PLAYER });
        app.update();

        {
            let cache = app.world().resource::<ActionDatCache>();
            assert_eq!(cache.pending.len(), 1, "one level-up defers one dispatch");
            let (file_id, dispatch) = &cache.pending[0];
            assert_eq!(*file_id, LEVEL_UP_EFFECT_DAT_ID);
            match dispatch {
                PendingActionDispatch::Routine {
                    actor_id,
                    target_id,
                    routine,
                    ..
                } => {
                    assert_eq!(*actor_id, PLAYER);
                    assert_eq!(*target_id, PLAYER);
                    assert_eq!(routine, b"main");
                }
                _ => panic!("level-up defers a Routine dispatch"),
            }
        }

        app.update();
        assert_eq!(app.world().resource::<ActionDatCache>().pending.len(), 1);

        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::LevelUp {
                player_id: UNTRACKED,
            });
        app.update();
        let cache = app.world().resource::<ActionDatCache>();
        assert_eq!(cache.pending.len(), 1, "an untracked id defers nothing");
    }

    // Retail-byte guard (skips without an install): the const must resolve to ROM/13/35.DAT and
    // that file must ship a `main` routine — the mapping the level-up dispatch trusts.
    #[test]
    fn real_dat_level_up_file_resolves_to_rom_13_35_and_carries_main() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loc = root
            .resolve(LEVEL_UP_EFFECT_DAT_ID)
            .expect("installed client contains the level-up DAT");
        let path = loc.path_under(&root);
        let lossy = path.to_string_lossy();
        assert!(
            lossy.contains("ROM/13/35.DAT") || lossy.contains("ROM\\13\\35.DAT"),
            "file id {LEVEL_UP_EFFECT_DAT_ID} must resolve to ROM/13/35.DAT, got {lossy}"
        );
        let bytes = std::fs::read(&path).expect("level-up DAT is readable");
        let (schedulers, assets, _) = parse_action_bytes(&bytes);
        let active = ActiveScheduler::from_main(&schedulers, b"main")
            .expect("the lvup DAT ships a main routine");
        const LEVEL_UP_PINNED_SE_ID: u32 = 7;
        let sound = active
            .stages
            .iter()
            .find(|t| t.stage.raw_type == ffxi_dat::scheduler::PLAYER_ONLY_SOUND_OPCODE)
            .expect("level-up has an authored player-only sound");
        assert_eq!(sound.frame, 0);
        let resolved = ffxi_dat::action::resolve_stage_to_se(
            &sound.stage.id,
            sound.stage.kind,
            &assets.generators,
            &assets.sound_defs,
            &assets.seps,
            sound.stage.sound_range,
        )
        .expect("the sound stage resolves its local SEP");
        assert_eq!(resolved.se_id, LEVEL_UP_PINNED_SE_ID);
        let audio = ffxi_audio::find_audio(root.root(), ffxi_audio::AudioKind::Sfx, resolved.se_id)
            .expect("the authored SPW is installed");
        let decoded = ffxi_audio::decode_file(audio).expect("level-up audio decodes");
        assert!(!decoded.samples.is_empty());
        assert!(decoded.samples.iter().any(|s| *s != 0.0));
        assert!(
            !active.stages.is_empty(),
            "the lvup main routine has stages"
        );
    }

    #[test]
    fn from_scheduler_sorts_by_frame() {
        let sched = make_scheduler(
            *b"main",
            vec![
                stage(60, StageKind::Motion, 0x05, *b"mot0"),
                stage(10, StageKind::SoundOnCaster, 0x53, *b"snd0"),
                stage(30, StageKind::Particle, 0x39, *b"prt0"),
            ],
        );
        let a = ActiveScheduler::from_scheduler(&sched);
        assert_eq!(
            a.stages.iter().map(|t| t.frame).collect::<Vec<_>>(),
            vec![10, 30, 60]
        );
    }

    #[test]
    fn finished_only_after_all_stages_emitted() {
        let sched = make_scheduler(
            *b"main",
            vec![stage(5, StageKind::SoundOnCaster, 0x53, *b"snd0")],
        );
        let mut a = ActiveScheduler::from_scheduler(&sched);
        assert!(!a.finished());
        a.cursor = 1;
        assert!(a.finished());
    }

    #[test]
    fn empty_scheduler_is_immediately_finished() {
        let sched = make_scheduler(*b"main", vec![]);
        let a = ActiveScheduler::from_scheduler(&sched);
        assert!(a.finished());
        assert_eq!(a.end_frame(), 0);
    }

    /// A trailing AnimationLock holds until its own end frame: `end_frame` is the max over all
    /// stages of fire time + duration_frames, so this routine locks [0, 130) and retirement
    /// (which counts down from that end frame plus the post-finish TTL) does not release it early.
    #[test]
    fn trailing_lock_holds_until_its_end_frame_not_the_ttl() {
        let mut lk = stage(0, StageKind::AnimationLock, 0x07, *b"lk01");
        lk.stage.duration_frames = 130;
        let sched = make_scheduler(*b"lock", vec![lk]);

        let a = ActiveScheduler::from_scheduler(&sched);
        assert_eq!(a.end_frame(), 130);
        assert!(a.locks_at(129), "frame 129 is inside [0, 130)");
        assert!(!a.locks_at(130), "the lock ends at frame 130");

        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .add_systems(Update, tick_active_schedulers);
        let actor = app
            .world_mut()
            .spawn(ActiveSchedulers::one(ActiveScheduler::from_scheduler(
                &sched,
            )))
            .id();

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(125.0 / ROUTINE_FPS));
        app.update();
        let scheds = app
            .world()
            .entity(actor)
            .get::<ActiveSchedulers>()
            .expect("the entry must survive to tick 125, inside its lock window");
        assert!(scheds.is_locked_now(), "tick 125 is locked");

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(15.0 / ROUTINE_FPS));
        app.update();
        let scheds = app
            .world()
            .entity(actor)
            .get::<ActiveSchedulers>()
            .expect("the entry retires only after end_frame + TTL, not at the lock's end");
        assert!(
            !scheds.is_locked_now(),
            "tick 140 is past the [0, 130) window"
        );
    }

    /// End-to-end against the installed retail DATs (skips without them):
    /// /bow on a HumeM resolves to a routine whose Motion fires at frame 0
    /// with the bow? clip, and the file's assets carry the matching clips —
    /// the two defects that made emotes play the wrong clip 5s late.
    #[test]
    fn real_dat_bow_routine_fires_bow_clip_at_frame_zero() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(dll) = ffxi_dat::main_dll::MainDll::load(root.root()) else {
            return;
        };
        let base = dll.base_emote_index(1).expect("HumeM emote base") as u32;
        let (offset, routine) = ffxi_vocab::emote_anim::emote_routine(1, 0).expect("bow is mapped");
        let loc = root.resolve(base + offset).expect("emote file resolves");
        let bytes = std::fs::read(loc.path_under(&root)).expect("emote DAT readable");
        let (schedulers, assets, _cameras) = parse_action_bytes(&bytes);
        let active = ActiveScheduler::from_main(&schedulers, &routine).expect("em00 exists");
        let motion = active
            .stages
            .iter()
            .find(|t| t.stage.kind == StageKind::Motion)
            .expect("bow routine has a Motion stage");
        assert_eq!(motion.frame, 0, "bow motion fires immediately");
        assert_eq!(&motion.stage.id, b"bow?");
        let clip_id = ffxi_dat::datid::DatId::from_name(&motion.stage.id);
        assert!(
            assets
                .animations
                .iter()
                .any(|a| a.id.parameterized_match(&clip_id)),
            "emote file carries bow clips matching the parameterized id"
        );
    }

    /// Pins the empirically-derived emote table against the DAT dump
    /// (examples/zz-emote-probe.rs clip mnemonics) and the XIM HELM points
    /// (Actor.kt onGatheringAttempt). Point/Bow swap and Salute nation variants are
    /// the file-0 irregularities the old id/8 hypothesis got wrong.
    #[test]
    fn emote_table_matches_dat_clip_mnemonics() {
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(1, 0),
            Some((0, *b"em00")),
            "bow → bow? clip"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(0, 0),
            Some((0, *b"em01")),
            "point → poi? clip"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(2, 0),
            Some((0, *b"em02")),
            "salute san d'oria → sl1?"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(2, 2),
            Some((0, *b"em04")),
            "salute windurst → sl3?"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(2, 9),
            Some((0, *b"em04")),
            "salute clamps unknown nations"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(3, 0),
            Some((0, *b"em05")),
            "kneel → kne?"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(5, 0),
            Some((0, *b"em07")),
            "cry → wee?"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(6, 0),
            Some((1, *b"em00")),
            "no → den?"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(8, 0),
            Some((1, *b"em02")),
            "wave → wav?"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(9, 0),
            Some((1, *b"em03")),
            "goodbye → wav? (second)"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(13, 0),
            Some((1, *b"em07")),
            "clap → clp?"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(32, 0),
            Some((4, *b"em02")),
            "think → thk?"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(36, 0),
            Some((4, *b"em06")),
            "psych → gut?"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(37, 0),
            Some((3, *b"em00")),
            "huh → why?, the amazed routine"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(34, 0),
            Some((2, *b"em03")),
            "doubt → pok? at length 110"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(35, 0),
            Some((2, *b"em05")),
            "sulk → sig?, the sigh routine"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(17, 0),
            None,
            "slap plays no body motion"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(40, 0),
            Some((5, *b"em00")),
            "logging → ono0 axe (XIM 5,0)"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(41, 0),
            Some((6, *b"em00")),
            "excavation → turu pickaxe (XIM 6,0)"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(42, 0),
            Some((7, *b"em00")),
            "harvesting → kama sickle (XIM 7,0)"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(44, 0),
            Some((11, *b"em00")),
            "toss → tos?"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(65, 0),
            Some((12, *b"em00")),
            "dance1 → dc0?"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(68, 0),
            Some((12, *b"em03")),
            "dance4 → dc3?"
        );
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(38, 0),
            Some((2, *b"em07")),
            "shocked → sur?, the surprised routine"
        );
        let hurray = |weapon| {
            ffxi_vocab::emote_anim::emote_routine_with_weapon(
                ffxi_vocab::emote_anim::HURRAY,
                0,
                weapon,
            )
        };
        assert_eq!(hurray(None), Some((9, *b"em06")), "unarmed");
        assert_eq!(hurray(Some(0)), Some((9, *b"em01")), "axe, club");
        assert_eq!(hurray(Some(1)), Some((9, *b"em00")), "sword");
        assert_eq!(hurray(Some(2)), Some((9, *b"em03")), "hand-to-hand");
        assert_eq!(
            hurray(Some(5)),
            Some((9, *b"em05")),
            "great axe, scythe, staff"
        );
        assert_eq!(hurray(Some(10)), Some((9, *b"em02")), "Ethereal Katana");
        assert_eq!(hurray(Some(7)), Some((9, *b"em06")), "unobserved index");
        assert_eq!(ffxi_vocab::emote_anim::emote_routine(39, 0), None, "id gap");
        assert_eq!(ffxi_vocab::emote_anim::emote_routine(45, 0), None, "id gap");
    }

    #[test]
    fn parse_action_bytes_handles_empty_input() {
        let (scheds, assets, _cameras) = parse_action_bytes(&[]);
        assert!(scheds.is_empty());
        assert!(assets.generators.is_empty());
        assert!(assets.seps.is_empty());
        #[cfg(not(target_arch = "wasm32"))]
        assert!(assets.d3ms.is_empty());
    }

    // End-to-end against the installed retail DATs (skips without them): Poison's completion
    // effect (file 3020, 'veno') carries a 0x0E SpriteSheet particle cloud backed by a 0x21
    // 'fir' sheet. The fir0/fir1/fir2 generators must parse as SpriteSheet defs whose mesh_id
    // resolves to a retained sprite sheet — the regression that dropped every 0x0E generator so
    // only the neutral pk00/pk01 smoke survived. Cure (file 2801) must be unaffected: its
    // static-mesh (0x0B) particle defs still parse.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_poison_renders_sprite_sheet_particles_cure_unaffected() {
        use ffxi_dat::particle_gen::ParticleMeshKind;

        const POISON_FILE: u32 = 3020;
        const CURE_FILE: u32 = 2801;

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(POISON_FILE) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let (_scheds, assets, _cameras) = parse_action_bytes(&bytes);

        assert!(
            !assets.sprite_sheets.is_empty(),
            "poison DAT carries at least one 0x21 sprite sheet"
        );
        for name in [b"fir0", b"fir1", b"fir2"] {
            let def = assets
                .particle_defs
                .get(name)
                .unwrap_or_else(|| panic!("{} generator present", String::from_utf8_lossy(name)));
            assert_eq!(
                def.mesh_kind,
                ParticleMeshKind::SpriteSheet,
                "{} is a SpriteSheet particle",
                String::from_utf8_lossy(name)
            );
            assert!(
                assets.sprite_sheets.contains_key(&def.mesh_id),
                "{}'s mesh {} resolves to a retained sprite sheet",
                String::from_utf8_lossy(name),
                String::from_utf8_lossy(&def.mesh_id),
            );
        }

        let Ok(cure_loc) = root.resolve(CURE_FILE) else {
            return;
        };
        let Ok(cure_bytes) = std::fs::read(cure_loc.path_under(&root)) else {
            return;
        };
        let (_s, cure_assets, _) = parse_action_bytes(&cure_bytes);
        assert!(
            cure_assets
                .particle_defs
                .values()
                .any(|d| d.mesh_kind == ParticleMeshKind::StaticMesh),
            "cure still parses its static-mesh particle generators"
        );
    }

    // Retail-DAT coupling guard (skips without an install): Poison's 0x21 'fir' sheet names its
    // backing Img with the qualified pair ("venom1", "fir"). Looking the Img up by the sheet's
    // namespace token alone misses, which is what rendered the venom cloud as an untextured
    // quad (kuluu-7jpq). research/xim DatResource.kt getTextureResourceByNameAs matches qualified, then local.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_poison_sheet_name_indexes_its_backing_img() {
        const POISON_FILE: u32 = 3020;

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(POISON_FILE) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let (_scheds, assets, _cameras) = parse_action_bytes(&bytes);

        let sheet = assets
            .sprite_sheets
            .values()
            .find(|s| s.id == "fir")
            .expect("poison DAT carries the 'fir' sprite sheet");
        assert_eq!(sheet.category, "venom1");
        assert!(
            assets
                .images_by_qualified_name
                .contains_key(&(sheet.category.clone(), sheet.id.clone())),
            "the sheet's qualified name indexes an Img chunk"
        );
        assert!(
            assets.images_by_name.contains_key(&sheet.id),
            "the local-name fallback tier also indexes it"
        );
        assert!(
            !assets.images_by_name.contains_key(&sheet.category),
            "the namespace token is NOT a local-name key — the original miss"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read_dat(file_id: u32) -> Option<Vec<u8>> {
        let root = ffxi_dat::archive::open_test_install()?;
        let loc = root.resolve(file_id).ok()?;
        std::fs::read(loc.path_under(&root)).ok()
    }

    // docs/item-use-particle-lifetime-observations.json density_ancestry_contract.
    #[test]
    fn particle_resource_scope_checks_the_generator_and_every_directory() {
        use ffxi_dat::particle_gen::ParticleResourceScope;
        const DIRECTORY_HEADER: u32 = 0x101;
        let generator = |name: [u8; 4], packed_header: u32| ffxi_dat::chunk::Chunk {
            name,
            kind: ChunkKind::Generator as u8,
            data: &[],
            offset: 0,
            packed_header,
        };
        let dir = |name: [u8; 4], packed_header: u32| ResourceAncestor {
            name,
            packed_header,
        };
        let kir3 = generator(*b"kir3", 0);
        let root = dir(*b"up_i", DIRECTORY_HEADER);
        assert_eq!(
            particle_resource_scope(&[root], &kir3),
            ParticleResourceScope::Ordinary
        );
        assert_eq!(
            particle_resource_scope(&[], &kir3),
            ParticleResourceScope::Unknown,
            "a generator outside any directory has no checked root"
        );
        assert_eq!(
            particle_resource_scope(&[dir(*b"weat", DIRECTORY_HEADER), root], &kir3),
            ParticleResourceScope::Environment
        );
        assert_eq!(
            particle_resource_scope(&[root, dir(*b"sub0", DENSITY_HEADER_BIT)], &kir3),
            ParticleResourceScope::Environment
        );
        assert_eq!(
            particle_resource_scope(&[root], &generator(*b"kir3", DENSITY_HEADER_BIT)),
            ParticleResourceScope::Environment
        );
    }

    /// The Home Point's `bind` names `tub0`, which ROM/0/0 also defines: the actor tier has to
    /// win over the global dir, and the routine's own assets over both.
    #[test]
    fn assets_holding_searches_routine_then_actor_then_global() {
        let mut local = ActionAssets::default();
        let mut actor = ActionAssets::default();
        let mut global = ActionAssets::default();
        local
            .seps
            .insert(*b"l   ", Sep::parse(*b"l   ", &[0u8; 12]).unwrap());
        actor
            .seps
            .insert(*b"a   ", Sep::parse(*b"a   ", &[0u8; 12]).unwrap());
        actor
            .seps
            .insert(*b"both", Sep::parse(*b"both", &[0u8; 12]).unwrap());
        global
            .seps
            .insert(*b"g   ", Sep::parse(*b"g   ", &[0u8; 12]).unwrap());
        global
            .seps
            .insert(*b"both", Sep::parse(*b"both", &[0u8; 12]).unwrap());
        let find = |name: &[u8; 4]| {
            assets_holding(Some(&local), Some(&actor), Some(&global), |a| {
                a.seps.contains_key(name)
            })
            .map(|a| a as *const ActionAssets)
        };
        assert_eq!(find(b"l   "), Some(&local as *const _));
        assert_eq!(find(b"a   "), Some(&actor as *const _));
        assert_eq!(find(b"g   "), Some(&global as *const _));
        assert_eq!(
            find(b"both"),
            Some(&actor as *const _),
            "actor tier beats global"
        );
        assert_eq!(find(b"none"), None);
        assert_eq!(
            assets_holding(None, None, Some(&global), |a| a.seps.contains_key(b"g   "))
                .map(|a| a as *const ActionAssets),
            Some(&global as *const _)
        );
    }

    /// Retail-DAT guard (skips without an install): the Home Point model (DAT 1351, ROM/3/25)
    /// ships its activation as routine `bind` — the four non-auto-run generators plus the Sep
    /// section named `6023`, whose embedded id is 16023 — which the actor-motion cue starts
    /// through the actor tier, so both halves have to resolve from the model's own assets.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_home_point_bind_routine_resolves_from_the_model() {
        const HOME_POINT_MODEL_DAT: u32 = 1351;
        const ACTIVATION_SE: u32 = 16023;
        const ACTIVATION_GENERATORS: [&[u8; 4]; 4] = [b"pou1", b"tub0", b"pou0", b"sil2"];

        let Some(bytes) = read_dat(HOME_POINT_MODEL_DAT) else {
            return;
        };
        let (schedulers, assets, _cameras) = parse_action_bytes(&bytes);
        let active = ActiveScheduler::from_main(&schedulers, b"bind").expect("bind routine");

        let particles: Vec<[u8; 4]> = active
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::Particle)
            .map(|t| t.stage.id)
            .collect();
        for name in ACTIVATION_GENERATORS {
            assert!(
                particles.contains(name),
                "{:?} missing {:?}",
                particles,
                name
            );
            assert!(
                !assets.particle_defs[name].auto_run,
                "activation generators do not auto-run"
            );
        }

        let sounds: Vec<u32> = active
            .stages
            .iter()
            .filter_map(|t| {
                ffxi_dat::action::resolve_stage_to_se(
                    &t.stage.id,
                    t.stage.kind,
                    &assets.generators,
                    &assets.sound_defs,
                    &assets.seps,
                    t.stage.sound_range,
                )
            })
            .map(|r| r.se_id)
            .collect();
        assert_eq!(sounds, vec![ACTIVATION_SE]);
        assert!(
            ActiveScheduler::from_main(&schedulers, b"aper").is_some(),
            "the idle routine is the other scheduler in the file"
        );
    }

    // Retail-DAT guard (skips without an install): the cast aura `ner1` and its `stbk` shutdown
    // live in ROM/0/0.DAT, XIM's GlobalDirectory (research/xim poc/MainTool.kt resourceDependenciesLoaded systemEffects) — not in the
    // caster's own DAT — so a DAT-root or resolver change cannot silently un-resolve them.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_global_dir_holds_cast_aura_and_its_stop() {
        const AURA_GENERATORS: [&[u8; 4]; 4] = [b"gn10", b"gn11", b"gn12", b"gn13"];

        let Some(bytes) = read_dat(GLOBAL_EFFECT_DIR_FILE_ID) else {
            return;
        };
        let (schedulers, assets, _cameras) = parse_action_bytes(&bytes);

        let ner1 = schedulers
            .iter()
            .find(|s| &s.name == b"ner1")
            .expect("global effect dir holds the cast aura routine");
        let spawned: Vec<[u8; 4]> = ner1
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::Particle)
            .map(|t| t.stage.id)
            .collect();
        for gen_id in AURA_GENERATORS {
            assert!(
                spawned.contains(gen_id),
                "ner1 spawns {}",
                String::from_utf8_lossy(gen_id)
            );
            assert!(
                assets.particle_defs.contains_key(gen_id),
                "the global dir also carries {}'s generator def",
                String::from_utf8_lossy(gen_id)
            );
        }

        let stbk = schedulers
            .iter()
            .find(|s| &s.name == b"stbk")
            .expect("global effect dir holds the cast-aura stop routine");
        let stopped: Vec<[u8; 4]> = stbk
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::StopParticle)
            .map(|t| t.stage.id)
            .collect();
        for gen_id in AURA_GENERATORS {
            assert!(
                stopped.contains(gen_id),
                "stbk stops {}",
                String::from_utf8_lossy(gen_id)
            );
        }
    }

    // Retail-DAT guard (skips without an install): HumeM's black-magic cast routine `cabk` is a
    // Motion stage plus two SubRoutine calls that only resolve in the global dir, so the flatten
    // has to span both tiers. `effects_only` drops the Motion because the caster's looping cast
    // pose is owned by ffxi_actor_render::dispatch_action_overlay.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn cast_routine_flattens_across_actor_and_global_dirs() {
        const CAST_ROUTINE: [u8; 4] = *b"cabk";

        let (Some(actor_bytes), Some(global_bytes)) = (
            read_dat(ffxi_dat::file_ids::HUME_M_SKELETON_FILE),
            read_dat(GLOBAL_EFFECT_DIR_FILE_ID),
        ) else {
            return;
        };
        let (actor_scheds, _, _) = parse_action_bytes(&actor_bytes);
        let (global_scheds, _, _) = parse_action_bytes(&global_bytes);
        let lookup = RoutineLookup::new()
            .with_dat(&actor_scheds)
            .with_dat(&global_scheds);

        let full = ActiveScheduler::from_routine(&lookup, &CAST_ROUTINE).expect("cabk exists");
        assert!(
            full.stages
                .iter()
                .any(|t| t.stage.kind == StageKind::Motion && &t.stage.id == b"mb0?"),
            "the full cast routine still carries the mb0? cast motion"
        );

        let effects = ActiveScheduler::effects_only(&lookup, &CAST_ROUTINE).expect("cabk exists");
        assert!(
            effects
                .stages
                .iter()
                .all(|t| t.stage.kind != StageKind::Motion),
            "effects_only suppresses every Motion stage"
        );
        let particles = effects
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::Particle)
            .count();
        assert!(
            particles >= 4,
            "the aura's generators are inlined from the global dir, got {particles}"
        );

        assert_eq!(
            ActiveScheduler::effects_only(
                &RoutineLookup::new().with_dat(&actor_scheds),
                &CAST_ROUTINE
            )
            .expect("cabk exists")
            .stages
            .iter()
            .filter(|t| {
                !matches!(
                    t.stage.kind,
                    StageKind::Unknown | StageKind::StartRoutineMarker
                )
            })
            .count(),
            0,
            "without the global tier the aura sub-routines resolve to nothing — the original bug"
        );
    }

    // Retail-DAT guard (skips without an install): the gate guard's Signet cast (zone 231,
    // event 32762) is spell DAT 3297's `main` over 0x73. Its 0x3C `shwh` invoke routine lives
    // in the caster's skeleton DAT, and `shwh`'s `sswh` holds the cast's Motion stages — so a
    // flatten over the spell DAT alone drops the arm raise (research/xim DatResource.kt
    // invokeWhiteMagic).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn spell_main_flattens_the_caster_invoke_routine_from_the_actor_tier() {
        const SIGNET_SPELL_FILE: u32 = 3297;

        let (Some(spell_bytes), Some(actor_bytes), Some(global_bytes)) = (
            read_dat(SIGNET_SPELL_FILE),
            read_dat(ffxi_dat::file_ids::HUME_M_SKELETON_FILE),
            read_dat(GLOBAL_EFFECT_DIR_FILE_ID),
        ) else {
            return;
        };
        let (spell_scheds, _, _) = parse_action_bytes(&spell_bytes);
        let (actor_scheds, _, _) = parse_action_bytes(&actor_bytes);
        let (global_scheds, _, _) = parse_action_bytes(&global_bytes);

        let spell_only = ActiveScheduler::from_main(&spell_scheds, b"main").expect("main exists");
        assert!(
            spell_only
                .stages
                .iter()
                .all(|t| t.stage.kind != StageKind::Motion),
            "the spell DAT alone carries no cast motion — shwh is on the caster"
        );

        let lookup = RoutineLookup::new()
            .with_dat(&spell_scheds)
            .with_dat(&actor_scheds)
            .with_dat(&global_scheds);
        let full = ActiveScheduler::from_routine(&lookup, b"main").expect("main exists");
        let motions: Vec<[u8; 4]> = full
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::Motion)
            .map(|t| t.stage.id)
            .collect();
        assert!(
            motions.contains(b"mw1?") && motions.contains(b"mw2?"),
            "the skeleton tier's sswh cast motion must flatten into main, got {motions:?}"
        );
    }

    // The same flatten driven through the runtime the 0x73 cue lands in: the
    // routine ticks, its Motion stages start the caster's action, and the pose
    // path runs with the routine's own lock state. The cast's pose must be
    // released by the routine's authored end, and CutsceneEnded must release
    // whatever the routine still holds (research/XiEvents/OpCodes/0x0073.md).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn signet_cast_releases_the_caster_pose_at_event_end() {
        const SIGNET_SPELL_FILE: u32 = 3297;
        const GUARD_ID: u32 = 0x010E_704F;

        let (Some(spell_bytes), Some(actor_bytes), Some(global_bytes)) = (
            read_dat(SIGNET_SPELL_FILE),
            read_dat(ffxi_dat::file_ids::HUME_M_SKELETON_FILE),
            read_dat(GLOBAL_EFFECT_DIR_FILE_ID),
        ) else {
            return;
        };
        let (spell_scheds, _, _) = parse_action_bytes(&spell_bytes);
        let (actor_scheds, actor_assets, _) = parse_action_bytes(&actor_bytes);
        let (global_scheds, _, _) = parse_action_bytes(&global_bytes);

        // The tiers poll_action_dat_tasks assembles for the 0x73 cue.
        let lookup = RoutineLookup::new()
            .with_dat(&spell_scheds)
            .with_dat(&actor_scheds)
            .with_dat(&global_scheds);
        let mut active = ActiveScheduler::from_routine(&lookup, b"main").expect("main exists");
        active.cutscene_motion_actor = Some(kuluu_snapshot::CutsceneActor::Entity {
            server_id: GUARD_ID,
        });
        let end_frame = active.end_frame();

        // The guard as load_pc builds it: a WorldEntity parent running the
        // routine, the render-actor child carrying the skeleton's clips.
        let actor = crate::ffxi_actor_render::render_actor_with_skeleton_clips(
            GUARD_ID,
            actor_assets.animations.clone(),
        );

        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .add_systems(
                Update,
                (
                    tick_active_schedulers,
                    dispatch_motion_stages,
                    signet_pose_pass,
                )
                    .chain(),
            );

        let child = app.world_mut().spawn(actor).id();
        let parent = app
            .world_mut()
            .spawn((
                crate::components::WorldEntity {
                    id: GUARD_ID,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                Transform::default(),
                ActiveSchedulers::one(active),
                ActionAssets::default(),
                ActionTarget(None),
            ))
            .id();
        app.world_mut().entity_mut(child).insert(ChildOf(parent));

        // One pose tick per frame to the routine's authored end plus the
        // post-finish TTL: the point tick_active_schedulers retires the entry,
        // where a self-releasing pose is already idle.
        let step = std::time::Duration::from_secs_f32(1.0 / crate::ffxi_actor_render::FRAME_RATE);
        let ticks = ((end_frame as f32 / ROUTINE_FPS + POST_FINISH_TTL_SECS)
            * crate::ffxi_actor_render::FRAME_RATE)
            .ceil() as u32;
        for _ in 0..ticks {
            app.world_mut().resource_mut::<Time>().advance_by(step);
            app.update();
        }

        let actor = app
            .world()
            .entity(child)
            .get::<crate::ffxi_actor_render::FfxiRenderActor>()
            .unwrap();
        assert!(
            !actor.has_action(),
            "the cast's pose must clear by the routine's authored end (lock {} frames, routine end frame {end_frame})",
            active_lock_frames(&lookup)
        );
        // The action clip may hold its finished loop for a frame or two before retail's
        // drop-uncovered rule sees it played out on a request (pose-pass) frame.
        let mut idle = actor.is_pose_idle();
        const RELEASE_TO_IDLE_FRAMES: u32 = 8;
        let mut idle_frames = 0;
        while !idle && idle_frames < RELEASE_TO_IDLE_FRAMES {
            app.world_mut().resource_mut::<Time>().advance_by(step);
            app.update();
            idle = app
                .world()
                .entity(child)
                .get::<crate::ffxi_actor_render::FfxiRenderActor>()
                .unwrap()
                .is_pose_idle();
            idle_frames += 1;
        }
        assert!(
            idle,
            "the caster reaches idle within {RELEASE_TO_IDLE_FRAMES} frames of the pose clearing — a \
             finished one-shot left uncovered must be dropped on a later request frame, not only the \
             selection-change frame (27807b2 drop rule; this regressed once)"
        );

        // CutsceneEnded: release whatever the routine still holds.
        app.init_resource::<crate::snapshot::EventLog>();
        app.init_resource::<crate::snapshot::SceneState>();
        app.init_resource::<crate::scene::TrackedEntities>();
        app.init_resource::<CutsceneActorState>();
        app.init_resource::<crate::entity_table::EntityTable>();
        app.add_systems(Update, release_cutscene_actors);
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(GUARD_ID, parent);
        app.world_mut().resource_mut::<Time>().advance_by(step);
        app.update();

        let entity = app.world().entity(parent);
        assert!(!entity.contains::<ActiveSchedulers>());
        let actor = app
            .world()
            .entity(child)
            .get::<crate::ffxi_actor_render::FfxiRenderActor>()
            .unwrap();
        assert!(!actor.has_action(), "the event end releases the cast pose");
    }

    /// A stop-action cue kills the routine and releases the pose it started:
    /// the queue entry drops, the held action clears, and the emptied entity is
    /// stripped in the same cue (research/XiEvents/OpCodes/0x0050.md).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn stop_action_cue_clears_the_cast_pose_and_strips_the_entity() {
        const NPC_ID: u32 = 0x010E_704F;
        const CAST_CLIP: [u8; 4] = *b"mw2?";

        let Some(actor_bytes) = read_dat(ffxi_dat::file_ids::HUME_M_SKELETON_FILE) else {
            return;
        };
        let (_, actor_assets, _) = parse_action_bytes(&actor_bytes);
        let clips = actor_assets.animations.clone();
        let clip = ffxi_dat::datid::DatId::from_name(&CAST_CLIP);
        assert!(
            clips.iter().any(|a| a.id.parameterized_match(&clip)),
            "the stub must own the cast clip"
        );

        let mut lock = stage(0, StageKind::AnimationLock, 0x07, *b"lock");
        lock.stage.duration_frames = 600;
        let motion = stage(1, StageKind::Motion, 0x05, CAST_CLIP);
        let active = ActiveScheduler::from_scheduler(&make_scheduler(*b"cast", vec![lock, motion]));

        let mut app = actor_cue_app();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .add_systems(
                Update,
                (tick_active_schedulers, dispatch_motion_stages).chain(),
            );

        let child = app
            .world_mut()
            .spawn(crate::ffxi_actor_render::render_actor_with_skeleton_clips(
                NPC_ID, clips,
            ))
            .id();
        let parent = app
            .world_mut()
            .spawn((
                crate::components::WorldEntity {
                    id: NPC_ID,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                Transform::default(),
                ActiveSchedulers::one(active),
                ActionAssets::default(),
                ActionTarget(None),
            ))
            .id();
        app.world_mut().entity_mut(child).insert(ChildOf(parent));

        // One tick: the Motion stage fires and starts the cast's pose.
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(
                1.0 / crate::ffxi_actor_render::FRAME_RATE,
            ));
        app.update();
        let actor = app
            .world()
            .entity(child)
            .get::<crate::ffxi_actor_render::FfxiRenderActor>()
            .unwrap();
        assert!(actor.has_action(), "the Motion stage must start the pose");
        assert!(
            app.world().entity(parent).contains::<ActiveSchedulers>(),
            "the routine is still queued before the stop"
        );

        // The stop cue: kill the routine, clear the pose, strip the entity.
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorStopAction {
                    actor: kuluu_snapshot::CutsceneActor::Entity { server_id: NPC_ID },
                    key: None,
                },
            });
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(NPC_ID, parent);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(
                1.0 / crate::ffxi_actor_render::FRAME_RATE,
            ));
        app.update();

        let entity = app.world().entity(parent);
        assert!(
            !entity.contains::<ActiveSchedulers>(),
            "an emptied queue is stripped with the stop cue"
        );
        assert!(!entity.contains::<ActionAssets>());
        assert!(!entity.contains::<ActionTarget>());
        let mut actor = app
            .world_mut()
            .get_mut::<crate::ffxi_actor_render::FfxiRenderActor>(child)
            .unwrap();
        assert!(!actor.has_action(), "the stop cue clears the held pose");
        crate::ffxi_actor_render::advance_actor_pose_standalone_locked(&mut actor, 1.0, false);
        assert!(actor.is_pose_idle(), "one pose pass after the stop is idle");
    }

    /// The flattened routine's AnimationLock span, for the failure message.
    fn active_lock_frames(lookup: &RoutineLookup) -> u32 {
        ActiveScheduler::from_routine(lookup, b"main")
            .expect("main exists")
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::AnimationLock)
            .map(|t| t.stage.duration_frames as u32)
            .sum()
    }

    /// The pose pass the full app runs, with the routine's own lock state: the
    /// test double for ffxi_actor_render's pose system in the signet test.
    fn signet_pose_pass(
        time: Res<Time>,
        q_parent: Query<(Entity, Option<&ActiveSchedulers>), With<crate::components::WorldEntity>>,
        q_children: Query<&Children>,
        mut q_actors: Query<&mut crate::ffxi_actor_render::FfxiRenderActor>,
    ) {
        let dt = time.delta_secs();
        for (parent, scheds) in &q_parent {
            let locked = scheds.is_some_and(|s| s.is_locked_now());
            let Ok(children) = q_children.get(parent) else {
                continue;
            };
            for &child in children {
                let Ok(mut actor) = q_actors.get_mut(child) else {
                    continue;
                };
                crate::ffxi_actor_render::advance_actor_pose_standalone_locked(
                    &mut actor,
                    dt * crate::ffxi_actor_render::FRAME_RATE,
                    locked,
                );
            }
        }
    }

    fn tagged_stage(
        frame: u32,
        kind: StageKind,
        raw_type: u8,
        id: [u8; 4],
        random_group: Option<u16>,
    ) -> TimedStage {
        let mut t = stage(frame, kind, raw_type, id);
        t.stage.random_group = random_group;
        t
    }

    // The whole point of the melee path: `ati0` (weapon-motion DAT) links `skaz` with 0x57, and
    // `skaz` resolves in the EQUIPPED WEAPON's DAT — three tiers away from the routine that
    // named it. Flattening must carry the link across and keep the frame the whoosh is authored
    // at (research/xim EffectRoutineParser.kt parseSection2).
    #[test]
    fn melee_swing_flattens_to_the_weapon_swing_sound() {
        const SKAZ_FRAME: u32 = 34;
        let weapon_motion = vec![
            make_scheduler(
                *b"ati0",
                vec![
                    stage(0, StageKind::Motion, 0x05, *b"at0?"),
                    stage(SKAZ_FRAME, StageKind::SubRoutine, 0x57, *b"skaz"),
                ],
            ),
            make_scheduler(
                *b"atk0",
                vec![stage(0, StageKind::SubRoutine, 0x57, *b"vatk")],
            ),
        ];
        let weapon_item = vec![make_scheduler(
            *b"skaz",
            vec![stage(0, StageKind::SoundOnCaster, 0x0A, *b"skaz")],
        )];
        let face = vec![make_scheduler(
            *b"vatk",
            vec![tagged_stage(
                0,
                StageKind::SoundOnCaster,
                0x0A,
                *b"atk1",
                Some(0),
            )],
        )];
        let lookup = RoutineLookup::new()
            .with_dat(&weapon_motion)
            .with_dat(&weapon_item)
            .with_dat(&face);

        let active = ActiveScheduler::effects_only_merged(&lookup, &[*b"atk0", *b"ati0"])
            .expect("the swing flattens");
        let whoosh = active
            .stages
            .iter()
            .find(|t| &t.stage.id == b"skaz" && t.stage.kind == StageKind::SoundOnCaster)
            .expect("the weapon swing sound survives the 0x57 link");
        assert_eq!(whoosh.frame, SKAZ_FRAME);
        assert!(
            active
                .stages
                .iter()
                .any(|t| &t.stage.id == b"atk1" && t.stage.kind == StageKind::SoundOnCaster),
            "the merged voice routine contributes its grunt"
        );
        assert!(
            active
                .stages
                .iter()
                .all(|t| t.stage.kind != StageKind::Motion),
            "the body clip stays with dispatch_action_overlay — running both double-fires it"
        );
    }

    // research/xim EffectRoutineParser.kt parseSection2 — one alternative per activation. Four
    // simultaneous `vatk` grunts is the regression this guards.
    #[test]
    fn random_block_contributes_exactly_one_member() {
        let dat = vec![make_scheduler(
            *b"vatk",
            (0..4)
                .map(|i| {
                    tagged_stage(
                        0,
                        StageKind::SoundOnCaster,
                        0x0A,
                        [b'a', b't', b'k', b'1' + i as u8],
                        Some(0),
                    )
                })
                .collect(),
        )];
        let lookup = RoutineLookup::new().with_dat(&dat);
        for _ in 0..16 {
            let active = ActiveScheduler::from_routine(&lookup, b"vatk").expect("flattens");
            assert_eq!(active.stages.len(), 1, "exactly one grunt per swing");
            assert!(active.stages[0].stage.id.starts_with(b"atk"));
        }
    }

    // `dada` tail-calls `dam0`, ten mutually exclusive additional-effect branches keyed on a
    // condition we do not evaluate (research/xim EffectRoutineParser.kt parseSection2). Inlining it
    // would fire every branch at once.
    #[test]
    fn control_flow_switch_is_not_inlined() {
        let mut switch = make_scheduler(
            *b"dam0",
            vec![
                stage(0, StageKind::SubRoutineOnTarget, 0x09, *b"sb00"),
                stage(0, StageKind::SubRoutineOnTarget, 0x09, *b"sb01"),
            ],
        );
        switch
            .stages
            .push(stage(0, StageKind::Unknown, 0x6B, *b"    "));
        let dat = vec![
            make_scheduler(
                *b"dada",
                vec![
                    stage(0, StageKind::DamageCallback, 0x2B, *b"    "),
                    stage(0, StageKind::SubRoutine, 0x03, *b"dam0"),
                ],
            ),
            switch,
        ];
        let lookup = RoutineLookup::new().with_dat(&dat);
        let active = ActiveScheduler::from_routine(&lookup, b"dada").expect("flattens");
        assert!(
            active.stages.iter().all(|t| !t.stage.id.starts_with(b"sb")),
            "no branch of an unevaluated switch is taken"
        );
        assert!(
            active
                .stages
                .iter()
                .any(|t| t.stage.kind == StageKind::DamageCallback),
            "the damage callback still reaches the runtime"
        );
    }

    // /D2 - a control-flow child survives flattening as a marker stage at its call
    // frame: with a degraded global dir, `call dada` (the impact carrier) must still fire the
    // reaction instead of vanishing. The inlined DamageCallback and the dam0 marker both land at
    // call + delay - CALL_BIRTH_TICKS; no branch of the switch is taken.
    #[test]
    fn control_flow_call_survives_flattening_as_a_marker() {
        let mut switch = make_scheduler(
            *b"dam0",
            vec![stage(0, StageKind::SubRoutineOnTarget, 0x09, *b"sb00")],
        );
        switch
            .stages
            .push(stage(0, StageKind::Unknown, 0x6B, *b"    "));
        let dat = vec![
            make_scheduler(
                *b"swng",
                vec![stage(32, StageKind::SubRoutine, 0x57, *b"dada")],
            ),
            make_scheduler(
                *b"dada",
                vec![
                    stage(4, StageKind::DamageCallback, 0x2B, *b"    "),
                    stage(4, StageKind::SubRoutine, 0x03, *b"dam0"),
                ],
            ),
            switch,
        ];
        let lookup = RoutineLookup::new().with_dat(&dat);
        let active = ActiveScheduler::from_routine(&lookup, b"swng").expect("flattens");

        let cb = active
            .stages
            .iter()
            .find(|t| t.stage.kind == StageKind::DamageCallback)
            .expect("the inlined 0x2B survives");
        assert_eq!(
            cb.frame, 32,
            "call frame + the callback's own delay - the child's first-update ticks"
        );
        let marker = active
            .stages
            .iter()
            .find(|t| {
                matches!(
                    t.stage.kind,
                    StageKind::SubRoutine | StageKind::BlockingSubRoutine
                ) && &t.stage.id == b"dam0"
            })
            .expect("the control-flow call survives as a marker");
        assert_eq!(marker.frame, 32);
        assert!(
            active.stages.iter().all(|t| !t.stage.id.starts_with(b"sb")),
            "no branch of an unevaluated switch is taken"
        );
    }

    /// With the global dir degraded to empty, `call dada` does not resolve; the call still
    /// survives as a marker, so dispatch_damage_callback_stages fires at the impact frame rather
    /// than losing the callback.
    #[test]
    fn unresolvable_dada_call_survives_flattening_as_a_marker() {
        let dat = vec![make_scheduler(
            *b"ati0",
            vec![stage(32, StageKind::SubRoutine, 0x57, *b"dada")],
        )];
        let lookup = RoutineLookup::new().with_dat(&dat);
        let active = ActiveScheduler::from_routine(&lookup, b"ati0").expect("flattens");
        assert_eq!(active.stages.len(), 1, "got {:?}", active.stages);
        assert!(matches!(
            active.stages[0].stage.kind,
            StageKind::SubRoutine | StageKind::BlockingSubRoutine
        ));
        assert_eq!(&active.stages[0].stage.id, b"dada");
        assert_eq!(active.stages[0].frame, 32);
    }

    /// Every other unresolvable call is still dropped (`aloc` and friends stay inert).
    #[test]
    fn unresolvable_calls_other_than_dada_stay_dropped() {
        let dat = vec![make_scheduler(
            *b"ati0",
            vec![stage(0, StageKind::SubRoutine, 0x57, *b"aloc")],
        )];
        let lookup = RoutineLookup::new().with_dat(&dat);
        let active = ActiveScheduler::from_routine(&lookup, b"ati0").expect("flattens");
        assert!(active.stages.is_empty(), "got {:?}", active.stages);
    }

    // A 0x09 link stays a stage rather than being inlined, so the runtime can start it on the
    // VICTIM and resolve the victim's own `sdam`/`vdam` (EffectRoutineParser.kt parseSection2).
    #[test]
    fn target_link_is_not_flattened_into_the_caster_timeline() {
        let dat = vec![
            make_scheduler(
                *b"dcnt",
                vec![stage(0, StageKind::SubRoutineOnTarget, 0x09, *b"damg")],
            ),
            make_scheduler(
                *b"damg",
                vec![stage(0, StageKind::SoundOnCaster, 0x0A, *b"sdam")],
            ),
        ];
        let lookup = RoutineLookup::new().with_dat(&dat);
        let active = ActiveScheduler::from_routine(&lookup, b"dcnt").expect("flattens");
        assert_eq!(active.stages.len(), 1);
        assert_eq!(active.stages[0].stage.kind, StageKind::SubRoutineOnTarget);
        assert_eq!(&active.stages[0].stage.id, b"damg");
    }

    // research/xim EffectRoutineInstance.kt createChild newSequences — createChild for a 0x09 link builds
    // `ActorAssociation(target, context.cloneWithOverrideTarget(actor.id))`: the child runs on the
    // target and its own target is the parent. Without the flip the melee chain dead-ends on the
    // victim and the weapon's `ef h` sparks are never reached.
    #[test]
    fn target_link_flips_the_context_onto_the_parent() {
        let attacker = Entity::from_raw_u32(1).unwrap();
        let victim = Entity::from_raw_u32(2).unwrap();
        assert_eq!(
            target_link_context(attacker, Some(victim)),
            (victim, Some(attacker))
        );
        assert_eq!(
            target_link_context(victim, Some(attacker)),
            (attacker, Some(victim))
        );
        assert_eq!(target_link_context(victim, None), (victim, None));
        assert_eq!(
            target_link_context(victim, Some(victim)),
            (victim, None),
            "a self-targeted link must not make an actor its own target"
        );
    }

    // ROM/32/13.DAT — the HumeM weapon-motion base whose `ati0`/`atk0` the melee dispatcher runs.
    const HUME_M_WEAPON_MOTION_FILE: u32 = 9672;
    // ROM/27/82.DAT `hm_s` — the HumeM skeleton, which carries the reaction routines
    // (`damg`/`chit`/`sway`/`gurd`/`pary`).
    // HumeM main-hand weapon model 0: the FFXiMain.dll equipment lookup row for
    // race 1 slot 6 (`MainDll::equipment_model_index`), identical on KNOWN_CLIENTS
    // horizonxi-2023 and retail-2026-09.
    const HUME_M_MAIN_WEAPON_FILE: u32 = 8392;

    fn routines_in_file(file_id: u32) -> Option<Vec<Scheduler>> {
        let root = ffxi_dat::archive::open_test_install()?;
        let loc = root.resolve(file_id).ok()?;
        let bytes = std::fs::read(loc.path_under(&root)).ok()?;
        Some(ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes).collect_schedulers())
    }

    fn global_effect_dir() -> Option<(Vec<Scheduler>, ActionAssets)> {
        let root = ffxi_dat::archive::open_test_install()?;
        let loc = root.resolve(GLOBAL_EFFECT_DIR_FILE_ID).ok()?;
        let bytes = std::fs::read(loc.path_under(&root)).ok()?;
        let (schedulers, assets, _cameras) = parse_action_bytes(&bytes);
        Some((schedulers, assets))
    }

    // Retail-DAT guard (self-skips without an install) for the whole hit-spark chain. `chit`
    // lives in the victim's skeleton but is reached through the 0x09 flip back onto the ATTACKER,
    // which is why it resolves `ef h` in the equipped-weapon DAT; `ef h` links global `hit1`,
    // whose generators are AttachType::TargetActor and therefore land on the victim again
    // (research/xim ParticleGeneratorAttachment.kt updateAssociatedPosition). Every tier must be present for a
    // single spark to appear, so this pins all three at once.
    #[test]
    fn melee_hit_chain_flattens_to_target_attached_sparks() {
        let (Some(skeleton), Some(weapon), Some((global_scheds, global_assets))) = (
            routines_in_file(ffxi_dat::file_ids::HUME_M_SKELETON_FILE),
            routines_in_file(HUME_M_MAIN_WEAPON_FILE),
            global_effect_dir(),
        ) else {
            return;
        };
        let lookup = RoutineLookup::new()
            .with_dat(&skeleton)
            .with_dat(&weapon)
            .with_dat(&global_scheds);

        let active = ActiveScheduler::from_routine(&lookup, b"chit")
            .expect("the hit-flash routine flattens across skeleton -> weapon -> global");
        let sparks: Vec<([u8; 4], [u8; 4])> = active
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::Particle)
            .map(|t| (t.stage.local_dir, t.stage.id))
            .collect();
        assert!(
            !sparks.is_empty(),
            "chit -> ef h -> hit1 must reach the spark generators, got {:?}",
            active.stages
        );

        // The reason the lookup has to be directory-scoped at all: ROM/0/0.DAT defines `g010`
        // several times over, and the flat by-name map keeps whichever the walk saw last.
        let g010_dirs = global_assets
            .particle_defs_by_dir
            .keys()
            .filter(|(_, name)| name == b"g010")
            .count();
        assert!(
            g010_dirs > 1,
            "expected duplicate `g010` generators across directories, found {g010_dirs}"
        );

        use ffxi_dat::particle_gen::attach_mode;
        for (local_dir, id) in &sparks {
            assert_eq!(
                local_dir, b"hit1",
                "the spark generators are authored in the `hit1` directory"
            );
            let def = global_assets
                .particle_def(*local_dir, id)
                .unwrap_or_else(|| panic!("global dir defines {}", String::from_utf8_lossy(id)));
            assert!(
                matches!(
                    def.attach_mode,
                    attach_mode::TARGET | attach_mode::TARGET_WITH_SOURCE_YAW
                ),
                "{} spawns on the victim, not the swinger",
                String::from_utf8_lossy(id)
            );
        }
    }

    // The victim's reaction routine must survive the same flatten: `damg` keeps its 0x09 `chit`
    // link as a stage (so the runtime can flip it) rather than inlining it onto the victim.
    #[test]
    fn real_dat_damg_keeps_the_hit_flash_as_a_target_link() {
        let (Some(skeleton), Some((global_scheds, _))) = (
            routines_in_file(ffxi_dat::file_ids::HUME_M_SKELETON_FILE),
            global_effect_dir(),
        ) else {
            return;
        };
        let lookup = RoutineLookup::new()
            .with_dat(&skeleton)
            .with_dat(&global_scheds);
        let active =
            ActiveScheduler::from_routine(&lookup, b"damg").expect("the skeleton has `damg`");
        assert!(
            active.stages.iter().any(|t| {
                t.stage.kind == StageKind::SubRoutineOnTarget && &t.stage.id == b"chit"
            }),
            "got {:?}",
            active.stages
        );
    }

    // (skips without an install): Rarab's `damg` flinch stage carries the
    // retail-authored animationDuration, and dispatch_flinch_stages plays it on a pose-idle
    // host - dfi? for the mob itself, dfm? when the same model is tracked as a PC. Before this
    // consumer existed the stage was parsed and dropped: hits landed as sound while the victim
    // stood still.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_rarab_flinch_stage_plays_the_idle_clip() {
        const RARAB_FILE: u32 = 1569;

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(RARAB_FILE) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let (schedulers, _, _) = parse_action_bytes(&bytes);

        let damg = schedulers
            .iter()
            .find(|s| &s.name == b"damg")
            .expect("Rarab ships the damg reaction routine");
        let flinch = damg
            .stages
            .iter()
            .find(|t| t.stage.kind == StageKind::FlinchOnCaster)
            .expect("damg carries the 0x21 flinch stage");
        assert_eq!(
            flinch.stage.flinch_duration,
            Some(24.0),
            "retail authors Rarab's flinch at 24 frames"
        );

        let loaded = crate::ffxi_actor_render::load_npc(&root, RARAB_FILE)
            .expect("Rarab loads from the install");

        for (kind, want_prefix) in [
            (kuluu_snapshot::EntityKind::Mob, "dfi"),
            (kuluu_snapshot::EntityKind::Pc, "dfm"),
        ] {
            let actor = crate::ffxi_actor_render::make_render_actor(
                &loaded,
                0,
                Vec::new(),
                RARAB_FILE,
                0.0,
                1.0,
            );
            assert!(actor.is_pose_idle(), "a fresh actor is pose-idle");

            let mut app = App::new();
            app.add_message::<SchedulerStageEvent>()
                .add_systems(Update, dispatch_flinch_stages);
            let child = app.world_mut().spawn(actor).id();
            let parent = app
                .world_mut()
                .spawn(crate::components::WorldEntity {
                    id: RARAB_FILE,
                    act_index: 0,
                    kind,
                })
                .id();
            app.world_mut().entity_mut(child).insert(ChildOf(parent));

            app.world_mut().write_message(SchedulerStageEvent {
                identity: Default::default(),
                actor: parent,
                target: None,
                stage: TimedStage {
                    frame: 0,
                    stage: flinch.stage,
                },
                scheduler: *b"damg",
            });
            app.update();

            let clip = app
                .world()
                .entity(child)
                .get::<crate::ffxi_actor_render::FfxiRenderActor>()
                .unwrap()
                .active_action_clip()
                .expect("the flinch stage started a completion motion");
            assert!(
                clip.as_str().starts_with(want_prefix),
                "{kind:?} host plays the {want_prefix}? family, got {clip:?}"
            );
        }
    }

    // Retail-DAT guard (skips without an install). dam0 hands each melee resolution to its
    // victim routine, and the PC battle DAT's routine poses the victim: a Hit flinches with
    // dfm?, and Guard, Block and Parry run gurd, gur1 and pary, whose 0x5A stage plays the
    // gdm? or pym? pose. The fixture is the paired block scenario: a HumeM PLD with a Bronze
    // Sword and a Kite Shield.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_melee_resolution_selects_the_pc_victim_pose() {
        const BRONZE_SWORD_LOOK: u16 = 0x6000 | 268;
        const KITE_SHIELD_LOOK: u16 = 0x7000 | 25;
        const HUME_M: u8 = 1;
        use ffxi_proto::melee::ActionResolution;

        let (Some(root), Some((global, _))) =
            (ffxi_dat::archive::open_test_install(), global_effect_dir())
        else {
            return;
        };
        let main = crate::look_resolver::resolve_equipment_slot(BRONZE_SWORD_LOOK, HUME_M);
        let sub = crate::look_resolver::resolve_equipment_slot(KITE_SHIELD_LOOK, HUME_M);
        let mut equipment: Vec<u32> = main.into_iter().chain(sub).collect();
        equipment.extend(
            (1u16..=5).filter_map(|slot| {
                crate::look_resolver::resolve_equipment_slot(slot << 12, HUME_M)
            }),
        );
        let loaded =
            crate::ffxi_actor_render::load_pc(&root, HUME_M, false, &equipment, None, main, sub)
                .expect("the HumeM PLD loads from the install");
        let new_actor =
            || crate::ffxi_actor_render::make_render_actor(&loaded, 0, Vec::new(), 8, 0.0, 1.0);
        let routines_owner = new_actor();
        let lookup = RoutineLookup::new()
            .with_actor(routines_owner.routines())
            .with_dat(&global);

        for (resolution, routine, pose_prefix) in [
            (ActionResolution::Hit, *b"damg", "dfm"),
            (ActionResolution::Guard, *b"gurd", "gdm"),
            (ActionResolution::Block, *b"gur1", "gdm"),
            (ActionResolution::Parry, *b"pary", "pym"),
        ] {
            let ctx = HitContext {
                resolution: resolution.to_wire().into(),
                info: 0,
                attacker_id: ffxi_dat::npc_names::compose_id(0, 1),
                offhand_context: Some(false),
            };
            assert_eq!(
                evaluate_switch(&lookup, b"dam0", &ctx, UnknownFieldPolicy::Random),
                vec![routine],
                "{resolution:?}"
            );
            let reaction = lookup
                .get(&routine)
                .unwrap_or_else(|| panic!("the PC ships {}", fourcc(routine)))
                .stages
                .iter()
                .find(|t| {
                    matches!(
                        t.stage.kind,
                        StageKind::FlinchOnCaster | StageKind::DefendPoseOnCaster
                    )
                })
                .copied()
                .unwrap_or_else(|| panic!("{} carries a victim pose stage", fourcc(routine)));
            if reaction.stage.kind == StageKind::DefendPoseOnCaster {
                assert_eq!(
                    reaction.stage.defend_pose.map(|p| p.animation_duration),
                    Some(16.0),
                    "{} pose duration",
                    fourcc(routine)
                );
            }

            let mut app = App::new();
            app.add_message::<SchedulerStageEvent>()
                .add_systems(Update, dispatch_flinch_stages);
            let child = app.world_mut().spawn(new_actor()).id();
            let parent = app
                .world_mut()
                .spawn(crate::components::WorldEntity {
                    id: 8,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                })
                .id();
            app.world_mut().entity_mut(child).insert(ChildOf(parent));
            app.world_mut().write_message(SchedulerStageEvent {
                identity: Default::default(),
                actor: parent,
                target: None,
                stage: reaction,
                scheduler: routine,
            });
            app.update();

            let clip = app
                .world()
                .entity(child)
                .get::<crate::ffxi_actor_render::FfxiRenderActor>()
                .unwrap()
                .active_action_clip()
                .unwrap_or_else(|| panic!("{resolution:?} started no victim pose"));
            assert!(
                clip.as_str().starts_with(pose_prefix),
                "{resolution:?} plays {pose_prefix}?, got {clip:?}"
            );
        }
    }

    // The swing routine the melee dispatcher merges must still reach the 0x2B damage callback —
    // that is the frame the reaction (and therefore the spark chain) is handed off on.
    #[test]
    fn real_dat_swing_reaches_the_damage_callback() {
        let (Some(motion), Some((global_scheds, _))) = (
            routines_in_file(HUME_M_WEAPON_MOTION_FILE),
            global_effect_dir(),
        ) else {
            return;
        };
        let lookup = RoutineLookup::new()
            .with_dat(&motion)
            .with_dat(&global_scheds);
        let active = ActiveScheduler::effects_only_merged(&lookup, &[*b"atk0", *b"ati0"])
            .expect("the swing flattens");
        assert!(
            active
                .stages
                .iter()
                .any(|t| t.stage.kind == StageKind::DamageCallback),
            "got {:?}",
            active.stages
        );
    }

    // vendor/server/src/map/attack.h AttackAnimation -> the limb routine
    // research/xim Actor.kt displayAutoAttack enqueues.
    #[test]
    fn swing_routines_follow_lsb_attack_animation_order() {
        use ffxi_proto::melee::AttackAnimation;
        assert_eq!(swing_routine(AttackAnimation::RightAttack), Some(*b"ati0"));
        assert_eq!(swing_routine(AttackAnimation::LeftAttack), Some(*b"bti0"));
        assert_eq!(swing_routine(AttackAnimation::RightKick), Some(*b"cti0"));
        assert_eq!(swing_routine(AttackAnimation::LeftKick), Some(*b"dti0"));
        assert_eq!(swing_routine(AttackAnimation::Throw), None);
    }

    /// research/xim Actor.kt onAttackMainHand / onAttackSubHand: travelling selects the direction of
    /// travel; standing (and the H2H kicks, which have no directional form there) does not.
    #[test]
    fn moving_swings_take_the_direction_of_travel_routine() {
        use ffxi_actor::actor_state::Direction;
        use ffxi_proto::melee::AttackAnimation;

        let name = |n: Option<[u8; 4]>| n.map(|b| String::from_utf8_lossy(&b).into_owned());
        let main = |d| name(moving_swing_routine(AttackAnimation::RightAttack, d));
        let off = |d| name(moving_swing_routine(AttackAnimation::LeftAttack, d));

        assert_eq!(main(Direction::Forward).as_deref(), Some("atf0"));
        assert_eq!(main(Direction::Left).as_deref(), Some("atl0"));
        assert_eq!(main(Direction::Right).as_deref(), Some("atr0"));
        assert_eq!(main(Direction::Backward).as_deref(), Some("atb0"));

        assert_eq!(off(Direction::Forward).as_deref(), Some("btf0"));
        assert_eq!(off(Direction::Left).as_deref(), Some("btl0"));
        assert_eq!(off(Direction::Right).as_deref(), Some("btr0"));
        assert_eq!(off(Direction::Backward).as_deref(), Some("btb0"));

        assert_eq!(
            moving_swing_routine(AttackAnimation::RightAttack, Direction::None),
            None
        );
        assert_eq!(
            moving_swing_routine(AttackAnimation::LeftAttack, Direction::None),
            None
        );
        for d in [
            Direction::Forward,
            Direction::Left,
            Direction::Right,
            Direction::Backward,
        ] {
            assert_eq!(moving_swing_routine(AttackAnimation::RightKick, d), None);
            assert_eq!(moving_swing_routine(AttackAnimation::LeftKick, d), None);
        }
    }

    /// One BATTLE2 melee start is answered once. Captured live on a strafe hold: the scheduler arm and
    /// the pose pass classified the same swing from motion samples four tenths of a millisecond apart,
    /// took `None` and `Right`, and put an `atr0`'s sounds and damage over a standing body.
    #[test]
    fn one_melee_start_gets_one_travel_answer() {
        use ffxi_actor::actor_state::Direction;
        let mut memo = MeleeTravel::default();
        assert_eq!(
            memo.for_event(7, || Direction::Right),
            Direction::Right,
            "first sight classifies"
        );
        assert_eq!(
            memo.for_event(7, || Direction::None),
            Direction::Right,
            "the other consumer replays that answer rather than re-reading motion"
        );
        assert_eq!(
            memo.for_event(8, || Direction::Left),
            Direction::Left,
            "a different start classifies on its own samples"
        );
    }

    #[test]
    fn retained_melee_batches_replay_without_reclassifying() {
        use crate::snapshot::EventLog;
        use ffxi_actor::actor_state::Direction;

        let mut events = EventLog::default();
        let mut memo = MeleeTravel::default();
        for _ in 0..2 {
            for _ in 0..EVENT_LOG_CAP {
                events.push(kuluu_snapshot::ViewerEvent::ActionStarted {
                    actor_id: 1,
                    action_id: 0,
                    action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                    target_id: None,
                    result: None,
                    animation: None,
                    outcome: None,
                    first_value: None,
                });
            }
            assert_eq!(events.recent.len(), EVENT_LOG_CAP);
            for (event_index, _) in events.recent_with_index() {
                assert_eq!(
                    memo.for_event(event_index, || Direction::Right),
                    Direction::Right
                );
            }
            for (event_index, _) in events.recent_with_index() {
                assert_eq!(
                    memo.for_event(event_index, || panic!("retained melee start reclassified")),
                    Direction::Right,
                );
            }
            assert_eq!(memo.answered.len(), EVENT_LOG_CAP);
        }
    }

    /// The swings the race weapon-motion DAT actually ships, and which clip each one names: those
    /// Motion stages are exactly what the pose pass resolves. `atf0` and `atb0` share the authored
    /// lunge clip; only left/right have their own.
    #[test]
    fn real_dat_moving_swings_name_their_clips() {
        let Some(motion) = routines_in_file(HUME_M_WEAPON_MOTION_FILE) else {
            return;
        };
        let clip_of = |name: &[u8; 4]| {
            motion
                .iter()
                .find(|s| &s.name == name)
                .and_then(|s| s.stages.iter().find(|t| t.stage.kind == StageKind::Motion))
                .map(|t| String::from_utf8_lossy(&t.stage.id).into_owned())
        };
        for (routine, clip) in [
            (b"atf0", "amb?"),
            (b"atb0", "amb?"),
            (b"atr0", "amr?"),
            (b"atl0", "aml?"),
        ] {
            assert_eq!(
                clip_of(routine).as_deref(),
                Some(clip),
                "{} names {clip} as its motion",
                String::from_utf8_lossy(routine)
            );
        }
    }

    /// research/xim Actor.kt onAttackMainHand draws a standing swing over the limb's authored variants; kuluu
    /// keys that draw to the swing's event index so its two consumers (sounds, pose) cannot disagree. The
    /// selection law these pin: candidates are only routines this model carries, a carried travelling routine
    /// wins over any standing draw, and an empty candidate set falls through to `ati0` as it always did.
    #[test]
    fn standing_swing_draws_stay_inside_the_carried_variants() {
        use ffxi_actor::actor_state::Direction;
        use ffxi_proto::melee::AttackAnimation;

        let three = holds(&[*b"ati0", *b"ati1", *b"ati2"]);
        let picks: Vec<[u8; 4]> = (0..6)
            .map(|seed| {
                swing_routine_for(
                    AttackAnimation::RightAttack,
                    Direction::None,
                    seed,
                    None,
                    &three,
                )
            })
            .collect();
        assert!(
            picks
                .iter()
                .all(|p| matches!(p, b"ati0" | b"ati1" | b"ati2")),
            "drew {picks:?}, outside the carried set"
        );
        let distinct = picks.iter().collect::<std::collections::BTreeSet<_>>();
        assert!(
            distinct.len() >= 2,
            "six standing swings all drew {picks:?}"
        );
        for (seed, pick) in picks.iter().enumerate() {
            assert_eq!(
                *pick,
                swing_routine_for(
                    AttackAnimation::RightAttack,
                    Direction::None,
                    seed as u64,
                    None,
                    &three
                ),
                "the same seed drew differently"
            );
        }

        let with_travel = holds(&[*b"ati0", *b"ati1", *b"atr0"]);
        assert_eq!(
            swing_routine_for(
                AttackAnimation::RightAttack,
                Direction::Right,
                3,
                None,
                &with_travel
            ),
            *b"atr0",
            "a carried travelling routine must win the pick"
        );

        let standing_only = swing_routine_for(
            AttackAnimation::RightAttack,
            Direction::Left,
            1,
            None,
            &three,
        );
        assert!(
            matches!(&standing_only, b"ati0" | b"ati1" | b"ati2"),
            "an uncarried travel direction falls back to the standing draw, got {standing_only:?}"
        );

        let one = holds(&[*b"bti0"]);
        for seed in 0..4 {
            assert_eq!(
                swing_routine_for(
                    AttackAnimation::LeftAttack,
                    Direction::None,
                    seed,
                    None,
                    &one
                ),
                *b"bti0",
                "a limb with one variant draws it every time"
            );
        }

        let kicks = holds(&[*b"ati0", *b"cti1"]);
        assert_eq!(
            swing_routine_for(AttackAnimation::RightKick, Direction::None, 7, None, &kicks),
            *b"cti1",
            "the kick draws its own limb, not the main hand"
        );

        let nothing = holds(&[]);
        assert_eq!(
            swing_routine_for(
                AttackAnimation::LeftAttack,
                Direction::None,
                5,
                None,
                &nothing
            ),
            *b"ati0",
            "an uncarried limb falls through to ati0 exactly as before"
        );
    }

    /// The reference never repeats the previous swing: two carried routines alternate, three never repeat, and
    /// the draw still reaches every routine over many swings.
    #[test]
    fn a_swing_never_repeats_the_previous_one() {
        use ffxi_actor::actor_state::Direction;
        use ffxi_proto::melee::AttackAnimation;

        for carried in [vec![*b"ati0", *b"ati1"], vec![*b"ati0", *b"ati1", *b"ati2"]] {
            let has = holds(&carried);
            let mut last = None;
            let mut seen = std::collections::BTreeSet::new();
            for seed in 0..200 {
                let pick = swing_routine_for(
                    AttackAnimation::RightAttack,
                    Direction::None,
                    seed,
                    last,
                    &has,
                );
                assert_ne!(Some(pick), last, "repeat at seed {seed}");
                seen.insert(pick);
                last = Some(pick);
            }
            assert_eq!(seen.len(), carried.len(), "{carried:?} drew {seen:?}");
        }
    }

    /// Per-actor last swing, and one pick per melee start shared by both consumers.
    #[test]
    fn the_pick_is_memoised_per_event_and_remembered_per_actor() {
        let mut memo = MeleeTravel::default();
        let first = memo.swing_for_event(1, 9, |last| {
            assert_eq!(last, None);
            *b"ati0"
        });
        assert_eq!(first, *b"ati0");
        assert_eq!(memo.swing_for_event(1, 9, |_| unreachable!()), *b"ati0");
        memo.swing_for_event(2, 9, |last| {
            assert_eq!(last, Some(*b"ati0"));
            *b"ati1"
        });
        memo.swing_for_event(3, 4, |last| {
            assert_eq!(last, None, "another actor has its own last swing");
            *b"ati1"
        });
    }

    fn holds(names: &[[u8; 4]]) -> impl Fn([u8; 4]) -> bool {
        let names = names.to_vec();
        move |r| names.contains(&r)
    }

    /// What the shipped race weapon-motion DAT carries for standing swings. More than one `ati?` is what makes
    /// variety real on installed data rather than only possible in the selector.
    #[test]
    fn real_dat_standing_swing_variants_exist() {
        let Some(motion) = routines_in_file(HUME_M_WEAPON_MOTION_FILE) else {
            return;
        };
        let mut names: Vec<String> = motion
            .iter()
            .filter(|s| &s.name[..3] == b"ati" && s.name[3].is_ascii_digit())
            .map(|s| String::from_utf8_lossy(&s.name).into_owned())
            .collect();
        names.sort();
        let before = names.len();
        names.dedup();
        assert_eq!(names.len(), before, "duplicate routine names: {names:?}");
        assert!(
            before >= 2,
            "file {HUME_M_WEAPON_MOTION_FILE} carries {names:?}"
        );
    }

    // Retail-DAT guard (skips without an install): the Carrion Worm's dig (`ini1`) and pop-up
    // (`init`) each carry the AnimationLock the pose-pass hold keys on and the StopRoutine
    // that stops the other, so both halves of StopRoutine are exercised by one file. Read
    // straight off disk: which VTABLE app claims the file id is not the point here.
    #[test]
    fn real_dat_worm_dig_and_pop_carry_their_locks_and_stops() {
        const WORM_DIG_LOCK_TICKS: u16 = 112;
        const WORM_POP_LOCK_TICKS: u16 = 188;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let path = root.root().join("ROM").join("5").join("64.DAT");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skipping: no {}", path.display());
            return;
        };
        let (schedulers, _, _) = parse_action_bytes(&bytes);

        for (name, lock_dur, stops) in [
            (*b"ini1", WORM_DIG_LOCK_TICKS, *b"init"),
            (*b"init", WORM_POP_LOCK_TICKS, *b"ini1"),
        ] {
            let routine = schedulers
                .iter()
                .find(|s| s.name == name)
                .unwrap_or_else(|| panic!("worm DAT has {name:?}",));
            let lock = routine
                .stages
                .iter()
                .find(|t| t.stage.kind == StageKind::AnimationLock)
                .unwrap_or_else(|| {
                    panic!(
                        "{name:?} carries an AnimationLock stage, got {:?}",
                        routine.stages
                    )
                });
            assert_eq!(lock.frame, 0, "{name:?} locks from frame 0");
            assert_eq!(
                lock.stage.duration_frames as u16, lock_dur,
                "retail measures the {name:?} lock at {lock_dur} ticks"
            );
            let stop = routine
                .stages
                .iter()
                .find(|t| t.stage.kind == StageKind::StopRoutine)
                .unwrap_or_else(|| {
                    panic!(
                        "{name:?} carries a StopRoutine stage, got {:?}",
                        routine.stages
                    )
                });
            assert_eq!(&stop.stage.id, &stops, "{name:?} stops {stops:?}");
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn empty_parsed() -> Arc<ParsedActionDat> {
        Arc::new(ParsedActionDat {
            schedulers: Vec::new(),
            assets: Arc::default(),
            cameras: ActionDatCameras::new(),
            auto_starts: Vec::new(),
        })
    }

    // The bead's acceptance criterion: repeated casts of the same spell hit the cache. A hit must
    // also count as a use, or a spammed spell would be the first thing evicted.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn action_dat_lru_evicts_least_recently_used_not_promoted_hits() {
        let mut lru = ActionDatLru::default();
        for id in 0..ACTION_DAT_CACHE_CAP as u32 {
            lru.insert(id, empty_parsed());
        }
        assert!(
            lru.get_and_promote(0).is_some(),
            "filled to cap, no eviction"
        );

        lru.insert(ACTION_DAT_CACHE_CAP as u32, empty_parsed());
        assert!(
            lru.get_and_promote(0).is_some(),
            "the promoted entry survives the over-cap insert"
        );
        assert!(
            lru.get_and_promote(1).is_none(),
            "the least-recently-used entry is the one evicted"
        );
        assert!(lru.get_and_promote(2).is_some());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn action_dat_lru_reinsert_refreshes_recency_without_duplicating() {
        let mut lru = ActionDatLru::default();
        lru.insert(7, empty_parsed());
        for id in 100..100 + (ACTION_DAT_CACHE_CAP as u32 - 1) {
            lru.insert(id, empty_parsed());
        }
        assert_eq!(lru.map.len(), ACTION_DAT_CACHE_CAP);

        lru.insert(7, empty_parsed());
        assert_eq!(
            lru.map.len(),
            ACTION_DAT_CACHE_CAP,
            "re-insert does not double-count"
        );

        lru.insert(999, empty_parsed());
        assert!(
            lru.get_and_promote(100).is_none(),
            "the oldest untouched entry is evicted"
        );
        assert!(
            lru.get_and_promote(7).is_some(),
            "the re-insert refreshed 7's recency"
        );
        assert!(lru.get_and_promote(999).is_some());
    }

    /// A launcher DAT-path change re-inserts every `*DatRoot`; the cache's parses belong to the
    /// root they loaded from, so `adopt_root` drops them — serving them after the swap would
    /// render that install's effects.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn adopting_a_root_drops_the_previous_installs_parses() {
        const FILE_ID: u32 = 4242;
        let mut cache = ActionDatCache::default();
        cache.lru.insert(FILE_ID, empty_parsed());
        assert!(cache.lru.get_and_promote(FILE_ID).is_some());

        cache.adopt_root(None);
        assert!(
            cache.lru.get_and_promote(FILE_ID).is_none(),
            "a parse from the previous root must not survive the swap"
        );
    }

    /// `adopt_action_dat_root` and `poll_action_main_dll` only reach a real client through
    /// `SchedulerRuntimePlugin`, and the tests around them register their own copies — so without
    /// this pin the plugin's registrations could be deleted with every test still green while
    /// `ActionMainDll` stays absent: every weaponskill file-id lookup returns None and every
    /// emote degrades to `play_local_emote_clip`. The kuluu side pins the other half of the
    /// wiring (`insert_dat_roots_hands_the_scheduler_runtime_the_shared_root`). The wiring
    /// systems need only the resources the plugin installs; the dispatchers sharing their
    /// schedule need a live session's, so their missing-parameter errors are ignored here.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_plugin_loads_the_main_dll_from_the_wired_root() {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.set_error_handler(bevy::ecs::error::ignore);
        app.add_plugins(SchedulerRuntimePlugin);

        for _ in 0..MAIN_DLL_TASK_POLLS {
            app.update();
            if app.world().get_resource::<ActionMainDll>().is_some() {
                return;
            }
            std::thread::sleep(MAIN_DLL_POLL_INTERVAL);
        }
        panic!("SchedulerRuntimePlugin must load ActionMainDll from the wired ActionDatRoot");
    }

    /// The dispatchers must see the root the host wired, not one they open themselves: a cache
    /// keyed to a different install is exactly the launcher-reload bug above.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn adopt_action_dat_root_hands_the_wired_root_to_the_cache() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let root = Arc::new(root);
        let mut app = App::new();
        app.init_resource::<ActionDatCache>()
            .insert_resource(ActionDatRoot(Some(root.clone())))
            .add_systems(
                Update,
                adopt_action_dat_root.run_if(resource_exists_and_changed::<ActionDatRoot>),
            );
        app.update();

        let adopted = app
            .world()
            .resource::<ActionDatCache>()
            .root
            .clone()
            .expect("the wired root reaches the cache");
        assert!(
            Arc::ptr_eq(&adopted, &root),
            "the cache must load through the wired root, not its own"
        );
    }

    /// Bounded so a stuck task fails the test instead of hanging it; the load is one
    /// ~2.8 MB read plus a handful of marker scans, so this is orders of magnitude of slack.
    #[cfg(not(target_arch = "wasm32"))]
    const MAIN_DLL_TASK_POLLS: usize = 600;
    // The playable look race the dispatchers key on most; HumeM=1 per
    // ffxi-dat/src/main_dll.rs::base_emote_index.
    #[cfg(not(target_arch = "wasm32"))]
    const HUME_MALE_LOOK_RACE: u8 = 1;
    #[cfg(not(target_arch = "wasm32"))]
    const MAIN_DLL_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(10);

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn main_dll_cache_is_one_arc_per_root_and_remembers_an_unreadable_root() {
        let missing = std::env::temp_dir().join(format!(
            "kuluu-render-main-dll-missing-{}",
            std::process::id()
        ));
        assert!(main_dll_for_root(&missing).is_none());
        assert!(main_dll_for_root(&missing).is_none());

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let first = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        let again = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        assert!(Arc::ptr_eq(&first, &again), "one load per root");

        let copy =
            std::env::temp_dir().join(format!("kuluu-render-main-dll-copy-{}", std::process::id()));
        std::fs::create_dir_all(&copy).expect("temp root");
        std::fs::copy(root.root().join("FFXiMain.dll"), copy.join("FFXiMain.dll"))
            .expect("copy FFXiMain.dll");
        let other = main_dll_for_root(&copy).expect("the copy loads");
        assert!(
            !Arc::ptr_eq(&first, &other),
            "a different root must be a different dll"
        );
        assert_eq!(
            other.base_race_config_index(HUME_MALE_LOOK_RACE),
            first.base_race_config_index(HUME_MALE_LOOK_RACE)
        );
        let _ = std::fs::remove_dir_all(&copy);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn env_install_root_follows_the_dat_path_precedence() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        assert_eq!(
            install_root_from_env().as_deref(),
            Some(root.root()),
            "the env-resolved root must be the one the install registry names"
        );
    }

    /// The tables `dispatch_action_started` (weaponskill file ids) and `dispatch_entity_emoted`
    /// (emote file ids) read must survive the move off the render thread: what lands in
    /// `ActionMainDll` has to answer identically to a direct `MainDll::load` of the same root.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn real_dat_action_main_dll_lands_off_thread_with_the_same_tables() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let direct = ffxi_dat::main_dll::MainDll::load(root.root()).expect("FFXiMain.dll loads");
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);

        let mut app = App::new();
        app.init_resource::<ActionDatCache>()
            .insert_resource(ActionDatRoot(Some(Arc::new(root))))
            .add_systems(
                Update,
                (
                    adopt_action_dat_root.run_if(resource_exists_and_changed::<ActionDatRoot>),
                    poll_action_main_dll,
                )
                    .chain(),
            );

        let mut landed = None;
        for _ in 0..MAIN_DLL_TASK_POLLS {
            app.update();
            if let Some(dll) = app.world().get_resource::<ActionMainDll>() {
                landed = dll.0.clone();
                break;
            }
            std::thread::sleep(MAIN_DLL_POLL_INTERVAL);
        }
        let landed = landed.expect("FFXiMain.dll lands as ActionMainDll");

        // Swept over the whole index space rather than the playable races: the same index space
        // is reached by non-playable look bytes too (ffxi-dat/src/main_dll.rs
        // `MainDll::base_race_config_index`, 32..=36 ridden chocobo), and an out-of-range index
        // has to read `None` on both sides just the same.
        for race in u8::MIN..=u8::MAX {
            assert_eq!(
                landed.base_weapon_skill_index(race),
                direct.base_weapon_skill_index(race),
                "weaponskill base for race {race}"
            );
            assert_eq!(
                landed.base_emote_index(race),
                direct.base_emote_index(race),
                "emote base for race {race}"
            );
        }
        assert!(
            landed
                .base_weapon_skill_index(HUME_MALE_LOOK_RACE)
                .is_some(),
            "the race bases the dispatchers key on are actually populated"
        );
    }

    // research/xim ParticleLinkedDataProviders.kt getParticleMesh — a generator's linked mesh resolves
    // in the directory the generator was authored in before any wider scope. Names taken from
    // ROM/338/100.DAT, which declares `grw1` in both `geo0` and `run0` (particle_sim.rs
    // `directory_scoped_mesh` pins the retail file itself).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn linked_mesh_lookups_prefer_the_generator_directory() {
        const MESH: [u8; 4] = *b"grw1";
        const DIR_A: [u8; 4] = *b"geo0";
        const DIR_B: [u8; 4] = *b"run0";
        const OTHER: [u8; 4] = *b"zzzz";

        fn d3m(texture: &[u8; 16]) -> ffxi_dat::d3m::D3m {
            ffxi_dat::d3m::D3m {
                name: MESH,
                num_triangles: 0,
                texture_name: *texture,
                vertices: Vec::new(),
            }
        }

        let a = d3m(b"eff1    grw1    ");
        let b = d3m(b"eff     grh1    ");
        let mut assets = ActionAssets::default();
        assets.d3ms_by_dir.insert((DIR_A, MESH), a.clone());
        assets.d3ms_by_dir.insert((DIR_B, MESH), b.clone());
        assets.d3ms.insert(MESH, b.clone());

        assert_eq!(
            assets.d3m(DIR_A, &MESH).map(|d| d.texture_name),
            Some(a.texture_name)
        );
        assert_eq!(
            assets.d3m(DIR_B, &MESH).map(|d| d.texture_name),
            Some(b.texture_name)
        );
        assert_eq!(
            assets.d3m(OTHER, &MESH).map(|d| d.texture_name),
            Some(b.texture_name),
            "an unscoped caller still falls back to the flat map"
        );
        assert!(assets.d3m(DIR_A, b"none").is_none());
    }

    /// Same tier order for the sprite sheets, whose texture tokens are the whole payload a
    /// wrong-directory match gets wrong. Names from ROM/1/33.DAT's `ligh` and `fire` copies of
    /// the `ligh` sheet.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn sprite_sheet_lookups_prefer_the_generator_directory() {
        const SHEET: [u8; 4] = *b"ligh";
        const DIR_A: [u8; 4] = *b"ligh";
        const DIR_B: [u8; 4] = *b"fire";

        fn sheet(category: &str, id: &str) -> ffxi_dat::sprite_sheet::ParticleSpriteSheet {
            ffxi_dat::sprite_sheet::ParticleSpriteSheet {
                frames: Vec::new(),
                category: category.to_string(),
                id: id.to_string(),
            }
        }

        let mut assets = ActionAssets::default();
        assets
            .sprite_sheets_by_dir
            .insert((DIR_A, SHEET), sheet("effect", "light"));
        assets
            .sprite_sheets_by_dir
            .insert((DIR_B, SHEET), sheet("fireefc", "light2"));
        assets
            .sprite_sheets
            .insert(SHEET, sheet("fireefc", "light2"));

        assert_eq!(
            assets
                .sprite_sheet(DIR_A, &SHEET)
                .map(|s| s.category.as_str()),
            Some("effect")
        );
        assert_eq!(
            assets
                .sprite_sheet(DIR_B, &SHEET)
                .map(|s| s.category.as_str()),
            Some("fireefc")
        );
        assert_eq!(
            assets
                .sprite_sheet(ffxi_dat::scheduler::NO_LOCAL_DIR, &SHEET)
                .map(|s| s.category.as_str()),
            Some("fireefc"),
            "an unscoped caller still falls back to the flat map"
        );
    }

    /// Fixture for the ActorHide cue (EVENT_HIDE / EVENT_HIDE_SELF): event 503's B4/C6/E1 reveals.
    fn actor_cue_app() -> App {
        let mut app = App::new();
        app.init_resource::<crate::snapshot::EventLog>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<crate::entity_table::EntityTable>()
            .init_resource::<CutsceneActorState>()
            .add_systems(Update, apply_cutscene_actor_cues);
        app
    }

    fn spawn_tracked_actor(app: &mut App, id: u32) -> Entity {
        let e = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                Transform::from_xyz(1.0, 0.0, 2.0),
                Visibility::Inherited,
            ))
            .id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(id, e);
        e
    }

    /// A move request starts no renderer walk; each VM walk step places the actor at the
    /// reported transform.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn actor_transform_cues_place_the_actor_and_move_requests_do_not() {
        use crate::test_support::NPC;
        let mut app = actor_cue_app();
        let npc = spawn_tracked_actor(&mut app, NPC);
        let start = app.world().get::<Transform>(npc).unwrap().translation;
        let actor = kuluu_snapshot::CutsceneActor::Entity { server_id: NPC };
        let push = |app: &mut App, cue| {
            app.world_mut()
                .resource_mut::<crate::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene { cue });
        };
        let yalm = EVENT_COORD_UNITS as i32;
        push(
            &mut app,
            CutsceneCue::ActorMove {
                actor,
                x: 40 * yalm,
                y: 0,
                z: 60 * yalm,
                heading: 0,
                speed: 10,
                spatial: false,
            },
        );
        app.update();
        let t = app.world().get::<Transform>(npc).unwrap();
        assert_eq!(t.translation, start, "a request does not move the actor");
        assert!(!app.world().resource::<CutsceneActorState>().is_touched(NPC));

        let heading = 1024;
        push(
            &mut app,
            CutsceneCue::ActorTransform {
                actor,
                x: 2 * yalm,
                y: -yalm,
                z: 3 * yalm,
                heading,
            },
        );
        app.update();
        let t = app.world().get::<Transform>(npc).unwrap();
        assert_eq!(t.translation, event_to_world(2 * yalm, -yalm, 3 * yalm));
        assert_eq!(t.rotation, event_heading_to_quat(heading));
        assert!(app.world().resource::<CutsceneActorState>().is_touched(NPC));
    }

    /// Zone 53 event 300: an NPC that turns to the local player faces where the event draws
    /// the player, not the server pose its Transform still holds when the cue applies.
    #[cfg(not(target_arch = "wasm32"))]
    fn self_look_at_app() -> (App, Entity) {
        const SELF: u32 = 0x0100_0010;
        let mut app = actor_cue_app();
        app.init_resource::<crate::snapshot::SceneState>()
            .init_resource::<crate::cutscene_self_placement::CutsceneSelfPlacement>()
            .add_systems(
                Update,
                crate::cutscene_self_placement::hold_cutscene_self_placement
                    .after(apply_cutscene_actor_cues),
            );
        app.world_mut()
            .resource_mut::<crate::entity_table::EntityTable>()
            .set_self_id(Some(SELF));
        let me = spawn_tracked_actor(&mut app, SELF);
        app.world_mut()
            .entity_mut(me)
            .insert(crate::components::IsSelf)
            .get_mut::<Transform>()
            .unwrap()
            .translation = Vec3::ZERO;
        let npc = spawn_tracked_actor(&mut app, 0x0103_507B);
        app.world_mut()
            .get_mut::<Transform>(npc)
            .unwrap()
            .translation = Vec3::new(2.0, 0.0, 0.0);
        (app, npc)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn push_self_place_and_look(app: &mut App, place: bool, look: bool) -> Vec3 {
        let yalm = EVENT_COORD_UNITS as i32;
        let (x, z) = (2 * yalm, -2 * yalm);
        let mut push = |cue| {
            app.world_mut()
                .resource_mut::<crate::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene { cue });
        };
        if place {
            push(CutsceneCue::ActorPlace {
                actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                x,
                y: 0,
                z,
                heading: 0,
            });
        }
        if look {
            push(CutsceneCue::ActorLookAt {
                actor: kuluu_snapshot::CutsceneActor::Entity {
                    server_id: 0x0103_507B,
                },
                target: kuluu_snapshot::CutsceneActor::LocalPlayer,
            });
        }
        event_to_world(x, 0, z)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn assert_faces(app: &mut App, npc: Entity, point: Vec3) {
        // The server walker writes the self Transform before the cues every frame.
        let me = app
            .world()
            .resource::<crate::scene::TrackedEntities>()
            .by_id[&0x0100_0010];
        app.world_mut()
            .get_mut::<Transform>(me)
            .unwrap()
            .translation = Vec3::ZERO;
        app.update();
        let t = app.world().get::<Transform>(npc).unwrap();
        let forward = t.rotation * Vec3::X;
        let want = (point - t.translation).with_y(0.0).normalize();
        assert!(
            (forward - want).length() < 1e-4,
            "forward {forward:?}, want {want:?}"
        );
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_look_at_the_local_player_aims_at_its_event_placement() {
        let (mut app, npc) = self_look_at_app();
        let placed = push_self_place_and_look(&mut app, true, true);
        assert_faces(&mut app, npc, placed);

        // A later look-at reads the placement the earlier frame held.
        let (mut app, npc) = self_look_at_app();
        let placed = push_self_place_and_look(&mut app, true, false);
        app.update();
        push_self_place_and_look(&mut app, false, true);
        assert_faces(&mut app, npc, placed);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_look_at_the_local_player_aims_at_its_pose_without_a_placement() {
        let (mut app, npc) = self_look_at_app();
        push_self_place_and_look(&mut app, true, false);
        app.update();
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        push_self_place_and_look(&mut app, false, true);
        assert_faces(&mut app, npc, Vec3::ZERO);
    }

    /// The floor snap lands on the floor under the placement unless the hold is set or no
    /// floor is in reach.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn event_placement_snaps_to_the_floor_unless_held() {
        use crate::dat_mzb::{ground_tests::slab_block, MzbCollisionGeometry, RemoteGroundWindow};
        let floor = MzbCollisionGeometry::from_block(slab_block(&[(0.25, Vec3::Y)]));
        let window = RemoteGroundWindow::DEFAULT;
        let free = kuluu_snapshot::EventActorFlags::default();
        let held = kuluu_snapshot::EventActorFlags {
            floor_snap_hold: true,
            ..free
        };
        let placed = Vec3::new(2.0, 1.0, -3.0);
        let snapped = event_placed_translation(Some(&floor), window, free, placed);
        assert_eq!(snapped, Vec3::new(2.0, 0.25, -3.0));
        assert_eq!(
            event_placed_translation(Some(&floor), window, held, placed),
            placed
        );
        assert_eq!(event_placed_translation(None, window, free, placed), placed);
        let out_of_reach = Vec3::new(2.0, 100.0, -3.0);
        assert_eq!(
            event_placed_translation(Some(&floor), window, free, out_of_reach),
            out_of_reach
        );
    }

    /// A place cue reads each actor's hold from the scene snapshot.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn actor_place_cues_apply_the_hold_of_each_actor() {
        const HELD: u32 = 0x0106_6284;
        const FREE: u32 = 0x0106_6285;
        let mut app = actor_cue_app();
        app.insert_resource(crate::dat_mzb::MzbCollisionGeometry::from_block(
            crate::dat_mzb::ground_tests::slab_block(&[(0.25, Vec3::Y)]),
        ));
        let mut scene = crate::snapshot::SceneState::default();
        scene.snapshot.event_actor_flags = vec![kuluu_snapshot::EventActorFlags {
            id: HELD,
            floor_snap_hold: true,
            ..Default::default()
        }];
        app.insert_resource(scene);
        let held = spawn_tracked_actor(&mut app, HELD);
        let free = spawn_tracked_actor(&mut app, FREE);
        let yalm = EVENT_COORD_UNITS as i32;
        for id in [HELD, FREE] {
            app.world_mut()
                .resource_mut::<crate::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene {
                    cue: CutsceneCue::ActorPlace {
                        actor: kuluu_snapshot::CutsceneActor::Entity { server_id: id },
                        x: 2 * yalm,
                        y: -yalm,
                        z: 3 * yalm,
                        heading: 0,
                    },
                });
        }
        app.update();
        let placed = event_to_world(2 * yalm, -yalm, 3 * yalm);
        let height = |e: Entity| app.world().get::<Transform>(e).unwrap().translation.y;
        assert_eq!(height(held), placed.y);
        assert_eq!(height(free), 0.25);
    }

    /// An NPC tracked over a one-slab floor at world height `FLOOR_Y`, centred
    /// on the event x/z that the floor-snap tests place it at.
    #[cfg(not(target_arch = "wasm32"))]
    fn floor_snap_app() -> (App, Entity) {
        let mut app = actor_cue_app();
        let floor = crate::dat_mzb::ground_tests::slab_block_at(
            Vec2::new(SNAP_X as f32, -(SNAP_Z as f32)),
            FLOOR_Y,
        );
        app.insert_resource(crate::dat_mzb::MzbCollisionGeometry::from_block(floor))
            .add_systems(
                Update,
                release_cutscene_actors.after(apply_cutscene_actor_cues),
            )
            .init_resource::<crate::snapshot::SceneState>();
        let npc = spawn_tracked_actor(&mut app, SNAP_NPC);
        (app, npc)
    }

    const SNAP_NPC: u32 = 0x010E_60D6;
    const SNAP_X: i32 = 2;
    const SNAP_Z: i32 = 3;
    const FLOOR_Y: f32 = 0.5;

    fn push_cue(app: &mut App, cue: CutsceneCue) {
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Cutscene { cue });
    }

    fn snap_actor() -> kuluu_snapshot::CutsceneActor {
        kuluu_snapshot::CutsceneActor::Entity {
            server_id: SNAP_NPC,
        }
    }

    /// A placement at world height `height` over the test floor.
    fn snap_place(height: f32) -> CutsceneCue {
        let yalm = EVENT_COORD_UNITS;
        CutsceneCue::ActorPlace {
            actor: snap_actor(),
            x: SNAP_X * yalm as i32,
            y: (-height * yalm) as i32,
            z: SNAP_Z * yalm as i32,
            heading: 0,
        }
    }

    fn snap_hold(set: bool) -> CutsceneCue {
        CutsceneCue::ActorFlag {
            target: snap_actor(),
            flag: kuluu_snapshot::EventActorFlag::FloorSnapHold,
            set,
        }
    }

    fn drawn_height(app: &App, npc: Entity) -> f32 {
        app.world().get::<Transform>(npc).unwrap().translation.y
    }

    /// With the hold clear a placement lands on the floor under it; the hold
    /// set before the placement, in the same frame, keeps the written height.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn event_placement_snaps_to_the_floor_unless_the_hold_is_set() {
        let (mut app, npc) = floor_snap_app();
        push_cue(&mut app, snap_place(1.5));
        app.update();
        assert!((drawn_height(&app, npc) - FLOOR_Y).abs() < 1e-3);

        push_cue(&mut app, snap_hold(true));
        push_cue(&mut app, snap_place(1.5));
        app.update();
        assert!((drawn_height(&app, npc) - 1.5).abs() < 1e-3);

        push_cue(&mut app, snap_hold(false));
        push_cue(&mut app, snap_place(1.0));
        app.update();
        assert!((drawn_height(&app, npc) - FLOOR_Y).abs() < 1e-3);
    }

    /// The hold is read at the placement, so a hold set after it in the same
    /// frame does not undo the snap.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn event_placement_reads_the_hold_in_cue_order() {
        let (mut app, npc) = floor_snap_app();
        push_cue(&mut app, snap_place(1.5));
        push_cue(&mut app, snap_hold(true));
        app.update();
        assert!((drawn_height(&app, npc) - FLOOR_Y).abs() < 1e-3);
    }

    /// A cue that clears the hold wins over a snapshot that still shows it set.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn event_placement_prefers_the_cue_hold_over_a_lagging_snapshot() {
        let (mut app, npc) = floor_snap_app();
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .event_actor_flags = vec![kuluu_snapshot::EventActorFlags {
            id: SNAP_NPC,
            floor_snap_hold: true,
            ..Default::default()
        }];
        push_cue(&mut app, snap_place(1.5));
        app.update();
        assert!((drawn_height(&app, npc) - 1.5).abs() < 1e-3);

        push_cue(&mut app, snap_hold(false));
        push_cue(&mut app, snap_place(1.5));
        app.update();
        assert!((drawn_height(&app, npc) - FLOOR_Y).abs() < 1e-3);
    }

    /// 0x1F walk steps snap; 0x5A spatial walk steps keep their height.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn walk_steps_snap_unless_the_walk_is_spatial() {
        let (mut app, npc) = floor_snap_app();
        let yalm = EVENT_COORD_UNITS as i32;
        let step = |height: f32| CutsceneCue::ActorTransform {
            actor: snap_actor(),
            x: SNAP_X * yalm,
            y: (-height * EVENT_COORD_UNITS) as i32,
            z: SNAP_Z * yalm,
            heading: 0,
        };
        let walk = |spatial| CutsceneCue::ActorMove {
            actor: snap_actor(),
            x: SNAP_X * yalm,
            y: 0,
            z: SNAP_Z * yalm,
            heading: 0,
            speed: 10,
            spatial,
        };
        push_cue(&mut app, walk(false));
        push_cue(&mut app, step(1.5));
        app.update();
        assert!((drawn_height(&app, npc) - FLOOR_Y).abs() < 1e-3);

        push_cue(&mut app, walk(true));
        push_cue(&mut app, step(1.5));
        app.update();
        assert!((drawn_height(&app, npc) - 1.5).abs() < 1e-3);
    }

    /// The event end drops the flag copy and the spatial walk marks, so the
    /// next event's placements start with the hold clear.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn cutscene_end_clears_the_floor_snap_state() {
        let (mut app, _) = floor_snap_app();
        push_cue(&mut app, snap_hold(true));
        app.update();
        assert!(!app.world().resource::<CutsceneActorState>().is_empty());
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        assert!(app.world().resource::<CutsceneActorState>().is_empty());
    }

    /// An NPC whose render child holds a loop-count-0 `tlk?` event motion, as Daggao's `tlk0`
    /// leaves it, with `routine` still queued on the parent when given. Runs one event end.
    #[cfg(not(target_arch = "wasm32"))]
    fn event_hold_app(routine: Option<ActiveScheduler>) -> (App, Entity) {
        const NPC: u32 = 0x010E_60CF;
        let mut app = App::new();
        app.init_resource::<crate::snapshot::EventLog>()
            .init_resource::<crate::snapshot::SceneState>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<crate::entity_table::EntityTable>()
            .init_resource::<CutsceneActorState>()
            .add_systems(Update, release_cutscene_actors);
        let parent = spawn_tracked_actor(&mut app, NPC);
        if let Some(routine) = routine {
            app.world_mut()
                .entity_mut(parent)
                .insert(ActiveSchedulers::one(routine));
        }
        let mut actor = crate::ffxi_actor_render::render_actor_stub(NPC);
        actor.begin_event_motion(
            ffxi_dat::datid::DatId::from_str("tlk?"),
            crate::ffxi_actor_render::CompletionMotion {
                local_clips: &[],
                duration_frames: 173.0,
                max_loops: 0,
                transition_in: crate::ffxi_actor_render::HalfFrames::from_dat(25),
                transition_out: crate::ffxi_actor_render::HalfFrames::ZERO,

                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        assert!(actor.holds_unlimited_motion());
        let child = app.world_mut().spawn((actor, ChildOf(parent))).id();
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        (app, child)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn holds_unlimited(app: &App, child: Entity) -> bool {
        app.world()
            .entity(child)
            .get::<crate::ffxi_actor_render::FfxiRenderActor>()
            .unwrap()
            .holds_unlimited_motion()
    }

    /// The routine that started the hold was pruned long before the event end, so the end
    /// releases the hold itself.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn the_event_end_releases_a_hold_whose_routine_is_gone() {
        let (app, child) = event_hold_app(None);
        assert!(!holds_unlimited(&app, child));
    }

    /// A running event routine still owns its actor's pose, so the hold stays.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn the_event_end_keeps_a_hold_a_running_event_routine_owns() {
        let mut routine = ActiveScheduler::from_scheduler(&make_scheduler(
            *b"stp0",
            vec![stage(600, StageKind::Motion, 0x05, *b"aa2?")],
        ));
        routine.cutscene_motion_actor = Some(kuluu_snapshot::CutsceneActor::Entity {
            server_id: 0x010E_60CF,
        });
        let (app, child) = event_hold_app(Some(routine));
        assert!(holds_unlimited(&app, child));
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn actor_retention_release_uses_the_committed_entity_pose() {
        const KEPT: u32 = 0x010E_60D5;
        let mut app = actor_cue_app();
        app.init_resource::<crate::snapshot::SceneState>()
            .add_systems(
                Update,
                release_cutscene_actors.after(apply_cutscene_actor_cues),
            );
        let walked = kuluu_snapshot::Vec3 {
            x: 2.0,
            y: 3.0,
            z: -1.0,
        };
        let original = kuluu_snapshot::Vec3 {
            x: 1.0,
            y: 1.0,
            z: 0.0,
        };
        let mut expected = Vec::new();
        for (id, pos, heading) in [(KEPT, walked, 64), (KEPT + 1, original, 0)] {
            let actor = spawn_tracked_actor(&mut app, id);
            expected.push((actor, pos, heading));
            let fixture = kuluu_snapshot::Entity {
                id,
                pos,
                heading,
                act_index: (id & 0xfff) as u16,
                kind: kuluu_snapshot::EntityKind::Npc,
                name: None,
                hp_pct: None,
                bt_target_id: 0,
                name_vis: None,
                face_target: 0,
                position_update: None,
                claim_id: 0,
                speed: 0,
                speed_base: 0,
                look: None,
                animation: 0,
                animationsub: 0,
                mount: None,
                status: 0,
                char_flags: Default::default(),
                monstrosity: false,
            };
            app.world_mut()
                .resource_mut::<crate::snapshot::SceneState>()
                .snapshot
                .entities
                .push(fixture);
            app.world_mut()
                .resource_mut::<crate::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene {
                    cue: CutsceneCue::ActorTransform {
                        actor: kuluu_snapshot::CutsceneActor::Entity { server_id: id },
                        x: 2000,
                        y: -1000,
                        z: 3000,
                        heading: 1024,
                    },
                });
        }
        app.update();
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        for (actor, pos, heading) in expected {
            let transform = app.world().get::<Transform>(actor).unwrap();
            assert_eq!(transform.translation, crate::coords::ffxi_to_bevy(pos));
            assert_eq!(transform.rotation, crate::coords::heading_to_quat(heading));
        }
    }

    fn push_hide(app: &mut App, target: kuluu_snapshot::CutsceneActor, hide: bool) {
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorHide { target, hide },
            });
    }

    fn push_transpar(
        app: &mut App,
        target: kuluu_snapshot::CutsceneActor,
        end_alpha: i32,
        duration_frames: i32,
    ) {
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: CutsceneCue::Transpar {
                    target,
                    end_alpha,
                    duration_frames,
                },
            });
    }

    /// Hides event 503's party lead (Curilla) and releases her on unhide.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn actor_hide_cue_hides_the_entity_and_unhide_releases_it() {
        use crate::test_support::NPC;
        let mut app = actor_cue_app();
        let npc = spawn_tracked_actor(&mut app, NPC);

        push_hide(
            &mut app,
            kuluu_snapshot::CutsceneActor::Entity { server_id: NPC },
            true,
        );
        app.update();
        assert!(
            app.world().get::<CutsceneHidden>(npc).is_some(),
            "hide must insert the marker so culling keeps it hidden in range"
        );
        assert_eq!(
            *app.world().get::<Visibility>(npc).unwrap(),
            Visibility::Hidden
        );
        let state = app.world().resource::<CutsceneActorState>();
        assert!(
            state.hidden.contains(&NPC),
            "hide must record the id for release"
        );

        push_hide(
            &mut app,
            kuluu_snapshot::CutsceneActor::Entity { server_id: NPC },
            false,
        );
        app.update();
        assert!(
            app.world().get::<CutsceneHidden>(npc).is_none(),
            "unhide must remove the marker; culling/sync own Visibility from here"
        );
        let state = app.world().resource::<CutsceneActorState>();
        assert!(state.hidden.is_empty());
    }

    /// The second Mog House Moogle: event 30023 holds its model, then shows it
    /// with the hide flag, and releases the hold before the next shot. The
    /// reference draws only the raindrop ripple until the release.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_model_hold_keeps_a_shown_actor_hidden_until_released() {
        const MOOGLE: u32 = 0x010E_6091;
        let actor = kuluu_snapshot::CutsceneActor::Entity { server_id: MOOGLE };
        let hold = |app: &mut App, hidden: bool| {
            app.world_mut()
                .resource_mut::<crate::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene {
                    cue: CutsceneCue::ActorModelHidden {
                        target: actor,
                        hidden,
                    },
                });
        };
        let mut app = actor_cue_app();
        let moogle = spawn_tracked_actor(&mut app, MOOGLE);

        hold(&mut app, true);
        push_hide(&mut app, actor, false);
        app.update();
        assert!(
            app.world().get::<CutsceneHidden>(moogle).is_some(),
            "the show cue must not draw a held model"
        );
        assert_eq!(
            *app.world().get::<Visibility>(moogle).unwrap(),
            Visibility::Hidden
        );

        hold(&mut app, false);
        app.update();
        assert!(
            app.world().get::<CutsceneHidden>(moogle).is_none(),
            "the release draws the shown actor"
        );
        assert!(!app
            .world()
            .resource::<CutsceneActorState>()
            .keeps_hidden(MOOGLE));
    }

    /// EVENT_HIDE_SELF routes here: the motion cues' `moved` closure excludes self, but a
    /// hide must not — event 503's A1 hides the player model for the whole opening.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn actor_hide_cue_resolves_the_local_player() {
        const SELF: u32 = 7;
        let mut app = actor_cue_app();
        let player = spawn_tracked_actor(&mut app, SELF);
        app.world_mut()
            .resource_mut::<crate::entity_table::EntityTable>()
            .set_self_id(Some(SELF));

        push_hide(&mut app, kuluu_snapshot::CutsceneActor::LocalPlayer, true);
        app.update();
        assert!(app.world().get::<CutsceneHidden>(player).is_some());
        assert_eq!(
            *app.world().get::<Visibility>(player).unwrap(),
            Visibility::Hidden
        );
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn local_mode_cue_preserves_self_visibility() {
        const SELF: u32 = 7;
        let mut app = actor_cue_app();
        let player = spawn_tracked_actor(&mut app, SELF);
        app.world_mut()
            .resource_mut::<crate::entity_table::EntityTable>()
            .set_self_id(Some(SELF));

        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: CutsceneCue::LocalMode { mode: 0x2013 },
            });
        app.update();
        assert!(
            app.world().get::<CutsceneHidden>(player).is_none(),
            "the event mode word never hides the local player"
        );
        assert_eq!(
            *app.world().get::<Visibility>(player).unwrap(),
            Visibility::Inherited
        );
        let state = app.world().resource::<CutsceneActorState>();
        assert!(
            !state.hidden.contains(&SELF),
            "no visibility override was acquired"
        );
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn cutscene_ended_releases_cutscene_hidden_models() {
        use crate::test_support::NPC;
        let mut app = actor_cue_app();
        app.init_resource::<crate::snapshot::SceneState>()
            .add_systems(Update, release_cutscene_actors);
        let npc = spawn_tracked_actor(&mut app, NPC);

        push_hide(
            &mut app,
            kuluu_snapshot::CutsceneActor::Entity { server_id: NPC },
            true,
        );
        app.update();
        assert!(app.world().get::<CutsceneHidden>(npc).is_some());

        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        assert!(
            app.world().get::<CutsceneHidden>(npc).is_none(),
            "ended must release the marker so the model reappears on its server visibility"
        );
        let state = app.world().resource::<CutsceneActorState>();
        assert!(state.is_empty());
    }

    /// 0x6C inserts the fade component on the target on the 128 scale, and
    /// CutsceneEnded drops the fade and the opacity it set.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn transpar_cue_inserts_the_fade_and_end_drops_it() {
        use crate::test_support::NPC;
        let mut app = actor_cue_app();
        app.init_resource::<crate::snapshot::SceneState>()
            .add_systems(Update, release_cutscene_actors);
        let npc = spawn_tracked_actor(&mut app, NPC);

        push_transpar(
            &mut app,
            kuluu_snapshot::CutsceneActor::Entity { server_id: NPC },
            48,
            60,
        );
        app.update();
        let fade = app
            .world()
            .get::<crate::ffxi_actor_render::CutsceneTranspar>(npc)
            .expect("the cue must insert the fade");
        assert!(
            (fade.end - 0.375).abs() < 1e-6,
            "48 is the Ancestry Moogle's translucent value on the 128 scale"
        );
        assert!(
            (fade.total_secs - 1.0).abs() < 1e-6,
            "60 frames is one second"
        );
        let state = app.world().resource::<CutsceneActorState>();
        assert!(
            state.faded.contains(&NPC),
            "the fade must be recorded so release finds it"
        );

        app.world_mut()
            .entity_mut(npc)
            .insert(crate::ffxi_actor_render::CutsceneOpacity(0.5));
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        assert!(
            app.world()
                .get::<crate::ffxi_actor_render::CutsceneTranspar>(npc)
                .is_none(),
            "ended must drop the fade"
        );
        assert!(
            app.world()
                .get::<crate::ffxi_actor_render::CutsceneOpacity>(npc)
                .is_none(),
            "ended must drop the event opacity"
        );
        assert!(app.world().resource::<CutsceneActorState>().is_empty());
    }

    /// An app with the real cutscene dispatch, load and camera pipeline, a local player at
    /// `player_pos` with identity yaw, and an operator camera at (0, 0, 4).
    #[cfg(not(target_arch = "wasm32"))]
    fn camera_route_app(root: Arc<ffxi_dat::DatRoot>, self_id: u32, player_pos: Vec3) -> App {
        let mut app = App::new();
        app.add_message::<CutsceneMotionDone>();
        app.init_resource::<Time>()
            .init_resource::<crate::snapshot::EventLog>()
            .init_resource::<crate::snapshot::SceneState>()
            .init_resource::<crate::cutscene::CutsceneMode>()
            .init_resource::<crate::cutscene::FadePrograms>()
            .init_resource::<crate::cutscene::ScreenFade>()
            .init_resource::<crate::cutscene::ScreenAdd>()
            .init_resource::<crate::cutscene::ScreenAddPrograms>()
            .init_resource::<crate::cutscene::EventNameOverrides>()
            .init_resource::<crate::entity_table::EntityTable>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<ActionDatCache>()
            .init_resource::<CutsceneCameraTasks>()
            .init_resource::<crate::view_camera::CameraMode>()
            .init_resource::<crate::graphics_settings::GraphicsSettings>()
            .insert_resource(ActionDatRoot(Some(root)));

        let player = app
            .world_mut()
            .spawn((
                Transform::from_translation(player_pos),
                crate::components::WorldEntity {
                    id: self_id,
                    act_index: 72,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                crate::components::IsSelf,
            ))
            .id();
        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 0.0, 4.0)).looking_at(Vec3::ZERO, Vec3::Y),
            Camera::default(),
            Projection::Perspective(PerspectiveProjection::default()),
            crate::view_camera::OperatorCamera,
        ));
        app.world_mut()
            .resource_mut::<crate::entity_table::EntityTable>()
            .set_self_id(Some(self_id));
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(self_id, player);
        // The local-player attach reads the snapshot's self_pos, not the
        // rendered Transform: seed it so ffxi_to_bevy(self_pos.pos) is the
        // player's position at identity heading (ffxi_to_bevy is (x, -z, -y)).
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .self_pos = kuluu_snapshot::Position {
            pos: kuluu_snapshot::Vec3 {
                x: player_pos.x,
                y: -player_pos.z,
                z: -player_pos.y,
            },
            heading: 0,
            speed: 0,
            speed_base: 0,
        };

        app.add_systems(
            Update,
            (
                adopt_action_dat_root.run_if(resource_exists_and_changed::<ActionDatRoot>),
                crate::cutscene::drain_cutscene_events,
                (dispatch_cutscene_motion, poll_action_dat_tasks).chain(),
                crate::cutscene_camera::advance_cutscene_camera_task,
            )
                .chain(),
        );
        app
    }

    /// Southern San d'Oria [S] event 175's menu shot: routine e094 of DAT 57184 plays
    /// attach mode 6 routes (AttachmentInfo 0xC36). Their origin is the partner's neck and
    /// they face the actor's neck, so the camera stays by the two actors. World-space
    /// playback put the eye near the zone origin. Self-skips without a real install.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_mode_six_route_frames_the_partner_facing_the_actor() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        const EVENT_175_SCENE_DAT: u32 = 57184;
        if root.resolve(EVENT_175_SCENE_DAT).is_err() {
            return;
        }
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let player_pos = Vec3::new(60.0, 0.0, 40.0);
        let mut app = camera_route_app(Arc::new(root), 1, player_pos);
        const ACTOR_ID: u32 = 17_105_580;
        let actor_pos = player_pos + Vec3::new(1.5, 0.0, 0.0);
        let actor = app
            .world_mut()
            .spawn((
                Transform::from_translation(actor_pos),
                crate::components::WorldEntity {
                    id: ACTOR_ID,
                    act_index: 684,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
            ))
            .id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(ACTOR_ID, actor);
        let step = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / ROUTINE_FPS));
            app.update();
        };
        let push = |app: &mut App, cue| {
            app.world_mut()
                .resource_mut::<crate::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene { cue });
        };
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 175 });
        push(
            &mut app,
            kuluu_snapshot::CutsceneCue::CameraLock { lock: true },
        );
        push(
            &mut app,
            kuluu_snapshot::CutsceneCue::Scheduler {
                dat_id: EVENT_175_SCENE_DAT,
                actor: kuluu_snapshot::CutsceneActor::Entity {
                    server_id: ACTOR_ID,
                },
                partner: kuluu_snapshot::CutsceneActor::LocalPlayer,
                tag: *b"e094",
                duration: 0,
            },
        );
        for _ in 0..120 {
            step(&mut app);
            if app.world().resource::<CutsceneCameraTasks>().is_active() {
                break;
            }
        }
        assert!(app.world().resource::<CutsceneCameraTasks>().is_active());
        for _ in 0..30 {
            step(&mut app);
        }
        let eye = app
            .world_mut()
            .query_filtered::<&Transform, With<crate::view_camera::OperatorCamera>>()
            .single(app.world())
            .expect("one operator camera")
            .translation;
        assert!(
            (eye - player_pos).length() < 6.0,
            "the mode 6 route put the camera at {eye:?}, away from the player at {player_pos:?}"
        );
    }

    /// A route that starts at the camera's current state starts at the held cutscene
    /// frame, whatever the chase camera wrote to the operator transform in between.
    /// Self-skips without a real install.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_route_from_the_current_state_starts_at_the_held_cutscene_frame() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        // Bastok Mines event 1: routine s001 of this file carries START_AT_CURRENT_POS.
        const NARRATION_DAT: u32 = 30838;
        if root.resolve(NARRATION_DAT).is_err() {
            return;
        }
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = camera_route_app(Arc::new(root), 1, Vec3::new(10.0, 0.0, -5.0));
        let held_eye = Vec3::new(0.0, 0.0, 4.0);
        let chase_eye = Vec3::new(300.0, 0.0, 300.0);
        let write_chase =
            move |mut q: Query<&mut Transform, With<crate::view_camera::OperatorCamera>>| {
                for mut t in &mut q {
                    t.translation = chase_eye;
                }
            };
        let step = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / ROUTINE_FPS));
            app.update();
        };
        let push = |app: &mut App, event| {
            app.world_mut()
                .resource_mut::<crate::snapshot::EventLog>()
                .push(event);
        };
        push(
            &mut app,
            kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 1 },
        );
        push(
            &mut app,
            kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::CameraLock { lock: true },
            },
        );
        step(&mut app);
        assert!(app
            .world()
            .resource::<CutsceneCameraTasks>()
            .held()
            .is_some());

        app.add_systems(Update, write_chase.before(dispatch_cutscene_motion));
        push(
            &mut app,
            kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::Scheduler {
                    dat_id: NARRATION_DAT,
                    actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                    partner: kuluu_snapshot::CutsceneActor::LocalPlayer,
                    tag: *b"s001",
                    duration: 0,
                },
            },
        );
        for _ in 0..120 {
            step(&mut app);
            if app.world().resource::<CutsceneCameraTasks>().is_active() {
                break;
            }
        }
        assert!(app.world().resource::<CutsceneCameraTasks>().is_active());
        let eye = app
            .world()
            .resource::<CutsceneCameraTasks>()
            .held()
            .expect("the running route applied a frame")
            .eye;
        assert!(
            (eye - held_eye).length() < 1.0,
            "the route started at {eye:?}, not at the held frame {held_eye:?}"
        );
    }

    /// The 0x45 camera route drives the operator camera to where the DAT
    /// authored it: the captured chocobo-rental CS cues (camera lock, then the
    /// 30906 c05i/c01i/c00i routines on the local player) are fed through the
    /// real dispatch -> load -> advance pipeline, and the camera must land on
    /// each route's authored eye/target/focal, not hold its chase position.
    /// Self-skips without a real install (ROM/62/112.DAT).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_cutscene_camera_route_drives_the_camera_to_the_authored_points() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let root = Arc::new(root);

        // The file the 0x45 cue names, through the same resolution the runtime uses.
        let loc = root
            .resolve(30906)
            .expect("30906 resolves through the vtables");
        let bytes = std::fs::read(loc.path_under(&root)).expect("the camera route DAT reads");
        let (schedulers, _assets, _report, cameras) = parse_action_bytes_reporting(&bytes);
        let lookup = RoutineLookup::new().with_dat(&schedulers);

        const SELF_ID: u32 = 1;
        let player_pos = Vec3::new(10.0, 0.0, -5.0);

        // The route's authored eye/target (bevy space) for a player at `player`
        // with identity yaw: the point's model-frame coords out through the same
        // attach the runtime builds (EID_BODY_CENTER at the fallback height).
        let authored = |routine: &[u8; 4], player: Vec3| -> (Vec3, Vec3, f32) {
            let name = String::from_utf8_lossy(routine);
            let active = ActiveScheduler::from_routine(&lookup, routine)
                .unwrap_or_else(|| panic!("routine {name} missing from the file"));
            let cam_id = active
                .stages
                .iter()
                .find(|t| t.stage.kind == StageKind::CameraRoute)
                .map(|t| t.stage.id)
                .unwrap_or_else(|| panic!("routine {name} carries no CameraRoute stage"));
            let cam = cameras
                .get(&cam_id)
                .unwrap_or_else(|| panic!("routine {name} names no camera chunk"));
            let pt = &cam.points[0];
            let model_point = crate::cutscene_camera::eid_model_point(21, None, None)
                .expect("the body-center locator resolves without a model");
            let to_bevy = |p: [f32; 3]| {
                crate::coords::mzb_to_bevy(kuluu_snapshot::Vec3 {
                    x: p[0],
                    y: p[1],
                    z: p[2],
                })
            };
            let offset = to_bevy([model_point.x, model_point.y, model_point.z]);
            (
                player + offset + to_bevy(pt.position),
                player + offset + to_bevy(pt.target),
                pt.focal_length,
            )
        };

        let mut app = camera_route_app(root.clone(), SELF_ID, player_pos);

        let step =
            |app: &mut App, frames: u32| {
                app.world_mut().resource_mut::<Time>().advance_by(
                    std::time::Duration::from_secs_f32(frames as f32 / ROUTINE_FPS),
                );
                app.update();
            };
        let scheduler_cue = |tag: [u8; 4]| kuluu_snapshot::ViewerEvent::Cutscene {
            cue: kuluu_snapshot::CutsceneCue::Scheduler {
                dat_id: 30906,
                actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                partner: kuluu_snapshot::CutsceneActor::LocalPlayer,
                tag,
                duration: 0,
            },
        };
        let camera = |app: &mut App| {
            let mut q = app
                .world_mut()
                .query_filtered::<&Transform, With<crate::view_camera::OperatorCamera>>();
            q.single(app.world())
                .expect("one operator camera")
                .translation
        };
        let focal = |app: &mut App| {
            let mut q = app
                .world_mut()
                .query_filtered::<&Projection, With<crate::view_camera::OperatorCamera>>();
            let proj = q.single(app.world()).expect("one operator camera");
            match proj {
                Projection::Perspective(p) => p.fov,
                _ => panic!("the operator camera is a perspective projection"),
            }
        };

        // Enter CS mode with the captured cues, then feed each camera routine.
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 10002 });
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::CameraLock { lock: true },
            });
        step(&mut app, 1);
        assert!(
            app.world()
                .resource::<crate::cutscene::CutsceneMode>()
                .camera_locked,
            "the camera lock must hold the scene"
        );

        for routine in [b"c05i", b"c01i", b"c00i"] {
            let name = String::from_utf8_lossy(routine);
            app.world_mut()
                .resource_mut::<crate::snapshot::EventLog>()
                .push(scheduler_cue(*routine));
            // The load is async; the route starts once the parse lands.
            for _ in 0..120 {
                step(&mut app, 1);
                if app.world().resource::<CutsceneCameraTasks>().is_active() {
                    break;
                }
            }
            assert!(
                app.world().resource::<CutsceneCameraTasks>().is_active(),
                "routine {name} never started its camera route"
            );
            // The route is a single authored point: it holds it for its whole
            // duration, so sample after the full 60 frames have run out.
            step(&mut app, 60);
            let (eye, _target, focal_length) = authored(routine, player_pos);
            let got = camera(&mut app);
            assert!(
                (got - eye).length() < 1e-3,
                "routine {name}: camera at {got:?}, authored eye {eye:?}"
            );
            let want_fov = 2.0
                * (crate::graphics_settings::RETAIL_PROJECTION_HALF_HEIGHT / focal_length).atan();
            assert!(
                (focal(&mut app) - want_fov).abs() < 1e-4,
                "routine {name}: fov {} rad, authored focal {focal_length}",
                focal(&mut app)
            );
        }
    }

    /// The Ancestry Moogle face row runs routine shm3 of DAT 71168 on the
    /// player. Its route attaches to the player, and the event has placed the
    /// player at the scene origin, far from the server pose. The camera must
    /// close in on the placed player at the reference Hume male Large head
    /// framing. Self-skips without a real install (ROM/352/59.DAT).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_attached_route_frames_the_player_where_the_event_placed_it() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        // Routine shm3 exists on retail; the HorizonXI ROM/352/59.DAT is a 48-byte stub.
        if !ffxi_dat::archive::is_retail_test_install(&root) {
            return;
        }
        const ANCESTRY_ROUTES_DAT: u32 = 71168;
        if root.resolve(ANCESTRY_ROUTES_DAT).is_err() {
            return;
        }
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = camera_route_app(Arc::new(root), 1, Vec3::new(52.0, 8.5, 223.5));
        app.init_resource::<crate::cutscene_self_placement::CutsceneSelfPlacement>()
            .add_systems(
                Update,
                crate::cutscene_self_placement::hold_cutscene_self_placement
                    .before(dispatch_cutscene_motion),
            );
        let step = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / ROUTINE_FPS));
            app.update();
        };
        let push = |app: &mut App, cue| {
            app.world_mut()
                .resource_mut::<crate::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene { cue });
        };
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 479 });
        push(
            &mut app,
            kuluu_snapshot::CutsceneCue::CameraLock { lock: true },
        );
        push(
            &mut app,
            kuluu_snapshot::CutsceneCue::ActorPlace {
                actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                x: 0,
                y: 0,
                z: 0,
                heading: 0,
            },
        );
        step(&mut app);
        push(
            &mut app,
            kuluu_snapshot::CutsceneCue::Scheduler {
                dat_id: ANCESTRY_ROUTES_DAT,
                actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                partner: kuluu_snapshot::CutsceneActor::LocalPlayer,
                tag: *b"shm3",
                duration: 0,
            },
        );
        for _ in 0..120 {
            step(&mut app);
            if app.world().resource::<CutsceneCameraTasks>().is_active() {
                break;
            }
        }
        assert!(app.world().resource::<CutsceneCameraTasks>().is_active());
        // The route waits 30 frames and then eases over 30; sample after both.
        for _ in 0..90 {
            step(&mut app);
        }
        let eye = app
            .world_mut()
            .query_filtered::<&Transform, With<crate::view_camera::OperatorCamera>>()
            .single(app.world())
            .expect("one operator camera")
            .translation;
        // Reference motion log eye (0.8392, -1.6040, -0.0680), Y down, in Bevy axes.
        let want = Vec3::new(0.8392, 1.6040, 0.0680);
        assert!(
            (eye - want).length() < 0.01,
            "the head route put the camera at {eye:?}, not at {want:?}"
        );
    }

    /// The airborne byte is the second gate in front of retail's facing integrator (`FFXiMain.dll
    /// retail-2026-09` RVA 0xC66A1): while it is set, a queued turn takes no step at all.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn an_airborne_actor_takes_no_step_of_its_queued_turn() {
        const SELF: u32 = 7;
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<crate::snapshot::SceneState>();
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .self_char_id = Some(SELF);

        let mut turn = PendingTurn::default();
        turn.arm(
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, 4.0),
            0.0,
            &PlanTurn {
                step_degrees: 45.0,
                duration_frames: 100.0,
            },
        );
        let entity = app
            .world_mut()
            .spawn((
                crate::components::WorldEntity {
                    id: SELF,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                turn,
                ActorAirborne,
            ))
            .id();
        app.init_resource::<SelfAuthoredHeading>();
        let armed = app
            .world()
            .entity(entity)
            .get::<PendingTurn>()
            .expect("queued turn")
            .remaining_rad();
        assert!(armed > 0.0, "the measured turn has an angle owed");
        app.add_systems(Update, step_pending_turns);

        let run =
            |app: &mut App| {
                app.world_mut().resource_mut::<Time>().advance_by(
                    std::time::Duration::from_secs_f32(6.0 / crate::scheduler_runtime::RETAIL_FPS),
                );
                app.update();
            };

        run(&mut app);
        assert_eq!(
            app.world()
                .entity(entity)
                .get::<PendingTurn>()
                .expect("still queued")
                .remaining_rad(),
            armed,
            "an airborne actor must not have its heading stepped"
        );

        app.world_mut().entity_mut(entity).remove::<ActorAirborne>();
        run(&mut app);
        // A fully travelled queue is removed by the same system that steps it, so a gone component and
        // a reduced angle both mean a step happened.
        let still_owed_the_full_turn = app
            .world()
            .entity(entity)
            .get::<PendingTurn>()
            .is_some_and(|turn| turn.remaining_rad() >= armed);
        assert!(
            !still_owed_the_full_turn,
            "the same turn steps as soon as the actor is on the ground"
        );
    }

    /// The consumers that act on a routine's authored facing have to be live in the app production
    /// builds, not only when a test asks for them: scheduled nowhere, a turn an author wrote stepped
    /// internal bookkeeping and never reached an actor. This runs all of them through
    /// `SchedulerRuntimePlugin` alone — this test registers no system and writes no stage event; every
    /// stage fires from routines the plugin's own scheduler advances.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_plugin_itself_runs_every_authored_facing_consumer() {
        const SELF: u32 = 11;
        const REMOTE: u32 = 12;
        /// The heading an `ActorRotation` stage authors, and the frames each authored stage stays open.
        const AUTHORED_HEADING_DEGREES: f32 = 90.0;
        const STAGE_FRAMES: u16 = 120;
        /// A turn slow enough that its queue is still owed angle when the rotation drive joins it, so a
        /// frame holds both integrators and their order shows in what ends up published.
        const TURN_STEP_DEGREES: f32 = 4.0;
        /// The frame the `ActorRotation` stage fires on — after a few turn steps have already landed.
        const ROTATION_FRAME: u32 = 10;
        /// The variant the animation-mode stage switches to. With the remote on +Z and the player at
        /// its default facing, each consumer has a real angle owed to it.
        const ANIM_MODE_VARIANT: u8 = 3;
        const START_HEADING_BYTE: u8 = 0;

        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.set_error_handler(bevy::ecs::error::ignore);
        app.init_resource::<Time>()
            .init_resource::<crate::snapshot::SceneState>()
            .add_plugins(SchedulerRuntimePlugin);

        {
            let mut scene = app
                .world_mut()
                .resource_mut::<crate::snapshot::SceneState>();
            scene.snapshot.self_char_id = Some(SELF);
            scene.snapshot.self_pos.heading = START_HEADING_BYTE;
        }
        let remote_pos = Vec3::new(0.0, 0.0, 4.0);
        let mut prediction = crate::combat_stance::EntityPrediction::default();
        // A sample for the remote exists the way a wire update would have made it: its orientation hold
        // and any drive's angle are written into that record.
        prediction.observe(REMOTE, remote_pos, 8, 0, 0);
        app.insert_resource(prediction);
        app.init_resource::<crate::scene::TrackedEntities>();

        let mut anim_mode = stage(
            0,
            StageKind::AnimationMode,
            ffxi_dat::scheduler::ADJUST_ANIM_MODE_BATTLE_OPCODE,
            ffxi_dat::scheduler::NO_STAGE_ID,
        );
        anim_mode.stage.animation_mode = Some(ffxi_dat::scheduler::AnimationMode {
            slot: ffxi_dat::scheduler::AnimModeSlot::Battle,
            variant: ANIM_MODE_VARIANT as u32,
        });
        let mut turn_toward = stage(
            0,
            StageKind::TurnToward,
            ffxi_dat::scheduler::TURN_TOWARD_OPCODE,
            ffxi_dat::scheduler::NO_STAGE_ID,
        );
        turn_toward.stage.duration_frames = STAGE_FRAMES as i16;
        turn_toward.stage.turn_toward_step_degrees = Some(TURN_STEP_DEGREES);
        let mut hold_rotation = stage(
            0,
            StageKind::HoldRotation,
            ffxi_dat::scheduler::FACING_LOCK_OPCODE,
            ffxi_dat::scheduler::NO_STAGE_ID,
        );
        hold_rotation.stage.duration_frames = STAGE_FRAMES as i16;
        let mut authored_rotation = stage(
            ROTATION_FRAME,
            StageKind::ActorRotation,
            ffxi_dat::scheduler::ACTOR_ROTATION_OPCODE,
            ffxi_dat::scheduler::NO_STAGE_ID,
        );
        authored_rotation.stage.duration_frames = STAGE_FRAMES as i16;
        let rotation = ffxi_dat::scheduler::ActorRotation {
            angles_degrees: [0.0, AUTHORED_HEADING_DEGREES, 0.0],
            mode: 0,
        };
        authored_rotation.stage.actor_rotation = Some(rotation);

        let self_actor = app
            .world_mut()
            .spawn((
                crate::components::WorldEntity {
                    id: SELF,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                Transform::default(),
                ActiveSchedulers::one(ActiveScheduler::from_scheduler(
                    &ffxi_dat::scheduler::Scheduler {
                        name: *b"tsts",
                        stages: vec![anim_mode, turn_toward, authored_rotation],
                    },
                )),
            ))
            .id();
        let remote_actor = app
            .world_mut()
            .spawn((
                crate::components::WorldEntity {
                    id: REMOTE,
                    act_index: 1,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
                Transform::from_translation(remote_pos),
                // Its own routine faces back at the player, so the queue exists and the hold below is
                // what keeps it from stepping.
                ActionTarget(Some(self_actor)),
                ActiveSchedulers::one(ActiveScheduler::from_scheduler(
                    &ffxi_dat::scheduler::Scheduler {
                        name: *b"tstr",
                        stages: vec![hold_rotation, turn_toward],
                    },
                )),
                crate::ffxi_actor_render::render_actor_stub(REMOTE),
            ))
            .id();
        let self_visual = app
            .world_mut()
            .spawn((
                bevy::prelude::ChildOf(self_actor),
                crate::ffxi_actor_render::render_actor_stub(SELF),
            ))
            .id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(REMOTE, remote_actor);
        app.world_mut()
            .get_mut::<ActiveSchedulers>(self_actor)
            .unwrap()
            .routines[0]
            .target = Some(remote_actor);
        app.world_mut()
            .get_mut::<ActiveSchedulers>(remote_actor)
            .unwrap()
            .routines[0]
            .target = Some(self_actor);
        // The routine's wire target is the remote: that is what a `TurnToward` stage faces.
        app.world_mut()
            .entity_mut(self_actor)
            .insert(ActionTarget(Some(remote_actor)));

        let run =
            |app: &mut App| {
                app.world_mut().resource_mut::<Time>().advance_by(
                    std::time::Duration::from_secs_f32(1.0 / crate::scheduler_runtime::ROUTINE_FPS),
                );
                app.update();
            };

        for _ in 0..4 {
            run(&mut app);
        }

        let want_modes = {
            let mut modes = crate::ffxi_actor_render::ActorAnimModes::default();
            modes.set(ffxi_dat::scheduler::AnimModeSlot::Battle, ANIM_MODE_VARIANT);
            modes
        };
        assert_eq!(
            app.world()
                .entity(self_visual)
                .get::<crate::ffxi_actor_render::FfxiRenderActor>()
                .expect("the actor's visual")
                .anim_modes(),
            want_modes,
            "an animation-mode stage must reach the render actor through the plugin's own schedule"
        );

        let self_turn = app
            .world()
            .entity(self_actor)
            .get::<PendingTurn>()
            .expect("the fired turn-toward stage queues a turn");
        assert!(self_turn.remaining_rad() > 0.0, "still owed angle to turn");
        let remote_turn_armed = app
            .world()
            .entity(remote_actor)
            .get::<PendingTurn>()
            .expect("the remote's own fired stage queues a turn too")
            .remaining_rad();
        assert!(remote_turn_armed > 0.0, "the remote's queue has an angle");

        let published_by_turn = app.world().resource::<SelfAuthoredHeading>().0.expect(
            "a stepped self turn hands its heading to the walker slot on the frame it steps",
        );
        assert!(
            app.world()
                .entity(self_actor)
                .get::<PendingTurn>()
                .is_some_and(|turn| turn.remaining_rad() > 0.0),
            "the queue is stepped, not re-armed: the angle it owes shrinks"
        );

        assert!(
            app.world().entity(remote_actor).contains::<PendingTurn>(),
            "a held actor keeps its queue"
        );
        assert_eq!(
            app.world()
                .entity(remote_actor)
                .get::<PendingTurn>()
                .expect("still queued")
                .remaining_rad(),
            remote_turn_armed,
            "the orientation hold a HoldRotation stage put on the record blocks its queue"
        );

        for _ in 4..(ROTATION_FRAME as usize + 3) {
            run(&mut app);
        }
        assert!(
            app.world()
                .entity(self_actor)
                .contains::<ActorRotationDrives>(),
            "the fired actor-rotation stage spawns its drive-task on the actor"
        );
        let authored_heading = crate::rotation_drives::authored_radians(&rotation)
            [crate::rotation_drives::HEADING_COMPONENT];
        assert!(
            app.world()
                .entity(self_actor)
                .get::<PendingTurn>()
                .is_some_and(|turn| turn.remaining_rad() > 0.0),
            "the queued turn is still owed angle where the drive publishes, so this frame has both"
        );
        assert_eq!(
            app.world().resource::<SelfAuthoredHeading>().0.expect(
                "a running rotation drive hands its angle to the walker slot every tick it lives",
            ),
            authored_heading,
            "the drive's angle outranks a queued turn stepping in the same frame"
        );

        assert!(
            (published_by_turn - authored_heading).abs() > 1e-6,
            "the two hand-offs are distinguishable, or this test proves nothing about their order"
        );

        app.world_mut()
            .entity_mut(remote_actor)
            .get_mut::<crate::ffxi_actor_render::FfxiRenderActor>()
            .expect("the remote's render actor")
            .begin_knockback(Vec2::X, 4, 12.0);
        run(&mut app);
        assert!(
            app.world().entity(remote_actor).contains::<ActorAirborne>(),
            "a knock-back run puts the actor in the air through the plugin's own gate"
        );

        let mut released = false;
        for _ in 0..120 {
            run(&mut app);
            if !app.world().entity(remote_actor).contains::<ActorAirborne>() {
                released = true;
                break;
            }
        }
        assert!(
            released,
            "the same gate drops the actor once the knock-back run ends"
        );
    }

    /// `0x1E ParticleDampen` names one generator, and the haze field that generator armed is
    /// force-expired together with its particles instead of running out its authored life on its own.
    #[test]
    fn a_dampen_stage_drains_the_generators_haze_field_too() {
        use crate::distortion_pass::{ActiveDistortion, EffectHandle, LiveField};

        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .init_resource::<crate::particle_sim::ParticleSimulator>()
            .init_resource::<ActiveDistortion>()
            .add_systems(Update, dispatch_particle_dampen_stages);

        let actor = app.world_mut().spawn(()).id();
        let other_actor = app.world_mut().spawn(()).id();
        {
            let mut live = app.world_mut().resource_mut::<ActiveDistortion>();
            for (owner, gen) in [(actor, *b"gr01"), (other_actor, *b"gr02")] {
                live.push(LiveField {
                    center: Vec3::ZERO,
                    half_extent: Vec2::ONE,
                    haze_offset: 0.02,
                    started_at: bevy::platform::time::Instant::now(),
                    duration_secs: 1.0,
                    envelope: None,
                    follow: None,
                    owned_by: Some(EffectHandle {
                        owner,
                        generator: gen,
                    }),
                });
            }
        }

        app.world_mut().write_message(SchedulerStageEvent {
            identity: RoutineStageIdentity::default(),
            actor,
            target: None,
            stage: stage(
                0,
                StageKind::ParticleDampen,
                ffxi_dat::scheduler::PARTICLE_DAMPEN_OPCODE,
                *b"gr01",
            ),
            scheduler: *b"damg",
        });
        app.update();

        let fields = &app.world().resource::<ActiveDistortion>().fields;
        assert_eq!(
            fields.len(),
            1,
            "the named generator's field is force-expired; another generator's survives"
        );
        assert_eq!(fields[0].owned_by.map(|h| h.owner), Some(other_actor));
    }
    fn model_branch_root(field: u32, at: u32, yes: [u8; 4], no: [u8; 4]) -> Scheduler {
        let mut stages = vec![cf_stage(at, CONTROL_FLOW_BLOCK_OPEN, None, None)];
        let mut case = switch_case(field, 0, EQUALITY_TERMINATOR, yes);
        for stage in &mut case {
            stage.frame = at;
        }
        stages.extend(case);
        stages.extend([
            cf_stage(at, CONTROL_FLOW_BLOCK_OPEN, None, None),
            stage(at, StageKind::SubRoutine, 3, no),
            cf_stage(at, CONTROL_FLOW_BLOCK_CLOSE, None, None),
            cf_stage(at, CONTROL_FLOW_BLOCK_CLOSE, None, None),
        ]);
        make_scheduler(*b"root", stages)
    }

    fn decide_model(routine: &mut ActiveScheduler, frame: u32, mode: u8) {
        let context = ModelRoutineContext {
            displayed_mode: mode,
            previous_mode: None,
            act_index: None,
        };
        routine.branches.decide_with(frame, |test| {
            context.field(test.field).map(|value| test.matches(value))
        });
    }

    fn admitted_ids(routine: &ActiveScheduler) -> Vec<[u8; 4]> {
        routine
            .stages
            .iter()
            .enumerate()
            .filter(|(index, _)| routine.branches.stage_admitted(*index) == Some(true))
            .map(|(_, stage)| stage.stage.id)
            .collect()
    }

    #[test]
    fn model_root_decides_at_its_frame_and_preserves_delayed_child_admission() {
        let root = model_branch_root(0x3a, 7, *b"yes0", *b"no00");
        let schedulers = [
            root,
            make_scheduler(
                *b"yes0",
                vec![
                    stage(0, StageKind::Motion, 5, *b"ded?"),
                    stage(104, StageKind::Motion, 5, *b"cor?"),
                ],
            ),
            make_scheduler(*b"no00", vec![stage(0, StageKind::Motion, 5, *b"old?")]),
        ];
        let lookup = RoutineLookup::new().with_dat(&schedulers);
        let mut routine = ActiveScheduler::from_routine(&lookup, b"root").unwrap();
        decide_model(&mut routine, 6, 0);
        assert!(admitted_ids(&routine).is_empty());
        decide_model(&mut routine, 7, 8);
        assert_eq!(admitted_ids(&routine), vec![*b"ded?", *b"cor?"]);
        assert_eq!(
            routine
                .stages
                .iter()
                .find(|s| s.stage.id == *b"cor?")
                .unwrap()
                .frame,
            107,
            "the 0x03 child's stage 104 lands at 7 + 104 - CALL_BIRTH_TICKS"
        );
        decide_model(&mut routine, 107, 1);
        assert_eq!(admitted_ids(&routine), vec![*b"ded?", *b"cor?"]);
        let mut replay = ActiveScheduler::from_routine(&lookup, b"root").unwrap();
        decide_model(&mut replay, 7, 1);
        assert_eq!(admitted_ids(&replay), vec![*b"old?"]);
        assert_eq!(replay.end_frame(), 7);
    }

    // Iron giant models 2138 and 2395 branch `dead` on the displayed mode. Mode 0 plays only
    // `1cr?`, so that 2-frame motion is the pose the corpse keeps. Mode 1 collapses with `ded?`
    // and keeps the `cor?` that follows it.
    #[test]
    fn the_iron_giant_dead_routine_ends_on_the_pose_its_corpse_keeps() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for model in [2138, 2395] {
            let loaded =
                crate::ffxi_actor_render::load_npc(&root, crate::look_resolver::npc_dat_id(model))
                    .expect("iron giant model");
            let routines = loaded.all_routines();
            let lookup = RoutineLookup::new().with_actor(&routines);
            for (mode, motions, held) in [
                (0, vec![*b"1cr?"], *b"1cr?"),
                (1, vec![*b"ded?", *b"cor?"], *b"cor?"),
            ] {
                let mut routine = ActiveScheduler::from_routine(&lookup, b"dead").unwrap();
                for frame in 0..=routine.end_frame() {
                    decide_model(&mut routine, frame, mode);
                }
                let motion_slots: Vec<_> = routine
                    .stages
                    .iter()
                    .enumerate()
                    .filter(|(index, t)| {
                        t.stage.kind == StageKind::Motion
                            && routine.branches.stage_admitted(*index) == Some(true)
                    })
                    .map(|(index, t)| (index, t.stage.id))
                    .collect();
                let ids: Vec<_> = motion_slots.iter().map(|(_, id)| *id).collect();
                assert_eq!(ids, motions, "model {model} mode {mode}");
                let schedulers = ActiveSchedulers::one(routine);
                let instance = schedulers.routines[0].instance;
                for (slot, id) in motion_slots {
                    assert_eq!(
                        schedulers.plays_final_motion(instance, slot),
                        id == held,
                        "model {model} mode {mode} slot {slot}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_plain_call_into_a_caster_field_switch_is_decided_by_the_caster() {
        // `nerm` calls `nrm0` with a plain sub-routine call; `nrm0` plays `nm00` while the ready
        // sparks are not suppressed.
        let mut sparks =
            model_branch_root(MODEL_FIELD_READY_SPARKS_SUPPRESSED, 0, *b"nm00", *b"nm10");
        sparks.name = *b"nrm0";
        let schedulers = [
            make_scheduler(*b"nerm", vec![stage(0, StageKind::SubRoutine, 3, *b"nrm0")]),
            sparks,
            make_scheduler(*b"nm00", vec![stage(0, StageKind::Motion, 5, *b"gnm1")]),
            make_scheduler(*b"nm10", vec![stage(0, StageKind::Motion, 5, *b"none")]),
        ];
        let lookup = RoutineLookup::new().with_dat(&schedulers);
        let decide = |act_index| {
            let mut routine = ActiveScheduler::from_routine(&lookup, b"nerm").unwrap();
            let context = ModelRoutineContext {
                act_index: Some(act_index),
                ..ModelRoutineContext::default()
            };
            routine.branches.decide_with(0, |test| {
                context.field(test.field).map(|value| test.matches(value))
            });
            admitted_ids(&routine)
        };
        assert_eq!(decide(0x055), vec![*b"gnm1"], "a zone monster");
        assert_eq!(decide(0x700), vec![*b"none"], "a pet");
    }

    #[test]
    fn model_root_unknown_or_unsupported_conditions_reject_both_arms() {
        for (field, operator) in [(0xffff, EQUALITY_TERMINATOR), (0x3a, 0xdead)] {
            let mut root = model_branch_root(field, 0, *b"yes0", *b"no00");
            root.stages
                .iter_mut()
                .find(|s| {
                    s.stage
                        .control_flow
                        .is_some_and(|arg| arg.op == EQUALITY_TERMINATOR)
                })
                .unwrap()
                .stage
                .control_flow
                .as_mut()
                .unwrap()
                .op = operator;
            let mut routine = ActiveScheduler::from_scheduler(&root);
            decide_model(&mut routine, 0, 0);
            assert!(admitted_ids(&routine).is_empty());
            assert!(!routine.branches.pending());
        }
    }

    #[test]
    fn model_root_intervals_and_merged_roots_share_branch_admission() {
        let root = model_branch_root(0x3a, 0, *b"yes0", *b"no00");
        let mut lock = stage(0, StageKind::AnimationLock, 0x2d, *b"lock");
        lock.stage.duration_frames = 20;
        let mut movement = lock;
        movement.stage.kind = StageKind::MovementLock;
        let schedulers = [
            root,
            make_scheduler(*b"yes0", vec![lock, movement]),
            make_scheduler(*b"no00", vec![stage(0, StageKind::Motion, 5, *b"cor?")]),
        ];
        let lookup = RoutineLookup::new().with_dat(&schedulers);
        for mode in [0, 1] {
            let mut routine =
                ActiveScheduler::effects_only_merged(&lookup, &[*b"root", *b"root"]).unwrap();
            assert!(!routine.locks_at(0));
            decide_model(&mut routine, 0, mode);
            assert_eq!(routine.locks_at(0), mode == 0);
            assert_eq!(routine.movement_locks_at(19), mode == 0);
            assert!(!routine.locks_at(20));
            assert_eq!(admitted_ids(&routine).len(), if mode == 0 { 4 } else { 0 });
        }
    }
    #[test]
    fn model_root_dispatches_once_per_instance_and_cleans_up_rejected_future_stages() {
        let root = model_branch_root(0x3a, 7, *b"yes0", *b"no00");
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CapturedStages>()
            .add_systems(Update, (tick_active_schedulers, capture_stages).chain());
        let active = ActiveScheduler::from_scheduler(&root);
        let entity = app
            .world_mut()
            .spawn(ActiveSchedulers::many(vec![active.clone(), active]))
            .id();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(6.0 / ROUTINE_FPS));
        app.update();
        assert!(app.world().resource::<CapturedStages>().0.is_empty());
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(2.0 / ROUTINE_FPS));
        app.update();
        app.update();
        let events = &app.world().resource::<CapturedStages>().0;
        assert_eq!(events.len(), 2);
        assert!(events.iter().all(|event| event.stage.stage.id == *b"yes0"));
        assert_ne!(events[0].identity, events[1].identity);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(
                POST_FINISH_TTL_SECS + 1.0,
            ));
        app.update();
        assert!(!app.world().entity(entity).contains::<ActiveSchedulers>());
    }

    #[test]
    fn a_ready_start_stores_its_fourcc_and_the_finish_plays_its_stop() {
        let routine =
            |id: &[u8; 4]| ffxi_vocab::magic::magic_start_routine(u32::from_le_bytes(*id));

        let start = ready_routine_plan(None, routine(b"cate"));
        assert_eq!(start.routines, [None, Some(*b"cate")]);
        assert_eq!(start.store, Some(*b"cate"));

        let finish = ready_routine_plan(Some(*b"cate"), None);
        assert_eq!(finish.routines, [Some(*b"stte"), None]);
        assert_eq!(finish.store, None);
    }

    #[test]
    fn a_ready_interrupt_plays_its_own_routine_and_keeps_the_stored_fourcc() {
        let interrupt = ffxi_vocab::magic::magic_start_routine(u32::from_le_bytes(*b"spte"));
        let plan = ready_routine_plan(Some(*b"cate"), interrupt);
        assert_eq!(plan.routines, [Some(*b"spte"), None]);
        assert_eq!(plan.store, Some(*b"cate"));
    }

    #[test]
    fn a_new_ready_stops_the_one_still_stored_first() {
        let start = ffxi_vocab::magic::magic_start_routine(u32::from_le_bytes(*b"cabk"));
        let plan = ready_routine_plan(Some(*b"cate"), start);
        assert_eq!(plan.routines, [Some(*b"stte"), Some(*b"cabk")]);
        assert_eq!(plan.store, Some(*b"cabk"));
    }

    #[test]
    fn gated_random_block_skips_members_when_expansion_bit_is_clear() {
        let mut body = vec![0u8; ffxi_dat::scheduler::SCHEDULER_HEADER_LEN];
        // 0xAF opener gated on bit 3, delay 1; one member delay 1; closer delay 2; trailing stage.
        body.extend_from_slice(&[0xAF, 3, 0, 0]);
        body.extend_from_slice(&1i16.to_le_bytes());
        body.extend_from_slice(&0i16.to_le_bytes());
        body.extend_from_slice(&3u32.to_le_bytes());
        body.extend_from_slice(&[0x01, 2, 0, 0]);
        body.extend_from_slice(&1i16.to_le_bytes());
        body.extend_from_slice(&0i16.to_le_bytes());
        body.extend_from_slice(&[0x3E, 3, 0, 0]);
        body.extend_from_slice(&2i16.to_le_bytes());
        body.extend_from_slice(&0i16.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&[0x01, 2, 0, 0]);
        body.extend_from_slice(&0i16.to_le_bytes());
        body.extend_from_slice(&0i16.to_le_bytes());
        let sched = Scheduler::parse(*b"loop", &body).unwrap();
        let default = ExpansionEntitlement::default();
        assert!(default.permits(0) && default.permits(3) && !default.permits(12));

        let open = ExpansionEntitlement {
            account_mask: 0x0FFF,
            install_mask: 0x0FFF,
        };
        let selected: Vec<TimedStage> = selected_stages_with(&sched, open).copied().collect();
        assert!(
            selected.iter().any(|t| t.stage.random_group == Some(0)),
            "permitted gate runs a member"
        );
        assert_eq!(selected.last().unwrap().frame, 2);

        let closed = ExpansionEntitlement {
            account_mask: 0x0FFF,
            install_mask: 0x0FF7,
        };
        let selected: Vec<TimedStage> = selected_stages_with(&sched, closed).copied().collect();
        assert!(
            selected.iter().all(|t| t.stage.random_group.is_none()),
            "clear gate runs no member"
        );
        assert_eq!(
            selected.last().unwrap().frame,
            2,
            "closer delay still advances later stages"
        );
    }
}
