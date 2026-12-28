use super::*;

pub(super) fn filter_metadata() -> ffxi_dat::spell_info::SpellStatic {
    use ffxi_dat::spell_info::{MagicType, SpellStatic};
    let mut levels = [65535; 24];
    levels[3] = 11;
    SpellStatic {
        magic_type: MagicType::WhiteMagic,
        base_mp_cost: 24,
        cost_restriction_flags: 1,
        required_levels_by_job: levels,
        job_permission_mask: 0,
        raw_target_specification: 63,
        sort_rank: 0,
        primary_icon_selector: 0,
        alternate_icon_selector: 65535,
        preparation_scalar: 0,
        area_radius_code: 0,
        area_shape: 0,
        range_code: 0,
        cast_time_ms: 0,
        recast_ms: 0,
    }
}
pub(super) fn filter_snapshot() -> SceneSnapshot {
    SceneSnapshot {
        ability_recasts_received: true,
        received_clistatus_jobs: Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 3,
            main_level: 11,
            sub_job: 0,
            sub_level: 0,
        }),
        ..default()
    }
}
#[test]
pub(super) fn contextual_filter_separates_cost_byte_job_mask_and_demand_driven_sources() {
    let mut snapshot = filter_snapshot();
    let mut metadata = filter_metadata();
    let selector = ContextMagicSelector::AllExceptTrust;
    assert_eq!(
        contextual_spell_included(&snapshot, 2, &metadata, selector),
        Ok(true)
    );
    snapshot
        .received_clistatus_jobs
        .as_mut()
        .unwrap()
        .main_level = 10;
    assert_eq!(
        contextual_spell_included(&snapshot, 2, &metadata, selector),
        Ok(false)
    );
    snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
        main_job: 1,
        main_level: 1,
        sub_job: 3,
        sub_level: 11,
    });
    assert_eq!(
        contextual_spell_included(&snapshot, 2, &metadata, selector),
        Ok(true)
    );
    metadata.job_permission_mask = 1 << 1;
    assert_eq!(
        contextual_spell_included(&snapshot, 2, &metadata, selector),
        Ok(false)
    );
    snapshot
        .received_clistatus_jobs
        .as_mut()
        .unwrap()
        .main_level = 99;
    assert_eq!(
        contextual_spell_included(&snapshot, 2, &metadata, selector),
        Err(ContextSpellUnavailable::Supplementary)
    );
    metadata.required_levels_by_job[1] = 65535;
    snapshot.received_miscdata_job_operands = Some([65534; 24]);
    assert_eq!(
        contextual_spell_included(&snapshot, 2, &metadata, selector),
        Ok(false)
    );
    snapshot.received_miscdata_job_operands = Some([65535; 24]);
    assert_eq!(
        contextual_spell_included(&snapshot, 2, &metadata, selector),
        Ok(true)
    );
    snapshot.ability_recasts_received = false;
    assert_eq!(
        contextual_spell_included(&snapshot, 2, &metadata, selector),
        Err(ContextSpellUnavailable::AbilityReceipt)
    );
    assert_eq!(
        contextual_spell_included(&snapshot, 2, &metadata, ContextMagicSelector::Trust),
        Ok(false)
    );
}
#[test]
pub(super) fn contextual_blue_unknown_is_demanded_only_after_earlier_predicates_and_in_range() {
    let mut snapshot = filter_snapshot();
    let mut metadata = filter_metadata();
    metadata.magic_type = ffxi_dat::spell_info::MagicType::BlueMagic;
    metadata.required_levels_by_job = [65535; 24];
    metadata.required_levels_by_job[16] = 42;
    let selector = ContextMagicSelector::AllExceptTrust;
    assert_eq!(
        contextual_spell_included(&snapshot, 513, &metadata, selector),
        Ok(false)
    );
    snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
        main_job: 16,
        main_level: 42,
        sub_job: 0,
        sub_level: 0,
    });
    assert_eq!(
        contextual_spell_included(&snapshot, 513, &metadata, selector),
        Err(ContextSpellUnavailable::BlueMagicSelection)
    );
    assert_eq!(
        contextual_spell_included(&snapshot, 736, &metadata, selector),
        Ok(true)
    );
    metadata.cost_restriction_flags = 8;
    assert_eq!(
        contextual_spell_included(&snapshot, 736, &metadata, selector),
        Ok(false)
    );
    snapshot.received_clistatus_jobs.as_mut().unwrap().main_job = 24;
    assert_eq!(
        contextual_spell_included(&snapshot, 736, &metadata, selector),
        Err(ContextSpellUnavailable::Jobs)
    );
}

#[test]
pub(super) fn contextual_blue_reads_qualified_main_sub_slots_without_empty_sentinels() {
    use kuluu_snapshot::{
        BlueMagicTableSource as Table, CurrentJobOrigin, CurrentJobPair, SelfBlueMagicSources,
    };
    let mut snapshot = filter_snapshot();
    snapshot.stage = Stage::InZone;
    snapshot.self_char_id = Some(7);
    snapshot.zone_id = Some(231);
    snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
        main_job: 16,
        main_level: 99,
        sub_job: 16,
        sub_level: 99,
    });
    let mut metadata = filter_metadata();
    metadata.magic_type = ffxi_dat::spell_info::MagicType::BlueMagic;
    metadata.required_levels_by_job = [65535; 24];
    metadata.required_levels_by_job[16] = 1;
    let selector = ContextMagicSelector::AllExceptTrust;
    snapshot.self_blue_magic_sources = Some(SelfBlueMagicSources {
        self_id: 7,
        zone_id: 231,
        epoch: 3,
        revision: 1,
        jobs: Some(CurrentJobPair {
            main: 16,
            sub: 16,
            origin: CurrentJobOrigin::Login,
        }),
        tables: [
            Table::ReceivedBlue {
                selected: [0; 20],
                opaque_prefix: None,
            },
            Table::ReceivedBlue {
                selected: [1; 20],
                opaque_prefix: None,
            },
        ],
    });
    assert_eq!(
        contextual_spell_included(&snapshot, 512, &metadata, selector),
        Ok(true)
    );
    assert_eq!(
        contextual_spell_included(&snapshot, 513, &metadata, selector),
        Ok(false)
    );
    let jobs = snapshot.received_clistatus_jobs.unwrap();
    assert_eq!(blue_spell_set(&snapshot, 512, jobs), Ok(Some(true)));
    assert_eq!(blue_spell_set(&snapshot, 513, jobs), Ok(Some(false)));
    assert_eq!(blue_spell_set(&snapshot, 1, jobs), Ok(None));
    assert!(blue_spell_unavailable(&snapshot, 513, jobs));
    assert!(!blue_spell_unavailable(&snapshot, 512, jobs));
    snapshot.received_self_status_effects = Some([None; 32]);
    assert!(blue_spell_unavailable(&snapshot, 737, jobs));
    snapshot.received_self_status_effects = Some([Some(485); 32]);
    assert!(!blue_spell_unavailable(&snapshot, 737, jobs));
    let mut other = jobs;
    (other.main_job, other.sub_job) = (1, 3);
    assert_eq!(blue_spell_set(&snapshot, 513, other), Ok(None));
    snapshot.self_blue_magic_sources.as_mut().unwrap().tables[0] = Table::ReceivedBlue {
        selected: std::array::from_fn(|slot| if slot == 19 { 223 } else { 255 }),
        opaque_prefix: None,
    };
    assert_eq!(
        contextual_spell_included(&snapshot, 735, &metadata, selector),
        Ok(true)
    );
    assert_eq!(
        contextual_spell_included(&snapshot, 513, &metadata, selector),
        Ok(false)
    );
    snapshot.received_clistatus_jobs.as_mut().unwrap().main_job = 1;
    snapshot
        .self_blue_magic_sources
        .as_mut()
        .unwrap()
        .jobs
        .as_mut()
        .unwrap()
        .main = 1;
    assert_eq!(
        contextual_spell_included(&snapshot, 513, &metadata, selector),
        Ok(true)
    );
    snapshot.self_blue_magic_sources.as_mut().unwrap().tables[1] = Table::Unknown;
    assert_eq!(
        contextual_spell_included(&snapshot, 513, &metadata, selector),
        Err(ContextSpellUnavailable::BlueMagicSelection)
    );
    snapshot.self_blue_magic_sources.as_mut().unwrap().tables[1] = Table::InitializedMarkerZero;
    assert_eq!(
        contextual_spell_included(&snapshot, 512, &metadata, selector),
        Ok(true)
    );
    snapshot
        .self_blue_magic_sources
        .as_mut()
        .unwrap()
        .jobs
        .as_mut()
        .unwrap()
        .sub = 1;
    assert_eq!(
        contextual_spell_included(&snapshot, 512, &metadata, selector),
        Err(ContextSpellUnavailable::BlueMagicSelection)
    );
    snapshot
        .self_blue_magic_sources
        .as_mut()
        .unwrap()
        .jobs
        .as_mut()
        .unwrap()
        .sub = 16;
    snapshot.self_blue_magic_sources.as_mut().unwrap().zone_id = 232;
    assert_eq!(
        contextual_spell_included(&snapshot, 512, &metadata, selector),
        Err(ContextSpellUnavailable::BlueMagicSelection)
    );
    // Omission affects only the demand-driven Blue branch.
    snapshot.self_blue_magic_sources = None;
    snapshot.received_clistatus_jobs = filter_snapshot().received_clistatus_jobs;
    assert_eq!(
        contextual_spell_included(&snapshot, 2, &filter_metadata(), selector),
        Ok(true)
    );
}

#[test]
pub(super) fn blue_source_revision_retires_contextual_pages_without_clearing_root_pages() {
    use kuluu_snapshot::{BlueMagicTableSource, SelfBlueMagicSources};
    let mut snapshot = filter_snapshot();
    snapshot.stage = Stage::InZone;
    snapshot.self_char_id = Some(7);
    snapshot.zone_id = Some(231);
    snapshot.self_blue_magic_sources = Some(SelfBlueMagicSources {
        self_id: 7,
        zone_id: 231,
        epoch: 5,
        revision: 1,
        jobs: None,
        tables: [BlueMagicTableSource::Unknown, BlueMagicTableSource::Unknown],
    });
    let mut providers = MenuProviders::default();
    providers.register(MenuRoute::Magic, MAGIC).unwrap();
    let mut state = MagicState::default();
    let mut models = CatalogueModels::default();
    invalidate_contextual_magic_sources(&snapshot, &mut state, &mut providers, &mut models);
    let root = MagicCategory::White.page();
    let contextual = kuluu_render::hud::world_commands::MAGIC_ALL;
    publish_page(
        &mut providers,
        MenuRoute::Magic,
        MAGIC,
        root,
        "Root",
        vec![],
    );
    publish_page(
        &mut providers,
        MenuRoute::Magic,
        MAGIC,
        contextual,
        "Context",
        vec![],
    );
    let before = providers
        .projection(MenuRoute::Magic, contextual)
        .unwrap()
        .key;
    invalidate_contextual_magic_sources(&snapshot, &mut state, &mut providers, &mut models);
    assert_eq!(
        providers
            .projection(MenuRoute::Magic, contextual)
            .unwrap()
            .key,
        before
    );
    snapshot.self_blue_magic_sources.as_mut().unwrap().revision += 1;
    invalidate_contextual_magic_sources(&snapshot, &mut state, &mut providers, &mut models);
    assert!(providers.projection(MenuRoute::Magic, contextual).is_none());
    assert!(providers.projection(MenuRoute::Magic, root).is_some());
    publish_page(
        &mut providers,
        MenuRoute::Magic,
        MAGIC,
        contextual,
        "Context",
        vec![],
    );
    assert_ne!(
        providers
            .projection(MenuRoute::Magic, contextual)
            .unwrap()
            .key,
        before
    );
    snapshot.self_blue_magic_sources = None;
    invalidate_contextual_magic_sources(&snapshot, &mut state, &mut providers, &mut models);
    assert!(providers.projection(MenuRoute::Magic, contextual).is_none());
    assert!(providers.projection(MenuRoute::Magic, root).is_some());
}

#[test]
pub(super) fn blue_magic_source_omission_keeps_mixed_whm_rows_and_preserves_unavailable_blue_pages()
{
    use kuluu_snapshot::{
        BlueMagicTableSource, CurrentJobOrigin, CurrentJobPair, SelfBlueMagicSources,
    };
    let mut snapshot = filter_snapshot();
    snapshot.stage = Stage::InZone;
    snapshot.self_char_id = Some(7);
    snapshot.zone_id = Some(231);
    snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
        main_job: 16,
        main_level: 99,
        sub_job: 3,
        sub_level: 49,
    });
    let white = filter_metadata();
    let mut blue_magic = filter_metadata();
    blue_magic.magic_type = ffxi_dat::spell_info::MagicType::BlueMagic;
    blue_magic.required_levels_by_job = [65535; 24];
    blue_magic.required_levels_by_job[16] = 1;
    for source in [
        None,
        Some(SelfBlueMagicSources {
            self_id: 7,
            zone_id: 231,
            epoch: 1,
            revision: 1,
            jobs: Some(CurrentJobPair {
                main: 16,
                sub: 3,
                origin: CurrentJobOrigin::Login,
            }),
            tables: [BlueMagicTableSource::Unknown, BlueMagicTableSource::Unknown],
        }),
    ] {
        snapshot.self_blue_magic_sources = source;
        let spells = [Ok((2, &white)), Ok((513, &blue_magic))];
        let members =
            contextual_spell_members(&snapshot, spells, ContextMagicSelector::AllExceptTrust)
                .unwrap();
        assert_eq!(members.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [2]);
        assert!(matches!(
            contextual_spell_members(
                &snapshot,
                spells,
                ContextMagicSelector::Category(MagicCategory::Blue)
            ),
            Err(ContextSpellUnavailable::BlueMagicSelection)
        ));
    }
    snapshot.self_blue_magic_sources.as_mut().unwrap().tables[0] =
        BlueMagicTableSource::ReceivedBlue {
            selected: [0; 20],
            opaque_prefix: None,
        };
    let spells = [Ok((2, &white)), Ok((513, &blue_magic))];
    assert!(contextual_spell_members(
        &snapshot,
        spells,
        ContextMagicSelector::Category(MagicCategory::Blue)
    )
    .unwrap()
    .is_empty());
    snapshot.ability_recasts_received = false;
    assert!(matches!(
        contextual_spell_members(&snapshot, spells, ContextMagicSelector::AllExceptTrust),
        Err(ContextSpellUnavailable::AbilityReceipt)
    ));
}

#[test]
pub(super) fn blue_context_reducer_to_snapshot_preserves_main_selection_across_duplicate_zone_notice(
) {
    use kuluu_session::state::{AgentEvent, SessionState};
    use kuluu_snapshot::{
        BlueMagicTableSource, CurrentJobOrigin, CurrentJobPair, SelfBlueMagicSources,
    };
    let mut state = SessionState {
        char_id: Some(7),
        zone_id: Some(231),
        stage: kuluu_session::state::Stage::InZone,
        ..Default::default()
    };
    state.apply_event(&AgentEvent::BlueMagicContextStarted {
        context: 42,
        self_id: 7,
    });
    let receipt = AgentEvent::SelfBlueMagicSource {
        zone_id: 231,
        source: Box::new(SelfBlueMagicSources {
            self_id: 7,
            zone_id: 231,
            epoch: 42,
            revision: 2,
            jobs: Some(CurrentJobPair {
                main: 16,
                sub: 1,
                origin: CurrentJobOrigin::JobInfo,
            }),
            tables: [
                BlueMagicTableSource::ReceivedBlue {
                    selected: [1; 20],
                    opaque_prefix: None,
                },
                BlueMagicTableSource::Unknown,
            ],
        }),
    };
    assert!(state.apply_event(&receipt));
    state.apply_event(&AgentEvent::ZoneChanged {
        from: Some(231),
        to: 231,
        myroom: None,
        mog_zone_flag: false,
    });
    state.stage = kuluu_session::state::Stage::InZone;
    let mut snapshot = kuluu_session::wire_translate::state_to_snapshot(&state);
    snapshot.ability_recasts_received = true;
    snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
        main_job: 16,
        main_level: 99,
        sub_job: 1,
        sub_level: 1,
    });
    let mut metadata = filter_metadata();
    metadata.required_levels_by_job[16] = 1;
    assert_eq!(
        contextual_spell_included(
            &snapshot,
            513,
            &metadata,
            ContextMagicSelector::AllExceptTrust
        ),
        Ok(true)
    );
    state.apply_event(&AgentEvent::StageChanged {
        stage: kuluu_session::state::Stage::Zoning,
    });
    assert!(!state.apply_event(&receipt));
    assert!(kuluu_session::wire_translate::state_to_snapshot(&state)
        .self_blue_magic_sources
        .is_none());
}

#[derive(Resource, Default)]
pub(super) struct Probe {
    pub(super) key: Option<Key>,
    pub(super) pointer: Option<MenuRowSelection>,
    pub(super) consumed: bool,
}
pub(super) fn drive(
    mut probe: ResMut<Probe>,
    mut bridge: ProviderMenuBridge,
    mut mode: ResMut<InputMode>,
    dynamic: Res<kuluu_render::hud::menu::DynamicMenu>,
    mut scene: ResMut<SceneState>,
    mut target: ResMut<Target>,
    cmd: Res<CommandTx>,
) {
    probe.consumed = false;
    if let InputMode::Menu(stack) = &mut *mode {
        if let Some(selection) = probe.pointer.take() {
            probe.consumed = bridge.pointer(stack, Some(selection));
        }
        if let Some(key) = probe.key.take() {
            let result = bridge.key(&key, &Bindings::default(), stack, &dynamic);
            probe.consumed = result.is_some();
            if let Some(Some(next)) = result {
                *mode = next;
            }
        }
    } else if let InputMode::SubTarget(state) = &mut *mode {
        if let Some(key) = probe.key.take() {
            assert!(bridge.target_origin_valid(state.provider_origin.as_ref(), &scene.snapshot));
            let entities = scene.snapshot.entities.clone();
            if let Some(next) = handle_sub_target_key(
                &key,
                &Bindings::default(),
                state,
                &mut scene,
                &entities,
                &cmd.0,
                None,
                &mut target,
                &mut false,
            ) {
                *mode = next;
            }
        }
    }
}
pub(super) fn catalogue_app(
    input: bool,
    magic: bool,
    abilities: bool,
) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin))
        .init_state::<AppPhase>()
        .init_resource::<SceneState>()
        .init_resource::<InputMode>()
        .init_resource::<Target>()
        .insert_resource(CommandTx(tx))
        .init_resource::<Probe>()
        .add_plugins(MenuNavigationPlugin);
    if input {
        app.add_plugins(NativeProviderMenuInputPlugin);
    }
    if magic {
        app.add_plugins(MagicMenuPlugin);
    }
    if abilities {
        app.add_plugins(AbilityMenuPlugin);
    }
    app.add_systems(
        Update,
        drive
            .in_set(NativeProviderMenuSet::Dispatch)
            .after(MenuNavigationSet::Input),
    );
    app.world_mut()
        .resource_mut::<NextState<AppPhase>>()
        .set(AppPhase::InGame);
    app.update();
    (app, rx)
}
pub(super) fn root(app: &mut App, label: &str) {
    let mut stack = MenuStack::root();
    stack.current_mut().unwrap().cursor = kuluu_render::hud::menu::root_entries()
        .iter()
        .position(|entry| *entry == label)
        .unwrap();
    app.insert_resource(InputMode::Menu(stack));
}
pub(super) fn press(app: &mut App, key: Key) {
    app.world_mut().resource_mut::<Probe>().key = Some(key);
    app.update();
}
pub(super) fn kind(app: &App) -> Option<MenuKind> {
    match app.world().resource::<InputMode>() {
        InputMode::Menu(stack) => stack.current().map(|level| level.kind),
        _ => None,
    }
}
pub(super) fn selection(app: &App) -> MenuRowSelection {
    let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
        panic!("menu expected");
    };
    let level = stack.current().unwrap();
    let MenuKind::Provided { route, page } = level.kind else {
        panic!("provided page expected");
    };
    let projection = app
        .world()
        .resource::<MenuProviders>()
        .projection(route, page)
        .unwrap();
    MenuRowSelection {
        projection: projection.key,
        row: projection.rows[level.cursor].id,
    }
}
#[test]
pub(super) fn packet_family_joins_are_bounded_and_keep_text_and_metadata_types_distinct() {
    let mut count = 0;
    for (category, limit, base) in [
        (AbilityCategory::Weapon, 512, 0),
        (AbilityCategory::Job, 512, 512),
        (AbilityCategory::Pet, 512, 1024),
        (AbilityCategory::Traits, 256, 1536),
    ] {
        for raw in 0..limit {
            let joined = command_row_namespaces(category, raw).unwrap();
            assert_eq!(joined.text, CommandOrdinal(base + raw));
            assert_eq!(joined.metadata, CatalogueCommandMetadataId(base + raw));
            count += 1;
        }
        assert!(command_row_namespaces(category, limit).is_none());
        assert!(command_row_namespaces(category, u16::MAX).is_none());
    }
    assert_eq!(count, 1792);
    assert!(command_row_namespaces(AbilityCategory::Mount, 0).is_none());
    assert!(command_row_namespaces(AbilityCategory::Ranged, 0).is_none());
}
/// The job abilities of a level 99 White Mage. A row whose icon cannot be
/// prepared must not remove the page.
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
pub(super) fn canonical_a_row_with_an_undrawable_icon_keeps_the_job_abilities_page() {
    let (mut app, _rx) = canonical_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .job_abilities_known = vec![18, 74, 245, 246, 270, 271, 325];
    app.update();
    let providers = app.world().resource::<MenuProviders>();
    let labels: Vec<&str> = providers
        .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
        .expect("the Job Abilities page")
        .rows
        .iter()
        .map(|row| row.label.as_str())
        .collect();
    assert_eq!(
        labels,
        [
            "Benediction",
            "Divine Seal",
            "Afflatus Solace",
            "Afflatus Misery",
            "Divine Caress",
            "Sacrosanctity",
            "Asylum"
        ]
    );
    let root = providers
        .projection(MenuRoute::Abilities, MenuPageId::ROOT)
        .expect("the category list");
    assert!(
        root.rows
            .iter()
            .find(|row| row.label == AbilityCategory::Job.label())
            .expect("the Job Abil. row")
            .enabled
    );
}

/// Phantom Roll and Quick Draw are group rows; their members nest in the
/// list each opens, and a group with no members opens an empty list
/// (reference pairs in kuluu-next-zdd.29.64).
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified catalogue and UI assets"]
pub(super) fn canonical_group_rows_open_child_lists_and_an_empty_group_stays_a_group() {
    let (mut app, _rx) = canonical_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .job_abilities_known = vec![97, 105, 114, 123, 124, 125, 126, 127];
    app.update();
    let providers = app.world().resource::<MenuProviders>();
    let job = providers
        .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
        .expect("the Job Abilities page");
    let labels: Vec<&str> = job.rows.iter().map(|row| row.label.as_str()).collect();
    assert_eq!(labels, ["Phantom Roll", "Double-Up", "Quick Draw"]);
    assert_eq!(job.rows[0].action, MenuRowAction::OpenPage(group_page(97)));
    assert_eq!(job.rows[1].action, MenuRowAction::Domain(MenuActionId(123)));
    let members = |page| -> Vec<String> {
        providers
            .projection(MenuRoute::Abilities, page)
            .expect("the group list")
            .rows
            .iter()
            .map(|row| row.label.clone())
            .collect()
    };
    assert_eq!(members(group_page(97)), ["Chaos Roll", "Corsair's Roll"]);
    assert_eq!(
        members(group_page(124)),
        ["Fire Shot", "Ice Shot", "Wind Shot"]
    );
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .job_abilities_known = vec![97, 123];
    app.update();
    let providers = app.world().resource::<MenuProviders>();
    assert!(providers
        .projection(MenuRoute::Abilities, group_page(97))
        .expect("the empty group list")
        .rows
        .is_empty());
    let models = app.world().resource::<CatalogueModels>();
    assert_eq!(
        models.abilities[&group_page(97)].empty,
        "No abilities available."
    );
    assert!(providers
        .projection(MenuRoute::Abilities, group_page(124))
        .is_none());
}

/// A stratagem shows Charge and Next from the group timer; a plain job
/// ability shows Next alone (reference pairs in kuluu-next-zdd.29.65, SCH99).
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified catalogue and UI assets"]
pub(super) fn canonical_stratagems_show_a_charge_row_and_other_abilities_do_not() {
    let (mut app, _rx) = canonical_app();
    let now = kuluu_snapshot::recast_now_unix();
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.job_abilities_known = vec![210, 223, 215, 216];
        scene.snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 20,
            main_level: 99,
            sub_job: 3,
            sub_level: 49,
        });
    }
    app.update();
    let counters = |app: &App, page| {
        app.world().resource::<CatalogueModels>().abilities[&page]
            .counters
            .clone()
    };
    assert_eq!(
        counters(&app, group_page(223)),
        [CatalogueCounter::Charge(5), CatalogueCounter::Next(0)]
    );
    assert_eq!(
        counters(&app, AbilityCategory::Job.page()),
        [CatalogueCounter::Next(0)]
    );
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .ability_recasts = vec![(231, now + 100)];
    app.update();
    let state = counters(&app, group_page(223));
    assert!(matches!(
        state[..],
        [CatalogueCounter::Charge(2), CatalogueCounter::Next(3..=4)]
    ));
    // A job change drops the Charge row without a new recast packet.
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
        main_job: 3,
        main_level: 99,
        sub_job: 4,
        sub_level: 49,
    });
    app.update();
    assert!(counters(&app, group_page(223))
        .iter()
        .all(|counter| !matches!(counter, CatalogueCounter::Charge(_))));
}

#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
pub(super) fn canonical_command_icons_use_real_namespaces_without_changing_raw_actions_or_sibling_pages(
) {
    use ffxi_dat::catalogue_icons::{CatalogueIconFamily, CatalogueIconOption};
    let (mut app, mut rx) = canonical_app();
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.job_traits_known = Some(vec![23]);
        scene.snapshot.weaponskills_known = vec![32];
        scene.snapshot.pet_abilities_known = vec![0, 16];
        // The Pet Command list shows only while a pet is out.
        scene.snapshot.self_pet_targid = Some(0x0111);
    }
    app.update();
    let art = app
        .world()
        .resource::<kuluu_render::catalogue_art::CatalogueArt>();
    for (category, raw, full, label) in [
        (AbilityCategory::Job, 16, 528, "Mighty Strikes"),
        (AbilityCategory::Weapon, 32, 32, "Fast Blade"),
        (AbilityCategory::Pet, 0, 1024, "Healing Ruby"),
        (AbilityCategory::Pet, 16, 1040, "Moonlit Charge"),
    ] {
        let row = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Abilities, category.page())
            .unwrap()
            .rows
            .iter()
            .find(|row| row.id == MenuRowId(full))
            .unwrap();
        assert_eq!(row.label, label);
        // A Pet Command row sends 512 plus the pet bit, as /pet does.
        let action = if category == AbilityCategory::Pet {
            512 + raw
        } else {
            raw
        };
        assert_eq!(row.action, MenuRowAction::Domain(MenuActionId(action)));
        let selectors = app.world().resource::<CatalogueModels>().abilities[&category.page()]
            .icons
            .as_ref()
            .unwrap()[&row.id];
        assert_eq!(
            selectors,
            art.command_selectors(CommandOrdinal(full as u16)).unwrap()
        );
    }
    let mighty = art.command_selectors(CommandOrdinal(528)).unwrap();
    assert_eq!((mighty.primary, mighty.alternate), (40, 66));
    assert_eq!(
        mighty
            .resolve(Some(CatalogueIconOption::Alternate))
            .unwrap()
            .family,
        CatalogueIconFamily::Magiconw
    );
    assert_eq!(
        art.command_icon(CommandOrdinal(528), Some(CatalogueIconOption::Alternate))
            .unwrap()
            .parts()
            .len(),
        1
    );
    assert_eq!(
        app.world().resource::<CatalogueModels>().abilities[&AbilityCategory::Traits.page()]
            .icons
            .as_ref()
            .unwrap()[&MenuRowId(1559)],
        art.command_selectors(CommandOrdinal(1559)).unwrap()
    );
    assert_eq!(
        app.world().resource::<CatalogueModels>().magic[&MagicCategory::White.page()]
            .icons
            .as_ref()
            .unwrap()[&MenuRowId(1)],
        app.world()
            .resource::<OriginalSpellCatalog>()
            .catalog()
            .unwrap()
            .metadata(SpellId(1))
            .unwrap()
            .icon_selectors()
    );
    let before = app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
        .unwrap()
        .key;
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .job_abilities_known = vec![512];
    app.update();
    let providers = app.world().resource::<MenuProviders>();
    assert!(providers
        .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
        .is_none());
    assert!(providers
        .resolve(MenuRowSelection {
            projection: before,
            row: MenuRowId(528)
        })
        .is_err());
    for category in [
        AbilityCategory::Traits,
        AbilityCategory::Pet,
        AbilityCategory::Weapon,
    ] {
        assert!(providers
            .projection(MenuRoute::Abilities, category.page())
            .is_some());
    }
    assert!(providers
        .projection(MenuRoute::Magic, MagicCategory::White.page())
        .is_some());
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .job_abilities_known = vec![16];
    app.update();
    assert_ne!(
        app.world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
            .unwrap()
            .key,
        before
    );
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
pub(super) fn canonical_missing_magic_icon_falls_back_for_its_child_and_restoration_retires_old_keys(
) {
    use ffxi_dat::catalogue_icons::CatalogueIconOption;
    let (mut app, mut rx) = canonical_app();
    let before = app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Magic, MagicCategory::White.page())
        .unwrap()
        .key;
    let selectors = app
        .world()
        .resource::<OriginalSpellCatalog>()
        .catalog()
        .unwrap()
        .metadata(SpellId(1))
        .unwrap()
        .icon_selectors();
    let image = app
        .world()
        .resource::<kuluu_render::catalogue_art::CatalogueArt>()
        .icon(selectors, Some(CatalogueIconOption::Alternate))
        .unwrap()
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
    let providers = app.world().resource::<MenuProviders>();
    let fallback = providers
        .projection(MenuRoute::Magic, MagicCategory::White.page())
        .unwrap();
    assert_eq!(fallback.presentation.surface, MenuSurface::Generic);
    let fallback = fallback.key;
    assert!(providers
        .projection(
            MenuRoute::Magic,
            sort_page(MagicCategory::White, MagicSortPage::Options)
        )
        .is_none());
    let root = providers
        .projection(MenuRoute::Magic, MenuPageId::ROOT)
        .unwrap();
    assert_eq!(root.presentation.surface, MenuSurface::FeatureOwned);
    assert!(root.rows.iter().all(|row| row.enabled));
    assert!(providers
        .projection(MenuRoute::Magic, MagicCategory::Trust.page())
        .is_some());
    assert!(providers
        .resolve(MenuRowSelection {
            projection: before,
            row: MenuRowId(1)
        })
        .is_err());
    app.world_mut()
        .resource_mut::<Assets<Image>>()
        .insert(image.id(), saved)
        .unwrap();
    app.update();
    let providers = app.world().resource::<MenuProviders>();
    let after = providers
        .projection(MenuRoute::Magic, MagicCategory::White.page())
        .unwrap();
    assert_eq!(after.presentation.surface, MenuSurface::FeatureOwned);
    let after = after.key;
    assert_ne!(before, after);
    assert_ne!(fallback, after);
    assert!(
        providers
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .unwrap()
            .rows[0]
            .enabled
    );
    assert!(providers
        .resolve(MenuRowSelection {
            projection: before,
            row: MenuRowId(1)
        })
        .is_err());
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
pub(super) fn canonical_required_counter_glyph_image_loss_falls_back_and_restore_rejects_stale_input(
) {
    let (mut app, mut rx) = canonical_app();
    root(&mut app, "Magic");
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    let stale = selection(&app);
    let image = app
        .world()
        .resource::<kuluu_render::catalogue_art::CatalogueArt>()
        .glyph('8')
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
    let white = MenuKind::Provided {
        route: MenuRoute::Magic,
        page: MagicCategory::White.page(),
    };
    assert_eq!(kind(&app), Some(white));
    let providers = app.world().resource::<MenuProviders>();
    assert_eq!(providers.owner(MenuRoute::Magic), Some(MAGIC));
    assert_eq!(
        providers
            .projection(MenuRoute::Magic, MagicCategory::White.page())
            .unwrap()
            .presentation
            .surface,
        MenuSurface::Generic
    );
    assert!(
        providers
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .unwrap()
            .rows[0]
            .enabled
    );
    assert!(providers.resolve(stale).is_err());
    assert!(rx.try_recv().is_err());
    app.world_mut()
        .resource_mut::<Assets<Image>>()
        .insert(image.id(), saved)
        .unwrap();
    app.update();
    assert_eq!(kind(&app), Some(white));
    assert_eq!(
        app.world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Magic, MagicCategory::White.page())
            .unwrap()
            .presentation
            .surface,
        MenuSurface::FeatureOwned
    );
    assert_ne!(selection(&app).projection, stale.projection);
    app.world_mut().resource_mut::<Probe>().pointer = Some(stale);
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::Menu(_)
    ));
    assert!(rx.try_recv().is_err());
}
#[test]
pub(super) fn authored_options_require_the_actual_qualified_binding_without_remapping_inputs() {
    use kuluu_render::keybinds::{KeyBind, Modifiers, Preset};
    assert!(qualified_sort_binding(&Preset::Standard.bindings()));
    assert!(!qualified_sort_binding(&Preset::Compact2.bindings()));
    let mut custom =
        Bindings::from_pairs([(Action::SelectActiveWindow, KeyBind::new(KeyCode::KeyG))]);
    assert!(!qualified_sort_binding(&custom));
    assert_eq!(custom.key_label(Action::SelectActiveWindow), Some("G"));
    custom.insert(
        Action::SelectActiveWindow,
        KeyBind {
            key: KeyCode::NumpadAdd,
            mods: Modifiers::CTRL,
        },
    );
    assert!(!qualified_sort_binding(&custom));
    assert!(!qualified_sort_binding(&Bindings::empty()));
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
pub(super) fn canonical_art_capability_loss_invalidates_origins_with_qualified_icon_mappings() {
    let (mut app, mut rx) = canonical_app();
    let providers = app.world().resource::<MenuProviders>();
    assert!(providers
        .projection(MenuRoute::Abilities, AbilityCategory::Job.page())
        .is_some());
    assert!(
        app.world().resource::<CatalogueModels>().abilities[&AbilityCategory::Job.page()]
            .icons
            .as_ref()
            .unwrap()
            .contains_key(&MenuRowId(528))
    );
    assert!(
        app.world().resource::<CatalogueModels>().magic[&MagicCategory::White.page()]
            .icons
            .as_ref()
            .unwrap()
            .contains_key(&MenuRowId(1))
    );
    root(&mut app, "Magic");
    press(&mut app, Key::Enter);
    press(&mut app, Key::Enter);
    let old = selection(&app);
    app.world_mut()
        .resource_mut::<kuluu_render::hud::catalogue_menu::CatalogueAppearance>()
        .icon_option = None;
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .owner(MenuRoute::Magic)
        .is_some());
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .resolve(old)
        .is_err());
    assert!(rx.try_recv().is_err());
    app.world_mut()
        .resource_mut::<kuluu_render::hud::catalogue_menu::CatalogueAppearance>()
        .icon_option = Some(ffxi_dat::catalogue_icons::CatalogueIconOption::Alternate);
    app.update();
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Magic, MenuPageId::ROOT)
        .is_some());
    app.world_mut()
        .remove_resource::<kuluu_render::catalogue_panel_gate::CataloguePanelGateAvailable>();
    app.update();
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::Magic, MenuPageId::ROOT)
        .is_none());
    assert!(rx.try_recv().is_err());
}
#[test]
pub(super) fn installed_unready_catalogues_consume_enter_and_omission_preserves_legacy_roots() {
    let (mut app, mut rx) = catalogue_app(true, true, true);
    for (route, label) in [
        (MenuRoute::Magic, "Magic"),
        (MenuRoute::Abilities, "Abilities"),
    ] {
        root(&mut app, label);
        press(&mut app, Key::Enter);
        assert_eq!(
            app.world().resource::<MenuProviders>().owner(route),
            Some(if route == MenuRoute::Magic {
                MAGIC
            } else {
                ABILITIES
            })
        );
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(route, MenuPageId::ROOT)
            .is_none());
        assert_eq!(kind(&app), Some(MenuKind::Root));
        assert!(app.world().resource::<Probe>().consumed);
        assert!(rx.try_recv().is_err());
    }
    let (mut omitted, _) = catalogue_app(false, true, true);
    root(&mut omitted, "Magic");
    press(&mut omitted, Key::Enter);
    assert!(!omitted.world().resource::<Probe>().consumed);
    let (mut omitted, _) = catalogue_app(true, false, false);
    root(&mut omitted, "Abilities");
    press(&mut omitted, Key::Enter);
    assert!(!omitted.world().resource::<Probe>().consumed);
}
#[test]
pub(super) fn capabilities_and_retained_membership_do_not_synthesize_readiness() {
    let presenter = CataloguePresentationAvailable {
        magic: true,
        abilities: false,
    };
    let cursor = CatalogueCursorReady(true);
    let anchor = CatalogueChatAnchor {
        revision: 1,
        geometry: Some(CatalogueChatGeometry {
            viewport: Vec2::new(1280.0, 720.0),
            exposed_top: None,
            collapsed_bottom: 704.0,
        }),
    };
    assert!(presentation_ready(
        MenuRoute::Magic,
        Some(&presenter),
        Some(&cursor),
        Some(&anchor),
        true
    ));
    for (p, c, a, input) in [
        (None, Some(&cursor), Some(&anchor), true),
        (Some(&presenter), None, Some(&anchor), true),
        (Some(&presenter), Some(&cursor), None, true),
        (Some(&presenter), Some(&cursor), Some(&anchor), false),
    ] {
        assert!(!presentation_ready(MenuRoute::Magic, p, c, a, input));
    }
    assert!(!presentation_ready(
        MenuRoute::Abilities,
        Some(&presenter),
        Some(&cursor),
        Some(&anchor),
        true
    ));
    let mut order = vec![2, 1];
    reconcile_order(&mut order, &[1, 2, 3]);
    assert_eq!(order, [2, 1, 3]);
    reconcile_order(&mut order, &[1, 3]);
    assert_eq!(order, [1, 3]);
}
/// A learned spell stays last after the reset a zone change makes
/// (docs/blue-magic-learning-paired-observations-implement-0e8f-w46-20261224.json).
#[test]
pub(super) fn a_learned_spell_stays_last_after_the_state_resets() {
    let mut state = MagicState::default();
    reconcile_order(&mut state.order, &[576, 578]);
    reconcile_order(&mut state.order, &[576, 577, 578]);
    state.order_owner = Some(7);
    state.reset();
    reconcile_order(&mut state.order, &[576, 577, 578]);
    assert_eq!(state.order, [576, 578, 577]);
    assert_eq!(state.order_owner, Some(7));
}
/// The retained list appends newly known ids last and closes gaps, so the
/// history C -> A -> WAR99/WHM37 -> B reproduces the four recorded lists
/// (kuluu-next-f6s0.90, docs/ability-list-order-aix-dat-20261219.md).
#[test]
pub(super) fn job_ability_order_follows_learn_history() {
    const MIGHTY_STRIKES: u16 = 16;
    const BENEDICTION: u16 = 18;
    const BERSERK: u16 = 31;
    const WARCRY: u16 = 32;
    const DEFENDER: u16 = 33;
    const AGGRESSOR: u16 = 34;
    const PROVOKE: u16 = 35;
    const DIVINE_SEAL: u16 = 74;
    const RETALIATION: u16 = 226;
    const SOLACE: u16 = 245;
    const RESTRAINT: u16 = 252;
    const BLOOD_RAGE: u16 = 267;
    const MISERY: u16 = 246;
    const DIVINE_CARESS: u16 = 270;
    const SACROSANCTITY: u16 = 271;
    const BRAZEN_RUSH: u16 = 323;
    const ASYLUM: u16 = 325;
    let mut order = Vec::new();
    // C: WHM99/WHM49 from an empty list.
    reconcile_order(
        &mut order,
        &[
            ASYLUM,
            SACROSANCTITY,
            DIVINE_CARESS,
            MISERY,
            SOLACE,
            DIVINE_SEAL,
            BENEDICTION,
        ],
    );
    assert_eq!(
        order,
        [
            BENEDICTION,
            DIVINE_SEAL,
            SOLACE,
            MISERY,
            DIVINE_CARESS,
            SACROSANCTITY,
            ASYLUM
        ]
    );
    // A: WAR99/NIN37 removes every WHM entry and appends the WAR set by id.
    let war = [
        BRAZEN_RUSH,
        BLOOD_RAGE,
        RESTRAINT,
        RETALIATION,
        PROVOKE,
        AGGRESSOR,
        DEFENDER,
        WARCRY,
        BERSERK,
        MIGHTY_STRIKES,
    ];
    reconcile_order(&mut order, &war);
    assert_eq!(
        order,
        [
            MIGHTY_STRIKES,
            BERSERK,
            WARCRY,
            DEFENDER,
            AGGRESSOR,
            PROVOKE,
            RETALIATION,
            RESTRAINT,
            BLOOD_RAGE,
            BRAZEN_RUSH
        ]
    );
    // WAR99/WHM37: Divine Seal is appended last.
    let mut with_seal = war.to_vec();
    with_seal.push(DIVINE_SEAL);
    reconcile_order(&mut order, &with_seal);
    assert_eq!(order.last(), Some(&DIVINE_SEAL));
    assert_eq!(order.len(), 11);
    // B: WHM99/WAR49 drops the high WAR set, keeps Berserk..Provoke and
    // Divine Seal, then appends the rest of the WHM set by id.
    reconcile_order(
        &mut order,
        &[
            BERSERK,
            WARCRY,
            DEFENDER,
            AGGRESSOR,
            PROVOKE,
            DIVINE_SEAL,
            BENEDICTION,
            SOLACE,
            MISERY,
            DIVINE_CARESS,
            SACROSANCTITY,
            ASYLUM,
        ],
    );
    assert_eq!(
        order,
        [
            BERSERK,
            WARCRY,
            DEFENDER,
            AGGRESSOR,
            PROVOKE,
            DIVINE_SEAL,
            BENEDICTION,
            SOLACE,
            MISERY,
            DIVINE_CARESS,
            SACROSANCTITY,
            ASYLUM
        ]
    );
    // A manual move survives a reconcile with the same known set.
    order.swap(0, 11);
    let before = order.clone();
    let known = before.clone();
    reconcile_order(&mut order, &known);
    assert_eq!(order, before);
}
#[test]
pub(super) fn current_cost_uses_recorded_order_rounding_and_full_effect_ids() {
    for (base, category, flags, ids, expected) in [
        (8, 1, 0, vec![], Some(8)),
        (8, 1, 0, vec![47], Some(0)),
        (8, 1, 0, vec![229], Some(0)),
        (8, 1, 0, vec![358], Some(8)),
        (8, 1, 0, vec![359], Some(10)),
        (9, 1, 1, vec![358, 366], Some(18)),
        (9, 1, 1, vec![358, 366, 360], Some(9)),
        (9, 2, 2, vec![359, 367, 361], Some(9)),
        (9, 2, 0, vec![359], Some(9)),
        (9, 6, 0, vec![358], Some(9)),
        (9, 99, 0, vec![583], Some(14)),
        (9, 1, 0, vec![377], Some(9)),
        (8, 1, 0, vec![401], Some(8)),
        (u16::MAX, 1, 1, vec![358, 366], None),
    ] {
        let mut effects = [None; 32];
        for (slot, id) in ids.iter().enumerate() {
            effects[slot] = Some(*id);
        }
        assert_eq!(
            current_cost(base, category, flags, &effects),
            expected,
            "{ids:?}"
        );
    }
}
