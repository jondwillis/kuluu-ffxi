//! The log lines a Receive slot prints when the cursor moves onto it
//! (docs/delivery-box-0x04b.md).

use bevy::prelude::*;
use kuluu_snapshot::DeliveryBoxNo;

use super::{auction_house_sender, DeliveryFocus, DeliveryScreenState, GIL_ITEM_NO};
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use kuluu_render_core::snapshot::SceneState;

/// The log line a Receive slot prints when the cursor moves onto it. Only
/// gil parcels print one; an item parcel, a returned item and gil from the
/// auction house without a sold item print nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeliverySlotNotice {
    /// Gil the auction house paid for a sold item.
    AuctionProceeds {
        slot: usize,
        gil: u32,
        sold_item_no: u16,
        sold_count: u16,
    },
    /// Gil from any sender other than the auction house.
    GilSent {
        slot: usize,
        gil: u32,
        sender: String,
    },
}

/// The notice the Receive slot `slot` prints, if any.
pub fn slot_notice(slot: usize, cell: &kuluu_snapshot::DeliverySlot) -> Option<DeliverySlotNotice> {
    if cell.item_no != GIL_ITEM_NO {
        return None;
    }
    let sender = cell.counterpart.as_deref();
    if auction_house_sender(sender) {
        let sale = cell.sale?;
        return Some(DeliverySlotNotice::AuctionProceeds {
            slot,
            gil: cell.quantity,
            sold_item_no: sale.item_no,
            sold_count: sale.count,
        });
    }
    Some(DeliverySlotNotice::GilSent {
        slot,
        gil: cell.quantity,
        sender: sender.unwrap_or_default().to_owned(),
    })
}

impl DeliverySlotNotice {
    /// The two log lines, "Slot N:" and the body, worded from the install's
    /// system-message table with the sold item's log names from the item
    /// table. Empty without either table.
    pub fn lines(
        &self,
        sysmes: Option<&ffxi_dat::sysmes::SysMesDat>,
        items: Option<&ffxi_dat::item_dat::ItemTable>,
    ) -> Vec<kuluu_snapshot::ChatLine> {
        use ffxi_dat::sysmes::delivery::{DeliveryLine, ItemNames};
        let Some(sysmes) = sysmes else {
            return Vec::new();
        };
        let slot_number = |slot: usize| u8::try_from(slot + 1).unwrap_or(u8::MAX);
        let line = match self {
            Self::GilSent { slot, gil, sender } => DeliveryLine::SlotGilSent {
                slot: slot_number(*slot),
                gil: *gil,
                sender,
            }
            .compose(sysmes),
            Self::AuctionProceeds {
                slot,
                gil,
                sold_item_no,
                sold_count,
            } => {
                let Some(item) = items.and_then(|t| t.lookup(*sold_item_no)) else {
                    return Vec::new();
                };
                DeliveryLine::SlotAuctionProceeds {
                    slot: slot_number(*slot),
                    gil: *gil,
                    item: ItemNames {
                        singular: &item.log_name,
                        plural: &item.log_name_plural,
                    },
                    count: *sold_count,
                }
                .compose(sysmes)
            }
        };
        line.map(|line| kuluu_render_core::snapshot::sysmes_chat_lines(&line))
            .unwrap_or_default()
    }
}

/// Decides when a Receive slot prints its notice. The reference prints it
/// each time the cursor moves onto the slot, including slot 1 when the box
/// opens. Escape from the buttons back to the same slot, and the return to
/// the grid after Take or Return, print nothing.
#[derive(Resource, Debug, Default)]
pub struct DeliverySlotAnnouncer {
    open: bool,
    last_focus: Option<DeliveryFocus>,
    /// The slot the cursor moved onto whose parcel has not arrived yet. At
    /// open the cursor sits on slot 1 before the server lists it.
    pending: Option<usize>,
}

impl DeliverySlotAnnouncer {
    /// Follow one frame of the Receive window. `slots` is `None` while no
    /// Receive box is open. Returns the notice to print now.
    pub fn advance(
        &mut self,
        slots: Option<&[Option<kuluu_snapshot::DeliverySlot>]>,
        focus: DeliveryFocus,
    ) -> Option<DeliverySlotNotice> {
        let Some(slots) = slots else {
            *self = Self::default();
            return None;
        };
        if !self.open {
            self.open = true;
            self.last_focus = Some(focus);
            self.pending = match focus {
                DeliveryFocus::Slot(i) => Some(i),
                _ => None,
            };
        } else if self.last_focus != Some(focus) {
            self.pending = match (self.last_focus, focus) {
                (Some(DeliveryFocus::Slot(_)), DeliveryFocus::Slot(i)) => Some(i),
                _ => None,
            };
            self.last_focus = Some(focus);
        }
        let slot = self.pending?;
        let cell = slots.get(slot)?.as_ref()?;
        self.pending = None;
        slot_notice(slot, cell)
    }
}

/// The install's system-message table, opened on first use for the slot
/// notices. Reopened when the item install changes.
#[derive(Resource, Default)]
pub struct DeliveryMessageTable {
    source: Option<std::sync::Arc<ffxi_dat::DatRoot>>,
    table: Option<Option<ffxi_dat::sysmes::SysMesDat>>,
}

impl DeliveryMessageTable {
    fn get(&mut self, root: &ItemDatRoot) -> Option<&ffxi_dat::sysmes::SysMesDat> {
        let same = match (&self.source, &root.0) {
            (Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.source = root.0.clone();
            self.table = None;
        }
        let source = self.source.as_deref()?;
        self.table
            .get_or_insert_with(|| ffxi_dat::sysmes::SysMesDat::open(source))
            .as_ref()
    }
}

/// Prints the slot notice the cursor's move earns ([`DeliverySlotAnnouncer`]).
pub(super) fn announce_slot_notices(
    mut state: ResMut<SceneState>,
    screen: Res<DeliveryScreenState>,
    mut announcer: ResMut<DeliverySlotAnnouncer>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    mut messages: ResMut<DeliveryMessageTable>,
) {
    let slots = state
        .snapshot
        .delivery_box
        .as_ref()
        .filter(|d| d.box_no == DeliveryBoxNo::Incoming)
        .filter(|_| screen.box_no == Some(DeliveryBoxNo::Incoming))
        .map(|d| d.slots.as_slice());
    let Some(notice) = announcer.advance(slots, screen.focus) else {
        return;
    };
    let items = icon_cache.table(&dat_root);
    let lines = notice.lines(messages.get(&dat_root), items.as_deref());
    if lines.is_empty() {
        debug!(?notice, "delivery slot notice: no install text");
    }
    for line in lines {
        state.push_local_toast(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::DeliverySlot;

    const GRID_SLOTS: usize = super::super::GRID_SLOTS;

    fn gil_from(sender: &str, gil: u32, sale: Option<(u16, u16)>) -> DeliverySlot {
        DeliverySlot {
            item_no: GIL_ITEM_NO,
            quantity: gil,
            counterpart: Some(sender.into()),
            stat: ffxi_proto::map::pbx::stat::INCOMING,
            sale: sale.map(|(item_no, count)| kuluu_snapshot::DeliverySale { item_no, count }),
        }
    }

    /// Auction proceeds name the sold item; gil from anyone else names the
    /// sender; item parcels, returned items and auction gil without a sold
    /// item print nothing.
    #[test]
    fn slot_notices_follow_the_observed_rules() {
        assert_eq!(
            slot_notice(0, &gil_from("AH-Jeuno", 5, Some((856, 1)))),
            Some(DeliverySlotNotice::AuctionProceeds {
                slot: 0,
                gil: 5,
                sold_item_no: 856,
                sold_count: 1
            })
        );
        assert_eq!(
            slot_notice(2, &gil_from("Shadenative", 300, None)),
            Some(DeliverySlotNotice::GilSent {
                slot: 2,
                gil: 300,
                sender: "Shadenative".into()
            })
        );
        // The reference words gil from another sender the same way even when
        // the packet carries a sold item.
        assert!(matches!(
            slot_notice(1, &gil_from("Gilmart", 11, Some((4148, 1)))),
            Some(DeliverySlotNotice::GilSent { .. })
        ));
        assert_eq!(slot_notice(0, &gil_from("AH-Jeuno", 7, None)), None);
        let pie = DeliverySlot {
            item_no: 4413,
            quantity: 1,
            counterpart: Some("Shadecheck".into()),
            ..Default::default()
        };
        assert_eq!(slot_notice(1, &pie), None);
        let unsold = DeliverySlot {
            counterpart: Some("AH-Jeuno".into()),
            item_no: 4148,
            ..pie
        };
        assert_eq!(slot_notice(4, &unsold), None);
    }

    /// The notice prints on open for slot 1 once its parcel is listed, on
    /// each move onto a slot, and not on the way back from the buttons.
    #[test]
    fn slot_notices_print_on_cursor_moves_only() {
        let mut slots = vec![None; GRID_SLOTS];
        let mut a = DeliverySlotAnnouncer::default();
        assert_eq!(a.advance(Some(&slots), DeliveryFocus::Slot(0)), None);
        slots[0] = Some(gil_from("AH-Jeuno", 5, Some((856, 1))));
        slots[1] = Some(gil_from("Shadenative", 300, None));
        assert!(matches!(
            a.advance(Some(&slots), DeliveryFocus::Slot(0)),
            Some(DeliverySlotNotice::AuctionProceeds { slot: 0, .. })
        ));
        assert_eq!(a.advance(Some(&slots), DeliveryFocus::Slot(0)), None);
        assert!(matches!(
            a.advance(Some(&slots), DeliveryFocus::Slot(1)),
            Some(DeliverySlotNotice::GilSent { slot: 1, .. })
        ));
        for focus in [
            DeliveryFocus::TakeBtn,
            DeliveryFocus::RejectBtn,
            DeliveryFocus::Slot(1),
        ] {
            assert_eq!(a.advance(Some(&slots), focus), None, "{focus:?}");
        }
        assert!(a.advance(Some(&slots), DeliveryFocus::Slot(0)).is_some());
        assert_eq!(a.advance(None, DeliveryFocus::Slot(0)), None);
        assert!(
            a.advance(Some(&slots), DeliveryFocus::Slot(0)).is_some(),
            "a reopened box prints slot 1 again"
        );
    }

    /// The install's table words the notices as the reference printed them.
    #[test]
    fn the_install_words_the_slot_notices_as_observed() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let sysmes = ffxi_dat::sysmes::SysMesDat::open(&root);
        let items = ffxi_dat::item_dat::ItemTable::open_from_root(&root);
        let text = |notice: DeliverySlotNotice| {
            notice
                .lines(sysmes.as_ref(), Some(&items))
                .into_iter()
                .map(|l| l.text)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            text(slot_notice(0, &gil_from("AH-Jeuno", 5, Some((856, 1)))).unwrap()),
            [
                "Slot 1:",
                "The money the buyer paid for the rabbit hide you put on auction, 5 gil."
            ]
        );
        assert_eq!(
            text(slot_notice(3, &gil_from("AH-Jeuno", 15, Some((4148, 3)))).unwrap()),
            [
                "Slot 4:",
                "The money the buyer paid for the 3 antidotes you put on auction, 15 gil."
            ]
        );
        let lines = slot_notice(2, &gil_from("Shadenative", 300, None))
            .unwrap()
            .lines(sysmes.as_ref(), Some(&items));
        assert_eq!(
            lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
            ["Slot 3:", "300 gil, sent to you by Shadenative."]
        );
        assert!(lines.iter().all(|l| l.channel
            == kuluu_snapshot::ChatChannel::GameMessage {
                log_mode: Some(121)
            }));
    }
}
