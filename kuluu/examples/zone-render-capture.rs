//! Offline zone rendering through the production plugins. No account or server required.
//! Usage: zone-render-capture ZONE OUTPUT X Y Z LOOK_X LOOK_Y LOOK_Z
//! Coordinates use Bevy axes. Set FFXI_DAT_PATH to select the game install explicitly.
//! KULUU_CAPTURE_ALL_LODS=1 restores the former launcher LOD omission for comparison.
//! KULUU_CAPTURE_NO_FOG=1 exposes distant geometry for diagnostic overviews.
//! KULUU_CAPTURE_MARKER=X,Y,Z (Bevy axes) draws a small unlit magenta sphere there. It is
//! depth-tested, so it shows only where the zone mesh leaves a clear line of sight
//! (`scripts/emitter_sightlines.py` prints the value).
//! KULUU_CAPTURE_HOUR=H freezes the Vana'diel clock at hour H instead of noon.
use bevy::app::{AppExit, ScheduleRunnerPlugin};
use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::winit::WinitPlugin;
use kuluu_render::{SceneSource, ViewerPlugins};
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
    let hour = std::env::var("KULUU_CAPTURE_HOUR")
        .ok()
        .and_then(|h| h.parse().ok())
        .unwrap_or(12);
    let marker: Option<Vec3> = std::env::var("KULUU_CAPTURE_MARKER").ok().map(|m| {
        let v: Vec<f32> = m.split(',').map(|c| c.trim().parse().unwrap()).collect();
        assert_eq!(v.len(), 3, "KULUU_CAPTURE_MARKER=X,Y,Z");
        Vec3::new(v[0], v[1], v[2])
    });
    clock.freeze_at_day_hour_minute(
        12000,
        hour,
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
    .add_plugins(ViewerPlugins::<Offline>::default())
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
        move |mut commands: Commands,
              mut images: ResMut<Assets<Image>>,
              mut meshes: ResMut<Assets<Mesh>>,
              mut materials: ResMut<Assets<StandardMaterial>>| {
            if let Some(at) = marker {
                commands.spawn((
                    Mesh3d(meshes.add(Sphere::new(0.3))),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color: bevy::color::palettes::css::FUCHSIA.into(),
                        unlit: true,
                        ..default()
                    })),
                    Transform::from_translation(at),
                ));
            }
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
    .run();
}

fn capture(
    mut commands: Commands,
    mut capture: ResMut<Capture>,
    mut exit: MessageWriter<AppExit>,
    mut lods: Query<&mut Visibility, With<kuluu_render::dat_mzb::ZoneMeshLod>>,
    mut camera: Query<&mut Transform, With<kuluu_render::weather::ZoneViewCamera>>,
) {
    if std::env::var_os("KULUU_CAPTURE_ALL_LODS").is_some() {
        for mut visibility in &mut lods {
            *visibility = Visibility::Inherited;
        }
    }
    let elapsed = capture.started.elapsed().as_secs_f32();
    if elapsed > 18.0 && !capture.captured {
        eprintln!(
            "visible_lods={} total_lods={}",
            lods.iter().filter(|v| **v != Visibility::Hidden).count(),
            lods.iter().count()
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
