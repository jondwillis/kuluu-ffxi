//! Event view entry, exit and cleanup of the Map window state.

use super::*;
use bevy::ecs::world::World;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

#[test]
fn the_ordinary_map_restores_its_image_and_backdrop_after_an_event() {
    use bevy::ecs::system::RunSystemOnce;
    let mut world = World::new();
    world.init_resource::<Assets<Image>>();
    world.init_resource::<SceneState>();
    world.init_resource::<MapScreenState>();
    world.init_resource::<ViewedMap>();
    world.init_resource::<MinimapState>();
    world.init_resource::<MinimapMode>();
    world.init_resource::<MapView>();
    let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
    stack.push(MenuKind::Map);
    world.insert_resource(InputMode::Menu(stack));
    world.run_system_once(spawn_map_screen).unwrap();

    world.resource_mut::<MapScreenState>().enter_event_view();
    for (image_alpha, backdrop_alpha) in [
        (0.408, 0.909),
        (MAP_IMAGE_ALPHA, map_backdrop_alpha(MAP_IMAGE_ALPHA)),
    ] {
        world.run_system_once(update_map_screen_image).unwrap();
        let image = world
            .query_filtered::<&ImageNode, With<MapScreenImage>>()
            .single(&world)
            .unwrap();
        assert_eq!(image.color.alpha(), image_alpha);
        let root = world
            .query_filtered::<&BackgroundColor, With<MapScreenRoot>>()
            .single(&world)
            .unwrap();
        assert_eq!(root.0, Color::BLACK.with_alpha(backdrop_alpha));
        world.resource_mut::<MapScreenState>().leave_event_view();
    }
}

#[test]
fn the_event_view_uses_the_event_zoom_and_gives_the_player_zoom_back() {
    let mut s = MapScreenState::default();
    s.zoom.hold(1.0, 0.5);
    let player = s.zoom;
    s.enter_event_view();
    s.enter_event_view();
    assert!(s.event_view);
    assert_eq!(s.mode, MapSubMode::Markers);
    assert_eq!(s.zoom.get(), MapZoom::EVENT);
    s.reset();
    assert_eq!(s.zoom, player);
    assert!(!s.event_view);
    assert_eq!(s.mode, MapSubMode::Command);
}

#[test]
fn a_map_that_closes_without_a_reset_leaves_the_event_view() {
    use bevy::ecs::system::RunSystemOnce;
    let mut world = World::new();
    let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
    stack.push(MenuKind::Map);
    world.insert_resource(InputMode::Menu(stack));
    let mut state = MapScreenState::default();
    let player = state.zoom;
    state.enter_event_view();
    world.insert_resource(state);
    world.run_system_once(reset_map_screen_on_open).unwrap();
    assert!(world.resource::<MapScreenState>().event_view);
    // Zone change or disconnect returns the input mode to the world.
    world.insert_resource(InputMode::World);
    world.run_system_once(reset_map_screen_on_open).unwrap();
    let state = world.resource::<MapScreenState>();
    assert!(!state.event_view);
    assert_eq!(state.zoom, player);
}

#[test]
fn the_ordinary_map_keeps_its_command_menu_and_zoom() {
    let s = MapScreenState::default();
    assert!(!s.event_view);
    assert_eq!(s.mode, MapSubMode::Command);
    assert_eq!(s.zoom.get(), MapZoom::DEFAULT);
}

#[test]
fn foreign_event_map_and_roster_follow_the_marker_while_change_map_shows_the_whole_sheet() {
    use crate::minimap::MinimapAabb;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_snapshot::Vec3;

    let pct = |value| match value {
        Val::Percent(p) => p,
        other => panic!("expected a percentage, got {other:?}"),
    };
    let mut app = App::new();
    app.init_resource::<Assets<Image>>()
        .init_resource::<SceneState>()
        .init_resource::<MapScreenState>()
        .init_resource::<crate::hud::map_party_markers::MapPartySnapshot>()
        .init_resource::<MapView>()
        .init_resource::<MapMarkers>()
        .init_resource::<ChangeMapCatalog>();
    app.add_plugins(crate::minimap::MapDataPlugin);
    let world = app.world_mut();
    let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
    stack.push(MenuKind::Map);
    world.insert_resource(InputMode::Menu(stack));
    world.run_system_once(spawn_map_screen).unwrap();
    world.resource_mut::<SceneState>().snapshot.zone_id = Some(234);
    world.insert_resource(ViewedMap {
        key: Some((236, 0)),
        image: None,
        aabb: Some(MinimapAabb {
            min: Vec2::ZERO,
            max: Vec2::splat(512.0),
        }),
    });
    let mut state = world.resource_mut::<MapScreenState>();
    state.viewed = Some((236, 0));
    state.enter_event_view();
    state.focus = Some(Vec2::new(303.0, 392.0));
    let mut markers = world.resource_mut::<MapMarkers>();
    markers.set_landmark(
        236,
        3,
        Some(MapMarker::at(
            Vec3 {
                x: 303.0,
                y: 0.0,
                z: 392.0,
            },
            "Gwinar",
        )),
    );
    markers.set_landmark(234, 0, Some(MapMarker::at(Vec3::default(), "Arva")));

    for (event, width, left, top) in [
        (true, 175.0, 39.0625, 50.0),
        (false, 100.0, 59.1797, 76.5625),
    ] {
        world.resource_mut::<MapScreenState>().event_view = event;
        world.run_system_once(update_map_view).unwrap();
        world.run_system_once(update_map_screen_image).unwrap();
        world.run_system_once(update_map_placed_markers).unwrap();
        world.run_system_once(update_map_panel).unwrap();
        let image = world
            .query_filtered::<&Node, With<MapScreenImage>>()
            .single(world)
            .unwrap();
        assert!((pct(image.width) - width).abs() < 0.001);
        let (_, dot) = world
            .query::<(&MapPlacedMarker, &Node)>()
            .iter(world)
            .find(|(marker, _)| marker.slot == MARKER_SLOTS + 3)
            .unwrap();
        assert_eq!(dot.display, Display::Flex);
        assert!((pct(dot.left) - left).abs() < 0.001);
        assert!((pct(dot.top) - top).abs() < 0.001);
        let roster = world
            .query_filtered::<&MenuList, With<MapPanelRoot>>()
            .single(world)
            .unwrap();
        assert!(roster.rows[0].label.is_empty());
        assert_eq!(roster.rows[3].label, "Gwinar");
        assert_ne!(roster.rows[0].slot_pill, roster.rows[3].slot_pill);
    }

    world.resource_mut::<MapScreenState>().marker_page = 0;
    world.run_system_once(update_map_placed_markers).unwrap();
    world.run_system_once(update_map_panel).unwrap();
    let (_, dot) = world
        .query::<(&MapPlacedMarker, &Node)>()
        .iter(world)
        .find(|(marker, _)| marker.slot == MARKER_SLOTS + 3)
        .unwrap();
    assert_eq!(
        dot.display,
        Display::None,
        "no landmark dot on the red page"
    );
    let roster = world
        .query_filtered::<&MenuList, With<MapPanelRoot>>()
        .single(world)
        .unwrap();
    assert!(roster.rows[3].label.is_empty());
}
