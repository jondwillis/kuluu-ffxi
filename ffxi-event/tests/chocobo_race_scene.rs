//! Chocobo Circuit (zone 70) event 210, the grandstand race: the zone block
//! polls until the server says the race is ready, then actor 17064058 runs the
//! race task that reads the s2c 0x069 data.
//! Skips without a retail DAT install, and on installs without the event.

use ffxi_dat::dmsg::StringDat;
use ffxi_dat::event_dat::{EventDat, ZONE_PLAYER_ACTOR};
use ffxi_event::vm::scene::EventPosition;
use ffxi_event::{ActorLookup, ChocoboRaceData, DialogRunner, DialogStep, EventCue, EventVm};
use std::sync::Arc;

const ZONE: u16 = 70;
const EVENT: u16 = 210;
/// The server starts the event with the race id twice and a filler value.
const PARAMS: [i32; 8] = [1, 1, 10, 0, 0, 0, 0, 0];
/// The update reply's last parameter: the race is ready to show.
const SHOWING: i32 = -5;
/// An actor the race task places before its first section.
const RACE_TASK_ACTOR: u32 = 0x0104_6026;
const START: EventPosition = EventPosition {
    x: -65_000,
    y: -14_000,
    z: -120_000,
    heading: 0,
};
const TICK_SECS: f32 = 0.1;
const MAX_STEPS: usize = 100_000;

const RECORD_LEN: usize = 12;
const CHOCOBOS: usize = 8;
const SECTIONS_PER_PACKET: usize = 16;
/// Chocobo n holds position 15 - 2n, four bits each.
const POSITIONS: [u8; 4] = [0xDF, 0x9B, 0x57, 0x13];
const TRIGGER_RACE_START: u8 = 0x20;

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

/// Eight chocobos that hold their positions for 32 sections, with a race
/// start on the first.
fn race() -> ChocoboRaceData {
    let data = ChocoboRaceData::default();
    data.set_params([CHOCOBOS as u8, 0, 0, 0, 0, 0, 0, 0x80]);
    let mut chocobo = [0u8; RECORD_LEN];
    chocobo[4..8].fill(0x60);
    data.copy_chocobos(0, &chocobo.repeat(CHOCOBOS));
    let mut section = [0u8; RECORD_LEN];
    section[..4].copy_from_slice(&POSITIONS);
    section[4..8].copy_from_slice(&POSITIONS);
    let mut sections = section.repeat(SECTIONS_PER_PACKET);
    data.copy_sections(SECTIONS_PER_PACKET as u8, &sections);
    sections[..4].fill(0);
    sections[11] = TRIGGER_RACE_START;
    data.copy_sections(0, &sections);
    data.copy_result(&[0x21, 0x43, 0x65, 0x87]);
    data.complete();
    data
}

#[test]
fn the_race_task_reads_the_race_and_the_event_ends() {
    let Some((dat, strings)) = load() else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let Some((block, _)) = EventVm::driving_block(&dat, ZONE_PLAYER_ACTOR, EVENT) else {
        eprintln!("skipped: the install has no zone {ZONE} event {EVENT}");
        return;
    };
    let data = race();
    let mut runner = DialogRunner::start_configured(
        block,
        EVENT,
        0,
        PARAMS.to_vec(),
        std::time::Duration::ZERO,
        |r| {
            r.attach_scene(dat.clone(), block.actor, START);
            r.set_current_zone(ZONE.into());
            r.set_chocobo_race_data(data.clone());
        },
    )
    .expect("the event starts");
    for (owner, ordinal) in EventVm::owner_blocks(&dat, EVENT) {
        if owner.actor != block.actor {
            runner.spawn_owner(owner, ordinal);
        }
    }

    let reply = [0, 0, 0, 0, 0, 0, 0, SHOWING];
    let mut placed_by_race_task = false;
    let mut step = runner.advance(None, &strings);
    let mut ended = false;
    for _ in 0..MAX_STEPS {
        runner.take_scene_actions();
        placed_by_race_task |= runner.take_cues().iter().any(|cue| {
            matches!(cue, EventCue::ActorPlace { actor, .. }
                if *actor == ActorLookup(RACE_TASK_ACTOR))
        });
        step = match step {
            DialogStep::Waiting => runner.tick(TICK_SECS, &strings),
            DialogStep::AwaitServerAck(_) => {
                runner.apply_pending_num(&reply);
                runner.ack_server(&strings)
            }
            DialogStep::Frame(_) => runner.advance(Some(0), &strings),
            DialogStep::Ended { .. } => {
                ended = true;
                break;
            }
            other => panic!("event {EVENT} stopped: {other:?}"),
        };
    }
    assert!(
        placed_by_race_task,
        "the race task did not start: {step:?} at {}",
        runner.exec_pointer()
    );
    assert!(
        ended,
        "the event did not end: opcode {:#04x} at {}",
        runner.current_opcode(),
        runner.exec_pointer()
    );
    // The event end drops a set only when the script read it.
    data.finish_event();
    assert_eq!(data.race_param(0), 0, "no script read the race data");
}
