//! Blue Magic Set Spells rules: slot capacity, choice rows, cursor movement and the edits a
//! confirm makes.
//!
//! Capacity and cost rules come from `docs/blue-set-capacity-cost-observations.json`; the
//! slot paging, toggle, Remove All and escape behavior from the recorded reference
//! observation of the editor (Bead kuluu-next-xfr0). A slot holds a relative Blue Magic
//! index, the spell id minus 512, with zero for empty.

/// Slots the record holds; the visible count follows the level.
pub const SLOT_MAX: usize = 20;
/// Slot rows and choice rows the panes show at once.
pub const VISIBLE_ROWS: usize = 10;
/// The choice row that the list's "Type" header draws.
pub const TYPE_ROW: usize = 0;
/// The choice row of "(Remove All)".
pub const REMOVE_ALL_ROW: usize = 1;
/// Spell id of relative index zero.
pub const SPELL_ID_BASE: u16 = 512;

const SLOTS_BY_BAND: [usize; 11] = [0, 6, 8, 10, 12, 14, 16, 18, 20, 20, 20];
const POINTS_BY_BAND: [u16; 11] = [0, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55];

/// Visible slot count and base point maximum for the level of the job the editor binds.
/// The editor adds the optional received point adjustment to that maximum.
pub fn capacity(level: u8) -> (usize, u16) {
    let band = usize::from(level).div_ceil(10).min(10);
    (SLOTS_BY_BAND[band], POINTS_BY_BAND[band])
}

/// The relative index of a Blue Magic spell id, or `None` outside the record's range.
pub fn relative_index(spell_id: u16) -> Option<u8> {
    spell_id
        .checked_sub(SPELL_ID_BASE)
        .and_then(|index| u8::try_from(index).ok())
        .filter(|&index| index != 0)
}

/// A learned Blue Magic spell the choice list offers. `cost` is its set-point cost, or
/// `None` while the cost resource is unavailable. A cost of zero marks a spell that takes
/// no slot; the list leaves it out, as the reference did
/// (docs/key-assignment-full-and-set-spells-order-observations-implement-0e8f-w77-20261224.json).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: u16,
    pub cost: Option<u8>,
    /// One-based position in [`FAMILIES`], or `None` while the cost resource is unavailable.
    pub family: Option<u8>,
    /// The spell's Blue Mage level is above the bound job's level.
    pub above_level: bool,
}

/// Monster families in the order of the Type window. The set-cost resource's family byte is
/// the one-based position in this list; this reading was checked against the reference
/// for the spells named in the Bead's notes and is not otherwise qualified.
pub const FAMILIES: [&str; 18] = [
    "Aquans",
    "Amorphs",
    "Arcana",
    "Undead",
    "Vermin",
    "Demons",
    "Dragons",
    "Birds",
    "Beasts",
    "Plantoids",
    "Lizards",
    "Luminians",
    "Luminions",
    "Beastmen",
    "Empty",
    "Vorageans",
    "Archaics",
    "Elementals",
];

/// The facts the editor reads: the received selection and the capacity of the bound job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Data {
    pub slots: usize,
    pub max_points: u16,
    pub selected: [u8; SLOT_MAX],
    /// Learned spells that can take a slot, in the retained Magic list order.
    pub learned: Vec<Choice>,
    /// The applied Type filter: only spells of this family are listed.
    pub filter: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// The monster-family filter header.
    Type,
    RemoveAll,
    Spell(u16),
}

/// An edit a confirm asks for. Display changes only when the server's reply changes the
/// received selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Assign {
        slot: u8,
        index: u8,
    },
    /// Assigns a spell another slot holds. The request leaves, and the set stays as it was.
    Duplicate {
        slot: u8,
        index: u8,
    },
    Remove {
        slot: u8,
    },
    RemoveAll,
}

impl Data {
    fn cost_of(&self, index: u8) -> Option<u8> {
        self.learned
            .iter()
            .find(|choice| relative_index(choice.id) == Some(index))
            .and_then(|choice| choice.cost)
    }

    /// Points the visible slots use. Stored slots past the visible count do not count.
    pub fn used(&self) -> u16 {
        self.selected[..self.slots.min(SLOT_MAX)]
            .iter()
            .filter(|&&index| index != 0)
            .map(|&index| u16::from(self.cost_of(index).unwrap_or(0)))
            .sum()
    }

    /// The choice list: the Type header, Remove All, then every learned spell of the
    /// applied family.
    pub fn rows(&self) -> Vec<Row> {
        [Row::Type, Row::RemoveAll]
            .into_iter()
            .chain(
                self.learned
                    .iter()
                    .filter(|choice| self.filter.is_none() || choice.family == self.filter)
                    .map(|choice| Row::Spell(choice.id)),
            )
            .collect()
    }

    /// The visible slot holding the spell, if any.
    pub fn slot_of(&self, id: u16) -> Option<usize> {
        let index = relative_index(id)?;
        self.selected[..self.slots.min(SLOT_MAX)]
            .iter()
            .position(|&held| held == index)
    }

    /// Whether choosing `id` for `slot` can change the set: it toggles off in its own slot,
    /// and otherwise needs a cost, no other slot holding it and room in the point budget.
    pub fn selectable(&self, slot: usize, id: u16) -> bool {
        let Some(index) = relative_index(id) else {
            return false;
        };
        if slot >= self.slots.min(SLOT_MAX) {
            return false;
        }
        self.selected[slot] == index || (self.slot_of(id).is_none() && self.fits(slot, index))
    }

    /// Whether the spell at `index` has a cost that fits the budget in place of `slot`.
    fn fits(&self, slot: usize, index: u8) -> bool {
        let Some(cost) = self.cost_of(index) else {
            return false;
        };
        let held = match self.selected[slot] {
            0 => 0,
            current => u16::from(self.cost_of(current).unwrap_or(0)),
        };
        let budget = self.max_points.saturating_sub(self.used()) + held;
        u16::from(cost) <= budget
    }

    /// The request a confirm on `id` sends. Choosing the spell already in the slot removes
    /// it. The assignment of a spell another slot holds leaves without a check. A spell above
    /// the job's level or over the point budget sends nothing.
    pub fn confirm(&self, slot: usize, id: u16) -> Option<Edit> {
        let index = relative_index(id)?;
        if slot >= self.slots.min(SLOT_MAX) {
            return None;
        }
        let wire_slot = u8::try_from(slot).ok()?;
        if self.selected[slot] == index {
            return Some(Edit::Remove { slot: wire_slot });
        }
        if self.slot_of(id).is_some() {
            return Some(Edit::Duplicate {
                slot: wire_slot,
                index,
            });
        }
        let above_level = self
            .learned
            .iter()
            .any(|choice| choice.id == id && choice.above_level);
        (!above_level && self.fits(slot, index)).then_some(Edit::Assign {
            slot: wire_slot,
            index,
        })
    }
}

impl Data {
    /// Whether the spell-first order takes `id` before a slot is chosen. A set spell is always
    /// taken; another needs its level and room in the points that are left.
    pub fn holdable(&self, id: u16) -> bool {
        if self.slot_of(id).is_some() {
            return true;
        }
        self.learned.iter().any(|choice| {
            choice.id == id
                && !choice.above_level
                && choice.cost.is_some_and(|cost| {
                    u16::from(cost) <= self.max_points.saturating_sub(self.used())
                })
        })
    }

    /// The request that puts the held spell `id` in `slot`. The slot that holds it already is
    /// emptied. No limit is tested here; the server answers.
    pub fn place(&self, slot: usize, id: u16) -> Option<Edit> {
        let index = relative_index(id)?;
        let held = *self.selected[..self.slots.min(SLOT_MAX)].get(slot)?;
        let slot = u8::try_from(slot).ok()?;
        Some(if held == index {
            Edit::Remove { slot }
        } else if self.slot_of(id).is_some() {
            Edit::Duplicate { slot, index }
        } else {
            Edit::Assign { slot, index }
        })
    }
}

/// Help-bar text for the focused part of the editor.
pub fn help(choices_open: bool, row: Option<Row>) -> &'static str {
    if !choices_open {
        return "Set blue magic spells. The set numbers are assigned colors for level restriction reference. (Lv.20/30/40/50/60/70/80/90)";
    }
    match row {
        Some(Row::Type) => "Narrow down list of blue magic spells by monster family.",
        Some(Row::RemoveAll) => "",
        _ => "View list of blue magic. Exceeding certain values (8/16/24) allows the bestowal of Job Trait effects.",
    }
}

/// Title-bar text: the Type window renames the bar to "Refine by Type".
pub fn title(families_open: bool) -> &'static str {
    if families_open {
        "Refine by Type"
    } else {
        "Blue Magic"
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    Slots,
    Choices,
}

/// Cursor state of the editor. The slot and the choice cursor's screen row survive closing.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Cursor {
    pub focus: Focus,
    pub slot: usize,
    pub slot_offset: usize,
    pub row: usize,
    pub row_offset: usize,
    /// The Type window: `Some(row)` while it is open, with its highlighted family.
    pub families: Option<usize>,
    /// The family the Type window highlights when it next opens.
    pub family_row: usize,
    /// The applied Type filter, a one-based position in [`FAMILIES`].
    pub filter: Option<u8>,
    /// The Remove All confirmation: `Some(true)` while Yes is highlighted. It opens on No.
    pub prompt: Option<bool>,
    /// Rows the panes show, which they also page by, when the window has less
    /// room than [`VISIBLE_ROWS`].
    pub shown_rows: Option<usize>,
    /// The window key gave the keys to the spell list: the spell is picked first and its slot
    /// after it.
    pub spell_first: bool,
    /// The spell that waits for its slot in the spell-first order.
    pub held: Option<u16>,
}

impl Cursor {
    /// The window key: it gives the keys to the other list and moves neither cursor. False when
    /// a slot or a spell waits for its partner.
    pub fn switch_list(&mut self) -> bool {
        match self.focus {
            Focus::Slots if self.held.is_none() => {
                self.focus = Focus::Choices;
                self.spell_first = true;
                true
            }
            Focus::Choices if self.spell_first => {
                self.close_choices();
                true
            }
            _ => false,
        }
    }

    /// Whether `pane` is without the keys and the window key can give them to it.
    pub fn pane_waits(&self, pane: Focus) -> bool {
        let boxed = self.families.is_some() || self.prompt.is_some();
        let free = match self.focus {
            Focus::Slots => self.held.is_none(),
            Focus::Choices => self.spell_first,
        };
        !boxed && free && pane != self.focus
    }

    /// Makes `id` wait for its slot; the slot list takes the keys.
    pub fn hold(&mut self, id: u16) {
        self.held = Some(id);
        self.focus = Focus::Slots;
    }

    /// Ends the wait of the held spell; the spell list takes the keys back.
    pub fn drop_held(&mut self) -> Option<u16> {
        let held = self.held.take()?;
        self.focus = Focus::Choices;
        Some(held)
    }

    /// Rows the slot and choice panes show.
    pub fn rows_shown(&self) -> usize {
        self.shown_rows.unwrap_or(VISIBLE_ROWS)
    }

    /// Moves between slots one row at a time without wrapping.
    pub fn move_slot(&mut self, dy: i32, slots: usize) {
        let last = slots.saturating_sub(1);
        self.slot = self.slot.saturating_add_signed(dy as isize).min(last);
        self.scroll_slots();
    }

    /// Pages by one screen of rows, clamped to the first and last slot.
    pub fn page_slot(&mut self, forward: bool, slots: usize) {
        let last = slots.saturating_sub(1);
        self.slot = if forward {
            (self.slot + self.rows_shown()).min(last)
        } else {
            self.slot.saturating_sub(self.rows_shown())
        };
        self.scroll_slots();
    }

    /// Keeps the slot cursor inside the visible window.
    pub fn scroll_slots(&mut self) {
        if self.slot < self.slot_offset {
            self.slot_offset = self.slot;
        } else if self.slot >= self.slot_offset + self.rows_shown() {
            self.slot_offset = self.slot + 1 - self.rows_shown();
        }
    }

    /// Opens the choice list. A filled slot starts on its spell with the list scrolled to put
    /// that spell first. An empty slot keeps the row the list was left on, which is the Type
    /// header before the list has been used
    /// (docs/set-spells-slot-tints-and-type-filter-paired-observations-implement-0e8f-w95-20261225.json).
    /// A filled slot whose spell the list does not offer also keeps the row; that case was
    /// not observed.
    pub fn open_choices(&mut self, data: &Data) {
        let held = data.selected.get(self.slot).copied().unwrap_or(0);
        let rows = data.rows();
        let spell_row = rows
            .iter()
            .position(|row| matches!(row, Row::Spell(id) if relative_index(*id) == Some(held)))
            .filter(|_| held != 0);
        self.focus = Focus::Choices;
        match spell_row {
            Some(row) => {
                self.row = row;
                self.row_offset = row.min(rows.len().saturating_sub(self.rows_shown()));
            }
            None => self.clamp_row(rows.len()),
        }
        self.prompt = None;
    }

    pub fn close_choices(&mut self) {
        self.focus = Focus::Slots;
        self.prompt = None;
        self.families = None;
        self.spell_first = false;
    }

    /// Opens the Type window on the family it last highlighted.
    pub fn open_families(&mut self) {
        self.families = Some(self.family_row.min(FAMILIES.len() - 1));
    }

    pub fn move_family(&mut self, dy: i32) {
        if let Some(row) = &mut self.families {
            *row = row
                .saturating_add_signed(dy as isize)
                .min(FAMILIES.len() - 1);
            self.family_row = *row;
        }
    }

    /// Applies the highlighted family as the filter and returns to the top of the choices.
    pub fn apply_family(&mut self) {
        if let Some(row) = self.families.take() {
            self.filter = u8::try_from(row + 1).ok();
            self.row = 0;
            self.row_offset = 0;
        }
    }

    pub fn move_row(&mut self, dy: i32, rows: usize) {
        self.row = self
            .row
            .saturating_add_signed(dy as isize)
            .min(rows.saturating_sub(1));
        self.scroll_rows();
    }

    /// Moves the window of rows a page and the cursor with it, so the cursor keeps its
    /// screen row. With the window already at an end, the cursor goes to that end's row.
    /// The reference showed the forward direction
    /// (docs/key-assignment-full-and-set-spells-order-observations-implement-0e8f-w77-20261224.json);
    /// the backward direction mirrors it and was not observed.
    pub fn page_rows(&mut self, forward: bool, rows: usize) {
        let page = self.rows_shown();
        let last_start = rows.saturating_sub(page);
        if forward && self.row_offset < last_start {
            let start = (self.row_offset + page).min(last_start);
            self.row += start - self.row_offset;
            self.row_offset = start;
        } else if forward {
            self.row = rows.saturating_sub(1);
        } else if self.row_offset > 0 {
            let start = self.row_offset.saturating_sub(page);
            self.row -= self.row_offset - start;
            self.row_offset = start;
        } else {
            self.row = 0;
        }
    }

    /// `row_offset` is the first row of the window, the Type header included.
    fn scroll_rows(&mut self) {
        if self.row < self.row_offset {
            self.row_offset = self.row;
        } else if self.row >= self.row_offset + self.rows_shown() {
            self.row_offset = self.row + 1 - self.rows_shown();
        }
    }

    /// Clamps the cursor after the visible slot count or choice list changed.
    pub fn clamp(&mut self, slots: usize, rows: usize) {
        self.slot = self.slot.min(slots.saturating_sub(1));
        // A page that grew shows no empty rows past the last slot.
        self.slot_offset = self
            .slot_offset
            .min(slots.saturating_sub(self.rows_shown()));
        self.scroll_slots();
        self.clamp_row(rows);
    }

    /// Keeps the choice cursor inside a list that may have become shorter.
    fn clamp_row(&mut self, rows: usize) {
        self.row = self.row.min(rows.saturating_sub(1));
        self.row_offset = self.row_offset.min(rows.saturating_sub(self.rows_shown()));
        self.scroll_rows();
    }

    /// The state a closed editor keeps: the slot, and the choice cursor's screen row with
    /// the list scrolled back to the top, as the reference reopened it.
    pub fn closed(&self) -> Self {
        Self {
            slot: self.slot,
            slot_offset: self.slot_offset,
            row: self.row.saturating_sub(self.row_offset),
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_pane_waits_while_a_slot_or_a_spell_waits_for_its_partner() {
        let mut cursor = Cursor::default();
        assert!(cursor.pane_waits(Focus::Choices) && !cursor.pane_waits(Focus::Slots));
        cursor.switch_list();
        assert!(cursor.pane_waits(Focus::Slots) && !cursor.pane_waits(Focus::Choices));
        cursor.hold(3);
        assert!(!cursor.pane_waits(Focus::Choices));
        let chosen = Cursor {
            focus: Focus::Choices,
            ..Cursor::default()
        };
        assert!(!chosen.pane_waits(Focus::Slots));
    }

    fn data(slots: usize, max_points: u16, set: &[(usize, u8)]) -> Data {
        let mut selected = [0; SLOT_MAX];
        for &(slot, index) in set {
            selected[slot] = index;
        }
        Data {
            slots,
            max_points,
            selected,
            learned: (1..=30)
                .map(|index| Choice {
                    id: SPELL_ID_BASE + index,
                    cost: Some(if index == 1 { 3 } else { 1 }),
                    family: Some(if index % 2 == 0 { 2 } else { 1 }),
                    above_level: false,
                })
                .collect(),
            filter: None,
        }
    }

    #[test]
    fn capacity_follows_the_level_band() {
        assert_eq!(capacity(0), (0, 0));
        assert_eq!(capacity(8), (6, 10));
        assert_eq!(capacity(10), (6, 10));
        assert_eq!(capacity(11), (8, 15));
        assert_eq!(capacity(49), (14, 30));
        assert_eq!(capacity(99), (20, 55));
        assert_eq!(capacity(255), (20, 55));
    }

    #[test]
    fn choice_rows_lead_with_type_and_remove_all_then_ascending_spells() {
        let rows = data(20, 55, &[]).rows();
        assert_eq!(rows[..3], [Row::Type, Row::RemoveAll, Row::Spell(513)]);
        assert_eq!(rows.len(), 32);
    }

    #[test]
    fn slot_cursor_clamps_down_and_pages_by_ten() {
        let mut cursor = Cursor::default();
        for _ in 0..19 {
            cursor.move_slot(1, 20);
        }
        assert_eq!((cursor.slot, cursor.slot_offset), (19, 10));
        cursor.move_slot(1, 20);
        assert_eq!(cursor.slot, 19);
        for _ in 0..19 {
            cursor.move_slot(-1, 20);
        }
        assert_eq!((cursor.slot, cursor.slot_offset), (0, 0));
        cursor.move_slot(-1, 20);
        assert_eq!(cursor.slot, 0);
        cursor.page_slot(true, 20);
        assert_eq!(cursor.slot, 10);
        cursor.page_slot(true, 20);
        assert_eq!(cursor.slot, 19);
        cursor.page_slot(false, 20);
        assert_eq!(cursor.slot, 9);
        cursor.slot = 2;
        cursor.page_slot(false, 20);
        assert_eq!(cursor.slot, 0);
    }

    #[test]
    fn a_shorter_window_pages_by_the_rows_it_shows() {
        for shown in [None, Some(6)] {
            let step = shown.unwrap_or(VISIBLE_ROWS);
            let mut cursor = Cursor {
                shown_rows: shown,
                ..Cursor::default()
            };
            cursor.page_slot(true, 20);
            assert_eq!((cursor.slot, cursor.slot_offset), (step, 1));
            cursor.page_rows(true, 40);
            assert_eq!((cursor.row, cursor.row_offset), (step, step));
            cursor.page_rows(false, 40);
            assert_eq!((cursor.row, cursor.row_offset), (0, 0));
            cursor.move_row(12, 40);
            assert_eq!(cursor.row_offset, 13 - step);
        }
    }

    #[test]
    fn six_slot_page_right_reaches_the_last_slot() {
        let mut cursor = Cursor {
            slot: 1,
            ..Cursor::default()
        };
        cursor.page_slot(true, 6);
        assert_eq!(cursor.slot, 5);
    }

    #[test]
    fn empty_slot_opens_on_type_and_filled_slot_on_its_spell_scrolled_first() {
        let data = data(20, 55, &[(2, 7)]);
        let mut cursor = Cursor::default();
        cursor.open_choices(&data);
        assert_eq!(
            (cursor.focus, cursor.row, cursor.row_offset),
            (Focus::Choices, 0, 0)
        );
        cursor.slot = 2;
        cursor.open_choices(&data);
        assert_eq!((cursor.row, cursor.row_offset), (8, 8));
    }

    #[test]
    fn an_empty_slot_keeps_the_row_the_list_was_left_on() {
        let data = data(20, 55, &[(0, 7)]);
        let mut cursor = Cursor::default();
        cursor.open_choices(&data);
        cursor.move_row(7, data.rows().len());
        let left_on = (cursor.row, cursor.row_offset);
        cursor.close_choices();
        cursor.slot = 1;
        cursor.open_choices(&data);
        assert_eq!((cursor.row, cursor.row_offset), left_on);
        assert_eq!(cursor.focus, Focus::Choices);
    }

    #[test]
    fn a_reopened_editor_keeps_the_screen_row_at_the_top_of_the_list() {
        let data = data(20, 55, &[]);
        let mut cursor = Cursor::default();
        cursor.open_choices(&data);
        cursor.move_row(15, data.rows().len());
        assert_eq!((cursor.row, cursor.row_offset), (15, 6));
        let mut reopened = cursor.closed();
        assert_eq!(reopened.closed(), reopened, "closing twice changes nothing");
        reopened.open_choices(&data);
        assert_eq!((reopened.row, reopened.row_offset), (9, 0));
    }

    #[test]
    fn the_kept_row_stays_inside_a_list_that_became_shorter() {
        let mut data = data(20, 55, &[]);
        let mut cursor = Cursor::default();
        cursor.open_choices(&data);
        cursor.move_row(31, data.rows().len());
        cursor.close_choices();
        data.learned.truncate(3);
        cursor.open_choices(&data);
        assert_eq!((cursor.row, cursor.row_offset), (4, 0));
        data.filter = Some(18);
        cursor.close_choices();
        cursor.open_choices(&data);
        assert_eq!((cursor.row, cursor.row_offset), (1, 0));
    }

    #[test]
    fn a_page_step_moves_the_window_and_the_cursor_keeps_its_screen_row() {
        let rows = 151;
        let mut cursor = Cursor {
            row: 1,
            ..Cursor::default()
        };
        let mut at = |forward| {
            cursor.page_rows(forward, rows);
            (cursor.row, cursor.row_offset)
        };
        assert_eq!(at(true), (11, 10));
        for _ in 0..13 {
            at(true);
        }
        assert_eq!(at(true), (142, 141), "the window stops at the end");
        assert_eq!(at(true), (150, 141), "then the cursor takes the last row");
        assert_eq!(at(true), (150, 141));
        assert_eq!(at(false), (140, 131));
        for _ in 0..13 {
            at(false);
        }
        assert_eq!(at(false), (9, 0));
        assert_eq!(at(false), (0, 0));
    }

    #[test]
    fn the_choice_cursor_stays_inside_the_window_that_scrolls_the_type_header() {
        let mut cursor = Cursor::default();
        let shown = |c: &Cursor| (c.row_offset..c.row_offset + VISIBLE_ROWS).contains(&c.row);
        for dy in std::iter::repeat_n(1, 31).chain(std::iter::repeat_n(-1, 31)) {
            cursor.move_row(dy, 32);
            assert!(shown(&cursor), "{} at {}", cursor.row, cursor.row_offset);
            if cursor.row == 10 && dy == 1 {
                assert_eq!(cursor.row_offset, 1, "the header left the window");
            }
        }
        assert_eq!((cursor.row, cursor.row_offset), (0, 0));
    }

    #[test]
    fn choosing_sets_replaces_and_toggles_off_in_the_same_slot() {
        let mut data = data(20, 55, &[]);
        assert_eq!(
            data.confirm(0, 513),
            Some(Edit::Assign { slot: 0, index: 1 })
        );
        data.selected[0] = 1;
        assert_eq!(data.used(), 3);
        assert_eq!(data.confirm(0, 513), Some(Edit::Remove { slot: 0 }));
        assert_eq!(
            data.confirm(0, 514),
            Some(Edit::Assign { slot: 0, index: 2 })
        );
        // A spell another slot holds is still requested, though the row is not selectable.
        assert_eq!(
            data.confirm(1, 513),
            Some(Edit::Duplicate { slot: 1, index: 1 })
        );
        assert!(!data.selectable(1, 513));
        assert_eq!(data.confirm(40, 514), None);
        assert_eq!(data.confirm(0, 9999), None);
    }

    #[test]
    fn point_budget_counts_the_replaced_slot_back() {
        let data = data(6, 4, &[(0, 1), (1, 2)]);
        assert_eq!(data.used(), 4);
        // Full: a new spell does not fit in an empty slot, but replaces a cheaper one.
        assert_eq!(data.confirm(2, 515), None);
        assert_eq!(
            data.confirm(1, 515),
            Some(Edit::Assign { slot: 1, index: 3 })
        );
        // Stored slots past the visible count use no points.
        let hidden = self::data(6, 10, &[(10, 1)]);
        assert_eq!(hidden.used(), 0);
    }

    #[test]
    fn a_spell_above_the_level_is_not_requested_but_still_removes() {
        let mut data = data(6, 10, &[(0, 1)]);
        for choice in &mut data.learned {
            choice.above_level = true;
        }
        assert_eq!(data.confirm(1, 514), None);
        assert_eq!(
            data.confirm(1, 513),
            Some(Edit::Duplicate { slot: 1, index: 1 })
        );
        assert_eq!(data.confirm(0, 513), Some(Edit::Remove { slot: 0 }));
    }

    #[test]
    fn unknown_cost_refuses_assignment() {
        let mut data = data(20, 55, &[]);
        data.learned[1].cost = None;
        assert_eq!(data.confirm(0, 514), None);
    }

    #[test]
    fn the_applied_family_narrows_the_spell_rows_and_resets_the_cursor() {
        let mut data = data(20, 55, &[]);
        let mut cursor = Cursor::default();
        cursor.open_choices(&data);
        cursor.move_row(5, data.rows().len());
        cursor.open_families();
        assert_eq!(cursor.families, Some(0));
        cursor.move_family(1);
        cursor.apply_family();
        assert_eq!(
            (cursor.filter, cursor.row, cursor.row_offset),
            (Some(2), 0, 0)
        );
        assert_eq!(cursor.families, None);
        data.filter = cursor.filter;
        let rows = data.rows();
        assert_eq!(rows.len(), 2 + 15);
        assert!(rows[2..].iter().all(
            |row| matches!(row, Row::Spell(id) if relative_index(*id).unwrap().is_multiple_of(2))
        ));
        // The window reopens on the family it last highlighted.
        cursor.open_families();
        assert_eq!(cursor.families, Some(1));
        cursor.move_family(100);
        assert_eq!(cursor.families, Some(17));
    }

    #[test]
    fn a_held_spell_needs_room_unless_it_is_set() {
        let data = data(4, 4, &[(0, 1)]);
        let id = |index| SPELL_ID_BASE + index;
        assert!(data.holdable(id(1)), "a set spell");
        assert!(data.holdable(id(2)), "one point is left");
        let mut above = data.clone();
        above.learned[1].above_level = true;
        assert!(!above.holdable(id(2)));
        let mut full = data.clone();
        full.max_points = 3;
        assert!(!full.holdable(id(2)));

        assert_eq!(data.place(0, id(1)), Some(Edit::Remove { slot: 0 }));
        assert_eq!(
            data.place(1, id(1)),
            Some(Edit::Duplicate { slot: 1, index: 1 })
        );
        assert_eq!(
            full.place(1, id(2)),
            Some(Edit::Assign { slot: 1, index: 2 })
        );
        assert_eq!(data.place(4, id(2)), None);
    }

    #[test]
    fn closed_cursor_keeps_only_the_slot_and_the_screen_row() {
        let cursor = Cursor {
            focus: Focus::Choices,
            slot: 12,
            slot_offset: 3,
            row: 4,
            row_offset: 2,
            prompt: Some(true),
            families: Some(3),
            family_row: 3,
            filter: Some(2),
            shown_rows: Some(6),
            spell_first: true,
            held: Some(SPELL_ID_BASE + 1),
        };
        assert_eq!(
            cursor.closed(),
            Cursor {
                slot: 12,
                slot_offset: 3,
                row: 2,
                ..Cursor::default()
            }
        );
    }

    #[test]
    fn help_follows_the_focused_row() {
        assert!(help(false, None).starts_with("Set blue magic spells."));
        assert!(help(true, Some(Row::Type)).starts_with("Narrow down"));
        assert_eq!(help(true, Some(Row::RemoveAll)), "");
        assert!(help(true, Some(Row::Spell(513))).starts_with("View list"));
    }
}
