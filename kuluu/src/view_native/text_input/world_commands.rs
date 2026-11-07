//! Handoff from existing untargeted World openers into the shared menu coordinator.

use super::chat_availability::SelfChatAvailability;
use super::provider_menu::ProviderMenuAction;
use super::*;
use bevy::ecs::system::SystemParam;
use kuluu_render::hud::menu_navigation::*;
use kuluu_render::hud::world_commands::{
    WorldChatMode, WorldCommand, WorldCommandsArtAccess, WorldCommandsPresentationAvailable,
    WorldCommandsRight, ABILITY_CATEGORIES, MAGIC_ALL, MAGIC_CATEGORIES, MAGIC_TRUST,
};
use kuluu_render::input_mode::{
    ChatComposeChannel, CommandsChatReturn, DefaultChatMode, WorldCommandsCaller,
    WorldCommandsEntry,
};

const OWNER: MenuProviderId = MenuProviderId("world-commands");

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldCommandsSet {
    Effects,
}

#[derive(Resource, Default)]
struct State {
    context: Option<(u32, u64, u64, Option<u64>)>,
    session: Option<Session>,
    chat_context: Option<((u32, u64, u64), u64)>,
    chat_available: Option<[bool; 3]>,
}
struct Session {
    entry: WorldCommandsEntry,
    legacy: kuluu_render::input_mode::TargetActionState,
}

#[derive(SystemParam)]
struct RequiredCapabilities<'w> {
    chat: Option<Res<'w, DefaultChatMode>>,
    items: Option<Res<'w, kuluu_render::hud::item_screen::ItemScreenContainer>>,
    viewport: Option<Res<'w, kuluu_render::hud::item_screen::ItemListViewport>>,
    item_focus: Option<Res<'w, kuluu_render::hud::item_detail::ItemMenuFocus>>,
}
impl RequiredCapabilities<'_> {
    fn installed(&self, providers: &MenuProviders) -> bool {
        providers.owner(MenuRoute::Magic).is_some()
            && providers.owner(MenuRoute::Abilities).is_some()
            && self.chat.is_some()
            && self.items.is_some()
            && self.viewport.is_some()
            && self.item_focus.is_some()
    }
}

pub struct WorldCommandsPlugin;
impl Plugin for WorldCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<State>()
            .add_message::<WorldCommandsRight>()
            .add_message::<ProviderMenuAction>()
            .configure_sets(
                Update,
                WorldCommandsSet::Effects
                    .in_set(provider_menu::NativeProviderMenuSet::Effects)
                    .after(super::engaged_action_menu::EngagedActionMenuSet::Finalize)
                    .before(kuluu_render::hud::target_action_menu::update_target_action_menu),
            )
            .add_systems(
                Update,
                publish
                    .in_set(MenuNavigationSet::Providers)
                    .run_if(in_state(crate::view_native::AppPhase::InGame)),
            )
            .add_systems(
                Update,
                (handoff, effects, publish)
                    .chain()
                    .in_set(WorldCommandsSet::Effects)
                    .run_if(in_state(crate::view_native::AppPhase::InGame)),
            )
            .add_systems(OnExit(crate::view_native::AppPhase::InGame), reset);
    }
}
fn has_parent(stack: &MenuStack) -> bool {
    stack.levels.iter().any(|level| {
        level.kind
            == MenuKind::Provided {
                route: MenuRoute::WorldCommands,
                page: MenuPageId::ROOT,
            }
    })
}
fn owns(mode: &InputMode) -> bool {
    match mode {
        InputMode::Menu(stack) => has_parent(stack),
        InputMode::SubTarget(state) => owns(&state.return_to),
        InputMode::Chat(buffer) => buffer
            .commands_return
            .as_ref()
            .is_some_and(|checkpoint| has_parent(&checkpoint.stack)),
        _ => false,
    }
}
fn revoke_owned(mode: &mut InputMode) {
    if let InputMode::Chat(buffer) = mode {
        buffer.commands_return = None;
    } else if owns(mode) {
        *mode = InputMode::World;
    }
}
fn reset(
    mut state: ResMut<State>,
    mut providers: Option<ResMut<MenuProviders>>,
    mut mode: Option<ResMut<InputMode>>,
) {
    if let Some(providers) = providers.as_deref_mut() {
        providers.clear_route(MenuRoute::WorldCommands);
    }
    if let Some(mode) = mode.as_deref_mut() {
        revoke_owned(mode);
    }
    *state = State::default();
}
fn publish(
    mut providers: Option<ResMut<MenuProviders>>,
    scene: Option<Res<SceneState>>,
    text: Option<Res<kuluu_render::catalogue_text::OriginalCatalogueText>>,
    presenter: Option<Res<WorldCommandsPresentationAvailable>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    art: WorldCommandsArtAccess,
    availability: Option<Res<SelfChatAvailability>>,
    capabilities: RequiredCapabilities,
    mut state: ResMut<State>,
) {
    let Some(providers) = providers.as_deref_mut() else {
        return;
    };
    let source = scene
        .as_deref()
        .filter(|scene| scene.snapshot.stage == kuluu_snapshot::Stage::InZone)
        .and_then(|scene| {
            scene
                .snapshot
                .self_char_id
                .filter(|id| *id != 0)
                .map(|id| (id, scene.snapshot.zone_generation))
        });
    let help = text.as_deref().and_then(|text| {
        WorldCommand::ALL
            .into_iter()
            .map(|row| text.world_commands_help(row.help()).map(str::to_owned))
            .collect::<Result<Vec<_>, _>>()
            .ok()
    });
    let Some(((self_id, zone), help)) = source
        .zip(help)
        .filter(|_| presenter.is_some() && input.is_some() && capabilities.installed(providers))
    else {
        providers.clear_route(MenuRoute::WorldCommands);
        return;
    };
    if providers.owner(MenuRoute::WorldCommands).is_none()
        && providers.register(MenuRoute::WorldCommands, OWNER).is_err()
    {
        return;
    }
    if providers.owner(MenuRoute::WorldCommands) != Some(OWNER) {
        return;
    }
    let context = (
        self_id,
        zone,
        text.as_ref().map_or(0, |text| text.generation()),
        art.generation(),
    );
    if state.context != Some(context) {
        providers.clear_route(MenuRoute::WorldCommands);
        state.context = Some(context);
    }
    let rows = WorldCommand::ALL
        .into_iter()
        .zip(help)
        .map(|(row, help)| MenuProviderRow {
            id: row.id(),
            label: row.label().into(),
            help,
            enabled: true,
            action: MenuRowAction::Domain(MenuActionId(row.id().0)),
        })
        .collect();
    providers
        .publish_presented(
            MenuRoute::WorldCommands,
            OWNER,
            MenuPageId::ROOT,
            MenuPageContent {
                title: "Commands".into(),
                rows,
                vertical: MenuVerticalPolicy::Wrap,
                presentation: MenuPresentation {
                    surface: if art.ready() {
                        MenuSurface::FeatureOwned
                    } else {
                        MenuSurface::Generic
                    },
                    ..default()
                },
            },
        )
        .expect("World Commands has one owner and five distinct rows");
    let chat = availability.as_deref().and_then(|source| {
        let identity = source.identity()?;
        if identity.0 != self_id || identity.1 != zone {
            return None;
        }
        Some((
            (identity, source.revision()?),
            [source.linkshell(0)?, source.linkshell(1)?, source.unity()?],
        ))
    });
    let Some((chat_context, chat_available)) = chat else {
        providers.clear_page(
            MenuRoute::WorldCommands,
            kuluu_render::hud::world_commands::CHAT_MODES,
        );
        state.chat_context = None;
        state.chat_available = None;
        return;
    };
    if state.chat_context != Some(chat_context) {
        providers.clear_page(
            MenuRoute::WorldCommands,
            kuluu_render::hud::world_commands::CHAT_MODES,
        );
        state.chat_context = Some(chat_context);
    }
    state.chat_available = Some(chat_available);
    let rows = WorldChatMode::ALL
        .into_iter()
        .map(|row| {
            let label = match row {
                WorldChatMode::Linkshell1 | WorldChatMode::Linkshell2 => {
                    let slot = usize::from(row == WorldChatMode::Linkshell2);
                    if !chat_available[slot] {
                        format!("{}  No Linkshell", row.label())
                    } else {
                        availability
                            .as_deref()
                            .and_then(|source| source.linkshell_name(slot))
                            .filter(|name| !name.is_empty())
                            .map_or_else(
                                || row.label().into(),
                                |name| format!("{}  {name}", row.label()),
                            )
                    }
                }
                WorldChatMode::Unity if !chat_available[2] => "Unity  No Unity".into(),
                _ => row.label().into(),
            };
            MenuProviderRow {
                id: row.id(),
                label,
                help: "Set your default chat mode.".into(),
                enabled: true,
                action: if match row {
                    WorldChatMode::Linkshell1 => !chat_available[0],
                    WorldChatMode::Linkshell2 => !chat_available[1],
                    WorldChatMode::Unity => !chat_available[2],
                    _ => false,
                } {
                    MenuRowAction::ReadOnly
                } else {
                    MenuRowAction::Domain(MenuActionId(row.id().0))
                },
            }
        })
        .collect();
    providers
        .publish_presented(
            MenuRoute::WorldCommands,
            OWNER,
            kuluu_render::hud::world_commands::CHAT_MODES,
            MenuPageContent {
                title: "Chat".into(),
                rows,
                vertical: MenuVerticalPolicy::Wrap,
                presentation: MenuPresentation {
                    surface: if chat_available == [false; 3] && art.chat_ready() {
                        MenuSurface::FeatureOwned
                    } else {
                        MenuSurface::Generic
                    },
                    ..default()
                },
            },
        )
        .expect("chat mode rows have unique semantic identities");
}
fn handoff(
    mut state: ResMut<State>,
    mut mode: ResMut<InputMode>,
    scene: Res<SceneState>,
    target: Res<Target>,
    mut providers: Option<ResMut<MenuProviders>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    presenter: Option<Res<WorldCommandsPresentationAvailable>>,
    trade: Option<Res<kuluu_render::hud::trade::TradeState>>,
    capabilities: RequiredCapabilities,
) {
    let valid = |entry: WorldCommandsEntry| {
        scene.snapshot.stage == kuluu_snapshot::Stage::InZone
            && scene.snapshot.self_char_id == Some(entry.self_id)
            && scene.snapshot.zone_generation == entry.zone_generation
    };
    let ready = input.is_some()
        && presenter.is_some()
        && providers.as_ref().is_some_and(|p| {
            p.owner(MenuRoute::WorldCommands) == Some(OWNER)
                && capabilities.installed(p)
                && p.projection(MenuRoute::WorldCommands, MenuPageId::ROOT)
                    .is_some()
        });
    if let InputMode::Chat(buffer) = &mut *mode {
        if buffer.commands_return.as_ref().is_some_and(|checkpoint| {
            !valid(checkpoint.entry)
                || providers.as_ref().is_none_or(|providers| {
                    providers.resolve(checkpoint.selection).is_err()
                        || providers
                            .projection(checkpoint.source.route, checkpoint.source.page)
                            .is_none_or(|page| page.key != checkpoint.source)
                })
        }) {
            buffer.commands_return = None;
        }
    }
    if let Some(session) = &state.session {
        if !valid(session.entry)
            || trade.as_ref().is_some_and(|trade| trade.open)
            || (target.id.is_some() && !matches!(*mode, InputMode::SubTarget(_)))
        {
            revoke_owned(&mut mode);
            state.session = None;
        } else if owns(&mode) && !ready {
            if matches!(*mode, InputMode::Chat(_)) {
                revoke_owned(&mut mode);
            } else {
                let mut legacy = session.legacy.clone();
                legacy.world_commands_entry = None;
                *mode = InputMode::TargetAction(legacy);
            }
            state.session = None;
        } else if !owns(&mode) {
            state.session = None;
        }
    }
    let InputMode::TargetAction(legacy) = &mut *mode else {
        return;
    };
    let Some(entry) = legacy.world_commands_entry.take() else {
        return;
    };
    if !valid(entry)
        || !ready
        || target.id.is_some()
        || legacy.ctx.has_target
        || legacy.ctx.engaged
        || legacy.ctx.modern_mount
        || legacy.ctx.can_fish
        || legacy.sub.is_some()
        || legacy.dismount_confirm
        || trade.as_ref().is_some_and(|trade| trade.open)
    {
        return;
    }
    state.session = Some(Session {
        entry,
        legacy: legacy.clone(),
    });
    if let Some(providers) = providers.as_deref_mut() {
        providers.clear_route(MenuRoute::WorldCommands);
        providers.clear_route(MenuRoute::Magic);
        providers.clear_route(MenuRoute::Abilities);
    }
    *mode = InputMode::Menu(MenuStack::direct(MenuKind::Provided {
        route: MenuRoute::WorldCommands,
        page: MenuPageId::ROOT,
    }));
}
fn effects(
    mut actions: MessageReader<ProviderMenuAction>,
    mut right: MessageReader<WorldCommandsRight>,
    providers: Option<Res<MenuProviders>>,
    mut mode: ResMut<InputMode>,
    state: Res<State>,
    scene: Res<SceneState>,
    target: Res<Target>,
    mut bag: Option<ResMut<kuluu_render::hud::item_screen::ItemScreenContainer>>,
    mut default_chat: Option<ResMut<DefaultChatMode>>,
    availability: Option<Res<SelfChatAvailability>>,
    mut key_handoff: Option<ResMut<super::chat::ChatKeyHandoff>>,
) {
    let Some(providers) = providers.as_deref() else {
        return;
    };
    let Some(session) = &state.session else {
        return;
    };
    if scene.snapshot.self_char_id != Some(session.entry.self_id)
        || scene.snapshot.zone_generation != session.entry.zone_generation
        || scene.snapshot.stage != kuluu_snapshot::Stage::InZone
        || target.id.is_some()
    {
        return;
    }
    let requests = actions
        .read()
        .filter(|event| {
            event.selection.projection.route == MenuRoute::WorldCommands
                && event.action.0 == event.selection.row.0
        })
        .map(|event| (event.selection, false))
        .chain(right.read().map(|event| (event.0, true)))
        .collect::<Vec<_>>();
    for (selection, sideways) in requests {
        let InputMode::Menu(stack) = &mut *mode else {
            continue;
        };
        let Some(level) = stack.current() else {
            continue;
        };
        if level.kind
            != (MenuKind::Provided {
                route: MenuRoute::WorldCommands,
                page: selection.projection.page,
            })
        {
            continue;
        }
        let Ok(row) = providers.resolve(selection) else {
            continue;
        };
        if row.action != MenuRowAction::Domain(MenuActionId(row.id.0)) {
            continue;
        }
        if selection.projection.page == kuluu_render::hud::world_commands::CHAT_MODES {
            let Some(default_chat) = default_chat.as_deref_mut() else {
                continue;
            };
            let Some(chat_mode) = WorldChatMode::from_id(row.id) else {
                continue;
            };
            let next = match chat_mode {
                WorldChatMode::Say => Some(ChatComposeChannel::Say),
                WorldChatMode::Party => Some(ChatComposeChannel::Party),
                WorldChatMode::Shout => Some(ChatComposeChannel::Shout),
                WorldChatMode::Tell => None,
                WorldChatMode::Linkshell1
                    if availability
                        .as_deref()
                        .and_then(|source| source.linkshell(0))
                        == Some(true) =>
                {
                    Some(ChatComposeChannel::Linkshell1)
                }
                WorldChatMode::Linkshell2
                    if availability
                        .as_deref()
                        .and_then(|source| source.linkshell(1))
                        == Some(true) =>
                {
                    Some(ChatComposeChannel::Linkshell2)
                }
                WorldChatMode::Unity if state.chat_available.is_some_and(|ready| ready[2]) => {
                    Some(ChatComposeChannel::Unity)
                }
                _ => continue,
            };
            if let Some(next) = next {
                default_chat.0 = next;
            }
            let mut parent = stack.clone();
            parent.pop();
            let Some(root) = providers.projection(MenuRoute::WorldCommands, MenuPageId::ROOT)
            else {
                continue;
            };
            let checkpoint = CommandsChatReturn {
                source: selection.projection,
                stack: parent,
                entry: session.entry,
                selection: MenuRowSelection {
                    projection: root.key,
                    row: WorldCommand::Chat.id(),
                },
            };
            let mut buffer = ChatBuffer::empty();
            buffer.channel = Some(default_chat.0);
            buffer.commands_return = Some(checkpoint);
            if let Some(handoff) = key_handoff.as_deref_mut() {
                handoff.commit(selection, session.entry, &mut buffer);
            }
            *mode = InputMode::Chat(buffer);
            continue;
        }
        if selection.projection.page != MenuPageId::ROOT {
            continue;
        }
        let Some(command) = WorldCommand::from_id(row.id) else {
            continue;
        };
        if sideways && command != WorldCommand::Magic && command != WorldCommand::Chat {
            continue;
        }
        match command {
            WorldCommand::Chat if !sideways => {
                let Some(default_chat) = default_chat.as_deref() else {
                    continue;
                };
                let mut buffer = ChatBuffer::empty();
                buffer.channel = Some(default_chat.0);
                if let Some(handoff) = key_handoff.as_deref_mut() {
                    handoff.commit(selection, session.entry, &mut buffer);
                }
                *mode = InputMode::Chat(buffer);
            }
            WorldCommand::Chat if sideways => {
                if providers
                    .projection(
                        MenuRoute::WorldCommands,
                        kuluu_render::hud::world_commands::CHAT_MODES,
                    )
                    .is_some()
                {
                    stack.world_commands_caller = Some(WorldCommandsCaller::ChatModes);
                    stack.push(MenuKind::Provided {
                        route: MenuRoute::WorldCommands,
                        page: kuluu_render::hud::world_commands::CHAT_MODES,
                    });
                    stack.current_mut().unwrap().cursor = default_chat
                        .as_deref()
                        .map_or(0, |mode| WorldChatMode::for_channel(mode.0) as usize);
                }
            }
            WorldCommand::Magic if sideways => {
                if providers
                    .projection(MenuRoute::Magic, MAGIC_CATEGORIES)
                    .is_some()
                {
                    stack.world_commands_caller = Some(WorldCommandsCaller::MagicCategories);
                    stack.push(MenuKind::Provided {
                        route: MenuRoute::Magic,
                        page: MAGIC_CATEGORIES,
                    });
                }
            }
            WorldCommand::Magic | WorldCommand::Trust => {
                let (page, caller) = if command == WorldCommand::Magic {
                    (MAGIC_ALL, WorldCommandsCaller::Magic)
                } else {
                    (MAGIC_TRUST, WorldCommandsCaller::Trust)
                };
                if providers.projection(MenuRoute::Magic, page).is_some() {
                    stack.world_commands_caller = Some(caller);
                    stack.push(MenuKind::Provided {
                        route: MenuRoute::Magic,
                        page,
                    });
                }
            }
            WorldCommand::Abilities => {
                if providers
                    .projection(MenuRoute::Abilities, ABILITY_CATEGORIES)
                    .is_some()
                {
                    stack.world_commands_caller = Some(WorldCommandsCaller::Abilities);
                    stack.push(MenuKind::Provided {
                        route: MenuRoute::Abilities,
                        page: ABILITY_CATEGORIES,
                    });
                }
            }
            WorldCommand::Items => {
                if let Some(bag) = bag.as_deref_mut() {
                    bag.0 = ffxi_proto::map::container::LOC_INVENTORY;
                    stack.world_commands_caller = Some(WorldCommandsCaller::Items);
                    stack.push(MenuKind::Items);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render::hud::action_model::TargetActionContext;
    use kuluu_render::input_mode::TargetActionState;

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
                WorldCommand::ALL
                    .into_iter()
                    .map(|row| MenuProviderRow {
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
        let mut legacy = TargetActionState::open(TargetActionContext::default());
        legacy.witness_world_entry(None, Some(3), 7);
        world.insert_resource(InputMode::TargetAction(legacy));
        world
    }

    #[test]
    fn opener_witness_handoffs_once_and_retires_previous_row_events() {
        let mut world = world();
        let old = world
            .resource::<MenuProviders>()
            .projection(MenuRoute::WorldCommands, MenuPageId::ROOT)
            .unwrap()
            .key;
        world.run_system_once(handoff).unwrap();
        let InputMode::Menu(stack) = world.resource::<InputMode>() else {
            panic!("shared menu");
        };
        assert_eq!(stack.current().unwrap().cursor, 0);
        assert_eq!(stack.levels.len(), 1);
        let new = route(&mut world.resource_mut::<MenuProviders>());
        assert_ne!(old, new);
        assert!(world
            .resource::<MenuProviders>()
            .resolve(MenuRowSelection {
                projection: old,
                row: WorldCommand::Chat.id()
            })
            .is_err());
        world.run_system_once(handoff).unwrap();
        assert!(matches!(world.resource::<InputMode>(), InputMode::Menu(_)));
    }

    #[test]
    fn omitted_presenter_retains_legacy_and_cannot_reuse_the_witness() {
        let mut world = world();
        world.remove_resource::<WorldCommandsPresentationAvailable>();
        world.run_system_once(handoff).unwrap();
        let InputMode::TargetAction(legacy) = world.resource::<InputMode>() else {
            panic!("legacy context");
        };
        assert!(legacy.world_commands_entry.is_none());
        world.insert_resource(WorldCommandsPresentationAvailable);
        world.run_system_once(handoff).unwrap();
        assert!(matches!(
            world.resource::<InputMode>(),
            InputMode::TargetAction(_)
        ));
    }

    #[test]
    fn actor_loss_closes_only_owned_context() {
        let mut world = world();
        world.run_system_once(handoff).unwrap();
        route(&mut world.resource_mut::<MenuProviders>());
        world.resource_mut::<SceneState>().snapshot.zone_generation += 1;
        world.run_system_once(handoff).unwrap();
        assert!(matches!(world.resource::<InputMode>(), InputMode::World));
        *world.resource_mut::<InputMode>() = InputMode::Chat(ChatBuffer::with_prefix("unrelated"));
        world.run_system_once(handoff).unwrap();
        let InputMode::Chat(buffer) = world.resource::<InputMode>() else {
            panic!("unrelated editor");
        };
        assert_eq!(buffer.text, "unrelated");
    }
    #[test]
    fn owned_chat_draft_survives_checkpoint_source_provider_and_actor_loss() {
        for loss in 0..8 {
            let mut world = world();
            world.run_system_once(handoff).unwrap();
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
            world.run_system_once(handoff).unwrap();
            let InputMode::Chat(buffer) = world.resource::<InputMode>() else {
                panic!("the chat owner retains the editor");
            };
            assert_eq!(buffer.text, "retain my draft");
            assert_eq!(buffer.cursor(), cursor);
            assert_eq!(buffer.channel, Some(ChatComposeChannel::Party));
            assert!(buffer.commands_return.is_none());
        }
    }

    fn chat_sources() -> kuluu_snapshot::SelfChatSources {
        use kuluu_snapshot::{
            ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource, ChatSourceValue,
        };
        kuluu_snapshot::SelfChatSources {
            self_id: 3,
            zone_generation: 7,
            epoch: 1,
            revision: 1,
            linkshells: std::array::from_fn(|_| ChatLinkshellSource {
                reference: ChatSourceValue::initialized(ChatLinkshellReference::default()),
                item: ChatSourceValue::initialized(ChatLinkshellItem::default()),
            }),
            linkshell_bypass: ChatSourceValue::initialized(0),
            unity_affiliation: ChatSourceValue::initialized(0),
            unity_ready: ChatSourceValue::initialized(false),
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
            .add_message::<kuluu_render::hud::quick_action::QuickActionActivated>()
            .add_message::<kuluu_render::hud::target_action_menu::TargetActionActivated>()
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
        let mut legacy = TargetActionState::open(TargetActionContext::default());
        legacy.witness_world_entry(None, Some(3), 7);
        app.insert_resource(InputMode::TargetAction(legacy));
        app.update();
        assert!(
            matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().is_some_and(|level| level.kind == MenuKind::Provided { route: MenuRoute::WorldCommands, page: MenuPageId::ROOT }))
        );
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue text"]
    fn canonical_chat_selector_publishes_and_real_editor_returns_preserve_the_default_without_sending(
    ) {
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
        assert_eq!(page.rows[3].label, "Linkshell 1  No Linkshell");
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
    fn canonical_pointer_selection_and_source_republication_preserve_drafts_and_reject_stale_rows()
    {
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
    fn canonical_positive_membership_uses_truthful_generic_rows_and_existing_composer_without_sending(
    ) {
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
        assert_eq!(page.presentation.surface, MenuSurface::Generic);
        assert_eq!(page.rows[3].label, "Linkshell 1  Native Shell");
        assert!(!page.rows[3].label.contains("No Linkshell"));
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
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
    fn canonical_selector_uses_completed_chat_anchor_and_one_complete_required_surface() {
        use kuluu_render::catalogue_panel_gate::{
            CataloguePanelImageDependencies, CataloguePanelRequest,
        };
        let (mut app, mut rx) = canonical_chat_app();
        install_prepared_fixture(&mut app);
        open_commands(&mut app);
        ordinary_key(&mut app, Key::ArrowRight);
        let world = app.world_mut();
        let mut surfaces = world.query::<(
            Entity,
            &Node,
            &CataloguePanelRequest,
            &CataloguePanelImageDependencies,
        )>();
        let (surface, node, request, images) = surfaces.single(world).unwrap();
        assert_eq!(
            (node.left, node.top, node.width, node.height),
            (Val::Px(16.0), Val::Px(496.0), Val::Px(112.0), Val::Px(88.0))
        );
        let required: std::collections::BTreeSet<_> =
            request.required_quads.iter().copied().collect();
        assert_eq!(required.len(), request.required_quads.len());
        assert!(required.len() > 100);
        assert_eq!(images.subtrees.len(), 6);
        let pointer = images.subtrees[0];
        let children = world.get::<Children>(surface).unwrap();
        assert_eq!(
            children
                .iter()
                .filter(
                    |entity| world.get::<Node>(*entity).is_some_and(|node| node.left
                        == Val::Px(114.0)
                        && node.top == Val::Px(-32.0)
                        && node.width == Val::Px(252.0)
                        && node.height == Val::Px(120.0))
                )
                .count(),
            1
        );
        let mut descendants = Vec::new();
        let mut pending = vec![surface];
        while let Some(entity) = pending.pop() {
            if let Some(children) = world.get::<Children>(entity) {
                pending.extend(children.iter());
            }
            if world
                .get::<kuluu_render::byte_space_ui::ByteSpaceUiQuad>(entity)
                .is_some()
            {
                descendants.push(entity);
            }
        }
        assert_eq!(
            descendants
                .into_iter()
                .collect::<std::collections::BTreeSet<_>>(),
            required
        );
        assert!(world
            .get::<ChildOf>(pointer)
            .is_some_and(|parent| parent.parent() == surface));
        assert!(rx.try_recv().is_err());
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
    fn canonical_required_art_image_loss_revokes_only_chat_return_and_restores_capability() {
        let (mut app, mut rx) = canonical_chat_app();
        install_prepared_fixture(&mut app);
        open_commands(&mut app);
        ordinary_key(&mut app, Key::ArrowRight);
        ordinary_key(&mut app, Key::ArrowDown);
        ordinary_key(&mut app, Key::ArrowDown);
        ordinary_key(&mut app, Key::Enter);
        ordinary_key(&mut app, Key::Character("preserved".into()));
        let image_id = app
            .world()
            .resource::<kuluu_render::catalogue_art::CatalogueArt>()
            .chat_caption(kuluu_render::catalogue_art::CatalogueChatCaption::Say)
            .unwrap()
            .parts()[0]
            .prepared
            .image
            .id();
        let image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(image_id)
            .unwrap();
        app.update();
        let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
            panic!("sole editor owner");
        };
        assert_eq!(buffer.text, "preserved");
        assert!(buffer.commands_return.is_none());
        assert_eq!(
            app.world()
                .resource::<MenuProviders>()
                .projection(
                    MenuRoute::WorldCommands,
                    kuluu_render::hud::world_commands::CHAT_MODES
                )
                .unwrap()
                .presentation
                .surface,
            MenuSurface::Generic
        );
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .insert(image_id, image)
            .unwrap();
        app.update();
        assert_eq!(
            app.world()
                .resource::<MenuProviders>()
                .projection(
                    MenuRoute::WorldCommands,
                    kuluu_render::hud::world_commands::CHAT_MODES
                )
                .unwrap()
                .presentation
                .surface,
            MenuSurface::FeatureOwned
        );
        let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
            panic!("no automatic modal reopening");
        };
        assert_eq!(buffer.text, "preserved");
        assert!(buffer.commands_return.is_none());
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn omitted_required_capability_keeps_legacy_and_unrelated_root_contexts() {
        for missing in 0..6 {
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
                _ => {
                    world.remove_resource::<kuluu_render::hud::item_detail::ItemMenuFocus>();
                }
            }
            world.run_system_once(handoff).unwrap();
            assert!(
                matches!(world.resource::<InputMode>(), InputMode::TargetAction(state) if state.world_commands_entry.is_none())
            );
            *world.resource_mut::<InputMode>() = InputMode::Menu(MenuStack::root());
            world.run_system_once(handoff).unwrap();
            assert!(
                matches!(world.resource::<InputMode>(), InputMode::Menu(stack) if stack.current().unwrap().kind == MenuKind::Root)
            );
        }
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue text"]
    fn canonical_missing_family_owners_prevent_takeover_but_unready_owned_sources_do_not_fallback()
    {
        for (magic, abilities) in [(false, true), (true, false), (true, true)] {
            let (mut app, mut rx) = canonical_chat_app_with_families(magic, abilities);
            let mut legacy = TargetActionState::open(TargetActionContext::default());
            legacy.witness_world_entry(None, Some(3), 7);
            app.insert_resource(InputMode::TargetAction(legacy));
            app.update();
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
                assert!(
                    matches!(app.world().resource::<InputMode>(), InputMode::TargetAction(state) if state.world_commands_entry.is_none())
                );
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
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
    fn canonical_resize_preserves_art_selection_and_relative_hit_geometry_then_recovers() {
        use bevy::ui_widgets::Button;
        use kuluu_render::catalogue_panel_gate::CataloguePanelRequest;
        let (mut app, mut rx) = canonical_chat_app();
        install_prepared_fixture(&mut app);
        open_commands(&mut app);
        ordinary_key(&mut app, Key::ArrowRight);
        ordinary_key(&mut app, Key::ArrowDown);
        ordinary_key(&mut app, Key::ArrowDown);
        let inspect = |world: &mut World| {
            let mut surfaces =
                world.query_filtered::<(Entity, &Node), With<CataloguePanelRequest>>();
            let (surface, node) = surfaces.single(world).unwrap();
            let top = node.top;
            let mut pending = vec![surface];
            let mut ids = std::collections::BTreeSet::new();
            let mut hit_tops = Vec::new();
            while let Some(entity) = pending.pop() {
                if let Some(children) = world.get::<Children>(entity) {
                    pending.extend(children.iter());
                }
                if let Some(quad) =
                    world.get::<kuluu_render::byte_space_ui::ByteSpaceUiQuad>(entity)
                {
                    ids.insert(quad.prepared.image.id());
                }
                if let Some(image) = world.get::<ImageNode>(entity) {
                    ids.insert(image.image.id());
                }
                if world.get::<Button>(entity).is_some()
                    && world
                        .get::<Node>(entity)
                        .is_some_and(|node| node.width == Val::Px(252.0))
                {
                    hit_tops.push(world.get::<Node>(entity).unwrap().top);
                }
            }
            hit_tops.reverse();
            (top, ids, hit_tops)
        };
        let baseline = inspect(app.world_mut());
        assert_eq!(baseline.0, Val::Px(496.0));
        assert_eq!(
            baseline.2,
            (0..7)
                .map(|slot| Val::Px(4.0 + slot as f32 * 16.0))
                .collect::<Vec<_>>()
        );
        {
            let world = app.world_mut();
            let mut windows =
                world.query_filtered::<&mut Window, With<bevy::window::PrimaryWindow>>();
            windows
                .single_mut(world)
                .unwrap()
                .resolution
                .set(1280.0, 800.0);
            let mut panels = world.query_filtered::<&mut UiGlobalTransform, With<kuluu_render::hud::chat_panel::ChatPanel>>();
            *panels.single_mut(world).unwrap() = UiGlobalTransform::from(
                bevy::math::Affine2::from_translation(Vec2::new(570.0, 714.0)),
            );
        }
        app.update();
        app.update();
        let resized = inspect(app.world_mut());
        assert_eq!(resized.0, Val::Px(576.0));
        assert_eq!(resized.1, baseline.1);
        assert_eq!(resized.2, baseline.2);
        assert!(
            matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().unwrap().cursor == 2)
        );
        assert_eq!(
            app.world()
                .resource::<MenuProviders>()
                .projection(
                    MenuRoute::WorldCommands,
                    kuluu_render::hud::world_commands::CHAT_MODES
                )
                .unwrap()
                .presentation
                .surface,
            MenuSurface::FeatureOwned
        );
        {
            let world = app.world_mut();
            let mut windows =
                world.query_filtered::<&mut Window, With<bevy::window::PrimaryWindow>>();
            windows
                .single_mut(world)
                .unwrap()
                .resolution
                .set(1280.0, 720.0);
            let mut panels = world.query_filtered::<&mut UiGlobalTransform, With<kuluu_render::hud::chat_panel::ChatPanel>>();
            *panels.single_mut(world).unwrap() = UiGlobalTransform::from(
                bevy::math::Affine2::from_translation(Vec2::new(570.0, 634.0)),
            );
        }
        app.update();
        app.update();
        assert_eq!(inspect(app.world_mut()), baseline);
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
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
    fn canonical_context_art_is_atomic_ordered_and_uses_all_animated_pointer_frames() {
        use bevy::ui_widgets::Button;
        use kuluu_render::byte_space_ui::{ByteSpaceUiBlend, ByteSpaceUiQuad};
        use kuluu_render::catalogue_art::{
            CatalogueArt, CatalogueBody, CatalogueBodyProfile, CatalogueBodyStyle,
            CatalogueContextCaption,
        };
        use kuluu_render::catalogue_panel_gate::{
            CataloguePanelImageDependencies, CataloguePanelRequest,
        };
        use kuluu_render::hud::world_commands::MAGIC_CATEGORIES;
        let (mut app, mut rx) = canonical_chat_app();
        install_prepared_fixture(&mut app);
        install_family_data(&mut app);
        app.insert_resource(Time::<()>::default());
        open_commands(&mut app);
        ordinary_key(&mut app, Key::ArrowDown);
        ordinary_key(&mut app, Key::ArrowRight);
        let magic_key = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Magic, MAGIC_CATEGORIES)
            .unwrap()
            .key;
        let (surface, required, pointers) = {
            let world = app.world_mut();
            let mut query = world.query::<(
                Entity,
                &Node,
                &CataloguePanelRequest,
                &CataloguePanelImageDependencies,
            )>();
            let (entity, node, request, images) = query.single(world).unwrap();
            assert_eq!(
                (node.left, node.top, node.width, node.height),
                (
                    Val::Px(128.0),
                    Val::Px(464.0),
                    Val::Px(112.0),
                    Val::Px(120.0)
                )
            );
            assert_eq!(images.subtrees.len(), 6);
            (
                entity,
                request.required_quads.clone(),
                images.subtrees.clone(),
            )
        };
        let art = app.world().resource::<CatalogueArt>();
        let parent_parts = art
            .body(
                CatalogueBody::QuickCommands,
                Some(CatalogueBodyStyle::Standard),
                Some(CatalogueBodyProfile::NormalFramed),
            )
            .unwrap()
            .parts()
            .len()
            + [
                kuluu_render::catalogue_art::CatalogueCaption::Chat,
                kuluu_render::catalogue_art::CatalogueCaption::Magic,
                kuluu_render::catalogue_art::CatalogueCaption::Abilities,
                kuluu_render::catalogue_art::CatalogueCaption::Trust,
                kuluu_render::catalogue_art::CatalogueCaption::Items,
            ]
            .iter()
            .map(|caption| art.quick_caption(*caption).unwrap().parts().len())
            .sum::<usize>();
        assert_eq!(required.len(), parent_parts + 23 + 132);
        assert_eq!(
            required
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            required.len()
        );
        let world = app.world();
        assert_eq!(
            pointers
                .iter()
                .filter(|id| world.get::<Visibility>(**id) == Some(&Visibility::Inherited))
                .count(),
            1
        );
        let pointer = pointers[0];
        let frame_node = world.get::<Node>(pointer).unwrap();
        let image = world
            .get::<Children>(pointer)
            .unwrap()
            .iter()
            .next()
            .unwrap();
        let image_node = world.get::<Node>(image).unwrap();
        let (Val::Px(x), Val::Px(y), Val::Px(ix), Val::Px(iy)) = (
            frame_node.left,
            frame_node.top,
            image_node.left,
            image_node.top,
        ) else {
            panic!("absolute pointer geometry");
        };
        assert_eq!(
            Vec2::new(128.0 + x + ix, 464.0 + y + iy),
            Vec2::new(117.0, 467.0)
        );
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(1.0 / 15.0));
        app.update();
        assert!(
            app.world().get_entity(surface).is_ok(),
            "animation preserves the surface and projections"
        );
        assert_eq!(
            app.world().get::<Visibility>(pointers[0]),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.world().get::<Visibility>(pointers[1]),
            Some(&Visibility::Inherited)
        );
        let image_id = app
            .world()
            .resource::<CatalogueArt>()
            .context_caption(CatalogueContextCaption::WhiteMagic)
            .unwrap()
            .parts()[0]
            .prepared
            .image
            .id();
        let image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(image_id)
            .unwrap();
        app.update();
        let missing = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Magic, MAGIC_CATEGORIES)
            .unwrap();
        assert_eq!(missing.presentation.surface, MenuSurface::Generic);
        assert!(missing.rows.iter().all(|row| !row.enabled));
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .is_none());
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(
                MenuRoute::Magic,
                kuluu_render::hud::world_commands::magic_category_page(
                    kuluu_render::hud::catalogue_menu::MagicCategory::White
                )
            )
            .is_none());
        assert_ne!(missing.key, magic_key);
        let providers = app.world().resource::<MenuProviders>();
        let abilities = providers
            .projection(MenuRoute::Abilities, ABILITY_CATEGORIES)
            .unwrap();
        assert_eq!(abilities.presentation.surface, MenuSurface::FeatureOwned);
        assert!(providers
            .projection(MenuRoute::Abilities, MenuPageId::ROOT)
            .is_some());
        app.world_mut()
            .resource_mut::<Messages<kuluu_render::hud::menu::MenuRowActivated>>()
            .write(kuluu_render::hud::menu::MenuRowActivated {
                slot: 0,
                provider: Some(MenuRowSelection {
                    projection: magic_key,
                    row: MenuRowId(1),
                }),
            });
        app.update();
        assert!(app.world().get_entity(surface).is_err());
        assert_eq!(
            current_kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MAGIC_CATEGORIES
            })
        );
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .insert(image_id, image)
            .unwrap();
        app.update();
        assert_eq!(
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::Magic, MAGIC_CATEGORIES)
                .unwrap()
                .presentation
                .surface,
            MenuSurface::FeatureOwned
        );
        ordinary_key(&mut app, Key::Escape);
        ordinary_key(&mut app, Key::ArrowDown);
        ordinary_key(&mut app, Key::Enter);
        let ability_key = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Abilities, ABILITY_CATEGORIES)
            .unwrap()
            .key;
        let ability_image_id = app
            .world()
            .resource::<CatalogueArt>()
            .context_caption(CatalogueContextCaption::JobAbilities)
            .unwrap()
            .parts()[0]
            .prepared
            .image
            .id();
        let ability_image = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(ability_image_id)
            .unwrap();
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        let affected = providers
            .projection(MenuRoute::Abilities, ABILITY_CATEGORIES)
            .unwrap();
        assert_eq!(affected.presentation.surface, MenuSurface::Generic);
        assert_ne!(affected.key, ability_key);
        assert!(affected
            .rows
            .iter()
            .filter(|row| matches!(row.action, MenuRowAction::OpenPage(_)))
            .all(|row| !row.enabled));
        assert!(providers
            .projection(MenuRoute::Abilities, MenuPageId::ROOT)
            .is_none());
        assert_eq!(
            providers
                .projection(MenuRoute::Magic, MAGIC_CATEGORIES)
                .unwrap()
                .presentation
                .surface,
            MenuSurface::FeatureOwned
        );
        assert!(providers
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .is_some());
        app.world_mut()
            .resource_mut::<Messages<kuluu_render::hud::menu::MenuRowActivated>>()
            .write(kuluu_render::hud::menu::MenuRowActivated {
                slot: 0,
                provider: Some(MenuRowSelection {
                    projection: ability_key,
                    row: MenuRowId(1),
                }),
            });
        app.update();
        assert_eq!(
            current_kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Abilities,
                page: ABILITY_CATEGORIES
            })
        );
        assert!(rx.try_recv().is_err());
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .insert(ability_image_id, ability_image)
            .unwrap();
        app.update();
        assert_eq!(
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::Abilities, ABILITY_CATEGORIES)
                .unwrap()
                .presentation
                .surface,
            MenuSurface::FeatureOwned
        );
        let world = app.world_mut();
        let mut query = world.query::<(
            Entity,
            &Node,
            &CataloguePanelRequest,
            &CataloguePanelImageDependencies,
        )>();
        let (entity, node, request, images) = query.single(world).unwrap();
        assert_eq!(
            (node.left, node.top, node.width, node.height),
            (Val::Px(16.0), Val::Px(494.0), Val::Px(112.0), Val::Px(90.0))
        );
        assert_eq!(request.required_quads.len(), 19 + 96 + 12);
        assert_eq!(images.subtrees.len(), 6);
        let hit_tops = world
            .get::<Children>(entity)
            .unwrap()
            .iter()
            .filter(|child| world.get::<Button>(*child).is_some())
            .map(|child| world.get::<Node>(child).unwrap().top)
            .collect::<Vec<_>>();
        assert_eq!(
            hit_tops,
            [
                Val::Px(4.0),
                Val::Px(20.0),
                Val::Px(36.0),
                Val::Px(68.0),
                Val::Px(52.0)
            ]
        );
        let overlay = &request.required_quads[request.required_quads.len() - 12..];
        assert!(overlay[..3]
            .iter()
            .all(|id| world.get::<ByteSpaceUiQuad>(*id).unwrap().blend
                == ByteSpaceUiBlend::SourceAlphaReverseSubtract));
        assert!(overlay[3..]
            .iter()
            .all(|id| world.get::<ByteSpaceUiQuad>(*id).unwrap().blend
                == ByteSpaceUiBlend::SourceAlphaOver));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with qualified October catalogue and UI assets"]
    fn canonical_context_pointer_opens_one_child_and_presenter_loss_restores_generic() {
        use bevy::camera::NormalizedRenderTarget;
        use bevy::picking::backend::HitData;
        use bevy::picking::events::{Pointer, PointerPress};
        use bevy::picking::pointer::{Location, PointerButton, PointerId};
        use bevy::ui_widgets::Button;
        use kuluu_render::catalogue_panel_gate::CataloguePanelRequest;
        use kuluu_render::hud::catalogue_menu::MagicCategory;
        use kuluu_render::hud::world_commands::{
            magic_category_page, WorldCommandsPresentationAvailable, MAGIC_CATEGORIES,
        };
        let (mut app, mut rx) = canonical_chat_app();
        install_prepared_fixture(&mut app);
        install_family_data(&mut app);
        open_commands(&mut app);
        ordinary_key(&mut app, Key::ArrowDown);
        ordinary_key(&mut app, Key::ArrowRight);
        let first = {
            let world = app.world_mut();
            let mut panels = world.query_filtered::<Entity, With<CataloguePanelRequest>>();
            let panel = panels.single(world).unwrap();
            world
                .get::<Children>(panel)
                .unwrap()
                .iter()
                .find(|id| world.get::<Button>(*id).is_some())
                .unwrap()
        };
        app.world_mut()
            .resource_mut::<Messages<PointerPress>>()
            .write(PointerPress {
                entity: first,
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
            });
        app.update();
        assert_eq!(
            current_kind(&app),
            Some(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: magic_category_page(MagicCategory::White)
            })
        );
        assert!(rx.try_recv().is_err());
        assert!(!matches!(
            app.world().resource::<InputMode>(),
            InputMode::SubTarget(_)
        ));
        ordinary_key(&mut app, Key::Escape);
        ordinary_key(&mut app, Key::ArrowRight);
        let retained = app
            .world()
            .resource::<State>()
            .session
            .as_ref()
            .unwrap()
            .legacy
            .clone();
        app.world_mut()
            .remove_resource::<WorldCommandsPresentationAvailable>();
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        assert!(providers
            .projection(MenuRoute::WorldCommands, MenuPageId::ROOT)
            .is_none());
        for route in [MenuRoute::Magic, MenuRoute::Abilities] {
            assert!(providers.projection(route, MenuPageId::ROOT).is_some());
        }
        for (route, page) in [
            (MenuRoute::Magic, MAGIC_CATEGORIES),
            (MenuRoute::Abilities, ABILITY_CATEGORIES),
        ] {
            assert_eq!(
                providers
                    .projection(route, page)
                    .unwrap()
                    .presentation
                    .surface,
                MenuSurface::Generic
            );
        }
        let world = app.world_mut();
        let mut panels = world.query_filtered::<Entity, With<CataloguePanelRequest>>();
        assert_eq!(panels.iter(world).count(), 0);
        let InputMode::TargetAction(legacy) = app.world().resource::<InputMode>() else {
            panic!("presenter omission retains the legacy context");
        };
        assert!(legacy.world_commands_entry.is_none());
        assert_eq!(legacy.cursor, retained.cursor);
        assert_eq!(legacy.chat_mode_idx, retained.chat_mode_idx);
        assert_eq!(legacy.abilities_group_idx, retained.abilities_group_idx);
        assert_eq!(legacy.dismount_confirm, retained.dismount_confirm);
        assert_eq!(legacy.ctx.has_target, retained.ctx.has_target);
        assert_eq!(legacy.ctx.engaged, retained.ctx.engaged);
        assert_eq!(legacy.ctx.target_kind, retained.ctx.target_kind);
        app.world_mut()
            .insert_resource(WorldCommandsPresentationAvailable);
        app.update();
        assert!(matches!(app.world().resource::<InputMode>(),
            InputMode::TargetAction(legacy) if legacy.world_commands_entry.is_none()
                && legacy.cursor == retained.cursor));
        open_commands(&mut app);
        ordinary_key(&mut app, Key::ArrowDown);
        ordinary_key(&mut app, Key::ArrowRight);
        assert_eq!(
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::Magic, MAGIC_CATEGORIES)
                .unwrap()
                .presentation
                .surface,
            MenuSurface::FeatureOwned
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
}
