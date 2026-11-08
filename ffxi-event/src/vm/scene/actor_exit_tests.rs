use super::*;
use crate::vm::{Park, OP_ACTOR_NOP, OP_END, OP_WAIT, OP_YIELD_FOREVER};

const ROOT: u32 = 0x0100_0001;
const OTHER: u32 = ROOT + 1;

fn program(actor: u32) -> Vec<u8> {
    let mut bytes = vec![OP_ACTOR_NOP];
    bytes.extend(actor.to_le_bytes());
    bytes.push(OP_END);
    bytes
}

fn block(actor: u32, data: Vec<u8>, entries: Vec<u16>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![7; entries.len()],
        event_offsets: entries,
        references: vec![30],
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
fn early_exit_advances_once_without_touching_timers_or_emitting_commands() {
    for target in [ROOT, OTHER, OTHER + 1] {
        for remaining in [-1.0, 0.0, 19.0] {
            let root = block(ROOT, program(target), vec![0]);
            let mut vm = EventVm::start(&root, 7, 1, vec![]).unwrap();
            vm.actor_types.insert(OTHER, 2);
            vm.set_task_wait_remaining(remaining);
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.exec_pointer(), 5);
            assert_eq!(vm.task_wait_remaining(), remaining);
            assert_eq!(vm.park(), Park::Yield);
            assert!(vm.is_waiting());
            assert!(vm.wait.is_none());
            assert!(vm.take_cues().is_empty());
            assert!(vm.take_scene_actions().is_empty());
            assert_eq!(vm.oob_reads(), 0);
            assert_eq!(vm.step(), StepResult::Done);
            assert_eq!(vm.park(), Park::EventCompletion);
        }
    }
}

#[test]
fn selected_requested_slots_advance_before_their_next_dispatch() {
    for slot in [0, 7, 15] {
        let root = block(ROOT, vec![OP_YIELD_FOREVER], vec![0]);
        let mut bytes = vec![OP_YIELD_FOREVER];
        bytes.extend(program(OTHER));
        let child = block(OTHER, bytes, vec![1; 17]);
        let mut vm = controller(root, vec![child]);
        for tag in 1..(16 - slot) {
            assert!(vm.push_request(OTHER, 32, tag as u8));
        }
        assert!(vm.push_request(OTHER, 8, (16 - slot) as u8));
        let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
        let key = scheduler
            .lock()
            .unwrap()
            .child_keys()
            .into_iter()
            .find(|key| key.slot == slot)
            .unwrap();
        scheduler
            .lock()
            .unwrap()
            .record_mut(key)
            .unwrap()
            .wait_remaining = 19.0;
        assert_eq!(vm.step(), StepResult::Waiting);
        vm.with_task_vm(key, |child| {
            assert_eq!(child.exec_pointer(), 6);
            assert_eq!(child.task_wait_remaining(), 19.0);
            assert_eq!(child.park(), Park::Yield);
        })
        .unwrap();
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(
            scheduler.lock().unwrap().record(key).unwrap().priority,
            u8::MAX
        );
        vm.force_cancel();
        assert_eq!(vm.step(), StepResult::Cancelled);
    }
}

#[test]
fn preemption_preserves_the_root_yield_until_selection_returns() {
    let mut bytes = program(OTHER);
    bytes.push(OP_YIELD_FOREVER);
    let root = block(ROOT, bytes, vec![0, 6]);
    let mut vm = controller(root, vec![]);
    assert!(vm.push_request(ROOT, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 0);
    vm.with_child_vm(ROOT, 0, |child| child.finished = true);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 0);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 5);
    assert_eq!(vm.park(), Park::Yield);
    assert_eq!(vm.step(), StepResult::Idle);
}

#[test]
fn early_exit_preserves_the_following_wait_and_cancellation() {
    let mut bytes = program(OTHER);
    bytes.truncate(5);
    bytes.extend([OP_WAIT, 0, 0x80, OP_END]);
    let mut vm = controller(block(ROOT, bytes, vec![0]), vec![]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.task_wait_remaining(), -1.0);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.task_wait_remaining(), 30.0);
    assert_eq!(vm.park(), Park::TimedWait);
    vm.tick(0.25);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.task_wait_remaining(), 15.0);
    vm.force_cancel();
    assert_eq!(vm.step(), StepResult::Cancelled);
    assert_eq!(vm.park(), Park::None);
}

#[test]
fn a_previous_root_yield_does_not_hide_the_next_selected_child_hold() {
    let mut bytes = program(OTHER);
    bytes.push(OP_YIELD_FOREVER);
    let mut vm = controller(block(ROOT, bytes, vec![0, 6]), vec![]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.park(), Park::Yield);
    assert!(vm.push_request(ROOT, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 5);
    assert_eq!(vm.park(), Park::Hold);
    vm.force_cancel();
    assert_eq!(vm.step(), StepResult::Cancelled);
}
