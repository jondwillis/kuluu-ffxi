use super::*;

use kuluu_render::hud::bazaar_view::BazaarScreenState;
use kuluu_render::hud::check_view::{self, CheckTarget};

/// Owns the Check and Bazaar window keys and keeps both windows in step with
/// the server ([`bazaar_mode_sync_system`]). The HUD keeps [`CheckTarget`]
/// and [`BazaarScreenState`]; the presentation plugins draw them. Without
/// this plugin `/check` still opens the window and its keys do nothing.
pub struct CheckBazaarInputPlugin;

impl Plugin for CheckBazaarInputPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<WorldKeyClaims>()
            .init_resource::<CheckTarget>()
            .init_resource::<BazaarScreenState>()
            .add_systems(
                Update,
                (
                    bazaar_mode_sync_system.before(handle_input_system),
                    check_bazaar_input_system
                        .after(handle_input_system)
                        .before(super::text_input_system),
                )
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

fn check_bazaar_input_system(
    mut events: KeyEventStreams,
    mut claims: ResMut<WorldKeyClaims>,
    bindings: Res<Bindings>,
    cmd_tx: Res<CommandTx>,
    mut mode: ResMut<InputMode>,
    mut check: ResMut<CheckTarget>,
    mut screen: ResMut<BazaarScreenState>,
    mut scene_state: ResMut<SceneState>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    for key in keys {
        let next = match *mode {
            InputMode::Check => handle_check_key(
                &key,
                &bindings,
                &mut check,
                &mut screen,
                &scene_state,
                &cmd_tx.0,
            ),
            InputMode::Bazaar => {
                handle_bazaar_key(&key, &bindings, &mut screen, &mut scene_state, &cmd_tx.0)
            }
            _ => return,
        };
        claims.claim(&key);
        if let Some(next) = next {
            *mode = next;
        }
    }
}

/// Keeps the Check/Bazaar windows in step with the server:
/// - leaving `Bazaar` when the browsed bazaar disappears (s2c 0x107, or its last
///   row selling out). Only the `Some → None` edge closes it, so the mode
///   survives the gap between our c2s 0x105 and the first row arriving.
/// - keeping the row cursor inside a list the server shrinks under us.
/// - closing both windows on a zone change, since the checked PC and their
///   bazaar are entities of the zone we just left. A zone change is not an
///   `AppPhase` transition, so no state-exit cleanup fires for us (kuluu-oe8y).
pub fn bazaar_mode_sync_system(
    state: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    mut screen: ResMut<BazaarScreenState>,
    mut check: ResMut<CheckTarget>,
    mut was_open: Local<bool>,
    mut last_zone: Local<Option<u16>>,
) {
    let zone = state.snapshot.zone_id;
    if zone.is_some() && *last_zone != zone {
        let zoned = last_zone.is_some();
        *last_zone = zone;
        if zoned {
            screen.reset();
            check.close();
            if matches!(*mode, InputMode::Check | InputMode::Bazaar) {
                *mode = InputMode::World;
            }
        }
    }

    let open = state.snapshot.bazaar.is_some();
    if matches!(*mode, InputMode::Bazaar) {
        if *was_open && !open {
            screen.reset();
            *mode = InputMode::Check;
        } else if let Some(view) = state.snapshot.bazaar.as_ref() {
            screen.clamp(view.items.len());
        }
    }
    *was_open = open;
}

/// Keyboard handling for the /check window: the equipment grid cursor plus the
/// View Wares entry.
pub(super) fn handle_check_key(
    key: &Key,
    bindings: &Bindings,
    check: &mut CheckTarget,
    screen: &mut BazaarScreenState,
    scene_state: &SceneState,
    cmd_tx: &Sender<AgentCommand>,
) -> Option<InputMode> {
    let Some(target_id) = check.target_id else {
        check.close();
        return Some(InputMode::World);
    };
    let snap = &scene_state.snapshot;
    let wares_enabled = check_view::wares_enabled(snap, target_id);

    for (action, dx, dy) in [
        (Action::NavUp, 0, -1),
        (Action::NavDown, 0, 1),
        (Action::NavLeft, -1, 0),
        (Action::NavRight, 1, 0),
    ] {
        if bindings.matches_logical(action, key) {
            check.move_focus(dx, dy, wares_enabled);
            return None;
        }
    }

    if bindings.matches_logical(Action::NavCancel, key) {
        return Some(check.cancel());
    }

    if !bindings.matches_logical(Action::NavConfirm, key) {
        return None;
    }
    if !check.on_wares || !wares_enabled {
        return None;
    }
    let target_index = snap
        .entities
        .iter()
        .find(|e| e.id == target_id)
        .map(|e| e.act_index)?;
    let _ = cmd_tx.try_send(AgentCommand::OpenBazaar {
        target_id,
        target_index,
    });
    screen.reset();
    Some(InputMode::Bazaar)
}

/// Keyboard handling for the browsed bazaar's wares list.
pub(super) fn handle_bazaar_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut BazaarScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
) -> Option<InputMode> {
    let Some(view) = scene_state.snapshot.bazaar.clone() else {
        return Some(InputMode::Check);
    };

    // Retail asks "Purchase N x for Y gil?" in chat before sending the buy.
    if let Some(buy) = screen.pending {
        if bindings.matches_logical(Action::NavConfirm, key) {
            screen.pending = None;
            let _ = cmd_tx.try_send(AgentCommand::BuyBazaarItem {
                index: buy.index,
                quantity: buy.quantity,
            });
            return None;
        }
        if bindings.matches_logical(Action::NavCancel, key) {
            screen.pending = None;
        }
        return None;
    }

    // Quantity picker for the focused stack.
    if let Some(spinner) = screen.quantity.as_mut() {
        if bindings.matches_logical(Action::NavConfirm, key) {
            let quantity = spinner.confirm();
            if let Some(entry) = view.items.get(screen.cursor).copied() {
                let buy = screen.stage_purchase(&entry, quantity);
                push_purchase_prompt(scene_state, buy);
            } else {
                screen.quantity = None;
            }
            return None;
        }
        if bindings.matches_logical(Action::NavCancel, key) {
            screen.quantity = None;
            return None;
        }
        spinner_nav(spinner, key, bindings);
        return None;
    }

    if bindings.matches_logical(Action::NavUp, key) {
        screen.move_cursor(-1, view.items.len());
        return None;
    }
    if bindings.matches_logical(Action::NavDown, key) {
        screen.move_cursor(1, view.items.len());
        return None;
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        let _ = cmd_tx.try_send(AgentCommand::CloseBazaar);
        screen.reset();
        return Some(InputMode::Check);
    }
    if !bindings.matches_logical(Action::NavConfirm, key) {
        return None;
    }
    let entry = *view.items.get(screen.cursor)?;
    match BazaarScreenState::begin_quantity(&entry) {
        Some(spinner) => screen.quantity = Some(spinner),
        None => {
            let buy = screen.stage_purchase(&entry, 1);
            push_purchase_prompt(scene_state, buy);
        }
    }
    None
}

/// The retail prompt line; confirm sends the buy, cancel drops it.
fn push_purchase_prompt(
    scene_state: &mut SceneState,
    buy: kuluu_render::hud::bazaar_view::PendingBuy,
) {
    let name = kuluu_render::hud::bazaar_view::item_name(buy.item_no, None);
    push_system_chat_line(
        scene_state,
        kuluu_render::hud::bazaar_view::purchase_prompt(&name, buy.quantity, buy.total_gil),
    );
}

#[cfg(test)]
mod check_return_tests {
    use super::*;
    use kuluu_render::input_mode::MenuStack;

    #[test]
    fn check_and_its_caller_each_consume_one_escape() {
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        let mut app = super::super::cs_input_lock_tests::gate_app(tx);
        app.add_systems(Update, check_bazaar_input_system.before(text_input_system));
        app.world_mut()
            .resource_mut::<CheckTarget>()
            .open_from_commands(14, true, &MenuStack::root());
        app.insert_resource(InputMode::Check);

        for expect_menu in [true, false] {
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::Escape,
                logical_key: Key::Escape,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            app.update();
            let mode = app.world().resource::<InputMode>();
            assert!(matches!(
                (expect_menu, mode),
                (true, InputMode::Menu(_)) | (false, InputMode::World)
            ));
        }
    }

    #[test]
    fn seller_despawn_closes_wares_and_its_purchase_prompt() {
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        let mut app = super::super::cs_input_lock_tests::gate_app(tx);
        app.add_systems(Update, bazaar_mode_sync_system);
        app.world_mut().resource_mut::<SceneState>().snapshot.bazaar =
            Some(kuluu_snapshot::BazaarView {
                seller_id: 0xCAFE,
                seller_name: "Aliya".into(),
                items: vec![kuluu_snapshot::BazaarEntry {
                    index: 25,
                    item_no: 4096,
                    quantity: 12,
                    price: 50,
                    tax_rate: 0,
                }],
            });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Bazaar;
        app.world_mut().resource_mut::<BazaarScreenState>().pending =
            Some(kuluu_render::hud::bazaar_view::PendingBuy {
                index: 25,
                item_no: 4096,
                quantity: 1,
                total_gil: 5,
            });
        app.update();
        assert!(app
            .world()
            .resource::<BazaarScreenState>()
            .pending
            .is_some());

        app.world_mut().resource_mut::<SceneState>().snapshot.bazaar = None;
        app.update();
        let screen = app.world().resource::<BazaarScreenState>();
        assert!(screen.pending.is_none(), "the purchase prompt is dropped");
        assert_eq!(screen.cursor, 0);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Check
        ));
    }

    #[test]
    fn check_returns_to_its_caller_once() {
        let mut check = CheckTarget::default();
        let caller = MenuStack::root();
        check.open_from_commands(14, true, &caller);
        assert!(matches!(check.cancel(), InputMode::Menu(_)));
        assert!(!check.open);
        assert!(matches!(check.cancel(), InputMode::World));

        check.open_from_commands(14, true, &caller);
        check.open(14, true);
        assert!(matches!(check.cancel(), InputMode::World));
    }
}
