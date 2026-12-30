//! The effect routines of a ranged aim and shot.

use super::caster_link_tests::{end, record, scheduler};
use super::server_routine::dispatch_equipment_motion_stages;
use super::*;
use ffxi_dat::scheduler::{EQUIPMENT_CHARGE_OPCODE, EQUIPMENT_RELEASE_OPCODE};
use ffxi_proto::melee::{
    CATEGORY_RANGED_FINISH, CATEGORY_RANGED_START, RANGED_INTERRUPT_ANIMATION,
};
use kuluu_render_core::snapshot::EventLog;

const SHOOTER: u32 = 1;
const TARGET: u32 = 2;
const MISS: u8 = 1;
/// The equipment-motion mode that takes the ranged Info byte as it is. With no ranged model the
/// byte is 0, so the stages name `lc00` and `ls00`.
const RANGED_MODE: [u8; 4] = [0; 4];

fn ranged_routines() -> HashMap<ffxi_dat::datid::DatId, Scheduler> {
    let equipment = |name, opcode| {
        scheduler(
            name,
            vec![record(StageKind::Unknown, opcode, RANGED_MODE, 0), end()],
        )
    };
    let burst = |name, generator| {
        scheduler(
            name,
            vec![record(StageKind::Particle, 0x02, generator, 0), end()],
        )
    };
    [
        equipment(*b"calg", EQUIPMENT_CHARGE_OPCODE),
        equipment(*b"shlg", EQUIPMENT_RELEASE_OPCODE),
        burst(*b"lc00", *b"aim0"),
        burst(*b"ls00", *b"sho0"),
    ]
    .into_iter()
    .map(|s| (ffxi_dat::datid::DatId::from_name(&s.name), s))
    .collect()
}

struct Range {
    app: App,
    shooter: Entity,
    target: Entity,
}

impl Range {
    fn new() -> Self {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<crate::particle_sim::ParticleSimulator>()
            .add_message::<SchedulerStageEvent>()
            .add_systems(
                Update,
                (
                    ranged::dispatch_ranged_action_started,
                    dispatch_equipment_motion_stages,
                )
                    .chain(),
            );
        let shooter = app.world_mut().spawn_empty().id();
        let target = app.world_mut().spawn_empty().id();
        app.world_mut().spawn((
            ChildOf(shooter),
            kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test(
                SHOOTER,
                ranged_routines(),
            ),
        ));
        let mut tracked = app
            .world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>();
        tracked.by_id.insert(SHOOTER, shooter);
        tracked.by_id.insert(TARGET, target);
        Self {
            app,
            shooter,
            target,
        }
    }

    fn receive(&mut self, action_kind: u8, fourcc: [u8; 4], animation: Option<u16>) {
        self.app.world_mut().resource_mut::<EventLog>().push(
            kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id: SHOOTER,
                action_id: u32::from_le_bytes(fourcc),
                action_kind,
                target_id: Some(TARGET),
                result: None,
                animation,
                outcome: None,
                first_value: None,
                first_resolution: Some(MISS),
            },
        );
        self.app.update();
    }

    fn running(&self) -> Option<&ActiveSchedulers> {
        self.app.world().get::<ActiveSchedulers>(self.shooter)
    }

    fn routine(&self, name: &[u8; 4]) -> Option<&ActiveScheduler> {
        self.running()?.routines.iter().find(|r| &r.name == name)
    }

    /// Fires the equipment-motion stage of the running routine `name`.
    fn fire_equipment_stage(&mut self, name: &[u8; 4]) {
        let routine = self.routine(name).expect("the routine runs");
        let event = SchedulerStageEvent {
            identity: kuluu_render_actors::routine_timeline::RoutineStageIdentity {
                routine_instance: routine.instance,
                stage_slot: 0,
            },
            actor: self.shooter,
            target: Some(self.target),
            stage: routine.stages[0],
            scheduler: *name,
        };
        self.app.world_mut().write_message(event);
        self.app.update();
    }
}

/// The shot's routine reads the packet's result, and so does the `ls??` routine it names: the
/// `daml` switch behind `ldad` chooses the target's reaction by it.
#[test]
fn a_ranged_finish_runs_shlg_and_its_release_routine_with_the_action_result() {
    let mut range = Range::new();
    range.receive(CATEGORY_RANGED_FINISH, *b"shlg", None);
    range.fire_equipment_stage(b"shlg");

    let running = range.running().expect("routines run");
    for name in [b"shlg", b"ls00"] {
        let routine = range.routine(name).expect("the routine runs");
        assert!(running.routine_motion_suppressed(routine.instance));
        assert_eq!(
            running.routine_action_result(routine.instance).resolution,
            Some(u32::from(MISS))
        );
    }
    let release = range.routine(b"ls00").expect("the release routine runs");
    assert!(release
        .stages
        .iter()
        .any(|t| t.stage.kind == StageKind::Particle));
}

#[test]
fn an_interrupted_aim_drops_the_start_routine_and_its_charge() {
    let mut range = Range::new();
    range.receive(CATEGORY_RANGED_START, *b"calg", None);
    range.fire_equipment_stage(b"calg");
    assert!(range.routine(b"lc00").is_some());

    range.receive(
        CATEGORY_RANGED_START,
        *b"splg",
        Some(RANGED_INTERRUPT_ANIMATION),
    );

    for name in [b"calg", b"lc00"] {
        assert!(range.routine(name).is_none());
    }
}

/// A player's id has a zero high byte; a monster's does not.
const MONSTER_SHOOTER: u32 = 0x0100_0001;
const HIT: u8 = 0;
const FIRE_DAMAGE: u8 = 1;
const EQUAL: u32 = 0x0c;
const GREATER: u32 = 0x0f;
const MASK: u32 = 0x11;
/// The wait of the release routine before `ldad`.
const FLIGHT_FRAMES: u16 = 30;

fn flow(raw_type: u8, arg: Option<(u32, Option<u32>)>) -> TimedStage {
    let mut stage = record(StageKind::Unknown, raw_type, [0; 4], 0);
    stage.stage.control_flow =
        arg.map(|(op, operand)| ffxi_dat::scheduler::ControlFlowArg { op, operand });
    stage
}

/// One `if field <compare> value` block of the shipped switch grammar. Without a `compare` the
/// test is the field's own truth, as `crtl` reads the attacker kind.
fn when(
    field: u32,
    compare: Option<(u32, u32)>,
    body: Vec<TimedStage>,
    otherwise: Vec<TimedStage>,
) -> Vec<TimedStage> {
    use ffxi_dat::scheduler::{
        CF_COMPARE_VALUE_OP, CF_FIELD_SELECTOR_OP, CONTROL_FLOW_BLOCK_CLOSE,
        CONTROL_FLOW_BLOCK_OPEN, CONTROL_FLOW_BRANCH_FALSE, CONTROL_FLOW_BRANCH_TRUE,
        CONTROL_FLOW_CONDITION,
    };
    let condition = |op, operand| flow(CONTROL_FLOW_CONDITION, Some((op, operand)));
    let mut stages = vec![condition(CF_FIELD_SELECTOR_OP, Some(field))];
    if let Some((terminator, value)) = compare {
        stages.push(condition(CF_COMPARE_VALUE_OP, Some(value)));
        stages.push(condition(terminator, None));
    }
    let block = |inner: Vec<TimedStage>| {
        let mut out = vec![flow(CONTROL_FLOW_BLOCK_OPEN, None)];
        out.extend(inner);
        out.push(flow(CONTROL_FLOW_BLOCK_CLOSE, None));
        out
    };
    stages.push(flow(CONTROL_FLOW_BRANCH_TRUE, None));
    stages.extend(block(body));
    if !otherwise.is_empty() {
        stages.push(flow(CONTROL_FLOW_BRANCH_FALSE, None));
        stages.extend(block(otherwise));
    }
    stages
}

fn switch(name: [u8; 4], cases: Vec<TimedStage>) -> Scheduler {
    use ffxi_dat::scheduler::{CONTROL_FLOW_BLOCK_CLOSE, CONTROL_FLOW_BLOCK_OPEN};
    let mut records = vec![flow(CONTROL_FLOW_BLOCK_OPEN, None)];
    records.extend(cases);
    records.push(flow(CONTROL_FLOW_BLOCK_CLOSE, None));
    records.push(end());
    scheduler(name, records)
}

fn call(name: [u8; 4], delay: u16) -> TimedStage {
    record(StageKind::SubRoutine, 0x03, name, delay)
}

fn particle(name: [u8; 4], generator: [u8; 4]) -> Scheduler {
    scheduler(
        name,
        vec![record(StageKind::Particle, 0x02, generator, 0), end()],
    )
}

fn table(routines: Vec<Scheduler>) -> HashMap<ffxi_dat::datid::DatId, Scheduler> {
    routines
        .into_iter()
        .map(|s| (ffxi_dat::datid::DatId::from_name(&s.name), s))
        .collect()
}

/// The shooter's routines in the shape of `ROM/0/0.DAT` `ldad`, `atpr`, `daml` and `crtl`.
fn shot_routines() -> HashMap<ffxi_dat::datid::DatId, Scheduler> {
    use kuluu_render_actors::routine_timeline::{
        ACTION_FIELD_ADD_EFFECT_KIND, ACTION_FIELD_ATTACKER_IS_PLAYER, ACTION_FIELD_INFO,
        ACTION_FIELD_RESOLUTION,
    };
    let release = scheduler(
        *b"ls00",
        vec![
            record(StageKind::Particle, 0x02, *b"sho0", FLIGHT_FRAMES),
            call(*b"ldad", 0),
            end(),
        ],
    );
    let ldad = scheduler(
        *b"ldad",
        vec![
            call(*b"atpr", 4),
            call(*b"daml", 0),
            record(StageKind::DamageCallback, 0x2b, [0; 4], 0),
            call(*b"crtl", 0),
            end(),
        ],
    );
    let atpr = switch(
        *b"atpr",
        [
            when(
                ACTION_FIELD_ADD_EFFECT_KIND,
                Some((GREATER, 0)),
                vec![call(*b"wapr", 0)],
                vec![],
            ),
            when(
                ACTION_FIELD_ADD_EFFECT_KIND,
                Some((EQUAL, u32::from(FIRE_DAMAGE))),
                vec![call(*b"hit3", 0)],
                vec![],
            ),
        ]
        .concat(),
    );
    let daml = switch(
        *b"daml",
        when(
            ACTION_FIELD_RESOLUTION,
            Some((EQUAL, u32::from(HIT))),
            vec![record(StageKind::SubRoutineOnTarget, 0x09, *b"ldam", 0)],
            vec![],
        ),
    );
    let crtl = switch(
        *b"crtl",
        when(
            ACTION_FIELD_INFO,
            Some((MASK, u32::from(ffxi_proto::melee::INFO_CRITICAL_HIT))),
            when(
                ACTION_FIELD_ATTACKER_IS_PLAYER,
                None,
                vec![call(*b"hi14", 0)],
                vec![call(*b"hi29", 0)],
            ),
            vec![],
        ),
    );
    let equipment = scheduler(
        *b"shlg",
        vec![
            record(StageKind::Unknown, EQUIPMENT_RELEASE_OPCODE, RANGED_MODE, 0),
            end(),
        ],
    );
    table(vec![
        equipment,
        release,
        ldad,
        atpr,
        daml,
        crtl,
        particle(*b"wapr", *b"wap0"),
        particle(*b"hit3", *b"g030"),
        particle(*b"hi14", *b"g140"),
        particle(*b"hi29", *b"g290"),
        particle(*b"lhit", *b"gs11"),
    ])
}

fn victim_routines() -> HashMap<ffxi_dat::datid::DatId, Scheduler> {
    table(vec![scheduler(
        *b"ldam",
        vec![
            record(StageKind::SubRoutineOnTarget, 0x09, *b"lhit", 0),
            record(StageKind::FlinchOnCaster, 0x21, [0; 4], 0),
            end(),
        ],
    )])
}

/// What one shot started, with the frame each began on.
#[derive(Debug, Default, PartialEq)]
struct Impact {
    generators: Vec<([u8; 4], u32)>,
    flinches: Vec<u32>,
    armed_reaction: bool,
}

impl Impact {
    fn generator_names(&self) -> Vec<[u8; 4]> {
        let mut names: Vec<_> = self.generators.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        names
    }

    fn frame(&self, generator: &[u8; 4]) -> u32 {
        let found = self.generators.iter().find(|(name, _)| name == generator);
        found.expect("the generator starts").1
    }
}

/// Plays one finished shot through the live systems: `earlier` kinds arrive ahead of the shot's
/// action, as the session sends them.
fn shoot(
    shooter_id: u32,
    resolution: u8,
    info: u8,
    events: &[kuluu_snapshot::ViewerEvent],
) -> Impact {
    use kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test;
    use kuluu_render_core::frame_clock::ROUTINE_FPS;

    let mut app = App::new();
    app.init_resource::<EventLog>()
        .init_resource::<Time>()
        .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
        .init_resource::<crate::particle_sim::ParticleSimulator>()
        .add_message::<SchedulerStageEvent>()
        .add_message::<CutsceneMotionDone>()
        .init_resource::<TargetLinkCursor>()
        .add_systems(
            Update,
            (
                ranged::dispatch_ranged_action_started,
                tick_active_schedulers,
                dispatch_equipment_motion_stages,
                dispatch_target_routine_stages,
            )
                .chain(),
        );
    let shooter = app.world_mut().spawn_empty().id();
    let target = app.world_mut().spawn_empty().id();
    app.world_mut().spawn((
        ChildOf(shooter),
        render_actor_with_routines_for_test(shooter_id, shot_routines()),
    ));
    app.world_mut().spawn((
        ChildOf(target),
        render_actor_with_routines_for_test(TARGET, victim_routines()),
    ));
    let mut tracked = app
        .world_mut()
        .resource_mut::<kuluu_render_actors::scene::TrackedEntities>();
    tracked.by_id.insert(shooter_id, shooter);
    tracked.by_id.insert(TARGET, target);
    {
        let mut log = app.world_mut().resource_mut::<EventLog>();
        events.iter().for_each(|event| log.push(event.clone()));
        log.push(kuluu_snapshot::ViewerEvent::ActionStarted {
            actor_id: shooter_id,
            action_id: u32::from_le_bytes(*b"shlg"),
            action_kind: CATEGORY_RANGED_FINISH,
            target_id: Some(TARGET),
            result: None,
            animation: None,
            outcome: Some((info, 0, 0)),
            first_value: Some(10),
            first_resolution: Some(resolution),
        });
    }

    let mut impact = Impact::default();
    for frame in 0..120 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(1.0 / ROUTINE_FPS));
        app.update();
        impact.armed_reaction |= app.world().get::<PendingHitReaction>(shooter).is_some();
        let mut messages = app
            .world_mut()
            .resource_mut::<Messages<SchedulerStageEvent>>();
        for ev in messages.drain() {
            match ev.stage.stage.kind {
                StageKind::Particle => impact.generators.push((ev.stage.stage.id, frame)),
                StageKind::FlinchOnCaster if ev.actor == target => impact.flinches.push(frame),
                _ => {}
            }
        }
    }
    impact
}

fn add_effect(actor_id: u32, add_effect_kind: u8) -> kuluu_snapshot::ViewerEvent {
    kuluu_snapshot::ViewerEvent::ResultReactions {
        actor_id,
        swings: vec![kuluu_snapshot::ResultReaction {
            add_effect_kind,
            spikes_kind: 0,
        }],
    }
}

fn names(generators: &[&[u8; 4]]) -> Vec<[u8; 4]> {
    let mut names: Vec<_> = generators.iter().map(|&&name| name).collect();
    names.sort_unstable();
    names
}

#[test]
fn a_ranged_hit_reacts_once_after_the_release_and_arms_no_melee_reaction() {
    let impact = shoot(SHOOTER, HIT, 0, &[]);
    assert_eq!(impact.generator_names(), names(&[b"sho0", b"gs11"]));
    assert_eq!(impact.flinches.len(), 1);
    assert!(!impact.armed_reaction);
    let after_release = impact.flinches[0] - impact.frame(b"sho0");
    let flight = u32::from(FLIGHT_FRAMES);
    assert!((flight..=flight + 8).contains(&after_release), "{impact:?}");
}

#[test]
fn an_add_effect_shot_sparks_with_the_hit() {
    let impact = shoot(SHOOTER, HIT, 0, &[add_effect(SHOOTER, FIRE_DAMAGE)]);
    assert_eq!(
        impact.generator_names(),
        names(&[b"sho0", b"gs11", b"wap0", b"g030"])
    );
    assert_eq!(impact.flinches.len(), 1);
    let spark = impact.frame(b"g030");
    assert!(spark > impact.frame(b"sho0"), "{impact:?}");
    assert!(spark <= impact.flinches[0], "{impact:?}");
}

#[test]
fn a_critical_shot_sparks_by_the_shooter_kind() {
    let critical = ffxi_proto::melee::INFO_CRITICAL_HIT;
    for (shooter, spark) in [(SHOOTER, b"g140"), (MONSTER_SHOOTER, b"g290")] {
        let impact = shoot(shooter, HIT, critical, &[]);
        assert_eq!(impact.generator_names(), names(&[b"sho0", b"gs11", spark]));
        assert_eq!(impact.flinches.len(), 1);
    }
}

#[test]
fn a_missed_shot_starts_nothing_on_the_target() {
    let impact = shoot(SHOOTER, MISS, 0, &[]);
    assert_eq!(impact.generator_names(), names(&[b"sho0"]));
    assert!(impact.flinches.is_empty());
}

/// A killing shot keeps both sparks. The flinch over a corpse is refused by the flinch player.
#[test]
fn a_killing_shot_keeps_its_sparks() {
    let info = ffxi_proto::melee::INFO_CRITICAL_HIT | ffxi_proto::melee::INFO_DEFEATED;
    let impact = shoot(SHOOTER, HIT, info, &[add_effect(SHOOTER, FIRE_DAMAGE)]);
    assert_eq!(
        impact.generator_names(),
        names(&[b"sho0", b"gs11", b"wap0", b"g030", b"g140"])
    );
    assert_eq!(impact.flinches.len(), 1);
}

#[test]
fn kinds_of_another_actor_or_an_earlier_action_do_not_reach_the_shot() {
    let earlier = [
        add_effect(SHOOTER, FIRE_DAMAGE),
        kuluu_snapshot::ViewerEvent::ActionStarted {
            actor_id: SHOOTER,
            action_id: 0,
            action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
            target_id: Some(TARGET),
            result: None,
            animation: None,
            outcome: None,
            first_value: None,
            first_resolution: None,
        },
        add_effect(TARGET, FIRE_DAMAGE),
    ];
    let impact = shoot(SHOOTER, HIT, 0, &earlier);
    assert_eq!(impact.generator_names(), names(&[b"sho0", b"gs11"]));
}

#[test]
fn a_shot_leaves_no_kinds_for_the_next_melee_swing() {
    let mut reactions = MeleeReactions::default();
    reactions.park(
        SHOOTER,
        &[kuluu_snapshot::ResultReaction {
            add_effect_kind: FIRE_DAMAGE,
            spikes_kind: 0,
        }],
    );
    reactions.discard_parked(SHOOTER);
    assert_eq!(reactions.next_swing(SHOOTER, false), Default::default());
}
