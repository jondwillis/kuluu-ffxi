use super::*;

/// `71 12` opens a number request; the runner reports it once, ticks stay
/// quiet, and the typed reply lands in the poll's operand (here
/// `Work_Zone[1]`, so it is the end parameter). Cancel reads as 0.
#[test]
fn a_text_input_request_resumes_with_the_reply() {
    let strings = empty_strings();
    let data = vec![
        0x71, 0x12, 0x00, 0x80, 0x01, 0x80, 0x71, 0x11, 0x01, 0x10, 0x21,
    ];
    let request = crate::EventTextInput {
        kind: crate::EventTextInputKind::Number,
        window: 1,
        max_len: 3,
    };
    let block = one_event_block(data, vec![0, 3]);
    let mut runner = DialogRunner::start(&block, 1, 0, vec![]).unwrap();
    assert_eq!(
        runner.advance(None, &strings),
        DialogStep::TextInput(request)
    );
    assert_eq!(runner.tick(1.0, &strings), DialogStep::Waiting);
    // The script reaches END on the reply; completion lands on the next tick.
    assert_eq!(
        runner.submit_text(Some("47"), &strings),
        DialogStep::Waiting
    );
    assert_eq!(
        runner.tick(0.0, &strings),
        DialogStep::Ended { end_para: 47 }
    );

    let mut runner = DialogRunner::start(&block, 1, 0, vec![]).unwrap();
    assert_eq!(
        runner.advance(None, &strings),
        DialogStep::TextInput(request)
    );
    assert_eq!(runner.cancel(&strings), DialogStep::Waiting);
    assert_eq!(
        runner.tick(0.0, &strings),
        DialogStep::Ended { end_para: 0 }
    );
}

/// `71 40` opens the list window; ticks stay quiet until the pick, which
/// lands the group id in the poll's second operand. Cancel stores zero.
#[test]
fn a_list_window_resumes_with_the_picked_record() {
    let strings = empty_strings();
    let data = vec![
        0x71, 0x40, 0x00, 0x80, 0x71, 0x41, 0x00, 0x10, 0x01, 0x10, 0x02, 0x10, 0x21,
    ];
    let block = one_event_block(data, vec![0]);
    let record = crate::ListSelection {
        slot: 1,
        group_id: 101,
        attributes: 0x0005_40C5,
    };
    for (pick, end_para) in [(Some(record), 101), (None, 0)] {
        let mut runner = DialogRunner::start(&block, 1, 0, vec![]).unwrap();
        assert_eq!(
            runner.answer_list(pick, &strings),
            DialogStep::Waiting,
            "no window is open yet"
        );
        assert_eq!(runner.advance(None, &strings), DialogStep::ListSelect);
        assert_eq!(runner.tick(1.0, &strings), DialogStep::Waiting);
        let step = match pick {
            Some(_) => runner.answer_list(pick, &strings),
            None => runner.cancel(&strings),
        };
        assert_eq!(step, DialogStep::Waiting);
        // The poll yields after its write, so END runs one tick later than after
        // a text reply.
        assert_eq!(runner.tick(0.0, &strings), DialogStep::Waiting);
        assert_eq!(runner.tick(0.0, &strings), DialogStep::Ended { end_para });
    }
}

/// `CC 10` / `CC 11` opens the zone window; ticks stay quiet until the pick,
/// which lands in the wait's operand (here `Work_Zone[1]`). Cancel stores 0.
#[test]
fn a_zone_window_resumes_with_the_picked_zone() {
    let strings = empty_strings();
    let data = vec![
        0xCC, 0x10, 0x00, 0x80, 0x01, 0x80, 0xCC, 0x11, 0x01, 0x10, 0x21,
    ];
    let block = one_event_block(data, vec![1, 0]);
    let picker = crate::AreaPicker {
        size: 1,
        belligerency: false,
    };
    for (pick, end_para) in [(Some(100), 100), (None, 0)] {
        let mut runner = DialogRunner::start(&block, 1, 0, vec![]).unwrap();
        assert_eq!(runner.advance(None, &strings), DialogStep::AreaPick(picker));
        assert!(runner.frame_displayed());
        assert_eq!(runner.tick(1.0, &strings), DialogStep::Waiting);
        let step = match pick {
            Some(zone) => runner.answer(Some(zone), &strings),
            None => runner.cancel(&strings),
        };
        assert_eq!(step, DialogStep::Waiting);
        assert_eq!(runner.tick(0.0, &strings), DialogStep::Ended { end_para });
    }
}
