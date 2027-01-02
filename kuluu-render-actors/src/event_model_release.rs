//! Event opcode 0xAB case 0x11: every actor but the own player fades in again after the event.
//!
//! The reference deletes the actor models on the first frame after the event and builds up to
//! 50 of them again in the same frame, so each one starts its new-model ramp at zero
//! (docs/charts/npc-event-opcodes-stepped-over.md, "0xAB case 0x11: model release"). Kuluu keeps
//! the models and restarts the ramp, so an idle motion runs on where the reference starts it again.
//! Furnishings keep their models there. They carry no [`WorldEntity`] here.

use bevy::prelude::*;
use kuluu_snapshot::{CutsceneCue, ViewerEvent};

use crate::actor_arrival::{ActorArrivalSystems, WholeActorFade, WholeActorFadeKind};
use crate::ffxi_actor_render::FfxiRenderRoot;
use kuluu_render_core::components::{IsSelf, WorldEntity};
use kuluu_render_core::graphics_settings::GraphicsSettings;
use kuluu_render_core::snapshot::EventLog;
use kuluu_render_gfx::graphics::enhanced::EnhancedGraphicsOwners;

/// Reads the event stream in order. The request waits for the event end, and a zone change
/// drops it with the actors it names.
fn restart_arrivals_after_release(
    events: Res<EventLog>,
    owners: Option<Res<EnhancedGraphicsOwners>>,
    settings: Option<Res<GraphicsSettings>>,
    mut cursor: Local<u64>,
    mut requested: Local<bool>,
    actors: Query<
        (Entity, &FfxiRenderRoot, Option<&WholeActorFade>),
        (With<WorldEntity>, Without<IsSelf>),
    >,
    mut commands: Commands,
) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    let mut release = false;
    for g in (*cursor).max(first_global)..total {
        match &events.recent[(g - first_global) as usize] {
            ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorModelsReleased,
            } => *requested = true,
            ViewerEvent::CutsceneEnded => release |= std::mem::take(&mut *requested),
            ViewerEvent::ZoneChanged { .. } | ViewerEvent::Disconnected { .. } => {
                *requested = false;
                release = false;
            }
            _ => {}
        }
    }
    *cursor = total;
    let enhanced =
        EnhancedGraphicsOwners::selects_enhanced_arrival(owners.as_deref(), settings.as_deref());
    if !release || enhanced {
        return;
    }
    for (wire, root, fade) in &actors {
        // A fade that leaves the body invisible belongs to a corpse, a mount or the zone arrival.
        let restarts = fade.is_none_or(|fade| {
            matches!(
                fade.kind,
                WholeActorFadeKind::Arrival | WholeActorFadeKind::Routine
            )
        });
        if restarts {
            commands
                .entity(wire)
                .try_remove::<WholeActorFade>()
                .try_insert(WholeActorFade {
                    elapsed: 0.0,
                    actor_root: root.0,
                    kind: WholeActorFadeKind::Arrival,
                });
        }
    }
}

pub struct EventModelReleasePlugin;

impl Plugin for EventModelReleasePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            restart_arrivals_after_release
                .run_if(resource_exists::<EventLog>)
                .after(ActorArrivalSystems),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::EntityKind;

    #[test]
    fn the_release_restarts_the_ramp_of_every_other_actor_at_the_event_end() {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .add_plugins(EventModelReleasePlugin);
        let root = app.world_mut().spawn_empty().id();
        let actor = |id| {
            let world = WorldEntity {
                id,
                act_index: 0,
                kind: EntityKind::Npc,
            };
            (world, FfxiRenderRoot(root))
        };
        let npc = app.world_mut().spawn(actor(1)).id();
        let own = app.world_mut().spawn((actor(2), IsSelf)).id();
        let corpse_fade = WholeActorFade {
            elapsed: 1.0,
            actor_root: root,
            kind: WholeActorFadeKind::Departure,
        };
        let corpse = app.world_mut().spawn((actor(3), corpse_fade)).id();
        let push = |app: &mut App, event| {
            app.world_mut().resource_mut::<EventLog>().push(event);
            app.update();
        };
        let fade = |app: &App, actor| app.world().get::<WholeActorFade>(actor).copied();

        push(&mut app, ViewerEvent::CutsceneEnded);
        assert_eq!(fade(&app, npc), None, "no request");
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorModelsReleased,
            },
        );
        assert_eq!(fade(&app, npc), None, "the event still runs");
        push(&mut app, ViewerEvent::CutsceneEnded);
        assert_eq!(
            fade(&app, npc),
            Some(WholeActorFade {
                elapsed: 0.0,
                actor_root: root,
                kind: WholeActorFadeKind::Arrival,
            })
        );
        assert_eq!(fade(&app, own), None);
        assert_eq!(fade(&app, corpse), Some(corpse_fade));
    }
}
