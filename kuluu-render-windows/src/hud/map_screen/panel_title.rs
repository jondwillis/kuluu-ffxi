//! The title on the submode panel's frame.

use super::MapSubMode;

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
    fn only_the_lists_the_help_bar_names_drop_their_frame_title() {
        assert_eq!(panel_title(MapSubMode::ChangeMap), "");
        assert_eq!(panel_title(MapSubMode::WideScan), "");
        assert_eq!(panel_title(MapSubMode::Markers), "Markers");
        assert_eq!(panel_title(MapSubMode::Command), "Map");
    }
}
