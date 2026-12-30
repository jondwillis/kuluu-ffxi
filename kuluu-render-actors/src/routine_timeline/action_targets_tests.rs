use super::*;
use crate::routine_timeline::{
    RoutineLookup, ACTION_FIELD_RESOLUTION, CALL_BIRTH_TICKS, UPDATE_TICKS,
};
use ffxi_dat::scheduler::{
    Scheduler, SCHEDULER_HEADER_LEN, TARGET_LOOP_LABEL_OPCODE, TARGET_LOOP_NEXT_OPCODE,
};
use kuluu_render_core::frame_clock::ROUTINE_FPS;

const LINK: u8 = 0x03;
const GENERATOR: u8 = 0x02;
const TARGET_FROZEN_PROXY: u8 = 0x16;
const NO_ID: &[u8; 4] = &[0; 4];
const HIT: u32 = 0;
const RESIST: u32 = 1;
const GENERATOR_DURATION: i16 = 20;
/// The length of the target block of [`area_file`]: the label's delay and the link's.
const BLOCK_LENGTH: u32 = 8;
const BLOCK_START: u32 = 5;
/// The pass length of the flatten. The link starts a routine that places a generator, so it takes
/// one update from the block's wait. The reference's Circle Blade passes show it
/// (docs/charts/combat-counter-swing-start.md). The task graph does not charge the link.
const FLAT_BLOCK_LENGTH: u32 = BLOCK_LENGTH - 2;

fn routine(name: &[u8; 4], stages: &[(u8, i16, &[u8; 4])]) -> Scheduler {
    let mut body = vec![0; SCHEDULER_HEADER_LEN];
    for (opcode, delay, id) in stages {
        body.extend([*opcode, 3, 0, 0]);
        body.extend(delay.to_le_bytes());
        body.extend(GENERATOR_DURATION.to_le_bytes());
        body.extend(*id);
    }
    body.extend([0, 2, 0, 0, 0, 0, 0, 0]);
    Scheduler::parse(*name, &body).unwrap()
}

/// The shape of the shipped area files: a burst on the first target, then `tgt0` per target.
fn area_file() -> [Scheduler; 3] {
    [
        routine(
            b"main",
            &[
                (LINK, BLOCK_START as i16, b"sub0"),
                (TARGET_LOOP_LABEL_OPCODE, 1, NO_ID),
                (LINK, BLOCK_LENGTH as i16 - 1, b"tgt0"),
                (TARGET_LOOP_NEXT_OPCODE, 3, NO_ID),
                (GENERATOR, 0, b"last"),
            ],
        ),
        routine(b"sub0", &[(GENERATOR, 0, b"burs")]),
        routine(
            b"tgt0",
            &[
                (GENERATOR, 0, b"each"),
                (TARGET_FROZEN_PROXY, 0, NO_ID),
                (GENERATOR, 0, b"held"),
            ],
        ),
    ]
}

/// `count` targets; the ones whose index is in `missing` are not in the scene.
fn targets(count: usize, missing: &[usize]) -> Vec<ActionTargetEntry> {
    let mut world = World::new();
    (0..count)
        .map(|index| ActionTargetEntry {
            entity: (!missing.contains(&index)).then(|| world.spawn_empty().id()),
            result: ActionResultFields::default(),
        })
        .collect()
}

/// One dispatched stage: name, frame, target, routine call.
type Sent = ([u8; 4], u32, Option<Entity>, u32);

fn sent(routine: &ActiveScheduler) -> Vec<Sent> {
    routine
        .stages
        .iter()
        .enumerate()
        .filter(|(_, t)| t.stage.kind == StageKind::Particle)
        .map(|(slot, t)| {
            let call = t.stage.routine_call;
            (t.stage.id, t.frame, routine.stage_target(slot), call)
        })
        .collect()
}

/// `main` on `targets` as the flatten compiles it and as the task graph runs it.
fn both_ways(routines: &[Scheduler], targets: &[ActionTargetEntry]) -> [Vec<Sent>; 2] {
    let lookup = RoutineLookup::new().with_dat(routines);
    let targets = ActionTargets::new(targets.to_vec());
    let flat = ActiveScheduler::from_area_action_routine(
        &lookup,
        b"main",
        ActionResultFields::default(),
        targets.clone(),
    )
    .unwrap();
    let mut graph = ActiveScheduler::area_task_graph(&lookup, targets).unwrap();
    assert!(graph.tasks.is_some());
    for frame in 0..200 {
        // The half frame keeps the clock off the frame boundary, where rounding decides.
        graph.elapsed = (frame as f32 + 0.5) / ROUTINE_FPS;
        graph.tick_tasks(1.0 / ROUTINE_FPS);
    }
    [sent(&flat), sent(&graph)]
}

fn frames_and_targets(sent: &[Sent], id: &[u8; 4]) -> Vec<(u32, Option<Entity>)> {
    let named = sent.iter().filter(|s| s.0 == *id);
    let mut rows: Vec<_> = named.map(|s| (s.1, s.2)).collect();
    let first = rows.first().map_or(0, |row| row.0);
    rows.iter_mut().for_each(|row| row.0 -= first);
    rows
}

#[test]
fn a_target_block_runs_once_per_target_in_packet_order() {
    for count in [2, 3, 18] {
        let targets = targets(count, &[]);
        for (sent, length) in both_ways(&area_file(), &targets)
            .into_iter()
            .zip([FLAT_BLOCK_LENGTH, BLOCK_LENGTH])
        {
            let each: Vec<_> = (0u32..)
                .zip(&targets)
                .map(|(pass, target)| (pass * length, target.entity))
                .collect();
            assert_eq!(frames_and_targets(&sent, b"each"), each);
            assert_eq!(
                frames_and_targets(&sent, b"burs"),
                [(0, targets[0].entity)],
                "the central burst runs once on the first target"
            );
            assert_eq!(
                frames_and_targets(&sent, b"last"),
                [(0, targets[count - 1].entity)],
                "a stage after the block keeps the last target"
            );
        }
    }
}

#[test]
fn the_stages_after_a_block_wait_for_every_pass() {
    let end = |count| {
        let [flat, _] = both_ways(&area_file(), &targets(count, &[]));
        flat.iter().find(|s| s.0 == *b"last").unwrap().1
    };
    assert_eq!(end(3), end(1) + 2 * FLAT_BLOCK_LENGTH);
}

/// The shape of Fighter's Roll: `sub0` starts a routine at tick 5, after the 4 ticks of its birth
/// frame, and the reference charges that start in the next update.
#[test]
fn a_called_routine_pays_for_a_start_after_its_birth_frame() {
    let after = |child: &[u8; 4]| {
        let file = [
            routine(b"main", &[(LINK, 0, b"sub0")]),
            routine(
                b"sub0",
                &[
                    (TARGET_FROZEN_PROXY, 5, NO_ID),
                    (LINK, 20, child),
                    (GENERATOR, 0, b"last"),
                ],
            ),
            routine(b"draw", &[(GENERATOR, 0, b"each")]),
            routine(b"bare", &[(TARGET_FROZEN_PROXY, 0, NO_ID)]),
        ];
        let lookup = RoutineLookup::new().with_dat(&file);
        let fields = ActionResultFields::default();
        let flat = ActiveScheduler::from_action_routine(&lookup, b"main", fields).unwrap();
        sent(&flat).iter().find(|s| s.0 == *b"last").unwrap().1
    };
    assert_eq!(after(b"bare"), 5 + 20 - CALL_BIRTH_TICKS);
    assert_eq!(after(b"draw"), after(b"bare") - UPDATE_TICKS);
}

#[test]
fn each_pass_starts_routine_calls_of_its_own() {
    for sent in both_ways(&area_file(), &targets(3, &[])) {
        let calls = |id: &[u8; 4]| -> Vec<u32> {
            let named = sent.iter().filter(|s| s.0 == *id);
            named.map(|s| s.3).collect()
        };
        let held = calls(b"held");
        assert_eq!(held, calls(b"each"));
        let distinct: std::collections::HashSet<_> = held.iter().collect();
        assert_eq!(distinct.len(), 3, "a position proxy covers one target");
    }
}

#[test]
fn a_missing_target_ends_the_block() {
    let targets = targets(3, &[1]);
    for sent in both_ways(&area_file(), &targets) {
        assert_eq!(
            frames_and_targets(&sent, b"each"),
            [(0, targets[0].entity)],
            "the target after a missing one gets no pass"
        );
    }
}

#[test]
fn one_target_plays_as_it_did_without_a_target_list() {
    let lookup_file = area_file();
    let lookup = RoutineLookup::new().with_dat(&lookup_file);
    let plain = ActiveScheduler::from_routine(&lookup, b"main").unwrap();
    let single = ActionTargets::new(targets(1, &[]));
    assert!(single.is_empty());
    let target = World::new().spawn_empty().id();
    let active = ActiveScheduler::from_area_action_routine(
        &lookup,
        b"main",
        ActionResultFields::default(),
        single,
    )
    .unwrap()
    .with_target(Some(target));
    assert_eq!(
        format!("{:?}", active.stages),
        format!("{:?}", plain.stages)
    );
    assert_eq!(
        plain
            .stages
            .iter()
            .filter(|t| t.stage.id == *b"each")
            .count(),
        1
    );
    for slot in 0..active.stages.len() {
        assert_eq!(active.stage_target(slot), Some(target));
        assert_eq!(active.sent_stage(active.stages[slot]), active.stages[slot]);
    }
}

#[test]
fn the_result_follows_the_target_cursor() {
    let mut targets = targets(2, &[]);
    for (target, resolution) in targets.iter_mut().zip([HIT, RESIST]) {
        target.result.resolution = Some(resolution);
        target.result.hit_distortion = Some(1 - resolution as u8);
    }
    let file = area_file();
    let lookup = RoutineLookup::new().with_dat(&file);
    let mut active = ActiveScheduler::from_area_action_routine(
        &lookup,
        b"main",
        targets[0].result,
        ActionTargets::new(targets),
    )
    .unwrap();
    let instance = active.instance;
    let mut read_at = |frame: u32| {
        active.elapsed = (frame as f32 + 0.5) / ROUTINE_FPS;
        let resolution = active
            .condition_reader()
            .condition_field(Default::default(), ACTION_FIELD_RESOLUTION);
        let mut running = ActiveSchedulers::one(active.clone());
        running.routines[0].instance = instance;
        (resolution, running.routine_flinch_level(instance))
    };
    let step = BLOCK_START + BLOCK_LENGTH;
    assert_eq!(read_at(step - 1), (Some(HIT), 1 - HIT as u8));
    assert_eq!(read_at(step), (Some(RESIST), 1 - RESIST as u8));
    assert_eq!(
        read_at(step + 10 * BLOCK_LENGTH),
        (Some(RESIST), 1 - RESIST as u8),
        "past the block the routine reads the last target's result"
    );
}

#[test]
fn an_area_action_shortens_its_delays_and_durations() {
    let file = area_file();
    let lookup = RoutineLookup::new().with_dat(&file);
    let active = ActiveScheduler::from_area_action_routine(
        &lookup,
        b"main",
        ActionResultFields::default(),
        ActionTargets::new(targets(2, &[])),
    )
    .unwrap()
    .at_area_speed();
    assert!((1.0 / active.speed - AREA_TIME_SCALE).abs() < 1e-6);
    let slot = active
        .stages
        .iter()
        .position(|t| t.stage.id == *b"each")
        .unwrap();
    let stage = active.sent_stage(active.stages[slot]).stage;
    assert_eq!(stage.duration_frames, 14);
}
