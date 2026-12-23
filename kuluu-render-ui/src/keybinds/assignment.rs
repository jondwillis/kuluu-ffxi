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
//! In play (docs/key-assignment-effect-observations-20261223.json), Movement
//! rows act under Compact 1 and Compact 2 only, and Commands rows move the
//! Ctrl and Alt chords at every keyboard size.
//!
//! The tables hold only differences from the defaults, so a reset table
//! saves nothing.

use std::collections::BTreeMap;

use bevy::input::keyboard::KeyCode;
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

use super::{Action, Bindings, Modifiers, Preset};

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

    /// Moves the keys of a preset's `bindings` to the saved rows. A row at
    /// its default changes nothing.
    pub fn apply(&self, preset: Preset, bindings: &mut Bindings) {
        if preset != Preset::Standard {
            for row in self.changed(AssignList::Movement) {
                let to = self.key(AssignList::Movement, row);
                for &action in movement_actions(row.id) {
                    match row.default {
                        Some(from) => {
                            bindings.move_binds(action, from, to, |mods| *mods == Modifiers::NONE)
                        }
                        None => {
                            if let Some(key) = to {
                                bindings.add_key(action, key);
                            }
                        }
                    }
                }
            }
        }
        for row in self.changed(AssignList::Commands) {
            let to = self.key(AssignList::Commands, row);
            for &action in command_actions(row.id) {
                match row.default {
                    Some(from) => {
                        bindings.move_binds(action, from, to, |mods| *mods != Modifiers::NONE)
                    }
                    None => {
                        if let Some(key) = to {
                            bindings.add_chords(action, key);
                        }
                    }
                }
            }
        }
    }

    fn changed(&self, list: AssignList) -> impl Iterator<Item = &'static AssignRow> + '_ {
        list.all_rows()
            .iter()
            .filter(move |row| self.table(list).contains_key(row.id))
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

/// The actions a Movement row's key drives in play. The Target Cursor rows are
/// read through [`KeyAssignments::target_cursor_key`] instead.
fn movement_actions(id: &str) -> &'static [Action] {
    match id {
        "move_up" => &[Action::MoveForward],
        "move_down" => &[Action::MoveBackward],
        "move_left" => &[Action::TurnLeft],
        "move_right" => &[Action::TurnRight],
        "turn_left" => &[Action::RotateLeft],
        "turn_right" => &[Action::RotateRight],
        "cursor_camera_up" => &[Action::CameraPitchUp, Action::NavUp],
        "cursor_camera_down" => &[Action::CameraPitchDown, Action::NavDown],
        "cursor_camera_left" => &[Action::CameraYawLeft, Action::NavLeft],
        "cursor_camera_right" => &[Action::CameraYawRight, Action::NavRight],
        "camera_up" => &[Action::CameraPitchUp],
        "camera_down" => &[Action::CameraPitchDown],
        "camera_left" => &[Action::CameraYawLeft],
        "camera_right" => &[Action::CameraYawRight],
        "zoom_in" => &[Action::CameraZoomIn],
        "zoom_out" => &[Action::CameraZoomOut],
        "confirm" => &[Action::ConfirmAction, Action::NavConfirm],
        "cancel" => &[Action::NavCancel],
        "change_view" => &[Action::ToggleFirstPerson],
        "autorun" => &[Action::ToggleAutorun],
        "heal" => &[Action::Heal],
        "select_window" => &[Action::SelectActiveWindow],
        "main_menu" => &[Action::OpenMenu],
        "walk_run" => &[Action::ToggleWalk],
        "hide_windows" => &[Action::ToggleHud],
        "screenshot" => &[Action::Screenshot],
        _ => &[],
    }
}

/// The chord actions a Commands row's letter drives with Ctrl or Alt held.
/// An unbound row has no chord until a key is assigned to it.
fn command_actions(id: &str) -> &'static [Action] {
    match id {
        "attack" => &[Action::ChordAttack],
        "items" => &[Action::OpenItems],
        "magic" => &[Action::OpenMagic],
        "abilities" => &[Action::OpenAbilities],
        "weapon_skills" => &[Action::OpenWeaponSkills],
        "pet_commands" => &[Action::OpenPetCommands],
        "confirm" => &[Action::ChordTargetNpc, Action::NavConfirm],
        "cancel" => &[Action::NavCancel],
        "select_window" => &[Action::ChordLogWindow],
        "equipment" => &[Action::OpenEquipment],
        "change_view" => &[Action::ChordFirstPerson],
        "heal" => &[Action::ChordHeal],
        "check" => &[Action::ChordCheck],
        "main_menu" => &[Action::OpenMenu],
        "hide_windows" => &[Action::ToggleHud],
        "screenshot" => &[Action::Screenshot],
        "walk_run" => &[Action::ToggleWalk],
        "zoom_in" => &[Action::CameraZoomIn],
        "zoom_out" => &[Action::CameraZoomOut],
        "ranged_attack" => &[Action::ChordRangedAttack],
        "call_for_help" => &[Action::ChordCallForHelp],
        "chat_say" => &[Action::ChatSay],
        "chat_party" => &[Action::ChatParty],
        "chat_tell" => &[Action::ChatTell],
        "chat_linkshell" => &[Action::ChatLinkshell],
        "chat_reply" => &[Action::ChatReply],
        "chat_unity" => &[Action::ChatUnity],
        "chat_linkshell2" => &[Action::ChatLinkshell2],
        "chat_assist" => &[Action::ChatAssist],
        _ => &[],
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

    fn assigned(list: AssignList, id: &str, key: KeyCode) -> KeyAssignments {
        let mut table = KeyAssignments::default();
        let row = list.all_rows().iter().find(|row| row.id == id).unwrap();
        assert!(table.press(list, row, key));
        table
    }

    fn applied(table: &KeyAssignments, preset: Preset) -> Bindings {
        let mut bindings = preset.bindings();
        table.apply(preset, &mut bindings);
        bindings
    }

    fn holds(bindings: &Bindings, action: Action, key: KeyCode) -> bool {
        bindings.matches_keycode(action, key)
    }

    #[test]
    fn a_movement_row_moves_its_key_under_the_compact_sizes_only() {
        let table = assigned(AssignList::Movement, "move_up", KeyCode::KeyO);
        for preset in [Preset::Compact1, Preset::Compact2, Preset::Custom] {
            let bindings = applied(&table, preset);
            assert!(holds(&bindings, Action::MoveForward, KeyCode::KeyO));
            assert!(!holds(&bindings, Action::MoveForward, KeyCode::KeyW));
            assert!(holds(&bindings, Action::MoveForward, KeyCode::Numpad8));
        }
        let full = applied(&table, Preset::Standard);
        assert!(!holds(&full, Action::MoveForward, KeyCode::KeyO));
    }

    #[test]
    fn a_free_row_adds_a_key_and_a_taken_key_leaves_its_row() {
        let table = assigned(AssignList::Movement, "camera_up", KeyCode::KeyP);
        let bindings = applied(&table, Preset::Compact1);
        for key in [KeyCode::KeyP, KeyCode::KeyI, KeyCode::ArrowUp] {
            assert!(holds(&bindings, Action::CameraPitchUp, key), "{key:?}");
        }

        let mut keys = bevy::input::ButtonInput::default();
        keys.press(KeyCode::KeyP);
        assert!(bindings.pressed_with_ctrl_alt(Action::CameraPitchUp, &keys));

        let table = assigned(AssignList::Movement, "move_up", KeyCode::KeyQ);
        let bindings = applied(&table, Preset::Compact2);
        assert!(holds(&bindings, Action::MoveForward, KeyCode::KeyQ));
        assert_eq!(bindings.get(Action::RotateLeft), None);
    }

    #[test]
    fn a_commands_row_moves_both_chords_at_every_size() {
        let table = assigned(AssignList::Commands, "items", KeyCode::KeyG);
        for preset in Preset::ALL {
            let bindings = applied(&table, *preset);
            for held in [KeyCode::ControlLeft, KeyCode::AltLeft] {
                let mut keys = bevy::input::ButtonInput::default();
                keys.press(held);
                keys.press(KeyCode::KeyG);
                assert!(
                    bindings.just_pressed(Action::OpenItems, &keys),
                    "{preset:?}"
                );
                let mut keys = bevy::input::ButtonInput::default();
                keys.press(held);
                keys.press(KeyCode::KeyI);
                assert!(
                    !bindings.just_pressed(Action::OpenItems, &keys),
                    "{preset:?}"
                );
            }
        }
    }

    fn chord(held: KeyCode, key: KeyCode) -> bevy::input::ButtonInput<KeyCode> {
        let mut keys = bevy::input::ButtonInput::default();
        keys.press(held);
        keys.press(key);
        keys
    }

    #[test]
    fn every_commands_row_has_a_chord_once_it_holds_a_key() {
        // Cancel answers through its bare key and the logical chords.
        for row in COMMANDS.iter().filter(|row| row.id != "cancel") {
            let actions = command_actions(row.id);
            assert!(!actions.is_empty(), "{}", row.id);
            let table = match row.default {
                Some(_) => KeyAssignments::default(),
                None => assigned(AssignList::Commands, row.id, KeyCode::KeyG),
            };
            let key = table.key(AssignList::Commands, row).unwrap();
            for preset in Preset::ALL {
                let bindings = applied(&table, *preset);
                for held in [KeyCode::ControlLeft, KeyCode::AltLeft] {
                    assert!(
                        bindings.just_pressed(actions[0], &chord(held, key)),
                        "{} {preset:?}",
                        row.id
                    );
                }
            }
        }
    }

    #[test]
    fn a_moved_menu_chord_leaves_the_bare_key_of_the_compact_sizes() {
        let table = assigned(AssignList::Commands, "main_menu", KeyCode::KeyG);
        let bindings = applied(&table, Preset::Compact1);
        assert!(holds(&bindings, Action::OpenMenu, KeyCode::Minus));
        let moved = chord(KeyCode::ControlLeft, KeyCode::KeyG);
        assert!(bindings.just_pressed(Action::OpenMenu, &moved));
        let old = chord(KeyCode::ControlLeft, KeyCode::Minus);
        assert!(!bindings.just_pressed(Action::OpenMenu, &old));
    }

    #[test]
    fn default_tables_change_no_binding() {
        for preset in Preset::ALL {
            let bindings = applied(&KeyAssignments::default(), *preset);
            assert!(bindings.iter().eq(preset.bindings().iter()));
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
