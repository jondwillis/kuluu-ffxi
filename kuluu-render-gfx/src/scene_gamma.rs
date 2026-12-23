//! Config > Gameplay Gamma R, G and B: a per-channel display-space gain on
//! the 3D scene.
//!
//! The reference keeps opaque interface pixels unchanged. At night it scales
//! the scene's displayed channels by about 0.78 at level 0, 1.0 at level 50
//! and 1.12 at level 100; in daylight the gain is weaker, about 0.92 to 1.06
//! (docs/config-gamma-curve-survey-w49-20261219.json). The curve below matches
//! the recorded observations and the reference's night frames. The gain is the
//! same across scene brightness, so the pass converts the tonemapped linear
//! frame to display sRGB, multiplies each channel, and converts back. The
//! interface passes draw after the processed-frame chain.

use bevy::asset::embedded_asset;
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::ecs::{schedule::ScheduleConfigs, system::BoxedSystem};
use bevy::prelude::*;
use bevy::render::{extract_component::ExtractComponent, render_resource::ShaderType, RenderApp};
use bevy::shader::ShaderRef;

use kuluu_render_core::processed_frame_order::{
    configure_processed_frame_order, ProcessedFramePass,
};
use kuluu_render_core::view_camera::OperatorCamera;

/// The slider level that leaves the scene unchanged.
pub const NEUTRAL_LEVEL: u16 = 50;

/// The largest slider level.
pub const MAX_LEVEL: u16 = 100;

/// The coefficients of the gain curve `1 + GAIN_SLOPE x - GAIN_BEND x^2`, for `x` from -1 at
/// level 0 to 1 at level 100. They fit the reference's night frames at levels 0, 50 and 100
/// (docs/config-gamma-curve-survey-w49-20261219.json), the only levels measured at night.
const GAIN_SLOPE: f32 = 0.17;
const GAIN_BEND: f32 = 0.05;

/// The display-space gain for one channel at a slider level, relative to
/// level 50.
pub fn channel_gain(level: u16) -> f32 {
    let x = (level.min(MAX_LEVEL) as f32 - NEUTRAL_LEVEL as f32) / NEUTRAL_LEVEL as f32;
    1.0 + GAIN_SLOPE * x - GAIN_BEND * x * x
}

/// The Config > Gameplay Gamma R, G and B slider levels, each 0 to 100.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneGamma {
    pub red: u16,
    pub green: u16,
    pub blue: u16,
}

impl Default for SceneGamma {
    fn default() -> Self {
        Self {
            red: NEUTRAL_LEVEL,
            green: NEUTRAL_LEVEL,
            blue: NEUTRAL_LEVEL,
        }
    }
}

impl SceneGamma {
    /// Whether every channel is at the neutral level.
    pub fn is_neutral(&self) -> bool {
        *self == Self::default()
    }

    /// The display-space gain of each channel, red first.
    pub fn gains(&self) -> [f32; 3] {
        [
            channel_gain(self.red),
            channel_gain(self.green),
            channel_gain(self.blue),
        ]
    }
}

/// The fullscreen pass on the scene camera. The sync system adds it only
/// while [`SceneGamma`] is not neutral.
#[derive(Component, ExtractComponent, Clone, Copy, Debug, ShaderType, PartialEq)]
#[extract_app(RenderApp)]
pub struct SceneGammaPass {
    gains: Vec4,
}

impl SceneGammaPass {
    pub fn from_gamma(gamma: SceneGamma) -> Self {
        let [red, green, blue] = gamma.gains();
        Self {
            gains: Vec4::new(red, green, blue, 1.0),
        }
    }

    /// The pass gains, red, green and blue.
    pub fn gains(&self) -> [f32; 3] {
        [self.gains.x, self.gains.y, self.gains.z]
    }
}

impl Default for SceneGammaPass {
    fn default() -> Self {
        Self { gains: Vec4::ONE }
    }
}

impl FullscreenMaterial for SceneGammaPass {
    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_gfx/scene_gamma.wesl".into()
    }

    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(ProcessedFramePass::SceneGamma)
    }
}

pub struct SceneGammaPlugin;

impl Plugin for SceneGammaPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "scene_gamma.wesl");
        app.add_plugins(FullscreenMaterialPlugin::<SceneGammaPass>::default());
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            configure_processed_frame_order(render_app);
        }
        app.add_systems(Update, sync_scene_gamma);
    }
}

/// Keeps the scene camera's pass in step with the resource. A neutral gamma
/// removes the pass, so the scene renders unchanged.
fn sync_scene_gamma(
    gamma: Option<Res<SceneGamma>>,
    mut commands: Commands,
    cameras: Query<(Entity, Option<&SceneGammaPass>), With<OperatorCamera>>,
) {
    let wanted = gamma
        .filter(|gamma| !gamma.is_neutral())
        .map(|gamma| SceneGammaPass::from_gamma(*gamma));
    for (camera, current) in &cameras {
        match (wanted, current) {
            (Some(pass), Some(current)) if *current == pass => {}
            (Some(pass), _) => {
                commands.entity(camera).insert(pass);
            }
            (None, Some(_)) => {
                commands.entity(camera).remove::<SceneGammaPass>();
            }
            (None, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headless(plugin: bool) -> App {
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        if plugin {
            app.add_plugins(SceneGammaPlugin);
        }
        app
    }

    #[test]
    fn a_fresh_character_has_a_neutral_gamma() {
        let gamma = SceneGamma::default();
        assert_eq!(
            gamma,
            SceneGamma {
                red: 50,
                green: 50,
                blue: 50
            }
        );
        assert!(gamma.is_neutral());
        assert_eq!(gamma.gains(), [1.0, 1.0, 1.0]);
    }

    #[test]
    fn the_curve_matches_the_reference_levels() {
        // The mean night gains of docs/config-gamma-curve-survey-w49-20261219.json.
        let measured = [(0, 0.785), (50, 1.0), (100, 1.115)];
        for (level, want) in measured {
            let got = channel_gain(level);
            assert!(
                (got - want).abs() < 0.006,
                "level {level}: {got} against {want}"
            );
        }
        assert_eq!(channel_gain(50), 1.0);
        for level in 0..MAX_LEVEL {
            assert!(
                channel_gain(level) < channel_gain(level + 1),
                "level {level}"
            );
        }
        assert!((channel_gain(0) - channel_gain(100)).abs() > 0.1);
        assert_eq!(channel_gain(500), channel_gain(100));
    }

    #[test]
    fn each_channel_takes_its_own_level() {
        let gamma = SceneGamma {
            red: 0,
            green: 50,
            blue: 100,
        };
        let gains = gamma.gains();
        assert_eq!(gains[0], channel_gain(0));
        assert_eq!(gains[1], 1.0);
        assert_eq!(gains[2], channel_gain(100));
        assert!(!gamma.is_neutral());
    }

    #[test]
    fn the_pass_follows_the_resource_on_the_scene_camera() {
        let mut app = headless(true);
        let camera = app.world_mut().spawn(OperatorCamera).id();
        app.update();
        assert!(app.world().get::<SceneGammaPass>(camera).is_none());
        let edited = SceneGamma {
            red: 0,
            green: 70,
            blue: 100,
        };
        app.insert_resource(edited);
        app.update();
        let pass = *app.world().get::<SceneGammaPass>(camera).unwrap();
        assert_eq!(pass.gains(), edited.gains());
        app.insert_resource(SceneGamma::default());
        app.update();
        assert!(app.world().get::<SceneGammaPass>(camera).is_none());
    }

    /// Without the plugin the resource has no consumer, so the camera keeps
    /// its plain scene render whatever the slider levels are.
    #[test]
    fn omitting_the_plugin_leaves_the_scene_unchanged() {
        let mut app = headless(false);
        let camera = app.world_mut().spawn(OperatorCamera).id();
        app.insert_resource(SceneGamma {
            red: 0,
            green: 0,
            blue: 100,
        });
        app.update();
        assert!(app.world().get::<SceneGammaPass>(camera).is_none());
    }
}
