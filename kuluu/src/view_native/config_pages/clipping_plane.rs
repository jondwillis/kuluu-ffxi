//! Applies the Config > Misc. 2 Clipping Plane position to the renderer's
//! world and actor draw-distance owners.

use bevy::prelude::*;
use kuluu_render::dat_mzb::ClippingPlane;
use kuluu_render::hud::config_page::{ConfigFieldValues, ConfigKey};
use kuluu_render::hud::config_page::{ConfigFieldValuesExt, ConfigKeyExt};

pub(in crate::view_native) const CLIPPING_PLANE: ConfigKey = ConfigKey::new("clipping_plane");

/// The position to show. Settings saved before the field had 26 positions can
/// hold up to 100; they show the last position.
pub(super) fn shown(stored: Option<u16>) -> u16 {
    stored
        .unwrap_or_else(|| CLIPPING_PLANE.initial())
        .min(ClippingPlane::MAX_POSITION)
}

/// Writes the committed position before the draw-distance owner resolves.
/// Without the renderer's resource the field has no effect.
pub(super) fn apply_clipping_plane(
    values: Res<ConfigFieldValues>,
    clipping: Option<ResMut<ClippingPlane>>,
) {
    let Some(mut clipping) = clipping else {
        return;
    };
    let want = ClippingPlane::from_position(values.get(CLIPPING_PLANE));
    if *clipping != want {
        *clipping = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app_at(position: Option<u16>) -> App {
        let mut app = App::new();
        app.init_resource::<ConfigFieldValues>()
            .init_resource::<ClippingPlane>()
            .add_systems(Update, apply_clipping_plane);
        if let Some(p) = position {
            app.world_mut()
                .resource_mut::<ConfigFieldValues>()
                .set(CLIPPING_PLANE, p);
        }
        app.update();
        app
    }

    #[test]
    fn field_opens_on_the_last_of_26_positions() {
        assert_eq!(CLIPPING_PLANE.initial(), 25);
        assert_eq!(shown(None), 25);
        assert_eq!(shown(Some(100)), 25);
        assert_eq!(shown(Some(7)), 7);
    }

    #[test]
    fn default_leaves_the_retail_scales() {
        let app = app_at(None);
        assert_eq!(
            *app.world().resource::<ClippingPlane>(),
            ClippingPlane::default()
        );
    }

    #[test]
    fn committed_position_drives_both_scales() {
        let mut app = app_at(Some(0));
        let c = *app.world().resource::<ClippingPlane>();
        assert_eq!((c.world, c.actors), (0.5, 0.5));
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(CLIPPING_PLANE, 25);
        app.update();
        assert_eq!(
            *app.world().resource::<ClippingPlane>(),
            ClippingPlane::default()
        );
    }

    #[test]
    fn character_models_position_leaves_both_scales_alone() {
        let models = ConfigKey::new("character_models");
        let mut app = app_at(Some(12));
        let want = *app.world().resource::<ClippingPlane>();
        for position in [25, 37, 50] {
            app.world_mut()
                .resource_mut::<ConfigFieldValues>()
                .set(models, position);
            app.update();
            assert_eq!(*app.world().resource::<ClippingPlane>(), want);
        }
        assert_eq!((want.world, want.actors), (0.74, 0.74));
    }

    #[test]
    fn omitted_renderer_resource_is_not_created() {
        let mut app = App::new();
        app.init_resource::<ConfigFieldValues>()
            .add_systems(Update, apply_clipping_plane);
        app.update();
        assert!(app.world().get_resource::<ClippingPlane>().is_none());
    }
}
