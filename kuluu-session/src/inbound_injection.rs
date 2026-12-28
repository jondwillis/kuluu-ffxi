//! Test-only injection of server-to-client map subpackets.
//!
//! Verification trials use this to feed one client a controlled packet without
//! a server write. It mirrors the reference addon host's
//! `xi.packets.inject(false, bytes)` route, so both clients can receive the
//! same stimulus. The capability is off unless `KULUU_INBOUND_INJECTION=1` is
//! set when the session starts, and it is not part of any reference behavior.
//!
//! Queued subpackets are spliced in front of the subpackets of the next real
//! datagram, after that datagram passes the freshness check. Each takes that
//! datagram's number, so it is not skipped as one already taken. The datagram
//! header, acknowledgement sequence and network-health accounting stay those
//! of the real datagram, so injection never changes the transport state.

use std::collections::VecDeque;

use ffxi_proto::framing;

/// Environment switch read once per map session.
pub const ENV: &str = "KULUU_INBOUND_INJECTION";

/// Upper bound for one request. A single FFXI subpacket holds at most 508
/// bytes; a request may hold several, but trials need only a few.
const MAX_REQUEST_BYTES: usize = 1024;

/// Bound on queued requests, so a disconnected server cannot grow the queue.
const MAX_QUEUED: usize = 32;

#[derive(Debug, Default)]
pub struct InboundInjection {
    enabled: bool,
    queue: VecDeque<Vec<u8>>,
}

impl InboundInjection {
    pub fn from_env() -> Self {
        Self::new(std::env::var_os(ENV).is_some_and(|value| value == "1"))
    }

    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            queue: VecDeque::new(),
        }
    }

    /// Queue hex-encoded subpackets, header included, for the next datagram.
    ///
    /// # Errors
    ///
    /// Returns a message when injection is disabled, the hex is invalid, the
    /// request is empty or too large, the queue is full, or the bytes are not a
    /// whole number of well-formed subpackets.
    pub fn queue_hex(&mut self, hex_bytes: &str) -> Result<Vec<u16>, String> {
        if !self.enabled {
            return Err(format!("inbound injection is disabled; set {ENV}=1"));
        }
        if self.queue.len() >= MAX_QUEUED {
            return Err("inbound injection queue is full".into());
        }
        let bytes = hex::decode(hex_bytes.trim()).map_err(|e| format!("invalid hex: {e}"))?;
        if bytes.is_empty() || bytes.len() > MAX_REQUEST_BYTES {
            return Err(format!(
                "request must hold 1..={MAX_REQUEST_BYTES} bytes, got {}",
                bytes.len()
            ));
        }
        let opcodes = framing::walk_sub_packets(&bytes)
            .map(|sub| sub.map(|sub| sub.opcode))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("malformed subpacket: {e}"))?;
        self.queue.push_back(bytes);
        Ok(opcodes)
    }

    /// Return `datagram` with every queued subpacket placed in front of its own.
    ///
    /// `datagram` is a decoded datagram: the FFXI header followed by the
    /// subpacket payload. A datagram shorter than the header is returned as is.
    pub fn splice_into(&mut self, datagram: Vec<u8>) -> Vec<u8> {
        if self.queue.is_empty() || datagram.len() < framing::FFXI_HEADER_SIZE {
            return datagram;
        }
        let injected: usize = self.queue.iter().map(Vec::len).sum();
        let mut out = Vec::with_capacity(datagram.len() + injected);
        out.extend_from_slice(&datagram[..framing::FFXI_HEADER_SIZE]);
        let number = [datagram[0], datagram[1]];
        for mut packet in self.queue.drain(..) {
            number_sub_packets(&mut packet, number);
            tracing::info!(
                target: "inbound_injection",
                bytes = %hex::encode(&packet),
                "injected inbound subpackets"
            );
            out.extend_from_slice(&packet);
        }
        out.extend_from_slice(&datagram[framing::FFXI_HEADER_SIZE..]);
        out
    }
}

/// Writes `number` into each sub-packet of `packets`, which [`InboundInjection::queue_hex`]
/// has checked to be whole sub-packets.
pub(crate) fn number_sub_packets(packets: &mut [u8], number: [u8; 2]) {
    let mut at = 0;
    while at + framing::SUBPACKET_HEADER_SIZE <= packets.len() {
        let size =
            framing::subpacket_size_bytes(u16::from_le_bytes([packets[at], packets[at + 1]]));
        if size == 0 {
            break;
        }
        packets[at + 2..at + 4].copy_from_slice(&number);
        at += size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subpacket(opcode: u16, body_len: usize, fill: u8) -> Vec<u8> {
        let size = framing::SUBPACKET_HEADER_SIZE + body_len;
        assert_eq!(size % 4, 0);
        let word = framing::subpacket_header_word(opcode, framing::subpacket_size_words(size));
        let mut out = word.to_le_bytes().to_vec();
        out.extend_from_slice(&[HEADER_FILL, HEADER_FILL]);
        out.resize(size, fill);
        out
    }

    const HEADER_FILL: u8 = 0xAA;

    fn datagram(subpackets: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![HEADER_FILL; framing::FFXI_HEADER_SIZE];
        for sub in subpackets {
            out.extend_from_slice(sub);
        }
        out
    }

    #[test]
    fn disabled_injection_rejects_every_request() {
        let mut injection = InboundInjection::new(false);
        let packet = hex::encode(subpacket(0x00E, 68, 1));
        assert!(injection.queue_hex(&packet).is_err());
        let real = datagram(&[subpacket(0x037, 8, 2)]);
        assert_eq!(injection.splice_into(real.clone()), real);
    }

    #[test]
    fn queued_subpackets_precede_the_real_ones_and_keep_the_header() {
        let mut injection = InboundInjection::new(true);
        let first = subpacket(0x00E, 84, 1);
        let second = subpacket(0x00E, 68, 3);
        assert_eq!(injection.queue_hex(&hex::encode(&first)), Ok(vec![0x00E]));
        assert_eq!(injection.queue_hex(&hex::encode(&second)), Ok(vec![0x00E]));
        let real = subpacket(0x037, 8, 2);
        let spliced = injection.splice_into(datagram(std::slice::from_ref(&real)));
        assert_eq!(spliced, datagram(&[first, second, real.clone()]));
        let next = datagram(&[real]);
        assert_eq!(injection.splice_into(next.clone()), next);
    }

    #[test]
    fn an_injected_subpacket_takes_the_number_of_its_datagram() {
        let mut injection = InboundInjection::new(true);
        let mut queued = subpacket(0x00E, 8, 1);
        queued[2..4].copy_from_slice(&[0, 0]);
        assert_eq!(
            injection.queue_hex(&hex::encode(queued.repeat(2))),
            Ok(vec![0x00E, 0x00E])
        );
        let spliced = injection.splice_into(datagram(&[]));
        let numbered = subpacket(0x00E, 8, 1);
        assert_eq!(spliced, datagram(&[numbered.clone(), numbered]));
    }

    #[test]
    fn malformed_requests_are_rejected_without_queueing() {
        let mut injection = InboundInjection::new(true);
        let whole = subpacket(0x00E, 68, 1);
        for bad in [
            String::new(),
            "zz".to_owned(),
            hex::encode(&whole[..whole.len() - 4]),
            hex::encode([0u8; 4]),
            hex::encode(vec![0u8; MAX_REQUEST_BYTES + 4]),
        ] {
            assert!(injection.queue_hex(&bad).is_err(), "{bad:?}");
        }
        let real = datagram(&[subpacket(0x037, 8, 2)]);
        assert_eq!(injection.splice_into(real.clone()), real);
    }

    #[test]
    fn queue_is_bounded() {
        let mut injection = InboundInjection::new(true);
        let packet = hex::encode(subpacket(0x00E, 68, 1));
        for _ in 0..MAX_QUEUED {
            injection.queue_hex(&packet).unwrap();
        }
        assert!(injection.queue_hex(&packet).is_err());
    }
}
