//! The selected target and the world-id-to-entity table that targeting reads.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::lock_on::LockOn;

#[derive(Resource, Default)]
pub struct Target {
    pub id: Option<u32>,
}

/// The NPC whose talk released the target. The reference drops the target
/// when a talk starts, and the next confirm with no target selects that NPC
/// again without talking; a later confirm talks.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastTalkTarget(pub Option<u32>);

impl LastTalkTarget {
    /// Releases the target for a talk to `npc` and remembers it. A reply that
    /// starts no event, such as a gathering point's hint, also leaves no
    /// target (artifacts/parity-survey-20261111/sheets/l3_4.png).
    pub fn release_for_talk(&mut self, npc: u32, target: &mut Target, lock_on: &mut LockOn) {
        self.0 = Some(npc);
        target.id = None;
        lock_on.target_id = None;
    }

    /// Takes the remembered NPC while it is still in the scene and targetable.
    pub fn take_reselect(&mut self, entities: &[kuluu_snapshot::Entity]) -> Option<u32> {
        let id = self.0.take()?;
        entities
            .iter()
            .any(|e| e.id == id && e.is_targetable())
            .then_some(id)
    }
}

#[derive(Resource, Default)]
pub struct TrackedEntities {
    pub by_id: HashMap<u32, Entity>,
}
