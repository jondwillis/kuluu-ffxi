//! Offline zone rendering through the production plugins. No account or server required.
//! Usage: zone-render-capture ZONE OUTPUT X Y Z LOOK_X LOOK_Y LOOK_Z
//! Coordinates use Bevy axes. Set FFXI_DAT_PATH to select the game install explicitly.
//! KULUU_CAPTURE_ALL_LODS=1 restores the former launcher LOD omission for comparison.
//! KULUU_CAPTURE_NO_FOG=1 exposes distant geometry for diagnostic overviews.
//! KULUU_CAPTURE_NO_RECONSTRUCTED_WATER=1 isolates authored MMB water.
use bevy::app::{AppExit, ScheduleRunnerPlugin};
use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::winit::WinitPlugin;
use kuluu_render::{SceneSource, ViewerCorePlugin};
use kuluu_snapshot::{SceneDelta, SceneSnapshot, ViewerEvent};
use std::{path::PathBuf, time::Duration};

#[derive(Resource)]
struct Offline;
impl SceneSource for Offline {
    fn poll_snapshot(&mut self) -> Option<Box<SceneSnapshot>> {
        None
    }
    fn drain_deltas(&mut self) -> Vec<SceneDelta> {
        vec![]
    }
    fn drain_events(&mut self) -> Vec<ViewerEvent> {
        vec![]
    }
}

#[derive(Resource)]
struct Capture {
    image: Handle<Image>,
    path: PathBuf,
    started: std::time::Instant,
    captured: bool,
    shifted: bool,
    eye: Vec3,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert_eq!(args.len(), 8, "ZONE OUTPUT X Y Z LOOK_X LOOK_Y LOOK_Z");
    let zone = args[0].parse().unwrap();
    let output = PathBuf::from(&args[1]);
    let point = |start: usize| {
        Vec3::new(
            args[start].parse().unwrap(),
            args[start + 1].parse().unwrap(),
            args[start + 2].parse().unwrap(),
        )
    };
    let (eye, look) = (point(2), point(5));
    eprintln!("zone={zone} eye={eye:?} look={look:?} output={output:?}");
    let mut scene = kuluu_render::SceneState::default();
    scene.snapshot.zone_id = Some(zone);
    let root = ffxi_dat::DatRoot::from_env_or_default()
        .unwrap()
        .with_overlays(vec![]);
    let root = std::sync::Arc::new(root);
    let mut clock = kuluu_render::vana_time::VanaClock::default();
    clock.freeze_at_day_hour_minute(
        12000,
        12,
        0,
        kuluu_render::vana_time::ClockHoldOrigin::DebugRow,
    );
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: bevy::window::ExitCondition::DontExit,
                ..default()
            })
            .disable::<WinitPlugin>(),
    )
    .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::from_millis(16)))
    .insert_resource(scene)
    .add_plugins(ViewerCorePlugin::<Offline>::default())
    .insert_resource(kuluu_render::dat_root::SharedDatRoot(Some(root.clone())))
    .insert_resource(kuluu_render::ffxi_actor_render::ActorDatRoot(Some(root)))
    .insert_resource(clock)
    .insert_resource(kuluu_render::hud::HudPanels {
        fog_off: std::env::var_os("KULUU_CAPTURE_NO_FOG").is_some(),
        ..default()
    })
    .init_resource::<kuluu_render::MousePointer>()
    .init_resource::<kuluu_render::CursorLockRequest>()
    .init_resource::<kuluu_render::ChaseCamera>()
    .init_resource::<kuluu_render::hud::map_screen::MapMarkers>()
    .init_resource::<kuluu_render::hud::graphics_debug::GraphicsDebugState>()
    .add_systems(Startup, kuluu_render::setup_world)
    .add_systems(
        Startup,
        move |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
            let mut image = Image::new_fill(
                Extent3d {
                    width: 1280,
                    height: 720,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                &[0, 0, 0, 255],
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::default(),
            );
            image.texture_descriptor.usage |=
                TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
            let image = images.add(image);
            commands.spawn((
                Camera3d::default(),
                Camera {
                    clear_color: Color::srgb(0.4, 0.4, 0.4).into(),
                    ..default()
                },
                RenderTarget::Image(image.clone().into()),
                kuluu_render::weather::ZoneViewCamera,
                Transform::from_translation(eye).looking_at(look, Vec3::Y),
            ));
            commands.insert_resource(Capture {
                image,
                path: output.clone(),
                started: std::time::Instant::now(),
                captured: false,
                shifted: false,
                eye,
            });
        },
    )
    .add_systems(
        Update,
        capture.after(kuluu_render::dat_mzb::select_zone_mmb_lod),
    )
    .add_systems(
        Update,
        isolate_authored_water.after(kuluu_render::dat_mzb::spawn_zone_water),
    )
    .run();
}

fn isolate_authored_water(
    mut water: Query<&mut Visibility, With<kuluu_render::dat_mzb::WaterPlane>>,
) {
    if std::env::var_os("KULUU_CAPTURE_NO_RECONSTRUCTED_WATER").is_some() {
        for mut visibility in &mut water {
            *visibility = Visibility::Hidden;
        }
    }
}

fn capture(
    mut commands: Commands,
    mut capture: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
    mut lods: Query<&mut Visibility, With<kuluu_render::dat_mzb::ZoneMeshLod>>,
    mut camera: Query<&mut Transform, With<kuluu_render::weather::ZoneViewCamera>>,
    water: Query<&Mesh3d, With<kuluu_render::dat_mzb::WaterPlane>>,
    meshes: Res<Assets<Mesh>>,
) {
    if std::env::var_os("KULUU_CAPTURE_ALL_LODS").is_some() {
        for mut visibility in &mut lods {
            *visibility = Visibility::Inherited;
        }
    }
    let elapsed = capture.started.elapsed().as_secs_f32();
    if elapsed > 18.0 && !capture.captured {
        eprintln!(
            "visible_lods={} total_lods={} water_meshes={} water_triangles={}",
            lods.iter().filter(|v| **v != Visibility::Hidden).count(),
            lods.iter().count(),
            water.iter().count(),
            water
                .iter()
                .filter_map(|h| meshes.get(&h.0))
                .filter_map(|m| m.indices())
                .map(|i| i.len() / 3)
                .sum::<usize>()
        );
        commands
            .spawn(Screenshot::image(capture.image.clone()))
            .observe(save_to_disk(capture.path.clone()));
        capture.captured = true;
    }
    if elapsed > 19.0 {
        for mut transform in &mut camera {
            transform.translation = capture.eye + Vec3::X * (2.0 * (elapsed - 19.0).min(1.0));
        }
    }
    if elapsed > 20.5 && !capture.shifted {
        let path = capture.path.with_file_name(format!(
            "{}-shifted.png",
            capture.path.file_stem().unwrap().to_string_lossy()
        ));
        commands
            .spawn(Screenshot::image(capture.image.clone()))
            .observe(save_to_disk(path));
        capture.shifted = true;
    }
    if elapsed > 22.0 {
        exit.write(AppExit::Success);
    }
}
