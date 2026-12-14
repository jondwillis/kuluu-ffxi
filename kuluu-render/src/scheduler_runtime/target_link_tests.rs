//! Target-side blocking links (opcode 0x3C) in the flatten
//! (docs/survival-guide-departure-routine-hold-20261214.json).

use super::*;
use ffxi_dat::scheduler::{SchedulerStage, StageKind};

/// One authored record. `frame` stays 0: [`Scheduler`] stages carry their running frame, which
/// `scheduler` fills in from the delays.
fn record(kind: StageKind, raw_type: u8, id: [u8; 4], delay: u16) -> TimedStage {
    TimedStage {
        frame: 0,
        stage: SchedulerStage {
            hand_off_to: None,
            kind,
            raw_type,
            stage_words: 4,
            delay_frames: delay,
            duration_frames: 0,
            id,
            max_loops: 0,
            transition_in: 0,
            transition_out: 0,
            model_transform: None,
            follow_points: None,
            screen_color: None,
            actor_fade: None,
            idle_transition_time: None,
            flinch_duration: None,
            defend_pose: None,
            model_visibility: None,
            look: None,
            death_motion_file_scope: None,
            actor_rotation: None,
            turn_toward_step_degrees: None,
            animation_mode: None,
            hand: None,
            spell_effect: None,
            sound_range: None,
            control_flow: None,
            random_group: None,
            local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
        },
    }
}

fn end() -> TimedStage {
    let mut end = record(StageKind::Unknown, 0, [0; 4], 0);
    end.stage.stage_words = 2;
    end
}

fn scheduler(name: [u8; 4], records: Vec<TimedStage>) -> Scheduler {
    let mut frame = 0;
    let stages = records
        .into_iter()
        .map(|mut t| {
            t.frame = frame;
            frame += u32::from(t.stage.delay_frames);
            t
        })
        .collect();
    Scheduler { name, stages }
}

/// The departure shape: `main` links the target's `shwh` with 0x3C (delay 2), then plays a
/// sound and starts `sub0`.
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

/// The player's `shwh`: a nonblocking link to the 110-frame `eis4`, a one-frame step, then a
/// blocking 0x3B link to `wash`, whose only record waits 60 frames.
fn target_routines() -> Vec<Scheduler> {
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
    let target = target_routines();
    let lookup = RoutineLookup::new().with_dat(&target);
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
fn target_link_starts_on_the_target_and_holds_later_records() {
    let main = departure_main();
    let target = target_routines();
    let lookup = RoutineLookup::new().with_dat(&main);
    let target_lookup = RoutineLookup::new().with_dat(&target);
    let active = ActiveScheduler::from_routine_with_target(&lookup, &target_lookup, b"main")
        .expect("main flattens");
    let link = active
        .stages
        .iter()
        .find(|t| t.stage.id == *b"shwh")
        .expect("the link stays as a dispatch");
    assert_eq!(link.stage.kind, StageKind::SubRoutineOnTarget);
    assert_eq!(link.frame, 0);
    assert_eq!(frame_of(&active, b"shot"), None, "the child is not inlined");
    assert_eq!(frame_of(&active, b"snd0"), Some(2 + 63));
    assert_eq!(frame_of(&active, b"sh00"), Some(4 + 63));
}

#[test]
fn unresolved_target_link_runs_nothing_and_holds_nothing() {
    let main = departure_main();
    let lookup = RoutineLookup::new().with_dat(&main);
    let empty = RoutineLookup::new();
    let active =
        ActiveScheduler::from_routine_with_target(&lookup, &empty, b"main").expect("main flattens");
    assert_eq!(frame_of(&active, b"shwh"), None);
    assert_eq!(frame_of(&active, b"snd0"), Some(2));
    assert_eq!(frame_of(&active, b"sh00"), Some(4));
}

/// Without a target the flatten keeps inlining a 0x3C child on the caster, unheld.
#[test]
fn without_a_target_lookup_the_link_still_inlines_on_the_caster() {
    let mut routines = departure_main();
    routines.extend(target_routines());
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

/// DAT 2922 (ROM/11/2.DAT) is the Survival Guide departure. Its `main` links the target's
/// `shwh` with 0x3C. With a Hume male as the target and ROM/0/0.DAT as the global dir, `shwh`
/// blocks on `wash`, so `sub0` starts 63 frames after its authored frame 4 and `main` ends at
/// 238 + 63.
#[test]
fn installed_departure_holds_main_for_the_player_shwh() {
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
    let lookup = RoutineLookup::new().with_dat(&departure).with_dat(&global);
    let target = RoutineLookup::new().with_actor(&actor).with_dat(&global);
    assert_eq!(
        routine_tasks::RoutineTasks::blocking_hold_frames(&target, *b"shwh"),
        Some(63)
    );
    let active = ActiveScheduler::from_routine_with_target(&lookup, &target, b"main")
        .expect("departure main flattens");
    let link = active
        .stages
        .iter()
        .find(|t| t.stage.id == *b"shwh")
        .expect("shwh dispatches on the target");
    assert_eq!(link.stage.kind, StageKind::SubRoutineOnTarget);
    assert_eq!(link.frame, 0);
    assert_eq!(
        frame_of(&active, b"ho00"),
        Some(4 + 63),
        "sub0 waits for shwh"
    );
    assert_eq!(active.end_frame(), 238 + 63);
}
