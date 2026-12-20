//! Releases actor attachments at the MAPLOAD scene start (0x34 pass 1).
//!
//! The reference drops the model and model sub-objects of every present actor. The next
//! per-frame model build creates them again from the look
//! (docs/mapload-actor-attachment-map-20261216.json). The event actor flags stay.

use bevy::prelude::*;
use kuluu_snapshot::{CutsceneCue, ViewerEvent};

use crate::scheduler_runtime::{ActionAssets, ActionTarget, ActiveSchedulers};
use kuluu_render_actors::ffxi_actor_render::FfxiRenderActor;
use kuluu_render_core::snapshot::EventLog;

pub struct ActorAttachmentReleasePlugin;

impl Plugin for ActorAttachmentReleasePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            release_actor_attachments.before(crate::scheduler_runtime::release_cutscene_actors),
        );
    }
}

/// On `ActorAttachmentsReleased`, drop event routines and clear the cutscene action of every actor.
pub fn release_actor_attachments(
    events: Res<EventLog>,
    mut cursor: Local<u64>,
    mut q_scheds: Query<(Entity, &mut ActiveSchedulers)>,
    mut q_actors: Query<&mut FfxiRenderActor>,
    mut commands: Commands,
) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    let mut released = false;
    for g in (*cursor).max(first_global)..total {
        if matches!(
            &events.recent[(g - first_global) as usize],
            ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorAttachmentsReleased
            }
        ) {
            released = true;
        }
    }
    *cursor = total;
    if !released {
        return;
    }
    for (entity, mut scheds) in q_scheds.iter_mut() {
        if scheds.drop_event_routines() {
            commands
                .entity(entity)
                .remove::<(ActiveSchedulers, ActionAssets, ActionTarget)>();
        }
    }
    for mut actor in q_actors.iter_mut() {
        actor.clear_cutscene_action();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<EventLog>();
        app.add_systems(Update, release_actor_attachments);
        app
    }

    /// Without the cue, a scheduler entity keeps its component.
    #[test]
    fn frames_without_the_release_cue_keep_the_schedulers() {
        let mut app = app();
        let entity = app.world_mut().spawn(ActiveSchedulers::default()).id();
        app.update();
        assert!(app.world().entity(entity).contains::<ActiveSchedulers>());
    }

    /// The release cue strips a scheduler entity that holds no routine another cue started.
    #[test]
    fn attachments_released_strips_emptied_schedulers() {
        let mut app = app();
        let entity = app.world_mut().spawn(ActiveSchedulers::default()).id();
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorAttachmentsReleased,
            });
        app.update();
        assert!(!app.world().entity(entity).contains::<ActiveSchedulers>());
    }
}
