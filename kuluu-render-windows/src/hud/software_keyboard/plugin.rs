use bevy::prelude::*;

use super::model::{
    SoftwareKeyboardLayout, SoftwareKeyboardPress, SoftwareKeyboardState, TextEntryAction,
};
use super::view::{paint_keys, place_title, sync_window};
use crate::hud::menu_field::MenuFieldPlugin;

/// Hosts run this after the keyboard state changes in a frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SoftwareKeyboardViewSet;

/// Draws [`SoftwareKeyboardState`]. The layout and the state changes belong to
/// the host.
pub struct SoftwareKeyboardViewPlugin;

impl Plugin for SoftwareKeyboardViewPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MenuFieldPlugin>() {
            app.add_plugins(MenuFieldPlugin);
        }
        app.init_resource::<SoftwareKeyboardLayout>()
            .init_resource::<SoftwareKeyboardState>()
            .add_message::<SoftwareKeyboardPress>()
            .add_message::<TextEntryAction>()
            .add_systems(
                Update,
                (sync_window, place_title, paint_keys)
                    .chain()
                    .in_set(SoftwareKeyboardViewSet),
            );
    }
}
