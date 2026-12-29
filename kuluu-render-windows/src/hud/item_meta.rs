use ffxi_dat::item_dat::ItemTable;
use web_time::{SystemTime, UNIX_EPOCH};

use kuluu_snapshot::{InventoryItem, SceneSnapshot};

/// One semantic item display-name provider. The item DAT holds two names: the
/// list name ("Sardine Ball") and the chat-log name ("Ball of sardine paste").
/// Lists read the first and detail titles capitalize the second. Without the
/// DAT both fall back to the bundled packet-table name.
pub struct ItemDisplayName;

impl ItemDisplayName {
    /// The name an item list shows, such as "Sardine Ball".
    pub fn list(table: Option<&ItemTable>, item_no: u16) -> String {
        table
            .and_then(|t| t.lookup(item_no))
            .map(|item| item.name)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| Self::fallback(item_no))
    }

    /// The name a detail card titles the item with, such as "Ball of sardine
    /// paste": the DAT log name with a capital first letter.
    pub fn detail(table: Option<&ItemTable>, item_no: u16) -> String {
        table
            .and_then(|t| t.lookup(item_no))
            .map(|item| detail_title(&item.log_name))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| Self::fallback(item_no))
    }

    fn fallback(item_no: u16) -> String {
        ffxi_vocab::item_names::lookup(item_no)
            .map(str::to_string)
            .unwrap_or_else(|| format!("Item #{item_no}"))
    }
}

/// A log name with a capital first letter: "onion sword" reads "Onion sword".
pub fn detail_title(log_name: &str) -> String {
    let mut chars = log_name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct ItemStatic {
    pub name: String,
    /// The DAT log name ("onion sword"); the detail box titles items with it.
    pub log_name: String,
    pub description: String,

    pub slot_mask: u32,

    pub jobs_mask: u32,

    pub races_mask: u16,
    pub level: u16,
    /// The `<Item Level:N>` value; 0 when the card prints no item-level row.
    pub item_level: u8,
    /// A weapon's combat skill id; 0 for everything else.
    pub skill: u8,

    pub flags: u16,
    /// The DAT item type word; badges read types 4 and 5 for augmentation.
    pub item_type: u8,

    pub max_charges: Option<u8>,

    pub recast_base: Option<u32>,

    /// The full equip/activation delay in seconds from the item DAT's
    /// preparation scalar; `None` when the item has no such delay.
    pub equip_delay: Option<u32>,

    pub furnishing: Option<ffxi_dat::item_dat::Furnishing>,
}

#[derive(Debug, Clone, Default)]
pub struct ItemDetail {
    pub static_: Option<ItemStatic>,

    pub charges_remaining: Option<u8>,

    /// `(remaining_secs, base_secs)` recast: live countdown over the static
    /// reuse delay. Both in whole seconds (a 24h enchant is 86400 > u16).
    pub recast: Option<(u32, u32)>,

    /// `(remaining_secs, full_secs)` equip delay: the remaining delay while
    /// the item is equipped, or the full delay while it is not.
    pub equip_delay: Option<(u32, u32)>,

    pub quantity: u32,

    /// The held item's exdata line, such as a fish's measurements.
    pub help_line: Option<String>,

    /// The exdata line draws in grey.
    pub help_line_greyed: bool,

    /// The name the held item is signed with.
    pub signature: Option<String>,
}

/// Current Vana'diel timestamp (Earth seconds since the vanadiel epoch) from
/// wall-clock, matching the server's `next_use_vana_ts` frame.
pub fn now_vana_ts() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        .saturating_sub(ffxi_vocab::vana_time::VANA_EPOCH_UNIX) as u32
}

/// A charged item is unusable when it has no charges left or its recast has not
/// elapsed. Non-charged items (`charges_remaining` is `None`) are never greyed
/// by this predicate. Job/level/zone/status gating is server-side and
/// deliberately not reproduced here (see kuluu-ng3o notes).
///
/// The NoSelect lock outranks both, and covers the several seconds between a use starting and
/// the recast arriving: without it a one-charge item reads ready again the moment its "uses a"
/// line prints, and stays that way until the item state exits.
pub fn item_unusable(item: &InventoryItem, now_vana: u32) -> bool {
    if item.unselectable {
        return true;
    }
    match item.charges_remaining {
        None => false,
        Some(0) => true,
        Some(_) => {
            item.ready == Some(false)
                || latest_ready_timestamp(item).is_some_and(|ts| ts > now_vana)
        }
    }
}

fn latest_ready_timestamp(item: &InventoryItem) -> Option<u32> {
    item.next_use_vana_ts
        .into_iter()
        .chain(item.use_delay_end_vana_ts)
        .max()
}

/// Seconds until the item's next use: the server's next-use timestamp, or 0
/// when the slot carries none.
fn next_use_remaining(item: &InventoryItem, now_vana: u32) -> u32 {
    item.next_use_vana_ts
        .map(|ts| ts.saturating_sub(now_vana))
        .unwrap_or(0)
}

/// Seconds left of the item's equip delay: the server's equip-delay end, or 0
/// once it has elapsed.
fn equip_delay_remaining(item: &InventoryItem, now_vana: u32) -> u32 {
    item.use_delay_end_vana_ts
        .map(|ts| ts.saturating_sub(now_vana))
        .unwrap_or(0)
}

/// Whether an inventory item is worn. The snapshot names worn items by number
/// only, so a locked copy of a worn item number counts; linkshells are locked
/// but never in `equipped`.
pub fn is_equipped(item: &InventoryItem, snapshot: &SceneSnapshot) -> bool {
    item.locked && snapshot.equipped.contains(&Some(item.item_no))
}

/// The exact inventory instance at `(container, index)`. Charges/recast are
/// per-instance, so callers with a focused slot resolve it here rather than by
/// item id (two copies of a charged item can be in different states).
pub fn find_slot(snapshot: &SceneSnapshot, container: u8, index: u8) -> Option<&InventoryItem> {
    snapshot
        .containers
        .iter()
        .flat_map(|c| c.items.iter())
        .find(|it| it.container == container && it.index == index)
}

/// The augments of the exact instance at `(container, slot)`; an entry for
/// another item number in that slot is stale and does not count.
pub fn find_augments(
    snapshot: &SceneSnapshot,
    container: u8,
    slot: u8,
    item_no: u16,
) -> Option<&kuluu_snapshot::ItemAugments> {
    snapshot
        .item_augments
        .iter()
        .find(|a| a.container == container && a.slot == slot && a.item == item_no)
}

/// Where a detail card reads the item instance whose signature, help line,
/// charges and recast it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemInstance {
    /// The exact inventory item at this container and slot.
    Slot { container: u8, index: u8 },
    /// The first inventory item with the same item number, for callers that
    /// name an item without its slot.
    InventoryItem,
    /// No inventory instance, such as a delivery parcel: the card shows only
    /// the item's static data.
    Detached,
}

impl ItemInstance {
    /// The exact slot when the caller has one, otherwise [`Self::InventoryItem`].
    pub fn from_slot(slot: Option<(u8, u8)>) -> Self {
        match slot {
            Some((container, index)) => Self::Slot { container, index },
            None => Self::InventoryItem,
        }
    }
}

pub fn compose_item_detail(
    item_no: u16,
    instance: ItemInstance,
    snapshot: &SceneSnapshot,
    dat: Option<ItemStatic>,
) -> ItemDetail {
    let quantity = snapshot
        .containers
        .iter()
        .flat_map(|c| c.items.iter())
        .filter(|s| s.item_no == item_no)
        .map(|s| s.quantity)
        .sum();

    let slot = match instance {
        ItemInstance::Slot { container, index } => find_slot(snapshot, container, index),
        ItemInstance::InventoryItem => snapshot
            .containers
            .iter()
            .flat_map(|c| c.items.iter())
            .find(|s| s.item_no == item_no),
        ItemInstance::Detached => None,
    };

    let help = slot.zip(dat.as_ref()).and_then(|(s, item)| {
        snapshot
            .item_help_lines
            .iter()
            .find(|l| (l.container, l.slot, l.item) == (s.container, s.index, item_no))
            .filter(|l| l.item_type.is_none_or(|kind| kind == item.item_type))
    });
    let signature = slot.zip(dat.as_ref()).and_then(|(s, item)| {
        snapshot
            .item_signatures
            .iter()
            .find(|l| (l.container, l.slot, l.item) == (s.container, s.index, item_no))?
            .names
            .name_for_item_type(item.item_type)
            .map(str::to_string)
    });
    let now_vana = now_vana_ts();
    let charges_remaining = slot.and_then(|s| s.charges_remaining);
    let recast = dat.as_ref().and_then(|d| d.recast_base).map(|base| {
        let remaining = slot
            .map(|item| next_use_remaining(item, now_vana))
            .unwrap_or(0);
        (remaining, base)
    });
    let equip_delay = dat.as_ref().and_then(|d| d.equip_delay).map(|full| {
        let remaining = match slot {
            Some(item) if is_equipped(item, snapshot) => equip_delay_remaining(item, now_vana),
            _ => full,
        };
        (remaining, full)
    });

    ItemDetail {
        static_: dat,

        charges_remaining,
        recast,
        equip_delay,
        quantity,
        help_line: help.map(|l| l.line.clone()),
        help_line_greyed: help.is_some_and(|l| l.greyed),
        signature,
    }
}

/// Detail for an item shown without an inventory instance, such as an event
/// preview: full charges, no running recast, and the full equip delay.
pub fn compose_event_item_detail(dat: Option<ItemStatic>) -> ItemDetail {
    let charges_remaining = dat.as_ref().and_then(|d| d.max_charges);
    let recast = dat
        .as_ref()
        .and_then(|d| d.recast_base)
        .map(|base| (0, base));
    let equip_delay = dat
        .as_ref()
        .and_then(|d| d.equip_delay)
        .map(|full| (full, full));
    ItemDetail {
        static_: dat,
        charges_remaining,
        recast,
        equip_delay,
        quantity: 0,
        help_line: None,
        help_line_greyed: false,
        signature: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn charged(
        charges: Option<u8>,
        next_use: Option<u32>,
        use_delay_end: Option<u32>,
        ready: Option<bool>,
    ) -> InventoryItem {
        InventoryItem {
            container: 0,
            index: 0,
            item_no: 4096,
            quantity: 1,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: charges,
            next_use_vana_ts: next_use,
            use_delay_end_vana_ts: use_delay_end,
            ready,
            bazaar_price: 0,
        }
    }

    #[test]
    fn non_charged_item_is_never_unusable() {
        assert!(!item_unusable(&charged(None, None, None, None), 1000));
    }

    #[test]
    fn empty_charges_is_unusable() {
        assert!(item_unusable(
            &charged(Some(0), Some(0), Some(0), Some(true)),
            1000
        ));
    }

    #[test]
    fn charged_item_on_cooldown_is_unusable() {
        assert!(item_unusable(
            &charged(Some(1), Some(2000), None, Some(false)),
            1000
        ));
    }

    #[test]
    fn charged_item_ready_is_usable() {
        assert!(!item_unusable(
            &charged(Some(1), Some(0), Some(0), Some(true)),
            1000
        ));
        assert!(!item_unusable(
            &charged(Some(1), Some(500), Some(700), Some(true)),
            1000
        ));
    }

    /// The seconds between a use starting and its recast arriving: the server has already
    /// restated the slot with no charge info and the NoSelect lock, which is all the client has
    /// to go on until the item state exits.
    #[test]
    fn a_slot_an_action_owns_is_unusable_without_any_charge_info() {
        let mut in_use = charged(None, None, None, None);
        in_use.unselectable = true;
        assert!(item_unusable(&in_use, 1000));

        in_use.unselectable = false;
        assert!(!item_unusable(&in_use, 1000));
    }

    #[test]
    fn clear_ready_bit_blocks_use_with_past_recast_timestamp() {
        let item = charged(Some(1), Some(500), Some(2000), Some(false));
        assert!(item_unusable(&item, 1000));
        assert_eq!(latest_ready_timestamp(&item), Some(2000));
    }

    #[test]
    fn compose_resolves_the_focused_instance_not_the_first_of_the_id() {
        // Two copies of the same charged item_no in different recast states: a
        // ready one at index 0 and an on-cooldown one at index 1. Focusing the
        // cooldown slot must read ITS charges/recast, not the ready copy's.
        let ready = InventoryItem {
            container: 0,
            index: 0,
            item_no: 4096,
            quantity: 1,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: Some(1),
            next_use_vana_ts: Some(0),
            use_delay_end_vana_ts: Some(0),
            ready: Some(true),
            bazaar_price: 0,
        };
        let cooling = InventoryItem {
            container: 0,
            index: 1,
            charges_remaining: Some(0),
            next_use_vana_ts: Some(u32::MAX),
            ..ready
        };
        let snap = SceneSnapshot {
            containers: vec![kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 30,
                items: vec![ready, cooling],
            }],
            ..Default::default()
        };
        let dat = Some(ItemStatic {
            max_charges: Some(1),
            recast_base: Some(3600),
            ..Default::default()
        });

        let focused = compose_item_detail(
            4096,
            ItemInstance::Slot {
                container: 0,
                index: 1,
            },
            &snap,
            dat.clone(),
        );
        assert_eq!(focused.charges_remaining, Some(0));

        // Without a focused slot it falls back to the first copy of the id.
        let fallback = compose_item_detail(4096, ItemInstance::InventoryItem, &snap, dat);
        assert_eq!(fallback.charges_remaining, Some(1));
    }

    /// A detached item, such as a delivery parcel, takes no signature, help
    /// line or charge count from an inventory item with the same number.
    #[test]
    fn detached_detail_borrows_nothing_from_the_inventory() {
        let snap = SceneSnapshot {
            containers: vec![kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 30,
                items: vec![InventoryItem {
                    container: 0,
                    index: 1,
                    item_no: 513,
                    quantity: 1,
                    locked: false,
                    unselectable: false,
                    lock_flg: 0,
                    charges_remaining: Some(2),
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: None,
                    ready: None,
                    bazaar_price: 0,
                }],
            }],
            item_signatures: vec![kuluu_snapshot::ItemSignature {
                container: 0,
                slot: 1,
                item: 513,
                names: kuluu_snapshot::ItemSignatureNames {
                    name: Some("Surveyls".into()),
                    ..Default::default()
                },
            }],
            item_help_lines: vec![kuluu_snapshot::ItemHelpLine {
                container: 0,
                slot: 1,
                item: 513,
                item_type: None,
                line: "help".into(),
                greyed: false,
            }],
            ..Default::default()
        };
        let dat = Some(ItemStatic {
            item_type: 1,
            max_charges: Some(3),
            recast_base: Some(60),
            ..Default::default()
        });
        let attached = compose_item_detail(513, ItemInstance::InventoryItem, &snap, dat.clone());
        assert_eq!(attached.signature.as_deref(), Some("Surveyls"));
        assert_eq!(attached.help_line.as_deref(), Some("help"));
        assert_eq!(attached.charges_remaining, Some(2));
        let detached = compose_item_detail(513, ItemInstance::Detached, &snap, dat);
        assert_eq!(detached.signature, None);
        assert_eq!(detached.help_line, None);
        assert_eq!(detached.charges_remaining, None);
    }

    #[test]
    fn event_detail_shows_full_charges_and_the_full_equip_delay() {
        let detail = compose_event_item_detail(Some(ItemStatic {
            max_charges: Some(1),
            recast_base: Some(3600),
            equip_delay: Some(30),
            ..Default::default()
        }));
        assert_eq!(detail.charges_remaining, Some(1));
        assert_eq!(detail.recast, Some((0, 3600)));
        assert_eq!(detail.equip_delay, Some((30, 30)));
    }

    #[test]
    fn compose_uses_the_full_equip_delay_unless_the_item_is_equipped() {
        let now = now_vana_ts();
        let worn = InventoryItem {
            locked: true,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: Some(now + 3600),
            ..charged(Some(1), None, None, None)
        };
        let spare = InventoryItem {
            index: 1,
            locked: false,
            ..worn
        };
        let snap = SceneSnapshot {
            equipped: [
                Some(4096),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            ],
            containers: vec![kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 30,
                items: vec![worn, spare],
            }],
            ..Default::default()
        };
        let dat = Some(ItemStatic {
            max_charges: Some(1),
            recast_base: Some(3600),
            equip_delay: Some(30),
            ..Default::default()
        });
        let equipped = compose_item_detail(
            4096,
            ItemInstance::Slot {
                container: 0,
                index: 0,
            },
            &snap,
            dat.clone(),
        );
        let remaining = equipped.equip_delay.expect("equip delay").0;
        assert!(
            (3500..=3600).contains(&remaining),
            "equipped item counts down its equip delay: {remaining}"
        );
        let unequipped = compose_item_detail(
            4096,
            ItemInstance::Slot {
                container: 0,
                index: 1,
            },
            &snap,
            dat,
        );
        assert_eq!(unequipped.equip_delay, Some((30, 30)));
    }

    #[test]
    fn display_names_fall_back_to_the_packet_table_without_the_dat() {
        assert_eq!(ItemDisplayName::list(None, 16996), "Ball of Sardine Paste");
        assert_eq!(
            ItemDisplayName::detail(None, 16996),
            "Ball of Sardine Paste"
        );
        assert_eq!(ItemDisplayName::list(None, 0), "Item #0");
        assert_eq!(ItemDisplayName::detail(None, 0), "Item #0");
    }

    #[test]
    fn installed_item_dat_separates_list_names_from_detail_log_names() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let table = ItemTable::open_from_root(&root);
        let cases = [
            (16996, "Sardine Ball", "Ball of sardine paste"),
            (17391, "Willow Fish. Rod", "Willow fishing rod"),
            (17174, "Judge's Bow", "Judge's bow"),
            (17326, "Judge's Arrow", "Judge's arrow"),
            (13870, "Opo-opo Crown", "Opo-opo crown"),
        ];
        for (item_no, list, detail) in cases {
            assert_eq!(ItemDisplayName::list(Some(&table), item_no), list);
            assert_eq!(ItemDisplayName::detail(Some(&table), item_no), detail);
        }
    }
}
