//! The camera range of a routine generator's first update and the cleanup of its expiry child
//! (docs/astral-plinth-generator-rules-static-read-implement-0e8f-w44-20261224.json).

use super::*;

const PARENT: [u8; 4] = *b"gsyn";
const CHILD: [u8; 4] = *b"gchd";
const BAND: f32 = 40.0;
const NEAR: f32 = 10.0;
const FAR: f32 = 82.0;
const PARENT_LIFE: f32 = 5.0;
const PARENT_LONG_LIFE: f32 = 100.0;
const CHILD_LIFE: f32 = 200.0;
const EXPIRED: usize = 40;
const LONG_RUN: usize = 400;

fn ranged(mut def: ParticleGeneratorDef) -> ParticleGeneratorDef {
    def.emit_cull = Some(ffxi_dat::particle_gen::EmitCull {
        max_distance: BAND,
        min_distance: 0.0,
        unlink_out_of_range: false,
    });
    def
}

fn finite_parent(life: f32) -> ParticleGeneratorDef {
    let mut def = ranged(synthetic_attached_def());
    def.max_life_frames = life;
    def.emit_child_ids[0] = Some(CHILD);
    def
}

fn continuous_child() -> ParticleGeneratorDef {
    let mut def = synthetic_attached_def();
    def.continuous = true;
    def.max_life_frames = CHILD_LIFE;
    def.relife_on_expiry = true;
    def
}

struct Scene {
    app: App,
    actor: Entity,
}

fn scene(eye_distance: f32, parent: ParticleGeneratorDef) -> Scene {
    let mut app = particle_app();
    app.insert_resource(Time::<()>::default()).add_systems(
        Update,
        tick_particle_simulator.after(spawn_particle_generators),
    );
    app.world_mut().spawn((
        ZoneViewCamera,
        GlobalTransform::from_translation(Vec3::X * eye_distance),
    ));
    let skeleton = synthetic_skeleton();
    let pose = synthetic_pose(&skeleton);
    let actor = spawn_posed_actor(&mut app, &skeleton, &pose, Vec3::ZERO);
    let mut assets = synthetic_assets(parent, PARENT);
    assets.particle_defs.insert(CHILD, continuous_child());
    app.world_mut().entity_mut(actor).insert(assets);
    Scene { app, actor }
}

impl Scene {
    fn open(&mut self) {
        self.app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor: self.actor,
            target: None,
            stage: particle_stage(PARENT),
            scheduler: *b"s000",
        });
    }

    fn run(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.app
                .world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(1.0 / ROUTINE_FPS));
            self.app.update();
        }
    }

    fn sim(&mut self) -> Mut<'_, ParticleSimulator> {
        self.app.world_mut().resource_mut::<ParticleSimulator>()
    }

    fn live(&mut self, name: [u8; 4]) -> usize {
        let actor = self.actor;
        self.sim()
            .generators
            .iter()
            .filter(|g| g.addressed_by(actor, name))
            .map(|g| g.particles.len())
            .sum()
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_first_update_out_of_range_loses_the_burst_and_starts_no_child() {
    let mut s = scene(FAR, finite_parent(PARENT_LIFE));
    s.open();
    s.run(1);
    assert_eq!(s.live(PARENT), 0);
    s.run(LONG_RUN);
    assert_eq!(s.live(PARENT), 0);
    assert_eq!(s.live(CHILD), 0);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_second_open_keeps_one_child_element() {
    let mut s = scene(NEAR, finite_parent(PARENT_LIFE));
    s.open();
    s.run(1);
    assert_eq!(s.live(PARENT), 1);
    s.run(EXPIRED);
    assert_eq!(s.live(PARENT), 0);
    assert_eq!(s.live(CHILD), 1);
    s.open();
    s.run(EXPIRED);
    assert_eq!(s.live(CHILD), 1);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_dampen_stage_removes_the_expiry_child_and_a_stop_stage_does_not() {
    let mut s = scene(NEAR, finite_parent(PARENT_LIFE));
    s.open();
    s.run(EXPIRED);
    let actor = s.actor;
    s.sim().stop_generator(actor, CHILD);
    s.run(LONG_RUN);
    assert_eq!(s.live(CHILD), 1, "a stop ends emission only");
    let other = s.app.world_mut().spawn_empty().id();
    s.sim().dampen_generator(other, CHILD);
    assert_eq!(s.live(CHILD), 1, "another owner's stage does not reach it");
    s.sim().dampen_generator(actor, CHILD);
    s.run(LONG_RUN);
    assert_eq!(s.live(CHILD), 0);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_dampen_before_the_parent_expires_leaves_the_later_child() {
    let mut s = scene(NEAR, finite_parent(PARENT_LONG_LIFE));
    s.open();
    s.run(EXPIRED);
    let actor = s.actor;
    s.sim().dampen_generator(actor, CHILD);
    s.run(LONG_RUN);
    assert_eq!(s.live(CHILD), 1);
    s.sim().dampen_generator(actor, CHILD);
    assert_eq!(s.live(CHILD), 0);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn owner_stages_reach_the_expiry_child() {
    let mut s = scene(NEAR, finite_parent(PARENT_LIFE));
    s.open();
    s.run(EXPIRED);
    let actor = s.actor;
    s.sim().hide_owner(actor, true);
    assert_eq!(s.live(CHILD), 0);
    s.sim().hide_owner(actor, false);
    s.open();
    s.run(EXPIRED);
    assert_eq!(s.live(CHILD), 1);
    s.sim().clear_owner_routines(actor);
    assert_eq!(s.live(CHILD), 0);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn continuous_and_life_zero_generators_ignore_the_range() {
    let mut continuous = ranged(continuous_child());
    continuous.emit_child_ids = Default::default();
    let mut lifeless = ranged(synthetic_attached_def());
    lifeless.max_life_frames = 0.0;
    for def in [continuous, lifeless] {
        let mut s = scene(FAR, def);
        s.open();
        s.run(1);
        assert_eq!(s.live(PARENT), 1);
    }
}
