//! The MAPLOAD pass sequence of one task, without other actors.
//! Specification: `docs/mapload-live-provider-observations-20261215.json`,
//! `mapload_passes` and `selector_to_key`.

use super::*;
use crate::opcode_meta::OPCODE_META;
use crate::vm::{Park, OP_END, OP_MAPLOAD_KEEP};
use ffxi_dat::event_dat::{EventBlock, ZONE_PLAYER_ACTOR};

/// Operand slot 1 through reference 0, which the fixtures set to [`SELECTOR`].
const REFERENCE_ZERO: [u8; 2] = [0x00, 0x80];
/// The scene selector of !cs 15 in zone 31, Monarch Linn.
const SELECTOR: u32 = 6;

fn event(program: Vec<u8>) -> EventVm {
    let block = EventBlock {
        actor: ZONE_PLAYER_ACTOR,
        event_ids: vec![7],
        event_offsets: vec![0],
        references: vec![SELECTOR],
        event_data: program,
    };
    EventVm::start_at(&block, 0, 5, vec![])
}

fn map_load(op: u8) -> Vec<u8> {
    let mut program = vec![op];
    program.extend_from_slice(&REFERENCE_ZERO);
    program
}

/// The pass counter after each pass, the instruction pointer and the cues of one MAPLOAD.
fn passes(op: u8) -> Vec<(u16, usize, Vec<EventCue>)> {
    let mut program = map_load(op);
    program.push(OP_END);
    let mut vm = event(program);
    (0..3)
        .map(|_| {
            assert_eq!(vm.step(), StepResult::Waiting);
            assert!(vm.is_waiting(), "the host steps the next update");
            assert_eq!(vm.park(), Park::Yield);
            (vm.map_load_passes(), vm.exec_pointer(), vm.take_cues())
        })
        .collect()
}

#[test]
fn map_load_takes_three_yielding_passes_and_advances_three_bytes_after_the_last() {
    assert_eq!(OPCODE_META[OP_MAPLOAD as usize].size as usize, MAPLOAD_SIZE);
    assert_eq!(
        passes(OP_MAPLOAD),
        [
            (1, 0, vec![EventCue::ActorAttachmentsReleased]),
            (MAPLOAD_FINAL_PASS, 0, vec![]),
            (
                0,
                MAPLOAD_SIZE,
                vec![EventCue::SceneReset, EventCue::SceneMapLoad { map: 6 }]
            ),
        ]
    );
}

#[test]
fn keep_form_reads_its_operand_and_starts_the_scene_like_the_load_form() {
    assert_eq!(
        OPCODE_META[OP_MAPLOAD_KEEP as usize].size as usize,
        MAPLOAD_SIZE
    );
    assert_eq!(passes(OP_MAPLOAD_KEEP), passes(OP_MAPLOAD));
}

#[test]
fn every_pass_aborts_the_actor_pass_and_the_next_owner_pass_clears_it() {
    let mut program = map_load(OP_MAPLOAD);
    program.push(OP_END);
    let mut vm = event(program);
    for _ in 0..3 {
        vm.step();
        assert!(vm.actor_pass_aborted());
    }
    assert_eq!(vm.step(), StepResult::Done);
    assert!(!vm.actor_pass_aborted());
}

/// The counter is event-wide: each MAPLOAD starts from 0 because the last
/// pass of the one before reset it.
#[test]
fn consecutive_map_loads_each_take_three_passes() {
    let mut program = map_load(OP_MAPLOAD_KEEP);
    program.extend(map_load(OP_MAPLOAD));
    program.push(OP_END);
    let mut vm = event(program);
    let mut trace = Vec::new();
    for _ in 0..6 {
        assert_eq!(vm.step(), StepResult::Waiting);
        trace.push((
            vm.map_load_passes(),
            vm.exec_pointer(),
            vm.take_cues().len(),
        ));
    }
    assert_eq!(
        trace,
        [
            (1, 0, 1),
            (MAPLOAD_FINAL_PASS, 0, 0),
            (0, 3, 2),
            (1, 3, 1),
            (MAPLOAD_FINAL_PASS, 3, 0),
            (0, 6, 2),
        ]
    );
    assert_eq!(vm.step(), StepResult::Done);
}

/// Pass 1 releases the actor attachments before any scene work, and pass 3
/// resets the scene before it starts the next one. Both forms do the same.
#[test]
fn first_pass_releases_attachments_and_last_pass_resets_before_the_scene_start() {
    for op in [OP_MAPLOAD, OP_MAPLOAD_KEEP] {
        let cues: Vec<EventCue> = passes(op).into_iter().flat_map(|(.., c)| c).collect();
        assert_eq!(
            cues,
            [
                EventCue::ActorAttachmentsReleased,
                EventCue::SceneReset,
                EventCue::SceneMapLoad { map: 6 },
            ],
            "op 0x{op:02X}"
        );
    }
}

/// The release and reset cues add no pass: the event-wide counter and the
/// pointer follow the same three steps with one cue per kind each time.
#[test]
fn release_and_reset_cues_keep_three_passes_per_map_load() {
    let mut program = map_load(OP_MAPLOAD_KEEP);
    program.extend(map_load(OP_MAPLOAD));
    program.push(OP_END);
    let mut vm = event(program);
    let mut cues = Vec::new();
    let mut steps = 0;
    while vm.step() == StepResult::Waiting {
        steps += 1;
        cues.extend(vm.take_cues());
    }
    assert_eq!(steps, 6);
    let count = |want: &EventCue| cues.iter().filter(|c| *c == want).count();
    assert_eq!(count(&EventCue::ActorAttachmentsReleased), 2);
    assert_eq!(count(&EventCue::SceneReset), 2);
}

/// The static rule puts every selector from 600 up in the high block. Zone 261
/// event 36 loads 712 and then 705, its own zone.
#[test]
fn scene_file_id_switches_block_at_600() {
    for (selector, file_id) in [
        (6, 106),
        (31, 131),
        (34, 134),
        (540, 640),
        (599, 699),
        (600, 83_791),
        (699, 83_890),
        (700, 83_891),
        (705, 83_896),
        (712, 83_903),
        (744, 83_935),
    ] {
        assert_eq!(scene_resource_file_id(selector), file_id, "{selector}");
    }
}
