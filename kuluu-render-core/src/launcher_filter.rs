use bevy::asset::embedded_asset;
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::ecs::{schedule::ScheduleConfigs, system::BoxedSystem};
use bevy::prelude::*;
use bevy::render::{extract_component::ExtractComponent, render_resource::ShaderType, RenderApp};
use bevy::shader::ShaderRef;

use crate::processed_frame_order::{configure_processed_frame_order, ProcessedFramePass};

#[derive(Component, ExtractComponent, Clone, Copy, Default, ShaderType, PartialEq)]
#[extract_app(RenderApp)]
pub struct LauncherFilter {
    roster: u32,
}

impl LauncherFilter {
    pub fn for_roster(roster: bool) -> Self {
        Self {
            roster: u32::from(roster),
        }
    }
}

impl FullscreenMaterial for LauncherFilter {
    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_core/launcher_filter.wesl".into()
    }

    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(ProcessedFramePass::LauncherFilter)
    }
}

pub struct LauncherFilterPlugin;

impl Plugin for LauncherFilterPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "launcher_filter.wesl");
        app.add_plugins(FullscreenMaterialPlugin::<LauncherFilter>::default());
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            configure_processed_frame_order(render_app);
        }
    }
}
