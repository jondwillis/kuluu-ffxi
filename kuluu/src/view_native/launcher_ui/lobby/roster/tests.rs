use kuluu_session::lobby_client::CharSlot;

use super::super::input::LobbyKey;
use super::super::text::RosterNames;
use super::model::{character_at, count_lines, list_cursor, InfoBlock, RosterAction, RosterCursor};

fn character(name: &str, roster_index: usize) -> CharSlot {
    CharSlot {
        roster_index,
        name: name.into(),
        world_name: "Nameless".into(),
        race: 1,
        main_job: 3,
        main_job_level: 99,
        zone_id: 248,
        ..CharSlot::default()
    }
}

#[test]
fn the_cursor_starts_on_the_named_or_first_character() {
    let chars = [character("Shadecheck", 0), character("Second", 1)];
    assert_eq!(RosterCursor::initial(&chars, None), RosterCursor(0));
    assert_eq!(
        RosterCursor::initial(&chars, Some("Second")),
        RosterCursor(1)
    );
    assert_eq!(RosterCursor::initial(&[], None), RosterCursor(0));
}

#[test]
fn the_cursor_moves_in_two_columns_of_eight() {
    let mut cursor = RosterCursor(0);
    cursor.apply(LobbyKey::Up);
    assert_eq!(cursor, RosterCursor(7));
    cursor.apply(LobbyKey::Down);
    assert_eq!(cursor, RosterCursor(0));
    cursor.apply(LobbyKey::Right);
    assert_eq!(cursor, RosterCursor(8));
    cursor.apply(LobbyKey::Down);
    assert_eq!(cursor, RosterCursor(9));
    cursor.apply(LobbyKey::Left);
    assert_eq!(cursor, RosterCursor(1));
}

#[test]
fn enter_chooses_and_escape_goes_back() {
    let mut cursor = RosterCursor(3);
    assert_eq!(cursor.apply(LobbyKey::Confirm), Some(RosterAction::Choose));
    assert_eq!(cursor.apply(LobbyKey::Cancel), Some(RosterAction::Back));
    assert_eq!(cursor, RosterCursor(3));
}

#[test]
fn slots_hold_characters_by_roster_index() {
    let chars = [character("Shadecheck", 0), character("Fifth", 4)];
    assert_eq!(character_at(&chars, 4), Some(1));
    assert_eq!(character_at(&chars, 1), None);
    assert_eq!(list_cursor(&chars, 4), 1);
    assert_eq!(list_cursor(&chars, 1), chars.len());
}

#[test]
fn the_info_block_lists_world_race_job_level_and_area() {
    let block = InfoBlock::of(&character("Shadecheck", 0), &RosterNames::default());
    assert_eq!(block.name, "Shadecheck");
    let labels: Vec<_> = block.rows.iter().map(|(label, _)| *label).collect();
    assert_eq!(labels, ["World", "Race", "Job", "Level", "Area"]);
    assert_eq!(block.rows[0].1, "Nameless");
    assert_eq!(block.rows[1].1, "Hume Male");
    assert_eq!(block.rows[3].1, "99");
}

#[test]
fn count_lines_match_the_observed_roster() {
    assert_eq!(
        count_lines(16, 1),
        [
            "No. of content IDs purchased: 16".to_owned(),
            "No. of characters registered: 1".to_owned(),
            "(15 more characters can be made.)".to_owned(),
        ]
    );
}

#[test]
fn the_slot_pointer_hides_while_a_prompt_is_open() {
    use super::view::pointer_shown;
    assert!(pointer_shown(true, false));
    assert!(!pointer_shown(true, true));
    assert!(!pointer_shown(false, false));
}
