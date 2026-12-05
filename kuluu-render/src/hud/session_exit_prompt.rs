//! The Yes | No question for the Log Out and Shut Down root rows. It shows
//! in the shared prompt window while its menu level is on top, and clears
//! as soon as that level leaves the stack (answer, Escape, zone or logout).

use bevy::prelude::*;

use crate::hud::yes_no_prompt::YesNoPrompt;
use crate::input_mode::{InputMode, MenuKind, SessionExit};

/// Opens on No, the second row of the Yes | No pair.
pub const DEFAULT_CURSOR: usize = crate::hud::menu::DROP_CONFIRM_DEFAULT;

/// The question and cursor to show for `mode`, if a session-exit level is on top.
pub fn prompt_for(mode: &InputMode) -> Option<(String, usize)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let level = stack.current()?;
    let MenuKind::SessionExitConfirm { exit } = level.kind else {
        return None;
    };
    Some((exit.question().to_owned(), level.cursor.min(1)))
}

fn is_own_question(text: &str) -> bool {
    [SessionExit::LogOut, SessionExit::ShutDown]
        .iter()
        .any(|exit| exit.question() == text)
}

fn publish_prompt(mode: Option<Res<InputMode>>, mut prompt: ResMut<YesNoPrompt>) {
    match mode.as_deref().and_then(prompt_for) {
        Some(want) => {
            if prompt.0.as_ref() != Some(&want) {
                prompt.0 = Some(want);
            }
        }
        None => {
            if prompt
                .0
                .as_ref()
                .is_some_and(|(text, _)| is_own_question(text))
            {
                prompt.0 = None;
            }
        }
    }
}

/// Publishes the session-exit question to the shared prompt window.
///
/// The menu key owner moves the cursor and decides the answer. This plugin
/// only draws and clears the question.
pub struct SessionExitPromptPlugin;

impl Plugin for SessionExitPromptPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<YesNoPrompt>()
            .add_systems(Update, publish_prompt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_mode::MenuStack;

    fn confirm_mode(exit: SessionExit) -> InputMode {
        let mut stack = MenuStack::default();
        stack.push(MenuKind::SessionExitConfirm { exit });
        stack.current_mut().unwrap().cursor = DEFAULT_CURSOR;
        InputMode::Menu(stack)
    }

    #[test]
    fn each_row_asks_its_own_question_with_the_cursor_on_no() {
        for (exit, text) in [
            (SessionExit::LogOut, "Log out?"),
            (SessionExit::ShutDown, "Shut down?"),
        ] {
            assert_eq!(
                prompt_for(&confirm_mode(exit)),
                Some((text.to_owned(), 1))
            );
        }
    }

    #[test]
    fn prompt_clears_when_the_level_leaves_but_keeps_foreign_questions() {
        let mut app = App::new();
        app.insert_resource(confirm_mode(SessionExit::LogOut))
            .add_plugins(SessionExitPromptPlugin);
        app.update();
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some(("Log out?".to_owned(), 1))
        );
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);

        app.world_mut().resource_mut::<YesNoPrompt>().0 = Some(("Stop tracking?".into(), 0));
        app.update();
        assert!(app.world().resource::<YesNoPrompt>().0.is_some());
    }
}
