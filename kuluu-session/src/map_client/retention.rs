//! Repeats of c2s packets that the server has not acknowledged.
//!
//! The reference keeps each sent packet in a ring on its connection and puts
//! every one of them, unchanged and oldest first, into each later datagram
//! until a server datagram header acknowledges the packet's number. There is no
//! resend count, no per-packet timeout and no answering s2c id
//! (docs/map-transport-resend-observations-yxn4-125-20261225.json). Only the
//! datagram around a repeat is new.
//!
//! A repeat must keep its number: the server takes a sub-packet only when its
//! number is above the datagram number it took last and not above the one that
//! carries it (vendor/server/src/map/map_networking.cpp MapNetworking::parse),
//! so a repeat under a new number would run the request twice. The same rule
//! means a datagram must never carry a number above a packet it leaves out.

use std::collections::VecDeque;

use anyhow::{bail, Result};
use ffxi_proto::{framing, map::c2s};

use crate::net_health::is_fresh_server_seq;

/// Packets one connection keeps, as many as the reference's ring. The size was
/// read from the client, not observed; the cited record does not show it.
pub(super) const RING_SLOTS: usize = 30;

/// Sub-packet bytes one datagram takes before the backlog waits for a later
/// one. The reference's limit is a runtime value that was not read; this stays
/// well below the server's 2500-byte receive and inflate buffers
/// (vendor/server/src/map/map_constants.h kMaxBufferSize).
pub(super) const DATAGRAM_PACKET_BYTES: usize = 1300;

/// c2s 0x016, the actor data request.
const ACTOR_REQUEST: u16 = 0x016;

/// A newer packet with the same key takes the place of the unacknowledged one.
type Key = (u16, u16);

/// The reference keys the position update and the actor request, the latter
/// by actor index so that requests for two actors both stay. The 0x016 key was
/// read from the client, not observed; the cited record has no 0x016.
fn replacement_key(opcode: u16, body: &[u8]) -> Option<Key> {
    match opcode {
        c2s::POS => Some((opcode, 0)),
        ACTOR_REQUEST => body
            .get(..2)
            .map(|index| (opcode, u16::from_le_bytes([index[0], index[1]]))),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub(super) struct Retained {
    /// The number of the packet's first send, also in its bytes 2-3.
    number: u16,
    key: Option<Key>,
    bytes: Vec<u8>,
}

/// One datagram's sub-packets, and what the ring takes once it has left.
#[derive(Debug)]
pub(super) struct Outgoing {
    pub(super) payload: Vec<u8>,
    /// The datagram number. A datagram that leaves part of the backlog out
    /// takes the number of the last packet it carries, so the server's
    /// acknowledgement cannot pass a packet it never saw.
    pub(super) number: u16,
    fresh: Vec<Retained>,
}

#[derive(Debug, Default)]
pub(super) struct Retention {
    packets: VecDeque<Retained>,
    newest_server: Option<u16>,
}

fn split(payload: &[u8]) -> Result<Vec<Retained>> {
    let mut packets = Vec::new();
    let mut offset = 0;
    for packet in framing::walk_sub_packets(payload) {
        let packet = match packet {
            Ok(packet) => packet,
            Err(_) if payload[offset..].iter().all(|&byte| byte == 0) => break,
            Err(error) => bail!("c2s payload at byte {offset}: {error}"),
        };
        let end = offset + framing::SUBPACKET_HEADER_SIZE + packet.data.len();
        packets.push(Retained {
            number: packet.sequence,
            key: replacement_key(packet.opcode, packet.data),
            bytes: payload[offset..end].to_vec(),
        });
        offset = end;
    }
    Ok(packets)
}

impl Retention {
    pub(super) fn len(&self) -> usize {
        self.packets.len()
    }

    /// Puts the unacknowledged packets ahead of `new`, oldest first. Nothing
    /// changes until [`Self::commit`], so a failed send retains no packet its
    /// caller will queue again.
    ///
    /// Refuses the whole of `new` when the ring has no slot for each of its
    /// packets: a packet sent without a slot would be lost without a sign. The
    /// reference's behavior with a full ring was not observed.
    pub(super) fn compose(&self, new: &[u8], datagram_number: u16) -> Result<Outgoing> {
        let fresh = split(new)?;
        let kept: Vec<&Retained> = self
            .packets
            .iter()
            .filter(|old| !replaced(old, &fresh))
            .collect();
        if !fresh.is_empty() && kept.len() + fresh.len() > RING_SLOTS {
            bail!(
                "{} unacknowledged c2s packets; no slot for {} more",
                kept.len(),
                fresh.len()
            );
        }

        let mut payload = Vec::new();
        let mut last_carried = datagram_number;
        let mut truncated = false;
        for packet in kept.into_iter().chain(&fresh) {
            if !payload.is_empty() && payload.len() + packet.bytes.len() > DATAGRAM_PACKET_BYTES {
                truncated = true;
                break;
            }
            payload.extend_from_slice(&packet.bytes);
            last_carried = packet.number;
        }
        Ok(Outgoing {
            payload,
            number: if truncated {
                last_carried
            } else {
                datagram_number
            },
            fresh,
        })
    }

    /// Takes the new packets of a datagram that has left.
    pub(super) fn commit(&mut self, outgoing: Outgoing) {
        self.packets.retain(|old| !replaced(old, &outgoing.fresh));
        self.packets.extend(outgoing.fresh);
    }

    /// Forgets the server sequence, so the next datagram's acknowledgement
    /// counts whatever its number.
    pub(super) fn restart_server_sequence(&mut self) {
        self.newest_server = None;
    }

    /// Releases the packets a server datagram header acknowledges: those whose
    /// number `ack` has reached, in 16-bit wrapping order. A datagram no newer
    /// than the last one acknowledges nothing, as in the reference.
    pub(super) fn server_datagram(&mut self, server_number: u16, ack: u16) {
        if !is_fresh_server_seq(self.newest_server, server_number) {
            return;
        }
        self.newest_server = Some(server_number);
        self.packets
            .retain(|packet| (ack.wrapping_sub(packet.number) as i16) < 0);
    }
}

fn replaced(old: &Retained, fresh: &[Retained]) -> bool {
    old.key.is_some() && fresh.iter().any(|new| new.key == old.key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(opcode: u16, number: u16, body: &[u8]) -> Vec<u8> {
        let size = framing::SUBPACKET_HEADER_SIZE + body.len();
        let mut bytes = framing::subpacket_header_word(opcode, framing::subpacket_size_words(size))
            .to_le_bytes()
            .to_vec();
        bytes.extend_from_slice(&number.to_le_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    fn action(number: u16) -> Vec<u8> {
        packet(c2s::ACTION, number, &[number as u8; 24])
    }

    /// Composes and commits one datagram, and returns it.
    fn send(ring: &mut Retention, new: &[u8], number: u16) -> (Vec<u8>, u16) {
        let outgoing = ring.compose(new, number).unwrap();
        let sent = (outgoing.payload.clone(), outgoing.number);
        ring.commit(outgoing);
        sent
    }

    #[test]
    fn an_unacknowledged_packet_repeats_unchanged_in_every_later_datagram() {
        let mut ring = Retention::default();
        let (first, second) = (action(7), action(9));
        assert_eq!(send(&mut ring, &first, 7), (first.clone(), 7));
        assert_eq!(send(&mut ring, &[], 8), (first.clone(), 8));
        let both = [first.clone(), second.clone()].concat();
        assert_eq!(send(&mut ring, &second, 9), (both.clone(), 9));
        assert_eq!(send(&mut ring, &[], 10), (both, 10));
    }

    #[test]
    fn a_datagram_that_did_not_leave_retains_nothing() {
        let ring = Retention::default();
        ring.compose(&action(7), 7).unwrap();
        assert_eq!(ring.len(), 0);
    }

    #[test]
    fn the_acknowledgement_of_its_number_stops_a_packet_and_one_below_does_not() {
        let mut ring = Retention::default();
        send(&mut ring, &action(20), 20);
        ring.server_datagram(1, 19);
        assert_eq!(ring.len(), 1);
        ring.server_datagram(2, 20);
        assert_eq!(ring.len(), 0);
    }

    #[test]
    fn the_stop_rule_follows_the_number_wrap() {
        let mut ring = Retention::default();
        send(&mut ring, &action(0xFFFF), 0xFFFF);
        send(&mut ring, &action(0), 0);
        ring.server_datagram(1, 0xFFFE);
        assert_eq!(ring.len(), 2);
        ring.server_datagram(2, 0xFFFF);
        assert_eq!(send(&mut ring, &[], 1).0, action(0));
        ring.server_datagram(3, 0);
        assert_eq!(ring.len(), 0);
    }

    #[test]
    fn a_server_datagram_no_newer_than_the_last_acknowledges_nothing() {
        let mut ring = Retention::default();
        send(&mut ring, &action(20), 20);
        ring.server_datagram(5, 19);
        ring.server_datagram(5, 20);
        ring.server_datagram(4, 20);
        assert_eq!(ring.len(), 1);
        ring.server_datagram(6, 20);
        assert_eq!(ring.len(), 0);
    }

    #[test]
    fn a_newer_position_replaces_the_unacknowledged_one_and_otherwise_it_repeats() {
        let mut ring = Retention::default();
        let old = packet(c2s::POS, 3, &[1; 28]);
        send(&mut ring, &old, 3);
        send(&mut ring, &action(4), 4);
        assert_eq!(
            send(&mut ring, &[], 5).0,
            [old, action(4)].concat(),
            "the unacknowledged position repeats unchanged"
        );
        let new = packet(c2s::POS, 6, &[2; 28]);
        assert_eq!(
            send(&mut ring, &new, 6).0,
            [action(4), new.clone()].concat()
        );
        assert_eq!(send(&mut ring, &[], 7).0, [action(4), new].concat());
        assert_eq!(ring.len(), 2);
    }

    #[test]
    fn actor_requests_replace_only_the_request_for_the_same_actor() {
        let mut ring = Retention::default();
        let request = |number, index: u16| {
            let mut body = [0; 4];
            body[..2].copy_from_slice(&index.to_le_bytes());
            packet(ACTOR_REQUEST, number, &body)
        };
        send(&mut ring, &request(1, 100), 1);
        send(&mut ring, &request(2, 101), 2);
        assert_eq!(
            send(&mut ring, &request(3, 100), 3).0,
            [request(2, 101), request(3, 100)].concat()
        );
    }

    #[test]
    fn a_full_ring_refuses_new_packets_and_still_repeats_its_own() {
        let mut ring = Retention::default();
        send(&mut ring, &packet(c2s::POS, 1, &[0; 8]), 1);
        for number in 2..=RING_SLOTS as u16 {
            send(&mut ring, &packet(c2s::ACTION, number, &[0; 8]), number);
        }
        assert_eq!(ring.len(), RING_SLOTS);
        assert!(ring.compose(&packet(c2s::ACTION, 31, &[0; 8]), 31).is_err());
        assert_eq!(ring.len(), RING_SLOTS);
        let repeats = ring.compose(&[], 32).unwrap();
        assert_eq!(
            framing::walk_sub_packets(&repeats.payload).count(),
            RING_SLOTS
        );
        send(&mut ring, &packet(c2s::POS, 33, &[1; 8]), 33);
        assert_eq!(ring.len(), RING_SLOTS, "a replacement needs no new slot");
    }

    #[test]
    fn a_long_backlog_splits_oldest_first_and_numbers_the_datagram_by_its_last_packet() {
        let mut ring = Retention::default();
        let large = |number| packet(c2s::ACTION, number, &[number as u8; 496]);
        send(&mut ring, &large(1), 1);
        send(&mut ring, &large(2), 2);
        let (payload, number) = send(&mut ring, &large(3), 3);
        assert_eq!(payload, [large(1), large(2)].concat());
        assert_eq!(number, 2);
        assert_eq!(ring.len(), 3, "the packet left out stays queued");
        ring.server_datagram(1, number);
        assert_eq!(send(&mut ring, &[], 4), (large(3), 4));
    }

    #[test]
    fn trailing_zero_bytes_are_not_a_packet() {
        let mut ring = Retention::default();
        let mut padded = action(1);
        padded.extend([0; 4]);
        assert_eq!(send(&mut ring, &padded, 1).0, action(1));
        assert!(ring.compose(&[0x1A, 0x10, 0, 0], 2).is_err());
    }

    #[test]
    fn a_restarted_server_sequence_releases_packets_again() {
        let mut ring = Retention::default();
        let outgoing = ring.compose(&action(5), 5).unwrap();
        ring.commit(outgoing);
        ring.server_datagram(1000, 0);
        ring.server_datagram(3, 5);
        assert_eq!(ring.len(), 1);
        ring.restart_server_sequence();
        ring.server_datagram(3, 5);
        assert_eq!(ring.len(), 0);
    }
}
