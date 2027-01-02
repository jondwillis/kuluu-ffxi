//! Opcode 0x80 through the session: how long a script holds while an actor's model loads.
//! Specification: `docs/event36-loadwait-hold-reference-implement-084c-w306-20261225.json`.
//!
//! Each script holds the blink of numbered marker entities. A marker's update shows when the
//! script reached it.

use super::tests::contract_session;
use super::*;
use crate::test_support::{NPC, ZONE};
use ffxi_dat::event_dat::EventBlock;

const EVENT: u16 = 7;
const NEXT_EVENT: u16 = 8;
/// The first of the actors that a script requests. All of them have a lower table position
/// than [`NPC`], so in each update their tasks run before the root's.
const FIRST_CHILD: u32 = NPC - 0x20;
const FIRST_MARKER: u32 = 0x010E_6200;
const UNPUBLISHED: u32 = 0x010E_6300;
/// The operand that names the event entity.
const EVENT_ENTITY: u32 = 0x7FFF_FFF8;
/// More updates than any script here needs to reach its last marker.
const UPDATES: usize = 60;

const OP_END: u8 = 0x00;
const OP_REQSET: u8 = 0x27;
const OP_LOADWAIT: u8 = 0x80;
const OP_BLINK: u8 = 0x81;
/// 0x26: the script stays here for the rest of the event.
const PARK: [u8; 1] = [0x26];
const YIELD: [u8; 1] = [0x58];
/// 0xB6 case 0 with the model in reference 0.
const LOOK: [u8; 4] = [0xB6, 0x00, 0x00, 0x80];
/// 0x1C with the one wait unit in reference 1.
const WAIT_ONE_UNIT: [u8; 3] = [0x1C, 0x01, 0x80];
/// 0x34 with the scene in reference 2.
const MAP_LOAD: [u8; 3] = [0x34, 0x02, 0x80];
const REFERENCES: [u32; 3] = [277, 1, 712];

fn load_wait(actor: u32) -> Vec<u8> {
    let mut op = vec![OP_LOADWAIT];
    op.extend(actor.to_le_bytes());
    op
}

fn marker(number: u32) -> Vec<u8> {
    let mut op = vec![OP_BLINK, 0];
    op.extend((FIRST_MARKER + number).to_le_bytes());
    op
}

/// Request the script of `actor` that [`block`] puts at tag 1.
fn request(actor: u32) -> Vec<u8> {
    let mut op = vec![OP_REQSET, 0x10];
    op.extend(actor.to_le_bytes());
    op.push(1);
    op
}

/// A block with an empty entry zero, then one entry for each program.
fn block(actor: u32, programs: &[(u16, Vec<u8>)]) -> EventBlock {
    let mut block = EventBlock {
        actor,
        event_ids: vec![u16::MAX],
        event_offsets: vec![0],
        references: REFERENCES.to_vec(),
        event_data: vec![OP_END],
    };
    for (event, program) in programs {
        block.event_ids.push(*event);
        block
            .event_offsets
            .push(u16::try_from(block.event_data.len()).unwrap());
        block.event_data.extend_from_slice(program);
    }
    block
}

fn root(ops: &[&[u8]]) -> EventBlock {
    block(NPC, &[(EVENT, ops.concat())])
}

/// An actor whose requested script changes its own look and ends.
fn look_change_task(actor: u32) -> EventBlock {
    let mut program = LOOK.to_vec();
    program.push(OP_END);
    block(actor, &[(u16::MAX, program)])
}

fn begin(session: &mut DialogSession, event_id: u16) {
    let begin = session
        .begin(EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 0x32,
            event_id,
            params: vec![],
            npc_name: None,
        })
        .unwrap();
    assert!(matches!(begin, Begin::Waiting));
}

fn start(blocks: Vec<EventBlock>) -> DialogSession {
    let actors: Vec<u32> = blocks.iter().map(|block| block.actor).collect();
    let mut session = contract_session(EventDat { blocks }, ZONE, ZONE);
    session.set_player_position(Default::default());
    for actor in actors {
        session.note_entity_type(actor, (actor & 0x3FF) as u16, 2);
    }
    begin(&mut session, EVENT);
    session
}

/// Each marker's number and its update, counted from the update of the first marker.
fn markers(session: &mut DialogSession) -> Vec<(u32, usize)> {
    let mut reached = Vec::new();
    for update in 0..UPDATES {
        let advance = session.tick(crate::session::EVENT_TICK_PERIOD.as_secs_f32());
        assert!(matches!(advance, Advance::Waiting));
        for cue in session.take_cues() {
            if let ResolvedCue::Scene(CutsceneCue::ActorFlag {
                target: CutsceneActor::Entity { server_id },
                flag: kuluu_snapshot::EventActorFlag::BlinkHeld,
                set: true,
            }) = cue
            {
                reached.push((server_id - FIRST_MARKER, update));
            }
        }
    }
    let first = reached.first().map_or(0, |&(_, update)| update);
    for (_, update) in &mut reached {
        *update -= first;
    }
    reached
}

/// A look change in update N makes the model resident in update N + 15. A 0x80 that the script
/// reaches in update N holds for 15 updates, N to N + 14, and the next opcode runs in N + 15.
#[test]
fn a_look_change_holds_the_next_load_wait_for_fifteen_updates() {
    for name in [EVENT_ENTITY, NPC] {
        let mut session = start(vec![root(&[
            &marker(0),
            &LOOK,
            &load_wait(name),
            &marker(1),
            &PARK,
        ])]);
        assert_eq!(markers(&mut session), [(0, 0), (1, 15)], "actor {name:#x}");
    }
}

#[test]
fn a_second_look_change_starts_the_load_again() {
    let mut session = start(vec![root(&[
        &marker(0),
        &LOOK,
        &YIELD.repeat(5),
        &LOOK,
        &load_wait(NPC),
        &marker(1),
        &PARK,
    ])]);
    assert_eq!(markers(&mut session), [(0, 0), (1, 5 + 15)]);
}

/// The eight tasks change their looks in the update after their requests. All eight models are
/// resident 15 updates after that, so the first 0x80 holds and the other seven cost nothing.
#[test]
fn load_waits_on_models_requested_together_release_in_one_update() {
    let children: Vec<u32> = (0..8).map(|n| FIRST_CHILD + n).collect();
    let mut program = marker(0);
    program.extend(children.iter().flat_map(|&child| request(child)));
    program.extend(YIELD);
    for (number, &child) in (1..).zip(&children) {
        program.extend(load_wait(child));
        program.extend(marker(number));
    }
    program.extend(PARK);
    let mut blocks = vec![root(&[&program])];
    blocks.extend(children.iter().map(|&child| look_change_task(child)));
    let mut expected: Vec<(u32, usize)> = vec![(0, 0)];
    expected.extend((1..=8).map(|number| (number, 1 + 15)));
    assert_eq!(markers(&mut start(blocks)), expected);
}

/// Zone 261 event 36 from the MAPLOAD at 0x25BA to the 0x80 at 0x268C. The placement update P
/// requests five look changes and reaches the first 0x80, which holds because the MAPLOAD
/// released every model. The looks change in P + 1, and all eight 0x80 pass in P + 16.
#[test]
fn the_load_waits_after_a_map_load_hold_sixteen_updates() {
    let children: Vec<u32> = (0..8).map(|n| FIRST_CHILD + n).collect();
    let mut program = [&MAP_LOAD[..], &WAIT_ONE_UNIT[..], &marker(0)[..]].concat();
    program.extend(children[..5].iter().flat_map(|&child| request(child)));
    for (number, &child) in (1..).zip(&children) {
        program.extend(load_wait(child));
        program.extend(marker(number));
    }
    program.extend(PARK);
    let mut blocks = vec![root(&[&program])];
    blocks.extend(children.iter().map(|&child| look_change_task(child)));
    let mut expected: Vec<(u32, usize)> = vec![(0, 0)];
    expected.extend((1..=8).map(|number| (number, 16)));
    assert_eq!(markers(&mut start(blocks)), expected);
}

/// The actors get their models back in the update after the last MAPLOAD pass, which is the
/// update of the first marker. An actor that the host has not published does not hold.
#[test]
fn a_map_load_makes_every_published_actor_load_again() {
    let mut session = start(vec![root(&[
        &MAP_LOAD,
        &marker(0),
        &load_wait(UNPUBLISHED),
        &marker(1),
        &load_wait(NPC),
        &marker(2),
        &PARK,
    ])]);
    assert_eq!(markers(&mut session), [(0, 0), (1, 0), (2, 15)]);
}

/// The look change of one actor holds only that actor's 0x80, and only until its model is
/// resident.
#[test]
fn a_load_wait_on_a_resident_actor_costs_no_update() {
    let mut session = start(vec![
        root(&[
            &marker(0),
            &LOOK,
            &load_wait(FIRST_CHILD),
            &marker(1),
            &load_wait(NPC),
            &marker(2),
            &load_wait(NPC),
            &marker(3),
            &PARK,
        ]),
        look_change_task(FIRST_CHILD),
    ]);
    assert_eq!(markers(&mut session), [(0, 0), (1, 0), (2, 15), (3, 15)]);
}

/// Zone 261 event 36 at 0x23FA: the requested task changes the look one update after the root
/// passed its 0x80, so that 0x80 does not hold. A 0x80 after the look change does.
#[test]
fn a_look_change_after_the_load_wait_does_not_hold_the_task_that_passed_it() {
    let mut session = start(vec![
        root(&[
            &marker(0),
            &request(FIRST_CHILD),
            &load_wait(FIRST_CHILD),
            &marker(1),
            &YIELD,
            &marker(2),
            &load_wait(FIRST_CHILD),
            &marker(3),
            &PARK,
        ]),
        look_change_task(FIRST_CHILD),
    ]);
    assert_eq!(markers(&mut session), [(0, 0), (1, 0), (2, 1), (3, 1 + 15)]);
}

#[test]
fn the_event_end_drops_a_model_load() {
    let holds = [&LOOK[..], &load_wait(NPC)[..], &PARK[..]].concat();
    let next = [
        &marker(0)[..],
        &load_wait(NPC)[..],
        &marker(1)[..],
        &PARK[..],
    ]
    .concat();
    let mut session = start(vec![block(NPC, &[(EVENT, holds), (NEXT_EVENT, next)])]);
    for _ in 0..3 {
        session.tick(crate::session::EVENT_TICK_PERIOD.as_secs_f32());
    }
    assert_eq!(
        session.runner.as_ref().unwrap().current_opcode(),
        OP_LOADWAIT,
        "the first event ends while its model loads"
    );
    session.clear();
    begin(&mut session, NEXT_EVENT);
    assert_eq!(markers(&mut session), [(0, 0), (1, 0)]);
}
