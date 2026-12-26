//! The Background Aspect Ratio level, which Config > Misc. 2 and the title Config both set, and
//! its application to the scene projection.

use bevy::prelude::*;
use kuluu_render::hud::config_page::{
    ConfigControl, ConfigFieldValues, ConfigFieldValuesExt, ConfigPageId, ConfigPageIdExt,
    SliderSpec,
};
use kuluu_render::view_camera::BackgroundAspectRatio;

use super::ConfigStoreRes;
use crate::config_store::BACKGROUND_ASPECT_RATIO;

/// Width over height of the levels 0..5, in the order of the slider's labels.
const LEVEL_RATIOS: [f32; 6] = [
    4.0 / 3.0,
    15.0 / 9.0,
    15.0 / 10.0,
    16.0 / 9.0,
    16.0 / 10.0,
    5.0 / 4.0,
];

/// The Misc. 2 slider of the field, whose labels and initial level both screens show.
fn slider() -> Option<SliderSpec> {
    ConfigPageId::Misc2
        .page()
        .fields()
        .find(|field| field.key == BACKGROUND_ASPECT_RATIO)
        .and_then(|field| match field.control {
            ConfigControl::Slider(slider) => Some(slider),
            _ => None,
        })
}

const TOP_LEVEL: u16 = LEVEL_RATIOS.len() as u16 - 1;

/// The level a slider shows: the chosen one, or the page's initial level.
pub(crate) fn shown_level(chosen: Option<u16>) -> u16 {
    chosen
        .or_else(|| slider().map(|slider| slider.initial))
        .unwrap_or_default()
        .min(TOP_LEVEL)
}

/// The level one Left (`-1`) or Right (`1`) press gives, or `None` at an end.
pub(crate) fn stepped_level(chosen: Option<u16>, direction: i8) -> Option<u16> {
    let shown = shown_level(chosen);
    let next = shown
        .saturating_add_signed(i16::from(direction))
        .min(TOP_LEVEL);
    (next != shown).then_some(next)
}

/// How full the slider is at `level`, in percent.
pub(crate) fn fill_percent(level: u16) -> u8 {
    (level.min(TOP_LEVEL) * 100 / TOP_LEVEL) as u8
}

/// The name the slider draws for `level`.
pub(crate) fn level_label(level: u16) -> &'static str {
    slider()
        .and_then(|slider| slider.level_labels)
        .and_then(|labels| labels.get(usize::from(level)))
        .copied()
        .unwrap_or_default()
}

fn ratio(level: u16) -> f32 {
    LEVEL_RATIOS[usize::from(level.min(TOP_LEVEL))]
}

/// Gives the launcher scene the level chosen before any character is loaded.
pub(super) fn apply_launcher_background_aspect(
    store: Res<ConfigStoreRes>,
    background: Option<ResMut<BackgroundAspectRatio>>,
) {
    let Some(mut background) = background else {
        return;
    };
    let want = BackgroundAspectRatio(store.shared(BACKGROUND_ASPECT_RATIO).map(ratio));
    if *background != want {
        *background = want;
    }
}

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
    let want = BackgroundAspectRatio(
        values
            .is_set(BACKGROUND_ASPECT_RATIO)
            .then(|| ratio(values.get(BACKGROUND_ASPECT_RATIO))),
    );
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

    #[test]
    fn a_press_moves_one_of_six_levels_and_the_ends_clamp() {
        assert_eq!(shown_level(None), 3);
        assert_eq!(level_label(shown_level(None)), "(16:9)");
        assert_eq!(stepped_level(None, -1), Some(2));
        assert_eq!(stepped_level(Some(0), -1), None);
        assert_eq!(stepped_level(Some(5), 1), None);
        assert_eq!(
            (0..=5).map(fill_percent).collect::<Vec<_>>(),
            [0, 20, 40, 60, 80, 100]
        );
    }

    #[test]
    fn the_launcher_scene_takes_the_shared_level() {
        let mut app = App::new();
        app.insert_resource(ConfigStoreRes::new(None))
            .init_resource::<BackgroundAspectRatio>()
            .add_systems(Update, apply_launcher_background_aspect);
        app.update();
        assert_eq!(app.world().resource::<BackgroundAspectRatio>().0, None);
        app.world_mut()
            .resource_mut::<ConfigStoreRes>()
            .set_shared(BACKGROUND_ASPECT_RATIO, 0);
        app.update();
        assert_eq!(
            app.world().resource::<BackgroundAspectRatio>().0,
            Some(4.0 / 3.0)
        );
    }
}
