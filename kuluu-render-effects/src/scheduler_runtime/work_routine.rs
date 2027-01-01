//! The work routine of an NPC, such as a guild worker who hammers, saws or writes.
//!
//! An actor created in [`actor_state::WORK_STANCE`] repeats its model's
//! [`actor_state::WORK_ROUTINE`]. Another stance stops the routine, and a live change to the work
//! stance does not start it. Observed in
//! docs/guild-npc-work-animation-paired-implement-d433-w225-20261227.json.
//!
//! An event leaves the work alone unless its script runs 0x95 or 0x96 on the actor. Each of them
//! makes the reference build a new body, which is a new creation in the stance that then counts
//! (docs/charts/npc-event-opcodes-stepped-over.md, "0x95 and 0x96: the work routine in an event").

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
    /// The stance that event opcode 0x95 holds on the actor.
    event_stance: Option<u8>,
    works: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl Worker {
    /// Whether the body of `self` is a later one than that of `last`.
    fn is_new_body(&self, last: &Worker) -> bool {
        last.root != self.root || last.event_stance != self.event_stance
    }
}

/// The state after a frame in which the actor `root` has the stance `event_stance`, or `wire_stance`
/// while no event holds one.
#[cfg(not(target_arch = "wasm32"))]
fn next_worker(
    last: Option<Worker>,
    root: Entity,
    event_stance: Option<u8>,
    wire_stance: Option<u8>,
) -> Worker {
    let mut worker = Worker {
        root,
        event_stance,
        works: event_stance.or(wire_stance) == Some(WORK_STANCE),
    };
    worker.works &= last.is_none_or(|last| worker.is_new_body(&last) || last.works);
    worker
}

#[cfg(not(target_arch = "wasm32"))]
fn repeat_work_routines(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    global: Option<Res<GlobalEffectDir>>,
    cutscene: Option<Res<CutsceneActorState>>,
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
        let worker = next_worker(
            before,
            root,
            cutscene
                .as_deref()
                .and_then(|cutscene| cutscene.event_model_variant(wire.id)),
            actor_state::wire_stance(wire.status, wire.name_vis, wire.animationsub),
        );
        workers.insert(wire.id, worker);
        if !worker.works {
            if let Some(before) = before.filter(|before| before.works) {
                if let Ok(mut scheds) = q_scheds.get_mut(entity) {
                    scheds
                        .routines
                        .retain(|routine| routine.name != WORK_ROUTINE);
                }
                if let Ok(mut actor) = q_actors.get_mut(root) {
                    actor.release_work_motion();
                    if worker.is_new_body(&before) {
                        actor.release_routine_motion(&[WORK_ROUTINE]);
                    }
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
