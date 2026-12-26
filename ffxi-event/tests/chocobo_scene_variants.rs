//! The chocobo report scene draws 0x13 into work 0x4B and prints one of two
//! activity lines by it (zone 230 event 823, offset 25621 of the trainer's
//! block). Skips without a retail DAT install (set FFXI_DAT_PATH).

use ffxi_dat::dmsg::StringDat;
use ffxi_dat::event_dat::EventDat;
use ffxi_event::{DialogRunner, DialogStep};

const SOUTHERN_SAN_DORIA: u16 = 230;
const TRAINER_ACTOR: u32 = 17719570;
const TRAINER_EVENT: u16 = 823;
/// The first `13 4b00 0c80` of the block, which event 823 reaches through its
/// menus. The test enters there under an event id the block does not use.
const RANDOM_SITE: u16 = 25621;
const RANDOM_SITE_EVENT: u16 = 9999;
const MAX_STEPS: usize = 200;

fn first_line(dat: &EventDat, strings: &StringDat, seed: u64) -> String {
    let mut block = dat
        .blocks
        .iter()
        .find(|b| b.actor == TRAINER_ACTOR && b.event_entry_exact(TRAINER_EVENT).is_some())
        .expect("the trainer runs 823")
        .clone();
    let site = usize::from(RANDOM_SITE);
    assert_eq!(
        &block.event_data[site..site + 5],
        [0x13, 0x4b, 0x00, 0x0c, 0x80],
        "the install still draws here"
    );
    block.event_ids.push(RANDOM_SITE_EVENT);
    block.event_offsets.push(RANDOM_SITE);
    let mut runner = DialogRunner::start(&block, RANDOM_SITE_EVENT, 0, vec![0; 8]).unwrap();
    runner.seed_random(seed);
    let mut step = runner.advance(None, strings);
    for _ in 0..MAX_STEPS {
        step = match step {
            DialogStep::Waiting => runner.tick(1.0, strings),
            DialogStep::Frame(frame) => return frame.text,
            other => panic!("event ended before the activity line: {other:?}"),
        };
    }
    panic!("no activity line");
}

#[test]
fn two_seeds_give_two_activity_lines() {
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
    // Seed 2 draws 0 and seed 0 draws 1.
    let drew_zero = first_line(&dat, &strings, 2);
    let drew_one = first_line(&dat, &strings, 0);
    assert!(
        drew_zero.contains("is completely absorbed in its current activities."),
        "{drew_zero:?}"
    );
    assert!(
        drew_one.contains("appears to be very happy."),
        "{drew_one:?}"
    );
}
