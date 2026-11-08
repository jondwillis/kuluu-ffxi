use super::*;
use crate::vm::{OP_END, OP_YIELD_FOREVER};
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
