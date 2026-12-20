use super::super::preparation_gauge::{PreparationEvent, PreparationGaugeInput};
use super::*;
use kuluu_render_ui::catalogue_art::{CatalogueArtPlugins, CatalogueArtTheme, CatalogueTheme};
use kuluu_render_ui::original_numeric_art::OriginalNumericArtPlugin;
use kuluu_render_ui::ui_element_atlas::tint_loaded_rgba;
use std::num::NonZeroU32;

fn roots(app: &mut App) {
    let path = std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH explicitly");
    let root = Arc::new(DatRoot::open(path).unwrap());
    app.insert_resource(UiElementDatRoot(Some(root.clone())))
        .insert_resource(ItemDatRoot(Some(root)))
        .insert_resource(CatalogueArtTheme(Some(
            CatalogueTheme::from_file_id(14).unwrap(),
        )))
        .init_resource::<UiElementAtlas>();
}

#[derive(Resource, Default)]
struct ReplayOrdinal(u64);

fn projection(app: &mut App, scope: u64, action: u64, budget: u32, consumed: i32) {
    assert!(consumed > 0 && consumed % 2 == 0);
    app.init_resource::<ReplayOrdinal>();
    let previous = app.world().resource::<ReplayOrdinal>().0;
    let last = previous + consumed as u64 / 2;
    app.world_mut().resource_mut::<ReplayOrdinal>().0 = last;
    app.world_mut().resource_mut::<PreparationScope>().0 = Some(scope);
    let mut inputs = app
        .world_mut()
        .resource_mut::<Messages<PreparationGaugeInput>>();
    inputs.write(PreparationGaugeInput {
        scope,
        event: PreparationEvent::Begin {
            action,
            budget: NonZeroU32::new(budget).unwrap(),
        },
    });
    for ordinal in previous + 1..=last {
        inputs.write(PreparationGaugeInput {
            scope,
            event: PreparationEvent::Step { ordinal, factor: 2 },
        });
    }
}

/// The group with the DAT comparison presenter as its one presentation.
fn dat_presentation() -> bevy::app::PluginGroupBuilder {
    CastingTimePlugins
        .build()
        .disable::<crate::hud::casting_time_pane::CastingTimePanePlugin>()
        .enable::<CastingTimePresentationPlugin>()
}

fn canonical_app() -> App {
    let mut app = App::new();
    app.init_resource::<Assets<Image>>();
    roots(&mut app);
    app.insert_resource(ByteSpaceUiAvailable {
        core_2d: true,
        core_3d: false,
    })
    .add_plugins((
        CatalogueArtPlugins,
        OriginalNumericArtPlugin,
        dat_presentation(),
    ));
    app
}

fn surface_count(app: &mut App) -> usize {
    app.world_mut()
        .query_filtered::<Entity, With<Surface>>()
        .iter(app.world())
        .count()
}

#[test]
fn missing_providers_remain_inactive_and_optional_omission_preserves_state() {
    let mut app = App::new();
    app.add_plugins(CastingTimePlugins);
    projection(&mut app, 1, 1, 160, 32);
    app.update();
    assert_eq!(surface_count(&mut app), 0);
    assert_eq!(
        app.world()
            .resource::<PreparationGauge>()
            .sample()
            .percent(),
        20
    );
    let mut omitted = App::new();
    omitted.add_plugins(
        CastingTimePlugins
            .build()
            .disable::<CastingTimePresentationPlugin>(),
    );
    projection(&mut omitted, 1, 1, 160, 32);
    omitted.update();
    assert_eq!(
        omitted
            .world()
            .resource::<PreparationGauge>()
            .sample()
            .percent(),
        20
    );
    assert_eq!(surface_count(&mut omitted), 0);
    let mut no_state = App::new();
    no_state.add_plugins(
        CastingTimePlugins
            .build()
            .disable::<PreparationGaugePlugin>(),
    );
    no_state.update();
    assert_eq!(surface_count(&mut no_state), 0);
}

#[test]
#[ignore = "requires explicit qualified October FFXI_DAT_PATH"]
fn canonical_plan_matches_all_twenty_eight_original_draws_and_cleanup() {
    let mut app = canonical_app();
    let unrelated = app
        .world_mut()
        .spawn((Node::default(), Name::new("Unrelated HUD")))
        .id();
    projection(&mut app, 1, 1, 320, 86);
    app.update();
    assert_eq!(surface_count(&mut app), 1);
    let doc: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../docs/casting-time-art-observations.json"
    ))
    .unwrap();
    let world = app.world();
    let draws = paint_plan(
        world.resource::<PreparationGauge>().sample(),
        world.resource::<Art>(),
        world.resource::<CatalogueArt>(),
        world.resource::<OriginalNumericArt>(),
    )
    .unwrap();
    let expected = doc["settled_emitted_plan"].as_array().unwrap();
    assert_eq!(draws.len(), expected.len());
    for (draw, expected) in draws.iter().zip(expected) {
        let rect = Rect::from_corners(
            draw.rect.min + Vec2::new(16.0, 47.0),
            draw.rect.max + Vec2::new(16.0, 47.0),
        );
        let vertices = [
            rect.min,
            Vec2::new(rect.max.x, rect.min.y),
            Vec2::new(rect.min.x, rect.max.y),
            rect.max,
        ];
        for (point, recorded) in vertices
            .into_iter()
            .zip(expected["logical_positions"].as_array().unwrap())
        {
            assert!((point.x - recorded[0].as_f64().unwrap() as f32).abs() < 0.006);
            assert!((point.y - recorded[1].as_f64().unwrap() as f32).abs() < 0.006);
        }
        for (actual, recorded) in draw
            .quad
            .prepared
            .uvs
            .iter()
            .zip(expected["uvs"].as_array().unwrap())
        {
            assert!((actual.x - recorded[0].as_f64().unwrap() as f32).abs() < 0.000011);
            assert!((actual.y - recorded[1].as_f64().unwrap() as f32).abs() < 0.000011);
        }
        for (corner, recorded) in draw
            .quad
            .prepared
            .loaded_colors
            .iter()
            .zip(expected["argb_corners"].as_array().unwrap())
        {
            let argb = u32::from_str_radix(recorded.as_str().unwrap(), 16).unwrap();
            let [a, r, g, b] = argb.to_be_bytes();
            assert_eq!(tint_loaded_rgba(*corner, draw.quad.tint_argb), [r, g, b, a]);
        }
        let blend = &expected["blend"];
        let expected_blend = if !blend["enabled"].as_bool().unwrap() {
            ByteSpaceUiBlend::Opaque
        } else {
            match (
                blend["destination"].as_u64().unwrap(),
                blend["operation"].as_u64().unwrap(),
            ) {
                (6, 1) => ByteSpaceUiBlend::SourceAlphaOver,
                (2, 1) => ByteSpaceUiBlend::SourceAlphaAdditive,
                (2, 3) => ByteSpaceUiBlend::SourceAlphaReverseSubtract,
                other => panic!("unexpected qualified blend {other:?}"),
            }
        };
        assert_eq!(draw.quad.blend, expected_blend);
    }
    for (action, consumed, percent) in [(2, 112, 34), (3, 144, 44), (4, 208, 64), (5, 224, 69)] {
        projection(&mut app, 1, action, 320, consumed);
        app.update();
        assert_eq!(
            app.world()
                .resource::<PreparationGauge>()
                .sample()
                .percent(),
            percent
        );
        assert_eq!(surface_count(&mut app), 1);
    }
    app.world_mut().resource_mut::<PreparationScope>().0 = None;
    app.update();
    assert_eq!(surface_count(&mut app), 0);
    assert_eq!(
        app.world_mut()
            .query::<&ByteSpaceUiQuad>()
            .iter(app.world())
            .count(),
        0
    );
    assert!(app.world().get_entity(unrelated).is_ok());
    projection(&mut app, 2, 1, 320, 86);
    app.update();
    assert_eq!(surface_count(&mut app), 1);
    app.world_mut().remove_resource::<UiElementDatRoot>();
    app.update();
    assert_eq!(surface_count(&mut app), 0);
    assert_eq!(
        app.world_mut()
            .query::<&ByteSpaceUiQuad>()
            .iter(app.world())
            .count(),
        0
    );
    assert!(app.world().get_entity(unrelated).is_ok());
}

#[test]
#[ignore = "requires explicit October FFXI_DAT_PATH, GPU and KULUU_CAPTURE_DIR"]
fn production_casting_time_capture() {
    let output = std::env::var("KULUU_CAPTURE_DIR").expect("set KULUU_CAPTURE_DIR");
    std::fs::create_dir_all(&output).unwrap();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: bevy::window::ExitCondition::DontExit,
                ..default()
            })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>(),
    );
    roots(&mut app);
    app.insert_resource(ClearColor(Color::srgb(0.28, 0.23, 0.18)))
        .add_plugins((
            kuluu_render_ui::byte_space_ui::ByteSpaceUiPlugin,
            CatalogueArtPlugins,
            OriginalNumericArtPlugin,
            dat_presentation(),
        ));
    app.finish();
    app.cleanup();
    let mut image = Image::new_target_texture(
        1280,
        720,
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        None,
    );
    image.texture_descriptor.usage |= bevy::render::render_resource::TextureUsages::COPY_SRC;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.world_mut().spawn((
        Camera2d,
        IsDefaultUiCamera,
        bevy::camera::RenderTarget::Image(target.clone().into()),
    ));
    if let Ok(path) = std::env::var("KULUU_CAPTURE_BACKGROUND") {
        let bytes = std::fs::read(path).unwrap();
        let image = Image::from_buffer(
            &bytes,
            bevy::image::ImageType::Extension("png"),
            bevy::image::CompressedImageFormats::NONE,
            true,
            bevy::image::ImageSampler::nearest(),
            bevy::asset::RenderAssetUsages::default(),
        )
        .unwrap();
        let background = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.world_mut().spawn((
            node(Rect::new(0.0, 0.0, 1280.0, 720.0)),
            ImageNode::new(background),
            GlobalZIndex(-1),
            Pickable::IGNORE,
        ));
        super::super::quantity_capture::capture(&mut app, &target, &format!("{output}/before.png"));
    }
    for (action, consumed, name) in [
        (1, 86, "26"),
        (2, 90, "28"),
        (3, 112, "34"),
        (4, 144, "44"),
        (5, 208, "64"),
        (6, 224, "69"),
    ] {
        projection(&mut app, 1, action, 320, consumed);
        super::super::quantity_capture::capture(
            &mut app,
            &target,
            &format!("{output}/casting-{name}.png"),
        );
        assert_eq!(surface_count(&mut app), 1);
    }
}
