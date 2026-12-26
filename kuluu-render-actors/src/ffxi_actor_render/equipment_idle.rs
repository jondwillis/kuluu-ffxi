//! The effect some weapons, shields and ranged weapons show whenever their player is drawn: the
//! aura of a relic weapon, for example.
//!
//! Contract (docs/equipment-idle-routine-reading-implement-084c-w643-20261226.json, read from the
//! reference and not yet observed on screen):
//!
//! * A model starts one routine, the first of `!in1`, `!in2`, `!in3` that its equipment carries.
//! * A player starts it when the body draws. It ends, through each of `!kl1`, `!kl2` and `!kl3`
//!   that the equipment carries, when the player turns invisible, an event withholds the body, or
//!   the body leaves the view in front of the camera. It starts again when the body draws again.
//! * Any other actor with equipment starts it once, when its model is built, and never ends it.
//! * Drawing, sheathing, death and the Weapon Effect option change nothing.
//!
//! The routine carries its model's root, so a rebuilt model ends it and starts its own.
//!
//! [`EquipmentIdlePlugin`] owns these routines. It reads
//! [`crate::actor_draw_budget::BodyInView`], so without
//! [`crate::actor_draw_budget::ActorDrawBudgetPlugin`] no player starts one.

use bevy::prelude::*;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::entity_table::EntityTable;
use kuluu_snapshot::EntityKind;

use super::{initial_motion, tick_live_ffxi_actors, FfxiRenderActor, InitialMotion};
use crate::actor_draw_budget::BodyInView;
use crate::actor_visibility::ActorVisibility;
use crate::routine_timeline::{
    enqueue_routine, tick_active_schedulers, ActionTarget, ActiveScheduler, RoutineLookup,
};
use crate::weapon_routines::{HandRoutines, IDLE_START_ROUTINES, IDLE_STOP_ROUTINES};

/// Runs the idle routines of equipment models. Omit it to leave equipment without them.
pub struct EquipmentIdlePlugin;

impl Plugin for EquipmentIdlePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            run_equipment_idle
                .after(tick_live_ffxi_actors)
                .before(tick_active_schedulers),
        );
    }
}

/// The idle routine state of one built model, on its actor root.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EquipmentIdle {
    running: bool,
    /// The one start of an actor that is not a player has been decided.
    decided: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IdleAction {
    None,
    Start,
    Stop,
}

impl EquipmentIdle {
    /// Advances a player's model. `drawn` says whether the body draws this frame.
    fn step_player(&mut self, drawn: bool) -> IdleAction {
        if std::mem::replace(&mut self.running, drawn) == drawn {
            IdleAction::None
        } else if drawn {
            IdleAction::Start
        } else {
            IdleAction::Stop
        }
    }

    /// Advances the model of any other actor. `starts` says whether a model built now starts it.
    fn step_other(&mut self, starts: bool) -> IdleAction {
        if std::mem::replace(&mut self.decided, true) || !starts {
            return IdleAction::None;
        }
        self.running = true;
        IdleAction::Start
    }
}

/// The routine `name` from the first equipment DAT that carries it.
fn equipment_routine(idle: &[HandRoutines], name: &[u8; 4]) -> Option<ActiveScheduler> {
    idle.iter().find_map(|routines| {
        ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(routines.schedulers()), name)
            .map(|routine| routine.with_assets(routines.assets().clone()))
    })
}

fn routines_for(action: IdleAction, idle: &[HandRoutines]) -> Vec<ActiveScheduler> {
    match action {
        IdleAction::None => Vec::new(),
        IdleAction::Start => IDLE_START_ROUTINES
            .iter()
            .find_map(|name| equipment_routine(idle, name))
            .into_iter()
            .collect(),
        IdleAction::Stop => IDLE_STOP_ROUTINES
            .iter()
            .filter_map(|name| equipment_routine(idle, name))
            .collect(),
    }
}

fn run_equipment_idle(
    table: Option<Res<EntityTable>>,
    mut actors: Query<(
        Entity,
        &FfxiRenderActor,
        &ChildOf,
        Option<&mut EquipmentIdle>,
    )>,
    owners: Query<(&WorldEntity, &ActorVisibility, Has<BodyInView>)>,
    mut commands: Commands,
) {
    for (root, actor, parent, state) in &mut actors {
        let idle = &actor.weapon_effects().idle;
        if idle.is_empty() {
            continue;
        }
        let owner = parent.parent();
        // An owner without a visibility decision yet waits for it.
        let Ok((world, visibility, in_view)) = owners.get(owner) else {
            continue;
        };
        let shown = *visibility == ActorVisibility::Shown;
        let mut next = state.as_deref().copied().unwrap_or_default();
        let action = if world.kind == EntityKind::Pc {
            next.step_player(shown && in_view)
        } else {
            let animation = table
                .as_deref()
                .and_then(|table| table.get(world.id))
                .map_or(ffxi_proto::decode::animation::NONE, |record| {
                    record.entity.animation
                });
            next.step_other(shown && initial_motion(false, animation) == InitialMotion::Load)
        };
        match state {
            Some(mut state) => {
                state.set_if_neq(next);
            }
            None => {
                commands.entity(root).try_insert(next);
            }
        }
        for routine in routines_for(action, idle) {
            enqueue_routine(
                &mut commands,
                owner,
                routine.with_target(Some(owner)).with_model_root(root),
            );
            commands
                .entity(owner)
                .try_insert_if_new(actor.action_assets().clone())
                .try_insert_if_new(ActionTarget(None));
        }
    }
}

#[cfg(test)]
#[path = "equipment_idle_tests.rs"]
mod tests;
