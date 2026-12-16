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

/// Entry of the client error table (`ffxi_dat::menu_text::ERROR_MESSAGE_FILE_ID`)
/// that formats the code line, "Error code: FFXI-%04d".
const FFXI_ERROR_CODE_LINE: u16 = 1;

/// Error table entry that holds a code's sentence. This is the recorded
/// number-to-entry layout of the reference table
/// (docs/login-refusal-research-20261202.md); the sentences stay in the DAT.
/// Codes missing here show the code line only.
fn sentence_entry(code: u16) -> Option<u16> {
    Some(match code {
        101 => 3,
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
        let sentence = sentence_entry(self.code.unwrap_or(TIME_OUT_CODE))
            .and_then(entry)
            .map(str::to_owned);
        (heading, sentence)
    }

    /// The screen OK leads to.
    pub(crate) fn route(self) -> LoginErrorReturn {
        match self.path {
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
        entries[1] = "Error code: FFXI-%04d".into();
        entries[3] = "Transmission error with lobby server.\n".into();
        entries[17] = "Same character is already logged in.\nPlease wait a few minutes before trying to reconnect.\n".into();
        entries[22] = "Unable to log on to world server.\nServer currently congested.\n".into();
        entries[55] = "The game's data has been updated.\n".into();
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
        assert_eq!(heading, "Error code: FFXI-3201");
        assert_eq!(
            sentence.as_deref(),
            Some("Same character is already logged in.\nPlease wait a few minutes before trying to reconnect.")
        );
        let (heading, sentence) = notice(RefusalPath::Select, 208).box_text(Some(&table()));
        assert_eq!(heading, "Error code: FFXI-3208");
        assert!(sentence.unwrap().starts_with("Unable to log on to world"));
    }

    #[test]
    fn an_unknown_code_shows_the_code_line_only() {
        let (heading, sentence) = notice(RefusalPath::Login, 250).box_text(Some(&table()));
        assert_eq!(heading, "Error code: FFXI-3250");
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
        assert_eq!(heading, "Error code: FFXI-3101");
        assert_eq!(
            sentence.as_deref(),
            Some("Transmission error with lobby server.")
        );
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
            notice(RefusalPath::Transport, 101).route(),
            LoginErrorReturn::TitleMenu
        );
    }

    /// The installed table holds the sentence for every mapped code.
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
        for (code, start) in [
            (331, "The game's data has been updated."),
            (332, "Could not connect to lobby server."),
            (208, "Unable to log on to world server."),
            (206, "Unable to log on to area server."),
            (305, "Unable to connect to world server."),
            (308, "Could not connect to world server."),
            (201, "Same character is already logged in."),
            (214, "Expansion pack area not registered."),
            (215, "Expansion pack area not installed."),
            (101, "Transmission error with lobby server."),
        ] {
            let (heading, sentence) = notice(RefusalPath::Select, code).box_text(Some(&table));
            assert_eq!(
                heading,
                format!("Error code: FFXI-{}", 3000 + u32::from(code))
            );
            assert!(
                sentence.as_deref().is_some_and(|s| s.starts_with(start)),
                "{code}: {sentence:?}"
            );
        }
    }
}
