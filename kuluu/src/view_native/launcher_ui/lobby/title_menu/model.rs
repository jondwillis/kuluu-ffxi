//! Title menu state: the five rows, the cursor and what each row does.

use bevy::prelude::*;

use super::super::input::LobbyKey;
use super::super::text::entry;
use super::super::RosterMode;
use crate::view_native::launcher_ui::composition::{LauncherWorkflow, LauncherWorkflows};
use crate::view_native::launcher_ui::LauncherState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TitleRow {
    SelectCharacter,
    CreateCharacter,
    DeleteCharacter,
    Config,
    Back,
}

impl TitleRow {
    /// The reference order, top to bottom.
    pub(crate) const ALL: [Self; 5] = [
        Self::SelectCharacter,
        Self::CreateCharacter,
        Self::DeleteCharacter,
        Self::Config,
        Self::Back,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::SelectCharacter => "Select Character",
            Self::CreateCharacter => "Create Character",
            Self::DeleteCharacter => "Delete Character",
            Self::Config => "Config",
            Self::Back => "Back",
        }
    }

    /// The help bar entry while the cursor rests on the row.
    pub(crate) fn help(self) -> (usize, &'static str) {
        match self {
            Self::SelectCharacter => entry::SELECT_CHARACTER_HELP,
            Self::CreateCharacter => entry::CREATE_CHARACTER_HELP,
            Self::DeleteCharacter => entry::DELETE_CHARACTER_HELP,
            Self::Config => entry::CONFIG_HELP,
            Self::Back => entry::BACK_HELP,
        }
    }

    /// Whether this composition has the screen the row opens.
    pub(crate) fn offered(self, workflows: &LauncherWorkflows) -> bool {
        self != Self::CreateCharacter || workflows.offers(LauncherWorkflow::CreateCharacter)
    }

    pub(crate) fn action(self) -> TitleAction {
        match self {
            Self::SelectCharacter => TitleAction::Roster(RosterMode::Play),
            Self::CreateCharacter => TitleAction::Open(LauncherState::CharCreate),
            Self::DeleteCharacter => TitleAction::Roster(RosterMode::Delete),
            Self::Config => TitleAction::OpenConfig,
            Self::Back => TitleAction::Exit,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TitleAction {
    /// Open the roster in this mode.
    Roster(RosterMode),
    Open(LauncherState),
    /// Open the title Config window over the menu.
    OpenConfig,
    /// Close the client, as Back does in the reference.
    Exit,
}

/// The title menu cursor. It survives a visit to the roster, so Escape from
/// the roster lands on the row that opened it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TitleCursor(pub usize);

impl TitleCursor {
    pub(crate) fn row(self) -> TitleRow {
        TitleRow::ALL[self.0.min(TitleRow::ALL.len() - 1)]
    }

    /// Applies one key. Up and Down wrap over the offered rows; Enter returns
    /// the row's action; Escape moves the cursor to Back and leaves nothing.
    pub(super) fn apply(
        &mut self,
        key: LobbyKey,
        workflows: &LauncherWorkflows,
    ) -> Option<TitleAction> {
        let count = TitleRow::ALL.len();
        match key {
            LobbyKey::Up => self.step(count - 1, workflows),
            LobbyKey::Down => self.step(1, workflows),
            LobbyKey::Confirm => return Some(self.row().action()),
            LobbyKey::Cancel => self.0 = count - 1,
            LobbyKey::Left | LobbyKey::Right => {}
        }
        None
    }

    fn step(&mut self, by: usize, workflows: &LauncherWorkflows) {
        loop {
            self.0 = (self.0 + by) % TitleRow::ALL.len();
            if self.row().offered(workflows) {
                return;
            }
        }
    }
}
