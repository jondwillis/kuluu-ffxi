use super::*;

pub(super) fn canonical_app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
    let (mut app, rx) = catalogue_app(true, true, true);
    install_canonical_fixture(&mut app);
    (app, rx)
}

pub(super) fn install_canonical_fixture(app: &mut App) {
    install_canonical_fixture_with_text(app, true);
}
pub(super) fn install_canonical_fixture_with_text(app: &mut App, text: bool) {
    install_canonical_fixture_sources(app, text, true);
}
pub(super) fn install_canonical_fixture_sources(app: &mut App, text: bool, commands: bool) {
    if commands {
        app.add_plugins(kuluu_render::command_text::OriginalCommandTextPlugin);
    }
    if text {
        app.add_plugins(kuluu_render::catalogue_text::OriginalCatalogueTextPlugin);
    }
    let root =
        ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
    let root = std::sync::Arc::new(root);
    app.init_resource::<Assets<Image>>()
        .init_resource::<kuluu_render::ui_element_atlas::UiElementAtlas>()
        .insert_resource(kuluu_render::ui_element_atlas::UiElementDatRoot(Some(
            root.clone(),
        )))
        .insert_resource(kuluu_render::byte_space_ui::ByteSpaceUiAvailable {
            core_2d: true,
            core_3d: false,
        })
        .insert_resource(kuluu_render::catalogue_panel_gate::CataloguePanelGateAvailable)
        .add_plugins((
            kuluu_render::hud::catalogue_menu::CatalogueAppearancePlugin::matched_october(),
            kuluu_render::catalogue_art::CatalogueArtPlugin,
        ))
        .insert_resource(kuluu_render::hud::item_dat_root::ItemDatRoot(Some(root)))
        .insert_resource(CataloguePresentationAvailable {
            magic: true,
            abilities: true,
        })
        .insert_resource(CatalogueCursorReady(true))
        .insert_resource(CatalogueChatAnchor {
            revision: 1,
            geometry: Some(CatalogueChatGeometry {
                viewport: Vec2::new(1280.0, 720.0),
                exposed_top: None,
                collapsed_bottom: 704.0,
            }),
        })
        .add_plugins(kuluu_render::spell_catalog::OriginalSpellCatalogPlugin);
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        let snapshot = &mut scene.snapshot;
        snapshot.stage = Stage::InZone;
        snapshot.self_char_id = Some(7);
        snapshot.zone_id = Some(231);
        snapshot.self_vitals_ready = true;
        snapshot.received_self_login_form = Some(0);
        snapshot.received_clistatus_main_job = Some(3);
        snapshot.received_self_status_effects = Some([None; 32]);
        snapshot.spell_recasts = Some(kuluu_snapshot::SpellRecastSnapshot {
            actor_id: 7,
            zone_id: 231,
            epoch: 1,
            revision: 1,
            source: kuluu_snapshot::SpellRecastSource::QualifiedOriginalCatalog,
            entries: vec![],
        });
        snapshot.spells_known_received = true;
        snapshot.command_data_received = true;
        snapshot.spells_known = vec![1, 2];
        snapshot.job_traits_known = Some(vec![]);
        snapshot.mounts_known = Some(vec![]);
        snapshot.job_abilities_known = vec![16];
        snapshot.party = vec![kuluu_snapshot::PartyMember {
            id: 7,
            act_index: 0,
            name: Some("Self".into()),
            hp: 12,
            mp: 12,
            tp: 1000,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 231,
            main_job: 3,
            main_job_lv: 11,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: true,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }];
        snapshot.entities = vec![super::super::sub_target_pick_tests::ent(
            7,
            kuluu_snapshot::EntityKind::Pc,
            0.0,
        )];
    }
    app.update();
}
#[test]
pub(super) fn known_filtered_magic_hands_back_without_text_but_unknown_context_stays_owned() {
    for case in 0..7 {
        let (mut app, mut rx) = catalogue_app(true, true, false);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            let snapshot = &mut scene.snapshot;
            snapshot.stage = Stage::InZone;
            snapshot.self_char_id = Some(7);
            match case {
                0 => snapshot.received_self_login_form = Some(1),
                1 => snapshot.received_clistatus_main_job = Some(23),
                2 => snapshot.received_self_login_form = Some(0),
                3 => {}
                4 => {
                    snapshot.received_self_login_form = Some(1);
                    snapshot.self_char_id = None;
                }
                5 => {
                    snapshot.received_clistatus_main_job = Some(23);
                    snapshot.self_char_id = Some(0);
                }
                _ => {
                    snapshot.received_self_login_form = Some(1);
                    snapshot.stage = Stage::Disconnected;
                }
            }
        }
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        root(&mut app, "Magic");
        press(&mut app, Key::Enter);
        let providers = app.world().resource::<MenuProviders>();
        assert_eq!(providers.owner(MenuRoute::Magic).is_none(), case < 2);
        assert!(providers
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .is_none());
        assert_eq!(app.world().resource::<Probe>().consumed, case >= 2);
        assert_eq!(kind(&app), Some(MenuKind::Root));
        assert!(app.world().resource::<CatalogueModels>().magic.is_empty());
        assert!(app.world().resource::<MagicState>().context.is_none());
        assert!(rx.try_recv().is_err());
    }
}
#[test]
pub(super) fn manual_insertion_and_auto_rank_sort_preserve_other_categories() {
    let mut order = vec![12, 99, 13, 93];
    assert!(auto_magic_category(
        &mut order,
        &[(12, 16), (13, 17), (93, 12)]
    ));
    assert_eq!(order, [93, 99, 12, 13]);
    assert!(insert_magic_category(&mut order, &[93, 12, 13], 93, 13));
    assert_eq!(order, [12, 99, 13, 93]);
    assert!(insert_magic_category(&mut order, &[93, 12, 13], 93, 12));
    assert_eq!(order, [93, 99, 12, 13]);
    assert!(insert_magic_category(&mut order, &[93, 12, 13], 12, 12));
    assert_eq!(order, [93, 99, 12, 13]);
    // Equal ranks keep their current relative order and still sort.
    let mut tied = vec![99, 13, 12, 93];
    assert!(auto_magic_category(
        &mut tied,
        &[(13, 16), (12, 16), (93, 12)]
    ));
    assert_eq!(tied, [99, 93, 13, 12]);
    let before = order.clone();
    assert!(!auto_magic_category(&mut order, &[(12, 16), (777, 17)]));
    assert_eq!(order, before);
    assert!(!insert_magic_category(&mut order, &[93, 12, 13], 777, 12));
    assert_eq!(order, before);
}
pub(super) fn sort_dispatch_app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
    use super::super::provider_menu::tests::dispatch_app;
    let mut app = dispatch_app(MenuProviders::default(), MenuStack::root());
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    app.insert_resource(CommandTx(tx));
    app.insert_resource(kuluu_render::keybinds::Preset::Standard.bindings());
    app.add_plugins((MagicMenuPlugin, AbilityMenuPlugin))
        .add_message::<kuluu_render::hud::menu::MenuRowActivated>()
        .add_message::<kuluu_render::hud::item_detail::InventorySortRequested>()
        .add_systems(
            Update,
            mouse_nav_dispatch_system
                .in_set(NativeProviderMenuSet::Dispatch)
                .after(text_input_system),
        );
    install_canonical_fixture(&mut app);
    (app, rx)
}
pub(super) fn sort_key(app: &mut App, key: Key, code: KeyCode) {
    super::super::provider_menu::tests::enter(app, key, code);
    app.update();
}
pub(super) fn visible_magic_counter(app: &App) -> CatalogueCounter {
    let Some(MenuKind::Provided {
        route: MenuRoute::Magic,
        page,
    }) = kind(app)
    else {
        panic!("expected Magic page");
    };
    app.world().resource::<CatalogueModels>().magic[&page].counters[0]
}
pub(super) fn assert_magic_phase(app: &App, expected: CataloguePhase) {
    let Some(MenuKind::Provided {
        route: MenuRoute::Magic,
        page,
    }) = kind(app)
    else {
        panic!("expected Magic page");
    };
    assert_eq!(
        app.world().resource::<CatalogueModels>().magic[&page].phase,
        expected
    );
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
pub(super) fn canonical_compact_sort_binding_uses_configured_f_and_preserve_unbound_controls() {
    let (mut app, mut rx) = sort_dispatch_app();
    app.insert_resource(kuluu_render::keybinds::Preset::Compact2.bindings());
    root(&mut app, "Magic");
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert!(
        !app.world().resource::<CatalogueModels>().magic[&MagicCategory::White.page()]
            .authored_options
    );
    sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MagicCategory::White.page()
        })
    );
    sort_key(&mut app, Key::Character("f".into()), KeyCode::KeyF);
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: sort_page(MagicCategory::White, MagicSortPage::Options)
        })
    );
    sort_key(&mut app, Key::Escape, KeyCode::Escape);
    app.world_mut()
        .resource_mut::<Bindings>()
        .remove(Action::SelectActiveWindow);
    app.update();
    sort_key(&mut app, Key::Character("f".into()), KeyCode::KeyF);
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MagicCategory::White.page()
        })
    );
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
pub(super) fn canonical_sort_cost_retains_destination_but_next_uses_moved_spell_and_never_casts() {
    let (mut app, mut rx) = sort_dispatch_app();
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.spell_recasts.as_mut().unwrap().entries = [(1, 11), (2, 22)]
            .into_iter()
            .map(
                |(spell_id, next_seconds)| kuluu_snapshot::SpellRecastEntry {
                    spell_id,
                    state: kuluu_snapshot::SpellRecastState::Received {
                        next_seconds,
                        basis: kuluu_snapshot::SpellRecastBasis::ReceivedDuration,
                    },
                },
            )
            .collect();
    }
    root(&mut app, "Magic");
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_magic_phase(&app, CataloguePhase::Browse);
    assert_eq!(
        visible_magic_counter(&app),
        CatalogueCounter::Magic {
            cost: Some(8),
            next: Some(11)
        }
    );
    sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: sort_page(MagicCategory::White, MagicSortPage::Options)
        })
    );
    assert_magic_phase(&app, CataloguePhase::SortOptions);
    sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_magic_phase(&app, CataloguePhase::ManualSource);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_magic_phase(&app, CataloguePhase::ManualDestination);
    sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    assert_eq!(
        visible_magic_counter(&app),
        CatalogueCounter::Magic {
            cost: Some(24),
            next: Some(22)
        }
    );
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(selection(&app).row, MenuRowId(1));
    assert_magic_phase(&app, CataloguePhase::ManualSource);
    assert_eq!(app.world().resource::<MagicState>().order, [2, 1]);
    assert_eq!(
        visible_magic_counter(&app),
        CatalogueCounter::Magic {
            cost: Some(24),
            next: Some(11)
        }
    );
    sort_key(&mut app, Key::Escape, KeyCode::Escape);
    assert_magic_phase(&app, CataloguePhase::SortOptions);
    assert_eq!(
        visible_magic_counter(&app),
        CatalogueCounter::Magic {
            cost: Some(24),
            next: Some(11)
        }
    );
    sort_key(&mut app, Key::Escape, KeyCode::Escape);
    assert_magic_phase(&app, CataloguePhase::Browse);
    assert_eq!(
        visible_magic_counter(&app),
        CatalogueCounter::Magic {
            cost: Some(8),
            next: Some(11)
        }
    );
    sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
    assert_eq!(selection(&app).row, MenuRowId(2));
    sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(selection(&app).row, MenuRowId(2));
    {
        let providers = app.world().resource::<MenuProviders>();
        let confirmation = providers
            .projection(
                MenuRoute::Magic,
                sort_page(MagicCategory::White, MagicSortPage::Confirm),
            )
            .unwrap();
        assert_magic_phase(&app, CataloguePhase::SortConfirmation);
        assert_eq!(confirmation.title, "");
        assert!(confirmation.rows.iter().all(|row| row.help == "Sort list?"));
    }
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(selection(&app).row, MenuRowId(1));
    assert_eq!(app.world().resource::<MagicState>().order, [2, 1]);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Escape, KeyCode::Escape);
    assert_eq!(selection(&app).row, MenuRowId(1));
    assert_eq!(app.world().resource::<MagicState>().order, [2, 1]);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MagicCategory::White.page()
        })
    );
    assert_eq!(app.world().resource::<MagicState>().order, [1, 2]);
    assert_eq!(selection(&app).row, MenuRowId(1));
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
pub(super) fn canonical_auto_sort_yes_orders_a_wide_white_list_and_returns_to_it() {
    let (mut app, mut rx) = sort_dispatch_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .spells_known = vec![12, 1, 7, 2, 9, 13, 3, 93, 5];
    app.update();
    root(&mut app, "Magic");
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    // The confirm opens on No, as in the reference.
    sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    let white = MenuKind::Provided {
        route: MenuRoute::Magic,
        page: MagicCategory::White.page(),
    };
    assert_eq!(kind(&app), Some(white), "Yes returns to the Magic List");
    let order = app.world().resource::<MagicState>().order.clone();
    let catalog = app.world().resource::<OriginalSpellCatalog>();
    let ranks: Vec<_> = order
        .iter()
        .map(|id| catalog.entry(SpellId(*id)).unwrap().sort_rank)
        .collect();
    assert!(
        ranks.windows(2).all(|pair| pair[0] <= pair[1]),
        "{order:?} {ranks:?}"
    );
    assert!(rx.try_recv().is_err());
}
/// Reference frame ws3: a chosen weapon skill takes the sub-target step like
/// a job ability, and Enter on the target sends it.
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
pub(super) fn canonical_a_weapon_skill_takes_the_target_step_and_confirm_sends_it() {
    use kuluu_snapshot::EntityKind;
    let (mut app, mut rx) = canonical_app();
    {
        let ent = super::super::sub_target_pick_tests::ent;
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.weaponskills_known = vec![32];
        scene.snapshot.entities = vec![ent(7, EntityKind::Pc, 0.0), ent(9, EntityKind::Mob, 2.0)];
        scene.snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id: 9,
            attack_issued: true,
        });
    }
    app.world_mut().resource_mut::<Target>().id = Some(9);
    app.update();
    root(&mut app, "Abilities");
    press(&mut app, Key::Enter);
    press(&mut app, Key::ArrowDown);
    press(&mut app, Key::ArrowDown);
    press(&mut app, Key::Enter);
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: AbilityCategory::Weapon.page()
        })
    );
    press(&mut app, Key::Enter);
    let InputMode::SubTarget(state) = app.world().resource::<InputMode>() else {
        panic!("the weapon skill opens the target step");
    };
    assert_eq!(
        state.action,
        kuluu_render::input_mode::SubTargetAction::WeaponSkill(32)
    );
    assert_eq!(state.candidate, Some(9));
    assert!(state.provider_origin.is_some());
    assert!(rx.try_recv().is_err());
    press(&mut app, Key::Enter);
    assert!(matches!(
        rx.try_recv().unwrap(),
        AgentCommand::Action {
            target_id: 9,
            kind: ActionKind::Weaponskill { .. },
            ..
        }
    ));
}
/// Out of battle the reference prints the battle-only refusal on Enter
/// and keeps the Weapon Skl. list open; no target step starts.
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
pub(super) fn canonical_a_weapon_skill_out_of_battle_is_refused_and_keeps_the_list() {
    use kuluu_snapshot::EntityKind;
    let (mut app, mut rx) = canonical_app();
    {
        let ent = super::super::sub_target_pick_tests::ent;
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.weaponskills_known = vec![32];
        scene.snapshot.entities = vec![ent(7, EntityKind::Pc, 0.0), ent(9, EntityKind::Mob, 2.0)];
    }
    app.world_mut().resource_mut::<Target>().id = Some(9);
    app.update();
    root(&mut app, "Abilities");
    press(&mut app, Key::Enter);
    press(&mut app, Key::ArrowDown);
    press(&mut app, Key::ArrowDown);
    press(&mut app, Key::Enter);
    let list = Some(MenuKind::Provided {
        route: MenuRoute::Abilities,
        page: AbilityCategory::Weapon.page(),
    });
    assert_eq!(kind(&app), list);
    press(&mut app, Key::Enter);
    assert_eq!(kind(&app), list, "the list stays open");
    assert!(!matches!(
        app.world().resource::<InputMode>(),
        InputMode::SubTarget(_)
    ));
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
pub(super) fn canonical_auto_sort_yes_with_tied_ranks_on_the_full_white_list_returns_to_it() {
    // The WHM99 White Magic list has spells of equal rank, which once refused the sort.
    let (mut app, mut rx) = sort_dispatch_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .spells_known = {
        let cat = app.world().resource::<OriginalSpellCatalog>();
        (1..=1024u16)
            .rev()
            .filter(|id| {
                cat.catalog()
                    .unwrap()
                    .metadata(SpellId(*id))
                    .is_ok_and(|m| {
                        m.magic_type == ffxi_dat::spell_info::MagicType::WhiteMagic
                            && m.required_levels_by_job[3] <= 99
                    })
            })
            .collect()
    };
    app.update();
    root(&mut app, "Magic");
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    // The confirm opens on No, as in the reference.
    sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    let white = MenuKind::Provided {
        route: MenuRoute::Magic,
        page: MagicCategory::White.page(),
    };
    assert_eq!(kind(&app), Some(white), "Yes returns to the Magic List");
    let order = app.world().resource::<MagicState>().order.clone();
    let catalog = app.world().resource::<OriginalSpellCatalog>();
    let ranks: Vec<_> = order
        .iter()
        .map(|id| catalog.entry(SpellId(*id)).unwrap().sort_rank)
        .collect();
    assert!(
        ranks.windows(2).all(|pair| pair[0] <= pair[1]),
        "{order:?} {ranks:?}"
    );
    assert!(rx.try_recv().is_err());
}
#[test]
pub(super) fn ability_sort_pages_map_to_the_job_list_and_leave_other_lists_alone() {
    let job = AbilityCategory::Job.page();
    for kind in ABILITY_SORT_KINDS {
        let page = sort_page_of(job, kind);
        assert_eq!(ability_sort_page(page), Some(kind));
        assert!(is_sort_page(MenuRoute::Abilities, page));
    }
    assert_eq!(
        ability_focus_page(sort_page_of(job, MagicSortPage::Source)),
        Some(job)
    );
    assert_eq!(
        ability_focus_page(sort_page_of(job, MagicSortPage::Options)),
        None
    );
    assert!(sort_available(MenuRoute::Abilities, job));
    let mount = AbilityCategory::Mount.page();
    assert!(sort_available(MenuRoute::Abilities, mount));
    assert_eq!(
        ability_sort(sort_page_of(mount, MagicSortPage::Source)),
        Some((mount, MagicSortPage::Source))
    );
    for other in [
        AbilityCategory::Weapon,
        AbilityCategory::Pet,
        AbilityCategory::Traits,
    ] {
        assert!(!sort_available(MenuRoute::Abilities, other.page()));
        assert_eq!(
            ability_sort_page(sort_page_of(other.page(), MagicSortPage::Source)),
            None
        );
    }
    assert!(!sort_available(MenuRoute::Abilities, MenuPageId::ROOT));
}
#[test]
pub(super) fn a_group_list_has_sort_pages_of_its_own_and_no_option_box_means_no_key() {
    let group = group_page(223);
    for kind in ABILITY_SORT_KINDS {
        let page = sort_page_of(group, kind);
        assert_eq!(ability_sort(page), Some((group, kind)));
        assert_eq!(group_of_page(page), None);
    }
    assert_eq!(ability_sort_page(group), None);
    assert_eq!(
        ability_focus_page(sort_page_of(group, MagicSortPage::Destination)),
        Some(group)
    );
    assert!(sort_available(MenuRoute::Abilities, group));
    let providers = MenuProviders::default();
    assert!(!group_sort_published(
        Some(&providers),
        MenuRoute::Abilities,
        group
    ));
    assert!(group_sort_published(
        Some(&providers),
        MenuRoute::Abilities,
        AbilityCategory::Job.page()
    ));
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
pub(super) fn canonical_a_group_list_takes_the_sort_key_and_a_manual_move_reorders_its_members() {
    let (mut app, mut rx) = sort_dispatch_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .job_abilities_known = vec![223, 215, 216];
    app.update();
    root(&mut app, "Abilities");
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    let group = group_page(223);
    let at = |page| {
        Some(MenuKind::Provided {
            route: MenuRoute::Abilities,
            page,
        })
    };
    assert_eq!(kind(&app), at(group));
    sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
    assert_eq!(kind(&app), at(sort_page_of(group, MagicSortPage::Options)));
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(kind(&app), at(sort_page_of(group, MagicSortPage::Source)));
    sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    let job = AbilityCategory::Job.page();
    assert_eq!(
        app.world().resource::<AbilityState>().order[&job],
        [216, 215, 223]
    );
    sort_key(&mut app, Key::Escape, KeyCode::Escape);
    sort_key(&mut app, Key::Escape, KeyCode::Escape);
    assert_eq!(kind(&app), at(group));
    assert!(rx.try_recv().is_err());
}
/// A command-data update (the server resends it after an equipment change)
/// rebuilds the Weapon Skl. page without a relog.
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
pub(super) fn canonical_weapon_skill_page_rebuilds_when_the_known_set_changes() {
    let (mut app, _rx) = sort_dispatch_app();
    let rows = |app: &App| {
        app.world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Abilities, AbilityCategory::Weapon.page())
            .map(|page| page.rows.len())
    };
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .weaponskills_known = vec![1];
    app.update();
    let before = rows(&app);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .weaponskills_known = vec![1, 2, 3, 4];
    app.update();
    assert_eq!(rows(&app), Some(4));
    assert_ne!(before, rows(&app));
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
pub(super) fn canonical_ability_category_row_survives_a_zone_change_but_not_a_new_character() {
    let (mut app, _rx) = sort_dispatch_app();
    let reopen = |app: &mut App| {
        app.insert_resource(InputMode::World);
        app.update();
        root(app, "Abilities");
        sort_key(app, Key::Enter, KeyCode::Enter);
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu expected");
        };
        stack.current().unwrap().cursor
    };
    assert_eq!(reopen(&mut app), 0);
    sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .zone_generation += 1;
    assert_eq!(reopen(&mut app), 2, "the reference kept Weapon Skl.");
    let id = app.world().resource::<SceneState>().snapshot.self_char_id;
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_char_id = id.map(|id| id + 1);
    assert_eq!(reopen(&mut app), 0);
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
pub(super) fn canonical_job_ability_options_open_on_the_sort_key_and_manual_move_persists() {
    let (mut app, mut rx) = sort_dispatch_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .job_abilities_known = vec![16, 18];
    app.update();
    root(&mut app, "Abilities");
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    let job = AbilityCategory::Job.page();
    let at = |page| {
        Some(MenuKind::Provided {
            route: MenuRoute::Abilities,
            page,
        })
    };
    assert_eq!(kind(&app), at(job));
    let first = selection(&app).row;
    // Weapon Skl. draws the Manual row from the Commands menu and no Option
    // box from the world-command menu; Job Abil. draws the Manual row only.
    let models = app.world().resource::<CatalogueModels>();
    let weapon = &models.abilities[&AbilityCategory::Weapon.page()];
    assert_eq!(weapon.options, CatalogueOptions::Manual);
    assert_eq!(weapon.world_options, Some(CatalogueOptions::None));
    assert_eq!(models.abilities[&job].world_options, None);
    assert_eq!(models.abilities[&job].options, CatalogueOptions::Manual);
    sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
    let options = sort_page_of(job, MagicSortPage::Options);
    assert_eq!(kind(&app), at(options));
    let page = |app: &App, page| {
        app.world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Abilities, page)
            .unwrap()
            .clone()
    };
    assert_eq!(page(&app, options).title, "Manual Sort");
    assert_eq!(page(&app, options).rows[0].label, "Manual");
    assert_eq!(
        page(&app, options).rows[0].help,
        "Manually rearrange abilities."
    );
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    let source = sort_page_of(job, MagicSortPage::Source);
    assert_eq!(kind(&app), at(source));
    assert_eq!(
        page(&app, source).rows[0].help,
        "Select an ability to move."
    );
    sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    let destination = sort_page_of(job, MagicSortPage::Destination);
    assert_eq!(kind(&app), at(destination));
    assert_eq!(
        page(&app, destination).rows[0].help,
        "Select an ability to switch places with."
    );
    sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(app.world().resource::<AbilityState>().order[&job], [18, 16]);
    assert_eq!(kind(&app), at(source));
    assert_ne!(selection(&app).row, first);
    // Cancel returns through the Option box to the list, which keeps the order.
    sort_key(&mut app, Key::Escape, KeyCode::Escape);
    sort_key(&mut app, Key::Escape, KeyCode::Escape);
    assert_eq!(kind(&app), at(job));
    assert_eq!(app.world().resource::<AbilityState>().order[&job], [18, 16]);
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
pub(super) fn canonical_three_row_rank_and_manual_insertions_use_real_keyboard_without_actions() {
    let (mut app, mut rx) = sort_dispatch_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .spells_known = vec![12, 13, 93];
    app.update();
    root(&mut app, "Magic");
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(app.world().resource::<MagicState>().order, [93, 12, 13]);
    assert_eq!(selection(&app).row, MenuRowId(93));
    sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
    sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(app.world().resource::<MagicState>().order, [12, 13, 93]);
    assert_eq!(selection(&app).row, MenuRowId(93));
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
    sort_key(&mut app, Key::ArrowUp, KeyCode::ArrowUp);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(app.world().resource::<MagicState>().order, [93, 12, 13]);
    assert_eq!(selection(&app).row, MenuRowId(93));
    sort_key(&mut app, Key::Escape, KeyCode::Escape);
    sort_key(&mut app, Key::Escape, KeyCode::Escape);
    for _ in 0..3 {
        sort_key(&mut app, Key::Escape, KeyCode::Escape);
    }
    root(&mut app, "Magic");
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    assert_eq!(app.world().resource::<MagicState>().order, [93, 12, 13]);
    sort_key(&mut app, Key::Character("+".into()), KeyCode::NumpadAdd);
    assert_eq!(selection(&app).row, MenuRowId(2));
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue assets"]
pub(super) fn canonical_sort_pointer_pickup_cancel_stale_request_and_source_loss_never_cast() {
    use kuluu_render::hud::menu::MenuRowActivated;
    let (mut app, mut rx) = sort_dispatch_app();
    root(&mut app, "Magic");
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    sort_key(&mut app, Key::Enter, KeyCode::Enter);
    let origin = selection(&app).projection;
    let simultaneous_spell = selection(&app);
    app.world_mut()
        .resource_mut::<Messages<MenuRowActivated>>()
        .write(MenuRowActivated {
            slot: 0,
            provider: Some(simultaneous_spell),
        });
    app.world_mut()
        .resource_mut::<Messages<CatalogueSortRequested>>()
        .write(CatalogueSortRequested {
            projection: origin,
            cancel: false,
            window: false,
        });
    app.update();
    let manual = {
        let providers = app.world().resource::<MenuProviders>();
        let page = providers
            .projection(
                MenuRoute::Magic,
                sort_page(MagicCategory::White, MagicSortPage::Options),
            )
            .unwrap();
        MenuRowSelection {
            projection: page.key,
            row: MenuRowId(2),
        }
    };
    app.world_mut()
        .resource_mut::<Messages<MenuRowActivated>>()
        .write(MenuRowActivated {
            slot: 1,
            provider: Some(manual),
        });
    app.update();
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: sort_page(MagicCategory::White, MagicSortPage::Source)
        })
    );
    let picked = selection(&app);
    app.world_mut()
        .resource_mut::<Messages<MenuRowActivated>>()
        .write(MenuRowActivated {
            slot: 0,
            provider: Some(picked),
        });
    app.update();
    assert_eq!(
        app.world().resource::<CatalogueModels>().magic
            [&sort_page(MagicCategory::White, MagicSortPage::Destination)]
            .manual_picked,
        Some(MenuRowId(1))
    );
    sort_key(&mut app, Key::ArrowDown, KeyCode::ArrowDown);
    assert_eq!(selection(&app).row, MenuRowId(2));
    assert_eq!(
        app.world().resource::<CatalogueModels>().magic
            [&sort_page(MagicCategory::White, MagicSortPage::Destination)]
            .manual_picked,
        Some(MenuRowId(1))
    );
    sort_key(&mut app, Key::Escape, KeyCode::Escape);
    assert_eq!(
        app.world().resource::<CatalogueModels>().magic
            [&sort_page(MagicCategory::White, MagicSortPage::Destination)]
            .manual_picked,
        None
    );
    assert!(app.world().resource::<MagicState>().sort.picked.is_none());
    assert_eq!(app.world().resource::<MagicState>().order, [1, 2]);
    assert_eq!(selection(&app).row, MenuRowId(2));
    app.world_mut()
        .resource_mut::<Messages<CatalogueSortRequested>>()
        .write(CatalogueSortRequested {
            projection: origin,
            cancel: false,
            window: false,
        });
    app.update();
    assert_eq!(
        kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: sort_page(MagicCategory::White, MagicSortPage::Source)
        })
    );
    app.world_mut()
        .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
        .0 = None;
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
    assert!(app.world().resource::<MagicState>().sort.picked.is_none());
    assert!(app.world().resource::<CatalogueModels>().magic.is_empty());
    assert!(rx.try_recv().is_err());
}
#[test]
pub(super) fn context_distinguishes_text_and_content_epochs_without_changing_actor_or_zone() {
    let mut snapshot = SceneSnapshot {
        stage: Stage::InZone,
        self_char_id: Some(7),
        ..Default::default()
    };
    let initial = current_context(&snapshot, 1, 2, Some(CatalogueArtIdentity::default())).unwrap();
    assert_ne!(
        Some(initial),
        current_context(&snapshot, 1, 3, Some(CatalogueArtIdentity::default()))
    );
    assert_ne!(
        Some(initial),
        current_context(&snapshot, 2, 2, Some(CatalogueArtIdentity::default()))
    );
    assert!(current_context(&snapshot, 1, 2, None).is_none());
    assert_ne!(
        Some(initial),
        current_context(
            &snapshot,
            1,
            2,
            Some(CatalogueArtIdentity {
                generation: 1,
                ..Default::default()
            })
        )
    );
    snapshot.stage = Stage::Disconnected;
    assert!(current_context(&snapshot, 1, 2, Some(CatalogueArtIdentity::default())).is_none());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with the qualified October catalogue, spell and command assets"]
pub(super) fn canonical_text_omission_keeps_routes_owned_unready_without_poisoning_content() {
    let (mut app, mut rx) = catalogue_app(true, true, true);
    install_canonical_fixture_with_text(&mut app, false);
    app.update();
    assert!(app
        .world()
        .resource::<OriginalSpellCatalog>()
        .catalog()
        .is_ok());
    assert!(app
        .world()
        .resource::<OriginalCommandText>()
        .table()
        .is_ok());
    for (route, label) in [
        (MenuRoute::Magic, "Magic"),
        (MenuRoute::Abilities, "Abilities"),
    ] {
        root(&mut app, label);
        press(&mut app, Key::Enter);
        assert_eq!(kind(&app), Some(MenuKind::Root));
        let providers = app.world().resource::<MenuProviders>();
        assert!(providers.owner(route).is_some());
        assert!(providers.projection(route, MenuPageId::ROOT).is_none());
    }
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with the qualified October catalogue, spell and command assets"]
pub(super) fn canonical_text_projection_and_source_loss_retire_target_origins() {
    let (mut app, mut rx) = canonical_app();
    app.update();
    for (route, title, hints) in [
        (
            MenuRoute::Magic,
            CatalogueHeaderLiteral::MagicList,
            MagicCategory::ALL
                .into_iter()
                .map(magic_help)
                .collect::<Vec<_>>(),
        ),
        (
            MenuRoute::Abilities,
            CatalogueHeaderLiteral::Abilities,
            AbilityCategory::ALL
                .into_iter()
                .map(ability_help)
                .collect::<Vec<_>>(),
        ),
    ] {
        let providers = app.world().resource::<MenuProviders>();
        let text = app.world().resource::<OriginalCatalogueText>();
        let page = providers.projection(route, MenuPageId::ROOT).unwrap();
        let models = app.world().resource::<CatalogueModels>();
        assert_eq!(
            models.page(route, MenuPageId::ROOT).unwrap().phase,
            CataloguePhase::Categories
        );
        assert_eq!(page.title, text.header(title).unwrap());
        assert_eq!(page.rows.len(), hints.len());
        for (row, hint) in page.rows.iter().zip(hints) {
            assert_eq!(row.help, text.help(hint).unwrap());
        }
    }
    root(&mut app, "Magic");
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    let old_selection = selection(&app);
    press(&mut app, Key::Enter);
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::SubTarget(_)
    ));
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
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .resolve(old_selection)
        .is_err());
    root(&mut app, "Magic");
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    let replacement_selection = selection(&app);
    press(&mut app, Key::Enter);
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::SubTarget(_)
    ));
    let source = app
        .world_mut()
        .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
        .0
        .take()
        .unwrap();
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .resolve(old_selection)
        .is_err());
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .resolve(replacement_selection)
        .is_err());
    assert!(app.world().resource::<CatalogueModels>().magic.is_empty());
    app.world_mut()
        .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
        .0 = Some(source);
    app.update();
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .resolve(old_selection)
        .is_err());
    assert_eq!(
        app.world()
            .resource::<MagicState>()
            .context
            .unwrap()
            .text_generation,
        4
    );
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
pub(super) fn canonical_magic_list_dims_learned_spells_the_jobs_cannot_cast() {
    let (mut app, _rx) = canonical_app();
    // Cure, Cure V, Cure VI and Curaga, with enough MP for any of them.
    for (main_job, main_level, sub_job, sub_level, dimmed) in [
        (5, 99, 4, 37, [false, true, true, true]),
        (1, 1, 0, 0, [true, true, true, true]),
    ] {
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.spells_known = vec![1, 5, 6, 7];
            scene.snapshot.party[0].mp = 999;
            scene.snapshot.received_clistatus_main_job = Some(main_job);
            scene.snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
                main_job,
                main_level,
                sub_job,
                sub_level,
            });
        }
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        let rows = &providers
            .projection(MenuRoute::Magic, MagicCategory::White.page())
            .unwrap()
            .rows;
        let page = &app.world().resource::<CatalogueModels>().magic[&MagicCategory::White.page()];
        for (id, expected) in [1, 5, 6, 7].into_iter().zip(dimmed) {
            let at = rows.iter().position(|row| row.id == MenuRowId(id)).unwrap();
            assert_eq!(page.dim[at], expected, "job {main_job}, spell {id}");
        }
    }
}

#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
pub(super) fn canonical_catalogues_project_real_rows_refuse_mp_and_preserve_target_continuations() {
    let (mut app, mut rx) = canonical_app();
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
    let selected = selection(&app);
    assert_eq!(selected.row, MenuRowId(1));
    let page = app
        .world()
        .resource::<CatalogueModels>()
        .magic
        .get(&MagicCategory::White.page())
        .unwrap();
    assert_eq!(page.dim, [false, true]);
    press(&mut app, Key::ArrowDown);
    assert_eq!(selection(&app).row, MenuRowId(2));
    press(&mut app, Key::Enter);
    assert_eq!(selection(&app).row, MenuRowId(2));
    assert_eq!(
        app.world()
            .resource::<SceneState>()
            .local_toasts
            .last()
            .unwrap()
            .text,
        "Not enough MP."
    );
    assert!(rx.try_recv().is_err());
    press(&mut app, Key::ArrowUp);
    press(&mut app, Key::Enter);
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::SubTarget(_)
    ));
    press(&mut app, Key::Escape);
    assert_eq!(selection(&app).row, MenuRowId(1));
    assert!(rx.try_recv().is_err());
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    assert!(matches!(
        rx.try_recv().unwrap(),
        AgentCommand::Action {
            target_id: 7,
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
    root(&mut app, "Abilities");
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Abilities, AbilityCategory::Traits.page())
        .unwrap()
        .rows
        .is_empty());
    press(&mut app, Key::Escape);
    press(&mut app, Key::ArrowDown);
    press(&mut app, Key::Enter);
    let entry = app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
        .unwrap();
    assert_eq!(entry.rows[0].label, "Mighty Strikes");
    press(&mut app, Key::Escape);
    press(&mut app, Key::Escape);
    press(&mut app, Key::Enter);
    let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
        panic!()
    };
    assert_eq!(stack.current().unwrap().cursor, 1);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .job_traits_known = Some(vec![23]);
    app.update();
    press(&mut app, Key::ArrowUp);
    press(&mut app, Key::Enter);
    assert_eq!(selection(&app).row, MenuRowId(1559));
    press(&mut app, Key::Enter);
    assert_eq!(selection(&app).row, MenuRowId(1559));
    assert_eq!(
        app.world()
            .resource::<SceneState>()
            .local_toasts
            .last()
            .unwrap()
            .text,
        "Job traits are always active."
    );
    assert!(rx.try_recv().is_err());
    // Ranged Atk. with the player as the current target refuses on the
    // category menu and starts no target step.
    press(&mut app, Key::Escape);
    for _ in 0..3 {
        press(&mut app, Key::ArrowDown);
    }
    app.world_mut().insert_resource(Target { id: Some(7) });
    let categories = kind(&app);
    let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
        panic!()
    };
    assert_eq!(stack.current().unwrap().cursor, 3);
    press(&mut app, Key::Enter);
    assert_eq!(kind(&app), categories);
    assert_eq!(
        app.world()
            .resource::<SceneState>()
            .local_toasts
            .last()
            .unwrap()
            .text,
        "You must specify a valid target."
    );
    assert!(rx.try_recv().is_err());
}

#[test]
fn the_window_key_goes_to_the_mount_and_ability_options_and_back() {
    for list in [AbilityCategory::Job.page(), AbilityCategory::Mount.page()] {
        let options = sort_page_of(list, MagicSortPage::Options);
        let source = sort_page_of(list, MagicSortPage::Source);
        let window = |page, rows| sort_box_key(MenuRoute::Abilities, page, false, true, rows);
        assert_eq!(window(list, 2), Some(SortBoxKey::Open));
        assert_eq!(window(list, 0), Some(SortBoxKey::Ignored));
        assert_eq!(window(options, 1), Some(SortBoxKey::Cancel));
        assert_ne!(window(source, 2), Some(SortBoxKey::Cancel));
    }
    let weapon = AbilityCategory::Weapon.page();
    assert_eq!(
        sort_box_key(MenuRoute::Abilities, weapon, false, true, 2),
        None
    );
}

#[test]
fn the_window_key_leaves_the_magic_options_box_and_opens_none_on_an_empty_list() {
    let list = MagicCategory::White.page();
    let options = sort_page(MagicCategory::White, MagicSortPage::Options);
    let window = |page, rows| sort_box_key(MenuRoute::Magic, page, false, true, rows);
    assert_eq!(window(options, 2), Some(SortBoxKey::Cancel));
    assert_eq!(window(list, 3), Some(SortBoxKey::Open));
    assert_eq!(window(list, 0), Some(SortBoxKey::Ignored));
    assert_eq!(
        sort_box_key(MenuRoute::Magic, options, true, false, 2),
        Some(SortBoxKey::Cancel)
    );
    assert_eq!(sort_box_key(MenuRoute::Magic, list, true, false, 3), None);
}
