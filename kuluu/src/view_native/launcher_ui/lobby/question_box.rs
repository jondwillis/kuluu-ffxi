//! The frame of a lobby question, such as the login and register confirms: the
//! shared window frame at the reference box's proportion, with the prompt at
//! its top and the answers at its bottom
//! (docs/character-creation-pose-and-name-stage-paired-implement-084c-w221-20261224.json,
//! `confirm_box_size`).

use bevy::prelude::*;
use kuluu_render::hud::style::{self, space, Length};

/// The least width. A longer prompt widens the box.
const WIDTH: Length = space::PANEL_WIDTH.times(4.5);
/// The least width of an answer: the reference's Yes and No take about 118 of
/// its 512-wide box.
pub(crate) const ANSWER_WIDTH: Length = WIDTH.times(118.0 / 512.0);
/// The least width of a lone OK, which the reference draws narrower: 88 of
/// its 512-wide box.
pub(crate) const OK_WIDTH: Length = WIDTH.times(88.0 / 512.0);
/// The widest a box's running text runs before it wraps, inside the padding.
pub(crate) const TEXT_WIDTH: Length = WIDTH.times(0.85);
/// The least height.
const HEIGHT: Length = space::MARGIN.times(9.0);

pub(crate) fn frame() -> impl Bundle {
    frame_at_least(HEIGHT)
}

/// [`frame`] with its own least height, such as the taller OK notice.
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
    (
        space::PANEL_WIDTH.times(4.5).val(),
        space::MARGIN.times(13.0).val(),
    )
}
