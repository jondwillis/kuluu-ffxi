use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashSet;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use crate::cutscene_camera::CutsceneCameraTasks;
#[cfg(not(target_arch = "wasm32"))]
use bevy::ecs::message::{MessageCursor, Messages};
use bevy::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use ffxi_actor::actor_state;
#[cfg(test)]
use ffxi_dat::kind::ChunkKind;
#[cfg(test)]
use ffxi_dat::scheduler::ModelVisibility;
use ffxi_dat::scheduler::StageKind;
#[cfg(not(target_arch = "wasm32"))]
use ffxi_dat::scheduler::{Scheduler, TimedStage};
#[cfg(test)]
use ffxi_dat::scheduler::{
    CF_COMPARE_VALUE_OP, CF_FIELD_SELECTOR_OP, CF_MASK_TEST_OP, CONTROL_FLOW_BLOCK_CLOSE,
    CONTROL_FLOW_BLOCK_OPEN, CONTROL_FLOW_BRANCH_FALSE, CONTROL_FLOW_BRANCH_TRUE,
    CONTROL_FLOW_CONDITION,
};
#[cfg(test)]
use ffxi_dat::sep::Sep;
#[cfg(not(target_arch = "wasm32"))]
use ffxi_event::vm::scene::{EVENT_ANIMATION_SPEED_SCALE, EVENT_COORD_UNITS, EVENT_HEADING_UNITS};
/// The hold the client releases when the event map window is off the screen.
pub use ffxi_event::MAP_CLOSE_HOLD_KEY;
/// The hold the client releases when the event's text roll has left the screen.
pub use ffxi_event::TEXT_ROLL_HOLD_KEY;
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_actors::knockback_shove::KnockbackShove;
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_actors::rotation_drives::{
    heading_of, ActorAirborne, ActorRotationDrive, PendingTurn, PlanTurn, SelfAuthoredHeading,
};
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_actors::scene::{BakedActor, StandingCameraLocator};
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_core::components::{IsSelf, MountedRider, WorldEntity};
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_core::nameplate_locator::{nameplate_anchor, NameplateLocator};
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_core::view_camera::OperatorCamera;
#[cfg(not(target_arch = "wasm32"))]
use kuluu_snapshot::{CutsceneCue, ExtSchedulerMotion};

#[cfg(not(target_arch = "wasm32"))]
pub mod additional_effect;
#[cfg(not(target_arch = "wasm32"))]
pub mod body_stage;
mod costume_entry;
#[cfg(not(target_arch = "wasm32"))]
mod counter_swing;
pub use costume_entry::CostumeEntryPlugin;
#[cfg(not(target_arch = "wasm32"))]
mod death;
pub use kuluu_render_actors::melee_swing::follow_up_swing;
mod geo_indi;
pub use geo_indi::GeoIndiAuraPlugin;
mod job_change;
pub use job_change::JobChangeEffectPlugin;
#[cfg(not(target_arch = "wasm32"))]
mod event_mount;
#[cfg(test)]
mod event_routine_tests;
#[cfg(not(target_arch = "wasm32"))]
mod event_turn;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod event_turn_tests;
#[cfg(not(target_arch = "wasm32"))]
mod finish_targets;
#[cfg(not(target_arch = "wasm32"))]
use finish_targets::FinishStart;
#[cfg(not(target_arch = "wasm32"))]
pub use finish_targets::FinishTargets;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod finish_targets_tests;
#[cfg(not(target_arch = "wasm32"))]
mod object_close;
#[cfg(not(target_arch = "wasm32"))]
mod routine_light;
#[cfg(not(target_arch = "wasm32"))]
mod scene_sound;
#[cfg(not(target_arch = "wasm32"))]
pub use object_close::close_opened_objects;
#[cfg(not(target_arch = "wasm32"))]
pub use routine_light::RoutineLightPlugin;
#[cfg(not(target_arch = "wasm32"))]
mod weapon_trace;
#[cfg(not(target_arch = "wasm32"))]
pub use weapon_trace::RoutineWeaponTracePlugin;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod cast_finish_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod caster_link_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod equipment_motion_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod routine_colour_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod swingless_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod unready_actor_tests;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::routine_colour::{RoutineActorColour, RoutineColourSystems};
#[cfg(not(target_arch = "wasm32"))]
mod consumers;
mod npc_turn;
#[cfg(not(target_arch = "wasm32"))]
pub use consumers::{
    claim_required_consumer, configure_routine_stage_order, RequiredConsumer, RoutineCameraPlugin,
    RoutineHitPlugin, RoutineMotionPlugin, RoutineParticlePlugin, RoutineSoundPlugin,
    RoutineStageSet, RoutineTintPlugin,
};
mod plugins;
pub use plugins::SchedulerPlugins;
#[cfg(not(target_arch = "wasm32"))]
mod ranged;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod ranged_tests;
pub mod routine_tree;
mod screen_add_stage;
pub use screen_add_stage::ScreenStagePlugin;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod screen_add_stage_tests;
pub use npc_turn::{turn_routine_for, NpcTurnRoutinePlugin};
mod fishing_cue;
pub use fishing_cue::FishingCuePlugin;
mod server_routine;
mod synthesis;
#[cfg(not(target_arch = "wasm32"))]
pub use server_routine::dispatch_server_actor_routines;
pub use server_routine::ServerActorRoutinePlugin;
pub use synthesis::SynthesisEffectPlugin;
mod work_routine;
mod zone_ambient;
pub use routine_tree::RoutineTree;
pub use work_routine::WorkRoutinePlugin;
#[cfg(not(target_arch = "wasm32"))]
pub use zone_ambient::ZoneAmbientRoutineHost;
pub use zone_ambient::ZoneAmbientRoutinePlugin;

#[cfg(not(target_arch = "wasm32"))]
use crate::particle_sim::position_proxy::{PositionProxies, RoutineScope};
#[cfg(not(target_arch = "wasm32"))]
use ffxi_dat::scheduler::ProxySide;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::cutscene_actor_state::release_cutscene_actors;
pub use kuluu_render_actors::cutscene_actor_state::CutsceneActorState;
pub use kuluu_render_actors::defeat_latch::{settle_dead_from_action, DeadFromAction};
pub use kuluu_render_actors::melee_swing::{
    melee_travel_for_event, moving_swing_routine, swing_routine, swing_routine_for, swing_sector,
    swing_travel_direction, MeleeTravel, Swing,
};
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::rotation_drives::ActorRotationDrives;
pub use kuluu_render_actors::routine_timeline::census::{
    record_routine_census, RoutineCensus, RoutineSpan,
};
use kuluu_render_actors::routine_timeline::control_flow::Branches;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::routine_timeline::enqueue_routine;
#[cfg(test)]
use kuluu_render_actors::routine_timeline::routine_tasks;
pub use kuluu_render_actors::routine_timeline::{
    advance_routine_clock, dispatch_routine_control_stages, flush_active_scheduler_inserts,
    queue_active_scheduler, routine_delta_secs, stage_dat_assets, tick_active_schedulers,
    tick_started_routines, ActionResultFields, ActionTarget, ActionTargetEntry, ActionTargets,
    ActiveScheduler, ActiveSchedulers, BaselineRoutineClockPlugin, CutsceneMotionDone,
    ExpansionEntitlement, MotionStages, PacedRoutineClock, RoutineClock, RoutineLookup,
    RoutineSource, RoutineStageIdentity, SchedulerStageEvent, StartingAction,
    CASTER_BLOCKING_LINK_OPCODE, DADA_IMPACT_MARKER, DEFAULT_FLINCH_LEVEL,
};
use kuluu_render_actors::routine_timeline::{next_random_pick, sync_expansion_entitlement};
#[cfg(test)]
use kuluu_render_actors::routine_timeline::{
    selected_stages_with, ModelRoutineContext, MODEL_FIELD_READY_SPARKS_SUPPRESSED,
    POST_FINISH_TTL_SECS,
};
pub use kuluu_render_core::components::CutsceneHidden;
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_core::components::EventActorFields;
pub use kuluu_render_core::components::EventModelHidden;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_core::dat_root::{
    install_root_from_env, main_dll_for_root, main_dll_from_env, reload_main_dll_for_root,
    ActionMainDll,
};
pub use kuluu_render_core::frame_clock::{RETAIL_FPS, ROUTINE_FPS, SKELETON_FRAME_DIVISOR};
pub use kuluu_render_core::lcg::{
    lcg_next, LCG_INCREMENT, LCG_MULTIPLIER, SPLITMIX64_GOLDEN_RATIO,
};
pub use kuluu_render_gfx::action_assets::{
    assets_holding, parse_action_bytes, parse_action_bytes_reporting, parse_action_tree,
    parse_action_tree_reporting, ActionAssets, ActionDatCameras, DroppedOpcodeDetail,
    EffectCoverageReport, GlobalEffectDir, DROPPED_ARGS_SAMPLE_BYTES, GLOBAL_EFFECT_DIR_FILE_ID,
    GLOBAL_EFFECT_DIR_SECONDARY_FILE_ID, LEVEL_UP_EFFECT_DAT_ID,
};
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::action_assets::{mmb_sprite_mesh, EffectFileLoad, MmbSpriteMesh};
use kuluu_snapshot::ActorFieldChange;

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
    resource_tree: Option<Arc<kuluu_render_gfx::mesh_link::DatResourceTree>>,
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
            load.resource_tree = Some(Arc::new(kuluu_render_gfx::mesh_link::DatResourceTree::new(
                bytes,
            )));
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

    /// The names of a zone model DAT's routines that loop. Empty for any other file.
    pub looping_routines: HashSet<[u8; 4]>,

    /// The file's own prop model, when it carries a skeleton: an effect prop such as the
    /// Geomancer Indi aura sizes its generators by it.
    pub prop_model: Option<geo_indi::PropModel>,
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
        /// The action's result fields for its primary target, read by condition switches.
        action_result: ActionResultFields,
        area: AreaRequest,
        blocks_swings: bool,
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
        /// The key the end report names when it is not `routine`
        /// ([`ActiveScheduler::cutscene_motion_key`]).
        motion_key: Option<[u8; 4]>,
        /// True for an s2c 0x03A cast that starts no action request
        /// ([`ActiveScheduler::marked_without_action_request`]).
        no_action_request: bool,
        /// Whether a linked actor was event-hidden when the event cue arrived; see
        /// [`ActiveScheduler::event_hidden_at_start`].
        event_hidden_at_start: Option<bool>,
        /// The waist file of an emote ([`emote_waist_file`]). Its clips join those of the
        /// pending file.
        waist_file: Option<u32>,
    },
    LateFileRoutine(LateFileRoutine),
    /// A routine whose schedulers live in container A (the pending vec's file id) and whose
    /// clips may also come from container B: a Tpc routine (the LOADEXTSCHEDULER cue,
    /// ffxi-event/src/cue.rs), or an s2c 0x03A type 6 or 9 cast. B's clips join A's assets
    /// before the routine queues so its Motion stages can resolve the waist clip - the merge
    /// happens up front because the entity's ActionAssets is first-writer-wins, so a second DAT
    /// could not attach separately (A's clips keep any name B also ships). `b` is None when
    /// the actor's CIB waist byte loads A only.
    TpcRoutine {
        actor_id: u32,
        target_id: u32,
        b: Option<u32>,
        routine: [u8; 4],
        duration: u16,
        /// The cue's wire actor; the miss paths report it done.
        cutscene_actor: Option<kuluu_snapshot::CutsceneActor>,
        /// False when the routine's flinch stages play no clip (an s2c 0x03A action request).
        flinch: bool,
    },
    /// A routine an event started and that had not loaded when the event ended. It runs
    /// without its camera stages, so no late route takes the camera back.
    AfterEvent(Box<PendingActionDispatch>),
}

#[cfg(not(target_arch = "wasm32"))]
impl PendingActionDispatch {
    fn started(&self) -> &Self {
        match self {
            Self::AfterEvent(inner) => inner,
            other => other,
        }
    }

    /// The second file whose clips the routine also needs.
    fn companion_file(&self) -> Option<u32> {
        match self.started() {
            Self::TpcRoutine { b, .. } => *b,
            Self::Routine { waist_file, .. } => *waist_file,
            _ => None,
        }
    }

    fn after_event(self) -> Self {
        match self {
            Self::Routine {
                cutscene_actor: Some(_),
                ..
            }
            | Self::TpcRoutine {
                cutscene_actor: Some(_),
                ..
            } => Self::AfterEvent(Box::new(self)),
            other => other,
        }
    }
}

/// A routine of an actor's own model file that began `frames` ago
/// ([`ActiveScheduler::started_at_frame`]).
#[cfg(not(target_arch = "wasm32"))]
struct LateFileRoutine {
    actor_id: u32,
    routine: [u8; 4],
    frames: u32,
}

#[cfg(not(target_arch = "wasm32"))]
impl LateFileRoutine {
    /// Queues the routine on its actor, if the actor is tracked and the file holds it.
    fn queue(
        self,
        parsed: &ParsedActionDat,
        tracked: &kuluu_render_actors::scene::TrackedEntities,
        q_children: &Query<&Children>,
        q_actors: &Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
        global: Option<&GlobalEffectDir>,
        q_scheds: &mut Query<&mut ActiveSchedulers>,
        pending_inserts: &mut HashMap<Entity, Vec<ActiveScheduler>>,
        commands: &mut Commands,
    ) {
        let Some(&actor) = tracked.by_id.get(&self.actor_id) else {
            return;
        };
        let Some(active) = flatten_file_routine(
            &parsed.schedulers,
            &self.routine,
            actor,
            q_children,
            q_actors,
            global,
        ) else {
            return;
        };
        queue_routine_on_actor(
            parsed,
            active.started_at_frame(self.frames, &parsed.assets),
            actor,
            Some(actor),
            q_scheds,
            pending_inserts,
            commands,
        );
    }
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

    /// Queues `routine` of `file_id` on the tracked actor `actor_id`, with the DAT's own
    /// duration. A model that carries its routines in its own file, such as a ferry, starts
    /// the particles and sounds of its sequence this way.
    pub fn start_file_routine(&mut self, file_id: u32, actor_id: u32, routine: [u8; 4]) {
        self.defer(
            file_id,
            PendingActionDispatch::Routine {
                actor_id,
                target_id: actor_id,
                routine,
                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                cutscene_actor: None,
                fit_motion: false,
                motion_key: None,
                no_action_request: false,
                event_hidden_at_start: None,
                waist_file: None,
            },
        );
    }

    /// [`Self::start_file_routine`] for a routine that began `frames` ago, such as the arrival
    /// of a ferry that was docked when the client entered the zone.
    pub fn start_file_routine_late(
        &mut self,
        file_id: u32,
        actor_id: u32,
        routine: [u8; 4],
        frames: u32,
    ) {
        self.defer(
            file_id,
            PendingActionDispatch::LateFileRoutine(LateFileRoutine {
                actor_id,
                routine,
                frames,
            }),
        );
    }

    fn defer(&mut self, file_id: u32, dispatch: PendingActionDispatch) {
        self.request(file_id);
        if let Some(companion) = dispatch.companion_file() {
            self.request(companion);
        }
        self.pending.push((file_id, dispatch));
    }

    /// Moves each effect file whose parse has finished into the cache.
    fn land_finished_tasks(&mut self) {
        use bevy::tasks::futures_lite::future;
        let mut landed = Vec::new();
        self.tasks.retain(
            |file_id, task| match future::block_on(future::poll_once(task)) {
                Some(parsed) => {
                    landed.push((*file_id, Arc::new(parsed)));
                    false
                }
                None => true,
            },
        );
        for (file_id, parsed) in landed {
            self.lru.insert(file_id, parsed);
        }
    }

    /// The running event ended, or its zone or session did: see
    /// [`PendingActionDispatch::AfterEvent`].
    fn end_event_cameras(&mut self) {
        self.pending = std::mem::take(&mut self.pending)
            .into_iter()
            .map(|(file_id, dispatch)| (file_id, dispatch.after_event()))
            .collect();
    }

    fn cancel_pending_item_actor(&mut self, id: u32) {
        self.pending.retain(|(_, dispatch)| {
            !matches!(dispatch, PendingActionDispatch::Action {
                actor_id, executor: CompletionExecutor::ItemTasks, ..
            } if *actor_id == id)
        });
    }
}

/// Bits of an [`ActionDatCache`] key that name the file; the bits above them hold the job of a
/// job emote parse ([`job_emote_key`]).
#[cfg(not(target_arch = "wasm32"))]
const FILE_ID_BITS: u32 = 24;

/// The cache key of one job's half of a job emote file. Both halves name some chunks alike (the
/// White Mage and Black Mage `kill` routines differ), and a parse finds chunks by name, so each
/// job parses without the other job's directory.
#[cfg(not(target_arch = "wasm32"))]
fn job_emote_key(file_id: u32, job: u16) -> u32 {
    file_id | u32::from(job) << FILE_ID_BITS
}

/// Removes every job directory but `job`'s from a job emote file's tree.
#[cfg(not(target_arch = "wasm32"))]
fn keep_job_directory(tree: &mut ffxi_dat::chunk::ChunkNode<'_>, job: u16) {
    let Some(abbrev) = ffxi_vocab::job_names::abbrev(job) else {
        return;
    };
    let own = format!("{}0", abbrev.to_ascii_lowercase());
    let others: Vec<[u8; 4]> = (1..=u16::from(u8::MAX))
        .filter_map(ffxi_vocab::job_names::abbrev)
        .filter_map(|other| {
            format!("{}0", other.to_ascii_lowercase())
                .into_bytes()
                .try_into()
                .ok()
        })
        .filter(|name: &[u8; 4]| name.as_slice() != own.as_bytes())
        .collect();
    fn prune(node: &mut ffxi_dat::chunk::ChunkNode<'_>, others: &[[u8; 4]]) {
        node.children
            .retain(|child| child.children.is_empty() || !others.contains(&child.chunk.name));
        for child in &mut node.children {
            prune(child, others);
        }
    }
    prune(tree, &others);
}

// An unresolvable/unreadable file caches as an empty parse, so a broken DAT path degrades to the
// pre-existing "no effect" behaviour instead of re-spawning a load per cast.
#[cfg(not(target_arch = "wasm32"))]
fn load_action_dat(root: Option<Arc<ffxi_dat::DatRoot>>, key: u32) -> ParsedActionDat {
    let file_id = key & ((1 << FILE_ID_BITS) - 1);
    let job = (key >> FILE_ID_BITS) as u16;
    let bytes = read_dat_bytes(root, file_id);
    let mut tree = ffxi_dat::chunk::walk_tree(&bytes);
    if job != 0 {
        keep_job_directory(&mut tree, job);
    }
    let (schedulers, mut assets, report, cameras) = parse_action_tree_reporting(&tree);
    ffxi_dat::motion_prepare::prepare_clips(file_id, &bytes, &mut assets.animations);
    let auto_starts = if ffxi_dat::zone_dat::is_zone_model_file(file_id)
        || ffxi_dat::zone_dat::is_moghouse_model_file(file_id)
    {
        zone_ambient::zone_auto_start_routines(&tree, &assets)
    } else {
        Vec::new()
    };
    if ffxi_dat::zone_dat::is_zone_model_file(file_id) {
        // A zone routine (s2c 0x038, the MAPSCHEDULOR cue) reads the zone's model DAT, which
        // the zone load already read.
        assets.apply_d3m_load_context(EffectFileLoad::ZoneLoad);
    } else {
        // An action requests its effect DAT on demand, after the zone load has finished.
        assets.apply_d3m_load_context(EffectFileLoad::OutsideZoneLoad);
    }
    let looping_routines = if ffxi_dat::zone_dat::is_zone_model_file(file_id) {
        RoutineTree::from_dir(&tree).looping_names()
    } else {
        HashSet::new()
    };
    report_effect_coverage(file_id, &report);
    ParsedActionDat {
        looping_routines,
        schedulers,
        assets: Arc::new(assets),
        cameras,
        auto_starts,
        prop_model: geo_indi::PropModel::of_tree(&tree),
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

/// Weapon skill animations from here on index the per-race high table.
const HIGH_TABLE_FIRST_ANIMATION: u16 = 0x100;

/// How a completion effect DAT's `main` runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionExecutor {
    /// Every link is inlined at its call frame.
    Flatten,
    /// Links run as tasks, so blocking links hold their callers.
    Tasks,
    /// [`Self::Tasks`] with the item motion contract.
    ItemTasks,
    /// [`Self::Flatten`] with each Motion stage fitting one loop of its clip into the stage
    /// duration.
    FittedFlatten,
    /// [`Self::Flatten`] whose authored busy stages, not the whole routine, hold its actors.
    StageHeldFlatten,
}

impl CompletionExecutor {
    /// Spell and item completions run as task graphs. A spell `main` blocks on the caster's
    /// finish routine (0x3C `shbk`), which blocks on the global `wash`, so the spell's own
    /// sounds wait for the finish motion. Weapon skills, abilities and mob skills keep the
    /// flatten. A mob skill holds by its busy stages
    /// (docs/mob-skill-busy-hold-paired-implement-ae58-w17-20270102.json). A category 14 finish and a high-table weapon skill also fit their Motion stages
    /// (docs/motion-trace-paired-observations-20261204-w33.json `stage_loop_gt1`).
    pub fn for_action(action_kind: u8, animation: Option<u16>) -> Self {
        match action_kind {
            ffxi_proto::melee::CATEGORY_DANCE_FINISH => Self::FittedFlatten,
            ffxi_proto::melee::CATEGORY_SKILL_FINISH
                if animation.is_some_and(|a| a >= HIGH_TABLE_FIRST_ANIMATION) =>
            {
                Self::FittedFlatten
            }
            ffxi_proto::melee::CATEGORY_ITEM_FINISH => Self::ItemTasks,
            ffxi_proto::melee::CATEGORY_MAGIC_FINISH => Self::Tasks,
            ffxi_proto::melee::CATEGORY_MOB_SKILL_FINISH => Self::StageHeldFlatten,
            _ => Self::Flatten,
        }
    }
}

/// Whether the finish routine of this category blocks its actor's standing swing: a weapon skill,
/// dance or rune finish. FFXiMain.dll 30261102_0 gives only categories 3, 14 and 15 the finish
/// task whose routine it tags.
#[cfg(not(target_arch = "wasm32"))]
fn finish_blocks_swings(action_kind: u8) -> bool {
    use ffxi_proto::melee::{CATEGORY_DANCE_FINISH, CATEGORY_RUN_FINISH, CATEGORY_SKILL_FINISH};
    matches!(
        action_kind,
        CATEGORY_SKILL_FINISH | CATEGORY_DANCE_FINISH | CATEGORY_RUN_FINISH
    )
}

/// How long a melee start that drew no swing, or a finish that started no `main`, releases its
/// results at once. Both the popups and the battle log read it; the two parts of one packet can
/// reach them a few frames apart.
const SWINGLESS_RELEASE_SECS: f32 = 0.5;

/// Attackers whose latest melee result drew no swing. The reference applies such a result's main
/// hits as the action ends, with no damage callback to wait for: each number and log line shows,
/// and no reaction, spark, add-effect number or spikes number follows (FFXiMain.dll 30261102_0
/// applies only the first pass). A dropped result
/// ([`kuluu_render_actors::self_battle_status::SelfBattleStatus::drops_swing`]) shows nothing.
#[derive(Resource, Debug, Default)]
pub struct SwinglessRounds {
    swings: HashMap<u32, f32>,
    /// Attackers whose latest melee result was dropped.
    dropped: HashMap<u32, f32>,
    /// Casters whose latest finish started no `main` ([`FinishTargets`]).
    finishes: HashMap<u32, f32>,
}

impl SwinglessRounds {
    pub fn mark(&mut self, actor_id: u32, now: f32) {
        self.swings.retain(|_, until| *until > now);
        self.swings.insert(actor_id, now + SWINGLESS_RELEASE_SECS);
    }

    pub fn mark_dropped(&mut self, actor_id: u32, now: f32) {
        self.dropped.retain(|_, until| *until > now);
        self.dropped.insert(actor_id, now + SWINGLESS_RELEASE_SECS);
    }

    /// The attackers whose held melee results are discarded at `now`.
    pub fn discarded(&self, now: f32) -> impl Iterator<Item = u32> + '_ {
        Self::open(&self.dropped, now)
    }

    pub fn mark_finish(&mut self, actor_id: u32, now: f32) {
        self.finishes.retain(|_, until| *until > now);
        self.finishes.insert(actor_id, now + SWINGLESS_RELEASE_SECS);
    }

    /// The attackers whose held melee results are due at `now`.
    pub fn due(&self, now: f32) -> impl Iterator<Item = u32> + '_ {
        Self::open(&self.swings, now)
    }

    /// The casters whose held action results are due at `now`.
    pub fn due_finishes(&self, now: f32) -> impl Iterator<Item = u32> + '_ {
        Self::open(&self.finishes, now)
    }

    fn open(marks: &HashMap<u32, f32>, now: f32) -> impl Iterator<Item = u32> + '_ {
        marks
            .iter()
            .filter(move |(_, until)| **until > now)
            .map(|(&actor_id, _)| actor_id)
    }
}

/// Ends the start pose that waits for a completion motion of `executor` on every render child of
/// `actor_entity`: the item preparation pose, or the cast pose of a finished spell.
#[cfg(not(target_arch = "wasm32"))]
fn release_start_pose(
    actor_entity: Entity,
    executor: CompletionExecutor,
) -> impl FnOnce(&mut World) + Send {
    move |world: &mut World| {
        let children: Vec<Entity> = world
            .get::<Children>(actor_entity)
            .map_or_else(Vec::new, |children| children.iter().collect());
        for child in children {
            if let Some(mut actor) =
                world.get_mut::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
            {
                match executor {
                    CompletionExecutor::ItemTasks => actor.release_item_preparation(),
                    CompletionExecutor::Tasks => actor.release_finished_cast(),
                    CompletionExecutor::Flatten
                    | CompletionExecutor::FittedFlatten
                    | CompletionExecutor::StageHeldFlatten => {}
                }
            }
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
    action_result: ActionResultFields,
    targets: ActionTargets,
    shortens_time: bool,
    blocks_swings: bool,
    start: FinishStart,
    commands: &mut Commands,
) {
    if start == FinishStart::Nothing {
        commands.queue(release_start_pose(actor_entity, executor));
        return;
    }
    // A spell DAT's `main` links the caster's own finish routine (0x3C `shbk`), which in turn
    // links global-dir routines — so the lookup must span all three tiers.
    let mut lookup = RoutineLookup::new().with_dat(&parsed.schedulers);
    if let Some(r) = actor_routines {
        lookup = lookup.with_actor(r);
    }
    if let Some(g) = global {
        lookup = lookup.with_dat(&g.schedulers);
    }
    let is_area = !targets.is_empty();
    if start == FinishStart::OpeningMotions {
        let opening =
            ActiveScheduler::from_area_action_routine(&lookup, b"main", action_result, targets)
                .map(|active| {
                    if executor == CompletionExecutor::FittedFlatten {
                        active.fitting_motion_loops()
                    } else {
                        active
                    }
                })
                .and_then(ActiveScheduler::opening_motions);
        let Some(mut active) = opening else {
            commands.queue(release_start_pose(actor_entity, executor));
            return;
        };
        if is_area && shortens_time {
            active = active.at_area_speed();
        }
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
        return;
    }
    // No Motion stage will replace the start pose: an unreadable DAT parses empty.
    if !lookup.plays_motion(*b"main") {
        commands.queue(release_start_pose(actor_entity, executor));
    }
    let active = match executor {
        CompletionExecutor::ItemTasks => ActiveScheduler::area_item_completion(&lookup, targets),
        CompletionExecutor::Tasks => ActiveScheduler::area_task_graph(&lookup, targets),
        CompletionExecutor::Flatten | CompletionExecutor::StageHeldFlatten => {
            ActiveScheduler::from_area_action_routine(&lookup, b"main", action_result, targets)
        }
        CompletionExecutor::FittedFlatten => {
            ActiveScheduler::from_area_action_routine(&lookup, b"main", action_result, targets)
                .map(ActiveScheduler::fitting_motion_loops)
        }
    };
    let active = active.or_else(|| {
        parsed
            .schedulers
            .first()
            .map(ActiveScheduler::from_scheduler)
    });
    let Some(mut active) = active else { return };
    // The hit distortion is the reaction level
    // (docs/server-routine-door-reaction-specs-implement-8d80-w7-20261223.json).
    if is_area {
        // Each target's own result decides its flinch.
        if shortens_time {
            active = active.at_area_speed();
        }
    } else if let Some(level) = action_result.hit_distortion {
        active = active.with_flinch_level(level);
    }
    let active = active
        .with_action_result(action_result)
        .with_target(target_entity)
        .with_assets(Arc::clone(&parsed.assets));
    let active = if blocks_swings {
        active.holding_busy_and_swings()
    } else if executor == CompletionExecutor::Tasks {
        active.holding_busy_by_finish_stages()
    } else if executor == CompletionExecutor::StageHeldFlatten {
        active.holding_busy_by_skill_stages()
    } else {
        active.holding_busy()
    };
    enqueue_routine(commands, actor_entity, active);
    commands
        .entity(actor_entity)
        .try_insert_if_new((*parsed.assets).clone())
        .try_insert_if_new(ActionTarget(target_entity));
}

/// The entries of a 0x028 with several targets, or with several results on one target. Empty for
/// an action with one entry.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Default, PartialEq)]
struct AreaRequest {
    /// Every entry of the packet, the first included.
    targets: Vec<kuluu_snapshot::ActionTargetResult>,
    /// Whether the routine runs at the area action clock.
    shortens_time: bool,
    /// Whether one absent target drops the routine.
    needs_every_target: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl AreaRequest {
    /// The pinned reference keeps the authored clock for a dance or rune finish
    /// (FFXiMain.dll 30261102_0 VA 0x10056CA0).
    fn new(action_kind: u8, targets: Vec<kuluu_snapshot::ActionTargetResult>) -> Self {
        use ffxi_proto::melee::{CATEGORY_DANCE_FINISH, CATEGORY_RUN_FINISH};
        Self {
            targets,
            shortens_time: !matches!(action_kind, CATEGORY_DANCE_FINISH | CATEGORY_RUN_FINISH),
            needs_every_target: ffxi_proto::melee::finish_needs_every_target(action_kind),
        }
    }

    /// Whether the scene misses a target that the routine cannot start without. `primary` is the
    /// packet's first target, which is the only one of an action with one entry.
    fn lacks_a_target(
        &self,
        primary: Option<u32>,
        tracked: &kuluu_render_actors::scene::TrackedEntities,
    ) -> bool {
        self.needs_every_target
            && primary
                .into_iter()
                .chain(self.targets.iter().map(|target| target.target_id))
                .any(|id| !tracked.by_id.contains_key(&id))
    }

    fn scene_targets(
        &self,
        tracked: &kuluu_render_actors::scene::TrackedEntities,
    ) -> ActionTargets {
        let entries = self.targets.iter().map(|target| ActionTargetEntry {
            entity: tracked.by_id.get(&target.target_id).copied(),
            result: ActionResultFields {
                info: Some(u32::from(target.info)),
                param: Some(target.value),
                resolution: Some(u32::from(target.resolution)),
                hit_distortion: Some(target.hit_distortion),
                ..Default::default()
            },
        });
        ActionTargets::new(entries.collect())
    }
}

/// Queues an emote routine out of a cached emote file. Each Motion stage fits one loop of its
/// clip into the stage duration, as the reference emote traces show
/// (docs/emote-motion-routine-observations-20261215-implement-e684-w37.json `paired_check`).
#[cfg(not(target_arch = "wasm32"))]
fn apply_routine_dispatch(
    parsed: &ParsedActionDat,
    waist: Option<&ParsedActionDat>,
    routine: &[u8; 4],
    actor_entity: Entity,
    target_entity: Option<Entity>,
    cutscene_actor: Option<kuluu_snapshot::CutsceneActor>,
    motion_key: [u8; 4],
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
    active.cutscene_motion_key = Some(motion_key);
    let assets = match waist {
        Some(waist) => assets_with_animations_of(&parsed.assets, &waist.assets),
        None => Arc::clone(&parsed.assets),
    };
    queue_routine_on_actor_assets(
        &assets,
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
    assets: &Arc<ActionAssets>,
    active: ActiveScheduler,
    actor_entity: Entity,
    target_entity: Option<Entity>,
    q_scheds: &mut Query<&mut ActiveSchedulers>,
    pending_inserts: &mut HashMap<Entity, Vec<ActiveScheduler>>,
    commands: &mut Commands,
) {
    // The routine carries its own file's clips. An actor that already runs a routine keeps its
    // first ActionAssets, so a later event motion such as the player's tlk0 in cs 955 would
    // otherwise find no clip and play nothing.
    let fresh = queue_active_scheduler(
        actor_entity,
        active
            .with_target(target_entity)
            .with_assets(Arc::clone(assets)),
        q_scheds,
        pending_inserts,
    );
    if fresh {
        commands
            .entity(actor_entity)
            .insert_if_new((**assets).clone())
            .insert_if_new(ActionTarget(target_entity));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn actor_routines_via_mut<'a>(
    entity: Entity,
    q_children: &Query<&Children>,
    q_actors: &'a Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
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
    q_actors: &Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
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

/// Applies the flags a [`PendingActionDispatch::Routine`] carries to its flattened routine.
#[cfg(not(target_arch = "wasm32"))]
fn apply_dispatch_flags(
    mut active: ActiveScheduler,
    fit_motion: bool,
    no_action_request: bool,
) -> ActiveScheduler {
    if fit_motion {
        active = active.fitting_motion_loops();
    }
    if no_action_request {
        active = active.marked_without_action_request();
    }
    active
}

/// Scales each shot-dissolve stage of a cue-started routine by the cue's 0x45 duration
/// operand, as the camera routes are. Kuluu scales the additive screen colour (0x72) and the
/// screen colour drive (0x0F) the same way; no reference observation covers either scaled yet. Retail scales the dissolve's `[record+6]` frames by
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
    let ratio =
        crate::cutscene_control::scheduler_speed_ratio(duration_override, named.end_frame());
    if ratio == 1.0 {
        return;
    }
    for timed in stages.iter_mut().filter(|t| {
        matches!(
            t.stage.kind,
            StageKind::ShotDissolve
                | StageKind::AfterimageDrive
                | StageKind::ScreenColorAdd
                | StageKind::ScreenColorDrive
                | StageKind::FrameColorDrive
        )
    }) {
        timed.stage.duration_frames = (timed.stage.duration_frames as f32 * ratio)
            .round()
            .clamp(0.0, f32::from(i16::MAX)) as i16;
    }
}

/// What a camera route reads of the local player for its default chase endpoint.
#[cfg(not(target_arch = "wasm32"))]
type ChaseSubject = (
    &'static Transform,
    Option<&'static BakedActor>,
    Option<&'static NameplateLocator>,
    Option<&'static StandingCameraLocator>,
    Has<MountedRider>,
);
#[cfg(not(target_arch = "wasm32"))]
type ChaseSubjectFilter = (With<IsSelf>, Without<OperatorCamera>);

// A CameraRoute stage drives the operator camera instead of the skeleton (research/XIClient
// Game/Scheduler/Tags/0x04.cpp HandleTag0x04): one task per such stage, each scaled by the 0x45
// duration operand against the routine's authored end frame - the same ratio kuluu-session
// applies when it arms the WAIT* hold for this cue. A stage starts at its own fire frame, scaled
// the same way, and replaces the running route; a later stage waits in the task queue for
// [`fire_queued_camera_routes`]. The endpoints a route substitutes come from the held cutscene
// frame or, without one, the operator camera's live state (START_AT_CURRENT_POS) and the
// player's default chase state (END_AT_CURRENT_POS), both captured when the stage fires.
#[cfg(not(target_arch = "wasm32"))]
fn start_cutscene_camera_tasks(
    parsed: &ParsedActionDat,
    active: &ActiveScheduler,
    duration_override: u16,
    q_cam: &Query<(&Transform, &Projection), With<OperatorCamera>>,
    q_self: &Query<ChaseSubject, ChaseSubjectFilter>,
    mode: &kuluu_render_core::view_camera::CameraMode,
    tasks: &mut ResMut<CutsceneCameraTasks>,
    actor_entity: Entity,
    target_entity: Option<Entity>,
    self_attach: Transform,
    q_attach: &Query<
        &Transform,
        (
            With<kuluu_render_core::components::WorldEntity>,
            Without<OperatorCamera>,
        ),
    >,
    q_children: &Query<&Children>,
    q_render: &Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) {
    let Some(named) = parsed.schedulers.iter().find(|s| s.name == active.name()) else {
        return;
    };
    let ratio =
        crate::cutscene_control::scheduler_speed_ratio(duration_override, named.end_frame());

    for stage in active
        .stages
        .iter()
        .filter(|t| t.stage.kind.is_camera_route())
    {
        let wait_secs = stage.frame as f32 * ratio / ROUTINE_FPS;
        if stage.stage.kind == StageKind::CameraRouteEnd {
            let id = stage.stage.id;
            if wait_secs > 0.0 {
                tasks.queue_end(crate::cutscene_camera::QueuedRouteEnd { wait_secs, id });
            } else {
                tasks.end_route(id);
            }
            continue;
        }
        let Some(cam) = parsed.cameras.get(&stage.stage.id) else {
            tracing::debug!(
                target: "kuluu_render::scheduler_runtime",
                routine = %fourcc(active.name()),
                camera = %String::from_utf8_lossy(&stage.stage.id),
                "camera route stage names no kind 0x06 chunk in the file; the stage is dropped"
            );
            continue;
        };
        let route = crate::cutscene_camera::QueuedCameraRoute {
            wait_secs,
            routine: active.name(),
            id: stage.stage.id,
            camera: cam.clone(),
            total_frames: stage.stage.duration_u32() as f32 * ratio,
            actor: actor_entity,
            target: target_entity,
        };
        if route.wait_secs > 0.0 {
            tracing::debug!(
                target: "kuluu_render::scheduler_runtime",
                routine = %fourcc(active.name()),
                camera = %String::from_utf8_lossy(&stage.stage.id),
                wait_secs = route.wait_secs,
                "camera route stage queued for its fire frame"
            );
            tasks.queue(route);
            continue;
        }
        start_camera_route(
            &route,
            q_cam,
            q_self,
            mode,
            tasks,
            self_attach,
            q_attach,
            q_children,
            q_render,
        );
    }
}

/// Starts one camera route stage on the operator camera, replacing the running route.
#[cfg(not(target_arch = "wasm32"))]
fn start_camera_route(
    route: &crate::cutscene_camera::QueuedCameraRoute,
    q_cam: &Query<(&Transform, &Projection), With<OperatorCamera>>,
    q_self: &Query<ChaseSubject, ChaseSubjectFilter>,
    mode: &kuluu_render_core::view_camera::CameraMode,
    tasks: &mut ResMut<CutsceneCameraTasks>,
    self_attach: Transform,
    q_attach: &Query<
        &Transform,
        (
            With<kuluu_render_core::components::WorldEntity>,
            Without<OperatorCamera>,
        ),
    >,
    q_children: &Query<&Children>,
    q_render: &Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) {
    let cam = &route.camera;
    let camera_id = String::from_utf8_lossy(&route.id).into_owned();
    let Some((cam_t, cam_proj)) = q_cam.single().ok() else {
        tracing::debug!(
            target: "kuluu_render::scheduler_runtime",
            routine = %fourcc(route.routine),
            "no operator camera to start the cutscene route from; its stage is dropped"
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
            routine = %fourcc(route.routine),
            "the operator camera is not a perspective projection; the route stage is dropped"
        );
        return;
    };
    let Some(default_chase) =
        q_self
            .single()
            .ok()
            .map(|(self_t, baked, locator, standing, mounted)| {
                crate::cutscene_camera::default_chase_endpoint(
                    self_t,
                    baked,
                    nameplate_anchor(self_t, locator, mounted),
                    standing,
                    matches!(
                        *mode,
                        kuluu_render_core::view_camera::CameraMode::FirstPerson
                    ),
                )
            })
    else {
        tracing::debug!(
            target: "kuluu_render::scheduler_runtime",
            routine = %fourcc(route.routine),
            camera = %camera_id,
            "no player entity for the route's end point; the stage is dropped"
        );
        return;
    };
    let total_frames = route.total_frames;
    let (actor_entity, target_entity) = (route.actor, route.target);
    let attach_frame = match cutscene_attach_frame(cam, actor_entity, target_entity) {
        Ok(frame) => frame,
        Err(miss) => {
            tracing::debug!(
                target: "kuluu_render::scheduler_runtime",
                routine = %fourcc(route.routine),
                camera = %camera_id,
                attachment_info = cam.attachment_info,
                "{miss}; the route plays in world space"
            );
            None
        }
    };
    let mut attach = None;
    if let Some(frame) = attach_frame {
        let resolved = frame.matrix(|at| {
            let xform = q_attach.get(at.actor).map_err(|_| AttachMiss::ActorGone)?;
            let render = q_children
                .get(at.actor)
                .ok()
                .and_then(|children| children.iter().find_map(|child| q_render.get(child).ok()));
            let point = crate::cutscene_camera::eid_model_point(at.locator, render)
                .ok_or(AttachMiss::LocatorUnresolved)?;
            // The local player's rendered Transform lags its pose, and a route
            // of two or more points with zero interp freezes the matrix at start,
            // so the player attaches at `self_attach` instead (see self_attach_transform).
            let xform = if q_self.get(at.actor).is_ok() {
                self_attach
            } else {
                *xform
            };
            tracing::debug!(
                camera = %camera_id,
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
                    camera = %camera_id,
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
                    routine = %fourcc(route.routine),
                    camera = %camera_id,
                    attachment_info = cam.attachment_info,
                    "camera route attach locator does not resolve; the stage is dropped"
                );
                return;
            }
            // A required actor is gone: the reference takes the identity matrix, so the
            // route plays in world space.
            Err(miss) => tracing::debug!(
                target: "kuluu_render::scheduler_runtime",
                routine = %fourcc(route.routine),
                camera = %camera_id,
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
        routine = %fourcc(route.routine),
        camera = %camera_id,
        total_frames,
        attached = attach.is_some(),
        "cutscene camera route started"
    );
    tasks.start_route(route.id, task);
}

/// Starts each queued camera route stage when its fire frame comes, on the routine clock that
/// paces the routine's other stages. Runs before [`crate::cutscene_camera::advance_cutscene_camera_task`],
/// so a stage that fires this frame draws this frame.
#[cfg(not(target_arch = "wasm32"))]
pub fn fire_queued_camera_routes(
    time: Res<Time>,
    routine_clock: Option<Res<RoutineClock>>,
    mut tasks: ResMut<CutsceneCameraTasks>,
    q_cam: Query<(&Transform, &Projection), With<OperatorCamera>>,
    q_self: Query<ChaseSubject, ChaseSubjectFilter>,
    q_attach: Query<
        &Transform,
        (
            With<kuluu_render_core::components::WorldEntity>,
            Without<OperatorCamera>,
        ),
    >,
    q_children: Query<&Children>,
    q_actors: Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    (mode, placement, state): (
        Res<kuluu_render_core::view_camera::CameraMode>,
        Option<Res<crate::cutscene_self_placement::CutsceneSelfPlacement>>,
        Res<kuluu_render_core::snapshot::SceneState>,
    ),
) {
    if !tasks.has_queued() {
        return;
    }
    let dt = routine_delta_secs(&time, routine_clock.as_deref());
    let mut ends = tasks.take_due_ends(dt).into_iter().peekable();
    let due = tasks.take_due(dt);
    let self_attach = self_attach_transform(placement.as_deref(), &state.snapshot.drawn_self_pos());
    for route in &due {
        while let Some(end) = ends.next_if(|end| end.wait_secs <= route.wait_secs) {
            tasks.end_route(end.id);
        }
        start_camera_route(
            route,
            &q_cam,
            &q_self,
            &mode,
            &mut tasks,
            self_attach,
            &q_attach,
            &q_children,
            &q_actors,
        );
    }
    for end in ends {
        tasks.end_route(end.id);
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
pub(crate) fn self_attach_transform(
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
            translation: kuluu_render_core::coords::ffxi_to_bevy(self_pos.pos),
            rotation: kuluu_render_core::coords::heading_to_quat(self_pos.heading),
            ..Default::default()
        },
    }
}

/// A deferred completion action waiting for its DAT to load.
#[cfg(not(target_arch = "wasm32"))]
struct DeferredAction<'a> {
    actor_id: u32,
    actor_entity: Entity,
    target_id: Option<u32>,
    executor: CompletionExecutor,
    action_result: ActionResultFields,
    area: &'a AreaRequest,
    blocks_swings: bool,
}

/// Dispatches a deferred completion action on its current actor. Nothing starts when the actor
/// is gone or a replacement actor took its server ID while an item DAT loaded. A finish with no
/// ready target starts what [`FinishTargets`] still admits.
#[cfg(not(target_arch = "wasm32"))]
fn dispatch_deferred_action(
    parsed: &ParsedActionDat,
    tracked: &kuluu_render_actors::scene::TrackedEntities,
    q_children: &Query<&Children>,
    q_actors: &Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    global: Option<&GlobalEffectDir>,
    action: DeferredAction<'_>,
    finish_targets: &mut FinishTargets,
    q_scheds: &Query<&mut ActiveSchedulers>,
    commands: &mut Commands,
) {
    let Some(&current_actor) = tracked.by_id.get(&action.actor_id) else {
        return;
    };
    // A server ID can identify a new actor by the time this item DAT loads.
    if action.executor == CompletionExecutor::ItemTasks && current_actor != action.actor_entity {
        return;
    }
    let target_entity = action
        .target_id
        .and_then(|id| tracked.by_id.get(&id).copied());
    let targets = action.area.scene_targets(tracked);
    let caster = (action.actor_id, current_actor);
    let start = if action.area.lacks_a_target(action.target_id, tracked) {
        finish_targets.release(action.actor_id)
    } else {
        finish_targets.admit(caster, target_entity, &targets, q_scheds)
    };
    let actor_routines = actor_routines_via_mut(current_actor, q_children, q_actors);
    apply_action_dispatch(
        parsed,
        actor_routines,
        global,
        current_actor,
        target_entity,
        action.executor,
        action.action_result,
        targets,
        action.area.shortens_time,
        action.blocks_swings,
        start,
        commands,
    );
}

// Applies dispatches whose action-DAT parse has landed. A cache miss therefore delays the
// completion effect by the load's frames-in-flight instead of stalling the frame it arrived on;
// the routine's internal timeline (motion + particles + SE) shifts as one unit.
#[cfg(not(target_arch = "wasm32"))]
pub fn poll_action_dat_tasks(
    mut cache: ResMut<ActionDatCache>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    q_children: Query<&Children>,
    mut q_actors: Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    global: Option<Res<GlobalEffectDir>>,
    mut tasks: ResMut<CutsceneCameraTasks>,
    q_cam: Query<(&Transform, &Projection), With<OperatorCamera>>,
    q_self: Query<ChaseSubject, ChaseSubjectFilter>,
    q_attach: Query<
        &Transform,
        (
            With<kuluu_render_core::components::WorldEntity>,
            Without<OperatorCamera>,
        ),
    >,
    (mode, placement, mut finish_targets): (
        Res<kuluu_render_core::view_camera::CameraMode>,
        Option<Res<crate::cutscene_self_placement::CutsceneSelfPlacement>>,
        FinishTargets,
    ),
    state: Res<kuluu_render_core::snapshot::SceneState>,
    trace: Option<Res<VfxTrace>>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
) {
    let tracing = trace.is_some_and(|t| t.0);
    let self_attach = self_attach_transform(placement.as_deref(), &state.snapshot.drawn_self_pos());
    if cache.tasks.is_empty() && cache.pending.is_empty() {
        return;
    }
    cache.land_finished_tasks();
    if cache.pending.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut cache.pending);
    for (file_id, dispatch) in pending {
        let b_file = dispatch.companion_file();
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
        let (dispatch, event_ended) = match dispatch {
            PendingActionDispatch::AfterEvent(inner) => (*inner, true),
            other => (other, false),
        };
        match dispatch {
            // Unwrapped above; `after_event` wraps a routine once.
            PendingActionDispatch::AfterEvent(_) => {}
            PendingActionDispatch::Action {
                actor_id,
                actor_entity,
                target_id,
                executor,
                action_result,
                area,
                blocks_swings,
            } => {
                dispatch_deferred_action(
                    &parsed,
                    &tracked,
                    &q_children,
                    &q_actors,
                    global.as_deref(),
                    DeferredAction {
                        actor_id,
                        actor_entity,
                        target_id,
                        executor,
                        action_result,
                        area: &area,
                        blocks_swings,
                    },
                    &mut finish_targets,
                    &q_scheds,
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
                motion_key,
                no_action_request,
                event_hidden_at_start,
                ..
            } => {
                let key = motion_key.unwrap_or(routine);
                let Some(&actor_entity) = tracked.by_id.get(&actor_id) else {
                    // Report even when the actor is not tracked: the session's pending hold
                    // releases on this message (kuluu-session/src/state.rs
                    // AgentCommand::CutsceneMotionDone); a miss would wait out the deadline.
                    if let Some(actor) = cutscene_actor {
                        motion_done.write(CutsceneMotionDone { actor, key });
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
                        motion_done.write(CutsceneMotionDone { actor, key });
                    } else {
                        play_local_emote_clip(&routine, actor_entity, &q_children, &mut q_actors);
                    }
                    continue;
                };
                if event_ended {
                    drop_camera_stages(&mut active);
                }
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
                    active.stages.retain(|t| !t.stage.kind.is_camera_route());
                }
                scale_shot_dissolves(&parsed.schedulers, routine, duration, &mut active.stages);
                active.cutscene_motion_actor = cutscene_actor;
                active.cutscene_motion_key = motion_key;
                active = apply_dispatch_flags(active, fit_motion, no_action_request);
                active.event_hidden_at_start = event_hidden_at_start;
                active = job_change::mark_job_change_routine(file_id, active);
                // Own DAT assets: the entity keeps its first ActionAssets while `dead` runs.
                let assets = match &parsed_b {
                    Some(b) => assets_with_animations_of(&parsed.assets, &b.assets),
                    None => Arc::clone(&parsed.assets),
                };
                active.assets = Some(Arc::clone(&assets));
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
            PendingActionDispatch::LateFileRoutine(late) => late.queue(
                &parsed,
                &tracked,
                &q_children,
                &q_actors,
                global.as_deref(),
                &mut q_scheds,
                &mut pending_inserts,
                &mut commands,
            ),
            PendingActionDispatch::TpcRoutine {
                actor_id,
                target_id,
                routine,
                duration,
                cutscene_actor,
                flinch,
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
                let assets = match &parsed_b {
                    Some(b) => assets_with_animations_of(&parsed.assets, &b.assets),
                    None => Arc::clone(&parsed.assets),
                };
                if event_ended {
                    drop_camera_stages(&mut active);
                }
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
                    active.stages.retain(|t| !t.stage.kind.is_camera_route());
                }
                active.cutscene_motion_actor = cutscene_actor;
                if !flinch {
                    active = active.without_flinch();
                }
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

/// `a` with the animations of `b` whose ids `a` does not have.
#[cfg(not(target_arch = "wasm32"))]
fn assets_with_animations_of(a: &ActionAssets, b: &ActionAssets) -> Arc<ActionAssets> {
    let mut merged = a.clone();
    let mut ids: std::collections::HashSet<ffxi_dat::datid::DatId> =
        merged.animations.iter().map(|an| an.id).collect();
    merged
        .animations
        .extend(b.animations.iter().filter(|an| ids.insert(an.id)).cloned());
    Arc::new(merged)
}

/// Removes the stages of a routine that would take the camera.
#[cfg(not(target_arch = "wasm32"))]
fn drop_camera_stages(active: &mut ActiveScheduler) {
    // A routine's stage guards line up with its stages by index, so drop a camera stage's
    // guards with it.
    let mut guards = std::mem::take(&mut active.branches.stage_guards).into_iter();
    let mut kept_guards = Vec::new();
    active.stages.retain(|t| {
        let guard = guards.next();
        let keep = !matches!(
            t.stage.kind,
            StageKind::CameraRoute | StageKind::CameraRouteEnd | StageKind::ActorCamera
        );
        if keep {
            kept_guards.extend(guard);
        }
        keep
    });
    active.branches.stage_guards = kept_guards;
}

/// Whether the Dream Bell's note is heard (`/bellsw`). The client options own the value.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BellSounds(pub bool);

/// Whether the alter egos an emote packet names play the emote too (`/emotetrust`). The client
/// options own the value.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlterEgoEmoteLink(pub bool);

impl Default for AlterEgoEmoteLink {
    fn default() -> Self {
        Self(true)
    }
}

/// Ends the voices of the generator that a dampen stage names. The particle consumer ends the
/// generator itself, so a composition without particles still ends the sound.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_sound_dampen_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    // Absent in an app without the audio player.
    mut sound_stops: Option<ResMut<Messages<crate::audio::SfxStop>>>,
) {
    for ev in events.read() {
        if ev.stage.stage.kind == StageKind::ParticleDampen {
            let target = Some(ev.routine_target());
            stop_generator_sound(&mut sound_stops, ev.actor, ev.stage.stage.id, target);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_sound_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_actors: Query<&ActionAssets>,
    q_scheds: Query<&ActiveSchedulers>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    q_target: Query<&ActionTarget>,
    q_self: Query<(), With<IsSelf>>,
    // `Transform`, not `GlobalTransform`, for the same reason spawn_particle_generators reads
    // it: world entities are roots, and a frame-0 stage fires on the insert frame, before
    // PostUpdate has propagated anything — a `GlobalTransform` read there is Ok-but-identity,
    // which would place the emitter at the world origin and get it culled to silence.
    q_transform: Query<&Transform>,
    global: Option<Res<GlobalEffectDir>>,
    bell_sounds: Option<Res<BellSounds>>,
    proxies: Option<Res<PositionProxies>>,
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
        // The switch is read when the stage fires; the bell's motion plays either way.
        if ev.stage.stage.raw_type == ffxi_dat::scheduler::BELL_SOUND_OPCODE
            && !bell_sounds.as_ref().is_some_and(|b| b.0)
        {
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
        let side = if res.on_caster {
            ProxySide::Caster
        } else {
            ProxySide::Target
        };
        let position = proxies
            .as_ref()
            .and_then(|proxies| proxies.world(RoutineScope::of(ev), side, &q_transform))
            .or_else(|| Some(q_transform.get(origin).ok()?.translation));
        sfx_writer.write(match position {
            Some(position) => {
                crate::audio::SfxEvent::at_ranged(res.se_id, position, res.near, res.far, weight)
            }
            None => crate::audio::SfxEvent::new(res.se_id),
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_motion_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_children: Query<&Children>,
    q_assets: Query<&ActionAssets>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    global: Option<Res<GlobalEffectDir>>,
    q_kind: Query<&kuluu_render_core::components::WorldEntity>,
    mut q_actors: Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) {
    for ev in events.read() {
        let event_routine = || {
            q_scheds
                .get(ev.actor)
                .is_ok_and(|s| s.runs_event_cue(ev.identity.routine_instance))
        };
        // An event routine that starts on an actor takes over the Motion stages an earlier one has
        // left, but the clip that plays goes on until a stage replaces it: the player of zone 261
        // event 36 repeats ri0? for 4.5 s after `stop` starts
        // (docs/event36-clip-and-wait-causes-implement-084c-w264-20261225.json). The first stage of
        // a flattened routine is its own start marker.
        if ev.stage.stage.kind == StageKind::StartRoutineMarker
            && ev.identity.stage_slot == 0
            && event_routine()
        {
            if let Ok(mut schedulers) = q_scheds.get_mut(ev.actor) {
                schedulers.supersede_event_motions(ev.identity.routine_instance);
            }
            continue;
        }
        if ev.stage.stage.kind == StageKind::TransitionToIdle {
            if let Some(time) = ev.stage.stage.idle_transition_time {
                for &child in q_children.get(ev.actor).into_iter().flatten() {
                    if let Ok(mut actor) = q_actors.get_mut(child) {
                        actor.transition_to_idle(time);
                    }
                }
            }
            continue;
        }
        if ev.stage.stage.kind == StageKind::MotionEndHold && event_routine() {
            for &child in q_children.get(ev.actor).into_iter().flatten() {
                if let Ok(mut actor) = q_actors.get_mut(child) {
                    actor.keep_event_motion_ends();
                }
            }
            continue;
        }
        if ev.stage.stage.kind == StageKind::MotionEndRelease && event_routine() {
            for &child in q_children.get(ev.actor).into_iter().flatten() {
                if let Ok(mut actor) = q_actors.get_mut(child) {
                    actor.release_event_motion_end();
                }
            }
            continue;
        }
        if ev.stage.stage.kind != StageKind::Motion
            || q_scheds
                .get(ev.actor)
                .is_ok_and(|s| s.event_motions_superseded(ev.identity.routine_instance))
        {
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
        let swing_motion = q_scheds
            .get(ev.actor)
            .is_ok_and(|s| s.runs_melee_swing(ev.identity.routine_instance));
        let spell_motion = q_scheds
            .get(ev.actor)
            .is_ok_and(|s| s.runs_spell_finish(ev.identity.routine_instance));
        let event_motion = event_routine();
        let opening_motion = q_scheds
            .get(ev.actor)
            .is_ok_and(|s| s.runs_opening_motions(ev.identity.routine_instance));
        let routine_name = q_scheds.get(ev.actor).ok().and_then(|s| {
            s.routines
                .iter()
                .find(|r| r.instance == ev.identity.routine_instance)
                .map(|r| r.name)
        });
        // The `dead` routine's last Motion stage is the corpse pose a dead actor keeps
        // (actor_state::corpse_idle): `cor?` for a PC, `1cr?` for a mode-0 iron giant.
        let corpse_motion = actor_state::is_death_routine(ev.scheduler)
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
        let work_motion = ev.scheduler == actor_state::WORK_ROUTINE;
        let stance_gates_waist = q_kind
            .get(ev.actor)
            .is_ok_and(|w| stance_gates_routine_waist(ev.scheduler, w.kind));
        let turn_motion = npc_turn::is_turn_routine(ev.scheduler);
        for &child in children {
            if let Ok(mut actor) = q_actors.get_mut(child) {
                actor.set_routine_stance_gates_waist(stance_gates_waist);
                // A `dead` stage that names a clip the model lacks starts nothing, so it must
                // not replace the motion the actor dies in (selh 3094: `ded?`, `cor?`).
                if actor_state::is_death_routine(ev.scheduler)
                    && !actor.ships_motion_clip(clip, local_clips)
                {
                    continue;
                }
                let motion = kuluu_render_actors::ffxi_actor_render::CompletionMotion {
                    local_clips,
                    duration_frames: stage.duration_u32() as f32,
                    max_loops: stage.max_loops,
                    transition_in: kuluu_render_actors::ffxi_actor_render::HalfFrames::from_dat(
                        stage.transition_in,
                    ),
                    transition_out: kuluu_render_actors::ffxi_actor_render::HalfFrames::from_dat(
                        stage.transition_out,
                    ),
                    clip_range: stage.motion_clip_range,
                };
                let keeps_end = stage.max_loops != 0 && actor.keeps_event_motion_ends();
                if opening_motion {
                    actor.begin_unended_motion(clip, motion);
                } else if item_motion {
                    actor.begin_item_motion(clip, motion);
                } else if fitted_motion {
                    actor.begin_fitted_motion(clip, motion);
                    if event_motion && keeps_end {
                        actor.hold_event_motion_end();
                    }
                } else if event_motion {
                    actor.begin_event_motion(clip, motion);
                    if q_scheds.get(ev.actor).is_ok_and(|s| {
                        !s.plays_final_motion(ev.identity.routine_instance, ev.identity.stage_slot)
                    }) {
                        actor.expect_next_event_motion();
                    } else if keeps_end
                        || q_scheds
                            .get(ev.actor)
                            .is_ok_and(|s| s.holds_motion_end(ev.identity.routine_instance))
                    {
                        actor.hold_event_motion_end();
                    }
                } else if corpse_motion {
                    actor.begin_corpse_motion(clip, motion);
                } else if turn_motion {
                    actor.begin_turn_motion(clip, motion);
                } else if work_motion {
                    actor.begin_work_motion(clip, motion);
                } else if swing_motion {
                    actor.begin_swing_motion(clip, motion);
                } else if spell_motion {
                    actor.begin_spell_finish_motion(clip, motion);
                } else {
                    actor.begin_completion_motion(clip, motion);
                }
                actor.speed_up_action(speed);
                if let Some(routine) = routine_name {
                    actor.tag_action_routine(routine);
                }
            }
        }
    }
}

/// Whether the status byte of the hit actor refuses the reaction of a `kind` stage. A mounted
/// actor plays no reaction. A defeated actor plays no flinch; the guard and parry players do not
/// test for it (docs/reaction-knockback-getup-static-read-implement-d433-w340-20261228.json).
#[cfg(not(target_arch = "wasm32"))]
fn reaction_barred_by_status(kind: StageKind, status: u8) -> bool {
    use ffxi_proto::decode::animation;
    let flinch = matches!(kind, StageKind::FlinchOnCaster | StageKind::FlinchOnTarget);
    animation::is_mounted(status) || (flinch && animation::is_defeated(status))
}

/// The server animation byte of entity `id`; the self entity reads the self status.
#[cfg(not(target_arch = "wasm32"))]
fn server_animation(snap: &kuluu_snapshot::SceneSnapshot, id: u32) -> Option<u8> {
    if snap.self_char_id == Some(id) {
        return Some(snap.self_server_status);
    }
    snap.entities
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.animation)
}

// The 0x21/0x25 flinch stage is the visual half of a hit reaction: the victim's `damg`/`ldam`
// routines are sound-only, so without this consumer a hit lands as SE and attacker-side sparks
// while the victim stands still. The reaction is refused by the status byte and by the animation
// lock, not by the motion that plays: the prepared queue lays it over a cast or a swing
// (docs/reaction-knockback-getup-static-read-implement-d433-w340-20261228.json). The native motion
// producer of the enhanced profile replaces the whole pose, so it still waits for an idle one and
// keeps its fallback between clip families.
// The 0x5A/0x5B defend-pose stage of a PC's `gurd` (Guard), `gur1` (Block) and `pary` (Parry) routines is the same
// reaction with the guard or parry clip. FFXiMain.dll retail-2026-09 sends both to one pose player (RVA 0xCD920):
// the flinch through RVA 0xCDD60, the guard and parry poses through RVA 0xCDE70 and 0xCDF00. The defend
// callers keep the flinch's lock tests and pass their own animationDuration, so this system plays both.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_flinch_stages(
    state: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    prediction: Option<Res<kuluu_render_actors::combat_stance::EntityPrediction>>,
    motion: Option<Res<kuluu_render_actors::combat_stance::EntityMotion>>,
    q_own_step: Query<
        (
            &kuluu_render_core::components::PrevRenderPos,
            &kuluu_render_core::components::CurrRenderPos,
        ),
        With<kuluu_render_core::components::IsSelf>,
    >,
    positions: Query<&Transform>,
    mut events: MessageReader<SchedulerStageEvent>,
    q_children: Query<&Children>,
    mut q_render: Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    q_scheds: Query<&ActiveSchedulers>,
    q_kind: Query<&kuluu_render_core::components::WorldEntity>,
    q_target: Query<&ActionTarget>,
) {
    use kuluu_render_actors::ffxi_actor_render::{ReactionHit, ReactionMotion};
    for ev in events.read() {
        let stage = &ev.stage.stage;
        let host = match stage.kind {
            StageKind::FlinchOnCaster => Some(ev.actor),
            StageKind::FlinchOnTarget => stage_action_target(ev, &q_scheds, &q_target),
            StageKind::DefendPoseOnCaster if stage.defend_pose.is_some() => Some(ev.actor),
            StageKind::DefendPoseOnTarget if stage.defend_pose.is_some() => {
                stage_action_target(ev, &q_scheds, &q_target)
            }
            _ => continue,
        };
        let Some(host) = host else { continue };
        // The flinch level comes from the routine's action request. A request with level 0
        // plays nothing; the defend poses do not read the level.
        let flinch_level = q_scheds.get(ev.actor).map_or(DEFAULT_FLINCH_LEVEL, |s| {
            s.routine_flinch_level(ev.identity.routine_instance)
        });
        if flinch_level == 0
            && matches!(
                stage.kind,
                StageKind::FlinchOnCaster | StageKind::FlinchOnTarget
            )
        {
            continue;
        }
        let status = state
            .as_deref()
            .zip(q_kind.get(host).ok())
            .and_then(|(state, w)| server_animation(&state.snapshot, w.id));
        if status.is_some_and(|status| reaction_barred_by_status(stage.kind, status)) {
            tracing::debug!(target: "combat", "COMBAT_FLINCH host={} skip-status {status:?}", host.index());
            continue;
        }
        if q_scheds.get(host).is_ok_and(|s| s.is_locked_now())
            || q_scheds
                .iter()
                .any(|s| s.locked_targets_now().any(|target| target == host))
        {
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
            let flinch = matches!(
                stage.kind,
                StageKind::FlinchOnCaster | StageKind::FlinchOnTarget
            );
            if flinch && actor.knockback_active() {
                tracing::debug!(target: "combat", "COMBAT_FLINCH host={} skip-knockback", host.index());
                continue;
            }
            if actor.prepared_motions().is_some() {
                let source = if host == ev.actor {
                    ev.target.or_else(|| q_target.get(host).ok()?.0)
                } else {
                    Some(ev.actor)
                };
                let source_behind = source.is_some_and(|source| {
                    source_is_behind(
                        source,
                        host,
                        &positions,
                        &q_kind,
                        state.as_deref(),
                        prediction.as_deref(),
                    )
                });
                let moving = q_kind.get(host).is_ok_and(|w| {
                    kuluu_render_actors::combat_stance::last_update_moved(
                        w.id,
                        q_own_step
                            .get(host)
                            .ok()
                            .map(|(previous, current)| (previous.0, current.0)),
                        motion.as_deref(),
                        prediction.as_deref(),
                    )
                });
                let reaction = match stage.defend_pose {
                    None => ReactionMotion::flinch(
                        flinch_level,
                        stage.flinch_blend,
                        stage.max_loops,
                        stage.flinch_duration.unwrap_or(0.0),
                    ),
                    Some(pose) => ReactionMotion::defend(stage.max_loops, pose),
                };
                let hit = ReactionHit {
                    moving,
                    source_behind,
                };
                let played = actor.request_reaction(hit, reaction);
                tracing::debug!(target: "combat", "COMBAT_FLINCH host={} {hit:?} {reaction:?} played={played}", host.index());
                continue;
            }
            // The clip below replaces the whole pose.
            if !actor.is_pose_idle() {
                tracing::debug!(target: "combat", "COMBAT_FLINCH host={} skip-not-idle", host.index());
                continue;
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
            actor.begin_natural_motion(
                clip,
                kuluu_render_actors::ffxi_actor_render::CompletionMotion {
                    local_clips: &[],
                    duration_frames: anim_dur,
                    max_loops: 1,
                    transition_in:
                        kuluu_render_actors::ffxi_actor_render::HalfFrames::from_flinch_total(
                            anim_dur,
                        ),
                    transition_out:
                        kuluu_render_actors::ffxi_actor_render::HalfFrames::from_flinch_total(
                            anim_dur,
                        ),
                    clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                },
            );
        }
    }
}

/// The knockback levels of the 0x028s whose routines have not reached their knockback stage
/// yet, keyed by attacker id. They do not expire: the reference reads the level from the
/// action's context when the stage runs, however late that is
/// (docs/reaction-knockback-getup-static-read-implement-d433-w340-20261228.json). The stage
/// takes them; else the attacker's next action of the same kind, or its removal, drops them.
#[derive(Resource, Default, Debug, PartialEq)]
pub struct PendingKnockbacks {
    by_actor: HashMap<u32, ParkedKnockback>,
    /// The kind of each actor's latest action, which its knockback levels carry.
    action_kinds: HashMap<u32, u8>,
}

#[derive(Debug, PartialEq)]
struct ParkedKnockback {
    hits: Vec<(u32, u8)>,
    action_kind: Option<u8>,
}

#[cfg(not(target_arch = "wasm32"))]
impl PendingKnockbacks {
    /// An action's `ActionStarted` comes before its `Knockbacks`.
    fn observe(&mut self, event: &kuluu_snapshot::ViewerEvent) {
        match event {
            kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id,
                action_kind,
                ..
            } => {
                self.action_kinds.insert(*actor_id, *action_kind);
                if self
                    .by_actor
                    .get(actor_id)
                    .is_some_and(|parked| parked.action_kind == Some(*action_kind))
                {
                    self.by_actor.remove(actor_id);
                }
            }
            kuluu_snapshot::ViewerEvent::Knockbacks { actor_id, hits } => {
                let parked = ParkedKnockback {
                    hits: hits.clone(),
                    action_kind: self.action_kinds.get(actor_id).copied(),
                };
                self.by_actor.insert(*actor_id, parked);
            }
            kuluu_snapshot::ViewerEvent::EntityRemoved { id } => {
                self.by_actor.remove(id);
                self.action_kinds.remove(id);
            }
            _ => {}
        }
    }

    /// Takes the hits of one target of an area action, whose routine reaches its knockback stage
    /// once per target.
    fn take_hit(&mut self, actor_id: u32, target_id: u32) -> Option<Vec<(u32, u8)>> {
        let hits = &mut self.by_actor.get_mut(&actor_id)?.hits;
        let taken: Vec<_> = hits.extract_if(.., |(id, _)| *id == target_id).collect();
        if hits.is_empty() {
            self.by_actor.remove(&actor_id);
        }
        (!taken.is_empty()).then_some(taken)
    }
}

/// The actor that a target stage of `ev`'s routine acts on: the target of the stage's pass for an
/// area action, else the routine's own target, else the caster's [`ActionTarget`].
#[cfg(not(target_arch = "wasm32"))]
fn stage_action_target(
    ev: &SchedulerStageEvent,
    q_scheds: &Query<&ActiveSchedulers>,
    q_target: &Query<&ActionTarget>,
) -> Option<Entity> {
    match q_scheds.get(ev.actor) {
        Ok(scheds) if scheds.is_area_action(ev.identity.routine_instance) => ev.target,
        _ => ev.target.or_else(|| q_target.get(ev.actor).ok()?.0),
    }
}

/// Parks each `ViewerEvent::Knockbacks` on its attacker until the routine
/// stage consumes it.
#[cfg(not(target_arch = "wasm32"))]
pub fn collect_knockback_hits(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    mut pending: ResMut<PendingKnockbacks>,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    for ev in events.recent.iter().rev().take(new_count).rev() {
        pending.observe(ev);
    }
}

/// FFXI wire position of a snapshot entity; the self entity reads the self position.
fn knockback_position(snap: &kuluu_snapshot::SceneSnapshot, id: u32) -> Option<Vec3> {
    let pos = if snap.self_char_id == Some(id) {
        snap.drawn_self_pos().pos
    } else {
        snap.entities.iter().find(|e| e.id == id)?.pos
    };
    Some(Vec3::new(pos.x, pos.y, pos.z))
}

/// Whether `source` stands behind `host`, by `host`'s live heading. False without the
/// transforms or the heading.
#[cfg(not(target_arch = "wasm32"))]
fn source_is_behind(
    source: Entity,
    host: Entity,
    positions: &Query<&Transform>,
    q_kind: &Query<&kuluu_render_core::components::WorldEntity>,
    state: Option<&kuluu_render_core::snapshot::SceneState>,
    prediction: Option<&kuluu_render_actors::combat_stance::EntityPrediction>,
) -> bool {
    let (Ok(from), Ok(to), Ok(world), Some(state)) = (
        positions.get(source),
        positions.get(host),
        q_kind.get(host),
        state,
    ) else {
        return false;
    };
    live_actor_heading(state, prediction, world.id).is_some_and(|angle| {
        kuluu_render_actors::combat_stance::forward_from_rad(angle)
            .dot(from.translation - to.translation)
            <= 0.0
    })
}

/// The knockback level of a routine that runs with no action request
/// (docs/flare-lantern-target-clip-specs-implement-8d80-w6-20261223.json).
const NO_REQUEST_KNOCKBACK_LEVEL: u8 = 1;

/// The routine's knockback stage (ffxi-dat StageKind::Knockback, xim 0x5E /
/// 0xBF): every victim the 0x028 marked starts its [`KnockbackShove`] and plays the
/// knock-down that matches the side the attacker is on. The reference keeps the victim's
/// heading, the self player's included
/// (docs/knockback-self-heading-paired-observations-20261226.json). A routine with no action
/// request and no pending levels knocks its own target back at level 1.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_knockback_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    state: Res<kuluu_render_core::snapshot::SceneState>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    mut pending: ResMut<PendingKnockbacks>,
    q_kind: Query<&kuluu_render_core::components::WorldEntity>,
    q_roots: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderRoot>,
    mut q_render: Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    prediction: Option<Res<kuluu_render_actors::combat_stance::EntityPrediction>>,
    positions: Query<&Transform>,
    q_scheds: Query<&ActiveSchedulers>,
    q_target: Query<&ActionTarget>,
) {
    for ev in events.read() {
        if ev.stage.stage.kind != StageKind::Knockback {
            continue;
        }
        let Ok(caster) = q_kind.get(ev.actor) else {
            continue;
        };
        let area = q_scheds
            .get(ev.actor)
            .is_ok_and(|s| s.is_area_action(ev.identity.routine_instance));
        let without_request = q_scheds
            .get(ev.actor)
            .is_ok_and(|s| s.routine_without_action_request(ev.identity.routine_instance));
        // A routine with no action request has no levels of its own, and must not take those a
        // request parked on the same actor.
        let hits = if without_request {
            None
        } else if area {
            let target = ev.target.and_then(|target| q_kind.get(target).ok());
            target.and_then(|target| pending.take_hit(caster.id, target.id))
        } else {
            pending
                .by_actor
                .remove(&caster.id)
                .map(|parked| parked.hits)
        };
        let hits = match hits {
            Some(hits) => hits,
            None => {
                let target = without_request
                    .then(|| ev.target.or_else(|| q_target.get(ev.actor).ok()?.0))
                    .flatten()
                    .and_then(|target| q_kind.get(target).ok());
                let Some(target) = target else {
                    tracing::debug!(target: "combat", "KNOCKBACK stage caster={} no-pending-levels", caster.id);
                    continue;
                };
                vec![(target.id, NO_REQUEST_KNOCKBACK_LEVEL)]
            }
        };
        let snap = &state.snapshot;
        let Some(source) = knockback_position(snap, caster.id) else {
            continue;
        };
        for (target_id, level) in hits {
            let Some(target) = knockback_position(snap, target_id) else {
                continue;
            };
            let Some(shove) = KnockbackShove::new(ev.stage.stage.knockback, level, source, target)
            else {
                continue;
            };
            let Some(&wire) = tracked.by_id.get(&target_id) else {
                continue;
            };
            let Ok(root) = q_roots.get(wire) else {
                continue;
            };
            let Ok(mut actor) = q_render.get_mut(root.0) else {
                continue;
            };
            let behind = source_is_behind(
                ev.actor,
                wire,
                &positions,
                &q_kind,
                Some(&state),
                prediction.as_deref(),
            );
            // A reversed stage swaps the front and rear clips
            // (docs/knockback-event-door-trigger-map-static-research-20261202.md, dwfc.7.7).
            let rear = behind != ev.stage.stage.knockback.is_some_and(|k| k.reverse);
            tracing::debug!(target: "combat", "KNOCKBACK caster={} target={} level={} rear={}", caster.id, target_id, level, rear);
            actor.begin_knockback(shove, rear);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn self_knockback_travels(
    settings: &kuluu_render_core::input_feedback_settings::InputFeedbackSettings,
) -> bool {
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
    mut q_render: Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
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

/// Applies the 0xB9 stages of event routines: the routine's actor takes the camera or gives it up
/// (docs/event36-walk-gait-and-408s-camera-implement-084c-w218-20261224.json).
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_actor_camera_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_scheds: Query<&ActiveSchedulers>,
    mut tasks: ResMut<CutsceneCameraTasks>,
) {
    for ev in events.read() {
        if !q_scheds
            .get(ev.actor)
            .is_ok_and(|s| s.runs_event_cue(ev.identity.routine_instance))
        {
            continue;
        }
        switch_actor_camera(ev.stage.stage.kind, ev.actor, &mut tasks);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn switch_actor_camera(kind: StageKind, actor: Entity, tasks: &mut CutsceneCameraTasks) {
    match kind {
        StageKind::ActorCamera => tasks.take_actor_camera(actor),
        StageKind::ActorCameraRelease => tasks.release_actor_camera(actor),
        _ => {}
    }
}

/// Removes the routines named `key`, or all of them, for a stop cue.
#[cfg(not(target_arch = "wasm32"))]
fn stop_routines(
    scheds: &mut ActiveSchedulers,
    key: Option<[u8; 4]>,
    actor: Entity,
    camera_tasks: Option<&mut CutsceneCameraTasks>,
) {
    if let Some(tasks) = camera_tasks {
        switch_actor_camera_of_unrun_routines(scheds, key, actor, tasks);
    }
    match key {
        Some(name) => scheds.remove_routine_named(&name),
        None => scheds.stop_all(),
    }
}

/// Applies the camera switches that the event routines named `key`, or all of them, make at their
/// start, for the routines that have not run yet. A stop cue takes such a routine away before its
/// first tick when its file finished loading in the same update, but the script started it before
/// the stop, so its switch holds.
#[cfg(not(target_arch = "wasm32"))]
fn switch_actor_camera_of_unrun_routines(
    scheds: &ActiveSchedulers,
    key: Option<[u8; 4]>,
    actor: Entity,
    tasks: &mut CutsceneCameraTasks,
) {
    let unrun = scheds.routines.iter().filter(|r| {
        r.cutscene_motion_actor.is_some()
            && r.cursor == 0
            && r.elapsed == 0.0
            && key.is_none_or(|key| r.name == key)
    });
    for routine in unrun {
        for (index, timed) in routine.stages.iter().enumerate() {
            if timed.frame == 0 && routine.branches.stage_admitted(index) == Some(true) {
                switch_actor_camera(timed.stage.kind, actor, tasks);
            }
        }
    }
}

/// Integrates every running knockback on the routine clock and hands the
/// self actor's shove and lock to the walker, which adds SelfKnockback.pending
/// after zeroing the keys. Only the horizontal shove is handed over: the walker
/// owns the height.
#[cfg(not(target_arch = "wasm32"))]
pub fn tick_knockbacks(
    time: Res<Time>,
    state: Res<kuluu_render_core::snapshot::SceneState>,
    // Minimal harness apps (and any pre-settings boot frame) have no InputFeedbackSettings
    // resource; the field default means "knockback travels", which is what those
    // harnesses pin, so absence keeps current behaviour rather than panicking.
    settings: Option<Res<kuluu_render_core::input_feedback_settings::InputFeedbackSettings>>,
    mut self_kb: ResMut<kuluu_render_actors::ffxi_actor_render::SelfKnockback>,
    mut q_render: Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) {
    let elapsed_frames = time.delta_secs() * ROUTINE_FPS;
    let self_id = state.snapshot.self_char_id;
    let mut self_active = false;
    for mut actor in &mut q_render {
        if !actor.knockback_active() {
            continue;
        }
        let position = knockback_position(&state.snapshot, actor.world_id);
        let Some(shove) = actor.advance_knockback(position, elapsed_frames) else {
            continue;
        };
        if Some(actor.world_id) == self_id {
            // Retail+ Ignore_knockback_self: the flinch and movement lock
            // still play; only the travel is dropped. Absent settings = field default
            // (knockback travels).
            if settings.as_deref().is_none_or(self_knockback_travels) {
                self_kb.pending += shove.truncate();
            }
            self_active |= actor.knockback_active();
        }
    }
    if self_kb.active != self_active {
        self_kb.active = self_active;
    }
}

/// A fired 0xA9/0xAA stage spawns its drive-task, and retail's constructor reads the actor's angle
/// record at that instant (`FFXiMain.dll retail-2026-09` RVA 0x5FA64..0x5FA8B) rather than starting
/// from the authored value: a re-fired stage turns from wherever the last turn left the actor.
#[cfg(not(target_arch = "wasm32"))]
pub fn spawn_actor_rotation_drives(
    mut events: MessageReader<SchedulerStageEvent>,
    state: Res<kuluu_render_core::snapshot::SceneState>,
    // The harnesses that run the scheduler without the prediction pass have no sample to capture for
    // a remote; those drives are skipped, exactly as before this system existed.
    prediction: Option<Res<kuluu_render_actors::combat_stance::EntityPrediction>>,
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
            Ok(Some(mut held)) => held.drives_mut().push(drive),
            // Buffered like the scheduler inserts above: two stages firing at one entity without
            // drives yet merge into a single insert instead of overwriting each other.
            Ok(None) => pending_inserts.entry(ev.actor).or_default().push(drive),
            Err(_) => {}
        }
    }
    for (entity, drives) in std::mem::take(&mut *pending_inserts) {
        commands
            .entity(entity)
            .insert(ActorRotationDrives::new(drives));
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
    mut prediction: Option<ResMut<kuluu_render_actors::combat_stance::EntityPrediction>>,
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
/// [`kuluu_render_actors::rotation_drives::measured_turn`]; each firing re-stores the pair and buys one more companion
/// countdown, exactly as retail overwrites `actor+0x870`/`actor+0x874` while bumping its nesting counter.
#[cfg(not(target_arch = "wasm32"))]
pub fn queue_turns_from_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    state: Res<kuluu_render_core::snapshot::SceneState>,
    prediction: Option<Res<kuluu_render_actors::combat_stance::EntityPrediction>>,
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
/// (RVA 0xC66AF) and the turn-enable counter `[actor+0x86C] != 0` (RVA 0xC66BC). All four are modelled here: a
/// live HoldRotation blocks stepping (its kuluu stand-in is `orientation_hold_frames`), an in-flight
/// knock-back blocks it as [`ActorAirborne`], stage `0x7A` authors `[actor+0x7A4]` as
/// [`kuluu_render_actors::target_point_hold::HeldAtTarget`], and the enable counter is the companion list. Which of
/// this and the walker's facing update runs last each frame is unread in this build, as it is for ActorRotation.
#[cfg(not(target_arch = "wasm32"))]
pub fn step_pending_turns(
    time: Res<Time>,
    state: Res<kuluu_render_core::snapshot::SceneState>,
    mut prediction: Option<ResMut<kuluu_render_actors::combat_stance::EntityPrediction>>,
    mut q_turns: Query<(Entity, &WorldEntity, &mut PendingTurn)>,
    q_blocked: Query<
        (),
        Or<(
            With<ActorAirborne>,
            With<kuluu_render_actors::target_point_hold::HeldAtTarget>,
        )>,
    >,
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
        // In the air, or held at its target, an actor takes no step at all of the queued turn.
        if q_blocked.get(entity).is_ok() {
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
                sample.target_heading =
                    kuluu_render_actors::combat_stance::heading_byte_for_rad(stepped);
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
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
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
    state: Res<kuluu_render_core::snapshot::SceneState>,
    mut prediction: Option<ResMut<kuluu_render_actors::combat_stance::EntityPrediction>>,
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
        held.drives_mut()
            .retain(|drive| open.contains(&drive.stage()));
        if held.drives().is_empty() {
            commands.entity(entity).remove::<ActorRotationDrives>();
            continue;
        }
        let mut heading_rad = None;
        for drive in held.drives_mut() {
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
            sample.target_heading =
                kuluu_render_actors::combat_stance::heading_byte_for_rad(heading_rad);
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
    state: &kuluu_render_core::snapshot::SceneState,
    prediction: Option<&kuluu_render_actors::combat_stance::EntityPrediction>,
    id: u32,
) -> Option<f32> {
    if state.snapshot.self_char_id == Some(id) {
        return Some(kuluu_render_actors::combat_stance::heading_to_rad(
            state.snapshot.drawn_self_pos().heading,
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
        CATEGORY_ITEM_FINISH => Some(
            kuluu_render_actors::item_use_presentation::ItemUsePresentation::effect_file_id(
                animation?,
            ),
        ),
        CATEGORY_MAGIC_FINISH => ffxi_vocab::action_anim::spell_file_id(action_id, animation),
        CATEGORY_ABILITY_FINISH => ffxi_vocab::action_anim::ability_file_id(action_id, animation),
        // Mob skills (category 11) and pet skills (category 13) key the effect DAT by the
        // result's animation index on separate bases; that DAT's `main` plays the caster's own
        // sp?? clip.
        CATEGORY_MOB_SKILL_FINISH => Some(ffxi_vocab::action_anim::mob_skill_file_id(animation?)),
        CATEGORY_PET_SKILL_FINISH => Some(ffxi_vocab::action_anim::pet_skill_file_id(animation?)),
        // RangedFinish (2) carries no effect DAT: the shot is the actor's own `shlg`
        // routine ([`ranged::dispatch_ranged_action_started`]).
        _ => None,
    }
}

/// Rows of the FFXiMain.dll per-race weapon-skill table: row 0 plus HumeM=1..Galka=8. The pinned
/// reference loads no weapon-skill effect DAT for a skeleton actor whose race byte is 9 or more.
const WEAPON_SKILL_RACE_ROWS: u8 = 9;

/// The model looks whose weapon-skill row is the Elvaan one (race byte 3).
#[cfg(not(target_arch = "wasm32"))]
const ELVAAN_ROW_MODELS: std::ops::RangeInclusive<u16> = 0x213..=0x228;

/// The race byte a skeleton actor keys the weapon-skill table with, or `None` for an actor the
/// reference does not build as a skeleton actor.
///
/// An equipped look carries the race. For a model look the reference's entity update
/// stores 0, or 3 for the models in [`ELVAAN_ROW_MODELS`], whatever the model id.
/// Row 0 names the Hume male files, so a model 3007 Red Lotus Blade plays the Hume male effect.
/// Kuluu treats only equipped and plain model looks as skeleton actors; doors, transports and
/// the appearance variants take the shared non-skeleton base.
#[cfg(not(target_arch = "wasm32"))]
fn skeleton_race_byte(look: &kuluu_snapshot::EntityLook) -> Option<u8> {
    match look {
        kuluu_snapshot::EntityLook::Equipped { race, .. } => Some(*race),
        kuluu_snapshot::EntityLook::Standard { modelid } => {
            Some(if ELVAAN_ROW_MODELS.contains(modelid) {
                3
            } else {
                0
            })
        }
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
#[derive(Resource)]
pub(crate) struct ActionMainDllTask(bevy::tasks::Task<Option<Arc<ffxi_dat::main_dll::MainDll>>>);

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
// Offhand appearance classification is build-scoped. A non-Equipped look is the ordinary mob/NPC path, not a gap.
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
pub fn dispatch_action_started(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    q_look: Query<(
        &kuluu_render_core::components::LookComp,
        Option<&body_stage::BodyRace>,
    )>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    global: Option<Res<GlobalEffectDir>>,
    dll: Option<Res<ActionMainDll>>,
    mut cache: ResMut<ActionDatCache>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
    mut area_targets: Local<HashMap<u32, Vec<kuluu_snapshot::ActionTargetResult>>>,
    item_use: Option<Res<kuluu_render_actors::item_use_presentation::ItemUsePresentation>>,
    mut finish_targets: FinishTargets,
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
                area_targets.clear();
                continue;
            }
            kuluu_snapshot::ViewerEvent::EntityRemoved { id } => {
                cache.cancel_pending_item_actor(*id);
                continue;
            }
            kuluu_snapshot::ViewerEvent::ActionTargets { actor_id, targets } => {
                area_targets.insert(*actor_id, targets.clone());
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
            outcome,
            first_value,
            first_resolution,
            ..
        } = *ev
        else {
            continue;
        };
        let area = AreaRequest::new(
            action_kind,
            area_targets.remove(&actor_id).unwrap_or_default(),
        );
        if !kuluu_render_actors::item_use_presentation::ItemUsePresentation::admits(
            item_use.as_deref(),
            action_kind,
        ) {
            continue;
        }
        let Some(&actor_entity) = tracked.by_id.get(&actor_id) else {
            continue;
        };
        let target_entity = target_id.and_then(|id| tracked.by_id.get(&id).copied());
        let race = q_look
            .get(actor_entity)
            .ok()
            .and_then(|(look, race)| body_stage::action_race(&look.0, race));
        let executor = CompletionExecutor::for_action(action_kind, animation);
        let action_result = ActionResultFields {
            info: outcome.map(|(info, _, _)| u32::from(info)),
            param: first_value,
            resolution: first_resolution.map(u32::from),
            hit_distortion: outcome.map(|(_, hit_distortion, _)| hit_distortion),
            ..Default::default()
        };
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
                let targets = area.scene_targets(&tracked);
                let caster = (actor_id, actor_entity);
                let start = if area.lacks_a_target(target_id, &tracked) {
                    finish_targets.release(actor_id)
                } else {
                    finish_targets.admit(caster, target_entity, &targets, &q_scheds)
                };
                let actor_routines = actor_render_routines(actor_entity, &q_children, &q_render);
                apply_action_dispatch(
                    &parsed,
                    actor_routines,
                    global.as_deref(),
                    actor_entity,
                    target_entity,
                    executor,
                    action_result,
                    targets,
                    area.shortens_time,
                    finish_blocks_swings(action_kind),
                    start,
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
                    action_result,
                    area,
                    blocks_swings: finish_blocks_swings(action_kind),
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
    q_render: &'a Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) -> Option<&'a HashMap<ffxi_dat::datid::DatId, Scheduler>> {
    render_actor_of(entity, q_children, q_render).map(|actor| actor.routines())
}

#[cfg(not(target_arch = "wasm32"))]
fn render_actor_of<'a>(
    entity: Entity,
    q_children: &'a Query<&Children>,
    q_render: &'a Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) -> Option<&'a kuluu_render_actors::ffxi_actor_render::FfxiRenderActor> {
    q_children
        .get(entity)
        .ok()?
        .iter()
        .find_map(|child| q_render.get(child).ok())
}

/// The routines an s2c 0x038 key searches on the actor: its skeleton and motion files, plus the battle
/// files while engaged.
#[cfg(not(target_arch = "wasm32"))]
fn actor_server_routines<'a>(
    entity: Entity,
    q_children: &'a Query<&Children>,
    q_render: &'a Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) -> Option<&'a HashMap<ffxi_dat::datid::DatId, Scheduler>> {
    q_children
        .get(entity)
        .ok()?
        .iter()
        .find_map(|child| q_render.get(child).ok())
        .map(|actor| actor.server_routines())
}

/// The server id a cutscene cue's actor operand names: the local player resolves
/// against the entity table's self id (None until it is known), everything else
/// is already a literal.
#[cfg(not(target_arch = "wasm32"))]
pub fn cutscene_actor_server_id(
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
    q_render: &Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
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

/// Whether an actor's model class searches the global Scheduler tree (system DAT 0) after its
/// own routines. Standard and equipped models do: `FFXiMain.dll` 30261102_0 gives model class
/// 0x10331F40 slot +0x298 = 0x100CEE40, which searches the actor's resource tree and then
/// [0x1047E2D8]+0x40008. Look types 2..4 use 0x10330D58, 0x10331288 and 0x10331AA0 with
/// 0x10084C30, which searches only the actor's own resource root
/// (docs/s2c-038-routine-lookup-research-20261206.md). A missing look keeps the old
/// player-class fallback; an actor without a known look cannot be classified.
#[cfg(not(target_arch = "wasm32"))]
fn actor_searches_global(look: Option<&kuluu_snapshot::EntityLook>, is_pc: bool) -> bool {
    match look {
        Some(
            kuluu_snapshot::EntityLook::Standard { .. }
            | kuluu_snapshot::EntityLook::Equipped { .. },
        ) => true,
        Some(_) => false,
        None => is_pc,
    }
}

/// The routine lookup for a SCHEDULOR cue. The routine is in the actor's own tree first. An
/// actor whose model class searches the global tree (see [`actor_searches_global`]) then tries
/// the global Scheduler tree.
#[cfg(not(target_arch = "wasm32"))]
fn cutscene_motion_lookup<'a>(
    own: Option<&'a HashMap<ffxi_dat::datid::DatId, Scheduler>>,
    global: Option<&'a [Scheduler]>,
) -> RoutineLookup<'a> {
    let mut lookup = RoutineLookup::new();
    if let Some(own) = own {
        lookup = lookup.with_actor(own);
    }
    if let Some(global) = global {
        lookup = lookup.with_dat(global);
    }
    lookup
}

/// The routine an actor owns under the `key` of a LOADEXTSCHEDULER cue. Its sub-routines may come
/// from the global tree: the cast routine `cabk` of a race holds the pose, and the global tree
/// holds the light around the caster (zone 238 event 884).
#[cfg(not(target_arch = "wasm32"))]
fn owned_ext_routine(
    own: &HashMap<ffxi_dat::datid::DatId, Scheduler>,
    global: Option<&[Scheduler]>,
    key: &[u8; 4],
) -> Option<ActiveScheduler> {
    cutscene_motion_lookup(Some(own), None).get(key)?;
    ActiveScheduler::from_routine(&cutscene_motion_lookup(Some(own), global), key)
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
    events: Res<kuluu_render_core::snapshot::EventLog>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    table: Res<kuluu_render_core::entity_table::EntityTable>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    mut cache: ResMut<ActionDatCache>,
    global: Option<Res<GlobalEffectDir>>,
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
        let cue = match *ev {
            kuluu_snapshot::ViewerEvent::Cutscene { cue } => cue,
            kuluu_snapshot::ViewerEvent::CutsceneEnded
            | kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
            | kuluu_snapshot::ViewerEvent::Disconnected { .. } => {
                cache.end_event_cameras();
                continue;
            }
            _ => continue,
        };
        let resolve = |a: kuluu_snapshot::CutsceneActor| -> Option<u32> {
            cutscene_actor_server_id(self_id, a)
        };
        let searches_global = |actor_id: u32| {
            let record = table.get(actor_id);
            actor_searches_global(
                record.and_then(|r| r.entity.look.as_ref()),
                record.is_some_and(|r| r.entity.kind == kuluu_snapshot::EntityKind::Pc),
            )
        };
        let global_for = |actor_id: u32| {
            let global = global.as_deref().map(|g| g.schedulers.as_slice());
            global.filter(|_| searches_global(actor_id))
        };
        match cue {
            // `zone_doors` starts a door's routine from the map's door directories and reports it.
            CutsceneCue::ActorMotion { actor, .. }
                if resolve(actor).is_some_and(|id| is_door_actor(&table, id)) => {}
            // The SCHEDULOR cue (ffxi-event/src/cue.rs): the routine is in the actor's own
            // model DAT, then in the global Scheduler tree when the actor's model class
            // searches it (docs/s2c-038-routine-lookup-research-20261206.md). A model that is
            // still loading holds no own routines; a class without the global search then drops
            // the cue and never plays it late
            // (docs/routine-start-unready-actor-static-read-implement-084c-w826-20261227.json).
            // Every path that cannot start it reports done immediately: the session's pending
            // hold must not wait for a finish that does not come.
            CutsceneCue::ActorMotion {
                actor,
                partner,
                key,
            } => {
                let (Some(actor_id), Some(partner_id)) = (resolve(actor), resolve(partner)) else {
                    motion_done.write(CutsceneMotionDone { actor, key });
                    continue;
                };
                // The reference starts nothing unless both actors are present, and does not try
                // again later.
                let (Some(&actor_entity), Some(&partner_entity)) =
                    (tracked.by_id.get(&actor_id), tracked.by_id.get(&partner_id))
                else {
                    motion_done.write(CutsceneMotionDone { actor, key });
                    continue;
                };
                let own = actor_render_routines(actor_entity, &q_children, &q_render);
                if own.is_none() && !searches_global(actor_id) {
                    motion_done.write(CutsceneMotionDone { actor, key });
                    continue;
                }
                let lookup = cutscene_motion_lookup(own, global_for(actor_id));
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
                active.event_hidden_at_start =
                    Some(starts_event_hidden(&table, actor_id, partner_id));
                let target_entity = Some(partner_entity);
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
                let event_hidden_at_start = starts_event_hidden(&table, actor_id, target_id);
                cache.defer(
                    dat_id,
                    PendingActionDispatch::Routine {
                        actor_id,
                        target_id,
                        routine: tag,
                        duration,
                        cutscene_actor: Some(actor),
                        fit_motion: false,
                        motion_key: None,
                        no_action_request: false,
                        event_hidden_at_start: Some(event_hidden_at_start),
                        waist_file: None,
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
                    .and_then(|own| owned_ext_routine(own, global_for(actor_id), &key));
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
                        active.event_hidden_at_start =
                            Some(starts_event_hidden(&table, actor_id, target_id));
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
                            "ext scheduler cue with no motion resource: the actor owns no routine under the key"
                        );
                    }
                    (None, Some(ExtSchedulerMotion::Event(file_id))) => {
                        tracing::debug!(
                            target: "kuluu_render::scheduler_runtime",
                            file_id,
                            key = %fourcc(key),
                            "cutscene motion from event motion resource"
                        );
                        let event_hidden_at_start =
                            starts_event_hidden(&table, actor_id, target_id);
                        cache.defer(
                            file_id,
                            PendingActionDispatch::Routine {
                                actor_id,
                                target_id,
                                routine: key,
                                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                                cutscene_actor: Some(actor),
                                fit_motion: false,
                                motion_key: None,
                                no_action_request: false,
                                event_hidden_at_start: Some(event_hidden_at_start),
                                waist_file: None,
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
                                flinch: true,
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
                let event_hidden_at_start = starts_event_hidden(&table, actor_id, target_id);
                cache.defer(
                    file_id,
                    PendingActionDispatch::Routine {
                        actor_id,
                        target_id,
                        routine: key,
                        duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                        cutscene_actor: Some(actor),
                        fit_motion: false,
                        motion_key: None,
                        no_action_request: false,
                        event_hidden_at_start: Some(event_hidden_at_start),
                        waist_file: None,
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

#[cfg(not(target_arch = "wasm32"))]
/// Hides `entity` while the event hide flag applies, and otherwise leaves Visibility to culling
/// and the entity sync (scene.rs apply_invis_flag_system). The next frame then draws it when in
/// range and not server-invisible, so an out-of-range or buried actor is not force-shown.
fn apply_cutscene_hidden(
    commands: &mut Commands,
    q_vis: &mut Query<&mut Visibility, With<WorldEntity>>,
    state: &CutsceneActorState,
    entity: Entity,
    id: u32,
) {
    if state.is_hidden(id) {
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
fn register_event_model_hidden(app: &mut App) {
    app.add_systems(
        Update,
        record_event_model_hidden
            .after(kuluu_render_actors::scene::sync_entities_system)
            .before(apply_cutscene_actor_cues),
    );
}

/// Whether the actor state byte +0xb2 bit 0x2 is set for this record: the running event hides
/// the actor, or it is a `CUTSCENE_ONLY` spawn no event has shown yet.
#[cfg(not(target_arch = "wasm32"))]
fn event_hidden_in_table(table: &kuluu_render_core::entity_table::EntityTable, id: u32) -> bool {
    table.get(id).is_some_and(|record| {
        record.event_shown() == Some(false)
            || (record.entity.status == kuluu_snapshot::status_type::CUTSCENE_ONLY
                && !record.is_revealed())
    })
}

/// Whether the running event hides either actor of a routine that it starts.
#[cfg(not(target_arch = "wasm32"))]
pub fn starts_event_hidden(
    table: &kuluu_render_core::entity_table::EntityTable,
    actor_id: u32,
    partner_id: u32,
) -> bool {
    event_hidden_in_table(table, actor_id) || event_hidden_in_table(table, partner_id)
}

/// Whether the record is a door, whose routines are in the map and not in a model of its own.
#[cfg(not(target_arch = "wasm32"))]
pub fn is_door_actor(table: &kuluu_render_core::entity_table::EntityTable, id: u32) -> bool {
    table.get(id).is_some_and(|record| {
        matches!(
            record.entity.look,
            Some(kuluu_snapshot::EntityLook::Door { .. })
        )
    })
}

#[cfg(not(target_arch = "wasm32"))]
/// Records [`EventModelHidden`] from the entity table before the frame's event cues apply. The
/// reference's event pass reads the actor hidden bit (+0xb2 bit 0x2) before the same frame's
/// model update applies a 0x4E show, so a show cue reaches the effect gate on the next frame
/// (docs/event-haze-start-page-paired-implement-084c-w744-20261226.json).
pub fn record_event_model_hidden(
    table: Res<kuluu_render_core::entity_table::EntityTable>,
    mut q: Query<(
        Entity,
        &kuluu_render_core::components::WorldEntity,
        Has<EventModelHidden>,
    )>,
    mut commands: Commands,
) {
    for (entity, world, marked) in &mut q {
        let hidden = event_hidden_in_table(&table, world.id);
        if hidden != marked {
            if hidden {
                commands.entity(entity).insert(EventModelHidden);
            } else {
                commands.entity(entity).remove::<EventModelHidden>();
            }
            tracing::debug!(
                target: "kuluu_render::scheduler_runtime",
                id = world.id,
                hidden,
                "event model hidden"
            );
        }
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
/// `kuluu_render_core::coords::heading_to_quat` and `event_heading_to_quat`: a rotation of
/// `-theta` about Y sends +X to `(cos theta, 0, sin theta)`
/// (combat_stance::heading_forward), so the yaw is the negated atan2.
pub(crate) fn look_at_rotation(dx: f32, dz: f32) -> Quat {
    Quat::from_rotation_y(-dz.atan2(dx))
}

/// Whether the server's 0x00E Flags0 bit 15 latch is set on actor `id` in `snapshot`.
#[cfg(not(target_arch = "wasm32"))]
fn server_height_held(snapshot: &kuluu_snapshot::SceneSnapshot, id: u32) -> bool {
    snapshot
        .entities
        .iter()
        .find(|entity| entity.id == id)
        .and_then(|entity| entity.position_update)
        .is_some_and(|update| update.keeps_server_height)
}

/// Where an event placement leaves a non-player actor. Placement and walk-step opcodes
/// (0x1F, 0x31, 0x36, 0x37, 0xBA) snap the height to the floor a remote-actor ground query
/// finds at the new position, starting from the placed height. The 0x33 floor-snap hold
/// keeps the placed height, and so does a query that finds no floor. So does the server's
/// 0x00E Flags0 bit 15 latch (`server_height_held`): the reference copies it to the actor
/// record and event walks then skip the ground snap, as on Mog Garden event 2045. The
/// hold term at record word +0x128 bit 0x4000 never set in that trace; its source is unknown.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn event_placed_translation(
    collision: Option<&kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>,
    window: kuluu_render_gfx::dat_mzb::RemoteGroundWindow,
    flags: kuluu_snapshot::EventActorFlags,
    server_height_held: bool,
    placed: Vec3,
) -> Vec3 {
    let floor = collision
        .filter(|_| !flags.floor_snap_hold && !server_height_held)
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
                .and_then(|(p, s)| p.held_for_pose(&s.drawn_self_pos()))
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

/// Gives the actor's model the idle motion of 0x5E or 0x6B; an actor with no model takes nothing.
/// The local player takes it too: at the scene change after its wave, zone 261 event 36 returns the
/// player to idl0 with this cue.
#[cfg(not(target_arch = "wasm32"))]
fn apply_idle_motion_cue(
    tracked: &kuluu_render_actors::scene::TrackedEntities,
    q_children: &Query<&Children>,
    q_actors: &mut Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    self_id: Option<u32>,
    actor: kuluu_snapshot::CutsceneActor,
    key: [u8; 4],
) {
    let Some(id) = cutscene_actor_server_id(self_id, actor) else {
        return;
    };
    let Some(&entity) = tracked.by_id.get(&id) else {
        return;
    };
    for &child in q_children.get(entity).into_iter().flatten() {
        if let Ok(mut render) = q_actors.get_mut(child) {
            render.set_event_idle_motion(key);
        }
    }
    tracing::debug!(
        target: "kuluu_render::scheduler_runtime",
        id,
        key = %fourcc(key),
        "cutscene actor idle motion"
    );
}

/// Applies one 0xAE write. The reference writes only while the named slot holds that actor, and
/// a follow only while the leader exists too.
#[cfg(not(target_arch = "wasm32"))]
fn apply_actor_event_field(
    commands: &mut Commands,
    state: &mut CutsceneActorState,
    tracked: &kuluu_render_actors::scene::TrackedEntities,
    self_id: Option<u32>,
    actor: kuluu_snapshot::CutsceneActor,
    change: ActorFieldChange,
) {
    let Some(id) = cutscene_actor_server_id(self_id, actor) else {
        return;
    };
    match change {
        ActorFieldChange::Rotation(axes) => state.turn_model(id, axes),
        ActorFieldChange::ResetRotation => state.reset_model_turn(id),
        _ => {}
    }
    let Some(&entity) = tracked.by_id.get(&id) else {
        return;
    };
    let leader = match change {
        ActorFieldChange::Follow(leader) => {
            let Some(leader) = cutscene_actor_server_id(self_id, leader)
                .filter(|leader| tracked.by_id.contains_key(leader))
            else {
                return;
            };
            Some(leader)
        }
        _ => None,
    };
    commands
        .entity(entity)
        .entry::<EventActorFields>()
        .or_default()
        .and_modify(move |mut fields| match change {
            ActorFieldChange::NameColour(colour) => fields.name_colour = colour,
            ActorFieldChange::ResetNameColour => {
                fields.name_colour = kuluu_snapshot::DEFAULT_EVENT_NAME_COLOUR
            }
            ActorFieldChange::MotionTag(tag) => fields.motion_tag = Some(tag),
            ActorFieldChange::Word20c(word) => fields.word_20c = word,
            ActorFieldChange::LightAreaHeld(held) => fields.light_area_held = held,
            ActorFieldChange::Follow(_) | ActorFieldChange::Unfollow => fields.leader = leader,
            ActorFieldChange::Rotation(axes) => {
                for (held, axis) in fields.rotation.iter_mut().zip(axes) {
                    *held = axis.unwrap_or(*held);
                }
            }
            ActorFieldChange::ResetRotation => fields.rotation = [0; 3],
        });
}

/// Turns each drawn model by its 0xD8 rotation. A model can load after the write.
#[cfg(not(target_arch = "wasm32"))]
pub fn apply_event_actor_rotation(
    actors: Query<(&EventActorFields, &Children)>,
    mut models: Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) {
    for (fields, children) in &actors {
        let rotation = event_model_rotation(fields.rotation);
        for &child in children {
            if let Ok(mut model) = models.get_mut(child) {
                if model.event_rotation() != rotation {
                    model.set_event_rotation(rotation);
                }
            }
        }
    }
}

/// The rotation 0xD8 operands name, in the engine's own axes, which the skeleton is posed in.
/// The reference turns operand `n` by `n * 6.283 / 4096` radians. The order in which the
/// three axes compose is not observed.
#[cfg(not(target_arch = "wasm32"))]
pub fn event_model_rotation(operands: [i32; 3]) -> Quat {
    let [x, y, z] = operands.map(|n| n as f32 * EVENT_ROTATION_TURN_RADIANS / 4096.0);
    Quat::from_euler(EulerRot::XYZ, x, y, z)
}

/// The turn the reference's 0xD8 handler scales by, which is short of 2 pi.
#[allow(clippy::approx_constant)]
pub const EVENT_ROTATION_TURN_RADIANS: f32 = 6.283;

/// Gives each actor the light area of its floor again, as the reference event end does.
#[cfg(not(target_arch = "wasm32"))]
fn clear_event_light_areas(world: &mut World) {
    let mut actors = world.query::<&mut EventActorFields>();
    for mut fields in actors.iter_mut(world) {
        fields.light_area_held = false;
        fields.word_20c = 0;
    }
}

/// Clears the leader link of an actor whose leader despawned.
#[cfg(not(target_arch = "wasm32"))]
pub fn drop_despawned_event_leaders(
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    mut followers: Query<&mut EventActorFields>,
) {
    for mut fields in &mut followers {
        if fields
            .leader
            .is_some_and(|leader| !tracked.by_id.contains_key(&leader))
        {
            fields.leader = None;
        }
    }
}

/// Records the animation speed or the event status that `cue` gives actor `id`.
#[cfg(not(target_arch = "wasm32"))]
fn apply_actor_pose_cue(state: &mut CutsceneActorState, id: u32, cue: CutsceneCue) {
    match cue {
        CutsceneCue::ActorAnimationSpeed { speed, .. } => {
            state.set_animation_speed(id, speed as f32 * EVENT_ANIMATION_SPEED_SCALE);
        }
        CutsceneCue::Mount { status_event, .. } => state.set_event_status(id, status_event),
        _ => {}
    }
}

/// Gives the actor of a 0x39 facing or a 0x4B yaw its heading: the facing at once, the yaw by the
/// ease of [`event_turn`]. The local player is left to `crate::cutscene_self_placement`.
#[cfg(not(target_arch = "wasm32"))]
fn apply_heading_cue(
    state: &mut CutsceneActorState,
    tracked: &kuluu_render_actors::scene::TrackedEntities,
    q_xform: &mut Query<&mut Transform, With<WorldEntity>>,
    mut turns: Option<&mut event_turn::EventActorTurns>,
    snapshot: Option<&kuluu_snapshot::SceneSnapshot>,
    self_id: Option<u32>,
    cue: CutsceneCue,
) {
    let (actor, heading, eased) = match cue {
        CutsceneCue::ActorFace { actor, heading } => (actor, heading, false),
        CutsceneCue::ActorTurn { actor, heading } => (actor, heading, true),
        _ => return,
    };
    let named = cutscene_actor_server_id(self_id, actor);
    if eased {
        event_turn::await_turn(turns.as_deref_mut(), actor, named);
    }
    let Some(id) = named.filter(|id| Some(*id) != self_id) else {
        return;
    };
    state.turn_model(id, [None, Some(heading), None]);
    let Some(&entity) = tracked.by_id.get(&id) else {
        return;
    };
    let Ok(mut t) = q_xform.get_mut(entity) else {
        return;
    };
    let rotation = event_heading_to_quat(heading);
    if eased {
        event_turn::look(turns, snapshot, id, &mut t, rotation, true);
    } else {
        t.rotation = rotation;
    }
    state.touch(id);
    tracing::debug!(
        target: "kuluu_render::scheduler_runtime",
        id,
        heading,
        eased,
        "cutscene actor face"
    );
}

/// Turns actor `id` toward `target_id` from where both are drawn; `aim` gives the point to face
/// from the target's drawn or walked-to place. `turn_step` false eases an NPC there without its
/// turn step.
#[cfg(not(target_arch = "wasm32"))]
fn apply_look_at_cue(
    state: &mut CutsceneActorState,
    tracked: &kuluu_render_actors::scene::TrackedEntities,
    q_xform: &mut Query<&mut Transform, With<WorldEntity>>,
    turns: Option<&mut event_turn::EventActorTurns>,
    snapshot: Option<&kuluu_snapshot::SceneSnapshot>,
    aim: impl Fn(u32, Vec3) -> Vec3,
    (id, target_id, turn_step): (u32, u32, bool),
) {
    let (Some(&entity), Some(&target_entity)) =
        (tracked.by_id.get(&id), tracked.by_id.get(&target_id))
    else {
        return;
    };
    // The look-at yaw inverts scene.rs's travel-heading formula, and the caller keeps one
    // exclusive Transform query (a second shared one trips B0001), so both positions are read
    // via .get() before the write.
    let (Ok(from), Ok(to)) = (q_xform.get(entity), q_xform.get(target_entity)) else {
        return;
    };
    let scripted = |id, drawn| state.walks().goal(id).unwrap_or(drawn);
    let from = scripted(id, from.translation);
    let to = aim(target_id, scripted(target_id, to.translation));
    let dx = to.x - from.x;
    let dz = to.z - from.z;
    if dx.abs() <= f32::EPSILON && dz.abs() <= f32::EPSILON {
        return;
    }
    if let Ok(mut t) = q_xform.get_mut(entity) {
        let rotation = look_at_rotation(dx, dz);
        event_turn::look(turns, snapshot, id, &mut t, rotation, turn_step);
        state.touch(id);
        tracing::debug!(
            target: "kuluu_render::scheduler_runtime",
            id,
            target_id,
            "cutscene actor look-at"
        );
    }
}

// The five client-side actor cues (research/XiEvents/OpCodes/0x001F.md, 0x0037.md, 0x0039.md,
// 0x004A.md, 0x005E.md): the event script's NPC choreography. Every write is client-side
// transform state scoped to the running cutscene. At event end each actor uses its snapshot pose.
#[cfg(not(target_arch = "wasm32"))]
pub fn apply_cutscene_actor_cues(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    mut table: ResMut<kuluu_render_core::entity_table::EntityTable>,
    mut state: ResMut<CutsceneActorState>,
    mut q_xform: Query<&mut Transform, With<WorldEntity>>,
    mut q_vis: Query<&mut Visibility, With<WorldEntity>>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    q_children: Query<&Children>,
    mut q_actors: Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
    collision: Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    self_placement: Option<Res<crate::cutscene_self_placement::CutsceneSelfPlacement>>,
    mut camera_tasks: Option<ResMut<CutsceneCameraTasks>>,
    mut event_turns: Option<ResMut<event_turn::EventActorTurns>>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    let self_id = table.self_id();
    let snapshot = scene.as_ref().map(|scene| &scene.snapshot);
    let window =
        kuluu_render_gfx::dat_mzb::RemoteGroundWindow::for_zone(snapshot.and_then(|s| s.zone_id));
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
        let held = snapshot.is_some_and(|s| server_height_held(s, id));
        event_placed_translation(
            collision.as_deref(),
            window,
            flags,
            held,
            event_to_world(x, y, z),
        )
    };
    let mut self_target = SelfLookTarget::new(self_placement.as_deref(), snapshot);
    for ev in events.recent.iter().rev().take(new_count).rev() {
        if matches!(ev, kuluu_snapshot::ViewerEvent::CutsceneEnded) {
            commands.queue(clear_event_light_areas);
        }
        event_turn::observe(event_turns.as_deref_mut(), ev);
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
                    state.set_spatial_walk(id, spatial);
                    npc_turn::stop_turn_routines(&tracked, &mut q_scheds, id);
                    tracing::debug!(
                        target: "kuluu_render::scheduler_runtime",
                        id,
                        speed,
                        "cutscene actor move request"
                    );
                }
            }
            CutsceneCue::ActorAnimationSpeed { actor, .. }
            | CutsceneCue::Mount { target: actor, .. } => {
                if let Some(id) = moved(actor) {
                    apply_actor_pose_cue(&mut state, id, cue);
                }
            }
            // The local player is included: its model variant is drawn like any other actor's.
            CutsceneCue::ActorFlag { target, flag, set } => {
                if let Some(id) = cutscene_actor_server_id(self_id, target) {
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
                // The event VM grounds an 0x5A spatial walk itself, so its steps keep their height.
                let translation = if state.is_spatial_walk(id) {
                    event_to_world(x, y, z)
                } else {
                    placed(&state, id, x, y, z)
                };
                state.place_model(id, translation, heading);
                let Some(&entity) = tracked.by_id.get(&id) else {
                    continue;
                };
                if let Ok(mut t) = q_xform.get_mut(entity) {
                    state.walks_mut().step(id, t.translation, translation);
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
                let translation = placed(&state, id, x, y, z);
                state.place_model(id, translation, heading);
                let Some(&entity) = tracked.by_id.get(&id) else {
                    continue;
                };
                if let Ok(mut t) = q_xform.get_mut(entity) {
                    t.translation = translation;
                    t.rotation = event_heading_to_quat(heading);
                    state.touch(id);
                    state.walks_mut().place(id, translation);
                    state.record_placement(id);
                    tracing::debug!(
                        target: "kuluu_render::scheduler_runtime",
                        id,
                        heading,
                        "cutscene actor place"
                    );
                }
            }
            CutsceneCue::ActorFace { .. } | CutsceneCue::ActorTurn { .. } => apply_heading_cue(
                &mut state,
                &tracked,
                &mut q_xform,
                event_turns.as_deref_mut(),
                snapshot,
                self_id,
                cue,
            ),
            CutsceneCue::ActorLookAt {
                actor,
                target,
                turn_step,
            } => {
                let named = cutscene_actor_server_id(self_id, actor);
                event_turn::await_turn(event_turns.as_deref_mut(), actor, named);
                let Some(id) = moved(actor) else {
                    continue;
                };
                let Some(target_id) = cutscene_actor_server_id(self_id, target) else {
                    continue;
                };
                apply_look_at_cue(
                    &mut state,
                    &tracked,
                    &mut q_xform,
                    event_turns.as_deref_mut(),
                    snapshot,
                    |target, drawn| self_target.aim(target, self_id, drawn),
                    (id, target_id, turn_step),
                );
            }
            CutsceneCue::ActorEventField { actor, change } => {
                apply_actor_event_field(
                    &mut commands,
                    &mut state,
                    &tracked,
                    self_id,
                    actor,
                    change,
                );
            }
            CutsceneCue::ActorStopAction { actor, key } => {
                let Some(id) = cutscene_actor_server_id(self_id, actor) else {
                    continue;
                };
                let Some(&entity) = tracked.by_id.get(&id) else {
                    continue;
                };
                let queue_now_empty = if let Ok(mut scheds) = q_scheds.get_mut(entity) {
                    stop_routines(&mut scheds, key, entity, camera_tasks.as_deref_mut());
                    scheds.is_empty()
                } else {
                    false
                };
                // The killed routine's Motion stage owns the caster's pose
                // (the gate guard's Signet arm-raise, research/XiEvents/OpCodes/0x0073.md):
                // dropping the queue entry leaves the held action, so release it on the
                // render actor and let the pose path fall back to idle.
                if let Ok(children) = q_children.get(entity) {
                    for &child in children {
                        if let Ok(mut render) = q_actors.get_mut(child) {
                            render.stop_cutscene_action(key);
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
            CutsceneCue::ActorIdleMotion { actor, key } => {
                apply_idle_motion_cue(&tracked, &q_children, &mut q_actors, self_id, actor, key);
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
                commands.entity(entity).insert(
                    kuluu_render_actors::ffxi_actor_render::CutsceneTranspar::new(
                        (end_alpha as f32 / TRANSPAR_OPAQUE).clamp(0.0, 1.0),
                        (duration_frames as f32).max(1.0) / 60.0,
                    ),
                );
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

/// The routine the caster's cast-start effects were flattened from, held until the server's finish or
/// interrupt stops the generators it spawned. The caster's pose does not end it: a caster who moves
/// drops the pose at once, while the reference keeps the casting particles until the interrupt
/// arrives (docs/cast-effect-interrupt-census-implement-b978-w65-20261223.json).
#[derive(Component, Debug, Clone, Copy)]
pub struct CastRoutine {
    pub routine: [u8; 4],
}

/// The `ca??` FourCC a monster's readying (category 7) started, held until the finish or the next
/// ready stops it. FFXiMain.dll 30261102_0 keeps one such FourCC per actor (actor+0xA0, stored by
/// VA 0x10085450).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadyRoutine(pub [u8; 4]);

/// What one readying event plays, in order, and the FourCC it leaves stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReadyRoutinePlan {
    routines: [Option<[u8; 4]>; 2],
    store: Option<[u8; 4]>,
}

/// `start` is the category 7 FourCC, or `None` for a finish.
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

/// Whether an action of this category ends the actor's stored ready. FFXiMain.dll 30261102_0 sends
/// every finish category to one actor method, whose effect-load callback clears the FourCC and
/// plays its stop. The melee and ranged results take another method and keep the ready. A mob
/// skill the server cancels as out of range arrives as a magic finish.
#[cfg(not(target_arch = "wasm32"))]
fn finishes_a_ready(action_kind: u8) -> bool {
    use ffxi_proto::melee::{
        CATEGORY_ABILITY_FINISH, CATEGORY_DANCE_FINISH, CATEGORY_ITEM_FINISH,
        CATEGORY_MAGIC_FINISH, CATEGORY_MOB_SKILL_FINISH, CATEGORY_PET_SKILL_FINISH,
        CATEGORY_RUN_FINISH, CATEGORY_SKILL_FINISH,
    };
    matches!(
        action_kind,
        CATEGORY_SKILL_FINISH
            | CATEGORY_MAGIC_FINISH
            | CATEGORY_ITEM_FINISH
            | CATEGORY_ABILITY_FINISH
            | CATEGORY_MOB_SKILL_FINISH
            | CATEGORY_PET_SKILL_FINISH
            | CATEGORY_DANCE_FINISH
            | CATEGORY_RUN_FINISH
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn stop_generator_sound(
    stops: &mut Option<ResMut<Messages<crate::audio::SfxStop>>>,
    owner: Entity,
    generator: [u8; 4],
    target: Option<Entity>,
) {
    if let Some(stops) = stops.as_mut() {
        stops.write(crate::audio::SfxStop(crate::audio::SfxSource {
            owner,
            generator,
            target,
        }));
    }
}

/// Ends the voices that the cast stop `st??` or interrupt `sp??` routine `stop` of `actor`
/// dampens. Kuluu plays neither routine for a spell.
#[cfg(not(target_arch = "wasm32"))]
fn stop_cast_sounds(
    actor: Entity,
    stop: [u8; 4],
    q_children: &Query<&Children>,
    q_render: &Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    global: Option<&GlobalEffectDir>,
    sound_stops: &mut Option<ResMut<Messages<crate::audio::SfxStop>>>,
) {
    let Some(actor_routines) = actor_render_routines(actor, q_children, q_render) else {
        return;
    };
    let mut lookup = RoutineLookup::new().with_actor(actor_routines);
    if let Some(g) = global {
        lookup = lookup.with_dat(&g.schedulers);
    }
    let Some(active) = ActiveScheduler::effects_only(&lookup, &stop) else {
        return;
    };
    for timed in &active.stages {
        if timed.stage.kind == StageKind::ParticleDampen {
            // A cast routine runs with its actor as caster and target.
            stop_generator_sound(sound_stops, actor, timed.stage.id, Some(actor));
        }
    }
}

/// The stop routine the reference runs for a stored cast routine `ca??`: `st??`.
#[cfg(not(target_arch = "wasm32"))]
fn cast_stop_routine(cast: [u8; 4]) -> Option<[u8; 4]> {
    let [c, a, school @ ..] = cast;
    ([c, a] == *b"ca").then(|| [b's', b't', school[0], school[1]])
}

/// Ends a cast routine: drops its pending stages, so none spawns a generator afterwards, and stops
/// the generators it spawned. The charge routine the cast named runs as its own entry; the reference
/// interrupt `spge` fades the glow that a Geomancer's `lc10` started.
#[cfg(not(target_arch = "wasm32"))]
fn end_cast_routine(
    actor: Entity,
    routine: [u8; 4],
    q_children: &Query<&Children>,
    q_render: &Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    sim: &mut crate::particle_sim::ParticleSimulator,
    commands: &mut Commands,
) {
    let charge = q_children
        .get(actor)
        .ok()
        .and_then(|children| children.iter().find_map(|c| q_render.get(c).ok()))
        .and_then(|a| a.equipment_routine_of(ffxi_dat::datid::DatId::from_name(&routine)));
    for name in [Some(routine), charge.map(|c| c.0)].into_iter().flatten() {
        sim.stop_routine(actor, name);
        commands
            .entity(actor)
            .entry::<ActiveSchedulers>()
            .and_modify(move |mut scheds| scheds.remove_routine_named(&name));
    }
    commands.entity(actor).remove::<CastRoutine>();
}

// research/xim Actor.kt startCasting — a cast start runs the caster's full `ca<suffix>` model routine
// (the `ner1` aura, its sounds, its sub-routines). Only the magic-start category, a skill
// readying (category 7) and every finish category (`finishes_a_ready`) are routed here: the
// melee `ati0` routine carries its own
// sub-routines and would change every auto-attack swing.
//
// A readying (category 7) plays its cmd_arg routine the way FFXiMain.dll 30261102_0 does (start case
// VA 0x1009E5A8): the actor's own DATs first, then the global effect directory. A monster's `cate`
// reaches the global `nerm` ready sparks that way. A `ca??` start first stops a still-stored ready;
// an `sp??` interrupt plays its own routine (`spte` stops the sparks) and leaves the stored FourCC;
// a finish plays the stop routine and clears it (`finishes_a_ready`). Item and ability starts
// (9, 10) share that reference path but are not routed here yet. The ranged start (12) runs from
// [`ranged::dispatch_ranged_action_started`].
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_cast_routine_started(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    global: Option<Res<GlobalEffectDir>>,
    q_cast: Query<&CastRoutine>,
    q_ready: Query<&ReadyRoutine>,
    mut sim: ResMut<crate::particle_sim::ParticleSimulator>,
    mut spell_suffix: ResMut<kuluu_render_actors::ffxi_actor_render::SpellSuffixCache>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    actor_root: Res<kuluu_render_actors::ffxi_actor_render::ActorDatRoot>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
    mut sound_stops: Option<ResMut<Messages<crate::audio::SfxStop>>>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    // A quick cast starts and finishes in one batch, before the CastRoutine insert lands.
    let mut started_now: HashMap<Entity, [u8; 4]> = HashMap::new();
    // The same holds for a ready and its ReadyRoutine insert.
    let mut ready_now: HashMap<Entity, Option<[u8; 4]>> = HashMap::new();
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
        use ffxi_proto::melee::{CATEGORY_MAGIC_FINISH, CATEGORY_SKILL_START};
        let routed = matches!(
            action_kind,
            kuluu_render_actors::ffxi_actor_render::MAGIC_START_CATEGORY | CATEGORY_SKILL_START
        ) || finishes_a_ready(action_kind);
        if !routed {
            continue;
        }
        let Some(&actor_entity) = tracked.by_id.get(&actor_id) else {
            continue;
        };
        if action_kind == CATEGORY_SKILL_START || finishes_a_ready(action_kind) {
            let stored = ready_now
                .get(&actor_entity)
                .copied()
                .unwrap_or_else(|| q_ready.get(actor_entity).ok().map(|r| r.0));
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
            if plan.routines.iter().any(Option::is_some) || plan.store != stored {
                if let Some(actor_routines) =
                    actor_render_routines(actor_entity, &q_children, &q_render)
                {
                    let mut lookup = RoutineLookup::new().with_actor(actor_routines);
                    if let Some(g) = global.as_ref() {
                        lookup = lookup.with_dat(&g.schedulers);
                    }
                    for name in plan.routines.iter().flatten() {
                        if let Some(active) = ActiveScheduler::effects_only(&lookup, name) {
                            enqueue_routine(
                                &mut commands,
                                actor_entity,
                                active.with_target(Some(actor_entity)),
                            );
                        }
                    }
                }
                ready_now.insert(actor_entity, plan.store);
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
            }
            // A magic finish also ends the actor's own cast below; the other categories are done.
            if action_kind != CATEGORY_MAGIC_FINISH {
                continue;
            }
        }
        if action_kind == CATEGORY_MAGIC_FINISH {
            let started = started_now
                .remove(&actor_entity)
                .or_else(|| q_cast.get(actor_entity).ok().map(|c| c.routine));
            if let Some(cast) = started {
                // FFXiMain.dll 30261102_0 finish load callback (VA 0x100A8FE7) runs the stored
                // `st??` with the caster as target (VA 0x10085450). The spell's own `main` links
                // the same routine with the spell's target, which reaches no cast effect when
                // that is another actor.
                if let Some(stop) = cast_stop_routine(cast) {
                    stop_cast_sounds(
                        actor_entity,
                        stop,
                        &q_children,
                        &q_render,
                        global.as_deref(),
                        &mut sound_stops,
                    );
                }
                end_cast_routine(
                    actor_entity,
                    cast,
                    &q_children,
                    &q_render,
                    &mut sim,
                    &mut commands,
                );
            }
            continue;
        }
        // cmd_arg is the routine FourCC, not a spell id (magic_state.cpp CState); an "sp*" FourCC is
        // an interrupt on the same category (interrupts.cpp MagicInterrupt) and must tear the cast down.
        let magic = ffxi_vocab::magic::magic_start_routine(action_id);
        if let Some(interrupt) = magic.filter(|m| m.interrupt) {
            stop_cast_sounds(
                actor_entity,
                interrupt.id,
                &q_children,
                &q_render,
                global.as_deref(),
                &mut sound_stops,
            );
            let cast = started_now
                .remove(&actor_entity)
                .or_else(|| q_cast.get(actor_entity).ok().map(|c| c.routine));
            if let Some(cast) = cast {
                end_cast_routine(
                    actor_entity,
                    cast,
                    &q_children,
                    &q_render,
                    &mut sim,
                    &mut commands,
                );
            }
            continue;
        }
        let routine = match magic {
            Some(m) => ffxi_dat::datid::DatId::from_name(&m.id),
            None => {
                let suffix = spell_suffix.suffix(actor_root.0.as_deref(), action_id);
                match kuluu_render_actors::ffxi_actor_render::action_routine(
                    action_kind,
                    action_id,
                    suffix,
                    None,
                ) {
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
        // A start stops a cast that no finish or interrupt ended (VA 0x10085450).
        if let Some(previous) = started_now
            .remove(&actor_entity)
            .or_else(|| q_cast.get(actor_entity).ok().map(|c| c.routine))
        {
            if let Some(stop) = cast_stop_routine(previous) {
                stop_cast_sounds(
                    actor_entity,
                    stop,
                    &q_children,
                    &q_render,
                    global.as_deref(),
                    &mut sound_stops,
                );
            }
            end_cast_routine(
                actor_entity,
                previous,
                &q_children,
                &q_render,
                &mut sim,
                &mut commands,
            );
        }
        // The reference starts a cast routine with the caster as its target, whatever the
        // spell's target is (VA 0x1009E5A8).
        enqueue_routine(
            &mut commands,
            actor_entity,
            active.with_target(Some(actor_entity)),
        );
        started_now.insert(actor_entity, name);
        commands
            .entity(actor_entity)
            .try_insert(CastRoutine { routine: name })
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
    /// The add-effect and spikes kinds of this swing's result.
    pub reaction: kuluu_snapshot::ResultReaction,
}

// ROM/0/0.DAT dam0/daml switch-test field selectors, as carried by CF_FIELD_SELECTOR_OP words.
pub const HIT_FIELD_RESOLUTION: u32 =
    kuluu_render_actors::routine_timeline::ACTION_FIELD_RESOLUTION;
// The result's add-effect and spikes kinds. atpr's cases are the add-effect kinds, and dam0's
// sb00..sb09 and cnt0 cases are the spikes kinds 1..=10 and 63
// (docs/reaction-effect-lookup-implement-084c-w519-20261225.json).
pub const HIT_FIELD_ADD_EFFECT_KIND: u32 =
    kuluu_render_actors::routine_timeline::ACTION_FIELD_ADD_EFFECT_KIND;
pub const HIT_FIELD_SPIKES_KIND: u32 = 0x33;
// Result information. Unverified: read condition field 0x2B during a critical and a killing hit.
pub const HIT_FIELD_INFO: u32 = 0x2B;
// Unverified: read condition field 0x3B during a left-hand swing with and without an off-hand weapon.
pub const HIT_FIELD_OFFHAND_CONTEXT: u32 = 0x3B;
pub const HIT_FIELD_ATTACKER_IS_PLAYER: u32 =
    kuluu_render_actors::routine_timeline::ACTION_FIELD_ATTACKER_IS_PLAYER;

// Per-result fields a control-flow switch (ROM/0/0.DAT dam0/daml) can test, keyed by the selector
// word its condition stages carry.
pub struct HitContext {
    pub resolution: u32,
    pub info: u32,
    pub attacker_id: u32,
    pub offhand_context: Option<bool>,
    pub reaction: kuluu_snapshot::ResultReaction,
}

impl HitContext {
    pub fn from_pending(pending: &PendingHitReaction, attacker_id: u32) -> Self {
        Self {
            resolution: pending.resolution.to_wire() as u32,
            info: pending.outcome.info as u32,
            attacker_id,
            offhand_context: pending.offhand_context,
            reaction: pending.reaction,
        }
    }

    pub fn field(&self, selector: u32) -> Option<u32> {
        Some(match selector {
            HIT_FIELD_RESOLUTION => self.resolution,
            HIT_FIELD_ADD_EFFECT_KIND => u32::from(self.reaction.add_effect_kind),
            HIT_FIELD_SPIKES_KIND => u32::from(self.reaction.spikes_kind),
            HIT_FIELD_INFO => self.info,
            HIT_FIELD_OFFHAND_CONTEXT => u32::from(self.offhand_context?),
            HIT_FIELD_ATTACKER_IS_PLAYER => {
                kuluu_render_actors::routine_timeline::attacker_is_player_value(self.attacker_id)
            }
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

// Unverified: compare the reference's off-hand condition value across weapon models and builds.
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
    let model = kuluu_render_actors::look_resolver::offhand_model_id(dll?, *sub, *race)?;
    Some(rule.qualifies(model))
}

// vendor/server/src/map/enums/four_cc.h — BasicAttack's FourCC is "atk0", the self-targeted
// voice routine research/xim Actor.kt displayAutoAttack enqueues alongside the swing.
#[cfg(not(target_arch = "wasm32"))]
const MELEE_VOICE_ROUTINE: [u8; 4] = *b"atk0";

// The global routine that shows the main and sub weapons and hides the ranged one with 0x75 stages.
#[cfg(not(target_arch = "wasm32"))]
const HAND_WEAPON_ROUTINE: [u8; 4] = *b"hwat";

/// The routines one swing of a round starts. The reference's `atk0` loops over the round's results
/// (0x32), and each pass calls `hwat` before it starts that result's swing
/// (docs/charts/combat-light-shot-weapon-swap.md). Kuluu starts `atk0` once per round, so a
/// follow-up swing takes the `hwat` link alone.
#[cfg(not(target_arch = "wasm32"))]
fn swing_start_routines(lookup: &RoutineLookup, swing: [u8; 4], follow_up: bool) -> Vec<[u8; 4]> {
    if !follow_up {
        return vec![MELEE_VOICE_ROUTINE, swing];
    }
    let shows_hands = lookup.get(&MELEE_VOICE_ROUTINE).is_some_and(|voice| {
        voice.stages.iter().any(|t| {
            matches!(
                t.stage.kind,
                StageKind::SubRoutine | StageKind::BlockingSubRoutine
            ) && t.stage.id == HAND_WEAPON_ROUTINE
        })
    });
    if shows_hands {
        // The swing first: the merged timeline takes its name from the first routine.
        vec![swing, HAND_WEAPON_ROUTINE]
    } else {
        vec![swing]
    }
}

/// KULUU_COMBAT_LOG=1 - live trace of which BATTLE2 results reach the
/// render, what gets armed on the attacker, whether the DamageCallback fires and where the
/// victim's reaction routine resolves. Read-only; no state, no behaviour change (same pattern
/// as KULUU_MOTION_LOG).
#[cfg(not(target_arch = "wasm32"))]
fn combat_log_enabled() -> bool {
    static ONCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    kuluu_render_core::env_flags::env_flag(&ONCE, "KULUU_COMBAT_LOG")
}

/// Printable form of a FourCC for COMBAT_ log lines.
#[cfg(not(target_arch = "wasm32"))]
fn fourcc(name: [u8; 4]) -> String {
    ffxi_dat::datid::DatId::from_name(&name).as_str()
}

/// The reaction kinds of each attacker's swings. A `ResultReactions` event parks a round's
/// kinds until the round's first swing starts, then each swing takes the next one. Owned by
/// [`dispatch_melee_action_started`].
#[derive(Default)]
pub struct MeleeReactions {
    parked: HashMap<u32, Vec<kuluu_snapshot::ResultReaction>>,
    rounds: HashMap<u32, std::collections::VecDeque<kuluu_snapshot::ResultReaction>>,
}

impl MeleeReactions {
    fn park(&mut self, actor_id: u32, swings: &[kuluu_snapshot::ResultReaction]) {
        self.parked.insert(actor_id, swings.to_vec());
    }

    /// The kinds of the swing that starts now for `actor_id`. A swing that is not a follow-up
    /// starts a round and drops what was left of the last one.
    fn next_swing(&mut self, actor_id: u32, follow_up: bool) -> kuluu_snapshot::ResultReaction {
        if !follow_up {
            let round = self.parked.remove(&actor_id).unwrap_or_default();
            self.rounds.insert(actor_id, round.into());
        }
        self.rounds
            .get_mut(&actor_id)
            .and_then(std::collections::VecDeque::pop_front)
            .unwrap_or_default()
    }

    /// Drops the kinds parked for an action of `actor_id` that is not a basic attack, so a
    /// later swing without kinds of its own does not take them.
    fn discard_parked(&mut self, actor_id: u32) {
        self.parked.remove(&actor_id);
    }

    fn clear(&mut self) {
        self.parked.clear();
        self.rounds.clear();
    }
}

/// Whether the melee start draws no swing: the attacker runs a finish that blocks it, and its
/// model draws standing swings. The swing is skipped, not delayed.
#[cfg(not(target_arch = "wasm32"))]
fn draws_no_swing(
    melee_travel: &mut MeleeTravel,
    event_index: u64,
    render_actor: &kuluu_render_actors::ffxi_actor_render::FfxiRenderActor,
    running: Option<&ActiveSchedulers>,
) -> bool {
    melee_travel.swingless_for_event(event_index, || {
        kuluu_render_actors::melee_swing::draws_standing_swing(render_actor.routines())
            && running.is_some_and(ActiveSchedulers::blocks_standing_swing)
    })
}

/// The voice routine of a melee start with no swing. No swing end is armed, so the round releases
/// no follow-up swing.
#[cfg(not(target_arch = "wasm32"))]
fn start_voice_alone(lookup: &RoutineLookup, actor_entity: Entity, commands: &mut Commands) {
    if let Some(voice) = ActiveScheduler::effects_only(lookup, &MELEE_VOICE_ROUTINE) {
        enqueue_routine(commands, actor_entity, voice);
    }
}

// A basic attack's routines live in the attacker's own battle/equipment dirs and the global effect
// dir, keyed by the swing animation rather than by a DAT file id, which is why the category is
// dispatched here rather than through `action_dat_file_id`. BATTLE2 cmd_arg does carry a FourCC —
// vendor/server/src/map/action/action.cpp action_t::normalize normalize() sets actionid = FourCC::BasicAttack —
// but it is the same constant for every swing, so it selects nothing.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_melee_action_started(
    mut q_scheds: Query<&mut ActiveSchedulers>,
    events: Res<kuluu_render_core::snapshot::EventLog>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    motion: Res<kuluu_render_actors::combat_stance::EntityMotion>,
    mut melee_travel: ResMut<MeleeTravel>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    q_look: Query<&kuluu_render_core::components::LookComp>,
    root: Res<ActionDatRoot>,
    dll: Option<Res<ActionMainDll>>,
    global: Option<Res<GlobalEffectDir>>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
    time: Res<Time>,
    // One tuple parameter: a system takes at most 16.
    (mut follow_ups, mut reactions, mut swingless, self_status): (
        ResMut<follow_up_swing::FollowUpSwings>,
        Local<MeleeReactions>,
        ResMut<SwinglessRounds>,
        Option<Res<kuluu_render_actors::self_battle_status::SelfBattleStatus>>,
    ),
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    for (event_index, ev) in events.recent_with_index().rev().take(new_count).rev() {
        match ev {
            kuluu_snapshot::ViewerEvent::ResultReactions { actor_id, swings } => {
                reactions.park(*actor_id, swings);
            }
            kuluu_snapshot::ViewerEvent::ZoneChanged { .. }
            | kuluu_snapshot::ViewerEvent::Disconnected { .. } => reactions.clear(),
            _ => {}
        }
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
            reactions.discard_parked(actor_id);
            continue;
        }
        // Taken before any drop below, so a dropped swing does not shift the round's kinds.
        let reaction = reactions.next_swing(actor_id, follow_ups.is_follow_up(event_index));
        let Some(&actor_entity) = tracked.by_id.get(&actor_id) else {
            tracing::debug!(target: "combat", "COMBAT_DROP actor={} not-tracked", actor_id);
            continue;
        };
        let Some(render_actor) = render_actor_of(actor_entity, &q_children, &q_render) else {
            tracing::debug!(target: "combat", "COMBAT_DROP actor={} no-actor-routines", actor_id);
            continue;
        };
        let mut lookup = RoutineLookup::new().with_actor(render_actor.routines());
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
        if melee_travel.dropped_for_event(event_index, || {
            self_status
                .as_ref()
                .is_some_and(|status| status.drops_swing(actor_id))
        }) {
            swingless.mark_dropped(actor_id, time.elapsed_secs());
            continue;
        }
        if draws_no_swing(
            &mut melee_travel,
            event_index,
            render_actor,
            q_scheds.get(actor_entity).ok(),
        ) {
            start_voice_alone(&lookup, actor_entity, &mut commands);
            swingless.mark(actor_id, time.elapsed_secs());
            continue;
        }
        // A travelling attacker swings the direction-of-travel routine when its own model carries it
        // (research/xim Actor.kt onAttackMainHand). A routine this model does not ship asks for a
        // resource that is not there, and retail answers that by doing nothing; falling through to
        // `ati0` keeps the swing's sounds and damage callback rather than inventing an animation SE
        // never authored for this weapon.
        let travel =
            melee_travel_for_event(&mut melee_travel, &motion, event_index, actor_id, target_id);
        let swing = result
            .map(|(_, animation)| {
                melee_travel.swing_for_event(event_index, actor_id, |last_swing| {
                    let swing = Swing {
                        animation,
                        travel,
                        sector: swing_sector(&motion, actor_id, target_id),
                        seed: event_index,
                        last_swing,
                    };
                    swing_routine_for(swing, render_actor.swing_model(), &|r| {
                        lookup.get(&r).is_some()
                    })
                })
            })
            .unwrap_or(*b"ati0");
        // The voice routine starts once per round, with its first swing.
        let merged = swing_start_routines(&lookup, swing, follow_ups.is_follow_up(event_index));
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
        let Some(active) = ActiveScheduler::effects_only_swing(&lookup, &merged, swing)
            .map(|active| active.at_speed(speed))
        else {
            tracing::debug!(target: "combat", "COMBAT_DROP actor={} merged-none swing={}",
                    actor_id,
                    fourcc(swing));
            continue;
        };
        let armed_by = active.name();
        let busy_end_frames = (
            active.busy_end_frame(ffxi_dat::scheduler::BusyHold::Actor),
            active.busy_end_frame(ffxi_dat::scheduler::BusyHold::Target),
        );
        let victim = target_id.and_then(|id| tracked.by_id.get(&id).copied());
        // The swing's busy stages, not the whole routine, hold the attacker and the victim
        // (docs/battle-end-swing-busy-stages-20261220-w110.json).
        enqueue_routine(
            &mut commands,
            actor_entity,
            active.with_target(victim).holding_busy_by_stages(),
        );
        let mut entity = commands.entity(actor_entity);
        entity.try_insert(ActionTarget(victim));
        match resolution {
            Some(resolution) => {
                entity.try_insert(PendingHitReaction {
                    resolution,
                    outcome,
                    offhand_context,
                    armed_by,
                    reaction,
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
                "COMBAT_ARM actor={} target={:?} outcome={:?} swing={} travel={:?} swing_seed={} armed_by={} offhand={:?} speed={} busy_end_frames={:?}",
                actor_id,
                victim,
                outcome,
                fourcc(swing),
                travel,
                event_index,
                fourcc(armed_by),
                offhand_context,
                speed,
                busy_end_frames);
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
    q_render: &Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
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
    hit_distortion: u8,
    q_children: &Query<&Children>,
    q_render: &Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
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
            run_child_routine_on(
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
            start_routine_on(
                FirstTick::SameUpdate,
                victim,
                routine,
                MotionStages::Play,
                ActionResultFields::default(),
                hit_distortion,
                Some(attacker),
                None,
                q_children,
                q_render,
                q_active,
                pending_inserts,
                global,
                commands,
            );
        }
    }
    // `atpr` is a SubRoutine of `dada`, as `crtl` is: it runs under the attacker's context with
    // target = victim, so the add-effect spark it picks lands on the struck actor.
    for routine in evaluate_switch(&lookup, b"atpr", ctx, UnknownFieldPolicy::Match) {
        tracing::debug!(target: "combat", "COMBAT_RX_ADD_EFFECT attacker={} routine={}",
                attacker.index(), fourcc(routine));
        run_child_routine_on(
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
    // `crtl` is a SubRoutine of `dada`, so retail runs it under the swing's ATTACKER-side
    // context (target = victim): its g14*/g29* spark defs are TargetActor-attached and land
    // on the struck actor only when the spark's target IS the victim.
    if ctx.info & ffxi_proto::melee::INFO_CRITICAL_HIT as u32 != 0 {
        for routine in evaluate_switch(&lookup, b"crtl", ctx, UnknownFieldPolicy::Match) {
            tracing::debug!(target: "combat", "COMBAT_RX_CRIT attacker={} routine={}",
                    attacker.index(), fourcc(routine));
            run_child_routine_on(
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
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    q_dead_latch: Query<Option<&DeadFromAction>>,
    death_holds: Option<Res<kuluu_render_actors::defeat_latch::DeathHolds>>,
    state: Res<kuluu_render_core::snapshot::SceneState>,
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
        let Some(victim) = ev.target.or(target.0) else {
            tracing::debug!(target: "combat", "COMBAT_CB actor={} no-victim", ev.actor.index());
            continue;
        };
        // A victim that waits for this spell to land is dead with no latch yet.
        let death_held = death_holds.as_ref().is_some_and(|holds| {
            q_children.get(victim).is_ok_and(|children| {
                children.iter().any(|child| {
                    q_render
                        .get(child)
                        .is_ok_and(|render| holds.0.contains(&render.world_id))
                })
            })
        });
        let death_path_started = death_held
            || q_children.get(victim).is_ok_and(|children| {
                children.iter().any(|child| {
                    q_dead_latch.get(child).ok().flatten().is_some()
                        && q_render.get(child).ok().is_some_and(|render| {
                            state
                                .snapshot
                                .entities
                                .iter()
                                .any(|e| e.id == render.world_id && e.is_dead())
                        })
                })
            });
        fire_hit_reaction(
            ev.actor,
            victim,
            &HitContext::from_pending(pending, world.id),
            pending.outcome.hit_distortion,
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

/// The stage events that the target-link passes have read. The passes share it, so each link
/// starts once.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource, Default)]
pub struct TargetLinkCursor(MessageCursor<SchedulerStageEvent>);

/// The second target-link pass, for a link of a routine that the first pass started: a counter's
/// `dcnt` links `damg`, which links `chit` (ROM/0/0.DAT).
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_nested_target_routine_stages(
    cursor: ResMut<TargetLinkCursor>,
    events: Res<Messages<SchedulerStageEvent>>,
    q_target: Query<&ActionTarget>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    q_active: Query<&mut ActiveSchedulers>,
    pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    global: Option<Res<GlobalEffectDir>>,
    trace: Option<Res<VfxTrace>>,
    commands: Commands,
) {
    dispatch_target_routine_stages(
        cursor,
        events,
        q_target,
        q_children,
        q_render,
        q_active,
        pending_inserts,
        global,
        trace,
        commands,
    );
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_target_routine_stages(
    mut cursor: ResMut<TargetLinkCursor>,
    events: Res<Messages<SchedulerStageEvent>>,
    q_target: Query<&ActionTarget>,
    q_children: Query<&Children>,
    q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    mut q_active: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    global: Option<Res<GlobalEffectDir>>,
    trace: Option<Res<VfxTrace>>,
    mut commands: Commands,
) {
    let tracing = trace.is_some_and(|t| t.0);
    for ev in cursor.0.read(&events) {
        if ev.stage.stage.kind != StageKind::SubRoutineOnTarget {
            continue;
        }
        let linked = match q_active.get(ev.actor) {
            Ok(scheds) if scheds.is_area_action(ev.identity.routine_instance) => ev.target,
            _ => ev
                .target
                .or_else(|| q_target.get(ev.actor).ok().and_then(|t| t.0)),
        };
        let (host, flipped_target) = target_link_context(ev.actor, linked);
        match start_routine_on(
            FirstTick::SameUpdate,
            host,
            &ev.stage.stage.id,
            MotionStages::Play,
            ActionResultFields::default(),
            DEFAULT_FLINCH_LEVEL,
            flipped_target,
            Some(StartingAction {
                caster: ev.actor,
                target: linked,
                scheduler: ev.scheduler,
            }),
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
    q_render: &Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    q_active: &mut Query<&mut ActiveSchedulers>,
    pending_inserts: &mut HashMap<Entity, Vec<ActiveScheduler>>,
    global: Option<&GlobalEffectDir>,
    commands: &mut Commands,
) -> Option<String> {
    run_routine_with_motion_on(
        entity,
        routine,
        MotionStages::Play,
        ActionResultFields::default(),
        DEFAULT_FLINCH_LEVEL,
        flipped_target,
        q_children,
        q_render,
        q_active,
        pending_inserts,
        global,
        commands,
    )
}

/// [`run_routine_on`] for a routine that a stage starts and that runs its first tick in that
/// stage's update ([`ActiveScheduler::ticking_this_update`]).
#[cfg(not(target_arch = "wasm32"))]
fn run_child_routine_on(
    entity: Entity,
    routine: &[u8; 4],
    flipped_target: Option<Entity>,
    q_children: &Query<&Children>,
    q_render: &Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    q_active: &mut Query<&mut ActiveSchedulers>,
    pending_inserts: &mut HashMap<Entity, Vec<ActiveScheduler>>,
    global: Option<&GlobalEffectDir>,
    commands: &mut Commands,
) -> Option<String> {
    start_routine_on(
        FirstTick::SameUpdate,
        entity,
        routine,
        MotionStages::Play,
        ActionResultFields::default(),
        DEFAULT_FLINCH_LEVEL,
        flipped_target,
        None,
        q_children,
        q_render,
        q_active,
        pending_inserts,
        global,
        commands,
    )
}

/// When a started routine runs its first tick.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum FirstTick {
    NextUpdate,
    SameUpdate,
}

/// [`run_routine_on`] with its Motion stages played or suppressed as `motion` says, and its
/// flinch stages played at reaction level `flinch_level`. `action_result` answers its condition
/// fields, empty for a routine that reads none.
#[cfg(not(target_arch = "wasm32"))]
fn run_routine_with_motion_on(
    entity: Entity,
    routine: &[u8; 4],
    motion: MotionStages,
    action_result: ActionResultFields,
    flinch_level: u8,
    flipped_target: Option<Entity>,
    q_children: &Query<&Children>,
    q_render: &Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    q_active: &mut Query<&mut ActiveSchedulers>,
    pending_inserts: &mut HashMap<Entity, Vec<ActiveScheduler>>,
    global: Option<&GlobalEffectDir>,
    commands: &mut Commands,
) -> Option<String> {
    start_routine_on(
        FirstTick::NextUpdate,
        entity,
        routine,
        motion,
        action_result,
        flinch_level,
        flipped_target,
        None,
        q_children,
        q_render,
        q_active,
        pending_inserts,
        global,
        commands,
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn start_routine_on(
    first_tick: FirstTick,
    entity: Entity,
    routine: &[u8; 4],
    motion: MotionStages,
    action_result: ActionResultFields,
    flinch_level: u8,
    flipped_target: Option<Entity>,
    started_by: Option<StartingAction>,
    q_children: &Query<&Children>,
    q_render: &Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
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
    let active =
        ActiveScheduler::from_action_routine_with_motion(&lookup, routine, motion, action_result)?;
    let mut active = active
        .with_flinch_level(flinch_level)
        .with_starting_action(started_by);
    if first_tick == FirstTick::SameUpdate {
        active = active.ticking_this_update();
    }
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
pub fn dispatch_stop_particle_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    mut sim: ResMut<crate::particle_sim::ParticleSimulator>,
) {
    for (ev, message) in events.read_with_id() {
        if ev.stage.stage.kind != StageKind::StopParticle {
            continue;
        }
        let target = Some(ev.routine_target());
        sim.stop_generator_before(ev.actor, target, ev.stage.stage.id, message.id);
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
    mut distortion: ResMut<kuluu_render_gfx::distortion_pass::ActiveDistortion>,
) {
    for (ev, message) in events.read_with_id() {
        if ev.stage.stage.kind != StageKind::ParticleDampen {
            continue;
        }
        let target = Some(ev.routine_target());
        sim.dampen_generator_before(ev.actor, target, ev.stage.stage.id, message.id);
        distortion.dampen_owned_by(ev.actor, ev.stage.stage.id);
    }
}

// 0x19 SpellEffect: the spell animation index resolves to the effect DAT at the spell
// file-table offset plus the index; its `main` routine runs on the actor as a child
// sequence (research/xim EffectRoutineInstance.kt handleSpellEffect). The shipped DATs
// carry it only in the summon deploy/pop routines, an arrival's `spop` among them.
#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_spell_effect_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_id: Query<&kuluu_render_core::components::WorldEntity>,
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
        let target_id = ev
            .target
            .or_else(|| q_target.get(ev.actor).ok().and_then(|t| t.0))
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
                motion_key: None,
                no_action_request: false,
                event_hidden_at_start: None,
                waist_file: None,
            },
        );
    }
}

/// The second file of an emote, which holds its waist-slot clips: after the emote file by one
/// step for a waist byte of 1 and by two for a larger one, and none unless the signed byte is
/// positive (docs/charts/trust-emote-race-files.md).
#[cfg(not(target_arch = "wasm32"))]
fn emote_waist_file(file_id: u32, waist: u8) -> Option<u32> {
    const WAIST_FILE_STEP: u32 = 0x40;
    ffxi_event::tpc_b_for_waist(
        file_id + WAIST_FILE_STEP,
        file_id + 2 * WAIST_FILE_STEP,
        waist,
    )
}

/// The routines of one emote. `routine` is the one that plays, with the performer's main-hand
/// weapon. `motion_key` is the weapon-free routine that names the end report: kuluu-session arms
/// an event emote's 0x99 hold under it (`ffxi_vocab::emote_anim::emote_routine`).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EmoteRoutines {
    file_offset: u32,
    routine: [u8; 4],
    motion_key: [u8; 4],
}

#[cfg(not(target_arch = "wasm32"))]
impl EmoteRoutines {
    fn resolve(
        emote_id: u16,
        param: u16,
        weapons: ffxi_vocab::emote_anim::PerformerWeapons,
        posture: ffxi_vocab::emote_anim::EmotePosture,
    ) -> Option<Self> {
        let (file_offset, routine) =
            ffxi_vocab::emote_anim::emote_routine_in_posture(emote_id, param, weapons, posture)?;
        let motion_key =
            ffxi_vocab::emote_anim::emote_routine(emote_id, param).map_or(routine, |(_, key)| key);
        Some(Self {
            file_offset,
            routine,
            motion_key,
        })
    }
}

/// Whether the stance of an actor of `kind` can close the waist role for a Motion stage of
/// `routine`. A non-PC actor in stance 1 plays a routine's Motion stage without that role
/// (docs/s2c-sched-residuals-paired-survey-131d-w397-20261208.json). The work routine fills all
/// three roles (docs/guild-npc-work-animation-paired-implement-d433-w225-20261227.json), and so
/// does a turn routine
/// (docs/emote-held-and-turn-waist-paired-implement-ae58-w66-20270102.json).
#[cfg(not(target_arch = "wasm32"))]
fn stance_gates_routine_waist(routine: [u8; 4], kind: kuluu_snapshot::EntityKind) -> bool {
    routine != actor_state::WORK_ROUTINE
        && !npc_turn::is_turn_routine(routine)
        && kind != kuluu_snapshot::EntityKind::Pc
}

/// How an actor with this status byte holds itself for an emote, or `None` for a status that
/// stops its own emote: engaged, defeated, resting, mounted, fishing, crafting and every other
/// one but the event status (docs/charts/emote-blocking-states.md).
#[cfg(not(target_arch = "wasm32"))]
fn emote_posture(status: u8) -> Option<ffxi_vocab::emote_anim::EmotePosture> {
    use ffxi_proto::decode::animation;
    use ffxi_vocab::emote_anim::EmotePosture;
    match status {
        animation::NONE | animation::EVENT => Some(EmotePosture::Standing),
        animation::SIT => Some(EmotePosture::Ground),
        status => animation::chair_index(status).map(|_| EmotePosture::Chair),
    }
}

/// The packets' emotes: how far the event log is read, and the performers' emotes that wait for
/// a sit-down or stand-up to end.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub struct EmoteQueue {
    seen: u64,
    held: Vec<kuluu_snapshot::ViewerEvent>,
}

/// Whether a server emote of `id` starts any motion, its alter egos' included. The client asks
/// this of the performer alone. It needs a body with an equipped look or an appearance look (an
/// automaton has one) and no costume, in a `status` that [`emote_posture`] admits. An actor that
/// the snapshot does not hold passes.
#[cfg(not(target_arch = "wasm32"))]
fn performer_may_emote(snap: &kuluu_snapshot::SceneSnapshot, id: u32, status: Option<u8>) -> bool {
    let wears_look = snap.entities.iter().find(|e| e.id == id).is_none_or(|e| {
        e.costume.is_none()
            && matches!(
                e.look,
                None | Some(
                    kuluu_snapshot::EntityLook::Equipped { .. }
                        | kuluu_snapshot::EntityLook::Appearance { .. }
                        | kuluu_snapshot::EntityLook::InitializedAppearance { .. }
                )
            )
    });
    wears_look && status.is_none_or(|status| emote_posture(status).is_some())
}

/// The alter egos named by an emote packet that play its emote. The reference passes over an actor
/// that is no alter ego, and an alter ego that is absent, not drawn or defeated
/// (`docs/charts/config-options-without-effect.md#alter-ego-emotes`).
#[cfg(not(target_arch = "wasm32"))]
fn linked_alter_egos<'a>(
    emote_id: u16,
    named: [u32; 5],
    linked: bool,
    state: Option<&'a kuluu_render_core::snapshot::SceneState>,
) -> impl Iterator<Item = u32> + 'a {
    let spreads = linked && ffxi_vocab::emote_anim::spreads_to_alter_egos(emote_id);
    state
        .filter(|_| spreads)
        .into_iter()
        .flat_map(move |state| {
            named.into_iter().filter(move |&id| {
                id != 0
                    && !state.cursor_ignores.hides(Some(id), &state.snapshot)
                    && state
                        .snapshot
                        .entities
                        .iter()
                        .any(|e| e.id == id && e.char_flags.trust && !matches!(e.animation, 2 | 3))
            })
        })
}

/// The pet that plays the standing emote of `performer`: the actor at the performer's pet
/// index, for a performer that is no alter ego, an emote that is no job emote and no /aim, and
/// outside an event (docs/charts/emote-blocking-states.md).
#[cfg(not(target_arch = "wasm32"))]
fn emote_pet(
    snap: &kuluu_snapshot::SceneSnapshot,
    performer: u32,
    emote_id: u16,
    event_runs: bool,
) -> Option<u32> {
    const PET_ACT_INDICES: std::ops::Range<u16> = 0x700..0x900;
    use ffxi_proto::decode::animation;

    let standing = server_animation(snap, performer)
        .and_then(emote_posture)
        .unwrap_or_default()
        == ffxi_vocab::emote_anim::EmotePosture::Standing;
    if !standing
        || event_runs
        || emote_id == ffxi_vocab::emote_anim::AIM
        || ffxi_vocab::emote_anim::job_of_emote(emote_id).is_some()
        || snap.self_server_status == animation::EVENT
    {
        return None;
    }
    let entity = snap.entities.iter().find(|e| e.id == performer);
    if entity.is_some_and(|e| e.char_flags.trust) {
        return None;
    }
    let own_pet = snap
        .self_pet_targid
        .filter(|_| snap.self_char_id == Some(performer));
    let pet_index = own_pet.or_else(|| {
        let owner = entity?.act_index;
        snap.entity_masters
            .iter()
            .find(|held| held.master_act_index == owner)
            .map(|held| held.act_index)
    })?;
    PET_ACT_INDICES
        .contains(&pet_index)
        .then(|| snap.entities.iter().find(|e| e.act_index == pet_index))?
        .map(|pet| pet.id)
}

#[cfg(not(target_arch = "wasm32"))]
fn follow_emote_motion(
    entity: Entity,
    change_is_pending: bool,
    q_children: &Query<&Children>,
    q_actors: &mut Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) {
    let Ok(children) = q_children.get(entity) else {
        return;
    };
    for child in children.iter() {
        if let Ok(mut actor) = q_actors.get_mut(child) {
            actor.follow_emote_motion(change_is_pending);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn dispatch_entity_emoted(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    q_look: Query<&kuluu_render_core::components::LookComp>,
    q_race: Query<&body_stage::BodyRace>,
    q_children: Query<&Children>,
    mut q_actors: Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
    dll: Option<Res<ActionMainDll>>,
    mut cache: ResMut<ActionDatCache>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
    mut motion_done: MessageWriter<CutsceneMotionDone>,
    mut queue: Local<EmoteQueue>,
    link: Option<Res<AlterEgoEmoteLink>>,
    state: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    event_cast: Option<Res<kuluu_render_actors::event_other_pcs::EventOtherPcHide>>,
) {
    use ffxi_proto::map::emote;

    let new_count =
        (events.pushed_total.saturating_sub(queue.seen)).min(events.recent.len() as u64) as usize;
    queue.seen = events.pushed_total;
    if new_count == 0 && queue.held.is_empty() {
        return;
    }
    let mut waiting = std::mem::take(&mut queue.held);
    waiting.extend(events.recent.iter().rev().take(new_count).rev().cloned());
    for ev in &waiting {
        let kuluu_snapshot::ViewerEvent::EntityEmoted {
            actor_id,
            target_id,
            emote_id,
            param,
            mode,
            event_actor,
            alter_egos,
        } = *ev
        else {
            continue;
        };
        if mode == emote::mode::TEXT {
            continue;
        }
        // A later emote of this performer replaces the one that waits.
        queue.held.retain(|held| {
            !matches!(
                held,
                kuluu_snapshot::ViewerEvent::EntityEmoted { actor_id: id, .. } if *id == actor_id
            )
        });
        // The gate is the emote packet's own. An event's emote opcode does not pass it.
        let mut status_before = None;
        if event_actor.is_none() {
            let in_event_cast = event_cast
                .as_deref()
                .is_some_and(|cast| cast.participates(actor_id))
                || state.as_deref().is_some_and(|state| {
                    state.snapshot.event_actor_flags_of(actor_id).deferred_task
                });
            let body = tracked
                .by_id
                .get(&actor_id)
                .and_then(|&entity| q_children.get(entity).ok())
                .and_then(|children| children.iter().find_map(|child| q_actors.get(child).ok()));
            if in_event_cast || body.is_some_and(|actor| actor.changes_pose()) {
                continue;
            }
            if body.is_some_and(|actor| actor.sits_down_or_stands_up()) {
                queue.held.push(ev.clone());
                continue;
            }
            let status = state
                .as_deref()
                .and_then(|state| server_animation(&state.snapshot, actor_id));
            status_before = status
                .zip(body)
                .and_then(|(status, actor)| actor.status_before_sit_change(status));
            if state.as_deref().is_some_and(|state| {
                !performer_may_emote(&state.snapshot, actor_id, status_before.or(status))
            }) {
                continue;
            }
        }
        // An untargeted emote targets its performer. The White Mage job emote attaches its
        // bandage generators to the target actor.
        let target_id = if target_id == 0 { actor_id } else { target_id };
        let linked = link.as_ref().is_none_or(|link| link.0);
        let named = linked_alter_egos(emote_id, alter_egos, linked, state.as_deref());
        let performer = actor_id;
        let pet = state
            .as_deref()
            .filter(|_| event_actor.is_none())
            .and_then(|state| {
                let event_runs = event_cast.as_deref().is_some_and(|cast| cast.in_event());
                emote_pet(&state.snapshot, performer, emote_id, event_runs)
            });
        for (actor_id, event_actor, is_pet) in std::iter::once((actor_id, event_actor, false))
            .chain(named.map(|id| (id, None, false)))
            .chain(pet.map(|id| (id, None, true)))
        {
            let actor_entity = tracked.by_id.get(&actor_id).copied();
            // The pet takes the emote file and routine of its master.
            let weapon_owner = if is_pet {
                tracked.by_id.get(&performer).copied()
            } else {
                actor_entity
            };
            let weapons = weapon_owner.map_or_else(Default::default, |entity| {
                ffxi_vocab::emote_anim::PerformerWeapons {
                    main_motion: main_weapon_motion_index(entity, &q_look, &q_children, &q_actors),
                    ranged_range_byte: ranged_range_byte(entity, &q_children, &q_actors),
                }
            });
            // An engaged alter ego of an idle performer plays the standing emote.
            let posture = state
                .as_deref()
                .filter(|_| event_actor.is_none() && !is_pet)
                .and_then(|state| {
                    status_before
                        .filter(|_| actor_id == performer)
                        .or_else(|| server_animation(&state.snapshot, actor_id))
                })
                .and_then(emote_posture)
                .unwrap_or_default();
            let Some(EmoteRoutines {
                file_offset,
                routine,
                motion_key,
            }) = EmoteRoutines::resolve(emote_id, param, weapons, posture)
            else {
                continue;
            };
            // An event emote's ANIMWAIT holds until this end report. A routine that
            // cannot run reports at once, so the event does not wait out its deadline.
            let report_now = |motion_done: &mut MessageWriter<CutsceneMotionDone>| {
                if let Some(actor) = event_actor {
                    motion_done.write(CutsceneMotionDone {
                        actor,
                        key: motion_key,
                    });
                }
            };
            let Some(actor_entity) = actor_entity else {
                report_now(&mut motion_done);
                continue;
            };
            let look = q_look.get(actor_entity).ok().map(|look| &look.0);
            let trust = state.as_deref().is_some_and(|state| {
                state
                    .snapshot
                    .entities
                    .iter()
                    .any(|e| e.id == actor_id && e.char_flags.trust)
            });
            let race = look.filter(|_| !is_pet).and_then(|look| {
                body_stage::emote_race(look, q_race.get(actor_entity).ok(), trust)
            });
            let shared_base = look
                .filter(|_| race.is_none() && event_actor.is_none())
                .and_then(body_stage::shared_emote_base);
            // An alter ego with a model look and no race plays nothing, whatever clips its
            // model holds (docs/charts/trust-emote-race-files.md).
            if race.is_none()
                && shared_base.is_none()
                && trust
                && matches!(look, Some(kuluu_snapshot::EntityLook::Standard { .. }))
            {
                report_now(&mut motion_done);
                continue;
            }

            if race.is_some() || shared_base.is_some() {
                let base = match race {
                    Some(race) => dll
                        .as_ref()
                        .and_then(|d| d.0.as_deref())
                        .and_then(|d| d.base_emote_index(race))
                        .map(|base| base as u32),
                    None => shared_base,
                };
                if let Some(base) = base {
                    let file_id = base + file_offset;
                    // A shared file has no waist file.
                    let waist = race.map_or(0, |_| {
                        actor_waist_byte(actor_entity, &q_children, &q_actors.as_readonly())
                    });
                    let keyed = |file_id| match ffxi_vocab::emote_anim::job_of_emote(emote_id) {
                        Some(job) => job_emote_key(file_id, job),
                        None => file_id,
                    };
                    let waist_file = emote_waist_file(file_id, waist).map(keyed);
                    let file_id = keyed(file_id);
                    let parsed = cache.lru.get_and_promote(file_id);
                    let parsed_waist = waist_file.and_then(|id| cache.lru.get_and_promote(id));
                    match parsed {
                        Some(parsed) if parsed_waist.is_some() == waist_file.is_some() => {
                            if apply_routine_dispatch(
                                &parsed,
                                parsed_waist.as_deref(),
                                &routine,
                                actor_entity,
                                tracked.by_id.get(&target_id).copied(),
                                event_actor,
                                motion_key,
                                &mut q_scheds,
                                &mut pending_inserts,
                                &mut commands,
                            ) {
                                if actor_id == performer {
                                    follow_emote_motion(
                                        actor_entity,
                                        status_before.is_some(),
                                        &q_children,
                                        &mut q_actors,
                                    );
                                }
                                continue;
                            }
                        }
                        // A motion that loads now would start after the change it precedes.
                        _ if status_before.is_some() && actor_id == performer => {
                            cache.request(file_id);
                            if let Some(waist_file) = waist_file {
                                cache.request(waist_file);
                            }
                            continue;
                        }
                        // The DAT-vs-local-clip decision needs the parse, so it is deferred with it.
                        _ => {
                            cache.defer(
                                file_id,
                                PendingActionDispatch::Routine {
                                    actor_id,
                                    target_id,
                                    routine,
                                    duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                                    cutscene_actor: event_actor,
                                    fit_motion: true,
                                    motion_key: Some(motion_key),
                                    no_action_request: false,
                                    event_hidden_at_start: None,
                                    waist_file,
                                },
                            );
                            continue;
                        }
                    }
                }
            }

            // A pet without a shared file plays nothing.
            if is_pet {
                continue;
            }
            // The local clip has no end the scheduler can see.
            play_local_emote_clip(&routine, actor_entity, &q_children, &mut q_actors);
            report_now(&mut motion_done);
        }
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
    events: Res<kuluu_render_core::snapshot::EventLog>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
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
                motion_key: None,
                no_action_request: false,
                event_hidden_at_start: None,
                waist_file: None,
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
    q_look: &Query<&kuluu_render_core::components::LookComp>,
    q_children: &Query<&Children>,
    q_actors: &Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) -> Option<u8> {
    let Ok(kuluu_render_core::components::LookComp(kuluu_snapshot::EntityLook::Equipped {
        main,
        ..
    })) = q_look.get(actor_entity)
    else {
        return None;
    };
    if main & kuluu_render_actors::look_resolver::EQUIP_SLOT_ID_MODEL_MASK == 0 {
        return None;
    }
    q_children
        .get(actor_entity)
        .ok()?
        .iter()
        .find_map(|child| q_actors.get(child).ok())
        .and_then(|actor| actor.main_weapon_motion_index())
}

#[cfg(not(target_arch = "wasm32"))]
fn ranged_range_byte(
    actor_entity: Entity,
    q_children: &Query<&Children>,
    q_actors: &Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) -> Option<u8> {
    q_children
        .get(actor_entity)
        .ok()?
        .iter()
        .find_map(|child| q_actors.get(child).ok())
        .and_then(|actor| actor.ranged_range_byte())
}

// NPC casters (lua sendEmote) and PCs whose emote DAT lacks the routine:
// play the actor's own em0N clip when it has one; silent no-op
// otherwise (XIM findLocalAnimationRoutine, Actor.kt).
#[cfg(not(target_arch = "wasm32"))]
fn play_local_emote_clip(
    routine: &[u8; 4],
    actor_entity: Entity,
    q_children: &Query<&Children>,
    q_actors: &mut Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
) {
    let clip = ffxi_dat::datid::DatId::from_name(routine);
    let Ok(children) = q_children.get(actor_entity) else {
        return;
    };
    for &child in children {
        if let Ok(mut actor) = q_actors.get_mut(child) {
            actor.begin_completion_motion(
                clip,
                kuluu_render_actors::ffxi_actor_render::CompletionMotion {
                    local_clips: &[],
                    duration_frames: 0.0,
                    max_loops: 1,
                    transition_in: kuluu_render_actors::ffxi_actor_render::HalfFrames::ZERO,
                    transition_out: kuluu_render_actors::ffxi_actor_render::HalfFrames::ZERO,
                    clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                },
            );
        }
    }
}

/// The one owner of routine requests, the routine clocks, the stages that start and stop routines,
/// and the completion reports. The plugins of [`SchedulerPlugins`] handle the other stages.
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
        let census = record_routine_census
            .after(tick_active_schedulers)
            .after(dispatch_routine_control_stages);
        // A routine that a stage starts for this update is recorded in this update.
        #[cfg(not(target_arch = "wasm32"))]
        let census = census.after(RoutineStageSet::NestedLinks);
        app.init_resource::<RoutineCensus>()
            .add_systems(Update, census);

        #[cfg(target_arch = "wasm32")]
        app.add_systems(
            Update,
            (
                sync_expansion_entitlement,
                tick_active_schedulers,
                dispatch_routine_control_stages,
            )
                .chain(),
        );

        #[cfg(not(target_arch = "wasm32"))]
        {
            app.add_plugins(crate::particle_sim::position_proxy::PositionProxyPlugin);
            app.init_resource::<ActionDatCache>();
            app.init_resource::<AlterEgoEmoteLink>();
            app.init_resource::<kuluu_render_actors::defeat_latch::DeathHolds>();
            app.init_resource::<VfxTrace>();
            // The running cutscene camera route and the frame it hands the free camera; the
            // advance system (advance_cutscene_camera_task) registers in the client's view
            // module before resolve_camera.
            app.init_resource::<CutsceneCameraTasks>();
            app.init_resource::<crate::cutscene_camera::CutsceneCameraOverride>();
            app.init_resource::<ActionDatRoot>();
            app.init_resource::<MeleeTravel>();
            app.init_resource::<follow_up_swing::FollowUpSwings>();
            app.init_resource::<SwinglessRounds>();
            app.add_systems(Startup, load_global_effect_dir);
            app.add_systems(Update, event_mount::report_event_mounts);
            app.add_systems(
                Update,
                follow_up_swing::release_follow_up_swings
                    .before(kuluu_render_actors::ffxi_actor_render::dispatch_action_overlay),
            );
            app.add_systems(
                Update,
                kuluu_render_actors::melee_swing::forget_departed_swingers
                    .before(kuluu_render_actors::ffxi_actor_render::dispatch_action_overlay)
                    .before(dispatch_melee_action_started),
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
                    ranged::dispatch_ranged_action_started,
                    dispatch_melee_action_started,
                    death::dispatch_death_transitions
                        .before(kuluu_render_actors::ffxi_actor_render::tick_live_ffxi_actors),
                    // The emote gate reads the pose the actor is still in.
                    dispatch_entity_emoted
                        .before(kuluu_render_actors::ffxi_actor_render::tick_live_ffxi_actors),
                    dispatch_level_up,
                    dispatch_cutscene_motion,
                    poll_action_dat_tasks,
                )
                    .chain()
                    // The overlay and this chain both drain EventLog with private cursors; the
                    // overlay's "no routine for this action" branch clears the looping action
                    // (ffxi_actor_render.rs dispatch_action_overlay), so it runs before a
                    // completion routine's Motion stage begins here.
                    .after(kuluu_render_actors::ffxi_actor_render::dispatch_action_overlay)
                    // Every inserter runs before the tick, which keeps a routine's frame-0
                    // stages firing on the frame it is inserted.
                    .before(tick_active_schedulers),
            );
            // A rebuilt look publishes its new root before the pose tick enqueues the new
            // model's `init`, so the replaced root's model routines end first.
            app.add_systems(
                Update,
                crate::particle_sim::end_replaced_model_routines
                    .after(kuluu_render_actors::ffxi_actor_render::poll_load_actor_tasks)
                    .before(kuluu_render_actors::ffxi_actor_render::tick_live_ffxi_actors),
            );
            // Between the two, because a cached model publishes in the same frame and ends
            // the gap the release reads.
            app.add_systems(
                Update,
                crate::particle_sim::release_effects_of_changed_models
                    .after(kuluu_render_actors::ffxi_actor_render::tick_look_change_gap)
                    .before(kuluu_render_actors::ffxi_actor_render::poll_load_actor_tasks)
                    .before(tick_active_schedulers),
            );
            app.add_systems(
                Update,
                crate::particle_sim::release_effects_of_popped_actors
                    .after(kuluu_render_actors::ffxi_actor_render::tick_live_ffxi_actors)
                    .before(tick_active_schedulers),
            );
            // The applied battle status counts the routines this frame's actions queued.
            app.configure_sets(
                Update,
                kuluu_render_actors::self_battle_status::SelfBattleStatusSet
                    .after(dispatch_action_started)
                    .after(dispatch_melee_action_started),
            );
            configure_routine_stage_order(app);
            app.init_resource::<TargetLinkCursor>();
            app.add_systems(
                Update,
                (
                    tick_active_schedulers
                        .in_set(RoutineStageSet::Clock)
                        .after(kuluu_render_actors::ffxi_actor_render::tick_live_ffxi_actors),
                    // A stopped routine leaves right after the tick that wrote its stop stage.
                    dispatch_routine_control_stages.in_set(RoutineStageSet::Control),
                    dispatch_spell_effect_stages.in_set(RoutineStageSet::SpellEffects),
                    dispatch_target_routine_stages.in_set(RoutineStageSet::TargetRoutines),
                    // A routine that a step starts for this update ticks before the next step.
                    tick_started_routines.in_set(RoutineStageSet::HitChildren),
                    tick_started_routines.in_set(RoutineStageSet::TargetChildren),
                    (dispatch_nested_target_routine_stages, tick_started_routines)
                        .chain()
                        .in_set(RoutineStageSet::NestedLinks),
                ),
            );
            register_event_model_hidden(app);
            app.add_systems(
                Update,
                (
                    apply_cutscene_actor_cues,
                    drop_despawned_event_leaders,
                    apply_event_actor_rotation,
                    close_opened_objects,
                    release_cutscene_actors,
                    kuluu_render_actors::event_walk::ease_event_walks,
                )
                    .chain()
                    .before(kuluu_render_actors::combat_stance::track_entity_motion_system)
                    // An event routine whose cue arrived with the end must be in place before
                    // the end decides what to remove.
                    .after(poll_action_dat_tasks)
                    .after(kuluu_render_actors::combat_stance::predict_entities_system)
                    .after(kuluu_render_actors::combat_stance::ground_remote_movers_system),
            );
            app.add_systems(
                Update,
                (
                    // Before the tick, so a stage of the ended routine cannot place a generator
                    // after the clear.
                    crate::particle_sim::release_effects_of_released_event_actors
                        .after(release_cutscene_actors)
                        .after(kuluu_render_actors::cutscene_actor_state::release_withheld_actors)
                        .before(tick_active_schedulers),
                    crate::particle_sim::clear_routine_effects_on_zone_change
                        .before(tick_active_schedulers),
                ),
            );
            app.add_systems(Last, trace_actor_yaw);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish(&self, app: &mut App) {
        consumers::assert_required_consumers(app);
    }
}

/// Read-only readback: with `KULUU_TRACE_YAW=<server id>` set, logs that actor's drawn yaw each frame.
#[cfg(not(target_arch = "wasm32"))]
fn trace_actor_yaw(
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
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

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "scheduler_runtime/area_action_tests.rs"]
mod area_action_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "scheduler_runtime/target_clip_tests.rs"]
mod target_clip_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "scheduler_runtime/routine_target_tests.rs"]
mod routine_target_tests;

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
    fn ending_a_cast_drops_its_pending_stages_and_keeps_other_routines() {
        use bevy::ecs::system::RunSystemOnce;

        let mut app = App::new();
        app.init_resource::<crate::particle_sim::ParticleSimulator>();
        let named = |name: [u8; 4]| {
            ActiveScheduler::from_scheduler(&Scheduler {
                name,
                stages: Vec::new(),
            })
        };
        let mut running = ActiveSchedulers::one(named(*b"cabk"));
        running.push(named(*b"idl0"));
        let actor = app
            .world_mut()
            .spawn((running, CastRoutine { routine: *b"cabk" }))
            .id();

        app.world_mut()
            .run_system_once(
                move |q_children: Query<&Children>,
                      q_render: Query<&kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
                      mut sim: ResMut<crate::particle_sim::ParticleSimulator>,
                      mut commands: Commands| {
                    end_cast_routine(
                        actor,
                        *b"cabk",
                        &q_children,
                        &q_render,
                        &mut sim,
                        &mut commands,
                    );
                },
            )
            .expect("system runs");

        let left = app.world().get::<ActiveSchedulers>(actor).expect("kept");
        assert_eq!(
            left.routines.iter().map(|r| r.name).collect::<Vec<_>>(),
            vec![*b"idl0"]
        );
        assert!(app.world().get::<CastRoutine>(actor).is_none());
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
        let settings = kuluu_render_core::input_feedback_settings::InputFeedbackSettings {
            ignore_knockback_self: true,
            ..Default::default()
        };
        assert_eq!(
            self_knockback_travels(&settings),
            !cfg!(feature = "enhanced-ignore-knockback-self")
        );
        assert!(self_knockback_travels(
            &kuluu_render_core::input_feedback_settings::InputFeedbackSettings::default()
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

    // A model look takes row 0, or row 3 for one model block, never a byte of its model id.
    // Doors and transports are not skeleton actors.
    #[test]
    fn a_model_look_takes_a_fixed_race_row() {
        use kuluu_snapshot::EntityLook;
        for (modelid, race) in [
            (272, 0),
            (3007, 0),
            (0x212, 0),
            (0x213, 3),
            (0x228, 3),
            (0x229, 0),
        ] {
            assert_eq!(
                skeleton_race_byte(&EntityLook::Standard { modelid }),
                Some(race),
                "model {modelid}"
            );
        }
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

    // Huge Wasp (model 272, row 0) finishing Wasp Sting (category 3, animation 31) plays the
    // Hume dagger Wasp Sting file 0x81CB + 31, not the shared-base file 0xD67.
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

    #[test]
    fn only_spell_and_item_completions_run_task_graphs() {
        use ffxi_proto::melee::{
            CATEGORY_ABILITY_FINISH, CATEGORY_ITEM_FINISH, CATEGORY_MAGIC_FINISH,
            CATEGORY_MOB_SKILL_FINISH, CATEGORY_SKILL_FINISH,
        };
        assert_eq!(
            CompletionExecutor::for_action(CATEGORY_MAGIC_FINISH, None),
            CompletionExecutor::Tasks
        );
        assert_eq!(
            CompletionExecutor::for_action(CATEGORY_ITEM_FINISH, None),
            CompletionExecutor::ItemTasks
        );
        for category in [CATEGORY_SKILL_FINISH, CATEGORY_ABILITY_FINISH] {
            assert_eq!(
                CompletionExecutor::for_action(category, Some(0)),
                CompletionExecutor::Flatten
            );
        }
        assert_eq!(
            CompletionExecutor::for_action(CATEGORY_MOB_SKILL_FINISH, Some(0)),
            CompletionExecutor::StageHeldFlatten
        );
        for (category, animation) in [
            (ffxi_proto::melee::CATEGORY_DANCE_FINISH, 20),
            (CATEGORY_SKILL_FINISH, HIGH_TABLE_FIRST_ANIMATION + 15),
        ] {
            assert_eq!(
                CompletionExecutor::for_action(category, Some(animation)),
                CompletionExecutor::FittedFlatten
            );
        }
    }

    fn item_dispatch_app() -> (App, Entity) {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<ActionDatCache>()
            .add_plugins(kuluu_render_actors::item_use_presentation::ItemUsePresentationPlugin)
            .add_systems(Update, dispatch_action_started);
        let actor = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(ITEM_USER, actor);
        (app, actor)
    }

    const ITEM_USER: u32 = 9;

    fn push_item_action(app: &mut App, action_kind: u8, action_id: u32, animation: u16) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id: ITEM_USER,
                action_id,
                action_kind,
                target_id: Some(ITEM_USER),
                result: None,
                animation: Some(animation),
                outcome: None,
                first_value: Some(0),
                first_resolution: None,
            });
    }

    #[test]
    fn a_started_cast_keeps_its_effects_until_the_server_interrupt() {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<crate::particle_sim::ParticleSimulator>()
            .init_resource::<kuluu_render_actors::ffxi_actor_render::SpellSuffixCache>()
            .insert_resource(kuluu_render_actors::ffxi_actor_render::ActorDatRoot(None))
            .add_systems(Update, dispatch_cast_routine_started);
        let running = ActiveScheduler::from_scheduler(&Scheduler {
            name: *b"cani",
            stages: Vec::new(),
        });
        let actor = app
            .world_mut()
            .spawn((
                ActiveSchedulers::one(running),
                CastRoutine { routine: *b"cani" },
            ))
            .id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(ITEM_USER, actor);
        let start = kuluu_render_actors::ffxi_actor_render::MAGIC_START_CATEGORY;
        app.update();
        assert!(app.world().entity(actor).contains::<CastRoutine>());
        push_item_action(&mut app, start, u32::from_le_bytes(*b"spni"), 0);
        app.update();
        assert!(!app.world().entity(actor).contains::<CastRoutine>());
        let left = app.world().get::<ActiveSchedulers>(actor).expect("kept");
        assert!(left.routines.is_empty());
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

    // The Config > Effects relation rows decide at particle spawn whether a remote item
    // burst draws (docs/config-effects-toggles-research-20261202.md), so dispatch admits
    // it for every observer.
    #[test]
    fn item_burst_on_a_remote_actor_is_dispatched_for_a_solo_observer() {
        let (mut app, _) = item_dispatch_app();
        let mut state = kuluu_render_core::snapshot::SceneState::default();
        state.snapshot.self_char_id = Some(1);
        app.insert_resource(state);
        push_item_action(&mut app, 5, 4112, 30);
        app.update();
        assert_eq!(app.world().resource::<ActionDatCache>().pending.len(), 1);
    }

    #[test]
    fn omitting_the_item_plugin_loads_no_item_effect_and_keeps_the_spell_effect() {
        let (mut app, actor) = item_dispatch_app();
        app.world_mut()
            .remove_resource::<kuluu_render_actors::item_use_presentation::ItemUsePresentation>();
        push_item_action(&mut app, 5, 4112, 30);
        push_item_action(&mut app, ffxi_proto::melee::CATEGORY_MAGIC_FINISH, 1, 0);
        app.update();
        let cache = app.world().resource::<ActionDatCache>();
        assert_eq!(cache.pending.len(), 1);
        assert_ne!(cache.pending[0].0, 4942);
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
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
                    action_result: ActionResultFields::default(),
                    area: AreaRequest::default(),
                    blocks_swings: false,
                },
            ));
        }
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<CutsceneCameraTasks>()
            .init_resource::<kuluu_render_core::view_camera::CameraMode>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .add_systems(Update, poll_action_dat_tasks);
        let original = app.world_mut().spawn_empty().id();
        let replacement = app.world_mut().spawn_empty().id();
        let valid = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(ITEM_USER, replacement);
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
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
                looping_routines: Default::default(),
                prop_model: None,
            }),
        );
        cache.pending.push((
            4942,
            PendingActionDispatch::Action {
                actor_id: ITEM_USER,
                actor_entity: original,
                target_id: None,
                executor: CompletionExecutor::ItemTasks,
                action_result: ActionResultFields::default(),
                area: AreaRequest::default(),
                blocks_swings: false,
            },
        ));
        cache.pending.push((
            4942,
            PendingActionDispatch::Action {
                actor_id: ITEM_USER + 1,
                actor_entity: valid,
                target_id: None,
                executor: CompletionExecutor::ItemTasks,
                action_result: ActionResultFields::default(),
                area: AreaRequest::default(),
                blocks_swings: false,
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
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<CutsceneCameraTasks>()
            .init_resource::<kuluu_render_core::view_camera::CameraMode>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .add_systems(Update, poll_action_dat_tasks);
        let dead_assets = sep_assets(*b"dead", 1);
        let actor = app.world_mut().spawn(dead_assets).id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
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
                looping_routines: Default::default(),
                prop_model: None,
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
                motion_key: None,
                no_action_request: false,
                event_hidden_at_start: None,
                waist_file: None,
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
    fn a_routine_queued_on_a_busy_actor_carries_its_own_clips() {
        let mut app = App::new();
        let owner = app
            .world_mut()
            .spawn((
                ActionAssets::default(),
                ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
                    *b"hold",
                    Vec::new(),
                ))),
            ))
            .id();
        let assets = Arc::new(sep_assets(*b"tlk0", 1));
        app.add_systems(
            Update,
            move |mut commands: Commands, mut scheds: Query<&mut ActiveSchedulers>| {
                let mut pending = HashMap::new();
                let active = ActiveScheduler::from_scheduler(&make_scheduler(*b"tlk0", Vec::new()));
                queue_routine_on_actor_assets(
                    &assets,
                    active,
                    owner,
                    None,
                    &mut scheds,
                    &mut pending,
                    &mut commands,
                );
            },
        );
        app.update();
        let scheds = app.world().get::<ActiveSchedulers>(owner).unwrap();
        let queued = scheds.routines.last().expect("the routine is queued");
        assert!(
            queued.assets.as_ref().is_some_and(|a| !a.seps.is_empty()),
            "the queued routine resolves its clips in its own file"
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
                let assets = Arc::new(assets);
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

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_bell_stage_plays_only_while_bell_sounds_are_on() {
        const STAGE_ID: [u8; 4] = *b"be01";
        const SE_ID: u32 = 6142;
        for (heard, expected_count) in [(false, 0), (true, 1)] {
            let mut app = App::new();
            app.add_message::<SchedulerStageEvent>()
                .add_message::<crate::audio::SfxEvent>()
                .init_resource::<CapturedSfx>()
                .insert_resource(BellSounds(heard))
                .add_systems(Update, (dispatch_sound_stages, capture_sfx).chain());
            let actor = app.world_mut().spawn(sep_assets(STAGE_ID, SE_ID)).id();
            let raw_type = ffxi_dat::scheduler::BELL_SOUND_OPCODE;
            app.world_mut().write_message(SchedulerStageEvent {
                identity: Default::default(),
                actor,
                target: None,
                stage: stage(0, StageKind::from_stage(raw_type, 8), raw_type, STAGE_ID),
                scheduler: *b"em00",
            });
            app.update();
            let got = &app.world().resource::<CapturedSfx>().0;
            assert_eq!(got.len(), expected_count, "bell sounds {heard}");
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

    /// A frozen target proxy (0x16) keeps later target sounds of its own routine call where the
    /// target stood; another call sounds at the target.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_target_sound_after_a_frozen_proxy_mixes_from_the_proxy() {
        const STAGE_ID: [u8; 4] = *b"se01";
        const PROXIED_CALL: u32 = 1;
        const SIBLING_CALL: u32 = 2;
        let stood = Vec3::new(-25.0, 6.0, 120.0);
        let ran_to = Vec3::new(-5.0, 6.0, 100.0);
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<crate::audio::SfxEvent>()
            .init_resource::<CapturedSfx>()
            .init_resource::<PositionProxies>()
            .add_systems(
                Update,
                (
                    crate::particle_sim::position_proxy::dispatch_position_proxy_stages,
                    dispatch_sound_stages,
                    capture_sfx,
                )
                    .chain(),
            );
        let target = app
            .world_mut()
            .spawn(Transform::from_translation(stood))
            .id();
        let actor = app
            .world_mut()
            .spawn((sep_assets(STAGE_ID, 4242), Transform::default()))
            .id();
        let event = |raw_type: u8, call: u32| {
            let mut stage = stage(0, StageKind::from_stage(raw_type, 8), raw_type, STAGE_ID);
            stage.stage.routine_call = call;
            SchedulerStageEvent {
                identity: Default::default(),
                actor,
                target: Some(target),
                stage,
                scheduler: *b"test",
            }
        };
        app.world_mut().write_message(event(0x16, PROXIED_CALL));
        app.update();
        app.world_mut()
            .entity_mut(target)
            .insert(Transform::from_translation(ran_to));
        app.world_mut().write_message(event(0x0B, PROXIED_CALL));
        app.world_mut().write_message(event(0x0B, SIBLING_CALL));
        app.update();
        let heard: Vec<_> = app
            .world()
            .resource::<CapturedSfx>()
            .0
            .iter()
            .map(|sound| sound.emitter)
            .collect();
        assert_eq!(heard, [Some(stood), Some(ran_to)]);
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
                clock_window: None,
                hand_off_to: None,
                routine_call: 0,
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
                flinch_blend: None,
                knockback: None,
                defend_pose: None,
                model_visibility: None,
                look: None,
                death_motion_file_scope: None,
                actor_rotation: None,
                turn_toward_step_degrees: None,
                overlay: None,
                spell_effect: None,
                light_multiplier: None,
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

    pub(super) fn make_scheduler(name: [u8; 4], stages: Vec<TimedStage>) -> Scheduler {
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

    /// The emote of zone 252 event 189 is asked for while the actor's next model builds. Its
    /// motion stage waits for that model. A routine that nothing asked for runs on.
    #[test]
    fn a_motion_request_waits_for_a_model_build() {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CapturedStages>()
            .add_systems(Update, (tick_active_schedulers, capture_stages).chain());
        let routine = |id: [u8; 4]| {
            ActiveScheduler::from_scheduler(&make_scheduler(
                *b"main",
                vec![stage(0, StageKind::Particle, 0x02, id)],
            ))
        };
        let mut request = routine(*b"emot");
        request.cutscene_motion_key = Some(*b"lau0");
        let mut scheds = ActiveSchedulers::one(request);
        scheds.push(routine(*b"auto"));
        let actor = app
            .world_mut()
            .spawn((
                scheds,
                kuluu_render_actors::routine_timeline::ActorBuildPending,
            ))
            .id();
        let step = std::time::Duration::from_secs_f32(1.0 / ROUTINE_FPS);
        let run = |app: &mut App| -> Vec<[u8; 4]> {
            for _ in 0..3 {
                app.world_mut().resource_mut::<Time>().advance_by(step);
                app.update();
            }
            app.world()
                .resource::<CapturedStages>()
                .0
                .iter()
                .map(|e| e.stage.stage.id)
                .collect()
        };
        assert_eq!(run(&mut app), [*b"auto"], "the request waits");
        app.world_mut()
            .entity_mut(actor)
            .remove::<kuluu_render_actors::routine_timeline::ActorBuildPending>();
        assert_eq!(run(&mut app), [*b"auto", *b"emot"]);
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
    // without touching the swing's cursor or frame (Unverified: that retail's ActionTimer1 counts 2
    // and 3; read it during a swing that takes a hit). Each entry keeps its own clock; entries
    // retire on their OWN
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

    /// A 0x05A emote reaches each named alter ego that is present, drawn and alive, unless
    /// `/emotetrust` unlinked them; /bell and /aim stay on the performer.
    #[test]
    fn an_emote_reaches_the_named_alter_egos_while_linked() {
        const WAVE: u16 = 8;
        let mut state = kuluu_render_core::snapshot::SceneState::default();
        for (id, animation) in [(1, 0), (2, 3), (3, 1)] {
            state.snapshot.entities.push(alter_ego(id, animation));
        }
        let mut player = alter_ego(4, 0);
        player.char_flags.trust = false;
        state.snapshot.entities.push(player);
        let named = |emote_id, linked| {
            linked_alter_egos(emote_id, [1, 2, 3, 4, 0], linked, Some(&state)).collect::<Vec<_>>()
        };
        assert_eq!(named(WAVE, true), [1, 3]);
        assert!(named(WAVE, false).is_empty());
        assert!(named(ffxi_vocab::emote_anim::BELL, true).is_empty());
        assert!(named(ffxi_vocab::emote_anim::AIM, true).is_empty());
    }

    /// The status of the performer alone stops an emote packet, and only some statuses do.
    #[test]
    fn the_performer_gate_reads_status_and_body() {
        use ffxi_proto::decode::animation;
        use ffxi_vocab::emote_anim::EmotePosture;
        for status in [
            animation::ATTACK,
            animation::DEFEATED,
            animation::DEATH,
            animation::CHOCOBO,
            animation::HEALING,
            animation::SYNTH,
            animation::RANGED,
            animation::FISHING_START,
            animation::MOUNT,
        ] {
            assert_eq!(emote_posture(status), None, "status {status}");
        }
        for (status, posture) in [
            (animation::NONE, EmotePosture::Standing),
            (animation::EVENT, EmotePosture::Standing),
            (animation::SIT, EmotePosture::Ground),
            (animation::SITCHAIR_FIRST, EmotePosture::Chair),
            (animation::SITCHAIR_LAST, EmotePosture::Chair),
        ] {
            assert_eq!(emote_posture(status), Some(posture), "status {status}");
        }

        const SELF: u32 = 1;
        const OTHER: u32 = 2;
        let mut snap = kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(SELF),
            ..Default::default()
        };
        assert!(may_emote(&snap, SELF));
        snap.self_server_status = animation::ATTACK;
        assert!(!may_emote(&snap, SELF));
        assert!(may_emote(&snap, OTHER), "not in the snapshot");

        let mut other = alter_ego(OTHER, animation::NONE);
        other.char_flags.trust = false;
        snap.entities.push(other);
        assert!(may_emote(&snap, OTHER));
        snap.entities[0].animation = animation::HEALING;
        assert!(!may_emote(&snap, OTHER));
        snap.entities[0].animation = animation::NONE;
        snap.entities[0].costume = Some(300);
        assert!(!may_emote(&snap, OTHER), "costume");
        snap.entities[0].costume = None;
        snap.entities[0].look = Some(kuluu_snapshot::EntityLook::Standard { modelid: 300 });
        assert!(!may_emote(&snap, OTHER), "model look");
        for look in [
            kuluu_snapshot::EntityLook::Appearance { modelid: 1977 },
            kuluu_snapshot::EntityLook::InitializedAppearance { modelid: 1977 },
        ] {
            snap.entities[0].look = Some(look);
            assert!(may_emote(&snap, OTHER), "{look:?}");
        }
    }

    #[test]
    fn only_some_npc_models_share_emote_files() {
        use kuluu_snapshot::EntityLook;
        let standard = |modelid| body_stage::shared_emote_base(&EntityLook::Standard { modelid });
        let automaton =
            |modelid| body_stage::shared_emote_base(&EntityLook::InitializedAppearance { modelid });
        assert_eq!(standard(24), Some(57_305));
        assert_eq!(standard(1977), None);
        for modelid in [1976, 1995, 2003, 2010] {
            assert_eq!(automaton(modelid), Some(57_241), "model {modelid}");
        }
        for modelid in [24, 1975, 1996, 2002, 2011] {
            assert_eq!(automaton(modelid), None, "model {modelid}");
        }
    }

    /// The pet of a standing performer takes the emote. Pose changes and the cast of a running
    /// event stop the packet's motion, and a job emote, /aim, a seat or an alter ego give no pet.
    #[test]
    fn the_pet_of_a_standing_performer_plays_its_shared_emote_file() {
        use ffxi_proto::decode::animation;
        use ffxi_vocab::emote_anim::{AIM, JOB_FIRST};
        const PLAYER: u32 = 1;
        const PET: u32 = 2;
        const PLAYER_INDEX: u16 = 0x401;
        const PET_INDEX: u16 = 0x701;
        const CHEER: u16 = 12;
        const AUTOMATON_CHEER_FILE: u32 = 57_242;

        let mut state = kuluu_render_core::snapshot::SceneState::default();
        let mut player = alter_ego(PLAYER, animation::NONE);
        player.act_index = PLAYER_INDEX;
        player.char_flags.trust = false;
        let mut pet = alter_ego(PET, animation::NONE);
        pet.act_index = PET_INDEX;
        pet.char_flags.trust = false;
        state.snapshot.entities = vec![player, pet];
        state.snapshot.entity_masters = vec![kuluu_snapshot::EntityMaster {
            act_index: PET_INDEX,
            master_act_index: PLAYER_INDEX,
        }];

        let snap = &mut state.snapshot;
        assert_eq!(emote_pet(snap, PLAYER, CHEER, false), Some(PET));
        assert_eq!(emote_pet(snap, PLAYER, CHEER, true), None, "event");
        assert_eq!(emote_pet(snap, PLAYER, AIM, false), None);
        assert_eq!(emote_pet(snap, PLAYER, JOB_FIRST, false), None);
        assert_eq!(
            emote_pet(snap, PET, CHEER, false),
            None,
            "no pet of its own"
        );
        snap.entities[0].animation = animation::SIT;
        assert_eq!(emote_pet(snap, PLAYER, CHEER, false), None, "seated");
        snap.entities[0].animation = animation::NONE;
        snap.entities[0].char_flags.trust = true;
        assert_eq!(emote_pet(snap, PLAYER, CHEER, false), None, "alter ego");
        snap.entities[0].char_flags.trust = false;

        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = emote_dispatch_app();
        app.insert_resource(state);
        let player = app.world_mut().spawn_empty().id();
        let pet = app
            .world_mut()
            .spawn(kuluu_render_core::components::LookComp(
                kuluu_snapshot::EntityLook::InitializedAppearance { modelid: 1977 },
            ))
            .id();
        let mut tracked = app
            .world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>();
        tracked.by_id.insert(PLAYER, player);
        tracked.by_id.insert(PET, pet);
        let body = kuluu_render_actors::ffxi_actor_render::render_actor_with_routines_for_test(
            PLAYER,
            HashMap::new(),
        );
        let body = app.world_mut().spawn((ChildOf(player), body)).id();

        let cheer = |app: &mut App| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::EntityEmoted {
                    actor_id: PLAYER,
                    target_id: 0,
                    emote_id: CHEER,
                    param: 0,
                    mode: ffxi_proto::map::emote::mode::MOTION,
                    event_actor: None,
                    alter_egos: [0; 5],
                });
            app.update();
            std::mem::take(&mut app.world_mut().resource_mut::<ActionDatCache>().pending)
                .into_iter()
                .map(|(file_id, _)| file_id)
                .collect::<Vec<_>>()
        };
        assert_eq!(cheer(&mut app), [AUTOMATON_CHEER_FILE]);

        let set_pose = |app: &mut App, draws, sits_down| {
            let mut actor = app
                .world_mut()
                .get_mut::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(body)
                .expect("the performer body");
            kuluu_render_actors::ffxi_actor_render::test_support::set_pose_change_for_test(
                &mut actor, draws, sits_down,
            );
        };
        set_pose(&mut app, true, false);
        assert!(cheer(&mut app).is_empty(), "weapon draw");
        set_pose(&mut app, false, true);
        assert!(cheer(&mut app).is_empty(), "sitting down");
        set_pose(&mut app, false, false);
        app.update();
        let held = std::mem::take(&mut app.world_mut().resource_mut::<ActionDatCache>().pending);
        assert_eq!(
            held.iter().map(|(file_id, _)| *file_id).collect::<Vec<_>>(),
            [AUTOMATON_CHEER_FILE],
            "the held emote plays after the change"
        );
        app.update();
        assert!(app.world().resource::<ActionDatCache>().pending.is_empty());

        set_pose(&mut app, false, true);
        assert!(cheer(&mut app).is_empty());
        set_pose(&mut app, true, false);
        app.update();
        assert!(
            app.world().resource::<ActionDatCache>().pending.is_empty(),
            "a draw drops the held emote"
        );
        set_pose(&mut app, false, false);

        // The status that will seat the performer has arrived and the body still stands: the
        // emote is answered standing, and one whose motion is not loaded is not played.
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .entities[0]
            .animation = animation::SIT;
        assert!(cheer(&mut app).is_empty(), "sit-down pending");
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .entities[0]
            .animation = animation::NONE;

        app.insert_resource(
            kuluu_render_actors::event_other_pcs::EventOtherPcHide::with_mode(0)
                .with_participant(PLAYER),
        );
        assert!(cheer(&mut app).is_empty(), "in the cast of the event");
    }

    #[test]
    fn a_turn_routine_keeps_the_waist_role_in_every_stance() {
        use kuluu_snapshot::EntityKind;
        for routine in [*b"@tl0", *b"@tr0", actor_state::WORK_ROUTINE] {
            assert!(!stance_gates_routine_waist(routine, EntityKind::Npc));
        }
        assert!(stance_gates_routine_waist(*b"em06", EntityKind::Npc));
        assert!(!stance_gates_routine_waist(*b"em06", EntityKind::Pc));
    }

    fn may_emote(snap: &kuluu_snapshot::SceneSnapshot, id: u32) -> bool {
        performer_may_emote(snap, id, server_animation(snap, id))
    }

    #[derive(Resource, Default)]
    struct CapturedMotionDone(Vec<CutsceneMotionDone>);

    fn alter_ego(id: u32, animation: u8) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Pet,
            name: None,
            pos: Default::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: kuluu_snapshot::CharFlags {
                trust: true,
                ..Default::default()
            },
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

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
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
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
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::EntityEmoted {
                actor_id,
                target_id: 0,
                emote_id: 40,
                param: 0,
                mode: ffxi_proto::map::emote::mode::MOTION,
                event_actor,
                alter_egos: [0; 5],
            });
    }

    /// A trust with a model look takes its emote file from the race of its routine, plays
    /// nothing without one, and a body with waist motion asks for the waist file too
    /// (docs/charts/trust-emote-race-files.md). Skips without an install.
    #[test]
    fn a_model_look_alter_ego_defers_the_emote_files_of_its_race() {
        const PLAYER: u32 = 1;
        const TRUST: u32 = 2;
        const CHEER: u16 = 12;
        const GALKA_CHEER_FILE: u32 = 29_337;
        const HUME_MALE_CHEER_FILE: u32 = 10_057;
        const LONG_WAIST: u8 = 2;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(dll) = ffxi_dat::main_dll::MainDll::load(root.root()) else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = emote_dispatch_app();
        app.insert_resource(ActionMainDll(Some(Arc::new(dll))));
        let mut state = kuluu_render_core::snapshot::SceneState::default();
        state.snapshot.entities.push(alter_ego(TRUST, 0));
        app.insert_resource(state);

        let player = app
            .world_mut()
            .spawn(kuluu_render_core::components::LookComp(
                kuluu_snapshot::EntityLook::Equipped {
                    face: 0,
                    race: HUME_MALE_LOOK_RACE,
                    head: 0,
                    body: 0,
                    hands: 0,
                    legs: 0,
                    feet: 0,
                    main: 0,
                    sub: 0,
                    ranged: 0,
                },
            ))
            .id();
        let trust = app
            .world_mut()
            .spawn(kuluu_render_core::components::LookComp(
                kuluu_snapshot::EntityLook::Standard { modelid: 3028 },
            ))
            .id();
        let mut tracked = app
            .world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>();
        tracked.by_id.insert(PLAYER, player);
        tracked.by_id.insert(TRUST, trust);

        let cheer = |app: &mut App| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::EntityEmoted {
                    actor_id: PLAYER,
                    target_id: 0,
                    emote_id: CHEER,
                    param: 0,
                    mode: ffxi_proto::map::emote::mode::MOTION,
                    event_actor: None,
                    alter_egos: [TRUST, 0, 0, 0, 0],
                });
            app.update();
            std::mem::take(&mut app.world_mut().resource_mut::<ActionDatCache>().pending)
                .into_iter()
                .map(|(file_id, dispatch)| (file_id, dispatch.companion_file()))
                .collect::<Vec<_>>()
        };

        assert_eq!(cheer(&mut app), [(HUME_MALE_CHEER_FILE, None)]);

        let set_status = |app: &mut App, id: u32, status: u8| {
            let snap = &mut app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot;
            if id == PLAYER {
                snap.self_char_id = Some(PLAYER);
                snap.self_server_status = status;
            } else {
                snap.entities[0].animation = status;
            }
        };

        app.world_mut()
            .entity_mut(trust)
            .insert(body_stage::BodyRace(8));
        assert_eq!(
            cheer(&mut app),
            [(HUME_MALE_CHEER_FILE, None), (GALKA_CHEER_FILE, None)]
        );

        // An engaged performer stops the alter ego too, and an engaged alter ego alone does not.
        use ffxi_proto::decode::animation;
        set_status(&mut app, PLAYER, animation::ATTACK);
        assert!(cheer(&mut app).is_empty());
        set_status(&mut app, PLAYER, animation::NONE);
        set_status(&mut app, TRUST, animation::ATTACK);
        assert_eq!(
            cheer(&mut app),
            [(HUME_MALE_CHEER_FILE, None), (GALKA_CHEER_FILE, None)]
        );
        // A seated performer has no cheer, and the alter ego stands.
        set_status(&mut app, PLAYER, animation::SIT);
        assert_eq!(cheer(&mut app), [(GALKA_CHEER_FILE, None)]);
        set_status(&mut app, PLAYER, animation::NONE);
        set_status(&mut app, TRUST, animation::NONE);

        let mut body = kuluu_render_actors::ffxi_actor_render::render_actor_with_routines_for_test(
            TRUST,
            HashMap::new(),
        );
        kuluu_render_actors::ffxi_actor_render::test_support::set_body_armour_waist_for_test(
            &mut body, LONG_WAIST,
        );
        app.world_mut().spawn((ChildOf(trust), body));
        assert_eq!(
            cheer(&mut app),
            [
                (HUME_MALE_CHEER_FILE, None),
                (
                    GALKA_CHEER_FILE,
                    emote_waist_file(GALKA_CHEER_FILE, LONG_WAIST)
                ),
            ]
        );
    }

    #[test]
    fn the_waist_byte_picks_the_second_emote_file() {
        const FILE: u32 = 29_337;
        assert_eq!(emote_waist_file(FILE, 0), None);
        assert_eq!(emote_waist_file(FILE, 1), Some(FILE + 64));
        assert_eq!(emote_waist_file(FILE, 2), Some(FILE + 128));
        assert_eq!(emote_waist_file(FILE, 0x80), None);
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
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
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

    /// An event emote plays its weapon routine, but kuluu-session arms the 0x99 hold under the
    /// weapon-free routine, so the finish report names that key and not the routine's own name.
    #[test]
    fn a_routine_with_a_motion_key_reports_done_under_that_key() {
        use ffxi_vocab::emote_anim::{emote_routine, hurray_routine, HURRAY};
        let weapon = (0..=u8::MAX)
            .find(|&w| hurray_routine(Some(w)) != hurray_routine(None))
            .expect("a weapon changes the /hurray routine");
        let emote = EmoteRoutines::resolve(
            HURRAY,
            0,
            ffxi_vocab::emote_anim::PerformerWeapons {
                main_motion: Some(weapon),
                ..Default::default()
            },
            Default::default(),
        )
        .expect("hurray resolves");
        assert_eq!(
            emote.routine,
            hurray_routine(Some(weapon)),
            "the weapon routine plays"
        );
        assert_eq!(
            Some(emote.motion_key),
            emote_routine(HURRAY, 0).map(|(_, key)| key),
            "the report key is the one the session arms"
        );

        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CapturedMotionDone>()
            .add_systems(
                Update,
                (tick_active_schedulers, capture_motion_done).chain(),
            );
        let actor = kuluu_snapshot::CutsceneActor::LocalPlayer;
        let mut sched = ActiveScheduler::from_scheduler(&make_scheduler(
            emote.routine,
            vec![stage(0, StageKind::SoundOnCaster, 0x53, *b"snd1")],
        ));
        sched.cutscene_motion_actor = Some(actor);
        sched.cutscene_motion_key = Some(emote.motion_key);
        app.world_mut().spawn(ActiveSchedulers::one(sched));
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(0.1));
        app.update();
        assert_eq!(
            app.world().resource::<CapturedMotionDone>().0,
            vec![CutsceneMotionDone {
                actor,
                key: emote.motion_key
            }]
        );
    }

    /// Steps an event emote made of `stages` in 1 s frames and returns the time of its finish
    /// report.
    fn event_emote_report_secs(stages: Vec<TimedStage>) -> Option<u32> {
        const LIMIT_SECS: u32 = 5;
        const WAVE_ROUTINE: [u8; 4] = *b"em02";
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CapturedMotionDone>()
            .add_systems(
                Update,
                (tick_active_schedulers, capture_motion_done).chain(),
            );
        let mut sched = ActiveScheduler::from_scheduler(&make_scheduler(WAVE_ROUTINE, stages));
        sched.cutscene_motion_actor = Some(kuluu_snapshot::CutsceneActor::LocalPlayer);
        sched.cutscene_motion_key = Some(WAVE_ROUTINE);
        app.world_mut().spawn(ActiveSchedulers::one(sched));
        (1..=LIMIT_SECS).find(|_| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs(1));
            app.update();
            !app.world().resource::<CapturedMotionDone>().0.is_empty()
        })
    }

    /// The event wait after an emote (0x99) ends when the emote has started, unless a busy stage
    /// of its routine holds the actor. In zone 261 event 36 the wave, the nod and the blush have
    /// none and the script goes on at once; a gathering emote has 0x1F for 180 frames and its
    /// event stays open that long
    /// (docs/event-emote-wait-rule-implement-084c-w256-20261225.json).
    #[test]
    fn an_event_emote_holds_its_event_only_for_its_busy_stages() {
        const BUSY_FOR: u8 = 0x1F;
        const BUSY_FRAMES: i16 = 180;
        const WAVE_FRAMES: u32 = 148;
        let motion = |end: u32| {
            vec![
                stage(0, StageKind::Motion, 0x05, *b"wav?"),
                stage(end, StageKind::SoundOnCaster, 0x53, *b"snd1"),
            ]
        };
        assert_eq!(
            event_emote_report_secs(motion(WAVE_FRAMES)),
            Some(1),
            "the wave still plays, and the event goes on"
        );

        let mut busy = stage(0, StageKind::BusyFor, BUSY_FOR, [0; 4]);
        busy.stage.duration_frames = BUSY_FRAMES;
        let mut gathering = motion(0);
        gathering.push(busy);
        assert_eq!(
            event_emote_report_secs(gathering),
            Some(3),
            "every stage has run, and the busy stage still holds the event"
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

    // 0x5F StopRoutine drops the named entry on its own actor and only that one. The static
    // reading (handler 0x10059B95, walker 0x10056EB0) predicted a stop on every actor, but the
    // paired trial in docs/party-scheduler-timing-paired-observations-20261202.json case a shows
    // a second actor's same routine outliving the first actor's stop in both clients.
    #[test]
    fn stop_routine_stage_removes_only_the_named_entry() {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .add_systems(
                Update,
                (tick_active_schedulers, dispatch_routine_control_stages).chain(),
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

    // A SCHEDULOR lookup with the global tree searches the actor's own routines first; the own
    // tree wins a tie.
    #[test]
    fn cutscene_motion_lookup_prefers_the_actors_own_routines() {
        let own_sched = make_scheduler(*b"bind", vec![]);
        let mut own = HashMap::new();
        own.insert(ffxi_dat::datid::DatId::from_name(b"bind"), own_sched);
        let global = vec![
            make_scheduler(*b"wash", vec![]),
            make_scheduler(
                *b"bind",
                vec![stage(1, StageKind::StopRoutine, 0x5F, *b"x000")],
            ),
        ];
        let no_global = cutscene_motion_lookup(Some(&own), None);
        assert!(
            no_global.get(b"wash").is_none(),
            "a class without the global search cannot find a global-only key"
        );
        let player = cutscene_motion_lookup(Some(&own), Some(&global));
        assert!(player.get(b"wash").is_some(), "the global tree is searched");
        assert!(
            player.get(b"bind").unwrap().stages.is_empty(),
            "own tree wins a tie"
        );
        let bare = cutscene_motion_lookup(None, Some(&global));
        assert!(bare.get(b"wash").is_some());
    }

    #[test]
    fn an_owned_event_routine_takes_its_sub_routines_from_the_global_tree() {
        let pose = make_scheduler(
            *b"cabk",
            vec![stage(0, StageKind::SubRoutine, 0x57, *b"aura")],
        );
        let own = HashMap::from([(ffxi_dat::datid::DatId::from_name(b"cabk"), pose)]);
        let light =
            |name| make_scheduler(name, vec![stage(0, StageKind::Particle, 0x02, *b"bk00")]);
        let global = [light(*b"aura"), light(*b"wash")];
        let has_light = |routine: Option<ActiveScheduler>| {
            let stages = routine.expect("the actor owns the key").stages;
            stages.iter().any(|t| t.stage.kind == StageKind::Particle)
        };
        assert!(has_light(owned_ext_routine(&own, Some(&global), b"cabk")));
        assert!(!has_light(owned_ext_routine(&own, None, b"cabk")));
        assert!(owned_ext_routine(&own, Some(&global), b"wash").is_none());
    }

    // The model class picks the routine start: standard and equipped models (look types 0 and 1,
    // vtable 0x10331F40 slot +0x298 = 0x100CEE40) search the global Scheduler tree; the other
    // classes (vtable 0x10330D58/0x10331288/0x10331AA0, 0x10084C30) search only their own root
    // (docs/s2c-038-routine-lookup-research-20261206.md).
    #[test]
    fn standard_and_equipped_models_search_the_global_scheduler_tree() {
        let standard = kuluu_snapshot::EntityLook::Standard { modelid: 141 };
        let equipped = kuluu_snapshot::EntityLook::Equipped {
            face: 0,
            race: 1,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        let door = kuluu_snapshot::EntityLook::Door {
            size: 2,
            door_id: None,
        };
        let transport = kuluu_snapshot::EntityLook::Transport {
            size: 3,
            model_id: None,
            animation_start: None,
            travel_secs: None,
        };
        let appearance = kuluu_snapshot::EntityLook::Appearance { modelid: 1 };
        assert!(actor_searches_global(Some(&standard), false));
        assert!(actor_searches_global(Some(&equipped), true));
        assert!(!actor_searches_global(Some(&door), false));
        assert!(!actor_searches_global(Some(&transport), false));
        assert!(!actor_searches_global(Some(&appearance), false));
        assert!(actor_searches_global(None, true));
        assert!(!actor_searches_global(None, false));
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
                (tick_active_schedulers, dispatch_routine_control_stages).chain(),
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
        assert!(ActiveScheduler::from_tree(tree, from, b"lop1").is_some());
    }

    // A weapon DAT's draw routine (`!w01` of model 498) ends `lop0` and starts it again on
    // frame 0, so the two apply in the order they are written.
    #[test]
    fn a_stop_and_a_start_of_one_loop_on_the_same_frame_leave_it_running() {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .add_systems(
                Update,
                (tick_active_schedulers, dispatch_routine_control_stages).chain(),
            );
        let mut assets = ActionAssets::default();
        assets.routine_tree.push(
            vec![*b"_w00"],
            make_scheduler(*b"lop0", vec![stage(9, StageKind::Unknown, 0x00, [0; 4])]),
        );
        let draw = make_scheduler(
            *b"!w01",
            vec![
                stage(0, StageKind::StopLinkedRoutine, 0x85, *b"lop0"),
                stage(0, StageKind::StartLoopingRoutine, 0x73, *b"lop0"),
            ],
        );
        let actor = app
            .world_mut()
            .spawn((
                assets,
                ActiveSchedulers::one(ActiveScheduler::from_scheduler(&draw)),
            ))
            .id();
        for _ in 0..3 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / ROUTINE_FPS));
            app.update();
        }
        let running: Vec<[u8; 4]> = app
            .world()
            .entity(actor)
            .get::<ActiveSchedulers>()
            .map(|s| s.routine_names().collect())
            .unwrap_or_default();
        assert!(running.contains(b"lop0"), "{running:?}");
    }

    // Stage 0x73 starts the routine it names as a looping entry that restarts one reference
    // update after its end frame, and 0x5F ends the loop (docs/door-type-lamp-light-routines-static-research-20261205.md
    // rules 4 and 6). The name resolves through the entity's routine tree here.
    #[test]
    fn looping_start_stage_repeats_its_routine_until_stopped() {
        const END_FRAME: u32 = 10;
        const PERIOD: u32 = END_FRAME + 2;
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
                    dispatch_routine_control_stages,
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
                    stage(END_FRAME, StageKind::Unknown, 0x00, [0; 4]),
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
                ActiveSchedulers::one(
                    ActiveScheduler::from_scheduler(&start).with_model_root(Entity::PLACEHOLDER),
                ),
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
            app.world().get::<ActiveSchedulers>(actor).map(|s| s
                .routines
                .iter()
                .find(|r| r.name == *b"lton")
                .and_then(|r| r.model_root)),
            Some(Some(Entity::PLACEHOLDER)),
            "the loop belongs to the model that started it"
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
        use kuluu_render_core::test_support::SELF_ID;
        const FIRST_ANGLE: f32 = 30.0;
        const SECOND_ANGLE: f32 = -90.0;
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<SelfAuthoredHeading>()
            .add_systems(
                Update,
                (
                    tick_active_schedulers,
                    dispatch_routine_control_stages,
                    spawn_actor_rotation_drives,
                    tick_actor_rotation_drives,
                )
                    .chain(),
            );
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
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
                .drives()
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
                .drives()
                .len(),
            1
        );
        let expected = heading_of(kuluu_render_actors::rotation_drives::authored_radians(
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
        use kuluu_render_core::test_support::SELF_ID;
        const STEP_DEGREES: f32 = 45.0;
        for has_target in [true, false] {
            let mut app = App::new();
            app.add_message::<SchedulerStageEvent>()
                .add_message::<CutsceneMotionDone>()
                .init_resource::<Time>()
                .init_resource::<kuluu_render_core::snapshot::SceneState>()
                .add_systems(
                    Update,
                    (tick_active_schedulers, queue_turns_from_stages).chain(),
                );
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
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

    #[test]
    fn a_blink_hold_stage_holds_only_while_its_routine_runs_it() {
        let mut hold = stage(6, StageKind::BlinkHold, 0xB5, *b"    ");
        hold.stage.duration_frames = 24;
        let mut scheds = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"dead",
            vec![hold],
        )));
        for (frame, held) in [(5u32, false), (6, true), (29, true), (30, false)] {
            assert_eq!(
                scheds.routines[0].blink_held_at(frame),
                held,
                "frame {frame}"
            );
        }
        scheds.routines[0].elapsed = 6.0 / ROUTINE_FPS;
        assert!(scheds.holds_blink_now());
        scheds.routines.clear();
        assert!(
            !scheds.holds_blink_now(),
            "a stopped routine releases the hold"
        );
    }

    /// Two instances of one routine running at once must keep separate look-lock identities: retiring
    /// the older one cannot disable the newer one's interval, and a later run gets fresh state rather
    /// than inheriting a released anchor.
    #[test]
    fn overlapping_look_locks_keep_instance_identity_after_retirement() {
        use kuluu_render_actors::look_at_gates::{
            advance_look_at_locks, LOCK_WATCHDOG_DISTANCE_YALMS,
        };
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
        assert!(kuluu_render_actors::look_at_gates::advance_look_at_locks(
            &mut tasks,
            &open,
            Vec2::ZERO
        ));
        assert_eq!(tasks.len(), 2);
    }

    // 0x2E is the movement twin of 0x59: same interval rules, a different lock. Only an item task
    // graph holds a player with it (`ActiveSchedulers::item_movement_locked_now`).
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

    fn vis_stage(frame: u32, hidden: bool, slot: u16, if_engaged: bool, dur: i16) -> TimedStage {
        let mut t = stage(frame, StageKind::SetModelVisibility, 0x75, *b"    ");
        t.stage.duration_frames = dur;
        t.stage.model_visibility = Some(ModelVisibility {
            hidden,
            slot,
            if_engaged,
        });
        t
    }

    fn vis_slots_at(stages: Vec<TimedStage>, secs: f32, engaged: bool) -> [bool; 10] {
        let mut scheds = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"cate", stages,
        )));
        for r in &mut scheds.routines {
            r.elapsed = secs;
        }
        scheds.hidden_model_slots_now(engaged)
    }

    // Handler 0x1005BE14: the hidden-slot set starts ranged-only (slot 2), and an idle routine
    // leaves it so.
    #[test]
    fn hidden_model_slots_start_with_the_ranged_default() {
        let idle = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"ini1",
            vec![stage(0, StageKind::AnimationLock, 0x59, *b"    ")],
        )));
        let mut want = [false; 10];
        want[2] = true;
        assert_eq!(idle.hidden_model_slots_now(false), want);
    }

    // Handler 0x1005BE14: duration 0 applies at once and never reverts.
    #[test]
    fn a_duration_zero_stage_sets_its_slot_for_good() {
        let hide = vec![vis_stage(0, true, 0, false, 0)];
        assert!(vis_slots_at(hide.clone(), 0.0, false)[0]);
        assert!(vis_slots_at(hide, 100.0, false)[0], "never reverts");
        let show = vec![vis_stage(0, false, 2, false, 0)];
        assert!(!vis_slots_at(show, 0.0, false)[2]);
    }

    // The timed task (0x10061960) hides the slot at stage start; a zero value shows it at
    // expiry. Duration 15 at the reference rate is 30 routine frames, 0.5 s.
    #[test]
    fn a_timed_value_zero_stage_hides_then_shows_at_expiry() {
        let gun = vec![vis_stage(0, false, 2, false, 15)];
        assert!(vis_slots_at(gun.clone(), 0.0, false)[2]);
        assert!(vis_slots_at(gun.clone(), 0.49, false)[2]);
        assert!(
            !vis_slots_at(gun.clone(), 0.51, false)[2],
            "shown at expiry"
        );
        assert!(!vis_slots_at(gun, 50.0, false)[2], "stays shown");
    }

    // A timed nonzero value hides with no revert, and any nonzero value counts (the DAT
    // payload decode folds it to `hidden`).
    #[test]
    fn a_timed_nonzero_stage_stays_hidden() {
        let hide = vec![vis_stage(0, true, 1, false, 15)];
        assert!(vis_slots_at(hide.clone(), 0.1, false)[1]);
        assert!(vis_slots_at(hide, 50.0, false)[1]);
    }

    #[test]
    fn if_engaged_stages_apply_only_to_an_engaged_actor() {
        let engaged_only = vec![vis_stage(0, true, 0, true, 0)];
        assert!(!vis_slots_at(engaged_only.clone(), 1.0, false)[0]);
        assert!(vis_slots_at(engaged_only, 1.0, true)[0]);
    }

    // The reference tags parts wep0..wep9: slots 5 to 9 apply, slot 10 and above has no part.
    #[test]
    fn slots_up_to_nine_apply_and_larger_ones_are_ignored() {
        let stages = vec![
            vis_stage(0, true, 9, false, 0),
            vis_stage(0, true, 10, false, 0),
            vis_stage(0, true, 0x8000, false, 0),
        ];
        let hidden = vis_slots_at(stages, 0.0, false);
        assert!(hidden[9]);
        assert_eq!(
            hidden.iter().filter(|h| **h).count(),
            2,
            "slot 2 and slot 9"
        );
    }

    #[test]
    fn the_later_stage_wins_a_slot() {
        let stages = vec![
            vis_stage(0, true, 0, false, 0),
            vis_stage(10, false, 0, false, 0),
        ];
        assert!(vis_slots_at(stages.clone(), 0.0, false)[0]);
        assert!(!vis_slots_at(stages, 10.0 / ROUTINE_FPS, false)[0]);
    }

    // The stored duration scales with the routine time scale (stage+6 times +0x9C).
    #[test]
    fn the_timed_end_scales_with_the_time_scale() {
        use kuluu_render_actors::routine_timeline::VISIBILITY_SLOTS;
        let sched = ActiveScheduler::from_scheduler(&make_scheduler(
            *b"cate",
            vec![vis_stage(0, false, 2, false, 15)],
        ));
        let at = |frame: u32, scale: f32| {
            let mut state = [None; VISIBILITY_SLOTS];
            sched.fold_visibility_state_at(frame, false, scale, &mut state);
            state[2]
        };
        assert_eq!(at(40, 1.0), Some(false));
        assert_eq!(at(40, 2.0), Some(true), "60 frames at double scale");
    }

    // A one-frame 0x75 hide (Gumbah's `init` calls `wof4` for its slot 4 coupon) outlasts its
    // frame, and `won4` shows the prop again.
    #[test]
    fn one_frame_visibility_stages_fold_into_slot_state() {
        let mut scheds = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"wof4",
            vec![
                vis_stage(0, true, 4, false, 1),
                vis_stage(0, true, 0, false, 0),
            ],
        )));
        let mut state = [None; 10];
        scheds.fold_slot_toggles(false, &mut state);
        assert_eq!(state[4], Some(true));
        assert_eq!(state[0], Some(true));

        scheds.push(ActiveScheduler::from_scheduler(&make_scheduler(
            *b"won4",
            vec![vis_stage(0, false, 4, false, 1)],
        )));
        for r in &mut scheds.routines {
            r.elapsed = 0.1;
        }
        scheds.fold_slot_toggles(false, &mut state);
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
            reaction: Default::default(),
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
            reaction: Default::default(),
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
                    reaction: Default::default(),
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
                    reaction: Default::default(),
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
                reaction: Default::default(),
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
            reaction: Default::default(),
            resolution: 0,
            info,
            attacker_id: 0,
            offhand_context: Some(false),
        }
    }

    // docs/model-routine-condition-observations.json (op 0x11 is a bitwise AND):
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
            reaction: Default::default(),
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

    #[test]
    fn attacker_class_selector_reads_the_server_id_high_byte() {
        let ctx = |attacker_id| HitContext {
            reaction: Default::default(),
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
    fn a_spikes_kind_opens_its_sb_block_and_no_kind_opens_none() {
        let blocks: Vec<([u8; 4], u32)> = (1..=3)
            .map(|value| ([b's', b'b', b'0', b'0' + value as u8 - 1], value))
            .collect();
        let scheds = vec![wrapped_switch(
            *b"dam0",
            blocks
                .iter()
                .map(|&(name, value)| {
                    switch_case(HIT_FIELD_SPIKES_KIND, value, EQUALITY_TERMINATOR, name)
                })
                .collect(),
        )];
        let lookup = RoutineLookup::new().with_dat(&scheds);
        for (spikes_kind, expected) in [(0, Vec::new()), (1, vec![*b"sb00"]), (3, vec![*b"sb02"])] {
            let mut ctx = info_ctx(0);
            ctx.reaction.spikes_kind = spikes_kind;
            assert_eq!(
                evaluate_switch(&lookup, b"dam0", &ctx, UnknownFieldPolicy::Random),
                expected,
                "spikes_kind={spikes_kind}"
            );
        }
    }

    // The reaction kinds of the Enfire, Wind Knife +1 and Blaze Spikes packets
    // (docs/reaction-effect-lookup-implement-084c-w519-20261225.json) against ROM/0/0.DAT.
    #[test]
    fn real_dat_reaction_kinds_select_their_routines() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loc = root.resolve(GLOBAL_EFFECT_DIR_FILE_ID).expect("global DAT");
        let bytes = std::fs::read(loc.path_under(&root)).expect("global DAT bytes");
        let (schedulers, _assets, _report, _cameras) = parse_action_bytes_reporting(&bytes);
        let lookup = RoutineLookup::new().with_dat(&schedulers);
        let cases: [(u8, u8, &[[u8; 4]], &[[u8; 4]]); 4] = [
            (0, 0, &[], &[*b"damg"]),
            (1, 0, &[*b"wapr", *b"hit3"], &[*b"damg"]),
            (3, 0, &[*b"wapr", *b"hit9"], &[*b"damg"]),
            (0, 1, &[], &[*b"sb00", *b"damg"]),
        ];
        for (add_effect_kind, spikes_kind, atpr, dam0) in cases {
            let ctx = HitContext {
                reaction: kuluu_snapshot::ResultReaction {
                    add_effect_kind,
                    spikes_kind,
                },
                resolution: 0,
                info: 0,
                attacker_id: 0,
                offhand_context: Some(false),
            };
            assert_eq!(
                evaluate_switch(&lookup, b"atpr", &ctx, UnknownFieldPolicy::Match),
                atpr,
                "atpr add_effect={add_effect_kind} spikes={spikes_kind}"
            );
            assert_eq!(
                evaluate_switch(&lookup, b"dam0", &ctx, UnknownFieldPolicy::Random),
                dam0,
                "dam0 add_effect={add_effect_kind} spikes={spikes_kind}"
            );
        }
    }

    #[test]
    fn each_swing_of_a_round_takes_its_own_reaction_kinds() {
        let fire = kuluu_snapshot::ResultReaction {
            add_effect_kind: 1,
            spikes_kind: 0,
        };
        let spikes = kuluu_snapshot::ResultReaction {
            add_effect_kind: 0,
            spikes_kind: 1,
        };
        let none = kuluu_snapshot::ResultReaction::default();
        let mut reactions = MeleeReactions::default();
        reactions.park(1, &[fire, spikes]);
        assert_eq!(reactions.next_swing(1, false), fire);
        assert_eq!(reactions.next_swing(1, true), spikes);
        assert_eq!(reactions.next_swing(1, true), none);
        reactions.park(1, &[spikes]);
        assert_eq!(reactions.next_swing(1, false), spikes);
        assert_eq!(
            reactions.next_swing(1, false),
            none,
            "a round with no kinds"
        );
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
            material_count: 1,
            texture_name: [b' '; 16],
            entries: Vec::new(),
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

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn offhand_context_is_unclassified_on_an_unmeasured_install() {
        let install = SynthInstall::new("ruleless", true, None);
        assert!(install.root.profile().known.is_none());
        let look = kuluu_snapshot::EntityLook::Equipped {
            face: 0,
            race: *kuluu_render_actors::look_resolver::PC_LOOK_RACES.start(),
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

        let critical = u32::from(ffxi_proto::melee::INFO_CRITICAL_HIT);
        let defeated = u32::from(ffxi_proto::melee::INFO_DEFEATED);
        for offhand in [false, true] {
            for info in [0, critical, defeated, critical | defeated] {
                let ctx = HitContext {
                    reaction: Default::default(),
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
                    reaction: Default::default(),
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
                    reaction: Default::default(),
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
                    reaction: Default::default(),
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
                    reaction: Default::default(),
                    resolution: 4,
                    info: 0,
                    attacker_id: 0,
                    offhand_context: Some(false),
                },
                UnknownFieldPolicy::Random
            ),
            vec![*b"gur1"]
        );
        for (attacker_id, expected) in [
            (0, *b"hi14"),
            (ffxi_dat::npc_names::compose_id(0, 1), *b"hi29"),
        ] {
            assert_eq!(
                evaluate_switch(
                    &lookup,
                    b"crtl",
                    &HitContext {
                        reaction: Default::default(),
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
        let race = *kuluu_render_actors::look_resolver::PC_LOOK_RACES.start();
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
            kuluu_render_actors::look_resolver::offhand_model_id(
                &dll,
                OFFHAND_PINNED_TAGGED_MODEL,
                race
            ),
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
                            reaction: Default::default(),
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

    #[test]
    fn a_follow_up_swing_takes_the_voice_routines_hand_weapon_show() {
        let call = |id| stage(0, StageKind::SubRoutine, 0x03, id);
        let swing = *b"bti0";
        let dat = [make_scheduler(*b"atk0", vec![call(*b"hwat")])];
        let lookup = RoutineLookup::new().with_dat(&dat);
        assert_eq!(
            swing_start_routines(&lookup, swing, false),
            [*b"atk0", swing]
        );
        assert_eq!(
            swing_start_routines(&lookup, swing, true),
            [swing, *b"hwat"]
        );
        let silent = [make_scheduler(*b"atk0", vec![call(*b"vatk")])];
        let lookup = RoutineLookup::new().with_dat(&silent);
        assert_eq!(swing_start_routines(&lookup, swing, true), [swing]);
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
        assert_eq!(kuluu_render_actors::ffxi_actor_render::FRAME_RATE, 30.0);
        assert_eq!(
            ROUTINE_FPS,
            SKELETON_FRAME_DIVISOR * kuluu_render_actors::ffxi_actor_render::FRAME_RATE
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
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<ActionDatCache>()
            .add_systems(Update, dispatch_level_up);

        let player = app.world_mut().spawn(Transform::default()).id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(PLAYER, player);

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
                ffxi_vocab::emote_anim::PerformerWeapons {
                    main_motion: weapon,
                    ..Default::default()
                },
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
        assert_eq!(
            ffxi_vocab::emote_anim::emote_routine(39, 0),
            Some((4, *b"em07")),
            "the event-only rx0?, rs0?, rx2? routine"
        );
        assert_eq!(ffxi_vocab::emote_anim::emote_routine(69, 0), None, "id gap");
    }

    #[test]
    fn bell_note_job_and_ranged_weapon_pick_the_emote_routine() {
        use ffxi_vocab::emote_anim::{
            emote_routine, emote_routine_with_weapon, job_of_emote, PerformerWeapons, AIM,
            AIM_WITHOUT_WEAPON, BELL, BELL_NOTE_MAX, JOB_FIRST, JOB_LAST,
        };
        assert_eq!(emote_routine(BELL, 0), Some((13, *b"em00")), "C3");
        assert_eq!(emote_routine(BELL, 12), Some((14, *b"em04")), "C4");
        assert_eq!(emote_routine(BELL, BELL_NOTE_MAX), Some((16, *b"em00")));
        assert_eq!(emote_routine(BELL, BELL_NOTE_MAX + 1), None);
        assert_eq!(emote_routine(97, 0), None, "an unknown id plays nothing");

        assert_eq!(emote_routine(JOB_FIRST, 0), Some((17, *b"em00")), "war");
        assert_eq!(emote_routine(JOB_FIRST + 2, 2), Some((18, *b"em00")), "whm");
        assert_eq!(emote_routine(JOB_LAST, 21), Some((27, *b"em01")), "run");
        assert_eq!(job_of_emote(JOB_FIRST + 2), Some(3));
        assert_eq!(job_of_emote(BELL), None);

        assert_eq!(emote_routine(AIM, AIM_WITHOUT_WEAPON), None);
        let aim = |ranged_range_byte| {
            emote_routine_with_weapon(
                AIM,
                17174,
                PerformerWeapons {
                    ranged_range_byte,
                    ..Default::default()
                },
            )
        };
        assert_eq!(aim(Some(6)), Some((28, *b"em00")), "bow");
        assert_eq!(aim(Some(3)), Some((28, *b"em01")), "gun, crossbow");
        assert_eq!(aim(Some(4)), Some((28, *b"em02")), "thrown");
    }

    /// The job file halves name chunks alike, so a job's parse must not hold the other job's.
    #[test]
    fn a_job_emote_parse_keeps_only_that_jobs_directory() {
        use ffxi_dat::chunk::{Chunk, ChunkNode};
        fn node(name: &[u8; 4], children: Vec<ChunkNode<'static>>) -> ChunkNode<'static> {
            ChunkNode {
                chunk: Chunk {
                    name: *name,
                    kind: 0,
                    data: &[],
                    offset: 0,
                    packed_header: 0,
                },
                children,
            }
        }
        let job = |name| node(name, vec![node(b"kill", Vec::new())]);
        let mut tree = node(
            b"root",
            vec![node(
                b"hm_e",
                vec![node(b"em00", Vec::new()), job(b"whm0"), job(b"blm0")],
            )],
        );
        keep_job_directory(&mut tree, 3);
        let kept: Vec<[u8; 4]> = tree.children[0]
            .children
            .iter()
            .map(|c| c.chunk.name)
            .collect();
        assert_eq!(kept, [*b"em00", *b"whm0"]);
        assert_eq!(job_emote_key(10073, 3) & ((1 << FILE_ID_BITS) - 1), 10073);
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
        let actor =
            kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_skeleton_clips(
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
                kuluu_render_core::components::WorldEntity {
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
        let step = std::time::Duration::from_secs_f32(
            1.0 / kuluu_render_actors::ffxi_actor_render::FRAME_RATE,
        );
        let ticks = ((end_frame as f32 / ROUTINE_FPS + POST_FINISH_TTL_SECS)
            * kuluu_render_actors::ffxi_actor_render::FRAME_RATE)
            .ceil() as u32;
        for _ in 0..ticks {
            app.world_mut().resource_mut::<Time>().advance_by(step);
            app.update();
        }

        let actor = app
            .world()
            .entity(child)
            .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>()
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
                .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>()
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
        app.init_resource::<kuluu_render_core::snapshot::EventLog>();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>();
        app.init_resource::<kuluu_render_actors::scene::TrackedEntities>();
        app.init_resource::<CutsceneActorState>();
        app.init_resource::<kuluu_render_core::entity_table::EntityTable>();
        app.add_systems(Update, release_cutscene_actors);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(GUARD_ID, parent);
        app.world_mut().resource_mut::<Time>().advance_by(step);
        app.update();

        let entity = app.world().entity(parent);
        assert!(!entity.contains::<ActiveSchedulers>());
        let actor = app
            .world()
            .entity(child)
            .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>()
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
            .spawn(
                kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_skeleton_clips(
                    NPC_ID, clips,
                ),
            )
            .id();
        let parent = app
            .world_mut()
            .spawn((
                kuluu_render_core::components::WorldEntity {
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
                1.0 / kuluu_render_actors::ffxi_actor_render::FRAME_RATE,
            ));
        app.update();
        let actor = app
            .world()
            .entity(child)
            .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>()
            .unwrap();
        assert!(actor.has_action(), "the Motion stage must start the pose");
        assert!(
            app.world().entity(parent).contains::<ActiveSchedulers>(),
            "the routine is still queued before the stop"
        );

        // The stop cue: kill the routine, clear the pose, strip the entity.
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorStopAction {
                    actor: kuluu_snapshot::CutsceneActor::Entity { server_id: NPC_ID },
                    key: None,
                },
            });
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(NPC_ID, parent);
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(
                1.0 / kuluu_render_actors::ffxi_actor_render::FRAME_RATE,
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
            .get_mut::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
            .unwrap();
        assert!(!actor.has_action(), "the stop cue clears the held pose");
        kuluu_render_actors::ffxi_actor_render::test_support::advance_actor_pose_standalone_locked(
            &mut actor, 1.0, false,
        );
        assert!(actor.is_pose_idle(), "one pose pass after the stop is idle");
    }

    /// Zone 243 event 10188: Hume male kneels with `sha0` of the 0x66 package file, and the script
    /// then stops camera routines such as `j106` on the player. Only a stop of `sha0` or of every
    /// routine ends the kneel.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn stop_action_cue_for_another_routine_keeps_the_event_kneel() {
        const PLAYER_ID: u32 = 0x0001_0F00;
        const HUME_M_KNEEL_FILE: u32 = 32721;
        const KNEEL: [u8; 4] = *b"sha0";
        const CAMERA_KEY: [u8; 4] = *b"j106";
        // sm0 lasts 0x68 routine frames before the looping sm1 stage starts.
        const PAST_THE_KNEEL_DOWN_TICKS: u32 = 120;

        let (Some(actor_bytes), Some(kneel_bytes)) = (
            read_dat(ffxi_dat::file_ids::HUME_M_SKELETON_FILE),
            read_dat(HUME_M_KNEEL_FILE),
        ) else {
            return;
        };
        let (_, actor_assets, _) = parse_action_bytes(&actor_bytes);
        let (schedulers, kneel_assets, _) = parse_action_bytes(&kneel_bytes);
        let mut active =
            ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(&schedulers), &KNEEL)
                .expect("the package holds sha0");
        active.cutscene_motion_actor = Some(kuluu_snapshot::CutsceneActor::LocalPlayer);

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
            .spawn(
                kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_skeleton_clips(
                    PLAYER_ID,
                    actor_assets.animations.clone(),
                ),
            )
            .id();
        let parent = app
            .world_mut()
            .spawn((
                kuluu_render_core::components::WorldEntity {
                    id: PLAYER_ID,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                Transform::default(),
                ActiveSchedulers::one(active),
                kneel_assets,
                ActionTarget(None),
            ))
            .id();
        app.world_mut().entity_mut(child).insert(ChildOf(parent));
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(PLAYER_ID, parent);

        let frame = std::time::Duration::from_secs_f32(
            1.0 / kuluu_render_actors::ffxi_actor_render::FRAME_RATE,
        );
        for _ in 0..PAST_THE_KNEEL_DOWN_TICKS {
            app.world_mut().resource_mut::<Time>().advance_by(frame);
            app.update();
        }
        let kneels = |app: &App| {
            app.world()
                .entity(child)
                .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>()
                .unwrap()
                .holds_unlimited_motion()
        };
        assert!(kneels(&app), "sha0 holds its looping sm1 stage");

        for (key, held) in [(Some(CAMERA_KEY), true), (Some(KNEEL), false)] {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene {
                    cue: CutsceneCue::ActorStopAction {
                        actor: kuluu_snapshot::CutsceneActor::Entity {
                            server_id: PLAYER_ID,
                        },
                        key,
                    },
                });
            app.world_mut().resource_mut::<Time>().advance_by(frame);
            app.update();
            assert_eq!(kneels(&app), held, "stop of {key:?}");
        }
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
        q_parent: Query<
            (Entity, Option<&ActiveSchedulers>),
            With<kuluu_render_core::components::WorldEntity>,
        >,
        q_children: Query<&Children>,
        mut q_actors: Query<&mut kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>,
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
                kuluu_render_actors::ffxi_actor_render::test_support::advance_actor_pose_standalone_locked(
                    &mut actor,
                    dt * kuluu_render_actors::ffxi_actor_render::FRAME_RATE,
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

    /// The `ati?` routines of model 268 (ROM/172/69.DAT) call `dada` at frames 32, 30 and 26.
    /// With one update each 2 ticks, the reference runs the 0x2B 14, 13 and 11 updates after the
    /// swing's first one (docs/charts/combat-counter-swing-start.md).
    #[test]
    fn a_swing_reaches_its_damage_callback_in_the_reference_update() {
        for (call, expected) in [(32, 14), (30, 13), (26, 11)] {
            let dat = vec![
                make_scheduler(
                    *b"ati0",
                    vec![stage(call, StageKind::SubRoutine, 0x03, *b"dada")],
                ),
                make_scheduler(
                    *b"dada",
                    vec![stage(4, StageKind::DamageCallback, 0x2B, *b"    ")],
                ),
            ];
            let lookup = RoutineLookup::new().with_dat(&dat);
            let swing = ActiveScheduler::effects_only_swing(&lookup, &[*b"ati0"], *b"ati0")
                .expect("the swing flattens");

            let mut app = App::new();
            app.add_message::<SchedulerStageEvent>()
                .add_message::<CutsceneMotionDone>()
                .init_resource::<Time>()
                .init_resource::<CapturedStages>()
                .add_systems(Update, (tick_active_schedulers, capture_stages).chain());
            app.world_mut().spawn(ActiveSchedulers::many(vec![swing]));
            let fired = (0..40).find(|_| {
                // A hair over two ticks, so float sums do not fall short of a frame.
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(std::time::Duration::from_micros(33_334));
                app.update();
                app.world()
                    .resource::<CapturedStages>()
                    .0
                    .iter()
                    .any(|ev| ev.stage.stage.kind == StageKind::DamageCallback)
            });
            assert_eq!(fired, Some(expected), "dada called at {call}");
        }
    }

    /// A counter's `dcnt` links `damg`, which links `chit` back, each with a 0x09 stage, and the
    /// reference runs a started routine's first update inside the start call
    /// (docs/charts/combat-counter-swing-start.md).
    #[test]
    fn a_chain_of_target_links_runs_in_the_update_of_its_first_stage() {
        const ATTACKER_ID: u32 = 8;
        const VICTIM_ID: u32 = 9;
        let routines = |name, stages| -> HashMap<_, _> {
            let routine = make_scheduler(name, stages);
            [(ffxi_dat::datid::DatId::from_name(&routine.name), routine)].into()
        };
        let dcnt = vec![make_scheduler(
            *b"dcnt",
            vec![stage(0, StageKind::SubRoutineOnTarget, 0x09, *b"damg")],
        )];

        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CapturedStages>()
            .init_resource::<TargetLinkCursor>()
            .add_systems(
                Update,
                (
                    tick_started_routines,
                    dispatch_target_routine_stages,
                    tick_started_routines,
                    dispatch_nested_target_routine_stages,
                    tick_started_routines,
                    capture_stages,
                )
                    .chain(),
            );
        let attacker = app.world_mut().spawn_empty().id();
        let victim = app.world_mut().spawn_empty().id();
        let chit = routines(
            *b"chit",
            vec![stage(0, StageKind::Particle, 0x02, *b"g012")],
        );
        let damg = routines(
            *b"damg",
            vec![stage(0, StageKind::SubRoutineOnTarget, 0x09, *b"chit")],
        );
        for (actor, id, routines) in [(attacker, ATTACKER_ID, chit), (victim, VICTIM_ID, damg)] {
            app.world_mut().spawn((
                ChildOf(actor),
                kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test(
                    id, routines,
                ),
            ));
        }
        let counter = ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(&dcnt), b"dcnt")
            .expect("dcnt flattens")
            .ticking_this_update()
            .with_target(Some(victim));
        app.world_mut()
            .entity_mut(attacker)
            .insert(ActiveSchedulers::many(vec![counter]));

        app.update();

        let captured = &app.world().resource::<CapturedStages>().0;
        assert!(
            captured
                .iter()
                .any(|ev| ev.actor == attacker && ev.stage.stage.kind == StageKind::Particle),
            "the linked routine's generator stage is written in the first update"
        );
    }

    /// Final Heaven's `tgt1` (ROM/185/73.DAT) starts the global `mdam` on its target. The
    /// callback is the action's own, so its results show and the target reacts
    /// (docs/charts/effects-target-damage-callback.md).
    #[test]
    fn a_damage_callback_started_on_the_target_reports_for_the_action() {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CapturedStages>()
            .init_resource::<TargetLinkCursor>()
            .add_systems(
                Update,
                (
                    tick_started_routines,
                    dispatch_target_routine_stages,
                    tick_started_routines,
                    capture_stages,
                )
                    .chain(),
            );
        let caster = app.world_mut().spawn_empty().id();
        let struck = app.world_mut().spawn_empty().id();
        let mdam = make_scheduler(
            *b"mdam",
            vec![stage(0, StageKind::DamageCallback, 0x2B, *b"    ")],
        );
        app.world_mut().spawn((
            ChildOf(struck),
            kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test(
                9,
                [(ffxi_dat::datid::DatId::from_name(&mdam.name), mdam)].into(),
            ),
        ));
        let main = vec![make_scheduler(
            *b"main",
            vec![stage(0, StageKind::SubRoutineOnTarget, 0x09, *b"mdam")],
        )];
        let skill = ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(&main), b"main")
            .expect("main flattens")
            .ticking_this_update()
            .with_target(Some(struck));
        app.world_mut()
            .entity_mut(caster)
            .insert(ActiveSchedulers::many(vec![skill]));

        app.update();

        let callbacks: Vec<_> = app
            .world()
            .resource::<CapturedStages>()
            .0
            .iter()
            .filter(|ev| ev.stage.stage.kind == StageKind::DamageCallback)
            .map(|ev| (ev.actor, ev.target, ev.scheduler))
            .collect();
        assert_eq!(callbacks, [(caster, Some(struck), *b"main")]);
    }

    /// The update, counted from the routine's first, that writes its first stage of `kind`.
    fn update_of_first(active: ActiveScheduler, kind: StageKind) -> Option<i32> {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CapturedStages>()
            .add_systems(Update, (tick_active_schedulers, capture_stages).chain());
        app.world_mut().spawn(ActiveSchedulers::many(vec![active]));
        (0..60).find(|_| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_micros(33_334));
            app.update();
            app.world()
                .resource::<CapturedStages>()
                .0
                .iter()
                .any(|ev| ev.stage.stage.kind == kind)
        })
    }

    /// The call frames of the player's `ati0` and `ati1` (ROM/32/21.DAT) and of model 268's
    /// (ROM/172/69.DAT). The reference reaches `dada` 15 and 13 updates after the player's swing
    /// starts and 14, 13 and 11 after the monster's: only the player's `skaz` is a routine that
    /// places something (docs/charts/combat-counter-swing-start.md).
    #[test]
    fn a_started_routine_that_places_something_takes_an_update_from_its_caller() {
        let dada = || {
            make_scheduler(
                *b"dada",
                vec![stage(4, StageKind::DamageCallback, 0x2B, *b"    ")],
            )
        };
        for (skaz_frame, dada_frame, expected) in [(32, 36, 15), (26, 32, 13)] {
            let dat = vec![
                make_scheduler(
                    *b"ati0",
                    vec![
                        stage(skaz_frame, StageKind::SubRoutine, 0x57, *b"skaz"),
                        stage(dada_frame, StageKind::SubRoutine, 0x03, *b"dada"),
                    ],
                ),
                make_scheduler(
                    *b"skaz",
                    vec![stage(0, StageKind::SoundOnCaster, 0x0A, *b"swng")],
                ),
                dada(),
            ];
            let lookup = RoutineLookup::new().with_dat(&dat);
            let swing = ActiveScheduler::effects_only_swing(&lookup, &[*b"ati0"], *b"ati0")
                .expect("the swing flattens");
            assert_eq!(
                update_of_first(swing, StageKind::DamageCallback),
                Some(expected),
                "skaz at {skaz_frame}"
            );
        }
        for (skaz_frame, dada_frame, expected) in [(18, 32, 14), (16, 30, 13), (10, 26, 11)] {
            let dat = vec![
                make_scheduler(
                    *b"ati0",
                    vec![
                        stage(0, StageKind::SubRoutine, 0x03, *b"aloc"),
                        stage(skaz_frame, StageKind::SoundOnCaster, 0x0A, *b"swng"),
                        stage(dada_frame, StageKind::SubRoutine, 0x03, *b"dada"),
                    ],
                ),
                make_scheduler(*b"aloc", Vec::new()),
                dada(),
            ];
            let lookup = RoutineLookup::new().with_dat(&dat);
            let swing = ActiveScheduler::effects_only_swing(&lookup, &[*b"ati0"], *b"ati0")
                .expect("the swing flattens");
            assert_eq!(
                update_of_first(swing, StageKind::DamageCallback),
                Some(expected),
                "dada at {dada_frame}"
            );
        }
    }

    /// The player's `cni0` (ROM/32/21.DAT): the reference reaches `dcnt` 18 updates after it
    /// starts. Without a `skaz` that places something, the same frames take 19.
    #[test]
    fn the_counter_routine_reaches_its_damage_link_in_the_reference_update() {
        for (skaz_stages, expected) in [
            (vec![stage(0, StageKind::SoundOnCaster, 0x0A, *b"swng")], 18),
            (Vec::new(), 19),
        ] {
            let dat = vec![
                make_scheduler(
                    *b"cni0",
                    vec![
                        stage(32, StageKind::SubRoutine, 0x57, *b"skaz"),
                        stage(40, StageKind::SubRoutine, 0x03, *b"dcnt"),
                    ],
                ),
                make_scheduler(*b"skaz", skaz_stages),
                make_scheduler(
                    *b"dcnt",
                    vec![stage(0, StageKind::SubRoutineOnTarget, 0x09, *b"damg")],
                ),
            ];
            let lookup = RoutineLookup::new().with_dat(&dat);
            let counter = ActiveScheduler::from_routine(&lookup, b"cni0").expect("flattens");
            assert_eq!(
                update_of_first(counter, StageKind::SubRoutineOnTarget),
                Some(expected)
            );
        }
    }

    #[test]
    fn a_routine_with_no_calls_keeps_its_frames() {
        let dat = vec![make_scheduler(
            *b"main",
            vec![stage(10, StageKind::SoundOnCaster, 0x53, *b"skaz")],
        )];
        let lookup = RoutineLookup::new().with_dat(&dat);
        let routine = ActiveScheduler::from_routine(&lookup, b"main").expect("flattens");
        assert_eq!(update_of_first(routine, StageKind::SoundOnCaster), Some(4));
    }

    #[test]
    fn a_spell_routine_keeps_its_frames_and_waits_for_the_clock_step() {
        let dat = vec![
            make_scheduler(
                *b"main",
                vec![stage(32, StageKind::SubRoutine, 0x03, *b"burs")],
            ),
            make_scheduler(
                *b"burs",
                vec![stage(10, StageKind::SoundOnCaster, 0x53, *b"skaz")],
            ),
        ];
        let lookup = RoutineLookup::new().with_dat(&dat);
        let spell = ActiveScheduler::from_routine(&lookup, b"main").expect("flattens");
        let sound = spell
            .stages
            .iter()
            .find(|t| t.stage.kind == StageKind::SoundOnCaster)
            .expect("the inlined sound");
        assert_eq!(sound.frame, 32 + 10 - 4);

        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .add_systems(Update, tick_started_routines);
        let caster = app
            .world_mut()
            .spawn(ActiveSchedulers::many(vec![spell]))
            .id();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_micros(33_334));
        app.update();
        let running = app.world().get::<ActiveSchedulers>(caster).unwrap();
        assert_eq!(running.routines[0].elapsed, 0.0);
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

        let loaded = kuluu_render_actors::ffxi_actor_render::load_npc(&root, RARAB_FILE)
            .expect("Rarab loads from the install");

        for (kind, want_prefix) in [
            (kuluu_snapshot::EntityKind::Mob, "dfi"),
            (kuluu_snapshot::EntityKind::Pc, "dfm"),
        ] {
            let actor = kuluu_render_actors::ffxi_actor_render::make_render_actor(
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
                .spawn(kuluu_render_core::components::WorldEntity {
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
                .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>()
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
        let main =
            kuluu_render_actors::look_resolver::resolve_equipment_slot(BRONZE_SWORD_LOOK, HUME_M);
        let sub =
            kuluu_render_actors::look_resolver::resolve_equipment_slot(KITE_SHIELD_LOOK, HUME_M);
        let mut equipment: Vec<u32> = main.into_iter().chain(sub).collect();
        equipment.extend((1u16..=5).filter_map(|slot| {
            kuluu_render_actors::look_resolver::resolve_equipment_slot(slot << 12, HUME_M)
        }));
        let loaded = kuluu_render_actors::ffxi_actor_render::load_pc(
            &root, HUME_M, false, &equipment, None, main, sub,
        )
        .expect("the HumeM PLD loads from the install");
        let new_actor = || {
            kuluu_render_actors::ffxi_actor_render::make_render_actor(
                &loaded,
                0,
                Vec::new(),
                8,
                0.0,
                1.0,
            )
        };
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
                reaction: Default::default(),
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
                .spawn(kuluu_render_core::components::WorldEntity {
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
                .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>()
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
            looping_routines: Default::default(),
            prop_model: None,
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

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_file_routine_request_defers_the_named_routine_on_the_actor() {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut cache = ActionDatCache::default();
        cache.start_file_routine(31_000, 0x0100_0001, *b"seq1");
        assert!(matches!(
            cache.pending.as_slice(),
            [(31_000, PendingActionDispatch::Routine { actor_id: 0x0100_0001, routine, .. })]
                if routine == b"seq1"
        ));
        assert!(cache.tasks.contains_key(&31_000));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_late_file_routine_request_keeps_its_age() {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut cache = ActionDatCache::default();
        cache.start_file_routine_late(31_000, 0x0100_0001, *b"seq0", 3000);
        assert!(matches!(
            cache.pending.as_slice(),
            [(
                31_000,
                PendingActionDispatch::LateFileRoutine(LateFileRoutine {
                    actor_id: 0x0100_0001,
                    routine,
                    frames: 3000,
                })
            )] if routine == b"seq0"
        ));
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
                material_count: 1,
                texture_name: *texture,
                entries: Vec::new(),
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
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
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
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(id, e);
        e
    }

    /// A move request starts no renderer walk; each VM walk step places the actor at the
    /// reported transform.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn actor_transform_cues_place_the_actor_and_move_requests_do_not() {
        use kuluu_render_core::test_support::NPC;
        let mut app = actor_cue_app();
        let npc = spawn_tracked_actor(&mut app, NPC);
        let start = app.world().get::<Transform>(npc).unwrap().translation;
        let actor = kuluu_snapshot::CutsceneActor::Entity { server_id: NPC };
        let push = |app: &mut App, cue| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<crate::cutscene_self_placement::CutsceneSelfPlacement>()
            .add_systems(
                Update,
                crate::cutscene_self_placement::hold_cutscene_self_placement
                    .after(apply_cutscene_actor_cues),
            );
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .set_self_id(Some(SELF));
        let me = spawn_tracked_actor(&mut app, SELF);
        app.world_mut()
            .entity_mut(me)
            .insert(kuluu_render_core::components::IsSelf)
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
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
                turn_step: true,
            });
        }
        event_to_world(x, 0, z)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn assert_faces(app: &mut App, npc: Entity, point: Vec3) {
        // The server walker writes the self Transform before the cues every frame.
        let me = app
            .world()
            .resource::<kuluu_render_actors::scene::TrackedEntities>()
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
    fn actor_event_rotation_turns_each_axis_by_4096ths_of_the_reference_turn() {
        let quarter = event_model_rotation([0, 1024, 0]);
        assert!(quarter.abs_diff_eq(Quat::from_rotation_y(1.570_75), 1e-5));
        assert!(
            event_model_rotation([1, 0, 0]).abs_diff_eq(Quat::from_rotation_x(0.001_533_9), 1e-6)
        );
        assert_eq!(event_model_rotation([0; 3]), Quat::IDENTITY);
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn actor_event_fields_write_only_to_live_actors_and_drop_a_despawned_leader() {
        const LEADER: u32 = 0x0100_0001;
        const FOLLOWER: u32 = 0x0100_0002;
        let actor = |server_id| kuluu_snapshot::CutsceneActor::Entity { server_id };
        let mut app = actor_cue_app();
        app.add_systems(
            Update,
            drop_despawned_event_leaders.after(apply_cutscene_actor_cues),
        );
        let leader = spawn_tracked_actor(&mut app, LEADER);
        let follower = spawn_tracked_actor(&mut app, FOLLOWER);
        for (id, change) in [
            (FOLLOWER, ActorFieldChange::NameColour(0)),
            (FOLLOWER, ActorFieldChange::Word20c(7)),
            (FOLLOWER, ActorFieldChange::LightAreaHeld(true)),
            (FOLLOWER, ActorFieldChange::Follow(actor(LEADER))),
            (LEADER, ActorFieldChange::Follow(actor(0x0100_0003))),
            (0x0100_0004, ActorFieldChange::NameColour(1)),
        ] {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene {
                    cue: CutsceneCue::ActorEventField {
                        actor: actor(id),
                        change,
                    },
                });
        }
        app.update();
        assert_eq!(
            app.world().get::<EventActorFields>(follower),
            Some(&EventActorFields {
                name_colour: 0,
                motion_tag: None,
                word_20c: 7,
                light_area_held: true,
                leader: Some(LEADER),
                rotation: [0; 3],
            })
        );
        assert!(app.world().get::<EventActorFields>(leader).is_none());

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        let after = app.world().get::<EventActorFields>(follower).unwrap();
        assert_eq!((after.word_20c, after.light_area_held), (0, false));
        assert_eq!(after.leader, Some(LEADER));

        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .remove(&LEADER);
        app.update();
        assert_eq!(
            app.world()
                .get::<EventActorFields>(follower)
                .and_then(|fields| fields.leader),
            None
        );
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_look_at_the_local_player_aims_at_its_pose_without_a_placement() {
        let (mut app, npc) = self_look_at_app();
        push_self_place_and_look(&mut app, true, false);
        app.update();
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        push_self_place_and_look(&mut app, false, true);
        assert_faces(&mut app, npc, Vec3::ZERO);
    }

    /// Zone 261 event 36 writes status 1 and later 0 to actor 17846786.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn an_event_status_cue_sets_and_ends_the_battle_idle() {
        const ACTOR: u32 = 17_846_786;
        let mut app = actor_cue_app();
        spawn_tracked_actor(&mut app, ACTOR);
        for (status_event, engaged) in [(1, true), (0, false)] {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene {
                    cue: CutsceneCue::Mount {
                        target: kuluu_snapshot::CutsceneActor::Entity { server_id: ACTOR },
                        status_event,
                        mount_id: None,
                    },
                });
            app.update();
            let state = app.world().resource::<CutsceneActorState>();
            assert_eq!(state.event_engaged(ACTOR), Some(engaged));
        }
    }

    /// Zone 261 event 36 places the book and its black sphere at height operand -50000 over
    /// ground at height 0, and they stay in the air.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_placement_50_yalms_over_the_ground_stays_in_the_air() {
        use kuluu_render_gfx::dat_mzb::{
            ground_tests::slab_block, MzbCollisionGeometry, RemoteGroundWindow,
        };
        let ground = MzbCollisionGeometry::from_block(slab_block(&[(0.0, Vec3::Y)]));
        let free = kuluu_snapshot::EventActorFlags::default();
        let height = event_to_world(0, -50_000, 0);
        assert_eq!(
            event_placed_translation(
                Some(&ground),
                RemoteGroundWindow::DEFAULT,
                free,
                false,
                height
            ),
            height
        );
    }

    /// The floor snap lands on the floor under the placement unless the hold is set or no
    /// floor is in reach.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn event_placement_snaps_to_the_floor_unless_held() {
        use kuluu_render_gfx::dat_mzb::{
            ground_tests::slab_block, MzbCollisionGeometry, RemoteGroundWindow,
        };
        let floor = MzbCollisionGeometry::from_block(slab_block(&[(0.25, Vec3::Y)]));
        let window = RemoteGroundWindow::DEFAULT;
        let free = kuluu_snapshot::EventActorFlags::default();
        let held = kuluu_snapshot::EventActorFlags {
            floor_snap_hold: true,
            ..free
        };
        let placed = Vec3::new(2.0, 1.0, -3.0);
        let snapped = event_placed_translation(Some(&floor), window, free, false, placed);
        assert_eq!(snapped, Vec3::new(2.0, 0.25, -3.0));
        assert_eq!(
            event_placed_translation(Some(&floor), window, held, false, placed),
            placed
        );
        assert_eq!(
            event_placed_translation(None, window, free, false, placed),
            placed
        );
        // The Flags0 bit-15 latch keeps the height like the 0x33 hold does.
        assert_eq!(
            event_placed_translation(Some(&floor), window, free, true, placed),
            placed
        );
        let out_of_reach = Vec3::new(2.0, 100.0, -3.0);
        assert_eq!(
            event_placed_translation(Some(&floor), window, free, false, out_of_reach),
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
        app.insert_resource(kuluu_render_gfx::dat_mzb::MzbCollisionGeometry::from_block(
            kuluu_render_gfx::dat_mzb::ground_tests::slab_block(&[(0.25, Vec3::Y)]),
        ));
        let mut scene = kuluu_render_core::snapshot::SceneState::default();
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
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
        let floor = kuluu_render_gfx::dat_mzb::ground_tests::slab_block_at(
            Vec2::new(SNAP_X as f32, -(SNAP_Z as f32)),
            FLOOR_Y,
        );
        app.insert_resource(kuluu_render_gfx::dat_mzb::MzbCollisionGeometry::from_block(
            floor,
        ))
        .add_systems(
            Update,
            release_cutscene_actors.after(apply_cutscene_actor_cues),
        )
        .init_resource::<kuluu_render_core::snapshot::SceneState>();
        let npc = spawn_tracked_actor(&mut app, SNAP_NPC);
        (app, npc)
    }

    const SNAP_NPC: u32 = 0x010E_60D6;
    const SNAP_X: i32 = 2;
    const SNAP_Z: i32 = 3;
    const FLOOR_Y: f32 = 0.5;

    fn push_cue(app: &mut App, cue: CutsceneCue) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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

    /// Actor 17781060 of zone 245 event 20089: a place, then 0xD8 on each axis.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn place_and_0xd8_cues_pose_a_model_until_the_event_ends() {
        use kuluu_render_actors::cutscene_actor_state::EventModelPose;
        let (mut app, _) = floor_snap_app();
        let pose = |app: &App| {
            app.world()
                .resource::<CutsceneActorState>()
                .model_pose(SNAP_NPC)
        };
        push_cue(&mut app, snap_place(1.5));
        for (axis, value) in [1024, 2040, 432].into_iter().enumerate() {
            let mut axes = [None; 3];
            axes[axis] = Some(value);
            push_cue(
                &mut app,
                CutsceneCue::ActorEventField {
                    actor: snap_actor(),
                    change: ActorFieldChange::Rotation(axes),
                },
            );
        }
        app.update();
        let EventModelPose { translation, turn } = pose(&app).expect("the event posed it");
        assert_eq!(turn, [Some(1024), Some(2040), Some(432)]);
        let on_floor = Vec3::new(SNAP_X as f32, FLOOR_Y, -(SNAP_Z as f32));
        assert!(translation.unwrap().abs_diff_eq(on_floor, 1e-3));

        push_cue(
            &mut app,
            CutsceneCue::ActorFace {
                actor: snap_actor(),
                heading: 512,
            },
        );
        app.update();
        let faced = pose(&app).unwrap();
        assert_eq!(faced.turn, [Some(1024), Some(512), Some(432)]);
        assert_eq!(faced.translation, translation);

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        assert_eq!(pose(&app), None);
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
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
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

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn an_animation_speed_cue_sets_the_named_actors_pace() {
        let (mut app, _) = floor_snap_app();
        push_cue(
            &mut app,
            CutsceneCue::ActorAnimationSpeed {
                actor: snap_actor(),
                speed: 1,
            },
        );
        app.update();
        let state = app.world().resource::<CutsceneActorState>();
        assert_eq!(state.animation_speed(SNAP_NPC), Some(10.0));

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        let state = app.world().resource::<CutsceneActorState>();
        assert_eq!(state.animation_speed(SNAP_NPC), None);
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
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<CutsceneActorState>()
            .add_systems(Update, release_cutscene_actors);
        let parent = spawn_tracked_actor(&mut app, NPC);
        if let Some(routine) = routine {
            app.world_mut()
                .entity_mut(parent)
                .insert(ActiveSchedulers::one(routine));
        }
        let mut actor = kuluu_render_actors::ffxi_actor_render::render_actor_stub(NPC);
        actor.begin_event_motion(
            ffxi_dat::datid::DatId::from_str("tlk?"),
            kuluu_render_actors::ffxi_actor_render::CompletionMotion {
                local_clips: &[],
                duration_frames: 173.0,
                max_loops: 0,
                transition_in: kuluu_render_actors::ffxi_actor_render::HalfFrames::from_dat(25),
                transition_out: kuluu_render_actors::ffxi_actor_render::HalfFrames::ZERO,

                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        assert!(actor.holds_unlimited_motion());
        actor.keep_event_motion_ends();
        let child = app.world_mut().spawn((actor, ChildOf(parent))).id();
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        (app, child)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn holds_unlimited(app: &App, child: Entity) -> bool {
        app.world()
            .entity(child)
            .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>()
            .unwrap()
            .holds_unlimited_motion()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn keeps_motion_ends(app: &App, child: Entity) -> bool {
        app.world()
            .entity(child)
            .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>()
            .unwrap()
            .keeps_event_motion_ends()
    }

    /// The routine that started the hold was pruned long before the event end, so the end
    /// releases the hold itself.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn the_event_end_releases_a_hold_whose_routine_is_gone() {
        let (app, child) = event_hold_app(None);
        assert!(!holds_unlimited(&app, child));
        assert!(!keeps_motion_ends(&app, child));
    }

    /// A running event routine owns the pose it has played, so the hold stays.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn the_event_end_keeps_a_hold_a_running_event_routine_owns() {
        let mut routine = ActiveScheduler::from_scheduler(&make_scheduler(
            *b"stp0",
            vec![
                stage(0, StageKind::Motion, 0x05, *b"tlk?"),
                stage(600, StageKind::Motion, 0x05, *b"aa2?"),
            ],
        ));
        routine.cursor = 1;
        routine.cutscene_motion_actor = Some(kuluu_snapshot::CutsceneActor::Entity {
            server_id: 0x010E_60CF,
        });
        let (app, child) = event_hold_app(Some(routine));
        assert!(holds_unlimited(&app, child));
        assert!(!keeps_motion_ends(&app, child));
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn actor_retention_release_uses_the_committed_entity_pose() {
        const KEPT: u32 = 0x010E_60D5;
        let mut app = actor_cue_app();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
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
                monster_name: None,
                costume: None,
            };
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .entities
                .push(fixture);
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        for (actor, pos, heading) in expected {
            let transform = app.world().get::<Transform>(actor).unwrap();
            assert_eq!(
                transform.translation,
                kuluu_render_core::coords::ffxi_to_bevy(pos)
            );
            assert_eq!(
                transform.rotation,
                kuluu_render_core::coords::heading_to_quat(heading)
            );
        }
    }

    fn push_hide(app: &mut App, target: kuluu_snapshot::CutsceneActor, hide: bool) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
        use kuluu_render_core::test_support::NPC;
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
        assert!(state.is_hidden(NPC), "hide must record the id for release");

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
        assert!(!state.hides_any());
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_stop_action_cue_ends_the_action_of_the_local_player() {
        const SELF: u32 = 7;
        let mut app = actor_cue_app();
        let player = spawn_tracked_actor(&mut app, SELF);
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .set_self_id(Some(SELF));
        let mut render =
            kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_skeleton_clips(
                SELF,
                Vec::new(),
            );
        render.begin_fitted_motion(
            ffxi_dat::datid::DatId::from_name(b"wav?"),
            kuluu_render_actors::ffxi_actor_render::CompletionMotion {
                local_clips: &[],
                duration_frames: 148.0,
                max_loops: 1,
                transition_in: kuluu_render_actors::ffxi_actor_render::HalfFrames::from_dat(10),
                transition_out: kuluu_render_actors::ffxi_actor_render::HalfFrames::from_dat(10),
                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        render.hold_event_motion_end();
        let child = app.world_mut().spawn((render, ChildOf(player))).id();
        let has_action = |app: &App| {
            app.world()
                .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
                .unwrap()
                .has_action()
        };
        assert!(has_action(&app));

        push_cue(
            &mut app,
            CutsceneCue::ActorIdleMotion {
                actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                key: *b"idl0",
            },
        );
        app.update();
        kuluu_render_actors::ffxi_actor_render::test_support::advance_actor_pose_standalone_locked(
            &mut app
                .world_mut()
                .get_mut::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
                .unwrap(),
            1.0,
            false,
        );
        assert!(!has_action(&app));
    }

    /// 0x6B on an actor that is not drawn does nothing: a model that loads after it starts with
    /// its own idle motion and keeps the motion it plays.
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn an_idle_motion_cue_on_an_actor_with_no_model_does_nothing() {
        const NPC: u32 = 7;
        let mut app = actor_cue_app();
        let entity = spawn_tracked_actor(&mut app, NPC);
        push_cue(
            &mut app,
            CutsceneCue::ActorIdleMotion {
                actor: kuluu_snapshot::CutsceneActor::Entity { server_id: NPC },
                key: *b"idl0",
            },
        );
        app.update();

        let mut render =
            kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_skeleton_clips(
                NPC,
                Vec::new(),
            );
        render.begin_fitted_motion(
            ffxi_dat::datid::DatId::from_name(b"wav?"),
            kuluu_render_actors::ffxi_actor_render::CompletionMotion {
                local_clips: &[],
                duration_frames: 148.0,
                max_loops: 1,
                transition_in: kuluu_render_actors::ffxi_actor_render::HalfFrames::ZERO,
                transition_out: kuluu_render_actors::ffxi_actor_render::HalfFrames::ZERO,
                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        let child = app.world_mut().spawn((render, ChildOf(entity))).id();
        app.update();
        let mut actor = app
            .world_mut()
            .get_mut::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
            .unwrap();
        kuluu_render_actors::ffxi_actor_render::test_support::advance_actor_pose_standalone_locked(
            &mut actor, 1.0, false,
        );
        assert!(actor.has_action());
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
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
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
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .set_self_id(Some(SELF));

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
            !state.is_hidden(SELF),
            "no visibility override was acquired"
        );
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn cutscene_ended_releases_cutscene_hidden_models() {
        use kuluu_render_core::test_support::NPC;
        let mut app = actor_cue_app();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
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
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
        use kuluu_render_core::test_support::NPC;
        let mut app = actor_cue_app();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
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
            .get::<kuluu_render_actors::ffxi_actor_render::CutsceneTranspar>(npc)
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
            state.is_faded(NPC),
            "the fade must be recorded so release finds it"
        );

        app.world_mut()
            .entity_mut(npc)
            .insert(kuluu_render_actors::ffxi_actor_render::CutsceneOpacity(0.5));
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        app.update();
        assert!(
            app.world()
                .get::<kuluu_render_actors::ffxi_actor_render::CutsceneTranspar>(npc)
                .is_none(),
            "ended must drop the fade"
        );
        assert!(
            app.world()
                .get::<kuluu_render_actors::ffxi_actor_render::CutsceneOpacity>(npc)
                .is_none(),
            "ended must drop the event opacity"
        );
        assert!(app.world().resource::<CutsceneActorState>().is_empty());
    }

    /// Blocks until every in-flight action DAT parse has finished. The camera-route tests count
    /// frames until the route starts, so on a loaded host the async load must not race them.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn await_action_dat_loads(app: &App) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !app
            .world()
            .resource::<ActionDatCache>()
            .tasks
            .values()
            .all(bevy::tasks::Task::is_finished)
        {
            assert!(
                std::time::Instant::now() < deadline,
                "action DAT loads did not finish within 30 s"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// An app with the real cutscene dispatch, load and camera pipeline, a local player at
    /// `player_pos` with identity yaw, and an operator camera at (0, 0, 4).
    #[cfg(not(target_arch = "wasm32"))]
    fn camera_route_app(root: Arc<ffxi_dat::DatRoot>, self_id: u32, player_pos: Vec3) -> App {
        let mut app = App::new();
        app.add_message::<CutsceneMotionDone>();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_core::cutscene_mode::CutsceneMode>()
            .init_resource::<crate::cutscene_control::FadePrograms>()
            .init_resource::<crate::cutscene_control::ScreenFade>()
            .init_resource::<crate::cutscene_control::FrameFade>()
            .init_resource::<crate::cutscene_control::ScreenAdd>()
            .init_resource::<crate::cutscene_control::ScreenColourCueLog>()
            .init_resource::<crate::cutscene_control::EventNameOverrides>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<ActionDatCache>()
            .init_resource::<CutsceneCameraTasks>()
            .init_resource::<kuluu_render_core::view_camera::CameraMode>()
            .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
            .insert_resource(ActionDatRoot(Some(root)));

        let player = app
            .world_mut()
            .spawn((
                Transform::from_translation(player_pos),
                kuluu_render_core::components::WorldEntity {
                    id: self_id,
                    act_index: 72,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                kuluu_render_core::components::IsSelf,
            ))
            .id();
        app.world_mut().spawn((
            Transform::from_translation(Vec3::new(0.0, 0.0, 4.0)).looking_at(Vec3::ZERO, Vec3::Y),
            Camera::default(),
            Projection::Perspective(PerspectiveProjection::default()),
            kuluu_render_core::view_camera::OperatorCamera,
        ));
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .set_self_id(Some(self_id));
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(self_id, player);
        // The local-player attach reads the snapshot's self_pos, not the
        // rendered Transform: seed it so ffxi_to_bevy(self_pos.pos) is the
        // player's position at identity heading (ffxi_to_bevy is (x, -z, -y)).
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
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
                crate::cutscene_control::drain_cutscene_events,
                (
                    dispatch_cutscene_motion,
                    poll_action_dat_tasks,
                    fire_queued_camera_routes,
                )
                    .chain(),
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
                kuluu_render_core::components::WorldEntity {
                    id: ACTOR_ID,
                    act_index: 684,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
            ))
            .id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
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
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene { cue });
        };
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
            await_action_dat_loads(&app);
        }
        assert!(app.world().resource::<CutsceneCameraTasks>().is_active());
        for _ in 0..30 {
            step(&mut app);
        }
        let eye = app
            .world_mut()
            .query_filtered::<&Transform, With<kuluu_render_core::view_camera::OperatorCamera>>()
            .single(app.world())
            .expect("one operator camera")
            .translation;
        assert!(
            (eye - player_pos).length() < 6.0,
            "the mode 6 route put the camera at {eye:?}, away from the player at {player_pos:?}"
        );
    }

    /// Mhaura ferry event 200 plays routine s010 of DAT 30853. Its world-space routes c101,
    /// c103 and c104 fire at frames 0, 1260 and 1920, and each shot starts at its own frame.
    /// The reference shows close ship shots first and the receding ship last
    /// (docs/trial-goldens/ferry-selbina-arrival-timeline-implement-6da8-w20-20261211.json,
    /// departure_observations). Starting every stage at once left only c104 on screen.
    /// Self-skips without a real install.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn each_camera_route_stage_starts_at_its_own_frame() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        const FERRY_SHOT_DAT: u32 = 30853;
        let Ok(loc) = root.resolve(FERRY_SHOT_DAT) else {
            return;
        };
        let bytes = std::fs::read(loc.path_under(&root)).expect("the ferry shot DAT reads");
        let (_schedulers, _assets, _report, cameras) = parse_action_bytes_reporting(&bytes);
        let first_eye = |id: &[u8; 4]| {
            let cam = cameras.get(id).expect("the routine's camera chunk");
            let p = cam.points[0].position;
            kuluu_render_core::coords::mzb_to_bevy(kuluu_snapshot::Vec3 {
                x: p[0],
                y: p[1],
                z: p[2],
            })
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = camera_route_app(Arc::new(root), 1, Vec3::new(80.0, -13.0, -52.0));
        let step =
            |app: &mut App, frames: u32| {
                app.world_mut().resource_mut::<Time>().advance_by(
                    std::time::Duration::from_secs_f32(frames as f32 / ROUTINE_FPS),
                );
                app.update();
            };
        let eye = |app: &mut App| {
            app.world_mut()
                .query_filtered::<&Transform, With<kuluu_render_core::view_camera::OperatorCamera>>(
                )
                .single(app.world())
                .expect("one operator camera")
                .translation
        };
        {
            let mut log = app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>();
            log.push(kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 200 });
            log.push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::CameraLock { lock: true },
            });
            log.push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::Scheduler {
                    dat_id: FERRY_SHOT_DAT,
                    actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                    partner: kuluu_snapshot::CutsceneActor::LocalPlayer,
                    tag: *b"s010",
                    duration: 0,
                },
            });
        }
        let mut frame = 0;
        while !app.world().resource::<CutsceneCameraTasks>().is_active() {
            assert!(frame < 120, "the s010 route never started");
            await_action_dat_loads(&app);
            step(&mut app, 0);
            frame += 1;
        }
        step(&mut app, 1);
        let near = |at: Vec3, id: &[u8; 4]| (at - first_eye(id)).length() < 1.0;
        let opening = eye(&mut app);
        assert!(
            near(opening, b"c101"),
            "the opening shot is at {opening:?}, not on c101"
        );
        step(&mut app, 1255);
        step(&mut app, 5);
        let second = eye(&mut app);
        assert!(
            near(second, b"c103"),
            "the frame 1260 shot is at {second:?}, not on c103"
        );
        step(&mut app, 655);
        step(&mut app, 5);
        let last = eye(&mut app);
        assert!(
            near(last, b"c104"),
            "the frame 1920 shot is at {last:?}, not on c104"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn only_an_events_own_pending_routines_lose_their_camera_at_its_end() {
        let routine = |cutscene_actor| PendingActionDispatch::Routine {
            actor_id: 1,
            target_id: 1,
            routine: *b"s010",
            duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
            cutscene_actor,
            fit_motion: false,
            motion_key: None,
            no_action_request: false,
            event_hidden_at_start: None,
            waist_file: None,
        };
        let mut cache = ActionDatCache {
            pending: vec![
                (1, routine(Some(kuluu_snapshot::CutsceneActor::LocalPlayer))),
                (2, routine(None)),
            ],
            ..Default::default()
        };
        cache.end_event_cameras();
        cache.end_event_cameras();
        assert!(matches!(
            &cache.pending[0].1,
            PendingActionDispatch::AfterEvent(inner)
                if matches!(**inner, PendingActionDispatch::Routine { .. })
        ));
        assert!(matches!(
            cache.pending[1].1,
            PendingActionDispatch::Routine { .. }
        ));
    }

    /// The ferry shot routine of [`each_camera_route_stage_starts_at_its_own_frame`], whose
    /// DAT lands after its event ended. Self-skips without a real install.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_route_that_loads_after_the_event_ended_does_nothing() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        const FERRY_SHOT_DAT: u32 = 30853;
        if root.resolve(FERRY_SHOT_DAT).is_err() {
            return;
        }
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = camera_route_app(Arc::new(root), 1, Vec3::new(80.0, -13.0, -52.0));
        let camera = |app: &mut App| {
            *app.world_mut()
                .query_filtered::<&Transform, With<kuluu_render_core::view_camera::OperatorCamera>>(
                )
                .single(app.world())
                .expect("one operator camera")
        };
        let before = camera(&mut app);
        {
            let mut log = app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>();
            log.push(kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 200 });
            log.push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::Scheduler {
                    dat_id: FERRY_SHOT_DAT,
                    actor: kuluu_snapshot::CutsceneActor::LocalPlayer,
                    partner: kuluu_snapshot::CutsceneActor::LocalPlayer,
                    tag: *b"s010",
                    duration: 0,
                },
            });
            log.push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        }
        for _ in 0..120 {
            app.update();
            if app.world().resource::<ActionDatCache>().pending.is_empty() {
                break;
            }
            await_action_dat_loads(&app);
        }
        assert!(app.world().resource::<ActionDatCache>().pending.is_empty());
        let tasks = app.world().resource::<CutsceneCameraTasks>();
        assert!(!tasks.is_active() && !tasks.has_queued());
        assert_eq!(camera(&mut app), before);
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
        let write_chase = move |mut q: Query<
            &mut Transform,
            With<kuluu_render_core::view_camera::OperatorCamera>,
        >| {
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
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
            await_action_dat_loads(&app);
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
        // attach the runtime builds (the body-center locator of a player with no model).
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
            let model_point = crate::cutscene_camera::eid_model_point(21, None)
                .expect("the body-center locator resolves without a model");
            let to_bevy = |p: [f32; 3]| {
                kuluu_render_core::coords::mzb_to_bevy(kuluu_snapshot::Vec3 {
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
                .query_filtered::<&Transform, With<kuluu_render_core::view_camera::OperatorCamera>>(
                );
            q.single(app.world())
                .expect("one operator camera")
                .translation
        };
        let focal = |app: &mut App| {
            let mut q = app
                .world_mut()
                .query_filtered::<&Projection, With<kuluu_render_core::view_camera::OperatorCamera>>();
            let proj = q.single(app.world()).expect("one operator camera");
            match proj {
                Projection::Perspective(p) => p.fov,
                _ => panic!("the operator camera is a perspective projection"),
            }
        };

        // Enter CS mode with the captured cues, then feed each camera routine.
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 10002 });
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::CameraLock { lock: true },
            });
        step(&mut app, 1);
        assert!(
            app.world()
                .resource::<kuluu_render_core::cutscene_mode::CutsceneMode>()
                .camera_locked,
            "the camera lock must hold the scene"
        );

        for routine in [b"c05i", b"c01i", b"c00i"] {
            let name = String::from_utf8_lossy(routine);
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(scheduler_cue(*routine));
            // The load is async; the route starts once the parse lands.
            for _ in 0..120 {
                step(&mut app, 1);
                if app.world().resource::<CutsceneCameraTasks>().is_active() {
                    break;
                }
                await_action_dat_loads(&app);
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
                * (kuluu_render_core::graphics_settings::RETAIL_PROJECTION_HALF_HEIGHT
                    / focal_length)
                    .atan();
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
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::Cutscene { cue });
        };
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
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
        // The DAT loads run on the task pool, so the step count to the route start varies with
        // host load. Wait on the route itself, bounded by wall-clock time.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !app.world().resource::<CutsceneCameraTasks>().is_active() {
            assert!(
                std::time::Instant::now() < deadline,
                "the head route did not start within 60 s"
            );
            step(&mut app);
            await_action_dat_loads(&app);
        }
        // The route waits 30 frames and then eases over 30; sample after both.
        for _ in 0..90 {
            step(&mut app);
        }
        let eye = app
            .world_mut()
            .query_filtered::<&Transform, With<kuluu_render_core::view_camera::OperatorCamera>>()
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
            .init_resource::<kuluu_render_core::snapshot::SceneState>();
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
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
                kuluu_render_core::components::WorldEntity {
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
    /// `SchedulerPlugins` alone — this test registers no system and writes no stage event; every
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
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .add_plugins(SchedulerPlugins);

        {
            let mut scene = app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>();
            scene.snapshot.self_char_id = Some(SELF);
            scene.snapshot.self_pos.heading = START_HEADING_BYTE;
        }
        let remote_pos = Vec3::new(0.0, 0.0, 4.0);
        let mut prediction = kuluu_render_actors::combat_stance::EntityPrediction::default();
        // A sample for the remote exists the way a wire update would have made it: its orientation hold
        // and any drive's angle are written into that record.
        prediction.observe(REMOTE, remote_pos, 8, 0, 0);
        app.insert_resource(prediction);
        app.init_resource::<kuluu_render_actors::scene::TrackedEntities>();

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
                kuluu_render_core::components::WorldEntity {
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
                kuluu_render_core::components::WorldEntity {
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
                kuluu_render_actors::ffxi_actor_render::render_actor_stub(REMOTE),
            ))
            .id();
        let self_visual = app
            .world_mut()
            .spawn((
                bevy::prelude::ChildOf(self_actor),
                kuluu_render_actors::ffxi_actor_render::render_actor_stub(SELF),
            ))
            .id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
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
            let mut modes = kuluu_render_actors::ffxi_actor_render::ActorAnimModes::default();
            modes.set(ffxi_dat::scheduler::AnimModeSlot::Battle, ANIM_MODE_VARIANT);
            modes
        };
        assert_eq!(
            app.world()
                .entity(self_visual)
                .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>()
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
        let authored_heading = kuluu_render_actors::rotation_drives::authored_radians(&rotation)
            [kuluu_render_actors::rotation_drives::HEADING_COMPONENT];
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
            .get_mut::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>()
            .expect("the remote's render actor")
            .begin_knockback(
                KnockbackShove::new(None, 4, Vec3::ZERO, Vec3::X).expect("a level 4 shove"),
                false,
            );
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
        use kuluu_render_gfx::distortion_pass::{ActiveDistortion, EffectHandle, LiveField};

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
                    center_rgb: Vec3::splat(kuluu_render_gfx::distortion_pass::FAN_RIM_VERTEX_RGB),
                    center: Vec3::ZERO,
                    half_extent: Vec2::ONE,
                    roll: 0.0,
                    haze_offset: 0.02,
                    started_at: bevy::platform::time::Instant::now(),
                    duration_secs: 1.0,
                    envelope: None,
                    follow: None,
                    owned_by: Some(EffectHandle {
                        owner,
                        generator: gen,
                    }),
                    camera_space: false,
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
            trust: false,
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
            let loaded = kuluu_render_actors::ffxi_actor_render::load_npc(
                &root,
                kuluu_render_actors::look_resolver::npc_dat_id(model),
            )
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
    fn every_finish_category_ends_a_ready_and_no_start_or_swing_does() {
        for category in [3, 4, 5, 6, 11, 13, 14, 15] {
            assert!(finishes_a_ready(category), "finish {category}");
        }
        for category in [1, 2, 7, 8, 9, 10, 12] {
            assert!(!finishes_a_ready(category), "not a finish {category}");
        }
    }

    // A mob skill the server cancels as out of range arrives as a magic finish from the mob.
    #[test]
    fn a_magic_finish_ends_the_stored_ready_and_a_swing_keeps_it() {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<crate::particle_sim::ParticleSimulator>()
            .init_resource::<kuluu_render_actors::ffxi_actor_render::SpellSuffixCache>()
            .insert_resource(kuluu_render_actors::ffxi_actor_render::ActorDatRoot(None))
            .add_systems(Update, dispatch_cast_routine_started);
        let actor = app.world_mut().spawn(ReadyRoutine(*b"cate")).id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(ITEM_USER, actor);
        push_item_action(&mut app, ffxi_proto::melee::CATEGORY_BASIC_ATTACK, 0, 0);
        app.update();
        assert!(app.world().entity(actor).contains::<ReadyRoutine>());
        push_item_action(&mut app, ffxi_proto::melee::CATEGORY_MAGIC_FINISH, 0, 0);
        app.update();
        assert!(!app.world().entity(actor).contains::<ReadyRoutine>());
    }

    #[test]
    fn a_ready_and_its_finish_in_one_batch_leave_nothing_stored() {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<crate::particle_sim::ParticleSimulator>()
            .init_resource::<kuluu_render_actors::ffxi_actor_render::SpellSuffixCache>()
            .insert_resource(kuluu_render_actors::ffxi_actor_render::ActorDatRoot(None))
            .add_systems(Update, dispatch_cast_routine_started);
        let actor = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(ITEM_USER, actor);
        let start = ffxi_proto::melee::CATEGORY_SKILL_START;
        push_item_action(&mut app, start, u32::from_le_bytes(*b"cate"), 0);
        push_item_action(&mut app, ffxi_proto::melee::CATEGORY_SKILL_FINISH, 0, 0);
        app.update();
        assert!(!app.world().entity(actor).contains::<ReadyRoutine>());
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
