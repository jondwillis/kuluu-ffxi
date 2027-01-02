//! The stage consumers of the routine scheduler, one plugin for each kind of output, and the
//! order they run in.

use bevy::prelude::*;
use kuluu_render_actors::combat_stance::{ground_remote_movers_system, predict_entities_system};
use kuluu_render_actors::ffxi_actor_render::SelfKnockback;
use kuluu_render_actors::rotation_drives::SelfAuthoredHeading;
use kuluu_render_actors::routine_colour::{self, RoutineColourSystems};
use kuluu_render_actors::routine_overlay::{self, RoutineOverlaySystems};
use kuluu_render_gfx::distortion_pass::ActiveDistortion;

use super::body_stage::{apply_body_stages, end_forced_steps};
use super::scene_sound::{dispatch_scene_sound_stages, SceneSoundSlots};
use super::{
    collect_knockback_hits, dispatch_actor_camera_stages, dispatch_animation_mode_stages,
    dispatch_damage_callback_stages, dispatch_flinch_stages, dispatch_knockback_stages,
    dispatch_motion_stages, dispatch_particle_dampen_stages, dispatch_sound_dampen_stages,
    dispatch_sound_stages, dispatch_stop_particle_stages, fire_queued_camera_routes,
    hold_orientations_from_stages, poll_action_dat_tasks, queue_turns_from_stages,
    settle_dead_from_action, spawn_actor_rotation_drives, step_pending_turns, sync_actor_airborne,
    tick_active_schedulers, tick_actor_rotation_drives, tick_knockbacks, BellSounds,
    PendingKnockbacks,
};
use crate::audio::{SceneSoundStop, SfxEvent};
use crate::cutscene_camera::{advance_cutscene_camera_task, mark_actor_camera_driver};
use crate::particle_sim;

/// The steps of a routine frame in `Update`, chained by [`configure_routine_stage_order`]. Every
/// routine request is in place before `Clock`, so a stage is handled in the frame it is written,
/// a routine's frame 0 included. A routine that the damage callback or the counter stage starts
/// ticks in `HitChildren` or `TargetChildren`, so the steps after it see its frame 0 in that
/// frame. A step whose plugin is left out keeps the order of the others.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoutineStageSet {
    /// Advances each routine once and writes its due stages.
    Clock,
    /// Starts and stops routines on their own actor, before another step reads what still runs.
    Control,
    /// The damage callback, which starts the reaction of the struck actor.
    DamageCallback,
    /// The first tick of the reaction routines.
    HitChildren,
    /// Runs the linked routines of target stages on the target, and the counter routines.
    TargetRoutines,
    /// The first tick of the counter routines.
    TargetChildren,
    /// The links of the routines that `TargetRoutines` started, and their first tick.
    NestedLinks,
    /// Starts, stops and dampens generators.
    Particles,
    /// Requests the routines of spell effect stages.
    SpellEffects,
    /// Ends the generators of ended owners, then moves and draws the live ones.
    ParticleUpdate,
    Sounds,
    Motions,
    /// Knock-back and flinch.
    HitReactions,
    /// Selects the clip family that later motion ids of the actor resolve against.
    AnimationModes,
    /// The camera switches of event routines.
    ActorCamera,
    /// Collects the authored orientation holds, turns and rotations.
    Facing,
}

/// The one ordering of [`RoutineStageSet`]. Each plugin that fills a step calls it.
pub fn configure_routine_stage_order(app: &mut App) {
    app.configure_sets(
        Update,
        (
            RoutineStageSet::Clock,
            RoutineStageSet::Control,
            RoutineStageSet::DamageCallback,
            RoutineStageSet::HitChildren,
            RoutineStageSet::TargetRoutines,
            RoutineStageSet::TargetChildren,
            RoutineStageSet::NestedLinks,
            RoutineStageSet::Particles,
            RoutineStageSet::SpellEffects,
            RoutineStageSet::ParticleUpdate,
            RoutineStageSet::Sounds,
            RoutineStageSet::Motions,
            RoutineStageSet::HitReactions,
            RoutineStageSet::AnimationModes,
            RoutineStageSet::ActorCamera,
            RoutineStageSet::Facing,
        )
            .chain(),
    );
}

/// A stage consumer that play depends on. A missing one leaves an actor that does not act, a
/// player that no hit moves, an event camera that never starts, or a summoned actor that stays
/// invisible because no stage fades it in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequiredConsumer {
    Motions,
    HitReactions,
    CameraTasks,
    BodyColour,
}

impl RequiredConsumer {
    const ALL: [Self; 4] = [
        Self::Motions,
        Self::HitReactions,
        Self::CameraTasks,
        Self::BodyColour,
    ];
}

#[derive(Resource, Default)]
struct RequiredConsumers(Vec<RequiredConsumer>);

/// Records that the calling plugin handles the stages of `consumer`. A plugin that replaces a
/// baseline consumer calls it in its `build`.
///
/// # Panics
///
/// When another plugin already handles them, because each stage is handled once.
pub fn claim_required_consumer(app: &mut App, consumer: RequiredConsumer) {
    let mut claimed = app.world_mut().get_resource_or_init::<RequiredConsumers>();
    assert!(
        !claimed.0.contains(&consumer),
        "two plugins handle the {consumer:?} stages of the routine scheduler; disable one"
    );
    claimed.0.push(consumer);
}

/// Stops an app whose composition leaves out a [`RequiredConsumer`].
pub(super) fn assert_required_consumers(app: &App) {
    let claimed = app.world().get_resource::<RequiredConsumers>();
    let missing: Vec<RequiredConsumer> = RequiredConsumer::ALL
        .into_iter()
        .filter(|consumer| !claimed.is_some_and(|claimed| claimed.0.contains(consumer)))
        .collect();
    assert!(
        missing.is_empty(),
        "SchedulerRuntimePlugin has no plugin for the stages {missing:?}; \
         add SchedulerPlugins or a replacement that calls claim_required_consumer"
    );
}

/// Draws the generators that routine stages start, and stops and dampens them. Generators that
/// carry a sound play it from here too. The simulator itself stays with
/// [`super::SchedulerRuntimePlugin`], because the end of a routine clears it.
pub struct RoutineParticlePlugin;

/// Marks an app that already ends generator voices at a dampen stage.
#[derive(Resource)]
struct SoundDampenAdded;

/// Ends a generator's voices at its dampen stage. The particle and the sound consumers each start
/// generator voices, so either one adds this, once.
fn add_sound_dampen(app: &mut App) {
    if app.world().contains_resource::<SoundDampenAdded>() {
        return;
    }
    app.insert_resource(SoundDampenAdded).add_systems(
        Update,
        dispatch_sound_dampen_stages
            .in_set(RoutineStageSet::Sounds)
            .before(dispatch_sound_stages),
    );
}

impl Plugin for RoutineParticlePlugin {
    fn build(&self, app: &mut App) {
        configure_routine_stage_order(app);
        add_sound_dampen(app);
        app.add_message::<SfxEvent>();
        // A haze field is armed while its generator runs, so the resource must exist first. The
        // render world gets its own copy from DistortionPassPlugin.
        app.init_resource::<ActiveDistortion>();
        app.add_systems(
            Update,
            (
                (
                    particle_sim::spawn_actor_auto_run_particles,
                    particle_sim::spawn_particle_generators,
                    dispatch_stop_particle_stages,
                    dispatch_particle_dampen_stages,
                )
                    .chain()
                    .in_set(RoutineStageSet::Particles),
                (
                    particle_sim::stop_generators_for_despawned_owners,
                    particle_sim::clear_routine_effects_of_disappeared_owners,
                    particle_sim::hide_effects_of_actorless_records,
                    particle_sim::track_attached_origins,
                    particle_sim::tick_particle_simulator,
                    particle_sim::apply_visible_shares,
                    particle_sim::sync_particle_meshes,
                    particle_sim::request_visible_shares,
                )
                    .chain()
                    .in_set(RoutineStageSet::ParticleUpdate),
                // The screen flash comes from the generators this frame placed.
                (
                    particle_sim::attach_particle_mesh_parts,
                    particle_sim::attach_particle_element_draws,
                    particle_sim::accumulate_screen_flash,
                )
                    .after(particle_sim::sync_particle_meshes),
            ),
        );
        app.add_systems(
            PostUpdate,
            particle_sim::ride_camera_with_view_space_meshes
                .before(bevy::transform::TransformSystems::Propagate),
        );
    }
}

/// Plays the sound stages, and ends the voices of dampened generators.
pub struct RoutineSoundPlugin;

impl Plugin for RoutineSoundPlugin {
    fn build(&self, app: &mut App) {
        configure_routine_stage_order(app);
        add_sound_dampen(app);
        app.add_message::<SfxEvent>()
            .add_message::<SceneSoundStop>()
            .init_resource::<BellSounds>()
            .init_resource::<SceneSoundSlots>()
            .add_systems(
                Update,
                (dispatch_sound_stages, dispatch_scene_sound_stages)
                    .chain()
                    .in_set(RoutineStageSet::Sounds),
            );
    }
}

/// Plays the clips of motion stages, and turns the actor as the stages author it.
///
/// The original order of the authored turns against its walker is not read, so the order here is
/// this project's policy:
/// 1. The airborne gate runs before the systems that read it, because a knock-back blocks a turn.
/// 2. The angle of a rotation drive replaces the angle of a queued turn, because a running
///    rotation task owns the actor's orientation.
/// 3. Both run after prediction and grounding, so the wire copy does not replace an authored
///    heading in the same frame.
/// 4. All of it is in `Update`, after the local walker in `FixedUpdate`. The walker takes the
///    heading on its next tick, and travel by the player then turns the actor over it
///    ([`SelfAuthoredHeading`]).
pub struct RoutineMotionPlugin;

impl Plugin for RoutineMotionPlugin {
    fn build(&self, app: &mut App) {
        claim_required_consumer(app, RequiredConsumer::Motions);
        configure_routine_stage_order(app);
        app.init_resource::<SelfAuthoredHeading>();
        app.add_systems(
            Update,
            (
                dispatch_motion_stages.in_set(RoutineStageSet::Motions),
                dispatch_animation_mode_stages.in_set(RoutineStageSet::AnimationModes),
                (apply_body_stages, end_forced_steps)
                    .chain()
                    .after(RoutineStageSet::Particles),
                (
                    hold_orientations_from_stages,
                    spawn_actor_rotation_drives,
                    queue_turns_from_stages,
                )
                    .chain()
                    .in_set(RoutineStageSet::Facing),
                (
                    sync_actor_airborne,
                    step_pending_turns,
                    tick_actor_rotation_drives,
                )
                    .chain()
                    .after(predict_entities_system)
                    .after(ground_remote_movers_system)
                    .after(RoutineStageSet::Facing),
            ),
        );
    }
}

/// Knock-back, flinch and the damage callback, which starts the reaction of the struck actor and
/// settles a death that waits for the hit.
pub struct RoutineHitPlugin;

impl Plugin for RoutineHitPlugin {
    fn build(&self, app: &mut App) {
        claim_required_consumer(app, RequiredConsumer::HitReactions);
        configure_routine_stage_order(app);
        app.init_resource::<PendingKnockbacks>()
            .init_resource::<SelfKnockback>()
            .add_systems(
                Update,
                dispatch_damage_callback_stages.in_set(RoutineStageSet::DamageCallback),
            )
            .add_systems(
                Update,
                (
                    collect_knockback_hits,
                    dispatch_knockback_stages,
                    dispatch_flinch_stages,
                    tick_knockbacks,
                    settle_dead_from_action,
                )
                    .chain()
                    .in_set(RoutineStageSet::HitReactions),
            );
    }
}

/// Starts the queued camera routes and applies the camera switches of event routines. The tasks
/// themselves stay with [`super::SchedulerRuntimePlugin`], which queues them.
pub struct RoutineCameraPlugin;

impl Plugin for RoutineCameraPlugin {
    fn build(&self, app: &mut App) {
        claim_required_consumer(app, RequiredConsumer::CameraTasks);
        configure_routine_stage_order(app);
        app.add_systems(
            Update,
            (
                fire_queued_camera_routes
                    .after(poll_action_dat_tasks)
                    .before(advance_cutscene_camera_task)
                    .before(tick_active_schedulers),
                (dispatch_actor_camera_stages, mark_actor_camera_driver)
                    .chain()
                    .in_set(RoutineStageSet::ActorCamera),
            ),
        );
    }
}

/// The colour tasks and body overlays of routine stages.
pub struct RoutineTintPlugin;

impl Plugin for RoutineTintPlugin {
    fn build(&self, app: &mut App) {
        claim_required_consumer(app, RequiredConsumer::BodyColour);
        // The actor fade composition runs after the colour tasks, so a stage and its first draw
        // share a frame.
        app.add_systems(
            Update,
            (
                routine_colour::dispatch_routine_colour_stages,
                routine_colour::tick_routine_colour,
                routine_colour::clear_revived_routine_colour,
            )
                .chain()
                .in_set(RoutineColourSystems)
                .after(tick_active_schedulers),
        );
        // The overlay stages read the colour locks that this frame's colour dispatch placed.
        app.add_systems(
            Update,
            (
                routine_overlay::dispatch_routine_overlay_stages
                    .after(routine_colour::dispatch_routine_colour_stages)
                    .before(routine_colour::tick_routine_colour),
                routine_overlay::tick_routine_overlay,
                routine_overlay::apply_routine_overlays,
            )
                .chain()
                .in_set(RoutineOverlaySystems)
                .after(tick_active_schedulers),
        );
    }
}
