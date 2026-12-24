//! Stage 0x72: the scheduler runtime reports each additive screen colour stage it fires.
//!
//! Any routine can fire one: an event cue's routine (`who1`/`whi1`), a zone scene routine
//! (`sn01`/`hikd`), a nested hand-off. Each fired stage becomes one
//! [`ScreenAddStage`], which [`crate::cutscene_control::apply_screen_add_stages`] applies.
//!
//! Stage 0x0F takes the same route: each fired stage becomes one [`ScreenFadeStage`], which
//! [`crate::cutscene_control::apply_screen_fade_stages`] applies.

use bevy::prelude::*;

use kuluu_render_core::schedule_sets::CutsceneSet;

use super::{tick_active_schedulers, SchedulerStageEvent};
use crate::cutscene_control::{ScreenAddStage, ScreenFadeStage};

/// Reports the screen colour stages of this frame before event control reads them. A stage
/// that arrived a frame late could follow the clear of an event exit and leave its colour on.
pub struct ScreenStagePlugin;

impl Plugin for ScreenStagePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SchedulerStageEvent>()
            .add_message::<ScreenAddStage>()
            .add_message::<ScreenFadeStage>()
            .add_systems(
                Update,
                (emit_screen_add_stages, emit_screen_fade_stages)
                    .after(tick_active_schedulers)
                    .before(CutsceneSet::Control),
            );
    }
}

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

/// Writes one [`ScreenFadeStage`] for each stage 0x0F that a routine fired.
pub fn emit_screen_fade_stages(
    mut stages: MessageReader<SchedulerStageEvent>,
    mut out: MessageWriter<ScreenFadeStage>,
) {
    for ev in stages.read() {
        if let Some(stage) = ScreenFadeStage::of(ev.scheduler, &ev.stage) {
            out.write(stage);
        }
    }
}
