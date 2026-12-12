//! The `sun_screen` read-only query: where the sun disc projects on screen, read from state.
//!
//! The reading projects the sun direction through the zone view camera with the same rule as the
//! lens-flare pass, so it holds where the sky white-clips and a pixel read cannot find the disc.
//! It reports geometry only. Whether world geometry occludes the sun is decided on the GPU and is
//! not part of this reading.
//!
//! `box_px` is the flare visibility box around that position, as `[left, top, right, bottom]` in
//! the same pixels. It uses the pass's sizing rule (`lens_flare::sun_box_half_px`); the box
//! extends off screen when the sun is near an edge.

use bevy::prelude::*;
use kuluu_render::lens_flare::sun_box_half_px;
use kuluu_render::sun_moon::{VanaSky, SKY_RADIUS};

/// The zone view camera's projection inputs for one reading.
pub(super) struct View<'a> {
    pub camera: &'a Camera,
    pub transform: &'a GlobalTransform,
}

/// The sun's position in physical target pixels (y down), or `None` when it is behind the eye.
/// The world point sits at the sky radius, as the flare pass places it.
fn project(view: &View, direction: Vec3, target: Vec2) -> Option<Vec2> {
    let eye = view.transform.translation();
    let world = eye + direction * SKY_RADIUS;
    let clip =
        view.camera.clip_from_view() * view.transform.to_matrix().inverse() * world.extend(1.0);
    (clip.w > 0.0).then(|| {
        let ndc = clip.truncate().truncate() / clip.w;
        Vec2::new(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5) * target
    })
}

pub(super) fn reading(controls: &super::HostControlRequests) -> serde_json::Value {
    let view = controls
        .zone_camera
        .iter()
        .next()
        .map(|(camera, transform)| View { camera, transform });
    response(controls.sky.as_deref(), view)
}

pub(super) fn response(sky: Option<&VanaSky>, view: Option<View>) -> serde_json::Value {
    let (Some(sky), Some(view)) = (sky, view) else {
        return serde_json::json!({"query": "sun_screen", "status": "resources_unavailable"});
    };
    let Some(target) = view.camera.physical_target_size() else {
        return serde_json::json!({"query": "sun_screen", "status": "resources_unavailable"});
    };
    let target = target.as_vec2();
    let px = project(&view, sky.sun_direction, target);
    let on_screen =
        px.is_some_and(|p| p.x >= 0.0 && p.y >= 0.0 && p.x <= target.x && p.y <= target.y);
    let half = sun_box_half_px(target);
    let box_px = px.map(|p| [p.x - half.x, p.y - half.y, p.x + half.x, p.y + half.y]);
    serde_json::json!({
        "query": "sun_screen",
        "status": "ok",
        "hour": sky.hour,
        "sun_altitude": sky.sun_altitude,
        "sun_above_horizon": sky.sun_altitude > 0.0,
        "sun_direction": sky.sun_direction.to_array(),
        "target_size_px": target.to_array(),
        "screen_px": px.map(|p| p.to_array()),
        "box_px": box_px,
        "in_front": px.is_some(),
        "on_screen": on_screen,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::{KeyMsg, StateQuery};

    fn camera_looking_down_negative_z() -> (Camera, GlobalTransform) {
        let mut camera = Camera::default();
        camera.computed.clip_from_view = bevy::math::proj::perspective(1.0, 16.0 / 9.0, 0.1, 100.0);
        (camera, GlobalTransform::default())
    }

    #[test]
    fn query_parses_without_extra_fields() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"sun_screen"}"#),
            Some(KeyMsg::Query(StateQuery::SunScreen))
        ));
        assert!(KeyMsg::from_json_line(r#"{"query":"sun_screen","id":"x"}"#).is_none());
    }

    #[test]
    fn missing_resources_report_unavailable() {
        assert_eq!(response(None, None)["status"], "resources_unavailable");
    }

    #[test]
    fn straight_ahead_projects_to_the_centre_and_behind_has_no_position() {
        let (camera, transform) = camera_looking_down_negative_z();
        let view = View {
            camera: &camera,
            transform: &transform,
        };
        let target = Vec2::new(1280.0, 720.0);
        let centre = project(&view, Vec3::NEG_Z, target).unwrap();
        assert!((centre - target * 0.5).length() < 0.01);
        assert!(project(&view, Vec3::Z, target).is_none());
        let right = project(&view, Vec3::new(0.2, 0.0, -1.0).normalize(), target).unwrap();
        assert!(right.x > centre.x && (right.y - centre.y).abs() < 0.01);
    }

    #[test]
    fn box_scales_with_the_target_height_only() {
        let half = |w: f32, h: f32| sun_box_half_px(Vec2::new(w, h));
        assert_eq!(half(1280.0, 720.0), Vec2::new(40.0, 22.5));
        let wide = half(1024.0, 768.0);
        assert!((wide - Vec2::new(42.666_668, 24.0)).length() < 1e-4);
    }
}
