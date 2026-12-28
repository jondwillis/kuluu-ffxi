//! Publishes the window's aspect for event scripts. A composition without this
//! plugin leaves opcode 0xDA on its missing-provider value.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use kuluu_session::background_aspect_record::BackgroundAspectRecord;

#[derive(Resource, Default)]
pub(super) struct BackgroundAspectHandle(pub(super) BackgroundAspectRecord);

pub(super) struct EventAspectPlugin;

impl Plugin for EventAspectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BackgroundAspectHandle>()
            .add_systems(Update, publish);
    }
}

fn publish(windows: Query<&Window, With<PrimaryWindow>>, handle: Res<BackgroundAspectHandle>) {
    if let Ok(window) = windows.single() {
        handle.0.publish(window.width(), window.height());
    }
}
