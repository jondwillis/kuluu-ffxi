use bevy::prelude::*;

use crate::camera::{
    first_person_default_pitch, CameraMode, CameraTransition, FirstPersonEyeFollow,
    FirstPersonLookGoal, OperatorCamera,
};
use kuluu_render_core::components::IsSelf;

const GLANCE_FRAMES_PER_SEC: f32 = 30.0;
const GLANCE_LIMIT: Vec2 = Vec2::new(1.8849, 1.413675);
/// The share of the gap to the held glance that stays per reference frame.
const GLANCE_RETAIN: f32 = 0.75;
const MAX_FRAME: f32 = 0.25;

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

/// Owns the first-person glance and gives [`FirstPersonEyeFollow`] the goal of its look point.
/// Camera placement, the look point's ease and mode transitions retain their existing owners.
pub struct FirstPersonAimPlugin;

impl Plugin for FirstPersonAimPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FirstPersonAimInput>()
            .init_resource::<FirstPersonAimTarget>()
            .init_resource::<FirstPersonAimState>()
            .init_resource::<FirstPersonEyeFollow>()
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
}

#[derive(Default)]
struct AimModel {
    glance: Vec2,
}

impl AimModel {
    /// The look point's goal after `dt` seconds of the held glance on `axes`.
    fn goal(
        &mut self,
        forward: Vec3,
        axes: Vec2,
        target: Option<Vec3>,
        dt: f32,
    ) -> FirstPersonLookGoal {
        if let Some(target) = target {
            return FirstPersonLookGoal::At(target);
        }
        let held = axes.clamp(Vec2::NEG_ONE, Vec2::ONE) * GLANCE_LIMIT;
        self.glance = held + (self.glance - held) * GLANCE_RETAIN.powf(dt * GLANCE_FRAMES_PER_SEC);
        let heading = Quat::from_rotation_y(self.glance.x) * forward;
        let pitch = first_person_default_pitch() + self.glance.y;
        let direction = heading * pitch.cos() + Vec3::Y * pitch.sin();
        FirstPersonLookGoal::Toward(direction * 5.0_f32.hypot(0.25))
    }
}

#[allow(clippy::too_many_arguments)]
fn update_aim(
    time: Res<Time>,
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    mode: Res<CameraMode>,
    cutscene: Res<crate::cutscene::CutsceneMode>,
    transition: Option<Res<CameraTransition>>,
    mut input: ResMut<FirstPersonAimInput>,
    target: Res<FirstPersonAimTarget>,
    mut state: ResMut<FirstPersonAimState>,
    mut follow: ResMut<FirstPersonEyeFollow>,
    actors: Query<(Entity, &Transform), (With<IsSelf>, Without<OperatorCamera>)>,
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
        follow.aim = None;
        return;
    }
    let (entity, body) = actor.unwrap();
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
    }
    let dt = time.delta_secs().min(MAX_FRAME);
    follow.aim = Some(if input.edge.x != 0.0 {
        // Edge panning turns continuously at the chase orbit rate, and the
        // aim point follows so the view does not snap back while held.
        FirstPersonLookGoal::Turn(Quat::from_rotation_y(
            input.edge.x * crate::mouse::CAMERA_ORBIT_RATE_RAD_PER_SEC * dt,
        ))
    } else {
        state
            .model
            .goal(forward, input.keyboard_pad + input.pointer, target.0, dt)
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{
        ease_first_person_point, firstperson_camera_system, CameraStepSmoothing, ChaseCamera,
        FirstPersonEntry,
    };

    const STEP: f32 = 1.0 / 30.0;
    /// The follow's keep over one reference frame.
    const LOOK_RETAIN: f32 = 0.765625;

    /// The view from a still eye: the model's goal eased as the camera eases it.
    #[derive(Default)]
    struct StillView {
        model: AimModel,
        point: Option<Vec3>,
    }

    impl StillView {
        fn step(&mut self, eye: Vec3, forward: Vec3, axes: Vec2, target: Option<Vec3>) -> Vec3 {
            let desired = match self.model.goal(forward, axes, target, STEP) {
                FirstPersonLookGoal::Toward(offset) => eye + offset,
                FirstPersonLookGoal::At(point) => point,
                FirstPersonLookGoal::Turn(_) => unreachable!("the model never pans"),
            };
            let point = self.point.get_or_insert(desired);
            *point = ease_first_person_point(*point, desired, LOOK_RETAIN);
            (*point - eye).normalize_or_zero()
        }
    }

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
            let mut model = StillView {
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
        let mut model = StillView {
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
            let mut model = StillView::default();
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
        let mut model = StillView::default();
        for frame in 1..=40 {
            model.step(Vec3::ZERO, Vec3::X, Vec2::X, None);
            let elapsed = frame as f32 * STEP;
            let expected = GLANCE_LIMIT.x * (1.0 - 0.75_f32.powf(elapsed * 30.0));
            assert!(
                (model.model.glance.x - expected).abs() < 1e-4,
                "frame {frame}"
            );
        }
        for frame in 1..=40 {
            model.step(Vec3::ZERO, Vec3::X, Vec2::ZERO, None);
            let start = GLANCE_LIMIT.x * (1.0 - 0.75_f32.powi(40));
            let expected = start * 0.75_f32.powi(frame);
            assert!(
                (model.model.glance.x - expected).abs() < 1e-4,
                "release frame {frame}"
            );
        }
    }

    #[test]
    fn partial_stick_deflection_scales_the_glance_target() {
        let mut model = StillView::default();
        for _ in 0..90 {
            model.step(Vec3::ZERO, Vec3::X, Vec2::new(0.5, -0.25), None);
        }
        let expected = Vec2::new(0.5, -0.25) * GLANCE_LIMIT;
        assert!((model.model.glance - expected).abs().max_element() < 1e-4);
    }

    fn test_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .insert_resource(CameraMode::FirstPerson)
            .init_resource::<crate::cutscene::CutsceneMode>()
            .init_resource::<CameraStepSmoothing>()
            .init_resource::<ChaseCamera>()
            .insert_resource(FirstPersonEntry::Done)
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .add_systems(Update, firstperson_camera_system)
            .add_plugins(FirstPersonAimPlugin);
        app.world_mut().spawn((IsSelf, Transform::IDENTITY));
        app.world_mut()
            .spawn((OperatorCamera, Transform::default()));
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
    fn a_sidestep_keeps_the_view_yaw() {
        let mut app = test_app();
        tick(&mut app);
        let facing = app.world().resource::<ChaseCamera>().yaw;
        let body = app
            .world_mut()
            .query_filtered::<Entity, With<IsSelf>>()
            .single(app.world())
            .unwrap();
        for _ in 0..60 {
            app.world_mut()
                .get_mut::<Transform>(body)
                .unwrap()
                .translation
                .z += 5.0 * STEP;
            tick(&mut app);
            let yaw = app.world().resource::<ChaseCamera>().yaw;
            assert!((yaw - facing).abs() < 0.005, "{yaw} against {facing}");
        }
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
        let (_, point) = app
            .world()
            .resource::<FirstPersonEyeFollow>()
            .view()
            .unwrap();
        assert!(point.distance(Vec3::new(100.0, 0.0, 100.0)) < 10.0);
    }
}
