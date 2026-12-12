//! Home Point event 8700 in Bastok Markets, as the pinned reference presents it
//! (docs/event-homepoint-live-observations.json): the script, not the client,
//! names each selection's opening row, and lines without a continue-prompt code
//! do not hold for input. Skips without a retail DAT install, and on installs
//! whose event lacks the four-row menu.

use ffxi_dat::dmsg::{DialogPrompt, StringDat};
use ffxi_dat::event_dat::EventDat;
use ffxi_event::{DialogFrame, DialogRunner, DialogStep};

const BASTOK_MARKETS: u16 = 235;
const HOME_POINT_EVENT: u16 = 8700;
/// Server parameters of a first touch: registration flag set, Home Point index 11.
const FIRST_TOUCH_PARAMS: [i32; 8] = [1, 2048, 0, 0, 0, 10, 4095, 65547];
const SET_ROW_LABEL: &str = "Set this as your home point.";
const CONFIRM_PROMPT: &str = "Set this as current home point?";
const SET_ROW: u32 = 1;
const YES_ROW: u32 = 0;
const NO_ROW: u32 = 1;
const MAX_PARKS: usize = 40;

fn load() -> Option<(EventDat, StringDat)> {
    let root = ffxi_dat::archive::open_test_install()?;
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(BASTOK_MARKETS))
        .ok()?;
    let dat = EventDat::parse(&std::fs::read(loc.path_under(&root)).ok()?).ok()?;
    let sloc = root
        .resolve(ffxi_dat::zone_dat::string_dat_file_id(BASTOK_MARKETS))
        .ok()?;
    let strings = StringDat::parse(&std::fs::read(sloc.path_under(&root)).ok()?).ok()?;
    Some((dat, strings))
}

/// Advances to the next frame or terminal step, acknowledging server tags and
/// expiring timed waits the way a live host would.
fn next(runner: &mut DialogRunner, choice: Option<u32>, strings: &StringDat) -> DialogStep {
    let mut step = runner.advance(choice, strings);
    for _ in 0..MAX_PARKS {
        step = match step {
            DialogStep::Waiting => runner.tick(3600.0, strings),
            DialogStep::AwaitServerAck(_) => runner.ack_server(strings),
            other => return other,
        };
    }
    panic!("home point event stalled: {step:?}");
}

fn frame(step: DialogStep) -> DialogFrame {
    match step {
        DialogStep::Frame(frame) => *frame,
        other => panic!("expected a frame, got {other:?}"),
    }
}

/// Runs past message frames to the next selection.
fn next_selection(
    runner: &mut DialogRunner,
    choice: Option<u32>,
    strings: &StringDat,
) -> (Vec<DialogFrame>, DialogFrame) {
    let mut messages = Vec::new();
    let mut current = frame(next(runner, choice, strings));
    while current.choices.is_empty() {
        messages.push(current);
        current = frame(next(runner, None, strings));
    }
    (messages, current)
}

#[test]
fn the_script_names_each_selection_opening_row() {
    let Some((dat, strings)) = load() else {
        return;
    };
    let block = dat
        .blocks
        .iter()
        .find(|b| b.event_entry_exact(HOME_POINT_EVENT).is_some())
        .expect("a block owns the home point event");
    let mut runner =
        DialogRunner::start(block, HOME_POINT_EVENT, 0, FIRST_TOUCH_PARAMS.to_vec()).unwrap();

    let (opening, menu) = next_selection(&mut runner, None, &strings);
    if menu.choices.get(SET_ROW as usize).map(String::as_str) != Some(SET_ROW_LABEL) {
        return;
    }
    assert_eq!(menu.default_choice, 0, "the menu opens on its first row");
    for _ in 0..5 {
        assert_eq!(
            runner.tick(1.0 / 30.0, &strings),
            DialogStep::Waiting,
            "an open selection is not handed to the host again"
        );
    }
    assert_eq!(
        opening.first().map(|f| f.prompt),
        Some(DialogPrompt::Manual),
        "the registration message holds for input"
    );
    assert_eq!(
        opening.last().map(|f| f.prompt),
        Some(DialogPrompt::Unprompted),
        "the line before the menu does not hold for input"
    );

    let (lines, confirm) = next_selection(&mut runner, Some(SET_ROW), &strings);
    assert_eq!(confirm.text, CONFIRM_PROMPT);
    assert_eq!(
        confirm.default_choice, NO_ROW,
        "the confirmation opens on No"
    );
    assert!(
        lines.iter().all(|f| f.prompt == DialogPrompt::Unprompted),
        "the lines before the confirmation do not hold for input"
    );

    let (_, menu) = next_selection(&mut runner, Some(NO_ROW), &strings);
    assert_eq!(
        menu.default_choice, SET_ROW,
        "declining reopens the menu on the row just declined"
    );

    let (_, confirm) = next_selection(&mut runner, Some(SET_ROW), &strings);
    assert_eq!(confirm.default_choice, NO_ROW);
    assert_eq!(
        next(&mut runner, Some(YES_ROW), &strings),
        DialogStep::Ended { end_para: 1 }
    );
}
