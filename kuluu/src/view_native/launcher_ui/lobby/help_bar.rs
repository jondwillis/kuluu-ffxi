//! The lobby help bar: one centred help line in a band across the bottom of
//! the screen, as the reference draws under the title menu and the roster.

use bevy::prelude::*;
use kuluu_render::hud::style::space;

use super::text::proportional;

/// The text of the current screen's help bar.
#[derive(Component)]
pub(in crate::view_native::launcher_ui) struct LobbyHelpText;

const BAND_COLOR: Color = kuluu_render::hud::style::theme::FRAME_BG;
const BAND_EDGE_COLOR: Color = kuluu_render::hud::style::theme::FRAME_EDGE;

/// How fast a scrolling line moves, in band widths a second.
const SCROLL_WIDTHS_PER_SEC: f32 = 0.047;

/// The space between the end of a scrolling line and its next copy, in
/// percent of the screen width.
const SCROLL_GAP_VW: f32 = 5.5;

/// A help line too long for the band, which crosses it from right to left.
/// It holds two copies, so the next one follows the end of the first.
#[derive(Component, Default)]
pub(super) struct ScrollingHelp {
    /// Band widths the line has moved since its current copy started at the
    /// left edge.
    travelled: f32,
}

fn band(justify: JustifyContent) -> impl Bundle {
    (
        Node {
            width: Val::Percent(100.0),
            justify_content: justify,
            padding: UiRect::axes(space::MARGIN.val(), space::GUTTER.times(2.0).val()),
            border: UiRect::vertical(space::PANEL_COLUMN_GAP.val()),
            flex_shrink: 0.0,
            overflow: Overflow::clip_x(),
            ..default()
        },
        BackgroundColor(BAND_COLOR),
        BorderColor::all(BAND_EDGE_COLOR),
        Pickable::IGNORE,
    )
}

/// Spawns the band as the last child of a full-screen column, so it spans the
/// screen width at the column's bottom.
pub(in crate::view_native::launcher_ui) fn spawn(parent: &mut ChildSpawnerCommands, text: &str) {
    parent
        .spawn(band(JustifyContent::Center))
        .with_children(|band| {
            band.spawn((LobbyHelpText, proportional(text), Pickable::IGNORE));
        });
}

/// [`spawn`] for a line that scrolls.
pub(super) fn spawn_scrolling(parent: &mut ChildSpawnerCommands, text: &str) {
    parent
        .spawn(band(JustifyContent::FlexStart))
        .with_children(|band| {
            band.spawn((
                ScrollingHelp::default(),
                Node {
                    position_type: PositionType::Relative,
                    flex_shrink: 0.0,
                    column_gap: Val::Vw(SCROLL_GAP_VW),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|line| {
                for _ in 0..2 {
                    line.spawn((proportional(text), TextLayout::no_wrap(), Pickable::IGNORE));
                }
            });
        });
}

/// Moves each scrolling line left, stepping back one copy when the first has
/// passed.
pub(super) fn scroll(
    time: Res<Time>,
    bands: Query<&ComputedNode>,
    mut lines: Query<(&mut ScrollingHelp, &mut Node, &ComputedNode, &ChildOf)>,
) {
    for (mut line, mut node, computed, parent) in &mut lines {
        let Ok(band) = bands.get(parent.parent()) else {
            continue;
        };
        let width = band.size().x;
        if width <= 0.0 || computed.size().x <= 0.0 {
            continue;
        }
        let period = (computed.size().x / width + SCROLL_GAP_VW / 100.0) / 2.0;
        line.travelled = advance(
            line.travelled,
            time.delta_secs() * SCROLL_WIDTHS_PER_SEC,
            period,
        );
        // The band spans the screen, so a band width is 100 Vw.
        node.left = Val::Vw(-line.travelled * 100.0);
    }
}

/// The distance travelled after `step`, for copies `period` band widths apart.
fn advance(travelled: f32, step: f32, period: f32) -> f32 {
    (travelled + step) % period
}

/// Shows `line` in every lobby help bar.
pub(in crate::view_native::launcher_ui) fn show(
    texts: &mut Query<&mut Text, With<LobbyHelpText>>,
    line: &str,
) {
    for mut text in texts.iter_mut() {
        if text.0 != line {
            text.0 = line.to_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scrolling_line_steps_back_one_copy_at_the_end_of_its_period() {
        assert_eq!(advance(0.0, 0.5, 2.0), 0.5);
        assert_eq!(advance(1.75, 0.5, 2.0), 0.25);
    }
}
