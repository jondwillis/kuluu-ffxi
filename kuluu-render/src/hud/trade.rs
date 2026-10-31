use bevy::prelude::*;
use kuluu_snapshot::SceneSnapshot;

use crate::hud::digit_spinner::{self, DigitSpinner, SpinnerUnit};
use crate::hud::item_meta::{self, ItemDetail, ItemStatic};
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
}

impl TradeState {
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

pub fn is_stackable(dat: Option<&ItemStatic>) -> bool {
    stack_size_of(dat) > 1
}

pub fn stack_size_of(dat: Option<&ItemStatic>) -> u16 {
    let _ = dat;
    1
}

#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum TradeIntent {
    Placement {
        slot: usize,
        item_no: Option<u16>,
        count: u16,
    },

    Gil {
        amount: u32,
    },

    Confirm {
        target_id: u32,
    },

    Cancel,
}

pub fn focus_up(state: &mut TradeState) {
    state.focus = match state.focus {
        TradeFocus::Gil => TradeFocus::Gil,
        TradeFocus::Slot(i) if i < TRADE_COLS => TradeFocus::Gil,
        TradeFocus::Slot(i) => TradeFocus::Slot(i - TRADE_COLS),
        TradeFocus::Ok => TradeFocus::Ok,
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

#[derive(Component)]
pub struct TradeTitle;

#[derive(Component, Clone, Copy)]
pub struct TradeCell {
    pub focus: TradeFocus,
}

#[derive(Component)]
pub struct TradeStatusLine;

/// One visible row of the inventory list.
#[derive(Component, Clone, Copy)]
pub struct TradeListRow(pub usize);

pub const TRADE_LIST_ROWS: usize = 10;

/// First list row to draw so the picker cursor stays visible.
pub fn list_window_start(cursor: Option<usize>) -> usize {
    cursor.map_or(0, |c| c.saturating_sub(TRADE_LIST_ROWS - 1))
}

const PANEL_WIDTH_PX: f32 = 300.0;

pub fn spawn_trade_window(mut commands: Commands) {
    commands
        .spawn((
            crate::components::InGameEntity,
            TradePanel,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(30.0),
                left: Val::Percent(40.0),
                width: Val::Px(PANEL_WIDTH_PX),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                display: Display::None,
                ..default()
            },
            ZIndex(25),
            BackgroundColor(theme::FRAME_BG),
            BorderColor::all(theme::FRAME_EDGE),
        ))
        .with_children(|p| {
            p.spawn((
                TradeTitle,
                Text::new("Trade"),
                style::text_font(15.0),
                TextColor(theme::TITLE),
            ));

            spawn_cell(p, TradeFocus::Gil, "Gil: 0");

            for row in 0..TRADE_ROWS {
                p.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(6.0),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                ))
                .with_children(|r| {
                    for col in 0..TRADE_COLS {
                        let slot = row * TRADE_COLS + col;
                        spawn_cell(r, TradeFocus::Slot(slot), "·");
                    }

                    let ctrl = if row == 0 {
                        (TradeFocus::Ok, "OK")
                    } else {
                        (TradeFocus::Cancel, "Cancel")
                    };
                    spawn_cell(r, ctrl.0, ctrl.1);
                });
            }

            for row in 0..TRADE_LIST_ROWS {
                p.spawn((
                    TradeListRow(row),
                    Text::new(""),
                    style::text_font(12.0),
                    TextColor(theme::TEXT),
                ));
            }

            p.spawn((
                TradeStatusLine,
                Text::new(""),
                style::text_font(12.0),
                TextColor(theme::MUTED),
            ));
        });
}

fn spawn_cell(p: &mut ChildSpawnerCommands, focus: TradeFocus, label: &str) {
    p.spawn((
        TradeCell { focus },
        Node {
            min_width: Val::Px(40.0),
            padding: UiRect::axes(Val::Px(4.0), Val::Px(2.0)),
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BorderColor::all(theme::CELL_EDGE),
        BackgroundColor(Color::NONE),
    ))
    .with_children(|c| {
        c.spawn((
            Text::new(label.to_string()),
            style::text_font(12.0),
            TextColor(theme::TEXT),
        ));
    });
}

#[allow(clippy::type_complexity)]
pub fn update_trade_window(
    state: Res<SceneState>,
    trade: Res<TradeState>,
    mut panel_q: Query<&mut Node, With<TradePanel>>,
    mut cell_q: Query<
        (
            &TradeCell,
            &mut BorderColor,
            &mut BackgroundColor,
            &Children,
        ),
        Without<TradePanel>,
    >,
    mut text_q: Query<&mut Text, (Without<TradeStatusLine>, Without<TradeListRow>)>,
    mut status_q: Query<&mut Text, (With<TradeStatusLine>, Without<TradeListRow>)>,
    mut list_q: Query<(&TradeListRow, &mut Text, &mut TextColor), Without<TradeStatusLine>>,
) {
    let Ok(mut panel) = panel_q.single_mut() else {
        return;
    };

    if !trade.open {
        if panel.display != Display::None {
            panel.display = Display::None;
        }
        return;
    }
    if panel.display == Display::None {
        panel.display = Display::Flex;
    }

    for (cell, mut border, mut bg, children) in cell_q.iter_mut() {
        let focused = cell.focus == trade.focus;

        let want_border = if focused {
            theme::CURSOR
        } else {
            theme::CELL_EDGE
        };
        if border.left != want_border {
            *border = BorderColor::all(want_border);
        }

        let want_bg = match cell.focus {
            TradeFocus::Slot(i) if trade.slots[i].is_some() => PLACED_TINT,
            _ => Color::NONE,
        };
        if bg.0 != want_bg {
            bg.0 = want_bg;
        }

        let want_text = cell_text(&trade, cell.focus);
        if let Some(child) = children.first() {
            if let Ok(mut text) = text_q.get_mut(*child) {
                if **text != want_text {
                    **text = want_text;
                }
            }
        }
    }

    let rows = trade_item_rows(&state.snapshot);
    let start = list_window_start(trade.picker);
    for (row, mut text, mut color) in list_q.iter_mut() {
        let index = start + row.0;
        let (want_text, want_color) = match rows.get(index) {
            Some(item) => {
                let cursor = trade.picker == Some(index);
                let color = if is_placed(&trade, item.inv_slot) {
                    PLACED_TINT
                } else if !item.selectable {
                    theme::MUTED
                } else if cursor {
                    theme::CURSOR
                } else {
                    theme::TEXT
                };
                let mark = if cursor { ">" } else { " " };
                (
                    format!("{mark}{}", crate::hud::auction::item_name(item.item_no)),
                    color,
                )
            }
            None => (String::new(), theme::TEXT),
        };
        if **text != want_text {
            **text = want_text;
        }
        if color.0 != want_color {
            color.0 = want_color;
        }
    }

    if let Ok(mut status) = status_q.single_mut() {
        let want = status_text(&trade, &state.snapshot);
        if **status != want {
            **status = want;
        }
    }
}

fn cell_text(trade: &TradeState, focus: TradeFocus) -> String {
    match focus {
        TradeFocus::Gil => format!("Gil: {}", trade.gil),
        TradeFocus::Ok => "OK".to_string(),
        TradeFocus::Cancel => "Cancel".to_string(),
        TradeFocus::Slot(i) => match trade.slots[i] {
            Some(item) if item.count > 1 => format!("#{} x{}", item.item_no, item.count),
            Some(item) => format!("#{}", item.item_no),
            None => "·".to_string(),
        },
    }
}

fn status_text(trade: &TradeState, _snapshot: &SceneSnapshot) -> String {
    if trade.picker.is_some() {
        return "Select an item.".to_string();
    }
    match &trade.selector {
        Some(spinner) => digit_spinner::slots()
            .map(|slot| digit_spinner::slot_style(spinner, slot, SpinnerUnit::Gil).0)
            .collect(),
        None => match trade.focus {
            TradeFocus::Slot(i) => match trade.slots[i] {
                Some(item) => crate::hud::auction::item_name(item.item_no),
                None => "Empty slot".to_string(),
            },
            TradeFocus::Gil => "Enter to edit gil".to_string(),
            TradeFocus::Ok => "Confirm trade".to_string(),
            TradeFocus::Cancel => "Cancel trade".to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        app.world_mut().resource_mut::<TradeState>().return_root_cursor = Some(7);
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
                assert_eq!((level.kind, level.cursor), (crate::input_mode::MenuKind::Root, 7));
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
