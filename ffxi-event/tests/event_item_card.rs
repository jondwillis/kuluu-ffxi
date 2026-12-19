//! Event item-information card requests from the pinned retail DATs: opcode
//! 0x93 opens the card for its item operand and a 0 operand closes it.
//! Event 1037 is the Temenos furnace result card (zone 37); event 6003 is the
//! Voidwatch Riftworn Pyxis reward menu (zone 126). Skips without a retail
//! DAT install.

use ffxi_dat::dmsg::StringDat;
use ffxi_dat::event_dat::EventDat;
use ffxi_event::vm::scene::EventPosition;
use ffxi_event::{DialogFrame, DialogRunner, DialogStep, EventVm};
use std::sync::Arc;

const TEMENOS: u16 = 37;
const TEMENOS_FURNACE: u32 = 16_929_280;
const TEMENOS_EVENT: u16 = 1037;
const QUFIM: u16 = 126;
const RIFTWORN_PYXIS: u32 = 17_293_811;
const PYXIS_EVENT: u16 = 6003;
const ALABASTER_CORE: u16 = 10_022;
const ANHUR_ROBE: u16 = 11_856;
const MAX_PARKS: usize = 200;

fn load(zone: u16) -> Option<(Arc<EventDat>, StringDat)> {
    let root = ffxi_dat::archive::open_test_install()?;
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(zone))
        .ok()?;
    let dat = EventDat::parse(&std::fs::read(loc.path_under(&root)).ok()?).ok()?;
    let sloc = root
        .resolve(ffxi_dat::zone_dat::string_dat_file_id(zone))
        .ok()?;
    let strings = StringDat::parse(&std::fs::read(sloc.path_under(&root)).ok()?).ok()?;
    Some((Arc::new(dat), strings))
}

fn start(
    dat: &Arc<EventDat>,
    zone: u16,
    actor: u32,
    event: u16,
    params: [i32; 8],
) -> Option<DialogRunner> {
    let (block, _) = EventVm::driving_block(dat, actor, event)?;
    let mut runner = DialogRunner::start_configured(
        block,
        event,
        (actor & 0xFFF) as u16,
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
            r.set_current_zone(zone.into());
        },
    )?;
    for (owner, ordinal) in EventVm::owner_blocks(dat, event) {
        if owner.actor != block.actor {
            runner.spawn_owner(owner, ordinal);
        }
    }
    Some(runner)
}

/// Advances to the next frame, stepping through waits.
fn next_frame(runner: &mut DialogRunner, choice: Option<u32>, strings: &StringDat) -> DialogFrame {
    let mut step = runner.advance(choice, strings);
    for _ in 0..MAX_PARKS {
        match step {
            DialogStep::Frame(frame) => return *frame,
            DialogStep::Waiting => step = runner.tick(0.5, strings),
            DialogStep::AwaitServerAck(_) => step = runner.ack_server(strings),
            other => panic!("event ended before a frame: {other:?}"),
        }
    }
    panic!("event stalled: {step:?}");
}

#[test]
fn temenos_furnace_1037_opens_the_alabaster_core_card_then_closes_it() {
    let Some((dat, strings)) = load(TEMENOS) else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let mut runner = start(
        &dat,
        TEMENOS,
        TEMENOS_FURNACE,
        TEMENOS_EVENT,
        [10018, 10019, 10022, 0, 0, 0, 0, 0],
    )
    .expect("the furnace owns event 1037");
    let frame = next_frame(&mut runner, None, &strings);
    assert_eq!(frame.item_card, Some(ALABASTER_CORE));
    assert!(
        frame.text.contains("Able to create {Item:2}."),
        "the result line is the furnace result: {:?}",
        frame.text
    );
    let after = runner.advance(Some(0), &strings);
    match after {
        DialogStep::Frame(frame) => {
            assert_eq!(
                frame.item_card, None,
                "the close opcode ran before the menu"
            );
        }
        DialogStep::Ended { .. } => {}
        other => panic!("unexpected step after the result line: {other:?}"),
    }
}

#[test]
fn pyxis_6003_anhur_robe_row_opens_its_item_card() {
    let Some((dat, strings)) = load(QUFIM) else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let mut runner = start(
        &dat,
        QUFIM,
        RIFTWORN_PYXIS,
        PYXIS_EVENT,
        [ANHUR_ROBE as i32, 4112, 0, 0, 0, 0, 0, 0],
    )
    .expect("the pyxis owns event 6003");
    let menu = next_frame(&mut runner, None, &strings);
    let row = menu
        .choices
        .iter()
        .position(|choice| choice.contains("{Item:0}"))
        .unwrap_or_else(|| panic!("no Anhur robe row in {:?}", menu.choices));
    let mut step = runner.advance(Some(row as u32), &strings);
    for _ in 0..MAX_PARKS {
        match step {
            DialogStep::Frame(frame) => {
                if frame.item_card == Some(ANHUR_ROBE) {
                    assert!(
                        frame.text.contains("Obtain this item?"),
                        "the card pairs with the obtain prompt: {:?}",
                        frame.text
                    );
                    return;
                }
                step = runner.advance(Some(0), &strings);
            }
            DialogStep::Waiting => step = runner.tick(0.5, &strings),
            DialogStep::AwaitServerAck(_) => step = runner.ack_server(&strings),
            other => panic!("event ended before the item card: {other:?}"),
        }
    }
    panic!("event 6003 never showed the Anhur robe card");
}
