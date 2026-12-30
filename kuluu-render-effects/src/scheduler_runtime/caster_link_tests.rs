//! Caster-side blocking links (opcode 0x3C) in the flatten
//! (docs/survival-guide-departure-routine-hold-20261214.json).

use super::*;
use ffxi_dat::scheduler::{SchedulerStage, StageKind};

/// One authored record. `frame` stays 0: [`Scheduler`] stages carry their running frame, which
/// `scheduler` fills in from the delays.
pub(super) fn record(kind: StageKind, raw_type: u8, id: [u8; 4], delay: u16) -> TimedStage {
    TimedStage {
        frame: 0,
        stage: SchedulerStage {
            clock_window: None,
            hand_off_to: None,
            routine_call: 0,
            kind,
            raw_type,
            stage_words: 4,
            delay_frames: delay as i16,
            duration_frames: 0,
            id,
            max_loops: 0,
            transition_in: 0,
            transition_out: 0,
            model_transform: None,
            follow_points: None,
            screen_color: None,
            afterimage: None,
            actor_fade: None,
            idle_transition_time: None,
            flinch_duration: None,
            flinch_blend: None,
            knockback: None,
            defend_pose: None,
            model_visibility: None,
            look: None,
            death_motion_file_scope: None,
            actor_rotation: None,
            turn_toward_step_degrees: None,
            overlay: None,
            animation_mode: None,
            hand: None,
            spell_effect: None,
            light_multiplier: None,
            sound_range: None,
            control_flow: None,
            random_group: None,
            local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
            motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            random_gate_bit: None,
        },
    }
}

pub(super) fn end() -> TimedStage {
    let mut end = record(StageKind::Unknown, 0, [0; 4], 0);
    end.stage.stage_words = 2;
    end
}

pub(super) fn scheduler(name: [u8; 4], records: Vec<TimedStage>) -> Scheduler {
    let mut frame = 0;
    let stages = records
        .into_iter()
        .map(|mut t| {
            t.frame = frame;
            frame += t.stage.delay_u32();
            t
        })
        .collect();
    Scheduler { name, stages }
}

/// The departure shape: `main` links `shwh` with 0x3C (delay 2), then plays a sound and starts
/// `sub0`.
fn departure_main() -> Vec<Scheduler> {
    vec![
        scheduler(
            *b"main",
            vec![
                record(StageKind::BlockingSubRoutine, 0x3C, *b"shwh", 2),
                record(StageKind::Particle, 0x02, *b"snd0", 2),
                record(StageKind::SubRoutine, 0x03, *b"sub0", 0),
                end(),
            ],
        ),
        scheduler(
            *b"sub0",
            vec![record(StageKind::Particle, 0x02, *b"sh00", 0), end()],
        ),
    ]
}

/// A player skeleton's `shwh`: a nonblocking link to the 110-frame `eis4`, a one-frame step,
/// then a blocking 0x3B link to `wash`, whose only record waits 60 frames.
fn shwh_routines() -> Vec<Scheduler> {
    vec![
        scheduler(
            *b"shwh",
            vec![
                record(StageKind::SubRoutine, 0x03, *b"eis4", 0),
                record(StageKind::Particle, 0x02, *b"shot", 1),
                record(StageKind::BlockingSubRoutine, 0x3B, *b"wash", 0),
                end(),
            ],
        ),
        scheduler(
            *b"wash",
            vec![record(StageKind::MovementLock, 0x2E, [0; 4], 60), end()],
        ),
        scheduler(
            *b"eis4",
            vec![record(StageKind::MovementLock, 0x2E, [0; 4], 110), end()],
        ),
    ]
}

fn frame_of(active: &ActiveScheduler, id: &[u8; 4]) -> Option<u32> {
    active
        .stages
        .iter()
        .find(|t| &t.stage.id == id)
        .map(|t| t.frame)
}

/// `wash` ends its 60-frame wait in pass 61, is marked for disposal in pass 62 and destroyed in
/// pass 63. `shwh` then consumes its END in pass 63, is marked in 64 and destroyed in 65, so its
/// caller misses passes 2 to 64: 63 frames. The nonblocking `eis4` outlives `shwh` and does not
/// extend the hold.
#[test]
fn hold_counts_the_blocking_chain_and_both_disposal_passes() {
    let routines = shwh_routines();
    let lookup = RoutineLookup::new().with_dat(&routines);
    assert_eq!(
        routine_tasks::RoutineTasks::blocking_hold_frames(&lookup, *b"shwh"),
        Some(63)
    );
    assert_eq!(
        routine_tasks::RoutineTasks::blocking_hold_frames(&lookup, *b"none"),
        None
    );
}

#[test]
fn caster_link_inlines_the_child_and_holds_later_records() {
    let own = shwh_routines();
    let mut routines = departure_main();
    routines.extend(own.iter().cloned());
    let lookup = RoutineLookup::new().with_dat(&routines);
    let caster = RoutineLookup::new().with_dat(&own);
    let active = ActiveScheduler::from_routine_with_caster(&lookup, &caster, b"main")
        .expect("main flattens");
    assert_eq!(
        frame_of(&active, b"shot"),
        Some(0),
        "the child runs from frame 0"
    );
    assert_eq!(frame_of(&active, b"snd0"), Some(2 + 63));
    assert_eq!(frame_of(&active, b"sh00"), Some(4 + 63));
}

/// The routine's own file also holds a `shwh`, which looks first in `lookup`. The link still
/// runs the caster's `shwh` and holds for it, not for the file routine of the same name.
#[test]
fn caster_link_body_and_hold_come_from_the_caster_on_a_name_collision() {
    let own = shwh_routines();
    let mut routines = departure_main();
    routines.push(scheduler(
        *b"shwh",
        vec![record(StageKind::Particle, 0x02, *b"fshw", 0), end()],
    ));
    routines.extend(own.iter().cloned());
    let lookup = RoutineLookup::new().with_dat(&routines);
    let caster = RoutineLookup::new().with_dat(&own);
    let active = ActiveScheduler::from_routine_with_caster(&lookup, &caster, b"main")
        .expect("main flattens");
    assert_eq!(
        frame_of(&active, b"shot"),
        Some(0),
        "the caster's child runs"
    );
    assert_eq!(
        frame_of(&active, b"fshw"),
        None,
        "the file's routine does not"
    );
    assert_eq!(frame_of(&active, b"snd0"), Some(2 + 63));
    assert_eq!(frame_of(&active, b"sh00"), Some(4 + 63));
}

/// The departure's guide carries no `shwh`. The name stays unresolved even when the routine's
/// own file holds it, so nothing runs and nothing holds.
#[test]
fn a_caster_without_the_routine_runs_nothing_and_holds_nothing() {
    let mut routines = departure_main();
    routines.extend(shwh_routines());
    let lookup = RoutineLookup::new().with_dat(&routines);
    let empty = RoutineLookup::new();
    let active =
        ActiveScheduler::from_routine_with_caster(&lookup, &empty, b"main").expect("main flattens");
    assert_eq!(frame_of(&active, b"shwh"), None);
    assert_eq!(frame_of(&active, b"shot"), None);
    assert_eq!(frame_of(&active, b"snd0"), Some(2));
    assert_eq!(frame_of(&active, b"sh00"), Some(4));
}

/// Without a caster lookup the flatten keeps inlining a 0x3C child through every tier, unheld.
#[test]
fn without_a_caster_lookup_the_link_still_inlines_unheld() {
    let mut routines = departure_main();
    routines.extend(shwh_routines());
    let lookup = RoutineLookup::new().with_dat(&routines);
    let active = ActiveScheduler::from_routine(&lookup, b"main").expect("main flattens");
    assert_eq!(frame_of(&active, b"shot"), Some(0));
    assert_eq!(frame_of(&active, b"snd0"), Some(2));
}

fn read_dat(file_id: u32) -> Option<Vec<u8>> {
    let root = ffxi_dat::archive::open_test_install()?;
    let location = root.resolve(file_id).ok()?;
    std::fs::read(location.path_under(&root)).ok()
}

/// DAT 2922 (ROM/11/2.DAT) is the Survival Guide departure. Its `main` links `shwh` with 0x3C.
/// A Hume male caster (7072) carries `shwh`, which blocks on `wash` from ROM/0/0.DAT, so `sub0`
/// starts 63 frames after its authored frame 4. That start is then past the first update and takes
/// one update from `main`, which ends 2 frames short of 238 + 63. The guide that casts it in the
/// event carries no `shwh`, so there `main` keeps its authored frames.
#[test]
fn installed_departure_holds_main_only_for_a_caster_with_shwh() {
    const DEPARTURE_FILE: u32 = 2922;
    const HUME_M_ACTOR_FILE: u32 = 7072;
    let (Some(departure), Some(actor), Some(global)) = (
        read_dat(DEPARTURE_FILE),
        read_dat(HUME_M_ACTOR_FILE),
        read_dat(GLOBAL_EFFECT_DIR_FILE_ID),
    ) else {
        return;
    };
    let (departure, _, _) = parse_action_bytes(&departure);
    let (actor, _, _) = parse_action_bytes(&actor);
    let actor: HashMap<_, _> = actor
        .into_iter()
        .map(|s| (ffxi_dat::datid::DatId::from_name(&s.name), s))
        .collect();
    let (global, _, _) = parse_action_bytes(&global);
    let hume = RoutineLookup::new().with_actor(&actor);
    let lookup = RoutineLookup::new()
        .with_dat(&departure)
        .with_actor(&actor)
        .with_dat(&global);
    assert_eq!(
        routine_tasks::RoutineTasks::blocking_hold_frames(&lookup, *b"shwh"),
        Some(63)
    );
    let held = ActiveScheduler::from_routine_with_caster(&lookup, &hume, b"main")
        .expect("departure main flattens");
    assert_eq!(
        frame_of(&held, b"ho00"),
        Some(4 + 63),
        "sub0 waits for shwh"
    );
    assert_eq!(held.end_frame(), 238 - 2 + 63);

    let guide = RoutineLookup::new().with_dat(&departure).with_dat(&global);
    let unheld = ActiveScheduler::from_routine_with_caster(&guide, &RoutineLookup::new(), b"main")
        .expect("departure main flattens");
    assert_eq!(frame_of(&unheld, b"shwh"), None);
    assert_eq!(frame_of(&unheld, b"ho00"), Some(4));
    assert_eq!(unheld.end_frame(), 238);
}
