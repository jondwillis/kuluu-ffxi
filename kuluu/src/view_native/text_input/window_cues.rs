//! What each window with its own key handler tells the menu cues.
//!
//! The rules are in docs/charts/audio-system-sound-triggers.md, "Windows without the shared rows".

use super::synthesis::HistoryOk;
use super::*;
use bevy::ecs::system::SystemParam;
use kuluu_render::audio_state::{CursorRowState, MenuCue};
use kuluu_render::hud::auction::{
    self, AhScreen, AuctionScreenState, AuctionSellInventory, CatalogOverlay, YesNo,
};
use kuluu_render::hud::automaton_equipment;
use kuluu_render::hud::bazaar_view::BazaarScreenState;
use kuluu_render::hud::blue_spell_editor;
use kuluu_render::hud::check_view::{self, CheckTarget};
use kuluu_render::hud::delivery::{self, DeliveryFocus, DeliveryInventory, DeliveryScreenState};
use kuluu_render::hud::macro_editor;
use kuluu_render::hud::own_bazaar::PriceEntry;
use kuluu_render::hud::shop::{self, ShopFocus, ShopMode, ShopRow, ShopScreenState};
use kuluu_render::hud::synthesis::{BagRow, GridFocus, SynthesisGrid};
use kuluu_render::hud::trade::{TradeFocus, TradeItemRow, TradeState};
use kuluu_render::hud::view_house::StorageView;
use kuluu_snapshot::{RecipientStatus, SceneSnapshot};

/// The way a window reports its cues. Absent without the system sounds, and then it drops them.
#[derive(SystemParam)]
pub(super) struct WindowCues<'w> {
    cues: Option<ResMut<'w, Messages<MenuCue>>>,
}

impl WindowCues<'_> {
    pub(super) fn report(&mut self, cues: impl IntoIterator<Item = MenuCue>) {
        if let Some(messages) = self.cues.as_deref_mut() {
            messages.write_batch(cues);
        }
    }
}

/// [`WindowCues`] for a window that is a menu level or a page over one. Its report stands for the
/// row that the confirm key would sound by itself.
#[derive(SystemParam)]
pub(super) struct LevelCues<'w> {
    window: WindowCues<'w>,
    recent: Option<ResMut<'w, kuluu_render::audio_state::MenuConfirmRecent>>,
}

impl LevelCues<'_> {
    pub(super) fn report(&mut self, cues: impl IntoIterator<Item = MenuCue>) {
        let mut cues = cues.into_iter().peekable();
        if cues.peek().is_none() {
            return;
        }
        if let Some(recent) = self.recent.as_deref_mut() {
            recent.answer_from_window();
        }
        self.window.report(cues);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowKey {
    Confirm,
    Cancel,
    Other,
}

impl WindowKey {
    fn of(key: &Key, bindings: &Bindings) -> Self {
        if bindings.matches_logical(Action::NavConfirm, key) {
            Self::Confirm
        } else if bindings.matches_logical(Action::NavCancel, key) {
            Self::Cancel
        } else {
            Self::Other
        }
    }

    /// The rule of a list or a box. `row` is the row under the cursor, `None` in an empty list.
    fn on_rows(self, row: Option<CursorRowState>, moved: bool) -> Option<MenuCue> {
        match self {
            Self::Confirm => row.map(MenuCue::of_row),
            Self::Cancel => Some(MenuCue::Cancel),
            Self::Other => moved.then_some(MenuCue::Move),
        }
    }

    /// The rule of a count or a price control: a changed value is silent.
    fn on_value(self) -> Option<MenuCue> {
        self.on_rows(Some(CursorRowState::Open), false)
    }
}

const OPEN: Option<CursorRowState> = Some(CursorRowState::Open);

/// One key on the Blue Magic Set Spells editor. The shared menu sounds the cancel that leaves it.
pub(super) fn blue_editor_cue(
    key: &Key,
    bindings: &Bindings,
    before: &blue_spell_editor::Cursor,
    after: &blue_spell_editor::Cursor,
    data: &blue_spell_editor::Data,
) -> Option<MenuCue> {
    use blue_spell_editor::{Focus, Row};
    let pressed = WindowKey::of(key, bindings);
    let box_open = before.families.is_some() || before.prompt.is_some();
    if bindings.matches_logical(Action::SelectActiveWindow, key) {
        return if before.focus != after.focus {
            Some(MenuCue::Switch)
        } else {
            (before.held.is_some() && !box_open).then_some(MenuCue::Refuse)
        };
    }
    // The shared menu sounds the cancel that leaves the editor, from either list.
    let leaves = before.held.is_none() && (before.focus == Focus::Slots || before.spell_first);
    let row = match before.focus {
        _ if box_open => OPEN,
        _ if pressed == WindowKey::Cancel && leaves => return None,
        Focus::Slots => OPEN.filter(|_| data.slots > 0),
        Focus::Choices => data.rows().get(before.row).map(|row| match row {
            Row::Spell(id) if before.spell_first => CursorRowState::of(data.holdable(*id)),
            Row::Spell(id) => CursorRowState::of(data.confirm(before.slot, *id).is_some()),
            Row::RemoveAll | Row::Type => CursorRowState::Open,
        }),
    };
    pressed.on_rows(row, before != after)
}

/// One key on the automaton screen. `row` is what the confirm key found. The shared menu sounds
/// the cancel that leaves the screen.
pub(super) fn automaton_cue(
    key: &Key,
    bindings: &Bindings,
    before: &automaton_equipment::Cursor,
    after: &automaton_equipment::Cursor,
    row: Option<CursorRowState>,
) -> Option<MenuCue> {
    let box_open = before.picker.is_some() || before.prompt.is_some();
    if bindings.matches_logical(Action::SelectActiveWindow, key) {
        return if before.focus != after.focus {
            Some(MenuCue::Switch)
        } else {
            (before.held.is_some() && !box_open).then_some(MenuCue::Refuse)
        };
    }
    let pressed = WindowKey::of(key, bindings);
    let leaves = !box_open && before.held.is_none() && !before.slot_chosen();
    if pressed == WindowKey::Cancel && leaves {
        return None;
    }
    pressed.on_rows(row, before != after)
}

/// One key on a storage window. `after` is `None` when the key closed the window or put another
/// container in its place. `row` is the state of the row that the key found.
pub(super) fn storage_cue(
    key: &Key,
    bindings: &Bindings,
    before: &StorageView,
    after: Option<&StorageView>,
    row: Option<CursorRowState>,
) -> Option<MenuCue> {
    let pressed = WindowKey::of(key, bindings);
    if before.quantity.is_some() {
        return pressed.on_value();
    }
    let cursor = |view: &StorageView| (view.options, view.storage_cursor, view.inventory_cursor);
    let turned = |after: &StorageView| {
        before.options.is_some() == after.options.is_some() && before.focused != after.focused
    };
    if pressed == WindowKey::Other && after.is_some_and(turned) {
        return Some(MenuCue::Switch);
    }
    // The window key has the switch sound, not the move.
    let moved = after.is_some_and(|after| {
        before.options.is_some() == after.options.is_some() && cursor(before) != cursor(after)
    });
    pressed.on_rows(row, moved)
}

/// One key on an Options box of the macro windows. `copied` is whether Paste has something to
/// write. A cancel gives the keys back to the grid or the lines, so it has the switch sound too.
/// The window key that leaves the box has only the switch sound, from its own owner.
pub(super) fn macro_option_cue(
    key: &Key,
    bindings: &Bindings,
    before: Option<usize>,
    after: Option<usize>,
    copied: bool,
) -> Vec<MenuCue> {
    let Some(before) = before else {
        return Vec::new();
    };
    let row = CursorRowState::of(copied || before != macro_editor::OPTION_PASTE);
    let moved = after.is_some_and(|after| after != before);
    let cue = WindowKey::of(key, bindings).on_rows(Some(row), moved);
    let switch = (cue == Some(MenuCue::Cancel)).then_some(MenuCue::Switch);
    cue.into_iter().chain(switch).collect()
}

/// One key in the Option box of the Treasure Pool. A cancel gives the keys back to the list, so it
/// has the switch sound too. The window key has only that sound, from its own owner.
pub(super) fn pool_box_cues(key: &Key, bindings: &Bindings) -> Vec<MenuCue> {
    let cue = WindowKey::of(key, bindings).on_rows(OPEN, false);
    let switch = (cue == Some(MenuCue::Cancel)).then_some(MenuCue::Switch);
    cue.into_iter().chain(switch).collect()
}

/// One key on the price control of the own bazaar, or on its Sell box.
pub(super) fn own_price_cue(
    key: &Key,
    bindings: &Bindings,
    before: PriceEntry,
    after: Option<PriceEntry>,
) -> Option<MenuCue> {
    let moved = before.answer.is_some() && after.is_some_and(|to| to.answer != before.answer);
    WindowKey::of(key, bindings).on_rows(OPEN, moved)
}

/// One key on the Trade pane. `rows` is its item list.
pub(super) fn trade_cues(
    key: &Key,
    bindings: &Bindings,
    before: &TradeState,
    after: &TradeState,
    rows: &[TradeItemRow],
) -> Vec<MenuCue> {
    let pressed = WindowKey::of(key, bindings);
    if before.selector.is_some() || before.quantity.is_some() {
        return pressed.on_value().into_iter().collect();
    }
    if let Some(cursor) = before.picker {
        let row = rows
            .get(cursor)
            .map(|row| CursorRowState::of(row.selectable));
        return pressed
            .on_rows(row, before.picker != after.picker)
            .into_iter()
            .collect();
    }
    if pressed == WindowKey::Other && before.in_partner != after.in_partner {
        return vec![MenuCue::Switch];
    }
    let cursor = |state: &TradeState| (state.focus, state.partner_cell);
    let mut cues: Vec<MenuCue> = pressed
        .on_rows(OPEN, cursor(before) != cursor(after))
        .into_iter()
        .collect();
    // The pane sounds the confirm first, and the refused offer sounds after it.
    if pressed == WindowKey::Confirm
        && before.focus == TradeFocus::Ok
        && !before.player
        && before.is_empty_offer()
    {
        cues.push(MenuCue::Refuse);
    }
    cues
}

/// One key on the Synthesis window. `after` is `None` when the key closed it.
/// `refused` tells that the key was a confirm on OK and that no request was sent.
pub(super) fn synthesis_cues(
    key: &Key,
    bindings: &Bindings,
    before: &SynthesisGrid,
    after: Option<&SynthesisGrid>,
    rows: &[BagRow],
    refused: bool,
) -> Vec<MenuCue> {
    let pressed = WindowKey::of(key, bindings);
    if before.quantity.is_some() {
        return pressed.on_value().into_iter().collect();
    }
    if let Some(cursor) = before.picker {
        let row = rows
            .get(cursor)
            .map(|row| CursorRowState::of(before.selectable(row)));
        let moved = after.is_some_and(|after| after.picker != before.picker);
        return pressed.on_rows(row, moved).into_iter().collect();
    }
    let moved = after.is_some_and(|after| after.focus != before.focus);
    let mut cues: Vec<MenuCue> = pressed.on_rows(OPEN, moved).into_iter().collect();
    // The window sounds the confirm first, and the refused request sounds after it.
    cues.extend(refused.then_some(MenuCue::Refuse));
    cues
}

/// Which part of the Synthesis History window has the keys: OK and Cancel, the Options box with
/// its cursor row, or the list when there is neither.
type HistoryCursor = (Option<GridFocus>, Option<usize>);

/// One key on the History window that the shared menu did not take. `recipe` tells that the list
/// cursor is on a recipe, and `ok` is what Enter on OK did.
pub(super) fn synthesis_history_cues(
    key: &Key,
    bindings: &Bindings,
    before: HistoryCursor,
    after: HistoryCursor,
    recipe: bool,
    ok: Option<HistoryOk>,
) -> Vec<MenuCue> {
    let on_buttons = before.0.is_some();
    if !on_buttons && bindings.matches_logical(Action::SelectActiveWindow, key) {
        return vec![MenuCue::Switch];
    }
    let row = CursorRowState::of(if on_buttons {
        ok != Some(HistoryOk::Dim)
    } else {
        recipe
    });
    let cue = WindowKey::of(key, bindings).on_rows(Some(row), before != after);
    // The box gives the keys back on Cancel, and that has the switch sound too.
    let switch = (!on_buttons && cue == Some(MenuCue::Cancel)).then_some(MenuCue::Switch);
    let refused = (ok == Some(HistoryOk::Refused)).then_some(MenuCue::Refuse);
    cue.into_iter().chain(switch).chain(refused).collect()
}

/// One key on the Delivery Box. `name_refused` is the answer of OK to a name it cannot send.
pub(super) fn delivery_cues(
    key: &Key,
    bindings: &Bindings,
    before: &DeliveryScreenState,
    after: &DeliveryScreenState,
    parcels: &kuluu_snapshot::DeliveryBoxState,
    inv: &DeliveryInventory,
    name_refused: bool,
) -> Vec<MenuCue> {
    if before.recipient_buf.is_some() {
        return if bindings.matches_logical_outside_text(Action::NavConfirm, key) {
            vec![MenuCue::Confirm]
        } else if bindings.matches_logical_outside_text(Action::NavCancel, key) {
            vec![MenuCue::Cancel]
        } else {
            Vec::new()
        };
    }
    let pressed = WindowKey::of(key, bindings);
    if before.selector.is_some() {
        return pressed.on_value().into_iter().collect();
    }
    if let Some(open) = before.parcel_prompt {
        let moved = after
            .parcel_prompt
            .is_some_and(|to| to.choice != open.choice);
        return pressed.on_rows(OPEN, moved).into_iter().collect();
    }
    match pressed {
        WindowKey::Cancel => vec![MenuCue::Cancel],
        WindowKey::Confirm => delivery_confirm_cues(before, parcels, inv, name_refused),
        WindowKey::Other => {
            let to_grid = before.focus == DeliveryFocus::Recipient
                && bindings.matches_logical(Action::NavUp, key);
            let moved = before.focus != after.focus && before.box_no == after.box_no;
            (moved && !to_grid)
                .then_some(MenuCue::Move)
                .into_iter()
                .collect()
        }
    }
}

fn delivery_confirm_cues(
    screen: &DeliveryScreenState,
    parcels: &kuluu_snapshot::DeliveryBoxState,
    inv: &DeliveryInventory,
    name_refused: bool,
) -> Vec<MenuCue> {
    let recipient_ok = matches!(parcels.recipient_status, RecipientStatus::Ok { .. });
    let outgoing = parcels.box_no == kuluu_snapshot::DeliveryBoxNo::Outgoing;
    let checking = screen.recipient_check.is_some();
    let allowed = |allowed: bool| vec![MenuCue::of_row(CursorRowState::of(allowed))];
    match screen.focus {
        DeliveryFocus::Recipient | DeliveryFocus::RecipientOk if checking => Vec::new(),
        DeliveryFocus::RecipientOk => {
            let no_name = screen.recipient_draft.is_none() && !recipient_ok;
            if name_refused || no_name {
                vec![MenuCue::Confirm, MenuCue::Refuse]
            } else {
                vec![MenuCue::Confirm]
            }
        }
        DeliveryFocus::Slot(slot) if outgoing => {
            let filled = parcels.slots.get(slot).is_some_and(Option::is_some);
            allowed(filled || recipient_ok)
        }
        DeliveryFocus::Gil => allowed(recipient_ok && delivery::first_free_slot(parcels).is_some()),
        DeliveryFocus::SendOk => allowed(recipient_ok),
        DeliveryFocus::InvRow(row) => inv.rows.get(row).map_or_else(Vec::new, |row| {
            allowed(recipient_ok && !row.dim && delivery::first_free_slot(parcels).is_some())
        }),
        DeliveryFocus::RejectBtn => allowed(!delivery::return_dimmed(parcels, screen)),
        DeliveryFocus::Recipient
        | DeliveryFocus::Slot(_)
        | DeliveryFocus::GridCancel
        | DeliveryFocus::CancelSentBtn
        | DeliveryFocus::Exit
        | DeliveryFocus::TakeBtn
        | DeliveryFocus::DropBtn => vec![MenuCue::Confirm],
    }
}

/// One key on the shop. `rows` is the list that `before` showed.
pub(super) fn shop_cue(
    key: &Key,
    bindings: &Bindings,
    before: &ShopScreenState,
    after: &ShopScreenState,
    rows: &[ShopRow],
    snapshot: &SceneSnapshot,
) -> Option<MenuCue> {
    let pressed = WindowKey::of(key, bindings);
    match before.focus {
        ShopFocus::Menu => pressed.on_rows(OPEN, before.menu_cursor != after.menu_cursor),
        ShopFocus::List => {
            let row = shop_cursor_row(before, rows, snapshot);
            pressed.on_rows(row, before.cursor != after.cursor)
        }
        ShopFocus::Quantity => pressed.on_value(),
        ShopFocus::Confirm => pressed.on_rows(OPEN, before.confirm_yes != after.confirm_yes),
    }
}

/// The row a confirm finds in the shop window, by key or by pointer. `None` in an empty list.
pub(super) fn shop_cursor_row(
    screen: &ShopScreenState,
    rows: &[ShopRow],
    snapshot: &SceneSnapshot,
) -> Option<CursorRowState> {
    if screen.focus != ShopFocus::List {
        return OPEN;
    }
    rows.get(screen.cursor)
        .map(|row| CursorRowState::of(shop_row_open(screen.mode, row, snapshot)))
}

/// Whether the shop list draws the row bright.
fn shop_row_open(mode: ShopMode, row: &ShopRow, snapshot: &SceneSnapshot) -> bool {
    row.sellable
        && (mode == ShopMode::Sell
            || (!shop::rank_locked(row, snapshot) && row.price <= delivery::current_gil(snapshot)))
}

/// One key on a browsed bazaar.
pub(super) fn bazaar_cue(
    key: &Key,
    bindings: &Bindings,
    before: &BazaarScreenState,
    after: &BazaarScreenState,
    snapshot: &SceneSnapshot,
) -> Option<MenuCue> {
    let pressed = WindowKey::of(key, bindings);
    if let Some(buy) = before.pending {
        let moved = after.pending.is_some_and(|to| to.confirm != buy.confirm);
        return pressed.on_rows(OPEN, moved);
    }
    if before.quantity.is_some() {
        return pressed.on_value();
    }
    let gil = delivery::current_gil(snapshot);
    let row = snapshot
        .bazaar
        .as_ref()
        .and_then(|view| view.items.get(before.cursor))
        .map(|entry| CursorRowState::of(entry.total_price(1) <= gil));
    pressed.on_rows(row, before.cursor != after.cursor)
}

/// One key on the Check window.
pub(super) fn check_cue(
    key: &Key,
    bindings: &Bindings,
    before: &CheckTarget,
    after: &CheckTarget,
    snapshot: &SceneSnapshot,
) -> Option<MenuCue> {
    let target = before.target_id?;
    let row = CursorRowState::of(!before.on_wares || check_view::has_wares(snapshot, target));
    let moved = (before.slot, before.on_wares) != (after.slot, after.on_wares);
    WindowKey::of(key, bindings).on_rows(Some(row), moved)
}

/// What a click on the row under the auction cursor sounds. `None` where Enter is silent too.
pub(super) fn auction_click_cue(
    at: &AuctionScreenState,
    inv: &AuctionSellInventory,
    snapshot: &SceneSnapshot,
) -> Option<MenuCue> {
    auction_row(at, inv, snapshot).map(MenuCue::of_row)
}

/// One key on the auction counter. The caller asks only while no request is in flight.
pub(super) fn auction_cue(
    key: &Key,
    bindings: &Bindings,
    before: &AuctionScreenState,
    after: &AuctionScreenState,
    inv: &AuctionSellInventory,
    snapshot: &SceneSnapshot,
) -> Option<MenuCue> {
    let moved = auction_cursor(&before.screen) != auction_cursor(&after.screen);
    WindowKey::of(key, bindings).on_rows(auction_row(before, inv, snapshot), moved)
}

/// The cursor of the auction list or box that takes the keys. A price control has none.
fn auction_cursor(screen: &AhScreen) -> Option<usize> {
    match screen {
        AhScreen::Root { cursor }
        | AhScreen::Category { cursor, .. }
        | AhScreen::SellList { cursor }
        | AhScreen::SalesStatus { cursor }
        | AhScreen::SaleMenu { cursor, .. }
        | AhScreen::Catalog {
            cursor,
            overlay: None,
        }
        | AhScreen::Catalog {
            overlay: Some(CatalogOverlay::ItemMenu { cursor } | CatalogOverlay::Sort { cursor }),
            ..
        } => Some(*cursor),
        AhScreen::BidConfirm { cursor, .. }
        | AhScreen::SellConfirm { cursor, .. }
        | AhScreen::FeeConfirm { cursor, .. }
        | AhScreen::PlaceConfirm { cursor, .. }
        | AhScreen::StopSaleConfirm { cursor, .. } => Some(usize::from(*cursor == YesNo::No)),
        AhScreen::History { .. } | AhScreen::BidPrice { .. } | AhScreen::SellPrice { .. } => None,
    }
}

/// The auction row under the cursor. `None` where a confirm has no charted sound.
fn auction_row(
    state: &AuctionScreenState,
    inv: &AuctionSellInventory,
    snapshot: &SceneSnapshot,
) -> Option<CursorRowState> {
    let open = match &state.screen {
        AhScreen::History { .. } => return None,
        AhScreen::Catalog {
            cursor,
            overlay: None,
        } => {
            auction::catalog_rows(state, snapshot).get(*cursor)?;
            true
        }
        AhScreen::Catalog {
            overlay: Some(CatalogOverlay::ItemMenu { cursor }),
            ..
        } => *cursor != auction::ITEM_MENU_BID_ROW || auction::bid_available(state, snapshot),
        AhScreen::SellList { cursor } => {
            let row = inv.rows.get(*cursor)?;
            row.sellable && !row.depleted
        }
        AhScreen::SalesStatus { cursor } => {
            let sale = auction::sale_in_slot(snapshot, *cursor)?;
            if !auction::market::sale_menu_opens(sale) {
                return None;
            }
            true
        }
        AhScreen::SaleMenu { slot, cursor } => {
            let sale = auction::sale_in_slot(snapshot, *slot)?;
            auction::SaleMenuRows::of(sale, snapshot.zone_id).enabled(*cursor)
        }
        _ => true,
    };
    Some(CursorRowState::of(open))
}

/// The row of a menu level whose grid or item list is not a drawn `MenuList`. A confirm that
/// changes the level sounds by itself; this row answers the confirms that keep it.
pub(super) fn plain_row(
    stack: &MenuStack,
    dynamic: &kuluu_render::hud::menu::DynamicMenu,
    snapshot: &SceneSnapshot,
    item_needs: &dyn Fn(u16) -> Option<kuluu_render::hud::item_name_tone::EquipNeeds>,
) -> Option<CursorRowState> {
    use kuluu_render::hud::{item_meta, item_ui, menu};
    let level = stack.current()?;
    let action = || menu::entry_action(level.kind, level.cursor, dynamic);
    match level.kind {
        MenuKind::Equipment | MenuKind::EquipmentStorage => OPEN,
        kind if kind.is_equipment_items() && level.cursor == 0 => OPEN,
        kind if kind.is_equipment_items() => {
            let action = action()?;
            let item_no = action.item_no()?;
            let (container, container_index) = action.item_slot()?;
            let reference = kuluu_snapshot::EquippedRef {
                container,
                container_index,
            };
            let sub_slot = kind == MenuKind::EquipSlot(equipment_menu::SUB_SLOT);
            let sub_refused = sub_slot
                && ffxi_vocab::equip_info::lookup(item_no).is_some_and(|info| {
                    crate::view_native::slash_commands::sub_weapon_refusal(
                        &info,
                        snapshot.job_traits_known.as_deref(),
                        &snapshot.equipped_refs,
                        snapshot.inventory_main(),
                    )
                    .is_some()
                });
            let open = menu::equipment_item_open(snapshot, reference, item_no, item_needs(item_no));
            Some(CursorRowState::of(open && !sub_refused))
        }
        MenuKind::Items | MenuKind::UsableItems | MenuKind::TreasurePool => {
            let dim = action()?
                .item_slot()
                .and_then(|(container, index)| item_meta::find_slot(snapshot, container, index))
                .is_some_and(|slot| {
                    let items_window = level.kind == MenuKind::Items;
                    item_ui::item_row_dim(items_window, slot, snapshot, item_meta::now_vana_ts())
                });
            Some(CursorRowState::of(!dim))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::delivery::InvRow;
    use kuluu_snapshot::{DeliveryBoxNo, DeliveryBoxState};
    use MenuCue::{Cancel, Confirm, Move, Refuse, Switch};

    fn trade_row(selectable: bool) -> TradeItemRow {
        TradeItemRow {
            inv_slot: 1,
            item_no: 4112,
            quantity: 1,
            selectable,
        }
    }

    fn trade_answer(key: Key, before: &TradeState, after: &TradeState) -> Vec<MenuCue> {
        let rows = [trade_row(true), trade_row(false)];
        trade_cues(&key, &Bindings::default(), before, after, &rows)
    }

    #[test]
    fn paste_refuses_until_something_is_copied() {
        use macro_editor::{OPTION_COPY, OPTION_PASTE};
        let heard = |key: Key, before, after, copied| {
            macro_option_cue(&key, &Bindings::default(), Some(before), after, copied)
        };
        assert_eq!(heard(Key::Enter, OPTION_PASTE, None, false), [Refuse]);
        assert_eq!(heard(Key::Enter, OPTION_PASTE, None, true), [Confirm]);
        assert_eq!(heard(Key::Enter, OPTION_COPY, None, false), [Confirm]);
        let down = heard(Key::ArrowDown, OPTION_COPY, Some(OPTION_PASTE), false);
        assert_eq!(down, [Move]);
        let escape = heard(Key::Escape, OPTION_COPY, None, false);
        assert_eq!(escape, [Cancel, Switch], "the keys go back to the grid");
        assert_eq!(heard(Key::F12, OPTION_COPY, None, false), []);
    }

    #[test]
    fn a_price_is_silent_and_its_sell_box_sounds_each_key() {
        use kuluu_render::hud::own_bazaar::PriceAnswer;
        use kuluu_render::hud::stack_count::StackCount;
        let entry = |answer| PriceEntry {
            index: 1,
            item_no: 4112,
            price: StackCount::price(5, 9),
            answer,
        };
        let heard = |key: Key, before, after: Option<Option<PriceAnswer>>| {
            own_price_cue(&key, &Bindings::default(), entry(before), after.map(entry))
        };
        let (cancel, sell) = (Some(PriceAnswer::Cancel), Some(PriceAnswer::Sell));
        assert_eq!(heard(Key::ArrowUp, None, Some(None)), None);
        assert_eq!(heard(Key::Enter, None, Some(cancel)), Some(Confirm));
        assert_eq!(heard(Key::ArrowUp, cancel, Some(sell)), Some(Move));
        assert_eq!(heard(Key::ArrowUp, sell, Some(sell)), None);
        assert_eq!(heard(Key::Enter, sell, None), Some(Confirm));
        assert_eq!(heard(Key::Escape, cancel, None), Some(Cancel));
    }

    #[test]
    fn the_trade_item_list_sounds_once_for_an_open_and_a_dim_row() {
        let on = |row| TradeState {
            open: true,
            focus: TradeFocus::Slot(0),
            picker: Some(row),
            ..Default::default()
        };
        assert_eq!(trade_answer(Key::Enter, &on(0), &on(0)), [Confirm]);
        assert_eq!(trade_answer(Key::Enter, &on(1), &on(1)), [Refuse]);
        assert_eq!(trade_answer(Key::Enter, &on(2), &on(2)), []);
        assert_eq!(trade_answer(Key::ArrowDown, &on(0), &on(1)), [Move]);
        assert_eq!(trade_answer(Key::ArrowDown, &on(1), &on(1)), []);
        assert_eq!(trade_answer(Key::Escape, &on(0), &on(0)), [Cancel]);
    }

    /// Only an empty offer to an NPC plays two sounds, as the reference does.
    #[test]
    fn trade_ok_on_an_empty_offer_confirms_and_then_refuses() {
        let ok = |player| TradeState {
            open: true,
            focus: TradeFocus::Ok,
            player,
            ..Default::default()
        };
        let enter = |state: &TradeState| trade_answer(Key::Enter, state, state);
        assert_eq!(enter(&ok(false)), [Confirm, Refuse]);
        assert_eq!(enter(&ok(true)), [Confirm]);
        let filled = TradeState {
            gil: 1,
            ..ok(false)
        };
        assert_eq!(enter(&filled), [Confirm]);
        assert_eq!(trade_answer(Key::Escape, &filled, &filled), [Cancel]);
    }

    #[test]
    fn the_synthesis_window_sounds_each_part_by_its_own_rule() {
        let row = |index, locked| BagRow {
            index,
            item_no: 688,
            quantity: 1,
            locked,
        };
        let rows = [row(7, false), row(8, false), row(9, true)];
        let grid = SynthesisGrid::open(rows[0]);
        let on = |focus| SynthesisGrid {
            focus,
            ..grid.clone()
        };
        let list = |cursor| SynthesisGrid {
            picker: Some(cursor),
            ..grid.clone()
        };
        let cues = |key, before: &SynthesisGrid, after: Option<&SynthesisGrid>, refused| {
            synthesis_cues(&key, &Bindings::default(), before, after, &rows, refused)
        };
        let (ok, cancel) = (on(GridFocus::Ok), on(GridFocus::Cancel));

        assert_eq!(cues(Key::ArrowUp, &grid, Some(&grid), false), []);
        assert_eq!(
            cues(Key::ArrowRight, &grid, Some(&on(GridFocus::Slot(1))), false),
            [Move]
        );
        assert_eq!(cues(Key::Enter, &grid, Some(&list(0)), false), [Confirm]);
        assert_eq!(cues(Key::Escape, &grid, Some(&cancel), false), [Cancel]);
        assert_eq!(cues(Key::Escape, &cancel, Some(&cancel), false), [Cancel]);
        assert_eq!(cues(Key::Enter, &cancel, None, false), [Confirm]);
        assert_eq!(cues(Key::Enter, &ok, None, false), [Confirm]);
        assert_eq!(cues(Key::Enter, &ok, Some(&ok), true), [Confirm, Refuse]);

        assert_eq!(
            cues(Key::ArrowDown, &list(0), Some(&list(1)), false),
            [Move]
        );
        assert_eq!(cues(Key::Escape, &list(1), Some(&grid), false), [Cancel]);
        assert_eq!(cues(Key::Enter, &list(1), Some(&grid), false), [Confirm]);
        assert_eq!(
            cues(Key::Enter, &list(0), Some(&list(0)), false),
            [Refuse],
            "the chosen crystal is dim"
        );
        assert_eq!(cues(Key::Enter, &list(2), Some(&list(2)), false), [Refuse]);
        assert_eq!(cues(Key::Enter, &list(3), Some(&list(3)), false), []);
    }

    #[test]
    fn the_partner_offer_sounds_the_way_in_the_way_out_and_its_moves() {
        let own = TradeState {
            player: true,
            open: true,
            ..Default::default()
        };
        let partner = |cell| TradeState {
            in_partner: true,
            partner_cell: cell,
            ..own.clone()
        };
        let parked = TradeState {
            focus: TradeFocus::Cancel,
            ..own.clone()
        };
        let cues = |key: Key, before: &TradeState, after: &TradeState| {
            trade_cues(&key, &Bindings::default(), before, after, &[])
        };
        let window = || Key::Character("f".into());
        assert_eq!(cues(window(), &own, &partner(0)), [Switch]);
        assert_eq!(cues(window(), &partner(0), &own), [Switch]);
        assert_eq!(cues(Key::ArrowDown, &own, &partner(2)), [Switch]);
        assert_eq!(cues(Key::ArrowRight, &partner(0), &partner(1)), [Move]);
        assert_eq!(cues(Key::ArrowLeft, &partner(0), &partner(0)), []);
        assert_eq!(cues(Key::Enter, &partner(0), &partner(0)), [Confirm]);
        assert_eq!(cues(Key::Escape, &partner(0), &parked), [Cancel]);
    }

    #[test]
    fn the_pool_box_sounds_done_and_the_cancel_that_leaves_it() {
        let cues = |key: Key| pool_box_cues(&key, &Bindings::default());
        assert_eq!(cues(Key::Enter), [Confirm]);
        assert_eq!(cues(Key::Escape), [Cancel, Switch]);
        assert_eq!(cues(Key::ArrowDown), []);
        assert_eq!(cues(Key::Character("f".into())), []);
    }

    #[test]
    fn the_synthesis_history_sounds_its_buttons_and_its_options_box() {
        const OK: HistoryCursor = (Some(GridFocus::Ok), None);
        const CANCEL: HistoryCursor = (Some(GridFocus::Cancel), None);
        const LIST: HistoryCursor = (None, None);
        const BOX: HistoryCursor = (None, Some(0));
        let cues = |key: Key, before, after, recipe, ok| {
            synthesis_history_cues(&key, &Bindings::default(), before, after, recipe, ok)
        };
        assert_eq!(cues(Key::ArrowDown, OK, CANCEL, true, None), [Move]);
        assert_eq!(cues(Key::ArrowDown, CANCEL, CANCEL, true, None), []);
        assert_eq!(cues(Key::Escape, CANCEL, CANCEL, true, None), [Cancel]);
        assert_eq!(cues(Key::Enter, CANCEL, LIST, true, None), [Confirm]);
        let ok = |answer| cues(Key::Enter, OK, OK, true, Some(answer));
        assert_eq!(ok(HistoryOk::Dim), [Refuse]);
        assert_eq!(ok(HistoryOk::Refused), [Confirm, Refuse]);
        assert_eq!(ok(HistoryOk::Sent), [Confirm]);

        assert_eq!(
            cues(Key::ArrowDown, BOX, (None, Some(1)), true, None),
            [Move]
        );
        assert_eq!(cues(Key::Enter, BOX, LIST, true, None), [Confirm]);
        assert_eq!(cues(Key::Enter, BOX, BOX, false, None), [Refuse]);
        assert_eq!(cues(Key::Escape, BOX, LIST, true, None), [Cancel, Switch]);
    }

    fn send_box(recipient_ok: bool) -> DeliveryBoxState {
        let mut parcels = DeliveryBoxState {
            box_no: DeliveryBoxNo::Outgoing,
            ..Default::default()
        };
        parcels.slots.resize(8, None);
        if recipient_ok {
            parcels.recipient_status = RecipientStatus::Ok {
                same_account: false,
            };
        }
        parcels
    }

    fn delivery_answer(
        key: Key,
        before: &DeliveryScreenState,
        after: &DeliveryScreenState,
        recipient_ok: bool,
    ) -> Vec<MenuCue> {
        let row = |dim| InvRow {
            inv_slot: 1,
            item_no: 4112,
            quantity: 1,
            dim,
            name: String::new(),
        };
        let inv = DeliveryInventory {
            rows: vec![row(false), row(true)],
            ..Default::default()
        };
        delivery_cues(
            &key,
            &Bindings::default(),
            before,
            after,
            &send_box(recipient_ok),
            &inv,
            false,
        )
    }

    #[test]
    fn a_delivery_confirm_sounds_once_for_an_open_and_a_refused_row() {
        let on = |focus| DeliveryScreenState {
            focus,
            ..Default::default()
        };
        let enter = |focus, ok| delivery_answer(Key::Enter, &on(focus), &on(focus), ok);
        assert_eq!(enter(DeliveryFocus::Slot(0), true), [Confirm]);
        assert_eq!(enter(DeliveryFocus::Slot(0), false), [Refuse]);
        assert_eq!(enter(DeliveryFocus::Gil, true), [Confirm]);
        assert_eq!(enter(DeliveryFocus::Gil, false), [Refuse]);
        assert_eq!(enter(DeliveryFocus::SendOk, false), [Refuse]);
        assert_eq!(enter(DeliveryFocus::InvRow(0), true), [Confirm]);
        assert_eq!(enter(DeliveryFocus::InvRow(1), true), [Refuse]);
        assert_eq!(enter(DeliveryFocus::InvRow(2), true), []);
        assert_eq!(enter(DeliveryFocus::RecipientOk, false), [Confirm, Refuse]);
    }

    #[test]
    fn a_delivery_cursor_move_sounds_except_from_the_name_up_to_the_grid() {
        let on = |focus| DeliveryScreenState {
            focus,
            ..Default::default()
        };
        let step = |key, from, to| delivery_answer(key, &on(from), &on(to), true);
        let (name, slot) = (DeliveryFocus::Recipient, DeliveryFocus::Slot);
        assert_eq!(step(Key::ArrowRight, slot(0), slot(1)), [Move]);
        assert_eq!(step(Key::ArrowUp, slot(0), slot(0)), []);
        assert_eq!(step(Key::ArrowUp, name, slot(0)), []);
        assert_eq!(
            step(Key::ArrowDown, name, DeliveryFocus::RecipientOk),
            [Move]
        );
        assert_eq!(step(Key::Escape, slot(0), name), [Cancel]);
    }

    #[test]
    fn a_shop_list_sounds_for_a_bright_a_dim_and_no_row() {
        let state = ShopScreenState {
            mode: ShopMode::Sell,
            focus: ShopFocus::List,
            ..Default::default()
        };
        let row = |sellable| ShopRow {
            index: 0,
            item_no: 4112,
            price: 0,
            quantity: 1,
            sellable,
            guild_rank: None,
        };
        let snapshot = SceneSnapshot::default();
        let enter = |rows: &[ShopRow]| {
            shop_cue(
                &Key::Enter,
                &Bindings::default(),
                &state,
                &state,
                rows,
                &snapshot,
            )
        };
        assert_eq!(enter(&[row(true)]), Some(Confirm));
        assert_eq!(enter(&[row(false)]), Some(Refuse));
        assert_eq!(enter(&[]), None);
    }

    #[test]
    fn an_auction_sell_list_sounds_for_a_bright_and_a_dim_row() {
        let state = AuctionScreenState {
            screen: AhScreen::SellList { cursor: 0 },
            ..Default::default()
        };
        let enter = |sellable, depleted| {
            let inv = AuctionSellInventory {
                rows: vec![auction::SellRow {
                    inv_slot: 1,
                    item_no: 4112,
                    quantity: 1,
                    sellable,
                    depleted,
                }],
            };
            auction_cue(
                &Key::Enter,
                &Bindings::default(),
                &state,
                &state,
                &inv,
                &SceneSnapshot::default(),
            )
        };
        assert_eq!(enter(true, false), Some(Confirm));
        assert_eq!(enter(false, false), Some(Refuse));
        assert_eq!(
            enter(true, true),
            Some(Refuse),
            "a charged item that is not full"
        );
    }

    #[test]
    fn the_equipment_grid_reports_an_open_row_and_an_empty_item_list_none() {
        let row = |kind| {
            plain_row(
                &MenuStack::direct(kind),
                &Default::default(),
                &SceneSnapshot::default(),
                &|_| None,
            )
        };
        assert_eq!(row(MenuKind::Equipment), OPEN);
        assert_eq!(row(MenuKind::Items), None);
        assert_eq!(row(MenuKind::Status), None);
    }
}
