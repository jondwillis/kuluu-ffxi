//! The key assignment tables that Config > Misc. 2 > Key Assignment edits.
//!
//! The reference keeps two tables, Movement and Commands. Each row holds at
//! most one key, and a key belongs to at most one row of a table. The two
//! tables are independent: the defaults already reuse letters across them.
//! Observed on the pinned reference (docs/key-assignment-observations-20261124.json):
//!
//! - Pressing an assignable key on a row assigns it at once. Pressing the key
//!   the row holds clears the row.
//! - A key moves from the row that held it, which is left unbound.
//! - Default resets both tables. Keyboard Size changes keep the tables.
//! - Movement shows Turn Right and Turn Left only under Compact 2.
//!
//! The tables hold only differences from the defaults, so a reset table
//! saves nothing.

use std::collections::BTreeMap;

use bevy::input::keyboard::KeyCode;
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

use super::Preset;

/// One of the two Key Assignment windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AssignList {
    Movement,
    Commands,
}

impl AssignList {
    /// Every row, including rows that the current keyboard size hides.
    pub const fn all_rows(self) -> &'static [AssignRow] {
        match self {
            Self::Movement => &MOVEMENT,
            Self::Commands => &COMMANDS,
        }
    }

    /// The rows the window shows under `preset`, in window order.
    pub fn rows(self, preset: Preset) -> impl Iterator<Item = &'static AssignRow> {
        let compact2 = matches!(preset, Preset::Compact2 | Preset::Custom);
        self.all_rows()
            .iter()
            .filter(move |row| compact2 || !row.compact2_only)
    }

    /// The window title.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Movement => "Key Assignment (Movement/Camera/Cursor, etc.)",
            Self::Commands => "Key Assignment (Shortcut Commands)",
        }
    }

    /// The entry of the install's menu help table that the window shows on
    /// every row. Commands text is also at 152.
    pub const fn help_entry(self) -> u16 {
        match self {
            Self::Movement => 277,
            Self::Commands => 278,
        }
    }
}

/// A row of a Key Assignment window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssignRow {
    /// The row's name in `keybinds.json`.
    pub id: &'static str,
    pub label: &'static str,
    pub default: Option<KeyCode>,
    /// Shown only while Compact 2 is the keyboard size.
    pub compact2_only: bool,
}

const fn row(id: &'static str, label: &'static str, default: Option<KeyCode>) -> AssignRow {
    AssignRow {
        id,
        label,
        default,
        compact2_only: false,
    }
}

const fn key(id: &'static str, label: &'static str, key: KeyCode) -> AssignRow {
    row(id, label, Some(key))
}

const fn free(id: &'static str, label: &'static str) -> AssignRow {
    row(id, label, None)
}

const fn compact2(row: AssignRow) -> AssignRow {
    AssignRow {
        compact2_only: true,
        ..row
    }
}

static MOVEMENT: [AssignRow; 30] = [
    key("move_up", "Move Up", KeyCode::KeyW),
    key("move_down", "Move Down", KeyCode::KeyS),
    key("move_left", "Move Left", KeyCode::KeyA),
    key("move_right", "Move Right", KeyCode::KeyD),
    key("cursor_camera_up", "Menu Cursor & Camera Up", KeyCode::KeyI),
    key(
        "cursor_camera_down",
        "Menu Cursor & Camera Down",
        KeyCode::KeyK,
    ),
    key(
        "cursor_camera_left",
        "Menu Cursor & Camera Left",
        KeyCode::KeyJ,
    ),
    key(
        "cursor_camera_right",
        "Menu Cursor & Camera Right",
        KeyCode::KeyL,
    ),
    free("camera_up", "Move Camera Up"),
    free("camera_down", "Move Camera Down"),
    free("camera_left", "Move Camera Left"),
    free("camera_right", "Move Camera Right"),
    key("zoom_in", "Zoom In", KeyCode::Period),
    key("zoom_out", "Zoom Out", KeyCode::Comma),
    free("target_cursor_up", "Menu/Target Cursor Up"),
    free("target_cursor_down", "Menu/Target Cursor Down"),
    free("target_cursor_left", "Menu/Target Cursor Left"),
    free("target_cursor_right", "Menu/Target Cursor Right"),
    key("confirm", "Confirm", KeyCode::KeyY),
    key("cancel", "Cancel", KeyCode::KeyN),
    key("change_view", "Change View", KeyCode::KeyV),
    key("autorun", "Autorun", KeyCode::KeyR),
    key("heal", "Heal", KeyCode::KeyH),
    key("select_window", "Select Window", KeyCode::KeyF),
    key("main_menu", "Open Main Menu", KeyCode::Minus),
    key("walk_run", "Toggle Walk/Run", KeyCode::KeyZ),
    key("hide_windows", "Hide/Show Window", KeyCode::BracketRight),
    key("screenshot", "Take Screenshot", KeyCode::BracketLeft),
    compact2(key("turn_right", "Turn Right", KeyCode::KeyE)),
    compact2(key("turn_left", "Turn Left", KeyCode::KeyQ)),
];

static COMMANDS: [AssignRow; 29] = [
    key("attack", "Attack", KeyCode::KeyA),
    key("items", "Items", KeyCode::KeyI),
    key("magic", "Magic", KeyCode::KeyM),
    key("abilities", "Abilities", KeyCode::KeyJ),
    key("weapon_skills", "Weapon Skills", KeyCode::KeyW),
    key("pet_commands", "Pet Commands", KeyCode::KeyB),
    key("confirm", "Confirm", KeyCode::KeyY),
    key("cancel", "Cancel", KeyCode::KeyN),
    key("main_menu", "Open Main Menu", KeyCode::Minus),
    key("select_window", "Select Window", KeyCode::KeyF),
    key("hide_windows", "Hide/Show Window", KeyCode::BracketRight),
    key("screenshot", "Take Screenshot", KeyCode::BracketLeft),
    key("walk_run", "Toggle Walk/Run", KeyCode::KeyZ),
    key("zoom_in", "Zoom In", KeyCode::Period),
    key("zoom_out", "Zoom Out", KeyCode::Comma),
    free("ranged_attack", "Ranged Attack"),
    free("call_for_help", "Call For Help"),
    key("equipment", "Equipment", KeyCode::KeyE),
    key("change_view", "Change View", KeyCode::KeyV),
    key("heal", "Heal", KeyCode::KeyH),
    key("check", "Check", KeyCode::KeyC),
    key("chat_say", "Chat: /Say", KeyCode::KeyS),
    key("chat_party", "Chat: /Party", KeyCode::KeyP),
    key("chat_tell", "Chat: /Tell", KeyCode::KeyT),
    key("chat_linkshell", "Chat: /Linkshell", KeyCode::KeyL),
    key("chat_reply", "Chat: /Reply to tell", KeyCode::KeyR),
    key("chat_unity", "Chat: /Unity", KeyCode::KeyU),
    key("chat_linkshell2", "Chat: /Linkshell2", KeyCode::KeyX),
    key("chat_assist", "Chat: /AssistE or /AssistJ", KeyCode::KeyQ),
];

/// The key text between a row's brackets. It covers every key a saved table
/// can hold, which is more than [`assign_label`] now accepts.
fn key_label(key: KeyCode) -> Option<&'static str> {
    const REFUSED: [(KeyCode, &str); 2] = [(KeyCode::Slash, "/"), (KeyCode::Backquote, "`")];
    LETTERS
        .iter()
        .chain(DIGITS.iter())
        .chain(PUNCTUATION.iter())
        .chain(REFUSED.iter())
        .find(|(code, _)| *code == key)
        .map(|(_, label)| *label)
}

/// The text of a key that a row of `list` accepts, `None` for a key that leaves
/// the row unchanged. Both lists take letters and the same punctuation; only
/// Movement takes digits
/// (docs/key-assignment-accepted-keys-observations-20261221.json).
pub fn assign_label(list: AssignList, key: KeyCode) -> Option<&'static str> {
    let digits: &[(KeyCode, &str)] = match list {
        AssignList::Movement => &DIGITS,
        AssignList::Commands => &[],
    };
    LETTERS
        .iter()
        .chain(digits.iter())
        .chain(PUNCTUATION.iter())
        .find(|(code, _)| *code == key)
        .map(|(_, label)| *label)
}

const LETTERS: [(KeyCode, &str); 26] = [
    (KeyCode::KeyA, "A"),
    (KeyCode::KeyB, "B"),
    (KeyCode::KeyC, "C"),
    (KeyCode::KeyD, "D"),
    (KeyCode::KeyE, "E"),
    (KeyCode::KeyF, "F"),
    (KeyCode::KeyG, "G"),
    (KeyCode::KeyH, "H"),
    (KeyCode::KeyI, "I"),
    (KeyCode::KeyJ, "J"),
    (KeyCode::KeyK, "K"),
    (KeyCode::KeyL, "L"),
    (KeyCode::KeyM, "M"),
    (KeyCode::KeyN, "N"),
    (KeyCode::KeyO, "O"),
    (KeyCode::KeyP, "P"),
    (KeyCode::KeyQ, "Q"),
    (KeyCode::KeyR, "R"),
    (KeyCode::KeyS, "S"),
    (KeyCode::KeyT, "T"),
    (KeyCode::KeyU, "U"),
    (KeyCode::KeyV, "V"),
    (KeyCode::KeyW, "W"),
    (KeyCode::KeyX, "X"),
    (KeyCode::KeyY, "Y"),
    (KeyCode::KeyZ, "Z"),
];

const DIGITS: [(KeyCode, &str); 10] = [
    (KeyCode::Digit0, "0"),
    (KeyCode::Digit1, "1"),
    (KeyCode::Digit2, "2"),
    (KeyCode::Digit3, "3"),
    (KeyCode::Digit4, "4"),
    (KeyCode::Digit5, "5"),
    (KeyCode::Digit6, "6"),
    (KeyCode::Digit7, "7"),
    (KeyCode::Digit8, "8"),
    (KeyCode::Digit9, "9"),
];

const PUNCTUATION: [(KeyCode, &str); 9] = [
    (KeyCode::Minus, "-"),
    (KeyCode::Equal, "="),
    (KeyCode::BracketLeft, "["),
    (KeyCode::BracketRight, "]"),
    (KeyCode::Backslash, "\\"),
    (KeyCode::Semicolon, ";"),
    (KeyCode::Quote, "'"),
    (KeyCode::Comma, ","),
    (KeyCode::Period, "."),
];

/// The player's changes to both tables. A row absent here holds its
/// default; a row mapped to `None` was cleared.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyAssignments {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    movement: BTreeMap<String, Option<KeyCode>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    commands: BTreeMap<String, Option<KeyCode>>,
}

/// One of the four Target Cursor rows. Up and Down walk the party list;
/// Left and Right walk every nearby entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetCursorKey {
    Up,
    Down,
    Left,
    Right,
}

impl KeyAssignments {
    /// Whether every row holds its default.
    pub fn is_default(&self) -> bool {
        self.movement.is_empty() && self.commands.is_empty()
    }

    /// Returns both tables to their defaults.
    pub fn reset(&mut self) {
        self.movement.clear();
        self.commands.clear();
    }

    fn table(&self, list: AssignList) -> &BTreeMap<String, Option<KeyCode>> {
        match list {
            AssignList::Movement => &self.movement,
            AssignList::Commands => &self.commands,
        }
    }

    fn table_mut(&mut self, list: AssignList) -> &mut BTreeMap<String, Option<KeyCode>> {
        match list {
            AssignList::Movement => &mut self.movement,
            AssignList::Commands => &mut self.commands,
        }
    }

    /// The key a row holds now.
    pub fn key(&self, list: AssignList, row: &AssignRow) -> Option<KeyCode> {
        self.table(list).get(row.id).copied().unwrap_or(row.default)
    }

    /// Which Target Cursor row a bound key holds. The reference moved its
    /// `<st>` cursor with these keys and not with the arrows
    /// (docs/st-cursor-keys-reference-observation-implement-08ef-w9-20261218.md).
    pub fn target_cursor_key(&self, key: &bevy::input::keyboard::Key) -> Option<TargetCursorKey> {
        let code = super::nav_keycode_for(key)?;
        [
            ("target_cursor_down", TargetCursorKey::Down),
            ("target_cursor_right", TargetCursorKey::Right),
            ("target_cursor_up", TargetCursorKey::Up),
            ("target_cursor_left", TargetCursorKey::Left),
        ]
        .into_iter()
        .find(|(id, _)| {
            AssignList::Movement
                .all_rows()
                .iter()
                .any(|row| row.id == *id && self.key(AssignList::Movement, row) == Some(code))
        })
        .map(|(_, which)| which)
    }

    /// The text a row's key column shows: the key in brackets, or blank
    /// brackets when the row holds no key.
    pub fn key_text(&self, list: AssignList, row: &AssignRow) -> String {
        let label = self.key(list, row).and_then(key_label).unwrap_or(" ");
        format!("[{label}]")
    }

    /// Applies a key press on `row`. Returns false, changing nothing, when the
    /// key cannot be assigned. Rows that the keyboard size hides still give up
    /// the key; the reference was not observed in that case.
    pub fn press(&mut self, list: AssignList, row: &AssignRow, pressed: KeyCode) -> bool {
        if assign_label(list, pressed).is_none() {
            return false;
        }
        if self.key(list, row) == Some(pressed) {
            self.set(list, row, None);
            return true;
        }
        for other in list.all_rows() {
            if other.id != row.id && self.key(list, other) == Some(pressed) {
                self.set(list, other, None);
            }
        }
        self.set(list, row, Some(pressed));
        true
    }

    fn set(&mut self, list: AssignList, row: &AssignRow, key: Option<KeyCode>) {
        let table = self.table_mut(list);
        if key == row.default {
            table.remove(row.id);
        } else {
            table.insert(row.id.to_string(), key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(list: AssignList, preset: Preset) -> Vec<&'static str> {
        list.rows(preset).map(|row| row.label).collect()
    }

    fn keys(list: AssignList, preset: Preset) -> Vec<String> {
        let table = KeyAssignments::default();
        list.rows(preset)
            .map(|row| table.key_text(list, row))
            .collect()
    }

    #[test]
    fn bound_target_cursor_keys_step_the_sub_target_cursor() {
        use bevy::input::keyboard::Key;
        let mut table = KeyAssignments::default();
        let m = Key::Character("m".into());
        let b = Key::Character("b".into());
        assert_eq!(table.target_cursor_key(&m), None);
        let row = |id: &str| {
            AssignList::Movement
                .all_rows()
                .iter()
                .find(|row| row.id == id)
                .unwrap()
        };
        assert!(table.press(
            AssignList::Movement,
            row("target_cursor_right"),
            KeyCode::KeyM
        ));
        assert!(table.press(
            AssignList::Movement,
            row("target_cursor_left"),
            KeyCode::KeyB
        ));
        assert_eq!(table.target_cursor_key(&m), Some(TargetCursorKey::Right));
        assert_eq!(table.target_cursor_key(&b), Some(TargetCursorKey::Left));
    }

    #[test]
    fn movement_lists_the_reference_rows_per_keyboard_size() {
        let compact2 = labels(AssignList::Movement, Preset::Compact2);
        assert_eq!(compact2.len(), 30);
        assert_eq!(
            compact2[..4],
            ["Move Up", "Move Down", "Move Left", "Move Right"]
        );
        assert_eq!(compact2[13], "Zoom Out");
        assert_eq!(compact2[14], "Menu/Target Cursor Up");
        assert_eq!(compact2[27], "Take Screenshot");
        assert_eq!(compact2[28..], ["Turn Right", "Turn Left"]);
        for preset in [Preset::Standard, Preset::Compact1] {
            let rows = labels(AssignList::Movement, preset);
            assert_eq!(rows.len(), 28, "{preset:?}");
            assert_eq!(rows[..], compact2[..28]);
        }
        assert_eq!(
            keys(AssignList::Movement, Preset::Compact2)[..14],
            [
                "[W]", "[S]", "[A]", "[D]", "[I]", "[K]", "[J]", "[L]", "[ ]", "[ ]", "[ ]", "[ ]",
                "[.]", "[,]"
            ]
        );
        assert_eq!(
            keys(AssignList::Movement, Preset::Compact2)[18..],
            ["[Y]", "[N]", "[V]", "[R]", "[H]", "[F]", "[-]", "[Z]", "[]]", "[[]", "[E]", "[Q]"]
        );
    }

    #[test]
    fn commands_lists_the_same_rows_at_every_size() {
        let rows = labels(AssignList::Commands, Preset::Standard);
        assert_eq!(rows.len(), 29);
        assert_eq!(rows[0], "Attack");
        assert_eq!(rows[14], "Zoom Out");
        assert_eq!(rows[15], "Ranged Attack");
        assert_eq!(rows[28], "Chat: /AssistE or /AssistJ");
        assert_eq!(rows, labels(AssignList::Commands, Preset::Compact2));
        let keys = keys(AssignList::Commands, Preset::Compact1);
        assert_eq!(keys[..3], ["[A]", "[I]", "[M]"]);
        assert_eq!(keys[15..18], ["[ ]", "[ ]", "[E]"]);
        assert_eq!(keys[28], "[Q]");
    }

    #[test]
    fn row_ids_are_unique_per_list() {
        for list in [AssignList::Movement, AssignList::Commands] {
            let mut ids: Vec<_> = list.all_rows().iter().map(|row| row.id).collect();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), list.all_rows().len(), "{list:?}");
        }
    }

    fn movement(id: &str) -> &'static AssignRow {
        MOVEMENT.iter().find(|row| row.id == id).unwrap()
    }

    #[test]
    fn the_rows_own_key_clears_it_and_assigns_it_back() {
        let mut table = KeyAssignments::default();
        let turn_left = movement("turn_left");
        assert!(table.press(AssignList::Movement, turn_left, KeyCode::KeyQ));
        assert_eq!(table.key_text(AssignList::Movement, turn_left), "[ ]");
        assert!(!table.is_default());
        assert!(table.press(AssignList::Movement, turn_left, KeyCode::KeyQ));
        assert_eq!(table.key_text(AssignList::Movement, turn_left), "[Q]");
        assert!(
            table.is_default(),
            "a row back at its default saves nothing"
        );
    }

    #[test]
    fn a_key_moves_from_the_row_that_held_it() {
        let mut table = KeyAssignments::default();
        let (right, left) = (movement("turn_right"), movement("turn_left"));
        table.press(AssignList::Movement, right, KeyCode::KeyQ);
        assert_eq!(table.key(AssignList::Movement, right), Some(KeyCode::KeyQ));
        assert_eq!(table.key(AssignList::Movement, left), None);
        let holders = MOVEMENT
            .iter()
            .filter(|row| table.key(AssignList::Movement, row) == Some(KeyCode::KeyE))
            .count();
        assert_eq!(holders, 0, "E is left unbound");
    }

    #[test]
    fn the_lists_are_independent() {
        let mut table = KeyAssignments::default();
        let zoom_out = COMMANDS.iter().find(|row| row.id == "zoom_out").unwrap();
        table.press(AssignList::Commands, zoom_out, KeyCode::Comma);
        assert_eq!(table.key(AssignList::Commands, zoom_out), None);
        assert_eq!(
            table.key(AssignList::Movement, movement("zoom_out")),
            Some(KeyCode::Comma)
        );
    }

    #[test]
    fn navigation_keys_are_not_assignable() {
        let mut table = KeyAssignments::default();
        let row = movement("camera_up");
        for key in [
            KeyCode::Enter,
            KeyCode::Escape,
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
        ] {
            assert!(!table.press(AssignList::Movement, row, key));
        }
    }

    #[test]
    fn each_list_takes_the_keys_the_reference_takes() {
        const DIGIT_KEYS: [KeyCode; 10] = [
            KeyCode::Digit0,
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
        ];
        let punctuation = [
            KeyCode::Minus,
            KeyCode::Equal,
            KeyCode::BracketLeft,
            KeyCode::BracketRight,
            KeyCode::Backslash,
            KeyCode::Semicolon,
            KeyCode::Quote,
            KeyCode::Comma,
            KeyCode::Period,
        ];
        for list in [AssignList::Movement, AssignList::Commands] {
            for key in [KeyCode::Slash, KeyCode::Backquote, KeyCode::Insert] {
                assert_eq!(assign_label(list, key), None, "{list:?} {key:?}");
            }
            for key in punctuation {
                assert!(assign_label(list, key).is_some(), "{list:?} {key:?}");
            }
        }
        for key in DIGIT_KEYS {
            assert!(assign_label(AssignList::Movement, key).is_some());
            assert_eq!(assign_label(AssignList::Commands, key), None);
        }
        let mut table = KeyAssignments::default();
        let row = movement("camera_up");
        assert!(table.press(AssignList::Movement, row, KeyCode::Digit1));
        assert_eq!(table.key_text(AssignList::Movement, row), "[1]");
    }

    #[test]
    fn reset_restores_both_lists_and_serializes_only_changes() {
        let mut table = KeyAssignments::default();
        assert_eq!(serde_json::to_string(&table).unwrap(), "{}");
        table.press(AssignList::Movement, movement("camera_up"), KeyCode::KeyP);
        let ranged = &COMMANDS[15];
        table.press(AssignList::Commands, ranged, KeyCode::KeyG);
        let json = serde_json::to_string(&table).unwrap();
        let back: KeyAssignments = serde_json::from_str(&json).unwrap();
        assert_eq!(back, table);
        table.reset();
        assert!(table.is_default());
        assert_eq!(table.key(AssignList::Commands, ranged), None);
    }
}
