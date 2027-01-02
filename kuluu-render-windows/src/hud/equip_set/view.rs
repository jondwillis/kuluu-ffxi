//! The Edit Equip. Set windows: Options beside the set list, the slot grid,
//! the piece list, its container list and the Yes/No questions.
//!
//! The reference kept the set list drawn while Options, a question, or the
//! rename caret was up. The
//! grid sits at the top left with the piece list beside it and a strip under
//! both, as the reference lays them out. The grid has no title.

use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::ecs::system::{EntityCommands, SystemParam};
use bevy::prelude::*;

use super::{
    confirm_on_top, grid_rows, piece_row_index, piece_rows, EditList, EquipmentSets, PieceRow,
    SetPiece, STORAGE_CHOICES, STORAGE_ROW,
};
use crate::hud::detail_badges::DetailBadges;
use crate::hud::equipment_screen::{EquipmentItemOrder, EQUIP_GRID};
use crate::hud::exchange_panes::{
    cell_node, detail_strip, spawn_item_card, CELL_PX, PANE_WIDTH_PX,
};
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_grid::slot_name_style;
use crate::hud::item_screen::{
    add_detail_icon_plates, detail_body_text, detail_card_text, spawn_detail_icon,
    stack_count_label, KeptEmptyPlate,
};
use crate::hud::item_ui::{self, theme, transparent_placeholder};
use crate::hud::list_view;
use crate::hud::macro_menu::EQUIP_SET_OPTIONS;
use crate::hud::menu::{MainPaneRows, ProviderMenuRow};
use crate::hud::menu_cell_art::{
    self, spawn_menu_cell, MenuCellArt, MenuCellCursor, MenuCellFocus,
};
use crate::hud::menu_list::{self, MenuList, MenuListRow, RowIconCounts, RowText, ICON_ROW_HEIGHT};
use crate::hud::style;
use crate::hud::tinted_text::{add_tinted_text, write_game_text, TintedText};
use crate::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render_core::equip_slot::EquipmentIndex;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

/// Height of the grid window, as tall as the reference's grid pane.
const GRID_PANE_HEIGHT: style::Length = style::Length::points(189.0);

/// Piece rows the pane holds under the Storage Options row while the list is at
/// its top. Once scrolled, the heading leaves and a tenth piece takes its place.
pub const PIECE_ROWS: usize = 9;

const _: () = assert!(PIECE_ROWS + 1 == list_view::LIST_ROWS);

/// Draws the equipment set windows. The client's set owner moves the
/// cursors and changes the sets; this plugin only reads them.
pub struct EquipSetViewPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl EquipSetViewPlugin {
    /// `schedule` spawns the windows; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for EquipSetViewPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        add_detail_icon_plates(app);
        list_view::add_scroll_grip(app);
        if !app.is_plugin_added::<menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(menu_cell_art::MenuCellArtPlugin);
        }
        app.init_resource::<EquipmentSets>()
            .init_resource::<EquipmentItemOrder>()
            .init_resource::<YesNoPrompt>()
            .add_systems(self.spawn_schedule, spawn_windows)
            .add_systems(
                Update,
                (
                    present_options,
                    present_grid,
                    present_grid_pieces,
                    (drag_piece_grip, present_piece_list).chain(),
                    present_piece_detail,
                    present_storage,
                    publish_question,
                )
                    .before(menu_list::MenuListSet),
            );
    }
}

#[derive(Component)]
struct OptionsWindow;

#[derive(Component)]
struct GridWindow;

#[derive(Component)]
struct PieceWindow;

/// The container list, a command box at the right of the screen.
#[derive(Component)]
struct StorageWindow;

/// The picture of a piece row with no item: nothing, so the row's plate shows as the empty box
/// the reference draws there, which also keeps the labels in one column.
#[derive(Component)]
struct BlankPiece(Handle<Image>);

#[derive(Component)]
struct PieceTrack;

#[derive(Component)]
struct PieceThumb;

/// Holds the grid window and, to its right, the piece list.
#[derive(Component)]
struct EditRow;

/// The strip under the grid and the piece list.
#[derive(Component)]
struct PieceDetail;

/// The item picture on the strip's plate. The reference draws the plate empty
/// while the grid cursor is on a slot with no piece.
#[derive(Component)]
struct DetailPicture;

#[derive(Component)]
struct DetailBadgeRow;

/// The text of the strip's item card.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum CardText {
    Name,
    Row(usize),
}

#[derive(Component, Clone, Copy)]
struct SetCell(EquipmentIndex);

#[derive(Component, Clone, Copy)]
struct SetIcon(EquipmentIndex);

#[derive(Component, Clone, Copy)]
struct SetCellLabel;

/// The red X over a slot stored as Remove, as the reference draws it.
#[derive(Component, Clone, Copy)]
struct RemoveMark(EquipmentIndex);

fn titled_list(
    commands: &mut Commands,
    marker: impl Bundle,
    title: &str,
    rows: usize,
    mark: impl FnMut(&mut EntityCommands, usize),
) -> Entity {
    let (list, mut node, fill, border) = menu_list::frame();
    node.margin = UiRect::top(style::space::TITLE_PROTRUSION.val());
    commands
        .spawn((marker, list, node, fill, border))
        .with_children(|pane| {
            crate::hud::chrome::spawn_title_row(pane, |row| {
                style::spawn_title(row, (), title);
            });
            menu_list::spawn_slots(pane, rows, mark);
        })
        .id()
}

fn spawn_windows(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let options = titled_list(
        &mut commands,
        (
            OptionsWindow,
            GlobalZIndex(style::WINDOW_Z + 1),
            kuluu_render_core::components::InGameEntity,
        ),
        "Options",
        EQUIP_SET_OPTIONS.len(),
        // A row click reaches the menu as the generic list's press. No
        // MainMenuRow, because `present_options` anchors on the set list's.
        |row, slot| {
            row.insert(ProviderMenuRow {
                slot,
                selection: None,
            });
        },
    );
    commands
        .entity(options)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.position_type = PositionType::Absolute;
            node.right = Val::Percent(100.0);
            node.top = Val::ZERO;
        });

    let (list, mut node, fill, border) = menu_list::frame();
    node.position_type = PositionType::Absolute;
    node.right = style::space::PANEL_COLUMN_RIGHT.val();
    node.top = style::space::BELOW_TOP_ROW.val();
    commands
        .spawn((
            StorageWindow,
            GlobalZIndex(style::WINDOW_Z + 1),
            kuluu_render_core::components::InGameEntity,
            list,
            node,
            fill,
            border,
        ))
        .with_children(|pane| {
            menu_list::spawn_slots(pane, STORAGE_CHOICES.len(), |row, slot| {
                row.insert(ProviderMenuRow {
                    slot,
                    selection: None,
                });
            });
        });

    // No title: the heading is the list's first row, inside the pane. The top
    // edges of the two windows line up, as in the reference.
    let (list, mut node, fill, border) = menu_list::frame();
    node.min_height = GRID_PANE_HEIGHT.val();
    let placeholder = transparent_placeholder(&mut images);
    let pieces = commands
        .spawn((
            PieceWindow,
            GlobalZIndex(style::WINDOW_Z),
            list,
            node,
            fill,
            border,
            BlankPiece(placeholder.clone()),
            RowIconCounts::default(),
            RowText::Item,
        ))
        .with_children(|pane| {
            menu_list::spawn_slots_in(pane, RowText::Item, PIECE_ROWS + 1, |row, _| {
                row.entry::<Node>()
                    .and_modify(|mut node| node.height = ICON_ROW_HEIGHT.val());
            });
            pane.spawn((list_view::scrollbar_dock(), ZIndex(1)))
                .with_children(|dock| list_view::spawn_scrollbar(dock, PieceTrack, PieceThumb));
        })
        .id();

    let (mut node, fill, border) = crate::hud::chrome::menu_frame();
    node.display = Display::None;
    node.width = style::pt(PANE_WIDTH_PX);
    node.min_height = GRID_PANE_HEIGHT.val();
    node.align_items = AlignItems::Center;
    let grid = commands
        .spawn((
            GridWindow,
            crate::hud::item_screen::CoversCompassClock,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            for row in EQUIP_GRID {
                window
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: style::space::GUTTER.val(),
                        ..default()
                    })
                    .with_children(|cells| {
                        for slot in row {
                            spawn_cell(cells, slot, placeholder.clone());
                        }
                    });
            }
        })
        .id();

    let row = commands
        .spawn((
            EditRow,
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: style::space::GUTTER.val(),
                ..default()
            },
        ))
        .add_children(&[grid, pieces])
        .id();
    let (mut node, fill, border) = detail_strip(crate::hud::chrome::menu_frame());
    node.display = Display::None;
    let detail = commands
        .spawn((
            PieceDetail,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|strip| {
            spawn_item_card(
                strip,
                (),
                DetailBadgeRow,
                |line| {
                    spawn_detail_icon(
                        line,
                        (
                            DetailPicture,
                            ImageNode::new(placeholder.clone()),
                            KeptEmptyPlate(true),
                        ),
                    );
                },
                detail_card_text(CardText::Name),
                |i| detail_body_text(CardText::Row(i)),
            );
        })
        .id();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            Node {
                position_type: PositionType::Absolute,
                top: style::space::BELOW_TOP_ROW.val(),
                left: style::space::MARGIN.val(),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: style::space::GUTTER.val(),
                ..default()
            },
        ))
        .add_children(&[row, detail]);
}

fn spawn_cell(p: &mut ChildSpawnerCommands, slot: EquipmentIndex, placeholder: Handle<Image>) {
    spawn_menu_cell(p, SetCell(slot), MenuCellArt::Slot, cell_node(), |cell| {
        let placement = || Node {
            position_type: PositionType::Absolute,
            ..default()
        };
        cell.spawn((
            SetCellLabel,
            Text::new(slot.abbr()),
            item_ui::text_font(style::text_size::SMALL.pt()),
            slot_name_style(),
            placement(),
        ));
        cell.spawn((
            SetIcon(slot),
            Node {
                width: style::pt(CELL_PX),
                height: style::pt(CELL_PX),
                flex_shrink: 0.0,
                display: Display::None,
                ..placement()
            },
            ImageNode::new(placeholder),
        ));
        cell.spawn((
            RemoveMark(slot),
            Text::new("X"),
            item_ui::text_font(style::text_size::NAME.pt() * 1.6),
            TextColor(theme::DANGER),
            Node {
                display: Display::None,
                ..placement()
            },
        ));
    });
}

/// The set list level under Options or a question, and the open level's
/// cursor, when Options is on top.
fn options_place(mode: &InputMode) -> Option<(usize, u8, usize)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let top = stack.current()?;
    let MenuKind::EquipSetOptions { set } = top.kind else {
        return None;
    };
    let list = stack.levels.get(stack.levels.len().checked_sub(2)?)?;
    matches!(list.kind, MenuKind::EquipSets { .. }).then_some((list.cursor, set, top.cursor))
}

fn present_options(
    mut commands: Commands,
    mode: Res<InputMode>,
    sets: Res<EquipmentSets>,
    rows: MainPaneRows,
    mut window: Query<(Entity, Option<&ChildOf>, &mut Node, &mut MenuList), With<OptionsWindow>>,
) {
    let Ok((entity, parent, mut node, mut list)) = window.single_mut() else {
        return;
    };
    let place = options_place(&mode);
    let anchor = place.and_then(|(row, _, _)| rows.at(row));
    if let Some(anchor) = anchor.filter(|a| parent.is_none_or(|p| p.parent() != *a)) {
        commands.entity(entity).insert(ChildOf(anchor));
    }
    let want = place
        .filter(|_| anchor.is_some())
        .map(|(_, _, cursor)| MenuList {
            rows: EQUIP_SET_OPTIONS
                .iter()
                .map(|label| MenuListRow {
                    enabled: *label != "Paste" || sets.clipboard.is_some(),
                    ..MenuListRow::pill(*label)
                })
                .collect(),
            cursor: Some(cursor),
            focused: true,
            ..default()
        });
    menu_list::present(&mut node, &mut list, want);
}

/// The set, the selected slot and whether the grid takes the keys, while the grid or its piece
/// list is open.
fn grid_place(mode: &InputMode, listed: EditList) -> Option<(u8, EquipmentIndex, bool)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let top = stack.current()?;
    match top.kind {
        MenuKind::EquipSetEdit { set } => Some((
            set,
            EquipmentIndex::from_index(top.cursor as u8).unwrap_or(EquipmentIndex::Main),
            listed.list_cursor().is_none(),
        )),
        MenuKind::EquipSetPiece { set, slot } | MenuKind::EquipSetStorage { set, slot } => Some((
            set,
            EquipmentIndex::from_index(slot).unwrap_or(EquipmentIndex::Main),
            false,
        )),
        _ => None,
    }
}

/// Shows the grid window and the strip under it, and marks the selected
/// cell. The framed pointer stands on it while the grid takes input.
fn present_grid(
    mode: Res<InputMode>,
    sets: Res<EquipmentSets>,
    mut windows: Query<&mut Node, Or<(With<GridWindow>, With<PieceDetail>)>>,
    mut cells: Query<(&SetCell, &mut MenuCellFocus, &mut MenuCellCursor)>,
) {
    let place = grid_place(&mode, sets.editor);
    let display = if place.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut windows {
        if node.display != display {
            node.display = display;
        }
    }
    for (cell, mut focus, mut cursor) in &mut cells {
        let selected = place.filter(|(_, selected, _)| *selected == cell.0);
        let want = MenuCellFocus(selected.is_some());
        if *focus != want {
            *focus = want;
        }
        let want = if selected.is_some_and(|(.., grid_focused)| grid_focused) {
            MenuCellCursor::Framed
        } else {
            MenuCellCursor::Hidden
        };
        if *cursor != want {
            *cursor = want;
        }
    }
}

/// The item icons the grid cells draw from.
#[derive(SystemParam)]
struct IconSource<'w> {
    dat_root: Res<'w, ItemDatRoot>,
    cache: ResMut<'w, ItemIconCache>,
    images: ResMut<'w, Assets<Image>>,
}

type IconQuery<'w, 's> =
    Query<'w, 's, (&'static SetIcon, &'static mut Node, &'static mut ImageNode)>;
type MarkQuery<'w, 's> = Query<'w, 's, (&'static RemoveMark, &'static mut Node), Without<SetIcon>>;

/// Fills each cell: the stored item's icon, a red X for Remove, nothing for Keep.
fn present_grid_pieces(
    mode: Res<InputMode>,
    sets: Res<EquipmentSets>,
    mut source: IconSource,
    mut icons: IconQuery,
    mut marks: MarkQuery,
) {
    let Some(value) = grid_place(&mode, sets.editor).and_then(|(set, ..)| sets.get(set)) else {
        return;
    };
    let piece = |slot: EquipmentIndex| value.pieces[slot as usize];
    for (icon, mut node, mut image) in &mut icons {
        let handle = match piece(icon.0) {
            SetPiece::Item { item_no, .. } => {
                let IconSource {
                    dat_root,
                    cache,
                    images,
                } = &mut source;
                cache.ensure(item_no, dat_root, images)
            }
            _ => None,
        };
        let display = match handle {
            Some(handle) => {
                if image.image != handle {
                    image.image = handle;
                }
                Display::Flex
            }
            None => Display::None,
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (mark, mut node) in &mut marks {
        let display = if piece(mark.0) == SetPiece::Remove {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

/// The cursor of the container list while it is on top.
fn storage_cursor(mode: &InputMode) -> Option<usize> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let top = stack.current()?;
    matches!(top.kind, MenuKind::EquipSetStorage { .. }).then_some(top.cursor)
}

fn present_storage(
    mode: Res<InputMode>,
    mut window: Query<(&mut Node, &mut MenuList), With<StorageWindow>>,
) {
    let Ok((mut node, mut list)) = window.single_mut() else {
        return;
    };
    let want = storage_cursor(&mode).map(|cursor| MenuList {
        rows: STORAGE_CHOICES
            .iter()
            .filter_map(|&id| ffxi_proto::map::container::name(id))
            .map(MenuListRow::pill)
            .collect(),
        cursor: Some(cursor),
        focused: true,
        ..default()
    });
    menu_list::present(&mut node, &mut list, want);
}

fn present_piece_list(
    mode: Res<InputMode>,
    sets: Res<EquipmentSets>,
    scene: Res<SceneState>,
    order: Res<EquipmentItemOrder>,
    mut source: IconSource,
    mut window: Query<
        (&mut Node, &mut MenuList, &BlankPiece, &mut RowIconCounts),
        With<PieceWindow>,
    >,
    mut track: Query<&mut Node, (With<PieceTrack>, Without<PieceWindow>)>,
    mut thumb: Query<&mut Node, PieceThumbOnly>,
) {
    let Ok((mut node, mut list, blank, mut counts)) = window.single_mut() else {
        return;
    };
    let mut icon = |piece: SetPiece| match piece {
        SetPiece::Item { item_no, .. } => source
            .cache
            .ensure(item_no, &source.dat_root, &mut source.images)
            .unwrap_or_else(|| blank.0.clone()),
        _ => blank.0.clone(),
    };
    let listed = sets.editor;
    let want = match &*mode {
        InputMode::Menu(stack) => stack.current().and_then(|top| {
            let (rows, cursor) = match top.kind {
                MenuKind::EquipSetEdit { .. } => (
                    grid_rows(&scene.snapshot, listed, &order),
                    listed.piece_first.map(|order| order.cursor),
                ),
                MenuKind::EquipSetPiece { slot, .. } => (
                    piece_rows(&scene.snapshot, slot, listed.container, &order),
                    Some(top.cursor),
                ),
                MenuKind::EquipSetStorage { .. } if listed.piece_first.is_some() => {
                    (grid_rows(&scene.snapshot, listed, &order), None)
                }
                MenuKind::EquipSetStorage { slot, .. } => (
                    piece_rows(&scene.snapshot, slot, listed.container, &order),
                    None,
                ),
                _ => return None,
            };
            let mut page = piece_list(
                &scene.snapshot,
                listed.container,
                rows,
                cursor,
                sets.piece_view,
                &mut icon,
            );
            // The list keeps its page and row while the chosen piece waits for a slot.
            page.list.focused &= listed
                .piece_first
                .is_none_or(|order| order.waiting.is_none());
            Some(page)
        }),
        _ => None,
    };
    if let (Some(page), Ok(mut track), Ok(mut thumb)) =
        (want.as_ref(), track.single_mut(), thumb.single_mut())
    {
        list_view::apply_scrollbar_page(
            &mut track,
            &mut thumb,
            page.start,
            page.total,
            PIECE_ROWS + 1,
        );
    }
    counts.set_if_neq(RowIconCounts(
        want.as_ref()
            .map(|page| page.counts.clone())
            .unwrap_or_default(),
    ));
    menu_list::present_with_min_width(
        &mut node,
        &mut list,
        want.map(|page| page.list),
        style::pt(PANE_WIDTH_PX),
    );
}

/// Scrolls the piece list by the pointer. Its first row is the heading.
fn drag_piece_grip(
    mut mode: ResMut<InputMode>,
    mut sets: ResMut<EquipmentSets>,
    scene: Res<SceneState>,
    order: Res<EquipmentItemOrder>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<PieceThumb>>,
) {
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    let (Some(top), Ok(thumb)) = (stack.current(), thumbs.single()) else {
        return;
    };
    let start = sets.piece_view.start;
    let page = PIECE_ROWS + 1;
    match top.kind {
        MenuKind::EquipSetPiece { slot, .. } => {
            let rows = piece_rows(&scene.snapshot, slot, sets.editor.container, &order);
            let next = drag.page_for(thumb, start, top.cursor, rows.len() + 1, page);
            let Some((start, cursor)) = next else {
                return;
            };
            sets.piece_view.start = start;
            sets.editor.list_row = cursor;
            if let InputMode::Menu(stack) = &mut *mode {
                if let Some(level) = stack.current_mut() {
                    level.cursor = cursor;
                }
            }
        }
        MenuKind::EquipSetEdit { .. } => {
            let Some(first) = sets.editor.piece_first.filter(|p| p.waiting.is_none()) else {
                return;
            };
            let total = grid_rows(&scene.snapshot, sets.editor, &order).len() + 1;
            let next = drag.page_for_own_cursor(thumb, start, first.cursor, total, page);
            if let Some((start, cursor)) = next {
                sets.piece_view.start = start;
                sets.editor.piece_first = Some(super::PieceFirst { cursor, ..first });
            }
        }
        _ => {}
    }
}

type PieceThumbOnly = (With<PieceThumb>, Without<PieceTrack>, Without<PieceWindow>);

/// The rows the piece list shows, and where they sit among all of its rows.
struct PiecePage {
    list: MenuList,
    /// The stack count over each row's picture.
    counts: Vec<Option<String>>,
    start: usize,
    total: usize,
}

/// The label colour of a piece row: the reference draws "Remove piece." and
/// "Keep same piece." in pale yellow.
fn piece_tint(piece: SetPiece, worn: bool) -> Option<Color> {
    match piece {
        SetPiece::Item { .. } => worn.then_some(item_ui::EQUIPPED),
        SetPiece::Remove | SetPiece::Keep => Some(item_ui::USABLE),
    }
}

/// A row of the piece list: its labels stand in one column beside the pictures.
fn piece_list_row(label: impl Into<String>, picture: Handle<Image>) -> MenuListRow {
    MenuListRow {
        icon: Some(picture),
        indent: Some(style::space::GUTTER),
        label_inset: Some(style::space::GUTTER),
        ..MenuListRow::new(label)
    }
}

/// The number in the heading's picture. The reference drew one for the first two
/// Mog Wardrobes and none for Inventory, Mog Safe or Mog Satchel; the other
/// containers are unobserved and draw nothing
/// (docs/ui-reference-frames-for-open-questions-implement-084c-w302-20261225.json).
fn storage_mark(container: u8) -> Option<&'static str> {
    use ffxi_proto::map::container::{LOC_WARDROBE, LOC_WARDROBE2};
    match container {
        LOC_WARDROBE => Some("1"),
        LOC_WARDROBE2 => Some("2"),
        _ => None,
    }
}

/// The piece list's page at `view`; the Storage Options row is its first entry
/// and scrolls away with the rest. The grid and the container list show it from
/// the top without a cursor.
fn piece_list(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    container: u8,
    rows: Vec<PieceRow>,
    cursor: Option<usize>,
    mut view: list_view::ListViewport,
    icon: &mut impl FnMut(SetPiece) -> Handle<Image>,
) -> PiecePage {
    let total = rows.len() + 1;
    match cursor {
        Some(cursor) => view.follow(cursor, total),
        None => view = list_view::ListViewport::default(),
    }
    let start = view.start;
    let mut counts = Vec::new();
    let mut drawn = Vec::new();
    if start == 0 {
        counts.push(storage_mark(container).map(str::to_owned));
        drawn.push(MenuListRow {
            header: true,
            ..piece_list_row(
                list_view::storage_heading_label(STORAGE_ROW),
                icon(SetPiece::Keep),
            )
        });
    }
    for row in rows
        .iter()
        .skip(start.saturating_sub(1))
        .take(PIECE_ROWS + 1 - drawn.len())
    {
        counts.push(piece_count(snapshot, row.piece));
        drawn.push(MenuListRow {
            label_tint: piece_tint(row.piece, row.worn),
            ..piece_list_row(row.label.clone(), icon(row.piece))
        });
    }
    // The pane keeps its empty plates down to its last row. The cursor never
    // reaches them.
    drawn.resize_with(PIECE_ROWS + 1, || {
        piece_list_row(String::new(), icon(SetPiece::Keep))
    });
    let list = MenuList {
        rows: drawn,
        cursor: cursor.map(|c| c - start),
        focused: cursor.is_some(),
        ..default()
    };
    PiecePage {
        list,
        counts,
        start,
        total,
    }
}

/// The stack count of a piece's picture, as the bag lists label it.
fn piece_count(snapshot: &kuluu_snapshot::SceneSnapshot, piece: SetPiece) -> Option<String> {
    let SetPiece::Item {
        item_no,
        container,
        index,
    } = piece
    else {
        return None;
    };
    let held = snapshot
        .container(container)?
        .items
        .iter()
        .find(|item| item.index == index)?;
    stack_count_label(item_no, held.quantity)
}

/// The item under the piece list's cursor. The grid's cursor names none.
fn piece_under_cursor(
    mode: &InputMode,
    listed: EditList,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    order: &EquipmentItemOrder,
) -> Option<(u16, (u8, u8))> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let top = stack.current()?;
    let (rows, cursor) = match top.kind {
        MenuKind::EquipSetPiece { slot, .. } => (
            piece_rows(snapshot, slot, listed.container, order),
            top.cursor,
        ),
        MenuKind::EquipSetEdit { .. } => (
            grid_rows(snapshot, listed, order),
            listed.piece_first?.cursor,
        ),
        _ => return None,
    };
    match rows.get(piece_row_index(cursor)?)?.piece {
        SetPiece::Item {
            item_no,
            container,
            index,
        } => Some((item_no, (container, index))),
        SetPiece::Keep | SetPiece::Remove => None,
    }
}

type CardTextQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static CardText,
        &'static mut Text,
        Option<&'static mut TintedText>,
        &'static mut Node,
    ),
    Without<DetailPicture>,
>;

/// Describes the item under the list cursor in the strip, with the card text
/// every item window shows.
fn present_piece_detail(
    mode: Res<InputMode>,
    sets: Res<EquipmentSets>,
    scene: Res<SceneState>,
    order: Res<EquipmentItemOrder>,
    mut source: IconSource,
    mut texts: CardTextQuery,
    mut pictures: Query<(&mut Node, &mut ImageNode), With<DetailPicture>>,
    mut badges: Query<&mut DetailBadges, With<DetailBadgeRow>>,
) {
    let snapshot = &scene.snapshot;
    let focus = piece_under_cursor(&mode, sets.editor, snapshot, &order);
    let item_no = focus.map(|(item_no, _)| item_no);
    let slot = focus.map(|(_, slot)| slot);
    let (name, rows) = match item_no {
        Some(_) => item_ui::focus_detail(
            item_no,
            item_ui::ItemInstance::from_slot(slot),
            snapshot,
            &source.dat_root,
            &mut source.cache,
        ),
        None => Default::default(),
    };
    for (part, mut text, mut tinted, mut node) in &mut texts {
        let line = match part {
            CardText::Name => Some(name.clone()),
            CardText::Row(i) => rows.get(*i).cloned(),
        };
        let display = if line.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        write_game_text(&mut text, tinted.as_mut(), line.unwrap_or_default());
    }
    let handle = item_no.and_then(|item_no| {
        let IconSource {
            dat_root,
            cache,
            images,
        } = &mut source;
        cache.ensure(item_no, dat_root, images)
    });
    for (mut node, mut image) in &mut pictures {
        let display = match &handle {
            Some(handle) => {
                if image.image != *handle {
                    image.image = handle.clone();
                }
                Display::Flex
            }
            None => Display::None,
        };
        if node.display != display {
            node.display = display;
        }
    }
    let badge_input = item_ui::with_slot(
        item_ui::badge_input(item_no, &source.dat_root, &mut source.cache),
        slot,
        snapshot,
    );
    for mut row in &mut badges {
        if row.input != badge_input {
            row.input = badge_input;
        }
    }
}

fn is_own_question(text: &str) -> bool {
    [
        super::EquipSetAsk::UseCurrent,
        super::EquipSetAsk::Paste,
        super::EquipSetAsk::Delete,
    ]
    .iter()
    .any(|ask| ask.question() == text)
}

/// Shows the set question in the shared Yes/No window while its level is
/// on top, and clears it when the level leaves.
fn publish_question(mode: Res<InputMode>, mut prompt: ResMut<YesNoPrompt>) {
    match confirm_on_top(&mode) {
        Some((_, ask, cursor)) => {
            let want = (ask.question().to_owned(), cursor);
            if prompt.0.as_ref() != Some(&want) {
                prompt.0 = Some(want);
            }
        }
        None => {
            if prompt
                .0
                .as_ref()
                .is_some_and(|(text, _)| is_own_question(text))
            {
                prompt.0 = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::equip_set::PieceFirst;
    use crate::hud::menu::{MainMenuPane, MainMenuRow};
    use crate::hud::typography::MenuLabelFace;
    use kuluu_render_ui::input_mode::MenuStack;

    #[test]
    fn the_window_covers_the_compass_and_clock() {
        crate::hud::item_screen::assert_covers_compass_clock::<super::GridWindow, _>(
            super::spawn_windows,
        );
    }

    #[test]
    fn options_hang_from_the_set_row() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Macros);
        stack.push(MenuKind::EquipSets { page: 1 });
        stack.current_mut().unwrap().cursor = 4;
        stack.push(MenuKind::EquipSetOptions { set: 24 });
        stack.current_mut().unwrap().cursor = 5;
        assert_eq!(options_place(&InputMode::Menu(stack)), Some((4, 24, 5)));
    }

    #[test]
    fn options_draw_their_rows_under_the_set_row() {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<EquipmentSets>()
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_windows)
            .add_systems(Update, present_options.before(menu_list::MenuListSet));
        menu_list::probe::add_draw(&mut app);
        // Another list's row at the same slot, spawned first, as a hidden
        // window leaves one.
        let other_pane = app.world_mut().spawn(Node::default()).id();
        app.world_mut().spawn((
            MainMenuRow { slot: 0 },
            Node::default(),
            ChildOf(other_pane),
        ));
        let pane = app.world_mut().spawn((MainMenuPane, Node::default())).id();
        let row = app
            .world_mut()
            .spawn((MainMenuRow { slot: 0 }, Node::default(), ChildOf(pane)))
            .id();
        app.update();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Macros);
        stack.push(MenuKind::EquipSets { page: 0 });
        stack.push(MenuKind::EquipSetOptions { set: 0 });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        app.update();
        let window = app
            .world_mut()
            .query_filtered::<Entity, With<OptionsWindow>>()
            .single(app.world())
            .unwrap();
        assert_eq!(
            app.world().get::<ChildOf>(window).map(ChildOf::parent),
            Some(row)
        );
        let labels: Vec<_> = menu_list::probe::shown(app.world(), window)
            .into_iter()
            .map(|shown| shown.label)
            .collect();
        assert_eq!(labels, EQUIP_SET_OPTIONS);
        let list = app.world().get::<MenuList>(window).expect("the list");
        assert!(
            list.rows.iter().all(|row| row.pill),
            "each Options row draws on a pill"
        );
        let mut clickable: Vec<usize> = app
            .world_mut()
            .query::<(&ProviderMenuRow, &ChildOf)>()
            .iter(app.world())
            .filter(|(_, parent)| parent.parent() == window)
            .map(|(row, _)| row.slot)
            .collect();
        clickable.sort_unstable();
        assert_eq!(
            clickable,
            (0..EQUIP_SET_OPTIONS.len()).collect::<Vec<_>>(),
            "each Options row takes a click"
        );
    }

    #[test]
    fn the_grid_marks_one_shared_cell_and_clears_it_when_closed() {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<EquipmentSets>()
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_windows)
            .add_systems(Update, present_grid);
        let marks = |app: &mut App| {
            let cells: Vec<(bool, MenuCellCursor)> = app
                .world_mut()
                .query_filtered::<(&MenuCellFocus, &MenuCellCursor), With<SetCell>>()
                .iter(app.world())
                .map(|(focus, cursor)| (focus.0, *cursor))
                .collect();
            assert_eq!(cells.len(), 16, "every slot is a shared cell");
            let focused = cells.iter().filter(|(focus, _)| *focus).count();
            let framed = cells
                .iter()
                .filter(|(_, cursor)| *cursor == MenuCellCursor::Framed)
                .count();
            (focused, framed)
        };
        let mut stack = MenuStack::root();
        stack.push(MenuKind::EquipSetEdit { set: 0 });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack.clone());
        app.update();
        assert_eq!(marks(&mut app), (1, 1));
        stack.push(MenuKind::EquipSetPiece { set: 0, slot: 0 });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        assert_eq!(marks(&mut app), (1, 0), "the piece list takes the pointer");
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(marks(&mut app), (0, 0));
    }

    #[test]
    fn the_slot_names_take_the_shared_slot_name_style() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_windows);
        app.update();
        let world = app.world_mut();
        let styles: Vec<(Color, TextShadow)> = world
            .query_filtered::<(&TextColor, &TextShadow), (With<SetCellLabel>, With<MenuLabelFace>)>(
            )
            .iter(world)
            .map(|(color, edge)| (color.0, *edge))
            .collect();
        assert_eq!(styles, [(theme::TEXT, style::text_outline()); 16]);
    }

    /// The reference draws these rows upright, each picture on the grey plate of its Equipment
    /// list.
    #[test]
    fn the_piece_rows_take_the_item_list_face() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_windows);
        menu_list::probe::add_draw(&mut app);
        app.update();
        let pane = app
            .world_mut()
            .query_filtered::<Entity, With<PieceWindow>>()
            .single(app.world())
            .unwrap();
        app.world_mut().get_mut::<MenuList>(pane).unwrap().rows =
            vec![MenuListRow::new("Hume Tunic")];
        app.update();
        let styles = menu_list::probe::label_styles(app.world(), pane);
        assert_eq!(
            styles[0],
            (
                style::text_size::LIST.into(),
                style::text_size::ITEM_TRACKING_PX,
                false,
                true
            )
        );
    }

    #[test]
    fn storage_options_heads_the_list_and_takes_the_cursor_first() {
        let snapshot = ammo_snapshot();
        let order = EquipmentItemOrder::default();
        let mut icon = |_: SetPiece| Handle::<Image>::default();
        let ammo = EquipmentIndex::Ammo as u8;
        let rows = piece_rows(&snapshot, ammo, 0, &order);
        let view = list_view::ListViewport::default();
        let page = piece_list(&snapshot, 0, rows, Some(0), view, &mut icon);
        let heading = &page.list.rows[0];
        assert!(heading.header);
        assert_eq!(heading.label, list_view::storage_heading_label(STORAGE_ROW));
        assert_eq!(page.list.cursor, Some(0));
        assert_eq!(page.total, 4, "the heading counts as an entry");
    }

    #[test]
    fn the_piece_list_sits_beside_the_grid() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_windows);
        app.update();
        let world = app.world_mut();
        let (row, direction, children) = world
            .query_filtered::<(Entity, &Node, &Children), With<EditRow>>()
            .single(world)
            .map(|(row, node, children)| (row, node.flex_direction, children.to_vec()))
            .unwrap();
        assert_eq!(direction, FlexDirection::Row);
        assert_eq!(children.len(), 2);
        assert!(world.get::<GridWindow>(children[0]).is_some());
        assert!(world.get::<PieceWindow>(children[1]).is_some());
        for child in children {
            assert_eq!(world.get::<ChildOf>(child).unwrap().parent(), row);
            let node = world.get::<Node>(child).unwrap();
            assert_eq!(node.position_type, PositionType::Relative);
            assert_eq!(node.margin, UiRect::ZERO);
        }
    }

    #[test]
    fn the_piece_rows_take_the_picture_pitch_and_the_list_a_scroll_bar() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_windows);
        app.update();
        let world = app.world_mut();
        let pane = world
            .query_filtered::<Entity, With<PieceWindow>>()
            .single(world)
            .unwrap();
        let rows: Vec<Val> = world
            .get::<Children>(pane)
            .unwrap()
            .iter()
            .filter(|child| world.get::<bevy::ui_widgets::Button>(*child).is_some())
            .map(|child| world.get::<Node>(child).unwrap().height)
            .collect();
        assert_eq!(rows, vec![ICON_ROW_HEIGHT.val(); PIECE_ROWS + 1]);
        let thumb = world
            .query_filtered::<Entity, With<PieceThumb>>()
            .single(world)
            .unwrap();
        let track = world.get::<ChildOf>(thumb).unwrap().parent();
        assert!(world.get::<PieceTrack>(track).is_some());
        let dock = world.get::<ChildOf>(track).unwrap().parent();
        assert_eq!(world.get::<ChildOf>(dock).unwrap().parent(), pane);
    }

    #[test]
    fn the_grid_and_the_strip_take_the_shared_pane_sizes() {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<EquipmentSets>()
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_windows)
            .add_systems(Update, present_grid);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::EquipSetEdit { set: 0 });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        let world = app.world_mut();
        let grid = world
            .query_filtered::<&Node, With<GridWindow>>()
            .single(world)
            .unwrap()
            .clone();
        assert_eq!(grid.width, style::pt(PANE_WIDTH_PX));
        assert_eq!(grid.min_height, GRID_PANE_HEIGHT.val());
        for node in world.query_filtered::<&Node, With<SetCell>>().iter(world) {
            assert_eq!(node.width, style::pt(CELL_PX));
            assert_eq!(node.height, style::pt(CELL_PX));
        }
        let strip = world
            .query_filtered::<&Node, With<PieceDetail>>()
            .single(world)
            .unwrap()
            .clone();
        assert_eq!(strip.display, Display::Flex);
        let (want, ..) = detail_strip(crate::hud::chrome::menu_frame());
        assert_eq!(
            (strip.width, strip.min_height),
            (want.width, want.min_height)
        );
        assert_eq!(world.query::<&DetailPicture>().iter(world).count(), 1);
    }

    #[test]
    fn the_container_list_draws_pill_rows_that_take_a_click() {
        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_windows)
            .add_systems(Update, present_storage.before(menu_list::MenuListSet));
        menu_list::probe::add_draw(&mut app);
        app.update();
        let window = app
            .world_mut()
            .query_filtered::<Entity, With<StorageWindow>>()
            .single(app.world())
            .unwrap();
        let hidden = app.world().get::<Node>(window).unwrap().display;
        assert_eq!(hidden, Display::None);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::EquipSetStorage { set: 0, slot: 0 });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        app.update();
        let labels: Vec<_> = menu_list::probe::shown(app.world(), window)
            .into_iter()
            .map(|shown| shown.label)
            .collect();
        assert_eq!(labels.len(), STORAGE_CHOICES.len());
        assert_eq!(labels.first().map(String::as_str), Some("Inventory"));
        assert_eq!(labels.last().map(String::as_str), Some("Mog Wardrobe 8"));
        let list = app.world().get::<MenuList>(window).expect("the list");
        assert_eq!(list.cursor, Some(0));
        assert!(list.rows.iter().all(|row| row.pill));
        let clickable = app
            .world_mut()
            .query::<(&ProviderMenuRow, &ChildOf)>()
            .iter(app.world())
            .filter(|(_, parent)| parent.parent() == window)
            .count();
        assert_eq!(clickable, STORAGE_CHOICES.len());
    }

    #[test]
    fn the_heading_picture_numbers_the_wardrobes_the_reference_showed() {
        use ffxi_proto::map::container::*;
        let snapshot = kuluu_snapshot::SceneSnapshot::default();
        let order = EquipmentItemOrder::default();
        let mut icon = |_: SetPiece| Handle::<Image>::default();
        let mut heading = |container| {
            let rows = piece_rows(&snapshot, 0, container, &order);
            let view = list_view::ListViewport::default();
            piece_list(&snapshot, container, rows, Some(0), view, &mut icon).counts[0].clone()
        };
        assert_eq!(heading(LOC_WARDROBE), Some("1".to_string()));
        assert_eq!(heading(LOC_WARDROBE2), Some("2".to_string()));
        for blank in [LOC_INVENTORY, LOC_MOGSAFE, LOC_MOGSATCHEL] {
            assert_eq!(heading(blank), None);
        }
    }

    #[test]
    fn a_scrolled_piece_list_carries_the_heading_off_the_pane() {
        let items = (1..=11u8)
            .map(|index| {
                serde_json::from_value(serde_json::json!({
                    "container": 0, "index": index, "item_no": 16448, "quantity": 1
                }))
                .unwrap()
            })
            .collect();
        let mut snapshot = kuluu_snapshot::SceneSnapshot::default();
        snapshot.containers.push(kuluu_snapshot::ContainerView {
            id: 0,
            capacity: 80,
            items,
        });
        let order = EquipmentItemOrder::default();
        let mut icon = |_: SetPiece| Handle::<Image>::default();
        let rows = piece_rows(&snapshot, 0, 0, &order);
        let view = list_view::ListViewport { start: 4 };
        let page = piece_list(&snapshot, 0, rows, Some(13), view, &mut icon);
        assert_eq!((page.start, page.total), (4, 14));
        assert_eq!(page.list.rows.len(), PIECE_ROWS + 1);
        assert!(page.list.rows.iter().all(|row| !row.header));
        assert!(page.list.rows.iter().all(|row| !row.label.is_empty()));
        assert_eq!(page.list.cursor, Some(PIECE_ROWS));
    }

    /// An ammunition stack of 98 and the set piece list open on the ammo slot.
    fn ammo_snapshot() -> kuluu_snapshot::SceneSnapshot {
        let item = serde_json::from_value(serde_json::json!({
            "container": 0, "index": 1, "item_no": 17326, "quantity": 98
        }))
        .unwrap();
        let mut snapshot = kuluu_snapshot::SceneSnapshot::default();
        snapshot.containers.push(kuluu_snapshot::ContainerView {
            id: 0,
            capacity: 80,
            items: vec![item],
        });
        snapshot
    }

    #[test]
    fn an_ammo_row_counts_its_stack_and_is_described_under_the_list_cursor() {
        let snapshot = ammo_snapshot();
        let order = EquipmentItemOrder::default();
        let ammo = EquipmentIndex::Ammo as u8;
        let mut icon = |_: SetPiece| Handle::<Image>::default();
        let rows = piece_rows(&snapshot, ammo, 0, &order);
        let view = list_view::ListViewport::default();
        let page = piece_list(&snapshot, 0, rows, Some(2), view, &mut icon);
        assert_eq!(page.counts, [None, None, None, Some("98".to_string())]);

        let at_in = |kind, cursor, listed| {
            let mut stack = MenuStack::root();
            stack.push(kind);
            stack.current_mut().unwrap().cursor = cursor;
            piece_under_cursor(&InputMode::Menu(stack), listed, &snapshot, &order)
        };
        let at = |kind, cursor| at_in(kind, cursor, EditList::default());
        let list = MenuKind::EquipSetPiece { set: 0, slot: ammo };
        assert_eq!(at(list, 3), Some((17326, (0, 1))));
        assert_eq!(at(list, 0), None, "Storage Options names no item");
        assert_eq!(at(list, 1), None, "Remove piece. names no item");
        let edit = MenuKind::EquipSetEdit { set: 0 };
        assert_eq!(at(edit, ammo as usize), None);
        let piece_first = EditList {
            piece_first: Some(PieceFirst {
                cursor: 3,
                waiting: None,
            }),
            ..Default::default()
        };
        assert_eq!(at_in(edit, 0, piece_first), Some((17326, (0, 1))));
    }

    #[test]
    fn piece_list_pages_and_starts_with_remove_and_keep() {
        let snapshot = kuluu_snapshot::SceneSnapshot::default();
        let mut icon = |_: SetPiece| Handle::<Image>::default();
        let order = EquipmentItemOrder::default();
        let rows = || piece_rows(&snapshot, 0, 0, &order);
        let view = list_view::ListViewport::default();
        let page = piece_list(&snapshot, 0, rows(), Some(1), view, &mut icon);
        assert_eq!((page.start, page.total), (0, 3));
        let list = page.list;
        assert!(
            list.rows.iter().all(|row| row.icon.is_some()),
            "every row draws a picture"
        );
        let labels: Vec<_> = list.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels[..3],
            [
                "Storage Options \u{25B6}",
                "Remove piece.",
                "Keep same piece."
            ]
        );
        assert_eq!(
            labels[3..],
            [""; PIECE_ROWS - 2],
            "empty plates fill the pane"
        );
        assert_eq!(list.cursor, Some(1));
        assert!(
            list.rows[1..3]
                .iter()
                .all(|row| row.label_tint == Some(item_ui::USABLE)),
            "the two actions read in pale yellow"
        );
        assert!(
            !piece_list(&snapshot, 0, rows(), None, view, &mut icon)
                .list
                .focused
        );
    }
}
