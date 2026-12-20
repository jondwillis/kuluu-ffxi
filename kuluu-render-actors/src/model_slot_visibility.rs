//! Model-slot props that an actor's routines show or hide.
//!
//! An NPC model can carry a prop mesh named `wep<slot>` (Gumbah's coupon sheet is `wep4`). The
//! model's `init` routine calls its `wof4` routine, a one-frame 0x75 SetModelVisibility stage,
//! to hide slot 4; an event routine shows the prop with `won4`. The reference draws no prop
//! until then (docs/event-mines-opening-live-observations.json, shot_pairs adv-19 to adv-21).
//! The toggle is a state: it outlives the routine that set it.

use bevy::prelude::*;

use crate::ffxi_actor_render::FfxiRenderActor;
use crate::routine_timeline::{ActiveSchedulers, VISIBILITY_SLOTS};
use kuluu_render_core::components::WorldEntity;

/// The slot a skeletal mesh named `wep<digit>` belongs to. Slot 2 is excluded: its default
/// hidden state is not observed for models with weapon meshes.
pub(crate) fn prop_slot_of_mesh_name(name: &str) -> Option<u8> {
    let digit = name.trim_end_matches(['\0', ' ']).strip_prefix("wep")?;
    match digit.parse::<u8>().ok()? {
        slot @ (0 | 1 | 3..=9) => Some(slot),
        _ => None,
    }
}

/// Marks a mesh child that draws the prop of one model slot.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ActorModelSlot(pub u8);

/// The slot states the actor's routines last set; `None` leaves the prop drawn.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ModelSlotToggles(pub [Option<bool>; VISIBILITY_SLOTS]);

pub struct ModelSlotVisibilityPlugin;

impl Plugin for ModelSlotVisibilityPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, (record_slot_toggles, apply_slot_toggles).chain());
    }
}

fn record_slot_toggles(
    mut commands: Commands,
    actors: Query<
        (
            Entity,
            &ActiveSchedulers,
            Option<&ModelSlotToggles>,
            Option<&FfxiRenderActor>,
        ),
        With<WorldEntity>,
    >,
) {
    for (entity, scheds, current, actor) in &actors {
        let mut next = current.copied().unwrap_or_default();
        let engaged = actor.is_some_and(FfxiRenderActor::weapons_drawn);
        scheds.fold_slot_toggles(engaged, &mut next.0);
        if current != Some(&next) {
            commands.entity(entity).insert(next);
        }
    }
}

fn apply_slot_toggles(
    toggles: Query<&ModelSlotToggles>,
    parents: Query<&ChildOf>,
    mut props: Query<(Entity, &ActorModelSlot, &mut Visibility)>,
) {
    for (entity, slot, mut visibility) in &mut props {
        let owner = parents
            .iter_ancestors(entity)
            .find_map(|ancestor| toggles.get(ancestor).ok());
        let hidden = owner
            .and_then(|t| t.0.get(slot.0 as usize).copied().flatten())
            .unwrap_or(false);
        let want = if hidden {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wep_meshes_name_their_prop_slot() {
        assert_eq!(prop_slot_of_mesh_name("wep4"), Some(4));
        assert_eq!(prop_slot_of_mesh_name("wep4\0\0"), Some(4));
        assert_eq!(prop_slot_of_mesh_name("wep9"), Some(9));
        assert_eq!(prop_slot_of_mesh_name("wep2"), None);
        assert_eq!(prop_slot_of_mesh_name("hh_b"), None);
        assert_eq!(prop_slot_of_mesh_name("wepx"), None);
    }
}
