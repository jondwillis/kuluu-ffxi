//! Key names mapped to their physical key codes.

use bevy::input::keyboard::{Key, KeyCode};

pub(super) fn char_keycode(c: char) -> Option<KeyCode> {
    let kc = match c {
        'a' => KeyCode::KeyA,
        'b' => KeyCode::KeyB,
        'c' => KeyCode::KeyC,
        'd' => KeyCode::KeyD,
        'e' => KeyCode::KeyE,
        'f' => KeyCode::KeyF,
        'g' => KeyCode::KeyG,
        'h' => KeyCode::KeyH,
        'i' => KeyCode::KeyI,
        'j' => KeyCode::KeyJ,
        'k' => KeyCode::KeyK,
        'l' => KeyCode::KeyL,
        'm' => KeyCode::KeyM,
        'n' => KeyCode::KeyN,
        'o' => KeyCode::KeyO,
        'p' => KeyCode::KeyP,
        'q' => KeyCode::KeyQ,
        'r' => KeyCode::KeyR,
        's' => KeyCode::KeyS,
        't' => KeyCode::KeyT,
        'u' => KeyCode::KeyU,
        'v' => KeyCode::KeyV,
        'w' => KeyCode::KeyW,
        'x' => KeyCode::KeyX,
        'y' => KeyCode::KeyY,
        'z' => KeyCode::KeyZ,
        _ => return None,
    };
    Some(kc)
}

pub(super) fn digit_keycode(c: char) -> Option<KeyCode> {
    Some(match c {
        '0' => KeyCode::Digit0,
        '1' => KeyCode::Digit1,
        '2' => KeyCode::Digit2,
        '3' => KeyCode::Digit3,
        '4' => KeyCode::Digit4,
        '5' => KeyCode::Digit5,
        '6' => KeyCode::Digit6,
        '7' => KeyCode::Digit7,
        '8' => KeyCode::Digit8,
        _ => KeyCode::Digit9,
    })
}

/// Punctuation and Insert keys, by the character or by a spelled-out name. Lower-case input.
pub(super) fn punctuation_key(name: &str) -> Option<(KeyCode, Key)> {
    let (code, text) = match name {
        ";" | "semicolon" => (KeyCode::Semicolon, ";"),
        "\\" | "backslash" => (KeyCode::Backslash, "\\"),
        "'" | "quote" | "apostrophe" => (KeyCode::Quote, "'"),
        "`" | "backquote" | "backtick" | "grave" => (KeyCode::Backquote, "`"),
        "=" => (KeyCode::Equal, "="),
        "insert" | "ins" => return Some((KeyCode::Insert, Key::Insert)),
        _ => return None,
    };
    Some((code, Key::Character(text.into())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::key_drive::KeyMsg;

    #[test]
    fn resolve_punctuation_and_insert_names() {
        let cases = [
            (&[";", "semicolon"][..], KeyCode::Semicolon, ";"),
            (&["\\", "backslash"][..], KeyCode::Backslash, "\\"),
            (&["'", "quote", "apostrophe"][..], KeyCode::Quote, "'"),
            (
                &["`", "backquote", "backtick", "grave"][..],
                KeyCode::Backquote,
                "`",
            ),
            (&["=", "equal"][..], KeyCode::Equal, "="),
        ];
        for (names, physical, text) in cases {
            for name in names {
                let (kc, lk) = KeyMsg::resolve(name).unwrap();
                assert_eq!(kc, physical, "{name}");
                assert_eq!(lk, Key::Character(text.into()), "{name}");
            }
        }
        for name in ["Insert", "ins"] {
            assert_eq!(KeyMsg::resolve(name), Some((KeyCode::Insert, Key::Insert)));
        }
    }

    #[test]
    fn tap_line_parses() {
        assert!(matches!(
            crate::view_native::key_drive::KeyMsg::from_json_line(r#"{"key":"Enter"}"#),
            Some(crate::view_native::key_drive::KeyMsg::Tap(k)) if k == "enter"
        ));
    }

    #[test]
    fn hold_lines_parse() {
        assert!(matches!(
            crate::view_native::key_drive::KeyMsg::from_json_line(r#"{"key":"W","down":true}"#),
            Some(crate::view_native::key_drive::KeyMsg::Press(_))
        ));
        assert!(matches!(
            crate::view_native::key_drive::KeyMsg::from_json_line(r#"{"key":"w","up":true}"#),
            Some(crate::view_native::key_drive::KeyMsg::Release(k)) if k == "w"
        ));
    }

    #[test]
    fn typed_capitals_keep_their_case() {
        assert_eq!(
            crate::view_native::key_drive::typed_key_parts('E').1,
            Key::Character("E".into())
        );
        assert_eq!(
            crate::view_native::key_drive::typed_key_parts('e').1,
            Key::Character("e".into())
        );
        assert_eq!(
            crate::view_native::key_drive::typed_key_parts('E').0,
            crate::view_native::key_drive::typed_key_parts('e').0
        );
    }

    #[test]
    fn text_line_parses() {
        assert!(matches!(
            crate::view_native::key_drive::KeyMsg::from_json_line(r#"{"text":"abc123"}"#),
            Some(crate::view_native::key_drive::KeyMsg::Type(t)) if t == "abc123"
        ));
    }

    /// .is_none() rather than assert_eq!(.., None): rkyv's cross-type
    /// PartialEq impls (via ffxi-nav-recast) break bare-None inference in
    /// assert_eq!.
    #[test]
    fn unknown_lines_rejected() {
        assert!(crate::view_native::key_drive::KeyMsg::from_json_line("not json").is_none());
        assert!(crate::view_native::key_drive::KeyMsg::from_json_line(r#"{"foo":1}"#).is_none());
    }
}
