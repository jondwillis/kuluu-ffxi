//! The Map window over a route chart: the whole ferry, airship or Manaclipper
//! chart with no position, markers, grid label or command menu.
//!
//! [`crate::minimap::retail::ZoneMapKind::RouteChart`] decides which zones
//! show one. The map view, side menu and input read
//! [`MapScreenState::route_chart`].

use bevy::prelude::*;

use super::{map_open, MapGridAnchor, MapScreenOverlayLayer, MapScreenState};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;

/// Publishes [`MapScreenState::route_chart`]. The Map window's presenters order
/// after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct MapRouteChartSet;

/// Publishes [`MapScreenState::route_chart`] while the Map is open. Change Map
/// and event maps show another map, so only the live zone's chart counts.
pub(crate) fn publish_map_route_chart(
    mode: Res<InputMode>,
    current: Option<Res<crate::minimap::retail::CurrentMapCell>>,
    scene_state: Res<SceneState>,
    mut state: ResMut<MapScreenState>,
) {
    let live_zone = scene_state.snapshot.zone_id.unwrap_or(0);
    let chart = map_open(&mode)
        && current.is_some_and(|cell| cell.route_chart())
        && !state.event_view
        && state.viewed_override(live_zone).is_none();
    if state.route_chart != chart {
        state.route_chart = chart;
    }
}

/// Hides the marker layer and the grid label over a route chart and over a map that fades out.
pub(super) fn update_map_route_chart_layers(
    map_state: Res<MapScreenState>,
    mut layers: Query<&mut Node, Or<(With<MapScreenOverlayLayer>, With<MapGridAnchor>)>>,
) {
    let want = if map_state.route_chart || map_state.closing() {
        Display::None
    } else {
        Display::Flex
    };
    for mut node in &mut layers {
        if node.display != want {
            node.display = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        spawn_map_screen, update_map_side_menu, update_map_view, MapSideMenuRoot, MapView,
        ViewedMap,
    };
    use super::*;
    use crate::minimap::retail::{CurrentMapCell, ZoneMapKind};
    use crate::minimap::{MinimapAabb, MinimapMode, MinimapState};
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render_core::components::IsSelf;
    use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

    fn displays<F: bevy::ecs::query::QueryFilter>(world: &mut World) -> Vec<Display> {
        world
            .query_filtered::<&Node, F>()
            .iter(world)
            .map(|node| node.display)
            .collect()
    }

    /// A route chart zone shows the whole chart from its top edge with no
    /// command menu, grid label or markers. Leaving the chart restores them.
    #[test]
    fn a_route_chart_shows_the_whole_chart_without_position_or_menu() {
        let full = MinimapAabb {
            min: Vec2::new(-50.0, -50.0),
            max: Vec2::new(50.0, 50.0),
        };
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Map);
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<SceneState>()
            .init_resource::<MapScreenState>()
            .init_resource::<MapView>()
            .init_resource::<ViewedMap>()
            .init_resource::<MinimapMode>()
            .insert_resource(InputMode::Menu(stack))
            .insert_resource(MinimapState {
                retail_aabb: Some(full),
                aabb: Some(full),
                ..default()
            })
            .insert_resource(CurrentMapCell {
                kind: ZoneMapKind::RouteChart,
                ..default()
            });
        app.world_mut().run_system_once(spawn_map_screen).unwrap();
        // The player stands at the chart's far corner.
        app.world_mut()
            .spawn((IsSelf, Transform::from_xyz(45.0, 0.0, 45.0)));
        let run = |app: &mut App| {
            let world = app.world_mut();
            world.run_system_once(publish_map_route_chart).unwrap();
            world.run_system_once(update_map_view).unwrap();
            world.run_system_once(update_map_side_menu).unwrap();
            world
                .run_system_once(update_map_route_chart_layers)
                .unwrap();
        };
        type Layers = Or<(With<MapScreenOverlayLayer>, With<MapGridAnchor>)>;

        run(&mut app);
        let state = app.world().resource::<MapScreenState>();
        assert!(state.route_chart);
        assert_eq!(state.help_title(), Some(""));
        let visible = app.world().resource::<MapView>().visible_aabb.unwrap();
        assert_eq!(visible.min, full.min, "anchored at the chart's top-left");
        assert_eq!(visible.max.x, full.max.x, "fitted to the window width");
        let world = app.world_mut();
        assert_eq!(displays::<With<MapSideMenuRoot>>(world), [Display::None]);
        assert_eq!(displays::<Layers>(world), [Display::None; 2]);

        app.insert_resource(CurrentMapCell {
            kind: ZoneMapKind::Gridded,
            ..default()
        });
        run(&mut app);
        assert!(!app.world().resource::<MapScreenState>().route_chart);
        let world = app.world_mut();
        assert_ne!(displays::<With<MapSideMenuRoot>>(world), [Display::None]);
        assert_eq!(displays::<Layers>(world), [Display::Flex; 2]);

        world.resource_mut::<MapScreenState>().close_opacity = Some(1.0);
        run(&mut app);
        assert_eq!(displays::<Layers>(app.world_mut()), [Display::None; 2]);
    }
}
