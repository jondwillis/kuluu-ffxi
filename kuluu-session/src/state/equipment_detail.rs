use super::{InventoryUpdate, SessionState};
use kuluu_snapshot::{ItemAugments, ItemEscutcheon};

impl SessionState {
    pub(super) fn apply_equipment_detail_update(
        &mut self,
        container: u8,
        update: &InventoryUpdate,
    ) {
        let (slot, preserve_item, augments, escutcheon) = match update {
            InventoryUpdate::SlotChanged { slot } => (
                slot.index,
                (slot.quantity > 0).then_some(slot.item_no),
                None,
                None,
            ),
            InventoryUpdate::QuantityChanged {
                index, quantity: 0, ..
            } => (*index, None, None, None),
            InventoryUpdate::EquipmentDetailChanged {
                index,
                item_no,
                words,
                escutcheon,
            } => (
                *index,
                None,
                words.map(|words| ItemAugments {
                    container,
                    slot: *index,
                    item: *item_no,
                    words,
                }),
                escutcheon.map(|progress| ItemEscutcheon {
                    container,
                    slot: *index,
                    item: *item_no,
                    progress,
                }),
            ),
            _ => return,
        };
        let key = (container, slot);
        update_slot(
            &mut self.item_augments,
            key,
            preserve_item,
            augments,
            |entry| ((entry.container, entry.slot), entry.item),
        );
        update_slot(
            &mut self.item_escutcheons,
            key,
            preserve_item,
            escutcheon,
            |entry| ((entry.container, entry.slot), entry.item),
        );
    }
}

fn update_slot<T>(
    entries: &mut Vec<T>,
    key: (u8, u8),
    preserve_item: Option<u16>,
    replacement: Option<T>,
    identity: impl Fn(&T) -> ((u8, u8), u16),
) {
    match entries.binary_search_by_key(&key, |entry| identity(entry).0) {
        Ok(i) => {
            if let Some(entry) = replacement {
                entries[i] = entry;
            } else if Some(identity(&entries[i]).1) != preserve_item {
                entries.remove(i);
            }
        }
        Err(i) => {
            if let Some(entry) = replacement {
                entries.insert(i, entry);
            }
        }
    }
}
