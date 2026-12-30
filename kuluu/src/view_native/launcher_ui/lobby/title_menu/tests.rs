use super::super::input::LobbyKey;
use super::super::RosterMode;
use super::model::{TitleAction, TitleCursor, TitleRow};
use crate::view_native::launcher_ui::composition::LauncherWorkflows;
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
    assert_eq!(
        cursor.apply(LobbyKey::Up, &LauncherWorkflows::every()),
        None
    );
    assert_eq!(cursor.row(), TitleRow::Back);
    cursor.apply(LobbyKey::Down, &LauncherWorkflows::every());
    assert_eq!(cursor.row(), TitleRow::SelectCharacter);
}

#[test]
fn enter_acts_on_the_cursor_row() {
    let mut cursor = TitleCursor::default();
    assert_eq!(
        cursor.apply(LobbyKey::Confirm, &LauncherWorkflows::every()),
        Some(TitleAction::Roster(RosterMode::Play))
    );
    cursor.apply(LobbyKey::Down, &LauncherWorkflows::every());
    assert_eq!(
        cursor.apply(LobbyKey::Confirm, &LauncherWorkflows::every()),
        Some(TitleAction::Open(LauncherState::CharCreate))
    );
    cursor.apply(LobbyKey::Down, &LauncherWorkflows::every());
    assert_eq!(
        cursor.apply(LobbyKey::Confirm, &LauncherWorkflows::every()),
        Some(TitleAction::Roster(RosterMode::Delete))
    );
}

#[test]
fn the_cursor_passes_over_create_character_when_no_plugin_offers_it() {
    let none = LauncherWorkflows::default();
    let mut cursor = TitleCursor::default();
    cursor.apply(LobbyKey::Down, &none);
    assert_eq!(cursor.row(), TitleRow::DeleteCharacter);
    cursor.apply(LobbyKey::Up, &none);
    assert_eq!(cursor.row(), TitleRow::SelectCharacter);
}

#[test]
fn back_exits_the_client() {
    let mut cursor = TitleCursor(TitleRow::ALL.len() - 1);
    assert_eq!(
        cursor.apply(LobbyKey::Confirm, &LauncherWorkflows::every()),
        Some(TitleAction::Exit)
    );
}

/// Escape leaves nothing; it only moves the cursor to Back.
#[test]
fn escape_moves_the_cursor_to_back() {
    let mut cursor = TitleCursor(2);
    assert_eq!(
        cursor.apply(LobbyKey::Cancel, &LauncherWorkflows::every()),
        None
    );
    assert_eq!(cursor.row(), TitleRow::Back);
    assert_eq!(
        cursor.apply(LobbyKey::Cancel, &LauncherWorkflows::every()),
        None
    );
    assert_eq!(cursor.row(), TitleRow::Back);
}

#[test]
fn each_row_shows_its_lobby_help_entry() {
    assert_eq!(TitleRow::SelectCharacter.help().0, 100);
    assert_eq!(TitleRow::CreateCharacter.help().0, 101);
    assert_eq!(TitleRow::DeleteCharacter.help().0, 102);
    assert_eq!(TitleRow::Config.help().0, 244);
    assert_eq!(TitleRow::Back.help().0, 103);
}

mod banners {
    use super::super::banners::{banner_lit, version_text, BANNERS};

    const ALL: u32 = 0x0FFF;

    fn lit(registered: u32, installed: u32) -> Vec<usize> {
        (0..BANNERS.len())
            .filter(|k| banner_lit(*k, registered, installed))
            .collect()
    }

    #[test]
    fn eleven_banners_in_the_reference_order() {
        assert_eq!(BANNERS.len(), 11);
        assert_eq!(BANNERS[0].name, "Rise of the Zilart");
        assert_eq!(BANNERS[10].name, "Seekers of Adoulin");
    }

    #[test]
    fn full_mask_lights_every_banner() {
        assert_eq!(lit(ALL, ALL), (0..11).collect::<Vec<_>>());
    }

    #[test]
    fn treasures_of_aht_urhgan_dims_alone_without_its_bit() {
        let others: Vec<usize> = (0..11).filter(|k| *k != 2).collect();
        assert_eq!(lit(0x0FF7, ALL), others);
    }

    #[test]
    fn missing_zilart_dims_it_and_the_three_it_gates() {
        let others: Vec<usize> = vec![1, 2, 3, 7, 8, 9, 10];
        assert_eq!(lit(0x0FFD, ALL), others);
    }

    #[test]
    fn seekers_and_crystalline_dim_alone() {
        assert_eq!(lit(0x07FF, ALL), (0..10).collect::<Vec<_>>());
        let others: Vec<usize> = (0..11).filter(|k| *k != 4).collect();
        assert_eq!(lit(0x0FDF, ALL), others);
    }

    #[test]
    fn an_uninstalled_expansion_dims_even_when_registered() {
        assert!(!banner_lit(3, ALL, ALL & !0x0010));
        assert!(!banner_lit(4, ALL, ALL & !ZILART));
    }

    const ZILART: u32 = 0x0002;

    #[test]
    fn version_text_follows_the_stamp() {
        assert_eq!(
            version_text("30261102_0").as_deref(),
            Some("ver.30261102_0")
        );
        assert_eq!(version_text(""), None);
    }
}
