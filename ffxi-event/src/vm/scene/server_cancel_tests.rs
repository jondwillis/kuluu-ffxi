//! Server cancellation (0x52 case 2) against the scene scheduler.
//! Specification: `docs/event-external-provider-observations.json`, `packet_control`.

use super::*;
use crate::vm::{CompletionPhase, OP_END, OP_YIELD_FOREVER};
use crate::EVENT_CANCELLED_END_PARA;

const FIRST: u32 = 0x0100_0001;
const SECOND: u32 = FIRST + 1;
const KEY: u16 = 7;

fn block(actor: u32, program: Vec<u8>, entries: Vec<u16>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![KEY; entries.len()],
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
    vm.event_signals.lock().unwrap().event_key = KEY;
    vm
}

fn phase(vm: &EventVm) -> CompletionPhase {
    vm.event_signals.lock().unwrap().completion.phase
}

fn running() -> EventVm {
    let mut vm = controller(vec![OP_YIELD_FOREVER], vec![OP_YIELD_FOREVER, OP_END]);
    assert_eq!(vm.step(), StepResult::Waiting);
    vm
}

#[test]
fn matching_receipt_waits_for_the_post_actor_check() {
    let mut vm = running();
    assert!(vm.receive_server_cancel(u32::from(KEY)));
    assert_eq!(phase(&vm), CompletionPhase::Running);
    assert_eq!(vm.completion_result(), None);
    assert!(vm.server_cancel_pending());

    assert_eq!(vm.step(), StepResult::Waiting, "the actor pass runs first");
    assert!(!vm.server_cancel_pending());
    assert_eq!(phase(&vm), CompletionPhase::Reset);
    assert_eq!(vm.completion_result(), None, "submission waits a pass");

    assert_eq!(vm.step(), StepResult::Cancelled);
    assert_eq!(vm.completion_result(), Some(EVENT_CANCELLED_END_PARA));
    assert!(vm.active_requests(FIRST).is_empty());
}

#[test]
fn mismatched_and_over_16_bit_keys_are_not_admitted() {
    let mut vm = running();
    for key in [8, 65543, 0x00FF_FFFF] {
        assert!(!vm.receive_server_cancel(key), "key {key}");
    }
    for _ in 0..3 {
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(phase(&vm), CompletionPhase::Running);
        assert_eq!(vm.completion_result(), None);
    }
    assert_eq!(vm.active_requests(SECOND).len(), 1);
}

#[test]
fn inactive_event_rejects_receipt() {
    let mut vm = running();
    vm.event_signals.lock().unwrap().completion.active = false;
    assert!(!vm.receive_server_cancel(u32::from(KEY)));
    assert!(!vm.server_cancel_pending());
}

#[test]
fn staged_bootstrap_retains_the_request_until_readiness() {
    let mut vm = running();
    assert!(vm.receive_server_cancel(u32::from(KEY)));
    vm.staged_bootstrap = Some(Vec::new());
    vm.step();
    assert!(vm.server_cancel_pending(), "not ready: request retained");
    assert_eq!(phase(&vm), CompletionPhase::Running);
    vm.staged_bootstrap = None;
    vm.step();
    assert!(!vm.server_cancel_pending());
    assert_eq!(phase(&vm), CompletionPhase::Reset);
}

#[test]
fn changed_key_at_the_post_actor_check_drops_without_cancel() {
    let mut vm = running();
    assert!(vm.receive_server_cancel(u32::from(KEY)));
    vm.event_signals.lock().unwrap().event_key = KEY + 1;
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(!vm.server_cancel_pending());
    assert_eq!(phase(&vm), CompletionPhase::Running);
    assert_eq!(vm.completion_result(), None);
}

#[test]
fn idle_scope_still_reaches_cancellation() {
    let mut vm = controller(vec![OP_END], vec![OP_END, OP_END]);
    assert_eq!(vm.step(), StepResult::Idle);
    assert!(vm.waiting_for_completion_request());
    assert!(vm.receive_server_cancel(u32::from(KEY)));
    vm.step();
    assert_eq!(phase(&vm), CompletionPhase::Reset);
    assert_eq!(vm.step(), StepResult::Cancelled);
    assert_eq!(vm.completion_result(), Some(EVENT_CANCELLED_END_PARA));
}

#[test]
fn deferred_phase_restarts_at_reset() {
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
    assert!(vm.receive_server_cancel(u32::from(KEY)));
    vm.step();
    assert_eq!(phase(&vm), CompletionPhase::Reset);
    let mut result = vm.step();
    for _ in 0..3 {
        if result == StepResult::Cancelled {
            break;
        }
        result = vm.step();
    }
    assert_eq!(result, StepResult::Cancelled);
    assert_eq!(vm.completion_result(), Some(EVENT_CANCELLED_END_PARA));
}
