//! Placed Mog House furnishings, decoded once from s2c 0x020 extdata.

use std::collections::BTreeMap;

use ffxi_dat::furnishing::{carried_footprint, FurnishingTable};
use ffxi_proto::decode::{FlowerpotExtdata, FurnishingExtdata, ItemAttr, ItemList, ItemNum};
use ffxi_proto::map::container::LOC_STORAGE;
use kuluu_snapshot::{FurnishingPlacement, GardeningPot, LayoutCell};
use serde::{Deserialize, Serialize};

/// Item ids the reference builds as furniture. Its furniture model map
/// (`FFXiMain.dll` 30261102_0 VA 0x101CE3D0) gives no model to
/// `0x200..0xE00`, and crystals start at `0x1000`.
pub fn is_furnishing_item(item_no: u16) -> bool {
    matches!(item_no, 1..0x200 | 0xE00..0x1000)
}

/// Where a mannequin's extdata holds its race and pose
/// (vendor/server/src/map/items/exdata/mannequin.h).
const MANNEQUIN_RACE_AT: usize = 18;
const MANNEQUIN_POSE_AT: usize = 19;
/// The eight equipment bytes of a mannequin's extdata. Each is the Storage slot
/// of the item worn, or 0.
const MANNEQUIN_EQUIP_AT: usize = 10;

/// The slots a mannequin has: main, sub, ranged, head, body, hands, legs and
/// feet, as c2s 0x03B numbers them.
pub const MANNEQUIN_SLOTS: usize = 8;

/// The equipment slot bit of each mannequin slot, in an item's DAT slot mask.
const MANNEQUIN_SLOT_BITS: [u8; MANNEQUIN_SLOTS] = [0, 1, 2, 4, 5, 6, 7, 8];

/// What an item's DAT record says about where it can be worn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GearFit {
    pub slot_mask: u16,
    /// Bit `n` is set when race `n` can wear the item.
    pub races_mask: u16,
}

impl GearFit {
    /// Whether the item goes in mannequin slot `equip_slot`.
    pub fn takes_slot(self, equip_slot: usize) -> bool {
        MANNEQUIN_SLOT_BITS
            .get(equip_slot)
            .is_some_and(|&bit| self.slot_mask & (1 << bit) != 0)
    }

    pub fn takes_any_slot(self) -> bool {
        (0..MANNEQUIN_SLOTS).any(|slot| self.takes_slot(slot))
    }

    pub fn takes_race(self, race: u8) -> bool {
        race < 16 && self.races_mask & (1 << race) != 0
    }
}

/// The kind of a c2s 0x03B request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DressKind {
    Equip = 1,
    Unequip = 2,
    UnequipAll = 5,
}

/// A change to what a placed mannequin wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MannequinDress {
    pub kind: DressKind,
    pub container: u8,
    pub slot: u8,
    pub equip_slot: u8,
    /// The Storage slot of the item, or 0 for Unequip All.
    pub storage_slot: u8,
}

/// The placed cell of the item in `attr`, or `None` when it is not placed.
pub fn placement(attr: &ItemAttr) -> Option<FurnishingPlacement> {
    let cell = FurnishingExtdata::decode(&attr.extdata)?;
    let pot = FlowerpotExtdata::decode(&attr.extdata);
    Some(FurnishingPlacement {
        container: attr.category,
        slot: attr.index,
        item: attr.item_no,
        floor: cell.floor,
        column: cell.column,
        level: cell.level,
        row: cell.row,
        rotation: cell.rotation,
        growth: pot.stage,
        seed: pot.seed,
        mannequin: doll(attr).map(|(race, pose)| kuluu_snapshot::Mannequin {
            race,
            pose,
            look: [0; 9],
        }),
    })
}

/// The safes whose furnishings Layout lists and places: Mog Safe and Mog Safe 2.
pub const LAYOUT_CONTAINERS: [u8; 2] = [1, 9];

/// A Layout placement or rearrangement that the session sends as c2s 0x0FA.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutPlacement {
    /// The floor of the room: 0, or 1 on the second floor.
    pub floor: u8,
    pub container: u8,
    pub slot: u8,
    pub item: u16,
    pub column: i8,
    /// The height the furnishing stands at, in level steps.
    pub level: i8,
    pub row: i8,
    pub rotation: i8,
}

/// Fire Crystal to Dark Crystal.
const GARDENING_CRYSTALS: std::ops::RangeInclusive<u16> = 4096..=4103;

/// What Gardening does with an item, from its DAT item type. In the item DAT
/// of game build 30261102_0 the flowerpots 216 to 221 have type 12 and the
/// Herb, Vegetable, Fruit, Grain and Wildgrass Seeds have type 11. The
/// reference listed a Brass Flowerpot as a pot and Herb Seeds as seeds
/// (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GardeningKind {
    Flowerpot,
    Seeds,
}

impl GardeningKind {
    const FLOWERPOT_TYPE: u8 = 12;
    const SEEDS_TYPE: u8 = 11;

    pub fn from_item_type(item_type: u8) -> Option<Self> {
        match item_type {
            Self::FLOWERPOT_TYPE => Some(Self::Flowerpot),
            Self::SEEDS_TYPE => Some(Self::Seeds),
            _ => None,
        }
    }
}

/// One item of a Layout safe.
#[derive(Debug, Clone, Copy)]
struct SafeItem {
    item: u16,
    quantity: u32,
    placement: Option<FurnishingPlacement>,
    pot: FlowerpotExtdata,
    /// The Storage slots a mannequin wears. Zero for any other item.
    worn: [u8; MANNEQUIN_SLOTS],
    /// The race and pose of a mannequin, placed or not.
    doll: Option<(u8, u8)>,
}

/// The equipment bytes of `attr` when it is a mannequin.
fn worn(attr: &ItemAttr) -> [u8; MANNEQUIN_SLOTS] {
    let mut worn = [0; MANNEQUIN_SLOTS];
    if ffxi_dat::furnishing::is_mannequin(attr.item_no) {
        worn.copy_from_slice(&attr.extdata[MANNEQUIN_EQUIP_AT..][..MANNEQUIN_SLOTS]);
    }
    worn
}

/// The race and pose of `attr` when it is a mannequin.
fn doll(attr: &ItemAttr) -> Option<(u8, u8)> {
    ffxi_dat::furnishing::is_mannequin(attr.item_no).then(|| {
        (
            attr.extdata[MANNEQUIN_RACE_AT],
            attr.extdata[MANNEQUIN_POSE_AT],
        )
    })
}

/// The items of the Layout safes, kept by the session loop from s2c 0x01F,
/// 0x020 and 0x01E, so that the Layout and Gardening menus can list them.
#[derive(Debug, Default, Clone)]
pub struct SafeFurnishings {
    slots: BTreeMap<(u8, u8), SafeItem>,
    /// The Gardening kind of each item seen, or `None` for other items.
    kinds: BTreeMap<u16, Option<GardeningKind>>,
    /// The item in each Storage slot, which dresses the mannequins.
    storage: BTreeMap<u8, u16>,
    /// The fit of each Storage item seen, or `None` for an item not worn.
    fits: BTreeMap<u16, Option<GearFit>>,
    /// The install's furnishing table, read once a furnishing stands on another.
    table: Option<FurnishingTable>,
}

impl SafeFurnishings {
    /// s2c 0x01F: an item in a slot. The same item keeps its placement.
    pub fn apply_list(&mut self, list: &ItemList) {
        if list.category == LOC_STORAGE {
            self.set_storage(list.index, list.item_no, list.quantity);
            return;
        }
        if !LAYOUT_CONTAINERS.contains(&list.category) {
            return;
        }
        let key = (list.category, list.index);
        if list.item_no == 0 || list.quantity == 0 {
            self.slots.remove(&key);
            return;
        }
        match self.slots.get_mut(&key) {
            Some(slot) if slot.item == list.item_no => slot.quantity = list.quantity,
            _ => {
                self.slots.insert(
                    key,
                    SafeItem {
                        item: list.item_no,
                        quantity: list.quantity,
                        placement: None,
                        pot: FlowerpotExtdata::decode(&[0; 24]),
                        worn: [0; MANNEQUIN_SLOTS],
                        doll: None,
                    },
                );
            }
        }
    }

    /// s2c 0x020: an item with its extdata, which holds the placement and
    /// the flowerpot state.
    pub fn apply_attr(&mut self, attr: &ItemAttr) {
        if attr.category == LOC_STORAGE {
            self.set_storage(attr.index, attr.item_no, attr.quantity);
            return;
        }
        if !LAYOUT_CONTAINERS.contains(&attr.category) {
            return;
        }
        let key = (attr.category, attr.index);
        if attr.item_no == 0 || attr.quantity == 0 {
            self.slots.remove(&key);
        } else {
            self.slots.insert(
                key,
                SafeItem {
                    item: attr.item_no,
                    quantity: attr.quantity,
                    placement: placement(attr),
                    pot: FlowerpotExtdata::decode(&attr.extdata),
                    worn: worn(attr),
                    doll: doll(attr),
                },
            );
        }
    }

    /// s2c 0x01E: a quantity change. Zero empties the slot.
    pub fn apply_num(&mut self, num: &ItemNum) {
        if num.category == LOC_STORAGE && num.quantity == 0 {
            self.storage.remove(&num.index);
        }
        if !LAYOUT_CONTAINERS.contains(&num.category) {
            return;
        }
        let key = (num.category, num.index);
        if num.quantity == 0 {
            self.slots.remove(&key);
        } else if let Some(slot) = self.slots.get_mut(&key) {
            slot.quantity = num.quantity;
        }
    }

    fn set_storage(&mut self, slot: u8, item: u16, quantity: u32) {
        // Slot 0 holds no item: a mannequin byte of 0 means nothing worn.
        if slot == 0 {
            return;
        }
        if item == 0 || quantity == 0 {
            self.storage.remove(&slot);
        } else {
            self.storage.insert(slot, item);
        }
    }

    /// Records the fit of each new Storage item, from `gear_fit`, its DAT
    /// slot and race masks.
    pub fn classify_gear(&mut self, mut gear_fit: impl FnMut(u16) -> Option<GearFit>) {
        for &item in self.storage.values() {
            self.fits
                .entry(item)
                .or_insert_with(|| gear_fit(item).filter(|fit| fit.takes_any_slot()));
        }
    }

    pub fn storage_holds_items(&self) -> bool {
        !self.storage.is_empty()
    }

    /// The Storage items a mannequin can wear in some slot, as (slot, item,
    /// fit), in slot order.
    pub fn gear(&self) -> impl Iterator<Item = (u8, u16, GearFit)> + '_ {
        self.storage.iter().filter_map(|(&slot, &item)| {
            let fit = self.fits.get(&item).copied().flatten()?;
            Some((slot, item, fit))
        })
    }

    /// The item in Storage `slot`.
    pub fn stored(&self, slot: u8) -> Option<u16> {
        self.storage.get(&slot).copied()
    }

    /// The Storage slots the mannequin in `container` `slot` wears.
    pub fn worn_by(&self, container: u8, slot: u8) -> [u8; MANNEQUIN_SLOTS] {
        self.slots
            .get(&(container, slot))
            .map_or([0; MANNEQUIN_SLOTS], |item| item.worn)
    }

    /// Whether a mannequin other than the one in `container` `slot` wears the
    /// item in Storage slot `storage_slot`.
    pub fn worn_elsewhere(&self, container: u8, slot: u8, storage_slot: u8) -> bool {
        self.slots
            .iter()
            .any(|(&key, item)| key != (container, slot) && item.worn.contains(&storage_slot))
    }

    /// Records the Gardening kind of each new item, from `item_type`, its
    /// DAT item type.
    pub fn classify(&mut self, mut item_type: impl FnMut(u16) -> Option<u8>) {
        for slot in self.slots.values() {
            self.kinds
                .entry(slot.item)
                .or_insert_with(|| item_type(slot.item).and_then(GardeningKind::from_item_type));
        }
    }

    fn kind(&self, item: u16) -> Option<GardeningKind> {
        self.kinds.get(&item).copied().flatten()
    }

    /// The furnishings of `container` that Layout lists on `floor` as (slot,
    /// item), in slot order. The reference left out the ones standing on the
    /// other floor
    /// (docs/mog-house-layout-cursor-paired-implement-1462-w88-20261223.json).
    pub fn rows(&self, container: u8, floor: u8) -> Vec<(u8, u16)> {
        self.slots
            .range((container, 0)..=(container, u8::MAX))
            .filter(|(_, slot)| is_furnishing_item(slot.item))
            .filter(|(_, slot)| slot.placement.is_none_or(|placed| placed.floor == floor))
            .map(|(&(_, index), slot)| (index, slot.item))
            .collect()
    }

    /// The race and pose of the mannequin in `container` `slot`.
    pub fn mannequin(&self, container: u8, slot: u8) -> Option<(u8, u8)> {
        self.slots.get(&(container, slot))?.doll
    }

    /// The furnishings placed on `floor`, in container and slot order.
    pub fn placed(&self, floor: u8) -> Vec<FurnishingPlacement> {
        self.slots
            .values()
            .filter_map(|slot| slot.placement)
            .filter(|placement| placement.floor == floor)
            .collect()
    }

    /// Reads the furnishing table with `open` when a furnishing first stands above the floor.
    /// Without an install nothing is known to carry another.
    pub fn read_table(&mut self, open: impl FnOnce() -> Option<FurnishingTable>) {
        let stacked = |slot: &SafeItem| slot.placement.is_some_and(|placed| placed.level != 0);
        if self.table.is_none() && self.slots.values().any(stacked) {
            self.table = Some(open().unwrap_or_default());
        }
    }

    /// The column, row and rotation of `rider` after the furnishing `surface` under it moves from
    /// `from` to `to`. Without the table it keeps its offset and rotation.
    pub fn carried_cell(
        &self,
        surface: u16,
        from: LayoutCell,
        to: LayoutCell,
        rider: &FurnishingPlacement,
    ) -> (i8, i8, i8) {
        let cells = |item, column, row, rotation| {
            let record = self.table.as_ref()?.record(item)?;
            Some(record.footprint_at(column, row, rotation))
        };
        let pair = cells(surface, from.column, from.row, from.rotation).zip(cells(
            rider.item,
            rider.column,
            rider.row,
            rider.rotation,
        ));
        let Some((surface, footprint)) = pair else {
            return (
                rider
                    .column
                    .saturating_add(to.column.saturating_sub(from.column)),
                rider.row.saturating_add(to.row.saturating_sub(from.row)),
                rider.rotation,
            );
        };
        let quarters = from.rotation.wrapping_sub(to.rotation).rem_euclid(4);
        let moved = carried_footprint(surface, (to.column, to.row), quarters, footprint);
        let rotation = rider.rotation.wrapping_sub(quarters).rem_euclid(4);
        (moved.column, moved.row, rotation)
    }

    /// Whether another furnishing of the same floor stands on `placed`: it is higher and shares a
    /// cell. A wall furnishing takes no cell.
    pub fn carries(&self, placed: &FurnishingPlacement) -> bool {
        let footprint = |placed: &FurnishingPlacement| {
            let record = self.table.as_ref()?.record(placed.item)?;
            (!record.is_wall())
                .then(|| record.footprint_at(placed.column, placed.row, placed.rotation))
        };
        footprint(placed).is_some_and(|cells| {
            self.placed(placed.floor).iter().any(|other| {
                other.level > placed.level
                    && footprint(other).is_some_and(|above| above.overlaps(cells))
            })
        })
    }

    /// The flowerpots and the mannequins placed in both safes, on any floor.
    pub fn placed_pots_and_mannequins(&self) -> (usize, usize) {
        let placed = || self.slots.values().filter(|slot| slot.placement.is_some());
        (
            placed()
                .filter(|slot| self.kind(slot.item) == Some(GardeningKind::Flowerpot))
                .count(),
            placed()
                .filter(|slot| ffxi_dat::furnishing::is_mannequin(slot.item))
                .count(),
        )
    }

    /// Whether `item` is a flowerpot. Only an item that a safe held is known.
    pub fn is_flowerpot(&self, item: u16) -> bool {
        self.kind(item) == Some(GardeningKind::Flowerpot)
    }

    /// Whether `container` holds a placed flowerpot, on any floor.
    pub fn has_placed_pot(&self, container: u8) -> bool {
        self.slots
            .range((container, 0)..=(container, u8::MAX))
            .any(|(_, slot)| {
                slot.placement.is_some() && self.kind(slot.item) == Some(GardeningKind::Flowerpot)
            })
    }

    /// The flowerpots of `container` placed on `floor`, in slot order.
    pub fn placed_pots(&self, container: u8, floor: u8) -> Vec<GardeningPot> {
        self.slots
            .range((container, 0)..=(container, u8::MAX))
            .filter(|(_, slot)| {
                self.kind(slot.item) == Some(GardeningKind::Flowerpot)
                    && slot.placement.is_some_and(|placed| placed.floor == floor)
            })
            .map(|(&(_, index), slot)| GardeningPot {
                container,
                slot: index,
                item: slot.item,
            })
            .collect()
    }

    /// The flowerpots placed on `floor` that hold a plant, in container and
    /// slot order. Remove All would destroy their plants.
    pub fn growing_pots(&self, floor: u8) -> Vec<FurnishingPlacement> {
        let growing: Vec<(u8, u8)> = LAYOUT_CONTAINERS
            .iter()
            .flat_map(|&container| self.placed_pots(container, floor))
            .filter(|&pot| self.pot_state(pot).is_some_and(|state| state.stage != 0))
            .map(|pot| (pot.container, pot.slot))
            .collect();
        self.placed(floor)
            .into_iter()
            .filter(|placed| growing.contains(&(placed.container, placed.slot)))
            .collect()
    }

    /// The seeds in `container` as (slot, item), in slot order.
    pub fn seeds(&self, container: u8) -> Vec<(u8, u16)> {
        self.slots
            .range((container, 0)..=(container, u8::MAX))
            .filter(|(_, slot)| self.kind(slot.item) == Some(GardeningKind::Seeds))
            .map(|(&(_, index), slot)| (index, slot.item))
            .collect()
    }

    /// The crystals in `container` as (slot, item), in slot order. The pinned
    /// FFXiMain lets only item ids 0x1000 to 0x1007 be picked
    /// (function 0x10208860).
    pub fn crystals(&self, container: u8) -> Vec<(u8, u16)> {
        self.slots
            .range((container, 0)..=(container, u8::MAX))
            .filter(|(_, slot)| GARDENING_CRYSTALS.contains(&slot.item))
            .map(|(&(_, index), slot)| (index, slot.item))
            .collect()
    }

    /// The planting state of the flowerpot `pot`, or `None` when its slot no
    /// longer holds it.
    pub fn pot_state(&self, pot: GardeningPot) -> Option<FlowerpotExtdata> {
        self.slots
            .get(&(pot.container, pot.slot))
            .filter(|slot| slot.item == pot.item)
            .map(|slot| slot.pot)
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
                lock_flg: 0,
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
                lock_flg: 0,
            },
        );
        assert!(state.furnishings.is_empty(), "quantity zero");

        furnishing(&mut state, &attr(1, 2, 2, BED));
        furnishing(&mut state, &attr(1, 2, 2, &[]));
        assert!(state.furnishings.is_empty(), "taken down in Layout");
    }

    #[test]
    fn a_placed_mannequin_takes_race_and_pose_from_its_extdata() {
        let mut extdata = [0u8; 24];
        extdata[1] = 0x40;
        extdata[MANNEQUIN_RACE_AT] = 3;
        extdata[MANNEQUIN_POSE_AT] = 2;
        let placed = placement(&attr(1, 4, 258, &extdata)).expect("placed");
        let mannequin = placed.mannequin.expect("a mannequin");
        assert_eq!((mannequin.race, mannequin.pose), (3, 2));
        assert!(placement(&attr(1, 4, 2, &extdata))
            .expect("placed")
            .mannequin
            .is_none());
    }

    #[test]
    fn a_stored_mannequin_keeps_its_race_and_pose() {
        let mut extdata = [0u8; 24];
        extdata[MANNEQUIN_RACE_AT] = 3;
        extdata[MANNEQUIN_POSE_AT] = 2;
        let mut safe = SafeFurnishings::default();
        safe.apply_attr(&attr(1, 4, 258, &extdata));
        assert!(safe.placed(0).is_empty(), "not placed");
        assert_eq!(safe.mannequin(1, 4), Some((3, 2)));
        safe.apply_attr(&attr(1, 5, 2, &extdata));
        assert_eq!(safe.mannequin(1, 5), None);
    }

    #[test]
    fn a_zone_change_drops_every_placement() {
        let mut state = SessionState::default();
        furnishing(&mut state, &attr(1, 7, 2, BED));
        state.apply_event(&AgentEvent::ZoneChanged {
            from: Some(230),
            to: 230,
            myroom: None,
            mog_zone_flag: false,
        });
        assert!(state.furnishings.is_empty());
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
        assert_eq!(safes.rows(1, 0), [(1, 2), (2, 23), (3, 217)]);
        assert_eq!(safes.rows(9, 0), [(1, 217)]);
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
        assert_eq!(safes.rows(1, 0), [(1, 2)]);
    }

    #[test]
    fn gardening_lists_placed_pots_and_seeds_by_their_item_type() {
        let mut safes = SafeFurnishings::default();
        let placed_pot = [0, 0x40, 0, 0, 0, 0, 8, 0, 9];
        safes.apply_attr(&attr(1, 1, 217, &placed_pot));
        safes.apply_attr(&attr(1, 2, 218, &[]));
        safes.apply_list(&list(1, 3, 572, 3));
        safes.apply_attr(&attr(1, 4, 2, BED));
        safes.apply_list(&list(9, 5, 572, 2));
        safes.classify(|item| match item {
            217 | 218 => Some(12),
            572 => Some(11),
            _ => Some(10),
        });
        let pot = GardeningPot {
            container: 1,
            slot: 1,
            item: 217,
        };
        assert_eq!(
            safes.placed_pots(1, 0),
            [pot],
            "the unplaced pot is not listed"
        );
        assert!(safes.placed_pots(1, 1).is_empty());
        assert_eq!(safes.seeds(1), [(3, 572)]);
        assert_eq!(safes.seeds(9), [(5, 572)]);

        assert_eq!(safes.pot_state(pot).map(|pot| pot.stage), Some(0));
        let sown = [1, 0x40, 0, 0, 2, 0x19, 8, 0, 9];
        safes.apply_attr(&attr(1, 1, 217, &sown));
        assert_eq!(safes.pot_state(pot).map(|pot| pot.stage), Some(1));
        safes.apply_attr(&attr(1, 1, 217, &placed_pot));
        assert_eq!(
            safes.pot_state(pot).map(|pot| pot.stage),
            Some(0),
            "Empty Pot clears byte 0"
        );
        safes.apply_attr(&attr(1, 7, 4096, &[]));
        safes.apply_attr(&attr(1, 8, 4104, &[]));
        assert_eq!(safes.crystals(1), [(7, 4096)], "a cluster is not offered");

        // A seed stack that runs out leaves the list.
        let mut num = [0u8; 8];
        num[4..6].copy_from_slice(&[1, 3]);
        safes.apply_num(&ItemNum::decode(&num).unwrap());
        assert!(safes.seeds(1).is_empty());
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
