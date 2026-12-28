//! The party-row cursor that `<stpt>` and `<stal>` open.
//!
//! The rule is a static reading of `FFXiMain.dll` (game 30261102_0), not a trial:
//! `f_10204390` places the start row, `f_10204b80` and `f_10204c40` step down and
//! up, and `f_10205290` settles the row when the list changes.

/// Rows of the caster's own party, and of a whole alliance.
pub const PARTY_ROWS: usize = 6;
pub const ALLIANCE_ROWS: usize = 3 * PARTY_ROWS;

/// The member ids of the drawn party rows, six slots for each window, and the
/// own pet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartyRowList {
    pub rows: [Option<u32>; ALLIANCE_ROWS],
    pub pet: Option<u32>,
}

/// Where the cursor stands. The reference holds a row number, not a member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartyRowSpot {
    Pet,
    Row(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyRowCursor {
    /// [`PARTY_ROWS`] for `<stpt>`, [`ALLIANCE_ROWS`] for `<stal>`.
    span: usize,
    /// The main target when the cursor opened.
    target: Option<u32>,
    /// `None` until the rows are first published.
    spot: Option<PartyRowSpot>,
    list: PartyRowList,
}

impl PartyRowCursor {
    pub fn new(span: usize, target: Option<u32>) -> Self {
        Self {
            span: span.min(ALLIANCE_ROWS),
            target,
            spot: None,
            list: PartyRowList::default(),
        }
    }

    pub fn spot(&self) -> Option<PartyRowSpot> {
        self.spot
    }

    /// The member or pet under the cursor.
    pub fn member(&self) -> Option<u32> {
        match self.spot? {
            PartyRowSpot::Pet => self.list.pet,
            PartyRowSpot::Row(row) => self.list.rows[row],
        }
    }

    /// Takes the rows drawn now. The first call starts on the targeted member,
    /// else the targeted pet, else the first row. Later calls keep the row
    /// number, so a member who leaves hands the cursor to whoever moves into the
    /// row; an emptied row passes it up to the nearest filled one. A pet that is
    /// gone returns it to the first row.
    pub fn publish(&mut self, mut list: PartyRowList) {
        list.rows[self.span..].fill(None);
        self.list = list;
        if self.first_from(0).is_none() {
            return;
        }
        self.spot = Some(match self.spot {
            None => self.start(),
            Some(PartyRowSpot::Pet) if self.list.pet.is_some() => PartyRowSpot::Pet,
            Some(PartyRowSpot::Pet) => PartyRowSpot::Row(0),
            Some(PartyRowSpot::Row(row)) => {
                PartyRowSpot::Row(self.last_before(row + 1).unwrap_or(0))
            }
        });
    }

    fn start(&self) -> PartyRowSpot {
        let Some(target) = self.target else {
            return PartyRowSpot::Row(0);
        };
        match self.list.rows.iter().position(|id| *id == Some(target)) {
            Some(row) => PartyRowSpot::Row(row),
            None if self.list.pet == Some(target) => PartyRowSpot::Pet,
            None => PartyRowSpot::Row(0),
        }
    }

    fn first_from(&self, row: usize) -> Option<usize> {
        (row..self.span).find(|&r| self.list.rows[r].is_some())
    }

    fn last_before(&self, row: usize) -> Option<usize> {
        (0..row.min(self.span))
            .rev()
            .find(|&r| self.list.rows[r].is_some())
    }

    /// One press down, or up when `back`. The order is the pet, then the rows,
    /// wrapping.
    pub fn step(&mut self, back: bool) {
        let Some(spot) = self.spot else {
            return;
        };
        let next = match (spot, back) {
            (PartyRowSpot::Pet, false) => self.first_from(0),
            (PartyRowSpot::Pet, true) => self.last_before(self.span),
            (PartyRowSpot::Row(row), false) => self.first_from(row + 1),
            (PartyRowSpot::Row(row), true) => self.last_before(row),
        };
        self.spot = Some(match next {
            Some(row) => PartyRowSpot::Row(row),
            None if self.list.pet.is_some() => PartyRowSpot::Pet,
            None => {
                let wrapped = if back {
                    self.last_before(self.span)
                } else {
                    self.first_from(0)
                };
                PartyRowSpot::Row(wrapped.unwrap_or(0))
            }
        });
    }
}
