//! The answers of the Change Jobs chooser and its job grid
//! (docs/charts/packet-request-bytes.md, Job change request).

use super::{frame, Action, Advance, LocalMenuSession, MogHouseMenuLevel};
use crate::state::DialogState;

impl LocalMenuSession {
    /// A cell of the job grid was confirmed. Both lists refuse both present jobs and stay open.
    /// Another job closes the grid, and the chooser stays open while the server answers.
    pub(super) fn pick_job(&mut self, support: bool, job: u8) -> Advance {
        let present = self
            .job_info
            .is_some_and(|info| [info.mjob_no, info.sjob_no].contains(&job));
        if present {
            return Advance::JobRefused {
                frame: self.same_level(),
            };
        }
        self.levels.pop();
        Advance::ChangeJob {
            main_job: (!support).then_some(job),
            sub_job: support.then_some(job),
            frame: self.same_level(),
        }
    }

    /// The refusal of row `choice` in the hold after a job choice. `None` on a dim row, which
    /// keeps its own answer, and on every level but the Moogle menu itself.
    pub(crate) fn held_row(&self, choice: u32) -> Option<Advance> {
        let menu = self
            .levels
            .last()
            .filter(|menu| menu.level == Some(MogHouseMenuLevel::Root))?;
        let (_, action) = menu.rows.get(choice as usize)?;
        (!matches!(action, Action::Inert)).then(|| Advance::JobRefused {
            frame: self.same_level(),
        })
    }

    /// The frame after a confirm on a dim row, which does nothing. The job menus keep their
    /// cursor.
    pub(super) fn dim_row_frame(&self) -> DialogState {
        let open = self.levels.last().expect("menu still active");
        match open.level {
            Some(MogHouseMenuLevel::JobType | MogHouseMenuLevel::JobGrid) => self.same_level(),
            _ => frame(open),
        }
    }

    /// The open level again, with the number that [`Self::push`] gave it, so its cursor stays.
    fn same_level(&self) -> DialogState {
        let mut f = frame(self.levels.last().expect("menu still active"));
        f.query_serial = self.levels.len() as u32 - 1;
        f
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{job_info, open_chooser, pick};
    use super::super::{MAIN_JOB_ROW, SUPPORT_JOB_ROW};
    use super::*;

    #[test]
    fn the_present_jobs_are_refused_in_both_lists_and_keep_the_grid() {
        for row in [MAIN_JOB_ROW, SUPPORT_JOB_ROW] {
            let mut s = LocalMenuSession::new();
            let f = open_chooser(&mut s, job_info());
            let grid = match pick(&mut s, &f, row) {
                Advance::Frame(f) => f,
                other => panic!("{other:?}"),
            };
            for job in ["Warrior", "White Mage"] {
                match pick(&mut s, &grid, job) {
                    Advance::JobRefused { frame } => {
                        assert_eq!(frame.choices, grid.choices, "{row}: {job}");
                        assert_eq!(frame.query_serial, grid.query_serial);
                    }
                    other => panic!("{row}: {job} is a present job: {other:?}"),
                }
            }
            assert!(matches!(
                pick(&mut s, &grid, "Black Mage"),
                Advance::ChangeJob { .. }
            ));
        }
    }

    #[test]
    fn the_hold_refuses_the_moogle_menu_and_not_the_job_menus() {
        for nomad in [false, true] {
            let mut s = LocalMenuSession::new();
            s.set_nomad(nomad);
            let root = s.open_mog_menu(Some(job_info()));
            for (row, (_, action)) in s.levels[0].rows.iter().enumerate() {
                match s.held_row(row as u32) {
                    Some(Advance::JobRefused { frame }) => {
                        assert_eq!(frame.choices, root.choices);
                        assert_eq!(frame.query_serial, root.query_serial);
                    }
                    None => assert!(matches!(action, Action::Inert), "row {row}"),
                    other => panic!("row {row}: {other:?}"),
                }
            }
            let chooser = open_chooser(&mut s, job_info());
            assert!(s.held_row(0).is_none(), "the chooser");
            pick(&mut s, &chooser, MAIN_JOB_ROW);
            assert!(s.held_row(0).is_none(), "the grid");
        }
    }

    #[test]
    fn a_locked_cell_keeps_the_cursor() {
        let mut s = LocalMenuSession::new();
        let f = open_chooser(&mut s, job_info());
        let grid = match pick(&mut s, &f, MAIN_JOB_ROW) {
            Advance::Frame(f) => f,
            other => panic!("{other:?}"),
        };
        match pick(&mut s, &grid, "???") {
            Advance::Frame(again) => assert_eq!(again.query_serial, grid.query_serial),
            other => panic!("a locked cell keeps the grid: {other:?}"),
        }
    }
}
