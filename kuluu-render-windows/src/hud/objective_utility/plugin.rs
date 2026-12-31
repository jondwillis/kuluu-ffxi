use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

use super::{column, countdown, help, progress};
use crate::hud::menu_help_bar::MenuHelpContentSet;

/// The objective utility members. Disable one to omit its part; the others
/// keep working.
pub struct ObjectiveUtilityPlugins;

impl PluginGroup for ObjectiveUtilityPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(ObjectiveCountdownPlugin)
            .add(ObjectiveProgressPlugin)
            .add(ObjectiveHelpPlugin)
    }
}

/// Ordering of the objective systems: the shared column exists before the
/// members fill it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectiveUtilitySet {
    Column,
    Present,
}

/// The shared column. Each member that draws into it adds this plugin.
struct ObjectiveColumnPlugin;

impl Plugin for ObjectiveColumnPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<column::ObjectivePresenters>()
            .configure_sets(
                Update,
                (ObjectiveUtilitySet::Column, ObjectiveUtilitySet::Present).chain(),
            )
            .add_systems(
                Update,
                column::sync_column.in_set(ObjectiveUtilitySet::Column),
            );
    }
}

fn add_column(app: &mut App) -> Mut<'_, column::ObjectivePresenters> {
    if !app.is_plugin_added::<ObjectiveColumnPlugin>() {
        app.add_plugins(ObjectiveColumnPlugin);
    }
    app.world_mut()
        .resource_mut::<column::ObjectivePresenters>()
}

/// The time-limit box: an hourglass and the remaining time, counted down on
/// the local clock.
pub struct ObjectiveCountdownPlugin;

impl Plugin for ObjectiveCountdownPlugin {
    fn build(&self, app: &mut App) {
        add_column(app).countdown = true;
        app.init_resource::<countdown::ObjectiveCountdownShown>()
            .add_systems(
                Update,
                countdown::update_countdown.in_set(ObjectiveUtilitySet::Present),
            );
    }
}

/// The progress rows or the scoreboard, below the box.
pub struct ObjectiveProgressPlugin;

impl Plugin for ObjectiveProgressPlugin {
    fn build(&self, app: &mut App) {
        add_column(app).progress = true;
        app.init_resource::<progress::ObjectiveSideNames>()
            .add_systems(
                Update,
                progress::update_progress.in_set(ObjectiveUtilitySet::Present),
            );
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            progress::read_side_names.before(ObjectiveUtilitySet::Present),
        );
    }
}

/// Resolves the help entry numbers to text for the top Help strip.
pub struct ObjectiveHelpPlugin;

impl Plugin for ObjectiveHelpPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<help::ObjectiveHelpText>()
            .init_resource::<help::ObjectiveHelpTable>()
            .init_resource::<help::ObjectiveHelpReturn>()
            .add_systems(
                Update,
                (help::update_help, help::wait_for_the_strip)
                    .chain()
                    .before(MenuHelpContentSet),
            );
    }
}
