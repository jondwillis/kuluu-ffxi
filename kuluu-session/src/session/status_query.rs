//! The c2s 0x061 of the status pane, which the Status and the Equipment window show.
//!
//! The pane asks once after it opens. The client refuses a second 0x061 within the send interval
//! of [`RestSendGate`], and the pane then tries again after 21 updates at 30 a second. The
//! Equipment window sends its own 0x061 as it opens, so its pane asks about 1.4 s later
//! (docs/charts/packet-request-bytes.md). The reference stops after 12 refusals, which the send
//! interval never reaches.

use super::codec::build_subpacket_header;
use super::rest_send_gate::RestSendGate;
use std::time::{Duration, Instant};

const RETRY: Duration = Duration::from_millis(700);

#[derive(Debug, Default)]
pub(super) struct StatusQuery {
    next_try: Option<Instant>,
}

impl StatusQuery {
    /// The pane opened: it asks at `now`.
    pub(super) fn arm(&mut self, now: Instant) {
        self.next_try = Some(now);
    }

    /// Whether the request leaves at `now`. A refused one waits for the next try.
    pub(super) fn take_due(&mut self, now: Instant, gate: &mut RestSendGate) -> bool {
        if self.next_try.is_none_or(|at| now < at) {
            return false;
        }
        let sent = gate.admit(ffxi_proto::map::c2s::CLISTATUS, now);
        self.next_try = (!sent).then(|| now + RETRY);
        sent
    }
}

// c2s 0x061 GP_CLI_COMMAND_CLISTATUS: unknown00 u8 @4 (validated 0..=1), padded
// to a word. The server answers with SendLocalPlayerPackets — GROUP_ATTR for
// self, CLISTATUS, ... (vendor/server/src/map/packets/c2s/0x061_clistatus.cpp).
// Wire size is header(4) + body(4) = 8 bytes per the C++ struct
// (0x061_clistatus.h: unknown00 u8, padding00 u8, padding01 u16), so
// size_words must be 2 — declaring 1 makes LSB reject the packet at
// validation before dispatch.
pub(crate) fn build_subpacket_clistatus(sync: u16) -> Vec<u8> {
    build_subpacket_clistatus_for(sync, 0)
}

/// The first body byte of the 0x061 that the Equipment window sends as it opens. Every other
/// sender writes 0 (docs/charts/packet-request-bytes.md).
pub(crate) const CLISTATUS_EQUIPMENT_OPENED: u8 = 1;

pub(crate) fn build_subpacket_clistatus_for(sync: u16, reason: u8) -> Vec<u8> {
    let mut buf = vec![0u8; 8];
    buf[4] = reason;
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::CLISTATUS,
        2,
        sync,
    ));
    buf
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_proto::map::c2s::CLISTATUS;

    #[test]
    fn the_equipment_window_flags_its_own_status_request() {
        assert_eq!(
            build_subpacket_clistatus(0)[..],
            [0x61, 4, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            build_subpacket_clistatus_for(0, CLISTATUS_EQUIPMENT_OPENED)[..],
            [0x61, 4, 0, 0, 1, 0, 0, 0]
        );
    }

    #[test]
    fn a_pane_asks_once() {
        let start = Instant::now();
        let (mut query, mut gate) = (StatusQuery::default(), RestSendGate::default());
        assert!(!query.take_due(start, &mut gate));
        query.arm(start);
        assert!(query.take_due(start, &mut gate));
        assert!(!query.take_due(start + Duration::from_secs(9), &mut gate));
    }

    #[test]
    fn the_equipment_pane_asks_after_the_send_interval_of_the_window() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let (mut query, mut gate) = (StatusQuery::default(), RestSendGate::default());
        assert!(gate.admit(CLISTATUS, start));
        query.arm(start);
        assert!(!query.take_due(start, &mut gate));
        assert!(!query.take_due(after(700), &mut gate), "still too soon");
        assert!(!query.take_due(after(1100), &mut gate), "between the tries");
        assert!(query.take_due(after(1400), &mut gate));
    }
}
