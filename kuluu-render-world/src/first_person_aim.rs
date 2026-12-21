use bevy::prelude::*;

use crate::camera::{
    first_person_default_pitch, first_person_eye, CameraMode, CameraStepSmoothing,
    CameraTransition, ChaseCamera, OperatorCamera,
};
use kuluu_render_actors::scene::StandingCameraLocator;
use kuluu_render_core::components::IsSelf;

const STEP: f32 = 1.0 / 30.0;
const GLANCE_LIMIT: Vec2 = Vec2::new(1.8849, 1.413675);
const LOOK_RETAIN: f32 = 0.765625;
const LOOK_STOP_DISTANCE: f32 = 0.01;

/// Normalized glance inputs. Positive X looks left; positive Y looks up.
/// Each producer replaces its channel, including zero when its gesture ends.
/// `edge` is the screen-edge panning axis: its X turns the view at the chase
/// camera orbit rate, and its Y is ignored because first-person top and bottom
/// edges do nothing.
#[derive(Resource, Default)]
pub struct FirstPersonAimInput {
    pub keyboard_pad: Vec2,
    pub pointer: Vec2,
    pub edge: Vec2,
}

/// The target provider supplies a world-space aim point independently of smoothing.
#[derive(Resource, Default)]
pub struct FirstPersonAimTarget(pub Option<Vec3>);

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FirstPersonAimSet;

/// Owns first-person viewing angles while the settled player camera is active.
/// Camera placement and mode transitions retain their existing transform owners.
pub struct FirstPersonAimPlugin;

impl Plugin for FirstPersonAimPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FirstPersonAimInput>()
            .init_resource::<FirstPersonAimTarget>()
            .init_resource::<FirstPersonAimState>()
            .add_systems(
                Update,
                update_aim
                    .in_set(FirstPersonAimSet)
                    .after(crate::mouse::mouse_camera_system)
                    .after(crate::camera::camera_transition_system)
                    .before(crate::camera::firstperson_camera_system)
                    .before(crate::camera::chase_camera_system),
            );
    }
}

#[derive(Resource, Default)]
struct FirstPersonAimState {
    owner: Option<(Entity, Option<u16>, u64)>,
    model: AimModel,
    pending: f32,
}

#[derive(Default)]
struct AimModel {
    glance: Vec2,
    point: Option<Vec3>,
}

impl AimModel {
    fn step(&mut self, eye: Vec3, forward: Vec3, axes: Vec2, target: Option<Vec3>) -> Vec3 {
        let desired = if let Some(target) = target {
            target
        } else {
            self.glance +=
                (axes.clamp(Vec2::NEG_ONE, Vec2::ONE) * GLANCE_LIMIT - self.glance) * 0.25;
            let heading = Quat::from_rotation_y(self.glance.x) * forward;
            let pitch = first_person_default_pitch() + self.glance.y;
            let direction = heading * pitch.cos() + Vec3::Y * pitch.sin();
            eye + direction * 5.0_f32.hypot(0.25)
        };
        let point = self.point.get_or_insert(desired);
        if point.distance(desired) > LOOK_STOP_DISTANCE {
            *point = desired + (*point - desired) * LOOK_RETAIN;
        }
        (*point - eye).normalize_or_zero()
    }
}

#[allow(clippy::too_many_arguments)]
fn update_aim(
    time: Res<Time>,
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    mode: Res<CameraMode>,
    cutscene: Res<crate::cutscene::CutsceneMode>,
    transition: Option<Res<CameraTransition>>,
    step: Res<CameraStepSmoothing>,
    mut input: ResMut<FirstPersonAimInput>,
    target: Res<FirstPersonAimTarget>,
    mut state: ResMut<FirstPersonAimState>,
    mut chase: ResMut<ChaseCamera>,
    actors: Query<
        (Entity, &Transform, Option<&StandingCameraLocator>),
        (With<IsSelf>, Without<OperatorCamera>),
    >,
    cameras: Query<(), With<OperatorCamera>>,
) {
    let actor = actors.single().ok();
    if *mode != CameraMode::FirstPerson
        || cutscene.camera_locked
        || cameras.is_empty()
        || transition.is_some_and(|transition| transition.active)
        || actor.is_none()
    {
        *state = FirstPersonAimState::default();
        *input = FirstPersonAimInput::default();
        return;
    }
    let (entity, body, locator) = actor.unwrap();
    let eye = first_person_eye(body, locator, step.offset);
    let forward = (body.rotation * Vec3::X).with_y(0.0).normalize_or_zero();
    let owner = (
        entity,
        scene.as_ref().and_then(|scene| scene.snapshot.zone_id),
        scene
            .as_ref()
            .map_or(0, |scene| scene.snapshot.zone_generation),
    );
    if state.owner != Some(owner) {
        *state = FirstPersonAimState {
            owner: Some(owner),
            ..default()
        };
        let current = Vec3::new(
            -chase.yaw.sin() * chase.pitch.cos(),
            chase.pitch.sin(),
            -chase.yaw.cos() * chase.pitch.cos(),
        );
        state.model.point = Some(eye + current * 5.0_f32.hypot(0.25));
    }
    state.pending += time.delta_secs().min(0.25);
    while state.pending + f32::EPSILON >= STEP {
        state.pending -= STEP;
        let direction = if input.edge.x != 0.0 {
            // Edge panning turns continuously at the chase orbit rate, and the
            // aim point follows so the view does not snap back while held.
            let turn = Quat::from_rotation_y(
                input.edge.x * crate::mouse::CAMERA_ORBIT_RATE_RAD_PER_SEC * STEP,
            );
            let current = state.model.point.unwrap_or_else(|| {
                let look = Vec3::new(
                    -chase.yaw.sin() * chase.pitch.cos(),
                    chase.pitch.sin(),
                    -chase.yaw.cos() * chase.pitch.cos(),
                );
                eye + look * 5.0_f32.hypot(0.25)
            });
            let next = eye + turn * (current - eye);
            state.model.point = Some(next);
            (next - eye).normalize_or_zero()
        } else {
            state
                .model
                .step(eye, forward, input.keyboard_pad + input.pointer, target.0)
        };
        if direction != Vec3::ZERO {
            chase.yaw = (-direction.x).atan2(-direction.z);
            chase.pitch = direction.y.clamp(-1.0, 1.0).asin();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_aim_matches_recorded_axis_trajectories() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("testdata/first_person_aim_axes.json")).unwrap();
        for case in cases.as_array().unwrap() {
            let vector = |value: &serde_json::Value| {
                Vec3::new(
                    value[0].as_f64().unwrap() as f32,
                    value[1].as_f64().unwrap() as f32,
                    value[2].as_f64().unwrap() as f32,
                )
            };
            let eye = vector(&case["eye"]);
            let heading = case["body_heading"].as_f64().unwrap() as f32;
            let forward = Vec3::new(heading.cos(), 0.0, heading.sin());
            let axes = Vec2::new(
                case["axis"][0].as_f64().unwrap() as f32,
                case["axis"][1].as_f64().unwrap() as f32,
            );
            let samples = case["samples"].as_array().unwrap();
            let mut model = AimModel {
                point: Some(eye + vector(&samples[0]["forward"]) * 5.0_f32.hypot(0.25)),
                ..default()
            };
            for sample in samples.iter().skip(1) {
                let frame = sample["frame"].as_u64().unwrap();
                let direction = model.step(
                    eye,
                    forward,
                    if (4..19).contains(&frame) {
                        axes
                    } else {
                        Vec2::ZERO
                    },
                    None,
                );
                let expected = vector(&sample["forward"]).normalize();
                let error = direction.angle_between(expected);
                let tolerance = if frame >= 60 { 0.005 } else { 0.03 };
                assert!(
                    error <= tolerance,
                    "{} frame {frame}: {error}",
                    case["name"]
                );
            }
        }
    }

    #[test]
    fn unlocking_relaxes_and_relocking_redirects_without_a_snap() {
        let eye = Vec3::ZERO;
        let target = Vec3::new(4.0, 1.0, 2.0);
        let mut model = AimModel {
            point: Some(target),
            ..default()
        };
        let locked = target.normalize();
        let released = model.step(eye, Vec3::X, Vec2::ZERO, None);
        assert!(released.angle_between(locked) > 0.01);
        assert!(released.angle_between(locked) < 0.2);
        let relocked = model.step(eye, Vec3::X, Vec2::ZERO, Some(target));
        assert!(relocked.angle_between(locked) < released.angle_between(locked));
        for _ in 0..90 {
            model.step(eye, Vec3::X, Vec2::ZERO, None);
        }
        let settled = model.point.unwrap().normalize();
        assert!((settled.y.asin() - first_person_default_pitch()).abs() < 0.005);
        assert!(settled.z.abs() < 0.005);
    }

    fn glance_angles(direction: Vec3, forward: Vec3) -> Vec2 {
        let flat = direction.with_y(0.0).normalize();
        Vec2::new(
            forward.cross(flat).y.atan2(forward.dot(flat)),
            direction.y.asin() - first_person_default_pitch(),
        )
    }

    #[test]
    fn held_keys_hold_the_glance_limit_and_release_recentres() {
        let (eye, forward) = (Vec3::ZERO, Vec3::X);
        for axes in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
            let mut model = AimModel::default();
            model.step(eye, forward, Vec2::ZERO, None);
            let mut direction = Vec3::ZERO;
            for _ in 0..90 {
                direction = model.step(eye, forward, axes, None);
            }
            let held = glance_angles(direction, forward);
            assert!(
                (held - axes * GLANCE_LIMIT).abs().max_element() < 0.005,
                "{axes}: {held}"
            );
            for _ in 0..30 {
                direction = model.step(eye, forward, axes, None);
            }
            assert!(
                (glance_angles(direction, forward) - held)
                    .abs()
                    .max_element()
                    < 1e-4
            );
            for _ in 0..90 {
                direction = model.step(eye, forward, Vec2::ZERO, None);
            }
            let centred = glance_angles(direction, forward);
            assert!(centred.abs().max_element() < 0.005, "{axes}: {centred}");
        }
    }

    #[test]
    fn glance_target_eases_a_quarter_of_the_remainder_per_reference_frame() {
        let mut model = AimModel::default();
        for frame in 1..=40 {
            model.step(Vec3::ZERO, Vec3::X, Vec2::X, None);
            let elapsed = frame as f32 * STEP;
            let expected = GLANCE_LIMIT.x * (1.0 - 0.75_f32.powf(elapsed * 30.0));
            assert!((model.glance.x - expected).abs() < 1e-4, "frame {frame}");
        }
        for frame in 1..=40 {
            model.step(Vec3::ZERO, Vec3::X, Vec2::ZERO, None);
            let start = GLANCE_LIMIT.x * (1.0 - 0.75_f32.powi(40));
            let expected = start * 0.75_f32.powi(frame);
            assert!(
                (model.glance.x - expected).abs() < 1e-4,
                "release frame {frame}"
            );
        }
    }

    #[test]
    fn partial_stick_deflection_scales_the_glance_target() {
        let mut model = AimModel::default();
        for _ in 0..90 {
            model.step(Vec3::ZERO, Vec3::X, Vec2::new(0.5, -0.25), None);
        }
        let expected = Vec2::new(0.5, -0.25) * GLANCE_LIMIT;
        assert!((model.glance - expected).abs().max_element() < 1e-4);
    }

    fn test_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .insert_resource(CameraMode::FirstPerson)
            .init_resource::<crate::cutscene::CutsceneMode>()
            .init_resource::<CameraStepSmoothing>()
            .init_resource::<ChaseCamera>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .add_plugins(FirstPersonAimPlugin);
        app.world_mut().spawn((IsSelf, Transform::IDENTITY));
        app.world_mut().spawn(OperatorCamera);
        app
    }

    fn tick(app: &mut App) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(STEP));
        app.world_mut().run_schedule(Update);
    }

    #[test]
    fn inactive_modes_clear_glance_without_writing_camera_angles() {
        let mut app = test_app();
        for interruption in 0..3 {
            *app.world_mut().resource_mut::<CameraMode>() = CameraMode::FirstPerson;
            app.world_mut()
                .resource_mut::<crate::cutscene::CutsceneMode>()
                .camera_locked = false;
            app.world_mut().remove_resource::<CameraTransition>();
            app.world_mut()
                .resource_mut::<FirstPersonAimInput>()
                .keyboard_pad = Vec2::Y;
            tick(&mut app);
            assert!(app
                .world()
                .resource::<FirstPersonAimState>()
                .owner
                .is_some());
            match interruption {
                0 => *app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase,
                1 => {
                    app.world_mut()
                        .resource_mut::<crate::cutscene::CutsceneMode>()
                        .camera_locked = true
                }
                _ => {
                    app.insert_resource(CameraTransition {
                        active: true,
                        ..default()
                    });
                }
            }
            let before = app.world().resource::<ChaseCamera>().pitch;
            tick(&mut app);
            assert_eq!(app.world().resource::<ChaseCamera>().pitch, before);
            assert!(app
                .world()
                .resource::<FirstPersonAimState>()
                .owner
                .is_none());
            assert_eq!(
                app.world().resource::<FirstPersonAimInput>().keyboard_pad,
                Vec2::ZERO
            );
        }
    }

    #[test]
    fn edge_input_turns_at_the_orbit_rate_and_leaves_pitch_alone() {
        let mut app = test_app();
        let pitch = app.world().resource::<ChaseCamera>().pitch;
        let yaw = app.world().resource::<ChaseCamera>().yaw;
        for _ in 0..30 {
            app.world_mut().resource_mut::<FirstPersonAimInput>().edge = Vec2::X;
            tick(&mut app);
        }
        let expected = yaw + crate::mouse::CAMERA_ORBIT_RATE_RAD_PER_SEC;
        let chase = app.world().resource::<ChaseCamera>();
        assert!(
            (chase.yaw - expected).abs() < 0.002,
            "{} vs {expected}",
            chase.yaw
        );
        assert!((chase.pitch - pitch).abs() < 1e-4);
        let yaw = chase.yaw;
        for _ in 0..30 {
            app.world_mut().resource_mut::<FirstPersonAimInput>().edge = Vec2::NEG_X;
            tick(&mut app);
        }
        let chase = app.world().resource::<ChaseCamera>();
        let expected = yaw - crate::mouse::CAMERA_ORBIT_RATE_RAD_PER_SEC;
        assert!(
            (chase.yaw - expected).abs() < 0.002,
            "{} vs {expected}",
            chase.yaw
        );
        assert!((chase.pitch - pitch).abs() < 1e-4);
    }

    #[test]
    fn held_glance_turns_the_view_but_not_the_body() {
        let mut app = test_app();
        let body = app
            .world_mut()
            .query_filtered::<&Transform, With<IsSelf>>()
            .single(app.world())
            .unwrap()
            .rotation;
        for _ in 0..90 {
            app.world_mut()
                .resource_mut::<FirstPersonAimInput>()
                .keyboard_pad = Vec2::X;
            tick(&mut app);
        }
        let rotation = app
            .world_mut()
            .query_filtered::<&Transform, With<IsSelf>>()
            .single(app.world())
            .unwrap()
            .rotation;
        assert_eq!(rotation, body);
        // The identity body faces +X, which is chase yaw -PI/2.
        let facing = -std::f32::consts::FRAC_PI_2;
        let yaw = app.world().resource::<ChaseCamera>().yaw;
        assert!((yaw - (facing + GLANCE_LIMIT.x)).abs() < 0.005, "{yaw}");
        app.world_mut()
            .resource_mut::<FirstPersonAimInput>()
            .keyboard_pad = Vec2::ZERO;
        for _ in 0..90 {
            tick(&mut app);
        }
        let yaw = app.world().resource::<ChaseCamera>().yaw;
        assert!((yaw - facing).abs() < 0.005, "{yaw}");
    }

    #[test]
    fn third_person_ignores_glance_input() {
        let mut app = test_app();
        *app.world_mut().resource_mut::<CameraMode>() = CameraMode::Chase;
        let before = (
            app.world().resource::<ChaseCamera>().yaw,
            app.world().resource::<ChaseCamera>().pitch,
        );
        for _ in 0..30 {
            app.world_mut()
                .resource_mut::<FirstPersonAimInput>()
                .keyboard_pad = Vec2::ONE;
            tick(&mut app);
            let chase = app.world().resource::<ChaseCamera>();
            assert_eq!((chase.yaw, chase.pitch), before);
        }
        assert!(app
            .world()
            .resource::<FirstPersonAimState>()
            .owner
            .is_none());
    }

    #[test]
    fn rezoning_and_actor_replacement_discard_the_previous_world_aim() {
        let mut app = test_app();
        tick(&mut app);
        let previous = app.world().resource::<FirstPersonAimState>().owner;
        app.world_mut()
            .resource_mut::<FirstPersonAimState>()
            .model
            .glance = Vec2::ONE;
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .zone_generation += 1;
        tick(&mut app);
        assert_ne!(
            app.world().resource::<FirstPersonAimState>().owner,
            previous
        );
        assert_eq!(
            app.world().resource::<FirstPersonAimState>().model.glance,
            Vec2::ZERO
        );
        let actor = app
            .world()
            .resource::<FirstPersonAimState>()
            .owner
            .unwrap()
            .0;
        app.world_mut().despawn(actor);
        tick(&mut app);
        assert!(app
            .world()
            .resource::<FirstPersonAimState>()
            .owner
            .is_none());
        let replacement = app
            .world_mut()
            .spawn((IsSelf, Transform::from_xyz(100.0, 0.0, 100.0)))
            .id();
        tick(&mut app);
        assert_eq!(
            app.world()
                .resource::<FirstPersonAimState>()
                .owner
                .unwrap()
                .0,
            replacement
        );
        let point = app
            .world()
            .resource::<FirstPersonAimState>()
            .model
            .point
            .unwrap();
        assert!(point.distance(Vec3::new(100.0, 0.0, 100.0)) < 10.0);
    }
}
