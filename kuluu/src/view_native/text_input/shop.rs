use super::*;

use tokio::sync::mpsc::error::TrySendError;

use kuluu_render::hud::digit_spinner::DigitSpinner;
use kuluu_render::hud::shop::{
    self, ShopFocus, ShopMode, ShopRegion, ShopRow, ShopRowActivated, ShopScreenState, SHOP_NO,
    VENDOR_RANGE_YALMS,
};

/// Owns the vendor shop window's mode reconciliation, key and pointer
/// actions, and logout cleanup (kuluu-next-7m8.5). The session keeps
/// appraisal and vendor packet state; the HUD keeps presentation. Without
/// this plugin the client never enters `InputMode::Shop`.
pub struct ShopUiPlugin;

impl Plugin for ShopUiPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<ShopScreenState>()
            .add_message::<ShopRowActivated>()
            .add_systems(
                Update,
                (
                    (shop_mode_sync_system, shop_mouse_activate_system)
                        .chain()
                        .after(super::event_map_sync_system)
                        .before(handle_input_system),
                    // After the shared dispatcher, which ignores Shop mode: a key that
                    // closes the shop must not reach world handling in the same frame.
                    shop_input_system
                        .after(super::text_input_system)
                        .before(super::auto_enter_cs_system),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset_shop_screen);
    }
}

/// Routes keys to the shop while its mode is active. Keys after the one that
/// closes the shop are dropped for that frame. The cutscene input lock keeps
/// priority: those keys belong to `DialogUiPlugin`.
fn shop_input_system(
    mut events: KeyEventStreams,
    mut mode: ResMut<InputMode>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
    bindings: Res<Bindings>,
    cmd_tx: Res<CommandTx>,
    mut scene_state: ResMut<SceneState>,
    mut screen: ResMut<ShopScreenState>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys = events.keyboard.read().chain(pad_synth.iter());
    if cutscene_mode.active && scene_state.snapshot.dialog.is_some() {
        return;
    }
    for ev in keys {
        if !matches!(*mode, InputMode::Shop) {
            return;
        }
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if let Some(next) = handle_shop_key(
            &ev.logical_key,
            &bindings,
            &mut screen,
            &mut scene_state,
            &cmd_tx.0,
        ) {
            *mode = next;
        }
    }
}

/// The shop window and its dismissal latch do not survive logout.
fn reset_shop_screen(mut mode: ResMut<InputMode>, mut screen: ResMut<ShopScreenState>) {
    if matches!(*mode, InputMode::Shop) {
        *mode = InputMode::World;
    }
    screen.reset();
}

/// Keeps the shop window in step with the world around it. The shop has no
/// close packet (research/XiPackets client 0x0082 is deprecated and GM-only),
/// so every exit is decided here:
/// - the window opens when the stock arrives and closes when it goes away;
/// - a zone change takes the vendor with it (the retail shop table lives in
///   GC_ZONE — research/XIClient GC_ZONE::gcShop), and a zone change is not an
///   `AppPhase` transition, so no state-exit cleanup fires for us (kuluu-oe8y).
///   The session reducer drops the old stock at the boundary, so a shop seen
///   after a zone change is a new vendor: the old window and its dismissal
///   latch retire, and the new stock opens normally (kuluu-next-7m7);
/// - walking out of the vendor's trigger range ends the conversation, at the
///   same distance LSB requires to start one
///   (vendor/server/src/map/packets/c2s/0x01a_action.cpp Trigger).
///
/// A shop that opens while another window owns the cursor waits behind it;
/// the window takes focus only from the world.
pub fn shop_mode_sync_system(
    state: Res<SceneState>,
    cmd_tx: Res<CommandTx>,
    mut mode: ResMut<InputMode>,
    mut screen: ResMut<ShopScreenState>,
    mut last_zone: Local<Option<u16>>,
) {
    let zone = state.snapshot.zone_id;
    let zoned = zone.is_some() && last_zone.is_some() && *last_zone != zone;
    if zone.is_some() {
        *last_zone = zone;
    }

    if zoned {
        screen.reset();
        if matches!(*mode, InputMode::Shop) {
            *mode = InputMode::World;
        }
    }

    let Some(shop) = state.snapshot.shop.as_ref() else {
        if screen.dismissed || matches!(*mode, InputMode::Shop) {
            screen.reset();
        }
        if matches!(*mode, InputMode::Shop) {
            *mode = InputMode::World;
        }
        return;
    };

    if screen.dismissed {
        if matches!(*mode, InputMode::Shop) {
            *mode = InputMode::World;
        }
        return;
    }

    if !matches!(*mode, InputMode::Shop) {
        if matches!(*mode, InputMode::World) {
            screen.reset();
            *mode = InputMode::Shop;
        }
        return;
    }

    if vendor_out_of_range(&state.snapshot, shop.vendor_id) {
        close_shop(&cmd_tx, &mut mode, &mut screen);
        return;
    }

    let len = shop::rows_for(screen.mode, &state.snapshot).len();
    screen.clamp(len);
}

/// A full queue leaves the window up so the next frame retries the close; a
/// closed queue means the session is gone and there is no vendor to tell.
fn close_shop(cmd_tx: &CommandTx, mode: &mut InputMode, screen: &mut ShopScreenState) {
    if let Err(TrySendError::Full(_)) = cmd_tx.0.try_send(AgentCommand::CloseShop) {
        return;
    }
    screen.dismiss();
    *mode = InputMode::World;
}

/// Submit one shop intent. A rejected submission is reported, and the caller
/// keeps the state that lets the player retry it (kuluu-next-v41).
fn submit(cmd_tx: &Sender<AgentCommand>, scene_state: &mut SceneState, cmd: AgentCommand) -> bool {
    let reason = match cmd_tx.try_send(cmd) {
        Ok(()) => return true,
        Err(TrySendError::Full(_)) => "the client is busy; try again",
        Err(TrySendError::Closed(_)) => "not connected",
    };
    push_system_chat_line(scene_state, format!("Shop request not sent: {reason}."));
    false
}

/// Whether the vendor has left the player's reach. A shop with no resolved
/// vendor (`vendor_id == 0`, e.g. one opened by a server-driven menu rather
/// than a Talk) has no anchor to measure against and stays open; a vendor
/// that despawned or fell out of the entity table counts as out of reach.
fn vendor_out_of_range(snap: &kuluu_snapshot::SceneSnapshot, vendor_id: u32) -> bool {
    if vendor_id == 0 {
        return false;
    }
    match snap.entities.iter().find(|e| e.id == vendor_id) {
        Some(vendor) => out_of_reach(snap.self_pos.pos, vendor.pos),
        None => true,
    }
}

fn out_of_reach(me: kuluu_snapshot::Vec3, vendor: kuluu_snapshot::Vec3) -> bool {
    let (dx, dy, dz) = (vendor.x - me.x, vendor.y - me.y, vendor.z - me.z);
    (dx * dx + dy * dy + dz * dz).sqrt() > VENDOR_RANGE_YALMS
}

/// A clicked or tapped row answers exactly as Enter would have on that row:
/// [`shop_mouse_hover_system`](kuluu_render::hud::shop::shop_mouse_hover_system)
/// has already put the cursor there.
pub fn shop_mouse_activate_system(
    mut activated: MessageReader<ShopRowActivated>,
    mut screen: ResMut<ShopScreenState>,
    mut scene_state: ResMut<SceneState>,
    cmd_tx: Res<CommandTx>,
) {
    for event in activated.read() {
        if scene_state.snapshot.shop.is_none() || screen.dismissed {
            continue;
        }
        let rows = shop::rows_for(screen.mode, &scene_state.snapshot);
        match (event.region, screen.focus) {
            (ShopRegion::Menu, ShopFocus::Menu) => screen.enter_list(),
            (ShopRegion::List, ShopFocus::List) => {
                activate_row(&mut screen, &mut scene_state, &cmd_tx.0, &rows)
            }
            (ShopRegion::Confirm, ShopFocus::Confirm) => {
                answer_confirm(&mut screen, &mut scene_state, &cmd_tx.0)
            }
            _ => {}
        }
    }
}

/// Keyboard handling for the shop window. Cancel unwinds exactly one level per
/// press — confirm box -> list -> Buy/Sell picker -> closed — matching how the
/// retail primitives nest (`shopmain` over `shopbuy`/`shopsell`).
fn handle_shop_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
) -> Option<InputMode> {
    if scene_state.snapshot.shop.is_none() || screen.dismissed {
        return Some(InputMode::World);
    }
    let rows = shop::rows_for(screen.mode, &scene_state.snapshot);

    match screen.focus {
        ShopFocus::Menu => handle_menu_key(key, bindings, screen, scene_state, cmd_tx),
        ShopFocus::List => {
            handle_list_key(key, bindings, screen, scene_state, cmd_tx, &rows);
            None
        }
        ShopFocus::Quantity => {
            handle_quantity_key(key, bindings, screen, scene_state, cmd_tx, &rows);
            None
        }
        ShopFocus::Confirm => {
            handle_confirm_key(key, bindings, screen, scene_state, cmd_tx);
            None
        }
    }
}

fn handle_menu_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
) -> Option<InputMode> {
    if bindings.matches_logical(Action::NavUp, key) {
        screen.move_menu_cursor(-1);
        return None;
    }
    if bindings.matches_logical(Action::NavDown, key) {
        screen.move_menu_cursor(1);
        return None;
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        if !submit(cmd_tx, scene_state, AgentCommand::CloseShop) {
            return None;
        }
        screen.dismiss();
        return Some(InputMode::World);
    }
    if bindings.matches_logical(Action::NavConfirm, key) {
        screen.enter_list();
    }
    None
}

fn handle_list_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    rows: &[ShopRow],
) {
    if bindings.matches_logical(Action::NavUp, key) {
        screen.move_cursor(-1, rows.len());
        return;
    }
    if bindings.matches_logical(Action::NavDown, key) {
        screen.move_cursor(1, rows.len());
        return;
    }
    // Retail's item lists page ten rows on Left/Right
    // (.agents/skills/retail-observe/references/2026-09-11-items-window.md).
    if bindings.matches_logical(Action::NavLeft, key) {
        screen.page(-1, rows.len());
        return;
    }
    if bindings.matches_logical(Action::NavRight, key) {
        screen.page(1, rows.len());
        return;
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        screen.focus = ShopFocus::Menu;
        return;
    }
    if !bindings.matches_logical(Action::NavConfirm, key) {
        return;
    }
    activate_row(screen, scene_state, cmd_tx, rows);
}

/// Answer the row the cursor is on: size the stack, or move a lone item
/// outright. A sell row carries no price of its own, so the first confirm
/// buys the quote: appraise a single unit and let the picker show what each
/// one is worth before the player commits to a count.
fn activate_row(
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    rows: &[ShopRow],
) {
    let Some(row) = rows.get(screen.cursor).copied() else {
        return;
    };
    match begin_quantity(screen.mode, &row) {
        Some(spinner) => {
            if matches!(screen.mode, ShopMode::Sell) {
                clear_appraisal(scene_state);
                if !request_appraisal(cmd_tx, scene_state, &row, 1) {
                    return;
                }
            }
            screen.quantity = Some(spinner);
            screen.focus = ShopFocus::Quantity;
        }
        None => commit_quantity(screen, scene_state, cmd_tx, &row, 1),
    }
}

fn clear_appraisal(scene_state: &mut SceneState) {
    if let Some(shop) = scene_state.snapshot.shop.as_mut() {
        shop.pending_sale = None;
    }
}

fn request_appraisal(
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &mut SceneState,
    row: &ShopRow,
    qty: u32,
) -> bool {
    submit(
        cmd_tx,
        scene_state,
        AgentCommand::ShopSellReq {
            qty,
            item_no: row.item_no,
            item_index: row.index,
        },
    )
}

fn handle_quantity_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    rows: &[ShopRow],
) {
    let Some(spinner) = screen.quantity.as_mut() else {
        screen.focus = ShopFocus::List;
        return;
    };
    if bindings.matches_logical(Action::NavConfirm, key) {
        let quantity = spinner.value;
        match rows.get(screen.cursor).copied() {
            Some(row) => commit_quantity(screen, scene_state, cmd_tx, &row, quantity),
            None => {
                screen.quantity = None;
                screen.focus = ShopFocus::List;
            }
        }
        return;
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        if matches!(screen.mode, ShopMode::Sell)
            && !submit(cmd_tx, scene_state, AgentCommand::ShopSellCancel)
        {
            return;
        }
        screen.quantity = None;
        screen.focus = ShopFocus::List;
        return;
    }
    spinner_nav(spinner, key, bindings);
}

/// Walk the confirm box. It is two rows, so either axis walks them — retail's
/// Log Out prompt answers to Left, the stacked Yes/No boxes to Up/Down.
fn handle_confirm_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
) {
    if bindings.matches_logical(Action::NavCancel, key) {
        decline(screen, scene_state, cmd_tx);
        return;
    }
    for action in [
        Action::NavUp,
        Action::NavDown,
        Action::NavLeft,
        Action::NavRight,
    ] {
        if bindings.matches_logical(action, key) {
            screen.confirm_yes = !screen.confirm_yes;
            return;
        }
    }
    if bindings.matches_logical(Action::NavConfirm, key) {
        answer_confirm(screen, scene_state, cmd_tx);
    }
}

/// Confirming Cancel declines the transaction. Sell submission waits for the matching appraisal.
fn answer_confirm(
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
) {
    if !screen.confirm_yes {
        decline(screen, scene_state, cmd_tx);
        return;
    }
    match screen.mode {
        ShopMode::Buy => {
            let Some(buy) = screen.pending_buy else {
                screen.focus = ShopFocus::List;
                return;
            };
            let sent = submit(
                cmd_tx,
                scene_state,
                AgentCommand::ShopBuy {
                    shop_no: SHOP_NO,
                    shop_index: buy.shop_index,
                    qty: buy.quantity,
                },
            );
            // Only an accepted purchase leaves the box; a retry repeats it once.
            if sent {
                screen.pending_buy = None;
                screen.focus = ShopFocus::List;
            }
        }
        ShopMode::Sell => {
            if shop::confirmed_sale(screen, &scene_state.snapshot).is_none() {
                return;
            }
            if submit(cmd_tx, scene_state, AgentCommand::ShopSellConfirm) {
                screen.focus = ShopFocus::List;
            }
        }
    }
}

/// Decline the transaction; a sale must submit its cancellation before returning to the list.
fn decline(
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
) {
    if matches!(screen.mode, ShopMode::Sell)
        && !submit(cmd_tx, scene_state, AgentCommand::ShopSellCancel)
    {
        return;
    }
    screen.pending_buy = None;
    screen.focus = ShopFocus::List;
}

/// The quantity picker for a row, or `None` when there is only one to move —
/// retail commits a lone item outright rather than asking for a count. Buy
/// stacks are bounded by the item's stack size (LSB clamps anything larger:
/// vendor/server/src/map/packets/c2s/0x083_shop_buy.cpp process); sell stacks
/// by what the player is holding.
fn begin_quantity(mode: ShopMode, row: &ShopRow) -> Option<DigitSpinner> {
    let max = match mode {
        ShopMode::Buy => ffxi_vocab::item_flags::stack_size(row.item_no) as u32,
        ShopMode::Sell => row.quantity,
    };
    (max > 1).then(|| DigitSpinner::item(max))
}

/// Take the sized amount into the priced step. A buy prices itself from the
/// listed unit price; a sell has to ask the server, so it sends the 0x084
/// appraisal (vendor/server/src/map/packets/c2s/0x084_shop_sell_req.cpp) and
/// waits for the 0x03D answer
/// (vendor/server/src/map/packets/s2c/0x03d_shop_sell.cpp) to fill the prompt
/// in. A sell re-prices at the chosen count: the quote shown while sizing was
/// for one unit, and the confirm prompt states the whole sale.
fn commit_quantity(
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    row: &ShopRow,
    quantity: u32,
) {
    match screen.mode {
        ShopMode::Buy => {
            let buy = screen.stage_buy(row, quantity);
            let name = kuluu_render::hud::bazaar_view::item_name(buy.item_no, None);
            push_system_chat_line(
                scene_state,
                shop::purchase_prompt(&name, buy.quantity, buy.total_gil),
            );
        }
        ShopMode::Sell => {
            clear_appraisal(scene_state);
            if !request_appraisal(cmd_tx, scene_state, row, quantity) {
                return;
            }
            screen.quantity = None;
            screen.pending_sell = Some((row.index, row.item_no, quantity));
            screen.enter_confirm();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{SceneSnapshot, Vec3};

    fn at(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3 { x, y, z }
    }

    #[test]
    fn default_confirmation_cancels_and_explicit_action_submits_once() {
        let bindings = Bindings::default();
        for mode in [ShopMode::Buy, ShopMode::Sell] {
            for select_transaction in [false, true] {
                let (tx, mut rx) = tokio::sync::mpsc::channel(4);
                let mut scene = shop_scene(231, Some(17723446));
                scene.snapshot.shop.as_mut().unwrap().pending_sale =
                    Some(kuluu_snapshot::ShopSale {
                        item_index: 8,
                        item_no: 17024,
                        count: 1,
                        unit_price: 17,
                    });
                let mut screen = ShopScreenState {
                    mode,
                    cursor: 3,
                    pending_sell: Some((8, 17024, 1)),
                    ..Default::default()
                };
                if mode == ShopMode::Buy {
                    screen.stage_buy(
                        &ShopRow {
                            index: 0,
                            item_no: 17024,
                            quantity: 0,
                            price: 74,
                        },
                        1,
                    );
                }
                screen.enter_confirm();
                if select_transaction {
                    handle_confirm_key(&Key::ArrowUp, &bindings, &mut screen, &mut scene, &tx);
                }
                handle_confirm_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx);
                match (mode, select_transaction) {
                    (ShopMode::Buy, false) => {
                        assert!(rx.try_recv().is_err(), "default Buy must cancel")
                    }
                    (ShopMode::Sell, false) => {
                        assert!(matches!(rx.try_recv(), Ok(AgentCommand::ShopSellCancel)))
                    }
                    (ShopMode::Buy, true) => assert!(matches!(
                        rx.try_recv(),
                        Ok(AgentCommand::ShopBuy {
                            shop_index: 0,
                            qty: 1,
                            ..
                        })
                    )),
                    (ShopMode::Sell, true) => {
                        assert!(matches!(rx.try_recv(), Ok(AgentCommand::ShopSellConfirm)))
                    }
                }
                assert!(
                    rx.try_recv().is_err(),
                    "one answer submits at most one command"
                );
                assert_eq!(screen.focus, ShopFocus::List);
                assert_eq!(screen.cursor, 3, "answer preserves the list selection");
            }
        }
    }

    #[test]
    fn second_stack_quantity_and_confirmation_use_its_slot() {
        let bindings = Bindings::default();
        let rows = [
            ShopRow {
                index: 1,
                item_no: 4096,
                quantity: 12,
                price: 0,
            },
            ShopRow {
                index: 2,
                item_no: 4096,
                quantity: 10,
                price: 0,
            },
        ];
        let mut screen = ShopScreenState {
            mode: ShopMode::Sell,
            focus: ShopFocus::Quantity,
            cursor: 1,
            quantity: begin_quantity(ShopMode::Sell, &rows[1]),
            ..Default::default()
        };
        let mut scene = SceneState {
            snapshot: SceneSnapshot {
                shop: Some(kuluu_snapshot::ShopState::default()),
                ..Default::default()
            },
            ..Default::default()
        };
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        for key in [Key::ArrowDown, Key::ArrowLeft, Key::ArrowLeft, Key::ArrowUp] {
            handle_quantity_key(&key, &bindings, &mut screen, &mut scene, &tx, &rows);
        }
        assert_eq!(screen.quantity.as_ref().unwrap().value, rows[1].quantity);
        handle_quantity_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx, &rows);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::ShopSellReq {
                item_index: 2,
                qty: 10,
                ..
            })
        ));
        handle_confirm_key(&Key::ArrowUp, &bindings, &mut screen, &mut scene, &tx);
        handle_confirm_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx);
        assert!(rx.try_recv().is_err());
        scene.snapshot.shop.as_mut().unwrap().pending_sale = Some(kuluu_snapshot::ShopSale {
            item_index: 1,
            item_no: rows[0].item_no,
            count: rows[0].quantity,
            unit_price: 20,
        });
        handle_confirm_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx);
        assert!(rx.try_recv().is_err());
        scene.snapshot.shop.as_mut().unwrap().pending_sale = Some(kuluu_snapshot::ShopSale {
            item_index: rows[1].index,
            item_no: rows[1].item_no,
            count: rows[1].quantity,
            unit_price: 20,
        });
        handle_confirm_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx);
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::ShopSellConfirm)));
    }

    #[test]
    fn the_vendor_leaving_reach_ends_the_conversation() {
        let me = at(0.0, 0.0, 0.0);
        assert!(!out_of_reach(me, at(VENDOR_RANGE_YALMS - 0.5, 0.0, 0.0)));
        assert!(out_of_reach(me, at(VENDOR_RANGE_YALMS + 0.5, 0.0, 0.0)));
    }

    #[test]
    fn range_is_measured_in_three_dimensions() {
        let me = at(0.0, 0.0, 0.0);
        assert!(
            out_of_reach(me, at(0.0, VENDOR_RANGE_YALMS + 1.0, 0.0)),
            "a vendor a floor away is out of reach"
        );
        assert!(
            out_of_reach(me, at(4.0, 0.0, 5.0)),
            "the diagonal is what counts, not either axis"
        );
    }

    #[test]
    fn a_vendor_missing_from_the_zone_closes_the_window() {
        let snap = SceneSnapshot::default();
        assert!(vendor_out_of_range(&snap, 7), "vendor is no longer spawned");
    }

    #[test]
    fn a_shop_with_no_resolved_vendor_is_never_range_closed() {
        let snap = SceneSnapshot::default();
        assert!(!vendor_out_of_range(&snap, 0));
    }

    /// Closing is a client decision that takes a round trip to reach the
    /// snapshot. Until it lands, the sync system must leave the still-present
    /// stock alone instead of reopening the window on top of the player — that
    /// oscillation strobed the window and its help bar every frame.
    #[test]
    fn a_dismissed_shop_is_not_reopened_while_the_stock_lingers() {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<ShopScreenState>()
            .insert_resource(CommandTx(tokio::sync::mpsc::channel(8).0))
            .insert_resource(SceneState {
                snapshot: SceneSnapshot {
                    zone_id: Some(245),
                    shop: Some(kuluu_snapshot::ShopState {
                        opened: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                ..Default::default()
            });
        app.add_systems(Update, shop_mode_sync_system);

        app.update();
        assert!(
            matches!(*app.world().resource::<InputMode>(), InputMode::Shop),
            "a live shop takes the cursor"
        );

        app.world_mut().resource_mut::<ShopScreenState>().dismiss();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;

        for _ in 0..5 {
            app.update();
            assert!(
                matches!(*app.world().resource::<InputMode>(), InputMode::World),
                "the window must stay closed until the snapshot catches up"
            );
        }

        app.world_mut().resource_mut::<SceneState>().snapshot.shop = None;
        app.update();
        assert!(!app.world().resource::<ShopScreenState>().dismissed);
    }

    fn shop_scene(zone: u16, vendor_id: Option<u32>) -> SceneState {
        SceneState {
            snapshot: SceneSnapshot {
                zone_id: Some(zone),
                shop: vendor_id.map(|vendor_id| kuluu_snapshot::ShopState {
                    opened: true,
                    vendor_id,
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Vendor A is dismissed, the player zones, and vendor B's stock arrives
    /// (in the same frame or after an empty one). B opens normally, with no
    /// state inherited from A and no close sent into the new zone.
    #[test]
    fn a_new_vendor_after_zoning_opens_despite_the_old_dismissal() {
        for empty_frame_between in [false, true] {
            let (tx, mut rx) = tokio::sync::mpsc::channel(8);
            let mut app = App::new();
            app.init_resource::<InputMode>()
                .init_resource::<ShopScreenState>()
                .insert_resource(CommandTx(tx))
                .insert_resource(shop_scene(245, Some(0)));
            app.add_systems(Update, shop_mode_sync_system);
            app.update();
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::Shop
            ));

            {
                let mut screen = app.world_mut().resource_mut::<ShopScreenState>();
                screen.cursor = 3;
                screen.dismiss();
            }
            *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
            app.update();
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::World
            ));

            if empty_frame_between {
                app.insert_resource(shop_scene(246, None));
                app.update();
                assert!(matches!(
                    *app.world().resource::<InputMode>(),
                    InputMode::World
                ));
            }
            app.insert_resource(shop_scene(246, Some(0)));
            app.update();
            assert!(
                matches!(*app.world().resource::<InputMode>(), InputMode::Shop),
                "vendor B stayed hidden behind A's dismissal (empty frame: {empty_frame_between})"
            );
            let screen = app.world().resource::<ShopScreenState>();
            assert!(!screen.dismissed);
            assert_eq!(screen.cursor, 0, "B must not inherit A's cursor");
            assert!(rx.try_recv().is_err(), "no close is sent into the new zone");
        }
    }

    fn notices(scene: &SceneState) -> usize {
        scene
            .local_toasts
            .iter()
            .filter(|l| l.text.starts_with("Shop request not sent"))
            .count()
    }

    /// A full queue must neither lose a close nor latch the window shut.
    #[test]
    fn automatic_close_retries_on_a_full_queue_and_closes_once_accepted() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        tx.try_send(AgentCommand::Cancel).unwrap();
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<ShopScreenState>()
            .insert_resource(CommandTx(tx))
            .insert_resource(shop_scene(245, Some(0)));
        app.add_systems(Update, shop_mode_sync_system);
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Shop
        ));

        // The vendor leaves reach (id 7 is not spawned) while the queue is full.
        app.insert_resource(shop_scene(245, Some(7)));
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Shop
        ));
        assert!(!app.world().resource::<ShopScreenState>().dismissed);

        assert!(matches!(rx.try_recv(), Ok(AgentCommand::Cancel)));
        app.update();
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::CloseShop)));
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(rx.try_recv().is_err(), "exactly one close");
    }

    #[test]
    fn rejected_esc_close_reports_and_keeps_the_window() {
        let bindings = Bindings::default();
        for closed in [false, true] {
            let (tx, rx) = tokio::sync::mpsc::channel(1);
            if closed {
                drop(rx);
            } else {
                tx.try_send(AgentCommand::Cancel).unwrap();
                std::mem::forget(rx);
            }
            let mut screen = ShopScreenState::default();
            let mut scene = shop_scene(245, Some(0));
            let next = handle_shop_key(&Key::Escape, &bindings, &mut screen, &mut scene, &tx);
            assert!(next.is_none(), "closed={closed}: window must stay up");
            assert!(!screen.dismissed);
            assert_eq!(notices(&scene), 1);
        }
    }

    /// A rejected purchase keeps its confirmation; the retry sends it once.
    #[test]
    fn rejected_buy_is_retryable_and_never_duplicated() {
        let bindings = Bindings::default();
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        tx.try_send(AgentCommand::Cancel).unwrap();
        let mut screen = ShopScreenState {
            mode: ShopMode::Buy,
            ..Default::default()
        };
        let row = ShopRow {
            index: 4,
            item_no: 4096,
            quantity: 1,
            price: 10,
        };
        screen.pending_buy = Some(screen.stage_buy(&row, 2));
        screen.enter_confirm();
        screen.confirm_yes = true;
        let mut scene = shop_scene(245, Some(0));

        handle_shop_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx);
        assert!(screen.pending_buy.is_some(), "rejected intent is kept");
        assert!(matches!(screen.focus, ShopFocus::Confirm));
        assert_eq!(notices(&scene), 1);

        assert!(matches!(rx.try_recv(), Ok(AgentCommand::Cancel)));
        handle_shop_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::ShopBuy {
                shop_index: 4,
                qty: 2,
                ..
            })
        ));
        assert!(matches!(screen.focus, ShopFocus::List));
        handle_shop_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx);
        assert!(
            !matches!(rx.try_recv(), Ok(AgentCommand::ShopBuy { .. })),
            "an accepted purchase is not repeated"
        );
    }

    /// Sell appraisal, confirm, and cancel keep their step when rejected.
    #[test]
    fn rejected_sell_steps_keep_their_state() {
        let bindings = Bindings::default();
        let (tx, rx) = tokio::sync::mpsc::channel::<AgentCommand>(1);
        drop(rx);
        let row = ShopRow {
            index: 2,
            item_no: 4096,
            quantity: 10,
            price: 0,
        };
        let mut scene = shop_scene(245, Some(0));

        let mut screen = ShopScreenState {
            mode: ShopMode::Sell,
            focus: ShopFocus::Quantity,
            quantity: begin_quantity(ShopMode::Sell, &row),
            ..Default::default()
        };
        commit_quantity(&mut screen, &mut scene, &tx, &row, 3);
        assert!(
            matches!(screen.focus, ShopFocus::Quantity),
            "appraisal not sent"
        );
        assert!(screen.pending_sell.is_none());

        screen.focus = ShopFocus::Confirm;
        handle_shop_key(&Key::Escape, &bindings, &mut screen, &mut scene, &tx);
        assert!(
            matches!(screen.focus, ShopFocus::Confirm),
            "cancel not sent"
        );
        assert_eq!(notices(&scene), 2);
    }
}

#[cfg(test)]
mod plugin_tests {
    use super::*;
    use crate::view_native::AppPhase;

    fn app(with_plugin: bool) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(InputMode::World);
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        if with_plugin {
            app.add_plugins(ShopUiPlugin);
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        app.world_mut().resource_mut::<SceneState>().snapshot.shop =
            Some(kuluu_snapshot::ShopState {
                opened: true,
                ..Default::default()
            });
        app.update();
        (app, cmd_rx)
    }

    fn press(app: &mut App, key: Key) {
        app.world_mut()
            .resource_mut::<Messages<KeyboardInput>>()
            .write(KeyboardInput {
                key_code: bevy::input::keyboard::KeyCode::Escape,
                logical_key: key,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        app.update();
    }

    fn drain(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<AgentCommand> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    /// Escape closes the shop once, and the same key does not also reach world
    /// handling after the mode returns to World.
    #[test]
    fn escape_closes_the_shop_once() {
        let (mut app, mut rx) = app(true);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Shop
        ));
        press(&mut app, Key::Escape);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert_eq!(drain(&mut rx), vec![AgentCommand::CloseShop]);
        assert!(app.world().resource::<ShopScreenState>().dismissed);
    }

    #[test]
    fn logout_releases_the_mode_and_the_dismissal_latch() {
        let (mut app, _rx) = app(true);
        app.world_mut().resource_mut::<ShopScreenState>().dismiss();
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(!app.world().resource::<ShopScreenState>().dismissed);
    }

    #[test]
    fn omitting_the_plugin_leaves_world_input_in_control() {
        let (mut app, mut rx) = app(false);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        press(&mut app, Key::Escape);
        assert!(!drain(&mut rx)
            .iter()
            .any(|c| matches!(c, AgentCommand::CloseShop)));
    }
}
