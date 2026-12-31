//! The compass, Vana'diel clock and weather icon above the chat log.
//!
//! The bottom-left stack places an empty [`CompassClockCluster`]; this plugin
//! fills it and keeps the three readouts current. Windows that cover the
//! cluster, a full-screen log and an event hide it through the Items window's
//! compass yield.

use crate::hud::style::pt;
use bevy::prelude::*;

use crate::hud::compass::presence::CompassPresence;
use crate::hud::item_screen::{yield_compass_and_clock, CompassClockCluster};
#[cfg(not(target_arch = "wasm32"))]
use crate::hud::widescan_tracking;
use crate::hud::{compass, vana_clock, weather_icon};
use kuluu_render_ui::hud_hide::CompassHides;

/// Ordering label for the compass, clock and weather updates.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NavigationHudSet;

/// Owns the compass, clock and weather entities and their updates.
///
/// The Vana'diel clock, map data and environment sampling stay independent
/// providers, so omitting this plugin leaves them running. The clock
/// visibility preference stays with the HUD's shared state, because the
/// menu toggles it whether or not the clock draws.
pub struct NavigationHudPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl NavigationHudPlugin {
    /// `schedule` must be the one that runs `spawn_bottom_left_stack`; the
    /// readouts fill its cluster in the same run.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for NavigationHudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<vana_clock::VanaClockVisible>()
            .init_resource::<compass::CompassMobLatch>()
            .add_systems(
                self.spawn_schedule,
                fill_compass_clock_cluster.after(crate::hud::spawn_bottom_left_stack),
            )
            .add_systems(
                Update,
                (
                    compass::update_compass.after(yield_compass_and_clock),
                    compass::update_compass_dots.after(yield_compass_and_clock),
                    (compass::paint_compass_face, compass::presence::fade_compass)
                        .chain()
                        .after(yield_compass_and_clock),
                    #[cfg(not(target_arch = "wasm32"))]
                    compass::assign_track_pointer_art,
                    #[cfg(not(target_arch = "wasm32"))]
                    compass::update_compass_track_pointer
                        .after(yield_compass_and_clock)
                        .after(widescan_tracking::WideScanTrackingSet),
                    #[cfg(not(target_arch = "wasm32"))]
                    vana_clock::update_vana_clock
                        .after(crate::minimap::retail::CurrentMapCellSet)
                        .after(widescan_tracking::WideScanTrackingSet),
                    #[cfg(target_arch = "wasm32")]
                    vana_clock::update_vana_clock
                        .after(crate::hud::widescan_tracking::WideScanTrackingSet),
                    weather_icon::update_weather_icon,
                    vana_clock::apply_vana_clock_visibility,
                    #[cfg(not(target_arch = "wasm32"))]
                    hide_compass_and_clock
                        .after(crate::hud::log_view::LogViewSet)
                        .after(crate::minimap::retail::CurrentMapCellSet),
                    #[cfg(target_arch = "wasm32")]
                    hide_compass_and_clock.after(crate::hud::log_view::LogViewSet),
                )
                    .in_set(NavigationHudSet),
            );
    }
}

/// Hides the readouts where the reference draws none. The full-screen log is a
/// reason to hide the whole cluster, so the compass leaves with its transition.
/// The zone streaming banner and a route chart zone
/// ([`crate::minimap::retail::ZoneMapKind::RouteChart`]) cut only the compass,
/// and it opens when the streaming ends.
/// The clock keeps its place under the empty compass slot.
/// Unverified here against the reference.
pub(crate) fn hide_compass_and_clock(
    view: Option<Res<crate::hud::log_view::LogViewMode>>,
    arrival: Option<Res<kuluu_render_core::zone_arrival::ZoneArrivalState>>,
    #[cfg(not(target_arch = "wasm32"))] map: Option<Res<crate::minimap::retail::CurrentMapCell>>,
    mut clusters: Query<(&mut CompassHides, Option<&mut CompassPresence>)>,
    mut panels: Query<&mut Visibility, With<compass::CompassPanel>>,
) {
    let full = view.is_some_and(|view| *view == crate::hud::log_view::LogViewMode::FullScreen);
    let streaming = arrival.is_some_and(|state| state.is_streaming());
    #[cfg(not(target_arch = "wasm32"))]
    let route_chart = map.is_some_and(|cell| cell.route_chart());
    #[cfg(target_arch = "wasm32")]
    let route_chart = false;
    for (mut hides, presence) in &mut clusters {
        if hides.full_log != full {
            hides.full_log = full;
        }
        if let Some(mut presence) = presence.filter(|_| streaming) {
            presence.wait_to_open();
        }
    }
    for mut visibility in &mut panels {
        let want = if streaming || route_chart {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        visibility.set_if_neq(want);
    }
}

/// Spawns the compass above a row holding the clock; the weather icons sit inside the compass panel.
pub(crate) fn fill_compass_clock_cluster(
    mut commands: Commands,
    clusters: Query<Entity, Added<CompassClockCluster>>,
) {
    for cluster in &clusters {
        let mut cluster = commands.entity(cluster);
        cluster.insert(CompassPresence::default());
        cluster.with_children(|cluster| {
            compass::spawn_compass_as_child(cluster);
            cluster
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: pt(4.0),
                    ..default()
                })
                .with_children(|under| {
                    vana_clock::spawn_vana_clock_as_child(under);
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
    struct EnterGame;

    fn app(with_plugin: bool) -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>();
        app.init_schedule(EnterGame);
        app.add_systems(EnterGame, crate::hud::spawn_bottom_left_stack);
        if with_plugin {
            app.add_plugins(NavigationHudPlugin::new(EnterGame));
        }
        app
    }

    fn count<T: Component>(app: &mut App) -> usize {
        let world = app.world_mut();
        world.query::<&T>().iter(world).count()
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn minimap_widget_ownership_preserves_the_compass_slot() {
        for widget_installed in [false, true] {
            let mut app = app(true);
            if widget_installed {
                app.init_resource::<crate::minimap::MinimapVisible>();
            }
            app.world_mut().run_schedule(EnterGame);
            assert_eq!(
                count::<crate::minimap::MinimapRoot>(&mut app),
                usize::from(widget_installed)
            );
            assert_eq!(count::<compass::CompassPanel>(&mut app), 1);
        }
    }

    /// The plugin fills the stack's cluster once with one compass of four
    /// cardinals, one clock and one weather icon.
    #[test]
    fn the_plugin_fills_the_cluster_once() {
        let mut app = app(true);
        app.world_mut().run_schedule(EnterGame);
        assert_eq!(count::<CompassClockCluster>(&mut app), 1);
        assert_eq!(count::<compass::CompassPanel>(&mut app), 1);
        assert_eq!(count::<compass::CompassLabel>(&mut app), 4);
        assert_eq!(count::<vana_clock::VanaClockOrb>(&mut app), 1);
        assert_eq!(count::<weather_icon::WeatherIconPanel>(&mut app), 1);
    }

    /// The full-screen log is a reason to hide the cluster; a route chart zone
    /// cuts only the compass, so the clock keeps its place.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_log_hides_both_readouts_and_a_route_chart_only_the_compass() {
        use crate::hud::log_view::LogViewMode;
        use crate::minimap::retail::{CurrentMapCell, ZoneMapKind};
        let mut app = App::new();
        app.add_systems(Update, hide_compass_and_clock);
        let compass = app
            .world_mut()
            .spawn((compass::CompassPanel, Visibility::Inherited))
            .id();
        let cluster = app.world_mut().spawn(CompassClockCluster).id();
        let shown = |app: &App| {
            let world = app.world();
            [
                world.get::<Visibility>(compass) == Some(&Visibility::Inherited),
                !world.get::<CompassHides>(cluster).unwrap().any(),
            ]
        };
        app.update();
        assert_eq!(shown(&app), [true, true], "no providers hide nothing");

        app.insert_resource(CurrentMapCell {
            kind: ZoneMapKind::RouteChart,
            ..default()
        });
        app.update();
        assert_eq!(shown(&app), [false, true]);

        app.insert_resource(LogViewMode::FullScreen);
        app.update();
        assert_eq!(shown(&app), [false, false]);

        app.insert_resource(LogViewMode::default());
        app.insert_resource(CurrentMapCell {
            kind: ZoneMapKind::Gridded,
            ..default()
        });
        app.update();
        assert_eq!(shown(&app), [true, true]);
    }

    /// Without the plugin the stack keeps an empty cluster and no readout.
    #[test]
    fn omitting_the_plugin_leaves_the_cluster_empty() {
        let mut app = app(false);
        app.world_mut().run_schedule(EnterGame);
        assert_eq!(count::<CompassClockCluster>(&mut app), 1);
        assert_eq!(count::<compass::CompassPanel>(&mut app), 0);
        assert_eq!(count::<vana_clock::VanaClockOrb>(&mut app), 0);
        assert_eq!(count::<weather_icon::WeatherIconPanel>(&mut app), 0);
    }
}
