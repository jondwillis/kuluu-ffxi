use super::super::input::LobbyKey;
use super::model::{ConfigCursor, ConfigEvent, ConfigRow, TitleSettings};
use super::LogoutDestination;
use crate::launcher_store::TitleConfig;

#[test]
fn rows_follow_the_reference_order() {
    let labels: Vec<_> = ConfigRow::ALL.iter().map(|row| row.label()).collect();
    assert_eq!(
        labels,
        [
            "Title Music",
            "Title Music and Sound Effects Volume",
            "Logout Destination",
            "Background Aspect Ratio",
            "Gamepad Settings",
            "Display Settings",
        ]
    );
}

#[test]
fn the_cursor_starts_on_title_music_and_stops_at_the_ends() {
    let mut cursor = ConfigCursor::default();
    let mut values = TitleConfig::default();
    assert_eq!(cursor.row(), ConfigRow::TitleMusic);
    cursor.apply(LobbyKey::Up, &mut values);
    assert_eq!(cursor.row(), ConfigRow::TitleMusic);
    for _ in 0..9 {
        cursor.apply(LobbyKey::Down, &mut values);
    }
    assert_eq!(cursor.row(), ConfigRow::Display);
}

#[test]
fn escape_closes_and_enter_changes_nothing() {
    let mut cursor = ConfigCursor::default();
    let mut values = TitleConfig::default();
    assert_eq!(
        cursor.apply(LobbyKey::Cancel, &mut values),
        ConfigEvent::Close
    );
    assert_eq!(
        cursor.apply(LobbyKey::Confirm, &mut values),
        ConfigEvent::None
    );
    assert_eq!(values, TitleConfig::default());
}

#[test]
fn logout_destination_picks_the_screen_after_logout() {
    let mut cursor = ConfigCursor {
        row: 2,
        ..Default::default()
    };
    let mut values = TitleConfig::default();
    assert_eq!(
        TitleSettings(values.clone()).logout_destination(),
        LogoutDestination::TitleScreen
    );
    assert_eq!(
        cursor.apply(LobbyKey::Right, &mut values),
        ConfigEvent::Changed
    );
    assert_eq!(
        TitleSettings(values.clone()).logout_destination(),
        LogoutDestination::SelectCharacter
    );
    assert_eq!(
        cursor.apply(LobbyKey::Right, &mut values),
        ConfigEvent::None
    );
    cursor.apply(LobbyKey::Left, &mut values);
    assert_eq!(values, TitleConfig::default());
}

fn on_row(row: usize) -> ConfigCursor {
    ConfigCursor {
        row,
        ..Default::default()
    }
}

#[test]
fn title_music_is_selected_by_confirm_not_by_the_cursor() {
    let mut values = TitleConfig::default();
    let mut cursor = ConfigCursor::default();
    assert_eq!(cursor.apply(LobbyKey::Left, &mut values), ConfigEvent::None);
    for _ in 0..9 {
        assert_eq!(
            cursor.apply(LobbyKey::Right, &mut values),
            ConfigEvent::None
        );
    }
    assert_eq!((cursor.music, values.music), (7, 0));
    assert_eq!(
        cursor.apply(LobbyKey::Confirm, &mut values),
        ConfigEvent::Changed
    );
    assert_eq!(values.music, 7);
    assert_eq!(
        cursor.apply(LobbyKey::Confirm, &mut values),
        ConfigEvent::None
    );
}

#[test]
fn the_volume_steps_by_one_only_inside_the_slider() {
    let mut values = TitleConfig::default();
    let mut cursor = on_row(1);
    assert_eq!(cursor.apply(LobbyKey::Left, &mut values), ConfigEvent::None);
    cursor.apply(LobbyKey::Confirm, &mut values);
    assert_eq!(
        cursor.apply(LobbyKey::Right, &mut values),
        ConfigEvent::None
    );
    assert_eq!(
        cursor.apply(LobbyKey::Left, &mut values),
        ConfigEvent::Changed
    );
    assert_eq!(values.volume, 99);
    cursor.apply(LobbyKey::Down, &mut values);
    assert_eq!(cursor.row(), ConfigRow::Volume);
    assert_eq!(
        cursor.apply(LobbyKey::Cancel, &mut values),
        ConfigEvent::None
    );
    assert_eq!(
        cursor.apply(LobbyKey::Cancel, &mut values),
        ConfigEvent::Close
    );
}

#[test]
fn the_aspect_slider_steps_only_once_entered() {
    let mut values = TitleConfig::default();
    let mut cursor = on_row(3);
    assert_eq!(cursor.apply(LobbyKey::Left, &mut values), ConfigEvent::None);
    cursor.apply(LobbyKey::Confirm, &mut values);
    assert_eq!(
        cursor.apply(LobbyKey::Left, &mut values),
        ConfigEvent::StepAspect(-1)
    );
    assert_eq!(
        cursor.apply(LobbyKey::Right, &mut values),
        ConfigEvent::StepAspect(1)
    );
    assert_eq!(
        cursor.apply(LobbyKey::Cancel, &mut values),
        ConfigEvent::None
    );
    assert!(!cursor.editing);
}

#[test]
fn the_help_follows_the_highlighted_choice() {
    let mut values = TitleConfig::default();
    assert_eq!(ConfigRow::TitleMusic.help(&values, 0).0, 251);
    assert_eq!(ConfigRow::TitleMusic.help(&values, 3).0, 254);
    assert_eq!(ConfigRow::LogoutDestination.help(&values, 0).0, 246);
    values.logout_to_roster = true;
    assert_eq!(ConfigRow::LogoutDestination.help(&values, 0).0, 247);
    assert_eq!(ConfigRow::Volume.help(&values, 0).0, 245);
    assert_eq!(ConfigRow::AspectRatio.help(&values, 0).0, 248);
}

#[test]
fn the_title_settings_survive_a_store_round_trip() {
    let values = TitleConfig {
        music: 2,
        volume: 58,
        logout_to_roster: true,
    };
    let text = serde_json::to_string(&values).unwrap();
    assert_eq!(serde_json::from_str::<TitleConfig>(&text).unwrap(), values);
}
