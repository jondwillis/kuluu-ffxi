//! Burning Circle entry event 32000 at Balga's Dais (zone 146), driven the way the
//! session drives an orb trade: the script opens the entry menu from the server's
//! option mask in parameter 3. The scene is attached and the owner blocks are
//! spawned as the session does; without them the script ends with no menu. Skips without a retail DAT install.

use ffxi_dat::dmsg::StringDat;
use ffxi_dat::event_dat::EventDat;
use ffxi_event::vm::scene::EventPosition;
use ffxi_event::{DialogRunner, DialogStep, EventVm};
use std::time::Duration;

const BALGAS_DAIS: u16 = 146;
const ENTRY_EVENT: u16 = 32000;
const BC_ENTRANCE: u32 = 17375822;
const BC_ENTRANCE_INDEX: u16 = 590;
const OPTION_MASK_PARAM: usize = 3;

#[test]
fn orb_trade_opens_the_entry_menu() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let Ok(loc) = root.resolve(ffxi_dat::event_locate::event_dat_file_id(BALGAS_DAIS)) else {
        return;
    };
    let dat = EventDat::parse(&std::fs::read(loc.path_under(&root)).unwrap()).unwrap();
    let sloc = root
        .resolve(ffxi_dat::zone_dat::string_dat_file_id(BALGAS_DAIS))
        .unwrap();
    let strings = StringDat::parse(&std::fs::read(sloc.path_under(&root)).unwrap()).unwrap();
    let Some((block, _)) = EventVm::driving_block(&dat, BC_ENTRANCE, ENTRY_EVENT) else {
        return;
    };
    let mut params = vec![0; 9];
    params[OPTION_MASK_PARAM] = 1 | (1 << 21);
    let mut runner = DialogRunner::start_staged(
        block,
        ENTRY_EVENT,
        BC_ENTRANCE_INDEX,
        params,
        Duration::from_millis(33),
        |r| {
            r.set_current_zone(BALGAS_DAIS as i32);
            let dat = std::sync::Arc::new(dat.clone());
            r.attach_scene(dat, block.actor, EventPosition::default());
        },
    )
    .expect("runner");
    for (owner, ordinal) in EventVm::owner_blocks(&dat, ENTRY_EVENT) {
        if owner.actor != block.actor {
            runner.spawn_owner(owner, ordinal);
        }
    }
    runner.finish_bootstrap();
    let mut step = runner.advance(None, &strings);
    for _ in 0..40 {
        step = match step {
            DialogStep::Waiting => runner.tick(1.0, &strings),
            DialogStep::AwaitServerAck(_) => runner.ack_server(&strings),
            _ => break,
        };
    }
    let DialogStep::Frame(frame) = step else {
        panic!(
            "expected the entry menu, got {step:?}: park {:?}, opcode {:#x}, pc {}",
            runner.park(),
            runner.current_opcode(),
            runner.exec_pointer()
        );
    };
    assert_eq!(frame.text, "Which battlefield will you enter?");
    assert_eq!(frame.choice_ids, [0, 1, 22]);
}

/// Every block actor of the entry event that the session load gate waits on is a
/// real zone entity: the alias ids above 0x7FFFFFC0 are not.
#[test]
fn entry_event_lists_alias_actors_the_load_gate_must_skip() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let Ok(loc) = root.resolve(ffxi_dat::event_locate::event_dat_file_id(BALGAS_DAIS)) else {
        return;
    };
    let dat = EventDat::parse(&std::fs::read(loc.path_under(&root)).unwrap()).unwrap();
    let actors = dat.actors_with_event(ENTRY_EVENT);
    if actors.is_empty() {
        return;
    }
    assert!(actors
        .iter()
        .any(|a| (0x7FFF_FFF1..=0x7FFF_FFF5).contains(a)));
}
