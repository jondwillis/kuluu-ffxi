use super::*;

#[test]
fn the_list_panel_marks_the_cursor_row_and_carries_the_detail_column() {
    let row = |text: &str, detail: &str, is_cursor| PanelRow {
        text: text.into(),
        detail: detail.into(),
        color: theme::TEXT,
        is_cursor,
        slot_icon: None,
        party: false,
    };
    let rows = [
        row("a", "", false),
        row("b", "[2]", true),
        row("c", "", false),
    ];
    let mut state = MapScreenState::default();
    let list = panel_list(&state, &rows, 1, 5);
    assert_eq!(list.rows.len(), 2);
    assert_eq!(list.cursor, Some(0));
    assert!(list.focused);
    assert_eq!(list.rows[0].note.as_deref(), Some("[2]"));
    // A chosen Wide Scan row keeps its mark while its actions hold input.
    state.widescan_action = Some(0);
    assert!(!panel_list(&state, &rows, 0, 5).focused);
}

#[test]
fn party_rows_draw_square_icons_and_empty_rows_keep_their_pill() {
    let state = MapScreenState {
        mode: MapSubMode::Markers,
        party_page: Some(0),
        party_rows: 1,
        ..Default::default()
    };
    let pin = crate::hud::map_party_markers::PartyPin {
        id: 2,
        name: "Trialdk".into(),
        position: bevy::prelude::Vec3::ZERO,
        allied: false,
    };
    let rows = panel_rows(
        &state,
        &SceneSnapshot::default(),
        &[],
        &ChangeMapCatalog::default(),
        std::slice::from_ref(&pin),
    );
    let list = panel_list(&state, &rows, 0, PANEL_ROWS);
    assert_eq!(list.rows.len(), MARKER_SLOT_ROWS);
    assert!(list.rows.iter().all(|row| row.pill && row.square_icon));
    assert_eq!(list.rows[0].slot_pill, Some(pin.color()));
    assert!(list.rows[1..].iter().all(|row| row.slot_pill.is_none()));
}

#[test]
fn the_wide_scan_list_shows_the_whole_map_and_keeps_the_players_zoom() {
    let mut state = MapScreenState::default();
    assert_eq!(drawn_map_zoom(&state), MapZoom::DEFAULT);
    state.mode = MapSubMode::WideScan;
    assert_eq!(drawn_map_zoom(&state), MapZoom::MIN);
    assert_eq!(state.zoom.get(), MapZoom::DEFAULT);
}
