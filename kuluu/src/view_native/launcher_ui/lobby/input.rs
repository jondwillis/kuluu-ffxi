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

/// The lobby key for a pad message: the directions only. Launcher focus
/// navigation owns Confirm and Cancel: it answers them on the focused widget,
/// or sends the Enter or Escape that [`from_keyboard`] reads. Reading them here
/// too would make one press act twice.
fn from_pad(nav: &LauncherNav) -> Option<LobbyKey> {
    match nav {
        LauncherNav::Move(NavDir::Up) => Some(LobbyKey::Up),
        LauncherNav::Move(NavDir::Down) => Some(LobbyKey::Down),
        LauncherNav::Move(NavDir::Left) => Some(LobbyKey::Left),
        LauncherNav::Move(NavDir::Right) => Some(LobbyKey::Right),
        LauncherNav::Confirm
        | LauncherNav::Cancel
        | LauncherNav::Page(_)
        | LauncherNav::Secondary => None,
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

/// A key of a lobby list that has a second box, which the window key goes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ListKey {
    Menu(LobbyKey),
    Window,
}

/// [`read`] with the window key: Numpad + and the pad's second button.
pub(super) fn read_list(
    keys: &mut MessageReader<KeyboardInput>,
    pad: &mut MessageReader<LauncherNav>,
) -> Vec<ListKey> {
    let keyboard = |ev: &KeyboardInput| {
        let window =
            ev.state == ButtonState::Pressed && !ev.repeat && ev.key_code == KeyCode::NumpadAdd;
        if window {
            Some(ListKey::Window)
        } else {
            from_keyboard(ev).map(ListKey::Menu)
        }
    };
    let pad_key = |nav: &LauncherNav| match nav {
        LauncherNav::Secondary => Some(ListKey::Window),
        nav => from_pad(nav).map(ListKey::Menu),
    };
    keys.read()
        .filter_map(keyboard)
        .chain(pad.read().filter_map(pad_key))
        .collect()
}

/// Pad presses as the running lobby sees them, for screen tests.
#[cfg(test)]
pub(super) mod pad_press {
    use bevy::input::keyboard::KeyboardInput;
    use bevy::input_focus::{InputFocus, InputFocusVisible};
    use bevy::prelude::*;
    use bevy::window::PrimaryWindow;

    use crate::view_native::gamepad_input::LauncherNav;
    use crate::view_native::launcher_ui::common::{launcher_focus_nav_system, LauncherFocusMode};
    use crate::view_native::launcher_ui::steam_keyboard::OskRequest;

    /// Adds launcher focus navigation ahead of the screen systems in `Update`.
    pub fn add_focus_nav(app: &mut App) {
        app.add_message::<LauncherNav>()
            .add_message::<KeyboardInput>()
            .add_message::<OskRequest>()
            .init_resource::<InputFocus>()
            .init_resource::<InputFocusVisible>()
            .init_resource::<LauncherFocusMode>()
            .add_systems(PreUpdate, launcher_focus_nav_system);
        app.world_mut().spawn(PrimaryWindow);
    }

    pub fn press(app: &mut App, nav: LauncherNav) {
        app.world_mut().write_message(nav);
        app.update();
    }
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
    fn the_pad_gives_directions_and_leaves_confirm_and_cancel_to_focus_navigation() {
        assert_eq!(
            from_pad(&LauncherNav::Move(NavDir::Left)),
            Some(LobbyKey::Left)
        );
        assert_eq!(from_pad(&LauncherNav::Confirm), None);
        assert_eq!(from_pad(&LauncherNav::Cancel), None);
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
