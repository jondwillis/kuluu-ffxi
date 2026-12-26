//! The name of an actor whose look change waited for a busy stage.
//!
//! The reference rebuilds an actor's model only while nothing holds the actor busy, so a look that
//! arrives during a busy stage waits for the stage to end. It then drops the old model, and the
//! name goes with it until the new body draws
//! (docs/finish-swing-block-and-busy-look-hold-implement-084c-w670-20261226.json).
//! [`crate::look_resolver::dispatch_look_driven_models`] holds the look and marks its release with
//! [`HeldLookAbsent`]; [`crate::scene::apply_invis_flag_system`] reads the marker.
//!
//! The job-change routine would fade its actor back in after the busy stage. In the reference a
//! look change ends it with the old model, and the new model's own arrival is the fade-in
//! (docs/job-change-fade-in-trigger-paired-implement-084c-w697-20261226.json). For such a routine
//! ([`restores_actor_after_hold`]) the release also ends the actor's routines and its routine
//! colour, and [`HeldLookBuild`] holds the publication of the new model.

use std::collections::HashSet;

use bevy::prelude::*;
use ffxi_dat::scheduler::{BusyHold, StageKind};
use kuluu_render_core::frame_clock::ROUTINE_FPS;

use crate::ffxi_actor_render::{poll_load_actor_tasks, FfxiRenderRoot};
use crate::look_resolver::dispatch_look_driven_models;
use crate::routine_colour::{RoutineActorColour, RoutineColourSystems};
use crate::routine_timeline::ActiveScheduler;

/// Seconds from the release of a job-change held look to the earliest publication of the new
/// model. The reference started the new model's ramp 56 routine frames after the release, in three
/// look changes measured at 30 FPS only. Why its build takes that long is not established
/// (docs/job-change-fade-in-trigger-paired-implement-084c-w697-20261226.json).
const HELD_LOOK_BUILD_SECS: f32 = 56.0 / ROUTINE_FPS;

/// Absorbs float error in accumulated frame deltas, in seconds.
const BUILD_EPSILON_SECS: f32 = 1e-4;

/// The server ids whose new look waits for a busy stage to end.
pub type HeldLooks = HashSet<u32>;

/// A wire entity whose held look change released its old model and whose new body does not draw yet.
#[derive(Component, Debug, Clone, Copy)]
pub struct HeldLookAbsent;

/// A wire entity whose new model is not published before [`HELD_LOOK_BUILD_SECS`] have passed.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct HeldLookBuild {
    /// Seconds since the release. `None` until the first update that sees it, so the time before
    /// the release does not count.
    elapsed: Option<f32>,
}

/// Whether a routine that holds its actor busy also fades that actor back in after the hold, as
/// the job-change `main` does. A swing, a cast or an ability holds its actor without one.
pub fn restores_actor_after_hold(routine: &ActiveScheduler) -> bool {
    let Some(hold_end) = routine.busy_end_frame(BusyHold::Actor) else {
        return false;
    };
    routine.stages.iter().enumerate().any(|(index, timed)| {
        routine.branches.stage_admitted(index) != Some(false)
            && timed.stage.kind == StageKind::ActorFadeOnCaster
            && timed.stage.actor_fade.is_some_and(|rgba| rgba[3] > 0)
            && timed.frame >= hold_end
    })
}

/// Ends each [`HeldLookBuild`] when its time has passed, and each [`HeldLookAbsent`] when the new
/// body starts to draw.
pub struct HeldLookChangePlugin;

impl Plugin for HeldLookChangePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            tick_held_look_build
                .after(dispatch_look_driven_models)
                .before(poll_load_actor_tasks),
        )
        .add_systems(
            Update,
            end_held_look_absence
                .after(poll_load_actor_tasks)
                .after(RoutineColourSystems),
        );
    }
}

fn tick_held_look_build(
    mut commands: Commands,
    time: Res<Time>,
    mut builds: Query<(Entity, &mut HeldLookBuild)>,
) {
    for (wire, mut build) in &mut builds {
        let elapsed = build
            .elapsed
            .map_or(0.0, |elapsed| elapsed + time.delta_secs());
        build.elapsed = Some(elapsed);
        if elapsed + BUILD_EPSILON_SECS >= HELD_LOOK_BUILD_SECS {
            commands.entity(wire).try_remove::<HeldLookBuild>();
        }
    }
}

/// A routine colour can still hide the new body after it publishes, so the name waits for both.
fn end_held_look_absence(
    mut commands: Commands,
    absent: Query<
        (Entity, Option<&RoutineActorColour>),
        (With<HeldLookAbsent>, With<FfxiRenderRoot>),
    >,
) {
    for (wire, colour) in &absent {
        if colour.is_none_or(|colour| colour.drawn_opacity() > 0.0) {
            commands.entity(wire).try_remove::<HeldLookAbsent>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_look_build_lasts_56_routine_frames_from_its_first_update() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .add_systems(Update, tick_held_look_build);
        let wire = app.world_mut().spawn(HeldLookBuild::default()).id();
        let held_after = |app: &mut App, frames: f32| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(frames / ROUTINE_FPS));
            app.update();
            app.world().get::<HeldLookBuild>(wire).is_some()
        };
        assert!(held_after(&mut app, 40.0), "the release update");
        assert!(held_after(&mut app, 55.0));
        assert!(!held_after(&mut app, 1.0));
    }

    #[test]
    fn the_name_returns_when_the_new_body_starts_to_draw() {
        let mut app = App::new();
        app.add_systems(Update, end_held_look_absence);
        let wire = app
            .world_mut()
            .spawn((HeldLookAbsent, RoutineActorColour::transparent()))
            .id();
        let absent = |app: &mut App| {
            app.update();
            app.world().get::<HeldLookAbsent>(wire).is_some()
        };
        assert!(absent(&mut app), "no new model yet");
        let root = app.world_mut().spawn_empty().id();
        app.world_mut()
            .entity_mut(wire)
            .insert(FfxiRenderRoot(root));
        assert!(absent(&mut app), "the routine still hides the body");
        app.world_mut()
            .entity_mut(wire)
            .insert(RoutineActorColour::starting([64.0; 4], [128; 4], 26, false));
        assert!(!absent(&mut app));
    }
}
