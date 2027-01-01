use super::super::{EventPosition, SceneAction, OP_MOVE, OP_REQRESET};
use super::*;
use crate::cue::EventCue;
use crate::vm::{Park, OP_END, OP_GET_STORE, OP_JUMP, OP_RETURN, OP_YIELD_FOREVER};
use ffxi_dat::event_dat::{EventBlock, EventDat};

const HELPER: u32 = 0x0103_32C0;
const OTHER: u32 = HELPER + 1;
/// The entity table positions that the two ids name.
const HELPER_POSITION: u16 = 0x2C0;
const OTHER_POSITION: u16 = 0x2C1;
const PLAYER: u32 = ActorLookup::LOCAL_PLAYER.0;
const BORROW_WIDTH: usize = 6;
const PRIORITY: u8 = 8;
const START: u8 = 0;
const WALK: u8 = 1;
const RETURN: u8 = 2;
const READ_RACE: u8 = 3;
const GOAL_X: u32 = 10_000;

fn borrow(target: u32) -> Vec<u8> {
    let mut program = vec![OP_REQRESET, BORROW_SUB];
    program.extend(target.to_le_bytes());
    program
}

/// An event whose helper runs `start`, and later serves the requests [`WALK`], [`RETURN`] and
/// [`READ_RACE`].
fn event(start: Vec<u8>) -> EventVm {
    let mut data = start;
    let mut entries = vec![0];
    for request in [
        vec![OP_MOVE, 0, 0, 0x80, 1, 0x80, 1, 0x80, OP_MOVE, 1, OP_END],
        vec![OP_REQRESET, RETURN_SUB, OP_END],
        // Zone work 0 takes the race of the event entity.
        vec![OP_GET_STORE, 0x00, 0x10, 0x07, 0x7F, OP_END],
    ] {
        entries.push(data.len() as u16);
        data.extend(request);
    }
    let block = |actor, event_data, event_offsets: Vec<u16>| EventBlock {
        actor,
        event_ids: vec![7; event_offsets.len()],
        event_offsets,
        references: vec![GOAL_X, 0],
        event_data,
    };
    let root = block(HELPER, data, entries);
    let other = block(OTHER, vec![OP_END], vec![0]);
    let mut vm = EventVm::start_at(&root, usize::from(START), 1, vec![]);
    vm.attach_scene(
        Arc::new(EventDat {
            blocks: vec![root, other],
        }),
        HELPER,
        EventPosition::default(),
    );
    vm
}

fn borrowing(target: u32) -> EventVm {
    let mut start = borrow(target);
    start.push(OP_YIELD_FOREVER);
    event(start)
}

/// Runs one request of the helper to its end, and names the actors that it walks.
fn run_request(vm: &mut EventVm, tag: u8) -> Vec<ActorLookup> {
    assert!(vm.push_request(HELPER, PRIORITY, tag));
    let mut walked = Vec::new();
    for _ in 0..4 {
        assert_eq!(vm.step(), StepResult::Waiting);
        walked.extend(vm.take_cues().into_iter().filter_map(|cue| match cue {
            EventCue::ActorMove { actor, .. } => Some(actor),
            _ => None,
        }));
        vm.tick(5.0);
    }
    assert!(vm.active_requests(HELPER).iter().all(|(_, t)| *t != tag));
    walked
}

#[test]
fn a_later_request_of_the_helper_walks_the_player_until_case_3() {
    let mut vm = borrowing(PLAYER);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), BORROW_WIDTH);

    assert_eq!(run_request(&mut vm, WALK), [ActorLookup::LOCAL_PLAYER]);
    assert_eq!(vm.controlled_position().unwrap().x, GOAL_X as i32);
    assert!(vm
        .take_scene_actions()
        .iter()
        .any(|action| matches!(action, SceneAction::PlayerPosition(_))));

    assert!(run_request(&mut vm, RETURN).is_empty());
    assert_eq!(run_request(&mut vm, WALK), [ActorLookup(HELPER)]);
}

/// The next start of the event is a new script object.
#[test]
fn a_borrow_ends_with_its_event() {
    let mut vm = borrowing(PLAYER);
    vm.step();
    assert_eq!(vm.scene.as_ref().unwrap().actor, ZONE_PLAYER_ACTOR);
    drop(vm);
    let mut next = event(vec![OP_YIELD_FOREVER]);
    next.step();
    assert_eq!(run_request(&mut next, WALK), [ActorLookup(HELPER)]);
}

#[test]
fn a_borrow_waits_for_an_actor_that_is_not_loaded() {
    let mut vm = borrowing(OTHER);
    vm.set_actor_presence(HELPER, Some(HELPER_POSITION));
    for _ in 0..3 {
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.exec_pointer(), 0);
        assert_eq!(vm.scene.as_ref().unwrap().actor, HELPER);
    }
    assert_eq!(vm.park(), Park::Yield);
    vm.set_actor_presence(OTHER, Some(OTHER_POSITION));
    vm.step();
    assert_eq!(vm.exec_pointer(), BORROW_WIDTH);
    assert_eq!(vm.scene.as_ref().unwrap().actor, OTHER);
}

#[test]
fn a_cancelled_event_ends_a_borrow_that_waits() {
    let mut vm = borrowing(OTHER);
    vm.set_actor_presence(HELPER, Some(HELPER_POSITION));
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.force_cancel();
    assert_eq!(vm.step(), StepResult::Cancelled);
}

/// A subroutine that borrows the player still returns to its caller, because the return stack
/// belongs to the script object.
#[test]
fn a_borrow_keeps_the_return_stack_of_the_helper() {
    const CALLER_RETURN: usize = 3;
    let mut start = vec![OP_JUMP, 4, 0, OP_YIELD_FOREVER];
    start.extend(borrow(PLAYER));
    start.push(OP_RETURN);
    let mut vm = event(start);
    vm.step();
    assert_eq!(vm.scene.as_ref().unwrap().actor, ZONE_PLAYER_ACTOR);
    vm.step();
    assert_eq!(vm.exec_pointer(), CALLER_RETURN);
}

/// Zone 50 events 889 and 890 borrow the player to read the player's race.
#[test]
fn the_entity_race_operand_reads_the_borrowed_player() {
    const RACE: u8 = 5;
    for (target, race) in [(PLAYER, i32::from(RACE)), (OTHER, 0)] {
        let mut vm = borrowing(target);
        vm.player_race = Some(RACE);
        vm.step();
        run_request(&mut vm, READ_RACE);
        assert_eq!(vm.work_zone(0), race);
    }
}
