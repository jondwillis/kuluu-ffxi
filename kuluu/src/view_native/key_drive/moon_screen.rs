//! The `moon_screen` read-only query: where the moon projects on screen, read from state.
//!
//! The direction is `VanaSky::moon_direction`, the one the disc and the Moon-attached generators
//! use. The projection is the `sun_screen` rule through the zone view camera. It reports geometry
//! only: occlusion by the world is not part of this reading. `disc_shown` is the hand-authored
//! disc's visibility; `dat_moon_active` is true while the zone's own celestial generators stand in
//! for that disc.

use bevy::prelude::*;
use kuluu_render::sun_moon::{DatCelestials, VanaSky};

use super::sun_screen::{project, View};

pub(super) fn reading(controls: &super::HostControlRequests) -> serde_json::Value {
    let view = controls
        .zone_camera
        .iter()
        .next()
        .map(|(camera, transform)| View { camera, transform });
    let disc_shown = controls
        .moon_discs
        .iter()
        .any(|visibility| *visibility != Visibility::Hidden);
    response(
        controls.sky.as_deref(),
        view,
        disc_shown,
        controls.dat_celestials.as_deref(),
    )
}

pub(super) fn response(
    sky: Option<&VanaSky>,
    view: Option<View>,
    disc_shown: bool,
    dat: Option<&DatCelestials>,
) -> serde_json::Value {
    let unavailable =
        || serde_json::json!({"query": "moon_screen", "status": "resources_unavailable"});
    let (Some(sky), Some(view), Some(dat)) = (sky, view, dat) else {
        return unavailable();
    };
    let Some(target) = view.camera.physical_target_size() else {
        return unavailable();
    };
    let target = target.as_vec2();
    let direction = sky.moon_direction();
    let px = project(&view, direction, target);
    let on_screen =
        px.is_some_and(|p| p.x >= 0.0 && p.y >= 0.0 && p.x <= target.x && p.y <= target.y);
    let focal_px = view.camera.clip_from_view().y_axis.y * target.y / 2.0;
    serde_json::json!({
        "query": "moon_screen",
        "status": "ok",
        "hour": sky.hour,
        "moon_altitude": sky.moon_altitude,
        "elevation_deg": direction.y.clamp(-1.0, 1.0).asin().to_degrees(),
        "moon_direction": direction.to_array(),
        "target_size_px": target.to_array(),
        "focal_px": focal_px,
        "screen_px": px.map(|p| p.to_array()),
        "in_front": px.is_some(),
        "on_screen": on_screen,
        "disc_shown": disc_shown,
        "dat_moon_active": dat.active,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};
    use bevy::camera::RenderTargetInfo;

    fn camera_looking_down_negative_z() -> (Camera, GlobalTransform) {
        let mut camera = Camera::default();
        camera.computed.clip_from_view = bevy::math::proj::perspective(1.0, 16.0 / 9.0, 0.1, 100.0);
        camera.computed.target_info = Some(RenderTargetInfo {
            physical_size: UVec2::new(1280, 720),
            scale_factor: 1.0,
        });
        (camera, GlobalTransform::default())
    }

    fn reading_toward(sun_direction: Vec3) -> serde_json::Value {
        let (camera, transform) = camera_looking_down_negative_z();
        let sky = VanaSky {
            sun_direction,
            ..default()
        };
        let view = View {
            camera: &camera,
            transform: &transform,
        };
        response(
            Some(&sky),
            Some(view),
            true,
            Some(&DatCelestials::default()),
        )
    }

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"moon_screen"}"#),
            Some(KeyMsg::Query(StateQuery::MoonScreen))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"moon_screen","id":"x"}"#).is_none());
    }

    #[test]
    fn missing_resources_report_unavailable() {
        let reply = response(None, None, false, None);
        assert_eq!(reply["status"], "resources_unavailable");
    }

    #[test]
    fn a_camera_facing_the_moon_reads_the_viewport_centre_opposite_the_sun() {
        let reply = reading_toward(Vec3::Z);
        assert_eq!(reply["moon_direction"], serde_json::json!([0.0, 0.0, -1.0]));
        for (axis, centre) in [(0, 640.0), (1, 360.0)] {
            assert!((reply["screen_px"][axis].as_f64().unwrap() - centre).abs() < 0.01);
        }
        assert_eq!(reply["on_screen"], true);
        assert_eq!(reply["disc_shown"], true);
        assert_eq!(reply["dat_moon_active"], false);
        // A 1.0 rad vertical field of view at 720 rows.
        let focal = 360.0 / 0.5_f64.tan();
        assert!((reply["focal_px"].as_f64().unwrap() - focal).abs() < 0.01);
    }

    #[test]
    fn a_moon_behind_the_eye_has_no_position() {
        let reply = reading_toward(Vec3::NEG_Z);
        assert!(reply["screen_px"].is_null());
        assert_eq!(reply["in_front"], false);
        assert_eq!(reply["on_screen"], false);
    }
}
