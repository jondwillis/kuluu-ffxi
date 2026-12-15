//! Opcode 0x7A case 4 against deferred_opcode_7a_case_four in
//! docs/event-lifecycle-mapping-observations.json.

use super::*;
use crate::vm::{CompletionPhase, Park, OP_END, OP_YIELD_FOREVER};

const FIRST: u32 = 0x0100_0001;
const SECOND: u32 = FIRST + 1;
const UNRESOLVED_MEMBER: u32 = 0x7FFF_FFC1;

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

fn defer(priority: u8, selector: u32, tag: u8) -> Vec<u8> {
    let mut program = vec![OP_REQRESET, DEFER_SUB, priority];
    program.extend_from_slice(&selector.to_le_bytes());
    program.push(tag);
    program
}

fn deferred(vm: &EventVm, actor: u32) -> (u8, u8, Option<u32>) {
    let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
    let queue = scheduler.lock().unwrap();
    let record = &queue.actors[&actor].deferred;
    (record.priority, record.tag, record.peer)
}

fn phase(vm: &EventVm) -> CompletionPhase {
    vm.event_signals.lock().unwrap().completion.phase
}

#[test]
fn stored_request_advances_eight_and_continues_to_execend() {
    let mut program = defer(4, SECOND, 1);
    program.push(0x21);
    let mut vm = controller(program, vec![OP_YIELD_FOREVER, OP_END]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer, 8, "EXECEND ran in the same pass");
    assert_eq!(deferred(&vm, SECOND), (4, 1, Some(FIRST)));
    assert_eq!(phase(&vm), CompletionPhase::Reset);

    assert_eq!(vm.step(), StepResult::Idle);
    assert_eq!(phase(&vm), CompletionPhase::Deferred);
    assert_eq!(vm.completion_result(), None);
    assert_eq!(vm.step(), StepResult::Done);
    assert_eq!(vm.completion_result(), Some(0));
}

#[test]
fn stored_request_marks_the_deferred_actor_and_a_miss_does_not() {
    let mut vm = controller(defer(4, SECOND, 1), vec![OP_YIELD_FOREVER, OP_END]);
    vm.step();
    let marks = |vm: &mut EventVm| {
        vm.take_cues()
            .into_iter()
            .filter(|cue| {
                matches!(
                    cue,
                    EventCue::ActorFlag {
                        flag: EventActorFlag::DeferredTask,
                        ..
                    }
                )
            })
            .count()
    };
    assert_eq!(marks(&mut vm), 1);
    let mut miss = controller(defer(4, SECOND, 200), vec![OP_YIELD_FOREVER, OP_END]);
    miss.step();
    assert_eq!(marks(&mut miss), 0);
}

#[test]
fn occupied_record_yields_without_advancing_until_it_is_free() {
    let mut program = defer(4, SECOND, 1);
    program.push(OP_YIELD_FOREVER);
    let mut vm = controller(program, vec![OP_YIELD_FOREVER, OP_YIELD_FOREVER]);
    let first = DeferredTaskRequest {
        actor: SECOND,
        peer: SECOND,
        priority: 2,
        tag: 0,
    };
    assert_eq!(vm.defer_task_request(first), DeferredTaskResult::Stored);
    for _ in 0..3 {
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer, 0);
        assert_eq!(vm.park(), Park::Yield);
        assert_eq!(deferred(&vm, SECOND), (2, 0, Some(SECOND)));
    }
    {
        let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
        let mut queue = scheduler.lock().unwrap();
        queue.actors.get_mut(&SECOND).unwrap().deferred.priority = u8::MAX;
    }
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer, 8);
    assert_eq!(deferred(&vm, SECOND), (4, 1, Some(FIRST)));
}

#[test]
fn admission_misses_advance_eight_without_a_record() {
    let ready = |vm: &mut EventVm, actor, ready| {
        vm.set_actor_dispatch(
            actor,
            ActorDispatch {
                table_position: (actor & 0x3FF) as u16,
                ready,
            },
        )
    };
    type Setup = fn(&mut EventVm);
    let cases: [(&str, u32, u8, Setup); 6] = [
        ("unresolved member selector", UNRESOLVED_MEMBER, 1, |_| {}),
        ("destination without a context", SECOND + 1, 1, |_| {}),
        ("tag without an entry", SECOND, 9, |_| {}),
        ("stale destination index", SECOND, 1, |vm| {
            vm.set_actor_presence(FIRST, Some(1));
            vm.set_actor_presence(SECOND, Some(5));
        }),
        ("unpublished destination", SECOND, 1, |vm| {
            vm.set_actor_presence(FIRST, Some(1));
        }),
        ("unpublished invoking context", SECOND, 1, |vm| {
            vm.set_actor_presence(SECOND, Some(2));
        }),
    ];
    for (name, selector, tag, setup) in cases {
        let mut program = defer(4, selector, tag);
        program.push(OP_YIELD_FOREVER);
        let mut vm = controller(program, vec![OP_YIELD_FOREVER, OP_END]);
        setup(&mut vm);
        assert_eq!(vm.step(), StepResult::Waiting, "{name}");
        assert_eq!(vm.exec_pointer, 8, "{name}");
        assert_eq!(deferred(&vm, SECOND).0, u8::MAX, "{name}");
    }

    let mut program = defer(4, SECOND, 1);
    program.push(OP_YIELD_FOREVER);
    let mut vm = controller(program, vec![OP_YIELD_FOREVER, OP_END]);
    ready(&mut vm, SECOND, false);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer, 8, "inactive destination");
    assert_eq!(deferred(&vm, SECOND).0, u8::MAX);

    let mut program = defer(4, SECOND, 1);
    program.push(OP_YIELD_FOREVER);
    let mut vm = controller(program, vec![OP_YIELD_FOREVER, OP_END]);
    vm.set_actor_presence(FIRST, Some(1));
    vm.set_actor_presence(SECOND, Some(2));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer, 8, "published control");
    assert_eq!(deferred(&vm, SECOND), (4, 1, Some(FIRST)));
}

#[test]
fn invoking_context_selectors_defer_to_the_running_actor() {
    for selector in [ActorLookup::EVENT_ENTITY.0, 0x0000_0002] {
        let mut program = defer(6, selector, 0);
        program.push(OP_YIELD_FOREVER);
        let mut vm = controller(program, vec![OP_YIELD_FOREVER, OP_END]);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer, 8);
        assert_eq!(deferred(&vm, FIRST), (6, 0, Some(FIRST)), "{selector:#x}");
        assert_eq!(deferred(&vm, SECOND).0, u8::MAX);
    }
}

/// A descendant task submits to the event's one scheduler, not to its own queue.
#[test]
fn requested_task_defers_through_the_shared_scheduler() {
    let mut second = defer(3, FIRST, 0);
    second.push(OP_YIELD_FOREVER);
    let mut vm = controller(vec![OP_YIELD_FOREVER], second);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.with_child_vm(SECOND, 0, |child| child.exec_pointer), 8);
    assert_eq!(deferred(&vm, FIRST), (3, 0, Some(SECOND)));
    assert_eq!(deferred(&vm, SECOND).0, u8::MAX);
}

#[test]
fn other_subcases_keep_their_widths_without_deferring() {
    for (sub, width) in [(0u8, 6usize), (1, 7), (2, 6), (3, 2), (5, 6)] {
        let mut program = vec![OP_REQRESET, sub];
        program.resize(width, 0);
        program.push(OP_YIELD_FOREVER);
        let mut vm = controller(program, vec![OP_YIELD_FOREVER, OP_END]);
        assert_eq!(vm.step(), StepResult::Waiting, "sub {sub}");
        assert_eq!(vm.exec_pointer, width, "sub {sub}");
        assert_eq!(deferred(&vm, FIRST).0, u8::MAX);
        assert_eq!(deferred(&vm, SECOND).0, u8::MAX);
    }
}
