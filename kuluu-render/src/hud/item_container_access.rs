//! Which containers can receive an item from the Item action box right now.
//!
//! The Item action rows ask this typed contract before listing a move. The
//! reference Item box offers Use and Drop only outside your own Mog House
//! (artifacts/parity-survey-20261111, ref-sh11 and ref-sh37), so a transfer
//! row exists only when the contract reports the destination usable here.

use ffxi_proto::map::container as c;
use kuluu_snapshot::SceneSnapshot;

/// The class of item a container accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcceptedItems {
    Any,
    /// Wardrobes take equipment only.
    EquipmentOnly,
    /// The server manages Temporary items; nothing moves in.
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerRoute {
    pub id: u8,
    pub capacity: u16,
    /// The container is browsable and the move may start from this place.
    pub usable_here: bool,
    /// The Items window offers this container as a pane. A visitor in
    /// another Mog House sees the inventory list alone (ref-sh37, pair mh4).
    pub browsable_here: bool,
    pub accepts: AcceptedItems,
}

impl ContainerRoute {
    pub fn can_receive(&self, equipment: bool) -> bool {
        self.capacity > 0
            && self.usable_here
            && match self.accepts {
                AcceptedItems::Any => true,
                AcceptedItems::EquipmentOnly => equipment,
                AcceptedItems::Nothing => false,
            }
    }
}

/// Per-container move eligibility for the player's current place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContainerAccess {
    routes: Vec<ContainerRoute>,
}

impl ContainerAccess {
    pub fn from_snapshot(snap: &SceneSnapshot) -> Self {
        // Storage moves belong to your own Mog House; a visitor's Item box
        // keeps Use and Drop. An unknown owner counts as the player's own.
        let own_house = snap.self_in_mog_house() && !snap.self_in_another_mog_house();
        let visitor = snap.self_in_another_mog_house();
        let routes = super::item_screen::accessible_containers(snap)
            .into_iter()
            .map(|id| ContainerRoute {
                id,
                capacity: snap.container(id).map_or(0, |view| view.capacity),
                usable_here: id == c::LOC_INVENTORY || own_house,
                browsable_here: id == c::LOC_INVENTORY || !visitor,
                accepts: if id == c::LOC_TEMPITEMS {
                    AcceptedItems::Nothing
                } else if c::is_wardrobe(id) {
                    AcceptedItems::EquipmentOnly
                } else {
                    AcceptedItems::Any
                },
            })
            .collect();
        Self { routes }
    }

    pub fn routes(&self) -> &[ContainerRoute] {
        &self.routes
    }

    /// Whether the Items window lists `id` as a pane at all.
    pub fn browsable(&self, id: u8) -> bool {
        self.routes
            .iter()
            .any(|route| route.id == id && route.browsable_here)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(accepts: AcceptedItems, capacity: u16, usable_here: bool) -> ContainerRoute {
        ContainerRoute {
            id: c::LOC_MOGCASE,
            capacity,
            usable_here,
            browsable_here: true,
            accepts,
        }
    }

    #[test]
    fn zero_capacity_receives_nothing() {
        assert!(!route(AcceptedItems::Any, 0, true).can_receive(true));
        assert!(route(AcceptedItems::Any, 80, true).can_receive(false));
    }

    #[test]
    fn unusable_here_receives_nothing() {
        assert!(!route(AcceptedItems::Any, 80, false).can_receive(true));
    }

    #[test]
    fn wardrobe_takes_equipment_only() {
        let wardrobe = route(AcceptedItems::EquipmentOnly, 80, true);
        assert!(wardrobe.can_receive(true));
        assert!(!wardrobe.can_receive(false));
        assert!(!route(AcceptedItems::Nothing, 20, true).can_receive(true));
    }
}
