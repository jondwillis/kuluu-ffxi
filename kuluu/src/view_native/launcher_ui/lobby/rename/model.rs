//! Rename state: the stage of the open rename and what each key does to it.

use bevy::prelude::*;
use kuluu_session::auth_client::AuthSession;
use kuluu_session::lobby_client::{CharSlot, RenameOutcome};
use tokio::sync::oneshot;

use super::super::input::LobbyKey;

pub(super) type RenameReply = (anyhow::Result<RenameOutcome>, AuthSession);

pub(super) enum Stage {
    /// "You need to change this character's name." with OK.
    Notice,
    /// The name field over the roster.
    Entry,
    /// The 0x28 is sent; keys are ignored until it is answered.
    Checking(oneshot::Receiver<RenameReply>),
    /// The server's refusal with OK.
    Refused(String),
}

/// What a key asks the plugin to do.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    OpenEntry,
    Submit,
    Close,
}

pub(super) struct Rename {
    pub character: CharSlot,
    pub stage: Stage,
    /// The pending name; it dies with this rename.
    pub name: String,
}

impl Rename {
    pub(super) fn new(character: CharSlot) -> Self {
        Self {
            character,
            stage: Stage::Notice,
            name: String::new(),
        }
    }

    pub(super) fn on_key(&self, key: LobbyKey) -> Option<Step> {
        match (&self.stage, key) {
            (Stage::Notice, LobbyKey::Confirm) => Some(Step::OpenEntry),
            (Stage::Entry, LobbyKey::Confirm) if !self.name.is_empty() => Some(Step::Submit),
            (Stage::Notice | Stage::Entry, LobbyKey::Cancel) => Some(Step::Close),
            (Stage::Refused(_), LobbyKey::Confirm | LobbyKey::Cancel) => Some(Step::Close),
            _ => None,
        }
    }
}

/// The open rename, if any.
#[derive(Resource, Default)]
pub(super) struct RenameState(pub Option<Rename>);

#[cfg(test)]
mod tests {
    use super::*;

    fn rename() -> Rename {
        Rename::new(CharSlot {
            char_id: 1,
            name: "Probe".into(),
            rename_required: true,
            ..Default::default()
        })
    }

    #[test]
    fn the_notice_opens_the_name_entry_and_escape_returns_to_the_roster() {
        let mut open = rename();
        assert_eq!(open.on_key(LobbyKey::Confirm), Some(Step::OpenEntry));
        assert_eq!(open.on_key(LobbyKey::Cancel), Some(Step::Close));
        open.stage = Stage::Entry;
        assert_eq!(open.on_key(LobbyKey::Cancel), Some(Step::Close));
    }

    #[test]
    fn an_empty_name_is_not_sent() {
        let mut open = rename();
        open.stage = Stage::Entry;
        assert_eq!(open.on_key(LobbyKey::Confirm), None);
        open.name = "Newname".into();
        assert_eq!(open.on_key(LobbyKey::Confirm), Some(Step::Submit));
    }

    #[test]
    fn no_key_acts_while_the_server_is_asked() {
        let mut open = rename();
        let (_tx, rx) = oneshot::channel();
        open.stage = Stage::Checking(rx);
        assert_eq!(open.on_key(LobbyKey::Cancel), None);
        assert_eq!(open.on_key(LobbyKey::Confirm), None);
    }

    #[test]
    fn ok_on_a_refusal_returns_to_the_roster() {
        let mut open = rename();
        open.stage = Stage::Refused("That name is taken.".into());
        assert_eq!(open.on_key(LobbyKey::Confirm), Some(Step::Close));
    }
}
