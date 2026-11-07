//! Replays a recorded player path through the free camera (`resolve_camera`) headless, against the
//! zone's real MZB camera collision, and prints the eye per frame, so a reference recording can be
//! compared with Kuluu's camera without a live session or matched input.
//!
//! Usage: zz-camera-replay <zone_id> <recording> <anchor_rise>
//!
//! The recording has one frame per line: `clock px py pz eye_x eye_y eye_z ...` in wire coordinates
//! (y is height, growing down), with lines starting `#` skipped. The player columns must be the
//! input position, not the reference's eased actor position: the camera applies that easing itself.
//! The first frame's eye seeds the
//! camera bearing. The camera then settles behind the still player, and each later frame moves the
//! player and steps the camera by that frame's clock delta. `anchor_rise` is the recorded actor's
//! focus height above its feet; the player is raised so that the model-less fallback anchor lands
//! there. Output lines are `t eye_x eye_y eye_z` in wire coordinates, t from the first frame.

use bevy::prelude::*;
use bevy::tasks::AsyncComputeTaskPool;
use bevy::time::TimeUpdateStrategy;
use kuluu::view_native::camera_collision::resolve_camera;
use kuluu::view_native::collision_bvh::{CollisionBvh, ZoneCollisionBvh};
use kuluu_render::components::IsSelf;
use kuluu_render::dat_mzb::{build_collision_geometry, load_mzb_placed, MzbCollisionGeometry};
use kuluu_render::snapshot::SceneState;
use kuluu_render::{third_person_anchor_y, CameraMode, ChaseCamera, OperatorCamera};
use std::time::Duration;

/// Frames the camera settles behind the still player before the path starts.
const SETTLE_FRAMES: usize = 90;

/// A wire position as a Kuluu world point: height and depth flip.
fn world(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x as f32, -y as f32, -z as f32)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [zone, path, rise] = args.as_slice() else {
        eprintln!("usage: zz-camera-replay <zone_id> <recording> <anchor_rise>");
        std::process::exit(2);
    };
    let zone_id: u16 = zone.parse().expect("zone id");
    let rise: f32 = rise.parse().expect("anchor rise");
    let frames: Vec<Vec<f64>> = std::fs::read_to_string(path)
        .expect("recording")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(|line| {
            line.split_whitespace()
                .take(7)
                .map(|v| v.parse().expect("number"))
                .collect()
        })
        .collect();
    assert!(frames.len() > 1, "the recording needs two frames");

    AsyncComputeTaskPool::get_or_init(Default::default);
    let file_id = ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(zone_id), None)
        .expect("zone -> mzb file id");
    let root = ffxi_dat::DatRoot::from_env_or_default()
        .expect("an FFXI install (kuluu install use NAME, or FFXI_DAT_PATH)");
    let (submeshes, instances) = load_mzb_placed(&root, file_id, None).expect("load_mzb_placed");
    let geom = MzbCollisionGeometry::from_block(build_collision_geometry(
        &submeshes,
        &instances,
        Some(file_id),
    ));
    let bvh = CollisionBvh::from_world_triangles(geom.camera_triangles());

    let lift = Vec3::Y * (rise - third_person_anchor_y(None));
    let player = |f: &[f64]| world(f[1], f[2], f[3]) + lift;
    let first = &frames[0];
    let to_eye = world(first[4], first[5], first[6]) - world(first[1], first[2], first[3]);

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 30.0,
        )))
        .insert_resource(CameraMode::Chase)
        .insert_resource(kuluu_render::GraphicsSettings {
            camera_spring: true,
            ..Default::default()
        })
        .insert_resource(SceneState::default())
        .insert_resource(ZoneCollisionBvh(Some(bvh)))
        .insert_resource(kuluu_render::camera::CameraStepSmoothing::default())
        .init_resource::<kuluu_render::cutscene::CutsceneMode>()
        .init_resource::<kuluu_render::lock_on::LockOn>()
        .init_resource::<kuluu_render::ViewFov>()
        .insert_resource(ChaseCamera {
            yaw: to_eye.x.atan2(to_eye.z),
            synced_initial: true,
            snap_to_anchor: true,
            ..Default::default()
        })
        .add_systems(Update, resolve_camera);
    let me = app
        .world_mut()
        .spawn((IsSelf, Transform::from_translation(player(first))))
        .id();
    let cam = app
        .world_mut()
        .spawn((OperatorCamera, Transform::default()))
        .id();
    for _ in 0..SETTLE_FRAMES {
        app.update();
    }

    let eye = |app: &App| app.world().get::<Transform>(cam).unwrap().translation;
    let print = |t: f64, at: Vec3| println!("{t:.4} {:.4} {:.4} {:.4}", at.x, -at.y, -at.z);
    print(0.0, eye(&app));
    for pair in frames.windows(2) {
        let dt = pair[1][0] - pair[0][0];
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            dt.max(1e-4),
        )));
        app.world_mut()
            .get_mut::<Transform>(me)
            .unwrap()
            .translation = player(&pair[1]);
        app.update();
        print(pair[1][0] - first[0], eye(&app));
    }
}
