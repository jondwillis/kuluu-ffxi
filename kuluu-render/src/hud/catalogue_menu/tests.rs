use super::*;
use crate::catalogue_art::CatalogueKind;
pub(crate) fn synthetic_art(
    app: &mut App,
) -> (
    Arc<DatRoot>,
    crate::catalogue_art::CatalogueArtProviderToken,
) {
    synthetic_art_without(app, None)
}
fn synthetic_art_without(
    app: &mut App,
    omission: Option<crate::catalogue_art::CatalogueArtKey>,
) -> (
    Arc<DatRoot>,
    crate::catalogue_art::CatalogueArtProviderToken,
) {
    use crate::catalogue_art::{
        CatalogueArtKey, CatalogueArtPublication, CatalogueBody, CatalogueCaption,
    };
    use crate::ui_element_atlas::{PreparedUiMaterial, PreparedUiQuad};
    use ffxi_dat::ui_element::BlendFactor;
    app.insert_resource(super::super::HudCursorArt::ClientDat);
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "catalogue-consumer-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("VTABLE.DAT"), [1]).unwrap();
    std::fs::write(path.join("FTABLE.DAT"), [0, 0]).unwrap();
    let root = Arc::new(DatRoot::open(&path).unwrap().with_overlays(Vec::new()));
    std::fs::remove_dir_all(path).unwrap();
    app.add_plugins(CatalogueAppearancePlugin::matched_october())
        .insert_resource(ItemDatRoot(Some(root.clone())))
        .insert_resource(UiElementDatRoot(Some(root.clone())))
        .insert_resource(ByteSpaceUiAvailable {
            core_2d: true,
            core_3d: false,
        })
        .insert_resource(CataloguePanelGateAvailable)
        .init_resource::<Assets<Image>>();
    let image = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::default());
    let element = {
        let images = app.world().resource::<Assets<Image>>();
        PreparedCatalogueElement::try_from_quads(
            vec![PreparedUiQuad {
                image,
                rect: Rect::new(-1.0, 2.0, 7.0, 6.0),
                rotation: Rot2::radians(0.25),
                uvs: [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::new(1.0, 138.0 / 128.0)],
                loaded_colors: [[91, 82, 73, 64]; 4],
                material: Some(PreparedUiMaterial {
                    alpha_blend_enabled: true,
                    source_blend_factor: BlendFactor::from_raw(2).unwrap(),
                    dest_blend_factor: BlendFactor::from_raw(0).unwrap(),
                    blend_operation: BlendFactor::from_raw(1).unwrap(),
                }),
            }],
            images,
        )
        .unwrap()
    };
    let mut entries = Vec::new();
    for body in [
        CatalogueBody::MagicCategories,
        CatalogueBody::AbilityCategories,
        CatalogueBody::MagicOptions,
        CatalogueBody::AbilityOptions,
        CatalogueBody::Counter,
        CatalogueBody::List,
        CatalogueBody::Confirmation,
    ] {
        for style in [
            CatalogueBodyStyle::Standard,
            CatalogueBodyStyle::Highlighted,
        ] {
            let mut quad = element.parts()[0].prepared.clone();
            quad.loaded_colors[0][0] = if style == CatalogueBodyStyle::Standard {
                40
            } else {
                90
            };
            let parts = match body {
                CatalogueBody::List => 9,
                CatalogueBody::Counter => 7,
                CatalogueBody::Confirmation => 11,
                _ => 1,
            };
            let styled = PreparedCatalogueElement::try_from_quads(
                vec![quad; parts],
                app.world().resource::<Assets<Image>>(),
            )
            .unwrap();
            entries.push((
                CatalogueArtKey::Body(body, style, CatalogueBodyProfile::NormalFramed),
                Ok(styled),
            ));
        }
    }
    for caption in [
        CatalogueCaption::WhiteMagic,
        CatalogueCaption::BlackMagic,
        CatalogueCaption::Songs,
        CatalogueCaption::Ninjutsu,
        CatalogueCaption::Summoning,
        CatalogueCaption::BlueMagic,
        CatalogueCaption::Geomancy,
        CatalogueCaption::Trust,
        CatalogueCaption::JobTraits,
        CatalogueCaption::JobAbilities,
        CatalogueCaption::WeaponSkills,
        CatalogueCaption::RangedAttack,
        CatalogueCaption::Mount,
        CatalogueCaption::PetCommand,
        CatalogueCaption::Auto,
        CatalogueCaption::Manual,
        CatalogueCaption::Yes,
        CatalogueCaption::No,
        CatalogueCaption::Commands,
    ] {
        let parts = match caption {
            CatalogueCaption::Yes => 8,
            CatalogueCaption::No => 6,
            CatalogueCaption::Commands => 11,
            _ => 1,
        };
        let caption_art = PreparedCatalogueElement::try_from_quads(
            vec![element.parts()[0].prepared.clone(); parts],
            app.world().resource::<Assets<Image>>(),
        )
        .unwrap();
        entries.push((CatalogueArtKey::Caption(caption), Ok(caption_art)));
    }
    let header_image = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::default());
    let header_parts = (0..12)
        .map(|index| {
            let mut quad = element.parts()[0].prepared.clone();
            quad.image = header_image.clone();
            quad.rect = Rect::new(22.0 + index as f32, -3.0, 30.0 + index as f32, 6.0);
            quad.loaded_colors[0][0] = index as u8;
            if index >= 3 {
                quad.material = Some(PreparedUiMaterial {
                    alpha_blend_enabled: true,
                    source_blend_factor: BlendFactor::from_raw(0).unwrap(),
                    dest_blend_factor: BlendFactor::from_raw(1).unwrap(),
                    blend_operation: BlendFactor::from_raw(1).unwrap(),
                });
            }
            quad
        })
        .collect();
    entries.push((
        CatalogueArtKey::ContextAbilityOverlay,
        PreparedCatalogueElement::try_from_quads(
            header_parts,
            app.world().resource::<Assets<Image>>(),
        ),
    ));
    for frame in [1, 2] {
        entries.push((
            CatalogueArtKey::Icon(ffxi_dat::catalogue_icons::CatalogueIcon {
                family: ffxi_dat::catalogue_icons::CatalogueIconFamily::Magiconw,
                frame,
            }),
            Ok(element.clone()),
        ));
    }
    for ch in "0123456789:MP CostNex".chars() {
        let mut quad = element.parts()[0].prepared.clone();
        let frame = crate::catalogue_art::CatalogueGlyph::from_char(ch)
            .unwrap()
            .frame() as f32;
        quad.uvs[0].x = frame / 256.0;
        quad.rotation = Rot2::IDENTITY;
        quad.rect = match ch {
            ' ' => Rect::new(0.0, 0.0, 4.0, 8.0),
            ':' => Rect::new(0.0, 0.0, 5.0, 10.0),
            't' => Rect::new(0.0, 0.0, 6.0, 11.0),
            'x' => Rect::new(0.0, 2.0, 9.0, 11.0),
            _ => Rect::new(0.0, 0.0, 9.0, 11.0),
        };
        quad.loaded_colors = [[128, 128, 128, 192]; 4];
        quad.material.as_mut().unwrap().source_blend_factor =
            ffxi_dat::ui_element::BlendFactor::from_raw(0).unwrap();
        quad.material.as_mut().unwrap().dest_blend_factor =
            ffxi_dat::ui_element::BlendFactor::from_raw(if ch == ' ' { 2 } else { 1 }).unwrap();
        let glyph = PreparedCatalogueElement::try_from_quads(
            vec![quad],
            app.world().resource::<Assets<Image>>(),
        )
        .unwrap();
        entries.push((
            CatalogueArtKey::Glyph(crate::catalogue_art::CatalogueGlyph::from_char(ch).unwrap()),
            Ok(glyph),
        ));
    }
    let ordinary_image = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::default());
    for character in ' '..='~' {
        let glyph = crate::catalogue_art::CatalogueOrdinaryGlyph::from_char(character).unwrap();
        let origin = Vec2::new(
            (glyph.index() % 64) as f32 * 16.0,
            (glyph.index() / 64) as f32 * 16.0,
        );
        let low = origin / Vec2::new(1024.0, 2048.0);
        let high = (origin + Vec2::splat(16.0)) / Vec2::new(1024.0, 2048.0);
        let mut quad = element.parts()[0].prepared.clone();
        quad.image = ordinary_image.clone();
        quad.rect = Rect::new(0.0, 0.0, 16.0, 16.0);
        quad.rotation = Rot2::IDENTITY;
        quad.uvs = [
            low,
            Vec2::new(high.x, low.y),
            Vec2::new(low.x, high.y),
            high,
        ];
        quad.loaded_colors = [[128; 4]; 4];
        quad.material = None;
        let direct = PreparedCatalogueElement::try_from_direct_quad(
            quad,
            crate::ui_element_atlas::PreparedUiSampling::ClampNearestMagLinearMin,
            crate::byte_space_ui::ByteSpaceUiBlend::Additive,
            Some(crate::byte_space_ui::ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
            app.world().resource::<Assets<Image>>(),
        )
        .unwrap();
        entries.push((
            CatalogueArtKey::OrdinaryGlyph(CatalogueOrdinaryFace::OctoberEnglish, glyph),
            Ok(direct),
        ));
    }
    entries.retain(|(key, _)| Some(*key) != omission);
    let mut art = CatalogueArt::default();
    let token = art.claim_provider::<SyntheticProvider>().unwrap();
    art.publish(
        &token,
        CatalogueArtPublication::Ready {
            source: root.clone(),
            theme: Some(CatalogueTheme::from_file_id(14).unwrap()),
            entries,
            command_icons: None,
        },
    )
    .unwrap();
    app.insert_resource(art);
    (root, token)
}
fn synthetic_cursor(app: &mut App) {
    let mut frames = Vec::new();
    for _ in 0..2 {
        let image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .add(Image::default());
        frames.push(vec![UiElementQuad {
            image,
            rect: Rect::new(3.0, -2.0, 35.0, 18.0),
            color: Color::WHITE,
            additive: false,
            rotation: Rot2::radians(0.2),
        }]);
    }
    let mut art = app.world_mut().resource_mut::<CursorArt>();
    art.provider = super::super::HudCursorArt::ClientDat;
    art.frames = Some(frames);
}
struct SyntheticProvider;
#[derive(Resource, Default)]
struct ArtProbe {
    identity: Option<CatalogueArtIdentity>,
    categories: bool,
    browse: bool,
    focused: bool,
}
fn probe_art(art: CatalogueArtAccess, mut probe: ResMut<ArtProbe>) {
    probe.identity = art.identity();
    probe.categories = art.page_ready(
        MenuRoute::Magic,
        &CataloguePage::new(CataloguePhase::Categories),
        &[],
    );
    let mut model = CataloguePage::new(CataloguePhase::Browse);
    model.options = CatalogueOptions::AutoManual;
    model.icons = Some(BTreeMap::new());
    model.authored_options = true;
    probe.browse = art.page_ready(MenuRoute::Magic, &model, &[]);
    model.phase = CataloguePhase::SortOptions;
    probe.focused = art.page_ready(MenuRoute::Magic, &model, &[]);
}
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
    use super::super::menu_navigation::{
        MenuNavigationPlugin, MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction,
        MenuRowId, MenuVerticalPolicy,
    };
    let mut app = App::new();
    app.add_plugins(MenuNavigationPlugin)
        .init_resource::<CatalogueModels>()
        .init_resource::<CursorArt>()
        .insert_resource(CatalogueCursorReady(true))
        .insert_resource(super::super::menu_navigation::ProviderMenuInputAvailable)
        .insert_resource(CatalogueChatAnchor {
            revision: 1,
            geometry: Some(super::super::catalogue_layout::CatalogueChatGeometry {
                viewport: Vec2::new(1280.0, 720.0),
                exposed_top: None,
                collapsed_bottom: 704.0,
            }),
        })
        .insert_resource(InputMode::Menu(crate::MenuStack::direct(
            MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page(),
            },
        )))
        .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
    synthetic_art(&mut app);
    synthetic_cursor(&mut app);
    app.add_plugins(CatalogueOrdinaryTypographyPlugin);
    let rows: Vec<_> = ["Cure", "Cure II"]
        .into_iter()
        .enumerate()
        .map(|(index, label)| MenuProviderRow {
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
                .get::<crate::byte_space_ui::ByteSpaceUiAlphaTest>(**entity)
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
            world.get::<crate::byte_space_ui::ByteSpaceUiAlphaTest>(*entity),
            Some(&crate::byte_space_ui::ByteSpaceUiAlphaTest::GreaterZeroRoundedByte)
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
            crate::catalogue_art::CatalogueGlyph::from_char(ch)
                .unwrap()
                .frame() as f32
                / 256.0
        );
        assert_eq!(part.prepared.loaded_colors, [[128, 128, 128, 192]; 4]);
        assert_eq!(
            part.blend,
            if ch == ' ' {
                crate::byte_space_ui::ByteSpaceUiBlend::SourceAlphaAdditive
            } else {
                crate::byte_space_ui::ByteSpaceUiBlend::SourceAlphaOver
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
            crate::catalogue_art::CatalogueGlyph::from_char(ch)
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
        Some(crate::catalogue_art::CatalogueArtKey::Glyph(
            crate::catalogue_art::CatalogueGlyph::from_char('7').unwrap(),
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
            crate::catalogue_art::CatalogueArtPlugin,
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
    use super::super::menu_navigation::{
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
            crate::catalogue_art::CatalogueArtPlugin,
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
        .insert_resource(super::super::menu_navigation::ProviderMenuInputAvailable)
        .insert_resource(CatalogueChatAnchor {
            revision: 1,
            geometry: Some(super::super::catalogue_layout::CatalogueChatGeometry {
                viewport: Vec2::new(1280.0, 720.0),
                exposed_top: None,
                collapsed_bottom: 704.0,
            }),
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
            let mut stack = crate::MenuStack::direct(MenuKind::Provided {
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
    use crate::catalogue_art::CatalogueArtKey;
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
    use crate::catalogue_art::CatalogueArtKey;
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
        CatalogueArtKey::Glyph(crate::catalogue_art::CatalogueGlyph::from_char('x').unwrap()),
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
    use super::super::menu_navigation::{MenuProviderRow, MenuRowAction, MenuRowId};
    let mut app = App::new();
    synthetic_art(&mut app);
    let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
    let art = params
        .get(app.world())
        .expect("synthetic art fixture provides valid system resources");
    let rows = vec![MenuProviderRow {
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
fn rendered_row_icons_are_neutral_ordered_gated_and_separate_from_text_status() {
    use super::super::menu_navigation::{
        MenuNavigationPlugin, MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction,
        MenuRowId, MenuVerticalPolicy,
    };
    let mut app = App::new();
    app.add_plugins(MenuNavigationPlugin)
        .init_resource::<CatalogueModels>()
        .init_resource::<CursorArt>()
        .insert_resource(CatalogueCursorReady(true))
        .insert_resource(super::super::menu_navigation::ProviderMenuInputAvailable)
        .insert_resource(CatalogueChatAnchor {
            revision: 1,
            geometry: Some(super::super::catalogue_layout::CatalogueChatGeometry {
                viewport: Vec2::new(1280.0, 720.0),
                exposed_top: None,
                collapsed_bottom: 704.0,
            }),
        })
        .insert_resource(InputMode::Menu(crate::MenuStack::direct(
            MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page(),
            },
        )))
        .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
    synthetic_art(&mut app);
    synthetic_cursor(&mut app);
    let rows: Vec<_> = (1..=2)
        .map(|id| MenuProviderRow {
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
                    selected_color()
                } else {
                    spell_row_color(false, true, true)
                }
            );
        }
    }
    let rows: Vec<_> = (1..=11)
        .map(|id| MenuProviderRow {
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
            crate::catalogue_art::CatalogueArtPublication::Ready {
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
    app.insert_resource(super::super::HudLettering::ClientDat);
    assert!(params.get(app.world()).unwrap().ordinary_face().is_some());
    app.insert_resource(super::super::HudLettering::Owned);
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

#[test]
fn owned_selection_draws_list_and_counter_bodies_without_sprites_and_follows_focus() {
    let mut app = App::new();
    synthetic_art(&mut app);
    let mut params = bevy::ecs::system::SystemState::<CatalogueArtAccess>::new(app.world_mut());
    let page_for = |phase| {
        let mut page = CataloguePage::new(phase);
        page.icons = Some(BTreeMap::new());
        page.counters = vec![CatalogueCounter::Magic {
            cost: Some(10),
            next: Some(5),
        }];
        page
    };
    app.insert_resource(super::super::HudCursorArt::Owned);
    let art = params.get(app.world()).unwrap();
    for (phase, style) in [
        (CataloguePhase::Browse, CatalogueBodyStyle::Highlighted),
        (
            CataloguePhase::ManualSource,
            CatalogueBodyStyle::Highlighted,
        ),
        (
            CataloguePhase::ManualDestination,
            CatalogueBodyStyle::Highlighted,
        ),
        (CataloguePhase::SortOptions, CatalogueBodyStyle::Standard),
        (
            CataloguePhase::SortConfirmation,
            CatalogueBodyStyle::Standard,
        ),
    ] {
        let resolved = art
            .resolve(MenuRoute::Magic, &page_for(phase), &[])
            .unwrap();
        assert!(resolved.list.is_none(), "owned list loads no body sprite");
        assert!(resolved.counter.is_none());
        assert_eq!(resolved.list_style, Some(style));
    }
    let mut categories = CataloguePage::new(CataloguePhase::Categories);
    categories.icons = Some(BTreeMap::new());
    let resolved = art.resolve(MenuRoute::Magic, &categories, &[]).unwrap();
    assert_eq!(resolved.list_style, None);
    app.insert_resource(super::super::HudCursorArt::ClientDat);
    let art = params.get(app.world()).unwrap();
    let resolved = art
        .resolve(MenuRoute::Magic, &page_for(CataloguePhase::Browse), &[])
        .unwrap();
    assert!(
        resolved.list.is_some(),
        "ClientDat restores the sprite body"
    );
}

#[test]
fn category_rows_keep_provider_identity_focus_and_source_lifetime() {
    use super::super::menu_navigation::{
        MenuNavigationPlugin, MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction,
        MenuRowId, MenuVerticalPolicy,
    };
    for route in [MenuRoute::Magic, MenuRoute::Abilities] {
        let mut app = App::new();
        app.add_plugins(MenuNavigationPlugin)
            .init_resource::<CatalogueModels>()
            .init_resource::<CursorArt>()
            .insert_resource(CatalogueCursorReady(true))
            .insert_resource(super::super::menu_navigation::ProviderMenuInputAvailable)
            .insert_resource(CatalogueChatAnchor {
                revision: 1,
                geometry: Some(super::super::catalogue_layout::CatalogueChatGeometry {
                    viewport: Vec2::new(1280.0, 720.0),
                    exposed_top: None,
                    collapsed_bottom: 704.0,
                }),
            })
            .insert_resource(InputMode::Menu(crate::MenuStack::direct(
                MenuKind::Provided {
                    route,
                    page: MenuPageId::ROOT,
                },
            )))
            .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
        synthetic_art(&mut app);
        synthetic_cursor(&mut app);
        let labels: Vec<_> = match route {
            MenuRoute::Magic => MagicCategory::ALL.iter().map(|c| c.label()).collect(),
            _ => AbilityCategory::ALL.iter().map(|c| c.label()).collect(),
        };
        let rows: Vec<_> = labels
            .iter()
            .enumerate()
            .map(|(i, label)| MenuProviderRow {
                id: MenuRowId(100 + i as u64),
                label: (*label).into(),
                help: String::new(),
                enabled: i != 1,
                action: MenuRowAction::OpenPage(MenuPageId(1)),
            })
            .collect();
        let owner = MenuProviderId("shared-categories");
        {
            let mut providers = app.world_mut().resource_mut::<MenuProviders>();
            providers.register(route, owner).unwrap();
            providers
                .publish(
                    route,
                    owner,
                    MenuPageId::ROOT,
                    MenuVerticalPolicy::Wrap,
                    "Categories".into(),
                    rows.clone(),
                )
                .unwrap();
            providers
                .publish(
                    route,
                    owner,
                    MenuPageId(1),
                    MenuVerticalPolicy::Wrap,
                    "Content".into(),
                    vec![],
                )
                .unwrap();
        }
        {
            let mut models = app.world_mut().resource_mut::<CatalogueModels>();
            let pages = match route {
                MenuRoute::Magic => &mut models.magic,
                _ => &mut models.abilities,
            };
            pages.insert(
                MenuPageId::ROOT,
                CataloguePage::new(CataloguePhase::Categories),
            );
            let mut retained = CataloguePage::new(CataloguePhase::Browse);
            retained.retain_categories = true;
            retained.icons = Some(BTreeMap::new());
            pages.insert(MenuPageId(1), retained);
        }
        for retained in [false, true, false] {
            {
                let mut mode = app.world_mut().resource_mut::<InputMode>();
                let InputMode::Menu(stack) = &mut *mode else {
                    panic!("menu")
                };
                if retained {
                    stack.push(MenuKind::Provided {
                        route,
                        page: MenuPageId(1),
                    });
                } else if stack.levels.len() > 1 {
                    assert!(stack.pop());
                }
                stack.levels[0].cursor = 2;
            }
            app.update();
            let world = app.world_mut();
            let list = world.query::<&MenuList>().single(world).unwrap();
            assert_eq!(
                list.rows
                    .iter()
                    .map(|r| r.label.as_str())
                    .collect::<Vec<_>>(),
                labels
            );
            assert_eq!(list.cursor, Some(2));
            assert_eq!(list.focused, !retained);
            assert!(!list.rows[1].enabled);
            let hits: Vec<_> = world.query::<&Row>().iter(world).collect();
            assert_eq!(hits.len(), rows.len());
            for hit in hits {
                assert_eq!(hit.selection.projection.route, route);
                assert_eq!(hit.selection.projection.page, MenuPageId::ROOT);
                assert_eq!(hit.selection.row, rows[hit.slot].id);
                assert_eq!(hit.inactive, retained);
            }
            assert!(world.query::<&Text>().iter(world).any(|t| t.0
                == if route == MenuRoute::Magic {
                    "Magic Spells"
                } else {
                    "Abilities"
                }));
            if !retained {
                assert!(world
                    .query::<&CataloguePanelRequest>()
                    .single(world)
                    .unwrap()
                    .required_quads
                    .is_empty());
            }
        }
        app.world_mut().resource_mut::<UiElementDatRoot>().0 = None;
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&Surface>().iter(world).count(), 0);
        assert_eq!(world.query::<&MenuList>().iter(world).count(), 0);
        assert_eq!(world.query::<&Row>().iter(world).count(), 0);
    }
}

#[test]
fn manual_pick_color_overrides_selected_and_dim_without_changing_ordinary_status_colors() {
    assert_eq!(MANUAL_MOVING_TEXT_ARGB, 0x80804020);
    for selected in [false, true] {
        for dim in [false, true] {
            assert_eq!(
                spell_row_color(selected, dim, true),
                Color::srgb_u8(255, 128, 64)
            );
            assert_eq!(
                spell_row_color(selected, dim, false),
                row_color(selected, dim)
            );
        }
    }
}
#[test]
fn prepared_rows_track_real_hover_updates_without_activation_and_keep_selection_validation() {
    use super::super::menu_navigation::{
        MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction, MenuRowId,
        MenuSelectionError, MenuVerticalPolicy,
    };
    use bevy::picking::backend::HitData;
    use bevy::picking::hover::{update_is_hovered, HoverMap};
    use bevy::picking::pointer::PointerId;
    let route = MenuRoute::Magic;
    let page = MagicCategory::White.page();
    let owner = MenuProviderId("prepared-hover-test");
    let mut providers = MenuProviders::default();
    providers.register(route, owner).unwrap();
    let content = || {
        vec![
            MenuProviderRow {
                id: MenuRowId(10),
                label: "First".into(),
                help: String::new(),
                enabled: true,
                action: MenuRowAction::ReadOnly,
            },
            MenuProviderRow {
                id: MenuRowId(20),
                label: "Unavailable".into(),
                help: String::new(),
                enabled: false,
                action: MenuRowAction::ReadOnly,
            },
            MenuProviderRow {
                id: MenuRowId(30),
                label: "Last".into(),
                help: String::new(),
                enabled: true,
                action: MenuRowAction::ReadOnly,
            },
        ]
    };
    let key = providers
        .publish(
            route,
            owner,
            page,
            MenuVerticalPolicy::Wrap,
            "Magic List".into(),
            content(),
        )
        .unwrap();
    let mut app = App::new();
    app.insert_resource(providers)
        .insert_resource(InputMode::Menu(crate::MenuStack::direct(
            MenuKind::Provided { route, page },
        )))
        .init_resource::<HoverMap>()
        .add_message::<PointerPress>()
        .add_message::<MenuProviderHovered>()
        .add_message::<MenuRowActivated>()
        .add_message::<CatalogueSortRequested>()
        .add_systems(Update, (update_is_hovered, pointer_intents).chain());
    let spawn = |app: &mut App, slot, row, inactive| {
        app.world_mut()
            .spawn((
                Button,
                Row {
                    sort: false,
                    inactive,
                    slot,
                    selection: MenuRowSelection {
                        projection: key,
                        row: MenuRowId(row),
                    },
                },
            ))
            .id()
    };
    let first = spawn(&mut app, 0, 10, false);
    let disabled = spawn(&mut app, 1, 20, false);
    let last = spawn(&mut app, 2, 30, false);
    let inactive = spawn(&mut app, 0, 10, true);
    let descendant = app.world_mut().spawn(ChildOf(last)).id();
    let hover = |app: &mut App, target: Entity| {
        let mut hits = bevy::ecs::entity::EntityHashMap::default();
        hits.insert(target, HitData::new(Entity::PLACEHOLDER, 0.0, None, None));
        app.world_mut()
            .resource_mut::<HoverMap>()
            .insert(PointerId::Mouse, hits);
        app.update();
        app.world_mut()
            .resource_mut::<Messages<MenuProviderHovered>>()
            .drain()
            .map(|event| event.0)
            .collect::<Vec<_>>()
    };
    let events = hover(&mut app, descendant);
    assert_eq!(
        events,
        [MenuRowSelection {
            projection: key,
            row: MenuRowId(30)
        }]
    );
    assert_eq!(app.world().get::<Hovered>(last), Some(&Hovered(true)));
    assert_eq!(
        app.world()
            .resource::<MenuProviders>()
            .resolve(events[0])
            .unwrap()
            .id,
        MenuRowId(30)
    );
    let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
        panic!("menu owner");
    };
    assert_eq!(
        stack.current().unwrap().cursor,
        0,
        "only the provider input owner writes the cursor"
    );
    assert!(
        hover(&mut app, descendant).is_empty(),
        "unchanged hover does not repeat the intent"
    );
    let events = hover(&mut app, disabled);
    assert_eq!(
        events,
        [MenuRowSelection {
            projection: key,
            row: MenuRowId(20)
        }]
    );
    assert_eq!(
        app.world().resource::<MenuProviders>().resolve(events[0]),
        Err(MenuSelectionError::DisabledRow)
    );
    assert!(hover(&mut app, inactive).is_empty());
    let events = hover(&mut app, first);
    assert_eq!(
        events,
        [MenuRowSelection {
            projection: key,
            row: MenuRowId(10)
        }]
    );
    app.world_mut()
        .resource_mut::<MenuProviders>()
        .clear_page(route, page);
    let replacement = app
        .world_mut()
        .resource_mut::<MenuProviders>()
        .publish(
            route,
            owner,
            page,
            MenuVerticalPolicy::Wrap,
            "Magic List".into(),
            content(),
        )
        .unwrap();
    assert_ne!(key, replacement);
    let events = hover(&mut app, descendant);
    assert_eq!(
        events,
        [MenuRowSelection {
            projection: key,
            row: MenuRowId(30)
        }]
    );
    assert_eq!(
        app.world().resource::<MenuProviders>().resolve(events[0]),
        Err(MenuSelectionError::StaleProjection)
    );
    *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
    assert!(hover(&mut app, first).is_empty());
    app.world_mut().entity_mut(first).despawn();
    app.world_mut().entity_mut(last).despawn();
    assert!(hover(&mut app, disabled).is_empty());
    assert!(app
        .world()
        .resource::<Messages<MenuRowActivated>>()
        .is_empty());
    assert!(app
        .world()
        .resource::<Messages<CatalogueSortRequested>>()
        .is_empty());
}

#[test]
fn options_press_emits_one_qualified_request_and_inactive_list_press_is_inert() {
    use super::super::menu_navigation::{
        MenuProviderId, MenuProviders, MenuRowId, MenuVerticalPolicy,
    };
    use bevy::camera::NormalizedRenderTarget;
    use bevy::picking::backend::HitData;
    use bevy::picking::events::Pointer;
    use bevy::picking::pointer::{Location, PointerButton, PointerId};
    let mut providers = MenuProviders::default();
    let owner = MenuProviderId("catalogue-pointer-test");
    providers.register(MenuRoute::Magic, owner).unwrap();
    let key = providers
        .publish(
            MenuRoute::Magic,
            owner,
            MagicCategory::White.page(),
            MenuVerticalPolicy::Wrap,
            "Magic List".into(),
            vec![],
        )
        .unwrap();
    let mut app = App::new();
    app.insert_resource(InputMode::Menu(crate::MenuStack::direct(
        MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MagicCategory::White.page(),
        },
    )))
    .add_message::<PointerPress>()
    .add_message::<MenuProviderHovered>()
    .add_message::<MenuRowActivated>()
    .add_message::<CatalogueSortRequested>()
    .add_systems(Update, pointer_intents);
    let selection = MenuRowSelection {
        projection: key,
        row: MenuRowId(0),
    };
    let active = app
        .world_mut()
        .spawn(Row {
            sort: true,
            inactive: false,
            slot: 0,
            selection,
        })
        .id();
    let inactive = app
        .world_mut()
        .spawn(Row {
            sort: false,
            inactive: true,
            slot: 0,
            selection,
        })
        .id();
    let press = |entity| PointerPress {
        entity,
        pointer: Pointer::new(
            PointerId::Mouse,
            Location {
                target: NormalizedRenderTarget::None {
                    width: 1280,
                    height: 720,
                },
                position: Vec2::ZERO,
            },
        ),
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
        count: 1,
    };
    app.world_mut()
        .resource_mut::<Messages<PointerPress>>()
        .write(press(active));
    app.world_mut()
        .resource_mut::<Messages<PointerPress>>()
        .write(press(inactive));
    app.world_mut().run_schedule(Update);
    assert_eq!(
        app.world()
            .resource::<Messages<CatalogueSortRequested>>()
            .len(),
        1
    );
    assert!(app
        .world()
        .resource::<Messages<MenuRowActivated>>()
        .is_empty());
    app.world_mut().run_schedule(Update);
    assert_eq!(
        app.world()
            .resource::<Messages<CatalogueSortRequested>>()
            .len(),
        1
    );
    let requests = app.world().resource::<Messages<CatalogueSortRequested>>();
    let mut cursor = bevy::ecs::message::MessageCursor::default();
    let event = cursor.read(requests).next().unwrap();
    assert_eq!(event.projection, key);
    assert!(!event.cancel);
}
#[test]
fn root_categories_are_complete_and_not_numeric_metadata_order() {
    assert_eq!(
        MagicCategory::ALL.map(MagicCategory::discriminator),
        [1, 2, 5, 4, 3, 6, 7, 8]
    );
    assert_eq!(
        AbilityCategory::ALL.map(AbilityCategory::label),
        [
            "Job Traits",
            "Job Abil.",
            "Weapon Skl.",
            "Ranged Atk.",
            "Mount",
            "Pet Command"
        ]
    );
    assert_eq!(row_color(true, true), selected_color());
    assert_ne!(row_color(false, true), row_color(false, false));
}
#[test]
fn selectable_presenters_do_not_imply_cursor_or_chat_readiness() {
    let mut app = App::new();
    app.init_resource::<Time>()
        .insert_resource(super::super::HudCursorArt::ClientDat);
    app.add_plugins(MagicMenuPresentationPlugin);
    app.update();
    let available = app.world().resource::<CataloguePresentationAvailable>();
    assert!(available.magic && !available.abilities);
    assert!(!app.world().resource::<CatalogueCursorReady>().0);
    assert!(app
        .world()
        .resource::<CatalogueChatAnchor>()
        .geometry
        .is_none());
}
#[test]
fn empty_surface_tracks_completed_anchor_and_self_panel_without_reserving_chat() {
    use super::super::menu_navigation::{
        MenuNavigationPlugin, MenuProviderId, MenuProviders, MenuVerticalPolicy,
        ProviderMenuInputAvailable,
    };
    let mut app = App::new();
    synthetic_art(&mut app);
    app.add_systems(Startup, super::super::party_frame::spawn_party_frames);
    app.add_plugins(MenuNavigationPlugin)
        .init_resource::<CatalogueModels>()
        .init_resource::<CursorArt>()
        .insert_resource(CatalogueCursorReady(true))
        .insert_resource(ProviderMenuInputAvailable)
        .insert_resource(CatalogueChatAnchor {
            revision: 1,
            geometry: Some(super::super::catalogue_layout::CatalogueChatGeometry {
                viewport: Vec2::new(1280.0, 720.0),
                exposed_top: None,
                collapsed_bottom: 704.0,
            }),
        })
        .insert_resource(InputMode::Menu(crate::MenuStack::direct(
            MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page(),
            },
        )))
        .add_systems(Update, paint.after(MenuNavigationSet::Presentation));
    {
        let mut providers = app.world_mut().resource_mut::<MenuProviders>();
        let owner = MenuProviderId("surface-test");
        providers.register(MenuRoute::Magic, owner).unwrap();
        providers
            .publish(
                MenuRoute::Magic,
                owner,
                MagicCategory::White.page(),
                MenuVerticalPolicy::Wrap,
                "Magic List".into(),
                vec![],
            )
            .unwrap();
    }
    app.world_mut()
        .resource_mut::<CatalogueModels>()
        .magic
        .insert(
            MagicCategory::White.page(),
            CataloguePage {
                empty: "No spells learned.".into(),
                icons: Some(BTreeMap::new()),
                counters: vec![CatalogueCounter::Magic {
                    cost: Some(0),
                    next: Some(0),
                }],
                ..CataloguePage::new(CataloguePhase::Browse)
            },
        );
    app.update();
    let solo = {
        let world = app.world_mut();
        let mut roots = world.query::<(Entity, &super::super::party_frame::PartyFrameRoot)>();
        roots
            .iter(world)
            .find(|(_, root)| root.party_no == 0)
            .unwrap()
            .0
    };
    app.world_mut().entity_mut(solo).insert((
        ComputedNode {
            size: Vec2::new(112.0, 32.0),
            ..default()
        },
        UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
            1208.0, 688.0,
        ))),
        InheritedVisibility::VISIBLE,
    ));
    app.update();
    let first = {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &Surface)>();
        let (entity, surface) = q.single(world).unwrap();
        assert_eq!(
            surface.self_top,
            Some(672.0 - style::space::TITLE_PROTRUSION.pt())
        );
        entity
    };
    {
        let world = app.world_mut();
        let mut q = world.query_filtered::<(
            &Node,
            Option<&super::super::layout::HudPlace>,
            Option<&super::super::menu::MainMenu>,
        ), With<CataloguePanel>>();
        assert!(q.iter(world).any(|(node, column, menu)| node.height
            == style::Length::points(CATALOGUE_HEIGHT).val()
            && node.margin.top == pt(504.0)
            && column.is_none()
            && menu.is_none()));
    }
    app.world_mut()
        .get_mut::<ComputedNode>(solo)
        .unwrap()
        .size
        .y = 48.0;
    app.update();
    {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &Surface)>();
        let (entity, surface) = q.single(world).unwrap();
        assert_ne!(entity, first);
        assert_eq!(
            surface.self_top,
            Some(664.0 - style::space::TITLE_PROTRUSION.pt())
        );
    }
    let expected = 664.0 - style::space::TITLE_PROTRUSION.pt();
    let pane_top = expected - COUNTER_PANE_HEIGHT - 2.0;
    let assert_counter = |app: &mut App, top: Option<f32>| {
        let world = app.world_mut();
        let mut surfaces = world.query::<&Surface>();
        assert_eq!(surfaces.single(world).unwrap().self_top, top);
        let mut counters = world.query_filtered::<&Node, With<CataloguePanel>>();
        let matches = counters
            .iter(world)
            .filter(|node| {
                node.height == style::Length::points(COUNTER_PANE_HEIGHT).val()
                    && node.width == style::Length::points(COUNTER_PANE_WIDTH).val()
            })
            .collect::<Vec<_>>();
        assert_eq!(matches.len(), usize::from(top.is_some()));
        if top.is_some() {
            assert_eq!(matches[0].margin.top, pt(pane_top));
        }
    };
    app.world_mut().entity_mut(solo).insert((
        ComputedNode {
            size: Vec2::new(224.0, 96.0),
            inverse_scale_factor: 0.5,
            ..default()
        },
        UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
            2416.0, 1376.0,
        ))),
    ));
    app.update();
    assert_counter(&mut app, Some(expected));
    let others = {
        let world = app.world_mut();
        let mut roots = world.query::<(Entity, &super::super::party_frame::PartyFrameRoot)>();
        roots
            .iter(world)
            .filter_map(|(entity, root)| (root.party_no != 0).then_some(entity))
            .collect::<Vec<_>>()
    };
    for entity in &others {
        app.world_mut().entity_mut(*entity).insert((
            Node::default(),
            ComputedNode {
                size: Vec2::new(112.0, 32.0),
                ..default()
            },
            UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
                1208.0, 400.0,
            ))),
            Visibility::Inherited,
            InheritedVisibility::VISIBLE,
        ));
    }
    app.world_mut().entity_mut(solo).insert(Visibility::Hidden);
    app.update();
    assert_counter(&mut app, None);
    app.world_mut()
        .entity_mut(solo)
        .insert((Visibility::Inherited, InheritedVisibility::default()));
    app.update();
    assert_counter(&mut app, None);
    app.world_mut()
        .entity_mut(solo)
        .insert(InheritedVisibility::VISIBLE);
    app.update();
    assert_counter(&mut app, Some(expected));
    let duplicate = app
        .world_mut()
        .spawn((
            super::super::party_frame::PartyFrameRoot { party_no: 0 },
            Node::default(),
            ComputedNode {
                size: Vec2::new(112.0, 32.0),
                ..default()
            },
            UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
                1208.0, 688.0,
            ))),
            Visibility::Inherited,
            InheritedVisibility::VISIBLE,
        ))
        .id();
    app.update();
    assert_counter(&mut app, None);
    app.world_mut().entity_mut(duplicate).despawn();
    app.world_mut()
        .entity_mut(solo)
        .remove::<super::super::party_frame::PartyFrameRoot>();
    app.update();
    assert_counter(&mut app, None);
    app.world_mut()
        .entity_mut(solo)
        .insert(super::super::party_frame::PartyFrameRoot { party_no: 0 });
    app.update();
    assert_counter(&mut app, Some(expected));
    app.world_mut().get_mut::<Node>(solo).unwrap().display = Display::None;
    app.update();
    assert_counter(&mut app, None);
    app.world_mut().get_mut::<Node>(solo).unwrap().display = Display::Flex;
    app.update();
    assert_counter(&mut app, Some(expected));
    for entity in others {
        assert!(app.world().get_entity(entity).is_ok());
        assert_eq!(
            app.world().get::<ComputedNode>(entity).unwrap().size(),
            Vec2::new(112.0, 32.0)
        );
        assert_eq!(
            app.world()
                .get::<UiGlobalTransform>(entity)
                .unwrap()
                .translation
                .y,
            400.0
        );
        assert_eq!(
            app.world().get::<Visibility>(entity),
            Some(&Visibility::Inherited)
        );
    }
    app.world_mut()
        .resource_mut::<CatalogueChatAnchor>()
        .geometry = None;
    app.update();
    {
        let world = app.world_mut();
        let mut query = world.query::<&Surface>();
        assert_eq!(query.iter(world).count(), 0);
    }
    assert!(app.world().get_entity(solo).is_ok());
}
#[test]
fn self_window_anchor_rejects_unsettled_or_nonfinite_completed_geometry() {
    let node = Node::default();
    let transform = UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
        2416.0, 1376.0,
    )));
    for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let computed = ComputedNode {
            size: Vec2::new(224.0, 64.0),
            inverse_scale_factor: scale,
            ..default()
        };
        assert!(self_window_top(
            &node,
            &computed,
            &transform,
            &Visibility::Inherited,
            &InheritedVisibility::VISIBLE
        )
        .is_none());
    }
    for height in [0.0, f32::NAN, f32::INFINITY] {
        let computed = ComputedNode {
            size: Vec2::new(224.0, height),
            inverse_scale_factor: 0.5,
            ..default()
        };
        assert!(self_window_top(
            &node,
            &computed,
            &transform,
            &Visibility::Inherited,
            &InheritedVisibility::VISIBLE
        )
        .is_none());
    }
}
#[test]
fn counter_cells_fit_full_values_without_padding_or_overlapping_the_label() {
    for (label, value) in [
        ("MP Cost", "0"),
        ("MP Cost", "65535"),
        ("MP Cost", "--"),
        ("Next", "0:00"),
        ("Next", "1092:15"),
        ("Next", "71582788:15"),
        ("Next", "--:--"),
        ("TP", "4294967295"),
    ] {
        let font_size = counter_font_size(label, value);
        let label_width = crate::ui_font::text_width_px(label, COUNTER_FONT_SIZE);
        let value_width = COUNTER_CONTENT_WIDTH - label_width - COUNTER_CELL_GAP;
        assert!(crate::ui_font::text_width_px(label, font_size) <= label_width + 0.001);
        assert!(crate::ui_font::text_width_px(value, font_size) <= value_width + 0.001);
        assert!(font_size >= 10.0);
        assert!(!label.ends_with(' ') && !value.starts_with(' '));
    }
}
#[test]
fn counter_row_spawns_distinct_oblique_cells_with_a_right_aligned_value() {
    let mut app = App::new();
    app.add_systems(Startup, |mut commands: Commands| {
        commands
            .spawn(Node {
                width: pt(COUNTER_PANE_WIDTH),
                ..default()
            })
            .with_children(|panel| counter_row(panel, "Next", "71582788:15"));
    });
    app.update();
    let world = app.world_mut();
    let mut labels=world.query_filtered::<(&Text,&Node,Has<super::super::typography::CatalogueItalic>),With<CounterLabel>>();
    let (label, node, italic) = labels.single(world).unwrap();
    assert_eq!(label.0, "Next");
    assert_eq!(node.position_type, PositionType::Relative);
    assert!(italic);
    let mut values = world.query_filtered::<(
        &Text,
        &Node,
        &TextLayout,
        Has<super::super::typography::CatalogueItalic>,
        Has<super::super::menu_help_bar::MenuHelpCounter>,
    ), With<CounterValue>>();
    let (value, node, layout, italic, help_writer) = values.single(world).unwrap();
    assert_eq!(value.0, "71582788:15");
    assert_eq!(layout.justify, Justify::Right);
    assert!(italic && !help_writer);
    assert_eq!(node.position_type, PositionType::Relative);
    assert_eq!(node.overflow, Overflow::default());
    let value_entity = {
        let mut entities = world.query_filtered::<Entity, With<CounterValue>>();
        entities.single(world).unwrap()
    };
    let parent = world.get::<ChildOf>(value_entity).unwrap().parent();
    let container = world.get::<Node>(parent).unwrap();
    assert_eq!(container.flex_grow, 1.0);
    assert_eq!(container.justify_content, JustifyContent::FlexEnd);
}

#[test]
fn owned_cursor_is_ready_without_installed_art_and_swaps_with_the_selection() {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<super::super::HudCursorArt>();
    app.add_plugins(MagicMenuPresentationPlugin);
    app.update();
    assert!(app.world().resource::<CatalogueCursorReady>().0);
    let art = app.world().resource::<CursorArt>();
    assert!(art.frames.is_none(), "owned loads no retail frames");
    let epoch = art.epoch;
    *app.world_mut().resource_mut::<super::super::HudCursorArt>() =
        super::super::HudCursorArt::ClientDat;
    app.update();
    assert!(!app.world().resource::<CatalogueCursorReady>().0);
    assert!(app.world().resource::<CursorArt>().epoch > epoch);
}
