//! The selectable composition of the routine scheduler.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

use super::{SchedulerRuntimePlugin, ScreenStagePlugin};

/// The routine scheduler: [`SchedulerRuntimePlugin`] owns the requests, the clocks and the
/// completion reports, and each other member handles one kind of stage. The wasm build has no
/// action files, so there only the clock and the screen stages run.
pub struct SchedulerPlugins;

impl PluginGroup for SchedulerPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(SchedulerRuntimePlugin)
            .add(ScreenStagePlugin)
    }
}
