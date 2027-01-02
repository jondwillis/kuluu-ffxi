use super::*;

/// The return to Commands, the remembered row and the recast refusal the
/// reference showed (docs/mighty-strikes-menu-observations.json).
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
pub(super) fn canonical_an_ability_returns_to_commands_and_refuses_while_on_recast() {
    let (mut app, mut rx) = canonical_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .job_abilities_known = vec![18, 16];
    app.update();
    root(&mut app, "Abilities");
    press(&mut app, Key::Enter);
    press(&mut app, Key::ArrowDown);
    press(&mut app, Key::Enter);
    press(&mut app, Key::ArrowDown);
    let used = selection(&app).row;
    press(&mut app, Key::Enter);
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::SubTarget(_)
    ));
    press(&mut app, Key::Enter);
    assert!(matches!(
        rx.try_recv().unwrap(),
        AgentCommand::Action {
            kind: ActionKind::JobAbility { .. },
            ..
        }
    ));
    assert_eq!(kind(&app), Some(MenuKind::Root));

    let MenuRowAction::Domain(ability) = app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
        .unwrap()
        .rows
        .iter()
        .find(|row| row.id == used)
        .unwrap()
        .action
    else {
        panic!("an ability row")
    };
    let recast = ffxi_vocab::recast::ability_recast_id(ability.0 as u16).unwrap();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .ability_recasts = vec![(recast, kuluu_snapshot::recast_now_unix() + 60)];
    app.update();
    // Abilities reopens on Job Abil., and the list on the ability used.
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    assert_eq!(selection(&app).row, used);
    press(&mut app, Key::Enter);
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::Menu(_)
    ));
    assert_eq!(
        app.world()
            .resource::<SceneState>()
            .local_toasts
            .last()
            .unwrap()
            .text,
        ABILITY_RECAST_REFUSAL
    );
    assert!(rx.try_recv().is_err());
}

#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
pub(super) fn canonical_source_loss_stale_pointer_membership_and_provider_omission_are_qualified() {
    let (mut app, mut rx) = canonical_app();
    root(&mut app, "Magic");
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    press(&mut app, Key::ArrowDown);
    let stale = selection(&app);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .spells_known = vec![2];
    app.update();
    assert_eq!(selection(&app).row, MenuRowId(2));
    app.world_mut().resource_mut::<Probe>().pointer = Some(stale);
    app.update();
    assert!(rx.try_recv().is_err());
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::Menu(_)
    ));
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .spells_known_received = false;
    app.update();
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .root_ready(MenuRoute::Magic));
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Magic, MagicCategory::White.page())
        .unwrap()
        .rows
        .is_empty());
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .spells_known_received = true;
    app.update();
    root(&mut app, "Magic");
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    let before = selection(&app);
    let replacement =
        ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
    let source = std::sync::Arc::new(replacement);
    app.world_mut()
        .resource_mut::<kuluu_render::ui_element_atlas::UiElementDatRoot>()
        .0 = Some(source.clone());
    app.world_mut()
        .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
        .0 = Some(source);
    app.update();
    assert_ne!(selection(&app).projection, before.projection);
    app.world_mut()
        .resource_mut::<CataloguePresentationAvailable>()
        .magic = false;
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Magic, MenuPageId::ROOT)
        .is_none());
    assert!(rx.try_recv().is_err());
}
#[test]
pub(super) fn existing_sender_receipt_distinguishes_enqueue_and_channel_failure() {
    let mut scene = SceneState::default();
    scene.snapshot.self_char_id = Some(7);
    scene.snapshot.self_pos.pos.x = -432.0;
    scene.snapshot.entities = vec![super::super::sub_target_pick_tests::ent(
        7,
        kuluu_snapshot::EntityKind::Pc,
        0.0,
    )];
    let entities = scene.snapshot.entities.clone();
    let (tx, mut rx) = tokio::sync::mpsc::channel(1);
    let send = |scene: &mut SceneState, tx: &tokio::sync::mpsc::Sender<AgentCommand>| {
        dispatch_dynamic_menu_action(
            kuluu_render::hud::menu::DynamicMenuAction::CastSpell { spell_id: 1 },
            Some(7),
            kuluu_snapshot::Vec3::default(),
            &entities,
            tx,
            scene,
            None,
        )
    };
    assert_eq!(send(&mut scene, &tx), DynamicActionSubmission::Submitted);
    assert_eq!(send(&mut scene, &tx), DynamicActionSubmission::NotSubmitted);
    assert!(matches!(
        rx.try_recv().unwrap(),
        AgentCommand::Action {
            target_id: 7,
            kind: ActionKind::CastMagic {
                spell_id: 1,
                pos_x: 0.0,
                pos_y: 0.0,
                pos_z: 0.0,
            },
            ..
        }
    ));
    assert!(rx.try_recv().is_err());
    drop(rx);
    assert_eq!(send(&mut scene, &tx), DynamicActionSubmission::NotSubmitted);
}
#[test]
pub(super) fn shared_coordinator_clears_only_owned_stale_target_checkpoints() {
    for loss in 0..5 {
        let (mut app, mut rx) = catalogue_app(true, false, false);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = Stage::InZone;
            scene.snapshot.self_char_id = Some(7);
        }
        app.update();
        let key = {
            let mut providers = app.world_mut().resource_mut::<MenuProviders>();
            providers.register(MenuRoute::Magic, MAGIC).unwrap();
            providers
                .publish(
                    MenuRoute::Magic,
                    MAGIC,
                    MagicCategory::White.page(),
                    MenuVerticalPolicy::Wrap,
                    "Magic List".into(),
                    vec![row(
                        1,
                        "Cure",
                        "Help",
                        MenuRowAction::Domain(MenuActionId(1)),
                    )],
                )
                .unwrap()
        };
        let mut picker = kuluu_render::input_mode::SubTargetState::open(
            kuluu_render::input_mode::SubTargetAction::Spell(1),
            0,
            InputMode::World,
        );
        picker.provider_origin = Some(kuluu_render::input_mode::ProviderTargetOrigin {
            selection: MenuRowSelection {
                projection: key,
                row: MenuRowId(1),
            },
            self_id: 7,
            zone_generation: 0,
            confirm_to: Some(MenuStack::root()),
        });
        app.insert_resource(InputMode::SubTarget(picker.clone()));
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::SubTarget(_)
        ));
        match loss {
            0 => {
                app.world_mut()
                    .resource_mut::<MenuProviders>()
                    .clear_page(MenuRoute::Magic, MagicCategory::White.page());
            }
            1 => {
                app.world_mut()
                    .remove_resource::<ProviderMenuInputAvailable>();
            }
            2 => {
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .zone_generation += 1;
            }
            3 => {
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .self_char_id = Some(8);
            }
            _ => {
                app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Disconnected;
            }
        }
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(rx.try_recv().is_err());
        picker.provider_origin = None;
        app.insert_resource(InputMode::SubTarget(picker));
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::SubTarget(_)
        ));
    }
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with the qualified October catalogue, spell and command assets"]
pub(super) fn canonical_magic_focus_survives_real_keyboard_and_pointer_category_and_world_roundtrips(
) {
    use super::super::provider_menu::tests::{dispatch_app, enter};
    use kuluu_render::hud::menu::MenuRowActivated;
    use kuluu_render::hud::menu_navigation::MenuProviderHovered;
    let mut app = dispatch_app(MenuProviders::default(), MenuStack::root());
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    app.insert_resource(CommandTx(tx));
    app.add_plugins((MagicMenuPlugin, AbilityMenuPlugin))
        .add_message::<MenuRowActivated>()
        .add_message::<kuluu_render::hud::item_detail::InventorySortRequested>()
        .add_systems(
            Update,
            mouse_nav_dispatch_system
                .in_set(NativeProviderMenuSet::Dispatch)
                .after(text_input_system),
        );
    install_canonical_fixture(&mut app);
    let key = |app: &mut App, logical, physical| {
        enter(app, logical, physical);
        app.update();
    };
    root(&mut app, "Magic");
    key(&mut app, Key::Enter, KeyCode::Enter);
    key(&mut app, Key::Enter, KeyCode::Enter);
    key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    assert_eq!(selection(&app).row, MenuRowId(2));
    key(&mut app, Key::Escape, KeyCode::Escape);
    key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    key(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MagicCategory::Black.page()
        })
    );
    key(&mut app, Key::Escape, KeyCode::Escape);
    key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
    key(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(selection(&app).row, MenuRowId(2));
    for _ in 0..3 {
        key(&mut app, Key::Escape, KeyCode::Escape);
    }
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
    root(&mut app, "Magic");
    key(&mut app, Key::Enter, KeyCode::Enter);
    let white = selection(&app);
    app.world_mut()
        .resource_mut::<Messages<MenuRowActivated>>()
        .write(MenuRowActivated {
            slot: 0,
            provider: Some(white),
        });
    app.update();
    assert_eq!(selection(&app).row, MenuRowId(2));
    let first = {
        let providers = app.world().resource::<MenuProviders>();
        let page = providers
            .projection(MenuRoute::Magic, MagicCategory::White.page())
            .unwrap();
        MenuRowSelection {
            projection: page.key,
            row: MenuRowId(1),
        }
    };
    app.world_mut()
        .resource_mut::<Messages<MenuProviderHovered>>()
        .write(MenuProviderHovered(first));
    app.update();
    assert_eq!(selection(&app).row, MenuRowId(1));
    key(&mut app, Key::Escape, KeyCode::Escape);
    let white = selection(&app);
    app.world_mut()
        .resource_mut::<Messages<MenuRowActivated>>()
        .write(MenuRowActivated {
            slot: 0,
            provider: Some(white),
        });
    app.update();
    assert_eq!(selection(&app).row, MenuRowId(1));
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with the qualified October catalogue, spell and command assets"]
pub(super) fn missing_ability_source_preserves_magic_memory_and_active_stable_focus() {
    let (mut app, mut rx) = catalogue_app(true, true, true);
    install_canonical_fixture_sources(&mut app, true, false);
    assert!(!app.world().contains_resource::<OriginalCommandText>());
    root(&mut app, "Magic");
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    press(&mut app, Key::ArrowDown);
    let focused = selection(&app);
    assert_eq!(focused.row, MenuRowId(2));
    app.update();
    assert_eq!(
        app.world().resource::<CatalogueCategoryMemory>().focus,
        Some(focused)
    );
    assert_eq!(
        app.world()
            .resource::<CatalogueCategoryMemory>()
            .magic
            .get(&MagicCategory::White.page()),
        Some(&MenuRowId(2))
    );
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .spells_known = vec![2];
    app.update();
    assert_eq!(selection(&app).row, MenuRowId(2));
    assert_ne!(selection(&app).projection, focused.projection);
    assert_eq!(
        app.world().resource::<CatalogueCategoryMemory>().focus,
        Some(selection(&app))
    );
    let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
        panic!("Magic menu closed");
    };
    assert_eq!(stack.current().unwrap().cursor, 0);
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Abilities, MenuPageId::ROOT)
        .is_none());
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with the qualified October catalogue, spell and command assets"]
pub(super) fn canonical_magic_focus_prunes_removed_members_and_clears_on_qualification_and_source_loss(
) {
    let (mut app, mut rx) = canonical_app();
    root(&mut app, "Magic");
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    press(&mut app, Key::ArrowDown);
    assert_eq!(selection(&app).row, MenuRowId(2));
    press(&mut app, Key::Escape);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .spells_known = vec![1];
    app.update();
    assert!(!app
        .world()
        .resource::<CatalogueCategoryMemory>()
        .magic
        .contains_key(&MagicCategory::White.page()));
    press(&mut app, Key::Enter);
    assert_eq!(selection(&app).row, MenuRowId(1));
    press(&mut app, Key::Escape);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .spells_known_received = false;
    app.update();
    assert!(app
        .world()
        .resource::<CatalogueCategoryMemory>()
        .magic
        .is_empty());
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .spells_known_received = true;
    app.update();
    root(&mut app, "Magic");
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    press(&mut app, Key::Escape);
    assert!(!app
        .world()
        .resource::<CatalogueCategoryMemory>()
        .magic
        .is_empty());
    let root = ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").unwrap())
        .unwrap()
        .with_overlays(Vec::new());
    let source = std::sync::Arc::new(root);
    app.world_mut()
        .resource_mut::<kuluu_render::ui_element_atlas::UiElementDatRoot>()
        .0 = Some(source.clone());
    app.world_mut()
        .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
        .0 = Some(source);
    app.update();
    assert!(app
        .world()
        .resource::<CatalogueCategoryMemory>()
        .magic
        .is_empty());
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
pub(super) fn canonical_real_keyboard_and_mouse_dispatch_do_not_reuse_catalogue_confirmation() {
    use super::super::provider_menu::tests::{dispatch_app, enter};
    use kuluu_render::hud::menu::MenuRowActivated;
    let mut app = dispatch_app(MenuProviders::default(), MenuStack::root());
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    app.insert_resource(CommandTx(tx));
    app.add_plugins((MagicMenuPlugin, AbilityMenuPlugin))
        .add_message::<MenuRowActivated>()
        .add_message::<kuluu_render::hud::item_detail::InventorySortRequested>()
        .add_systems(
            Update,
            mouse_nav_dispatch_system
                .in_set(NativeProviderMenuSet::Dispatch)
                .after(text_input_system),
        );
    install_canonical_fixture(&mut app);
    root(&mut app, "Magic");
    enter(&mut app, Key::Enter, KeyCode::Enter);
    app.update();
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MenuPageId::ROOT
        })
    );
    assert!(rx.try_recv().is_err());
    let category_press = selection(&app);
    enter(&mut app, Key::Enter, KeyCode::Enter);
    app.world_mut()
        .resource_mut::<Messages<MenuRowActivated>>()
        .write(MenuRowActivated {
            slot: 0,
            provider: Some(category_press),
        });
    app.update();
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MagicCategory::White.page()
        })
    );
    assert!(rx.try_recv().is_err());
    let stale = selection(&app);
    let old_context = app.world().resource::<MagicState>().context.unwrap();
    let replacement = ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").unwrap())
        .unwrap()
        .with_overlays(Vec::new());
    let source = std::sync::Arc::new(replacement);
    app.world_mut()
        .resource_mut::<kuluu_render::ui_element_atlas::UiElementDatRoot>()
        .0 = Some(source.clone());
    app.world_mut()
        .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
        .0 = Some(source);
    app.update();
    let new_context = app.world().resource::<MagicState>().context.unwrap();
    assert_ne!(old_context.text_generation, new_context.text_generation);
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .resolve(stale)
        .is_err());
    app.world_mut()
        .resource_mut::<Messages<MenuRowActivated>>()
        .write(MenuRowActivated {
            slot: 0,
            provider: Some(stale),
        });
    app.update();
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MagicCategory::White.page()
        })
    );
    assert!(rx.try_recv().is_err());
    let selected = selection(&app);
    enter(&mut app, Key::Enter, KeyCode::Enter);
    app.world_mut()
        .resource_mut::<Messages<MenuRowActivated>>()
        .write(MenuRowActivated {
            slot: 0,
            provider: Some(selected),
        });
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::SubTarget(_)
    ));
    assert!(rx.try_recv().is_err());
    enter(&mut app, Key::Escape, KeyCode::Escape);
    app.update();
    assert_eq!(selection(&app).row, MenuRowId(1));
    assert!(app.world().resource::<Target>().id.is_none());
    assert!(rx.try_recv().is_err());
    app.world_mut().resource_mut::<Target>().id = Some(7);
    let selected = selection(&app);
    app.world_mut()
        .resource_mut::<Messages<MenuRowActivated>>()
        .write(MenuRowActivated {
            slot: 0,
            provider: Some(selected),
        });
    app.update();
    enter(&mut app, Key::Escape, KeyCode::Escape);
    app.update();
    assert_eq!(selection(&app).row, MenuRowId(1));
    assert_eq!(app.world().resource::<Target>().id, Some(7));
    assert!(rx.try_recv().is_err());
    enter(&mut app, Key::Enter, KeyCode::Enter);
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::SubTarget(_)
    ));
    assert!(rx.try_recv().is_err());
    enter(&mut app, Key::Enter, KeyCode::Enter);
    app.update();
    assert!(matches!(
        rx.try_recv().unwrap(),
        AgentCommand::Action {
            kind: ActionKind::CastMagic { spell_id: 1, .. },
            ..
        }
    ));
    assert!(rx.try_recv().is_err());
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MenuPageId::ROOT
        })
    );
}
#[test]
pub(super) fn group_constituents_can_omit_each_native_or_render_catalogue_independently() {
    use super::super::provider_menu::NativeCommandMenuPlugins;
    use bevy::app::PluginGroup;
    use kuluu_render::hud::catalogue_menu::{
        AbilityMenuPresentationPlugin, MagicMenuPresentationPlugin,
    };
    for omitted in 0..8 {
        let mut app = App::new();
        app.add_plugins((StatesPlugin, bevy::time::TimePlugin))
            .init_state::<AppPhase>()
            .init_resource::<InputMode>()
            .init_resource::<Assets<Image>>();
        let mut group = NativeCommandMenuPlugins.build();
        match omitted {
            0 => group = group.disable::<MagicMenuPlugin>(),
            1 => group = group.disable::<AbilityMenuPlugin>(),
            2 => group = group.disable::<MagicMenuPresentationPlugin>(),
            3 => group = group.disable::<AbilityMenuPresentationPlugin>(),
            4 => {
                group =
                    group.disable::<kuluu_render::hud::catalogue_menu::CatalogueAppearancePlugin>()
            }
            5 => group = group.disable::<kuluu_render::catalogue_art::CatalogueArtPlugin>(),
            7 => {
                group = group
                    .disable::<MagicMenuPlugin>()
                    .disable::<AbilityMenuPlugin>()
                    .disable::<MagicMenuPresentationPlugin>()
                    .disable::<AbilityMenuPresentationPlugin>();
            }
            _ => {
                group =
                    group.disable::<kuluu_render::catalogue_panel_gate::CataloguePanelGatePlugin>()
            }
        };
        app.add_plugins(group);
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        let without_catalogue = omitted == 7;
        assert_eq!(
            providers.owner(MenuRoute::Magic).is_some(),
            omitted != 0 && !without_catalogue
        );
        assert_eq!(
            providers.owner(MenuRoute::Abilities).is_some(),
            omitted != 1 && !without_catalogue
        );
        if without_catalogue {
            // The other menus keep their owners when the catalogue menu is absent.
            let owned: Vec<_> = MenuRoute::ALL
                .into_iter()
                .filter(|route| providers.owner(*route).is_some())
                .collect();
            assert!(!owned.is_empty(), "{owned:?}");
        }
        let available = app.world().resource::<CataloguePresentationAvailable>();
        assert_eq!(available.magic, omitted != 2 && !without_catalogue);
        assert_eq!(available.abilities, omitted != 3 && !without_catalogue);
        assert!(providers
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .is_none());
        assert!(providers
            .projection(MenuRoute::Abilities, MenuPageId::ROOT)
            .is_none());
    }
}
#[test]
pub(super) fn sampled_next_requires_current_actor_zone_and_source_without_a_second_clock() {
    let mut snapshot = SceneSnapshot {
        stage: Stage::InZone,
        self_char_id: Some(7),
        zone_id: Some(231),
        ..default()
    };
    assert_eq!(spell_next(&snapshot, 1), None);
    snapshot.spell_recasts = Some(kuluu_snapshot::SpellRecastSnapshot {
        actor_id: 7,
        zone_id: 231,
        epoch: 1,
        revision: 1,
        source: kuluu_snapshot::SpellRecastSource::QualifiedOriginalCatalog,
        entries: vec![],
    });
    assert_eq!(spell_next(&snapshot, 1), Some(0));
    snapshot
        .spell_recasts
        .as_mut()
        .unwrap()
        .entries
        .push(kuluu_snapshot::SpellRecastEntry {
            spell_id: 1,
            state: kuluu_snapshot::SpellRecastState::Received {
                next_seconds: 5,
                basis: kuluu_snapshot::SpellRecastBasis::ReceivedDuration,
            },
        });
    assert_eq!(spell_next(&snapshot, 1), Some(5));
    snapshot.self_char_id = Some(8);
    assert_eq!(spell_next(&snapshot, 1), None);
    snapshot.self_char_id = Some(7);
    snapshot.zone_id = Some(232);
    assert_eq!(spell_next(&snapshot, 1), None);
    snapshot.zone_id = Some(231);
    snapshot.spell_recasts.as_mut().unwrap().source =
        kuluu_snapshot::SpellRecastSource::MissingSource;
    assert_eq!(spell_next(&snapshot, 1), None);
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and ordinary font assets"]
pub(super) fn canonical_ordinary_glyph_loss_falls_back_to_owned_lists_and_restoration_retires_origins(
) {
    use kuluu_render::catalogue_art::{
        CatalogueArt, CatalogueOrdinaryFace, CatalogueOrdinaryFaceSelection,
    };
    let (mut app, mut rx) = canonical_app();
    app.add_plugins(kuluu_render::hud::catalogue_menu::CatalogueOrdinaryTypographyPlugin);
    app.update();
    let before = app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Magic, MagicCategory::White.page())
        .unwrap()
        .key;
    let image = app
        .world()
        .resource::<CatalogueArt>()
        .ordinary_glyph(Some(CatalogueOrdinaryFace::OctoberEnglish), 'C')
        .unwrap()
        .element
        .parts()[0]
        .prepared
        .image
        .clone();
    let saved = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .remove(image.id())
        .unwrap();
    app.update();
    // An overlay font that fails its content check leaves the same state:
    // the lists stay published and the shared menu list draws them.
    let providers = app.world().resource::<MenuProviders>();
    for (route, page) in [
        (MenuRoute::Magic, MenuPageId::ROOT),
        (MenuRoute::Magic, MagicCategory::White.page()),
        (MenuRoute::Abilities, MenuPageId::ROOT),
        (MenuRoute::Abilities, AbilityCategory::Job.page()),
    ] {
        assert_eq!(
            providers
                .projection(route, page)
                .map(|projection| projection.presentation.surface),
            Some(MenuSurface::Generic),
            "{route:?} {page:?}"
        );
    }
    let models = app.world().resource::<CatalogueModels>();
    assert!(!models.magic.contains_key(&MenuPageId::ROOT));
    assert!(!models.magic.contains_key(&MagicCategory::White.page()));
    assert!(!models.abilities.contains_key(&AbilityCategory::Job.page()));
    assert!(providers
        .resolve(MenuRowSelection {
            projection: before,
            row: MenuRowId(1)
        })
        .is_err());
    root(&mut app, "Magic");
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MagicCategory::White.page()
        })
    );
    app.insert_resource(InputMode::World);
    app.world_mut()
        .resource_mut::<Assets<Image>>()
        .insert(image.id(), saved)
        .unwrap();
    app.update();
    let after = app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Magic, MagicCategory::White.page())
        .unwrap();
    assert_eq!(after.presentation.surface, MenuSurface::FeatureOwned);
    assert_ne!(before, after.key);
    app.world_mut()
        .remove_resource::<CatalogueOrdinaryFaceSelection>();
    app.update();
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Magic, MagicCategory::White.page())
        .is_some());
    assert!(rx.try_recv().is_err());
}

pub(super) fn observed_pet_kinds(ordinal: u16) -> Option<(u8, Option<u8>)> {
    Some(match ordinal - JOB_ORDINAL_BASE {
        69..=73 | 225 | 281 | 282 => (KIND_PET_COMMAND, None),
        // Ready groups ready moves; Reward and Call Beast are plain job abilities.
        251 => (KIND_PET_COMMAND, Some(18)),
        _ => (1, None),
    })
}

/// The Pet Command rows a fresh or `retained` list draws once reconciled with
/// the job abilities in `known`.
fn pet_rows_after(retained: &mut Vec<u16>, known: &[u16], has_pet: bool) -> Vec<u16> {
    reconcile_order(
        retained,
        &pet_command_ordinals(known, &[], observed_pet_kinds),
    );
    drawn_pet_ordinals(retained.clone(), has_pet, observed_pet_kinds)
        .into_iter()
        .map(|ordinal| ordinal - JOB_ORDINAL_BASE)
        .collect()
}

/// BST99 knows Spur and Run Wild with no pet; the charm adds the rest.
const WITHOUT_PET: [u16; 4] = [16, 281, 282, 78];
const WITH_PET: [u16; 10] = [16, 281, 282, 78, 69, 70, 71, 72, 73, 225];

#[test]
pub(super) fn pet_command_list_consulted_before_a_charm_keeps_its_commands_first() {
    let mut retained = Vec::new();
    assert!(pet_rows_after(&mut retained, &WITHOUT_PET, false).is_empty());
    assert_eq!(
        retained,
        [JOB_ORDINAL_BASE + 281, JOB_ORDINAL_BASE + 282],
        "no pet draws no row and keeps the order"
    );
    // Spur, Run Wild, Fight, Heel, Leave, Sic, Stay, Snarl.
    assert_eq!(
        pet_rows_after(&mut retained, &WITH_PET, true),
        [281, 282, 69, 70, 71, 72, 73, 225]
    );
}

#[test]
pub(super) fn pet_command_list_first_consulted_with_a_pet_is_in_ordinal_order() {
    assert_eq!(
        pet_rows_after(&mut Vec::new(), &WITH_PET, true),
        [69, 70, 71, 72, 73, 225, 281, 282]
    );
}

#[test]
pub(super) fn pet_command_group_rows_wait_for_a_pet_ability_of_their_kind() {
    let ids = pet_command_ordinals(&[251, 69], &[], observed_pet_kinds);
    assert_eq!(ids, [JOB_ORDINAL_BASE + 69, JOB_ORDINAL_BASE + 251]);
    assert_eq!(
        drawn_pet_ordinals(ids, true, observed_pet_kinds),
        [JOB_ORDINAL_BASE + 69]
    );
}

/// Summoner command kinds as the November install records them
/// (docs/ability-group-records-20261201.txt): Blood Pact: Rage groups kind 6
/// and Ward kind 10; Healing Ruby (bit 0) is a ward and Poison Nails (bit 1)
/// a rage.
pub(super) fn summoner_kinds(ordinal: u16) -> Option<(u8, Option<u8>)> {
    Some(match ordinal {
        600..=602 | 762 => (KIND_PET_COMMAND, None),
        603 => (KIND_PET_COMMAND, Some(6)),
        684 => (KIND_PET_COMMAND, Some(10)),
        1024 => (10, None),
        1025 => (6, None),
        _ => (1, None),
    })
}

#[test]
pub(super) fn summoner_pet_commands_list_the_pact_groups_in_ability_order() {
    // Elemental Siphon (75) is a plain job ability.
    let known = [250, 172, 91, 90, 89, 88, 75];
    let drawn = |pet: &[u16]| {
        drawn_pet_ordinals(
            pet_command_ordinals(&known, pet, summoner_kinds),
            true,
            summoner_kinds,
        )
    };
    let ordinals = drawn(&[0, 1]);
    // Assault, Retreat, Release, Blood Pact: Rage, Blood Pact: Ward,
    // Avatar's Favor, then the pacts.
    assert_eq!(ordinals, [600, 601, 602, 603, 684, 762, 1024, 1025]);
    let tree = build_rows(&ordinals, KIND_PET_COMMAND, summoner_kinds).unwrap();
    assert_eq!(
        tree,
        [
            AbilityRow::Action(600),
            AbilityRow::Action(601),
            AbilityRow::Action(602),
            AbilityRow::Group {
                ability: 603,
                members: vec![1025]
            },
            AbilityRow::Group {
                ability: 684,
                members: vec![1024]
            },
            AbilityRow::Action(762),
        ]
    );
    // A pact group with no pact of its kind is not listed.
    assert_eq!(drawn(&[0]), [600, 601, 602, 684, 762, 1024]);
}

#[test]
pub(super) fn pet_command_rows_send_the_slash_pet_ability_id() {
    assert_eq!(
        pet_ordinal_action(JOB_ORDINAL_BASE + 88),
        MenuRowAction::Domain(MenuActionId(88))
    );
    assert_eq!(
        pet_ordinal_action(PET_ORDINAL_BASE + 1),
        MenuRowAction::Domain(MenuActionId(513))
    );
}

#[test]
pub(super) fn pet_command_rows_act_on_the_job_ability_id() {
    assert_eq!(
        pet_ordinal_origin(JOB_ORDINAL_BASE + 73),
        (AbilityCategory::Job, 73)
    );
    assert_eq!(
        pet_ordinal_origin(PET_ORDINAL_BASE + 3),
        (AbilityCategory::Pet, 3)
    );
    assert_eq!(
        command_row_namespaces(AbilityCategory::Job, 73)
            .unwrap()
            .text,
        CommandOrdinal(JOB_ORDINAL_BASE + 73)
    );
}

#[test]
pub(super) fn mount_rows_follow_mount_number_order_with_help() {
    let names = ["Chocobo", "Raptor", "Tiger"];
    let help = [
        "Calls forth your personal chocobo.",
        "Calls forth a raptor.",
        "Calls forth a tiger.",
    ];
    let text = |id: u8| {
        let at = usize::from(id);
        Some((*names.get(at)?, *help.get(at)?))
    };
    // Chocobo has its own icon; Tiger has none in this table.
    let icon = |id: u8| [Some(86), Some(87), None][usize::from(id).min(2)];
    // Unsorted, repeated and uninstalled mount numbers, as the list takes them in.
    let mut order = Vec::new();
    reconcile_order(&mut order, &[2, 0, 1, 0, 60]);
    let owned: Vec<u8> = order.iter().map(|&id| id as u8).collect();
    let built = mount_rows(text, icon, &owned);
    let rows = &built.rows;
    let shown: Vec<_> = rows
        .iter()
        .map(|r| (r.label.as_str(), r.help.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Chocobo", "Calls forth your personal chocobo."),
            ("Raptor", "Calls forth a raptor."),
            ("Tiger", "Calls forth a tiger."),
        ]
    );
    assert_eq!(
        rows.iter().map(|r| r.action).collect::<Vec<_>>(),
        [0, 1, 2].map(|id| MenuRowAction::Domain(MenuActionId(id)))
    );
    assert!(rows.iter().all(|r| r.enabled));
    let moved = mount_rows(text, icon, &[1, 0]);
    assert_eq!(moved.rows[0].label, "Raptor", "a manual order stays");
    let icons: Vec<_> = built
        .icons
        .iter()
        .map(|(id, selectors)| (id.0, selectors.primary, selectors.alternate))
        .collect();
    assert_eq!(
        icons,
        [
            (0, ffxi_dat::catalogue_icons::NO_PRIMARY_SELECTOR, 1086),
            (1, ffxi_dat::catalogue_icons::NO_PRIMARY_SELECTOR, 1087),
        ]
    );
    assert!(built.groups.is_empty());
    assert!(mount_rows(text, icon, &[]).rows.is_empty());
}

pub(super) fn mount_scene() -> SceneState {
    let mut scene = SceneState::default();
    scene.snapshot.self_char_id = Some(17);
    scene.snapshot.entities = vec![super::super::sub_target_pick_tests::ent(
        17,
        kuluu_snapshot::EntityKind::Pc,
        0.0,
    )];
    scene
}

#[test]
pub(super) fn mount_enter_sends_the_self_targeted_mount_action_once_per_refusal_window() {
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    let mut scene = mount_scene();
    let mut mount = MountUse::default();
    request_mount(&mut mount, &mut scene, &tx, 9);
    let Ok(AgentCommand::Action {
        target_id,
        kind: ActionKind::Mount { mount_id },
        ..
    }) = rx.try_recv()
    else {
        panic!("no mount action")
    };
    assert_eq!((target_id, mount_id), (17, 9));
    assert!(mount.sent.is_some());
    assert!(rx.try_recv().is_err());
    // A refusal inside the window drops the repeat without a packet.
    mount.refused_at = Some(std::time::Instant::now());
    request_mount(&mut mount, &mut scene, &tx, 9);
    assert!(rx.try_recv().is_err());
    // After the window the request goes out again.
    mount.refused_at = std::time::Instant::now()
        .checked_sub(MOUNT_REFUSAL_REPEAT_WINDOW + std::time::Duration::from_secs(1));
    request_mount(&mut mount, &mut scene, &tx, 0);
    assert!(matches!(
        rx.try_recv(),
        Ok(AgentCommand::Action {
            kind: ActionKind::Mount { mount_id: 0 },
            ..
        })
    ));
}

pub(super) fn mount_outcome_app(levels: usize) -> App {
    let mut app = App::new();
    let mut stack = kuluu_render::input_mode::MenuStack::root();
    stack.push(MenuKind::Provided {
        route: MenuRoute::Abilities,
        page: MenuPageId::ROOT,
    });
    // The Mount row of the submenu.
    stack.current_mut().unwrap().cursor = 4;
    if levels > 2 {
        stack.push(MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: AbilityCategory::Mount.page(),
        });
    }
    app.insert_resource(InputMode::Menu(stack))
        .insert_resource(mount_scene())
        .init_resource::<AbilityState>()
        .add_systems(Update, mount_outcome);
    app.world_mut().resource_mut::<AbilityState>().mount.sent = Some(MountSent {
        at: std::time::Instant::now(),
        chat_seen: 0,
    });
    app
}

pub(super) fn submenu_focus(app: &App) -> (Option<MenuKind>, usize) {
    let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
        panic!("menu closed")
    };
    (
        stack.current().map(|level| level.kind),
        stack.current().unwrap().cursor,
    )
}

#[test]
pub(super) fn mounted_status_closes_the_list_with_focus_on_the_mount_row() {
    let mut app = mount_outcome_app(3);
    app.update();
    assert!(matches!(
        submenu_focus(&app).0,
        Some(MenuKind::Provided { page, .. }) if page == AbilityCategory::Mount.page()
    ));
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_server_status = STATUS_MOUNTED;
    app.update();
    assert_eq!(
        submenu_focus(&app),
        (
            Some(MenuKind::Provided {
                route: MenuRoute::Abilities,
                page: MenuPageId::ROOT
            }),
            4
        )
    );
    assert!(app.world().resource::<AbilityState>().mount.sent.is_none());
}

#[test]
pub(super) fn server_refusal_keeps_the_list_and_starts_the_repeat_window() {
    let mut app = mount_outcome_app(3);
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.chat.push(kuluu_snapshot::ChatLine {
            channel: kuluu_snapshot::ChatChannel::GameMessage {
                log_mode: Some(MOUNT_REFUSAL_LOG_MODE),
            },
            ..kuluu_render::snapshot::system_chat_line(
                "That action cannot be used in this area.".into(),
            )
        });
    }
    app.update();
    let state = app.world().resource::<AbilityState>();
    assert!(state.mount.sent.is_none());
    assert!(state.mount.refused_at.is_some());
    assert!(matches!(
        submenu_focus(&app).0,
        Some(MenuKind::Provided { page, .. }) if page == AbilityCategory::Mount.page()
    ));
}

#[test]
pub(super) fn earlier_chat_lines_are_not_a_refusal() {
    let mut snapshot = SceneSnapshot {
        chat_base_seq: 10,
        ..Default::default()
    };
    snapshot.chat.push(kuluu_snapshot::ChatLine {
        channel: kuluu_snapshot::ChatChannel::GameMessage {
            log_mode: Some(MOUNT_REFUSAL_LOG_MODE),
        },
        ..kuluu_render::snapshot::system_chat_line("old".into())
    });
    assert!(mount_refused_since(&snapshot, 10));
    assert!(!mount_refused_since(&snapshot, 11));
}

#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified catalogue and UI assets"]
pub(super) fn canonical_mount_and_pet_command_lists_use_the_install_text() {
    let (mut app, _rx) = canonical_app();
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.mounts_known = Some(vec![1, 0]);
        scene.snapshot.job_abilities_known = vec![281, 16];
    }
    app.update();
    // Opening an Abilities list with no pet puts Spur into the retained order.
    root(&mut app, "Abilities");
    press(&mut app, Key::Enter);
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.job_abilities_known = vec![73, 281, 16, 69];
        scene.snapshot.self_pet_targid = Some(0x0111);
    }
    app.update();
    let rows = |app: &App, category: AbilityCategory| {
        app.world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Abilities, category.page())
            .unwrap()
            .rows
            .iter()
            .map(|r| (r.label.clone(), r.help.clone()))
            .collect::<Vec<_>>()
    };
    let mounts = rows(&app, AbilityCategory::Mount);
    assert_eq!(mounts[0].0, "Chocobo");
    assert_eq!(mounts[0].1, "Calls forth your personal chocobo.");
    assert_eq!(mounts[1].0, "Raptor");
    let pet = rows(&app, AbilityCategory::Pet);
    assert_eq!(
        pet.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        ["Spur", "Fight", "Stay"]
    );
    assert_eq!(pet[0].1, "Grants \"Store TP\" effect to pets.");
    // Spur, Stay and Fight are pet commands, so Job Abil. leaves them out.
    let job = rows(&app, AbilityCategory::Job);
    assert_eq!(
        job.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
        ["Mighty Strikes"]
    );
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_pet_targid = None;
    app.update();
    assert!(rows(&app, AbilityCategory::Pet).is_empty());
}
