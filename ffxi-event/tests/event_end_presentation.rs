//! Event-end presentation on real DATs: Archanne event 10007 fades to black and
//! keeps it past the end (kuluu-next-yxn4.89), and Beaucedine Glacier event 151
//! advances its lines on their own timers (kuluu-next-yxn4.93). Skips without a
//! retail DAT install.

use ffxi_dat::dmsg::{SegmentWait, StringDat, TICKS_PER_SECOND};
use ffxi_dat::event_dat::EventDat;
use ffxi_event::vm::scene::EventPosition;
use ffxi_event::{DialogRunner, DialogStep, EventCue, EventVm, SCHEDULER_FADE_DAT_ID};
use std::sync::Arc;

const MAX_STEPS: usize = 4000;
const TICK_SECS: f32 = 0.1;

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

fn start(dat: &Arc<EventDat>, zone: u16, actor: u32, event: u16, params: [i32; 8]) -> DialogRunner {
    let (block, _) = EventVm::driving_block(dat, actor, event).expect("event block");
    let mut runner = DialogRunner::start_configured(
        block,
        event,
        (actor & 0xFFF) as u16,
        params.to_vec(),
        std::time::Duration::ZERO,
        |r| {
            let origin = EventPosition {
                x: 0,
                y: 0,
                z: 0,
                heading: 0,
            };
            r.attach_scene(dat.clone(), block.actor, origin);
            r.set_current_zone(zone.into());
        },
    )
    .expect("event starts");
    for (owner, ordinal) in EventVm::owner_blocks(dat, event) {
        if owner.actor != block.actor {
            runner.spawn_owner(owner, ordinal);
        }
    }
    runner
}

const BEAUCEDINE: u16 = 111;
const ZONE_PLAYER: u32 = 0x7FFF_FFF0;
const MIRROR_EVENT: u16 = 151;

/// Every line of the scene is a `7F 35` segment: it advances after its own
/// seconds with no input, and a confirm also advances it.
#[test]
fn beaucedine_mirror_scene_lines_are_timed() {
    let Some((dat, strings)) = load(BEAUCEDINE) else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let mut runner = start(&dat, BEAUCEDINE, ZONE_PLAYER, MIRROR_EVENT, [0; 8]);
    let mut waits: Vec<Vec<SegmentWait>> = Vec::new();
    let mut step = runner.advance(None, &strings);
    for _ in 0..MAX_STEPS {
        step = match step {
            DialogStep::Frame(frame) => {
                waits.push(frame.segments.iter().map(|s| s.wait).collect());
                runner.advance(None, &strings)
            }
            DialogStep::Waiting => runner.tick(TICK_SECS, &strings),
            DialogStep::AwaitServerAck(_) => runner.ack_server(&strings),
            DialogStep::Ended { .. } => break,
            other => panic!("unexpected step {other:?}"),
        };
    }
    let seconds = |n: u32| vec![SegmentWait::TicksOrConfirm(n * TICKS_PER_SECOND)];
    assert_eq!(
        waits,
        [4, 4, 4, 4, 4, 2, 2].map(seconds),
        "seven timed lines"
    );
}

const RULUDE_GARDENS: u16 = 243;
const ARCHANNE: u32 = 17_772_665;
const ARCHANNE_EVENT: u16 = 10007;
/// Event work slots 2..8 hold the hide masks of categories 0..5; this leaves
/// only category 2 on offer.
const ONE_CATEGORY: [i32; 8] = [-2, -2, 0, -2, -2, -2, 0, 100];
const PAID_ROW: u32 = 1;
/// The update reply p0: nonzero takes the fade path.
const PAID_REPLY: [i32; 8] = [1, 0, 0, 0, 0, 0, 0, 0];

#[test]
fn archanne_paid_row_fades_out_and_keeps_the_screen() {
    let Some((dat, strings)) = load(RULUDE_GARDENS) else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let mut runner = start(&dat, RULUDE_GARDENS, ARCHANNE, ARCHANNE_EVENT, ONE_CATEGORY);
    let mut cues = Vec::new();
    let mut step = runner.advance(None, &strings);
    let mut ended = false;
    for _ in 0..MAX_STEPS {
        cues.extend(runner.take_cues());
        step = match step {
            DialogStep::Frame(frame) => {
                let choice = (!frame.choices.is_empty()).then_some(PAID_ROW);
                runner.advance(choice, &strings)
            }
            DialogStep::Waiting => runner.tick(TICK_SECS, &strings),
            DialogStep::AwaitServerAck(_) => {
                runner.apply_pending_num(&PAID_REPLY);
                runner.ack_server(&strings)
            }
            DialogStep::Ended { .. } => {
                ended = true;
                break;
            }
            other => panic!("unexpected step {other:?}"),
        };
    }
    cues.extend(runner.take_cues());
    assert!(ended, "the event ends");

    let fade = cues.iter().position(|cue| {
        matches!(cue, EventCue::Scheduler { dat_id, tag, .. }
            if *dat_id == SCHEDULER_FADE_DAT_ID && tag == b"fdo1")
    });
    let keep = cues
        .iter()
        .position(|cue| *cue == EventCue::PresentationKeep);
    assert!(fade.is_some() && fade < keep, "fade then keep: {cues:?}");
}
