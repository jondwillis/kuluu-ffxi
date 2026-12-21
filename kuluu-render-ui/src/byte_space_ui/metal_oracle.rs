use super::*;
use wgpu::util::DeviceExt;

const WIDTH: u32 = 8;
const HEIGHT: u32 = 2;
const TEXELS: [[u8; 4]; 4] = [
    [10, 20, 30, 255],
    [60, 70, 80, 0],
    [110, 120, 130, 255],
    [210, 220, 230, 64],
];

#[derive(Clone, Copy)]
struct AlphaOracleCase {
    test: Option<ByteSpaceUiAlphaTest>,
    sampled_alpha: u8,
    diffuse_alpha: f32,
}

fn cpu_pixel(
    destination: [u8; 4],
    x: usize,
    loaded: [u8; 4],
    tint: u32,
    blend: ByteSpaceUiBlend,
    minified: bool,
) -> [u8; 4] {
    cpu_pixel_alpha_test(destination, x, loaded, tint, blend, minified, None)
}

fn cpu_pixel_alpha_test(
    destination: [u8; 4],
    x: usize,
    loaded: [u8; 4],
    tint: u32,
    blend: ByteSpaceUiBlend,
    minified: bool,
    alpha_case: Option<AlphaOracleCase>,
) -> [u8; 4] {
    let coordinate = if minified {
        0.5 + (x - 3) as f64 * 2.0
    } else {
        0.75 + (x - 2) as f64 * 0.5
    };
    let lower = coordinate.floor() as usize;
    let fraction = coordinate.fract();
    let color = tint_loaded_rgba(loaded, tint);
    let texel = |channel: usize| {
        if minified {
            f64::from(TEXELS[lower][channel]) * (1.0 - fraction)
                + f64::from(TEXELS[lower + 1][channel]) * fraction
        } else {
            f64::from(TEXELS[coordinate.round() as usize][channel])
        }
    };
    if blend == ByteSpaceUiBlend::CoverageAdditive {
        let coverage = texel(3) / 255.0;
        return std::array::from_fn(|channel| match channel {
            3 => destination[3],
            _ => {
                let lit = (f64::from(color[channel]) / 255.0 * coverage).min(1.0);
                let value = lit + f64::from(destination[channel]) / 255.0;
                (value.clamp(0.0, 1.0) * 255.0).round() as u8
            }
        });
    }
    let mut source: [f64; 4] = std::array::from_fn(|channel| {
        (texel(channel) / 255.0 * f64::from(color[channel]) / 255.0 * 2.0).min(1.0)
    });
    if let Some(case) = alpha_case {
        source[3] =
            (2.0 * f64::from(case.sampled_alpha) / 255.0 * f64::from(case.diffuse_alpha)).min(1.0);
        if case.test.is_some() && (255.0 * source[3]).round() <= 0.0 {
            return destination;
        }
    }
    std::array::from_fn(|channel| {
        let value = match blend {
            ByteSpaceUiBlend::Opaque => source[channel],
            ByteSpaceUiBlend::Additive => source[channel] + f64::from(destination[channel]) / 255.0,
            ByteSpaceUiBlend::SourceAlphaOver => {
                source[channel] * source[3]
                    + f64::from(destination[channel]) / 255.0 * (1.0 - source[3])
            }
            ByteSpaceUiBlend::SourceAlphaAdditive => {
                source[channel] * source[3] + f64::from(destination[channel]) / 255.0
            }
            ByteSpaceUiBlend::SourceAlphaReverseSubtract => {
                f64::from(destination[channel]) / 255.0 - source[channel] * source[3]
            }
            ByteSpaceUiBlend::SourceAlphaReplace => source[channel] * source[3],
            ByteSpaceUiBlend::CoverageAdditive => unreachable!("returned above"),
        };
        (value.clamp(0.0, 1.0) * 255.0).round() as u8
    })
}

#[test]
fn source_alpha_over_preserves_transparent_texels_and_weights_the_destination() {
    for destination in [[17, 231, 84, 255], [250, 3, 119, 21], [0, 0, 0, 0]] {
        assert_eq!(
            cpu_pixel(
                destination,
                2,
                [128, 128, 128, 255],
                0x8080_8080,
                ByteSpaceUiBlend::SourceAlphaOver,
                false
            ),
            destination
        );
        let opaque = cpu_pixel(
            destination,
            4,
            [128, 128, 128, 255],
            0x8080_8080,
            ByteSpaceUiBlend::Opaque,
            false,
        );
        assert_eq!(
            cpu_pixel(
                destination,
                4,
                [128, 128, 128, 255],
                0x8080_8080,
                ByteSpaceUiBlend::SourceAlphaOver,
                false
            ),
            opaque
        );
        let partial = cpu_pixel(
            destination,
            4,
            [128, 128, 128, 64],
            0x8080_8080,
            ByteSpaceUiBlend::SourceAlphaOver,
            false,
        );
        let alpha = 128.0 / 255.0;
        for channel in 0..3 {
            let source = (f64::from(TEXELS[2][channel]) * 256.0 / 255.0).min(255.0);
            let expected =
                (source * alpha + f64::from(destination[channel]) * (1.0 - alpha)).round() as u8;
            assert_eq!(partial[channel], expected);
        }
    }
}

#[test]
fn additive_keeps_zero_alpha_rgb_and_sums_alpha_without_squaring() {
    let add = ByteSpaceUiBlend::Additive;
    let destination = [17, 23, 31, 42];
    assert_eq!(
        cpu_pixel(destination, 2, [128; 4], 0x8080_8080, add, false),
        [77, 93, 111, 42]
    );
    assert_eq!(
        cpu_pixel(destination, 4, [128, 128, 128, 64], 0x0080_8080, add, false),
        [127, 143, 162, 42]
    );
    assert_eq!(
        cpu_pixel(destination, 4, [128, 128, 128, 64], 0x8080_8080, add, false),
        [127, 143, 162, 170]
    );
    assert_eq!(
        cpu_pixel([200, 180, 160, 200], 4, [128; 4], 0x8080_8080, add, false),
        [255; 4]
    );
    assert_eq!(
        cpu_pixel(destination, 4, [128, 128, 128, 64], 0x0040_6020, add, false),
        [72, 113, 64, 42]
    );
    assert_eq!(
        cpu_pixel(destination, 3, [128, 128, 128, 64], 0x8080_8080, add, true),
        [52, 68, 86, 106]
    );
}

#[test]
fn reverse_subtract_preserves_transparency_and_clamps_rgb_and_squared_alpha() {
    let reverse = ByteSpaceUiBlend::SourceAlphaReverseSubtract;
    for destination in [[17, 231, 84, 255], [250, 3, 119, 21], [0; 4]] {
        assert_eq!(
            cpu_pixel(destination, 2, [128; 4], 0x8080_8080, reverse, false),
            destination
        );
        assert_eq!(
            cpu_pixel(destination, 4, [128; 4], 0x0080_8080, reverse, false),
            destination
        );
    }
    let destination = [200, 180, 160, 200];
    let loaded = [128, 128, 128, 64];
    assert_eq!(
        cpu_pixel(destination, 4, loaded, 0x8080_8080, reverse, false),
        [145, 120, 94, 136]
    );
    assert_eq!(
        cpu_pixel([10, 50, 60, 21], 4, loaded, 0x8080_8080, reverse, false),
        [0; 4]
    );
    assert_eq!(
        cpu_pixel(destination, 4, loaded, 0x8000_0000, reverse, false),
        [200, 180, 160, 136]
    );
    assert_eq!(
        cpu_pixel(destination, 3, loaded, 0x8080_8080, reverse, true),
        [191, 169, 146, 184]
    );
}

#[test]
fn source_alpha_replace_ignores_destination_and_writes_zero_for_transparent_source() {
    let replace = ByteSpaceUiBlend::SourceAlphaReplace;
    for destination in [
        [200, 180, 160, 200],
        [17, 231, 84, 255],
        [250, 3, 119, 21],
        [0; 4],
    ] {
        let loaded = [128, 128, 128, 64];
        assert_eq!(
            cpu_pixel(destination, 4, loaded, 0x8080_8080, replace, false),
            [55, 60, 66, 64]
        );
        assert_eq!(
            cpu_pixel(destination, 3, loaded, 0x8080_8080, replace, true),
            [9, 11, 14, 16]
        );
        assert_eq!(
            cpu_pixel(destination, 2, [128; 4], 0x8080_8080, replace, false),
            [0; 4]
        );
        assert_eq!(
            cpu_pixel(destination, 4, loaded, 0x0080_8080, replace, false),
            [0; 4]
        );
    }
}

#[test]
fn alpha_test_compares_rounded_post_stage_alpha_and_keeps_unquantized_output() {
    let destination = [17, 23, 31, 42];
    for blend in [
        ByteSpaceUiBlend::Opaque,
        ByteSpaceUiBlend::Additive,
        ByteSpaceUiBlend::SourceAlphaOver,
        ByteSpaceUiBlend::SourceAlphaAdditive,
        ByteSpaceUiBlend::SourceAlphaReverseSubtract,
        ByteSpaceUiBlend::SourceAlphaReplace,
    ] {
        for minified in [false, true] {
            for byte_alpha in [0.0, 0.25, 0.75] {
                let tested = AlphaOracleCase {
                    test: Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
                    sampled_alpha: 64,
                    diffuse_alpha: byte_alpha / 128.0,
                };
                let actual = cpu_pixel_alpha_test(
                    destination,
                    4,
                    [97, 33, 33, 169],
                    0x8080_8080,
                    blend,
                    minified,
                    Some(tested),
                );
                if byte_alpha < 0.5 {
                    assert_eq!(actual, destination);
                } else {
                    assert_eq!(
                        actual,
                        cpu_pixel_alpha_test(
                            destination,
                            4,
                            [97, 33, 33, 169],
                            0x8080_8080,
                            blend,
                            minified,
                            Some(AlphaOracleCase {
                                test: None,
                                ..tested
                            })
                        )
                    );
                }
            }
        }
    }
    let case = AlphaOracleCase {
        test: Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
        sampled_alpha: 64,
        diffuse_alpha: 0.75 / 128.0,
    };
    assert_eq!(
        cpu_pixel_alpha_test(
            [0; 4],
            4,
            [97, 33, 33, 169],
            0x80a0_8080,
            ByteSpaceUiBlend::SourceAlphaAdditive,
            true,
            Some(case)
        )[0],
        0
    );
    assert_eq!(
        cpu_pixel_alpha_test(
            [0; 4],
            4,
            [97, 33, 33, 169],
            0x80a0_8080,
            ByteSpaceUiBlend::SourceAlphaAdditive,
            true,
            Some(AlphaOracleCase {
                diffuse_alpha: 1.0 / 128.0,
                ..case
            })
        )[0],
        1
    );
    let omitted = cpu_pixel_alpha_test(
        destination,
        2,
        [97, 33, 33, 169],
        0x8080_8080,
        ByteSpaceUiBlend::Additive,
        false,
        Some(AlphaOracleCase {
            test: None,
            diffuse_alpha: 0.0,
            ..case
        }),
    );
    assert_ne!(omitted, destination);
}

#[test]
#[ignore = "Requires the root owner's explicit Metal GPU lease"]
fn metal_optional_alpha_test_uses_post_stage_rounding_and_preserves_old_modes() {
    bevy::tasks::block_on(async {
        let mut options = wgpu::InstanceDescriptor::new_without_display_handle();
        options.backends = wgpu::Backends::METAL;
        let instance = wgpu::Instance::new(options);
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .unwrap();
        assert_eq!(adapter.get_info().backend, wgpu::Backend::Metal);
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .unwrap();
        for format in [
            TextureFormat::Rgba8Unorm,
            TextureFormat::Rgba8UnormSrgb,
            TextureFormat::Bgra8Unorm,
            TextureFormat::Bgra8UnormSrgb,
        ] {
            for blend in [
                ByteSpaceUiBlend::Opaque,
                ByteSpaceUiBlend::Additive,
                ByteSpaceUiBlend::SourceAlphaOver,
                ByteSpaceUiBlend::SourceAlphaAdditive,
                ByteSpaceUiBlend::SourceAlphaReverseSubtract,
                ByteSpaceUiBlend::SourceAlphaReplace,
            ] {
                for minified in [false, true] {
                    for byte_alpha in [0.0, 0.25, 0.75] {
                        for test in [None, Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)] {
                            let case = AlphaOracleCase {
                                test,
                                sampled_alpha: 64,
                                diffuse_alpha: byte_alpha / 128.0,
                            };
                            let original: Vec<u8> = (0..WIDTH * HEIGHT)
                                .flat_map(|p| {
                                    [
                                        (p * 13) as u8,
                                        (p * 7) as u8,
                                        (255 - p * 11) as u8,
                                        (p * 17) as u8,
                                    ]
                                })
                                .collect();
                            let tint = 0x8040_e080;
                            let actual = gpu_pixels(
                                &device,
                                &queue,
                                format,
                                &original,
                                tint,
                                blend,
                                1,
                                minified,
                                Some(case),
                            );
                            for y in 0..HEIGHT as usize {
                                for x in 0..WIDTH as usize {
                                    let index = (y * WIDTH as usize + x) * 4;
                                    let before: [u8; 4] =
                                        original[index..index + 4].try_into().unwrap();
                                    let inside = (if minified { 3..5 } else { 2..6 }).contains(&x);
                                    if !inside || (test.is_some() && byte_alpha < 0.5) {
                                        assert_eq!(
                                            &actual[index..index + 4],
                                            &before,
                                            "discard/surroundings {format:?} {blend:?} byte_alpha={byte_alpha}"
                                        );
                                    } else {
                                        let expected = cpu_pixel_alpha_test(
                                            before,
                                            x,
                                            [97, 33, 33, 169],
                                            tint,
                                            blend,
                                            minified,
                                            Some(case),
                                        );
                                        for channel in 0..4 {
                                            assert!(
                                                actual[index + channel].abs_diff(expected[channel])
                                                    <= 2,
                                                "{format:?} {blend:?} tested={} minified={minified} byte_alpha={byte_alpha} x={x} c={channel}: actual={} expected={}",
                                                test.is_some(),
                                                actual[index + channel],
                                                expected[channel]
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let case = AlphaOracleCase {
            test: Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
            sampled_alpha: 64,
            diffuse_alpha: 0.75 / 128.0,
        };
        let actual = gpu_pixels(
            &device,
            &queue,
            TextureFormat::Rgba8Unorm,
            &[0; (WIDTH * HEIGHT * 4) as usize],
            0x80a0_8080,
            ByteSpaceUiBlend::SourceAlphaAdditive,
            1,
            true,
            Some(case),
        );
        assert_eq!(
            actual[4 * 4],
            0,
            "accepted alpha remains unquantized before blending"
        );
    });
}

#[test]
#[ignore = "Requires the root owner's explicit Metal GPU lease"]
fn metal_patch_oracle_preserves_arbitrary_destination_bytes_and_original_sampling() {
    bevy::tasks::block_on(async {
        let mut options = wgpu::InstanceDescriptor::new_without_display_handle();
        options.backends = wgpu::Backends::METAL;
        let instance = wgpu::Instance::new(options);
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .unwrap();
        assert_eq!(adapter.get_info().backend, wgpu::Backend::Metal);
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .unwrap();
        for format in [
            TextureFormat::Rgba8Unorm,
            TextureFormat::Rgba8UnormSrgb,
            TextureFormat::Bgra8Unorm,
            TextureFormat::Bgra8UnormSrgb,
        ] {
            for (tint, blend) in [
                (0x8080_8080, ByteSpaceUiBlend::Opaque),
                (0x8080_e080, ByteSpaceUiBlend::Opaque),
                (0x8000_60b0, ByteSpaceUiBlend::SourceAlphaAdditive),
                (0x8080_8080, ByteSpaceUiBlend::Additive),
                (0x4080_e080, ByteSpaceUiBlend::Additive),
                (0x0000_60b0, ByteSpaceUiBlend::Additive),
                (0xc080_8080, ByteSpaceUiBlend::SourceAlphaOver),
                (0x4080_8080, ByteSpaceUiBlend::SourceAlphaOver),
                (0x8080_8080, ByteSpaceUiBlend::SourceAlphaReverseSubtract),
                (0x4080_e080, ByteSpaceUiBlend::SourceAlphaReverseSubtract),
                (0x0000_60b0, ByteSpaceUiBlend::SourceAlphaReverseSubtract),
                (0x8080_8080, ByteSpaceUiBlend::SourceAlphaReplace),
                (0x4080_e080, ByteSpaceUiBlend::SourceAlphaReplace),
                (0x0000_60b0, ByteSpaceUiBlend::SourceAlphaReplace),
            ] {
                for repetitions in [1, 2] {
                    for minified in [false, true] {
                        let mut original = Vec::new();
                        for y in 0..HEIGHT {
                            for x in 0..WIDTH {
                                original.extend_from_slice(&[
                                    (x * 31) as u8,
                                    (y * 67 + x * 11) as u8,
                                    (255 - x * 29) as u8,
                                    if matches!(
                                        blend,
                                        ByteSpaceUiBlend::Additive
                                            | ByteSpaceUiBlend::SourceAlphaReverseSubtract
                                            | ByteSpaceUiBlend::SourceAlphaReplace
                                    ) {
                                        [0, 21, 64, 127, 200, 255, 93, 231][x as usize]
                                    } else {
                                        255
                                    },
                                ]);
                            }
                        }
                        let actual = gpu_pixels(
                            &device,
                            &queue,
                            format,
                            &original,
                            tint,
                            blend,
                            repetitions,
                            minified,
                            None,
                        );
                        for y in 0..HEIGHT as usize {
                            for x in 0..WIDTH as usize {
                                let index = (y * WIDTH as usize + x) * 4;
                                let before: [u8; 4] =
                                    original[index..index + 4].try_into().unwrap();
                                if !(if minified { 3..5 } else { 2..6 }).contains(&x) {
                                    assert_eq!(
                                        &actual[index..index + 4],
                                        &before,
                                        "outside patch: {format:?}"
                                    );
                                    continue;
                                }
                                let mut expected = before;
                                for _ in 0..repetitions {
                                    expected = cpu_pixel(
                                        expected,
                                        x,
                                        [97, 33, 33, 169],
                                        tint,
                                        blend,
                                        minified,
                                    );
                                }
                                for channel in 0..4 {
                                    assert!(
                                        actual[index + channel].abs_diff(expected[channel]) <= 2,
                                        "{format:?} {blend:?} minified={minified} tint={tint:08x} x={x} y={y} c={channel}: actual={} expected={}",
                                        actual[index + channel],
                                        expected[channel]
                                    );
                                }
                                if matches!(
                                    blend,
                                    ByteSpaceUiBlend::SourceAlphaOver
                                        | ByteSpaceUiBlend::SourceAlphaReverseSubtract
                                ) && ((!minified && x < 4) || tint >> 24 == 0)
                                {
                                    assert_eq!(
                                        &actual[index..index + 4],
                                        &before,
                                        "transparent source must preserve destination"
                                    );
                                }
                                if blend == ByteSpaceUiBlend::SourceAlphaAdditive {
                                    assert_eq!(actual[index], before[0]);
                                }
                                if blend == ByteSpaceUiBlend::Additive
                                    && ((!minified && x < 4) || tint >> 24 == 0)
                                {
                                    assert_eq!(actual[index + 3], before[3]);
                                }
                                if blend == ByteSpaceUiBlend::SourceAlphaReplace
                                    && ((!minified && x < 4) || tint >> 24 == 0)
                                {
                                    assert_eq!(&actual[index..index + 4], &[0; 4]);
                                }
                            }
                        }
                    }
                }
            }
        }
    });
}

fn gpu_pixels(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: TextureFormat,
    original: &[u8],
    tint: u32,
    blend: ByteSpaceUiBlend,
    repetitions: usize,
    minified: bool,
    alpha_case: Option<AlphaOracleCase>,
) -> Vec<u8> {
    let raw_format = supported_format(format).unwrap();
    let make_texture = |format, width, height, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("byte-space oracle"),
            size: Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    let main = make_texture(
        format,
        WIDTH,
        HEIGHT,
        TextureUsages::COPY_SRC | TextureUsages::COPY_DST,
    );
    let scratch = make_texture(
        raw_format,
        WIDTH,
        HEIGHT,
        TextureUsages::COPY_SRC | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT,
    );
    let source = make_texture(
        TextureFormat::Rgba8Unorm,
        4,
        1,
        TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
    );
    let bgra = matches!(raw_format, TextureFormat::Bgra8Unorm);
    let mut storage = original.to_vec();
    if bgra {
        for pixel in storage.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
    }
    queue.write_texture(
        main.as_image_copy(),
        &storage,
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(WIDTH * 4),
            rows_per_image: Some(HEIGHT),
        },
        Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
    );
    queue.write_texture(
        source.as_image_copy(),
        &TEXELS
            .map(|mut texel| {
                if let Some(case) = alpha_case {
                    texel[3] = case.sampled_alpha;
                }
                texel
            })
            .concat(),
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(16),
            rows_per_image: Some(1),
        },
        Extent3d {
            width: 4,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("production byte-space shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("../byte_space_ui.wesl").into()),
    });
    let attributes = [
        wgpu::VertexAttribute {
            format: VertexFormat::Float32x2,
            offset: 0,
            shader_location: 0,
        },
        wgpu::VertexAttribute {
            format: VertexFormat::Float32x2,
            offset: 8,
            shader_location: 1,
        },
        wgpu::VertexAttribute {
            format: VertexFormat::Float32x4,
            offset: 16,
            shader_location: 2,
        },
    ];
    let production = pipeline_descriptor_alpha_test(
        Handle::default(),
        BindGroupLayoutDescriptor::new("oracle", &[]),
        raw_format,
        blend,
        alpha_case.and_then(|case| case.test),
    );
    let fragment = production.fragment.unwrap();
    let target = fragment.targets[0].clone();
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("byte-space oracle"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: 32,
                step_mode: VertexStepMode::Vertex,
                attributes: &attributes,
            })],
        },
        primitive: PrimitiveState {
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: fragment.entry_point.as_deref(),
            compilation_options: Default::default(),
            targets: &[target],
        }),
        multiview_mask: None,
        cache: None,
    });
    let source_view = source.create_view(&Default::default());
    let sampler = device.create_sampler(&gauge_sampler_descriptor());
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&source_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    let mut color = tint_loaded_rgba([97, 33, 33, 169], tint).map(|v| f32::from(v) / 255.0);
    if let Some(case) = alpha_case {
        color[3] = case.diffuse_alpha;
    }
    let half_width = if minified { 0.25 } else { 0.5 };
    let positions = [
        [-half_width, 1.0],
        [half_width, 1.0],
        [-half_width, -1.0],
        [half_width, -1.0],
    ];
    let (left, right) = if minified { (0.0, 1.0) } else { (0.25, 0.75) };
    let uv = [[left, 0.0], [right, 0.0], [left, 1.0], [right, 1.0]];
    let mut vertices = Vec::new();
    for index in [0, 2, 1, 1, 2, 3] {
        for value in positions[index].into_iter().chain(uv[index]).chain(color) {
            vertices.extend_from_slice(&f32::to_le_bytes(value));
        }
    }
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: None,
        contents: &vertices,
        usage: BufferUsages::VERTEX,
    });
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 256 * u64::from(HEIGHT),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    let extent = Extent3d {
        width: WIDTH,
        height: HEIGHT,
        depth_or_array_layers: 1,
    };
    encoder.copy_texture_to_texture(main.as_image_copy(), scratch.as_image_copy(), extent);
    let view = scratch.create_view(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.set_vertex_buffer(0, buffer.slice(..));
        for _ in 0..repetitions {
            pass.draw(0..6, 0..1);
        }
    }
    encoder.copy_texture_to_texture(scratch.as_image_copy(), main.as_image_copy(), extent);
    encoder.copy_texture_to_buffer(
        main.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(256),
                rows_per_image: Some(HEIGHT),
            },
        },
        extent,
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    readback.slice(..).map_async(MapMode::Read, move |result| {
        tx.send(result).unwrap();
    });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(30)),
        })
        .unwrap();
    rx.recv().unwrap().unwrap();
    let bytes = readback.slice(..).get_mapped_range().unwrap();
    let mut result = Vec::new();
    for row in bytes.as_chunks::<256>().0 {
        result.extend_from_slice(&row[..WIDTH as usize * 4]);
    }
    drop(bytes);
    readback.unmap();
    if bgra {
        for pixel in result.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
    }
    result
}
