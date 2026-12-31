//! The selectable composition of the routine scheduler.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
use super::{
    RoutineCameraPlugin, RoutineHitPlugin, RoutineLightPlugin, RoutineMotionPlugin,
    RoutineParticlePlugin, RoutineSoundPlugin, RoutineTintPlugin, RoutineWeaponTracePlugin,
};
use super::{SchedulerRuntimePlugin, ScreenStagePlugin};

/// The routine scheduler: [`SchedulerRuntimePlugin`] owns the requests, the clocks and the
/// completion reports, and each other member handles one kind of stage. The wasm build has no
/// action files, so there only the clock and the screen stages run.
///
/// The motion, hit, camera and tint members are required (`RequiredConsumer`): the app does not
/// start without them or a replacement. Any other member can be left out, and then only its own
/// output is missing.
pub struct SchedulerPlugins;

impl PluginGroup for SchedulerPlugins {
    fn build(self) -> PluginGroupBuilder {
        let group = PluginGroupBuilder::start::<Self>()
            .add(SchedulerRuntimePlugin)
            .add(ScreenStagePlugin);
        #[cfg(not(target_arch = "wasm32"))]
        let group = group
            .add(RoutineLightPlugin)
            .add(RoutineWeaponTracePlugin)
            .add(RoutineParticlePlugin)
            .add(RoutineSoundPlugin)
            .add(RoutineMotionPlugin)
            .add(RoutineHitPlugin)
            .add(RoutineCameraPlugin)
            .add(RoutineTintPlugin);
        group
    }
}
