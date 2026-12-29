//! Owners of the systems that apply graphics settings in every composition. The
//! camera builder seeds the camera's components; these plugins keep its
//! anti-aliasing, tone mapping, far plane and depth prepass current. The levers
//! that the reference does not draw are [`super::enhanced`]'s plugins, which
//! order against these systems and can each be left out.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
use super::settings::apply_camera_prepass_system;
use super::settings::{
    apply_anti_aliasing_system, apply_cascade_config_system, apply_fullscreen_system,
    apply_projection_system, apply_shadow_map_size_system, apply_tonemapping_system,
    apply_ui_scale_system, apply_vsync_system, init_msaa_caps_system, FullscreenOverride,
    GraphicsSettings, MsaaCaps,
};

/// The stages in which a settings change reaches the renderer, in this order.
/// The camera is rebuilt before an effect writes to it, and it copies the
/// projection that the display stage has already set.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum GraphicsApplySystems {
    Lighting,
    Display,
    CameraRebuild,
    CameraEffects,
}

fn configure_apply_order(app: &mut App) {
    app.configure_sets(
        Update,
        (
            GraphicsApplySystems::Lighting,
            GraphicsApplySystems::Display,
            GraphicsApplySystems::CameraRebuild,
            GraphicsApplySystems::CameraEffects,
        )
            .chain(),
    );
}

/// The settings-application plugins that every composition needs, whether or
/// not [`super::enhanced::EnhancedGraphicsPlugins`] is part of it.
pub struct GraphicsPlugins;

impl PluginGroup for GraphicsPlugins {
    fn build(self) -> PluginGroupBuilder {
        let group = PluginGroupBuilder::start::<Self>()
            .add(ShadowSettingsPlugin)
            .add(DisplaySettingsPlugin)
            .add(AntiAliasingPlugin)
            .add(CameraTonemappingPlugin);
        #[cfg(not(target_arch = "wasm32"))]
        let group = group
            .add(CameraPrepassPlugin)
            .add(super::render_scale::RenderScalePlugin);
        group
    }
}

/// Sun and moon shadow-map size and cascades.
pub struct ShadowSettingsPlugin;

impl Plugin for ShadowSettingsPlugin {
    fn build(&self, app: &mut App) {
        configure_apply_order(app);
        app.add_systems(
            Update,
            (apply_shadow_map_size_system, apply_cascade_config_system)
                .chain()
                .in_set(GraphicsApplySystems::Lighting)
                .run_if(resource_changed::<GraphicsSettings>),
        );
    }
}

/// The window's vsync and fullscreen mode, the camera's far plane and the UI scale.
pub struct DisplaySettingsPlugin;

impl Plugin for DisplaySettingsPlugin {
    fn build(&self, app: &mut App) {
        configure_apply_order(app);
        app.init_resource::<FullscreenOverride>()
            .add_systems(
                Update,
                (
                    apply_projection_system,
                    apply_vsync_system,
                    apply_fullscreen_system,
                )
                    .chain()
                    .in_set(GraphicsApplySystems::Display)
                    .run_if(resource_changed::<GraphicsSettings>),
            )
            .add_systems(Update, apply_ui_scale_system);
    }
}

/// The operator camera's MSAA or TAA, and its rebuild when that choice, DLSS or
/// volumetric fog changes.
pub struct AntiAliasingPlugin;

impl Plugin for AntiAliasingPlugin {
    fn build(&self, app: &mut App) {
        configure_apply_order(app);
        app.init_resource::<MsaaCaps>()
            .add_systems(PreStartup, init_msaa_caps_system)
            .add_systems(
                Update,
                apply_anti_aliasing_system
                    .in_set(GraphicsApplySystems::CameraRebuild)
                    .run_if(resource_changed::<GraphicsSettings>),
            );
    }
}

/// The operator camera's tone mapping.
pub struct CameraTonemappingPlugin;

impl Plugin for CameraTonemappingPlugin {
    fn build(&self, app: &mut App) {
        configure_apply_order(app);
        app.add_systems(
            Update,
            apply_tonemapping_system
                .in_set(GraphicsApplySystems::CameraEffects)
                .run_if(resource_changed::<GraphicsSettings>),
        );
    }
}

/// The operator camera's depth prepass, shared by every effect that reads scene
/// depth. It runs every frame, so a rebuilt camera gets the prepass back.
#[cfg(not(target_arch = "wasm32"))]
pub struct CameraPrepassPlugin;

#[cfg(not(target_arch = "wasm32"))]
impl Plugin for CameraPrepassPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            apply_camera_prepass_system.after(apply_anti_aliasing_system),
        );
    }
}
