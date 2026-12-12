//! Southern San d'Oria [S] (zone 80) event 175, started with params 80 and 72.
//! Its 0xBA opcode places the local player at the inn before a scripted walk.
//! The placement must snap the player, so the walk stays a drawn move from the
//! place and never moves the real position from the start pose.
//! Skips without a retail DAT install, and on installs without the event.

use ffxi_dat::dmsg::StringDat;
use ffxi_dat::event_dat::EventDat;
use ffxi_event::vm::scene::{EventPosition, SceneAction};
use ffxi_event::{DialogRunner, DialogStep, EventVm};
use std::sync::Arc;

const ZONE: u16 = 80;
const EVENT: u16 = 175;
const PLAYER_ID: u32 = 8;
const PARAMS: [i32; 8] = [80, 72, 0, 0, 0, 0, 0, 0];
/// A start pose in the plaza, far from the inn.
const START: EventPosition = EventPosition {
    x: 149_960,
    y: -2_000,
    z: 116_000,
    heading: 0,
};
/// The inn place the event's 0xBA names for the local player.
const INN_PLACE: EventPosition = EventPosition {
    x: 93_860,
    y: 0,
    z: 110_065,
    heading: 2800,
};
const MAX_STEPS: usize = 4000;

fn load() -> Option<(Arc<EventDat>, StringDat)> {
    let root = ffxi_dat::archive::open_test_install()?;
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(ZONE))
        .ok()?;
    let dat = EventDat::parse(&std::fs::read(loc.path_under(&root)).ok()?).ok()?;
    let sloc = root
        .resolve(ffxi_dat::zone_dat::string_dat_file_id(ZONE))
        .ok()?;
    let strings = StringDat::parse(&std::fs::read(sloc.path_under(&root)).ok()?).ok()?;
    Some((Arc::new(dat), strings))
}

/// Runs the event to its end the way a live host does and returns every
/// scene action in order.
fn scene_actions(dat: &Arc<EventDat>, strings: &StringDat) -> Option<Vec<SceneAction>> {
    let (block, _) = EventVm::driving_block(dat, PLAYER_ID, EVENT)?;
    let mut runner = DialogRunner::start_configured(
        block,
        EVENT,
        0,
        PARAMS.to_vec(),
        std::time::Duration::ZERO,
        |r| {
            r.attach_scene(dat.clone(), block.actor, START);
            r.set_current_zone(ZONE.into());
        },
    )?;
    for (owner, ordinal) in EventVm::owner_blocks(dat, EVENT) {
        if owner.actor != block.actor {
            runner.spawn_owner(owner, ordinal);
        }
    }
    let mut actions = Vec::new();
    let mut step = runner.advance(None, strings);
    for _ in 0..MAX_STEPS {
        actions.extend(runner.take_scene_actions());
        step = match step {
            DialogStep::Waiting => runner.tick(0.1, strings),
            DialogStep::AwaitServerAck(_) => runner.ack_server(strings),
            DialogStep::Frame(_) => runner.advance(Some(0), strings),
            _ => {
                actions.extend(runner.take_scene_actions());
                return Some(actions);
            }
        };
    }
    panic!("event {EVENT} did not end: {step:?}");
}

#[test]
fn the_inn_placement_snaps_the_player_before_the_walk() {
    let Some((dat, strings)) = load() else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let Some(actions) = scene_actions(&dat, &strings) else {
        eprintln!("skipped: the install has no zone {ZONE} event {EVENT}");
        return;
    };
    let first = actions.first().expect("the event moves the player");
    assert_eq!(
        *first,
        SceneAction::PlayerSnap(INN_PLACE),
        "the inn placement comes before any player move"
    );
    let near_start = actions.iter().any(|action| match action {
        SceneAction::PlayerPosition(p) | SceneAction::PlayerSnap(p) => {
            (p.x - START.x).abs() < 20_000
        }
        _ => false,
    });
    assert!(!near_start, "no player move runs from the start pose");
}
