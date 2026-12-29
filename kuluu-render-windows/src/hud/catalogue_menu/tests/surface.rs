use super::*;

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
    app.insert_resource(super::super::super::HudCursorArt::Owned);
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
    app.insert_resource(super::super::super::HudCursorArt::ClientDat);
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
    use super::super::super::menu_navigation::{
        MenuNavigationPlugin, MenuProviderId, MenuProviderRow, MenuProviders, MenuRowAction,
        MenuRowId, MenuVerticalPolicy,
    };
    for route in [MenuRoute::Magic, MenuRoute::Abilities] {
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
                    route,
                    page: MenuPageId::ROOT,
                }),
            ))
            .init_resource::<CatalogueWindow>()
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
                note: None,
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
    use super::super::super::menu_navigation::{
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
                note: None,
                id: MenuRowId(10),
                label: "First".into(),
                help: String::new(),
                enabled: true,
                action: MenuRowAction::ReadOnly,
            },
            MenuProviderRow {
                note: None,
                id: MenuRowId(20),
                label: "Unavailable".into(),
                help: String::new(),
                enabled: false,
                action: MenuRowAction::ReadOnly,
            },
            MenuProviderRow {
                note: None,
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
        .insert_resource(InputMode::Menu(
            kuluu_render_ui::input_mode::MenuStack::direct(MenuKind::Provided { route, page }),
        ))
        .init_resource::<HoverMap>()
        .add_message::<PointerPress>()
        .add_message::<MenuProviderHovered>()
        .add_message::<MenuRowActivated>()
        .add_message::<CatalogueSortRequested>()
        .add_message::<bevy::picking::pointer::PointerInput>()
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
        crate::hud::list_hover::test_pointer::move_mouse(app);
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
    use super::super::super::menu_navigation::{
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
    app.insert_resource(InputMode::Menu(
        kuluu_render_ui::input_mode::MenuStack::direct(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MagicCategory::White.page(),
        }),
    ))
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
    assert_eq!(row_color(true, true), style::theme::CURSOR_ROW_TEXT);
    assert_ne!(row_color(false, true), row_color(false, false));
}
#[test]
fn selectable_presenters_do_not_imply_cursor_or_chat_readiness() {
    let mut app = App::new();
    app.init_resource::<Time>()
        .insert_resource(super::super::super::HudCursorArt::ClientDat);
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
    use super::super::super::menu_navigation::{
        MenuNavigationPlugin, MenuProviderId, MenuProviders, MenuVerticalPolicy,
        ProviderMenuInputAvailable,
    };
    let mut app = App::new();
    synthetic_art(&mut app);
    app.add_systems(
        Startup,
        super::super::super::party_frame::spawn_party_frames,
    );
    app.add_plugins(MenuNavigationPlugin)
        .init_resource::<CatalogueModels>()
        .init_resource::<CursorArt>()
        .insert_resource(CatalogueCursorReady(true))
        .insert_resource(ProviderMenuInputAvailable)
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
        let mut roots =
            world.query::<(Entity, &super::super::super::party_frame::PartyFrameRoot)>();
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
            Option<&super::super::super::layout::HudPlace>,
            Option<&super::super::super::menu::MainMenu>,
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
        let (global, local) = style::command_menu_layer();
        assert_eq!(world.get::<GlobalZIndex>(entity), Some(&global));
        assert_eq!(world.get::<ZIndex>(entity), Some(&local));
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
        let mut roots =
            world.query::<(Entity, &super::super::super::party_frame::PartyFrameRoot)>();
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
            super::super::super::party_frame::PartyFrameRoot { party_no: 0 },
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
        .remove::<super::super::super::party_frame::PartyFrameRoot>();
    app.update();
    assert_counter(&mut app, None);
    app.world_mut()
        .entity_mut(solo)
        .insert(super::super::super::party_frame::PartyFrameRoot { party_no: 0 });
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
        let label_width = kuluu_render_ui::ui_font::text_width_px(label, COUNTER_FONT_SIZE);
        let value_width = COUNTER_CONTENT_WIDTH - label_width - COUNTER_CELL_GAP;
        assert!(kuluu_render_ui::ui_font::text_width_px(label, font_size) <= label_width + 0.001);
        assert!(kuluu_render_ui::ui_font::text_width_px(value, font_size) <= value_width + 0.001);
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
    let mut labels = world.query_filtered::<(
        &Text,
        &Node,
        Has<super::super::super::typography::CatalogueItalic>,
    ), With<CounterLabel>>();
    let (label, node, italic) = labels.single(world).unwrap();
    assert_eq!(label.0, "Next");
    assert_eq!(node.position_type, PositionType::Relative);
    assert!(italic);
    let mut values = world.query_filtered::<(
        &Text,
        &Node,
        &TextLayout,
        Has<super::super::super::typography::CatalogueItalic>,
        Has<super::super::super::menu_help_bar::MenuHelpCounter>,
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
        .init_resource::<super::super::super::HudCursorArt>();
    app.add_plugins(MagicMenuPresentationPlugin);
    app.update();
    assert!(app.world().resource::<CatalogueCursorReady>().0);
    let art = app.world().resource::<CursorArt>();
    assert!(art.frames.is_none(), "owned loads no retail frames");
    let epoch = art.epoch;
    *app.world_mut()
        .resource_mut::<super::super::super::HudCursorArt>() =
        super::super::super::HudCursorArt::ClientDat;
    app.update();
    assert!(!app.world().resource::<CatalogueCursorReady>().0);
    assert!(app.world().resource::<CursorArt>().epoch > epoch);
}
#[test]
fn world_category_page_selects_the_world_options() {
    let list = MenuKind::Provided {
        route: MenuRoute::Abilities,
        page: AbilityCategory::Weapon.page(),
    };
    let opened_under = |page| {
        let mut stack = kuluu_render_ui::input_mode::MenuStack::direct(MenuKind::Provided {
            route: MenuRoute::Abilities,
            page,
        });
        stack.push(list);
        opened_from_world_categories(&stack, MenuRoute::Abilities)
    };
    assert!(opened_under(
        super::super::super::world_commands::ABILITY_CATEGORIES
    ));
    assert!(!opened_under(MenuPageId::ROOT));
}

#[test]
fn a_long_list_draws_the_shared_docked_scroll_bar() {
    use super::super::super::list_view;
    use super::super::super::menu_navigation::{
        MenuPresentation, MenuProjection, MenuProjectionGeneration, MenuProjectionKey,
        MenuProviderRow, MenuRowAction, MenuRowId, MenuVerticalPolicy,
    };
    let mut app = App::new();
    app.add_systems(Startup, |mut commands: Commands| {
        let projection = MenuProjection {
            key: MenuProjectionKey {
                route: MenuRoute::Magic,
                page: MagicCategory::White.page(),
                generation: MenuProjectionGeneration::new(1),
            },
            title: "Magic List".into(),
            rows: (0..LIST_PAGE_ROWS as u64 + 4)
                .map(|id| MenuProviderRow {
                    note: None,
                    id: MenuRowId(id),
                    label: format!("Spell {id}"),
                    help: String::new(),
                    enabled: true,
                    action: MenuRowAction::ReadOnly,
                })
                .collect(),
            vertical: MenuVerticalPolicy::Wrap,
            presentation: MenuPresentation::default(),
        };
        let resolved = super::super::art::ResolvedArt {
            icons: BTreeMap::new(),
            counter: None,
            list: None,
            list_style: None,
            counter_lines: Vec::new(),
            ordinary_rows: BTreeMap::new(),
        };
        commands.spawn(Node::default()).with_children(|panel| {
            spawn_list_body(
                panel,
                &resolved,
                &projection,
                &CataloguePage::new(CataloguePhase::Browse),
                0,
                0,
                &CursorArt::default(),
                &mut Vec::new(),
                &mut Vec::new(),
            );
        });
    });
    app.update();
    assert_eq!(
        list_view::drawn_bar_width(app.world_mut(), list_view::list_bar_colors().1),
        Some(list_view::scrollbar_track_width())
    );
}
