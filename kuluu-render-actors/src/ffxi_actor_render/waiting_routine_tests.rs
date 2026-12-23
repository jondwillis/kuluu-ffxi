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
        rebuilt_root_inits(&init_roots, [(7, first)], |_| false, |_| 0).is_empty(),
        "the first init comes from the special-pose trigger"
    );

    init_roots.insert(7, first);
    assert!(rebuilt_root_inits(&init_roots, [(7, first)], |_| false, |_| 0).is_empty());
    assert_eq!(
        rebuilt_root_inits(&init_roots, [(7, rebuilt), (8, first)], |_| false, |_| 0),
        vec![(7, INIT)]
    );
    assert!(
        rebuilt_root_inits(&init_roots, [(7, rebuilt)], |id| id == 7, |_| 0).is_empty(),
        "an init that already waits covers the rebuild"
    );
    assert!(
        rebuilt_root_inits(&init_roots, [(7, first), (7, rebuilt)], |_| false, |_| 0).is_empty(),
        "two roots for one entity wait until the old one is gone"
    );
}

#[test]
fn a_rebuilt_posed_actor_replays_its_pose_routine_after_init() {
    let first = Entity::from_raw_u32(10).unwrap();
    let rebuilt = Entity::from_raw_u32(11).unwrap();
    let init_roots = HashMap::from([(7, first)]);
    assert_eq!(
        rebuilt_root_inits(&init_roots, [(7, rebuilt)], |_| false, |_| 5),
        vec![(7, INIT), (7, INI1)],
        "an opened mimic stays open after its model is rebuilt"
    );
    assert_eq!(
        rebuilt_root_inits(&init_roots, [(7, rebuilt)], |_| false, |_| 4),
        vec![(7, INIT)],
        "a spawn-flagged zero is the plain pose"
    );
}

#[test]
fn only_other_model_assets_than_at_the_last_init_are_a_model_change() {
    let old = std::sync::Arc::new(kuluu_render_gfx::action_assets::ActionAssets::default());
    let new = std::sync::Arc::new(kuluu_render_gfx::action_assets::ActionAssets::default());
    let mut init_models = HashMap::new();
    assert!(
        !model_changed(&init_models, 7, &new),
        "no init has run yet, so the special-pose trigger owes the first"
    );
    init_models.insert(7, old.clone());
    assert!(!model_changed(&init_models, 7, &old));
    assert!(model_changed(&init_models, 7, &new));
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
    assert_eq!(
        battle_transition_routine(Some(ATTACK), DEATH),
        Some(*b"bton")
    );
    assert_eq!(battle_transition_routine(Some(NONE), DEATH), None);
    assert_eq!(battle_transition_routine(None, DEATH), None);
    assert_eq!(battle_transition_routine(Some(DEATH), DEATH), None);
    assert_eq!(battle_transition_routine(Some(DEATH), NONE), None);
}

#[test]
fn a_deferred_death_holds_its_routine_until_the_action_ends() {
    let mut dying = vec![7, 8];
    assert_eq!(
        take_due_death_routines(&mut dying, |_| true, |id| id == 8),
        [8]
    );
    assert_eq!(dying, [7], "the action still runs");
    assert_eq!(take_due_death_routines(&mut dying, |_| true, |_| true), [7]);
    assert!(take_due_death_routines(&mut dying, |_| true, |_| true).is_empty());

    let mut raised = vec![7];
    assert!(take_due_death_routines(&mut raised, |_| false, |_| true).is_empty());
    assert!(raised.is_empty());
}

#[test]
fn a_death_runs_the_disengage_routine_for_its_effects_only() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let bton = |model: u16| {
        let loaded = load_npc(&root, crate::look_resolver::npc_dat_id(model)).expect("model");
        let routines = loaded.all_routines();
        let lookup = crate::routine_timeline::RoutineLookup::new().with_actor(&routines);
        model_routine_timeline(&lookup, b"bton", true).expect("the model ships bton")
    };
    assert!(bton(2932)
        .stages
        .iter()
        .all(|t| t.stage.kind != ffxi_dat::scheduler::StageKind::Motion));
    let douz = bton(2336);
    for id in [b"eye1", b"lin1", b"kmr1"] {
        assert!(
            douz.stages.iter().any(|t| &t.stage.id == id),
            "{}",
            String::from_utf8_lossy(id)
        );
    }
}

// Effect-only model 2932 names `ntb?` in `ntob` and `btn?` in `bton`; the reference plays both
// (docs/actor-battle-transition-motion-implement-b978-w29-20261222.json). Its `init` stays
// effects-only.
#[test]
fn the_battle_transition_routines_keep_their_motion_stages() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let loaded = load_npc(&root, crate::look_resolver::npc_dat_id(2932)).expect("model 2932");
    let routines = loaded.all_routines();
    let lookup = crate::routine_timeline::RoutineLookup::new().with_actor(&routines);
    let plays_motion = |routine: &[u8; 4]| {
        model_routine_timeline(&lookup, routine, false)
            .expect("the model ships the routine")
            .stages
            .iter()
            .any(|t| t.stage.kind == ffxi_dat::scheduler::StageKind::Motion)
    };
    assert!(plays_motion(&ENGAGE_ROUTINE));
    assert!(plays_motion(&DISENGAGE_ROUTINE));
}
