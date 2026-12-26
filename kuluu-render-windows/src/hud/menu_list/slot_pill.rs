//! Slot pill art for menu list rows.
//!
//! A slot pill row draws its label cell as a rounded pill with a shaded
//! round icon over the pill's left end. The reference Markers list draws its
//! slots this way, so a slot with no label still shows. A pill button row
//! draws the same pill without the icon, as the reference Map menus do. The
//! art is owned vector shapes: gradients on rounded UI nodes.

use bevy::prelude::*;

use super::{set_display, MenuListRow, FOCUS_BAR_HEIGHT, LABEL_INSET};
use crate::hud::style::{theme, Length, OUTLINE_STROKE};

/// The round icon's diameter.
const ICON_SIZE: Length = Length::points(11.0);
/// Room between the cell's left end and the icon.
const ICON_LEFT: Length = Length::points(1.0);
/// The label starts clear of the icon.
pub(super) const PILL_LABEL_INSET: Length = ICON_LEFT.plus(ICON_SIZE).plus(LABEL_INSET);
/// Fully rounded ends.
pub(super) const PILL_RADIUS: Length = FOCUS_BAR_HEIGHT.times(0.5);

/// A pill's colours from top to bottom: a dark top edge, a light band in
/// the upper third, and a dark rim at the bottom.
const PILL_STOPS: [Color; 5] = [
    Color::srgb_u8(83, 76, 118),
    Color::srgb_u8(133, 139, 191),
    Color::srgb_u8(95, 96, 150),
    Color::srgb_u8(51, 53, 75),
    Color::srgb_u8(26, 29, 42),
];
/// The cursor slot's pill, in the focus colour family.
const FOCUS_PILL_STOPS: [Color; 5] = [
    Color::srgb_u8(84, 56, 32),
    Color::srgb_u8(133, 87, 48),
    Color::srgb_u8(95, 60, 38),
    Color::srgb_u8(51, 33, 20),
    Color::srgb_u8(26, 18, 11),
];
const PILL_STOP_PERCENTS: [f32; 5] = [0.0, 35.0, 60.0, 85.0, 100.0];

/// The colour of the outline copy at `offset` from a row's label. A pill
/// row keeps only the soft copies below and right of its ink.
pub(super) fn stroke_color(pill: bool, (x, y): (f32, f32)) -> Color {
    if !pill {
        OUTLINE_STROKE
    } else if x >= 0.0 && y >= 0.0 {
        theme::PILL_SHADOW
    } else {
        Color::NONE
    }
}

/// The room a slot pill row leaves its label in a panel-width list with
/// `side_padding` points of frame padding.
#[cfg(test)]
pub(in super::super) fn slot_label_room(side_padding: f32) -> f32 {
    // The frame's border is 1 point on each side.
    crate::hud::style::space::PANEL_WIDTH.pt()
        - 2.0
        - side_padding
        - super::POINTER_ROOM.pt()
        - super::PILL_ROW_END.pt()
        - PILL_LABEL_INSET.pt()
}

/// The shaded round icon of a slot pill row.
#[derive(Component)]
pub(super) struct SlotPillIcon;

/// The coloured dot at the left end of a genre row.
#[derive(Component)]
pub(super) struct LeadingDot;

/// The pill fill of a slot row, in the focus colours on the cursor row.
pub(super) fn pill_fill(focused: bool) -> BackgroundGradient {
    gradient(if focused {
        FOCUS_PILL_STOPS
    } else {
        PILL_STOPS
    })
}

fn gradient(colors: [Color; 5]) -> BackgroundGradient {
    BackgroundGradient::from(LinearGradient::to_bottom(
        colors
            .into_iter()
            .zip(PILL_STOP_PERCENTS)
            .map(|(color, at)| ColorStop::percent(color, at))
            .collect(),
    ))
}

/// The fill of a pill row. A tinted row keeps its own colour until the cursor
/// is on it.
pub(super) fn row_pill_fill(tint: Option<Color>, focused: bool) -> BackgroundGradient {
    match tint {
        Some(tint) if !focused => gradient(tinted_stops(tint)),
        _ => pill_fill(focused),
    }
}

/// [`PILL_STOPS`]' light and shade over `tint`.
fn tinted_stops(tint: Color) -> [Color; 5] {
    [
        tint.mix(&Color::BLACK, 0.3),
        tint.mix(&Color::WHITE, 0.25),
        tint,
        tint.mix(&Color::BLACK, 0.45),
        tint.mix(&Color::BLACK, 0.7),
    ]
}

/// A sphere in `color`: a highlight above the centre, the colour, and a
/// darker rim.
pub(super) fn icon_fill(color: Color) -> BackgroundGradient {
    let lit = color.mix(&Color::WHITE, 0.55);
    BackgroundGradient::from(RadialGradient::new(
        UiPosition::new(Vec2::new(-0.15, -0.25), Val::ZERO, Val::ZERO),
        RadialGradientShape::FarthestSide,
        vec![
            ColorStop::percent(lit, 0.0),
            ColorStop::percent(color, 35.0),
            ColorStop::percent(color.mix(&Color::BLACK, 0.3), 75.0),
            ColorStop::percent(color.mix(&Color::BLACK, 0.7), 100.0),
        ],
    ))
}

/// The corner radius of a square slot icon.
const SQUARE_ICON_RADIUS: Length = Length::points(1.5);

/// The corner radius of a slot icon.
fn icon_radius(square: bool) -> BorderRadius {
    if square {
        BorderRadius::all(SQUARE_ICON_RADIUS.val())
    } else {
        BorderRadius::MAX
    }
}

/// A bevelled tile in `color`: lit from the top left with a darker core.
fn square_fill(color: Color) -> BackgroundGradient {
    BackgroundGradient::from(LinearGradient::to_bottom_right(vec![
        ColorStop::percent(color.mix(&Color::WHITE, 0.55), 0.0),
        ColorStop::percent(color, 30.0),
        ColorStop::percent(color.mix(&Color::BLACK, 0.25), 65.0),
        ColorStop::percent(color.mix(&Color::WHITE, 0.3), 100.0),
    ]))
}

/// Shows the label cell's icon as `row` asks, or hides it.
pub(super) fn update_icon(
    row: &MenuListRow,
    icon: &mut Mut<Node>,
    fill: &mut Mut<BackgroundGradient>,
) {
    let shown = row.slot_pill.is_some();
    set_display(icon, if shown { Display::Flex } else { Display::None });
    let radius = icon_radius(row.square_icon);
    if icon.border_radius != radius {
        icon.border_radius = radius;
    }
    let Some(color) = row.slot_pill else {
        return;
    };
    let want = if row.square_icon {
        square_fill(color)
    } else {
        icon_fill(color)
    };
    if **fill != want {
        **fill = want;
    }
}

/// Spawns the hidden icon under a label cell.
pub(super) fn spawn_icon(cell: &mut ChildSpawnerCommands) {
    cell.spawn((
        SlotPillIcon,
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            left: ICON_LEFT.val(),
            top: FOCUS_BAR_HEIGHT.plus(-ICON_SIZE).times(0.5).val(),
            width: ICON_SIZE.val(),
            height: ICON_SIZE.val(),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundGradient::default(),
    ));
}

/// Spawns the hidden dot under a label cell, before the label.
pub(super) fn spawn_leading_dot(cell: &mut ChildSpawnerCommands) {
    cell.spawn((
        LeadingDot,
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            left: ICON_LEFT.val(),
            top: FOCUS_BAR_HEIGHT.plus(-ICON_SIZE).times(0.5).val(),
            width: ICON_SIZE.val(),
            height: ICON_SIZE.val(),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundGradient::default(),
    ));
}

/// Spawns the hidden icon a row draws before its note, such as a Linkshell
/// pearl in the Chat selector.
pub(super) fn spawn_note_icon(row: &mut ChildSpawnerCommands) {
    row.spawn((
        SlotPillIcon,
        Node {
            display: Display::None,
            flex_shrink: 0.0,
            width: ICON_SIZE.val(),
            height: ICON_SIZE.val(),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundGradient::default(),
    ));
}
