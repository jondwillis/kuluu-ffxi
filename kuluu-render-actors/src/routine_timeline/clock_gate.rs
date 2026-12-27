//! Routines that a clock gate holds ([`ffxi_dat::scheduler::StageKind::ClockGate`]).
//!
//! The entry that reaches the gate stays in [`ActiveSchedulers`](super::ActiveSchedulers) and
//! plays nothing more. Each opening adds one entry, a pass, which runs the stages after the gate
//! once on the normal routine clock
//! (docs/scheduler-0x52-wait-reference-implement-084c-w511-20261225.json).

use ffxi_dat::scheduler::{ClockWindow, TimedStage, CLOCK_TICKS_PER_DAY};
use kuluu_render_core::vana_time::{VanaClock, EARTH_EPOCH_UNIX, EARTH_SECS_PER_VANA_DAY};

use super::control_flow::{Branches, Guard};
use super::{ActiveScheduler, RoutineCall};

/// A stage with the guards that admit it and the index of the action target it acts on.
pub(super) type CompiledStage = (TimedStage, Vec<Guard>, u8);

/// A compiled timeline: the parts of an [`ActiveScheduler`] that come from its routine.
#[derive(Debug, Clone, Default)]
pub(super) struct RoutineBody {
    pub(super) stages: Vec<TimedStage>,
    /// The action target index of each stage.
    pub(super) stage_targets: Vec<u8>,
    pub(super) branches: Branches,
    pub(super) calls: Vec<RoutineCall>,
    pub(super) gates: Vec<HeldPass>,
}

impl RoutineBody {
    /// Puts the compiled stages in timeline order, each with the guards that admit it.
    pub(super) fn with_stages(mut self, mut compiled: Vec<CompiledStage>) -> Self {
        compiled.sort_by_key(|(stage, ..)| stage.frame);
        for (stage, guards, target) in compiled {
            self.stages.push(stage);
            self.branches.stage_guards.push(guards);
            self.stage_targets.push(target);
        }
        self
    }
}

/// The stages behind one clock gate of a running entry.
#[derive(Debug, Clone)]
pub(super) struct HeldPass {
    /// The entry's frame that reaches the gate.
    pub(super) frame: u32,
    pub(super) window: ClockWindow,
    /// The stages an opening starts.
    pub(super) body: RoutineBody,
    /// The clock tick of the next check, `None` before the first one.
    pub(super) next_check: Option<i64>,
}

/// The game clock in ticks since the Vana'diel epoch, the unit of [`ClockWindow`]. It follows a
/// held clock, so a gate waits while an event holds the time of day.
pub(super) fn clock_ticks(clock: &VanaClock) -> i64 {
    let since_epoch = clock.earth_unix_now() - EARTH_EPOCH_UNIX as f64;
    (since_epoch * (CLOCK_TICKS_PER_DAY as f64 / EARTH_SECS_PER_VANA_DAY as f64)) as i64
}

impl ActiveScheduler {
    /// Whether a clock gate holds stages of this routine. Such a routine ends only when it is
    /// stopped.
    pub fn holds_clock_gate(&self) -> bool {
        !self.gates.is_empty()
    }

    /// Checks each gate that this routine has reached and that is due at clock tick `now`, and
    /// returns the passes that start.
    pub(super) fn open_clock_gates(&mut self, now: i64) -> Vec<ActiveScheduler> {
        let frame = self.current_frame();
        let mut opened = Vec::new();
        for gate in &mut self.gates {
            if frame < gate.frame || gate.next_check.is_some_and(|at| now < at) {
                continue;
            }
            let check = gate.window.check(now);
            gate.next_check = Some(now + check.wait);
            if check.opens {
                opened.push(gate.body.clone());
            }
        }
        opened.into_iter().map(|body| self.pass(body)).collect()
    }

    /// A new entry that runs `body` once for the same actor, target and assets. No event waits
    /// on it.
    fn pass(&self, body: RoutineBody) -> Self {
        let RoutineBody {
            stages,
            branches,
            calls,
            gates,
            ..
        } = body;
        Self {
            stages,
            branches,
            calls,
            gates,
            elapsed: 0.0,
            cursor: 0,
            cutscene_motion_actor: None,
            cutscene_motion_key: None,
            done_reported: false,
            loop_start: None,
            ..self.clone()
        }
    }

    /// Runs `edit` on every stage of this routine, the ones behind clock gates included.
    pub fn for_each_stage_mut(&mut self, mut edit: impl FnMut(&mut TimedStage)) {
        self.stages.iter_mut().for_each(&mut edit);
        let mut held: Vec<&mut HeldPass> = self.gates.iter_mut().collect();
        while let Some(gate) = held.pop() {
            gate.body.stages.iter_mut().for_each(&mut edit);
            held.extend(gate.body.gates.iter_mut());
        }
    }
}
