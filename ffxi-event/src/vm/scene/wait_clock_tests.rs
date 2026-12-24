use super::*;
use crate::vm::{Park, OP_END, OP_SLEEP, OP_WAIT, OP_YIELD_FOREVER};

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

#[test]
fn wait_release_yields_before_the_following_opcode() {
    let root = block(ACTOR, vec![OP_WAIT, 0, 0x80, OP_END], vec![0], vec![1]);
    let mut vm = EventVm::start(&root, 7, 1, vec![]).unwrap();
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.tick(2.0 / 60.0);
    assert_eq!(vm.exec_pointer(), 0);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 3);
    assert_eq!(vm.park(), Park::Yield);
    assert_eq!(vm.step(), StepResult::Done);
}

#[test]
fn zero_boundary_and_initial_elapsed_match_in_scene_and_standalone() {
    for scene in [false, true] {
        for (program, units, advance) in [
            (vec![OP_WAIT, 0, 0x80, OP_END], 30.0, 3),
            (vec![OP_SLEEP, OP_END], 16.0, 1),
        ] {
            let root = block(ACTOR, program, vec![0], vec![30]);
            let mut vm = if scene {
                controller(root, vec![])
            } else {
                EventVm::start(&root, 7, 1, vec![]).unwrap()
            };
            vm.tick(units / 60.0);
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.task_wait_remaining(), 0.0);
            assert_eq!(vm.exec_pointer(), 0);
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.task_wait_remaining(), 0.0);
            vm.tick(0.25);
            assert_eq!(vm.exec_pointer(), 0);
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.exec_pointer(), advance);
            assert_eq!(vm.task_wait_remaining(), -15.0);
            assert_eq!(
                vm.step(),
                if scene {
                    StepResult::Idle
                } else {
                    StepResult::Done
                }
            );
        }
    }
}

#[test]
fn active_wait_does_not_reload_a_changed_work_operand() {
    let mut root = block(ACTOR, vec![OP_WAIT, 0, 0x10, OP_END], vec![3, 0], vec![]);
    root.event_ids = vec![0, 7];
    let mut vm = controller(root, vec![]);
    vm.work_zone.lock().unwrap()[0] = 60;
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.work_zone.lock().unwrap()[0] = 999;
    vm.tick(0.5);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.task_wait_remaining(), 30.0);
    vm.tick(0.75);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 3);
    assert_eq!(vm.step(), StepResult::Idle);
}

#[test]
fn later_actor_insertions_receive_the_same_pass_delta_once() {
    let mut program = vec![OP_REQSET, 8];
    program.extend(OTHER.to_le_bytes());
    program.extend([1, OP_WAIT, 0, 0x80, OP_END]);
    let root = block(ACTOR, program, vec![0], vec![60]);
    let child = block(OTHER, vec![OP_WAIT, 0, 0x80, OP_END], vec![0, 0], vec![30]);
    let mut vm = controller(root, vec![child]);
    vm.tick(0.25);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.task_wait_remaining(), 45.0);
    assert_eq!(
        vm.with_child_vm(OTHER, 0, |child| child.task_wait_remaining()),
        15.0
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.task_wait_remaining(), 45.0);
    assert_eq!(
        vm.with_child_vm(OTHER, 0, |child| child.task_wait_remaining()),
        15.0
    );
}

#[test]
fn replacing_a_task_body_preserves_the_record_clock() {
    let root = block(ACTOR, vec![OP_YIELD_FOREVER], vec![0], vec![]);
    let child = block(
        OTHER,
        vec![OP_WAIT, 0, 0x80, OP_END, OP_WAIT, 1, 0x80, OP_END],
        vec![0, 0, 4],
        vec![60, 999],
    );
    let mut vm = controller(root, vec![child.clone()]);
    assert!(vm.push_request(OTHER, 8, 1));
    vm.tick(0.5);
    assert_eq!(vm.step(), StepResult::Waiting);
    let scene = vm.scene.as_ref().unwrap();
    let scheduler = scene.scheduler.get().unwrap();
    let key = scheduler.lock().unwrap().child_keys()[0];
    let mut replacement = EventVm::start_at_shared(&child, 4, 1, vec![], vm.work_zone.clone());
    replacement.shared_player = vm.shared_player.clone();
    replacement.attach_task_scene(
        scene.dat.clone(),
        OTHER,
        EventPosition::default(),
        SchedulerLink::Task(Arc::downgrade(&scheduler)),
        key,
    );
    scheduler.lock().unwrap().record_mut(key).unwrap().body =
        Some(TaskBody::Vm(Box::new(replacement)));
    vm.tick(0.25);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(
        vm.with_child_vm(OTHER, 0, |child| child.task_wait_remaining()),
        15.0
    );
    vm.tick(0.5);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.with_child_vm(OTHER, 0, |child| child.exec_pointer()), 7);
}

#[test]
fn retired_records_reset_the_timer_before_reuse() {
    let root = block(ACTOR, vec![OP_YIELD_FOREVER], vec![0], vec![]);
    let child = block(
        OTHER,
        vec![OP_WAIT, 0, 0x80, OP_END],
        vec![0, 0, 0],
        vec![60],
    );
    let mut vm = controller(root, vec![child]);
    assert!(vm.push_request(OTHER, 8, 1));
    vm.tick(0.5);
    assert_eq!(vm.step(), StepResult::Waiting);
    let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
    let key = scheduler.lock().unwrap().child_keys()[0];
    vm.with_child_vm(OTHER, 0, |child| child.finished = true);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(
        scheduler
            .lock()
            .unwrap()
            .record(key)
            .unwrap()
            .wait_remaining,
        -1.0
    );
    assert!(vm.push_request(OTHER, 8, 2));
    let reused = scheduler.lock().unwrap().child_keys()[0];
    assert_eq!(key.slot, reused.slot);
    assert_ne!(key.generation, reused.generation);
    vm.tick(0.25);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(
        vm.with_child_vm(OTHER, 0, |child| child.task_wait_remaining()),
        45.0
    );
}

#[test]
fn external_move_holds_keep_ticking_while_the_record_is_suspended() {
    let root = block(
        ACTOR,
        vec![OP_WAIT, 0, 0x80, OP_YIELD_FOREVER],
        vec![0, 3],
        vec![60],
    );
    let mut vm = controller(root, vec![]);
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.hold_move(ActorLookup(OTHER), 30.0);
    let key = *b"test";
    vm.hold_action(ActorLookup(OTHER), key, 30.0);
    assert!(vm.push_request(ACTOR, 8, 1));
    vm.tick(1.0);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.task_wait_remaining(), 60.0);
    assert!(!vm.move_running(ActorLookup(OTHER)));
    vm.tick(0.0);
    assert!(!vm.action_running(ActorLookup(OTHER), key));
}
