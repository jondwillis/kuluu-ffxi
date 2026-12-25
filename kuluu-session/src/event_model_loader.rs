//! The loader that answers the event VM's 0x80 model waits.
//!
//! Reference observation
//! (docs/event36-loadwait-hold-reference-implement-084c-w306-20261225.json): an event actor has
//! no resident model for a fixed number of updates after a look change and after the rebuild
//! that follows a MAPLOAD. Three runs had the same frame counts at one site, so the loader
//! counts event updates and never wall time. The renderer's own load of the model does not feed back here.

use std::collections::BTreeMap;

use ffxi_event::{cue::ActorLookup, ModelRequest, ModelResidency};

/// Updates from the update that requests a model to the update in which it is resident.
///
/// This is a measured constant, not a rule read from the reference. The reference took 12 to
/// 15 updates by site, and the spread is not explained
/// (docs/event36-loadwait-hold-reference-implement-084c-w306-20261225.json, `model_gaps`).
/// 15 gives the 0x80 block at 0x2669 of zone 261 event 36 its exact release update. The
/// event's other 0x80 ops run too long after a request, or before it, to hold.
const MODEL_LOAD_UPDATES: u64 = 15;

/// Which event actors still load a model. The session clears it when the event ends.
#[derive(Debug, Default)]
pub(crate) struct EventModelLoader {
    /// The current loader update. The session's event tick starts each one.
    update: u64,
    /// The update of each actor's last look change.
    looks: BTreeMap<ActorLookup, u64>,
    /// The update in which the actors asked for their models again after the last MAPLOAD.
    rebuild: Option<u64>,
}

impl EventModelLoader {
    /// Start the next loader update, before this update's event pass.
    pub(crate) fn begin_update(&mut self) {
        self.update += 1;
        let update = self.update;
        self.looks
            .retain(|_, &mut requested| still_loading(requested, update));
        self.rebuild = self
            .rebuild
            .filter(|&requested| still_loading(requested, update));
    }

    /// Record the loads that an event pass of the current update started. A new request for an
    /// actor starts its load again.
    pub(crate) fn request(&mut self, requests: impl IntoIterator<Item = ModelRequest>) {
        for request in requests {
            match request {
                ModelRequest::Look(actor) => {
                    self.looks.insert(actor, self.update);
                }
                // The actors are rebuilt in the update after the last MAPLOAD pass.
                ModelRequest::MapLoadRebuild => self.rebuild = Some(self.update + 1),
            }
        }
    }

    /// The residency the next event pass reads.
    pub(crate) fn residency(&self) -> ModelResidency {
        ModelResidency::Loading {
            actors: self.looks.keys().copied().collect(),
            every_actor: self.rebuild.is_some(),
        }
    }

    /// The event ended, so no later event waits on its loads.
    pub(crate) fn clear(&mut self) {
        self.looks.clear();
        self.rebuild = None;
    }
}

fn still_loading(requested: u64, update: u64) -> bool {
    update < requested + MODEL_LOAD_UPDATES
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTOR: ActorLookup = ActorLookup(17_846_782);

    /// The updates after the current one in which the loader reports `residency`.
    fn updates_reporting(loader: &mut EventModelLoader, residency: &ModelResidency) -> u64 {
        for updates in 0..100 {
            loader.begin_update();
            if loader.residency() != *residency {
                return updates;
            }
        }
        panic!("the load never ended");
    }

    #[test]
    fn a_look_change_loads_until_the_fifteenth_update_after_it() {
        let mut loader = EventModelLoader::default();
        loader.begin_update();
        loader.request([ModelRequest::Look(ACTOR)]);
        let loading = ModelResidency::Loading {
            actors: [ACTOR].into(),
            every_actor: false,
        };
        assert_eq!(loader.residency(), loading);
        assert_eq!(updates_reporting(&mut loader, &loading), 14);
    }

    /// The count starts one update after the last MAPLOAD pass, when the actors are rebuilt.
    #[test]
    fn a_map_load_rebuild_loads_one_update_longer() {
        let mut loader = EventModelLoader::default();
        loader.begin_update();
        loader.request([ModelRequest::MapLoadRebuild]);
        let loading = ModelResidency::Loading {
            actors: Default::default(),
            every_actor: true,
        };
        assert_eq!(updates_reporting(&mut loader, &loading), 15);
    }

    #[test]
    fn clear_drops_every_load() {
        let mut loader = EventModelLoader::default();
        loader.request([ModelRequest::Look(ACTOR), ModelRequest::MapLoadRebuild]);
        loader.clear();
        assert_eq!(
            loader.residency(),
            ModelResidency::Loading {
                actors: Default::default(),
                every_actor: false,
            }
        );
    }
}
