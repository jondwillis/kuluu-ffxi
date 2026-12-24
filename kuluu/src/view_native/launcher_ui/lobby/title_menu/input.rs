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
use crate::view_native::launcher_ui::LauncherState;

pub(super) fn title_keys_system(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    mut cursor: ResMut<TitleCursor>,
    mut commands: Commands,
    mut next: ResMut<NextState<LauncherState>>,
    mut exit: MessageWriter<AppExit>,
    config: Option<Res<TitleConfigOpen>>,
    prompt: Option<Res<super::super::LobbyPromptOpen>>,
    entered: Query<(), Added<TitleMenuRoot>>,
    mut cues: LobbyCues,
) {
    let pressed = input::read(&mut keys, &mut pad);
    // On the menu's first frame the reader still holds the press that opened
    // it, such as the OK of a refused select; acting on it would choose the
    // focused row at once.
    if config.is_some() || prompt.is_some_and(|prompt| prompt.0) || !entered.is_empty() {
        return;
    }
    for key in pressed {
        let action = cursor.apply(key);
        match key {
            LobbyKey::Up | LobbyKey::Down => cues.play(Cue::Move),
            LobbyKey::Confirm => cues.play(Cue::Confirm),
            LobbyKey::Left | LobbyKey::Right | LobbyKey::Cancel => {}
        }
        if let Some(action) = action {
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
