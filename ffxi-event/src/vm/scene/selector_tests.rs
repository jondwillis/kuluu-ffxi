use super::*;
use crate::test_support::ZONE;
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

const MEMBER: u32 = 0x0100_0005;
const MEMBER_POSITION: u16 = 5;

fn roster(member_number: u8, party_no: u8, zone: u16) -> GroupRoster {
    let member = |identity, table_position, member_number| GroupMember {
        identity,
        table_position,
        member_number,
        party_no,
        zone,
    };
    GroupRoster {
        members: vec![
            member(ZONE_PLAYER_ACTOR, 0, 0),
            member(MEMBER, MEMBER_POSITION, member_number),
        ],
        local_identity: ZONE_PLAYER_ACTOR,
        local_party_no: 0,
    }
}

fn member_controller(op: u8, target: u32, group: GroupRoster) -> EventVm {
    let destination = block(MEMBER, vec![OP_YIELD_FOREVER], vec![0, 0]);
    let mut vm = controller(op, target, vec![destination]);
    vm.set_current_zone(i32::from(ZONE));
    vm.set_actor_presence(OWNER, Some(1));
    vm.set_actor_presence(MEMBER, Some(MEMBER_POSITION));
    vm.set_group_roster(group);
    vm
}

#[test]
fn mapped_and_enumerated_members_resolve_through_the_roster() {
    for (target, member_number) in [
        (0x7FFF_FFC1, 1),
        (0x7FFF_FFC5, 5),
        (0x7FFF_FFC6, 10),
        (0x7FFF_FFCB, 15),
        (0x7FFF_FFCC, 20),
        (0x7FFF_FFD1, 25),
        (0x7FFF_FFF1, 0),
    ] {
        let mut vm = member_controller(OP_REQSET, target, roster(member_number, 0, ZONE));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.active_requests(MEMBER), vec![(8, 1)], "{target:08x}");
        assert_eq!(vm.active_requests(OWNER), vec![(16, 0)]);
    }
}

#[test]
fn roster_misses_never_fall_back_to_the_owner() {
    for (target, group) in [
        (0x7FFF_FFC2, roster(1, 0, ZONE)),
        (0x7FFF_FFF2, roster(0, 0, ZONE)),
        (0x7FFF_FFF1, roster(0, 1, ZONE)),
        (0x7FFF_FFF1, roster(0, 0, ZONE + 1)),
    ] {
        let mut vm = member_controller(OP_REQSET, target, group);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), 7, "{target:08x}");
        assert_eq!(vm.active_requests(MEMBER), vec![]);
        assert_eq!(vm.active_requests(OWNER), vec![(16, 0)]);
    }
}

#[test]
fn a_member_resolves_only_at_its_roster_table_position() {
    for presence in [None, Some(MEMBER_POSITION + 1)] {
        let mut vm = member_controller(OP_REQSET_CHECKED, 0x7FFF_FFC1, roster(1, 0, ZONE));
        vm.set_actor_presence(MEMBER, presence);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), 7);
        assert_eq!(vm.request_phase(), RequestPhase::New);
        assert_eq!(vm.active_requests(MEMBER), vec![]);
    }
}

#[test]
fn a_departed_member_clears_a_checked_request_poll() {
    let mut vm = member_controller(OP_REQSET_CHECKED, 0x7FFF_FFC1, roster(1, 0, ZONE));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 0);
    assert_eq!(vm.request_phase(), RequestPhase::AwaitSelection);
    vm.set_group_roster(GroupRoster::default());
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 7);
    assert_eq!(vm.request_phase(), RequestPhase::New);
    assert_eq!(vm.active_requests(MEMBER), vec![(8, 1)]);
}

const LOCAL_PLAYER: u32 = 0x0001_0002;
const LOCAL_POSITION: u16 = 2;
const PARTY_PLAYER: u32 = 0x0001_0006;
const PARTY_POSITION: u16 = 6;

/// Live sessions publish player characters, which have no event block, and
/// report the local member by its raw identity.
fn live_party_controller() -> EventVm {
    let mut vm = controller(OP_REQSET, 0, vec![]);
    vm.set_current_zone(i32::from(ZONE));
    vm.set_actor_presence(OWNER, Some(1));
    vm.set_actor_presence(LOCAL_PLAYER, Some(LOCAL_POSITION));
    vm.set_actor_presence(PARTY_PLAYER, Some(PARTY_POSITION));
    let member = |identity, table_position, member_number| GroupMember {
        identity,
        table_position,
        member_number,
        party_no: 0,
        zone: ZONE,
    };
    vm.set_group_roster(GroupRoster {
        members: vec![
            member(LOCAL_PLAYER, LOCAL_POSITION, 1),
            member(PARTY_PLAYER, PARTY_POSITION, 2),
        ],
        local_identity: LOCAL_PLAYER,
        local_party_no: 0,
    });
    vm
}

#[test]
fn members_without_event_blocks_resolve_from_live_presence() {
    let vm = live_party_controller();
    assert_eq!(
        vm.reqset_actor(ActorLookup(0x7FFF_FFC1)),
        Some(ZONE_PLAYER_ACTOR)
    );
    assert_eq!(
        vm.reqset_actor(ActorLookup(0x7FFF_FFC2)),
        Some(PARTY_PLAYER)
    );
    assert_eq!(
        vm.reqset_actor(ActorLookup(0x7FFF_FFF1)),
        Some(PARTY_PLAYER)
    );
}

#[test]
fn a_departed_blockless_member_stops_resolving() {
    let mut vm = live_party_controller();
    vm.set_actor_presence(PARTY_PLAYER, None);
    assert_eq!(vm.reqset_actor(ActorLookup(0x7FFF_FFC2)), None);
    assert_eq!(vm.reqset_actor(ActorLookup(0x7FFF_FFF1)), None);
}

fn cue_actor(vm: &mut EventVm, selector: u32) -> ActorLookup {
    vm.cues.push(EventCue::ActorHide {
        target: ActorLookup(selector),
        hide: true,
    });
    let Some(EventCue::ActorHide { target, .. }) = vm.take_cues().pop() else {
        panic!("one hide cue");
    };
    target
}

#[test]
fn a_cue_member_selector_resolves_to_the_roster_member() {
    let mut vm = member_controller(OP_REQSET, 0x7FFF_FFC1, roster(1, 0, ZONE));
    assert_eq!(cue_actor(&mut vm, 0x7FFF_FFC1), ActorLookup(MEMBER));
}

#[test]
fn a_cue_member_miss_keeps_the_selector_and_never_becomes_the_owner() {
    let mut vm = member_controller(OP_REQSET, 0x7FFF_FFC1, roster(1, 0, ZONE));
    for selector in [0x7FFF_FFC2, 0x7FFF_FFF2] {
        let target = cue_actor(&mut vm, selector);
        assert_eq!(target, ActorLookup(selector));
        assert!(target.is_member_selector());
    }
}

#[test]
fn a_cue_member_with_a_replaced_entity_is_a_miss() {
    let mut vm = member_controller(OP_REQSET, 0x7FFF_FFC1, roster(1, 0, ZONE));
    vm.set_actor_presence(MEMBER, Some(MEMBER_POSITION + 1));
    assert_eq!(cue_actor(&mut vm, 0x7FFF_FFC1), ActorLookup(0x7FFF_FFC1));
}
