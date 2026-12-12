//! The chocobo naming word list (zone 230 event 823, dialog 10699): each row
//! names its own message parameter, and the parameters hold the word indices
//! of the chosen category (docs/chocobo-naming-escape-logout-observations-20261205-w17.json).
//! Skips without a retail DAT install (set FFXI_DAT_PATH).

use ffxi_dat::dmsg::StringDat;
use ffxi_dat::event_dat::EventDat;
use ffxi_event::{DialogFrame, DialogRunner, DialogStep};

const SOUTHERN_SAN_DORIA: u16 = 230;
const TRAINER_ACTOR: u32 = 17719570;
const TRAINER_EVENT: u16 = 823;
const NAME_YOUR_CHOCOBO_ROW: u32 = 2;
const THREE_LETTER_ROW: u32 = 2;
const MAX_STEPS: usize = 200;

#[test]
fn the_three_letter_word_rows_name_parameters_zero_to_five() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let Ok(loc) = root.resolve(ffxi_dat::event_locate::event_dat_file_id(
        SOUTHERN_SAN_DORIA,
    )) else {
        return;
    };
    let dat = EventDat::parse(&std::fs::read(loc.path_under(&root)).unwrap()).unwrap();
    let sloc = root
        .resolve(ffxi_dat::zone_dat::string_dat_file_id(SOUTHERN_SAN_DORIA))
        .unwrap();
    let strings = StringDat::parse(&std::fs::read(sloc.path_under(&root)).unwrap()).unwrap();
    let Some(block) = dat
        .blocks
        .iter()
        .find(|b| b.actor == TRAINER_ACTOR && b.event_entry_exact(TRAINER_EVENT).is_some())
    else {
        return;
    };
    let mut runner = DialogRunner::start(block, TRAINER_EVENT, 0, vec![0; 8]).unwrap();
    let mut step = runner.advance(None, &strings);
    let mut list: Option<DialogFrame> = None;
    for _ in 0..MAX_STEPS {
        step = match step {
            DialogStep::Waiting => runner.tick(3600.0, &strings),
            DialogStep::AwaitServerAck(_) => runner.ack_server(&strings),
            DialogStep::Frame(frame) => {
                if frame.text.starts_with("Choose a word.") {
                    list = Some(*frame);
                    break;
                }
                let choice = if frame.choices.is_empty() {
                    None
                } else if frame.text.starts_with("What would you like") {
                    Some(NAME_YOUR_CHOCOBO_ROW)
                } else {
                    Some(THREE_LETTER_ROW)
                };
                runner.advance(choice, &strings)
            }
            other => panic!("event ended before the word list: {other:?}"),
        };
    }
    let list = list.expect("the word list opened");
    assert!(list.text.contains("{ChocoboName:0}"), "{:?}", list.text);
    assert_eq!(
        list.string_slots[0], "???",
        "the naming event stores ??? in slot 0 before the first word"
    );
    assert_eq!(
        &list.choices[..6],
        [
            "{NamingWord:0}",
            "{NamingWord:1}",
            "{NamingWord:2}",
            "{NamingWord:3}",
            "{NamingWord:4}",
            "{NamingWord:5}",
        ]
    );
    assert_eq!(&list.params[..6], [12, 13, 14, 15, 16, 17]);
    let words =
        ffxi_dat::MenuTextTable::open_from_root(&root, ffxi_dat::menu_text::NAMING_WORD_FILE_ID);
    let first_rows: Vec<_> = list.params[..3]
        .iter()
        .map(|&index| words.get(index as u16))
        .collect();
    assert_eq!(first_rows, [Some("Ace"), Some("Air"), Some("Aki")]);
}
