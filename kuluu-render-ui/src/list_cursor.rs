//! List cursor and page state shared by the menu input and the pointer sprite.

/// Rows one page of a reference item list draws
/// (docs/items-window-observations.md).
pub const LIST_ROWS: usize = 10;

/// First visible row of a list. Retail scrolls one row when the cursor leaves
/// the page and shifts the page along with the cursor on Left/Right, so the
/// offset is state, not a function of the cursor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ListViewport {
    pub start: usize,
}

impl ListViewport {
    pub fn max_start(total: usize) -> usize {
        total.saturating_sub(LIST_ROWS)
    }

    /// Pull the page just far enough to keep `cursor` drawn.
    pub fn follow(&mut self, cursor: usize, total: usize) {
        self.follow_rows(cursor, total, LIST_ROWS);
    }

    /// [`Self::follow`] for a page of `rows`.
    pub fn follow_rows(&mut self, cursor: usize, total: usize, rows: usize) {
        if cursor < self.start {
            self.start = cursor;
        } else if cursor >= self.start + rows {
            self.start = cursor + 1 - rows;
        }
        self.start = self.start.min(total.saturating_sub(rows));
    }

    /// The Currencies lists' Left/Right, which differ from the Items window
    /// only going forward: Right moves cursor and page by `rows`, each stopping
    /// at its own end. Left keeps the cursor's row on the page, and goes to the
    /// first row when the page cannot move. Returns the new cursor
    /// (docs/currencies-list-paging-implement-d433-w199-20261227.json).
    pub fn page_currencies(
        &mut self,
        cursor: usize,
        total: usize,
        rows: usize,
        forward: bool,
    ) -> usize {
        self.follow_rows(cursor, total, rows);
        let row = cursor - self.start.min(cursor);
        let max_start = total.saturating_sub(rows);
        if forward {
            let next = (cursor + rows).min(total.saturating_sub(1));
            self.start = (self.start + rows).min(max_start);
            self.follow_rows(next, total, rows);
            next
        } else if self.start > 0 {
            self.start = self.start.saturating_sub(rows);
            self.start + row
        } else {
            0
        }
    }

    /// The first drawn row of a list that reopens on `cursor`: the reference
    /// draws that row at the top, or as near as the last page allows.
    pub fn reopened(cursor: usize, total: usize) -> Self {
        Self {
            start: cursor.min(Self::max_start(total)),
        }
    }

    /// The Items window's Left/Right: the page moves and the cursor keeps its
    /// row on it. When the page cannot move, the cursor goes to the last or
    /// first row of the list. Returns the new cursor
    /// (docs/items-cursor-row-rule-implement-084c-w78-20261224.json).
    pub fn page_keeping_row(&mut self, cursor: usize, total: usize, forward: bool) -> usize {
        self.page_rows_keeping_row(cursor, total, LIST_ROWS, forward)
    }

    /// [`Self::page_keeping_row`] for a page of `rows`. The Change Map list
    /// pages the same way (docs/charts/map-list-held-arrow.md).
    pub fn page_rows_keeping_row(
        &mut self,
        cursor: usize,
        total: usize,
        rows: usize,
        forward: bool,
    ) -> usize {
        let last = total.saturating_sub(1);
        let row = cursor.saturating_sub(self.start);
        let before = self.start;
        self.page_by(forward, total, rows);
        if self.start != before {
            (self.start + row).min(last)
        } else if forward {
            last
        } else {
            0
        }
    }

    /// Left/Right: the page shifts by a full page in step with the cursor (see
    /// [`page_cursor`]), clamped at both ends, no wrap.
    pub fn page(&mut self, forward: bool, total: usize) {
        self.page_by(forward, total, LIST_ROWS);
    }

    /// The page's half of Left/Right for a page of `rows`.
    pub fn page_by(&mut self, forward: bool, total: usize, rows: usize) {
        self.start = if forward {
            (self.start + rows).min(total.saturating_sub(rows))
        } else {
            self.start.saturating_sub(rows)
        };
    }
}

/// Up/Down in a list: one row, clamped at both ends (reference: Up on the first
/// row and Down on the last stay put).
pub fn step_cursor(cursor: usize, total: usize, down: bool) -> usize {
    if down {
        (cursor + 1).min(total.saturating_sub(1))
    } else {
        cursor.saturating_sub(1)
    }
}

/// Left/Right in a list: the cursor jumps a full page, clamped.
pub fn page_cursor(cursor: usize, total: usize, forward: bool) -> usize {
    if forward {
        (cursor + LIST_ROWS).min(total.saturating_sub(1))
    } else {
        cursor.saturating_sub(LIST_ROWS)
    }
}

/// Frames in the side pointer's animation.
pub const POINTER_FRAMES: usize = 6;
/// The reference steps the arrow forward one group every ~68 ms: two ticks
/// of its 30 fps loop.
pub const POINTER_FRAME_SECS: f32 = 1.0 / 15.0;
