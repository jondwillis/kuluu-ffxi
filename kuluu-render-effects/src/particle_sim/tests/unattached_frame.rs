//! An unattached generator sits at its zone position, wherever the actor of its routine stands
//! (docs/unattached-generator-zone-frame-static-read-implement-2d89-w266-20261230.json).

use super::*;
use ffxi_dat::particle_gen::{attach_mode, AttachType};

/// The script places the player here before it starts the passage of zone 291 event 9.
const PASSAGE: Vec3 = Vec3::new(780.0, 0.0, 20.0);
/// A zone position has a step of 6e-5 yalms here.
const PLACE_TOLERANCE: f32 = 1e-3;
const ROUTINE_ACTOR: Vec3 = Vec3::new(-300.0, 4.0, 120.0);

fn unattached(position: Vec3) -> ParticleGeneratorDef {
    ParticleGeneratorDef {
        attach_mode: attach_mode::UNATTACHED,
        attach_type: AttachType::None,
        base_position: position.to_array(),
        ..synthetic_attached_def()
    }
}

/// An app with one posed actor away from the zone origin, turned a quarter.
fn app_with_routine_actor() -> (App, Entity) {
    let skeleton = synthetic_skeleton();
    let pose = synthetic_pose(&skeleton);
    let mut app = particle_app();
    let yaw = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    let actor = spawn_turned_actor(&mut app, &skeleton, &pose, ROUTINE_ACTOR, yaw);
    (app, actor)
}

/// Where `g` places an element that has no offset of its own.
fn setup_point(g: &LiveGenerator) -> Vec3 {
    g.origin + g.frame_rot * (g.setup_position * g.vel_basis * g.position_fit)
}

#[test]
fn an_unattached_generator_of_an_event_file_draws_at_its_zone_position() {
    let (mut app, actor) = app_with_routine_actor();
    fire_synthetic_stage(&mut app, unattached(PASSAGE), actor, actor);
    let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
    let clock = sim.clock;
    let g = &mut sim.generators[0];
    advance_generator(g, 1.0);
    let element = particle_draw(g, &g.particles[0], &clock).world;
    let expected = PASSAGE * WORLD_PARTICLE_VEL_BASIS;
    assert!(
        element.distance(expected) < PLACE_TOLERANCE,
        "element {element:?} must sit at the zone position {expected:?}"
    );
}

#[test]
fn an_attached_generator_still_follows_its_actor() {
    let (mut app, actor) = app_with_routine_actor();
    fire_synthetic_stage(&mut app, synthetic_attached_def(), actor, actor);
    let g = &app.world().resource::<ParticleSimulator>().generators[0];
    assert!(
        g.origin.distance(ROUTINE_ACTOR) < SYNTHETIC_BOX_HEIGHT,
        "origin {:?} must stay on the actor at {ROUTINE_ACTOR:?}",
        g.origin
    );
}

#[test]
fn real_dat_every_layer_of_the_crystal_passage_sits_on_the_player() {
    const PASSAGE_FILE: u32 = 70861;
    const PASSAGE_ROUTINE: [u8; 4] = *b"kyu0";
    const LAYERS: usize = 7;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        eprintln!("SKIP: the crystal passage test needs a registered install");
        return;
    };
    let bytes = std::fs::read(root.resolve(PASSAGE_FILE).unwrap().path_under(&root)).unwrap();
    let (schedulers, assets, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
    let stages: Vec<_> = schedulers
        .iter()
        .find(|s| s.name == PASSAGE_ROUTINE)
        .expect("the file holds the passage routine")
        .stages
        .iter()
        .filter(|t| t.stage.kind == StageKind::Particle)
        .copied()
        .collect();
    assert_eq!(stages.len(), LAYERS);
    let (mut app, actor) = app_with_routine_actor();
    app.world_mut().entity_mut(actor).insert(assets);
    for stage in stages {
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor,
            target: Some(actor),
            stage,
            scheduler: PASSAGE_ROUTINE,
        });
    }
    app.update();
    let generators = &app.world().resource::<ParticleSimulator>().generators;
    assert_eq!(generators.len(), LAYERS, "each layer starts one generator");
    let expected = PASSAGE * WORLD_PARTICLE_VEL_BASIS;
    for g in generators {
        assert!(
            setup_point(g).distance(expected) < PLACE_TOLERANCE,
            "layer {} sits at {:?}, not {expected:?}",
            String::from_utf8_lossy(&g.def.mesh_id),
            setup_point(g)
        );
    }
}

/// Routine `shna` of file 30902 starts the mode 0 sound generator `1017`. Events of zones 230,
/// 234 and 241 load it.
#[test]
fn real_dat_an_unattached_event_sound_sounds_from_its_zone_position() {
    const EVENT_FILE: u32 = 30902;
    const ROUTINE: [u8; 4] = *b"shna";
    const SOUND: [u8; 4] = *b"1017";
    const SOUND_EFFECT: u32 = 41017;
    const AUTHORED: Vec3 = Vec3::new(-12.62, -0.74, -125.85);
    const AUTHORED_ROUNDING: f32 = 0.01;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        eprintln!("SKIP: the unattached event sound test needs a registered install");
        return;
    };
    let bytes = std::fs::read(root.resolve(EVENT_FILE).unwrap().path_under(&root)).unwrap();
    let (schedulers, assets, _) = crate::scheduler_runtime::parse_action_bytes(&bytes);
    let stage = *schedulers
        .iter()
        .find(|s| s.name == ROUTINE)
        .expect("the file holds the routine")
        .stages
        .iter()
        .find(|t| t.stage.kind == StageKind::Particle && t.stage.id == SOUND)
        .expect("the routine starts the sound generator");
    let position = Vec3::from_array(assets.sound_defs[&SOUND].base_position);
    assert!(
        position.distance(AUTHORED) < AUTHORED_ROUNDING,
        "{position:?}"
    );
    let (mut app, actor) = app_with_routine_actor();
    app.world_mut().entity_mut(actor).insert(assets);
    app.world_mut().write_message(SchedulerStageEvent {
        identity: Default::default(),
        actor,
        target: Some(actor),
        stage,
        scheduler: ROUTINE,
    });
    app.update();
    let emitter = only_emitter(&drain_sfx(&mut app), SOUND_EFFECT);
    let expected = position * WORLD_PARTICLE_VEL_BASIS;
    assert!(
        emitter.distance(expected) < PLACE_TOLERANCE,
        "the cue {emitter:?} must sound from {expected:?}, not from the actor"
    );
}
