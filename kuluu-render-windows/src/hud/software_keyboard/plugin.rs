use bevy::prelude::*;

use super::model::{
    SoftwareKeyboardLayout, SoftwareKeyboardPress, SoftwareKeyboardState, TextEntryAction,
};
use super::view::{paint_keys, sync_window};

/// Hosts run this after the keyboard state changes in a frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SoftwareKeyboardViewSet;

/// Draws [`SoftwareKeyboardState`]. The layout and the state changes belong to
/// the host.
pub struct SoftwareKeyboardViewPlugin;

impl Plugin for SoftwareKeyboardViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SoftwareKeyboardLayout>()
            .init_resource::<SoftwareKeyboardState>()
            .add_message::<SoftwareKeyboardPress>()
            .add_message::<TextEntryAction>()
            .add_systems(
                Update,
                (sync_window, paint_keys)
                    .chain()
                    .in_set(SoftwareKeyboardViewSet),
            );
    }
}
