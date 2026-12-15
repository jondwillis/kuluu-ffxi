//! Server event cancellation: incoming 0x52 case 2 and its post-actor condition.
//!
//! Observable specification: `docs/event-external-provider-observations.json`,
//! `packet_control`. Receipt only admits and stores the request. The event driver
//! evaluates it after the actor pass and starts the reset there.

/// The 0x52 control case that asks the client to cancel its event.
pub const SERVER_CANCEL_CASE: u8 = 2;

/// One 0x52 control word: the low byte selects the case, and the remaining
/// unsigned 24 bits are the event key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventControl {
    pub case: u8,
    pub key: u32,
}

impl EventControl {
    pub fn from_word(word: u32) -> Self {
        Self {
            case: word as u8,
            key: word >> 8,
        }
    }
}

/// What the post-actor check decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerCancelOutcome {
    /// No request is waiting, or it waits for bootstrap readiness.
    None,
    /// The request was dropped without cancelling: no active event, or a key mismatch.
    Dropped,
    /// Cancel the event: request completion, mark it cancelled and start reset.
    Cancel,
}

/// The pending-condition selector and the key that 0x52 case 2 stores.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ServerCancel {
    pending: Option<u32>,
}

impl ServerCancel {
    /// Incoming 0x52 case 2. It needs an active event and an incoming key equal
    /// to the zero-extended current key. The full 24-bit key is compared, so
    /// 65543 does not match key 7. A rejected request keeps the prior state.
    pub fn receive(&mut self, active: bool, current_key: u16, incoming_key: u32) -> bool {
        if !active || incoming_key != u32::from(current_key) {
            return false;
        }
        self.pending = Some(incoming_key);
        true
    }

    /// The post-actor check. An inactive event drops the request. Without
    /// bootstrap readiness the request waits. With readiness a matching key
    /// cancels and a mismatched key drops the request.
    pub fn evaluate(&mut self, active: bool, ready: bool, current_key: u16) -> ServerCancelOutcome {
        let Some(key) = self.pending else {
            return ServerCancelOutcome::None;
        };
        if active && !ready {
            return ServerCancelOutcome::None;
        }
        self.pending = None;
        if active && key == u32::from(current_key) {
            ServerCancelOutcome::Cancel
        } else {
            ServerCancelOutcome::Dropped
        }
    }

    /// The late input branch cancelled the event, which also consumes this request.
    pub fn clear(&mut self) {
        self.pending = None;
    }

    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_word_keeps_the_full_shifted_key() {
        let control = EventControl::from_word((65543 << 8) | 2);
        assert_eq!(control.case, SERVER_CANCEL_CASE);
        assert_eq!(control.key, 65543);
        let control = EventControl::from_word(u32::MAX);
        assert_eq!((control.case, control.key), (0xFF, 0x00FF_FFFF));
    }

    #[test]
    fn receipt_needs_an_active_event_and_the_full_key() {
        for (active, current, incoming, admitted) in [
            (true, 7, 7, true),
            (false, 7, 7, false),
            (true, 7, 65543, false),
            (true, 65535, 65535, true),
            (true, 65535, 16_777_215, false),
            (true, 0, 0, true),
            (true, 7, 0, false),
        ] {
            let mut cancel = ServerCancel::default();
            assert_eq!(cancel.receive(active, current, incoming), admitted);
            assert_eq!(cancel.is_pending(), admitted);
        }
    }

    #[test]
    fn rejected_receipt_keeps_the_prior_request() {
        let mut cancel = ServerCancel::default();
        assert!(cancel.receive(true, 7, 7));
        assert!(!cancel.receive(true, 7, 8));
        assert!(!cancel.receive(false, 7, 7));
        assert_eq!(cancel.evaluate(true, true, 7), ServerCancelOutcome::Cancel);
    }

    #[test]
    fn post_actor_check_waits_for_readiness_and_consumes_once() {
        let mut cancel = ServerCancel::default();
        cancel.receive(true, 7, 7);
        assert_eq!(cancel.evaluate(true, false, 7), ServerCancelOutcome::None);
        assert!(cancel.is_pending());
        assert_eq!(cancel.evaluate(true, true, 7), ServerCancelOutcome::Cancel);
        assert_eq!(cancel.evaluate(true, true, 7), ServerCancelOutcome::None);
    }

    #[test]
    fn post_actor_check_drops_on_inactive_event_or_changed_key() {
        let mut cancel = ServerCancel::default();
        cancel.receive(true, 7, 7);
        assert_eq!(
            cancel.evaluate(false, false, 7),
            ServerCancelOutcome::Dropped
        );
        assert!(!cancel.is_pending());
        cancel.receive(true, 7, 7);
        assert_eq!(cancel.evaluate(true, true, 8), ServerCancelOutcome::Dropped);
        assert!(!cancel.is_pending());
    }
}
