//! The menus that send a refused style lock release again after a job change
//! (docs/charts/packet-request-bytes.md, Style lock off at a job change).

use super::{LocalMenuSession, MogHouseMenuLevel};

impl LocalMenuSession {
    /// A menu is open that sends a refused style lock release again: the Mog House menu or the
    /// menu of a Nomad Moogle, also under the job chooser and the grid.
    pub(crate) fn sends_lock_off(&self) -> bool {
        self.active()
            && self
                .levels
                .iter()
                .any(|menu| menu.level == Some(MogHouseMenuLevel::Root))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{job_info, open_chooser, pick};
    use super::super::MAIN_JOB_ROW;
    use super::*;

    #[test]
    fn a_refused_lock_off_waits_for_the_moogle_menu() {
        for nomad in [false, true] {
            let mut s = LocalMenuSession::new();
            s.set_nomad(nomad);
            assert!(!s.sends_lock_off());
            s.open_mog_menu(Some(job_info()));
            assert!(s.sends_lock_off());
            let f = open_chooser(&mut s, job_info());
            assert!(s.sends_lock_off());
            pick(&mut s, &f, MAIN_JOB_ROW);
            assert!(s.sends_lock_off(), "the grid is over the chooser");
        }
    }
}
