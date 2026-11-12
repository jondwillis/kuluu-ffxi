//! Pane geometry the trade and delivery windows share.
//!
//! Both windows draw an item grid with OK, Cancel and a gil field, a lower
//! pane, an item list, the Current Gil box and an item detail strip. The
//! install's menu definitions `trade`, `delivery` and `post1` give the grid
//! the same frame and button positions, so the numbers live here once.
//! Each window keeps its own markers, text and focus.

use bevy::prelude::*;

use super::chrome::{menu_frame, PanelChrome};
use super::style::{self, theme};

/// Pane rectangles at 1280x720: x, y, width, height. The grid comes from
/// `trade`, `delivery` and `post1`, the lower pane from `stringdl` and
/// `post2`, then `money` and `iteminfo`. The list pane and the x origin of
/// `iteminfo` are measured in
/// artifacts/nameplate-size-20261110/reference-v36-dbox d00-open and agree
/// with artifacts/zdd21-player-trade-20261031 ref/10-pane.png.
pub(super) const GRID_PANE: (f32, f32, f32, f32) = (16.0, 48.0, 182.0, 94.0);
pub(super) const LOWER_PANE: (f32, f32, f32, f32) = (16.0, 144.0, 182.0, 94.0);
pub(super) const LIST_PANE: (f32, f32, f32, f32) = (200.0, 48.0, 182.0, 190.0);
pub(super) const GIL_PANE: (f32, f32, f32, f32) = (16.0, 240.0, 112.0, 56.0);
pub(super) const DETAIL_PANE: (f32, f32, f32, f32) = (130.0, 240.0, 366.0, 56.0);

pub(super) const CELL_PX: f32 = 32.0;
pub(super) const BUTTON_PX: f32 = 34.0;
/// Frame-relative origins of the grid's OK and Cancel buttons.
pub(super) const OK_ORIGIN: (f32, f32) = (143.0, 22.0);
pub(super) const CANCEL_ORIGIN: (f32, f32) = (143.0, 56.0);
pub(super) const GIL_FIELD: (f32, f32, f32, f32) = (76.0, 7.0, 84.0, 16.0);
/// The flat fill of the gil field until its art loads.
pub(super) const GIL_FIELD_BG: Color = Color::srgba(0.62, 0.30, 0.40, 0.9);

const CELL_PITCH_PX: f32 = 34.0;
const CELL_ORIGIN: (f32, f32) = (7.0, 22.0);
const GRID_COLS: usize = 4;
/// The unit letter starts 2 px past the field and the coin 2 px further, so
/// the letter draws over the coin's left side. Both panes of the player
/// trade and the delivery grid agree (ref/10-pane.png, d00-open).
const GIL_UNIT_X: f32 = GIL_FIELD.0 + GIL_FIELD.2 + 2.0;
const COIN: (f32, f32, f32) = (GIL_UNIT_X + 2.0, 5.0, 14.0);

/// A child node at a menu definition's position. The definition counts from
/// the frame's outer edge, and the frame's 1 px border moves children in.
pub(super) fn def_node(x: f32, y: f32, width: f32, height: f32) -> Node {
    Node {
        width: Val::Px(width),
        height: Val::Px(height),
        ..def_at(x, y)
    }
}

/// [`def_node`] for a child that sizes itself.
pub(super) fn def_at(x: f32, y: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(x - 1.0),
        top: Val::Px(y - 1.0),
        ..default()
    }
}

/// The frame-relative origin of grid slot `slot`, row-major in four columns.
pub(super) fn slot_origin(slot: usize) -> (f32, f32) {
    (
        CELL_ORIGIN.0 + CELL_PITCH_PX * (slot % GRID_COLS) as f32,
        CELL_ORIGIN.1 + CELL_PITCH_PX * (slot / GRID_COLS) as f32,
    )
}

type Frame = (Node, BackgroundColor, (BorderColor, PanelChrome));

/// A menu frame at a pane rectangle. Children use [`def_node`] positions.
pub(super) fn pane(rect: (f32, f32, f32, f32)) -> Frame {
    pane_in(menu_frame(), rect)
}

/// [`pane`] for another frame style, such as the unfocused window body.
pub(super) fn pane_in(frame: Frame, (x, y, width, height): (f32, f32, f32, f32)) -> Frame {
    let (mut node, fill, border) = frame;
    node.position_type = PositionType::Absolute;
    node.left = Val::Px(x);
    node.top = Val::Px(y);
    node.width = Val::Px(width);
    node.min_height = Val::Px(height);
    node.padding = UiRect::ZERO;
    (node, fill, border)
}

/// The list pane, padded so its rows sit where the reference draws them.
pub(super) fn list_pane() -> Frame {
    let (mut node, fill, border) = pane(LIST_PANE);
    node.padding = UiRect::new(Val::Px(3.0), Val::Px(3.0), Val::Px(5.0), Val::Px(0.0));
    node.row_gap = Val::Px(0.0);
    (node, fill, border)
}

/// The Current Gil box at its pane position.
pub(super) fn spawn_gil_pane(root: &mut ChildSpawnerCommands) {
    let (x, y, width, height) = GIL_PANE;
    root.spawn(Node {
        position_type: PositionType::Absolute,
        left: Val::Px(x),
        top: Val::Px(y),
        ..default()
    })
    .with_children(|gil| super::gil_panel::spawn_current_gil(gil, width, height));
}

/// The node of a gil amount: the gil field's rectangle with the digits at
/// its right end. The owner adds its markers, fill and text.
pub(super) fn gil_amount_node() -> Node {
    let (x, y, width, height) = GIL_FIELD;
    Node {
        border: UiRect::all(Val::Px(1.0)),
        justify_content: JustifyContent::FlexEnd,
        align_items: AlignItems::Center,
        padding: UiRect::right(Val::Px(4.0)),
        ..def_node(x, y, width, height)
    }
}

/// The coin and the unit letter that follow a gil amount in a grid pane.
pub(super) fn spawn_gil_unit(pane: &mut ChildSpawnerCommands) {
    let (x, y, size) = COIN;
    pane.spawn((
        super::gil_panel::GilCoin,
        Node {
            display: Display::None,
            ..def_node(x, y, size, size)
        },
        ImageNode::default(),
    ));
    pane.spawn(Node {
        align_items: AlignItems::Center,
        ..def_node(GIL_UNIT_X, GIL_FIELD.1, size, GIL_FIELD.3)
    })
    .with_children(|unit| {
        unit.spawn((
            Text::new("G"),
            style::text_font(12.0),
            TextColor(theme::TEXT),
            TextLayout::no_wrap(),
        ));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_fits_its_pane_beside_the_buttons() {
        assert_eq!(slot_origin(0), (7.0, 22.0));
        assert_eq!(slot_origin(3), (109.0, 22.0));
        assert_eq!(slot_origin(7), (109.0, 56.0));
        // The last column ends before OK, and both rows end inside the pane.
        assert!(slot_origin(3).0 + CELL_PX <= OK_ORIGIN.0);
        assert!(CANCEL_ORIGIN.1 + BUTTON_PX <= GRID_PANE.3);
        assert!(COIN.0 + COIN.2 <= GRID_PANE.2);
    }

    #[test]
    fn panes_do_not_overlap() {
        assert!(GRID_PANE.1 + GRID_PANE.3 <= LOWER_PANE.1);
        assert!(LOWER_PANE.1 + LOWER_PANE.3 <= GIL_PANE.1);
        assert!(GRID_PANE.0 + GRID_PANE.2 <= LIST_PANE.0);
        assert!(GIL_PANE.0 + GIL_PANE.2 <= DETAIL_PANE.0);
        assert_eq!(LIST_PANE.1 + LIST_PANE.3, LOWER_PANE.1 + LOWER_PANE.3);
    }
}
