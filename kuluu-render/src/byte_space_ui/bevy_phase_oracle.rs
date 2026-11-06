use super::*;
use bevy::asset::RenderAssetUsages;
use bevy::camera::{RenderTarget, Viewport};
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::render::view::{DebandDither, Tonemapping};
use bevy::ui::UiTargetCamera;
use bevy::ui::widget::NodeImageMode;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use std::sync::{Arc, Mutex};

const SIZE: UVec2 = UVec2::new(64, 32);

#[test]
#[ignore = "Requires the root owner's explicit Metal GPU lease"]
fn actual_bevy_phase_preserves_order_two_layers_surroundings_and_optional_ownership() {
    for (use_2d, use_hdr) in [(false, false), (true, false), (false, true)] {
        let mut baseline_hdr = None;
        let mut selected_hdr = None;
        let baseline = render_fixture(false, use_2d, use_hdr, &mut baseline_hdr);
        let selected = render_fixture(true, use_2d, use_hdr, &mut selected_hdr);
        assert_eq!(baseline.len(), (SIZE.x * SIZE.y * 4) as usize);
        assert_eq!(selected.len(), baseline.len());
        for y in 0..SIZE.y {
            for x in 0..SIZE.x {
                let index = ((y * SIZE.x + x) * 4) as usize;
                let before: [u8; 3] = baseline[index..index + 3].try_into().unwrap();
                let in_first = (8..24).contains(&x) && (8..16).contains(&y);
                let in_second = (16..24).contains(&x) && (8..16).contains(&y);
                let in_foreground = (18..22).contains(&x) && (10..14).contains(&y);
                let mut expected = before;
                if in_first && !in_foreground {
                    expected[1] = expected[1].saturating_add(48);
                    expected[2] = expected[2].saturating_add(90);
                    if in_second {
                        expected[1] = expected[1].saturating_add(90);
                        expected[2] = expected[2].saturating_add(48);
                    }
                }
                assert_eq!(&selected[index..index + 3], &expected, "x={x} y={y}");
                assert_eq!(
                    selected[index], baseline[index],
                    "zero-red retention x={x} y={y}"
                );
                if !in_first || in_foreground {
                    assert_eq!(
                        &selected[index..index + 4],
                        &baseline[index..index + 4],
                        "unchanged surrounding pixel x={x} y={y}"
                    );
                }
                if use_hdr && (!in_first || in_foreground) {
                    let offset = ((y * SIZE.x + x) * 8) as usize;
                    assert_eq!(
                        &selected_hdr.as_ref().unwrap()[offset..offset + 8],
                        &baseline_hdr.as_ref().unwrap()[offset..offset + 8],
                        "untouched HDR bytes x={x} y={y}"
                    );
                }
            }
        }
    }
}

fn render_fixture(
    selected: bool,
    use_2d: bool,
    use_hdr: bool,
    hdr_bytes: &mut Option<Vec<u8>>,
) -> Vec<u8> {
    let mut app = headless_app(selected);

    let (target, ordinary, source) = {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        let mut target =
            Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba8UnormSrgb, None);
        target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let ordinary = Image::new(
            Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            vec![100, 50, 60, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        let source = Image::new(
            Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            vec![255; 4],
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        (images.add(target), images.add(ordinary), images.add(source))
    };
    let camera = app
        .world_mut()
        .spawn((
            Camera::default(),
            RenderTarget::Image(target.clone().into()),
            Transform::from_xyz(0.0, 0.0, 5.0),
        ))
        .id();
    if use_2d {
        app.world_mut().entity_mut(camera).insert(Camera2d);
    } else {
        app.world_mut().entity_mut(camera).insert((
            Camera3d::default(),
            Tonemapping::None,
            DebandDither::Disabled,
        ));
    }
    if use_hdr {
        app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    }
    let prepared = PreparedUiQuad {
        image: source,
        rect: Rect::new(0.0, 0.0, 1.0, 1.0),
        rotation: Rot2::IDENTITY,
        uvs: [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE],
        loaded_colors: [[97, 33, 33, 169]; 4],
        material: crate::ui_element_atlas::PreparedUiMaterial {
            alpha_blend_enabled: true,
            source_blend_factor: ffxi_dat::ui_element::BlendFactor::Texture,
            dest_blend_factor: ffxi_dat::ui_element::BlendFactor::Zero,
            blend_operation: ffxi_dat::ui_element::BlendFactor::Frame,
        },
    };
    app.world_mut()
        .spawn((
            Node {
                width: Val::Px(64.0),
                height: Val::Px(32.0),
                ..default()
            },
            UiTargetCamera(camera),
        ))
        .with_children(|parent| {
            parent.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(64.0),
                    height: Val::Px(32.0),
                    ..default()
                },
                ImageNode {
                    image_mode: NodeImageMode::Stretch,
                    ..ImageNode::new(ordinary.clone())
                },
            ));
            parent.spawn((
                node(8.0, 8.0, 16.0, 8.0),
                ByteSpaceUiQuad {
                    prepared: prepared.clone(),
                    tint_argb: 0x8000_60b0,
                    blend: ByteSpaceUiBlend::SourceAlphaAdditive,
                },
            ));
            parent.spawn((
                node(16.0, 8.0, 8.0, 8.0),
                ByteSpaceUiQuad {
                    prepared,
                    tint_argb: 0x8000_b060,
                    blend: ByteSpaceUiBlend::SourceAlphaAdditive,
                },
            ));
            parent.spawn((
                node(18.0, 10.0, 4.0, 4.0),
                ImageNode {
                    image_mode: NodeImageMode::Stretch,
                    ..ImageNode::new(ordinary)
                },
            ));
        });
    let pixels = capture(&mut app, target.clone(), selected, Some([100, 50, 60]));
    assert_eq!(
        main_target(&app, camera).main_texture_format(),
        if use_hdr {
            TextureFormat::Rgba16Float
        } else {
            TextureFormat::Rgba8UnormSrgb
        }
    );
    if use_hdr {
        *hdr_bytes = Some(read_hdr_bytes(&app, camera));
    }
    let render = app.sub_app(RenderApp);
    let schedules = render.world().resource::<Schedules>();
    let names: Vec<_> = if use_2d {
        schedules
            .get(Core2d)
            .unwrap()
            .systems()
            .unwrap()
            .map(|(_, system)| system.name().to_string())
            .collect()
    } else {
        schedules
            .get(Core3d)
            .unwrap()
            .systems()
            .unwrap()
            .map(|(_, system)| system.name().to_string())
            .collect()
    };
    assert_eq!(
        names
            .iter()
            .filter(|name| name.contains("render_pass::ui_pass"))
            .count(),
        usize::from(!selected)
    );
    assert_eq!(
        names
            .iter()
            .filter(|name| name.contains("byte_space_ui_pass"))
            .count(),
        usize::from(selected)
    );
    assert_eq!(
        app.world()
            .get::<CameraMainTextureUsages>(camera)
            .unwrap()
            .0
            .contains(TextureUsages::COPY_DST),
        selected
    );
    if selected {
        exercise_lifecycle(&mut app, &target, camera, &pixels);
    }
    pixels
}

fn node(x: f32, y: f32, width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(x),
        top: Val::Px(y),
        width: Val::Px(width),
        height: Val::Px(height),
        ..default()
    }
}

fn headless_app(selected: bool) -> App {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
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
            .disable::<PipelinedRenderingPlugin>()
            .disable::<bevy::log::LogPlugin>()
            .disable::<bevy::audio::AudioPlugin>(),
    );
    if selected {
        app.add_plugins(ByteSpaceUiPlugin);
    }
    app.finish();
    app.cleanup();
    assert_eq!(
        app.world().contains_resource::<ByteSpaceUiAvailable>(),
        selected
    );
    if selected {
        let capability = app.world().resource::<ByteSpaceUiAvailable>();
        assert!(capability.core_2d && capability.core_3d);
    }

    app
}

fn byte_pipelines_ready(app: &App) -> bool {
    let world = app.sub_app(RenderApp).world();
    let Some(gpu) = world.get_resource::<ByteSpaceGpu>() else {
        return false;
    };
    let Some(quads) = world.get_resource::<ExtractedQuads>() else {
        return false;
    };
    let Some(cache) = world.get_resource::<PipelineCache>() else {
        return false;
    };
    let Some(images) = world.get_resource::<RenderAssets<GpuImage>>() else {
        return false;
    };
    let hdr = quads.0.values().any(|quad| {
        world
            .get::<ViewTarget>(quad.camera)
            .is_some_and(|target| target.main_texture_format() == TextureFormat::Rgba16Float)
    });
    let conversions_ready = !hdr
        || gpu.conversions.is_some_and(|(seed, restore)| {
            cache.get_render_pipeline(seed).is_some()
                && cache.get_render_pipeline(restore).is_some()
        });
    conversions_ready
        && !quads.0.is_empty()
        && !gpu.pipelines.is_empty()
        && gpu
            .pipelines
            .values()
            .all(|id| cache.get_render_pipeline(*id).is_some())
        && quads
            .0
            .values()
            .all(|quad| images.get(quad.image).is_some())
}

fn capture(
    app: &mut App,
    target: Handle<Image>,
    required_byte: bool,
    first_pixel: Option<[u8; 3]>,
) -> Vec<u8> {
    let output = Arc::new(Mutex::new(None::<Vec<u8>>));
    let capture = output.clone();
    let readback = app
        .world_mut()
        .spawn(Readback::texture(target))
        .observe(move |event: On<ReadbackComplete>| {
            *capture.lock().unwrap() = Some(event.data.clone());
        })
        .id();
    let mut previous = None;
    let mut stable = 0;
    let mut last = None;
    for _ in 0..240 {
        app.update();
        app.world()
            .resource::<RenderDevice>()
            .wgpu_device()
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(30)),
            })
            .unwrap();
        let pixels = output.lock().unwrap().take();
        if let Some(pixels) = pixels {
            if required_byte && !byte_pipelines_ready(app) {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            }
            if let Some(expected) = first_pixel {
                if pixels.get(..3) != Some(&expected[..]) {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    continue;
                }
            }
            if previous.as_ref() == Some(&pixels) {
                stable += 1;
            } else {
                stable = 0;
            }
            previous = Some(pixels.clone());
            last = Some(pixels);
            if stable >= 2 {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        stable >= 2,
        "headless UI fixture did not settle with expected draws"
    );
    app.world_mut().despawn(readback);
    last.unwrap()
}

#[test]
#[ignore = "Requires the root owner's Metal GPU lease and explicit FFXI_DAT_PATH"]
fn actual_bevy_prepared_gauge_matches_all_36_observed_o17_rgb_endpoints() {
    for use_hdr in [false, true] {
        observed_endpoints(use_hdr);
    }
}

fn observed_endpoints(use_hdr: bool) {
    let path = std::env::var_os("KULUU_BYTE_SPACE_ORACLE_FIXTURE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
                "../artifacts/combat-vitals-byte-space-20261106/o17-observable-oracle-input.json",
            )
        });
    let fixture: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(
        fixture["source_sha256"].as_str().unwrap(),
        "d23962ebf5a662c7ddda58bd2c35b8b5386274664138aa5f2762fe4c34f55b9e"
    );
    let size = UVec2::new(
        fixture["viewport"][0].as_u64().unwrap() as u32,
        fixture["viewport"][1].as_u64().unwrap() as u32,
    );
    assert_eq!(size, UVec2::new(1280, 720));
    let mut app = headless_app(true);
    let root = crate::ui_element_atlas::UiElementDatRoot(Some(Arc::new(
        ffxi_dat::DatRoot::open(
            std::env::var_os("FFXI_DAT_PATH")
                .expect("set FFXI_DAT_PATH to the observed original UI resources"),
        )
        .unwrap()
        .with_overlays(Vec::new()),
    )));
    let mut atlas = crate::ui_element_atlas::UiElementAtlas::default();
    let prepared = atlas
        .ensure_prepared_element(
            "menu    windowps",
            97,
            &root,
            &mut app.world_mut().resource_mut::<Assets<Image>>(),
        )
        .expect("configured gauge resource is required");
    assert_eq!(prepared.len(), 1);
    assert_eq!(prepared[0].rect.size(), Vec2::new(64.0, 6.0));
    assert_eq!(
        prepared[0].loaded_colors,
        [
            [97, 33, 33, 169],
            [97, 33, 33, 169],
            [97, 25, 25, 145],
            [97, 25, 25, 145]
        ]
    );
    let mut before = [17, 23, 31, 255].repeat((size.x * size.y) as usize);
    let roles = fixture["roles"].as_object().unwrap();
    let mut sample_count = 0;
    for role in roles.values() {
        for sample in role["samples"].as_array().unwrap() {
            let x = sample["x"].as_u64().unwrap() as u32;
            let y = sample["y"].as_u64().unwrap() as u32;
            let index = ((y * size.x + x) * 4) as usize;
            for channel in 0..3 {
                before[index + channel] = sample["before"][channel].as_u64().unwrap() as u8;
            }
            sample_count += 1;
        }
    }
    assert_eq!(sample_count, 36);
    let (target, backdrop) = {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        let mut target =
            Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
        target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let mut backdrop = Image::new(
            Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            before,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        backdrop.sampler = bevy::image::ImageSampler::nearest();
        (images.add(target), images.add(backdrop))
    };
    let camera = app
        .world_mut()
        .spawn((
            Camera3d::default(),
            Tonemapping::None,
            DebandDither::Disabled,
            RenderTarget::Image(target.clone().into()),
            Transform::from_xyz(0.0, 0.0, 5.0),
        ))
        .id();
    if use_hdr {
        app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    }
    let mut drawn = Vec::new();
    let mut ordinary_probe = None;
    app.world_mut()
        .spawn((
            Node {
                width: Val::Px(size.x as f32),
                height: Val::Px(size.y as f32),
                ..default()
            },
            UiTargetCamera(camera),
        ))
        .with_children(|parent| {
            parent.spawn((
                node(0.0, 0.0, size.x as f32, size.y as f32),
                ImageNode {
                    image_mode: NodeImageMode::Stretch,
                    ..ImageNode::new(backdrop)
                },
            ));
            ordinary_probe = Some(parent.spawn(node(41.0, 66.0, 29.4400024, 6.0)).id());
            for (name, tint_key, blend) in [
                ("hp", "hp_modulation", ByteSpaceUiBlend::Opaque),
                ("mp", "mp_modulation", ByteSpaceUiBlend::Opaque),
                (
                    "low_tp",
                    "tp_modulation",
                    ByteSpaceUiBlend::SourceAlphaAdditive,
                ),
            ] {
                let rect: [f32; 4] =
                    std::array::from_fn(|i| roles[name]["rect"][i].as_f64().unwrap() as f32);
                let entity = parent
                    .spawn((
                        node(rect[0], rect[1], rect[2] - rect[0], rect[3] - rect[1]),
                        ByteSpaceUiQuad {
                            prepared: prepared[0].clone(),
                            tint_argb: fixture[tint_key].as_u64().unwrap() as u32,
                            blend,
                        },
                    ))
                    .id();
                drawn.push((name.to_owned(), entity, rect));
            }
        });
    let actual = capture(&mut app, target, true, Some([17, 23, 31]));
    assert_eq!(actual.len(), (size.x * size.y * 4) as usize);
    assert_eq!(
        main_target(&app, camera).main_texture_format(),
        if use_hdr {
            TextureFormat::Rgba16Float
        } else {
            TextureFormat::Rgba8UnormSrgb
        }
    );
    assert_observed_geometry(&app, &drawn, ordinary_probe.unwrap());
    let mut failures = Vec::new();
    for (name, role) in roles {
        for sample in role["samples"].as_array().unwrap() {
            let x = sample["x"].as_u64().unwrap() as u32;
            let y = sample["y"].as_u64().unwrap() as u32;
            let index = ((y * size.x + x) * 4) as usize;
            let expected: [u8; 3] =
                std::array::from_fn(|channel| sample["after"][channel].as_u64().unwrap() as u8);
            let rgb: [u8; 3] = actual[index..index + 3].try_into().unwrap();
            let errors: [u8; 3] =
                std::array::from_fn(|channel| rgb[channel].abs_diff(expected[channel]));
            eprintln!(
                "O17 HDR={use_hdr} {name} ({x},{y}) native={rgb:?} observed={expected:?} error={errors:?}"
            );
            if errors.into_iter().any(|error| error > 2) {
                failures.push(format!(
                    "{name} ({x},{y}): native={rgb:?} observed={expected:?} error={errors:?}"
                ));
            }
            if name == "low_tp" && rgb[0] != sample["before"][0].as_u64().unwrap() as u8 {
                failures.push(format!("{name} ({x},{y}): destination red changed"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "O17 HDR={use_hdr} endpoint failures:\n{}",
        failures.join("\n")
    );
}

fn exercise_lifecycle(app: &mut App, target: &Handle<Image>, camera: Entity, initial: &[u8]) {
    let hdr = main_target(app, camera).main_texture_format() == TextureFormat::Rgba16Float;
    let initial_hdr = hdr.then(|| read_hdr_bytes(app, camera));
    let mut query = app.world_mut().query::<(Entity, &ByteSpaceUiQuad)>();
    let markers: Vec<_> = query
        .iter(app.world())
        .map(|(entity, quad)| (entity, quad.clone()))
        .collect();
    assert_eq!(markers.len(), 2);
    let missing_image = app.world().resource::<Assets<Image>>().reserve_handle();
    for (entity, _) in &markers {
        app.world_mut()
            .get_mut::<ByteSpaceUiQuad>(*entity)
            .unwrap()
            .prepared
            .image = missing_image.clone();
    }
    let missing_pixels = capture(app, target.clone(), false, Some([100, 50, 60]));
    assert_flat_ordinary(&missing_pixels);
    let flat_hdr = hdr.then(|| read_hdr_bytes(app, camera));
    assert!(
        app.sub_app(RenderApp)
            .world()
            .resource::<RenderAssets<GpuImage>>()
            .get(missing_image.id())
            .is_none()
    );
    restore_markers(app, &markers);
    assert_eq!(
        capture(app, target.clone(), true, Some([100, 50, 60])),
        initial
    );

    let unavailable_shader = app.world().resource::<Assets<Shader>>().reserve_handle();
    let (shader, pipelines) = {
        let mut gpu = app
            .sub_app_mut(RenderApp)
            .world_mut()
            .resource_mut::<ByteSpaceGpu>();
        let shader = std::mem::replace(&mut gpu.shader, unavailable_shader);
        let pipelines = std::mem::take(&mut gpu.pipelines);
        (shader, pipelines)
    };
    assert_flat_ordinary(&capture(app, target.clone(), false, Some([100, 50, 60])));
    {
        let render = app.sub_app(RenderApp).world();
        let gpu = render.resource::<ByteSpaceGpu>();
        let cache = render.resource::<PipelineCache>();
        assert!(!gpu.pipelines.is_empty());
        assert!(
            gpu.pipelines
                .values()
                .all(|id| cache.get_render_pipeline(*id).is_none())
        );
    }
    {
        let mut gpu = app
            .sub_app_mut(RenderApp)
            .world_mut()
            .resource_mut::<ByteSpaceGpu>();
        gpu.shader = shader;
        gpu.pipelines = pipelines;
    }
    assert_eq!(
        capture(app, target.clone(), true, Some([100, 50, 60])),
        initial
    );
    if hdr {
        let unavailable = app.world().resource::<Assets<Shader>>().reserve_handle();
        let (shader, conversions) = {
            let mut gpu = app
                .sub_app_mut(RenderApp)
                .world_mut()
                .resource_mut::<ByteSpaceGpu>();
            (
                std::mem::replace(&mut gpu.conversion_shader, unavailable),
                gpu.conversions.take(),
            )
        };
        assert_flat_ordinary(&capture(app, target.clone(), false, Some([100, 50, 60])));
        assert_eq!(
            read_hdr_bytes(app, camera),
            *flat_hdr.as_ref().unwrap(),
            "missing conversion pipeline must leave all HDR destination bytes unchanged"
        );
        {
            let render = app.sub_app(RenderApp).world();
            let gpu = render.resource::<ByteSpaceGpu>();
            let cache = render.resource::<PipelineCache>();
            let (seed, restore) = gpu.conversions.unwrap();
            assert!(
                cache.get_render_pipeline(seed).is_none()
                    && cache.get_render_pipeline(restore).is_none()
            );
        }
        {
            let mut gpu = app
                .sub_app_mut(RenderApp)
                .world_mut()
                .resource_mut::<ByteSpaceGpu>();
            gpu.conversion_shader = shader;
            gpu.conversions = conversions;
        }
        assert_eq!(
            capture(app, target.clone(), true, Some([100, 50, 60])),
            initial
        );
    }

    let root = app.world().get::<ChildOf>(markers[0].0).unwrap().parent();
    let background = app.world().get::<Children>(root).unwrap()[0];
    let size = UVec2::new(128, 64);
    app.world_mut()
        .resource_mut::<Assets<Image>>()
        .get_mut(target)
        .unwrap()
        .resize(Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        });
    for entity in [root, background] {
        let mut node = app.world_mut().get_mut::<Node>(entity).unwrap();
        node.width = Val::Px(size.x as f32);
        node.height = Val::Px(size.y as f32);
    }
    let resized = capture(app, target.clone(), true, Some([100, 50, 60]));
    assert_eq!(resized.len(), (size.x * size.y * 4) as usize);
    assert_eq!(
        &resized[((9 * size.x + 10) * 4) as usize..][..3],
        &[100, 98, 150]
    );
    assert_eq!(
        &resized[((50 * size.x + 100) * 4) as usize..][..3],
        &[100, 50, 60]
    );
    if let Some(before) = &initial_hdr {
        let after = read_hdr_bytes(app, camera);
        for y in 0..SIZE.y {
            for x in 0..SIZE.x {
                let a = ((y * SIZE.x + x) * 8) as usize;
                let b = ((y * size.x + x) * 8) as usize;
                assert_eq!(
                    &before[a..a + 8],
                    &after[b..b + 8],
                    "resize HDR preservation x={x} y={y}"
                );
            }
        }
    }
    assert_eq!(
        app.sub_app(RenderApp)
            .world()
            .resource::<ByteSpaceGpu>()
            .scratch
            .len(),
        1
    );
    assert!(
        app.sub_app(RenderApp)
            .world()
            .resource::<ByteSpaceGpu>()
            .scratch
            .values()
            .all(|scratch| scratch.size == size)
    );

    app.world_mut().get_mut::<Camera>(camera).unwrap().viewport = Some(Viewport {
        physical_position: UVec2::new(7, 5),
        physical_size: SIZE,
        ..default()
    });
    let viewport_selected = capture(app, target.clone(), true, None);
    let viewport_hdr = hdr.then(|| read_hdr_bytes(app, camera));
    for (entity, _) in &markers {
        app.world_mut()
            .get_mut::<ByteSpaceUiQuad>(*entity)
            .unwrap()
            .prepared
            .image = missing_image.clone();
    }
    let viewport_control = capture(app, target.clone(), false, None);
    assert_layer_difference(
        &viewport_control,
        &viewport_selected,
        size,
        UVec2::new(7, 5),
        None,
    );
    if let Some(selected) = viewport_hdr {
        assert_hdr_outside(
            &read_hdr_bytes(app, camera),
            &selected,
            size,
            UVec2::new(7, 5),
            None,
        );
    }
    restore_markers(app, &markers);

    app.world_mut().get_mut::<Camera>(camera).unwrap().viewport = None;
    {
        let mut node = app.world_mut().get_mut::<Node>(root).unwrap();
        node.width = Val::Px(20.0);
        node.height = Val::Px(13.0);
        node.overflow = Overflow::clip();
    }
    let clipped_selected = capture(app, target.clone(), true, None);
    let clipped_hdr = hdr.then(|| read_hdr_bytes(app, camera));
    for (entity, _) in &markers {
        app.world_mut()
            .get_mut::<ByteSpaceUiQuad>(*entity)
            .unwrap()
            .prepared
            .image = missing_image.clone();
    }
    let clipped_control = capture(app, target.clone(), false, None);
    assert_layer_difference(
        &clipped_control,
        &clipped_selected,
        size,
        UVec2::ZERO,
        Some(UVec2::new(20, 13)),
    );
    if let Some(selected) = clipped_hdr {
        assert_hdr_outside(
            &read_hdr_bytes(app, camera),
            &selected,
            size,
            UVec2::ZERO,
            Some(UVec2::new(20, 13)),
        );
    }
    restore_markers(app, &markers);

    let retained_usage = app
        .world()
        .get::<CameraMainTextureUsages>(camera)
        .unwrap()
        .0
        - TextureUsages::COPY_DST;
    for (entity, _) in &markers {
        app.world_mut()
            .entity_mut(*entity)
            .remove::<ByteSpaceUiQuad>();
    }
    capture(app, target.clone(), false, None);
    assert_eq!(
        app.world()
            .get::<CameraMainTextureUsages>(camera)
            .unwrap()
            .0,
        retained_usage
    );
    assert!(
        app.sub_app(RenderApp)
            .world()
            .resource::<ByteSpaceGpu>()
            .scratch
            .is_empty()
    );
    assert!(
        app.sub_app(RenderApp)
            .world()
            .resource::<ExtractedQuads>()
            .0
            .is_empty()
    );

    app.world_mut()
        .get_mut::<CameraMainTextureUsages>(camera)
        .unwrap()
        .0
        .insert(TextureUsages::COPY_DST);
    restore_markers(app, &markers);
    capture(app, target.clone(), true, None);
    for (entity, _) in &markers {
        app.world_mut()
            .entity_mut(*entity)
            .remove::<ByteSpaceUiQuad>();
    }
    capture(app, target.clone(), false, None);
    assert_eq!(
        app.world()
            .get::<CameraMainTextureUsages>(camera)
            .unwrap()
            .0,
        retained_usage | TextureUsages::COPY_DST
    );
    assert!(
        app.sub_app(RenderApp)
            .world()
            .resource::<ByteSpaceGpu>()
            .scratch
            .is_empty()
    );
}

fn restore_markers(app: &mut App, markers: &[(Entity, ByteSpaceUiQuad)]) {
    for (entity, quad) in markers {
        app.world_mut().entity_mut(*entity).insert(quad.clone());
    }
}

fn assert_flat_ordinary(pixels: &[u8]) {
    for pixel in pixels.chunks_exact(4) {
        assert_eq!(&pixel[..3], &[100, 50, 60]);
    }
}

fn assert_layer_difference(
    control: &[u8],
    selected: &[u8],
    size: UVec2,
    origin: UVec2,
    clip: Option<UVec2>,
) {
    assert_eq!(control.len(), selected.len());
    for y in 0..size.y {
        for x in 0..size.x {
            let index = ((y * size.x + x) * 4) as usize;
            let local =
                (x >= origin.x && y >= origin.y).then(|| UVec2::new(x - origin.x, y - origin.y));
            let mut expected: [u8; 3] = control[index..index + 3].try_into().unwrap();
            if let Some(p) = local {
                let allowed = clip.is_none_or(|limit| p.cmplt(limit).all());
                let foreground = (18..22).contains(&p.x) && (10..14).contains(&p.y);
                if allowed && (8..24).contains(&p.x) && (8..16).contains(&p.y) && !foreground {
                    expected[1] = expected[1].saturating_add(48);
                    expected[2] = expected[2].saturating_add(90);
                    if p.x >= 16 {
                        expected[1] = expected[1].saturating_add(90);
                        expected[2] = expected[2].saturating_add(48);
                    }
                }
            }
            assert_eq!(
                &selected[index..index + 3],
                &expected,
                "x={x} y={y} origin={origin:?} clip={clip:?}"
            );
            if expected == control[index..index + 3] {
                assert_eq!(
                    &selected[index..index + 4],
                    &control[index..index + 4],
                    "unchanged clipped/viewport pixel x={x} y={y}"
                );
            }
        }
    }
}

fn main_target(app: &App, camera: Entity) -> &ViewTarget {
    let render = app
        .world()
        .get::<bevy::render::sync_world::RenderEntity>(camera)
        .unwrap()
        .id();
    app.sub_app(RenderApp)
        .world()
        .get::<ViewTarget>(render)
        .unwrap()
}

fn read_hdr_bytes(app: &App, camera: Entity) -> Vec<u8> {
    use bevy::render::renderer::RenderQueue;
    let target = main_target(app, camera);
    assert_eq!(target.main_texture_format(), TextureFormat::Rgba16Float);
    let device = app.world().resource::<RenderDevice>();
    let queue = app.sub_app(RenderApp).world().resource::<RenderQueue>();
    let width = target.main_texture().width();
    let height = target.main_texture().height();
    let stride = (width * 8).div_ceil(256) * 256;
    let buffer = device.create_buffer(&BufferDescriptor {
        label: Some("HDR preservation oracle"),
        size: u64::from(stride) * u64::from(height),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device
        .wgpu_device()
        .create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        TexelCopyTextureInfo {
            texture: target.main_texture(),
            mip_level: 0,
            origin: Origin3d::ZERO,
            aspect: TextureAspect::All,
        },
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(height),
            },
        },
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(MapMode::Read, move |result| {
        tx.send(result).unwrap();
    });
    device
        .wgpu_device()
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(30)),
        })
        .unwrap();
    rx.recv().unwrap().unwrap();
    let bytes = buffer.slice(..).get_mapped_range().unwrap();
    let mut result = Vec::new();
    for row in bytes.chunks_exact(stride as usize) {
        result.extend_from_slice(&row[..width as usize * 8]);
    }
    drop(bytes);
    buffer.unmap();
    result
}

fn assert_observed_geometry(app: &App, drawn: &[(String, Entity, [f32; 4])], ordinary: Entity) {
    let quads = app.sub_app(RenderApp).world().resource::<ExtractedQuads>();
    for (name, entity, rect) in drawn {
        let node = app.world().get::<ComputedNode>(*entity).unwrap();
        let center =
            Affine2::from(app.world().get::<UiGlobalTransform>(*entity).unwrap()).translation;
        let expected_center = Vec2::new((rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5);
        assert_eq!(node.size, Vec2::new(rect[2] - rect[0], rect[3] - rect[1]));
        assert!(
            (center - expected_center).length() < 0.0001,
            "{name} center={center:?} expected={expected_center:?}"
        );
        assert!(
            !app.world()
                .get::<bevy::ui::LayoutConfig>(*entity)
                .unwrap()
                .use_rounding
        );
        let quad = quads
            .0
            .values()
            .find(|quad| quad.main.id() == *entity)
            .unwrap();
        let min = quad
            .vertices
            .iter()
            .fold(Vec2::splat(f32::INFINITY), |p, v| p.min(v.position));
        let max = quad
            .vertices
            .iter()
            .fold(Vec2::splat(f32::NEG_INFINITY), |p, v| p.max(v.position));
        let uv_min = quad
            .vertices
            .iter()
            .fold(Vec2::splat(f32::INFINITY), |p, v| p.min(v.uv));
        let uv_max = quad
            .vertices
            .iter()
            .fold(Vec2::splat(f32::NEG_INFINITY), |p, v| p.max(v.uv));
        eprintln!(
            "O17 {name} size={:?} center={center:?} extracted_min={min:?} extracted_max={max:?} UV={uv_min:?}..{uv_max:?}",
            node.size
        );
        assert!((min - Vec2::new(rect[0], rect[1])).length() < 0.0001);
        assert!((max - Vec2::new(rect[2], rect[3])).length() < 0.0001);
        assert_eq!(uv_min, Vec2::new(0.0, 1.0 / 64.0));
        assert_eq!(uv_max, Vec2::new(1.0, 7.0 / 64.0));
    }
    assert_eq!(
        app.world().get::<ComputedNode>(ordinary).unwrap().size.x,
        29.0
    );
    let center = Affine2::from(app.world().get::<UiGlobalTransform>(ordinary).unwrap()).translation;
    assert_eq!(center.x, 55.5);
    assert!(
        app.world()
            .get::<bevy::ui::LayoutConfig>(ordinary)
            .is_none()
    );
}

fn assert_hdr_outside(
    control: &[u8],
    selected: &[u8],
    size: UVec2,
    origin: UVec2,
    clip: Option<UVec2>,
) {
    assert_eq!(control.len(), selected.len());
    for y in 0..size.y {
        for x in 0..size.x {
            let affected = if x >= origin.x && y >= origin.y {
                let p = UVec2::new(x - origin.x, y - origin.y);
                clip.is_none_or(|limit| p.cmplt(limit).all())
                    && (8..24).contains(&p.x)
                    && (8..16).contains(&p.y)
                    && !((18..22).contains(&p.x) && (10..14).contains(&p.y))
            } else {
                false
            };
            if !affected {
                let index = ((y * size.x + x) * 8) as usize;
                assert_eq!(
                    &selected[index..index + 8],
                    &control[index..index + 8],
                    "untouched HDR viewport/clip bytes x={x} y={y}"
                );
            }
        }
    }
}
