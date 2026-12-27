//! The work routine of an NPC, such as a guild worker who hammers, saws or writes.
//!
//! An actor created in [`actor_state::WORK_STANCE`] repeats its model's
//! [`actor_state::WORK_ROUTINE`]. Another stance stops the routine, and a live change to the work
//! stance does not start it. Observed in
//! docs/guild-npc-work-animation-paired-implement-d433-w225-20261227.json.

use super::*;
#[cfg(not(target_arch = "wasm32"))]
use ffxi_actor::actor_state::{INVISIBLE_STATUS, WORK_ROUTINE, WORK_STANCE};
#[cfg(not(target_arch = "wasm32"))]
use kuluu_render_actors::ffxi_actor_render::FfxiRenderActor;

/// Repeats the work routine of each NPC, mob or pet that was created in the work stance.
/// Needs [`SchedulerRuntimePlugin`]. The wasm build has no routine cache, so there the plugin
/// does nothing.
pub struct WorkRoutinePlugin;

impl Plugin for WorkRoutinePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(Update, repeat_work_routines.before(tick_active_schedulers));
        #[cfg(target_arch = "wasm32")]
        let _ = app;
    }
}

/// Whether the actor built as `root` still does the work it was created with.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy)]
struct Worker {
    root: Entity,
    works: bool,
}

/// The state after a frame in which the actor `root` has `stance`.
#[cfg(not(target_arch = "wasm32"))]
fn next_worker(last: Option<Worker>, root: Entity, stance: Option<u8>) -> Worker {
    let worked = last.is_none_or(|last| last.root != root || last.works);
    Worker {
        root,
        works: worked && stance == Some(WORK_STANCE),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn repeat_work_routines(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    global: Option<Res<GlobalEffectDir>>,
    q_children: Query<&Children>,
    mut q_actors: Query<&mut FfxiRenderActor>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut workers: Local<HashMap<u32, Worker>>,
    mut commands: Commands,
) {
    let mut last = std::mem::take(&mut *workers);
    for wire in &scene.snapshot.entities {
        // The reference destroys a hidden actor, so its return is a new creation.
        if !npc_turn::plays_turn_routines(wire.kind) || wire.status == INVISIBLE_STATUS {
            continue;
        }
        let Some(&entity) = tracked.by_id.get(&wire.id) else {
            continue;
        };
        let Some(root) = q_children
            .get(entity)
            .ok()
            .and_then(|children| children.iter().find(|&child| q_actors.contains(child)))
        else {
            continue;
        };
        let before = last.remove(&wire.id);
        let stance = actor_state::wire_stance(wire.status, wire.name_vis, wire.animationsub);
        let worker = next_worker(before, root, stance);
        workers.insert(wire.id, worker);
        if !worker.works {
            if before.is_some_and(|before| before.works) {
                if let Ok(mut scheds) = q_scheds.get_mut(entity) {
                    scheds
                        .routines
                        .retain(|routine| routine.name != WORK_ROUTINE);
                }
                if let Ok(mut actor) = q_actors.get_mut(root) {
                    actor.release_work_motion();
                }
            }
            continue;
        }
        let runs = q_scheds.get(entity).is_ok_and(|scheds| {
            scheds
                .routines
                .iter()
                .any(|routine| routine.name == WORK_ROUTINE && !routine.root_ended())
        });
        let Ok(actor) = q_actors.get(root) else {
            continue;
        };
        let ships = actor
            .routines()
            .contains_key(&ffxi_dat::datid::DatId::from_name(&WORK_ROUTINE));
        if runs || !ships {
            continue;
        }
        let mut lookup = RoutineLookup::new().with_actor(actor.routines());
        if let Some(global) = global.as_deref() {
            lookup = lookup.with_dat(&global.schedulers);
        }
        if let Some(active) = ActiveScheduler::model_task_graph(&lookup, &WORK_ROUTINE) {
            enqueue_routine(&mut commands, entity, active);
        }
    }
}

#[cfg(test)]
#[path = "work_routine_tests.rs"]
mod tests;
