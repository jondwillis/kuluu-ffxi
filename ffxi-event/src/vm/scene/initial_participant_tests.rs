use super::*;
use crate::vm::{
    OP_END, OP_JUMP, OP_MESSAGE, OP_MESWAIT, OP_RETURN, OP_SENDTAG, OP_SLEEP, OP_WAIT,
    OP_YIELD_FOREVER,
};
use ffxi_dat::event_dat::EVENT_ID_WILDCARD;

const ROOT: u32 = 0x0100_0001;
const OTHER: u32 = ROOT + 1;

fn block(actor: u32, ids: Vec<u16>, offsets: Vec<u16>, data: Vec<u8>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: ids,
        event_offsets: offsets,
        references: vec![],
        event_data: data,
    }
}

fn controller(root: EventBlock, others: Vec<EventBlock>, event: u16) -> EventVm {
    let mut vm = EventVm::start(&root, event, 1, vec![]).unwrap();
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

fn participant(actor: u32, initial: &[u8], selected: &[u8], references: Vec<u32>) -> EventBlock {
    let mut event = block(
        actor,
        vec![0, 7],
        vec![0, initial.len() as u16],
        [initial, selected].concat(),
    );
    event.references = references;
    event
}

#[test]
fn owner_planning_retains_wildcard_and_selected_end_participants() {
    let dat = EventDat {
        blocks: vec![
            block(ROOT, vec![7], vec![0], vec![OP_YIELD_FOREVER]),
            block(OTHER, vec![EVENT_ID_WILDCARD], vec![0], vec![OP_END]),
            block(OTHER + 1, vec![7], vec![0], vec![OP_END]),
            block(OTHER + 2, vec![8], vec![0], vec![OP_YIELD_FOREVER]),
        ],
    };
    let participants = EventVm::owner_blocks(&dat, 7);
    assert_eq!(
        participants
            .iter()
            .map(|(block, _)| block.actor)
            .collect::<Vec<_>>(),
        vec![ROOT, OTHER, OTHER + 1]
    );
}

#[test]
fn root_initial_tag_uses_its_directory_ordinal() {
    let root = block(ROOT, vec![0, 7], vec![0, 1], vec![OP_END, OP_YIELD_FOREVER]);
    let vm = controller(root, vec![], 7);
    assert_eq!(vm.exec_pointer(), 1);
    assert!(vm.request_queued(ROOT, 1));
    assert!(!vm.request_queued(ROOT, 0));
}

#[test]
fn initial_owner_messages_arrive_in_admission_order_before_selected_dispatch() {
    let speaking = |actor, message| {
        participant(
            actor,
            &[OP_MESSAGE, 0, 0x80, OP_MESWAIT],
            &[OP_MESWAIT, OP_END],
            vec![message],
        )
    };
    let other = speaking(OTHER, 22);
    let mut vm = controller(speaking(ROOT, 11), vec![other.clone()], 7);
    vm.spawn_owner(&other, 1);
    vm.spawn_owner(&other, 1);
    let messages: Vec<_> = vm
        .take_message_publications()
        .into_iter()
        .map(|message| (message.message_id, message.speaker_index))
        .collect();
    assert_eq!(messages, [(11, Some(1)), (22, Some(2))]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 4);
    assert_eq!(vm.with_child_vm(OTHER, 0, |child| child.exec_pointer()), 4);
    assert!(vm.take_message_publications().is_empty());
}

#[test]
fn a_secondary_bootstrap_observes_the_existing_message_or_server_poll() {
    let message = [OP_MESSAGE, 0, 0x80, OP_MESWAIT];
    let send = [OP_SENDTAG, 0, OP_SENDTAG, 1];
    for (first, second, expected_messages, expected_actions) in [
        (&message[..], &[OP_MESWAIT, OP_SENDTAG, 0][..], 1, 0),
        (&send[..], &[OP_SENDTAG, 1, OP_MESSAGE, 0, 0x80][..], 0, 1),
        (&message[..], &send[..], 1, 1),
        (&send[..], &message[..], 1, 1),
    ] {
        let other = participant(OTHER, second, &[OP_YIELD_FOREVER], vec![22]);
        let root = participant(ROOT, first, &[OP_YIELD_FOREVER], vec![11]);
        let mut vm = controller(root, vec![other.clone()], 7);
        vm.spawn_owner(&other, 1);
        assert_eq!(vm.take_message_publications().len(), expected_messages);
        assert_eq!(vm.take_scene_actions().len(), expected_actions);
        assert_eq!(vm.frame_displayed(), expected_messages != 0);
        assert_eq!(vm.pending_tag().is_some(), expected_actions != 0);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert!(vm.take_message_publications().is_empty());
        assert!(vm.take_scene_actions().is_empty());
    }
}

#[test]
fn a_secondary_selected_return_resumes_its_own_bootstrap_caller() {
    let initial = [OP_JUMP, 4, 0, OP_YIELD_FOREVER, OP_YIELD_FOREVER];
    let other = participant(OTHER, &initial, &[OP_RETURN], vec![]);
    for first in [
        &[OP_MESSAGE, 0, 0x80, OP_MESWAIT][..],
        &[OP_SENDTAG, 0, OP_SENDTAG, 1][..],
    ] {
        let root = participant(ROOT, first, &[OP_YIELD_FOREVER], vec![11]);
        let mut vm = controller(root, vec![other.clone()], 7);
        vm.spawn_owner(&other, 1);
        assert_eq!(
            vm.with_child_vm(OTHER, 0, |child| child.actor_state.lock().unwrap().jump_index),
            1
        );
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.with_child_vm(OTHER, 0, |child| child.exec_pointer()), 3);
        assert_eq!(vm.actor_state.lock().unwrap().jump_index, 0);
    }
}

#[test]
fn root_bootstrap_wait_survives_attaching_its_scene_record() {
    let root = participant(ROOT, &[OP_WAIT, 0, 0x80], &[OP_WAIT, 1, 0x80], vec![60, 99]);
    let vm = controller(root, vec![], 7);
    assert_eq!(vm.task_wait_remaining(), 60.0);
}

#[test]
fn selected_waits_consume_the_secondary_bootstrap_timer() {
    let program = |op, reference| {
        let mut bytes = vec![op];
        if op == OP_WAIT {
            bytes.extend([reference, 0x80]);
        }
        bytes.push(OP_YIELD_FOREVER);
        bytes
    };
    for units in [1, 2] {
        let elapsed = std::time::Duration::from_secs_f32(units as f32 / 60.0);
        for (initial, duration) in [
            (OP_WAIT, 0),
            (OP_WAIT, 1),
            (OP_WAIT, 2),
            (OP_WAIT, 60),
            (OP_SLEEP, 16),
        ] {
            for (selected, selected_duration) in [(OP_WAIT, 99), (OP_SLEEP, 16)] {
                let root = participant(
                    ROOT,
                    &[OP_MESSAGE, 0, 0x80, OP_MESWAIT],
                    &[OP_MESWAIT],
                    vec![11],
                );
                let other = participant(
                    OTHER,
                    &program(initial, 0),
                    &program(selected, 1),
                    vec![duration, 99],
                );
                let mut vm = EventVm::start_with_elapsed(&root, 7, 1, vec![], elapsed).unwrap();
                vm.attach_scene(
                    Arc::new(EventDat {
                        blocks: vec![root, other.clone()],
                    }),
                    ROOT,
                    EventPosition::default(),
                );
                vm.spawn_owner(&other, 1);
                let remaining = duration as f32 - units as f32;
                let timer = |vm: &mut EventVm| {
                    vm.with_child_vm(OTHER, 0, |child| child.task_wait_remaining())
                };
                assert_eq!(timer(&mut vm), remaining);
                vm.tick(elapsed.as_secs_f32());
                assert_eq!(vm.step(), StepResult::Waiting);
                let before = if remaining < 0.0 {
                    selected_duration as f32
                } else {
                    remaining
                };
                assert_eq!(timer(&mut vm), before - units as f32);
                assert!(vm.frame_displayed());
            }
        }
    }
}

#[test]
fn aliased_owner_offsets_keep_the_selected_ordinal() {
    let root = block(ROOT, vec![7], vec![0], vec![OP_YIELD_FOREVER]);
    let child = block(
        OTHER,
        vec![0, EVENT_ID_WILDCARD, 7, 7],
        vec![0, 0, 0, 0],
        vec![OP_YIELD_FOREVER],
    );
    let mut vm = controller(root, vec![child], 7);
    let dat = vm.scene.as_ref().unwrap().dat.clone();
    let owners = EventVm::owner_blocks(&dat, 7);
    let (owner, ordinal) = owners
        .into_iter()
        .find(|(block, _)| block.actor == OTHER)
        .unwrap();
    assert_eq!(ordinal, 2);
    vm.spawn_owner(owner, ordinal);
    assert!(vm.request_queued(OTHER, 2));
    assert!(!vm.request_queued(OTHER, 0));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.with_child_vm(OTHER, 0, |child| child.exec_pointer()), 0);
}

#[test]
fn ordinal_256_uses_its_own_offset_and_stores_tag_zero() {
    let mut ids = vec![0; 257];
    ids[256] = 7;
    let mut offsets = vec![0; 257];
    offsets[256] = 1;
    let owner = block(OTHER, ids, offsets, vec![OP_END, OP_YIELD_FOREVER]);
    let root = block(ROOT, vec![7], vec![0], vec![OP_YIELD_FOREVER]);
    let mut vm = controller(root, vec![owner.clone()], 7);
    vm.spawn_owner(&owner, 256);
    assert!(vm.request_queued(OTHER, 0));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.with_child_vm(OTHER, 0, |child| child.exec_pointer()), 1);
}

#[test]
fn wildcard_ordinal_and_end_context_survive_until_scope_disposal() {
    let root = block(ROOT, vec![7], vec![0], vec![OP_YIELD_FOREVER]);
    let owner = block(OTHER, vec![0, EVENT_ID_WILDCARD], vec![0, 0], vec![OP_END]);
    let mut vm = controller(root, vec![owner.clone()], 7);
    vm.spawn_owner(&owner, 1);
    let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
    let state = scheduler
        .lock()
        .unwrap()
        .actors
        .get(&OTHER)
        .unwrap()
        .state
        .clone();
    let weak = Arc::downgrade(&state);
    drop(state);
    assert!(vm.request_queued(OTHER, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(!vm.request_queued(OTHER, 1));
    assert!(weak.upgrade().is_some());
    drop(scheduler);
    drop(vm);
    assert!(weak.upgrade().is_none());
}
