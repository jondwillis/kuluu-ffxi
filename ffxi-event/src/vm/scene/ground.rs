//! Collision floor queries for the event actors' work heights.

use std::collections::HashSet;
use std::sync::Arc;

use ffxi_dat::event_dat::ZONE_PLAYER_ACTOR;

use super::{EventPosition, EVENT_COORD_UNITS};
use crate::cue::EventCue;
use crate::vm::{ActorLookup, EventVm, SharedActorState};

/// The zone collision that event actors stand on. The host supplies it, because
/// the interpreter has no terrain.
///
/// Coordinates are event coordinates in yalms, so height grows downward.
pub trait EventGround: Send + Sync {
    /// The height of the first floor on a downward segment at `x`, `z` that starts a
    /// short way above `ref_y`. `None` means the segment meets no floor. There is no
    /// upward search: the reference missed a floor 2.5 yalms above the actor
    /// (docs/event-move2-reground-reference-observations-20261221.json, `floor`).
    fn ground(&self, x: f32, z: f32, ref_y: f32) -> Option<f32>;

    /// Whether the host knows that no floor lies under `x`, `z`. A walk holds on this
    /// answer, so a host answers `false` where its collision cannot tell, such as under
    /// a platform that [`Self::ground`] does not cover.
    fn floorless(&self, x: f32, z: f32, ref_y: f32) -> bool {
        self.ground(x, z, ref_y).is_none()
    }
}

/// A walk step that stayed over no floor. The next step starts from `from` again while
/// the work position still holds `drawn`. A placement moves the work position and so
/// ends the hold. Both are (x, z).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::vm) struct FloorlessStep {
    pub(in crate::vm) from: (i32, i32),
    pub(in crate::vm) drawn: (i32, i32),
}

/// The height a walk step to `at`, (x, z), started from. The step leaves the work height
/// at the goal's, which can lie so far under a climb that a probe from it misses the floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::vm) struct StepOrigin {
    pub(in crate::vm) at: (i32, i32),
    pub(in crate::vm) height: i32,
}

/// Whether the host knows of no floor under (x, z) at any of `heights`, in event units.
/// Without a floor query the answer is `false`.
pub(super) fn floorless_under(
    ground: Option<&dyn EventGround>,
    (x, z): (i32, i32),
    heights: [i32; 2],
) -> bool {
    let yalms = |axis: i32| axis as f32 / EVENT_COORD_UNITS;
    ground.is_some_and(|ground| {
        heights
            .iter()
            .all(|&y| ground.floorless(yalms(x), yalms(z), yalms(y)))
    })
}

impl EventVm {
    /// Install the floor query of the event zone, or `None` while the host has no
    /// collision for it. The host calls this before every drive, so a zone model that
    /// loads late reaches a running event.
    pub fn set_event_ground(&mut self, ground: Option<Arc<dyn EventGround>>) {
        self.event_ground = ground;
    }

    /// Replace the server ids of the actors that keep the height the server gave them
    /// (s2c 0x00E Flags0 bit 15).
    pub fn set_server_height_holds(&mut self, holds: Arc<HashSet<u32>>) {
        self.server_height_holds = holds;
    }

    /// Set the work height of every event actor to the floor under it. This is a pass of
    /// the frame, not of an opcode: it runs before the walk steps, and also for an actor
    /// that stands (docs/event-move2-reground-reference-observations-20261221.json,
    /// `owner` and `not_only_move2`).
    ///
    /// An actor keeps its height while the server or 0x33 holds it. The host grounds the
    /// local player. A miss keeps the height too: the reference went back to the last
    /// grounded point on a forced miss, and no natural miss is recorded.
    ///
    /// Returns the actors whose drawn height changed, for [`Self::publish_regrounded`].
    pub(in crate::vm) fn ground_event_actors(&mut self) -> Vec<(u32, EventPosition)> {
        let mut regrounded = Vec::new();
        let Some(ground) = self.event_ground.clone() else {
            return regrounded;
        };
        let Some(scheduler) = self
            .scene
            .as_ref()
            .filter(|scene| scene.scheduler.is_owner())
            .and_then(|scene| scene.scheduler.get())
        else {
            return regrounded;
        };
        let actors: Vec<(u32, SharedActorState)> = scheduler
            .lock()
            .unwrap()
            .actors
            .iter()
            .filter(|(&actor, _)| actor != ZONE_PLAYER_ACTOR)
            .map(|(&actor, queue)| (actor, queue.state.clone()))
            .collect();
        for (actor, shared) in actors {
            let mut state = shared.lock().unwrap();
            let movement = &mut state.movement;
            let skip = std::mem::take(&mut movement.skip_ground);
            if skip || movement.floor_snap_hold || self.server_height_holds.contains(&actor) {
                continue;
            }
            let Some(mut position) = movement.position else {
                continue;
            };
            let [x, y, z] =
                [position.x, position.y, position.z].map(|axis| axis as f32 / EVENT_COORD_UNITS);
            let origin = movement
                .step_origin
                .filter(|origin| origin.at == (position.x, position.z));
            let Some(floor) = ground.ground(x, z, y).or_else(|| {
                origin.and_then(|origin| {
                    ground.ground(x, z, origin.height as f32 / EVENT_COORD_UNITS)
                })
            }) else {
                continue;
            };
            let floor = (floor * EVENT_COORD_UNITS).round() as i32;
            if floor == position.y {
                continue;
            }
            position.y = floor;
            movement.position = Some(position);
            // The host grounds the steps and places of every other opcode when it draws them.
            if movement.walk_spatial {
                regrounded.push((actor, position));
            }
        }
        regrounded
    }

    /// Publish the ground heights that no walk step replaced in this frame. A step
    /// publishes its own position, so a walking actor still draws once per frame.
    pub(in crate::vm) fn publish_regrounded(&mut self, regrounded: Vec<(u32, EventPosition)>) {
        for (actor, position) in regrounded {
            let actor = ActorLookup(actor);
            if self.loaded_position(actor) == Some(position) {
                self.cues.push(EventCue::ActorTransform { actor, position });
            }
        }
    }
}
