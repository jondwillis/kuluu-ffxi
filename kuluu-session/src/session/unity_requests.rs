//! c2s 0x116 and 0x117: the requests for new Unity rankings and Records of
//! Eminence totals (docs/charts/packet-requests-not-sent.md#unity-and-records).
//!
//! Opening a window sends a request only for values that arrived since the last
//! request, so an unanswered request is not repeated.

use super::codec::build_subpacket_header;
use super::rest_send_gate::RestSendGate;
use ffxi_proto::map::c2s;
use std::time::Instant;

/// Byte of an s2c 0x063 type 7 body that names the period: 0 is the previous one.
const PERIOD_OFFSET: usize = 4;
/// Byte of the same body that numbers the block.
const BLOCK_OFFSET: usize = 5;
/// The last block of one period.
const LAST_BLOCK: u8 = 0x1F;
/// The ranking request kind of the previous period, and of the current one.
const PREVIOUS: usize = 0;
const CURRENT: usize = 1;

#[derive(Debug, Default)]
pub(crate) struct UnityRequests {
    /// Whether the rankings of each period arrived since they were last asked for.
    rankings: [bool; 2],
    /// The same for the Records of Eminence totals of s2c 0x110.
    records: bool,
    gate: RestSendGate,
}

impl UnityRequests {
    /// Takes an s2c 0x063 body.
    pub(crate) fn observe_misc(&mut self, data: &[u8]) {
        let is_ranking = data
            .get(..2)
            .is_some_and(|kind| kind == ffxi_proto::unity_info::MISC_TYPE_RANKING.to_le_bytes());
        if is_ranking && data.get(BLOCK_OFFSET) == Some(&LAST_BLOCK) {
            let current = data[PERIOD_OFFSET] != 0;
            self.rankings[usize::from(current)] = true;
        }
    }

    /// An s2c 0x110 arrived.
    pub(crate) fn observe_records(&mut self) {
        self.records = true;
    }

    /// The c2s 0x116 kinds to send as the Unity menu opens, in order. The send
    /// interval holds back kind 0 only, which then stays due.
    pub(crate) fn take_rankings(&mut self, now: Instant) -> Vec<u32> {
        let mut kinds = Vec::new();
        if self.rankings[PREVIOUS] && self.gate.admit(c2s::UNITY_RANKING_REQUEST, now) {
            self.rankings[PREVIOUS] = false;
            kinds.push(PREVIOUS as u32);
        }
        if std::mem::take(&mut self.rankings[CURRENT]) {
            kinds.push(CURRENT as u32);
        }
        kinds
    }

    /// Whether to send c2s 0x117 as the Quests window opens.
    pub(crate) fn take_records(&mut self, now: Instant) -> bool {
        let due = self.records && self.gate.admit(c2s::ROE_TOTALS_REQUEST, now);
        self.records &= !due;
        due
    }
}

/// c2s 0x116 or 0x117, 8 bytes: the kind at 4.
pub(crate) fn build_subpacket_unity_request(id: u16, sync: u16, kind: u32) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[0..4].copy_from_slice(&build_subpacket_header(id, 2, sync));
    buf[4..8].copy_from_slice(&kind.to_le_bytes());
    buf
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn block(period: u8, index: u8) -> [u8; 0x40] {
        let mut data = [0u8; 0x40];
        data[0] = 7;
        data[PERIOD_OFFSET] = period;
        data[BLOCK_OFFSET] = index;
        data
    }

    #[test]
    fn the_requests_carry_their_kind() {
        assert_eq!(
            build_subpacket_unity_request(c2s::UNITY_RANKING_REQUEST, 0x0210, 1),
            [0x16, 0x05, 0x10, 2, 1, 0, 0, 0]
        );
        assert_eq!(
            build_subpacket_unity_request(c2s::ROE_TOTALS_REQUEST, 0x0210, 0),
            [0x17, 0x05, 0x10, 2, 0, 0, 0, 0]
        );
    }

    #[test]
    fn a_period_is_due_once_after_its_last_block() {
        let now = Instant::now();
        let mut requests = UnityRequests::default();
        assert!(requests.take_rankings(now).is_empty());
        requests.observe_misc(&block(0, 2));
        assert!(requests.take_rankings(now).is_empty());
        requests.observe_misc(&block(0, LAST_BLOCK));
        requests.observe_misc(&block(1, LAST_BLOCK));
        assert_eq!(requests.take_rankings(now), [0, 1]);
        assert!(requests
            .take_rankings(now + Duration::from_secs(5))
            .is_empty());
    }

    #[test]
    fn the_interval_holds_back_the_previous_period_only() {
        let now = Instant::now();
        let mut requests = UnityRequests::default();
        let arrive = |requests: &mut UnityRequests| {
            requests.observe_misc(&block(0, LAST_BLOCK));
            requests.observe_misc(&block(1, LAST_BLOCK));
        };
        arrive(&mut requests);
        assert_eq!(requests.take_rankings(now), [0, 1]);
        arrive(&mut requests);
        assert_eq!(
            requests.take_rankings(now + Duration::from_millis(500)),
            [1]
        );
        assert_eq!(requests.take_rankings(now + Duration::from_secs(2)), [0]);
    }

    #[test]
    fn other_misc_types_and_short_bodies_mark_nothing() {
        let mut other = block(1, LAST_BLOCK);
        other[0] = 6;
        let mut requests = UnityRequests::default();
        requests.observe_misc(&other);
        requests.observe_misc(&[7, 0]);
        assert!(requests.take_rankings(Instant::now()).is_empty());
    }

    #[test]
    fn the_records_request_leaves_once_for_each_arrival() {
        let now = Instant::now();
        let mut requests = UnityRequests::default();
        assert!(!requests.take_records(now));
        requests.observe_records();
        assert!(requests.take_records(now));
        assert!(!requests.take_records(now + Duration::from_secs(2)));
        requests.observe_records();
        assert!(!requests.take_records(now + Duration::from_millis(500)));
        assert!(requests.take_records(now + Duration::from_secs(2)));
    }
}
