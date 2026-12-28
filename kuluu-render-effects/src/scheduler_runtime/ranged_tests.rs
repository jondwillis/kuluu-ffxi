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
