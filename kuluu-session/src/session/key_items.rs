use std::collections::BTreeSet;

use super::{fold_seen_ids_into_look_flags, mark_seen_send_block_reason, KeyItemTableFlags};
use crate::state::AgentEvent;
use ffxi_proto::decode;

/// Character-scoped requests survive map reconnects, but never authentication changes.
pub(super) struct PendingKeyItemsSeen {
    pub character_id: u32,
    tables: [BTreeSet<u16>; decode::ScenarioItem::TABLE_COUNT],
}

pub(super) struct SeenUpdate {
    pub table_index: u16,
    pub act_index: u16,
    pub look_flags: [u32; decode::ScenarioItem::WORDS],
}

impl PendingKeyItemsSeen {
    pub fn new(character_id: u32) -> Self {
        Self {
            character_id,
            tables: std::array::from_fn(|_| BTreeSet::new()),
        }
    }

    pub fn enqueue(&mut self, table_index: u16, ids: Vec<u16>) {
        let Some(pending) = self.tables.get_mut(table_index as usize) else {
            tracing::warn!(table_index, "key-item mark-seen for out-of-range table");
            return;
        };
        pending.extend(ids.into_iter().filter(|id| {
            *id as usize / decode::ScenarioItem::BITS_PER_TABLE == table_index as usize
        }));
    }

    /// Preparing a batch preserves it until the containing datagram sends successfully.
    pub fn prepare(
        &mut self,
        tables: &[KeyItemTableFlags; decode::ScenarioItem::TABLE_COUNT],
        in_event: bool,
        self_act_index: Option<u16>,
    ) -> Vec<SeenUpdate> {
        let mut updates = Vec::new();
        for (index, pending) in self.tables.iter_mut().enumerate() {
            if pending.is_empty() {
                continue;
            }
            let table = &tables[index];
            let Ok(act_index) =
                mark_seen_send_block_reason(in_event, self_act_index, table.received)
            else {
                continue;
            };
            let mut look_flags = table.look_flags;
            let ids: Vec<_> = pending.iter().copied().collect();
            if fold_seen_ids_into_look_flags(index as u16, &ids, &mut look_flags) {
                updates.push(SeenUpdate {
                    table_index: index as u16,
                    act_index,
                    look_flags,
                });
            } else {
                pending.clear();
            }
        }
        updates
    }

    /// The server does not echo mark-seen; this commits a successful local send, not a server acknowledgement.
    pub fn commit(
        &mut self,
        update: SeenUpdate,
        tables: &mut [KeyItemTableFlags; decode::ScenarioItem::TABLE_COUNT],
    ) -> AgentEvent {
        let index = update.table_index as usize;
        let seen_ids = decode::ScenarioItem::ids_from_flags(update.table_index, &update.look_flags);
        self.tables[index].retain(|id| seen_ids.binary_search(id).is_err());
        let table = &mut tables[index];
        table.look_flags = update.look_flags;
        AgentEvent::KeyItemsUpdated {
            table_index: update.table_index,
            ids: decode::ScenarioItem::ids_from_flags(update.table_index, &table.get_flags),
            seen_ids,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables() -> [KeyItemTableFlags; decode::ScenarioItem::TABLE_COUNT] {
        [KeyItemTableFlags::default(); decode::ScenarioItem::TABLE_COUNT]
    }

    #[test]
    fn missing_table_index_and_event_readiness_retain_the_request() {
        let mut pending = PendingKeyItemsSeen::new(3);
        let mut state = tables();
        pending.enqueue(3, vec![1738]);
        assert!(pending.prepare(&state, false, Some(1024)).is_empty());
        state[3].received = true;
        assert!(pending.prepare(&state, false, None).is_empty());
        assert!(pending.prepare(&state, true, Some(1024)).is_empty());
        assert_eq!(pending.prepare(&state, false, Some(1024)).len(), 1);
        assert_eq!(state[3].look_flags, [0; decode::ScenarioItem::WORDS]);
    }

    #[test]
    fn uncommitted_send_retries_and_success_retires_only_the_sent_ids() {
        let mut pending = PendingKeyItemsSeen::new(3);
        let mut state = tables();
        state[3].received = true;
        fold_seen_ids_into_look_flags(3, &[1740], &mut state[3].look_flags);
        fold_seen_ids_into_look_flags(3, &[1738, 1739, 1740], &mut state[3].get_flags);
        pending.enqueue(3, vec![1738, 1738]);
        let failed = pending.prepare(&state, false, Some(1024));
        let retry = pending.prepare(&state, false, Some(1024));
        assert_eq!(failed.len(), 1);
        assert_eq!(retry[0].look_flags, failed[0].look_flags);
        assert_eq!(
            decode::ScenarioItem::ids_from_flags(3, &retry[0].look_flags),
            [1738, 1740]
        );
        pending.enqueue(3, vec![1739]);
        let event = pending.commit(retry.into_iter().next().unwrap(), &mut state);
        let AgentEvent::KeyItemsUpdated {
            table_index,
            ids,
            seen_ids,
        } = event
        else {
            panic!("successful publication must acknowledge the updated table");
        };
        assert_eq!(table_index, 3);
        assert_eq!(ids, [1738, 1739, 1740]);
        assert_eq!(seen_ids, [1738, 1740]);
        let next = pending.prepare(&state, false, Some(1024));
        assert_eq!(next.len(), 1);
        assert_eq!(
            decode::ScenarioItem::ids_from_flags(3, &next[0].look_flags),
            [1738, 1739, 1740]
        );
        pending.commit(next.into_iter().next().unwrap(), &mut state);
        assert!(pending.prepare(&state, false, Some(1024)).is_empty());
    }

    #[test]
    fn authoritative_seen_bits_retire_redundant_requests_without_a_packet() {
        let mut pending = PendingKeyItemsSeen::new(3);
        let mut state = tables();
        pending.enqueue(3, vec![1738]);
        state[3].received = true;
        fold_seen_ids_into_look_flags(3, &[1738], &mut state[3].look_flags);
        assert!(pending.prepare(&state, false, Some(1024)).is_empty());
        assert!(pending.tables[3].is_empty());
    }

    #[test]
    fn zone_reset_preserves_requests_but_a_new_character_starts_empty() {
        let mut character_a = PendingKeyItemsSeen::new(3);
        let mut state = tables();
        state[3].received = true;
        character_a.enqueue(3, vec![1738]);
        assert_eq!(character_a.prepare(&state, false, Some(1024)).len(), 1);
        state = tables();
        assert!(character_a.prepare(&state, false, None).is_empty());
        state[3].received = true;
        let next_zone = character_a.prepare(&state, false, Some(2048));
        assert_eq!(next_zone.len(), 1);
        assert_eq!(next_zone[0].act_index, 2048);
        assert_eq!(character_a.character_id, 3);
        drop(character_a);
        let mut character_b = PendingKeyItemsSeen::new(6);
        assert_eq!(character_b.character_id, 6);
        assert!(character_b.prepare(&state, false, Some(1024)).is_empty());
    }

    #[test]
    fn tables_are_independent_and_invalid_ids_never_enter_a_batch() {
        let mut pending = PendingKeyItemsSeen::new(3);
        let mut state = tables();
        state[0].received = true;
        pending.enqueue(u16::MAX, vec![5]);
        pending.enqueue(0, vec![5, 1738]);
        pending.enqueue(3, vec![1738, 5]);
        let ready = pending.prepare(&state, false, Some(1024));
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0].table_index, 0);
        assert_eq!(
            decode::ScenarioItem::ids_from_flags(0, &ready[0].look_flags),
            [5]
        );
        pending.commit(ready.into_iter().next().unwrap(), &mut state);
        state[3].received = true;
        let ready = pending.prepare(&state, false, Some(1024));
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0].table_index, 3);
        assert_eq!(
            decode::ScenarioItem::ids_from_flags(3, &ready[0].look_flags),
            [1738]
        );
    }
}
