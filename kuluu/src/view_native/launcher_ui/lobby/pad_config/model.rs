//! The button-assignment window's rows, what each key does and how a button is assigned.

use bevy::input::gamepad::GamepadButton;
use bevy::prelude::*;
use kuluu_render::{PadAction, PadBindings};

use super::super::input::LobbyKey;

/// One row of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PadRow {
    /// A pad function the player can give another button.
    Function(PadAction, &'static str),
    /// The reference's Map row. No map action exists to bind, so it takes no button.
    Map,
    /// A menu direction, which the d-pad always drives.
    Direction(&'static str, &'static str),
}

/// The reference's rows under "Buttons", top to bottom.
pub(super) const BUTTON_ROWS: [PadRow; 14] = [
    PadRow::Function(PadAction::Confirm, "Select / Confirm"),
    PadRow::Function(PadAction::Cancel, "Cancel"),
    PadRow::Function(PadAction::ActiveWindow, "Active Window"),
    PadRow::Function(PadAction::MainMenu, "Main Menu"),
    PadRow::Function(PadAction::Autorun, "Autorun"),
    PadRow::Function(PadAction::CtrlMacroBar, "Macro Palette (Ctrl)"),
    PadRow::Function(PadAction::AltMacroBar, "Macro Palette (Alt)"),
    PadRow::Function(PadAction::HealLock, "Heal / Lock Target"),
    PadRow::Function(PadAction::ViewToggle, "Change View"),
    PadRow::Function(PadAction::TargetNearbyNpc, "Target Nearby NPC"),
    PadRow::Map,
    PadRow::Function(PadAction::HideWindows, "Hide Menus"),
    PadRow::Function(PadAction::Logout, "Logout"),
    PadRow::Function(PadAction::Screenshot, "Soft Keyboard"),
];

/// The reference's rows under "Menu Directions".
pub(super) const DIRECTION_ROWS: [PadRow; 4] = [
    PadRow::Direction("Up", "D-Pad Up"),
    PadRow::Direction("Down", "D-Pad Down"),
    PadRow::Direction("Left", "D-Pad Left"),
    PadRow::Direction("Right", "D-Pad Right"),
];

const ROW_COUNT: usize = BUTTON_ROWS.len() + DIRECTION_ROWS.len();

pub(super) fn row_at(index: usize) -> PadRow {
    BUTTON_ROWS
        .into_iter()
        .chain(DIRECTION_ROWS)
        .nth(index)
        .unwrap_or(PadRow::Map)
}

/// The buttons a function can take, with the reference's names. The d-pad is left to the menu
/// directions and the guide button to the platform.
pub(super) const ASSIGNABLE: [(GamepadButton, &str); 14] = [
    (GamepadButton::South, "A"),
    (GamepadButton::East, "B"),
    (GamepadButton::North, "Y"),
    (GamepadButton::West, "X"),
    (GamepadButton::C, "C"),
    (GamepadButton::Z, "Z"),
    (GamepadButton::LeftTrigger, "LB"),
    (GamepadButton::LeftTrigger2, "LT"),
    (GamepadButton::RightTrigger, "RB"),
    (GamepadButton::RightTrigger2, "RT"),
    (GamepadButton::LeftThumb, "L Stick"),
    (GamepadButton::RightThumb, "R Stick"),
    (GamepadButton::Select, "Back"),
    (GamepadButton::Start, "Start"),
];

/// What the value column of a row shows.
pub(super) fn value_text(row: PadRow, bindings: &PadBindings) -> String {
    match row {
        PadRow::Function(action, _) => match bindings.button(action) {
            None => "None".to_owned(),
            Some(button) => ASSIGNABLE
                .iter()
                .find(|(named, _)| *named == button)
                .map_or_else(|| format!("{button:?}"), |(_, name)| (*name).to_owned()),
        },
        PadRow::Map => "None".to_owned(),
        PadRow::Direction(_, button) => button.to_owned(),
    }
}

/// Gives `button` to `action`. A function that held it takes `action`'s old button in exchange,
/// so one button never drives two functions.
pub(super) fn assign(bindings: &mut PadBindings, action: PadAction, button: GamepadButton) {
    let previous = bindings.button(action);
    let holders: Vec<PadAction> = bindings
        .iter()
        .filter(|&(holder, held)| held == button && holder != action)
        .map(|(holder, _)| holder)
        .collect();
    for holder in holders {
        bindings.set(holder, previous);
    }
    bindings.set(action, Some(button));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PadConfigEvent {
    None,
    Close,
}

/// The cursor of the open window.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct PadCursor {
    pub row: usize,
    /// Confirm asked for a button, and the next pad press assigns it.
    pub capturing: bool,
}

impl PadCursor {
    /// Applies one key. Up and Down stop at the ends. While a row waits for a button, only
    /// Cancel acts, and it keeps the old button.
    pub(super) fn apply(&mut self, key: LobbyKey) -> PadConfigEvent {
        if self.capturing {
            if key == LobbyKey::Cancel {
                self.capturing = false;
            }
            return PadConfigEvent::None;
        }
        match key {
            LobbyKey::Up => self.row = self.row.saturating_sub(1),
            LobbyKey::Down => self.row = (self.row + 1).min(ROW_COUNT - 1),
            LobbyKey::Confirm => {
                self.capturing = matches!(row_at(self.row), PadRow::Function(..));
            }
            LobbyKey::Cancel => return PadConfigEvent::Close,
            LobbyKey::Left | LobbyKey::Right => {}
        }
        PadConfigEvent::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_retail_layout_reads_as_the_reference_names_it() {
        let bindings = PadBindings::retail();
        let values: Vec<String> = BUTTON_ROWS
            .iter()
            .map(|&row| value_text(row, &bindings))
            .collect();
        assert_eq!(
            values,
            [
                "A", "B", "Y", "X", "LB", "LT", "RT", "L Stick", "R Stick", "None", "None", "Back",
                "Start", "RB",
            ]
        );
    }

    #[test]
    fn a_taken_button_is_exchanged() {
        let mut bindings = PadBindings::retail();
        assign(&mut bindings, PadAction::Confirm, GamepadButton::East);
        assert_eq!(
            bindings.button(PadAction::Confirm),
            Some(GamepadButton::East)
        );
        assert_eq!(
            bindings.button(PadAction::Cancel),
            Some(GamepadButton::South)
        );
        assign(
            &mut bindings,
            PadAction::TargetNearbyNpc,
            GamepadButton::West,
        );
        assert_eq!(bindings.button(PadAction::MainMenu), None);
    }

    #[test]
    fn only_a_function_row_asks_for_a_button() {
        let mut cursor = PadCursor::default();
        assert_eq!(cursor.apply(LobbyKey::Confirm), PadConfigEvent::None);
        assert!(cursor.capturing);
        cursor.apply(LobbyKey::Down);
        assert_eq!(cursor.row, 0);
        assert_eq!(cursor.apply(LobbyKey::Cancel), PadConfigEvent::None);
        assert!(!cursor.capturing);
        for _ in 0..ROW_COUNT {
            cursor.apply(LobbyKey::Down);
        }
        assert_eq!(cursor.row, ROW_COUNT - 1);
        cursor.apply(LobbyKey::Confirm);
        assert!(!cursor.capturing);
        assert_eq!(cursor.apply(LobbyKey::Cancel), PadConfigEvent::Close);
    }
}
