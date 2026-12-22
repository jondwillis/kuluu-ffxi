//! Travel a mob makes while its first body still loads.
//!
//! The reference builds an actor within a few frames of its first shown update, so a mob that
//! spawns engaged plays its walk or run clip on the approach. That clip fills the motion slot and
//! the body stays drawn in melee, also for a model with no `btl?` clip (model 2704,
//! docs/motionless-body-model-change-observations-20261221.json). A Kuluu load can end after the
//! mob has stopped. This module remembers the travel and gives it to the new body.

use bevy::prelude::*;
use kuluu_snapshot::{status_type::DISAPPEAR, Vec3 as WirePos};

use crate::ffxi_actor_render::{FfxiRenderActor, FfxiRenderRoot, LookChangeGap};
use crate::scene::TrackedEntities;
use kuluu_render_core::snapshot::SceneState;

/// Ground distance, in yalms, between two wire positions that counts as travel.
const TRAVEL_MIN_YALMS: f32 = 0.1;

/// The travel of a wire entity that has no body yet.
#[derive(Component, Debug, Clone, Copy)]
pub struct UnbuiltTravel {
    from: WirePos,
    pub(crate) moved: bool,
}

impl UnbuiltTravel {
    fn begin(from: WirePos) -> Self {
        Self { from, moved: false }
    }

    fn observe(&mut self, at: WirePos) {
        self.moved |= (at.x - self.from.x).hypot(at.y - self.from.y) >= TRAVEL_MIN_YALMS;
    }
}

/// Follow each entity until its body publishes. A `DISAPPEAR` record keeps the start of the travel
/// at its own position, because the approach starts there. A live model change is left out: its old
/// body played the travel, and the reference starts the new one with an empty slot.
pub(crate) fn track_unbuilt_travel(
    mut commands: Commands,
    state: Option<Res<SceneState>>,
    tracked: Res<TrackedEntities>,
    mut unbuilt: Query<
        Option<&mut UnbuiltTravel>,
        (Without<FfxiRenderRoot>, Without<LookChangeGap>),
    >,
) {
    let Some(state) = state else {
        return;
    };
    for entity in &state.snapshot.entities {
        let Some(&wire) = tracked.by_id.get(&entity.id) else {
            continue;
        };
        let Ok(travel) = unbuilt.get_mut(wire) else {
            continue;
        };
        match travel {
            Some(mut travel) if entity.status == DISAPPEAR => {
                *travel = UnbuiltTravel::begin(entity.pos);
            }
            Some(mut travel) => {
                if !travel.moved {
                    travel.observe(entity.pos);
                }
            }
            None => {
                commands
                    .entity(wire)
                    .try_insert(UnbuiltTravel::begin(entity.pos));
            }
        }
    }
}

/// Give the travel seen before `root` was built to its motion slot. It runs as a deferred world
/// edit, so it lands after the commands that spawn the actor.
pub(crate) fn credit_travel(commands: &mut Commands, root: Entity) {
    commands.queue(move |world: &mut World| {
        if let Some(mut actor) = world.get_mut::<FfxiRenderActor>(root) {
            actor.fill_slot_from_travel();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, z: f32) -> WirePos {
        WirePos { x, y, z }
    }

    #[test]
    fn only_ground_travel_counts_and_it_stays_seen() {
        let mut travel = UnbuiltTravel::begin(at(4.0, 0.0, 0.0));
        travel.observe(at(4.0, 0.0, 3.0));
        assert!(!travel.moved, "a height change alone is not travel");
        travel.observe(at(3.0, 0.0, 0.0));
        assert!(travel.moved);
        travel.observe(at(4.0, 0.0, 0.0));
        assert!(travel.moved);
    }
}
