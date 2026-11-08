use super::*;
use crate::vm::OP_YIELD_FOREVER;

const OWNER: u32 = 0x0100_0001;
const OTHER: u32 = OWNER + 1;

fn block(actor: u32, program: Vec<u8>, entries: Vec<u16>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![7; entries.len()],
        event_offsets: entries,
        references: vec![],
        event_data: program,
    }
}

fn controller(op: u8, target: u32, others: Vec<EventBlock>) -> EventVm {
    let mut program = vec![op, 8];
    program.extend(target.to_le_bytes());
    if op != OP_REQWAIT {
        program.push(1);
    }
    let wait = program.len() as u16;
    program.push(OP_YIELD_FOREVER);
    let root = block(OWNER, program, vec![0, wait]);
    let mut vm = EventVm::start(&root, 7, 1, vec![]).unwrap();
    let mut blocks = vec![root];
    blocks.extend(others);
    vm.attach_scene(
        Arc::new(EventDat { blocks }),
        OWNER,
        EventPosition::default(),
    );
    vm
}

fn member_selectors() -> impl Iterator<Item = u32> {
    (0x7FFF_FFC1..=0x7FFF_FFD1).chain(0x7FFF_FFF1..=0x7FFF_FFF5)
}

fn literal_gaps() -> impl Iterator<Item = u32> {
    (0x7FFF_FFD2..=0x7FFF_FFEF).chain(0x7FFF_FFF6..=0x7FFF_FFF7)
}

#[test]
fn missing_member_requests_never_create_owner_tasks() {
    for op in [OP_REQSET, OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        for target in member_selectors() {
            let mut vm = controller(op, target, vec![]);
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.exec_pointer(), 7, "opcode {op:02x}, target {target:08x}");
            assert_eq!(vm.active_requests(OWNER), vec![(16, 0)]);
            assert_eq!(vm.request_phase(), RequestPhase::New);
            assert!(!vm.parked_on_request);
        }
    }
}

#[test]
fn missing_member_polls_clear_phase_without_retiring_existing_tasks() {
    for op in [OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        for phase in [RequestPhase::AwaitSelection, RequestPhase::AwaitAbsence] {
            for target in member_selectors() {
                let mut vm = controller(op, target, vec![]);
                assert!(vm.push_request(OWNER, 32, 1));
                vm.set_request_phase(phase);
                assert_eq!(vm.step(), StepResult::Waiting);
                assert_eq!(vm.exec_pointer(), 7);
                assert_eq!(vm.request_phase(), RequestPhase::New);
                assert_eq!(vm.active_requests(OWNER), vec![(16, 0), (32, 1)]);
                assert!(!vm.parked_on_request);
                vm.force_cancel();
                assert_eq!(vm.step(), StepResult::Cancelled);
            }
        }
    }
}

#[test]
fn reserved_selector_gaps_target_literal_blocks_instead_of_the_owner() {
    for op in [OP_REQSET, OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        for target in literal_gaps() {
            let destination = block(target, vec![OP_YIELD_FOREVER], vec![0, 0]);
            let mut vm = controller(op, target, vec![destination]);
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.active_requests(OWNER), vec![(16, 0)]);
            assert_eq!(vm.active_requests(target), vec![(8, 1)]);
            assert_eq!(vm.exec_pointer(), if op == OP_REQSET { 7 } else { 0 });
        }
    }
}

#[test]
fn missing_literal_gaps_advance_without_creating_owner_tasks() {
    for op in [OP_REQSET, OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        for target in literal_gaps() {
            let mut vm = controller(op, target, vec![]);
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.exec_pointer(), 7);
            assert_eq!(vm.active_requests(OWNER), vec![(16, 0)]);
        }
    }
}

#[test]
fn request_controls_preserve_owner_player_and_literal_targets() {
    for (target, expected) in [
        (0, OWNER),
        (1, OWNER),
        (255, OWNER),
        (0x00FF_FFFF, OWNER),
        (0x7FFF_FFF8, OWNER),
        (OTHER, OTHER),
        (0x7FFF_FFC0, ZONE_PLAYER_ACTOR),
        (0x7FFF_FFF0, ZONE_PLAYER_ACTOR),
        (0x7FFF_FFF9, ZONE_PLAYER_ACTOR),
    ] {
        let others = if expected == OWNER {
            vec![]
        } else {
            vec![block(expected, vec![OP_YIELD_FOREVER], vec![0, 0])]
        };
        let mut vm = controller(OP_REQSET, target, others);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), 7);
        if expected == OWNER {
            assert_eq!(vm.active_requests(OWNER), vec![(16, 0), (8, 1)]);
        } else {
            assert_eq!(vm.active_requests(OWNER), vec![(16, 0)]);
            assert_eq!(vm.active_requests(expected), vec![(8, 1)]);
        }
    }
}

#[test]
fn priority_poll_with_an_unresolved_member_does_not_wait_on_its_owner() {
    for target in member_selectors() {
        let mut vm = controller(OP_REQWAIT, target, vec![]);
        vm.event_data[1] = 32;
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), 6);
        assert_eq!(vm.active_requests(OWNER), vec![(16, 0)]);
        assert!(!vm.parked_on_request);
    }
}
