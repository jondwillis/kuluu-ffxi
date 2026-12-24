//! The Edit Equip. Set windows: Options beside the set list, the slot grid,
//! the piece list and the Yes/No questions.
//!
//! The reference kept the set list drawn while Options, a question, or the
//! rename caret was up. The
//! grid sits at the top left with the piece list beside it and a strip under
//! both, as the reference lays them out.

use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::ecs::system::{EntityCommands, SystemParam};
use bevy::prelude::*;

use super::{confirm_on_top, piece_rows, EquipmentSets, SetPiece};
use crate::hud::equipment_screen::EQUIP_GRID;
use crate::hud::exchange_panes::{cell_node, detail_strip, CELL_PX, PANE_WIDTH_PX};
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_ui::{self, theme, transparent_placeholder};
use crate::hud::macro_menu::EQUIP_SET_OPTIONS;
use crate::hud::menu::{MainMenuRow, ProviderMenuRow};
use crate::hud::menu_cell_art::{
    self, spawn_menu_cell, MenuCellArt, MenuCellCursor, MenuCellFocus,
};
use crate::hud::menu_list::{self, MenuList, MenuListRow};
use crate::hud::style;
use crate::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render_core::equip_slot::EquipmentIndex;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

/// Height of the grid window, as tall as the reference's grid pane.
const GRID_PANE_HEIGHT: style::Length = style::Length::points(189.0);

/// Piece-list rows drawn at once; the list pages by this count. The reference
/// pane beside the grid shows nine rows.
pub const PIECE_ROWS: usize = 9;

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
        if !app.is_plugin_added::<menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(menu_cell_art::MenuCellArtPlugin);
        }
        app.init_resource::<EquipmentSets>()
            .init_resource::<YesNoPrompt>()
            .add_systems(self.spawn_schedule, spawn_windows)
            .add_systems(
                Update,
                (
                    present_options,
                    present_grid,
                    present_grid_pieces,
                    present_piece_list,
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
struct GridTitle;

#[derive(Component)]
struct PieceWindow;

/// Holds the grid window and, to its right, the piece list.
#[derive(Component)]
struct EditRow;

/// The strip under the grid and the piece list.
#[derive(Component)]
struct PieceDetail;

/// The strip's one icon cell. The reference draws it empty while the grid
/// cursor is on a slot with no piece.
#[derive(Component, Clone, Copy)]
struct DetailCell;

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
    title: &'static str,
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

    let pieces = titled_list(
        &mut commands,
        (PieceWindow, GlobalZIndex(style::WINDOW_Z)),
        "Storage Options",
        PIECE_ROWS,
        |_, _| {},
    );
    // The top edges of the two windows line up, as in the reference.
    commands
        .entity(pieces)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.margin = UiRect::ZERO;
            node.min_height = GRID_PANE_HEIGHT.val();
        });

    let placeholder = transparent_placeholder(&mut images);
    let (mut node, fill, border) = crate::hud::chrome::menu_frame();
    node.display = Display::None;
    node.width = style::pt(PANE_WIDTH_PX);
    node.min_height = GRID_PANE_HEIGHT.val();
    node.align_items = AlignItems::Center;
    let grid = commands
        .spawn((
            GridWindow,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            crate::hud::chrome::spawn_title_row(window, |row| {
                style::spawn_title(row, GridTitle, "");
            });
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
            spawn_menu_cell(strip, DetailCell, MenuCellArt::Slot, cell_node(), |_| {});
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
            TextColor(theme::MUTED),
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
    rows: Query<(Entity, &MainMenuRow)>,
    mut window: Query<(Entity, Option<&ChildOf>, &mut Node, &mut MenuList), With<OptionsWindow>>,
) {
    let Ok((entity, parent, mut node, mut list)) = window.single_mut() else {
        return;
    };
    let place = options_place(&mode);
    let anchor = place.and_then(|(row, _, _)| {
        rows.iter()
            .find(|(_, r)| r.slot == row)
            .map(|(entity, _)| entity)
    });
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
                    ..MenuListRow::new(*label)
                })
                .collect(),
            cursor: Some(cursor),
            focused: true,
            ..default()
        });
    menu_list::present(&mut node, &mut list, want);
}

/// The set and selected slot while the grid or its piece list is open.
fn grid_place(mode: &InputMode) -> Option<(u8, EquipmentIndex, bool)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let top = stack.current()?;
    match top.kind {
        MenuKind::EquipSetEdit { set } => Some((
            set,
            EquipmentIndex::from_index(top.cursor as u8).unwrap_or(EquipmentIndex::Main),
            true,
        )),
        MenuKind::EquipSetPiece { set, slot } => Some((
            set,
            EquipmentIndex::from_index(slot).unwrap_or(EquipmentIndex::Main),
            false,
        )),
        _ => None,
    }
}

/// Shows the grid window with the set's name and the strip under it, and marks
/// the selected cell. The framed pointer stands on it while the grid takes input.
fn present_grid(
    mode: Res<InputMode>,
    sets: Res<EquipmentSets>,
    mut windows: Query<&mut Node, Or<(With<GridWindow>, With<PieceDetail>)>>,
    mut title: Query<&mut Text, With<GridTitle>>,
    mut cells: Query<(&SetCell, &mut MenuCellFocus, &mut MenuCellCursor)>,
) {
    let place = grid_place(&mode);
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
    let Some((set, ..)) = place else {
        return;
    };
    let Some(value) = sets.get(set) else {
        return;
    };
    for mut text in &mut title {
        if text.0 != value.name {
            text.0.clone_from(&value.name);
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
    let Some(value) = grid_place(&mode).and_then(|(set, ..)| sets.get(set)) else {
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

fn present_piece_list(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    mut window: Query<(&mut Node, &mut MenuList), With<PieceWindow>>,
) {
    let Ok((mut node, mut list)) = window.single_mut() else {
        return;
    };
    let want = match &*mode {
        InputMode::Menu(stack) => stack.current().and_then(|top| match top.kind {
            MenuKind::EquipSetEdit { .. } => {
                Some(piece_list(&scene.snapshot, top.cursor as u8, None))
            }
            MenuKind::EquipSetPiece { slot, .. } => {
                Some(piece_list(&scene.snapshot, slot, Some(top.cursor)))
            }
            _ => None,
        }),
        _ => None,
    };
    menu_list::present_with_min_width(&mut node, &mut list, want, style::pt(PANE_WIDTH_PX));
}

/// One page of the piece list. The grid shows it without a cursor.
fn piece_list(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    slot: u8,
    cursor: Option<usize>,
) -> MenuList {
    let rows = piece_rows(snapshot, slot);
    let start = cursor.map_or(0, |c| c - c % PIECE_ROWS);
    MenuList {
        rows: rows
            .iter()
            .skip(start)
            .take(PIECE_ROWS)
            .map(|row| MenuListRow {
                label_tint: row.worn.then_some(item_ui::EQUIPPED),
                ..MenuListRow::new(row.label.clone())
            })
            .collect(),
        cursor: cursor.map(|c| c - start),
        focused: cursor.is_some(),
        ..default()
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
    use kuluu_render_ui::input_mode::MenuStack;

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
        let row = app
            .world_mut()
            .spawn((MainMenuRow { slot: 0 }, Node::default()))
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
        assert_eq!(world.query::<&DetailCell>().iter(world).count(), 1);
    }

    #[test]
    fn piece_list_pages_and_starts_with_remove_and_keep() {
        let snapshot = kuluu_snapshot::SceneSnapshot::default();
        let list = piece_list(&snapshot, 0, Some(1));
        let labels: Vec<_> = list.rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["Remove piece.", "Keep same piece."]);
        assert_eq!(list.cursor, Some(1));
        assert!(!piece_list(&snapshot, 0, None).focused);
    }
}
