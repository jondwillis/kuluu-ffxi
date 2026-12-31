//! The menus that send a refused style lock release again after a job change
//! (docs/charts/packet-request-bytes.md, Style lock off at a job change).

use super::{LocalMenuSession, MogHouseMenuLevel};

impl LocalMenuSession {
    /// A menu is open that sends a refused style lock release again: the job chooser, or any
    /// level over the menu of a Nomad Moogle.
    pub(crate) fn sends_lock_off(&self) -> bool {
        self.active()
            && self.levels.iter().any(|menu| match menu.level {
                Some(MogHouseMenuLevel::JobType) => true,
                Some(MogHouseMenuLevel::Root) => self.nomad,
                _ => false,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{job_info, open_chooser, pick};
    use super::super::MAIN_JOB_ROW;
    use super::*;

    #[test]
    fn a_refused_lock_off_waits_for_the_chooser_or_a_nomad_menu() {
        for (nomad, at_root) in [(false, false), (true, true)] {
            let mut s = LocalMenuSession::new();
            s.set_nomad(nomad);
            assert!(!s.sends_lock_off());
            s.open_mog_menu(Some(job_info()));
            assert_eq!(s.sends_lock_off(), at_root);
            let f = open_chooser(&mut s, job_info());
            assert!(s.sends_lock_off());
            pick(&mut s, &f, MAIN_JOB_ROW);
            assert!(s.sends_lock_off(), "the grid is over the chooser");
        }
    }
}
