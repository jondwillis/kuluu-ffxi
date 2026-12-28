//! The actors that still act as defeated after the server revived them.
//!
//! The reference keeps two copies of an actor's status. A packet fills the pending copy; the live
//! copy takes it on the first frame on which no routine stage holds the actor busy
//! (docs/charts/audio-battle-music-return.md, "Defeat slot"). The defeat music and the grey name
//! read the live copy, so both outlast the server's status through a Raise get-up.

use std::collections::HashSet;

use bevy::prelude::*;

/// The world ids whose live status is defeated. `kuluu-render-actors` writes it once per frame.
/// It only extends a defeat that the snapshot already showed: a reader still tests the snapshot
/// for the start of one.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveDead(pub HashSet<u32>);

impl LiveDead {
    pub fn contains(&self, id: u32) -> bool {
        self.0.contains(&id)
    }
}
