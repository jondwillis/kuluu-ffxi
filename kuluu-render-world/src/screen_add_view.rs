//! Draws [`ScreenAdd`]: a fullscreen pass that adds the colour to the finished scene in
//! display encoding, as the reference does
//! (docs/event-screen-add-encoding-paired-implement-b978-w24-20261222.json).
//!
//! The pass runs in the processed-frame chain, over the scene and nameplates and under the
//! screen fade and the HUD. The session-scoped state is [`ScreenAdd`], which the cutscene
//! control owner clears at every event exit.

use bevy::asset::embedded_asset;
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::ecs::{schedule::ScheduleConfigs, system::BoxedSystem};
use bevy::prelude::*;
use bevy::render::{extract_component::ExtractComponent, render_resource::ShaderType, RenderApp};
use bevy::shader::ShaderRef;

use crate::camera::OperatorCamera;
use crate::cutscene::{CutsceneSet, ScreenAdd};
use kuluu_render_core::processed_frame_order::{
    configure_processed_frame_order, ProcessedFramePass,
};

/// The fullscreen pass on the scene camera. The sync system adds it only while
/// [`ScreenAdd`] is not clear.
#[derive(Component, ExtractComponent, Clone, Copy, Debug, Default, ShaderType, PartialEq)]
#[extract_app(RenderApp)]
pub struct ScreenAddPass {
    color: Vec4,
}

impl ScreenAddPass {
    /// The display-space colour added, red first.
    pub fn color(&self) -> [f32; 3] {
        [self.color.x, self.color.y, self.color.z]
    }
}

impl FullscreenMaterial for ScreenAddPass {
    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_world/screen_add.wesl".into()
    }

    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(ProcessedFramePass::ScreenAdd)
    }
}

fn sync_screen_add(
    add: Res<ScreenAdd>,
    mut commands: Commands,
    cameras: Query<(Entity, Option<&ScreenAddPass>), With<OperatorCamera>>,
) {
    let wanted = (!add.is_clear()).then(|| {
        let [r, g, b] = add.color();
        ScreenAddPass {
            color: Vec4::new(r, g, b, 0.0),
        }
    });
    for (camera, current) in &cameras {
        match (wanted, current) {
            (Some(pass), Some(current)) if *current == pass => {}
            (Some(pass), _) => {
                commands.entity(camera).insert(pass);
            }
            (None, Some(_)) => {
                commands.entity(camera).remove::<ScreenAddPass>();
            }
            (None, None) => {}
        }
    }
}

/// Presents [`ScreenAdd`]. Reads the colour; never drives it.
pub struct ScreenAddPresentationPlugin;

impl Plugin for ScreenAddPresentationPlugin {
    fn build(&self, app: &mut App) {
        if app.get_sub_app(RenderApp).is_none() {
            return;
        }
        embedded_asset!(app, "screen_add.wesl");
        app.add_plugins(FullscreenMaterialPlugin::<ScreenAddPass>::default());
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            configure_processed_frame_order(render_app);
        }
        app.add_systems(Update, sync_screen_add.in_set(CutsceneSet::Presentation));
    }
}
