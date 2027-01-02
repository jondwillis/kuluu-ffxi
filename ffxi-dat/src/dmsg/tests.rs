use super::*;

/// Build a synthetic DialogTable from per-entry (already-plain) text bytes.
pub(crate) fn synth(entries: &[&[u8]]) -> Vec<u8> {
    let count = entries.len();
    let table_size = 4 * count;
    let mut offsets = Vec::with_capacity(count);
    let mut running = table_size as u32; // first entry begins after the table
    for e in entries {
        offsets.push(running);
        running += e.len() as u32;
    }
    let data_len = table_size as u32 + entries.iter().map(|e| e.len() as u32).sum::<u32>();

    let mut buf = Vec::new();
    buf.extend_from_slice(&(MAGIC_BASE + data_len).to_le_bytes());
    for off in &offsets {
        buf.extend_from_slice(&(off ^ OFFSET_XOR).to_le_bytes());
    }
    for e in entries {
        buf.extend(e.iter().map(|b| b ^ TEXT_XOR));
    }
    buf
}

/// A blank dialog line is two ideographic spaces. Codes the standard
/// leaves unassigned, and a lead byte at the end, keep the replacement.
#[test]
fn game_symbols_and_the_log_mode_decode() {
    assert_eq!(
        decode_dialog_text(&[0x87, 0xB2, b'A', 0x87, 0xB3]),
        "\u{201C}A\u{201D}"
    );
    assert_eq!(
        decode_dialog_text(&[0xEF, 0x1F, b'/', 0xEF, 0x26, 0xEF, 0x27]),
        "\u{E000}/\u{E007}\u{FFFD}"
    );
    let entry = decode_dialog_entry(&[CC_LOG_MODE, 0x8D, 0xEF, 0x1F, b'1']);
    assert_eq!(
        (entry.text, entry.log_mode),
        ("\u{E000}1".to_string(), Some(0x8D))
    );
    assert_eq!(decode_dialog_entry(b"plain").log_mode, None);
    assert_eq!(
        decode_dialog_text(&[0xEF, 0x20, CC_AUTO, AUTO_PADDED_NUM, 0x01, b' ']),
        "\u{E001}{PaddedNum:1} "
    );
    // Zone 267 entry 8808 holds the four-digit code.
    assert_eq!(
        decode_dialog_text(b"\x7F\x98\x02 \x7F\x99\x00 \x7F\x9A\x01"),
        "{PaddedNum3:2} {PaddedNum4:0} {PaddedNum5:1}"
    );
}

/// A log-mode operand in the double-byte lead range (here 0x92) is consumed
/// with its code. It adds no text and never pairs with the byte after it.
/// Nyzul Isle's floor objective line starts this way.
#[test]
fn a_log_mode_operand_in_the_lead_byte_range_adds_no_text() {
    let mut bytes = vec![CC_LOG_MODE, 0x92];
    bytes.extend_from_slice(b"Floor ");
    bytes.extend_from_slice(&[CC_NUM, 0x00]);
    bytes.extend_from_slice(b" objective");
    let entry = decode_dialog_entry(&bytes);
    assert_eq!(
        (entry.text.as_str(), entry.log_mode),
        ("Floor {Num:0} objective", Some(0x92))
    );
}

#[test]
fn standard_double_byte_characters_decode() {
    assert_eq!(
        decode_dialog_text(&[0x81, 0x40, 0x81, 0x40]),
        "\u{3000}\u{3000}"
    );
    assert_eq!(
        decode_dialog_text(&[b'K', b'u', 0x81, 0x60, 0x81, 0x9a, 0x82, 0x4f]),
        "Ku\u{FF5E}\u{2605}\u{FF10}"
    );
    assert_eq!(decode_dialog_text(&[0xef, 0x27, b'a']), "\u{FFFD}a");
    assert_eq!(decode_dialog_text(&[b'a', 0x81]), "a\u{FFFD}");
}

#[test]
fn parses_ascii_entries_and_newline() {
    let dat = StringDat::parse(&synth(&[b"Hello", b"Bye\x07!"])).expect("parse");
    assert_eq!(dat.len(), 2);
    assert_eq!(dat.text(0).as_deref(), Some("Hello"));
    assert_eq!(dat.text(1).as_deref(), Some("Bye\n!"));
    assert_eq!(dat.text(2), None);
}

#[test]
fn decodes_placeholder_control_codes() {
    // "Hi " + PlayerName + ", " + Num(5)
    let entry = [b'H', b'i', b' ', 0x08, b',', b' ', 0x0a, 5];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("Hi {PlayerName}, {Num:5}"));
}

/// The event-503 narration lines open with `set_x(80)` + NUL + `set_y(340)`:
/// the position bytes must not leak as "PT" before the text, and the NUL
/// between them does not stop decoding (the text lives in the second
/// NUL-separated sub-string).
#[test]
fn narration_position_prefix_decodes_clean() {
    let entry = [
        CC_SET_X, 0x50, 0x00, CC_SET_Y, 0x54, 0x01, b'T', b'h', b'e', CC_NEWLINE, b'n', b'o', b'r',
        b't', b'h', CC_AUTO, 0x34, 9, CC_AUTO, 0x31, 0x00, CC_NEWLINE,
    ];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert_eq!(
        dat.text(0).as_deref(),
        Some("The\nnorth{Auto:52}{Auto:49}\n")
    );
}

/// The `0x02`/`0x03` operands are signed: a negative value is a percent
/// position, read like the 0x67 operands.
#[test]
fn placement_codes_are_signed() {
    let dat = StringDat::parse(&synth(&[&[
        CC_SET_X, 0xCE, 0xFF, CC_SET_Y, 0xAB, 0xFF, b'A',
    ]]))
    .expect("parse");
    let placement = dat.placement(0).expect("placed");
    assert_eq!((i32::from(placement.x), i32::from(placement.y)), (-50, -85));
}

/// `02 x x` stores X and `03 y y` places the line at X,Y; the operands
/// are little-endian words. The Windurst narration's `set_x(135)`
/// `set_y(180)` and an entry with no `0x03` show both cases.
#[test]
fn placement_codes_carry_their_position() {
    let dat = StringDat::parse(&synth(&[
        &[CC_SET_X, 0x50, 0x00, CC_SET_Y, 0x54, 0x01, b'T', b'h', b'e'],
        &[CC_SET_X, 0x87, 0x00, CC_SET_Y, 0xB4, 0x00, b'A'],
        &[CC_SET_Y, 0x50, 0x00, b'A'],
        b"No placement",
        &[CC_SET_X, 0x50, 0x00, b'X', b' ', b'o', b'n', b'l', b'y'],
    ]))
    .expect("parse");
    assert_eq!(dat.placement(0), Some(TextPlacement { x: 80, y: 340 }));
    assert_eq!(dat.placement(1), Some(TextPlacement { x: 135, y: 180 }));
    assert_eq!(dat.placement(2), Some(TextPlacement { x: 0, y: 80 }));
    assert_eq!(dat.placement(3), None);
    assert_eq!(dat.placement(4), None);
    assert_eq!(dat.text(4).as_deref(), Some("X only"));
    assert_eq!(dat.placement(5), None);
}

/// The continue-prompt codes: the prompt that ends the displayed text
/// governs the wait (research/cexi-docs/dialog/format.md).
#[test]
fn prompt_codes_govern_the_wait() {
    // Retail-standard manual prompt (zone-235 NPC lines end `7f 31 00 07`).
    let dat =
        StringDat::parse(&synth(&[b"Hey, Gwill!\x07Is it true?\x7f\x31\x00\x07"])).expect("parse");
    assert_eq!(dat.prompt(0), Some(DialogPrompt::Manual));

    // Auto prompt with its seconds parameter (the Bastok narration ends
    // `7f 34 05 00 07` / `7f 34 07 00 07` in zone 235).
    let dat = StringDat::parse(&synth(&[
        b"In the Gustaberg Mountains\x7f\x34\x05\x00\x07",
        b"But a newborn nation\x7f\x34\x07\x00\x07",
        b"A 7F 35 line\x7f\x35\x03\x00\x07",
        b"A 7F 36 line\x7f\x36\x02\x00\x07",
    ]))
    .expect("parse");
    assert_eq!(dat.prompt(0), Some(DialogPrompt::Auto { seconds: 5 }));
    assert_eq!(dat.prompt(1), Some(DialogPrompt::Auto { seconds: 7 }));
    assert_eq!(dat.prompt(2), Some(DialogPrompt::Auto { seconds: 3 }));
    assert_eq!(dat.prompt(3), Some(DialogPrompt::Auto { seconds: 2 }));
}

fn segments_of(entry: &[u8]) -> Vec<(String, SegmentWait, bool)> {
    let dat = StringDat::parse(&synth(&[entry])).expect("parse");
    dat.prompt_segments(0)
        .expect("segments")
        .into_iter()
        .map(|s| (s.text, s.wait, s.clear_after))
        .collect()
}

/// One entry per prompt code: the wait, the confirm rule and the clear flag.
#[test]
fn each_prompt_code_sets_its_wait() {
    let one = |entry: &[u8]| segments_of(entry)[0].clone();
    let text = |wait, clear| ("Hi".to_string(), wait, clear);
    assert_eq!(one(b"Hi\x7f\x31\x00"), text(SegmentWait::Confirm, false));
    assert_eq!(one(b"Hi\x7f\x37\x00"), text(SegmentWait::Confirm, false));
    assert_eq!(one(b"Hi\x7f\x33\x07\x00"), text(SegmentWait::Confirm, true));
    assert_eq!(one(b"Hi\x7f\x32\x00"), text(SegmentWait::Ticks(0), true));
    assert_eq!(
        one(b"Hi\x7f\x34\x02\x00"),
        text(SegmentWait::Ticks(120), false)
    );
    assert_eq!(
        one(b"Hi\x7f\x36\x03\x00"),
        text(SegmentWait::Ticks(180), false)
    );
    assert_eq!(
        one(b"Hi\x7f\x35\x04\x00"),
        text(SegmentWait::TicksOrConfirm(240), false)
    );
    // 7F 38 holds raw sixtieths: `C8 00` is 200, `94 02` is 660.
    assert_eq!(
        one(b"Hi\x7f\x38\xc8\x00\x00"),
        text(SegmentWait::Ticks(200), false)
    );
    assert_eq!(
        one(b"Hi\x7f\x38\x94\x02\x00"),
        text(SegmentWait::Ticks(660), false)
    );
    // No prompt code: zero ticks, a confirm is accepted.
    assert_eq!(one(b"Hi\x00"), text(SegmentWait::TicksOrConfirm(0), false));
}

/// A bare `7F 31` after a timed code is an empty remainder: the message
/// ends with the timer. `7F 34 00` consumes its NUL operand first.
#[test]
fn a_bare_confirm_after_a_timed_code_is_ignored() {
    assert_eq!(
        segments_of(b"Incoming ship!\x7f\x34\x01\x7f\x31\x00"),
        [("Incoming ship!".to_string(), SegmentWait::Ticks(60), false)]
    );
    assert_eq!(
        segments_of(b"Ah-choo!\x7f\x34\x00\x7f\x31\x00"),
        [("Ah-choo!".to_string(), SegmentWait::Ticks(0), false)]
    );
    // A lone confirm code keeps its (empty) first segment.
    assert_eq!(
        segments_of(b"\x7f\x31\x00"),
        [(String::new(), SegmentWait::Confirm, false)]
    );
}

/// `A 7F 36 02 07 B 7F 31` shows A, waits two seconds, then adds B.
#[test]
fn a_mid_entry_timed_code_splits_the_entry() {
    let segments = segments_of(b"A\x7f\x36\x02\x07B\x7f\x31\x00");
    assert_eq!(
        segments,
        [
            ("A".to_string(), SegmentWait::Ticks(120), false),
            ("\nB".to_string(), SegmentWait::Confirm, false)
        ]
    );
    assert_eq!(
        StringDat::parse(&synth(&[b"A\x7f\x36\x02\x07B\x7f\x31\x00"]))
            .unwrap()
            .prompt(0),
        Some(DialogPrompt::Auto { seconds: 2 })
    );
}

/// Zone-235 entry 8756 is `Right, Uka? 7f 36 02 | Uka? 7f 36 02 | Leaping
/// lizards, where could she have run off to?`. The first prompt is the
/// timed code; the text after the last code is a segment that waits no time.
#[test]
fn text_after_the_last_prompt_waits_no_time() {
    let entry = b"Right, Uka?\x7f\x36\x02\x07Uka?\x7f\x36\x02\x07Leaping lizards?\x00\x07";
    let dat = StringDat::parse(&synth(&[entry])).expect("parse");
    assert_eq!(dat.prompt(0), Some(DialogPrompt::Auto { seconds: 2 }));
    let waits: Vec<_> = dat
        .prompt_segments(0)
        .expect("segments")
        .into_iter()
        .map(|s| s.wait)
        .collect();
    assert_eq!(
        waits,
        [
            SegmentWait::Ticks(120),
            SegmentWait::Ticks(120),
            SegmentWait::TicksOrConfirm(0)
        ]
    );

    // No prompt code at all: the line does not hold for input.
    let dat = StringDat::parse(&synth(&[b"Just a line\x00\x07"])).expect("parse");
    assert_eq!(dat.prompt(0), Some(DialogPrompt::Unprompted));
    assert_eq!(DialogPrompt::Unprompted.auto_seconds(), Some(0));

    // The position prefix and its parameter NUL must not confuse the walk:
    // set_x(80) is `02 50 00`, and the auto prompt after the text governs.
    let entry = [
        CC_SET_X, 0x50, 0x00, CC_SET_Y, 0x54, 0x01, b'T', b'h', b'e', CC_AUTO, 0x34, 9, 0x00,
        CC_NEWLINE,
    ];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert_eq!(dat.prompt(0), Some(DialogPrompt::Auto { seconds: 9 }));

    // Out of range: None.
    assert_eq!(dat.prompt(1), None);
}

/// Mog Cowboy zone 100 entry 8328 reads `7F 92 00 [brand/brands], pardner.`
/// then `7F 31`. The plural operand is 0; it is not the end of the text, so
/// the manual prompt after it governs and the frame waits for a key press.
#[test]
fn a_zero_operand_after_a_plural_marker_does_not_hide_the_prompt() {
    let entry = [
        b'b',
        b'o',
        b'v',
        b'i',
        b'n',
        b'e',
        b' ',
        CC_AUTO,
        AUTO_PLURAL,
        0x00,
        b'[',
        b'a',
        b'/',
        b'b',
        b']',
        b'.',
        CC_AUTO,
        0x31,
        0x00,
    ];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert_eq!(dat.prompt(0), Some(DialogPrompt::Manual));
}

/// Decodes the real zone-230 event-503 narration line to clean text — no
/// "PT" position-byte leak. Self-skips without game files; located by
/// content in a window around the observed index, which drifts with client
/// patch level.
#[test]
fn real_zone230_event503_narration_line_decodes_clean() {
    let Some(root) = crate::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    const NARRATION_LINE_PIN: usize = 7668;
    let file_id = crate::zone_dat::string_dat_file_id(ZONE230_ID);
    let loc = root.resolve(file_id).expect("string DAT resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("string DAT readable");
    let dat = StringDat::parse(&bytes).expect("zone 230 dialog table parses");
    let pin = NARRATION_LINE_PIN;
    let lo = pin.saturating_sub(256);
    let hi = pin + 512;
    let text = (lo..hi.min(dat.len()))
        .filter_map(|i| dat.text(i))
        .find(|t| t.contains("fortress city of San d'Oria"));
    let Some(text) = text else {
        panic!(
            "no 'fortress city of San d'Oria' entry in {lo}..{hi} of a {}-entry table; \n                 install patch skew beyond the window (pin {pin} holds {:?})",
            dat.len(),
            dat.text(pin)
        );
    };
    assert!(
        text.starts_with("The fortress city"),
        "position bytes leaked into the narration line: {text:?}"
    );
    let index = (lo..hi.min(dat.len()))
        .find(|&i| {
            dat.text(i)
                .is_some_and(|t| t.contains("fortress city of San d'Oria"))
        })
        .expect("found above");
    assert_eq!(dat.placement(index), Some(TextPlacement { x: 80, y: 340 }));
}

/// "You obtain {Num:1} {Item:0}!" — the parameterized shape that tells the entry apart
/// from the parameterless lines it shares a block with.
#[test]
fn param_slots_reports_the_num_bank_an_entry_reads() {
    let obtain = [b'x', CC_NUM, 1, b' ', CC_ITEM, 0, b'!'];
    let dat = StringDat::parse(&synth(&[&obtain])).expect("parse");
    assert_eq!(dat.param_slots(0), Some(0b11));

    let key_item = StringDat::parse(&synth(&[&[CC_KEY_ITEM, 2]])).expect("parse");
    assert_eq!(key_item.param_slots(0), Some(0b100));
    let choice = StringDat::parse(&synth(&[&[CC_CHOICE, 3]])).expect("parse");
    assert_eq!(choice.param_slots(0), Some(0b1000));

    assert_eq!(dat.param_slots(1), None, "out of range");
}

/// The Mog Locker lease line: calendar fields of parameter 0 count as a
/// slot the line reads, and render as markers the Auto stripper keeps.
#[test]
fn date_fields_read_their_timestamp_parameter() {
    let entry = [
        b'u', CC_AUTO, 0xA0, 0, b'/', CC_AUTO, 0xA1, 0, b'/', CC_AUTO, 0xA2, 0, b' ', CC_AUTO,
        0xA3, 0, b':', CC_AUTO, 0xA9, 0, b':', CC_AUTO, 0xAA, 0, b'.', CC_AUTO, 0x31, 0,
    ];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert_eq!(
        dat.text(0).as_deref(),
        Some(
            "u{DateYear:0}/{DateMonth:0}/{DateDay:0} {DateHour:0}:{DateMinute:0}:\
             {DateSecond:0}.{Auto:49}"
        )
    );
    assert_eq!(dat.param_slots(0), Some(1));
}

/// Zone 280 entry 7592 is `GIL:` then `7F B4`; prompt codes read nothing.
#[test]
fn unmodelled_codes_exclude_prompts() {
    let gil = [b'G', b'I', b'L', b':', CC_AUTO, 0xB4, 0x00];
    let unmodelled = [b'x', CC_AUTO, 0x9C, 0x00];
    let prompted = [b'H', b'i', CC_AUTO, 0x31, CC_AUTO, 0x34, 9];
    let dat = StringDat::parse(&synth(&[&gil, &prompted, &unmodelled])).expect("parse");
    assert!(!dat.has_unmodelled_code(0), "7F B4 is modelled");
    assert!(!dat.has_unmodelled_code(1));
    assert!(dat.has_unmodelled_code(2));
    assert!(!dat.has_unmodelled_code(3), "out of range");
}

/// `7F B4 <n>` is the gil amount of parameter `n`, so the entry reads
/// that slot.
#[test]
fn gil_code_reads_its_parameter_slot() {
    let gil = [b'G', b'I', b'L', b':', CC_AUTO, 0xB4, 0x00];
    let dat = StringDat::parse(&synth(&[&gil])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("GIL:{Gil:0}"));
    assert_eq!(dat.param_slots(0), Some(1));
}

/// `7F 95`/`7F 96` read the event array E and `7F 97` reads the battle
/// array B; each consumes its parameter byte and records the slot.
#[test]
fn hex_and_binary_codes_emit_their_markers() {
    let entry = [
        CC_AUTO,
        AUTO_HEX_E,
        0x00,
        b' ',
        CC_AUTO,
        AUTO_BINARY_E,
        0x01,
        b' ',
        CC_AUTO,
        AUTO_HEX_B,
        0x02,
    ];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert_eq!(
        dat.text(0).as_deref(),
        Some("{HexE:0} {BinaryE:1} {HexB:2}")
    );
    assert_eq!(dat.param_slots(0), Some(0b111));
}

/// `7F 80 <mode>` selects the case mode of the next substitution; modes
/// 1..4 have markers and any other mode copies through unchanged.
#[test]
fn case_modes_emit_their_markers() {
    let cases: [(&[u8], Option<&str>); 5] = [
        (&[0x01], Some("{Capitalize}")),
        (&[0x02], Some("{CaseUpper}")),
        (&[0x03], Some("{CaseLower}")),
        (&[0x04], Some("{CaseAlternating}")),
        (&[0x00], None),
    ];
    let entries: Vec<Vec<u8>> = cases
        .iter()
        .map(|(mode, _)| {
            let mut e = vec![b'x', CC_AUTO, AUTO_CAPITALIZE];
            e.extend_from_slice(mode);
            e.push(b'y');
            e
        })
        .collect();
    let refs: Vec<&[u8]> = entries.iter().map(Vec::as_slice).collect();
    let dat = StringDat::parse(&synth(&refs)).expect("parse");
    for (i, (_, want)) in cases.iter().enumerate() {
        let want = match want {
            Some(m) => format!("x{m}y"),
            None => "xy".to_string(),
        };
        assert_eq!(dat.text(i).as_deref(), Some(want.as_str()), "case {i}");
    }
}

/// The operand 7 must not start a new row, and the parameter counts as read.
#[test]
fn a_spell_name_code_reads_its_parameter() {
    let mut entry = b"Learned ".to_vec();
    entry.extend([CC_SPELL_NAME, 7, b'!', CC_AUTO, 0x31, 0]);
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert_eq!(dat.param_slots(0), Some(1 << 7));
    assert!(dat.text(0).unwrap().starts_with("Learned {SpellName:7}!"));
    assert_eq!(dat.prompt_segments(0).unwrap().len(), 1);
}

/// The operand is a member number, not a message parameter.
#[test]
fn a_member_number_code_reads_no_parameter() {
    let entry = [b'(', CC_MEMBER_NUMBER, 3, b')', CC_AUTO, 0x31, 0];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert!(dat.text(0).unwrap().starts_with("({NumberedMemberName:3})"));
    assert_eq!(dat.param_slots(0), Some(0));
    assert_eq!(dat.prompt_segments(0).unwrap().len(), 1);
}

#[test]
fn param_slots_ignores_markers_that_do_not_read_the_num_bank() {
    let entry = [
        CC_AUTO,
        0x31,
        CC_SET_COLOR,
        1,
        CC_CHOCOBO_NAME,
        2,
        CC_PLAYER_NAME,
    ];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert_eq!(dat.param_slots(0), Some(0));
}

/// Upper Jeuno 244 #13806 is `Or maybe not!` then `0E 1E 7F 31 00 07`.
/// The cue consumes the 0x1E byte, so 0x1E does not read as `SetColor`
/// and swallow the 0x7F; the `7F 31` stays a manual prompt and adds no
/// stray `1` to the text.
#[test]
fn message_cue_consumes_its_parameter_byte() {
    let mut entry = b"Or maybe not!".to_vec();
    entry.extend([
        CC_MESSAGE_CUE,
        CC_SET_COLOR,
        CC_AUTO,
        0x31,
        0x00,
        CC_NEWLINE,
    ]);
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    let text = dat.text(0).expect("entry");
    assert_eq!(
        text,
        format!("Or maybe not!{{{MARKER_MESSAGE_CUE}:{CC_SET_COLOR}}}{{{MARKER_AUTO}:49}}\n")
    );
    assert!(!text.contains(SET_COLOR_MARKER_PREFIX));
    assert_eq!(dat.param_slots(0), Some(0));
    assert_eq!(dat.prompt(0), Some(DialogPrompt::Manual));

    let mut entry = vec![CC_MESSAGE_CUE, CC_SET_COLOR];
    entry.extend(b"text");
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert_eq!(
        dat.text(0).as_deref(),
        Some(format!("{{{MARKER_MESSAGE_CUE}:{CC_SET_COLOR}}}text").as_str())
    );
}

/// The Trove tier lines (Horlais 7989-7999) carry `1F 79 0E 00`: the cue's
/// parameter is 0. Without the cue marker the text is what the decoder
/// gave when it dropped `0E` and the non-printing `00`.
#[test]
fn message_cue_zero_keeps_the_visible_text() {
    let entry = [
        CC_LOG_MODE,
        0x79,
        CC_MESSAGE_CUE,
        0x00,
        b'Y',
        b'o',
        b'u',
        b' ',
        b'h',
        b'e',
        b'a',
        b'r',
        CC_AUTO,
        0x31,
    ];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    let text = dat.text(0).expect("entry");
    let cue = format!("{{{MARKER_MESSAGE_CUE}:0}}");
    assert_eq!(text, format!("{cue}You hear{{{MARKER_AUTO}:49}}"));
    assert_eq!(text.replace(&cue, ""), "You hear{Auto:49}");
    assert_eq!(dat.log_mode(0), Some(0x79));
    assert_eq!(dat.prompt(0), Some(DialogPrompt::Manual));
}

/// The cue is not visible text: its parameter is not a newline in a menu
/// row, and a cue before the prompt does not count as displayed text.
#[test]
fn menu_splits_after_a_parameter_equal_to_the_selection_code() {
    let entry = [
        b'A',
        CC_NUM,
        CC_SELECTION,
        b'?',
        CC_NEWLINE,
        CC_SELECTION,
        b'Y',
        CC_NEWLINE,
        b'N',
    ];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    let (prompt, options) = dat.menu(0).expect("menu");
    assert_eq!(prompt, format!("A{{{MARKER_NUM}:11}}?"));
    assert_eq!(options, ["Y", "N"]);
}

#[test]
fn a_run_of_item_code_rows_is_a_member_list() {
    let mut entry = vec![b'?', CC_SELECTION, b'N'];
    for slot in 1..=5 {
        entry.extend([CC_NEWLINE, CC_ITEM, slot]);
    }
    let short = [b'?', CC_SELECTION, b'N', CC_NEWLINE, CC_ITEM, 1];
    let dat = StringDat::parse(&synth(&[&entry, &short])).expect("parse");
    let (_, options) = dat.menu(0).expect("is a menu");
    assert_eq!(options[0], "N");
    for (slot, option) in options.iter().enumerate().skip(1) {
        assert_eq!(option, &format!("{{{MARKER_MEMBER_NAME}:{slot}}}"));
    }
    let (_, options) = dat.menu(1).expect("is a menu");
    assert_eq!(options[1], format!("{{{MARKER_ITEM}:1}}"));
}

#[test]
fn message_cue_is_not_layout_or_displayed_text() {
    let entry = [b'A', CC_SELECTION, b'B', CC_MESSAGE_CUE, CC_NEWLINE, b'C'];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    let (_, options) = dat.menu(0).expect("is a menu");
    assert_eq!(
        options,
        vec![format!("B{{{MARKER_MESSAGE_CUE}:{CC_NEWLINE}}}C")]
    );

    let entry = [CC_MESSAGE_CUE, 0x00, CC_AUTO, 0x31];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert_eq!(dat.prompt(0), Some(DialogPrompt::Manual));
}

/// `7F 81 <n>` names the linkshell in the list slot that parameter `n`
/// numbers. Zone 231 entry 19323 is the confirm line of the concierge. The
/// operand 1 must not read as an inline tag, which would hide the prompt code.
#[test]
fn a_linkshell_name_code_reads_its_slot_parameter() {
    let mut confirm = vec![CC_AUTO, 0x81, 0x01];
    confirm.extend_from_slice(b", correct?");
    confirm.extend_from_slice(&[CC_AUTO, 0x31, 0x00, CC_NEWLINE]);
    let mut query = b"Information for ".to_vec();
    query.extend_from_slice(&[CC_AUTO, 0x81, 0x01, b':', CC_NEWLINE, CC_SELECTION]);
    query.extend_from_slice(b"Back.");
    let dat = StringDat::parse(&synth(&[&confirm, &query])).expect("parse");
    let name = format!("{{{MARKER_CONCIERGE_NAME}:1}}");
    let segments = dat.prompt_segments(0).expect("entry");
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].text, format!("{name}, correct?"));
    assert_eq!(segments[0].wait, SegmentWait::Confirm);
    let (prompt, options) = dat.menu(1).expect("a menu");
    assert_eq!(prompt.trim(), format!("Information for {name}:"));
    assert_eq!(options, ["Back."]);
    assert_eq!(dat.param_slots(0), Some(0b10));
    assert!(!dat.has_unmodelled_code(0));
}

#[test]
fn render_markers_match_emitted_output() {
    // The render layer strips {Auto…}/{SetColor…}, resolves {Choice:…}, and
    // substitutes plain {PlayerName}; every prefix/marker it keys off must
    // match what the decoder actually emits, and derive from the names.
    let auto = StringDat::parse(&synth(&[&[CC_AUTO, 0x31]])).expect("parse");
    assert!(auto.text(0).unwrap().starts_with(AUTO_MARKER_PREFIX));
    let color = StringDat::parse(&synth(&[&[CC_SET_COLOR, 1]])).expect("parse");
    assert!(color.text(0).unwrap().starts_with(SET_COLOR_MARKER_PREFIX));
    let choice = StringDat::parse(&synth(&[&[CC_CHOICE, 0]])).expect("parse");
    assert!(choice.text(0).unwrap().starts_with(CHOICE_MARKER_PREFIX));
    let name = StringDat::parse(&synth(&[&[CC_PLAYER_NAME]])).expect("parse");
    assert_eq!(name.text(0).unwrap(), plain_marker(MARKER_PLAYER_NAME));
    // The chat/dialog render layer resolves {KeyItem:N}/{Item:N} through
    // the scraped name tables keyed on these exact prefixes.
    let key_item = StringDat::parse(&synth(&[&[CC_KEY_ITEM, 0]])).expect("parse");
    assert_eq!(
        key_item.text(0).unwrap(),
        format!("{{{MARKER_KEY_ITEM}:0}}")
    );
    let item = StringDat::parse(&synth(&[&[CC_ITEM, 1]])).expect("parse");
    assert_eq!(item.text(0).unwrap(), format!("{{{MARKER_ITEM}:1}}"));

    let line_string =
        StringDat::parse(&synth(&[&[CC_AUTO, AUTO_LINE_STRING, b',']])).expect("parse");
    assert_eq!(
        line_string.text(0).unwrap(),
        format!("{},", plain_marker(MARKER_LINE_STRING))
    );

    assert!(AUTO_MARKER_PREFIX.ends_with(MARKER_AUTO));
    assert!(SET_COLOR_MARKER_PREFIX.ends_with(MARKER_SET_COLOR));
    assert_eq!(
        MESSAGE_CUE_MARKER_PREFIX,
        format!("{{{MARKER_MESSAGE_CUE}:")
    );
    assert_eq!(CHOICE_MARKER_PREFIX, format!("{{{MARKER_CHOICE}:"));
    assert_eq!(PLURAL_MARKER_PREFIX, format!("{{{MARKER_PLURAL}:"));
}

/// The zone-245 forecast entry: kind 0x17 names the adjective of
/// parameter 0, kind 0x18 the noun of parameter 1.
#[test]
fn weather_tags_decode_to_weather_markers() {
    let mut entry = b"will be ".to_vec();
    entry.extend([CC_INLINE_TAG, 0x05, 0x17, 0x82, 0x80, 0x80, 0x80]);
    entry.extend(b" with a chance of ");
    entry.extend([CC_INLINE_TAG, 0x05, 0x18, 0x82, 0x81, 0x80, 0x80]);
    entry.push(b'.');
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert_eq!(
        dat.text(0).unwrap(),
        format!(
            "will be {{{MARKER_WEATHER_ADJECTIVE}:0}} with a chance of {{{MARKER_WEATHER}:1}}."
        )
    );
    assert_eq!(dat.param_slots(0), Some(0b11));
}

#[test]
fn menu_splits_prompt_and_options_on_selection_marker() {
    let entry = [
        b'P',
        b'i',
        b'c',
        b'k',
        b':',
        CC_NEWLINE,
        CC_SELECTION,
        b'A',
        CC_NEWLINE,
        b'B',
        CC_NEWLINE,
        b'C',
    ];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    let (prompt, options) = dat.menu(0).expect("is a menu");
    assert_eq!(prompt, "Pick:");
    assert_eq!(options, vec!["A", "B", "C"]);
    let plain = StringDat::parse(&synth(&[b"Hello"])).expect("parse");
    assert_eq!(plain.menu(0), None);
}

#[test]
fn menu_rows_keep_num_parameters_and_blank_rows() {
    // `{Num:7}` carries the newline byte as its parameter; U+3000 rows
    // are blank but still hold their option ids.
    let mut entry = b"Pick:".to_vec();
    entry.push(CC_SELECTION);
    entry.extend_from_slice(b"A ");
    entry.extend_from_slice(&[CC_NUM, CC_NEWLINE]);
    entry.push(CC_NEWLINE);
    entry.extend_from_slice(&[0x81, 0x40]);
    entry.push(CC_NEWLINE);
    entry.extend_from_slice(b"Never mind.");
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    let (_, options) = dat.menu(0).expect("is a menu");
    assert_eq!(options, vec!["A {Num:7}", "", "Never mind."]);
}

#[test]
fn rejects_bad_magic() {
    let mut buf = synth(&[b"x"]);
    buf[0] ^= 0xFF;
    assert!(matches!(
        StringDat::parse(&buf),
        Err(StringDatError::BadMagic { .. })
    ));
}

#[test]
fn rejects_too_short() {
    assert_eq!(
        StringDat::parse(&[0u8; 4]),
        Err(StringDatError::TooShort(4))
    );
}

const CASTER_SLOT: [u8; 3] = [0x01, 0x01, EMOTE_NAME_SLOT_CASTER];
const TARGET_SLOT: [u8; 3] = [0x01, 0x01, EMOTE_NAME_SLOT_TARGET];

/// Byte-for-byte the observed ROM/27/70 entry layouts (targeted /point,
/// untargeted /bow, untargeted /bell) — the grammar the AUTO_EMOTE_* consts
/// pin.
fn emote_entry(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

#[test]
fn emote_control_sequences_compose_observed_layout() {
    let targeted_point = emote_entry(&[
        &[CC_AUTO, AUTO_EMOTE_CASTER_OPEN],
        &CASTER_SLOT,
        &[CC_AUTO, AUTO_EMOTE_CASTER_CLOSE],
        b" points at ",
        &[CC_AUTO, AUTO_EMOTE_TARGET_ARTICLE, 0x01],
        b"[the /]",
        &TARGET_SLOT,
        b".",
        &[CC_AUTO, AUTO_EMOTE_END, 0x00, CC_NEWLINE],
    ]);
    let npc = EmoteLineContext {
        caster: "Kupo",
        target: Some("Wild Rabbit"),
        target_article: true,
        direction: None,
        caster_female: false,
    };
    assert_eq!(
        compose_emote_line(&targeted_point, &npc),
        "Kupo points at the Wild Rabbit."
    );
    let pc = EmoteLineContext {
        target_article: false,
        ..npc
    };
    assert_eq!(
        compose_emote_line(&targeted_point, &pc),
        "Kupo points at Wild Rabbit."
    );

    let untargeted_bow = emote_entry(&[
        &[CC_AUTO, AUTO_EMOTE_CASTER_OPEN],
        &CASTER_SLOT,
        &[CC_AUTO, AUTO_EMOTE_CASTER_CLOSE],
        b" bows.",
        &[CC_AUTO, AUTO_EMOTE_END, 0x00, CC_NEWLINE],
    ]);
    let solo = EmoteLineContext {
        caster: "Kupo",
        target: None,
        target_article: false,
        direction: None,
        caster_female: false,
    };
    assert_eq!(compose_emote_line(&untargeted_bow, &solo), "Kupo bows.");

    let untargeted_bell = emote_entry(&[
        &[CC_AUTO, AUTO_EMOTE_CASTER_OPEN],
        &CASTER_SLOT,
        &[CC_AUTO, AUTO_EMOTE_CASTER_CLOSE],
        b" rings ",
        &[CC_AUTO, AUTO_EMOTE_GENDER],
        b"[his/her] bell.",
        &[CC_AUTO, AUTO_EMOTE_END, 0x00, CC_NEWLINE],
    ]);
    assert_eq!(
        compose_emote_line(&untargeted_bell, &solo),
        "Kupo rings his bell."
    );
    let female = EmoteLineContext {
        caster_female: true,
        ..solo
    };
    assert_eq!(
        compose_emote_line(&untargeted_bell, &female),
        "Kupo rings her bell."
    );
}

#[test]
fn stray_direction_placeholder_space_is_tidied() {
    // Untargeted /point: "points <0x1d>." — the placeholder drops, and so
    // must the space it leaves behind.
    let entry = emote_entry(&[
        &CASTER_SLOT,
        b" points ",
        &[0x1d],
        b".",
        &[CC_AUTO, AUTO_EMOTE_END],
    ]);
    let ctx = EmoteLineContext {
        caster: "Kupo",
        target: None,
        target_article: false,
        direction: None,
        caster_female: false,
    };
    assert_eq!(compose_emote_line(&entry, &ctx), "Kupo points.");
    let facing = EmoteLineContext {
        direction: Some("northwest"),
        caster_female: false,
        ..ctx
    };
    assert_eq!(
        compose_emote_line(&entry, &facing),
        "Kupo points northwest."
    );
}

/// The (targeted, untargeted) pairing invariant: entry = 2*MesNum + 0|1.
#[test]
fn emote_line_index_pairs_targeted_first() {
    assert_eq!(emote_line_index(0, true), 0);
    assert_eq!(emote_line_index(0, false), 1);
    assert_eq!(emote_line_index(1, true), 2);
    assert_eq!(emote_line_index(96, false), 193);
    assert!(emote_line_index(96, false) < EMOTE_TABLE_MIN_ENTRIES);
}

/// Composes real lines from the retail install when present; self-skips
/// without game files.
#[test]
fn real_emote_table_composes_bow_lines() {
    let Some(root) = crate::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let Some(table) = EmoteTextDat::open(&root) else {
        eprintln!("skipping: no ROM/27/70.DAT emote table");
        return;
    };
    let ctx = EmoteLineContext {
        caster: "Kupo",
        target: Some("Naji"),
        target_article: false,
        direction: None,
        caster_female: false,
    };
    assert_eq!(
        table.line(1, true, &ctx).as_deref(),
        Some("Kupo bows courteously to Naji.")
    );
    assert_eq!(table.line(1, false, &ctx).as_deref(), Some("Kupo bows."));
}

#[test]
fn decodes_inline_substitution_tags() {
    // Byte-for-byte the zone-230 DialogTable layouts (horizonxi-2023
    // ROM/25/39 entries; retail-2026-09 carries them 3-5 entries higher):
    // entry 6437 "Obtained key item: <keyitem>." wraps its tag in a
    // three-byte `7f 80 01` code, entry 6440 "You obtain <n> <item>!"
    // carries a number tag (param 1) and a counted item tag (id param 0).
    let key_item = [
        b'k',
        b'i',
        b':',
        b' ',
        CC_AUTO,
        0x80,
        0x01,
        CC_INLINE_TAG,
        0x05,
        INLINE_KIND_KEY_ITEM,
        0x82,
        0x80,
        0x80,
        0x80,
        b'.',
    ];
    let dat = StringDat::parse(&synth(&[&key_item])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("ki: {Capitalize}{KeyItem:0}."));

    // Zone 234 entry 6781: "possess <articled key item param 7> and".
    let articled = [
        b'x',
        b' ',
        CC_INLINE_TAG,
        0x05,
        INLINE_KIND_KEY_ITEM_ARTICLED,
        0x82,
        0x87,
        0x80,
        0x80,
        b' ',
        b'y',
    ];
    let dat = StringDat::parse(&synth(&[&articled])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("x {KeyItemArticled:7} y"));
    assert_eq!(dat.param_slots(0), Some(1 << 7));

    let obtain = [
        b'g',
        b'e',
        b't',
        b' ',
        CC_INLINE_TAG,
        0x05,
        INLINE_KIND_NUM,
        0x82,
        0x81,
        b' ',
        CC_INLINE_TAG,
        0x09,
        INLINE_KIND_ITEM_COUNTED,
        0x82,
        0x81,
        0x80,
        0x80,
        0x82,
        0x80,
        b'!',
    ];
    let dat = StringDat::parse(&synth(&[&obtain])).expect("parse");
    assert_eq!(
        dat.text(0).as_deref(),
        Some("get {ItemCount:1} {ItemNumber:1}{Item:0}!")
    );

    let singular = [CC_INLINE_TAG, 0x05, INLINE_KIND_ITEM, 0x82, 0x80];
    let dat = StringDat::parse(&synth(&[&singular])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("{Item:0}"));

    let plural = [CC_INLINE_TAG, 0x05, INLINE_KIND_ITEM_PLURAL, 0x82, 0x80];
    let dat = StringDat::parse(&synth(&[&plural])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("{ItemPlural}{Item:0}"));
    assert_eq!(dat.param_slots(0), Some(1), "the prefix adds no slot");

    // The fishing/digging "caught a <item>!" lines use the 0x24 kind.
    let articled = [
        CC_INLINE_TAG,
        0x05,
        INLINE_KIND_ITEM_SINGULAR_ARTICLED,
        0x82,
        0x80,
    ];
    let dat = StringDat::parse(&synth(&[&articled])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("{Item:0}"));
}

/// A favorite row of the Home Point menu: the area name of parameter 2,
/// then the number in parameter 18.
#[test]
fn an_area_name_tag_names_its_parameter() {
    let row = [
        CC_INLINE_TAG,
        0x05,
        INLINE_KIND_AREA_NAME,
        0x82,
        0x82,
        0x80,
        0x80,
        b' ',
        b'#',
        CC_NUM,
        0x12,
        b'.',
    ];
    let dat = StringDat::parse(&synth(&[&row])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("{AreaName:2} #{Num:18}."));
}

/// The Escutcheon deliveries of zone 230 (entries 16584, 16586 and 16587)
/// and an id of two groups from entry 16814.
#[test]
fn a_zone_name_tag_names_the_zone_itself() {
    for (n0, n1, zone) in [
        (0xe4, 0x80, 100),
        (0xec, 0x81, 236),
        (0xf5, 0x81, 245),
        (0x81, 0x82, 257),
    ] {
        let line = [
            b'i',
            b'n',
            b' ',
            CC_INLINE_TAG,
            0x05,
            INLINE_KIND_ZONE,
            TAG_OPERAND_WORD,
            n0,
            n1,
            0x80,
            b'.',
        ];
        let dat = StringDat::parse(&synth(&[&line])).expect("parse");
        assert_eq!(dat.text(0), Some(format!("in {{ZoneName:{zone}}}.")));
        assert_eq!(dat.param_slots(0), Some(0), "the zone is no parameter");
    }
}

/// The Synergy furnace claim line of zone 230 (entry 63): the plural
/// code names parameter 1 and keeps the alternative after it.
#[test]
fn a_plural_code_names_its_parameter() {
    let line = [
        b'w',
        b'i',
        b't',
        b'h',
        b'i',
        b'n',
        b' ',
        CC_NUM,
        0x01,
        b' ',
        b'm',
        b'i',
        b'n',
        b'u',
        b't',
        b'e',
        CC_AUTO,
        AUTO_PLURAL,
        0x01,
        b'[',
        b'/',
        b's',
        b']',
        b'.',
    ];
    let dat = StringDat::parse(&synth(&[&line])).expect("parse");
    assert_eq!(
        dat.text(0).as_deref(),
        Some("within {Num:1} minute{Plural:1}[/s].")
    );
}

/// `7F 85` takes no parameter byte: the bracket after it stays whole and
/// the gender marker replaces the old `{Auto:133}`.
#[test]
fn the_gender_code_marks_the_bracket_that_follows() {
    let line = [
        b"Hey, ".as_slice(),
        &[CC_AUTO, AUTO_GENDER_CHOICE],
        b"[mister/miss]!",
    ]
    .concat();
    let dat = StringDat::parse(&synth(&[&line])).expect("parse");
    assert_eq!(
        dat.text(0).as_deref(),
        Some("Hey, {PlayerGender}[mister/miss]!")
    );
    assert_eq!(
        plain_marker(MARKER_PLAYER_GENDER),
        "{PlayerGender}",
        "the session resolver keys off this marker"
    );
}

/// The Assault start line: the mission-name tag names group 5 and
/// parameter 0, consumes all ten of its bytes, and fills one slot.
#[test]
fn a_mission_name_tag_names_its_group_and_parameter() {
    let tag = [
        CC_INLINE_TAG,
        MISSION_NAME_TAG_LEN,
        INLINE_KIND_MISSION_NAME,
        TAG_OPERAND_BYTE,
        0x85,
        0x80,
        TAG_OPERAND_WORD,
        0x80,
        0x80,
        0x80,
    ];
    let line = [b"Commencing ".as_slice(), &tag, b"!", &[CC_AUTO, 0x31]].concat();
    let dat = StringDat::parse(&synth(&[&line])).expect("parse");
    assert_eq!(
        dat.text(0).as_deref(),
        Some("Commencing {MissionName:0:5}!{Auto:49}")
    );
    assert_eq!(dat.param_slots(0), Some(1));
    assert_eq!(dat.prompt(0), Some(DialogPrompt::Manual));

    // The 7-bit operand groups: group 130, parameter 9.
    let wide = [
        CC_INLINE_TAG,
        MISSION_NAME_TAG_LEN,
        INLINE_KIND_MISSION_NAME,
        TAG_OPERAND_BYTE,
        0x82,
        0x81,
        TAG_OPERAND_WORD,
        0x89,
        0x80,
        0x80,
    ];
    let dat = StringDat::parse(&synth(&[&wide])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("{MissionName:9:130}"));
    assert_eq!(dat.param_slots(0), Some(1 << 9));
}

/// Kind 0x81 has the mission-name shape and names a quest by area.
#[test]
fn a_quest_name_tag_names_its_area_and_parameter() {
    let tag = [
        CC_INLINE_TAG,
        MISSION_NAME_TAG_LEN,
        INLINE_KIND_QUEST_NAME,
        TAG_OPERAND_BYTE,
        0x87,
        0x80,
        TAG_OPERAND_WORD,
        0x82,
        0x80,
        0x80,
    ];
    let line = [&tag, b".".as_slice()].concat();
    let dat = StringDat::parse(&synth(&[&line])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("{QuestName:2:7}."));
    assert_eq!(dat.param_slots(0), Some(1 << 2));
}

/// East Ronfaure [S] zone 81 entry 7659 of game 30261102_0: an objective
/// menu with two missions and six Crystal War quests.
#[test]
fn installed_objective_menu_names_its_quests() {
    let Some(root) = crate::archive::open_test_install() else {
        return;
    };
    if root.profile().name() != "retail-2026-11" {
        eprintln!("skipping: entry numbers observed on retail-2026-11 only");
        return;
    }
    let loc = root
        .resolve(crate::zone_dat::string_dat_file_id(81))
        .expect("zone 81 dialog resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("zone 81 dialog readable");
    let dat = StringDat::parse(&bytes).expect("zone 81 dialog parses");
    let text = dat.text(7659).expect("entry 7659");
    assert!(
        text.starts_with("Attempt which objective?\n{Selection}None.\n{MissionName:0:7}.\n{MissionName:1:8}.\n{QuestName:2:7}.\n{QuestName:3:7}."),
        "{text:?}"
    );
}

/// Nashmau zone 53 entry 11281 of game 30261102_0: the Maelstrom
/// Company line names a quest of area 6 (Aht Urhgan).
#[test]
fn installed_mercenary_line_names_its_quest() {
    let Some(root) = crate::archive::open_test_install() else {
        return;
    };
    if root.profile().name() != "retail-2026-11" {
        eprintln!("skipping: entry numbers observed on retail-2026-11 only");
        return;
    }
    let loc = root
        .resolve(crate::zone_dat::string_dat_file_id(53))
        .expect("zone 53 dialog resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("zone 53 dialog readable");
    let dat = StringDat::parse(&bytes).expect("zone 53 dialog parses");
    assert_eq!(
        dat.text(11281).as_deref(),
        Some(
            "Right, so I'm takin' yer {Num:1} {ItemNumber:1}{Item:0} in exchange fer lettin' you take on \u{201c}{QuestName:2:6}.\u{201d}{Auto:49}\n"
        )
    );
    assert_eq!(dat.param_slots(11281), Some(1 << 0 | 1 << 1 | 1 << 2));
}

/// Zone dialog lines with the two-byte string code and the other date
/// field widths (docs/sysmes-7f-b7-research-20261202.md).
#[test]
fn installed_lines_keep_the_text_after_the_string_code_and_name_each_date_width() {
    let Some(root) = crate::archive::open_test_install() else {
        return;
    };
    if root.profile().name() != "retail-2026-11" {
        eprintln!("skipping: entry numbers observed on retail-2026-11 only");
        return;
    }
    let text = |zone: u16, entry: usize| {
        let loc = root
            .resolve(crate::zone_dat::string_dat_file_id(zone))
            .expect("zone dialog resolves");
        let bytes = std::fs::read(loc.path_under(&root)).expect("zone dialog readable");
        let dat = StringDat::parse(&bytes).expect("zone dialog parses");
        dat.text(entry).expect("entry")
    };
    assert!(
        text(101, 11011).starts_with("Hi there! I'm {LineString}, your friendly"),
        "{:?}",
        text(101, 11011)
    );
    assert!(text(110, 12275).starts_with(
        "Month: {DateMonth:0}, Day: {DateDay:0}, Year: {DateYear:0}\n\
         Time: {DateHour:0}:{DateMinute1:0}:{DateSecond1:0}."
    ));
    assert!(text(182, 7283).contains(
        "now :{DateYear:0}/{DateMonth2:0}/{DateDay2:0} {DateHour2:0}:{DateMinute:0}:\
         {DateSecond:0}\n"
    ));
    assert!(text(80, 12964)
        .starts_with("Your current Sigil will expire on {VanaTime:8} ({EarthTime:8} Earth time)."));
}

/// A mission-name tag with another operand form prints nothing, as before
/// the tag was known. A truncated tag emits no mission marker.
/// Zone 71 entries 11569 and 11561 of game 30261102_0.
#[test]
fn pankration_tags_name_their_parameters() {
    assert_eq!(
        decode_dialog_text(
            b"Name: \x01\x09\x82\x82\x80\x80\x80\x82\x81\x80\x80\x07Family: \x7f\x80\x01\x01\x05\x15\x82\x82\x80\x80\x07Level: \x0a\x03"
        ),
        "Name: {MonsterNameWord:0} {MonsterNameWord:1}\nFamily: {Capitalize}{MonsterFamily:2}\nLevel: {Num:3}"
    );
    assert_eq!(
        decode_dialog_text(b"The feral skill \x7f\xb5\x03 is"),
        "The feral skill {FeralSkill:3} is"
    );
}

#[test]
fn a_malformed_mission_name_tag_prints_no_name() {
    let register_operand = [
        CC_INLINE_TAG,
        MISSION_NAME_TAG_LEN,
        INLINE_KIND_MISSION_NAME,
        0xC5,
        0x85,
        0x80,
        TAG_OPERAND_WORD,
        0x80,
        0x80,
        0x80,
    ];
    let truncated = [
        CC_INLINE_TAG,
        MISSION_NAME_TAG_LEN,
        INLINE_KIND_MISSION_NAME,
        TAG_OPERAND_BYTE,
        0x85,
    ];
    let line = [b"Commencing ".as_slice(), &register_operand, b"!"].concat();
    let dat = StringDat::parse(&synth(&[&line])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("Commencing !"));
    let dat = StringDat::parse(&synth(&[&truncated])).expect("parse");
    let text = dat.text(0).unwrap_or_default();
    assert!(!text.contains(MARKER_MISSION_NAME), "{text:?}");
}

/// Zone 69 entry 7468 of game 30261102_0, the line the server sends for
/// Leujaoam Cleansing, carries the mission-name tag for group 5.
#[test]
fn real_zone69_assault_start_line_names_its_mission() {
    let Some(root) = crate::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    if root.profile().name() != "retail-2026-11" {
        eprintln!("skipping: entry numbers observed on retail-2026-11 only");
        return;
    }
    let file_id = crate::zone_dat::string_dat_file_id(69);
    let loc = root.resolve(file_id).expect("string DAT resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("string DAT readable");
    let dat = StringDat::parse(&bytes).expect("zone 69 dialog table parses");
    assert_eq!(
        dat.text(7468).as_deref(),
        Some("Commencing {MissionName:0:5}!\nObjective: Remove all threats{Auto:49}\n")
    );
    assert_eq!(dat.param_slots(7468), Some(1));
}

/// A row of the chocobo naming list in zone 230 (entry 10699): the tag
/// `01 05 86 82 <0x80|row> 80 80` names the parameter that holds the word
/// index. Text after the tag stays in place.
/// Zone 230 entries 11194 and 11196 carry these tags. An operand byte equal
/// to the reference marker is not a second reference.
#[test]
fn a_name_slot_tag_names_its_parameter() {
    let cases: [(&[u8], &str); 4] = [
        (b"\x01\x05\x84\x82\x80\x80\x80's", "{SlotName:0}'s"),
        (b"\x01\x05\x84\x82\x81\x80\x80!", "{SlotName:1}!"),
        (b"\x01\x05\x84\x82\x82\x80\x80x", "{SlotName:2}x"),
        (
            b"a \x01\x05\x85\x82\x80\x80\x80[male/female]!",
            "a {SlotChoice:0}[male/female]!",
        ),
    ];
    for (bytes, text) in cases {
        let dat = StringDat::parse(&synth(&[bytes])).unwrap();
        assert_eq!(dat.text(0).as_deref(), Some(text));
    }
}

#[test]
fn a_naming_word_tag_names_its_parameter() {
    let row = |param: u8| {
        [
            &[
                CC_INLINE_TAG,
                0x05,
                INLINE_KIND_NAMING_WORD,
                0x82,
                0x80 | param,
                0x80,
                0x80,
            ][..],
            b"|",
        ]
        .concat()
    };
    let dat = StringDat::parse(&synth(&[&row(0), &row(29)])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("{NamingWord:0}|"));
    assert_eq!(dat.text(1).as_deref(), Some("{NamingWord:29}|"));
    assert_eq!(dat.param_slots(1), Some(1 << 29));
}

/// Row 2 encodes as `82 82 80 80`, which holds the reference marker twice.
/// Every row of the 30 must name its own parameter.
#[test]
fn every_naming_word_row_names_its_own_parameter() {
    let rows: Vec<Vec<u8>> = (0..30u8)
        .map(|param| {
            vec![
                CC_INLINE_TAG,
                0x05,
                INLINE_KIND_NAMING_WORD,
                0x82,
                0x80 | param,
                0x80,
                0x80,
            ]
        })
        .collect();
    let refs: Vec<&[u8]> = rows.iter().map(Vec::as_slice).collect();
    let dat = StringDat::parse(&synth(&refs)).expect("parse");
    for param in 0..30 {
        assert_eq!(
            dat.text(param).as_deref(),
            Some(format!("{{NamingWord:{param}}}").as_str())
        );
    }
}

/// A row of the title changer's menu in zone 230 (entry 8991): the
/// title name of parameter 1, then a full stop.
#[test]
fn a_title_tag_names_its_parameter() {
    let row = [
        CC_INLINE_TAG,
        0x05,
        INLINE_KIND_TITLE,
        0x82,
        0x81,
        0x80,
        0x80,
        b'.',
    ];
    let dat = StringDat::parse(&synth(&[&row])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("{Title:1}."));
}

/// Zone 230 entry 16179 (Unity join dialogue): the objective name of
/// parameter 1 sits between two spaces.
#[test]
fn an_event_objective_tag_names_its_parameter() {
    let mut line = b"is that ".to_vec();
    line.extend_from_slice(&[
        CC_INLINE_TAG,
        0x05,
        INLINE_KIND_EVENT_ROE_OBJECTIVE,
        0x82,
        0x81,
        0x80,
        0x80,
    ]);
    line.extend_from_slice(b" you set");
    let dat = StringDat::parse(&synth(&[&line])).expect("parse");
    assert_eq!(
        dat.text(0).as_deref(),
        Some("is that {RoeObjective:1} you set")
    );
}

/// The status words and article forms of GM Home message 7481 and 7483, and
/// the literal key item of zone 100 message 7901.
#[test]
fn literal_and_status_tags_name_their_operand() {
    let entries: [&[u8]; 4] = [
        b"status_noun=1{\x01\x05\x13\x82\x81\x80\x80},status_adj=1{\x01\x05\x14\x82\x81\x80\x80}",
        b"{\x01\x01\x01 \x01\x05 \x82\x80\x81\x80}",
        b"{\x01\x01\x02 \x01\x05 \x82\x80\x81\x80}",
        b"The \x01\x050\x82\x93\x82\x80 jumps.",
    ];
    let dat = StringDat::parse(&synth(&entries)).expect("parse");
    assert_eq!(
        dat.text(0).unwrap(),
        "status_noun=1{{StatusNoun:1}},status_adj=1{{StatusAdjective:1}}"
    );
    assert_eq!(dat.text(1).unwrap(), "{{LiteralItemArticled:128}}");
    assert_eq!(dat.text(2).unwrap(), "{{LiteralItemDefinite:128}}");
    assert_eq!(dat.text(3).unwrap(), "The {LiteralKeyItem:275} jumps.");
}

#[test]
fn article_slot_before_an_item_names_that_item() {
    // Zone 234, "Oh, and take this. It's <slot> <item 7>."
    let line = [
        b's',
        b' ',
        0x01,
        0x01,
        0x01,
        b' ',
        CC_INLINE_TAG,
        0x05,
        INLINE_KIND_ITEM_SINGULAR_ARTICLED,
        0x82,
        0x87,
        0x80,
        0x80,
        b'.',
    ];
    let dat = StringDat::parse(&synth(&[&line])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("s {ItemArticle:7} {Item:7}."));

    // A slot with no item behind it prints nothing, as before.
    let bare = [b'a', 0x01, 0x01, 0x01, b' ', b'b'];
    let dat = StringDat::parse(&synth(&[&bare])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("a b"));
}

#[test]
fn inline_tag_unknown_kind_is_consumed_silently() {
    let entry = [b'a', CC_INLINE_TAG, 0x05, 0x77, 0x82, 0x81, b'b'];
    let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("ab"));
}

#[test]
fn inline_tag_malformed_drops_only_the_control_byte() {
    // Truncated length and printable-range "data" must not swallow text.
    let overrun = [b'x', CC_INLINE_TAG, 0x41, b'A'];
    let dat = StringDat::parse(&synth(&[&overrun])).expect("parse");
    assert_eq!(dat.text(0).as_deref(), Some("xAA"));

    let low_data = [CC_INLINE_TAG, 0x05, INLINE_KIND_ITEM, b'h', b'i'];
    let dat = StringDat::parse(&synth(&[&low_data])).expect("parse");
    // The length byte 0x05 is a code of its own, and takes the kind byte as its operand.
    assert_eq!(dat.text(0).as_deref(), Some("hi"));
}

/// Message index Southern San d'Oria event 503's epilogue SAY references —
/// the "give coupon" line that inlines the Adventurer's Coupon name
/// (vendor/server/sql/item_basic.sql item 536) through an item inline tag.
const ZONE230_EVENT503_COUPON_LINE: usize = 7747;
const ZONE230_ID: u16 = 230;
const KEYITEM_OBTAINED_PREFIX: &str = "Obtained key item:";
/// Southern San d'Oria (zone 230) KEYITEM_OBTAINED per KNOWN_CLIENTS row.
/// LSB text ids are identity DAT entry indexes for the client era LSB was
/// synced to: the vendored vendor/server/scripts/zones/Southern_San_dOria/IDs.lua
/// (CLIENT_VER 30260904_1) pins 6442, which retail-2026-09 matches
/// exactly; horizonxi-2023 sits 5 below it. The index moves between rows because SE inserts dialog
/// entries over time — client-build skew, not an index-base convention.
const HORIZONXI_2023_KEYITEM_OBTAINED: usize = 6437;
const RETAIL_2026_09_KEYITEM_OBTAINED: usize = 6442;
/// October and November keep the September index: the November edits to
/// this table start at entry 6868 (docs/november-game-data-diff.json).
const RETAIL_2026_10_KEYITEM_OBTAINED: usize = 6442;
const RETAIL_2026_11_KEYITEM_OBTAINED: usize = 6442;

const MEASURED_KEYITEM_OBTAINED_ROWS: &[(&str, usize)] = &[
    ("horizonxi-2023", HORIZONXI_2023_KEYITEM_OBTAINED),
    ("retail-2026-09", RETAIL_2026_09_KEYITEM_OBTAINED),
    ("retail-2026-10", RETAIL_2026_10_KEYITEM_OBTAINED),
    ("retail-2026-11", RETAIL_2026_11_KEYITEM_OBTAINED),
];

fn keyitem_obtained_index_for(profile: &str) -> Option<usize> {
    MEASURED_KEYITEM_OBTAINED_ROWS
        .iter()
        .find(|(name, _)| *name == profile)
        .map(|(_, index)| *index)
}

/// A renamed KNOWN_CLIENTS row would otherwise turn the index pin into a
/// silent skip.
#[test]
fn measured_keyitem_rows_are_known_clients() {
    for (name, _) in MEASURED_KEYITEM_OBTAINED_ROWS {
        assert!(
            crate::client_profile::KNOWN_CLIENTS
                .iter()
                .any(|k| k.name == *name),
            "{name} is not a KNOWN_CLIENTS row"
        );
    }
}

/// Decodes the real zone-230 KEYITEM_OBTAINED entry to the `{KeyItem:0}`
/// marker (pre-fix the inline tag leaked as `{Auto:128}3\u{FFFD}`) and
/// pins its physical index for the measured KNOWN_CLIENTS rows. The entry
/// is located by content, which is unambiguous: the next entry starting
/// with the prefix sits thousands of entries later in every zone table.
/// Self-skips without game files.
#[test]
fn real_zone230_keyitem_obtained_decodes_marker() {
    let Some(root) = crate::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let file_id = crate::zone_dat::string_dat_file_id(ZONE230_ID);
    let loc = root.resolve(file_id).expect("string DAT resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("string DAT readable");
    let dat = StringDat::parse(&bytes).expect("zone 230 dialog table parses");
    let index = dat
        .first_entry_starting_with(KEYITEM_OBTAINED_PREFIX)
        .unwrap_or_else(|| {
            panic!(
                "no {KEYITEM_OBTAINED_PREFIX:?} entry in a {}-entry table",
                dat.len()
            )
        });
    let text = dat.text(index).expect("located entry decodes");
    assert!(
        text.contains(&format!("{{{MARKER_KEY_ITEM}:0}}")),
        "expected a {{KeyItem:0}} marker, got {text:?}"
    );
    let profile = root.profile().name();
    match keyitem_obtained_index_for(profile) {
        Some(expected) => assert_eq!(
            index,
            expected,
            "{profile} zone-230 KEYITEM_OBTAINED index (table has {} entries)",
            dat.len()
        ),
        None => eprintln!(
            "skipping index pin: client profile {profile} has no measured \
             zone-230 KEYITEM_OBTAINED index (located at {index})"
        ),
    }
}

/// Decodes the real zone-230 event-503 coupon line to an `{Item:0}` marker
/// (the tag's `82 80` word is a message-parameter reference to slot 0; the
/// byte after the tag drops as an unknown control code). Self-skips without
/// game files; located by content in a window around the observed index,
/// which drifts with client patch level.
#[test]
fn real_zone230_event503_coupon_line_decodes_item_marker() {
    let Some(root) = crate::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let file_id = crate::zone_dat::string_dat_file_id(ZONE230_ID);
    let loc = root.resolve(file_id).expect("string DAT resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("string DAT readable");
    let dat = StringDat::parse(&bytes).expect("zone 230 dialog table parses");
    let pin = ZONE230_EVENT503_COUPON_LINE;
    let lo = pin.saturating_sub(256);
    let hi = pin + 512;
    let text = (lo..hi.min(dat.len()))
        .filter_map(|i| dat.text(i))
        .find(|t| t.contains("Give it to Ailevia"));
    let Some(text) = text else {
        panic!(
            "no 'Give it to Ailevia' entry in {lo}..{hi} of a {}-entry table; \n                 install patch skew beyond the window (pin {pin} holds {:?})",
            dat.len(),
            dat.text(pin)
        );
    };
    assert!(
        text.contains(&format!("{{{MARKER_ITEM}:0}}")),
        "expected an {{Item:0}} marker, got {text:?}"
    );
    assert!(
        !text.contains(char::REPLACEMENT_CHARACTER),
        "tag bytes leaked as unmapped text: {text:?}"
    );
}

/// Loads a real DialogTable from the retail install when present; self-skips
/// on a machine without game files. ROM3/2/11.DAT is a verified dialog table.
#[test]
fn loads_real_dialog_table_when_install_present() {
    let Some(root) = crate::archive::open_test_install() else {
        eprintln!("skipping: no FFXI install");
        return;
    };
    let path = root.root().join("ROM3").join("2").join("11.DAT");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("skipping: {} not present", path.display());
        return;
    };
    let dat = StringDat::parse(&bytes).expect("real dialog table parses");
    assert!(!dat.is_empty());
    let any_text = (0..dat.len()).any(|i| dat.text(i).is_some_and(|t| !t.is_empty()));
    assert!(any_text, "expected at least one non-empty dialog string");
}
