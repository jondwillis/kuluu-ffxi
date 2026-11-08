use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ffxi_dat::event_dat::{EventBlock, EventDat, ZONE_PLAYER_ACTOR};

use crate::cue::EventCue;

use super::{ActorLookup, EventVm, PendingTag, SharedActorState, StepResult, WAIT_UNITS_PER_SEC};

// research/XiEvents/OpCodes/0x001F.md CodeMOVE; 0x005A.md CodeMOVE2;
// 0x0032.md MainSpeed; 0x0047.md FUNC_XiEvent_OpCode_0x0047.
pub const EVENT_COORD_UNITS: f32 = 1000.0;
pub const EVENT_HEADING_UNITS: f32 = 4096.0;
pub const EVENT_SPEED_SCALE: f32 = 0.1;
/// Retail's ReqStack holds 16 requests per actor (research/XiEvents/Event VM
/// Structures.md xievent_t::ReqStack); a push onto a full stack is the "no free
/// slot" case that makes REQSET yield.
const REQUEST_STACK_LIMIT: usize = 16;
const OP_SPEED: u8 = 0x32;
const OP_GET_POSITION: u8 = 0x3B;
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
/// Case operand (research/XiEvents/OpCodes/0x0079.md).
const LOOKAT_CASE_OFS: usize = 1;
const LOOKAT_ACTOR_OFS: usize = 2;
const LOOKAT_TARGET_OFS: usize = 6;
/// Target operand (research/XiEvents/OpCodes/0x001E.md).
const LOOK_AND_TALK_TARGET_OFS: usize = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventPosition {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SceneAction {
    PlayerPosition(EventPosition),
    PositionUpdate {
        position: EventPosition,
        end_para: u32,
    },
}

/// The priority retail's XiEventInit gives the initial run of an entity's own
/// block (research/XiEvents/Event VM Functions.md); the owner-block children
/// spawned at event start use it.
const OWNER_REQUEST_PRIORITY: u8 = 16;

/// One queued request on an actor's ReqStack: the child VM that runs it and
/// the priority its requester gave it. Lower is more important; a fresh lower
/// number preempts, and the preempted child resumes where it stopped because
/// it keeps its own exec pointer (research/XiEvents/Event VM Functions.md
/// XiEvent::ReqSet; Event VM Structures.md RunPos).
#[derive(Debug, Clone, Copy)]
pub(super) struct RequestIdentity {
    priority: u8,
    tag: u8,
}

struct ActorRequest {
    identity: Arc<RequestIdentity>,
    vm: Box<EventVm>,
}

/// An actor's ReqStack. Retail keeps 16 slots per actor and runs the
/// lowest-numbered pending request each tick (research/XiEvents/Event VM
/// Structures.md RunPos).
struct ActorStack {
    actor: u32,
    requests: Vec<ActorRequest>,
}

/// Keep actor state after its last task drains, until the event scope is dropped.
type ActorContexts = Arc<Mutex<HashMap<u32, SharedActorState>>>;

pub(super) struct Scene {
    dat: Arc<EventDat>,
    pub(super) actor: u32,
    player: EventPosition,
    /// The MainSpeed work-slot operand as authored; yalms/sec is
    /// `speed as f32 * EVENT_SPEED_SCALE`.
    speed: i32,
    motion: Option<EventPosition>,
    pending_position: bool,
    pending_event: bool,
    controls_position: bool,
    held: bool,
    stacks: Vec<ActorStack>,
    actor_contexts: ActorContexts,
    /// The (actor, request index) of the child holding the open dialog frame:
    /// retail's CliEventMessOpenFlag is one global flag shared by every
    /// entity's VM (research/XiEvents/OpCodes/0x001D.md, 0x0023.md), so a
    /// child's PRINT_MSG parks the whole event and the player's response must
    /// reach that child.
    dialog_child: Option<(u32, usize)>,
}

impl Scene {
    /// The scene-latched walk's remaining units (1/60 s, the [`EventVm::tick`]
    /// clock), 0 when no walk is latched or its speed is 0: a zero-speed walk
    /// never arrives, and the host's liveness check reads a constant as a
    /// stall. The lerp in [`EventVm::tick_scene`] travels
    /// `speed * EVENT_SPEED_SCALE * EVENT_COORD_UNITS` event units per second.
    fn motion_units_remaining(&self) -> f32 {
        if !self.held {
            return 0.0;
        }
        let Some(goal) = self.motion else { return 0.0 };
        let dx = (goal.x - self.player.x) as f32;
        let dz = (goal.z - self.player.z) as f32;
        let distance = dx.hypot(dz);
        let travel_per_sec = self.speed as f32 * EVENT_SPEED_SCALE * EVENT_COORD_UNITS;
        if travel_per_sec <= 0.0 {
            return 0.0;
        }
        distance / travel_per_sec * WAIT_UNITS_PER_SEC
    }
}

impl EventVm {
    pub fn progress_stamp(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut state = std::collections::hash_map::DefaultHasher::new();
        self.exec_pointer.hash(&mut state);
        self.move_units_remaining().to_bits().hash(&mut state);
        {
            let actor = self.actor_state.lock().unwrap();
            actor.work_local.hash(&mut state);
            actor.jump_table.hash(&mut state);
            actor.jump_index.hash(&mut state);
        }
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
            (scene.player.x, scene.player.y, scene.player.z).hash(&mut state);
            for stack in &scene.stacks {
                stack.actor.hash(&mut state);
                for request in &stack.requests {
                    request.vm.progress_stamp().hash(&mut state);
                }
            }
        }
        state.finish()
    }

    pub fn attach_scene(&mut self, dat: Arc<EventDat>, actor: u32, player: EventPosition) {
        self.attach_scene_with_contexts(dat, actor, player, Arc::new(Mutex::new(HashMap::new())));
    }

    fn attach_scene_with_contexts(
        &mut self,
        dat: Arc<EventDat>,
        actor: u32,
        player: EventPosition,
        contexts: ActorContexts,
    ) {
        let actor_state = contexts
            .lock()
            .unwrap()
            .entry(actor)
            .or_insert_with(|| Arc::clone(&self.actor_state))
            .clone();
        self.actor_state = actor_state;
        if self.shared_player.is_none() {
            self.shared_player = Some(Arc::new(std::sync::Mutex::new(player)));
        }
        self.scene = Some(Scene {
            dat,
            actor,
            player,
            speed: 0,
            motion: None,
            pending_position: false,
            pending_event: false,
            controls_position: false,
            held: false,
            stacks: Vec::new(),
            actor_contexts: contexts,
            dialog_child: None,
        });
    }

    /// The local player's shared position, or None when this event carries no
    /// zone-block scene to own it.
    pub(super) fn shared_player_position(&self) -> Option<EventPosition> {
        self.shared_player.as_ref().map(|p| *p.lock().unwrap())
    }

    /// Update the shared local-player cell: the zone block's 0x37/0x39 snaps
    /// write here so every sibling VM that walks or reads the local player
    /// sees the new position.
    pub(super) fn set_shared_player_position(&mut self, position: EventPosition) {
        if let Some(p) = &self.shared_player {
            *p.lock().unwrap() = position;
        }
    }

    pub fn controls_player_position(&self) -> bool {
        self.scene.as_ref().is_some_and(|s| s.controls_position)
    }

    pub fn controlled_position(&self) -> Option<EventPosition> {
        self.scene
            .as_ref()
            .filter(|_| self.controls_player_position())
            .map(|scene| self.shared_player_position().unwrap_or(scene.player))
    }

    // research/XiEvents/OpCodes/0x0082.md reads the event actor in native RID coordinates.
    pub(super) fn event_entity_rid_position(&self) -> Option<[f32; 3]> {
        let scene = self.scene.as_ref()?;
        let p = if scene.actor == ZONE_PLAYER_ACTOR {
            self.shared_player_position().unwrap_or(scene.player)
        } else {
            *self.entity_positions.get(&scene.actor)?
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
            scene.player = position;
            if scene.pending_position {
                self.scene_actions
                    .push(SceneAction::PlayerPosition(position));
            }
            scene.pending_position = false;
            // A child parked on its own 0x47 round-trip releases against the
            // same server ack (research/XiEvents/OpCodes/0x0047.md).
            for stack in &mut scene.stacks {
                for request in &mut stack.requests {
                    request.vm.acknowledge_position(position);
                }
            }
        }
    }

    pub fn reject_position(&mut self) {
        if let Some(scene) = &self.scene {
            self.acknowledge_position(scene.player);
        }
    }

    pub fn acknowledge_event(&mut self) {
        if let Some(scene) = &mut self.scene {
            scene.pending_event = false;
            for stack in &mut scene.stacks {
                for request in &mut stack.requests {
                    request.vm.acknowledge_event();
                }
            }
        }
    }

    /// True while the host must keep driving this VM: parked on a scene hold,
    /// or any actor request stack still holds work. A fresh un-stepped child
    /// reports no wait of its own, so "any request" (not "any waiting request")
    /// is what keeps the first frame from deadlocking.
    pub(super) fn scene_waiting(&self) -> bool {
        self.scene
            .as_ref()
            .is_some_and(|s| s.held || !s.stacks.is_empty())
    }

    /// Ignore queued requests behind the active priority, but preserve unrelated
    /// hold classifications when any active request needs another kind of release.
    pub(super) fn scene_requests_call_stack_full(&self, own_full_stack: bool) -> bool {
        if !(own_full_stack
            || self.finished
            || self.req_wait.is_some()
            || self.current_opcode() == OP_REQWAIT)
        {
            return false;
        }
        let Some(scene) = &self.scene else {
            return false;
        };
        if scene.stacks.is_empty() || (scene.held && scene.motion.is_some()) {
            return false;
        }
        scene.stacks.iter().all(|stack| {
            stack
                .requests
                .iter()
                .min_by_key(|request| request.identity.priority)
                .is_some_and(|request| request.vm.park() == super::Park::CallStackFull)
        })
    }

    pub(super) fn resume_scene(&mut self) {
        if let Some(scene) = &mut self.scene {
            scene.held = false;
        }
    }

    /// Run one frame of every actor request stack: each stack steps its
    /// lowest-priority-number request once, cues and scene actions bubble up
    /// with the child's actor as the event entity for cue resolution. The
    /// Work_Zone writes are visible to every VM in the event without copying.
    /// Integer work and return stacks belong to the actor context.
    /// A child that parks on a dialog frame
    /// surfaces it to the host via [`Scene::dialog_child`] instead of being
    /// dropped, because retail's single global CliEventMessOpenFlag
    /// (research/XiEvents/OpCodes/0x001D.md) keeps the whole event parked
    /// until the player answers that child; a second parker while a frame is
    /// open is dropped rather than stalling the stack behind it, since
    /// authored events sequence around the flag with REQWAIT/MESWAIT. Requests
    /// that stop on an unrunnable opcode are still dropped, and the drop is
    /// real: a zombie left on the stack would keep REQWAIT/REQEW parked on it
    /// forever. The active (actor, request index) pairs are collected under
    /// one immutable borrow, since each step below needs &mut self.
    pub(super) fn step_stacks(&mut self) -> Option<StepResult> {
        let Some(scene) = &self.scene else {
            return None;
        };
        let active = scene
            .stacks
            .iter()
            .filter_map(|stack| {
                stack
                    .requests
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, r)| r.identity.priority)
                    .map(|(i, _)| (stack.actor, i))
            })
            .collect::<Vec<_>>();
        let mut surfaced: Option<StepResult> = None;
        for (actor, index) in active {
            let result = self.child_step(actor, index);
            match result {
                StepResult::Done => self.remove_request(actor, index),
                StepResult::AwaitMessage(_) | StepResult::AwaitChoice(_) => {
                    if self.pending_message.is_some()
                        || self.pending_choice.is_some()
                        || surfaced.is_some()
                    {
                        tracing::warn!(
                            target: "ffxi_event::vm",
                            actor,
                            ?result,
                            "dropping a child request that parked on a dialog \
                             while another frame is open"
                        );
                        self.remove_request(actor, index);
                    } else {
                        self.scene.as_mut().unwrap().dialog_child = Some((actor, index));
                        surfaced = Some(result);
                    }
                }
                StepResult::AwaitServerAck(tag) => {
                    if surfaced.is_none() {
                        surfaced = Some(StepResult::AwaitServerAck(tag));
                    }
                }
                StepResult::AwaitMessageAck => {
                    tracing::debug!(
                        target: "ffxi_event::vm",
                        actor,
                        ?result,
                        "a child request parked on a server round-trip this \
                         scene does not author"
                    );
                }
                StepResult::Unimplemented(op) | StepResult::Spun(op) => {
                    tracing::debug!(
                        target: "ffxi_event::vm",
                        actor,
                        op = format!("0x{op:02X}"),
                        "dropping a child request that stopped on an opcode \
                         this VM does not run"
                    );
                    self.remove_request(actor, index);
                }
                StepResult::Waiting | StepResult::Cancelled => {}
            }
        }
        surfaced
    }

    /// Tick every actor request stack with the host clock.
    pub(super) fn tick_stacks(&mut self, dt: f32) {
        let Some(scene) = &mut self.scene else { return };
        for stack in &mut scene.stacks {
            for request in &mut stack.requests {
                request.vm.tick(dt);
            }
        }
    }

    /// Run the host clock into the player's MOVE lerp while a scene hold is
    /// parked on it; each step publishes the new position as a scene action.
    pub(super) fn tick_scene(&mut self, dt: f32) {
        let Some(scene) = &mut self.scene else { return };
        if !scene.held {
            return;
        }
        let Some(goal) = scene.motion else { return };
        let dx = (goal.x - scene.player.x) as f32;
        let dz = (goal.z - scene.player.z) as f32;
        let distance = dx.hypot(dz);
        let travel = scene.speed as f32 * EVENT_SPEED_SCALE * dt * EVENT_COORD_UNITS;
        scene.player.heading =
            ((-dz).atan2(dx) / std::f32::consts::TAU * EVENT_HEADING_UNITS) as i32;
        if distance <= travel {
            scene.player.x = goal.x;
            scene.player.z = goal.z;
            scene.motion = None;
        } else if distance > 0.0 {
            scene.player.x += (dx / distance * travel) as i32;
            scene.player.z += (dz / distance * travel) as i32;
        }
        scene.player.y = goal.y;
        self.scene_actions
            .push(SceneAction::PlayerPosition(scene.player));
        let position = scene.player;
        self.set_shared_player_position(position);
    }

    /// The remaining units (1/60 s, the [`EventVm::tick`] clock) of the moves
    /// this VM's scene tree is parked on: the scene-latched player walk plus
    /// every descendant child's own moves. 0 when nothing is running.
    pub(super) fn scene_move_units(&self) -> f32 {
        let Some(scene) = &self.scene else { return 0.0 };
        let mut max = scene.motion_units_remaining();
        for stack in &scene.stacks {
            for request in &stack.requests {
                max = max.max(request.vm.move_units_remaining());
            }
        }
        max
    }

    /// Step one child once and bubble its cues, scene actions and zone writes.
    /// The child is reached through the `scene` field alone so the cue and
    /// zone bubbling can borrow the sibling fields while it lives. Host-armed
    /// holds live on the VM that published the cue (the master); a child's
    /// WAIT* and MOVE case 1 park against them too.
    fn child_step(&mut self, actor: u32, index: usize) -> StepResult {
        let vm = &mut self
            .scene
            .as_mut()
            .unwrap()
            .stacks
            .iter_mut()
            .find(|s| s.actor == actor)
            .unwrap()
            .requests[index]
            .vm;
        vm.action_holds = self.action_holds.clone();
        vm.move_holds = self.move_holds.clone();
        let result = vm.step();
        tracing::trace!(
            target: "event_trace",
            actor,
            request_index = index,
            ?result,
            park = ?vm.park(),
            exec_pointer = vm.exec_pointer,
            pending_tag = ?vm.pending_tag(),
            progress = vm.progress_stamp(),
            action_holds = ?vm.action_holds.iter().map(|hold| (hold.actor, hold.key, hold.remaining_units)).collect::<Vec<_>>(),
            pending_action_holds = ?vm.pending_action_holds,
            pending_action_starts = ?vm.pending_action_starts,
            cue_count = vm.cues.len(),
            "child event step"
        );
        for cue in vm.take_cues() {
            self.cues.push(cue.resolve_event_actor(ActorLookup(actor)));
        }
        self.scene_actions.extend(vm.take_scene_actions());
        self.param_len = vm.param_len;
        let controls = vm.controls_player_position();
        let player = (actor == ZONE_PLAYER_ACTOR)
            .then(|| vm.scene.as_ref().map(|scene| scene.player))
            .flatten();
        let scene = self.scene.as_mut().unwrap();
        scene.controls_position |= controls;
        if let Some(player) = player {
            scene.player = player;
        }
        result
    }

    pub(super) fn child_mut(&mut self, actor: u32, index: usize) -> &mut EventVm {
        &mut self
            .scene
            .as_mut()
            .unwrap()
            .stacks
            .iter_mut()
            .find(|s| s.actor == actor)
            .unwrap()
            .requests[index]
            .vm
    }

    /// Run `f` over the request VMs on this scene's actor stacks (this VM's
    /// direct children). Recursion into a child's own children is the
    /// closure's job: the fan-out closures in [`EventVm::ack_server`],
    /// [`EventVm::apply_pending_num`] and [`EventVm::apply_pending_str`]
    /// recurse by calling the same fan-out on each child.
    pub(super) fn for_each_child_vm(&mut self, f: &mut impl FnMut(&mut EventVm)) {
        let Some(scene) = &mut self.scene else { return };
        for stack in &mut scene.stacks {
            for request in &mut stack.requests {
                f(&mut request.vm);
            }
        }
    }

    /// The pending tag held on any descendant request VM, if any: each
    /// request's own [`EventVm::pending_tag`] looks into its children, so
    /// this reaches the whole tree. The tag is one global per event in
    /// retail, so the holder can be a child.
    pub(super) fn child_pending_tag(&self) -> Option<&PendingTag> {
        let scene = self.scene.as_ref()?;
        scene.stacks.iter().find_map(|stack| {
            stack
                .requests
                .iter()
                .find_map(|request| request.vm.pending_tag())
        })
    }

    /// The (actor, request index) of the child holding the open dialog frame,
    /// if one is parked on it; see [`Scene::dialog_child`].
    pub(super) fn open_frame_holder(&self) -> Option<(u32, usize)> {
        self.scene.as_ref().and_then(|s| s.dialog_child)
    }

    /// The target actor a REQSET-family opcode names: the local player maps to
    /// the zone block, the event entity selector to this scene's own actor, and
    /// everything else is its literal server id.
    fn reqset_actor(&self, target: ActorLookup) -> u32 {
        let scene = self.scene.as_ref().unwrap();
        if target.is_local_player() {
            ZONE_PLAYER_ACTOR
        } else if target.is_event_entity() {
            scene.actor
        } else {
            target.server_id().unwrap_or(scene.actor)
        }
    }

    /// True when the actor has a queued or running request with `tag`.
    /// Unused and retired slots do not synthesize membership for tag zero.
    /// The previous unused-slot interpretation came from
    /// research/XiEvents/Event VM Functions.md. Qualified admission is recorded
    /// in docs/event-lifecycle-mapping-observations.json.
    fn request_queued(&self, actor: u32, tag: u8) -> bool {
        self.actor_requests(actor).iter().any(|r| r.tag == tag)
    }

    /// Queue records own request identities. This index observes them across
    /// nested scenes without retaining completed tasks or owning another queue.
    fn actor_requests(&self, actor: u32) -> Vec<RequestIdentity> {
        let context = self
            .scene
            .as_ref()
            .and_then(|scene| scene.actor_contexts.lock().unwrap().get(&actor).cloned());
        let Some(context) = context else {
            return Vec::new();
        };
        let mut context = context.lock().unwrap();
        context
            .requests
            .retain(|request| request.strong_count() != 0);
        context
            .requests
            .iter()
            .filter_map(|request| request.upgrade().map(|identity| *identity))
            .collect()
    }

    fn register_request(&self, priority: u8, tag: u8) -> Arc<RequestIdentity> {
        let identity = Arc::new(RequestIdentity { priority, tag });
        let mut context = self.actor_state.lock().unwrap();
        context
            .requests
            .retain(|request| request.strong_count() != 0);
        context.requests.push(Arc::downgrade(&identity));
        identity
    }

    /// True when the actor's stack holds `REQUEST_STACK_LIMIT` requests.
    fn request_stack_full(&self, actor: u32) -> bool {
        self.actor_requests(actor).len() >= REQUEST_STACK_LIMIT
    }

    /// True while the target's stack holds any request at priority <= `priority`
    /// (research/XiEvents/Event VM Functions.md XiEvent::GetReqLevel returns 1
    /// only when every slot is numerically above it).
    fn request_at_or_below(&self, actor: u32, priority: u8) -> bool {
        self.actor_requests(actor)
            .iter()
            .any(|r| r.priority <= priority)
    }

    /// Push `tag` onto the actor's stack, starting a child at that tag index of
    /// the actor's own block. Returns false when nothing was pushed: the tag is
    /// already queued there (ReqSet returns 0), or the actor has no block or no
    /// entry at that index. A child for the local player starts from the
    /// shared player cell (the zone block's live position, which a 0x37 snap
    /// may have moved); NPC children start at zero and their ActorMove cues
    /// carry the goal only, so the renderer walks from where the entity stands.
    fn push_request(&mut self, actor: u32, priority: u8, tag: u8) -> bool {
        if self.request_queued(actor, tag) {
            return false;
        }
        let scene = match &self.scene {
            Some(s) => s,
            None => return false,
        };
        let block = match scene.dat.block_for_actor(actor) {
            Some(b) => b,
            None => {
                tracing::debug!(target: "ffxi_event::vm", actor, tag, "REQSET target has no event block");
                return false;
            }
        };
        // research/XiEvents/Event VM Functions.md XiEvent::ReqSet indexes
        // TagOffset by the tag byte, including entries whose event id is a
        // placeholder.
        let entry = match block.event_offsets.get(tag as usize).copied() {
            Some(e) => e,
            None => {
                tracing::debug!(target: "ffxi_event::vm", actor, tag, "REQSET tag index out of range");
                return false;
            }
        };
        let dat = scene.dat.clone();
        // A player child reads the shared cell (the zone block's live
        // position); an NPC child keeps its own zeroed origin.
        let player = if actor == ZONE_PLAYER_ACTOR {
            self.shared_player_position().unwrap_or(scene.player)
        } else {
            EventPosition::default()
        };
        let mut child = EventVm::start_at_shared(
            block,
            entry as usize,
            self.speaker_index,
            self.params(),
            Arc::clone(&self.work_zone),
        );
        child.actor_types = self.actor_types.clone();
        child.entity_positions = self.entity_positions.clone();
        child.weather_forecast = self.weather_forecast.clone();
        child.zone_rects = self.zone_rects.clone();
        child.current_zone = self.current_zone;
        child.dat_root = self.dat_root.clone();
        child.shared_player = self.shared_player.clone();
        child.attach_scene_with_contexts(dat, actor, player, Arc::clone(&scene.actor_contexts));
        let identity = child.register_request(priority, tag);
        let stacks = &mut self.scene.as_mut().unwrap().stacks;
        match stacks.iter_mut().find(|s| s.actor == actor) {
            Some(stack) => stack.requests.push(ActorRequest {
                identity,
                vm: Box::new(child),
            }),
            None => stacks.push(ActorStack {
                actor,
                requests: vec![ActorRequest {
                    identity,
                    vm: Box::new(child),
                }],
            }),
        }
        true
    }

    /// Enqueue an owner-block program at `entry`, using the existing owner priority.
    /// Its cues use the block actor; event completion waits for outstanding requests.
    /// The task reuses that actor's event-scoped integer work and return stack.
    /// No-op without an attached scene.
    ///
    /// A queued owner suppresses duplicate tag-zero requests in its queue.
    /// Draining that request makes tag zero eligible again.
    /// Historical initialization and priority assumptions originate in
    /// research/XiEvents/Event VM Functions.md and research/XiEvents/OpCodes/0x0000.md;
    /// those initialization and priority assumptions remain unqualified.
    pub fn spawn_owner(&mut self, block: &EventBlock, entry: usize) {
        let Some(scene) = &self.scene else { return };
        let actor = block.actor;
        let dat = scene.dat.clone();
        // A player owner reads the shared cell (the zone block's live
        // position); an NPC owner keeps its own zeroed origin.
        let player = if actor == ZONE_PLAYER_ACTOR {
            self.shared_player_position().unwrap_or(scene.player)
        } else {
            EventPosition::default()
        };
        let mut child = EventVm::start_at_shared(
            block,
            entry,
            self.speaker_index,
            self.params(),
            Arc::clone(&self.work_zone),
        );
        child.actor_types = self.actor_types.clone();
        child.entity_positions = self.entity_positions.clone();
        child.weather_forecast = self.weather_forecast.clone();
        child.zone_rects = self.zone_rects.clone();
        child.current_zone = self.current_zone;
        child.dat_root = self.dat_root.clone();
        child.shared_player = self.shared_player.clone();
        child.attach_scene_with_contexts(dat, actor, player, Arc::clone(&scene.actor_contexts));
        let identity = child.register_request(OWNER_REQUEST_PRIORITY, 0);
        let stacks = &mut self.scene.as_mut().unwrap().stacks;
        match stacks.iter_mut().find(|s| s.actor == actor) {
            Some(stack) => stack.requests.push(ActorRequest {
                identity,
                vm: Box::new(child),
            }),
            None => stacks.push(ActorStack {
                actor,
                requests: vec![ActorRequest {
                    identity,
                    vm: Box::new(child),
                }],
            }),
        }
    }

    /// The entity/player position accessor a `getworkofs` value selects, when a
    /// scene is attached: the entity-position base on the zone block and the
    /// player-position base anywhere read x, y, z, heading of the tracked
    /// player position (research/XiEvents/Event VM Functions.md).
    pub(super) fn scene_operand(&self, operand: u32) -> Option<i32> {
        let scene = self.scene.as_ref()?;
        let index = if scene.actor == ZONE_PLAYER_ACTOR
            && (ENTITY_POSITION_BASE..ENTITY_POSITION_BASE + 4).contains(&operand)
        {
            operand - ENTITY_POSITION_BASE
        } else if (PLAYER_POSITION_BASE..PLAYER_POSITION_BASE + 4).contains(&operand) {
            operand - PLAYER_POSITION_BASE
        } else {
            return None;
        };
        Some(
            [
                scene.player.x,
                scene.player.y,
                scene.player.z,
                scene.player.heading,
            ][index as usize],
        )
    }

    /// Remove a finished request from its stack; an actor whose last request
    /// leaves is pruned so `scene_waiting` sees no remaining work. A child that
    /// held the open dialog frame releases it with its slot.
    fn remove_request(&mut self, actor: u32, index: usize) {
        let scene = self.scene.as_mut().unwrap();
        if scene.dialog_child == Some((actor, index)) {
            scene.dialog_child = None;
        }
        if let Some(stack) = scene.stacks.iter_mut().find(|s| s.actor == actor) {
            stack.requests.remove(index);
        }
        scene.stacks.retain(|s| !s.requests.is_empty());
    }

    pub(super) fn scene_opcode(&mut self, op: u8) -> Option<StepResult> {
        match op {
            // XiEvent ReqSet family (research/XiEvents/OpCodes/0x0027.md,
            // 0x0028.md): push the tag onto the target actor's stack and run on.
            // Only a full stack yields (ReqSet returns "no free slot"); an
            // already-queued tag is a no-op that advances.
            OP_REQSET | OP_REQSET_CHECKED => {
                let priority = self.byte_at(REQSET_PRIORITY_OFS);
                let actor = self.reqset_actor(ActorLookup(self.eventgetcode2(REQSET_ACTOR_OFS)));
                let tag = self.byte_at(REQSET_TAG_OFS);
                if !self.request_queued(actor, tag) && self.request_stack_full(actor) {
                    tracing::debug!(target: "ffxi_event::vm", actor, tag, "REQSET stack is full; yielding");
                    self.scene.as_mut().unwrap().held = true;
                    return Some(StepResult::Waiting);
                }
                let _ = self.push_request(actor, priority, tag);
                self.advance(op);
            }
            // XiEvent REQEW (research/XiEvents/OpCodes/0x0029.md): push the tag
            // if it is not queued yet, then hold while that tag still sits on
            // the target's stack (GetReqStatus != -1). Retail keeps the wait in
            // ReqStack[RunPos].ReqFlag across ticks; this re-evaluates fresh each
            // step because resume_scene clears the hold before re-running this,
            // so `req_wait` records the request already issued instead of
            // queueing a second child when the first completes.
            OP_REQUEST_WAIT => {
                let priority = self.byte_at(REQSET_PRIORITY_OFS);
                let actor = self.reqset_actor(ActorLookup(self.eventgetcode2(REQSET_ACTOR_OFS)));
                let tag = self.byte_at(REQSET_TAG_OFS);
                if self.req_wait == Some((actor, tag)) {
                    if !self.request_queued(actor, tag) {
                        self.req_wait = None;
                    }
                } else if !self.request_queued(actor, tag)
                    && self.push_request(actor, priority, tag)
                {
                    // Retail's ReqSet returns 0 for an already-queued tag and the
                    // opcode advances without waiting (research/XiEvents/OpCodes/
                    // 0x0029.md).
                    self.req_wait = Some((actor, tag));
                }
                if self.req_wait == Some((actor, tag)) {
                    self.scene.as_mut().unwrap().held = true;
                    return Some(StepResult::Waiting);
                }
                self.advance(op);
            }
            // XiEvent REQWAIT (research/XiEvents/OpCodes/0x002A.md): hold while
            // the target's stack holds any request at priority <= the given
            // byte.
            OP_REQWAIT => {
                let priority = self.byte_at(REQWAIT_PRIORITY_OFS);
                let actor = self.reqset_actor(ActorLookup(self.eventgetcode2(REQSET_ACTOR_OFS)));
                if self.request_at_or_below(actor, priority) {
                    self.scene.as_mut().unwrap().held = true;
                    return Some(StepResult::Waiting);
                }
                self.advance(op);
            }
            OP_SPEED => {
                let speed = self.getworkofs(1, 0);
                // The default-arm 0x1F/0x31 move cues for non-player actors read
                // the VM's own speed, which only this arm writes while a scene is
                // attached; a cue that carries 0 drops its hold and the walk is
                // skipped (research/XiEvents/OpCodes/0x0032.md: MainSpeed is the
                // event entity's single speed).
                self.move_speed = speed;
                self.scene.as_mut().unwrap().speed = speed;
                self.advance(op);
            }
            OP_GET_POSITION => {
                let target = ActorLookup(self.eventgetcode2(1));
                if target.is_local_player() {
                    let p = self.scene.as_ref().unwrap().player;
                    self.setworkofs(5, p.x, 0);
                    self.setworkofs(7, p.y, 0);
                    self.setworkofs(9, p.z, 0);
                }
                self.advance(op);
            }
            OP_MOVE | OP_CODE_MOVE2 if self.scene.as_ref().unwrap().actor == ZONE_PLAYER_ACTOR => {
                if self.byte_at(1) == 0 {
                    let goal = self.position_operands(MOVE_GOAL_OFS, false);
                    self.scene.as_mut().unwrap().motion = Some(goal);
                    self.scene.as_mut().unwrap().controls_position = true;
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
            // 0x1F MOVE / 0x5A CodeMOVE2 on a non-player actor: case 0 walks
            // the event entity to its goal (the host arms the arrival hold from
            // distance/speed), case 1 holds while that move still has frames
            // left. 0x5A is retail's uncalibrated twin of 0x1F
            // (research/XiEvents/OpCodes/0x005A.md).
            OP_MOVE | OP_CODE_MOVE2 => {
                if self.byte_at(1) == 0 {
                    let goal = self.position_operands(MOVE_GOAL_OFS, false);
                    let speed = self.scene.as_ref().unwrap().speed;
                    self.cues.push(EventCue::ActorMove {
                        actor: ActorLookup::EVENT_ENTITY,
                        goal,
                        speed,
                    });
                    self.advance(op);
                } else if self.byte_at(1) == 1 {
                    let actor = ActorLookup(self.scene.as_ref().unwrap().actor);
                    if self.move_running(actor) {
                        self.parked_on_move_hold = true;
                        return Some(StepResult::Waiting);
                    }
                    self.parked_on_move_hold = false;
                    self.advance(op);
                } else {
                    return Some(StepResult::Unimplemented(op));
                }
            }
            // 0x31 SMOVE on the player: the same scene-latched walk as 0x1F —
            // case 0 latches the goal into the session's position lerp, case 1
            // holds until the walk lands. The MoveTime operand is a budget the
            // DAT sets to the walk's own duration (this CS: 90 frames against a
            // 4.4-yalm walk at 2.7 yalms/s), so the arrival hold is the
            // faithful wait; a budget-capped hold lets the next beat race ahead
            // of the body (research/XiEvents/OpCodes/0x0031.md: SMOVE is 0x1F
            // with the MoveTime control). The non-player path keeps the default
            // arm's ActorMove cue.
            OP_SMOVE if self.scene.as_ref().unwrap().actor == ZONE_PLAYER_ACTOR => {
                if self.byte_at(1) == 0 {
                    let goal = self.position_operands(2, false);
                    self.scene.as_mut().unwrap().motion = Some(goal);
                    self.scene.as_mut().unwrap().controls_position = true;
                    self.exec_pointer += 10;
                } else if self.byte_at(1) == 1 {
                    if self.scene.as_ref().unwrap().motion.is_some() {
                        self.scene.as_mut().unwrap().held = true;
                        return Some(StepResult::Waiting);
                    }
                    self.scene.as_mut().unwrap().held = false;
                    self.exec_pointer += 2;
                } else {
                    return Some(StepResult::Unimplemented(op));
                }
            }
            // `OP_SET_EVENT_POS` on a non-player actor: set the event entity's
            // position (research/XiEvents/OpCodes/0x0037.md).
            OP_SET_EVENT_POS if self.scene.as_ref().unwrap().actor != ZONE_PLAYER_ACTOR => {
                let position = self.position_operands(SET_EVENT_POS_X_OFS, true);
                self.cues.push(EventCue::ActorPlace {
                    actor: ActorLookup::EVENT_ENTITY,
                    position,
                });
                self.advance(op);
            }
            // `OP_SET_EVENT_POS` on the player: the authored position and
            // facing become the tracked player position at once (retail's
            // CopyAllPosEvent snaps the entity, no round-trip hold).
            // Publishing it as a scene action snaps the rendered player and
            // sends the c2s POS; the walks that follow start from here, and
            // the camera routines the script loads after this opcode build
            // their orbit around this position and facing.
            OP_SET_EVENT_POS => {
                let position = self.position_operands(SET_EVENT_POS_X_OFS, true);
                // The snap moves the shared local-player cell so every sibling
                // VM that walks or reads the local player sees it.
                self.set_shared_player_position(position);
                let scene = self.scene.as_mut().unwrap();
                scene.player = position;
                scene.controls_position = true;
                self.scene_actions
                    .push(SceneAction::PlayerPosition(position));
                self.advance(op);
            }
            // `OP_SET_FACING` on a non-player actor: set the event entity's
            // facing (research/XiEvents/OpCodes/0x0039.md).
            OP_SET_FACING if self.scene.as_ref().unwrap().actor != ZONE_PLAYER_ACTOR => {
                let heading = self.getworkofs(SET_FACING_OFS, 0);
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
                let position = self.shared_player_position();
                let updated = {
                    let scene = self.scene.as_mut().unwrap();
                    scene.player = position.unwrap_or(scene.player);
                    scene.player.heading = heading;
                    scene.controls_position = true;
                    scene.player
                };
                // The turn moves the shared cell's heading too, so a sibling
                // VM that walks from here faces the authored direction.
                self.set_shared_player_position(updated);
                self.scene_actions
                    .push(SceneAction::PlayerPosition(updated));
                self.advance(op);
            }
            // `OP_DTURA`: turn the first named actor toward the second
            // (research/XiEvents/OpCodes/0x004A.md).
            OP_DTURA => {
                let actor = ActorLookup(self.eventgetcode2(DTURA_ACTOR_OFS));
                let target = ActorLookup(self.eventgetcode2(DTURA_TARGET_OFS));
                self.cues.push(EventCue::ActorLookAt { actor, target });
                self.advance(op);
            }
            // `OP_STOP_ACTION`: stop the event entity's current action and
            // return it to idle (research/XiEvents/OpCodes/0x005E.md).
            OP_STOP_ACTION => {
                let key = (self.eventgetcode2(STOP_ACTION_KEY_OFS) != 0)
                    .then(|| self.fourcc_at(STOP_ACTION_KEY_OFS));
                self.cues.push(EventCue::ActorStopAction {
                    actor: ActorLookup::EVENT_ENTITY,
                    key,
                });
                self.advance(op);
            }
            // `OP_STOP_NAMED_ACTION`: stop the named action on the second
            // named actor (research/XiEvents/OpCodes/0x006B.md).
            OP_STOP_NAMED_ACTION => {
                let actor = ActorLookup(self.eventgetcode2(STOP_NAMED_ACTOR_OFS));
                let key = (self.eventgetcode2(STOP_ACTION_KEY_OFS) != 0)
                    .then(|| self.fourcc_at(STOP_ACTION_KEY_OFS));
                self.cues.push(EventCue::ActorStopAction { actor, key });
                self.advance(op);
            }
            // `OP_LOOKAT` case 0: turn the first named actor toward the second
            // (research/XiEvents/OpCodes/0x0079.md).
            OP_LOOKAT if self.byte_at(LOOKAT_CASE_OFS) == 0 => {
                let actor = ActorLookup(self.eventgetcode2(LOOKAT_ACTOR_OFS));
                let target = ActorLookup(self.eventgetcode2(LOOKAT_TARGET_OFS));
                self.cues.push(EventCue::ActorLookAt { actor, target });
                self.advance(op);
            }
            // `OP_LOOK_AND_TALK`: the motion half turns the event entity
            // toward the named actor (research/XiEvents/OpCodes/0x001E.md); the
            // talk half is a separate message path.
            OP_LOOK_AND_TALK => {
                let target = ActorLookup(self.eventgetcode2(LOOK_AND_TALK_TARGET_OFS));
                self.cues.push(EventCue::ActorLookAt {
                    actor: ActorLookup::EVENT_ENTITY,
                    target,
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
                    self.scene.as_mut().unwrap().held = false;
                    self.advance(op);
                } else {
                    return Some(StepResult::Unimplemented(op));
                }
            }
            _ => self.advance(op),
        }
        None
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
                    | OP_GET_POSITION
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
        let context = Arc::clone(&vm.child_mut(ACTOR, 0).actor_state);
        assert_eq!(context.lock().unwrap().jump_index, 1);
        assert_eq!(context.lock().unwrap().work_local[0], 7);
        assert!(vm.push_request(ACTOR, 8, 1));
        assert!(Arc::ptr_eq(&context, &vm.child_mut(ACTOR, 1).actor_state));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(context.lock().unwrap().jump_index, 0);
        assert_eq!(context.lock().unwrap().work_local[0], 9);
        assert_eq!(vm.child_mut(ACTOR, 0).exec_pointer, 16);
        assert_eq!(vm.scene.as_ref().unwrap().stacks[0].requests.len(), 1);
    }

    #[test]
    fn drained_requests_retain_context_until_event_scope_disposal() {
        let owner = block(ACTOR, vec![OP_GET_STORE, 0, 0, 0, 0x80, OP_END], vec![0, 0]);
        let mut vm = controller(vec![owner.clone()], ZONE_PLAYER_ACTOR);
        vm.spawn_owner(&owner, 0);
        let state = Arc::downgrade(&vm.child_mut(ACTOR, 0).actor_state);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert!(vm.scene.as_ref().unwrap().stacks.is_empty());
        assert_eq!(state.upgrade().unwrap().lock().unwrap().work_local[0], 7);
        assert!(vm.push_request(ACTOR, 8, 1));
        let retained = state.upgrade().unwrap();
        assert!(Arc::ptr_eq(&retained, &vm.child_mut(ACTOR, 0).actor_state));
        drop(retained);
        vm.force_cancel();
        assert_eq!(vm.step(), StepResult::Cancelled);
        drop(vm);
        assert!(state.upgrade().is_none());
        let mut next = controller(vec![owner.clone()], ZONE_PLAYER_ACTOR);
        next.spawn_owner(&owner, 0);
        assert_eq!(
            next.child_mut(ACTOR, 0)
                .actor_state
                .lock()
                .unwrap()
                .work_local[0],
            0
        );
        assert_eq!(
            next.child_mut(ACTOR, 0)
                .actor_state
                .lock()
                .unwrap()
                .jump_index,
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
        let a = Arc::clone(&vm.child_mut(ACTOR, 0).actor_state);
        let b = Arc::clone(&vm.child_mut(ACTOR + 1, 0).actor_state);
        assert!(!Arc::ptr_eq(&a, &b));
        a.lock().unwrap().work_local[0] = 123;
        a.lock().unwrap().jump_index = 1;
        assert_eq!(b.lock().unwrap().work_local[0], 0);
        assert_eq!(b.lock().unwrap().jump_index, 0);
        vm.work_zone.lock().unwrap()[1] = 456;
        assert_eq!(vm.child_mut(ACTOR, 0).work_zone(1), 456);
        assert_eq!(vm.child_mut(ACTOR + 1, 0).work_zone(1), 456);
    }

    #[test]
    fn nested_requests_bind_to_the_root_actor_context() {
        let root = block(ACTOR, vec![OP_YIELD_FOREVER], vec![0, 0]);
        let child = block(ACTOR + 1, vec![OP_YIELD_FOREVER], vec![0]);
        let mut vm = controller(vec![root, child.clone()], ACTOR);
        vm.spawn_owner(&child, 0);
        assert!(vm.child_mut(ACTOR + 1, 0).push_request(ACTOR, 8, 1));
        let state = Arc::clone(&vm.actor_state);
        let nested = vm.child_mut(ACTOR + 1, 0).child_mut(ACTOR, 0);
        assert!(Arc::ptr_eq(&state, &nested.actor_state));
        nested.actor_state.lock().unwrap().work_local[0] = 123;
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
        let state = Arc::clone(&vm.child_mut(ACTOR, 0).actor_state);
        state.lock().unwrap().jump_index = super::super::JUMP_STACK_LEN;
        state.lock().unwrap().jump_table[super::super::JUMP_STACK_LEN - 1] = 3;
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(
            vm.child_mut(ACTOR, 0).park(),
            super::super::Park::CallStackFull
        );
        assert!(vm.push_request(ACTOR, 8, 1));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(state.lock().unwrap().jump_index, 7);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.child_mut(ACTOR, 0).exec_pointer, 6);
        assert_eq!(state.lock().unwrap().jump_index, 8);
    }

    #[test]
    fn progress_stamp_tracks_actor_return_state_without_holding_recursive_locks() {
        let child = block(ACTOR, vec![OP_YIELD_FOREVER], vec![0]);
        let mut vm = controller(vec![child.clone()], ACTOR);
        vm.spawn_owner(&child, 0);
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
            assert_eq!(
                vm.scene.as_ref().unwrap().stacks[0].requests.len(),
                occupied + 1
            );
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
        assert!(vm.scene.as_ref().unwrap().stacks.is_empty());
        vm.force_cancel();
        assert_eq!(vm.step(), StepResult::Cancelled);
    }

    #[test]
    fn nested_membership_is_visible_to_siblings_and_expires_with_the_queue_record() {
        let owner = actor_block(vec![OP_YIELD_FOREVER]);
        let mut other = owner.clone();
        other.actor = ACTOR + 1;
        let mut vm = controller(vec![OP_YIELD_FOREVER], owner.clone());
        vm.scene.as_mut().unwrap().dat = Arc::new(EventDat {
            blocks: vec![owner.clone(), other.clone()],
        });
        vm.spawn_owner(&owner, 0);
        vm.spawn_owner(&other, 0);
        assert!(vm.child_mut(ACTOR + 1, 0).push_request(ACTOR, 8, 1));
        assert!(vm.request_queued(ACTOR, 1));
        assert!(vm.request_at_or_below(ACTOR, 8));
        assert!(!vm.child_mut(ACTOR, 0).push_request(ACTOR, 8, 1));
        let identity = Arc::downgrade(
            &vm.child_mut(ACTOR + 1, 0).scene.as_ref().unwrap().stacks[0].requests[0].identity,
        );
        let snapshot = vm.actor_requests(ACTOR);
        vm.child_mut(ACTOR + 1, 0).remove_request(ACTOR, 0);
        assert!(!vm.request_queued(ACTOR, 1));
        assert!(!vm.request_at_or_below(ACTOR, 8));
        assert!(identity.upgrade().is_none());
        assert!(snapshot.iter().any(|request| request.tag == 1));
    }

    #[test]
    fn ordinary_capacity_checks_include_requests_in_descendant_queues() {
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
            assert!(vm.child_mut(ACTOR + 1, 0).push_request(ACTOR, 8, tag));
        }
        assert!(vm.request_stack_full(ACTOR));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), 0);
        assert_eq!(vm.actor_requests(ACTOR).len(), REQUEST_STACK_LIMIT);
        assert!(!vm.request_queued(ACTOR, 16));
    }

    #[test]
    fn a_running_zero_request_cannot_reenter_through_its_nested_scene() {
        let mut program = vec![OP_REQSET, 8];
        program.extend_from_slice(&ACTOR.to_le_bytes());
        program.extend_from_slice(&[0, OP_END]);
        let mut vm = controller(program.clone(), actor_block(program));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.step(), StepResult::Done);
        assert!(vm.scene.as_ref().unwrap().stacks.is_empty());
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
        assert_eq!(
            vm.scene.as_ref().unwrap().stacks[0].requests.len(),
            REQUEST_STACK_LIMIT
        );
        assert_eq!(vm.child_mut(ACTOR, 0).exec_pointer(), 0);
    }
}
