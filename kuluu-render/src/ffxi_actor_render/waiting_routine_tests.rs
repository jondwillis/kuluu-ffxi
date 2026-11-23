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
