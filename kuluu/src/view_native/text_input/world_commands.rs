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
mod tests {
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
}
