//! Equipment-motion stages (0x76 charge, 0x77 release) in routines that run under an action
//! request: a Geomancer's cast start and spell finish
//! (r04-indi in docs/solo-combat-paired-observations-20261128.json).

use super::caster_link_tests::{end, record, scheduler};
use super::server_routine::dispatch_equipment_motion_stages;
use super::*;
use ffxi_dat::scheduler::{StageKind, EQUIPMENT_CHARGE_OPCODE};

/// The geomancy mode of an equipment-motion stage. With no handbell it names `lc10`.
const GEO_MODE: u32 = 2;

/// A Hume skeleton's shape: `cage` charges in geomancy mode, and `lc10` holds a clip and the
/// `negh` sub-routine call.
fn geo_routines() -> HashMap<ffxi_dat::datid::DatId, Scheduler> {
    [
        scheduler(
            *b"cage",
            vec![
                record(
                    StageKind::Unknown,
                    EQUIPMENT_CHARGE_OPCODE,
                    GEO_MODE.to_le_bytes(),
                    0,
                ),
                end(),
            ],
        ),
        scheduler(
            *b"lc10",
            vec![
                record(StageKind::Motion, 0x05, *b"gh0?", 0),
                record(StageKind::Particle, 0x02, *b"negh", 0),
                end(),
            ],
        ),
    ]
    .into_iter()
    .map(|s| (ffxi_dat::datid::DatId::from_name(&s.name), s))
    .collect()
}

/// Runs `cage` built with `motion` on a caster, fires its charge stage, and returns the `lc10`
/// routine the dispatch started.
fn lc10_after_cage(motion: MotionStages) -> ActiveScheduler {
    let routines = geo_routines();
    let lookup = RoutineLookup::new().with_actor(&routines);
    let cage = match motion {
        MotionStages::Play => ActiveScheduler::from_routine(&lookup, b"cage"),
        MotionStages::Suppress => ActiveScheduler::effects_only(&lookup, b"cage"),
    }
    .expect("cage compiles");
    let charge = cage.stages[0];

    let mut app = App::new();
    app.add_message::<SchedulerStageEvent>()
        .add_systems(Update, dispatch_equipment_motion_stages);
    let caster = app
        .world_mut()
        .spawn(ActiveSchedulers::many(vec![cage]))
        .id();
    app.world_mut().spawn((
        ChildOf(caster),
        kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test(
            1, routines,
        ),
    ));
    let instance = app
        .world()
        .get::<ActiveSchedulers>(caster)
        .unwrap()
        .routines[0]
        .instance;
    app.world_mut().write_message(SchedulerStageEvent {
        identity: kuluu_render_actors::routine_timeline::RoutineStageIdentity {
            routine_instance: instance,
            stage_slot: 0,
        },
        actor: caster,
        target: None,
        stage: charge,
        scheduler: *b"cage",
    });
    app.update();
    app.world()
        .get::<ActiveSchedulers>(caster)
        .unwrap()
        .routines
        .iter()
        .find(|r| &r.name == b"lc10")
        .cloned()
        .expect("the charge stage starts lc10")
}

fn kinds(active: &ActiveScheduler) -> Vec<StageKind> {
    active.stages.iter().map(|t| t.stage.kind).collect()
}

/// A cast start runs with its motion suppressed, because the pose selector plays `lc10`'s clip.
/// The charge stage still starts `lc10` for its effects.
#[test]
fn a_motion_suppressed_cast_start_runs_the_named_routine_for_its_effects_only() {
    let lc10 = lc10_after_cage(MotionStages::Suppress);
    let kinds = kinds(&lc10);
    assert!(kinds.contains(&StageKind::Particle), "{kinds:?}");
    assert!(!kinds.contains(&StageKind::Motion), "{kinds:?}");
}

/// A spell finish plays its motion, so the routine its release stage names plays its clip too.
#[test]
fn a_motion_playing_routine_runs_the_named_routine_with_its_clip() {
    let lc10 = lc10_after_cage(MotionStages::Play);
    let kinds = kinds(&lc10);
    assert!(kinds.contains(&StageKind::Particle), "{kinds:?}");
    assert!(kinds.contains(&StageKind::Motion), "{kinds:?}");
}
