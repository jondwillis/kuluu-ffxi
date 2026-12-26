//! Typed chase-camera request of the key-drive adapter.

/// Typed chase-camera request. Harness only: normal input never produces it.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraSet {
    pitch: Option<f32>,
    yaw: Option<f32>,
    distance: Option<f32>,
    /// Third-person view focal, clamped to the zoom band. A paired trial sets
    /// it to the reference's restored per-character zoom.
    focal: Option<f32>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CameraLine {
    camera: CameraSet,
}

impl CameraSet {
    pub(super) fn parse(line: &str) -> Option<Self> {
        let set = serde_json::from_str::<CameraLine>(line.trim()).ok()?.camera;
        let finite = |v: Option<f32>| v.is_none_or(f32::is_finite);
        let fields = [set.pitch, set.yaw, set.distance, set.focal];
        let any = fields.iter().any(Option::is_some);
        (any && fields.into_iter().all(finite)).then_some(set)
    }

    pub(super) fn apply(self, chase: &mut kuluu_render::ChaseCamera) {
        use kuluu_render::ChaseCamera;
        if let Some(pitch) = self.pitch {
            chase.pitch = pitch.clamp(ChaseCamera::PITCH_MIN, ChaseCamera::PITCH_MAX);
            chase.seat_pose = true;
        }
        if let Some(yaw) = self.yaw {
            chase.yaw = yaw;
        }
        if let Some(distance) = self.distance {
            chase.distance = distance.clamp(ChaseCamera::DIST_MIN, ChaseCamera::DIST_MAX);
        }
    }

    pub(super) fn apply_to(
        self,
        chase: Option<&mut kuluu_render::ChaseCamera>,
        fov: Option<&mut kuluu_render::ViewFov>,
    ) {
        if let Some(chase) = chase {
            self.apply(chase);
        }
        if let Some(fov) = fov {
            self.apply_focal(fov);
        }
    }

    pub(super) fn apply_focal(self, fov: &mut kuluu_render::ViewFov) {
        use kuluu_render::ViewFov;
        if let Some(focal) = self.focal {
            fov.focal_length = focal.clamp(ViewFov::MIN_FOCAL, ViewFov::MAX_FOCAL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_request_parses_strictly() {
        let set = |line| match super::super::KeyMsg::from_json_line(line) {
            Some(super::super::KeyMsg::Camera(set)) => Some(set),
            _ => None,
        };
        let both = set(r#"{"camera":{"pitch":0.2,"yaw":-1.5}}"#).expect("both fields");
        assert_eq!((both.pitch, both.yaw), (Some(0.2), Some(-1.5)));
        let pitch = set(r#"{"camera":{"pitch":0.1}}"#).expect("pitch only");
        assert_eq!((pitch.pitch, pitch.yaw), (Some(0.1), None));
        let yaw = set(r#"{"camera":{"yaw":2}}"#).expect("yaw only");
        assert_eq!((yaw.pitch, yaw.yaw), (None, Some(2.0)));
        for bad in [
            r#"{"camera":{}}"#,
            r#"{"camera":null}"#,
            r#"{"camera":{"pitch":"up"}}"#,
            r#"{"camera":{"pitch":1e40}}"#,
            r#"{"camera":{"roll":0.1}}"#,
            r#"{"camera":{"distance":1e40}}"#,
            r#"{"camera":{"distance":"far"}}"#,
            r#"{"camera":{"pitch":0.1},"key":"Enter"}"#,
            r#"{"camera":{"focal":"wide"}}"#,
            r#"{"camera":{"focal":1e40}}"#,
        ] {
            assert!(set(bad).is_none(), "{bad} must be rejected");
        }
    }

    #[test]
    fn camera_request_sets_and_clamps_distance() {
        use kuluu_render::ChaseCamera;
        let set = |line| match super::super::KeyMsg::from_json_line(line) {
            Some(super::super::KeyMsg::Camera(set)) => Some(set),
            _ => None,
        };
        let mut chase = ChaseCamera::default();
        let (pitch, yaw) = (chase.pitch, chase.yaw);
        set(r#"{"camera":{"distance":4.5}}"#)
            .expect("distance alone")
            .apply(&mut chase);
        assert_eq!((chase.distance, chase.pitch, chase.yaw), (4.5, pitch, yaw));
        set(r#"{"camera":{"distance":99}}"#)
            .unwrap()
            .apply(&mut chase);
        assert_eq!(chase.distance, ChaseCamera::DIST_MAX);
        set(r#"{"camera":{"distance":-1,"yaw":0.5}}"#)
            .unwrap()
            .apply(&mut chase);
        assert_eq!((chase.distance, chase.yaw), (ChaseCamera::DIST_MIN, 0.5));
    }

    #[test]
    fn a_pitch_request_asks_the_camera_to_seat_on_it() {
        use kuluu_render::ChaseCamera;
        let set = |line| match super::super::KeyMsg::from_json_line(line) {
            Some(super::super::KeyMsg::Camera(set)) => set,
            _ => panic!("{line} must parse"),
        };
        let mut chase = ChaseCamera::default();
        set(r#"{"camera":{"yaw":1}}"#).apply(&mut chase);
        assert!(!chase.seat_pose, "a turn swings the rig it has");
        set(r#"{"camera":{"pitch":0.15}}"#).apply(&mut chase);
        assert!(chase.seat_pose);
    }

    /// A paired trial matches Kuluu's zoom to the reference's restored focal
    /// (`docs/zone-in-focal-rule-observations-20261222.json`); the request
    /// keeps the reference zoom band.
    #[test]
    fn camera_request_sets_and_clamps_focal() {
        use kuluu_render::{ChaseCamera, ViewFov};
        let set = |line| match super::super::KeyMsg::from_json_line(line) {
            Some(super::super::KeyMsg::Camera(set)) => set,
            _ => panic!("{line} must parse"),
        };
        let mut fov = ViewFov::default();
        let mut chase = ChaseCamera::default();
        let distance = chase.distance;
        let only_focal = set(r#"{"camera":{"focal":242}}"#);
        only_focal.apply(&mut chase);
        only_focal.apply_focal(&mut fov);
        assert_eq!((fov.focal_length, chase.distance), (242.0, distance));
        set(r#"{"camera":{"focal":5000}}"#).apply_focal(&mut fov);
        assert_eq!(fov.focal_length, ViewFov::MAX_FOCAL);
        set(r#"{"camera":{"focal":10}}"#).apply_focal(&mut fov);
        assert_eq!(fov.focal_length, ViewFov::MIN_FOCAL);
        set(r#"{"camera":{"yaw":1}}"#).apply_focal(&mut fov);
        assert_eq!(fov.focal_length, ViewFov::MIN_FOCAL);
    }

    #[test]
    fn camera_request_clamps_pitch_and_reads_back() {
        use kuluu_render::ChaseCamera;
        let mut chase = ChaseCamera::default();
        let yaw = chase.yaw;
        CameraSet {
            pitch: Some(9.0),
            yaw: None,
            distance: None,
            focal: None,
        }
        .apply(&mut chase);
        assert_eq!((chase.pitch, chase.yaw), (ChaseCamera::PITCH_MAX, yaw));
        CameraSet {
            pitch: Some(-9.0),
            yaw: Some(1.25),
            distance: None,
            focal: None,
        }
        .apply(&mut chase);
        assert_eq!((chase.pitch, chase.yaw), (ChaseCamera::PITCH_MIN, 1.25));
        CameraSet {
            pitch: Some(0.2),
            yaw: None,
            distance: None,
            focal: None,
        }
        .apply(&mut chase);
        assert_eq!((chase.pitch, chase.yaw), (0.2, 1.25));

        let reading = super::super::CameraReading {
            chase_yaw: Some(chase.yaw),
            chase_pitch: Some(chase.pitch),
            chase_distance: None,
            rotation: bevy::math::Quat::IDENTITY,
            translation: bevy::math::Vec3::ZERO,
        };
        let json = super::super::camera_json(reading);
        assert_eq!(json["chase_pitch"], 0.2f32);
        assert_eq!(json["chase_yaw"], 1.25f32);
    }
}
