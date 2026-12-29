//! Model routines that start a condition routine with opcode 0x57
//! (docs/model-routine-condition-observations.json).

use super::*;
use kuluu_render_gfx::action_assets::parse_action_bytes_reporting;

const NO_HISTORY: ModelRoutineContext = ModelRoutineContext {
    displayed_mode: 0,
    previous_mode: None,
    act_index: None,
    trust: false,
};

fn decide(routine: &mut ActiveScheduler, context: ModelRoutineContext) {
    let last = routine.stages.last().map_or(0, |stage| stage.frame);
    routine.branches.decide_with(last, |test| {
        context.field(test.field).map(|value| test.matches(value))
    });
}

fn admitted(routine: &ActiveScheduler) -> Vec<(StageKind, [u8; 4])> {
    routine
        .stages
        .iter()
        .enumerate()
        .filter(|(index, _)| routine.branches.stage_admitted(*index) == Some(true))
        .filter(|(_, stage)| {
            !matches!(
                stage.stage.kind,
                StageKind::StartRoutineMarker | StageKind::Unknown
            )
        })
        .map(|(_, stage)| (stage.stage.kind, stage.stage.id))
        .collect()
}

fn run_init(lookup: &RoutineLookup, context: ModelRoutineContext) -> Vec<(StageKind, [u8; 4])> {
    let mut routine = ActiveScheduler::from_routine(lookup, b"init").expect("init flattens");
    decide(&mut routine, context);
    assert!(!routine.branches.pending(), "every branch is decided");
    admitted(&routine)
}

// One scheduler chunk body in the DAT layout: a zeroed header, then stage records of
// [opcode, length in dwords, 0, 0], [delay u16, duration u16], payload dwords.
struct RoutineBytes(Vec<u8>);

impl RoutineBytes {
    fn new() -> Self {
        Self(vec![0; ffxi_dat::scheduler::SCHEDULER_HEADER_LEN])
    }

    fn record(mut self, opcode: u8, delay: u16, payload: &[u32]) -> Self {
        self.0
            .extend_from_slice(&[opcode, 2 + payload.len() as u8, 0, 0]);
        self.0.extend_from_slice(&delay.to_le_bytes());
        self.0.extend_from_slice(&0u16.to_le_bytes());
        for word in payload {
            self.0.extend_from_slice(&word.to_le_bytes());
        }
        self
    }

    fn named(self, opcode: u8, name: &[u8; 4]) -> Self {
        self.record(opcode, 0, &[u32::from_le_bytes(*name), 0])
    }

    // `field == value` as three expression tokens, then the if and its body opener.
    fn if_equal(self, field: u32, value: u32) -> Self {
        self.if_compare(field, value, EQUAL_OP)
    }

    // `field <op> value` as three expression tokens, then the if and its body opener.
    fn if_compare(self, field: u32, value: u32, op: u32) -> Self {
        self.record(CONTROL_FLOW_CONDITION_OP, 0, &[CF_FIELD_SELECTOR_OP, field])
            .record(CONTROL_FLOW_CONDITION_OP, 0, &[CF_COMPARE_VALUE_OP, value])
            .record(CONTROL_FLOW_CONDITION_OP, 0, &[op])
            .record(0x64, 0, &[])
            .record(0x69, 0, &[])
    }

    fn close(self) -> Self {
        self.record(0x6a, 0, &[])
    }

    fn else_open(self) -> Self {
        self.record(0x67, 0, &[]).record(0x69, 0, &[])
    }

    fn parse(self, name: &[u8; 4]) -> Scheduler {
        Scheduler::parse(*name, &self.record(0x00, 0, &[]).0).expect("routine parses")
    }
}

const CONTROL_FLOW_CONDITION_OP: u8 = 0x6b;
const CF_FIELD_SELECTOR_OP: u32 = ffxi_dat::scheduler::CF_FIELD_SELECTOR_OP;
const CF_COMPARE_VALUE_OP: u32 = ffxi_dat::scheduler::CF_COMPARE_VALUE_OP;
const EQUAL_OP: u32 = 0x0c;

// The installed 2510 `mse0` shape: if mode == 1 start the effect, elif previous mode == 1
// stop it, else stop it through a wrapper.
fn mse_routines(call_opcode: u8) -> Vec<Scheduler> {
    vec![
        RoutineBytes::new()
            .record(0x01, 1, &[])
            .named(call_opcode, b"mse0")
            .parse(b"init"),
        RoutineBytes::new()
            .record(0x69, 0, &[])
            .if_equal(MODEL_FIELD_MODE, 1)
            .named(0x57, b"ids1")
            .close()
            .else_open()
            .if_equal(MODEL_FIELD_PREVIOUS_MODE, 1)
            .named(0x57, b"stp0")
            .close()
            .else_open()
            .named(0x57, b"ids0")
            .close()
            .close()
            .close()
            .parse(b"mse0"),
        RoutineBytes::new().named(0x57, b"eff0").parse(b"ids1"),
        RoutineBytes::new().named(0x57, b"stp0").parse(b"ids0"),
        RoutineBytes::new().named(0x02, b"sn01").parse(b"eff0"),
        RoutineBytes::new().named(0x2d, b"sn01").parse(b"stp0"),
    ]
}

#[test]
fn a_started_condition_routine_selects_one_branch_from_the_caster_mode() {
    let schedulers = mse_routines(0x57);
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let start = (StageKind::Particle, *b"sn01");
    let stop = (StageKind::StopParticle, *b"sn01");

    assert_eq!(run_init(&lookup, NO_HISTORY), vec![stop], "else branch");
    let mode = |displayed_mode, previous_mode| ModelRoutineContext {
        displayed_mode,
        previous_mode,
        act_index: None,
        trust: false,
    };
    assert_eq!(run_init(&lookup, mode(1, None)), vec![start]);
    assert_eq!(
        run_init(&lookup, mode(5, None)),
        vec![start],
        "mode masks to 0..3"
    );
    assert_eq!(run_init(&lookup, mode(0, Some(1))), vec![stop], "elif");
    assert_eq!(run_init(&lookup, mode(2, Some(1))), vec![stop]);
}

#[test]
fn a_started_condition_routine_waits_for_its_call_frame() {
    let schedulers = mse_routines(0x57);
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let mut routine = ActiveScheduler::from_routine(&lookup, b"init").expect("init flattens");
    routine.branches.decide_with(0, |test| {
        NO_HISTORY
            .field(test.field)
            .map(|value| test.matches(value))
    });
    assert!(
        admitted(&routine).is_empty(),
        "nothing decided before frame 1"
    );
    decide(&mut routine, NO_HISTORY);
    assert_eq!(
        admitted(&routine),
        vec![(StageKind::StopParticle, *b"sn01")]
    );
}

// A plain call (0x03) into a switch on caster fields alone is decided like a started one: the
// global `nerm` ready sparks reach their `nrm0` switch this way. A switch on per-hit fields keeps
// the marker that damage dispatch consumes.
#[test]
fn a_plain_call_into_a_caster_field_switch_is_decided_from_the_caster() {
    let schedulers = mse_routines(0x03);
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let routine = ActiveScheduler::from_routine(&lookup, b"init").expect("init flattens");
    assert!(!routine
        .stages
        .iter()
        .any(|stage| stage.stage.kind == StageKind::SubRoutine && stage.stage.id == *b"mse0"));
    let mut routine = routine;
    decide(&mut routine, NO_HISTORY);
    assert_eq!(
        admitted(&routine),
        vec![(StageKind::StopParticle, *b"sn01")]
    );
}

fn installed_model_routines(model: u16) -> Option<Vec<Scheduler>> {
    let root = ffxi_dat::archive::open_test_install()?;
    let file = crate::look_resolver::npc_dat_id(model);
    let location = root.resolve(file).expect("model DAT resolves");
    let bytes = std::fs::read(location.path_under(&root)).expect("model DAT bytes");
    let (schedulers, _assets, _report, _cameras) = parse_action_bytes_reporting(&bytes);
    Some(schedulers)
}

fn ids(stages: &[(StageKind, [u8; 4])], kind: StageKind) -> Vec<[u8; 4]> {
    let mut out: Vec<_> = stages
        .iter()
        .filter(|(k, _)| *k == kind)
        .map(|(_, id)| *id)
        .collect();
    out.sort();
    out
}

// Fresh spawn: mode 0 and no history select `else -> ids0 -> stp0`, which ends `eff0` and
// stops both of its generators.
#[test]
fn installed_2510_init_takes_the_reference_stop_branch() {
    let Some(schedulers) = installed_model_routines(2510) else {
        return;
    };
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let stages = run_init(&lookup, NO_HISTORY);
    assert_eq!(ids(&stages, StageKind::StopRoutine), vec![*b"eff0"]);
    assert_eq!(
        ids(&stages, StageKind::StopParticle),
        vec![*b"ctb1", *b"sn01"]
    );
    assert!(ids(&stages, StageKind::Particle).is_empty(), "{stages:?}");

    let started = run_init(
        &lookup,
        ModelRoutineContext {
            displayed_mode: 1,
            previous_mode: None,
            act_index: None,
            trust: false,
        },
    );
    assert_eq!(ids(&started, StageKind::Particle), vec![*b"ctb1", *b"sn01"]);
    assert!(ids(&started, StageKind::StopParticle).is_empty());
}

// Fresh spawn: every mode test fails, so the final else dampens all of the auto-run generators.
#[test]
fn installed_2620_init_takes_the_reference_dampen_branch() {
    let Some(schedulers) = installed_model_routines(2620) else {
        return;
    };
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let stages = run_init(&lookup, NO_HISTORY);
    let dampened = ids(&stages, StageKind::ParticleDampen);
    for generator in [b"wi01", b"wi02", b"ppw1", b"tp00", b"ppt1", b"thu1"] {
        assert!(dampened.contains(generator), "{stages:?}");
    }
    assert!(ids(&stages, StageKind::Particle).is_empty(), "{stages:?}");
    assert!(
        ids(&stages, StageKind::StopParticle).is_empty(),
        "{stages:?}"
    );

    // A previous mode of 2 selects `etof`, which stops only the thunder set.
    let thunder_off = run_init(
        &lookup,
        ModelRoutineContext {
            displayed_mode: 0,
            previous_mode: Some(2),
            act_index: None,
            trust: false,
        },
    );
    assert_eq!(
        ids(&thunder_off, StageKind::StopParticle),
        vec![*b"ppt1", *b"thu1", *b"tp00"]
    );
}

#[test]
fn ready_spark_field_reads_one_only_for_dynamic_entities() {
    let at = |act_index| ModelRoutineContext {
        act_index,
        ..NO_HISTORY
    };
    let field = MODEL_FIELD_READY_SPARKS_SUPPRESSED;
    assert_eq!(at(Some(0x0E5)).field(field), Some(0), "a zone monster");
    assert_eq!(at(Some(0x6FF)).field(field), Some(0));
    assert_eq!(at(Some(0x700)).field(field), Some(1), "a pet or trust");
    assert_eq!(at(None).field(field), None);
}

// Indrik (Monoceros). Fresh spawn takes the final else, `ids0`, which stops the idle smoke and
// the aura set that start with the model. Mode 3 takes `ids3`, which keeps the aura.
#[test]
fn installed_2227_init_stops_the_model_load_aura() {
    let Some(schedulers) = installed_model_routines(2227) else {
        return;
    };
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let stages = run_init(&lookup, NO_HISTORY);
    let stopped = ids(&stages, StageKind::StopParticle);
    for generator in [b"aur0", b"caf0", b"dis0", b"kak0", b"smk0"] {
        assert!(stopped.contains(generator), "{stages:?}");
    }
    assert!(ids(&stages, StageKind::Particle).is_empty(), "{stages:?}");

    let aura_mode = run_init(
        &lookup,
        ModelRoutineContext {
            displayed_mode: 3,
            previous_mode: None,
            act_index: None,
            trust: false,
        },
    );
    let stopped = ids(&aura_mode, StageKind::StopParticle);
    for generator in [b"aur0", b"caf0", b"dis0"] {
        assert!(!stopped.contains(generator), "{aura_mode:?}");
    }
    assert!(stopped.contains(b"kak0"), "{aura_mode:?}");
}

// The Yahse campfire. Mode 0 starts its fire; mode 1 takes `ids1`, whose stop leaves `kag0` alive.
#[test]
fn installed_2411_init_lights_the_fire_in_mode_zero_and_stops_it_in_mode_one() {
    let Some(schedulers) = installed_model_routines(2411) else {
        return;
    };
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let fire = [b"caf0", b"hon0", b"kk00", b"kk01", b"kk02", b"lt00"];
    let lit = run_init(&lookup, NO_HISTORY);
    let started = ids(&lit, StageKind::Particle);
    for generator in fire {
        assert!(started.contains(generator), "{lit:?}");
    }
    assert!(started.contains(b"kag0"), "{lit:?}");
    assert!(ids(&lit, StageKind::StopParticle).is_empty(), "{lit:?}");

    let out = run_init(
        &lookup,
        ModelRoutineContext {
            displayed_mode: 1,
            ..NO_HISTORY
        },
    );
    let stopped = ids(&out, StageKind::StopParticle);
    for generator in fire {
        assert!(stopped.contains(generator), "{out:?}");
    }
    assert!(!stopped.contains(b"kag0"), "{out:?}");
    assert!(ids(&out, StageKind::Particle).is_empty(), "{out:?}");
}

#[test]
fn the_actors_previous_applied_mode_reaches_the_routine_context() {
    let mut actor = crate::ffxi_actor_render::render_actor_stub(1);
    let context = ModelRoutineContext::of_actor(&actor);
    assert_eq!(context.field(MODEL_FIELD_PREVIOUS_MODE), Some(8));
    actor.inputs.special.sub = 6;
    actor.inputs.special.previous_mode = Some(5);
    let context = ModelRoutineContext::of_actor(&actor);
    assert_eq!(context.field(MODEL_FIELD_MODE), Some(2));
    assert_eq!(context.field(MODEL_FIELD_PREVIOUS_MODE), Some(1));
}

/// The 0xA3 slot-hide state the fresh-spawn `init` routine of an installed model folds to.
fn spawn_slot_hides(model: u16) -> Option<[Option<bool>; VISIBILITY_SLOTS]> {
    let schedulers = installed_model_routines(model)?;
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let mut routine = ActiveScheduler::from_routine(&lookup, b"init").expect("init flattens");
    decide(&mut routine, NO_HISTORY);
    assert!(!routine.branches.pending(), "every branch is decided");
    let mut state = [None; VISIBILITY_SLOTS];
    routine.fold_slot_hide_state_at(u32::MAX, &mut state);
    Some(state)
}

// Fresh spawn runs init -> mse0 -> ids0, which hides slots 3 and 4: all ten meshes of the model.
#[test]
fn installed_2058_spawns_with_slots_3_and_4_hidden() {
    let Some(state) = spawn_slot_hides(2058) else {
        return;
    };
    assert_eq!((state[3], state[4]), (Some(true), Some(true)), "{state:?}");
}

// Model 1154 hides wep3, its only mesh, through a permanent 0x75 stage of its init, not 0xA3.
#[test]
fn installed_1154_spawns_with_slot_3_hidden() {
    let Some(schedulers) = installed_model_routines(1154) else {
        return;
    };
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let mut routine = ActiveScheduler::from_routine(&lookup, b"init").expect("init flattens");
    decide(&mut routine, NO_HISTORY);
    let mut state = [None; VISIBILITY_SLOTS];
    routine.fold_visibility_state_at(u32::MAX, false, 1.0, &mut state);
    assert_eq!(state[3], Some(true), "{state:?}");
}

// The installed `dada` -> `dam0` shape: a 0x03 call into a switch on hit field 0x28 that sends
// a hit (0) to `damg` on the target and a miss (1) to `sway`.
fn hit_switch_routines() -> Vec<Scheduler> {
    vec![
        RoutineBytes::new().named(0x03, b"dam0").parse(b"dada"),
        RoutineBytes::new()
            .record(0x69, 0, &[])
            .if_equal(HIT_RESOLUTION_FIELD, 0)
            .named(0x09, b"damg")
            .close()
            .else_open()
            .if_equal(HIT_RESOLUTION_FIELD, 1)
            .named(0x09, b"sway")
            .close()
            .close()
            .close()
            .parse(b"dam0"),
    ]
}

const HIT_RESOLUTION_FIELD: u32 = 0x28;

fn decide_with_reader(routine: &mut ActiveScheduler) {
    let reader = routine.condition_reader();
    let last = routine.stages.last().map_or(0, |stage| stage.frame);
    routine.branches.decide_with(last, |test| {
        reader
            .condition_field(NO_HISTORY, test.field)
            .map(|value| test.matches(value))
    });
}

#[test]
fn a_routine_without_an_action_request_reads_hit_fields_as_zero() {
    let schedulers = hit_switch_routines();
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let mut server =
        ActiveScheduler::without_action_request(&lookup, b"dada").expect("dada flattens");
    decide_with_reader(&mut server);
    assert!(!server.branches.pending(), "every branch is decided");
    assert_eq!(
        admitted(&server),
        vec![(StageKind::SubRoutineOnTarget, *b"damg")],
        "the hit arm runs"
    );

    // Under an action request the switch waits for the hit result, so the call stays a marker
    // and no arm runs from this timeline.
    let mut requested = ActiveScheduler::from_routine(&lookup, b"dada").expect("dada flattens");
    decide_with_reader(&mut requested);
    assert_eq!(
        admitted(&requested),
        vec![(StageKind::SubRoutine, *b"dam0")]
    );
}

#[test]
fn a_missing_action_request_leaves_the_caster_fields_to_the_caster() {
    let server = ConditionReader {
        no_action_request: true,
        ..Default::default()
    };
    assert_eq!(
        server.condition_field(NO_HISTORY, HIT_RESOLUTION_FIELD),
        Some(0)
    );
    assert_eq!(
        server.condition_field(NO_HISTORY, MODEL_FIELD_PREVIOUS_MODE),
        Some(MODEL_NO_PREVIOUS_MODE)
    );
    assert_eq!(
        ConditionReader::default().condition_field(NO_HISTORY, HIT_RESOLUTION_FIELD),
        None
    );
}

// The COR roll effect DAT shape (ROM/164/55.DAT `main`): a 0x03 call into a card switch on the
// action result info (0x2B) and one into a roll-total switch on the result value (0x2D).
fn action_result_switch_routines() -> Vec<Scheduler> {
    vec![
        RoutineBytes::new()
            .named(0x03, b"pip0")
            .named(0x03, b"sum0")
            .parse(b"main"),
        RoutineBytes::new()
            .record(0x69, 0, &[])
            .if_equal(ACTION_FIELD_INFO, 1)
            .named(0x02, b"xc01")
            .close()
            .else_open()
            .if_equal(ACTION_FIELD_INFO, 2)
            .named(0x02, b"xc02")
            .close()
            .else_open()
            .named(0x02, b"xc0z")
            .close()
            .close()
            .close()
            .parse(b"pip0"),
        RoutineBytes::new()
            .record(0x69, 0, &[])
            .if_equal(ACTION_FIELD_PARAM, 3)
            .named(0x02, b"yc03")
            .close()
            .else_open()
            .if_equal(ACTION_FIELD_PARAM, 12)
            .named(0x02, b"yc12")
            .close()
            .else_open()
            .named(0x02, b"yc0z")
            .close()
            .close()
            .close()
            .parse(b"sum0"),
    ]
}

#[test]
fn an_action_result_switch_inlines_and_decides_from_the_result_fields() {
    let schedulers = action_result_switch_routines();
    let lookup = RoutineLookup::new().with_dat(&schedulers);

    // Without action result fields the switches stay markers, as for any other action routine.
    let mut plain = ActiveScheduler::from_routine(&lookup, b"main").expect("main flattens");
    decide_with_reader(&mut plain);
    let markers = admitted(&plain);
    assert!(
        markers.contains(&(StageKind::SubRoutine, *b"pip0")),
        "{markers:?}"
    );
    assert!(
        markers.contains(&(StageKind::SubRoutine, *b"sum0")),
        "{markers:?}"
    );

    let fields = ActionResultFields {
        info: Some(2),
        param: Some(12),
        resolution: None,
        hit_distortion: None,
        ..Default::default()
    };
    let mut routine =
        ActiveScheduler::from_action_routine(&lookup, b"main", fields).expect("main flattens");
    decide_with_reader(&mut routine);
    assert!(!routine.branches.pending(), "every branch is decided");
    assert_eq!(
        admitted(&routine),
        vec![
            (StageKind::Particle, *b"xc02"),
            (StageKind::Particle, *b"yc12")
        ]
    );
}

#[test]
fn a_missing_result_field_keeps_its_switch_as_a_marker() {
    let schedulers = action_result_switch_routines();
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let fields = ActionResultFields {
        info: Some(2),
        param: None,
        resolution: None,
        hit_distortion: None,
        ..Default::default()
    };
    let mut routine =
        ActiveScheduler::from_action_routine(&lookup, b"main", fields).expect("main flattens");
    decide_with_reader(&mut routine);
    let stages = admitted(&routine);
    assert!(
        stages.contains(&(StageKind::Particle, *b"xc02")),
        "{stages:?}"
    );
    assert!(
        stages.contains(&(StageKind::SubRoutine, *b"sum0")),
        "{stages:?}"
    );
    assert!(
        !stages.contains(&(StageKind::SubRoutine, *b"pip0")),
        "{stages:?}"
    );
}

// ROM mob skill DATs' `dami`: the unidentified 0x33 counter block, then the resolution switch
// that calls the hit burst `tgt0`.
fn damage_switch_routines() -> Vec<Scheduler> {
    vec![
        RoutineBytes::new().named(0x03, b"dami").parse(b"main"),
        RoutineBytes::new()
            .record(0x69, 0, &[])
            .if_equal(ACTION_FIELD_UNIDENTIFIED, 63)
            .named(0x09, b"cnt0")
            .close()
            .else_open()
            .if_equal(ACTION_FIELD_RESOLUTION, 0)
            .named(0x03, b"tgt0")
            .close()
            .else_open()
            .named(0x09, b"sway")
            .close()
            .close()
            .close()
            .parse(b"dami"),
        RoutineBytes::new().named(0x02, b"pp00").parse(b"tgt0"),
    ]
}

#[test]
fn a_hit_result_runs_the_damage_switchs_burst_and_a_miss_runs_its_reaction() {
    let schedulers = damage_switch_routines();
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    for (resolution, expected) in [
        (0, (StageKind::Particle, *b"pp00")),
        (1, (StageKind::SubRoutineOnTarget, *b"sway")),
    ] {
        let fields = ActionResultFields {
            info: Some(0),
            param: Some(30),
            resolution: Some(resolution),
            hit_distortion: None,
            ..Default::default()
        };
        let mut routine =
            ActiveScheduler::from_action_routine(&lookup, b"main", fields).expect("main flattens");
        decide_with_reader(&mut routine);
        assert!(!routine.branches.pending(), "every branch is decided");
        assert_eq!(
            admitted(&routine),
            vec![expected],
            "resolution {resolution}"
        );
    }
}

#[test]
fn an_action_routine_reads_its_result_info_and_value() {
    let reader = ConditionReader {
        action_result: ActionResultFields {
            info: Some(5),
            param: Some(11),
            resolution: None,
            hit_distortion: None,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(
        reader.condition_field(NO_HISTORY, ACTION_FIELD_INFO),
        Some(5)
    );
    assert_eq!(
        reader.condition_field(NO_HISTORY, ACTION_FIELD_PARAM),
        Some(11)
    );
    assert_eq!(
        reader.condition_field(NO_HISTORY, HIT_RESOLUTION_FIELD),
        None
    );
    assert_eq!(
        reader.condition_field(NO_HISTORY, MODEL_FIELD_PREVIOUS_MODE),
        Some(MODEL_NO_PREVIOUS_MODE)
    );
}

fn installed_action_routines(file_id: u32) -> Option<Vec<Scheduler>> {
    let root = ffxi_dat::archive::open_test_install()?;
    let location = root.resolve(file_id).ok()?;
    let bytes = std::fs::read(location.path_under(&root)).ok()?;
    let (schedulers, _assets, _report, _cameras) = parse_action_bytes_reporting(&bytes);
    Some(schedulers)
}

// DAT 50494, the Big Horn skill of the buta family: `dami` picks `tgt0`'s starburst on a hit.
#[test]
fn installed_big_horn_spawns_its_hit_burst_on_a_hit() {
    let Some(schedulers) = installed_action_routines(50494) else {
        return;
    };
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let mut routine = ActiveScheduler::from_action_routine(
        &lookup,
        b"main",
        ActionResultFields {
            info: Some(0),
            param: Some(30),
            resolution: Some(0),
            hit_distortion: None,
            ..Default::default()
        },
    )
    .expect("main flattens");
    decide_with_reader(&mut routine);
    let particles = ids(&admitted(&routine), StageKind::Particle);
    for generator in [
        b"pp00", b"ht00", b"ut00", b"sl00", b"sl01", b"ch00", b"rn00",
    ] {
        assert!(particles.contains(generator), "{particles:?}");
    }
}

// ROM/164/55.DAT Ninja Roll: `main` calls `pip0` (cards, chosen by result info 1..6), `sum0`
// (numeral, aura and sound, chosen by result value 1..12) and `exe0` (bust and eleven extras).
#[test]
fn installed_ninja_roll_spawns_the_card_and_roll_total_effects() {
    let Some(schedulers) = installed_action_routines(4522) else {
        return;
    };
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let mut routine = ActiveScheduler::from_action_routine(
        &lookup,
        b"main",
        ActionResultFields {
            info: Some(3),
            param: Some(5),
            resolution: None,
            hit_distortion: None,
            ..Default::default()
        },
    )
    .expect("main flattens");
    decide_with_reader(&mut routine);
    assert!(!routine.branches.pending(), "every branch is decided");
    let stages = admitted(&routine);
    assert!(
        !stages
            .iter()
            .any(|(kind, _)| matches!(kind, StageKind::SubRoutine | StageKind::BlockingSubRoutine)),
        "no switch stays a marker: {stages:?}"
    );
    let particles = ids(&stages, StageKind::Particle);
    for generator in [
        b"w003", b"cgp2", b"cgp3", b"c300", b"j030", b"cpp0", // xc03, the three-card hand
        b"cgp0", b"csh0", b"pj05", b"pj55", b"cgp1", b"csh1", // yc05, the roll-5 aura
        // exe0 takes sub0 while the total is at most 10: d_13/trg0, the body aura.
        b"kp00", b"sh01", b"gp00", b"ur00", b"sh00", b"ak00", b"g001", b"ob00",
    ] {
        assert!(
            particles.contains(generator),
            "missing {}: {particles:?}",
            String::from_utf8_lossy(generator)
        );
    }
    assert!(!particles.contains(b"w002"), "{particles:?}");
    assert!(!particles.contains(b"pj06"), "{particles:?}");
}

// FFXiMain.dll 30261102_0 condition handler VA 0x1005D200: 0x0B..0x10 are !=, ==, >=, <=, > and <.
#[test]
fn comparison_operators_pick_their_branch() {
    let cases: [(u32, fn(u32, u32) -> bool); 6] = [
        (0x0b, |a, b| a != b),
        (0x0c, |a, b| a == b),
        (0x0d, |a, b| a >= b),
        (0x0e, |a, b| a <= b),
        (0x0f, |a, b| a > b),
        (0x10, |a, b| a < b),
    ];
    for (op, expected) in cases {
        let schedulers = vec![RoutineBytes::new()
            .record(0x69, 0, &[])
            .if_compare(MODEL_FIELD_MODE, 2, op)
            .named(0x02, b"sn01")
            .close()
            .else_open()
            .named(0x02, b"sn02")
            .close()
            .close()
            .close()
            .parse(b"init")];
        let lookup = RoutineLookup::new().with_dat(&schedulers);
        for mode in 0u32..4 {
            let context = ModelRoutineContext {
                displayed_mode: mode as u8,
                ..NO_HISTORY
            };
            let stages = run_init(&lookup, context);
            let want = if expected(mode, 2) { b"sn01" } else { b"sn02" };
            assert_eq!(
                stages,
                vec![(StageKind::Particle, *want)],
                "op {op:#x} mode {mode}"
            );
        }
    }
}

// `main` of these skill DATs only calls `fai0`, which plays `ft10` for a trust and `ft00` for any
// other caster. File 60905 is Dancer's Fury, file 50683 Amatsu: Tsukikage.
#[test]
fn installed_skill_main_plays_one_side_of_its_trust_branch() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    for file_id in [60905, 50683] {
        let location = root.resolve(file_id).expect("skill DAT location");
        let bytes = std::fs::read(location.path_under(&root)).expect("skill DAT");
        let (schedulers, _assets, _report, _cameras) = parse_action_bytes_reporting(&bytes);
        let lookup = RoutineLookup::new().with_dat(&schedulers);
        let played = |trust| {
            let mut routine = ActiveScheduler::from_action_routine(
                &lookup,
                b"main",
                ActionResultFields::default(),
            )
            .expect("main flattens");
            decide(
                &mut routine,
                ModelRoutineContext {
                    trust,
                    ..NO_HISTORY
                },
            );
            assert!(!routine.branches.pending(), "file {file_id}");
            admitted(&routine)
        };
        let side = |name: &[u8; 4]| {
            let mut routine =
                ActiveScheduler::from_action_routine(&lookup, name, ActionResultFields::default())
                    .expect("side flattens");
            decide(&mut routine, NO_HISTORY);
            admitted(&routine)
        };
        let mob = played(false);
        assert!(
            !ids(&mob, StageKind::Motion).is_empty(),
            "file {file_id}: {mob:?}"
        );
        assert!(
            !ids(&mob, StageKind::Particle).is_empty(),
            "file {file_id}: {mob:?}"
        );
        assert_eq!(mob, side(b"ft00"), "file {file_id}");
        assert_eq!(played(true), side(b"ft10"), "file {file_id}");
    }
}
