use super::*;
use crate::vm::{CompletionPhase, Park, OP_END, OP_MAP_QUERY, OP_YIELD_FOREVER};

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

fn controller(first: Vec<u8>, second: Vec<u8>) -> EventVm {
    let root = block(FIRST, first, vec![0]);
    let other = block(SECOND, second, vec![0, 1]);
    let mut vm = EventVm::start_at(&root, 0, 1, vec![]);
    vm.attach_scene(
        Arc::new(EventDat {
            blocks: vec![root, other.clone()],
        }),
        FIRST,
        EventPosition::default(),
    );
    vm.enqueue_request(SECOND, OWNER_REQUEST_PRIORITY, 0, Some(0))
        .unwrap();
    vm
}

fn phase(vm: &EventVm) -> CompletionPhase {
    vm.event_signals.lock().unwrap().completion.phase
}

#[test]
fn task_retirement_aliases_leave_an_active_idle_scope() {
    for opcode in [0, 0xca, 0xcb, 0xdb, 0xff, 0x1b] {
        let mut vm = controller(vec![opcode], vec![OP_END, OP_END]);
        assert_eq!(vm.step(), StepResult::Idle, "opcode {opcode:#x}");
        assert!(vm.active_requests(FIRST).is_empty());
        assert!(vm.active_requests(SECOND).is_empty());
        assert!(vm.waiting_for_completion_request());
        assert_eq!(vm.park(), Park::EventCompletion);
        for _ in 0..3 {
            assert_eq!(vm.step(), StepResult::Idle);
        }
        assert_eq!(vm.completion_result(), None);
    }
}

#[test]
fn task_retirement_aliases_keep_a_pending_sibling_running() {
    for opcode in [0, 0xca, 0xcb, 0xdb, 0xff, 0x1b] {
        let mut vm = controller(vec![opcode], vec![OP_YIELD_FOREVER, OP_END]);
        for _ in 0..3 {
            assert_eq!(vm.step(), StepResult::Waiting, "opcode {opcode:#x}");
            assert!(vm.active_requests(FIRST).is_empty());
            assert_eq!(vm.active_requests(SECOND).len(), 1);
            assert_eq!(phase(&vm), CompletionPhase::Running);
            assert_eq!(vm.completion_result(), None);
        }
    }
}

#[test]
fn nonempty_return_resumes_the_caller_instead_of_retiring() {
    let call_then_execend = vec![0x1a, 0x05, 0x00, 0x21, OP_END, 0x1b];
    let mut vm = controller(call_then_execend, vec![OP_YIELD_FOREVER, OP_END]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(phase(&vm), CompletionPhase::Reset);
    assert_eq!(vm.active_requests(FIRST).len(), 1);
    assert_eq!(vm.step(), StepResult::Done);
    assert_eq!(vm.completion_result(), Some(0));
}

/// Controls: an opcode Kuluu does not implement is not the default stop
/// handler. The root keeps its task and the sibling keeps running. A sibling
/// that reaches one retires only itself; that is a Kuluu safety policy, not a
/// reference-observed stop.
#[test]
fn unsupported_handlers_neither_alias_task_stop_nor_request_completion() {
    let mut vm = controller(
        vec![OP_MAP_QUERY, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        vec![OP_YIELD_FOREVER, OP_END],
    );
    for _ in 0..3 {
        assert_eq!(vm.step(), StepResult::Unimplemented(OP_MAP_QUERY));
        assert_eq!(vm.active_requests(FIRST).len(), 1);
        assert_eq!(vm.active_requests(SECOND).len(), 1);
        assert_eq!(phase(&vm), CompletionPhase::Running);
        assert_eq!(vm.completion_result(), None);
    }

    let mut vm = controller(
        vec![OP_YIELD_FOREVER],
        vec![OP_MAP_QUERY, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.active_requests(FIRST).len(), 1);
    assert!(vm.active_requests(SECOND).is_empty());
    assert_eq!(phase(&vm), CompletionPhase::Running);
    assert_eq!(vm.completion_result(), None);
}

#[test]
fn execend_keeps_later_actors_running_until_the_following_reset_pass() {
    let mut vm = controller(vec![0x21], vec![OP_END, OP_END]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(phase(&vm), CompletionPhase::Reset);
    assert_eq!(vm.active_requests(FIRST).len(), 1);
    assert!(vm.active_requests(SECOND).is_empty());
    assert_eq!(vm.completion_result(), None);
    assert_eq!(vm.step(), StepResult::Done);
    assert!(vm.active_requests(FIRST).is_empty());
    assert_eq!(vm.completion_result(), Some(0));
}

#[test]
fn later_execend_also_waits_for_the_next_reset_pass() {
    let mut vm = controller(vec![OP_END], vec![0x21, OP_END]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.active_requests(FIRST).is_empty());
    assert_eq!(vm.active_requests(SECOND).len(), 1);
    assert_eq!(vm.step(), StepResult::Done);
    assert!(vm.active_requests(SECOND).is_empty());
}

#[test]
fn an_indefinite_sibling_does_not_block_execend_reset() {
    let mut vm = controller(vec![0x21], vec![OP_YIELD_FOREVER, OP_END]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.active_requests(SECOND).len(), 1);
    assert_eq!(vm.step(), StepResult::Done);
    assert!(vm.active_requests(SECOND).is_empty());
}

#[test]
fn deferred_retirement_is_observed_on_the_following_status_pass() {
    let mut vm = controller(vec![0x21], vec![OP_YIELD_FOREVER, OP_END]);
    assert_eq!(
        vm.defer_task_request(DeferredTaskRequest {
            actor: SECOND,
            peer: FIRST,
            priority: 4,
            tag: 1
        }),
        DeferredTaskResult::Stored
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.step(), StepResult::Idle);
    assert_eq!(phase(&vm), CompletionPhase::Deferred);
    assert_eq!(vm.completion_result(), None);
    assert_eq!(vm.step(), StepResult::Done);
    assert_eq!(vm.completion_result(), Some(0));
}

#[test]
fn deferred_work_can_hold_the_phase_without_a_host_timeout() {
    let mut vm = controller(vec![0x21], vec![OP_YIELD_FOREVER, OP_YIELD_FOREVER]);
    assert_eq!(
        vm.defer_task_request(DeferredTaskRequest {
            actor: SECOND,
            peer: FIRST,
            priority: 4,
            tag: 1
        }),
        DeferredTaskResult::Stored
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.step(), StepResult::Waiting);
    for _ in 0..5 {
        assert_eq!(phase(&vm), CompletionPhase::Deferred);
        assert_eq!(vm.park(), Park::EventCompletion);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.completion_result(), None);
    }
    vm.with_child_vm(SECOND, 0, |child| child.event_data[1] = OP_END);
    assert_eq!(vm.step(), StepResult::Idle);
    assert_eq!(vm.step(), StepResult::Done);
}

#[test]
fn occupied_deferred_record_preserves_its_first_request() {
    let mut vm = controller(vec![0x21], vec![OP_YIELD_FOREVER, OP_END]);
    let first = DeferredTaskRequest {
        actor: SECOND,
        peer: FIRST,
        priority: 4,
        tag: 1,
    };
    assert_eq!(vm.defer_task_request(first), DeferredTaskResult::Stored);
    assert_eq!(
        vm.defer_task_request(DeferredTaskRequest {
            priority: 2,
            tag: 0,
            ..first
        }),
        DeferredTaskResult::Occupied
    );
    let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
    let queue = scheduler.lock().unwrap();
    let record = &queue.actors[&SECOND].deferred;
    assert_eq!(
        (record.priority, record.tag, record.peer),
        (4, 1, Some(FIRST))
    );
}

#[test]
fn deferred_requests_require_both_admitted_contexts() {
    let mut vm = controller(vec![0x21], vec![OP_YIELD_FOREVER, OP_END]);
    for (actor, peer) in [(SECOND + 1, FIRST), (SECOND, FIRST + 99)] {
        assert_eq!(
            vm.defer_task_request(DeferredTaskRequest {
                actor,
                peer,
                priority: 4,
                tag: 1
            }),
            DeferredTaskResult::Unavailable
        );
    }
    vm.set_actor_dispatch(
        SECOND,
        ActorDispatch {
            table_position: 2,
            ready: false,
        },
    );
    assert_eq!(
        vm.defer_task_request(DeferredTaskRequest {
            actor: SECOND,
            peer: FIRST,
            priority: 4,
            tag: 1
        }),
        DeferredTaskResult::Unavailable
    );
}

#[test]
fn phase_reset_clears_actor_returns_and_preserves_integer_work() {
    let mut vm = controller(vec![0x21], vec![OP_YIELD_FOREVER, OP_END]);
    assert_eq!(vm.step(), StepResult::Waiting);
    let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
    for queue in scheduler.lock().unwrap().actors.values() {
        let mut actor = queue.state.lock().unwrap();
        actor.jump_index = 8;
        actor.jump_table.fill(77);
        actor.work_local[3] = 42;
    }
    assert_eq!(vm.step(), StepResult::Done);
    for queue in scheduler.lock().unwrap().actors.values() {
        let actor = queue.state.lock().unwrap();
        assert_eq!(actor.jump_index, 0);
        assert_eq!(actor.jump_table, [0; 8]);
        assert_eq!(actor.work_local[3], 42);
    }
}

#[test]
fn successful_submission_consumes_completion_exactly_once() {
    let mut vm = controller(vec![0x21], vec![OP_END, OP_END]);
    vm.work_zone.lock().unwrap()[1] = 0x8000_0001;
    assert!(!vm.acknowledge_completion());
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.step(), StepResult::Done);
    assert_eq!(vm.completion_result(), Some(0x8000_0001));
    for _ in 0..3 {
        assert_eq!(vm.step(), StepResult::Done);
    }
    assert!(vm.acknowledge_completion());
    assert!(!vm.acknowledge_completion());
    assert_eq!(vm.completion_result(), None);
    assert_eq!(vm.step(), StepResult::Idle);
    assert!(!vm.is_waiting());
}

#[test]
fn cancellation_result_is_selected_from_the_global_marker() {
    let mut vm = controller(vec![OP_YIELD_FOREVER], vec![OP_YIELD_FOREVER, OP_END]);
    vm.work_zone.lock().unwrap()[1] = 42;
    vm.request_completion(true);
    assert_eq!(vm.step(), StepResult::Cancelled);
    assert_eq!(
        vm.completion_result(),
        Some(crate::EVENT_CANCELLED_END_PARA)
    );
}

#[test]
fn another_scope_starts_without_the_previous_completion_state() {
    let mut first = controller(vec![0x21], vec![OP_END, OP_END]);
    first.request_completion(true);
    assert_eq!(first.step(), StepResult::Cancelled);
    assert!(first.acknowledge_completion());
    let mut next = controller(vec![OP_END], vec![OP_END, OP_END]);
    assert_eq!(next.step(), StepResult::Idle);
    assert!(next.waiting_for_completion_request());
    assert_eq!(next.completion_result(), None);
}

#[test]
fn reset_preserves_an_ineligible_root_until_it_is_admitted_again() {
    let mut root = vec![0x03, 1, 0x10, 0, 0x80, OP_END];
    let mut vm = controller(
        std::mem::take(&mut root),
        vec![OP_YIELD_FOREVER, OP_YIELD_FOREVER],
    );
    vm.references = vec![42];
    vm.set_actor_dispatch(
        FIRST,
        ActorDispatch {
            table_position: 1,
            ready: false,
        },
    );
    assert_eq!(
        vm.defer_task_request(DeferredTaskRequest {
            actor: SECOND,
            peer: SECOND,
            priority: 4,
            tag: 1
        }),
        DeferredTaskResult::Stored
    );
    vm.request_completion(false);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.work_zone(1), 0);
    assert_eq!(vm.active_requests(FIRST).len(), 1);
    vm.set_actor_dispatch(
        FIRST,
        ActorDispatch {
            table_position: 1,
            ready: true,
        },
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.work_zone(1), 42);
    assert!(vm.active_requests(FIRST).is_empty());
}

#[test]
fn deferred_restore_copies_metadata_without_resetting_its_unused_storage() {
    let mut vm = controller(vec![0x21], vec![OP_YIELD_FOREVER, OP_YIELD_FOREVER]);
    let request = DeferredTaskRequest {
        actor: SECOND,
        peer: FIRST,
        priority: 4,
        tag: 1,
    };
    assert_eq!(vm.defer_task_request(request), DeferredTaskResult::Stored);
    let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
    {
        let mut queue = scheduler.lock().unwrap();
        let record = &mut queue.actors.get_mut(&SECOND).unwrap().deferred;
        record.phase = RequestPhase::AwaitAbsence;
        record.wait_remaining = 17.0;
    }
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.step(), StepResult::Waiting);
    {
        let queues = scheduler.lock().unwrap();
        let queue = &queues.actors[&SECOND];
        assert_eq!(queue.records[0].phase, RequestPhase::AwaitAbsence);
        assert_eq!(queue.records[0].wait_remaining, 17.0);
        assert_eq!(queue.records[0].peer, Some(FIRST));
        assert_eq!(queue.deferred.priority, 255);
        assert_eq!(queue.deferred.tag, 1);
        assert_eq!(queue.deferred.phase, RequestPhase::AwaitAbsence);
        assert_eq!(queue.deferred.wait_remaining, 17.0);
    }
    assert_eq!(
        vm.defer_task_request(DeferredTaskRequest { tag: 0, ..request }),
        DeferredTaskResult::Stored
    );
    let queue = scheduler.lock().unwrap();
    assert_eq!(
        queue.actors[&SECOND].deferred.phase,
        RequestPhase::AwaitAbsence
    );
    assert_eq!(queue.actors[&SECOND].deferred.wait_remaining, 17.0);
}

#[test]
fn eligible_completion_visits_readmitted_actors_without_executing_their_programs() {
    let mut vm = controller(
        vec![0x03, 1, 0x10, 0, 0x80, OP_END],
        vec![OP_YIELD_FOREVER, OP_END],
    );
    vm.references = vec![42];
    let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
    scheduler
        .lock()
        .unwrap()
        .actors
        .get_mut(&FIRST)
        .unwrap()
        .deferred
        .tag = 1;

    vm.set_actor_dispatch(
        FIRST,
        ActorDispatch {
            table_position: 1,
            ready: false,
        },
    );
    assert_eq!(
        vm.defer_task_request(DeferredTaskRequest {
            actor: SECOND,
            peer: SECOND,
            priority: 4,
            tag: 1
        }),
        DeferredTaskResult::Stored
    );
    vm.request_completion(false);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(phase(&vm), CompletionPhase::Deferred);
    vm.set_actor_dispatch(
        FIRST,
        ActorDispatch {
            table_position: 1,
            ready: true,
        },
    );
    assert_eq!(vm.step(), StepResult::Done);
    assert_eq!(vm.completion_result(), Some(0));
    assert_eq!(vm.work_zone(1), 0);
    assert_eq!(vm.active_requests(FIRST).len(), 1);
}
