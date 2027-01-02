use std::sync::{Arc, Mutex};

use ffxi_dat::event_dat::{EventBlock, EventDat, ZONE_PLAYER_ACTOR};

use crate::cue::{EventActorFlag, EventCue, FourCc, TURN_HOLD_KEY};
use crate::opcode_meta::OP_REQRESET;

use super::{ActorLookup, EventVm, PendingTag, SharedActorState, StepResult, WAIT_UNITS_PER_SEC};

mod borrowed_actor;
mod ground;
mod group;
mod scheduler;
mod smove;

use borrowed_actor::{BORROW_SUB, RETURN_SUB};
pub use ground::EventGround;
pub(in crate::vm) use ground::{FloorlessStep, StepOrigin};
pub(crate) use group::MemberSelector;
pub use group::{GroupMember, GroupRoster};
pub use scheduler::ActorDispatch;
pub(super) use scheduler::RequestPhase;
use scheduler::{RequestRejection, Scheduler, SchedulerLink, TagStatus, TaskBody, TaskKey};

// research/XiEvents/OpCodes/0x001F.md CodeMOVE; 0x005A.md CodeMOVE2;
// 0x0032.md MainSpeed; 0x0047.md FUNC_XiEvent_OpCode_0x0047.
pub const EVENT_COORD_UNITS: f32 = 1000.0;
pub const EVENT_HEADING_UNITS: f32 = 4096.0;

/// The heading of a ground-plane step, in [`EVENT_HEADING_UNITS`].
fn heading_toward(dx: f32, dz: f32) -> i32 {
    ((-dz).atan2(dx) / std::f32::consts::TAU * EVENT_HEADING_UNITS) as i32
}

pub const EVENT_SPEED_SCALE: f32 = 0.1;
/// Yalms per second in one unit of the 0x91 operand, the animation speed
/// (docs/event-op-91-actor-speed-implement-084c-w76-20261224.json).
pub const EVENT_ANIMATION_SPEED_SCALE: f32 = 10.0;
/// Movement speed of a new actor context, in authored MainSpeed units.
///
/// Reference actor-context setup stores speed 5.0, the value that 0x32 gives
/// for operand 50. A MOVE with no earlier 0x32 walks at this speed. See
/// docs/event-actor-initial-speed-observations.json.
pub const INITIAL_ACTOR_SPEED: i32 = 50;

impl Default for super::ActorMovement {
    fn default() -> Self {
        Self {
            position: None,
            speed: INITIAL_ACTOR_SPEED,
            walk_spatial: false,
            floor_snap_hold: false,
            skip_ground: false,
            floorless_step: None,
            step_origin: None,
        }
    }
}

/// Persistent task slots per actor, including unused records.
const REQUEST_STACK_LIMIT: usize = 16;
const OP_SPEED: u8 = 0x32;
const OP_GET_HEADING: u8 = 0x3A;
const OP_GET_POSITION: u8 = 0x3B;
const OP_ACTOR_DISTANCE: u8 = 0x65;
const OP_REQSET: u8 = 0x27;
const OP_REQSET_CHECKED: u8 = 0x28;
const OP_REQUEST_WAIT: u8 = 0x29;
const OP_REQWAIT: u8 = 0x2A;
const OP_MOVE: u8 = 0x1F;
const OP_CODE_MOVE2: u8 = 0x5A;
const OP_SMOVE: u8 = 0x31;
const OP_POSITION_UPDATE: u8 = 0x47;
const OP_SET_EVENT_POS: u8 = 0x37;
const OP_SET_FACING: u8 = 0x39;
const OP_DTURA: u8 = 0x4A;
const OP_STOP_ACTION: u8 = 0x5E;
const OP_STOP_NAMED_ACTION: u8 = 0x6B;
const OP_LOOKAT: u8 = 0x79;
const OP_LOOK_AND_TALK: u8 = 0x1E;
const ENTITY_POSITION_BASE: u32 = 0x7F00;
const PLAYER_POSITION_BASE: u32 = 0x7F80;

// Operand offsets from the opcode byte, per research/XiEvents/OpCodes/*.md.
const REQSET_PRIORITY_OFS: usize = 1; // 0x0027 / 0x0028 / 0x0029
const REQSET_ACTOR_OFS: usize = 2;
const REQSET_TAG_OFS: usize = 6;
/// Priority operand (research/XiEvents/OpCodes/0x002A.md).
const REQWAIT_PRIORITY_OFS: usize = 1;
/// Opcode 0x7A case 4 operands: priority @2, actor selector @3, tag @7.
/// See deferred_opcode_7a_case_four in docs/event-lifecycle-mapping-observations.json.
const DEFER_SUB: u8 = 4;
const DEFER_PRIORITY_OFS: usize = 2;
const DEFER_ACTOR_OFS: usize = 3;
const DEFER_TAG_OFS: usize = 7;
/// Opcode 0x7A cases 0 and 1: actor selector @2; case 1 also has tag @6.
/// See docs/event-request-slot-order-implement-0013-w38-20261212.json.
const CANCEL_ALL_SUB: u8 = 0;
const CANCEL_TAG_SUB: u8 = 1;
const CANCEL_ACTOR_OFS: usize = 2;
const CANCEL_TAG_OFS: usize = 6;
/// Width of case 0, which is also where a task that cancels all of its own
/// actor's requests resumes: offset 6 from the start of its block's bytecode.
/// See self_target_case_0 in
/// docs/event-request-cancel-scan-implement-9e1d-w9-20261215.json.
const CANCEL_ALL_WIDTH: usize = 6;

/// Whether a 0x7A cancel reset the running actor's own context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CancelScope {
    /// No reset, or a reset of another actor's context.
    Other,
    /// Case 0 named the running actor and zeroed its program counter.
    OwnContext,
}

/// Case 0 goal: x @2, z @4, y @6 (research/XiEvents/OpCodes/0x001F.md).
const MOVE_GOAL_OFS: usize = 2;
/// x @1, z @3, y @5, heading @7 (research/XiEvents/OpCodes/0x0037.md).
const SET_EVENT_POS_X_OFS: usize = 1;
/// Facing operand (research/XiEvents/OpCodes/0x0039.md).
const SET_FACING_OFS: usize = 1;
/// Actor operand; target @5 (research/XiEvents/OpCodes/0x004A.md).
const DTURA_ACTOR_OFS: usize = 1;
const DTURA_TARGET_OFS: usize = 5;
/// Action key operand (research/XiEvents/OpCodes/0x005E.md, 0x006B.md).
const STOP_ACTION_KEY_OFS: usize = 1;
/// Named actor operand (research/XiEvents/OpCodes/0x006B.md).
const STOP_NAMED_ACTOR_OFS: usize = 5;
/// Target operand (research/XiEvents/OpCodes/0x001E.md).
const LOOK_AND_TALK_TARGET_OFS: usize = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventPosition {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

impl EventPosition {
    fn distance(self, to: Self) -> f64 {
        [(self.x, to.x), (self.y, to.y), (self.z, to.z)]
            .map(|(a, b)| (f64::from(b) - f64::from(a)).powi(2))
            .iter()
            .sum::<f64>()
            .sqrt()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SceneAction {
    RequestActor(ActorLookup),
    PendingTag(PendingTag),
    /// The tracked player position changed through a walk or a server
    /// acknowledgement. Like a snap, it moves only the drawn player while the
    /// event runs.
    PlayerPosition(EventPosition),
    /// An authored snap (`OP_SET_EVENT_POS`, `OP_SET_FACING`) placed the event
    /// player. The reference keeps the real player where it stood and sends no
    /// scripted position while the event runs, so a host draws the snap
    /// without moving the real position.
    PlayerSnap(EventPosition),
    PositionUpdate {
        position: EventPosition,
        end_para: u32,
    },
    /// Opcode 0x8C asks for a recipe with c2s 0x058; s2c 0x031 answers it
    /// through [`EventVm::apply_recipe_reply`].
    RecipeRequest(super::RecipeRequest),
    /// 0x71 case 0x01 sends the typed event reply as c2s 0x060 PASSWARDS. The
    /// bytes are the 16-byte NUL-padded text window buffer.
    TextReply([u8; 16]),
    /// Opcodes 0x87/0x88 ask for a World Pass with c2s 0x01B; s2c 0x059
    /// answers through [`EventVm::apply_world_pass_reply`].
    WorldPassRequest(super::WorldPassRequest),
    /// Opcode 0xB3 asks for a Fish Ranking list with c2s 0x04B; s2c 0x04D
    /// fragments answer through [`EventVm::apply_ranking_reply`].
    RankingRequest(super::RankingRequest),
    /// The Fish Ranking list window opens with its rows, or closes with `None`.
    RankingView(Option<super::RankingView>),
    /// A Chocobet window opens (0xB4 cases 0x0F/0x11), or closes with `None`.
    ChocobetWindow(Option<super::ChocobetWindow>),
}

const OWNER_REQUEST_PRIORITY: u8 = 16;

/// Record-zero priority while a participant runs its entry zero.
const BOOTSTRAP_PRIORITY: u8 = 128;

/// One admitted participant whose initialization waits for the staged pass.
/// An owner keeps its full directory ordinal for entry lookup.
pub(in crate::vm) enum StagedInit {
    Root(EventBlock),
    Owner(EventBlock, usize),
}

impl StagedInit {
    fn actor(&self) -> u32 {
        match self {
            Self::Root(block) | Self::Owner(block, _) => block.actor,
        }
    }
}

pub(super) struct Scene {
    dat: Arc<EventDat>,
    /// The event entity. It is the script's own actor, `task.actor`, or the one that 0x7A case 2
    /// borrowed. Request records and the return stack always belong to `task.actor`.
    pub(super) actor: u32,
    /// The state of `task.actor`, which keeps the return stack of 0x1A and 0x1B in a borrow.
    owner_state: SharedActorState,
    /// This task's MOVE goal. The actor's current position stays in the shared
    /// actor work state, so preemption keeps the goal and resumes from there.
    motion: Option<EventPosition>,
    /// Opcode 0x5A steps along the three-dimensional line; 0x1F and 0x31 snap height.
    motion_spatial: bool,
    /// The 0x5A walk made a step without ground-plane progress. The rest of it runs
    /// without the ground pass, which would undo each step toward a goal off the floor.
    motion_settling: bool,
    /// The SMOVE time budget of this task's walk, in frame-delay units. None
    /// for a MOVE walk, which waits only for arrival.
    smove_budget: Option<i16>,
    pending_position: bool,
    pending_event: bool,
    controls_position: bool,
    held: bool,
    scheduler: SchedulerLink,
    task: TaskKey,
    /// Stable slot identity keeps dialog responses attached across preemption.
    dialog_child: Option<TaskKey>,
}

impl Scene {
    /// The scene-latched walk's remaining units (1/60 s, the [`EventVm::tick`]
    /// clock), 0 when no walk is latched or its speed is 0: a zero-speed walk
    /// never arrives, and the host's liveness check reads a constant as a
    /// stall. The lerp in [`EventVm::tick_scene`] travels
    /// `speed * EVENT_SPEED_SCALE * EVENT_COORD_UNITS` event units per second.
    fn motion_units_remaining(&self, from: EventPosition, speed: i32) -> f32 {
        if !self.held {
            return 0.0;
        }
        let Some(goal) = self.motion else { return 0.0 };
        let dx = (goal.x - from.x) as f32;
        let dz = (goal.z - from.z) as f32;
        let dy = if self.motion_spatial {
            (goal.y - from.y) as f32
        } else {
            0.0
        };
        let distance = dx.hypot(dz).hypot(dy);
        let travel_per_sec = speed as f32 * EVENT_SPEED_SCALE * EVENT_COORD_UNITS;
        let budget = self
            .smove_budget
            .map_or(f32::INFINITY, |b| f32::from(b.max(0)));
        if travel_per_sec <= 0.0 {
            return if budget.is_finite() { budget } else { 0.0 };
        }
        (distance / travel_per_sec * WAIT_UNITS_PER_SEC).min(budget)
    }
}

/// A request whose destination and peer identities were resolved by the admission adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeferredTaskRequest {
    pub actor: u32,
    pub peer: u32,
    pub priority: u8,
    pub tag: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeferredTaskResult {
    Stored,
    Occupied,
    Unavailable,
}

impl EventVm {
    /// The cue of 0x5E and 0x6B: the key as `actor`'s idle motion, or, with no key, a stop of
    /// every routine.
    fn push_idle_motion(&mut self, actor: ActorLookup) {
        let cue = if self.eventgetcode2(STOP_ACTION_KEY_OFS) != 0 {
            EventCue::ActorIdleMotion {
                actor,
                key: self.fourcc_at(STOP_ACTION_KEY_OFS),
            }
        } else {
            EventCue::ActorStopAction { actor, key: None }
        };
        self.cues.push(cue);
    }

    pub(super) fn event_tasks_idle(&self) -> bool {
        if self.scene.is_none() {
            return self.finished;
        }
        if !self.owns_scheduler() {
            return false;
        }
        !self.scene_waiting()
    }

    pub(super) fn advance_completion_phase(&mut self) {
        if let Some(scene) = &self.scene {
            if !scene.scheduler.is_owner() {
                return;
            }
            let scheduler = scene.scheduler.get().unwrap();
            let reset = self.event_signals.lock().unwrap().completion.phase
                == super::CompletionPhase::Reset;
            let reset_root = reset
                && scheduler
                    .lock()
                    .unwrap()
                    .actors
                    .get(&scene.task.actor)
                    .is_some_and(|queue| queue.dispatch.ready);
            scheduler.lock().unwrap().advance_completion();
            if reset_root {
                self.finished = true;
                self.wait = None;
            }
        } else if self.event_signals.lock().unwrap().completion.phase
            == super::CompletionPhase::Reset
        {
            self.finished = true;
            self.wait = None;
            let mut state = self.actor_state.lock().unwrap();
            state.jump_index = 0;
            state.jump_table.fill(0);
            self.event_signals.lock().unwrap().completion.phase = super::CompletionPhase::Running;
        }
    }

    /// Store a deferred request in the destination context, which owns the record.
    /// Both identities need a current publication, a context and dispatch readiness.
    pub fn defer_task_request(&mut self, request: DeferredTaskRequest) -> DeferredTaskResult {
        let Some(scene) = &self.scene else {
            return DeferredTaskResult::Unavailable;
        };
        let Some(scheduler) = scene.scheduler.get() else {
            return DeferredTaskResult::Unavailable;
        };
        {
            let queue = scheduler.lock().unwrap();
            let require_current = queue.require_current;
            if ![request.actor, request.peer].iter().all(|actor| {
                queue.actors.get(actor).is_some_and(|record| {
                    (!require_current || queue.publication_matches(*actor)) && record.dispatch.ready
                })
            }) {
                return DeferredTaskResult::Unavailable;
            }
        }
        let Some(block) = scene.dat.block_for_actor(request.actor) else {
            return DeferredTaskResult::Unavailable;
        };
        // The original reads the entry table without a bounds check. Kuluu rejects a
        // tag outside the table because no recorded contract covers the value read past it.
        let Some(&entry) = block.event_offsets.get(usize::from(request.tag)) else {
            return DeferredTaskResult::Unavailable;
        };
        let vm = self.task_vm(&scheduler, block, request.actor, usize::from(entry));
        let result = scheduler.lock().unwrap().defer(
            request.actor,
            request.peer,
            request.priority,
            request.tag,
            Box::new(vm),
        );
        result
    }

    /// Build a task interpreter bound to `actor`'s context in this event's scheduler.
    /// The caller must not hold the scheduler lock.
    fn task_vm(
        &self,
        scheduler: &Arc<Mutex<Scheduler>>,
        block: &EventBlock,
        actor: u32,
        entry: usize,
    ) -> EventVm {
        let scene = self.scene.as_ref().unwrap();
        let player = if actor == ZONE_PLAYER_ACTOR {
            self.shared_player_position().unwrap_or_default()
        } else {
            EventPosition::default()
        };
        let mut vm = EventVm::start_at_shared(
            block,
            entry,
            self.speaker_index,
            self.params(),
            self.work_zone.clone(),
        );
        vm.actor_types = self.actor_types.clone();
        vm.entity_positions = self.entity_positions.clone();
        vm.weather_forecast = self.weather_forecast.clone();
        vm.game_clock = self.game_clock;
        vm.player_race = self.player_race;
        vm.player_name = self.player_name;
        vm.actor_names = self.actor_names.clone();
        vm.mog_visit_members = self.mog_visit_members;
        vm.casting_time = self.casting_time.clone();
        vm.event_data_entry_67 = self.event_data_entry_67;
        vm.zone_rects = self.zone_rects.clone();
        vm.current_zone = self.current_zone;
        vm.dat_root = self.dat_root.clone();
        vm.chocobo_race_data = self.chocobo_race_data.clone();
        vm.shared_player = self.shared_player.clone();
        vm.identity_provider_attached = self.identity_provider_attached;
        vm.attach_task_scene(
            scene.dat.clone(),
            actor,
            player,
            SchedulerLink::Task(Arc::downgrade(scheduler)),
            TaskKey {
                actor,
                slot: 0,
                generation: 0,
            },
        );
        vm
    }

    pub fn progress_stamp(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut state = std::collections::hash_map::DefaultHasher::new();
        self.exec_pointer.hash(&mut state);
        {
            let signals = self.event_signals.lock().unwrap();
            (
                signals.message_open,
                signals.send_tag_pending,
                signals.completion,
            )
                .hash(&mut state);
        }
        self.move_units_remaining().to_bits().hash(&mut state);
        {
            let actor = self.actor_state.lock().unwrap();
            actor.work_local.hash(&mut state);
            actor.jump_table.hash(&mut state);
            actor.jump_index.hash(&mut state);
            actor.movement.speed.hash(&mut state);
            actor
                .movement
                .position
                .map(|p| (p.x, p.y, p.z, p.heading))
                .hash(&mut state);
        }
        self.shared_player_position()
            .map(|p| (p.x, p.y, p.z, p.heading))
            .hash(&mut state);
        self.work_zone.lock().unwrap().hash(&mut state);
        self.wait
            .as_ref()
            .map(|w| w.remaining_units.to_bits())
            .hash(&mut state);
        for hold in &self.move_holds {
            hold.remaining_units.to_bits().hash(&mut state);
        }
        for hold in &self.action_holds {
            hold.remaining_units.to_bits().hash(&mut state);
        }
        if let Some(scene) = &self.scene {
            if scene.scheduler.is_owner() {
                let scheduler = scene.scheduler.get().unwrap();
                let scheduler = scheduler.lock().unwrap();
                for (&actor, queue) in &scheduler.actors {
                    actor.hash(&mut state);
                    queue.selected.hash(&mut state);
                    (
                        queue.deferred.priority,
                        queue.deferred.tag,
                        queue.deferred.phase,
                        queue.deferred.peer,
                    )
                        .hash(&mut state);
                    queue.deferred.wait_remaining.to_bits().hash(&mut state);
                    for record in &queue.records {
                        (record.priority, record.tag, record.phase, record.generation)
                            .hash(&mut state);
                        record.wait_remaining.to_bits().hash(&mut state);
                        if let Some(TaskBody::Vm(vm)) = &record.body {
                            vm.progress_stamp().hash(&mut state);
                        }
                    }
                }
            }
        }
        state.finish()
    }

    pub fn attach_scene(&mut self, dat: Arc<EventDat>, actor: u32, player: EventPosition) {
        let (scheduler, task) = Scheduler::new(
            actor,
            self.actor_state.clone(),
            self.initial_tag,
            self.standalone_wait_remaining,
            self.event_signals.clone(),
        );
        let player_state = if actor == ZONE_PLAYER_ACTOR {
            self.actor_state.clone()
        } else {
            Arc::new(Mutex::new(Default::default()))
        };
        player_state.lock().unwrap().movement.position = Some(player);
        self.shared_player = Some(player_state);
        self.attach_task_scene(dat, actor, player, SchedulerLink::Owner(scheduler), task);
    }

    fn attach_task_scene(
        &mut self,
        dat: Arc<EventDat>,
        actor: u32,
        player: EventPosition,
        scheduler: SchedulerLink,
        task: TaskKey,
    ) {
        self.actor_state = {
            let scheduler = scheduler.get().unwrap();
            let mut scheduler = scheduler.lock().unwrap();
            self.event_signals = scheduler.event_signals.clone();
            if actor == ZONE_PLAYER_ACTOR {
                // Admitted player tasks alias the event's existing player state.
                let state = self.shared_player.as_ref().unwrap().clone();
                scheduler.context(actor);
                scheduler.actors.get_mut(&actor).unwrap().state = state.clone();
                state
            } else {
                scheduler.context(actor)
            }
        };
        if self.actor_state.lock().unwrap().movement.position.is_none() {
            let position = if actor == ZONE_PLAYER_ACTOR {
                Some(player)
            } else {
                self.entity_positions.get(&actor).copied()
            };
            self.actor_state.lock().unwrap().movement.position = position;
        }
        self.scene = Some(Scene {
            dat,
            actor,
            owner_state: self.actor_state.clone(),
            motion: None,
            motion_spatial: false,
            motion_settling: false,
            smove_budget: None,
            pending_position: false,
            pending_event: false,
            controls_position: false,
            held: false,
            scheduler,
            task,
            dialog_child: None,
        });
    }

    /// Set current entity/table identity without changing suppression or readiness.
    /// A removal preserves queued records but revokes later request admission.
    /// Session triggers attach this provider before their initial dispatch. Raw
    /// standalone fixtures retain queue-only setup until a test binds a provider.
    /// Identities without an event block are published too, because member
    /// selectors resolve player characters, and players have no block.
    pub fn set_actor_presence(&mut self, actor: u32, table_position: Option<u16>) {
        self.identity_provider_attached = true;
        let Some(scene) = &self.scene else { return };
        let Some(scheduler) = scene.scheduler.get() else {
            return;
        };
        let mut scheduler = scheduler.lock().unwrap();
        scheduler.require_current = true;
        scheduler.publish_identity(actor, table_position);
        if scene.dat.block_for_actor(actor).is_none() && scene.task.actor != actor {
            return;
        }
        if let Some(queue) = scheduler.actors.get_mut(&actor) {
            if let Some(table_position) = table_position {
                queue.dispatch.table_position = table_position;
            }
        }
    }

    /// Replace the group roster that party and alliance member selectors read.
    /// Entity presence stays with [`Self::set_actor_presence`].
    pub fn set_group_roster(&mut self, roster: GroupRoster) {
        let Some(scheduler) = self.scene.as_ref().and_then(|scene| scene.scheduler.get()) else {
            return;
        };
        scheduler.lock().unwrap().group = roster;
    }

    /// Apply host table order and readiness independently of identity currency.
    pub fn set_actor_dispatch(&mut self, actor: u32, dispatch: ActorDispatch) {
        let Some(scene) = &self.scene else { return };
        if scene.dat.block_for_actor(actor).is_none() && scene.task.actor != actor {
            return;
        }
        let Some(scheduler) = scene.scheduler.get() else {
            return;
        };
        let mut scheduler = scheduler.lock().unwrap();
        scheduler.context(actor);
        scheduler.actors.get_mut(&actor).unwrap().dispatch = dispatch;
    }

    /// Advance interpreter clocks only for the actor's selected active record.
    pub(super) fn interpreter_clock_selected(&self) -> bool {
        let Some(scene) = &self.scene else {
            return true;
        };
        let Some(scheduler) = scene.scheduler.get() else {
            return false;
        };
        let scheduler = scheduler.lock().unwrap();
        let Some(queue) = scheduler.actors.get(&scene.task.actor) else {
            return false;
        };
        let slot = queue.minimum_slot();
        let record = &queue.records[slot];
        queue.dispatch.ready
            && record.priority != u8::MAX
            && slot == scene.task.slot
            && record.generation == scene.task.generation
    }

    pub(super) fn task_wait_remaining(&self) -> f32 {
        self.scene
            .as_ref()
            .and_then(|scene| {
                scene.scheduler.get().and_then(|scheduler| {
                    scheduler
                        .lock()
                        .unwrap()
                        .record(scene.task)
                        .map(|record| record.wait_remaining)
                })
            })
            .unwrap_or(self.standalone_wait_remaining)
    }

    pub(super) fn set_task_wait_remaining(&mut self, remaining: f32) {
        if let Some(scene) = &self.scene {
            if let Some(scheduler) = scene.scheduler.get() {
                if let Some(record) = scheduler.lock().unwrap().record_mut(scene.task) {
                    record.wait_remaining = remaining;
                }
            }
        } else {
            self.standalone_wait_remaining = remaining;
        }
    }

    /// Accumulate one event clock input; child task clocks never publish another copy.
    pub(super) fn supply_scene_elapsed(&mut self, elapsed: f32) {
        let Some(scene) = &self.scene else { return };
        if !scene.scheduler.is_owner() {
            return;
        }
        let scheduler = scene.scheduler.get().unwrap();
        let mut scheduler = scheduler.lock().unwrap();
        scheduler.elapsed = Some(scheduler.elapsed.unwrap_or_default() + elapsed);
    }

    pub(super) fn owns_scheduler(&self) -> bool {
        self.scene
            .as_ref()
            .is_some_and(|scene| scene.scheduler.is_owner())
    }

    /// The local player's shared position, or None when this event carries no
    /// zone-block scene to own it.
    pub(super) fn shared_player_position(&self) -> Option<EventPosition> {
        self.shared_player
            .as_ref()
            .and_then(|p| p.lock().unwrap().movement.position)
    }

    /// Where the event has a loaded actor: its scripted position, else the
    /// position the server gave it.
    fn loaded_position(&self, target: ActorLookup) -> Option<EventPosition> {
        let actor = self.reqset_actor(target)?;
        if actor == ZONE_PLAYER_ACTOR {
            return self.shared_player_position();
        }
        let scene = self.scene.as_ref()?;
        let state = if actor == scene.actor {
            Some(self.actor_state.clone())
        } else {
            scene.scheduler.get().and_then(|scheduler| {
                let scheduler = scheduler.lock().unwrap();
                scheduler
                    .actors
                    .get(&actor)
                    .map(|queue| queue.state.clone())
            })
        };
        state
            .and_then(|state| state.lock().unwrap().movement.position)
            .or_else(|| self.entity_positions.get(&actor).copied())
    }

    /// The distance between the two actors `OP_ACTOR_DISTANCE` names, or 0 when
    /// one is not loaded.
    fn actor_distance(&self) -> i32 {
        let from = self.loaded_position(ActorLookup(self.eventgetcode2(3)));
        let to = self.loaded_position(ActorLookup(self.eventgetcode2(7)));
        from.zip(to).map_or(0.0, |(from, to)| from.distance(to)) as i32
    }

    /// Update the shared local-player cell: the zone block's 0x37/0x39 snaps
    /// write here so every sibling VM that walks or reads the local player
    /// sees the new position.
    pub(super) fn set_shared_player_position(&mut self, position: EventPosition) {
        if let Some(p) = &self.shared_player {
            p.lock().unwrap().movement.position = Some(position);
        }
    }

    /// Stores the goal of a 0x1F or 0x5A walk of the local player. The host grounds
    /// the player's steps while the walk runs, and the cue tells it that a walk began.
    fn start_player_walk(&mut self, spatial: bool) {
        let goal = self.position_operands(MOVE_GOAL_OFS, false);
        let Some(scene) = self.scene.as_mut() else {
            return;
        };
        scene.motion = Some(goal);
        scene.motion_spatial = spatial;
        scene.controls_position = true;
        if let Some(player) = &self.shared_player {
            player.lock().unwrap().movement.walk_spatial = spatial;
        }
        self.cues.push(EventCue::ActorMove {
            actor: ActorLookup::LOCAL_PLAYER,
            goal,
            speed: self.movement_speed(),
            spatial,
        });
    }

    /// Takes the floor height the host found under a player walk. A 0x1F walk
    /// meets no wall or door, so its ground position stays the walk's own
    /// (docs/event-player-walk-collision-observations-implement-c399-w27-20261224.json).
    /// A blocked 0x5A walk goes on from where collision left it
    /// (docs/event-player-walk-collision-20261222.json).
    /// Returns the corrected position.
    pub fn correct_player_walk(
        &mut self,
        resolved: EventPosition,
        blocked: bool,
    ) -> Option<EventPosition> {
        let mut position = self.shared_player_position()?;
        let spatial = self
            .shared_player
            .as_ref()
            .is_some_and(|p| p.lock().unwrap().movement.walk_spatial);
        if blocked && spatial {
            position.x = resolved.x;
            position.z = resolved.z;
        }
        position.y = resolved.y;
        self.set_shared_player_position(position);
        Some(position)
    }

    pub(super) fn movement_speed(&self) -> i32 {
        self.actor_state.lock().unwrap().movement.speed
    }

    pub(super) fn set_movement_speed(&mut self, speed: i32) {
        self.actor_state.lock().unwrap().movement.speed = speed;
    }

    pub fn controls_player_position(&self) -> bool {
        self.scene.as_ref().is_some_and(|s| s.controls_position)
    }

    pub fn controlled_position(&self) -> Option<EventPosition> {
        self.scene
            .as_ref()
            .filter(|_| self.controls_player_position())
            .and_then(|_| self.shared_player_position())
    }

    // research/XiEvents/OpCodes/0x0082.md reads the event actor in native RID coordinates.
    pub(super) fn event_entity_rid_position(&self) -> Option<[f32; 3]> {
        let scene = self.scene.as_ref()?;
        let p = if scene.actor == ZONE_PLAYER_ACTOR {
            self.shared_player_position().unwrap_or_default()
        } else {
            self.actor_work_position()
                .or_else(|| self.entity_positions.get(&scene.actor).copied())?
        };
        Some([
            p.x as f32 / EVENT_COORD_UNITS,
            p.y as f32 / EVENT_COORD_UNITS,
            p.z as f32 / EVENT_COORD_UNITS,
        ])
    }

    pub fn take_scene_actions(&mut self) -> Vec<SceneAction> {
        std::mem::take(&mut self.scene_actions)
    }

    pub fn acknowledge_position(&mut self, position: EventPosition) {
        self.set_shared_player_position(position);
        if let Some(scene) = &mut self.scene {
            if scene.pending_position {
                self.scene_actions
                    .push(SceneAction::PlayerPosition(position));
            }
            scene.pending_position = false;
        }
        self.for_each_child_vm(&mut |vm| vm.acknowledge_position(position));
    }

    pub fn reject_position(&mut self) {
        if let Some(position) = self.shared_player_position() {
            self.acknowledge_position(position);
        }
    }

    pub fn acknowledge_event(&mut self) {
        if let Some(scene) = &mut self.scene {
            scene.pending_event = false;
        }
        self.for_each_child_vm(&mut |vm| vm.acknowledge_event());
    }

    pub(super) fn scene_waiting(&self) -> bool {
        let Some(scene) = &self.scene else {
            return false;
        };
        scene.held
            || (scene.scheduler.is_owner()
                && scene.scheduler.get().is_some_and(|scheduler| {
                    scheduler
                        .lock()
                        .unwrap()
                        .actors
                        .values()
                        .any(|queue| queue.active())
                }))
    }

    /// Root occupancy keeps dispatch ticking without becoming a separate liveness hold.
    pub(super) fn scene_holding(&self) -> bool {
        let Some(scene) = &self.scene else {
            return false;
        };
        if scene.held {
            return true;
        }
        if !scene.scheduler.is_owner() {
            return false;
        }
        scene.scheduler.get().is_some_and(|scheduler| {
            scheduler
                .lock()
                .unwrap()
                .actors
                .iter()
                .any(|(&actor, queue)| {
                    queue.records.iter().enumerate().any(|(slot, record)| {
                        record.priority != u8::MAX
                            && !(actor == scene.task.actor
                                && slot == scene.task.slot
                                && record.generation == scene.task.generation)
                    })
                })
        })
    }

    pub(super) fn scene_requests_call_stack_full(&self, own_full_stack: bool) -> bool {
        if !(own_full_stack
            || self.finished
            || self.parked_on_request
            || self.current_opcode() == OP_REQWAIT)
        {
            return false;
        }
        let Some(scene) = &self.scene else {
            return false;
        };
        if !scene.scheduler.is_owner() || (scene.held && scene.motion.is_some()) {
            return false;
        }
        let scheduler = scene.scheduler.get().unwrap();
        let scheduler = scheduler.lock().unwrap();
        let mut found = false;
        for queue in scheduler
            .actors
            .values()
            .filter(|queue| queue.active() && queue.dispatch.ready)
        {
            match &queue.records[queue.minimum_slot()].body {
                Some(TaskBody::Root) if own_full_stack => {
                    found = true;
                }
                Some(TaskBody::Root) if self.parked_on_request => {
                    continue;
                }
                Some(TaskBody::Vm(vm)) if vm.park() == super::Park::CallStackFull => {
                    found = true;
                }
                _ => return false,
            }
        }
        found
    }

    pub(super) fn scene_requests_waiting(&self) -> bool {
        let Some(scene) = &self.scene else {
            return false;
        };
        if !scene.scheduler.is_owner() || !(self.finished || self.parked_on_request) {
            return false;
        }
        let scheduler = scene.scheduler.get().unwrap();
        let scheduler = scheduler.lock().unwrap();
        scheduler
            .actors
            .values()
            .filter(|queue| queue.active() && queue.dispatch.ready)
            .any(|queue| match &queue.records[queue.minimum_slot()].body {
                Some(TaskBody::Root) => self.parked_on_request,
                Some(TaskBody::Vm(vm)) => vm.park() == super::Park::RequestWait,
                None => false,
            })
    }

    pub(super) fn resume_scene(&mut self) {
        if let Some(scene) = &mut self.scene {
            scene.held = false;
        }
    }

    /// Select each admitted actor once, observing synchronous insertions before its turn.
    pub(super) fn step_scene(&mut self) -> StepResult {
        if self.force_cancelled || self.scene_cancelled {
            return StepResult::Cancelled;
        }
        let scheduler = self.scene.as_ref().unwrap().scheduler.get().unwrap();
        let elapsed = scheduler.lock().unwrap().elapsed.take();
        let mut after = None;
        let mut surfaced = None;
        let mut root_message_ack = false;
        let mut pass_action_starts: Vec<(ActorLookup, FourCc)> = Vec::new();
        loop {
            let next = scheduler.lock().unwrap().next_actor(after);
            let Some(next) = next else { break };
            after = Some(next);
            let key = scheduler.lock().unwrap().select(next.1);
            let Some(key) = key else { continue };
            let body = scheduler
                .lock()
                .unwrap()
                .record_mut(key)
                .and_then(|record| record.body.take());
            let Some(mut body) = body else { continue };
            let root = matches!(body, TaskBody::Root);
            let (result, finished) = match &mut body {
                TaskBody::Root => {
                    self.step_elapsed = elapsed;
                    let result = self.step_inner();
                    self.step_elapsed = None;
                    (result, self.finished)
                }
                TaskBody::Vm(vm) => {
                    vm.action_holds = self.action_holds.clone();
                    vm.pending_action_holds = self.pending_action_holds.clone();
                    vm.sibling_action_starts = self
                        .pending_action_starts
                        .iter()
                        .chain(&pass_action_starts)
                        .cloned()
                        .collect();
                    vm.move_holds = self.move_holds.clone();
                    vm.step_elapsed = elapsed;
                    let from = vm.exec_pointer;
                    let result = vm.step();
                    // A 0x51 in this task also ends the zone routine for the
                    // tasks after it in this pass, not only after the host drain.
                    for cue in &vm.cues {
                        if let EventCue::ZoneSchedulerStop { key } = cue {
                            self.release_zone_routine(*key);
                            pass_action_starts
                                .retain(|(a, k)| !(*a == ActorLookup::ZONE && k == key));
                        }
                    }
                    pass_action_starts.extend(vm.pending_action_starts.iter().cloned());
                    tracing::trace!(
                        target: "event_trace",
                        actor = key.actor,
                        slot = key.slot,
                        from,
                        to = vm.exec_pointer,
                        "scene task step"
                    );
                    for cue in vm.take_cues() {
                        self.cues
                            .push(cue.resolve_event_actor(ActorLookup(key.actor)));
                    }
                    self.scene_actions.extend(vm.take_scene_actions());
                    self.message_publications
                        .extend(vm.take_message_publications());
                    // Tasks share the parameter store, and a task that wrote none has length 0.
                    self.param_len = self.param_len.max(vm.param_len);
                    if let Some(scene) = &mut self.scene {
                        scene.controls_position |= vm.controls_player_position();
                    }
                    (result, vm.finished)
                }
            };
            let mut retire = finished
                || matches!(
                    result,
                    StepResult::Done | StepResult::Spun(_) | StepResult::Cancelled
                )
                || (!root && matches!(result, StepResult::Unimplemented(_)));
            match &result {
                StepResult::AwaitMessage(_) | StepResult::AwaitChoice(_) => {
                    if !root {
                        if self.pending_message.is_some()
                            || self.pending_choice.is_some()
                            || surfaced.is_some()
                        {
                            tracing::warn!(
                                actor = key.actor,
                                "dropping a competing event dialog task"
                            );
                            retire = true;
                        } else {
                            self.scene.as_mut().unwrap().dialog_child = Some(key);
                            surfaced = Some(result.clone());
                        }
                    } else {
                        surfaced = Some(result.clone());
                    }
                }
                StepResult::AwaitServerAck(_) if surfaced.is_none() => {
                    surfaced = Some(result.clone())
                }
                // The runner dismisses the shared message marker on this result and
                // runs the root again; dropping it leaves the script parked on the
                // open message until the event is cancelled.
                StepResult::AwaitMessageAck if root => root_message_ack = true,
                StepResult::Cancelled => surfaced = Some(result.clone()),
                StepResult::Unimplemented(_) | StepResult::Spun(_) if root => {
                    surfaced = Some(result.clone())
                }
                _ => {}
            }
            let mut queue = scheduler.lock().unwrap();
            if retire {
                queue.retire(key);
                if let Some(scene) = &mut self.scene {
                    if scene.dialog_child == Some(key) {
                        scene.dialog_child = None;
                    }
                }
            } else if let Some(record) = queue.record_mut(key) {
                record.body = Some(body);
            }
            drop(queue);
            // The task that raised the abort keeps its record; later actors wait for the next pass.
            if self.actor_pass_aborted() {
                break;
            }
        }
        surfaced
            .or_else(|| root_message_ack.then_some(StepResult::AwaitMessageAck))
            .unwrap_or_else(|| {
                if scheduler
                    .lock()
                    .unwrap()
                    .actors
                    .values()
                    .any(|queue| queue.active())
                {
                    StepResult::Waiting
                } else {
                    StepResult::Idle
                }
            })
    }

    pub(super) fn tick_tasks(&mut self, dt: f32) {
        let ground = self.event_ground.clone();
        let holds = self.server_height_holds.clone();
        self.for_each_child_vm(&mut |vm| {
            // A task's walk asks the floor query of its event.
            vm.event_ground = ground.clone();
            vm.server_height_holds = holds.clone();
            vm.tick(dt);
        });
    }

    /// Advance this task's MOVE goal while its case-1 poll holds, using the
    /// host clock. The caller runs this only for the actor's selected record,
    /// so a suspended goal does not move the actor.
    ///
    /// An SMOVE walk moves only while its budget is positive. Each movement
    /// step spends one frame delay of the budget, so a suspended task keeps it.
    ///
    /// Each step writes the shared actor work position. The player publishes
    /// it as a scene action. Another actor publishes it as
    /// [`EventCue::ActorTransform`], the only transform source for its walk.
    ///
    /// A 0x1F step of another actor is committed only over floor. Over no floor the
    /// actor is drawn one step from the last committed position, and the walk stays
    /// polled (measured, record
    /// docs/combined-build-checks-implement-d433-w277-20261227.json, `event_779`).
    pub(super) fn tick_scene(&mut self, dt: f32) {
        let Some(scene) = &mut self.scene else { return };
        if !scene.held {
            return;
        }
        let Some(goal) = scene.motion else { return };
        if scene.smove_budget.is_some_and(|budget| budget <= 0) {
            return;
        }
        // Each selected movement poll spends the SMOVE budget, arrival included.
        if let Some(budget) = scene.smove_budget {
            scene.smove_budget = Some(smove::budget_after_delay(
                budget,
                super::whole_wait_units(dt),
            ));
        }
        let player = scene.actor == ZONE_PLAYER_ACTOR;
        // Only 0x1F was measured: 0x5A, SMOVE and the player keep every step.
        let commits_over_floor = !player && !scene.motion_spatial && scene.smove_budget.is_none();
        let position = {
            let mut actor = self.actor_state.lock().unwrap();
            // An actor that keeps its server or 0x33 height is not expected on a floor.
            let height_held =
                actor.movement.floor_snap_hold || self.server_height_holds.contains(&scene.actor);
            let floorless_step = actor.movement.floorless_step;
            let speed = actor.movement.speed;
            if !player && speed <= 0 && scene.smove_budget.is_none() {
                // A zero-speed walk never arrives. Abandon it so the poll
                // falls through instead of stalling the event.
                scene.motion = None;
                return;
            }
            let Some(current) = (if player {
                Some(actor.movement.position.get_or_insert_default())
            } else {
                actor.movement.position.as_mut()
            }) else {
                scene.motion = None;
                return;
            };
            let spatial = scene.motion_spatial;
            let travel = speed as f32 * EVENT_SPEED_SCALE * dt * EVENT_COORD_UNITS;
            // A pass too short to step keeps the drawn position.
            let steps = travel >= 1.0;
            if let Some(held) = floorless_step
                .filter(|held| commits_over_floor && steps && held.drawn == (current.x, current.z))
            {
                (current.x, current.z) = held.from;
            }
            let start = (current.x, current.z);
            let start_height = current.y;
            let dx = (goal.x - current.x) as f32;
            let dz = (goal.z - current.z) as f32;
            let dy = if spatial {
                (goal.y - current.y) as f32
            } else {
                0.0
            };
            let planar = dx.hypot(dz);
            let distance = planar.hypot(dy);
            if player || planar > 0.0 {
                current.heading = heading_toward(dx, dz);
            }
            // 0x1F and 0x31 step on the ground plane. 0x5A takes its step
            // along the three-dimensional line to the goal, so a climb
            // shortens the planar part, and it arrives on all three axes
            // (docs/event-npc-move-provider-live-implement-846d-r46-20261221.json,
            // phase "progress, MOVE2 0x5A"). The step starts from the work
            // height, which `ground_event_actors` set for this frame.
            if distance <= travel {
                current.x = goal.x;
                current.z = goal.z;
                scene.motion = None;
            } else if distance > 0.0 {
                current.x += (dx / distance * travel) as i32;
                current.z += (dz / distance * travel) as i32;
                if spatial {
                    current.y += (dy / distance * travel) as i32;
                }
            }
            if !spatial || scene.motion.is_none() {
                current.y = goal.y;
            }
            let position = *current;
            if commits_over_floor && steps {
                actor.movement.step_origin = Some(StepOrigin {
                    at: (position.x, position.z),
                    height: start_height,
                });
            }
            // A goal off the floor can be farther than one step from the ground
            // under it, so a pass before every step would hold the actor there.
            // Reference actor 682 in Jugner Forest stops over its goal for four
            // frames and then arrives; what ends the wait is not recorded
            // (docs/event-move2-reground-reference-observations-20261221.json).
            if spatial && steps && (position.x, position.z) == start {
                scene.motion_settling = true;
            }
            actor.movement.skip_ground = scene.motion_settling && scene.motion.is_some();
            if commits_over_floor && steps {
                let drawn = (position.x, position.z);
                let held = scene.motion.is_some()
                    && !height_held
                    && ground::floorless_under(
                        self.event_ground.as_deref(),
                        drawn,
                        [position.y, start_height],
                    );
                actor.movement.floorless_step =
                    held.then_some(FloorlessStep { from: start, drawn });
            }
            position
        };
        if player {
            self.scene_actions
                .push(SceneAction::PlayerPosition(position));
        } else {
            self.cues.push(EventCue::ActorTransform {
                actor: ActorLookup::EVENT_ENTITY,
                position,
            });
        }
    }

    /// A 0xBA placement of the local player draws the player at the place
    /// without a server move, as the 0x37 player snap does. Later walks start
    /// from the place, and the end of the event settles or drops it.
    /// Returns false when the target is not the local player.
    pub(super) fn snap_placed_player(
        &mut self,
        target: ActorLookup,
        position: EventPosition,
    ) -> bool {
        if self.scene.is_none() || self.reqset_actor(target) != Some(ZONE_PLAYER_ACTOR) {
            return false;
        }
        self.set_shared_player_position(position);
        self.scene.as_mut().unwrap().controls_position = true;
        self.scene_actions.push(SceneAction::PlayerSnap(position));
        true
    }

    /// The event work heading of the task's own actor, which a placement
    /// without a heading operand keeps.
    pub(super) fn event_entity_heading(&self) -> Option<i32> {
        self.scene.as_ref()?;
        self.loaded_position(ActorLookup::EVENT_ENTITY)
            .map(|position| position.heading)
    }

    /// 0x1E, 0x4A and 0x4B write the turned actor's event work heading, which
    /// 0x3A reads back
    /// (docs/event-actor-turn-lookat-static-research-implement-9e1d-r15-20261215.json).
    /// An actor without a work position keeps none.
    pub(super) fn set_work_heading(&mut self, target: ActorLookup, heading: i32) {
        let Some(scene) = self.scene.as_ref() else {
            return;
        };
        let Some(actor) = self.reqset_actor(target) else {
            return;
        };
        let state = if actor == ZONE_PLAYER_ACTOR {
            self.shared_player.clone()
        } else if actor == scene.actor {
            Some(self.actor_state.clone())
        } else {
            scene.scheduler.get().and_then(|scheduler| {
                let scheduler = scheduler.lock().unwrap();
                scheduler
                    .actors
                    .get(&actor)
                    .map(|queue| queue.state.clone())
            })
        };
        if let Some(state) = state {
            if let Some(position) = &mut state.lock().unwrap().movement.position {
                position.heading = heading;
            }
        }
    }

    /// The one-shot body turn of 0x1E and 0x4A: the yaw from the actor's work
    /// position to the target's. Neither turns when either is not loaded.
    /// Returns the new heading, or `None` when the actor did not turn.
    pub(super) fn turn_work_heading_toward(
        &mut self,
        actor: ActorLookup,
        target: ActorLookup,
    ) -> Option<i32> {
        let from = self.loaded_position(actor)?;
        let to = self.loaded_position(target)?;
        let dx = (to.x - from.x) as f32;
        let dz = (to.z - from.z) as f32;
        if dx == 0.0 && dz == 0.0 {
            return None;
        }
        let heading = heading_toward(dx, dz);
        self.set_work_heading(actor, heading);
        self.start_hold(actor, TURN_HOLD_KEY);
        Some(heading)
    }

    /// A placement made by another actor's script (0x36 or 0xBA) moves the
    /// target's shared work position, so its next walk starts from the place.
    pub(super) fn record_actor_placement(&mut self, target: ActorLookup, position: EventPosition) {
        let Some(scene) = self.scene.as_ref() else {
            return;
        };
        let Some(actor) = self.reqset_actor(target) else {
            return;
        };
        if actor == ZONE_PLAYER_ACTOR {
            return;
        }
        if let Some(scheduler) = scene.scheduler.get() {
            let state = scheduler.lock().unwrap().context(actor);
            state.lock().unwrap().movement.position = Some(position);
        }
    }

    /// The shared state of the actor that `target` names, which may be the executing actor.
    /// With no scene, the executing actor is the only context, so any other actor has none.
    fn named_actor_state(&self, target: ActorLookup) -> Option<SharedActorState> {
        let Some(scene) = self.scene.as_ref() else {
            return target.is_event_entity().then(|| self.actor_state.clone());
        };
        let actor = self.reqset_actor(target)?;
        if actor == ZONE_PLAYER_ACTOR {
            return self.shared_player.clone();
        }
        scene
            .scheduler
            .get()
            .map(|scheduler| scheduler.lock().unwrap().context(actor))
    }

    /// Sets the event speed of the actor that `target` names, in MainSpeed units.
    pub(super) fn set_actor_movement_speed(&mut self, target: ActorLookup, speed: i32) {
        if let Some(state) = self.named_actor_state(target) {
            state.lock().unwrap().movement.speed = speed;
        }
    }

    /// Sets or clears the floor-snap hold of the actor that `target` names (0x33, and 0x59
    /// case 5).
    pub(super) fn set_floor_snap_hold(&mut self, target: ActorLookup, set: bool) {
        if let Some(state) = self.named_actor_state(target) {
            state.lock().unwrap().movement.floor_snap_hold = set;
        }
    }

    /// The scene actor's current work position, seeded at attach time.
    pub(super) fn actor_work_position(&self) -> Option<EventPosition> {
        self.actor_state.lock().unwrap().movement.position
    }

    /// The scene actor's work position, first seeded from the host's entity
    /// positions when the actor had none at attach time, such as an entity the
    /// server placed after the event began.
    fn seed_actor_work_position(&self) -> Option<EventPosition> {
        let scene = self.scene.as_ref()?;
        let mut actor = self.actor_state.lock().unwrap();
        if actor.movement.position.is_none() {
            actor.movement.position = self.entity_positions.get(&scene.actor).copied();
        }
        actor.movement.position
    }

    pub(super) fn scene_move_units(&self) -> f32 {
        let Some(scene) = &self.scene else { return 0.0 };
        let mut maximum = scene.motion_units_remaining(
            self.actor_work_position().unwrap_or_default(),
            self.movement_speed(),
        );
        if scene.scheduler.is_owner() {
            let scheduler = scene.scheduler.get().unwrap();
            for queue in scheduler.lock().unwrap().actors.values() {
                for record in &queue.records {
                    if let Some(TaskBody::Vm(vm)) = &record.body {
                        maximum = maximum.max(vm.move_units_remaining());
                    }
                }
            }
        }
        maximum
    }

    /// Release the queue lock before invoking task code, including host callbacks.
    pub(super) fn with_task_vm<T>(
        &mut self,
        key: TaskKey,
        f: impl FnOnce(&mut EventVm) -> T,
    ) -> Option<T> {
        let scheduler = self.scene.as_ref()?.scheduler.get()?;
        let body = scheduler.lock().unwrap().record_mut(key)?.body.take()?;
        let TaskBody::Vm(mut vm) = body else {
            scheduler.lock().unwrap().record_mut(key)?.body = Some(body);
            return None;
        };
        let result = f(&mut vm);
        if let Some(record) = scheduler.lock().unwrap().record_mut(key) {
            record.body = Some(TaskBody::Vm(vm));
        }
        Some(result)
    }

    pub(super) fn for_each_child_vm(&mut self, f: &mut impl FnMut(&mut EventVm)) {
        if !self.owns_scheduler() {
            return;
        }
        let scheduler = self.scene.as_ref().unwrap().scheduler.get().unwrap();
        let keys = scheduler.lock().unwrap().child_keys();
        for key in keys {
            self.with_task_vm(key, &mut *f);
        }
    }

    /// Whether a task of the event waits for the server's answer to a sent 0x47
    /// position. A scene task keeps this wait apart from [`Self::pending_tag`].
    pub(super) fn position_reply_pending(&self) -> bool {
        let Some(scene) = &self.scene else {
            return false;
        };
        if scene.pending_position || scene.pending_event {
            return true;
        }
        if !scene.scheduler.is_owner() {
            return false;
        }
        let Some(scheduler) = scene.scheduler.get() else {
            return false;
        };
        let scheduler = scheduler.lock().unwrap();
        scheduler.actors.values().any(|queue| {
            queue.records.iter().any(|record| {
                matches!(&record.body, Some(TaskBody::Vm(vm)) if vm.position_reply_pending())
            })
        })
    }

    pub(super) fn any_child_vm(&self, test: impl Fn(&EventVm) -> bool) -> bool {
        let Some(scene) = self.scene.as_ref().filter(|s| s.scheduler.is_owner()) else {
            return false;
        };
        let Some(scheduler) = scene.scheduler.get() else {
            return false;
        };
        let scheduler = scheduler.lock().unwrap();
        scheduler.actors.values().any(|queue| {
            queue
                .records
                .iter()
                .any(|record| matches!(&record.body, Some(TaskBody::Vm(vm)) if test(vm)))
        })
    }

    pub(super) fn child_pending_tag(&self) -> Option<PendingTag> {
        let scene = self.scene.as_ref()?;
        if !scene.scheduler.is_owner() {
            return None;
        }
        let scheduler = scene.scheduler.get()?;
        let scheduler = scheduler.lock().unwrap();
        scheduler.actors.values().find_map(|queue| {
            queue.records.iter().find_map(|record| {
                if let Some(TaskBody::Vm(vm)) = &record.body {
                    vm.pending_tag()
                } else {
                    None
                }
            })
        })
    }

    pub(super) fn clear_frame_holder(&mut self) {
        if let Some(scene) = &mut self.scene {
            scene.dialog_child = None;
        }
    }

    pub(super) fn open_frame_holder(&self) -> Option<TaskKey> {
        self.scene.as_ref().and_then(|scene| scene.dialog_child)
    }

    #[cfg(test)]
    fn active_requests(&self, actor: u32) -> Vec<(u8, u8)> {
        let scheduler = self.scene.as_ref().unwrap().scheduler.get().unwrap();
        let scheduler = scheduler.lock().unwrap();
        scheduler.actors.get(&actor).map_or_else(Vec::new, |queue| {
            queue
                .records
                .iter()
                .filter(|record| record.priority != u8::MAX)
                .map(|record| (record.priority, record.tag))
                .collect()
        })
    }

    #[cfg(test)]
    pub(super) fn with_child_vm<T>(
        &mut self,
        actor: u32,
        index: usize,
        f: impl FnOnce(&mut EventVm) -> T,
    ) -> T {
        let scheduler = self.scene.as_ref().unwrap().scheduler.get().unwrap();
        let mut keys = scheduler
            .lock()
            .unwrap()
            .child_keys()
            .into_iter()
            .filter(|key| key.actor == actor)
            .collect::<Vec<_>>();
        keys.sort_by_key(|key| key.generation);
        self.with_task_vm(keys[index], f).unwrap()
    }

    /// Resolve request operands without inventing identities for unavailable members.
    /// Special-selector gaps retain their literal identity.
    fn reqset_actor(&self, target: ActorLookup) -> Option<u32> {
        let scene = self.scene.as_ref().unwrap();
        if let Some(selector) = MemberSelector::from_lookup(target.0) {
            return self.member_actor(selector);
        }
        match target.0 {
            _ if target.is_local_player() => Some(ZONE_PLAYER_ACTOR),
            _ if target.is_event_entity() => Some(scene.actor),
            _ => Some(target.0),
        }
    }

    /// A cue's member selector, replaced by the identity it names through the
    /// same roster path as request admission. A miss keeps the selector, which
    /// the host reads as no actor; it never becomes the owner.
    pub(crate) fn resolve_member_lookup(&self, lookup: ActorLookup) -> ActorLookup {
        MemberSelector::from_lookup(lookup.0)
            .and_then(|selector| self.member_actor(selector))
            .map_or(lookup, ActorLookup::member)
    }

    /// A member resolves only while the entity table holds its full identity at
    /// the roster's table position. A missing or replaced entity yields no actor.
    pub(crate) fn member_actor(&self, selector: MemberSelector) -> Option<u32> {
        let scheduler = self.scene.as_ref()?.scheduler.get()?;
        let scheduler = scheduler.lock().unwrap();
        let zone = u16::try_from(self.current_zone).ok()?;
        let member = scheduler.group.select(selector, zone)?;
        if self.identity_provider_attached
            && !scheduler.published_at(member.identity, member.table_position)
        {
            return None;
        }
        // The local player's context is keyed by the zone master block, as for the local-player selectors.
        Some(if member.identity == scheduler.group.local_identity {
            ZONE_PLAYER_ACTOR
        } else {
            member.identity
        })
    }

    #[cfg(test)]
    fn request_queued(&self, actor: u32, tag: u8) -> bool {
        self.scene
            .as_ref()
            .and_then(|scene| scene.scheduler.get())
            .is_some_and(|scheduler| scheduler.lock().unwrap().contains(actor, tag))
    }

    #[cfg(test)]
    fn request_stack_full(&self, actor: u32) -> bool {
        self.scene
            .as_ref()
            .and_then(|scene| scene.scheduler.get())
            .is_some_and(|scheduler| scheduler.lock().unwrap().full(actor))
    }

    fn request_at_or_below(&self, actor: u32, priority: u8) -> bool {
        self.scene
            .as_ref()
            .and_then(|scene| scene.scheduler.get())
            .is_some_and(|scheduler| scheduler.lock().unwrap().at_or_below(actor, priority))
    }

    fn actor_has_current_publication(&self, actor: u32) -> bool {
        if !self.identity_provider_attached {
            return true;
        }
        let Some(scene) = &self.scene else {
            return false;
        };
        let Some(scheduler) = scene.scheduler.get() else {
            return false;
        };
        let matches = scheduler.lock().unwrap().publication_matches(actor);
        matches
    }

    fn enqueue_request(
        &mut self,
        actor: u32,
        priority: u8,
        tag: u8,
        entry: Option<usize>,
    ) -> Result<TaskKey, RequestRejection> {
        let Some(scene) = &self.scene else {
            return Err(RequestRejection::Missing);
        };
        let owner = entry.is_some();
        // Directory initialization has separate authority; request opcodes require both identities.
        if !owner
            && (!self.actor_has_current_publication(actor)
                || !self.actor_has_current_publication(scene.actor))
        {
            return Err(RequestRejection::Missing);
        }
        let Some(scheduler) = scene.scheduler.get() else {
            return Err(RequestRejection::Missing);
        };
        let Some(block) = scene.dat.block_for_actor(actor) else {
            return Err(RequestRejection::Missing);
        };
        let Some(entry) = entry.or_else(|| {
            block
                .event_offsets
                .get(usize::from(tag))
                .map(|&entry| usize::from(entry))
        }) else {
            return Err(RequestRejection::Missing);
        };
        let child = self.task_vm(&scheduler, block, actor, entry);
        let result =
            scheduler
                .lock()
                .unwrap()
                .enqueue(actor, priority, tag, Box::new(child), owner);
        result
    }

    #[cfg(test)]
    fn push_request(&mut self, actor: u32, priority: u8, tag: u8) -> bool {
        self.enqueue_request(actor, priority, tag, None).is_ok()
    }

    /// Admit one participant context, then initialize it.
    /// While bootstrap is staged, initialization waits for [`Self::finish_bootstrap`].
    /// An actor that already has a context or a staged initialization is not admitted again.
    pub fn spawn_owner(&mut self, block: &EventBlock, ordinal: usize) {
        if block.event_offsets.get(ordinal).is_none() {
            return;
        }
        let Some(scheduler) = self.scene.as_ref().and_then(|scene| scene.scheduler.get()) else {
            return;
        };
        {
            let mut scheduler = scheduler.lock().unwrap();
            if scheduler
                .actors
                .get(&block.actor)
                .is_some_and(|queue| queue.initialized)
            {
                return;
            }
            scheduler.context(block.actor);
            if let Some(&position) = scheduler.publications.get(&block.actor) {
                scheduler
                    .actors
                    .get_mut(&block.actor)
                    .unwrap()
                    .dispatch
                    .table_position = position;
            }
        }
        if let Some(staged) = self.staged_bootstrap.as_mut() {
            if !staged.iter().any(|init| init.actor() == block.actor) {
                staged.push(StagedInit::Owner(block.clone(), ordinal));
            }
            return;
        }
        self.initialize_owner(block, ordinal);
    }

    /// Hold every entry zero until all admitted participant contexts exist.
    /// The root record stays unused until its own initialization, so earlier
    /// bootstrap requests see the same free records as the original.
    pub(crate) fn stage_bootstrap(&mut self, root: &EventBlock) {
        self.staged_bootstrap = Some(vec![StagedInit::Root(root.clone())]);
        let Some(scene) = self.scene.as_ref() else {
            return;
        };
        let task = scene.task;
        let Some(scheduler) = scene.scheduler.get() else {
            return;
        };
        let mut scheduler = scheduler.lock().unwrap();
        if let Some(record) = scheduler.record_mut(task) {
            record.priority = u8::MAX;
            record.tag = 0;
        }
        if let Some(queue) = scheduler.actors.get_mut(&task.actor) {
            queue.initialized = false;
        }
    }

    /// Initialize the staged participants in actor-table order.
    /// Selected dispatch then waits for one readiness pass in [`Self::step`].
    /// Specification: `docs/event-global-init-observations.json`.
    pub(crate) fn finish_bootstrap(&mut self) {
        let Some(mut staged) = self.staged_bootstrap.take() else {
            return;
        };
        if let Some(scheduler) = self.scene.as_ref().and_then(|scene| scene.scheduler.get()) {
            let scheduler = scheduler.lock().unwrap();
            staged.sort_by_cached_key(|init| {
                let actor = init.actor();
                scheduler
                    .publications
                    .get(&actor)
                    .copied()
                    .unwrap_or_else(|| match scheduler.actors.get(&actor) {
                        Some(queue) => queue.dispatch.table_position,
                        None => {
                            tracing::debug!(
                                actor,
                                "staged participant has no table entry; it initializes last"
                            );
                            u16::MAX
                        }
                    })
            });
        }
        for init in staged {
            match init {
                StagedInit::Root(block) => self.initialize_root(&block),
                StagedInit::Owner(block, ordinal) => self.initialize_owner(&block, ordinal),
            }
        }
        self.dispatch_gate = super::DispatchGate::Held;
    }

    /// Run the root's entry zero in record zero, then reseed its selected entry.
    /// Seeding overwrites record zero, as the original initializer does.
    fn initialize_root(&mut self, block: &EventBlock) {
        let Some(scheduler) = self.scene.as_ref().and_then(|scene| scene.scheduler.get()) else {
            self.run_initial_entry(block);
            return;
        };
        let actor = self.scene.as_ref().unwrap().actor;
        let key =
            scheduler
                .lock()
                .unwrap()
                .seed_initial(actor, BOOTSTRAP_PRIORITY, 0, TaskBody::Root);
        self.scene.as_mut().unwrap().task = key;
        self.run_initial_entry(block);
        let tag = self.initial_tag;
        let reseeded = match scheduler.lock().unwrap().record_mut(key) {
            Some(record) => {
                record.priority = OWNER_REQUEST_PRIORITY;
                record.tag = tag;
                true
            }
            None => false,
        };
        if !reseeded {
            // The bootstrap cleared its own record; seeding makes record zero active again.
            let key = scheduler.lock().unwrap().seed_initial(
                actor,
                OWNER_REQUEST_PRIORITY,
                tag,
                TaskBody::Root,
            );
            self.scene.as_mut().unwrap().task = key;
        }
    }

    /// Run a participant's entry zero in record zero at bootstrap priority.
    /// Record zero then takes the selected entry, priority 16 and the ordinal's low byte.
    /// Other records keep requests that earlier bootstraps queued for this actor.
    fn initialize_owner(&mut self, block: &EventBlock, ordinal: usize) {
        let Some(&selected) = block.event_offsets.get(ordinal) else {
            return;
        };
        let Some(scheduler) = self.scene.as_ref().and_then(|scene| scene.scheduler.get()) else {
            return;
        };
        let child = self.task_vm(&scheduler, block, block.actor, usize::from(selected));
        let key = scheduler.lock().unwrap().seed_initial(
            block.actor,
            BOOTSTRAP_PRIORITY,
            0,
            TaskBody::Vm(Box::new(child)),
        );
        self.run_owner_initial(key, block);
        let tag = ordinal as u8;
        let reseeded = match scheduler.lock().unwrap().record_mut(key) {
            Some(record) if record.body.is_some() => {
                record.priority = OWNER_REQUEST_PRIORITY;
                record.tag = tag;
                true
            }
            _ => false,
        };
        if !reseeded {
            let child = self.task_vm(&scheduler, block, block.actor, usize::from(selected));
            scheduler.lock().unwrap().seed_initial(
                block.actor,
                OWNER_REQUEST_PRIORITY,
                tag,
                TaskBody::Vm(Box::new(child)),
            );
        }
    }

    fn run_owner_initial(&mut self, key: TaskKey, block: &EventBlock) {
        let elapsed_secs = self.bootstrap_elapsed_secs;
        if let Some((messages, actions, cues)) = self.with_task_vm(key, |participant| {
            participant.bootstrap_elapsed_secs = elapsed_secs;
            participant.run_initial_entry(block);
            (
                participant.take_message_publications(),
                participant.take_scene_actions(),
                participant.take_cues(),
            )
        }) {
            self.message_publications.extend(messages);
            self.scene_actions.extend(actions);
            self.cues.extend(
                cues.into_iter()
                    .map(|cue| cue.resolve_event_actor(ActorLookup(block.actor))),
            );
        }
    }

    /// The actor and queue slot the opcode trace files this task under.
    pub(super) fn trace_task(&self) -> (u32, usize) {
        self.scene
            .as_ref()
            .map_or((0, 0), |scene| (scene.task.actor, scene.task.slot))
    }

    pub(super) fn request_phase(&self) -> RequestPhase {
        let Some(scene) = &self.scene else {
            return RequestPhase::New;
        };
        scene
            .scheduler
            .get()
            .and_then(|scheduler| {
                scheduler
                    .lock()
                    .unwrap()
                    .record(scene.task)
                    .map(|record| record.phase)
            })
            .unwrap_or_default()
    }

    fn set_request_phase(&mut self, phase: RequestPhase) {
        let Some(scene) = &self.scene else { return };
        if let Some(scheduler) = scene.scheduler.get() {
            if let Some(record) = scheduler.lock().unwrap().record_mut(scene.task) {
                record.phase = phase;
            }
        }
    }

    fn request_target_present(&self, actor: u32) -> bool {
        let Some(scene) = &self.scene else {
            return false;
        };
        scene.dat.block_for_actor(actor).is_some()
            && self.actor_has_current_publication(scene.actor)
            && self.actor_has_current_publication(actor)
            && scene
                .scheduler
                .get()
                .is_some_and(|scheduler| scheduler.lock().unwrap().actors.contains_key(&actor))
    }

    fn tag_status(&self, actor: u32, tag: u8) -> TagStatus {
        self.scene
            .as_ref()
            .and_then(|scene| scene.scheduler.get())
            .map_or(TagStatus::Absent, |scheduler| {
                scheduler.lock().unwrap().tag_status(actor, tag)
            })
    }

    /// The position a `getworkofs` value selects when a scene is attached: x,
    /// y, z and heading. The entity-position base reads the task's own actor,
    /// which on the zone block is the player, and the player-position base
    /// reads the player. The other fields of each base are not modelled
    /// (reference reader 0x100af4c0,
    /// docs/event-vm-work-actor-fields-implement-b978-w36-20261223.json).
    pub(super) fn scene_operand(&self, operand: u32) -> Option<i32> {
        let scene = self.scene.as_ref()?;
        let fields = |base: u32| (base..base + 4).contains(&operand).then(|| operand - base);
        let (index, position) = if let Some(index) = fields(ENTITY_POSITION_BASE) {
            let position = if scene.actor == ZONE_PLAYER_ACTOR {
                self.shared_player_position()
            } else {
                let scripted = self.actor_state.lock().unwrap().movement.position;
                scripted.or_else(|| self.entity_positions.get(&scene.actor).copied())
            };
            (index, position)
        } else {
            (fields(PLAYER_POSITION_BASE)?, self.shared_player_position())
        };
        let position = position?;
        Some([position.x, position.y, position.z, position.heading][index as usize])
    }

    pub(super) fn scene_opcode(&mut self, op: u8) -> Option<StepResult> {
        match op {
            OP_REQSET | OP_REQSET_CHECKED | OP_REQUEST_WAIT => {
                let priority = self.byte_at(REQSET_PRIORITY_OFS);
                let Some(actor) =
                    self.reqset_actor(ActorLookup(self.eventgetcode2(REQSET_ACTOR_OFS)))
                else {
                    if op != OP_REQSET {
                        self.set_request_phase(RequestPhase::New);
                    }
                    self.advance(op);
                    return None;
                };
                let tag = self.byte_at(REQSET_TAG_OFS);
                let phase = if op == OP_REQSET {
                    RequestPhase::New
                } else {
                    self.request_phase()
                };
                if phase != RequestPhase::New && !self.request_target_present(actor) {
                    self.set_request_phase(RequestPhase::New);
                    self.advance(op);
                    return None;
                }
                let wait = if phase == RequestPhase::New {
                    match self.enqueue_request(actor, priority, tag, None) {
                        Ok(_) if op != OP_REQSET => {
                            self.set_request_phase(RequestPhase::AwaitSelection);
                            true
                        }
                        Err(RequestRejection::Full) => true,
                        _ => false,
                    }
                } else if phase == RequestPhase::AwaitSelection {
                    match self.tag_status(actor, tag) {
                        TagStatus::Other => true,
                        _ if op == OP_REQUEST_WAIT => {
                            self.set_request_phase(RequestPhase::AwaitAbsence);
                            true
                        }
                        _ => false,
                    }
                } else if phase == RequestPhase::AwaitAbsence && op == OP_REQUEST_WAIT {
                    self.tag_status(actor, tag) != TagStatus::Absent
                } else {
                    false
                };
                if wait {
                    self.parked_on_request = true;
                    self.scene.as_mut().unwrap().held = true;
                    return Some(StepResult::Waiting);
                }
                if op != OP_REQSET {
                    self.set_request_phase(RequestPhase::New);
                }
                self.advance(op);
            }
            OP_REQRESET if self.byte_at(1) == DEFER_SUB => return self.deferred_request_opcode(op),
            OP_REQRESET if matches!(self.byte_at(1), BORROW_SUB | RETURN_SUB) => {
                return Some(self.borrow_opcode(op));
            }
            OP_REQRESET => {
                if self.cancel_request_opcode() == CancelScope::OwnContext {
                    // The reset zeroed this task's program counter before the
                    // handler's own advance, so execution resumes at that width.
                    self.exec_pointer = CANCEL_ALL_WIDTH;
                } else {
                    self.advance(op);
                }
            }
            OP_REQWAIT => {
                let priority = self.byte_at(REQWAIT_PRIORITY_OFS);
                let actor = self.reqset_actor(ActorLookup(self.eventgetcode2(REQSET_ACTOR_OFS)));
                if actor.is_some_and(|actor| self.request_at_or_below(actor, priority)) {
                    self.parked_on_request = true;
                    self.scene.as_mut().unwrap().held = true;
                    return Some(StepResult::Waiting);
                }
                self.advance(op);
            }
            OP_SPEED => {
                let speed = self.getworkofs(1, 0);
                // Requested tasks share the actor's previous speed setters.
                self.set_movement_speed(speed);
                self.advance(op);
            }
            OP_GET_POSITION => {
                let target = ActorLookup(self.eventgetcode2(1));
                // An actor that is not loaded leaves the work values.
                if let Some(p) = self.loaded_position(target) {
                    // The reference writes x, then the ground coordinate, then the height:
                    // the order the 0x37 operands read them back.
                    self.setworkofs(5, p.x, 0);
                    self.setworkofs(7, p.z, 0);
                    self.setworkofs(9, p.y, 0);
                }
                self.advance(op);
            }
            OP_GET_HEADING => {
                let target = ActorLookup(self.eventgetcode2(1));
                if let Some(p) = self.loaded_position(target) {
                    self.setworkofs(5, p.heading.rem_euclid(EVENT_HEADING_UNITS as i32), 0);
                }
                self.advance(op);
            }
            OP_ACTOR_DISTANCE => {
                let distance = self.actor_distance();
                self.setworkofs(1, distance, 0);
                self.advance(op);
            }
            OP_MOVE | OP_CODE_MOVE2 if self.scene.as_ref().unwrap().actor == ZONE_PLAYER_ACTOR => {
                if self.byte_at(1) == 0 {
                    self.start_player_walk(op == OP_CODE_MOVE2);
                    self.advance(op);
                } else if self.byte_at(1) == 1 {
                    if self.scene.as_ref().unwrap().motion.is_some() {
                        self.scene.as_mut().unwrap().held = true;
                        return Some(StepResult::Waiting);
                    }
                    self.scene.as_mut().unwrap().held = false;
                    self.advance(op);
                } else {
                    return Some(StepResult::Unimplemented(op));
                }
            }
            // 0x1F MOVE / 0x5A CodeMOVE2 on a non-player actor: case 0 stores
            // this task's goal, and case 1 holds while tick_scene walks the
            // actor work position toward it. 0x5A is retail's uncalibrated
            // twin of 0x1F (research/XiEvents/OpCodes/0x005A.md). An actor
            // with no known start position stores no goal, so its poll falls
            // through and nothing is projected.
            OP_MOVE | OP_CODE_MOVE2 => {
                if self.byte_at(1) == 0 {
                    let goal = self.position_operands(MOVE_GOAL_OFS, false);
                    let speed = self.movement_speed();
                    let known = self.seed_actor_work_position().is_some();
                    let spatial = op == OP_CODE_MOVE2;
                    self.actor_state.lock().unwrap().movement.walk_spatial = spatial;
                    let scene = self.scene.as_mut().unwrap();
                    scene.motion = known.then_some(goal);
                    scene.motion_spatial = spatial;
                    scene.motion_settling = false;
                    self.cues.push(EventCue::ActorMove {
                        actor: ActorLookup::EVENT_ENTITY,
                        goal,
                        speed,
                        spatial,
                    });
                    self.advance(op);
                } else if self.byte_at(1) == 1 {
                    if self.scene.as_ref().unwrap().motion.is_some() {
                        self.scene.as_mut().unwrap().held = true;
                        return Some(StepResult::Waiting);
                    }
                    self.scene.as_mut().unwrap().held = false;
                    self.advance(op);
                } else {
                    return Some(StepResult::Unimplemented(op));
                }
            }
            OP_SMOVE => return self.smove_opcode(op),
            // `OP_SET_EVENT_POS` on a non-player actor: set the event entity's
            // position (research/XiEvents/OpCodes/0x0037.md).
            // The actor work position takes the placement too, so a later MOVE
            // walks from it.
            OP_SET_EVENT_POS if self.scene.as_ref().unwrap().actor != ZONE_PLAYER_ACTOR => {
                let position = self.position_operands(SET_EVENT_POS_X_OFS, true);
                self.actor_state.lock().unwrap().movement.position = Some(position);
                self.cues.push(EventCue::ActorPlace {
                    actor: ActorLookup::EVENT_ENTITY,
                    position,
                });
                self.advance(op);
            }
            // `OP_SET_EVENT_POS` on the player: the authored position and
            // facing become the tracked player position at once (retail's
            // CopyAllPosEvent snaps the entity, no round-trip hold).
            // Publishing it as a snap action draws the player there without
            // moving the real position or sending a c2s POS (the reference
            // keeps both put); the walks that follow start from here, and
            // the camera routines the script loads after this opcode build
            // their orbit around this position and facing.
            OP_SET_EVENT_POS => {
                let position = self.position_operands(SET_EVENT_POS_X_OFS, true);
                // The snap moves the shared local-player cell so every sibling
                // VM that walks or reads the local player sees it.
                self.set_shared_player_position(position);
                let scene = self.scene.as_mut().unwrap();
                scene.controls_position = true;
                self.scene_actions.push(SceneAction::PlayerSnap(position));
                self.advance(op);
            }
            // `OP_SET_FACING` on a non-player actor: set the event entity's
            // facing (research/XiEvents/OpCodes/0x0039.md).
            OP_SET_FACING if self.scene.as_ref().unwrap().actor != ZONE_PLAYER_ACTOR => {
                let heading = self.getworkofs(SET_FACING_OFS, 0);
                if let Some(position) = &mut self.actor_state.lock().unwrap().movement.position {
                    position.heading = heading;
                }
                self.cues.push(EventCue::ActorFace {
                    actor: ActorLookup::EVENT_ENTITY,
                    heading,
                });
                self.advance(op);
            }
            // `OP_SET_FACING` on the player: the authored facing becomes the
            // tracked heading; republish the position so the rendered body
            // turns onto it (the body's yaw follows the snapshot heading).
            OP_SET_FACING => {
                let heading = self.getworkofs(SET_FACING_OFS, 0);
                let mut updated = self.shared_player_position().unwrap_or_default();
                updated.heading = heading;
                self.scene.as_mut().unwrap().controls_position = true;
                self.set_shared_player_position(updated);
                self.scene_actions.push(SceneAction::PlayerSnap(updated));
                self.advance(op);
            }
            // `OP_DTURA`: turn the first named actor toward the second
            // (research/XiEvents/OpCodes/0x004A.md).
            OP_DTURA => {
                let actor = ActorLookup(self.eventgetcode2(DTURA_ACTOR_OFS));
                let target = ActorLookup(self.eventgetcode2(DTURA_TARGET_OFS));
                let heading = self.turn_work_heading_toward(actor, target);
                self.cues.push(EventCue::ActorLookAt {
                    actor,
                    target,
                    heading,
                    turn_step: false,
                });
                self.advance(op);
            }
            // `OP_STOP_ACTION`: the key becomes the event entity's idle motion
            // (FFXiMain.dll retail-2026-09 RVA 0xB71E0).
            OP_STOP_ACTION => {
                self.push_idle_motion(ActorLookup::EVENT_ENTITY);
                self.advance(op);
            }
            // `OP_STOP_NAMED_ACTION`: the same on the named actor (RVA 0xB7070).
            OP_STOP_NAMED_ACTION => {
                let actor = ActorLookup(self.eventgetcode2(STOP_NAMED_ACTOR_OFS));
                self.push_idle_motion(actor);
                self.advance(op);
            }
            // `OP_LOOK_AND_TALK`: the motion half turns the event entity
            // toward the named actor (research/XiEvents/OpCodes/0x001E.md); the
            // talk half is a separate message path. `OP_LOOKAT` sub 0 starts a talk
            // and turns no body: the reference event heading of zone 53 event 300's
            // actor stays at its last 0x39 value across the sub 0 at 587.
            OP_LOOK_AND_TALK => {
                let target = ActorLookup(self.eventgetcode2(LOOK_AND_TALK_TARGET_OFS));
                let heading = self.turn_work_heading_toward(ActorLookup::EVENT_ENTITY, target);
                self.cues.push(EventCue::ActorLookAt {
                    actor: ActorLookup::EVENT_ENTITY,
                    target,
                    heading,
                    turn_step: true,
                });
                self.advance(op);
            }
            OP_POSITION_UPDATE => {
                if self.byte_at(1) == 0 {
                    let position = self.position_operands(2, true);
                    self.scene_actions.push(SceneAction::PositionUpdate {
                        position,
                        end_para: self.work_zone(1) as u32,
                    });
                    self.scene.as_mut().unwrap().pending_position = true;
                    self.scene.as_mut().unwrap().controls_position = true;
                    self.scene.as_mut().unwrap().pending_event = true;
                    self.scene.as_mut().unwrap().held = true;
                    self.advance(op);
                    return Some(StepResult::Waiting);
                } else if self.byte_at(1) == 1 {
                    if self.scene.as_ref().unwrap().pending_position
                        || self.scene.as_ref().unwrap().pending_event
                    {
                        self.scene.as_mut().unwrap().held = true;
                        return Some(StepResult::Waiting);
                    }
                    // Case 1 always yields, also on the pass that steps past it
                    // (docs/reference-citation-events-vm2-contracts.json).
                    self.scene.as_mut().unwrap().held = false;
                    self.advance(op);
                    self.update_yielded = true;
                    return Some(StepResult::Waiting);
                } else {
                    return Some(StepResult::Unimplemented(op));
                }
            }
            _ => self.advance(op),
        }
        None
    }

    /// A miss advances, an occupied record yields for a retry next update,
    /// and a stored request advances without yielding.
    fn deferred_request_opcode(&mut self, op: u8) -> Option<StepResult> {
        let actor = self.reqset_actor(ActorLookup(self.eventgetcode2(DEFER_ACTOR_OFS)));
        let peer = self.scene.as_ref().unwrap().actor;
        let result = actor.map(|actor| {
            self.defer_task_request(DeferredTaskRequest {
                actor,
                peer,
                priority: self.byte_at(DEFER_PRIORITY_OFS),
                tag: self.byte_at(DEFER_TAG_OFS),
            })
        });
        if result != Some(DeferredTaskResult::Occupied) {
            // An occupied record retries every update, so only the final answer logs.
            tracing::info!(target: "event_deferred", ?actor, ?result, "deferred task request");
        }
        if let (Some(actor), Some(DeferredTaskResult::Stored)) = (actor, result) {
            self.cues.push(EventCue::ActorFlag {
                target: ActorLookup(actor),
                flag: EventActorFlag::DeferredTask,
                set: true,
            });
        }
        if result == Some(DeferredTaskResult::Occupied) {
            self.update_yielded = true;
            return Some(StepResult::Waiting);
        }
        self.advance(op);
        None
    }

    /// Only the target identity must be current; the invoking actor is not checked.
    /// A miss is silent. Neither case yields, and unsigned case 1 tags 128
    /// through 255 match no stored tag.
    ///
    /// Case 0 resets the target's whole context, program counter included. When
    /// the target is the running actor, that is this task's own counter, which
    /// [`CancelScope::OwnContext`] reports. Case 1 clears only a record, so the
    /// running task's counter is never touched.
    fn cancel_request_opcode(&mut self) -> CancelScope {
        let Some(actor) = self.reqset_actor(ActorLookup(self.eventgetcode2(CANCEL_ACTOR_OFS)))
        else {
            return CancelScope::Other;
        };
        if !self.actor_has_current_publication(actor) {
            return CancelScope::Other;
        }
        let Some(scheduler) = self.scene.as_ref().and_then(|scene| scene.scheduler.get()) else {
            return CancelScope::Other;
        };
        let mut scheduler = scheduler.lock().unwrap();
        if self.byte_at(1) != CANCEL_ALL_SUB {
            scheduler.cancel_tag(actor, self.byte_at(CANCEL_TAG_OFS));
            return CancelScope::Other;
        }
        scheduler.cancel_all(actor);
        if self
            .scene
            .as_ref()
            .is_some_and(|scene| scene.task.actor == actor)
        {
            CancelScope::OwnContext
        } else {
            CancelScope::Other
        }
    }

    pub(super) fn position_operands(&self, start: usize, heading: bool) -> EventPosition {
        EventPosition {
            x: self.getworkofs(start, 0),
            z: self.getworkofs(start + 2, 0),
            y: self.getworkofs(start + 4, 0),
            heading: if heading {
                self.getworkofs(start + 6, 0)
            } else {
                0
            },
        }
    }

    pub(super) fn handles_scene_opcode(&self, op: u8) -> bool {
        self.scene.is_some()
            && matches!(
                op,
                OP_REQSET
                    | OP_REQSET_CHECKED
                    | OP_REQUEST_WAIT
                    | OP_REQWAIT
                    | OP_SPEED
                    | OP_GET_HEADING
                    | OP_GET_POSITION
                    | OP_ACTOR_DISTANCE
                    | OP_MOVE
                    | OP_CODE_MOVE2
                    | OP_SMOVE
                    | OP_SET_EVENT_POS
                    | OP_SET_FACING
                    | OP_DTURA
                    | OP_STOP_ACTION
                    | OP_STOP_NAMED_ACTION
                    | OP_LOOKAT
                    | OP_LOOK_AND_TALK
                    | OP_POSITION_UPDATE
            )
            || (self.scene.is_some()
                && op == OP_REQRESET
                && matches!(
                    self.byte_at(1),
                    DEFER_SUB | CANCEL_ALL_SUB | CANCEL_TAG_SUB | BORROW_SUB | RETURN_SUB
                ))
    }
}

#[cfg(test)]
mod actor_state_tests {
    use super::super::{OP_END, OP_GET_STORE, OP_JUMP, OP_RETURN, OP_YIELD_FOREVER};
    use super::*;

    const ACTOR: u32 = 0x0100_0001;

    fn block(actor: u32, data: Vec<u8>, entries: Vec<u16>) -> EventBlock {
        EventBlock {
            actor,
            event_ids: vec![7; entries.len()],
            event_offsets: entries,
            references: vec![7, 9],
            event_data: data,
        }
    }

    fn controller(owners: Vec<EventBlock>, actor: u32) -> EventVm {
        let master = block(actor, vec![OP_YIELD_FOREVER], vec![0]);
        let mut vm = EventVm::start(&master, 7, 5, vec![]).unwrap();
        vm.attach_scene(
            Arc::new(EventDat { blocks: owners }),
            actor,
            EventPosition::default(),
        );
        vm
    }

    #[test]
    fn maximum_event_id_preserves_full_ordinal_and_independent_request_tag() {
        for selected_id in [u16::MAX, ffxi_dat::event_dat::EVENT_ID_WILDCARD] {
            let mut ids = vec![7; 259];
            ids[258] = selected_id;
            let mut offsets = vec![0; 259];
            offsets[258] = 1;
            let owner = EventBlock {
                actor: ACTOR,
                event_ids: ids,
                event_offsets: offsets,
                references: vec![],
                event_data: vec![OP_YIELD_FOREVER, 0x42, OP_YIELD_FOREVER],
            };
            let dat = Arc::new(EventDat {
                blocks: vec![owner.clone()],
            });
            let planned = EventVm::owner_blocks(&dat, u16::MAX);
            assert_eq!(
                planned
                    .iter()
                    .map(|(_, ordinal)| *ordinal)
                    .collect::<Vec<_>>(),
                [258]
            );
            let mut vm =
                EventVm::start(&owner, u16::MAX, 5, vec![]).expect("maximum ID is requestable");
            assert_eq!(vm.initial_tag, 2);
            assert_eq!(vm.exec_pointer(), 1);
            vm.attach_scene(dat, ACTOR, EventPosition::default());
            assert_eq!(vm.step(), StepResult::Waiting);
            assert!(!vm.cancel_armed(), "full ordinal selected the disarm entry");
            assert_eq!(
                vm.active_requests(ACTOR)
                    .iter()
                    .map(|(_, tag)| *tag)
                    .collect::<Vec<_>>(),
                [2]
            );
            assert!(vm.push_request(ACTOR, 8, 1));
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(
                vm.with_child_vm(ACTOR, 0, |request| request.exec_pointer()),
                0
            );
        }
    }

    #[test]
    fn shared_cancel_policy_follows_root_then_child_dispatch_order() {
        for (root_marker, child_marker) in [(0x42, 0x2E), (0x2E, 0x42)] {
            let mut program = vec![root_marker, OP_REQSET, 8];
            program.extend((ACTOR + 1).to_le_bytes());
            program.extend([0, OP_YIELD_FOREVER]);
            let root = block(ACTOR, program, vec![0]);
            let child = block(ACTOR + 1, vec![child_marker, OP_END], vec![0]);
            let mut vm = EventVm::start(&root, 7, 5, vec![]).unwrap();
            vm.attach_scene(
                Arc::new(EventDat {
                    blocks: vec![root, child],
                }),
                ACTOR,
                EventPosition::default(),
            );
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.cancel_armed(), child_marker == 0x2E);
            assert!(vm.active_requests(ACTOR + 1).is_empty());
        }
    }

    #[test]
    fn shared_cancel_policy_survives_request_retirement_and_new_admission() {
        for (first, second) in [(0x42, 0x2E), (0x2E, 0x42)] {
            let a = block(ACTOR, vec![first, OP_END, second, OP_END], vec![0, 2]);
            let b = block(
                ACTOR + 1,
                vec![OP_YIELD_FOREVER, second, OP_END],
                vec![0, 1],
            );
            let mut vm = controller(vec![a.clone(), b.clone()], ZONE_PLAYER_ACTOR);
            vm.spawn_owner(&a, 0);
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.cancel_armed(), first == 0x2E);
            assert!(vm.active_requests(ACTOR).is_empty());
            vm.spawn_owner(&b, 0);
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(
                vm.cancel_armed(),
                first == 0x2E,
                "admission must not reset policy"
            );
            assert_eq!(
                vm.with_child_vm(ACTOR + 1, 0, |peer| peer.cancel_armed()),
                first == 0x2E
            );
            assert!(vm.push_request(ACTOR + 1, 8, 1));
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.cancel_armed(), second == 0x2E);
            assert!(vm.push_request(ACTOR, 8, 0));
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.cancel_armed(), first == 0x2E);
            assert!(vm.take_cues().is_empty());
            let next = controller(vec![a, b], ZONE_PLAYER_ACTOR);
            assert!(
                next.cancel_armed(),
                "separate event retains native initial policy"
            );
        }
    }

    #[test]
    fn priority_preemption_reuses_actor_returns_and_integer_work() {
        let mut data = vec![OP_END; 26];
        data[..5].copy_from_slice(&[OP_GET_STORE, 0, 0, 0, 0x80]);
        data[5..8].copy_from_slice(&[OP_JUMP, 16, 0]);
        data[16] = OP_YIELD_FOREVER;
        data[20..26].copy_from_slice(&[OP_GET_STORE, 0, 0, 1, 0x80, OP_RETURN]);
        let owner = block(ACTOR, data, vec![0, 20]);
        let mut vm = controller(vec![owner.clone()], ZONE_PLAYER_ACTOR);
        vm.spawn_owner(&owner, 0);
        assert_eq!(vm.step(), StepResult::Waiting);
        let context = vm.with_child_vm(ACTOR, 0, |vm| vm.actor_state.clone());
        assert_eq!(context.lock().unwrap().jump_index, 2);
        assert_eq!(context.lock().unwrap().work_local[0], 7);
        assert!(vm.push_request(ACTOR, 8, 1));
        assert!(Arc::ptr_eq(
            &context,
            &vm.with_child_vm(ACTOR, 1, |vm| vm.actor_state.clone())
        ));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(context.lock().unwrap().jump_index, 1);
        assert_eq!(context.lock().unwrap().work_local[0], 9);
        assert_eq!(vm.with_child_vm(ACTOR, 0, |vm| vm.exec_pointer), 16);
        assert_eq!(vm.active_requests(ACTOR).len(), 1);
    }

    #[test]
    fn drained_requests_retain_context_until_event_scope_disposal() {
        let owner = block(ACTOR, vec![OP_GET_STORE, 0, 0, 0, 0x80, OP_END], vec![0, 0]);
        let mut vm = controller(vec![owner.clone()], ZONE_PLAYER_ACTOR);
        vm.spawn_owner(&owner, 0);
        let state = vm.with_child_vm(ACTOR, 0, |vm| Arc::downgrade(&vm.actor_state));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert!(vm.active_requests(ACTOR).is_empty());
        assert_eq!(state.upgrade().unwrap().lock().unwrap().work_local[0], 7);
        assert!(vm.push_request(ACTOR, 8, 1));
        let retained = state.upgrade().unwrap();
        assert!(Arc::ptr_eq(
            &retained,
            &vm.with_child_vm(ACTOR, 0, |vm| vm.actor_state.clone())
        ));
        retained.lock().unwrap().work_local[0] = 99;
        drop(retained);
        vm.force_cancel();
        assert_eq!(vm.step(), StepResult::Cancelled);
        drop(vm);
        assert!(state.upgrade().is_none());
        let mut next = controller(vec![owner.clone()], ZONE_PLAYER_ACTOR);
        next.spawn_owner(&owner, 0);
        assert_eq!(
            next.with_child_vm(ACTOR, 0, |vm| vm.actor_state.lock().unwrap().work_local[0]),
            7
        );
        assert_eq!(
            next.with_child_vm(ACTOR, 0, |vm| vm.actor_state.lock().unwrap().jump_index),
            0
        );
    }

    #[test]
    fn distinct_actor_contexts_keep_local_state_but_share_zone_work() {
        let first = block(ACTOR, vec![OP_YIELD_FOREVER], vec![0]);
        let second = block(ACTOR + 1, vec![OP_YIELD_FOREVER], vec![0]);
        let mut vm = controller(vec![first.clone(), second.clone()], ZONE_PLAYER_ACTOR);
        vm.spawn_owner(&first, 0);
        vm.spawn_owner(&second, 0);
        let a = vm.with_child_vm(ACTOR, 0, |vm| vm.actor_state.clone());
        let b = vm.with_child_vm(ACTOR + 1, 0, |vm| vm.actor_state.clone());
        assert!(!Arc::ptr_eq(&a, &b));
        a.lock().unwrap().work_local[0] = 123;
        a.lock().unwrap().jump_index = 1;
        assert_eq!(b.lock().unwrap().work_local[0], 0);
        assert_eq!(b.lock().unwrap().jump_index, 0);
        vm.work_zone.lock().unwrap()[1] = 456;
        assert_eq!(vm.with_child_vm(ACTOR, 0, |vm| vm.work_zone(1)), 456);
        assert_eq!(vm.with_child_vm(ACTOR + 1, 0, |vm| vm.work_zone(1)), 456);
    }

    #[test]
    fn nested_requests_bind_to_the_root_actor_context() {
        let root = block(ACTOR, vec![OP_YIELD_FOREVER], vec![0, 0]);
        let child = block(ACTOR + 1, vec![OP_YIELD_FOREVER], vec![0]);
        let mut vm = controller(vec![root, child.clone()], ACTOR);
        vm.spawn_owner(&child, 0);
        assert!(vm.with_child_vm(ACTOR + 1, 0, |vm| vm.push_request(ACTOR, 8, 1)));
        let state = Arc::clone(&vm.actor_state);
        vm.with_child_vm(ACTOR, 0, |nested| {
            assert!(Arc::ptr_eq(&state, &nested.actor_state));
            nested.actor_state.lock().unwrap().work_local[0] = 123;
        });
        assert_eq!(vm.actor_state.lock().unwrap().work_local[0], 123);
    }

    #[test]
    fn preempting_return_releases_capacity_for_a_full_stack_retry() {
        let mut data = vec![OP_END; 9];
        data[..3].copy_from_slice(&[OP_JUMP, 6, 0]);
        data[6] = OP_YIELD_FOREVER;
        data[8] = OP_RETURN;
        let owner = block(ACTOR, data, vec![0, 8]);
        let mut vm = controller(vec![owner.clone()], ZONE_PLAYER_ACTOR);
        vm.spawn_owner(&owner, 0);
        let state = vm.with_child_vm(ACTOR, 0, |vm| vm.actor_state.clone());
        state.lock().unwrap().jump_index = super::super::JUMP_STACK_LEN;
        state.lock().unwrap().jump_table[super::super::JUMP_STACK_LEN - 1] = 3;
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(
            vm.with_child_vm(ACTOR, 0, |vm| vm.park()),
            super::super::Park::CallStackFull
        );
        assert!(vm.push_request(ACTOR, 8, 1));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(state.lock().unwrap().jump_index, 7);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.with_child_vm(ACTOR, 0, |vm| vm.exec_pointer), 6);
        assert_eq!(state.lock().unwrap().jump_index, 8);
    }

    #[test]
    fn progress_stamp_tracks_actor_return_state_without_holding_recursive_locks() {
        let child = block(ACTOR, vec![OP_YIELD_FOREVER], vec![0]);
        let mut vm = controller(vec![child], ACTOR);
        let before = vm.progress_stamp();
        vm.actor_state.lock().unwrap().jump_index = 1;
        assert_ne!(before, vm.progress_stamp());
        assert_eq!(vm.step(), StepResult::Waiting);
    }
}

#[cfg(test)]
mod request_admission_tests {
    use super::super::{OP_END, OP_REQSET, OP_YIELD_FOREVER};
    use super::*;

    const ACTOR: u32 = 0x0100_0001;

    fn actor_block(data: Vec<u8>) -> EventBlock {
        EventBlock {
            actor: ACTOR,
            event_ids: vec![7; 17],
            event_offsets: vec![0; 17],
            references: Vec::new(),
            event_data: data,
        }
    }

    fn controller(master: Vec<u8>, actor: EventBlock) -> EventVm {
        let block = EventBlock {
            actor: ZONE_PLAYER_ACTOR,
            event_ids: vec![7],
            event_offsets: vec![0],
            references: Vec::new(),
            event_data: master,
        };
        let mut vm = EventVm::start(&block, 7, 5, vec![]).unwrap();
        vm.attach_scene(
            Arc::new(EventDat {
                blocks: vec![actor],
            }),
            ZONE_PLAYER_ACTOR,
            Default::default(),
        );
        vm
    }

    #[test]
    fn unused_slots_never_suppress_zero_and_active_zero_is_a_duplicate() {
        for occupied in 0..REQUEST_STACK_LIMIT {
            let mut vm = controller(vec![OP_YIELD_FOREVER], actor_block(vec![OP_YIELD_FOREVER]));
            for tag in 1..=occupied {
                assert!(vm.push_request(ACTOR, 8, tag as u8));
            }
            assert!(!vm.request_queued(ACTOR, 0));
            assert!(vm.push_request(ACTOR, 8, 0));
            assert!(vm.request_queued(ACTOR, 0));
            assert!(!vm.push_request(ACTOR, 8, 0));
            assert_eq!(vm.active_requests(ACTOR).len(), occupied + 1);
        }
    }

    #[test]
    fn owner_zero_can_be_reinserted_after_retirement() {
        let owner = actor_block(vec![OP_END]);
        let mut vm = controller(vec![OP_YIELD_FOREVER], owner.clone());
        vm.spawn_owner(&owner, 0);
        assert!(vm.request_queued(ACTOR, 0));
        assert!(!vm.push_request(ACTOR, 8, 0));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert!(!vm.request_queued(ACTOR, 0));
        assert!(vm.push_request(ACTOR, 8, 0));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert!(!vm.request_queued(ACTOR, 0));
        assert!(vm.active_requests(ACTOR).is_empty());
        vm.force_cancel();
        assert_eq!(vm.step(), StepResult::Cancelled);
    }

    #[test]
    fn shared_membership_is_visible_to_siblings_and_expires_with_the_record() {
        let owner = actor_block(vec![OP_YIELD_FOREVER]);
        let mut other = owner.clone();
        other.actor = ACTOR + 1;
        let mut vm = controller(vec![OP_YIELD_FOREVER], owner.clone());
        vm.scene.as_mut().unwrap().dat = Arc::new(EventDat {
            blocks: vec![owner.clone(), other.clone()],
        });
        vm.spawn_owner(&owner, 0);
        vm.spawn_owner(&other, 0);
        assert!(vm.with_child_vm(ACTOR + 1, 0, |vm| vm.push_request(ACTOR, 8, 1)));
        assert!(vm.request_queued(ACTOR, 1));
        assert!(vm.request_at_or_below(ACTOR, 8));
        assert!(!vm.with_child_vm(ACTOR, 0, |vm| vm.push_request(ACTOR, 8, 1)));
        let snapshot = vm.active_requests(ACTOR);
        let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
        let keys = scheduler.lock().unwrap().child_keys();
        let key = keys
            .into_iter()
            .find(|key| {
                scheduler
                    .lock()
                    .unwrap()
                    .record(*key)
                    .is_some_and(|record| key.actor == ACTOR && record.tag == 1)
            })
            .unwrap();
        scheduler.lock().unwrap().retire(key);
        assert!(!vm.request_queued(ACTOR, 1));
        assert!(!vm.request_at_or_below(ACTOR, 8));
        assert!(snapshot.iter().any(|(_, tag)| *tag == 1));
    }

    #[test]
    fn capacity_counts_requests_issued_by_sibling_tasks() {
        let owner = actor_block(vec![OP_YIELD_FOREVER]);
        let mut other = owner.clone();
        other.actor = ACTOR + 1;
        let mut program = vec![OP_REQSET, 8];
        program.extend_from_slice(&ACTOR.to_le_bytes());
        program.extend_from_slice(&[16, OP_END]);
        let mut vm = controller(program, owner.clone());
        vm.scene.as_mut().unwrap().dat = Arc::new(EventDat {
            blocks: vec![owner.clone(), other.clone()],
        });
        vm.spawn_owner(&owner, 0);
        vm.spawn_owner(&other, 0);
        for tag in 1..REQUEST_STACK_LIMIT as u8 {
            assert!(vm.with_child_vm(ACTOR + 1, 0, |vm| vm.push_request(ACTOR, 8, tag)));
        }
        assert!(vm.request_stack_full(ACTOR));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), 0);
        assert_eq!(vm.active_requests(ACTOR).len(), REQUEST_STACK_LIMIT);
        assert!(!vm.request_queued(ACTOR, 16));
    }

    #[test]
    fn despawn_preserves_queued_work_but_rejects_new_or_stale_index_requests() {
        let owner = actor_block(vec![OP_YIELD_FOREVER]);
        let mut vm = controller(vec![OP_YIELD_FOREVER], owner);
        vm.spawn_owner(&actor_block(vec![OP_YIELD_FOREVER]), 0);
        vm.set_actor_presence(ZONE_PLAYER_ACTOR, Some(0));
        vm.set_actor_presence(ACTOR, Some(1));
        assert!(vm.push_request(ACTOR, 8, 1));

        vm.set_actor_presence(ACTOR, None);
        assert!(!vm.push_request(ACTOR, 8, 2));
        assert_eq!(
            vm.active_requests(ACTOR),
            vec![(OWNER_REQUEST_PRIORITY, 0), (8, 1)]
        );

        vm.set_actor_presence(ACTOR, Some(2));
        assert!(
            !vm.push_request(ACTOR, 8, 2),
            "literal low bits bind the index"
        );
        assert_eq!(
            vm.active_requests(ACTOR),
            vec![(OWNER_REQUEST_PRIORITY, 0), (8, 1)]
        );

        vm.set_actor_presence(ACTOR, Some(1));
        assert!(vm.push_request(ACTOR, 8, 2));
        assert_eq!(
            vm.active_requests(ACTOR),
            vec![(OWNER_REQUEST_PRIORITY, 0), (8, 2), (8, 1)]
        );
        vm.force_cancel();
        assert_eq!(vm.step(), StepResult::Cancelled);
    }

    #[test]
    fn missing_source_cannot_issue_to_a_current_destination() {
        let owner = actor_block(vec![OP_YIELD_FOREVER]);
        let mut vm = controller(vec![OP_YIELD_FOREVER], owner);
        vm.spawn_owner(&actor_block(vec![OP_YIELD_FOREVER]), 0);
        vm.set_actor_presence(ACTOR, Some(1));
        vm.set_actor_presence(ZONE_PLAYER_ACTOR, None);
        assert!(!vm.push_request(ACTOR, 8, 1));
        assert!(!vm.request_queued(ACTOR, 1));
        vm.force_cancel();
        assert_eq!(vm.step(), StepResult::Cancelled);
    }

    #[test]
    fn a_running_zero_tag_cannot_reenter_the_actor_queue() {
        let mut program = vec![OP_REQSET, 8];
        program.extend_from_slice(&ACTOR.to_le_bytes());
        program.extend_from_slice(&[0, OP_END]);
        let mut vm = controller(program.clone(), actor_block(program));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.step(), StepResult::Idle);
        assert!(vm.active_requests(ACTOR).is_empty());
    }

    #[test]
    fn full_queue_accepts_an_existing_zero_duplicate_without_stalling() {
        let mut master = Vec::new();
        for tag in (0..REQUEST_STACK_LIMIT as u8).chain(std::iter::once(0)) {
            master.extend_from_slice(&[OP_REQSET, 8]);
            master.extend_from_slice(&ACTOR.to_le_bytes());
            master.push(tag);
        }
        let end = master.len();
        master.push(OP_END);
        let mut vm = controller(master, actor_block(vec![OP_YIELD_FOREVER]));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), end);
        assert_eq!(vm.active_requests(ACTOR).len(), REQUEST_STACK_LIMIT);
        assert_eq!(vm.with_child_vm(ACTOR, 0, |vm| vm.exec_pointer()), 0);
    }
}

#[cfg(test)]
mod canonical_tests;

#[cfg(test)]
mod selector_tests;

#[cfg(test)]
mod movement_state_tests;

#[cfg(test)]
mod wait_clock_tests;

#[cfg(test)]
mod actor_exit_tests;

#[cfg(test)]
mod initial_participant_tests;

#[cfg(test)]
mod staged_bootstrap_tests;

#[cfg(test)]
mod instruction_gate_tests;

#[cfg(test)]
mod completion_tests;

#[cfg(test)]
mod server_cancel_tests;

#[cfg(test)]
mod cancel_input_tests;

#[cfg(test)]
mod forecast_tests;

#[cfg(test)]
mod initial_speed_tests;

#[cfg(test)]
mod deferred_opcode_tests;

#[cfg(test)]
mod request_slot_tests;

#[cfg(test)]
mod map_load_tests;

#[cfg(test)]
mod smove_budget_tests;

#[cfg(test)]
mod nested_request_tests;

#[cfg(test)]
mod event_ground_tests;
