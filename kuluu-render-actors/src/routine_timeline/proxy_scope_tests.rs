use std::collections::HashMap;

use crate::routine_timeline::{ActiveScheduler, RoutineLookup};
use ffxi_dat::scheduler::{Scheduler, StageKind, TimedStage, SCHEDULER_HEADER_LEN};

const LINK: u8 = 0x03;
const LINK_WITH_CALLER_SLOTS: u8 = 0x57;
const GENERATOR: u8 = 0x02;
const TARGET_FROZEN_PROXY: u8 = 0x16;
const TARGET_PROXY_END: u8 = 0x18;

/// A routine whose stages run one frame apart.
fn routine(name: &[u8; 4], stages: &[(u8, &[u8; 4])]) -> Scheduler {
    let mut body = vec![0; SCHEDULER_HEADER_LEN];
    for (opcode, id) in stages {
        body.extend([*opcode, 3, 0, 0, 1, 0, 0, 0]);
        body.extend(*id);
    }
    body.extend([0, 2, 0, 0, 0, 0, 0, 0]);
    Scheduler::parse(*name, &body).unwrap()
}

/// The routine call of each generator stage, and of the proxy stages under `*b"prox"`. A stage
/// that copies proxies gives its own call under `*b"heir"` and its caller under `*b"from"`.
fn calls(stages: &[TimedStage]) -> HashMap<[u8; 4], u32> {
    stages
        .iter()
        .flat_map(|t| match t.stage.kind {
            StageKind::Particle => vec![(t.stage.id, t.stage.routine_call)],
            StageKind::PositionProxy { .. } => vec![(*b"prox", t.stage.routine_call)],
            StageKind::PositionProxyInherit { caller } => {
                vec![(*b"heir", t.stage.routine_call), (*b"from", caller)]
            }
            _ => Vec::new(),
        })
        .collect()
}

/// `calls` of `main` as the flatten compiles it and as the task graph runs it.
fn both_ways(routines: &[Scheduler]) -> [HashMap<[u8; 4], u32>; 2] {
    let lookup = RoutineLookup::new().with_dat(routines);
    let flat = ActiveScheduler::from_routine(&lookup, b"main").unwrap();
    let mut graph = ActiveScheduler::task_graph(&lookup).unwrap();
    assert!(graph.tasks.is_some());
    for _ in 0..30 {
        graph.tick_tasks(1.0 / kuluu_render_core::frame_clock::ROUTINE_FPS);
    }
    [calls(&flat.stages), calls(&graph.stages)]
}

#[test]
fn a_childs_proxy_covers_neither_its_caller_nor_its_sibling() {
    let routines = [
        routine(
            b"main",
            &[
                (GENERATOR, b"main"),
                (LINK, b"cas0"),
                (LINK, b"tar1"),
                (GENERATOR, b"last"),
            ],
        ),
        routine(
            b"cas0",
            &[
                (GENERATOR, b"befo"),
                (TARGET_FROZEN_PROXY, &[0; 4]),
                (GENERATOR, b"aftr"),
            ],
        ),
        routine(b"tar1", &[(GENERATOR, b"sibl")]),
    ];
    for calls in both_ways(&routines) {
        assert_eq!(calls.len(), 6);
        assert_eq!(calls[b"prox"], calls[b"aftr"]);
        assert_eq!(calls[b"prox"], calls[b"befo"]);
        assert_eq!(calls[b"main"], calls[b"last"]);
        for outside in [b"main", b"sibl"] {
            assert_ne!(calls[b"prox"], calls[outside]);
        }
        assert_ne!(calls[b"main"], calls[b"sibl"]);
    }
}

#[test]
fn only_a_link_that_passes_the_slots_hands_a_live_proxy_down() {
    let routines = [
        routine(
            b"main",
            &[
                (LINK_WITH_CALLER_SLOTS, b"sub1"),
                (TARGET_FROZEN_PROXY, &[0; 4]),
                (LINK_WITH_CALLER_SLOTS, b"sub2"),
                (LINK, b"sub3"),
                (TARGET_PROXY_END, &[0; 4]),
                (LINK_WITH_CALLER_SLOTS, b"sub4"),
            ],
        ),
        routine(b"sub1", &[(GENERATOR, b"gen1")]),
        routine(b"sub2", &[(GENERATOR, b"gen2")]),
        routine(b"sub3", &[(GENERATOR, b"gen3")]),
        routine(b"sub4", &[(GENERATOR, b"gen4")]),
    ];
    for calls in both_ways(&routines) {
        assert_eq!(calls[b"from"], calls[b"prox"]);
        assert_eq!(calls[b"heir"], calls[b"gen2"]);
        for own_scope in [b"gen1", b"gen2", b"gen3", b"gen4"] {
            assert_ne!(calls[b"prox"], calls[own_scope]);
        }
    }
}

#[test]
fn a_child_that_starts_on_a_proxy_changes_only_its_own_copy() {
    let routines = [
        routine(
            b"main",
            &[
                (TARGET_FROZEN_PROXY, &[0; 4]),
                (LINK_WITH_CALLER_SLOTS, b"sub1"),
                (GENERATOR, b"last"),
            ],
        ),
        routine(
            b"sub1",
            &[
                (TARGET_PROXY_END, &[0; 4]),
                (LINK_WITH_CALLER_SLOTS, b"sub2"),
            ],
        ),
        routine(b"sub2", &[(GENERATOR, b"gen2")]),
    ];
    for calls in both_ways(&routines) {
        assert_eq!(calls[b"prox"], calls[b"last"]);
        assert_eq!(calls[b"from"], calls[b"prox"]);
        assert_ne!(calls[b"heir"], calls[b"prox"]);
        assert_ne!(calls[b"heir"], calls[b"gen2"], "sub1 ended its copy first");
    }
}
