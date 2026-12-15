//! Ctrl or Alt with N and Y answer a window as its cancel and confirm keys.
//!
//! Logical matching sees one `Key` and no modifiers, so the modifier-required binds in
//! `Bindings` resolve here. A fresh chord press becomes the Enter or Escape event the
//! window handlers already read, on the pad-synthesized channel.

use bevy::input::keyboard::KeyboardInput;
use bevy::input::{ButtonInput, ButtonState};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use kuluu_render::{Action, Bindings, InputMode, SceneState};

use super::gamepad_input::{emit_pad_key, PadKeyEvent};

pub struct ChordNavPlugin;

impl Plugin for ChordNavPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PadKeyEvent>()
            .add_systems(PreUpdate, chord_nav_system.after(bevy::input::InputSystems));
    }
}

fn chord_nav_system(
    mut keyboard: MessageReader<KeyboardInput>,
    held: Res<ButtonInput<KeyCode>>,
    bindings: Res<Bindings>,
    mode: Res<InputMode>,
    scene_state: Res<SceneState>,
    windows: Query<Entity, With<PrimaryWindow>>,
    mut writer: MessageWriter<PadKeyEvent>,
) {
    let windowed = !matches!(*mode, InputMode::World | InputMode::Chat(_))
        || scene_state.snapshot.dialog.is_some();
    for ev in keyboard.read() {
        if ev.state != ButtonState::Pressed || ev.repeat || !windowed {
            continue;
        }
        let Some(action) = bindings.logical_chord_action(ev.key_code, &held) else {
            continue;
        };
        let Ok(window) = windows.single() else {
            continue;
        };
        let nav = match action {
            Action::NavConfirm | Action::NavCancel => action,
            _ => continue,
        };
        emit_pad_key(&mut writer, window, &bindings, nav);
    }
}

#[cfg(test)]
mod tests {
    use bevy::input::keyboard::Key;

    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<KeyboardInput>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<InputMode>()
            .init_resource::<SceneState>()
            .insert_resource(kuluu_render::keybinds::Preset::Standard.bindings())
            .add_message::<PadKeyEvent>()
            .add_systems(Update, chord_nav_system);
        app.world_mut().spawn(PrimaryWindow);
        app
    }

    fn press(app: &mut App, mods: &[KeyCode], key: KeyCode, logical: &str) -> Vec<Key> {
        let window = app
            .world_mut()
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(app.world())
            .unwrap();
        {
            let mut held = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            held.reset_all();
            for m in mods {
                held.press(*m);
            }
        }
        app.world_mut().write_message(KeyboardInput {
            key_code: key,
            logical_key: Key::Character(logical.into()),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window,
        });
        app.world_mut()
            .resource_mut::<Messages<PadKeyEvent>>()
            .clear();
        app.update();
        app.world_mut()
            .resource_mut::<Messages<PadKeyEvent>>()
            .drain()
            .map(|e| e.0.logical_key)
            .collect()
    }

    #[test]
    fn chords_answer_in_a_window_and_bare_keys_do_not() {
        let mut app = app();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Trade;
        let ctrl = [KeyCode::ControlLeft];
        let alt = [KeyCode::AltLeft];
        assert_eq!(press(&mut app, &ctrl, KeyCode::KeyN, "n"), [Key::Escape]);
        assert_eq!(press(&mut app, &alt, KeyCode::KeyN, "n"), [Key::Escape]);
        assert_eq!(press(&mut app, &ctrl, KeyCode::KeyY, "y"), [Key::Enter]);
        assert!(press(&mut app, &[], KeyCode::KeyN, "n").is_empty());
        assert!(press(&mut app, &[], KeyCode::KeyY, "y").is_empty());
    }

    #[test]
    fn world_mode_ignores_the_chords() {
        let mut app = app();
        assert!(press(&mut app, &[KeyCode::ControlLeft], KeyCode::KeyN, "n").is_empty());
    }
}
