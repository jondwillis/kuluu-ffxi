use super::window_cues::{bazaar_cue, check_cue, WindowCues};
use super::*;

use crate::view_native::DatRootRes;
use ffxi_dat::sysmes::SysMesDat;
use kuluu_render::hud::bazaar_view::{self, BazaarPurchaseConfirm, BazaarScreenState, PendingBuy};
use kuluu_render::hud::check_view::{self, CheckTarget};
use kuluu_render::hud::item_dat_root::{ItemDatRoot, ItemIconCache};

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
            )
            .add_systems(OnExit(AppPhase::InGame), clear_check_bazaar);
    }
}

/// Leaving the game drops any open Check or Bazaar window and its pending buy.
fn clear_check_bazaar(mut check: ResMut<CheckTarget>, mut screen: ResMut<BazaarScreenState>) {
    check.close();
    screen.reset();
}

/// The windows the input keys move: the input mode, the Check target, the
/// wares list state, and the scene the windows read.
#[derive(SystemParam)]
struct CheckWindows<'w> {
    mode: ResMut<'w, InputMode>,
    check: ResMut<'w, CheckTarget>,
    screen: ResMut<'w, BazaarScreenState>,
    scene_state: ResMut<'w, SceneState>,
    cues: WindowCues<'w>,
}

/// The install tables the purchase prompt composes from.
#[derive(SystemParam)]
struct BazaarTables<'w> {
    dat_root: Option<Res<'w, DatRootRes>>,
    item_root: Option<Res<'w, ItemDatRoot>>,
    item_icons: Option<ResMut<'w, ItemIconCache>>,
}

fn check_bazaar_input_system(
    mut events: KeyEventStreams,
    mut claims: ResMut<WorldKeyClaims>,
    bindings: Res<Bindings>,
    cmd_tx: Res<CommandTx>,
    mut windows: CheckWindows,
    mut tables: BazaarTables,
    mut sysmes: Local<Option<Option<SysMesDat>>>,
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
        let check_before = windows.check.clone();
        let wares_before = windows.screen.clone();
        let in_bazaar = matches!(*windows.mode, InputMode::Bazaar);
        let next = match *windows.mode {
            InputMode::Check => handle_check_key(
                &key,
                &bindings,
                &mut windows.check,
                &mut windows.screen,
                &windows.scene_state,
                &cmd_tx.0,
            ),
            InputMode::Bazaar => handle_bazaar_key(
                &key,
                &bindings,
                &mut windows.screen,
                &mut windows.scene_state,
                &cmd_tx.0,
                &mut BazaarPrompt {
                    dat_root: tables.dat_root.as_deref(),
                    item_root: tables.item_root.as_deref(),
                    item_icons: tables.item_icons.as_deref_mut(),
                    sysmes: &mut sysmes,
                },
            ),
            _ => return,
        };
        let snapshot = &windows.scene_state.snapshot;
        windows.cues.report(if in_bazaar {
            bazaar_cue(&key, &bindings, &wares_before, &windows.screen, snapshot)
        } else {
            check_cue(&key, &bindings, &check_before, &windows.check, snapshot)
        });
        claims.claim(&key);
        if let Some(next) = next {
            *windows.mode = next;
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
    let wares_focusable = check_view::wares_focusable(snap, target_id);

    for (action, dx, dy) in [
        (Action::NavUp, 0, -1),
        (Action::NavDown, 0, 1),
        (Action::NavLeft, -1, 0),
        (Action::NavRight, 1, 0),
    ] {
        if bindings.matches_logical(action, key) {
            check.move_focus(dx, dy, wares_focusable);
            return None;
        }
    }

    if bindings.matches_logical(Action::NavCancel, key) {
        return Some(check.cancel());
    }

    if !bindings.matches_logical(Action::NavConfirm, key) {
        return None;
    }
    if !check.on_wares || !check_view::has_wares(snap, target_id) {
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

/// The install tables the purchase prompt composes from.
pub(super) struct BazaarPrompt<'a> {
    dat_root: Option<&'a DatRootRes>,
    item_root: Option<&'a ItemDatRoot>,
    item_icons: Option<&'a mut ItemIconCache>,
    sysmes: &'a mut Option<Option<SysMesDat>>,
}

/// Keyboard handling for the browsed bazaar's wares list.
pub(super) fn handle_bazaar_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut BazaarScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    prompt: &mut BazaarPrompt<'_>,
) -> Option<InputMode> {
    let Some(view) = scene_state.snapshot.bazaar.clone() else {
        return Some(InputMode::Check);
    };

    // The Buy/Cancel menu answers the purchase prompt. The reference starts
    // on Cancel, so confirming it sends nothing.
    if let Some(mut buy) = screen.pending {
        let row = usize::from(buy.confirm != BazaarPurchaseConfirm::Buy);
        if ConfirmShape::Stacked.after_key(row, bindings, key) != row {
            buy.confirm.toggle();
            screen.pending = Some(buy);
            return None;
        }
        if bindings.matches_logical(Action::NavConfirm, key) {
            screen.pending = None;
            if buy.confirm == BazaarPurchaseConfirm::Buy {
                let _ = cmd_tx.try_send(AgentCommand::BuyBazaarItem {
                    index: buy.index,
                    quantity: buy.quantity,
                });
            }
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
                push_purchase_prompt(scene_state, buy, prompt);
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
    // Reference observation (docs/two-client-social-paired-observations-20261128.json,
    // case bazaar): Enter on a row whose single-unit price exceeds Current Gil does nothing.
    let gil = kuluu_render::hud::delivery::current_gil(&scene_state.snapshot);
    if entry.total_price(1) > gil {
        return None;
    }
    match BazaarScreenState::begin_quantity(&entry) {
        Some(spinner) => screen.quantity = Some(spinner),
        None => {
            let buy = screen.stage_purchase(&entry, 1);
            push_purchase_prompt(scene_state, buy, prompt);
        }
    }
    None
}

/// The purchase prompt from system message 94, such as `Purchase a workshop
/// anvil for 7 gil?` with the item name green.
fn push_purchase_prompt(
    scene_state: &mut SceneState,
    buy: PendingBuy,
    prompt: &mut BazaarPrompt<'_>,
) {
    let Some(root) = prompt.dat_root.and_then(|r| r.0.as_deref()) else {
        return;
    };
    let (Some(item_root), Some(item_icons)) = (prompt.item_root, prompt.item_icons.as_deref_mut())
    else {
        return;
    };
    let Some(table) = item_icons.table(item_root) else {
        return;
    };
    let Some(sysmes) = prompt
        .sysmes
        .get_or_insert_with(|| SysMesDat::open(root))
        .as_mut()
    else {
        return;
    };
    if let Some(line) =
        bazaar_view::purchase_prompt_line(sysmes, &table, buy.item_no, buy.quantity, buy.total_gil)
    {
        scene_state.push_local_toast(line);
    }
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

    /// The `shopbuy` box: Buy stands over Cancel.
    #[test]
    fn left_and_right_leave_the_purchase_cursor_on_cancel() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut app = super::super::cs_input_lock_tests::gate_app(tx);
        app.add_systems(Update, check_bazaar_input_system);
        app.world_mut().resource_mut::<SceneState>().snapshot.bazaar =
            Some(kuluu_snapshot::BazaarView {
                seller_id: 0xCAFE,
                seller_name: "Aliya".into(),
                items: Vec::new(),
            });
        app.insert_resource(InputMode::Bazaar);
        app.world_mut().resource_mut::<BazaarScreenState>().pending = Some(PendingBuy {
            index: 25,
            item_no: 4096,
            quantity: 1,
            total_gil: 5,
            confirm: BazaarPurchaseConfirm::Cancel,
        });
        let mut confirm_after = |key: Key| {
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::Enter,
                logical_key: key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            app.update();
            app.world()
                .resource::<BazaarScreenState>()
                .pending
                .map(|buy| buy.confirm)
        };
        for (key, want) in [
            (Key::ArrowLeft, BazaarPurchaseConfirm::Cancel),
            (Key::ArrowRight, BazaarPurchaseConfirm::Cancel),
            (Key::ArrowUp, BazaarPurchaseConfirm::Buy),
            (Key::ArrowLeft, BazaarPurchaseConfirm::Buy),
            (Key::ArrowDown, BazaarPurchaseConfirm::Cancel),
        ] {
            assert_eq!(confirm_after(key.clone()), Some(want), "{key:?}");
        }
        assert!(rx.try_recv().is_err());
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
                confirm: BazaarPurchaseConfirm::Cancel,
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
    fn enter_on_view_wares_with_nothing_to_sell_leaves_the_check_window() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let mut app = super::super::cs_input_lock_tests::gate_app(tx);
        app.add_systems(Update, check_bazaar_input_system.before(text_input_system));
        let mut seller: kuluu_snapshot::Entity = serde_json::from_value(serde_json::json!({
            "id": 14,
            "act_index": 48,
            "kind": "pc",
            "name": null,
            "pos": { "x": 0.0, "y": 0.0, "z": 0.0 },
            "heading": 0,
            "hp_pct": null,
            "bt_target_id": 0,
        }))
        .unwrap();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .push(seller.clone());
        app.world_mut().resource_mut::<CheckTarget>().open(14, true);
        app.insert_resource(InputMode::Check);
        let enter = |app: &mut App| {
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::Enter,
                logical_key: Key::Enter,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            app.update();
        };

        enter(&mut app);
        assert!(rx.try_recv().is_err(), "no wares list is requested");
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Check
        ));
        assert!(app.world().resource::<CheckTarget>().on_wares);

        seller.char_flags.bazaar = true;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities = vec![seller];
        enter(&mut app);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::OpenBazaar { target_id: 14, .. })
        ));
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Bazaar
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

    fn bazaar_scene(gil: u32, price: u32, quantity: u32) -> SceneState {
        use kuluu_snapshot::{BazaarEntry, BazaarView, ContainerView, InventoryItem};
        let mut scene = SceneState::default();
        scene.snapshot.containers = vec![ContainerView {
            id: 0,
            capacity: 30,
            items: vec![InventoryItem {
                container: 0,
                index: 0,
                item_no: 1,
                quantity: gil,
                locked: false,
                unselectable: false,
                lock_flg: 0,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
                bazaar_price: 0,
            }],
        }];
        scene.snapshot.bazaar = Some(BazaarView {
            seller_id: 14,
            seller_name: "Seller".into(),
            items: vec![BazaarEntry {
                index: 1,
                item_no: 4096,
                quantity,
                price,
                tax_rate: 0,
            }],
        });
        scene
    }

    /// Enter on the wares list with no install tables loaded.
    fn enter_on_wares(
        bindings: &Bindings,
        screen: &mut BazaarScreenState,
        scene: &mut SceneState,
        tx: &Sender<AgentCommand>,
    ) -> Option<InputMode> {
        let mut sysmes = None;
        let mut prompt = BazaarPrompt {
            dat_root: None,
            item_root: None,
            item_icons: None,
            sysmes: &mut sysmes,
        };
        handle_bazaar_key(&Key::Enter, bindings, screen, scene, tx, &mut prompt)
    }

    #[test]
    fn enter_on_an_unaffordable_row_does_nothing() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let bindings = Bindings::default();
        let mut screen = BazaarScreenState::default();
        let mut scene = bazaar_scene(100, 500, 2);
        assert!(enter_on_wares(&bindings, &mut screen, &mut scene, &tx).is_none());
        assert!(screen.quantity.is_none(), "no quantity control opens");
        assert!(screen.pending.is_none(), "no purchase prompt is staged");
        assert!(rx.try_recv().is_err(), "no request reaches the server");
    }

    #[test]
    fn enter_on_an_affordable_row_opens_the_quantity_control() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let bindings = Bindings::default();
        let mut screen = BazaarScreenState::default();
        let mut scene = bazaar_scene(1000, 500, 2);
        assert!(enter_on_wares(&bindings, &mut screen, &mut scene, &tx).is_none());
        let spinner = screen.quantity.expect("affordable stack opens the picker");
        assert_eq!((spinner.value, spinner.cap), (1, 2));
        assert!(screen.pending.is_none());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn enter_on_an_unaffordable_single_item_does_not_stage_a_purchase() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let bindings = Bindings::default();
        let mut screen = BazaarScreenState::default();
        let mut scene = bazaar_scene(499, 500, 1);
        enter_on_wares(&bindings, &mut screen, &mut scene, &tx);
        assert!(screen.pending.is_none());
        assert!(rx.try_recv().is_err());
        assert!(scene.snapshot.chat.is_empty());
    }
}
