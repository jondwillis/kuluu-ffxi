//! The Chase Cam swing inside the free eye's ticks, against stored reference traces.

use super::*;

/// A render frame of the test apps.
const TEST_FRAME: std::time::Duration = std::time::Duration::from_micros(16_667);

/// The free eye of one stored reference trace, run through the Chase Cam swing and the band on
/// whole 30 FPS frames. The eye is seeded once and never corrected.
struct SwingReplay {
    eye: Vec3,
    height: Option<EyeHeight>,
    gate: SwingGate,
}

impl SwingReplay {
    fn new(eye: Vec3, look: Vec3, gate: SwingGate) -> Self {
        let height = Some(EyeHeight {
            gap: (eye.y - look.y).abs(),
            holdoff: 0.0,
        });
        Self { eye, height, gate }
    }

    /// One frame at reference body heading `heading`, with the first follow stage at `lead`.
    /// Returns the camera yaw in the reference's sense.
    fn frame(&mut self, look: Vec3, heading: f32, lead: Vec3) -> f32 {
        let (eye, height) = follow_free_eye_band(
            self.eye,
            look,
            2.0 / super::super::input::RETAIL_MOVE_TICKS_PER_SEC,
            Vec3::Z,
            self.height,
            FreeBand {
                tilted: false,
                outer_pull: true,
            },
            EyeTicks {
                freeze: &mut 0.0,
                swing: Some(ChaseSwing {
                    behind: -Vec2::from_angle(heading),
                    lead,
                    gate: &mut self.gate,
                }),
            },
        );
        self.eye = eye;
        self.height = Some(height);
        let to_eye = eye - look;
        continuous_yaw(0.0, -std::f32::consts::FRAC_PI_2 - to_eye.x.atan2(to_eye.z))
    }
}

/// Stored reference backward walk under Chase Cam, one row per frame: look point, body heading,
/// eye and camera yaw, in Bevy axes
/// (docs/chase-cam-follow-law-implement-d433-w16-20261225.json).
#[test]
fn chase_swing_follows_the_reference_backward_walk() {
    #[rustfmt::skip]
    const FRAMES: [([f32; 3], f32, [f32; 3], f32); 14] = [
        ([-426.0, 51.2818, -375.0], 0.0, [-430.0, 52.7815, -375.0], 0.0),
        ([-426.0174, 51.2803, -374.9999], 0.73577, [-429.9588, 52.7815, -375.1407], 0.0357),
        ([-426.0578, 51.2767, -375.0005], 1.30357, [-429.8203, 52.7815, -375.3316], 0.0878),
        ([-426.1218, 51.271, -375.0026], 1.7447, [-429.6039, 52.7815, -375.508], 0.1441),
        ([-426.2071, 51.2632, -375.0075], 2.08979, [-429.3456, 52.7815, -375.6419], 0.1994),
        ([-426.3099, 51.2538, -375.0162], 2.36173, [-429.3456, 52.7815, -375.6419], 0.2033),
        ([-426.4272, 51.243, -375.029], 2.57503, [-429.3497, 52.7815, -375.6427], 0.207),
        ([-426.5564, 51.231, -375.0454], 2.74186, [-429.3826, 52.7815, -375.6498], 0.2107),
        ([-426.6945, 51.2181, -375.0649], 2.87209, [-429.4396, 52.7815, -375.6622], 0.2142),
        ([-426.8398, 51.2045, -375.0871], 2.97373, [-429.5168, 52.7815, -375.6793], 0.2177),
        ([-426.9904, 51.1904, -375.1115], 3.05295, [-429.6107, 52.7815, -375.7004], 0.2211),
        ([-427.1448, 51.1759, -375.1375], 3.11476, [-429.7192, 52.7823, -375.7251], 0.2244),
        ([-427.3026, 51.1609, -375.165], -3.11993, [-429.8463, 52.7897, -375.7546], 0.2278),
        ([-427.4628, 51.1465, -375.1937], -3.08219, [-429.9837, 52.8002, -375.787], 0.2311),
    ];
    let (look, _, eye, _) = FRAMES[0];
    let mut replay = SwingReplay::new(eye.into(), look.into(), SwingGate::default());
    for (frame, (look, heading, _, cam_yaw)) in FRAMES.into_iter().enumerate().skip(1) {
        let yaw = replay.frame(look.into(), heading, Vec3::ZERO);
        assert!(
            continuous_yaw(0.0, yaw - cam_yaw).abs() < 0.001,
            "frame {frame}: {yaw} != {cam_yaw}"
        );
    }
}

/// Stored reference walk away from a camera that the camera key had turned: player ground
/// position, then the columns of the backward walk. The walk starts on the third row. The gate
/// lets one swing tick through, on the ninth row, which leaves the eye in the window's near edge.
#[test]
fn chase_swing_waits_after_a_camera_turn_as_the_reference_does() {
    #[rustfmt::skip]
    const FRAMES: [([f32; 2], [f32; 3], f32, [f32; 3], f32); 16] = [
        ([-425.9999, -374.9999], [-426.0, 51.2818, -375.0], 0.0, [-428.6766, 52.7815, -377.9725], 0.8377),
        ([-425.9999, -374.9999], [-426.0, 51.2818, -375.0], 0.0, [-428.6766, 52.7815, -377.9725], 0.8377),
        ([-425.8795, -374.8737], [-425.9876, 51.2833, -374.9871], 0.18952, [-428.6766, 52.7829, -377.9725], 0.8376),
        ([-425.7625, -374.7511], [-425.9592, 51.2866, -374.9573], 0.33466, [-428.6766, 52.7862, -377.9725], 0.8373),
        ([-425.6422, -374.6248], [-425.9145, 51.2918, -374.9104], 0.44582, [-428.6766, 52.7915, -377.9725], 0.8369),
        ([-425.5253, -374.5021], [-425.8553, 51.2987, -374.8483], 0.53102, [-428.6766, 52.7983, -377.9725], 0.8363),
        ([-425.4085, -374.3793], [-425.784, 51.3069, -374.7735], 0.59634, [-428.6766, 52.8065, -377.9725], 0.8357),
        ([-425.2917, -374.2564], [-425.7028, 51.3158, -374.6883], 0.64641, [-428.6766, 52.8154, -377.9725], 0.835),
        ([-425.1749, -374.1335], [-425.6137, 51.3254, -374.5947], 0.68485, [-428.6929, 52.825, -377.964], 0.8304),
        ([-425.0543, -374.0072], [-425.518, 51.3355, -374.4941], 0.71414, [-428.6929, 52.8352, -377.964], 0.8298),
        ([-424.9373, -373.8846], [-425.4172, 51.3461, -374.3883], 0.7365, [-428.6929, 52.8457, -377.964], 0.8292),
        ([-424.8204, -373.7617], [-425.3126, 51.357, -374.2785], 0.75363, [-428.6929, 52.8566, -377.964], 0.8286),
        ([-424.7035, -373.6388], [-425.2051, 51.3681, -374.1656], 0.76685, [-428.6929, 52.8677, -377.964], 0.828),
        ([-424.5867, -373.5159], [-425.0954, 51.3794, -374.0504], 0.77699, [-428.6929, 52.879, -377.964], 0.8275),
        ([-424.47, -373.3928], [-424.984, 51.3908, -373.9333], 0.78485, [-428.6929, 52.8905, -377.964], 0.827),
        ([-424.3534, -373.2697], [-424.8714, 51.4024, -373.8149], 0.79102, [-428.6929, 52.902, -377.964], 0.8265),
    ];
    let ground = |p: [f32; 2]| Vec3::new(p[0], 0.0, p[1]);
    let (player, look, _, eye, _) = FRAMES[0];
    let (mut lead, mut focus) = (ground(player), ground(player));
    let mut replay = SwingReplay::new(eye.into(), look.into(), SwingGate::closed(lead));
    for (frame, (player, look, heading, eye, cam_yaw)) in FRAMES.into_iter().enumerate().skip(1) {
        let seconds = 2.0 / super::super::input::RETAIL_MOVE_TICKS_PER_SEC;
        (lead, focus) = follow_focus(lead, focus, ground(player), seconds);
        let yaw = replay.frame(look.into(), heading, lead);
        assert!(
            continuous_yaw(0.0, yaw - cam_yaw).abs() < 0.001,
            "frame {frame}: {yaw} != {cam_yaw}"
        );
        let off = Vec2::new(replay.eye.x - eye[0], replay.eye.z - eye[2]).length();
        assert!(off < 0.001, "frame {frame}: eye {} != {eye:?}", replay.eye);
    }
}

/// The camera solved on a terrain frame reads the body yaw that the same frame stepped.
#[test]
fn chase_cam_reads_this_terrain_frames_body_yaw() {
    use kuluu_render::combat_stance::{SelfMoveIntent, SelfPublishedFacing};
    use kuluu_render::components::CurrRenderPos;
    use kuluu_render::scene::{
        self_terrain_facing_system, self_visual_yaw_system, SelfFacingHistory, SelfMotionCadence,
        SelfTerrainFacingSystems,
    };

    let period = 2.0 / super::super::input::RETAIL_MOVE_TICKS_PER_SEC;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, CameraTerrainFramePlugin))
        .insert_resource(State::new(crate::view_native::AppPhase::InGame))
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(TEST_FRAME))
        .insert_resource(CameraMode::Chase)
        .insert_resource(CameraView::ChaseCam)
        .insert_resource(kuluu_render::GraphicsSettings::default())
        .init_resource::<kuluu_render::CameraPreferences>()
        .insert_resource(SceneState::default())
        .init_resource::<ZoneCollisionBvh>()
        .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
        .init_resource::<kuluu_render::cutscene::CutsceneMode>()
        .init_resource::<kuluu_render::lock_on::LockOn>()
        .init_resource::<kuluu_render::ViewFov>()
        .init_resource::<SelfMoveIntent>()
        .init_resource::<SelfPublishedFacing>()
        .init_resource::<SelfFacingHistory>()
        .insert_resource(SelfMotionCadence {
            enabled: true,
            period,
            span: period,
            ..Default::default()
        })
        .insert_resource(ChaseCamera {
            synced_initial: true,
            yaw: -std::f32::consts::FRAC_PI_2,
            ..Default::default()
        })
        .add_systems(
            FixedUpdate,
            self_terrain_facing_system.in_set(SelfTerrainFacingSystems),
        )
        .add_systems(Update, (self_visual_yaw_system, resolve_camera).chain());
    let player = app
        .world_mut()
        .spawn((IsSelf, Transform::default(), CurrRenderPos(Vec3::ZERO)))
        .id();
    app.world_mut()
        .spawn((OperatorCamera, Transform::default()));
    app.update();
    app.update();
    let before = app.world().resource::<ChaseCamera>().yaw;

    // One terrain frame straight back, toward the camera.
    let back = Vec3::new(-0.17, 0.0, 0.0);
    app.world_mut().get_mut::<CurrRenderPos>(player).unwrap().0 = back;
    app.insert_resource(SelfMoveIntent {
        moving: true,
        travel: Vec2::new(back.x, back.z),
        ..Default::default()
    });
    {
        let mut cadence = app.world_mut().resource_mut::<SelfMotionCadence>();
        cadence.frames += 1;
        cadence.advanced = true;
        cadence.record(Vec2::new(back.x, back.z), Vec2::new(back.x, back.z));
    }
    app.world_mut().run_schedule(FixedUpdate);
    let turned = app.world().resource::<ChaseCamera>().yaw - before;
    assert!(turned.abs() > 0.02, "the swing read a stale body: {turned}");
}
