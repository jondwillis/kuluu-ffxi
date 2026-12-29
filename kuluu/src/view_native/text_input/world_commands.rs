//! The quick Commands list on the shared menu coordinator: its session, its
//! rows for each context, and what the rows do.

use super::chat_availability::{SelfChatAvailability, UnityChatPreference};
use super::engaged_action_menu::EngagedActionMenuOwner;
use super::provider_menu::ProviderMenuAction;
use super::unity::UnityNames;
use super::*;
use crate::recent_tell_store::RecentTells;
use crate::view_native::client_options::ClientOptions;
use bevy::ecs::system::SystemParam;
use kuluu_render::hud::commands_context::{CommandsContext, CommandsTargetKind};
use kuluu_render::hud::menu_navigation::*;
use kuluu_render::hud::world_commands::{
    chat_detail_tint, command_rows, pearl_colour, ChatDetailTint, ChatModeDetail, ChatModeDetails,
    CommandRow, DismountAnswer, WorldChatMode, WorldCommand, WorldCommandsPresentationAvailable,
    WorldCommandsRight, WorldCommandsSurface, ABILITY_CATEGORIES, CHAT_MODES, DISMOUNT_CONFIRM,
    MAGIC_ALL, MAGIC_CATEGORIES, MAGIC_TRUST,
};
use kuluu_render::input_mode::{
    ChatComposeChannel, CommandsChatReturn, DefaultChatMode, WorldCommandsCaller,
    WorldCommandsEntry,
};

mod call_for_help;
mod chat_details;
pub(crate) mod conflict_rows;
mod tell_row;
use chat_details::{chat_details, ChatDetailSources};
use tell_row::tell_recipient;

const OWNER: MenuProviderId = MenuProviderId("world-commands");

const ROOT: MenuKind = MenuKind::Provided {
    route: MenuRoute::WorldCommands,
    page: MenuPageId::ROOT,
};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorldCommandsSet {
    Effects,
}

#[derive(Resource, Default)]
struct State {
    /// The actor, zone and text generation the pages were published for.
    context: Option<(u32, u64, u64)>,
    /// What the open list was opened on. The rows are published for it.
    session: Option<CommandsContext>,
    chat_context: Option<((u32, u64, u64), u64)>,
    chat_available: Option<[bool; 3]>,
    /// How far Right has stepped the Tell row since the chat modes opened.
    tell_step: usize,
}

#[derive(SystemParam)]
struct RequiredCapabilities<'w> {
    chat: Option<Res<'w, DefaultChatMode>>,
    items: Option<Res<'w, kuluu_render::hud::item_screen::ItemScreenContainer>>,
    viewport: Option<Res<'w, kuluu_render::hud::item_screen::ItemListViewport>>,
    item_focus: Option<Res<'w, kuluu_render::hud::item_detail::ItemMenuFocus>>,
}
impl RequiredCapabilities<'_> {
    /// The Magic list hands a monipulator back to legacy routing, so its
    /// Commands list does not wait for a Magic owner.
    fn installed(&self, providers: &MenuProviders, monipulator: bool) -> bool {
        (monipulator || providers.owner(MenuRoute::Magic).is_some())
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
            .init_resource::<ChatModeDetails>()
            .add_message::<WorldCommandsRight>()
            .add_message::<ProviderMenuAction>()
            .configure_sets(
                Update,
                WorldCommandsSet::Effects
                    .in_set(provider_menu::NativeProviderMenuSet::Effects)
                    .after(super::engaged_action_menu::EngagedActionMenuSet::Finalize),
            )
            .add_systems(
                Update,
                publish
                    .in_set(MenuNavigationSet::Providers)
                    .run_if(in_state(crate::view_native::AppPhase::InGame)),
            )
            .add_systems(
                Update,
                // A new list retires its page, so the rows are published
                // again before the effects resolve against them.
                (session, publish, effects, session, publish)
                    .chain()
                    .in_set(WorldCommandsSet::Effects)
                    .run_if(in_state(crate::view_native::AppPhase::InGame)),
            )
            .add_systems(OnExit(crate::view_native::AppPhase::InGame), reset);
    }
}

fn has_parent(stack: &MenuStack) -> bool {
    stack.levels.iter().any(|level| level.kind == ROOT)
}
/// The Commands stack `mode` holds: the open menu, or the one a target pick or
/// a chat draft returns to.
fn owned_stack(mode: &InputMode) -> Option<&MenuStack> {
    match mode {
        InputMode::Menu(stack) => Some(stack).filter(|stack| has_parent(stack)),
        InputMode::SubTarget(state) => owned_stack(&state.return_to),
        InputMode::Chat(buffer) => buffer
            .commands_return
            .as_ref()
            .map(|checkpoint| &checkpoint.stack)
            .filter(|stack| has_parent(stack)),
        _ => None,
    }
}
fn owned_stack_mut(mode: &mut InputMode) -> Option<&mut MenuStack> {
    match mode {
        InputMode::Menu(stack) => Some(stack).filter(|stack| has_parent(stack)),
        InputMode::SubTarget(state) => owned_stack_mut(&mut state.return_to),
        InputMode::Chat(buffer) => buffer
            .commands_return
            .as_mut()
            .map(|checkpoint| &mut checkpoint.stack)
            .filter(|stack| has_parent(stack)),
        _ => None,
    }
}
fn revoke_owned(mode: &mut InputMode) {
    if let InputMode::Chat(buffer) = mode {
        buffer.commands_return = None;
    } else if owned_stack(mode).is_some() {
        *mode = InputMode::World;
    }
}
fn reset(
    mut state: ResMut<State>,
    mut providers: Option<ResMut<MenuProviders>>,
    mut mode: Option<ResMut<InputMode>>,
    details: Option<ResMut<ChatModeDetails>>,
) {
    if let Some(mut details) = details {
        details.0.clear();
    }
    if let Some(providers) = providers.as_deref_mut() {
        providers.clear_route(MenuRoute::WorldCommands);
    }
    if let Some(mode) = mode.as_deref_mut() {
        revoke_owned(mode);
    }
    *state = State::default();
}

/// Magic and Abilities follow the same published-ROOT rule as the main menu,
/// so the two menus cannot disagree. Other rows are unaffected.
fn catalogue_row_ready(providers: &MenuProviders, command: WorldCommand) -> bool {
    match command {
        WorldCommand::Magic => providers.root_ready(MenuRoute::Magic),
        WorldCommand::Abilities => providers.root_ready(MenuRoute::Abilities),
        _ => true,
    }
}

fn surface_of(surface: &WorldCommandsSurface) -> MenuPresentation {
    MenuPresentation {
        surface: if surface.ready() {
            MenuSurface::FeatureOwned
        } else {
            MenuSurface::Generic
        },
        ..default()
    }
}

fn publish(
    mut providers: Option<ResMut<MenuProviders>>,
    scene: Option<Res<SceneState>>,
    text: Option<Res<kuluu_render::catalogue_text::OriginalCatalogueText>>,
    presenter: Option<Res<WorldCommandsPresentationAvailable>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    surface: WorldCommandsSurface,
    availability: Option<Res<SelfChatAvailability>>,
    mut chat_text: ChatDetailSources,
    capabilities: RequiredCapabilities,
    mut state: ResMut<State>,
) {
    let Some(providers) = providers.as_deref_mut() else {
        return;
    };
    // With no list open the page holds the rows for no target.
    let context = state.session.or_else(|| {
        CommandsContext::observe(&scene.as_deref()?.snapshot, None, false, false).map(|context| {
            CommandsContext {
                mounted: false,
                chocobo: false,
                ..context
            }
        })
    });
    let Some(context) = context.filter(|context| {
        presenter.is_some()
            && input.is_some()
            && capabilities.installed(providers, context.monipulator)
    }) else {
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
    let (self_id, zone) = (context.entry.self_id, context.entry.zone_generation);
    let identity = (
        self_id,
        zone,
        text.as_ref().map_or(0, |text| text.generation()),
    );
    if state.context != Some(identity) {
        providers.clear_route(MenuRoute::WorldCommands);
        state.context = Some(identity);
    }
    // A missing or unqualified text resource leaves the help line empty; the
    // list itself does not depend on it.
    let help = |help| {
        text.as_deref()
            .and_then(|text| text.world_commands_help(help).ok())
            .unwrap_or_default()
            .to_owned()
    };
    let rows = command_rows(&context)
        .into_iter()
        .map(|row| MenuProviderRow {
            note: None,
            id: row.command.id(),
            label: row.command.label().into(),
            help: row.command.help(&context).map(help).unwrap_or_default(),
            // The reference lights Magic on the monipulator's list.
            enabled: row.enabled
                && (context.monipulator && row.command == WorldCommand::Magic
                    || catalogue_row_ready(providers, row.command)),
            action: MenuRowAction::Domain(MenuActionId(row.command.id().0)),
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
                presentation: surface_of(&surface),
            },
        )
        .expect("Commands has one owner and distinct rows");
    if context.mounted {
        // The panel draws the question beside the list and the help bar
        // stays empty, as in the reference. The generic menu has only its
        // title to ask with.
        let side_by_side = surface.ready();
        providers
            .publish_presented(
                MenuRoute::WorldCommands,
                OWNER,
                DISMOUNT_CONFIRM,
                MenuPageContent {
                    title: if side_by_side {
                        String::new()
                    } else {
                        DismountAnswer::QUESTION.into()
                    },
                    rows: DismountAnswer::ALL
                        .into_iter()
                        .map(|answer| MenuProviderRow {
                            note: None,
                            id: answer.id(),
                            label: answer.label().into(),
                            help: String::new(),
                            enabled: true,
                            action: MenuRowAction::Domain(MenuActionId(answer.id().0)),
                        })
                        .collect(),
                    vertical: if side_by_side {
                        MenuVerticalPolicy::SideBySide
                    } else {
                        MenuVerticalPolicy::Wrap
                    },
                    presentation: surface_of(&surface),
                },
            )
            .expect("the Dismount answers are distinct");
    } else {
        providers.clear_page(MenuRoute::WorldCommands, DISMOUNT_CONFIRM);
    }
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
        providers.clear_page(MenuRoute::WorldCommands, CHAT_MODES);
        state.chat_context = None;
        state.chat_available = None;
        chat_text.clear();
        return;
    };
    if state.chat_context != Some(chat_context) {
        providers.clear_page(MenuRoute::WorldCommands, CHAT_MODES);
        state.chat_context = Some(chat_context);
    }
    state.chat_available = Some(chat_available);
    // The feature panel draws each mode's detail in its own column; the
    // generic menu keeps the detail in the label.
    let detail_column = surface.ready();
    let snapshot = scene.as_deref().map(|scene| &scene.snapshot);
    chat_text.write(if detail_column {
        availability
            .as_deref()
            .map_or_else(Default::default, |source| {
                let tell = tell_recipient(
                    state.tell_step,
                    capabilities.chat.as_deref(),
                    chat_text.tells.as_deref(),
                    snapshot,
                    context.target,
                );
                chat_details(
                    source,
                    chat_available,
                    chat_text
                        .preference
                        .as_deref()
                        .and_then(|preference| preference.0),
                    chat_text.names.as_deref(),
                    snapshot,
                    tell,
                )
            })
    } else {
        ChatModeDetails::default()
    });
    let rows = WorldChatMode::ALL
        .into_iter()
        .map(|row| {
            let label = match row {
                _ if detail_column => row.label().into(),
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
                note: None,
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
            CHAT_MODES,
            MenuPageContent {
                title: "Chat".into(),
                rows,
                vertical: MenuVerticalPolicy::Wrap,
                presentation: surface_of(&surface),
            },
        )
        .expect("chat mode rows have unique semantic identities");
}

/// The cursor after the open list changes from `before` to `after` without a key press: on the
/// same command, so that Enter still does what the player chose. A command that is gone leaves
/// the cursor at its row. What the reference's cursor does here was not observed.
fn cursor_on_same_command(cursor: usize, before: &[CommandRow], after: &[CommandRow]) -> usize {
    before
        .get(cursor)
        .and_then(|on| after.iter().position(|row| row.command == on.command))
        .unwrap_or_else(|| cursor.min(after.len().saturating_sub(1)))
}

/// Whether the engaged-menu owner keeps this list on the enemy of the fight.
/// The selection and the enemy's presence then do not decide whether it is open.
fn follows_fight(context: &CommandsContext) -> bool {
    context.engaged && context.engaged_menu.is_some()
}

/// Keeps the open list's context in step with the world. Its rows follow the
/// mount. The list closes when its actor, zone, target or fight is gone, when
/// it has no rows, and when the route cannot serve it.
fn session(
    mut state: ResMut<State>,
    mut mode: ResMut<InputMode>,
    scene: Res<SceneState>,
    target: Res<Target>,
    mut providers: Option<ResMut<MenuProviders>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    presenter: Option<Res<WorldCommandsPresentationAvailable>>,
    capabilities: RequiredCapabilities,
    dig_spot: Option<Res<kuluu_render::fishing_spot::DigSpot>>,
    options: Option<Res<ClientOptions>>,
    conflict: Option<Res<conflict_rows::ConflictSelfRows>>,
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
                && capabilities.installed(p, scene.snapshot.is_monipulator())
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
    let mount = scene.snapshot.self_mount;
    let riding = (
        mount.is_some(),
        mount.is_some_and(|mount| mount.is_chocobo()),
    );
    let stale = owned_stack(&mode)
        .and_then(|stack| stack.commands)
        .is_some_and(|context| (context.mounted, context.chocobo) != riding);
    if let Some(stack) = owned_stack_mut(&mut mode).filter(|_| stale) {
        if let Some(context) = stack.commands.as_mut() {
            (context.mounted, context.chocobo) = riding;
            let last = command_rows(context).len().saturating_sub(1);
            // The question was about the mount state that changed.
            stack.levels.retain(|level| {
                level.kind
                    != MenuKind::Provided {
                        route: MenuRoute::WorldCommands,
                        page: DISMOUNT_CONFIRM,
                    }
            });
            if let Some(root) = stack.levels.iter_mut().find(|level| level.kind == ROOT) {
                root.cursor = root.cursor.min(last);
            }
        }
    }
    let dig_refused = crate::view_native::dig_gate::DigFacts::observe(
        &scene.snapshot,
        dig_spot.is_some_and(|spot| spot.refused),
    )
    .refused_here();
    let outdated = owned_stack(&mode)
        .and_then(|stack| stack.commands)
        .is_some_and(|context| context.dig_refused != dig_refused);
    if let Some(stack) = owned_stack_mut(&mut mode).filter(|_| outdated) {
        if let Some(context) = stack.commands.as_mut() {
            let before = command_rows(context);
            context.dig_refused = dig_refused;
            let rows = command_rows(context);
            if let Some(root) = stack.levels.iter_mut().find(|level| level.kind == ROOT) {
                root.cursor = cursor_on_same_command(root.cursor, &before, &rows);
            }
        }
    }
    call_for_help::reset_when_refused(&mut mode, options.as_deref());
    conflict_rows::refresh(
        &mut mode,
        conflict.and_then(|_| conflict_rows::pick(&scene.snapshot)),
    );
    let Some(stack) = owned_stack(&mode) else {
        state.session = None;
        return;
    };
    // A target pick moves the target on purpose; the list it returns to keeps
    // the one it opened on.
    let picking = matches!(*mode, InputMode::SubTarget(_));
    let fighting = scene.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK
        || matches!(
            scene.snapshot.current_goal,
            Some(kuluu_snapshot::ReactorGoal::Engaged { .. })
        );
    let keep = stack.commands.filter(|context| {
        valid(context.entry)
            && ready
            && (follows_fight(context)
                || (picking || target.id == context.target)
                    && context
                        .target
                        .is_none_or(|id| scene.snapshot.entities.iter().any(|e| e.id == id)))
            && (!context.engaged || fighting)
            && !command_rows(context).is_empty()
    });
    let Some(context) = keep else {
        revoke_owned(&mut mode);
        state.session = None;
        return;
    };
    if state.session.is_none() {
        // A new list retires the row events of the previous one.
        if let Some(providers) = providers.as_deref_mut() {
            providers.clear_route(MenuRoute::WorldCommands);
            providers.clear_route(MenuRoute::Magic);
            providers.clear_route(MenuRoute::Abilities);
        }
    }
    state.session = Some(context);
}

#[derive(SystemParam)]
struct CommandEffects<'w> {
    cmd_tx: Res<'w, CommandTx>,
    check_target: ResMut<'w, kuluu_render::hud::check_view::CheckTarget>,
    trade_requests: Option<ResMut<'w, Messages<kuluu_render::hud::trade::TradeRequest>>>,
    engaged_menu: Option<ResMut<'w, EngagedActionMenuOwner>>,
    dig_spot: Option<Res<'w, kuluu_render::fishing_spot::DigSpot>>,
    options: Option<Res<'w, ClientOptions>>,
    bag: Option<ResMut<'w, kuluu_render::hud::item_screen::ItemScreenContainer>>,
    default_chat: Option<ResMut<'w, DefaultChatMode>>,
    availability: Option<Res<'w, SelfChatAvailability>>,
    recent_tells: Option<ResMut<'w, RecentTells>>,
    key_handoff: Option<ResMut<'w, super::chat::ChatKeyHandoff>>,
    feedback: MessageWriter<'w, crate::view_native::command_feedback::CommandFeedbackEmitted>,
}

fn send(cmd_tx: &CommandTx, scene: &mut SceneState, label: &str, command: AgentCommand) -> bool {
    match cmd_tx.0.try_send(command) {
        Ok(()) => true,
        Err(err) => {
            push_system_chat_line(scene, format!("[menu] {label} dispatch dropped: {err}"));
            false
        }
    }
}

/// Mount actions act on the sender; the server ignores the target fields. The
/// Conflict rows target the player, as the reference sends them.
fn send_self_action(cmd_tx: &CommandTx, scene: &mut SceneState, label: &str, kind: ActionKind) {
    let self_id = scene.snapshot.self_char_id.unwrap_or(0);
    let self_index = scene
        .snapshot
        .entities
        .iter()
        .find(|e| e.id == self_id)
        .map_or(0, |e| e.act_index);
    send(
        cmd_tx,
        scene,
        label,
        AgentCommand::Action {
            target_id: self_id,
            target_index: self_index,
            kind,
        },
    );
}

/// Runs a row that acts on the list's target or on the player. `None` leaves
/// the list open.
fn run_context_command(
    command: WorldCommand,
    stack: &mut MenuStack,
    scene: &mut SceneState,
    writers: &mut CommandEffects,
) -> Option<InputMode> {
    let context = stack.commands?;
    let target = context
        .target
        .and_then(|id| scene.snapshot.entities.iter().find(|e| e.id == id))
        .cloned();
    match command {
        WorldCommand::Attack => {
            let target = target?;
            // The server refuses a claimed target too; the local line saves
            // the round trip. The list stays open, as it does in the reference.
            if crate::view_native::engage::claimed_by_other(
                &target,
                scene.snapshot.self_char_id,
                &scene.snapshot.party,
            ) {
                writers.feedback.write(
                    crate::view_native::command_feedback::CommandFeedbackEmitted(
                        crate::view_native::engage::claimed_feedback(),
                    ),
                );
                return None;
            }
            let sent = send(
                &writers.cmd_tx,
                scene,
                "Attack",
                AgentCommand::Engage {
                    target_id: target.id,
                },
            );
            let retained = sent
                && writers
                    .engaged_menu
                    .as_deref_mut()
                    .zip(stack.commands.as_mut())
                    .is_some_and(|(owner, context)| owner.retain_attack(context, scene, &target));
            (!retained).then_some(InputMode::World)
        }
        WorldCommand::SwitchTarget => {
            // Confirming the pick asks the server to move the battle target.
            let return_to = InputMode::Menu(stack.clone());
            open_sub_target(
                kuluu_render::input_mode::SubTargetAction::PickSub,
                context.target,
                scene,
                return_to,
            )
        }
        WorldCommand::Disengage => {
            send(&writers.cmd_tx, scene, "Disengage", AgentCommand::Cancel);
            // The engaged list closes when the server ends the fight.
            (!follows_fight(&context)).then_some(InputMode::World)
        }
        WorldCommand::CallForHelp => {
            // The request `/help` sends. The list stays open, also when the server refuses.
            send_self_action(&writers.cmd_tx, scene, "Call for Help", ActionKind::Help);
            None
        }
        // In a fight the reference asks for the enemy first and keeps the list
        // (docs/engaged-list-stays-paired-survey-b64a-w151-20261228.json).
        WorldCommand::Check
            if scene.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK =>
        {
            let return_to = InputMode::Menu(stack.clone());
            open_sub_target(
                kuluu_render::input_mode::SubTargetAction::Check,
                context.target,
                scene,
                return_to,
            )
        }
        WorldCommand::Check => {
            let target = target?;
            send(
                &writers.cmd_tx,
                scene,
                "Check",
                AgentCommand::CheckTarget {
                    target_id: target.id,
                    target_index: target.act_index,
                    kind: CheckKind::Check,
                },
            );
            if matches!(
                context.target_kind,
                CommandsTargetKind::Pc | CommandsTargetKind::SelfPc
            ) {
                writers.check_target.open_from_commands(
                    target.id,
                    kuluu_render::hud::check_view::wares_focusable(&scene.snapshot, target.id),
                    stack,
                );
                Some(InputMode::Check)
            } else {
                (!follows_fight(&context)).then_some(InputMode::World)
            }
        }
        WorldCommand::Trade => {
            let target = target?;
            match writers.trade_requests.as_deref_mut() {
                // TradeUiPlugin answers the request and takes the mode.
                Some(requests) => {
                    requests.write(kuluu_render::hud::trade::TradeRequest::Commands {
                        target_id: target.id,
                    });
                    None
                }
                None => {
                    kuluu_session::unimplemented::note("Trade");
                    Some(InputMode::World)
                }
            }
        }
        WorldCommand::Open => {
            let target = target?;
            // A door is an NPC to the server; its own script asks to confirm.
            send(
                &writers.cmd_tx,
                scene,
                "Open",
                AgentCommand::Action {
                    target_id: target.id,
                    target_index: target.act_index,
                    kind: ActionKind::Talk,
                },
            );
            Some(InputMode::World)
        }
        WorldCommand::Fish => {
            send(&writers.cmd_tx, scene, "Fish", AgentCommand::Fish);
            Some(InputMode::World)
        }
        WorldCommand::Dig => {
            // The row stays listed where the gate is silent, as in a Conflict
            // match; choosing it then sends nothing.
            let facts = crate::view_native::dig_gate::DigFacts::observe(
                &scene.snapshot,
                writers.dig_spot.as_ref().is_some_and(|spot| spot.refused),
            );
            if crate::view_native::dig_gate::dig_gate(scene.snapshot.self_in_mog_house(), facts)
                == crate::view_native::dig_gate::DigGate::Send
            {
                send_self_action(&writers.cmd_tx, scene, "Dig", ActionKind::ChocoboDig);
            }
            None
        }
        WorldCommand::Dismount => {
            stack.world_commands_caller = None;
            stack.push(MenuKind::Provided {
                route: MenuRoute::WorldCommands,
                page: DISMOUNT_CONFIRM,
            });
            // The confirmation opens on No.
            stack.current_mut()?.cursor = DismountAnswer::No as usize;
            None
        }
        WorldCommand::Quarry => {
            send_self_action(&writers.cmd_tx, scene, "Quarry", ActionKind::Quarry);
            Some(InputMode::World)
        }
        WorldCommand::Scout => {
            send_self_action(&writers.cmd_tx, scene, "Scout", ActionKind::Scout);
            Some(InputMode::World)
        }
        WorldCommand::Sprint => {
            send_self_action(&writers.cmd_tx, scene, "Sprint", ActionKind::Sprint);
            Some(InputMode::World)
        }
        WorldCommand::Chat
        | WorldCommand::Magic
        | WorldCommand::Abilities
        | WorldCommand::Trust
        | WorldCommand::Items
        | WorldCommand::Treasure => None,
    }
}

fn effects(
    mut actions: MessageReader<ProviderMenuAction>,
    mut right: MessageReader<WorldCommandsRight>,
    providers: Option<Res<MenuProviders>>,
    mut mode: ResMut<InputMode>,
    mut state: ResMut<State>,
    mut scene: ResMut<SceneState>,
    target: Res<Target>,
    mut writers: CommandEffects,
) {
    let Some(providers) = providers.as_deref() else {
        return;
    };
    let Some(session) = state.session else {
        return;
    };
    if scene.snapshot.self_char_id != Some(session.entry.self_id)
        || scene.snapshot.zone_generation != session.entry.zone_generation
        || scene.snapshot.stage != kuluu_snapshot::Stage::InZone
        || (target.id != session.target && !follows_fight(&session))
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
        if selection.projection.page == DISMOUNT_CONFIRM {
            match DismountAnswer::from_id(row.id) {
                Some(DismountAnswer::Yes) => {
                    send_self_action(
                        &writers.cmd_tx,
                        &mut scene,
                        "Dismount",
                        ActionKind::Dismount,
                    );
                    // The list stays; its rows change when the mount ends.
                    stack.pop();
                }
                Some(DismountAnswer::No) => {
                    stack.pop();
                }
                None => {}
            }
            continue;
        }
        if selection.projection.page == CHAT_MODES {
            let Some(default_chat) = writers.default_chat.as_deref_mut() else {
                continue;
            };
            let Some(chat_mode) = WorldChatMode::from_id(row.id) else {
                continue;
            };
            if sideways {
                if chat_mode == WorldChatMode::Tell {
                    state.tell_step = state.tell_step.wrapping_add(1);
                }
                continue;
            }
            let next = match chat_mode {
                WorldChatMode::Say => Some(ChatComposeChannel::Say),
                WorldChatMode::Party => Some(ChatComposeChannel::Party),
                WorldChatMode::Shout => Some(ChatComposeChannel::Shout),
                // With no name to show, confirm leaves the mode alone.
                WorldChatMode::Tell => {
                    let shown = tell_recipient(
                        state.tell_step,
                        Some(&*default_chat),
                        writers.recent_tells.as_deref(),
                        Some(&scene.snapshot),
                        session.target,
                    );
                    shown
                        .zip(writers.recent_tells.as_deref_mut())
                        .map(|((name, _), tells)| {
                            tells.set_mode_name(name);
                            ChatComposeChannel::Tell
                        })
                }
                WorldChatMode::Linkshell1
                    if writers
                        .availability
                        .as_deref()
                        .and_then(|source| source.linkshell(0))
                        == Some(true) =>
                {
                    Some(ChatComposeChannel::Linkshell1)
                }
                WorldChatMode::Linkshell2
                    if writers
                        .availability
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
            if let Some(handoff) = writers.key_handoff.as_deref_mut() {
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
        if sideways && matches!(command, WorldCommand::Disengage | WorldCommand::CallForHelp) {
            call_for_help::swap(stack, writers.options.as_deref());
            continue;
        }
        if sideways && !command.opens_sideways() {
            continue;
        }
        match command {
            WorldCommand::Chat if !sideways => {
                let Some(default_chat) = writers.default_chat.as_deref() else {
                    continue;
                };
                // With a player selected the row reads tell mode in the
                // reference; the draft starts as a tell to that player.
                let told = matches!(
                    session.target_kind,
                    CommandsTargetKind::Pc | CommandsTargetKind::SelfPc
                )
                .then(|| {
                    let id = session.target?;
                    let entity = scene.snapshot.entities.iter().find(|e| e.id == id)?;
                    entity.name.clone()
                })
                .flatten();
                let mut buffer = match told {
                    Some(name) => ChatBuffer::with_prefix(&format!("/tell {name} ")),
                    None => {
                        let mut buffer = ChatBuffer::empty();
                        buffer.channel = Some(default_chat.0);
                        buffer
                    }
                };
                if let Some(handoff) = writers.key_handoff.as_deref_mut() {
                    handoff.commit(selection, session.entry, &mut buffer);
                }
                *mode = InputMode::Chat(buffer);
            }
            WorldCommand::Chat => {
                if providers
                    .projection(MenuRoute::WorldCommands, CHAT_MODES)
                    .is_some()
                {
                    stack.world_commands_caller = Some(WorldCommandsCaller::ChatModes);
                    state.tell_step = 0;
                    stack.push_side(MenuKind::Provided {
                        route: MenuRoute::WorldCommands,
                        page: CHAT_MODES,
                    });
                    stack.current_mut().unwrap().cursor = writers
                        .default_chat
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
                    stack.push_side(MenuKind::Provided {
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
                if let Some(bag) = writers.bag.as_deref_mut() {
                    bag.0 = ffxi_proto::map::container::LOC_INVENTORY;
                    stack.world_commands_caller = Some(WorldCommandsCaller::Items);
                    stack.push(MenuKind::UsableItems);
                }
            }
            WorldCommand::Treasure => stack.push(MenuKind::TreasurePool),
            _ => {
                if let Some(next) = run_context_command(command, stack, &mut scene, &mut writers) {
                    *mode = next;
                }
            }
        }
    }
}

/// A Commands app without game data: the real key, menu and effect systems,
/// with fixture owners for the Magic and Abilities routes.
#[cfg(test)]
pub(in crate::view_native) mod fixture {
    use super::*;
    use tokio::sync::mpsc::Receiver;

    pub const SELF: u32 = 3;
    pub const PLAYER: u32 = 4;
    pub const MOB: u32 = 7;
    pub const FAR_MOB: u32 = 8;
    pub const DOOR: u32 = 9;
    pub const ZONE_GENERATION: u64 = 7;

    pub fn chat_sources() -> kuluu_snapshot::SelfChatSources {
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
            unity_chat_preference: ChatSourceValue::initialized(0),
        }
    }

    /// The engaged Commands list as the owner keeps it, for a test without the owner.
    pub fn engaged_list() -> InputMode {
        let snapshot = kuluu_snapshot::SceneSnapshot {
            stage: kuluu_snapshot::Stage::InZone,
            self_char_id: Some(SELF),
            ..default()
        };
        let mut context =
            CommandsContext::observe(&snapshot, None, true, false).expect("a character in a zone");
        context.target_kind = CommandsTargetKind::Mob;
        context.engaged_menu = Some(kuluu_render::input_mode::EngagedActionMenuToken(1));
        InputMode::Menu(MenuStack::commands(context))
    }

    pub fn commands_app() -> (App, Receiver<AgentCommand>) {
        commands_app_with(true)
    }

    /// `engaged_owner` adds the plugin that keeps the list open through a fight.
    pub fn commands_app_with(engaged_owner: bool) -> (App, Receiver<AgentCommand>) {
        use kuluu_snapshot::EntityKind;
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let mut app = super::super::cs_input_lock_tests::gate_app(tx);
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<crate::view_native::AppPhase>()
            .init_resource::<Assets<Image>>()
            .init_resource::<crate::view_native::input::SubmittedSwitch>()
            .add_plugins((
                kuluu_render::hud::menu_navigation::MenuNavigationPlugin,
                super::super::provider_menu::NativeProviderMenuInputPlugin,
                super::super::chat_availability::ChatAvailabilityPlugin,
                kuluu_render::hud::world_commands::WorldCommandsPresentationPlugin,
                WorldCommandsPlugin,
                super::super::chat::ChatInputPlugin,
            ))
            .add_message::<kuluu_render::hud::item_detail::InventorySortRequested>()
            .add_message::<kuluu_render::hud::trade::TradeRequest>()
            .add_systems(
                Update,
                super::super::mouse_nav_dispatch_system
                    .after(super::super::text_input_system)
                    .in_set(super::super::provider_menu::NativeProviderMenuSet::Dispatch),
            );
        if engaged_owner {
            app.add_plugins(super::super::engaged_action_menu::EngagedActionMenuPlugin);
        }
        {
            let mut providers = app.world_mut().resource_mut::<MenuProviders>();
            providers
                .register(MenuRoute::Magic, MenuProviderId("fixture-magic"))
                .unwrap();
            providers
                .register(MenuRoute::Abilities, MenuProviderId("fixture-abilities"))
                .unwrap();
        }
        {
            let ent = super::super::sub_target_pick_tests::ent;
            let mut door = ent(DOOR, EntityKind::Npc, 2.0);
            door.look = Some(kuluu_snapshot::EntityLook::Door {
                size: 0,
                door_id: None,
            });
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
            scene.snapshot.self_char_id = Some(SELF);
            scene.snapshot.zone_generation = ZONE_GENERATION;
            scene.snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Idle);
            scene.snapshot.entities = vec![
                ent(SELF, EntityKind::Pc, 0.0),
                ent(PLAYER, EntityKind::Pc, 2.0),
                ent(MOB, EntityKind::Mob, 2.0),
                ent(FAR_MOB, EntityKind::Mob, 40.0),
                door,
            ];
        }
        app.insert_resource(InputMode::World);
        app.world_mut()
            .resource_mut::<NextState<crate::view_native::AppPhase>>()
            .set(crate::view_native::AppPhase::InGame);
        app.update();
        app.update();
        (app, rx)
    }

    pub fn key(app: &mut App, logical_key: Key) {
        write_key(app, logical_key);
        app.update();
    }

    pub fn write_key(app: &mut App, logical_key: Key) {
        let key_code = match &logical_key {
            Key::Space => KeyCode::Space,
            Key::Escape => KeyCode::Escape,
            Key::ArrowDown => KeyCode::ArrowDown,
            Key::ArrowUp => KeyCode::ArrowUp,
            Key::Character(text) if text == "/" => KeyCode::Slash,
            Key::Character(text) if text == "x" => KeyCode::KeyX,
            Key::Character(text) if text == "-" => KeyCode::Minus,
            Key::Character(text) if text == "f" => KeyCode::KeyF,
            _ => KeyCode::Enter,
        };
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code,
                logical_key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
    }

    /// Selects `target`, then opens the list with the confirm key. In a fight
    /// the engaged list is up already.
    pub fn open_on(app: &mut App, target: Option<u32>) {
        app.insert_resource(InputMode::World);
        app.world_mut().resource_mut::<Target>().id = target;
        app.update();
        if matches!(app.world().resource::<InputMode>(), InputMode::World) {
            key(app, Key::Enter);
        }
    }

    /// Opens the list on `target` as a click on it in the world does.
    pub fn open_clicked(app: &mut App, target: u32) {
        app.world_mut().resource_mut::<Target>().id = Some(target);
        let context = CommandsContext::observe(
            &app.world().resource::<SceneState>().snapshot,
            Some(target),
            false,
            false,
        )
        .expect("the player is in a zone");
        app.insert_resource(InputMode::Menu(MenuStack::commands(context)));
        app.update();
    }

    pub fn stack(app: &App) -> Option<&MenuStack> {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => Some(stack),
            _ => None,
        }
    }

    /// The published Commands rows while the list is open.
    pub fn listed(app: &App) -> Vec<WorldCommand> {
        if stack(app).is_none_or(|stack| stack.commands.is_none()) {
            return Vec::new();
        }
        app.world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::WorldCommands, MenuPageId::ROOT)
            .map(|page| {
                page.rows
                    .iter()
                    .filter_map(|row| WorldCommand::from_id(row.id))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Moves the cursor to `command` and confirms it.
    pub fn choose(app: &mut App, command: WorldCommand) {
        let at = listed(app)
            .iter()
            .position(|row| *row == command)
            .expect("the list has the row");
        let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
            panic!("the list is open");
        };
        stack.current_mut().unwrap().cursor = at;
        key(app, Key::Enter);
    }

    pub fn engage(app: &mut App, target_id: u32) {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_server_status = ffxi_proto::decode::animation::ATTACK;
        scene.snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id,
            attack_issued: true,
        });
    }

    pub fn disengage(app: &mut App) {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_server_status = 0;
        scene.snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Idle);
    }
}

#[cfg(test)]
mod tests;
