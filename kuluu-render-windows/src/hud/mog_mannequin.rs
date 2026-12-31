//! The slot grid, item list and item card that dress a placed mannequin
//! (docs/mog-house-mannequin-dress-paired-implement-1462-w84-20261223.json).
//!
//! The reference drew the 4x4 slot grid with Unequip All at the upper left, the
//! Storage gear beside it and the card of the item under the cursor below
//! both. The session writes the frame; the dialog input owns the cursor; this
//! module only draws.

use bevy::prelude::*;
use kuluu_snapshot::{
    MannequinFrame, MannequinRow, MannequinRowState, MogHouseMenuLevel, MANNEQUIN_CELLS,
    MANNEQUIN_UNEQUIP_ALL,
};

use super::chrome::menu_frame;
use super::detail_line_fit::FitDetailTitle;
use super::dialog::{mog_house_menu_frame, MogHouseMenuOwned};
use super::exchange_panes::{self, CELL_PX};
use super::item_dat_root::{ItemDatRoot, ItemIconCache};
use super::item_grid::slot_name_style;
use super::item_screen::{
    detail_body_text, detail_card_text, detail_columns_frame, spawn_detail_columns,
    CoversCompassClock, KeptEmptyPlate,
};
use super::item_ui::{self, text_font, theme};
use super::layout::{HudPlace, HudRegion};
use super::list_view;
use super::menu_cell_art::{self, MenuCellArt, MenuCellCursor, MenuCellFocus, DIM_FILL};
use super::menu_list::{self, MenuList};
use super::mog_layout_list::page_top;
use super::style::{self, pt};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHidden;
use kuluu_render_ui::input_mode::InputMode;

const ROWS: usize = list_view::LIST_ROWS;
const GRID_COLUMNS: usize = 4;
const GRID_WIDTH: f32 = 182.0;
const LIST_WIDTH: f32 = 182.0;
const CARD_WIDTH: f32 = GRID_WIDTH + LIST_WIDTH + 2.0;
const CARD_LINES: usize = 8;

#[derive(Component)]
pub struct MogMannequinWindow;

/// A slot cell, by its place in [`MANNEQUIN_CELLS`].
#[derive(Component)]
pub(super) struct Cell(usize);

#[derive(Component)]
pub(super) struct CellLabel(usize);

#[derive(Component)]
pub(super) struct CellIcon(usize);

/// Fades the cell of a slot the mannequin cannot use.
#[derive(Component)]
pub(super) struct UnusableVeil(usize);

#[derive(Component)]
pub(super) struct UnequipAll;

#[derive(Component)]
pub(super) struct ListBar(usize);

#[derive(Component)]
pub(super) struct ListIcon(usize);

#[derive(Component)]
pub(super) struct ListName(usize);

#[derive(Component)]
pub(super) struct ListCount;

#[derive(Component)]
pub(super) struct ListRow;

/// Line 0 is the item name; the card text follows.
#[derive(Component)]
pub(super) struct CardLine(usize);

#[derive(Component)]
pub(super) struct CardIcon;

pub(super) fn spawn_mannequin_window(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = item_ui::transparent_placeholder(&mut images);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            MogMannequinWindow,
            CoversCompassClock,
            HudPlace::at(HudRegion::LeftStack),
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Column,
                row_gap: pt(3.0),
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|root| {
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: pt(2.0),
                align_items: AlignItems::Stretch,
                ..default()
            })
            .with_children(|top| {
                spawn_grid(top, &placeholder);
                spawn_list(top, &placeholder);
            });
            spawn_card(root, placeholder);
        });
}

fn spawn_grid(parent: &mut ChildSpawnerCommands, placeholder: &Handle<Image>) {
    let (mut grid, fill, border) = menu_frame();
    grid.width = pt(GRID_WIDTH);
    grid.flex_direction = FlexDirection::Column;
    grid.align_items = AlignItems::Center;
    grid.padding = UiRect::axes(pt(4.0), pt(8.0));
    grid.row_gap = pt(1.0);
    parent.spawn((grid, fill, border)).with_children(|grid| {
        for row in 0..MANNEQUIN_CELLS.len() / GRID_COLUMNS {
            grid.spawn(Node {
                column_gap: pt(1.0),
                ..default()
            })
            .with_children(|line| {
                for column in 0..GRID_COLUMNS {
                    spawn_cell(line, row * GRID_COLUMNS + column, placeholder.clone());
                }
            });
        }
        grid.spawn((
            UnequipAll,
            unequip_all_button(false, true),
            Node {
                margin: UiRect::top(pt(4.0)),
                flex_direction: FlexDirection::Column,
                ..default()
            },
        ))
        .with_children(|list| menu_list::spawn_slots(list, 1, |_, _| {}));
    });
}

/// The button is dim, also under the cursor, while the mannequin is `bare`
/// (docs/charts/mog-house-mannequin-equip.md).
fn unequip_all_button(focused: bool, bare: bool) -> MenuList {
    let mut button = menu_list::centered_pill_button("Unequip All", focused);
    for row in &mut button.rows {
        row.enabled = !bare;
    }
    button
}

/// The share of the dimming fill that leaves the bevel of an unusable cell visible, as
/// the reference mannequin window does.
const UNUSABLE_DIM_SHARE: f32 = 0.5;

/// Whether an unusable slot's cell is faded. The cursor lifts the fade.
fn veil(cell: usize, here: bool) -> Visibility {
    if MANNEQUIN_CELLS[cell].1.is_none() && !here {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// The pointer of a grid cell. The list level leaves the pointer to the list.
fn cell_cursor(here: bool, listing: bool) -> MenuCellCursor {
    if here && !listing {
        MenuCellCursor::Framed
    } else {
        MenuCellCursor::Hidden
    }
}

fn spawn_cell(line: &mut ChildSpawnerCommands, cell: usize, placeholder: Handle<Image>) {
    let node = exchange_panes::cell_node();
    menu_cell_art::spawn_menu_cell(line, Cell(cell), MenuCellArt::Slot, node, |plate| {
        let outer = || Node {
            position_type: PositionType::Absolute,
            left: pt(-1.0),
            top: pt(-1.0),
            width: pt(CELL_PX),
            height: pt(CELL_PX),
            ..default()
        };
        plate.spawn((
            UnusableVeil(cell),
            outer(),
            BackgroundColor(DIM_FILL.with_alpha(DIM_FILL.alpha() * UNUSABLE_DIM_SHARE)),
            veil(cell, false),
        ));
        plate.spawn((
            CellLabel(cell),
            Text::new(MANNEQUIN_CELLS[cell].0),
            text_font(10.0),
            slot_name_style(),
        ));
        plate.spawn((
            CellIcon(cell),
            Node {
                position_type: PositionType::Absolute,
                left: pt(0.0),
                top: pt(0.0),
                width: pt(CELL_PX - 2.0),
                height: pt(CELL_PX - 2.0),
                ..default()
            },
            ImageNode::new(placeholder),
        ));
    });
}

fn spawn_list(parent: &mut ChildSpawnerCommands, placeholder: &Handle<Image>) {
    let (mut list, fill, border) = menu_frame();
    list.width = pt(LIST_WIDTH);
    list.flex_direction = FlexDirection::Column;
    list.padding = UiRect {
        left: pt(2.0),
        right: pt(2.0),
        top: pt(3.0),
        bottom: pt(5.0),
    };
    parent.spawn((list, fill, border)).with_children(|list| {
        for slot in 0..ROWS {
            list_view::spawn_compact_item_row(
                list,
                placeholder.clone(),
                ListRow,
                ListBar(slot),
                ListIcon(slot),
                ListCount,
                ListName(slot),
            );
        }
    });
}

fn spawn_card(parent: &mut ChildSpawnerCommands, placeholder: Handle<Image>) {
    let (mut card, fill, border) = detail_columns_frame();
    card.width = pt(CARD_WIDTH);
    card.display = Display::Flex;
    let line_node = || Node {
        display: Display::None,
        ..default()
    };
    parent.spawn((card, fill, border)).with_children(|card| {
        spawn_detail_columns(
            card,
            (CardIcon, ImageNode::new(placeholder), KeptEmptyPlate(true)),
            |text| {
                text.spawn((
                    detail_card_text(CardLine(0)),
                    FitDetailTitle,
                    TextLayout::no_wrap(),
                    line_node(),
                ));
                for line in 1..=CARD_LINES {
                    text.spawn((detail_body_text(CardLine(line)), line_node()));
                }
            },
        );
    });
}

/// What the window draws for one frame and cursor.
#[derive(Debug, Clone, PartialEq)]
struct View {
    /// The grid cell drawn focused.
    cell: Option<usize>,
    unequip_all: bool,
    /// The mannequin wears nothing.
    bare: bool,
    worn: [Option<u16>; 8],
    rows: Vec<MannequinRow>,
    /// The list row under the cursor, on a list level.
    row: Option<usize>,
    /// The list row whose item waits for its slot. It stays lit.
    held: Option<usize>,
    /// The item of the card.
    card: Option<u16>,
}

fn view(level: MogHouseMenuLevel, frame: MannequinFrame, cursor: usize) -> View {
    let focused = frame.focus.and_then(|slot| {
        MANNEQUIN_CELLS
            .iter()
            .position(|&(_, cell)| cell == Some(slot))
    });
    let (cell, unequip_all, row) = match level {
        MogHouseMenuLevel::MannequinPick | MogHouseMenuLevel::MannequinList => {
            (focused, false, Some(cursor))
        }
        MogHouseMenuLevel::MannequinUnequipAll => (None, true, None),
        _ => {
            let all = cursor == MANNEQUIN_UNEQUIP_ALL as usize;
            ((!all).then_some(cursor), all, None)
        }
    };
    let card = match row {
        Some(row) => frame.rows.get(row).map(|row| row.item),
        None => cell
            .and_then(|cell| MANNEQUIN_CELLS.get(cell)?.1)
            .and_then(|slot| frame.worn[usize::from(slot)]),
    };
    View {
        cell,
        unequip_all,
        bare: frame.wears_nothing(),
        worn: frame.worn,
        rows: frame.rows,
        row,
        held: frame.held.map(usize::from),
        card,
    }
}

fn row_tint(state: MannequinRowState) -> Color {
    match state {
        MannequinRowState::Free => theme::LIST_TEXT,
        MannequinRowState::Worn => theme::GOOD,
        MannequinRowState::Unavailable => theme::FAINT,
    }
}

type NameFilter = (Without<CellLabel>, Without<CardLine>);

pub(super) fn update_mannequin_window(
    state: Res<SceneState>,
    mode: Res<InputMode>,
    owned: Res<MogHouseMenuOwned>,
    hud_hidden: Option<Res<HudHidden>>,
    root: Res<ItemDatRoot>,
    mut cache: ResMut<ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut top: Local<usize>,
    mut nodes: ParamSet<(
        Query<&mut Node, With<MogMannequinWindow>>,
        Query<(&Cell, &mut MenuCellFocus, &mut MenuCellCursor)>,
        Query<&mut MenuList, With<UnequipAll>>,
        Query<(&ListBar, &mut Visibility)>,
        Query<(&CardLine, &mut Text, &mut Node)>,
        Query<(&UnusableVeil, &mut Visibility), Without<CellLabel>>,
    )>,
    mut labels: Query<(&CellLabel, &mut TextColor, &mut Visibility), Without<ListBar>>,
    mut names: Query<(&ListName, &mut Text, &mut TextColor), NameFilter>,
    mut icons: Query<
        (
            Option<&CellIcon>,
            Option<&ListIcon>,
            Has<CardIcon>,
            &mut ImageNode,
        ),
        Or<(With<CellIcon>, With<ListIcon>, With<CardIcon>)>,
    >,
) {
    let snap = &state.snapshot;
    let hidden = hud_hidden.as_deref().is_some_and(HudHidden::any);
    let cursor = match &*mode {
        InputMode::Dialog(cursor) => cursor.cursor as usize,
        _ => 0,
    };
    let shown = snap
        .dialog
        .as_ref()
        .filter(|dialog| mog_house_menu_frame(dialog, Some(&owned), hidden))
        .and_then(|dialog| {
            Some(view(
                dialog.mog_house_menu_level()?,
                dialog.mannequin_frame()?,
                cursor,
            ))
        });
    for mut node in &mut nodes.p0() {
        let display = if shown.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    let Some(shown) = shown else {
        *top = 0;
        // The pointer is shared, so a closed window gives it up.
        for (.., mut pointer) in &mut nodes.p1() {
            pointer.set_if_neq(MenuCellCursor::Hidden);
        }
        return;
    };
    let lit = shown.row.or(shown.held);
    *top = page_top(*top, lit.unwrap_or(0), shown.rows.len(), ROWS);
    let listed = |slot: usize| shown.rows.get(*top + slot);
    for (Cell(cell), mut focus, mut pointer) in &mut nodes.p1() {
        let here = shown.cell == Some(*cell);
        focus.set_if_neq(MenuCellFocus(here));
        pointer.set_if_neq(cell_cursor(here, shown.row.is_some()));
    }
    for (UnusableVeil(cell), mut visibility) in &mut nodes.p5() {
        visibility.set_if_neq(veil(*cell, shown.cell == Some(*cell)));
    }
    for mut list in &mut nodes.p2() {
        list.set_if_neq(unequip_all_button(shown.unequip_all, shown.bare));
    }
    for (ListBar(slot), mut visibility) in &mut nodes.p3() {
        let want = if lit == Some(*top + *slot) && listed(*slot).is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(want);
    }
    let worn = |cell: usize| {
        MANNEQUIN_CELLS[cell]
            .1
            .and_then(|slot| shown.worn[usize::from(slot)])
    };
    for (CellLabel(cell), mut color, mut visibility) in &mut labels {
        let tint = if MANNEQUIN_CELLS[*cell].1.is_some() {
            theme::LIST_TEXT
        } else {
            theme::FAINT
        };
        color.set_if_neq(TextColor(tint));
        // A worn item's icon takes the label's place.
        visibility.set_if_neq(if worn(*cell).is_some() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
    let name = |cache: &mut ItemIconCache, item: u16| {
        cache
            .table(&root)
            .and_then(|table| table.lookup(item))
            .map(|metadata| metadata.name)
            .filter(|name| !name.is_empty())
            .or_else(|| ffxi_vocab::item_names::lookup(item).map(str::to_string))
            .unwrap_or_else(|| format!("Item #{item}"))
    };
    for (ListName(slot), mut text, mut color) in &mut names {
        let row = listed(*slot);
        let label = row.map(|row| name(&mut cache, row.item));
        text.set_if_neq(Text(label.unwrap_or_default()));
        color.set_if_neq(TextColor(
            row.map_or(theme::LIST_TEXT, |row| row_tint(row.state)),
        ));
    }
    for (cell, row, card, mut image) in &mut icons {
        let item = match (cell, row) {
            (Some(CellIcon(cell)), _) => worn(*cell),
            (_, Some(ListIcon(slot))) => listed(*slot).map(|row| row.item),
            _ if card => shown.card,
            _ => None,
        };
        let handle = item.and_then(|item| cache.ensure(item, &root, &mut images));
        item_ui::set_icon(&mut image, handle);
    }
    let (title, lines) = match shown.card {
        Some(item) => {
            let (title, lines, _) = item_ui::focus_detail_with_footer(
                Some(item),
                item_ui::ItemInstance::InventoryItem,
                snap,
                &root,
                &mut cache,
            );
            (title, lines)
        }
        None => (String::new(), Vec::new()),
    };
    for (CardLine(line), mut text, mut node) in &mut nodes.p4() {
        let value = if *line == 0 {
            Some(title.as_str()).filter(|title| !title.is_empty())
        } else {
            lines.get(line - 1).map(String::as_str)
        };
        text.set_if_neq(Text(value.unwrap_or_default().to_string()));
        let display = if value.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu_cell_art::BareCell;
    use crate::hud::typography::MenuLabelFace;

    /// Bevy refuses a system whose queries could reach one component twice.
    #[test]
    fn the_update_system_has_disjoint_queries() {
        let mut world = World::new();
        let mut system = IntoSystem::into_system(update_mannequin_window);
        system.initialize(&mut world);
    }

    fn frame(focus: Option<u8>) -> MannequinFrame {
        let mut worn = [None; 8];
        worn[0] = Some(17024);
        MannequinFrame {
            container: 1,
            slot: 11,
            item: 256,
            focus,
            held: None,
            worn,
            rows: vec![MannequinRow {
                item: 16806,
                state: MannequinRowState::Unavailable,
            }],
        }
    }

    #[test]
    fn the_grid_takes_the_shared_slot_cell_and_unequip_all_the_shared_pill() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_mannequin_window);
        app.update();
        let world = app.world_mut();
        let cells = world
            .query_filtered::<(&Cell, &Children), With<BareCell>>()
            .iter(world)
            .map(|(Cell(cell), children)| (*cell, children[0], children[1]))
            .collect::<Vec<_>>();
        assert_eq!(cells.len(), MANNEQUIN_CELLS.len());
        for (cell, face, shade) in cells {
            assert_eq!(world.get::<MenuCellArt>(face), Some(&MenuCellArt::Slot));
            let want = if MANNEQUIN_CELLS[cell].1.is_some() {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
            assert_eq!(world.get::<Visibility>(shade), Some(&want), "cell {cell}");
            assert_eq!(veil(cell, true), Visibility::Hidden);
        }
        let named = world
            .query_filtered::<&TextShadow, (With<CellLabel>, With<MenuLabelFace>)>()
            .iter(world)
            .filter(|edge| **edge == style::text_outline())
            .count();
        assert_eq!(named, MANNEQUIN_CELLS.len());
        let button = world
            .query_filtered::<&MenuList, With<UnequipAll>>()
            .single(world)
            .unwrap();
        assert_eq!(*button, unequip_all_button(false, true));
    }

    #[test]
    fn unequip_all_is_dim_until_the_mannequin_wears_something() {
        let dressed = view(MogHouseMenuLevel::MannequinEquip, frame(None), 16);
        assert!(!dressed.bare);
        let bare = MannequinFrame {
            worn: [None; 8],
            ..frame(None)
        };
        let bare = view(MogHouseMenuLevel::MannequinEquip, bare, 16);
        assert!(bare.bare && bare.unequip_all, "dim under the cursor too");
        let enabled =
            |shown: &View| unequip_all_button(shown.unequip_all, shown.bare).rows[0].enabled;
        assert!(enabled(&dressed) && !enabled(&bare));
    }

    #[test]
    fn the_focused_grid_cell_takes_the_shared_framed_pointer() {
        assert_eq!(cell_cursor(true, false), MenuCellCursor::Framed);
        assert_eq!(cell_cursor(false, false), MenuCellCursor::Hidden);
        assert_eq!(cell_cursor(true, true), MenuCellCursor::Hidden);
    }

    #[test]
    fn the_card_follows_the_grid_cursor_and_then_the_list_cursor() {
        let grid = view(MogHouseMenuLevel::MannequinEquip, frame(None), 0);
        assert_eq!(
            (grid.cell, grid.card, grid.row),
            (Some(0), Some(17024), None)
        );
        let empty = view(MogHouseMenuLevel::MannequinEquip, frame(None), 4);
        assert_eq!(empty.card, None);
        let all = view(MogHouseMenuLevel::MannequinEquip, frame(None), 16);
        assert!(all.unequip_all && all.cell.is_none());
        let list = view(MogHouseMenuLevel::MannequinPick, frame(Some(6)), 0);
        assert_eq!((list.cell, list.card), (Some(14), Some(16806)));
    }

    #[test]
    fn the_item_first_list_has_no_cell_and_a_held_item_stays_lit_behind_the_grid() {
        let list = view(MogHouseMenuLevel::MannequinList, frame(None), 0);
        assert_eq!((list.cell, list.row, list.held), (None, Some(0), None));
        assert_eq!(list.card, Some(16806));
        let waiting = MannequinFrame {
            held: Some(0),
            ..frame(None)
        };
        let place = view(MogHouseMenuLevel::MannequinPlace, waiting, 0);
        assert_eq!(
            (place.cell, place.row, place.held),
            (Some(0), None, Some(0))
        );
        assert_eq!(place.card, Some(17024), "the card follows the grid cursor");
    }

    /// The window stays on the target and clear of the log, except at UI Scale
    /// 2 on the 720-line window, and draws its whole list.
    #[test]
    fn the_window_is_clear_of_the_log_or_may_cover_it() {
        use crate::hud::row_budget_probe::{app, assert_fixed, cases, rects};
        use kuluu_render_ui::input_mode::DialogCursor;
        use kuluu_snapshot::{DialogState, SceneSnapshot, MOG_MENU_NPC_ID};
        let level = MogHouseMenuLevel::MannequinEquip;
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            laid.init_resource::<ItemDatRoot>()
                .init_resource::<ItemIconCache>()
                .insert_resource(SceneState {
                    snapshot: SceneSnapshot {
                        dialog: Some(DialogState {
                            npc_id: MOG_MENU_NPC_ID,
                            prompt: Some(level.prompt().into()),
                            nums: frame(None).to_nums(),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .insert_resource(MogHouseMenuOwned)
                // An empty cell, so the card holds its least height.
                .insert_resource(InputMode::Dialog(DialogCursor {
                    cursor: 4,
                    ..Default::default()
                }))
                .add_plugins(menu_list::MenuListPlugin)
                .add_systems(Startup, spawn_mannequin_window)
                .add_systems(
                    Update,
                    update_mannequin_window.before(menu_list::MenuListSet),
                );
            let case = format!("{window} x{scale}");
            assert_fixed::<MogMannequinWindow>(&mut laid, window, scale, Some(2.0), &case);
            let frame = rects::<With<MogMannequinWindow>>(&mut laid)[0];
            let rows = rects::<With<ListRow>>(&mut laid);
            assert_eq!(rows.len(), ROWS, "{case}");
            assert!(
                rows.iter().all(|row| row.max.y <= frame.max.y + 0.5),
                "{case}: {rows:?}"
            );
        }
    }
}
