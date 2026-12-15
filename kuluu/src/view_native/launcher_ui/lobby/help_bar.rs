//! The lobby help bar: one centred help line in a band across the bottom of
//! the screen, as the reference draws under the title menu and the roster.

use bevy::prelude::*;
use kuluu_render::hud::style::space;

use super::text::label;

/// The text of the current screen's help bar.
#[derive(Component)]
pub(super) struct LobbyHelpText;

const BAND_COLOR: Color = kuluu_render::hud::style::theme::FRAME_BG;
const BAND_EDGE_COLOR: Color = kuluu_render::hud::style::theme::FRAME_EDGE;

/// Spawns the band as the last child of a full-screen column, so it spans the
/// screen width at the column's bottom.
pub(super) fn spawn(parent: &mut ChildSpawnerCommands, text: &str) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                padding: UiRect::axes(space::MARGIN.val(), space::GUTTER.times(2.0).val()),
                border: UiRect::vertical(space::PANEL_COLUMN_GAP.val()),
                flex_shrink: 0.0,
                ..default()
            },
            BackgroundColor(BAND_COLOR),
            BorderColor::all(BAND_EDGE_COLOR),
            Pickable::IGNORE,
        ))
        .with_children(|band| {
            band.spawn((LobbyHelpText, label(text), Pickable::IGNORE));
        });
}

/// Shows `line` in every lobby help bar.
pub(super) fn show(texts: &mut Query<&mut Text, With<LobbyHelpText>>, line: &str) {
    for mut text in texts.iter_mut() {
        if text.0 != line {
            text.0 = line.to_owned();
        }
    }
}
