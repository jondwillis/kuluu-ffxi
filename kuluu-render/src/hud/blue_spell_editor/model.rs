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
/// Spell id of relative index zero.
pub const SPELL_ID_BASE: u16 = 512;

const SLOTS_BY_BAND: [usize; 11] = [0, 6, 8, 10, 12, 14, 16, 18, 20, 20, 20];
const POINTS_BY_BAND: [u16; 11] = [0, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55];

/// Visible slot count and base point maximum for the level of the job the editor binds.
/// The optional received point adjustment is not included.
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
/// `None` while the cost resource is unavailable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: u16,
    pub cost: Option<u8>,
}

/// The facts the editor reads: the received selection and the capacity of the bound job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Data {
    pub slots: usize,
    pub max_points: u16,
    pub selected: [u8; SLOT_MAX],
    /// Learned spells in ascending id order.
    pub learned: Vec<Choice>,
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
    Assign { slot: u8, index: u8 },
    Remove { slot: u8 },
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

    /// The choice list: the Type header, Remove All, then every learned spell.
    pub fn rows(&self) -> Vec<Row> {
        [Row::Type, Row::RemoveAll]
            .into_iter()
            .chain(self.learned.iter().map(|choice| Row::Spell(choice.id)))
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
        if self.selected[slot] == index {
            return true;
        }
        if self.slot_of(id).is_some() {
            return false;
        }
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

    /// Choosing the spell already in the slot removes it; any other selectable spell is set.
    pub fn confirm(&self, slot: usize, id: u16) -> Option<Edit> {
        if !self.selectable(slot, id) {
            return None;
        }
        let index = relative_index(id)?;
        let slot = u8::try_from(slot).ok()?;
        Some(if self.selected[usize::from(slot)] == index {
            Edit::Remove { slot }
        } else {
            Edit::Assign { slot, index }
        })
    }

    /// Remove All, when anything is set.
    pub fn remove_all(&self) -> Option<Edit> {
        self.selected
            .iter()
            .any(|&index| index != 0)
            .then_some(Edit::RemoveAll)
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    Slots,
    Choices,
}

/// Cursor state of the editor. `slot` survives closing so reopening keeps the last slot.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Cursor {
    pub focus: Focus,
    pub slot: usize,
    pub slot_offset: usize,
    pub row: usize,
    pub row_offset: usize,
    /// The Remove All confirmation: `Some(true)` while Yes is highlighted. It opens on No.
    pub prompt: Option<bool>,
}

impl Cursor {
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
            (self.slot + VISIBLE_ROWS).min(last)
        } else {
            self.slot.saturating_sub(VISIBLE_ROWS)
        };
        self.scroll_slots();
    }

    /// Keeps the slot cursor inside the visible window.
    pub fn scroll_slots(&mut self) {
        if self.slot < self.slot_offset {
            self.slot_offset = self.slot;
        } else if self.slot >= self.slot_offset + VISIBLE_ROWS {
            self.slot_offset = self.slot + 1 - VISIBLE_ROWS;
        }
    }

    /// Opens the choice list. A filled slot starts on its spell with the list scrolled to put
    /// that spell first; an empty slot starts on the Type header.
    pub fn open_choices(&mut self, data: &Data) {
        let held = data.selected.get(self.slot).copied().unwrap_or(0);
        let row = data
            .rows()
            .iter()
            .position(|row| matches!(row, Row::Spell(id) if relative_index(*id) == Some(held)))
            .filter(|_| held != 0)
            .unwrap_or(0);
        self.focus = Focus::Choices;
        self.row = row;
        self.row_offset = row;
        self.prompt = None;
    }

    pub fn close_choices(&mut self) {
        self.focus = Focus::Slots;
        self.prompt = None;
    }

    pub fn move_row(&mut self, dy: i32, rows: usize) {
        self.row = self
            .row
            .saturating_add_signed(dy as isize)
            .min(rows.saturating_sub(1));
        self.scroll_rows();
    }

    pub fn page_rows(&mut self, forward: bool, rows: usize) {
        self.row = if forward {
            (self.row + VISIBLE_ROWS).min(rows.saturating_sub(1))
        } else {
            self.row.saturating_sub(VISIBLE_ROWS)
        };
        self.scroll_rows();
    }

    fn scroll_rows(&mut self) {
        if self.row < self.row_offset {
            self.row_offset = self.row;
        } else if self.row >= self.row_offset + VISIBLE_ROWS {
            self.row_offset = self.row + 1 - VISIBLE_ROWS;
        }
    }

    /// Clamps the cursor after the visible slot count or choice list changed.
    pub fn clamp(&mut self, slots: usize, rows: usize) {
        self.slot = self.slot.min(slots.saturating_sub(1));
        self.scroll_slots();
        self.row = self.row.min(rows.saturating_sub(1));
        self.scroll_rows();
    }

    /// The state a closed editor keeps: only the slot.
    pub fn closed(&self) -> Self {
        Self {
            slot: self.slot,
            slot_offset: self.slot_offset,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                })
                .collect(),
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
        // Another slot cannot take a spell the set already holds.
        assert_eq!(data.confirm(1, 513), None);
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
    fn unknown_cost_refuses_assignment() {
        let mut data = data(20, 55, &[]);
        data.learned[1].cost = None;
        assert_eq!(data.confirm(0, 514), None);
    }

    #[test]
    fn remove_all_needs_a_set_spell() {
        assert_eq!(data(20, 55, &[]).remove_all(), None);
        assert_eq!(data(20, 55, &[(3, 4)]).remove_all(), Some(Edit::RemoveAll));
    }

    #[test]
    fn closed_cursor_keeps_only_the_slot() {
        let cursor = Cursor {
            focus: Focus::Choices,
            slot: 12,
            slot_offset: 3,
            row: 4,
            row_offset: 2,
            prompt: Some(true),
        };
        assert_eq!(
            cursor.closed(),
            Cursor {
                slot: 12,
                slot_offset: 3,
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
