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

/// An outbox line that opens a message marker, then a query: the marker
/// must not keep the answered query on screen. Expansion entry prompts
/// (Seekers event 878) log their system line through an outbox MESSAGE
/// before arming the query, and the reference closes the query at once
/// when the player answers it.
#[test]
fn an_answered_query_closes_after_an_outbox_message() {
    let strings = strings_with(&[b"sys line\x00", b"Start?\x0bYes.\x07No.\x00"]);
    let data = vec![
        OP_MESSAGE,
        0x00,
        0x80,
        OP_QUERY,
        0x01,
        0x80,
        0x02,
        0x80,
        0x00,
        0x80,
        OP_QUERYWAIT,
        OP_END,
    ];
    let block = one_event_block(data, vec![0, 1, 0]);
    let mut r = DialogRunner::start(&block, 1, 0, vec![]).unwrap();
    let DialogStep::Frame(query) = r.advance(None, &strings) else {
        panic!("the query should be the frame");
    };
    assert_eq!(query.choices, ["Yes.", "No."]);
    assert!(r.frame_displayed(), "the query waits on its choice");
    assert_eq!(r.advance(Some(0), &strings), DialogStep::Waiting);
    assert!(!r.frame_displayed(), "the answered query closes the window");
}
