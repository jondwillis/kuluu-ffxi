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

#[test]
#[ignore = "Requires the root owner's explicit Metal GPU lease"]
fn actual_bevy_reverse_subtract_preserves_ui_order_surroundings_and_runner_ownership() {
    for (use_2d, use_hdr) in [(false, false), (true, false), (false, true)] {
        let baseline = render_blend_fixture(
            false,
            use_2d,
            use_hdr,
            &mut None,
            ByteSpaceUiBlend::SourceAlphaReverseSubtract,
        );
        let selected = render_blend_fixture(
            true,
            use_2d,
            use_hdr,
            &mut None,
            ByteSpaceUiBlend::SourceAlphaReverseSubtract,
        );
        for y in 0..SIZE.y {
            for x in 0..SIZE.x {
                let index = ((y * SIZE.x + x) * 4) as usize;
                let first = (8..24).contains(&x) && (8..16).contains(&y);
                let second = (16..24).contains(&x) && (8..16).contains(&y);
                let foreground = (18..22).contains(&x) && (10..14).contains(&y);
                let mut expected: [u8; 3] = baseline[index..index + 3].try_into().unwrap();
                if first && !foreground {
                    expected[1] = expected[1].saturating_sub(48);
                    expected[2] = expected[2].saturating_sub(90);
                    if second {
                        expected[1] = expected[1].saturating_sub(90);
                        expected[2] = expected[2].saturating_sub(48);
                    }
                }
                assert_eq!(
                    &selected[index..index + 3],
                    &expected,
                    "2d={use_2d} HDR={use_hdr} x={x} y={y}"
                );
                if !first || foreground {
                    assert_eq!(&selected[index..index + 4], &baseline[index..index + 4]);
                }
            }
        }
    }
}

#[test]
#[ignore = "Requires the root owner's explicit Metal GPU lease"]
fn actual_bevy_additive_keeps_zero_alpha_color_minification_and_ui_order() {
    for (use_2d, use_hdr) in [(false, false), (true, false), (false, true)] {
        for sampling in [
            BlendFixtureSampling::ZeroAlpha,
            BlendFixtureSampling::MinifiedZeroAlpha,
        ] {
            let mut baseline_hdr = None;
            let mut selected_hdr = None;
            let baseline = render_blend_sampling_fixture(
                false,
                use_2d,
                use_hdr,
                &mut baseline_hdr,
                ByteSpaceUiBlend::Additive,
                sampling,
            );
            let selected = render_blend_sampling_fixture(
                true,
                use_2d,
                use_hdr,
                &mut selected_hdr,
                ByteSpaceUiBlend::Additive,
                sampling,
            );
            for y in 0..SIZE.y {
                for x in 0..SIZE.x {
                    let index = ((y * SIZE.x + x) * 4) as usize;
                    let first = (8..24).contains(&x) && (8..16).contains(&y);
                    let second = (16..24).contains(&x) && (8..16).contains(&y);
                    let foreground = (18..22).contains(&x) && (10..14).contains(&y);
                    if first && !foreground {
                        let (first_source, second_source) =
                            if sampling == BlendFixtureSampling::MinifiedZeroAlpha {
                                ([0, 75, 166], [0, 138, 90])
                            } else {
                                ([0, 192, 255], [0, 255, 192])
                            };
                        let mut expected: [u8; 3] = baseline[index..index + 3].try_into().unwrap();
                        for channel in 0..3 {
                            expected[channel] =
                                expected[channel].saturating_add(first_source[channel]);
                            if second {
                                expected[channel] =
                                    expected[channel].saturating_add(second_source[channel]);
                            }
                            assert!(
                                selected[index + channel].abs_diff(expected[channel]) <= 1,
                                "2d={use_2d} HDR={use_hdr} minified={} x={x} y={y} c={channel}: actual={} expected={}",
                                sampling == BlendFixtureSampling::MinifiedZeroAlpha,
                                selected[index + channel],
                                expected[channel]
                            );
                        }
                    } else {
                        assert_eq!(&selected[index..index + 4], &baseline[index..index + 4]);
                        if use_hdr {
                            let offset = ((y * SIZE.x + x) * 8) as usize;
                            assert_eq!(
                                &selected_hdr.as_ref().unwrap()[offset..offset + 8],
                                &baseline_hdr.as_ref().unwrap()[offset..offset + 8]
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "Requires the root owner's explicit Metal GPU lease"]
fn actual_bevy_optional_alpha_test_is_per_quad_and_follows_component_lifecycle() {
    for (use_2d, use_hdr) in [(true, false), (false, false), (false, true)] {
        let mut baseline_hdr = None;
        let mut selected_hdr = None;
        let baseline = render_blend_sampling_fixture(
            false,
            use_2d,
            use_hdr,
            &mut baseline_hdr,
            ByteSpaceUiBlend::Additive,
            BlendFixtureSampling::MixedAlphaTest,
        );
        let selected = render_blend_sampling_fixture(
            true,
            use_2d,
            use_hdr,
            &mut selected_hdr,
            ByteSpaceUiBlend::Additive,
            BlendFixtureSampling::MixedAlphaTest,
        );
        for y in 0..SIZE.y {
            for x in 0..SIZE.x {
                let index = ((y * SIZE.x + x) * 4) as usize;
                let untested = (16..24).contains(&x) && (8..16).contains(&y);
                let foreground = (18..22).contains(&x) && (10..14).contains(&y);
                if untested && !foreground {
                    assert_eq!(&selected[index..index + 3], &[100, 255, 252]);
                } else {
                    assert_eq!(&selected[index..index + 4], &baseline[index..index + 4]);
                    if use_hdr {
                        let offset = ((y * SIZE.x + x) * 8) as usize;
                        assert_eq!(
                            &selected_hdr.as_ref().unwrap()[offset..offset + 8],
                            &baseline_hdr.as_ref().unwrap()[offset..offset + 8]
                        );
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "Requires the root owner's explicit Metal GPU lease"]
fn actual_bevy_source_alpha_replace_preserves_ui_order_and_surroundings() {
    for (use_2d, use_hdr) in [(false, false), (true, false), (false, true)] {
        let baseline = render_blend_fixture(
            false,
            use_2d,
            use_hdr,
            &mut None,
            ByteSpaceUiBlend::SourceAlphaReplace,
        );
        let selected = render_blend_fixture(
            true,
            use_2d,
            use_hdr,
            &mut None,
            ByteSpaceUiBlend::SourceAlphaReplace,
        );
        for y in 0..SIZE.y {
            for x in 0..SIZE.x {
                let index = ((y * SIZE.x + x) * 4) as usize;
                let first = (8..24).contains(&x) && (8..16).contains(&y);
                let second = (16..24).contains(&x) && (8..16).contains(&y);
                let foreground = (18..22).contains(&x) && (10..14).contains(&y);
                if first && !foreground {
                    let expected = if second { [0, 90, 48] } else { [0, 48, 90] };
                    assert_eq!(
                        &selected[index..index + 3],
                        &expected,
                        "2d={use_2d} HDR={use_hdr} x={x} y={y}"
                    );
                } else {
                    assert_eq!(&selected[index..index + 4], &baseline[index..index + 4]);
                }
            }
        }
    }
}

#[test]
#[ignore = "Requires the root owner's explicit Metal GPU lease"]
fn actual_bevy_direct_material_absence_preserves_full_output_order_and_surroundings() {
    for (use_2d, use_hdr) in [(true, false), (false, false), (false, true)] {
        let mut baseline_hdr = None;
        let mut authored_hdr = None;
        let mut direct_hdr = None;
        let baseline = render_blend_sampling_material_fixture(
            false,
            use_2d,
            use_hdr,
            &mut baseline_hdr,
            ByteSpaceUiBlend::SourceAlphaAdditive,
            BlendFixtureSampling::Existing,
            false,
        );
        let authored = render_blend_sampling_material_fixture(
            true,
            use_2d,
            use_hdr,
            &mut authored_hdr,
            ByteSpaceUiBlend::SourceAlphaAdditive,
            BlendFixtureSampling::Existing,
            true,
        );
        let direct = render_blend_sampling_material_fixture(
            true,
            use_2d,
            use_hdr,
            &mut direct_hdr,
            ByteSpaceUiBlend::SourceAlphaAdditive,
            BlendFixtureSampling::Existing,
            false,
        );
        assert_eq!(
            direct, authored,
            "complete encoded output 2d={use_2d} HDR={use_hdr}"
        );
        assert_ne!(direct, baseline, "direct quads must actually render");
        if use_hdr {
            assert_eq!(direct_hdr, authored_hdr, "complete half-float output");
        }
        for y in 0..SIZE.y {
            for x in 0..SIZE.x {
                let offset = ((y * SIZE.x + x) * 4) as usize;
                let inside = (8..24).contains(&x) && (8..16).contains(&y);
                let second = (16..24).contains(&x) && (8..16).contains(&y);
                let foreground = (18..22).contains(&x) && (10..14).contains(&y);
                let mut expected: [u8; 3] = baseline[offset..offset + 3].try_into().unwrap();
                if inside && !foreground {
                    expected[1] = expected[1].saturating_add(48);
                    expected[2] = expected[2].saturating_add(90);
                    if second {
                        expected[1] = expected[1].saturating_add(90);
                        expected[2] = expected[2].saturating_add(48);
                    }
                }
                assert_eq!(
                    &direct[offset..offset + 3],
                    &expected,
                    "direct blend/order 2d={use_2d} HDR={use_hdr} x={x} y={y}"
                );
                if !inside || foreground {
                    assert_eq!(&direct[offset..offset + 4], &baseline[offset..offset + 4]);
                    if use_hdr {
                        let raw_offset = ((y * SIZE.x + x) * 8) as usize;
                        assert_eq!(
                            &direct_hdr.as_ref().unwrap()[raw_offset..raw_offset + 8],
                            &baseline_hdr.as_ref().unwrap()[raw_offset..raw_offset + 8]
                        );
                    }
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
    render_blend_fixture(
        selected,
        use_2d,
        use_hdr,
        hdr_bytes,
        ByteSpaceUiBlend::SourceAlphaAdditive,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlendFixtureSampling {
    Existing,
    ZeroAlpha,
    MinifiedZeroAlpha,
    MixedAlphaTest,
}

fn render_blend_fixture(
    selected: bool,
    use_2d: bool,
    use_hdr: bool,
    hdr_bytes: &mut Option<Vec<u8>>,
    blend: ByteSpaceUiBlend,
) -> Vec<u8> {
    render_blend_sampling_fixture(
        selected,
        use_2d,
        use_hdr,
        hdr_bytes,
        blend,
        BlendFixtureSampling::Existing,
    )
}

fn render_blend_sampling_fixture(
    selected: bool,
    use_2d: bool,
    use_hdr: bool,
    hdr_bytes: &mut Option<Vec<u8>>,
    blend: ByteSpaceUiBlend,
    sampling: BlendFixtureSampling,
) -> Vec<u8> {
    render_blend_sampling_material_fixture(
        selected, use_2d, use_hdr, hdr_bytes, blend, sampling, true,
    )
}

fn render_blend_sampling_material_fixture(
    selected: bool,
    use_2d: bool,
    use_hdr: bool,
    hdr_bytes: &mut Option<Vec<u8>>,
    blend: ByteSpaceUiBlend,
    sampling: BlendFixtureSampling,
    authored_material: bool,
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
        let (width, bytes) = match sampling {
            BlendFixtureSampling::Existing => (1, vec![255; 4]),
            BlendFixtureSampling::ZeroAlpha | BlendFixtureSampling::MixedAlphaTest => {
                (1, vec![255, 255, 255, 0])
            }
            BlendFixtureSampling::MinifiedZeroAlpha => (
                64,
                [
                    [20, 40, 60, 0],
                    [60, 80, 100, 0],
                    [100, 120, 140, 0],
                    [140, 160, 180, 0],
                ]
                .concat()
                .repeat(16),
            ),
        };
        if sampling != BlendFixtureSampling::Existing {
            assert!(bytes.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0));
        }
        let source = Image::new(
            Extent3d {
                width,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            bytes,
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
        loaded_colors: if sampling == BlendFixtureSampling::Existing {
            [[97, 33, 33, 169]; 4]
        } else {
            [[128, 128, 128, 169]; 4]
        },
        material: authored_material.then_some(crate::ui_element_atlas::PreparedUiMaterial {
            alpha_blend_enabled: true,
            source_blend_factor: ffxi_dat::ui_element::BlendFactor::Texture,
            dest_blend_factor: ffxi_dat::ui_element::BlendFactor::Zero,
            blend_operation: ffxi_dat::ui_element::BlendFactor::Frame,
        }),
    };
    let mut first_quad = None;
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
            let mut first = parent.spawn((
                node(8.0, 8.0, 16.0, 8.0),
                ByteSpaceUiQuad {
                    prepared: prepared.clone(),
                    tint_argb: 0x8000_60b0,
                    blend,
                },
            ));
            if sampling == BlendFixtureSampling::MixedAlphaTest {
                first.insert(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte);
            }
            first_quad = Some(first.id());
            parent.spawn((
                node(16.0, 8.0, 8.0, 8.0),
                ByteSpaceUiQuad {
                    prepared,
                    tint_argb: 0x8000_b060,
                    blend,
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
    if selected && blend == ByteSpaceUiBlend::SourceAlphaAdditive {
        exercise_lifecycle(&mut app, &target, camera, &pixels);
    }
    if selected && sampling == BlendFixtureSampling::MixedAlphaTest {
        let entity = first_quad.unwrap();
        let extracted_test = |app: &App| {
            app.sub_app(RenderApp)
                .world()
                .resource::<ExtractedQuads>()
                .0
                .values()
                .find(|quad| quad.main.id() == entity)
                .unwrap()
                .alpha_test
        };
        assert_eq!(
            extracted_test(&app),
            Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
        );
        app.world_mut()
            .entity_mut(entity)
            .remove::<ByteSpaceUiAlphaTest>();
        let untested = capture_labelled(
            &mut app,
            target.clone(),
            true,
            Some([100, 50, 60]),
            "alpha test component removed",
        );
        assert_eq!(extracted_test(&app), None);
        let probe = ((9 * SIZE.x + 10) * 4) as usize;
        assert_ne!(&untested[probe..probe + 3], &pixels[probe..probe + 3]);
        app.world_mut()
            .entity_mut(entity)
            .insert(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte);
        let tested = capture_labelled(
            &mut app,
            target.clone(),
            true,
            Some([100, 50, 60]),
            "alpha test component restored",
        );
        assert_eq!(
            extracted_test(&app),
            Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
        );
        assert_eq!(tested, pixels);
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
    headless_with_panel_gate(selected, false)
}

#[derive(Clone, Copy)]
enum PanelGateKind {
    Combat,
    Catalogue,
}
impl PanelGateKind {
    fn install(self, app: &mut App) {
        match self {
            Self::Combat => {
                app.add_plugins(crate::combat_vitals_panel_gate::CombatVitalsPanelGatePlugin);
            }
            Self::Catalogue => {
                app.add_plugins(crate::catalogue_panel_gate::CataloguePanelGatePlugin);
            }
        }
    }
    fn request(self, app: &mut App, root: Entity, required_quads: Vec<Entity>) {
        match self {
            Self::Combat => {
                app.world_mut().entity_mut(root).insert(
                    crate::combat_vitals_panel_gate::CombatVitalsPanelRequest {
                        instance: 1,
                        source_revision: 1,
                        required_quads,
                    },
                );
            }
            Self::Catalogue => {
                app.world_mut()
                    .entity_mut(root)
                    .insert(crate::catalogue_panel_gate::CataloguePanelRequest { required_quads });
            }
        }
    }
    fn revision(self, app: &mut App, root: Entity, revision: u64) {
        if let Self::Combat = self {
            app.world_mut()
                .get_mut::<crate::combat_vitals_panel_gate::CombatVitalsPanelRequest>(root)
                .unwrap()
                .source_revision = revision;
        }
    }
    fn required(self, app: &mut App, root: Entity, required_quads: Vec<Entity>) {
        match self {
            Self::Combat => {
                app.world_mut()
                    .get_mut::<crate::combat_vitals_panel_gate::CombatVitalsPanelRequest>(root)
                    .unwrap()
                    .required_quads = required_quads;
            }
            Self::Catalogue => {
                app.world_mut()
                    .get_mut::<crate::catalogue_panel_gate::CataloguePanelRequest>(root)
                    .unwrap()
                    .required_quads = required_quads;
            }
        }
    }
    fn remove(self, app: &mut App, root: Entity) {
        match self {
            Self::Combat => {
                app.world_mut()
                    .entity_mut(root)
                    .remove::<crate::combat_vitals_panel_gate::CombatVitalsPanelRequest>();
            }
            Self::Catalogue => {
                app.world_mut()
                    .entity_mut(root)
                    .remove::<crate::catalogue_panel_gate::CataloguePanelRequest>();
            }
        }
    }
}

fn headless_with_panel_gate(selected: bool, gate: bool) -> App {
    headless_with_selected_gate(selected, gate.then_some(PanelGateKind::Combat))
}

fn headless_with_selected_gate(selected: bool, gate: Option<PanelGateKind>) -> App {
    headless_with_selected_gates(selected, gate.as_slice(), None)
}

fn headless_with_selected_gates(
    selected: bool,
    gates: &[PanelGateKind],
    ordinary_root: Option<Arc<ffxi_dat::DatRoot>>,
) -> App {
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
    if let Some(root) = ordinary_root {
        use crate::catalogue_art::{
            CatalogueArtPlugin, CatalogueArtTheme, CatalogueOrdinaryFace,
            CatalogueOrdinaryFaceSelection, CatalogueTheme,
        };
        app.insert_resource(crate::hud::item_dat_root::ItemDatRoot(Some(root.clone())))
            .insert_resource(crate::ui_element_atlas::UiElementDatRoot(Some(root)))
            .insert_resource(CatalogueArtTheme(Some(
                CatalogueTheme::from_file_id(14).unwrap(),
            )))
            .insert_resource(CatalogueOrdinaryFaceSelection(Some(
                CatalogueOrdinaryFace::OctoberEnglish,
            )))
            .init_resource::<crate::ui_element_atlas::UiElementAtlas>()
            .add_plugins(CatalogueArtPlugin);
    }
    for gate in gates {
        gate.install(&mut app);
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
    let Some(quads) = world.get_resource::<ExtractedQuads>() else {
        return false;
    };
    if quads.0.is_empty() {
        return false;
    }
    let mut required: HashMap<Entity, Vec<MainEntity>> = HashMap::new();
    for quad in quads.0.values() {
        required.entry(quad.camera).or_default().push(quad.main);
    }
    required
        .iter()
        .all(|(camera, members)| required_quads_ready(world, *camera, members))
}

fn capture(
    app: &mut App,
    target: Handle<Image>,
    required_byte: bool,
    first_pixel: Option<[u8; 3]>,
) -> Vec<u8> {
    capture_labelled(app, target, required_byte, first_pixel, "existing fixture")
}

fn capture_labelled(
    app: &mut App,
    target: Handle<Image>,
    required_byte: bool,
    first_pixel: Option<[u8; 3]>,
    label: &str,
) -> Vec<u8> {
    eprintln!("capture stage={label} required_byte={required_byte} first_pixel={first_pixel:?}");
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
    let mut observed = None;
    let mut readbacks = 0;
    let mut ready_readbacks = 0;
    let mut matching_readbacks = 0;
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
            readbacks += 1;
            observed = Some(pixels.clone());
            let byte_ready = byte_pipelines_ready(app);
            ready_readbacks += usize::from(byte_ready);
            if required_byte && !byte_ready {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            }
            if let Some(expected) = first_pixel {
                if pixels.get(..3) != Some(&expected[..]) {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    continue;
                }
            }
            matching_readbacks += 1;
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
    if stable < 2 {
        let world = app.sub_app(RenderApp).world();
        let gpu_images = world.resource::<RenderAssets<GpuImage>>();
        let extracted = world.resource::<bevy::ui_render::ExtractedUiNodes>();
        let phases = world.resource::<ViewSortedRenderPhases<TransparentUi>>();
        eprintln!(
            "capture failure stage={label} readbacks={readbacks} byte_ready={ready_readbacks} matching={matching_readbacks} stable={stable} byte_quads={} phase_items={}",
            world.resource::<ExtractedQuads>().0.len(),
            phases
                .values()
                .map(|phase| phase.items.len())
                .sum::<usize>(),
        );
        for quad in world.resource::<ExtractedQuads>().0.values() {
            eprintln!(
                "byte main={:?} camera={:?} image={:?} gpu_image={}",
                quad.main,
                quad.camera,
                quad.image,
                gpu_images.get(quad.image).is_some(),
            );
        }
        let cache = world.resource::<PipelineCache>();
        if let Some(gpu) = world.get_resource::<ByteSpaceGpu>() {
            for (key, pipeline) in &gpu.pipelines {
                eprintln!(
                    "byte pipeline={key:?} compiled={}",
                    cache.get_render_pipeline(*pipeline).is_some(),
                );
            }
        }
        for (main, (camera, nodes)) in &extracted.uinodes {
            for (entity, node) in nodes {
                eprintln!(
                    "ordinary main={main:?} camera={camera:?} render={entity:?} image={:?} gpu_image={}",
                    node.image,
                    gpu_images.get(node.image).is_some(),
                );
            }
        }
        if let Some(pixels) = observed {
            for (x, y) in [(0, 0), (3, 3), (10, 9), (41, 5), (49, 5)] {
                let offset = ((y * SIZE.x + x) * 4) as usize;
                eprintln!(
                    "last pixel stage={label} x={x} y={y} rgba={:?}",
                    pixels.get(offset..offset + 4)
                );
            }
        }
    }
    assert!(
        stable >= 2,
        "headless UI fixture did not settle with expected draws: {label}"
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
            ordinary_probe = Some(parent.spawn(node(41.0, 66.0, 29.440_002, 6.0)).id());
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
    for pixel in pixels.as_chunks::<4>().0 {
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

#[test]
#[ignore = "Requires the root owner's explicit Metal GPU lease"]
fn actual_bevy_combat_panel_gate_warms_and_suppresses_complete_owned_surface() {
    exercise_complete_panel_gate(PanelGateKind::Combat);
}

#[test]
#[ignore = "Requires the root owner's explicit Metal GPU lease"]
fn actual_bevy_catalogue_panel_gate_warms_and_suppresses_complete_owned_surface() {
    exercise_complete_panel_gate(PanelGateKind::Catalogue);
}

#[derive(Resource)]
struct WithheldCursorGpuImages {
    withheld: std::collections::HashSet<bevy::asset::AssetId<Image>>,
    held: HashMap<bevy::asset::AssetId<Image>, GpuImage>,
}

fn withhold_cursor_gpu_images(
    mut control: ResMut<WithheldCursorGpuImages>,
    mut images: ResMut<RenderAssets<GpuImage>>,
) {
    let withheld: Vec<_> = control.withheld.iter().copied().collect();
    for id in withheld {
        if let Some(image) = images.remove(id) {
            assert!(control.held.insert(id, image).is_none());
        }
    }
    let restore: Vec<_> = control
        .held
        .keys()
        .filter(|id| !control.withheld.contains(id))
        .copied()
        .collect();
    for id in restore {
        let image = control.held.remove(&id).unwrap();
        assert!(images.insert(id, image).is_none());
    }
}

#[test]
#[ignore = "Requires the root owner's explicit Metal GPU lease"]
fn actual_bevy_catalogue_gate_before_ordinary_cursor_gpu_readiness() {
    exercise_catalogue_cursor_gpu_readiness(false);
}

#[test]
#[ignore = "Requires the root owner's explicit Metal GPU lease"]
fn actual_bevy_catalogue_gate_requires_all_cursor_gpu_images_and_active_draw() {
    exercise_catalogue_cursor_gpu_readiness(true);
}

#[derive(Resource)]
struct PendingCursorPipeline {
    main: MainEntity,
    pipeline: CachedRenderPipelineId,
}

fn delay_cursor_pipeline(
    pending: Option<Res<PendingCursorPipeline>>,
    mut phases: ResMut<ViewSortedRenderPhases<TransparentUi>>,
) {
    let Some(pending) = pending else {
        return;
    };
    for phase in phases.values_mut() {
        for item in phase.items.values_mut() {
            if item.entity.1 == pending.main {
                item.pipeline = pending.pipeline;
            }
        }
    }
}

fn assert_cursor_combat_probe(pixels: &[u8], selected: bool) {
    if selected {
        let offset = ((25 * SIZE.x + 55) * 4) as usize;
        assert_eq!(&pixels[offset..offset + 3], &[0, 0, 255]);
    }
}

fn exercise_pending_cursor_pipeline(app: &mut App, target: Handle<Image>, cursor: Entity) {
    let missing_shader = app.world().resource::<Assets<Shader>>().reserve_handle();
    let world = app.sub_app_mut(RenderApp).world_mut();
    let main = MainEntity::from(cursor);
    let source = world
        .resource::<ViewSortedRenderPhases<TransparentUi>>()
        .values()
        .flat_map(|phase| phase.items.values())
        .find(|item| item.entity.1 == main)
        .unwrap()
        .pipeline;
    let cache = world.resource::<PipelineCache>();
    let mut descriptor = cache.get_render_pipeline_descriptor(source).clone();
    descriptor.vertex.shader = missing_shader.clone();
    descriptor.fragment.as_mut().unwrap().shader = missing_shader;
    let pipeline = cache.queue_render_pipeline(descriptor);
    world.insert_resource(PendingCursorPipeline { main, pipeline });
    app.sub_app_mut(RenderApp).add_systems(
        Render,
        delay_cursor_pipeline
            .after(RenderSystems::Queue)
            .before(RenderSystems::PhaseSort),
    );
    let pending = capture_labelled(
        app,
        target.clone(),
        true,
        Some([100, 50, 60]),
        "cursor exact pipeline pending",
    );
    assert_complete_panel(&pending, false);
    assert_cursor_combat_probe(&pending, true);
    assert!(
        app.sub_app(RenderApp)
            .world()
            .resource::<PipelineCache>()
            .get_render_pipeline(pipeline)
            .is_none()
    );
    app.sub_app_mut(RenderApp)
        .world_mut()
        .remove_resource::<PendingCursorPipeline>();
    let ready = capture_labelled(
        app,
        target,
        true,
        Some([100, 50, 60]),
        "cursor exact pipeline recovered",
    );
    assert_complete_panel(&ready, true);
    assert_cursor_combat_probe(&ready, true);
}

fn exercise_catalogue_cursor_gpu_readiness(dependencies: bool) {
    for (use_2d, use_hdr) in [(true, false), (false, false), (false, true)] {
        let gates: &[_] = if dependencies {
            &[PanelGateKind::Catalogue, PanelGateKind::Combat]
        } else {
            &[PanelGateKind::Catalogue]
        };
        let mut app = headless_with_selected_gates(true, gates, None);
        let image = |bytes, format| {
            Image::new(
                Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                bytes,
                format,
                RenderAssetUsages::default(),
            )
        };
        let (target, backdrop, source, cursor_image, inactive_image) = {
            let mut images = app.world_mut().resource_mut::<Assets<Image>>();
            let mut target =
                Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba8UnormSrgb, None);
            target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
            (
                images.add(target),
                images.add(image(vec![100, 50, 60, 255], TextureFormat::Rgba8UnormSrgb)),
                images.add(image(vec![255; 4], TextureFormat::Rgba8Unorm)),
                images.add(image(vec![0, 255, 255, 255], TextureFormat::Rgba8UnormSrgb)),
                images.add(image(vec![255, 255, 0, 255], TextureFormat::Rgba8UnormSrgb)),
            )
        };
        app.sub_app_mut(RenderApp)
            .insert_resource(WithheldCursorGpuImages {
                withheld: [cursor_image.id(), inactive_image.id()]
                    .into_iter()
                    .collect(),
                held: HashMap::new(),
            })
            .add_systems(
                Render,
                withhold_cursor_gpu_images
                    .after(RenderSystems::PrepareAssets)
                    .before(RenderSystems::Queue),
            );
        for handle in [&cursor_image, &inactive_image] {
            let images = app.world().resource::<Assets<Image>>();
            let image = images.get(handle).unwrap();
            assert_eq!(image.asset_usage, RenderAssetUsages::default());
        }
        let camera = if use_2d {
            app.world_mut().spawn(Camera2d).id()
        } else {
            app.world_mut()
                .spawn((
                    Camera3d::default(),
                    Tonemapping::None,
                    DebandDither::Disabled,
                    Transform::from_xyz(0.0, 0.0, 5.0),
                ))
                .id()
        };
        app.world_mut()
            .entity_mut(camera)
            .insert(RenderTarget::Image(target.clone().into()));
        if use_hdr {
            app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
        }
        let clear = capture_labelled(
            &mut app,
            target.clone(),
            false,
            None,
            &format!("stock control: 2d={use_2d} hdr={use_hdr} camera only"),
        );
        let backdrop_entity = app
            .world_mut()
            .spawn((
                node(0.0, 0.0, 64.0, 32.0),
                UiTargetCamera(camera),
                GlobalZIndex(-1),
                ImageNode::new(backdrop),
            ))
            .id();
        let root = app
            .world_mut()
            .spawn((node(0.0, 0.0, 64.0, 32.0), UiTargetCamera(camera)))
            .id();
        let mut frames = Vec::new();
        let mut cursor_nodes = Vec::new();
        for (index, handle) in [cursor_image.clone(), inactive_image.clone()]
            .into_iter()
            .enumerate()
        {
            let frame = app
                .world_mut()
                .spawn((
                    node(40.0 + index as f32 * 8.0, 4.0, 4.0, 4.0),
                    ChildOf(root),
                    if index == 0 {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    },
                ))
                .id();
            let cursor_node = app
                .world_mut()
                .spawn((
                    node(0.0, 0.0, 4.0, 4.0),
                    ImageNode::new(handle),
                    ChildOf(frame),
                ))
                .id();
            cursor_nodes.push(cursor_node);
            frames.push(frame);
        }
        let fitted = capture_labelled(
            &mut app,
            target.clone(),
            false,
            None,
            &format!(
                "stock control: 2d={use_2d} hdr={use_hdr} Auto with withheld cursor GPU images"
            ),
        );
        for y in 0..SIZE.y {
            for x in 0..SIZE.x {
                let offset = ((y * SIZE.x + x) * 4) as usize;
                if (16..48).contains(&x) {
                    assert_eq!(&fitted[offset..offset + 3], &[100, 50, 60]);
                } else {
                    assert_eq!(&fitted[offset..offset + 4], &clear[offset..offset + 4]);
                }
            }
        }
        app.world_mut()
            .get_mut::<ImageNode>(backdrop_entity)
            .unwrap()
            .image_mode = NodeImageMode::Stretch;
        let stretched = capture_labelled(
            &mut app,
            target.clone(),
            false,
            Some([100, 50, 60]),
            &format!(
                "stock control: 2d={use_2d} hdr={use_hdr} Stretch with withheld cursor GPU images"
            ),
        );
        for pixel in stretched.as_chunks::<4>().0 {
            assert_eq!(&pixel[..3], &[100, 50, 60]);
        }
        for x in [2.0, 8.0, 14.0] {
            app.world_mut().spawn((
                node(x, 2.0, 4.0, 4.0),
                BackgroundColor(Color::srgb(0.0, 1.0, 0.0)),
                ChildOf(root),
            ));
        }
        let fill = app
            .world_mut()
            .spawn((
                node(8.0, 8.0, 16.0, 8.0),
                ChildOf(root),
                ByteSpaceUiQuad {
                    prepared: PreparedUiQuad {
                        image: source,
                        rect: Rect::new(0.0, 0.0, 1.0, 1.0),
                        rotation: Rot2::IDENTITY,
                        uvs: [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE],
                        loaded_colors: [[97, 33, 33, 169]; 4],
                        material: Some(crate::ui_element_atlas::PreparedUiMaterial {
                            alpha_blend_enabled: true,
                            source_blend_factor: ffxi_dat::ui_element::BlendFactor::Texture,
                            dest_blend_factor: ffxi_dat::ui_element::BlendFactor::Zero,
                            blend_operation: ffxi_dat::ui_element::BlendFactor::Frame,
                        }),
                    },
                    tint_argb: 0x8000_60b0,
                    blend: ByteSpaceUiBlend::SourceAlphaAdditive,
                },
            ))
            .id();
        PanelGateKind::Catalogue.request(&mut app, root, vec![fill]);
        if dependencies {
            app.world_mut().entity_mut(root).insert(
                crate::catalogue_panel_gate::CataloguePanelImageDependencies {
                    subtrees: frames.clone(),
                },
            );
        }
        if dependencies {
            let combat = app
                .world_mut()
                .spawn((node(54.0, 24.0, 4.0, 4.0), UiTargetCamera(camera)))
                .id();
            app.world_mut().spawn((
                node(0.0, 0.0, 4.0, 4.0),
                BackgroundColor(Color::srgb(0.0, 0.0, 1.0)),
                ChildOf(combat),
            ));
            PanelGateKind::Combat.request(&mut app, combat, vec![]);
        }
        let before = capture_labelled(
            &mut app,
            target.clone(),
            true,
            Some([100, 50, 60]),
            &format!(
                "cursor before: 2d={use_2d} hdr={use_hdr} CPU-ready withheld active GPU image"
            ),
        );
        assert_complete_panel(&before, !dependencies);
        assert_cursor_combat_probe(&before, dependencies);
        let rgb = |pixels: &[u8], x, y| {
            let offset = ((y * SIZE.x + x) * 4) as usize;
            <[u8; 3]>::try_from(&pixels[offset..offset + 3]).unwrap()
        };
        assert_eq!(rgb(&before, 41, 5), rgb(&before, 0, 0));
        assert_eq!(rgb(&before, 49, 5), rgb(&before, 0, 0));
        let gpu_images = app
            .sub_app(RenderApp)
            .world()
            .resource::<RenderAssets<GpuImage>>();
        assert!(gpu_images.get(cursor_image.id()).is_none());
        assert!(gpu_images.get(inactive_image.id()).is_none());
        for handle in [&cursor_image, &inactive_image] {
            let images = app.world().resource::<Assets<Image>>();
            assert_eq!(
                images.get(handle).unwrap().asset_usage,
                RenderAssetUsages::default()
            );
        }
        assert_eq!(
            app.world().get::<Visibility>(frames[1]),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.sub_app(RenderApp)
                .world()
                .resource::<WithheldCursorGpuImages>()
                .held
                .len(),
            2
        );
        app.sub_app_mut(RenderApp)
            .world_mut()
            .resource_mut::<WithheldCursorGpuImages>()
            .withheld
            .remove(&cursor_image.id());
        let after = capture_labelled(
            &mut app,
            target.clone(),
            true,
            Some([100, 50, 60]),
            &format!("cursor before: 2d={use_2d} hdr={use_hdr} active GPU image restored"),
        );
        assert_complete_panel(&after, !dependencies);
        assert_cursor_combat_probe(&after, dependencies);
        assert_eq!(
            rgb(&after, 41, 5),
            if dependencies {
                [100, 50, 60]
            } else {
                [0, 255, 255]
            }
        );
        assert_eq!(rgb(&after, 49, 5), rgb(&after, 0, 0));
        let gpu_images = app
            .sub_app(RenderApp)
            .world()
            .resource::<RenderAssets<GpuImage>>();
        assert!(gpu_images.get(cursor_image.id()).is_some());
        assert!(gpu_images.get(inactive_image.id()).is_none());
        app.sub_app_mut(RenderApp)
            .world_mut()
            .resource_mut::<WithheldCursorGpuImages>()
            .withheld
            .clear();
        let restored = capture_labelled(
            &mut app,
            target.clone(),
            true,
            Some([100, 50, 60]),
            &format!("cursor before: 2d={use_2d} hdr={use_hdr} all GPU images restored"),
        );
        assert_complete_panel(&restored, true);
        assert_cursor_combat_probe(&restored, dependencies);
        assert_eq!(rgb(&restored, 41, 5), [0, 255, 255]);
        assert_eq!(rgb(&restored, 49, 5), rgb(&restored, 0, 0));
        if dependencies {
            exercise_pending_cursor_pipeline(&mut app, target.clone(), cursor_nodes[0]);
        }
        let world = app.sub_app(RenderApp).world();
        assert!(world.resource::<WithheldCursorGpuImages>().held.is_empty());
        for handle in [&cursor_image, &inactive_image] {
            assert!(
                app.world()
                    .resource::<Assets<Image>>()
                    .contains(handle.id())
            );
            assert!(
                world
                    .resource::<RenderAssets<GpuImage>>()
                    .get(handle.id())
                    .is_some()
            );
        }
        *app.world_mut().get_mut::<Visibility>(frames[0]).unwrap() = Visibility::Hidden;
        *app.world_mut().get_mut::<Visibility>(frames[1]).unwrap() = Visibility::Inherited;
        let switched = capture_labelled(
            &mut app,
            target.clone(),
            true,
            Some([100, 50, 60]),
            &format!("cursor before: 2d={use_2d} hdr={use_hdr} second frame selected"),
        );
        assert_complete_panel(&switched, true);
        assert_cursor_combat_probe(&switched, dependencies);
        assert_eq!(rgb(&switched, 41, 5), rgb(&switched, 0, 0));
        assert_eq!(rgb(&switched, 49, 5), [255, 255, 0]);
        if dependencies {
            app.world_mut().get_mut::<Node>(frames[1]).unwrap().overflow = Overflow::clip();
            app.world_mut()
                .get_mut::<Node>(cursor_nodes[1])
                .unwrap()
                .left = Val::Px(100.0);
            let clipped = capture_labelled(
                &mut app,
                target.clone(),
                true,
                Some([100, 50, 60]),
                "cursor fully clipped retains ready panel",
            );
            assert_complete_panel(&clipped, true);
            assert_cursor_combat_probe(&clipped, true);
            assert_eq!(rgb(&clipped, 49, 5), [100, 50, 60]);
            app.world_mut().get_mut::<Node>(frames[1]).unwrap().overflow = Overflow::default();
            app.world_mut()
                .get_mut::<Node>(cursor_nodes[1])
                .unwrap()
                .left = Val::Px(200.0);
            let outside = capture_labelled(
                &mut app,
                target.clone(),
                true,
                Some([100, 50, 60]),
                "cursor outside camera retains ready panel",
            );
            assert_complete_panel(&outside, true);
            assert_cursor_combat_probe(&outside, true);
            assert_eq!(rgb(&outside, 49, 5), [100, 50, 60]);
            app.world_mut()
                .get_mut::<Node>(cursor_nodes[1])
                .unwrap()
                .left = Val::Px(0.0);
            let texture_id = app
                .sub_app(RenderApp)
                .world()
                .resource::<RenderAssets<GpuImage>>()
                .get(inactive_image.id())
                .unwrap()
                .texture
                .id();
            app.sub_app_mut(RenderApp)
                .world_mut()
                .resource_mut::<WithheldCursorGpuImages>()
                .withheld
                .insert(inactive_image.id());
            let lost = capture_labelled(
                &mut app,
                target.clone(),
                true,
                Some([100, 50, 60]),
                "cursor active GPU image lost with CPU source retained",
            );
            assert_complete_panel(&lost, false);
            assert_cursor_combat_probe(&lost, dependencies);
            assert_eq!(rgb(&lost, 49, 5), [100, 50, 60]);
            for handle in [&cursor_image, &inactive_image] {
                assert_eq!(
                    app.world()
                        .resource::<Assets<Image>>()
                        .get(handle)
                        .unwrap()
                        .asset_usage,
                    RenderAssetUsages::default()
                );
            }
            let world = app.sub_app(RenderApp).world();
            assert!(
                world
                    .resource::<RenderAssets<GpuImage>>()
                    .get(inactive_image.id())
                    .is_none()
            );
            assert_eq!(
                world
                    .resource::<WithheldCursorGpuImages>()
                    .held
                    .get(&inactive_image.id())
                    .unwrap()
                    .texture
                    .id(),
                texture_id
            );
            app.sub_app_mut(RenderApp)
                .world_mut()
                .resource_mut::<WithheldCursorGpuImages>()
                .withheld
                .remove(&inactive_image.id());
            let returned = capture_labelled(
                &mut app,
                target.clone(),
                true,
                Some([100, 50, 60]),
                "cursor same active GPU image restored",
            );
            assert_complete_panel(&returned, true);
            assert_cursor_combat_probe(&returned, dependencies);
            assert_eq!(rgb(&returned, 49, 5), [255, 255, 0]);
            assert_eq!(
                app.sub_app(RenderApp)
                    .world()
                    .resource::<RenderAssets<GpuImage>>()
                    .get(inactive_image.id())
                    .unwrap()
                    .texture
                    .id(),
                texture_id
            );
            for subtrees in [vec![frames[0], frames[0]], vec![backdrop_entity]] {
                app.world_mut()
                    .get_mut::<crate::catalogue_panel_gate::CataloguePanelImageDependencies>(root)
                    .unwrap()
                    .subtrees = subtrees;
                let invalid = capture_labelled(
                    &mut app,
                    target.clone(),
                    true,
                    Some([100, 50, 60]),
                    "cursor duplicate or foreign subtree rejected",
                );
                assert_complete_panel(&invalid, false);
                assert_cursor_combat_probe(&invalid, true);
            }
            app.world_mut()
                .get_mut::<crate::catalogue_panel_gate::CataloguePanelImageDependencies>(root)
                .unwrap()
                .subtrees = frames.clone();
            let other_camera = app
                .world_mut()
                .spawn((
                    Camera2d,
                    Camera {
                        is_active: false,
                        ..default()
                    },
                ))
                .id();
            app.world_mut()
                .entity_mut(frames[1])
                .insert(UiTargetCamera(other_camera));
            let inherited_camera = capture_labelled(
                &mut app,
                target.clone(),
                true,
                Some([100, 50, 60]),
                "nested cursor camera override inherits root target",
            );
            for entity in [root, frames[0], frames[1], cursor_nodes[0], cursor_nodes[1]] {
                assert_eq!(
                    app.world()
                        .get::<bevy::ui::ComputedUiTargetCamera>(entity)
                        .unwrap()
                        .get(),
                    Some(camera)
                );
            }
            assert_complete_panel(&inherited_camera, true);
            assert_cursor_combat_probe(&inherited_camera, true);
            app.world_mut()
                .entity_mut(frames[1])
                .remove::<UiTargetCamera>();
            let recovered = capture_labelled(
                &mut app,
                target.clone(),
                true,
                Some([100, 50, 60]),
                "cursor declaration recovered",
            );
            assert_complete_panel(&recovered, true);
            assert_cursor_combat_probe(&recovered, true);
            app.world_mut()
                .remove_resource::<crate::catalogue_panel_gate::CataloguePanelGateAvailable>();
            let unavailable = capture_labelled(
                &mut app,
                target.clone(),
                false,
                Some([100, 50, 60]),
                "catalogue gate availability omitted",
            );
            assert_complete_panel(&unavailable, false);
            assert_cursor_combat_probe(&unavailable, true);
            app.world_mut()
                .insert_resource(crate::catalogue_panel_gate::CataloguePanelGateAvailable);
            let available = capture_labelled(
                &mut app,
                target,
                true,
                Some([100, 50, 60]),
                "catalogue gate availability restored",
            );
            assert_complete_panel(&available, true);
            assert_cursor_combat_probe(&available, true);
        }
    }
}

fn exercise_complete_panel_gate(kind: PanelGateKind) {
    for (adapter, gate) in [(true, true), (true, false), (false, true)] {
        let mut app = headless_with_selected_gate(adapter, gate.then_some(kind));
        let (target, ordinary, source, missing) = {
            let mut images = app.world_mut().resource_mut::<Assets<Image>>();
            let mut target =
                Image::new_target_texture(SIZE.x, SIZE.y, TextureFormat::Rgba8UnormSrgb, None);
            target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
            let image = |bytes, format| {
                Image::new(
                    Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                    TextureDimension::D2,
                    bytes,
                    format,
                    RenderAssetUsages::default(),
                )
            };
            let missing = images.reserve_handle();
            (
                images.add(target),
                images.add(image(vec![100, 50, 60, 255], TextureFormat::Rgba8UnormSrgb)),
                images.add(image(vec![255; 4], TextureFormat::Rgba8Unorm)),
                missing,
            )
        };
        let camera = app
            .world_mut()
            .spawn((
                Camera3d::default(),
                bevy::camera::Hdr,
                Tonemapping::None,
                DebandDither::Disabled,
                RenderTarget::Image(target.clone().into()),
                Transform::from_xyz(0.0, 0.0, 5.0),
            ))
            .id();
        let backdrop = app
            .world_mut()
            .spawn((
                node(0.0, 0.0, 64.0, 32.0),
                UiTargetCamera(camera),
                GlobalZIndex(-1),
                ImageNode {
                    image_mode: NodeImageMode::Stretch,
                    ..ImageNode::new(ordinary)
                },
            ))
            .id();
        let root = app
            .world_mut()
            .spawn((node(0.0, 0.0, 64.0, 32.0), UiTargetCamera(camera)))
            .id();
        let mut owned = vec![];
        for x in [2.0, 8.0, 14.0] {
            let entity = app
                .world_mut()
                .spawn((
                    node(x, 2.0, 4.0, 4.0),
                    BackgroundColor(Color::srgb(0.0, 1.0, 0.0)),
                    ChildOf(root),
                ))
                .id();
            owned.push(entity);
        }
        let prepared = PreparedUiQuad {
            image: missing.clone(),
            rect: Rect::new(0.0, 0.0, 1.0, 1.0),
            rotation: Rot2::IDENTITY,
            uvs: [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE],
            loaded_colors: [[97, 33, 33, 169]; 4],
            material: Some(crate::ui_element_atlas::PreparedUiMaterial {
                alpha_blend_enabled: true,
                source_blend_factor: ffxi_dat::ui_element::BlendFactor::Texture,
                dest_blend_factor: ffxi_dat::ui_element::BlendFactor::Zero,
                blend_operation: ffxi_dat::ui_element::BlendFactor::Frame,
            }),
        };
        let fill = app
            .world_mut()
            .spawn((
                node(8.0, 8.0, 16.0, 8.0),
                ChildOf(root),
                ByteSpaceUiQuad {
                    prepared: prepared.clone(),
                    tint_argb: 0x8000_60b0,
                    blend: ByteSpaceUiBlend::SourceAlphaAdditive,
                },
            ))
            .id();
        let empty = app
            .world_mut()
            .spawn((
                node(8.0, 20.0, 0.0, 6.0),
                ChildOf(root),
                ByteSpaceUiQuad {
                    prepared,
                    tint_argb: 0x8000_60b0,
                    blend: ByteSpaceUiBlend::SourceAlphaAdditive,
                },
            ))
            .id();
        kind.request(&mut app, root, vec![fill, empty]);
        let hidden = capture(&mut app, target.clone(), false, Some([100, 50, 60]));
        assert_complete_panel(&hidden, false);
        app.world_mut()
            .get_mut::<ByteSpaceUiQuad>(fill)
            .unwrap()
            .prepared
            .image = source.clone();
        kind.revision(&mut app, root, 2);
        let selected = adapter && gate;
        let visible = capture(&mut app, target.clone(), selected, Some([100, 50, 60]));
        assert_complete_panel(&visible, selected);
        if !selected {
            continue;
        }
        app.world_mut()
            .get_mut::<ByteSpaceUiQuad>(fill)
            .unwrap()
            .prepared
            .image = missing.clone();
        kind.revision(&mut app, root, 3);
        assert_complete_panel(
            &capture(&mut app, target.clone(), false, Some([100, 50, 60])),
            false,
        );
        app.world_mut()
            .get_mut::<ByteSpaceUiQuad>(fill)
            .unwrap()
            .prepared
            .image = source;
        assert_complete_panel(
            &capture(&mut app, target.clone(), true, Some([100, 50, 60])),
            true,
        );

        let unavailable_shader = app.world().resource::<Assets<Shader>>().reserve_handle();
        let (shader, pipelines) = {
            let mut gpu = app
                .sub_app_mut(RenderApp)
                .world_mut()
                .resource_mut::<ByteSpaceGpu>();
            (
                std::mem::replace(&mut gpu.shader, unavailable_shader),
                std::mem::take(&mut gpu.pipelines),
            )
        };
        assert_complete_panel(
            &capture(&mut app, target.clone(), false, Some([100, 50, 60])),
            false,
        );
        {
            let mut gpu = app
                .sub_app_mut(RenderApp)
                .world_mut()
                .resource_mut::<ByteSpaceGpu>();
            gpu.shader = shader;
            gpu.pipelines = pipelines;
        }
        assert_complete_panel(
            &capture(&mut app, target.clone(), true, Some([100, 50, 60])),
            true,
        );
        let unavailable = app.world().resource::<Assets<Shader>>().reserve_handle();
        let (conversion_shader, conversions) = {
            let mut gpu = app
                .sub_app_mut(RenderApp)
                .world_mut()
                .resource_mut::<ByteSpaceGpu>();
            (
                std::mem::replace(&mut gpu.conversion_shader, unavailable),
                gpu.conversions.take(),
            )
        };
        assert_complete_panel(
            &capture(&mut app, target.clone(), false, Some([100, 50, 60])),
            false,
        );
        {
            let mut gpu = app
                .sub_app_mut(RenderApp)
                .world_mut()
                .resource_mut::<ByteSpaceGpu>();
            gpu.conversion_shader = conversion_shader;
            gpu.conversions = conversions;
        }
        assert_complete_panel(
            &capture(&mut app, target.clone(), true, Some([100, 50, 60])),
            true,
        );
        for space in [CompositingSpace::Srgb, CompositingSpace::Oklab] {
            app.world_mut().entity_mut(camera).insert(space);
            let pixels = capture(&mut app, target.clone(), false, None);
            assert_gate_target_space(&app, camera, None);
            assert_complete_panel(&pixels, true);
        }
        app.world_mut().get_mut::<Node>(fill).unwrap().width = Val::Px(0.0);
        app.world_mut()
            .entity_mut(camera)
            .remove::<CompositingSpace>();
        let all_empty = capture(&mut app, target.clone(), false, Some([100, 50, 60]));
        for x in [3, 9, 15] {
            let index = ((3 * SIZE.x + x) * 4) as usize;
            assert_ne!(&all_empty[index..index + 3], &all_empty[..3]);
        }
        let index = ((9 * SIZE.x + 10) * 4) as usize;
        assert_eq!(&all_empty[index..index + 3], &all_empty[..3]);
        app.world_mut().get_mut::<Node>(fill).unwrap().width = Val::Px(16.0);
        assert_complete_panel(
            &capture(&mut app, target.clone(), true, Some([100, 50, 60])),
            true,
        );

        app.world_mut().get_mut::<Camera>(camera).unwrap().is_active = false;
        let camera2 = app
            .world_mut()
            .spawn((Camera2d, RenderTarget::Image(target.clone().into())))
            .id();
        for entity in [root, backdrop] {
            app.world_mut()
                .entity_mut(entity)
                .insert(UiTargetCamera(camera2));
        }
        assert_complete_panel(
            &capture(&mut app, target.clone(), true, Some([100, 50, 60])),
            true,
        );
        for space in [CompositingSpace::Srgb, CompositingSpace::Oklab] {
            app.world_mut()
                .entity_mut(camera2)
                .insert((bevy::camera::Hdr, space));
            let pixels = capture(&mut app, target.clone(), false, None);
            assert_gate_target_space(&app, camera2, Some(space));
            assert_complete_panel(&pixels, false);
            app.world_mut()
                .entity_mut(camera2)
                .remove::<(bevy::camera::Hdr, CompositingSpace)>();
            let restored = capture(&mut app, target.clone(), true, Some([100, 50, 60]));
            assert_gate_target_space(&app, camera2, None);
            assert_complete_panel(&restored, true);
        }
        let fill_quad = app.world().get::<ByteSpaceUiQuad>(fill).unwrap().clone();
        let empty_quad = app.world().get::<ByteSpaceUiQuad>(empty).unwrap().clone();
        for entity in [fill, empty] {
            app.world_mut()
                .entity_mut(entity)
                .remove::<ByteSpaceUiQuad>();
        }
        kind.required(&mut app, root, vec![]);
        let no_quads = capture(&mut app, target.clone(), false, Some([100, 50, 60]));
        assert_ne!(
            &no_quads[((3 * SIZE.x + 3) * 4) as usize..][..3],
            &no_quads[..3]
        );
        assert_eq!(
            &no_quads[((9 * SIZE.x + 10) * 4) as usize..][..3],
            &no_quads[..3]
        );
        assert!(
            !app.world()
                .get::<CameraMainTextureUsages>(camera2)
                .unwrap()
                .0
                .contains(TextureUsages::COPY_DST)
        );
        for space in [CompositingSpace::Srgb, CompositingSpace::Oklab] {
            app.world_mut()
                .entity_mut(camera2)
                .insert((bevy::camera::Hdr, space));
            let pixels = capture(&mut app, target.clone(), false, None);
            assert_gate_target_space(&app, camera2, Some(space));
            assert_complete_panel(&pixels, false);
            app.world_mut()
                .entity_mut(camera2)
                .remove::<(bevy::camera::Hdr, CompositingSpace)>();
            let restored = capture(&mut app, target.clone(), false, Some([100, 50, 60]));
            assert_gate_target_space(&app, camera2, None);
            for x in [3, 9, 15] {
                let index = ((3 * SIZE.x + x) * 4) as usize;
                assert_ne!(&restored[index..index + 3], &restored[..3]);
            }
            let index = ((9 * SIZE.x + 10) * 4) as usize;
            assert_eq!(&restored[index..index + 3], &restored[..3]);
        }
        app.world_mut().entity_mut(fill).insert(fill_quad);
        app.world_mut().entity_mut(empty).insert(empty_quad);
        kind.required(&mut app, root, vec![fill, empty]);
        assert_complete_panel(
            &capture(&mut app, target.clone(), true, Some([100, 50, 60])),
            true,
        );
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .get_mut(&target)
            .unwrap()
            .resize(Extent3d {
                width: 128,
                height: 64,
                depth_or_array_layers: 1,
            });
        let resized = capture(&mut app, target.clone(), true, Some([100, 50, 60]));
        assert_complete_panel_width(&resized, 128, true);
        kind.remove(&mut app, root);
        assert_complete_panel_width(
            &capture(&mut app, target.clone(), false, Some([100, 50, 60])),
            128,
            false,
        );
        assert_eq!(
            app.world().get::<Visibility>(root),
            Some(&Visibility::Hidden)
        );
        app.world_mut().entity_mut(root).despawn();
        for entity in owned {
            assert!(app.world().get_entity(entity).is_err());
        }
        assert_complete_panel_width(
            &capture(&mut app, target, false, Some([100, 50, 60])),
            128,
            false,
        );
    }
}

fn assert_gate_target_space(app: &App, camera: Entity, expected: Option<CompositingSpace>) {
    let render_entity = app
        .world()
        .get::<bevy::render::sync_world::RenderEntity>(camera)
        .unwrap()
        .id();
    assert_eq!(
        app.sub_app(RenderApp)
            .world()
            .get::<ResolvedCompositingSpace>(render_entity)
            .unwrap()
            .0,
        expected,
    );
}

fn assert_complete_panel(pixels: &[u8], visible: bool) {
    assert_complete_panel_width(pixels, SIZE.x, visible);
}

fn assert_complete_panel_width(pixels: &[u8], width: u32, visible: bool) {
    let rgb = |x, y| &pixels[((y * width + x) * 4) as usize..][..3];
    for x in [3, 9, 15] {
        assert_eq!(
            rgb(x, 3) != rgb(0, 0),
            visible,
            "ordinary owned part at x={x}"
        );
    }
    assert_eq!(rgb(10, 9) != rgb(0, 0), visible, "required fill");
    assert_eq!(rgb(30, 20), rgb(0, 0), "unrelated UI remains intact");
}

struct OrdinaryGlyphOracleDraw {
    entity: Entity,
    origin: Vec2,
    clip: Rect,
    cell: UVec2,
    tint: u32,
}

#[test]
#[ignore = "Requires the root owner's Metal GPU lease and qualified October FFXI_DAT_PATH"]
fn actual_qualified_ordinary_glyphs_match_independent_texel_composition() {
    let source = Arc::new(
        ffxi_dat::DatRoot::open(
            std::env::var_os("FFXI_DAT_PATH").expect("set explicit qualified FFXI_DAT_PATH"),
        )
        .unwrap()
        .with_overlays(Vec::new()),
    );
    let dats = crate::ui_element_atlas::read_ui_dats(&source);
    let bytes = &dats.iter().find(|(file, _)| *file == 39542).unwrap().1;
    assert_eq!(
        ffxi_dat::resource_sha256(bytes),
        "04101ec2bfb642ee6d99a9946796c2c3e424fc1a5c45c69a6b8a73ea992d925d"
    );
    let decoded = ffxi_dat::ui_element::find_texture(bytes, "font    moji").unwrap();
    assert_eq!((decoded.width, decoded.height), (1024, 2048));
    let spec: serde_json::Value = serde_json::from_str(include_str!(
        "../../../docs/catalogue-ordinary-font-observations.json"
    ))
    .unwrap();
    let advances = spec["printable_ascii_advances"]["advance_by_code_point"]
        .as_array()
        .unwrap();
    assert_eq!(advances.len(), 95);
    for (use_2d, use_hdr) in [(true, false), (false, false), (false, true)] {
        for scale in [1u32, 2] {
            ordinary_glyph_composition_case(
                source.clone(),
                &decoded.rgba,
                advances,
                use_2d,
                use_hdr,
                scale,
            );
        }
    }
}

fn ordinary_glyph_composition_case(
    source: Arc<ffxi_dat::DatRoot>,
    decoded: &[u8],
    advances: &[serde_json::Value],
    use_2d: bool,
    use_hdr: bool,
    scale: u32,
) {
    use crate::catalogue_art::{CatalogueArt, CatalogueOrdinaryFace};
    use crate::ui_element_atlas::PreparedUiSampling;
    let mut app = headless_with_selected_gates(true, &[], Some(source));
    app.update();
    let factor = scale as f32;
    let size = UVec2::new(320, 128) * scale;
    let background = [17, 23, 31, 255];
    let overlay_color = [5, 90, 7, 255];
    let (target, backdrop, overlay, transparent) = {
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        let mut target =
            Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
        target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let solid = |rgba: [u8; 4], format| {
            Image::new(
                Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                rgba.to_vec(),
                format,
                RenderAssetUsages::default(),
            )
        };
        (
            images.add(target),
            images.add(solid(background, TextureFormat::Rgba8UnormSrgb)),
            images.add(solid(overlay_color, TextureFormat::Rgba8UnormSrgb)),
            images.add(solid([255, 255, 255, 0], TextureFormat::Rgba8Unorm)),
        )
    };
    let camera = if use_2d {
        app.world_mut().spawn(Camera2d).id()
    } else {
        app.world_mut()
            .spawn((
                Camera3d::default(),
                Tonemapping::None,
                DebandDither::Disabled,
                Transform::from_xyz(0.0, 0.0, 5.0),
            ))
            .id()
    };
    app.world_mut()
        .entity_mut(camera)
        .insert(RenderTarget::Image(target.clone().into()));
    if use_hdr {
        app.world_mut().entity_mut(camera).insert(bevy::camera::Hdr);
    }
    app.world_mut().spawn((
        node(0.0, 0.0, size.x as f32, size.y as f32),
        UiTargetCamera(camera),
        GlobalZIndex(-1),
        ImageNode {
            image_mode: NodeImageMode::Stretch,
            ..ImageNode::new(backdrop)
        },
    ));
    let face = Some(CatalogueOrdinaryFace::OctoberEnglish);
    let mut draws = Vec::new();
    let mut image_id = None;
    for (text, origin, clip_x, tint) in [
        (
            "Abilities",
            Vec2::new(20.0, 24.0),
            (20.0, 124.0),
            0x8080_8080,
        ),
        (
            "Improves defense against magic spells.",
            Vec2::new(136.0, 24.0),
            (136.0, 312.0),
            0x8080_8080,
        ),
        ("Cure", Vec2::new(20.0, 56.0), (0.0, 320.0), 0x8080_3040),
        ("Cure II", Vec2::new(20.0, 72.0), (0.0, 320.0), 0x8040_4040),
        (
            "Magic Def. Bonus",
            Vec2::new(20.0, 88.0),
            (0.0, 320.0),
            0x8080_3040,
        ),
    ] {
        let clip = Rect::new(clip_x.0, origin.y, clip_x.1, origin.y + 16.0);
        let parent = app
            .world_mut()
            .spawn((
                Node {
                    overflow: Overflow::clip(),
                    ..node(
                        clip.min.x * factor,
                        clip.min.y * factor,
                        clip.width() * factor,
                        16.0 * factor,
                    )
                },
                UiTargetCamera(camera),
            ))
            .id();
        let mut pen = origin.x;
        for character in text.chars() {
            let index = character as usize - 32;
            let advance = advances[index].as_u64().unwrap() as f32;
            let cell = UVec2::new((index % 64) as u32 * 16, (index / 64) as u32 * 16);
            let part = {
                let glyph = app
                    .world()
                    .resource::<CatalogueArt>()
                    .ordinary_glyph(face, character)
                    .unwrap();
                assert_eq!(glyph.advance, advance);
                assert_eq!(
                    glyph.element.sampling(),
                    PreparedUiSampling::ClampNearestMagLinearMin
                );
                assert_eq!(glyph.element.parts().len(), 1);
                glyph.element.parts()[0].clone()
            };
            assert!(part.prepared.material.is_none());
            assert_eq!(part.prepared.loaded_colors, [[128; 4]; 4]);
            assert_eq!(part.prepared.rect, Rect::new(0.0, 0.0, 16.0, 16.0));
            assert_eq!(part.blend, ByteSpaceUiBlend::Additive);
            assert_eq!(
                part.alpha_test,
                Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
            );
            assert_eq!(
                part.prepared.uvs[0] * Vec2::new(1024.0, 2048.0),
                cell.as_vec2()
            );
            assert_eq!(
                part.prepared.uvs[3] * Vec2::new(1024.0, 2048.0),
                cell.as_vec2() + Vec2::splat(16.0)
            );
            if let Some(previous) = image_id {
                assert_eq!(part.prepared.image.id(), previous);
            }
            image_id = Some(part.prepared.image.id());
            let entity = app
                .world_mut()
                .spawn((
                    node(
                        (pen - clip.min.x) * factor,
                        0.0,
                        16.0 * factor,
                        16.0 * factor,
                    ),
                    ChildOf(parent),
                    ByteSpaceUiQuad {
                        prepared: part.prepared,
                        tint_argb: tint,
                        blend: part.blend,
                    },
                    part.alpha_test.unwrap(),
                ))
                .id();
            draws.push(OrdinaryGlyphOracleDraw {
                entity,
                origin: Vec2::new(pen, origin.y),
                clip,
                cell,
                tint,
            });
            pen += advance;
        }
    }
    let image = app
        .world()
        .resource::<Assets<Image>>()
        .get(image_id.unwrap())
        .unwrap();
    assert_eq!(image.size(), UVec2::new(1024, 2048));
    assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
    assert_eq!(image.data.as_deref().unwrap(), decoded);
    let bevy::image::ImageSampler::Descriptor(sampler) = &image.sampler else {
        panic!("explicit sampler required")
    };
    assert_eq!(sampler.mag_filter, bevy::image::ImageFilterMode::Nearest);
    assert_eq!(sampler.min_filter, bevy::image::ImageFilterMode::Linear);
    assert_eq!(
        sampler.address_mode_u,
        bevy::image::ImageAddressMode::ClampToEdge
    );
    assert_eq!(
        sampler.address_mode_v,
        bevy::image::ImageAddressMode::ClampToEdge
    );
    // This synthetic probe checks semantic discard without assuming transparent font RGB values.
    app.world_mut().spawn((
        node(4.0 * factor, 4.0 * factor, 4.0 * factor, 4.0 * factor),
        UiTargetCamera(camera),
        ByteSpaceUiQuad {
            prepared: PreparedUiQuad {
                image: transparent,
                rect: Rect::new(0.0, 0.0, 1.0, 1.0),
                rotation: Rot2::IDENTITY,
                uvs: [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE],
                loaded_colors: [[128; 4]; 4],
                material: None,
            },
            tint_argb: 0x8080_8080,
            blend: ByteSpaceUiBlend::Additive,
        },
        ByteSpaceUiAlphaTest::GreaterZeroRoundedByte,
    ));
    let overlay_rect = Rect::new(34.0, 60.0, 42.0, 68.0);
    app.world_mut().spawn((
        node(
            overlay_rect.min.x * factor,
            overlay_rect.min.y * factor,
            overlay_rect.width() * factor,
            overlay_rect.height() * factor,
        ),
        UiTargetCamera(camera),
        GlobalZIndex(10),
        ImageNode {
            image_mode: NodeImageMode::Stretch,
            ..ImageNode::new(overlay)
        },
    ));
    let actual = capture_labelled(
        &mut app,
        target,
        true,
        Some([17, 23, 31]),
        &format!("qualified ordinary glyphs 2d={use_2d} hdr={use_hdr} scale={scale}"),
    );
    let mut expected = background.repeat((size.x * size.y) as usize);
    let mut touched = vec![false; (size.x * size.y) as usize];
    let mut real_zero_alpha_rgb = 0;
    for draw in &draws {
        let diffuse = [16, 8, 0, 24].map(|shift| f64::from((draw.tint >> shift) & 255));
        let rect =
            Rect::from_corners(draw.origin, draw.origin + Vec2::splat(16.0)).intersect(draw.clip);
        for y in 0..size.y {
            for x in 0..size.x {
                let position = Vec2::new((x as f32 + 0.5) / factor, (y as f32 + 0.5) / factor);
                if position.cmplt(rect.min).any() || position.cmpge(rect.max).any() {
                    continue;
                }
                let texel = draw.cell + (position - draw.origin).floor().as_uvec2();
                let offset = ((texel.y * 1024 + texel.x) * 4) as usize;
                let source: [f64; 4] = std::array::from_fn(|channel| {
                    (f64::from(decoded[offset + channel]) * diffuse[channel] * 2.0 / 255.0)
                        .min(255.0)
                });
                if source[3].round() <= 0.0 {
                    real_zero_alpha_rgb +=
                        usize::from(source[..3].iter().any(|channel| *channel > 0.0));
                    continue;
                }
                let pixel = (y * size.x + x) as usize;
                let offset = pixel * 4;
                for channel in 0..4 {
                    expected[offset + channel] = (f64::from(expected[offset + channel])
                        + source[channel])
                        .min(255.0)
                        .round() as u8;
                }
                touched[pixel] |= source[..3].iter().any(|channel| *channel > 0.0);
            }
        }
    }
    for y in 0..size.y {
        for x in 0..size.x {
            let position = Vec2::new((x as f32 + 0.5) / factor, (y as f32 + 0.5) / factor);
            let pixel = (y * size.x + x) as usize;
            let offset = pixel * 4;
            if position.cmpge(overlay_rect.min).all() && position.cmplt(overlay_rect.max).all() {
                assert_eq!(
                    &actual[offset..offset + 4],
                    &overlay_color,
                    "ordinary foreground remains above glyphs"
                );
            } else if !touched[pixel] {
                assert_eq!(
                    &actual[offset..offset + 4],
                    &expected[offset..offset + 4],
                    "untouched x={x} y={y}"
                );
            } else {
                for channel in 0..4 {
                    assert!(
                        actual[offset + channel].abs_diff(expected[offset + channel]) <= 2,
                        "font composition 2d={use_2d} hdr={use_hdr} scale={scale} x={x} y={y} c={channel}: actual={} expected={}",
                        actual[offset + channel],
                        expected[offset + channel]
                    );
                }
            }
        }
    }
    let world = app.sub_app(RenderApp).world();
    let extracted = world.resource::<ExtractedQuads>();
    let mut checked = 0;
    for draw in &draws {
        let expected =
            Rect::from_corners(draw.origin, draw.origin + Vec2::splat(16.0)).intersect(draw.clip);
        if expected.size().cmple(Vec2::ZERO).any() {
            continue;
        }
        let quad = extracted
            .0
            .values()
            .find(|quad| quad.main.id() == draw.entity)
            .unwrap();
        assert_eq!(
            quad.alpha_test,
            Some(ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
        );
        let low = quad
            .vertices
            .iter()
            .fold(Vec2::splat(f32::INFINITY), |p, v| p.min(v.position))
            / factor;
        let high = quad
            .vertices
            .iter()
            .fold(Vec2::splat(f32::NEG_INFINITY), |p, v| p.max(v.position))
            / factor;
        assert!((low - expected.min).abs().cmple(Vec2::ONE).all());
        assert!((high - expected.max).abs().cmple(Vec2::ONE).all());
        checked += 1;
    }
    assert!(checked > 0);
    assert!(touched.iter().any(|value| *value));
    eprintln!(
        "ordinary glyph oracle: scale={scale} draws={checked} real zero-alpha/nonzeroRGB samples={real_zero_alpha_rgb}"
    );
}

#[test]
#[ignore = "Requires the root owner's Metal GPU lease and explicit FFXI_DAT_PATH"]
fn actual_original_numerals_preserve_atlas_shape_spaces_and_units_first_overlap() {
    for use_hdr in [false, true] {
        original_numeral_shape(use_hdr);
    }
}

fn original_numeral_shape(use_hdr: bool) {
    use crate::original_numeric_art::{OriginalNumericArt, OriginalNumericArtPlugin};
    let mut app = headless_app(true);
    // The shared fixture is finalized; this provider has no finish-stage work.
    OriginalNumericArtPlugin.build(&mut app);
    app.insert_resource(crate::ui_element_atlas::UiElementDatRoot(Some(Arc::new(
        ffxi_dat::DatRoot::open(
            std::env::var_os("FFXI_DAT_PATH").expect("original numeric resources are required"),
        )
        .unwrap()
        .with_overlays(Vec::new()),
    ))));
    app.init_resource::<crate::ui_element_atlas::UiElementAtlas>();
    app.update();
    assert!(app.world().resource::<OriginalNumericArt>().is_ready());
    let size = UVec2::new(192, 64);
    let mut background = Vec::new();
    for y in 0..size.y {
        for x in 0..size.x {
            background.extend_from_slice(&[
                (x * 13 % 251) as u8,
                (y * 17 % 251) as u8,
                ((x + y) * 7 % 251) as u8,
                255,
            ]);
        }
    }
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
            background,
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
    let expected_format = if use_hdr {
        TextureFormat::Rgba16Float
    } else {
        TextureFormat::Rgba8UnormSrgb
    };
    let root = app
        .world_mut()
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
        })
        .id();
    let before = capture(&mut app, target.clone(), false, None);
    assert_eq!(
        main_target(&app, camera).main_texture_format(),
        expected_format
    );
    let mut draws = Vec::new();
    for (value, top) in [(30, 5.0), (12, 20.0), (134, 35.0), (0, 50.0)] {
        draws.extend(
            app.world()
                .resource::<OriginalNumericArt>()
                .emit(value, Vec2::new(139.0, top))
                .unwrap(),
        );
    }
    // A separate field covers every original decimal glyph without changing the resource's minimum field width.
    draws.extend(
        app.world()
            .resource::<OriginalNumericArt>()
            .emit(1_234_567_890, Vec2::new(100.0, 50.0))
            .unwrap(),
    );
    let mut expected = before.clone();
    let mut covered = vec![false; (size.x * size.y) as usize];
    {
        let images = app.world().resource::<Assets<Image>>();
        for draw in &draws {
            let prepared = &draw.quad.prepared;
            assert_eq!(prepared.loaded_colors, [[128, 128, 128, 192]; 4]);
            let image = images.get(&prepared.image).unwrap();
            assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
            assert_eq!(
                (
                    image.texture_descriptor.size.width,
                    image.texture_descriptor.size.height
                ),
                (256, 256)
            );
            let bytes = image.data.as_ref().unwrap();
            let tinted = tint_loaded_rgba(prepared.loaded_colors[0], draw.quad.tint_argb);
            assert_eq!(tinted, [128, 128, 128, 255]);
            for y in 0..size.y {
                for x in 0..size.x {
                    let center = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    if center.cmplt(draw.rect.min).any() || center.cmpge(draw.rect.max).any() {
                        continue;
                    }
                    let fraction = (center - draw.rect.min) / draw.rect.size();
                    let uv = prepared.uvs[0].lerp(prepared.uvs[1], fraction.x).lerp(
                        prepared.uvs[2].lerp(prepared.uvs[3], fraction.x),
                        fraction.y,
                    );
                    let sample =
                        numeral_bilinear(bytes, uv * Vec2::splat(256.0) - Vec2::splat(0.5));
                    let source: [f64; 4] = std::array::from_fn(|channel| {
                        (sample[channel] / 255.0 * f64::from(tinted[channel]) / 255.0 * 2.0)
                            .min(1.0)
                    });
                    let pixel = (y * size.x + x) as usize;
                    covered[pixel] = true;
                    let index = pixel * 4;
                    for channel in 0..3 {
                        let destination = f64::from(expected[index + channel]) / 255.0;
                        let output = match draw.quad.blend {
                            ByteSpaceUiBlend::SourceAlphaOver => {
                                source[channel] * source[3] + destination * (1.0 - source[3])
                            }
                            ByteSpaceUiBlend::SourceAlphaAdditive => {
                                source[channel] * source[3] + destination
                            }
                            ByteSpaceUiBlend::Opaque
                            | ByteSpaceUiBlend::Additive
                            | ByteSpaceUiBlend::SourceAlphaReverseSubtract
                            | ByteSpaceUiBlend::SourceAlphaReplace => {
                                panic!("numeric art must use its authored blend")
                            }
                        };
                        expected[index + channel] = (output.clamp(0.0, 1.0) * 255.0).round() as u8;
                    }
                }
            }
        }
    }
    app.world_mut().entity_mut(root).with_children(|parent| {
        for draw in &draws {
            parent.spawn((
                node(
                    draw.rect.min.x,
                    draw.rect.min.y,
                    draw.rect.width(),
                    draw.rect.height(),
                ),
                draw.quad.clone(),
            ));
        }
    });
    let actual = capture(&mut app, target, true, None);
    if let Some(directory) = std::env::var_os("KULUU_NUMERIC_ORACLE_ARTIFACTS") {
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).unwrap();
        let stem = if use_hdr {
            "numeric-hdr"
        } else {
            "numeric-ldr"
        };
        std::fs::write(directory.join(format!("{stem}.rgba")), &actual).unwrap();
        let metadata = serde_json::json!({
            "width": size.x,
            "height": size.y,
            "row_bytes": size.x * 4,
            "format": "RGBA8",
            "origin": "top-left",
            "main_texture_format": format!("{expected_format:?}"),
            "file": format!("{stem}.rgba"),
            "byte_length": actual.len(),
        });
        std::fs::write(
            directory.join(format!("{stem}.json")),
            serde_json::to_vec_pretty(&metadata).unwrap(),
        )
        .unwrap();
    }
    assert_eq!(
        main_target(&app, camera).main_texture_format(),
        expected_format
    );
    let mut changed = 0;
    let mut unchanged_inside = 0;
    for (pixel, &inside) in covered.iter().enumerate() {
        let index = pixel * 4;
        if !inside {
            assert_eq!(
                &actual[index..index + 4],
                &before[index..index + 4],
                "outside numeric art"
            );
        } else {
            // This tolerance checks native raster arithmetic against decoded assets, not reference framebuffer acceptance.
            for channel in 0..3 {
                assert!(
                    actual[index + channel].abs_diff(expected[index + channel]) <= 2,
                    "glyph shape x={} y={} channel={channel}: actual={} expected={}",
                    pixel % size.x as usize,
                    pixel / size.x as usize,
                    actual[index + channel],
                    expected[index + channel]
                );
            }
            if actual[index..index + 3] == before[index..index + 3] {
                unchanged_inside += 1;
            } else {
                changed += 1;
            }
        }
    }
    assert!(changed > 40, "font strokes must reach the target");
    assert!(
        unchanged_inside > 40,
        "transparent glyph regions must preserve the backdrop"
    );
}

fn numeral_bilinear(bytes: &[u8], position: Vec2) -> [f64; 4] {
    let x = position.x.floor() as i32;
    let y = position.y.floor() as i32;
    let fraction = position - position.floor();
    std::array::from_fn(|channel| {
        let fetch = |x: i32, y: i32| -> f64 {
            f64::from(bytes[((y.clamp(0, 255) * 256 + x.clamp(0, 255)) * 4) as usize + channel])
        };
        let top =
            fetch(x, y) * f64::from(1.0 - fraction.x) + fetch(x + 1, y) * f64::from(fraction.x);
        let bottom = fetch(x, y + 1) * f64::from(1.0 - fraction.x)
            + fetch(x + 1, y + 1) * f64::from(fraction.x);
        top * f64::from(1.0 - fraction.y) + bottom * f64::from(fraction.y)
    })
}
