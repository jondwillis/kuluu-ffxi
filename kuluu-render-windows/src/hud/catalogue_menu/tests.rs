use super::*;
pub(crate) fn synthetic_art(
    app: &mut App,
) -> (
    Arc<DatRoot>,
    kuluu_render_ui::catalogue_art::CatalogueArtProviderToken,
) {
    synthetic_art_without(app, None)
}
fn synthetic_art_without(
    app: &mut App,
    omission: Option<kuluu_render_ui::catalogue_art::CatalogueArtKey>,
) -> (
    Arc<DatRoot>,
    kuluu_render_ui::catalogue_art::CatalogueArtProviderToken,
) {
    use ffxi_dat::ui_element::BlendFactor;
    use kuluu_render_ui::catalogue_art::{
        CatalogueArtKey, CatalogueArtPublication, CatalogueBody, CatalogueCaption,
    };
    use kuluu_render_ui::ui_element_atlas::{PreparedUiMaterial, PreparedUiQuad};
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
    for frame in [86, 87, 593] {
        entries.push((
            CatalogueArtKey::Icon(ffxi_dat::catalogue_icons::CatalogueIcon {
                family: ffxi_dat::catalogue_icons::CatalogueIconFamily::Magico2w,
                frame,
            }),
            Ok(element.clone()),
        ));
    }
    for ch in "0123456789:MP CostNex".chars() {
        let mut quad = element.parts()[0].prepared.clone();
        let frame = kuluu_render_ui::catalogue_art::CatalogueGlyph::from_char(ch)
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
            CatalogueArtKey::Glyph(
                kuluu_render_ui::catalogue_art::CatalogueGlyph::from_char(ch).unwrap(),
            ),
            Ok(glyph),
        ));
    }
    let ordinary_image = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::default());
    for character in ' '..='~' {
        let glyph =
            kuluu_render_ui::catalogue_art::CatalogueOrdinaryGlyph::from_char(character).unwrap();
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
            kuluu_render_ui::ui_element_atlas::PreparedUiSampling::ClampNearestMagLinearMin,
            kuluu_render_ui::byte_space_ui::ByteSpaceUiBlend::Additive,
            Some(kuluu_render_ui::byte_space_ui::ByteSpaceUiAlphaTest::GreaterZeroRoundedByte),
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
            blend: ffxi_dat::ui_element::UiQuadBlend::SourceAlphaOver,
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

mod art;
mod surface;

#[test]
fn a_page_step_moves_the_window_with_the_cursor_and_holds_it_at_the_ends() {
    let (route, page) = (MenuRoute::Magic, MagicCategory::Blue.page());
    let step = |forward| CataloguePageStep {
        route,
        page,
        forward,
    };
    let mut window = CatalogueWindow::default();
    let total = 30;
    assert_eq!(window.follow(route, page, 0, total), 0);
    window.page(step(true));
    assert_eq!(window.follow(route, page, 12, total), 12);
    window.page(step(true));
    assert_eq!(
        window.follow(route, page, 24, total),
        total - LIST_PAGE_ROWS
    );
    window.page(step(false));
    assert_eq!(window.follow(route, page, 12, total), 6);
    window.page(step(false));
    assert_eq!(window.follow(route, page, 0, total), 0);
}
