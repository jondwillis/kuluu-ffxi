use super::*;

/// The race desk list shape: a blank row 0, 30 items, "Quit." on row 31
/// and "Return." on row 32. Row 32 follows bit 31 of the mask.
#[test]
fn a_row_past_bit_31_follows_bit_31() {
    let items: Vec<String> = (1..31).map(|i| format!("Item {i}.")).collect();
    let menu = format!(
        "We hold:\x0b\x07{}\x07Quit.\x07Return.\x00",
        items.join("\x07")
    );
    let strings = strings_with(&[menu.as_bytes()]);
    let (_, options) = choice_text(&strings, 0, &[]);
    let shown = shown_rows(options.clone(), 1 << 5);
    assert!(shown.iter().all(|(id, _)| *id != 5));
    assert_eq!(
        shown[shown.len() - 2..],
        [(31, "Quit.".to_string()), (32, "Return.".to_string())]
    );
    let hidden = shown_rows(options, 1 << 31);
    assert_eq!(hidden.last(), Some(&(30, "Item 30.".to_string())));
}

/// The race desk's held-item list (zone 70, entry 8984) ends with "Quit."
/// on row 31 and "Return." on row 32 (game 30261102_0).
#[test]
fn installed_race_desk_list_shows_its_row_32() {
    let Some(strings) =
        install().and_then(|r| installed_menu(&r, 70, 8984, "We currently hold for you"))
    else {
        return;
    };
    let (_, options) = choice_text(&strings, 8984, &[]);
    let shown = shown_rows(options, 1);
    assert_eq!(
        shown[shown.len() - 2..],
        [(31, "Quit.".to_string()), (32, "Return.".to_string())]
    );
}
