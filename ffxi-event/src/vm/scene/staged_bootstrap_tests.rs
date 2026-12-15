//! Staged participant initialization: `docs/event-global-init-observations.json`
//! (`participant_admission`, `bootstrap_initialization`, `readiness_handoff`) and
//! `docs/event-scheduler-request-observations.json` (`initialization`, `task_records`).

use super::*;
use crate::vm::{OP_END, OP_MESSAGE, OP_MESWAIT, OP_YIELD_FOREVER};
use ffxi_dat::event_dat::EVENT_ID_WILDCARD;

const EVENT: u16 = 7;
const FIRST: u32 = 0x0100_0001;
const SECOND: u32 = FIRST + 1;

fn block(actor: u32, ids: Vec<u16>, offsets: Vec<u16>, data: Vec<u8>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: ids,
        event_offsets: offsets,
        references: vec![11, 22],
        event_data: data,
    }
}

/// Entry zero is `initial`; event 7 selects `selected`, at directory ordinal one.
/// Ordinal two, event 8, gives requests for tag two the same program.
fn participant(actor: u32, initial: &[u8], selected: &[u8]) -> EventBlock {
    let selected_offset = initial.len() as u16;
    block(
        actor,
        vec![0, EVENT, EVENT + 1],
        vec![0, selected_offset, selected_offset],
        [initial, selected].concat(),
    )
}

fn request(actor: u32, tag: u8) -> Vec<u8> {
    let mut bytes = vec![OP_REQSET, 8];
    bytes.extend(actor.to_le_bytes());
    bytes.push(tag);
    bytes
}

/// Start the way a session trigger does: admit every context in DAT order,
/// then initialize in actor-table order. `blocks` is in DAT order.
fn staged(driver: u32, blocks: Vec<EventBlock>) -> EventVm {
    let dat = Arc::new(EventDat { blocks });
    let root = dat.block_for_actor(driver).unwrap().clone();
    let mut vm = EventVm::prepare(&root, EVENT, 1, vec![], std::time::Duration::ZERO).unwrap();
    vm.attach_scene(dat.clone(), driver, EventPosition::default());
    for actor in [FIRST, SECOND] {
        vm.set_actor_presence(actor, ActorLookup(actor).target_index());
    }
    vm.stage_bootstrap(&root);
    for (owner, ordinal) in EventVm::owner_blocks(&dat, EVENT) {
        if owner.actor != driver {
            vm.spawn_owner(owner, ordinal);
        }
    }
    vm.finish_bootstrap();
    vm
}

fn speakers(vm: &mut EventVm) -> Vec<Option<u16>> {
    vm.take_message_publications()
        .into_iter()
        .map(|message| message.speaker_index)
        .collect()
}

#[test]
fn initialization_follows_table_order_when_file_order_differs() {
    let speak = [OP_MESSAGE, 0, 0x80, OP_MESWAIT];
    for driver in [FIRST, SECOND] {
        let vm_blocks = vec![
            participant(SECOND, &speak, &[OP_YIELD_FOREVER]),
            participant(FIRST, &speak, &[OP_YIELD_FOREVER]),
        ];
        let mut vm = staged(driver, vm_blocks);
        assert_eq!(speakers(&mut vm), [Some(1), Some(2)], "driver {driver:#x}");
    }
}

#[test]
fn bootstrap_requests_to_earlier_later_and_self_actors_stay_queued() {
    // (source, target): later, earlier and self.
    for (source, target) in [(FIRST, SECOND), (SECOND, FIRST), (FIRST, FIRST)] {
        for file_order in [[FIRST, SECOND], [SECOND, FIRST]] {
            let blocks = file_order
                .iter()
                .map(|&actor| {
                    let mut initial = if actor == source {
                        request(target, 2)
                    } else {
                        vec![]
                    };
                    initial.push(OP_END);
                    participant(actor, &initial, &[OP_YIELD_FOREVER])
                })
                .collect();
            let vm = staged(FIRST, blocks);
            for actor in [FIRST, SECOND] {
                let mut expected = vec![(16, 1)];
                if actor == target {
                    expected.push((8, 2));
                }
                assert_eq!(
                    vm.active_requests(actor),
                    expected,
                    "source {source:#x} target {target:#x} file order {file_order:x?}"
                );
            }
        }
    }
}

#[test]
fn a_later_actor_initialization_keeps_a_request_for_its_selected_tag() {
    // Record zero of the later actor is unused when the earlier bootstrap runs.
    let mut initial = request(SECOND, 1);
    initial.push(OP_END);
    let vm = staged(
        FIRST,
        vec![
            participant(FIRST, &initial, &[OP_YIELD_FOREVER]),
            participant(SECOND, &[OP_END], &[OP_YIELD_FOREVER]),
        ],
    );
    assert_eq!(vm.active_requests(SECOND), [(16, 1), (8, 1)]);
}

#[test]
fn a_self_request_during_bootstrap_meets_the_bootstrap_record() {
    // Record zero holds tag zero at priority 128 while entry zero runs.
    for (tag, expected) in [(0, vec![(16, 1)]), (1, vec![(16, 1), (8, 1)])] {
        let mut initial = request(SECOND, tag);
        initial.push(OP_END);
        let vm = staged(
            FIRST,
            vec![
                participant(FIRST, &[OP_END], &[OP_YIELD_FOREVER]),
                participant(SECOND, &initial, &[OP_YIELD_FOREVER]),
            ],
        );
        assert_eq!(vm.active_requests(SECOND), expected, "tag {tag}");
    }
}

#[test]
fn wildcard_and_selected_end_participants_initialize() {
    let speak = [OP_MESSAGE, 1, 0x80, OP_END];
    // Wildcard only, exact after an earlier wildcard, and an exact END entry.
    for (ids, offsets, tag) in [
        (vec![0, EVENT_ID_WILDCARD], vec![0, 4], 1),
        (vec![0, EVENT_ID_WILDCARD, EVENT], vec![0, 0, 4], 2),
        (vec![0, EVENT], vec![0, 3], 1),
    ] {
        let mut data = speak.to_vec();
        data.push(OP_END);
        let owner = block(SECOND, ids, offsets, data);
        let mut vm = staged(
            FIRST,
            vec![participant(FIRST, &[OP_END], &[OP_YIELD_FOREVER]), owner],
        );
        let messages = vm.take_message_publications();
        assert_eq!(messages.len(), 1, "tag {tag}");
        assert_eq!(messages[0].speaker_index, Some(2));
        assert_eq!(vm.active_requests(SECOND), [(16, tag)]);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert!(vm.active_requests(SECOND).is_empty(), "tag {tag}");
        assert!(vm.take_message_publications().is_empty());
    }
}

#[test]
fn selected_dispatch_waits_for_the_readiness_pass() {
    let vm_blocks = vec![
        participant(
            FIRST,
            &[OP_MESSAGE, 0, 0x80, OP_END],
            &[OP_MESSAGE, 1, 0x80, OP_MESWAIT],
        ),
        participant(SECOND, &[OP_END], &[OP_YIELD_FOREVER]),
    ];
    let mut vm = staged(FIRST, vm_blocks);
    assert_eq!(speakers(&mut vm), [Some(1)]);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.take_message_publications().is_empty(), "not ready");
    assert_eq!(vm.step(), StepResult::Waiting);
    let selected = vm.take_message_publications();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].message_id, 22);
}

#[test]
fn a_repeated_admission_does_not_run_bootstrap_again() {
    let speak = [OP_MESSAGE, 0, 0x80, OP_END];
    let other = participant(SECOND, &speak, &[OP_YIELD_FOREVER]);
    let mut vm = staged(
        FIRST,
        vec![
            participant(FIRST, &[OP_END], &[OP_YIELD_FOREVER]),
            other.clone(),
        ],
    );
    assert_eq!(speakers(&mut vm), [Some(2)]);
    vm.spawn_owner(&other, 1);
    assert!(vm.take_message_publications().is_empty());
    assert_eq!(vm.active_requests(SECOND), [(16, 1)]);
}
