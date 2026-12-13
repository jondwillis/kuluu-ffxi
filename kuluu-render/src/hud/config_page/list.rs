//! List pages: Config > Chat Filters and Config > Effects.
//!
//! A list page is a long column of rows. Each row has a state icon and one
//! label, and holds its state under its own [`ConfigKey`]. The window shows a
//! fixed number of rows and scrolls with the cursor.
//!
//! Observed in the reference (artifacts/vxne2-spec):
//! - Up at the first row and Down at the last row clamp; the cursor does not
//!   wrap.
//! - Enter on a row changes only that row's state.
//! - Left and Right do nothing.
//! - Every row shows the page's one help sentence.
//! - Escape returns to the Config category row that opened the page.

use std::collections::BTreeMap;

use bevy::prelude::*;

use super::{
    ConfigFieldEdited, ConfigFieldValues, ConfigKey, ConfigPageId, HelpEntry, PageKey, PageOutcome,
};

/// Row state values, as stored under each row's key.
pub const STATE_OFF: u16 = 0;
pub const STATE_ON: u16 = 1;
pub const STATE_HOLD: u16 = 2;

/// The states Enter cycles through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListStates {
    /// OFF, ON.
    OnOff,
    /// OFF, Hold.
    OffHold,
    /// OFF, ON, Hold.
    Tri,
}

impl ListStates {
    /// The state after `state`, wrapping to OFF.
    pub const fn next(self, state: u16) -> u16 {
        match (self, state) {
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
        let last = list.rows.len().saturating_sub(1);
        self.row = self.row.min(last);
        match key {
            PageKey::Up => self.row = self.row.saturating_sub(1),
            PageKey::Down => self.row = (self.row + 1).min(last),
            PageKey::Left | PageKey::Right => {}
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
        self.reveal(list.rows.len());
        PageOutcome::Stay
    }

    /// Scrolls the least that keeps the cursor row in the window.
    pub fn reveal(&mut self, count: usize) {
        let max_top = count.saturating_sub(VISIBLE_ROWS);
        if self.row < self.top {
            self.top = self.row;
        } else if self.row >= self.top + VISIBLE_ROWS {
            self.top = self.row + 1 - VISIBLE_ROWS;
        }
        self.top = self.top.min(max_top);
    }
}

/// Every list page's cursor, kept while the page is closed.
#[derive(Resource, Debug, Clone, Default)]
pub struct ListPageCursors(BTreeMap<ConfigPageId, ListCursor>);

impl ListPageCursors {
    pub fn get(&self, page: ConfigPageId) -> ListCursor {
        self.0.get(&page).copied().unwrap_or_default()
    }

    pub fn get_mut(&mut self, page: ConfigPageId) -> &mut ListCursor {
        self.0.entry(page).or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::list_pages::{CHAT_FILTERS, EFFECTS};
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
            .filter(|row| row.initial == STATE_HOLD)
            .map(|row| row.label)
            .collect();
        assert_eq!(hold, ["Tell", "Party", "Linkshell"]);
        let sound: Vec<_> = CHAT_FILTERS.rows.iter().filter(|r| r.sound).collect();
        assert_eq!(sound.len(), 1);
        assert_eq!(sound[0].label, "Tell");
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
                2..=5 | 8 => &[STATE_OFF, STATE_HOLD],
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

    #[test]
    fn stored_states_are_admitted_per_list() {
        assert_eq!(CHAT_FILTERS.rows[0].key.admit(2), Some(2));
        assert_eq!(CHAT_FILTERS.rows[0].key.admit(3), None);
        assert_eq!(EFFECTS.rows[0].key.admit(2), None);
        assert_eq!(CHAT_FILTERS.rows[5].key.initial(), STATE_ON);
    }
}
