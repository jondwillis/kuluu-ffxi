//! The free camera under an unlocked event route
//! (docs/event-route-free-camera-cs15-observations-20261220.json).

use super::*;

/// One reference frame at the baseline 30 FPS: two 1/60 s ticks.
const FRAME_SECS: f64 = 2.0 / 60.0;

/// An unlocked event that holds the player, the free camera alone, and `triangles` as the zone.
fn route_app(triangles: Vec<[Vec3; 3]>, player: Vec3) -> (App, Entity) {
    route_app_at(triangles, player, FRAME_SECS)
}

/// [`route_app`] with frames of `frame_secs`.
fn route_app_at(triangles: Vec<[Vec3; 3]>, player: Vec3, frame_secs: f64) -> (App, Entity) {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(frame_secs),
        ))
        .insert_resource(CameraMode::Chase)
        .insert_resource(kuluu_render::GraphicsSettings {
            camera_spring: false,
            ..Default::default()
        })
        .insert_resource(SceneState::default())
        .insert_resource(ZoneCollisionBvh(Some(CollisionBvh::from_world_triangles(
            triangles,
        ))))
        .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
        .insert_resource(kuluu_render::cutscene::CutsceneMode {
            active: true,
            ..Default::default()
        })
        .init_resource::<CutsceneCameraOverride>()
        .init_resource::<kuluu_render::lock_on::LockOn>()
        .init_resource::<kuluu_render::ViewFov>()
        .insert_resource(ChaseCamera::default())
        .add_systems(Update, resolve_camera);
    // A first update starts the clock, so every later frame has its two ticks.
    app.update();
    app.world_mut()
        .spawn((IsSelf, Transform::from_translation(player)));
    let cam = app
        .world_mut()
        .spawn((OperatorCamera, Transform::from_xyz(0.0, 50.0, -50.0)))
        .id();
    (app, cam)
}

fn frame(app: &mut App, seed: Option<CameraFrame>) {
    app.world_mut().resource_mut::<CutsceneCameraOverride>().0 = seed.map(FreeCameraSeed::Route);
    app.update();
}

fn route(eye: Vec3, target: Vec3) -> CameraFrame {
    CameraFrame {
        eye,
        target,
        roll: 0.0,
        focal_length: ffxi_dat::camera::DEFAULT_FOCAL_LENGTH_THIRD_PERSON,
    }
}

/// How far `point` lies off the camera's view ray.
fn off_view_ray(cam: &Transform, point: Vec3) -> f32 {
    let to = point - cam.translation;
    (to - cam.forward() * to.dot(*cam.forward())).length()
}

/// A wall across z = 30, wide and tall.
fn wall_at_z(z: f32) -> Vec<[Vec3; 3]> {
    vec![
        [
            Vec3::new(-200.0, -200.0, z),
            Vec3::new(200.0, -200.0, z),
            Vec3::new(-200.0, 200.0, z),
        ],
        [
            Vec3::new(200.0, -200.0, z),
            Vec3::new(200.0, 200.0, z),
            Vec3::new(-200.0, 200.0, z),
        ],
    ]
}

/// While a route is pending the drawn view is the route frame itself, with its roll: the reference
/// draws the route eye toward the route target (cam +0x8C toward +0x98, implement-3471-w71 view
/// matrix reads), not the eased and clipped free camera (+0x44/+0x50).
#[test]
fn a_pending_route_draws_exactly_the_route_frame() {
    let (mut app, cam) = route_app(wall_at_z(30.0), Vec3::ZERO);
    let mut seed = route(Vec3::new(4.0, 2.0, 60.0), Vec3::new(2.0, 3.0, 10.0));
    seed.roll = 0.3;
    for index in 0..4 {
        frame(&mut app, Some(seed));
        let cam_t = *app.world().get::<Transform>(cam).unwrap();
        assert!(
            cam_t.translation.distance(seed.eye) < 1e-4,
            "frame {index}: drawn eye {} is not the route eye",
            cam_t.translation
        );
        let dir = (seed.target - seed.eye).normalize();
        assert!(
            cam_t.forward().dot(dir) > 0.999_999,
            "frame {index}: drawn direction {} is not toward the route target",
            cam_t.forward()
        );
        let up = Quat::from_axis_angle(dir, seed.roll) * Vec3::Y;
        let level_right = dir.cross(Vec3::Y).normalize();
        let rolled_right = dir.cross(up).normalize();
        assert!(
            cam_t.right().dot(rolled_right) > 0.9999 && cam_t.right().dot(level_right) < 0.99,
            "frame {index}: drawn roll is not the route roll"
        );
    }
}

/// Under a pending route the free camera still runs from each route frame: the look point takes
/// two 0.25 ticks toward the player anchor (anchor + 0.5625 * (route target - anchor)) and the eye
/// is clipped on the ray from it, as the reference's c035 free eye at the zone 34 wall. That state
/// is drawn from the first frame without a route, which takes two more ticks.
#[test]
fn an_unlocked_route_frame_eases_the_free_look_point_and_clips_the_eye() {
    let player = Vec3::ZERO;
    let anchor = player + Vec3::Y * third_person_anchor_y(None);
    let (mut app, cam) = route_app(wall_at_z(30.0), player);
    let seed = route(Vec3::new(4.0, 2.0, 60.0), Vec3::new(2.0, 2.0, 10.0));
    for _ in 0..8 {
        frame(&mut app, Some(seed));
    }
    frame(&mut app, None);
    let focus = anchor + (seed.target - anchor) * 0.5625 * 0.5625;
    let cam_t = *app.world().get::<Transform>(cam).unwrap();
    let off = off_view_ray(&cam_t, focus);
    assert!(off < 0.05, "look point {off} off {focus}");
    let eye = cam_t.translation;
    assert!(
        eye.z < 30.0 && 30.0 - eye.z < 0.5,
        "eye {eye} not on the wall at z 30"
    );
}

/// When the route ends nothing holds its frame: the look point reaches the player within 0.4 s and
/// the eye keeps its bearing and comes in to the 100 yalm band edge, where it stays.
#[test]
fn an_unlocked_route_end_releases_to_the_hundred_yalm_chase() {
    let player = Vec3::new(13.0, 0.0, 540.0);
    let anchor = player + Vec3::Y * third_person_anchor_y(None);
    let (mut app, cam) = route_app(Vec::new(), player);
    let seed = route(Vec3::new(-10.0, 1.0, 360.0), Vec3::new(-6.0, 1.0, 396.0));
    for _ in 0..4 {
        frame(&mut app, Some(seed));
    }
    let bearing = Vec2::new(seed.eye.x - anchor.x, seed.eye.z - anchor.z).normalize();
    for _ in 0..12 {
        frame(&mut app, None);
    }
    let cam_t = *app.world().get::<Transform>(cam).unwrap();
    let off = off_view_ray(&cam_t, anchor);
    assert!(off < 0.1, "look point {off} off the anchor after 0.4 s");
    for _ in 0..600 {
        frame(&mut app, None);
    }
    let cam_t = *app.world().get::<Transform>(cam).unwrap();
    let eye = cam_t.translation;
    let reach = eye.distance(anchor);
    assert!(
        (reach - 100.0).abs() < 0.5,
        "eye {eye} {reach} from the anchor"
    );
    let ground = Vec2::new(eye.x - anchor.x, eye.z - anchor.z).normalize();
    assert!(
        ground.angle_to(bearing).abs() < 0.02,
        "eye bearing {ground} left the route eye's {bearing}"
    );
}

/// A frame with no seed and no event runs the field camera unchanged: the band's outer pull still
/// brings a far eye in toward 6 yalms.
#[test]
fn outside_an_event_the_outer_pull_still_runs() {
    let player = Vec3::ZERO;
    let anchor = player + Vec3::Y * third_person_anchor_y(None);
    let (mut app, cam) = route_app(Vec::new(), player);
    frame(&mut app, Some(route(Vec3::new(0.0, 2.0, 40.0), anchor)));
    app.world_mut()
        .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
        .end();
    for _ in 0..600 {
        frame(&mut app, None);
    }
    let eye = app.world().get::<Transform>(cam).unwrap().translation;
    assert!(
        eye.distance(anchor) < 10.0,
        "outer pull did not run: eye {eye}"
    );
}

/// A seeded route frame of any length leaves one baseline frame's free step: the reference
/// free eye held 68 to 73 yalms behind the zone 31 event 15 scene 640 route eye
/// (docs/event-route-free-camera-cs15-observations-20261220.json, scene_640). The first baseline
/// frame after the route draws that state one step further on, still far behind the route eye.
#[test]
fn a_slow_seeded_frame_leaves_the_baseline_free_step() {
    let player = Vec3::new(13.0, 0.0, 540.0);
    let seed = route(Vec3::new(0.0, 36.0, 113.0), Vec3::new(0.0, 37.0, 119.0));
    let view = |frame_secs: f64| {
        let (mut app, cam) = route_app_at(Vec::new(), player, frame_secs);
        for _ in 0..3 {
            frame(&mut app, Some(seed));
        }
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(FRAME_SECS),
        ));
        frame(&mut app, None);
        *app.world().get::<Transform>(cam).unwrap()
    };
    let baseline = view(FRAME_SECS);
    for frame_secs in [FRAME_SECS * 0.5, FRAME_SECS * 3.0] {
        let other = view(frame_secs);
        assert!(
            baseline.translation.distance(other.translation) < 0.01,
            "{frame_secs} s frame eye {} against {}",
            other.translation,
            baseline.translation
        );
    }
    let behind = baseline.translation.distance(seed.eye);
    assert!(
        behind > 60.0,
        "baseline eye {behind} yalms behind the route eye"
    );
}
