//! The name of an actor whose look change waited for a busy stage.
//!
//! The reference rebuilds an actor's model only while nothing holds the actor busy, so a look that
//! arrives during a busy stage waits for the stage to end. It then drops the old model, and the
//! name goes with it until the new body draws
//! (docs/finish-swing-block-and-busy-look-hold-implement-084c-w670-20261226.json).
//! [`crate::look_resolver::dispatch_look_driven_models`] holds the look and marks its release with
//! [`HeldLookAbsent`]; [`crate::scene::apply_invis_flag_system`] reads the marker.

use std::collections::HashSet;

use bevy::prelude::*;

use crate::ffxi_actor_render::{poll_load_actor_tasks, FfxiRenderRoot};
use crate::routine_colour::{RoutineActorColour, RoutineColourSystems};

/// The server ids whose new look waits for a busy stage to end.
pub type HeldLooks = HashSet<u32>;

/// A wire entity whose held look change released its old model and whose new body does not draw yet.
#[derive(Component, Debug, Clone, Copy)]
pub struct HeldLookAbsent;

/// Ends each [`HeldLookAbsent`] when the new body starts to draw.
pub struct HeldLookChangePlugin;

impl Plugin for HeldLookChangePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            end_held_look_absence
                .after(poll_load_actor_tasks)
                .after(RoutineColourSystems),
        );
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
