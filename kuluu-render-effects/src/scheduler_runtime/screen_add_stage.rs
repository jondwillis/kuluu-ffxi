//! Stage 0x72: the scheduler runtime reports each additive screen colour stage it fires.
//!
//! Any routine can fire one: an event cue's routine (`who1`/`whi1`), a zone scene routine
//! (`sn01`/`hikd`), a nested hand-off. Each fired stage becomes one
//! [`ScreenAddStage`], which [`crate::cutscene_control::apply_screen_add_stages`] applies.

use bevy::prelude::*;

use super::SchedulerStageEvent;
use crate::cutscene_control::ScreenAddStage;

/// Writes one [`ScreenAddStage`] for each stage 0x72 that a routine fired.
pub fn emit_screen_add_stages(
    mut stages: MessageReader<SchedulerStageEvent>,
    mut out: MessageWriter<ScreenAddStage>,
) {
    for ev in stages.read() {
        if let Some(stage) = ScreenAddStage::of(ev.scheduler, &ev.stage) {
            out.write(stage);
        }
    }
}
