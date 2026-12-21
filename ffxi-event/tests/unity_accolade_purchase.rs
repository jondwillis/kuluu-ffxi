//! Unity Concord accolade purchase (zone 230 Urbiolaine, event 3529): the
//! warning line before the "Buy a scroll of Instant Warp?" confirm holds
//! until one advance (kuluu-next-yxn4.121, yxn4.42). Skips without a retail
//! DAT install.

use ffxi_dat::dmsg::{SegmentWait, StringDat};
use ffxi_dat::event_dat::EventDat;
use ffxi_event::vm::scene::EventPosition;
use ffxi_event::{DialogFrame, DialogRunner, DialogStep, EventVm};
use std::sync::Arc;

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

const SOUTHERN_SAN_DORIA: u16 = 230;
const URBIOLAINE: u32 = 17_719_643;
const UNITY_MEMBER_EVENT: u16 = 3529;
const ITEMS_ROW: u32 = 4;

#[test]
fn accolade_purchase_warning_line_holds_for_one_advance() {
    let Some((dat, strings)) = load(SOUTHERN_SAN_DORIA) else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let mut runner = start(
        &dat,
        SOUTHERN_SAN_DORIA,
        URBIOLAINE,
        UNITY_MEMBER_EVENT,
        [0, 1, 5000, 100_000, 0, 0, 0, 0],
    )
    .expect("Urbiolaine owns event 3529");
    let greeting = next_frame(&mut runner, None, &strings);
    assert_eq!(greeting.text, "What do you want?");
    let actions = next_frame(&mut runner, None, &strings);
    assert!(actions.choices.len() > ITEMS_ROW as usize, "{actions:?}");
    let list = next_frame(&mut runner, Some(ITEMS_ROW), &strings);
    assert!(list.text.starts_with("Which?"), "{:?}", list.text);
    // The server answers the item selection with its own update; the
    // warning line opens once that reply arrives.
    let mut step = runner.advance(Some(1), &strings);
    for _ in 0..MAX_PARKS {
        match step {
            DialogStep::AwaitServerAck(_) => {
                runner.apply_pending_num(&[1, 1, 0, 0, 0, 0, 0, 1]);
                step = runner.ack_server(&strings);
            }
            DialogStep::Waiting => step = runner.tick(0.5, &strings),
            _ => break,
        }
    }
    let DialogStep::Frame(warning) = step else {
        panic!("the warning line follows the item selection: {step:?}");
    };
    assert!(
        warning.text.starts_with("Wow, are you sure"),
        "{:?}",
        warning.text
    );
    assert!(warning.choices.is_empty(), "no menu opens with the warning");
    assert_eq!(warning.wait(), SegmentWait::Confirm);
    assert_eq!(runner.tick(5.0, &strings), DialogStep::Waiting);
    let next = next_frame(&mut runner, None, &strings);
    assert_ne!(
        next.text, warning.text,
        "one advance moves past the warning"
    );
}
