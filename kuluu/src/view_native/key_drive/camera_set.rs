//! Typed chase-camera request of the key-drive adapter.

/// Typed chase-camera request. Harness only: normal input never produces it.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraSet {
    pitch: Option<f32>,
    yaw: Option<f32>,
    distance: Option<f32>,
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
        let any = set.pitch.is_some() || set.yaw.is_some() || set.distance.is_some();
        (any && finite(set.pitch) && finite(set.yaw) && finite(set.distance)).then_some(set)
    }

    pub(super) fn apply(self, chase: &mut kuluu_render::ChaseCamera) {
        use kuluu_render::ChaseCamera;
        if let Some(pitch) = self.pitch {
            chase.pitch = pitch.clamp(ChaseCamera::PITCH_MIN, ChaseCamera::PITCH_MAX);
        }
        if let Some(yaw) = self.yaw {
            chase.yaw = yaw;
        }
        if let Some(distance) = self.distance {
            chase.distance = distance.clamp(ChaseCamera::DIST_MIN, ChaseCamera::DIST_MAX);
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
    fn camera_request_clamps_pitch_and_reads_back() {
        use kuluu_render::ChaseCamera;
        let mut chase = ChaseCamera::default();
        let yaw = chase.yaw;
        CameraSet {
            pitch: Some(9.0),
            yaw: None,
            distance: None,
        }
        .apply(&mut chase);
        assert_eq!((chase.pitch, chase.yaw), (ChaseCamera::PITCH_MAX, yaw));
        CameraSet {
            pitch: Some(-9.0),
            yaw: Some(1.25),
            distance: None,
        }
        .apply(&mut chase);
        assert_eq!((chase.pitch, chase.yaw), (ChaseCamera::PITCH_MIN, 1.25));
        CameraSet {
            pitch: Some(0.2),
            yaw: None,
            distance: None,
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
