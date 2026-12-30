//! Publishes the install's action names from the command surface to the menus.

use bevy::prelude::*;
use kuluu_render::hud::action_names::ActionNames;

use super::command_surface::CommandSurface;

/// Owns [`ActionNames`]. Without it the menus list the built-in names.
pub struct ActionNamesPlugin;

impl Plugin for ActionNamesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActionNames>().add_systems(
            Update,
            publish_action_names.run_if(resource_exists_and_changed::<CommandSurface>),
        );
    }
}

/// Follows the surface, which is replaced whenever the launcher swaps the
/// install.
fn publish_action_names(surface: Res<CommandSurface>, mut names: ResMut<ActionNames>) {
    names.set_if_neq(surface.action_names());
}
