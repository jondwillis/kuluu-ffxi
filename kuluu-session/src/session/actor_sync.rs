//! c2s 0x017: the request for an actor that the client holds only in part
//! (docs/charts/packet-requests-not-sent.md#incomplete-actor).
//!
//! The client keeps, for each actor index, the id it last saw there and the
//! information blocks it received for that id. A partial update that still leaves
//! blocks missing, or that names a new id at a used index, makes it ask the
//! server to send the actor again.

use super::codec::build_subpacket_header;
use super::rest_send_gate::RestSendGate;
use std::collections::HashMap;
use std::time::Instant;

/// The first actor index past the reference's table.
const INDEX_LIMIT: u16 = 0x900;
/// The SendFlg bit of a despawn.
const DESPAWN: u8 = 0x20;
/// The five blocks of a complete s2c 0x00D.
const PC_BLOCKS: u8 = 0x1F;
/// The blocks of a complete s2c 0x00E.
const NPC_BLOCKS: u8 = 0x07;
/// The same for an actor that wears equipment, which also needs its look block.
const EQUIPPED_NPC_BLOCKS: u8 = 0x17;
/// Offset of the s2c 0x00E look-kind byte after the four header bytes.
const LOOK_KIND_OFFSET: usize = 0x2C;
/// The id stored after a despawn.
const DESPAWNED_ID: u32 = u32::MAX;

/// What the client held about one index, and what the packet brought.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ActorResend {
    pub(crate) index: u16,
    pub(crate) new_id: u32,
    pub(crate) held_id: u32,
    pub(crate) held_blocks: u8,
    pub(crate) new_blocks: u8,
}

#[derive(Debug, Clone, Copy, Default)]
struct Held {
    id: u32,
    blocks: u8,
}

#[derive(Debug, Default)]
pub(crate) struct ActorSync {
    held: HashMap<u16, Held>,
    /// A request inside the packet id's send interval is dropped, not queued.
    gate: RestSendGate,
    pending: Option<ActorResend>,
}

/// The blocks a complete s2c 0x00E carries for this actor.
fn npc_blocks(data: &[u8]) -> u8 {
    match data.get(LOOK_KIND_OFFSET).copied().unwrap_or(0) & 7 {
        1 | 7 => EQUIPPED_NPC_BLOCKS,
        _ => NPC_BLOCKS,
    }
}

impl ActorSync {
    /// Takes an accepted s2c 0x00D (`npc` false) or 0x00E as it arrives.
    pub(crate) fn observe_update(
        &mut self,
        npc: bool,
        head: &ffxi_proto::decode::PosHead,
        data: &[u8],
    ) {
        let (id, index, blocks) = (head.unique_no, head.act_index, head.send_flag);
        self.observe(npc, id, index, blocks, data, Instant::now());
    }

    /// Takes an s2c 0x00D (`npc` false) or 0x00E update of actor `id` at `index`.
    fn observe(
        &mut self,
        npc: bool,
        id: u32,
        index: u16,
        send_flag: u8,
        data: &[u8],
        now: Instant,
    ) {
        if index >= INDEX_LIMIT {
            return;
        }
        let held = self.held.entry(index).or_default();
        let all = if npc { npc_blocks(data) } else { PC_BLOCKS };
        let replaced = held.id != id && held.id != 0 && held.id != DESPAWNED_ID;
        let incomplete = held.blocks & all != all && send_flag & all != all && send_flag != DESPAWN;
        let ask = if npc {
            (replaced && send_flag != all) || incomplete
        } else if held.id == id {
            incomplete
        } else {
            replaced && send_flag != all
        };
        let request = ActorResend {
            index,
            new_id: id,
            held_id: held.id,
            held_blocks: held.blocks,
            new_blocks: send_flag,
        };
        *held = if send_flag & DESPAWN != 0 {
            Held {
                id: DESPAWNED_ID,
                blocks: 0,
            }
        } else {
            Held {
                id,
                blocks: held.blocks | send_flag,
            }
        };
        if ask
            && self
                .gate
                .admit(ffxi_proto::map::c2s::ACTOR_RESEND_REQUEST, now)
        {
            self.pending = Some(request);
        }
    }

    /// The request the next datagram carries.
    pub(crate) fn take(&mut self) -> Option<ActorResend> {
        self.pending.take()
    }
}

/// c2s 0x017, 20 bytes.
pub(crate) fn build_subpacket_actor_resend(sync: u16, request: ActorResend) -> Vec<u8> {
    let mut buf = vec![0u8; 20];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::ACTOR_RESEND_REQUEST,
        5,
        sync,
    ));
    buf[4..6].copy_from_slice(&request.index.to_le_bytes());
    buf[8..12].copy_from_slice(&request.new_id.to_le_bytes());
    buf[12..16].copy_from_slice(&request.held_id.to_le_bytes());
    buf[16..18].copy_from_slice(&u16::from(request.held_blocks).to_le_bytes());
    buf[18..20].copy_from_slice(&u16::from(request.new_blocks).to_le_bytes());
    buf
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const PC: u32 = 0x0000_2711;
    const NPC: u32 = 0x0100_0045;
    const INDEX: u16 = 0x45;

    struct Feed {
        sync: ActorSync,
        now: Instant,
    }

    impl Feed {
        fn new() -> Self {
            Self {
                sync: ActorSync::default(),
                now: Instant::now(),
            }
        }

        /// One update, past the send interval of the update before it.
        fn update(&mut self, npc: bool, id: u32, flag: u8, look: u8) -> Option<ActorResend> {
            self.now += Duration::from_secs(2);
            let mut data = [0u8; 0x40];
            data[LOOK_KIND_OFFSET] = look;
            self.sync.observe(npc, id, INDEX, flag, &data, self.now);
            self.sync.take()
        }
    }

    #[test]
    fn the_request_carries_the_held_and_the_new_actor() {
        let request = ActorResend {
            index: 0x0445,
            new_id: 0x0102_0304,
            held_id: 0x0506_0708,
            held_blocks: 0x0F,
            new_blocks: 0x01,
        };
        assert_eq!(
            build_subpacket_actor_resend(0x0210, request),
            [0x17, 0x0A, 0x10, 2, 0x45, 4, 0, 0, 4, 3, 2, 1, 8, 7, 6, 5, 0x0F, 0, 1, 0]
        );
    }

    #[test]
    fn a_player_is_asked_for_only_after_a_first_update_left_blocks_missing() {
        let mut feed = Feed::new();
        assert_eq!(feed.update(false, PC, 0x01, 0), None);
        let asked = feed.update(false, PC, 0x02, 0).expect("still incomplete");
        assert_eq!(
            (asked.held_id, asked.held_blocks, asked.new_blocks),
            (PC, 0x01, 0x02)
        );
        assert_eq!(feed.update(false, PC, 0x1F, 0), None);
        assert_eq!(feed.update(false, PC, 0x01, 0), None);
    }

    #[test]
    fn a_new_player_at_a_used_index_is_asked_for_unless_the_update_is_complete() {
        let mut feed = Feed::new();
        assert_eq!(feed.update(false, PC, 0x1F, 0), None);
        assert_eq!(feed.update(false, PC + 1, 0x1F, 0), None);
        let asked = feed.update(false, PC + 2, 0x01, 0).expect("replaced");
        assert_eq!((asked.held_id, asked.new_id), (PC + 1, PC + 2));
    }

    #[test]
    fn a_despawn_empties_the_index() {
        let mut feed = Feed::new();
        assert_eq!(feed.update(false, PC, 0x1F, 0), None);
        assert_eq!(feed.update(false, PC, DESPAWN, 0), None);
        assert_eq!(feed.update(false, PC, 0x01, 0), None);
    }

    #[test]
    fn a_first_partial_npc_update_asks_and_a_complete_one_does_not() {
        let mut feed = Feed::new();
        let asked = feed.update(true, NPC, 0x01, 0).expect("incomplete");
        assert_eq!((asked.held_id, asked.held_blocks), (0, 0));
        assert_eq!(feed.update(true, NPC, 0x07, 0), None);
        assert_eq!(feed.update(true, NPC, 0x01, 0), None);
    }

    #[test]
    fn an_equipped_npc_also_needs_its_look_block() {
        let mut feed = Feed::new();
        assert!(feed.update(true, NPC, 0x07, 1).is_some());
        assert_eq!(feed.update(true, NPC, 0x17, 1), None);
        assert_eq!(feed.update(true, NPC, 0x07, 1), None);
    }

    #[test]
    fn requests_inside_one_second_are_dropped() {
        let mut feed = Feed::new();
        assert!(feed.update(true, NPC, 0x01, 0).is_some());
        let soon = feed.now + Duration::from_millis(900);
        feed.sync.observe(true, NPC + 1, 0x46, 0x01, &[], soon);
        assert_eq!(feed.sync.take(), None);
        let later = feed.now + Duration::from_millis(1100);
        feed.sync.observe(true, NPC + 2, 0x47, 0x01, &[], later);
        assert_eq!(feed.sync.take().map(|r| r.index), Some(0x47));
    }
}
