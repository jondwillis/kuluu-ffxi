//! Trade (17f): the pane's keys, the root and Commands requests, the
//! target pick, NPC submission, and player trade (kuluu-next-zdd.21).
//! kuluu-render's `TradePanelPlugin` draws the pane and closes it on zone
//! change, target loss, or range loss.

use super::window_cues::{trade_cues, WindowCues};
use super::*;

use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{
    error_message, CommandFeedback, MessageResource, ERROR_MESSAGE_CHAT_MODE,
};
use bevy::ecs::system::SystemParam;
use bevy::picking::{
    events::{PointerPress, PointerRelease},
    hover::Hovered,
    pointer::PointerButton,
};
use kuluu_render::hud::list_hover::ListHover;
use kuluu_render::hud::trade::{
    PlayerTradeOrigin, TradeCell, TradeFocus, TradePanelPlugin, TradeRequest, TradeState,
    TRADE_OUT_OF_RANGE,
};

/// Squared yalms of self movement in one frame that mark the player as the mover of a range
/// cancel. Kuluu's choice: no observation records the reference's threshold.
const SELF_MOVED_DIST_SQ: f32 = 0.01;

/// The Trade owner. Without it the root Trade row keeps its menu stub and the
/// Commands list's Trade row reports that Trade is not available.
pub struct TradeUiPlugin;

impl Plugin for TradeUiPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.add_plugins(TradePanelPlugin {
            spawn_schedule: OnEnter(AppPhase::InGame),
        })
        .add_message::<TradeRequest>()
        .init_resource::<PlayerTradeFlow>()
        .add_message::<PointerPress>()
        .add_message::<PointerRelease>()
        .add_systems(
            Update,
            // After the shared dispatcher, which skips the open pane and the
            // target pick. Keys go first, so the key that opens Trade does not
            // also act in the pane.
            (
                cancel_trade_on_ko_system,
                trade_key_system,
                trade_pointer_system,
                trade_request_system,
                player_trade_sync_system,
            )
                .chain()
                .after(super::text_input_system)
                .before(kuluu_render::target_request::TargetAssignSet)
                .before(super::mouse_nav_dispatch_system)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), release_trade);
    }
}

/// A KO ends the trade from this side. The server keeps a player trade open
/// for a KO'd player, while the reference client cancels it at once and prints
/// the refusal line itself: the server answers the partner only. An NPC trade
/// just closes.
fn cancel_trade_on_ko_system(
    cmd_tx: Res<CommandTx>,
    mut scene_state: ResMut<SceneState>,
    mut trade: ResMut<TradeState>,
    flow: Res<PlayerTradeFlow>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    if !trade.open || !kuluu_render::hud::death_prompt::is_dead(&scene_state) {
        return;
    }
    if trade.player {
        let cancel = AgentCommand::TradeRespond {
            response: kuluu_session::state::TradeResponse::Cancel,
        };
        if let Err(err) = cmd_tx.0.try_send(cancel) {
            tracing::warn!(error = %err, "player trade cancel not queued");
            push_debug_chat_line(&mut scene_state, TRADE_SUBMIT_NOT_QUEUED.into());
        }
        feedback.write(CommandFeedbackEmitted(CommandFeedback::ModeLine {
            log_mode: ERROR_MESSAGE_CHAT_MODE,
            text: trade_refused_line(&flow.partner_name),
        }));
    }
    trade.reset();
}

/// Player trade bookkeeping between the session snapshot and the pane.
#[derive(Resource, Debug, Clone, Default)]
pub struct PlayerTradeFlow {
    /// Where the pane returns when it closes: the route of the request that
    /// opened the trade.
    pub origin: Option<PlayerTradeOrigin>,
    /// The partner whose pane is open, with the close count it opened at.
    pub opened: Option<(u32, u32)>,
    /// The partner's name, kept for close lines after they leave view.
    pub partner_name: String,
    /// The player moved since the pane opened, so a range cancel returns to
    /// the origin menu instead of closing the stayer's pane to the world.
    pub moved_since_open: bool,
    pub slot_seq: u32,
    pub close_seq: u32,
}

pub(super) const TRADE_COMPLETE: &str = "Trade complete.";

pub(super) fn trade_offer_line(name: &str) -> String {
    format!("You offer to trade with {name}.")
}

pub(super) fn trade_wish_line(name: &str) -> String {
    format!("{name} wishes to trade with you.")
}

pub(super) fn trade_refused_line(name: &str) -> String {
    format!("You cannot trade with {name} at this time.")
}

fn entity_name(entities: &[kuluu_snapshot::Entity], id: u32) -> Option<String> {
    entities
        .iter()
        .find(|e| e.id == id)
        .and_then(|e| e.name.clone())
}

/// Another player entity by id; the player's own character does nothing.
fn player_target(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    target_id: u32,
) -> Option<kuluu_snapshot::Entity> {
    snapshot
        .entities
        .iter()
        .find(|e| {
            e.id == target_id
                && e.kind == kuluu_snapshot::EntityKind::Pc
                && Some(e.id) != snapshot.self_char_id
        })
        .cloned()
}

/// The pending requester while its entity is still in view. The session
/// clears an offer whose requester leaves view.
fn pending_requester(
    snapshot: &kuluu_snapshot::SceneSnapshot,
) -> Option<kuluu_snapshot::TradeParty> {
    let party = snapshot.player_trade.request_from?;
    snapshot
        .entities
        .iter()
        .any(|e| e.id == party.id)
        .then_some(party)
}

/// Accepts the pending offer with c2s 0x033 kind 0. The server's trade start
/// alone opens the pane, so this posts no line.
fn accept_pending_trade(
    party: kuluu_snapshot::TradeParty,
    origin: PlayerTradeOrigin,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    flow: &mut PlayerTradeFlow,
) {
    use kuluu_session::state::TradeResponse;
    let command = AgentCommand::TradeRespond {
        response: TradeResponse::Start,
    };
    if let Err(err) = cmd_tx.try_send(command) {
        tracing::warn!(error = %err, "player trade command not queued");
        push_debug_chat_line(scene_state, TRADE_SUBMIT_NOT_QUEUED.into());
        return;
    }
    flow.origin = Some(origin);
    flow.partner_name = entity_name(&scene_state.snapshot.entities, party.id).unwrap_or_default();
}

/// Trade on a player: accept any live pending offer with c2s 0x033 kind 0,
/// whatever the target, or send a request and post the offer line.
fn request_player_trade(
    target: &kuluu_snapshot::Entity,
    origin: PlayerTradeOrigin,
    scene_state: &mut SceneState,
    trade_state: &TradeState,
    cmd_tx: &Sender<AgentCommand>,
    flow: &mut PlayerTradeFlow,
) {
    if !trade_state.open {
        if let Some(party) = pending_requester(&scene_state.snapshot) {
            accept_pending_trade(party, origin, scene_state, cmd_tx, flow);
            return;
        }
    }
    let command = AgentCommand::TradeRequest {
        target_id: target.id,
        target_index: target.act_index,
    };
    if let Err(err) = cmd_tx.try_send(command) {
        tracing::warn!(error = %err, "player trade command not queued");
        push_debug_chat_line(scene_state, TRADE_SUBMIT_NOT_QUEUED.into());
        return;
    }
    flow.origin = Some(origin);
    flow.partner_name = target.name.clone().unwrap_or_default();
    push_system_chat_line(scene_state, trade_offer_line(&flow.partner_name));
}

/// A player is in view but farther than the trade range.
fn partner_out_of_range(snapshot: &kuluu_snapshot::SceneSnapshot, id: u32) -> bool {
    snapshot
        .entities
        .iter()
        .find(|e| e.id == id)
        .is_some_and(|e| {
            !kuluu_render::hud::trade::within_trade_range(snapshot.self_pos.pos, e.pos)
        })
}

/// The row the request opened from, kept for the untargeted Commands list.
fn origin_commands_row(origin: Option<PlayerTradeOrigin>) -> usize {
    use kuluu_render::hud::world_commands::{command_rows, WorldCommand};
    match origin {
        Some(PlayerTradeOrigin::Root { cursor }) => cursor,
        Some(PlayerTradeOrigin::Commands(context)) => command_rows(&context)
            .iter()
            .position(|row| row.command == WorldCommand::Trade)
            .unwrap_or(0),
        _ => 0,
    }
}

/// The quick Commands list with no target, for a close after the partner left.
/// The cursor keeps the origin row, clamped to the shorter list.
fn untargeted_commands_mode(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    origin_row: usize,
) -> InputMode {
    use kuluu_render::hud::world_commands::command_rows;
    match kuluu_render::commands_context::CommandsContext::observe(snapshot, None, false, false) {
        Some(context) => {
            let last = command_rows(&context).len().saturating_sub(1);
            let mut stack = MenuStack::commands(context);
            if let Some(level) = stack.current_mut() {
                level.cursor = origin_row.min(last);
            }
            InputMode::Menu(stack)
        }
        None => InputMode::World,
    }
}

/// The root row of Trade, for requests made from the target command list.
fn root_trade_row(dynamic: Option<&kuluu_render::hud::menu::DynamicMenu>) -> usize {
    let default = kuluu_render::hud::menu::DynamicMenu::default();
    let dynamic = dynamic.unwrap_or(&default);
    (0..kuluu_render::hud::menu::entry_count(MenuKind::Root, dynamic, false))
        .find(|&i| kuluu_render::hud::menu::entry_label(MenuKind::Root, i, dynamic) == "Trade")
        .unwrap_or(0)
}

/// Follows the session's player trade: request lines, the pane opening on the
/// server's start, own and partner slot updates, and closes with their lines.
#[allow(clippy::too_many_arguments)]
pub(super) fn player_trade_sync_system(
    mut scene_state: ResMut<SceneState>,
    mut trade: ResMut<TradeState>,
    mut mode: ResMut<InputMode>,
    mut target: ResMut<Target>,
    mut flow: ResMut<PlayerTradeFlow>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut last_request: Local<Option<u32>>,
    mut last_generation: Local<Option<u64>>,
    mut prev_self_pos: Local<Option<kuluu_snapshot::Vec3>>,
    dynamic: Option<Res<kuluu_render::hud::menu::DynamicMenu>>,
    mut assigner: kuluu_render::target_request::TargetAssigner,
) {
    let player_trade = scene_state.snapshot.player_trade.clone();
    let request = player_trade.request_from.map(|p| p.id);
    if *last_request != request {
        *last_request = request;
        if let Some(id) = request {
            let name = entity_name(&scene_state.snapshot.entities, id).unwrap_or_default();
            push_system_chat_line(&mut scene_state, trade_wish_line(&name));
        }
    }

    let self_pos = scene_state.snapshot.self_pos.pos;
    let moved = prev_self_pos.replace(self_pos).is_some_and(|p| {
        let (dx, dy, dz) = (self_pos.x - p.x, self_pos.y - p.y, self_pos.z - p.z);
        dx * dx + dy * dy + dz * dz > SELF_MOVED_DIST_SQ
    });
    if moved && trade.open && trade.player {
        flow.moved_since_open = true;
    }
    let generation = scene_state.snapshot.zone_generation;
    let zoned = last_generation
        .replace(generation)
        .is_some_and(|g| g != generation);
    if zoned && trade.open && trade.player {
        let name = flow.partner_name.clone();
        feedback.write(CommandFeedbackEmitted(CommandFeedback::ModeLine {
            log_mode: ERROR_MESSAGE_CHAT_MODE,
            text: trade_refused_line(&name),
        }));
        trade.reset();
        flow.opened = None;
        flow.moved_since_open = false;
        target.id = None;
        assigner.commit(&target, &Target::default());
        *mode = untargeted_commands_mode(&scene_state.snapshot, origin_commands_row(flow.origin));
    }

    if player_trade.close_seq != flow.close_seq {
        flow.close_seq = player_trade.close_seq;
        let pane_open = trade.open && trade.player;
        let close_party = player_trade.last_close.map(|(party, _)| party);
        let out_of_range =
            close_party.is_some_and(|party| partner_out_of_range(&scene_state.snapshot, party.id));
        let present = close_party.is_some_and(|party| {
            scene_state
                .snapshot
                .entities
                .iter()
                .any(|e| e.id == party.id)
        });
        match player_trade.last_close {
            // The session's own cancel has no close; the canceller gets no line.
            None => {}
            Some((_, kuluu_snapshot::TradeClose::Silent)) => {}
            Some((_, kuluu_snapshot::TradeClose::Completed)) => {
                push_system_chat_line(&mut scene_state, TRADE_COMPLETE.into());
            }
            Some((
                party,
                kuluu_snapshot::TradeClose::Cancelled | kuluu_snapshot::TradeClose::Refused,
            )) => {
                // The partner's cancel, their KO and a server refusal read the
                // same, whichever side offered (kuluu-next-f6s0.72.7.2).
                let text = if pane_open && out_of_range {
                    TRADE_OUT_OF_RANGE.to_string()
                } else {
                    let name = entity_name(&scene_state.snapshot.entities, party.id)
                        .unwrap_or_else(|| flow.partner_name.clone());
                    trade_refused_line(&name)
                };
                feedback.write(CommandFeedbackEmitted(CommandFeedback::ModeLine {
                    log_mode: ERROR_MESSAGE_CHAT_MODE,
                    text,
                }));
            }
        }
        if pane_open {
            if out_of_range && !flow.moved_since_open {
                // The stayer's pane closes to the world; the mover returns to
                // the menu it offered from.
                trade.reset();
                *mode = InputMode::World;
            } else if !present {
                // The partner zoned or left view: reopen the untargeted
                // Commands list on the origin row, as the reference does
                // (20261128 trade_cancel zone case).
                let origin_row = origin_commands_row(flow.origin);
                target.id = None;
                assigner.commit(&target, &Target::default());
                trade.reset();
                *mode = untargeted_commands_mode(&scene_state.snapshot, origin_row);
            } else {
                *mode = kuluu_render::hud::trade::close_to_return_mode(&mut trade);
            }
        }
        flow.opened = None;
        flow.moved_since_open = false;
    }

    if let Some(partner) = player_trade.partner {
        let key = (partner.id, player_trade.close_seq);
        if flow.opened != Some(key) {
            flow.opened = Some(key);
            if let Some(name) = entity_name(&scene_state.snapshot.entities, partner.id) {
                flow.partner_name = name;
            }
            let origin = flow.origin.unwrap_or_else(|| PlayerTradeOrigin::Root {
                cursor: root_trade_row(dynamic.as_deref()),
            });
            *trade = TradeState::open_player(partner.id, origin);
            *mode = InputMode::Trade;
            flow.moved_since_open = false;
            flow.slot_seq = player_trade.slot_seq.wrapping_sub(1);
        }
    }

    if player_trade.slot_seq != flow.slot_seq {
        flow.slot_seq = player_trade.slot_seq;
        if trade.open && trade.player {
            apply_own_slots(&mut trade, &player_trade.mine);
        }
    }
}

/// The server's own-side slots replace the pane's (s2c 0x025); any slot
/// update clears this player's OK lock.
fn apply_own_slots(
    trade: &mut TradeState,
    mine: &[kuluu_snapshot::PlayerTradeSlot; kuluu_snapshot::PLAYER_TRADE_SLOTS],
) {
    use kuluu_render::hud::trade::TradeSlotItem;
    trade.gil = mine[0].count;
    for (slot, server) in trade.slots.iter_mut().zip(&mine[1..]) {
        *slot = (server.count > 0).then(|| TradeSlotItem {
            item_no: server.item_no,
            count: u16::try_from(server.count).unwrap_or(u16::MAX),
            inv_slot: server.inv_index,
        });
    }
    trade.self_locked = false;
}

#[allow(clippy::too_many_arguments)]
pub(super) fn trade_key_system(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    cmd_tx: Res<CommandTx>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
    mut mode: ResMut<InputMode>,
    target: Res<Target>,
    mut assigner: kuluu_render::target_request::TargetAssigner,
    mut scene_state: ResMut<SceneState>,
    mut trade: ResMut<TradeState>,
    mut flow: ResMut<PlayerTradeFlow>,
    mut cues: WindowCues,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    for ev in events.keyboard.read().chain(pad_synth.iter()) {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        // The cutscene lock gives every key to DialogUiPlugin.
        if dialog::cutscene_input_locked(&cutscene_mode, &scene_state) {
            continue;
        }
        let entities = scene_state.snapshot.entities.clone();
        let self_pos = scene_state.snapshot.self_pos.pos;
        let mut picked = assigner.draft(&target);
        let next = match &mut *mode {
            InputMode::Trade if trade.open => {
                let before = trade.clone();
                let next = handle_trade_key(
                    &ev.logical_key,
                    &bindings,
                    &mut trade,
                    &mut scene_state,
                    &entities,
                    &cmd_tx.0,
                );
                let rows = kuluu_render::hud::trade::trade_item_rows(&scene_state.snapshot);
                cues.report(trade_cues(
                    &ev.logical_key,
                    &bindings,
                    &before,
                    &trade,
                    &rows,
                ));
                next
            }
            InputMode::SubTarget(state)
                if matches!(
                    state.action,
                    kuluu_render::input_mode::SubTargetAction::Trade { .. }
                ) =>
            {
                handle_trade_pick_key(
                    &ev.logical_key,
                    &bindings,
                    state,
                    &mut scene_state,
                    &entities,
                    self_pos,
                    &mut picked,
                    &mut trade,
                    &cmd_tx.0,
                    &mut flow,
                )
            }
            _ => continue,
        };
        assigner.commit(&target, &picked);
        if let Some(next) = next {
            *mode = next;
        }
    }
}

/// The trade owner's state that answers a request.
#[derive(SystemParam)]
pub(super) struct TradeRequestParams<'w> {
    scene_state: ResMut<'w, SceneState>,
    trade: ResMut<'w, TradeState>,
    cmd_tx: Res<'w, CommandTx>,
    flow: ResMut<'w, PlayerTradeFlow>,
    feedback: MessageWriter<'w, CommandFeedbackEmitted>,
}

pub(super) fn trade_request_system(
    mut requests: MessageReader<TradeRequest>,
    mut mode: ResMut<InputMode>,
    target: Res<Target>,
    params: TradeRequestParams,
) {
    let TradeRequestParams {
        mut scene_state,
        mut trade,
        cmd_tx,
        mut flow,
        mut feedback,
    } = params;
    for request in requests.read() {
        match *request {
            TradeRequest::Root { return_root_cursor } => {
                let InputMode::Menu(stack) = &*mode else {
                    continue;
                };
                if target.id.is_none() && nobody_to_trade_with(&scene_state) {
                    feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
                        MessageResource::Errors,
                        error_message::NO_TRADE_TARGETS,
                    )));
                    continue;
                }
                let stack = stack.clone();
                let entities = scene_state.snapshot.entities.clone();
                let self_pos = scene_state.snapshot.self_pos.pos;
                if let Some(next) = answer_root_trade(
                    &stack,
                    return_root_cursor,
                    target.id,
                    &entities,
                    self_pos,
                    &mut trade,
                    &mut scene_state,
                    &cmd_tx.0,
                    &mut flow,
                ) {
                    *mode = next;
                }
            }
            // A request to another player closes the list. Trade with the
            // player's own character is not observed and does nothing.
            TradeRequest::Commands { target_id } => {
                let context = match &*mode {
                    InputMode::Menu(stack) => stack
                        .commands
                        .filter(|context| context.target == Some(target_id)),
                    _ => None,
                };
                let player = player_target(&scene_state.snapshot, target_id);
                if let (Some(context), Some(player)) = (context, player) {
                    request_player_trade(
                        &player,
                        PlayerTradeOrigin::Commands(context),
                        &mut scene_state,
                        &trade,
                        &cmd_tx.0,
                        &mut flow,
                    );
                    *mode = InputMode::World;
                }
            }
            // A bare typed `/trade`: offer to the selected player from the
            // world, or from the engaged Commands list, and stay there while
            // the offer is unanswered. With an incoming offer pending the
            // reference sends no trade packet.
            TradeRequest::Typed { target_id } => {
                if !mode.at_base() {
                    continue;
                }
                if pending_requester(&scene_state.snapshot).is_some() {
                    continue;
                }
                let player = player_target(&scene_state.snapshot, target_id);
                if let Some(player) = player {
                    if !kuluu_render::hud::trade::within_trade_range(
                        scene_state.snapshot.self_pos.pos,
                        player.pos,
                    ) {
                        feedback.write(CommandFeedbackEmitted(CommandFeedback::ModeLine {
                            log_mode: ERROR_MESSAGE_CHAT_MODE,
                            text: TRADE_OUT_OF_RANGE.into(),
                        }));
                        continue;
                    }
                    request_player_trade(
                        &player,
                        PlayerTradeOrigin::World,
                        &mut scene_state,
                        &trade,
                        &cmd_tx.0,
                        &mut flow,
                    );
                }
            }
        }
    }
}

/// Leaving the game drops any offer, so the next session starts closed.
fn release_trade(mut trade: ResMut<TradeState>) {
    trade.reset();
}

/// Whether a Trade without a target has no one to put its cursor on. The client
/// then prints a line of its own and leaves the menu open. An offer that waits for
/// an answer comes first.
fn nobody_to_trade_with(scene_state: &SceneState) -> bool {
    let trade = kuluu_render::input_mode::SubTargetAction::Trade {
        return_root_cursor: 0,
    };
    pending_requester(&scene_state.snapshot).is_none()
        && crate::view_native::target_selection::sub_target::starting_candidate(
            trade,
            None,
            scene_state,
        )
        .is_none()
}

/// Root Command menu "Trade" (17f): with a current target, in range opens the pane
/// directly and out of range keeps the root open with the refusal line. Without a
/// target it opens sub-target selection on the nearest NPC.
#[allow(clippy::too_many_arguments)]
pub(super) fn answer_root_trade(
    stack: &MenuStack,
    return_root_cursor: usize,
    current_target: Option<u32>,
    entities: &[kuluu_snapshot::Entity],
    self_pos: kuluu_snapshot::Vec3,
    trade_state: &mut TradeState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    flow: &mut PlayerTradeFlow,
) -> Option<InputMode> {
    use kuluu_snapshot::EntityKind;
    if !trade_state.open {
        if let Some(party) = pending_requester(&scene_state.snapshot) {
            accept_pending_trade(
                party,
                PlayerTradeOrigin::Root {
                    cursor: return_root_cursor,
                },
                scene_state,
                cmd_tx,
                flow,
            );
            return Some(InputMode::Menu(stack.clone()));
        }
    }
    if current_target.is_none() {
        return open_sub_target(
            kuluu_render::input_mode::SubTargetAction::Trade { return_root_cursor },
            None,
            scene_state,
            InputMode::Menu(stack.clone()),
        )
        .or_else(|| Some(InputMode::Menu(stack.clone())));
    }
    let target = entities.iter().find(|e| {
        Some(e.id) == current_target && matches!(e.kind, EntityKind::Npc | EntityKind::Pc)
    })?;
    if !kuluu_render::hud::trade::within_trade_range(self_pos, target.pos) {
        push_system_chat_line(scene_state, TRADE_OUT_OF_RANGE.into());
        return Some(InputMode::Menu(stack.clone()));
    }
    // A player request keeps the root open on Trade.
    if target.kind == EntityKind::Pc {
        let target = target.clone();
        request_player_trade(
            &target,
            PlayerTradeOrigin::Root {
                cursor: return_root_cursor,
            },
            scene_state,
            trade_state,
            cmd_tx,
            flow,
        );
        return Some(InputMode::Menu(stack.clone()));
    }
    *trade_state = TradeState {
        return_root_cursor: Some(return_root_cursor),
        ..TradeState::open(target.id)
    };
    Some(InputMode::Trade)
}

/// Root Trade's target pick: Tab cycles while the
/// arrows stay with the camera; Enter makes the pick the current target and opens
/// the pane in range, or refuses with the root back on Trade; Escape returns there.
#[allow(clippy::too_many_arguments)]
pub(super) fn handle_trade_pick_key(
    key: &Key,
    bindings: &Bindings,
    state: &mut kuluu_render::input_mode::SubTargetState,
    scene_state: &mut SceneState,
    entities: &[kuluu_snapshot::Entity],
    self_pos: kuluu_snapshot::Vec3,
    target: &mut Target,
    trade_state: &mut kuluu_render::hud::trade::TradeState,
    cmd_tx: &Sender<AgentCommand>,
    flow: &mut PlayerTradeFlow,
) -> Option<InputMode> {
    use ffxi_vocab::valid_target::TargetFlags;
    use kuluu_render::input_mode::SubTargetAction;
    use kuluu_render::sub_target;

    let SubTargetAction::Trade { return_root_cursor } = state.action else {
        return None;
    };
    let flags = TargetFlags(state.flags);
    let ents = gather_filtered_sub_targets(scene_state, state.candidate_filter);
    if let Some(id) = state.candidate {
        if !ents
            .iter()
            .any(|e| e.id == id && sub_target::entity_valid(flags, e))
        {
            state.candidate = sub_target::initial_candidate(flags, None, &ents);
        }
    }
    if bindings.matches_logical(Action::CycleTarget, key) {
        state.candidate = sub_target::cycle_candidate(flags, state.candidate, &ents, false);
        return None;
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        return Some((*state.return_to).clone());
    }
    if !(bindings.matches_logical(Action::NavConfirm, key)
        || bindings.matches_logical(Action::ConfirmAction, key))
    {
        return None;
    }
    let Some(ent) = state
        .candidate
        .and_then(|id| entities.iter().find(|e| e.id == id))
    else {
        push_system_chat_line(scene_state, "Unable to see any qualified targets.".into());
        return None;
    };
    target.id = Some(ent.id);
    let root_on_trade = || {
        let mut stack = MenuStack::root();
        if let Some(level) = stack.current_mut() {
            level.cursor = return_root_cursor;
        }
        InputMode::Menu(stack)
    };
    if !kuluu_render::hud::trade::within_trade_range(self_pos, ent.pos) {
        push_system_chat_line(scene_state, TRADE_OUT_OF_RANGE.into());
        return Some(root_on_trade());
    }
    if ent.kind == kuluu_snapshot::EntityKind::Pc {
        let ent = ent.clone();
        request_player_trade(
            &ent,
            PlayerTradeOrigin::Root {
                cursor: return_root_cursor,
            },
            scene_state,
            trade_state,
            cmd_tx,
            flow,
        );
        return Some(root_on_trade());
    }
    *trade_state = kuluu_render::hud::trade::TradeState {
        return_root_cursor: Some(return_root_cursor),
        ..kuluu_render::hud::trade::TradeState::open(ent.id)
    };
    Some(InputMode::Trade)
}

/// A player trade sends the slot the list just filled, with its chosen count.
fn send_placed_slot(
    trade_state: &kuluu_render::hud::trade::TradeState,
    scene_state: &mut SceneState,
    send: &impl Fn(&mut SceneState, AgentCommand) -> bool,
    set_slot: &impl Fn(u8, u8, u16, u32) -> AgentCommand,
) {
    use kuluu_render::hud::trade::TradeFocus;
    if let (true, None, TradeFocus::Slot(slot)) =
        (trade_state.player, trade_state.picker, trade_state.focus)
    {
        if let Some(item) = trade_state.slots[slot] {
            send(
                scene_state,
                set_slot(
                    slot as u8 + 1,
                    item.inv_slot,
                    item.item_no,
                    u32::from(item.count),
                ),
            );
        }
    }
}

pub(super) const TRADE_SUBMIT_NOT_QUEUED: &str =
    "[trade] The offer could not be sent; nothing was traded";

/// Cancel confirmed, by Enter or a pointer release. A player trade sends the
/// cancel and closes to root Trade with no line; an NPC pane
/// just closes. `None` keeps the pane when the cancel cannot be queued.
fn confirm_cancel(
    trade_state: &mut kuluu_render::hud::trade::TradeState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
) -> Option<InputMode> {
    use kuluu_session::state::TradeResponse;
    if trade_state.player {
        if let Err(err) = cmd_tx.try_send(AgentCommand::TradeRespond {
            response: TradeResponse::Cancel,
        }) {
            tracing::warn!(error = %err, "player trade command not queued");
            push_debug_chat_line(scene_state, TRADE_SUBMIT_NOT_QUEUED.into());
            return None;
        }
    }
    Some(kuluu_render::hud::trade::close_to_return_mode(trade_state))
}

/// Moving the mouse onto a cell moves the pane focus, which stays after the
/// pointer leaves; a cell under a resting pointer takes nothing. A
/// primary release on Cancel confirms it like Enter (reference A-02..A-14).
/// A press alone does nothing. OK release was not observed, so OK has no
/// pointer activation. A locked offer keeps its cursor to OK and Cancel: a
/// pointer on another of its cells puts it on OK
/// (docs/charts/ui-menus-window-key-panes.md#trade-with-a-player).
pub(super) fn trade_pointer_system(
    cells: Query<(Entity, &TradeCell, &Hovered)>,
    mut hover: ListHover,
    parents: Query<&ChildOf>,
    mut releases: MessageReader<PointerRelease>,
    cmd_tx: Res<CommandTx>,
    mut mode: ResMut<InputMode>,
    mut scene_state: ResMut<SceneState>,
    mut trade: ResMut<TradeState>,
) {
    let released: Vec<TradeFocus> = releases
        .read()
        .filter(|release| release.button == PointerButton::Primary)
        .filter_map(|release| {
            std::iter::once(release.entity)
                .chain(parents.iter_ancestors(release.entity))
                .find_map(|entity| cells.get(entity).ok())
        })
        .map(|(_, cell, _)| cell.focus)
        .collect();
    let pointed = hover.take(cells.iter().map(|(entity, _, hovered)| (entity, hovered.0)));
    if !matches!(*mode, InputMode::Trade) || !trade.open {
        return;
    }
    // A spinner, quantity or list owns the keys.
    if trade.selector.is_some() || trade.quantity.is_some() || trade.picker.is_some() {
        return;
    }
    if let Some((_, cell, _)) = pointed.and_then(|entity| cells.get(entity).ok()) {
        trade.focus = match cell.focus {
            TradeFocus::Cancel => TradeFocus::Cancel,
            _ if trade.offer_locked() => TradeFocus::Ok,
            focus => focus,
        };
        trade.in_partner = false;
    }
    if released.contains(&TradeFocus::Cancel) {
        trade.focus = TradeFocus::Cancel;
        if let Some(next) = confirm_cancel(&mut trade, &mut scene_state, &cmd_tx.0) {
            *mode = next;
        }
    }
}

pub(super) fn handle_trade_key(
    key: &Key,
    bindings: &Bindings,
    trade_state: &mut kuluu_render::hud::trade::TradeState,
    scene_state: &mut SceneState,
    entities: &[kuluu_snapshot::Entity],
    cmd_tx: &Sender<AgentCommand>,
) -> Option<InputMode> {
    use kuluu_render::hud::trade::{self, TradeFocus};

    use kuluu_session::state::TradeResponse;

    // Player trade sends each change; the server's echo updates the pane.
    let send = |scene_state: &mut SceneState, command: AgentCommand| -> bool {
        match cmd_tx.try_send(command) {
            Ok(()) => true,
            Err(err) => {
                tracing::warn!(error = %err, "player trade command not queued");
                push_debug_chat_line(scene_state, TRADE_SUBMIT_NOT_QUEUED.into());
                false
            }
        }
    };
    let set_slot =
        |trade_index: u8, inv_index: u8, item_no: u16, count: u32| AgentCommand::TradeSetSlot {
            trade_index,
            inv_index,
            item_no,
            count,
        };

    if let Some(spinner) = trade_state.selector.as_mut() {
        if bindings.matches_logical(Action::NavConfirm, key) {
            let amount = trade::gil_confirm(trade_state);
            if let (true, Some(amount)) = (trade_state.player, amount) {
                send(
                    scene_state,
                    set_slot(0, 0, ffxi_proto::map::GIL_ITEM_NO, amount),
                );
            }
        } else if bindings.matches_logical(Action::NavCancel, key) {
            trade_state.selector = None;
        } else if bindings.matches_logical(Action::NavLeft, key) {
            trade::gil_left(spinner);
        } else if bindings.matches_logical(Action::NavRight, key) {
            trade::gil_right(spinner);
        } else {
            spinner_nav(spinner, key, bindings);
        }
        return None;
    }

    if let Some(count) = trade_state.quantity.as_mut() {
        if bindings.matches_logical(Action::NavConfirm, key) {
            let rows = trade::trade_item_rows(&scene_state.snapshot);
            trade::quantity_confirm(trade_state, &rows);
            send_placed_slot(trade_state, scene_state, &send, &set_slot);
        } else if bindings.matches_logical(Action::NavCancel, key) {
            trade::quantity_cancel(trade_state);
        } else if bindings.matches_logical(Action::NavUp, key) {
            count.up();
        } else if bindings.matches_logical(Action::NavDown, key) {
            count.down();
        } else if bindings.matches_logical(Action::NavLeft, key) {
            count.left();
        } else if bindings.matches_logical(Action::NavRight, key) {
            count.right();
        }
        return None;
    }

    if trade_state.picker.is_some() {
        let rows = trade::trade_item_rows(&scene_state.snapshot);
        if bindings.matches_logical(Action::NavUp, key) {
            trade::picker_up(trade_state);
        } else if bindings.matches_logical(Action::NavDown, key) {
            trade::picker_down(trade_state, &rows);
        } else if bindings.matches_logical(Action::NavLeft, key) {
            trade::picker_page(trade_state, &rows, false);
        } else if bindings.matches_logical(Action::NavRight, key) {
            trade::picker_page(trade_state, &rows, true);
        } else if bindings.matches_logical(Action::NavConfirm, key) {
            trade::picker_confirm(trade_state, &rows);
            send_placed_slot(trade_state, scene_state, &send, &set_slot);
        } else if bindings.matches_logical(Action::NavCancel, key) {
            // Escape leaves the list; the slot keeps its item (17f frame 74).
            trade::close_picker(trade_state);
        }
        return None;
    }

    if trade_state.player && bindings.matches_logical(Action::SelectActiveWindow, key) {
        trade::switch_offer(trade_state);
        return None;
    }
    if trade_state.in_partner {
        if bindings.matches_logical(Action::NavUp, key) {
            trade::partner_up(trade_state);
        } else if bindings.matches_logical(Action::NavDown, key) {
            trade::partner_down(trade_state);
        } else if bindings.matches_logical(Action::NavLeft, key) {
            trade::partner_left(trade_state);
        } else if bindings.matches_logical(Action::NavRight, key) {
            trade::partner_right(trade_state);
        } else if bindings.matches_logical(Action::NavCancel, key) {
            trade::cancel_focus(trade_state);
        }
        return None;
    }

    if bindings.matches_logical(Action::NavUp, key) {
        trade::focus_up(trade_state);
        return None;
    }
    if bindings.matches_logical(Action::NavDown, key) {
        trade::focus_down(trade_state);
        return None;
    }
    if bindings.matches_logical(Action::NavLeft, key) {
        trade::focus_left(trade_state);
        return None;
    }
    if bindings.matches_logical(Action::NavRight, key) {
        trade::focus_right(trade_state);
        return None;
    }
    if bindings.matches_logical(Action::NavConfirm, key) {
        match trade_state.focus {
            TradeFocus::Gil => {
                let snapshot_gil = kuluu_render::hud::delivery::current_gil(&scene_state.snapshot);
                trade::begin_gil_entry(trade_state, snapshot_gil);
                None
            }
            // Enter on a filled player cell removes it at once.
            TradeFocus::Slot(slot) if trade_state.player && trade_state.slots[slot].is_some() => {
                let item = trade_state.slots[slot].expect("checked filled");
                if send(
                    scene_state,
                    set_slot(slot as u8 + 1, item.inv_slot, item.item_no, 0),
                ) {
                    trade_state.slots[slot] = None;
                }
                None
            }
            TradeFocus::Slot(_) => {
                let rows = trade::trade_item_rows(&scene_state.snapshot);
                trade::open_picker(trade_state, &rows);
                None
            }
            TradeFocus::Ok if trade_state.player => {
                if !trade_state.self_locked
                    && send(
                        scene_state,
                        AgentCommand::TradeRespond {
                            response: TradeResponse::Make,
                        },
                    )
                {
                    trade_state.self_locked = true;
                }
                None
            }
            // The reference ignores OK on an empty offer (17f).
            TradeFocus::Ok if trade_state.is_empty_offer() => None,
            TradeFocus::Ok => {
                let npc = entities.iter().find(|e| {
                    e.id == trade_state.target_id
                        && matches!(e.kind, kuluu_snapshot::EntityKind::Npc)
                })?;
                let command = AgentCommand::NpcTrade {
                    target_id: npc.id,
                    target_index: npc.act_index,
                    offer: trade::npc_offer_entries(trade_state),
                };
                if let Err(err) = cmd_tx.try_send(command) {
                    tracing::warn!(error = %err, "npc trade not queued");
                    push_debug_chat_line(scene_state, TRADE_SUBMIT_NOT_QUEUED.into());
                    return None;
                }
                // The reference closes the pane at once, with no pending state or
                // chat line; any result arrives as server events (zdd.10).
                Some(trade::close_to_return_mode(trade_state))
            }
            TradeFocus::Cancel => confirm_cancel(trade_state, scene_state, cmd_tx),
        }
    } else if bindings.matches_logical(Action::NavCancel, key) {
        // An active trade parks on Cancel (17f); a local player pane with no
        // server partner has nothing to cancel, so Escape drops it.
        if trade_state.player && scene_state.snapshot.player_trade.partner.is_none() {
            trade_state.reset();
            return Some(InputMode::World);
        }
        trade::cancel_focus(trade_state);
        None
    } else {
        None
    }
}

/// Trade OK (kuluu-next-2lr): NPC offers go out as one 0x036 command; the client
/// never claims a submission it cannot make.
#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::NormalizedRenderTarget;
    use bevy::picking::pointer::{Location, PointerAction, PointerId, PointerInput};
    use kuluu_render::hud::trade::{TradeFocus, TradeSlotItem};

    /// The shared dispatcher plus this plugin's key and request systems, as
    /// TradeUiPlugin orders them.
    fn trade_app(cmd_tx: tokio::sync::mpsc::Sender<AgentCommand>) -> App {
        let mut app = cs_input_lock_tests::gate_app(cmd_tx);
        app.add_message::<TradeRequest>()
            .add_message::<PointerRelease>()
            .add_message::<PointerInput>()
            .init_resource::<TradeState>()
            .init_resource::<PlayerTradeFlow>()
            .add_systems(
                Update,
                (
                    cancel_trade_on_ko_system,
                    trade_key_system,
                    trade_pointer_system,
                    trade_request_system,
                    player_trade_sync_system,
                )
                    .chain()
                    .after(text_input_system)
                    .before(kuluu_render::target_request::TargetAssignSet),
            );
        app
    }

    const PARTNER: u32 = 0x0100_0003;
    const OTHER: u32 = 0x0100_0005;

    fn partner() -> kuluu_snapshot::Entity {
        let mut pc = sub_target_pick_tests::ent(PARTNER, kuluu_snapshot::EntityKind::Pc, 1.0);
        pc.act_index = 0x403;
        pc.name = Some("Cleanup".into());
        pc
    }

    fn other_player() -> kuluu_snapshot::Entity {
        let mut pc = sub_target_pick_tests::ent(OTHER, kuluu_snapshot::EntityKind::Pc, 2.0);
        pc.act_index = 0x405;
        pc.name = Some("Shadecheck".into());
        pc
    }

    fn commands_mode(app: &App, target: u32) -> InputMode {
        let snapshot = app.world().resource::<SceneState>().snapshot.clone();
        let context = kuluu_render::hud::commands_context::CommandsContext::observe(
            &snapshot,
            Some(target),
            false,
            false,
        )
        .expect("the player is in a zone");
        InputMode::Menu(MenuStack::commands(context))
    }

    fn toasts(app: &App) -> Vec<String> {
        app.world()
            .resource::<SceneState>()
            .local_toasts
            .iter()
            .map(|l| l.text.clone())
            .collect()
    }

    fn player_trade(app: &mut App) -> Mut<'_, kuluu_snapshot::PlayerTrade> {
        app.world_mut()
            .resource_mut::<SceneState>()
            .map_unchanged(|s| &mut s.snapshot.player_trade)
    }

    fn player_app(cmd_tx: tokio::sync::mpsc::Sender<AgentCommand>) -> App {
        let mut app = trade_app(cmd_tx);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
            scene.snapshot.self_char_id = Some(1);
            scene.snapshot.entities = vec![partner()];
        }
        app.update();
        app
    }

    /// The server's trade start opens the player pane on own cell 1.
    fn open_player_pane(app: &mut App) {
        player_trade(app).partner = Some(kuluu_snapshot::TradeParty {
            id: PARTNER,
            act_index: 0x403,
        });
        app.update();
    }

    /// A KO with the player pane open sends the cancel and closes the pane;
    /// the server would otherwise keep the trade open for the partner.
    #[test]
    fn a_ko_cancels_the_player_trade() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = player_app(cmd_tx);
        open_player_pane(&mut app);
        assert!(app.world().resource::<TradeState>().open);
        while cmd_rx.try_recv().is_ok() {}
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_char_id = Some(1);
        scene.snapshot.party = vec![kuluu_snapshot::PartyMember {
            id: 1,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }];
        app.update();
        assert!(!app.world().resource::<TradeState>().open);
        let sent: Vec<_> = std::iter::from_fn(|| cmd_rx.try_recv().ok()).collect();
        assert_eq!(
            sent,
            [AgentCommand::TradeRespond {
                response: kuluu_session::state::TradeResponse::Cancel,
            }]
        );
    }

    #[test]
    fn trade_with_nobody_in_view_has_no_one_to_pick() {
        let mut scene = SceneState::default();
        assert!(nobody_to_trade_with(&scene));
        scene.snapshot.player_trade.request_from = Some(kuluu_snapshot::TradeParty {
            id: PARTNER,
            act_index: 0x403,
        });
        scene.snapshot.entities.push(partner());
        assert!(!nobody_to_trade_with(&scene));
    }

    /// zdd.21 spec 1: root Trade on a player sends the request, posts the
    /// offer line, and keeps the root open on Trade.
    #[test]
    fn root_trade_on_a_player_sends_a_request_and_keeps_the_root() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let dynamic = kuluu_render::hud::menu::DynamicMenu::default();
        let stack = root_on_trade(&dynamic);
        let row = stack.current().unwrap().cursor;
        let mut trade = TradeState::default();
        let mut scene = SceneState::default();
        let mut flow = PlayerTradeFlow::default();
        let next = answer_root_trade(
            &stack,
            row,
            Some(PARTNER),
            &[partner()],
            kuluu_snapshot::Vec3::default(),
            &mut trade,
            &mut scene,
            &cmd_tx,
            &mut flow,
        );
        assert!(matches!(next, Some(InputMode::Menu(s)) if s.current().unwrap().cursor == row));
        assert!(!trade.open);
        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeRequest {
                target_id: PARTNER,
                target_index: 0x403
            }]
        );
        let lines: Vec<_> = scene.local_toasts.iter().map(|l| l.text.clone()).collect();
        assert_eq!(lines, vec!["You offer to trade with Cleanup.".to_string()]);
        assert_eq!(flow.origin, Some(PlayerTradeOrigin::Root { cursor: row }));

        // Trade on the pending requester accepts it with c2s 0x033 kind 0 and
        // posts no line; the server's trade start alone opens the pane.
        scene.local_toasts.clear();
        scene.snapshot.entities = vec![partner()];
        scene.snapshot.player_trade.request_from = Some(kuluu_snapshot::TradeParty {
            id: PARTNER,
            act_index: 0x403,
        });
        answer_root_trade(
            &stack,
            row,
            Some(PARTNER),
            &[partner()],
            kuluu_snapshot::Vec3::default(),
            &mut trade,
            &mut scene,
            &cmd_tx,
            &mut flow,
        );
        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeRespond {
                response: kuluu_session::state::TradeResponse::Start
            }]
        );
        assert!(scene.local_toasts.is_empty());
        assert!(!trade.open);

        // Case 5: the pending offer wins over another target, or no target.
        scene.snapshot.entities = vec![partner(), other_player()];
        for current_target in [Some(OTHER), None] {
            answer_root_trade(
                &stack,
                row,
                current_target,
                &[partner(), other_player()],
                kuluu_snapshot::Vec3::default(),
                &mut trade,
                &mut scene,
                &cmd_tx,
                &mut flow,
            );
            assert_eq!(
                dialog_esc_gate_tests::drain(&mut cmd_rx),
                vec![AgentCommand::TradeRespond {
                    response: kuluu_session::state::TradeResponse::Start
                }]
            );
            assert!(scene.local_toasts.is_empty());
            assert_eq!(flow.partner_name, "Cleanup");
            assert!(!trade.open);
        }
    }

    /// Spec 2 and 4: a request posts the wish line; the start opens the pane.
    #[test]
    fn incoming_request_and_start_open_the_player_pane() {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        player_trade(&mut app).request_from = Some(kuluu_snapshot::TradeParty {
            id: PARTNER,
            act_index: 0x403,
        });
        app.update();
        assert_eq!(
            toasts(&app),
            vec!["Cleanup wishes to trade with you.".to_string()]
        );

        open_player_pane(&mut app);
        let trade = app.world().resource::<TradeState>();
        assert!(trade.open && trade.player);
        assert_eq!(
            (trade.target_id, trade.focus),
            (PARTNER, TradeFocus::Slot(0))
        );
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Trade
        ));
    }

    /// Spec 5-7: gil and item offers go out as slot commands, a filled cell
    /// clears on Enter, OK locks the cursor, and a server slot update unlocks.
    #[test]
    fn offers_ok_lock_and_unlock() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = player_app(cmd_tx);
        open_player_pane(&mut app);
        {
            let mut trade = app.world_mut().resource_mut::<TradeState>();
            trade.slots[1] = Some(TradeSlotItem {
                item_no: 16_534,
                count: 1,
                inv_slot: 5,
            });
            trade.focus = TradeFocus::Slot(1);
        }
        press(&mut app, bevy::input::keyboard::KeyCode::Enter, Key::Enter);
        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeSetSlot {
                trade_index: 2,
                inv_index: 5,
                item_no: 16_534,
                count: 0
            }]
        );
        assert_eq!(app.world().resource::<TradeState>().slots[1], None);

        app.world_mut().resource_mut::<TradeState>().focus = TradeFocus::Ok;
        press(&mut app, bevy::input::keyboard::KeyCode::Enter, Key::Enter);
        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeRespond {
                response: kuluu_session::state::TradeResponse::Make
            }]
        );
        assert!(app.world().resource::<TradeState>().self_locked);
        press(
            &mut app,
            bevy::input::keyboard::KeyCode::ArrowUp,
            Key::ArrowUp,
        );
        assert_eq!(app.world().resource::<TradeState>().focus, TradeFocus::Ok);

        {
            let mut trade = player_trade(&mut app);
            trade.mine[0].count = 1;
            trade.slot_seq += 1;
        }
        app.update();
        let trade = app.world().resource::<TradeState>();
        assert!(!trade.self_locked);
        assert_eq!(trade.gil, 1);
    }

    /// Spec 9: Cancel sends Cancell and closes to root Trade with no line.
    #[test]
    fn cancel_sends_and_closes_without_a_line() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        app.world_mut().resource_mut::<PlayerTradeFlow>().origin =
            Some(PlayerTradeOrigin::Root { cursor: 7 });
        open_player_pane(&mut app);
        app.world_mut().resource_mut::<TradeState>().focus = TradeFocus::Cancel;
        press(&mut app, bevy::input::keyboard::KeyCode::Enter, Key::Enter);
        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeRespond {
                response: kuluu_session::state::TradeResponse::Cancel
            }]
        );
        assert!(!app.world().resource::<TradeState>().open);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Menu(s) if s.current().unwrap().cursor == 7
        ));
        // The session's TradeLeft bumps the close count without a close kind.
        {
            let mut trade = player_trade(&mut app);
            trade.partner = None;
            trade.close_seq += 1;
        }
        app.update();
        assert!(toasts(&app).is_empty());
    }

    /// A partner cancel names the partner, in view or not; a completion posts
    /// its own line.
    #[test]
    fn server_closes_post_their_lines() {
        const REFUSED: &str = "You cannot trade with Cleanup at this time.";
        for (close, clear_entities, expected) in [
            (kuluu_snapshot::TradeClose::Cancelled, false, REFUSED),
            (kuluu_snapshot::TradeClose::Cancelled, true, REFUSED),
            (
                kuluu_snapshot::TradeClose::Completed,
                true,
                "Trade complete.",
            ),
        ] {
            let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
            let mut app = player_app(cmd_tx);
            open_player_pane(&mut app);
            if clear_entities {
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .entities
                    .clear();
            }
            {
                let mut trade = player_trade(&mut app);
                trade.partner = None;
                trade.last_close = Some((
                    kuluu_snapshot::TradeParty {
                        id: PARTNER,
                        act_index: 0x403,
                    },
                    close,
                ));
                trade.close_seq += 1;
            }
            app.update();
            app.update();
            assert!(!app.world().resource::<TradeState>().open);
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::Menu(_)
            ));
            assert_eq!(toasts(&app), vec![expected.to_string()]);
        }
    }

    fn npc_offer_pane(cmd_tx: tokio::sync::mpsc::Sender<AgentCommand>) -> App {
        let mut app = trade_app(cmd_tx);
        app.insert_resource(InputMode::Trade);
        let mut npc = npc_at(0x0100_0001, 3.97);
        npc.act_index = 0x45;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities = vec![npc];
        let mut slots = [None; kuluu_render::hud::trade::TRADE_SLOTS];
        slots[0] = Some(TradeSlotItem {
            item_no: 16_531,
            count: 1,
            inv_slot: 5,
        });
        app.insert_resource(TradeState {
            open: true,
            target_id: 0x0100_0001,
            gil: 3,
            slots,
            focus: TradeFocus::Ok,
            return_root_cursor: Some(7),
            ..Default::default()
        });
        app
    }

    /// zdd.10: OK sends the offer and closes the pane to root Trade, with no
    /// chat line and no pending state.
    #[test]
    fn ok_sends_the_npc_offer_and_reopens_the_root_on_trade() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = npc_offer_pane(cmd_tx);
        press(&mut app, bevy::input::keyboard::KeyCode::Enter, Key::Enter);

        let sent = dialog_esc_gate_tests::drain(&mut cmd_rx);
        assert_eq!(
            sent,
            vec![AgentCommand::NpcTrade {
                target_id: 0x0100_0001,
                target_index: 0x45,
                offer: vec![(0, 3), (5, 1)],
            }]
        );
        assert!(!app.world().resource::<TradeState>().open);
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => {
                let level = stack.current().unwrap();
                assert_eq!((level.kind, level.cursor), (MenuKind::Root, 7));
            }
            other => panic!("expected the root menu, got {other:?}"),
        }
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
    }

    /// A command that cannot be queued is reported and the offer stays open.
    #[test]
    fn ok_keeps_the_offer_open_when_the_command_cannot_be_queued() {
        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        drop(cmd_rx);
        let mut app = npc_offer_pane(cmd_tx);
        press(&mut app, bevy::input::keyboard::KeyCode::Enter, Key::Enter);

        let trade = app.world().resource::<TradeState>();
        assert!(trade.open);
        assert_eq!((trade.gil, trade.focus), (3, TradeFocus::Ok));
        let toasts: Vec<_> = app
            .world()
            .resource::<SceneState>()
            .local_toasts
            .iter()
            .map(|l| (l.text.clone(), l.channel))
            .collect();
        assert_eq!(
            toasts,
            vec![(
                TRADE_SUBMIT_NOT_QUEUED.to_string(),
                kuluu_snapshot::ChatChannel::Debug
            )]
        );
    }

    #[test]
    fn an_unqueued_trade_accept_stays_out_of_the_baseline_log() {
        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        drop(cmd_rx);
        let mut scene = SceneState::default();

        accept_pending_trade(
            kuluu_snapshot::TradeParty {
                id: 0x0100_0001,
                act_index: 0x45,
            },
            PlayerTradeOrigin::World,
            &mut scene,
            &cmd_tx,
            &mut PlayerTradeFlow::default(),
        );

        assert_eq!(
            scene.local_toasts.last().map(|l| l.channel),
            Some(kuluu_snapshot::ChatChannel::Debug)
        );
    }

    fn open_pane(focus: TradeFocus, gil: u32) -> App {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = trade_app(cmd_tx);
        app.insert_resource(InputMode::Trade);
        app.insert_resource(TradeState {
            open: true,
            target_id: 0x0100_0001,
            gil,
            focus,
            ..Default::default()
        });
        app
    }

    fn press(app: &mut App, key_code: bevy::input::keyboard::KeyCode, logical_key: Key) {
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
        app.update();
    }

    /// Placing an item found below the first page leaves the list scrolled at
    /// it, as the reference does (docs/logging-trade-observations-20261122.json).
    #[test]
    fn placing_an_item_keeps_the_list_scroll() {
        use bevy::input::keyboard::KeyCode;
        let mut app = open_pane(TradeFocus::Slot(0), 0);
        let items = (1..=2 * kuluu_render::hud::trade::TRADE_LIST_ROWS as u8)
            .map(|index| kuluu_snapshot::InventoryItem {
                container: 0,
                index,
                item_no: 4358,
                quantity: 1,
                locked: false,
                unselectable: false,
                lock_flg: 0,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
                bazaar_price: 0,
            })
            .collect();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .containers
            .push(kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 80,
                items,
            });

        press(&mut app, KeyCode::Enter, Key::Enter);
        let cursor = kuluu_render::hud::trade::TRADE_LIST_ROWS + 4;
        for _ in 0..cursor {
            press(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        }
        let scrolled = app.world().resource::<TradeState>().list;
        assert!(scrolled.start > 0, "the row is below the first page");
        press(&mut app, KeyCode::Enter, Key::Enter);

        let trade = app.world().resource::<TradeState>();
        assert_eq!(trade.picker, None);
        assert_eq!(
            trade.slots[0].map(|item| usize::from(item.inv_slot)),
            Some(cursor + 1)
        );
        assert_eq!(trade.list, scrolled);
    }

    fn spawn_cell(app: &mut App, focus: TradeFocus) -> Entity {
        app.world_mut()
            .spawn((TradeCell { focus }, Hovered::default()))
            .id()
    }

    fn pointer_location() -> Location {
        Location {
            target: NormalizedRenderTarget::None {
                width: 1280,
                height: 720,
            },
            position: Vec2::ZERO,
        }
    }

    /// Sets the cell's hover without moving the mouse.
    fn rest(app: &mut App, cell: Entity, on: bool) {
        app.world_mut().entity_mut(cell).insert(Hovered(on));
        app.update();
    }

    fn move_mouse(app: &mut App) {
        app.world_mut().write_message(PointerInput::new(
            PointerId::Mouse,
            pointer_location(),
            PointerAction::Move { delta: Vec2::X },
        ));
        app.update();
    }

    /// A mouse movement that changes the cell's hover.
    fn hover(app: &mut App, cell: Entity, on: bool) {
        app.world_mut().entity_mut(cell).insert(Hovered(on));
        move_mouse(app);
    }

    fn pointer_release(app: &mut App, entity: Entity, button: PointerButton) {
        use bevy::picking::{backend::HitData, events::Pointer};
        let pointer = Pointer::new(PointerId::Mouse, pointer_location());
        app.world_mut()
            .resource_mut::<Messages<PointerRelease>>()
            .write(PointerRelease {
                entity,
                pointer,
                button,
                hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            });
        app.update();
    }

    /// Hover moves the focus, it stays after the pointer leaves, and a key
    /// continues from the hovered cell (reference A-02..A-14).
    #[test]
    fn pointer_hover_moves_focus_and_it_persists() {
        let mut app = open_pane(TradeFocus::Slot(0), 0);
        let ok = spawn_cell(&mut app, TradeFocus::Ok);
        let slot = spawn_cell(&mut app, TradeFocus::Slot(3));
        hover(&mut app, ok, true);
        assert_eq!(app.world().resource::<TradeState>().focus, TradeFocus::Ok);
        hover(&mut app, ok, false);
        assert_eq!(app.world().resource::<TradeState>().focus, TradeFocus::Ok);
        press(
            &mut app,
            bevy::input::keyboard::KeyCode::ArrowDown,
            Key::ArrowDown,
        );
        assert_eq!(
            app.world().resource::<TradeState>().focus,
            TradeFocus::Cancel
        );
        hover(&mut app, slot, true);
        assert_eq!(
            app.world().resource::<TradeState>().focus,
            TradeFocus::Slot(3)
        );
    }

    #[test]
    fn a_cell_under_a_resting_pointer_takes_focus_only_after_the_mouse_moves() {
        let mut app = open_pane(TradeFocus::Slot(0), 0);
        let slot = spawn_cell(&mut app, TradeFocus::Slot(3));
        rest(&mut app, slot, true);
        assert_eq!(
            app.world().resource::<TradeState>().focus,
            TradeFocus::Slot(0)
        );
        move_mouse(&mut app);
        assert_eq!(
            app.world().resource::<TradeState>().focus,
            TradeFocus::Slot(3)
        );
    }

    /// After OK the pointer on a locked cell puts the cursor on OK, and a release on Cancel
    /// still cancels.
    #[test]
    fn the_pointer_on_a_locked_offer_keeps_to_ok_and_cancel() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        open_player_pane(&mut app);
        app.insert_resource(InputMode::Trade);
        app.world_mut().resource_mut::<TradeState>().self_locked = true;
        let slot = spawn_cell(&mut app, TradeFocus::Slot(3));
        let cancel = spawn_cell(&mut app, TradeFocus::Cancel);
        dialog_esc_gate_tests::drain(&mut cmd_rx);
        hover(&mut app, cancel, true);
        assert_eq!(
            app.world().resource::<TradeState>().focus,
            TradeFocus::Cancel
        );
        hover(&mut app, cancel, false);
        hover(&mut app, slot, true);
        assert_eq!(app.world().resource::<TradeState>().focus, TradeFocus::Ok);
        pointer_release(&mut app, cancel, PointerButton::Primary);
        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeRespond {
                response: kuluu_session::state::TradeResponse::Cancel
            }]
        );
    }

    /// A left release on Cancel sends the Enter cancel; a press alone and a
    /// release on OK do nothing.
    #[test]
    fn pointer_release_on_cancel_cancels_like_enter() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        app.world_mut().resource_mut::<PlayerTradeFlow>().origin =
            Some(PlayerTradeOrigin::Root { cursor: 7 });
        open_player_pane(&mut app);
        app.insert_resource(InputMode::Trade);
        let ok = spawn_cell(&mut app, TradeFocus::Ok);
        let cancel = spawn_cell(&mut app, TradeFocus::Cancel);
        pointer_release(&mut app, ok, PointerButton::Primary);
        pointer_release(&mut app, cancel, PointerButton::Secondary);
        hover(&mut app, cancel, true);
        assert!(dialog_esc_gate_tests::drain(&mut cmd_rx).is_empty());
        assert!(app.world().resource::<TradeState>().open);
        pointer_release(&mut app, cancel, PointerButton::Primary);
        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeRespond {
                response: kuluu_session::state::TradeResponse::Cancel
            }]
        );
        assert!(!app.world().resource::<TradeState>().open);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Menu(s) if s.current().unwrap().cursor == 7
        ));
    }

    fn root_on_trade(dynamic: &kuluu_render::hud::menu::DynamicMenu) -> MenuStack {
        let mut stack = MenuStack::root();
        let row = (0..kuluu_render::hud::menu::entry_count(MenuKind::Root, dynamic, false))
            .find(|&i| kuluu_render::hud::menu::entry_label(MenuKind::Root, i, dynamic) == "Trade")
            .expect("root lists Trade");
        stack.current_mut().unwrap().cursor = row;
        stack
    }

    fn npc_at(id: u32, x: f32) -> kuluu_snapshot::Entity {
        sub_target_pick_tests::ent(id, kuluu_snapshot::EntityKind::Npc, x)
    }

    fn confirm_root_trade(
        target: Option<u32>,
        entities: &[kuluu_snapshot::Entity],
    ) -> (Option<InputMode>, TradeState, Vec<String>) {
        let dynamic = kuluu_render::hud::menu::DynamicMenu::default();
        let stack = root_on_trade(&dynamic);
        let mut trade = TradeState::default();
        let mut scene = SceneState::default();
        let row = stack.current().unwrap().cursor;
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let next = answer_root_trade(
            &stack,
            row,
            target,
            entities,
            kuluu_snapshot::Vec3::default(),
            &mut trade,
            &mut scene,
            &cmd_tx,
            &mut PlayerTradeFlow::default(),
        );
        let toasts = scene.local_toasts.iter().map(|l| l.text.clone()).collect();
        (next, trade, toasts)
    }

    /// 17f: root Trade on an in-range current target opens the pane directly.
    #[test]
    fn root_trade_opens_the_pane_for_an_in_range_target() {
        let (next, trade, toasts) = confirm_root_trade(Some(9), &[npc_at(9, 4.67)]);
        assert!(matches!(next, Some(InputMode::Trade)));
        assert!(trade.open);
        assert_eq!((trade.target_id, trade.focus), (9, TradeFocus::Slot(0)));
        assert!(trade.return_root_cursor.is_some());
        assert!(toasts.is_empty());
    }

    /// 17f frame 80: Cancel on a pane opened from root Trade reopens the root on Trade.
    #[test]
    fn cancel_from_root_trade_reopens_the_root_on_trade() {
        let mut app = open_pane(TradeFocus::Cancel, 0);
        app.world_mut()
            .resource_mut::<TradeState>()
            .return_root_cursor = Some(7);
        press(&mut app, bevy::input::keyboard::KeyCode::Enter, Key::Enter);
        assert!(!app.world().resource::<TradeState>().open);
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => {
                let level = stack.current().unwrap();
                assert_eq!((level.kind, level.cursor), (MenuKind::Root, 7));
            }
            other => panic!("expected the root menu, got {other:?}"),
        }
    }

    /// 17f: out of range refuses with the reference line and keeps the root.
    #[test]
    fn root_trade_refuses_an_out_of_range_target() {
        let (next, trade, toasts) = confirm_root_trade(Some(9), &[npc_at(9, 8.94)]);
        assert!(matches!(next, Some(InputMode::Menu(_))));
        assert!(!trade.open);
        assert_eq!(toasts, vec![TRADE_OUT_OF_RANGE.to_string()]);
    }

    /// Root Trade without a target picks the nearest NPC.
    #[test]
    fn root_trade_without_a_target_enters_sub_target_selection() {
        let dynamic = kuluu_render::hud::menu::DynamicMenu::default();
        let stack = root_on_trade(&dynamic);
        let row = stack.current().unwrap().cursor;
        let mut scene = SceneState::default();
        scene.snapshot.entities = vec![npc_at(9, 4.0), npc_at(8, 2.0)];
        let mut trade = TradeState::default();
        let next = answer_root_trade(
            &stack,
            row,
            None,
            &scene.snapshot.entities.clone(),
            kuluu_snapshot::Vec3::default(),
            &mut trade,
            &mut scene,
            &tokio::sync::mpsc::channel::<AgentCommand>(1).0,
            &mut PlayerTradeFlow::default(),
        );
        let Some(InputMode::SubTarget(st)) = next else {
            panic!("expected sub-target selection, got {next:?}");
        };
        assert_eq!(
            st.action,
            kuluu_render::input_mode::SubTargetAction::Trade {
                return_root_cursor: row
            }
        );
        assert_eq!(st.candidate, Some(8));
        assert!(!trade.open);
    }

    fn pick_state(candidate: u32) -> kuluu_render::input_mode::SubTargetState {
        let action = kuluu_render::input_mode::SubTargetAction::Trade {
            return_root_cursor: 7,
        };
        let flags = kuluu_render::sub_target::action_flags(action);
        let mut st = kuluu_render::input_mode::SubTargetState::open(
            action,
            flags.0,
            InputMode::Menu(MenuStack::root()),
        );
        st.candidate = Some(candidate);
        st
    }

    fn pick(
        key: Key,
        st: &mut kuluu_render::input_mode::SubTargetState,
        ents: Vec<kuluu_snapshot::Entity>,
    ) -> (Option<InputMode>, Target, TradeState, Vec<String>) {
        let mut scene = SceneState::default();
        scene.snapshot.entities = ents.clone();
        let mut target = Target::default();
        let mut trade = TradeState::default();
        let next = handle_trade_pick_key(
            &key,
            &Bindings::default(),
            st,
            &mut scene,
            &ents,
            kuluu_snapshot::Vec3::default(),
            &mut target,
            &mut trade,
            &tokio::sync::mpsc::channel::<AgentCommand>(1).0,
            &mut PlayerTradeFlow::default(),
        );
        let toasts = scene.local_toasts.iter().map(|l| l.text.clone()).collect();
        (next, target, trade, toasts)
    }

    /// An in-range pick becomes the target and opens the pane.
    #[test]
    fn in_range_pick_targets_and_opens_the_pane() {
        let mut st = pick_state(9);
        let (next, target, trade, toasts) = pick(Key::Enter, &mut st, vec![npc_at(9, 3.8)]);
        assert!(matches!(next, Some(InputMode::Trade)));
        assert_eq!(target.id, Some(9));
        assert!(trade.open);
        assert_eq!((trade.target_id, trade.return_root_cursor), (9, Some(7)));
        assert!(toasts.is_empty());
    }

    /// 17f frames 10-12: an out-of-range pick becomes the target, refuses, and
    /// reopens the root on Trade.
    #[test]
    fn out_of_range_pick_refuses_with_the_root_on_trade() {
        let mut st = pick_state(9);
        let (next, target, trade, toasts) = pick(Key::Enter, &mut st, vec![npc_at(9, 8.9)]);
        let Some(InputMode::Menu(stack)) = next else {
            panic!("expected the root menu, got {next:?}");
        };
        let level = stack.current().unwrap();
        assert_eq!((level.kind, level.cursor), (MenuKind::Root, 7));
        assert_eq!(target.id, Some(9));
        assert!(!trade.open);
        assert_eq!(toasts, vec![TRADE_OUT_OF_RANGE.to_string()]);
    }

    /// Arrows leave the candidate; Tab cycles; Escape returns.
    #[test]
    fn tab_cycles_arrows_do_not_and_escape_returns() {
        let ents = vec![npc_at(9, 3.8), npc_at(8, 20.0)];
        let mut st = pick_state(9);
        let (next, ..) = pick(Key::ArrowDown, &mut st, ents.clone());
        assert!(next.is_none());
        assert_eq!(st.candidate, Some(9));
        let (next, ..) = pick(Key::Tab, &mut st, ents.clone());
        assert!(next.is_none());
        assert_eq!(st.candidate, Some(8));
        let (next, target, ..) = pick(Key::Escape, &mut st, ents);
        assert!(matches!(next, Some(InputMode::Menu(_))));
        assert_eq!(target.id, None);
    }

    /// 17f: OK on an empty offer is ignored silently; the pane stays on OK.
    #[test]
    fn ok_on_an_empty_offer_does_nothing() {
        let mut app = open_pane(TradeFocus::Ok, 0);
        press(&mut app, bevy::input::keyboard::KeyCode::Enter, Key::Enter);

        let trade = app.world().resource::<TradeState>();
        assert!(trade.open);
        assert_eq!(trade.focus, TradeFocus::Ok);
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
    }

    /// 17f: Escape parks on Cancel, a second Escape changes nothing, and only
    /// Enter on Cancel closes the pane.
    #[test]
    fn escape_parks_on_cancel_and_enter_closes() {
        let mut app = open_pane(TradeFocus::Slot(0), 2);
        press(
            &mut app,
            bevy::input::keyboard::KeyCode::Escape,
            Key::Escape,
        );
        let trade = app.world().resource::<TradeState>();
        assert!(trade.open);
        assert_eq!((trade.focus, trade.gil), (TradeFocus::Cancel, 2));

        press(
            &mut app,
            bevy::input::keyboard::KeyCode::Escape,
            Key::Escape,
        );
        assert!(app.world().resource::<TradeState>().open);

        press(&mut app, bevy::input::keyboard::KeyCode::Enter, Key::Enter);
        assert!(!app.world().resource::<TradeState>().open);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    fn root_menu_on_trade(app: &mut App) {
        let dynamic = kuluu_render::hud::menu::DynamicMenu::default();
        app.insert_resource(InputMode::Menu(root_on_trade(&dynamic)));
    }

    /// Root Enter goes through the shared dispatcher to this plugin in one
    /// frame. The same Enter does not also act in the new pane.
    #[test]
    fn root_enter_opens_the_pane_through_the_dispatcher() {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = trade_app(cmd_tx);
        root_menu_on_trade(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities = vec![npc_at(9, 4.0)];
        app.world_mut().resource_mut::<Target>().id = Some(9);
        press(&mut app, bevy::input::keyboard::KeyCode::Enter, Key::Enter);

        let trade = app.world().resource::<TradeState>();
        assert!(trade.open);
        assert_eq!((trade.target_id, trade.focus), (9, TradeFocus::Slot(0)));
        assert!(
            trade.picker.is_none(),
            "the opening Enter must not open the list"
        );
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Trade
        ));
    }

    /// Without TradeUiPlugin the root Trade row keeps its menu stub: no pane,
    /// no request storage, no panic.
    #[test]
    fn without_the_plugin_root_trade_keeps_the_menu_stub_out_of_chat() {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = cs_input_lock_tests::gate_app(cmd_tx);
        root_menu_on_trade(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities = vec![npc_at(9, 4.0)];
        app.world_mut().resource_mut::<Target>().id = Some(9);
        press(&mut app, bevy::input::keyboard::KeyCode::Enter, Key::Enter);

        assert!(app.world().get_resource::<TradeState>().is_none());
        assert!(app
            .world()
            .get_resource::<Messages<TradeRequest>>()
            .is_none());
        assert!(!matches!(
            app.world().resource::<InputMode>(),
            InputMode::Trade
        ));
        let toasts: Vec<_> = app
            .world()
            .resource::<SceneState>()
            .local_toasts
            .iter()
            .map(|l| l.text.clone())
            .collect();
        assert!(
            toasts.is_empty(),
            "the stub line must stay out of chat, got {toasts:?}"
        );
    }

    fn commands_on(target: u32) -> InputMode {
        let snapshot = kuluu_snapshot::SceneSnapshot {
            stage: kuluu_snapshot::Stage::InZone,
            self_char_id: Some(1),
            entities: vec![
                partner(),
                sub_target_pick_tests::ent(1, kuluu_snapshot::EntityKind::Pc, 0.0),
            ],
            ..Default::default()
        };
        let context = kuluu_render::hud::commands_context::CommandsContext::observe(
            &snapshot,
            Some(target),
            false,
            false,
        )
        .expect("the player is in a zone");
        InputMode::Menu(MenuStack::commands(context))
    }

    /// Trade in the Commands list asks the selected player and closes the list.
    #[test]
    fn a_commands_request_asks_the_player_and_closes_the_list() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        app.insert_resource(commands_on(PARTNER));
        app.world_mut()
            .resource_mut::<Messages<TradeRequest>>()
            .write(TradeRequest::Commands { target_id: PARTNER });
        app.update();

        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(AgentCommand::TradeRequest {
                target_id: PARTNER,
                target_index: 0x403,
            })
        ));
        assert!(!app.world().resource::<TradeState>().open);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    /// Trade in the Commands list on the pending requester accepts the offer
    /// with c2s 0x033 kind 0, posts no line, and closes the list.
    #[test]
    fn a_commands_request_accepts_the_pending_requester() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        player_trade(&mut app).request_from = Some(kuluu_snapshot::TradeParty {
            id: PARTNER,
            act_index: 0x403,
        });
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .local_toasts
            .clear();
        app.insert_resource(commands_on(PARTNER));
        app.world_mut()
            .resource_mut::<Messages<TradeRequest>>()
            .write(TradeRequest::Commands { target_id: PARTNER });
        app.update();

        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeRespond {
                response: kuluu_session::state::TradeResponse::Start
            }]
        );
        assert!(toasts(&app).is_empty());
        assert!(!app.world().resource::<TradeState>().open);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    /// Case 5: a pending offer wins over the selected target. Commands > Trade
    /// on another player sends 0x033 Start for the pending requester.
    #[test]
    fn a_commands_request_accepts_a_pending_offer_from_another_player() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .push(other_player());
        player_trade(&mut app).request_from = Some(kuluu_snapshot::TradeParty {
            id: PARTNER,
            act_index: 0x403,
        });
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .local_toasts
            .clear();
        let mode = commands_mode(&app, OTHER);
        app.insert_resource(mode);
        app.world_mut()
            .resource_mut::<Messages<TradeRequest>>()
            .write(TradeRequest::Commands { target_id: OTHER });
        app.update();

        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeRespond {
                response: kuluu_session::state::TradeResponse::Start
            }]
        );
        assert_eq!(
            app.world().resource::<PlayerTradeFlow>().partner_name,
            "Cleanup"
        );
        assert!(toasts(&app).is_empty());
        assert!(!app.world().resource::<TradeState>().open);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    /// Case 4: a pending requester that left view no longer accepts. Menu
    /// Trade sends a fresh request (0x032) to the selected target.
    #[test]
    fn a_stale_pending_requester_sends_a_fresh_request() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        player_trade(&mut app).request_from = Some(kuluu_snapshot::TradeParty {
            id: 99,
            act_index: 0x499,
        });
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .local_toasts
            .clear();
        app.insert_resource(commands_on(PARTNER));
        app.world_mut()
            .resource_mut::<Messages<TradeRequest>>()
            .write(TradeRequest::Commands { target_id: PARTNER });
        app.update();

        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeRequest {
                target_id: PARTNER,
                target_index: 0x403
            }]
        );
        assert_eq!(toasts(&app), vec!["You offer to trade with Cleanup."]);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));

        // A typed `/trade` after the stale offer sends the same request.
        typed_request(&mut app, PARTNER);
        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeRequest {
                target_id: PARTNER,
                target_index: 0x403
            }]
        );
    }

    /// Case 1: typed `/trade` sends no trade packet while an offer is pending.
    #[test]
    fn typed_trade_with_a_pending_offer_sends_nothing() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .push(other_player());
        player_trade(&mut app).request_from = Some(kuluu_snapshot::TradeParty {
            id: PARTNER,
            act_index: 0x403,
        });
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .local_toasts
            .clear();
        for target_id in [PARTNER, OTHER] {
            typed_request(&mut app, target_id);
            assert!(cmd_rx.try_recv().is_err());
            assert!(toasts(&app).is_empty());
            assert!(!app.world().resource::<TradeState>().open);
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::World
            ));
        }
    }

    /// A request for a target the list was not opened on, or for the player's
    /// own character, sends nothing and leaves the list open.
    #[test]
    fn a_commands_request_for_another_target_or_for_self_does_nothing() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(1);
            scene.snapshot.entities.push(sub_target_pick_tests::ent(
                1,
                kuluu_snapshot::EntityKind::Pc,
                0.0,
            ));
        }
        for (listed, requested) in [(1, PARTNER), (1, 1)] {
            app.insert_resource(commands_on(listed));
            app.world_mut()
                .resource_mut::<Messages<TradeRequest>>()
                .write(TradeRequest::Commands {
                    target_id: requested,
                });
            app.update();
            assert!(cmd_rx.try_recv().is_err());
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::Menu(_)
            ));
        }
    }

    fn typed_request(app: &mut App, target_id: u32) {
        app.insert_resource(InputMode::World);
        app.world_mut()
            .resource_mut::<Messages<TradeRequest>>()
            .write(TradeRequest::Typed { target_id });
        app.update();
    }

    /// A bare `/trade` on the selected player offers from the world and stays
    /// there; another player or a non-player target does nothing.
    #[test]
    fn typed_trade_offers_to_the_selected_player() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        typed_request(&mut app, PARTNER);
        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeRequest {
                target_id: PARTNER,
                target_index: 0x403
            }]
        );
        assert_eq!(toasts(&app), vec!["You offer to trade with Cleanup."]);
        assert!(!app.world().resource::<TradeState>().open);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));

        let mut npc = npc_at(9, 1.0);
        npc.name = Some("Anieuvansand".into());
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .push(npc);
        typed_request(&mut app, 9);
        assert!(cmd_rx.try_recv().is_err());
        assert_eq!(
            app.world()
                .resource::<SceneState>()
                .local_toasts
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>(),
            vec!["You offer to trade with Cleanup."]
        );
    }

    /// A line typed in a fight can reach the trade owner after the engaged list is back.
    #[test]
    fn typed_trade_offers_over_the_engaged_list_and_leaves_it_open() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        app.insert_resource(super::super::world_commands::fixture::engaged_list());
        app.world_mut()
            .resource_mut::<Messages<TradeRequest>>()
            .write(TradeRequest::Typed { target_id: PARTNER });
        app.update();
        assert_eq!(
            dialog_esc_gate_tests::drain(&mut cmd_rx),
            vec![AgentCommand::TradeRequest {
                target_id: PARTNER,
                target_index: 0x403
            }]
        );
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Menu(stack) if stack.is_engaged_list()
        ));
    }

    /// The server's kind 4-8 refusal prints the red refusal line and opens no
    /// window; kind 6 prints nothing.
    #[test]
    fn a_refused_offer_prints_the_refusal_and_opens_no_window() {
        for (close, expected) in [
            (
                kuluu_snapshot::TradeClose::Refused,
                Some("You cannot trade with Cleanup at this time."),
            ),
            (kuluu_snapshot::TradeClose::Silent, None),
        ] {
            let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
            let mut app = player_app(cmd_tx);
            typed_request(&mut app, PARTNER);
            app.world_mut()
                .resource_mut::<SceneState>()
                .local_toasts
                .clear();
            {
                let mut trade = player_trade(&mut app);
                trade.last_close = Some((
                    kuluu_snapshot::TradeParty {
                        id: PARTNER,
                        act_index: 0x403,
                    },
                    close,
                ));
                trade.close_seq += 1;
            }
            app.update();
            app.update();
            assert!(!app.world().resource::<TradeState>().open);
            assert!(matches!(
                app.world().resource::<InputMode>(),
                InputMode::World
            ));
            let lines = toasts(&app);
            match expected {
                Some(line) => assert_eq!(lines, vec![line.to_string()]),
                None => assert!(lines.is_empty(), "kind 6 prints nothing, got {lines:?}"),
            }
        }
    }

    /// Cancel away from the partner: the mover returns to its menu with the
    /// range line, the stayer's pane closes to the world with the same line.
    #[test]
    fn an_out_of_range_cancel_returns_to_the_world_or_menu() {
        for mover in [true, false] {
            let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
            let mut app = player_app(cmd_tx);
            app.world_mut().resource_mut::<PlayerTradeFlow>().origin =
                Some(PlayerTradeOrigin::Root { cursor: 7 });
            open_player_pane(&mut app);
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                if mover {
                    scene.snapshot.self_pos.pos = kuluu_snapshot::Vec3 {
                        x: 10.0,
                        y: 0.0,
                        z: 0.0,
                    };
                } else {
                    scene.snapshot.entities[0].pos = kuluu_snapshot::Vec3 {
                        x: 10.0,
                        y: 0.0,
                        z: 0.0,
                    };
                }
            }
            app.update();
            {
                let mut trade = player_trade(&mut app);
                trade.partner = None;
                trade.last_close = Some((
                    kuluu_snapshot::TradeParty {
                        id: PARTNER,
                        act_index: 0x403,
                    },
                    kuluu_snapshot::TradeClose::Cancelled,
                ));
                trade.close_seq += 1;
            }
            app.update();
            app.update();
            assert!(!app.world().resource::<TradeState>().open);
            if mover {
                assert!(matches!(
                    app.world().resource::<InputMode>(),
                    InputMode::Menu(s) if s.current().unwrap().kind == MenuKind::Root
                        && s.current().unwrap().cursor == 7
                ));
            } else {
                assert!(matches!(
                    app.world().resource::<InputMode>(),
                    InputMode::World
                ));
            }
            assert_eq!(toasts(&app), vec!["Target out of range.".to_string()]);
        }
    }

    fn commands_on_partner(app: &App) -> PlayerTradeOrigin {
        let snapshot = app.world().resource::<SceneState>().snapshot.clone();
        let context = kuluu_render::hud::commands_context::CommandsContext::observe(
            &snapshot,
            Some(PARTNER),
            false,
            false,
        )
        .expect("the player is in a zone");
        PlayerTradeOrigin::Commands(context)
    }

    fn commands_cursor(app: &App) -> usize {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => {
                assert!(stack.commands.is_some());
                stack.current().unwrap().cursor
            }
            other => panic!("expected the Commands menu, got {other:?}"),
        }
    }

    /// A zone change during a trade prints the red refusal and returns to the
    /// untargeted Commands list on the origin row, clamped to the shorter
    /// list: targeted Trade row 5 lands on Items, row 4 (20261128 trade_cancel
    /// zone case; paired check 2026-12-20).
    #[test]
    fn a_zone_change_during_a_trade_refuses_and_reopens_commands() {
        for (origin, expected_row) in [("commands", 4), ("root", 4)] {
            let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
            let mut app = player_app(cmd_tx);
            let origin = if origin == "commands" {
                commands_on_partner(&app)
            } else {
                PlayerTradeOrigin::Root { cursor: 7 }
            };
            app.world_mut().resource_mut::<PlayerTradeFlow>().origin = Some(origin);
            open_player_pane(&mut app);
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.zone_generation += 1;
                scene.snapshot.player_trade.partner = None;
            }
            app.update();
            app.update();
            assert!(!app.world().resource::<TradeState>().open);
            assert_eq!(commands_cursor(&app), expected_row);
            assert_eq!(
                toasts(&app),
                vec!["You cannot trade with Cleanup at this time.".to_string()]
            );
        }
    }

    /// The partner zoning closes the pane to the untargeted Commands list on
    /// the clamped origin row (paired check 2026-12-20).
    #[test]
    fn a_partner_zone_during_a_trade_keeps_the_origin_commands_row() {
        for (origin, expected_row) in [("commands", 4), ("root", 4)] {
            let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
            let mut app = player_app(cmd_tx);
            let origin = if origin == "commands" {
                commands_on_partner(&app)
            } else {
                PlayerTradeOrigin::Root { cursor: 7 }
            };
            app.world_mut().resource_mut::<PlayerTradeFlow>().origin = Some(origin);
            open_player_pane(&mut app);
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.entities.clear();
                let mut trade = player_trade(&mut app);
                trade.partner = None;
                trade.last_close = Some((
                    kuluu_snapshot::TradeParty {
                        id: PARTNER,
                        act_index: 0x403,
                    },
                    kuluu_snapshot::TradeClose::Cancelled,
                ));
                trade.close_seq += 1;
            }
            app.update();
            app.update();
            assert!(!app.world().resource::<TradeState>().open);
            assert_eq!(commands_cursor(&app), expected_row);
            assert_eq!(
                toasts(&app),
                vec!["You cannot trade with Cleanup at this time.".to_string()]
            );
        }
    }

    /// A player pane with no server partner is stale: Escape drops it to the
    /// world instead of parking on Cancel.
    #[test]
    fn escape_drops_a_stale_player_pane() {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = player_app(cmd_tx);
        *app.world_mut().resource_mut::<TradeState>() =
            TradeState::open_player(PARTNER, PlayerTradeOrigin::World);
        app.insert_resource(InputMode::Trade);
        press(
            &mut app,
            bevy::input::keyboard::KeyCode::Escape,
            Key::Escape,
        );
        assert!(!app.world().resource::<TradeState>().open);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
    }
}
