//! Auto-run generators that a routine Particle stage starts
//! (docs/routine-auto-run-generator-observations-20261129.json).

use super::*;
use ffxi_dat::scheduler::StageKind;

const GLOW: [u8; 4] = *b"gr10";
const GLOW_LIFE: f32 = 30.0;
const GLOW_PERIOD: f32 = 10.0;
// Many emission periods past the zero-length stage that started the generator.
const LONG_HOLD_FRAMES: u32 = 600;

// The particle spawn system followed by the stop, dampen and owner-despawn systems, in the
// order the scheduler plugin chains them.
fn auto_run_app() -> App {
    let mut app = particle_app();
    app.add_systems(
        Update,
        (
            crate::scheduler_runtime::dispatch_stop_particle_stages,
            crate::scheduler_runtime::dispatch_particle_dampen_stages,
            stop_generators_for_despawned_owners,
        )
            .chain()
            .after(spawn_particle_generators),
    );
    app
}

fn glow_def(auto_run: bool) -> ParticleGeneratorDef {
    let mut d = synthetic_attached_def();
    d.max_life_frames = GLOW_LIFE;
    d.frames_per_emission = GLOW_PERIOD;
    d.particles_per_emission = 0;
    d.auto_run = auto_run;
    d
}

fn glow_actor(app: &mut App, auto_run: bool) -> Entity {
    let skeleton = synthetic_skeleton();
    let pose = synthetic_pose(&skeleton);
    let actor = spawn_posed_actor(app, &skeleton, &pose, Vec3::ZERO);
    app.world_mut()
        .entity_mut(actor)
        .insert(synthetic_assets(glow_def(auto_run), GLOW));
    actor
}

fn stage(kind: StageKind) -> ffxi_dat::scheduler::TimedStage {
    let mut stage = particle_stage(GLOW);
    stage.stage.kind = kind;
    stage
}

// Writes `stages` in order as one update's stage messages, then runs the update.
fn write_stages(app: &mut App, actor: Entity, stages: &[StageKind]) {
    for kind in stages {
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor,
            target: None,
            stage: stage(*kind),
            scheduler: *b"s000",
        });
    }
    app.update();
}

fn advance_all(app: &mut App, frames: u32) {
    let mut sim = app.world_mut().resource_mut::<ParticleSimulator>();
    for _ in 0..frames {
        for g in sim.generators.iter_mut() {
            advance_generator(g, 1.0);
        }
    }
}

fn glows(app: &App) -> Vec<&LiveGenerator> {
    app.world()
        .resource::<ParticleSimulator>()
        .generators
        .iter()
        .filter(|g| g.origin_routine.is_some_and(|o| o.gen_id == GLOW))
        .collect()
}

fn is_emitting(g: &LiveGenerator) -> bool {
    !g.stopped && !emit_done(g)
}

#[test]
fn routine_auto_run_generator_emits_until_its_stop_stage() {
    let mut app = auto_run_app();
    let actor = glow_actor(&mut app, true);
    write_stages(&mut app, actor, &[StageKind::Particle]);
    advance_all(&mut app, LONG_HOLD_FRAMES);
    {
        let glows = glows(&app);
        let [glow] = glows.as_slice() else {
            panic!("one instance: {}", glows.len());
        };
        assert!(is_emitting(glow), "still emitting after the hold");
        assert!(
            glow.elements_emitted as f32 >= LONG_HOLD_FRAMES as f32 / GLOW_PERIOD,
            "one emission per period, not one in all: {}",
            glow.elements_emitted
        );
    }

    write_stages(&mut app, actor, &[StageKind::StopParticle]);
    advance_all(&mut app, 1);
    let emitted = glows(&app)[0].elements_emitted;
    assert!(glows(&app)
        .iter()
        .all(|g| g.stopped && !g.particles.is_empty()));
    advance_all(&mut app, GLOW_LIFE as u32 + 1);
    let glows = glows(&app);
    assert_eq!(glows[0].elements_emitted, emitted, "nothing after the stop");
    assert!(glows[0].particles.is_empty(), "live elements play out");
}

// The same zero-length stage with the auto-run bit clear is bounded by its stage window.
#[test]
fn zero_length_stage_without_the_auto_run_bit_emits_once() {
    let mut app = auto_run_app();
    let actor = glow_actor(&mut app, false);
    write_stages(&mut app, actor, &[StageKind::Particle]);
    advance_all(&mut app, LONG_HOLD_FRAMES);
    let glows = glows(&app);
    assert_eq!(glows[0].elements_emitted, 1);
    assert!(!is_emitting(glows[0]));
}

#[test]
fn restarting_an_auto_run_generator_stops_the_running_instance() {
    let mut app = auto_run_app();
    let actor = glow_actor(&mut app, true);
    write_stages(&mut app, actor, &[StageKind::Particle]);
    advance_all(&mut app, 2 * GLOW_PERIOD as u32);
    write_stages(&mut app, actor, &[StageKind::Particle]);
    let glows = glows(&app);
    assert_eq!(glows.len(), 2);
    assert!(
        glows[0].stopped && !glows[0].particles.is_empty(),
        "the old instance stops and its elements play out"
    );
    assert!(is_emitting(glows[1]), "the new instance runs");
}

// A routine that clears a generator's leftovers and restarts it in the same frame (the Waypoint
// s000 dampens gr12, then starts it) keeps the new instance. A stop written after the start
// still reaches it.
#[test]
fn stop_and_dampen_reach_only_instances_that_earlier_stages_started() {
    let mut app = auto_run_app();
    let actor = glow_actor(&mut app, true);
    write_stages(&mut app, actor, &[StageKind::Particle]);
    advance_all(&mut app, 1);
    write_stages(
        &mut app,
        actor,
        &[StageKind::ParticleDampen, StageKind::Particle],
    );
    {
        let glows = glows(&app);
        assert!(glows[0].stopped && glows[0].particles.is_empty());
        assert!(is_emitting(glows[1]), "the restarted instance survives");
    }

    write_stages(
        &mut app,
        actor,
        &[StageKind::Particle, StageKind::StopParticle],
    );
    assert!(
        glows(&app).iter().all(|g| g.stopped),
        "a later stop reaches every instance"
    );
}

#[test]
fn routine_auto_run_generator_ends_when_its_owner_despawns() {
    let mut app = auto_run_app();
    let actor = glow_actor(&mut app, true);
    write_stages(&mut app, actor, &[StageKind::Particle]);
    advance_all(&mut app, 2 * GLOW_PERIOD as u32);
    app.world_mut().entity_mut(actor).despawn();
    app.update();
    advance_all(&mut app, GLOW_LIFE as u32 + 1);
    let glows = glows(&app);
    assert!(glows[0].stopped && glows[0].particles.is_empty());
}

// Zone change and disconnect despawn every in-game entity: the actor and the generator's own
// mesh entity.
#[test]
fn routine_auto_run_generator_ends_on_zone_change() {
    let mut app = auto_run_app();
    let actor = glow_actor(&mut app, true);
    app.world_mut().entity_mut(actor).insert(InGameEntity);
    write_stages(&mut app, actor, &[StageKind::Particle]);
    advance_all(&mut app, 2 * GLOW_PERIOD as u32);
    let in_game: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<InGameEntity>>()
        .iter(app.world())
        .collect();
    for entity in in_game {
        // Despawning the actor takes its children with it.
        if let Ok(entity) = app.world_mut().get_entity_mut(entity) {
            entity.despawn();
        }
    }
    app.update();
    advance_all(&mut app, GLOW_LIFE as u32 + 1);
    let glows = glows(&app);
    assert!(glows[0].stopped && glows[0].particles.is_empty());
}

// A dead mob whose entity the server ended draws no routine effect, whether or not its model
// has an auto-run state (the glass sphere of model 298 is routine effects only).
#[test]
fn a_disappeared_mob_clears_its_routine_effects() {
    use kuluu_render_actors::corpse_fade::{ActorDespawnSequence, DespawnPhase};
    let mut app = auto_run_app();
    app.add_systems(Update, clear_routine_effects_of_disappeared_owners);
    let actor = glow_actor(&mut app, false);
    app.world_mut()
        .entity_mut(actor)
        .insert(kuluu_render_actors::despawn_sequence::SeenAlive);
    write_stages(&mut app, actor, &[StageKind::Particle]);
    advance_all(&mut app, 2);
    let set_phase = |app: &mut App, phase| {
        app.world_mut()
            .entity_mut(actor)
            .insert(ActorDespawnSequence {
                elapsed: 0.0,
                phase,
            });
        app.update();
    };
    set_phase(&mut app, DespawnPhase::Gone);
    assert!(
        glows(&app).iter().any(|g| !g.particles.is_empty()),
        "the sphere stays through Gone"
    );
    set_phase(&mut app, DespawnPhase::Disappeared);
    assert!(glows(&app)
        .iter()
        .all(|g| g.stopped && g.particles.is_empty()));
}

// The server reports a dynamic mob dead with `DISAPPEAR` for a moment before its real spawn. The
// generators that its init routine started in that moment stay, as the reference keeps them.
#[test]
fn a_mob_born_disappeared_keeps_its_routine_effects() {
    use kuluu_render_actors::corpse_fade::{ActorDespawnSequence, DespawnPhase};
    let mut app = auto_run_app();
    app.add_systems(Update, clear_routine_effects_of_disappeared_owners);
    let actor = glow_actor(&mut app, false);
    write_stages(&mut app, actor, &[StageKind::Particle]);
    advance_all(&mut app, 2);
    app.world_mut()
        .entity_mut(actor)
        .insert(ActorDespawnSequence {
            elapsed: 0.0,
            phase: DespawnPhase::Disappeared,
        });
    app.update();
    assert!(
        glows(&app)
            .iter()
            .any(|g| !g.stopped && !g.particles.is_empty()),
        "the generators survive the placeholder state"
    );
}

// An in-place model change releases the old actor: the generators its routines started end,
// although the tracked entity that owns them lives on, and its old assets go.
#[test]
fn a_changed_model_releases_the_old_models_routine_effects() {
    use kuluu_render_actors::ffxi_actor_render::LookChangeAbsent;
    let mut app = auto_run_app();
    app.add_systems(Update, release_effects_of_changed_models);
    let actor = glow_actor(&mut app, false);
    write_stages(&mut app, actor, &[StageKind::Particle]);
    advance_all(&mut app, 2);
    assert!(glows(&app).iter().any(|g| !g.particles.is_empty()));
    app.world_mut().entity_mut(actor).insert(LookChangeAbsent);
    app.update();
    assert!(glows(&app)
        .iter()
        .all(|g| g.stopped && g.particles.is_empty()));
    assert!(!app.world().entity(actor).contains::<ActionAssets>());
}

// A pop tears the actor down, so the elements its routines started go with it and the rebuilt
// actor's routines start their own, instead of adding one more copy on each pop.
#[test]
fn a_popped_actor_releases_its_routine_effects_each_time() {
    use kuluu_render_actors::ffxi_actor_render::PopTeardown;
    let mut app = auto_run_app();
    app.add_systems(Update, release_effects_of_popped_actors);
    let actor = glow_actor(&mut app, false);
    for _ in 0..2 {
        write_stages(&mut app, actor, &[StageKind::Particle]);
        advance_all(&mut app, 2);
        assert_eq!(
            glows(&app)
                .iter()
                .filter(|g| !g.particles.is_empty())
                .count(),
            1
        );
        app.world_mut().entity_mut(actor).insert(PopTeardown);
        app.update();
        assert!(glows(&app)
            .iter()
            .all(|g| g.stopped && g.particles.is_empty()));
        assert!(!app.world().entity(actor).contains::<PopTeardown>());
        assert!(app.world().entity(actor).contains::<ActionAssets>());
    }
}

// Zone 31 event 15 starts the haze `gds0` on an actor that only the event shows. When the event is
// released, the reference drops the generator and its ten elements together
// (docs/event-generator-release-paired-implement-084c-w736-20261226.json).
#[test]
fn a_released_event_actor_loses_its_routines_and_their_effects() {
    use kuluu_render_actors::cutscene_actor_state::EventActorReleased;
    let mut app = auto_run_app();
    app.add_systems(Update, release_effects_of_released_event_actors);
    let actor = glow_actor(&mut app, true);
    let other = glow_actor(&mut app, true);
    for owner in [actor, other] {
        write_stages(&mut app, owner, &[StageKind::Particle]);
    }
    advance_all(&mut app, 2 * GLOW_PERIOD as u32);
    app.world_mut().entity_mut(actor).insert(EventActorReleased);
    app.update();
    for glow in glows(&app) {
        let released = glow.origin_routine.is_some_and(|o| o.owner == actor);
        assert_eq!(glow.stopped, released);
        assert_eq!(glow.particles.is_empty(), released);
    }
    let actor = app.world().entity(actor);
    assert!(!actor.contains::<EventActorReleased>());
    assert!(!actor.contains::<ActionAssets>());
}

#[test]
fn a_zone_change_clears_the_old_zones_effects_and_keeps_the_players_own() {
    use kuluu_render_core::snapshot::EventLog;
    const PLAYER_ID: u32 = 7;
    let mut app = auto_run_app();
    app.init_resource::<EventLog>()
        .add_systems(Update, clear_routine_effects_on_zone_change);
    let mut table = kuluu_render_core::entity_table::EntityTable::default();
    table.set_self_id(Some(PLAYER_ID));
    app.insert_resource(table);
    let player = glow_actor(&mut app, true);
    app.world_mut()
        .entity_mut(player)
        .insert(kuluu_render_core::components::WorldEntity {
            id: PLAYER_ID,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Pc,
        });
    let npc = glow_actor(&mut app, true);
    for owner in [player, npc] {
        write_stages(&mut app, owner, &[StageKind::Particle]);
    }
    advance_all(&mut app, 2 * GLOW_PERIOD as u32);
    let leave_zone = |app: &mut App| {
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ZoneChanged {
                from: Some(31),
                to: 230,
            });
        app.update();
    };
    leave_zone(&mut app);
    for glow in glows(&app) {
        let old_zone = glow.origin_routine.is_some_and(|o| o.owner == npc);
        assert_eq!(glow.stopped && glow.particles.is_empty(), old_zone);
    }

    let stages: Vec<usize> = glows(&app).iter().filter_map(|g| g.start_stage).collect();
    app.world_mut()
        .resource_mut::<ParticleSimulator>()
        .event_stages
        .extend(stages);
    leave_zone(&mut app);
    assert!(
        glows(&app)
            .iter()
            .all(|g| g.stopped && g.particles.is_empty()),
        "an event's effect on the player goes too"
    );
}

// The Strange Apparatus screen `yaz1` (routine `mntr`): a continuous template of life 450 on a
// stage of duration 50 (docs/routine-particle-window-census-implement-084c-w525-20261225.json).
#[test]
fn a_continuous_stage_generator_replaces_its_element_after_the_stage_ends() {
    const STAGE_DURATION: u16 = 50;
    let mut screen = def(450.0, 50.0, 0);
    screen.continuous = true;
    let window = routine_emit_window(&screen, STAGE_DURATION);
    assert_eq!(window, 0.0, "the source window, not the stage duration");
    let mut g = live(screen, window);
    for _ in 0..300 {
        advance_generator(&mut g, 2.0);
    }
    assert_eq!(g.elements_emitted, 2);
    assert_eq!(g.particles.len(), 1);
    assert!(g.particles[0].age_frames < 200.0);
}
