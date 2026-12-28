use super::*;
use crate::particle_sim::position_proxy::{
    dispatch_position_proxy_stages, release_position_proxies, PositionProxies,
};
use crate::scheduler_runtime::{
    ActionTarget, ActionTargetEntry, ActionTargets, ActiveScheduler, ActiveSchedulers,
    RoutineLookup, RoutineStageIdentity,
};
use bevy::ecs::system::RunSystemOnce;
use ffxi_dat::particle_gen::{attach_mode, AssociationFollow, AttachType};
use ffxi_dat::scheduler::Scheduler;

const ON_CASTER: [u8; 4] = *b"gcas";
const ON_TARGET: [u8; 4] = *b"gtar";
const ROUTINE: u64 = 7;
const PROXIED_CALL: u32 = 1;
const SIBLING_CALL: u32 = 2;
const CASTER_START: Vec3 = Vec3::new(4.0, 1.0, -2.0);
const TARGET_START: Vec3 = Vec3::new(-3.0, 0.5, 6.0);
const STEP: Vec3 = Vec3::new(5.0, 0.0, 1.5);
const TOLERANCE: f32 = 1e-4;
const FROZEN: bool = false;
const FOLLOWING: bool = true;

/// A caster and its target, both posed, with one generator that follows each of them.
struct Scene {
    app: App,
    caster: Entity,
    target: Entity,
}

/// Where a generator is anchored and how it is turned.
type Anchor = (Vec3, Quat);

fn assert_anchor(got: Anchor, expected: Anchor, what: &str) {
    assert!(
        got.0.distance(expected.0) < TOLERANCE && got.1.angle_between(expected.1) < 1e-2,
        "{what}: {got:?}, expected {expected:?}"
    );
}

impl Scene {
    fn new() -> Self {
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let mut app = particle_app();
        app.init_resource::<Time>()
            .init_resource::<PositionProxies>()
            .add_systems(
                Update,
                (
                    dispatch_position_proxy_stages.before(spawn_particle_generators),
                    (release_position_proxies, track_attached_origins)
                        .chain()
                        .after(spawn_particle_generators),
                ),
            );
        let caster = spawn_turned_actor(&mut app, &skeleton, &pose, CASTER_START, Quat::IDENTITY);
        let target = spawn_turned_actor(&mut app, &skeleton, &pose, TARGET_START, Quat::IDENTITY);
        let mut on_caster = synthetic_attached_def();
        on_caster.association = Some(AssociationFollow {
            follow_position: true,
            follow_facing: true,
            factor: 0x3FF,
        });
        on_caster.attach_eid = 1;
        on_caster.attach_target_reference = 1;
        on_caster.attach_mode = attach_mode::SOURCE;
        on_caster.attach_type = AttachType::SourceActor;
        let mut on_target = on_caster;
        on_target.attach_mode = attach_mode::TARGET;
        on_target.attach_type = AttachType::TargetActor;
        let mut assets = synthetic_assets(on_caster, ON_CASTER);
        assets.particle_defs.insert(ON_TARGET, on_target);
        app.world_mut()
            .entity_mut(caster)
            .insert((assets, ActionTarget(Some(target))));
        Self {
            app,
            caster,
            target,
        }
    }

    fn fire(&mut self, kind: StageKind, id: [u8; 4], call: u32) {
        let mut stage = particle_stage(id);
        stage.stage.kind = kind;
        stage.stage.routine_call = call;
        self.app.world_mut().write_message(SchedulerStageEvent {
            identity: RoutineStageIdentity {
                routine_instance: ROUTINE,
                stage_slot: 0,
            },
            actor: self.caster,
            target: Some(self.target),
            stage,
            scheduler: *b"main",
        });
    }

    fn start_proxy(&mut self, side: ProxySide, follows_position: bool) {
        self.fire(
            StageKind::PositionProxy {
                side,
                follows_position,
                fixed_height: None,
            },
            NO_LOCAL_DIR,
            PROXIED_CALL,
        );
    }

    fn start_generators(&mut self, call: u32) {
        self.fire(StageKind::Particle, ON_CASTER, call);
        self.fire(StageKind::Particle, ON_TARGET, call);
    }

    /// Moves both actors by [`STEP`] and turns them.
    fn move_and_turn(&mut self) {
        for actor in std::collections::BTreeSet::from([self.caster, self.target]) {
            let mut xf = self.app.world_mut().get_mut::<Transform>(actor).unwrap();
            xf.translation += STEP;
            xf.rotate_y(1.0);
        }
        self.app.update();
    }

    fn sim(&mut self) -> &mut ParticleSimulator {
        self.app
            .world_mut()
            .resource_mut::<ParticleSimulator>()
            .into_inner()
    }

    fn anchor(&mut self, id: [u8; 4], call: u32) -> Anchor {
        self.sim()
            .generators
            .iter()
            .find(|g| {
                g.origin_routine.is_some_and(|o| o.gen_id == id)
                    && g.scope.is_some_and(|scope| scope.call == call)
            })
            .map(|g| (g.origin, g.frame_rot))
            .unwrap()
    }

    fn proxies(&self) -> usize {
        self.app.world().resource::<PositionProxies>().0.len()
    }
}

fn generator_on(side: ProxySide) -> [u8; 4] {
    match side {
        ProxySide::Caster => ON_CASTER,
        ProxySide::Target => ON_TARGET,
    }
}

const SIDES: [(ProxySide, ProxySide); 2] = [
    (ProxySide::Caster, ProxySide::Target),
    (ProxySide::Target, ProxySide::Caster),
];

/// The same generators on the real actors, before and after both actors move and turn.
fn live_anchors(id: [u8; 4]) -> [Anchor; 2] {
    let mut scene = Scene::new();
    scene.start_generators(PROXIED_CALL);
    scene.app.update();
    let start = scene.anchor(id, PROXIED_CALL);
    scene.move_and_turn();
    let end = scene.anchor(id, PROXIED_CALL);
    assert!(start.0.distance(end.0) > 1.0 && start.1.angle_between(end.1) > 0.5);
    [start, end]
}

#[test]
fn a_proxy_holds_its_own_side_and_leaves_the_other_on_its_actor() {
    for (side, other) in SIDES {
        let [start, end] = live_anchors(generator_on(side));
        for (follows_position, moved) in [(FROZEN, Vec3::ZERO), (FOLLOWING, STEP)] {
            let mut scene = Scene::new();
            scene.start_proxy(side, follows_position);
            scene.start_generators(PROXIED_CALL);
            scene.app.update();
            assert_eq!(
                scene.anchor(generator_on(side), PROXIED_CALL),
                start,
                "{side:?}: a proxy of an actor that stands still changes nothing"
            );
            scene.move_and_turn();
            assert_anchor(
                scene.anchor(generator_on(side), PROXIED_CALL),
                (start.0 + moved, start.1),
                &format!("{side:?} proxy, follows {follows_position}"),
            );
            assert!(start.1.angle_between(end.1) > 0.5);
            assert_anchor(
                scene.anchor(generator_on(other), PROXIED_CALL),
                live_anchors(generator_on(other))[1],
                &format!("{other:?} without a proxy"),
            );
        }
    }
}

#[test]
fn a_proxy_takes_over_earlier_generators_of_its_call_only() {
    for (side, _) in SIDES {
        let id = generator_on(side);
        let [_, moved] = live_anchors(id);
        let mut scene = Scene::new();
        scene.start_generators(PROXIED_CALL);
        scene.start_generators(SIBLING_CALL);
        scene.app.update();
        scene.move_and_turn();
        scene.start_proxy(side, FROZEN);
        scene.app.update();
        assert_anchor(scene.anchor(id, PROXIED_CALL), moved, "at the stage");
        scene.move_and_turn();
        assert_anchor(scene.anchor(id, PROXIED_CALL), moved, "after the stage");
        let sibling = scene.anchor(id, SIBLING_CALL);
        assert!(sibling.0.distance(moved.0) > 1.0, "the sibling goes on");
    }
}

#[test]
fn the_end_stage_gives_the_generators_back_to_the_actor() {
    for (side, _) in SIDES {
        let id = generator_on(side);
        let [start, moved] = live_anchors(id);
        let mut scene = Scene::new();
        scene.start_proxy(side, FROZEN);
        scene.start_generators(PROXIED_CALL);
        scene.app.update();
        scene.move_and_turn();
        assert_anchor(scene.anchor(id, PROXIED_CALL), start, "on the proxy");
        scene.fire(
            StageKind::PositionProxyEnd { side },
            NO_LOCAL_DIR,
            PROXIED_CALL,
        );
        scene.app.update();
        assert_anchor(scene.anchor(id, PROXIED_CALL), moved, "after the end stage");
        assert_eq!(scene.proxies(), 0);
    }
}

// No `ActiveSchedulers` runs in these scenes, so every effect here outlives its routine.
#[test]
fn a_proxy_lives_as_long_as_the_effects_that_use_it() {
    let mut scene = Scene::new();
    scene.start_proxy(ProxySide::Target, FROZEN);
    scene.start_generators(PROXIED_CALL);
    scene.app.update();
    let start = scene.anchor(ON_TARGET, PROXIED_CALL);
    // The routine's end strips the entity's target too.
    let caster = scene.caster;
    scene
        .app
        .world_mut()
        .entity_mut(caster)
        .remove::<ActionTarget>();
    scene.move_and_turn();
    assert_anchor(scene.anchor(ON_TARGET, PROXIED_CALL), start, "still held");
    assert_eq!(scene.proxies(), 1);
    scene.sim().generators.clear();
    scene.app.update();
    assert_eq!(scene.proxies(), 0);
}

#[test]
fn a_despawned_source_takes_the_effects_on_its_proxy_along() {
    let mut scene = Scene::new();
    scene.start_proxy(ProxySide::Target, FROZEN);
    scene.start_generators(PROXIED_CALL);
    scene.start_generators(SIBLING_CALL);
    scene.app.update();
    let target = scene.target;
    scene.app.world_mut().entity_mut(target).despawn();
    scene
        .app
        .world_mut()
        .run_system_once(release_position_proxies)
        .unwrap();
    assert_eq!(scene.proxies(), 0);
    let generators = &scene.sim().generators;
    assert_eq!(generators.len(), 4);
    for g in generators {
        let on_proxy = g.scope.is_some_and(|scope| scope.call == PROXIED_CALL)
            && g.def.attach_type == AttachType::TargetActor;
        assert_eq!(g.stopped, on_proxy);
    }
}

#[test]
fn a_child_routine_takes_a_copy_of_its_callers_proxy() {
    for (side, _) in SIDES {
        let id = generator_on(side);
        let [start, moved] = live_anchors(id);
        let mut scene = Scene::new();
        scene.start_proxy(side, FROZEN);
        scene.start_generators(PROXIED_CALL);
        scene.fire(
            StageKind::PositionProxyInherit {
                caller: PROXIED_CALL,
            },
            NO_LOCAL_DIR,
            SIBLING_CALL,
        );
        scene.start_generators(SIBLING_CALL);
        scene.app.update();
        scene.move_and_turn();
        assert_anchor(scene.anchor(id, SIBLING_CALL), start, "on the copy");
        scene.fire(
            StageKind::PositionProxyEnd { side },
            NO_LOCAL_DIR,
            SIBLING_CALL,
        );
        scene.app.update();
        assert_anchor(scene.anchor(id, SIBLING_CALL), moved, "the child's end");
        assert_anchor(scene.anchor(id, PROXIED_CALL), start, "the caller's proxy");
    }
}

#[test]
fn a_target_proxy_of_a_self_cast_stays_apart_from_the_caster() {
    let mut scene = Scene::new();
    scene.target = scene.caster;
    let caster = scene.caster;
    scene
        .app
        .world_mut()
        .entity_mut(caster)
        .insert(ActionTarget(Some(caster)));
    scene.start_proxy(ProxySide::Target, FROZEN);
    scene.start_generators(PROXIED_CALL);
    scene.app.update();
    let start = scene.anchor(ON_TARGET, PROXIED_CALL);
    scene.move_and_turn();
    assert_anchor(scene.anchor(ON_TARGET, PROXIED_CALL), start, "the target");
    assert_anchor(
        scene.anchor(ON_CASTER, PROXIED_CALL),
        live_anchors(ON_CASTER)[1],
        "the caster",
    );
}

/// 0x9C and 0x9D: the copy keeps the facing and pose of its first frame, follows x and z, and
/// stands at the command's height.
#[test]
fn a_fixed_height_proxy_follows_x_and_z_at_its_height_with_a_frozen_facing() {
    const HEIGHT: f32 = -5.0;
    for (side, _) in SIDES {
        let id = generator_on(side);
        let [start, _] = live_anchors(id);
        let mut scene = Scene::new();
        scene.fire(
            StageKind::PositionProxy {
                side,
                follows_position: FOLLOWING,
                fixed_height: Some(ffxi_dat::scheduler::FixedHeight::new(HEIGHT)),
            },
            NO_LOCAL_DIR,
            PROXIED_CALL,
        );
        scene.start_generators(PROXIED_CALL);
        scene.app.update();
        let level = Vec3::new(start.0.x, -HEIGHT, start.0.z);
        assert_anchor(
            scene.anchor(id, PROXIED_CALL),
            (level, start.1),
            "at the stage",
        );
        scene.move_and_turn();
        let moved = level + Vec3::new(STEP.x, 0.0, STEP.z);
        assert_anchor(
            scene.anchor(id, PROXIED_CALL),
            (moved, start.1),
            "after a move",
        );
    }
}

/// Two targets of one area action: each routine call has a proxy and a generator of its own.
#[test]
fn each_target_of_an_area_action_has_its_own_proxy() {
    let mut scene = Scene::new();
    let first = scene.target;
    let skeleton = synthetic_skeleton();
    let pose = synthetic_pose(&skeleton);
    let apart = TARGET_START + Vec3::new(0.0, 0.0, 20.0);
    let second = spawn_turned_actor(&mut scene.app, &skeleton, &pose, apart, Quat::IDENTITY);
    let entry = |entity| ActionTargetEntry {
        entity: Some(entity),
        ..Default::default()
    };
    let mut routine = ActiveScheduler::from_area_action_routine(
        &RoutineLookup::new().with_dat(&[Scheduler {
            name: *b"main",
            stages: Vec::new(),
        }]),
        b"main",
        Default::default(),
        ActionTargets::new(vec![entry(first), entry(second)]),
    )
    .unwrap();
    routine.instance = ROUTINE;
    let mut running = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&Scheduler {
        name: *b"main",
        stages: Vec::new(),
    }));
    running.routines = vec![routine];
    let caster = scene.caster;
    scene.app.world_mut().entity_mut(caster).insert(running);
    for (target, call) in [(first, PROXIED_CALL), (second, SIBLING_CALL)] {
        scene.target = target;
        let frozen = StageKind::PositionProxy {
            side: ProxySide::Target,
            follows_position: FROZEN,
            fixed_height: None,
        };
        scene.fire(frozen, NO_LOCAL_DIR, call);
        scene.fire(StageKind::Particle, ON_TARGET, call);
    }
    scene.app.update();
    let start = [PROXIED_CALL, SIBLING_CALL].map(|call| scene.anchor(ON_TARGET, call));
    assert!((start[1].0 - start[0].0).distance(apart - TARGET_START) < TOLERANCE);
    assert_eq!(scene.proxies(), 2);
    scene.move_and_turn();
    let after = [PROXIED_CALL, SIBLING_CALL].map(|call| scene.anchor(ON_TARGET, call));
    assert_eq!(after, start, "both proxies stand still");
}

/// Curaga: `sub0` opens with a 0x16 and starts seven generators, `tgt0` starts seven on the real
/// target.
#[test]
fn real_curaga_freezes_only_the_generators_of_its_burst() {
    const CURAGA_FILE: u32 = 2807;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let Ok(loc) = root.resolve(CURAGA_FILE) else {
        return;
    };
    let bytes = std::fs::read(loc.path_under(&root)).unwrap();
    let (schedulers, ..) = crate::scheduler_runtime::parse_action_bytes(&bytes);
    let active =
        crate::scheduler_runtime::ActiveScheduler::from_main(&schedulers, b"main").unwrap();
    let call = active
        .stages
        .iter()
        .find(|t| matches!(t.stage.kind, StageKind::PositionProxy { .. }))
        .map(|t| t.stage.routine_call)
        .unwrap();
    let (mut held, mut live): (Vec<_>, Vec<_>) = active
        .stages
        .iter()
        .filter(|t| t.stage.kind == StageKind::Particle)
        .partition(|t| t.stage.routine_call == call);
    let names = |stages: &mut Vec<&ffxi_dat::scheduler::TimedStage>| {
        let mut ids: Vec<_> = stages
            .iter()
            .map(|t| String::from_utf8_lossy(&t.stage.id).into_owned())
            .collect();
        ids.sort();
        ids.join(" ")
    };
    assert_eq!(names(&mut held), "juj2 juj3 jus1 po01 po02 une1 une2");
    assert_eq!(names(&mut live), "juj0 juj1 jus0 jus4 po00 une0 wa00");
}
