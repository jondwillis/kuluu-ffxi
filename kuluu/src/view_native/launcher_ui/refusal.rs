//! The lobby refusal box: the "Error code: FFXI-<n>" line, the sentence the
//! client error table holds for that number, one OK, and where OK leads.
//!
//! The observed boxes are in `docs/lobby-refusal-paired-observations-20261202.json`
//! and the number table in `docs/login-refusal-research-20261202.md`.

use kuluu_session::lobby_client::{lobby_transport_code, LobbyRefusal};

use super::LoginErrorReturn;

/// Where in the flow the lobby failed. The path decides where OK leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RefusalPath {
    /// Sign-in: the reference has no screen to return to and exits; Kuluu
    /// returns to its own login form.
    Login,
    /// The select step after sign-in.
    Select,
    /// The connection to the lobby dropped or timed out after sign-in.
    Transport,
}

/// A lobby failure the reference shows as a numbered box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RefusalNotice {
    pub path: RefusalPath,
    /// The code the box number is built from; `None` shows the time-out
    /// number, as the reference does when no code exists.
    pub code: Option<u16>,
}

/// FFXI-3113, "Protocol time out error.", the reference's number when a wait
/// fails with neither a server code nor a socket error.
const TIME_OUT_CODE: u16 = 113;

/// FFXI-3331, "the game's data has been updated". The reference leaves the lobby after its box,
/// at world entry and in Create Character, where every other code returns to the title menu
/// (docs/pol-stub-handle-research-20261202.md, question 4; static). Kuluu's counterpart of the
/// lobby exit is its login form.
pub(crate) const DATA_UPDATED_CODE: u16 = 331;

/// Entry of the client error table (`ffxi_dat::menu_text::ERROR_MESSAGE_FILE_ID`)
/// that formats the code line, "Error code: FFXI-%04d".
const FFXI_ERROR_CODE_LINE: u16 = 1;

/// The sentence the reference box shows for a refused creation name, codes
/// 313 and 322. Observed on the shared server (pin 4cb22de, game 30261102_0):
/// the box reads "Error code: FFXI-3313" over this line, though the error
/// table entries for those two codes hold other wording.
const NAME_TAKEN_SENTENCE: &str = "That name is taken. Choose a different one.";

/// Error table entry that holds a code's sentence. This is the recorded
/// number-to-entry layout of the reference table
/// (docs/login-refusal-research-20261202.md); the sentences stay in the DAT.
/// Codes missing here show the code line only.
fn sentence_entry(code: u16) -> Option<u16> {
    Some(match code {
        101 => 3,
        110 => 7,
        111 => 8,
        103 => 5,
        113 => 10,
        115 => 12,
        116 => 13,
        201 => 17,
        208 => 22,
        206 => 23,
        214 => 24,
        215 => 25,
        305 => 31,
        308 => 34,
        314 => 40,
        316 => 42,
        317 => 43,
        321 => 47,
        327 => 52,
        331 => 55,
        332 => 56,
        339 => 180,
        _ => return None,
    })
}

impl RefusalNotice {
    /// The notice for a lobby error, or `None` when `err` is neither a
    /// server refusal nor a dropped or timed-out connection.
    pub(crate) fn of_error(path: RefusalPath, err: &anyhow::Error) -> Option<Self> {
        if let Some(refusal) = LobbyRefusal::of(err) {
            return Some(Self {
                path,
                code: Some(refusal.code),
            });
        }
        let code = lobby_transport_code(err)?;
        Some(Self {
            path: match path {
                RefusalPath::Login => RefusalPath::Login,
                RefusalPath::Select | RefusalPath::Transport => RefusalPath::Transport,
            },
            code: Some(code),
        })
    }

    pub(crate) fn ffxi_number(self) -> u32 {
        3000 + u32::from(self.code.unwrap_or(TIME_OUT_CODE))
    }

    /// The code line and the sentence, both read from the client error
    /// table. Without the table the code line is still shown.
    pub(crate) fn box_text(
        self,
        table: Option<&ffxi_dat::MenuTextTable>,
    ) -> (String, Option<String>) {
        let number = self.ffxi_number();
        let entry = |index| {
            table
                .and_then(|table| table.get(index))
                .map(str::trim_end)
                .filter(|text| !text.is_empty())
        };
        let heading = entry(FFXI_ERROR_CODE_LINE)
            .filter(|line| line.contains("%04d"))
            .map(|line| line.replace("%04d", &format!("{number:04}")))
            .unwrap_or_else(|| format!("Error code: FFXI-{number:04}"));
        let sentence = match self.code {
            Some(313 | 322) => Some(NAME_TAKEN_SENTENCE.to_owned()),
            _ => sentence_entry(self.code.unwrap_or(TIME_OUT_CODE))
                .and_then(entry)
                .map(str::to_owned),
        };
        (heading, sentence)
    }

    /// The screen OK leads to.
    pub(crate) fn route(self) -> LoginErrorReturn {
        match self.path {
            RefusalPath::Select if self.code == Some(DATA_UPDATED_CODE) => LoginErrorReturn::Login,
            RefusalPath::Login => LoginErrorReturn::Login,
            RefusalPath::Select | RefusalPath::Transport => LoginErrorReturn::TitleMenu,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> ffxi_dat::MenuTextTable {
        let mut entries = vec![String::new(); 60];
        entries[1] = "code line %04d".into();
        entries[3] = "entry 3\n".into();
        entries[17] = "entry 17 first\nentry 17 second\n".into();
        entries[22] = "entry 22\n".into();
        entries[55] = "entry 55\n".into();
        ffxi_dat::MenuTextTable::from_entries(entries)
    }

    fn notice(path: RefusalPath, code: u16) -> RefusalNotice {
        RefusalNotice {
            path,
            code: Some(code),
        }
    }

    #[test]
    fn a_code_reads_its_line_and_sentence_from_the_table() {
        let (heading, sentence) = notice(RefusalPath::Login, 201).box_text(Some(&table()));
        assert_eq!(heading, "code line 3201");
        assert_eq!(sentence.as_deref(), Some("entry 17 first\nentry 17 second"));
        let (heading, sentence) = notice(RefusalPath::Select, 208).box_text(Some(&table()));
        assert_eq!(heading, "code line 3208");
        assert_eq!(sentence.as_deref(), Some("entry 22"));
    }

    #[test]
    fn a_refused_name_reads_the_observed_taken_sentence() {
        let (heading, sentence) = notice(RefusalPath::Select, 313).box_text(Some(&table()));
        assert_eq!(heading, "code line 3313");
        assert_eq!(
            sentence.as_deref(),
            Some("That name is taken. Choose a different one.")
        );
        let (_, local) = notice(RefusalPath::Select, 322).box_text(None);
        assert_eq!(local, sentence);
    }

    #[test]
    fn an_unknown_code_shows_the_code_line_only() {
        let (heading, sentence) = notice(RefusalPath::Login, 250).box_text(Some(&table()));
        assert_eq!(heading, "code line 3250");
        assert_eq!(sentence, None);
    }

    #[test]
    fn a_missing_table_keeps_the_code_line() {
        let (heading, sentence) = notice(RefusalPath::Login, 201).box_text(None);
        assert_eq!(heading, "Error code: FFXI-3201");
        assert_eq!(sentence, None);
    }

    #[test]
    fn a_dropped_connection_after_the_login_is_3101() {
        let dropped = anyhow::Error::from(std::io::Error::from(std::io::ErrorKind::UnexpectedEof))
            .context("opening lobby");
        let n = RefusalNotice::of_error(RefusalPath::Login, &dropped).unwrap();
        assert_eq!(n.ffxi_number(), 3101);
        assert_eq!(n.path, RefusalPath::Login);
        let (heading, sentence) = n.box_text(Some(&table()));
        assert_eq!(heading, "code line 3101");
        assert_eq!(sentence.as_deref(), Some("entry 3"));
    }

    #[test]
    fn a_drop_at_the_select_step_is_a_transport_notice() {
        let dropped = anyhow::Error::from(std::io::Error::from(std::io::ErrorKind::BrokenPipe));
        let n = RefusalNotice::of_error(RefusalPath::Select, &dropped).unwrap();
        assert_eq!(n.path, RefusalPath::Transport);
        assert_eq!(n.ffxi_number(), 3101);
    }

    #[test]
    fn a_failure_with_no_lobby_cause_has_no_notice() {
        let err = anyhow::anyhow!("char id 9 not present on account");
        assert_eq!(RefusalNotice::of_error(RefusalPath::Select, &err), None);
    }

    #[test]
    fn a_refusal_in_the_error_chain_keeps_the_path() {
        let err = anyhow::Error::from(LobbyRefusal { code: 332 }).context("lobby select");
        let n = RefusalNotice::of_error(RefusalPath::Select, &err).unwrap();
        assert_eq!(n, notice(RefusalPath::Select, 332));
    }

    #[test]
    fn ok_routes_by_path() {
        assert_eq!(
            notice(RefusalPath::Login, 331).route(),
            LoginErrorReturn::Login
        );
        assert_eq!(
            notice(RefusalPath::Select, 208).route(),
            LoginErrorReturn::TitleMenu
        );
        assert_eq!(
            notice(RefusalPath::Select, 331).route(),
            LoginErrorReturn::Login
        );
        assert_eq!(
            notice(RefusalPath::Transport, 101).route(),
            LoginErrorReturn::TitleMenu
        );
    }

    /// The installed table holds a distinct sentence for every mapped code.
    #[test]
    fn the_installed_error_table_has_a_sentence_for_the_observed_codes() {
        let Some(root) = ffxi_dat::archive::open_test_install()
            .filter(|root| ffxi_dat::menu_text::MENU_TEXT_CLIENTS.contains(&root.profile().name()))
        else {
            eprintln!("skipping: the test install is not a qualified build");
            return;
        };
        let table = ffxi_dat::MenuTextTable::open_from_root(
            &root,
            ffxi_dat::menu_text::ERROR_MESSAGE_FILE_ID,
        );
        let mut seen = std::collections::HashMap::new();
        for code in (0..=u16::MAX).filter(|&code| sentence_entry(code).is_some()) {
            let n = notice(RefusalPath::Select, code);
            let (heading, sentence) = n.box_text(Some(&table));
            let number = format!("{:04}", n.ffxi_number());
            assert!(
                heading.contains(&number) && !heading.contains("%04d"),
                "{code}: {heading:?}"
            );
            let sentence = sentence.unwrap_or_else(|| panic!("{code}: no sentence"));
            if let Some(other) = seen.insert(sentence, code) {
                panic!("{code}: same sentence as {other}");
            }
        }
    }
}
