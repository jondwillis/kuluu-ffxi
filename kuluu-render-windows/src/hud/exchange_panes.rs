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

use crate::hud::style::pt;
use bevy::prelude::*;

use super::chrome::{menu_frame, PanelChrome};
use super::detail_badges::{spawn_title_row, TitleInset};
use super::detail_line_fit::FitDetailTitle;
use super::item_screen::{
    detail_card_padding, DETAIL_ICON_GAP_PX, DETAIL_LINE_PX, DETAIL_WIDTH_PX,
};
use super::style::{self, theme};
use super::tinted_text::TintedText;

/// Where the window starts: under the help bar, at the screen's left margin.
const WINDOW_ORIGIN: (f32, f32) = (16.0, 48.0);
/// The gap between panes, and between cells inside a pane.
pub(super) const GAP_PX: f32 = 2.0;
const PANE_PADDING_PX: f32 = 5.0;
/// The grid pane, the lower pane and the list pane share one width.
pub(super) const PANE_WIDTH_PX: f32 = 182.0;
const LOWER_PANE_MIN_HEIGHT_PX: f32 = 94.0;
pub(super) const GIL_PANE_SIZE: (f32, f32) = (112.0, 56.0);
const GRID_COLS: u16 = 4;

pub(super) const CELL_PX: f32 = 32.0;
const BUTTON_PX: f32 = 34.0;
const GIL_FIELD_SIZE: (f32, f32) = (84.0, 16.0);
/// The flat fill of the gil field until its art loads.
pub(super) const GIL_FIELD_BG: Color = Color::srgba(0.62, 0.30, 0.40, 0.9);

pub(super) type Frame = (Node, BackgroundColor, (BorderColor, PanelChrome));

fn row(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        column_gap: pt(gap),
        ..default()
    }
}

fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: pt(gap),
        ..default()
    }
}

/// The window root: hidden until its owner shows it. Its children are
/// [`spawn_upper`] and [`spawn_under_with`], in that order.
pub(super) fn root_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: pt(WINDOW_ORIGIN.0),
        top: pt(WINDOW_ORIGIN.1),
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
        node.padding = UiRect::new(pt(3.0), pt(3.0), pt(5.0), pt(0.0));
        node.row_gap = pt(0.0);
        upper.spawn((node, fill, border)).with_children(list);
    });
}

/// The strip under a grid window and its list, which shows the selected item.
pub(super) fn detail_strip(frame: Frame) -> Frame {
    let (mut node, fill, border) = frame;
    node.width = pt(DETAIL_WIDTH_PX);
    node.min_height = pt(GIL_PANE_SIZE.1);
    node.padding = detail_card_padding();
    (node, fill, border)
}

/// The block under the panes: the Current Gil box with `gil_overlay` drawn
/// over it, then the detail `strip`, such as [`detail_strip`], that `detail`
/// fills. The strip grows with a long item card.
pub(super) fn spawn_under_with(
    root: &mut ChildSpawnerCommands,
    strip: Frame,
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
        under.spawn(strip).with_children(detail);
    });
}

/// A hidden box over the Current Gil box, for the control that `control`
/// fills. It is a menu window over an opaque backing, so no gil line shows
/// through, and `marker` lets the owner show it. Call it from the Current Gil
/// box's overlay, such as that of [`spawn_under_with`].
pub(super) fn spawn_gil_cover(
    panel: &mut ChildSpawnerCommands,
    marker: impl Bundle,
    control: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let (mut frame, fill, border) = menu_frame();
    let backing = fill.0.with_alpha(1.0);
    frame.width = Val::Percent(100.0);
    frame.height = Val::Percent(100.0);
    frame.align_items = AlignItems::Center;
    frame.justify_content = JustifyContent::Center;
    // The control's row takes nearly the whole box.
    frame.padding.left = style::space::GUTTER.val();
    frame.padding.right = style::space::GUTTER.val();
    // The chrome replaces its own node's fill with translucent layers, so the backing is
    // a node below it.
    let cover = Node {
        position_type: PositionType::Absolute,
        left: Val::ZERO,
        right: Val::ZERO,
        top: Val::ZERO,
        bottom: Val::ZERO,
        display: Display::None,
        ..default()
    };
    panel
        .spawn((marker, cover, BackgroundColor(backing)))
        .with_children(|cover| {
            cover.spawn((frame, fill, border)).with_children(control);
        });
}

/// The item card of a detail strip: the picture that `picture` spawns beside
/// the item name, its badge row and its card rows. `name` is a
/// [`detail_card_text`](super::item_screen::detail_card_text) and each `row` a
/// [`detail_body_text`](super::item_screen::detail_body_text). The owner fills
/// them and hides the rows it does not use.
pub(super) fn spawn_item_card<R: Bundle>(
    strip: &mut ChildSpawnerCommands,
    card: impl Bundle,
    badges: impl Bundle,
    picture: impl FnOnce(&mut ChildSpawnerCommands),
    name: impl Bundle,
    row: impl Fn(usize) -> R,
) {
    strip.spawn((card, column(0.0))).with_children(|detail| {
        detail
            .spawn(self::row(DETAIL_ICON_GAP_PX))
            .with_children(|line| {
                picture(line);
                line.spawn(Node {
                    flex_grow: 1.0,
                    flex_basis: pt(0.0),
                    min_width: pt(0.0),
                    ..column(0.0)
                })
                .with_children(|text| {
                    spawn_title_row(text, TitleInset::BARE, badges, |title| {
                        title
                            .spawn(Node {
                                width: Val::Percent(100.0),
                                height: pt(DETAIL_LINE_PX),
                                overflow: Overflow::clip(),
                                ..default()
                            })
                            .with_children(|clip| {
                                clip.spawn((name, FitDetailTitle, TextLayout::no_wrap()));
                            });
                    });
                    for i in 0..style::DETAIL_ROWS_COMPACT {
                        text.spawn((
                            row(i),
                            TintedText::default(),
                            Node {
                                min_width: pt(0.0),
                                display: Display::None,
                                ..default()
                            },
                        ));
                    }
                });
            });
    });
}

/// A pane of the left column in the given frame style: a padded column.
pub(super) fn pane(frame: Frame) -> Frame {
    let (mut node, fill, border) = frame;
    node.width = pt(PANE_WIDTH_PX);
    node.flex_direction = FlexDirection::Column;
    node.row_gap = pt(GAP_PX);
    node.padding = UiRect::axes(pt(PANE_PADDING_PX), pt(3.0));
    (node, fill, border)
}

/// [`pane`] for the lower pane, which keeps its height when it is empty.
pub(super) fn lower_pane(frame: Frame) -> Frame {
    let (mut node, fill, border) = pane(frame);
    node.min_height = pt(LOWER_PANE_MIN_HEIGHT_PX);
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
                min_width: pt(0.0),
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
                gil.spawn(super::gil_panel::gil_coin());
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
            column_gap: pt(GAP_PX),
            row_gap: pt(GAP_PX),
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
        width: pt(width),
        height: pt(height),
        border: UiRect::all(pt(1.0)),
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
        padding: UiRect::right(pt(4.0)),
        ..boxed(GIL_FIELD_SIZE.0, GIL_FIELD_SIZE.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The box over Current Gil is a striped menu window over an opaque backing.
    #[test]
    fn the_gil_cover_takes_the_menu_chrome_over_an_opaque_backing() {
        use bevy::ecs::system::RunSystemOnce;
        #[derive(Component)]
        struct Cover;

        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands
                    .spawn(Node::default())
                    .with_children(|parent| spawn_gil_cover(parent, Cover, |_| {}));
            })
            .unwrap();
        let mut covers = world.query_filtered::<(Entity, &BackgroundColor), With<Cover>>();
        let (cover, fill) = covers.single(&world).unwrap();
        assert_eq!(fill.0.alpha(), 1.0);
        let framed = world
            .get::<Children>(cover)
            .into_iter()
            .flat_map(|children| children.iter())
            .any(|child| world.get::<PanelChrome>(child).is_some());
        assert!(framed);
    }

    #[test]
    fn the_grid_and_its_buttons_fit_the_pane() {
        let grid = f32::from(GRID_COLS) * CELL_PX + f32::from(GRID_COLS - 1) * GAP_PX;
        let inner = PANE_WIDTH_PX - 2.0 * (PANE_PADDING_PX + 1.0);
        assert!(grid + GAP_PX + BUTTON_PX <= inner);
        // The amount, its unit and the coin leave room for a name.
        assert!(
            GIL_FIELD_SIZE.0 + super::super::gil_panel::COIN_SIZE.pt() + 4.0 * GAP_PX + 12.0
                < inner - 40.0
        );
    }
}
