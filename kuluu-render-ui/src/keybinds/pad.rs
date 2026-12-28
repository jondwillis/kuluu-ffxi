use std::collections::BTreeMap;

use bevy::input::gamepad::GamepadButton;
use bevy::prelude::Resource;

/// Retail's gamepad model binds physical buttons to game FUNCTIONS (the
/// 27-slot `padsin000` registry table written by FFXiPadConfig.exe), not to
/// keys. These are the digital slots of that table; the movement/camera/menu
/// axis groups (slots 13-24) are fixed to the sticks and d-pad.
/// Slot numbers per docs.ashitaxi.com/usage/configurations/.
#[derive(
    Debug, Clone, Copy, Eq, PartialEq, Hash, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum PadAction {
    /// Slot 0: toggle auto-run.
    Autorun,
    /// Slot 1: toggle CTRL macro bar.
    CtrlMacroBar,
    /// Slot 2: toggle first/third person view.
    ViewToggle,
    /// Slot 3: toggle ALT macro bar.
    AltMacroBar,
    /// Slot 4: toggle /heal with no target, lock-on with one.
    HealLock,
    /// Slot 5: cancel.
    Cancel,
    /// Slot 6: main menu.
    MainMenu,
    /// Slot 7: select / confirm.
    Confirm,
    /// Slot 8: select active window.
    ActiveWindow,
    /// Slot 9: toggle menu/window visibility.
    HideWindows,
    /// Slot 12: toggle logout window: the "Log out?" question.
    Logout,
    /// Slot 25, function code 12: opens the software keyboard, and takes a
    /// screenshot while the windows are hidden
    /// (docs/software-keyboard-research-20261202.md s2).
    Screenshot,
    /// Kuluu extension (no retail slot): open the chat input line. Unbound by
    /// default.
    OpenChat,
    /// Target the nearest NPC. Unbound by default.
    TargetNearbyNpc,
}

/// Below this deflection a stick reads as centered. Radial, with the live
/// range renormalized to 0..1 past it. Lower than the old digital-synthesis
/// threshold (0.35): an analog axis only drifts a little phantom walk at rest
/// rather than a full held key, so it needs less margin over Deck stick drift.
pub const STICK_DEADZONE_DEFAULT: f32 = 0.20;

#[derive(Resource, Debug, Clone, PartialEq)]
pub struct PadBindings {
    map: BTreeMap<PadAction, GamepadButton>,
    pub stick_deadzone: f32,
    pub invert_camera_y: bool,
}

impl Default for PadBindings {
    fn default() -> Self {
        Self::retail()
    }
}

impl PadBindings {
    /// The canonical retail layout: `padsin000` Pattern E (the XInput preset
    /// added Nov 10 2015, identical in role to the PS2 defaults), expressed in
    /// Bevy's Xbox-logical button names.
    pub fn retail() -> Self {
        let map = BTreeMap::from([
            (PadAction::Confirm, GamepadButton::South),
            (PadAction::Cancel, GamepadButton::East),
            (PadAction::MainMenu, GamepadButton::West),
            (PadAction::ActiveWindow, GamepadButton::North),
            (PadAction::Autorun, GamepadButton::LeftTrigger),
            (PadAction::CtrlMacroBar, GamepadButton::LeftTrigger2),
            (PadAction::AltMacroBar, GamepadButton::RightTrigger2),
            (PadAction::HealLock, GamepadButton::LeftThumb),
            (PadAction::ViewToggle, GamepadButton::RightThumb),
            (PadAction::HideWindows, GamepadButton::Select),
            (PadAction::Logout, GamepadButton::Start),
            (PadAction::Screenshot, GamepadButton::RightTrigger),
        ]);
        Self {
            map,
            stick_deadzone: STICK_DEADZONE_DEFAULT,
            invert_camera_y: false,
        }
    }

    pub fn button(&self, action: PadAction) -> Option<GamepadButton> {
        self.map.get(&action).copied()
    }

    pub fn set(&mut self, action: PadAction, button: Option<GamepadButton>) {
        match button {
            Some(b) => {
                self.map.insert(action, b);
            }
            None => {
                self.map.remove(&action);
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (PadAction, GamepadButton)> + '_ {
        self.map.iter().map(|(a, b)| (*a, *b))
    }
}

/// The buttons a function can take, with the reference's names. The d-pad is left to the menu
/// directions and the guide button to the platform.
pub const ASSIGNABLE_PAD_BUTTONS: [(GamepadButton, &str); 14] = [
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

/// The name of `button` on screen. A button that no function can take has none of its own.
pub fn pad_button_label(button: GamepadButton) -> &'static str {
    ASSIGNABLE_PAD_BUTTONS
        .iter()
        .find(|(named, _)| *named == button)
        .map_or("Button", |(_, name)| name)
}

/// The reference's dead zone for both sticks: an axis under 42 of its 127
/// steps reads as zero (docs/virtual-gamepad-trial-route-20261202.md).
const AXIAL_STICK_DEAD_STEPS: f32 = 42.0;
const AXIAL_STICK_STEPS: f32 = 127.0;

/// A stick as the reference reads it in the world: each axis has its own dead
/// zone, keeps its deflection without renormalisation and has no diagonal
/// limit. A `deadzone` above the reference's widens both axes' dead zones.
pub fn apply_axial_stick_deadzone(v: bevy::math::Vec2, deadzone: f32) -> bevy::math::Vec2 {
    let dead = (deadzone * AXIAL_STICK_STEPS).max(AXIAL_STICK_DEAD_STEPS);
    let axis = |a: f32| {
        let steps = a.clamp(-1.0, 1.0) * AXIAL_STICK_STEPS;
        if steps.abs() < dead {
            0.0
        } else {
            steps.trunc() / (AXIAL_STICK_STEPS + 1.0)
        }
    };
    bevy::math::Vec2::new(axis(v.x), axis(v.y))
}

/// Menu navigation's radial deadzone with the live range renormalized: full deflection still
/// reaches magnitude 1.0 and direction is preserved.
pub fn apply_stick_deadzone(v: bevy::math::Vec2, deadzone: f32) -> bevy::math::Vec2 {
    let mag = v.length();
    if mag <= deadzone {
        return bevy::math::Vec2::ZERO;
    }
    let scaled = ((mag - deadzone) / (1.0 - deadzone)).min(1.0);
    v * (scaled / mag)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Vec2;

    #[test]
    fn retail_default_pins_pattern_e_layout() {
        let b = PadBindings::retail();
        assert_eq!(b.button(PadAction::Confirm), Some(GamepadButton::South));
        assert_eq!(b.button(PadAction::Cancel), Some(GamepadButton::East));
        assert_eq!(b.button(PadAction::MainMenu), Some(GamepadButton::West));
        assert_eq!(
            b.button(PadAction::ActiveWindow),
            Some(GamepadButton::North)
        );
        assert_eq!(
            b.button(PadAction::Autorun),
            Some(GamepadButton::LeftTrigger)
        );
        assert_eq!(
            b.button(PadAction::Screenshot),
            Some(GamepadButton::RightTrigger)
        );
        assert_eq!(
            b.button(PadAction::CtrlMacroBar),
            Some(GamepadButton::LeftTrigger2)
        );
        assert_eq!(
            b.button(PadAction::AltMacroBar),
            Some(GamepadButton::RightTrigger2)
        );
        assert_eq!(
            b.button(PadAction::HealLock),
            Some(GamepadButton::LeftThumb)
        );
        assert_eq!(
            b.button(PadAction::ViewToggle),
            Some(GamepadButton::RightThumb)
        );
        assert_eq!(
            b.button(PadAction::HideWindows),
            Some(GamepadButton::Select)
        );
        assert_eq!(b.button(PadAction::Logout), Some(GamepadButton::Start));
        assert_eq!(b.button(PadAction::OpenChat), None);
        assert_eq!(b.stick_deadzone, STICK_DEADZONE_DEFAULT);
        assert!(!b.invert_camera_y);
    }

    #[test]
    fn deadzone_zeroes_inside_and_renormalizes_outside() {
        let dz = 0.2;
        assert_eq!(apply_stick_deadzone(Vec2::new(0.1, 0.1), dz), Vec2::ZERO);
        assert_eq!(apply_stick_deadzone(Vec2::ZERO, dz), Vec2::ZERO);

        let full = apply_stick_deadzone(Vec2::new(1.0, 0.0), dz);
        assert!((full.length() - 1.0).abs() < 1e-6, "got {full:?}");

        let half = apply_stick_deadzone(Vec2::new(0.6, 0.0), dz);
        assert!((half.x - 0.5).abs() < 1e-6, "got {half:?}");
        assert_eq!(half.y, 0.0);

        let diag = apply_stick_deadzone(Vec2::new(0.5, 0.5), dz);
        assert!(
            (diag.x - diag.y).abs() < 1e-6,
            "direction preserved: {diag:?}"
        );
    }

    #[test]
    fn set_none_unbinds() {
        let mut b = PadBindings::retail();
        b.set(PadAction::AltMacroBar, None);
        assert_eq!(b.button(PadAction::AltMacroBar), None);
        b.set(PadAction::OpenChat, Some(GamepadButton::RightTrigger2));
        assert_eq!(
            b.button(PadAction::OpenChat),
            Some(GamepadButton::RightTrigger2)
        );
    }

    #[test]
    fn axial_stick_is_linear_and_unlimited() {
        let dz = STICK_DEADZONE_DEFAULT;
        for v in [0.25, 0.30, 0.33] {
            assert_eq!(apply_axial_stick_deadzone(Vec2::splat(v), dz), Vec2::ZERO);
        }
        let low = apply_axial_stick_deadzone(Vec2::new(0.35, -0.40), dz);
        assert!((low - Vec2::new(44.0, -50.0) / 128.0).abs().max_element() < 1e-6);
        let full = apply_axial_stick_deadzone(Vec2::ONE, dz);
        assert_eq!(full, Vec2::splat(127.0 / 128.0));
        assert_eq!(
            apply_axial_stick_deadzone(Vec2::new(0.5, 1.0), 0.6),
            Vec2::new(0.0, 127.0 / 128.0)
        );
    }
}
