//! The job that the player chose last at a Moogle.
//!
//! The reference compares a choice with the last one of the same stay in the zone and refuses an
//! equal pair, even when the server did not make the change
//! (docs/charts/packet-request-bytes.md, Job change request).

/// The last main and support job sent in c2s 0x100. The job that the player leaves alone is 0.
#[derive(Debug, Default)]
pub(super) struct LastJobChoice([u8; 2]);

impl LastJobChoice {
    /// Whether the choice may be sent. A yes makes it the last one.
    pub(super) fn admit(&mut self, main_job: Option<u8>, sub_job: Option<u8>) -> bool {
        let choice = [main_job, sub_job].map(Option::unwrap_or_default);
        let admitted = choice != self.0;
        self.0 = choice;
        admitted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_equal_to_the_last_one_is_refused() {
        let mut last = LastJobChoice::default();
        assert!(last.admit(Some(4), None));
        assert!(!last.admit(Some(4), None));
        assert!(
            last.admit(None, Some(4)),
            "the same job as the support job is another choice"
        );
        assert!(last.admit(Some(4), None));
        assert!(!last.admit(Some(4), None));
    }
}
