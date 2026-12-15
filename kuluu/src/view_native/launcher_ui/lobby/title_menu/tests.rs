use super::super::input::LobbyKey;
use super::super::RosterMode;
use super::model::{TitleAction, TitleCursor, TitleRow};
use crate::view_native::launcher_ui::LauncherState;

#[test]
fn rows_follow_the_reference_order() {
    let labels: Vec<_> = TitleRow::ALL.iter().map(|row| row.label()).collect();
    assert_eq!(
        labels,
        [
            "Select Character",
            "Create Character",
            "Delete Character",
            "Config",
            "Back"
        ]
    );
}

#[test]
fn the_cursor_starts_on_select_character_and_wraps() {
    let mut cursor = TitleCursor::default();
    assert_eq!(cursor.row(), TitleRow::SelectCharacter);
    assert_eq!(cursor.apply(LobbyKey::Up), None);
    assert_eq!(cursor.row(), TitleRow::Back);
    cursor.apply(LobbyKey::Down);
    assert_eq!(cursor.row(), TitleRow::SelectCharacter);
}

#[test]
fn enter_acts_on_the_cursor_row() {
    let mut cursor = TitleCursor::default();
    assert_eq!(
        cursor.apply(LobbyKey::Confirm),
        Some(TitleAction::Roster(RosterMode::Play))
    );
    cursor.apply(LobbyKey::Down);
    assert_eq!(
        cursor.apply(LobbyKey::Confirm),
        Some(TitleAction::Open(LauncherState::CharCreate))
    );
    cursor.apply(LobbyKey::Down);
    assert_eq!(
        cursor.apply(LobbyKey::Confirm),
        Some(TitleAction::Roster(RosterMode::Delete))
    );
}

#[test]
fn back_exits_the_client() {
    let mut cursor = TitleCursor(TitleRow::ALL.len() - 1);
    assert_eq!(cursor.apply(LobbyKey::Confirm), Some(TitleAction::Exit));
}

/// Escape does nothing on the title menu; only Back leaves it.
#[test]
fn escape_keeps_the_title_menu() {
    let mut cursor = TitleCursor(2);
    assert_eq!(cursor.apply(LobbyKey::Cancel), None);
    assert_eq!(cursor, TitleCursor(2));
}

#[test]
fn each_row_shows_its_lobby_help_entry() {
    assert_eq!(TitleRow::SelectCharacter.help().0, 100);
    assert_eq!(TitleRow::CreateCharacter.help().0, 101);
    assert_eq!(TitleRow::DeleteCharacter.help().0, 102);
    assert_eq!(TitleRow::Config.help().0, 244);
    assert_eq!(TitleRow::Back.help().0, 103);
}
