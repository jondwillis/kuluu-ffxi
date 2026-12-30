//! Per-instance routine tasks for item and spell completion effects.
//!
//! The generic flatten inlines every link at its call frame, so a blocking link (0x3B/0x3C)
//! never holds its caller. An item `main` blocks on the caster's `shit`, which blocks on the
//! global `wash` for 60 units; flattened, the item's own burst starts about a second early.
//! This executor keeps each linked routine as its own task with its own countdown and cursor,
//! following the original task contract recorded in docs/item-use-blocking-observations.json
//! and docs/item-use-routine-clock-observations.json:
//!
//! - A routine update subtracts the delta from its countdown. A record runs when the countdown
//!   is zero or negative at entry; the negative part becomes saved overrun.
//! - Each record charges its outgoing delay before it dispatches. Zero-delay records continue
//!   in the same update without spending overrun. After a positive delay the overrun is
//!   subtracted, and the update continues only while the result is strictly negative.
//! - The 8-byte END record dispatches as a no-op and yields. A later eligible update marks the
//!   routine for disposal, and the update after that destroys it.
//! - A new routine runs one update with the full current delta when it is created. A blocking
//!   link then holds its caller: the caller's countdown and clock stop until that child is
//!   destroyed. Nonblocking children and siblings keep running.
//! - New children run before their creator on later passes, so a child destroyed in a pass
//!   releases a parent that can still update in that pass.
//! - A call after the caller's first update takes one update from the caller's next waits when
//!   the started routine places a generator or a sound, or runs a damage callback, in its first
//!   update (docs/charts/combat-counter-swing-start.md).
//!
//! Item and spell completions select this executor. A spell `main` blocks on the caster's finish
//! routine (`shbk`), which blocks on `wash`, so the spell's own sounds and sparks wait for it.
//! Weapon skill, ability and melee routines keep the flatten.

use std::collections::HashSet;
use std::sync::Arc;

use super::*;

const MAX_TASKS: usize = 256;
const MAX_DEPTH: usize = 32;
const STEP_BUDGET: usize = 4096;
/// Ten minutes of effect clock: a bound for [`RoutineTasks::blocking_hold_frames`], not a timing.
const HOLD_LIMIT_FRAMES: u32 = 60 * 600;
const ROOT_TASK: TaskId = TaskId(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TaskId(u64);

/// The routines reachable from `main`, with random groups already selected for this run.
#[derive(Debug)]
struct Program {
    routines: HashMap<[u8; 4], Vec<TimedStage>>,
    /// The routines whose start costs the caller an update after its first one. The reaction
    /// that a damage callback starts is chosen later, so the callback alone counts.
    charged: HashSet<[u8; 4]>,
}

/// END consumption, disposal marking and destruction happen on separate eligible updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lifecycle {
    Running,
    EndConsumed,
    Dispose,
}

#[derive(Debug, Clone)]
struct Task {
    id: TaskId,
    name: [u8; 4],
    cursor: usize,
    countdown: f32,
    /// The authored frame of the record at `cursor`: the sum of the delays before it.
    frame: u32,
    /// The caller this task holds. Cleared when that caller is destroyed first.
    waiter: Option<TaskId>,
    /// Blocking children that hold this task. The task skips its updates while any remain.
    holds: HashSet<TaskId>,
    ancestry: Vec<[u8; 4]>,
    lifecycle: Lifecycle,
    scope: ProxyScope,
    /// The index of the action target this task acts on.
    target: u8,
}

/// The running task graph of one completion routine instance.
#[derive(Debug, Clone)]
pub struct RoutineTasks {
    program: Arc<Program>,
    /// Update order. A child sits immediately before the task that created it.
    tasks: Vec<Task>,
    next_id: u64,
    failed: bool,
    /// The action's target cursor, which every task of the graph shares.
    cursor: TargetCursor,
}

impl RoutineTasks {
    #[cfg(test)]
    fn from_main(lookup: &RoutineLookup) -> Option<Self> {
        Self::from_root(lookup, *b"main")
    }

    /// Builds the graph from `root`, or `None` when the graph needs a feature this executor does
    /// not model; the caller then keeps the flatten. Control-flow routines are switches the
    /// flatten already handles, and a missing `root` has nothing to run.
    pub fn from_root(lookup: &RoutineLookup, root: [u8; 4]) -> Option<Self> {
        let program = prepare_program(lookup, root)?;
        Some(Self::new(Arc::new(program), root))
    }

    /// How many frames a blocking link to `root` holds its caller, or `None` when `root` does
    /// not resolve in `lookup` or needs a feature this executor does not model.
    ///
    /// The caller dispatches the link in some pass and the child runs its creation update in
    /// that same pass. The child is destroyed in its pass `k`, and the caller updates again in
    /// that pass, so the caller misses `k - 2` updates. Each pass here is one effect-clock unit.
    /// Only `root` holds the caller: its nonblocking children may outlive it. A `root` that is
    /// still alive after `HOLD_LIMIT_FRAMES` counts as that limit.
    pub fn blocking_hold_frames(lookup: &RoutineLookup, root: [u8; 4]) -> Option<u32> {
        let mut tasks = Self::from_root(lookup, root)?;
        let root_task = tasks.tasks[0].id;
        let mut passes = 0u32;
        while tasks.alive(root_task) && passes < HOLD_LIMIT_FRAMES {
            tasks.tick(1.0);
            passes += 1;
        }
        Some(passes.saturating_sub(2))
    }

    fn new(program: Arc<Program>, root: [u8; 4]) -> Self {
        Self {
            program,
            tasks: vec![Task {
                id: ROOT_TASK,
                name: root,
                cursor: 0,
                countdown: 0.0,
                frame: 0,
                waiter: None,
                holds: HashSet::new(),
                ancestry: Vec::new(),
                lifecycle: Lifecycle::Running,
                scope: ProxyScope::default(),
                target: 0,
            }],
            next_id: 1,
            failed: false,
            cursor: TargetCursor::default(),
        }
    }

    /// Runs the graph for an action on the targets of `cursor`.
    pub(super) fn on_targets(mut self, cursor: TargetCursor) -> Self {
        self.cursor = cursor;
        self
    }

    pub(super) fn target_cursor(&self) -> usize {
        self.cursor.at()
    }

    /// True once the root task is destroyed. Tasks that it started without blocking may still run.
    pub fn root_ended(&self) -> bool {
        !self.alive(ROOT_TASK)
    }

    /// True once every task in the graph has been destroyed.
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// Runs one pass over the graph with `frames` effect-clock units and returns the stages
    /// dispatched, in dispatch order, each with the index of the action target it acts on. Links and END records are consumed here, not returned.
    /// A graph that exceeds its cycle or work bound retires every task.
    pub fn tick(&mut self, frames: f32) -> Vec<(TimedStage, u8)> {
        let pass: Vec<_> = self.tasks.iter().map(|task| task.id).collect();
        let mut out = Vec::new();
        let mut budget = STEP_BUDGET;
        for id in pass {
            self.update(id, frames, &mut budget, &mut out);
            if self.failed {
                warn!("item routine task graph exceeded its cycle or work bound; retiring it");
                self.tasks.clear();
                break;
            }
        }
        out
    }

    fn task_mut(&mut self, id: TaskId) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|task| task.id == id)
    }

    fn alive(&self, id: TaskId) -> bool {
        self.tasks.iter().any(|task| task.id == id)
    }

    /// Destruction releases the waiting caller once and detaches children from this task.
    /// Children are not destroyed with their caller.
    fn destroy(&mut self, id: TaskId) {
        let Some(index) = self.tasks.iter().position(|task| task.id == id) else {
            return;
        };
        let removed = self.tasks.remove(index);
        if let Some(parent) = removed.waiter.and_then(|waiter| self.task_mut(waiter)) {
            parent.holds.remove(&id);
        }
        for task in &mut self.tasks {
            if task.waiter == Some(id) {
                task.waiter = None;
            }
        }
    }

    fn stop_named(&mut self, name: &[u8; 4]) {
        let ids: Vec<_> = self
            .tasks
            .iter()
            .filter(|task| task.name == *name)
            .map(|task| task.id)
            .collect();
        for id in ids {
            self.destroy(id);
        }
    }

    /// Creates a child of `caller`, or `None` when the routine does not resolve. An unresolved
    /// link takes the no-child path and holds nothing. Recursion and size bounds fail the graph.
    /// A child that starts on the caller's proxies puts the stage that copies them in `out`.
    fn spawn(
        &mut self,
        caller: TaskId,
        link: &TimedStage,
        out: &mut Vec<(TimedStage, u8)>,
    ) -> Option<TaskId> {
        let name = link.stage.id;
        if !self.program.routines.contains_key(&name) {
            return None;
        }
        let index = self.tasks.iter().position(|task| task.id == caller)?;
        let parent = &self.tasks[index];
        if parent.name == name
            || parent.ancestry.contains(&name)
            || parent.ancestry.len() >= MAX_DEPTH
            || self.tasks.len() >= MAX_TASKS
        {
            self.failed = true;
            return None;
        }
        let mut ancestry = parent.ancestry.clone();
        ancestry.push(parent.name);
        let (scope, inherit) = parent.scope.of_child(&link.stage, self.next_id as u32);
        let target = parent.target;
        if let Some(stage) = inherit {
            out.push((TimedStage { stage, ..*link }, target));
        }
        let id = TaskId(self.next_id);
        self.next_id += 1;
        self.tasks.insert(
            index,
            Task {
                id,
                name,
                cursor: 0,
                countdown: 0.0,
                frame: 0,
                waiter: None,
                holds: HashSet::new(),
                ancestry,
                lifecycle: Lifecycle::Running,
                scope,
                target,
            },
        );
        Some(id)
    }

    /// Moves a task whose cursor is past a [`StageKind::TargetLoopNext`] back to the start of its
    /// target block for the next target. Returns false when the task leaves the block.
    fn repeat_target_block(&mut self, id: TaskId) -> bool {
        let program = Arc::clone(&self.program);
        let Some(index) = self.tasks.iter().position(|task| task.id == id) else {
            return false;
        };
        let task = &mut self.tasks[index];
        let next = task.cursor - 1;
        let stages = &program.routines[&task.name];
        let label = stages[..next]
            .iter()
            .rposition(|t| t.stage.kind == StageKind::TargetLoopLabel);
        let Some(target) = self.cursor.advance() else {
            return false;
        };
        task.target = target;
        task.cursor = label.map_or(0, |label| label + 1);
        // The step back returns the delay of the block's end and charges the label's again.
        let label_delay = label.map_or(0, |label| stages[label].stage.delay_frames);
        task.countdown += f32::from(label_delay) - f32::from(stages[next].stage.delay_frames);
        let label_frames = label.map_or(0, |label| stages[label].stage.delay_u32());
        task.frame = (task.frame + label_frames).saturating_sub(stages[next].stage.delay_u32());
        true
    }

    fn update(
        &mut self,
        id: TaskId,
        frames: f32,
        budget: &mut usize,
        out: &mut Vec<(TimedStage, u8)>,
    ) {
        let Some(task) = self.task_mut(id) else {
            return;
        };
        if !task.holds.is_empty() {
            return;
        }
        if task.lifecycle == Lifecycle::Dispose {
            self.destroy(id);
            return;
        }
        task.countdown -= frames;
        if task.countdown > 0.0 {
            return;
        }
        if task.lifecycle == Lifecycle::EndConsumed {
            task.countdown = 0.0;
            task.lifecycle = Lifecycle::Dispose;
            return;
        }
        let mut overrun = -task.countdown;
        task.countdown = 0.0;
        loop {
            if *budget == 0 {
                self.failed = true;
                return;
            }
            *budget -= 1;
            let program = Arc::clone(&self.program);
            let Some(task) = self.task_mut(id) else {
                return;
            };
            let Some(mut record) = program
                .routines
                .get(&task.name)
                .and_then(|stages| stages.get(task.cursor))
                .copied()
            else {
                // A routine without an END record ends like one.
                task.lifecycle = Lifecycle::EndConsumed;
                return;
            };
            task.cursor += 1;
            task.scope.stamp(&mut record.stage);
            task.countdown += f32::from(record.stage.delay_frames);
            // The flatten's bound for a routine's first update, so the frame rate does not move it.
            let after_first_update = task.frame > CALL_BIRTH_TICKS;
            task.frame += record.stage.delay_u32();
            let target = task.target;
            if is_end_record(&record) {
                task.lifecycle = Lifecycle::EndConsumed;
                return;
            }
            match record.stage.kind {
                StageKind::SubRoutine | StageKind::BlockingSubRoutine => {
                    if let Some(child) = self.spawn(id, &record, out) {
                        self.update(child, frames, budget, out);
                        if after_first_update
                            && record.stage.kind == StageKind::SubRoutine
                            && CALL_START_OPCODES.contains(&record.stage.raw_type)
                            && program.charged.contains(&record.stage.id)
                        {
                            if let Some(task) = self.task_mut(id) {
                                task.countdown -= UPDATE_TICKS as f32;
                            }
                        }
                        if record.stage.kind == StageKind::BlockingSubRoutine
                            && self.alive(child)
                            && self.alive(id)
                        {
                            if let Some(task) = self.task_mut(child) {
                                task.waiter = Some(id);
                            }
                            if let Some(task) = self.task_mut(id) {
                                task.holds.insert(child);
                            }
                            return;
                        }
                    }
                }
                StageKind::StopRoutine | StageKind::StopLinkedRoutine => {
                    self.stop_named(&record.stage.id);
                    out.push((record, target));
                }
                StageKind::TargetLoopNext if self.repeat_target_block(id) => {}
                _ => out.push((record, target)),
            }
            if self.failed {
                return;
            }
            let Some(task) = self.task_mut(id) else {
                return;
            };
            if task.countdown > 0.0 {
                task.countdown -= overrun;
                if task.countdown >= 0.0 {
                    return;
                }
                overrun = -task.countdown;
                task.countdown = 0.0;
            }
        }
    }
}

/// The observed END is an 8-byte opcode-0 record with zero delay and duration.
fn is_end_record(record: &TimedStage) -> bool {
    record.stage.kind == StageKind::Unknown
        && record.stage.raw_type == 0
        && record.stage.stage_words == 2
        && record.stage.delay_frames == 0
        && record.stage.duration_frames == 0
}

fn prepare_program(lookup: &RoutineLookup, root: [u8; 4]) -> Option<Program> {
    let mut routines = HashMap::new();
    let mut pending = vec![root];
    while let Some(name) = pending.pop() {
        if routines.contains_key(&name) {
            continue;
        }
        let Some(routine) = lookup.get(&name) else {
            continue;
        };
        if routine.has_control_flow() || routines.len() >= MAX_TASKS {
            return None;
        }
        let stages: Vec<_> = selected_stages(routine).copied().collect();
        pending.extend(
            stages
                .iter()
                .filter(|stage| {
                    matches!(
                        stage.stage.kind,
                        StageKind::SubRoutine | StageKind::BlockingSubRoutine
                    )
                })
                .map(|stage| stage.stage.id),
        );
        routines.insert(name, stages);
    }
    let charged = routines
        .keys()
        .filter(|name| creates_in_first_update(lookup, name, 0, true))
        .copied()
        .collect();
    routines
        .contains_key(&root)
        .then_some(Program { routines, charged })
}

#[cfg(test)]
#[path = "routine_tasks_tests.rs"]
mod tests;
