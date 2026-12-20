//! Model routines that start a condition routine with opcode 0x57
//! (docs/model-routine-condition-observations.json).

use super::*;
use kuluu_render_gfx::action_assets::parse_action_bytes_reporting;

const NO_HISTORY: ModelRoutineContext = ModelRoutineContext {
    displayed_mode: 0,
    previous_mode: None,
    act_index: None,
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
        self.record(CONTROL_FLOW_CONDITION_OP, 0, &[CF_FIELD_SELECTOR_OP, field])
            .record(CONTROL_FLOW_CONDITION_OP, 0, &[CF_COMPARE_VALUE_OP, value])
            .record(CONTROL_FLOW_CONDITION_OP, 0, &[EQUAL_OP])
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
        },
    );
    let stopped = ids(&aura_mode, StageKind::StopParticle);
    for generator in [b"aur0", b"caf0", b"dis0"] {
        assert!(!stopped.contains(generator), "{aura_mode:?}");
    }
    assert!(stopped.contains(b"kak0"), "{aura_mode:?}");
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
