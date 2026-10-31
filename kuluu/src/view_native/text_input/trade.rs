//! Trade (17f): the pane's keys, the root and target-action requests, the
//! target pick, and NPC submission. kuluu-render's `TradePanelPlugin` draws the
//! pane and closes it on zone change, target loss, or range loss.

use super::*;

use kuluu_render::hud::trade::{TradePanelPlugin, TradeRequest, TradeState, TRADE_OUT_OF_RANGE};

/// The Trade owner. Without it the root Trade row keeps its menu stub and the
/// target-action Trade row reports that Trade is not available.
pub struct TradeUiPlugin;

impl Plugin for TradeUiPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.add_plugins(TradePanelPlugin {
            spawn_schedule: OnEnter(AppPhase::InGame),
        })
        .add_message::<TradeRequest>()
        .add_systems(
            Update,
            // After the shared dispatcher, which skips the open pane and the
            // target pick. Keys go first, so the key that opens Trade does not
            // also act in the pane.
            (trade_key_system, trade_request_system)
                .chain()
                .after(super::text_input_system)
                .before(super::mouse_nav_dispatch_system)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), release_trade);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn trade_key_system(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    cmd_tx: Res<CommandTx>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
    mut mode: ResMut<InputMode>,
    mut target: ResMut<Target>,
    mut scene_state: ResMut<SceneState>,
    mut trade: ResMut<TradeState>,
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
        let next = match &mut *mode {
            InputMode::TargetAction(_) if trade.open => handle_trade_key(
                &ev.logical_key,
                &bindings,
                &mut trade,
                &mut scene_state,
                &entities,
                &cmd_tx.0,
            ),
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
                    &mut target,
                    &mut trade,
                )
            }
            _ => continue,
        };
        if let Some(next) = next {
            *mode = next;
        }
    }
}

pub(super) fn trade_request_system(
    mut requests: MessageReader<TradeRequest>,
    mut mode: ResMut<InputMode>,
    target: Res<Target>,
    mut scene_state: ResMut<SceneState>,
    mut trade: ResMut<TradeState>,
) {
    for request in requests.read() {
        match *request {
            TradeRequest::Root { return_root_cursor } => {
                let InputMode::Menu(stack) = &*mode else {
                    continue;
                };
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
                ) {
                    *mode = next;
                }
            }
            // The pane opens over the target-action menu, as before.
            TradeRequest::TargetAction { target_id } => {
                if matches!(*mode, InputMode::TargetAction(_)) {
                    *trade = TradeState::open(target_id);
                }
            }
        }
    }
}

/// Leaving the game drops any offer, so the next session starts closed.
fn release_trade(mut trade: ResMut<TradeState>) {
    trade.reset();
}

/// Root Command menu "Trade" (17f): with a current target, in range opens the pane
/// directly and out of range keeps the root open with the refusal line. Without a
/// target it opens sub-target selection on the nearest NPC (zdd12-subtarget).
#[allow(clippy::too_many_arguments)]
pub(super) fn answer_root_trade(
    stack: &MenuStack,
    return_root_cursor: usize,
    current_target: Option<u32>,
    entities: &[kuluu_snapshot::Entity],
    self_pos: kuluu_snapshot::Vec3,
    trade_state: &mut TradeState,
    scene_state: &mut SceneState,
) -> Option<InputMode> {
    use kuluu_snapshot::EntityKind;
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
    *trade_state = TradeState {
        return_root_cursor: Some(return_root_cursor),
        ..TradeState::open(target.id)
    };
    Some(InputMode::TargetAction(Default::default()))
}

/// Root Trade's target pick (zdd12-subtarget-20261030): Tab cycles while the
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
    if !kuluu_render::hud::trade::within_trade_range(self_pos, ent.pos) {
        push_system_chat_line(scene_state, TRADE_OUT_OF_RANGE.into());
        let mut stack = MenuStack::root();
        if let Some(level) = stack.current_mut() {
            level.cursor = return_root_cursor;
        }
        return Some(InputMode::Menu(stack));
    }
    *trade_state = kuluu_render::hud::trade::TradeState {
        return_root_cursor: Some(return_root_cursor),
        ..kuluu_render::hud::trade::TradeState::open(ent.id)
    };
    Some(InputMode::TargetAction(Default::default()))
}

pub(super) const TRADE_SUBMIT_UNSUPPORTED: &str =
    "[trade] Player trade is not supported yet; nothing was sent";

pub(super) const TRADE_SUBMIT_NOT_QUEUED: &str =
    "[trade] The offer could not be sent; nothing was traded";

pub(super) fn handle_trade_key(
    key: &Key,
    bindings: &Bindings,
    trade_state: &mut kuluu_render::hud::trade::TradeState,
    scene_state: &mut SceneState,
    entities: &[kuluu_snapshot::Entity],
    cmd_tx: &Sender<AgentCommand>,
) -> Option<InputMode> {
    use kuluu_render::hud::trade::{self, TradeFocus};

    if let Some(spinner) = trade_state.selector.as_mut() {
        if bindings.matches_logical(Action::NavConfirm, key) {
            trade::gil_confirm(trade_state);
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

    if trade_state.picker.is_some() {
        let rows = trade::trade_item_rows(&scene_state.snapshot);
        if bindings.matches_logical(Action::NavUp, key) {
            trade::picker_up(trade_state);
        } else if bindings.matches_logical(Action::NavDown, key) {
            trade::picker_down(trade_state, &rows);
        } else if bindings.matches_logical(Action::NavConfirm, key) {
            trade::picker_confirm(trade_state, &rows);
        } else if bindings.matches_logical(Action::NavCancel, key) {
            // Escape leaves the list; the slot keeps its item (17f frame 74).
            trade_state.picker = None;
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
            TradeFocus::Slot(_) => {
                let rows = trade::trade_item_rows(&scene_state.snapshot);
                trade::open_picker(trade_state, &rows);
                None
            }
            // The reference ignores OK on an empty offer (17f).
            TradeFocus::Ok if trade_state.is_empty_offer() => None,
            TradeFocus::Ok => {
                let npc = entities.iter().find(|e| {
                    e.id == trade_state.target_id
                        && matches!(e.kind, kuluu_snapshot::EntityKind::Npc)
                });
                let Some(npc) = npc else {
                    // Player exchange is unobserved (kuluu-next-zdd.10); keep the offer open.
                    push_system_chat_line(scene_state, TRADE_SUBMIT_UNSUPPORTED.into());
                    return None;
                };
                let command = AgentCommand::NpcTrade {
                    target_id: npc.id,
                    target_index: npc.act_index,
                    offer: trade::npc_offer_entries(trade_state),
                };
                if let Err(err) = cmd_tx.try_send(command) {
                    tracing::warn!(error = %err, "npc trade not queued");
                    push_system_chat_line(scene_state, TRADE_SUBMIT_NOT_QUEUED.into());
                    return None;
                }
                // The reference closes the pane at once, with no pending state or
                // chat line; any result arrives as server events (zdd.10).
                Some(trade::close_to_return_mode(trade_state))
            }
            TradeFocus::Cancel => Some(trade::close_to_return_mode(trade_state)),
        }
    } else if bindings.matches_logical(Action::NavCancel, key) {
        // Escape parks on Cancel and never closes the pane (17f); Enter on Cancel closes.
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
    use kuluu_render::hud::trade::{TradeFocus, TradeSlotItem};

    /// The shared dispatcher plus this plugin's key and request systems, as
    /// TradeUiPlugin orders them.
    fn trade_app(cmd_tx: tokio::sync::mpsc::Sender<AgentCommand>) -> App {
        let mut app = cs_input_lock_tests::gate_app(cmd_tx);
        app.add_message::<TradeRequest>()
            .init_resource::<TradeState>()
            .add_systems(
                Update,
                (trade_key_system, trade_request_system)
                    .chain()
                    .after(text_input_system),
            );
        app
    }

    #[test]
    fn ok_on_a_player_target_reports_unsupported_and_keeps_the_offer_open() {
        let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = trade_app(cmd_tx);
        app.insert_resource(InputMode::TargetAction(Default::default()));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities = vec![sub_target_pick_tests::ent(
            0x0100_0001,
            kuluu_snapshot::EntityKind::Pc,
            1.0,
        )];
        app.insert_resource(TradeState {
            open: true,
            target_id: 0x0100_0001,
            gil: 50,
            focus: TradeFocus::Ok,
            ..Default::default()
        });
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: bevy::input::keyboard::KeyCode::Enter,
                logical_key: Key::Enter,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        app.update();

        let trade = app.world().resource::<TradeState>();
        assert!(
            trade.open,
            "the offer must stay open after an unsupported submit"
        );
        assert_eq!((trade.gil, trade.focus), (50, TradeFocus::Ok));
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::TargetAction(_)
        ));
        assert!(dialog_esc_gate_tests::drain(&mut cmd_rx).is_empty());
        let toasts: Vec<_> = app
            .world()
            .resource::<SceneState>()
            .local_toasts
            .iter()
            .map(|l| l.text.clone())
            .collect();
        assert_eq!(toasts, vec![TRADE_SUBMIT_UNSUPPORTED.to_string()]);
    }

    fn npc_offer_pane(cmd_tx: tokio::sync::mpsc::Sender<AgentCommand>) -> App {
        let mut app = trade_app(cmd_tx);
        app.insert_resource(InputMode::TargetAction(Default::default()));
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
            .map(|l| l.text.clone())
            .collect();
        assert_eq!(toasts, vec![TRADE_SUBMIT_NOT_QUEUED.to_string()]);
    }

    fn open_pane(focus: TradeFocus, gil: u32) -> App {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = trade_app(cmd_tx);
        app.insert_resource(InputMode::TargetAction(Default::default()));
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
        let next = answer_root_trade(
            &stack,
            row,
            target,
            entities,
            kuluu_snapshot::Vec3::default(),
            &mut trade,
            &mut scene,
        );
        let toasts = scene.local_toasts.iter().map(|l| l.text.clone()).collect();
        (next, trade, toasts)
    }

    /// 17f: root Trade on an in-range current target opens the pane directly.
    #[test]
    fn root_trade_opens_the_pane_for_an_in_range_target() {
        let (next, trade, toasts) = confirm_root_trade(Some(9), &[npc_at(9, 4.67)]);
        assert!(matches!(next, Some(InputMode::TargetAction(_))));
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

    /// zdd12 frame 02: root Trade without a target picks the nearest NPC.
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
        );
        let toasts = scene.local_toasts.iter().map(|l| l.text.clone()).collect();
        (next, target, trade, toasts)
    }

    /// zdd12 frames 03-04: an in-range pick becomes the target and opens the pane.
    #[test]
    fn in_range_pick_targets_and_opens_the_pane() {
        let mut st = pick_state(9);
        let (next, target, trade, toasts) = pick(Key::Enter, &mut st, vec![npc_at(9, 3.8)]);
        assert!(matches!(next, Some(InputMode::TargetAction(_))));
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

    /// zdd12 frames 10-12: arrows leave the candidate; Tab cycles; Escape returns.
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
            InputMode::TargetAction(_)
        ));
    }

    /// Without TradeUiPlugin the root Trade row keeps its menu stub: no pane,
    /// no request storage, no panic.
    #[test]
    fn without_the_plugin_root_trade_keeps_the_menu_stub() {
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
            InputMode::TargetAction(_)
        ));
        let toasts: Vec<_> = app
            .world()
            .resource::<SceneState>()
            .local_toasts
            .iter()
            .map(|l| l.text.clone())
            .collect();
        assert!(
            toasts.iter().any(|t| t.contains("Trade")),
            "expected the menu stub line, got {toasts:?}"
        );
    }

    /// The target-action menu's Trade row opens the pane over that menu.
    #[test]
    fn target_action_request_opens_the_pane() {
        let (cmd_tx, _cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(4);
        let mut app = trade_app(cmd_tx);
        app.insert_resource(InputMode::TargetAction(Default::default()));
        app.world_mut()
            .resource_mut::<Messages<TradeRequest>>()
            .write(TradeRequest::TargetAction { target_id: 9 });
        app.update();

        let trade = app.world().resource::<TradeState>();
        assert!(trade.open);
        assert_eq!(trade.target_id, 9);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::TargetAction(_)
        ));
    }
}
