//! Placed Mog House furnishings, decoded once from s2c 0x020 extdata.

use ffxi_proto::decode::{FurnishingExtdata, ItemAttr};
use kuluu_snapshot::FurnishingPlacement;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{AgentEvent, InventoryUpdate, ItemSlot, SessionState};

    fn attr(category: u8, index: u8, item_no: u16, extdata: &[u8]) -> ItemAttr {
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

    const BED: &[u8] = &[0, 0x40, 0, 0, 0, 0, 0, 0, 6];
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
