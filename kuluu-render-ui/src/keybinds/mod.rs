use std::collections::BTreeMap;

use bevy::input::keyboard::{Key, KeyCode};
use bevy::input::ButtonInput;
use bevy::prelude::Resource;

pub mod assignment;
pub mod pad;
pub mod presets;

pub use assignment::{AssignList, AssignRow, KeyAssignments, TargetCursorKey};
pub use pad::{pad_button_label, PadAction, PadBindings, ASSIGNABLE_PAD_BUTTONS};
pub use presets::Preset;

#[derive(
    Debug, Clone, Copy, Eq, PartialEq, Hash, Ord, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum Action {
    MoveForward,
    MoveBackward,

    RotateLeft,
    RotateRight,

    TurnLeft,
    TurnRight,
    StrafeLeft,
    StrafeRight,

    CameraYawLeft,
    CameraYawRight,
    CameraPitchUp,
    CameraPitchDown,

    CameraZoomIn,

    CameraZoomOut,

    ToggleAutorun,
    ToggleLockOn,
    ToggleFirstPerson,

    TogglePassiveCursor,

    ToggleHud,
    Screenshot,

    CycleTarget,
    ClearTarget,
    TargetSelf,
    TargetParty2,
    TargetParty3,
    TargetParty4,
    TargetParty5,
    TargetParty6,
    /// Selects the nearest on-screen NPC, as the reference's F8 does.
    TargetNearestNpc,
    /// Selects the player, as the reference's F7 does.
    TargetSelfF7,
    /// Selects the nearest own-party member ahead of the player, as F9 does.
    TargetNearestPartyMember,
    /// Selects the nearest on-screen NPC, as the reference's F10 does. All
    /// recorded F10 scenes were towns, so its pick near a monster is unverified.
    TargetNearestNpcF10,
    /// Selects the leader of the first allied party, as F11 does.
    TargetAlliedPartyLeader,
    /// Selects the leader of the second allied party, as F12 does.
    TargetSecondAlliedPartyLeader,

    SelectActiveWindow,

    Sit,

    Heal,

    ToggleWalk,

    OpenChat,

    OpenChatCommand,

    OpenMenu,

    // Ctrl or Alt letter chords of the reference keyboards. Each opens a window
    // or a prefilled chat line from the world.
    OpenItems,
    OpenMagic,
    OpenAbilities,
    OpenWeaponSkills,
    OpenPetCommands,
    OpenEquipment,
    ChatSay,
    ChatParty,
    ChatTell,
    ChatLinkshell,
    ChatReply,
    ChatUnity,
    ChatLinkshell2,
    ChatAssist,
    /// Ctrl or Alt with H, and numpad *: the heal toggle.
    ChordHeal,
    /// Ctrl or Alt with V: the first-person view toggle.
    ChordFirstPerson,
    /// Ctrl or Alt with F: the log window, as the bare F key.
    ChordLogWindow,
    /// Ctrl or Alt with Y: the nearest NPC target, as F8.
    ChordTargetNpc,
    /// Ctrl or Alt with A: the Attack command.
    ChordAttack,
    /// Ctrl or Alt with C: the Check command.
    ChordCheck,
    /// Ctrl or Alt with the Ranged Attack row's key: `/range <t>`.
    ChordRangedAttack,
    /// Ctrl or Alt with the Call For Help row's key: `/help`.
    ChordCallForHelp,

    ConfirmAction,

    NavUp,
    NavDown,
    NavLeft,
    NavRight,
    NavConfirm,
    NavCancel,

    PageUp,
    PageDown,

    ChatSubmit,
    ChatExit,
    ChatBackspace,

    // Fishing mini-game inputs. Modal: consumed only while the self player is
    // fishing, so they may share keys with nav/camera actions (same precedent
    // as NavUp/CameraPitchUp both living on ArrowUp).
    FishingHook,
    FishingReelLeft,
    FishingReelRight,
    FishingCancel,
}

#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    Eq,
    PartialEq,
    Hash,
    Ord,
    PartialOrd,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,

    pub super_: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        ctrl: false,
        alt: false,
        shift: false,
        super_: false,
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        alt: false,
        shift: false,
        super_: false,
    };
    pub const ALT: Self = Self {
        ctrl: false,
        alt: true,
        shift: false,
        super_: false,
    };
    pub const SHIFT: Self = Self {
        ctrl: false,
        alt: false,
        shift: true,
        super_: false,
    };

    pub fn matches(&self, keys: &ButtonInput<KeyCode>) -> bool {
        let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
        let alt = keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight);
        let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        let super_ = keys.pressed(KeyCode::SuperLeft) || keys.pressed(KeyCode::SuperRight);
        self.ctrl == ctrl && self.alt == alt && self.shift == shift && self.super_ == super_
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KeyBind {
    pub key: KeyCode,
    #[serde(default)]
    pub mods: Modifiers,
}

impl KeyBind {
    pub const fn new(key: KeyCode) -> Self {
        Self {
            key,
            mods: Modifiers::NONE,
        }
    }

    pub const fn with(key: KeyCode, mods: Modifiers) -> Self {
        Self { key, mods }
    }
}

#[derive(Resource, Debug, Clone)]
pub struct Bindings {
    map: BTreeMap<Action, KeyBind>,
    alternates: BTreeMap<Action, Vec<KeyBind>>,
    /// Modifier-required binds for logical actions such as NavCancel. Logical
    /// matching sees only a `Key`, so these resolve on the key event itself
    /// through [`Bindings::logical_chord_action`].
    logical_chords: Vec<(Action, KeyBind)>,
}

impl Default for Bindings {
    fn default() -> Self {
        Preset::default().bindings()
    }
}

impl Bindings {
    pub fn empty() -> Self {
        Self {
            map: BTreeMap::new(),
            alternates: BTreeMap::new(),
            logical_chords: Vec::new(),
        }
    }

    pub fn from_pairs<I: IntoIterator<Item = (Action, KeyBind)>>(iter: I) -> Self {
        Self {
            map: iter.into_iter().collect(),
            alternates: BTreeMap::new(),
            logical_chords: Vec::new(),
        }
    }

    pub fn insert(&mut self, action: Action, bind: KeyBind) {
        self.alternates.remove(&action);
        self.logical_chords.retain(|(a, _)| *a != action);
        self.map.insert(action, bind);
    }

    /// Sets one alternate for an already bound action. Primary labels and synthetic pad keys remain unchanged.
    /// Replacing or removing the primary clears this alternate, so explicit overrides remain authoritative.
    pub fn set_alternate(&mut self, action: Action, bind: KeyBind) -> bool {
        if !self.map.contains_key(&action) {
            return false;
        }
        self.alternates.insert(action, vec![bind]);
        true
    }

    /// Gives `action` one more unmodified key beside the ones it has.
    pub(crate) fn add_key(&mut self, action: Action, key: KeyCode) {
        match self.map.entry(action) {
            std::collections::btree_map::Entry::Vacant(slot) => {
                slot.insert(KeyBind::new(key));
            }
            std::collections::btree_map::Entry::Occupied(_) => {
                self.alternates
                    .entry(action)
                    .or_default()
                    .push(KeyBind::new(key));
            }
        }
    }

    /// Moves each bind of `action` that `moves` selects from the key `from`
    /// to `to`, or drops it when `to` is `None`. The action's other binds
    /// stay, and the first one left becomes the primary.
    /// Adds Ctrl+`key` and Alt+`key` to the action's binds.
    pub(crate) fn add_chords(&mut self, action: Action, key: KeyCode) {
        for mods in [Modifiers::CTRL, Modifiers::ALT] {
            let bind = KeyBind::with(key, mods);
            match self.map.entry(action) {
                std::collections::btree_map::Entry::Vacant(slot) => {
                    slot.insert(bind);
                }
                std::collections::btree_map::Entry::Occupied(_) => {
                    self.alternates.entry(action).or_default().push(bind);
                }
            }
        }
    }

    pub(crate) fn move_binds(
        &mut self,
        action: Action,
        from: KeyCode,
        to: Option<KeyCode>,
        moves: impl Fn(&Modifiers) -> bool,
    ) {
        let change = |bind: KeyBind| {
            if bind.key == from && moves(&bind.mods) {
                to.map(|key| KeyBind { key, ..bind })
            } else {
                Some(bind)
            }
        };
        let mut binds: Vec<KeyBind> = self
            .action_binds(action)
            .copied()
            .filter_map(change)
            .collect();
        if binds.is_empty() {
            self.map.remove(&action);
            self.alternates.remove(&action);
        } else {
            self.map.insert(action, binds.remove(0));
            self.alternates.insert(action, binds);
        }
        self.logical_chords.retain_mut(|(owner, bind)| {
            if *owner != action {
                return true;
            }
            change(*bind).map(|moved| *bind = moved).is_some()
        });
    }

    /// Adds a modifier-required bind for a logical action. See [`Self::logical_chord_action`].
    pub fn add_logical_chord(&mut self, action: Action, bind: KeyBind) {
        self.logical_chords.push((action, bind));
    }

    /// The logical action a physical key press resolves to through a
    /// modifier-required bind, given the held modifiers.
    pub fn logical_chord_action(
        &self,
        key_code: KeyCode,
        keys: &ButtonInput<KeyCode>,
    ) -> Option<Action> {
        self.logical_chords
            .iter()
            .find(|(_, b)| b.key == key_code && b.mods.matches(keys))
            .map(|(a, _)| *a)
    }

    pub fn remove(&mut self, action: Action) -> Option<KeyBind> {
        self.alternates.remove(&action);
        self.logical_chords.retain(|(a, _)| *a != action);
        self.map.remove(&action)
    }

    pub fn get(&self, action: Action) -> Option<KeyBind> {
        self.map.get(&action).copied()
    }

    pub fn iter(&self) -> impl Iterator<Item = (Action, KeyBind)> + '_ {
        self.map.iter().map(|(a, b)| (*a, *b))
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn pressed(&self, action: Action, keys: &ButtonInput<KeyCode>) -> bool {
        self.pressed_except(action, keys, &[])
    }

    /// `pressed`, ignoring a key the bindings give to any of `blocked`.
    pub fn pressed_except(
        &self,
        action: Action,
        keys: &ButtonInput<KeyCode>,
        blocked: &[Action],
    ) -> bool {
        self.action_binds(action)
            .any(|b| self.allows(b, blocked) && bind_held(b, keys))
    }

    /// `pressed` for a bind with no Ctrl or Alt of its own, accepting either held.
    ///
    /// The reference raises and lowers the camera horizon from Ctrl+Up, Ctrl+Down and
    /// Alt+Up as it does from the bare arrows (paired survey 131d-w293, fixed-keys-camera).
    pub fn pressed_with_ctrl_alt(&self, action: Action, keys: &ButtonInput<KeyCode>) -> bool {
        self.pressed_with_ctrl_alt_except(action, keys, &[])
    }

    /// [`Self::pressed_with_ctrl_alt`], ignoring a key the bindings give to any of `blocked`.
    pub fn pressed_with_ctrl_alt_except(
        &self,
        action: Action,
        keys: &ButtonInput<KeyCode>,
        blocked: &[Action],
    ) -> bool {
        self.action_binds(action)
            .any(|b| self.allows(b, blocked) && bind_held_with_ctrl_alt(b, keys))
    }

    fn allows(&self, bind: &KeyBind, blocked: &[Action]) -> bool {
        !blocked
            .iter()
            .any(|action| self.matches_keycode(*action, bind.key))
    }

    pub fn just_pressed(&self, action: Action, keys: &ButtonInput<KeyCode>) -> bool {
        self.action_binds(action)
            .any(|b| keys.just_pressed(b.key) && b.mods.matches(keys))
    }

    /// `just_pressed` with Shift held on a bind that has no Shift of its own,
    /// for actions whose reverse direction is Shift plus the same key.
    pub fn just_pressed_with_shift(&self, action: Action, keys: &ButtonInput<KeyCode>) -> bool {
        self.action_binds(action).any(|b| {
            let shifted = Modifiers {
                shift: true,
                ..b.mods
            };
            !b.mods.shift && keys.just_pressed(b.key) && shifted.matches(keys)
        })
    }

    /// Whether one key event is a press of `action`: its physical key is a bound
    /// key and the held modifiers match that bind, the test
    /// [`Self::just_pressed`] applies. A keypad key never stands in for the
    /// main-keyboard key it shares a logical key with.
    pub fn matches_press(
        &self,
        action: Action,
        key_code: KeyCode,
        keys: Option<&ButtonInput<KeyCode>>,
    ) -> bool {
        self.action_binds(action).any(|b| {
            b.key == key_code && keys.map_or(b.mods == Modifiers::NONE, |keys| b.mods.matches(keys))
        })
    }

    pub fn matches_logical(&self, action: Action, key: &Key) -> bool {
        self.action_binds(action)
            .any(|b| b.mods == Modifiers::NONE && nav_keycode_for(key) == Some(b.key))
    }

    /// Like [`Self::matches_logical`], but never matches a printable character.
    /// Text-entry handlers use it so letter-bound navigation keys, such as the
    /// compact keyboards' I/K/J/L and Y/N, stay typeable.
    pub fn matches_logical_outside_text(&self, action: Action, key: &Key) -> bool {
        !matches!(key, Key::Character(_)) && self.matches_logical(action, key)
    }

    /// Match against the physical key code of a keyboard event. Needed where a
    /// bind lives on a non-letter printable (e.g. CameraZoomIn/Out on
    /// Period/Comma), which `matches_logical` deliberately never resolves.
    pub fn matches_keycode(&self, action: Action, key_code: KeyCode) -> bool {
        self.action_binds(action)
            .any(|b| b.mods == Modifiers::NONE && b.key == key_code)
    }

    fn action_binds(&self, action: Action) -> impl Iterator<Item = &KeyBind> {
        self.map
            .get(&action)
            .into_iter()
            .chain(self.alternates.get(&action).into_iter().flatten())
    }

    /// Short display name for the key bound to `action`, for UI hints like
    /// "Sort  [F]". Falls back to `None` when the action is unbound or the
    /// bound key has no label yet.
    pub fn key_label(&self, action: Action) -> Option<&'static str> {
        let b = self.map.get(&action)?;
        if b.mods != Modifiers::NONE {
            return None;
        }
        keycode_label(b.key)
    }

    /// Glyph a key hint prints before its ":Label" text. The keypad plus key
    /// prints as "+", as the reference's "+ :Sort" does; other keys use
    /// [`Self::key_label`].
    pub fn hint_glyph(&self, action: Action) -> Option<&'static str> {
        match self.map.get(&action) {
            Some(b) if b.mods == Modifiers::NONE && b.key == KeyCode::NumpadAdd => Some("+"),
            _ => self.key_label(action),
        }
    }
}

fn bind_held(b: &KeyBind, keys: &ButtonInput<KeyCode>) -> bool {
    keys.pressed(b.key) && b.mods.matches(keys)
}

fn bind_held_with_ctrl_alt(b: &KeyBind, keys: &ButtonInput<KeyCode>) -> bool {
    if b.mods.ctrl || b.mods.alt {
        return bind_held(b, keys);
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let super_ = keys.pressed(KeyCode::SuperLeft) || keys.pressed(KeyCode::SuperRight);
    keys.pressed(b.key) && b.mods.shift == shift && b.mods.super_ == super_
}

/// Inverse of [`nav_keycode_for`] over the same fixed table: the `Key` a
/// synthesized `KeyboardInput` must carry so `matches_logical` resolves it
/// back to `key`. `None` means the key is outside the navigable set. A caller must not
/// put another navigable key in its place (kuluu-obha: that misdispatched pad buttons
/// after a rebind).
pub fn logical_key_for(key: KeyCode) -> Option<Key> {
    let named = match key {
        KeyCode::Enter => Some(Key::Enter),
        KeyCode::Escape => Some(Key::Escape),
        KeyCode::Backspace => Some(Key::Backspace),
        KeyCode::Tab => Some(Key::Tab),
        KeyCode::Space => Some(Key::Space),
        KeyCode::ArrowUp => Some(Key::ArrowUp),
        KeyCode::ArrowDown => Some(Key::ArrowDown),
        KeyCode::ArrowLeft => Some(Key::ArrowLeft),
        KeyCode::ArrowRight => Some(Key::ArrowRight),
        KeyCode::PageUp => Some(Key::PageUp),
        KeyCode::PageDown => Some(Key::PageDown),
        KeyCode::Home => Some(Key::Home),
        KeyCode::End => Some(Key::End),
        KeyCode::NumpadAdd => Some(Key::Character("+".into())),
        _ => None,
    };
    named.or_else(|| {
        keycode_letter(key).map(|c| Key::Character(c.to_ascii_lowercase().to_string().into()))
    })
}

fn keycode_letter(key: KeyCode) -> Option<char> {
    ('A'..='Z').find(|c| letter_keycode(*c) == Some(key))
}

fn nav_keycode_for(key: &Key) -> Option<KeyCode> {
    match key {
        Key::Enter => Some(KeyCode::Enter),
        Key::Escape => Some(KeyCode::Escape),
        Key::Backspace => Some(KeyCode::Backspace),
        Key::Tab => Some(KeyCode::Tab),
        Key::Space => Some(KeyCode::Space),
        Key::ArrowUp => Some(KeyCode::ArrowUp),
        Key::ArrowDown => Some(KeyCode::ArrowDown),
        Key::ArrowLeft => Some(KeyCode::ArrowLeft),
        Key::ArrowRight => Some(KeyCode::ArrowRight),
        Key::PageUp => Some(KeyCode::PageUp),
        Key::PageDown => Some(KeyCode::PageDown),
        Key::Home => Some(KeyCode::Home),
        Key::End => Some(KeyCode::End),
        // Letter keys arrive as printable characters in logical key events.
        // Resolve single ASCII letters so letter-bound actions (e.g. the
        // window-change key, F in the compact presets) work inside menus.
        // Other printable characters stay unmapped on purpose: symbol-bound
        // actions like OpenMenu ("-") must not fire from text-like input.
        Key::Character(s) => {
            let mut chars = s.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else {
                return None;
            };
            // "+" resolves to Numpad + so the Standard preset's retail
            // window-change key works inside menus too.
            if c == '+' {
                return Some(KeyCode::NumpadAdd);
            }
            letter_keycode(c.to_ascii_uppercase())
        }
        _ => None,
    }
}

fn letter_keycode(c: char) -> Option<KeyCode> {
    Some(match c {
        'A' => KeyCode::KeyA,
        'B' => KeyCode::KeyB,
        'C' => KeyCode::KeyC,
        'D' => KeyCode::KeyD,
        'E' => KeyCode::KeyE,
        'F' => KeyCode::KeyF,
        'G' => KeyCode::KeyG,
        'H' => KeyCode::KeyH,
        'I' => KeyCode::KeyI,
        'J' => KeyCode::KeyJ,
        'K' => KeyCode::KeyK,
        'L' => KeyCode::KeyL,
        'M' => KeyCode::KeyM,
        'N' => KeyCode::KeyN,
        'O' => KeyCode::KeyO,
        'P' => KeyCode::KeyP,
        'Q' => KeyCode::KeyQ,
        'R' => KeyCode::KeyR,
        'S' => KeyCode::KeyS,
        'T' => KeyCode::KeyT,
        'U' => KeyCode::KeyU,
        'V' => KeyCode::KeyV,
        'W' => KeyCode::KeyW,
        'X' => KeyCode::KeyX,
        'Y' => KeyCode::KeyY,
        'Z' => KeyCode::KeyZ,
        _ => return None,
    })
}

fn keycode_label(key: KeyCode) -> Option<&'static str> {
    Some(match key {
        KeyCode::KeyA => "A",
        KeyCode::KeyB => "B",
        KeyCode::KeyC => "C",
        KeyCode::KeyD => "D",
        KeyCode::KeyE => "E",
        KeyCode::KeyF => "F",
        KeyCode::KeyG => "G",
        KeyCode::KeyH => "H",
        KeyCode::KeyI => "I",
        KeyCode::KeyJ => "J",
        KeyCode::KeyK => "K",
        KeyCode::KeyL => "L",
        KeyCode::KeyM => "M",
        KeyCode::KeyN => "N",
        KeyCode::KeyO => "O",
        KeyCode::KeyP => "P",
        KeyCode::KeyQ => "Q",
        KeyCode::KeyR => "R",
        KeyCode::KeyS => "S",
        KeyCode::KeyT => "T",
        KeyCode::KeyU => "U",
        KeyCode::KeyV => "V",
        KeyCode::KeyW => "W",
        KeyCode::KeyX => "X",
        KeyCode::KeyY => "Y",
        KeyCode::KeyZ => "Z",
        KeyCode::Enter => "Enter",
        KeyCode::Escape => "Esc",
        KeyCode::Backspace => "Bksp",
        KeyCode::Tab => "Tab",
        KeyCode::Space => "Space",
        KeyCode::ArrowUp => "Up",
        KeyCode::ArrowDown => "Down",
        KeyCode::ArrowLeft => "Left",
        KeyCode::ArrowRight => "Right",
        KeyCode::PageUp => "PgUp",
        KeyCode::PageDown => "PgDn",
        KeyCode::Home => "Home",
        KeyCode::End => "End",
        KeyCode::Insert => "Ins",
        KeyCode::Delete => "Del",
        KeyCode::Minus => "-",
        KeyCode::NumpadAdd => "Num+",
        KeyCode::Numpad4 => "Num4",
        KeyCode::Numpad6 => "Num6",
        KeyCode::Slash => "/",
        KeyCode::Period => ".",
        KeyCode::Comma => ",",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::ButtonInput;

    fn pressed_keys(held: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut input = ButtonInput::<KeyCode>::default();
        for k in held {
            input.press(*k);
        }
        input
    }

    #[test]
    fn alternate_press_hold_and_release_preserve_one_action_and_primary_api() {
        let mut bindings =
            Bindings::from_pairs([(Action::ConfirmAction, KeyBind::new(KeyCode::Enter))]);
        assert!(bindings.set_alternate(Action::ConfirmAction, KeyBind::new(KeyCode::NumpadEnter)));
        assert_eq!(
            bindings.get(Action::ConfirmAction),
            Some(KeyBind::new(KeyCode::Enter))
        );
        assert_eq!(bindings.key_label(Action::ConfirmAction), Some("Enter"));
        assert_eq!(
            bindings.iter().collect::<Vec<_>>(),
            vec![(Action::ConfirmAction, KeyBind::new(KeyCode::Enter))]
        );
        assert_eq!(bindings.len(), 1);
        for physical in [KeyCode::Enter, KeyCode::NumpadEnter] {
            let mut keys = pressed_keys(&[physical]);
            assert!(bindings.pressed(Action::ConfirmAction, &keys));
            assert!(bindings.just_pressed(Action::ConfirmAction, &keys));
            assert!(bindings.matches_keycode(Action::ConfirmAction, physical));
            assert!(bindings.matches_logical(Action::ConfirmAction, &Key::Enter));
            keys.clear();
            assert!(bindings.pressed(Action::ConfirmAction, &keys));
            assert!(!bindings.just_pressed(Action::ConfirmAction, &keys));
            keys.release(physical);
            assert!(!bindings.pressed(Action::ConfirmAction, &keys));
        }
        let mut keys = pressed_keys(&[KeyCode::Enter, KeyCode::NumpadEnter]);
        assert!(bindings.just_pressed(Action::ConfirmAction, &keys));
        keys.clear();
        keys.release(KeyCode::Enter);
        assert!(bindings.pressed(Action::ConfirmAction, &keys));
        assert!(!bindings.just_pressed(Action::ConfirmAction, &keys));
        keys.release(KeyCode::NumpadEnter);
        assert!(!bindings.pressed(Action::ConfirmAction, &keys));
    }

    #[test]
    fn alternate_respects_exact_modifiers_and_does_not_bind_missing_actions() {
        let mut bindings = Bindings::empty();
        assert!(!bindings.set_alternate(Action::ConfirmAction, KeyBind::new(KeyCode::NumpadEnter)));
        assert!(bindings.is_empty());
        assert!(!bindings.matches_keycode(Action::ConfirmAction, KeyCode::NumpadEnter));
        bindings.insert(
            Action::ConfirmAction,
            KeyBind::with(KeyCode::KeyF, Modifiers::CTRL),
        );
        assert!(bindings.set_alternate(
            Action::ConfirmAction,
            KeyBind::with(KeyCode::NumpadEnter, Modifiers::SHIFT)
        ));
        for (held, expected) in [
            (vec![KeyCode::KeyF], false),
            (vec![KeyCode::KeyF, KeyCode::ControlLeft], true),
            (vec![KeyCode::NumpadEnter], false),
            (vec![KeyCode::NumpadEnter, KeyCode::ShiftRight], true),
            (
                vec![
                    KeyCode::NumpadEnter,
                    KeyCode::ShiftRight,
                    KeyCode::ControlLeft,
                ],
                false,
            ),
        ] {
            let keys = pressed_keys(&held);
            assert_eq!(bindings.pressed(Action::ConfirmAction, &keys), expected);
            assert_eq!(
                bindings.just_pressed(Action::ConfirmAction, &keys),
                expected
            );
        }
        assert!(!bindings.matches_keycode(Action::ConfirmAction, KeyCode::NumpadEnter));
        assert!(!bindings.matches_logical(Action::ConfirmAction, &Key::Enter));
    }

    #[test]
    fn explicit_primary_override_and_removal_clear_alternate() {
        let mut bindings = Preset::Standard.bindings();
        bindings.insert(Action::ConfirmAction, KeyBind::new(KeyCode::KeyF));
        for physical in [KeyCode::Enter, KeyCode::NumpadEnter] {
            assert!(!bindings.just_pressed(Action::ConfirmAction, &pressed_keys(&[physical])));
            assert!(!bindings.matches_keycode(Action::ConfirmAction, physical));
        }
        assert!(bindings.just_pressed(Action::ConfirmAction, &pressed_keys(&[KeyCode::KeyF])));
        assert!(bindings.matches_logical(Action::ConfirmAction, &Key::Character("f".into())));
        bindings = Preset::Standard.bindings();
        bindings.insert(Action::ConfirmAction, KeyBind::new(KeyCode::Enter));
        assert!(!bindings.just_pressed(
            Action::ConfirmAction,
            &pressed_keys(&[KeyCode::NumpadEnter])
        ));
        assert!(bindings.just_pressed(Action::ConfirmAction, &pressed_keys(&[KeyCode::Enter])));
        assert!(bindings.set_alternate(Action::ConfirmAction, KeyBind::new(KeyCode::NumpadEnter)));
        assert_eq!(
            bindings.remove(Action::ConfirmAction),
            Some(KeyBind::new(KeyCode::Enter))
        );
        assert!(!bindings.pressed(
            Action::ConfirmAction,
            &pressed_keys(&[KeyCode::Enter, KeyCode::NumpadEnter])
        ));
        assert!(!bindings.matches_logical(Action::ConfirmAction, &Key::Enter));
        assert!(bindings.matches_keycode(Action::NavConfirm, KeyCode::Enter));
    }

    #[test]
    fn pressed_returns_true_when_bound_key_held() {
        let mut b = Bindings::empty();
        b.insert(Action::MoveForward, KeyBind::new(KeyCode::KeyW));
        let keys = pressed_keys(&[KeyCode::KeyW]);
        assert!(b.pressed(Action::MoveForward, &keys));
    }

    #[test]
    fn pressed_returns_false_for_unbound_action() {
        let b = Bindings::empty();
        let keys = pressed_keys(&[KeyCode::KeyW]);
        assert!(!b.pressed(Action::MoveForward, &keys));
    }

    #[test]
    fn just_pressed_requires_modifier_match() {
        let mut b = Bindings::empty();
        b.insert(
            Action::TargetParty2,
            KeyBind::with(KeyCode::Digit2, Modifiers::CTRL),
        );

        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Digit2);
        assert!(!b.just_pressed(Action::TargetParty2, &keys));

        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::ControlLeft);
        keys.press(KeyCode::Digit2);
        assert!(b.just_pressed(Action::TargetParty2, &keys));
    }

    #[test]
    fn just_pressed_with_shift_needs_shift_on_an_unshifted_bind() {
        let b = Bindings::from_pairs([(Action::CycleTarget, KeyBind::new(KeyCode::Tab))]);
        let plain = pressed_keys(&[KeyCode::Tab]);
        assert!(b.just_pressed(Action::CycleTarget, &plain));
        assert!(!b.just_pressed_with_shift(Action::CycleTarget, &plain));
        let shifted = pressed_keys(&[KeyCode::Tab, KeyCode::ShiftLeft]);
        assert!(!b.just_pressed(Action::CycleTarget, &shifted));
        assert!(b.just_pressed_with_shift(Action::CycleTarget, &shifted));
    }

    #[test]
    fn pressed_with_ctrl_alt_accepts_ctrl_and_alt_but_not_shift() {
        let b = Bindings::from_pairs([(Action::CameraPitchUp, KeyBind::new(KeyCode::ArrowUp))]);
        for held in [
            vec![KeyCode::ArrowUp],
            vec![KeyCode::ArrowUp, KeyCode::ControlLeft],
            vec![KeyCode::ArrowUp, KeyCode::AltLeft],
        ] {
            assert!(b.pressed_with_ctrl_alt(Action::CameraPitchUp, &pressed_keys(&held)));
        }
        let shifted = pressed_keys(&[KeyCode::ArrowUp, KeyCode::ShiftLeft]);
        assert!(!b.pressed_with_ctrl_alt(Action::CameraPitchUp, &shifted));
    }

    #[test]
    fn pressed_rejects_extra_modifier() {
        let mut b = Bindings::empty();
        b.insert(Action::MoveForward, KeyBind::new(KeyCode::KeyW));
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyW);
        keys.press(KeyCode::ShiftLeft);
        assert!(!b.pressed(Action::MoveForward, &keys));
    }

    #[test]
    fn matches_logical_resolves_named_keys() {
        let mut b = Bindings::empty();
        b.insert(Action::NavConfirm, KeyBind::new(KeyCode::Enter));
        b.insert(Action::NavCancel, KeyBind::new(KeyCode::Escape));
        b.insert(Action::NavUp, KeyBind::new(KeyCode::ArrowUp));

        assert!(b.matches_logical(Action::NavConfirm, &Key::Enter));
        assert!(b.matches_logical(Action::NavCancel, &Key::Escape));
        assert!(b.matches_logical(Action::NavUp, &Key::ArrowUp));

        assert!(!b.matches_logical(Action::NavConfirm, &Key::Escape));
    }

    #[test]
    fn matches_logical_ignores_printable_chars() {
        let mut b = Bindings::empty();
        b.insert(Action::OpenMenu, KeyBind::new(KeyCode::Minus));
        assert!(!b.matches_logical(Action::OpenMenu, &Key::Character("-".into())));
    }

    #[test]
    fn matches_keycode_resolves_symbol_binds_logical_never_matches() {
        let b = Preset::Compact1.bindings();

        assert!(b.matches_keycode(Action::CameraZoomIn, KeyCode::Period));
        assert!(b.matches_keycode(Action::CameraZoomOut, KeyCode::Comma));
        assert!(!b.matches_keycode(Action::CameraZoomIn, KeyCode::Comma));

        assert!(!b.matches_logical(Action::CameraZoomIn, &Key::Character(".".into())));
        assert!(!b.matches_logical(Action::CameraZoomOut, &Key::Character(",".into())));
    }

    #[test]
    fn matches_keycode_requires_no_modifiers() {
        let mut b = Bindings::empty();
        b.insert(
            Action::CameraZoomIn,
            KeyBind::with(KeyCode::Period, Modifiers::CTRL),
        );
        assert!(!b.matches_keycode(Action::CameraZoomIn, KeyCode::Period));
        assert!(!b.matches_keycode(Action::CameraZoomOut, KeyCode::Period));
    }

    #[test]
    fn matches_logical_resolves_letter_chars() {
        let mut b = Bindings::empty();
        b.insert(Action::SelectActiveWindow, KeyBind::new(KeyCode::KeyF));

        assert!(b.matches_logical(Action::SelectActiveWindow, &Key::Character("f".into())));
        assert!(b.matches_logical(Action::SelectActiveWindow, &Key::Character("F".into())));

        assert!(!b.matches_logical(Action::SelectActiveWindow, &Key::Character("g".into())));
        assert!(!b.matches_logical(Action::SelectActiveWindow, &Key::Character("ff".into())));
    }

    #[test]
    fn key_label_reports_bound_key() {
        let mut b = Bindings::empty();
        b.insert(Action::SelectActiveWindow, KeyBind::new(KeyCode::KeyF));
        b.insert(Action::PageDown, KeyBind::new(KeyCode::PageDown));

        assert_eq!(b.key_label(Action::SelectActiveWindow), Some("F"));
        assert_eq!(b.key_label(Action::PageDown), Some("PgDn"));
        assert_eq!(b.key_label(Action::PageUp), None);
    }

    #[test]
    fn hint_glyph_prints_the_keypad_plus_as_plus() {
        let mut b = Bindings::empty();
        b.insert(Action::SelectActiveWindow, KeyBind::new(KeyCode::NumpadAdd));
        assert_eq!(b.hint_glyph(Action::SelectActiveWindow), Some("+"));
        assert_eq!(b.key_label(Action::SelectActiveWindow), Some("Num+"));
        b.insert(Action::SelectActiveWindow, KeyBind::new(KeyCode::KeyF));
        assert_eq!(b.hint_glyph(Action::SelectActiveWindow), Some("F"));
    }

    #[test]
    fn matches_logical_requires_no_modifiers() {
        let mut b = Bindings::empty();
        b.insert(
            Action::NavConfirm,
            KeyBind::with(KeyCode::Enter, Modifiers::CTRL),
        );

        assert!(!b.matches_logical(Action::NavConfirm, &Key::Enter));
    }

    /// kuluu-obha guard: `logical_key_for` and `nav_keycode_for` must share
    /// one table, so a synthesized event for any bound navigable key resolves
    /// back to the same key — and unmappable keys synthesize nothing instead
    /// of falling back to Enter.
    #[test]
    fn logical_key_for_roundtrips_the_nav_table() {
        let mut covered = 0;
        let named = [
            KeyCode::Enter,
            KeyCode::Escape,
            KeyCode::Backspace,
            KeyCode::Tab,
            KeyCode::Space,
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
            KeyCode::PageUp,
            KeyCode::PageDown,
            KeyCode::Home,
            KeyCode::End,
            KeyCode::NumpadAdd,
        ];
        for kc in named {
            let key = logical_key_for(kc).expect("named nav key must map");
            assert_eq!(nav_keycode_for(&key), Some(kc), "roundtrip for {kc:?}");
            covered += 1;
        }
        for c in 'A'..='Z' {
            let kc = letter_keycode(c).unwrap();
            let key = logical_key_for(kc).expect("letter must map");
            assert_eq!(nav_keycode_for(&key), Some(kc), "roundtrip for {kc:?}");
            covered += 1;
        }
        assert_eq!(covered, 14 + 26);

        assert_eq!(logical_key_for(KeyCode::Minus), None);
        assert_eq!(logical_key_for(KeyCode::F1), None);
        assert_eq!(logical_key_for(KeyCode::PrintScreen), None);
    }

    #[test]
    fn iter_is_deterministic() {
        let pairs = [
            (Action::MoveForward, KeyBind::new(KeyCode::KeyW)),
            (Action::CycleTarget, KeyBind::new(KeyCode::Tab)),
            (Action::OpenMenu, KeyBind::new(KeyCode::Minus)),
        ];
        let b1 = Bindings::from_pairs(pairs.iter().copied());
        let b2 = Bindings::from_pairs(pairs.iter().rev().copied());
        let v1: Vec<_> = b1.iter().collect();
        let v2: Vec<_> = b2.iter().collect();
        assert_eq!(v1, v2);
    }
}
