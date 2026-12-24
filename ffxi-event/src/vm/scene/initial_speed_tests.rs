use std::collections::HashMap;

use ffxi_dat::dmsg::StringDat;

use super::*;
use crate::vm::OP_YIELD_FOREVER;
use crate::{DialogRunner, DialogStep};

const ACTOR: u32 = 0x0100_0001;

fn block(actor: u32, data: Vec<u8>, entries: Vec<u16>, references: Vec<u32>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![7; entries.len()],
        event_offsets: entries,
        references,
        event_data: data,
    }
}

fn controller(root: EventBlock) -> EventVm {
    let mut vm = EventVm::start(&root, 7, 1, vec![]).unwrap();
    let actor = root.actor;
    vm.attach_scene(
        Arc::new(EventDat { blocks: vec![root] }),
        actor,
        EventPosition::default(),
    );
    vm
}

/// MOVE to references[0] on x, then MOVE case 1 polls for arrival.
fn unsped_move() -> Vec<u8> {
    vec![
        OP_MOVE,
        0,
        0,
        0x80,
        1,
        0x80,
        1,
        0x80,
        OP_MOVE,
        1,
        OP_YIELD_FOREVER,
    ]
}

#[test]
fn a_new_actor_context_moves_at_the_initial_speed() {
    let mut vm = controller(block(ACTOR, unsped_move(), vec![0], vec![10000, 0]));
    assert_eq!(vm.movement_speed(), INITIAL_ACTOR_SPEED);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.take_cues().iter().any(|cue| matches!(cue,
        EventCue::ActorMove { actor, speed, .. }
            if *actor == ActorLookup(ACTOR) && *speed == INITIAL_ACTOR_SPEED
    )));
}

#[test]
fn a_player_move_without_a_speed_opcode_arrives() {
    let mut vm = controller(block(
        ZONE_PLAYER_ACTOR,
        unsped_move(),
        vec![0],
        vec![10000, 0],
    ));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.exec_pointer(), 8);
    // Speed 50 walks 5000 event units per second, so 0.1 s covers 500.
    vm.tick(0.1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.controlled_position().unwrap().x, 500);
    for _ in 0..20 {
        vm.tick(0.1);
        vm.step();
    }
    assert_eq!(vm.controlled_position().unwrap().x, 10000);
    assert_eq!(vm.exec_pointer(), 10);
}

/// Zone 80 event 175 plays past its third line. The zone block's player walk
/// (tag 154) has no 0x32 before its MOVE. With a zero initial speed it never
/// arrived, and an equal-priority player request behind it never ran.
#[test]
fn zone_80_event_175_plays_to_its_end() {
    const ZONE: u16 = 80;
    const EVENT: u16 = 175;
    const PLAYER: u32 = 0x0001_0F00;
    const PLAYER_INDEX: u16 = 0x400;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let read = |file_id| {
        let location = root.resolve(file_id).unwrap();
        std::fs::read(location.path_under(&root)).unwrap()
    };
    let dat =
        Arc::new(EventDat::parse(&read(ffxi_dat::event_locate::event_dat_file_id(ZONE))).unwrap());
    let strings = StringDat::parse(&read(ffxi_dat::zone_dat::string_dat_file_id(ZONE))).unwrap();
    let root = Arc::new(root);
    let (block, _) = EventVm::driving_block(&dat, PLAYER, EVENT).unwrap();
    let mut runner = DialogRunner::start_configured(
        block,
        EVENT,
        PLAYER_INDEX,
        vec![80, 72],
        std::time::Duration::from_nanos(33_333_333),
        |r| {
            r.set_current_zone(ZONE as i32);
            r.set_dat_root(Some(root.clone()));
            r.attach_scene(dat.clone(), block.actor, EventPosition::default());
        },
    )
    .unwrap();
    for (owner, ordinal) in EventVm::owner_blocks(&dat, EVENT) {
        if owner.actor != block.actor {
            runner.spawn_owner(owner, ordinal);
        }
    }
    // Host animations hold their requesters for two seconds, then finish.
    let mut holds: HashMap<(u32, [u8; 4]), (ActorLookup, u32)> = HashMap::new();
    let mut step = runner.advance(None, &strings);
    let mut frames = 0;
    let mut ticks = 0u32;
    loop {
        for cue in runner.take_cues() {
            let hold = match cue {
                EventCue::Scheduler { actor1, tag, .. } => Some((actor1, tag)),
                EventCue::ActorMotion { actor1, key, .. }
                | EventCue::ExtScheduler { actor1, key, .. } => Some((actor1, key)),
                _ => None,
            };
            if let Some((actor, key)) = hold {
                runner.hold_action_pending(actor, key);
                holds.insert((actor.0, key), (actor, ticks + 60));
            }
        }
        for action in runner.take_scene_actions() {
            if let SceneAction::PlayerPosition(position) = action {
                runner.acknowledge_position(position);
            }
        }
        holds.retain(|&(_, key), &mut (actor, due)| {
            if due <= ticks {
                runner.release_action_hold(actor, key);
            }
            due > ticks
        });
        step = match step {
            DialogStep::Frame(_) => {
                frames += 1;
                runner.advance(Some(0), &strings)
            }
            DialogStep::AwaitServerAck(_) => runner.ack_server(&strings),
            DialogStep::Ended { .. } => break,
            DialogStep::TextInput(input) => panic!("unexpected text input {input:?}"),
            DialogStep::ListSelect => panic!("unexpected list window"),
            DialogStep::AreaPick(_) => panic!("unexpected zone window"),
            DialogStep::Stopped(op) => panic!("stopped on opcode {op:#x} after {frames} frames"),
            DialogStep::Waiting => {
                ticks += 1;
                assert!(
                    ticks < 30 * 600,
                    "stalled after {frames} frames: park {:?} at {}",
                    runner.park(),
                    runner.exec_pointer()
                );
                runner.tick(1.0 / 30.0, &strings)
            }
        };
    }
    assert!(frames > 3, "ended after {frames} frames");
}
