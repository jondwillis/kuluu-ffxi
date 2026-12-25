//! The zone collision that running events ground their actors on.
//!
//! The host's renderer owns the collision and publishes a snapshot here. The event
//! VM owns the actors' work heights and reads the snapshot before every drive.

use std::fmt;
use std::sync::{Arc, PoisonError, RwLock};

pub use ffxi_event::vm::scene::EventGround;

struct ZoneGround {
    zone: u16,
    ground: Arc<dyn EventGround>,
}

/// One session's slot for the current zone's floor query. Clones share the slot.
///
/// A host without a renderer keeps it empty, and event walks then keep their
/// authored heights.
#[derive(Clone, Default)]
pub struct EventGroundSlot(Arc<RwLock<Option<ZoneGround>>>);

impl EventGroundSlot {
    /// Replace the published floor query with the one of `zone`.
    pub fn publish(&self, zone: u16, ground: Arc<dyn EventGround>) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = Some(ZoneGround { zone, ground });
    }

    /// Drop the published floor query, when its zone model leaves or the session ends.
    pub fn clear(&self) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// The floor query of `zone`. A query published for another zone is not an answer:
    /// the session can enter a zone before the renderer drops the previous model.
    pub fn for_zone(&self, zone: u16) -> Option<Arc<dyn EventGround>> {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|published| published.zone == zone)
            .map(|published| published.ground.clone())
    }
}

impl fmt::Debug for EventGroundSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let zone = self
            .0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|published| published.zone);
        f.debug_tuple("EventGroundSlot").field(&zone).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Flat(f32);

    impl EventGround for Flat {
        fn ground(&self, _x: f32, _z: f32, _ref_y: f32) -> Option<f32> {
            Some(self.0)
        }
    }

    #[test]
    fn the_slot_answers_only_for_the_zone_it_was_published_for() {
        let host = EventGroundSlot::default();
        let session = host.clone();
        let floor = |zone| {
            session
                .for_zone(zone)
                .and_then(|ground| ground.ground(0.0, 0.0, 0.0))
        };
        assert_eq!(floor(104), None);
        host.publish(104, Arc::new(Flat(1.0)));
        assert_eq!(floor(104), Some(1.0));
        assert_eq!(floor(54), None);
        host.publish(54, Arc::new(Flat(2.0)));
        assert_eq!((floor(104), floor(54)), (None, Some(2.0)));
        host.clear();
        assert_eq!(floor(54), None);
    }
}
