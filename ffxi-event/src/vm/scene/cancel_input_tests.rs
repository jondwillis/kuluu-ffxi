//! The late cancel input branch against the scene scheduler.
//! Specification: `docs/event-external-provider-observations.json`,
//! `late_input_cancellation`.

use super::*;
use crate::vm::{
    CompletionPhase, MESSAGE_OPEN_AWAITING, MESSAGE_OPEN_NONE, OP_END, OP_FRIENDPASS_87, OP_RECIPE,
    OP_SENDTAG, OP_YIELD_FOREVER,
};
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
fn press_cancels_after_the_actor_pass() {
    let mut vm = running();
    vm.press_cancel_input();
    assert!(vm.cancel_input_pending());
    assert_eq!(
        phase(&vm),
        CompletionPhase::Running,
        "the press alone waits"
    );

    assert_eq!(vm.step(), StepResult::Waiting, "the actor pass runs first");
    assert!(!vm.cancel_input_pending());
    assert_eq!(phase(&vm), CompletionPhase::Reset);
    assert_eq!(vm.completion_result(), None, "submission waits a pass");
    assert!(vm.take_cancel_input_taken(), "the event took the press");
    assert!(!vm.take_cancel_input_taken(), "it reports the press once");

    assert_eq!(vm.step(), StepResult::Cancelled);
    assert_eq!(vm.completion_result(), Some(EVENT_CANCELLED_END_PARA));
}

#[test]
fn a_reply_hold_in_any_task_drops_the_press() {
    let world_pass = vec![OP_FRIENDPASS_87, 0, OP_FRIENDPASS_87, 1, OP_END];
    let mut recipe = vec![OP_RECIPE, 0];
    recipe.extend([0; 6]);
    recipe.extend([OP_RECIPE, 1, OP_END]);
    let world_pass_reply: fn(&mut EventVm) =
        |vm| vm.apply_world_pass_reply(&crate::vm::WorldPassReply::default());
    let recipe_reply: fn(&mut EventVm) =
        |vm| vm.apply_recipe_reply(&crate::vm::RecipeReply::default());
    for (request, reply) in [(world_pass, world_pass_reply), (recipe, recipe_reply)] {
        let idle = vec![OP_YIELD_FOREVER, OP_YIELD_FOREVER, OP_END];
        for (first, second) in [
            (request.clone(), idle),
            (vec![OP_YIELD_FOREVER], request.clone()),
        ] {
            let mut vm = controller(first, second);
            for _ in 0..3 {
                assert_eq!(vm.step(), StepResult::Waiting);
            }
            assert!(vm.held_for_server_reply(), "{request:02X?}");
            vm.press_cancel_input();
            assert!(!vm.cancel_input_pending(), "dropped at once");
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(phase(&vm), CompletionPhase::Running);

            reply(&mut vm);
            assert!(!vm.held_for_server_reply());
            vm.press_cancel_input();
            assert!(vm.cancel_input_pending(), "a later press is read");
        }
    }
}

#[test]
fn no_press_leaves_the_event_running() {
    let mut vm = running();
    for _ in 0..3 {
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(phase(&vm), CompletionPhase::Running);
    }
    assert_eq!(vm.completion_result(), None);
}

/// Each failed guard skips the query. The press is still dropped, so it does
/// not cancel later when the guard clears.
#[test]
fn each_guard_skips_the_query_and_drops_the_press() {
    type Guard = fn(&mut EventVm, bool);
    let guards: [(&str, Guard); 5] = [
        ("disabled", |vm, on| {
            let mut signals = vm.event_signals.lock().unwrap();
            if on {
                signals.cancel_enable.disable();
            } else {
                signals.cancel_enable.enable();
            }
        }),
        ("message open", |vm, on| {
            vm.event_signals.lock().unwrap().message_open = if on {
                MESSAGE_OPEN_AWAITING
            } else {
                MESSAGE_OPEN_NONE
            };
        }),
        ("staged bootstrap", |vm, on| {
            vm.staged_bootstrap = on.then(Vec::new);
        }),
        ("bootstrap not ready", |vm, on| {
            let mut signals = vm.event_signals.lock().unwrap();
            if on {
                signals.cancel_enable.begin_setup();
            } else {
                signals.cancel_enable.complete_setup();
            }
        }),
        ("inactive", |vm, on| {
            vm.event_signals.lock().unwrap().completion.active = !on;
        }),
    ];
    for (name, set) in guards {
        let mut vm = running();
        set(&mut vm, true);
        vm.press_cancel_input();
        vm.step();
        assert!(!vm.cancel_input_pending(), "{name}: press dropped");
        assert_eq!(phase(&vm), CompletionPhase::Running, "{name}");
        assert_eq!(vm.completion_result(), None, "{name}");
        set(&mut vm, false);
        vm.step();
        vm.step();
        assert_eq!(
            phase(&vm),
            CompletionPhase::Running,
            "{name}: no late cancel"
        );
        assert_eq!(vm.completion_result(), None, "{name}");
    }
}

#[test]
fn press_consumes_a_stored_server_cancellation() {
    let mut vm = running();
    assert!(vm.receive_server_cancel(u32::from(KEY)));
    vm.press_cancel_input();
    vm.step();
    assert!(!vm.server_cancel_pending());
    assert!(!vm.cancel_input_pending());
    assert_eq!(phase(&vm), CompletionPhase::Reset);
    assert_eq!(vm.step(), StepResult::Cancelled);
}

/// A press during an unacknowledged update is dropped, not latched. The event
/// stays held, and Escape cancels normally after the ack.
#[test]
fn press_while_a_pending_tag_is_held_is_dropped() {
    let mut vm = controller(
        vec![OP_SENDTAG, 0x00, OP_SENDTAG, 0x01, OP_YIELD_FOREVER],
        vec![OP_YIELD_FOREVER, OP_END],
    );
    assert!(matches!(
        vm.step(),
        StepResult::AwaitServerAck(_) | StepResult::Waiting
    ));
    assert!(vm.pending_tag().is_some());
    vm.press_cancel_input();
    assert!(
        !vm.cancel_input_pending(),
        "the pending tag drops the press"
    );
    for _ in 0..3 {
        assert!(!matches!(vm.step(), StepResult::Cancelled));
        assert_eq!(phase(&vm), CompletionPhase::Running);
        assert_eq!(vm.completion_result(), None);
    }
    assert!(vm.pending_tag().is_some(), "the tag stays held");
    vm.ack_server();
    assert!(vm.pending_tag().is_none());
    assert!(!matches!(vm.step(), StepResult::Cancelled));
    vm.press_cancel_input();
    assert!(vm.cancel_input_pending(), "the press latches after the ack");
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(phase(&vm), CompletionPhase::Reset);
    assert_eq!(vm.step(), StepResult::Cancelled);
    assert_eq!(vm.completion_result(), Some(EVENT_CANCELLED_END_PARA));
}

/// A press latched before the update is sent is dropped once the tag holds.
#[test]
fn press_before_the_tag_drops_when_the_tag_holds() {
    let mut vm = controller(
        vec![OP_SENDTAG, 0x00, OP_SENDTAG, 0x01, OP_YIELD_FOREVER],
        vec![OP_YIELD_FOREVER, OP_END],
    );
    vm.press_cancel_input();
    assert!(vm.cancel_input_pending());
    assert!(matches!(
        vm.step(),
        StepResult::AwaitServerAck(_) | StepResult::Waiting
    ));
    assert!(!vm.cancel_input_pending(), "the tag drops the press");
    assert_eq!(phase(&vm), CompletionPhase::Running);
    assert_eq!(vm.completion_result(), None);
    assert!(vm.pending_tag().is_some());
}

#[test]
fn idle_scope_cancels_without_a_message_wait() {
    let mut vm = controller(vec![OP_END], vec![OP_END, OP_END]);
    assert_eq!(vm.step(), StepResult::Idle);
    assert!(vm.waiting_for_completion_request());
    vm.press_cancel_input();
    vm.step();
    assert_eq!(phase(&vm), CompletionPhase::Reset);
    assert_eq!(vm.step(), StepResult::Cancelled);
    assert_eq!(vm.completion_result(), Some(EVENT_CANCELLED_END_PARA));
}
