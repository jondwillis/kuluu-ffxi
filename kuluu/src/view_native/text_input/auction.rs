use super::window_cues::{auction_click_cue, auction_cue, WindowCues};
use super::*;

use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
use kuluu_render::audio_state::MenuCue;

use kuluu_render::hud::auction::sort_memory::SortKey;
use kuluu_render::hud::auction::{
    self, AhNode, AhRegion, AhScreen, AuctionScreenState, AuctionSellInventory, CatalogOverlay,
    HistoryReturn, ItemMenuUse, SaleUnit, SellPick, SortChoice, YesNo,
};
use kuluu_render::hud::digit_spinner::DigitSpinner;

/// Owns the auction screen's open/close reconciliation, fee-quote promotion,
/// key and pointer routing, and logout cleanup (kuluu-next-7m8.2). The
/// session keeps AuctionFlow and search transport; the HUD keeps
/// presentation. Without this plugin the client never enters
/// `InputMode::Auction`.
pub struct AuctionUiPlugin;

impl Plugin for AuctionUiPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input, AppPhase};
        app.init_resource::<AuctionScreenState>()
            .init_resource::<AuctionSellInventory>()
            .init_resource::<AuctionSyncCursor>()
            .add_message::<auction::AuctionRowActivated>()
            .add_message::<CommandFeedbackEmitted>()
            .add_systems(
                Update,
                (
                    auction_mode_sync_system
                        .after(super::bazaar_mode_sync_system)
                        .before(super::MapInputSet::EventSync)
                        .before(input::handle_input_system)
                        .before(super::text_input_system),
                    // After the shared dispatcher, which ignores Auction mode: a key
                    // that closes the screen must not reach world handling.
                    (auction_input_system, auction_mouse_system)
                        .chain()
                        .after(super::text_input_system)
                        .after(super::mouse_nav_dispatch_system)
                        .before(input::dispatch_target_change_system),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset_auction_screen);
    }
}

/// The open-edge cursor and the last activated server generation. Reset on
/// logout so the next session's first open activates the screen.
#[derive(Resource, Default)]
pub struct AuctionSyncCursor {
    event_cursor: u64,
    seen_generation: u32,
    /// Where the player stood when the screen opened; the range check
    /// measures from here, not from the counter.
    anchor: Option<kuluu_snapshot::Vec3>,
    /// The screen was open at the last sync, so its close is reported once.
    was_open: bool,
}

/// How far the player may walk from where the auction screen opened before
/// it closes. The reference stayed open at 5.9 yalms and closed at 6.155
/// Whether it measures in 3D or on the ground is unresolved, so this uses
/// the ground plane (kuluu-next-56mk.5).
const AUCTION_RANGE_YALMS: f32 = 6.0;

/// The chat keys open the editor over the auction screen, which stays open;
/// closing the line returns to it. `/` starts the line
/// with the slash its key would have typed.
pub(super) fn chat_opener(key: &Key, key_code: KeyCode, bindings: &Bindings) -> Option<InputMode> {
    if bindings.matches_logical(Action::OpenChat, key) {
        Some(InputMode::Chat(ChatBuffer::empty()))
    } else if bindings.matches_keycode(Action::OpenChatCommand, key_code) {
        Some(InputMode::Chat(ChatBuffer::with_prefix("/")))
    } else {
        None
    }
}

/// Whether the player has left the auction screen's range.
fn out_of_range(anchor: kuluu_snapshot::Vec3, here: kuluu_snapshot::Vec3) -> bool {
    (here.x - anchor.x).hypot(here.y - anchor.y) > AUCTION_RANGE_YALMS
}

/// Routes keys to the auction screen while its mode is active. Keys after the
/// one that closes the screen are dropped for that frame. The cutscene input
/// lock keeps priority.
#[allow(clippy::too_many_arguments)]
fn auction_input_system(
    mut events: KeyEventStreams,
    mut mode: ResMut<InputMode>,
    cutscene_mode: Res<kuluu_render::cutscene::CutsceneMode>,
    bindings: Res<Bindings>,
    cmd_tx: Res<CommandTx>,
    mut scene_state: ResMut<SceneState>,
    mut screen: ResMut<AuctionScreenState>,
    inv: Res<AuctionSellInventory>,
    mut cues: WindowCues,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys = events.keyboard.read().chain(pad_synth.iter());
    if cutscene_mode.active && scene_state.snapshot.dialog.is_some() {
        return;
    }
    for ev in keys {
        if !matches!(*mode, InputMode::Auction) {
            return;
        }
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if bindings.matches_logical(Action::NavConfirm, &ev.logical_key)
            && refused_for_unanswered_bid(&screen, &scene_state.snapshot)
        {
            refuse_row(&mut feedback, &mut cues);
            continue;
        }
        let before = screen.clone();
        let ignored = busy_ignores(&scene_state.snapshot);
        let next = handle_auction_key(
            &ev.logical_key,
            &bindings,
            &mut screen,
            &mut scene_state,
            &inv,
            &cmd_tx.0,
        );
        if !ignored {
            cues.report(auction_cue(
                &ev.logical_key,
                &bindings,
                &before,
                &screen,
                &inv,
                &scene_state.snapshot,
            ));
        }
        if let Some(next) = next {
            *mode = next;
        }
    }
}

/// A clicked row answers as Enter would on it.
fn auction_mouse_system(
    mut activated: MessageReader<auction::AuctionRowActivated>,
    mut mode: ResMut<InputMode>,
    cmd_tx: Res<CommandTx>,
    mut scene_state: ResMut<SceneState>,
    mut screen: ResMut<AuctionScreenState>,
    inv: Res<AuctionSellInventory>,
    (mut cues, mut feedback): (WindowCues, MessageWriter<CommandFeedbackEmitted>),
) {
    for ev in activated.read() {
        if matches!(*mode, InputMode::Auction) {
            let snapshot = &scene_state.snapshot;
            if !busy_ignores(snapshot) {
                auction::apply_hover(&mut screen, snapshot, inv.rows.len(), ev.region, ev.slot);
                if !refused_for_unanswered_bid(&screen, snapshot) {
                    cues.report(auction_click_cue(&screen, &inv, snapshot));
                }
            }
            match auction_click(
                ev.region,
                ev.slot,
                &mut screen,
                &mut scene_state,
                &inv,
                &cmd_tx.0,
            ) {
                Ok(Some(next)) => *mode = next,
                Ok(None) => {}
                Err(BidUnanswered) => refuse_row(&mut feedback, &mut cues),
            }
        }
    }
}

/// Whether Enter on the row under the cursor is refused because an own bid has
/// no result yet: a row of the bid list or of Sales Status
/// (docs/charts/chat-client-side-lines.md#auction-house-result-lines).
fn refused_for_unanswered_bid(
    screen: &AuctionScreenState,
    snap: &kuluu_snapshot::SceneSnapshot,
) -> bool {
    snap.auction.bid_unanswered
        && match screen.screen {
            AhScreen::Catalog {
                cursor,
                overlay: None,
            } => auction::catalog_rows(screen, snap).get(cursor).is_some(),
            AhScreen::SalesStatus { .. } => true,
            _ => false,
        }
}

fn refuse_row(feedback: &mut MessageWriter<CommandFeedbackEmitted>, cues: &mut WindowCues) {
    feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
        MessageResource::Errors,
        error_message::BID_UNANSWERED,
    )));
    cues.report([MenuCue::Refuse]);
}

/// A click that [`refused_for_unanswered_bid`] turned away.
#[derive(Debug)]
struct BidUnanswered;

/// A screen left open across logout does not carry into the next session.
fn reset_auction_screen(
    mut mode: ResMut<InputMode>,
    mut screen: ResMut<AuctionScreenState>,
    mut cursor: ResMut<AuctionSyncCursor>,
) {
    if matches!(*mode, InputMode::Auction) {
        *mode = InputMode::World;
    }
    screen.close();
    screen.forget_menu_rows();
    cursor.seen_generation = 0;
    cursor.anchor = None;
    cursor.was_open = false;
}

/// Drive `InputMode` in lock-step with the AH counter:
/// - the s2c Open push arrives as an edge-triggered `ViewerEvent` (the
///   snapshot's `open` flag stays true until zone change, so a repeat visit is
///   only visible on the event stream);
/// - zone change resets the session's auction state, closing the UI;
/// - walking out of range closes the UI;
/// - any close is reported to the session, which then prints a held bid line;
/// - while the screen is open, a return to the world (chat closing) returns
///   to the screen instead;
/// - a landed fee quote promotes Price Set to the fee confirm dialog.
pub fn auction_mode_sync_system(
    mut state: ResMut<SceneState>,
    events: Res<kuluu_render::EventLog>,
    prediction: Option<Res<crate::view_native::input::LocalPlayerPrediction>>,
    mut sync: ResMut<AuctionSyncCursor>,
    mut mode: ResMut<InputMode>,
    mut screen: ResMut<kuluu_render::hud::auction::AuctionScreenState>,
    cmd_tx: Option<Res<CommandTx>>,
) {
    let total = events.pushed_total;
    let len = events.recent.len() as u64;
    let first_global = total - len;
    let mut opened = false;
    for i in sync.event_cursor.max(first_global)..total {
        if matches!(
            events.recent[(i - first_global) as usize],
            kuluu_snapshot::ViewerEvent::AuctionMenuOpened
        ) {
            opened = true;
        }
    }
    sync.event_cursor = total;
    // A lagged event stream can drop the Open edge; the snapshot generation
    // still records it, so each server open activates the screen exactly once.
    let generation = state.snapshot.auction.open_generation;
    if generation != sync.seen_generation {
        sync.seen_generation = generation;
        opened |= state.snapshot.auction.open;
    }
    // The reference dropped an open that arrived while an event frame was
    // up. The frame kept the cursor, and the window did not appear after the
    // event ended (kuluu-next-yxn4.28).
    if state.snapshot.dialog.is_some() {
        opened = false;
    }

    let here = prediction
        .as_deref()
        .filter(|prediction| prediction.initialized)
        .map_or(state.snapshot.self_pos.pos, |prediction| {
            kuluu_snapshot::Vec3 {
                x: prediction.pos.x,
                y: prediction.pos.y,
                z: prediction.pos.z,
            }
        });

    if opened && !screen.active {
        screen.open();
        sync.anchor = Some(here);
        *mode = InputMode::Auction;
    }

    let left_range = sync.anchor.is_some_and(|anchor| out_of_range(anchor, here));
    if screen.active && (!state.snapshot.auction.open || left_range) {
        screen.close();
    }
    if !screen.active {
        sync.anchor = None;
        if matches!(*mode, InputMode::Auction) {
            *mode = InputMode::World;
        }
    } else if matches!(*mode, InputMode::World) {
        *mode = InputMode::Auction;
    }
    if sync.was_open && !screen.active {
        if let Some(cmd_tx) = cmd_tx.as_deref() {
            send(&cmd_tx.0, &mut state, AgentCommand::AhWindowClosed);
        }
    }
    sync.was_open = screen.active;

    let quote = state.snapshot.auction.fee_quote;
    if let Some(line) = promote_awaited_quote(&mut screen, quote.as_ref()) {
        push_system_chat_line(&mut state, line);
    }
}

/// Advances Price Set to Fee Confirm once the quote for this exact listing
/// lands. An earlier quote for another slot, item, stack mode, or price
/// leaves the screen waiting (kuluu-next-uiy).
///
/// Returns the fee line the chat log prints as the prompt opens. The
/// reference prints it then, once, and not again after the listing is placed
/// (a refused listing still showed the fee line).
fn promote_awaited_quote(
    screen: &mut kuluu_render::hud::auction::AuctionScreenState,
    quote: Option<&kuluu_snapshot::AhFeeQuote>,
) -> Option<String> {
    if !screen.awaiting_quote {
        return None;
    }
    let (
        AhScreen::SellPrice {
            sell,
            stack,
            spinner,
        },
        Some(quote),
    ) = (&screen.screen, quote)
    else {
        return None;
    };
    let (sell, stack, price) = (*sell, *stack, spinner.value);
    if (
        quote.inventory_slot,
        quote.item_no,
        quote.stack,
        quote.asking_price,
    ) != (sell.inv_slot, sell.item_no, stack, price)
    {
        return None;
    }
    screen.awaiting_quote = false;
    screen.screen = AhScreen::FeeConfirm {
        sell,
        stack,
        price,
        // The reference fee prompt opens on No (kuluu-next-dth,
        // ah-sell-20261028 r15/r19).
        cursor: YesNo::No,
    };
    Some(auction::fee_confirm_text(
        stack.then_some(sell.quantity),
        quote.fee,
    ))
}

/// Returns whether the command was accepted; a dropped one is reported.
fn send(cmd_tx: &Sender<AgentCommand>, scene: &mut SceneState, cmd: AgentCommand) -> bool {
    match cmd_tx.try_send(cmd) {
        Ok(()) => true,
        Err(e) => {
            push_debug_chat_line(scene, format!("[auction] command dropped: {e}"));
            false
        }
    }
}

fn browse(
    screen: &mut AuctionScreenState,
    scene: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    category: u8,
) {
    send(
        cmd_tx,
        scene,
        AgentCommand::AhBrowse {
            category,
            sorts: screen.sorts.clone(),
        },
    );
}

/// Whether the open request takes the keys away. A bid that waits for its line takes none: the
/// session refuses a second bid before its result
/// (docs/charts/chat-client-side-lines.md#auction-house-result-lines). A download takes every
/// key; the reference behaviour there is unverified.
fn busy_ignores(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    snap.auction.busy == Some(kuluu_snapshot::AuctionBusy::Downloading)
}

/// Keyboard handling for the AH screens. Mode transitions in/out of
/// `InputMode::Auction` are owned by [`auction_mode_sync_system`]; Esc at the
/// root closes the UI client-side (retail keeps no server-side "closed"
/// notion).
/// That retail keeps none is unverified.
#[allow(clippy::too_many_arguments)]
fn handle_auction_key(
    key: &Key,
    bindings: &Bindings,
    screen: &mut AuctionScreenState,
    scene_state: &mut SceneState,
    inv: &AuctionSellInventory,
    cmd_tx: &Sender<AgentCommand>,
) -> Option<InputMode> {
    if busy_ignores(&scene_state.snapshot) {
        return None;
    }

    if bindings.matches_logical(Action::NavUp, key) {
        nav_vertical(screen, scene_state, inv, true);
        return None;
    }
    if bindings.matches_logical(Action::NavDown, key) {
        nav_vertical(screen, scene_state, inv, false);
        return None;
    }
    if bindings.matches_logical(Action::NavLeft, key) {
        nav_horizontal(screen, scene_state, inv, false);
        return None;
    }
    if bindings.matches_logical(Action::NavRight, key) {
        nav_horizontal(screen, scene_state, inv, true);
        return None;
    }
    if bindings.matches_logical(Action::NavCancel, key) {
        keep_item_menu_cursor(screen, &scene_state.snapshot);
        return cancel(screen, inv);
    }
    if bindings.matches_logical(Action::NavConfirm, key) {
        return auction_confirm(screen, scene_state, inv, cmd_tx);
    }
    None
}

/// An item menu that closes without a choice still reopens on the row its cursor was left on.
fn keep_item_menu_cursor(screen: &mut AuctionScreenState, snap: &kuluu_snapshot::SceneSnapshot) {
    let AhScreen::Catalog {
        cursor,
        overlay: Some(CatalogOverlay::ItemMenu {
            cursor: menu_cursor,
        }),
    } = screen.screen
    else {
        return;
    };
    let Some(row) = auction::catalog_rows(screen, snap).get(cursor).copied() else {
        return;
    };
    // A menu only looked at leaves the memory of another list row in place.
    if menu_cursor != screen.item_menu_row(row.item_id, row.stack) {
        screen.item_menu_use = Some(ItemMenuUse {
            item_id: row.item_id,
            stack: row.stack,
            row: menu_cursor,
        });
    }
}

/// Up/Down: wrap top↔bottom in menus; stop at both ends of an item list; step the active digit in a
/// price spinner.
fn nav_vertical(
    screen: &mut AuctionScreenState,
    scene_state: &SceneState,
    inv: &AuctionSellInventory,
    up: bool,
) {
    if step_confirm(&mut screen.screen, true, !up) {
        return;
    }
    let snap = &scene_state.snapshot;
    let catalog_len = auction::catalog_rows(screen, snap).len();
    let sort_len = screen
        .browse_leaf_node()
        .map(|l| auction::sort_rows(l.id).len())
        .unwrap_or(0);
    let wrap = |c: usize, len: usize| {
        if up {
            auction::wrap_up(c, len)
        } else {
            auction::wrap_down(c, len)
        }
    };
    match &mut screen.screen {
        AhScreen::Root { cursor } => *cursor = wrap(*cursor, 3),
        AhScreen::Category { path, cursor } => {
            let len = auction::menu_children(path).map(|c| c.len()).unwrap_or(0);
            *cursor = wrap(*cursor, len);
        }
        AhScreen::Catalog {
            overlay: Some(CatalogOverlay::ItemMenu { cursor }),
            ..
        } => *cursor = wrap(*cursor, 3),
        AhScreen::Catalog {
            overlay: Some(CatalogOverlay::Sort { cursor }),
            ..
        } => *cursor = wrap(*cursor, sort_len),
        AhScreen::Catalog { overlay: None, .. } => screen.step_items(catalog_len, !up),
        AhScreen::History { .. } => {}
        AhScreen::BidPrice { spinner, .. } | AhScreen::SellPrice { spinner, .. } => {
            if up {
                spinner.up();
            } else {
                spinner.down();
            }
        }
        AhScreen::SellList { .. } => screen.step_items(inv.rows.len(), !up),
        AhScreen::FeeConfirm { .. }
        | AhScreen::BidConfirm { .. }
        | AhScreen::SellConfirm { .. }
        | AhScreen::PlaceConfirm { .. }
        | AhScreen::StopSaleConfirm { .. } => {}
        AhScreen::SalesStatus { cursor } => *cursor = wrap(*cursor, auction::SALES_SLOTS),
        // The cursor rests on a dim row too; Enter on it does nothing.
        AhScreen::SaleMenu { cursor, .. } => *cursor = wrap(*cursor, auction::SALE_MENU_LEN),
    }
}

/// Left/Right: page in item lists (Left = page up, Right = page down, no
/// wrap), keeping the cursor's row on the page; move the digit column in a price spinner; move a side-by-side Yes/No.
fn nav_horizontal(
    screen: &mut AuctionScreenState,
    scene_state: &SceneState,
    inv: &AuctionSellInventory,
    forward: bool,
) {
    if step_confirm(&mut screen.screen, false, forward) {
        return;
    }
    let snap = &scene_state.snapshot;
    let catalog_len = auction::catalog_rows(screen, snap).len();
    match &mut screen.screen {
        AhScreen::Catalog { overlay: None, .. } => screen.page_items(catalog_len, forward),
        AhScreen::SellList { .. } => screen.page_items(inv.rows.len(), forward),
        AhScreen::BidPrice { spinner, .. } | AhScreen::SellPrice { spinner, .. } => {
            if forward {
                spinner.right();
            } else {
                spinner.left();
            }
        }
        _ => {}
    }
}

/// Applies one arrow to the open two-choice box and says whether one is open. The reference asks
/// Sell or Cancel in its `shopsell` box and every auction question in `comyn`.
fn step_confirm(screen: &mut AhScreen, vertical: bool, forward: bool) -> bool {
    let (shape, cursor) = match screen {
        AhScreen::SellConfirm { cursor, .. } => (ConfirmShape::Stacked, cursor),
        AhScreen::FeeConfirm { cursor, .. }
        | AhScreen::BidConfirm { cursor, .. }
        | AhScreen::PlaceConfirm { cursor, .. }
        | AhScreen::StopSaleConfirm { cursor, .. } => (ConfirmShape::SideBySide, cursor),
        _ => return false,
    };
    let row = usize::from(*cursor == YesNo::No);
    if shape.step(row, vertical, forward) != row {
        *cursor = cursor.toggled();
    }
    true
}

/// Esc: back out one level, retail-style; `Some(World)` only when closing the
/// whole UI from the root menu.
/// The retail style is unverified.
fn cancel(screen: &mut AuctionScreenState, inv: &AuctionSellInventory) -> Option<InputMode> {
    screen.remember_menu_row();
    match &screen.screen {
        AhScreen::Root { .. } => {
            screen.close();
            return Some(InputMode::World);
        }
        AhScreen::Category { path, .. } => {
            if path.is_empty() {
                screen.screen = AhScreen::Root { cursor: 0 };
            } else {
                let mut path = path.clone();
                let cursor = path.pop().unwrap_or(0);
                screen.screen = AhScreen::Category { path, cursor };
            }
        }
        AhScreen::Catalog {
            overlay: Some(CatalogOverlay::Sort { .. }),
            cursor,
        } => {
            screen.screen = AhScreen::Catalog {
                cursor: *cursor,
                overlay: Some(CatalogOverlay::ItemMenu { cursor: 2 }),
            };
        }
        AhScreen::Catalog {
            overlay: Some(CatalogOverlay::ItemMenu { .. }),
            cursor,
        } => {
            screen.screen = AhScreen::Catalog {
                cursor: *cursor,
                overlay: None,
            };
        }
        AhScreen::Catalog { overlay: None, .. } => {
            screen.screen = AhScreen::Category {
                path: screen.browse_path.clone(),
                cursor: screen.browse_leaf,
            };
        }
        AhScreen::History {
            return_to: HistoryReturn::Catalog,
        } => {
            screen.screen = AhScreen::Catalog {
                cursor: screen.catalog_cursor,
                overlay: None,
            };
        }
        // A listing's price history returns to the list, not the side menu.
        AhScreen::History {
            return_to: HistoryReturn::SalesStatus { slot },
        } => {
            screen.screen = AhScreen::SalesStatus { cursor: *slot };
        }
        AhScreen::BidPrice { .. } => {
            screen.screen = AhScreen::Catalog {
                cursor: screen.catalog_cursor,
                overlay: None,
            };
        }
        AhScreen::BidConfirm {
            item_no,
            stack,
            spinner,
            ..
        } => {
            screen.screen = AhScreen::BidPrice {
                item_no: *item_no,
                stack: *stack,
                spinner: spinner.clone(),
            };
        }
        AhScreen::SellList { .. } => {
            screen.screen = AhScreen::Root { cursor: 1 };
        }
        AhScreen::SellPrice { sell, .. } => {
            screen.awaiting_quote = false;
            screen.screen = AhScreen::SellList {
                cursor: inv.row_of(sell),
            };
        }
        AhScreen::FeeConfirm {
            sell, stack, price, ..
        }
        | AhScreen::SellConfirm {
            sell, stack, price, ..
        } => {
            screen.screen = AhScreen::SellPrice {
                sell: *sell,
                stack: *stack,
                spinner: DigitSpinner::price_set_with_value(auction::PRICE_CAP, *price),
            };
        }
        AhScreen::PlaceConfirm {
            sell, stack, price, ..
        } => {
            screen.screen = AhScreen::SellPrice {
                sell: *sell,
                stack: *stack,
                spinner: DigitSpinner::price_set_with_value(auction::PRICE_CAP, *price),
            };
        }
        AhScreen::SalesStatus { .. } => {
            screen.screen = AhScreen::Root { cursor: 2 };
        }
        AhScreen::SaleMenu { slot, cursor } => {
            screen.sale_menu_cursor = *cursor;
            screen.screen = AhScreen::SalesStatus { cursor: *slot };
        }
        // Escape on the question has not been observed; it answers like No.
        AhScreen::StopSaleConfirm { slot, .. } => {
            screen.screen = AhScreen::SalesStatus { cursor: *slot };
        }
    }
    None
}

/// Enter (and mouse click): activate the focused row. Shared by the key
/// handler and `mouse_nav_dispatch_system`.
pub(super) fn auction_confirm(
    screen: &mut AuctionScreenState,
    scene_state: &mut SceneState,
    inv: &AuctionSellInventory,
    cmd_tx: &Sender<AgentCommand>,
) -> Option<InputMode> {
    screen.remember_menu_row();
    let catalog = auction::catalog_rows(screen, &scene_state.snapshot);
    match screen.screen.clone() {
        AhScreen::Root { cursor } => match cursor {
            0 => screen.screen = screen.category_menu(Vec::new()),
            1 => {
                screen.item_view = Default::default();
                screen.screen = AhScreen::SellList { cursor: 0 };
            }
            // The reference prints no listing count here.
            _ => {
                send(cmd_tx, scene_state, AgentCommand::AhSalesStatus);
                screen.screen = AhScreen::SalesStatus { cursor: 0 };
            }
        },
        AhScreen::Category { path, cursor } => {
            match auction::menu_children(&path).and_then(|c| c.get(cursor)) {
                Some(AhNode::Menu { .. }) => {
                    let mut path = path.clone();
                    path.push(cursor);
                    screen.screen = screen.category_menu(path);
                }
                Some(AhNode::Leaf(l)) => {
                    // The category's own order comes back on every entry. The
                    // reference dropped the Race narrow here. Job is unpaired
                    // and clears with Race.
                    screen.job_filter = false;
                    screen.race_filter = false;
                    let category = l.id;
                    screen.sorts = screen.sort_memory.request(category);
                    screen.item_view = Default::default();
                    screen.browse_path = path.clone();
                    screen.browse_leaf = cursor;
                    browse(screen, scene_state, cmd_tx, category);
                    screen.screen = AhScreen::Catalog {
                        cursor: 0,
                        overlay: None,
                    };
                }
                None => {}
            }
        }
        AhScreen::Catalog {
            cursor,
            overlay: None,
        } => {
            if let Some(row) = catalog.get(cursor) {
                let menu_cursor = screen.item_menu_row(row.item_id, row.stack);
                screen.screen = AhScreen::Catalog {
                    cursor,
                    overlay: Some(CatalogOverlay::ItemMenu {
                        cursor: menu_cursor,
                    }),
                };
            }
        }
        AhScreen::Catalog {
            cursor,
            overlay:
                Some(CatalogOverlay::ItemMenu {
                    cursor: menu_cursor,
                }),
        } => {
            let row = catalog.get(cursor).copied()?;
            screen.catalog_cursor = cursor;
            // Bid is dim and inert for a row with no listing.
            if menu_cursor == auction::ITEM_MENU_BID_ROW
                && !auction::bid_available(screen, &scene_state.snapshot)
            {
                return None;
            }
            screen.item_menu_use = Some(ItemMenuUse {
                item_id: row.item_id,
                stack: row.stack,
                row: menu_cursor,
            });
            match menu_cursor {
                0 => {
                    send(
                        cmd_tx,
                        scene_state,
                        AgentCommand::AhHistory {
                            item_id: row.item_id,
                            stack: row.stack,
                        },
                    );
                    screen.screen = AhScreen::History {
                        return_to: HistoryReturn::Catalog,
                    };
                }
                auction::ITEM_MENU_BID_ROW => {
                    let gil = kuluu_render::hud::delivery::current_gil(&scene_state.snapshot);
                    screen.screen = AhScreen::BidPrice {
                        item_no: row.item_id,
                        stack: row.stack,
                        spinner: DigitSpinner::new(gil),
                    };
                }
                _ => {
                    let category = screen.browse_leaf_node()?.id;
                    let overlay = if auction::is_equipment_category(category) {
                        Some(CatalogOverlay::Sort { cursor: 0 })
                    } else {
                        if screen.sort_memory.has_order(category) {
                            screen.sort_memory.clear(category);
                        } else {
                            screen.sort_memory.choose(category, SortKey::Name);
                        }
                        screen.sorts = screen.sort_memory.request(category);
                        browse(screen, scene_state, cmd_tx, category);
                        None
                    };
                    screen.screen = AhScreen::Catalog { cursor, overlay };
                }
            }
        }
        AhScreen::Catalog {
            cursor,
            overlay: Some(CatalogOverlay::Sort {
                cursor: sort_cursor,
            }),
        } => {
            let leaf = screen.browse_leaf_node()?;
            let rows = auction::sort_rows(leaf.id);
            let (_, choice, _) = rows.get(sort_cursor)?;
            if let Some(key) = SortKey::of(*choice) {
                screen.sort_memory.choose(leaf.id, key);
            }
            match choice {
                SortChoice::Reset => {
                    screen.sort_memory.clear(leaf.id);
                    screen.sorts.clear();
                    screen.job_filter = false;
                    screen.race_filter = false;
                    browse(screen, scene_state, cmd_tx, leaf.id);
                }
                SortChoice::Param(_) => {
                    screen.sorts = screen.sort_memory.request(leaf.id);
                    browse(screen, scene_state, cmd_tx, leaf.id);
                }
                SortChoice::JobFilter => {
                    screen.job_filter = !screen.job_filter;
                }
                SortChoice::RaceFilter => {
                    screen.race_filter = !screen.race_filter;
                }
            }
            // A narrow can leave the list shorter than the cursor, which
            // would then select no row. Which row the reference selects is
            // unobserved.
            let cursor = if matches!(choice, SortChoice::JobFilter | SortChoice::RaceFilter) {
                let listed = auction::catalog_rows(screen, &scene_state.snapshot).len();
                cursor.min(listed.saturating_sub(1))
            } else {
                cursor
            };
            screen.screen = AhScreen::Catalog {
                cursor,
                overlay: None,
            };
        }
        AhScreen::History { .. } => {}
        AhScreen::BidPrice {
            item_no,
            stack,
            spinner,
        } => {
            if spinner.value == 0 {
                return None;
            }
            screen.screen = AhScreen::BidConfirm {
                item_no,
                stack,
                spinner,
                cursor: YesNo::No,
            };
        }
        AhScreen::BidConfirm {
            item_no,
            stack,
            spinner,
            cursor: YesNo::Yes,
        } => {
            send(
                cmd_tx,
                scene_state,
                AgentCommand::AhBid {
                    item_id: item_no,
                    stack,
                    price: spinner.value,
                },
            );
            screen.screen = AhScreen::Catalog {
                cursor: screen.catalog_cursor,
                overlay: None,
            };
        }
        // No answer has been observed; it returns to Price Set like the
        // listing prompts' No.
        AhScreen::BidConfirm {
            item_no,
            stack,
            spinner,
            cursor: YesNo::No,
        } => {
            screen.screen = AhScreen::BidPrice {
                item_no,
                stack,
                spinner,
            };
        }
        AhScreen::SellList { cursor } => {
            let row = inv.rows.get(cursor).copied()?;
            if !row.sellable {
                return None;
            }
            if row.depleted {
                scene_state.push_local_toast(sell_notice(auction::CHAT_DEPLETED_ITEM.into()));
                return None;
            }
            let sell = SellPick {
                inv_slot: row.inv_slot,
                item_no: row.item_no,
                quantity: row.quantity,
            };
            let stack_size = u32::from(ffxi_vocab::item_flags::stack_size(row.item_no));
            if auction::is_partial_stack(row.quantity, stack_size) {
                scene_state.push_local_toast(sell_notice(auction::partial_stack_text(stack_size)));
            }
            let unit = auction::sale_unit(row.quantity, stack_size);
            open_sell_price(screen, scene_state, cmd_tx, sell, unit == SaleUnit::Stack);
        }
        AhScreen::SellPrice {
            sell,
            stack,
            spinner,
        } => {
            // The reference returns to the item list on a price of 0.
            if spinner.value == 0 {
                screen.awaiting_quote = false;
                screen.screen = AhScreen::SellList {
                    cursor: inv.row_of(&sell),
                };
                return None;
            }
            // The reference asks Sell/Cancel first, on Cancel; no packet yet
            // (kuluu-next-7c0, ah-sell-20261028 r13).
            screen.screen = AhScreen::SellConfirm {
                sell,
                stack,
                price: spinner.value,
                cursor: YesNo::No,
            };
        }
        AhScreen::SellConfirm {
            sell,
            stack,
            price,
            cursor,
        } => {
            // Price Set holds the request while the quote is awaited, so quote
            // promotion is unchanged; Cancel simply returns there.
            screen.screen = AhScreen::SellPrice {
                sell,
                stack,
                spinner: DigitSpinner::price_set_with_value(auction::PRICE_CAP, price),
            };
            if cursor == YesNo::Yes {
                // A dropped request leaves nothing to wait for; Enter retries it.
                screen.awaiting_quote = send(
                    cmd_tx,
                    scene_state,
                    AgentCommand::AhSell {
                        inventory_slot: sell.inv_slot,
                        stack,
                        price,
                    },
                );
            }
        }
        AhScreen::FeeConfirm {
            sell,
            stack,
            price,
            cursor,
        } => match cursor {
            YesNo::Yes => {
                screen.screen = AhScreen::PlaceConfirm {
                    sell,
                    stack,
                    price,
                    // The reference placement prompt opens on No
                    // (kuluu-next-dth, ah-sell-20261028 r20).
                    cursor: YesNo::No,
                };
            }
            YesNo::No => {
                screen.screen = AhScreen::SellPrice {
                    sell,
                    stack,
                    spinner: DigitSpinner::price_set_with_value(auction::PRICE_CAP, price),
                };
            }
        },
        AhScreen::PlaceConfirm {
            sell,
            stack,
            price,
            cursor,
        } => match cursor {
            YesNo::Yes => {
                send(cmd_tx, scene_state, AgentCommand::AhSellConfirm);
                // The reference returns to the root with Sell focused after a
                // listing.
                screen.screen = AhScreen::Root { cursor: 1 };
            }
            YesNo::No => {
                screen.screen = AhScreen::SellPrice {
                    sell,
                    stack,
                    spinner: DigitSpinner::price_set_with_value(auction::PRICE_CAP, price),
                };
            }
        },
        AhScreen::SalesStatus { cursor } => {
            if auction::sale_in_slot(&scene_state.snapshot, cursor)
                .is_some_and(auction::market::sale_menu_opens)
            {
                screen.screen = AhScreen::SaleMenu {
                    slot: cursor,
                    cursor: screen.sale_menu_cursor,
                };
            }
        }
        AhScreen::SaleMenu { slot, cursor } => {
            screen.sale_menu_cursor = cursor;
            let snap = &scene_state.snapshot;
            let Some(sale) = auction::sale_in_slot(snap, slot).copied() else {
                // The listing left while the menu was open.
                screen.screen = AhScreen::SalesStatus { cursor: slot };
                return None;
            };
            // A dim row does nothing and sends nothing.
            if !auction::SaleMenuRows::of(&sale, snap.zone_id).enabled(cursor) {
                return None;
            }
            if cursor == auction::SALE_MENU_PRICE_HISTORY {
                send(
                    cmd_tx,
                    scene_state,
                    AgentCommand::AhHistory {
                        item_id: sale.item_no,
                        stack: sale.quantity > 1,
                    },
                );
                screen.screen = AhScreen::History {
                    return_to: HistoryReturn::SalesStatus { slot },
                };
            } else {
                // The reference Stop Sale question opens on No.
                screen.screen = AhScreen::StopSaleConfirm {
                    slot,
                    cursor: YesNo::No,
                };
            }
        }
        AhScreen::StopSaleConfirm { slot, cursor } => {
            if cursor == YesNo::Yes {
                send(
                    cmd_tx,
                    scene_state,
                    AgentCommand::AhCancelSale { slot: slot as u8 },
                );
            }
            // Both answers return to the list; the cleared slot then shows
            // the empty-list line.
            screen.screen = AhScreen::SalesStatus { cursor: slot };
        }
    }
    None
}

/// Enter the Price Set screen for a sale: prefetch the item's sale history for
/// the table and open the capped digit spinner.
/// The reference prints this in the pink refusal colour as Price Set opens.
fn sell_notice(text: String) -> kuluu_snapshot::ChatLine {
    kuluu_snapshot::ChatLine {
        channel: kuluu_snapshot::ChatChannel::GameMessage {
            log_mode: Some(auction::PARTIAL_STACK_LOG_MODE),
        },
        text,
        ..Default::default()
    }
}

fn open_sell_price(
    screen: &mut AuctionScreenState,
    scene_state: &mut SceneState,
    cmd_tx: &Sender<AgentCommand>,
    sell: SellPick,
    stack: bool,
) {
    send(
        cmd_tx,
        scene_state,
        AgentCommand::AhHistory {
            item_id: sell.item_no,
            stack,
        },
    );
    screen.screen = AhScreen::SellPrice {
        sell,
        stack,
        spinner: DigitSpinner::price_set(auction::PRICE_CAP),
    };
}

/// Mouse click on an AH row: land the cursor there, then confirm.
fn auction_click(
    region: AhRegion,
    slot: usize,
    screen: &mut AuctionScreenState,
    scene_state: &mut SceneState,
    inv: &AuctionSellInventory,
    cmd_tx: &Sender<AgentCommand>,
) -> Result<Option<InputMode>, BidUnanswered> {
    if busy_ignores(&scene_state.snapshot) {
        return Ok(None);
    }
    auction::apply_hover(screen, &scene_state.snapshot, inv.rows.len(), region, slot);
    if refused_for_unanswered_bid(screen, &scene_state.snapshot) {
        return Err(BidUnanswered);
    }
    Ok(auction_confirm(screen, scene_state, inv, cmd_tx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::auction::SellRow;
    use tokio::sync::mpsc;

    #[test]
    fn a_dropped_command_goes_to_the_debug_channel() {
        let (tx, rx) = mpsc::channel(1);
        drop(rx);
        let mut scene = SceneState::default();
        assert!(!send(&tx, &mut scene, AgentCommand::WidescanRequest));
        let toasts: Vec<_> = scene
            .local_toasts
            .iter()
            .map(|l| (l.text.as_str(), l.channel))
            .collect();
        assert_eq!(toasts.len(), 1);
        assert!(toasts[0].0.starts_with("[auction] command dropped: "));
        assert_eq!(toasts[0].1, kuluu_snapshot::ChatChannel::Debug);
    }

    fn fixture() -> (
        AuctionScreenState,
        SceneState,
        AuctionSellInventory,
        Sender<AgentCommand>,
        mpsc::Receiver<AgentCommand>,
    ) {
        let (tx, rx) = mpsc::channel(8);
        let mut screen = AuctionScreenState::default();
        screen.open();
        let inv = AuctionSellInventory {
            rows: vec![
                SellRow {
                    inv_slot: 1,
                    item_no: 4570,
                    quantity: 12,
                    sellable: true,
                    depleted: false,
                },
                SellRow {
                    inv_slot: 2,
                    item_no: 5000,
                    quantity: 1,
                    sellable: true,
                    depleted: false,
                },
            ],
        };
        (screen, SceneState::default(), inv, tx, rx)
    }

    #[test]
    fn bid_drills_categories_and_esc_restores_the_cursor() {
        let (mut screen, mut scene, inv, tx, mut rx) = fixture();

        assert!(auction_confirm(&mut screen, &mut scene, &inv, &tx).is_none());
        assert!(matches!(
            screen.screen,
            AhScreen::Category { ref path, cursor: 0 } if path.is_empty()
        ));

        // Drill into Weapons (index 0), then its Ammo&Misc. submenu (index 14).
        assert!(auction_confirm(&mut screen, &mut scene, &inv, &tx).is_none());
        if let AhScreen::Category { path, cursor } = &mut screen.screen {
            assert_eq!(path, &vec![0]);
            *cursor = 14;
        } else {
            panic!("expected weapons menu");
        }
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(matches!(
            screen.screen,
            AhScreen::Category { ref path, cursor: 0 } if path == &vec![0, 14]
        ));

        // Leaf: Fishing Gear (index 1, id 47) fires AhBrowse and opens the catalog.
        if let AhScreen::Category { cursor, .. } = &mut screen.screen {
            *cursor = 1;
        }
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::AhBrowse { category: 47, ref sorts }) if sorts.is_empty()
        ));
        assert!(matches!(
            screen.screen,
            AhScreen::Catalog {
                cursor: 0,
                overlay: None
            }
        ));

        // Esc restores Ammo&Misc. with Fishing Gear highlighted, then walks up.
        assert!(cancel(&mut screen, &inv).is_none());
        assert!(matches!(
            screen.screen,
            AhScreen::Category { ref path, cursor: 1 } if path == &vec![0, 14]
        ));
        cancel(&mut screen, &inv);
        assert!(matches!(
            screen.screen,
            AhScreen::Category { ref path, cursor: 14 } if path == &vec![0]
        ));
        cancel(&mut screen, &inv);
        assert!(matches!(
            screen.screen,
            AhScreen::Category { ref path, cursor: 0 } if path.is_empty()
        ));
        cancel(&mut screen, &inv);
        assert!(matches!(screen.screen, AhScreen::Root { cursor: 0 }));
        assert!(matches!(cancel(&mut screen, &inv), Some(InputMode::World)));
        assert!(!screen.active, "Esc from the root closes the UI");
    }

    #[test]
    fn a_stack_row_asks_for_stack_history_and_opens_a_stack_bid() {
        let (mut screen, mut scene, inv, tx, mut rx) = fixture();
        scene.snapshot.auction.browse = Some(kuluu_snapshot::AhCatalogView {
            category: 0,
            total: 1,
            listings: vec![kuluu_snapshot::AhListingView {
                item_id: 610,
                singles_for_sale: 1,
                stacks_for_sale: Some(2),
            }],
        });
        for (cursor, stack) in [(0, false), (1, true)] {
            let menu = |cursor| CatalogOverlay::ItemMenu { cursor };
            screen.screen = AhScreen::Catalog {
                cursor,
                overlay: Some(menu(0)),
            };
            auction_confirm(&mut screen, &mut scene, &inv, &tx);
            assert_eq!(
                rx.try_recv().ok(),
                Some(AgentCommand::AhHistory {
                    item_id: 610,
                    stack
                })
            );
            screen.screen = AhScreen::Catalog {
                cursor,
                overlay: Some(menu(1)),
            };
            auction_confirm(&mut screen, &mut scene, &inv, &tx);
            assert!(matches!(
                screen.screen,
                AhScreen::BidPrice { item_no: 610, stack: s, .. } if s == stack
            ));
        }
    }

    #[test]
    fn the_item_menu_reopens_on_the_row_last_used_on_that_item() {
        let (mut screen, mut scene, inv, tx, _rx) = fixture();
        let listing = |item_id| kuluu_snapshot::AhListingView {
            item_id,
            singles_for_sale: 1,
            stacks_for_sale: None,
        };
        scene.snapshot.auction.browse = Some(kuluu_snapshot::AhCatalogView {
            category: 0,
            total: 2,
            listings: vec![listing(640), listing(641)],
        });
        let list = |cursor| AhScreen::Catalog {
            cursor,
            overlay: None,
        };
        let item_menu = |cursor, row| AhScreen::Catalog {
            cursor,
            overlay: Some(CatalogOverlay::ItemMenu { cursor: row }),
        };
        for used in [auction::ITEM_MENU_BID_ROW, 0] {
            screen.screen = item_menu(0, used);
            auction_confirm(&mut screen, &mut scene, &inv, &tx);
            screen.screen = list(0);
            auction_confirm(&mut screen, &mut scene, &inv, &tx);
            assert_eq!(screen.screen, item_menu(0, used));
        }
        screen.screen = item_menu(0, auction::ITEM_MENU_BID_ROW);
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        screen.screen = list(1);
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert_eq!(screen.screen, item_menu(1, 0), "another item");
        screen.close();
        screen.open();
        screen.screen = list(0);
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert_eq!(screen.screen, item_menu(0, 0), "a reopened auction");
    }

    #[test]
    fn the_item_menu_keeps_a_cursor_left_by_escape() {
        let (mut screen, mut scene, inv, tx, _rx) = fixture();
        let listing = |item_id| kuluu_snapshot::AhListingView {
            item_id,
            singles_for_sale: 1,
            stacks_for_sale: None,
        };
        scene.snapshot.auction.browse = Some(kuluu_snapshot::AhCatalogView {
            category: 0,
            total: 2,
            listings: vec![listing(640), listing(641)],
        });
        let item_menu = |cursor, row| AhScreen::Catalog {
            cursor,
            overlay: Some(CatalogOverlay::ItemMenu { cursor: row }),
        };
        let bindings = Bindings::default();
        let mut press = |screen: &mut AuctionScreenState, key| {
            handle_auction_key(&key, &bindings, screen, &mut scene, &inv, &tx)
        };
        screen.screen = AhScreen::Catalog {
            cursor: 0,
            overlay: None,
        };
        press(&mut screen, Key::Enter);
        press(&mut screen, Key::ArrowDown);
        press(&mut screen, Key::ArrowDown);
        press(&mut screen, Key::Escape);
        press(&mut screen, Key::Enter);
        assert_eq!(screen.screen, item_menu(0, 2), "the row left on");

        press(&mut screen, Key::Escape);
        press(&mut screen, Key::ArrowDown);
        press(&mut screen, Key::Enter);
        assert_eq!(screen.screen, item_menu(1, 0), "another item");
        press(&mut screen, Key::Escape);
        press(&mut screen, Key::ArrowUp);
        press(&mut screen, Key::Enter);
        assert_eq!(screen.screen, item_menu(0, 2), "a menu only looked at");
    }

    /// A row with no listing keeps the item menu on Enter at Bid.
    #[test]
    fn bid_on_a_row_with_no_listing_does_nothing() {
        let (mut screen, mut scene, inv, tx, mut rx) = fixture();
        scene.snapshot.auction.browse = Some(kuluu_snapshot::AhCatalogView {
            category: 0,
            total: 1,
            listings: vec![kuluu_snapshot::AhListingView {
                item_id: 640,
                singles_for_sale: 0,
                stacks_for_sale: Some(3),
            }],
        });
        let item_menu = AhScreen::Catalog {
            cursor: 0,
            overlay: Some(CatalogOverlay::ItemMenu {
                cursor: auction::ITEM_MENU_BID_ROW,
            }),
        };
        screen.screen = item_menu.clone();
        assert!(auction_confirm(&mut screen, &mut scene, &inv, &tx).is_none());
        assert_eq!(screen.screen, item_menu);
        assert!(rx.try_recv().is_err());
        // Its stack row has listings, so Bid opens Price Set there.
        screen.screen = AhScreen::Catalog {
            cursor: 1,
            overlay: Some(CatalogOverlay::ItemMenu {
                cursor: auction::ITEM_MENU_BID_ROW,
            }),
        };
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(matches!(
            screen.screen,
            AhScreen::BidPrice { stack: true, .. }
        ));
    }

    /// A charged item that is not full prints its line, and nothing opens.
    #[test]
    fn a_depleted_item_is_refused_and_the_list_stays_open() {
        let (mut screen, mut scene, _, tx, mut rx) = fixture();
        let inv = AuctionSellInventory {
            rows: vec![SellRow {
                inv_slot: 3,
                item_no: 4570,
                quantity: 6,
                sellable: true,
                depleted: true,
            }],
        };
        screen.screen = AhScreen::SellList { cursor: 0 };
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(matches!(screen.screen, AhScreen::SellList { cursor: 0 }));
        assert!(rx.try_recv().is_err());
        let toast = scene.local_toasts.last().unwrap();
        assert_eq!(toast.text, auction::CHAT_DEPLETED_ITEM);
        assert_eq!(
            toast.channel,
            kuluu_snapshot::ChatChannel::GameMessage {
                log_mode: Some(123)
            }
        );
        assert_eq!(scene.local_toasts.len(), 1, "no partial stack notice");
    }

    /// A partial stack opens Price Set as one item and prints the pink
    /// notice; there is no unit chooser (kuluu-next-zdd.48).
    #[test]
    fn a_partial_stack_sells_one_item_and_prints_the_notice() {
        let (mut screen, mut scene, _, tx, mut rx) = fixture();
        let inv = AuctionSellInventory {
            rows: vec![SellRow {
                inv_slot: 3,
                item_no: 4570,
                quantity: 6,
                sellable: true,
                depleted: false,
            }],
        };
        screen.screen = AhScreen::SellList { cursor: 0 };
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(matches!(
            screen.screen,
            AhScreen::SellPrice { stack: false, .. }
        ));
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::AhHistory {
                item_id: 4570,
                stack: false
            })
        ));
        let notice: Vec<_> = scene
            .local_toasts
            .iter()
            .map(|l| (l.text.as_str(), l.channel))
            .collect();
        assert_eq!(
            notice,
            [(
                auction::CHAT_PARTIAL_STACK,
                kuluu_snapshot::ChatChannel::GameMessage {
                    log_mode: Some(123)
                }
            )]
        );
    }

    #[test]
    fn sell_stack_flow_quotes_confirms_and_returns_to_the_root() {
        let (mut screen, mut scene, inv, tx, mut rx) = fixture();
        screen.screen = AhScreen::SellList { cursor: 0 };

        // A full stack opens Price Set as a stack and prefetches its history.
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(
            scene.local_toasts.is_empty(),
            "a full stack prints no notice"
        );
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::AhHistory {
                item_id: 4570,
                stack: true
            })
        ));
        let AhScreen::SellPrice { spinner, .. } = &mut screen.screen else {
            panic!("expected price set");
        };
        spinner.up(); // 1 gil — enough to confirm

        // Price Set opens Sell/Cancel; Sell sends the quote request and arms
        // the fee-confirm promotion.
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        if let AhScreen::SellConfirm { cursor, .. } = &mut screen.screen {
            *cursor = YesNo::Yes;
        }
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(screen.awaiting_quote);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::AhSell {
                inventory_slot: 1,
                stack: true,
                price: 1
            })
        ));

        // Quote lands (as the mode-sync system would apply it).
        scene.snapshot.auction.fee_quote = Some(kuluu_snapshot::AhFeeQuote {
            fee: 9,
            inventory_slot: 1,
            item_no: 4570,
            stack: true,
            asking_price: 1,
        });
        screen.awaiting_quote = false;
        screen.screen = AhScreen::FeeConfirm {
            sell: SellPick {
                inv_slot: 1,
                item_no: 4570,
                quantity: 12,
            },
            stack: true,
            price: 1,
            cursor: YesNo::Yes,
        };

        // Fee Yes → placement confirm, which opens on No like the reference;
        // the player moves to Yes, then LotIn.
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        let AhScreen::PlaceConfirm { cursor, .. } = &mut screen.screen else {
            panic!("expected placement confirm");
        };
        assert_eq!(*cursor, YesNo::No);
        *cursor = YesNo::Yes;
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(matches!(rx.try_recv(), Ok(AgentCommand::AhSellConfirm)));
        assert!(matches!(screen.screen, AhScreen::Root { cursor: 1 }));
    }

    #[test]
    fn only_the_matching_quote_promotes_price_set_to_fee_confirm() {
        let (mut screen, _scene, _inv, _tx, _rx) = fixture();
        let sell = SellPick {
            inv_slot: 1,
            item_no: 4570,
            quantity: 12,
        };
        screen.screen = AhScreen::SellPrice {
            sell,
            stack: true,
            spinner: DigitSpinner::with_value(auction::PRICE_CAP, 500),
        };
        screen.awaiting_quote = true;
        let matching = kuluu_snapshot::AhFeeQuote {
            fee: 9,
            inventory_slot: 1,
            item_no: 4570,
            stack: true,
            asking_price: 500,
        };
        for stale in [
            kuluu_snapshot::AhFeeQuote {
                inventory_slot: 2,
                ..matching
            },
            kuluu_snapshot::AhFeeQuote {
                item_no: 4869,
                ..matching
            },
            kuluu_snapshot::AhFeeQuote {
                stack: false,
                ..matching
            },
            kuluu_snapshot::AhFeeQuote {
                asking_price: 100,
                ..matching
            },
        ] {
            assert_eq!(promote_awaited_quote(&mut screen, Some(&stale)), None);
            assert!(screen.awaiting_quote, "stale quote promoted: {stale:?}");
            assert!(matches!(screen.screen, AhScreen::SellPrice { .. }));
        }
        assert_eq!(
            promote_awaited_quote(&mut screen, Some(&matching)).as_deref(),
            Some("The total transaction fee for a set of 12 items is 9 gil."),
            "the fee line prints as the prompt opens"
        );
        assert_eq!(promote_awaited_quote(&mut screen, Some(&matching)), None);
        assert!(!screen.awaiting_quote);
        assert!(matches!(
            screen.screen,
            AhScreen::FeeConfirm {
                stack: true,
                price: 500,
                cursor: YesNo::No,
                ..
            }
        ));
    }

    #[test]
    fn bid_price_asks_before_it_bids_and_returns_to_the_catalog() {
        let (mut screen, mut scene, inv, tx, mut rx) = fixture();
        screen.catalog_cursor = 3;
        screen.screen = AhScreen::BidPrice {
            item_no: 17440,
            stack: false,
            spinner: DigitSpinner::with_value(80_121, 490),
        };
        // Enter asks first, on No, and sends nothing.
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(matches!(
            screen.screen,
            AhScreen::BidConfirm {
                item_no: 17440,
                cursor: YesNo::No,
                ..
            }
        ));
        assert!(rx.try_recv().is_err(), "the question sends no bid");
        // No returns to Price Set with the price kept.
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(
            matches!(&screen.screen, AhScreen::BidPrice { spinner, .. } if spinner.value == 490)
        );
        assert!(rx.try_recv().is_err(), "No sends no bid");
        // Esc on the question also returns to Price Set.
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        cancel(&mut screen, &inv);
        assert!(matches!(screen.screen, AhScreen::BidPrice { .. }));
        // Yes sends one bid and returns to the catalog row.
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        let AhScreen::BidConfirm { cursor, .. } = &mut screen.screen else {
            panic!("expected the bid question");
        };
        *cursor = YesNo::Yes;
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::AhBid {
                item_id: 17440,
                stack: false,
                price: 490
            })
        ));
        assert!(rx.try_recv().is_err(), "exactly one bid");
        assert!(matches!(
            screen.screen,
            AhScreen::Catalog {
                cursor: 3,
                overlay: None
            }
        ));
    }

    /// Price Set Enter asks Sell/Cancel on Cancel and sends nothing; Cancel
    /// and Esc return to Price Set; only Sell sends AskCommit (kuluu-next-7c0).
    #[test]
    fn price_set_asks_sell_or_cancel_before_any_quote_request() {
        let (mut screen, mut scene, inv, tx, mut rx) = fixture();
        let sell = SellPick {
            inv_slot: 1,
            item_no: 4570,
            quantity: 12,
        };
        screen.screen = AhScreen::SellPrice {
            sell,
            stack: false,
            spinner: DigitSpinner::with_value(auction::PRICE_CAP, 500),
        };
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(matches!(
            screen.screen,
            AhScreen::SellConfirm {
                price: 500,
                cursor: YesNo::No,
                ..
            }
        ));
        assert!(rx.try_recv().is_err(), "no packet before Sell");
        assert!(!screen.awaiting_quote);

        // Enter on the default Cancel row returns to Price Set, sending nothing.
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(
            matches!(screen.screen, AhScreen::SellPrice { ref spinner, .. } if spinner.value == 500)
        );
        assert!(rx.try_recv().is_err());

        // Sell sends exactly one AskCommit for the chosen price.
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        if let AhScreen::SellConfirm { cursor, .. } = &mut screen.screen {
            *cursor = YesNo::Yes;
        }
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::AhSell {
                inventory_slot: 1,
                stack: false,
                price: 500
            })
        ));
        assert!(rx.try_recv().is_err());
        assert!(screen.awaiting_quote);
    }

    /// The Sell list stops at both ends, and a page keeps the cursor's row
    /// (rows read in the reference: 18 items, 10 drawn).
    #[test]
    fn the_sell_list_stops_at_its_ends_and_pages_by_view_row() {
        let (mut screen, scene, _, _, _rx) = fixture();
        let inv = AuctionSellInventory {
            rows: (0..18)
                .map(|inv_slot| SellRow {
                    inv_slot,
                    item_no: 4570,
                    quantity: 1,
                    sellable: true,
                    depleted: false,
                })
                .collect(),
        };
        screen.page_rows = Some(10);
        screen.screen = AhScreen::SellList { cursor: 0 };
        let mut press = |vertical: bool, forward: bool| {
            if vertical {
                nav_vertical(&mut screen, &scene, &inv, !forward);
            } else {
                nav_horizontal(&mut screen, &scene, &inv, forward);
            }
            let AhScreen::SellList { cursor } = screen.screen else {
                panic!("the list stays open");
            };
            cursor
        };
        assert_eq!(press(true, false), 0);
        assert_eq!(press(false, true), 8);
        assert_eq!(press(true, true), 9);
        assert_eq!(press(false, true), 17);
        assert_eq!(press(true, true), 17);
        assert_eq!(press(false, false), 9);
        assert_eq!(press(false, false), 0);
    }

    /// Enter on a price of 0 returns to the item list on the picked row and
    /// sends nothing.
    #[test]
    fn price_set_enter_at_zero_returns_to_the_item_list() {
        let (mut screen, mut scene, inv, tx, mut rx) = fixture();
        screen.screen = AhScreen::SellPrice {
            sell: SellPick {
                inv_slot: 2,
                item_no: 5000,
                quantity: 1,
            },
            stack: false,
            spinner: DigitSpinner::price_set(auction::PRICE_CAP),
        };
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert_eq!(screen.screen, AhScreen::SellList { cursor: 1 });
        assert!(rx.try_recv().is_err());
    }

    /// Price Set opens the reference Price Set field, and every return to it
    /// keeps that mode.
    #[test]
    fn the_sell_price_field_uses_the_price_set_spinner() {
        use kuluu_render::hud::digit_spinner::SpinnerMode;
        let (mut screen, mut scene, inv, tx, _rx) = fixture();
        screen.screen = AhScreen::SellList { cursor: 1 };
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        let AhScreen::SellPrice { spinner, .. } = &mut screen.screen else {
            panic!("expected price set");
        };
        assert_eq!(spinner.mode, SpinnerMode::PriceSet);
        spinner.right();
        spinner.up();
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        cancel(&mut screen, &inv);
        assert!(matches!(
            &screen.screen,
            AhScreen::SellPrice { spinner, .. }
                if spinner.mode == SpinnerMode::PriceSet && spinner.value == 1
        ));
    }

    const SOUTHERN_SANDORIA: u16 = 230;
    const LA_THEINE: u16 = 102;

    /// Sales Status with one market-4 listing in slot 2, in `zone`.
    fn sales_fixture(
        zone: u16,
    ) -> (
        AuctionScreenState,
        SceneState,
        AuctionSellInventory,
        Sender<AgentCommand>,
        mpsc::Receiver<AgentCommand>,
    ) {
        let (mut screen, mut scene, inv, tx, rx) = fixture();
        scene.snapshot.zone_id = Some(zone);
        scene.snapshot.auction.sales_status[2] = Some(kuluu_snapshot::AhSaleStatus {
            stat: ffxi_proto::decode::AUCTION_SALE_STAT_LISTED,
            item_no: 4148,
            quantity: 1,
            price: 5,
            market_no: 4,
            timestamp: 0,
        });
        screen.screen = AhScreen::SalesStatus { cursor: 2 };
        (screen, scene, inv, tx, rx)
    }

    #[test]
    fn a_listing_opens_its_side_menu_and_escape_walks_back_to_closed() {
        let (mut screen, mut scene, inv, tx, mut rx) = sales_fixture(SOUTHERN_SANDORIA);
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert_eq!(screen.screen, AhScreen::SaleMenu { slot: 2, cursor: 0 });
        nav_vertical(&mut screen, &scene, &inv, false);
        assert_eq!(screen.screen, AhScreen::SaleMenu { slot: 2, cursor: 1 });
        assert!(cancel(&mut screen, &inv).is_none());
        assert_eq!(screen.screen, AhScreen::SalesStatus { cursor: 2 });
        assert!(cancel(&mut screen, &inv).is_none());
        assert_eq!(screen.screen, AhScreen::Root { cursor: 2 });
        assert!(matches!(cancel(&mut screen, &inv), Some(InputMode::World)));
        assert!(rx.try_recv().is_err(), "walking the menus sends nothing");
    }

    #[test]
    fn the_side_menu_reopens_on_its_last_used_row() {
        let (mut screen, mut scene, inv, tx, _rx) = sales_fixture(SOUTHERN_SANDORIA);
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        nav_vertical(&mut screen, &scene, &inv, false);
        cancel(&mut screen, &inv);
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert_eq!(screen.screen, AhScreen::SaleMenu { slot: 2, cursor: 1 });
    }

    #[test]
    fn an_empty_slot_or_a_listing_not_on_sale_opens_no_side_menu() {
        let (mut screen, mut scene, inv, tx, _rx) = sales_fixture(SOUTHERN_SANDORIA);
        screen.screen = AhScreen::SalesStatus { cursor: 0 };
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert_eq!(screen.screen, AhScreen::SalesStatus { cursor: 0 });
        if let Some(sale) = scene.snapshot.auction.sales_status[2].as_mut() {
            sale.stat += 1;
        }
        screen.screen = AhScreen::SalesStatus { cursor: 2 };
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert_eq!(screen.screen, AhScreen::SalesStatus { cursor: 2 });
    }

    /// In a zone of another market both rows are dim: Enter does nothing and
    /// sends nothing.
    #[test]
    fn dim_side_menu_rows_are_inert_in_another_market() {
        let (mut screen, mut scene, inv, tx, mut rx) = sales_fixture(LA_THEINE);
        for row in [0, 1] {
            screen.screen = AhScreen::SaleMenu {
                slot: 2,
                cursor: row,
            };
            auction_confirm(&mut screen, &mut scene, &inv, &tx);
            assert_eq!(
                screen.screen,
                AhScreen::SaleMenu {
                    slot: 2,
                    cursor: row
                }
            );
        }
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn stop_sale_asks_on_no_and_only_yes_sends_one_cancel() {
        let (mut screen, mut scene, inv, tx, mut rx) = sales_fixture(SOUTHERN_SANDORIA);
        screen.screen = AhScreen::SaleMenu { slot: 2, cursor: 1 };
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert_eq!(
            screen.screen,
            AhScreen::StopSaleConfirm {
                slot: 2,
                cursor: YesNo::No
            }
        );
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert_eq!(screen.screen, AhScreen::SalesStatus { cursor: 2 });
        assert!(rx.try_recv().is_err(), "No keeps the listing");

        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        nav_horizontal(&mut screen, &scene, &inv, true);
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert_eq!(
            rx.try_recv().ok(),
            Some(AgentCommand::AhCancelSale { slot: 2 })
        );
        assert!(rx.try_recv().is_err(), "exactly one cancel");
        assert_eq!(screen.screen, AhScreen::SalesStatus { cursor: 2 });
        assert!(scene.local_toasts.is_empty(), "no log line");
    }

    #[test]
    fn each_auction_question_moves_along_its_box_only() {
        let (mut screen, scene, inv, _tx, _rx) = sales_fixture(SOUTHERN_SANDORIA);
        let sell = SellPick {
            inv_slot: 1,
            item_no: 4570,
            quantity: 1,
        };
        let spinner = DigitSpinner::new(100);
        let cursor = YesNo::No;
        let side_by_side = [
            AhScreen::BidConfirm {
                item_no: 4570,
                stack: false,
                spinner,
                cursor,
            },
            AhScreen::FeeConfirm {
                sell,
                stack: false,
                price: 5,
                cursor,
            },
            AhScreen::PlaceConfirm {
                sell,
                stack: false,
                price: 5,
                cursor,
            },
            AhScreen::StopSaleConfirm { slot: 2, cursor },
        ];
        for question in side_by_side {
            screen.screen = question.clone();
            nav_vertical(&mut screen, &scene, &inv, true);
            nav_vertical(&mut screen, &scene, &inv, false);
            assert_eq!(screen.screen, question, "Up and Down do nothing");
            nav_horizontal(&mut screen, &scene, &inv, false);
            assert_ne!(screen.screen, question);
            nav_horizontal(&mut screen, &scene, &inv, false);
            assert_eq!(screen.screen, question, "wraps");
        }
        let question = AhScreen::SellConfirm {
            sell,
            stack: false,
            price: 5,
            cursor,
        };
        screen.screen = question.clone();
        nav_horizontal(&mut screen, &scene, &inv, false);
        nav_horizontal(&mut screen, &scene, &inv, true);
        assert_eq!(screen.screen, question, "Left and Right do nothing");
        nav_vertical(&mut screen, &scene, &inv, true);
        assert_ne!(screen.screen, question);
        nav_vertical(&mut screen, &scene, &inv, true);
        assert_eq!(screen.screen, question, "wraps");
    }

    #[test]
    fn price_history_from_the_side_menu_returns_to_the_list() {
        let (mut screen, mut scene, inv, tx, mut rx) = sales_fixture(SOUTHERN_SANDORIA);
        screen.screen = AhScreen::SaleMenu { slot: 2, cursor: 0 };
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert_eq!(
            rx.try_recv().ok(),
            Some(AgentCommand::AhHistory {
                item_id: 4148,
                stack: false
            })
        );
        assert_eq!(
            screen.screen,
            AhScreen::History {
                return_to: HistoryReturn::SalesStatus { slot: 2 }
            }
        );
        cancel(&mut screen, &inv);
        assert_eq!(screen.screen, AhScreen::SalesStatus { cursor: 2 });
        cancel(&mut screen, &inv);
        assert_eq!(screen.screen, AhScreen::Root { cursor: 2 });
    }

    /// A dropped AhSell must not leave Price Set waiting for a quote that was
    /// never requested (kuluu-next-ed7).
    #[test]
    fn dropped_sell_request_does_not_await_a_quote() {
        let (mut screen, mut scene, inv, tx, rx) = fixture();
        drop(rx);
        screen.screen = AhScreen::SellPrice {
            sell: SellPick {
                inv_slot: 1,
                item_no: 4570,
                quantity: 12,
            },
            stack: false,
            spinner: DigitSpinner::with_value(auction::PRICE_CAP, 500),
        };
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        if let AhScreen::SellConfirm { cursor, .. } = &mut screen.screen {
            *cursor = YesNo::Yes;
        }
        auction_confirm(&mut screen, &mut scene, &inv, &tx);
        assert!(!screen.awaiting_quote);
        assert!(matches!(screen.screen, AhScreen::SellPrice { .. }));
        assert!(scene
            .local_toasts
            .iter()
            .any(|l| l.text.contains("command dropped")));
    }

    /// Real NativeSource over a capacity-one bus, so a second event overflows it.
    struct LagHarness {
        _runtime: tokio::runtime::Runtime,
        state: kuluu_session::state::SessionState,
        state_tx: tokio::sync::watch::Sender<kuluu_session::state::SessionState>,
        bus: tokio::sync::broadcast::Sender<kuluu_session::state::AgentEvent>,
        source: crate::view_native::bridge::NativeSource,
        app: App,
    }

    impl LagHarness {
        fn new() -> Self {
            use kuluu_render::SceneSource as _;
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let state = kuluu_session::state::SessionState::default();
            let (state_tx, state_rx) = tokio::sync::watch::channel(state.clone());
            let (bus, rx) = tokio::sync::broadcast::channel(1);
            let (_changes_tx, changes_rx) = tokio::sync::mpsc::unbounded_channel();
            let mut source = crate::view_native::bridge::NativeSource::new(
                runtime.handle(),
                state_rx,
                rx,
                changes_rx,
            );
            let _ = source.drain_events();
            let mut app = App::new();
            app.init_resource::<kuluu_render::EventLog>()
                .init_resource::<SceneState>()
                .insert_resource(InputMode::World)
                .init_resource::<kuluu_render::hud::auction::AuctionScreenState>()
                .init_resource::<AuctionSyncCursor>()
                .add_systems(Update, auction_mode_sync_system);
            Self {
                _runtime: runtime,
                state,
                state_tx,
                bus,
                source,
                app,
            }
        }

        /// Apply `events` to authoritative state and publish them; `noise`
        /// cosmetic events follow on the bus to overflow it.
        fn deliver(&mut self, events: &[kuluu_session::state::AgentEvent], noise: usize) {
            use kuluu_render::SceneSource as _;
            for ev in events {
                self.state.apply_event(ev);
                let _ = self.bus.send(ev.clone());
            }
            for _ in 0..noise {
                let _ = self
                    .bus
                    .send(kuluu_session::state::AgentEvent::SetFps { max: 60 });
            }
            let _ = self.state_tx.send(self.state.clone());
            for ev in self.source.drain_events() {
                self.app
                    .world_mut()
                    .resource_mut::<kuluu_render::EventLog>()
                    .push(ev);
            }
            self.app.world_mut().resource_mut::<SceneState>().snapshot =
                kuluu_session::wire_translate::state_to_snapshot(&self.state);
            self.app.update();
        }

        fn in_auction(&self) -> bool {
            matches!(
                *self.app.world().resource::<InputMode>(),
                InputMode::Auction
            )
        }

        /// Esc: the screen closes locally; the server never sends a close.
        fn close_locally(&mut self) {
            self.app
                .world_mut()
                .resource_mut::<kuluu_render::hud::auction::AuctionScreenState>()
                .close();
            *self.app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        }
    }

    use kuluu_session::state::AgentEvent as Ev;

    fn zone() -> Ev {
        Ev::ZoneChanged {
            from: Some(230),
            to: 231,
            myroom: None,
            mog_zone_flag: false,
        }
    }

    fn stand_at(h: &mut LagHarness, x: f32, y: f32) {
        h.app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos = kuluu_snapshot::Vec3 { x, y, z: 1.7 };
        h.app.update();
    }

    #[test]
    fn walking_six_yalms_from_where_it_opened_closes_the_screen() {
        let mut h = LagHarness::new();
        // The published state places the player at the origin as it opens.
        h.deliver(&[Ev::AuctionMenuOpened], 0);
        assert!(h.in_auction());
        // Reference: open at 5.9 yalms, closed at 6.155.
        stand_at(&mut h, 5.9, 0.0);
        assert!(h.in_auction(), "still in range");
        stand_at(&mut h, 4.4, 4.4);
        assert!(!h.in_auction(), "6.2 yalms away closes the screen");
        assert!(
            !h.app
                .world()
                .resource::<kuluu_render::hud::auction::AuctionScreenState>()
                .active
        );
        // Walking back does not reopen it.
        stand_at(&mut h, 0.0, 0.0);
        assert!(!h.in_auction());
    }

    #[test]
    fn closing_chat_over_the_screen_returns_to_it() {
        let mut h = LagHarness::new();
        h.deliver(&[Ev::AuctionMenuOpened], 0);
        assert!(h.in_auction());
        *h.app.world_mut().resource_mut::<InputMode>() = InputMode::Chat(ChatBuffer::empty());
        h.app.update();
        assert!(
            matches!(*h.app.world().resource::<InputMode>(), InputMode::Chat(_)),
            "the editor keeps the keys while it is open"
        );
        // The editor closes to the world; the open screen takes it back.
        *h.app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        h.app.update();
        assert!(h.in_auction());
        // Once the screen closed, the world stays the world.
        h.close_locally();
        h.app.update();
        assert!(!h.in_auction());
    }

    #[test]
    fn the_chat_keys_open_the_editor_over_the_screen() {
        let bindings = Bindings::default();
        assert!(matches!(
            chat_opener(&Key::Space, KeyCode::Space, &bindings),
            Some(InputMode::Chat(ref b)) if b.text.is_empty()
        ));
        assert!(matches!(
            chat_opener(&Key::Character("/".into()), KeyCode::Slash, &bindings),
            Some(InputMode::Chat(ref b)) if b.text == "/"
        ));
        assert!(chat_opener(&Key::Enter, KeyCode::Enter, &bindings).is_none());
    }

    #[test]
    fn auction_opens_without_lag() {
        let mut h = LagHarness::new();
        h.deliver(&[Ev::AuctionMenuOpened], 0);
        assert!(h.in_auction());
    }

    #[test]
    fn lagged_event_stream_still_opens_auction_exactly_once() {
        let mut h = LagHarness::new();
        h.deliver(&[Ev::AuctionMenuOpened], 3);
        assert!(h.in_auction(), "lag erased the only activation edge");
        h.close_locally();
        for _ in 0..3 {
            h.deliver(&[], 2);
            assert!(
                !h.in_auction(),
                "one open must not reactivate after a local close"
            );
        }
    }

    #[test]
    fn repeat_visits_reopen_with_and_without_lag() {
        let mut h = LagHarness::new();
        h.deliver(&[Ev::AuctionMenuOpened], 0);
        h.close_locally();
        h.deliver(&[Ev::AuctionMenuOpened], 2);
        assert!(h.in_auction(), "second visit under lag");
        h.close_locally();
        h.deliver(&[Ev::AuctionMenuOpened], 0);
        assert!(h.in_auction(), "third visit without lag");
    }

    #[test]
    fn zone_transition_closes_and_a_later_lagged_open_recovers() {
        let mut h = LagHarness::new();
        h.deliver(&[Ev::AuctionMenuOpened], 0);
        h.deliver(&[zone()], 2);
        assert!(!h.in_auction(), "zone change closes the auction screen");
        h.deliver(&[Ev::AuctionMenuOpened], 2);
        assert!(h.in_auction());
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
            app.add_plugins(AuctionUiPlugin);
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        (app, cmd_rx)
    }

    fn server_open(app: &mut App, generation: u32) {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.auction.open = true;
        scene.snapshot.auction.open_generation = generation;
        app.update();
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

    fn mode(app: &App) -> InputMode {
        app.world().resource::<InputMode>().clone()
    }

    /// Escape at the root closes the screen once; the shared dispatcher does not
    /// also see it as a world key.
    #[test]
    fn plugin_owns_auction_keys() {
        let (mut app, mut rx) = app(true);
        server_open(&mut app, 1);
        assert!(matches!(mode(&app), InputMode::Auction));
        press(&mut app, Key::Escape);
        assert!(matches!(mode(&app), InputMode::World));
        assert!(!app.world().resource::<AuctionScreenState>().active);
        app.update();
        app.update();
        let sent: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert!(
            matches!(sent[..], [AgentCommand::AhWindowClosed]),
            "{sent:?}"
        );
    }

    #[test]
    fn the_keys_work_while_a_bid_waits_for_its_line() {
        let (mut app, _rx) = app(true);
        server_open(&mut app, 1);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .auction
            .busy = Some(kuluu_snapshot::AuctionBusy::PlacingBid);
        press(&mut app, Key::Enter);
        assert!(matches!(
            app.world().resource::<AuctionScreenState>().screen,
            AhScreen::Category { .. }
        ));
        press(&mut app, Key::Escape);
        press(&mut app, Key::Escape);
        assert!(matches!(mode(&app), InputMode::World));
    }

    #[test]
    fn an_unanswered_bid_refuses_a_listing_row_with_error_110() {
        let (mut app, mut rx) = app(true);
        app.add_message::<MenuCue>();
        server_open(&mut app, 1);
        app.world_mut().resource_mut::<AuctionScreenState>().screen =
            AhScreen::SalesStatus { cursor: 0 };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .auction
            .bid_unanswered = true;
        press(&mut app, Key::Enter);
        assert!(matches!(
            app.world().resource::<AuctionScreenState>().screen,
            AhScreen::SalesStatus { cursor: 0 }
        ));
        let lines: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .map(|emitted| emitted.0)
            .collect();
        assert_eq!(
            lines,
            [CommandFeedback::game_message(
                MessageResource::Errors,
                error_message::BID_UNANSWERED
            )]
        );
        let cues: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<MenuCue>>()
            .drain()
            .collect();
        assert_eq!(cues, [MenuCue::Refuse]);
        assert!(rx.try_recv().is_err());
    }

    /// The next session's first open activates the screen even when its
    /// generation matches the one the previous session ended on.
    #[test]
    fn logout_resets_activation_for_the_next_session() {
        let (mut app, _rx) = app(true);
        server_open(&mut app, 1);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .auction = Default::default();
        app.update();
        assert!(matches!(mode(&app), InputMode::World));
        assert!(!app.world().resource::<AuctionScreenState>().active);

        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        server_open(&mut app, 1);
        assert!(matches!(mode(&app), InputMode::Auction));
    }

    /// The airship-arrival query with `!ah` sent while it is up: the query
    /// keeps the cursor and its keys under the cutscene lock, Enter answers
    /// the row the cursor is on, and the dropped open does not appear after
    /// the event. A later open still activates the screen.
    #[test]
    fn an_open_during_an_event_frame_is_dropped() {
        use super::super::DialogUiPlugin;
        let (cmd_tx, mut rx) = tokio::sync::mpsc::channel::<AgentCommand>(8);
        let mut app = super::super::cs_input_lock_tests::gate_app(cmd_tx);
        app.insert_resource(InputMode::World)
            .init_resource::<Time>()
            .add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .add_plugins((AuctionUiPlugin, DialogUiPlugin));
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        app.world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = true;
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
            Some(kuluu_snapshot::DialogState {
                npc_id: 17,
                prompt: Some("Start Abyssea?".into()),
                choices: vec!["Yes (View cutscene).".into(), "Maybe later.".into()],
                default_choice: Some(1),
                ..Default::default()
            });
        app.update();
        let cursor = |app: &App| match mode(app) {
            InputMode::Dialog(c) => Some(c.cursor),
            _ => None,
        };
        assert_eq!(cursor(&app), Some(1), "the query opens on its default row");

        server_open(&mut app, 1);
        assert_eq!(cursor(&app), Some(1), "the open does not take the cursor");
        assert!(!app.world().resource::<AuctionScreenState>().active);
        press(&mut app, Key::ArrowUp);
        assert_eq!(cursor(&app), Some(0));
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Enter);
        let sent: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert_eq!(
            sent,
            [AgentCommand::EndEventChoice {
                event_id: 17,
                act_index: 0,
                event_num: 0,
                choice: 1,
            }]
        );

        app.world_mut()
            .resource_mut::<kuluu_render::cutscene::CutsceneMode>()
            .active = false;
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        app.update();
        app.update();
        assert!(matches!(mode(&app), InputMode::World));
        assert!(!app.world().resource::<AuctionScreenState>().active);

        server_open(&mut app, 2);
        assert!(matches!(mode(&app), InputMode::Auction));
    }

    const OWN_RACE: u8 = 1;
    const OTHER_RACE: u8 = 8;
    const WAR: u8 = 1;
    const HEAD_LEAF: &str = "Head";
    const BODY_LEAF: &str = "Body";

    /// Item ids by (main job can wear it, own race can wear it), in list order.
    struct RaceList {
        job_race: u16,
        job_only: u16,
        race_only: u16,
        neither: u16,
    }

    impl RaceList {
        fn all(&self) -> Vec<u16> {
            vec![self.job_race, self.job_only, self.race_only, self.neither]
        }
    }

    fn race_list() -> RaceList {
        let pick = |fits: bool| {
            let mut ids = (1..u16::MAX)
                .filter_map(ffxi_vocab::equip_info::lookup)
                .filter(move |info| ffxi_vocab::equip_info::fits_job(info, WAR) == fits)
                .map(|info| info.item_id);
            (ids.next().unwrap(), ids.next().unwrap())
        };
        let (job_race, job_only) = pick(true);
        let (race_only, neither) = pick(false);
        RaceList {
            job_race,
            job_only,
            race_only,
            neither,
        }
    }

    /// Opens the screen for a WAR of `OWN_RACE` on the Body list.
    fn open_body_list(app: &mut App, list: &RaceList) {
        use kuluu_render::hud::auction::ItemFacts;
        use kuluu_render::hud::item_name_tone::EquipNeeds;

        let mut me =
            super::super::sub_target_pick_tests::ent(7, kuluu_snapshot::EntityKind::Pc, 0.0);
        me.look = Some(kuluu_snapshot::EntityLook::Equipped {
            face: 0,
            race: OWN_RACE,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        });
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(7);
            scene.snapshot.entities = vec![me];
            scene.snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
                main_job: WAR,
                main_level: 99,
                sub_job: 0,
                sub_level: 0,
            });
        }
        server_open(app, 1);
        assert!(matches!(mode(app), InputMode::Auction));
        for (item_id, race) in [
            (list.job_race, OWN_RACE),
            (list.job_only, OTHER_RACE),
            (list.race_only, OWN_RACE),
            (list.neither, OTHER_RACE),
        ] {
            app.world_mut()
                .resource_mut::<AuctionScreenState>()
                .item_facts
                .insert(
                    item_id,
                    ItemFacts {
                        equip: EquipNeeds {
                            races_mask: 1 << race,
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                );
        }
        enter_armor_leaf(app, BODY_LEAF);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .auction
            .browse = Some(kuluu_snapshot::AhCatalogView {
            listings: list
                .all()
                .into_iter()
                .map(|item_id| kuluu_snapshot::AhListingView {
                    item_id,
                    singles_for_sale: 1,
                    stacks_for_sale: None,
                })
                .collect(),
            ..Default::default()
        });
    }

    /// Places the category cursor on an Armor leaf and presses Enter.
    fn enter_armor_leaf(app: &mut App, label: &str) {
        let top = auction::menu_children(&[]).unwrap();
        let armor = top.iter().position(|n| n.label() == "Armor").unwrap();
        let leaves = auction::menu_children(&[armor]).unwrap();
        let cursor = leaves.iter().position(|n| n.label() == label).unwrap();
        app.world_mut().resource_mut::<AuctionScreenState>().screen = AhScreen::Category {
            path: vec![armor],
            cursor,
        };
        press(app, Key::Enter);
    }

    fn screen(app: &App) -> &AuctionScreenState {
        app.world().resource::<AuctionScreenState>()
    }

    fn listed(app: &App) -> Vec<u16> {
        auction::catalog_rows(screen(app), &app.world().resource::<SceneState>().snapshot)
            .iter()
            .map(|row| row.item_id)
            .collect()
    }

    fn list_cursor(app: &App) -> usize {
        match screen(app).screen {
            AhScreen::Catalog {
                cursor,
                overlay: None,
            } => cursor,
            ref other => panic!("expected the Bid list, got {other:?}"),
        }
    }

    /// List row, item menu, Sort, then the row holding `wanted`, by keys.
    fn choose_sort(app: &mut App, wanted: SortChoice) {
        press(app, Key::Enter);
        for _ in 0..3 {
            if matches!(
                screen(app).screen,
                AhScreen::Catalog {
                    overlay: Some(CatalogOverlay::ItemMenu { cursor: 2 }),
                    ..
                }
            ) {
                break;
            }
            press(app, Key::ArrowDown);
        }
        press(app, Key::Enter);
        let category = screen(app).browse_leaf_node().unwrap().id;
        let row = auction::sort_rows(category)
            .iter()
            .position(|(_, choice, _)| *choice == wanted)
            .unwrap();
        for _ in 0..row {
            press(app, Key::ArrowDown);
        }
        press(app, Key::Enter);
    }

    fn browses(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> usize {
        std::iter::from_fn(|| rx.try_recv().ok())
            .inspect(|cmd| assert!(matches!(cmd, AgentCommand::AhBrowse { .. }), "{cmd:?}"))
            .count()
    }

    #[test]
    fn a_category_opens_with_its_kept_order_until_reset() {
        let (mut app, mut rx) = app(true);
        open_body_list(&mut app, &race_list());
        let mut reenter = |app: &mut App| {
            press(app, Key::Escape);
            while rx.try_recv().is_ok() {}
            press(app, Key::Enter);
            match rx.try_recv() {
                Ok(AgentCommand::AhBrowse { sorts, .. }) => sorts,
                other => panic!("expected a search, got {other:?}"),
            }
        };

        let defense = ffxi_proto::search::SORT_DEFENSE_DESC;
        choose_sort(&mut app, SortChoice::Param(defense));
        assert_eq!(reenter(&mut app), [defense]);

        let level = ffxi_proto::search::SORT_LEVEL_DESC;
        choose_sort(&mut app, SortChoice::Param(level));
        assert_eq!(reenter(&mut app), [defense, level]);

        choose_sort(&mut app, SortChoice::RaceFilter);
        assert_eq!(reenter(&mut app), [defense, level]);
        assert!(!screen(&app).race_filter);

        choose_sort(&mut app, SortChoice::Reset);
        assert!(reenter(&mut app).is_empty());
    }

    #[test]
    fn the_race_filter_narrows_the_received_list_without_a_new_search() {
        let (mut app, mut rx) = app(true);
        let list = race_list();
        open_body_list(&mut app, &list);
        assert_eq!(browses(&mut rx), 1, "entering the category searches once");

        choose_sort(&mut app, SortChoice::RaceFilter);
        assert_eq!(listed(&app), [list.job_race, list.race_only]);
        assert_eq!(list_cursor(&app), 0);
        choose_sort(&mut app, SortChoice::RaceFilter);
        assert_eq!(listed(&app), list.all());
        assert_eq!(list_cursor(&app), 0);
        assert_eq!(browses(&mut rx), 0);
    }

    /// A list whose every item fits the race comes back as it was.
    #[test]
    fn the_race_filter_leaves_an_all_races_list_unchanged() {
        let (mut app, _rx) = app(true);
        let list = race_list();
        open_body_list(&mut app, &list);
        for facts in app
            .world_mut()
            .resource_mut::<AuctionScreenState>()
            .item_facts
            .values_mut()
        {
            facts.equip.races_mask = 0x01FE;
        }
        choose_sort(&mut app, SortChoice::RaceFilter);
        assert_eq!(listed(&app), list.all());
        assert_eq!(list_cursor(&app), 0);
    }

    #[test]
    fn a_narrow_below_the_cursor_still_selects_a_listed_row() {
        for filter in [SortChoice::RaceFilter, SortChoice::JobFilter] {
            let (mut app, _rx) = app(true);
            let list = race_list();
            open_body_list(&mut app, &list);
            for _ in 0..3 {
                press(&mut app, Key::ArrowDown);
            }
            assert_eq!(list_cursor(&app), 3);
            choose_sort(&mut app, filter);
            assert_eq!(listed(&app).len(), 2);
            assert!(list_cursor(&app) < 2, "{filter:?}");
            choose_sort(&mut app, filter);
            assert!(list_cursor(&app) < list.all().len(), "{filter:?}");
        }
    }

    #[test]
    fn the_race_filter_does_not_change_the_job_filter_result() {
        let (mut app, mut rx) = app(true);
        let list = race_list();
        open_body_list(&mut app, &list);
        browses(&mut rx);

        choose_sort(&mut app, SortChoice::JobFilter);
        let by_job = [list.job_race, list.job_only];
        assert_eq!(listed(&app), by_job);
        choose_sort(&mut app, SortChoice::RaceFilter);
        assert_eq!(listed(&app), [list.job_race]);
        choose_sort(&mut app, SortChoice::RaceFilter);
        assert_eq!(listed(&app), by_job);
        assert!(screen(&app).job_filter);
        assert_eq!(browses(&mut rx), 0);
    }

    #[test]
    fn entering_a_category_drops_the_race_filter() {
        for leaf in [BODY_LEAF, HEAD_LEAF] {
            let (mut app, _rx) = app(true);
            let list = race_list();
            open_body_list(&mut app, &list);
            choose_sort(&mut app, SortChoice::RaceFilter);
            press(&mut app, Key::Escape);
            enter_armor_leaf(&mut app, leaf);
            assert!(!screen(&app).race_filter, "{leaf}");
            assert_eq!(listed(&app), list.all(), "{leaf}");
        }
    }

    #[test]
    fn a_zone_change_drops_the_race_filter() {
        let (mut app, _rx) = app(true);
        open_body_list(&mut app, &race_list());
        choose_sort(&mut app, SortChoice::RaceFilter);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .auction = Default::default();
        app.update();
        assert!(!screen(&app).active);
        assert!(!screen(&app).race_filter);
        server_open(&mut app, 1);
        assert!(matches!(mode(&app), InputMode::Auction));
        assert!(!screen(&app).race_filter);
    }

    #[test]
    fn logout_drops_the_race_filter() {
        let (mut app, _rx) = app(true);
        open_body_list(&mut app, &race_list());
        choose_sort(&mut app, SortChoice::RaceFilter);
        assert!(screen(&app).race_filter);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(!screen(&app).race_filter);
        assert!(!screen(&app).active);
    }

    #[test]
    fn omitting_the_plugin_never_enters_auction_mode() {
        let (mut app, _rx) = app(false);
        server_open(&mut app, 1);
        assert!(matches!(mode(&app), InputMode::World));
    }

    fn bid_list(app: &mut App, rows: u16) {
        server_open(app, 1);
        enter_armor_leaf(app, BODY_LEAF);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .auction
            .browse = Some(kuluu_snapshot::AhCatalogView {
            listings: (0..rows)
                .map(|at| kuluu_snapshot::AhListingView {
                    item_id: 12_600 + at,
                    singles_for_sale: 1,
                    stacks_for_sale: None,
                })
                .collect(),
            ..Default::default()
        });
    }

    fn cursor_and_top(app: &App, total: usize) -> (usize, usize) {
        let cursor = list_cursor(app);
        (cursor, screen(app).item_top(cursor, total))
    }

    #[test]
    fn the_bid_list_stops_at_its_ends_and_pages_on_the_cursor_row() {
        let (mut app, _rx) = app(true);
        bid_list(&mut app, 28);
        let at = |app: &mut App, key: Key| {
            press(app, key);
            cursor_and_top(app, 28)
        };
        assert_eq!(at(&mut app, Key::ArrowUp), (0, 0));
        for _ in 0..3 {
            at(&mut app, Key::ArrowDown);
        }
        assert_eq!(at(&mut app, Key::ArrowDown), (4, 0));
        assert_eq!(at(&mut app, Key::ArrowRight), (14, 10));
        assert_eq!(at(&mut app, Key::ArrowRight), (22, 18));
        assert_eq!(at(&mut app, Key::ArrowRight), (27, 18));
        assert_eq!(at(&mut app, Key::ArrowDown), (27, 18));
        assert_eq!(at(&mut app, Key::ArrowUp), (26, 18));
        assert_eq!(at(&mut app, Key::ArrowLeft), (16, 8));
        assert_eq!(at(&mut app, Key::ArrowLeft), (8, 0));
        assert_eq!(at(&mut app, Key::ArrowLeft), (0, 0));
    }

    #[test]
    fn the_item_menu_row_orders_a_category_without_equipment_at_once() {
        const FOOD: &[&str] = &["Food", "Ingredients"];
        let (mut app, mut rx) = app(true);
        server_open(&mut app, 1);
        let mut path = Vec::new();
        for label in FOOD {
            let children = auction::menu_children(&path).unwrap();
            path.push(children.iter().position(|n| n.label() == *label).unwrap());
        }
        let cursor = path.pop().unwrap();
        app.world_mut().resource_mut::<AuctionScreenState>().screen =
            AhScreen::Category { path, cursor };
        press(&mut app, Key::Enter);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .auction
            .browse = Some(kuluu_snapshot::AhCatalogView {
            listings: vec![kuluu_snapshot::AhListingView {
                item_id: 4_509,
                singles_for_sale: 1,
                stacks_for_sale: None,
            }],
            ..Default::default()
        });
        while rx.try_recv().is_ok() {}
        let name = ffxi_proto::search::SORT_NAME;
        for (label, sorts) in [("Sort", vec![name]), ("Reset List", Vec::new())] {
            press(&mut app, Key::Enter);
            assert_eq!(screen(&app).item_menu_sort_label(), label);
            while !matches!(
                screen(&app).screen,
                AhScreen::Catalog {
                    overlay: Some(CatalogOverlay::ItemMenu { cursor: 2 }),
                    ..
                }
            ) {
                press(&mut app, Key::ArrowDown);
            }
            press(&mut app, Key::Enter);
            assert_eq!(list_cursor(&app), 0, "no second menu opens");
            match rx.try_recv() {
                Ok(AgentCommand::AhBrowse { sorts: sent, .. }) => assert_eq!(sent, sorts),
                other => panic!("expected a search, got {other:?}"),
            }
        }
    }

    #[test]
    fn the_root_menu_reopens_on_its_last_row_until_logout() {
        let (mut app, _rx) = app(true);
        let row = |app: &App| match screen(app).screen {
            AhScreen::Root { cursor } => cursor,
            ref other => panic!("expected the root menu, got {other:?}"),
        };
        server_open(&mut app, 1);
        assert_eq!(row(&app), 0);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::Escape);
        assert!(!screen(&app).active);
        server_open(&mut app, 2);
        assert_eq!(row(&app), 2);

        press(&mut app, Key::ArrowUp);
        press(&mut app, Key::Enter);
        press(&mut app, Key::Escape);
        press(&mut app, Key::Escape);
        assert!(!screen(&app).active);
        server_open(&mut app, 3);
        assert_eq!(row(&app), 1);

        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert_eq!(row(&app), 0);
    }

    #[test]
    fn a_category_menu_reopens_on_its_last_row_until_logout() {
        let (mut app, _rx) = app(true);
        server_open(&mut app, 1);
        let rows = |app: &mut App| {
            press(app, Key::Enter);
            match &screen(app).screen {
                AhScreen::Category { path, cursor } => (path.len(), *cursor),
                other => panic!("expected a category menu, got {other:?}"),
            }
        };
        assert_eq!(rows(&mut app), (0, 0));
        press(&mut app, Key::ArrowDown);
        assert_eq!(rows(&mut app), (1, 0));
        press(&mut app, Key::ArrowDown);
        press(&mut app, Key::ArrowDown);
        // Back to the root and out of the screen.
        for _ in 0..3 {
            press(&mut app, Key::Escape);
        }
        assert!(!screen(&app).active);

        server_open(&mut app, 2);
        assert_eq!(rows(&mut app), (0, 1));
        assert_eq!(rows(&mut app), (1, 2));

        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(screen(&app).category_rows.is_empty());
    }
}
