use bevy::input::keyboard::KeyCode;

use super::{Action, Bindings, KeyBind, Modifiers};

#[derive(Debug, Clone, Copy, Eq, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum Preset {
    Compact1,

    Compact2,

    /// Reference Full keyboard layout; the baseline default.
    #[default]
    Standard,

    Custom,
}

impl Preset {
    /// The preset of a fresh install. Two fresh reference characters opened
    /// Misc. 2 on Compact 2 with no launcher seed for it.
    pub const FIRST_RUN: Preset = Preset::Compact2;

    pub const ALL: &'static [Preset] = &[
        Preset::Compact1,
        Preset::Compact2,
        Preset::Standard,
        Preset::Custom,
    ];

    pub fn slug(&self) -> &'static str {
        match self {
            Preset::Compact1 => "compact1",
            Preset::Compact2 => "compact2",
            Preset::Standard => "standard",
            Preset::Custom => "custom",
        }
    }

    pub fn from_slug(s: &str) -> Option<Preset> {
        match s.to_ascii_lowercase().as_str() {
            "compact1" | "c1" => Some(Preset::Compact1),
            "compact2" | "c2" => Some(Preset::Compact2),
            "standard" | "full" => Some(Preset::Standard),
            "custom" => Some(Preset::Custom),
            _ => None,
        }
    }

    pub fn bindings(&self) -> Bindings {
        match self {
            Preset::Compact1 => compact1(),
            Preset::Compact2 => compact2(),
            Preset::Standard => standard(),
            Preset::Custom => compact2(),
        }
    }
}

fn shared() -> Vec<(Action, KeyBind)> {
    vec![
        (Action::OpenChat, KeyBind::new(KeyCode::Space)),
        (Action::OpenChatCommand, KeyBind::new(KeyCode::Slash)),
        (Action::ConfirmAction, KeyBind::new(KeyCode::Enter)),
        (Action::ToggleAutorun, KeyBind::new(KeyCode::KeyR)),
        (Action::ToggleLockOn, KeyBind::new(KeyCode::KeyH)),
        (Action::ToggleFirstPerson, KeyBind::new(KeyCode::KeyV)),
        (Action::TogglePassiveCursor, KeyBind::new(KeyCode::Insert)),
        (Action::ToggleHud, KeyBind::new(KeyCode::ScrollLock)),
        (Action::Screenshot, KeyBind::new(KeyCode::PrintScreen)),
        (Action::CycleTarget, KeyBind::new(KeyCode::Tab)),
        (Action::ClearTarget, KeyBind::new(KeyCode::Escape)),
        (Action::SelectActiveWindow, KeyBind::new(KeyCode::KeyF)),
        (Action::TargetSelf, KeyBind::new(KeyCode::F1)),
        (Action::TargetParty2, KeyBind::new(KeyCode::F2)),
        (Action::TargetParty3, KeyBind::new(KeyCode::F3)),
        (Action::TargetParty4, KeyBind::new(KeyCode::F4)),
        (Action::TargetParty5, KeyBind::new(KeyCode::F5)),
        (Action::TargetParty6, KeyBind::new(KeyCode::F6)),
        (Action::TargetSelfF7, KeyBind::new(KeyCode::F7)),
        (Action::TargetNearestNpc, KeyBind::new(KeyCode::F8)),
        (Action::TargetNearestPartyMember, KeyBind::new(KeyCode::F9)),
        (Action::TargetNearestNpcF10, KeyBind::new(KeyCode::F10)),
        (Action::TargetAlliedPartyLeader, KeyBind::new(KeyCode::F11)),
        (
            Action::TargetSecondAlliedPartyLeader,
            KeyBind::new(KeyCode::F12),
        ),
        (Action::NavUp, KeyBind::new(KeyCode::ArrowUp)),
        (Action::NavDown, KeyBind::new(KeyCode::ArrowDown)),
        (Action::NavLeft, KeyBind::new(KeyCode::ArrowLeft)),
        (Action::NavRight, KeyBind::new(KeyCode::ArrowRight)),
        (Action::NavConfirm, KeyBind::new(KeyCode::Enter)),
        (Action::NavCancel, KeyBind::new(KeyCode::Escape)),
        (Action::PageUp, KeyBind::new(KeyCode::PageUp)),
        (Action::PageDown, KeyBind::new(KeyCode::PageDown)),
        (Action::ChatSubmit, KeyBind::new(KeyCode::Enter)),
        (Action::ChatExit, KeyBind::new(KeyCode::Escape)),
        (Action::ChatBackspace, KeyBind::new(KeyCode::Backspace)),
        // Hook and cancel overlap shared world actions during a cast.
        // Presets can override the reel keys independently of camera controls.
        (Action::FishingHook, KeyBind::new(KeyCode::Enter)),
        (Action::FishingReelLeft, KeyBind::new(KeyCode::ArrowLeft)),
        (Action::FishingReelRight, KeyBind::new(KeyCode::ArrowRight)),
        (Action::FishingCancel, KeyBind::new(KeyCode::Escape)),
    ]
}

/// Keys both compact sizes share in the reference: WASD movement, I/K/J/L
/// camera and menu cursor, Y and N for confirm and cancel, H for lock-on or
/// heal, and the bracket keys for screenshot and hide windows. The arrow keys
/// keep turning the camera, as the reference does at both sizes.
fn compact_base() -> Vec<(Action, KeyBind)> {
    let mut pairs = shared();
    // Lock-on has no separate compact keyboard key. H resolves to lock-on when
    // a target is set and to heal otherwise, in the world input system.
    pairs.retain(|(action, _)| {
        !matches!(
            action,
            Action::ToggleLockOn | Action::Screenshot | Action::ToggleHud
        )
    });
    pairs.extend([
        (Action::OpenMenu, KeyBind::new(KeyCode::Minus)),
        (Action::ToggleWalk, KeyBind::new(KeyCode::KeyZ)),
        (Action::CameraZoomIn, KeyBind::new(KeyCode::Period)),
        (Action::CameraZoomOut, KeyBind::new(KeyCode::Comma)),
        (Action::Heal, KeyBind::new(KeyCode::KeyH)),
        (Action::Screenshot, KeyBind::new(KeyCode::BracketLeft)),
        (Action::ToggleHud, KeyBind::new(KeyCode::BracketRight)),
        (Action::MoveForward, KeyBind::new(KeyCode::KeyW)),
        (Action::MoveBackward, KeyBind::new(KeyCode::KeyS)),
        (Action::TurnLeft, KeyBind::new(KeyCode::KeyA)),
        (Action::TurnRight, KeyBind::new(KeyCode::KeyD)),
        (Action::CameraPitchUp, KeyBind::new(KeyCode::ArrowUp)),
        (Action::CameraPitchDown, KeyBind::new(KeyCode::ArrowDown)),
        (Action::CameraYawLeft, KeyBind::new(KeyCode::ArrowLeft)),
        (Action::CameraYawRight, KeyBind::new(KeyCode::ArrowRight)),
    ]);
    pairs
}

/// The reference's Ctrl or Alt plus letter chords, identical at every keyboard
/// size: Ctrl is the primary bind and Alt the alternate.
const CHORDS: [(Action, KeyCode); 20] = [
    (Action::OpenItems, KeyCode::KeyI),
    (Action::OpenMagic, KeyCode::KeyM),
    (Action::OpenAbilities, KeyCode::KeyJ),
    (Action::OpenWeaponSkills, KeyCode::KeyW),
    (Action::OpenPetCommands, KeyCode::KeyB),
    (Action::OpenEquipment, KeyCode::KeyE),
    (Action::ChatSay, KeyCode::KeyS),
    (Action::ChatParty, KeyCode::KeyP),
    (Action::ChatTell, KeyCode::KeyT),
    (Action::ChatLinkshell, KeyCode::KeyL),
    (Action::ChatReply, KeyCode::KeyR),
    (Action::ChatUnity, KeyCode::KeyU),
    (Action::ChatLinkshell2, KeyCode::KeyX),
    (Action::ChatAssist, KeyCode::KeyQ),
    (Action::ChordHeal, KeyCode::KeyH),
    (Action::ChordFirstPerson, KeyCode::KeyV),
    (Action::ChordLogWindow, KeyCode::KeyF),
    (Action::ChordTargetNpc, KeyCode::KeyY),
    (Action::ChordAttack, KeyCode::KeyA),
    (Action::ChordCheck, KeyCode::KeyC),
];

/// Commands rows whose action also has a bare key at some size, so their Ctrl
/// and Alt chords join that bind instead of replacing it. The reference's Full
/// layout ignored bare -, ], Z, period and comma (docs/key-assignment-commands-chords-observations-20261223.json).
const ADDED_CHORDS: [(Action, KeyCode); 6] = [
    (Action::OpenMenu, KeyCode::Minus),
    (Action::ToggleHud, KeyCode::BracketRight),
    (Action::Screenshot, KeyCode::BracketLeft),
    (Action::ToggleWalk, KeyCode::KeyZ),
    (Action::CameraZoomIn, KeyCode::Period),
    (Action::CameraZoomOut, KeyCode::Comma),
];

fn bind_chords(bindings: &mut Bindings) {
    for (action, key) in CHORDS {
        bindings.insert(action, KeyBind::with(key, Modifiers::CTRL));
        bindings.set_alternate(action, KeyBind::with(key, Modifiers::ALT));
    }
    for (action, key) in ADDED_CHORDS {
        bindings.add_chords(action, key);
    }
    // Numpad * is a second H: it rests with no target
    // (docs/play-clip-sequences-reference-implement-084c-w345-20261225.json) and locks on with one
    // (docs/mounts-and-position-proxy-paired-implement-d433-w202-20261227.json).
    bindings.add_key(lock_or_rest_action(bindings), KeyCode::NumpadMultiply);
}

/// The action that H carries in this layout.
fn lock_or_rest_action(bindings: &Bindings) -> Action {
    match bindings.get(Action::ToggleLockOn) {
        Some(_) => Action::ToggleLockOn,
        None => Action::Heal,
    }
}

fn compact_alternates(bindings: &mut Bindings) {
    bind_chords(bindings);
    for (action, key) in [
        (Action::CameraPitchUp, KeyCode::KeyI),
        (Action::CameraPitchDown, KeyCode::KeyK),
        (Action::CameraYawLeft, KeyCode::KeyJ),
        (Action::CameraYawRight, KeyCode::KeyL),
        (Action::NavUp, KeyCode::KeyI),
        (Action::NavDown, KeyCode::KeyK),
        (Action::NavLeft, KeyCode::KeyJ),
        (Action::NavRight, KeyCode::KeyL),
        (Action::ConfirmAction, KeyCode::KeyY),
        (Action::NavConfirm, KeyCode::KeyY),
        (Action::NavCancel, KeyCode::KeyN),
        // The keypad also moves and toggles first person at both compact sizes
        // (docs/config-page-observations.md, "Compact keyboard key table").
        (Action::MoveForward, KeyCode::Numpad8),
        (Action::MoveBackward, KeyCode::Numpad2),
        (Action::TurnLeft, KeyCode::Numpad4),
        (Action::TurnRight, KeyCode::Numpad6),
        (Action::ToggleFirstPerson, KeyCode::Numpad5),
    ] {
        bindings.set_alternate(action, KeyBind::new(key));
    }
    // Numpad 9 and Numpad 3 zoom at every size
    // (docs/key-assignment-commands-chords-observations-20261223.json).
    bindings.add_key(Action::CameraZoomIn, KeyCode::Numpad9);
    bindings.add_key(Action::CameraZoomOut, KeyCode::Numpad3);
}

/// Compact 1 has no turn keys; Compact 2 adds Q and E for them. Both compact
/// sizes reel on the keypad and keep the arrows for the camera
/// (docs/fishing-paired-observations-implement-2660-w50-20261219.json).
pub fn compact1() -> Bindings {
    let mut pairs = compact_base();
    pairs.extend([
        (Action::FishingReelLeft, KeyBind::new(KeyCode::Numpad4)),
        (Action::FishingReelRight, KeyBind::new(KeyCode::Numpad6)),
    ]);
    let mut bindings = Bindings::from_pairs(pairs);
    compact_alternates(&mut bindings);
    bindings
}

pub fn compact2() -> Bindings {
    let mut pairs = compact_base();
    pairs.extend([
        (Action::FishingReelLeft, KeyBind::new(KeyCode::Numpad4)),
        (Action::FishingReelRight, KeyBind::new(KeyCode::Numpad6)),
        (Action::RotateLeft, KeyBind::new(KeyCode::KeyQ)),
        (Action::RotateRight, KeyBind::new(KeyCode::KeyE)),
    ]);
    let mut bindings = Bindings::from_pairs(pairs);
    compact_alternates(&mut bindings);
    bindings
}

pub fn standard() -> Bindings {
    let mut pairs = shared();
    pairs.extend([
        (Action::MoveForward, KeyBind::new(KeyCode::Numpad8)),
        (Action::MoveBackward, KeyBind::new(KeyCode::Numpad2)),
        (Action::TurnLeft, KeyBind::new(KeyCode::Numpad4)),
        (Action::TurnRight, KeyBind::new(KeyCode::Numpad6)),
        // The reference Full layout reels on the keypad: Numpad4/6 score the fight with
        // the camera still, while the arrows turn the camera and score nothing
        // (docs/fishing-paired-observations-implement-2660-w50-20261219.json).
        (Action::FishingReelLeft, KeyBind::new(KeyCode::Numpad4)),
        (Action::FishingReelRight, KeyBind::new(KeyCode::Numpad6)),
        (Action::CameraPitchUp, KeyBind::new(KeyCode::ArrowUp)),
        (Action::CameraPitchDown, KeyBind::new(KeyCode::ArrowDown)),
        (Action::CameraYawLeft, KeyBind::new(KeyCode::ArrowLeft)),
        (Action::CameraYawRight, KeyBind::new(KeyCode::ArrowRight)),
        (Action::ToggleAutorun, KeyBind::new(KeyCode::Numpad7)),
        // Bare V does nothing at Full; Ctrl or Alt with V still changes the view
        // (docs/config-window2-chat-colour-observations-implement-b978-20261223.json).
        (Action::ToggleFirstPerson, KeyBind::new(KeyCode::Numpad5)),
        // Retail full keyboard: "Select active window" is Numpad + (F is the
        // compact-keyboard binding inherited from shared()).
        (Action::SelectActiveWindow, KeyBind::new(KeyCode::NumpadAdd)),
        (Action::OpenMenu, KeyBind::new(KeyCode::NumpadSubtract)),
        (Action::CameraZoomIn, KeyBind::new(KeyCode::Numpad9)),
        (Action::CameraZoomOut, KeyBind::new(KeyCode::Numpad3)),
    ]);
    let mut bindings = Bindings::from_pairs(pairs);
    bind_chords(&mut bindings);
    bindings.set_alternate(Action::ConfirmAction, KeyBind::new(KeyCode::NumpadEnter));
    // The reference also opens the Log Window on F with the full keyboard.
    bindings.set_alternate(Action::SelectActiveWindow, KeyBind::new(KeyCode::KeyF));
    // Window cancel and confirm also answer Ctrl or Alt with N and Y (w46 spec,
    // docs/event-cancel-input-implement-0013-w43-20261212.json). Bare N and Y do not.
    for (action, key) in [
        (Action::NavCancel, KeyCode::KeyN),
        (Action::NavConfirm, KeyCode::KeyY),
    ] {
        bindings.add_logical_chord(action, KeyBind::with(key, Modifiers::CTRL));
        bindings.add_logical_chord(action, KeyBind::with(key, Modifiers::ALT));
    }
    bindings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_only_adds_numpad_confirm_without_aliasing_other_actions() {
        let mut keys = bevy::input::ButtonInput::default();
        keys.press(KeyCode::NumpadEnter);
        for preset in Preset::ALL {
            let bindings = preset.bindings();
            assert_eq!(
                bindings.just_pressed(Action::ConfirmAction, &keys),
                *preset == Preset::Standard
            );
            assert_eq!(
                bindings.pressed(Action::ConfirmAction, &keys),
                *preset == Preset::Standard
            );
            assert_eq!(
                bindings.get(Action::ConfirmAction),
                Some(KeyBind::new(KeyCode::Enter))
            );
            for action in [
                Action::NavConfirm,
                Action::ChatSubmit,
                Action::FishingHook,
                Action::OpenMenu,
            ] {
                assert!(
                    !bindings.just_pressed(action, &keys),
                    "{preset:?} {action:?}"
                );
                assert!(
                    !bindings.matches_keycode(action, KeyCode::NumpadEnter),
                    "{preset:?} {action:?}"
                );
            }
        }
        let bindings = Preset::Standard.bindings();
        keys.press(KeyCode::ShiftLeft);
        assert!(!bindings.pressed(Action::ConfirmAction, &keys));
    }

    #[test]
    fn compact2_movement_uses_wasd_qe() {
        let b = compact2();
        assert_eq!(
            b.get(Action::MoveForward),
            Some(KeyBind::new(KeyCode::KeyW))
        );
        assert_eq!(
            b.get(Action::MoveBackward),
            Some(KeyBind::new(KeyCode::KeyS))
        );

        assert_eq!(b.get(Action::TurnLeft), Some(KeyBind::new(KeyCode::KeyA)));
        assert_eq!(b.get(Action::TurnRight), Some(KeyBind::new(KeyCode::KeyD)));

        assert_eq!(b.get(Action::RotateLeft), Some(KeyBind::new(KeyCode::KeyQ)));
        assert_eq!(
            b.get(Action::RotateRight),
            Some(KeyBind::new(KeyCode::KeyE))
        );

        assert_eq!(b.get(Action::StrafeLeft), None);
        assert_eq!(b.get(Action::StrafeRight), None);
    }

    #[test]
    fn compact_sizes_move_and_toggle_first_person_on_the_keypad() {
        for b in [compact1(), compact2()] {
            for (action, key) in [
                (Action::MoveForward, KeyCode::Numpad8),
                (Action::MoveBackward, KeyCode::Numpad2),
                (Action::TurnLeft, KeyCode::Numpad4),
                (Action::TurnRight, KeyCode::Numpad6),
                (Action::ToggleFirstPerson, KeyCode::Numpad5),
            ] {
                assert!(b.matches_keycode(action, key), "{action:?}");
            }
        }
    }

    #[test]
    fn compact1_omits_strafe_and_turn_keys() {
        let b = compact1();
        assert_eq!(
            b.get(Action::MoveForward),
            Some(KeyBind::new(KeyCode::KeyW))
        );

        assert_eq!(b.get(Action::TurnLeft), Some(KeyBind::new(KeyCode::KeyA)));
        assert_eq!(b.get(Action::TurnRight), Some(KeyBind::new(KeyCode::KeyD)));
        assert_eq!(b.get(Action::RotateLeft), None);
        assert_eq!(b.get(Action::RotateRight), None);
        assert_eq!(b.get(Action::StrafeLeft), None);
        assert_eq!(b.get(Action::StrafeRight), None);
    }

    #[test]
    fn default_preset_is_the_reference_full_layout() {
        assert_eq!(Preset::default(), Preset::Standard);
        let b = Preset::default().bindings();
        assert_eq!(
            b.get(Action::MoveForward),
            Some(KeyBind::new(KeyCode::Numpad8))
        );
        assert_eq!(
            b.get(Action::MoveBackward),
            Some(KeyBind::new(KeyCode::Numpad2))
        );
        assert_eq!(
            b.get(Action::TurnLeft),
            Some(KeyBind::new(KeyCode::Numpad4))
        );
        assert_eq!(
            b.get(Action::TurnRight),
            Some(KeyBind::new(KeyCode::Numpad6))
        );
        assert!(b.matches_keycode(Action::OpenMenu, KeyCode::NumpadSubtract));
        for (action, key) in [
            (Action::OpenMenu, KeyCode::Minus),
            (Action::ToggleWalk, KeyCode::KeyZ),
            (Action::CameraZoomIn, KeyCode::Period),
            (Action::CameraZoomOut, KeyCode::Comma),
            (Action::ToggleHud, KeyCode::BracketRight),
        ] {
            assert!(!b.matches_keycode(action, key), "{action:?}");
        }
        assert!(b.matches_keycode(Action::CameraZoomIn, KeyCode::Numpad9));
        assert!(b.matches_keycode(Action::CameraZoomOut, KeyCode::Numpad3));
        assert!(!b.matches_keycode(Action::MoveForward, KeyCode::KeyW));
        assert_eq!(
            Bindings::default().get(Action::MoveForward),
            b.get(Action::MoveForward)
        );
    }

    #[test]
    fn only_the_full_layout_opens_the_menu_from_numpad_minus() {
        for preset in [Preset::Compact1, Preset::Compact2] {
            assert!(!preset
                .bindings()
                .matches_keycode(Action::OpenMenu, KeyCode::NumpadSubtract));
        }
    }

    #[test]
    fn standard_opens_the_log_window_on_f_and_numpad_plus() {
        let b = standard();
        assert!(b.matches_keycode(Action::SelectActiveWindow, KeyCode::KeyF));
        assert!(b.matches_keycode(Action::SelectActiveWindow, KeyCode::NumpadAdd));
    }

    #[test]
    fn standard_toggles_first_person_on_numpad_5_and_not_on_bare_v() {
        let b = standard();
        assert!(b.matches_keycode(Action::ToggleFirstPerson, KeyCode::Numpad5));
        assert!(!b.matches_keycode(Action::ToggleFirstPerson, KeyCode::KeyV));
        assert_eq!(
            b.get(Action::ChordFirstPerson),
            Some(KeyBind::with(KeyCode::KeyV, Modifiers::CTRL))
        );
    }

    #[test]
    fn standard_uses_numpad_movement() {
        let b = standard();
        assert_eq!(
            b.get(Action::MoveForward),
            Some(KeyBind::new(KeyCode::Numpad8))
        );
        assert_eq!(
            b.get(Action::MoveBackward),
            Some(KeyBind::new(KeyCode::Numpad2))
        );

        assert_eq!(
            b.get(Action::TurnLeft),
            Some(KeyBind::new(KeyCode::Numpad4))
        );
        assert_eq!(
            b.get(Action::TurnRight),
            Some(KeyBind::new(KeyCode::Numpad6))
        );
        assert_eq!(b.get(Action::RotateLeft), None);
        assert_eq!(b.get(Action::RotateRight), None);
        assert_eq!(b.get(Action::StrafeLeft), None);
        assert_eq!(b.get(Action::StrafeRight), None);

        assert_eq!(
            b.get(Action::ToggleAutorun),
            Some(KeyBind::new(KeyCode::Numpad7))
        );
    }

    #[test]
    fn shared_targeting_present_in_every_preset() {
        for preset in [Preset::Compact1, Preset::Compact2, Preset::Standard] {
            let b = preset.bindings();
            assert_eq!(b.get(Action::TargetSelf), Some(KeyBind::new(KeyCode::F1)));
            assert_eq!(b.get(Action::TargetParty6), Some(KeyBind::new(KeyCode::F6)));
            assert_eq!(
                b.get(Action::TargetNearestNpc),
                Some(KeyBind::new(KeyCode::F8))
            );
            assert_eq!(b.get(Action::TargetSelfF7), Some(KeyBind::new(KeyCode::F7)));
            assert_eq!(
                b.get(Action::TargetNearestPartyMember),
                Some(KeyBind::new(KeyCode::F9))
            );
            assert_eq!(
                b.get(Action::TargetNearestNpcF10),
                Some(KeyBind::new(KeyCode::F10))
            );
            assert_eq!(
                b.get(Action::TargetAlliedPartyLeader),
                Some(KeyBind::new(KeyCode::F11))
            );
            assert_eq!(
                b.get(Action::TargetSecondAlliedPartyLeader),
                Some(KeyBind::new(KeyCode::F12))
            );
            assert_eq!(b.get(Action::CycleTarget), Some(KeyBind::new(KeyCode::Tab)));
            assert_eq!(
                b.get(Action::TogglePassiveCursor),
                Some(KeyBind::new(KeyCode::Insert))
            );
        }
    }

    #[test]
    fn nav_actions_use_arrow_keys_in_every_preset() {
        for preset in [Preset::Compact1, Preset::Compact2, Preset::Standard] {
            let b = preset.bindings();
            assert_eq!(b.get(Action::NavUp), Some(KeyBind::new(KeyCode::ArrowUp)));
            assert_eq!(
                b.get(Action::NavConfirm),
                Some(KeyBind::new(KeyCode::Enter))
            );
            assert_eq!(
                b.get(Action::NavCancel),
                Some(KeyBind::new(KeyCode::Escape))
            );
        }
    }

    #[test]
    fn hud_toggle_and_screenshot_use_brackets_in_compact_only() {
        for preset in [Preset::Compact1, Preset::Compact2] {
            let b = preset.bindings();
            assert_eq!(
                b.get(Action::ToggleHud),
                Some(KeyBind::new(KeyCode::BracketRight))
            );
            assert_eq!(
                b.get(Action::Screenshot),
                Some(KeyBind::new(KeyCode::BracketLeft))
            );
        }
        let b = Preset::Standard.bindings();
        assert_eq!(
            b.get(Action::ToggleHud),
            Some(KeyBind::new(KeyCode::ScrollLock))
        );
        assert_eq!(
            b.get(Action::Screenshot),
            Some(KeyBind::new(KeyCode::PrintScreen))
        );
    }

    /// Observed on the reference at Keyboard Size Compact 1 and Compact 2
    /// (docs/config-page-observations.md, compact key table).
    #[test]
    fn compact_presets_bind_the_observed_reference_keys() {
        for preset in [Preset::Compact1, Preset::Compact2] {
            let b = preset.bindings();
            for (action, key) in [
                (Action::MoveForward, KeyCode::KeyW),
                (Action::MoveBackward, KeyCode::KeyS),
                (Action::TurnLeft, KeyCode::KeyA),
                (Action::TurnRight, KeyCode::KeyD),
                (Action::CameraPitchUp, KeyCode::KeyI),
                (Action::CameraPitchDown, KeyCode::KeyK),
                (Action::CameraYawLeft, KeyCode::KeyJ),
                (Action::CameraYawRight, KeyCode::KeyL),
                (Action::CameraPitchUp, KeyCode::ArrowUp),
                (Action::CameraYawLeft, KeyCode::ArrowLeft),
                (Action::NavUp, KeyCode::KeyI),
                (Action::NavDown, KeyCode::KeyK),
                (Action::NavLeft, KeyCode::KeyJ),
                (Action::NavRight, KeyCode::KeyL),
                (Action::NavUp, KeyCode::ArrowUp),
                (Action::ConfirmAction, KeyCode::KeyY),
                (Action::ConfirmAction, KeyCode::Enter),
                (Action::NavConfirm, KeyCode::KeyY),
                (Action::NavCancel, KeyCode::KeyN),
                (Action::NavCancel, KeyCode::Escape),
                (Action::ToggleAutorun, KeyCode::KeyR),
                (Action::SelectActiveWindow, KeyCode::KeyF),
                (Action::Heal, KeyCode::KeyH),
                (Action::ToggleFirstPerson, KeyCode::KeyV),
                (Action::ToggleWalk, KeyCode::KeyZ),
                (Action::CameraZoomIn, KeyCode::Period),
                (Action::CameraZoomOut, KeyCode::Comma),
                (Action::OpenChat, KeyCode::Space),
                (Action::OpenMenu, KeyCode::Minus),
                (Action::Screenshot, KeyCode::BracketLeft),
                (Action::ToggleHud, KeyCode::BracketRight),
            ] {
                assert!(
                    b.matches_keycode(action, key),
                    "{preset:?} {action:?} {key:?}"
                );
            }
            assert_eq!(b.get(Action::ToggleLockOn), None, "{preset:?}");
        }
    }

    #[test]
    fn compact_letter_nav_keys_stay_typeable_in_text_entry() {
        use bevy::input::keyboard::Key;
        let b = Preset::Compact2.bindings();
        for (action, letter) in [
            (Action::NavUp, "i"),
            (Action::NavDown, "k"),
            (Action::NavConfirm, "y"),
            (Action::NavCancel, "n"),
        ] {
            let key = Key::Character(letter.into());
            assert!(b.matches_logical(action, &key), "{action:?}");
            assert!(!b.matches_logical_outside_text(action, &key), "{action:?}");
        }
        assert!(b.matches_logical_outside_text(Action::NavUp, &Key::ArrowUp));
        assert!(b.matches_logical_outside_text(Action::NavConfirm, &Key::Enter));
    }

    #[test]
    fn only_compact2_binds_the_turn_keys() {
        for (preset, bound) in [
            (Preset::Compact1, false),
            (Preset::Compact2, true),
            (Preset::Standard, false),
        ] {
            let b = preset.bindings();
            assert_eq!(b.matches_keycode(Action::RotateLeft, KeyCode::KeyQ), bound);
            assert_eq!(b.matches_keycode(Action::RotateRight, KeyCode::KeyE), bound);
        }
    }

    /// Compact 2 zooms with Numpad 9 and Numpad 3 as well as the shared keys
    /// (docs/config-client-local-paired-observations-20261128.json, keyboard-zoom).
    /// Compact 1 and the Full layout were not observed with those keys.
    #[test]
    fn every_size_zooms_on_the_keypad() {
        for preset in Preset::ALL {
            let b = preset.bindings();
            for (action, key) in [
                (Action::CameraZoomIn, KeyCode::Numpad9),
                (Action::CameraZoomOut, KeyCode::Numpad3),
            ] {
                assert!(b.matches_keycode(action, key), "{preset:?} {action:?}");
                let mut keys = bevy::input::ButtonInput::default();
                keys.press(key);
                assert!(b.pressed(action, &keys), "{preset:?} {action:?}");
            }
        }
    }

    #[test]
    fn full_layout_keeps_lock_on_and_leaves_compact_letters_unbound() {
        let b = Preset::Standard.bindings();
        assert_eq!(
            b.get(Action::ToggleLockOn),
            Some(KeyBind::new(KeyCode::KeyH))
        );
        assert_eq!(b.get(Action::Heal), None);
        for (action, key) in [
            (Action::NavUp, KeyCode::KeyI),
            (Action::NavCancel, KeyCode::KeyN),
            (Action::ConfirmAction, KeyCode::KeyY),
            (Action::CameraYawLeft, KeyCode::KeyJ),
        ] {
            assert!(!b.matches_keycode(action, key), "{action:?} {key:?}");
        }
    }

    #[test]
    fn numpad_multiply_is_a_second_h_in_every_preset() {
        for preset in Preset::ALL {
            let b = preset.bindings();
            for action in [Action::ToggleLockOn, Action::Heal] {
                assert_eq!(
                    b.matches_keycode(action, KeyCode::NumpadMultiply),
                    b.matches_keycode(action, KeyCode::KeyH),
                    "{preset:?} {action:?}"
                );
            }
            assert!(
                !b.matches_keycode(Action::ChordHeal, KeyCode::NumpadMultiply),
                "{preset:?}"
            );
        }
    }

    #[test]
    fn slug_round_trip() {
        for preset in Preset::ALL {
            assert_eq!(Preset::from_slug(preset.slug()), Some(*preset));
        }

        assert_eq!(Preset::from_slug("c1"), Some(Preset::Compact1));
        assert_eq!(Preset::from_slug("c2"), Some(Preset::Compact2));
        assert_eq!(Preset::from_slug("full"), Some(Preset::Standard));

        assert_eq!(Preset::from_slug("COMPACT2"), Some(Preset::Compact2));

        assert_eq!(Preset::from_slug("bogus"), None);
    }

    #[test]
    fn custom_falls_back_to_compact2_base() {
        let custom = Preset::Custom.bindings();
        let compact2 = Preset::Compact2.bindings();
        let c1: Vec<_> = custom.iter().collect();
        let c2: Vec<_> = compact2.iter().collect();
        assert_eq!(c1, c2);
    }

    #[test]
    fn every_preset_separates_fishing_keypad_from_camera_arrows() {
        for preset in [Preset::Compact1, Preset::Compact2, Preset::Standard] {
            let bindings = preset.bindings();
            assert_eq!(bindings.key_label(Action::FishingReelLeft), Some("Num4"));
            assert_eq!(bindings.key_label(Action::FishingReelRight), Some("Num6"));
            assert_eq!(bindings.key_label(Action::CameraYawLeft), Some("Left"));
            assert_eq!(bindings.key_label(Action::CameraYawRight), Some("Right"));
        }
    }

    fn chord_keys(mod_key: KeyCode, letter: KeyCode) -> bevy::input::ButtonInput<KeyCode> {
        let mut keys = bevy::input::ButtonInput::default();
        keys.press(mod_key);
        keys.press(letter);
        keys
    }

    #[test]
    fn standard_ctrl_alt_n_cancel_and_y_confirm_but_bare_keys_do_not() {
        use bevy::input::keyboard::Key;
        let b = standard();
        let held = |mods: &[KeyCode]| {
            let mut keys = bevy::input::ButtonInput::<KeyCode>::default();
            for m in mods {
                keys.press(*m);
            }
            keys
        };
        let chord = |mods: &[KeyCode], key| b.logical_chord_action(key, &held(mods));
        assert_eq!(
            chord(&[KeyCode::ControlLeft], KeyCode::KeyN),
            Some(Action::NavCancel)
        );
        assert_eq!(
            chord(&[KeyCode::AltRight], KeyCode::KeyN),
            Some(Action::NavCancel)
        );
        assert_eq!(
            chord(&[KeyCode::ControlLeft], KeyCode::KeyY),
            Some(Action::NavConfirm)
        );
        assert_eq!(
            chord(&[KeyCode::AltLeft], KeyCode::KeyY),
            Some(Action::NavConfirm)
        );
        assert_eq!(chord(&[], KeyCode::KeyN), None);
        assert_eq!(chord(&[], KeyCode::KeyY), None);
        assert_eq!(chord(&[KeyCode::ShiftLeft], KeyCode::KeyN), None);
        assert!(!b.matches_logical(Action::NavCancel, &Key::Character("n".into())));
    }

    #[test]
    fn compact_chords_fire_on_ctrl_or_alt_and_not_on_the_bare_letter() {
        for preset in [Preset::Compact1, Preset::Compact2] {
            let bindings = preset.bindings();
            for (action, letter) in CHORDS {
                for modifier in [KeyCode::ControlLeft, KeyCode::AltRight] {
                    let keys = chord_keys(modifier, letter);
                    assert!(
                        bindings.just_pressed(action, &keys),
                        "{preset:?} {action:?} {modifier:?}"
                    );
                }
                let mut bare = bevy::input::ButtonInput::default();
                bare.press(letter);
                assert!(
                    !bindings.just_pressed(action, &bare),
                    "{preset:?} {action:?}"
                );
                let shifted = chord_keys(KeyCode::ShiftLeft, letter);
                assert!(
                    !bindings.just_pressed(action, &shifted),
                    "{preset:?} {action:?}"
                );
            }
        }
    }

    #[test]
    fn a_chord_does_not_trigger_the_bare_letter_actions() {
        let bindings = Preset::Compact2.bindings();
        let keys = chord_keys(KeyCode::ControlLeft, KeyCode::KeyW);
        assert!(!bindings.pressed(Action::MoveForward, &keys));
        let keys = chord_keys(KeyCode::AltLeft, KeyCode::KeyQ);
        assert!(!bindings.pressed(Action::RotateLeft, &keys));
        assert!(!bindings.pressed(
            Action::NavUp,
            &chord_keys(KeyCode::ControlLeft, KeyCode::KeyI)
        ));
    }

    #[test]
    fn the_full_layout_binds_the_same_chords_once_each() {
        let bindings = Preset::Standard.bindings();
        for (action, letter) in CHORDS {
            for modifier in [KeyCode::ControlLeft, KeyCode::AltLeft] {
                let keys = chord_keys(modifier, letter);
                assert!(bindings.just_pressed(action, &keys), "{action:?}");
                let others = CHORDS
                    .iter()
                    .filter(|(other, _)| *other != action)
                    .filter(|(other, _)| bindings.just_pressed(*other, &keys))
                    .count();
                assert_eq!(others, 0, "{action:?} shares its combination");
            }
            let mut bare = bevy::input::ButtonInput::default();
            bare.press(letter);
            assert!(!bindings.just_pressed(action, &bare), "{action:?}");
        }
    }
}
