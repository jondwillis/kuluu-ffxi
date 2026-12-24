//! Events that place and turn the local player, decoded from a retail install.
//! The expected places are the reference observations of
//! docs/event-vm-opcode-paired-implement-c399-w13-20261223.json.
//! Skips without a retail DAT install, and on installs without the event.

use ffxi_dat::dmsg::StringDat;
use ffxi_dat::event_dat::EventDat;
use ffxi_event::vm::scene::{EventPosition, SceneAction};
use ffxi_event::{DialogRunner, DialogStep, EventVm};
use std::sync::Arc;

const PLAYER_ID: u32 = 8;
const MAX_STEPS: usize = 4000;

/// Runs a player event to its end and returns every scene action in order, or
/// `None` without the install or the event.
fn run_scene(zone: u16, event: u16, start: EventPosition) -> Option<Vec<SceneAction>> {
    let root = ffxi_dat::archive::open_test_install()?;
    let loc = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(zone))
        .ok()?;
    let dat = Arc::new(EventDat::parse(&std::fs::read(loc.path_under(&root)).ok()?).ok()?);
    let sloc = root
        .resolve(ffxi_dat::zone_dat::string_dat_file_id(zone))
        .ok()?;
    let strings = StringDat::parse(&std::fs::read(sloc.path_under(&root)).ok()?).ok()?;
    let (block, _) = EventVm::driving_block(&dat, PLAYER_ID, event)?;
    let mut runner = DialogRunner::start_configured(
        block,
        event,
        0,
        vec![0; 8],
        std::time::Duration::ZERO,
        |r| {
            r.attach_scene(dat.clone(), block.actor, start);
            r.set_current_zone(zone.into());
        },
    )?;
    for (owner, ordinal) in EventVm::owner_blocks(&dat, event) {
        if owner.actor != block.actor {
            runner.spawn_owner(owner, ordinal);
        }
    }
    let mut actions = Vec::new();
    let mut step = runner.advance(None, &strings);
    for _ in 0..MAX_STEPS {
        actions.extend(runner.take_scene_actions());
        step = match step {
            DialogStep::Waiting => runner.tick(0.1, &strings),
            DialogStep::AwaitServerAck(_) => runner.ack_server(&strings),
            DialogStep::Frame(_) => runner.advance(Some(0), &strings),
            _ => {
                actions.extend(runner.take_scene_actions());
                return Some(actions);
            }
        };
    }
    panic!("event {event} did not end: {step:?}");
}

/// Upper Jeuno (zone 244) event 70 places the player with 0x36 before its
/// first walk.
#[test]
fn upper_jeuno_event_70_places_the_player_before_its_walk() {
    const START: EventPosition = EventPosition {
        x: 47_250,
        y: -5_000,
        z: -79_170,
        heading: 1000,
    };
    let Some(actions) = run_scene(244, 70, START) else {
        eprintln!("skipped: no retail DAT install or event");
        return;
    };
    let placed = EventPosition {
        x: -57_211,
        y: 8_199,
        z: 96_480,
        heading: START.heading,
    };
    assert_eq!(actions.first(), Some(&SceneAction::PlayerSnap(placed)));
}

/// Ru'Lude Gardens (zone 243) event 58 turns the player toward Wolfgang with
/// 0x4A, then walks it 0.5 yalm along the heading that 0x3A reads.
#[test]
fn rulude_event_58_walks_along_the_turned_heading() {
    const START: EventPosition = EventPosition {
        x: -29_563,
        y: 2_002,
        z: 66_483,
        heading: 2493,
    };
    let Some(actions) = run_scene(243, 58, START) else {
        eprintln!("skipped: no retail DAT install or event");
        return;
    };
    let walked = actions
        .iter()
        .filter_map(|action| match action {
            SceneAction::PlayerPosition(p) => Some(*p),
            _ => None,
        })
        .collect::<Vec<_>>();
    // The reference's first walk ends at -29.122, 66.249.
    assert!(
        walked
            .iter()
            .any(|p| (p.x + 29_122).abs() <= 100 && (p.z - 66_249).abs() <= 100),
        "no walk step reaches the reference point: {:?}",
        &walked[..walked.len().min(8)]
    );
}
