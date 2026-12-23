//! Applies the Config > Misc. 2 Background Aspect Ratio level to the scene projection.

use bevy::prelude::*;
use kuluu_render::hud::config_page::ConfigFieldValuesExt;
use kuluu_render::hud::config_page::{ConfigFieldValues, ConfigKey};
use kuluu_render::view_camera::BackgroundAspectRatio;

const BACKGROUND_ASPECT_RATIO: ConfigKey = ConfigKey::new("background_aspect_ratio");

/// Width over height of the levels 0..5, in the order of the slider's labels.
const LEVEL_RATIOS: [f32; 6] = [
    4.0 / 3.0,
    15.0 / 9.0,
    15.0 / 10.0,
    16.0 / 9.0,
    16.0 / 10.0,
    5.0 / 4.0,
];

/// Writes the chosen level before the camera matrices. A level nothing has chosen leaves the
/// scene following the window, so an untouched client is not stretched in a window of another
/// shape. Without the renderer's resource the field has no effect.
pub(super) fn apply_background_aspect(
    values: Res<ConfigFieldValues>,
    background: Option<ResMut<BackgroundAspectRatio>>,
) {
    let Some(mut background) = background else {
        return;
    };
    let want = BackgroundAspectRatio(values.is_set(BACKGROUND_ASPECT_RATIO).then(|| {
        let level = usize::from(values.get(BACKGROUND_ASPECT_RATIO));
        LEVEL_RATIOS[level.min(LEVEL_RATIOS.len() - 1)]
    }));
    if *background != want {
        *background = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene_aspect_at(level: Option<u16>, window: f32) -> f32 {
        let mut app = App::new();
        app.init_resource::<ConfigFieldValues>()
            .init_resource::<BackgroundAspectRatio>()
            .add_systems(Update, apply_background_aspect);
        if let Some(level) = level {
            app.world_mut()
                .resource_mut::<ConfigFieldValues>()
                .set(BACKGROUND_ASPECT_RATIO, level);
        }
        app.update();
        app.world()
            .resource::<BackgroundAspectRatio>()
            .scene_aspect(window)
    }

    #[test]
    fn a_chosen_level_replaces_the_window_shape() {
        assert_eq!(scene_aspect_at(None, 2.0), 2.0);
        assert_eq!(scene_aspect_at(Some(0), 2.0), 4.0 / 3.0);
        assert_eq!(scene_aspect_at(Some(5), 2.0), 1.25);
    }
}
