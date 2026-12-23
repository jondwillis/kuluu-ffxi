use super::*;
use crate::vm::{OP_END, OP_WAIT, OP_YIELD_FOREVER};

const ACTOR: u32 = 0x0100_0001;
/// Two frame-delay units: one 30 Hz update.
const FRAME: f32 = 2.0 / 60.0;
/// Speed operand 60 is 6 yalms per second: 200 event units per frame.
const SPEED: u32 = 60;
const STEP: i32 = 200;

fn block(actor: u32, data: Vec<u8>, entries: Vec<u16>, references: Vec<u32>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![7; entries.len()],
        event_offsets: entries,
        references,
        event_data: data,
    }
}

fn controller(root: EventBlock) -> EventVm {
    let mut vm = EventVm::start(&root, 7, 1, vec![]).unwrap();
    let actor = root.actor;
    vm.attach_scene(
        Arc::new(EventDat { blocks: vec![root] }),
        actor,
        EventPosition::default(),
    );
    vm
}

/// References: 0 speed, 1 zero, 2 goal x, 3 goal z, 4 budget.
fn references(goal_x: i32, goal_z: i32, budget: i32) -> Vec<u32> {
    vec![SPEED, 0, goal_x as u32, goal_z as u32, budget as u32]
}

/// Speed, an origin placement for a non-player actor, then SMOVE start and poll.
fn smove_program(place: bool) -> Vec<u8> {
    let mut data = vec![OP_SPEED, 0, 0x80];
    if place {
        data.extend([OP_SET_EVENT_POS, 1, 0x80, 1, 0x80, 1, 0x80, 1, 0x80]);
    }
    data.extend([OP_SMOVE, 0, 2, 0x80, 3, 0x80, 1, 0x80, 4, 0x80, OP_SMOVE, 1]);
    data
}

fn poll_pc(place: bool) -> usize {
    smove_program(place).len() - 2
}

fn transforms(vm: &mut EventVm) -> Vec<EventPosition> {
    vm.take_cues()
        .into_iter()
        .filter_map(|cue| match cue {
            EventCue::ActorTransform { position, .. } => Some(position),
            _ => None,
        })
        .collect()
}

fn player_positions(vm: &mut EventVm) -> Vec<EventPosition> {
    vm.take_scene_actions()
        .into_iter()
        .filter_map(|action| match action {
            SceneAction::PlayerPosition(position) => Some(position),
            _ => None,
        })
        .collect()
}

fn budget(vm: &EventVm) -> Option<i16> {
    vm.scene.as_ref().unwrap().smove_budget
}

#[test]
fn budget_conversion_truncates_the_fractional_result_toward_zero() {
    for (budget, delay, expected) in [
        (10, 1.0, 9),
        (10, 1.5, 8),
        (10, 2.0, 8),
        (2, 1.5, 0),
        (1, 1.5, 0),
        (1, 2.0, -1),
        (0, 2.0, -2),
        (-1, 1.5, -2),
    ] {
        assert_eq!(
            smove::budget_after_delay(budget, delay),
            expected,
            "{budget} - {delay}"
        );
    }
}

#[test]
fn npc_walk_stops_short_when_its_budget_runs_out_first() {
    let mut data = smove_program(true);
    data.push(OP_YIELD_FOREVER);
    let mut vm = controller(block(ACTOR, data, vec![0], references(10_000, 0, 6)));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), poll_pc(true));
    assert_eq!(budget(&vm), Some(6));
    vm.take_cues();
    let mut walked = Vec::new();
    for remaining in [4, 2, 0] {
        vm.tick(FRAME);
        assert_eq!(budget(&vm), Some(remaining));
        walked.extend(transforms(&mut vm));
        assert_eq!(vm.step(), StepResult::Waiting);
    }
    // The poll that finds the budget spent advances and yields.
    assert_eq!(vm.exec_pointer(), poll_pc(true) + 2);
    assert_eq!(vm.park(), crate::vm::Park::Yield);
    assert_eq!(
        walked.iter().map(|p| p.x).collect::<Vec<_>>(),
        [STEP, 2 * STEP, 3 * STEP]
    );
    vm.tick(FRAME);
    assert!(transforms(&mut vm).is_empty(), "no snap to the goal");
    assert_eq!(vm.actor_work_position().unwrap().x, 3 * STEP);
}

#[test]
fn npc_walk_releases_at_arrival_before_its_budget_runs_out() {
    let mut data = smove_program(true);
    data.push(OP_YIELD_FOREVER);
    let goal = 2 * STEP + STEP / 2;
    let mut vm = controller(block(ACTOR, data, vec![0], references(goal, 0, 120)));
    assert_eq!(vm.step(), StepResult::Waiting);
    for _ in 0..2 {
        vm.tick(FRAME);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), poll_pc(true));
    }
    vm.tick(FRAME);
    assert_eq!(budget(&vm), Some(114));
    // The walk step that arrived ran before this poll, so the next opcode runs now.
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), poll_pc(true) + 2);
    assert_eq!(vm.current_opcode(), OP_YIELD_FOREVER);
    assert_eq!(vm.actor_work_position().unwrap().x, goal);
    assert_eq!(budget(&vm), None);
}

#[test]
fn budget_zero_releases_at_once_and_only_turns_toward_the_goal() {
    for budget_operand in [0, 0x8000] {
        let mut data = smove_program(true);
        data.push(OP_YIELD_FOREVER);
        let mut vm = controller(block(
            ACTOR,
            data,
            vec![0],
            references(0, 10_000, budget_operand),
        ));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), poll_pc(true) + 2);
        assert_eq!(vm.park(), crate::vm::Park::Yield);
        let turned = transforms(&mut vm);
        assert_eq!(turned.len(), 1);
        assert_eq!((turned[0].x, turned[0].z), (0, 0));
        assert_eq!(turned[0].heading, -1024);
        vm.tick(FRAME);
        assert!(transforms(&mut vm).is_empty());
    }
}

#[test]
fn move_after_an_exhausted_smove_finishes_the_walk_to_the_same_goal() {
    let mut data = smove_program(true);
    data.extend([
        OP_MOVE,
        0,
        2,
        0x80,
        3,
        0x80,
        1,
        0x80,
        OP_MOVE,
        1,
        OP_YIELD_FOREVER,
    ]);
    let goal = 5 * STEP;
    let mut vm = controller(block(ACTOR, data, vec![0], references(goal, 0, 2)));
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(FRAME);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), poll_pc(true) + 2);
    assert_eq!(vm.actor_work_position().unwrap().x, STEP);
    // The MOVE has no budget and holds until it arrives from the stop point.
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(budget(&vm), None);
    let mut steps = 0;
    while vm.current_opcode() != OP_YIELD_FOREVER {
        vm.tick(FRAME);
        vm.step();
        steps += 1;
        assert!(steps < 10, "the MOVE never arrived");
    }
    assert_eq!(steps, 4);
    assert_eq!(vm.actor_work_position().unwrap().x, goal);
}

#[test]
fn player_walk_stops_short_when_its_budget_runs_out_first() {
    let mut data = smove_program(false);
    data.push(OP_YIELD_FOREVER);
    let mut vm = controller(block(
        ZONE_PLAYER_ACTOR,
        data,
        vec![0],
        references(10_000, 0, 4),
    ));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.controls_player_position());
    let mut walked = Vec::new();
    for _ in 0..2 {
        vm.tick(FRAME);
        walked.extend(player_positions(&mut vm));
        assert_eq!(vm.step(), StepResult::Waiting);
    }
    assert_eq!(vm.exec_pointer(), poll_pc(false) + 2);
    assert_eq!(
        walked.iter().map(|p| p.x).collect::<Vec<_>>(),
        [STEP, 2 * STEP]
    );
    vm.tick(FRAME);
    assert!(player_positions(&mut vm).is_empty(), "no snap to the goal");
    assert_eq!(vm.controlled_position().unwrap().x, 2 * STEP);
}

#[test]
fn a_preempted_smove_keeps_its_budget_and_resumes_from_the_shared_position() {
    let mut data = smove_program(true);
    data.push(OP_YIELD_FOREVER);
    let child = data.len() as u16;
    data.extend([OP_WAIT, 0, 0x85, OP_END]);
    let mut refs = references(10_000, 0, 6);
    refs.push(4);
    let mut vm = controller(block(ACTOR, data, vec![0, child], refs));
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(FRAME);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(budget(&vm), Some(4));
    assert!(vm.push_request(ACTOR, 8, 1));
    // The request runs its WAIT while the walk is suspended.
    while vm.active_requests(ACTOR).iter().any(|&(_, tag)| tag == 1) {
        vm.tick(FRAME);
        assert_eq!(budget(&vm), Some(4));
        assert_eq!(vm.actor_work_position().unwrap().x, STEP);
        vm.step();
    }
    for remaining in [2, 0] {
        vm.tick(FRAME);
        assert_eq!(budget(&vm), Some(remaining));
        assert_eq!(vm.step(), StepResult::Waiting);
    }
    assert_eq!(vm.exec_pointer(), poll_pc(true) + 2);
    assert_eq!(vm.actor_work_position().unwrap().x, 3 * STEP);
}
