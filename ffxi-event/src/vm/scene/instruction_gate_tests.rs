use super::*;
use crate::vm::{Park, OP_ACTOR_NOP, OP_END, OP_MESSAGE, OP_MESWAIT, OP_SENDTAG};

const ROOT: u32 = 0x0100_0001;
const OTHER: u32 = ROOT + 1;

fn block(actor: u32, data: Vec<u8>, entries: Vec<u16>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![7; entries.len()],
        event_offsets: entries,
        references: vec![123],
        event_data: data,
    }
}

fn reseed_fixture(bootstrap: Vec<u8>, after: Vec<u8>) -> EventVm {
    let mut data = bootstrap;
    data.resize(16, OP_END);
    data.push(OP_ACTOR_NOP);
    data.extend(ROOT.to_le_bytes());
    data.extend(after);
    EventVm::start(&block(ROOT, data, vec![0]), 7, 1, vec![]).unwrap()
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
fn message_reseeding_preserves_the_frame_without_blocking_an_unrelated_instruction() {
    let mut vm = reseed_fixture(
        vec![OP_MESSAGE, 0, 0x80, OP_MESWAIT],
        vec![OP_MESWAIT, OP_END],
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.take_message_publications().len(), 1);
    let message = vm.pending_message.clone();
    vm.set_task_wait_remaining(19.0);
    vm.actor_state.lock().unwrap().jump_index = 1;
    vm.exec_pointer = 16;
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 21);
    assert_eq!(vm.pending_message, message);
    assert!(vm.frame_displayed());
    assert_eq!(vm.task_wait_remaining(), 19.0);
    assert_eq!(vm.actor_state.lock().unwrap().jump_index, 1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 21);
    vm.dismiss_message();
    assert_eq!(vm.step(), StepResult::Done);
    assert!(!vm.frame_displayed());
}

#[test]
fn pending_reseeding_preserves_payload_and_ack_does_not_skip_an_instruction() {
    let mut vm = reseed_fixture(
        vec![OP_SENDTAG, 0, OP_SENDTAG, 1],
        vec![OP_SENDTAG, 1, OP_END],
    );
    assert!(matches!(vm.step(), StepResult::AwaitServerAck(_)));
    let request = vm.pending_tag();
    vm.exec_pointer = 16;
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 21);
    assert_eq!(vm.pending_tag(), request);
    assert_eq!(vm.step(), StepResult::AwaitServerAck(request.unwrap()));
    vm.ack_server();
    assert_eq!(vm.exec_pointer(), 21);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 23);
    assert_eq!(vm.park(), Park::Yield);
    assert!(vm.pending_tag().is_none());
    assert_eq!(vm.step(), StepResult::Done);
}

#[test]
fn a_message_poll_in_another_actor_waits_on_the_shared_marker() {
    let root = block(ROOT, vec![OP_MESSAGE, 0, 0x80, OP_MESWAIT, OP_END], vec![0]);
    let other = block(OTHER, vec![OP_MESWAIT, OP_END], vec![0, 0]);
    let mut vm = controller(root, vec![other]);
    assert!(vm.push_request(OTHER, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.take_message_publications().len(), 1);
    assert_eq!(vm.with_child_vm(OTHER, 0, |child| child.exec_pointer()), 0);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.with_child_vm(OTHER, 0, |child| child.exec_pointer()), 0);
    vm.dismiss_message();
    assert_eq!(vm.step(), StepResult::Done);
    assert!(!vm.frame_displayed());
}

#[test]
fn a_send_tag_poll_in_another_actor_does_not_construct_a_second_request() {
    let root = block(ROOT, vec![OP_SENDTAG, 0, OP_SENDTAG, 1, OP_END], vec![0]);
    let mut data = vec![OP_ACTOR_NOP];
    data.extend(OTHER.to_le_bytes());
    data.extend([OP_SENDTAG, 1, OP_END]);
    let mut vm = controller(root, vec![block(OTHER, data, vec![0, 0])]);
    assert!(vm.push_request(OTHER, 8, 1));
    assert!(matches!(vm.step(), StepResult::AwaitServerAck(_)));
    let request = vm.pending_tag();
    assert_eq!(vm.with_child_vm(OTHER, 0, |child| child.exec_pointer()), 5);
    assert!(matches!(vm.step(), StepResult::AwaitServerAck(_)));
    assert_eq!(vm.with_child_vm(OTHER, 0, |child| child.exec_pointer()), 5);
    assert!(vm.with_child_vm(OTHER, 0, |child| child.pending_ack.is_none()));
    assert_eq!(vm.pending_tag(), request);
    vm.ack_server();
    assert_eq!(vm.exec_pointer(), 2);
    assert_eq!(vm.with_child_vm(OTHER, 0, |child| child.exec_pointer()), 5);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 4);
    assert_eq!(vm.with_child_vm(OTHER, 0, |child| child.exec_pointer()), 7);
    assert_eq!(vm.step(), StepResult::Done);
}

#[test]
fn acknowledgement_while_reseeded_on_nonpoll_code_preserves_the_new_pc() {
    let mut vm = reseed_fixture(vec![OP_SENDTAG, 0, OP_SENDTAG, 1], vec![OP_END]);
    assert!(matches!(vm.step(), StepResult::AwaitServerAck(_)));
    vm.exec_pointer = 16;
    vm.ack_server();
    assert_eq!(vm.exec_pointer(), 16);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 21);
}

#[test]
fn cancellation_clears_shared_signals_and_scope_disposal_releases_them() {
    let root = block(ROOT, vec![OP_MESSAGE, 0, 0x80, OP_MESWAIT, OP_END], vec![0]);
    let other = block(OTHER, vec![OP_SENDTAG, 0, OP_SENDTAG, 1], vec![0, 0]);
    let mut vm = controller(root, vec![other]);
    assert!(vm.push_request(OTHER, 8, 1));
    let weak = Arc::downgrade(&vm.event_signals);
    assert!(matches!(vm.step(), StepResult::AwaitServerAck(_)));
    assert_eq!(vm.take_message_publications().len(), 1);
    assert!(vm.with_child_vm(OTHER, 0, |child| Arc::ptr_eq(
        &child.event_signals,
        &weak.upgrade().unwrap()
    )));
    assert!(vm.event_signals.lock().unwrap().send_tag_pending);
    assert!(vm.pending_tag().is_some());
    vm.force_cancel();
    assert_eq!(vm.step(), StepResult::Cancelled);
    assert!(!vm.frame_displayed());
    assert!(!vm.event_signals.lock().unwrap().send_tag_pending);
    drop(vm);
    assert!(weak.upgrade().is_none());
}

#[test]
fn replacement_bodies_bind_to_the_controller_signal_owner() {
    let root = block(ROOT, vec![OP_MESSAGE, 0, 0x80, OP_MESWAIT, OP_END], vec![0]);
    let other = block(OTHER, vec![OP_MESWAIT, OP_END], vec![0, 0]);
    let mut vm = controller(root, vec![other.clone()]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.take_message_publications().len(), 1);
    assert!(vm.push_request(OTHER, 8, 1));
    let scene = vm.scene.as_ref().unwrap();
    let scheduler = scene.scheduler.get().unwrap();
    let key = scheduler.lock().unwrap().child_keys()[0];
    let mut replacement = EventVm::start_at_shared(&other, 0, 1, vec![], vm.work_zone.clone());
    replacement.shared_player = vm.shared_player.clone();
    replacement.attach_task_scene(
        scene.dat.clone(),
        OTHER,
        EventPosition::default(),
        SchedulerLink::Task(Arc::downgrade(&scheduler)),
        key,
    );
    assert!(Arc::ptr_eq(&replacement.event_signals, &vm.event_signals));
    scheduler.lock().unwrap().record_mut(key).unwrap().body =
        Some(TaskBody::Vm(Box::new(replacement)));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.with_child_vm(OTHER, 0, |child| child.exec_pointer()), 0);
    vm.dismiss_message();
    assert_eq!(vm.step(), StepResult::Done);
}
