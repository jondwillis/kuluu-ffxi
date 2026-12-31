use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};

use super::{ActorLookup, DeferredTaskResult, EventVm, SharedActorState, REQUEST_STACK_LIMIT};
use crate::vm::{CompletionPhase, EventSignals};

/// Host-provided actor order and admission for one dispatch pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorDispatch {
    pub table_position: u16,
    pub ready: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::vm) struct TaskKey {
    pub actor: u32,
    pub slot: usize,
    pub generation: u64,
}

pub(super) enum TaskBody {
    Root,
    Vm(Box<EventVm>),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::vm) enum RequestPhase {
    #[default]
    New,
    AwaitSelection,
    AwaitAbsence,
}

pub(super) struct TaskRecord {
    pub priority: u8,
    pub tag: u8,
    pub phase: RequestPhase,
    pub wait_remaining: f32,
    pub generation: u64,
    pub peer: Option<u32>,
    pub body: Option<TaskBody>,
}

impl Default for TaskRecord {
    fn default() -> Self {
        Self {
            priority: u8::MAX,
            tag: 0,
            phase: RequestPhase::New,
            wait_remaining: -1.0,
            generation: 0,
            peer: None,
            body: None,
        }
    }
}

pub(super) struct ActorQueue {
    pub state: SharedActorState,
    /// The actor that this script acts as (0x7A case 2). It outlasts the request that set it.
    pub acting: Option<u32>,
    pub dispatch: ActorDispatch,
    pub selected: usize,
    pub records: [TaskRecord; REQUEST_STACK_LIMIT],
    pub deferred: TaskRecord,
    /// Bootstrap ran for this context. Attachment reuse never runs it again.
    pub initialized: bool,
}

impl ActorQueue {
    fn new(actor: u32, state: SharedActorState) -> Self {
        Self {
            state,
            acting: None,
            // Reserved owners sort last until the host supplies their table position.
            dispatch: ActorDispatch {
                table_position: ActorLookup(actor).target_index().unwrap_or(u16::MAX),
                ready: true,
            },
            selected: 0,
            records: std::array::from_fn(|_| TaskRecord::default()),
            deferred: TaskRecord::default(),
            initialized: false,
        }
    }

    /// Clear every record, the selected cursor and the shared return stack.
    /// Phases reset with the records; the deferred record is untouched.
    fn reset_tasks(&mut self) {
        {
            let mut state = self.state.lock().unwrap();
            state.jump_index = 0;
            state.jump_table.fill(0);
        }
        self.selected = 0;
        // Generation 0 is never issued, so taken-out bodies are not restored.
        self.records = std::array::from_fn(|_| TaskRecord::default());
    }

    pub fn active(&self) -> bool {
        self.records.iter().any(|record| record.priority != u8::MAX)
    }

    /// Equal minima select the highest slot, including the all-unused case.
    pub fn minimum_slot(&self) -> usize {
        let minimum = self
            .records
            .iter()
            .map(|record| record.priority)
            .min()
            .unwrap();
        self.records
            .iter()
            .rposition(|record| record.priority == minimum)
            .unwrap()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TagStatus {
    Current,
    Other,
    Absent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RequestRejection {
    Duplicate,
    Full,
    Missing,
}

pub(super) struct Scheduler {
    pub actors: BTreeMap<u32, ActorQueue>,
    /// Current full identities and table positions, stored independently of task queues.
    pub publications: BTreeMap<u32, u16>,
    /// Session providers require identity currency; raw standalone fixtures retain their setup mode.
    pub require_current: bool,
    /// Group-zero roster that member selectors read. Empty until a session provider attaches.
    pub group: super::GroupRoster,
    generation: u64,
    pub elapsed: Option<f32>,
    pub event_signals: Arc<Mutex<EventSignals>>,
}

impl Scheduler {
    pub fn new(
        actor: u32,
        state: SharedActorState,
        initial_tag: u8,
        wait_remaining: f32,
        event_signals: Arc<Mutex<EventSignals>>,
    ) -> (Arc<Mutex<Self>>, TaskKey) {
        let mut scheduler = Self {
            actors: BTreeMap::new(),
            publications: BTreeMap::new(),
            require_current: false,
            group: Default::default(),
            generation: 1,
            elapsed: None,
            event_signals,
        };
        let queue = scheduler
            .actors
            .entry(actor)
            .or_insert_with(|| ActorQueue::new(actor, state));
        // The root runs its entry zero before it attaches, unless startup stages it.
        queue.initialized = true;
        queue.records[0] = TaskRecord {
            priority: 16,
            tag: initial_tag,
            phase: RequestPhase::New,
            wait_remaining,
            generation: 1,
            peer: None,
            body: Some(TaskBody::Root),
        };
        (
            Arc::new(Mutex::new(scheduler)),
            TaskKey {
                actor,
                slot: 0,
                generation: 1,
            },
        )
    }

    pub fn context(&mut self, actor: u32) -> SharedActorState {
        self.actors
            .entry(actor)
            .or_insert_with(|| ActorQueue::new(actor, Arc::new(Mutex::new(Default::default()))))
            .state
            .clone()
    }

    /// Stored tags compare as signed bytes against unsigned request tags.
    /// Values above 127 therefore do not suppress identical incoming tags.
    pub fn contains(&self, actor: u32, tag: u8) -> bool {
        self.actors.get(&actor).is_some_and(|queue| {
            queue.records.iter().any(|record| {
                record.priority != u8::MAX && i16::from(record.tag as i8) == i16::from(tag)
            })
        })
    }

    /// Presence polling includes unused records, unlike duplicate admission.
    pub fn tag_status(&self, actor: u32, tag: u8) -> TagStatus {
        let Some(queue) = self.actors.get(&actor) else {
            return TagStatus::Absent;
        };
        let matches = |record: &TaskRecord| i16::from(record.tag as i8) == i16::from(tag);
        if matches(&queue.records[queue.selected]) {
            TagStatus::Current
        } else if queue.records.iter().any(matches) {
            TagStatus::Other
        } else {
            TagStatus::Absent
        }
    }

    #[cfg(test)]
    pub fn full(&self, actor: u32) -> bool {
        self.actors.get(&actor).is_some_and(|queue| {
            queue
                .records
                .iter()
                .all(|record| record.priority != u8::MAX)
        })
    }

    pub fn at_or_below(&self, actor: u32, priority: u8) -> bool {
        self.actors.get(&actor).is_some_and(|queue| {
            queue
                .records
                .iter()
                .any(|record| record.priority <= priority)
        })
    }

    pub fn enqueue(
        &mut self,
        actor: u32,
        priority: u8,
        tag: u8,
        mut vm: Box<EventVm>,
        owner: bool,
    ) -> Result<TaskKey, RequestRejection> {
        if self.contains(actor, tag) {
            return Err(RequestRejection::Duplicate);
        }
        self.context(actor);
        let queue = self.actors.get_mut(&actor).unwrap();
        let slot = if owner {
            // Directory initialization has separate host authority from request admission.
            (queue.records[0].priority == u8::MAX).then_some(0)
        } else {
            queue
                .records
                .iter()
                .rposition(|record| record.priority == u8::MAX)
        };
        let Some(slot) = slot else {
            return Err(RequestRejection::Full);
        };
        self.generation += 1;
        let key = TaskKey {
            actor,
            slot,
            generation: self.generation,
        };
        vm.scene.as_mut().unwrap().task = key;
        let phase = queue.records[slot].phase;
        let wait_remaining = queue.records[slot].wait_remaining;
        queue.records[slot] = TaskRecord {
            priority,
            tag,
            phase,
            wait_remaining,
            generation: key.generation,
            peer: None,
            body: Some(TaskBody::Vm(vm)),
        };
        Ok(key)
    }

    /// Seed record zero for one participant initialization.
    /// The request phase and task timer stay with the record, as the handoff keeps them.
    /// Requests already queued in other records stay queued.
    pub fn seed_initial(&mut self, actor: u32, priority: u8, tag: u8, body: TaskBody) -> TaskKey {
        self.context(actor);
        self.generation += 1;
        let key = TaskKey {
            actor,
            slot: 0,
            generation: self.generation,
        };
        let queue = self.actors.get_mut(&actor).unwrap();
        let record = &mut queue.records[0];
        record.priority = priority;
        record.tag = tag;
        record.generation = key.generation;
        record.peer = None;
        record.body = Some(body);
        if let Some(TaskBody::Vm(vm)) = &mut record.body {
            vm.scene.as_mut().unwrap().task = key;
        }
        queue.initialized = true;
        key
    }

    pub fn record(&self, key: TaskKey) -> Option<&TaskRecord> {
        self.actors
            .get(&key.actor)?
            .records
            .get(key.slot)
            .filter(|record| record.generation == key.generation)
    }

    pub fn record_mut(&mut self, key: TaskKey) -> Option<&mut TaskRecord> {
        self.actors
            .get_mut(&key.actor)?
            .records
            .get_mut(key.slot)
            .filter(|record| record.generation == key.generation)
    }

    /// Retirement leaves the phase available to a later task reusing this slot.
    pub fn retire(&mut self, key: TaskKey) {
        if let Some(record) = self.record_mut(key) {
            record.priority = u8::MAX;
            record.tag = 0;
            record.wait_remaining = -1.0;
            record.body = None;
        }
    }

    /// Clear the lowest-numbered record whose signed tag equals `tag`. Unused
    /// records participate, so tag zero usually clears an already unused record.
    /// The phase and selected cursor are kept. A cleared running task finishes
    /// its current update but is not restored afterwards.
    pub fn cancel_tag(&mut self, actor: u32, tag: u8) {
        let Some(queue) = self.actors.get_mut(&actor) else {
            return;
        };
        let Some(record) = queue
            .records
            .iter_mut()
            .find(|record| i16::from(record.tag as i8) == i16::from(tag))
        else {
            return;
        };
        record.priority = u8::MAX;
        record.tag = 0;
        record.wait_remaining = -1.0;
        record.peer = None;
        record.body = None;
        record.generation = 0;
    }

    /// Clear all of `actor`'s records, its cursor and return stack. Its deferred
    /// record is kept.
    pub fn cancel_all(&mut self, actor: u32) {
        if let Some(queue) = self.actors.get_mut(&actor) {
            queue.reset_tasks();
        }
    }

    pub fn publish_identity(&mut self, actor: u32, table_position: Option<u16>) {
        match table_position {
            Some(table_position) => {
                self.publications.insert(actor, table_position);
            }
            None => {
                self.publications.remove(&actor);
            }
        }
    }

    /// True when the entity table currently holds `actor` at `table_position`.
    pub fn published_at(&self, actor: u32, table_position: u16) -> bool {
        self.publications.get(&actor) == Some(&table_position)
    }

    /// True when `actor` has a current publication. A literal identity also needs
    /// its low 10-bit index to equal its published table position.
    pub fn publication_matches(&self, actor: u32) -> bool {
        self.publications.get(&actor).is_some_and(|table_position| {
            ActorLookup(actor)
                .target_index()
                .is_none_or(|index| *table_position == index)
        })
    }

    pub fn next_actor(&self, after: Option<(u16, u32)>) -> Option<(u16, u32)> {
        self.actors
            .iter()
            .filter(|(_, queue)| queue.dispatch.ready)
            .map(|(&actor, queue)| (queue.dispatch.table_position, actor))
            .filter(|key| after.is_none_or(|after| *key > after))
            .min()
    }

    pub fn select(&mut self, actor: u32) -> Option<TaskKey> {
        let queue = self.actors.get_mut(&actor)?;
        queue.selected = queue.minimum_slot();
        let record = &queue.records[queue.selected];
        (record.priority != u8::MAX).then_some(TaskKey {
            actor,
            slot: queue.selected,
            generation: record.generation,
        })
    }

    pub fn advance_completion(&mut self) {
        let phase = self.event_signals.lock().unwrap().completion.phase;
        match phase {
            CompletionPhase::Running => {}
            CompletionPhase::Reset => {
                let mut restored = false;
                for (&actor, queue) in &mut self.actors {
                    if !queue.dispatch.ready {
                        continue;
                    }
                    queue.reset_tasks();
                    if queue.deferred.priority != u8::MAX {
                        let unused = TaskRecord {
                            priority: u8::MAX,
                            tag: queue.deferred.tag,
                            phase: queue.deferred.phase,
                            wait_remaining: queue.deferred.wait_remaining,
                            generation: queue.deferred.generation,
                            peer: queue.deferred.peer,
                            body: None,
                        };
                        let mut record = std::mem::replace(&mut queue.deferred, unused);
                        self.generation += 1;
                        record.generation = self.generation;
                        if let Some(TaskBody::Vm(vm)) = &mut record.body {
                            vm.scene.as_mut().unwrap().task = TaskKey {
                                actor,
                                slot: 0,
                                generation: record.generation,
                            };
                        }
                        queue.records[0] = record;
                        restored = true;
                    }
                }
                self.event_signals.lock().unwrap().completion.phase = if restored {
                    CompletionPhase::Deferred
                } else {
                    CompletionPhase::Running
                };
            }
            CompletionPhase::Deferred => {
                let held = self
                    .actors
                    .values()
                    .filter(|queue| queue.dispatch.ready)
                    .any(|queue| {
                        let selected = &queue.records[queue.selected];
                        selected.priority != u8::MAX && selected.tag == queue.deferred.tag
                    });
                if !held {
                    self.event_signals.lock().unwrap().completion.phase = CompletionPhase::Running;
                }
            }
        }
    }

    pub fn defer(
        &mut self,
        actor: u32,
        peer: u32,
        priority: u8,
        tag: u8,
        vm: Box<EventVm>,
    ) -> DeferredTaskResult {
        let Some(queue) = self.actors.get_mut(&actor) else {
            return DeferredTaskResult::Unavailable;
        };
        if queue.deferred.priority != u8::MAX {
            return DeferredTaskResult::Occupied;
        }
        queue.deferred.priority = priority;
        queue.deferred.tag = tag;
        queue.deferred.peer = Some(peer);
        queue.deferred.body = Some(TaskBody::Vm(vm));
        DeferredTaskResult::Stored
    }

    pub fn child_keys(&self) -> Vec<TaskKey> {
        self.actors
            .iter()
            .flat_map(|(&actor, queue)| {
                queue
                    .records
                    .iter()
                    .enumerate()
                    .filter_map(move |(slot, record)| {
                        matches!(record.body, Some(TaskBody::Vm(_))).then_some(TaskKey {
                            actor,
                            slot,
                            generation: record.generation,
                        })
                    })
            })
            .collect()
    }
}

pub(super) enum SchedulerLink {
    Owner(Arc<Mutex<Scheduler>>),
    Task(Weak<Mutex<Scheduler>>),
}

impl SchedulerLink {
    pub fn get(&self) -> Option<Arc<Mutex<Scheduler>>> {
        match self {
            Self::Owner(scheduler) => Some(scheduler.clone()),
            Self::Task(scheduler) => scheduler.upgrade(),
        }
    }
    pub fn is_owner(&self) -> bool {
        matches!(self, Self::Owner(_))
    }
}
