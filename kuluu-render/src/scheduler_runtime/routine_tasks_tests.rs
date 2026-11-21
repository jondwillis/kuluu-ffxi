use super::*;
use ffxi_dat::scheduler::SchedulerStage;

fn stage(kind: StageKind, id: [u8; 4], delay: u16) -> TimedStage {
    TimedStage {
        frame: 0,
        stage: SchedulerStage {
            kind,
            raw_type: match kind {
                StageKind::BlockingSubRoutine => 0x3c,
                StageKind::SubRoutine => 0x03,
                _ => 0x02,
            },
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
            model_visibility: None,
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

fn ids(stages: Vec<TimedStage>) -> Vec<[u8; 4]> {
    stages.into_iter().map(|stage| stage.stage.id).collect()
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
