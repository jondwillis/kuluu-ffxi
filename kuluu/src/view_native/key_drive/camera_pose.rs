//! Harness camera pose override: aim the chase camera beyond the rig's own limits.
//!
//! The chase rig keeps the eye inside a distance band and above the ground, so a trial cannot frame
//! a high or distant scene element through `camera`. While a pose is set, [`apply_camera_pose`]
//! places the operator camera after the collision resolver, orbiting the player's anchor at the
//! requested yaw, pitch and radial distance. A clear request returns the camera to the resolver,
//! which keeps tracking the player meanwhile, so control resumes without a jump.

use bevy::prelude::*;
use kuluu_render::camera::third_person_anchor_y;
use kuluu_render::components::IsSelf;
use kuluu_render::scene::BakedActor;
use kuluu_render::{CameraMode, ChaseCamera, OperatorCamera};

/// Keeps `look_at` away from the vertical, where its up vector degenerates.
const PITCH_LIMIT: f32 = std::f32::consts::FRAC_PI_2 - 0.01;
/// Radial distance bounds in yalms. The lower bound keeps the eye off the anchor itself.
const DISTANCE_MIN: f32 = 0.1;
const DISTANCE_MAX: f32 = 200.0;

/// The pose requested by the harness. `None` leaves the camera to the normal rig.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct CameraPoseOverride(pub Option<CameraPose>);

/// Orbit about the player's anchor: yaw and pitch in radians, distance radial in yalms. Yaw and pitch
/// use the chase rig's convention, so a value read from `world_input` replays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraPose {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

/// One `camera_pose` request. A set keeps the fields it omits from the standing pose, or from the
/// chase rig when none stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CameraPoseRequest {
    Set {
        yaw: Option<f32>,
        pitch: Option<f32>,
        distance: Option<f32>,
    },
    Clear,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PoseBody {
    yaw: Option<f32>,
    pitch: Option<f32>,
    distance: Option<f32>,
    #[serde(default)]
    clear: bool,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PoseLine {
    camera_pose: PoseBody,
}

impl CameraPoseRequest {
    pub(super) fn parse(line: &str) -> Option<Self> {
        let body = serde_json::from_str::<PoseLine>(line.trim())
            .ok()?
            .camera_pose;
        let fields = [body.yaw, body.pitch, body.distance];
        if body.clear {
            return fields.iter().all(Option::is_none).then_some(Self::Clear);
        }
        let finite = fields.iter().flatten().all(|v| v.is_finite());
        (finite && fields.iter().any(Option::is_some)).then_some(Self::Set {
            yaw: body.yaw,
            pitch: body.pitch,
            distance: body.distance,
        })
    }

    pub(super) fn apply(self, state: &mut CameraPoseOverride, chase: Option<&ChaseCamera>) {
        match self {
            Self::Clear => state.0 = None,
            Self::Set {
                yaw,
                pitch,
                distance,
            } => {
                let base = state.0.or_else(|| {
                    chase.map(|chase| CameraPose {
                        yaw: chase.yaw,
                        pitch: chase.pitch,
                        distance: chase.orbit_radius(),
                    })
                });
                let Some(base) = base else { return };
                state.0 = Some(CameraPose {
                    yaw: yaw.unwrap_or(base.yaw),
                    pitch: pitch.unwrap_or(base.pitch).clamp(-PITCH_LIMIT, PITCH_LIMIT),
                    distance: distance
                        .unwrap_or(base.distance)
                        .clamp(DISTANCE_MIN, DISTANCE_MAX),
                });
            }
        }
    }
}

impl CameraPose {
    /// Eye position and look point for an anchor.
    pub fn eye_and_look(self, anchor: Vec3) -> (Vec3, Vec3) {
        let boom = Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        );
        (anchor + boom * self.distance, anchor)
    }
}

/// The `world_input` camera field: the standing pose, or null when the rig has control.
pub(super) fn pose_json(state: Option<&CameraPoseOverride>) -> serde_json::Value {
    match state.and_then(|state| state.0) {
        Some(pose) => serde_json::json!({
            "yaw": pose.yaw, "pitch": pose.pitch, "distance": pose.distance,
        }),
        None => serde_json::Value::Null,
    }
}

/// Runs after `resolve_camera`, so its write wins the frame. Only the chase view is overridden.
pub fn apply_camera_pose(
    state: Res<CameraPoseOverride>,
    mode: Res<CameraMode>,
    cutscene: Res<kuluu_render::cutscene::CutsceneMode>,
    self_q: Query<(&Transform, Option<&BakedActor>), (With<IsSelf>, Without<OperatorCamera>)>,
    mut cam_q: Query<&mut Transform, (With<OperatorCamera>, Without<IsSelf>)>,
) {
    let Some(pose) = state.0 else { return };
    if !matches!(*mode, CameraMode::Chase) || cutscene.camera_locked {
        return;
    }
    let (Ok((self_t, baked)), Ok(mut cam_t)) = (self_q.single(), cam_q.single_mut()) else {
        return;
    };
    let anchor = self_t.translation + Vec3::Y * third_person_anchor_y(baked);
    let (eye, look) = pose.eye_and_look(anchor);
    cam_t.translation = eye;
    cam_t.look_at(look, Vec3::Y);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(line: &str) -> Option<CameraPoseRequest> {
        match super::super::KeyMsg::from_json_line(line) {
            Some(super::super::KeyMsg::CameraPose(request)) => Some(request),
            _ => None,
        }
    }

    #[test]
    fn parses_strictly() {
        assert!(request(r#"{"camera_pose":{"yaw":1,"pitch":0.9,"distance":12}}"#).is_some());
        assert_eq!(
            request(r#"{"camera_pose":{"clear":true}}"#),
            Some(CameraPoseRequest::Clear)
        );
        for bad in [
            r#"{"camera_pose":{}}"#,
            r#"{"camera_pose":{"clear":true,"yaw":1}}"#,
            r#"{"camera_pose":{"pitch":1e40}}"#,
            r#"{"camera_pose":{"roll":1}}"#,
            r#"{"camera_pose":{"yaw":"x"}}"#,
            r#"{"camera_pose":{"yaw":1},"key":"A"}"#,
        ] {
            assert!(request(bad).is_none(), "{bad} must be rejected");
        }
    }

    #[test]
    fn set_goes_past_the_rig_limits_and_clear_returns_control() {
        let chase = ChaseCamera::default();
        let mut state = CameraPoseOverride::default();
        request(r#"{"camera_pose":{"pitch":1.2,"distance":30}}"#)
            .unwrap()
            .apply(&mut state, Some(&chase));
        let pose = state.0.expect("pose set");
        assert_eq!(
            (pose.pitch, pose.distance, pose.yaw),
            (1.2, 30.0, chase.yaw)
        );
        assert!(pose.distance > ChaseCamera::DIST_MAX);
        // A later set keeps the fields it omits.
        request(r#"{"camera_pose":{"yaw":0.5}}"#)
            .unwrap()
            .apply(&mut state, Some(&chase));
        assert_eq!(
            state.0.map(|p| (p.yaw, p.pitch, p.distance)),
            Some((0.5, 1.2, 30.0))
        );
        assert_eq!(pose_json(Some(&state))["distance"], 30.0f32);
        CameraPoseRequest::Clear.apply(&mut state, Some(&chase));
        assert_eq!(state.0, None);
        assert!(pose_json(Some(&state)).is_null());
    }

    #[test]
    fn pose_places_the_eye_on_the_orbit() {
        let pose = CameraPose {
            yaw: 0.0,
            pitch: 0.0,
            distance: 10.0,
        };
        let (eye, look) = pose.eye_and_look(Vec3::new(1.0, 2.0, 3.0));
        assert!((eye - Vec3::new(1.0, 2.0, 13.0)).length() < 1e-5);
        assert_eq!(look, Vec3::new(1.0, 2.0, 3.0));
        let up = CameraPose {
            pitch: std::f32::consts::FRAC_PI_4,
            ..pose
        };
        assert!(up.eye_and_look(Vec3::ZERO).0.y > 7.0);
    }

    #[test]
    fn system_overrides_only_while_set() {
        let mut app = App::new();
        app.init_resource::<CameraPoseOverride>()
            .init_resource::<CameraMode>()
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .add_systems(Update, apply_camera_pose);
        app.world_mut().spawn((IsSelf, Transform::default()));
        let cam = app
            .world_mut()
            .spawn((OperatorCamera, Transform::from_xyz(5.0, 5.0, 5.0)))
            .id();
        let eye = |app: &App| app.world().get::<Transform>(cam).unwrap().translation;
        app.update();
        assert_eq!(eye(&app), Vec3::splat(5.0));
        app.world_mut().resource_mut::<CameraPoseOverride>().0 = Some(CameraPose {
            yaw: 0.0,
            pitch: 1.0,
            distance: 20.0,
        });
        app.update();
        assert!(eye(&app).y > 10.0);
        app.world_mut().resource_mut::<CameraPoseOverride>().0 = None;
        app.world_mut()
            .get_mut::<Transform>(cam)
            .unwrap()
            .translation = Vec3::splat(5.0);
        app.update();
        assert_eq!(eye(&app), Vec3::splat(5.0));
    }
}
