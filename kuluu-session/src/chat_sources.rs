//! Passive origin-tagged chat getter receipts, owned by the serial session reducer.

use crate::event_bus::EventSender;
use crate::state::{AgentEvent, SessionState, Stage};
use kuluu_snapshot::{
    ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource, ChatSourceValue,
    SelfChatSources,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatReceiptUpdate {
    Initialized {
        source: Box<SelfChatSources>,
        items: Vec<((u8, u8), ChatSourceValue<ChatLinkshellItem>)>,
    },
    Linkshell {
        slot: u8,
        reference: ChatLinkshellReference,
    },
    Bypass(u16),
    Unity(u8),
    UnityReady,
    Item {
        container: u8,
        index: u8,
        item_number: u16,
        extdata: Option<[u8; 24]>,
    },
    ItemRemoved {
        container: u8,
        index: u8,
    },
}

#[derive(Clone, Debug, Default)]
/// Serial inventory joins and the retired epoch floor; presentations consume the published source DTO.
pub struct ChatReceiptState {
    floor: u64,
    items: BTreeMap<(u8, u8), ChatSourceValue<ChatLinkshellItem>>,
}

/// A new serial map owner can witness initialization only for its first fresh connection.
#[derive(Debug)]
pub(crate) struct ChatReceiptScope {
    epoch: u64,
    fresh: bool,
    bound_zone: Option<u16>,
    active: bool,
    pending_source: Option<SelfChatSources>,
    pending_items: BTreeMap<(u8, u8), ChatSourceValue<ChatLinkshellItem>>,
}
impl ChatReceiptScope {
    pub(crate) fn new(fresh: bool) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let epoch = NEXT.fetch_add(1, Ordering::Relaxed);
        Self {
            epoch,
            fresh,
            bound_zone: None,
            active: false,
            pending_source: fresh.then(|| initialized_source(epoch)),
            pending_items: BTreeMap::new(),
        }
    }
    pub(crate) fn login(&mut self, self_id: u32, zone: u16, tx: &EventSender) {
        if self_id == 0 || zone == 0 {
            return;
        }
        if let Some(previous) = self.bound_zone {
            if previous != zone {
                self.active = false;
            }
            return;
        }
        self.bound_zone = Some(zone);
        self.active = self.fresh;
        if self.active {
            let source = self
                .pending_source
                .take()
                .expect("fresh scope initializes before receiving");
            let items = std::mem::take(&mut self.pending_items)
                .into_iter()
                .collect();
            self.emit(
                self_id,
                ChatReceiptUpdate::Initialized {
                    source: Box::new(source),
                    items,
                },
                tx,
            );
        }
    }
    fn emit(&self, self_id: u32, update: ChatReceiptUpdate, tx: &EventSender) {
        if self.active && self_id != 0 {
            let _ = tx.send(AgentEvent::SelfChatSource {
                self_id,
                epoch: self.epoch,
                update,
            });
        }
    }
    pub(crate) fn observe(&mut self, self_id: u32, opcode: u16, body: &[u8], tx: &EventSender) {
        use ffxi_proto::{decode, map::s2c, self_chat};
        let update =
            match opcode {
                self_chat::LINKSHELL_SLOT_OPCODE => self_chat::LinkshellSlot::decode(body)
                    .ok()
                    .map(|slot| ChatReceiptUpdate::Linkshell {
                        slot: slot.slot,
                        reference: ChatLinkshellReference {
                            container: slot.container,
                            index: slot.index,
                        },
                    }),
                self_chat::LINKSHELL_BYPASS_OPCODE => self_chat::linkshell_bypass(body)
                    .ok()
                    .map(ChatReceiptUpdate::Bypass),
                s2c::CLISTATUS => self_chat::unity_affiliation(body)
                    .ok()
                    .map(ChatReceiptUpdate::Unity),
                s2c::ABIL_RECAST if decode::AbilRecast::is_complete_source(body) => {
                    Some(ChatReceiptUpdate::UnityReady)
                }
                s2c::ITEM_ATTR => {
                    decode::ItemAttr::decode(body)
                        .ok()
                        .map(|item| ChatReceiptUpdate::Item {
                            container: item.category,
                            index: item.index,
                            item_number: item.item_no,
                            extdata: Some(item.extdata),
                        })
                }
                s2c::ITEM_LIST => {
                    decode::ItemList::decode(body)
                        .ok()
                        .map(|item| ChatReceiptUpdate::Item {
                            container: item.category,
                            index: item.index,
                            item_number: item.item_no,
                            extdata: None,
                        })
                }
                s2c::ITEM_NUM => decode::ItemNum::decode(body)
                    .ok()
                    .filter(|item| item.quantity == 0)
                    .map(|item| ChatReceiptUpdate::ItemRemoved {
                        container: item.category,
                        index: item.index,
                    }),
                _ => None,
            };
        if let Some(update) = update {
            if let Some(source) = &mut self.pending_source {
                // The bounded accumulator uses the live reducer, retaining origin and revision before self binding.
                apply_current(source, &mut self.pending_items, &update);
            } else {
                self.emit(self_id, update, tx);
            }
        }
    }
}

fn initialized_source(epoch: u64) -> SelfChatSources {
    SelfChatSources {
        self_id: 0,
        zone_generation: 0,
        epoch,
        revision: 1,
        linkshells: std::array::from_fn(|_| ChatLinkshellSource {
            reference: ChatSourceValue::initialized(ChatLinkshellReference::default()),
            item: ChatSourceValue::initialized(ChatLinkshellItem::default()),
        }),
        linkshell_bypass: ChatSourceValue::initialized(0),
        unity_affiliation: ChatSourceValue::initialized(0),
        unity_ready: ChatSourceValue::initialized(false),
    }
}

impl SessionState {
    fn clear_chat_sources(&mut self) -> bool {
        let Some(source) = self.self_chat_sources.take() else {
            return false;
        };
        self.chat_receipts.floor = self.chat_receipts.floor.max(source.epoch);
        self.chat_receipts.items.clear();
        true
    }
    pub(crate) fn fold_chat_sources(&mut self, event: &AgentEvent) -> bool {
        match event {
            AgentEvent::SelfChatSource {
                self_id,
                epoch,
                update,
            } => self.apply_chat_source(*self_id, *epoch, update),
            AgentEvent::Connected {
                account_id,
                char_id,
                zone_id,
                ..
            } => {
                let replaced_account = *account_id != 0
                    && self
                        .account_id
                        .is_some_and(|old| old != 0 && old != *account_id);
                if self.char_id != Some(*char_id)
                    || self.zone_id != Some(*zone_id)
                    || replaced_account
                {
                    self.clear_chat_sources()
                } else {
                    false
                }
            }
            AgentEvent::ZoneChanged { to, .. } => {
                if self.stage == Stage::Zoning && self.zone_id == Some(*to) {
                    if let Some(source) = &mut self.self_chat_sources {
                        source.zone_generation = self.zone_generation.wrapping_add(1);
                        return true;
                    }
                    false
                } else {
                    self.clear_chat_sources()
                }
            }
            AgentEvent::StageChanged { stage } => {
                if !matches!(stage, Stage::MapBootstrap | Stage::Zoning | Stage::InZone)
                    || (self.stage == Stage::InZone && *stage != Stage::InZone)
                {
                    self.clear_chat_sources()
                } else {
                    false
                }
            }
            AgentEvent::Disconnected { .. } => self.clear_chat_sources(),
            AgentEvent::EntityRemoved { id } if self.char_id == Some(*id) => {
                self.clear_chat_sources()
            }
            _ => false,
        }
    }
    fn apply_chat_source(&mut self, self_id: u32, epoch: u64, update: &ChatReceiptUpdate) -> bool {
        if self_id == 0
            || self.char_id != Some(self_id)
            || !matches!(
                self.stage,
                Stage::MapBootstrap | Stage::Zoning | Stage::InZone
            )
        {
            return false;
        }
        if let ChatReceiptUpdate::Initialized { source, items } = update {
            if source.self_id != 0
                || source.epoch != epoch
                || epoch <= self.chat_receipts.floor
                || self
                    .self_chat_sources
                    .as_ref()
                    .is_some_and(|previous| previous.epoch >= epoch)
            {
                return false;
            }
            let mut source = (**source).clone();
            source.self_id = self_id;
            source.zone_generation = self.zone_generation;
            self.chat_receipts.items = items.iter().cloned().collect();
            self.self_chat_sources = Some(source);
            return true;
        }
        let Some(source) = &mut self.self_chat_sources else {
            return false;
        };
        if source.self_id != self_id
            || source.epoch != epoch
            || source.zone_generation != self.zone_generation
        {
            return false;
        }
        apply_current(source, &mut self.chat_receipts.items, update)
    }
}

fn apply_current(
    source: &mut SelfChatSources,
    items: &mut BTreeMap<(u8, u8), ChatSourceValue<ChatLinkshellItem>>,
    update: &ChatReceiptUpdate,
) -> bool {
    let before = source.clone();
    match update {
        ChatReceiptUpdate::Initialized { .. } => return false,
        ChatReceiptUpdate::Linkshell { slot, reference } => {
            let Some(slot) = slot
                .checked_sub(1)
                .and_then(|index| source.linkshells.get_mut(usize::from(index)))
            else {
                return false;
            };
            slot.reference = ChatSourceValue::received(*reference);
        }
        ChatReceiptUpdate::Bypass(value) => {
            source.linkshell_bypass = ChatSourceValue::received(*value)
        }
        ChatReceiptUpdate::Unity(value) => {
            source.unity_affiliation = ChatSourceValue::received(*value & 31)
        }
        ChatReceiptUpdate::UnityReady => source.unity_ready = ChatSourceValue::received(true),
        ChatReceiptUpdate::Item {
            container,
            index,
            item_number,
            extdata,
        } => {
            items.insert(
                (*container, *index),
                ChatSourceValue::received(ChatLinkshellItem {
                    item_number: *item_number,
                    extdata: *extdata,
                    name: extdata
                        .as_ref()
                        .and_then(ffxi_proto::self_chat::linkshell_item_name),
                }),
            );
        }
        ChatReceiptUpdate::ItemRemoved { container, index } => {
            items.insert(
                (*container, *index),
                ChatSourceValue::received(ChatLinkshellItem::default()),
            );
        }
    }
    for slot in &mut source.linkshells {
        let reference = slot.reference.value;
        slot.item = if reference.index == 0 {
            ChatSourceValue::initialized(ChatLinkshellItem::default())
        } else {
            items
                .get(&(reference.container, reference.index))
                .cloned()
                .unwrap_or_else(|| ChatSourceValue::initialized(ChatLinkshellItem::default()))
        };
    }
    if *source == before {
        return false;
    }
    source.revision = source.revision.wrapping_add(1);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::ChatSourceOrigin;

    fn state() -> SessionState {
        SessionState {
            stage: Stage::Zoning,
            char_id: Some(7),
            zone_id: Some(231),
            zone_generation: 3,
            account_id: Some(19),
            ..Default::default()
        }
    }
    fn event(epoch: u64, update: ChatReceiptUpdate) -> AgentEvent {
        AgentEvent::SelfChatSource {
            self_id: 7,
            epoch,
            update,
        }
    }
    fn initialize(state: &mut SessionState, epoch: u64) {
        assert!(state.apply_event(&event(
            epoch,
            ChatReceiptUpdate::Initialized {
                source: Box::new(initialized_source(epoch)),
                items: Vec::new()
            }
        )));
    }
    fn slot(index: u8) -> ChatReceiptUpdate {
        ChatReceiptUpdate::Linkshell {
            slot: 1,
            reference: ChatLinkshellReference {
                container: 0,
                index,
            },
        }
    }
    fn item(index: u8, number: u16) -> ChatReceiptUpdate {
        let mut extdata = [0; 24];
        extdata[9] = (27 << 2) | 3;
        extdata[10] = 0xf0;
        ChatReceiptUpdate::Item {
            container: 0,
            index,
            item_number: number,
            extdata: Some(extdata),
        }
    }
    #[test]
    fn initialized_empty_is_explicit_and_snapshot_replay_preserves_origins_and_account() {
        let mut state = state();
        assert!(state.self_chat_sources.is_none());
        initialize(&mut state, 4);
        let source = state.self_chat_sources.clone().unwrap();
        assert_eq!(source.linkshell(0), Some(false));
        assert_eq!(source.linkshell(1), Some(false));
        assert!(!source.unity());
        assert_eq!(
            source.unity_affiliation.origin,
            ChatSourceOrigin::Initialized
        );
        state.apply_event(&AgentEvent::Connected {
            account_id: 0,
            char_id: 7,
            character: "Self".into(),
            zone_id: 231,
        });
        assert_eq!(state.account_id, Some(19));
        assert_eq!(state.self_chat_sources, Some(source));
        assert!(!state.apply_event(&event(
            4,
            ChatReceiptUpdate::Initialized {
                source: Box::new(initialized_source(4)),
                items: Vec::new()
            }
        )));
    }
    #[test]
    fn independent_slot_item_orders_converge_and_replacement_removes_stale_names() {
        let mut left = state();
        let mut right = state();
        initialize(&mut left, 8);
        initialize(&mut right, 8);
        left.apply_event(&event(8, slot(3)));
        left.apply_event(&event(8, item(3, 512)));
        right.apply_event(&event(8, item(3, 512)));
        right.apply_event(&event(8, slot(3)));
        assert_eq!(
            left.self_chat_sources.as_ref().unwrap().linkshells,
            right.self_chat_sources.as_ref().unwrap().linkshells
        );
        assert_eq!(
            left.self_chat_sources.as_ref().unwrap().linkshell_name(0),
            Some("A")
        );
        assert_eq!(
            left.self_chat_sources.as_ref().unwrap().linkshell(1),
            Some(false)
        );
        left.apply_event(&event(8, slot(4)));
        assert_eq!(
            left.self_chat_sources.as_ref().unwrap().linkshell(0),
            Some(false)
        );
        left.apply_event(&event(8, item(4, 512)));
        left.apply_event(&event(
            8,
            ChatReceiptUpdate::ItemRemoved {
                container: 0,
                index: 4,
            },
        ));
        assert_eq!(
            left.self_chat_sources.as_ref().unwrap().linkshell_name(0),
            None
        );
        assert_eq!(
            left.self_chat_sources.as_ref().unwrap().linkshell(0),
            Some(false)
        );
        left.apply_event(&event(8, ChatReceiptUpdate::Bypass(1)));
        assert_eq!(
            left.self_chat_sources.as_ref().unwrap().linkshell(1),
            Some(true)
        );
        assert_eq!(
            left.self_chat_sources.as_ref().unwrap().linkshell_name(1),
            None
        );
    }
    #[test]
    fn unity_retains_value_while_unready_and_both_packet_orders_converge() {
        let mut a = state();
        let mut b = state();
        initialize(&mut a, 12);
        initialize(&mut b, 12);
        a.apply_event(&event(12, ChatReceiptUpdate::Unity(7)));
        assert!(!a.self_chat_sources.as_ref().unwrap().unity());
        assert_eq!(
            a.self_chat_sources
                .as_ref()
                .unwrap()
                .unity_affiliation
                .value,
            7
        );
        a.apply_event(&event(12, ChatReceiptUpdate::UnityReady));
        b.apply_event(&event(12, ChatReceiptUpdate::UnityReady));
        assert!(!b.self_chat_sources.as_ref().unwrap().unity());
        b.apply_event(&event(12, ChatReceiptUpdate::Unity(7)));
        assert_eq!(a.self_chat_sources, b.self_chat_sources);
        assert!(a.self_chat_sources.as_ref().unwrap().unity());
        assert!(!a.apply_event(&event(12, ChatReceiptUpdate::Unity(7))));
    }
    #[test]
    fn inactive_identity_and_epoch_handoffs_cannot_reinitialize_old_values() {
        let mut state = state();
        initialize(&mut state, 15);
        assert!(!state.apply_event(&event(14, ChatReceiptUpdate::Unity(7))));
        state.apply_event(&AgentEvent::StageChanged {
            stage: Stage::InZone,
        });
        state.apply_event(&AgentEvent::StageChanged {
            stage: Stage::Zoning,
        });
        assert!(state.self_chat_sources.is_none());
        assert!(!state.apply_event(&event(
            15,
            ChatReceiptUpdate::Initialized {
                source: Box::new(initialized_source(15)),
                items: Vec::new()
            }
        )));
        assert!(!state.apply_event(&event(15, ChatReceiptUpdate::Unity(7))));
        initialize(&mut state, 16);
        state.apply_event(&AgentEvent::Connected {
            account_id: 21,
            char_id: 8,
            character: "Other".into(),
            zone_id: 231,
        });
        assert!(state.self_chat_sources.is_none());
        assert!(!state.apply_event(&event(16, ChatReceiptUpdate::Unity(7))));
    }
    #[test]
    fn prelogin_accumulator_matches_serial_reducer_and_never_publishes_unbound() {
        let (tx, mut rx) = EventSender::channel(32);
        let mut scope = ChatReceiptScope::new(true);
        let mut unity = [0; 108];
        unity[84] = 7;
        let packets = [
            (ffxi_proto::self_chat::LINKSHELL_SLOT_OPCODE, vec![1, 3, 0]),
            (ffxi_proto::map::s2c::CLISTATUS, unity.to_vec()),
            (ffxi_proto::map::s2c::ABIL_RECAST, vec![0; 256]),
        ];
        for (opcode, bytes) in &packets {
            scope.observe(7, *opcode, bytes, &tx);
        }
        assert!(rx.try_recv().is_err());
        let staged = scope.pending_source.clone().unwrap();
        scope.login(7, 231, &tx);
        let init = rx.try_recv().unwrap();
        let mut reduced = state();
        assert!(reduced.apply_event(&init));
        let mut expected = state();
        initialize(&mut expected, scope.epoch);
        expected.apply_event(&event(scope.epoch, slot(3)));
        expected.apply_event(&event(scope.epoch, ChatReceiptUpdate::Unity(7)));
        expected.apply_event(&event(scope.epoch, ChatReceiptUpdate::UnityReady));
        assert_eq!(reduced.self_chat_sources, expected.self_chat_sources);
        assert_eq!(
            reduced.self_chat_sources.as_ref().unwrap().revision,
            staged.revision
        );
        scope.login(7, 231, &tx);
        assert!(rx.try_recv().is_err());
        scope.observe(7, ffxi_proto::map::s2c::CLISTATUS, &[0; 107], &tx);
        assert!(rx.try_recv().is_err());
        let mut later = ChatReceiptScope::new(false);
        later.login(7, 231, &tx);
        later.observe(7, ffxi_proto::map::s2c::CLISTATUS, &unity, &tx);
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn snapshot_publication_preserves_initialized_receipts_and_repeated_bootstrap() {
        let mut state = state();
        initialize(&mut state, 30);
        state.apply_event(&event(30, ChatReceiptUpdate::Unity(0)));
        let revision = state.self_chat_sources.as_ref().unwrap().revision;
        state.apply_event(&AgentEvent::ZoneChanged {
            from: None,
            to: 231,
            myroom: None,
            mog_zone_flag: false,
        });
        let snapshot = crate::wire_translate::state_to_snapshot(&state);
        assert_eq!(snapshot.self_chat_sources, state.self_chat_sources);
        let source = snapshot.self_chat_sources.as_ref().unwrap();
        assert_eq!(source.zone_generation, snapshot.zone_generation);
        assert_eq!(source.revision, revision);
        assert_eq!(source.unity_affiliation.origin, ChatSourceOrigin::Received);
        assert_eq!(
            source.linkshells[0].reference.origin,
            ChatSourceOrigin::Initialized
        );
        assert_eq!(state.account_id, Some(19));
        state.apply_event(&AgentEvent::Disconnected {
            reason: "done".into(),
        });
        assert!(crate::wire_translate::state_to_snapshot(&state)
            .self_chat_sources
            .is_none());
    }
}
