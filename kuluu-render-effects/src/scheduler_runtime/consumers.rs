//! The stage consumers of the routine scheduler, one plugin for each kind of output, and the
//! order they run in.

use bevy::prelude::*;

/// The steps of a routine frame in `Update`, chained by [`configure_routine_stage_order`]. Every
/// routine request is in place before `Clock`, so a stage is handled in the frame it is written,
/// a routine's frame 0 included. A step whose plugin is left out keeps the order of the others.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoutineStageSet {
    /// Advances each routine once and writes its due stages.
    Clock,
    /// Starts and stops routines on their own actor, before another step reads what still runs.
    Control,
    /// Starts, stops and dampens generators.
    Particles,
    /// Requests the routines of spell effect stages.
    SpellEffects,
    /// Ends the generators of ended owners, then moves and draws the live ones.
    ParticleUpdate,
    Sounds,
    Motions,
    /// Knock-back, flinch and the damage callback.
    HitReactions,
    /// Runs the linked routines of target stages on the target.
    TargetRoutines,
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
            RoutineStageSet::Particles,
            RoutineStageSet::SpellEffects,
            RoutineStageSet::ParticleUpdate,
            RoutineStageSet::Sounds,
            RoutineStageSet::Motions,
            RoutineStageSet::HitReactions,
            RoutineStageSet::TargetRoutines,
            RoutineStageSet::AnimationModes,
            RoutineStageSet::ActorCamera,
            RoutineStageSet::Facing,
        )
            .chain(),
    );
}
