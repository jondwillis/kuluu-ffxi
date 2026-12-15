//! Title menu state: the five rows, the cursor and what each row does.

use bevy::prelude::*;

use super::super::input::LobbyKey;
use super::super::text::entry;
use super::super::RosterMode;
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

    pub(crate) fn action(self) -> TitleAction {
        match self {
            Self::SelectCharacter => TitleAction::Roster(RosterMode::Play),
            Self::CreateCharacter => TitleAction::Open(LauncherState::CharCreate),
            Self::DeleteCharacter => TitleAction::Roster(RosterMode::Delete),
            // Title Config is a later screen of this lobby; until it exists
            // the row stays selectable and does nothing.
            Self::Config => TitleAction::None,
            Self::Back => TitleAction::Exit,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TitleAction {
    /// Open the roster in this mode.
    Roster(RosterMode),
    Open(LauncherState),
    /// Close the client, as Back does in the reference.
    Exit,
    None,
}

/// The title menu cursor. It survives a visit to the roster, so Escape from
/// the roster lands on the row that opened it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TitleCursor(pub usize);

impl TitleCursor {
    pub(crate) fn row(self) -> TitleRow {
        TitleRow::ALL[self.0.min(TitleRow::ALL.len() - 1)]
    }

    /// Applies one key. Up and Down wrap; Enter returns the row's action.
    /// Unverified lead: whether the reference wraps at the ends.
    pub(crate) fn apply(&mut self, key: LobbyKey) -> Option<TitleAction> {
        let count = TitleRow::ALL.len();
        match key {
            LobbyKey::Up => self.0 = (self.0 + count - 1) % count,
            LobbyKey::Down => self.0 = (self.0 + 1) % count,
            LobbyKey::Confirm => return Some(self.row().action()),
            LobbyKey::Left | LobbyKey::Right | LobbyKey::Cancel => {}
        }
        None
    }
}
