//! Event cancellation enable lifecycle shared by all actor tasks of an event.
//!
//! Observable specification:
//! `docs/event-cancel-input-implement-0013-w43-20261212.json`, `enable_lifecycle`.
//! The desired value follows the enable and disable opcodes at once. The current
//! value, which window cancel and the idle late branch read, follows it only
//! after setup completes.

/// Flag bit that blocks the release packet from enabling cancellation.
pub const RELEASE_BLOCK_FLAG: u32 = 0x2000;

/// Desired and current cancellation enable, plus the readiness that links them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CancelEnable {
    desired: bool,
    current: bool,
    setup_ready: bool,
    bootstrap_ready: bool,
    end_clears: bool,
}

impl CancelEnable {
    /// The state of an event whose setup has completed with no opcode run yet.
    pub fn started() -> Self {
        let mut state = Self::default();
        state.begin_setup();
        state.complete_setup();
        state
    }

    /// Full event reset, such as a zone change: everything clears.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Event setup entry. Current stays clear until setup completes.
    pub fn begin_setup(&mut self) {
        self.current = false;
        self.setup_ready = false;
        self.bootstrap_ready = false;
        self.desired = true;
        self.end_clears = true;
    }

    /// Setup completion copies desired to current.
    pub fn complete_setup(&mut self) {
        self.current = self.desired;
        self.setup_ready = true;
        self.bootstrap_ready = true;
    }

    /// Opcode 0x2E.
    pub fn enable(&mut self) {
        self.desired = true;
        if self.setup_ready {
            self.current = true;
        }
    }

    /// Opcode 0x42.
    pub fn disable(&mut self) {
        self.desired = false;
        if self.setup_ready {
            self.current = false;
        }
    }

    /// Opcode 0x30: current enable survives the next event end.
    pub fn keep_after_end(&mut self) {
        self.end_clears = false;
    }

    /// Event end. Readiness always clears; current clears unless 0x30 ran.
    pub fn end(&mut self) {
        self.bootstrap_ready = false;
        if self.end_clears {
            self.current = false;
        }
    }

    /// An accepted player interaction request.
    pub fn request_interaction(&mut self) {
        self.current = false;
    }

    /// Incoming 0x52 case 0. Either flag word with [`RELEASE_BLOCK_FLAG`] blocks it.
    pub fn release(&mut self, event_flags: u32, secondary_flags: u32) {
        if (event_flags | secondary_flags) & RELEASE_BLOCK_FLAG == 0 {
            self.current = true;
        }
    }

    /// The value window cancel reads.
    pub fn current(&self) -> bool {
        self.current
    }

    /// The value the enable and disable opcodes write before setup completes.
    pub fn desired(&self) -> bool {
        self.desired
    }

    /// Whether event bootstrap has completed and no event end has cleared it.
    pub fn bootstrap_ready(&self) -> bool {
        self.bootstrap_ready
    }

    /// Whether the idle late branch may query cancel input.
    /// The caller also needs an active event and no open message.
    pub fn allows_late_query(&self) -> bool {
        self.current && self.bootstrap_ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn started_event_allows_cancel() {
        let state = CancelEnable::started();
        assert!(state.current() && state.desired());
        assert!(state.allows_late_query());
    }

    #[test]
    fn setup_holds_current_clear_until_completion() {
        let mut state = CancelEnable::default();
        state.begin_setup();
        assert!(state.desired());
        assert!(!state.current(), "setup entry clears current");
        assert!(!state.allows_late_query());
        state.complete_setup();
        assert!(state.current());
    }

    #[test]
    fn opcodes_before_readiness_change_only_desired() {
        let mut state = CancelEnable::default();
        state.begin_setup();
        state.disable();
        assert!(!state.desired() && !state.current());
        state.complete_setup();
        assert!(
            !state.current(),
            "completion copies the disabled desired value"
        );

        let mut state = CancelEnable::default();
        state.begin_setup();
        state.disable();
        state.enable();
        state.complete_setup();
        assert!(state.current());
    }

    #[test]
    fn opcodes_after_readiness_change_current() {
        let mut state = CancelEnable::started();
        state.disable();
        assert!(!state.current() && !state.allows_late_query());
        state.enable();
        assert!(state.current() && state.allows_late_query());
    }

    #[test]
    fn end_clears_current_unless_kept() {
        let mut state = CancelEnable::started();
        state.end();
        assert!(!state.current());
        assert!(!state.allows_late_query());

        let mut state = CancelEnable::started();
        state.keep_after_end();
        state.end();
        assert!(state.current(), "0x30 keeps current after the end");
        assert!(!state.allows_late_query(), "readiness still clears");
    }

    #[test]
    fn next_setup_restores_end_clearing() {
        let mut state = CancelEnable::started();
        state.keep_after_end();
        state.begin_setup();
        state.complete_setup();
        state.end();
        assert!(!state.current());
    }

    #[test]
    fn reset_and_interaction_clear_current() {
        let mut state = CancelEnable::started();
        state.reset();
        assert_eq!(state, CancelEnable::default());

        let mut state = CancelEnable::started();
        state.request_interaction();
        assert!(!state.current());
        assert!(state.desired(), "the request leaves desired unchanged");
    }

    #[test]
    fn release_needs_both_flag_words_clear() {
        for (event_flags, secondary_flags, enables) in [
            (0, 0, true),
            (0x0001, 0x0040, true),
            (RELEASE_BLOCK_FLAG, 0, false),
            (0, RELEASE_BLOCK_FLAG, false),
            (RELEASE_BLOCK_FLAG | 1, RELEASE_BLOCK_FLAG, false),
        ] {
            let mut state = CancelEnable::default();
            state.release(event_flags, secondary_flags);
            assert_eq!(
                state.current(),
                enables,
                "{event_flags:#x} {secondary_flags:#x}"
            );
        }
    }

    #[test]
    fn late_query_needs_current_and_readiness() {
        for (current, ready, allowed) in [
            (false, false, false),
            (true, false, false),
            (false, true, false),
            (true, true, true),
        ] {
            let state = CancelEnable {
                current,
                bootstrap_ready: ready,
                ..CancelEnable::default()
            };
            assert_eq!(state.allows_late_query(), allowed);
        }
    }
}
