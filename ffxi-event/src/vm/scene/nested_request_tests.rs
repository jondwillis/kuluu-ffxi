//! Requests that a descendant task inserts go to the one event scheduler, per
//! docs/event-scheduler-request-observations.json (`actor_update_order`) and
//! docs/event-canonical-scheduler-verification.json.

use super::*;
use crate::vm::{OP_END, OP_GET_STORE, OP_YIELD_FOREVER};

const FIRST: u32 = 0x0100_0001;
const SECOND: u32 = FIRST + 1;

fn block(actor: u32, program: Vec<u8>, entries: Vec<u16>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![7; entries.len()],
        event_offsets: entries,
        references: vec![],
        event_data: program,
    }
}

fn controller(root: EventBlock, others: Vec<EventBlock>) -> EventVm {
    let mut vm = EventVm::start_at(&root, usize::from(root.event_offsets[0]), 1, vec![]);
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

/// The root waits forever, so only requested tasks make progress.
fn waiting_root(others: Vec<EventBlock>) -> EventVm {
    controller(
        block(ZONE_PLAYER_ACTOR, vec![OP_YIELD_FOREVER], vec![0]),
        others,
    )
}

fn reqset(actor: u32, tag: u8) -> Vec<u8> {
    let mut bytes = vec![OP_REQSET, 8];
    bytes.extend(actor.to_le_bytes());
    bytes.push(tag);
    bytes
}

/// Opcode 0x67 emits `HudHide { hide: true }`.
fn hide() -> Vec<u8> {
    vec![0x67, 0, 0, 0, 0]
}

/// Opcode 0x68 emits `HudHide { hide: false }`.
fn show() -> Vec<u8> {
    vec![0x68]
}

/// Opcode 0x56 ends this task's update.
fn yield_update(actor: u32) -> Vec<u8> {
    let mut bytes = vec![0x56];
    bytes.extend(actor.to_le_bytes());
    bytes
}

fn scheduler(vm: &EventVm) -> Arc<Mutex<Scheduler>> {
    vm.scene.as_ref().unwrap().scheduler.get().unwrap()
}

#[test]
fn a_descendant_insertion_follows_the_actor_pass_order() {
    for (source, target) in [(FIRST, SECOND), (SECOND, FIRST), (FIRST, FIRST)] {
        let mut program = reqset(target, 2);
        program.push(OP_END);
        let entry = program.len() as u16;
        program.extend(hide());
        program.push(OP_END);
        let mut blocks = vec![block(source, program.clone(), vec![0, 0, entry])];
        if source != target {
            blocks[0].event_offsets.truncate(2);
            let mut target_program = vec![OP_END];
            target_program.extend(hide());
            target_program.push(OP_END);
            blocks.push(block(target, target_program, vec![0, 0, 1]));
        }
        let mut vm = waiting_root(blocks);
        assert!(vm.push_request(source, 8, 1));
        assert_eq!(vm.step(), StepResult::Waiting);
        if target <= source {
            assert!(vm.take_cues().is_empty(), "{source:#x} -> {target:#x}");
            assert_eq!(vm.step(), StepResult::Waiting);
        }
        assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert!(vm.take_cues().is_empty());
        assert!(vm.active_requests(target).is_empty());
    }
}

#[test]
fn one_selected_request_per_actor_runs_each_update_across_root_and_descendant_requests() {
    let mut root = Vec::new();
    for _ in 0..3 {
        root.extend(hide());
        root.extend(yield_update(FIRST));
    }
    root.push(OP_YIELD_FOREVER);
    let entry = root.len() as u16;
    root.extend(show());
    root.extend(yield_update(FIRST));
    root.extend(show());
    root.push(OP_END);
    let mut child = reqset(FIRST, 1);
    child.push(OP_YIELD_FOREVER);
    let mut vm = controller(
        block(FIRST, root, vec![0, entry]),
        vec![block(SECOND, child, vec![7, 0])],
    );
    assert!(vm.push_request(SECOND, 8, 1));
    let hide = EventCue::HudHide { hide: true };
    let show = EventCue::HudHide { hide: false };
    // The SECOND task inserts FIRST tag 1 after FIRST's turn, so it waits a pass.
    for (cue, root_pc, first_requests) in
        [(hide, 10, 2), (show, 10, 2), (show, 10, 1), (hide, 20, 1)]
    {
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.take_cues(), [cue]);
        assert_eq!(vm.exec_pointer(), root_pc);
        assert_eq!(vm.active_requests(FIRST).len(), first_requests);
        assert_eq!(vm.active_requests(SECOND).len(), 1);
    }
}

#[test]
fn a_descendant_inserted_execend_completes_the_event_once() {
    let mut root = vec![OP_YIELD_FOREVER];
    let entry = root.len() as u16;
    root.extend([0x21, OP_END]);
    let mut child = reqset(FIRST, 1);
    child.push(OP_END);
    let mut vm = controller(
        block(FIRST, root, vec![0, entry]),
        vec![block(SECOND, child, vec![0, 0])],
    );
    vm.work_zone.lock().unwrap()[1] = 0x8000_0001;
    assert!(vm.push_request(SECOND, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.active_requests(SECOND).is_empty());
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(
        vm.event_signals.lock().unwrap().completion.phase,
        crate::vm::CompletionPhase::Reset
    );
    assert_eq!(vm.completion_result(), None);
    assert_eq!(vm.step(), StepResult::Done);
    assert_eq!(vm.completion_result(), Some(0x8000_0001));
    assert_eq!(vm.step(), StepResult::Done);
    assert!(vm.acknowledge_completion());
    assert!(!vm.acknowledge_completion());
    assert_eq!(vm.completion_result(), None);
}

#[test]
fn descendant_requests_leave_no_queue_or_context_for_the_next_event() {
    let mut first = reqset(SECOND, 1);
    first.push(OP_YIELD_FOREVER);
    // Copy the block's first reference value into the actor's local work.
    let second = vec![OP_GET_STORE, 0, 0, 0, 0x80, OP_YIELD_FOREVER];
    let mut blocks = vec![
        block(FIRST, first, vec![0, 0]),
        block(SECOND, second, vec![0, 0]),
    ];
    blocks[1].references = vec![7];
    let mut vm = waiting_root(blocks.clone());
    assert!(vm.push_request(FIRST, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    let lifetime = Arc::downgrade(&scheduler(&vm));
    let context = Arc::downgrade(&scheduler(&vm).lock().unwrap().actors[&SECOND].state);
    assert_eq!(vm.active_requests(SECOND).len(), 1);
    assert_eq!(context.upgrade().unwrap().lock().unwrap().work_local[0], 7);

    vm.force_cancel();
    assert_eq!(vm.step(), StepResult::Cancelled);
    drop(vm);
    assert!(lifetime.upgrade().is_none());
    assert!(context.upgrade().is_none());

    let mut next = waiting_root(blocks);
    assert!(!scheduler(&next)
        .lock()
        .unwrap()
        .actors
        .contains_key(&SECOND));
    assert!(next.active_requests(FIRST).is_empty());
    assert!(next.push_request(FIRST, 8, 1));
    assert_eq!(next.active_requests(FIRST).len(), 1);
}
