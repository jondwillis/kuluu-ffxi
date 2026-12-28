use super::*;
use kuluu_render_ui::catalogue_art::CatalogueKind;

#[test]
fn ordinary_profile_is_optional_and_supported_missing_glyphs_never_fall_back() {
    let mut app = App::new();
    let (root, _) = synthetic_art(&mut app);
    let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
    assert!(matches!(
        params
            .get(app.world())
            .unwrap()
            .ordinary_line("Cure", 146.0),
        Some(OrdinaryLineArt::Compatibility)
    ));
    app.add_plugins(CatalogueOrdinaryTypographyPlugin);
    let art = params.get(app.world()).unwrap();
    let Some(OrdinaryLineArt::Glyphs(glyphs)) = art.ordinary_line("Cure II", 146.0) else {
        panic!("glyphs unavailable")
    };
    assert_eq!(
        glyphs
            .iter()
            .map(|glyph| glyph.origin.x)
            .collect::<Vec<_>>(),
        [0.0, 10.0, 19.0, 25.0, 34.0, 41.0, 47.0]
    );
    assert!(matches!(
        art.ordinary_line("é", 146.0),
        Some(OrdinaryLineArt::Compatibility)
    ));
    assert!(matches!(
        art.ordinary_line(&"W".repeat(30), 146.0),
        Some(OrdinaryLineArt::Compatibility)
    ));
    let image = glyphs[0].element.parts()[0].prepared.image.clone();
    let saved = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .remove(image.id())
        .unwrap();
    assert!(params
        .get(app.world())
        .unwrap()
        .ordinary_line("Cure", 146.0)
        .is_none());
    assert!(params
        .get(app.world())
        .unwrap()
        .ordinary_line(&"W".repeat(30), 146.0)
        .is_none());
    app.world_mut()
        .resource_mut::<Assets<Image>>()
        .insert(image.id(), saved)
        .unwrap();
    assert!(matches!(
        params
            .get(app.world())
            .unwrap()
            .ordinary_line("Cure", 146.0),
        Some(OrdinaryLineArt::Glyphs(_))
    ));
    app.world_mut().remove_resource::<UiElementDatRoot>();
    assert!(params
        .get(app.world())
        .unwrap()
        .ordinary_line("Cure", 146.0)
        .is_none());
    app.insert_resource(UiElementDatRoot(Some(root)));
    assert!(matches!(
        params
            .get(app.world())
            .unwrap()
            .ordinary_line("Cure", 146.0),
        Some(OrdinaryLineArt::Glyphs(_))
    ));
    app.world_mut()
        .remove_resource::<CatalogueOrdinaryFaceSelection>();
    assert!(matches!(
        params
            .get(app.world())
            .unwrap()
            .ordinary_line("Cure", 146.0),
        Some(OrdinaryLineArt::Compatibility)
    ));
}

#[test]
fn ordinary_line_readiness_matches_prepared_lines_and_refreshes_each_run() {
    let mut app = App::new();
    let (root, _) = synthetic_art(&mut app);
    app.add_plugins(CatalogueOrdinaryTypographyPlugin);
    let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
    let texts = [
        "Cure",
        "Cure II",
        "é",
        "",
        "W W W W W W W W W W W W W W W W W W",
    ];
    let agree = |app: &App, params: &mut bevy::ecs::system::SystemState<CatalogueArtAccess>| {
        let art = params.get(app.world()).unwrap();
        for text in texts {
            assert_eq!(
                art.ordinary_line_ready(text),
                art.ordinary_line(text, 146.0).is_some(),
                "{text:?}"
            );
        }
        art.ordinary_line_ready("Cure")
    };
    assert!(agree(&app, &mut params));
    let Some(OrdinaryLineArt::Glyphs(glyphs)) =
        params.get(app.world()).unwrap().ordinary_line("C", 146.0)
    else {
        panic!("glyphs unavailable")
    };
    let image = glyphs[0].element.parts()[0].prepared.image.clone();
    let saved = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .remove(image.id())
        .unwrap();
    // The memo from the previous run must not hide the lost glyph image.
    assert!(!agree(&app, &mut params));
    app.world_mut()
        .resource_mut::<Assets<Image>>()
        .insert(image.id(), saved)
        .unwrap();
    assert!(agree(&app, &mut params));
    app.world_mut().remove_resource::<UiElementDatRoot>();
    assert!(!agree(&app, &mut params));
    app.insert_resource(UiElementDatRoot(Some(root)));
    assert!(agree(&app, &mut params));
}

#[test]
fn ordinary_rows_replace_only_their_text_and_share_the_existing_surface_gate() {
    use super::super::super::menu_navigation::{
        MenuNavigationPlugin, MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction,
        MenuRowId, MenuVerticalPolicy,
    };
    let mut app = App::new();
    app.add_plugins(MenuNavigationPlugin)
        .init_resource::<CatalogueModels>()
        .init_resource::<CursorArt>()
        .insert_resource(CatalogueCursorReady(true))
        .insert_resource(super::super::super::menu_navigation::ProviderMenuInputAvailable)
        .insert_resource(CatalogueChatAnchor {
            revision: 1,
            geometry: Some(
                super::super::super::catalogue_layout::CatalogueChatGeometry {
                    viewport: Vec2::new(1280.0, 720.0),
                    exposed_top: None,
                    collapsed_bottom: 704.0,
                },
            ),
        })
        .insert_resource(InputMode::Menu(
            kuluu_render_ui::input_mode::MenuStack::direct(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page(),
            }),
        ))
        .init_resource::<CatalogueWindow>()
        .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
    synthetic_art(&mut app);
    synthetic_cursor(&mut app);
    app.add_plugins(CatalogueOrdinaryTypographyPlugin);
    let rows: Vec<_> = ["Cure", "Cure II"]
        .into_iter()
        .enumerate()
        .map(|(index, label)| MenuProviderRow {
            note: None,
            id: MenuRowId(index as u64 + 1),
            label: label.into(),
            help: "Restores HP.".into(),
            enabled: true,
            action: MenuRowAction::ReadOnly,
        })
        .collect();
    let mut model = CataloguePage::new(CataloguePhase::Browse);
    model.icons = Some(
        rows.iter()
            .map(|row| {
                (
                    row.id,
                    CatalogueIconSelectors {
                        primary: row.id.0 as u16,
                        alternate: row.id.0 as u16,
                    },
                )
            })
            .collect(),
    );
    model.dim = vec![false, true];
    app.world_mut()
        .resource_mut::<CatalogueModels>()
        .magic
        .insert(MagicCategory::White.page(), model);
    {
        let mut providers = app.world_mut().resource_mut::<MenuProviders>();
        let owner = MenuProviderId("ordinary-row-fixture");
        providers.register(MenuRoute::Magic, owner).unwrap();
        providers
            .publish(
                MenuRoute::Magic,
                owner,
                MagicCategory::White.page(),
                MenuVerticalPolicy::Wrap,
                "Magic List".into(),
                rows,
            )
            .unwrap();
    }
    app.update();
    let world = app.world_mut();
    let request = world
        .query::<&CataloguePanelRequest>()
        .single(world)
        .unwrap();
    assert_eq!(request.required_quads.len(), 9 + 2 + 4 + 7);
    let glyphs = request
        .required_quads
        .iter()
        .filter(|entity| {
            world
                .get::<kuluu_render_ui::byte_space_ui::ByteSpaceUiAlphaTest>(**entity)
                .is_some()
        })
        .copied()
        .collect::<Vec<_>>();
    assert_eq!(glyphs.len(), 11);
    for (index, entity) in glyphs.iter().enumerate() {
        let quad = world.get::<ByteSpaceUiQuad>(*entity).unwrap();
        assert_eq!(
            quad.tint_argb,
            if index < 4 { 0x80803040 } else { 0x80404040 }
        );
        let node = world.get::<Node>(*entity).unwrap();
        if index == 0 {
            assert_eq!((node.left, node.top), (pt(33.0), pt(-1.0)));
        }
        if index == 4 {
            assert_eq!((node.left, node.top), (pt(34.0), pt(0.0)));
        }
    }
    assert_eq!(world.query::<&Text>().iter(world).count(), 0);
    app.world_mut()
        .remove_resource::<CatalogueOrdinaryFaceSelection>();
    app.update();
    assert_eq!(
        app.world_mut().query::<&Text>().iter(app.world()).count(),
        2
    );
}

#[test]
fn ordinary_quad_spawn_keeps_alpha_test_tint_and_logical_origin_once() {
    let mut app = App::new();
    synthetic_art(&mut app);
    let line = prepare_ordinary_line(
        app.world().resource::<CatalogueArt>(),
        app.world().resource::<Assets<Image>>(),
        CatalogueOrdinaryFace::OctoberEnglish,
        "Cure",
        146.0,
    )
    .unwrap();
    let OrdinaryLineArt::Glyphs(glyphs) = line else {
        panic!("unexpected fallback")
    };
    let mut required = Vec::new();
    let mut commands = app.world_mut().commands();
    commands.spawn(Node::default()).with_children(|parent| {
        for glyph in glyphs {
            spawn_prepared(
                parent,
                &glyph.element,
                Vec2::new(49.0, 435.0) + glyph.origin,
                0x80803040,
                &mut required,
            );
        }
    });
    app.world_mut().flush();
    for (index, entity) in required.iter().enumerate() {
        let world = app.world();
        let node = world.get::<Node>(*entity).unwrap();
        assert_eq!(
            (node.left, node.top),
            (pt([49.0, 59.0, 68.0, 74.0][index]), pt(435.0))
        );
        let quad = world.get::<ByteSpaceUiQuad>(*entity).unwrap();
        assert_eq!(quad.tint_argb, 0x80803040);
        assert!(quad.prepared.material.is_none());
        assert_eq!(
            world.get::<kuluu_render_ui::byte_space_ui::ByteSpaceUiAlphaTest>(*entity),
            Some(&kuluu_render_ui::byte_space_ui::ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
        );
        assert!(world
            .get::<bevy::ui::LayoutConfig>(*entity)
            .is_some_and(|layout| !layout.use_rounding));
    }
    assert_eq!(ordinary_row_tint(true, true, false), 0x80803040);
    assert_eq!(ordinary_row_tint(false, true, false), 0x80404040);
    assert_eq!(ordinary_row_tint(false, false, false), 0x80808080);
    assert_eq!(ordinary_row_tint(true, true, true), 0x80804020);
}
#[test]
fn counter_glyphs_use_units_first_then_labels_with_exact_advances_and_loaded_offsets() {
    let mut app = App::new();
    synthetic_art(&mut app);
    let art = app.world().resource::<CatalogueArt>();
    let images = app.world().resource::<Assets<Image>>();
    let CounterLineArt::Glyphs(cost) = prepare_counter_line(
        art,
        images,
        CounterLine {
            label: "MP Cost",
            value: "8".into(),
            glyph_qualified: true,
        },
        0,
        false,
    )
    .unwrap() else {
        panic!("qualified cost")
    };
    let expected = [
        ('8', 97.0),
        ('M', 5.0),
        ('P', 13.0),
        (' ', 21.0),
        ('C', 24.0),
        ('o', 32.0),
        ('s', 40.0),
        ('t', 48.0),
    ];
    assert_eq!(cost.len(), expected.len());
    for (draw, (ch, x)) in cost.iter().zip(expected) {
        assert_eq!(draw.origin, Vec2::new(x, 8.0));
        let part = &draw.element.parts()[0];
        assert_eq!(
            part.prepared.uvs[0].x,
            kuluu_render_ui::catalogue_art::CatalogueGlyph::from_char(ch)
                .unwrap()
                .frame() as f32
                / 256.0
        );
        assert_eq!(part.prepared.loaded_colors, [[128, 128, 128, 192]; 4]);
        assert_eq!(
            part.blend,
            if ch == ' ' {
                kuluu_render_ui::byte_space_ui::ByteSpaceUiBlend::SourceAlphaAdditive
            } else {
                kuluu_render_ui::byte_space_ui::ByteSpaceUiBlend::SourceAlphaOver
            }
        );
    }
    let CounterLineArt::Glyphs(next) = prepare_counter_line(
        art,
        images,
        CounterLine {
            label: "Next",
            value: "0:05".into(),
            glyph_qualified: true,
        },
        1,
        false,
    )
    .unwrap() else {
        panic!("qualified next")
    };
    assert_eq!(next.len(), 8);
    for (draw, (ch, x)) in next.iter().zip([
        ('5', 97.0),
        ('0', 89.0),
        (':', 85.0),
        ('0', 77.0),
        ('N', 5.0),
        ('e', 13.0),
        ('x', 21.0),
        ('t', 29.0),
    ]) {
        assert_eq!(draw.origin, Vec2::new(x, 26.0));
        assert_eq!(
            draw.element.parts()[0].prepared.uvs[0].x,
            kuluu_render_ui::catalogue_art::CatalogueGlyph::from_char(ch)
                .unwrap()
                .frame() as f32
                / 256.0
        );
    }
    assert_eq!(
        next[6].origin.y + next[6].element.parts()[0].prepared.rect.min.y,
        28.0
    );
    assert!(matches!(
        prepare_counter_line(
            art,
            images,
            CounterLine {
                label: "Next",
                value: "71582788:15".into(),
                glyph_qualified: true
            },
            1,
            false
        ),
        Some(CounterLineArt::Compatibility { .. })
    ));
    for counter in [
        CatalogueCounter::Tp(0),
        CatalogueCounter::Magic {
            cost: None,
            next: None,
        },
    ] {
        let mut page = CataloguePage::new(CataloguePhase::Browse);
        page.counters = vec![counter];
        for (index, line) in counter_lines(&page).into_iter().enumerate() {
            assert!(matches!(
                prepare_counter_line(art, images, line, index, false),
                Some(CounterLineArt::Compatibility { .. })
            ));
        }
    }
}
#[test]
fn missing_qualified_glyph_never_uses_the_oversize_or_unknown_value_compatibility_branch() {
    let mut app = App::new();
    synthetic_art_without(
        &mut app,
        Some(kuluu_render_ui::catalogue_art::CatalogueArtKey::Glyph(
            kuluu_render_ui::catalogue_art::CatalogueGlyph::from_char('7').unwrap(),
        )),
    );
    let art = app.world().resource::<CatalogueArt>();
    let images = app.world().resource::<Assets<Image>>();
    assert!(prepare_counter_line(
        art,
        images,
        CounterLine {
            label: "Next",
            value: "71582788:15".into(),
            glyph_qualified: true
        },
        1,
        false
    )
    .is_none());
    assert!(matches!(
        prepare_counter_line(
            art,
            images,
            CounterLine {
                label: "Next",
                value: "--:--".into(),
                glyph_qualified: false
            },
            1,
            false
        ),
        Some(CounterLineArt::Compatibility { .. })
    ));
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October UI assets"]
fn canonical_cursor_asset_corners_place_the_two_stable_focused_pointers() {
    let root = Arc::new(
        DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new()),
    );
    let mut app = App::new();
    app.init_resource::<Assets<Image>>()
        .init_resource::<UiElementAtlas>()
        .init_resource::<CursorArt>()
        .init_resource::<CatalogueCursorReady>()
        .insert_resource(ItemDatRoot(Some(root.clone())))
        .insert_resource(UiElementDatRoot(Some(root)))
        .add_plugins((
            CatalogueAppearancePlugin::matched_october(),
            kuluu_render_ui::catalogue_art::CatalogueArtPlugin,
        ))
        .add_systems(Update, load_cursor.before(MenuNavigationSet::Providers));
    app.update();
    assert!(app
        .world()
        .resource::<CatalogueArt>()
        .categories(
            CatalogueKind::Magic,
            Some(CatalogueBodyStyle::Highlighted),
            Some(CatalogueBodyProfile::NormalFramed)
        )
        .is_ok());
    assert!(app.world().resource::<CatalogueCursorReady>().0);
    let frames = app.world().resource::<CursorArt>().frames.as_ref().unwrap();
    assert_eq!(frames.len(), list_view::POINTER_FRAMES);
    for frame in frames {
        assert_eq!(frame.len(), 1);
        assert_eq!(frame[0].rect.size(), Vec2::new(32.0, 20.0));
        assert_eq!(frame[0].rect, Rect::new(-32.0, -2.0, 0.0, 18.0));
        assert_eq!(frame[0].rotation, Rot2::IDENTITY);
        let corner = pointer_first_corner(frame).unwrap();
        for target in [Vec2::new(-16.0, 20.0), Vec2::new(-17.0, 20.0)] {
            let origin = target - corner;
            assert!((origin + corner - target).abs().max_element() < 0.00001);
        }
    }
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October UI assets; CPU layout only"]
fn canonical_cursor_completed_ui_vertices_match_list_anchors() {
    use super::super::super::menu_navigation::{
        MenuNavigationPlugin, MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction,
        MenuRowId, MenuVerticalPolicy,
    };
    use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
    let root = Arc::new(
        DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new()),
    );
    // Scale two checks native layout; the source witnesses use the matched logical viewport.
    for scale in [1.0, 2.0] {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
            bevy::image::TextureAtlasPlugin,
            bevy::text::TextPlugin,
            bevy::ui::UiPlugin,
        ))
        .add_plugins((
            MenuNavigationPlugin,
            CatalogueAppearancePlugin::matched_october(),
            kuluu_render_ui::catalogue_art::CatalogueArtPlugin,
        ))
        .init_resource::<UiElementAtlas>()
        .init_resource::<CatalogueModels>()
        .init_resource::<CursorArt>()
        .init_resource::<CatalogueCursorReady>()
        .insert_resource(ItemDatRoot(Some(root.clone())))
        .insert_resource(UiElementDatRoot(Some(root.clone())))
        .insert_resource(ByteSpaceUiAvailable {
            core_2d: true,
            core_3d: false,
        })
        .insert_resource(CataloguePanelGateAvailable)
        .insert_resource(super::super::super::menu_navigation::ProviderMenuInputAvailable)
        .insert_resource(CatalogueChatAnchor {
            revision: 1,
            geometry: Some(
                super::super::super::catalogue_layout::CatalogueChatGeometry {
                    viewport: Vec2::new(1280.0, 720.0),
                    exposed_top: None,
                    collapsed_bottom: 704.0,
                },
            ),
        })
        .add_systems(
            Update,
            (
                load_cursor.before(MenuNavigationSet::Providers),
                paint.after(MenuNavigationSet::Presentation),
            ),
        );
        let physical = UVec2::new((1280.0 * scale) as u32, (720.0 * scale) as u32);
        app.world_mut().spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: physical,
                        scale_factor: scale,
                    }),
                    ..default()
                },
                viewport: Some(Viewport {
                    physical_size: physical,
                    ..default()
                }),
                ..default()
            },
            bevy::ui::IsDefaultUiCamera,
        ));
        app.finish();
        app.cleanup();
        assert!(app.get_sub_app(bevy::render::RenderApp).is_none());
        app.world_mut().run_schedule(Update);
        let selectors = app
            .world()
            .resource::<CatalogueArt>()
            .command_selectors(CommandOrdinal(1559))
            .unwrap();
        let owner = MenuProviderId("completed-ui-cursor");
        let trait_rows: Vec<_> = (0..11)
            .map(|index| MenuProviderRow {
                note: None,
                id: MenuRowId(1559 + index),
                label: format!("Trait {index}"),
                help: String::new(),
                enabled: true,
                action: MenuRowAction::ReadOnly,
            })
            .collect();
        {
            let mut providers = app.world_mut().resource_mut::<MenuProviders>();
            for route in [MenuRoute::Magic, MenuRoute::Abilities] {
                providers.register(route, owner).unwrap();
            }
            providers
                .publish(
                    MenuRoute::Magic,
                    owner,
                    MenuPageId::ROOT,
                    MenuVerticalPolicy::Wrap,
                    "Magic List".into(),
                    MagicCategory::ALL
                        .iter()
                        .map(|category| MenuProviderRow {
                            note: None,
                            id: MenuRowId(category.page().0),
                            label: category.label().into(),
                            help: String::new(),
                            enabled: true,
                            action: MenuRowAction::OpenPage(category.page()),
                        })
                        .collect(),
                )
                .unwrap();
            providers
                .publish(
                    MenuRoute::Abilities,
                    owner,
                    MenuPageId::ROOT,
                    MenuVerticalPolicy::Wrap,
                    "Abilities".into(),
                    AbilityCategory::ALL
                        .iter()
                        .map(|category| MenuProviderRow {
                            note: None,
                            id: MenuRowId(category.page().0),
                            label: category.label().into(),
                            help: String::new(),
                            enabled: true,
                            action: MenuRowAction::OpenPage(category.page()),
                        })
                        .collect(),
                )
                .unwrap();
            providers
                .publish(
                    MenuRoute::Abilities,
                    owner,
                    AbilityCategory::Traits.page(),
                    MenuVerticalPolicy::Wrap,
                    "Abilities".into(),
                    trait_rows.clone(),
                )
                .unwrap();
        }
        {
            let mut models = app.world_mut().resource_mut::<CatalogueModels>();
            models.magic.insert(
                MenuPageId::ROOT,
                CataloguePage::new(CataloguePhase::Categories),
            );
            models.abilities.insert(
                MenuPageId::ROOT,
                CataloguePage::new(CataloguePhase::Categories),
            );
            let mut page = CataloguePage::new(CataloguePhase::Browse);
            page.retain_categories = true;
            page.icons = Some(trait_rows.iter().map(|row| (row.id, selectors)).collect());
            models
                .abilities
                .insert(AbilityCategory::Traits.page(), page);
        }
        for (categories, selected) in [(false, 0), (false, 1), (false, 10)] {
            let mut stack = kuluu_render_ui::input_mode::MenuStack::direct(MenuKind::Provided {
                route: if categories {
                    MenuRoute::Magic
                } else {
                    MenuRoute::Abilities
                },
                page: MenuPageId::ROOT,
            });
            if !categories {
                stack.push(MenuKind::Provided {
                    route: MenuRoute::Abilities,
                    page: AbilityCategory::Traits.page(),
                });
            }
            stack.current_mut().unwrap().cursor = selected;
            app.insert_resource(InputMode::Menu(stack));
            app.world_mut().run_schedule(Update);
            app.world_mut().run_schedule(PostUpdate);
            let world = app.world_mut();
            let mut frames = world.query::<(Entity, &CursorFrame)>();
            let frames = frames
                .iter(world)
                .map(|(entity, frame)| (entity, frame.0))
                .collect::<Vec<_>>();
            assert_eq!(frames.len(), list_view::POINTER_FRAMES);
            for (entity, _) in frames {
                let children = world.get::<Children>(entity).unwrap();
                assert_eq!(children.len(), 1);
                let image = children[0];
                let computed = world.get::<ComputedNode>(image).unwrap();
                let transform = world.get::<UiGlobalTransform>(image).unwrap();
                let first = bevy::math::Affine2::from(*transform)
                    .transform_point2(-computed.size() * 0.5)
                    * computed.inverse_scale_factor();
                let expected = if categories {
                    Vec2::new(1136.0, 52.0)
                } else {
                    Vec2::new(0.0, 506.0 + 16.0 * selected as f32)
                };
                assert!((first-expected).abs().max_element()<0.001,"scale={scale} categories={categories} selected={selected} first={first:?} expected={expected:?}");
                assert_eq!(
                    computed.size() * computed.inverse_scale_factor(),
                    Vec2::new(32.0, 20.0)
                );
            }
        }
    }
}
#[test]
fn owned_categories_do_not_require_bitmap_heading_art() {
    use kuluu_render_ui::catalogue_art::CatalogueArtKey;
    for missing in [false, true] {
        let mut app = App::new();
        synthetic_art_without(
            &mut app,
            missing.then_some(CatalogueArtKey::ContextAbilityOverlay),
        );
        let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
        let art = params.get(app.world()).unwrap();
        let categories = CataloguePage::new(CataloguePhase::Categories);
        assert!(art.page_ready(MenuRoute::Magic, &categories, &[]));
        assert!(art.page_ready(MenuRoute::Abilities, &categories, &[]));
        let mut retained = CataloguePage::new(CataloguePhase::Browse);
        retained.icons = Some(BTreeMap::new());
        retained.retain_categories = true;
        assert!(art.page_ready(MenuRoute::Abilities, &retained, &[]));
        retained.retain_categories = false;
        assert!(art.page_ready(MenuRoute::Abilities, &retained, &[]));
    }
}

#[test]
fn content_chrome_requires_each_body_and_counter_glyph() {
    use kuluu_render_ui::catalogue_art::CatalogueArtKey;
    for missing in [
        CatalogueArtKey::Body(
            CatalogueBody::List,
            CatalogueBodyStyle::Standard,
            CatalogueBodyProfile::NormalFramed,
        ),
        CatalogueArtKey::Body(
            CatalogueBody::Counter,
            CatalogueBodyStyle::Standard,
            CatalogueBodyProfile::NormalFramed,
        ),
        CatalogueArtKey::Glyph(
            kuluu_render_ui::catalogue_art::CatalogueGlyph::from_char('x').unwrap(),
        ),
    ] {
        let mut app = App::new();
        synthetic_art_without(&mut app, Some(missing));
        let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
        let art = params
            .get(app.world())
            .expect("synthetic art fixture provides valid resources");
        let mut model = CataloguePage::new(CataloguePhase::SortConfirmation);
        model.icons = Some(BTreeMap::new());
        model.options = CatalogueOptions::AutoManual;
        model.authored_options = true;
        model.counters = vec![CatalogueCounter::Magic {
            cost: Some(8),
            next: Some(5),
        }];
        model.sort = Some(CatalogueSortView {
            list_rows: vec![],
            list_cursor: 0,
            controls: vec![],
            control_cursor: 1,
            confirmation: true,
        });
        assert!(
            !art.page_ready(MenuRoute::Magic, &model, &[]),
            "{missing:?}"
        );
        assert!(art.page_ready(
            MenuRoute::Magic,
            &CataloguePage::new(CataloguePhase::Categories),
            &[]
        ));
        model.phase = CataloguePhase::Browse;
        model.sort = None;
        model.counters.clear();
        assert!(art.page_ready(MenuRoute::Magic, &model, &[]));
    }
}

#[test]
fn row_art_requires_complete_stable_identity_and_isolates_missing_icon_frames() {
    use super::super::super::menu_navigation::{MenuProviderRow, MenuRowAction, MenuRowId};
    let mut app = App::new();
    synthetic_art(&mut app);
    let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
    let art = params
        .get(app.world())
        .expect("synthetic art fixture provides valid system resources");
    let rows = vec![MenuProviderRow {
        note: None,
        id: MenuRowId(77),
        label: "row".into(),
        help: String::new(),
        enabled: true,
        action: MenuRowAction::ReadOnly,
    }];
    let mut page = CataloguePage::new(CataloguePhase::Browse);
    assert!(!art.page_ready(MenuRoute::Magic, &page, &rows));
    page.icons = Some(BTreeMap::new());
    assert!(!art.page_ready(MenuRoute::Magic, &page, &rows));
    assert!(art.page_ready(MenuRoute::Magic, &page, &[]));
    page.icons.as_mut().unwrap().insert(
        MenuRowId(77),
        CatalogueIconSelectors {
            primary: 1,
            alternate: 1,
        },
    );
    assert!(art.page_ready(MenuRoute::Magic, &page, &rows));
    page.icons
        .as_mut()
        .unwrap()
        .get_mut(&MenuRowId(77))
        .unwrap()
        .alternate = 999;
    assert!(!art.page_ready(MenuRoute::Magic, &page, &rows));
    assert!(art.page_ready(
        MenuRoute::Magic,
        &CataloguePage::new(CataloguePhase::Categories),
        &[]
    ));
}
#[test]
fn icon_type_style_selects_the_primary_or_alternate_icon_and_changes_identity() {
    use super::super::super::menu_navigation::{MenuProviderRow, MenuRowAction, MenuRowId};
    let mut app = App::new();
    synthetic_art(&mut app);
    app.init_resource::<IconPresentationStyle>();
    let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
    let rows = vec![MenuProviderRow {
        note: None,
        id: MenuRowId(77),
        label: "row".into(),
        help: String::new(),
        enabled: true,
        action: MenuRowAction::ReadOnly,
    }];
    let page = |selectors: CatalogueIconSelectors| {
        let mut page = CataloguePage::new(CataloguePhase::Browse);
        page.icons = Some(BTreeMap::from([(MenuRowId(77), selectors)]));
        page
    };
    let alternate_only = page(CatalogueIconSelectors {
        primary: 40,
        alternate: 1086,
    });
    let primary_only = page(CatalogueIconSelectors {
        primary: 1,
        alternate: 999,
    });
    let mut check = |app: &mut App, alternate_ready: bool, primary_ready: bool| {
        let art = params.get(app.world()).unwrap();
        assert_eq!(
            art.page_ready(MenuRoute::Magic, &alternate_only, &rows),
            alternate_ready
        );
        assert_eq!(
            art.page_ready(MenuRoute::Abilities, &primary_only, &rows),
            primary_ready
        );
        art.identity().unwrap()
    };
    let type_two = check(&mut app, true, false);
    app.insert_resource(IconPresentationStyle::TypeOne);
    let type_one = check(&mut app, false, true);
    assert_ne!(type_two, type_one);
    assert_eq!(
        type_one.icon_style.option(CatalogueIconOption::Alternate),
        CatalogueIconOption::Primary
    );
}

#[test]
fn rendered_row_icons_are_neutral_ordered_gated_and_separate_from_text_status() {
    use super::super::super::menu_navigation::{
        MenuNavigationPlugin, MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction,
        MenuRowId, MenuVerticalPolicy,
    };
    let mut app = App::new();
    app.add_plugins(MenuNavigationPlugin)
        .init_resource::<CatalogueModels>()
        .init_resource::<CursorArt>()
        .insert_resource(CatalogueCursorReady(true))
        .insert_resource(super::super::super::menu_navigation::ProviderMenuInputAvailable)
        .insert_resource(CatalogueChatAnchor {
            revision: 1,
            geometry: Some(
                super::super::super::catalogue_layout::CatalogueChatGeometry {
                    viewport: Vec2::new(1280.0, 720.0),
                    exposed_top: None,
                    collapsed_bottom: 704.0,
                },
            ),
        })
        .insert_resource(InputMode::Menu(
            kuluu_render_ui::input_mode::MenuStack::direct(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page(),
            }),
        ))
        .init_resource::<CatalogueWindow>()
        .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
    synthetic_art(&mut app);
    synthetic_cursor(&mut app);
    let rows: Vec<_> = (1..=2)
        .map(|id| MenuProviderRow {
            note: None,
            id: MenuRowId(id),
            label: format!("row{id}"),
            help: String::new(),
            enabled: true,
            action: MenuRowAction::ReadOnly,
        })
        .collect();
    let mut model = CataloguePage::new(CataloguePhase::Browse);
    model.icons = Some(
        rows.iter()
            .map(|row| {
                (
                    row.id,
                    CatalogueIconSelectors {
                        primary: row.id.0 as u16,
                        alternate: row.id.0 as u16,
                    },
                )
            })
            .collect(),
    );
    model.dim = vec![true, true];
    model.manual_picked = Some(MenuRowId(2));
    app.world_mut()
        .resource_mut::<CatalogueModels>()
        .magic
        .insert(MagicCategory::White.page(), model.clone());
    {
        let mut providers = app.world_mut().resource_mut::<MenuProviders>();
        let owner = MenuProviderId("row-art-test");
        providers.register(MenuRoute::Magic, owner).unwrap();
        providers
            .publish(
                MenuRoute::Magic,
                owner,
                MagicCategory::White.page(),
                MenuVerticalPolicy::Wrap,
                "Magic List".into(),
                rows.clone(),
            )
            .unwrap();
    }
    for phase in [
        CataloguePhase::Browse,
        CataloguePhase::SortOptions,
        CataloguePhase::ManualDestination,
    ] {
        model.phase = phase;
        model.sort = if phase == CataloguePhase::SortOptions {
            Some(CatalogueSortView {
                list_rows: rows.clone(),
                list_cursor: 0,
                controls: vec![],
                control_cursor: 0,
                confirmation: false,
            })
        } else {
            None
        };
        app.world_mut()
            .resource_mut::<CatalogueModels>()
            .magic
            .insert(MagicCategory::White.page(), model.clone());
        app.update();
        let world = app.world_mut();
        let mut roots = world.query::<&CataloguePanelRequest>();
        let request = roots.single(world).unwrap();
        assert_eq!(request.required_quads.len(), 11);
        for (index, entity) in request.required_quads.iter().skip(9).enumerate() {
            let quad = world.get::<ByteSpaceUiQuad>(*entity).unwrap();
            assert_eq!(quad.tint_argb, CATALOGUE_ICON_TINT);
            assert_eq!(quad.prepared.loaded_colors, [[91, 82, 73, 64]; 4]);
            let node = world.get::<Node>(*entity).unwrap();
            let offset = if index == 0 && phase != CataloguePhase::SortOptions {
                Vec2::splat(-1.0)
            } else {
                Vec2::ZERO
            };
            assert_eq!(node.left, pt(16.0 + offset.x + quad.prepared.rect.min.x));
            assert_eq!(node.top, pt(offset.y + quad.prepared.rect.min.y));
            let plane = world.get::<ChildOf>(*entity).unwrap().parent();
            let children = world.get::<Children>(plane).unwrap();
            assert_eq!(children.iter().position(|child| child == *entity), Some(1));
            let glyph = children[0];
            assert_eq!(
                world.get::<Node>(glyph).unwrap().margin.left,
                pt(34.0 + offset.x)
            );
            let text = world.get::<Children>(glyph).unwrap()[0];
            assert_eq!(
                world.get::<TextColor>(text).unwrap().0,
                if index == 0 {
                    style::theme::CURSOR_ROW_TEXT
                } else {
                    spell_row_color(false, true, true)
                }
            );
        }
    }
    let rows: Vec<_> = (1..=11)
        .map(|id| MenuProviderRow {
            note: None,
            id: MenuRowId(id),
            label: format!("row{id}"),
            help: String::new(),
            enabled: true,
            action: MenuRowAction::ReadOnly,
        })
        .collect();
    model.phase = CataloguePhase::Browse;
    model.sort = None;
    model.manual_picked = None;
    model.icons = Some(
        rows.iter()
            .map(|row| {
                (
                    row.id,
                    CatalogueIconSelectors {
                        primary: 1,
                        alternate: 1,
                    },
                )
            })
            .collect(),
    );
    app.world_mut()
        .resource_mut::<CatalogueModels>()
        .magic
        .insert(MagicCategory::White.page(), model);
    app.world_mut()
        .resource_mut::<MenuProviders>()
        .publish(
            MenuRoute::Magic,
            MenuProviderId("row-art-test"),
            MagicCategory::White.page(),
            MenuVerticalPolicy::Wrap,
            "Magic List".into(),
            rows,
        )
        .unwrap();
    for selected in [0, 1, 10] {
        {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                panic!("catalogue menu")
            };
            stack.current_mut().unwrap().cursor = selected;
        }
        app.update();
        let world = app.world_mut();
        let mut frames = world.query::<(&CursorFrame, &Node, &ChildOf)>();
        let (frame, node, parent) = frames
            .iter(world)
            .find(|(frame, _, _)| frame.0 == 0)
            .unwrap();
        assert_eq!(frame.0, 0);
        let (Some(x), Some(y)) = (
            crate::hud::style::points_of(node.left),
            crate::hud::style::points_of(node.top),
        ) else {
            panic!("absolute cursor")
        };
        let corner =
            pointer_first_corner(&world.resource::<CursorArt>().frames.as_ref().unwrap()[0])
                .unwrap();
        assert!(
            (Vec2::new(x, y) + corner - Vec2::new(-16.0, -2.0))
                .abs()
                .max_element()
                < 0.00001
        );
        let row = world.get::<Row>(parent.parent()).unwrap();
        assert_eq!(row.slot, selected);
        let row_node = world.get::<Node>(parent.parent()).unwrap();
        assert_eq!(row_node.position_type, PositionType::Relative);
        assert_eq!(row_node.height, menu_list::ROW_HEIGHT.val());
        let group = world.get::<ChildOf>(parent.parent()).unwrap().parent();
        let row_slots: Vec<usize> = world
            .get::<Children>(group)
            .unwrap()
            .iter()
            .filter_map(|entity| world.get::<Row>(entity).map(|row| row.slot))
            .collect();
        assert_eq!(row_slots, (0..11).collect::<Vec<_>>());
    }
    let world = app.world_mut();
    let mut dependencies = world.query::<&CataloguePanelImageDependencies>();
    let dependencies = dependencies.single(world).unwrap();
    assert_eq!(dependencies.subtrees.len(), 2);
    for subtree in &dependencies.subtrees {
        let children = world.get::<Children>(*subtree).unwrap();
        assert_eq!(children.len(), 1);
        assert!(world.get::<ImageNode>(children[0]).is_some());
    }
    let plane = row_content_plane();
    assert_eq!(plane.position_type, PositionType::Relative);
    assert_eq!(plane.width, Val::Percent(100.0));
    assert_eq!(plane.height, menu_list::ROW_HEIGHT.val());
}
#[test]
#[should_panic(expected = "catalogue appearance already owned")]
fn appearance_selection_rejects_an_existing_writer() {
    let mut app = App::new();
    app.insert_resource(CatalogueAppearance::default())
        .add_plugins(CatalogueAppearancePlugin::matched_october());
}
#[test]
fn qualified_appearance_requires_shared_source_gate_runner_and_explicit_choices() {
    let mut app = App::new();
    app.init_resource::<ArtProbe>()
        .add_systems(Update, probe_art);
    app.update();
    assert!(app.world().resource::<ArtProbe>().identity.is_none());
    let (source, token) = synthetic_art(&mut app);
    app.update();
    let initial = app.world().resource::<ArtProbe>().identity.unwrap();
    assert!(app.world().resource::<ArtProbe>().categories);
    assert!(app.world().resource::<ArtProbe>().browse);
    assert!(app.world().resource::<ArtProbe>().focused);
    assert!(app
        .world_mut()
        .resource_mut::<CatalogueArt>()
        .claim_provider::<()>()
        .is_err());
    app.world_mut()
        .resource_mut::<CatalogueAppearance>()
        .icon_option = None;
    app.update();
    assert!(app.world().resource::<ArtProbe>().identity.is_none());
    app.world_mut()
        .resource_mut::<CatalogueAppearance>()
        .icon_option = Some(CatalogueIconOption::Alternate);
    app.world_mut()
        .remove_resource::<CataloguePanelGateAvailable>();
    app.update();
    assert!(app.world().resource::<ArtProbe>().identity.is_none());
    app.insert_resource(CataloguePanelGateAvailable);
    app.world_mut().resource_mut::<UiElementDatRoot>().0 = None;
    app.update();
    assert!(app.world().resource::<ArtProbe>().identity.is_none());
    app.world_mut().resource_mut::<UiElementDatRoot>().0 = Some(source.clone());
    let image = app
        .world()
        .resource::<CatalogueArt>()
        .categories(
            CatalogueKind::Magic,
            Some(CatalogueBodyStyle::Highlighted),
            Some(CatalogueBodyProfile::NormalFramed),
        )
        .unwrap()
        .body
        .parts()[0]
        .prepared
        .image
        .clone();
    app.world_mut()
        .resource_mut::<Assets<Image>>()
        .remove(image.id());
    app.update();
    assert!(app.world().resource::<ArtProbe>().categories);
    assert!(!app.world().resource::<ArtProbe>().browse);
    app.world_mut()
        .resource_mut::<CatalogueArt>()
        .publish(
            &token,
            kuluu_render_ui::catalogue_art::CatalogueArtPublication::Ready {
                source,
                theme: Some(CatalogueTheme::from_file_id(14).unwrap()),
                entries: vec![],
                command_icons: None,
            },
        )
        .unwrap();
    app.update();
    assert_ne!(
        initial,
        app.world().resource::<ArtProbe>().identity.unwrap()
    );
    assert!(app.world().resource::<ArtProbe>().categories);
    assert!(!app.world().resource::<ArtProbe>().browse);
    assert!(!app.world().resource::<ArtProbe>().focused);
}
#[test]
fn content_phase_selects_body_style_independently_of_owned_controls() {
    let mut app = App::new();
    synthetic_art(&mut app);
    let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
    let art = params.get(app.world()).unwrap();
    for (phase, expected) in [
        (CataloguePhase::Browse, 90),
        (CataloguePhase::SortOptions, 40),
        (CataloguePhase::SortConfirmation, 40),
        (CataloguePhase::ManualSource, 90),
        (CataloguePhase::ManualDestination, 90),
    ] {
        let mut page = CataloguePage::new(phase);
        page.icons = Some(BTreeMap::new());
        let resolved = art.resolve(MenuRoute::Magic, &page, &[]).unwrap();
        assert_eq!(
            resolved.list.unwrap().parts()[0].prepared.loaded_colors[0][0],
            expected
        );
    }
}

#[test]
fn owned_lettering_drops_the_ordinary_face_so_rows_stay_ready_without_glyph_art() {
    let mut app = App::new();
    synthetic_art(&mut app);
    let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
    app.insert_resource(CatalogueOrdinaryFaceSelection(Some(
        CatalogueOrdinaryFace::OctoberEnglish,
    )));
    app.insert_resource(super::super::super::HudLettering::ClientDat);
    assert!(params.get(app.world()).unwrap().ordinary_face().is_some());
    app.insert_resource(super::super::super::HudLettering::Owned);
    let art = params.get(app.world()).unwrap();
    assert!(art.ordinary_face().is_none());
    assert!(art.ordinary_line_ready("Magic List"));
    assert!(matches!(
        prepare_counter_line(
            art.art.as_deref().unwrap(),
            art.images.as_deref().unwrap(),
            CounterLine {
                label: "MP Cost",
                value: "8".into(),
                glyph_qualified: true,
            },
            0,
            true,
        ),
        Some(CounterLineArt::Compatibility { .. })
    ));
}
