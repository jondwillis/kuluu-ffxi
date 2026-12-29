//! Frames the local player while an event draws its own scene map (0x34).
//!
//! The Ancestry Moogle event (832) loads scene map 744, locks the camera with
//! 0x46 case 1 and places the player at the scene origin with 0xBA. The
//! reference camera then frames the player from the front at a height that
//! follows the preview race. A new race row eases the camera to that race's
//! framing over 15 frames on a quarter sine. Size rows do not move the camera.
//! Reference motion log, game 30261102_0
//! (docs/ancestry-moogle-scene-camera-impl-anc-cam-20261208.json).
//!
//! The event draws these framings with 0x45 camera routes on the player: one
//! body route per race, and one head route per race and size for the face and
//! hair rows (docs/ancestry-moogle-ghost-display-impl-anc-ghost-20261208.json).
//! This plugin draws the race framing only until the first route of the scene
//! starts. After that the route's held frame owns the camera, so a head
//! close-up stays when its route ends.
//!
//! Without a framing the lock holds the zone chase frame. The placed player
//! is then out of view.
//!
//! When the event restores the zone map (0x35), the placement is gone and the
//! chase rig gets back the yaw, pitch and standoff it had at the scene load.
//! The reference also returns to a chase behind the player after the exit.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_snapshot::{CutsceneCue, EntityLook, ViewerEvent};

use crate::camera::{ChaseCamera, OperatorCamera};
use crate::cutscene::CutsceneMode;
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::snapshot::{EventLog, SceneState};
use kuluu_render_effects::cutscene_camera::{
    capture_current_camera, CameraFrame, CutsceneCameraTasks,
};
use kuluu_render_effects::cutscene_self_placement::CutsceneSelfPlacement;

/// The reference eases between race framings over 15 frames at 30 fps.
const FRAMING_EASE_SECS: f32 = 0.5;

/// One scene framing in the placed player's frame: +X is the facing, +Y is up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneFraming {
    pub eye: Vec3,
    pub target: Vec3,
}

impl SceneFraming {
    const fn new(eye: [f32; 3], target: [f32; 3]) -> Self {
        Self {
            eye: Vec3::from_array(eye),
            target: Vec3::from_array(target),
        }
    }

    fn lerp(self, to: Self, t: f32) -> Self {
        Self {
            eye: self.eye.lerp(to.eye, t),
            target: self.target.lerp(to.target, t),
        }
    }

    /// The framing around a player placed at `translation` and turned by `rotation`.
    pub fn to_world(self, translation: Vec3, rotation: Quat) -> (Vec3, Vec3) {
        (
            translation + rotation * self.eye,
            translation + rotation * self.target,
        )
    }
}

/// The reference framings per look race, observed with the player placed at
/// heading 0. Only the eye and the view direction matter: the target is a
/// point on the view ray. Whether the framing turns with the player's facing
/// is unobserved; this applies it in the facing frame.
const RACE_FRAMINGS: [SceneFraming; 8] = [
    // 1 Hume male.
    SceneFraming::new([3.1685, 1.2858, 0.0607], [0.0002, 1.2812, 0.0706]),
    // 2 Hume female.
    SceneFraming::new([3.1297, 1.1139, 0.0452], [0.0402, 1.1094, 0.0549]),
    // 3 Elvaan male.
    SceneFraming::new([3.3568, 1.3614, 0.0131], [2.1412, 1.3596, 0.0169]),
    // 4 Elvaan female.
    SceneFraming::new([3.0744, 1.3610, 0.0140], [2.1412, 1.3596, 0.0169]),
    // 5 Tarutaru male.
    SceneFraming::new([2.2822, 0.4052, -0.0071], [0.5961, 0.4027, -0.0019]),
    // 6 Tarutaru female: the same framing as the male.
    SceneFraming::new([2.2822, 0.4052, -0.0071], [0.5961, 0.4027, -0.0019]),
    // 7 Mithra.
    SceneFraming::new([2.8232, 0.9951, -0.0245], [0.0, 0.9910, -0.0157]),
    // 8 Galka.
    SceneFraming::new([3.3172, 1.3253, 0.0053], [0.0, 1.3204, 0.0157]),
];

/// The framing for a look race. A race outside 1 to 8 is unobserved and takes
/// the Hume male framing.
pub fn race_framing(race: Option<u8>) -> SceneFraming {
    race.and_then(|r| r.checked_sub(1))
        .and_then(|i| RACE_FRAMINGS.get(usize::from(i)))
        .copied()
        .unwrap_or(RACE_FRAMINGS[0])
}

/// The progress of an ease `elapsed` seconds in: a quarter sine, as the
/// reference eye moves 0.1045, 0.2079, 0.309 ... of the way in its 15 frames.
pub fn framing_ease_progress(elapsed: f32) -> f32 {
    let t = (elapsed / FRAMING_EASE_SECS).clamp(0.0, 1.0);
    (t * std::f32::consts::FRAC_PI_2).sin()
}

/// The chase rig settings a scene load replaces.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ChaseRig {
    yaw: f32,
    pitch: f32,
    distance: f32,
}

/// The framing the scene camera shows, its running ease, whether a camera
/// route has taken over, and the chase rig to restore at the scene's end.
#[derive(Resource, Debug, Default)]
pub struct SceneMapCamera {
    shown: Option<SceneFraming>,
    ease: Option<FramingEase>,
    route_owns_camera: bool,
    saved_chase: Option<ChaseRig>,
}

#[derive(Debug, Clone, Copy)]
struct FramingEase {
    from: SceneFraming,
    to: SceneFraming,
    elapsed: f32,
}

impl SceneMapCamera {
    /// Moves toward `goal` by `dt` seconds and returns the framing to draw.
    /// The first framing of a lock snaps; a new goal eases from the drawn one.
    pub fn step(&mut self, goal: SceneFraming, dt: f32) -> SceneFraming {
        let Some(shown) = self.shown else {
            self.shown = Some(goal);
            self.ease = None;
            return goal;
        };
        let heading_to = self.ease.map_or(shown, |e| e.to);
        if heading_to != goal {
            self.ease = Some(FramingEase {
                from: shown,
                to: goal,
                elapsed: 0.0,
            });
        }
        let Some(ease) = self.ease.as_mut() else {
            return shown;
        };
        ease.elapsed += dt;
        let drawn = ease.from.lerp(ease.to, framing_ease_progress(ease.elapsed));
        if ease.elapsed >= FRAMING_EASE_SECS {
            self.ease = None;
        }
        self.shown = Some(drawn);
        drawn
    }

    /// Forgets the drawn framing, so the next lock snaps to its framing.
    fn reset_framing(&mut self) {
        self.shown = None;
        self.ease = None;
    }

    /// Ends the scene: the next scene draws the race framing again until its
    /// own first route.
    fn end_scene(&mut self) {
        self.reset_framing();
        self.route_owns_camera = false;
    }
}

/// Owns [`SceneMapCamera`]. Its system writes the operator camera after the
/// cutscene camera hold, so the scene framing replaces the held frame.
pub struct SceneMapCameraPlugin;

impl Plugin for SceneMapCameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SceneMapCamera>().add_systems(
            Update,
            frame_scene_map_camera
                .in_set(crate::camera::CameraSet::FinalView)
                .after(kuluu_render_effects::cutscene_self_placement::hold_cutscene_self_placement)
                .after(kuluu_render_effects::cutscene_camera::advance_cutscene_camera_task)
                .before(kuluu_render_actors::near_camera_fade::NearCameraFadeSet)
                .before(crate::nameplate_billboard::update_nameplate_billboards_system),
        );
    }
}

/// The session and placement state the scene framing reads.
#[derive(SystemParam)]
pub struct SceneFramingSources<'w> {
    time: Res<'w, Time>,
    events: Res<'w, EventLog>,
    mode: Option<Res<'w, CutsceneMode>>,
    scene: Option<Res<'w, SceneState>>,
    table: Option<Res<'w, EntityTable>>,
    placement: Option<Res<'w, CutsceneSelfPlacement>>,
}

/// While a scene map is loaded, the camera is locked, the player is placed and
/// no camera route has run in this scene: draws the race framing around the
/// placed player and makes it the held frame. Restores the chase rig when the
/// scene ends.
pub fn frame_scene_map_camera(
    sources: SceneFramingSources,
    mut state: ResMut<SceneMapCamera>,
    mut cursor: Local<u64>,
    mut tasks: Option<ResMut<CutsceneCameraTasks>>,
    mut chase: Option<ResMut<ChaseCamera>>,
    mut q_cam: Query<(&mut Transform, &mut Projection), With<OperatorCamera>>,
) {
    let SceneFramingSources {
        time,
        events,
        mode,
        scene,
        table,
        placement,
    } = sources;

    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    for g in (*cursor).max(first_global)..total {
        match &events.recent[(g - first_global) as usize] {
            ViewerEvent::Cutscene {
                cue: CutsceneCue::SceneMapLoad { .. },
            } => {
                if state.saved_chase.is_none() {
                    state.saved_chase = chase.as_deref().map(|c| ChaseRig {
                        yaw: c.yaw,
                        pitch: c.pitch,
                        distance: c.distance,
                    });
                }
            }
            // The MAPLOAD reset before each scene start: the next scene frames
            // itself again from the race framing (docs/mapload-actor-attachment-map-20261216.json).
            ViewerEvent::Cutscene {
                cue: CutsceneCue::SceneReset,
            } => state.end_scene(),
            ViewerEvent::Cutscene {
                cue: CutsceneCue::SceneMapRestore,
            }
            | ViewerEvent::CutsceneEnded => {
                state.end_scene();
                if let (Some(rig), Some(chase)) = (state.saved_chase.take(), chase.as_deref_mut()) {
                    chase.yaw = rig.yaw;
                    chase.pitch = rig.pitch;
                    chase.distance = rig.distance;
                    chase.turn_owed = 0.0;
                    chase.snap_to_anchor = true;
                }
            }
            ViewerEvent::ZoneChanged { .. } | ViewerEvent::Disconnected { .. } => {
                state.end_scene();
                state.saved_chase = None;
            }
            _ => {}
        }
    }
    *cursor = total;

    let scene_loaded = scene
        .as_deref()
        .is_some_and(|s| s.snapshot.event_scene_zone.is_some());
    if !scene_loaded {
        state.end_scene();
        return;
    }
    if tasks.as_deref().is_some_and(|t| t.is_active()) {
        state.route_owns_camera = true;
    }
    let locked = mode.as_deref().is_some_and(|m| m.camera_locked);
    let placed = placement.as_deref().and_then(|p| p.held());
    let (true, false, Some((translation, rotation))) = (locked, state.route_owns_camera, placed)
    else {
        state.reset_framing();
        return;
    };

    let race = table.as_deref().and_then(self_look_race);
    let framing = state.step(race_framing(race), time.delta_secs());
    let (eye, target) = framing.to_world(translation, rotation);
    for (mut cam_t, mut proj) in q_cam.iter_mut() {
        let Some(current) = capture_current_camera(&cam_t, &proj) else {
            continue;
        };
        let frame = CameraFrame {
            eye,
            target,
            roll: 0.0,
            focal_length: current.focal_length,
        };
        frame.apply(&mut cam_t, &mut proj);
        if let Some(tasks) = tasks.as_deref_mut() {
            tasks.set_held(frame);
        }
    }
}

/// The look race of the local player. A running event's look cue (0xB6 0x16)
/// replaces it in the session, so it names the preview race.
fn self_look_race(table: &EntityTable) -> Option<u8> {
    let record = table.get(table.self_id()?)?;
    match record.entity.look {
        Some(EntityLook::Equipped { race, .. }) => Some(race),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{CutsceneActor, EntityKind};

    const SELF_ID: u32 = 0x0100_0010;

    fn approx(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-3
    }

    #[test]
    fn each_race_has_its_observed_framing_and_unknown_races_take_hume_male() {
        assert_eq!(race_framing(Some(8)).eye, Vec3::new(3.3172, 1.3253, 0.0053));
        assert_eq!(race_framing(Some(5)), race_framing(Some(6)));
        assert_eq!(race_framing(Some(0)), race_framing(Some(1)));
        assert_eq!(race_framing(Some(9)), race_framing(Some(1)));
        assert_eq!(race_framing(None), race_framing(Some(1)));
    }

    #[test]
    fn the_framing_stands_in_front_of_the_placed_player() {
        let framing = race_framing(Some(1));
        let (eye, target) = framing.to_world(Vec3::ZERO, Quat::IDENTITY);
        assert!(eye.x > 3.0 && (eye.y - 1.29).abs() < 0.01);
        assert!(target.x.abs() < 0.01);

        // A player turned a quarter left keeps the camera in front of its face.
        let turned = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let (eye, _) = framing.to_world(Vec3::new(1.0, 0.0, 2.0), turned);
        assert!(approx(eye, Vec3::new(1.0, 0.0, 2.0) + turned * framing.eye));
        assert!(eye.z < -1.0);
    }

    #[test]
    fn the_ease_follows_a_quarter_sine_over_fifteen_frames() {
        let frame = 1.0 / 30.0;
        assert!((framing_ease_progress(frame) - 0.1045).abs() < 1e-3);
        assert!((framing_ease_progress(5.0 * frame) - 0.5).abs() < 1e-3);
        assert!((framing_ease_progress(15.0 * frame) - 1.0).abs() < 1e-6);
        assert_eq!(framing_ease_progress(1.0), 1.0);
    }

    #[test]
    fn the_first_framing_snaps_and_a_new_race_eases() {
        let mut camera = SceneMapCamera::default();
        let taru = race_framing(Some(5));
        let hume = race_framing(Some(1));
        assert_eq!(camera.step(taru, 1.0 / 30.0), taru);

        let first = camera.step(hume, 1.0 / 30.0);
        assert!(approx(first.eye, taru.eye.lerp(hume.eye, 0.1045)));
        for _ in 0..14 {
            camera.step(hume, 1.0 / 30.0);
        }
        assert!(approx(camera.step(hume, 1.0 / 30.0).eye, hume.eye));

        camera.reset_framing();
        assert_eq!(camera.step(taru, 1.0 / 30.0), taru);
    }

    fn self_entity(race: u8) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id: SELF_ID,
            act_index: 1,
            kind: EntityKind::Pc,
            name: Some("Self".into()),
            pos: kuluu_snapshot::Vec3::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: Some(EntityLook::Equipped {
                face: 1,
                race,
                head: 0,
                body: 0,
                hands: 0,
                legs: 0,
                feet: 0,
                main: 0,
                sub: 0,
                ranged: 0,
            }),
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    fn app(race: u8) -> App {
        let mut app = App::new();
        let mut table = EntityTable::default();
        table.upsert(&self_entity(race));
        table.set_self_id(Some(SELF_ID));
        let mut scene = SceneState::default();
        scene.snapshot.event_scene_zone = Some(744);
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .init_resource::<CutsceneMode>()
            .init_resource::<CutsceneCameraTasks>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<CutsceneSelfPlacement>()
            .init_resource::<SceneMapCamera>()
            .insert_resource(scene)
            .insert_resource(table)
            .insert_resource(ChaseCamera::default())
            .add_systems(
                Update,
                (
                    kuluu_render_effects::cutscene_self_placement::hold_cutscene_self_placement,
                    frame_scene_map_camera,
                )
                    .chain(),
            );
        app.world_mut().spawn((
            kuluu_render_core::components::IsSelf,
            kuluu_render_core::components::WorldEntity {
                id: SELF_ID,
                act_index: 1,
                kind: EntityKind::Pc,
            },
            Transform::default(),
        ));
        app.world_mut().spawn((
            OperatorCamera,
            Transform::from_xyz(55.3, 7.0, 223.5),
            Projection::Perspective(PerspectiveProjection::default()),
        ));
        app
    }

    fn push(app: &mut App, cue: CutsceneCue) {
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::Cutscene { cue });
    }

    fn camera(app: &mut App) -> Transform {
        *app.world_mut()
            .query_filtered::<&Transform, With<OperatorCamera>>()
            .single(app.world())
            .unwrap()
    }

    fn enter_scene(app: &mut App) {
        push(app, CutsceneCue::SceneMapLoad { map: 744 });
        app.world_mut().resource_mut::<CutsceneMode>().camera_locked = true;
        push(
            app,
            CutsceneCue::ActorPlace {
                actor: CutsceneActor::LocalPlayer,
                x: 0,
                y: 0,
                z: 0,
                heading: 0,
            },
        );
        app.update();
    }

    #[test]
    fn a_locked_scene_map_frames_the_placed_player_and_holds_it() {
        let mut app = app(8);
        enter_scene(&mut app);
        let cam = camera(&mut app);
        assert!(approx(cam.translation, race_framing(Some(8)).eye));
        let forward = cam.rotation * Vec3::NEG_Z;
        assert!(
            forward.x < -0.99,
            "camera looks back at the player: {forward:?}"
        );
        let held = app
            .world()
            .resource::<CutsceneCameraTasks>()
            .held()
            .unwrap();
        assert!(approx(held.eye, race_framing(Some(8)).eye));
    }

    #[test]
    fn an_unlocked_camera_or_no_scene_map_leaves_the_camera_alone() {
        let mut app = app(8);
        push(&mut app, CutsceneCue::SceneMapLoad { map: 744 });
        app.update();
        assert!(approx(
            camera(&mut app).translation,
            Vec3::new(55.3, 7.0, 223.5)
        ));

        let mut app = app_without_scene(8);
        enter_scene(&mut app);
        assert!(approx(
            camera(&mut app).translation,
            Vec3::new(55.3, 7.0, 223.5)
        ));
    }

    fn app_without_scene(race: u8) -> App {
        let mut app = app(race);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .event_scene_zone = None;
        app
    }

    /// A one-point world-space route that ends after `frames` frames.
    fn route(frames: f32) -> kuluu_render_effects::cutscene_camera::CutsceneCameraTask {
        let resource = ffxi_dat::camera::CameraResource {
            name: *b"chm3",
            attachment_info: 0,
            interp_factor: 0,
            flags: ffxi_dat::camera::CameraFlags::from_u16(0),
            smoothing: ffxi_dat::camera::CameraSmoothType::Linear,
            points: vec![ffxi_dat::camera::CameraControlPoint {
                position: [0.8, -1.6, 0.0],
                focal_length: 350.0,
                target: [0.0, -1.6, 0.0],
                roll: 0.0,
                param: [0.0; 3],
            }],
        };
        let current = kuluu_render_effects::cutscene_camera::CurrentCameraState {
            eye: Vec3::ZERO,
            target: Vec3::X,
            roll: 0.0,
            focal_length: 350.0,
        };
        let chase = kuluu_render_effects::cutscene_camera::default_chase_endpoint(
            &Transform::default(),
            None,
            None,
            None,
            false,
        );
        kuluu_render_effects::cutscene_camera::CutsceneCameraTask::start(
            &resource, frames, current, chase, None,
        )
    }

    #[test]
    fn a_camera_route_owns_the_scene_camera_until_the_scene_ends() {
        let mut app = app(8);
        enter_scene(&mut app);
        assert!(approx(
            camera(&mut app).translation,
            race_framing(Some(8)).eye
        ));

        // A head route starts, runs out, and leaves its close-up as the held frame.
        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .start(route(30.0));
        app.update();
        let close_up = Vec3::new(0.8, 1.6, 0.0);
        {
            let mut tasks = app.world_mut().resource_mut::<CutsceneCameraTasks>();
            while tasks.is_active() {
                tasks.advance(1.0, None);
            }
        }
        app.world_mut()
            .query_filtered::<&mut Transform, With<OperatorCamera>>()
            .single_mut(app.world_mut())
            .unwrap()
            .translation = close_up;
        app.update();
        assert!(
            approx(camera(&mut app).translation, close_up),
            "the race framing must not replace the route's close-up"
        );

        // The next scene draws the race framing again until its own route.
        app.world_mut().resource_mut::<CutsceneMode>().camera_locked = false;
        push(&mut app, CutsceneCue::SceneMapRestore);
        app.update();
        enter_scene(&mut app);
        assert!(approx(
            camera(&mut app).translation,
            race_framing(Some(8)).eye
        ));
    }

    #[test]
    fn the_scene_restore_gives_back_the_chase_rig() {
        let mut app = app(1);
        {
            let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
            chase.yaw = 0.7;
            chase.pitch = 0.2;
            chase.distance = 4.2;
        }
        enter_scene(&mut app);
        {
            // The camera row's offset (0x46 case 3) moves the rig inside the scene.
            let mut chase = app.world_mut().resource_mut::<ChaseCamera>();
            chase.yaw = 1.57;
            chase.distance = 4.0;
        }
        app.world_mut().resource_mut::<CutsceneMode>().camera_locked = false;
        push(&mut app, CutsceneCue::SceneMapRestore);
        app.update();
        let chase = app.world().resource::<ChaseCamera>();
        assert_eq!((chase.yaw, chase.pitch, chase.distance), (0.7, 0.2, 4.2));
        assert!(chase.snap_to_anchor);
        assert!(app.world().resource::<SceneMapCamera>().shown.is_none());
    }

    /// The MAPLOAD reset before a second scene start gives the camera back to
    /// the race framing, and it keeps the chase rig saved for the zone map.
    #[test]
    fn the_scene_reset_drops_the_framing_and_keeps_the_saved_rig() {
        let mut app = app(1);
        app.world_mut().resource_mut::<ChaseCamera>().yaw = 0.7;
        enter_scene(&mut app);
        assert!(app.world().resource::<SceneMapCamera>().shown.is_some());
        push(&mut app, CutsceneCue::SceneReset);
        app.update();
        let state = app.world().resource::<SceneMapCamera>();
        assert!(!state.route_owns_camera);
        assert_eq!(state.saved_chase.map(|rig| rig.yaw), Some(0.7));
    }
}
