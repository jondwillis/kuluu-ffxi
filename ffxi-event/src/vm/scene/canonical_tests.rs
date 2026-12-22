use super::*;
use crate::vm::{Park, OP_END, OP_MAP_QUERY, OP_YIELD, OP_YIELD_FOREVER};

const FIRST: u32 = 0x0100_0001;
const SECOND: u32 = FIRST + 1;

fn block(actor: u32, program: Vec<u8>, entries: Vec<u16>) -> EventBlock {
    EventBlock {
        actor,
        event_ids: vec![7; entries.len()],
        event_offsets: entries,
        references: vec![],
        event_data: program,
    }
}

fn controller(root: EventBlock, others: Vec<EventBlock>) -> EventVm {
    let mut vm = EventVm::start_at(&root, usize::from(root.event_offsets[0]), 1, vec![]);
    let actor = root.actor;
    let mut blocks = vec![root];
    blocks.extend(others);
    vm.attach_scene(
        Arc::new(EventDat { blocks }),
        actor,
        EventPosition::default(),
    );
    vm
}

fn waiting_root(others: Vec<EventBlock>) -> EventVm {
    controller(
        block(ZONE_PLAYER_ACTOR, vec![OP_YIELD_FOREVER], vec![0]),
        others,
    )
}

fn request(op: u8, actor: u32, tag: u8) -> Vec<u8> {
    let mut bytes = vec![op, 8];
    bytes.extend(actor.to_le_bytes());
    bytes.push(tag);
    bytes
}

fn hud() -> Vec<u8> {
    vec![0x67, 0, 0, 0, 0, OP_END]
}

fn retire(vm: &mut EventVm, actor: u32, tag: u8) {
    let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
    let mut scheduler = scheduler.lock().unwrap();
    let queue = scheduler.actors.get(&actor).unwrap();
    let slot = queue
        .records
        .iter()
        .position(|record| record.priority != 255 && record.tag == tag)
        .unwrap();
    let generation = queue.records[slot].generation;
    scheduler.retire(TaskKey {
        actor,
        slot,
        generation,
    });
}

#[test]
fn root_task_owns_a_real_slot_and_participates_in_capacity_and_duplicates() {
    let mut vm = controller(block(FIRST, vec![OP_YIELD_FOREVER], vec![0; 18]), vec![]);
    assert!(vm.request_queued(FIRST, 0));
    assert!(!vm.push_request(FIRST, 8, 0));
    for tag in 1..16 {
        assert!(vm.push_request(FIRST, 8, tag));
    }
    assert!(vm.request_stack_full(FIRST));
    assert!(!vm.push_request(FIRST, 8, 16));
    assert_eq!(vm.active_requests(FIRST).len(), 16);
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.force_cancel();
    assert_eq!(vm.step(), StepResult::Cancelled);
}

#[test]
fn later_actors_observe_insertion_this_pass_but_earlier_and_self_actors_wait() {
    for (source, target) in [(FIRST, SECOND), (SECOND, FIRST), (FIRST, FIRST)] {
        let mut program = request(OP_REQSET, target, 1);
        program.push(OP_END);
        let entry = program.len() as u16;
        program.extend(hud());
        let root = block(source, program, vec![0, entry]);
        let others = if source == target {
            vec![]
        } else {
            let mut program = vec![OP_END];
            program.extend(hud());
            vec![block(target, program, vec![0, 1])]
        };
        let mut vm = controller(root, others);
        let later = target > source;
        assert_eq!(
            vm.step(),
            if later {
                StepResult::Idle
            } else {
                StepResult::Waiting
            }
        );
        if !later {
            assert!(vm.take_cues().is_empty());
            assert_eq!(vm.step(), StepResult::Idle);
        }
        assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
        assert_eq!(vm.step(), StepResult::Idle);
        assert!(vm.take_cues().is_empty());
    }
}

#[test]
fn host_actor_order_and_readiness_control_the_same_dispatcher() {
    let mut program = request(OP_REQSET, SECOND, 1);
    program.push(OP_END);
    let mut child = vec![OP_END];
    child.extend(hud());
    let mut vm = controller(
        block(FIRST, program, vec![0]),
        vec![block(SECOND, child, vec![0, 1])],
    );
    vm.set_actor_dispatch(
        FIRST,
        ActorDispatch {
            table_position: 2,
            ready: true,
        },
    );
    vm.set_actor_dispatch(
        SECOND,
        ActorDispatch {
            table_position: 1,
            ready: false,
        },
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.take_cues().is_empty());
    assert_eq!(vm.step(), StepResult::Waiting);
    vm.set_actor_dispatch(
        SECOND,
        ActorDispatch {
            table_position: 1,
            ready: true,
        },
    );
    assert_eq!(vm.step(), StepResult::Idle);
    assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
}

#[test]
fn recycled_high_slot_wins_an_equal_priority_tie() {
    let mut data = vec![OP_END, OP_YIELD, OP_YIELD_FOREVER];
    data.extend(hud());
    let mut vm = waiting_root(vec![block(FIRST, data, vec![0, 0, 1, 3])]);
    assert!(vm.push_request(FIRST, 8, 1));
    assert!(vm.push_request(FIRST, 8, 2));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(!vm.request_queued(FIRST, 1));
    assert!(vm.push_request(FIRST, 8, 3));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
    assert_eq!(vm.with_child_vm(FIRST, 0, |vm| vm.exec_pointer()), 1);
}

#[test]
fn inactive_records_keep_tag_status_and_idle_cursor_without_executing() {
    let mut vm = waiting_root(vec![block(FIRST, hud(), vec![0, 0])]);
    assert!(vm.push_request(FIRST, 255, 1));
    assert_eq!(vm.tag_status(FIRST, 1), TagStatus::Other);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.tag_status(FIRST, 1), TagStatus::Current);
    assert!(vm.active_requests(FIRST).is_empty());
    assert!(vm.take_cues().is_empty());
    assert!(vm.request_at_or_below(FIRST, 255));
    assert!(!vm.request_at_or_below(FIRST, 254));
}

#[test]
fn checked_request_releases_at_selection_and_enqueue_wait_releases_at_absence() {
    for opcode in [OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        let mut program = request(opcode, SECOND, 1);
        program.extend(hud());
        let mut vm = controller(
            block(FIRST, program, vec![0]),
            vec![block(SECOND, vec![OP_YIELD_FOREVER], vec![0, 0])],
        );
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.request_phase(), RequestPhase::AwaitSelection);
        assert_eq!(vm.exec_pointer(), 0);
        assert_eq!(vm.step(), StepResult::Waiting);
        if opcode == OP_REQSET_CHECKED {
            assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
            assert_eq!(vm.request_phase(), RequestPhase::New);
        } else {
            assert!(vm.take_cues().is_empty());
            assert_eq!(vm.request_phase(), RequestPhase::AwaitAbsence);
            assert_eq!(vm.step(), StepResult::Waiting);
        }
        retire(&mut vm, SECOND, 1);
        assert_eq!(vm.step(), StepResult::Idle);
        if opcode == OP_REQUEST_WAIT {
            assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
        }
    }
}

#[test]
fn revoked_destinations_advance_later_request_phases_without_retiring_work() {
    for opcode in [OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        let mut program = request(opcode, FIRST, 1);
        program.extend(hud());
        let end = program.len();
        let mut vm = controller(
            block(SECOND, program, vec![0]),
            vec![block(FIRST, vec![OP_YIELD_FOREVER], vec![0, 0])],
        );
        vm.set_actor_presence(FIRST, Some(1));
        vm.set_actor_presence(SECOND, Some(2));
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.request_phase(), RequestPhase::AwaitSelection);
        assert_eq!(vm.active_requests(FIRST), vec![(8, 1)]);

        vm.set_actor_presence(FIRST, None);
        // Advancing past the request reaches the following ordinary HUD yield.
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(
            vm.exec_pointer(),
            end - 1,
            "the terminal END retains its PC"
        );
        assert_eq!(vm.request_phase(), RequestPhase::New);
        assert_eq!(vm.active_requests(FIRST), vec![(8, 1)]);
        assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
        // The retained destination remains live and can still hold the event open.
        assert_eq!(vm.step(), StepResult::Waiting);
        vm.force_cancel();
        assert_eq!(vm.step(), StepResult::Cancelled);
    }
}

#[test]
fn disappearing_before_selection_still_requires_the_second_enqueue_wait_phase() {
    let mut program = request(OP_REQUEST_WAIT, FIRST, 1);
    program.extend(hud());
    let mut vm = controller(
        block(SECOND, program, vec![0]),
        vec![block(FIRST, vec![OP_YIELD_FOREVER], vec![0, 0])],
    );
    assert_eq!(vm.step(), StepResult::Waiting);
    retire(&mut vm, FIRST, 1);
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.request_phase(), RequestPhase::AwaitAbsence);
    assert!(vm.take_cues().is_empty());
    assert_eq!(vm.step(), StepResult::Idle);
    assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
}

#[test]
fn retired_zero_tags_keep_enqueue_wait_parked_until_explicit_cleanup() {
    let mut program = request(OP_REQUEST_WAIT, SECOND, 0);
    program.push(OP_END);
    let mut vm = controller(
        block(FIRST, program, vec![0]),
        vec![block(SECOND, vec![OP_END], vec![0])],
    );
    let scheduler = Arc::downgrade(&vm.scene.as_ref().unwrap().scheduler.get().unwrap());
    for _ in 0..5 {
        assert_eq!(vm.step(), StepResult::Waiting);
    }
    assert_eq!(vm.request_phase(), RequestPhase::AwaitAbsence);
    assert_eq!(vm.park(), Park::RequestWait);
    assert!(vm.active_requests(SECOND).is_empty());
    vm.force_cancel();
    assert_eq!(vm.step(), StepResult::Cancelled);
    drop(vm);
    assert!(scheduler.upgrade().is_none());
}

#[test]
fn full_request_callers_retry_without_advancing_or_exceeding_capacity() {
    for opcode in [OP_REQSET, OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        let mut program = request(opcode, FIRST, 16);
        program.push(OP_END);
        let mut vm = controller(
            block(ZONE_PLAYER_ACTOR, program, vec![0]),
            vec![block(FIRST, vec![OP_YIELD_FOREVER], vec![0; 17])],
        );
        for tag in 0..16 {
            assert!(vm.push_request(FIRST, 8, tag));
        }
        for _ in 0..3 {
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.exec_pointer(), 0);
            assert_eq!(vm.request_phase(), RequestPhase::New);
            assert_eq!(vm.active_requests(FIRST).len(), 16);
            assert_eq!(vm.park(), Park::RequestWait);
        }
        retire(&mut vm, FIRST, 5);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert!(vm.request_queued(FIRST, 16));
        assert_eq!(vm.active_requests(FIRST).len(), 16);
        assert_eq!(
            vm.request_phase(),
            if opcode == OP_REQSET {
                RequestPhase::New
            } else {
                RequestPhase::AwaitSelection
            }
        );
        assert_eq!(vm.exec_pointer(), if opcode == OP_REQSET { 7 } else { 0 });
    }
}

#[test]
fn signed_tag_comparison_is_distinct_from_active_membership_and_status() {
    for tag in [0, 1, 127, 128, 255] {
        let mut vm = waiting_root(vec![block(FIRST, vec![OP_YIELD_FOREVER], vec![0; 256])]);
        assert!(vm.push_request(FIRST, 8, tag));
        assert_eq!(vm.push_request(FIRST, 8, tag), tag >= 128);
        assert_eq!(
            vm.active_requests(FIRST).len(),
            if tag >= 128 { 2 } else { 1 }
        );
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(
            vm.tag_status(FIRST, tag),
            if tag >= 128 {
                TagStatus::Absent
            } else {
                TagStatus::Current
            }
        );
    }
}

#[test]
fn retirement_preserves_phase_in_the_recycled_physical_record() {
    let mut vm = waiting_root(vec![block(FIRST, vec![OP_END], vec![0, 0, 0])]);
    assert!(vm.push_request(FIRST, 8, 1));
    let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
    scheduler
        .lock()
        .unwrap()
        .actors
        .get_mut(&FIRST)
        .unwrap()
        .records[15]
        .phase = RequestPhase::AwaitAbsence;
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.push_request(FIRST, 8, 2));
    let scheduler = scheduler.lock().unwrap();
    let record = &scheduler.actors[&FIRST].records[15];
    assert_eq!(record.tag, 2);
    assert_eq!(record.phase, RequestPhase::AwaitAbsence);
}

#[test]
fn missing_targets_and_invalid_request_phases_cleanup_without_advancing_another_task() {
    for opcode in [OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        for phase in [RequestPhase::AwaitSelection, RequestPhase::AwaitAbsence] {
            let mut program = request(opcode, SECOND, 1);
            program.extend(hud());
            let mut vm = controller(block(FIRST, program, vec![0]), vec![]);
            vm.set_request_phase(phase);
            assert_eq!(vm.step(), StepResult::Idle);
            assert_eq!(vm.request_phase(), RequestPhase::New);
            assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
        }
    }
}

#[test]
fn duplicate_admission_on_a_full_target_advances_instead_of_retrying() {
    for opcode in [OP_REQSET, OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        let mut program = request(opcode, FIRST, 1);
        program.extend(hud());
        let mut vm = controller(
            block(ZONE_PLAYER_ACTOR, program, vec![0]),
            vec![block(FIRST, vec![OP_YIELD_FOREVER], vec![0; 16])],
        );
        for tag in 0..16 {
            assert!(vm.push_request(FIRST, 8, tag));
        }
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.request_phase(), RequestPhase::New);
        assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
        assert_eq!(vm.active_requests(FIRST).len(), 16);
    }
}

#[test]
fn initial_request_outcomes_match_the_qualified_duplicate_full_and_inactive_matrix() {
    for opcode in [OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        for priority in [8, 255] {
            for tag in [0, 1, 127, 128, 255] {
                for full in [false, true] {
                    for duplicate in [false, true] {
                        let mut program = request(opcode, FIRST, tag);
                        program[1] = priority;
                        program.push(OP_END);
                        let mut vm = controller(
                            block(ZONE_PLAYER_ACTOR, program, vec![0]),
                            vec![block(FIRST, vec![OP_YIELD_FOREVER], vec![0; 256])],
                        );
                        if full {
                            for index in 0..16 {
                                let existing = if duplicate && index == 0 {
                                    tag
                                } else {
                                    40 + index
                                };
                                assert!(vm.push_request(FIRST, 16, existing));
                            }
                        } else if duplicate {
                            assert!(vm.push_request(FIRST, 16, tag));
                        }
                        let before = vm.active_requests(FIRST).len();
                        let duplicate = duplicate && tag < 128;
                        let inserted = !duplicate && !full;
                        assert_eq!(vm.step(), StepResult::Waiting);
                        assert_eq!(vm.exec_pointer(), if duplicate { 7 } else { 0 });
                        assert_eq!(
                            vm.request_phase(),
                            if inserted {
                                RequestPhase::AwaitSelection
                            } else {
                                RequestPhase::New
                            }
                        );
                        assert_eq!(
                            vm.active_requests(FIRST).len(),
                            before + usize::from(inserted && priority != 255)
                        );
                        assert!(vm.take_cues().is_empty());
                    }
                }
            }
        }
    }
}

#[test]
fn other_task_status_waits_until_selection_then_follows_the_caller_phase_contract() {
    for opcode in [OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        let mut program = request(opcode, SECOND, 1);
        program.extend(hud());
        let mut vm = controller(
            block(FIRST, program, vec![0]),
            vec![block(SECOND, vec![OP_YIELD_FOREVER], vec![0; 3])],
        );
        assert!(vm.push_request(SECOND, 0, 2));
        for _ in 0..3 {
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.request_phase(), RequestPhase::AwaitSelection);
            assert!(vm.take_cues().is_empty());
        }
        retire(&mut vm, SECOND, 2);
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.request_phase(), RequestPhase::AwaitSelection);
        assert_eq!(vm.step(), StepResult::Waiting);
        if opcode == OP_REQSET_CHECKED {
            assert_eq!(vm.request_phase(), RequestPhase::New);
            assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
        } else {
            assert_eq!(vm.request_phase(), RequestPhase::AwaitAbsence);
            assert!(vm.take_cues().is_empty());
        }
    }
}

#[test]
fn inactive_request_publication_preserves_caller_phases_and_allows_later_active_insertion() {
    for opcode in [OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        let mut program = request(opcode, FIRST, 1);
        program[1] = 255;
        program.extend(hud());
        let mut vm = controller(
            block(ZONE_PLAYER_ACTOR, program, vec![0]),
            vec![block(FIRST, hud(), vec![0, 0])],
        );
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.request_phase(), RequestPhase::AwaitSelection);
        assert!(vm.active_requests(FIRST).is_empty());
        assert!(vm.take_cues().is_empty());
        if opcode == OP_REQSET_CHECKED {
            assert_eq!(vm.step(), StepResult::Idle);
            assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
        } else {
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.request_phase(), RequestPhase::AwaitAbsence);
            for _ in 0..3 {
                assert_eq!(vm.step(), StepResult::Waiting);
            }
            assert!(vm.take_cues().is_empty());
        }
        assert!(vm.push_request(FIRST, 8, 1));
        assert_eq!(vm.active_requests(FIRST).len(), 1);
        assert_eq!(vm.step(), StepResult::Idle);
        assert_eq!(
            vm.take_cues().len(),
            if opcode == OP_REQSET_CHECKED { 1 } else { 2 }
        );
    }
}

#[test]
fn root_refusal_remains_observable_if_the_host_retries() {
    let mut vm = controller(
        block(
            FIRST,
            vec![OP_MAP_QUERY, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            vec![0],
        ),
        vec![],
    );
    for _ in 0..3 {
        assert_eq!(vm.step(), StepResult::Unimplemented(OP_MAP_QUERY));
        assert_eq!(vm.exec_pointer(), 0);
        assert_eq!(vm.active_requests(FIRST).len(), 1);
    }
}

#[test]
fn checked_request_cleans_a_recycled_absence_phase_without_enqueuing() {
    let mut program = request(OP_REQSET_CHECKED, SECOND, 1);
    program.extend(hud());
    let mut vm = controller(
        block(FIRST, program, vec![0]),
        vec![block(SECOND, vec![OP_YIELD_FOREVER], vec![0, 0])],
    );
    vm.set_actor_dispatch(
        SECOND,
        ActorDispatch {
            table_position: 2,
            ready: true,
        },
    );
    vm.set_request_phase(RequestPhase::AwaitAbsence);
    assert_eq!(vm.step(), StepResult::Idle);
    assert_eq!(vm.request_phase(), RequestPhase::New);
    assert!(vm.active_requests(SECOND).is_empty());
    assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
}

#[test]
fn full_queue_retries_preserve_the_target_actor_state() {
    let mut program = request(OP_REQUEST_WAIT, FIRST, 16);
    program.push(OP_END);
    let mut vm = controller(
        block(ZONE_PLAYER_ACTOR, program, vec![0]),
        vec![block(FIRST, vec![OP_YIELD_FOREVER], vec![0; 17])],
    );
    for tag in 0..16 {
        assert!(vm.push_request(FIRST, 8, tag));
    }
    vm.set_actor_dispatch(
        FIRST,
        ActorDispatch {
            table_position: 1,
            ready: false,
        },
    );
    let state = vm.with_child_vm(FIRST, 0, |vm| vm.actor_state.clone());
    state.lock().unwrap().work_local[0] = 17;
    state.lock().unwrap().jump_index = 2;
    let scheduler = vm.scene.as_ref().unwrap().scheduler.get().unwrap();
    let before = vm.active_requests(FIRST);
    for _ in 0..3 {
        assert_eq!(vm.step(), StepResult::Waiting);
        assert_eq!(vm.active_requests(FIRST), before);
        assert_eq!(vm.exec_pointer(), 0);
        assert_eq!(vm.request_phase(), RequestPhase::New);
        assert_eq!(state.lock().unwrap().work_local[0], 17);
        assert_eq!(state.lock().unwrap().jump_index, 2);
        assert_eq!(scheduler.lock().unwrap().actors[&FIRST].selected, 0);
    }
}

#[test]
fn answered_frames_close_while_their_root_or_child_task_is_preempted() {
    for root in [false, true] {
        for menu in [false, true] {
            let mut program = if menu {
                vec![0x24, 0, 0x80, 1, 0x80, 0, 0, 0x25, OP_END]
            } else {
                vec![0x1D, 0, 0x80, 0x23, OP_END]
            };
            let preemptor = program.len() as u16;
            program.push(OP_YIELD_FOREVER);
            let mut owner = block(FIRST, program, vec![0, preemptor]);
            owner.references = vec![0, 0];
            let mut vm = if root {
                controller(owner, vec![])
            } else {
                let mut vm = waiting_root(vec![owner]);
                vm.enqueue_request(FIRST, OWNER_REQUEST_PRIORITY, 0, Some(0))
                    .unwrap();
                vm
            };
            let result = vm.step();
            if menu {
                assert!(matches!(result, StepResult::AwaitChoice(_)));
            } else {
                assert_eq!(result, StepResult::Waiting);
                assert_eq!(vm.take_message_publications().len(), 1);
            }
            assert!(vm.frame_displayed());
            assert!(vm.push_request(FIRST, 0, 1));
            assert_eq!(vm.step(), StepResult::Waiting);
            if menu {
                vm.select_choice(Some(2));
            } else {
                vm.dismiss_message();
            }
            assert!(
                !vm.frame_displayed(),
                "answered frame remains open: root={root}, menu={menu}"
            );
            assert_eq!(vm.step(), StepResult::Waiting);
            assert!(!vm.frame_displayed());
            retire(&mut vm, FIRST, 1);
            if menu {
                // The answered 0x25 steps past itself and yields first.
                assert_eq!(vm.step(), StepResult::Waiting);
            }
            assert_eq!(
                vm.step(),
                if root {
                    StepResult::Idle
                } else {
                    StepResult::Waiting
                }
            );
            assert!(vm.active_requests(FIRST).is_empty());
            if menu {
                assert_eq!(vm.work_zone(0), 2);
            }
        }
    }
}

#[test]
fn frame_response_keys_survive_retirement_and_reuse_of_another_record() {
    let mut owner = block(
        FIRST,
        vec![OP_END, 0x1D, 0, 0x80, 0x23, OP_END],
        vec![0, 1, 0],
    );
    owner.references = vec![0];
    let mut vm = waiting_root(vec![owner]);
    assert!(vm.push_request(FIRST, 32, 0));
    assert!(vm.push_request(FIRST, 16, 1));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert_eq!(vm.take_message_publications().len(), 1);
    retire(&mut vm, FIRST, 0);
    assert!(vm.push_request(FIRST, 0, 2));
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.frame_displayed());
    vm.dismiss_message();
    assert!(!vm.frame_displayed());
    assert_eq!(vm.step(), StepResult::Waiting);
    assert!(vm.active_requests(FIRST).is_empty());
}

/// Sixteen unused records leave every slot free for active work, and active
/// capacity still stops at sixteen.
#[test]
fn unused_records_do_not_consume_active_capacity() {
    let mut vm = waiting_root(vec![block(FIRST, vec![OP_YIELD_FOREVER], vec![0; 64])]);
    for tag in 0..16 {
        assert!(vm.push_request(FIRST, 255, 40 + tag));
    }
    assert!(vm.active_requests(FIRST).is_empty());
    assert!(!vm.request_stack_full(FIRST));
    for tag in 0..16 {
        assert!(vm.push_request(FIRST, 8, tag), "active tag {tag}");
    }
    assert_eq!(vm.active_requests(FIRST).len(), 16);
    assert!(vm.request_stack_full(FIRST));
    assert!(!vm.push_request(FIRST, 8, 16));
    assert_eq!(vm.active_requests(FIRST).len(), 16);
}

/// Opcode 0x27 publishes an unused record without blocking: the caller
/// advances at once, and the record neither runs nor emits a cue.
#[test]
fn nonblocking_request_with_the_unused_priority_advances_without_running_the_target() {
    let mut program = request(OP_REQSET, FIRST, 1);
    program[1] = 255;
    program.extend(hud());
    let mut vm = controller(
        block(ZONE_PLAYER_ACTOR, program, vec![0]),
        vec![block(FIRST, hud(), vec![0, 0])],
    );
    assert_eq!(vm.step(), StepResult::Idle);
    assert_eq!(vm.request_phase(), RequestPhase::New);
    assert!(vm.active_requests(FIRST).is_empty());
    assert_ne!(vm.tag_status(FIRST, 1), TagStatus::Absent);
    assert_eq!(
        vm.take_cues(),
        [EventCue::HudHide { hide: true }],
        "only the caller's own HUD op runs"
    );
    assert_eq!(vm.step(), StepResult::Idle);
    assert!(vm.take_cues().is_empty());
}

/// Opcode 0x27 inserts and continues in the same step; 0x28 and 0x29 hold
/// the caller at the request until a later poll.
#[test]
fn only_the_nonblocking_request_continues_in_the_inserting_step() {
    for opcode in [OP_REQSET, OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
        let mut program = request(opcode, FIRST, 1);
        program.extend(hud());
        let mut vm = controller(
            block(ZONE_PLAYER_ACTOR, program, vec![0]),
            vec![block(FIRST, vec![OP_YIELD_FOREVER], vec![0, 0])],
        );
        vm.step();
        assert!(vm.request_queued(FIRST, 1));
        if opcode == OP_REQSET {
            assert_eq!(vm.take_cues(), [EventCue::HudHide { hide: true }]);
            assert_eq!(vm.request_phase(), RequestPhase::New);
        } else {
            assert!(vm.take_cues().is_empty());
            assert_eq!(vm.exec_pointer(), 0);
            assert_eq!(vm.request_phase(), RequestPhase::AwaitSelection);
        }
    }
}

/// A high tag is inserted and runs, but the signed status compare never
/// finds it. Opcode 0x28 then releases on its first poll; opcode 0x29 moves
/// to the absence phase and releases on the poll after.
#[test]
fn high_tag_requests_release_through_the_absent_status() {
    for tag in [128, 255] {
        for opcode in [OP_REQSET_CHECKED, OP_REQUEST_WAIT] {
            let mut program = request(opcode, FIRST, tag);
            program.extend(hud());
            let mut vm = controller(
                block(ZONE_PLAYER_ACTOR, program, vec![0]),
                vec![block(FIRST, vec![OP_YIELD_FOREVER], vec![0; 256])],
            );
            assert_eq!(vm.step(), StepResult::Waiting);
            assert_eq!(vm.request_phase(), RequestPhase::AwaitSelection);
            assert_eq!(vm.active_requests(FIRST), vec![(8, tag)]);
            assert_eq!(vm.tag_status(FIRST, tag), TagStatus::Absent);
            assert_eq!(vm.step(), StepResult::Waiting);
            if opcode == OP_REQUEST_WAIT {
                assert_eq!(vm.request_phase(), RequestPhase::AwaitAbsence);
                assert!(vm.take_cues().is_empty());
                assert_eq!(vm.step(), StepResult::Waiting);
            }
            assert_eq!(vm.request_phase(), RequestPhase::New);
            assert_eq!(
                vm.take_cues(),
                [EventCue::HudHide { hide: true }],
                "tag {tag} op 0x{opcode:02X}"
            );
            assert_eq!(vm.active_requests(FIRST), vec![(8, tag)]);
            vm.force_cancel();
            assert_eq!(vm.step(), StepResult::Cancelled);
        }
    }
}
