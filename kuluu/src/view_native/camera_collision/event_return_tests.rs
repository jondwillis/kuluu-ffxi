//! The chase view after an event that drew the player at a scene spot
//! (docs/cutscene-timing-specs-implement-8d80-w9-20261223.json, `dwfc_5_49`).

use super::*;

const FRAME_SECS: f64 = 1.0 / 30.0;

/// The player's own position is the origin, as in the default snapshot.
const HOME: Vec3 = Vec3::ZERO;
const SCENE_SPOT: Vec3 = Vec3::new(6.0, 0.0, 3.0);

struct Rig {
    app: App,
    cam: Entity,
    player: Entity,
}

impl Rig {
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(FRAME_SECS),
            ))
            .insert_resource(CameraMode::Chase)
            .init_resource::<kuluu_render::GraphicsSettings>()
            .insert_resource(kuluu_render::CameraPreferences {
                spring: false,
                ..Default::default()
            })
            .insert_resource(SceneState::default())
            .insert_resource(ZoneCollisionBvh(None))
            .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<kuluu_render::lock_on::LockOn>()
            .init_resource::<kuluu_render::ViewFov>()
            .insert_resource(ChaseCamera::default())
            .add_systems(Update, resolve_camera);
        app.update();
        let player = app
            .world_mut()
            .spawn((IsSelf, Transform::from_translation(HOME)))
            .id();
        let cam = app
            .world_mut()
            .spawn((OperatorCamera, Transform::from_xyz(0.0, 50.0, -50.0)))
            .id();
        let mut rig = Self { app, cam, player };
        rig.frames(120);
        rig
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.app.update();
        }
    }

    fn lock(&mut self, locked: bool) {
        self.app
            .world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .camera_locked = locked;
    }

    fn draw_player_at(&mut self, at: Vec3) {
        self.app
            .world_mut()
            .get_mut::<Transform>(self.player)
            .unwrap()
            .translation = at;
    }

    fn eye(&self) -> Vec3 {
        self.app
            .world()
            .get::<Transform>(self.cam)
            .unwrap()
            .translation
    }

    fn yaw(&self) -> f32 {
        self.app.world().resource::<ChaseCamera>().yaw
    }

    /// Runs an event that draws the player at the scene spot, up to its lock release.
    fn play_event(&mut self) {
        self.lock(true);
        self.draw_player_at(SCENE_SPOT);
        self.frames(10);
        self.lock(false);
    }
}

#[test]
fn a_return_just_after_the_release_shows_the_view_from_before_the_event() {
    let mut rig = Rig::new();
    let (eye, yaw) = (rig.eye(), rig.yaw());
    rig.play_event();
    rig.frames(2);
    rig.draw_player_at(HOME);
    for frame in 0..30 {
        rig.frames(1);
        let off = rig.eye().distance(eye);
        assert!(off < 0.05, "frame {frame}: the eye is {off} yalms off");
        assert!((rig.yaw() - yaw).abs() < 1e-4, "frame {frame}: the yaw");
    }
}

/// An event that leaves the camera free for longer hands it to the player, so a later move is an
/// ordinary follow.
#[test]
fn a_late_return_does_not_restore_the_view() {
    let mut rig = Rig::new();
    let eye = rig.eye();
    rig.play_event();
    rig.frames((f64::from(EVENT_RETURN_WAIT_SECS) / FRAME_SECS) as usize + 5);
    rig.draw_player_at(HOME);
    rig.frames(1);
    assert!(rig.eye().distance(eye) > 0.5);
}
