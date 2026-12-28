//! The party-row cursor that `<stpt>` and `<stal>` open.
//!
//! The rule is a static reading of `FFXiMain.dll` (game 30261102_0):
//! `f_10204390` places the start row, `f_10204b80` and `f_10204c40` step down and
//! up, and `f_10205290` settles the row when the list changes. A paired trial
//! showed the rows, the wrap and the start row
//! (docs/stage45-checks-implement-d433-w299-20261227.json).
//!
//! The reference has one more candidate, the player's adventuring fellow: its getter
//! `f_101cdb20` reads the fellow index of s2c 0x037 and 0x067, not the pet index. The
//! session does not track the fellow, so the cursor has rows only.

/// Rows of the caster's own party, and of a whole alliance.
pub const PARTY_ROWS: usize = 6;
pub const ALLIANCE_ROWS: usize = 3 * PARTY_ROWS;

/// The member ids of the drawn party rows, six slots for each window.
pub type PartyRowList = [Option<u32>; ALLIANCE_ROWS];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyRowCursor {
    /// [`PARTY_ROWS`] for `<stpt>`, [`ALLIANCE_ROWS`] for `<stal>`.
    span: usize,
    /// The main target when the cursor opened.
    target: Option<u32>,
    /// The row under the cursor. The reference holds a row number, not a member.
    /// `None` until the rows are first published.
    row: Option<usize>,
    rows: PartyRowList,
}

impl PartyRowCursor {
    pub fn new(span: usize, target: Option<u32>) -> Self {
        Self {
            span: span.min(ALLIANCE_ROWS),
            target,
            row: None,
            rows: [None; ALLIANCE_ROWS],
        }
    }

    pub fn row(&self) -> Option<usize> {
        self.row
    }

    /// The member under the cursor.
    pub fn member(&self) -> Option<u32> {
        self.rows[self.row?]
    }

    /// Takes the rows drawn now. The first call starts on the targeted member,
    /// else the first row. Later calls keep the row number, so a member who
    /// leaves hands the cursor to whoever moves into the row; an emptied row
    /// passes it up to the nearest filled one.
    pub fn publish(&mut self, mut rows: PartyRowList) {
        rows[self.span..].fill(None);
        self.rows = rows;
        if self.first_from(0).is_none() {
            return;
        }
        self.row = Some(match self.row {
            None => self.start(),
            Some(row) => self.last_before(row + 1).unwrap_or(0),
        });
    }

    fn start(&self) -> usize {
        self.target
            .and_then(|target| self.rows.iter().position(|id| *id == Some(target)))
            .unwrap_or(0)
    }

    fn first_from(&self, row: usize) -> Option<usize> {
        (row..self.span).find(|&r| self.rows[r].is_some())
    }

    fn last_before(&self, row: usize) -> Option<usize> {
        (0..row.min(self.span))
            .rev()
            .find(|&r| self.rows[r].is_some())
    }

    /// One press down, or up when `back`, wrapping over the filled rows.
    pub fn step(&mut self, back: bool) {
        let Some(row) = self.row else {
            return;
        };
        let next = if back {
            self.last_before(row)
                .or_else(|| self.last_before(self.span))
        } else {
            self.first_from(row + 1).or_else(|| self.first_from(0))
        };
        self.row = Some(next.unwrap_or(0));
    }
}
