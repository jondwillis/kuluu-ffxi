//! A routine that starts while another one runs on the same actor keeps its own target
//! (docs/paired-effect-readings-implement-d433-w295-20261227.json, howl).

use super::*;
use crate::scheduler_runtime::{
    tick_active_schedulers, ActionTarget, ActiveScheduler, ActiveSchedulers, CutsceneMotionDone,
};
use ffxi_dat::particle_gen::{attach_mode, AssociationFollow, AttachType};
use ffxi_dat::scheduler::Scheduler;

const ON_TARGET: [u8; 4] = *b"g006";
const MOB_START: Vec3 = Vec3::new(4.0, 1.0, -2.0);
const PLAYER_START: Vec3 = Vec3::new(-30.0, 1.0, 40.0);
const STEP: Vec3 = Vec3::new(5.0, 0.0, 1.5);
/// More than any reference point of the synthetic skeleton, and less than the actors' distance.
const NEAR: f32 = 4.0;

fn routine(name: [u8; 4], stages: Vec<ffxi_dat::scheduler::TimedStage>) -> ActiveScheduler {
    ActiveScheduler::from_scheduler(&Scheduler { name, stages })
}

fn origin(app: &App) -> Vec3 {
    let [g] = app
        .world()
        .resource::<ParticleSimulator>()
        .generators
        .as_slice()
    else {
        panic!("the skill starts one generator");
    };
    g.origin
}

/// The target generator of a skill whose target is `skill_target`, on a mob that auto-attacks the
/// player. Returns the app and the mob.
fn cast_during_an_attack(
    skill_target: impl FnOnce(Entity, Entity) -> Option<Entity>,
) -> (App, Entity) {
    let skeleton = synthetic_skeleton();
    let pose = synthetic_pose(&skeleton);
    let mut app = particle_app();
    app.init_resource::<Time>()
        .add_message::<CutsceneMotionDone>()
        .add_systems(
            Update,
            (
                tick_active_schedulers.before(spawn_particle_generators),
                track_attached_origins.after(spawn_particle_generators),
            ),
        );
    let mob = spawn_turned_actor(&mut app, &skeleton, &pose, MOB_START, Quat::IDENTITY);
    let player = spawn_turned_actor(&mut app, &skeleton, &pose, PLAYER_START, Quat::IDENTITY);
    let mut def = synthetic_attached_def();
    def.attach_mode = attach_mode::TARGET;
    def.attach_type = AttachType::TargetActor;
    def.attach_target_reference = 1;
    def.association = Some(AssociationFollow {
        follow_position: true,
        follow_facing: true,
        factor: 0x3FF,
    });
    let mut running =
        ActiveSchedulers::one(routine(*b"atk0", Vec::new()).with_target(Some(player)));
    running.push(
        routine(*b"main", vec![particle_stage(ON_TARGET)]).with_target(skill_target(mob, player)),
    );
    app.world_mut().entity_mut(mob).insert((
        synthetic_assets(def, ON_TARGET),
        ActionTarget(Some(player)),
        running,
    ));
    app.update();
    (app, mob)
}

#[test]
fn a_self_target_skill_during_an_auto_attack_draws_on_the_mob() {
    let (mut app, mob) = cast_during_an_attack(|mob, _| Some(mob));
    let start = origin(&app);
    assert!(start.distance(MOB_START) < NEAR, "starts at {start:?}");

    app.world_mut()
        .get_mut::<Transform>(mob)
        .unwrap()
        .translation += STEP;
    app.update();
    let moved = origin(&app);
    assert!(
        moved.distance(start + STEP) < 1e-3,
        "the follow keeps the mob: {moved:?}"
    );
}

#[test]
fn a_skill_without_a_target_of_its_own_takes_the_actors_target() {
    let (app, _) = cast_during_an_attack(|_, _| None);
    let start = origin(&app);
    assert!(start.distance(PLAYER_START) < NEAR, "starts at {start:?}");
}
