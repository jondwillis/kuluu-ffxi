use std::path::Path;
use std::sync::Mutex;

use ffxi_proto::autotranslate::NameResolver;

use crate::archive::DatRoot;
use crate::item_dat::ItemTable;
use crate::key_item::KeyItemTable;

const UNUSED_ITEM_NAME: &str = ".";

/// The lookups this table keeps until a caller takes them.
const PENDING_LOOKUPS_MAX: usize = 200;

/// The item ids whose names were looked up since the last take. The client
/// lists such items in its Auto-Translate Items category
/// (docs/charts/chat-auto-translate-items.md#items-category-producers-order-and-lifetime).
#[derive(Debug, Default)]
pub struct ItemLookups(Mutex<Vec<u16>>);

impl ItemLookups {
    pub fn note(&self, item_id: u16) {
        let Ok(mut ids) = self.0.lock() else {
            return;
        };
        if item_id == 0 || ids.contains(&item_id) {
            return;
        }
        if ids.len() == PENDING_LOOKUPS_MAX {
            ids.remove(0);
        }
        ids.push(item_id);
    }

    /// The ids in lookup order.
    pub fn take(&self) -> Vec<u16> {
        self.0
            .lock()
            .map(|mut ids| std::mem::take(&mut *ids))
            .unwrap_or_default()
    }
}

#[derive(Default)]
pub struct InstalledNames {
    items: ItemTable,
    key_items: KeyItemTable,
    pub item_lookups: ItemLookups,
}

impl InstalledNames {
    pub fn open_from_root(root: &DatRoot) -> InstalledNames {
        InstalledNames {
            items: ItemTable::open_from_root(root),
            key_items: KeyItemTable::open_from_root(root),
            item_lookups: ItemLookups::default(),
        }
    }

    pub fn open(root_dir: &Path) -> InstalledNames {
        InstalledNames {
            items: ItemTable::open(root_dir),
            key_items: KeyItemTable::open(root_dir),
            item_lookups: ItemLookups::default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.key_items.is_empty()
    }
}

impl NameResolver for InstalledNames {
    fn item_name(&self, item_id: u16) -> Option<String> {
        self.item_lookups.note(item_id);
        self.items
            .name(item_id)
            .filter(|name| !name.is_empty() && name != UNUSED_ITEM_NAME)
    }

    fn key_item_name(&self, key_item_id: u16) -> Option<String> {
        self.key_items.lookup(key_item_id).map(str::to_string)
    }
}
