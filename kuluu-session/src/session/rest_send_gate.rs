//! The send interval of the c2s requests that a player can repeat.
//!
//! The reference refuses a packet id that it accepted 1000 ms ago or less. The rule is by time
//! only and covers every sender: the keys, the typed commands and the movement stand-up
//! (docs/play-clip-sequences-reference-implement-084c-w345-20261225.json). What the player sees
//! of a refusal differs by id, as does which ids Kuluu leaves out
//! (docs/charts/packet-request-bytes.md, Send interval).

use ffxi_proto::decode::animation;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const SEND_INTERVAL: Duration = Duration::from_secs(1);

/// Whether a request may leave at `now` when the last one of its packet id left at `last`.
pub fn interval_passed(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|at| now.saturating_duration_since(at) > SEND_INTERVAL)
}

#[derive(Debug, Default)]
pub(super) struct RestSendGate {
    accepted: HashMap<u16, Instant>,
}

impl RestSendGate {
    /// Whether a packet of `packet_id` may leave at `now`. A yes restarts that id's interval.
    pub(super) fn admit(&mut self, packet_id: u16, now: Instant) -> bool {
        let admitted = interval_passed(self.accepted.get(&packet_id).copied(), now);
        if admitted {
            self.accepted.insert(packet_id, now);
        }
        admitted
    }
}

/// Whether the player sees that a request of `packet_id` was refused: a command error or the
/// error sound. The reference loses the other requests without a sign.
///
/// c2s 0x0C4 is absent, because only its naming form shows a refusal.
pub(super) fn refusal_is_shown(packet_id: u16) -> bool {
    use ffxi_proto::map::c2s;
    matches!(
        packet_id,
        c2s::MOTION | c2s::POLL_VOTE | c2s::LOCK_STYLE | c2s::TRACKING_START
    )
}

/// Whether c2s 0x0E7 of this kind waits for the interval.
///
/// Kuluu's `/exit` and its closing window send Shutdown On and then disconnect, so a refusal
/// would leave the character in the world. The reference has no such pair.
pub(super) fn logout_waits(kind: crate::state::ReqLogoutKind) -> bool {
    kind != crate::state::ReqLogoutKind::ShutdownOn
}

/// An own animation byte the reference's `/heal` accepts beside standing and resting. Its
/// server name is unknown.
const UNNAMED_CAMP_STATUS: u8 = 7;

/// Whether the reference builds c2s 0x0E8 while the own animation byte is `status`, for every
/// `/heal` mode. Otherwise its handler returns without a packet or a line
/// (docs/zone-in-event-and-rest-status-gate-static-implement-d433-w85-20261225.json).
pub(crate) fn camp_admitted_at(status: u8) -> bool {
    matches!(
        status,
        animation::NONE | UNNAMED_CAMP_STATUS | animation::HEALING
    )
}

/// The same test for `/sit` and c2s 0x0EA.
pub(crate) fn sit_admitted_at(status: u8) -> bool {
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
    fn a_repeated_request_waits_for_a_second_on_every_gated_id() {
        use ffxi_proto::map::c2s;
        let start = Instant::now();
        let mut gate = RestSendGate::default();
        for id in [
            c2s::ITEM_DUMP,
            c2s::LOCK_STYLE,
            c2s::MOTION,
            c2s::POLL_PROPOSE,
            c2s::POLL_VOTE,
            c2s::LINKSHELL_ITEM,
            c2s::REQ_LOGOUT,
            c2s::TRACKING_LIST,
            c2s::TRACKING_START,
            c2s::TRACKING_END,
            c2s::EMOTE_LIST,
        ] {
            assert!(gate.admit(id, start), "{id:#05x}");
            assert!(!gate.admit(id, start + Duration::from_millis(900)));
            assert!(gate.admit(id, start + Duration::from_millis(1001)));
        }
    }

    #[test]
    fn a_refusal_shows_only_where_the_reference_caller_reports_it() {
        use ffxi_proto::map::c2s;
        let shown: Vec<u16> = (0..0x200).filter(|&id| refusal_is_shown(id)).collect();
        assert_eq!(
            shown,
            [
                c2s::LOCK_STYLE,
                c2s::MOTION,
                c2s::POLL_VOTE,
                c2s::TRACKING_START
            ]
        );
    }

    #[test]
    fn a_shutdown_on_request_always_leaves() {
        use crate::state::ReqLogoutKind;
        assert!(!logout_waits(ReqLogoutKind::ShutdownOn));
        assert!(logout_waits(ReqLogoutKind::ShutdownToggle));
        assert!(logout_waits(ReqLogoutKind::LogoutToggle));
    }

    #[test]
    fn each_packet_id_has_its_own_interval() {
        let start = Instant::now();
        let mut gate = RestSendGate::default();
        assert!(gate.admit(codec::CAMP, start));
        assert!(gate.admit(codec::SIT, start));
    }
}
