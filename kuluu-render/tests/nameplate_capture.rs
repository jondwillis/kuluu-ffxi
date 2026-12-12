use std::path::Path;
use std::sync::{Arc, Mutex};

use bevy::asset::RenderAssetUsages;
use bevy::camera::{visibility::RenderLayers, RenderTarget};
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy::render::view::{DebandDither, Tonemapping};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use kuluu_render::camera::OperatorCamera;
use kuluu_render::components::Nameplate;
use kuluu_render::nameplate::{ScreenSpaceNameplate, ScreenSpaceNameplateVisibility};

#[derive(Resource, Default)]
struct LegacyOcclusionTick(u32);

fn alternate_screen_space_occlusion(
    mut tick: ResMut<LegacyOcclusionTick>,
    mut labels: ScreenSpaceNameplateVisibility,
) {
    tick.0 += 1;
    for (_, mut visibility) in &mut labels {
        *visibility = if tick.0.is_multiple_of(3) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
}
use kuluu_render::nameplate_billboard::{NameplateBillboard, NameplateBillboardDebug};
use kuluu_render::nameplate_final_pass::{NameplateFinalPassPlugin, NAMEPLATE_PASS_DEBUG};

const SIZE: u32 = 256;

fn white_image() -> Image {
    Image::new_fill(
        Extent3d {
            width: 64,
            height: 16,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[255, 255, 255, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

fn save_ppm(path: &Path, rgba: &[u8]) {
    let mut bytes = format!("P6\n{SIZE} {SIZE}\n255\n").into_bytes();
    for pixel in rgba.as_chunks::<4>().0 {
        bytes.extend_from_slice(&pixel[..3]);
    }
    std::fs::write(path, bytes).unwrap();
}

#[test]
#[ignore = "Requires an explicit root-owned Metal capture lease"]
fn stable_nameplate_final_pass() {
    let output =
        std::env::var_os("KULUU_NAMEPLATE_CAPTURE_DIR").expect("explicit capture directory");
    let output = Path::new(&output);
    std::fs::create_dir_all(output).unwrap();
    let samples: u32 = std::env::var("KULUU_NAMEPLATE_CAPTURE_SAMPLES")
        .unwrap_or_else(|_| "1".into())
        .parse()
        .unwrap();
    let retarget = std::env::var("KULUU_NAMEPLATE_CAPTURE_RETARGET").is_ok_and(|v| v == "1");
    let pipelined = std::env::var("KULUU_NAMEPLATE_CAPTURE_PIPELINED").is_ok_and(|v| v == "1");
    let plugins = DefaultPlugins
        .set(WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::DontExit,
            ..default()
        })
        .set(bevy::render::RenderPlugin {
            render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                backends: Some(wgpu::Backends::METAL),
                ..default()
            })),
            synchronous_pipeline_compilation: true,
            ..default()
        })
        .disable::<WinitPlugin>()
        .disable::<bevy::audio::AudioPlugin>();
    let mut app = App::new();
    if pipelined {
        app.add_plugins(plugins);
    } else {
        app.add_plugins(plugins.disable::<PipelinedRenderingPlugin>());
    }
    app.init_resource::<NameplateBillboardDebug>()
        .add_plugins(NameplateFinalPassPlugin);
    if std::env::var("KULUU_NAMEPLATE_CAPTURE_LEGACY").is_ok_and(|v| v == "1") {
        app.init_resource::<LegacyOcclusionTick>()
            .add_systems(Update, alternate_screen_space_occlusion);
    }
    app.finish();
    app.cleanup();
    let target = {
        let mut image = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        app.world_mut().resource_mut::<Assets<Image>>().add(image)
    };
    let alternate_target = {
        let mut image = Image::new_target_texture(SIZE, SIZE, TextureFormat::Bgra8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        app.world_mut().resource_mut::<Assets<Image>>().add(image)
    };
    let captures = Arc::new(Mutex::new(Vec::new()));
    let camera = app
        .world_mut()
        .spawn((
            OperatorCamera,
            Camera3d {
                depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT
                    | TextureUsages::TEXTURE_BINDING)
                    .into(),
                ..default()
            },
            Camera {
                clear_color: Color::srgb(0.02, 0.03, 0.04).into(),
                ..default()
            },
            RenderTarget::Image(target.clone().into()),
            Transform::from_xyz(0.0, 0.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
            if samples == 1 {
                Msaa::Off
            } else {
                Msaa::Sample4
            },
            Tonemapping::None,
            DebandDither::Disabled,
            RenderLayers::layer(0),
        ))
        .id();
    if std::env::var("KULUU_NAMEPLATE_CAPTURE_HDR").is_ok_and(|v| v == "1") {
        app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    }
    let image = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(white_image());
    let material = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color_texture: Some(image),
            unlit: true,
            alpha_mode: AlphaMode::Premultiplied,
            ..default()
        });
    let plate = app
        .world_mut()
        .spawn((
            Nameplate {
                entity_id: 1,
                kind: kuluu_snapshot::EntityKind::Pc,
            },
            NameplateBillboard {
                entity_id: 1,
                kind: kuluu_snapshot::EntityKind::Pc,
                base_name: "Probe".into(),
                rastered: None,
                last_alpha: 1.0,
                next_key_check_frame: 0,
            },
            MeshMaterial3d(material.clone()),
            Transform::from_scale(Vec3::new(2.0, 0.5, 1.0)),
            Visibility::Visible,
            RenderLayers::layer(4),
        ))
        .id();
    app.world_mut().spawn((
        Nameplate {
            entity_id: 2,
            kind: kuluu_snapshot::EntityKind::Pc,
        },
        ScreenSpaceNameplate,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(2.0),
            top: Val::Px(2.0),
            width: Val::Px(8.0),
            height: Val::Px(8.0),
            ..default()
        },
        BackgroundColor(Color::srgb(0.0, 0.4, 0.6)),
        Visibility::Inherited,
    ));
    let mesh = app
        .world_mut()
        .resource_mut::<Assets<Mesh>>()
        .add(Cuboid::new(5.0, 5.0, 0.25));
    let wall_mat = app
        .world_mut()
        .resource_mut::<Assets<StandardMaterial>>()
        .add(StandardMaterial {
            base_color: Color::srgb(0.1, 0.06, 0.08),
            unlit: true,
            ..default()
        });
    let wall = app
        .world_mut()
        .spawn((
            Mesh3d(mesh),
            MeshMaterial3d(wall_mat),
            Transform::from_xyz(0.0, 0.0, -2.0),
        ))
        .id();
    let output_pixels = Arc::new(Mutex::new(None));
    let capture = output_pixels.clone();
    if !retarget {
        app.world_mut()
            .spawn(Readback::texture(target.clone()))
            .observe(move |event: On<ReadbackComplete>| {
                *capture.lock().unwrap() = Some(event.data.clone());
            });
    }
    let mut warmed_ids = std::collections::HashMap::new();
    let mut metrics =
        String::from("frame,white,draws,hidden,pipeline,format,samples,pipeline_id\n");
    let mut started = false;
    let mut seen = 0;
    for frame in 0..100 {
        if retarget {
            let alternate = (20..40).contains(&frame) || (frame >= 40 && frame % 2 == 1);
            let image = if alternate {
                alternate_target.clone()
            } else {
                target.clone()
            };
            *app.world_mut().get_mut::<RenderTarget>(camera).unwrap() =
                RenderTarget::Image(image.clone().into());
            let captured = captures.clone();
            app.world_mut().spawn(Screenshot::image(image)).observe(
                move |event: On<ScreenshotCaptured>| {
                    let rgba = event.image.clone().try_into_dynamic().unwrap().to_rgba8();
                    captured.lock().unwrap().push((frame, rgba.into_raw()));
                },
            );
        }
        *app.world_mut().get_mut::<Transform>(camera).unwrap() = Transform::from_xyz(
            if frame < 30 {
                0.0
            } else {
                (frame as f32 * 0.07).sin() * 0.05
            },
            0.0,
            5.0,
        )
        .looking_at(Vec3::ZERO, Vec3::Y);
        if frame == 65 {
            app.world_mut()
                .get_mut::<Transform>(wall)
                .unwrap()
                .translation
                .z = 1.0;
        }
        if frame == 85 {
            app.world_mut()
                .get_mut::<Transform>(wall)
                .unwrap()
                .translation
                .z = -2.0;
            *app.world_mut().get_mut::<Visibility>(plate).unwrap() = Visibility::Hidden;
        }
        if frame < 60 && frame % 11 == 10 {
            let next = app
                .world_mut()
                .resource_mut::<Assets<Image>>()
                .add(white_image());
            app.world_mut()
                .resource_mut::<Assets<StandardMaterial>>()
                .get_mut(&material)
                .unwrap()
                .base_color_texture = Some(next);
        }
        app.update();
        app.world()
            .resource::<RenderDevice>()
            .wgpu_device()
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .unwrap();
        if retarget {
            let dbg = NAMEPLATE_PASS_DEBUG.lock().unwrap().cur;
            metrics.push_str(&format!(
                "{frame},pending,{},{},{},{:?},{},{:?}\n",
                dbg.draws,
                dbg.hidden,
                dbg.pipeline_ready,
                dbg.target_fmt,
                dbg.samples,
                dbg.pipeline_id
            ));
            std::fs::write(output.join("metrics.csv"), &metrics).unwrap();
            if frame < 40 && dbg.pipeline_ready {
                warmed_ids.insert((dbg.target_fmt, dbg.samples), dbg.pipeline_id);
            }
            // Pipelined app.update() can return before the current render tick completes.
            // The completed screenshot receipts below own the visibility assertion.
            if !pipelined && (40..60).contains(&frame) {
                assert!(
                    dbg.pipeline_ready,
                    "warmed pipeline not ready on frame {frame}"
                );
                assert_eq!(
                    warmed_ids.get(&(dbg.target_fmt, dbg.samples)),
                    Some(&dbg.pipeline_id),
                    "warmed pipeline ID changed on frame {frame}"
                );
                assert!(dbg.pipeline_id.is_some());
            }
        }
        if let Some(pixels) = output_pixels.lock().unwrap().take() {
            let white = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] > 240 && p[1] > 240 && p[2] > 240)
                .count();
            let dbg = NAMEPLATE_PASS_DEBUG.lock().unwrap().cur;
            metrics.push_str(&format!(
                "{frame},{white},{},{},{},{:?},{},{:?}\n",
                dbg.draws,
                dbg.hidden,
                dbg.pipeline_ready,
                dbg.target_fmt,
                dbg.samples,
                dbg.pipeline_id
            ));
            save_ppm(&output.join(format!("frame-{frame:03}.ppm")), &pixels);
            std::fs::write(output.join("metrics.csv"), &metrics).unwrap();
            if white > 100 {
                started = true;
            }
            if started && frame < 60 {
                assert!(
                    white > 100,
                    "visible nameplate disappeared on frame {frame}: {white} pixels"
                );
                seen += 1;
            }
            if frame > 80 {
                assert_eq!(white, 0, "wall no longer occludes nameplate");
            }
        }
    }
    if retarget {
        for _ in 0..8 {
            app.update();
            app.world()
                .resource::<RenderDevice>()
                .wgpu_device()
                .poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: Some(std::time::Duration::from_secs(10)),
                })
                .unwrap();
        }
        let mut captures = captures.lock().unwrap();
        captures.sort_by_key(|(frame, _)| *frame);
        let mut receipts = String::from("admission_frame,white\n");
        let mut missing = Vec::new();
        for (frame, pixels) in captures.iter() {
            let white = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] > 240 && p[1] > 240 && p[2] > 240)
                .count();
            receipts.push_str(&format!("{frame},{white}\n"));
            save_ppm(&output.join(format!("frame-{frame:03}.ppm")), pixels);
            if (40..60).contains(frame) {
                seen += 1;
                if white <= 100 {
                    missing.push(*frame);
                }
            }
        }
        std::fs::write(output.join("receipts.csv"), receipts).unwrap();
        assert_eq!(seen, 20, "missing retarget completion receipts");
        assert!(
            missing.is_empty(),
            "warmed retarget nameplates missing on frames {missing:?}"
        );
    } else {
        assert!(seen >= 30, "insufficient visible readbacks: {seen}");
    }
}
