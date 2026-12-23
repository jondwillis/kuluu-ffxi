use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, TextureDimension, TextureFormat,
};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{UiMaterial, UiMaterialKey};

use super::{UiElementAtlas, UiElementDatRoot, UiElementQuad, ADDITIVE_BODY};

/// Gamma-space emission over an additive sprite and its underlying panel body.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct UiLayeredAdditiveMaterial {
    #[uniform(0)]
    pub color: LinearRgba,
    #[texture(1)]
    #[sampler(2)]
    /// Gamma-space RGB contributions in an unorm image, with alpha already included.
    pub emission: Handle<Image>,
    #[uniform(3)]
    pub body: Vec4,
    #[texture(4)]
    #[sampler(5)]
    pub backdrop: Handle<Image>,
    #[uniform(6)]
    /// Background UV origin and extent across the emission quad.
    pub backdrop_region: Vec4,
    #[uniform(7)]
    pub backdrop_color: LinearRgba,
    #[uniform(8)]
    pub emission_region: Vec4,
}

impl UiLayeredAdditiveMaterial {
    pub fn for_quad(
        emission: &UiElementQuad,
        backdrop: &UiElementQuad,
        emission_size: UVec2,
    ) -> Self {
        let origin = (emission.rect.min - backdrop.rect.min) / backdrop.rect.size();
        let scale = emission.rect.size() / backdrop.rect.size();
        let size = emission_size.as_vec2().max(Vec2::ONE);
        let inset = Vec2::splat(0.5) / size;
        Self {
            emission_region: Vec4::new(inset.x, inset.y, 1.0 - 1.0 / size.x, 1.0 - 1.0 / size.y),
            color: emission.color.into(),
            emission: emission.image.clone(),
            body: ADDITIVE_BODY,
            backdrop: backdrop.image.clone(),
            backdrop_region: Vec4::new(origin.x, origin.y, scale.x, scale.y),
            backdrop_color: backdrop.color.into(),
        }
    }
}

impl UiMaterial for UiLayeredAdditiveMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_ui/ui_layered_additive.wesl".into()
    }

    fn specialize(descriptor: &mut RenderPipelineDescriptor, _key: UiMaterialKey<Self>) {
        super::specialize_additive(descriptor);
    }
}

impl UiElementAtlas {
    /// Combine additive quads before gamma correction, including their overlapping ink.
    pub fn ensure_additive_emission(
        &mut self,
        group: &str,
        index: usize,
        textures: &[&str],
        root: &UiElementDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Vec<UiElementQuad>> {
        #[cfg(any(test, feature = "test-support"))]
        self.record_access(group, textures.first().copied());
        self.sync_source(root);
        let key = (format!("{group}/emission/{}", textures.join("|")), index);
        if let Some(slot) = self.elements.get(&key) {
            return slot.clone();
        }
        root.0.as_ref()?;
        let quads = textures.iter().try_fold(Vec::new(), |mut all, texture| {
            all.extend(self.ensure_element_texture(group, index, texture, root, images)?);
            Some(all)
        });
        let result = quads
            .and_then(|quads| compose(&quads, images))
            .map(|quad| vec![quad]);
        self.elements.insert(key, result.clone());
        result
    }
}

// Endpoint texel centers align the 2x and 3x sample lattices without enlarging glyph bounds.
const SAMPLES_PER_UI_PIXEL: f32 = 12.0;

fn compose(quads: &[UiElementQuad], images: &mut Assets<Image>) -> Option<UiElementQuad> {
    if quads.is_empty()
        || quads
            .iter()
            .any(|quad| !quad.additive() || quad.rotation != Rot2::IDENTITY)
    {
        return None;
    }
    let min = quads
        .iter()
        .fold(Vec2::splat(f32::INFINITY), |min, q| min.min(q.rect.min));
    let max = quads
        .iter()
        .fold(Vec2::splat(f32::NEG_INFINITY), |max, q| max.max(q.rect.max));
    let size = ((max - min) * SAMPLES_PER_UI_PIXEL).ceil().as_uvec2() + UVec2::ONE;
    if size.x == 0 || size.y == 0 || size.x.checked_mul(size.y)? > 4_194_304 {
        return None;
    }
    let sources = quads
        .iter()
        .map(|quad| {
            let image = images.get(&quad.image)?;
            if image.texture_descriptor.format != TextureFormat::Rgba8UnormSrgb {
                return None;
            }
            Some((quad, image))
        })
        .collect::<Option<Vec<_>>>()?;
    let mut pixels = Vec::with_capacity((size.x * size.y * 4) as usize);
    for y in 0..size.y {
        for x in 0..size.x {
            let point = min + Vec2::new(x as f32, y as f32) / SAMPLES_PER_UI_PIXEL;
            let mut emission = Vec3::ZERO;
            for (quad, image) in &sources {
                if !quad.rect.contains(point) {
                    continue;
                }
                let uv = (point - quad.rect.min) / quad.rect.size();
                let sample = sample_gamma(image, uv)?;
                let color = quad.color.to_srgba();
                emission += sample.truncate()
                    * Vec3::new(color.red, color.green, color.blue)
                    * sample.w
                    * color.alpha;
            }
            pixels.extend(
                emission
                    .to_array()
                    .map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8),
            );
            pixels.push(255);
        }
    }
    drop(sources);
    let mut image = Image::new(
        Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    Some(UiElementQuad {
        image: images.add(image),
        rect: Rect::from_corners(min, max),
        color: Color::WHITE,
        blend: ffxi_dat::ui_element::UiQuadBlend::SourceAlphaAdditive,
        rotation: Rot2::IDENTITY,
    })
}

fn sample_gamma(image: &Image, uv: Vec2) -> Option<Vec4> {
    let data = image.data.as_ref()?;
    let size = image.size();
    let pixel = uv * size.as_vec2() - Vec2::splat(0.5);
    let lower = pixel.floor();
    let fraction = pixel - lower;
    let at = |x: f32, y: f32| {
        let x = x.clamp(0.0, size.x.saturating_sub(1) as f32) as usize;
        let y = y.clamp(0.0, size.y.saturating_sub(1) as f32) as usize;
        let offset = (y * size.x as usize + x) * 4;
        let rgba: [u8; 4] = data.get(offset..offset + 4)?.try_into().ok()?;
        Some(Vec4::from_array(rgba.map(|v| f32::from(v) / 255.0)))
    };
    Some(
        at(lower.x, lower.y)?
            .lerp(at(lower.x + 1.0, lower.y)?, fraction.x)
            .lerp(
                at(lower.x, lower.y + 1.0)?.lerp(at(lower.x + 1.0, lower.y + 1.0)?, fraction.x),
                fraction.y,
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(images: &mut Assets<Image>, rgba: [u8; 4]) -> Handle<Image> {
        let mut image = Image::new_fill(
            Extent3d {
                width: 2,
                height: 2,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &rgba,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        image.sampler = ImageSampler::linear();
        images.add(image)
    }

    fn quad(image: Handle<Image>, rect: Rect) -> UiElementQuad {
        UiElementQuad {
            image,
            rect,
            color: Color::WHITE,
            blend: ffxi_dat::ui_element::UiQuadBlend::SourceAlphaAdditive,
            rotation: Rot2::IDENTITY,
        }
    }

    #[test]
    fn overlapping_ink_accumulates_in_gamma_before_tint_and_saturation() {
        let mut images = Assets::default();
        let image = solid(&mut images, [100, 150, 200, 128]);
        let first = quad(image.clone(), Rect::new(0.0, 0.0, 4.0, 4.0));
        let mut second = quad(image, Rect::new(2.0, 0.0, 6.0, 4.0));
        second.color = Color::srgb(0.5, 1.0, 0.25);
        let emission = compose(&[first, second], &mut images).unwrap();
        let image = images.get(&emission.image).unwrap();
        assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
        for (x, expected) in [(1, [50u8, 75, 100]), (3, [75, 151, 125]), (5, [25, 75, 25])] {
            let pixel = image
                .pixel_bytes(UVec3::new(x * SAMPLES_PER_UI_PIXEL as u32, 6, 0))
                .unwrap();
            for channel in 0..3 {
                assert!(pixel[channel].abs_diff(expected[channel]) <= 1);
            }
            assert_eq!(pixel[3], 255);
        }
        let mut unsupported = emission;
        unsupported.blend = ffxi_dat::ui_element::UiQuadBlend::SourceAlphaOver;
        assert!(compose(&[unsupported], &mut images).is_none());
    }

    #[test]
    fn original_caption_emissions_preserve_digits_bounds_and_cache_readiness() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = UiElementDatRoot(Some(std::sync::Arc::new(root)));
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::default();
        let textures = ["menu    menu2fon", "font    font"];
        assert!(atlas
            .ensure_additive_emission(
                "menu    framesus",
                46,
                &textures,
                &UiElementDatRoot::default(),
                &mut images
            )
            .is_none());
        let mut glyphs = 0;
        let mut ears = Vec::new();
        for frame in 40..56 {
            for texture in textures {
                glyphs += atlas
                    .ensure_element_texture("menu    framesus", frame, texture, &root, &mut images)
                    .unwrap()
                    .len();
            }
            let emission = atlas
                .ensure_additive_emission("menu    framesus", frame, &textures, &root, &mut images)
                .unwrap();
            assert_eq!(emission.len(), 1);
            assert!(emission[0].rect.min.cmpge(Vec2::ZERO).all());
            let right = if matches!(frame, 42 | 49) { 33.0 } else { 32.0 };
            assert!(emission[0].rect.max.x <= right && emission[0].rect.max.y <= 32.0);
            if matches!(frame, 46 | 47) {
                ears.push(
                    images
                        .get(&emission[0].image)
                        .unwrap()
                        .data
                        .clone()
                        .unwrap(),
                );
            }
            let sources = textures
                .iter()
                .flat_map(|texture| {
                    atlas
                        .ensure_element_texture(
                            "menu    framesus",
                            frame,
                            texture,
                            &root,
                            &mut images,
                        )
                        .unwrap()
                })
                .collect::<Vec<_>>();
            let baked = images.get(&emission[0].image).unwrap();
            for scale in [2.0f32, 3.0] {
                let output = (emission[0].rect.size() * scale).as_uvec2();
                for y in 0..output.y {
                    for x in 0..output.x {
                        let point = emission[0].rect.min
                            + Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / scale;
                        let mut direct = Vec3::ZERO;
                        for source in &sources {
                            if source.rect.contains(point) {
                                let sample = sample_gamma(
                                    images.get(&source.image).unwrap(),
                                    (point - source.rect.min) / source.rect.size(),
                                )
                                .unwrap();
                                let color = source.color.to_srgba();
                                direct += sample.truncate()
                                    * sample.w
                                    * Vec3::new(color.red, color.green, color.blue)
                                    * color.alpha;
                            }
                        }
                        let sampled = sample_gamma(
                            baked,
                            (((point - emission[0].rect.min) / emission[0].rect.size())
                                * (baked.size().as_vec2() - Vec2::ONE)
                                + Vec2::splat(0.5))
                                / baked.size().as_vec2(),
                        )
                        .unwrap()
                        .truncate();
                        let error = (sampled - direct.min(Vec3::ONE)).abs().max_element() * 255.0;
                        assert!(
                            error <= 2.0,
                            "frame{frame},scale{scale},point{point:?}:emission error{error}"
                        );
                    }
                }
            }
            let count = images.len();
            let again = atlas
                .ensure_additive_emission("menu    framesus", frame, &textures, &root, &mut images)
                .unwrap();
            assert_eq!(again[0].image, emission[0].image);
            assert_eq!(images.len(), count);
        }
        assert_eq!(glyphs, 68);
        assert_ne!(ears[0], ears[1]);
    }

    #[derive(Resource)]
    struct Capture {
        image: Handle<Image>,
        samples: Vec<(UVec2, [u8; 3])>,
        checked: bool,
    }

    #[derive(Resource)]
    struct Scale(f32);

    #[derive(Resource)]
    struct Proof(std::sync::Arc<std::sync::atomic::AtomicBool>);

    fn setup_oracle(
        mut commands: Commands,
        scale: Res<Scale>,
        mut images: ResMut<Assets<Image>>,
        mut bases: ResMut<Assets<super::super::UiAdditiveMaterial>>,
        mut layers: ResMut<Assets<UiLayeredAdditiveMaterial>>,
    ) {
        use bevy::camera::RenderTarget;
        use bevy::render::render_resource::TextureUsages;
        let body = [24u8, 21, 56];
        let mut target = Image::new_fill(
            Extent3d {
                width: (384.0 * scale.0) as u32,
                height: (64.0 * scale.0) as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[24, 21, 56, 255],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        target.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_SRC
            | TextureUsages::RENDER_ATTACHMENT;
        let image = images.add(target);
        commands.spawn((
            Camera2d,
            Camera {
                clear_color: ClearColorConfig::Custom(Color::srgb_u8(24, 21, 56)),
                ..default()
            },
            IsDefaultUiCamera,
            RenderTarget::Image(image.clone().into()),
        ));
        let mut samples = Vec::new();
        for case in 0..6 {
            let bg = if case == 2 {
                [230, 220, 200, 255]
            } else if case == 3 {
                [120, 100, 80, 0]
            } else {
                [120, 100, 80, 128]
            };
            let back_color = if case == 1 {
                Vec3::new(1.0, 40.0 / 65.0, 16.0 / 65.0)
            } else {
                Vec3::ONE
            };
            let fore_color = if case == 1 {
                Vec3::new(1.0, 80.0 / 128.0, 32.0 / 128.0)
            } else {
                Vec3::ONE
            };
            let backdrop = quad(solid(&mut images, bg), Rect::new(0.0, 0.0, 24.0, 24.0));
            let mut base = super::super::UiAdditiveMaterial::for_quad(&backdrop);
            base.color = Color::srgb(back_color.x, back_color.y, back_color.z).into();
            let left = if case == 4 { -4.0 } else { 0.0 };
            let first_image = solid(&mut images, [255, 255, 255, 51]);
            if case == 5 {
                images.get_mut(&first_image).unwrap().data = Some(
                    [
                        255, 100, 50, 0, 255, 100, 50, 255, 255, 100, 50, 0, 255, 100, 50, 255,
                    ]
                    .to_vec(),
                );
            }
            let first = quad(first_image, Rect::new(left, 0.0, left + 12.0, 24.0));
            let second = quad(
                solid(&mut images, [255, 255, 255, if case == 5 { 0 } else { 76 }]),
                Rect::new(left + 8.0, 0.0, left + 20.0, 24.0),
            );
            let emission = compose(&[first, second], &mut images).unwrap();
            let mut layer = UiLayeredAdditiveMaterial::for_quad(
                &emission,
                &backdrop,
                images.get(&emission.image).unwrap().size(),
            );
            layer.color = Color::srgb(fore_color.x, fore_color.y, fore_color.z).into();
            layer.backdrop_color = base.color;
            let offset = case as f32 * 64.0 + 8.0;
            commands
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(offset),
                    top: Val::Px(8.0),
                    width: Val::Px(24.0),
                    height: Val::Px(24.0),
                    ..default()
                })
                .insert(MaterialNode(bases.add(base)));
            commands
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(offset + emission.rect.min.x),
                    top: Val::Px(8.0),
                    width: Val::Px(emission.rect.width()),
                    height: Val::Px(24.0),
                    ..default()
                })
                .insert(MaterialNode(layers.add(layer)));
            let probes = if case == 5 {
                [(4.0, 0.0), (6.0, 0.0), (8.0, 0.0), (22.0, 0.0)]
            } else {
                [
                    (left + 2.0, 51.0),
                    (left + 10.0, 127.0),
                    (left + 18.0, 76.0),
                    (22.0, 0.0),
                ]
            };
            for (x, amount) in probes {
                let pixel = UVec2::new(((offset + x) * scale.0) as u32, (20.0 * scale.0) as u32);
                // Source interpolation uses pixel centers rather than integer image indices.
                let sample_x = (pixel.x as f32 + 0.5) / scale.0 - offset;
                let amount = if case == 5 {
                    Vec3::new(255.0, 100.0, 50.0)
                        * (sample_x / 6.0 - 0.5).clamp(0.0, 1.0)
                        * if sample_x < 12.0 { 1.0 } else { 0.0 }
                } else {
                    Vec3::splat(amount)
                };
                let inside = (0.0..24.0).contains(&x);
                let expected = std::array::from_fn(|channel| {
                    let base = if inside {
                        f32::from(bg[channel]) * f32::from(bg[3]) / 255.0 * back_color[channel]
                    } else {
                        0.0
                    };
                    (f32::from(body[channel]) + base + amount[channel] * fore_color[channel])
                        .round()
                        .min(255.0) as u8
                });
                samples.push((pixel, expected));
            }
        }
        commands.insert_resource(Capture {
            image,
            samples,
            checked: false,
        });
    }

    #[test]
    #[ignore = "Requires GPU access; validates rendered additive layers against gamma-space arithmetic"]
    fn gpu_layered_addition_matches_legacy_color_oracle() {
        use bevy::app::ScheduleRunnerPlugin;
        use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
        use bevy::winit::WinitPlugin;
        let scale = std::env::var("UI_LAYERED_CAPTURE_SCALE")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(1.0);
        let proof = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut app = App::new();
        app.insert_resource(Proof(proof.clone()));
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>(),
        )
        .add_plugins(ScheduleRunnerPlugin::run_loop(
            std::time::Duration::from_secs_f64(1.0 / 60.0),
        ))
        .add_plugins(super::super::UiElementAtlasPlugin)
        .insert_resource(Scale(scale))
        .insert_resource(UiScale(scale))
        .add_systems(Startup, setup_oracle)
        .add_systems(
            Update,
            |mut commands: Commands,
             capture: Res<Capture>,
             mut frame: Local<u32>,
             mut exit: MessageWriter<AppExit>| {
                *frame += 1;
                assert!(*frame < 300, "GPU capture timeout");
                if *frame == 30 {
                    commands
                        .spawn(Screenshot::image(capture.image.clone()))
                        .observe(
                            |shot: On<ScreenshotCaptured>,
                             mut capture: ResMut<Capture>,
                             proof: Res<Proof>| {
                                let mut actual = Vec::new();
                                for (point, expected) in &capture.samples {
                                    let color = shot
                                        .image
                                        .get_color_at(point.x, point.y)
                                        .unwrap()
                                        .to_srgba();
                                    let got = [color.red, color.green, color.blue]
                                        .map(|v| (v * 255.0).round() as u8);
                                    actual.push((point.to_array(), *expected, got));
                                    for channel in 0..3 {
                                        assert!(
                                            got[channel].abs_diff(expected[channel]) <= 2,
                                            "pixel{point:?}:expected{expected:?},got{got:?}"
                                        );
                                    }
                                }
                                let dir = std::path::PathBuf::from(
                                    std::env::var("UI_LAYERED_CAPTURE_DIR")
                                        .unwrap_or_else(|_| "/tmp/kuluu-layered-oracle".into()),
                                );
                                std::fs::create_dir_all(&dir).unwrap();
                                shot.image
                                    .clone()
                                    .try_into_dynamic()
                                    .unwrap()
                                    .save(dir.join("oracle.png"))
                                    .unwrap();
                                std::fs::write(
                                    dir.join("samples.json"),
                                    serde_json::to_vec_pretty(&actual).unwrap(),
                                )
                                .unwrap();
                                capture.checked = true;
                                proof.0.store(true, std::sync::atomic::Ordering::Relaxed);
                            },
                        );
                }
                if capture.checked {
                    exit.write(AppExit::Success);
                }
            },
        );
        app.run();
        assert!(proof.load(std::sync::atomic::Ordering::Relaxed));
    }
}
