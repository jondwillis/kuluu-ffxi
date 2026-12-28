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
            (Stage::Entry, LobbyKey::Confirm) => Some(Step::Submit),
            (Stage::Notice | Stage::Entry, LobbyKey::Cancel) => Some(Step::Close),
            (Stage::Refused(_), LobbyKey::Confirm | LobbyKey::Cancel) => Some(Step::Close),
            _ => None,
        }
    }
}

/// The reference asks no server for a name shorter than this
/// (docs/charts/lobby-rename-required.md).
const NAME_MIN_LETTERS: usize = 3;

/// The box number of a name that is too short, FFXI-3110.
const NAME_TOO_SHORT_CODE: u16 = 110;

/// The refusal codes whose name the reference keeps: 313 and 322, a name
/// that is taken.
const TAKEN_CODES: [u16; 2] = [313, 322];

/// The last name the server refused as taken, and its code, for this visit to
/// character select.
#[derive(Resource, Default)]
pub(super) struct RefusedName(Option<(String, u16)>);

impl RefusedName {
    pub(super) fn record(&mut self, name: &str, code: u16) {
        if TAKEN_CODES.contains(&code) {
            self.0 = Some((name.to_owned(), code));
        }
    }

    pub(super) fn clear(&mut self) {
        self.0 = None;
    }

    /// The box number that refuses `name` here, with nothing sent. The
    /// repeat test is case sensitive.
    pub(super) fn local_code(&self, name: &str) -> Option<u16> {
        if name.chars().count() < NAME_MIN_LETTERS {
            return Some(NAME_TOO_SHORT_CODE);
        }
        self.0
            .as_ref()
            .filter(|(refused, _)| refused == name)
            .map(|&(_, code)| code)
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
    fn a_short_name_is_refused_without_a_send() {
        let refused = RefusedName::default();
        for name in ["", "A", "Ab"] {
            assert_eq!(refused.local_code(name), Some(NAME_TOO_SHORT_CODE));
        }
        assert_eq!(refused.local_code("Abc"), None);
    }

    #[test]
    fn a_taken_name_is_refused_again_without_a_send() {
        let mut refused = RefusedName::default();
        refused.record("Takenname", 314);
        assert_eq!(refused.local_code("Takenname"), None, "314 is not kept");
        refused.record("Takenname", 313);
        assert_eq!(refused.local_code("Takenname"), Some(313));
        assert_eq!(refused.local_code("takenname"), None);
        refused.record("Other", 322);
        assert_eq!(refused.local_code("Takenname"), None, "only the last one");
        refused.clear();
        assert_eq!(refused.local_code("Other"), None);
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
