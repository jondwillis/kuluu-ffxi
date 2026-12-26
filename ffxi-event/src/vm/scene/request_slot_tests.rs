//! Request slot allocation, equal-priority selection, duplicate admission,
//! cancellation and reuse, per
//! docs/event-request-slot-order-implement-0013-w38-20261212.json.

use super::*;
use crate::vm::{OP_END, OP_YIELD_FOREVER};

const FIRST: u32 = 0x0100_0001;
const UNRESOLVED_MEMBER: u32 = 0x7FFF_FFC1;

fn block(actor: u32, program: Vec<u8>, entries: usize) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![7; entries],
        event_offsets: vec![0; entries],
        references: vec![],
        event_data: program,
    }
}

fn controller(root: Vec<u8>, first: Vec<u8>) -> EventVm {
    let root = block(ZONE_PLAYER_ACTOR, root, 1);
    let mut vm = EventVm::start_at(&root, 0, 1, vec![]);
    vm.attach_scene(
        Arc::new(EventDat {
            blocks: vec![root, block(FIRST, first, 256)],
        }),
        ZONE_PLAYER_ACTOR,
        EventPosition::default(),
    );
    vm
}

/// Every FIRST task ends in the update that selects it.
fn ending_tasks() -> EventVm {
    controller(vec![OP_YIELD_FOREVER], vec![OP_END])
}

fn scheduler(vm: &EventVm) -> Arc<Mutex<Scheduler>> {
    vm.scene.as_ref().unwrap().scheduler.get().unwrap()
}

/// Active `(slot, tag)` pairs in slot order.
fn slots(vm: &EventVm) -> Vec<(usize, u8)> {
    let scheduler = scheduler(vm);
    let scheduler = scheduler.lock().unwrap();
    scheduler.actors[&FIRST]
        .records
        .iter()
        .enumerate()
        .filter(|(_, record)| record.priority != u8::MAX)
        .map(|(slot, record)| (slot, record.tag))
        .collect()
}

/// Run `count` updates and report the tag that ended in each one.
fn run_order(vm: &mut EventVm, count: usize) -> Vec<u8> {
    (0..count)
        .map(|_| {
            let before = slots(vm);
            assert_eq!(vm.step(), StepResult::Waiting);
            let after = slots(vm);
            let ended: Vec<_> = before.iter().filter(|s| !after.contains(s)).collect();
            assert_eq!(
                ended.len(),
                1,
                "one task per update: {before:?} -> {after:?}"
            );
            ended[0].1
        })
        .collect()
}

fn cancel(selector: u32, sub: u8, tag: u8) -> Vec<u8> {
    let mut program = vec![OP_REQRESET, sub];
    program.extend_from_slice(&selector.to_le_bytes());
    if sub == CANCEL_TAG_SUB {
        program.push(tag);
    }
    program
}

#[test]
fn a_fresh_table_fills_downward_and_runs_equal_priorities_in_insertion_order() {
    let mut vm = ending_tasks();
    for tag in [1, 2, 3] {
        assert!(vm.push_request(FIRST, 8, tag));
    }
    assert_eq!(slots(&vm), [(13, 3), (14, 2), (15, 1)]);
    assert_eq!(run_order(&mut vm, 3), [1, 2, 3]);
}

#[test]
fn a_request_in_the_recycled_top_slot_runs_before_an_older_equal_request() {
    let mut vm = ending_tasks();
    assert!(vm.push_request(FIRST, 8, 1));
    assert!(vm.push_request(FIRST, 8, 2));
    assert_eq!(run_order(&mut vm, 1), [1]);
    assert!(vm.push_request(FIRST, 8, 3));
    assert_eq!(slots(&vm), [(14, 2), (15, 3)]);
    assert_eq!(run_order(&mut vm, 2), [3, 2]);
}

#[test]
fn a_cancelled_middle_slot_is_reused_ahead_of_older_equal_requests() {
    let mut vm = ending_tasks();
    for tag in [1, 2, 3] {
        assert!(vm.push_request(FIRST, 8, tag));
    }
    scheduler(&vm).lock().unwrap().cancel_tag(FIRST, 2);
    assert!(vm.push_request(FIRST, 8, 4));
    assert_eq!(slots(&vm), [(13, 3), (14, 4), (15, 1)]);
    assert_eq!(run_order(&mut vm, 3), [1, 4, 3]);
}

#[test]
fn the_lowest_priority_value_runs_first_and_ties_take_the_highest_slot() {
    let mut vm = ending_tasks();
    for (tag, priority) in [(1, 16), (2, 8), (3, 16)] {
        assert!(vm.push_request(FIRST, priority, tag));
    }
    assert_eq!(run_order(&mut vm, 3), [2, 1, 3]);
}

#[test]
fn a_duplicate_tag_never_replaces_priority_and_outranks_a_full_table() {
    let mut vm = ending_tasks();
    assert!(vm.push_request(FIRST, 16, 1));
    assert_eq!(
        vm.enqueue_request(FIRST, 8, 1, None).err(),
        Some(RequestRejection::Duplicate)
    );
    assert_eq!(vm.active_requests(FIRST), [(16, 1)]);
    for tag in 2..=16 {
        assert!(vm.push_request(FIRST, 16, tag));
    }
    assert_eq!(
        vm.enqueue_request(FIRST, 8, 40, None).err(),
        Some(RequestRejection::Full)
    );
    assert_eq!(
        vm.enqueue_request(FIRST, 8, 5, None).err(),
        Some(RequestRejection::Duplicate)
    );
}

#[test]
fn tag_cancellation_clears_only_the_lowest_matching_record_including_unused_ones() {
    let mut vm = ending_tasks();
    assert!(vm.push_request(FIRST, 8, 0));
    // Unused slot zero also holds tag zero and is matched first.
    scheduler(&vm).lock().unwrap().cancel_tag(FIRST, 0);
    assert_eq!(slots(&vm), [(15, 0)]);

    // A priority 255 record keeps its tag for status polling until cancelled.
    let mut vm = ending_tasks();
    assert!(vm.push_request(FIRST, 255, 6));
    assert_eq!(vm.tag_status(FIRST, 6), TagStatus::Other);
    scheduler(&vm).lock().unwrap().cancel_tag(FIRST, 6);
    assert_eq!(vm.tag_status(FIRST, 6), TagStatus::Absent);
}

#[test]
fn unsigned_tags_above_127_are_neither_duplicates_nor_cancelled() {
    let mut vm = ending_tasks();
    assert!(vm.push_request(FIRST, 8, 128));
    assert!(vm.push_request(FIRST, 8, 128));
    scheduler(&vm).lock().unwrap().cancel_tag(FIRST, 128);
    assert_eq!(slots(&vm), [(14, 128), (15, 128)]);
}

#[test]
fn tag_cancellation_keeps_the_phase_and_selected_cursor() {
    let mut vm = ending_tasks();
    assert!(vm.push_request(FIRST, 8, 1));
    assert!(vm.push_request(FIRST, 8, 2));
    let scheduler = scheduler(&vm);
    let mut queue = scheduler.lock().unwrap();
    queue.actors.get_mut(&FIRST).unwrap().selected = 15;
    queue.actors.get_mut(&FIRST).unwrap().records[14].phase = RequestPhase::AwaitAbsence;
    queue.cancel_tag(FIRST, 2);
    let first = &queue.actors[&FIRST];
    assert_eq!(first.selected, 15);
    let record = &first.records[14];
    assert_eq!((record.priority, record.tag), (u8::MAX, 0));
    assert_eq!(record.phase, RequestPhase::AwaitAbsence);
}

#[test]
fn cancel_all_resets_records_cursor_phases_and_returns_but_not_the_deferred_record() {
    let mut vm = ending_tasks();
    assert!(vm.push_request(FIRST, 8, 1));
    assert!(vm.push_request(FIRST, 8, 2));
    {
        let scheduler = scheduler(&vm);
        let mut queue = scheduler.lock().unwrap();
        let first = queue.actors.get_mut(&FIRST).unwrap();
        first.selected = 14;
        first.records[15].phase = RequestPhase::AwaitSelection;
        first.deferred.priority = 16;
        first.state.lock().unwrap().jump_index = 1;
        queue.cancel_all(FIRST);
        let first = &queue.actors[&FIRST];
        assert_eq!(first.selected, 0);
        assert!(first
            .records
            .iter()
            .all(|r| r.priority == u8::MAX && r.tag == 0 && r.phase == RequestPhase::New));
        assert_eq!(first.deferred.priority, 16);
        assert_eq!(first.state.lock().unwrap().jump_index, 0);
    }
    assert!(vm.push_request(FIRST, 8, 3));
    assert_eq!(slots(&vm), [(15, 3)]);
}

#[test]
fn opcode_cases_cancel_on_the_target_and_advance_without_yielding() {
    for (sub, tag, selector, remaining, width) in [
        (CANCEL_TAG_SUB, 2, FIRST, vec![(13, 3), (15, 1)], 7),
        (
            CANCEL_TAG_SUB,
            200,
            FIRST,
            vec![(13, 3), (14, 2), (15, 1)],
            7,
        ),
        (
            CANCEL_TAG_SUB,
            2,
            UNRESOLVED_MEMBER,
            vec![(13, 3), (14, 2), (15, 1)],
            7,
        ),
        (CANCEL_ALL_SUB, 0, FIRST, vec![], 6),
        (
            CANCEL_ALL_SUB,
            0,
            UNRESOLVED_MEMBER,
            vec![(13, 3), (14, 2), (15, 1)],
            6,
        ),
    ] {
        let mut root = cancel(selector, sub, tag);
        root.push(OP_YIELD_FOREVER);
        let mut vm = controller(root, vec![OP_YIELD_FOREVER]);
        for tag in [1, 2, 3] {
            assert!(vm.push_request(FIRST, 8, tag));
        }
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer, width, "sub {sub} tag {tag}");
        assert_eq!(slots(&vm), remaining, "sub {sub} tag {tag} {selector:#x}");
    }
}

#[test]
fn a_task_cancelling_itself_finishes_its_update_and_is_not_restored() {
    let mut task = cancel(FIRST, CANCEL_TAG_SUB, 1);
    task.extend([0x67, 0, 0, 0, 0, OP_YIELD_FOREVER, 0x67, 0, 0, 0, 0, OP_END]);
    let mut vm = controller(vec![OP_YIELD_FOREVER], task);
    assert!(vm.push_request(FIRST, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
    assert!(slots(&vm).is_empty());
    assert!(scheduler(&vm).lock().unwrap().child_keys().is_empty());
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.take_cues().is_empty());
}

#[test]
fn a_task_resetting_its_own_actor_resumes_at_offset_six_of_its_block() {
    let mut task = vec![0x01, 16, 0, OP_END, OP_END, OP_END];
    task.extend([
        0x67,
        0,
        0,
        0,
        0,
        OP_YIELD_FOREVER,
        OP_END,
        OP_END,
        OP_END,
        OP_END,
    ]);
    task.extend(cancel(FIRST, CANCEL_ALL_SUB, 0));
    task.extend([0x68, OP_END]);
    let mut vm = controller(vec![OP_YIELD_FOREVER], task);
    assert!(vm.push_request(FIRST, 8, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
    assert!(slots(&vm).is_empty());
}

#[test]
fn nested_requests_share_root_capacity_selection_and_lifetime() {
    let mut vm = ending_tasks();
    let lifetime = Arc::downgrade(&scheduler(&vm));
    for tag in 1..=15 {
        assert!(vm.push_request(FIRST, 16, tag));
    }
    vm.with_child_vm(FIRST, 0, |child| {
        assert!(child.push_request(FIRST, 8, 16));
        assert_eq!(
            child.enqueue_request(FIRST, 8, 1, None).err(),
            Some(RequestRejection::Duplicate)
        );
        assert_eq!(
            child.enqueue_request(FIRST, 8, 17, None).err(),
            Some(RequestRejection::Full)
        );
    });
    assert_eq!(run_order(&mut vm, 1), [16]);
    assert!(vm.push_request(FIRST, 8, 17));
    assert_eq!(slots(&vm)[0], (0, 17));
    assert_eq!(run_order(&mut vm, 2), [17, 1]);
    drop(vm);
    assert!(lifetime.upgrade().is_none());
}

/// The one test that starts the global opcode trace.
#[test]
fn the_opcode_trace_records_each_instruction_of_a_task_once() {
    const TRACED: u32 = 0x0177_7001;
    // A goto to offset 3, then an instruction the task waits on.
    let program = vec![0x01, 0x03, 0x00, OP_YIELD_FOREVER];
    let child = |vm: &mut EventVm| {
        assert!(vm.push_request(TRACED, 8, 1));
        vm.step();
        vm.step();
    };
    let traced = |keep| {
        crate::op_trace::read(keep)
            .0
            .into_iter()
            .filter(|entry| entry.actor == TRACED)
            .map(|entry| (entry.thread, entry.pc, entry.op))
            .collect::<Vec<_>>()
    };
    let start = |root: &[u8]| {
        let root = block(ZONE_PLAYER_ACTOR, root.to_vec(), 1);
        let mut vm = EventVm::start_at(&root, 0, 1, vec![]);
        vm.attach_scene(
            Arc::new(EventDat {
                blocks: vec![root, block(TRACED, program.clone(), 256)],
            }),
            ZONE_PLAYER_ACTOR,
            EventPosition::default(),
        );
        vm
    };

    child(&mut start(&[OP_YIELD_FOREVER]));
    assert!(traced(true).is_empty(), "off until started");

    crate::op_trace::start(None);
    child(&mut start(&[OP_YIELD_FOREVER]));
    crate::op_trace::stop();
    assert_eq!(traced(false), [(15, 0, 0x01), (15, 3, OP_YIELD_FOREVER)]);

    child(&mut start(&[OP_YIELD_FOREVER]));
    assert!(traced(false).is_empty(), "off after stop");
}
