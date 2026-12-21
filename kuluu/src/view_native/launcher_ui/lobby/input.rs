//! Keyboard and pad input for the lobby screens, as one semantic key.

use bevy::input::keyboard::KeyboardInput;
use bevy::input::ButtonState;
use bevy::prelude::*;

use crate::view_native::gamepad_input::{LauncherNav, NavDir};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LobbyKey {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
}

/// The lobby key for a key press. A held arrow repeats; a held Enter or
/// Escape does not, so one press cannot pass through two screens.
pub(super) fn from_keyboard(ev: &KeyboardInput) -> Option<LobbyKey> {
    if ev.state != ButtonState::Pressed {
        return None;
    }
    let key = match ev.key_code {
        KeyCode::ArrowUp | KeyCode::Numpad8 => LobbyKey::Up,
        KeyCode::ArrowDown | KeyCode::Numpad2 => LobbyKey::Down,
        KeyCode::ArrowLeft | KeyCode::Numpad4 => LobbyKey::Left,
        KeyCode::ArrowRight | KeyCode::Numpad6 => LobbyKey::Right,
        KeyCode::Enter | KeyCode::NumpadEnter => LobbyKey::Confirm,
        KeyCode::Escape => LobbyKey::Cancel,
        _ => return None,
    };
    let repeats = matches!(
        key,
        LobbyKey::Up | LobbyKey::Down | LobbyKey::Left | LobbyKey::Right
    );
    (!ev.repeat || repeats).then_some(key)
}

pub(super) fn from_pad(nav: &LauncherNav) -> Option<LobbyKey> {
    match nav {
        LauncherNav::Move(NavDir::Up) => Some(LobbyKey::Up),
        LauncherNav::Move(NavDir::Down) => Some(LobbyKey::Down),
        LauncherNav::Move(NavDir::Left) => Some(LobbyKey::Left),
        LauncherNav::Move(NavDir::Right) => Some(LobbyKey::Right),
        LauncherNav::Confirm => Some(LobbyKey::Confirm),
        LauncherNav::Cancel => Some(LobbyKey::Cancel),
        LauncherNav::Page(_) | LauncherNav::Secondary => None,
    }
}

/// Every lobby key pressed since the reader last ran. A screen whose reader is
/// gated on its state can still read, on its first frame, a press made on the
/// screen before it, so such a screen drops the keys of that frame.
pub(super) fn read(
    keys: &mut MessageReader<KeyboardInput>,
    pad: &mut MessageReader<LauncherNav>,
) -> Vec<LobbyKey> {
    keys.read()
        .filter_map(from_keyboard)
        .chain(pad.read().filter_map(from_pad))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::keyboard::Key;

    fn press(key_code: KeyCode, repeat: bool) -> KeyboardInput {
        KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state: ButtonState::Pressed,
            text: None,
            repeat,
            window: Entity::PLACEHOLDER,
        }
    }

    #[test]
    fn arrows_repeat_and_enter_does_not() {
        assert_eq!(
            from_keyboard(&press(KeyCode::ArrowDown, true)),
            Some(LobbyKey::Down)
        );
        assert_eq!(from_keyboard(&press(KeyCode::Enter, true)), None);
        assert_eq!(
            from_keyboard(&press(KeyCode::NumpadEnter, false)),
            Some(LobbyKey::Confirm)
        );
        assert_eq!(
            from_keyboard(&press(KeyCode::Escape, false)),
            Some(LobbyKey::Cancel)
        );
    }
}
