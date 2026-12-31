//! The routine scheduler with and without its optional consumers: which plugin handles each
//! stage, and what a composition that leaves one out still does.

use super::*;
use crate::audio::{SfxEvent, SfxStop};
use crate::scheduler_runtime::{
    claim_required_consumer, ActiveScheduler, ActiveSchedulers, CutsceneMotionDone,
    RequiredConsumer, RoutineCameraPlugin, RoutineHitPlugin, RoutineMotionPlugin,
    RoutineParticlePlugin, RoutineSoundPlugin, RoutineTintPlugin, SchedulerPlugins,
    SchedulerStageEvent,
};
use bevy::app::PluginGroupBuilder;
use bevy::ecs::message::Messages;
use ffxi_dat::scheduler::{AnimModeSlot, AnimationMode, Scheduler, StageKind, TimedStage};
use kuluu_render_actors::ffxi_actor_render::{ActorAnimModes, FfxiRenderActor};
use kuluu_render_core::snapshot::EventLog;

const GLOW: [u8; 4] = *b"gr10";
const SEP: [u8; 4] = *b"0303";
const SE_ID: u32 = 3037;
const ROUTINE: [u8; 4] = *b"rout";
const ANIM_VARIANT: u8 = 3;
const EVENT_ACTOR: kuluu_snapshot::CutsceneActor =
    kuluu_snapshot::CutsceneActor::Entity { server_id: 12 };
/// The routine frames of one update after the first, which advances none. Halves keep the clock
/// away from the stage frames.
const FRAMES_PER_UPDATE: f32 = 5.5;
const UPDATES: usize = 6;

/// The stage log of [`routine`] in the full composition: the update, the kind and the id.
const FULL_STAGE_LOG: [(usize, StageKind, [u8; 4]); 5] = [
    (0, StageKind::Particle, GLOW),
    (0, StageKind::SoundOnCaster, SEP),
    (
        0,
        StageKind::AnimationMode,
        ffxi_dat::scheduler::NO_STAGE_ID,
    ),
    (2, StageKind::ParticleDampen, GLOW),
    (4, StageKind::Motion, *b"idl0"),
];
/// The update that reports the end of [`routine`].
const DONE_UPDATE: usize = 4;

/// The run order of the scheduler's chained systems. The dampen stage ends a voice from the sound
/// step.
const SYSTEM_ORDER: [&str; 42] = [
    "::sync_expansion_entitlement",
    "::poll_global_effect_dir",
    "::poll_action_main_dll",
    "::dispatch_action_started",
    "::dispatch_cast_routine_started",
    "::dispatch_ranged_action_started",
    "::dispatch_melee_action_started",
    "::dispatch_death_transitions",
    "::dispatch_entity_emoted",
    "::dispatch_level_up",
    "::dispatch_cutscene_motion",
    "::poll_action_dat_tasks",
    "::fire_queued_camera_routes",
    "::tick_active_schedulers",
    "::dispatch_routine_control_stages",
    "::dispatch_damage_callback_stages",
    "::dispatch_target_routine_stages",
    "::spawn_actor_auto_run_particles",
    "::spawn_particle_generators",
    "::dispatch_stop_particle_stages",
    "::dispatch_particle_dampen_stages",
    "::dispatch_spell_effect_stages",
    "::stop_generators_for_despawned_owners",
    "::clear_routine_effects_of_disappeared_owners",
    "::hide_effects_of_actorless_records",
    "::track_attached_origins",
    "::tick_particle_simulator",
    "::sync_particle_meshes",
    "::dispatch_sound_dampen_stages",
    "::dispatch_sound_stages",
    "::dispatch_motion_stages",
    "::collect_knockback_hits",
    "::dispatch_knockback_stages",
    "::dispatch_flinch_stages",
    "::tick_knockbacks",
    "::settle_dead_from_action",
    "::dispatch_animation_mode_stages",
    "::dispatch_actor_camera_stages",
    "::mark_actor_camera_driver",
    "::hold_orientations_from_stages",
    "::spawn_actor_rotation_drives",
    "::queue_turns_from_stages",
];

/// Which optional consumers a composition holds.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Outputs {
    particles: bool,
    sounds: bool,
}

const COMPOSITIONS: [Outputs; 4] = [
    Outputs {
        particles: true,
        sounds: true,
    },
    Outputs {
        particles: true,
        sounds: false,
    },
    Outputs {
        particles: false,
        sounds: true,
    },
    Outputs {
        particles: false,
        sounds: false,
    },
];

fn plugins(outputs: Outputs) -> PluginGroupBuilder {
    let mut group = SchedulerPlugins.build();
    if !outputs.particles {
        group = group.disable::<RoutineParticlePlugin>();
    }
    if !outputs.sounds {
        group = group.disable::<RoutineSoundPlugin>();
    }
    group
}

#[derive(Resource, Default)]
struct Log {
    update: usize,
    stages: Vec<(usize, StageKind, [u8; 4])>,
    done: Vec<(usize, CutsceneMotionDone)>,
    sounds: Vec<(usize, u32)>,
    sound_stops: Vec<(usize, SfxStop)>,
}

fn record(
    mut stages: MessageReader<SchedulerStageEvent>,
    mut done: MessageReader<CutsceneMotionDone>,
    // Absent when no consumer writes it.
    sounds: Option<ResMut<Messages<SfxEvent>>>,
    mut sound_stops: MessageReader<SfxStop>,
    mut log: ResMut<Log>,
) {
    let update = log.update;
    let fired = stages.read().map(|ev| ev.stage.stage);
    log.stages
        .extend(fired.map(|stage| (update, stage.kind, stage.id)));
    log.done.extend(done.read().map(|done| (update, *done)));
    if let Some(mut sounds) = sounds {
        log.sounds
            .extend(sounds.drain().map(|sound| (update, sound.se_id)));
    }
    log.sound_stops
        .extend(sound_stops.read().map(|stop| (update, *stop)));
    log.update += 1;
}

/// A headless app of `outputs`. The scheduler's other systems need a live session, so their
/// missing parameters are ignored.
fn app(outputs: Outputs) -> App {
    bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
    let mut app = App::new();
    app.set_error_handler(bevy::ecs::error::ignore);
    app.add_plugins(bevy::asset::AssetPlugin::default())
        .init_asset::<Mesh>()
        .init_asset::<Image>()
        .init_asset::<FfxiParticleMaterial>()
        .init_resource::<Time>()
        .init_resource::<EventLog>()
        .init_resource::<Log>()
        // The audio player owns this message.
        .add_message::<SfxStop>()
        .add_plugins(plugins(outputs))
        .add_systems(Last, record);
    app
}

fn stage(frame: u32, kind: StageKind, id: [u8; 4]) -> TimedStage {
    let mut stage = particle_stage(id);
    stage.frame = frame;
    stage.stage.kind = kind;
    stage
}

fn animation_mode(frame: u32) -> TimedStage {
    let mut mode = stage(
        frame,
        StageKind::AnimationMode,
        ffxi_dat::scheduler::NO_STAGE_ID,
    );
    mode.stage.animation_mode = Some(AnimationMode {
        slot: AnimModeSlot::Battle,
        variant: ANIM_VARIANT.into(),
    });
    mode
}

/// A routine with a stage for each kind of consumer, whose end an event waits for.
fn routine() -> ActiveScheduler {
    let mut routine = ActiveScheduler::from_scheduler(&Scheduler {
        name: ROUTINE,
        stages: vec![
            stage(0, StageKind::Particle, GLOW),
            stage(0, StageKind::SoundOnCaster, SEP),
            animation_mode(0),
            stage(10, StageKind::ParticleDampen, GLOW),
            stage(20, StageKind::Motion, *b"idl0"),
        ],
    });
    routine.cutscene_motion_actor = Some(EVENT_ACTOR);
    routine
}

/// An actor whose files hold an endless generator and a sound, and that runs `running`.
fn actor(app: &mut App, running: ActiveSchedulers) -> Entity {
    let mut glow = synthetic_attached_def();
    glow.auto_run = true;
    let mut assets = synthetic_assets(glow, GLOW);
    let mut body = [0u8; 12];
    body[8..].copy_from_slice(&SE_ID.to_le_bytes());
    assets
        .seps
        .insert(SEP, ffxi_dat::sep::Sep::parse(SEP, &body).unwrap());
    let skeleton = synthetic_skeleton();
    let pose = synthetic_pose(&skeleton);
    let actor = spawn_posed_actor(app, &skeleton, &pose, Vec3::ZERO);
    app.world_mut().entity_mut(actor).insert((assets, running));
    actor
}

/// Runs the insertion update, which advances no time, or a later one.
fn step(app: &mut App) {
    let frames = if app.world().resource::<Log>().update == 0 {
        0.0
    } else {
        FRAMES_PER_UPDATE
    };
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(
            frames / crate::scheduler_runtime::ROUTINE_FPS,
        ));
    app.update();
}

fn log(app: &App) -> &Log {
    app.world().resource::<Log>()
}

/// How many generators of the routine still emit.
fn emitting(app: &App) -> usize {
    app.world()
        .resource::<ParticleSimulator>()
        .generators
        .iter()
        .filter(|g| g.origin_routine.is_some_and(|o| o.gen_id == GLOW) && !g.stopped)
        .count()
}

fn battle_mode() -> ActorAnimModes {
    let mut modes = ActorAnimModes::default();
    modes.set(AnimModeSlot::Battle, ANIM_VARIANT);
    modes
}

fn modes_of(app: &mut App) -> ActorAnimModes {
    app.world_mut()
        .query::<&FfxiRenderActor>()
        .single(app.world())
        .unwrap()
        .anim_modes()
}

fn leave_zone(app: &mut App) {
    app.world_mut()
        .resource_mut::<EventLog>()
        .push(kuluu_snapshot::ViewerEvent::ZoneChanged {
            from: Some(31),
            to: 230,
        });
}

#[test]
fn every_composition_keeps_the_clock_the_motions_and_the_completion() {
    for outputs in COMPOSITIONS {
        let mut app = app(outputs);
        let owner = actor(&mut app, ActiveSchedulers::one(routine()));
        step(&mut app);
        assert_eq!(modes_of(&mut app), battle_mode(), "frame 0 in {outputs:?}");
        assert_eq!(
            emitting(&app),
            usize::from(outputs.particles),
            "{outputs:?}"
        );
        for _ in 1..UPDATES {
            step(&mut app);
        }
        let log = log(&app);
        assert_eq!(log.stages, FULL_STAGE_LOG, "{outputs:?}");
        assert_eq!(
            log.done,
            [(
                DONE_UPDATE,
                CutsceneMotionDone {
                    actor: EVENT_ACTOR,
                    key: ROUTINE,
                }
            )],
            "{outputs:?}"
        );
        assert_eq!(emitting(&app), 0, "the dampen stage ends the generator");
        if outputs.sounds {
            assert_eq!(log.sounds, [(0, SE_ID)], "{outputs:?}");
        } else {
            assert!(log.sounds.is_empty(), "{outputs:?}");
        }
        // Either consumer can start a generator voice, so either one ends it at the dampen.
        if outputs.sounds || outputs.particles {
            let [(2, stop)] = log.sound_stops[..] else {
                panic!("one voice end: {:?} in {outputs:?}", log.sound_stops);
            };
            assert_eq!((stop.0.owner, stop.0.generator), (owner, GLOW));
        } else {
            assert!(log.sound_stops.is_empty(), "{outputs:?}");
        }
    }
}

#[test]
fn a_stop_stage_ends_the_named_routine_in_every_composition() {
    const STOPPED: [u8; 4] = *b"loop";
    for outputs in COMPOSITIONS {
        let mut app = app(outputs);
        let mut running = ActiveSchedulers::one(ActiveScheduler::from_scheduler(&Scheduler {
            name: STOPPED,
            stages: vec![animation_mode(0), stage(20, StageKind::Motion, *b"idl0")],
        }));
        running.push(ActiveScheduler::from_scheduler(&Scheduler {
            name: *b"ends",
            stages: vec![stage(10, StageKind::StopRoutine, STOPPED)],
        }));
        actor(&mut app, running);
        for _ in 0..UPDATES {
            step(&mut app);
        }
        assert_eq!(
            log(&app).stages,
            [
                (
                    0,
                    StageKind::AnimationMode,
                    ffxi_dat::scheduler::NO_STAGE_ID
                ),
                (2, StageKind::StopRoutine, STOPPED),
            ],
            "{outputs:?}"
        );
    }
}

#[test]
fn a_despawned_owner_leaves_no_stage_generator_or_report() {
    for outputs in COMPOSITIONS {
        let mut app = app(outputs);
        let owner = actor(&mut app, ActiveSchedulers::one(routine()));
        step(&mut app);
        app.world_mut().entity_mut(owner).despawn();
        for _ in 1..UPDATES {
            step(&mut app);
        }
        assert_eq!(log(&app).stages, FULL_STAGE_LOG[..3], "{outputs:?}");
        assert!(log(&app).done.is_empty(), "{outputs:?}");
        assert_eq!(emitting(&app), 0, "{outputs:?}");
    }
}

#[test]
fn a_zone_change_clears_the_generators_and_keeps_the_report() {
    for outputs in COMPOSITIONS {
        let mut app = app(outputs);
        actor(&mut app, ActiveSchedulers::one(routine()));
        step(&mut app);
        leave_zone(&mut app);
        step(&mut app);
        assert_eq!(emitting(&app), 0, "{outputs:?}");
        for _ in 2..UPDATES {
            step(&mut app);
        }
        assert_eq!(log(&app).done.len(), 1, "{outputs:?}");
        assert_eq!(log(&app).stages, FULL_STAGE_LOG, "{outputs:?}");
    }
}

fn update_system_names(app: &mut App) -> Vec<String> {
    app.world_mut().schedule_scope(Update, |world, schedule| {
        schedule.initialize(world).expect("schedule builds");
        schedule
            .systems()
            .unwrap()
            .map(|(_, system)| system.name().as_string())
            .collect()
    })
}

/// The members are added in the reverse of their run order, so a missing edge shows as a wrong
/// position.
#[test]
fn the_consumers_keep_the_authored_order() {
    let mut app = App::new();
    app.add_plugins(RoutineCameraPlugin);
    app.add_plugins(RoutineHitPlugin);
    app.add_plugins(RoutineMotionPlugin);
    app.add_plugins(RoutineSoundPlugin);
    app.add_plugins(RoutineParticlePlugin);
    app.add_plugins(RoutineTintPlugin);
    app.add_plugins(crate::scheduler_runtime::SchedulerRuntimePlugin);
    let names = update_system_names(&mut app);
    let positions = SYSTEM_ORDER.map(|wanted| {
        let found: Vec<usize> = (0..names.len())
            .filter(|&at| names[at].ends_with(wanted))
            .collect();
        assert_eq!(found.len(), 1, "one owner of {wanted}");
        found[0]
    });
    for (at, pair) in positions.windows(2).enumerate() {
        assert!(
            pair[0] < pair[1],
            "{} runs before {}",
            SYSTEM_ORDER[at],
            SYSTEM_ORDER[at + 1]
        );
    }
}

#[test]
fn an_omitted_consumer_keeps_the_order_of_the_others() {
    for outputs in COMPOSITIONS {
        let mut app = App::new();
        app.add_plugins(plugins(outputs));
        let names = update_system_names(&mut app);
        let present: Vec<usize> = SYSTEM_ORDER
            .iter()
            .filter_map(|wanted| names.iter().position(|name| name.ends_with(wanted)))
            .collect();
        assert!(present.is_sorted(), "{outputs:?}");
        let omitted = |wanted: &str| !names.iter().any(|name| name.ends_with(wanted));
        assert_eq!(omitted("::spawn_particle_generators"), !outputs.particles);
        assert_eq!(omitted("::dispatch_sound_stages"), !outputs.sounds);
    }
}

#[test]
fn the_full_and_the_reduced_compositions_start() {
    for outputs in COMPOSITIONS {
        let mut app = App::new();
        app.add_plugins(plugins(outputs));
        app.finish();
    }
}

fn finish_without<T: Plugin>() {
    let mut app = App::new();
    app.add_plugins(SchedulerPlugins.build().disable::<T>());
    app.finish();
}

#[test]
#[should_panic(expected = "no plugin for the stages [Motions]")]
fn an_app_without_the_motion_consumer_does_not_start() {
    finish_without::<RoutineMotionPlugin>();
}

#[test]
#[should_panic(expected = "no plugin for the stages [HitReactions]")]
fn an_app_without_the_hit_consumer_does_not_start() {
    finish_without::<RoutineHitPlugin>();
}

#[test]
#[should_panic(expected = "no plugin for the stages [CameraTasks]")]
fn an_app_without_the_camera_consumer_does_not_start() {
    finish_without::<RoutineCameraPlugin>();
}

#[test]
#[should_panic(expected = "no plugin for the stages [BodyColour]")]
fn an_app_without_the_tint_consumer_does_not_start() {
    finish_without::<RoutineTintPlugin>();
}

struct ReplacementMotions;

impl Plugin for ReplacementMotions {
    fn build(&self, app: &mut App) {
        claim_required_consumer(app, RequiredConsumer::Motions);
    }
}

#[test]
fn a_replacement_that_claims_the_stages_lets_the_app_start() {
    let mut app = App::new();
    app.add_plugins(
        SchedulerPlugins
            .build()
            .disable::<RoutineMotionPlugin>()
            .add(ReplacementMotions),
    );
    app.finish();
}

#[test]
#[should_panic(expected = "two plugins handle the Motions stages")]
fn two_owners_of_one_stage_are_refused() {
    let mut app = App::new();
    app.add_plugins(SchedulerPlugins.build().add(ReplacementMotions));
}
