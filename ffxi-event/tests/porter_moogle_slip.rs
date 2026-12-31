//! Porter Moogle event 874 in Northern San d'Oria (zone 231), started by a
//! trade of Moogle storage slip 01. The server passes the slip's stored-item
//! mask in params 0 to 5 and the slip index in param 7. The script counts the
//! stored items through a slip list that a request task registers, and hides
//! "Retrieve an item." when the count is zero. Skips without a retail DAT
//! install.

use ffxi_dat::dmsg::StringDat;
use ffxi_dat::event_dat::EventDat;
use ffxi_event::vm::scene::EventPosition;
use ffxi_event::{DialogFrame, DialogRunner, DialogStep, EventVm};
use std::sync::Arc;

const NORTHERN_SAN_DORIA: u16 = 231;
const PORTER_MOOGLE: u32 = 17_723_669;
const SLIP_TRADE_EVENT: u16 = 874;
/// Slip 01 with its first item (Ares' mask) stored.
const STORED_SLIP_01: [i32; 8] = [1, 0, 0, 0, 0, 0, 0, 0];
const EMPTY_SLIP_01: [i32; 8] = [0; 8];
/// Ares' mask, the first item of slip 01.
const ARES_MASK: u16 = 16_084;
const RETRIEVE_ROW: &str = "Retrieve an item.";
const CONFIRM_ROW: &str = "Confirm storable items.";
const MAX_PARKS: usize = 200;

fn load() -> Option<(Arc<EventDat>, StringDat)> {
    let root = ffxi_dat::archive::open_test_install()?;
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(
            NORTHERN_SAN_DORIA,
        ))
        .ok()?;
    let dat = EventDat::parse(&std::fs::read(loc.path_under(&root)).ok()?).ok()?;
    let sloc = root
        .resolve(ffxi_dat::zone_dat::string_dat_file_id(NORTHERN_SAN_DORIA))
        .ok()?;
    let strings = StringDat::parse(&std::fs::read(sloc.path_under(&root)).ok()?).ok()?;
    Some((Arc::new(dat), strings))
}

/// Starts the event the way a live host does, with every participating
/// actor spawned.
fn start(dat: &Arc<EventDat>, params: [i32; 8]) -> Option<DialogRunner> {
    let (block, _) = EventVm::driving_block(dat, PORTER_MOOGLE, SLIP_TRADE_EVENT)?;
    let mut runner = DialogRunner::start_configured(
        block,
        SLIP_TRADE_EVENT,
        (PORTER_MOOGLE & 0xFFF) as u16,
        params.to_vec(),
        std::time::Duration::ZERO,
        |r| {
            r.attach_scene(
                dat.clone(),
                block.actor,
                EventPosition {
                    x: 0,
                    y: 0,
                    z: 0,
                    heading: 0,
                },
            );
            r.set_current_zone(NORTHERN_SAN_DORIA.into());
        },
    )?;
    for (owner, ordinal) in EventVm::owner_blocks(dat, SLIP_TRADE_EVENT) {
        if owner.actor != block.actor {
            runner.spawn_owner(owner, ordinal);
        }
    }
    Some(runner)
}

/// Runs to the next frame with a menu, past message frames.
fn next_menu(runner: &mut DialogRunner, choice: Option<u32>, strings: &StringDat) -> DialogFrame {
    let mut step = runner.advance(choice, strings);
    for _ in 0..MAX_PARKS {
        step = match step {
            DialogStep::Frame(frame) if frame.choices.len() > 1 => return *frame,
            DialogStep::Frame(_) => runner.advance(Some(0), strings),
            DialogStep::Waiting => runner.tick(0.5, strings),
            DialogStep::AwaitServerAck(_) => runner.ack_server(strings),
            other => panic!("event {SLIP_TRADE_EVENT} ended before a menu: {other:?}"),
        };
    }
    panic!("event {SLIP_TRADE_EVENT} stalled: {step:?}");
}

#[test]
fn a_stored_slip_opens_the_three_row_menu() {
    let Some((dat, strings)) = load() else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let mut runner = start(&dat, STORED_SLIP_01).expect("the porter owns event 874");
    let menu = next_menu(&mut runner, None, &strings);
    assert_eq!(
        menu.choices,
        [RETRIEVE_ROW, CONFIRM_ROW, "Nothing."],
        "a slip with a stored item offers retrieval first"
    );
}

#[test]
fn an_empty_slip_hides_the_retrieve_row() {
    let Some((dat, strings)) = load() else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let mut runner = start(&dat, EMPTY_SLIP_01).expect("the porter owns event 874");
    let menu = next_menu(&mut runner, None, &strings);
    assert!(
        !menu.choices.iter().any(|row| row == RETRIEVE_ROW),
        "nothing stored, nothing to retrieve: {:?}",
        menu.choices
    );
}

#[test]
fn the_storable_list_of_slip_01_has_eleven_pages() {
    let Some((dat, strings)) = load() else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let mut runner = start(&dat, STORED_SLIP_01).expect("the porter owns event 874");
    let menu = next_menu(&mut runner, None, &strings);
    let confirm = menu
        .choices
        .iter()
        .position(|row| row == CONFIRM_ROW)
        .expect("the menu offers the storable list");
    let list = next_menu(&mut runner, Some(confirm as u32), &strings);
    assert!(
        list.text.contains("(p. {Num:16}/{Num:17})"),
        "{:?}",
        list.text
    );
    assert_eq!(
        list.params.get(16..18),
        Some(&[1, 11][..]),
        "168 storable items, 16 to a page"
    );
}

#[test]
fn the_retrieve_and_storable_lists_carry_an_item_on_each_item_row() {
    let Some((dat, strings)) = load() else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let mut runner = start(&dat, STORED_SLIP_01).expect("the porter owns event 874");
    let menu = next_menu(&mut runner, None, &strings);
    assert!(
        menu.item_rows.is_empty(),
        "the three-row menu names no item"
    );
    let retrieve = next_menu(&mut runner, Some(0), &strings);
    assert_eq!(
        retrieve
            .item_rows
            .iter()
            .map(|row| row.map(|row| row.item))
            .collect::<Vec<_>>(),
        [Some(ARES_MASK), None],
        "the stored item has a card; Cancel has none"
    );

    let mut runner = start(&dat, STORED_SLIP_01).expect("the porter owns event 874");
    let _ = next_menu(&mut runner, None, &strings);
    let storable = next_menu(&mut runner, Some(1), &strings);
    assert_eq!(storable.item_rows.len(), storable.choices.len());
    assert_eq!(storable.item_rows[0].map(|row| row.item), Some(ARES_MASK));
    assert_eq!(storable.item_rows.iter().flatten().count(), 16);
    assert_eq!(
        storable.item_rows[16..],
        [None, None],
        "Next page and Cancel"
    );
}
