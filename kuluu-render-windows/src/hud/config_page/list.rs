//! List pages: Config > Chat Filters and Config > Effects.
//!
//! A list page is a long column of rows. Each row has a state icon and one
//! label, and holds its state under its own [`ConfigKey`]. The window shows a
//! fixed number of rows and scrolls with the cursor.
//!
//! Observed in the reference:
//! - Up at the first row and Down at the last row clamp; the cursor does not
//!   wrap.
//! - Enter on a row changes only that row's state.
//! - Right and Left move the window and the cursor by the rows shown, keeping
//!   the cursor's place. The window stops at either end; a press with the
//!   window already there moves the cursor to the last or first row. PageUp
//!   and PageDown do nothing
//!   (docs/config-list-paging-and-pcmd-paired-implement-084c-w534-20261225.json).
//! - Every row shows the page's one help sentence.
//! - Escape returns to the Config category row that opened the page.

use std::collections::BTreeMap;

use bevy::prelude::*;

use super::list_pages::CHAT_FILTERS;
use super::ConfigFieldValuesExt;
use super::ConfigPageIdExt;
use super::{
    ConfigFieldEdited, ConfigFieldValues, ConfigKey, ConfigPageId, HelpEntry, PageKey, PageOutcome,
};

/// Row state values, as stored under each row's key.
pub const STATE_OFF: u16 = 0;
pub const STATE_ON: u16 = 1;
pub const STATE_HOLD: u16 = 2;
pub use kuluu_render_core::config_values::STATE_CHIME;
/// The bits of a row value that name its OFF, ON or Hold state.
pub const STATE_MASK: u16 = 3;

/// The states Enter cycles through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListStates {
    /// OFF, ON.
    OnOff,
    /// OFF, Hold.
    OffHold,
    /// OFF, ON, Hold.
    Tri,
    /// The Tell row: OFF and Hold, each with and without the chime. Enter
    /// alternates the text every press and toggles the chime every second
    /// press: Hold, OFF with chime, Hold with chime, OFF, Hold.
    TellChime,
}

impl ListStates {
    /// The state after `state`, wrapping to OFF.
    pub const fn next(self, state: u16) -> u16 {
        match (self, state) {
            (Self::TellChime, STATE_HOLD) => STATE_OFF | STATE_CHIME,
            (Self::TellChime, v) if v == STATE_OFF | STATE_CHIME => STATE_HOLD | STATE_CHIME,
            (Self::TellChime, v) if v == STATE_HOLD | STATE_CHIME => STATE_OFF,
            (Self::TellChime, _) => STATE_HOLD,
            (Self::OffHold, STATE_OFF) => STATE_HOLD,
            (_, STATE_OFF) => STATE_ON,
            (Self::Tri, STATE_ON) => STATE_HOLD,
            _ => STATE_OFF,
        }
    }

    pub const fn admits(self, state: u16) -> bool {
        match self {
            Self::OnOff => state <= STATE_ON,
            Self::Tri => state <= STATE_HOLD,
            Self::OffHold => matches!(state, STATE_OFF | STATE_HOLD),
            Self::TellChime => {
                state & !(STATE_MASK | STATE_CHIME) == 0 && state & STATE_MASK != STATE_ON
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListRow {
    pub key: ConfigKey,
    pub label: &'static str,
    pub initial: u16,
    pub states: ListStates,
    /// A small sound mark follows the state icon.
    pub sound: bool,
    /// The bits owned by this row in the two server chat-filter words.
    pub filter_mask: [u32; 2],
    /// The System level this row stands for, 1 to 3; 0 for any other row.
    /// The three rows share one 2-bit server value.
    pub system_level: u8,
}

impl ListRow {
    pub const fn new(key: ConfigKey, label: &'static str, initial: u16) -> Self {
        Self {
            key,
            label,
            initial,
            states: ListStates::OnOff,
            sound: false,
            filter_mask: [0, 0],
            system_level: 0,
        }
    }

    pub const fn states(mut self, states: ListStates) -> Self {
        self.states = states;
        self
    }

    pub const fn low_filter_bit(mut self, bit: u8) -> Self {
        self.filter_mask = [1 << bit, 0];
        self
    }

    pub const fn high_filter_bit(mut self, bit: u8) -> Self {
        self.filter_mask = [0, 1 << bit];
        self
    }

    pub const fn system_level(mut self, level: u8) -> Self {
        self.system_level = level;
        self
    }

    /// Whether the row's state travels in the server filter words.
    pub const fn in_filter_words(&self) -> bool {
        self.system_level != 0 || self.filter_mask[0] != 0 || self.filter_mask[1] != 0
    }

    pub const fn sound(mut self) -> Self {
        self.sound = true;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListPage {
    /// The help bar title. Both list pages show "Filter", not the category.
    pub help_title: &'static str,
    /// The one help sentence every row shows.
    pub help: HelpEntry,
    pub rows: &'static [ListRow],
}

/// Rows the window shows at once.
pub const VISIBLE_ROWS: usize = 14;

impl ListPage {
    pub fn row(&self, index: usize) -> Option<&'static ListRow> {
        self.rows.get(index)
    }
}

/// Every list row's key, in page and row order.
pub fn keys() -> impl Iterator<Item = ConfigKey> {
    list_pages()
        .flat_map(|(_, list)| list.rows.iter())
        .map(|row| row.key)
}

/// The page that holds the row for `key`.
pub fn row_for(key: ConfigKey) -> Option<(&'static ListPage, &'static ListRow)> {
    list_pages().find_map(|(_, list)| {
        list.rows
            .iter()
            .find(|row| row.key == key)
            .map(|row| (list, row))
    })
}

fn list_pages() -> impl Iterator<Item = (ConfigPageId, &'static ListPage)> {
    ConfigPageId::ALL
        .into_iter()
        .filter_map(|id| id.list().map(|list| (id, list)))
}

/// The edits that keep the System rows linked after `edited` changed. One
/// threshold shows as three rows: turning a level ON turns the lower levels
/// ON, and turning it OFF turns the higher levels OFF
/// (docs/two-client-party-filter-paired-observations-20261128.json,
/// system-level-filters).
pub fn system_level_follow(
    edited: ConfigKey,
    values: &ConfigFieldValues,
) -> Vec<ConfigFieldEdited> {
    let Some((list, row)) = row_for(edited) else {
        return Vec::new();
    };
    if row.system_level == 0 {
        return Vec::new();
    }
    let on = values.get(row.key) == STATE_ON;
    list.rows
        .iter()
        .filter(|other| {
            other.system_level != 0
                && if on {
                    other.system_level < row.system_level
                } else {
                    other.system_level > row.system_level
                }
        })
        .filter(|other| (values.get(other.key) == STATE_ON) != on)
        .map(|other| ConfigFieldEdited {
            key: other.key,
            value: u16::from(on),
        })
        .collect()
}

/// The System level the rows show: the highest level that is ON.
pub fn system_level(values: &ConfigFieldValues) -> u8 {
    CHAT_FILTERS
        .rows
        .iter()
        .filter(|row| row.system_level != 0 && values.get(row.key) == STATE_ON)
        .map(|row| row.system_level)
        .max()
        .unwrap_or(0)
}

/// A list page's cursor: the row, and the first row the window shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ListCursor {
    pub row: usize,
    pub top: usize,
}

impl ListCursor {
    /// Applies one key. `values` gives each row's current state.
    pub fn press(
        &mut self,
        list: &'static ListPage,
        values: &ConfigFieldValues,
        key: PageKey,
    ) -> PageOutcome {
        self.press_rows(list, values, key, VISIBLE_ROWS)
    }

    /// [`Self::press`] for a window that draws `rows`.
    pub fn press_rows(
        &mut self,
        list: &'static ListPage,
        values: &ConfigFieldValues,
        key: PageKey,
        rows: usize,
    ) -> PageOutcome {
        let last = list.rows.len().saturating_sub(1);
        self.row = self.row.min(last);
        match key {
            PageKey::Up => self.row = self.row.saturating_sub(1),
            PageKey::Down => self.row = (self.row + 1).min(last),
            PageKey::Left => self.page_back(rows),
            PageKey::Right => self.page_forward(list.rows.len(), rows),
            PageKey::Confirm => {
                if let Some(row) = list.row(self.row) {
                    let state = values.get(row.key);
                    return PageOutcome::Edit(ConfigFieldEdited {
                        key: row.key,
                        value: row.states.next(state),
                    });
                }
            }
            PageKey::Cancel => return PageOutcome::Close,
        }
        self.reveal_rows(list.rows.len(), rows);
        PageOutcome::Stay
    }

    fn page_forward(&mut self, count: usize, rows: usize) {
        let step = count
            .saturating_sub(rows)
            .saturating_sub(self.top)
            .min(rows);
        if step == 0 {
            self.row = count.saturating_sub(1);
        } else {
            self.top += step;
            self.row += step;
        }
    }

    fn page_back(&mut self, rows: usize) {
        let step = self.top.min(rows);
        if step == 0 {
            self.row = 0;
        } else {
            self.top -= step;
            self.row = self.row.saturating_sub(step);
        }
    }

    /// Scrolls the least that keeps the cursor row in the window.
    pub fn reveal(&mut self, count: usize) {
        self.reveal_rows(count, VISIBLE_ROWS);
    }

    /// [`Self::reveal`] for a window that draws `rows`.
    pub fn reveal_rows(&mut self, count: usize, rows: usize) {
        let max_top = count.saturating_sub(rows);
        if self.row < self.top {
            self.top = self.row;
        } else if self.row >= self.top + rows {
            self.top = self.row + 1 - rows;
        }
        self.top = self.top.min(max_top);
    }
}

/// Every list page's cursor, kept while the page is closed.
#[derive(Resource, Debug, Clone, Default)]
pub struct ListPageCursors {
    cursors: BTreeMap<ConfigPageId, ListCursor>,
    /// Rows the open window's budget allows. `None` before one is laid out.
    rows: Option<usize>,
}

impl ListPageCursors {
    pub fn get(&self, page: ConfigPageId) -> ListCursor {
        self.cursors.get(&page).copied().unwrap_or_default()
    }

    pub fn get_mut(&mut self, page: ConfigPageId) -> &mut ListCursor {
        self.cursors.entry(page).or_default()
    }

    /// Rows the list window draws and pages by.
    pub fn page_rows(&self) -> usize {
        self.rows.unwrap_or(VISIBLE_ROWS)
    }

    pub(super) fn set_page_rows(&mut self, rows: usize) {
        self.rows = Some(rows);
    }
}

#[cfg(test)]
mod tests {
    use super::super::list_pages::{CHAT_FILTERS, EFFECTS};
    use super::super::ConfigKeyExt;
    use super::*;

    fn labels(list: &ListPage) -> Vec<&'static str> {
        list.rows.iter().map(|row| row.label).collect()
    }

    #[test]
    fn chat_filters_list_the_surveyed_rows_in_order() {
        let labels = labels(&CHAT_FILTERS);
        assert_eq!(labels.len(), 55);
        assert_eq!(
            labels[..12],
            [
                "Say",
                "Tell",
                "Party",
                "Linkshell",
                "Linkshell 2",
                "Assist J",
                "Assist E",
                "Unity",
                "Emotes",
                "Shout",
                "Yell",
                "Special actions started on/by you"
            ]
        );
        assert_eq!(labels[17], "Special actions started on/by party");
        assert_eq!(labels[45], "Others' synthesis and fishing results");
        assert_eq!(labels[54], "System Lv. 3 (Countdowns)");
        let on: Vec<_> = CHAT_FILTERS
            .rows
            .iter()
            .filter(|row| row.initial == STATE_ON)
            .map(|row| row.label)
            .collect();
        assert_eq!(on, ["Assist J", "Assist E", "Yell"]);
        let hold: Vec<_> = CHAT_FILTERS
            .rows
            .iter()
            .filter(|row| row.initial & STATE_MASK == STATE_HOLD)
            .map(|row| row.label)
            .collect();
        assert!(hold.is_empty(), "no row starts at Hold: {hold:?}");
        let sound: Vec<_> = CHAT_FILTERS.rows.iter().filter(|r| r.sound).collect();
        assert_eq!(sound.len(), 1);
        assert_eq!(sound[0].label, "Tell");
        assert_eq!(sound[0].initial, STATE_OFF | STATE_CHIME);
    }

    #[test]
    fn effects_list_the_surveyed_rows_in_order() {
        let labels = labels(&EFFECTS);
        assert_eq!(labels.len(), 18);
        assert_eq!(labels[0], "All effects during battle");
        assert_eq!(labels[1], "You \u{2192} you");
        assert_eq!(labels[16], "Non-party PC \u{2192} non-party PC");
        assert_eq!(labels[17], "Screen shaking");
        assert!(EFFECTS.rows.iter().all(|row| row.initial == STATE_OFF));
    }

    #[test]
    fn every_row_key_is_unique_and_known_by_name() {
        let all: Vec<_> = ConfigKey::all().collect();
        for key in keys() {
            assert_eq!(all.iter().filter(|k| **k == key).count(), 1, "{key:?}");
            assert_eq!(ConfigKey::from_name(key.name()), Some(key));
        }
        assert_eq!(keys().count(), 73);
    }

    #[test]
    fn the_cursor_clamps_at_both_ends() {
        let values = ConfigFieldValues::default();
        let mut cursor = ListCursor::default();
        cursor.press(&CHAT_FILTERS, &values, PageKey::Up);
        assert_eq!((cursor.row, cursor.top), (0, 0));
        for _ in 0..80 {
            cursor.press(&CHAT_FILTERS, &values, PageKey::Down);
        }
        assert_eq!((cursor.row, cursor.top), (54, 41));
        for _ in 0..80 {
            cursor.press(&CHAT_FILTERS, &values, PageKey::Up);
        }
        assert_eq!((cursor.row, cursor.top), (0, 0));
    }

    #[test]
    fn scrolling_keeps_the_cursor_visible() {
        let values = ConfigFieldValues::default();
        let mut cursor = ListCursor::default();
        for step in 0..54 {
            cursor.press(&CHAT_FILTERS, &values, PageKey::Down);
            assert!(
                (cursor.top..cursor.top + VISIBLE_ROWS).contains(&cursor.row),
                "step {step}: {cursor:?}"
            );
        }
        // The window stays put until the cursor leaves it.
        let mut cursor = ListCursor::default();
        for _ in 0..13 {
            cursor.press(&CHAT_FILTERS, &values, PageKey::Down);
        }
        assert_eq!((cursor.row, cursor.top), (13, 0));
        cursor.press(&CHAT_FILTERS, &values, PageKey::Down);
        assert_eq!((cursor.row, cursor.top), (14, 1));
        cursor.press(&CHAT_FILTERS, &values, PageKey::Up);
        assert_eq!((cursor.row, cursor.top), (13, 1));
    }

    /// Presses `key` from `from` and returns the (row, top) after each press.
    fn paged(
        list: &'static ListPage,
        from: (usize, usize),
        keys: &[PageKey],
    ) -> Vec<(usize, usize)> {
        let values = ConfigFieldValues::default();
        let mut cursor = ListCursor {
            row: from.0,
            top: from.1,
        };
        keys.iter()
            .map(|&key| {
                assert_eq!(cursor.press(list, &values, key), PageOutcome::Stay);
                (cursor.row, cursor.top)
            })
            .collect()
    }

    #[test]
    fn right_and_left_page_the_window_and_keep_the_cursor_place() {
        use PageKey::{Left, Right};
        assert_eq!(
            paged(
                &CHAT_FILTERS,
                (0, 0),
                &[Left, Right, Right, Right, Right, Right]
            ),
            [(0, 0), (14, 14), (28, 28), (41, 41), (54, 41), (54, 41)]
        );
        assert_eq!(
            paged(&CHAT_FILTERS, (54, 41), &[Left, Left, Left, Left, Left]),
            [(40, 27), (26, 13), (13, 0), (0, 0), (0, 0)]
        );
        assert_eq!(
            paged(
                &CHAT_FILTERS,
                (3, 0),
                &[Right, Left, Right, Right, Right, Right]
            ),
            [(17, 14), (3, 0), (17, 14), (31, 28), (44, 41), (54, 41)]
        );
        assert_eq!(
            paged(&CHAT_FILTERS, (20, 7), &[Right, Left, Left]),
            [(34, 21), (20, 7), (13, 0)]
        );
        assert_eq!(
            paged(&CHAT_FILTERS, (45, 32), &[Right, Left]),
            [(54, 41), (40, 27)]
        );
    }

    #[test]
    fn the_effects_list_pages_over_its_four_hidden_rows() {
        use PageKey::{Left, Right};
        assert_eq!(
            paged(
                &EFFECTS,
                (0, 0),
                &[Left, Right, Right, Right, Left, Left, Left]
            ),
            [(0, 0), (4, 4), (17, 4), (17, 4), (13, 0), (0, 0), (0, 0)]
        );
        assert_eq!(
            paged(&EFFECTS, (5, 0), &[Right, Right, Left, Left]),
            [(9, 4), (17, 4), (13, 0), (0, 0)]
        );
        assert_eq!(paged(&EFFECTS, (15, 2), &[Right, Left]), [(17, 4), (13, 0)]);
    }

    #[test]
    fn enter_cycles_the_row_state_and_escape_closes() {
        let mut values = ConfigFieldValues::default();
        let mut cursor = ListCursor::default();
        let key = CHAT_FILTERS.rows[0].key;
        let mut seen = vec![];
        for _ in 0..4 {
            let PageOutcome::Edit(edit) = cursor.press(&CHAT_FILTERS, &values, PageKey::Confirm)
            else {
                panic!("Enter edits");
            };
            assert_eq!(edit.key, key);
            values.set(edit.key, edit.value);
            seen.push(edit.value);
        }
        assert_eq!(seen, [STATE_ON, STATE_HOLD, STATE_OFF, STATE_ON]);
        let mut cursor = ListCursor::default();
        let effect = EFFECTS.rows[0].key;
        let mut values = ConfigFieldValues::default();
        let mut seen = vec![];
        for _ in 0..3 {
            let PageOutcome::Edit(edit) = cursor.press(&EFFECTS, &values, PageKey::Confirm) else {
                panic!("Enter edits");
            };
            assert_eq!(edit.key, effect);
            values.set(edit.key, edit.value);
            seen.push(edit.value);
        }
        assert_eq!(seen, [STATE_ON, STATE_OFF, STATE_ON], "Effects has no Hold");
        assert_eq!(
            cursor.press(&EFFECTS, &values, PageKey::Left),
            PageOutcome::Stay
        );
        assert_eq!(
            cursor.press(&EFFECTS, &values, PageKey::Cancel),
            PageOutcome::Close
        );
    }

    #[test]
    fn every_chat_filter_cycles_its_observed_choices() {
        for (index, row) in CHAT_FILTERS.rows.iter().enumerate() {
            let states: &[u16] = match index + 1 {
                1 | 6 | 7 | 9 | 10 | 52 => &[STATE_OFF, STATE_ON, STATE_HOLD],
                2 => &[STATE_HOLD, 4, 6, STATE_OFF],
                3..=5 | 8 => &[STATE_OFF, STATE_HOLD],
                _ => &[STATE_OFF, STATE_ON],
            };
            let mut cursor = ListCursor { row: index, top: 0 };
            let mut values = ConfigFieldValues::default();
            for (i, &state) in states.iter().enumerate() {
                values.set(row.key, state);
                let PageOutcome::Edit(edit) =
                    cursor.press(&CHAT_FILTERS, &values, PageKey::Confirm)
                else {
                    panic!("Confirm did not edit {}", row.label);
                };
                assert_eq!(edit.key, row.key);
                assert_eq!(edit.value, states[(i + 1) % states.len()], "{}", row.label);
            }
            for state in STATE_OFF..=STATE_HOLD {
                assert_eq!(
                    row.key.admit(state).is_some(),
                    states.contains(&state),
                    "{}",
                    row.label
                );
            }
        }
    }

    fn lv(values: &ConfigFieldValues) -> [u16; 3] {
        let keys = [
            "chat_filter_system_lv_1_check_notices",
            "chat_filter_system_lv_2_bazaar_notices",
            "chat_filter_system_lv_3_countdowns",
        ];
        keys.map(|name| values.get(ConfigKey::new(name)))
    }

    fn confirm(values: &mut ConfigFieldValues, row: usize) {
        let mut cursor = ListCursor { row, top: 0 };
        let PageOutcome::Edit(edit) = cursor.press(&CHAT_FILTERS, values, PageKey::Confirm) else {
            panic!("Enter edits");
        };
        values.set(edit.key, edit.value);
        for pushed in system_level_follow(edit.key, values) {
            values.set(pushed.key, pushed.value);
        }
    }

    #[test]
    fn system_rows_are_one_linked_threshold() {
        let mut values = ConfigFieldValues::default();
        confirm(&mut values, 54);
        assert_eq!(lv(&values), [1, 1, 1], "Lv. 3 ON sets the lower levels");
        assert_eq!(system_level(&values), 3);
        confirm(&mut values, 52);
        assert_eq!(lv(&values), [0, 0, 0], "Lv. 1 OFF clears the higher levels");
        confirm(&mut values, 53);
        assert_eq!(lv(&values), [1, 1, 0]);
        confirm(&mut values, 53);
        assert_eq!(lv(&values), [1, 0, 0], "Lv. 2 OFF keeps Lv. 1");
        assert_eq!(system_level(&values), 1);
    }

    #[test]
    fn tell_cycles_text_each_press_and_the_chime_every_second() {
        let mut values = ConfigFieldValues::default();
        let key = CHAT_FILTERS.rows[1].key;
        assert_eq!(values.get(key), STATE_OFF | STATE_CHIME);
        values.set(key, STATE_HOLD);
        let mut seen = vec![STATE_HOLD];
        for _ in 0..4 {
            confirm(&mut values, 1);
            seen.push(values.get(key));
        }
        assert_eq!(
            seen,
            [2, 4, 6, 0, 2],
            "Hold, OFF+note, Hold+note, OFF, Hold"
        );
        for stored in [0, 2, 4, 6] {
            assert_eq!(key.admit(stored), Some(stored));
        }
        assert_eq!(key.admit(1), None);
    }

    #[test]
    fn stored_states_are_admitted_per_list() {
        assert_eq!(CHAT_FILTERS.rows[0].key.admit(2), Some(2));
        assert_eq!(CHAT_FILTERS.rows[0].key.admit(3), None);
        assert_eq!(EFFECTS.rows[0].key.admit(2), None);
        assert_eq!(CHAT_FILTERS.rows[5].key.initial(), STATE_ON);
    }
}
