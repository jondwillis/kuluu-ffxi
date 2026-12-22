use super::*;

const INIT: [u8; 4] = *b"init";
const INI1: [u8; 4] = *b"ini1";

#[test]
fn a_routine_triggered_before_the_model_loads_runs_once_after_it_loads() {
    let mut waiting = Vec::new();
    let ready = take_ready_routines(&mut waiting, [(7, INIT)], |_| true, |_| false);
    assert!(ready.is_empty());
    assert_eq!(waiting, vec![(7, INIT)]);

    let ready = take_ready_routines(&mut waiting, [], |_| true, |_| false);
    assert!(ready.is_empty(), "still loading");

    let ready = take_ready_routines(&mut waiting, [], |_| true, |id| id == 7);
    assert_eq!(ready, vec![(7, INIT)]);
    assert!(waiting.is_empty());

    let ready = take_ready_routines(&mut waiting, [], |_| true, |id| id == 7);
    assert!(ready.is_empty(), "runs exactly once");
}

#[test]
fn a_waiting_routine_is_dropped_when_its_entity_despawns() {
    let mut waiting = Vec::new();
    take_ready_routines(&mut waiting, [(7, INIT), (8, INIT)], |_| true, |_| false);
    let ready = take_ready_routines(&mut waiting, [], |id| id == 8, |_| true);
    assert_eq!(
        ready,
        vec![(8, INIT)],
        "7 left the tracked set before loading"
    );
    assert!(waiting.is_empty());
}

#[test]
fn routines_keep_trigger_order_and_a_loaded_model_runs_at_once() {
    let mut waiting = Vec::new();
    take_ready_routines(&mut waiting, [(7, INIT)], |_| true, |_| false);
    let ready = take_ready_routines(&mut waiting, [(7, INI1), (9, INIT)], |_| true, |id| id != 8);
    assert_eq!(ready, vec![(7, INIT), (7, INI1), (9, INIT)]);
    assert!(waiting.is_empty());
}

#[test]
fn a_rebuilt_actor_root_owes_one_init() {
    let first = Entity::from_raw_u32(10).unwrap();
    let rebuilt = Entity::from_raw_u32(11).unwrap();
    let mut init_roots = HashMap::new();
    assert!(
        rebuilt_root_inits(&init_roots, [(7, first)], |_| false).is_empty(),
        "the first init comes from the special-pose trigger"
    );

    init_roots.insert(7, first);
    assert!(rebuilt_root_inits(&init_roots, [(7, first)], |_| false).is_empty());
    assert_eq!(
        rebuilt_root_inits(&init_roots, [(7, rebuilt), (8, first)], |_| false),
        vec![(7, INIT)]
    );
    assert!(
        rebuilt_root_inits(&init_roots, [(7, rebuilt)], |id| id == 7).is_empty(),
        "an init that already waits covers the rebuild"
    );
    assert!(
        rebuilt_root_inits(&init_roots, [(7, first), (7, rebuilt)], |_| false).is_empty(),
        "two roots for one entity wait until the old one is gone"
    );
}

#[test]
fn engage_and_disengage_start_the_model_battle_routines() {
    use ffxi_proto::decode::animation::{ATTACK, DEATH, NONE};
    assert_eq!(
        battle_transition_routine(Some(NONE), ATTACK),
        Some(*b"ntob")
    );
    assert_eq!(
        battle_transition_routine(Some(ATTACK), NONE),
        Some(*b"bton")
    );
    assert_eq!(battle_transition_routine(None, NONE), None);
    assert_eq!(battle_transition_routine(None, ATTACK), None);
    assert_eq!(battle_transition_routine(Some(ATTACK), ATTACK), None);
    assert_eq!(battle_transition_routine(Some(ATTACK), DEATH), None);
    assert_eq!(battle_transition_routine(Some(DEATH), NONE), None);
}
