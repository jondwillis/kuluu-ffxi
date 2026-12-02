use super::*;
use crate::vm::{OP_END, OP_YIELD_FOREVER};

const ACTOR: u32 = 0x0100_0001;
const OTHER: u32 = ACTOR + 1;

fn block(actor: u32, data: Vec<u8>, entries: Vec<u16>, references: Vec<u32>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![7; entries.len()],
        event_offsets: entries,
        references,
        event_data: data,
    }
}

fn controller(root: EventBlock, others: Vec<EventBlock>) -> EventVm {
    let mut vm = EventVm::start(&root, 7, 1, vec![]).unwrap();
    let actor = root.actor;
    let mut blocks = vec![root];
    blocks.extend(others);
    vm.attach_scene(
        Arc::new(EventDat { blocks }),
        actor,
        EventPosition::default(),
    );
    vm
}

fn move_program(goal: u8) -> Vec<u8> {
    vec![OP_MOVE, 0, goal, 0x80, 2, 0x80, 2, 0x80, OP_YIELD_FOREVER]
}

#[test]
fn requested_movement_uses_the_speed_previously_set_by_its_actor() {
    let mut data = vec![OP_SPEED, 0, 0x80, OP_YIELD_FOREVER];
    data.extend(move_program(1));
    let mut vm = controller(block(ACTOR, data, vec![0, 4], vec![100, 10000, 0]), vec![]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.push_request(ACTOR, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.take_cues().iter().any(|cue| matches!(cue,
        EventCue::ActorMove { actor, speed: 100, .. } if *actor == ActorLookup(ACTOR)
    )));
}

#[test]
fn movement_speed_survives_task_drain_and_remains_actor_scoped() {
    let mut data = vec![OP_SPEED, 0, 0x80, OP_END];
    data.extend(move_program(1));
    let other = block(OTHER, data, vec![0, 0, 4], vec![200, 10000, 0]);
    let mut root = vec![OP_SPEED, 0, 0x80, OP_YIELD_FOREVER];
    root.extend(move_program(1));
    let mut vm = controller(
        block(ACTOR, root, vec![0, 4], vec![100, 10000, 0]),
        vec![other],
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.push_request(OTHER, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.active_requests(OTHER).is_empty());
    assert!(vm.push_request(OTHER, 8, 2));
    assert!(vm.push_request(ACTOR, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    let cues = vm.take_cues();
    for (expected_actor, expected_speed) in [(ACTOR, 100), (OTHER, 200)] {
        assert!(cues.iter().any(|cue| matches!(cue,
            EventCue::ActorMove { actor, speed, .. }
                if *actor == ActorLookup(expected_actor) && *speed == expected_speed
        )));
    }
}

#[test]
fn resumed_player_goal_uses_the_latest_actor_transform_and_speed() {
    let mut data = vec![
        OP_SPEED, 0, 0x80, OP_MOVE, 0, 1, 0x80, 2, 0x80, 2, 0x80, OP_MOVE, 1,
    ];
    let child = data.len() as u16;
    data.extend([
        OP_SPEED,
        3,
        0x80,
        OP_SET_EVENT_POS,
        4,
        0x80,
        2,
        0x80,
        2,
        0x80,
        2,
        0x80,
        OP_END,
    ]);
    let root = block(
        ZONE_PLAYER_ACTOR,
        data,
        vec![0, child],
        vec![100, 10000, 0, 200, (-5000i32) as u32],
    );
    let mut vm = controller(root, vec![]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 11);
    assert!(vm.push_request(ZONE_PLAYER_ACTOR, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.controlled_position().unwrap().x, -5000);
    assert_eq!(vm.scene.as_ref().unwrap().motion.unwrap().x, 10000);
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.controlled_position().unwrap().x, -3000);
    let positions: Vec<_> = vm
        .take_scene_actions()
        .into_iter()
        .filter_map(|action| match action {
            SceneAction::PlayerPosition(position) => Some(position.x),
            _ => None,
        })
        .collect();
    assert_eq!(positions, vec![-5000, -3000]);
}

#[test]
fn actor_movement_state_is_released_with_the_event_scope() {
    let root = block(
        ACTOR,
        vec![OP_SPEED, 0, 0x80, OP_YIELD_FOREVER],
        vec![0, 3],
        vec![100],
    );
    let mut vm = controller(root, vec![]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.push_request(ACTOR, 8, 1));
    let state = Arc::downgrade(&vm.actor_state);
    let player = Arc::downgrade(vm.shared_player.as_ref().unwrap());
    vm.force_cancel();
    assert_eq!(vm.step(), StepResult::Cancelled);
    drop(vm);
    assert!(state.upgrade().is_none());
    assert!(player.upgrade().is_none());
    let next = controller(
        block(ACTOR, vec![OP_YIELD_FOREVER], vec![0], vec![]),
        vec![],
    );
    assert_eq!(next.movement_speed(), 0);
    assert_eq!(
        next.shared_player_position(),
        Some(EventPosition::default())
    );
}

#[test]
fn player_provider_alias_binds_only_when_a_player_task_is_admitted() {
    let root = block(ACTOR, vec![OP_YIELD_FOREVER], vec![0], vec![]);
    let mut data = vec![OP_SPEED, 0, 0x80];
    data.extend([OP_MOVE, 0, 1, 0x80, 2, 0x80, 2, 0x80, OP_MOVE, 1]);
    let player = block(ZONE_PLAYER_ACTOR, data, vec![0, 0], vec![100, 10000, 0]);
    let mut vm = controller(root, vec![player]);
    let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
    assert!(!scheduler
        .lock()
        .unwrap()
        .actors
        .contains_key(&ZONE_PLAYER_ACTOR));
    let stamp = vm.progress_stamp();
    vm.set_shared_player_position(EventPosition {
        x: 5000,
        ..Default::default()
    });
    assert_ne!(vm.progress_stamp(), stamp);
    assert!(vm.push_request(ZONE_PLAYER_ACTOR, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.shared_player_position().unwrap().x, 6000);
    let player_context = scheduler.lock().unwrap().context(ZONE_PLAYER_ACTOR);
    assert!(Arc::ptr_eq(
        vm.shared_player.as_ref().unwrap(),
        &player_context
    ));
}

#[test]
fn competing_player_goals_publish_only_the_selected_position() {
    let mut data = vec![
        OP_SPEED,
        0,
        0x80,
        OP_MOVE,
        0,
        1,
        0x80,
        2,
        0x80,
        2,
        0x80,
        OP_MOVE,
        1,
        OP_YIELD_FOREVER,
    ];
    let child = data.len() as u16;
    data.extend([
        OP_SPEED,
        0,
        0x80,
        OP_MOVE,
        0,
        3,
        0x80,
        2,
        0x80,
        2,
        0x80,
        OP_MOVE,
        1,
        OP_YIELD_FOREVER,
    ]);
    let root = block(
        ZONE_PLAYER_ACTOR,
        data,
        vec![0, child],
        vec![100, 10000, 0, (-10000i32) as u32],
    );
    let mut vm = controller(root, vec![]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.push_request(ZONE_PLAYER_ACTOR, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    let positions: Vec<_> = vm
        .take_scene_actions()
        .into_iter()
        .filter_map(|a| match a {
            SceneAction::PlayerPosition(p) => Some(p.x),
            _ => None,
        })
        .collect();
    assert_eq!(positions, vec![-1000]);
    assert_eq!(vm.scene.as_ref().unwrap().motion.unwrap().x, 10000);
}

#[test]
fn suspended_actor_wait_keeps_its_remaining_time_until_selection_returns() {
    use crate::vm::OP_WAIT;
    let root = block(
        ACTOR,
        vec![OP_WAIT, 0, 0x80, OP_YIELD_FOREVER],
        vec![0, 3],
        vec![60],
    );
    let mut vm = controller(root, vec![]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.push_request(ACTOR, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(2.0);
    assert_eq!(vm.exec_pointer(), 0);
    assert_eq!(vm.wait.as_ref().unwrap().remaining_units, 60.0);
    vm.with_child_vm(ACTOR, 0, |child| child.finished = true);
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(0.5);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.wait.as_ref().unwrap().remaining_units, 30.0);
}

#[test]
fn actor_dispatch_readiness_gates_only_its_interpreter_clocks() {
    use crate::vm::OP_WAIT;
    let root = block(
        ACTOR,
        vec![OP_WAIT, 0, 0x80, OP_YIELD_FOREVER],
        vec![0],
        vec![60],
    );
    let other = block(
        OTHER,
        vec![OP_WAIT, 0, 0x80, OP_YIELD_FOREVER],
        vec![0, 0],
        vec![60],
    );
    let mut vm = controller(root, vec![other]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.push_request(OTHER, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.set_actor_dispatch(
        ACTOR,
        ActorDispatch {
            table_position: 1,
            ready: false,
        },
    );
    vm.tick(0.5);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.wait.as_ref().unwrap().remaining_units, 60.0);
    assert_eq!(
        vm.with_child_vm(OTHER, 0, |child| child
            .wait
            .as_ref()
            .unwrap()
            .remaining_units),
        30.0
    );
}

/// Player MOVE (0x1F) and CodeMOVE2 (0x5A) toward a goal 10000 east and 3000 above the start.
fn player_move_after_one_tick(opcode: u8) -> (EventVm, EventPosition) {
    let program = vec![
        OP_SPEED, 0, 0x80, opcode, 0, 1, 0x80, 2, 0x80, 3, 0x80, opcode, 1, OP_END,
    ];
    let root = block(
        ZONE_PLAYER_ACTOR,
        program,
        vec![0],
        vec![100, 10000, 0, 3000],
    );
    let mut vm = controller(root, vec![]);
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    let position = vm.controlled_position().unwrap();
    (vm, position)
}

#[test]
fn ordinary_move_snaps_height_while_planar_travel_is_incomplete() {
    let (_, position) = player_move_after_one_tick(OP_MOVE);
    assert_eq!((position.x, position.y), (1000, 3000));
}

#[test]
fn code_move2_advances_all_three_axes_together() {
    let (mut vm, position) = player_move_after_one_tick(OP_CODE_MOVE2);
    let step = 1000.0_f32;
    let distance = 10000.0_f32.hypot(3000.0);
    assert_eq!(position.x, (10000.0 / distance * step) as i32);
    assert_eq!(position.y, (3000.0 / distance * step) as i32);
    assert!(position.y > 0 && position.y < 3000);
    assert!(vm.scene.as_ref().unwrap().motion.is_some());
    for _ in 0..20 {
        vm.tick(0.1);
        vm.step();
    }
    let arrived = vm.controlled_position().unwrap();
    assert_eq!((arrived.x, arrived.y, arrived.z), (10000, 3000, 0));
    assert!(vm.scene.as_ref().unwrap().motion.is_none());
}

#[test]
fn code_move2_hold_lasts_for_the_vertical_share_of_the_travel() {
    let (planar, _) = player_move_after_one_tick(OP_MOVE);
    let (spatial, _) = player_move_after_one_tick(OP_CODE_MOVE2);
    assert!(spatial.scene_move_units() > planar.scene_move_units());
}

#[test]
fn nonplayer_move_cue_carries_the_opcode_travel_mode() {
    for (op, spatial) in [(OP_MOVE, false), (OP_CODE_MOVE2, true)] {
        let data = vec![op, 0, 1, 0x80, 2, 0x80, 2, 0x80, OP_YIELD_FOREVER];
        let mut vm = controller(block(ACTOR, data, vec![0], vec![100, 10000, 0]), vec![]);
        assert_eq!(vm.step(), StepResult::Waiting);
        let cues = vm.take_cues();
        assert!(
            cues.iter()
                .any(|c| matches!(c, EventCue::ActorMove { spatial: s, .. } if *s == spatial)),
            "{op:#x}: {cues:?}"
        );
    }
}
