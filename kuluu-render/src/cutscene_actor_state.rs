//! The actors a running cutscene changed, so the event end can restore them.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;

/// Tracks actors changed by the event VM. At event end, the session snapshot
/// supplies each actor's retained event pose or its server pose.
#[derive(Resource, Debug, Default)]
pub struct CutsceneActorState {
    touched: std::collections::HashSet<u32>,
    /// Server ids hidden by a running cutscene's EVENT_HIDE cue; cleared at CutsceneEnded.
    hidden: std::collections::HashSet<u32>,
    /// Server ids whose model a running cutscene holds undrawn (the 0x59 case 5
    /// cue, ffxi-event/src/cue.rs ActorModelHidden); cleared at CutsceneEnded.
    model_held: std::collections::HashSet<u32>,
    /// Server ids a running cutscene faded with 0x6C TRANSPAR (the
    /// crate::ffxi_actor_render::CutsceneTranspar and CutsceneOpacity
    /// components); cleared at CutsceneEnded.
    faded: std::collections::HashSet<u32>,
    /// Event flag bits the running cutscene set, by server id. The session's
    /// `event_actor_flags` is the readout owner, but its snapshot reaches the
    /// renderer on a separate channel from the cues. This copy applies the
    /// ActorFlag cues in stream order, so a placement reads the floor-snap hold
    /// as of its own opcode. Cleared at CutsceneEnded.
    event_flags: HashMap<u32, kuluu_snapshot::EventActorFlags>,
    /// Server ids whose current event walk is an 0x5A spatial move. That handler
    /// runs no ground query, so its steps keep their height. Cleared at CutsceneEnded.
    spatial_walk: HashSet<u32>,
}

impl CutsceneActorState {
    pub fn is_touched(&self, id: u32) -> bool {
        self.touched.contains(&id)
    }

    pub fn touch(&mut self, id: u32) {
        self.touched.insert(id);
    }

    pub fn hide(&mut self, id: u32) {
        self.hidden.insert(id);
    }

    pub fn unhide(&mut self, id: u32) {
        self.hidden.remove(&id);
    }

    pub fn hold_model(&mut self, id: u32, held: bool) {
        if held {
            self.model_held.insert(id);
        } else {
            self.model_held.remove(&id);
        }
    }

    /// Whether the event hide flag or the model hold keeps `id` undrawn.
    pub fn keeps_hidden(&self, id: u32) -> bool {
        self.hidden.contains(&id) || self.model_held.contains(&id)
    }

    pub fn fade(&mut self, id: u32) {
        self.faded.insert(id);
    }

    pub fn unfade(&mut self, id: u32) {
        self.faded.remove(&id);
    }

    pub fn is_empty(&self) -> bool {
        self.touched.is_empty()
            && self.hidden.is_empty()
            && self.model_held.is_empty()
            && self.faded.is_empty()
            && self.event_flags.is_empty()
            && self.spatial_walk.is_empty()
    }

    /// Apply one ActorFlag cue to the cutscene's flag copy for `id`.
    pub fn assign_event_flag(&mut self, id: u32, flag: kuluu_snapshot::EventActorFlag, set: bool) {
        self.event_flags
            .entry(id)
            .or_insert_with(|| kuluu_snapshot::EventActorFlags {
                id,
                ..Default::default()
            })
            .assign(flag, set);
    }

    /// The flag bits the running cutscene's ActorFlag cues left on `id`, if any.
    pub fn event_flags_of(&self, id: u32) -> Option<kuluu_snapshot::EventActorFlags> {
        self.event_flags.get(&id).copied()
    }

    /// Records whether `id`'s current event walk is an 0x5A spatial move.
    pub fn set_spatial_walk(&mut self, id: u32, spatial: bool) {
        if spatial {
            self.spatial_walk.insert(id);
        } else {
            self.spatial_walk.remove(&id);
        }
    }

    pub fn is_spatial_walk(&self, id: u32) -> bool {
        self.spatial_walk.contains(&id)
    }

    /// Whether the event hide flag holds `id`, without the model hold.
    pub fn is_hidden(&self, id: u32) -> bool {
        self.hidden.contains(&id)
    }

    pub fn hides_any(&self) -> bool {
        !self.hidden.is_empty()
    }

    pub fn is_faded(&self, id: u32) -> bool {
        self.faded.contains(&id)
    }

    /// Forgets every actor the cutscene touched, hid, held, faded or flagged.
    pub fn clear(&mut self) {
        self.touched.clear();
        self.hidden.clear();
        self.model_held.clear();
        self.faded.clear();
        self.event_flags.clear();
        self.spatial_walk.clear();
    }
}
