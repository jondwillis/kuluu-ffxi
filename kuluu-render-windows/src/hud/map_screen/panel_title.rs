//! The submode panel's frame title and row faces.

use bevy::prelude::Color;

use super::MapSubMode;
use crate::hud::menu_list::RowText;
use crate::hud::style::theme;

/// Change Map draws upright names and oblique tags, as the Search Area list does.
pub(super) fn row_text(mode: MapSubMode) -> RowText {
    match mode {
        MapSubMode::ChangeMap => RowText::Tagged,
        _ => RowText::default(),
    }
}

/// The reference's Change Map count and short name tags are white.
pub(super) fn note_tint(mode: MapSubMode) -> Option<Color> {
    (mode == MapSubMode::ChangeMap).then_some(theme::TEXT)
}

/// The help bar names the Wide Scan and Change Map lists, so the reference's
/// frames for them carry no title.
pub(super) fn panel_title(mode: MapSubMode) -> &'static str {
    match mode {
        MapSubMode::WideScan | MapSubMode::ChangeMap => "",
        _ => mode.title(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_change_map_takes_the_tagged_faces() {
        assert_eq!(row_text(MapSubMode::ChangeMap), RowText::Tagged);
        assert!(note_tint(MapSubMode::ChangeMap).is_some());
        for mode in [MapSubMode::Markers, MapSubMode::WideScan] {
            assert_eq!(row_text(mode), RowText::Menu);
            assert_eq!(note_tint(mode), None);
        }
    }

    #[test]
    fn only_the_lists_the_help_bar_names_drop_their_frame_title() {
        assert_eq!(panel_title(MapSubMode::ChangeMap), "");
        assert_eq!(panel_title(MapSubMode::WideScan), "");
        assert_eq!(panel_title(MapSubMode::Markers), "Markers");
        assert_eq!(panel_title(MapSubMode::Command), "Map");
    }
}
