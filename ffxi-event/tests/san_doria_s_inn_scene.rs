//! Southern San d'Oria [S] (zone 80) event 175, started with params 80 and 72.
//! Its 0x34 loads the scene map 230, the present-day Southern San d'Oria model,
//! and its 0x75 opens that map's inn interior, sub-area 329. Its 0xBA opcode places the local player at the inn
//! before a scripted walk. The placement must snap the player, so the walk
//! stays a drawn move from the place and never moves the real position from
//! the start pose.
//! Skips without a retail DAT install, and on installs without the event.

use ffxi_dat::dmsg::StringDat;
use ffxi_dat::event_dat::EventDat;
use ffxi_event::vm::scene::{EventPosition, SceneAction};
use ffxi_event::{ActorLookup, DialogRunner, DialogStep, EventCue, EventVm};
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

/// The scene map the event's 0x34 reads through its reference operand.
const SCENE_MAP: u16 = 230;
/// The inn interior the event's 0x75 reads through its reference operand.
const INN_SUB_AREA: u16 = 329;

/// Runs the event to its end the way a live host does and returns every
/// scene action and every cue in order.
fn run_scene(
    dat: &Arc<EventDat>,
    strings: &StringDat,
) -> Option<(Vec<SceneAction>, Vec<EventCue>)> {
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
    let mut cues = Vec::new();
    let mut step = runner.advance(None, strings);
    for _ in 0..MAX_STEPS {
        actions.extend(runner.take_scene_actions());
        cues.extend(runner.take_cues());
        step = match step {
            DialogStep::Waiting => runner.tick(0.1, strings),
            DialogStep::AwaitServerAck(_) => runner.ack_server(strings),
            DialogStep::Frame(_) => runner.advance(Some(0), strings),
            _ => {
                actions.extend(runner.take_scene_actions());
                cues.extend(runner.take_cues());
                return Some((actions, cues));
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
    let Some((actions, _)) = run_scene(&dat, &strings) else {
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

#[test]
fn the_scene_is_the_inn_interior_of_the_present_day_town_and_the_zone_comes_back() {
    let Some((dat, strings)) = load() else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let Some((_, cues)) = run_scene(&dat, &strings) else {
        eprintln!("skipped: the install has no zone {ZONE} event {EVENT}");
        return;
    };
    let maps: Vec<_> = cues
        .iter()
        .filter(|cue| {
            matches!(
                cue,
                EventCue::SceneMapLoad { .. } | EventCue::SceneSubArea { .. }
            )
        })
        .collect();
    assert_eq!(
        maps,
        [
            &EventCue::SceneMapLoad { map: SCENE_MAP },
            &EventCue::SceneSubArea {
                sub_area: INN_SUB_AREA
            },
            &EventCue::SceneMapLoad { map: ZONE }
        ]
    );
}

const MAYAKOV: u32 = 17_105_547;
const GINDAFF: u32 = 17_105_548;

/// The renderer hides the zone's spawns while a scene map is drawn, so the
/// event must show its actors. It also turns the player toward Mayakov after
/// the walk, with no placement of its own.
#[test]
fn the_event_shows_its_actors_and_turns_the_player_toward_mayakov() {
    let Some((dat, strings)) = load() else {
        eprintln!("skipped: no retail DAT install");
        return;
    };
    let Some((_, cues)) = run_scene(&dat, &strings) else {
        eprintln!("skipped: the install has no zone {ZONE} event {EVENT}");
        return;
    };
    let index_of = |want: &EventCue| cues.iter().position(|cue| cue == want);
    let map = index_of(&EventCue::SceneMapLoad { map: SCENE_MAP }).expect("scene map load");
    for npc in [MAYAKOV, GINDAFF] {
        let show = index_of(&EventCue::ActorHide {
            target: ActorLookup(npc),
            hide: false,
        });
        assert!(
            show.is_some_and(|show| show > map),
            "{npc} is shown after the scene map loads"
        );
    }
    assert!(cues.iter().any(|cue| matches!(
        cue,
        EventCue::ActorLookAt {
            actor: ActorLookup::LOCAL_PLAYER,
            target: ActorLookup(MAYAKOV),
            ..
        }
    )));
}
