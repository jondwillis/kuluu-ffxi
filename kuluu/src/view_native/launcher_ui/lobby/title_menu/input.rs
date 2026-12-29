//! Title menu input: keys and pad move the cursor and act on its row.

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;

use super::super::cues::{Cue, LobbyCues};
use super::super::input::{self, LobbyKey};
use super::super::title_config::TitleConfigOpen;
use super::super::RosterMode;
use super::model::{TitleAction, TitleCursor};
use super::view::TitleMenuRoot;
use crate::view_native::gamepad_input::LauncherNav;
use crate::view_native::launcher_ui::composition::LauncherWorkflows;
use crate::view_native::launcher_ui::LauncherState;

pub(super) fn title_keys_system(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    mut cursor: ResMut<TitleCursor>,
    workflows: Res<LauncherWorkflows>,
    mut commands: Commands,
    mut next: ResMut<NextState<LauncherState>>,
    mut exit: MessageWriter<AppExit>,
    config: Option<Res<TitleConfigOpen>>,
    prompt: Option<Res<super::super::LobbyPromptOpen>>,
    entered: Query<(), Added<TitleMenuRoot>>,
    mut cues: LobbyCues,
    mut config_was_open: Local<bool>,
) {
    let pressed = input::read(&mut keys, &mut pad);
    // The Escape that closes the Config window has already been handled when
    // this system runs, with the window gone.
    let config_closed = std::mem::replace(&mut *config_was_open, config.is_some());
    // On the menu's first frame the reader still holds the press that opened
    // it, such as the OK of a refused select; acting on it would choose the
    // focused row at once.
    if config.is_some()
        || config_closed
        || prompt.is_some_and(|prompt| prompt.0)
        || !entered.is_empty()
    {
        return;
    }
    for key in pressed {
        let action = cursor.apply(key, &workflows);
        match key {
            // The reference plays the cursor cue on Escape, not the cancel cue.
            LobbyKey::Up | LobbyKey::Down | LobbyKey::Cancel => cues.play(Cue::Move),
            LobbyKey::Confirm => cues.play(Cue::Confirm),
            LobbyKey::Left | LobbyKey::Right => {}
        }
        if let Some(action) = action {
            // A click opens the window between runs; a key opens it here.
            *config_was_open |= action == TitleAction::OpenConfig;
            perform(action, &mut commands, &mut next, &mut exit);
            return;
        }
    }
}

/// Carries out a row's action. Pointer clicks share it with the keys.
pub(super) fn perform(
    action: TitleAction,
    commands: &mut Commands,
    next: &mut NextState<LauncherState>,
    exit: &mut MessageWriter<AppExit>,
) {
    match action {
        TitleAction::Roster(mode) => {
            commands.insert_resource(mode);
            next.set(LauncherState::CharList);
        }
        TitleAction::Open(state) => {
            commands.insert_resource(RosterMode::Play);
            next.set(state);
        }
        TitleAction::OpenConfig => {
            commands.insert_resource(TitleConfigOpen);
        }
        TitleAction::Exit => {
            exit.write(AppExit::Success);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::cues;
    use super::super::super::input::pad_press;
    use super::super::model::TitleRow;
    use super::*;
    use bevy::input::keyboard::Key;
    use bevy::input::ButtonState;

    fn enter(app: &mut App) {
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Enter,
            logical_key: Key::Enter,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }

    fn press(app: &mut App, key_code: KeyCode) {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }

    fn cue_app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<LauncherState>()
            .add_message::<KeyboardInput>()
            .add_message::<LauncherNav>()
            .add_message::<AppExit>()
            .init_resource::<TitleCursor>()
            .insert_resource(LauncherWorkflows::every())
            .add_systems(Update, title_keys_system);
        cues::capture(&mut app);
        app
    }

    #[test]
    fn the_title_menu_cues_cursor_moves_and_confirm() {
        let mut app = cue_app();
        for (key, se_id) in [
            (KeyCode::ArrowDown, 1),
            (KeyCode::ArrowUp, 1),
            (KeyCode::Enter, 2),
        ] {
            press(&mut app, key);
            app.update();
            assert_eq!(cues::played(&mut app), [se_id], "{key:?}");
        }
    }

    #[test]
    fn escape_cues_a_cursor_move_and_lands_on_back() {
        let mut app = cue_app();
        press(&mut app, KeyCode::Escape);
        app.update();
        assert_eq!(cues::played(&mut app), [1]);
        assert_eq!(app.world().resource::<TitleCursor>().row(), TitleRow::Back);
        assert_eq!(pending(&app), None);
    }

    /// The Config window reads the closing Escape first and is already gone
    /// when the menu reads the same press.
    #[test]
    fn the_escape_that_closed_config_does_not_move_the_cursor() {
        let mut app = cue_app();
        app.insert_resource(TitleConfigOpen);
        app.update();
        app.world_mut().remove_resource::<TitleConfigOpen>();
        press(&mut app, KeyCode::Escape);
        app.update();
        assert!(cues::played(&mut app).is_empty());
        assert_eq!(*app.world().resource::<TitleCursor>(), TitleCursor(0));
        press(&mut app, KeyCode::Escape);
        app.update();
        assert_eq!(cues::played(&mut app), [1]);
    }

    #[test]
    fn one_pad_press_is_one_action_on_the_title_menu() {
        let mut app = cue_app();
        pad_press::add_focus_nav(&mut app);
        pad_press::press(&mut app, LauncherNav::Cancel);
        assert_eq!(cues::played(&mut app), [1]);
        assert_eq!(app.world().resource::<TitleCursor>().row(), TitleRow::Back);

        app.world_mut().resource_mut::<TitleCursor>().0 = 0;
        pad_press::press(&mut app, LauncherNav::Confirm);
        assert_eq!(cues::played(&mut app), [2]);
        assert_eq!(pending(&app), Some(LauncherState::CharList));
    }

    fn pending(app: &App) -> Option<LauncherState> {
        match app.world().resource::<NextState<LauncherState>>() {
            NextState::Pending(state) => Some(state.clone()),
            _ => None,
        }
    }

    /// The Enter that dismissed an error box arrives in the frame the menu
    /// opens; only the next Enter opens the roster.
    #[test]
    fn the_enter_that_opened_the_menu_does_not_choose_a_row() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<LauncherState>()
            .add_message::<KeyboardInput>()
            .add_message::<LauncherNav>()
            .add_message::<AppExit>()
            .init_resource::<TitleCursor>()
            .insert_resource(LauncherWorkflows::every())
            .add_systems(Update, title_keys_system);
        app.world_mut().spawn(TitleMenuRoot);
        enter(&mut app);
        app.update();
        assert_eq!(pending(&app), None);
        app.update();
        enter(&mut app);
        app.update();
        assert_eq!(pending(&app), Some(LauncherState::CharList));
    }
}
