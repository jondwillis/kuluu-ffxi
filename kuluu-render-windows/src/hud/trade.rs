mod amount_marks;

use crate::hud::chrome::PanelChrome;
use crate::hud::style::pt;
use crate::hud::tinted_text::{add_tinted_text, write_game_text, TintedText};
use amount_marks::spawn_amount_marks;
use bevy::prelude::*;
use kuluu_snapshot::SceneSnapshot;

use crate::hud::detail_badges::{spawn_title_row, DetailBadges, TitleInset};
use crate::hud::digit_spinner::{self, DigitSpinner, SpinnerSlot, SpinnerUnit};
use crate::hud::exchange_panes::{self, CELL_PX};
use crate::hud::item_meta::{self, ItemDetail, ItemStatic};
use crate::hud::item_screen::{
    detail_body_text, detail_card_text, spawn_detail_icon, KeptEmptyPlate, DETAIL_ICON_GAP_PX,
};
use crate::hud::menu_cell_art::{
    self, MenuCellArt, MenuCellArtLoaded, MenuCellCursor, MenuCellFocus,
};
use crate::hud::stack_count::{self, StackCount, StackCountPart};
use crate::hud::style::{self, theme};
use crate::hud::world_commands::{command_rows, WorldCommand};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::commands_context::CommandsContext;

pub const ITEM_FLAG_RARE: u16 = 0x8000;

pub const ITEM_FLAG_EX: u16 = 0x4000;

pub const TRADE_COLS: usize = 4;
pub const TRADE_ROWS: usize = 2;
pub const TRADE_SLOTS: usize = TRADE_COLS * TRADE_ROWS;

pub const LOCKED_NAME_TINT: Color = Color::srgb(0.85, 0.35, 0.10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TradeSlotItem {
    pub item_no: u16,
    pub count: u16,
    /// Main-inventory slot the item came from; marks its list row as placed.
    pub inv_slot: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeFocus {
    Gil,

    Slot(usize),

    Ok,

    Cancel,
}

impl Default for TradeFocus {
    fn default() -> Self {
        TradeFocus::Slot(0)
    }
}

#[derive(Resource, Debug, Clone, Default)]
pub struct TradeState {
    pub open: bool,

    pub target_id: u32,

    pub slots: [Option<TradeSlotItem>; TRADE_SLOTS],

    pub gil: u32,

    pub focus: TradeFocus,

    /// The shared amount picker, open while a gil amount is being sized.
    pub selector: Option<DigitSpinner>,

    /// The count control, open over the item list while a stack's count is
    /// being set; the list keeps its cursor behind it.
    pub quantity: Option<StackCount>,

    /// Root Command menu row to reopen on Cancel when the pane came from root
    /// Trade; `None` when it came from the target command list.
    pub return_root_cursor: Option<usize>,

    /// The targeted quick Commands context to reopen with Trade selected when
    /// the player trade started from that list.
    pub return_commands: Option<CommandsContext>,

    /// Inventory list cursor while an item is being chosen for the focused slot.
    pub picker: Option<usize>,

    /// First list row drawn; it scrolls one row with the cursor and a page on Left/Right.
    pub list: crate::hud::list_view::ListViewport,

    /// List row the cursor held when the list last closed; the next open
    /// starts there. Cleared with the rest of the pane state.
    pub remembered_row: Option<usize>,

    /// The list window at that close; reopening restores it.
    pub remembered_list: Option<crate::hud::list_view::ListViewport>,

    /// A player trade: names, the partner section, and
    /// server-driven slots. `false` is the NPC hand-over pane.
    pub player: bool,

    /// The partner's offer has the keys. Its cursor starts on the first cell and keeps its cell.
    pub in_partner: bool,
    pub partner_cell: usize,

    /// This player pressed OK since the last slot change; the name shows orange
    /// and the cursor stays on OK.
    pub self_locked: bool,
}

impl TradeState {
    /// The pane cursor shows unless the item list, the amount picker or the partner's offer
    /// has it.
    pub fn cursor_shown(&self) -> bool {
        self.picker.is_none() && self.selector.is_none() && !self.in_partner
    }

    /// Whether `focus` draws its focused art. It stays while the item list
    /// or the price counter is open, though the pointer hides.
    pub fn shows_focused_art(&self, focus: TradeFocus) -> bool {
        focus == self.focus
    }

    pub fn open(target_id: u32) -> Self {
        Self {
            open: true,
            target_id,
            slots: [None; TRADE_SLOTS],
            gil: 0,
            focus: TradeFocus::default(),
            selector: None,
            quantity: None,
            return_root_cursor: None,
            return_commands: None,
            picker: None,
            list: Default::default(),
            remembered_row: None,
            remembered_list: None,
            player: false,
            in_partner: false,
            partner_cell: 0,
            self_locked: false,
        }
    }

    /// The player pane, opened when the server starts the trade. It closes to
    /// the origin menu, as the reference does on both sides.
    pub fn open_player(partner_id: u32, origin: PlayerTradeOrigin) -> Self {
        let (return_root_cursor, return_commands) = match origin {
            PlayerTradeOrigin::World => (None, None),
            PlayerTradeOrigin::Root { cursor } => (Some(cursor), None),
            PlayerTradeOrigin::Commands(context) => (None, Some(context)),
        };
        Self {
            player: true,
            return_root_cursor,
            return_commands,
            ..Self::open(partner_id)
        }
    }

    pub fn reset(&mut self) {
        *self = TradeState::default();
    }

    pub fn placed_count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }

    pub fn first_free_slot(&self) -> Option<usize> {
        self.slots.iter().position(|s| s.is_none())
    }

    /// No item and no gil offered; the reference ignores OK on such an offer.
    pub fn is_empty_offer(&self) -> bool {
        self.gil == 0 && self.placed_count() == 0
    }
}

/// The 0x036 entries for an NPC offer: gil first as inventory slot 0, then the
/// placed slots in grid order.
pub fn npc_offer_entries(state: &TradeState) -> Vec<(u8, u32)> {
    let gil = (state.gil > 0).then_some((0, state.gil));
    gil.into_iter()
        .chain(
            state
                .slots
                .iter()
                .flatten()
                .map(|s| (s.inv_slot, u32::from(s.count))),
        )
        .collect()
}

pub fn is_tradeable(item_no: u16, dat: Option<&ItemStatic>, snapshot: &SceneSnapshot) -> bool {
    if snapshot.equipped.contains(&Some(item_no)) {
        return false;
    }
    if let Some(st) = dat {
        if st.flags & (ITEM_FLAG_RARE | ITEM_FLAG_EX) != 0 {
            return false;
        }
    }
    true
}

/// A trade cell's count: any stacking item shows it, even 1; an item that
/// does not stack shows none.
fn cell_count(item_no: u16, count: u32) -> String {
    let stacks = ffxi_vocab::item_flags::stack_size(item_no) > 1;
    if count > 1 || (count == 1 && stacks) {
        count.to_string()
    } else {
        String::new()
    }
}

/// Where a player trade returns when its pane closes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerTradeOrigin {
    /// No menu to restore; the pane closes to the world.
    World,
    /// Root Command menu on the Trade row.
    Root { cursor: usize },
    /// The targeted quick Commands list on its Trade row.
    Commands(CommandsContext),
}

/// A request to start a Trade. The main menu, the quick Commands list and the
/// typed `/trade` command write it; `TradeUiPlugin` answers with the range
/// check, target selection, or the pane.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeRequest {
    /// Root Command menu Trade, returning to `return_root_cursor`.
    Root { return_root_cursor: usize },
    /// The quick Commands list's Trade row on `target_id`.
    Commands { target_id: u32 },
    /// A bare `/trade` line on the selected player `target_id`.
    Typed { target_id: u32 },
}

/// The Trade pane's state and drawing. `spawn_schedule` is where the HUD spawns
/// its in-game nodes. Input and requests belong to the client's `TradeUiPlugin`.
pub struct TradePanelPlugin<L> {
    pub spawn_schedule: L,
}

impl<L: bevy::ecs::schedule::ScheduleLabel + Clone> Plugin for TradePanelPlugin<L> {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        crate::hud::item_screen::add_detail_icon_plates(app);
        if !app.is_plugin_added::<menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(menu_cell_art::MenuCellArtPlugin);
        }
        crate::hud::list_view::add_scroll_grip(app);
        app.add_systems(Update, drag_trade_grip.before(update_trade_window));
        app.init_resource::<TradeState>()
            .add_systems(
                Update,
                (
                    close_trade_on_lifecycle_loss,
                    load_trade_art,
                    update_trade_window,
                    update_partner_cells,
                    update_trade_pane_input,
                    update_trade_scrollbar,
                )
                    .chain(),
            )
            .add_systems(self.spawn_schedule.clone(), spawn_trade_window);
    }
}

pub fn focus_up(state: &mut TradeState) {
    state.focus = match state.focus {
        TradeFocus::Gil => TradeFocus::Gil,
        TradeFocus::Slot(i) if i < TRADE_COLS => TradeFocus::Gil,
        TradeFocus::Slot(i) => TradeFocus::Slot(i - TRADE_COLS),
        // OK Up reaches the gil field, as the `menu    trade` nav table says.
        TradeFocus::Ok => TradeFocus::Gil,
        TradeFocus::Cancel => TradeFocus::Ok,
    };
}

/// Down on the lower row of a player's offer reaches the partner's cell under it.
pub fn focus_down(state: &mut TradeState) {
    if let (true, TradeFocus::Slot(i)) = (state.player, state.focus) {
        if i + TRADE_COLS >= TRADE_SLOTS {
            state.in_partner = true;
            state.partner_cell = i % TRADE_COLS;
            return;
        }
    }
    state.focus = match state.focus {
        TradeFocus::Gil => TradeFocus::Ok,
        TradeFocus::Slot(i) if i + TRADE_COLS < TRADE_SLOTS => TradeFocus::Slot(i + TRADE_COLS),
        TradeFocus::Slot(i) => TradeFocus::Slot(i),
        TradeFocus::Ok => TradeFocus::Cancel,
        TradeFocus::Cancel => TradeFocus::Cancel,
    };
}

pub fn focus_left(state: &mut TradeState) {
    state.focus = match state.focus {
        TradeFocus::Slot(i) if i % TRADE_COLS > 0 => TradeFocus::Slot(i - 1),
        TradeFocus::Ok => TradeFocus::Slot(TRADE_COLS - 1),
        TradeFocus::Cancel => TradeFocus::Slot(TRADE_SLOTS - 1),
        other => other,
    };
}

pub fn focus_right(state: &mut TradeState) {
    state.focus = match state.focus {
        TradeFocus::Slot(i) if i % TRADE_COLS < TRADE_COLS - 1 => TradeFocus::Slot(i + 1),
        TradeFocus::Slot(i) if i < TRADE_COLS => TradeFocus::Ok,
        TradeFocus::Slot(_) => TradeFocus::Cancel,
        other => other,
    };
}

/// The window key in a player trade: the keys go to the other offer, and no cursor moves.
pub fn switch_offer(state: &mut TradeState) {
    state.in_partner = state.player && !state.in_partner;
}

/// Up on the upper row of the partner's cells reaches the own cell over it, unless OK holds the
/// own cursor.
pub fn partner_up(state: &mut TradeState) {
    if state.partner_cell >= TRADE_COLS {
        state.partner_cell -= TRADE_COLS;
    } else if !state.self_locked {
        state.in_partner = false;
        state.focus = TradeFocus::Slot(TRADE_SLOTS - TRADE_COLS + state.partner_cell);
    }
}

pub fn partner_down(state: &mut TradeState) {
    if state.partner_cell + TRADE_COLS < TRADE_SLOTS {
        state.partner_cell += TRADE_COLS;
    }
}

pub fn partner_left(state: &mut TradeState) {
    if state.partner_cell % TRADE_COLS > 0 {
        state.partner_cell -= 1;
    }
}

pub fn partner_right(state: &mut TradeState) {
    if state.partner_cell % TRADE_COLS < TRADE_COLS - 1 {
        state.partner_cell += 1;
    }
}

/// One main-inventory row of the trade item list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TradeItemRow {
    pub inv_slot: u8,
    pub item_no: u16,
    pub quantity: u32,
    /// Locked rows (equipped or reserved) are dim and ignore Enter.
    /// Rare/Ex items stay selectable: the reference listed Adventurer Cpn. bright.
    pub selectable: bool,
}

pub fn trade_item_rows(snap: &SceneSnapshot) -> Vec<TradeItemRow> {
    snap.inventory_main()
        .iter()
        .filter(|it| it.index != 0 && it.item_no != 0 && it.item_no != ffxi_proto::map::GIL_ITEM_NO)
        .map(|it| TradeItemRow {
            inv_slot: it.index,
            item_no: it.item_no,
            quantity: it.quantity,
            selectable: !it.locked,
        })
        .collect()
}

pub fn is_placed(state: &TradeState, inv_slot: u8) -> bool {
    state.slots.iter().flatten().any(|s| s.inv_slot == inv_slot)
}

/// Enter on a slot, empty or filled, opens the list on the row it last closed
/// on, or on the first row of a new pane
/// (docs/stage45-reference-readings-implement-d433-w272-20261227.json).
pub fn open_picker(state: &mut TradeState, rows: &[TradeItemRow]) {
    let TradeFocus::Slot(_) = state.focus else {
        return;
    };
    let remembered = state.remembered_row.filter(|&row| row < rows.len());
    let cursor = remembered.unwrap_or(0);
    state.picker = Some(cursor);
    state.list = remembered.and(state.remembered_list).unwrap_or_default();
    state.list.follow(cursor, rows.len());
}

pub fn picker_up(state: &mut TradeState) {
    if let Some(c) = state.picker.as_mut() {
        *c = c.saturating_sub(1);
        state.list.follow(*c, usize::MAX);
    }
}

pub fn picker_down(state: &mut TradeState, rows: &[TradeItemRow]) {
    if let Some(c) = state.picker.as_mut() {
        *c = (*c + 1).min(rows.len().saturating_sub(1));
        state.list.follow(*c, rows.len());
    }
}

/// Left or Right in the list moves the cursor one page of rows.
pub fn picker_page(state: &mut TradeState, rows: &[TradeItemRow], forward: bool) {
    if let Some(c) = state.picker.as_mut() {
        let before = state.list.start;
        state.list.page(forward, rows.len());
        *c = if state.list.start == before {
            crate::hud::list_view::page_cursor(*c, rows.len(), forward)
        } else {
            state.list.start
        };
        state.list.follow(*c, rows.len());
    }
}

/// Enter in the list: a selectable row not already placed in another slot goes
/// into the focused slot and focus returns to it. A stack opens the count
/// control first; [`quantity_confirm`] then places the chosen count.
pub fn picker_confirm(state: &mut TradeState, rows: &[TradeItemRow]) {
    let (Some(cursor), TradeFocus::Slot(slot)) = (state.picker, state.focus) else {
        return;
    };
    let Some(row) = rows.get(cursor) else {
        return;
    };
    let elsewhere = state
        .slots
        .iter()
        .enumerate()
        .any(|(i, s)| i != slot && s.is_some_and(|s| s.inv_slot == row.inv_slot));
    if !row.selectable || elsewhere {
        return;
    }
    if row.quantity > 1 {
        state.quantity = Some(StackCount::new(row.quantity));
        return;
    }
    state.slots[slot] = Some(TradeSlotItem {
        item_no: row.item_no,
        count: 1,
        inv_slot: row.inv_slot,
    });
    close_picker(state);
}

/// Closes the item list and keeps its row and window for the next open.
pub fn close_picker(state: &mut TradeState) {
    state.remembered_row = state.picker.take();
    state.remembered_list = Some(state.list);
}

/// Help line while a stack's count is being set (observed 2026-11-15).
pub const TRADE_QUANTITY_HINT: &str = "Set the number of items.";

/// Enter on the count control: the chosen count goes into the focused slot
/// and the list closes.
pub fn quantity_confirm(state: &mut TradeState, rows: &[TradeItemRow]) {
    let (Some(count), Some(cursor), TradeFocus::Slot(slot)) =
        (state.quantity.take(), state.picker, state.focus)
    else {
        return;
    };
    let Some(row) = rows.get(cursor) else {
        return;
    };
    state.slots[slot] = Some(TradeSlotItem {
        item_no: row.item_no,
        count: u16::try_from(count.value).unwrap_or(u16::MAX),
        inv_slot: row.inv_slot,
    });
    close_picker(state);
}

/// Escape from the count control: the list closes with nothing placed and the
/// cursor returns to the offer slot.
pub fn quantity_cancel(state: &mut TradeState) {
    state.quantity = None;
    close_picker(state);
}

/// Escape never closes the reference pane; it only parks the cursor on Cancel, from the
/// partner's offer too.
pub fn cancel_focus(state: &mut TradeState) {
    state.in_partner = false;
    state.focus = TradeFocus::Cancel;
}

pub fn begin_gil_entry(state: &mut TradeState, snapshot_gil: u32) {
    state.selector = Some(DigitSpinner::new(snapshot_gil));
}

/// Gil counter Left/Right: past the widest digit takes All, past the
/// ones digit resets to 0; otherwise they move the digit cursor.
pub fn gil_left(spinner: &mut DigitSpinner) {
    if spinner.at_widest_place() {
        spinner.set_all();
    } else {
        spinner.left();
    }
}

pub fn gil_right(spinner: &mut DigitSpinner) {
    if spinner.at_ones_place() {
        spinner.set_min();
    } else {
        spinner.right();
    }
}

pub fn gil_confirm(state: &mut TradeState) -> Option<u32> {
    let amount = state.selector.take()?.confirm();
    state.gil = amount;
    Some(amount)
}

pub fn place_item(
    state: &mut TradeState,
    slot: usize,
    item_no: u16,
    count: u16,
    dat: Option<&ItemStatic>,
    snapshot: &SceneSnapshot,
) -> bool {
    if slot >= TRADE_SLOTS || !is_tradeable(item_no, dat, snapshot) {
        return false;
    }
    state.slots[slot] = Some(TradeSlotItem {
        item_no,
        count: count.max(1),
        inv_slot: 0,
    });
    true
}

pub fn clear_slot(state: &mut TradeState, slot: usize) {
    if slot < TRADE_SLOTS {
        state.slots[slot] = None;
    }
}

pub fn focused_tooltip(
    state: &TradeState,
    snapshot: &SceneSnapshot,
    dat_lookup: impl Fn(u16) -> Option<ItemStatic>,
) -> Option<ItemDetail> {
    let TradeFocus::Slot(i) = state.focus else {
        return None;
    };
    let item = state.slots[i]?;
    Some(item_meta::compose_item_detail(
        item.item_no,
        item_meta::ItemInstance::InventoryItem,
        snapshot,
        dat_lookup(item.item_no),
    ))
}

pub const TRADE_OUT_OF_RANGE: &str = kuluu_snapshot::prompt_text::TARGET_OUT_OF_RANGE;

/// The own pane's name field, beside the gil bar: "Readability" reads
/// "Readabil..." and "Cleanup" is whole. The
/// reference clips by width; nine characters is the native limit. The partner
/// row has no bar and shows the whole name.
pub fn pane_name(name: &str) -> String {
    const FIT: usize = 9;
    if name.chars().count() <= FIT {
        name.to_string()
    } else {
        format!("{}...", name.chars().take(FIT - 1).collect::<String>())
    }
}

/// Help bar while root Trade picks its target.
pub const TRADE_PICK_HINT: &str = "Select target to trade with.";

/// The open and stay-open range for the pane; LSB's 0x036 accepts 6.0 too.
pub fn within_trade_range(me: kuluu_snapshot::Vec3, other: kuluu_snapshot::Vec3) -> bool {
    let (dx, dy, dz) = (other.x - me.x, other.y - me.y, other.z - me.z);
    let r = kuluu_render_ui::commands_context::NPC_INTERACT_YALMS;
    dx * dx + dy * dy + dz * dz <= r * r
}

/// Closes the pane and returns the mode to restore: the targeted Commands list
/// on Trade when the pane came from it, else the root on Trade when it came
/// from root Trade, otherwise the world.
pub fn close_to_return_mode(state: &mut TradeState) -> kuluu_render_ui::input_mode::InputMode {
    use kuluu_render_ui::input_mode::{InputMode, MenuStack};
    let root_cursor = state.return_root_cursor;
    let commands = state.return_commands;
    state.reset();
    if let Some(context) = commands {
        let mut stack = MenuStack::commands(context);
        let row = command_rows(&context)
            .iter()
            .position(|row| row.command == WorldCommand::Trade)
            .unwrap_or(0);
        if let Some(level) = stack.current_mut() {
            level.cursor = row;
        }
        return InputMode::Menu(stack);
    }
    match root_cursor {
        Some(cursor) => {
            let mut stack = MenuStack::root();
            if let Some(level) = stack.current_mut() {
                level.cursor = cursor;
            }
            InputMode::Menu(stack)
        }
        None => InputMode::World,
    }
}

/// Entity statuses of a counterpart that has left the world.
const STATUS_GONE: [u8; 2] = [2, 3];

/// Drops an open offer whose zone or counterpart is gone, so no stale pane
/// outlives the session state it was built against. A counterpart that
/// despawns leaves the menu under the pane, and leaving the open range also
/// prints the reference refusal line.
pub fn close_trade_on_lifecycle_loss(
    mut state: ResMut<SceneState>,
    mut trade: ResMut<TradeState>,
    mut mode: ResMut<kuluu_render_ui::input_mode::InputMode>,
    mut last_generation: Local<Option<u64>>,
) {
    let generation = state.snapshot.zone_generation;
    let zoned = last_generation
        .replace(generation)
        .is_some_and(|g| g != generation);
    if !trade.open {
        return;
    }
    // A player trade stays open while the partner is out of view; the server
    // closes it when they log out. The client's trade owner handles its zone
    // change with the refusal line and the origin menu.
    if trade.player {
        return;
    }
    let target = state
        .snapshot
        .entities
        .iter()
        .find(|e| e.id == trade.target_id);
    if zoned {
        trade.reset();
        if matches!(*mode, kuluu_render_ui::input_mode::InputMode::Trade) {
            *mode = kuluu_render_ui::input_mode::InputMode::World;
        }
        return;
    }
    let Some(target) = target.filter(|t| !STATUS_GONE.contains(&t.status)) else {
        let next = close_to_return_mode(&mut trade);
        if matches!(*mode, kuluu_render_ui::input_mode::InputMode::Trade) {
            *mode = next;
        }
        return;
    };
    if !within_trade_range(state.snapshot.self_pos.pos, target.pos) {
        let next = close_to_return_mode(&mut trade);
        if matches!(*mode, kuluu_render_ui::input_mode::InputMode::Trade) {
            *mode = next;
        }
        state.push_local_toast(kuluu_render_core::snapshot::system_chat_line(
            TRADE_OUT_OF_RANGE.into(),
        ));
    }
}

#[derive(Component)]
pub struct TradePanel;

/// The trade window's grid pane.
#[derive(Component)]
pub(crate) struct TradeGridPane;

/// The Items list pane beside the trade window.
#[derive(Component)]
pub(crate) struct TradeListPane;

/// A grid, gil, OK, or Cancel cell; grid cells hold an icon plate and a count.
#[derive(Component, Clone, Copy)]
pub struct TradeCell {
    pub focus: TradeFocus,
}

#[derive(Component, Clone, Copy)]
pub(crate) struct TradeCellIcon(usize);

/// On the amount counter's layer once its moneyctr art exists.
#[derive(Component)]
pub(crate) struct TradeArtLoaded;

/// The partner grid takes the own grid's cell art. Its cursor starts on the first cell, which
/// carries the focus tint also while the own offer has the keys.
const PARTNER_TINTED_SLOT: usize = 0;

/// Menu DAT shape lists and groups the trade pane loads itself, read from
/// the menu definitions `menu    trade` and `menu    moneyctr` in the
/// install's English menu DAT: the gil
/// field numctrl#0 with the counter's arrows. The cells, OK, Cancel and the
/// pointers come from [`menu_cell_art`], the coin from the Current Gil box.
const NUMCTRL: &str = "menu    numctrl ";
const GIL_ART: usize = 0;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum TradeRole {
    CellLabel(TradeFocus),
    RowName(usize),
    DetailName,
    DetailBody,
    /// The card's right-aligned last line, such as a fish's measurements.
    DetailFooter,
    Spinner(digit_spinner::SpinnerSlot),
    OwnName,
    PartnerName,
    PartnerGil,
    PartnerCount(usize),
    /// The stack count over a list row's icon.
    RowCount(usize),
    Count(StackCountPart),
}

#[derive(Component, Clone, Copy)]
pub(crate) struct TradeText(TradeRole);

#[derive(Component, Clone, Copy)]
pub(crate) struct TradeRowIcon(usize);

/// The item list's scrollbar track and thumb.
#[derive(Component)]
pub(crate) struct TradeScrollTrack;

#[derive(Component)]
pub(crate) struct TradeScrollThumb;

#[derive(Component)]
pub(crate) struct TradeDetailIcon;

/// The detail box's item card, hidden while the gil counter fills the box.
#[derive(Component)]
pub(crate) struct TradeDetailCard;

/// The Trade detail box's badge row.
#[derive(Component)]
pub(crate) struct TradeDetailBadges;

/// The count control's box over the Current Gil box, shown while a stack's
/// count is being set.
#[derive(Component)]
pub(crate) struct TradeQuantityBox;

#[derive(Component)]
pub(crate) struct TradeSpinnerRow;

/// The amount counter's layer, awaiting its moneyctr art.
#[derive(Component)]
pub(crate) struct TradeSpinnerArt;

/// The partner section of the player pane, hidden for NPC trades.
#[derive(Component)]
pub(crate) struct TradePartnerBox;

/// Partner cell `i` (item slot `i + 1`) and its icon.
#[derive(Component, Clone, Copy)]
pub(crate) struct TradePartnerIcon(usize);

/// A cell of the partner's offer.
#[derive(Component)]
struct TradePartnerCell(usize);

/// The list cursor's bar behind row `i`.
#[derive(Component, Clone, Copy)]
pub(crate) struct TradeRowBar(usize);

pub const TRADE_LIST_ROWS: usize = crate::hud::list_view::LIST_ROWS;

/// `menu    moneyctr` in the install's English menu DAT:
/// a 366x56 frame holding the rose field numctrl#0 and the arrows numctrl#2
/// left, #1 right, #3 down and #4 up, each at its button origin.
const MONEY_FRAME: Vec2 = Vec2::new(366.0, 56.0);
const MONEY_ART: [(usize, f32, f32); 5] = [
    (0, 34.0, 22.0),
    (2, 20.0, 22.0),
    (1, 137.0, 22.0),
    (3, 60.0, 41.0),
    (4, 60.0, 6.0),
];
/// Text origins measured on the reference: the digits end ~2 px inside the
/// field's right edge, `G` follows it, `0` the right arrow, and the cap
/// line sits under `G > 0`.
const MONEY_ALL: (f32, f32) = (2.0, 20.0);
const MONEY_DIGITS: (f32, f32, f32, f32) = (34.0, 20.0, 80.0, 16.0);
const MONEY_UNIT: (f32, f32) = (120.0, 20.0);
const MONEY_ZERO: (f32, f32) = (150.0, 20.0);
const MONEY_PLUS: (f32, f32) = (75.0, 2.0);
const MONEY_MINUS: (f32, f32) = (75.0, 40.0);
const MONEY_CAP: (f32, f32) = (128.0, 34.0);
/// The place being stepped: orange text, no cell fill.
const MONEY_ACTIVE: Color = Color::Srgba(bevy::color::palettes::css::DARK_ORANGE);
/// The active amount well's focus fill, a salmon red.
const COUNTER_WELL_FOCUS: Color = Color::Srgba(bevy::color::palettes::css::INDIAN_RED);
/// The spin arrows' pink.
const COUNTER_ARROW: Color = Color::Srgba(bevy::color::palettes::css::HOT_PINK);
/// Spin arrow box and glyph sizes, near the reference's triangle size.
const COUNTER_ARROW_BOX: f32 = 18.0;
const COUNTER_ARROW_GLYPH: f32 = 15.0;

pub(crate) fn spawn_trade_window(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    use crate::hud::chrome::{menu_frame, unfocused_menu_frame};
    use crate::hud::item_ui::transparent_placeholder;
    use crate::hud::list_view;
    let placeholder = transparent_placeholder(&mut images);

    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            TradePanel,
            // The reference draws no compass or clock while the trade window is open.
            crate::hud::item_screen::CoversCompassClock,
            exchange_panes::root_node(),
            GlobalZIndex(crate::hud::style::WINDOW_Z),
        ))
        .with_children(|root| {
            exchange_panes::spawn_upper(
                root,
                |left| {
                    left.spawn((TradeGridPane, exchange_panes::pane(menu_frame())))
                        .with_children(|grid| {
                            // The own name sits left of the gil field in the
                            // player pane; the NPC pane has none.
                            exchange_panes::spawn_gil_row(
                                grid,
                                |name| spawn_name(name, TradeRole::OwnName),
                                |gil| spawn_cell(gil, TradeFocus::Gil, None),
                            );
                            exchange_panes::spawn_grid(
                                grid,
                                |slots| {
                                    for slot in 0..TRADE_SLOTS {
                                        spawn_cell(
                                            slots,
                                            TradeFocus::Slot(slot),
                                            Some(placeholder.clone()),
                                        );
                                    }
                                },
                                |buttons| {
                                    spawn_cell(buttons, TradeFocus::Ok, None);
                                    spawn_cell(buttons, TradeFocus::Cancel, None);
                                },
                            );
                        });
                    // The reference draws the partner box as an unfocused
                    // window. It stays hidden in an NPC trade.
                    let (mut node, fill, border) =
                        exchange_panes::lower_pane(unfocused_menu_frame());
                    node.display = Display::None;
                    left.spawn((TradePartnerBox, node, fill, border))
                        .with_children(|lower| spawn_partner_box(lower, &placeholder));
                },
                |list| {
                    let pane = list.target_entity();
                    list.commands().entity(pane).insert(TradeListPane);
                    for i in 0..TRADE_LIST_ROWS {
                        list_view::spawn_compact_item_row(
                            list,
                            placeholder.clone(),
                            (),
                            TradeRowBar(i),
                            TradeRowIcon(i),
                            TradeText(TradeRole::RowCount(i)),
                            TradeText(TradeRole::RowName(i)),
                        );
                    }
                    // The bar shows only while the list outgrows its page.
                    let (pick, dock) = list_view::scrollbar_dock();
                    list.spawn((pick, dock)).with_children(|dock| {
                        list_view::spawn_scrollbar(dock, TradeScrollTrack, TradeScrollThumb);
                    });
                },
            );

            let quantity_box = |panel: &mut ChildSpawnerCommands| {
                exchange_panes::spawn_gil_cover(panel, TradeQuantityBox, |b| {
                    stack_count::spawn(b, |part| TradeText(TradeRole::Count(part)));
                });
            };
            let strip = exchange_panes::detail_strip(menu_frame());
            exchange_panes::spawn_under_with(root, strip, quantity_box, |d| {
                d.spawn((
                    TradeDetailCard,
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::FlexStart,
                        column_gap: pt(DETAIL_ICON_GAP_PX),
                        flex_grow: 1.0,
                        min_width: pt(0.0),
                        ..default()
                    },
                ))
                .with_children(|card| {
                    // The reference draws the plate with or without an item.
                    spawn_detail_icon(
                        card,
                        (
                            TradeDetailIcon,
                            KeptEmptyPlate(true),
                            ImageNode::new(placeholder.clone()),
                        ),
                    );
                    card.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.0,
                        flex_basis: pt(0.0),
                        min_width: pt(0.0),
                        ..default()
                    })
                    .with_children(|t| {
                        spawn_title_row(t, TitleInset::CARD, TradeDetailBadges, |title| {
                            title.spawn(detail_card_text(TradeText(TradeRole::DetailName)));
                        });
                        t.spawn((
                            detail_body_text(TradeText(TradeRole::DetailBody)),
                            TintedText::default(),
                        ));
                        t.spawn((
                            detail_card_text(TradeText(TradeRole::DetailFooter)),
                            TintedText::default(),
                            Node {
                                align_self: AlignSelf::End,
                                ..default()
                            },
                        ));
                    });
                });
                // The `menu    moneyctr` layout over the detail box's frame:
                // arrow art from load_trade_art, text here.
                d.spawn((
                    TradeSpinnerRow,
                    TradeSpinnerArt,
                    Node {
                        display: Display::None,
                        position_type: PositionType::Absolute,
                        // Inside the 1 px border; the def counts from its outer edge.
                        left: pt(-1.0),
                        top: pt(-1.0),
                        width: pt(MONEY_FRAME.x),
                        height: pt(MONEY_FRAME.y),
                        flex_direction: FlexDirection::Column,
                        ..default()
                    },
                ))
                .with_children(spawn_amount_marks);
            });
        });
}

/// One moneyctr text slot. Unlike the shared spinner style, the stepped
/// place is orange without a fill, edited places stay white, and `All` stays
/// white at the full cap; the cap line reads `/10 G`.
fn money_slot(spin: &DigitSpinner, slot: SpinnerSlot) -> (String, Color) {
    let (text, _, _) = digit_spinner::slot_style(spin, slot, SpinnerUnit::Gil);
    match slot {
        SpinnerSlot::Cap => (format!("{text}{}", SpinnerUnit::Gil.suffix()), theme::TEXT),
        SpinnerSlot::Cell(i) if digit_spinner::cell_is_active(spin, i) => (text, MONEY_ACTIVE),
        _ => (text, theme::TEXT),
    }
}

/// A trader's name in a grid pane's top row.
fn spawn_name(p: &mut ChildSpawnerCommands, role: TradeRole) {
    p.spawn((
        TradeText(role),
        Text::new(""),
        style::text_font(11.0),
        TextColor(theme::TEXT),
        TextLayout::no_wrap(),
    ));
}

/// The partner section: name and gil, then the partner's 2x4 cells. It has the own grid's
/// arrangement without the gil field art and the buttons.
fn spawn_partner_box(b: &mut ChildSpawnerCommands, placeholder: &Handle<Image>) {
    exchange_panes::spawn_gil_row(
        b,
        |name| spawn_name(name, TradeRole::PartnerName),
        |gil| {
            gil.spawn(exchange_panes::gil_amount_node())
                .with_children(|amount| {
                    amount.spawn((
                        TradeText(TradeRole::PartnerGil),
                        Text::new(""),
                        style::text_font(12.0),
                        TextColor(theme::TEXT),
                        TextLayout::no_wrap(),
                    ));
                });
        },
    );
    exchange_panes::spawn_grid(
        b,
        |slots| {
            for i in 0..TRADE_SLOTS {
                menu_cell_art::spawn_menu_cell(
                    slots,
                    (),
                    MenuCellArt::Slot,
                    exchange_panes::cell_node(),
                    |c| {
                        c.spawn((
                            TradePartnerIcon(i),
                            Node {
                                position_type: PositionType::Absolute,
                                width: pt(CELL_PX - 4.0),
                                height: pt(CELL_PX - 4.0),
                                ..default()
                            },
                            ImageNode::new(placeholder.clone()),
                        ));
                        c.spawn((
                            TradeText(TradeRole::PartnerCount(i)),
                            Text::new(""),
                            style::text_font(12.0),
                            TextColor(theme::TEXT),
                            count_node(),
                        ));
                    },
                )
                .insert((TradePartnerCell(i), MenuCellFocus(i == PARTNER_TINTED_SLOT)));
            }
        },
        |_| {},
    );
}

/// The name colour: orange while that player's OK lock holds (a/16, b/16).
fn name_color(locked: bool) -> Color {
    if locked {
        LOCKED_NAME_TINT
    } else {
        theme::TEXT
    }
}

/// A trade player's name: own from the session, partner from entities.
fn player_name(snap: &SceneSnapshot, id: Option<u32>) -> String {
    let name = match id {
        None => snap.char_name.clone(),
        Some(id) => snap
            .entities
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.name.clone()),
    };
    name.unwrap_or_default()
}

/// A cell of the own grid pane: a slot, a button or the gil field.
fn spawn_cell(p: &mut ChildSpawnerCommands, focus: TradeFocus, icon: Option<Handle<Image>>) {
    let node = match focus {
        TradeFocus::Gil => exchange_panes::gil_amount_node(),
        TradeFocus::Slot(_) => exchange_panes::cell_node(),
        TradeFocus::Ok | TradeFocus::Cancel => exchange_panes::button_node(),
    };
    let art = match focus {
        TradeFocus::Slot(_) => MenuCellArt::Slot,
        TradeFocus::Ok => MenuCellArt::Ok,
        TradeFocus::Cancel => MenuCellArt::Cancel,
        TradeFocus::Gil => MenuCellArt::GilField,
    };
    let marker = (
        TradeCell { focus },
        bevy::picking::hover::Hovered::default(),
    );
    menu_cell_art::spawn_menu_cell(p, marker, art, node, |c| {
        if let (Some(handle), TradeFocus::Slot(slot)) = (icon, focus) {
            c.spawn((
                TradeCellIcon(slot),
                Node {
                    position_type: PositionType::Absolute,
                    width: pt(CELL_PX - 4.0),
                    height: pt(CELL_PX - 4.0),
                    ..default()
                },
                ImageNode::new(handle),
            ));
        }
        // The reference's OK/Cancel buttons carry small captions.
        let size = match focus {
            TradeFocus::Ok | TradeFocus::Cancel => 10.0,
            _ => 12.0,
        };
        let mut label = c.spawn((
            TradeText(TradeRole::CellLabel(focus)),
            Text::new(""),
            style::text_font(size),
            TextColor(theme::TEXT),
        ));
        if matches!(focus, TradeFocus::Slot(_)) {
            label.insert(count_node());
        }
    });
}

/// An item count sits in the cell's lower right corner, over the art's edge.
fn count_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        right: pt(-1.0),
        bottom: pt(-3.0),
        ..default()
    }
}

/// Root of the owned counter chrome under [`TradeSpinnerArt`].
#[derive(Component)]
pub(crate) struct TradeCounterOwned;

/// One comparison sprite group under [`TradeSpinnerArt`].
#[derive(Component)]
pub(crate) struct TradeCounterDat;

/// One owned spin arrow of the amount counter.
#[derive(Component)]
pub(crate) struct TradeCounterArrow;

/// Owned counter chrome in the moneyctr layout: a focus-filled digit well and
/// four spin arrows, placed from the same button origins as the reference groups (unverified lead).
const COUNTER_ARROWS: [(&str, f32, f32); 4] = [
    ("\u{25c4}", 20.0, 22.0),
    ("\u{25ba}", 137.0, 22.0),
    ("\u{25bc}", 60.0, 41.0),
    ("\u{25b2}", 60.0, 6.0),
];

fn spawn_owned_counter(layer: &mut ChildSpawnerCommands) {
    let at = |x: f32, y: f32| Node {
        position_type: PositionType::Absolute,
        left: style::Length::points(x).val(),
        top: style::Length::points(y).val(),
        ..default()
    };
    layer
        .spawn((
            TradeCounterOwned,
            Pickable::IGNORE,
            // Behind the digit cells and labels spawned earlier in the same layer.
            ZIndex(-1),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
        ))
        .with_children(|owned| {
            let (x, y, w, h) = MONEY_DIGITS;
            owned.spawn((
                Node {
                    width: style::Length::points(w + 4.0).val(),
                    height: style::Length::points(h + 4.0).val(),
                    ..at(x - 2.0, y - 2.0)
                },
                BackgroundColor(COUNTER_WELL_FOCUS),
            ));
            for (glyph, x, y) in COUNTER_ARROWS {
                owned
                    .spawn((
                        TradeCounterArrow,
                        Node {
                            width: style::Length::points(COUNTER_ARROW_BOX).val(),
                            height: style::Length::points(COUNTER_ARROW_BOX).val(),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            ..at(
                                x - (COUNTER_ARROW_BOX - 12.0) / 2.0,
                                y - (COUNTER_ARROW_BOX - 12.0) / 2.0,
                            )
                        },
                    ))
                    .with_children(|arrow| {
                        arrow.spawn((
                            Text::new(glyph),
                            style::text_font(COUNTER_ARROW_GLYPH),
                            TextColor(COUNTER_ARROW),
                        ));
                    });
            }
        });
}

/// The comparison provider's inputs, all absent when only owned art runs.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct CounterDatResources<'w> {
    atlas: Option<ResMut<'w, kuluu_render_ui::ui_element_atlas::UiElementAtlas>>,
    dat_root: Option<Res<'w, kuluu_render_ui::ui_element_atlas::UiElementDatRoot>>,
    images: Option<ResMut<'w, Assets<Image>>>,
    additive: Option<ResMut<'w, Assets<kuluu_render_ui::ui_element_atlas::UiAdditiveMaterial>>>,
}

/// Draws the amount counter's chrome for the selected art provider: owned
/// shapes by default, the menu DAT's moneyctr sprites for the comparison.
/// Changing the selection removes the other provider's entities.
pub(crate) fn load_trade_art(
    mut commands: Commands,
    selection: Option<Res<crate::hud::HudCursorArt>>,
    art: CounterDatResources,
    spinner_art: Query<(Entity, Has<TradeArtLoaded>, Option<&Children>), With<TradeSpinnerArt>>,
    owned: Query<(), With<TradeCounterOwned>>,
    dat_groups: Query<(), With<TradeCounterDat>>,
) {
    let comparison =
        selection.as_deref().copied().unwrap_or_default() == crate::hud::HudCursorArt::ClientDat;
    let CounterDatResources {
        atlas,
        dat_root,
        images,
        mut additive,
    } = art;
    let mut dat = match (atlas, dat_root, images) {
        (Some(atlas), Some(root), Some(images)) if root.0.is_some() => Some((atlas, root, images)),
        _ => None,
    };
    for (layer, loaded, children) in &spinner_art {
        let has = |q: &dyn Fn(Entity) -> bool| children.is_some_and(|c| c.iter().any(q));
        if !comparison {
            if loaded {
                for child in children.into_iter().flat_map(|c| c.iter()) {
                    if dat_groups.contains(child) {
                        commands.entity(child).despawn();
                    }
                }
                commands.entity(layer).remove::<TradeArtLoaded>();
            }
            if !has(&|c| owned.contains(c)) {
                commands.entity(layer).with_children(spawn_owned_counter);
            }
            continue;
        }
        for child in children.into_iter().flat_map(|c| c.iter()) {
            if owned.contains(child) {
                commands.entity(child).despawn();
            }
        }
        if loaded {
            continue;
        }
        let Some((atlas, dat_root, images)) = dat.as_mut() else {
            continue;
        };
        let art: Option<Vec<_>> = MONEY_ART
            .iter()
            .map(|&(group, x, y)| {
                let mut quads = atlas.ensure_element(NUMCTRL, group, dat_root, images)?;
                if group == GIL_ART {
                    menu_cell_art::tint(&mut quads, menu_cell_art::FOCUS_TINT);
                }
                Some((
                    kuluu_render_ui::ui_element_atlas::merge_flush_quads(quads, images),
                    x,
                    y,
                ))
            })
            .collect();
        let Some(art) = art else {
            continue;
        };
        commands
            .entity(layer)
            .insert(TradeArtLoaded)
            .with_children(|layer| {
                for (quads, x, y) in art {
                    layer
                        .spawn((
                            TradeCounterDat,
                            Node {
                                position_type: PositionType::Absolute,
                                left: pt(x),
                                top: pt(y),
                                ..default()
                            },
                        ))
                        .with_children(|at| {
                            kuluu_render_ui::ui_element_atlas::spawn_element_quads(
                                at,
                                quads,
                                additive.as_deref_mut(),
                            )
                        });
                }
            });
    }
}

/// The pointer on a cell: the hand beside the gil field, the frame on a
/// slot or button, and none while the item list or the amount counter has
/// the cursor or the pane is closed.
fn cell_cursor(trade: &TradeState, focus: TradeFocus) -> MenuCellCursor {
    if !trade.open || !trade.cursor_shown() || focus != trade.focus {
        MenuCellCursor::Hidden
    } else if focus == TradeFocus::Gil {
        MenuCellCursor::Side
    } else {
        MenuCellCursor::Framed
    }
}

/// The help line while the pane is open.
pub fn help_hint(trade: &TradeState) -> &'static str {
    if trade.quantity.is_some() {
        TRADE_QUANTITY_HINT
    } else if trade.selector.is_some() {
        "Specify the price."
    } else if trade.picker.is_some() {
        crate::hud::item_ui::NO_ITEM_PROMPT
    } else {
        ""
    }
}

/// The item the detail box describes: the list's highlighted row, else the
/// focused grid slot's item.
fn detail_item(trade: &TradeState, rows: &[TradeItemRow]) -> Option<u16> {
    match trade.picker {
        Some(i) => rows.get(i).map(|r| r.item_no),
        None => match trade.focus {
            TradeFocus::Slot(i) => trade.slots[i].map(|s| s.item_no),
            _ => None,
        },
    }
}

fn detail_slot(trade: &TradeState, rows: &[TradeItemRow]) -> Option<(u8, u8)> {
    let slot = match trade.picker {
        Some(i) => rows.get(i).map(|r| r.inv_slot),
        None => match trade.focus {
            TradeFocus::Slot(i) => trade.slots[i].map(|s| s.inv_slot),
            _ => None,
        },
    };
    slot.map(|inv_slot| (ffxi_proto::map::container::LOC_INVENTORY, inv_slot))
}

/// The window without input draws the translucent body: the Items list while
/// the trade window has input, and the trade window while the list does
/// (docs/scorecard-unverified-rows-implement-084c-w540-20261225.json).
fn update_trade_pane_input(
    trade: Res<TradeState>,
    mut panes: Query<
        (&mut PanelChrome, Has<TradeListPane>),
        Or<(With<TradeGridPane>, With<TradeListPane>)>,
    >,
) {
    let list_has_input = trade.picker.is_some();
    for (mut chrome, is_list) in &mut panes {
        let has_input = is_list == list_has_input && (is_list || !trade.in_partner);
        crate::hud::chrome::set_menu_input(&mut chrome, has_input);
    }
}

/// The focused art stays on the cell of the partner's cursor. The pointer is there while the
/// partner's offer has the keys.
fn update_partner_cells(
    trade: Res<TradeState>,
    mut cells: Query<(&TradePartnerCell, &mut MenuCellFocus, &mut MenuCellCursor)>,
) {
    for (cell, mut focus, mut cursor) in &mut cells {
        let on_cell = cell.0 == trade.partner_cell;
        focus.set_if_neq(MenuCellFocus(on_cell));
        cursor.set_if_neq(if on_cell && trade.open && trade.in_partner {
            MenuCellCursor::Framed
        } else {
            MenuCellCursor::Hidden
        });
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn update_trade_window(
    state: Res<SceneState>,
    trade: Res<TradeState>,
    dat_root: Res<crate::hud::item_dat_root::ItemDatRoot>,
    mut icon_cache: ResMut<crate::hud::item_dat_root::ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<TradePanel>>,
        Query<&mut Node, With<TradeDetailCard>>,
        Query<&mut Node, With<TradeSpinnerRow>>,
        Query<&mut Node, With<TradePartnerBox>>,
        Query<&mut Node, With<TradeQuantityBox>>,
        Query<(&TradeText, &mut Node)>,
    )>,
    mut cell_q: Query<
        (
            &TradeCell,
            &mut MenuCellFocus,
            &mut MenuCellCursor,
            Has<MenuCellArtLoaded>,
        ),
        Without<TradeText>,
    >,
    mut text_q: Query<(
        &TradeText,
        &mut Text,
        Option<&mut TintedText>,
        &mut TextColor,
        Option<&mut BackgroundColor>,
    )>,
    mut icons: ParamSet<(
        Query<(&TradeCellIcon, &mut ImageNode)>,
        Query<(&TradeRowIcon, &mut ImageNode)>,
        Query<&mut ImageNode, With<TradeDetailIcon>>,
        Query<(&TradePartnerIcon, &mut ImageNode)>,
    )>,
    mut bars: Query<(&TradeRowBar, &mut Visibility)>,
    mut badges_q: Query<&mut DetailBadges, With<TradeDetailBadges>>,
) {
    use crate::hud::item_ui::set_icon;
    let want_display = if trade.open {
        Display::Flex
    } else {
        Display::None
    };
    if let Ok(mut panel) = nodes.p0().single_mut() {
        if panel.display != want_display {
            panel.display = want_display;
        }
    }
    if !trade.open {
        // The shared pointer follows any cell that still asks for it.
        for (.., mut cursor, _) in cell_q.iter_mut() {
            if *cursor != MenuCellCursor::Hidden {
                *cursor = MenuCellCursor::Hidden;
            }
        }
        return;
    }
    // The gil counter takes the detail box while a gil amount is being sized.
    let spinning = trade.selector.is_some();
    let show = |on: bool| if on { Display::Flex } else { Display::None };
    if let Ok(mut card) = nodes.p1().single_mut() {
        if card.display != show(!spinning) {
            card.display = show(!spinning);
        }
    }
    if let Ok(mut row) = nodes.p2().single_mut() {
        if row.display != show(spinning) {
            row.display = show(spinning);
        }
    }
    if let Ok(mut partner) = nodes.p3().single_mut() {
        if partner.display != show(trade.player) {
            partner.display = show(trade.player);
        }
    }

    if let Ok(mut boxed) = nodes.p4().single_mut() {
        let want = show(trade.quantity.is_some());
        if boxed.display != want {
            boxed.display = want;
        }
    }

    for (cell, mut cell_focus, mut cursor, _) in cell_q.iter_mut() {
        let tinted = trade.shows_focused_art(cell.focus);
        if cell_focus.0 != tinted {
            cell_focus.0 = tinted;
        }
        let want_cursor = cell_cursor(&trade, cell.focus);
        if *cursor != want_cursor {
            *cursor = want_cursor;
        }
    }

    let snap: &SceneSnapshot = &state.snapshot;
    let theirs = &snap.player_trade.theirs;
    // Retail art carries the OK/Cancel captions (unverified here).
    let art_ready = |focus: TradeFocus| {
        cell_q
            .iter()
            .any(|(cell, .., art)| art && cell.focus == focus)
    };
    let (ok_art, cancel_art) = (art_ready(TradeFocus::Ok), art_ready(TradeFocus::Cancel));
    let rows = trade_item_rows(snap);
    let start = trade.list.start;
    let table = icon_cache.table(&dat_root);
    let name_of = |item_no: u16| {
        crate::hud::bazaar_view::item_name(
            item_no,
            table
                .as_ref()
                .and_then(|t| crate::hud::item_detail::lookup_static(t, item_no))
                .map(|s| s.name),
        )
    };
    let (shown, shown_slot) = if trade.in_partner {
        let item = theirs[trade.partner_cell + 1];
        ((item.count > 0).then_some(item.item_no), None)
    } else {
        (detail_item(&trade, &rows), detail_slot(&trade, &rows))
    };
    let (detail_name, mut detail_rows, footer_row) = match shown {
        Some(_) => {
            let (name, card, _) = crate::hud::item_ui::focus_card(
                shown,
                crate::hud::item_ui::ItemInstance::from_slot(shown_slot),
                snap,
                &dat_root,
                &mut icon_cache,
            );
            (name, card.rows, card.footer)
        }
        None => (String::new(), Vec::new(), None),
    };
    let detail_footer = footer_row
        .filter(|&row| row < detail_rows.len())
        .map(|row| detail_rows.remove(row))
        .unwrap_or_default();
    // Worn items cannot be placed, so only a list row can be one.
    let shown_worn = trade
        .picker
        .and_then(|i| rows.get(i))
        .and_then(|row| {
            snap.inventory_main()
                .iter()
                .find(|it| it.index == row.inv_slot)
        })
        .is_some_and(|it| crate::hud::item_ui::is_equipped(it, snap));
    let badge_input = crate::hud::item_ui::with_slot(
        crate::hud::item_ui::badge_input(shown, &dat_root, &mut icon_cache),
        shown_slot,
        snap,
    );
    for mut badges in &mut badges_q {
        if badges.input != badge_input {
            badges.input = badge_input;
        }
    }

    for (bar, mut visibility) in bars.iter_mut() {
        let on_cursor = trade.picker == Some(start + bar.0) && start + bar.0 < rows.len();
        let want = if crate::hud::list_view::row_lit(on_cursor, trade.quantity.is_some()) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }

    for (tag, mut text, mut ti, mut color, background) in text_q.iter_mut() {
        let (want, want_color) = match tag.0 {
            TradeRole::CellLabel(TradeFocus::Gil) => (trade.gil.to_string(), theme::TEXT),
            TradeRole::CellLabel(TradeFocus::Ok) if ok_art => (String::new(), theme::TEXT),
            TradeRole::CellLabel(TradeFocus::Ok) => ("OK".to_string(), theme::TEXT),
            TradeRole::CellLabel(TradeFocus::Cancel) if cancel_art => (String::new(), theme::TEXT),
            TradeRole::CellLabel(TradeFocus::Cancel) => ("Cancel".to_string(), theme::TEXT),
            TradeRole::CellLabel(TradeFocus::Slot(i)) => match trade.slots[i] {
                Some(item) => (cell_count(item.item_no, item.count.into()), theme::TEXT),
                None => (String::new(), theme::TEXT),
            },
            TradeRole::RowName(i) => match rows.get(start + i) {
                Some(item) => {
                    let color = if is_placed(&trade, item.inv_slot) {
                        theme::TRADE_PLACED_NAME
                    } else if !item.selectable {
                        theme::MUTED
                    } else {
                        // The cursor row keeps its colour over the bar.
                        theme::LIST_TEXT
                    };
                    (name_of(item.item_no), color)
                }
                None => (String::new(), theme::TEXT),
            },
            TradeRole::OwnName if trade.player => (
                pane_name(&player_name(snap, None)),
                name_color(trade.self_locked),
            ),
            TradeRole::OwnName => (String::new(), theme::TEXT),
            TradeRole::PartnerName => (
                player_name(snap, Some(trade.target_id)),
                name_color(snap.player_trade.their_lock),
            ),
            TradeRole::PartnerGil => (theirs[0].count.to_string(), theme::TEXT),
            TradeRole::PartnerCount(i) => {
                let slot = &theirs[i + 1];
                (cell_count(slot.item_no, slot.count), theme::TEXT)
            }
            TradeRole::RowCount(i) => match rows.get(start + i) {
                Some(item) => (cell_count(item.item_no, item.quantity), theme::TEXT),
                None => (String::new(), theme::TEXT),
            },
            TradeRole::DetailName => (
                detail_name.clone(),
                crate::hud::item_ui::item_name_color(shown_worn, false, false, theme::LIST_TEXT),
            ),
            TradeRole::DetailBody => (detail_rows.join("\n"), theme::LIST_TEXT),
            TradeRole::DetailFooter => (detail_footer.clone(), theme::LIST_TEXT),
            TradeRole::Count(part) => {
                let (label, tint, fill) = stack_count::part_style(trade.quantity.as_ref(), part);
                if let Some(mut background) = background {
                    background.0 = fill;
                }
                (label, tint)
            }
            TradeRole::Spinner(slot) => match trade.selector.as_ref() {
                Some(spin) => money_slot(spin, slot),
                None => (String::new(), theme::TEXT),
            },
        };
        write_game_text(&mut text, ti.as_mut(), want);
        if color.0 != want_color {
            color.0 = want_color;
        }
    }

    // The count takes no room over an icon that shows none.
    for (tag, mut node) in &mut nodes.p5() {
        let TradeRole::RowCount(i) = tag.0 else {
            continue;
        };
        let counted = rows
            .get(start + i)
            .is_some_and(|item| !cell_count(item.item_no, item.quantity).is_empty());
        let want = show(counted);
        if node.display != want {
            node.display = want;
        }
    }

    for (icon, mut image) in icons.p0().iter_mut() {
        let handle =
            trade.slots[icon.0].and_then(|s| icon_cache.ensure(s.item_no, &dat_root, &mut images));
        set_icon(&mut image, handle);
    }
    for (icon, mut image) in icons.p1().iter_mut() {
        let handle = rows
            .get(start + icon.0)
            .and_then(|r| icon_cache.ensure(r.item_no, &dat_root, &mut images));
        set_icon(&mut image, handle);
    }
    if let Ok(mut image) = icons.p2().single_mut() {
        let handle = shown.and_then(|item_no| icon_cache.ensure(item_no, &dat_root, &mut images));
        set_icon(&mut image, handle);
    }
    for (icon, mut image) in icons.p3().iter_mut() {
        let slot = theirs[icon.0 + 1];
        let handle = (trade.player && slot.count > 0)
            .then(|| icon_cache.ensure(slot.item_no, &dat_root, &mut images))
            .flatten();
        set_icon(&mut image, handle);
    }
}

/// Pages the item picker while its scroll grip is held.
fn drag_trade_grip(
    state: Res<SceneState>,
    mut trade: ResMut<TradeState>,
    mut drag: ResMut<crate::hud::list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<TradeScrollThumb>>,
) {
    let (Some(cursor), Ok(thumb)) = (trade.picker, thumbs.single()) else {
        return;
    };
    let total = trade_item_rows(&state.snapshot).len();
    let start = trade.list.start;
    let page = crate::hud::list_view::LIST_ROWS;
    if let Some((start, cursor)) = drag.page_for(thumb, start, cursor, total, page) {
        trade.list.start = start;
        trade.picker = Some(cursor);
    }
}

/// The item list's scrollbar, in its own system so its `&mut Node` queries stay
/// disjoint from the window's.
pub(crate) fn update_trade_scrollbar(
    state: Res<SceneState>,
    trade: Res<TradeState>,
    mut track_q: Query<&mut Node, (With<TradeScrollTrack>, Without<TradeScrollThumb>)>,
    mut thumb_q: Query<&mut Node, (With<TradeScrollThumb>, Without<TradeScrollTrack>)>,
) {
    let total = trade_item_rows(&state.snapshot).len();
    let start = trade.list.start;
    if let (Ok(mut track), Ok(mut thumb)) = (track_q.single_mut(), thumb_q.single_mut()) {
        crate::hud::list_view::apply_scrollbar(&mut track, &mut thumb, start, total);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_moves_the_translucent_body_between_the_trade_and_item_panes() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<TradeState>();
        world.run_system_once(spawn_trade_window).unwrap();
        world.flush();
        // (grid translucent, list translucent)
        let translucent = |world: &mut World| {
            world.run_system_once(update_trade_pane_input).unwrap();
            let body = |chrome: &PanelChrome| format!("{chrome:?}").contains("MenuUnfocused");
            let grid = world
                .query_filtered::<&PanelChrome, With<TradeGridPane>>()
                .single(world)
                .map(body)
                .unwrap();
            let list = world
                .query_filtered::<&PanelChrome, With<TradeListPane>>()
                .single(world)
                .map(body)
                .unwrap();
            (grid, list)
        };
        assert_eq!(translucent(&mut world), (false, true));
        world.resource_mut::<TradeState>().picker = Some(0);
        assert_eq!(translucent(&mut world), (true, false));
        world.resource_mut::<TradeState>().picker = None;
        assert_eq!(translucent(&mut world), (false, true));
    }

    #[test]
    fn trade_item_rows_take_the_item_list_text_style() {
        use crate::hud::typography::ProportionalFace;
        use bevy::ecs::system::RunSystemOnce;
        use bevy::text::LetterSpacing;

        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        world.run_system_once(spawn_trade_window).unwrap();
        world.flush();
        let mut names =
            world.query::<(&TradeText, Has<ProportionalFace>, Option<&LetterSpacing>)>();
        let mut rows = 0;
        for (tag, proportional, spacing) in names.iter(&world) {
            if !matches!(tag.0, TradeRole::RowName(_)) {
                continue;
            }
            rows += 1;
            assert!(proportional);
            assert_eq!(
                spacing,
                Some(&LetterSpacing::Px(style::text_size::ITEM_TRACKING_PX))
            );
        }
        assert_eq!(rows, TRADE_LIST_ROWS);
    }

    /// Gated on an identified retail-2026 install (self-skips): the trade pane's menu DAT
    /// groups resolve with the sizes the menu definition places them at.
    #[test]
    fn real_dat_trade_art_resolves() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dat_root =
            kuluu_render_ui::ui_element_atlas::UiElementDatRoot(Some(std::sync::Arc::new(root)));
        let mut atlas = kuluu_render_ui::ui_element_atlas::UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let mut quads = |list, index| {
            atlas
                .ensure_element(list, index, &dat_root, &mut images)
                .unwrap_or_else(|| panic!("{list}#{index} resolves"))
        };
        // The cell, OK and Cancel groups that `menu_cell_art` loads, and
        // the coin the Current Gil box loads.
        const KEYTOPS: &str = "menu    keytops3";
        const COIN_ART: usize = 174;
        let (cell_art, ok_art, cancel_art) = (51, (53, 54), 56);
        let cell = quads(KEYTOPS, cell_art);
        assert_eq!(cell.len(), 1);
        assert_eq!(cell[0].rect.size(), Vec2::splat(32.0));
        // Shadow, face, mark, then the caption glyphs.
        assert_eq!(quads(KEYTOPS, ok_art.0).len(), 5);
        assert_eq!(quads(KEYTOPS, ok_art.1).len(), 5);
        let cancel = quads(KEYTOPS, cancel_art);
        assert_eq!(cancel.len(), 9);
        // Blend bytes `01 00 02 01` add over the frame; the drop shadow
        // (`01 00 01 01`) and the coin (blending off) do not.
        assert!(cell[0].additive());
        assert!(!cancel[0].additive() && cancel[1..].iter().all(|q| q.additive()));
        let gil = quads(NUMCTRL, GIL_ART);
        assert_eq!(gil.len(), 8);
        assert!(gil.iter().all(|q| q.additive()));
        let coin = quads(KEYTOPS, COIN_ART);
        assert_eq!(coin.len(), 1);
        assert!(!coin[0].additive());
        // The eight pieces become one bar, so no rounding seam can open.
        let bar = kuluu_render_ui::ui_element_atlas::merge_flush_quads(gil, &mut images);
        assert_eq!(bar.len(), 1);
        assert_eq!(bar[0].rect, Rect::new(-2.0, -2.0, 82.0, 14.0));
    }

    /// The trade window takes the compass and clock's place, and gives it back on close.
    #[test]
    fn the_trade_window_hides_the_compass_and_clock() {
        use crate::hud::item_screen::{yield_compass_and_clock, CompassClockCluster};
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .insert_resource(kuluu_render_ui::input_mode::InputMode::World)
            .add_systems(Startup, spawn_trade_window)
            .add_systems(Update, yield_compass_and_clock);
        let cluster = app
            .world_mut()
            .spawn((CompassClockCluster, Node::default()))
            .id();
        let display = |app: &App| app.world().get::<Node>(cluster).unwrap().display;
        app.update();
        let panel = app
            .world_mut()
            .query_filtered::<Entity, With<TradePanel>>()
            .single(app.world())
            .unwrap();
        app.world_mut().get_mut::<Node>(panel).unwrap().display = Display::Flex;
        app.update();
        assert_eq!(display(&app), Display::None);
        app.world_mut().get_mut::<Node>(panel).unwrap().display = Display::None;
        app.update();
        assert_eq!(display(&app), Display::Flex);
    }

    #[test]
    fn stacking_items_count_from_one() {
        const HARE_MEAT: u16 = 4358;
        const ONION_SWORD: u16 = 16534;
        assert_eq!(cell_count(HARE_MEAT, 1), "1");
        assert_eq!(cell_count(HARE_MEAT, 12), "12");
        assert_eq!(cell_count(ONION_SWORD, 1), "");
        assert_eq!(cell_count(0, 0), "");
    }

    /// Partner cells ask for the shared cell art; only the first carries the
    /// focus tint, and none takes the pointer.
    #[test]
    fn only_the_first_partner_cell_is_tinted() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_trade_window);
        app.update();
        let world = app.world_mut();
        let mut q = world.query_filtered::<(&MenuCellFocus, &MenuCellCursor), Without<TradeCell>>();
        let partner: Vec<_> = q.iter(world).collect();
        assert_eq!(partner.len(), TRADE_SLOTS);
        assert_eq!(partner.iter().filter(|(focus, _)| focus.0).count(), 1);
        assert!(partner[PARTNER_TINTED_SLOT].0 .0);
        assert!(partner
            .iter()
            .all(|(_, cursor)| **cursor == MenuCellCursor::Hidden));
    }

    #[test]
    fn every_grid_cell_is_the_shared_cell() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_trade_window);
        app.update();
        let world = app.world_mut();
        let mut own = world.query_filtered::<(), With<TradeCell>>();
        let own = own.iter(world).count();
        let mut shared = world.query_filtered::<(), With<crate::hud::menu_cell_art::BareCell>>();
        assert_eq!(shared.iter(world).count(), own + TRADE_SLOTS);
    }

    #[test]
    fn real_dat_pointer_groups_resolve() {
        use crate::hud::list_view::{POINTER_FRAMES, POINTER_SIDE};
        use crate::hud::menu_cell_art::POINTER_FRAMED;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dat_root =
            kuluu_render_ui::ui_element_atlas::UiElementDatRoot(Some(std::sync::Arc::new(root)));
        let mut atlas = kuluu_render_ui::ui_element_atlas::UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        for i in 0..POINTER_FRAMES {
            let framed = atlas
                .ensure_element(POINTER_FRAMED, i, &dat_root, &mut images)
                .expect("anc_equi group");
            // Four frame corners, then the turned arrow.
            assert_eq!(framed.len(), 5);
            assert!(framed[..4].iter().all(|q| q.rotation == Rot2::IDENTITY));
            assert_ne!(framed[4].rotation, Rot2::IDENTITY);
            let side = atlas
                .ensure_element(POINTER_SIDE, i, &dat_root, &mut images)
                .expect("anc_s group");
            assert_eq!(side[0].rect, Rect::new(-32.0, -2.0, 0.0, 18.0));
        }
    }

    #[test]
    fn real_dat_money_counter_art_resolves() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dat_root =
            kuluu_render_ui::ui_element_atlas::UiElementDatRoot(Some(std::sync::Arc::new(root)));
        let mut atlas = kuluu_render_ui::ui_element_atlas::UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let mut group = |g| {
            atlas
                .ensure_element(NUMCTRL, g, &dat_root, &mut images)
                .expect("numctrl group")
        };
        // Left and right arrows stand upright; down and up are turned.
        for g in [2, 1] {
            let arrow = group(g);
            assert_eq!(arrow[0].rect, Rect::new(0.0, 0.0, 10.0, 12.0));
            assert_eq!(arrow[0].rotation, Rot2::IDENTITY);
        }
        for g in [3, 4] {
            assert_ne!(group(g)[0].rotation, Rot2::IDENTITY);
        }
    }

    #[test]
    fn money_counter_marks_the_stepped_place_orange() {
        // Observed: `10` of a 10 gil cap, ones place stepped after editing tens.
        let mut spin = DigitSpinner::new(10);
        spin.left();
        spin.up();
        spin.right();
        let cells: Vec<_> = digit_spinner::cells()
            .map(|s| money_slot(&spin, s))
            .filter(|(t, _)| !t.is_empty())
            .collect();
        assert_eq!(
            cells,
            [
                ("1".to_string(), theme::TEXT),
                ("0".to_string(), MONEY_ACTIVE)
            ]
        );
        assert_eq!(money_slot(&spin, SpinnerSlot::Cap).0, "/10 G");
        assert!(spin.is_all());
        assert_eq!(money_slot(&spin, SpinnerSlot::All).1, theme::TEXT);
    }

    fn counter_world(selection: crate::hud::HudCursorArt) -> (World, Entity) {
        let mut world = World::new();
        world.insert_resource(selection);
        let layer = world.spawn(TradeSpinnerArt).id();
        (world, layer)
    }

    fn counter_children(world: &mut World) -> (usize, usize) {
        (
            world.query::<&TradeCounterOwned>().iter(world).count(),
            world.query::<&TradeCounterDat>().iter(world).count(),
        )
    }

    #[test]
    fn owned_counter_draws_well_and_arrows_without_a_coin_or_atlas() {
        use bevy::ecs::system::RunSystemOnce;
        // No atlas, DAT root or image resources exist: Owned must not need them.
        let (mut world, layer) = counter_world(crate::hud::HudCursorArt::Owned);
        world.run_system_once(load_trade_art).unwrap();
        world.run_system_once(load_trade_art).unwrap();
        assert_eq!(counter_children(&mut world), (1, 0));
        assert!(world.get::<TradeArtLoaded>(layer).is_none());
        assert_eq!(
            world
                .query::<&crate::hud::gil_panel::GilCoin>()
                .iter(&world)
                .count(),
            0
        );
        let arrows = world.query::<&TradeCounterArrow>().iter(&world).count();
        assert_eq!(arrows, 4);
        assert_eq!(world.query::<&ImageNode>().iter(&world).count(), 0);
    }

    #[test]
    fn counter_arrows_follow_the_existing_spinner_input() {
        let mut spin = DigitSpinner::new(1000);
        spin.left();
        spin.up();
        let stepped = spin.value;
        assert!(stepped > 0 && stepped <= 1000);
        spin.down();
        assert!(spin.value < stepped);
        assert_eq!(money_slot(&spin, SpinnerSlot::Cap).0, "/1,000 G");
    }

    #[test]
    fn swapping_the_provider_tears_down_the_other_providers_entities() {
        use bevy::ecs::system::RunSystemOnce;
        let (mut world, layer) = counter_world(crate::hud::HudCursorArt::Owned);
        world.run_system_once(load_trade_art).unwrap();
        world.insert_resource(crate::hud::HudCursorArt::ClientDat);
        world.run_system_once(load_trade_art).unwrap();
        assert_eq!(counter_children(&mut world), (0, 0));
        // A comparison group that already loaded is removed when Owned returns.
        world.spawn((TradeCounterDat, ChildOf(layer)));
        world.entity_mut(layer).insert(TradeArtLoaded);
        world.insert_resource(crate::hud::HudCursorArt::Owned);
        world.run_system_once(load_trade_art).unwrap();
        assert_eq!(counter_children(&mut world), (1, 0));
        assert!(world.get::<TradeArtLoaded>(layer).is_none());
    }

    #[test]
    fn the_pointer_kind_follows_focus_and_yields_to_the_list() {
        let mut trade = TradeState::open(1);
        trade.focus = TradeFocus::Slot(0);
        assert_eq!(
            cell_cursor(&trade, TradeFocus::Slot(0)),
            MenuCellCursor::Framed
        );
        assert_eq!(cell_cursor(&trade, TradeFocus::Gil), MenuCellCursor::Hidden);

        trade.focus = TradeFocus::Gil;
        assert_eq!(cell_cursor(&trade, TradeFocus::Gil), MenuCellCursor::Side);

        trade.picker = Some(0);
        assert_eq!(
            cell_cursor(&trade, TradeFocus::Gil),
            MenuCellCursor::Hidden,
            "the item list owns the cursor"
        );
        trade.picker = None;
        trade.open = false;
        assert_eq!(cell_cursor(&trade, TradeFocus::Gil), MenuCellCursor::Hidden);
    }

    #[test]
    fn focused_art_stays_while_the_list_or_counter_owns_the_cursor() {
        let mut trade = TradeState::open(1);
        trade.focus = TradeFocus::Gil;
        assert!(trade.shows_focused_art(TradeFocus::Gil));
        trade.selector = Some(DigitSpinner::new(10));
        assert!(!trade.cursor_shown());
        assert!(trade.shows_focused_art(TradeFocus::Gil));
        assert!(!trade.shows_focused_art(TradeFocus::Ok));
        trade.selector = None;
        trade.focus = TradeFocus::Slot(0);
        trade.picker = Some(0);
        assert!(!trade.cursor_shown());
        assert!(trade.shows_focused_art(TradeFocus::Slot(0)));
    }

    fn snap() -> SceneSnapshot {
        SceneSnapshot::default()
    }

    fn rare_ex(flags: u16) -> ItemStatic {
        ItemStatic {
            flags,
            ..Default::default()
        }
    }

    /// Gil rides the same picker as every other amount: walk left to the widest
    /// place the purse allows and step it up until the clamp bites, and the
    /// whole purse is selected.
    #[test]
    fn stepping_the_top_place_commits_the_whole_purse() {
        let mut s = TradeState::open(42);
        s.gil = 777;
        begin_gil_entry(&mut s, 5000);

        let spinner = s.selector.as_mut().expect("picker open");
        for _ in 0..=digit_spinner::PRICE_DIGITS {
            spinner.left();
        }
        for _ in 0..10 {
            spinner.up();
        }
        assert!(spinner.is_all());

        assert_eq!(gil_confirm(&mut s), Some(5000));
        assert_eq!(s.gil, 5000);
        assert!(s.selector.is_none());
    }

    /// Stepping a digit past the purse clamps to it rather than overcommitting.
    #[test]
    fn stepping_a_digit_clamps_to_the_purse() {
        let mut s = TradeState::open(1);
        begin_gil_entry(&mut s, 1500);

        let spinner = s.selector.as_mut().expect("picker open");
        for _ in 0..3 {
            spinner.left();
        }
        for _ in 0..9 {
            spinner.up();
        }

        assert_eq!(gil_confirm(&mut s), Some(1500));
    }

    /// Observed with 10 G: digit edits clamp to 0..10, Left past the
    /// tens takes All, Right past the ones resets to 0.
    #[test]
    fn gil_counter_edges_match_the_reference() {
        let mut s = TradeState::open(1);
        begin_gil_entry(&mut s, 10);
        let sp = s.selector.as_mut().unwrap();
        assert_eq!(sp.confirm(), 0);
        sp.up();
        sp.up();
        sp.down();
        assert_eq!(sp.confirm(), 1);
        gil_left(sp);
        sp.up();
        assert_eq!(sp.confirm(), 10);
        sp.down();
        sp.down();
        assert_eq!(sp.confirm(), 0);
        gil_left(sp);
        assert_eq!(sp.confirm(), 10);
        gil_right(sp);
        assert_eq!(sp.confirm(), 10);
        gil_right(sp);
        assert_eq!(sp.confirm(), 0);
        sp.down();
        assert_eq!(sp.confirm(), 0);
    }

    fn rows() -> Vec<TradeItemRow> {
        let row = |inv_slot, item_no, selectable| TradeItemRow {
            inv_slot,
            item_no,
            quantity: 1,
            selectable,
        };
        vec![
            row(1, 12505, false),
            row(5, 16534, true),
            row(6, 1001, true),
        ]
    }

    /// Observed: Enter opens the list, a dim row is inert, a bright row
    /// lands in the slot, Escape keeps it.
    #[test]
    fn item_list_places_and_keeps_the_slot_on_escape() {
        let rows = rows();
        let mut s = TradeState::open(1);
        open_picker(&mut s, &rows);
        assert_eq!(s.picker, Some(0));
        picker_confirm(&mut s, &rows);
        assert_eq!(
            (s.picker, s.slots[0]),
            (Some(0), None),
            "locked row is inert"
        );
        picker_down(&mut s, &rows);
        picker_confirm(&mut s, &rows);
        assert_eq!(s.picker, None);
        assert_eq!(s.focus, TradeFocus::Slot(0));
        assert_eq!(
            s.slots[0].map(|i| (i.item_no, i.inv_slot)),
            Some((16534, 5))
        );
        assert!(is_placed(&s, 5));

        open_picker(&mut s, &rows);
        close_picker(&mut s);
        assert!(s.slots[0].is_some());
    }

    fn stack_rows() -> Vec<TradeItemRow> {
        vec![TradeItemRow {
            inv_slot: 3,
            item_no: 768,
            quantity: 6,
            selectable: true,
        }]
    }

    /// Observed: a stack opens 'Set the number of items.' with the count at 1;
    /// Up x3 gives 4 and Enter places 4.
    #[test]
    fn a_stack_opens_the_count_control_and_places_the_chosen_count() {
        let rows = stack_rows();
        let mut s = TradeState::open(1);
        open_picker(&mut s, &rows);
        picker_confirm(&mut s, &rows);
        assert_eq!(s.slots[0], None);
        assert_eq!(help_hint(&s), TRADE_QUANTITY_HINT);
        let count = s.quantity.as_mut().expect("count control open");
        assert_eq!((count.value, count.max), (1, 6));
        for _ in 0..3 {
            count.up();
        }
        quantity_confirm(&mut s, &rows);
        assert_eq!(s.slots[0].map(|i| (i.count, i.inv_slot)), Some((4, 3)));
        assert!(s.picker.is_none() && s.quantity.is_none());
    }

    #[test]
    fn escape_from_the_count_returns_to_the_slot_and_remembers_the_row() {
        let rows = vec![
            TradeItemRow {
                inv_slot: 2,
                item_no: 100,
                quantity: 1,
                selectable: true,
            },
            stack_rows().remove(0),
        ];
        let mut s = TradeState::open(1);
        open_picker(&mut s, &rows);
        picker_down(&mut s, &rows);
        picker_confirm(&mut s, &rows);
        assert!(s.quantity.is_some());
        quantity_cancel(&mut s);
        assert!(s.quantity.is_none() && s.picker.is_none());
        assert_eq!(s.slots[0], None);
        assert_eq!(s.focus, TradeFocus::Slot(0));
        open_picker(&mut s, &rows);
        assert_eq!(s.picker, Some(1), "reopens on the remembered row");
        s.reset();
        open_picker(&mut s, &rows);
        assert_eq!(s.picker, Some(0), "reset forgets the row");
    }

    #[test]
    fn left_and_right_page_the_list_by_one_window() {
        let rows: Vec<TradeItemRow> = (0..25)
            .map(|i| TradeItemRow {
                inv_slot: i,
                item_no: 100,
                quantity: 1,
                selectable: true,
            })
            .collect();
        let mut s = TradeState::open(1);
        open_picker(&mut s, &rows);
        picker_page(&mut s, &rows, true);
        assert_eq!(s.picker, Some(TRADE_LIST_ROWS));
        picker_page(&mut s, &rows, true);
        picker_page(&mut s, &rows, true);
        assert_eq!(s.picker, Some(24), "stops on the last row");
        picker_page(&mut s, &rows, false);
        assert_eq!(s.picker, Some(5));
    }

    #[test]
    fn right_pages_the_window_and_puts_the_cursor_on_the_new_top_row() {
        let rows: Vec<TradeItemRow> = (0..25u8)
            .map(|i| TradeItemRow {
                inv_slot: i + 1,
                item_no: 4358,
                quantity: 1,
                selectable: true,
            })
            .collect();
        let mut s = TradeState::open(1);
        s.focus = TradeFocus::Slot(0);
        open_picker(&mut s, &rows);
        picker_page(&mut s, &rows, true);
        assert_eq!((s.picker, s.list.start), (Some(10), 10));
        picker_page(&mut s, &rows, true);
        assert_eq!(
            (s.picker, s.list.start),
            (Some(15), 15),
            "clamped to the last page, cursor on its top row"
        );
        picker_page(&mut s, &rows, false);
        assert_eq!((s.picker, s.list.start), (Some(5), 5));
        picker_down(&mut s, &rows);
        assert_eq!(s.list.start, 5, "a step inside the page does not scroll");
    }

    #[test]
    fn escape_from_the_count_keeps_the_list_window() {
        let rows: Vec<TradeItemRow> = (0..25u8)
            .map(|i| TradeItemRow {
                inv_slot: i + 1,
                item_no: 4358,
                quantity: 3,
                selectable: true,
            })
            .collect();
        let mut s = TradeState::open(1);
        s.focus = TradeFocus::Slot(0);
        open_picker(&mut s, &rows);
        picker_page(&mut s, &rows, true);
        picker_down(&mut s, &rows);
        let window = s.list.start;
        assert!(window > 0);
        quantity_cancel(&mut s);
        open_picker(&mut s, &rows);
        assert_eq!((s.picker, s.list.start), (Some(11), window));
    }

    #[test]
    fn the_count_stays_within_one_and_the_stack_with_all_and_one_shortcuts() {
        let mut count = StackCount::new(6);
        count.down();
        assert_eq!(count.value, 1);
        count.left();
        assert_eq!(count.value, 6, "Left takes All");
        count.up();
        assert_eq!(count.value, 6);
        count.right();
        assert_eq!(count.value, 1, "Right returns to 1");
    }

    #[test]
    fn every_slot_reopens_the_list_on_the_row_it_last_held() {
        let rows: Vec<TradeItemRow> = (0..25)
            .map(|i| TradeItemRow {
                inv_slot: i,
                item_no: 100,
                quantity: 1,
                selectable: true,
            })
            .collect();
        let mut s = TradeState::open(1);
        open_picker(&mut s, &rows);
        picker_page(&mut s, &rows, true);
        picker_down(&mut s, &rows);
        let (row, window) = (s.picker, s.list.start);
        picker_confirm(&mut s, &rows);
        assert!(s.picker.is_none() && s.slots[0].is_some());
        s.focus = TradeFocus::Slot(1);
        open_picker(&mut s, &rows);
        assert_eq!((s.picker, s.list.start), (row, window), "after a placement");
        picker_down(&mut s, &rows);
        let (row, window) = (s.picker, s.list.start);
        close_picker(&mut s);
        open_picker(&mut s, &rows);
        assert_eq!((s.picker, s.list.start), (row, window), "after Escape");
        close_picker(&mut s);
        s.focus = TradeFocus::Slot(0);
        assert_ne!(s.slots[0].map(|i| usize::from(i.inv_slot)), row);
        open_picker(&mut s, &rows);
        assert_eq!(
            (s.picker, s.list.start),
            (row, window),
            "a filled slot keeps the list row, not its item's"
        );
        assert_eq!(TradeState::open(1).remembered_row, None);
    }

    #[test]
    fn a_single_item_skips_the_count_control() {
        let rows = rows();
        let mut s = TradeState::open(1);
        open_picker(&mut s, &rows);
        picker_down(&mut s, &rows);
        picker_confirm(&mut s, &rows);
        assert!(s.quantity.is_none() && s.slots[0].is_some());
    }

    #[test]
    fn an_item_cannot_fill_two_slots() {
        let rows = rows();
        let mut s = TradeState::open(1);
        s.slots[0] = Some(TradeSlotItem {
            item_no: 16534,
            count: 1,
            inv_slot: 5,
        });
        s.focus = TradeFocus::Slot(1);
        open_picker(&mut s, &rows);
        picker_down(&mut s, &rows);
        picker_confirm(&mut s, &rows);
        assert!(s.slots[1].is_none());
        picker_down(&mut s, &rows);
        picker_down(&mut s, &rows);
        picker_confirm(&mut s, &rows);
        assert_eq!(s.slots[1].map(|i| i.inv_slot), Some(6));
    }

    #[test]
    fn rare_and_ex_items_are_not_tradeable() {
        let sn = snap();
        assert!(!is_tradeable(1, Some(&rare_ex(ITEM_FLAG_RARE)), &sn));
        assert!(!is_tradeable(2, Some(&rare_ex(ITEM_FLAG_EX)), &sn));
        assert!(is_tradeable(3, Some(&rare_ex(0)), &sn));
    }

    #[test]
    fn equipped_items_are_not_tradeable() {
        let mut sn = snap();
        sn.equipped[0] = Some(555);
        assert!(!is_tradeable(555, Some(&rare_ex(0)), &sn));
        assert!(is_tradeable(556, Some(&rare_ex(0)), &sn));
    }

    #[test]
    fn no_dat_allows_unequipped_items() {
        let sn = snap();

        assert!(is_tradeable(999, None, &sn));
    }

    #[test]
    fn place_rejects_untradeable() {
        let mut s = TradeState::open(1);
        let sn = snap();
        assert!(!place_item(
            &mut s,
            0,
            1,
            1,
            Some(&rare_ex(ITEM_FLAG_RARE)),
            &sn
        ));
        assert!(s.slots[0].is_none());
        assert!(place_item(&mut s, 0, 1, 1, Some(&rare_ex(0)), &sn));
        assert_eq!(s.slots[0].unwrap().item_no, 1);
    }

    #[test]
    fn up_from_top_grid_row_lands_on_gil() {
        let mut s = TradeState::open(1);
        s.focus = TradeFocus::Slot(2);
        focus_up(&mut s);
        assert_eq!(s.focus, TradeFocus::Gil);
    }

    #[test]
    fn up_within_grid_moves_one_row() {
        let mut s = TradeState::open(1);
        s.focus = TradeFocus::Slot(5);
        focus_up(&mut s);
        assert_eq!(s.focus, TradeFocus::Slot(1));
    }

    #[test]
    fn ok_up_moves_to_gil() {
        let mut s = TradeState::open(1);
        s.focus = TradeFocus::Ok;
        focus_up(&mut s);
        assert_eq!(s.focus, TradeFocus::Gil);
    }

    /// Down from the gil field lands on OK, not on the first slot.
    #[test]
    fn gil_down_moves_to_ok() {
        let mut s = TradeState::open(1);
        s.focus = TradeFocus::Gil;
        focus_down(&mut s);
        assert_eq!(s.focus, TradeFocus::Ok);
    }

    #[test]
    fn empty_offer_means_no_items_and_no_gil() {
        let mut s = TradeState::open(1);
        assert!(s.is_empty_offer());
        s.gil = 2;
        assert!(!s.is_empty_offer());
        s.gil = 0;
        s.slots[3] = Some(TradeSlotItem {
            item_no: 1,
            count: 1,
            inv_slot: 0,
        });
        assert!(!s.is_empty_offer());
    }

    /// Only the own row, beside the gil bar, cuts a long name; the partner
    /// row shows it whole.
    #[test]
    fn only_the_own_row_cuts_a_long_name() {
        let mut snap = SceneSnapshot {
            char_name: Some("Readability".into()),
            ..Default::default()
        };
        snap.entities.push(kuluu_snapshot::Entity {
            name: Some("Readability".into()),
            ..lifecycle_app(7)
                .world()
                .resource::<SceneState>()
                .snapshot
                .entities[0]
                .clone()
        });
        assert_eq!(pane_name(&player_name(&snap, None)), "Readabil...");
        assert_eq!(player_name(&snap, Some(7)), "Readability");
    }

    #[test]
    fn each_list_row_carries_a_stack_count_and_the_list_a_scrollbar() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(Assets::<Image>::default());
        world.run_system_once(spawn_trade_window).unwrap();
        let counts = world
            .query::<&TradeText>()
            .iter(&world)
            .filter(|t| matches!(t.0, TradeRole::RowCount(_)))
            .count();
        assert_eq!(counts, TRADE_LIST_ROWS);
        assert_eq!(world.query::<&TradeScrollTrack>().iter(&world).count(), 1);
        assert_eq!(world.query::<&TradeScrollThumb>().iter(&world).count(), 1);
    }

    #[test]
    fn the_scrollbar_system_shows_the_bar_only_for_a_long_list() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(Assets::<Image>::default());
        world.insert_resource(SceneState::default());
        world.insert_resource(TradeState::default());
        world.run_system_once(spawn_trade_window).unwrap();
        let shown = |world: &mut World| {
            world
                .query_filtered::<&Node, With<TradeScrollTrack>>()
                .single(world)
                .unwrap()
                .display
        };
        world.run_system_once(update_trade_scrollbar).unwrap();
        assert_eq!(shown(&mut world), Display::None);
        let mut scene = SceneState::default();
        let mut items = Vec::new();
        for i in 0..(TRADE_LIST_ROWS as u8 * 2) {
            items.push(kuluu_snapshot::InventoryItem {
                container: 0,
                index: i + 1,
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
            });
        }
        scene
            .snapshot
            .containers
            .push(kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 80,
                items,
            });
        world.insert_resource(scene);
        world.run_system_once(update_trade_scrollbar).unwrap();
        assert_eq!(shown(&mut world), Display::Flex);
    }

    #[test]
    fn the_count_prompt_lights_no_item_list_row() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(Assets::<Image>::default());
        world.init_resource::<crate::hud::item_dat_root::ItemDatRoot>();
        world.init_resource::<crate::hud::item_dat_root::ItemIconCache>();
        let mut scene = SceneState::default();
        scene
            .snapshot
            .containers
            .push(kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 80,
                items: vec![kuluu_snapshot::InventoryItem {
                    container: 0,
                    index: 1,
                    item_no: 4358,
                    quantity: 12,
                    locked: false,
                    unselectable: false,
                    lock_flg: 0,
                    charges_remaining: None,
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: None,
                    ready: None,
                    bazaar_price: 0,
                }],
            });
        world.insert_resource(scene);
        let mut trade = TradeState::open(7);
        trade.picker = Some(0);
        world.insert_resource(trade);
        world.run_system_once(spawn_trade_window).unwrap();
        let lit = |world: &mut World| {
            world.run_system_once(update_trade_window).unwrap();
            world
                .query_filtered::<&Visibility, With<TradeRowBar>>()
                .iter(world)
                .filter(|shown| **shown != Visibility::Hidden)
                .count()
        };
        assert_eq!(lit(&mut world), 1);
        world.resource_mut::<TradeState>().quantity = Some(StackCount::new(12));
        assert_eq!(lit(&mut world), 0);
    }

    /// The offered item is described on the shared item card: the plate, a white name and
    /// proportional text. The plate stays when no item is described.
    #[test]
    fn the_trade_card_is_the_item_description_card() {
        use crate::hud::item_screen::card_checks;
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        world.run_system_once(spawn_trade_window).unwrap();
        world.flush();
        let texts: Vec<(Entity, Color)> = world
            .query::<(Entity, &TradeText, &TextColor)>()
            .iter(&world)
            .filter(|(_, tag, _)| {
                matches!(
                    tag.0,
                    TradeRole::DetailName | TradeRole::DetailBody | TradeRole::DetailFooter
                )
            })
            .map(|(entity, _, color)| (entity, color.0))
            .collect();
        assert_eq!(texts.len(), 3);
        for (text, color) in texts {
            card_checks::assert_card_text(&world, text);
            assert_eq!(color, theme::LIST_TEXT);
        }
        let icon = world
            .query_filtered::<Entity, With<TradeDetailIcon>>()
            .single(&world)
            .unwrap();
        card_checks::assert_card_plate(&world, icon);
        let kept = world.get::<KeptEmptyPlate>(icon).is_some_and(|kept| kept.0);
        assert!(kept, "the plate stays without an item");
        let badges = world
            .query_filtered::<Entity, With<TradeDetailBadges>>()
            .single(&world)
            .unwrap();
        let frame = card_checks::card_of(&world, badges);
        card_checks::assert_card_insets(&world, frame);
    }

    /// The item lists of the other windows use the compact row, whose name starts where the
    /// reference draws it.
    #[test]
    fn trade_rows_are_the_shared_compact_item_rows() {
        use crate::hud::list_view;
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        world.run_system_once(spawn_trade_window).unwrap();
        world.flush();
        let rows: Vec<Entity> = world
            .query_filtered::<&ChildOf, With<TradeRowBar>>()
            .iter(&world)
            .map(ChildOf::parent)
            .collect();
        assert_eq!(rows.len(), TRADE_LIST_ROWS);
        let plate = list_view::compact_slot_plate().2;
        for row in rows {
            assert_eq!(world.get::<Node>(row), Some(&list_view::compact_row_node()));
            let children = world.get::<Children>(row).unwrap();
            assert_eq!(world.get::<Node>(children[1]), Some(&plate));
        }
    }

    /// A row's count shows over its icon only while it has one.
    #[test]
    fn a_stack_shows_its_count_on_the_row_icon() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.insert_resource(Assets::<Image>::default());
        world.init_resource::<crate::hud::item_dat_root::ItemDatRoot>();
        world.init_resource::<crate::hud::item_dat_root::ItemIconCache>();
        let mut scene = SceneState::default();
        scene
            .snapshot
            .containers
            .push(kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 80,
                items: vec![kuluu_snapshot::InventoryItem {
                    container: 0,
                    index: 1,
                    item_no: 4358,
                    quantity: 12,
                    locked: false,
                    unselectable: false,
                    lock_flg: 0,
                    charges_remaining: None,
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: None,
                    ready: None,
                    bazaar_price: 0,
                }],
            });
        world.insert_resource(scene);
        world.insert_resource(TradeState::open(7));
        world.run_system_once(spawn_trade_window).unwrap();
        world.run_system_once(update_trade_window).unwrap();
        let name = world
            .query::<(&TradeText, &TextColor)>()
            .iter(&world)
            .find(|(tag, _)| matches!(tag.0, TradeRole::DetailName))
            .map(|(_, color)| color.0);
        assert_eq!(name, Some(theme::LIST_TEXT), "the card name is not tinted");
        let shown: Vec<String> = world
            .query::<(&TradeText, &Text, &Node)>()
            .iter(&world)
            .filter(|(tag, _, node)| {
                matches!(tag.0, TradeRole::RowCount(_)) && node.display != Display::None
            })
            .map(|(_, text, _)| text.0.clone())
            .collect();
        assert_eq!(shown, ["12"]);

        world.resource_mut::<TradeState>().slots[0] = Some(TradeSlotItem {
            item_no: 4358,
            count: 1,
            inv_slot: 1,
        });
        world.run_system_once(update_trade_window).unwrap();
        let row = world
            .query::<(&TradeText, &TextColor)>()
            .iter(&world)
            .find(|(tag, _)| matches!(tag.0, TradeRole::RowName(0)))
            .map(|(_, color)| color.0);
        assert_eq!(row, Some(theme::TRADE_PLACED_NAME), "an offered row");
    }

    #[test]
    fn row_counts_follow_the_stacking_rule_and_the_bar_needs_a_second_page() {
        assert_eq!(cell_count(1021, 3), "3");
        assert_eq!(cell_count(1021, 1), "1", "a stackable single still counts");
        assert_eq!(cell_count(16534, 1), "", "a non-stacking item shows none");
        let total = TRADE_LIST_ROWS;
        assert!(crate::hud::list_view::thumb_geometry(0, total).is_none());
        let (_, height) = crate::hud::list_view::thumb_geometry(0, total * 2).unwrap();
        assert!((height - 0.5).abs() < 1e-6);
    }

    fn lifecycle_app(target_id: u32) -> App {
        use kuluu_render_ui::input_mode::InputMode;
        let mut app = App::new();
        let mut scene = SceneState::default();
        scene.snapshot.entities.push(kuluu_snapshot::Entity {
            id: target_id,
            act_index: 0,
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
        app.insert_resource(scene)
            .insert_resource(TradeState::open(target_id))
            .insert_resource(InputMode::Trade)
            .add_systems(Update, close_trade_on_lifecycle_loss);
        app.update();
        app
    }

    fn assert_closed_to_world(app: &App) {
        assert!(!app.world().resource::<TradeState>().open);
        assert!(matches!(
            app.world()
                .resource::<kuluu_render_ui::input_mode::InputMode>(),
            kuluu_render_ui::input_mode::InputMode::World
        ));
    }

    #[test]
    fn pane_survives_while_zone_and_target_remain() {
        let mut app = lifecycle_app(7);
        app.update();
        assert!(app.world().resource::<TradeState>().open);
    }

    #[test]
    fn zone_change_closes_the_pane() {
        let mut app = lifecycle_app(7);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        assert_closed_to_world(&app);
    }

    /// Observed: walking out of range closes the pane with the refusal
    /// line and reopens the root on Trade.
    #[test]
    fn range_loss_closes_to_root_trade_with_the_refusal_line() {
        let mut app = lifecycle_app(7);
        app.world_mut()
            .resource_mut::<TradeState>()
            .return_root_cursor = Some(7);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities[0]
            .pos
            .x = 6.5;
        app.update();
        assert!(!app.world().resource::<TradeState>().open);
        match app
            .world()
            .resource::<kuluu_render_ui::input_mode::InputMode>()
        {
            kuluu_render_ui::input_mode::InputMode::Menu(stack) => {
                let level = stack.current().unwrap();
                assert_eq!(
                    (level.kind, level.cursor),
                    (kuluu_render_ui::input_mode::MenuKind::Root, 7)
                );
            }
            other => panic!("expected the root menu, got {other:?}"),
        }
        let lines: Vec<_> = app
            .world()
            .resource::<SceneState>()
            .local_toasts
            .iter()
            .map(|l| l.text.clone())
            .collect();
        assert_eq!(lines, vec![TRADE_OUT_OF_RANGE.to_string()]);
    }

    fn assert_closed_to_root_row(app: &App, row: usize) {
        assert!(!app.world().resource::<TradeState>().open);
        match app
            .world()
            .resource::<kuluu_render_ui::input_mode::InputMode>()
        {
            kuluu_render_ui::input_mode::InputMode::Menu(stack) => {
                let level = stack.current().unwrap();
                assert_eq!(
                    (level.kind, level.cursor),
                    (kuluu_render_ui::input_mode::MenuKind::Root, row)
                );
            }
            other => panic!("expected the root menu, got {other:?}"),
        }
    }

    #[test]
    fn target_despawn_closes_to_the_root_on_trade() {
        for status in [None, Some(2), Some(3)] {
            let mut app = lifecycle_app(7);
            app.world_mut()
                .resource_mut::<TradeState>()
                .return_root_cursor = Some(7);
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            match status {
                Some(status) => scene.snapshot.entities[0].status = status,
                None => scene.snapshot.entities.clear(),
            }
            app.update();
            assert_closed_to_root_row(&app, 7);
            assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
        }
    }

    #[test]
    fn right_from_grid_edge_enters_control_column() {
        let mut s = TradeState::open(1);
        s.focus = TradeFocus::Slot(TRADE_COLS - 1);
        focus_right(&mut s);
        assert_eq!(s.focus, TradeFocus::Ok);
        s.focus = TradeFocus::Slot(TRADE_SLOTS - 1);
        focus_right(&mut s);
        assert_eq!(s.focus, TradeFocus::Cancel);
    }

    #[test]
    fn ok_down_moves_to_cancel() {
        let mut s = TradeState::open(1);
        s.focus = TradeFocus::Ok;
        focus_down(&mut s);
        assert_eq!(s.focus, TradeFocus::Cancel);
    }

    /// Observed: the help line follows the pane's sub-state.
    #[test]
    fn help_hint_follows_the_pane_state() {
        let mut s = TradeState::open(1);
        assert_eq!(help_hint(&s), "");
        s.picker = Some(0);
        assert_eq!(help_hint(&s), "Select an item.");
        s.picker = None;
        begin_gil_entry(&mut s, 10);
        assert_eq!(help_hint(&s), "Specify the price.");
    }

    #[test]
    fn the_cursor_crosses_between_the_two_offers_of_a_player_trade() {
        let mut s = TradeState::open_player(1, PlayerTradeOrigin::World);
        s.focus = TradeFocus::Slot(6);
        focus_down(&mut s);
        assert_eq!((s.in_partner, s.partner_cell), (true, 2));
        assert!(!s.cursor_shown());
        partner_right(&mut s);
        partner_right(&mut s);
        partner_down(&mut s);
        partner_down(&mut s);
        assert_eq!(s.partner_cell, 7);
        partner_up(&mut s);
        partner_up(&mut s);
        assert_eq!((s.in_partner, s.focus), (false, TradeFocus::Slot(7)));

        s.focus = TradeFocus::Ok;
        s.self_locked = true;
        switch_offer(&mut s);
        partner_up(&mut s);
        assert!(s.in_partner, "OK holds the own cursor");
        cancel_focus(&mut s);
        assert_eq!((s.in_partner, s.focus), (false, TradeFocus::Cancel));

        let mut npc = TradeState::open(1);
        npc.focus = TradeFocus::Slot(6);
        focus_down(&mut npc);
        switch_offer(&mut npc);
        assert!(!npc.in_partner, "a trade with an NPC has one offer");
    }

    /// The detail box shows the highlighted list row, else the focused slot's item.
    #[test]
    fn detail_item_prefers_the_list_row_then_the_slot() {
        let rows = rows();
        let mut s = TradeState::open(1);
        assert_eq!(detail_item(&s, &rows), None);
        s.slots[0] = Some(TradeSlotItem {
            item_no: 77,
            count: 1,
            inv_slot: 9,
        });
        assert_eq!(detail_item(&s, &rows), Some(77));
        s.picker = Some(0);
        assert_eq!(detail_item(&s, &rows), Some(rows[0].item_no));
    }

    #[test]
    fn reset_clears_everything() {
        let mut s = TradeState::open(7);
        s.gil = 100;
        s.slots[0] = Some(TradeSlotItem {
            item_no: 1,
            count: 1,
            inv_slot: 0,
        });
        s.reset();
        assert!(!s.open);
        assert_eq!(s.placed_count(), 0);
        assert_eq!(s.gil, 0);
    }
}
