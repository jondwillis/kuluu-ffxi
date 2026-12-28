use super::*;
use crate::vm::{OP_END, OP_ENTITYSPEED, OP_SET_ACTOR_POS, OP_YIELD_FOREVER};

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
            SceneAction::PlayerPosition(position) | SceneAction::PlayerSnap(position) => {
                Some(position.x)
            }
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
    assert_eq!(next.movement_speed(), INITIAL_ACTOR_SPEED);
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
fn code_move2_steps_along_the_three_dimensional_line() {
    let (mut vm, position) = player_move_after_one_tick(OP_CODE_MOVE2);
    let distance = 10000.0_f32.hypot(3000.0);
    assert_eq!(position.x, (10000.0 / distance * 1000.0) as i32);
    assert_eq!(position.y, (3000.0 / distance * 1000.0) as i32);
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
fn code_move2_hold_lasts_for_the_three_dimensional_distance() {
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

const THIRD: u32 = ACTOR + 2;

/// A controller whose server-placed entities start at the paired x.
fn controller_at(root: EventBlock, others: Vec<EventBlock>, positions: &[(u32, i32)]) -> EventVm {
    let mut vm = EventVm::start(&root, 7, 1, vec![]).unwrap();
    vm.set_entity_positions(
        &positions
            .iter()
            .map(|&(actor, x)| {
                (
                    actor,
                    EventPosition {
                        x,
                        ..EventPosition::default()
                    },
                )
            })
            .collect(),
    );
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

/// Speed refs[0], then a MOVE (`opcode`) to x refs[`goal`], z refs[2] and
/// y refs[3], its arrival poll and `tail`.
fn npc_walk(opcode: u8, goal: u8, tail: u8) -> Vec<u8> {
    vec![
        OP_SPEED, 0, 0x80, opcode, 0, goal, 0x80, 2, 0x80, 3, 0x80, opcode, 1, tail,
    ]
}

/// The ActorTransform cues in `cues`, as (actor, x, y).
fn transforms(cues: &[EventCue]) -> Vec<(ActorLookup, i32, i32)> {
    cues.iter()
        .filter_map(|cue| match cue {
            EventCue::ActorTransform { actor, position } => Some((*actor, position.x, position.y)),
            _ => None,
        })
        .collect()
}

/// Ten yalms per second toward x 10000 and y 3000: each 0.1 s step is 1000 units.
const WALK_REFS: [u32; 4] = [100, 10000, 0, 3000];

#[test]
fn npc_walk_projects_reached_positions_and_never_the_goal_before_arrival() {
    let root = block(
        ACTOR,
        npc_walk(OP_MOVE, 1, OP_END),
        vec![0],
        WALK_REFS.to_vec(),
    );
    let mut vm = controller_at(root, vec![], &[(ACTOR, 0)]);
    assert_eq!(vm.step(), StepResult::Waiting, "the poll holds");
    let cues = vm.take_cues();
    assert!(transforms(&cues).is_empty(), "a request is not a position");
    assert_eq!(vm.actor_work_position().unwrap().x, 0);

    let mut xs = Vec::new();
    for _ in 0..9 {
        vm.tick(0.1);
        assert_eq!(vm.step(), StepResult::Waiting);
        for (actor, x, y) in transforms(&vm.take_cues()) {
            assert_eq!(actor, ActorLookup(ACTOR));
            assert_eq!(y, 3000, "0x1F copies the authored height");
            xs.push(x);
        }
    }
    assert_eq!(xs, (1..10).map(|n| n * 1000).collect::<Vec<_>>());
    assert_eq!(vm.actor_work_position().unwrap().x, 9000);

    vm.tick(0.1);
    vm.step();
    assert_eq!(
        transforms(&vm.take_cues()),
        [(ActorLookup(ACTOR), 10000, 3000)]
    );
    assert!(vm.scene.as_ref().unwrap().motion.is_none());
}

#[test]
fn npc_code_move2_projects_height_with_the_three_dimensional_step() {
    let root = block(
        ACTOR,
        npc_walk(OP_CODE_MOVE2, 1, OP_END),
        vec![0],
        WALK_REFS.to_vec(),
    );
    let mut vm = controller_at(root, vec![], &[(ACTOR, 0)]);
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    let distance = 10000.0_f32.hypot(3000.0);
    assert_eq!(
        transforms(&vm.take_cues()),
        [(
            ActorLookup(ACTOR),
            (10000.0 / distance * 1000.0) as i32,
            (3000.0 / distance * 1000.0) as i32,
        )]
    );
}

#[test]
fn code_move2_climbs_a_steep_remainder_with_the_whole_step() {
    let (mut vm, first) = player_move_after_one_tick(OP_CODE_MOVE2);
    let scene = vm.scene.as_mut().unwrap();
    scene.motion = Some(EventPosition {
        x: 1000,
        y: 3000,
        z: 0,
        heading: 0,
    });
    vm.tick(0.1);
    let (dx, dy) = ((1000 - first.x) as f32, (3000 - first.y) as f32);
    let y = vm.controlled_position().unwrap().y;
    assert_eq!(y, first.y + (dy / dx.hypot(dy) * 1000.0) as i32);
}

#[test]
fn a_second_npc_request_preempts_the_walk_and_the_first_resumes_from_shared_progress() {
    let mut data = npc_walk(OP_MOVE, 1, OP_YIELD_FOREVER);
    let child = data.len() as u16;
    data.extend(npc_walk(OP_MOVE, 4, OP_YIELD_FOREVER));
    let mut refs = WALK_REFS.to_vec();
    refs.push((-10000i32) as u32);
    let mut vm = controller_at(
        block(ACTOR, data, vec![0, child], refs),
        vec![],
        &[(ACTOR, 0)],
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(
        transforms(&vm.take_cues()),
        [(ActorLookup(ACTOR), 1000, 3000)]
    );

    // The second request arrives before the first walk has.
    assert!(vm.push_request(ACTOR, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(
        transforms(&vm.take_cues()),
        [(ActorLookup(ACTOR), 0, 3000)],
        "the second goal walks from the reached position"
    );
    assert_eq!(
        vm.scene.as_ref().unwrap().motion.unwrap().x,
        10000,
        "the suspended goal is kept"
    );

    // Retiring the second task leaves the actor where it actually is.
    vm.with_child_vm(ACTOR, 0, |child| child.finished = true);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.actor_work_position().unwrap().x, 0);
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(
        transforms(&vm.take_cues()),
        [(ActorLookup(ACTOR), 1000, 3000)],
        "the first goal resumes from the shared position"
    );
}

/// Walk at refs[0], then admit a higher task at `child` that runs `higher`
/// and retires. Returns the transforms of the two ticks after admission.
fn walk_with_a_retiring_higher_task(higher: &[u8], refs: Vec<u32>) -> Vec<Vec<(i32, i32)>> {
    let mut data = npc_walk(OP_MOVE, 1, OP_YIELD_FOREVER);
    let child = data.len() as u16;
    data.extend_from_slice(higher);
    data.push(OP_END);
    let mut vm = controller_at(
        block(ACTOR, data, vec![0, child], refs),
        vec![],
        &[(ACTOR, 0)],
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(
        transforms(&vm.take_cues()),
        [(ActorLookup(ACTOR), 1000, 3000)]
    );
    assert!(vm.push_request(ACTOR, 8, 1));
    let mut ticks = Vec::new();
    for _ in 0..2 {
        assert_eq!(vm.step(), StepResult::Waiting);
        vm.tick(0.1);
        assert_eq!(vm.step(), StepResult::Waiting);
        ticks.push(
            transforms(&vm.take_cues())
                .into_iter()
                .map(|(actor, x, y)| {
                    assert_eq!(actor, ActorLookup(ACTOR));
                    (x, y)
                })
                .collect(),
        );
    }
    assert!(
        vm.active_requests(ACTOR).len() <= 1,
        "the higher task retired"
    );
    assert_eq!(
        vm.scene.as_ref().unwrap().motion.unwrap().x,
        10000,
        "the suspended goal is kept"
    );
    ticks
}

/// The reference keeps the latched goal and continues at the new speed
/// (docs/event-npc-move-provider-live-implement-846d-r46-20261221.json, phase
/// "preemption by another task, and speed change"). It also skips the step of
/// the frame the higher task ran; Kuluu does not model that one-frame skip.
#[test]
fn a_speed_set_by_a_higher_task_drives_the_resumed_walk() {
    let mut refs = WALK_REFS.to_vec();
    refs.push(40);
    let ticks = walk_with_a_retiring_higher_task(&[OP_SPEED, 4, 0x80], refs);
    let xs: Vec<i32> = ticks.iter().flatten().map(|&(x, _)| x).collect();
    assert_eq!(xs, [1400, 1800], "the walk resumes at the shared speed");
}

#[test]
fn a_placement_by_a_higher_task_starts_the_resumed_walk_from_the_place() {
    let mut refs = WALK_REFS.to_vec();
    refs.push(5000);
    let place = [OP_SET_EVENT_POS, 4, 0x80, 2, 0x80, 2, 0x80, 2, 0x80];
    let ticks = walk_with_a_retiring_higher_task(&place, refs);
    let xs: Vec<i32> = ticks.iter().flatten().map(|&(x, _)| x).collect();
    assert_eq!(xs, [6000, 7000], "the walk resumes from the placed point");
}

#[test]
fn npc_walks_on_different_actors_progress_independently() {
    let root = block(ACTOR, vec![OP_YIELD_FOREVER], vec![0], vec![]);
    let walker = |actor| {
        block(
            actor,
            npc_walk(OP_MOVE, 1, OP_YIELD_FOREVER),
            vec![0, 0],
            WALK_REFS.to_vec(),
        )
    };
    let mut vm = controller_at(
        root,
        vec![walker(OTHER), walker(THIRD)],
        &[(OTHER, 0), (THIRD, 50000)],
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.push_request(OTHER, 8, 1));
    assert!(vm.push_request(THIRD, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.take_cues();
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    let mut moved = transforms(&vm.take_cues());
    moved.sort_by_key(|(actor, ..)| actor.0);
    assert_eq!(
        moved,
        [
            (ActorLookup(OTHER), 1000, 3000),
            (ActorLookup(THIRD), 49000, 3000)
        ]
    );

    // An actor whose dispatch is withdrawn, as when it leaves the actor
    // table, keeps its reached position; the other walk goes on.
    vm.set_actor_dispatch(
        OTHER,
        ActorDispatch {
            table_position: 1,
            ready: false,
        },
    );
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(
        transforms(&vm.take_cues()),
        [(ActorLookup(THIRD), 48000, 3000)]
    );
}

#[test]
fn npc_walk_to_a_goal_behind_the_actor_ends_bounded() {
    let refs = [100, (-10000_i32) as u32, 0, 3000];
    let root = block(ACTOR, npc_walk(OP_MOVE, 1, OP_END), vec![0], refs.to_vec());
    let mut vm = controller_at(root, vec![], &[(ACTOR, 0)]);
    assert_eq!(vm.step(), StepResult::Waiting, "the poll holds");
    vm.take_cues();
    let mut xs = Vec::new();
    for _ in 0..9 {
        vm.tick(0.1);
        assert_eq!(vm.step(), StepResult::Waiting, "the walk has not arrived");
        xs.extend(transforms(&vm.take_cues()).into_iter().map(|(_, x, _)| x));
    }
    assert_eq!(xs, (-9..=-1).rev().map(|n| n * 1000).collect::<Vec<_>>());
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Idle, "arrival releases the poll");
    assert_eq!(
        transforms(&vm.take_cues()),
        [(ActorLookup(ACTOR), -10000, 3000)],
        "the walk ends at its goal behind the start"
    );
    assert!(vm.scene.as_ref().unwrap().motion.is_none());
}

#[test]
fn npc_walk_starts_from_an_event_placement() {
    let mut data = vec![OP_SET_EVENT_POS, 4, 0x80, 2, 0x80, 2, 0x80, 2, 0x80];
    data.extend(npc_walk(OP_MOVE, 1, OP_END));
    let mut refs = WALK_REFS.to_vec();
    refs.push(5000);
    let mut vm = controller_at(
        block(ACTOR, data, vec![0], refs),
        vec![],
        &[(ACTOR, -40000)],
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.take_cues();
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(
        transforms(&vm.take_cues()),
        [(ActorLookup(ACTOR), 6000, 3000)]
    );
}

#[test]
fn npc_walk_starts_from_a_server_placement_made_after_attach() {
    let root = block(
        ACTOR,
        npc_walk(OP_MOVE, 1, OP_END),
        vec![0],
        WALK_REFS.to_vec(),
    );
    let mut vm = controller_at(root, vec![], &[]);
    vm.set_entity_positions(&std::collections::HashMap::from([(
        ACTOR,
        EventPosition {
            x: 2000,
            ..EventPosition::default()
        },
    )]));
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(
        transforms(&vm.take_cues()),
        [(ActorLookup(ACTOR), 3000, 3000)]
    );
}

#[test]
fn npc_walk_without_a_start_position_or_speed_falls_through_unprojected() {
    let unknown = block(
        ACTOR,
        npc_walk(OP_MOVE, 1, OP_END),
        vec![0],
        WALK_REFS.to_vec(),
    );
    let mut vm = controller_at(unknown, vec![], &[]);
    assert_ne!(vm.step(), StepResult::Waiting, "no start: the poll passes");
    assert!(vm.actor_work_position().is_none());
    assert!(transforms(&vm.take_cues()).is_empty());

    let mut still = WALK_REFS.to_vec();
    still[0] = 0;
    let still = block(ACTOR, npc_walk(OP_MOVE, 1, OP_END), vec![0], still);
    let mut vm = controller_at(still, vec![], &[(ACTOR, 0)]);
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(0.1);
    assert_ne!(vm.step(), StepResult::Waiting, "no speed: the poll passes");
    assert!(transforms(&vm.take_cues()).is_empty());
    assert_eq!(vm.actor_work_position().unwrap().x, 0);
}

#[test]
fn npc_walk_starts_from_a_named_actor_placement() {
    let mut data = vec![OP_SET_ACTOR_POS];
    data.extend_from_slice(&ACTOR.to_le_bytes());
    data.extend_from_slice(&[4, 0x80, 2, 0x80, 2, 0x80, 2, 0x80]);
    data.extend(npc_walk(OP_MOVE, 1, OP_END));
    let mut refs = WALK_REFS.to_vec();
    refs.push(5000);
    let mut vm = controller_at(
        block(ACTOR, data, vec![0], refs),
        vec![],
        &[(ACTOR, -40000)],
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.take_cues();
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(
        transforms(&vm.take_cues()),
        [(ActorLookup(ACTOR), 6000, 3000)]
    );
}

fn turn_cues_of(program: Vec<u8>) -> Vec<EventCue> {
    let mut vm = controller(block(ACTOR, program, vec![0], vec![]), vec![]);
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.take_cues()
}

/// An NPC's turn step belongs to 0x1E: the reference eased the 0x4A turns of event 36 without one
/// (docs/event36-op4a-turn-step-reference-implement-084c-w759-20261226.json).
#[test]
fn only_a_look_and_talk_turn_asks_for_the_turn_step() {
    let step_of = |program: Vec<u8>| {
        turn_cues_of(program).into_iter().find_map(|cue| match cue {
            EventCue::ActorLookAt { turn_step, .. } => Some(turn_step),
            _ => None,
        })
    };
    let mut look_and_talk = vec![OP_LOOK_AND_TALK];
    look_and_talk.extend(OTHER.to_le_bytes());
    look_and_talk.push(OP_YIELD_FOREVER);
    assert_eq!(step_of(look_and_talk), Some(true));

    let mut dtura = vec![OP_DTURA];
    dtura.extend(OTHER.to_le_bytes());
    dtura.extend(ACTOR.to_le_bytes());
    dtura.push(OP_YIELD_FOREVER);
    assert_eq!(step_of(dtura), Some(false));
}

/// 0x5E on the event entity and 0x6B on a named actor give a key as the idle motion; with no key
/// both stop every routine.
#[test]
fn a_keyed_stop_opcode_names_the_idle_motion() {
    for key in [*b"idl0", [0; 4]] {
        let event_entity = [&[OP_STOP_ACTION][..], &key, &[OP_YIELD_FOREVER]].concat();
        let named = [
            &[OP_STOP_NAMED_ACTION][..],
            &key,
            &OTHER.to_le_bytes(),
            &[OP_YIELD_FOREVER],
        ]
        .concat();
        for (program, actor) in [
            (event_entity, ActorLookup::EVENT_ENTITY),
            (named, ActorLookup(OTHER)),
        ] {
            let expected = if key == [0; 4] {
                EventCue::ActorStopAction { actor, key: None }
            } else {
                EventCue::ActorIdleMotion { actor, key }
            };
            let cues = turn_cues_of(program);
            assert!(cues.contains(&expected), "{cues:?}");
        }
    }
}

#[test]
fn a_look_and_talk_start_turns_the_body_but_a_lookat_sub_0_talk_start_does_not() {
    let mut look_and_talk = vec![OP_LOOK_AND_TALK];
    look_and_talk.extend(OTHER.to_le_bytes());
    look_and_talk.push(OP_YIELD_FOREVER);
    assert!(turn_cues_of(look_and_talk)
        .iter()
        .any(|cue| matches!(cue, EventCue::ActorLookAt { .. })));

    let mut lookat = vec![OP_LOOKAT, 0];
    lookat.extend(ACTOR.to_le_bytes());
    lookat.extend(OTHER.to_le_bytes());
    lookat.push(OP_YIELD_FOREVER);
    let cues = turn_cues_of(lookat);
    assert!(cues
        .iter()
        .any(|cue| matches!(cue, EventCue::ActorFlag { .. })));
    assert!(!cues
        .iter()
        .any(|cue| matches!(cue, EventCue::ActorLookAt { .. })));
}

// Amaura's cs 955 walk request (zone 230, entry at script offset 752): 0x59 case 4 on the event
// entity with value-table entry 30 (11), then the walk. Her root task stays parked at 629, so the
// 0x32 that follows it never runs; the walk carries 1.1 yalm/s, not the 5.0 default
// (docs/cs955-amaura-speed-source-20261221.json).
#[test]
fn entity_speed_case_4_on_the_event_entity_sets_its_walk_speed() {
    const AMAURA: u32 = 0x010E_601F;
    let mut data = vec![0x59, 0x04, 0xf8, 0xff, 0xff, 0x7f, 0x1e, 0x80];
    data.extend([
        OP_MOVE,
        0,
        0x27,
        0x80,
        0x28,
        0x80,
        0x1d,
        0x80,
        OP_YIELD_FOREVER,
    ]);
    let mut references = vec![0; 41];
    references[30] = 11;
    references[39] = 1000;
    references[40] = 2000;
    let mut vm = controller(block(AMAURA, data, vec![0], references), vec![]);
    assert_eq!(vm.step(), StepResult::Waiting);
    let speeds: Vec<i32> = vm
        .take_cues()
        .iter()
        .filter_map(|cue| match cue {
            EventCue::ActorMove { speed, .. } => Some(*speed),
            _ => None,
        })
        .collect();
    assert!(!speeds.is_empty(), "the walk must start");
    assert!(
        speeds.iter().all(|&speed| speed == 11),
        "the walk carries the case 4 speed: {speeds:?}"
    );
}

// Case 4 writes the named actor's context, so another actor's later walk carries the speed.
#[test]
fn entity_speed_case_4_sets_another_actor_speed() {
    let mut root = vec![0x59, 0x04];
    root.extend(OTHER.to_le_bytes());
    root.extend([1, 0x80, OP_YIELD_FOREVER]);
    let other = block(OTHER, move_program(0), vec![0, 0], vec![0, 10000, 0]);
    let mut vm = controller(block(ACTOR, root, vec![0], vec![0, 30, 0]), vec![other]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.push_request(OTHER, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.take_cues().iter().any(|cue| matches!(cue,
        EventCue::ActorMove { actor, speed: 30, .. } if *actor == ActorLookup(OTHER)
    )));
}

/// 0x3A, 0x3B and 0x65 read any loaded actor. An actor that is not loaded
/// leaves the 0x3A and 0x3B work values and gives the distance 0.
#[test]
fn position_reads_cover_every_loaded_actor() {
    const ABSENT: u32 = OTHER + 1;
    const SENTINEL: i32 = -7;
    let position = EventPosition {
        x: 3_000,
        y: -4_000,
        z: 12_000,
        heading: 5_000,
    };
    let run = |target: u32| {
        let mut data = vec![OP_GET_POSITION];
        data.extend(target.to_le_bytes());
        data.extend([0, 0, 1, 0, 2, 0, OP_GET_HEADING]);
        data.extend(target.to_le_bytes());
        data.extend([3, 0, OP_ACTOR_DISTANCE, 4, 0]);
        data.extend(ZONE_PLAYER_ACTOR.to_le_bytes());
        data.extend(target.to_le_bytes());
        data.push(OP_YIELD_FOREVER);
        let mut vm = controller(block(ACTOR, data, vec![0], vec![]), vec![]);
        vm.set_entity_positions(&std::collections::HashMap::from([(OTHER, position)]));
        vm.actor_state.lock().unwrap().work_local[..5].fill(SENTINEL as u32);
        assert_eq!(vm.step(), StepResult::Waiting);
        let state = vm.actor_state.lock().unwrap();
        std::array::from_fn::<i32, 5, _>(|slot| state.work_local[slot] as i32)
    };
    assert_eq!(run(OTHER), [3_000, 12_000, -4_000, 904, 13_000]);
    assert_eq!(run(ZONE_PLAYER_ACTOR), [0; 5]);
    assert_eq!(run(ABSENT), [SENTINEL, SENTINEL, SENTINEL, SENTINEL, 0]);
}

#[test]
fn a_speed_for_another_actor_is_dropped_without_a_scene() {
    let speed_for = |target: u32| {
        let [a, b, c, d] = target.to_le_bytes();
        let data = vec![OP_ENTITYSPEED, 4, a, b, c, d, 0, 0x80, OP_YIELD_FOREVER];
        let root = block(ACTOR, data, vec![0], vec![100]);
        let mut vm = EventVm::start(&root, 7, 1, vec![]).unwrap();
        vm.step();
        vm.movement_speed()
    };
    assert_eq!(speed_for(ActorLookup::EVENT_ENTITY.0), 100);
    assert_eq!(speed_for(OTHER), INITIAL_ACTOR_SPEED);
}
