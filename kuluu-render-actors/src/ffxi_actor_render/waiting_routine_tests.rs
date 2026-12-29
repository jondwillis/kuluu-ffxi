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
fn the_model_ready_step_picks_the_initial_motion_by_animation_byte() {
    assert_eq!(initial_motion(false, 0), InitialMotion::Load);
    assert_eq!(initial_motion(false, 1), InitialMotion::Load);
    assert_eq!(initial_motion(false, 0x22), InitialMotion::LoadThenSettled);
    assert_eq!(initial_motion(false, 0x40), InitialMotion::Seated);
    assert_eq!(initial_motion(false, 0x32), InitialMotion::FishingReplay);
    assert_eq!(initial_motion(true, 0x22), InitialMotion::Fixture);
    assert_eq!(InitialMotion::Load.routines(), [INIT]);
    assert_eq!(InitialMotion::LoadThenSettled.routines(), [INIT, *b"inte"]);
    assert!(InitialMotion::Seated.routines().is_empty());
    assert!(InitialMotion::FishingReplay.routines().is_empty());
    assert!(InitialMotion::Fixture.routines().is_empty());
}

#[test]
fn a_seated_own_character_is_seated_at_its_model_ready_step() {
    let snapshot = kuluu_snapshot::SceneSnapshot {
        self_char_id: Some(7),
        self_server_status: 0x3F,
        ..Default::default()
    };
    let own = model_ready_animation(&snapshot, 7, Some(0));
    assert_eq!(initial_motion(false, own), InitialMotion::Seated);
    let other = model_ready_animation(&snapshot, 8, Some(0));
    assert_eq!(initial_motion(false, other), InitialMotion::Load);
}

#[test]
fn a_model_rebuild_repeats_the_model_ready_step() {
    let first = Entity::from_raw_u32(10).unwrap();
    let rebuilt = Entity::from_raw_u32(11).unwrap();
    let mut init_roots = HashMap::new();
    let settled = |_: u32| InitialMotion::LoadThenSettled;

    let mut stepped = Vec::new();

    let ready = model_ready_routines(
        &mut init_roots,
        vec![(7, INIT)],
        |_| Some(first),
        settled,
        |root| stepped.push(root),
    );
    assert_eq!(ready, vec![(7, INIT), (7, *b"inte")]);
    let again = model_ready_routines(
        &mut init_roots,
        vec![(7, INIT)],
        |_| Some(first),
        settled,
        |root| stepped.push(root),
    );
    assert_eq!(
        again,
        vec![(7, INIT)],
        "a later init on the same root is not a build"
    );

    let owed = rebuilt_root_inits(&init_roots, [(7, rebuilt)], |_| false, |_| 0);
    let ready = model_ready_routines(
        &mut init_roots,
        owed,
        |_| Some(rebuilt),
        settled,
        |root| stepped.push(root),
    );
    assert_eq!(ready, vec![(7, INIT), (7, *b"inte")]);
    assert_eq!(stepped, [first, rebuilt], "one step for each build");
}

#[test]
fn a_seated_build_records_its_root_without_init() {
    let first = Entity::from_raw_u32(10).unwrap();
    let rebuilt = Entity::from_raw_u32(11).unwrap();
    let mut init_roots = HashMap::new();
    let ready = model_ready_routines(
        &mut init_roots,
        vec![(7, INIT), (7, INI1)],
        |_| Some(first),
        |_| InitialMotion::Seated,
        |_| {},
    );
    assert_eq!(ready, vec![(7, INI1)]);
    assert_eq!(
        rebuilt_root_inits(&init_roots, [(7, rebuilt)], |_| false, |_| 0),
        vec![(7, INIT)],
        "a later build still owes the step"
    );
}

#[test]
fn engage_and_disengage_start_the_model_battle_routines() {
    use ffxi_proto::decode::animation::{ATTACK, DEATH, HEALING, NONE};
    for from in [NONE, HEALING, DEATH] {
        assert_eq!(
            battle_transition_routine(Some(from), ATTACK),
            Some(*b"ntob"),
            "from {from}"
        );
    }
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
fn the_battle_routines_start_with_the_applied_status() {
    use crate::self_battle_status::ActorStatusGate;
    use ffxi_proto::decode::animation::{ATTACK, DEATH, NONE};
    const FRAME: f32 = 1.0 / 60.0;
    let mut gate = ActorStatusGate::default();
    let mut step = |wire: u8, busy: usize| {
        let before = gate.applied();
        applied_battle_routine(before, Some(gate.step(wire, busy, false, FRAME)))
    };
    assert_eq!(step(NONE, 0), None, "a first observation starts nothing");
    assert_eq!(step(ATTACK, 1), None, "an engage waits for the hold");
    assert_eq!(step(ATTACK, 0), Some((*b"ntob", false)));
    assert_eq!(step(NONE, 1), None, "a disengage waits for the hold");
    assert_eq!(step(NONE, 0), Some((*b"bton", false)));
    assert_eq!(step(ATTACK, 0), Some((*b"ntob", false)));
    assert_eq!(step(NONE, 1), None);
    assert_eq!(
        step(DEATH, 1),
        Some((*b"bton", true)),
        "a death does not wait, and the actor was still engaged"
    );
}

#[test]
fn a_status_that_changes_while_the_model_loads_starts_its_routine_with_the_actor() {
    use crate::self_battle_status::ActorStatusGate;
    use ffxi_proto::decode::animation::{ATTACK, NONE};
    const FRAME: f32 = 1.0 / 60.0;
    let on_build = |first_seen: u8, wire: u8| {
        let carried = ActorStatusGate::first_seen(first_seen);
        let mut gate = ActorStatusGate::default().or_carried(Some(&carried));
        let before = gate.applied();
        applied_battle_routine(before, Some(gate.step(wire, 0, false, FRAME)))
    };
    assert_eq!(on_build(NONE, ATTACK), Some((*b"ntob", false)));
    assert_eq!(on_build(ATTACK, NONE), Some((*b"bton", false)));
    assert_eq!(on_build(ATTACK, ATTACK), None, "first seen engaged");
    let mut built = ActorStatusGate::first_seen(ATTACK);
    built.step(NONE, 1, false, FRAME);
    built.step(NONE, 0, false, FRAME);
    let stale = ActorStatusGate::first_seen(ATTACK);
    assert_eq!(built.or_carried(Some(&stale)).applied(), Some(NONE));
}

#[test]
fn entering_and_leaving_the_settled_state_start_its_routines() {
    use ffxi_proto::decode::animation::{ATTACK, DEATH, HEALING, NONE};
    const SETTLED: u8 = SETTLED_STATE_ANIMATION;
    let enter = Some(*b"ntoe");
    let leave = Some(*b"eton");
    assert_eq!(settled_state_routine(Some(NONE), SETTLED), enter);
    for current in [NONE, 4, 5, 7, HEALING, 0x55] {
        assert_eq!(
            settled_state_routine(Some(SETTLED), current),
            leave,
            "leaves to {current:#x}"
        );
    }
    for current in [ATTACK, DEATH, SETTLED, 8, 0x23, 0x2F] {
        assert_eq!(
            settled_state_routine(Some(SETTLED), current),
            None,
            "{current:#x} has no leave routine"
        );
    }
    assert_eq!(settled_state_routine(Some(ATTACK), SETTLED), None);
    assert_eq!(settled_state_routine(Some(NONE), NONE), None);
    assert_eq!(
        settled_state_routine(None, SETTLED),
        None,
        "a model built in the state only settles"
    );
}

#[test]
fn a_settled_state_routine_ends_the_other_two() {
    use crate::routine_timeline::{end_routines, enqueue_routine, ActiveScheduler};
    let routine = |name: &[u8; 4]| {
        ActiveScheduler::from_scheduler(&ffxi_dat::scheduler::Scheduler {
            name: *name,
            stages: Vec::new(),
        })
    };
    let running_after = |started: [u8; 4]| {
        let mut world = World::new();
        let actor = world.spawn_empty().id();
        let mut commands = world.commands();
        for name in [b"init", b"inte", b"ntoe", b"eton"] {
            if *name != started {
                enqueue_routine(&mut commands, actor, routine(name));
            }
        }
        end_routines(&mut commands, actor, routines_ended_by(&started));
        enqueue_routine(&mut commands, actor, routine(&started));
        world.flush();
        world
            .get::<crate::routine_timeline::ActiveSchedulers>(actor)
            .expect("queued routines")
            .routine_names()
            .collect::<Vec<_>>()
    };
    assert_eq!(running_after(*b"ntoe"), [*b"init", *b"ntoe"]);
    assert_eq!(running_after(*b"eton"), [*b"init", *b"eton"]);
    assert!(routines_ended_by(b"init").is_empty());
}

// Chest model 322 names `op0?` and `op1?` in `ntoe` and `clo?` in `eton`.
#[test]
fn the_settled_state_routines_keep_their_motion_stages() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let loaded = load_npc(&root, crate::look_resolver::npc_dat_id(322)).expect("model 322");
    let routines = loaded.all_routines();
    let lookup = crate::routine_timeline::RoutineLookup::new().with_actor(&routines);
    for routine in [ENTER_SETTLED_STATE_ROUTINE, LEAVE_SETTLED_STATE_ROUTINE] {
        assert!(model_routine_timeline(&lookup, &routine, false)
            .expect("the model ships the routine")
            .stages
            .iter()
            .any(|t| t.stage.kind == ffxi_dat::scheduler::StageKind::Motion));
    }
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
