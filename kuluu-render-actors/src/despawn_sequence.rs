//! The despawn sequence of a dead mob: the data every presentation reads.
//!
//! [`crate::corpse_fade`] advances it; the browser build compiles only this data.

use bevy::prelude::*;

/// Seconds that a departure fade takes from opaque to invisible.
pub const CORPSE_FADE_SECS: f32 = 1.0;

/// Seconds that a corpse lies opaque, from the death latch to the start of its fade.
pub const CORPSE_HOLD_SECS: f32 = 15.5;

/// The system that advances [`ActorDespawnSequence`]. Readers of the phase order after it
/// to see the phase of the current frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct DespawnSequenceSystems;

/// The despawn sequence of a dead mob, on its wire entity.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ActorDespawnSequence {
    /// Seconds since the death latch.
    pub elapsed: f32,
    pub phase: DespawnPhase,
}

/// Marks a mob wire entity that the entity table has reported alive. A mob that the server first
/// reports dead with `DISAPPEAR` (the placeholder state before a dynamic mob spawns) never
/// gets it, so the end of its sequence does not end effects that its spawn routine starts.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeenAlive;

/// What a dead mob presents at one point of its despawn sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DespawnPhase {
    /// The corpse lies opaque.
    Hold,
    /// The corpse fades out by whole-actor alpha.
    Fade,
    /// The corpse is invisible and waits for the server to end the entity. Its nameplate
    /// still draws.
    Gone,
    /// The server set the dead mob's status to `DISAPPEAR`. Neither the body, its nameplate
    /// nor its attached effects draw, but the entity stays until a despawn or zone change.
    Disappeared,
}

impl DespawnPhase {
    /// The phase `elapsed` seconds after the death latch.
    pub fn at(elapsed: f32) -> Self {
        if elapsed < CORPSE_HOLD_SECS {
            Self::Hold
        } else if elapsed < CORPSE_HOLD_SECS + CORPSE_FADE_SECS {
            Self::Fade
        } else {
            Self::Gone
        }
    }

    /// Whether the body or its model-attached effects still draw.
    pub fn draws_body(self) -> bool {
        matches!(self, Self::Hold | Self::Fade)
    }

    /// Whether the overhead nameplate still draws.
    pub fn draws_nameplate(self) -> bool {
        self != Self::Disappeared
    }
}
