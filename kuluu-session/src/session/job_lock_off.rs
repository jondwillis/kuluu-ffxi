//! The c2s 0x053 that takes the style lock off when the player changes a job.
//!
//! The reference sends it as the job is chosen, whether or not the lock is on. It passes the wait
//! of a typed lock change and starts none. The send interval of [`RestSendGate`] can still refuse
//! it. The request then stays due, and an open job menu sends it
//! (docs/charts/packet-request-bytes.md, Style lock off at a job change).

use super::rest_send_gate::RestSendGate;
use ffxi_proto::map::c2s::LOCK_STYLE;
use std::time::Instant;

#[derive(Debug, Default)]
pub(super) struct JobLockOff {
    due: bool,
}

impl JobLockOff {
    /// A job was chosen. Whether the request leaves now.
    pub(super) fn job_chosen(&mut self, now: Instant, gate: &mut RestSendGate) -> bool {
        let admitted = gate.admit(LOCK_STYLE, now);
        self.due |= !admitted;
        admitted
    }

    /// Whether a request that was refused leaves now. The caller asks while a job menu is open.
    pub(super) fn take_due(&mut self, now: Instant, gate: &mut RestSendGate) -> bool {
        let sent = self.due && gate.admit(LOCK_STYLE, now);
        self.due &= !sent;
        sent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_job_change_sends_at_once_and_a_refused_one_later() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let (mut off, mut gate) = (JobLockOff::default(), RestSendGate::default());
        assert!(off.job_chosen(start, &mut gate));
        assert!(!off.take_due(after(1500), &mut gate), "nothing is due");

        assert!(off.job_chosen(after(2000), &mut gate));
        assert!(!off.job_chosen(after(2500), &mut gate));
        assert!(!off.take_due(after(2900), &mut gate));
        assert!(off.take_due(after(3001), &mut gate));
        assert!(!off.take_due(after(9000), &mut gate), "sent once");
    }

    #[test]
    fn the_request_is_the_lock_off_of_the_typed_command() {
        let packet = crate::session::codec::build_subpacket_style_lock(
            0x0102,
            ffxi_proto::map::style_lock::OFF,
            false,
            &[],
        );
        assert_eq!(packet.len(), 0x88);
        assert_eq!(packet[..4], [0x53, 0x44, 0x02, 0x01]);
        assert!(packet[4..].iter().all(|&byte| byte == 0));
    }
}
