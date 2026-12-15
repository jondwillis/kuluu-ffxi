//! Login confirmation state: the prompt, its default answer and the cursor.

use bevy::prelude::*;
use kuluu_session::lobby_client::CharSlot;

use super::super::input::LobbyKey;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Choice {
    Yes,
    No,
}

impl Choice {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Yes => "Yes",
            Self::No => "No",
        }
    }
}

/// A Yes or No prompt. The default answer is data on the prompt: the login
/// prompt opens on Yes, which other lobby prompts need not share.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConfirmPrompt {
    pub text: String,
    /// Left to right.
    pub choices: [Choice; 2],
    pub default_choice: Choice,
}

impl ConfirmPrompt {
    /// The observed reference prompt. The lobby text table has no entry for
    /// it, so the wording is kept here.
    pub(crate) fn login(name: &str) -> Self {
        Self {
            text: format!("Log in with \"{name}\"?"),
            choices: [Choice::Yes, Choice::No],
            default_choice: Choice::Yes,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    LogIn(CharSlot),
    /// Close the prompt and keep the roster cursor on the slot.
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LoginConfirm {
    pub prompt: ConfirmPrompt,
    pub cursor: Choice,
    pub character: CharSlot,
}

impl LoginConfirm {
    pub(crate) fn open(character: CharSlot) -> Self {
        let prompt = ConfirmPrompt::login(&character.name);
        Self {
            cursor: prompt.default_choice,
            prompt,
            character,
        }
    }

    /// Left and Right move between the answers and stop at the ends. Enter
    /// takes the cursor answer; Escape answers No.
    pub(crate) fn apply(&mut self, key: LobbyKey) -> Option<Outcome> {
        let index = self
            .prompt
            .choices
            .iter()
            .position(|c| *c == self.cursor)
            .unwrap_or(0);
        match key {
            LobbyKey::Left => self.cursor = self.prompt.choices[index.saturating_sub(1)],
            LobbyKey::Right => {
                self.cursor = self.prompt.choices[(index + 1).min(self.prompt.choices.len() - 1)]
            }
            LobbyKey::Confirm => return Some(self.answer(self.cursor)),
            LobbyKey::Cancel => return Some(Outcome::Cancel),
            LobbyKey::Up | LobbyKey::Down => {}
        }
        None
    }

    pub(crate) fn answer(&self, choice: Choice) -> Outcome {
        match choice {
            Choice::Yes => Outcome::LogIn(self.character.clone()),
            Choice::No => Outcome::Cancel,
        }
    }
}

/// The open login prompt, if any.
#[derive(Resource, Default, Debug)]
pub(crate) struct LoginConfirmState(pub Option<LoginConfirm>);
