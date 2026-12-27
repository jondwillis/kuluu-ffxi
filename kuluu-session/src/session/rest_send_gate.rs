//! The send interval of the rest, sit, jump and Blue Magic set requests, c2s 0x0E8, 0x0EA,
//! 0x11D and 0x102.
//!
//! The reference refuses a packet id that it accepted 1000 ms ago or less. The rule is by time
//! only and covers every sender: the keys, the typed commands and the movement stand-up
//! (docs/play-clip-sequences-reference-implement-084c-w345-20261225.json).

use ffxi_proto::decode::animation;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const SEND_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub(super) struct RestSendGate {
    accepted: HashMap<u16, Instant>,
}

impl RestSendGate {
    /// Whether a packet of `packet_id` may leave at `now`. A yes restarts that id's interval.
    pub(super) fn admit(&mut self, packet_id: u16, now: Instant) -> bool {
        let admitted = self
            .accepted
            .get(&packet_id)
            .is_none_or(|&at| now.saturating_duration_since(at) > SEND_INTERVAL);
        if admitted {
            self.accepted.insert(packet_id, now);
        }
        admitted
    }
}

/// An own animation byte the reference's `/heal` accepts beside standing and resting. Its
/// server name is unknown.
const UNNAMED_CAMP_STATUS: u8 = 7;

/// Whether the reference builds c2s 0x0E8 while the own animation byte is `status`, for every
/// `/heal` mode. Otherwise its handler returns without a packet or a line
/// (docs/zone-in-event-and-rest-status-gate-static-implement-d433-w85-20261225.json).
pub(super) fn camp_admitted_at(status: u8) -> bool {
    matches!(
        status,
        animation::NONE | UNNAMED_CAMP_STATUS | animation::HEALING
    )
}

/// The same test for `/sit` and c2s 0x0EA.
pub(super) fn sit_admitted_at(status: u8) -> bool {
    matches!(status, animation::NONE | animation::SIT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::codec;
    use std::time::{Duration, Instant};

    /// The reference sent one packet for gaps of 0.9 s or less and two for 1.1 s or more
    /// (docs/play-clip-sequences-reference-implement-084c-w345-20261225.json).
    #[test]
    fn a_packet_id_is_refused_for_one_second_after_it_was_accepted() {
        let start = Instant::now();
        for (gap_ms, admitted) in [
            (0, false),
            (300, false),
            (700, false),
            (1000, false),
            (1001, true),
            (1500, true),
        ] {
            let mut gate = RestSendGate::default();
            assert!(gate.admit(codec::CAMP, start));
            assert_eq!(
                gate.admit(codec::CAMP, start + Duration::from_millis(gap_ms)),
                admitted,
                "gap {gap_ms} ms"
            );
        }
    }

    #[test]
    fn a_refused_send_does_not_restart_the_interval() {
        let start = Instant::now();
        let mut gate = RestSendGate::default();
        assert!(gate.admit(codec::SIT, start));
        assert!(!gate.admit(codec::SIT, start + Duration::from_millis(800)));
        assert!(gate.admit(codec::SIT, start + Duration::from_millis(1100)));
    }

    #[test]
    fn rest_requests_pass_only_from_their_own_statuses() {
        let admitted =
            |gate: fn(u8) -> bool| (0..=u8::MAX).filter(|&s| gate(s)).collect::<Vec<_>>();
        assert_eq!(admitted(camp_admitted_at), [0, 7, animation::HEALING]);
        assert_eq!(admitted(sit_admitted_at), [0, animation::SIT]);
    }

    #[test]
    fn each_packet_id_has_its_own_interval() {
        let start = Instant::now();
        let mut gate = RestSendGate::default();
        assert!(gate.admit(codec::CAMP, start));
        assert!(gate.admit(codec::SIT, start));
    }
}
