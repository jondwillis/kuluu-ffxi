//! Injected text typed into installed text fields.

use super::*;
use crate::view_native::widgets::text_field::{TextField, TextFieldPlugin};
use bevy::input_focus::{InputDispatchPlugin, InputFocus};
use bevy::text::{apply_text_edits, EditableText, FontCx, LayoutCx};

#[test]
fn injected_text_edits_installed_plain_and_masked_fields_once_per_character() {
    for mask in [false, true] {
        let mut app = App::new();
        let queue = Arc::new(Mutex::new(Vec::new()));
        app.add_plugins((
            MinimalPlugins,
            bevy::input::InputPlugin,
            bevy::window::WindowPlugin::default(),
            InputDispatchPlugin,
            bevy::ui_widgets::TextInputPlugin,
            TextFieldPlugin,
        ))
        .init_resource::<InputFocus>()
        .init_resource::<FontCx>()
        .init_resource::<LayoutCx>()
        .init_resource::<bevy::clipboard::Clipboard>()
        .init_resource::<bevy::picking::events::PointerState>()
        .init_resource::<UiScale>()
        .add_message::<bevy::picking::events::PointerRelease>()
        .insert_resource(KeyDriveQueue(queue.clone()))
        .add_systems(First, key_drive_system)
        .add_systems(PostUpdate, apply_text_edits);
        let field = app.world_mut().spawn(TextField { mask, ..default() }).id();
        app.insert_resource(InputFocus::from_entity(field));
        app.update();
        let sample = "aB#é界";
        queue.lock().unwrap().push(KeyMsg::Type(sample.into()));
        for count in 1..=sample.chars().count() + 1 {
            app.update();
            let expected: String = sample.chars().take(count).collect();
            assert_eq!(
                app.world().get::<TextField>(field).unwrap().value,
                expected,
                "mask={mask}, update={count}",
            );
            if !mask {
                assert_eq!(
                    app.world()
                        .get::<EditableText>(field)
                        .unwrap()
                        .value()
                        .to_string(),
                    expected,
                );
            }
        }
    }
}
