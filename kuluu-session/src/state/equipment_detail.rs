use super::{InventoryUpdate, SessionState};
use kuluu_snapshot::{
    ItemAugmentHeader, ItemAugments, ItemEscutcheon, ItemHelpLine, ItemSignature,
};

impl SessionState {
    pub(super) fn apply_equipment_detail_update(
        &mut self,
        container: u8,
        update: &InventoryUpdate,
    ) {
        let (slot, preserve_item, augments, header, escutcheon, help_line, signature) = match update
        {
            InventoryUpdate::SlotChanged { slot } => (
                slot.index,
                (slot.quantity > 0).then_some(slot.item_no),
                None,
                None,
                None,
                None,
                None,
            ),
            InventoryUpdate::QuantityChanged {
                index, quantity: 0, ..
            } => (*index, None, None, None, None, None, None),
            InventoryUpdate::EquipmentDetailChanged {
                index,
                item_no,
                words,
                escutcheon,
                augment_header,
                help_line,
                signature,
            } => (
                *index,
                None,
                words.map(|words| ItemAugments {
                    container,
                    slot: *index,
                    item: *item_no,
                    words,
                }),
                augment_header.map(|extdata| ItemAugmentHeader {
                    container,
                    slot: *index,
                    item: *item_no,
                    kind: extdata[0],
                    sub_kind: extdata[1],
                    extdata,
                }),
                escutcheon.map(|progress| ItemEscutcheon {
                    container,
                    slot: *index,
                    item: *item_no,
                    progress,
                }),
                help_line.as_ref().map(|help| ItemHelpLine {
                    container,
                    slot: *index,
                    item: *item_no,
                    line: help.line.clone(),
                    item_type: help.item_type,
                    greyed: help.greyed,
                }),
                signature.as_ref().map(|names| ItemSignature {
                    container,
                    slot: *index,
                    item: *item_no,
                    names: names.clone(),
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
            &mut self.item_augment_headers,
            key,
            preserve_item,
            header,
            |entry| ((entry.container, entry.slot), entry.item),
        );
        update_slot(
            &mut self.item_escutcheons,
            key,
            preserve_item,
            escutcheon,
            |entry| ((entry.container, entry.slot), entry.item),
        );
        update_slot(
            &mut self.item_help_lines,
            key,
            preserve_item,
            help_line,
            |entry| ((entry.container, entry.slot), entry.item),
        );
        update_slot(
            &mut self.item_signatures,
            key,
            preserve_item,
            signature,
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
