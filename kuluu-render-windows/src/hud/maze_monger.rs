//! The Maze tabula picker window (kuluu-next-f6s0.27.58.4): the voucher or rune
//! list, the 5x5 tabula grid, the description panel and the shape filter. It
//! draws [`MazePickerView`]; the client's `MazeMongerPlugin` owns the keys and
//! the state. Without this plugin the picker takes keys and shows nothing.
//!
//! Where the room above the chat log is shorter than the window, the
//! description stands beside the list and the grid, and the list draws the rows
//! that fit, scrolled to the cursor.

use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::ecs::system::SystemParam;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};
use kuluu_render_ui::row_budget::{BudgetFrame, RowBudget};

use crate::hud::chrome::menu_frame;
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_ui::{text_font, theme, EQUIPPED};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::list_view;
use crate::hud::menu_cell_art::{self, MenuCellCursor};
use crate::hud::menu_field::{self, MenuFieldPlugin};
use crate::hud::menu_list;
use crate::hud::mog_layout_list::page_top;
use crate::hud::style::{space, Length, WINDOW_Z};
use crate::hud::tinted_text::{add_tinted_text, TintedText};
use crate::hud::window_effect::WindowIdentity;
use kuluu_render_core::components::InGameEntity;

/// Cells along one side of the tabula.
pub const SIDE: usize = 5;
/// Rows the voucher and rune list shows at once.
pub const LIST_ROWS: usize = 10;
pub const LIST_TITLE: &str = "Tabula";

const LIST_WIDTH: Length = Length::points(176.0);
const GRID_PANE_WIDTH: Length = Length::points(176.0);
const ROW_HEIGHT: Length = Length::points(16.0);
const ICON: Length = Length::points(14.0);
const HEADER_ICON: Length = Length::points(28.0);
const CELL: Length = Length::points(24.0);
const FILTER_CELL: Length = Length::points(5.0);
const DETAIL_HEIGHT: Length = Length::points(80.0);
/// Both sides of the window frame's one-point border.
const BORDERS: Length = Length::points(2.0);
/// The height of the window with its description under a full list page.
const TALL_HEIGHT: Length = ROW_HEIGHT
    .times(LIST_ROWS as f32)
    .plus(space::GUTTER.times(2.0))
    .plus(BORDERS)
    .plus(DETAIL_HEIGHT);
/// The grid pane in the short layout: no wider than its cells.
const SHORT_GRID_WIDTH: Length = CELL
    .times(SIDE as f32)
    .plus(space::BADGE_OVERLAP.times(SIDE as f32 - 1.0))
    .plus(space::GUTTER.times(2.0))
    .plus(BORDERS);
/// The description beside the panes: the rest of the left column at UI Scale 2
/// on a 1280x720 window.
const SIDE_DETAIL_WIDTH: Length = Length::points(188.0);
const FONT: f32 = 11.0;

/// How a list row is drawn: the current voucher and attached runes are
/// emphasised, the held rune differs from them, a forbidden rune is grey.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RowTone {
    #[default]
    Plain,
    Current,
    Held,
    Disabled,
}

impl RowTone {
    fn color(self) -> Color {
        match self {
            Self::Plain => theme::TEXT,
            Self::Current => EQUIPPED,
            Self::Held => Color::srgb_u8(255, 140, 90),
            Self::Disabled => theme::MUTED,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListRow {
    /// The shape filter row, first in the rune list.
    Filter,
    Item {
        item_no: u16,
        label: String,
        tone: RowTone,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CellState {
    #[default]
    Open,
    Blocked,
    /// A cell of its own element (0 to 7).
    Element(u8),
}

/// A rune on the grid: its cells and element (8 is none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub cells: Vec<u8>,
    pub element: u8,
    /// A rune on a cell of its own element.
    pub matched: bool,
    pub held: bool,
}

/// What the picker shows. `None` in [`MazePickerView::window`] hides it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Window {
    pub rows: Vec<ListRow>,
    /// The highlighted row of `rows`.
    pub cursor: Option<usize>,
    /// Scrollbar: first row on screen and the total row count.
    pub top: usize,
    pub total: usize,
    pub voucher: Option<(u16, String)>,
    pub cells: [CellState; SIDE * SIDE],
    pub pieces: Vec<Piece>,
    pub detail: Vec<String>,
    /// The open shape filter's highlighted row.
    pub filter: Option<u8>,
    /// The shapes the filter lists, each as cell offsets.
    pub filter_shapes: Vec<Vec<(u8, u8)>>,
}

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct MazePickerView {
    pub window: Option<Window>,
    /// The help bar line.
    pub help: String,
}

/// Rows the picker's list window draws, for the Left and Right step.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MazePageRows(pub usize);

impl Default for MazePageRows {
    fn default() -> Self {
        Self(LIST_ROWS)
    }
}

/// A clicked list row of the visible page.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MazeRowClicked(pub usize);
/// A clicked grid cell.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MazeCellClicked(pub u8);
/// A clicked row of the shape filter.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MazeFilterClicked(pub u8);

#[derive(Component)]
struct PickerRoot;
#[derive(Component)]
struct FilterRoot;
#[derive(Component, Clone, Copy)]
struct RowButton(usize);
#[derive(Component, Clone, Copy)]
struct CellButton(u8);
#[derive(Component, Clone, Copy)]
struct FilterButton(u8);
/// A held rune's cell, which pulses.
#[derive(Component)]
struct HeldCell(Color);
/// A copy of a rune on its own element, and the side it moves out to.
#[derive(Component)]
struct GlowCopy {
    color: Color,
    side: f32,
}

fn element_color(element: u8) -> Color {
    match element {
        0 => Color::srgb_u8(190, 60, 60),
        1 => Color::srgb_u8(140, 200, 230),
        2 => Color::srgb_u8(90, 180, 110),
        3 => Color::srgb_u8(190, 160, 70),
        4 => Color::srgb_u8(170, 110, 200),
        5 => Color::srgb_u8(70, 110, 200),
        6 => Color::srgb_u8(215, 215, 210),
        7 => Color::srgb_u8(95, 70, 115),
        _ => Color::srgb_u8(80, 160, 140),
    }
}

/// Draws [`MazePickerView`]. `schedule` spawns the windows; the host despawns
/// `InGameEntity` roots.
pub struct MazeMongerUiPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl MazeMongerUiPlugin {
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for MazeMongerUiPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        if !app.is_plugin_added::<menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(menu_cell_art::MenuCellArtPlugin);
        }
        if !app.is_plugin_added::<MenuFieldPlugin>() {
            app.add_plugins(MenuFieldPlugin);
        }
        app.init_resource::<MazePickerView>()
            .init_resource::<MazePageRows>()
            .add_message::<MazeRowClicked>()
            .add_message::<MazeCellClicked>()
            .add_message::<MazeFilterClicked>()
            .add_observer(activate)
            .add_systems(self.spawn_schedule, spawn_roots)
            .add_systems(Update, (draw, pulse, glow).chain());
    }
}

fn spawn_roots(mut commands: Commands) {
    commands.spawn((
        InGameEntity,
        PickerRoot,
        RowBudget::new(LIST_ROWS, ROW_HEIGHT.pt()),
        GlobalZIndex(WINDOW_Z),
        HudPlace::at(HudRegion::LeftStack),
        Node {
            flex_direction: FlexDirection::Column,
            display: Display::None,
            ..default()
        },
    ));
    commands.spawn((
        InGameEntity,
        FilterRoot,
        GlobalZIndex(WINDOW_Z),
        HudPlace::at(HudRegion::RightMenus),
        Node {
            display: Display::None,
            ..default()
        },
    ));
}

fn activate(
    event: On<Activate>,
    rows: Query<&RowButton>,
    cells: Query<&CellButton>,
    filters: Query<&FilterButton>,
    mut row_clicks: MessageWriter<MazeRowClicked>,
    mut cell_clicks: MessageWriter<MazeCellClicked>,
    mut filter_clicks: MessageWriter<MazeFilterClicked>,
) {
    if let Ok(row) = rows.get(event.entity) {
        row_clicks.write(MazeRowClicked(row.0));
    }
    if let Ok(cell) = cells.get(event.entity) {
        cell_clicks.write(MazeCellClicked(cell.0));
    }
    if let Ok(filter) = filters.get(event.entity) {
        filter_clicks.write(MazeFilterClicked(filter.0));
    }
}

/// What the row and header icons are loaded from.
#[derive(SystemParam)]
struct IconSource<'w> {
    dat_root: Res<'w, ItemDatRoot>,
    cache: ResMut<'w, ItemIconCache>,
    images: ResMut<'w, Assets<Image>>,
}

fn draw(
    mut commands: Commands,
    view: Res<MazePickerView>,
    mut icons: IconSource,
    mut root: Query<(Entity, &mut Node), (With<PickerRoot>, Without<FilterRoot>)>,
    mut filter_root: Query<(Entity, &mut Node), (With<FilterRoot>, Without<PickerRoot>)>,
    budgets: Query<Ref<RowBudget>, With<PickerRoot>>,
    mut page_rows: ResMut<MazePageRows>,
    mut first: Local<usize>,
) {
    let Ok(budget) = budgets.single() else {
        return;
    };
    if !view.is_changed() && !budget.is_changed() {
        return;
    }
    let (Ok((root, mut node)), Ok((filter_root, mut filter_node))) =
        (root.single_mut(), filter_root.single_mut())
    else {
        return;
    };
    commands.entity(root).despawn_children();
    commands.entity(filter_root).despawn_children();
    let Some(window) = &view.window else {
        *first = 0;
        node.display = Display::None;
        filter_node.display = Display::None;
        return;
    };
    node.display = Display::Flex;
    let short = budget.room().is_some_and(|room| room < TALL_HEIGHT.pt());
    node.flex_direction = if short {
        FlexDirection::Row
    } else {
        FlexDirection::Column
    };
    let visible = budget.visible();
    page_rows.set_if_neq(MazePageRows(visible));
    *first = page_top(
        *first,
        window.cursor.unwrap_or(*first),
        window.rows.len(),
        visible,
    );
    let first = *first;
    let mut icon = |item_no: u16| {
        icons
            .cache
            .ensure(item_no, &icons.dat_root, &mut icons.images)
    };
    let row_icons: Vec<Option<Handle<Image>>> = window
        .rows
        .iter()
        .map(|row| match row {
            ListRow::Item { item_no, .. } => icon(*item_no),
            ListRow::Filter => None,
        })
        .collect();
    let header_icon = window.voucher.as_ref().and_then(|(item, _)| icon(*item));
    commands.entity(root).with_children(|root| {
        root.spawn(Node {
            flex_direction: FlexDirection::Row,
            ..default()
        })
        .with_children(|top| {
            build_list(top, window, &row_icons, first, visible);
            build_grid(top, window, header_icon, short);
        });
        build_detail(root, &window.detail, short);
    });
    match window.filter {
        Some(cursor) => {
            filter_node.display = Display::Flex;
            commands.entity(filter_root).with_children(|parent| {
                build_filter(parent, &window.filter_shapes, cursor);
            });
        }
        None => filter_node.display = Display::None,
    }
}

fn panel(width: Length) -> (Node, BackgroundColor, impl Bundle) {
    let (mut node, background, border) = menu_frame();
    node.width = width.val();
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::all(space::GUTTER.val());
    (node, background, border)
}

fn text(value: impl Into<String>, color: Color) -> impl Bundle {
    (Text::new(value), text_font(FONT), TextColor(color))
}

fn icon_node(handle: Option<Handle<Image>>, size: Length) -> impl Bundle {
    (
        Node {
            width: size.val(),
            height: size.val(),
            flex_shrink: 0.0,
            ..default()
        },
        handle.map(ImageNode::new).unwrap_or_default(),
    )
}

/// Draws `visible` rows of the page from row `first`.
fn build_list(
    parent: &mut ChildSpawnerCommands,
    window: &Window,
    icons: &[Option<Handle<Image>>],
    first: usize,
    visible: usize,
) {
    let (mut node, background, border) = panel(LIST_WIDTH);
    node.min_height = ROW_HEIGHT
        .times(visible as f32)
        .plus(space::GUTTER.times(2.0))
        .val();
    node.flex_direction = FlexDirection::Row;
    parent
        .spawn((
            WindowIdentity::new("maze-list"),
            BudgetFrame,
            node,
            background,
            border,
        ))
        .with_children(|pane| {
            pane.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                ..default()
            })
            .with_children(|list| {
                for (slot, row) in window.rows.iter().enumerate().skip(first).take(visible) {
                    let cursor = window.cursor == Some(slot);
                    // The filter window takes the pointer while it is open.
                    let pointed = cursor && window.filter.is_none();
                    let (state, mut node, fill, edge) = menu_field::cursor_row(cursor, pointed);
                    node.height = ROW_HEIGHT.val();
                    node.column_gap = space::GUTTER.val();
                    node.flex_shrink = 1.0;
                    let mut entry = list.spawn((
                        RowButton(slot),
                        Button,
                        Hovered::default(),
                        state,
                        node,
                        fill,
                        edge,
                    ));
                    entry.with_children(|line| {
                        spawn_cursor_parts(line, row, cursor);
                        match row {
                            ListRow::Filter => {
                                line.spawn(Node {
                                    flex_grow: 1.0,
                                    justify_content: JustifyContent::FlexEnd,
                                    ..default()
                                })
                                .with_child(text("Type \u{25b8}", theme::TEXT));
                            }
                            ListRow::Item { label, tone, .. } => {
                                line.spawn(icon_node(icons[slot].clone(), ICON));
                                line.spawn(text(label.clone(), tone.color()));
                            }
                        }
                    });
                }
            });
            // The pane lays its children in a row, so the bar stretches to the list's height.
            list_view::spawn_still_page_scrollbar(
                pane,
                Node {
                    width: space::SCROLL_BAR_WIDTH.val(),
                    align_self: AlignSelf::Stretch,
                    flex_shrink: 0.0,
                    ..default()
                },
                (Color::NONE, theme::MUTED),
                window.top + first,
                window.total,
                visible,
            );
        });
}

/// The shared bar and pointer place behind a list row. The filter row is a header, pale until
/// the cursor reaches it, as the reference "Type" row is.
fn spawn_cursor_parts(line: &mut ChildSpawnerCommands, row: &ListRow, cursor: bool) {
    match row {
        ListRow::Filter => {
            list_view::spawn_column_header_bar(line, cursor);
            menu_field::spawn_pointer(line);
        }
        ListRow::Item { .. } => menu_field::spawn_cursor_row_parts(line, cursor),
    }
}

/// In the `short` layout the voucher header is no taller than a row icon.
fn build_grid(
    parent: &mut ChildSpawnerCommands,
    window: &Window,
    icon: Option<Handle<Image>>,
    short: bool,
) {
    let (width, header_size) = if short {
        (SHORT_GRID_WIDTH, ICON)
    } else {
        (GRID_PANE_WIDTH, HEADER_ICON)
    };
    let (mut node, background, border) = panel(width);
    node.align_items = AlignItems::Center;
    node.row_gap = space::GUTTER.val();
    parent
        .spawn((WindowIdentity::new("maze-grid"), node, background, border))
        .with_children(|pane| {
            pane.spawn(Node {
                width: Val::Percent(100.0),
                height: header_size.val(),
                align_items: AlignItems::Center,
                column_gap: space::GUTTER.val(),
                ..default()
            })
            .with_children(|header| {
                let empty = window.voucher.is_none();
                let mut slot = header.spawn(icon_node(icon, header_size));
                if empty {
                    slot.insert(BackgroundColor(Color::srgb_u8(168, 168, 176)));
                }
                if let Some((_, name)) = &window.voucher {
                    header.spawn((
                        text(name.clone(), RowTone::Current.color()),
                        TextLayout::no_wrap(),
                    ));
                }
            });
            build_cells(pane, window);
        });
}

fn build_cells(parent: &mut ChildSpawnerCommands, window: &Window) {
    parent
        .spawn(Node {
            display: Display::Grid,
            grid_template_columns: RepeatedGridTrack::px(SIDE as u16, CELL.pt()),
            grid_template_rows: RepeatedGridTrack::px(SIDE as u16, CELL.pt()),
            column_gap: space::BADGE_OVERLAP.val(),
            row_gap: space::BADGE_OVERLAP.val(),
            ..default()
        })
        .with_children(|grid| {
            for index in 0..SIDE * SIDE {
                let cell = index as u8;
                let base = match window.cells[index] {
                    CellState::Open => Color::srgb_u8(126, 122, 112),
                    CellState::Blocked => Color::srgb_u8(20, 18, 14),
                    CellState::Element(element) => element_color(element).mix(&Color::BLACK, 0.45),
                };
                // A held rune draws over an attached one.
                let piece = window
                    .pieces
                    .iter()
                    .filter(|p| p.cells.contains(&cell))
                    .max_by_key(|p| p.held);
                let mut entry = grid.spawn((
                    CellButton(cell),
                    Button,
                    Node {
                        display: Display::Grid,
                        border: UiRect::all(space::BADGE_OVERLAP.val()),
                        ..default()
                    },
                    BackgroundColor(base),
                    BorderColor::all(Color::srgb_u8(72, 68, 60)),
                ));
                if let Some(piece) = piece {
                    let color = element_color(piece.element);
                    entry.insert((
                        BackgroundColor(color),
                        BorderColor::all(color.mix(&Color::BLACK, 0.55)),
                    ));
                    if piece.held {
                        entry.insert(HeldCell(color));
                    } else if piece.matched {
                        // The copies move out over the cells beside this one.
                        entry.insert(ZIndex(1)).with_children(|cell| {
                            for side in [-1.0, 1.0] {
                                cell.spawn(glow_copy(color, side));
                            }
                        });
                    }
                }
            }
        });
}

/// Under the panes, or beside them in the `short` layout.
fn build_detail(parent: &mut ChildSpawnerCommands, lines: &[String], short: bool) {
    let width = if short {
        SIDE_DETAIL_WIDTH
    } else {
        LIST_WIDTH.plus(GRID_PANE_WIDTH)
    };
    let (mut node, background, border) = panel(width);
    node.min_width = Val::ZERO;
    node.min_height = DETAIL_HEIGHT.val();
    parent
        .spawn((WindowIdentity::new("maze-detail"), node, background, border))
        .with_children(|pane| {
            for line in lines {
                pane.spawn((
                    TintedText(line.clone()),
                    text_font(FONT),
                    TextColor(theme::TEXT),
                ));
            }
        });
}

fn build_filter(parent: &mut ChildSpawnerCommands, shapes: &[Vec<(u8, u8)>], cursor: u8) {
    let (mut node, background, border) = menu_frame();
    node.flex_direction = FlexDirection::Column;
    // Pills sit at the list rows' pitch, with the pill rows' pointer room.
    node.row_gap = menu_list::ROW_HEIGHT
        .plus(menu_list::FOCUS_BAR_HEIGHT.times(-1.0))
        .val();
    node.padding = UiRect {
        left: menu_list::PILL_ROW_INDENT.val(),
        right: menu_list::PILL_ROW_END.val(),
        top: space::GUTTER.val(),
        bottom: space::GUTTER.val(),
    };
    parent
        .spawn((WindowIdentity::new("maze-filter"), node, background, border))
        .with_children(|list| {
            for (index, shape) in shapes.iter().enumerate() {
                let index = index as u8;
                list.spawn((
                    FilterButton(index),
                    Button,
                    Node {
                        width: menu_list::PICTURE_PILL_WIDTH.val(),
                        height: menu_list::FOCUS_BAR_HEIGHT.val(),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    menu_list::picture_pill_fill(index == cursor),
                    // The reference points at the pill under the cursor from
                    // its left.
                    if index == cursor {
                        MenuCellCursor::Side
                    } else {
                        MenuCellCursor::Hidden
                    },
                ))
                .with_children(|button| {
                    menu_cell_art::spawn_list_pointer_anchor(button);
                    build_shape(button, shape);
                });
            }
        });
}

fn build_shape(parent: &mut ChildSpawnerCommands, shape: &[(u8, u8)]) {
    let columns = shape.iter().map(|c| c.0 + 1).max().unwrap_or(1);
    let rows = shape.iter().map(|c| c.1 + 1).max().unwrap_or(1);
    parent
        .spawn(Node {
            display: Display::Grid,
            grid_template_columns: RepeatedGridTrack::px(u16::from(columns), FILTER_CELL.pt()),
            grid_template_rows: RepeatedGridTrack::px(u16::from(rows), FILTER_CELL.pt()),
            ..default()
        })
        .with_children(|grid| {
            for y in 0..rows {
                for x in 0..columns {
                    let filled = shape.contains(&(x, y));
                    grid.spawn((
                        Node::default(),
                        BackgroundColor(if filled {
                            Color::srgb_u8(130, 235, 240)
                        } else {
                            Color::NONE
                        }),
                    ));
                }
            }
        });
}

/// The held rune's opacity `secs` into its pulse: an alpha byte that goes evenly from 0x58 to
/// 0xA8 and back in 20 frames at 30 a second, where 0x80 and above draw at full strength
/// (docs/charts/hud-animation-timing.md#maze-monger-held-rune).
fn held_pulse(secs: f32) -> f32 {
    const PERIOD_SECS: f32 = 20.0 / 30.0;
    const LOW: f32 = 88.0 / 128.0;
    const HIGH: f32 = 168.0 / 128.0;
    let phase = secs.rem_euclid(PERIOD_SECS) / PERIOD_SECS;
    let rise = 1.0 - (2.0 * phase - 1.0).abs();
    (LOW + (HIGH - LOW) * rise).min(1.0)
}

fn pulse(time: Res<Time>, mut held: Query<(&HeldCell, &mut BackgroundColor)>) {
    let alpha = held_pulse(time.elapsed_secs());
    for (cell, mut background) in &mut held {
        background.0 = cell.0.with_alpha(alpha);
    }
}

fn glow_copy(color: Color, side: f32) -> impl Bundle {
    (
        GlowCopy { color, side },
        Node {
            // Both copies fill the one place of the cell's grid.
            grid_row: GridPlacement::start(1),
            grid_column: GridPlacement::start(1),
            ..default()
        },
        UiTransform::default(),
        BackgroundColor(Color::NONE),
        Pickable::IGNORE,
    )
}

/// The place of the two copies `secs` into the glow, as points out from the rune, and their
/// opacity. They stay on the rune for 24 of the 40 frames at 30 a second, then move out and fade
/// (docs/charts/hud-animation-timing.md#maze-monger-matched-rune).
fn glow_at(secs: f32) -> (f32, f32) {
    const CYCLE_FRAMES: f32 = 40.0;
    const REST_FRAMES: f32 = 24.0;
    const REACH: f32 = 5.0;
    const OPACITY: f32 = 80.0 / 128.0;
    let frame = (secs * 30.0).rem_euclid(CYCLE_FRAMES);
    let out = ((frame - REST_FRAMES) / (CYCLE_FRAMES - REST_FRAMES)).max(0.0);
    (REACH * out, OPACITY * (1.0 - out))
}

fn glow(time: Res<Time>, mut copies: Query<(&GlowCopy, &mut UiTransform, &mut BackgroundColor)>) {
    let (out, alpha) = glow_at(time.elapsed_secs());
    for (copy, mut place, mut background) in &mut copies {
        let offset = Length::points(out * copy.side).val();
        place.translation = Val2::new(offset, offset);
        background.0 = copy.color.with_alpha(alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copies_of_a_matched_rune_rest_then_move_out_and_fade() {
        assert_eq!(glow_at(0.0), (0.0, 0.625));
        assert_eq!(glow_at(0.5), (0.0, 0.625));
        let (out, alpha) = glow_at(32.0 / 30.0);
        assert!((out - 2.5).abs() < 1e-3 && (alpha - 0.3125).abs() < 1e-3);
        let (out, alpha) = glow_at(39.9 / 30.0);
        assert!(out > 4.9 && alpha < 0.01);
    }

    #[test]
    fn the_held_rune_pulses_between_its_low_and_full_strength() {
        let period = 20.0 / 30.0;
        assert_eq!(held_pulse(0.0), 0.6875);
        assert!((held_pulse(period / 8.0) - 0.84375).abs() < 1e-4);
        assert_eq!(held_pulse(period / 2.0), 1.0);
        assert!((held_pulse(period * 1.125) - held_pulse(period / 8.0)).abs() < 1e-4);
    }

    #[test]
    fn an_element_icon_in_a_detail_line_draws_as_an_icon_cell() {
        let mut app = App::new();
        crate::hud::tinted_text::add_tinted_text(&mut app);
        app.add_systems(Startup, |mut commands: Commands| {
            let line = format!("{}+1", ffxi_dat::dmsg::ELEMENT_ICON_BASE);
            commands.spawn(Node::default()).with_children(|parent| {
                build_detail(parent, &[line], false);
            });
        });
        app.update();
        let world = app.world_mut();
        let cells = world
            .query::<&crate::hud::icon_cell::IconCell>()
            .iter(world)
            .count();
        assert_eq!(cells, 1);
    }

    #[test]
    fn a_filter_pill_is_lit_only_under_the_cursor() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|parent| {
                build_filter(parent, &[vec![(0, 0)], vec![(0, 0)]], 1);
            });
        });
        app.update();
        let world = app.world_mut();
        let mut pills = world.query::<(&FilterButton, &BackgroundGradient)>();
        for (button, fill) in pills.iter(world) {
            assert_eq!(*fill, menu_list::picture_pill_fill(button.0 == 1));
        }
        assert_eq!(pills.iter(world).count(), 2);
        for (button, cursor) in world
            .query::<(&FilterButton, &MenuCellCursor)>()
            .iter(world)
        {
            let want = if button.0 == 1 {
                MenuCellCursor::Side
            } else {
                MenuCellCursor::Hidden
            };
            assert_eq!(*cursor, want);
        }
        assert_ne!(
            menu_list::picture_pill_fill(true),
            menu_list::picture_pill_fill(false)
        );
    }

    #[test]
    fn filter_pills_take_the_list_row_pitch_and_pill_size() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|parent| {
                build_filter(parent, &[vec![(0, 0)], vec![(0, 0)]], 0);
            });
        });
        app.update();
        let world = app.world_mut();
        let pills: Vec<(Node, Entity)> = world
            .query_filtered::<(&Node, &ChildOf), With<FilterButton>>()
            .iter(world)
            .map(|(node, parent)| (node.clone(), parent.parent()))
            .collect();
        assert_eq!(pills.len(), 2);
        for (pill, _) in &pills {
            assert_eq!(pill.width, menu_list::PICTURE_PILL_WIDTH.val());
            assert_eq!(pill.height, menu_list::FOCUS_BAR_HEIGHT.val());
        }
        let frame = world.get::<Node>(pills[0].1).unwrap();
        assert_eq!(
            menu_list::FOCUS_BAR_HEIGHT.plus(space::GUTTER),
            menu_list::ROW_HEIGHT
        );
        assert_eq!(frame.row_gap, space::GUTTER.val());
        assert_eq!(frame.padding.left, menu_list::PILL_ROW_INDENT.val());
    }

    fn list(cursor: usize) -> App {
        let mut app = App::new();
        app.add_plugins(MenuFieldPlugin);
        app.add_systems(Startup, move |mut commands: Commands| {
            let mut rows = vec![ListRow::Filter];
            rows.extend((1..LIST_ROWS as u16).map(|item_no| ListRow::Item {
                item_no,
                label: format!("Maze Rune {item_no}"),
                tone: RowTone::Plain,
            }));
            let window = Window {
                rows,
                cursor: Some(cursor),
                total: LIST_ROWS * 2,
                ..default()
            };
            commands.spawn(Node::default()).with_children(|parent| {
                build_list(parent, &window, &vec![None; LIST_ROWS], 0, LIST_ROWS);
            });
        });
        app.update();
        app
    }

    fn shown_bars(app: &mut App) -> usize {
        app.world_mut()
            .query_filtered::<&Visibility, With<list_view::ListRowBar>>()
            .iter(app.world())
            .filter(|visibility| **visibility != Visibility::Hidden)
            .count()
    }

    #[test]
    fn the_cursor_row_takes_the_shared_bar() {
        assert_eq!(shown_bars(&mut list(2)), 1);
    }

    #[test]
    fn only_the_cursor_row_asks_for_the_side_pointer() {
        let mut app = list(2);
        let world = app.world_mut();
        let mut rows = world.query::<(&RowButton, &Children)>();
        for (row, children) in rows.iter(world) {
            let want = if row.0 == 2 {
                MenuCellCursor::Side
            } else {
                MenuCellCursor::Hidden
            };
            let holders: Vec<Entity> = children
                .iter()
                .filter(|&child| world.get::<MenuCellCursor>(child).is_some())
                .collect();
            assert_eq!(holders.len(), 1);
            assert_eq!(world.get::<MenuCellCursor>(holders[0]), Some(&want));
            let anchored = world.get::<Children>(holders[0]).is_some_and(|held| {
                held.iter().any(|child| {
                    world
                        .get::<menu_cell_art::ListMenuPointerAnchor>(child)
                        .is_some()
                })
            });
            assert!(anchored);
        }
    }

    #[test]
    fn a_scroll_bar_takes_the_shared_width() {
        let mut app = list(0);
        assert_eq!(
            list_view::drawn_bar_width(app.world_mut(), theme::MUTED),
            Some(space::SCROLL_BAR_WIDTH.val())
        );
    }

    /// The window stays clear of the log with the cursor's row drawn; at scale
    /// 1 its description is under a full page.
    #[test]
    fn the_window_stays_clear_of_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{
            app, assert_fixed, assert_rows_clear, cases, rects, settle,
        };
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            laid.init_resource::<ItemDatRoot>()
                .init_resource::<ItemIconCache>()
                .add_plugins(MazeMongerUiPlugin::new(Startup));
            for cursor in [0, LIST_ROWS - 1, 0] {
                let mut rows = vec![ListRow::Filter];
                rows.extend((1..LIST_ROWS as u16).map(|item_no| ListRow::Item {
                    item_no,
                    label: format!("Maze Rune {item_no}"),
                    tone: RowTone::Plain,
                }));
                laid.insert_resource(MazePickerView {
                    window: Some(Window {
                        rows,
                        cursor: Some(cursor),
                        total: LIST_ROWS * 2,
                        voucher: Some((1, "Maze Voucher 01".into())),
                        detail: vec!["A rune description line of about fifty letters.".into(); 5],
                        ..default()
                    }),
                    help: String::new(),
                });
                settle(&mut laid);
                let case = format!("{window} x{scale} cursor {cursor}");
                assert_fixed::<PickerRoot>(&mut laid, window, scale, None, &case);
                let frame = rects::<With<PickerRoot>>(&mut laid)[0];
                let drawn = rects::<With<RowButton>>(&mut laid);
                assert_rows_clear(&mut laid, frame, &drawn, ROW_HEIGHT.pt() * scale, &case);
                let slots: Vec<usize> = laid
                    .world_mut()
                    .query::<&RowButton>()
                    .iter(laid.world())
                    .map(|row| row.0)
                    .collect();
                assert!(slots.contains(&cursor), "{case}: {slots:?}");
                if scale == 1.0 {
                    assert_eq!(slots.len(), LIST_ROWS, "{case}");
                    let direction = laid
                        .world_mut()
                        .query_filtered::<&Node, With<PickerRoot>>()
                        .single(laid.world())
                        .unwrap()
                        .flex_direction;
                    assert_eq!(direction, FlexDirection::Column, "{case}");
                }
            }
        }
    }
}
