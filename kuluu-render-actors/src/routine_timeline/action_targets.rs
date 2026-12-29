//! The further targets of an area action, and the further results of an action on one target.
//!
//! The reference starts one routine for an action, whatever its target count. The routine's
//! target blocks (stages 0x31 to 0x32) run once per target, in packet order, and each pass makes
//! that target the target of the routine. Every routine that a pass starts keeps the target of
//! its pass (docs/action-target-loop-implement-d433-w204-20261227.json).
//!
//! Several results on one target count as entries of their own: the block runs once per result, on
//! the same target (docs/action-result-loop-implement-d433-w218-20261227.json).

use bevy::prelude::*;
use ffxi_dat::scheduler::{StageKind, TimedStage};

use super::{ActionResultFields, ActiveScheduler, ActiveSchedulers};

/// The delays and durations of a routine whose action has several entries, against the authored
/// ones. FFXiMain.dll 30261102_0 sets it at VA 0x10056CB5, for a swing round of several hits too
/// ([`crate::melee_swing::follow_up_swing`]).
const AREA_TIME_SCALE: f32 = 0.7;

/// One target of an action with its first result, or one of several results on one target.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ActionTargetEntry {
    /// `None` for a target that is not in the scene.
    pub entity: Option<Entity>,
    pub result: ActionResultFields,
}

/// The action's target cursor. All routines of one action share it, so a block that ran through
/// every target leaves none for a block that comes later.
#[derive(Clone, Debug, Default)]
pub(super) struct TargetCursor {
    /// Whether each target is in the scene. Empty for an action on one target.
    loaded: Vec<bool>,
    at: usize,
}

impl TargetCursor {
    /// Steps to the next target. `None` ends the block: the targets are done, or the next one is
    /// not in the scene. The targets after a missing one get no pass either.
    pub(super) fn advance(&mut self) -> Option<u8> {
        self.at = (self.at + 1).min(self.loaded.len());
        (*self.loaded.get(self.at)?).then_some(self.at as u8)
    }

    pub(super) fn at(&self) -> usize {
        self.at
    }
}

/// The targets of an area action and which stages of its routine act on which. Empty for an
/// action on one target, whose routine reads [`ActiveScheduler::target`].
#[derive(Clone, Debug, Default)]
pub struct ActionTargets {
    entries: Vec<ActionTargetEntry>,
    /// The target index of each stage in [`ActiveScheduler::stages`].
    pub(super) of_stage: Vec<u8>,
    /// The frames at which the cursor stepped, with its new position.
    pub(super) steps: Vec<(u32, usize)>,
}

impl ActionTargets {
    /// The entries in packet order. One entry or none is not an area action.
    pub fn new(entries: Vec<ActionTargetEntry>) -> Self {
        Self {
            entries: if entries.len() > 1 {
                entries
            } else {
                Vec::new()
            },
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn cursor(&self) -> TargetCursor {
        TargetCursor {
            loaded: self.entries.iter().map(|e| e.entity.is_some()).collect(),
            at: 0,
        }
    }

    fn of(&self, slot: usize) -> Option<Entity> {
        let index = self.of_stage.get(slot).copied().unwrap_or(0);
        self.entries.get(usize::from(index))?.entity
    }

    /// Each loaded target once, however many results it has.
    pub fn distinct(&self) -> impl Iterator<Item = Entity> + '_ {
        let entity = |i: usize| self.entries[i].entity;
        (0..self.entries.len())
            .filter(move |&i| (0..i).all(|earlier| entity(earlier) != entity(i)))
            .filter_map(entity)
    }

    /// The result that the routine reads with the cursor at `at`. A cursor past the last target
    /// reads the last one.
    fn result(&self, at: usize) -> Option<ActionResultFields> {
        let entry = self.entries.get(at).or_else(|| self.entries.last())?;
        Some(entry.result)
    }
}

impl ActiveScheduler {
    /// Runs the routine at the area action clock ([`AREA_TIME_SCALE`]).
    pub fn at_area_speed(self) -> Self {
        self.at_speed(1.0 / AREA_TIME_SCALE)
    }

    /// Every actor this routine acts on: each loaded target of an area action, else its target.
    pub fn all_targets(&self) -> impl Iterator<Item = Entity> + '_ {
        let single = self.target.filter(|_| self.targets.is_empty());
        single.into_iter().chain(self.targets.distinct())
    }

    /// The target of the stage at `slot`.
    pub(super) fn stage_target(&self, slot: usize) -> Option<Entity> {
        if self.targets.is_empty() {
            self.target
        } else {
            self.targets.of(slot)
        }
    }

    /// `timed` as its consumers see it. They time a stage on their own clocks, so an area action
    /// shortens the duration here. A Motion stage follows [`ActiveSchedulers::routine_speed`].
    pub(super) fn sent_stage(&self, mut timed: TimedStage) -> TimedStage {
        if !self.targets.is_empty() && self.speed != 1.0 && timed.stage.kind != StageKind::Motion {
            let duration = f32::from(timed.stage.duration_frames);
            timed.stage.duration_frames = (duration / self.speed).round() as i16;
        }
        timed
    }

    /// The result fields the routine reads now.
    pub(super) fn current_result(&self) -> ActionResultFields {
        let at = match &self.tasks {
            Some(tasks) => tasks.target_cursor(),
            None => {
                let frame = self.current_frame();
                let passed = self.targets.steps.iter().rev().find(|(at, _)| *at <= frame);
                passed.map_or(0, |(_, cursor)| *cursor)
            }
        };
        self.targets.result(at).unwrap_or(self.action_result)
    }
}

impl ActiveSchedulers {
    /// Whether routine instance `instance` acts on several targets or results.
    pub fn is_area_action(&self, instance: u64) -> bool {
        self.routines
            .iter()
            .any(|r| r.instance == instance && !r.targets.is_empty())
    }
}

#[cfg(test)]
#[path = "action_targets_tests.rs"]
mod tests;
