use bevy::prelude::*;
use kuluu_snapshot::SceneSnapshot;

use crate::hud::detail_badges::DetailBadges;
use crate::hud::digit_spinner::{self, DigitSpinner, SpinnerSlot, SpinnerUnit};
use crate::hud::item_meta::{self, ItemDetail, ItemStatic};
use crate::hud::list_view::{POINTER_FRAMES, POINTER_FRAME_SECS, POINTER_SIDE};
use crate::hud::style::{self, theme};
use crate::snapshot::SceneState;

pub const ITEM_FLAG_RARE: u16 = 0x8000;

pub const ITEM_FLAG_EX: u16 = 0x4000;

pub const TRADE_COLS: usize = 4;
pub const TRADE_ROWS: usize = 2;
pub const TRADE_SLOTS: usize = TRADE_COLS * TRADE_ROWS;

pub const PLACED_TINT: Color = Color::srgb(0.85, 0.35, 0.10);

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

    /// Root Command menu row to reopen on Cancel when the pane came from root
    /// Trade (17f); `None` when it came from the target command list.
    pub return_root_cursor: Option<usize>,

    /// Inventory list cursor while an item is being chosen for the focused slot.
    pub picker: Option<usize>,

    /// A player trade (zdd10-player-trade): names, the partner section, and
    /// server-driven slots. `false` is the NPC hand-over pane.
    pub player: bool,

    /// This player pressed OK since the last slot change; the name shows orange
    /// and the cursor stays on OK.
    pub self_locked: bool,
}

impl TradeState {
    /// The pane cursor shows unless the item list or the amount picker has it.
    pub fn cursor_shown(&self) -> bool {
        self.picker.is_none() && self.selector.is_none()
    }

    /// Whether `focus` draws its focused art. It stays while the item list
    /// or the price counter is open, though the pointer hides (reference
    /// 17f frame 68 and r05-enter, kuluu-next-zdd.14.5, zdd.14.6).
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
            return_root_cursor: None,
            picker: None,
            player: false,
            self_locked: false,
        }
    }

    /// The player pane, opened when the server starts the trade. It closes to
    /// the root on Trade, as the reference does on both sides.
    pub fn open_player(partner_id: u32, return_root_cursor: usize) -> Self {
        Self {
            player: true,
            return_root_cursor: Some(return_root_cursor),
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

/// A request to start a Trade. Menu and target-action dispatch write it;
/// `TradeUiPlugin` answers with the range check, target selection, or the pane.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TradeRequest {
    /// Root Command menu Trade, returning to `return_root_cursor` (17f).
    Root { return_root_cursor: usize },
    /// The target-action menu's Trade row on `target_id`.
    TargetAction { target_id: u32 },
}

/// The Trade pane's state and drawing. `spawn_schedule` is where the HUD spawns
/// its in-game nodes. Input and requests belong to the client's `TradeUiPlugin`.
pub struct TradePanelPlugin<L> {
    pub spawn_schedule: L,
}

impl<L: bevy::ecs::schedule::ScheduleLabel + Clone> Plugin for TradePanelPlugin<L> {
    fn build(&self, app: &mut App) {
        app.init_resource::<TradeState>()
            .add_systems(
                Update,
                (
                    close_trade_on_lifecycle_loss,
                    load_trade_art,
                    update_trade_window,
                    update_trade_pointer,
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
        // zdd.14.4: OK Up reaches the gil field, as the `menu    trade` nav table says.
        TradeFocus::Ok => TradeFocus::Gil,
        TradeFocus::Cancel => TradeFocus::Ok,
    };
}

pub fn focus_down(state: &mut TradeState) {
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

/// One main-inventory row of the trade item list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TradeItemRow {
    pub inv_slot: u8,
    pub item_no: u16,
    pub quantity: u32,
    /// Locked rows (equipped or reserved) are dim and ignore Enter (17f frame 67).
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

/// Enter on a slot opens the list (17f frames 64, 71): on the slot's item when
/// filled, otherwise on the first row.
pub fn open_picker(state: &mut TradeState, rows: &[TradeItemRow]) {
    let TradeFocus::Slot(slot) = state.focus else {
        return;
    };
    let cursor = state.slots[slot]
        .and_then(|placed| rows.iter().position(|r| r.inv_slot == placed.inv_slot))
        .unwrap_or(0);
    state.picker = Some(cursor);
}

pub fn picker_up(state: &mut TradeState) {
    if let Some(c) = state.picker.as_mut() {
        *c = c.saturating_sub(1);
    }
}

pub fn picker_down(state: &mut TradeState, rows: &[TradeItemRow]) {
    if let Some(c) = state.picker.as_mut() {
        *c = (*c + 1).min(rows.len().saturating_sub(1));
    }
}

/// Enter in the list: a selectable row not already placed in another slot goes
/// into the focused slot and focus returns to it (17f frame 70). Stack quantity
/// entry is unobserved, so a stack is offered as one.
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
    state.slots[slot] = Some(TradeSlotItem {
        item_no: row.item_no,
        count: 1,
        inv_slot: row.inv_slot,
    });
    state.picker = None;
}

/// Escape never closes the reference pane; it only parks the cursor on Cancel.
pub fn cancel_focus(state: &mut TradeState) {
    state.focus = TradeFocus::Cancel;
}

pub fn begin_gil_entry(state: &mut TradeState, snapshot_gil: u32) {
    state.selector = Some(DigitSpinner::new(snapshot_gil));
}

/// Gil counter Left/Right (17f): past the widest digit takes All, past the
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
        None,
        snapshot,
        dat_lookup(item.item_no),
    ))
}

pub const TRADE_OUT_OF_RANGE: &str = "Target out of range.";

/// The own pane's name field, beside the gil bar: "Readability" reads
/// "Readabil..." and "Cleanup" is whole (zdd10-player-trade a/10). The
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

/// Help bar while root Trade picks its target (17f frame 05).
pub const TRADE_PICK_HINT: &str = "Select target to trade with.";

/// The open and stay-open range for the pane; LSB's 0x036 accepts 6.0 too.
pub fn within_trade_range(me: kuluu_snapshot::Vec3, other: kuluu_snapshot::Vec3) -> bool {
    let (dx, dy, dz) = (other.x - me.x, other.y - me.y, other.z - me.z);
    let r = crate::hud::action_model::NPC_INTERACT_YALMS;
    dx * dx + dy * dy + dz * dz <= r * r
}

/// Closes the pane and returns the mode to restore: the root on Trade when the
/// pane came from root Trade (17f frame 80, zdd.10), otherwise the world.
pub fn close_to_return_mode(state: &mut TradeState) -> crate::input_mode::InputMode {
    use crate::input_mode::{InputMode, MenuStack};
    let root_cursor = state.return_root_cursor;
    state.reset();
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

/// Drops an open offer whose zone or counterpart is gone, so no stale pane
/// outlives the session state it was built against. Leaving the open range
/// closes it with the reference refusal line (17f frame 87).
pub fn close_trade_on_lifecycle_loss(
    mut state: ResMut<SceneState>,
    mut trade: ResMut<TradeState>,
    mut mode: ResMut<crate::input_mode::InputMode>,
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
    // closes it when they log out (zdd10 a/74-75). Zoning still drops it.
    if trade.player {
        if zoned {
            trade.reset();
            if matches!(*mode, crate::input_mode::InputMode::TargetAction(_)) {
                *mode = crate::input_mode::InputMode::World;
            }
        }
        return;
    }
    let target = state
        .snapshot
        .entities
        .iter()
        .find(|e| e.id == trade.target_id);
    let Some(target) = target.filter(|_| !zoned) else {
        trade.reset();
        if matches!(*mode, crate::input_mode::InputMode::TargetAction(_)) {
            *mode = crate::input_mode::InputMode::World;
        }
        return;
    };
    if !within_trade_range(state.snapshot.self_pos.pos, target.pos) {
        let next = close_to_return_mode(&mut trade);
        if matches!(*mode, crate::input_mode::InputMode::TargetAction(_)) {
            *mode = next;
        }
        state.push_local_toast(crate::snapshot::system_chat_line(TRADE_OUT_OF_RANGE.into()));
    }
}

#[derive(Component)]
pub struct TradePanel;

/// A grid, gil, OK, or Cancel cell; grid cells hold an icon plate and a count.
#[derive(Component, Clone, Copy)]
pub struct TradeCell {
    pub focus: TradeFocus,
}

#[derive(Component, Clone, Copy)]
pub(crate) struct TradeCellIcon(usize);

/// The retail sprite layer of a cell (kuluu-next-zdd.14). Until the menu DAT
/// art loads, the cell keeps its flat fallback fill and border.
#[derive(Component, Clone, Copy)]
pub(crate) struct TradeArt(TradeFocus);

/// Marks a cell whose retail art has been spawned.
#[derive(Component)]
pub(crate) struct TradeArtLoaded;

/// The retail sprite layer of a partner cell. The partner grid takes the
/// own grid's cell art; its first cell always carries the focus tint, with
/// no pointer, wherever the own cursor is (artifacts/zdd21-player-trade-20261031
/// ref/40-gil1.png, artifacts/kuluu-u5d-20261101 r08.png).
#[derive(Component, Clone, Copy)]
pub(crate) struct TradePartnerArt(usize);

const PARTNER_TINTED_SLOT: usize = 0;

/// One state of a cell's art: the focused variant shows while the cursor is on it.
#[derive(Component, Clone, Copy)]
pub(crate) struct TradeArtVariant {
    focused: bool,
}

/// One of the two cursor pointers; it moves under the focused cell's art.
#[derive(Component)]
pub(crate) struct TradePointer {
    /// `anc_s`, beside the gil field, rather than the framed `anc_equi`.
    side: bool,
}

/// One animation group of a pointer.
#[derive(Component)]
pub(crate) struct TradePointerFrame(usize);

/// The gold coin after a gil amount; hidden until its sprite loads.
#[derive(Component)]
pub(crate) struct TradeCoin;

/// Menu DAT shape lists and groups for the trade pane, read from the menu
/// definitions `menu    trade` and `menu    handover` in the install's
/// English menu DAT (artifacts/zdd14-sprites-20261031): cells use
/// keytops3#51, OK #53 (#54 focused), Cancel #56 (#57 focused), the gil
/// field numctrl#0, and the coin keytops3#174.
const KEYTOPS: &str = "menu    keytops3";
const NUMCTRL: &str = "menu    numctrl ";
const CELL_ART: usize = 51;
const OK_ART: (usize, usize) = (53, 54);
const CANCEL_ART: (usize, usize) = (56, 57);
const GIL_ART: usize = 0;
const COIN_ART: usize = 174;
const COIN_PX: f32 = 14.0;
const GIL_FIELD_PX: f32 = 84.0;
/// The DAT gives item cells and the gil field no focused state. Under the
/// cursor the reference multiplies their shape colour by this tint (17f
/// frame 15); the moneyctr field carries it while open, vertex colour
/// 802810 against the shape's 804141 (reference draw log, kuluu-next-754).
const FOCUS_TINT: Color = Color::srgb(1.0, 40.0 / 65.0, 16.0 / 65.0);
/// The cursor over a cell or button: an orange frame and an arrow at its
/// lower right; over the gil field, an arrow at its left (zdd.14.2).
const POINTER_FRAMED: &str = "anc     anc_equi";

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum TradeRole {
    CellLabel(TradeFocus),
    RowName(usize),
    CurrentGil,
    DetailName,
    DetailBody,
    Spinner(digit_spinner::SpinnerSlot),
    OwnName,
    PartnerName,
    PartnerGil,
    PartnerCount(usize),
}

#[derive(Component, Clone, Copy)]
pub(crate) struct TradeText(TradeRole);

#[derive(Component, Clone, Copy)]
pub(crate) struct TradeRowIcon(usize);

#[derive(Component)]
pub(crate) struct TradeDetailIcon;

/// The detail box's item card, hidden while the gil counter fills the box.
#[derive(Component)]
pub(crate) struct TradeDetailCard;

/// The Trade detail box's badge row.
#[derive(Component)]
pub(crate) struct TradeDetailBadges;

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

/// The list cursor's bar behind row `i`.
#[derive(Component, Clone, Copy)]
pub(crate) struct TradeRowBar(usize);

pub const TRADE_LIST_ROWS: usize = crate::hud::list_view::LIST_ROWS;

/// First list row to draw so the picker cursor stays visible.
pub fn list_window_start(cursor: Option<usize>) -> usize {
    cursor.map_or(0, |c| c.saturating_sub(TRADE_LIST_ROWS - 1))
}

// Reference proportions at 1280x720 (17f frame 15).
const CELL_PX: f32 = 32.0;
const GRID_BOX_PX: f32 = 180.0;
const LIST_BOX_PX: f32 = 180.0;
const GIL_BOX_PX: f32 = 112.0;
const BOX_GAP_PX: f32 = 4.0;
/// The reference's rose gil bar above the grid (17f frame 15).
const GIL_FIELD_BG: Color = Color::srgba(0.62, 0.30, 0.40, 0.9);
/// The Current Gil box's height, also the detail box's minimum: the empty
/// plate and the gil counter fit it, and an item card grows the detail box
/// (17f frames 15, 35, 68).
const GIL_BOX_HEIGHT_PX: f32 = 56.0;
/// The detail box reaches past the list box's right edge (17f frame 68).
const DETAIL_BOX_PX: f32 = 364.0;
/// `menu    moneyctr` (artifacts/zdd14-sprites-20261031/moneyctr-def.txt):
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
/// Text origins measured in 17f frame 35: the digits end ~2 px inside the
/// field's right edge, `G` follows it, `0` the right arrow, and the cap
/// line sits under `G > 0`.
const MONEY_ALL: (f32, f32) = (2.0, 20.0);
const MONEY_DIGITS: (f32, f32, f32, f32) = (34.0, 20.0, 80.0, 16.0);
const MONEY_UNIT: (f32, f32) = (120.0, 20.0);
const MONEY_ZERO: (f32, f32) = (150.0, 20.0);
const MONEY_PLUS: (f32, f32) = (75.0, 2.0);
const MONEY_MINUS: (f32, f32) = (75.0, 40.0);
const MONEY_CAP: (f32, f32) = (128.0, 34.0);
/// The place being stepped (17f frames 35-53): orange text, no cell fill.
const MONEY_ACTIVE: Color = Color::srgb(230.0 / 255.0, 159.0 / 255.0, 116.0 / 255.0);

pub(crate) fn spawn_trade_window(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    use crate::hud::chrome::menu_frame;
    use crate::hud::item_ui::transparent_placeholder;
    use crate::hud::list_view::{self, ROW_ICON_PX};
    let placeholder = transparent_placeholder(&mut images);

    commands
        .spawn((
            crate::components::InGameEntity,
            TradePanel,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(48.0),
                left: Val::Px(8.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(BOX_GAP_PX),
                display: Display::None,
                ..default()
            },
            ZIndex(25),
        ))
        .with_children(|root| {
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: Val::Px(BOX_GAP_PX),
                ..default()
            })
            .with_children(|top| {
                top.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(BOX_GAP_PX),
                    ..default()
                })
                .with_children(|left| {
                    let (mut n, bg, bd) = menu_frame();
                    n.width = Val::Px(GRID_BOX_PX);
                    n.flex_direction = FlexDirection::Column;
                    n.row_gap = Val::Px(2.0);
                    left.spawn((n, bg, bd)).with_children(|g| {
                        // The own name sits left of the gil bar in the player pane
                        // (zdd10-player-trade a/10); the NPC pane has none (17f 15).
                        g.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..default()
                        })
                        .with_children(|r| {
                            r.spawn((
                                TradeText(TradeRole::OwnName),
                                Text::new(""),
                                style::text_font(11.0),
                                TextColor(theme::TEXT),
                                TextLayout::no_wrap(),
                            ));
                            r.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(2.0),
                                ..default()
                            })
                            .with_children(|field| {
                                // The gil field is 84x16 (button 11 of `menu    trade`).
                                spawn_cell(field, TradeFocus::Gil, None, GIL_FIELD_PX);
                                spawn_coin(field);
                            });
                        });
                        g.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(2.0),
                            ..default()
                        })
                        .with_children(|r| {
                            r.spawn(Node {
                                display: Display::Grid,
                                grid_template_columns: RepeatedGridTrack::px(
                                    TRADE_COLS as u16,
                                    CELL_PX,
                                ),
                                column_gap: Val::Px(2.0),
                                row_gap: Val::Px(2.0),
                                ..default()
                            })
                            .with_children(|grid| {
                                for slot in 0..TRADE_SLOTS {
                                    spawn_cell(
                                        grid,
                                        TradeFocus::Slot(slot),
                                        Some(placeholder.clone()),
                                        CELL_PX,
                                    );
                                }
                            });
                            r.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(2.0),
                                ..default()
                            })
                            .with_children(|c| {
                                spawn_cell(c, TradeFocus::Ok, None, CELL_PX + 4.0);
                                spawn_cell(c, TradeFocus::Cancel, None, CELL_PX + 4.0);
                            });
                        });
                    });
                    spawn_partner_box(left, &placeholder);
                });

                let (mut n, bg, bd) = menu_frame();
                n.width = Val::Px(LIST_BOX_PX);
                n.flex_direction = FlexDirection::Column;
                top.spawn((n, bg, bd)).with_children(|list| {
                    for i in 0..TRADE_LIST_ROWS {
                        list.spawn(list_view::row_node()).with_children(|row| {
                            row.spawn((TradeRowBar(i), list_view::row_bar()));
                            row.spawn(list_view::slot_plate()).with_children(|plate| {
                                plate.spawn((
                                    TradeRowIcon(i),
                                    Node {
                                        position_type: PositionType::Absolute,
                                        left: Val::Px(-1.0),
                                        top: Val::Px(-2.0),
                                        width: Val::Px(ROW_ICON_PX),
                                        height: Val::Px(ROW_ICON_PX),
                                        ..default()
                                    },
                                    ImageNode::new(placeholder.clone()),
                                ));
                            });
                            row.spawn(list_view::row_label_clip()).with_children(|col| {
                                col.spawn((
                                    TradeText(TradeRole::RowName(i)),
                                    Text::new(""),
                                    style::text_font(13.0),
                                    TextColor(theme::TEXT),
                                    list_view::row_label_layout(),
                                ));
                            });
                        });
                    }
                });
            });

            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: Val::Px(BOX_GAP_PX),
                ..default()
            })
            .with_children(|under| {
                let (mut n, bg, bd) = menu_frame();
                n.width = Val::Px(GIL_BOX_PX);
                n.height = Val::Px(GIL_BOX_HEIGHT_PX);
                n.flex_direction = FlexDirection::Column;
                under.spawn((n, bg, bd)).with_children(|g| {
                    g.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(2.0),
                        ..default()
                    })
                    .with_children(|r| {
                        r.spawn((
                            Text::new("Current Gil"),
                            style::text_font(12.0),
                            TextColor(theme::MUTED),
                        ));
                        spawn_coin(r);
                    });
                    g.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::FlexEnd,
                        align_self: AlignSelf::Stretch,
                        ..default()
                    })
                    .with_children(|r| {
                        r.spawn((
                            TradeText(TradeRole::CurrentGil),
                            Text::new(""),
                            style::text_font(13.0),
                            TextColor(theme::TEXT),
                        ));
                    });
                });

                let (mut n, bg, bd) = menu_frame();
                n.width = Val::Px(DETAIL_BOX_PX);
                n.min_height = Val::Px(GIL_BOX_HEIGHT_PX);
                n.flex_direction = FlexDirection::Column;
                under.spawn((n, bg, bd)).with_children(|d| {
                    d.spawn((TradeDetailBadges, DetailBadges::node()));
                    d.spawn((
                        TradeDetailCard,
                        Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(6.0),
                            ..default()
                        },
                    ))
                    .with_children(|card| {
                        card.spawn((
                            TradeDetailIcon,
                            Node {
                                width: Val::Px(CELL_PX),
                                height: Val::Px(CELL_PX),
                                flex_shrink: 0.0,
                                ..default()
                            },
                            ImageNode::new(placeholder.clone()),
                            BackgroundColor(theme::CELL_BG),
                        ));
                        card.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            ..default()
                        })
                        .with_children(|t| {
                            t.spawn((
                                TradeText(TradeRole::DetailName),
                                Text::new(""),
                                style::text_font(13.0),
                                TextColor(theme::TITLE),
                            ));
                            t.spawn((
                                TradeText(TradeRole::DetailBody),
                                Text::new(""),
                                style::text_font(12.0),
                                TextColor(theme::TEXT),
                            ));
                        });
                    });
                    // The `menu    moneyctr` layout over the detail box's frame
                    // (17f frame 35): arrow art from load_trade_art, text here.
                    let mark = |s| TradeText(TradeRole::Spinner(s));
                    let at = |x: f32, y: f32| Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(x),
                        top: Val::Px(y),
                        ..default()
                    };
                    let label = |layer: &mut ChildSpawnerCommands, (x, y): (f32, f32), text| {
                        layer.spawn((
                            at(x, y),
                            Text::new(text),
                            style::text_font(12.0),
                            TextColor(theme::TEXT),
                        ));
                    };
                    let slot = |layer: &mut ChildSpawnerCommands, (x, y): (f32, f32), s| {
                        layer.spawn((
                            at(x, y),
                            mark(s),
                            Text::new(""),
                            style::text_font(12.0),
                            TextColor(theme::TEXT),
                        ));
                    };
                    d.spawn((
                        TradeSpinnerRow,
                        TradeSpinnerArt,
                        Node {
                            display: Display::None,
                            position_type: PositionType::Absolute,
                            // Inside the 1 px border; the def counts from its outer edge.
                            left: Val::Px(-1.0),
                            top: Val::Px(-1.0),
                            width: Val::Px(MONEY_FRAME.x),
                            height: Val::Px(MONEY_FRAME.y),
                            ..default()
                        },
                    ))
                    .with_children(|layer| {
                        slot(layer, MONEY_ALL, SpinnerSlot::All);
                        let (x, y, w, h) = MONEY_DIGITS;
                        layer
                            .spawn(Node {
                                width: Val::Px(w),
                                height: Val::Px(h),
                                justify_content: JustifyContent::FlexEnd,
                                align_items: AlignItems::Center,
                                ..at(x, y)
                            })
                            .with_children(|field| {
                                digit_spinner::spawn_row(field, digit_spinner::cells(), mark);
                            });
                        label(layer, MONEY_UNIT, "G");
                        label(layer, MONEY_ZERO, "0");
                        label(layer, MONEY_PLUS, "+");
                        label(layer, MONEY_MINUS, "\u{2013}");
                        slot(layer, MONEY_CAP, SpinnerSlot::Cap);
                    });
                });
            });
        });
}

/// Multiplies each quad's shape colour by `by`, keeping its alpha.
fn tint(quads: &mut [crate::ui_element_atlas::UiElementQuad], by: Color) {
    let by = by.to_srgba();
    for quad in quads {
        let c = quad.color.to_srgba();
        quad.color = Color::srgba(
            c.red * by.red,
            c.green * by.green,
            c.blue * by.blue,
            c.alpha,
        );
    }
}

/// One moneyctr text slot. Unlike the shared spinner style, the stepped
/// place is orange without a fill, edited places stay white, and `All` stays
/// white at the full cap; the cap line reads `/10 G` (17f frames 35-53).
fn money_slot(spin: &DigitSpinner, slot: SpinnerSlot) -> (String, Color) {
    let (text, _, _) = digit_spinner::slot_style(spin, slot, SpinnerUnit::Gil);
    match slot {
        SpinnerSlot::Cap => (format!("{text}{}", SpinnerUnit::Gil.suffix()), theme::TEXT),
        SpinnerSlot::Cell(i) if digit_spinner::cell_is_active(spin, i) => (text, MONEY_ACTIVE),
        _ => (text, theme::TEXT),
    }
}

fn spawn_coin(p: &mut ChildSpawnerCommands) {
    p.spawn((
        TradeCoin,
        Node {
            width: Val::Px(COIN_PX),
            height: Val::Px(COIN_PX),
            display: Display::None,
            ..default()
        },
        ImageNode::default(),
    ));
}

/// The partner section: name and gil, then the partner's 2x4 cells, which
/// never take the cursor (zdd10-player-trade a/71).
fn spawn_partner_box(p: &mut ChildSpawnerCommands, placeholder: &Handle<Image>) {
    // The reference draws the partner box as an unfocused window.
    let (mut n, bg, bd) = crate::hud::chrome::unfocused_menu_frame();
    n.width = Val::Px(GRID_BOX_PX);
    n.flex_direction = FlexDirection::Column;
    n.row_gap = Val::Px(2.0);
    n.display = Display::None;
    p.spawn((TradePartnerBox, n, bg, bd)).with_children(|b| {
        b.spawn(Node {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|r| {
            // The partner row has no gil bar, so the whole name shows, clipped
            // only at the gil amount.
            r.spawn(crate::hud::list_view::row_label_clip())
                .with_children(|clip| {
                    clip.spawn((
                        TradeText(TradeRole::PartnerName),
                        Text::new(""),
                        style::text_font(11.0),
                        TextColor(theme::TEXT),
                        TextLayout::no_wrap(),
                    ));
                });
            r.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|gil| {
                gil.spawn((
                    TradeText(TradeRole::PartnerGil),
                    Text::new(""),
                    style::text_font(12.0),
                    TextColor(theme::TEXT),
                    TextLayout::no_wrap(),
                ));
                spawn_coin(gil);
            });
        });
        b.spawn(Node {
            display: Display::Grid,
            grid_template_columns: RepeatedGridTrack::px(TRADE_COLS as u16, CELL_PX),
            column_gap: Val::Px(2.0),
            row_gap: Val::Px(2.0),
            ..default()
        })
        .with_children(|grid| {
            for i in 0..TRADE_SLOTS {
                grid.spawn((
                    Node {
                        width: Val::Px(CELL_PX),
                        height: Val::Px(CELL_PX),
                        border: UiRect::all(Val::Px(1.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BorderColor::all(theme::CELL_EDGE),
                    BackgroundColor(theme::CELL_BG),
                ))
                .with_children(|c| {
                    c.spawn((
                        TradePartnerArt(i),
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(-1.0),
                            top: Val::Px(-1.0),
                            ..default()
                        },
                    ));
                    c.spawn((
                        TradePartnerIcon(i),
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Px(CELL_PX - 4.0),
                            height: Val::Px(CELL_PX - 4.0),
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
                });
            }
        });
    });
}

/// The name colour: orange while that player's OK lock holds (a/16, b/16).
fn name_color(locked: bool) -> Color {
    if locked {
        PLACED_TINT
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

fn spawn_cell(
    p: &mut ChildSpawnerCommands,
    focus: TradeFocus,
    icon: Option<Handle<Image>>,
    width: f32,
) {
    p.spawn((
        TradeCell { focus },
        Node {
            width: Val::Px(width),
            height: Val::Px(match focus {
                TradeFocus::Gil => 18.0,
                _ => CELL_PX,
            }),
            border: UiRect::all(Val::Px(1.0)),
            // The gil amount sits at the field's right end (zdd10 a/10).
            justify_content: if focus == TradeFocus::Gil {
                JustifyContent::FlexEnd
            } else {
                JustifyContent::Center
            },
            padding: UiRect::right(Val::Px(if focus == TradeFocus::Gil { 4.0 } else { 0.0 })),
            align_items: AlignItems::Center,
            ..default()
        },
        BorderColor::all(theme::CELL_EDGE),
        BackgroundColor(theme::CELL_BG),
    ))
    .with_children(|c| {
        c.spawn((
            TradeArt(focus),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(-1.0),
                top: Val::Px(-1.0),
                ..default()
            },
        ));
        if let (Some(handle), TradeFocus::Slot(slot)) = (icon, focus) {
            c.spawn((
                TradeCellIcon(slot),
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Px(CELL_PX - 4.0),
                    height: Val::Px(CELL_PX - 4.0),
                    ..default()
                },
                ImageNode::new(handle),
            ));
        }
        // The reference's OK/Cancel buttons carry small captions (17f frame 15).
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

/// An item count sits in the cell's lower right, its digit ending 4 px in
/// from the focus frame's right edge and 3 px above its bottom
/// (artifacts/zdd21-player-trade-20261031 ref/21-meat.png).
fn count_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        right: Val::Px(-1.0),
        bottom: Val::Px(-3.0),
        ..default()
    }
}

/// Spawns the retail sprites of each cell once the menu DAT is readable:
/// the normal state, plus the focused state for OK and Cancel.
#[allow(clippy::type_complexity)]
pub(crate) fn load_trade_art(
    mut commands: Commands,
    atlas: Option<ResMut<crate::ui_element_atlas::UiElementAtlas>>,
    dat_root: Option<Res<crate::ui_element_atlas::UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    mut additive: Option<ResMut<Assets<crate::ui_element_atlas::UiAdditiveMaterial>>>,
    arts: Query<(Entity, &TradeArt, &ChildOf)>,
    loaded: Query<(), With<TradeArtLoaded>>,
    pointers: Query<(), With<TradePointer>>,
    mut coins: Query<(&mut ImageNode, &mut Node), (With<TradeCoin>, Without<TradeArt>)>,
    spinner_art: Query<Entity, (With<TradeSpinnerArt>, Without<TradeArtLoaded>)>,
    partner_arts: Query<(Entity, &TradePartnerArt, &ChildOf), Without<TradeArtLoaded>>,
) {
    let (Some(mut atlas), Some(dat_root)) = (atlas, dat_root) else {
        return;
    };
    if dat_root.0.is_none() {
        return;
    }
    for (art, &TradePartnerArt(slot), parent) in &partner_arts {
        let Some(mut quads) = atlas.ensure_element(KEYTOPS, CELL_ART, &dat_root, &mut images)
        else {
            break;
        };
        if slot == PARTNER_TINTED_SLOT {
            tint(&mut quads, FOCUS_TINT);
        }
        let quads = crate::ui_element_atlas::merge_flush_quads(quads, &mut images);
        commands
            .entity(parent.parent())
            .insert((BorderColor::all(Color::NONE), BackgroundColor(Color::NONE)));
        commands
            .entity(art)
            .insert(TradeArtLoaded)
            .with_children(|layer| {
                crate::ui_element_atlas::spawn_element_quads(layer, quads, additive.as_deref_mut())
            });
    }
    for (art, &TradeArt(focus), parent) in &arts {
        let cell = parent.parent();
        if loaded.contains(cell) {
            continue;
        }
        let variants: &[(&str, usize, bool)] = match focus {
            TradeFocus::Slot(_) => &[(KEYTOPS, CELL_ART, false), (KEYTOPS, CELL_ART, true)],
            TradeFocus::Ok => &[(KEYTOPS, OK_ART.0, false), (KEYTOPS, OK_ART.1, true)],
            TradeFocus::Cancel => &[
                (KEYTOPS, CANCEL_ART.0, false),
                (KEYTOPS, CANCEL_ART.1, true),
            ],
            TradeFocus::Gil => &[(NUMCTRL, GIL_ART, false), (NUMCTRL, GIL_ART, true)],
        };
        let mut groups = Vec::new();
        for &(list, index, focused) in variants {
            let Some(mut quads) = atlas.ensure_element(list, index, &dat_root, &mut images) else {
                break;
            };
            if focused && matches!(focus, TradeFocus::Slot(_) | TradeFocus::Gil) {
                tint(&mut quads, FOCUS_TINT);
            }
            groups.push((
                crate::ui_element_atlas::merge_flush_quads(quads, &mut images),
                focused,
            ));
        }
        if groups.len() != variants.len() {
            continue;
        }
        commands.entity(cell).insert(TradeArtLoaded);
        commands.entity(art).with_children(|layer| {
            for (quads, focused) in groups {
                layer
                    .spawn((
                        TradeArtVariant { focused },
                        Node {
                            position_type: PositionType::Absolute,
                            ..default()
                        },
                        Visibility::Inherited,
                    ))
                    .with_children(|v| {
                        crate::ui_element_atlas::spawn_element_quads(
                            v,
                            quads,
                            additive.as_deref_mut(),
                        )
                    });
            }
        });
    }
    for layer in &spinner_art {
        let art: Option<Vec<_>> = MONEY_ART
            .iter()
            .map(|&(group, x, y)| {
                let mut quads = atlas.ensure_element(NUMCTRL, group, &dat_root, &mut images)?;
                if group == GIL_ART {
                    tint(&mut quads, FOCUS_TINT);
                }
                Some((
                    crate::ui_element_atlas::merge_flush_quads(quads, &mut images),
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
                        .spawn(Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(x),
                            top: Val::Px(y),
                            ..default()
                        })
                        .with_children(|at| {
                            crate::ui_element_atlas::spawn_element_quads(
                                at,
                                quads,
                                additive.as_deref_mut(),
                            )
                        });
                }
            });
    }
    if pointers.is_empty() {
        if let Some((layer, ..)) = arts.iter().next() {
            for (list, side) in [(POINTER_FRAMED, false), (POINTER_SIDE, true)] {
                let groups: Option<Vec<_>> = (0..POINTER_FRAMES)
                    .map(|i| atlas.ensure_element(list, i, &dat_root, &mut images))
                    .collect();
                let Some(groups) = groups else {
                    continue;
                };
                commands
                    .spawn((
                        TradePointer { side },
                        Node {
                            position_type: PositionType::Absolute,
                            ..default()
                        },
                        // The arrow overhangs the next cell, which draws later.
                        GlobalZIndex(crate::hud::item_ui::WINDOW_Z + 1),
                        Visibility::Hidden,
                        ChildOf(layer),
                    ))
                    .with_children(|pointer| {
                        for (i, quads) in groups.into_iter().enumerate() {
                            pointer
                                .spawn((
                                    TradePointerFrame(i),
                                    Node {
                                        position_type: PositionType::Absolute,
                                        ..default()
                                    },
                                    Visibility::Hidden,
                                ))
                                .with_children(|f| {
                                    crate::ui_element_atlas::spawn_element_quads(
                                        f,
                                        quads,
                                        additive.as_deref_mut(),
                                    )
                                });
                        }
                    });
            }
        }
    }
    if let Some(coin) = atlas
        .ensure_element(KEYTOPS, COIN_ART, &dat_root, &mut images)
        .and_then(|quads| quads.into_iter().next())
    {
        for (mut image, mut node) in &mut coins {
            if node.display == Display::None {
                *image = ImageNode {
                    color: coin.color,
                    ..ImageNode::new(coin.image.clone())
                };
                node.display = Display::Flex;
            }
        }
    }
}

/// Moves the pointer that fits the focused cell under that cell's art and
/// steps its animation; the other pointer hides.
pub(crate) fn update_trade_pointer(
    mut commands: Commands,
    time: Res<Time>,
    trade: Res<TradeState>,
    arts: Query<(Entity, &TradeArt)>,
    mut pointers: Query<(Entity, &TradePointer, &ChildOf, &mut Visibility)>,
    mut frames: Query<(&TradePointerFrame, &mut Visibility), Without<TradePointer>>,
) {
    let layer = arts
        .iter()
        .find(|(_, art)| art.0 == trade.focus)
        .map(|(entity, _)| entity);
    let side = trade.focus == TradeFocus::Gil;
    for (pointer, kind, parent, mut visibility) in &mut pointers {
        let target = layer.filter(|_| trade.open && trade.cursor_shown() && kind.side == side);
        let want = match target {
            Some(layer) => {
                if parent.parent() != layer {
                    commands.entity(pointer).insert(ChildOf(layer));
                }
                Visibility::Inherited
            }
            None => Visibility::Hidden,
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    let step = (time.elapsed_secs() / POINTER_FRAME_SECS) as usize % POINTER_FRAMES;
    for (frame, mut visibility) in &mut frames {
        let want = if frame.0 == step {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

/// The help line while the pane is open (17f frames 15, 34, 64).
pub fn help_hint(trade: &TradeState) -> &'static str {
    if trade.selector.is_some() {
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
    )>,
    mut cell_q: Query<
        (
            &TradeCell,
            &mut BorderColor,
            &mut BackgroundColor,
            Has<TradeArtLoaded>,
        ),
        Without<TradeText>,
    >,
    mut variants: Query<(&TradeArtVariant, &ChildOf, &mut Visibility), Without<TradeRowBar>>,
    art_cells: Query<&ChildOf, With<TradeArt>>,
    mut text_q: Query<(&TradeText, &mut Text, &mut TextColor)>,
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
        return;
    }
    // The gil counter takes the detail box while a gil amount is being sized (17f 40).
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

    let cursor_on = |focus: TradeFocus| focus == trade.focus && trade.cursor_shown();
    let tinted = |focus: TradeFocus| trade.shows_focused_art(focus);
    for (variant, layer, mut visibility) in variants.iter_mut() {
        let focus = art_cells
            .get(layer.parent())
            .ok()
            .and_then(|cell| cell_q.get(cell.parent()).ok())
            .map(|(cell, ..)| cell.focus);
        let want = match (focus.is_some_and(tinted), variant.focused) {
            (true, true) | (false, false) => Visibility::Inherited,
            _ => Visibility::Hidden,
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    for (cell, mut border, mut bg, art) in cell_q.iter_mut() {
        let focused = cursor_on(cell.focus);
        // With retail art, focus shows through each cell's tinted variant
        // and the pointer's frame.
        let want_border = match (focused, art, cell.focus) {
            (true, false, _) => theme::CURSOR,
            (_, true, _) => Color::NONE,
            (false, false, _) => theme::CELL_EDGE,
        };
        if border.left != want_border {
            *border = BorderColor::all(want_border);
        }
        let want_bg = match (art, cell.focus) {
            (true, _) => Color::NONE,
            (false, TradeFocus::Gil) => GIL_FIELD_BG,
            (false, _) => theme::CELL_BG,
        };
        if bg.0 != want_bg {
            bg.0 = want_bg;
        }
    }

    let snap: &SceneSnapshot = &state.snapshot;
    let theirs = &snap.player_trade.theirs;
    // Retail art carries the OK/Cancel captions; the gil text keeps its "G" before the coin.
    let art_ready = |focus: TradeFocus| {
        cell_q
            .iter()
            .any(|(cell, _, _, art)| art && cell.focus == focus)
    };
    let (ok_art, cancel_art) = (art_ready(TradeFocus::Ok), art_ready(TradeFocus::Cancel));
    let rows = trade_item_rows(snap);
    let start = list_window_start(trade.picker);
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
    let shown = detail_item(&trade, &rows);
    let (detail_name, detail_rows) = match shown {
        Some(_) => crate::hud::item_ui::focus_detail(shown, None, snap, &dat_root, &mut icon_cache),
        None => (String::new(), Vec::new()),
    };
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
    let flags = crate::hud::item_ui::focus_flags(shown, &dat_root, &mut icon_cache);
    for mut badges in &mut badges_q {
        if badges.flags != flags {
            badges.flags = flags;
        }
    }

    for (bar, mut visibility) in bars.iter_mut() {
        let want = if trade.picker == Some(start + bar.0) && start + bar.0 < rows.len() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }

    for (tag, mut text, mut color) in text_q.iter_mut() {
        let (want, want_color) = match tag.0 {
            TradeRole::CellLabel(TradeFocus::Gil) => (format!("{} G", trade.gil), theme::TEXT),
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
                        PLACED_TINT
                    } else if !item.selectable {
                        theme::MUTED
                    } else {
                        // The cursor row keeps its colour over the bar (17f frame 68).
                        theme::TEXT
                    };
                    (name_of(item.item_no), color)
                }
                None => (String::new(), theme::TEXT),
            },
            TradeRole::CurrentGil => (
                format!("{} G", crate::hud::delivery::current_gil(snap)),
                theme::TEXT,
            ),
            TradeRole::OwnName if trade.player => (
                pane_name(&player_name(snap, None)),
                name_color(trade.self_locked),
            ),
            TradeRole::OwnName => (String::new(), theme::TEXT),
            TradeRole::PartnerName => (
                player_name(snap, Some(trade.target_id)),
                name_color(snap.player_trade.their_lock),
            ),
            TradeRole::PartnerGil => (format!("{} G", theirs[0].count), theme::TEXT),
            TradeRole::PartnerCount(i) => {
                let slot = &theirs[i + 1];
                (cell_count(slot.item_no, slot.count), theme::TEXT)
            }
            TradeRole::DetailName if shown_worn => {
                (detail_name.clone(), crate::hud::item_ui::EQUIPPED)
            }
            TradeRole::DetailName => (detail_name.clone(), theme::TITLE),
            TradeRole::DetailBody => (detail_rows.join("\n"), theme::TEXT),
            TradeRole::Spinner(slot) => match trade.selector.as_ref() {
                Some(spin) => money_slot(spin, slot),
                None => (String::new(), theme::TEXT),
            },
        };
        if **text != want {
            **text = want;
        }
        if color.0 != want_color {
            color.0 = want_color;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Gated on a retail install (self-skips): the trade pane's menu DAT
    /// groups resolve with the sizes the menu definition places them at.
    #[test]
    fn real_dat_trade_art_resolves() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dat_root = crate::ui_element_atlas::UiElementDatRoot(Some(std::sync::Arc::new(root)));
        let mut atlas = crate::ui_element_atlas::UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let mut quads = |list, index| {
            atlas
                .ensure_element(list, index, &dat_root, &mut images)
                .unwrap_or_else(|| panic!("{list}#{index} resolves"))
        };
        let cell = quads(KEYTOPS, CELL_ART);
        assert_eq!(cell.len(), 1);
        assert_eq!(cell[0].rect.size(), Vec2::splat(32.0));
        // Shadow, face, mark, then the caption glyphs.
        assert_eq!(quads(KEYTOPS, OK_ART.0).len(), 5);
        assert_eq!(quads(KEYTOPS, OK_ART.1).len(), 5);
        let cancel = quads(KEYTOPS, CANCEL_ART.0);
        assert_eq!(cancel.len(), 9);
        // Blend bytes `01 00 02 01` add over the frame; the drop shadow
        // (`01 00 01 01`) and the coin (blending off) do not.
        assert!(cell[0].additive);
        assert!(!cancel[0].additive && cancel[1..].iter().all(|q| q.additive));
        let gil = quads(NUMCTRL, GIL_ART);
        assert_eq!(gil.len(), 8);
        assert!(gil.iter().all(|q| q.additive));
        let coin = quads(KEYTOPS, COIN_ART);
        assert_eq!(coin.len(), 1);
        assert!(!coin[0].additive);
        // The eight pieces become one bar, so no rounding seam can open.
        let bar = crate::ui_element_atlas::merge_flush_quads(gil, &mut images);
        assert_eq!(bar.len(), 1);
        assert_eq!(bar[0].rect, Rect::new(-2.0, -2.0, 82.0, 14.0));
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

    /// Gated on a retail install (self-skips): partner cells take the own
    /// grid's cell art, only the first one tinted, and drop the fallback fill.
    #[test]
    fn real_dat_partner_cells_take_the_cell_art() {
        use bevy::ecs::system::RunSystemOnce;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut world = World::new();
        world.insert_resource(crate::ui_element_atlas::UiElementDatRoot(Some(
            std::sync::Arc::new(root),
        )));
        world.init_resource::<crate::ui_element_atlas::UiElementAtlas>();
        world.init_resource::<Assets<Image>>();
        let cells: Vec<_> = (0..2)
            .map(|slot| {
                let cell = world
                    .spawn((
                        BorderColor::all(theme::CELL_EDGE),
                        BackgroundColor(theme::CELL_BG),
                    ))
                    .id();
                let art = world.spawn((TradePartnerArt(slot), ChildOf(cell))).id();
                (cell, art)
            })
            .collect();
        world.run_system_once(load_trade_art).unwrap();
        let colour = |world: &mut World, art: Entity| {
            let quad = world.get::<Children>(art).expect("cell art spawned")[0];
            world.get::<ImageNode>(quad).map(|i| i.color)
        };
        for &(cell, art) in &cells {
            assert!(world.get::<TradeArtLoaded>(art).is_some());
            assert_eq!(world.get::<BackgroundColor>(cell).unwrap().0, Color::NONE);
        }
        let first = colour(&mut world, cells[0].1);
        let second = colour(&mut world, cells[1].1);
        assert_ne!(first, second, "only the first partner cell is tinted");
    }

    #[test]
    fn real_dat_pointer_groups_resolve() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dat_root = crate::ui_element_atlas::UiElementDatRoot(Some(std::sync::Arc::new(root)));
        let mut atlas = crate::ui_element_atlas::UiElementAtlas::default();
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
        let dat_root = crate::ui_element_atlas::UiElementDatRoot(Some(std::sync::Arc::new(root)));
        let mut atlas = crate::ui_element_atlas::UiElementAtlas::default();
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
        // 17f frame 41: `10` of a 10 gil cap, ones place stepped after editing tens.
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

    #[test]
    fn pointer_follows_focus_and_steps_its_frames() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(TradeState::open(1))
            .add_systems(Update, update_trade_pointer);
        let world = app.world_mut();
        let slot = world.spawn(TradeArt(TradeFocus::Slot(0))).id();
        let gil = world.spawn(TradeArt(TradeFocus::Gil)).id();
        let mut pointer = |side: bool| {
            let p = world
                .spawn((TradePointer { side }, Visibility::Hidden, ChildOf(slot)))
                .id();
            let frames: Vec<_> = (0..POINTER_FRAMES)
                .map(|i| {
                    world
                        .spawn((TradePointerFrame(i), Visibility::Hidden, ChildOf(p)))
                        .id()
                })
                .collect();
            (p, frames)
        };
        let (framed, frames) = pointer(false);
        let (side, _) = pointer(true);
        app.world_mut().resource_mut::<TradeState>().focus = TradeFocus::Slot(0);
        app.update();
        let vis = |app: &App, e: Entity| *app.world().get::<Visibility>(e).unwrap();
        assert_eq!(vis(&app, framed), Visibility::Inherited);
        assert_eq!(vis(&app, side), Visibility::Hidden);
        let shown = frames
            .iter()
            .filter(|&&f| vis(&app, f) == Visibility::Inherited)
            .count();
        assert_eq!(shown, 1, "one animation group at a time");

        app.world_mut().resource_mut::<TradeState>().focus = TradeFocus::Gil;
        app.update();
        app.update();
        assert_eq!(vis(&app, framed), Visibility::Hidden);
        assert_eq!(vis(&app, side), Visibility::Inherited);
        assert_eq!(app.world().get::<ChildOf>(side).unwrap().parent(), gil);

        app.world_mut().resource_mut::<TradeState>().picker = Some(0);
        app.update();
        assert_eq!(
            vis(&app, side),
            Visibility::Hidden,
            "the item list owns the cursor"
        );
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

    /// 17f frames 36-52 with 10 G: digit edits clamp to 0..10, Left past the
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

    /// 17f frames 64-74: Enter opens the list, a dim row is inert, a bright row
    /// lands in the slot, Enter on the filled slot reopens on it, Escape keeps it.
    #[test]
    fn item_list_places_and_reopens_on_the_placed_item() {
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
        assert_eq!(s.picker, Some(1), "reopens on the placed item");
        s.picker = None;
        assert!(s.slots[0].is_some());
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

    /// zdd.14.4 (artifacts/zdd14-4-nav-20261101/04-ok-up.png).
    #[test]
    fn ok_up_moves_to_gil() {
        let mut s = TradeState::open(1);
        s.focus = TradeFocus::Ok;
        focus_up(&mut s);
        assert_eq!(s.focus, TradeFocus::Gil);
    }

    /// 17f: Down from the gil field lands on OK, not on the first slot.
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

    fn lifecycle_app(target_id: u32) -> App {
        use crate::input_mode::InputMode;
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
            name_vis: None,
        });
        app.insert_resource(scene)
            .insert_resource(TradeState::open(target_id))
            .insert_resource(InputMode::TargetAction(Default::default()))
            .add_systems(Update, close_trade_on_lifecycle_loss);
        app.update();
        app
    }

    fn assert_closed_to_world(app: &App) {
        assert!(!app.world().resource::<TradeState>().open);
        assert!(matches!(
            app.world().resource::<crate::input_mode::InputMode>(),
            crate::input_mode::InputMode::World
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

    /// 17f frame 87: walking out of range closes the pane with the refusal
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
        match app.world().resource::<crate::input_mode::InputMode>() {
            crate::input_mode::InputMode::Menu(stack) => {
                let level = stack.current().unwrap();
                assert_eq!(
                    (level.kind, level.cursor),
                    (crate::input_mode::MenuKind::Root, 7)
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

    #[test]
    fn target_despawn_closes_the_pane() {
        let mut app = lifecycle_app(7);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .clear();
        app.update();
        assert_closed_to_world(&app);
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

    /// 17f frames 15, 34, 64: the help line follows the pane's sub-state.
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
