//! Input of the button-assignment window.

use bevy::input::gamepad::Gamepad;
use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use kuluu_render::{PadAction, PadBindings};

use super::super::cues::{Cue, LobbyCues};
use super::super::input::{self, LobbyKey};
use super::super::{PadConfigOpen, PadConfigRequested};
use super::model::{assign, row_at, PadConfigEvent, PadCursor, PadRow, ASSIGNABLE};
use crate::view_native::gamepad_input::LauncherNav;

/// The pad's Confirm and Cancel reach this window as the Enter and Escape that launcher focus
/// navigation synthesizes, so only its directions are read from the pad itself. Otherwise one
/// press would act twice.
fn pressed_keys(
    keys: &mut MessageReader<KeyboardInput>,
    pad: &mut MessageReader<LauncherNav>,
) -> Vec<LobbyKey> {
    keys.read()
        .filter_map(input::from_keyboard)
        .chain(
            pad.read()
                .filter(|nav| matches!(nav, LauncherNav::Move(_)))
                .filter_map(input::from_pad),
        )
        .collect()
}

/// Opens the window when asked, moves its cursor, and assigns the next pad button to a row that
/// waits for one. It runs after launcher focus navigation, so that a pad press and the key
/// synthesized from it are read in the same frame.
pub(super) fn pad_config_keys_system(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    mut requests: MessageReader<PadConfigRequested>,
    open: Option<Res<PadConfigOpen>>,
    gamepads: Query<&Gamepad>,
    mut cursor: ResMut<PadCursor>,
    mut bindings: ResMut<PadBindings>,
    mut commands: Commands,
    mut cues: LobbyCues,
) {
    let requested = requests.read().count() > 0;
    let pressed = pressed_keys(&mut keys, &mut pad);
    if open.is_none() {
        // The press that asked for the window is spent; it does nothing here.
        if requested {
            *cursor = PadCursor::default();
            commands.insert_resource(PadConfigOpen);
        }
        return;
    }
    if cursor.capturing {
        let button = ASSIGNABLE
            .iter()
            .map(|(button, _)| *button)
            .find(|button| gamepads.iter().any(|pad| pad.just_pressed(*button)));
        if let (Some(button), PadRow::Function(action, _)) = (button, row_at(cursor.row)) {
            rebind(&mut bindings, action, button);
            cursor.capturing = false;
            cues.play(Cue::Confirm);
            // The keys of this frame include the ones synthesized from this press.
            return;
        }
    }
    for key in pressed {
        let before = *cursor;
        let event = cursor.apply(key);
        match key {
            LobbyKey::Up | LobbyKey::Down if cursor.row != before.row => cues.play(Cue::Move),
            LobbyKey::Confirm if cursor.capturing != before.capturing => cues.play(Cue::Confirm),
            LobbyKey::Cancel => cues.play(Cue::Cancel),
            _ => {}
        }
        if event == PadConfigEvent::Close {
            commands.remove_resource::<PadConfigOpen>();
            return;
        }
    }
}

/// Writes the bindings only when the assignment changes them, so change detection stays honest.
fn rebind(
    bindings: &mut ResMut<PadBindings>,
    action: PadAction,
    button: bevy::input::gamepad::GamepadButton,
) {
    let mut next = (**bindings).clone();
    assign(&mut next, action, button);
    bindings.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::super::super::cues;
    use super::*;
    use bevy::input::gamepad::GamepadButton;
    use bevy::input::keyboard::{Key, NativeKey};
    use bevy::input::ButtonState;

    fn press(app: &mut App, key_code: KeyCode) {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    #[test]
    fn a_request_opens_the_window_and_the_next_pad_press_is_assigned() {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .add_message::<LauncherNav>()
            .add_message::<PadConfigRequested>()
            .init_resource::<PadCursor>()
            .insert_resource(PadBindings::retail())
            .add_systems(Update, pad_config_keys_system);
        cues::capture(&mut app);
        let pad = app.world_mut().spawn(Gamepad::default()).id();

        app.world_mut().write_message(PadConfigRequested);
        press(&mut app, KeyCode::Enter);
        assert!(app.world().contains_resource::<PadConfigOpen>());
        assert!(!app.world().resource::<PadCursor>().capturing);

        press(&mut app, KeyCode::Enter);
        assert!(app.world().resource::<PadCursor>().capturing);

        app.world_mut()
            .get_mut::<Gamepad>(pad)
            .expect("the pad")
            .digital_mut()
            .press(GamepadButton::East);
        press(&mut app, KeyCode::Escape);
        assert_eq!(
            app.world()
                .resource::<PadBindings>()
                .button(PadAction::Confirm),
            Some(GamepadButton::East)
        );
        assert!(app.world().contains_resource::<PadConfigOpen>());

        app.world_mut()
            .get_mut::<Gamepad>(pad)
            .expect("the pad")
            .digital_mut()
            .clear();
        press(&mut app, KeyCode::Escape);
        assert!(!app.world().contains_resource::<PadConfigOpen>());
    }
}
