//! The Synthesis route of the Commands menu: the side menu, the crystal list,
//! the Synthesis window with its eight material slots, and History.
//!
//! The route owner in the native client publishes the menu pages, routes the
//! keys and fills [`SynthesisScreen`]; this module holds the selection rules
//! and draws the pages. The observed reference flow and its open questions
//! are in docs/synthesis-observations.md.

use crate::hud::window_pane::WindowPane;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_snapshot::SceneSnapshot;

use super::catalogue_layout::{CatalogueChatAnchor, CatalogueLayoutPlugin};
use super::chrome::{menu_frame, unfocused_menu_frame, PanelChrome};
use super::detail_badges::{spawn_title_row, BadgeInput, DetailBadges, TitleInset};
use super::detail_line_fit::FitDetailTitle;
use super::exchange_panes;
use super::item_dat_root::{ItemDatRoot, ItemIconCache};
use super::item_screen::{
    add_detail_icon_plates, detail_body_text, detail_card_text, detail_columns_frame,
    spawn_detail_columns, KeptEmptyPlate,
};
use super::item_ui::{self, set_icon, transparent_placeholder};
use super::layout::{HudPlace, HudRegion};
use super::list_view::{self, ListViewport, LIST_ROWS};
use super::menu_cell_art::{self, MenuCellArt, MenuCellCursor, MenuCellFocus};
use super::menu_list::{self, MenuList, MenuListPlugin, MenuListRow, MenuListSet};
use super::menu_navigation::{MenuNavigationSet, MenuPageId, MenuRoute};
use super::stack_count::{self, StackCount, StackCountPart};
use super::style::{self, space, text_size, theme, Length};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_hints::HintText;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::row_budget::{BudgetCard, BudgetFixed, BudgetFrame, BudgetSlot, RowBudget};

pub const ROOT_HELP: &str = "View the list of synthesis-related options.";
/// The side menu's title and the help-bar title of the Synthesis window.
pub const MENU_TITLE: &str = "Synthesis";
pub const CRYSTAL_SYNTHESIS: &str = "Crystal Synthesis";
pub const CRYSTAL_SYNTHESIS_HELP: &str = "Expend crystals and synthesize items.";
pub const HISTORY: &str = "History";
pub const HISTORY_HELP: &str = "View the list of previously synthesized items.";
/// The help-bar title of the crystal list and of the material list.
pub const ITEMS_TITLE: &str = "Items";
pub const CRYSTALS_HELP: &str = kuluu_snapshot::prompt_text::SELECT_AN_ITEM;
pub const GRID_HELP: &str = "Select the items you wish to synthesize.";
pub const MATERIALS_HELP: &str = "Select materials for synthesis.";
pub const QUANTITY_TITLE: &str = "No. of Items";
pub const QUANTITY_HELP: &str = "Set the number of items.";
pub const CANCEL_HELP: &str = "Cancel.";
pub const OK_HELP: &str = "Synthesize this combination of items.";
pub const OPTIONS_TITLE: &str = "Options";
/// The key hint under the Options title.
pub const OPTIONS_HINT: HintText = HintText::Window("Synthesis Options");
/// The History window's option rows, which mark and unmark the recipe under the list cursor.
pub const OPTION_ROWS: [&str; 2] = ["Favorite", "Unfavorite"];
/// The row of [`OPTION_ROWS`] that sets the mark.
pub const OPTION_FAVORITE: usize = 0;
/// What stands at the end of a marked History row.
const FAVORITE_MARK: &str = "\u{2605}";

pub const SLOT_COLS: usize = 4;
pub const SLOTS: usize = 8;

/// The red cross over a crystal or material the bag cannot supply.
const MISSING_CROSS: Color = theme::DANGER;
/// The opacity of the veil over a dim OK button.
const DIM_VEIL_ALPHA: f32 = 0.55;
const LIST_WIDTH: Length = Length::points(182.0);
const DETAIL_WIDTH: Length = Length::points(366.0);
const CELL: Length = Length::points(exchange_panes::CELL_PX);
const ROW_ICON: Length = Length::points(list_view::ROW_ICON_PX);
/// Points from one list row's top to the next. The rows touch, as in the reference
/// (docs/synthesis-observations.md).
const ROW_PITCH_PX: f32 = list_view::ROW_HEIGHT_PX;

/// A page of the Synthesis route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynthesisPage {
    /// The side menu with Crystal Synthesis and History.
    Root,
    Crystals,
    /// The Synthesis window opened on one crystal.
    Grid,
    History,
}

impl SynthesisPage {
    const ALL: [Self; 4] = [Self::Root, Self::Crystals, Self::Grid, Self::History];

    pub fn id(self) -> MenuPageId {
        match self {
            Self::Root => MenuPageId::ROOT,
            Self::Crystals => MenuPageId(1),
            Self::Grid => MenuPageId(2),
            Self::History => MenuPageId(3),
        }
    }

    pub fn kind(self) -> MenuKind {
        MenuKind::Provided {
            route: MenuRoute::Synthesis,
            page: self.id(),
        }
    }

    pub fn of(kind: MenuKind) -> Option<Self> {
        let MenuKind::Provided {
            route: MenuRoute::Synthesis,
            page,
        } = kind
        else {
            return None;
        };
        Self::ALL
            .into_iter()
            .find(|candidate| candidate.id() == page)
    }

    /// The Synthesis page that has input, and its cursor.
    pub fn current(mode: Option<&InputMode>) -> Option<(Self, usize)> {
        let InputMode::Menu(stack) = mode? else {
            return None;
        };
        let level = stack.current()?;
        Some((Self::of(level.kind)?, level.cursor))
    }
}

/// The crystals the server accepts for a synthesis: the eight elemental
/// crystals, the dark cluster and the two HQ crystal families
/// (vendor/server/sql/item_basic.sql ids).
pub fn is_crystal(item_no: u16) -> bool {
    matches!(item_no, 4096..=4103 | 4111 | 4238..=4245 | 6506..=6513)
}

/// The word beside the crystal icon. Only the observed crystals have one:
/// Fire "Heat", Wind "Carve" and Lightning "Split".
pub fn action_word(crystal: u16) -> Option<&'static str> {
    match crystal {
        4096 => Some("Heat"),
        4098 => Some("Carve"),
        4100 => Some("Split"),
        _ => None,
    }
}

/// One main-bag stack, in bag order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BagRow {
    pub index: u8,
    pub item_no: u16,
    pub quantity: u32,
    /// Equipped or otherwise reserved: the row is dim and ignores Enter.
    pub locked: bool,
}

/// The main bag without gil, in bag order.
pub fn bag_rows(snapshot: &SceneSnapshot) -> Vec<BagRow> {
    snapshot
        .inventory_main()
        .iter()
        .filter(|item| {
            item.index != 0 && item.item_no != 0 && item.item_no != ffxi_proto::map::GIL_ITEM_NO
        })
        .map(|item| BagRow {
            index: item.index,
            item_no: item.item_no,
            quantity: item.quantity,
            locked: item.locked,
        })
        .collect()
}

/// Puts bag rows in the Items window's display order. Slots missing from
/// `order` follow in slot order.
pub fn sort_bag_rows(rows: &mut [BagRow], order: &[u8]) {
    if order.is_empty() {
        return;
    }
    rows.sort_by_key(|row| {
        order
            .iter()
            .position(|&slot| slot == row.index)
            .unwrap_or(usize::MAX)
    });
}

/// Where a cursor sits in the Synthesis window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridFocus {
    Slot(usize),
    Ok,
    Cancel,
}

impl GridFocus {
    pub fn up(self) -> Self {
        match self {
            Self::Slot(i) if i >= SLOT_COLS => Self::Slot(i - SLOT_COLS),
            Self::Cancel => Self::Ok,
            other => other,
        }
    }

    pub fn down(self) -> Self {
        match self {
            Self::Slot(i) if i + SLOT_COLS < SLOTS => Self::Slot(i + SLOT_COLS),
            Self::Ok => Self::Cancel,
            other => other,
        }
    }

    pub fn left(self) -> Self {
        match self {
            Self::Slot(i) if i % SLOT_COLS > 0 => Self::Slot(i - 1),
            Self::Ok => Self::Slot(SLOT_COLS - 1),
            Self::Cancel => Self::Slot(SLOTS - 1),
            other => other,
        }
    }

    /// Right from the fourth slot reaches OK, and from the eighth Cancel.
    pub fn right(self) -> Self {
        match self {
            Self::Slot(i) if i % SLOT_COLS < SLOT_COLS - 1 => Self::Slot(i + 1),
            Self::Slot(i) if i < SLOT_COLS => Self::Ok,
            Self::Slot(_) => Self::Cancel,
            other => other,
        }
    }
}

/// One material in a slot: `count` units of the stack in main-bag slot `index`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub index: u8,
    pub item_no: u16,
    /// Units of the stack the slot holds; a stack above one asks the count
    /// control first.
    pub count: u8,
}

/// The Synthesis window opened on one crystal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SynthesisGrid {
    pub crystal: BagRow,
    pub slots: [Option<Placed>; SLOTS],
    pub focus: GridFocus,
    /// The material list's cursor while it has the hand.
    pub picker: Option<usize>,
    /// The list row the hand last rested on. The list reopens there, on the
    /// page it showed, as the reference does.
    pub picker_memory: usize,
    /// Some while the count control (No. of Items) has the hand.
    pub quantity: Option<StackCount>,
    pub viewport: ListViewport,
    /// Rows of the material list that stand clear of the chat log, from its
    /// [`RowBudget`].
    pub page_rows: usize,
}

impl SynthesisGrid {
    /// The window opens with the first slot focused and every slot empty.
    pub fn open(crystal: BagRow) -> Self {
        Self {
            crystal,
            slots: [None; SLOTS],
            focus: GridFocus::Slot(0),
            picker: None,
            picker_memory: 0,
            quantity: None,
            viewport: ListViewport::default(),
            page_rows: LIST_ROWS,
        }
    }

    fn placed_units(&self, index: u8) -> u32 {
        self.slots
            .iter()
            .flatten()
            .filter(|p| p.index == index)
            .map(|p| u32::from(p.count))
            .sum()
    }

    /// Units the slots other than the focused one hold, of any stack.
    fn units_elsewhere(&self) -> u32 {
        let GridFocus::Slot(slot) = self.focus else {
            return 0;
        };
        self.slots
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != slot)
            .flat_map(|(_, placed)| placed)
            .map(|p| u32::from(p.count))
            .sum()
    }

    /// Whether a list row is bright: not reserved, not the chosen crystal,
    /// and with a unit left that no slot holds.
    pub fn selectable(&self, row: &BagRow) -> bool {
        !row.locked
            && row.index != self.crystal.index
            && self.placed_units(row.index) < row.quantity
    }

    pub fn is_placed(&self, index: u8) -> bool {
        self.placed_units(index) > 0
    }

    /// Enter on a slot moves the hand to the list row it last rested on, the
    /// first row on a first visit.
    pub fn open_picker(&mut self) {
        if matches!(self.focus, GridFocus::Slot(_)) {
            self.picker = Some(self.picker_memory);
        }
    }

    /// Up and Down move one row and do not wrap.
    pub fn picker_step(&mut self, total: usize, down: bool) {
        if let Some(cursor) = self.picker.as_mut() {
            *cursor = list_view::step_cursor(*cursor, total, down);
            self.viewport.follow_rows(*cursor, total, self.page_rows);
            self.picker_memory = *cursor;
        }
    }

    /// Right pages the list down and Left pages it up.
    pub fn picker_page(&mut self, total: usize, forward: bool) {
        if let Some(cursor) = self.picker.as_mut() {
            *cursor = if forward {
                (*cursor + self.page_rows).min(total.saturating_sub(1))
            } else {
                cursor.saturating_sub(self.page_rows)
            };
            self.viewport.page_by(forward, total, self.page_rows);
            self.viewport.follow_rows(*cursor, total, self.page_rows);
            self.picker_memory = *cursor;
        }
    }

    /// Enter on a bright row puts one unit in the focused slot and returns
    /// the hand to that slot. A stack of several units opens the count
    /// control instead. A dim row keeps the list and the cursor.
    pub fn picker_confirm(&mut self, rows: &[BagRow]) {
        let (Some(cursor), GridFocus::Slot(slot)) = (self.picker, self.focus) else {
            return;
        };
        let Some(row) = rows.get(cursor) else {
            return;
        };
        if !self.selectable(row) {
            return;
        }
        let in_other_slots = self
            .slots
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != slot)
            .flat_map(|(_, placed)| placed)
            .filter(|p| p.index == row.index)
            .map(|p| u32::from(p.count))
            .sum::<u32>();
        // The request carries one entry per unit, so the slots together hold
        // at most the eight the request has room for.
        let room = (SLOTS as u32).saturating_sub(self.units_elsewhere());
        let available = row.quantity.saturating_sub(in_other_slots).min(room);
        if available > 1 {
            self.quantity = Some(StackCount::new(available));
            return;
        }
        self.place(slot, row, 1);
    }

    fn place(&mut self, slot: usize, row: &BagRow, count: u8) {
        self.slots[slot] = Some(Placed {
            index: row.index,
            item_no: row.item_no,
            count,
        });
        self.picker = None;
        self.quantity = None;
    }

    /// Enter on the count control puts the chosen count in the focused slot.
    pub fn quantity_confirm(&mut self, rows: &[BagRow]) {
        let (Some(count), Some(cursor), GridFocus::Slot(slot)) =
            (self.quantity, self.picker, self.focus)
        else {
            return;
        };
        let Some(row) = rows.get(cursor) else {
            return;
        };
        let chosen = u8::try_from(count.value).unwrap_or(u8::MAX);
        self.place(slot, row, chosen);
    }

    /// Escape on the count control returns the hand to the slot grid and
    /// places nothing (observed 2026-12-01).
    pub fn quantity_cancel(&mut self) {
        self.quantity = None;
        self.picker = None;
    }

    /// The filled slots in slot order, as (item id, main-bag slot) pairs,
    /// one pair for each unit.
    pub fn materials(&self) -> Vec<(u16, u8)> {
        self.slots
            .iter()
            .flatten()
            .flat_map(|placed| {
                std::iter::repeat_n((placed.item_no, placed.index), usize::from(placed.count))
            })
            .collect()
    }

    /// The help-bar title and hint.
    pub fn help(&self) -> (&'static str, &'static str) {
        if self.quantity.is_some() {
            return (QUANTITY_TITLE, QUANTITY_HELP);
        }
        if self.picker.is_some() {
            return (ITEMS_TITLE, MATERIALS_HELP);
        }
        let hint = match self.focus {
            GridFocus::Slot(_) => GRID_HELP,
            GridFocus::Ok => OK_HELP,
            GridFocus::Cancel => CANCEL_HELP,
        };
        (MENU_TITLE, hint)
    }
}

/// The item a broken synthesis leaves.
const MANGLED_MESS: u16 = 29695;

/// How many recipes History holds.
pub const HISTORY_ROWS: usize = 10;

/// One History row: the product and the recipe that made it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Recipe {
    pub product: u16,
    /// The grade of the result that named the product.
    pub grade: i8,
    /// The code of the latest result. No drawing reads it; the saved list keeps it.
    pub result: u8,
    /// Favorite marked the row. A full History drops no marked row.
    pub favorite: bool,
    pub crystal: u16,
    pub materials: [u16; SLOTS],
}

impl Recipe {
    /// Whether a row keeps its product when the same recipe gives `latest`. The row shows the
    /// product of the lowest grade, and no broken result takes its place.
    fn outlasts(&self, latest: &Recipe) -> bool {
        self.product != MANGLED_MESS
            && (latest.grade < 0 || (self.grade >= 0 && latest.grade > self.grade))
    }
}

/// Adds a made recipe at the top of History
/// (docs/charts/ui-menus-window-key-panes.md#synthesis-history-options).
pub fn record_history(history: &mut Vec<Recipe>, mut recipe: Recipe) {
    if !take_repeat(history, &mut recipe) && history.len() >= HISTORY_ROWS {
        let Some(oldest) = history.iter().rposition(|existing| !existing.favorite) else {
            return;
        };
        history.remove(oldest);
    }
    history.insert(0, recipe);
}

/// Adds a saved recipe at the foot of History. A row of the same recipe leaves its place and
/// merges into it.
pub fn append_history(history: &mut Vec<Recipe>, mut recipe: Recipe) {
    take_repeat(history, &mut recipe);
    history.push(recipe);
}

/// Removes the row of the same recipe and merges it into `recipe`; `false` when there is none.
fn take_repeat(history: &mut Vec<Recipe>, recipe: &mut Recipe) -> bool {
    let repeat = history.iter().position(|existing| {
        (existing.crystal, existing.materials) == (recipe.crystal, recipe.materials)
    });
    let Some(at) = repeat else {
        return false;
    };
    let existing = history.remove(at);
    let (favorite, result) = (existing.favorite || recipe.favorite, recipe.result);
    if existing.outlasts(recipe) {
        *recipe = existing;
    }
    recipe.favorite = favorite;
    recipe.result = result;
    true
}

/// How the bag supplies one recipe: the stacks each part would come from,
/// and the parts it cannot supply.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecipePlan {
    pub crystal: Option<u8>,
    pub crystal_missing: bool,
    pub materials: [Option<(u16, u8)>; SLOTS],
    pub missing: [bool; SLOTS],
}

impl RecipePlan {
    /// OK is lit only when every part has a unit in the bag.
    pub fn ready(&self) -> bool {
        !self.crystal_missing && !self.missing.iter().any(|&missing| missing)
    }

    pub fn request_materials(&self) -> Vec<(u16, u8)> {
        self.materials.iter().flatten().copied().collect()
    }
}

/// Assigns each part of `recipe` a unit from the bag, in bag order, crystal
/// first. Reserved stacks supply nothing.
pub fn plan(recipe: &Recipe, rows: &[BagRow]) -> RecipePlan {
    let mut left: Vec<(BagRow, u32)> = rows
        .iter()
        .filter(|row| !row.locked)
        .map(|row| (*row, row.quantity))
        .collect();
    let mut take = |item_no: u16| {
        left.iter_mut()
            .find(|(row, remaining)| row.item_no == item_no && *remaining > 0)
            .map(|(row, remaining)| {
                *remaining -= 1;
                row.index
            })
    };
    let crystal = take(recipe.crystal);
    let mut out = RecipePlan {
        crystal,
        crystal_missing: crystal.is_none(),
        ..Default::default()
    };
    for (slot, &item_no) in recipe.materials.iter().enumerate() {
        if item_no == 0 {
            continue;
        }
        match take(item_no) {
            Some(index) => out.materials[slot] = Some((item_no, index)),
            None => out.missing[slot] = true,
        }
    }
    out
}

/// What the Synthesis route owner shows, written by that owner.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct SynthesisScreen {
    /// The main bag's capacity, the crystal list's counter denominator.
    pub capacity: usize,
    pub rows: Vec<BagRow>,
    pub grid: Option<SynthesisGrid>,
    pub history: Vec<Recipe>,
    /// The character whose saved list `history` holds; `None` until it is read.
    pub history_char: Option<u32>,
    /// Some while the History grid has the cursor after Enter on a row.
    pub history_focus: Option<GridFocus>,
    /// The cursor row of the Options box while the box has the keys.
    pub history_options: Option<usize>,
    /// The row the box opens on: the one it had when it last gave the keys back.
    pub history_option_row: usize,
}

impl SynthesisScreen {
    pub fn crystals(&self) -> Vec<BagRow> {
        self.rows
            .iter()
            .filter(|row| is_crystal(row.item_no))
            .copied()
            .collect()
    }

    /// The History hint on a row that makes `product`; `None` when there is no recipe.
    pub fn history_help(&self, product: Option<&str>) -> String {
        match (self.history_options, self.history_focus) {
            (Some(row), _) => product.map_or_else(String::new, |product| {
                if row == OPTION_FAVORITE {
                    format!("Register {product} as a favorite synthesis item.")
                } else {
                    format!("No longer have {product} recognized as a favorite synthesis item.")
                }
            }),
            (None, Some(GridFocus::Cancel)) => CANCEL_HELP.into(),
            (None, _) => OK_HELP.into(),
        }
    }

    /// Gives the keys of the History list to its Options box.
    pub fn open_history_options(&mut self) {
        self.history_options = Some(self.history_option_row);
    }

    /// Gives the keys of the Options box back to the History list.
    pub fn close_history_options(&mut self) {
        if let Some(row) = self.history_options.take() {
            self.history_option_row = row;
        }
    }

    /// Puts the History cursor back on the list, as when the window closes.
    pub fn reset_history_cursor(&mut self) {
        self.history_focus = None;
        self.history_options = None;
        self.history_option_row = OPTION_FAVORITE;
    }
}

/// Inserted by [`SynthesisPresentationPlugin`]. The route owner publishes its
/// feature-owned pages only while this exists.
#[derive(Resource)]
pub struct SynthesisPresentationReady;

pub struct SynthesisPresentationPlugin;

impl Plugin for SynthesisPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(menu_cell_art::MenuCellArtPlugin);
        }
        if !app.is_plugin_added::<CatalogueLayoutPlugin>() {
            app.add_plugins(CatalogueLayoutPlugin);
        }
        if !app.is_plugin_added::<MenuListPlugin>() {
            app.add_plugins(MenuListPlugin);
        }
        add_detail_icon_plates(app);
        list_view::add_scroll_grip(app);
        app.insert_resource(SynthesisPresentationReady)
            .init_resource::<SynthesisScreen>()
            .init_resource::<CrystalViewport>()
            .add_systems(
                Update,
                (
                    spawn_surfaces,
                    place_crystal_card,
                    (
                        fit_material_page,
                        drag_list_grip,
                        update_crystal_list,
                        update_window,
                        update_pane_input,
                        update_scrollbar,
                    )
                        .chain(),
                    draw_history_options.before(MenuListSet),
                )
                    .chain()
                    .after(MenuNavigationSet::Presentation)
                    .before(super::chrome::apply_panel_chrome),
            );
    }
}

/// First drawn row of the crystal list or History.
#[derive(Resource, Default)]
struct CrystalViewport(ListViewport);

#[derive(Component)]
struct CrystalSurface;

/// The crystal list's description card, at the foot of the screen.
#[derive(Component)]
struct CrystalCard;

#[derive(Component)]
struct SynthScrollTrack;

#[derive(Component)]
struct SynthScrollThumb;

#[derive(Component)]
struct WindowSurface;

#[derive(Component)]
struct OptionsBox;

/// The list of [`OPTION_ROWS`] in the Options box.
#[derive(Component)]
struct HistoryOptions;

/// A text node of the count control.
#[derive(Component, Clone, Copy)]
struct SynthCount(StackCountPart);

/// The count control's box, left of the item card while a count is set.
#[derive(Component)]
struct QuantityBox;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum SynthText {
    RowName(usize),
    RowCount(usize),
    Word,
    SlotCount(usize),
    SlotCross(usize),
    CrystalCross,
    DetailName,
    DetailBody,
}

#[derive(Component, Clone, Copy)]
struct RowBar(usize);

#[derive(Component, Clone, Copy)]
struct RowIcon(usize);

#[derive(Component, Clone, Copy)]
struct SlotIcon(usize);

#[derive(Component)]
struct HeaderIcon;

#[derive(Component)]
struct DetailIcon;

/// The badge row on the item card's name line.
#[derive(Component)]
struct SynthDetailBadges;

#[derive(Component, Clone, Copy)]
struct Cell(GridFocus);

#[derive(Component)]
struct OkVeil;

fn spawn_surfaces(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    mut images: Option<ResMut<Assets<Image>>>,
    crystal: Query<Entity, With<CrystalSurface>>,
    window: Query<Entity, With<WindowSurface>>,
) {
    let page = SynthesisPage::current(mode.as_deref()).map(|(page, _)| page);
    let want_crystal = page == Some(SynthesisPage::Crystals);
    let want_window = matches!(page, Some(SynthesisPage::Grid | SynthesisPage::History));
    if !want_crystal {
        crystal.iter().for_each(|e| commands.entity(e).despawn());
    }
    if !want_window {
        window.iter().for_each(|e| commands.entity(e).despawn());
    }
    let placeholder = images
        .as_deref_mut()
        .map(transparent_placeholder)
        .unwrap_or_default();
    if want_crystal && crystal.is_empty() {
        spawn_crystal_surface(&mut commands, &placeholder);
    }
    if want_window && window.is_empty() {
        spawn_window_surface(&mut commands, &placeholder);
    }
}

fn place_crystal_card(
    chat: Res<CatalogueChatAnchor>,
    mut cards: Query<&mut HudPlace, With<CrystalCard>>,
) {
    for mut place in &mut cards {
        place.set_if_neq(HudPlace::at(chat.foot_region()));
    }
}

fn text(role: SynthText, size: style::Length, color: Color) -> impl Bundle {
    (
        role,
        Text::new(""),
        style::text_font(size),
        TextColor(color),
        TextLayout::no_wrap(),
    )
}

fn spawn_rows(list: &mut ChildSpawnerCommands, placeholder: &Handle<Image>) {
    for slot in 0..LIST_ROWS {
        list_view::spawn_compact_item_row(
            list,
            placeholder.clone(),
            (),
            RowBar(slot),
            RowIcon(slot),
            SynthText::RowCount(slot),
            SynthText::RowName(slot),
        )
        .insert(BudgetSlot(slot));
    }
}

/// The window's two panes; the one without input draws the translucent body.
#[derive(Component)]
struct GridPane;

#[derive(Component)]
struct ListPane;

fn spawn_detail(
    parent: &mut ChildSpawnerCommands,
    placeholder: &Handle<Image>,
    width: Length,
    frame: (Node, BackgroundColor, (BorderColor, PanelChrome)),
) {
    let (mut card, ..) = detail_columns_frame();
    card.width = width.val();
    card.display = Display::Flex;
    // The window picks the focused or unfocused chrome.
    let (_, fill, border) = frame;
    parent.spawn((card, fill, border)).with_children(|card| {
        spawn_detail_columns(
            card,
            (
                DetailIcon,
                ImageNode::new(placeholder.clone()),
                KeptEmptyPlate(true),
            ),
            |lines| {
                spawn_title_row(lines, TitleInset::CARD, SynthDetailBadges, |title| {
                    title.spawn((
                        detail_card_text(SynthText::DetailName),
                        FitDetailTitle,
                        TextLayout::no_wrap(),
                    ));
                });
                lines.spawn(detail_body_text(SynthText::DetailBody));
            },
        );
    });
}

fn spawn_crystal_surface(commands: &mut Commands, placeholder: &Handle<Image>) {
    commands
        .spawn((
            CrystalSurface,
            RowBudget::new(LIST_ROWS, ROW_PITCH_PX),
            super::item_screen::CoversCompassClock,
            HudPlace::at(HudRegion::LeftStack),
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: space::GUTTER.times(3.0).val(),
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|root| {
            let (mut list, fill, border) = menu_frame();
            list.width = LIST_WIDTH.val();
            list.flex_direction = FlexDirection::Column;
            list.padding = list_padding();
            list.row_gap = Val::ZERO;
            root.spawn((
                WindowPane::SynthesisHistory,
                list,
                fill,
                border,
                BudgetFrame,
            ))
            .with_children(|rows| {
                spawn_rows(rows, placeholder);
                spawn_list_scrollbar(rows);
            });
        });
    // The card stands apart from the list; `place_crystal_card` moves it.
    commands
        .spawn((
            CrystalSurface,
            CrystalCard,
            BudgetCard,
            super::item_screen::CoversCompassClock,
            HudPlace::at(HudRegion::OnChat),
            Node::default(),
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|root| spawn_detail(root, placeholder, DETAIL_WIDTH, menu_frame()));
}

fn spawn_list_scrollbar(list: &mut ChildSpawnerCommands) {
    list.spawn(list_view::scrollbar_dock())
        .with_children(|dock| {
            list_view::spawn_scrollbar(dock, SynthScrollTrack, SynthScrollThumb);
        });
}

fn list_padding() -> UiRect {
    UiRect::axes(
        space::GUTTER.times(1.5).val(),
        space::GUTTER.times(2.0).val(),
    )
}

fn spawn_cell(parent: &mut ChildSpawnerCommands, focus: GridFocus, placeholder: &Handle<Image>) {
    let node = match focus {
        GridFocus::Slot(_) => exchange_panes::cell_node(),
        _ => exchange_panes::button_node(),
    };
    let art = match focus {
        GridFocus::Slot(_) => MenuCellArt::Slot,
        GridFocus::Ok => MenuCellArt::Ok,
        GridFocus::Cancel => MenuCellArt::Cancel,
    };
    menu_cell_art::spawn_menu_cell(parent, Cell(focus), art, node, |cell| match focus {
        GridFocus::Slot(slot) => {
            cell.spawn((
                SlotIcon(slot),
                Node {
                    position_type: PositionType::Absolute,
                    width: CELL.plus(space::GUTTER.times(-2.0)).val(),
                    height: CELL.plus(space::GUTTER.times(-2.0)).val(),
                    ..default()
                },
                ImageNode::new(placeholder.clone()),
            ));
            cell.spawn((
                text(SynthText::SlotCount(slot), text_size::VALUE, theme::TEXT),
                Node {
                    position_type: PositionType::Absolute,
                    right: space::GUTTER.times(-0.5).val(),
                    bottom: space::GUTTER.times(-1.5).val(),
                    ..default()
                },
            ));
            cell.spawn((
                text(SynthText::SlotCross(slot), text_size::NAME, MISSING_CROSS),
                Node {
                    position_type: PositionType::Absolute,
                    left: space::GUTTER.val(),
                    top: Val::ZERO,
                    ..default()
                },
            ));
        }
        GridFocus::Ok => {
            cell.spawn((
                OkVeil,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::ZERO,
                    right: Val::ZERO,
                    top: Val::ZERO,
                    bottom: Val::ZERO,
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(Color::BLACK.with_alpha(DIM_VEIL_ALPHA)),
            ));
        }
        GridFocus::Cancel => {}
    });
}

fn spawn_window_surface(commands: &mut Commands, placeholder: &Handle<Image>) {
    commands
        .spawn((
            WindowSurface,
            RowBudget::new(LIST_ROWS, ROW_PITCH_PX),
            super::item_screen::CoversCompassClock,
            HudPlace::at(HudRegion::LeftStack),
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: space::GUTTER.times(3.0).val(),
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|root| {
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: space::GUTTER.val(),
                ..default()
            })
            .with_children(|upper| {
                upper
                    .spawn((GridPane, exchange_panes::pane(menu_frame())))
                    .with_children(|grid| {
                        grid.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: space::GUTTER.times(2.0).val(),
                            ..default()
                        })
                        .with_children(|header| {
                            header
                                .spawn(Node {
                                    width: ROW_ICON.val(),
                                    height: ROW_ICON.val(),
                                    ..default()
                                })
                                .with_children(|icon| {
                                    icon.spawn((
                                        HeaderIcon,
                                        Node {
                                            width: Val::Percent(100.0),
                                            height: Val::Percent(100.0),
                                            ..default()
                                        },
                                        ImageNode::new(placeholder.clone()),
                                    ));
                                    icon.spawn((
                                        text(
                                            SynthText::CrystalCross,
                                            text_size::NAME,
                                            MISSING_CROSS,
                                        ),
                                        Node {
                                            position_type: PositionType::Absolute,
                                            left: space::GUTTER.times(2.0).val(),
                                            top: space::GUTTER.times(-0.5).val(),
                                            ..default()
                                        },
                                    ));
                                });
                            header.spawn((
                                text(SynthText::Word, text_size::VALUE, theme::TEXT),
                                Node::default(),
                            ));
                        });
                        exchange_panes::spawn_grid(
                            grid,
                            |slots| {
                                for slot in 0..SLOTS {
                                    spawn_cell(slots, GridFocus::Slot(slot), placeholder);
                                }
                            },
                            |buttons| {
                                spawn_cell(buttons, GridFocus::Ok, placeholder);
                                spawn_cell(buttons, GridFocus::Cancel, placeholder);
                            },
                        );
                    });
                let (mut list, fill, border) = menu_frame();
                list.width = LIST_WIDTH.val();
                list.flex_direction = FlexDirection::Column;
                list.padding = list_padding();
                list.row_gap = Val::ZERO;
                upper
                    .spawn((ListPane, list, fill, border, BudgetFrame))
                    .with_children(|rows| {
                        spawn_rows(rows, placeholder);
                        spawn_list_scrollbar(rows);
                    });
            });
            root.spawn((
                // The row under the panes and the gap above it.
                BudgetFixed(space::GUTTER.times(3.0).pt()),
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexStart,
                    column_gap: space::GUTTER.val(),
                    ..default()
                },
            ))
            .with_children(|lower| {
                spawn_quantity_box(lower);
                // The reference strip under this window is the translucent body in both
                // pane states.
                spawn_detail(lower, placeholder, DETAIL_WIDTH, unfocused_menu_frame());
            });
        });
    spawn_options_box(commands);
}

/// The count control's box, hidden until a stack of several units is picked.
fn spawn_quantity_box(parent: &mut ChildSpawnerCommands) {
    let (mut node, fill, border) = menu_frame();
    node.display = Display::None;
    node.align_items = AlignItems::Center;
    node.justify_content = JustifyContent::Center;
    node.padding = UiRect::axes(
        space::GUTTER.times(3.0).val(),
        space::GUTTER.times(2.0).val(),
    );
    parent
        .spawn((QuantityBox, node, fill, border))
        .with_children(|boxed| stack_count::spawn(boxed, SynthCount));
}

/// The History window's Options box, at the top of the right column as the
/// reference draws it. It is part of the window surface and shows on History.
fn spawn_options_box(commands: &mut Commands) {
    let (mut options, fill, border) = menu_frame();
    options.flex_direction = FlexDirection::Column;
    options.padding = UiRect::axes(
        space::GUTTER.times(3.0).val(),
        space::GUTTER.times(2.0).val(),
    );
    options.display = Display::None;
    commands
        .spawn((
            WindowSurface,
            OptionsBox,
            WindowPane::SynthesisOptions,
            HudPlace::at(HudRegion::RightMenus),
            options,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|options| {
            options.spawn((
                Text::new(OPTIONS_TITLE),
                style::text_font(text_size::TITLE),
                TextColor(theme::MUTED),
            ));
            options.spawn((
                OPTIONS_HINT,
                Text::new(OPTIONS_HINT.fixed()),
                style::text_font(text_size::SMALL),
                TextColor(theme::TEXT),
                TextLayout::no_wrap(),
            ));
            options
                .spawn((
                    HistoryOptions,
                    MenuList::default(),
                    Node {
                        flex_direction: FlexDirection::Column,
                        ..default()
                    },
                ))
                .with_children(|list| {
                    menu_list::spawn_slots(list, OPTION_ROWS.len(), |_, _| {});
                });
        });
}

/// The item names, icons and cards. Each part is optional, so a headless app
/// still draws the rows.
#[derive(SystemParam)]
struct ItemArt<'w> {
    dat_root: Option<Res<'w, ItemDatRoot>>,
    icon_cache: Option<ResMut<'w, ItemIconCache>>,
    images: Option<ResMut<'w, Assets<Image>>>,
}

impl ItemArt<'_> {
    fn name(&mut self, item_no: u16) -> String {
        let table = match (self.icon_cache.as_deref_mut(), self.dat_root.as_deref()) {
            (Some(cache), Some(root)) => cache.table(root),
            _ => None,
        };
        super::item_detail::list_name(table.as_deref(), item_no)
    }

    fn icon(&mut self, item_no: u16) -> Option<Handle<Image>> {
        match (
            self.icon_cache.as_deref_mut(),
            self.dat_root.as_deref(),
            self.images.as_deref_mut(),
        ) {
            (Some(cache), Some(root), Some(images)) => cache.ensure(item_no, root, images),
            _ => None,
        }
    }

    fn detail(
        &mut self,
        item_no: Option<u16>,
        snapshot: Option<&SceneSnapshot>,
    ) -> (String, String) {
        let Some(item_no) = item_no else {
            return (String::new(), String::new());
        };
        match (
            snapshot,
            self.icon_cache.as_deref_mut(),
            self.dat_root.as_deref(),
        ) {
            (Some(snapshot), Some(cache), Some(root)) => {
                let (name, rows) = item_ui::focus_detail(
                    Some(item_no),
                    item_ui::ItemInstance::InventoryItem,
                    snapshot,
                    root,
                    cache,
                );
                (name, rows.join("\n"))
            }
            _ => (self.name(item_no), String::new()),
        }
    }

    /// The badge inputs of the card's item. `bag_slot` is its main-bag slot, or
    /// none for a History product, which has no instance.
    fn badges(
        &mut self,
        item_no: Option<u16>,
        bag_slot: Option<u8>,
        snapshot: Option<&SceneSnapshot>,
    ) -> BadgeInput {
        let input = match (self.icon_cache.as_deref_mut(), self.dat_root.as_deref()) {
            (Some(cache), Some(root)) => item_ui::badge_input(item_no, root, cache),
            _ => BadgeInput {
                item_no: item_no.unwrap_or_default(),
                ..default()
            },
        };
        match snapshot {
            Some(snapshot) => item_ui::with_slot(
                input,
                bag_slot.map(|slot| (ffxi_proto::map::container::LOC_INVENTORY, slot)),
                snapshot,
            ),
            None => input,
        }
    }
}

/// What one list row shows.
struct RowView {
    item_no: Option<u16>,
    count: String,
    color: Color,
}

/// A row's count badge: any stacking item shows it, as the bag lists do.
fn stack_label(item_no: u16, quantity: u32) -> String {
    if ffxi_vocab::item_flags::stack_size(item_no) > 1 && quantity > 0 {
        quantity.to_string()
    } else {
        String::new()
    }
}

type TextQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static SynthText,
        &'static mut Text,
        &'static mut TextColor,
        &'static mut Node,
    ),
    Without<SynthCount>,
>;
type CountQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static SynthCount,
        &'static mut Text,
        &'static mut TextColor,
        &'static mut BackgroundColor,
    ),
    (Without<SynthText>, Without<Cell>),
>;
type RowIconQuery<'w, 's> = Query<
    'w,
    's,
    (&'static RowIcon, &'static mut Node, &'static mut ImageNode),
    Without<SynthText>,
>;

fn apply_rows(
    rows: &[RowView],
    start: usize,
    bar: Option<usize>,
    art: &mut ItemArt,
    texts: &mut TextQuery,
    icons: &mut RowIconQuery,
    bars: &mut Query<(&RowBar, &mut Visibility)>,
) {
    for (row_bar, mut visibility) in bars.iter_mut() {
        let want = if bar == Some(start + row_bar.0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    for (role, mut text, mut color, mut node) in texts.iter_mut() {
        let (want, tint) = match *role {
            SynthText::RowName(slot) => match rows.get(start + slot) {
                Some(RowView {
                    item_no: Some(item_no),
                    color,
                    ..
                }) => (art.name(*item_no), *color),
                _ => (String::new(), theme::TEXT),
            },
            SynthText::RowCount(slot) => {
                let count = rows
                    .get(start + slot)
                    .map(|row| row.count.clone())
                    .unwrap_or_default();
                let display = if count.is_empty() {
                    Display::None
                } else {
                    Display::Flex
                };
                if node.display != display {
                    node.display = display;
                }
                (count, theme::TEXT)
            }
            _ => continue,
        };
        if text.0 != want {
            text.0 = want;
        }
        if color.0 != tint {
            color.0 = tint;
        }
    }
    for (icon, mut node, mut image) in icons.iter_mut() {
        let handle = rows
            .get(start + icon.0)
            .and_then(|row| row.item_no)
            .and_then(|item_no| art.icon(item_no));
        list_view::set_slot_icon(&mut node, &mut image, handle);
    }
}

fn set_text(texts: &mut TextQuery, role: SynthText, want: String, tint: Color) {
    for (candidate, mut text, mut color, _) in texts.iter_mut() {
        if *candidate != role {
            continue;
        }
        if text.0 != want {
            text.0 = want.clone();
        }
        if color.0 != tint {
            color.0 = tint;
        }
    }
}

/// The route state both pages draw from.
#[derive(SystemParam)]
struct PageState<'w> {
    mode: Option<Res<'w, InputMode>>,
    scene: Option<Res<'w, SceneState>>,
    screen: Res<'w, SynthesisScreen>,
    viewport: ResMut<'w, CrystalViewport>,
}

/// The list rows' names, counts, icons and cursor bars.
#[derive(SystemParam)]
struct RowWidgets<'w, 's> {
    texts: TextQuery<'w, 's>,
    icons: RowIconQuery<'w, 's>,
    bars: Query<'w, 's, (&'static RowBar, &'static mut Visibility)>,
    badges: BadgeQuery<'w, 's>,
}

type BadgeQuery<'w, 's> = Query<'w, 's, &'static mut DetailBadges, With<SynthDetailBadges>>;

fn set_badges(rows: &mut BadgeQuery, input: BadgeInput) {
    for mut badges in rows {
        if badges.input != input {
            badges.input = input;
        }
    }
}

type DetailIconQuery<'w, 's> =
    Query<'w, 's, &'static mut ImageNode, (With<DetailIcon>, Without<RowIcon>)>;
type WindowIcons<'w, 's> = ParamSet<
    'w,
    's,
    (
        DetailIconQuery<'static, 'static>,
        Query<'static, 'static, &'static mut ImageNode, (With<HeaderIcon>, Without<RowIcon>)>,
        Query<'static, 'static, (&'static SlotIcon, &'static mut ImageNode), Without<RowIcon>>,
    ),
>;
type CellQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static Cell,
        &'static mut MenuCellFocus,
        &'static mut MenuCellCursor,
    ),
>;

/// The window's cells, the OK veil and the Options box.
#[derive(SystemParam)]
struct WindowChrome<'w, 's> {
    cells: CellQuery<'w, 's>,
    veil: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<OkVeil>,
            Without<SynthText>,
            Without<RowIcon>,
            Without<OptionsBox>,
        ),
    >,
    options:
        Query<'w, 's, &'static mut Node, (With<OptionsBox>, Without<SynthText>, Without<RowIcon>)>,
    quantity_box: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<QuantityBox>,
            Without<SynthText>,
            Without<RowIcon>,
            Without<OptionsBox>,
            Without<OkVeil>,
        ),
    >,
    count_parts: CountQuery<'w, 's>,
}

fn update_crystal_list(
    state: PageState,
    mut art: ItemArt,
    widgets: RowWidgets,
    mut detail_icon: DetailIconQuery,
    surface: Query<(), With<CrystalSurface>>,
    budgets: Query<&RowBudget, With<CrystalSurface>>,
) {
    let PageState {
        mode,
        scene,
        screen,
        mut viewport,
    } = state;
    let RowWidgets {
        mut texts,
        mut icons,
        mut bars,
        badges: mut badge_rows,
    } = widgets;
    let Some((SynthesisPage::Crystals, cursor)) = SynthesisPage::current(mode.as_deref()) else {
        return;
    };
    if surface.is_empty() {
        return;
    }
    let crystals = screen.crystals();
    let page_rows = budgets.single().map_or(LIST_ROWS, RowBudget::visible);
    viewport.0.follow_rows(cursor, crystals.len(), page_rows);
    let rows: Vec<RowView> = crystals
        .iter()
        .map(|row| RowView {
            item_no: Some(row.item_no),
            count: stack_label(row.item_no, row.quantity),
            color: item_ui::USABLE,
        })
        .collect();
    let bar = (cursor < rows.len()).then_some(cursor);
    apply_rows(
        &rows,
        viewport.0.start,
        bar,
        &mut art,
        &mut texts,
        &mut icons,
        &mut bars,
    );
    let focused = crystals.get(cursor).map(|row| row.item_no);
    let snapshot = scene.as_ref().map(|s| &s.snapshot);
    let (name, body) = art.detail(focused, snapshot);
    let bag_slot = crystals.get(cursor).map(|row| row.index);
    set_badges(&mut badge_rows, art.badges(focused, bag_slot, snapshot));
    set_text(&mut texts, SynthText::DetailName, name, theme::LIST_TEXT);
    set_text(&mut texts, SynthText::DetailBody, body, theme::LIST_TEXT);
    if let Ok(mut image) = detail_icon.single_mut() {
        set_icon(&mut image, focused.and_then(|item_no| art.icon(item_no)));
    }
}

/// Favorite and Unfavorite act on a recipe, so they dim while History has none. The cursor shows
/// while the box has the keys.
fn draw_history_options(
    screen: Res<SynthesisScreen>,
    mut options: Query<&mut MenuList, With<HistoryOptions>>,
) {
    for mut list in &mut options {
        list.set_if_neq(MenuList {
            question: None,
            rows: OPTION_ROWS
                .into_iter()
                .map(|label| MenuListRow {
                    enabled: !screen.history.is_empty(),
                    ..MenuListRow::new(label)
                })
                .collect(),
            cursor: screen.history_options,
            focused: screen.history_options.is_some(),
        });
    }
}

/// Gives the material list the rows its window's budget allows, and keeps the
/// cursor row on the page.
fn fit_material_page(
    budgets: Query<&RowBudget, With<WindowSurface>>,
    mut screen: ResMut<SynthesisScreen>,
) {
    let Ok(rows) = budgets.single().map(RowBudget::visible) else {
        return;
    };
    let total = screen.rows.len();
    if screen
        .grid
        .as_ref()
        .is_none_or(|grid| grid.page_rows == rows)
    {
        return;
    }
    if let Some(grid) = screen.grid.as_mut() {
        grid.page_rows = rows;
        if let Some(cursor) = grid.picker {
            grid.viewport.follow_rows(cursor, total, rows);
        } else {
            // A taller page while the picker is closed keeps the list's last row at the bottom.
            grid.viewport.start = grid.viewport.start.min(total.saturating_sub(rows));
        }
    }
}

/// Scrolls the list that has the keys by the pointer: the crystals, the materials or History.
fn drag_list_grip(
    mut mode: Option<ResMut<InputMode>>,
    mut screen: ResMut<SynthesisScreen>,
    mut viewport: ResMut<CrystalViewport>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    budgets: Query<&RowBudget, Or<(With<CrystalSurface>, With<WindowSurface>)>>,
    thumbs: Query<Entity, With<SynthScrollThumb>>,
) {
    let Some((page, cursor)) = SynthesisPage::current(mode.as_deref()) else {
        return;
    };
    let Ok(thumb) = thumbs.single() else {
        return;
    };
    let rows = budgets.single().map_or(LIST_ROWS, RowBudget::visible);
    let total = match page {
        SynthesisPage::Crystals => screen.crystals().len(),
        SynthesisPage::History
            if screen.history_options.is_none() && screen.history_focus.is_none() =>
        {
            screen.history.len()
        }
        SynthesisPage::Grid => {
            let total = screen.rows.len();
            let Some((start, cursor)) = screen
                .grid
                .as_ref()
                .filter(|grid| grid.quantity.is_none())
                .and_then(|grid| Some((grid.viewport.start, grid.picker?)))
            else {
                return;
            };
            let next = drag.page_for_own_cursor(thumb, start, cursor, total, rows);
            if let Some((start, cursor)) = next {
                if let Some(grid) = screen.grid.as_mut() {
                    grid.viewport.start = start;
                    grid.picker = Some(cursor);
                    grid.picker_memory = cursor;
                }
            }
            return;
        }
        _ => return,
    };
    let Some((start, cursor)) = drag.page_for(thumb, viewport.0.start, cursor, total, rows) else {
        return;
    };
    viewport.0.start = start;
    if let Some(InputMode::Menu(stack)) = mode.as_deref_mut() {
        if let Some(level) = stack.current_mut() {
            level.cursor = cursor;
        }
    }
}

/// The scrollbar of whichever list is on screen: the crystals, the materials
/// or History.
fn update_scrollbar(
    mode: Option<Res<InputMode>>,
    screen: Res<SynthesisScreen>,
    viewport: Res<CrystalViewport>,
    budgets: Query<&RowBudget, Or<(With<CrystalSurface>, With<WindowSurface>)>>,
    mut track: Query<&mut Node, (With<SynthScrollTrack>, Without<SynthScrollThumb>)>,
    mut thumb: Query<&mut Node, (With<SynthScrollThumb>, Without<SynthScrollTrack>)>,
) {
    let Some((page, _)) = SynthesisPage::current(mode.as_deref()) else {
        return;
    };
    let (start, total) = match page {
        SynthesisPage::Crystals => (viewport.0.start, screen.crystals().len()),
        SynthesisPage::Grid => (
            screen.grid.as_ref().map_or(0, |grid| grid.viewport.start),
            screen.rows.len(),
        ),
        SynthesisPage::History => (viewport.0.start, screen.history.len()),
        SynthesisPage::Root => return,
    };
    if let (Ok(mut track), Ok(mut thumb)) = (track.single_mut(), thumb.single_mut()) {
        let page = budgets.single().map_or(LIST_ROWS, RowBudget::visible);
        list_view::apply_scrollbar_page(&mut track, &mut thumb, start, total, page);
    }
}

/// What the Synthesis window draws in its header, slots and buttons.
struct WindowView {
    crystal: Option<u16>,
    crystal_missing: bool,
    slots: [Option<(u16, u8)>; SLOTS],
    missing: [bool; SLOTS],
    focus: Option<GridFocus>,
    /// The slot the material list fills: lit, without the pointer.
    marked: Option<GridFocus>,
    ok_lit: bool,
}

/// While the material list is open it has input and the grid does not; on the grid the list
/// does not. History's focus is unobserved, so both its panes keep the body with input
/// (parity scorecard row "Unfocused menu window body: synthesis grid and ingredient list").
fn update_pane_input(
    mode: Option<Res<InputMode>>,
    screen: Res<SynthesisScreen>,
    mut panes: Query<(&mut PanelChrome, Has<ListPane>), Or<(With<GridPane>, With<ListPane>)>>,
) {
    let picking = match SynthesisPage::current(mode.as_deref()) {
        Some((SynthesisPage::Grid, _)) => screen.grid.as_ref().map(|grid| grid.picker.is_some()),
        _ => None,
    };
    for (mut chrome, is_list) in &mut panes {
        let has_input = picking.is_none_or(|picking| is_list == picking);
        crate::hud::chrome::set_menu_input(&mut chrome, has_input);
    }
}

fn update_window(
    state: PageState,
    mut art: ItemArt,
    widgets: RowWidgets,
    mut images: WindowIcons,
    chrome: WindowChrome,
    surface: Query<(), With<WindowSurface>>,
    budgets: Query<&RowBudget, With<WindowSurface>>,
) {
    let PageState {
        mode,
        scene,
        screen,
        mut viewport,
    } = state;
    let RowWidgets {
        mut texts,
        mut icons,
        mut bars,
        badges: mut badge_rows,
    } = widgets;
    let WindowChrome {
        mut cells,
        mut veil,
        mut options,
        mut quantity_box,
        mut count_parts,
    } = chrome;
    let Some((page, cursor)) = SynthesisPage::current(mode.as_deref()) else {
        return;
    };
    if surface.is_empty() || !matches!(page, SynthesisPage::Grid | SynthesisPage::History) {
        return;
    }
    let snapshot = scene.as_ref().map(|s| &s.snapshot);
    let (view, rows, start, bar, detail) = match page {
        SynthesisPage::Grid => {
            let Some(grid) = screen.grid.as_ref() else {
                return;
            };
            let rows: Vec<RowView> = screen
                .rows
                .iter()
                .map(|row| RowView {
                    item_no: Some(row.item_no),
                    count: stack_label(row.item_no, row.quantity),
                    color: if grid.is_placed(row.index) {
                        theme::SYNTH_PLACED_NAME
                    } else if grid.selectable(row) {
                        theme::LIST_TEXT
                    } else {
                        theme::MUTED
                    },
                })
                .collect();
            let detail = match (grid.picker, grid.focus) {
                (Some(picker), _) => screen
                    .rows
                    .get(picker)
                    .map(|row| (row.item_no, Some(row.index))),
                (None, GridFocus::Slot(slot)) => {
                    grid.slots[slot].map(|placed| (placed.item_no, Some(placed.index)))
                }
                _ => None,
            };
            let view = WindowView {
                crystal: Some(grid.crystal.item_no),
                crystal_missing: false,
                slots: grid
                    .slots
                    .map(|slot| slot.map(|placed| (placed.item_no, placed.count))),
                missing: [false; SLOTS],
                focus: grid.picker.is_none().then_some(grid.focus),
                marked: grid.picker.is_some().then_some(grid.focus),
                ok_lit: true,
            };
            (view, rows, grid.viewport.start, grid.picker, detail)
        }
        _ => {
            let entry = screen.history.get(cursor);
            let plan = entry.map(|recipe| plan(recipe, &screen.rows));
            let rows: Vec<RowView> = if screen.history.is_empty() {
                vec![RowView {
                    item_no: None,
                    count: String::new(),
                    color: theme::LIST_TEXT,
                }]
            } else {
                screen
                    .history
                    .iter()
                    .map(|recipe| RowView {
                        item_no: Some(recipe.product),
                        count: if recipe.favorite {
                            FAVORITE_MARK.to_string()
                        } else {
                            String::new()
                        },
                        color: theme::LIST_TEXT,
                    })
                    .collect()
            };
            let page_rows = budgets.single().map_or(LIST_ROWS, RowBudget::visible);
            viewport.0.follow_rows(cursor, rows.len(), page_rows);
            let view = WindowView {
                crystal: entry.map(|recipe| recipe.crystal),
                crystal_missing: plan.is_some_and(|plan| plan.crystal_missing),
                slots: entry.map_or([None; SLOTS], |recipe| {
                    recipe
                        .materials
                        .map(|item_no| (item_no != 0).then_some((item_no, 1)))
                }),
                missing: plan.map_or([false; SLOTS], |plan| plan.missing),
                focus: screen.history_focus,
                marked: None,
                ok_lit: plan.is_some_and(|plan| plan.ready()),
            };
            let bar = (screen.history_focus.is_none() && screen.history_options.is_none())
                .then_some(cursor);
            let detail = screen
                .history_focus
                .is_none()
                .then(|| entry.map(|recipe| (recipe.product, None)))
                .flatten();
            (view, rows, viewport.0.start, bar, detail)
        }
    };
    apply_rows(
        &rows, start, bar, &mut art, &mut texts, &mut icons, &mut bars,
    );
    let (detail, bag_slot) = detail.map_or((None, None), |(item_no, slot)| (Some(item_no), slot));
    let (name, body) = art.detail(detail, snapshot);
    set_badges(&mut badge_rows, art.badges(detail, bag_slot, snapshot));
    set_text(&mut texts, SynthText::DetailName, name, theme::LIST_TEXT);
    set_text(&mut texts, SynthText::DetailBody, body, theme::LIST_TEXT);
    let word = view
        .crystal
        .and_then(action_word)
        .unwrap_or_default()
        .to_string();
    set_text(&mut texts, SynthText::Word, word, theme::TEXT);
    let cross = |missing: bool| {
        if missing {
            "X".to_string()
        } else {
            String::new()
        }
    };
    set_text(
        &mut texts,
        SynthText::CrystalCross,
        cross(view.crystal_missing),
        MISSING_CROSS,
    );
    for slot in 0..SLOTS {
        set_text(
            &mut texts,
            SynthText::SlotCross(slot),
            cross(view.missing[slot]),
            MISSING_CROSS,
        );
        let count = view.slots[slot]
            .map(|(item_no, count)| stack_label(item_no, u32::from(count)))
            .unwrap_or_default();
        set_text(&mut texts, SynthText::SlotCount(slot), count, theme::TEXT);
    }
    if let Ok(mut image) = images.p0().single_mut() {
        set_icon(&mut image, detail.and_then(|item_no| art.icon(item_no)));
    }
    if let Ok(mut image) = images.p1().single_mut() {
        set_icon(
            &mut image,
            view.crystal.and_then(|item_no| art.icon(item_no)),
        );
    }
    for (icon, mut image) in images.p2().iter_mut() {
        set_icon(
            &mut image,
            view.slots[icon.0].and_then(|(item_no, _)| art.icon(item_no)),
        );
    }
    for (cell, mut focus, mut pointer) in &mut cells {
        let focused = view.focus == Some(cell.0);
        let lit = focused || view.marked == Some(cell.0);
        if focus.0 != lit {
            focus.0 = lit;
        }
        let want = if focused {
            MenuCellCursor::Framed
        } else {
            MenuCellCursor::Hidden
        };
        if *pointer != want {
            *pointer = want;
        }
    }
    for mut node in &mut veil {
        let want = if view.ok_lit {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != want {
            node.display = want;
        }
    }
    let counting = if page == SynthesisPage::Grid {
        screen.grid.as_ref().and_then(|grid| grid.quantity)
    } else {
        None
    };
    for mut node in &mut quantity_box {
        let want = if counting.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    for (part, mut text, mut color, mut fill) in &mut count_parts {
        let (label, tint, background) = stack_count::part_style(counting.as_ref(), part.0);
        if text.0 != label {
            text.0 = label;
        }
        if color.0 != tint {
            color.0 = tint;
        }
        if fill.0 != background {
            fill.0 = background;
        }
    }
    for mut node in &mut options {
        let want = if page == SynthesisPage::History {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;

    #[test]
    fn every_grid_cell_is_the_shared_cell() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>().add_systems(
            Startup,
            |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
                let placeholder = images.add(Image::default());
                commands.spawn(Node::default()).with_children(|grid| {
                    for slot in 0..8 {
                        spawn_cell(grid, GridFocus::Slot(slot), &placeholder);
                    }
                });
            },
        );
        app.update();
        let world = app.world_mut();
        let mut shared = world.query_filtered::<&Cell, With<crate::hud::menu_cell_art::BareCell>>();
        assert_eq!(shared.iter(world).count(), 8);
    }

    const WIND: u16 = 4098;
    const LOG: u16 = 688;
    const SWORD: u16 = 16534;

    fn row(index: u8, item_no: u16, quantity: u32, locked: bool) -> BagRow {
        BagRow {
            index,
            item_no,
            quantity,
            locked,
        }
    }

    fn o9_rows() -> Vec<BagRow> {
        vec![
            row(1, SWORD, 1, true),
            row(7, WIND, 1, false),
            row(8, LOG, 1, false),
        ]
    }

    #[test]
    fn the_observed_crystals_have_their_words() {
        assert_eq!(action_word(WIND), Some("Carve"));
        assert_eq!(action_word(4096), Some("Heat"));
        assert_eq!(action_word(4100), Some("Split"));
        assert_eq!(action_word(4101), None);
        assert!(is_crystal(WIND) && is_crystal(6513) && !is_crystal(LOG));
        let mut rows: Vec<BagRow> = [(1, LOG), (2, WIND), (3, LOG)]
            .into_iter()
            .map(|(index, item_no)| BagRow {
                index,
                item_no,
                quantity: 1,
                locked: false,
            })
            .collect();
        sort_bag_rows(&mut rows, &[2, 3]);
        assert_eq!(rows.iter().map(|r| r.index).collect::<Vec<_>>(), [2, 3, 1]);
    }

    #[test]
    fn the_o9_hand_off_places_the_log_and_returns_to_its_slot() {
        let rows = o9_rows();
        let mut grid = SynthesisGrid::open(rows[1]);
        assert_eq!(grid.help(), (MENU_TITLE, GRID_HELP));
        grid.open_picker();
        assert_eq!(grid.picker, Some(0));
        assert_eq!(grid.help(), (ITEMS_TITLE, MATERIALS_HELP));
        // The equipped sword and the chosen crystal are dim and keep the list.
        grid.picker_confirm(&rows);
        assert_eq!(grid.picker, Some(0));
        grid.picker_step(rows.len(), true);
        grid.picker_confirm(&rows);
        assert_eq!(grid.picker, Some(1), "the crystal row is dim");
        grid.picker_step(rows.len(), true);
        grid.picker_step(rows.len(), true);
        grid.picker_confirm(&rows);
        assert_eq!(grid.picker, None);
        assert_eq!(grid.focus, GridFocus::Slot(0));
        assert_eq!(grid.materials(), [(LOG, 8)]);
        assert!(grid.is_placed(8) && !grid.selectable(&rows[2]));
    }

    #[test]
    fn a_stack_opens_the_count_control_and_places_the_chosen_count() {
        // Observed 2026-12-01: Enter on a stack of 11 worms opened No. of
        // Items at 1; Up twice chose 3; Enter put one slot holding 3.
        let worms = row(9, 4309, 11, false);
        let rows = vec![row(7, WIND, 1, false), worms];
        let mut grid = SynthesisGrid::open(rows[0]);
        grid.open_picker();
        grid.picker_step(rows.len(), true);
        grid.picker_confirm(&rows);
        assert_eq!(grid.help(), (QUANTITY_TITLE, QUANTITY_HELP));
        let count = grid.quantity.as_mut().expect("count control open");
        assert_eq!((count.value, count.max), (1, 8));
        count.up();
        count.up();
        grid.quantity_confirm(&rows);
        assert!(grid.quantity.is_none() && grid.picker.is_none());
        assert_eq!(grid.slots[0].map(|p| p.count), Some(3));
        assert_eq!(grid.materials(), [(4309, 9); 3]);
        assert!(grid.is_placed(9) && grid.selectable(&worms));
    }

    #[test]
    fn escape_on_the_count_control_places_nothing_and_returns_to_the_grid() {
        let rows = vec![row(7, WIND, 1, false), row(9, 4309, 11, false)];
        let mut grid = SynthesisGrid::open(rows[0]);
        grid.open_picker();
        grid.picker_step(rows.len(), true);
        grid.picker_confirm(&rows);
        grid.quantity_cancel();
        assert!(grid.quantity.is_none() && grid.picker.is_none());
        assert!(grid.slots.iter().all(Option::is_none));
        assert_eq!(grid.help(), (MENU_TITLE, GRID_HELP));
    }

    #[test]
    fn the_count_stops_at_the_units_the_stack_and_the_slots_still_hold() {
        let rows = vec![row(7, WIND, 1, false), row(9, 4309, 11, false)];
        let mut grid = SynthesisGrid::open(rows[0]);
        grid.slots[0] = Some(Placed {
            index: 9,
            item_no: 4309,
            count: 6,
        });
        grid.focus = GridFocus::Slot(1);
        grid.open_picker();
        grid.picker_step(rows.len(), true);
        grid.picker_confirm(&rows);
        let count = grid.quantity.expect("two units still fit");
        assert_eq!(count.max, 2, "eight slots hold six units already");
        grid.quantity = None;
        grid.slots[0].as_mut().unwrap().count = 7;
        grid.picker_confirm(&rows);
        assert_eq!(grid.slots[1].map(|p| p.count), Some(1));
    }

    #[test]
    fn a_single_unit_places_at_once_without_the_control() {
        let rows = vec![row(7, WIND, 1, false), row(8, LOG, 1, false)];
        let mut grid = SynthesisGrid::open(rows[0]);
        grid.open_picker();
        grid.picker_step(rows.len(), true);
        grid.picker_confirm(&rows);
        assert!(grid.quantity.is_none());
        assert_eq!(grid.slots[0].map(|p| p.count), Some(1));
    }

    #[test]
    fn escape_focus_and_ok_follow_the_observed_route() {
        let mut focus = GridFocus::Slot(0);
        for _ in 0..4 {
            focus = focus.right();
        }
        assert_eq!(focus, GridFocus::Ok, "Right x4 from slot 1 reaches OK");
        assert_eq!(GridFocus::Cancel.up(), GridFocus::Ok);
        assert_eq!(GridFocus::Slot(7).right(), GridFocus::Cancel);
        assert_eq!(GridFocus::Slot(1).down(), GridFocus::Slot(5));
        let mut grid = SynthesisGrid::open(o9_rows()[1]);
        grid.focus = GridFocus::Cancel;
        assert_eq!(grid.help().1, CANCEL_HELP);
        grid.focus = GridFocus::Ok;
        assert_eq!(grid.help().1, OK_HELP);
    }

    #[test]
    fn the_up_key_on_the_first_material_does_not_wrap() {
        let rows = o9_rows();
        let mut grid = SynthesisGrid::open(rows[1]);
        grid.open_picker();
        grid.picker_step(rows.len(), false);
        assert_eq!(grid.picker, Some(0));
    }

    #[test]
    fn the_list_reopens_on_the_row_last_placed_for_any_row() {
        let rows: Vec<BagRow> = (1..=6).map(|i| row(i, SWORD, 1, false)).collect();
        for target in [2usize, 4] {
            let mut grid = SynthesisGrid::open(row(20, WIND, 1, false));
            grid.open_picker();
            for _ in 0..target {
                grid.picker_step(rows.len(), true);
            }
            grid.picker_confirm(&rows);
            if grid.quantity.is_some() {
                grid.quantity_confirm(&rows);
            }
            assert_eq!(grid.picker, None, "row {target} placed");
            grid.focus = GridFocus::Slot(1);
            grid.open_picker();
            assert_eq!(grid.picker, Some(target), "reopens on row {target}");
        }
    }

    #[test]
    fn the_list_reopens_where_escape_left_the_hand() {
        let rows = o9_rows();
        let mut grid = SynthesisGrid::open(rows[1]);
        grid.open_picker();
        grid.picker_step(rows.len(), true);
        grid.picker = None;
        grid.open_picker();
        assert_eq!(grid.picker, Some(1));
    }

    #[test]
    fn an_exhausted_recipe_marks_its_missing_parts_and_dims_ok() {
        let lumber = Recipe {
            product: 705,
            crystal: WIND,
            materials: [LOG, 0, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        let exhausted = plan(&lumber, &[row(1, SWORD, 1, true)]);
        assert!(exhausted.crystal_missing && exhausted.missing[0]);
        assert!(!exhausted.ready());
        let no_crystal = plan(&lumber, &[row(8, LOG, 2, false)]);
        assert!(no_crystal.crystal_missing && !no_crystal.missing[0]);
        let stocked = plan(&lumber, &o9_rows());
        assert!(stocked.ready());
        assert_eq!(stocked.crystal, Some(7));
        assert_eq!(stocked.request_materials(), [(LOG, 8)]);
    }

    #[test]
    fn history_keeps_one_row_per_recipe_newest_first() {
        let lumber = Recipe {
            product: 705,
            crystal: WIND,
            materials: [LOG, 0, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        let corn = Recipe {
            product: 4536,
            crystal: 4096,
            materials: [4237, 0, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        let mut history = Vec::new();
        record_history(&mut history, lumber);
        record_history(&mut history, corn);
        record_history(&mut history, lumber);
        assert_eq!(history, [lumber, corn]);
    }

    /// A recipe that only its crystal tells from the others.
    fn numbered(crystal: u16) -> Recipe {
        Recipe {
            product: 705,
            crystal,
            ..Default::default()
        }
    }

    #[test]
    fn a_full_history_drops_its_oldest_row_without_a_mark() {
        let mut history = Vec::new();
        for crystal in 1..=10 {
            record_history(&mut history, numbered(crystal));
        }
        history[9].favorite = true;
        record_history(&mut history, numbered(11));
        let crystals: Vec<u16> = history.iter().map(|recipe| recipe.crystal).collect();
        assert_eq!(crystals, [11, 10, 9, 8, 7, 6, 5, 4, 3, 1]);

        for recipe in &mut history {
            recipe.favorite = true;
        }
        let marked = history.clone();
        record_history(&mut history, numbered(12));
        assert_eq!(history, marked, "ten marked rows take no new recipe");
    }

    #[test]
    fn a_repeat_keeps_its_mark_and_the_product_of_the_lowest_grade() {
        let made = |product, grade| Recipe {
            product,
            grade,
            ..numbered(WIND)
        };
        let after = |results: &[Recipe]| {
            let mut history = Vec::new();
            for &recipe in results {
                record_history(&mut history, recipe);
            }
            assert_eq!(history.len(), 1);
            history[0].product
        };
        assert_eq!(after(&[made(100, 0), made(101, 1)]), 100);
        assert_eq!(after(&[made(101, 1), made(100, 0)]), 100);
        assert_eq!(after(&[made(100, 0), made(MANGLED_MESS, -1)]), 100);
        assert_eq!(after(&[made(MANGLED_MESS, -1), made(101, 1)]), 101);

        let mut history = vec![Recipe {
            favorite: true,
            ..made(100, 0)
        }];
        record_history(&mut history, made(100, 0));
        assert!(history[0].favorite);
    }

    fn app_on(page: SynthesisPage) -> App {
        let mut app = App::new();
        let mut stack = MenuStack::default();
        stack.push(SynthesisPage::Root.kind());
        if page != SynthesisPage::Root {
            stack.push(page.kind());
        }
        app.insert_resource(InputMode::Menu(stack))
            .insert_resource(SceneState::default())
            .add_plugins(SynthesisPresentationPlugin);
        app
    }

    fn count<T: Component>(app: &mut App) -> usize {
        let world = app.world_mut();
        world.query_filtered::<(), With<T>>().iter(world).count()
    }

    /// With no item under the cursor the description panel still draws its
    /// slot plate.
    #[test]
    fn the_description_panel_keeps_its_plate_with_nothing_selected() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>().add_systems(
            Startup,
            |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
                let placeholder = images.add(Image::default());
                commands.spawn(Node::default()).with_children(|root| {
                    spawn_detail(root, &placeholder, DETAIL_WIDTH, menu_frame());
                });
            },
        );
        app.update();
        let world = app.world_mut();
        let plates: Vec<Entity> = world
            .query_filtered::<&ChildOf, With<DetailIcon>>()
            .iter(world)
            .map(ChildOf::parent)
            .collect();
        assert_eq!(plates.len(), 1);
        assert!(world.get::<list_view::ListSlot>(plates[0]).is_some());
        assert_eq!(
            world.get::<Node>(plates[0]).map(|node| node.display),
            Some(Display::Flex)
        );
    }

    #[test]
    fn the_item_card_shows_the_alt_and_ex_badges_in_the_shared_order() {
        use crate::hud::detail_badges::DetailBadgesPlugin;
        use crate::hud::item_detail::flag;
        /// Item flag 0x0010, which the Alt badge reads.
        const ALT: u16 = 0x0010;

        fn drawn(app: &mut App, row: Entity, flags: u16) -> Vec<String> {
            app.world_mut().get_mut::<DetailBadges>(row).unwrap().input =
                BadgeInput { flags, ..default() };
            app.update();
            let world = app.world();
            let mut labels = Vec::new();
            let mut stack = vec![row];
            while let Some(entity) = stack.pop() {
                if let Some(text) = world.get::<Text>(entity) {
                    labels.push(text.0.clone());
                }
                if let Some(children) = world.get::<Children>(entity) {
                    stack.extend(children.iter().rev());
                }
            }
            labels
        }

        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_plugins(DetailBadgesPlugin)
            .add_systems(
                Startup,
                |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
                    let placeholder = images.add(Image::default());
                    commands.spawn(Node::default()).with_children(|root| {
                        spawn_detail(root, &placeholder, DETAIL_WIDTH, menu_frame());
                    });
                },
            );
        app.update();
        let world = app.world_mut();
        let row = world
            .query_filtered::<Entity, With<SynthDetailBadges>>()
            .single(world)
            .unwrap();
        assert_eq!(drawn(&mut app, row, ALT | flag::EX), ["Alt", "Ex"]);
        assert!(drawn(&mut app, row, 0).is_empty());
    }

    /// The card never covers a chat line: it stands on the log while it shows.
    #[test]
    fn the_crystal_card_follows_the_chat_log() {
        use super::super::catalogue_layout::CatalogueChatGeometry;
        fn region(app: &mut App) -> HudRegion {
            let world = app.world_mut();
            world
                .query_filtered::<&HudPlace, With<CrystalCard>>()
                .single(world)
                .expect("one card")
                .region
        }
        let mut app = app_on(SynthesisPage::Crystals);
        app.update();
        assert_eq!(region(&mut app), HudRegion::OnChat);
        app.world_mut()
            .resource_mut::<CatalogueChatAnchor>()
            .geometry = Some(CatalogueChatGeometry {
            viewport: Vec2::new(1280.0, 720.0),
            exposed_top: Some(682.0),
            collapsed_bottom: 704.0,
        });
        app.update();
        assert_eq!(region(&mut app), HudRegion::AboveChat);
    }

    #[test]
    fn input_moves_the_translucent_body_between_the_grid_and_the_list() {
        // (grid lacks input, list lacks input)
        fn bodies(app: &mut App) -> (bool, bool) {
            app.update();
            app.update();
            let world = app.world_mut();
            let grid = world
                .query_filtered::<&PanelChrome, With<GridPane>>()
                .single(world)
                .unwrap()
                .lacks_input();
            let list = world
                .query_filtered::<&PanelChrome, With<ListPane>>()
                .single(world)
                .unwrap()
                .lacks_input();
            (grid, list)
        }
        let mut app = app_on(SynthesisPage::Grid);
        let rows = o9_rows();
        let mut grid = SynthesisGrid::open(rows[1]);
        {
            let mut screen = app.world_mut().resource_mut::<SynthesisScreen>();
            screen.rows = rows;
            screen.grid = Some(grid.clone());
        }
        assert_eq!(bodies(&mut app), (false, true));

        grid.open_picker();
        app.world_mut().resource_mut::<SynthesisScreen>().grid = Some(grid);
        assert_eq!(bodies(&mut app), (true, false));
    }

    #[test]
    fn each_page_draws_only_its_surface_and_leaving_removes_it() {
        let mut app = app_on(SynthesisPage::Crystals);
        app.world_mut().resource_mut::<SynthesisScreen>().rows = o9_rows();
        app.update();
        app.update();
        assert_eq!(
            count::<CrystalSurface>(&mut app),
            2,
            "the list and its detail card"
        );
        assert_eq!(count::<WindowSurface>(&mut app), 0);
        let world = app.world_mut();
        let counts: Vec<String> = world
            .query::<(&SynthText, &Text)>()
            .iter(world)
            .filter(|(role, _)| matches!(role, SynthText::RowName(0)))
            .map(|(_, text)| text.0.clone())
            .collect();
        assert_eq!(counts.len(), 1);
        assert!(!counts[0].is_empty(), "the Wind Crystal row is drawn");

        let rows = o9_rows();
        let mut grid = SynthesisGrid::open(rows[1]);
        grid.slots[0] = Some(Placed {
            index: 8,
            item_no: LOG,
            count: 1,
        });
        app.world_mut().resource_mut::<SynthesisScreen>().grid = Some(grid);
        if let Some(InputMode::Menu(stack)) = app
            .world_mut()
            .get_resource_mut::<InputMode>()
            .as_deref_mut()
        {
            stack.push(SynthesisPage::Grid.kind());
        }
        app.update();
        app.update();
        assert_eq!(count::<CrystalSurface>(&mut app), 0);
        assert_eq!(
            count::<WindowSurface>(&mut app),
            2,
            "the window and its Options box"
        );
        let world = app.world_mut();
        let placed_name = world
            .query::<(&SynthText, &TextColor)>()
            .iter(world)
            .find(|(role, _)| matches!(role, SynthText::RowName(2)))
            .map(|(_, color)| color.0);
        assert_eq!(placed_name, Some(theme::SYNTH_PLACED_NAME));
        let word: Vec<String> = world
            .query::<(&SynthText, &Text)>()
            .iter(world)
            .filter(|(role, _)| matches!(role, SynthText::Word))
            .map(|(_, text)| text.0.clone())
            .collect();
        assert_eq!(word, ["Carve"]);
        let focused: Vec<GridFocus> = world
            .query::<(&Cell, &MenuCellCursor)>()
            .iter(world)
            .filter(|(_, cursor)| **cursor == MenuCellCursor::Framed)
            .map(|(cell, _)| cell.0)
            .collect();
        assert_eq!(focused, [GridFocus::Slot(0)]);

        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(count::<WindowSurface>(&mut app), 0);
    }

    #[test]
    fn history_options_dim_until_a_recipe_is_recorded() {
        fn options(app: &mut App) -> MenuList {
            let world = app.world_mut();
            world
                .query_filtered::<&MenuList, With<HistoryOptions>>()
                .single(world)
                .expect("the Options box has one list")
                .clone()
        }
        let lit = |app: &mut App| -> Vec<bool> {
            options(app).rows.iter().map(|row| row.enabled).collect()
        };
        let mut app = app_on(SynthesisPage::History);
        app.update();
        app.update();
        assert_eq!(lit(&mut app), [false; 2]);
        app.world_mut()
            .resource_mut::<SynthesisScreen>()
            .history
            .push(Recipe {
                product: LOG,
                crystal: WIND,
                materials: [LOG, 0, 0, 0, 0, 0, 0, 0],
                ..Default::default()
            });
        app.update();
        assert_eq!(lit(&mut app), [true; 2]);
        assert!(!options(&mut app).focused);

        app.world_mut()
            .resource_mut::<SynthesisScreen>()
            .open_history_options();
        app.update();
        let list = options(&mut app);
        assert_eq!((list.cursor, list.focused), (Some(OPTION_FAVORITE), true));
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
    use kuluu_render_ui::input_mode::MenuStack;

    /// Writes a description of five lines, as a long item's card draws. A test
    /// app has no item DAT to take one from.
    fn describe_at_length(mut texts: Query<(&SynthText, &mut Text)>) {
        for (role, mut text) in &mut texts {
            if *role == SynthText::DetailBody {
                text.0 = "Lightning Crystal\nDMG:12 Delay:240\n".repeat(2) + "Lv.99";
            }
        }
    }

    fn open(window: UVec2, scale: f32, page: SynthesisPage) -> App {
        let mut laid = app(window, scale);
        let mut stack = MenuStack::default();
        stack.push(SynthesisPage::Root.kind());
        stack.push(page.kind());
        laid.insert_resource(InputMode::Menu(stack))
            .init_resource::<SceneState>()
            .add_plugins(SynthesisPresentationPlugin)
            .add_systems(
                PostUpdate,
                describe_at_length.before(bevy::ui::UiSystems::Prepare),
            );
        // Twenty stacks of each kind, so the lists are full.
        let rows: Vec<BagRow> = (0..40)
            .map(|i| BagRow {
                index: i + 1,
                item_no: if i % 2 == 0 { 4096 } else { 4309 },
                quantity: 12,
                locked: false,
            })
            .collect();
        let history = vec![
            Recipe {
                product: 4536,
                crystal: 4096,
                materials: [4309; SLOTS],
                ..Default::default()
            };
            20
        ];
        let mut screen = laid.world_mut().resource_mut::<SynthesisScreen>();
        screen.grid = Some(SynthesisGrid::open(rows[0]));
        screen.capacity = 80;
        screen.rows = rows;
        screen.history = history;
        laid
    }

    #[test]
    fn the_crystal_list_stays_clear_of_the_log_at_each_size_and_scale() {
        for (window, scale) in cases() {
            let mut laid = open(window, scale, SynthesisPage::Crystals);
            settle(&mut laid);
            let case = format!("{window} x{scale}");
            let frame = rects::<(With<CrystalSurface>, With<RowBudget>)>(&mut laid)[0];
            let rows = rects::<With<BudgetSlot>>(&mut laid);
            assert_rows_clear(
                &mut laid,
                frame,
                &rows,
                list_view::ROW_HEIGHT_PX * scale,
                &case,
            );
            if scale == 1.0 {
                assert_eq!(rows.len(), LIST_ROWS, "{case}");
            }
        }
    }

    /// The grid pane and the detail card do not shrink, so only the list is
    /// cut.
    #[test]
    fn the_window_is_clear_of_the_log_or_may_cover_it() {
        for (window, scale) in cases() {
            for page in [SynthesisPage::Grid, SynthesisPage::History] {
                let mut laid = open(window, scale, page);
                settle(&mut laid);
                let case = format!("{window} x{scale} {page:?}");
                // The Options box is a second window surface, without a budget.
                let frame = rects::<(With<WindowSurface>, With<RowBudget>)>(&mut laid)[0];
                assert!(
                    frame.min.cmpge(Vec2::splat(-0.5)).all()
                        && frame.max.cmple(window.as_vec2() + 0.5).all(),
                    "{case}: {frame:?}"
                );
                let rows = rects::<With<BudgetSlot>>(&mut laid);
                if !(window.y == 720 && scale == 2.0) {
                    assert_rows_clear(
                        &mut laid,
                        frame,
                        &rows,
                        list_view::ROW_HEIGHT_PX * scale,
                        &case,
                    );
                }
                if scale == 1.0 {
                    assert_eq!(rows.len(), LIST_ROWS, "{case}");
                }
            }
        }
    }
}
