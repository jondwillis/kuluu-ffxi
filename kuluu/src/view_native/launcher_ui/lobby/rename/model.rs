//! Rename state: the stage of the open rename and what each key does to it.

use bevy::prelude::*;
use kuluu_session::auth_client::AuthSession;
use kuluu_session::lobby_client::{CharSlot, RenameOutcome};
use tokio::sync::oneshot;

use super::super::input::LobbyKey;
use super::super::login_confirm::Choice;
use crate::view_native::launcher_ui::refusal::DATA_UPDATED_CODE;

pub(super) type RenameReply = (anyhow::Result<RenameOutcome>, AuthSession);

pub(super) enum Stage {
    /// "You need to change this character's name." with OK.
    Notice,
    /// The name field over the roster.
    Entry,
    /// The register question over the entered name, with the cursor's answer.
    Confirm(Choice),
    /// The 0x28 is sent; keys are ignored until it is answered.
    Checking(oneshot::Receiver<RenameReply>),
    /// The server's refusal with OK.
    Refused(String),
}

/// What a key asks the plugin to do.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    OpenEntry,
    /// Ask the question over the entered name, or move its cursor.
    Ask(Choice),
    Submit,
    Close,
}

/// What the server's answer to the 0x28 leads to.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Answer {
    /// The world login for the renamed character, with no roster refetch.
    Login,
    /// The refusal box of this code, then the roster.
    Refusal(u16),
    /// Character select is left.
    LeaveSelect,
}

/// The reference's cursor starts on No
/// (docs/charts/lobby-rename-required.md).
const CONFIRM_DEFAULT: Choice = Choice::No;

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
            (Stage::Entry, LobbyKey::Confirm) => Some(Step::Ask(CONFIRM_DEFAULT)),
            (Stage::Notice | Stage::Entry, LobbyKey::Cancel) => Some(Step::Close),
            (Stage::Confirm(_), LobbyKey::Left) => Some(Step::Ask(Choice::Yes)),
            (Stage::Confirm(_), LobbyKey::Right) => Some(Step::Ask(Choice::No)),
            (Stage::Confirm(cursor), LobbyKey::Confirm) => self.on_answer(*cursor),
            (Stage::Refused(_), LobbyKey::Confirm | LobbyKey::Cancel) => Some(Step::Close),
            _ => None,
        }
    }

    /// Yes submits the name; No reopens the name entry. Nothing answers
    /// outside the question.
    pub(super) fn on_answer(&self, choice: Choice) -> Option<Step> {
        matches!(self.stage, Stage::Confirm(_)).then_some(match choice {
            Choice::Yes => Step::Submit,
            Choice::No => Step::OpenEntry,
        })
    }

    /// Reads the server's answer: no code for an accepted name.
    pub(super) fn answered(&self, refusal: Option<u16>, refused: &mut RefusedName) -> Answer {
        match refusal {
            None => Answer::Login,
            Some(DATA_UPDATED_CODE) => Answer::LeaveSelect,
            Some(code) => {
                refused.record(&self.name, code);
                Answer::Refusal(code)
            }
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
    fn name_entry_asks_the_register_question_with_the_cursor_on_no() {
        let mut open = rename();
        open.stage = Stage::Entry;
        assert_eq!(open.on_key(LobbyKey::Confirm), Some(Step::Ask(Choice::No)));
        assert_eq!(open.on_answer(Choice::Yes), None, "no question yet");

        open.stage = Stage::Confirm(Choice::No);
        assert_eq!(open.on_key(LobbyKey::Confirm), Some(Step::OpenEntry));
        assert_eq!(open.on_key(LobbyKey::Left), Some(Step::Ask(Choice::Yes)));
        assert_eq!(open.on_key(LobbyKey::Right), Some(Step::Ask(Choice::No)));
        assert_eq!(open.on_key(LobbyKey::Cancel), None);

        open.stage = Stage::Confirm(Choice::Yes);
        assert_eq!(open.on_key(LobbyKey::Confirm), Some(Step::Submit));
    }

    #[test]
    fn an_accepted_name_leads_to_the_world_login() {
        let mut refused = RefusedName::default();
        assert_eq!(rename().answered(None, &mut refused), Answer::Login);
    }

    #[test]
    fn a_305_at_the_rename_is_one_box_and_the_name_may_be_sent_again() {
        let mut refused = RefusedName::default();
        let mut open = rename();
        open.name = "Worlddown".into();
        assert_eq!(open.answered(Some(305), &mut refused), Answer::Refusal(305));
        assert_eq!(refused.local_code("Worlddown"), None);
        open.stage = Stage::Refused(String::new());
        assert_eq!(open.on_key(LobbyKey::Confirm), Some(Step::Close));
    }

    #[test]
    fn a_taken_name_is_kept_and_331_leaves_character_select() {
        let mut refused = RefusedName::default();
        let mut open = rename();
        open.name = "Takenname".into();
        assert_eq!(open.answered(Some(313), &mut refused), Answer::Refusal(313));
        assert_eq!(refused.local_code("Takenname"), Some(313));
        assert_eq!(
            open.answered(Some(DATA_UPDATED_CODE), &mut refused),
            Answer::LeaveSelect
        );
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
