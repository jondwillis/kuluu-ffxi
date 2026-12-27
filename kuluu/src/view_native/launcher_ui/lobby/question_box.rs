//! The frame of a lobby question, such as the login and register confirms: the
//! shared window frame at the reference box's proportion, with the prompt at
//! its top and the answers at its bottom
//! (docs/character-creation-pose-and-name-stage-paired-implement-084c-w221-20261224.json,
//! `confirm_box_size`). The OK notices are the taller fixed box of
//! [`notice_frame`].

use bevy::prelude::*;
use kuluu_render::hud::style::{self, space, Length};

/// The least width: the reference box is 512 wide at 1280x720. A longer prompt widens the box.
const WIDTH: Length = space::MARGIN.times(32.0);
/// The least width of an answer: the reference's Yes and No take about 118 of
/// its 512-wide box.
pub(crate) const ANSWER_WIDTH: Length = WIDTH.times(118.0 / 512.0);
/// The least width of a lone OK, which the reference draws narrower: 88 of
/// its 512-wide box.
pub(crate) const OK_WIDTH: Length = WIDTH.times(88.0 / 512.0);
/// The least height.
const HEIGHT: Length = space::MARGIN.times(9.0);

/// The height of the OK notice. With [`WIDTH`] it is the reference's 512x208
/// box, which every notice takes whatever its text
/// (docs/lobby-reference-frames-implement-084c-w414-20261225.json).
const NOTICE_HEIGHT: Length = space::MARGIN.times(13.0);
/// The inset of a notice's OK from the right edge, past the frame's padding.
const NOTICE_OK_INSET: Length = space::MARGIN;

/// An OK notice box.
#[derive(Component)]
pub(crate) struct NoticeBox;

/// The frame of an OK notice. Its width is fixed, so a long text wraps. The
/// narrow side padding keeps the reference's widest notice line on one line.
pub(crate) fn notice_frame() -> impl Bundle {
    let (node, fill, edge) = style::window_frame();
    (
        NoticeBox,
        Node {
            width: WIDTH.val(),
            min_width: WIDTH.val(),
            min_height: NOTICE_HEIGHT.val(),
            max_width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            row_gap: space::MARGIN.val(),
            padding: UiRect::axes(space::MARGIN.times(0.5).val(), space::MARGIN.val()),
            ..node
        },
        fill,
        edge,
    )
}

/// Where a notice box stands: the middle of the whole window, over whatever
/// the screen draws at its foot, as the reference draws its notices.
pub(crate) fn notice_area() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::ZERO,
        top: Val::ZERO,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

/// A notice's text, centred in the room over its OK.
pub(crate) fn notice_body(text: impl Bundle) -> impl Bundle {
    (
        Node {
            flex_grow: 1.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![text],
    )
}

/// The line of a notice's OK, at the lower right.
pub(crate) fn notice_answers() -> Node {
    Node {
        padding: UiRect::right(NOTICE_OK_INSET.val()),
        ..super::cursor_row::answers()
    }
}

pub(crate) fn frame() -> impl Bundle {
    frame_at_least(HEIGHT)
}

/// [`frame`] with its own least height, such as the settings confirm. OK notices use
/// [`notice_frame`].
pub(crate) fn frame_at_least(height: Length) -> impl Bundle {
    let (node, fill, edge) = style::window_frame();
    (
        Node {
            min_width: WIDTH.val(),
            min_height: height.val(),
            max_width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            row_gap: space::MARGIN.val(),
            padding: UiRect::axes(space::MARGIN.times(2.0).val(), space::MARGIN.val()),
            ..node
        },
        fill,
        edge,
    )
}

/// The size of every notice box on a built tree.
#[cfg(test)]
pub(crate) fn notice_sizes(world: &mut World) -> Vec<(Val, Val)> {
    world
        .query_filtered::<&Node, With<NoticeBox>>()
        .iter(world)
        .map(|node| (node.width, node.min_height))
        .collect()
}

/// The reference's notice box, 512x208 at 1280x720.
#[cfg(test)]
pub(crate) fn reference_notice_size() -> (Val, Val) {
    (Length::points(512.0).val(), Length::points(208.0).val())
}
