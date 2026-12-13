//! The compass, Vana'diel clock and weather icon above the chat log.
//!
//! The bottom-left stack places an empty [`CompassClockCluster`]; this plugin
//! fills it and keeps the three readouts current. Windows that cover the
//! cluster still hide it through the Items window's compass yield.

use crate::hud::style::pt;
use bevy::prelude::*;

use crate::hud::item_screen::CompassClockCluster;
#[cfg(not(target_arch = "wasm32"))]
use crate::hud::widescan_tracking;
use crate::hud::{compass, vana_clock, weather_icon};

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
                    compass::update_compass,
                    compass::update_compass_dots,
                    #[cfg(not(target_arch = "wasm32"))]
                    compass::assign_track_pointer_art,
                    #[cfg(not(target_arch = "wasm32"))]
                    compass::update_compass_track_pointer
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
                )
                    .in_set(NavigationHudSet),
            );
    }
}

/// Spawns the compass above a row holding the clock and the weather icon.
pub(crate) fn fill_compass_clock_cluster(
    mut commands: Commands,
    clusters: Query<Entity, Added<CompassClockCluster>>,
) {
    for cluster in &clusters {
        commands.entity(cluster).with_children(|cluster| {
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
                    weather_icon::spawn_weather_icon_as_child(under);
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
