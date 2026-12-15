//! Title Config input: keys and pad move the cursor and pick values while
//! the window is open.

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;

use super::super::input;
use super::model::{ConfigCursor, ConfigEvent, TitleSettings};
use super::TitleConfigOpen;
use crate::view_native::gamepad_input::LauncherNav;

/// Reads every frame, open or not, so a press from before the window opened
/// never acts on it. It runs before the title menu reads keys, so the Enter
/// that opens the window does not also reach it.
pub(super) fn title_config_keys_system(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    open: Option<Res<TitleConfigOpen>>,
    mut cursor: ResMut<ConfigCursor>,
    mut settings: ResMut<TitleSettings>,
    mut commands: Commands,
) {
    let pressed = input::read(&mut keys, &mut pad);
    if open.is_none() {
        return;
    }
    for key in pressed {
        let mut values = settings.0.clone();
        match cursor.apply(key, &mut values) {
            ConfigEvent::None => {}
            ConfigEvent::Changed => {
                settings.0 = values;
                persist(&settings);
            }
            ConfigEvent::Close => {
                commands.remove_resource::<TitleConfigOpen>();
                *cursor = ConfigCursor::default();
                return;
            }
        }
    }
}

/// Writes the values to the launcher store. A failed write keeps the value
/// for this run and logs.
fn persist(settings: &TitleSettings) {
    let mut store = crate::launcher_store::load();
    store.title_config = settings.0.clone();
    if let Err(error) = crate::launcher_store::save(&store) {
        warn!("title config: could not save the launcher store: {error}");
    }
}
