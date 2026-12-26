//! Passive origin-tagged chat getter receipts, owned by the serial session reducer.

use crate::event_bus::EventSender;
use crate::state::{AgentEvent, SessionState, Stage};
use kuluu_snapshot::{
    ChatItemMetadata, ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource,
    ChatSourceValue, HeldLinkshellItem, HeldLinkshellItems, SelfChatSources,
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
    UnityPreference(u32),
    UnityReady,
    FullItem {
        container: u8,
        index: u8,
        item_number: u16,
        extdata: [u8; 24],
    },
    BaseItem {
        container: u8,
        index: u8,
        item_number: u16,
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
    held_revision: u64,
    // Only admitted fresh initialization qualifies untouched records as known zero.
    table_initialized: bool,
}

/// One authenticated character's receipts, retained across its map connections.
#[derive(Debug)]
pub(crate) struct ChatReceiptScope {
    epoch: u64,
    fresh: bool,
    bound_zone: Option<u16>,
    bound_self: Option<u32>,
    active: bool,
    pending_source: Option<SelfChatSources>,
    pending_items: BTreeMap<(u8, u8), ChatSourceValue<ChatLinkshellItem>>,
    /// The party the battle-line classifier reads; it lives and clears with
    /// this scope's session, and the zone-in login clears it.
    party: crate::session::PartyRoster,
    /// Level-up lines held before presentation. They outlive a zone change, which
    /// releases them because their levellers leave with the zone.
    level_ups: crate::session::level_up_hold::LevelUpHold,
    defeat_tags: crate::session::DefeatTags,
    /// Item index of each equipped shell, No.1 then No.2, whose message this
    /// login has requested.
    asked_shells: [Option<u8>; 2],
}
impl ChatReceiptScope {
    /// Whether an equipped-shell report (s2c 0x0E0) calls for the shell's
    /// message. The server repeats the report at every zone-in; the reference
    /// showed the message at login only
    /// (docs/chat-moogle-macro-paired-observations-20261222.json).
    pub(crate) fn shell_message_due(
        &mut self,
        slot: &ffxi_proto::self_chat::LinkshellSlot,
    ) -> bool {
        let asked = &mut self.asked_shells[usize::from(slot.slot == 2)];
        let equipped = (slot.index != 0).then_some(slot.index);
        let due = equipped.is_some() && *asked != equipped;
        *asked = equipped;
        due
    }
    pub(crate) fn defeat_tags_mut(&mut self) -> &mut crate::session::DefeatTags {
        &mut self.defeat_tags
    }
    pub(crate) fn level_ups_mut(&mut self) -> &mut crate::session::level_up_hold::LevelUpHold {
        &mut self.level_ups
    }
    pub(crate) fn party(&self) -> &crate::session::PartyRoster {
        &self.party
    }
    pub(crate) fn party_mut(&mut self) -> &mut crate::session::PartyRoster {
        &mut self.party
    }
    pub(crate) fn new(fresh: bool) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let epoch = NEXT.fetch_add(1, Ordering::Relaxed);
        Self {
            epoch,
            fresh,
            bound_zone: None,
            bound_self: None,
            active: false,
            pending_source: fresh.then(|| initialized_source(epoch)),
            pending_items: BTreeMap::new(),
            asked_shells: [None; 2],
            party: Default::default(),
            level_ups: Default::default(),
            defeat_tags: Default::default(),
        }
    }
    pub(crate) fn login(&mut self, self_id: u32, zone: u16, tx: &EventSender) {
        if self_id == 0 || zone == 0 {
            return;
        }
        if let Some(previous) = self.bound_zone {
            if self.bound_self != Some(self_id) {
                self.active = false;
            } else if previous != zone {
                self.bound_zone = Some(zone);
            }
            return;
        }
        self.bound_zone = Some(zone);
        self.bound_self = Some(self_id);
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
        if self.active && self.bound_self == Some(self_id) && self_id != 0 {
            let _ = tx.send(AgentEvent::SelfChatSource {
                self_id,
                epoch: self.epoch,
                update,
            });
        }
    }
    pub(crate) fn observe(&mut self, self_id: u32, opcode: u16, body: &[u8], tx: &EventSender) {
        use ffxi_proto::{decode, map::s2c, self_chat};
        // One s2c 0x061 carries both the affiliation and the Unity chat setting.
        let preference = (opcode == s2c::CLISTATUS)
            .then(|| self_chat::unity_chat_preference(body).ok())
            .flatten()
            .map(ChatReceiptUpdate::UnityPreference);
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
                        .map(|item| ChatReceiptUpdate::FullItem {
                            container: item.category,
                            index: item.index,
                            item_number: item.item_no,
                            extdata: item.extdata,
                        })
                }
                s2c::ITEM_LIST => {
                    decode::ItemList::decode(body)
                        .ok()
                        .map(|item| ChatReceiptUpdate::BaseItem {
                            container: item.category,
                            index: item.index,
                            item_number: item.item_no,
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
        for update in update.into_iter().chain(preference) {
            if let Some(source) = &mut self.pending_source {
                // The bounded accumulator uses the live reducer, retaining origin and revision before self binding.
                apply_current(source, &mut self.pending_items, true, &update);
            } else {
                self.emit(self_id, update, tx);
            }
        }
    }
}

fn initialized_item() -> ChatLinkshellItem {
    ChatLinkshellItem {
        metadata: ChatItemMetadata::InitializedZero,
        ..Default::default()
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
            item: ChatSourceValue::initialized(initialized_item()),
        }),
        linkshell_bypass: ChatSourceValue::initialized(0),
        unity_affiliation: ChatSourceValue::initialized(0),
        unity_ready: ChatSourceValue::initialized(false),
        unity_chat_preference: ChatSourceValue::initialized(0),
    }
}

impl SessionState {
    pub(crate) fn held_linkshell_items(&self) -> Option<HeldLinkshellItems> {
        let source = self.self_chat_sources.as_ref()?;
        if !self.chat_receipts.table_initialized {
            return None;
        }
        Some(HeldLinkshellItems {
            self_id: source.self_id,
            zone_generation: source.zone_generation,
            epoch: source.epoch,
            revision: self.chat_receipts.held_revision,
            items: held_items(&self.chat_receipts.items),
        })
    }

    fn clear_chat_sources(&mut self) -> bool {
        let Some(source) = self.self_chat_sources.take() else {
            return false;
        };
        self.chat_receipts.floor = self.chat_receipts.floor.max(source.epoch);
        self.chat_receipts.items.clear();
        self.chat_receipts.table_initialized = false;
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
                // The zone-out notice (0x00B) reports the zoning stage and then the
                // unknown zone; each LOGIN names its zone while zoning.
                let same_session_change = match self.stage {
                    Stage::InZone => *to == kuluu_snapshot::ZONE_UNKNOWN,
                    Stage::Zoning => true,
                    _ => false,
                };
                if same_session_change
                    && self.self_chat_sources.as_ref().is_some_and(|source| {
                        Some(source.self_id) == self.char_id
                            && source.self_id != 0
                            && source.zone_generation == self.zone_generation
                    })
                {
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
                    || (self.stage == Stage::InZone
                        && !matches!(stage, Stage::InZone | Stage::Zoning))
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
            self.chat_receipts.held_revision = 0;
            self.chat_receipts.table_initialized = true;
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
        let key = match update {
            ChatReceiptUpdate::FullItem {
                container, index, ..
            }
            | ChatReceiptUpdate::BaseItem {
                container, index, ..
            }
            | ChatReceiptUpdate::ItemRemoved { container, index } => Some((*container, *index)),
            _ => None,
        };
        let before = key.and_then(|key| held_item(&self.chat_receipts.items, key).cloned());
        let changed = apply_current(
            source,
            &mut self.chat_receipts.items,
            self.chat_receipts.table_initialized,
            update,
        );
        let held_changed =
            before != key.and_then(|key| held_item(&self.chat_receipts.items, key).cloned());
        if held_changed {
            self.chat_receipts.held_revision = self
                .chat_receipts
                .held_revision
                .checked_add(1)
                .expect("held linkshell receipt revision exhausted");
        }
        changed || held_changed
    }
}

fn held_item(
    items: &BTreeMap<(u8, u8), ChatSourceValue<ChatLinkshellItem>>,
    key: (u8, u8),
) -> Option<&ChatSourceValue<ChatLinkshellItem>> {
    items
        .get(&key)
        .filter(|item| (512..=515).contains(&item.value.item_number))
}

fn held_items(
    items: &BTreeMap<(u8, u8), ChatSourceValue<ChatLinkshellItem>>,
) -> Vec<HeldLinkshellItem> {
    items
        .iter()
        .filter(|(_, item)| (512..=515).contains(&item.value.item_number))
        .map(|(&(container, index), item)| HeldLinkshellItem {
            container,
            index,
            item: item.clone(),
        })
        .collect()
}

fn apply_current(
    source: &mut SelfChatSources,
    items: &mut BTreeMap<(u8, u8), ChatSourceValue<ChatLinkshellItem>>,
    table_initialized: bool,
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
        ChatReceiptUpdate::UnityPreference(value) => {
            source.unity_chat_preference = ChatSourceValue::received(*value)
        }
        ChatReceiptUpdate::UnityReady => source.unity_ready = ChatSourceValue::received(true),
        ChatReceiptUpdate::FullItem {
            container,
            index,
            item_number,
            extdata,
        } => {
            items.insert(
                (*container, *index),
                ChatSourceValue::received(ChatLinkshellItem {
                    item_number: *item_number,
                    metadata: ChatItemMetadata::Received(*extdata),
                    name: ffxi_proto::self_chat::linkshell_item_name(extdata),
                }),
            );
        }
        ChatReceiptUpdate::BaseItem {
            container,
            index,
            item_number,
        } => {
            let prior = items
                .get(&(*container, *index))
                .map(|item| item.value.clone())
                .or_else(|| table_initialized.then(initialized_item));
            let metadata = match prior {
                Some(prior) if prior.item_number == *item_number => prior.metadata,
                Some(_) => ChatItemMetadata::ClearedZero,
                None => ChatItemMetadata::Unknown,
            };
            let name = metadata
                .current_bytes()
                .and_then(ffxi_proto::self_chat::linkshell_item_name);
            items.insert(
                (*container, *index),
                ChatSourceValue::received(ChatLinkshellItem {
                    item_number: *item_number,
                    metadata,
                    name,
                }),
            );
        }
        ChatReceiptUpdate::ItemRemoved { container, index } => {
            items.insert(
                (*container, *index),
                ChatSourceValue::received(ChatLinkshellItem {
                    metadata: ChatItemMetadata::ClearedZero,
                    ..Default::default()
                }),
            );
        }
    }
    for slot in &mut source.linkshells {
        let reference = slot.reference.value;
        slot.item = if reference.index == 0 {
            ChatSourceValue::initialized(if table_initialized {
                initialized_item()
            } else {
                ChatLinkshellItem::default()
            })
        } else {
            items
                .get(&(reference.container, reference.index))
                .cloned()
                .unwrap_or_else(|| {
                    ChatSourceValue::initialized(if table_initialized {
                        initialized_item()
                    } else {
                        ChatLinkshellItem::default()
                    })
                })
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
        ChatReceiptUpdate::FullItem {
            container: 0,
            index,
            item_number: number,
            extdata,
        }
    }

    #[test]
    fn a_shell_message_is_due_once_until_the_shell_changes() {
        let mut scope = ChatReceiptScope::new(false);
        let mut due = |slot, index| {
            scope.shell_message_due(&ffxi_proto::self_chat::LinkshellSlot {
                slot,
                index,
                container: 0,
            })
        };
        assert!(due(1, 9));
        assert!(!due(1, 9), "the zone-in report repeats the same shell");
        assert!(due(2, 4), "the No.2 shell has its own message");
        assert!(due(1, 7));
        assert!(!due(1, 0));
        assert!(due(1, 7), "equipped again after it was removed");
    }

    #[test]
    fn held_shell_projection_tracks_unequipped_receipts_and_scope() {
        let mut state = state();
        initialize(&mut state, 4);
        let original_chat = state.self_chat_sources.clone();
        assert!(state.apply_event(&event(4, item(3, 513))));
        assert_eq!(state.self_chat_sources, original_chat);
        let snapshot = crate::wire_translate::state_to_snapshot(&state);
        let held = snapshot.held_linkshell_items.unwrap();
        assert_eq!(held.revision, 1);
        assert_eq!((held.items[0].container, held.items[0].index), (0, 3));
        assert_eq!(held.items[0].item.value.item_number, 513);
        assert!(matches!(
            held.items[0].item.value.metadata,
            ChatItemMetadata::Received(_)
        ));

        let mut restored = state.clone();
        restored.chat_receipts = ChatReceiptState::default();
        assert!(restored.held_linkshell_items().is_none());

        assert!(!state.apply_event(&event(
            4,
            ChatReceiptUpdate::BaseItem {
                container: 0,
                index: 3,
                item_number: 513,
            }
        )));
        assert!(!state.apply_event(&event(3, item(4, 512))));
        assert!(state.apply_event(&event(
            4,
            ChatReceiptUpdate::BaseItem {
                container: 0,
                index: 3,
                item_number: 514,
            }
        )));
        let replaced = state.held_linkshell_items().unwrap();
        assert_eq!(replaced.revision, 2);
        assert_eq!(
            replaced.items[0].item.value.metadata,
            ChatItemMetadata::ClearedZero
        );
        assert!(state.apply_event(&event(
            4,
            ChatReceiptUpdate::ItemRemoved {
                container: 0,
                index: 3,
            }
        )));
        assert!(state.held_linkshell_items().unwrap().items.is_empty());
        state.apply_event(&AgentEvent::Disconnected {
            reason: "done".into(),
        });
        assert!(state.held_linkshell_items().is_none());
        assert!(!state.apply_event(&event(4, item(3, 513))));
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
        // The preference dims the name only; availability stays with affiliation and readiness.
        assert!(a.apply_event(&event(12, ChatReceiptUpdate::UnityPreference(0))));
        let source = a.self_chat_sources.as_ref().unwrap();
        assert!(source.unity() && !source.unity_chat_active());
        assert_eq!(
            source.unity_chat_preference.origin,
            ChatSourceOrigin::Received
        );
        assert!(a.apply_event(&event(12, ChatReceiptUpdate::UnityPreference(1))));
        assert!(a.self_chat_sources.as_ref().unwrap().unity_chat_active());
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
            stage: Stage::MapBootstrap,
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
    fn same_character_zoning_retains_qualified_source_and_resumes_receipts() {
        let (tx, mut rx) = EventSender::channel(32);
        let mut scope = ChatReceiptScope::new(true);
        let mut state = state();
        scope.login(7, 231, &tx);
        assert!(state.apply_event(&rx.try_recv().unwrap()));
        state.apply_event(&event(scope.epoch, ChatReceiptUpdate::Unity(7)));
        state.apply_event(&AgentEvent::StageChanged {
            stage: Stage::InZone,
        });
        let prior = state.self_chat_sources.clone().unwrap();

        // The live order: the 0x00B zone-out reports Zoning and then the unknown zone,
        // both map loops repeat Zoning, then a duplicated LOGIN arrives.
        state.apply_event(&AgentEvent::StageChanged {
            stage: Stage::Zoning,
        });
        state.apply_event(&AgentEvent::ZoneChanged {
            from: None,
            to: kuluu_snapshot::ZONE_UNKNOWN,
            myroom: None,
            mog_zone_flag: false,
        });
        for _ in 0..2 {
            state.apply_event(&AgentEvent::StageChanged {
                stage: Stage::Zoning,
            });
        }
        assert_eq!(
            state.self_chat_sources.as_ref().map(|source| source.epoch),
            Some(prior.epoch)
        );
        for _ in 0..2 {
            state.apply_event(&AgentEvent::ZoneChanged {
                from: None,
                to: 232,
                myroom: None,
                mog_zone_flag: false,
            });
            scope.login(7, 232, &tx);
        }
        assert!(rx.try_recv().is_err());
        let source = state.self_chat_sources.as_ref().unwrap();
        assert_eq!(source.zone_generation, state.zone_generation);
        assert_eq!(source.epoch, prior.epoch);
        assert_eq!(source.unity_affiliation, prior.unity_affiliation);
        assert!(
            state.held_linkshell_items().is_some(),
            "the Linkshell command needs the held items after a zone change"
        );

        let mut packet = [0u8; 108];
        packet[84] = 3;
        scope.observe(7, ffxi_proto::map::s2c::CLISTATUS, &packet, &tx);
        // One 0x061 yields the affiliation and the Unity chat setting.
        assert!(state.apply_event(&rx.try_recv().unwrap()));
        state.apply_event(&rx.try_recv().unwrap());
        assert_eq!(
            state
                .self_chat_sources
                .as_ref()
                .unwrap()
                .unity_affiliation
                .value,
            3
        );

        state.apply_event(&AgentEvent::StageChanged {
            stage: Stage::InZone,
        });
        state.apply_event(&AgentEvent::StageChanged {
            stage: Stage::Zoning,
        });
        state.apply_event(&AgentEvent::ZoneChanged {
            from: Some(232),
            to: 231,
            myroom: None,
            mog_zone_flag: false,
        });
        scope.login(7, 231, &tx);
        assert_eq!(
            state.self_chat_sources.as_ref().unwrap().zone_generation,
            state.zone_generation
        );
        scope.observe(8, ffxi_proto::map::s2c::CLISTATUS, &packet, &tx);
        assert!(rx.try_recv().is_err());
        scope.login(8, 231, &tx);
        scope.observe(8, ffxi_proto::map::s2c::CLISTATUS, &packet, &tx);
        assert!(rx.try_recv().is_err());
        state.apply_event(&AgentEvent::Connected {
            account_id: 21,
            char_id: 8,
            character: "Other".into(),
            zone_id: 231,
        });
        assert!(state.self_chat_sources.is_none());
    }
    #[test]
    fn zoning_does_not_requalify_a_stale_source() {
        let mut state = state();
        initialize(&mut state, 35);
        state.self_chat_sources.as_mut().unwrap().zone_generation -= 1;
        state.apply_event(&AgentEvent::ZoneChanged {
            from: Some(231),
            to: 232,
            myroom: None,
            mog_zone_flag: false,
        });
        assert!(state.self_chat_sources.is_none());
    }
    #[test]
    fn prelogin_accumulator_matches_serial_reducer_and_never_publishes_unbound() {
        let (tx, mut rx) = EventSender::channel(32);
        let mut scope = ChatReceiptScope::new(true);
        let mut unity = [0; 108];
        unity[84] = 7;
        unity[0x5c] = 1;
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
        expected.apply_event(&event(scope.epoch, ChatReceiptUpdate::UnityPreference(1)));
        expected.apply_event(&event(scope.epoch, ChatReceiptUpdate::UnityReady));
        assert_eq!(reduced.self_chat_sources, expected.self_chat_sources);
        assert!(reduced
            .self_chat_sources
            .as_ref()
            .unwrap()
            .unity_chat_active());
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

    #[test]
    fn base_item_preserves_same_identity_metadata_and_clears_changed_identity() {
        let mut state = state();
        initialize(&mut state, 40);
        state.apply_event(&event(40, slot(3)));
        state.apply_event(&event(40, item(3, 513)));
        let before = state.self_chat_sources.clone().unwrap();
        assert!(!state.apply_event(&event(
            40,
            ChatReceiptUpdate::BaseItem {
                container: 0,
                index: 3,
                item_number: 513,
            }
        )));
        assert_eq!(state.self_chat_sources, Some(before.clone()));
        assert_eq!(before.linkshell_name(0), Some("A"));
        assert!(state.apply_event(&event(
            40,
            ChatReceiptUpdate::BaseItem {
                container: 0,
                index: 3,
                item_number: 514,
            }
        )));
        let source = state.self_chat_sources.as_ref().unwrap();
        assert_eq!(source.linkshell(0), Some(true));
        assert_eq!(source.linkshell_name(0), None);
        assert_eq!(
            source.linkshells[0].item.value.metadata,
            ChatItemMetadata::ClearedZero
        );
        assert_eq!(
            source.linkshells[0].item.value.metadata.current_bytes(),
            Some(&[0; 24])
        );
        assert_eq!(source.linkshells[0].item.origin, ChatSourceOrigin::Received);
        assert_eq!(source.unity_affiliation, before.unity_affiliation);
        assert_eq!(source.linkshells[1], before.linkshells[1]);
        assert!(state.apply_event(&event(
            40,
            ChatReceiptUpdate::FullItem {
                container: 0,
                index: 3,
                item_number: 514,
                extdata: [0; 24],
            }
        )));
        assert_eq!(
            state.self_chat_sources.as_ref().unwrap().linkshells[0]
                .item
                .value
                .metadata,
            ChatItemMetadata::Received([0; 24])
        );
        let received = state.self_chat_sources.clone();
        assert!(!state.apply_event(&event(
            40,
            ChatReceiptUpdate::FullItem {
                container: 0,
                index: 3,
                item_number: 514,
                extdata: [0; 24],
            }
        )));
        assert_eq!(state.self_chat_sources, received);
    }

    #[test]
    fn metadata_clear_witnesses_do_not_invent_unknown_prior_identity() {
        let mut state = state();
        initialize(&mut state, 41);
        state.apply_event(&event(41, slot(3)));
        assert_eq!(
            state.self_chat_sources.as_ref().unwrap().linkshells[0]
                .item
                .value
                .metadata,
            ChatItemMetadata::InitializedZero
        );
        state.chat_receipts.table_initialized = false;
        state.apply_event(&event(
            41,
            ChatReceiptUpdate::BaseItem {
                container: 0,
                index: 3,
                item_number: 513,
            },
        ));
        assert_eq!(
            state.self_chat_sources.as_ref().unwrap().linkshells[0]
                .item
                .value
                .metadata,
            ChatItemMetadata::Unknown
        );
        state.apply_event(&event(
            41,
            ChatReceiptUpdate::BaseItem {
                container: 0,
                index: 3,
                item_number: 514,
            },
        ));
        assert_eq!(
            state.self_chat_sources.as_ref().unwrap().linkshells[0]
                .item
                .value
                .metadata,
            ChatItemMetadata::ClearedZero
        );
        state.apply_event(&event(
            41,
            ChatReceiptUpdate::ItemRemoved {
                container: 0,
                index: 3,
            },
        ));
        let removed = state.self_chat_sources.as_ref().unwrap();
        assert_eq!(removed.linkshell(0), Some(false));
        assert_eq!(removed.linkshells[0].item.value.item_number, 0);
        assert_eq!(
            removed.linkshells[0].item.value.metadata,
            ChatItemMetadata::ClearedZero
        );
        state.apply_event(&AgentEvent::Disconnected {
            reason: "done".into(),
        });
        assert!(state.self_chat_sources.is_none());
        assert!(!state.chat_receipts.table_initialized);
        state.stage = Stage::Zoning;
        assert!(!state.apply_event(&event(41, item(3, 513))));
    }

    #[test]
    fn record_keys_and_shared_references_preserve_current_metadata_independently() {
        let mut state = state();
        initialize(&mut state, 42);
        state.apply_event(&event(42, item(3, 513)));
        for slot in 1..=2 {
            state.apply_event(&event(
                42,
                ChatReceiptUpdate::Linkshell {
                    slot,
                    reference: ChatLinkshellReference {
                        container: 0,
                        index: 3,
                    },
                },
            ));
        }
        let shared = state.self_chat_sources.as_ref().unwrap();
        assert_eq!(shared.linkshell_name(0), Some("A"));
        assert_eq!(shared.linkshells[0].item, shared.linkshells[1].item);
        state.apply_event(&event(
            42,
            ChatReceiptUpdate::Linkshell {
                slot: 2,
                reference: ChatLinkshellReference {
                    container: 1,
                    index: 3,
                },
            },
        ));
        state.apply_event(&event(
            42,
            ChatReceiptUpdate::BaseItem {
                container: 1,
                index: 3,
                item_number: 513,
            },
        ));
        let source = state.self_chat_sources.as_ref().unwrap();
        assert_eq!(source.linkshell_name(0), Some("A"));
        assert_eq!(source.linkshell_name(1), None);
        assert_eq!(
            source.linkshells[1].item.value.metadata,
            ChatItemMetadata::ClearedZero
        );
        state.apply_event(&event(
            42,
            ChatReceiptUpdate::FullItem {
                container: 0,
                index: 3,
                item_number: 513,
                extdata: [0; 24],
            },
        ));
        let source = state.self_chat_sources.as_ref().unwrap();
        assert_eq!(source.linkshell_name(0), None);
        assert_eq!(
            source.linkshells[0].item.value.metadata,
            ChatItemMetadata::Received([0; 24])
        );
        assert_eq!(
            source.linkshells[1].item.value.metadata,
            ChatItemMetadata::ClearedZero
        );
    }

    #[test]
    fn packet_replay_preserves_partial_minima_quantity_semantics_and_atomic_rejection() {
        use ffxi_proto::map::s2c;
        let (tx, mut rx) = EventSender::channel(64);
        let mut scope = ChatReceiptScope::new(true);
        let mut state = state();
        let mut apply =
            |scope: &mut ChatReceiptScope, state: &mut SessionState, opcode, body: &[u8]| {
                scope.observe(7, opcode, body, &tx);
                let mut changed = false;
                while let Ok(event) = rx.try_recv() {
                    changed |= state.apply_event(&event);
                }
                changed
            };
        scope.login(7, 231, &tx);
        apply(&mut scope, &mut state, 0, &[]);
        apply(
            &mut scope,
            &mut state,
            ffxi_proto::self_chat::LINKSHELL_SLOT_OPCODE,
            &[1, 3, 0],
        );
        let mut full = [0; 37];
        full[8..10].copy_from_slice(&513u16.to_le_bytes());
        full[11] = 3;
        full[13 + 9] = (27 << 2) | 3;
        full[13 + 10] = 0xf0;
        assert!(apply(&mut scope, &mut state, s2c::ITEM_ATTR, &full));
        let original = state.self_chat_sources.clone();
        for (opcode, minimum) in [
            (s2c::ITEM_NUM, 8),
            (s2c::ITEM_LIST, 12),
            (s2c::ITEM_ATTR, 37),
        ] {
            for length in 0..minimum {
                assert!(!apply(&mut scope, &mut state, opcode, &full[..length]));
                assert_eq!(state.self_chat_sources, original);
            }
        }
        let mut base = [0; 12];
        base[4..6].copy_from_slice(&513u16.to_le_bytes());
        base[7] = 3;
        assert!(!apply(&mut scope, &mut state, s2c::ITEM_LIST, &base));
        assert_eq!(
            state.self_chat_sources, original,
            "same-number zero quantity retains metadata"
        );
        let mut quantity = [0; 8];
        quantity[..4].copy_from_slice(&2u32.to_le_bytes());
        quantity[5] = 3;
        quantity[6] = 255;
        assert!(!apply(&mut scope, &mut state, s2c::ITEM_NUM, &quantity));
        assert_eq!(state.self_chat_sources, original);
        quantity[..4].fill(0);
        assert!(apply(&mut scope, &mut state, s2c::ITEM_NUM, &quantity));
        let cleared = state.self_chat_sources.clone();
        quantity[0] = 1;
        assert!(!apply(&mut scope, &mut state, s2c::ITEM_NUM, &quantity));
        assert_eq!(
            state.self_chat_sources, cleared,
            "positive quantity cannot resurrect identity"
        );
        assert_eq!(
            state.self_chat_sources.as_ref().unwrap().linkshell(0),
            Some(false)
        );
        assert!(apply(&mut scope, &mut state, s2c::ITEM_LIST, &base));
        assert_eq!(
            state.self_chat_sources.as_ref().unwrap().linkshell(0),
            Some(true)
        );
        assert_eq!(
            state.self_chat_sources.as_ref().unwrap().linkshells[0]
                .item
                .value
                .metadata,
            ChatItemMetadata::ClearedZero
        );
    }
}
