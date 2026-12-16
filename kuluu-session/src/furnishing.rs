//! Placed Mog House furnishings, decoded once from s2c 0x020 extdata.

use std::collections::BTreeMap;

use ffxi_proto::decode::{FurnishingExtdata, ItemAttr, ItemList, ItemNum};
use kuluu_snapshot::FurnishingPlacement;
use serde::{Deserialize, Serialize};

/// Item ids the reference builds as furniture. Its furniture model map
/// (`FFXiMain.dll` 30261102_0 VA 0x101CE3D0) gives no model to
/// `0x200..0xE00`, and crystals start at `0x1000`.
pub fn is_furnishing_item(item_no: u16) -> bool {
    matches!(item_no, 1..0x200 | 0xE00..0x1000)
}

/// The placed cell of the item in `attr`, or `None` when it is not placed.
pub fn placement(attr: &ItemAttr) -> Option<FurnishingPlacement> {
    let cell = FurnishingExtdata::decode(&attr.extdata)?;
    Some(FurnishingPlacement {
        container: attr.category,
        slot: attr.index,
        item: attr.item_no,
        floor: cell.floor,
        column: cell.column,
        level: cell.level,
        row: cell.row,
        rotation: cell.rotation,
    })
}

/// The safes whose furnishings Layout lists and places: Mog Safe and Mog Safe 2.
pub const LAYOUT_CONTAINERS: [u8; 2] = [1, 9];

/// A Layout placement or rearrangement that the session sends as c2s 0x0FA.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutPlacement {
    pub container: u8,
    pub slot: u8,
    pub item: u16,
    pub column: i8,
    pub row: i8,
    pub rotation: i8,
}

/// The items of the Layout safes, kept by the session loop from s2c 0x01F,
/// 0x020 and 0x01E, so that the Layout menus can list and remove furnishings.
#[derive(Debug, Default, Clone)]
pub struct SafeFurnishings {
    slots: BTreeMap<(u8, u8), (u16, Option<FurnishingPlacement>)>,
}

impl SafeFurnishings {
    /// s2c 0x01F: an item in a slot. The same item keeps its placement.
    pub fn apply_list(&mut self, list: &ItemList) {
        if !LAYOUT_CONTAINERS.contains(&list.category) {
            return;
        }
        let key = (list.category, list.index);
        if list.item_no == 0 || list.quantity == 0 {
            self.slots.remove(&key);
        } else if self.slots.get(&key).map(|(item, _)| *item) != Some(list.item_no) {
            self.slots.insert(key, (list.item_no, None));
        }
    }

    /// s2c 0x020: an item with its extdata, which holds the placement.
    pub fn apply_attr(&mut self, attr: &ItemAttr) {
        if !LAYOUT_CONTAINERS.contains(&attr.category) {
            return;
        }
        let key = (attr.category, attr.index);
        if attr.item_no == 0 || attr.quantity == 0 {
            self.slots.remove(&key);
        } else {
            self.slots.insert(key, (attr.item_no, placement(attr)));
        }
    }

    /// s2c 0x01E: a quantity change. Zero empties the slot.
    pub fn apply_num(&mut self, num: &ItemNum) {
        if LAYOUT_CONTAINERS.contains(&num.category) && num.quantity == 0 {
            self.slots.remove(&(num.category, num.index));
        }
    }

    /// The furnishings of `container` as (slot, item), in slot order.
    pub fn rows(&self, container: u8) -> Vec<(u8, u16)> {
        self.slots
            .range((container, 0)..=(container, u8::MAX))
            .filter(|(_, (item, _))| is_furnishing_item(*item))
            .map(|(&(_, slot), &(item, _))| (slot, item))
            .collect()
    }

    /// The furnishings placed on `floor`, in container and slot order.
    pub fn placed(&self, floor: u8) -> Vec<FurnishingPlacement> {
        self.slots
            .values()
            .filter_map(|(_, placement)| *placement)
            .filter(|placement| placement.floor == floor)
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::{AgentEvent, InventoryUpdate, ItemSlot, SessionState};

    pub(crate) fn attr(category: u8, index: u8, item_no: u16, extdata: &[u8]) -> ItemAttr {
        let mut body = [0u8; 37];
        body[0] = 1;
        body[8..10].copy_from_slice(&item_no.to_le_bytes());
        body[10] = category;
        body[11] = index;
        body[13..13 + extdata.len()].copy_from_slice(extdata);
        ItemAttr::decode(&body).unwrap()
    }

    fn slot(index: u8, item_no: u16, quantity: u32) -> InventoryUpdate {
        InventoryUpdate::SlotChanged {
            slot: ItemSlot {
                index,
                item_no,
                quantity,
                locked: false,
                unselectable: false,
                price: 0,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
            },
        }
    }

    fn apply(state: &mut SessionState, container: u8, update: InventoryUpdate) {
        state.apply_event(&AgentEvent::InventoryUpdated { container, update });
    }

    fn furnishing(state: &mut SessionState, a: &ItemAttr) {
        apply(state, a.category, slot(a.index, a.item_no, a.quantity));
        apply(
            state,
            a.category,
            InventoryUpdate::FurnishingChanged {
                index: a.index,
                item_no: a.item_no,
                placement: placement(a),
            },
        );
    }

    pub(crate) const BED: &[u8] = &[0, 0x40, 0, 0, 0, 0, 0, 0, 6];
    const POT: &[u8] = &[0x0B, 0x40, 0, 0, 0x02, 0x36, 0, 0, 0, 0];

    #[test]
    fn only_furnishing_ids_take_the_furniture_path() {
        assert!(is_furnishing_item(2));
        assert!(is_furnishing_item(0x1FF));
        assert!(is_furnishing_item(0xE7A));
        assert!(!is_furnishing_item(0));
        assert!(!is_furnishing_item(0x200));
        assert!(!is_furnishing_item(4096));
    }

    #[test]
    fn placed_items_publish_in_slot_order_and_unplaced_ones_do_not() {
        let mut state = SessionState::default();
        furnishing(&mut state, &attr(1, 4, 217, POT));
        furnishing(&mut state, &attr(1, 3, 23, &[]));
        furnishing(&mut state, &attr(1, 2, 2, BED));
        let items: Vec<_> = state.furnishings.iter().map(|p| (p.slot, p.item)).collect();
        assert_eq!(items, [(2, 2), (4, 217)]);
        assert_eq!(
            (state.furnishings[0].row, state.furnishings[0].column),
            (6, 0)
        );
    }

    #[test]
    fn an_item_list_for_the_same_item_keeps_the_placement() {
        let mut state = SessionState::default();
        furnishing(&mut state, &attr(1, 2, 2, BED));
        apply(&mut state, 1, slot(2, 2, 1));
        assert_eq!(state.furnishings.len(), 1);
    }

    #[test]
    fn removing_replacing_or_unplacing_the_item_drops_the_placement() {
        let mut state = SessionState::default();
        furnishing(&mut state, &attr(1, 2, 2, BED));
        apply(&mut state, 1, slot(2, 0, 0));
        assert!(state.furnishings.is_empty(), "emptied slot");

        furnishing(&mut state, &attr(1, 2, 2, BED));
        apply(&mut state, 1, slot(2, 23, 1));
        assert!(state.furnishings.is_empty(), "another item in the slot");

        furnishing(&mut state, &attr(1, 2, 2, BED));
        apply(
            &mut state,
            1,
            InventoryUpdate::QuantityChanged {
                index: 2,
                quantity: 0,
                locked: false,
            },
        );
        assert!(state.furnishings.is_empty(), "quantity zero");

        furnishing(&mut state, &attr(1, 2, 2, BED));
        furnishing(&mut state, &attr(1, 2, 2, &[]));
        assert!(state.furnishings.is_empty(), "taken down in Layout");
    }

    fn list(category: u8, index: u8, item_no: u16, quantity: u32) -> ItemList {
        let mut body = [0u8; 12];
        body[0..4].copy_from_slice(&quantity.to_le_bytes());
        body[4..6].copy_from_slice(&item_no.to_le_bytes());
        body[6] = category;
        body[7] = index;
        ItemList::decode(&body).unwrap()
    }

    #[test]
    fn the_layout_mirror_lists_safe_furnishings_and_their_placements() {
        let mut safes = SafeFurnishings::default();
        safes.apply_attr(&attr(1, 3, 217, &[]));
        safes.apply_attr(&attr(1, 1, 2, BED));
        safes.apply_list(&list(1, 2, 23, 1));
        // Herb Seeds and inventory items are not Layout rows.
        safes.apply_list(&list(1, 4, 572, 12));
        safes.apply_list(&list(0, 5, 2, 1));
        safes.apply_list(&list(9, 1, 217, 1));
        assert_eq!(safes.rows(1), [(1, 2), (2, 23), (3, 217)]);
        assert_eq!(safes.rows(9), [(1, 217)]);
        let placed: Vec<_> = safes.placed(0).iter().map(|p| (p.slot, p.row)).collect();
        assert_eq!(placed, [(1, 6)]);
        assert!(safes.placed(1).is_empty());

        // An item list for the same item keeps the placement.
        safes.apply_list(&list(1, 1, 2, 1));
        assert_eq!(safes.placed(0).len(), 1);
        safes.apply_attr(&attr(1, 1, 2, &[]));
        assert!(safes.placed(0).is_empty(), "removed in Layout");
        let mut num = [0u8; 8];
        num[4..6].copy_from_slice(&[1, 3]);
        safes.apply_num(&ItemNum::decode(&num).unwrap());
        safes.apply_list(&list(1, 2, 0, 0));
        assert_eq!(safes.rows(1), [(1, 2)]);
    }

    #[test]
    fn the_same_slot_in_another_container_is_independent() {
        let mut state = SessionState::default();
        furnishing(&mut state, &attr(1, 2, 2, BED));
        furnishing(&mut state, &attr(9, 2, 23, BED));
        apply(&mut state, 9, slot(2, 0, 0));
        assert_eq!(state.furnishings.len(), 1);
        assert_eq!(state.furnishings[0].container, 1);
    }
}
