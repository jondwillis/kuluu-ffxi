//! The bevelled boxes a menu window holds beside its list rows: text fields,
//! button plates and header labels, with the cursor they take. Sizes follow
//! docs/macro-editor-chrome-reference-implement-084c-w91-20261224.json.

use bevy::prelude::*;

use crate::hud::list_view;
use crate::hud::menu_cell_art::{self, MenuCellCursor, FOCUS_TINT};
use crate::hud::style::{theme, Length};

pub(super) const FIELD_HEIGHT: Length = Length::points(27.0);
/// Gap between stacked fields, so that their pitch is 30.
pub(super) const FIELD_GAP: Length = Length::points(3.0);
pub(super) const FIELD_INSET: Length = Length::points(10.0);
/// Outer width of a window that holds a form of full-width fields.
pub(super) const FORM_WIDTH: Length = Length::points(366.0);
pub(super) const KEY_PLATE_WIDTH: Length = Length::points(75.0);
pub(super) const NAME_FIELD_WIDTH: Length = Length::points(123.0);
pub(super) const KEY_NAME_GAP: Length = Length::points(17.0);
/// A form indents its fields more on the left, where the pointer stands.
const FORM_PADDING_LEFT: Length = Length::points(18.0);
const FORM_PADDING_RIGHT: Length = Length::points(8.0);
const FORM_PADDING_TOP: Length = Length::points(10.0);
const FORM_PADDING_BOTTOM: Length = Length::points(4.0);

pub(super) fn form_padding() -> UiRect {
    UiRect {
        left: FORM_PADDING_LEFT.val(),
        right: FORM_PADDING_RIGHT.val(),
        top: FORM_PADDING_TOP.val(),
        bottom: FORM_PADDING_BOTTOM.val(),
    }
}

/// One button of a button strip.
pub(super) const PLATE_WIDTH: Length = Length::points(40.0);
pub(super) const PLATE_HEIGHT: Length = Length::points(32.0);
pub(super) const PLATE_GAP: Length = Length::points(8.0);
/// A strip is a menu window around one row of plates.
pub(super) const STRIP_HEIGHT: Length = Length::points(40.0);
const STRIP_PADDING_X: Length = Length::points(2.0);
const STRIP_PADDING_Y: Length = Length::points(3.0);

/// One cell of a row of wide cells, such as the held macro palette, measured
/// from artifacts/implement-084c-w115/palette_ctrl_ref.png.
pub(super) const CELL_WIDTH: Length = Length::points(80.0);
pub(super) const CELL_HEIGHT: Length = Length::points(32.0);
pub(super) const CELL_GAP: Length = Length::points(6.0);
/// Inside the frame border, so that the cells stand 3 in and 3 down from the
/// window's outer edge and the window is 42 tall.
const CELL_STRIP_PADDING_LEFT: Length = Length::points(2.0);
const CELL_STRIP_PADDING_RIGHT: Length = Length::points(3.0);
const CELL_STRIP_PADDING_TOP: Length = Length::points(2.0);
const CELL_STRIP_PADDING_BOTTOM: Length = Length::points(6.0);
const CELL_BEVEL: Length = Length::points(2.0);
const CELL_SHADOW_OFFSET: Length = Length::points(2.5);
const CELL_FILL: Color = Color::srgb_u8(66, 60, 98);
const CELL_LIGHT: Color = Color::srgb_u8(170, 168, 192);
const CELL_SHADE: Color = Color::srgb_u8(104, 100, 144);
const CELL_LIT_FILL: Color = Color::srgb_u8(72, 40, 24);
const CELL_LIT_LIGHT: Color = Color::srgb_u8(150, 100, 72);
const CELL_LIT_SHADE: Color = Color::srgb_u8(120, 78, 38);

/// The pointer holder is as tall as a menu list row, centred on the box.
const POINTER_HOLDER_HEIGHT: Length = Length::points(16.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuFieldKind {
    /// A dark box that holds editable text.
    Text,
    /// A raised button or caption plate.
    Plate,
    /// A bare label that takes the cursor. Its owner tints the text.
    Label,
    /// A raised grid cell: a lit top and left bevel, and the focus colours
    /// under the cursor. [`cell`] spawns one.
    Cell,
}

/// The state of one box. The owning window writes it with [`MenuField::set`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct MenuField {
    pub kind: MenuFieldKind,
    /// The cursor is on this box. It stays lit when the window loses input.
    pub lit: bool,
    /// The box takes input, so the shared pointer stands left of it.
    pub pointed: bool,
}

impl MenuField {
    /// Writes only a change, so an unchanged box is not redrawn. A window that
    /// closes must clear both, or the shared pointer stays on a hidden box.
    pub(super) fn set(field: &mut Mut<Self>, lit: bool, pointed: bool) {
        if field.lit != lit || field.pointed != pointed {
            field.lit = lit;
            field.pointed = pointed;
        }
    }
}

/// The holder of a box's pointer.
#[derive(Component)]
struct MenuFieldPointer;

pub(super) struct MenuFieldPlugin;

impl Plugin for MenuFieldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, draw_menu_fields);
    }
}

/// The components of a box. The caller sets its size in the node and spawns
/// [`spawn_pointer`] among its children.
pub(super) fn field(kind: MenuFieldKind) -> (MenuField, Node, BackgroundColor, BorderColor) {
    let state = MenuField {
        kind,
        lit: false,
        pointed: false,
    };
    let border = match kind {
        MenuFieldKind::Label => UiRect::ZERO,
        MenuFieldKind::Cell => UiRect::all(CELL_BEVEL.val()),
        _ => UiRect::all(Length::points(1.0).val()),
    };
    (
        state,
        Node {
            border,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(fill(kind, false)),
        edge(kind, false),
    )
}

/// The components of a grid cell, [`CELL_WIDTH`] by [`CELL_HEIGHT`], with its
/// drop shadow. Spawn [`spawn_pointer`] among its children.
pub(super) fn cell() -> (MenuField, Node, BackgroundColor, BorderColor, BoxShadow) {
    let (state, mut node, fill, border) = field(MenuFieldKind::Cell);
    node.width = CELL_WIDTH.val();
    node.height = CELL_HEIGHT.val();
    let shadow = BoxShadow::new(
        Color::BLACK,
        CELL_SHADOW_OFFSET.val(),
        CELL_SHADOW_OFFSET.val(),
        Val::ZERO,
        Val::ZERO,
    );
    (state, node, fill, border, shadow)
}

/// The frame of a row of [`cell`]s: menu window chrome around the row.
pub(super) fn cell_strip() -> (
    Node,
    BackgroundColor,
    (BorderColor, super::chrome::PanelChrome),
) {
    let (mut node, fill, border) = super::chrome::menu_frame();
    node.flex_direction = FlexDirection::Row;
    node.column_gap = CELL_GAP.val();
    node.padding = UiRect {
        left: CELL_STRIP_PADDING_LEFT.val(),
        right: CELL_STRIP_PADDING_RIGHT.val(),
        top: CELL_STRIP_PADDING_TOP.val(),
        bottom: CELL_STRIP_PADDING_BOTTOM.val(),
    };
    (node, fill, border)
}

/// Spawns the place of a box's pointer.
pub(super) fn spawn_pointer(field: &mut ChildSpawnerCommands) {
    field
        .spawn((
            MenuFieldPointer,
            MenuCellCursor::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                top: Val::Percent(50.0),
                height: POINTER_HOLDER_HEIGHT.val(),
                margin: UiRect::top((-POINTER_HOLDER_HEIGHT.times(0.5)).val()),
                ..default()
            },
        ))
        .with_children(menu_cell_art::spawn_list_pointer_anchor);
}

/// A list row whose window draws its own content. `lit` shows the shared cursor
/// bar and `pointed` stands the shared pointer left of the row. Spawn
/// [`spawn_cursor_row_parts`] first among its children.
pub(super) fn cursor_row(
    lit: bool,
    pointed: bool,
) -> (MenuField, Node, BackgroundColor, BorderColor) {
    let (mut state, mut node, fill, edge) = field(MenuFieldKind::Label);
    state.lit = lit;
    state.pointed = pointed;
    let row = list_view::row_node();
    node.column_gap = row.column_gap;
    node.height = row.height;
    node.width = Val::Percent(100.0);
    (state, node, fill, edge)
}

/// The cursor bar and pointer place of a [`cursor_row`], under its content.
pub(super) fn spawn_cursor_row_parts(row: &mut ChildSpawnerCommands, lit: bool) {
    let (mark, node, gradient, _) = list_view::row_bar();
    let shown = if lit {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    row.spawn((mark, node, gradient, shown));
    spawn_pointer(row);
}

/// The frame of a button strip: menu window chrome around one row of plates.
pub(super) fn strip() -> (
    Node,
    BackgroundColor,
    (BorderColor, super::chrome::PanelChrome),
) {
    let (mut node, fill, border) = super::chrome::menu_frame();
    node.flex_direction = FlexDirection::Row;
    node.column_gap = PLATE_GAP.val();
    node.height = STRIP_HEIGHT.val();
    node.padding = UiRect::axes(STRIP_PADDING_X.val(), STRIP_PADDING_Y.val());
    (node, fill, border)
}

fn fill(kind: MenuFieldKind, lit: bool) -> Color {
    match (kind, lit) {
        (MenuFieldKind::Text, false) => Color::BLACK.with_alpha(0.75),
        (MenuFieldKind::Text, true) => theme::CURSOR_BG,
        (MenuFieldKind::Plate, false) => theme::TEXT.with_alpha(0.18),
        (MenuFieldKind::Plate, true) => FOCUS_TINT.with_alpha(0.45),
        (MenuFieldKind::Label, _) => Color::NONE,
        (MenuFieldKind::Cell, false) => CELL_FILL,
        (MenuFieldKind::Cell, true) => CELL_LIT_FILL,
    }
}

fn edge(kind: MenuFieldKind, lit: bool) -> BorderColor {
    let bevel = |light, shade| BorderColor {
        top: light,
        left: light,
        right: shade,
        bottom: shade,
    };
    match kind {
        MenuFieldKind::Cell if lit => bevel(CELL_LIT_LIGHT, CELL_LIT_SHADE),
        MenuFieldKind::Cell => bevel(CELL_LIGHT, CELL_SHADE),
        MenuFieldKind::Label => BorderColor::all(Color::NONE),
        // Lit from below, as the reference bevels its boxes.
        _ => BorderColor {
            top: theme::CELL_EDGE.with_alpha(0.6),
            left: theme::CELL_EDGE.with_alpha(0.6),
            right: theme::CELL_EDGE,
            bottom: theme::CELL_EDGE,
        },
    }
}

fn draw_menu_fields(
    mut fields: Query<
        (
            &MenuField,
            &mut BackgroundColor,
            &mut BorderColor,
            &Children,
        ),
        Changed<MenuField>,
    >,
    mut pointers: Query<&mut MenuCellCursor, With<MenuFieldPointer>>,
) {
    for (field, mut background, mut border, children) in &mut fields {
        let want = fill(field.kind, field.lit);
        if background.0 != want {
            background.0 = want;
        }
        border.set_if_neq(edge(field.kind, field.lit));
        let cursor = if field.pointed {
            MenuCellCursor::Side
        } else {
            MenuCellCursor::Hidden
        };
        let mut holders = pointers.iter_many_mut(children);
        while let Some(holder) = holders.fetch_next() {
            let Ok(mut holder) = holder else {
                continue;
            };
            if *holder != cursor {
                *holder = cursor;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_is_raised_and_takes_the_focus_colours() {
        let mut app = App::new();
        app.add_plugins(MenuFieldPlugin);
        let entity = app
            .world_mut()
            .commands()
            .spawn(cell())
            .with_children(spawn_pointer)
            .id();
        app.world_mut().flush();
        app.update();
        let node = app.world().get::<Node>(entity).unwrap();
        assert_eq!(node.width, CELL_WIDTH.val());
        assert_eq!(node.height, CELL_HEIGHT.val());
        let resting = *app.world().get::<BorderColor>(entity).unwrap();
        assert_eq!(resting.top, CELL_LIGHT);
        assert_eq!(resting.bottom, CELL_SHADE);
        app.world_mut().get_mut::<MenuField>(entity).unwrap().lit = true;
        app.update();
        assert_eq!(
            app.world().get::<BackgroundColor>(entity).unwrap().0,
            CELL_LIT_FILL
        );
        assert_eq!(
            app.world().get::<BorderColor>(entity).unwrap().top,
            CELL_LIT_LIGHT
        );
    }

    #[test]
    fn a_pointed_box_asks_for_the_shared_pointer_until_it_is_cleared() {
        let mut app = App::new();
        app.add_plugins(MenuFieldPlugin);
        let entity = app
            .world_mut()
            .commands()
            .spawn(field(MenuFieldKind::Text))
            .with_children(spawn_pointer)
            .id();
        app.world_mut().flush();
        let cursor = |app: &mut App| {
            *app.world_mut()
                .query_filtered::<&MenuCellCursor, With<MenuFieldPointer>>()
                .single(app.world())
                .unwrap()
        };
        app.update();
        assert_eq!(cursor(&mut app), MenuCellCursor::Hidden);
        let mut state = app.world_mut().get_mut::<MenuField>(entity).unwrap();
        state.lit = true;
        state.pointed = true;
        app.update();
        assert_eq!(cursor(&mut app), MenuCellCursor::Side);
        assert_eq!(
            app.world().get::<BackgroundColor>(entity).unwrap().0,
            fill(MenuFieldKind::Text, true)
        );
        app.world_mut()
            .get_mut::<MenuField>(entity)
            .unwrap()
            .pointed = false;
        app.update();
        assert_eq!(cursor(&mut app), MenuCellCursor::Hidden);
    }
}
