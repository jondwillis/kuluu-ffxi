use super::chat_details::bypass_label;
use super::fixture::*;
use super::*;
use bevy::ecs::system::RunSystemOnce;
use WorldCommand as C;

fn route(providers: &mut MenuProviders) -> MenuProjectionKey {
    if providers.owner(MenuRoute::WorldCommands).is_none() {
        providers.register(MenuRoute::WorldCommands, OWNER).unwrap();
    }
    providers
        .publish(
            MenuRoute::WorldCommands,
            OWNER,
            MenuPageId::ROOT,
            MenuVerticalPolicy::Wrap,
            "Commands".into(),
            WorldCommand::UNTARGETED
                .into_iter()
                .map(|row| MenuProviderRow {
                    note: None,
                    id: row.id(),
                    label: row.label().into(),
                    help: String::new(),
                    enabled: true,
                    action: MenuRowAction::Domain(MenuActionId(row.id().0)),
                })
                .collect(),
        )
        .unwrap()
}

/// The session system's inputs, with the untargeted list open.
fn world() -> World {
    let mut world = World::new();
    world.init_resource::<State>();
    world.init_resource::<Target>();
    world.init_resource::<SceneState>();
    world.init_resource::<MenuProviders>();
    world.insert_resource(ProviderMenuInputAvailable);
    world.insert_resource(WorldCommandsPresentationAvailable);
    world.init_resource::<DefaultChatMode>();
    world.init_resource::<kuluu_render::hud::item_screen::ItemScreenContainer>();
    world.init_resource::<kuluu_render::hud::item_screen::ItemListViewport>();
    world.init_resource::<kuluu_render::hud::item_detail::ItemMenuFocus>();
    world
        .resource_mut::<MenuProviders>()
        .register(MenuRoute::Magic, MenuProviderId("fixture-magic"))
        .unwrap();
    world
        .resource_mut::<MenuProviders>()
        .register(MenuRoute::Abilities, MenuProviderId("fixture-abilities"))
        .unwrap();
    {
        let mut scene = world.resource_mut::<SceneState>();
        scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
        scene.snapshot.self_char_id = Some(3);
        scene.snapshot.zone_generation = 7;
    }
    route(&mut world.resource_mut::<MenuProviders>());
    let context =
        CommandsContext::observe(&world.resource::<SceneState>().snapshot, None, false, false)
            .unwrap();
    world.insert_resource(InputMode::Menu(MenuStack::commands(context)));
    world
}

/// The selector detail column of the paired reference selector, and its
/// bypass variant: nation text or hyphens and no pearl.
#[test]
fn chat_details_follow_the_reference_selector() {
    use kuluu_snapshot::{
        ChatItemMetadata, ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource,
        ChatSourceValue, SceneSnapshot, SelfChatSources,
    };
    let mut extdata = [0u8; 24];
    extdata[6..8].copy_from_slice(&[0x77, 0xF7]);
    extdata[9] = 1;
    let mut source = SelfChatSources {
        self_id: 7,
        zone_generation: 3,
        epoch: 9,
        revision: 1,
        linkshells: std::array::from_fn(|_| ChatLinkshellSource {
            reference: ChatSourceValue::initialized(ChatLinkshellReference::default()),
            item: ChatSourceValue::initialized(ChatLinkshellItem::default()),
        }),
        linkshell_bypass: ChatSourceValue::received(0),
        unity_affiliation: ChatSourceValue::received(1),
        unity_ready: ChatSourceValue::received(true),
        unity_chat_preference: ChatSourceValue::received(0),
    };
    source.linkshells[0].reference = ChatSourceValue::received(ChatLinkshellReference {
        container: 0,
        index: 1,
    });
    source.linkshells[0].item = ChatSourceValue::received(ChatLinkshellItem {
        item_number: 513,
        name: Some("Surveyls".into()),
        metadata: ChatItemMetadata::Received(extdata),
    });
    let available = [
        source.linkshell(0).unwrap(),
        source.linkshell(1).unwrap(),
        source.unity(),
    ];
    let names = UnityNames(vec!["No Unity".into(), "Pieuje".into()]);
    let mut snapshot = SceneSnapshot {
        self_char_id: Some(7),
        ..Default::default()
    };
    let mut me = super::super::text_tokens::tests::named_entity(7, "Surveyfour");
    me.char_flags.allegiance = 3;
    snapshot.entities.push(me);
    let details = chat_details(
        &SelfChatAvailability::of(source.clone()),
        available,
        Some(false),
        Some(&names),
        Some(&snapshot),
        tell_recipient(0, None, None, Some(&snapshot), Some(7)),
    );
    let ls1 = details.get(WorldChatMode::Linkshell1).unwrap();
    assert_eq!(ls1.text, "Surveyls");
    assert_eq!(ls1.tint, chat_detail_tint::LINKSHELL);
    assert_eq!(ls1.pearl, Some(pearl_colour([7, 7, 7])));
    let ls2 = details.get(WorldChatMode::Linkshell2).unwrap();
    assert_eq!((ls2.text.as_str(), ls2.pearl), ("No Linkshell", None));
    let unity = details.get(WorldChatMode::Unity).unwrap();
    assert_eq!(unity.text, "Pieuje");
    assert_eq!(unity.tint, chat_detail_tint::UNITY_INACTIVE);
    assert_eq!(details.get(WorldChatMode::Tell).unwrap().text, "Surveyfour");

    source.linkshell_bypass = ChatSourceValue::received(1);
    let details = chat_details(
        &SelfChatAvailability::of(source),
        available,
        Some(true),
        Some(&names),
        Some(&snapshot),
        None,
    );
    for mode in [WorldChatMode::Linkshell1, WorldChatMode::Linkshell2] {
        let row = details.get(mode).unwrap();
        assert_eq!((row.text.as_str(), row.pearl), ("Bastok", None));
    }
    assert_eq!(
        details.get(WorldChatMode::Unity).unwrap().tint,
        chat_detail_tint::NAME
    );
    assert!(details.get(WorldChatMode::Tell).is_none());
    assert_eq!(bypass_label(Some(2)), "San d'Oria");
    assert_eq!(bypass_label(Some(4)), "Windurst");
    assert_eq!(bypass_label(Some(9)), "------------");
    assert_eq!(bypass_label(None), "------------");
}

#[test]
fn a_new_list_retires_the_row_events_of_the_previous_one() {
    let mut world = world();
    let old = world
        .resource::<MenuProviders>()
        .projection(MenuRoute::WorldCommands, MenuPageId::ROOT)
        .unwrap()
        .key;
    world.run_system_once(session).unwrap();
    assert!(world.resource::<State>().session.is_some());
    let new = route(&mut world.resource_mut::<MenuProviders>());
    assert_ne!(old, new);
    assert!(world
        .resource::<MenuProviders>()
        .resolve(MenuRowSelection {
            projection: old,
            row: WorldCommand::Chat.id()
        })
        .is_err());
    // The open list keeps its rows on later frames.
    world.run_system_once(session).unwrap();
    assert_eq!(
        route(&mut world.resource_mut::<MenuProviders>()),
        new,
        "an open list is not retired"
    );
    assert!(matches!(world.resource::<InputMode>(), InputMode::Menu(_)));
}

#[test]
fn actor_loss_closes_only_the_commands_list() {
    let mut world = world();
    world.run_system_once(session).unwrap();
    route(&mut world.resource_mut::<MenuProviders>());
    world.resource_mut::<SceneState>().snapshot.zone_generation += 1;
    world.run_system_once(session).unwrap();
    assert!(matches!(world.resource::<InputMode>(), InputMode::World));
    assert!(world.resource::<State>().session.is_none());
    *world.resource_mut::<InputMode>() = InputMode::Chat(ChatBuffer::with_prefix("unrelated"));
    world.run_system_once(session).unwrap();
    let InputMode::Chat(buffer) = world.resource::<InputMode>() else {
        panic!("unrelated editor");
    };
    assert_eq!(buffer.text, "unrelated");
}

fn quick_rows_enabled(world: &mut World) -> Vec<(WorldCommand, bool)> {
    world.run_system_once(publish).unwrap();
    let providers = world.resource::<MenuProviders>();
    let page = providers
        .projection(MenuRoute::WorldCommands, MenuPageId::ROOT)
        .expect("Commands published");
    page.rows
        .iter()
        .map(|row| (WorldCommand::from_id(row.id).unwrap(), row.enabled))
        .collect()
}

fn publish_catalogue_root(world: &mut World, route: MenuRoute, owner: &'static str, rows: u64) {
    world
        .resource_mut::<MenuProviders>()
        .publish(
            route,
            MenuProviderId(owner),
            MenuPageId::ROOT,
            MenuVerticalPolicy::Wrap,
            "Catalogue".into(),
            (0..rows)
                .map(|id| MenuProviderRow {
                    note: None,
                    id: MenuRowId(id + 1),
                    label: format!("Row {id}"),
                    help: String::new(),
                    enabled: true,
                    action: MenuRowAction::ReadOnly,
                })
                .collect(),
        )
        .unwrap();
}

#[test]
fn magic_and_abilities_rows_follow_the_published_root_like_the_main_menu() {
    let mut world = world();
    // Unready: both owners are installed and neither ROOT is published.
    for (command, enabled) in quick_rows_enabled(&mut world) {
        let catalogue = matches!(command, WorldCommand::Magic | WorldCommand::Abilities);
        assert_eq!(enabled, !catalogue, "{command:?} unready");
    }
    // A published ROOT enables the row in both menus, with rows or with
    // an empty list.
    publish_catalogue_root(&mut world, MenuRoute::Magic, "fixture-magic", 2);
    publish_catalogue_root(&mut world, MenuRoute::Abilities, "fixture-abilities", 0);
    assert!(quick_rows_enabled(&mut world)
        .iter()
        .all(|(_, enabled)| *enabled));
    // Clearing only Magic leaves Abilities and the other rows alone.
    world
        .resource_mut::<MenuProviders>()
        .clear_route(MenuRoute::Magic);
    for (command, enabled) in quick_rows_enabled(&mut world) {
        assert_eq!(enabled, command != WorldCommand::Magic, "{command:?}");
    }
}

#[test]
fn a_missing_capability_closes_the_list_and_keeps_the_root_menu() {
    for missing in 0..8 {
        let mut world = world();
        match missing {
            0 => {
                world
                    .resource_mut::<MenuProviders>()
                    .unregister(MenuRoute::Magic, MenuProviderId("fixture-magic"))
                    .unwrap();
            }
            1 => {
                world
                    .resource_mut::<MenuProviders>()
                    .unregister(MenuRoute::Abilities, MenuProviderId("fixture-abilities"))
                    .unwrap();
            }
            2 => {
                world.remove_resource::<DefaultChatMode>();
            }
            3 => {
                world.remove_resource::<kuluu_render::hud::item_screen::ItemScreenContainer>();
            }
            4 => {
                world.remove_resource::<kuluu_render::hud::item_screen::ItemListViewport>();
            }
            5 => {
                world.remove_resource::<kuluu_render::hud::item_detail::ItemMenuFocus>();
            }
            6 => {
                world.remove_resource::<WorldCommandsPresentationAvailable>();
            }
            _ => {
                world.remove_resource::<ProviderMenuInputAvailable>();
            }
        }
        world.run_system_once(session).unwrap();
        assert!(
            matches!(world.resource::<InputMode>(), InputMode::World),
            "capability {missing}"
        );
        *world.resource_mut::<InputMode>() = InputMode::Menu(MenuStack::root());
        world.run_system_once(session).unwrap();
        assert!(
            matches!(world.resource::<InputMode>(), InputMode::Menu(stack) if stack.current().unwrap().kind == MenuKind::Root)
        );
    }
}

#[test]
fn each_context_lists_its_rows_without_the_help_text_resource() {
    let (mut app, mut rx) = commands_app();
    let own = [C::Chat, C::Magic, C::Abilities, C::Trust, C::Items];
    open_on(&mut app, None);
    assert_eq!(listed(&app), own);
    open_on(&mut app, Some(SELF));
    assert_eq!(
        listed(&app),
        [
            C::Chat,
            C::Magic,
            C::Abilities,
            C::Trust,
            C::Items,
            C::Trade,
            C::Check
        ]
    );
    open_on(&mut app, Some(MOB));
    assert_eq!(
        listed(&app),
        [
            C::Attack,
            C::Magic,
            C::Abilities,
            C::Trust,
            C::Items,
            C::Check
        ]
    );
    engage(&mut app, MOB);
    open_on(&mut app, Some(MOB));
    assert_eq!(
        listed(&app),
        [
            C::SwitchTarget,
            C::Magic,
            C::Abilities,
            C::Trust,
            C::Items,
            C::Disengage,
            C::Check
        ]
    );
    disengage(&mut app);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_mount = Some(kuluu_snapshot::Mount::Chocobo {
        colour: Default::default(),
    });
    open_on(&mut app, None);
    assert_eq!(listed(&app), [C::Chat, C::Dig, C::Dismount]);
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::WorldCommands, DISMOUNT_CONFIRM)
        .is_some());
    assert!(rx.try_recv().is_err(), "opening a list sends nothing");
}

#[test]
fn the_list_closes_when_its_target_or_fight_is_gone() {
    let (mut app, _rx) = commands_app();
    // The target changes.
    open_on(&mut app, Some(MOB));
    app.world_mut().resource_mut::<Target>().id = Some(FAR_MOB);
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
    // The target leaves the scene and the selection clears.
    open_on(&mut app, Some(MOB));
    app.world_mut().resource_mut::<Target>().id = None;
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
    // The fight ends under a list that was opened in it.
    engage(&mut app, MOB);
    open_on(&mut app, Some(MOB));
    assert_eq!(listed(&app)[0], C::SwitchTarget);
    disengage(&mut app);
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
}

#[test]
fn the_open_list_follows_the_dig_gate() {
    let (mut app, _rx) = commands_app();
    app.insert_resource(kuluu_render::fishing_spot::DigSpot { refused: true });
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_mount = Some(kuluu_snapshot::Mount::Chocobo {
        colour: Default::default(),
    });
    open_on(&mut app, Some(SELF));
    assert_eq!(listed(&app), [C::Chat, C::Dismount]);
    key(&mut app, Key::ArrowDown);
    let refuse = |app: &mut App, refused| {
        app.world_mut()
            .resource_mut::<kuluu_render::fishing_spot::DigSpot>()
            .refused = refused;
        app.update();
        let cursor = stack(app).unwrap().current().unwrap().cursor;
        listed(app)[cursor]
    };
    assert_eq!(refuse(&mut app, false), C::Dismount, "Dig appears above");
    assert_eq!(listed(&app), [C::Chat, C::Dig, C::Dismount]);
    assert_eq!(refuse(&mut app, true), C::Dismount, "Dig goes");
    assert_eq!(refuse(&mut app, false), C::Dismount);
    key(&mut app, Key::ArrowUp);
    assert_eq!(refuse(&mut app, true), C::Dismount, "the cursor was on Dig");
    assert_eq!(refuse(&mut app, false), C::Dismount);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .zone_id = Some(80);
    app.update();
    assert_eq!(listed(&app), [C::Chat, C::Dismount]);
    let mut scene = app.world_mut().resource_mut::<SceneState>();
    let me = scene
        .snapshot
        .entities
        .iter_mut()
        .find(|e| e.id == SELF)
        .unwrap();
    me.char_flags.allegiance = 3;
    app.update();
    assert_eq!(
        listed(&app),
        [C::Chat, C::Dismount],
        "a Conflict match keeps the refusal"
    );
}

#[test]
fn the_dig_row_sends_nothing_in_a_conflict_match() {
    for (allegiance, sends) in [(0, true), (3, false), (5, false)] {
        let (mut app, mut rx) = commands_app();
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_mount = Some(kuluu_snapshot::Mount::Chocobo {
                colour: Default::default(),
            });
            if let Some(me) = scene.snapshot.entities.iter_mut().find(|e| e.id == SELF) {
                me.char_flags.allegiance = allegiance;
            }
        }
        open_on(&mut app, Some(SELF));
        assert_eq!(listed(&app), [C::Chat, C::Dig, C::Dismount]);
        key(&mut app, Key::ArrowDown);
        key(&mut app, Key::Enter);
        let sent = rx.try_recv().ok();
        assert_eq!(
            matches!(
                sent,
                Some(AgentCommand::Action {
                    kind: ActionKind::ChocoboDig,
                    ..
                })
            ),
            sends,
            "allegiance {allegiance}: {sent:?}"
        );
        assert_eq!(sent.is_some(), sends);
        assert_eq!(listed(&app), [C::Chat, C::Dig, C::Dismount]);
    }
}

#[test]
fn a_mount_change_refreshes_the_open_list() {
    let (mut app, _rx) = commands_app();
    let mount = |app: &mut App, mount| {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_mount = mount;
        app.update();
    };
    let chocobo = Some(kuluu_snapshot::Mount::Chocobo {
        colour: Default::default(),
    });
    mount(&mut app, chocobo);
    open_on(&mut app, Some(SELF));
    assert_eq!(listed(&app), [C::Chat, C::Dig, C::Dismount]);
    key(&mut app, Key::ArrowUp);
    // The mount ends under the question: the list stays on the same row.
    key(&mut app, Key::Enter);
    assert_eq!(stack(&app).unwrap().levels.len(), 2);
    mount(&mut app, None);
    assert_eq!(
        listed(&app),
        [
            C::Chat,
            C::Magic,
            C::Abilities,
            C::Trust,
            C::Items,
            C::Trade,
            C::Check
        ]
    );
    let level = stack(&app).unwrap().current().unwrap();
    assert_eq!((level.kind, level.cursor), (ROOT, 2));
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .projection(MenuRoute::WorldCommands, DISMOUNT_CONFIRM)
        .is_none());
    // A shorter list takes the cursor to its last row.
    for _ in 0..3 {
        key(&mut app, Key::ArrowUp);
    }
    assert_eq!(stack(&app).unwrap().current().unwrap().cursor, 6);
    mount(&mut app, Some(kuluu_snapshot::Mount::Other { mount_id: 2 }));
    assert_eq!(listed(&app), [C::Chat, C::Dismount]);
    assert_eq!(stack(&app).unwrap().current().unwrap().cursor, 1);
    // An enemy keeps its list through the dismount that Attack causes.
    mount(&mut app, chocobo);
    open_on(&mut app, Some(MOB));
    assert_eq!(listed(&app), [C::Attack, C::Dig, C::Check]);
    mount(&mut app, None);
    assert_eq!(listed(&app)[..2], [C::Attack, C::Magic]);
}

#[test]
fn attack_out_of_reach_keeps_the_list_and_asks_the_server() {
    let (mut app, mut rx) = commands_app();
    open_on(&mut app, Some(FAR_MOB));
    choose(&mut app, C::Attack);
    assert_eq!(
        rx.try_recv().unwrap(),
        AgentCommand::Engage { target_id: FAR_MOB }
    );
    assert_eq!(listed(&app)[0], C::Attack);
    assert_eq!(stack(&app).unwrap().current().unwrap().cursor, 0);
}

#[test]
fn check_examines_a_player_and_estimates_an_enemy() {
    let (mut app, mut rx) = commands_app();
    open_on(&mut app, Some(PLAYER));
    choose(&mut app, C::Check);
    assert!(matches!(
        rx.try_recv(),
        Ok(AgentCommand::CheckTarget {
            target_id: PLAYER,
            kind: CheckKind::Check,
            ..
        })
    ));
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::Check
    ));
    open_on(&mut app, Some(MOB));
    choose(&mut app, C::Check);
    assert!(matches!(
        rx.try_recv(),
        Ok(AgentCommand::CheckTarget { target_id: MOB, .. })
    ));
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
    assert!(rx.try_recv().is_err());
}

/// The first Enter on Check in a fight only opens the cursor; Escape sends
/// nothing, a second Enter sends the check, and the list stays both times.
#[test]
fn check_in_a_fight_waits_for_the_target_confirm() {
    let (mut app, mut rx) = commands_app();
    open_on(&mut app, Some(MOB));
    engage(&mut app, MOB);
    app.update();
    for confirmed in [false, true] {
        choose(&mut app, C::Check);
        let InputMode::SubTarget(pick) = app.world().resource::<InputMode>() else {
            panic!("expected the target cursor");
        };
        assert_eq!(pick.candidate, Some(MOB));
        assert!(rx.try_recv().is_err());
        key(&mut app, if confirmed { Key::Enter } else { Key::Escape });
        if confirmed {
            assert!(matches!(
                rx.try_recv(),
                Ok(AgentCommand::CheckTarget {
                    target_id: MOB,
                    kind: CheckKind::Check,
                    ..
                })
            ));
        }
        assert!(rx.try_recv().is_err());
        assert_eq!(
            listed(&app)[stack(&app).unwrap().levels[0].cursor],
            C::Check
        );
    }
}

#[test]
fn disengage_cancels_the_fight_and_its_end_closes_the_list() {
    let (mut app, mut rx) = commands_app();
    engage(&mut app, MOB);
    open_on(&mut app, Some(MOB));
    choose(&mut app, C::Disengage);
    assert!(matches!(rx.try_recv(), Ok(AgentCommand::Cancel)));
    assert!(rx.try_recv().is_err());
    assert_eq!(listed(&app)[0], C::SwitchTarget);
    disengage(&mut app);
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
}

#[test]
fn switch_target_picks_another_enemy_and_cancel_returns_to_the_list() {
    let (mut app, mut rx) = commands_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .entities
        .push(super::super::sub_target_pick_tests::ent(
            11,
            kuluu_snapshot::EntityKind::Mob,
            3.0,
        ));
    engage(&mut app, MOB);
    open_on(&mut app, Some(MOB));
    choose(&mut app, C::SwitchTarget);
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::SubTarget(_)
    ));
    key(&mut app, Key::Escape);
    assert_eq!(listed(&app)[0], C::SwitchTarget);
    assert!(rx.try_recv().is_err());
}

#[test]
fn dismount_asks_first_and_opens_on_no() {
    let (mut app, mut rx) = commands_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_mount = Some(kuluu_snapshot::Mount::Chocobo {
        colour: Default::default(),
    });
    let confirm = MenuKind::Provided {
        route: MenuRoute::WorldCommands,
        page: DISMOUNT_CONFIRM,
    };
    open_on(&mut app, None);
    choose(&mut app, C::Dismount);
    let level = stack(&app).unwrap().current().unwrap();
    assert_eq!(
        (level.kind, level.cursor),
        (confirm, DismountAnswer::No as usize)
    );
    // No returns to the list on Dismount.
    key(&mut app, Key::Enter);
    let level = stack(&app).unwrap().current().unwrap();
    assert_eq!((level.kind, level.cursor), (ROOT, 2));
    assert!(rx.try_recv().is_err());
    // The answers lie side by side: Up and Down do nothing, Left and
    // Right move and wrap.
    key(&mut app, Key::Enter);
    assert_eq!(stack(&app).unwrap().current().unwrap().kind, confirm);
    let answer = |app: &App| stack(app).unwrap().current().unwrap().cursor;
    for vertical in [Key::ArrowUp, Key::ArrowDown] {
        key(&mut app, vertical);
        assert_eq!(answer(&app), DismountAnswer::No as usize);
    }
    key(&mut app, Key::ArrowRight);
    assert_eq!(answer(&app), DismountAnswer::Yes as usize);
    key(&mut app, Key::ArrowLeft);
    assert_eq!(answer(&app), DismountAnswer::No as usize);
    key(&mut app, Key::ArrowLeft);
    assert_eq!(answer(&app), DismountAnswer::Yes as usize);
    // Yes dismounts once and returns to the list on Dismount.
    key(&mut app, Key::Enter);
    assert!(matches!(
        rx.try_recv(),
        Ok(AgentCommand::Action {
            target_id: SELF,
            kind: ActionKind::Dismount,
            ..
        })
    ));
    assert!(rx.try_recv().is_err());
    let level = stack(&app).unwrap().current().unwrap();
    assert_eq!((level.kind, level.cursor), (ROOT, 2));
}

#[test]
fn dig_keeps_the_list_and_open_closes_it() {
    let (mut app, mut rx) = commands_app();
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_mount = Some(kuluu_snapshot::Mount::Chocobo {
        colour: Default::default(),
    });
    open_on(&mut app, None);
    choose(&mut app, C::Dig);
    assert!(matches!(
        rx.try_recv(),
        Ok(AgentCommand::Action {
            target_id: SELF,
            kind: ActionKind::ChocoboDig,
            ..
        })
    ));
    assert!(rx.try_recv().is_err());
    let level = stack(&app).unwrap().current().unwrap();
    assert_eq!((level.kind, level.cursor), (ROOT, 1));
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_mount = None;
    app.insert_resource(InputMode::World);
    // Confirm talks to a door in reach; a world click opens its list.
    open_clicked(&mut app, DOOR);
    assert_eq!(listed(&app), [C::Open]);
    choose(&mut app, C::Open);
    assert!(matches!(
        rx.try_recv(),
        Ok(AgentCommand::Action {
            target_id: DOOR,
            kind: ActionKind::Talk,
            ..
        })
    ));
    assert!(rx.try_recv().is_err());
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
}

#[test]
fn chat_with_a_player_selected_starts_a_tell_to_that_player() {
    let (mut app, mut rx) = commands_app();
    open_on(&mut app, Some(PLAYER));
    choose(&mut app, C::Chat);
    let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
        panic!("the chat editor");
    };
    assert_eq!(buffer.text, format!("/tell e{PLAYER} "));
    open_on(&mut app, Some(MOB));
    assert!(!listed(&app).contains(&C::Chat));
    open_on(&mut app, None);
    choose(&mut app, C::Chat);
    let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
        panic!("the chat editor");
    };
    assert!(buffer.text.is_empty());
    assert!(rx.try_recv().is_err());
}

#[test]
fn trade_asks_the_trade_owner_for_the_selected_player() {
    use kuluu_render::hud::trade::TradeRequest;
    let (mut app, mut rx) = commands_app();
    open_on(&mut app, Some(PLAYER));
    choose(&mut app, C::Trade);
    let requests = app.world().resource::<Messages<TradeRequest>>();
    let sent: Vec<_> = requests.iter_current_update_messages().collect();
    assert!(matches!(
        sent[..],
        [TradeRequest::Commands { target_id: PLAYER }]
    ));
    // The trade owner takes the mode; without it the list stays.
    assert_eq!(listed(&app).len(), 7);
    assert!(rx.try_recv().is_err());
}

#[test]
fn owned_chat_draft_survives_checkpoint_source_provider_and_actor_loss() {
    for loss in 0..8 {
        let mut world = world();
        world.run_system_once(session).unwrap();
        let root_key = route(&mut world.resource_mut::<MenuProviders>());
        let source = world
            .resource_mut::<MenuProviders>()
            .publish(
                MenuRoute::WorldCommands,
                OWNER,
                kuluu_render::hud::world_commands::CHAT_MODES,
                MenuVerticalPolicy::Wrap,
                "Chat".into(),
                vec![MenuProviderRow {
                    note: None,
                    id: WorldChatMode::Party.id(),
                    label: "Party".into(),
                    help: String::new(),
                    enabled: true,
                    action: MenuRowAction::Domain(MenuActionId(WorldChatMode::Party.id().0)),
                }],
            )
            .unwrap();
        let InputMode::Menu(stack) = world.resource::<InputMode>() else {
            panic!("Commands");
        };
        let checkpoint = CommandsChatReturn {
            source,
            stack: stack.clone(),
            entry: WorldCommandsEntry {
                self_id: 3,
                zone_generation: 7,
            },
            selection: MenuRowSelection {
                projection: root_key,
                row: WorldCommand::Chat.id(),
            },
        };
        let mut buffer = ChatBuffer::with_prefix("retain my draft");
        buffer.move_left();
        let cursor = buffer.cursor();
        buffer.channel = Some(ChatComposeChannel::Party);
        buffer.commands_return = Some(checkpoint);
        *world.resource_mut::<InputMode>() = InputMode::Chat(buffer);
        match loss {
            0 => {
                world.remove_resource::<MenuProviders>();
            }
            1 => world.resource_mut::<MenuProviders>().clear_page(
                MenuRoute::WorldCommands,
                kuluu_render::hud::world_commands::CHAT_MODES,
            ),
            2 => {
                world.resource_mut::<SceneState>().snapshot.self_char_id = Some(4);
            }
            3 => world
                .resource_mut::<MenuProviders>()
                .clear_route(MenuRoute::WorldCommands),
            4 => {
                world
                    .resource_mut::<MenuProviders>()
                    .unregister(MenuRoute::Magic, MenuProviderId("fixture-magic"))
                    .unwrap();
            }
            5 => {
                world
                    .resource_mut::<MenuProviders>()
                    .unregister(MenuRoute::Abilities, MenuProviderId("fixture-abilities"))
                    .unwrap();
            }
            6 => {
                world.remove_resource::<DefaultChatMode>();
            }
            _ => {
                world.remove_resource::<kuluu_render::hud::item_screen::ItemScreenContainer>();
            }
        }
        world.run_system_once(session).unwrap();
        let InputMode::Chat(buffer) = world.resource::<InputMode>() else {
            panic!("the chat owner retains the editor");
        };
        assert_eq!(buffer.text, "retain my draft");
        assert_eq!(buffer.cursor(), cursor);
        assert_eq!(buffer.channel, Some(ChatComposeChannel::Party));
        assert!(buffer.commands_return.is_none());
    }
}

fn canonical_chat_app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
    canonical_chat_app_with_families(true, true)
}
fn canonical_chat_app_with_families(
    magic: bool,
    abilities: bool,
) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let mut app = super::super::cs_input_lock_tests::gate_app(tx);
    app.add_plugins(bevy::state::app::StatesPlugin)
        .init_state::<crate::view_native::AppPhase>()
        .init_resource::<Assets<Image>>()
        .add_plugins((
            kuluu_render::hud::menu_navigation::MenuNavigationPlugin,
            super::super::provider_menu::NativeProviderMenuInputPlugin,
            kuluu_render::catalogue_text::OriginalCatalogueTextPlugin,
            super::super::chat_availability::ChatAvailabilityPlugin,
            kuluu_render::hud::world_commands::WorldCommandsPresentationPlugin,
            WorldCommandsPlugin,
            super::super::chat::ChatInputPlugin,
        ))
        .add_message::<kuluu_render::hud::item_detail::InventorySortRequested>()
        .add_systems(
            Update,
            super::super::mouse_nav_dispatch_system
                .after(super::super::text_input_system)
                .in_set(super::super::provider_menu::NativeProviderMenuSet::Dispatch),
        );
    let root =
        ffxi_dat::DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
    if magic {
        app.add_plugins(super::super::catalogue_menu::MagicMenuPlugin);
    }
    if abilities {
        app.add_plugins(super::super::catalogue_menu::AbilityMenuPlugin);
    }
    app.insert_resource(kuluu_render::hud::item_dat_root::ItemDatRoot(Some(
        std::sync::Arc::new(root),
    )));
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
        scene.snapshot.self_char_id = Some(3);
        scene.snapshot.zone_generation = 7;
        scene.snapshot.self_chat_sources = Some(chat_sources());
    }
    app.insert_resource(InputMode::World);
    app.world_mut()
        .resource_mut::<NextState<crate::view_native::AppPhase>>()
        .set(crate::view_native::AppPhase::InGame);
    app.update();
    app.update();
    (app, rx)
}
fn ordinary_key(app: &mut App, key: Key) {
    ordinary_batch(app, &[key]);
}
fn ordinary_batch(app: &mut App, keys: &[Key]) {
    for key in keys {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: KeyCode::KeyA,
                logical_key: key.clone(),
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
    }
    app.update();
}
fn open_commands(app: &mut App) {
    open_on(app, None);
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().is_some_and(|level| level.kind == MenuKind::Provided { route: MenuRoute::WorldCommands, page: MenuPageId::ROOT }))
    );
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue text"]
fn canonical_chat_selector_publishes_and_real_editor_returns_preserve_the_default_without_sending()
{
    let (mut app, mut rx) = canonical_chat_app();
    open_commands(&mut app);
    ordinary_key(&mut app, Key::ArrowRight);
    let page = app
        .world()
        .resource::<MenuProviders>()
        .projection(
            MenuRoute::WorldCommands,
            kuluu_render::hud::world_commands::CHAT_MODES,
        )
        .unwrap();
    assert_eq!(page.rows.len(), 7);
    assert_eq!(page.rows[3].label, "Linkshell");
    assert_eq!(
        app.world()
            .resource::<ChatModeDetails>()
            .get(WorldChatMode::Linkshell1)
            .map(|detail| detail.text.as_str()),
        Some("No Linkshell")
    );
    ordinary_key(&mut app, Key::ArrowDown);
    ordinary_key(&mut app, Key::ArrowDown);
    ordinary_key(&mut app, Key::Enter);
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Chat(buffer) if buffer.channel == Some(ChatComposeChannel::Party) && buffer.text.is_empty() && buffer.commands_return.is_some())
    );
    ordinary_key(&mut app, Key::Escape);
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().is_some_and(|level| level.kind == MenuKind::Provided { route: MenuRoute::WorldCommands, page: MenuPageId::ROOT }))
    );
    ordinary_key(&mut app, Key::Enter);
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Chat(buffer) if buffer.channel == Some(ChatComposeChannel::Party) && buffer.commands_return.is_none())
    );
    ordinary_key(&mut app, Key::Escape);
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
    open_commands(&mut app);
    ordinary_key(&mut app, Key::ArrowRight);
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().unwrap().cursor == 2)
    );
    ordinary_key(&mut app, Key::ArrowUp);
    ordinary_key(&mut app, Key::Enter);
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Chat(buffer) if buffer.channel == Some(ChatComposeChannel::Party))
    );
    ordinary_key(&mut app, Key::Escape);
    ordinary_key(&mut app, Key::ArrowRight);
    for expected in 3..=5 {
        ordinary_key(&mut app, Key::ArrowDown);
        ordinary_key(&mut app, Key::Enter);
        assert!(
            matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().unwrap().cursor == expected)
        );
    }
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().unwrap().cursor == 5)
    );
    assert_eq!(
        app.world().resource::<DefaultChatMode>().0,
        ChatComposeChannel::Party
    );
    ordinary_key(&mut app, Key::ArrowDown);
    ordinary_key(&mut app, Key::Enter);
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Chat(buffer) if buffer.channel == Some(ChatComposeChannel::Shout) && buffer.text.is_empty())
    );
    ordinary_key(&mut app, Key::Escape);
    ordinary_key(&mut app, Key::ArrowRight);
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().unwrap().cursor == 6)
    );
    for _ in 0..6 {
        ordinary_key(&mut app, Key::ArrowUp);
    }
    ordinary_key(&mut app, Key::Enter);
    assert_eq!(
        app.world().resource::<DefaultChatMode>().0,
        ChatComposeChannel::Say
    );
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue text"]
fn canonical_pointer_selection_and_source_republication_preserve_drafts_and_reject_stale_rows() {
    let (mut app, mut rx) = canonical_chat_app();
    open_commands(&mut app);
    ordinary_key(&mut app, Key::ArrowRight);
    let old = app
        .world()
        .resource::<MenuProviders>()
        .projection(
            MenuRoute::WorldCommands,
            kuluu_render::hud::world_commands::CHAT_MODES,
        )
        .unwrap()
        .key;
    let click = MenuRowSelection {
        projection: old,
        row: WorldChatMode::Party.id(),
    };
    app.world_mut()
        .resource_mut::<Messages<kuluu_render::hud::menu::MenuRowActivated>>()
        .write(kuluu_render::hud::menu::MenuRowActivated {
            slot: 2,
            provider: Some(click),
        });
    app.update();
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Chat(buffer) if buffer.text.is_empty() && buffer.channel == Some(ChatComposeChannel::Party))
    );
    ordinary_key(&mut app, Key::Character("draft".into()));
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_chat_sources = None;
    app.update();
    let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
        panic!("draft editor");
    };
    assert_eq!(buffer.text, "draft");
    assert!(buffer.commands_return.is_none());
    assert!(app
        .world()
        .resource::<MenuProviders>()
        .projection(
            MenuRoute::WorldCommands,
            kuluu_render::hud::world_commands::CHAT_MODES
        )
        .is_none());
    assert_eq!(
        app.world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::WorldCommands, MenuPageId::ROOT)
            .unwrap()
            .rows
            .len(),
        5
    );
    let mut source = chat_sources();
    source.epoch += 1;
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_chat_sources = Some(source);
    app.insert_resource(InputMode::World);
    app.update();
    open_commands(&mut app);
    ordinary_key(&mut app, Key::ArrowRight);
    let new = app
        .world()
        .resource::<MenuProviders>()
        .projection(
            MenuRoute::WorldCommands,
            kuluu_render::hud::world_commands::CHAT_MODES,
        )
        .unwrap()
        .key;
    assert_ne!(old, new);
    app.world_mut()
        .resource_mut::<Messages<kuluu_render::hud::menu::MenuRowActivated>>()
        .write(kuluu_render::hud::menu::MenuRowActivated {
            slot: 2,
            provider: Some(click),
        });
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::Menu(_)
    ));
    assert!(rx.try_recv().is_err());
}

#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue text"]
fn canonical_positive_membership_uses_truthful_rows_and_existing_composer_without_sending() {
    use kuluu_snapshot::{
        ChatItemMetadata, ChatLinkshellItem, ChatLinkshellReference, ChatSourceValue,
    };
    let (mut app, mut rx) = canonical_chat_app();
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        let source = scene.snapshot.self_chat_sources.as_mut().unwrap();
        source.linkshells[0].reference = ChatSourceValue::received(ChatLinkshellReference {
            container: 0,
            index: 1,
        });
        let mut bytes = [0; 24];
        for (index, code) in [40u8, 1, 20, 9, 22, 5, 62, 45, 8, 5, 12, 12, 63]
            .into_iter()
            .enumerate()
        {
            for offset in 0..6 {
                let bit = index * 6 + offset;
                bytes[9 + bit / 8] |= ((code >> (5 - offset)) & 1) << (7 - bit % 8);
            }
        }
        source.linkshells[0].item = ChatSourceValue::received(ChatLinkshellItem {
            item_number: 513,
            name: ffxi_proto::self_chat::linkshell_item_name(&bytes),
            metadata: ChatItemMetadata::Received(bytes),
        });
        source.revision += 1;
    }
    app.update();
    open_commands(&mut app);
    ordinary_key(&mut app, Key::ArrowRight);
    let page = app
        .world()
        .resource::<MenuProviders>()
        .projection(
            MenuRoute::WorldCommands,
            kuluu_render::hud::world_commands::CHAT_MODES,
        )
        .unwrap();
    assert_eq!(page.presentation.surface, MenuSurface::FeatureOwned);
    assert_eq!(page.rows[3].label, "Linkshell");
    assert_eq!(
        app.world()
            .resource::<ChatModeDetails>()
            .get(WorldChatMode::Linkshell1)
            .map(|detail| detail.text.as_str()),
        Some("Native Shell")
    );
    for _ in 0..3 {
        ordinary_key(&mut app, Key::ArrowDown);
    }
    ordinary_key(&mut app, Key::Enter);
    assert_eq!(
        app.world().resource::<DefaultChatMode>().0,
        ChatComposeChannel::Linkshell1
    );
    let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
        panic!("shared composer");
    };
    assert!(buffer.text.is_empty());
    assert_eq!(buffer.channel, Some(ChatComposeChannel::Linkshell1));
    assert_eq!(buffer.channel.unwrap().command_prefix(), "/linkshell ");
    assert!(rx.try_recv().is_err());
}
fn install_prepared_fixture(app: &mut App) {
    use kuluu_render::hud::chat_panel::{ChatKind, ChatPanel, ChatPanelGroup};
    let root = app
        .world()
        .resource::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
        .0
        .clone()
        .unwrap();
    app.init_resource::<kuluu_render::ui_element_atlas::UiElementAtlas>()
        .insert_resource(kuluu_render::ui_element_atlas::UiElementDatRoot(Some(root)))
        .insert_resource(kuluu_render::byte_space_ui::ByteSpaceUiAvailable {
            core_2d: true,
            core_3d: false,
        })
        .insert_resource(kuluu_render::catalogue_panel_gate::CataloguePanelGateAvailable)
        .add_plugins((
            kuluu_render::hud::catalogue_menu::CatalogueAppearancePlugin::matched_october(),
            kuluu_render::catalogue_art::CatalogueArtPlugin,
        ));
    app.world_mut().spawn((
        bevy::window::PrimaryWindow,
        Window {
            resolution: bevy::window::WindowResolution::new(1280, 720),
            ..default()
        },
    ));
    app.world_mut().spawn(ChatPanelGroup);
    app.world_mut().spawn((
        ChatPanel {
            kind: ChatKind::Social,
        },
        Node::default(),
        ComputedNode {
            size: Vec2::new(1100.0, 100.0),
            ..default()
        },
        UiGlobalTransform::from(bevy::math::Affine2::from_translation(Vec2::new(
            570.0, 634.0,
        ))),
        Visibility::Inherited,
    ));
    app.update();
    app.update();
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue text"]
fn canonical_missing_family_owners_keep_the_list_closed_but_unready_owned_sources_do_not() {
    for (magic, abilities) in [(false, true), (true, false), (true, true)] {
        let (mut app, mut rx) = canonical_chat_app_with_families(magic, abilities);
        open_on(&mut app, None);
        if magic && abilities {
            assert!(
                matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().unwrap().kind == MenuKind::Provided { route: MenuRoute::WorldCommands, page: MenuPageId::ROOT })
            );
            assert!(app
                .world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::Magic, MAGIC_ALL)
                .is_none());
            ordinary_key(&mut app, Key::ArrowDown);
            ordinary_key(&mut app, Key::Enter);
            assert!(
                matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().unwrap().kind == MenuKind::Provided { route: MenuRoute::WorldCommands, page: MenuPageId::ROOT })
            );
        } else {
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert!(app
                .world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::WorldCommands, MenuPageId::ROOT)
                .is_none());
        }
        app.insert_resource(InputMode::Menu(MenuStack::root()));
        app.update();
        assert!(
            matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().unwrap().kind == MenuKind::Root)
        );
        assert!(rx.try_recv().is_err());
    }
}
fn install_family_data(app: &mut App) {
    app.add_plugins((
        kuluu_render::spell_catalog::OriginalSpellCatalogPlugin,
        kuluu_render::command_text::OriginalCommandTextPlugin,
        kuluu_render::hud::catalogue_menu::MagicMenuPresentationPlugin,
        kuluu_render::hud::catalogue_menu::AbilityMenuPresentationPlugin,
    ));
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        let snapshot = &mut scene.snapshot;
        snapshot.zone_id = Some(231);
        snapshot.received_self_login_form = Some(0);
        snapshot.received_clistatus_main_job = Some(3);
        snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 3,
            main_level: 11,
            sub_job: 0,
            sub_level: 0,
        });
        snapshot.ability_recasts_received = true;
        snapshot.spells_known_received = true;
        snapshot.command_data_received = true;
        snapshot.spells_known = vec![1, 2];
        snapshot.job_traits_known = Some(Vec::new());
        snapshot.mounts_known = Some(Vec::new());
        snapshot.received_self_status_effects = Some([None; 32]);
        snapshot.self_vitals_ready = true;
        snapshot.party = vec![kuluu_snapshot::PartyMember {
            id: 3,
            act_index: 3,
            name: Some("Self".into()),
            hp: 12,
            mp: 12,
            tp: 0,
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
            3,
            kuluu_snapshot::EntityKind::Pc,
            0.0,
        )];
        snapshot.spell_recasts = Some(kuluu_snapshot::SpellRecastSnapshot {
            actor_id: 3,
            zone_id: 231,
            epoch: 1,
            revision: 1,
            source: kuluu_snapshot::SpellRecastSource::QualifiedOriginalCatalog,
            entries: Vec::new(),
        });
    }
    app.update();
    let raw = (0..512u16)
        .find(|raw| {
            app.world()
                .resource::<kuluu_render::command_text::OriginalCommandText>()
                .entry(ffxi_dat::command_text::CommandOrdinal(512 + raw))
                .is_ok_and(|entry| entry.name == "Benediction")
        })
        .expect("qualified Job namespace has Benediction");
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .job_abilities_known = vec![raw];
    app.update();
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
fn canonical_left_closes_the_chat_and_magic_side_lists_and_keeps_the_root() {
    use kuluu_render::hud::world_commands::{CHAT_MODES, MAGIC_CATEGORIES};
    let root = Some(MenuKind::Provided {
        route: MenuRoute::WorldCommands,
        page: MenuPageId::ROOT,
    });
    let cursor = |app: &App| match app.world().resource::<InputMode>() {
        InputMode::Menu(stack) => stack.current().map(|level| level.cursor),
        _ => None,
    };
    let (mut app, mut rx) = canonical_chat_app();
    install_prepared_fixture(&mut app);
    install_family_data(&mut app);
    open_commands(&mut app);
    ordinary_key(&mut app, Key::ArrowLeft);
    assert_eq!(current_kind(&app), root);

    ordinary_key(&mut app, Key::ArrowRight);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page: CHAT_MODES
        })
    );
    ordinary_key(&mut app, Key::ArrowLeft);
    assert_eq!((current_kind(&app), cursor(&app)), (root, Some(0)));

    ordinary_key(&mut app, Key::ArrowDown);
    ordinary_key(&mut app, Key::ArrowRight);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MAGIC_CATEGORIES
        })
    );
    ordinary_key(&mut app, Key::ArrowDown);
    ordinary_key(&mut app, Key::ArrowLeft);
    assert_eq!((current_kind(&app), cursor(&app)), (root, Some(1)));
    assert!(rx.try_recv().is_err());
}
fn current_kind(app: &App) -> Option<MenuKind> {
    match app.world().resource::<InputMode>() {
        InputMode::Menu(stack) => stack.current().map(|level| level.kind),
        _ => None,
    }
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
fn canonical_context_families_keep_distinct_membership_single_confirmation_and_exact_cancel_parents(
) {
    use kuluu_render::hud::catalogue_menu::{AbilityCategory, MagicCategory};
    use kuluu_render::hud::world_commands::{magic_category_page, MAGIC_CATEGORIES};
    let (mut app, mut rx) = canonical_chat_app();
    install_prepared_fixture(&mut app);
    install_family_data(&mut app);
    let providers = app.world().resource::<MenuProviders>();
    assert_eq!(
        providers
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .unwrap()
            .rows
            .len(),
        8
    );
    assert_eq!(
        providers
            .projection(MenuRoute::Abilities, MenuPageId::ROOT)
            .unwrap()
            .rows
            .len(),
        6
    );
    assert_eq!(
        providers
            .projection(MenuRoute::Magic, MAGIC_CATEGORIES)
            .unwrap()
            .rows
            .iter()
            .map(|row| row.id.0)
            .collect::<Vec<_>>(),
        [1, 2, 5, 4, 3, 6, 7]
    );
    assert_eq!(
        providers
            .projection(MenuRoute::Abilities, ABILITY_CATEGORIES)
            .unwrap()
            .rows
            .iter()
            .map(|row| row.id.0)
            .collect::<Vec<_>>(),
        [1, 2, 3, 4, 5]
    );
    assert_eq!(
        providers
            .projection(MenuRoute::Magic, MAGIC_ALL)
            .unwrap()
            .rows
            .iter()
            .map(|row| row.id.0)
            .collect::<Vec<_>>(),
        [1, 2]
    );
    assert!(providers
        .projection(MenuRoute::Magic, MAGIC_TRUST)
        .unwrap()
        .rows
        .is_empty());
    open_commands(&mut app);
    ordinary_key(&mut app, Key::ArrowDown);
    ordinary_key(&mut app, Key::Enter);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MAGIC_ALL
        })
    );
    assert!(rx.try_recv().is_err());
    ordinary_key(&mut app, Key::Enter);
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::SubTarget(_)
    ));
    assert!(rx.try_recv().is_err());
    ordinary_key(&mut app, Key::Escape);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MAGIC_ALL
        })
    );
    assert_eq!(app.world().resource::<Target>().id, None);
    ordinary_key(&mut app, Key::Escape);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page: MenuPageId::ROOT
        })
    );
    ordinary_key(&mut app, Key::ArrowRight);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MAGIC_CATEGORIES
        })
    );
    ordinary_key(&mut app, Key::Enter);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: magic_category_page(MagicCategory::White)
        })
    );
    assert!(rx.try_recv().is_err());
    ordinary_key(&mut app, Key::Escape);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page: MenuPageId::ROOT
        })
    );
    ordinary_key(&mut app, Key::ArrowDown);
    ordinary_key(&mut app, Key::Enter);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: ABILITY_CATEGORIES
        })
    );
    ordinary_key(&mut app, Key::Enter);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: AbilityCategory::Job.page()
        })
    );
    ordinary_key(&mut app, Key::Escape);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Abilities,
            page: ABILITY_CATEGORIES
        })
    );
    ordinary_key(&mut app, Key::Escape);
    ordinary_key(&mut app, Key::ArrowDown);
    ordinary_key(&mut app, Key::Enter);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::Magic,
            page: MAGIC_TRUST
        })
    );
    ordinary_key(&mut app, Key::Escape);
    assert_eq!(
        current_kind(&app),
        Some(MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page: MenuPageId::ROOT
        })
    );
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue text"]
fn canonical_deferred_chat_opener_preserves_same_frame_text_before_newer_keys_once() {
    let (mut app, mut rx) = canonical_chat_app();
    open_commands(&mut app);
    ordinary_batch(
        &mut app,
        &[
            Key::Enter,
            Key::Character("a".into()),
            Key::Character("b".into()),
            Key::Character("c".into()),
        ],
    );
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Chat(buffer) if buffer.text.is_empty() && buffer.key_transfer.is_some())
    );
    ordinary_key(&mut app, Key::Character("d".into()));
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Chat(buffer) if buffer.text == "abcd" && buffer.key_transfer.is_none())
    );
    app.update();
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Chat(buffer) if buffer.text == "abcd")
    );
    assert!(rx.try_recv().is_err());
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue text"]
fn canonical_deferred_chat_escape_and_submission_do_not_repeat_the_opener_or_sender() {
    for submit in [false, true] {
        let (mut app, mut rx) = canonical_chat_app();
        open_commands(&mut app);
        let keys = if submit {
            vec![
                Key::Enter,
                Key::Character("hello".into()),
                Key::Enter,
                Key::Enter,
            ]
        } else {
            vec![Key::Enter, Key::Escape]
        };
        ordinary_batch(&mut app, &keys);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Chat(_)
        ));
        assert!(rx.try_recv().is_err());
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        let commands: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        if submit {
            assert!(
                matches!(commands.as_slice(), [AgentCommand::Chat { kind: 0, text }] if text == "hello")
            );
        } else {
            assert!(commands.is_empty());
        }
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(rx.try_recv().is_err());
    }
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue text"]
fn canonical_deferred_chat_transfer_rejects_stale_actor_source_and_replaced_editor() {
    for loss in 0..3 {
        let (mut app, mut rx) = canonical_chat_app();
        open_commands(&mut app);
        ordinary_batch(
            &mut app,
            &[Key::Enter, Key::Character("old".into()), Key::Enter],
        );
        match loss {
            0 => {
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .self_char_id = Some(4)
            }
            1 => {
                app.world_mut()
                    .resource_mut::<kuluu_render::hud::item_dat_root::ItemDatRoot>()
                    .0 = None
            }
            _ => {
                app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("replacement")));
            }
        }
        app.update();
        let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
            panic!("existing editor ownership");
        };
        assert_eq!(buffer.text, if loss == 2 { "replacement" } else { "" });
        assert!(buffer.key_transfer.is_none());
        assert!(rx.try_recv().is_err());
    }
}
#[test]
#[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue text"]
fn canonical_inactive_chat_row_does_not_reserve_following_menu_navigation() {
    let (mut app, mut rx) = canonical_chat_app();
    open_commands(&mut app);
    ordinary_key(&mut app, Key::ArrowRight);
    for _ in 0..3 {
        ordinary_key(&mut app, Key::ArrowDown);
    }
    ordinary_batch(&mut app, &[Key::Enter, Key::ArrowDown]);
    assert!(
        matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().unwrap().cursor == 4)
    );
    assert!(rx.try_recv().is_err());
}
