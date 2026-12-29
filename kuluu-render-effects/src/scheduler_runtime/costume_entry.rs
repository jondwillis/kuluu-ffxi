//! The entry routine of a costume.
//!
//! A player who takes a costume starts [`COSTUME_ENTRY_ROUTINE`] of the new model on the first
//! frame that model is ready. Taking the costume off starts nothing. Read in
//! docs/action-finish-unready-target-static-implement-2d89-w218-20261229.json.

use super::*;
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_actors::ffxi_actor_render::{
    poll_load_actor_tasks, ActorLookPublished, FfxiRenderActor,
};
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_core::snapshot::SceneState;

#[cfg(not(target_arch = "wasm32"))]
const COSTUME_ENTRY_ROUTINE: [u8; 4] = *b"hen0";

/// Starts the entry routine of each costume a player takes. Needs [`SchedulerRuntimePlugin`].
/// The wasm build has no routine cache, so there the plugin does nothing.
pub struct CostumeEntryPlugin;

impl Plugin for CostumeEntryPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        app.add_message::<ActorLookPublished>().add_systems(
            Update,
            start_costume_entries
                .after(poll_load_actor_tasks)
                .before(tick_active_schedulers),
        );
        #[cfg(target_arch = "wasm32")]
        let _ = app;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn start_costume_entries(
    scene: Res<SceneState>,
    mut published: MessageReader<ActorLookPublished>,
    global: Option<Res<GlobalEffectDir>>,
    q_world: Query<&WorldEntity>,
    q_actors: Query<&FfxiRenderActor>,
    mut entered: Local<HashMap<u32, u16>>,
    mut commands: Commands,
) {
    if scene.dirty {
        let worn: HashMap<u32, Option<u16>> = scene
            .snapshot
            .entities
            .iter()
            .map(|wire| (wire.id, wire.costume))
            .collect();
        entered.retain(|id, costume| worn.get(id).copied().flatten() == Some(*costume));
    }
    for look in published.read() {
        let Ok(world) = q_world.get(look.wire_entity) else {
            continue;
        };
        let costume = scene
            .snapshot
            .entities
            .iter()
            .find(|wire| wire.id == world.id)
            .and_then(|wire| wire.costume);
        let Some(costume) = costume else {
            continue;
        };
        // A rebuild of the same costume, such as a size change, is no new entry.
        if entered.insert(world.id, costume) == Some(costume) {
            continue;
        }
        let Ok(actor) = q_actors.get(look.actor_root) else {
            continue;
        };
        let mut lookup = RoutineLookup::new().with_actor(actor.routines());
        if let Some(global) = global.as_deref() {
            lookup = lookup.with_dat(&global.schedulers);
        }
        if let Some(active) = ActiveScheduler::model_task_graph(&lookup, &COSTUME_ENTRY_ROUTINE) {
            let active = active
                .with_target(Some(look.wire_entity))
                .with_assets(actor.action_assets_arc())
                .with_model_root(look.actor_root);
            enqueue_routine(&mut commands, look.wire_entity, active);
        }
    }
}

#[cfg(test)]
#[path = "costume_entry_tests.rs"]
mod tests;
