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
fn the_wide_scan_list_keeps_the_zoom_of_the_map() {
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render_ui::input_mode::MenuStack;

    let full = crate::minimap::MinimapAabb {
        min: Vec2::splat(-50.0),
        max: Vec2::splat(50.0),
    };
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Map);
    let mut world = World::new();
    world.init_resource::<SceneState>();
    world.init_resource::<MapScreenState>();
    world.init_resource::<MapView>();
    world.init_resource::<ViewedMap>();
    world.init_resource::<MinimapMode>();
    world.insert_resource(InputMode::Menu(stack));
    world.insert_resource(MinimapState {
        retail_aabb: Some(full),
        aabb: Some(full),
        ..default()
    });
    for mode in [MapSubMode::Command, MapSubMode::WideScan] {
        world.resource_mut::<MapScreenState>().mode = mode;
        world.run_system_once(update_map_view).unwrap();
        let shown = world.resource::<MapView>().visible_aabb.unwrap();
        assert_eq!(shown.max.x - shown.min.x, 100.0 / MapZoom::DEFAULT);
    }
}

#[test]
fn a_short_wide_scan_list_keeps_the_height_of_a_full_page() {
    let state = MapScreenState {
        mode: MapSubMode::WideScan,
        ..Default::default()
    };
    let hit = PanelRow {
        text: "Steppe Hare".into(),
        detail: String::new(),
        color: theme::TEXT,
        is_cursor: true,
        slot_icon: None,
        party: false,
    };
    for (rows, first) in [(vec![], ""), (vec![hit], "Steppe Hare")] {
        let list = panel_list(&state, &rows, 0, WIDESCAN_VISIBLE_ROWS);
        assert_eq!(list.rows.len(), WIDESCAN_VISIBLE_ROWS);
        assert_eq!(list.rows[0].label, first);
        assert!(list.rows[1..].iter().all(|row| row.label.is_empty()));
        assert_eq!(list.cursor, Some(0));
    }
}
