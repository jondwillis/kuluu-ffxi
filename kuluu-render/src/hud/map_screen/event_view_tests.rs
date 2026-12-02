//! Event view entry, exit and cleanup of the Map window state.

use super::*;
use crate::input_mode::{InputMode, MenuKind};
use bevy::ecs::world::World;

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
    let mut stack = crate::input_mode::MenuStack::root();
    stack.push(MenuKind::Map);
    world.insert_resource(InputMode::Menu(stack));
    world.run_system_once(spawn_map_screen).unwrap();

    world.resource_mut::<MapScreenState>().enter_event_view();
    for (image_alpha, backdrop_alpha) in [(0.408, 0.909), (MAP_IMAGE_ALPHA, MAP_BACKDROP_ALPHA)]
    {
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
    let mut stack = crate::input_mode::MenuStack::root();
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
