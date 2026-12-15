//! Southern San d'Oria event 908 (Kipopo's handbag) closes with a fade to
//! black after the materials line. In the reference the screen stays black
//! for about 1.3 s, because 0x9A MUSICREADWAIT waits for the zone song to
//! load before the fade in (docs/music-read-wait-load-hold-20261214.json).

use ffxi_dat::dmsg::StringDat;
use ffxi_dat::event_dat::EventDat;
use ffxi_event::vm::scene::EventPosition;
use ffxi_event::{DialogRunner, DialogStep, EventCue, EventVm};
use std::sync::Arc;

const ZONE: u16 = 230;
const EVENT: u16 = 908;
const KIPOPO: u32 = 17719381;
const KIPOPO_INDEX: u16 = 85;
const TICK_SECS: f32 = 0.05;

fn load() -> Option<(Arc<EventDat>, StringDat)> {
    let root = ffxi_dat::archive::open_test_install()?;
    let event = root
        .resolve(ffxi_dat::event_locate::event_dat_file_id(ZONE))
        .ok()?;
    let dat = EventDat::parse(&std::fs::read(event.path_under(&root)).ok()?).ok()?;
    let text = root
        .resolve(ffxi_dat::zone_dat::string_dat_file_id(ZONE))
        .ok()?;
    let strings = StringDat::parse(&std::fs::read(text.path_under(&root)).ok()?).ok()?;
    Some((Arc::new(dat), strings))
}

/// The fade in follows the fade out by the closing WAIT plus the music load:
/// about 2.2 s in the reference capture. The event opens with its own fade
/// pair, so the test measures the last pair.
#[test]
fn the_closing_fade_holds_black_while_the_zone_song_loads() {
    let Some((dat, strings)) = load() else {
        eprintln!("SKIP: retail DAT unavailable");
        return;
    };
    let (block, _) = EventVm::driving_block(&dat, KIPOPO, EVENT).expect("Kipopo drives 908");
    let start = EventPosition {
        x: 0,
        y: 0,
        z: 0,
        heading: 0,
    };
    let mut runner = DialogRunner::start_configured(
        block,
        EVENT,
        KIPOPO_INDEX,
        vec![0; 8],
        std::time::Duration::ZERO,
        |r| {
            r.attach_scene(dat.clone(), block.actor, start);
            r.set_current_zone(ZONE.into());
        },
    )
    .expect("event starts");
    for (owner, ordinal) in EventVm::owner_blocks(&dat, EVENT) {
        if owner.actor != block.actor {
            runner.spawn_owner(owner, ordinal);
        }
    }
    let (mut now, mut fade_out, mut fade_in) = (0.0f32, None, None);
    let mut step = runner.advance(None, &strings);
    for _ in 0..20_000 {
        for cue in runner.take_cues() {
            if let EventCue::Scheduler { tag, .. } = cue {
                match &tag {
                    b"fdo1" => fade_out = Some(now),
                    b"fdi1" => fade_in = Some(now),
                    _ => {}
                }
            }
        }
        step = match step {
            DialogStep::Waiting => {
                now += TICK_SECS;
                runner.tick(TICK_SECS, &strings)
            }
            DialogStep::AwaitServerAck(_) => runner.ack_server(&strings),
            // Row 1 shows the torn patches and accepts the repair.
            DialogStep::Frame(frame) if !frame.choices.is_empty() => {
                runner.advance(Some(1), &strings)
            }
            DialogStep::Frame(_) => runner.advance(Some(0), &strings),
            _ => break,
        };
    }
    let fade_out = fade_out.expect("fdo1 after the materials line");
    let fade_in = fade_in.expect("fdi1 before the end");
    let black = fade_in - fade_out;
    assert!(
        (2.0..2.6).contains(&black),
        "fdo1 to fdi1 took {black:.2} s"
    );
}
