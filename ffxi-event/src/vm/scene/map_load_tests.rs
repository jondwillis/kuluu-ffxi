//! The MAPLOAD actor-pass abort against the scene scheduler.
//! Specification: `docs/event-external-provider-observations.json`,
//! `actor_pass_abort`, and `docs/mapload-live-provider-observations-20261215.json`.

use super::*;
use crate::vm::{
    CompletionPhase, OP_EVENT_HIDE_ALWAYS, OP_MAPLOAD, OP_MAPLOAD_KEEP, OP_YIELD_FOREVER,
};

const FIRST: u32 = 0x0100_0001;
const SECOND: u32 = FIRST + 1;
const KEY: u16 = 7;
const SELECTOR: u32 = 34;

fn block(actor: u32, program: Vec<u8>, entries: Vec<u16>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![KEY; entries.len()],
        event_offsets: entries,
        references: vec![SELECTOR],
        event_data: program,
    }
}

/// `FIRST` runs `first` as the root. `SECOND` runs `second` as a request,
/// and its table position comes after `FIRST`.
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

fn map_load(op: u8) -> Vec<u8> {
    vec![op, 0x00, 0x80, OP_YIELD_FOREVER]
}

/// The program's first visit hides its actor once; it then yields forever.
fn visit_marker() -> Vec<u8> {
    vec![OP_EVENT_HIDE_ALWAYS, OP_YIELD_FOREVER]
}

fn hidden(cues: &[EventCue], actor: u32) -> bool {
    cues.iter().any(|cue| {
        matches!(cue, EventCue::ActorHide { target, hide: true } if *target == ActorLookup(actor))
    })
}

fn phase(vm: &EventVm) -> CompletionPhase {
    vm.event_signals.lock().unwrap().completion.phase
}

#[test]
fn earlier_actor_map_load_skips_later_actors_for_all_three_passes() {
    let mut vm = controller(map_load(OP_MAPLOAD), visit_marker());
    for pass in 1..=3 {
        assert_eq!(vm.step(), StepResult::Waiting, "pass {pass}");
        assert!(vm.actor_pass_aborted(), "pass {pass}");
        let cues = vm.take_cues();
        assert!(!hidden(&cues, SECOND), "pass {pass}: later actor ran");
        assert_eq!(
            cues.contains(&EventCue::SceneMapLoad { map: 34 }),
            pass == 3,
            "pass {pass}"
        );
    }
    assert_eq!(vm.exec_pointer(), 3);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(!vm.actor_pass_aborted(), "the next pass clears the abort");
    assert!(
        hidden(&vm.take_cues(), SECOND),
        "the later actor runs again"
    );
}

/// An earlier actor runs on every pass. Both opcodes share one counter, so
/// the later actor's MAPLOAD starts only after the earlier one finished.
#[test]
fn later_actor_map_load_follows_the_earlier_actor_each_pass() {
    let mut vm = controller(map_load(OP_MAPLOAD), map_load(OP_MAPLOAD_KEEP));
    let mut trace = Vec::new();
    for _ in 0..7 {
        assert_eq!(vm.step(), StepResult::Waiting);
        let root = vm.exec_pointer();
        let child = vm.with_child_vm(SECOND, 0, |vm| vm.exec_pointer());
        let starts = vm
            .take_cues()
            .iter()
            .filter(|cue| matches!(cue, EventCue::SceneMapLoad { map: 34 }))
            .count();
        trace.push((
            vm.map_load_passes(),
            root,
            child,
            starts,
            vm.actor_pass_aborted(),
        ));
    }
    assert_eq!(
        trace,
        [
            (1, 0, 0, 0, true),
            (300, 0, 0, 0, true),
            (0, 3, 0, 1, true),
            (1, 3, 0, 0, true),
            (300, 3, 0, 0, true),
            (0, 3, 3, 1, true),
            (0, 3, 3, 0, false),
        ]
    );
}

/// An aborted pass skips the post-actor checks. The stored server
/// cancellation and the input press wait for the first pass that completes.
#[test]
fn aborted_passes_keep_pending_cancellations_for_the_next_complete_pass() {
    for press in [false, true] {
        let mut vm = controller(map_load(OP_MAPLOAD), vec![OP_YIELD_FOREVER]);
        if press {
            vm.press_cancel_input();
        } else {
            assert!(vm.receive_server_cancel(u32::from(KEY)));
        }
        for pass in 1..=3 {
            assert_eq!(vm.step(), StepResult::Waiting, "pass {pass}");
            assert_eq!(phase(&vm), CompletionPhase::Running, "pass {pass}");
            assert_eq!(vm.completion_result(), None, "pass {pass}");
            assert!(
                vm.server_cancel_pending() || vm.cancel_input_pending(),
                "pass {pass}: cancellation kept"
            );
        }
        assert_eq!(vm.step(), StepResult::Waiting);
        assert!(!vm.server_cancel_pending() && !vm.cancel_input_pending());
        assert_eq!(phase(&vm), CompletionPhase::Reset, "press {press}");
        assert_eq!(vm.step(), StepResult::Cancelled, "press {press}");
    }
}
