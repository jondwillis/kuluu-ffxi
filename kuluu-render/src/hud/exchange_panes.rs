//! Pane layout the trade and delivery windows share.
//!
//! Both windows draw an item grid with OK, Cancel and a gil amount, a lower
//! pane, an item list, the Current Gil box and an item detail strip. The
//! reference arranges them the same way in both windows, so the arrangement
//! lives here once as flex and grid containers. Each window fills the
//! containers with its own markers, text and focus.
//!
//! Sizes are a few logical-pixel tokens for the art that has a fixed size
//! (cells, buttons, the gil field) and for pane widths. Positions come from
//! the layout, not from coordinates.

use bevy::prelude::*;

use super::chrome::{menu_frame, PanelChrome};
use super::style::{self, theme};

/// Where the window starts: under the help bar, at the screen's left margin.
const WINDOW_ORIGIN: (f32, f32) = (16.0, 48.0);
/// The gap between panes, and between cells inside a pane.
const GAP_PX: f32 = 2.0;
const PANE_PADDING_PX: f32 = 5.0;
/// The grid pane, the lower pane and the list pane share one width.
const PANE_WIDTH_PX: f32 = 182.0;
const LOWER_PANE_MIN_HEIGHT_PX: f32 = 94.0;
const GIL_PANE_SIZE: (f32, f32) = (112.0, 56.0);
const DETAIL_PANE_WIDTH_PX: f32 = 366.0;
const GRID_COLS: u16 = 4;

pub(super) const CELL_PX: f32 = 32.0;
const BUTTON_PX: f32 = 34.0;
const GIL_FIELD_SIZE: (f32, f32) = (84.0, 16.0);
const COIN_PX: f32 = 14.0;
/// The flat fill of the gil field until its art loads.
pub(super) const GIL_FIELD_BG: Color = Color::srgba(0.62, 0.30, 0.40, 0.9);

pub(super) type Frame = (Node, BackgroundColor, (BorderColor, PanelChrome));

fn row(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        column_gap: Val::Px(gap),
        ..default()
    }
}

fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: Val::Px(gap),
        ..default()
    }
}

/// The window root: hidden until its owner shows it. Its children are
/// [`spawn_upper`] and [`spawn_under`], in that order.
pub(super) fn root_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(WINDOW_ORIGIN.0),
        top: Val::Px(WINDOW_ORIGIN.1),
        display: Display::None,
        align_items: AlignItems::FlexStart,
        ..column(GAP_PX)
    }
}

/// The upper block: `left` fills a column with the grid pane and the lower
/// pane, and `list` fills the list pane, which is as tall as that column.
pub(super) fn spawn_upper(
    root: &mut ChildSpawnerCommands,
    left: impl FnOnce(&mut ChildSpawnerCommands),
    list: impl FnOnce(&mut ChildSpawnerCommands),
) {
    root.spawn(Node {
        align_items: AlignItems::Stretch,
        ..row(GAP_PX)
    })
    .with_children(|upper| {
        upper.spawn(column(GAP_PX)).with_children(left);
        let (mut node, fill, border) = pane(menu_frame());
        node.padding = UiRect::new(Val::Px(3.0), Val::Px(3.0), Val::Px(5.0), Val::Px(0.0));
        node.row_gap = Val::Px(0.0);
        upper.spawn((node, fill, border)).with_children(list);
    });
}

/// The block under the panes: the Current Gil box, then the detail strip
/// that `detail` fills. The strip grows with a long item card.
pub(super) fn spawn_under(
    root: &mut ChildSpawnerCommands,
    detail: impl FnOnce(&mut ChildSpawnerCommands),
) {
    spawn_under_with(root, |_| {}, detail);
}

/// [`spawn_under`] with `gil_overlay` drawn over the Current Gil box.
pub(super) fn spawn_under_with(
    root: &mut ChildSpawnerCommands,
    gil_overlay: impl FnOnce(&mut ChildSpawnerCommands),
    detail: impl FnOnce(&mut ChildSpawnerCommands),
) {
    root.spawn(Node {
        align_items: AlignItems::FlexStart,
        ..row(GAP_PX)
    })
    .with_children(|under| {
        super::gil_panel::spawn_current_gil_with(
            under,
            GIL_PANE_SIZE.0,
            GIL_PANE_SIZE.1,
            gil_overlay,
        );
        let (mut node, fill, border) = menu_frame();
        node.width = Val::Px(DETAIL_PANE_WIDTH_PX);
        node.min_height = Val::Px(GIL_PANE_SIZE.1);
        node.padding = UiRect::axes(Val::Px(8.0), Val::Px(10.0));
        under.spawn((node, fill, border)).with_children(detail);
    });
}

/// A pane of the left column in the given frame style: a padded column.
pub(super) fn pane(frame: Frame) -> Frame {
    let (mut node, fill, border) = frame;
    node.width = Val::Px(PANE_WIDTH_PX);
    node.flex_direction = FlexDirection::Column;
    node.row_gap = Val::Px(GAP_PX);
    node.padding = UiRect::axes(Val::Px(PANE_PADDING_PX), Val::Px(3.0));
    (node, fill, border)
}

/// [`pane`] for the lower pane, which keeps its height when it is empty.
pub(super) fn lower_pane(frame: Frame) -> Frame {
    let (mut node, fill, border) = pane(frame);
    node.min_height = Val::Px(LOWER_PANE_MIN_HEIGHT_PX);
    node.flex_grow = 1.0;
    (node, fill, border)
}

/// The top row of a grid pane: `name` at the left, then the gil amount that
/// `amount` spawns with [`gil_amount_node`], its unit letter and the coin.
pub(super) fn spawn_gil_row(
    pane: &mut ChildSpawnerCommands,
    name: impl FnOnce(&mut ChildSpawnerCommands),
    amount: impl FnOnce(&mut ChildSpawnerCommands),
) {
    pane.spawn(Node {
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        ..row(GAP_PX)
    })
    .with_children(|header| {
        // The name gives way to the amount: it shrinks and clips.
        header
            .spawn(Node {
                flex_shrink: 1.0,
                min_width: Val::Px(0.0),
                overflow: Overflow::clip(),
                ..default()
            })
            .with_children(name);
        header
            .spawn(Node {
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..row(GAP_PX)
            })
            .with_children(|gil| {
                amount(gil);
                gil.spawn((
                    Text::new("G"),
                    style::text_font(12.0),
                    TextColor(theme::TEXT),
                    TextLayout::no_wrap(),
                ));
                gil.spawn((
                    super::gil_panel::GilCoin,
                    Node {
                        width: Val::Px(COIN_PX),
                        height: Val::Px(COIN_PX),
                        display: Display::None,
                        ..default()
                    },
                    ImageNode::default(),
                ));
            });
    });
}

/// The body of a grid pane: `slots` fills a four-column grid with
/// [`cell_node`] children, and `buttons` fills the column beside it with
/// [`button_node`] children.
pub(super) fn spawn_grid(
    pane: &mut ChildSpawnerCommands,
    slots: impl FnOnce(&mut ChildSpawnerCommands),
    buttons: impl FnOnce(&mut ChildSpawnerCommands),
) {
    pane.spawn(row(GAP_PX)).with_children(|body| {
        body.spawn(Node {
            display: Display::Grid,
            grid_template_columns: RepeatedGridTrack::px(GRID_COLS, CELL_PX),
            column_gap: Val::Px(GAP_PX),
            row_gap: Val::Px(GAP_PX),
            ..default()
        })
        .with_children(slots);
        body.spawn(column(GAP_PX)).with_children(buttons);
    });
}

/// A row of buttons at the bottom right of a pane, as under the Recipient
/// field. Hidden buttons take no room.
pub(super) fn spawn_button_row(
    pane: &mut ChildSpawnerCommands,
    buttons: impl FnOnce(&mut ChildSpawnerCommands),
) {
    pane.spawn(Node {
        justify_content: JustifyContent::FlexEnd,
        margin: UiRect::top(Val::Auto),
        ..row(GAP_PX)
    })
    .with_children(buttons);
}

fn boxed(width: f32, height: f32) -> Node {
    Node {
        width: Val::Px(width),
        height: Val::Px(height),
        border: UiRect::all(Val::Px(1.0)),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        flex_shrink: 0.0,
        ..default()
    }
}

/// An item slot. Its art, icon and count are the owner's children.
pub(super) fn cell_node() -> Node {
    boxed(CELL_PX, CELL_PX)
}

/// A button such as OK or Cancel.
pub(super) fn button_node() -> Node {
    boxed(BUTTON_PX, BUTTON_PX)
}

/// A gil amount: the gil field's box with the digits at its right end.
pub(super) fn gil_amount_node() -> Node {
    Node {
        justify_content: JustifyContent::FlexEnd,
        padding: UiRect::right(Val::Px(4.0)),
        ..boxed(GIL_FIELD_SIZE.0, GIL_FIELD_SIZE.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_and_its_buttons_fit_the_pane() {
        let grid = f32::from(GRID_COLS) * CELL_PX + f32::from(GRID_COLS - 1) * GAP_PX;
        let inner = PANE_WIDTH_PX - 2.0 * (PANE_PADDING_PX + 1.0);
        assert!(grid + GAP_PX + BUTTON_PX <= inner);
        // The amount, its unit and the coin leave room for a name.
        assert!(GIL_FIELD_SIZE.0 + COIN_PX + 4.0 * GAP_PX + 12.0 < inner - 40.0);
    }
}
