use super::window_cues::{shop_cue, shop_cursor_row, WindowCues};
use super::*;

use tokio::sync::mpsc::error::TrySendError;

use kuluu_render::audio_state::MenuCue;
use kuluu_render::hud::shop::{
    self, GuildSellView, ShopFocus, ShopMode, ShopRegion, ShopRow, ShopRowActivated,
    ShopScreenState, INVENTORY_ROW_ITEM, SHOP_NO, VENDOR_RANGE_YALMS,
};
use kuluu_render::hud::stack_count::StackCount;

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
                        .after(super::MapInputSet::EventSync)
                        .before(handle_input_system)
                        // Reconcile first, so a list that a key opens keeps focus this frame.
                        .before(shop_input_system),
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
    (mut screen, mut cues): (ResMut<ShopScreenState>, WindowCues),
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
        let before = screen.clone();
        let rows = shop::screen_rows(&before, &scene_state.snapshot);
        let next = handle_shop_key(
            &ev.logical_key,
            &bindings,
            &mut screen,
            &mut scene_state,
            &cmd_tx.0,
        );
        cues.report(shop_cue(
            &ev.logical_key,
            &bindings,
            &before,
            &screen,
            &rows,
            &scene_state.snapshot,
        ));
        if let Some(next) = next {
            *mode = next;
        }
    }
}

/// The shop window, its dismissal latch, and the remembered Buy/Sell side do
/// not survive logout or disconnect.
fn reset_shop_screen(mut mode: ResMut<InputMode>, mut screen: ResMut<ShopScreenState>) {
    if matches!(*mode, InputMode::Shop) {
        *mode = InputMode::World;
    }
    screen.reset_session();
}

/// Keeps the shop window in step with the world around it. Closing the window
/// sends the server nothing, so every exit is decided here (unverified: that the
/// reference sends nothing either; check by capturing its packets while Escape
/// closes a shop):
/// - the window opens when the stock arrives and closes when it goes away;
/// - a zone change takes the vendor with it (a reload of the same zone removes
///   the reference's window, docs/reference-citation-shop-contracts.json; a new
///   zone id is unverified, check by a warp with the shop open), and a zone change
///   is not an `AppPhase` transition, so no state-exit cleanup fires for us
///   (kuluu-oe8y).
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
    mut anchor: Local<Option<(u32, kuluu_snapshot::Vec3)>>,
) {
    let zone = state.snapshot.zone_id;
    let zoned = zone.is_some() && last_zone.is_some() && *last_zone != zone;
    if zone.is_some() {
        *last_zone = zone;
    }

    if zoned {
        screen.reset_session();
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

    // A K.O. closes the window; the latch keeps it closed through the revive.
    if kuluu_render::hud::death_prompt::is_dead(&state) {
        *anchor = None;
        close_shop(&cmd_tx, &mut mode, &mut screen);
        return;
    }

    if !matches!(*mode, InputMode::Shop) {
        *anchor = None;
        if matches!(*mode, InputMode::World) {
            screen.reset();
            *mode = InputMode::Shop;
        }
        return;
    }

    if vendor_out_of_range(&state.snapshot, shop.vendor_id, &mut anchor) {
        close_shop(&cmd_tx, &mut mode, &mut screen);
        return;
    }

    // s2c 0x040 pops the open list to the Buy/Sell picker once; the rows
    // stay in the snapshot, so a later Buy selection lists them again.
    if shop.list_reset != screen.seen_list_reset {
        screen.seen_list_reset = shop.list_reset;
        screen.return_to_menu();
    }
    let len = shop::screen_rows(&screen, &state.snapshot).len();
    let hold_empty = shop::holds_empty_list(&screen, &state.snapshot);
    screen.clamp(len, hold_empty);
}

/// A full queue leaves the window up so the next frame retries the close; a
/// closed queue means the session is gone and there is no vendor to tell.
pub(super) fn close_shop(cmd_tx: &CommandTx, mode: &mut InputMode, screen: &mut ShopScreenState) {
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
    push_debug_chat_line(scene_state, format!("Shop request not sent: {reason}."));
    false
}

/// Whether the player has left the vendor's reach. The reference measures the
/// player's movement against where the vendor stood when the window opened, so
/// a vendor the server moves away does not close the window. A shop with no
/// resolved vendor (`vendor_id == 0`, e.g. one opened by a server-driven menu
/// rather than a Talk) has no anchor and stays open; a vendor that is not in
/// the entity table when the window opens counts as out of reach.
fn vendor_out_of_range(
    snap: &kuluu_snapshot::SceneSnapshot,
    vendor_id: u32,
    anchor: &mut Option<(u32, kuluu_snapshot::Vec3)>,
) -> bool {
    if vendor_id == 0 {
        return false;
    }
    if anchor.is_none_or(|(id, _)| id != vendor_id) {
        match snap.entities.iter().find(|e| e.id == vendor_id) {
            Some(vendor) => *anchor = Some((vendor_id, vendor.pos)),
            None => return true,
        }
    }
    anchor.is_some_and(|(_, pos)| out_of_reach(snap.self_pos.pos, pos))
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
    mut cues: WindowCues,
) {
    for event in activated.read() {
        if scene_state.snapshot.shop.is_none() || screen.dismissed {
            continue;
        }
        let rows = shop::screen_rows(&screen, &scene_state.snapshot);
        let row = shop_cursor_row(&screen, &rows, &scene_state.snapshot);
        let answers = matches!(
            (event.region, screen.focus),
            (ShopRegion::Menu, ShopFocus::Menu)
                | (ShopRegion::List, ShopFocus::List)
                | (ShopRegion::Confirm, ShopFocus::Confirm)
        );
        cues.report(row.filter(|_| answers).map(MenuCue::of_row));
        match (event.region, screen.focus) {
            (ShopRegion::Menu, ShopFocus::Menu) => {
                enter_list(&mut screen, &mut scene_state, &cmd_tx.0)
            }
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
/// The retail nesting is unverified.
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
    let rows = shop::screen_rows(screen, &scene_state.snapshot);

    match screen.focus {
        ShopFocus::Menu => handle_menu_key(key, bindings, screen, scene_state, cmd_tx),
        ShopFocus::List => {
            handle_list_key(key, bindings, screen, scene_state, cmd_tx, &rows);
            None
        }
        ShopFocus::Quantity => {
            handle_quantity_key(key, bindings, screen, &rows);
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
        enter_list(screen, scene_state, cmd_tx);
    }
    None
}

/// Open the list of the highlighted side. A guild lists its wares only on
/// request, so choosing either side there asks for that side's list first.
fn enter_list(
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
) {
    screen.enter_list();
    if shop::is_guild(&scene_state.snapshot) {
        let sell = matches!(screen.mode, ShopMode::Sell);
        submit(cmd_tx, scene_state, AgentCommand::GuildShopList { sell });
    }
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
    // Item lists page ten rows on Left/Right (unverified lead, untracked note
    // 2026-09-11-items-window.md: does the reference page ten?).
    if bindings.matches_logical(Action::NavLeft, key) {
        screen.page(-1, rows.len());
        return;
    }
    if bindings.matches_logical(Action::NavRight, key) {
        screen.page(1, rows.len());
        return;
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        leave_list(screen, &scene_state.snapshot);
        return;
    }
    if !bindings.matches_logical(Action::NavConfirm, key) {
        return;
    }
    activate_row(screen, scene_state, cmd_tx, rows);
}

/// Cancel on a list. A guild's inventory lists return to its sell list with
/// the cursor on the row that opened them, as the reference returned to
/// "Select from your inventory."; every other list returns to the picker.
fn leave_list(screen: &mut ShopScreenState, snap: &kuluu_snapshot::SceneSnapshot) {
    if !shop::is_guild(snap) || screen.mode != ShopMode::Sell {
        screen.focus = ShopFocus::Menu;
        return;
    }
    let opener = match screen.guild_sell {
        GuildSellView::Merchandise => {
            screen.focus = ShopFocus::Menu;
            return;
        }
        GuildSellView::Inventory => INVENTORY_ROW_ITEM,
        GuildSellView::Item(item_no) => item_no,
    };
    screen.guild_sell = GuildSellView::Merchandise;
    let rows = shop::screen_rows(screen, snap);
    let cursor = rows
        .iter()
        .position(|row| row.item_no == opener)
        .unwrap_or(0);
    screen.show_guild_sell(GuildSellView::Merchandise, cursor, rows.len());
    screen.sale_vendor = None;
}

/// Enter on a guild's sell list. The inventory row opens the whole
/// inventory and a ware the player holds opens its stacks; both remember the
/// merchant so a sale sized there names it.
fn open_guild_stacks(
    screen: &mut ShopScreenState,
    snap: &kuluu_snapshot::SceneSnapshot,
    row: &ShopRow,
) {
    let view = match row.item_no {
        INVENTORY_ROW_ITEM => GuildSellView::Inventory,
        item_no => GuildSellView::Item(item_no),
    };
    screen.guild_sell = view;
    let len = shop::screen_rows(screen, snap).len();
    screen.show_guild_sell(view, 0, len);
    screen.sale_vendor = snap.shop.as_ref().map(|shop| shop.vendor_id);
}

/// Answer the row the cursor is on. A sell row has no price until the server
/// quotes it, so the first Enter on an item asks for the quote and stays on
/// the list. After that, and for every buy row, Enter sizes a stack or takes
/// a lone item to the answers (docs/shop-transaction-observations.json).
fn activate_row(
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    rows: &[ShopRow],
) {
    let Some(row) = rows.get(screen.cursor).copied() else {
        return;
    };
    if !row.sellable {
        return;
    }
    // The reference left the list open with no quantity control when Enter
    // landed on a Buy row whose guild rank the player has not reached.
    if matches!(screen.mode, ShopMode::Buy) && shop::rank_locked(&row, &scene_state.snapshot) {
        return;
    }
    let guild_sell = shop::is_guild(&scene_state.snapshot) && matches!(screen.mode, ShopMode::Sell);
    if guild_sell && screen.guild_sell == GuildSellView::Merchandise {
        open_guild_stacks(screen, &scene_state.snapshot, &row);
        return;
    }
    // A guild's sell list already priced the ware, so no quote is asked for.
    if matches!(screen.mode, ShopMode::Sell)
        && !guild_sell
        && screen.appraised_price(&row).is_none()
    {
        clear_appraisal(scene_state);
        request_appraisal(cmd_tx, scene_state, &row, 1);
        return;
    }
    let gil = kuluu_render::hud::delivery::current_gil(&scene_state.snapshot);
    // The reference leaves the list as it is when the gil does not cover one.
    if matches!(screen.mode, ShopMode::Buy) && row.price > gil {
        return;
    }
    match begin_quantity(screen.mode, &row, gil) {
        Some(count) => {
            screen.quantity = Some(count);
            screen.focus = ShopFocus::Quantity;
        }
        None => commit_quantity(screen, &row, 1),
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
    rows: &[ShopRow],
) {
    let Some(count) = screen.quantity.as_mut() else {
        screen.focus = ShopFocus::List;
        return;
    };
    if bindings.matches_logical(Action::NavConfirm, key) {
        let quantity = count.value;
        match rows.get(screen.cursor).copied() {
            Some(row) => commit_quantity(screen, &row, quantity),
            None => {
                screen.quantity = None;
                screen.focus = ShopFocus::List;
            }
        }
    } else if bindings.matches_logical(Action::NavCancel, key) {
        screen.quantity = None;
        screen.focus = ShopFocus::List;
    } else if bindings.matches_logical(Action::NavUp, key) {
        count.up();
    } else if bindings.matches_logical(Action::NavDown, key) {
        count.down();
    } else if bindings.matches_logical(Action::NavLeft, key) {
        count.all();
    } else if bindings.matches_logical(Action::NavRight, key) {
        count.floor();
    }
}

/// Walk the confirm box. Its two rows stand one over the other, so Up and Down move between them
/// and Left and Right do nothing. The pinned client reads each direction's next row from the menu's
/// DAT record; the `shopbuy`, `shopsell` and `guildsho` records of game 30261102_0 name the row
/// itself for Left and Right.
fn handle_confirm_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
) {
    if bindings.matches_logical(Action::NavCancel, key) {
        decline(screen);
        return;
    }
    let yes = ConfirmShape::Stacked.yes_after_key(screen.confirm_yes, bindings, key);
    if yes != screen.confirm_yes {
        screen.confirm_yes = yes;
        return;
    }
    if bindings.matches_logical(Action::NavConfirm, key) {
        answer_confirm(screen, scene_state, cmd_tx);
    }
}

/// Confirming Cancel declines the transaction.
fn answer_confirm(
    screen: &mut ShopScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
) {
    if !screen.confirm_yes {
        decline(screen);
        return;
    }
    let command =
        match screen.mode {
            ShopMode::Buy => screen.pending_buy.map(|buy| AgentCommand::ShopBuy {
                shop_no: SHOP_NO,
                shop_index: buy.shop_index,
                qty: buy.quantity,
            }),
            ShopMode::Sell if shop::is_guild(&scene_state.snapshot) => {
                guild_sale(screen, &scene_state.snapshot)
            }
            ShopMode::Sell => screen.pending_sell.map(|(item_index, item_no, qty)| {
                AgentCommand::ShopSellConfirm {
                    qty,
                    item_no,
                    item_index,
                }
            }),
        };
    // Only an accepted command leaves the answers; a retry sends it once.
    if command.is_none_or(|command| submit(cmd_tx, scene_state, command)) {
        decline(screen);
    }
}

/// The guild sale the answers confirm, or `None` when its stack has changed
/// since it was sized: the slot must still hold enough of the item, unlocked.
/// The session checks the merchant and the guild's list.
fn guild_sale(
    screen: &ShopScreenState,
    snap: &kuluu_snapshot::SceneSnapshot,
) -> Option<AgentCommand> {
    let (item_index, item_no, qty) = screen.pending_sell?;
    let vendor_id = screen.sale_vendor?;
    let qty = u8::try_from(qty).ok()?;
    snap.inventory_main()
        .iter()
        .any(|it| {
            it.index == item_index
                && it.item_no == item_no
                && !it.locked
                && it.quantity >= u32::from(qty)
        })
        .then_some(AgentCommand::GuildSell {
            vendor_id,
            item_no,
            item_index,
            qty,
        })
}

/// Leave the answers for the list. The reference returns to the list from the
/// answers and from the count control, and sends nothing.
fn decline(screen: &mut ShopScreenState) {
    screen.pending_buy = None;
    screen.pending_sell = None;
    screen.focus = ShopFocus::List;
}

/// The count control for a row, or `None` when there is only one to move.
/// A buy is bounded by [`shop::buy_limit`]; a sale by the stack held.
fn begin_quantity(mode: ShopMode, row: &ShopRow, gil: u32) -> Option<StackCount> {
    match mode {
        // A guild row carries its stock, which also bounds the count.
        ShopMode::Buy if row.quantity > 0 => {
            let limit = shop::buy_limit(row, gil).min(row.quantity);
            (limit > 1).then(|| StackCount::new(limit))
        }
        ShopMode::Buy => (ffxi_vocab::item_flags::stack_size(row.item_no) > 1)
            .then(|| StackCount::new(shop::buy_limit(row, gil))),
        ShopMode::Sell => (row.quantity > 1).then(|| StackCount::new(row.quantity)),
    }
}

/// Take the sized amount to the answers. Nothing is sent until the player
/// picks Buy or Sell.
fn commit_quantity(screen: &mut ShopScreenState, row: &ShopRow, quantity: u32) {
    match screen.mode {
        ShopMode::Buy => {
            screen.stage_buy(row, quantity);
        }
        ShopMode::Sell => {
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

    fn antidotes(index: u8, quantity: u32) -> ShopRow {
        ShopRow {
            index,
            item_no: 4148,
            quantity,
            price: 0,
            sellable: true,
            guild_rank: None,
        }
    }

    fn sell_screen(cursor: usize) -> ShopScreenState {
        ShopScreenState {
            mode: ShopMode::Sell,
            focus: ShopFocus::List,
            cursor,
            ..Default::default()
        }
    }

    fn quote(screen: &mut ShopScreenState, row: &ShopRow, unit_price: u32) {
        screen.record_appraisal(&kuluu_snapshot::ShopSale {
            item_index: row.index,
            item_no: row.item_no,
            count: 1,
            unit_price,
        });
    }

    #[test]
    fn the_default_answer_sends_nothing_and_an_explicit_one_sends_once() {
        let bindings = Bindings::default();
        for mode in [ShopMode::Buy, ShopMode::Sell] {
            for select_transaction in [false, true] {
                let (tx, mut rx) = tokio::sync::mpsc::channel(4);
                let mut scene = shop_scene(231, Some(17723446));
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
                            sellable: true,
                            guild_rank: None,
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
                    (_, false) => assert!(rx.try_recv().is_err(), "Cancel sends nothing"),
                    (ShopMode::Buy, true) => assert!(matches!(
                        rx.try_recv(),
                        Ok(AgentCommand::ShopBuy {
                            shop_index: 0,
                            qty: 1,
                            ..
                        })
                    )),
                    (ShopMode::Sell, true) => assert!(matches!(
                        rx.try_recv(),
                        Ok(AgentCommand::ShopSellConfirm {
                            qty: 1,
                            item_no: 17024,
                            item_index: 8,
                        })
                    )),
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
    fn the_first_enter_on_a_sell_row_asks_for_its_price_and_stays_on_the_list() {
        let bindings = Bindings::default();
        let rows = [antidotes(6, 1), antidotes(7, 2)];
        let mut screen = sell_screen(0);
        let mut scene = shop_scene(235, Some(0));
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);

        handle_list_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx, &rows);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::ShopSellReq {
                qty: 1,
                item_no: 4148,
                item_index: 6,
            })
        ));
        assert_eq!(screen.focus, ShopFocus::List);

        // The quote prices both stacks, so the second needs no request.
        quote(&mut screen, &rows[0], 78);
        screen.cursor = 1;
        handle_list_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx, &rows);
        assert!(rx.try_recv().is_err());
        assert_eq!(screen.focus, ShopFocus::Quantity);
        assert_eq!(screen.quantity, Some(StackCount::new(2)));

        screen.focus = ShopFocus::List;
        screen.quantity = None;
        screen.cursor = 0;
        handle_list_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx, &rows);
        assert_eq!(
            screen.focus,
            ShopFocus::Confirm,
            "a lone item needs no count"
        );
        assert_eq!(screen.pending_sell, Some((6, 4148, 1)));
    }

    #[test]
    fn enter_on_a_row_the_shop_does_not_take_does_nothing() {
        let bindings = Bindings::default();
        let rows = [ShopRow {
            sellable: false,
            ..antidotes(3, 1)
        }];
        let mut screen = sell_screen(0);
        let mut scene = shop_scene(235, Some(0));
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        handle_list_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx, &rows);
        assert!(rx.try_recv().is_err());
        assert_eq!(screen.focus, ShopFocus::List);
    }

    /// The last unit of a stack sells: the row leaves the list at once, the
    /// cursor moves to the row above, and that row carries no quote.
    #[test]
    fn selling_the_last_unit_moves_the_cursor_to_the_row_above() {
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        let item = |index, item_no| kuluu_snapshot::InventoryItem {
            container: ffxi_proto::map::container::LOC_INVENTORY,
            index,
            item_no,
            quantity: 1,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        };
        let mut scene = shop_scene(231, Some(0));
        scene.snapshot.containers = vec![kuluu_snapshot::ContainerView {
            id: ffxi_proto::map::container::LOC_INVENTORY,
            capacity: 30,
            items: vec![item(1, 4096), item(2, 17024)],
        }];
        let rows = [
            ShopRow {
                index: 1,
                item_no: 4096,
                price: 0,
                quantity: 1,
                sellable: true,
                guild_rank: None,
            },
            ShopRow {
                index: 2,
                item_no: 17024,
                price: 0,
                quantity: 1,
                sellable: true,
                guild_rank: None,
            },
        ];
        let mut screen = sell_screen(1);
        quote(&mut screen, &rows[1], 25);
        assert_eq!(shop::screen_rows(&screen, &scene.snapshot).len(), 2);

        let mut app = App::new();
        app.init_resource::<InputMode>()
            .insert_resource(CommandTx(tx))
            .insert_resource(scene)
            .insert_resource(screen);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Shop;
        app.add_systems(Update, shop_mode_sync_system);
        app.update();
        assert_eq!(app.world().resource::<ShopScreenState>().cursor, 1);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .containers[0]
            .items
            .retain(|it| it.index != 2);
        app.update();
        let screen = app.world().resource::<ShopScreenState>();
        assert_eq!(screen.cursor, 0, "the cursor moves to the row above");
        assert_eq!(screen.focus, ShopFocus::List);
        let snap = &app.world().resource::<SceneState>().snapshot;
        let rows = shop::screen_rows(screen, snap);
        assert_eq!(rows.len(), 1, "the sold row is gone");
        assert_eq!(
            screen.appraised_price(&rows[0]),
            None,
            "the row above shows no price"
        );
    }

    #[test]
    fn the_count_keys_set_the_sale_and_only_the_answer_sends_it() {
        let bindings = Bindings::default();
        let rows = [antidotes(6, 1), antidotes(7, 2)];
        let mut screen = sell_screen(1);
        quote(&mut screen, &rows[1], 78);
        let mut scene = shop_scene(235, Some(0));
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);

        handle_list_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx, &rows);
        let value = |screen: &ShopScreenState| screen.quantity.map(|count| count.value);
        for (key, want) in [
            (Key::ArrowUp, 2),
            (Key::ArrowUp, 2),
            (Key::ArrowRight, 1),
            (Key::ArrowDown, 1),
            (Key::ArrowLeft, 2),
        ] {
            handle_quantity_key(&key, &bindings, &mut screen, &rows);
            assert_eq!(value(&screen), Some(want), "{key:?}");
        }
        handle_quantity_key(&Key::Enter, &bindings, &mut screen, &rows);
        assert_eq!(screen.focus, ShopFocus::Confirm);
        assert!(rx.try_recv().is_err(), "sizing sends nothing");

        handle_confirm_key(&Key::ArrowUp, &bindings, &mut screen, &mut scene, &tx);
        handle_confirm_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::ShopSellConfirm {
                qty: 2,
                item_no: 4148,
                item_index: 7,
            })
        ));
        assert_eq!(screen.focus, ShopFocus::List);
    }

    #[test]
    fn left_and_right_leave_the_confirm_cursor_on_its_row() {
        let bindings = Bindings::default();
        let mut scene = shop_scene(235, Some(0));
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        let mut screen = sell_screen(0);
        commit_quantity(&mut screen, &antidotes(7, 2), 2);
        let start = screen.confirm_yes;
        for (key, want) in [
            (Key::ArrowLeft, start),
            (Key::ArrowRight, start),
            (Key::ArrowUp, !start),
            (Key::ArrowLeft, !start),
            (Key::ArrowRight, !start),
            (Key::ArrowDown, start),
        ] {
            handle_confirm_key(&key, &bindings, &mut screen, &mut scene, &tx);
            assert_eq!(screen.confirm_yes, want, "{key:?}");
        }
    }

    #[test]
    fn escape_returns_to_the_list_from_the_count_and_from_the_answers() {
        let bindings = Bindings::default();
        let rows = [antidotes(7, 2)];
        let mut scene = shop_scene(235, Some(0));
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);

        let mut screen = sell_screen(0);
        screen.focus = ShopFocus::Quantity;
        screen.quantity = Some(StackCount::new(2));
        handle_quantity_key(&Key::Escape, &bindings, &mut screen, &rows);
        assert_eq!((screen.focus, screen.quantity), (ShopFocus::List, None));

        commit_quantity(&mut screen, &rows[0], 2);
        handle_confirm_key(&Key::Escape, &bindings, &mut screen, &mut scene, &tx);
        assert_eq!(screen.focus, ShopFocus::List);
        assert_eq!(screen.pending_sell, None);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_purchase_count_stops_at_what_the_purse_covers() {
        let row = ShopRow {
            index: 1,
            item_no: 4148,
            quantity: 0,
            price: 328,
            sellable: true,
            guild_rank: None,
        };
        assert_eq!(
            begin_quantity(ShopMode::Buy, &row, 5_000),
            Some(StackCount::new(12))
        );
        assert_eq!(
            begin_quantity(ShopMode::Buy, &row, 700),
            Some(StackCount::new(2))
        );
    }

    /// A rejected sale keeps its answers; the retry sends it once.
    #[test]
    fn a_rejected_sale_keeps_its_answers() {
        let bindings = Bindings::default();
        let (tx, rx) = tokio::sync::mpsc::channel::<AgentCommand>(1);
        drop(rx);
        let mut scene = shop_scene(245, Some(0));
        let mut screen = sell_screen(0);
        commit_quantity(&mut screen, &antidotes(7, 2), 2);
        screen.confirm_yes = true;
        handle_shop_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx);
        assert_eq!(screen.focus, ShopFocus::Confirm);
        assert_eq!(screen.pending_sell, Some((7, 4148, 2)));
        assert_eq!(notices(&scene), 1);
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
        assert!(
            vendor_out_of_range(&snap, 7, &mut None),
            "vendor is no longer spawned"
        );
    }

    #[test]
    fn a_shop_with_no_resolved_vendor_is_never_range_closed() {
        let snap = SceneSnapshot::default();
        assert!(!vendor_out_of_range(&snap, 0, &mut None));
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

    #[test]
    fn enter_on_a_ware_the_gil_does_not_cover_leaves_the_list() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let mut screen = ShopScreenState {
            mode: ShopMode::Buy,
            focus: ShopFocus::List,
            ..Default::default()
        };
        let row = ShopRow {
            index: 4,
            item_no: 4096,
            quantity: 1,
            price: 10,
            sellable: true,
            guild_rank: None,
        };
        let mut scene = shop_scene(245, Some(0));

        activate_row(&mut screen, &mut scene, &tx, &[row]);

        assert!(matches!(screen.focus, ShopFocus::List));
        assert!(screen.pending_buy.is_none() && screen.quantity.is_none());
        assert!(rx.try_recv().is_err());
        assert_eq!(notices(&scene), 0);
    }

    #[test]
    fn enter_on_a_rank_locked_buy_row_does_nothing() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let row = ShopRow {
            index: 3,
            item_no: 852,
            price: 600,
            quantity: 0,
            sellable: true,
            guild_rank: Some(kuluu_render::hud::shop::GuildRank { craft: 53, rank: 1 }),
        };
        let mut scene = shop_scene(230, Some(0));
        scene.snapshot.containers = vec![kuluu_snapshot::ContainerView {
            id: ffxi_proto::map::container::LOC_INVENTORY,
            capacity: 30,
            items: vec![kuluu_snapshot::InventoryItem {
                container: ffxi_proto::map::container::LOC_INVENTORY,
                index: 0,
                item_no: ffxi_proto::map::GIL_ITEM_NO,
                quantity: 5_000,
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
        let mut screen = ShopScreenState {
            mode: ShopMode::Buy,
            focus: ShopFocus::List,
            ..Default::default()
        };
        activate_row(&mut screen, &mut scene, &tx, &[row]);
        assert_eq!(
            screen.focus,
            ShopFocus::List,
            "a locked row leaves the list open"
        );
        assert!(screen.quantity.is_none() && screen.pending_buy.is_none());
        assert!(rx.try_recv().is_err(), "no command is sent");
        assert_eq!(notices(&scene), 0, "no message is shown");

        // The same row unlocks at the required rank.
        let mut skill_base = vec![0u16; 64];
        skill_base[53] = 1;
        scene.snapshot.skill_base = skill_base;
        activate_row(&mut screen, &mut scene, &tx, &[row]);
        assert_eq!(
            screen.focus,
            ShopFocus::Quantity,
            "an unlocked stack opens the count control"
        );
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
            sellable: true,
            guild_rank: None,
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

    /// Walking out of the vendor's reach closes the window with no chat line.
    #[test]
    fn walking_out_of_reach_closes_the_shop_silently() {
        let (mut app, mut rx) = app(true);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.shop.as_mut().unwrap().vendor_id = 7;
            scene.snapshot.entities.push(kuluu_snapshot::Entity {
                id: 7,
                act_index: 54,
                kind: kuluu_snapshot::EntityKind::Npc,
                name: None,
                pos: kuluu_snapshot::Vec3::default(),
                heading: 0,
                hp_pct: Some(100),
                bt_target_id: 0,
                face_target: 0,
                position_update: None,
                claim_id: 0,
                speed: 0,
                speed_base: 0,
                look: None,
                animation: 0,
                animationsub: 0,
                mount: None,
                status: 0,
                char_flags: Default::default(),
                monstrosity: false,
                monster_name: None,
                costume: None,
                name_vis: None,
            });
        }
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Shop
        ));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .x = VENDOR_RANGE_YALMS + 1.0;
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert_eq!(drain(&mut rx), vec![AgentCommand::CloseShop]);
        let scene = app.world().resource::<SceneState>();
        assert!(scene.snapshot.chat.is_empty());
        assert!(scene.local_toasts.is_empty());
    }

    fn add_vendor(app: &mut App) {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.shop.as_mut().unwrap().vendor_id = 7;
        scene.snapshot.entities.push(kuluu_snapshot::Entity {
            id: 7,
            act_index: 54,
            kind: kuluu_snapshot::EntityKind::Npc,
            name: None,
            pos: kuluu_snapshot::Vec3::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        });
    }

    /// The server moving the vendor away leaves the window open; the player
    /// walking out of reach of the open position still closes it.
    #[test]
    fn a_vendor_moved_by_the_server_keeps_the_shop_open() {
        let (mut app, mut rx) = app(true);
        add_vendor(&mut app);
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities[0]
            .pos
            .x = 14.0;
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Shop
        ));
        assert!(drain(&mut rx).is_empty());
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .x = VENDOR_RANGE_YALMS + 1.0;
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert_eq!(drain(&mut rx), vec![AgentCommand::CloseShop]);
    }

    /// A K.O. closes the window and the revive does not bring it back.
    #[test]
    fn a_ko_closes_the_shop_and_the_revive_does_not_reopen_it() {
        let (mut app, mut rx) = app(true);
        let member = |hp_pct| kuluu_snapshot::PartyMember {
            id: 1,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct,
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
        };
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(1);
            scene.snapshot.party = vec![member(0)];
        }
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app.world().resource::<ShopScreenState>().dismissed);
        assert_eq!(drain(&mut rx), vec![AgentCommand::CloseShop]);
        app.world_mut().resource_mut::<SceneState>().snapshot.party = vec![member(100)];
        app.update();
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(app.world().resource::<ShopScreenState>().dismissed);
    }

    #[test]
    fn logout_releases_the_mode_and_the_dismissal_latch() {
        let (mut app, _rx) = app(true);
        {
            let mut screen = app.world_mut().resource_mut::<ShopScreenState>();
            screen.last_side = Some(ShopMode::Sell);
            screen.dismiss();
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        let screen = app.world().resource::<ShopScreenState>();
        assert!(!screen.dismissed);
        assert_eq!(screen.last_side, None, "logout clears the remembered side");
    }

    #[test]
    fn reopening_a_shop_in_the_same_session_keeps_the_last_side() {
        let (mut app, mut rx) = app(true);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        {
            let screen = app.world().resource::<ShopScreenState>();
            assert_eq!(screen.focus, ShopFocus::List);
            assert_eq!(screen.mode, ShopMode::Sell);
        }
        press(&mut app, Key::Escape);
        press(&mut app, Key::Escape);
        assert_eq!(drain(&mut rx), vec![AgentCommand::CloseShop]);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        app.world_mut().resource_mut::<SceneState>().snapshot.shop = None;
        app.update();
        app.world_mut().resource_mut::<SceneState>().snapshot.shop =
            Some(kuluu_snapshot::ShopState {
                opened: true,
                ..Default::default()
            });
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Shop
        ));
        let screen = app.world().resource::<ShopScreenState>();
        assert_eq!(screen.focus, ShopFocus::Menu);
        assert_eq!(screen.menu_mode(), ShopMode::Sell);
    }

    #[test]
    fn a_zone_change_clears_the_remembered_side() {
        let (mut app, _rx) = app(true);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(231);
        app.update();
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        assert_eq!(
            app.world().resource::<ShopScreenState>().mode,
            ShopMode::Sell
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(232);
        app.update();
        let screen = app.world().resource::<ShopScreenState>();
        assert_eq!(screen.last_side, None);
        assert_eq!(screen.menu_cursor, 0);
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

    fn open_shop_scene(guild: bool) -> SceneState {
        SceneState {
            snapshot: kuluu_snapshot::SceneSnapshot {
                shop: Some(kuluu_snapshot::ShopState {
                    opened: true,
                    guild: guild.then(kuluu_snapshot::GuildShop::default),
                    ..Default::default()
                }),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn choosing_a_side_at_a_guild_asks_for_its_list_and_a_plain_shop_does_not() {
        let bindings = Bindings::default();
        for sell in [false, true] {
            for (mut scene, asks) in [
                (open_shop_scene(true), true),
                (open_shop_scene(false), false),
            ] {
                let (tx, mut rx) = tokio::sync::mpsc::channel(4);
                let mut screen = ShopScreenState::default();
                if sell {
                    screen.move_menu_cursor(1);
                }
                handle_menu_key(&Key::Enter, &bindings, &mut screen, &mut scene, &tx);
                assert_eq!(screen.focus, ShopFocus::List);
                match rx.try_recv() {
                    Ok(AgentCommand::GuildShopList { sell: asked }) => {
                        assert!(asks);
                        assert_eq!(asked, sell);
                    }
                    Err(_) => assert!(!asks),
                    Ok(other) => panic!("unexpected {other:?}"),
                }
            }
        }
    }

    const GUILD_VENDOR: u32 = 17_719_384;
    const WOLF_HIDE: u16 = 858;
    const DHALMEL_HIDE: u16 = 857;

    fn stack(index: u8, item_no: u16, quantity: u32) -> kuluu_snapshot::InventoryItem {
        kuluu_snapshot::InventoryItem {
            container: ffxi_proto::map::container::LOC_INVENTORY,
            index,
            item_no,
            quantity,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        }
    }

    /// Kueh Igunahmori's sell list as the reference showed it, Dhalmel Hide
    /// at 300 G and Wolf Hide at 187 G, with `wolf_hides` held in slot 42.
    fn guild_sell_scene(wolf_hides: u32) -> SceneState {
        let ware = |item_no, price| kuluu_snapshot::GuildWare {
            item_no,
            count: 0,
            max: 120,
            price,
        };
        let mut items = vec![stack(1, 13_014, 1)];
        if wolf_hides > 0 {
            items.push(stack(42, WOLF_HIDE, wolf_hides));
        }
        SceneState {
            snapshot: kuluu_snapshot::SceneSnapshot {
                shop: Some(kuluu_snapshot::ShopState {
                    opened: true,
                    vendor_id: GUILD_VENDOR,
                    guild: Some(kuluu_snapshot::GuildShop {
                        sell: vec![ware(DHALMEL_HIDE, 300), ware(WOLF_HIDE, 187)],
                        sell_complete: true,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                containers: vec![kuluu_snapshot::ContainerView {
                    id: ffxi_proto::map::container::LOC_INVENTORY,
                    capacity: 80,
                    items,
                }],
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn guild_sell_screen() -> ShopScreenState {
        let mut screen = ShopScreenState::default();
        screen.move_menu_cursor(1);
        screen.enter_list();
        screen
    }

    fn press_shop(
        key: Key,
        screen: &mut ShopScreenState,
        scene: &mut SceneState,
        tx: &Sender<AgentCommand>,
    ) {
        let bindings = Bindings::default();
        let _ = handle_shop_key(&key, &bindings, screen, scene, tx);
    }

    #[test]
    fn the_guild_sell_list_opens_on_the_inventory_row_and_dims_unheld_wares() {
        let scene = guild_sell_scene(1);
        let screen = guild_sell_screen();
        let rows = shop::screen_rows(&screen, &scene.snapshot);
        assert_eq!(
            rows.iter()
                .map(|r| (r.item_no, r.price, r.sellable))
                .collect::<Vec<_>>(),
            [
                (INVENTORY_ROW_ITEM, 0, true),
                (DHALMEL_HIDE, 300, false),
                (WOLF_HIDE, 187, true),
            ]
        );
        assert_eq!(screen.cursor, 0, "the inventory row has the cursor");
    }

    /// The reference's single wolf hide: Enter on the ware opens its stack,
    /// Enter on the stack skips the count and asks Sell/Cancel on Cancel,
    /// Cancel sends nothing, and Sell sends one 0x0AC for slot 42.
    #[test]
    fn one_held_ware_skips_the_count_and_one_confirmed_sale_is_sent() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut scene = guild_sell_scene(1);
        let mut screen = guild_sell_screen();
        press_shop(Key::ArrowDown, &mut screen, &mut scene, &tx);
        press_shop(Key::ArrowDown, &mut screen, &mut scene, &tx);
        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        assert_eq!(screen.guild_sell, GuildSellView::Item(WOLF_HIDE));
        let rows = shop::screen_rows(&screen, &scene.snapshot);
        assert_eq!(
            rows.iter()
                .map(|r| (r.index, r.item_no, r.price, r.quantity))
                .collect::<Vec<_>>(),
            [(42, WOLF_HIDE, 187, 1)]
        );
        assert!(rx.try_recv().is_err(), "opening the stack sends nothing");

        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        assert_eq!(screen.focus, ShopFocus::Confirm);
        assert!(!screen.confirm_yes, "Cancel is the default answer");
        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        assert_eq!(screen.focus, ShopFocus::List);
        assert!(rx.try_recv().is_err(), "Cancel sends nothing");

        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        press_shop(Key::ArrowUp, &mut screen, &mut scene, &tx);
        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        match rx.try_recv() {
            Ok(AgentCommand::GuildSell {
                vendor_id,
                item_no,
                item_index,
                qty,
            }) => assert_eq!(
                (vendor_id, item_no, item_index, qty),
                (GUILD_VENDOR, WOLF_HIDE, 42, 1)
            ),
            other => panic!("expected one guild sale, got {other:?}"),
        }
        assert!(rx.try_recv().is_err(), "one answer sends one sale");
    }

    #[test]
    fn a_held_stack_opens_the_count_control() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut scene = guild_sell_scene(12);
        let mut screen = guild_sell_screen();
        screen.set_cursor(2, 3);
        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        assert_eq!(screen.focus, ShopFocus::Quantity);
        let count = screen.quantity.expect("count control");
        assert_eq!((count.value, count.max), (1, 12));
        press_shop(Key::Escape, &mut screen, &mut scene, &tx);
        assert_eq!(screen.focus, ShopFocus::List);
        assert!(rx.try_recv().is_err(), "leaving the count sends nothing");
    }

    #[test]
    fn a_stack_that_changed_before_the_answer_is_not_sold() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let mut scene = guild_sell_scene(1);
        let mut screen = guild_sell_screen();
        screen.set_cursor(2, 3);
        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        press_shop(Key::ArrowUp, &mut screen, &mut scene, &tx);
        // The hide leaves slot 42 before the player answers.
        scene.snapshot.containers[0]
            .items
            .retain(|it| it.index != 42);
        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        assert!(rx.try_recv().is_err(), "a stale slot sends nothing");
        assert_eq!(screen.focus, ShopFocus::List);
    }

    #[test]
    fn the_inventory_row_opens_every_stack_and_cancel_returns_to_it() {
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        let mut scene = guild_sell_scene(1);
        let mut screen = guild_sell_screen();
        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        assert_eq!(screen.guild_sell, GuildSellView::Inventory);
        let rows = shop::screen_rows(&screen, &scene.snapshot);
        assert_eq!(
            rows.iter()
                .map(|r| (r.index, r.sellable))
                .collect::<Vec<_>>(),
            [(1, false), (42, true)],
            "every stack is listed; only the guild's ware can be sold"
        );
        // A stack the guild does not buy does nothing.
        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        assert_eq!(screen.focus, ShopFocus::List);

        press_shop(Key::Escape, &mut screen, &mut scene, &tx);
        assert_eq!(screen.guild_sell, GuildSellView::Merchandise);
        assert_eq!((screen.focus, screen.cursor), (ShopFocus::List, 0));
        press_shop(Key::Escape, &mut screen, &mut scene, &tx);
        assert_eq!(screen.focus, ShopFocus::Menu);
    }

    #[test]
    fn cancel_from_a_ware_returns_to_its_row() {
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        let mut scene = guild_sell_scene(1);
        let mut screen = guild_sell_screen();
        screen.set_cursor(2, 3);
        press_shop(Key::Enter, &mut screen, &mut scene, &tx);
        press_shop(Key::Escape, &mut screen, &mut scene, &tx);
        assert_eq!(screen.guild_sell, GuildSellView::Merchandise);
        assert_eq!(screen.cursor, 2);
        assert_eq!(screen.sale_vendor, None);
    }

    /// After the last hide sells, the reference kept the emptied stack list
    /// up; a plain shop's emptied list returns to the picker.
    #[test]
    fn an_emptied_guild_stack_list_keeps_focus() {
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        let mut scene = guild_sell_scene(0);
        // No vendor anchor, so the range check leaves the window up.
        scene.snapshot.shop.as_mut().unwrap().vendor_id = 0;
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .insert_resource(CommandTx(tx))
            .insert_resource(scene);
        let mut screen = guild_sell_screen();
        screen.guild_sell = GuildSellView::Item(WOLF_HIDE);
        app.insert_resource(screen);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Shop;
        app.add_systems(Update, shop_mode_sync_system);
        app.update();
        let screen = app.world().resource::<ShopScreenState>();
        assert_eq!(screen.focus, ShopFocus::List);
        assert_eq!(screen.guild_sell, GuildSellView::Item(WOLF_HIDE));
    }

    fn regular_shop_with_bag(
        expected_items: u16,
        list_reset: u32,
        items: Vec<kuluu_snapshot::ShopItem>,
    ) -> SceneState {
        SceneState {
            snapshot: kuluu_snapshot::SceneSnapshot {
                zone_id: Some(231),
                shop: Some(kuluu_snapshot::ShopState {
                    opened: true,
                    vendor_id: 0,
                    expected_items,
                    list_reset,
                    items,
                    ..Default::default()
                }),
                containers: vec![kuluu_snapshot::ContainerView {
                    id: ffxi_proto::map::container::LOC_INVENTORY,
                    capacity: 80,
                    items: vec![stack(1, 4148, 3), stack(2, 4149, 1), stack(3, 4150, 1)],
                }],
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn sync_regular_shop(scene: SceneState) -> ShopScreenState {
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<ShopScreenState>()
            .insert_resource(CommandTx(tx))
            .insert_resource(scene);
        app.add_systems(Update, shop_mode_sync_system);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Shop;
        {
            let mut screen = app.world_mut().resource_mut::<ShopScreenState>();
            screen.move_menu_cursor(1);
            screen.enter_list();
            screen.cursor = 2;
            assert_eq!(
                (screen.mode, screen.focus),
                (ShopMode::Sell, ShopFocus::List)
            );
        }
        app.update();
        app.world().resource::<ShopScreenState>().clone()
    }

    /// s2c 0x040 pops the open list to the Buy/Sell picker once and leaves
    /// the window open.
    #[test]
    fn a_server_list_reset_returns_to_the_buy_sell_picker() {
        let screen = sync_regular_shop(regular_shop_with_bag(0, 1, Vec::new()));
        assert_eq!(screen.focus, ShopFocus::Menu);
        assert_eq!(screen.menu_cursor, 1, "the picker cursor stays on Sell");
        assert_eq!(screen.cursor, 0);
        assert_eq!(screen.seen_list_reset, 1);
    }

    /// After s2c 0x040 the reference's Buy selection shows the previous rows
    /// again with no server packet; the reset pops the list only once.
    #[test]
    fn a_buy_selection_after_the_list_reset_shows_the_kept_rows() {
        let item = kuluu_snapshot::ShopItem {
            price: 80,
            item_no: 4148,
            shop_index: 0,
            skill: 0,
            guild_info: 0,
        };
        let scene = regular_shop_with_bag(1, 1, vec![item]);
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<ShopScreenState>()
            .insert_resource(CommandTx(tx))
            .insert_resource(scene);
        app.add_systems(Update, shop_mode_sync_system);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Shop;
        app.world_mut()
            .resource_mut::<ShopScreenState>()
            .enter_list();
        app.update();
        assert_eq!(
            app.world().resource::<ShopScreenState>().focus,
            ShopFocus::Menu,
            "the reset pops the open list"
        );
        let tx = app.world().resource::<CommandTx>().0.clone();
        let mut screen = app.world().resource::<ShopScreenState>().clone();
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            press_shop(Key::Enter, &mut screen, &mut scene, &tx);
            assert_eq!(screen.focus, ShopFocus::List);
            assert_eq!(shop::screen_rows(&screen, &scene.snapshot).len(), 1);
        }
        *app.world_mut().resource_mut::<ShopScreenState>() = screen;
        app.update();
        assert_eq!(
            app.world().resource::<ShopScreenState>().focus,
            ShopFocus::List,
            "the kept rows stay listed"
        );
    }

    /// Before the stock list lands, s2c 0x03E has announced its row count; an
    /// empty table then is still loading and the player may browse Sell.
    #[test]
    fn a_shop_list_still_loading_keeps_the_sell_list_open() {
        let screen = sync_regular_shop(regular_shop_with_bag(5, 0, Vec::new()));
        assert_eq!(screen.focus, ShopFocus::List);
        assert_eq!(screen.cursor, 2);
    }

    #[test]
    fn a_guild_count_is_bounded_by_stock_stack_and_purse() {
        let ware = |quantity| ShopRow {
            index: 0,
            item_no: 848,
            quantity,
            price: 2_709,
            sellable: true,
            guild_rank: None,
        };
        let stack = u32::from(ffxi_vocab::item_flags::stack_size(848));
        assert!(stack >= 2, "the fixture ware stacks");
        let count = |quantity, gil| {
            begin_quantity(ShopMode::Buy, &ware(quantity), gil).map(|count| count.max)
        };
        assert_eq!(count(2, 6_071), Some(2), "stock 2, purse for 2");
        assert_eq!(count(1, 6_071), None, "one in stock needs no count");
        assert_eq!(count(9, 6_071), Some(2), "the purse caps it");
        assert_eq!(
            count(9, 100_000),
            Some(9u32.min(stack)),
            "stock or stack caps it"
        );
    }
}
