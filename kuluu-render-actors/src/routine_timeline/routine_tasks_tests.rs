use super::*;
use ffxi_dat::scheduler::SchedulerStage;

fn stage(kind: StageKind, id: [u8; 4], delay: u16) -> TimedStage {
    TimedStage {
        frame: 0,
        stage: SchedulerStage {
            clock_window: None,
            hand_off_to: None,
            routine_call: 0,
            kind,
            raw_type: match kind {
                StageKind::BlockingSubRoutine => 0x3c,
                StageKind::SubRoutine => 0x03,
                _ => 0x02,
            },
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

fn marker(id: [u8; 4], delay: u16) -> TimedStage {
    stage(StageKind::Particle, id, delay)
}

fn link(id: [u8; 4], delay: u16) -> TimedStage {
    stage(StageKind::SubRoutine, id, delay)
}

fn blocking(id: [u8; 4], delay: u16) -> TimedStage {
    stage(StageKind::BlockingSubRoutine, id, delay)
}

fn end() -> TimedStage {
    let mut end = stage(StageKind::Unknown, [0; 4], 0);
    end.stage.raw_type = 0;
    end.stage.stage_words = 2;
    end
}

fn graph(routines: &[([u8; 4], Vec<TimedStage>)]) -> RoutineTasks {
    let schedulers: Vec<_> = routines
        .iter()
        .map(|(name, stages)| Scheduler {
            name: *name,
            stages: stages.clone(),
        })
        .collect();
    RoutineTasks::from_main(&RoutineLookup::new().with_dat(&schedulers)).expect("graph")
}

fn ids(stages: Vec<(TimedStage, u8)>) -> Vec<[u8; 4]> {
    stages
        .into_iter()
        .map(|(stage, _)| stage.stage.id)
        .collect()
}

fn holds(tasks: &RoutineTasks, name: &[u8; 4]) -> usize {
    tasks
        .tasks
        .iter()
        .find(|task| task.name == *name)
        .map_or(0, |task| task.holds.len())
}

// docs/item-use-routine-clock-observations.json "Exact positive boundary".
#[test]
fn exact_positive_boundary_yields_then_ends_marks_and_destroys() {
    let mut tasks = graph(&[(
        *b"main",
        vec![marker(*b"a001", 2), marker(*b"b001", 2), end()],
    )]);
    assert_eq!(ids(tasks.tick(2.0)), [*b"a001"]);
    assert_eq!(ids(tasks.tick(2.0)), [*b"b001"]);
    assert!(tasks.tick(2.0).is_empty(), "END dispatches as a no-op");
    assert_eq!(tasks.tasks[0].lifecycle, Lifecycle::EndConsumed);
    assert!(tasks.tick(2.0).is_empty());
    assert_eq!(tasks.tasks[0].lifecycle, Lifecycle::Dispose);
    assert!(!tasks.is_empty());
    tasks.tick(2.0);
    assert!(tasks.is_empty(), "destroyed on the update after disposal");
}

// docs/item-use-routine-clock-observations.json "Carry through two positive records".
#[test]
fn overrun_carries_through_two_positive_records() {
    let mut tasks = graph(&[(
        *b"main",
        vec![marker(*b"a001", 1), marker(*b"b001", 2), end()],
    )]);
    assert_eq!(ids(tasks.tick(2.0)), [*b"a001", *b"b001"]);
    assert_eq!(tasks.tasks[0].countdown, 1.0);
    assert!(tasks.tick(2.0).is_empty());
    assert_eq!(tasks.tasks[0].lifecycle, Lifecycle::EndConsumed);
    tasks.tick(2.0);
    assert_eq!(tasks.tasks[0].lifecycle, Lifecycle::Dispose);
    tasks.tick(2.0);
    assert!(tasks.is_empty());
}

#[test]
fn zero_delay_records_continue_without_spending_overrun() {
    let mut tasks = graph(&[(
        *b"main",
        vec![
            marker(*b"zero", 0),
            marker(*b"a001", 1),
            marker(*b"b001", 2),
            end(),
        ],
    )]);
    assert_eq!(ids(tasks.tick(2.0)), [*b"zero", *b"a001", *b"b001"]);
    assert_eq!(tasks.tasks[0].countdown, 1.0);
}

#[test]
fn blocking_child_pauses_its_caller_while_a_sibling_keeps_running() {
    let mut tasks = graph(&[
        (
            *b"main",
            vec![
                link(*b"free", 0),
                blocking(*b"wait", 3),
                marker(*b"done", 0),
                end(),
            ],
        ),
        (
            *b"free",
            vec![
                marker(*b"sib0", 2),
                marker(*b"sib1", 2),
                marker(*b"sib2", 0),
                end(),
            ],
        ),
        (*b"wait", vec![marker(*b"held", 2), end()]),
    ]);
    // Both children run their creation update in the creating pass.
    assert_eq!(ids(tasks.tick(2.0)), [*b"sib0", *b"held"]);
    assert_eq!(holds(&tasks, b"main"), 1);
    assert_eq!(ids(tasks.tick(2.0)), [*b"sib1"]);
    // `wait` consumed END on the previous pass; it marks disposal now.
    assert_eq!(ids(tasks.tick(2.0)), [*b"sib2"]);
    let main = tasks.tasks.iter().find(|t| t.name == *b"main").unwrap();
    assert_eq!(main.countdown, 3.0, "a held caller keeps its countdown");
    // `wait` is destroyed before `main` in the same pass, so `main` resumes in it.
    assert!(tasks.tick(2.0).is_empty());
    assert_eq!(holds(&tasks, b"main"), 0);
    let main = tasks.tasks.iter().find(|t| t.name == *b"main").unwrap();
    assert_eq!(main.countdown, 1.0);
    assert_eq!(ids(tasks.tick(2.0)), [*b"done"]);
}

#[test]
fn children_run_before_the_task_that_created_them() {
    let tasks = {
        let mut tasks = graph(&[
            (
                *b"main",
                vec![link(*b"kid0", 0), marker(*b"tail", 4), end()],
            ),
            (*b"kid0", vec![marker(*b"kid!", 4), end()]),
        ]);
        tasks.tick(1.0);
        tasks
    };
    let order: Vec<_> = tasks.tasks.iter().map(|t| t.name).collect();
    assert_eq!(order, [*b"kid0", *b"main"]);
}

#[test]
fn an_unresolved_blocking_link_holds_nothing() {
    let mut tasks = graph(&[(
        *b"main",
        vec![blocking(*b"gone", 0), marker(*b"next", 0), end()],
    )]);
    assert_eq!(ids(tasks.tick(1.0)), [*b"next"]);
    assert_eq!(holds(&tasks, b"main"), 0);
}

#[test]
fn nested_blocking_keeps_each_caller_held_by_its_own_child() {
    let mut tasks = graph(&[
        (
            *b"main",
            vec![blocking(*b"mid0", 0), marker(*b"top!", 0), end()],
        ),
        (
            *b"mid0",
            vec![blocking(*b"leaf", 0), marker(*b"mid!", 0), end()],
        ),
        (*b"leaf", vec![marker(*b"leaf", 4), end()]),
    ]);
    assert_eq!(ids(tasks.tick(1.0)), [*b"leaf"]);
    assert_eq!(holds(&tasks, b"main"), 1);
    assert_eq!(holds(&tasks, b"mid0"), 1);
    let mut fired = Vec::new();
    for _ in 0..12 {
        fired.extend(ids(tasks.tick(1.0)));
    }
    assert_eq!(
        fired,
        [*b"mid!", *b"top!"],
        "the inner caller resumes first"
    );
}

#[test]
fn the_root_ends_while_a_nonblocking_child_still_runs() {
    let mut tasks = graph(&[
        (
            *b"main",
            vec![link(*b"long", 0), marker(*b"mine", 4), end()],
        ),
        (*b"long", vec![marker(*b"dust", 40), end()]),
    ]);
    let mut passes = 0;
    while !tasks.root_ended() {
        tasks.tick(1.0);
        passes += 1;
        assert!(passes < 40, "the child does not hold the root");
    }
    assert!(!tasks.is_empty(), "the child outlives the root");
}

#[test]
fn stopping_a_caller_detaches_its_blocking_child_without_a_second_release() {
    let mut tasks = graph(&[
        (
            *b"main",
            vec![
                link(*b"mid0", 1),
                stage(StageKind::StopRoutine, *b"mid0", 1),
                end(),
            ],
        ),
        (
            *b"mid0",
            vec![blocking(*b"leaf", 0), marker(*b"mid!", 0), end()],
        ),
        (*b"leaf", vec![marker(*b"leaf", 8), end()]),
    ]);
    tasks.tick(1.0);
    assert_eq!(holds(&tasks, b"mid0"), 1);
    let stop = tasks.tick(1.0);
    assert_eq!(
        ids(stop),
        [*b"mid0"],
        "the stop record still reaches its consumers"
    );
    assert!(tasks.tasks.iter().all(|t| t.name != *b"mid0"));
    let leaf = tasks.tasks.iter().find(|t| t.name == *b"leaf").unwrap();
    assert_eq!(leaf.waiter, None, "the child survives its stopped caller");
    let mut fired = Vec::new();
    for _ in 0..20 {
        fired.extend(ids(tasks.tick(1.0)));
    }
    assert!(!fired.contains(b"mid!"));
    assert!(tasks.is_empty());
}

#[test]
fn two_instances_with_the_same_routine_names_keep_separate_clocks() {
    let routines = [
        (
            *b"main",
            vec![blocking(*b"wait", 0), marker(*b"done", 0), end()],
        ),
        (*b"wait", vec![marker(*b"held", 6), end()]),
    ];
    let mut early = graph(&routines);
    let mut late = graph(&routines);
    early.tick(1.0);
    for _ in 0..10 {
        early.tick(1.0);
    }
    late.tick(1.0);
    assert_eq!(
        holds(&early, b"main"),
        0,
        "the early instance released its caller"
    );
    assert_eq!(
        holds(&late, b"main"),
        1,
        "the late instance is still waiting"
    );
}

#[test]
fn a_recursive_graph_retires_every_task() {
    let mut tasks = graph(&[
        (*b"main", vec![link(*b"loop", 0), end()]),
        (*b"loop", vec![link(*b"main", 0), end()]),
    ]);
    tasks.tick(1.0);
    assert!(tasks.is_empty());
}

#[test]
fn control_flow_graphs_keep_the_flatten() {
    let mut open = stage(StageKind::Unknown, [0; 4], 0);
    open.stage.raw_type = ffxi_dat::scheduler::CONTROL_FLOW_BLOCK_OPEN;
    let schedulers = vec![Scheduler {
        name: *b"main",
        stages: vec![open, end()],
    }];
    assert!(schedulers[0].has_control_flow());
    assert!(RoutineTasks::from_main(&RoutineLookup::new().with_dat(&schedulers)).is_none());
    assert!(
        RoutineTasks::from_main(&RoutineLookup::new()).is_none(),
        "no main"
    );
}

// The shape of the Stone effect DAT (spell file 0xAF0 + 159): `main` blocks on the caster's
// `shbk`, whose cast-finish sound generator fires at once and which then blocks on the global
// `wash` for 60 units. The spell's own sound waits for both, about one second, as the
// reference sound log shows (se005009, then se003015 1.14 s later).
#[test]
fn a_spell_main_sound_waits_for_the_blocking_finish_routine() {
    let mut sound = stage(StageKind::SoundOnTarget, *b"0301", 0);
    sound.stage.raw_type = 0x0b;
    let mut wash_link = blocking(*b"wash", 0);
    wash_link.stage.raw_type = 0x3b;
    let schedulers = vec![
        Scheduler {
            name: *b"main",
            stages: vec![blocking(*b"shbk", 2), sound, end()],
        },
        Scheduler {
            name: *b"shbk",
            stages: vec![marker(*b"ge3s", 1), wash_link, end()],
        },
        Scheduler {
            name: *b"wash",
            stages: vec![stage(StageKind::AnimationLock, [0; 4], 60), end()],
        },
    ];
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let mut active = ActiveScheduler::task_graph(&lookup).expect("spell graph");
    let mut fired = HashMap::new();
    for frame in 0..240u32 {
        for (_, stage) in active.tick_tasks(1.0 / ROUTINE_FPS) {
            fired.entry(stage.stage.id).or_insert(frame);
        }
    }
    let finish = fired[b"ge3s"];
    let spell_sound = fired[b"0301"];
    assert!(
        (60..=70).contains(&(spell_sound - finish)),
        "the spell sound follows the finish sound by the held wash ({finish} -> {spell_sound})"
    );
    let flat = ActiveScheduler::from_routine(&lookup, b"main").unwrap();
    let flat_frame = |id: &[u8; 4]| {
        flat.stages
            .iter()
            .find(|stage| stage.stage.id == *id)
            .unwrap()
            .frame
    };
    assert!(
        flat_frame(b"0301") - flat_frame(b"ge3s") < 5,
        "the flatten never holds the caller"
    );
}

/// The potion finish graph: `main` blocks on the caster's `shit`, which blocks on `wash` one
/// unit in, and `wash` locks movement for 60 units
/// (docs/item-use-blocking-observations.json `authored_link_contract`). The reference stops a
/// moving user at the finish clip and starts idle about one second later
/// (docs/motion-standup-turn-ready-paired-implement-084c-w422-20261225.json
/// `item_use_move_during_ready_pose`).
#[test]
fn only_an_item_graph_holds_movement_for_its_movement_lock_stage() {
    let mut lock = stage(StageKind::MovementLock, [0; 4], 60);
    lock.stage.duration_frames = 60;
    let schedulers = vec![
        Scheduler {
            name: *b"main",
            stages: vec![blocking(*b"shit", 6), end()],
        },
        Scheduler {
            name: *b"shit",
            stages: vec![marker(*b"ssit", 1), blocking(*b"wash", 0), end()],
        },
        Scheduler {
            name: *b"wash",
            stages: vec![lock, end()],
        },
    ];
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let locked_frames = |active: ActiveScheduler| -> Vec<u32> {
        let mut scheds = ActiveSchedulers::one(active);
        let mut locked = Vec::new();
        for frame in 0..180u32 {
            let active = &mut scheds.routines[0];
            active.tick_tasks(1.0 / ROUTINE_FPS);
            active.elapsed += 1.0 / ROUTINE_FPS;
            if scheds.item_movement_locked_now() {
                locked.push(frame);
            }
        }
        locked
    };

    let item = locked_frames(ActiveScheduler::item_completion(&lookup).expect("item graph"));
    assert!(
        item.first().is_some_and(|&frame| frame <= 3),
        "the lock starts with the finish motion: {item:?}"
    );
    assert!(
        (59..=61).contains(&item.len()),
        "the lock lasts its 60 units: {}",
        item.len()
    );

    let spell = locked_frames(ActiveScheduler::task_graph(&lookup).expect("spell graph"));
    assert!(spell.is_empty(), "a spell finish does not hold: {spell:?}");
}

#[test]
fn spell_task_graphs_keep_the_completion_motion_path() {
    let schedulers = vec![Scheduler {
        name: *b"main",
        stages: vec![marker(*b"a001", 1), end()],
    }];
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let mut scheds = ActiveSchedulers::one(ActiveScheduler::task_graph(&lookup).unwrap());
    let spell = scheds.routines[0].instance;
    scheds.push(ActiveScheduler::item_completion(&lookup).unwrap());
    let item = scheds.routines[1].instance;
    assert!(scheds.routines[0].tasks.is_some());
    assert!(!scheds.runs_item_tasks(spell));
    assert!(scheds.runs_item_tasks(item));
}

/// The record shape of the installed Cure IV and Stoneskin completions: `main` blocks on the
/// caster's `shwh`, which blocks on the global 60-unit `wash`, then links `tgt0`, whose `mdam`
/// link carries the damage callback. `tgt0` links `mdam` at unit `mdam_at`.
fn spell_completion(mdam_at: u16) -> RoutineTasks {
    graph(&[
        (
            *b"main",
            vec![
                marker(*b"strt", 0),
                blocking(*b"shwh", 2),
                marker(*b"snd!", 1),
                marker(*b"lbl!", 1),
                link(*b"tgt0", 3),
                marker(*b"nxt!", 189),
                end(),
            ],
        ),
        (
            *b"shwh",
            vec![
                marker(*b"strt", 0),
                link(*b"eis4", 1),
                blocking(*b"wash", 0),
                end(),
            ],
        ),
        (*b"wash", vec![marker(*b"lock", 60), end()]),
        (
            *b"tgt0",
            vec![marker(*b"srn2", mdam_at), link(*b"mdam", 14), end()],
        ),
        (*b"mdam", vec![marker(*b"dam!", 0), end()]),
    ])
}

/// The reference advances routines two units per rendered frame. Its traces show the damage
/// callback on the 133rd routine pass for Cure IV and the 95th for Stoneskin, counting the creation
/// pass (`docs/battle-log-release-damage-callback-e684-w31-20261215.json`, rows Cure IV #2 and
/// Stoneskin #1: routines start at frames 301 and 1379, `mdam` runs at 433 and 1473). The END,
/// disposal and destruction passes of `wash` and `shwh` supply the hand-off between each blocking
/// child and its caller, so the task graph reaches the same passes without an added delay.
#[test]
fn spell_completions_reach_the_damage_callback_on_the_reference_pass() {
    for (spell, mdam_at, reference_pass) in [("Cure IV", 196, 133), ("Stoneskin", 120, 95)] {
        let mut tasks = spell_completion(mdam_at);
        let pass = (1..=400)
            .find(|_| ids(tasks.tick(2.0)).contains(b"dam!"))
            .unwrap_or_else(|| panic!("{spell}: mdam runs"));
        assert_eq!(pass, reference_pass, "{spell}");
    }
}

fn callback() -> Vec<TimedStage> {
    vec![stage(StageKind::DamageCallback, *b"    ", 0), end()]
}

/// The pass, counting the creation pass, of each damage callback and `proc` generator, and of the
/// root's END.
fn record_passes(tasks: &mut RoutineTasks) -> Vec<(StageKind, u32)> {
    let mut passes = Vec::new();
    for pass in 1..=400 {
        for (sent, _) in tasks.tick(2.0) {
            let kind = sent.stage.kind;
            if kind == StageKind::DamageCallback || sent.stage.id == *b"proc" {
                passes.push((kind, pass));
            }
        }
        let root = tasks.tasks.iter().find(|task| task.id == ROOT_TASK);
        if root.is_some_and(|task| task.lifecycle == Lifecycle::EndConsumed) {
            passes.push((StageKind::Unknown, pass));
            break;
        }
    }
    passes
}

/// Cure IV's `tgt0` (ROM/10/12.DAT) in the reference at 30 FPS: `mdam` starts on the 98th update
/// and costs one, so the END comes on the 104th
/// (docs/charts/combat-counter-swing-start.md, record `effects/cure4.jsonl`).
#[test]
fn a_cure_iv_target_routine_pays_for_its_damage_callback_start() {
    let delays = [2, 2, 15, 0, 2, 1, 3, 11, 1, 1, 1, 1, 60, 16, 80];
    let mut tgt0: Vec<_> = delays.map(|delay| marker(*b"gen!", delay)).to_vec();
    tgt0.extend([link(*b"mdam", 14), end()]);
    let mut tasks = graph(&[(*b"main", tgt0), (*b"mdam", callback())]);
    assert_eq!(
        record_passes(&mut tasks),
        [(StageKind::DamageCallback, 98), (StageKind::Unknown, 104)]
    );
}

/// Fire IV's `main` (ROM/11/20.DAT) from the update that its blocking link releases it: the `mdam`
/// start costs one update, and the `proc` start, which places nothing, costs none. The reference
/// starts them on updates 40 and 104 and reads the END on 115 (record `effects/fire4.jsonl`).
#[test]
fn a_fire_iv_main_routine_pays_only_for_a_start_that_creates() {
    let delays = [0, 0, 1, 0, 8, 0, 0, 1, 30, 0, 20, 20, 0];
    let mut main: Vec<_> = delays.map(|delay| marker(*b"gen!", delay)).to_vec();
    main.extend([
        link(*b"mdam", 20),
        marker(*b"gen!", 30),
        marker(*b"gen!", 50),
        marker(*b"gen!", 30),
        link(*b"proc", 21),
        end(),
    ]);
    let proc = vec![stage(StageKind::Unknown, *b"proc", 0), end()];
    let mut tasks = graph(&[(*b"main", main), (*b"mdam", callback()), (*b"proc", proc)]);
    assert_eq!(
        record_passes(&mut tasks),
        [
            (StageKind::DamageCallback, 40),
            (StageKind::Unknown, 104),
            (StageKind::Unknown, 115),
        ]
    );
}

#[test]
fn a_motion_stage_is_found_through_blocking_links() {
    let scheduler = |name: [u8; 4], stages: Vec<TimedStage>| Scheduler { name, stages };
    let routines = [
        scheduler(*b"main", vec![blocking(*b"shit", 0), end()]),
        scheduler(*b"shit", vec![stage(StageKind::Motion, *b"mi3?", 0), end()]),
        scheduler(*b"mute", vec![link(*b"mute", 0), end()]),
    ];
    let lookup = RoutineLookup::new().with_dat(&routines);
    assert!(lookup.plays_motion(*b"main"));
    assert!(!lookup.plays_motion(*b"mute"));
    assert!(!lookup.plays_motion(*b"none"));
}
