//! Collision floor queries for the event actors' work heights.

use std::collections::HashSet;
use std::sync::Arc;

use crate::vm::EventVm;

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
}
