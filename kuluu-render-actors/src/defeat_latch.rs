//! The defeat latch: a BATTLE2 result that reports the target defeated starts its death pose
//! before the snapshot reports hp 0.

use bevy::prelude::*;

// When the result's info bit carries Defeated, retail flips StatusServer on the same frame as the
// HP packet (Unverified: read the victim's status on the frame of a killing result), so the victim's
// death path starts immediately instead of waiting for the next
// 0x0E to report hp_pct 0. Latched on the render-actor child (the pose pass reads it there); it
// dies with the model on despawn/zone change, which is when a fresh `init` would run anyway.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeadFromAction {
    /// Set once the snapshot has caught up (hp_pct 0); the latch is released when the snapshot
    /// then reports the entity alive again (a Raise) and its status byte is no longer death, so
    /// a revived actor stands back up.
    pub snapshot_confirmed: bool,
}

/// World ids of actors that the snapshot reports dead while their death waits for a spell to
/// land. The death admission owns the set and rebuilds it each run. The pose pass keeps a listed
/// actor alive: no corpse pose, no `ded?` collapse and no new latch.
#[derive(Resource, Debug, Default)]
pub struct DeathHolds(pub std::collections::HashSet<u32>);

pub fn settle_dead_from_action(
    state: Res<kuluu_render_core::snapshot::SceneState>,
    q_world: Query<&kuluu_render_core::components::WorldEntity>,
    mut q_dead: Query<(Entity, &ChildOf, &mut DeadFromAction)>,
    mut commands: Commands,
) {
    for (child, child_of, mut latch) in &mut q_dead {
        let Ok(world) = q_world.get(child_of.parent()) else {
            continue;
        };
        let Some(snap) = state.snapshot.entities.iter().find(|e| e.id == world.id) else {
            continue;
        };
        let held = state.snapshot.self_char_id != Some(snap.id)
            && kuluu_render_core::snapshot::holds_corpse(latch.snapshot_confirmed, snap.animation);
        match (snap.is_dead() || held, latch.snapshot_confirmed) {
            (true, false) => latch.snapshot_confirmed = true,
            (false, true) => {
                commands.entity(child).remove::<DeadFromAction>();
            }
            _ => {}
        }
    }
}
