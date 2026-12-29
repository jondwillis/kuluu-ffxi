//! The presence status the game sends with cmd 4 sub 5 (slot 195).
//!
//! The byte meanings are the retail `gamecore` slot 195/196 reading in
//! `specs/gamecore-slots.session.txt` (game `30261102_0`), named the same way
//! by the reference host's `--pol-status stdio` request data. The lobby and
//! character-select calls were observed on the reference
//! (`docs/playonline-status-request-fields-implement-5f9d-w22-20261228.md`).
//! `authcode::CommunityRequest` names the same offsets from the Viewer's
//! reading; those names are not the game's meanings.

use crate::authcode::REQUEST_PAYLOAD_LEN;

const HANDLE_OFFSET: usize = 0x10;
const CHARACTER_FOUND_OFFSET: usize = 0x11;
const CHARACTER_INDEX_OFFSET: usize = 0x12;
const LOGIN_MODE_OFFSET: usize = 0x13;
const CLASS_OFFSET: usize = 0x14;
const OPEN_STATUS_OFFSET: usize = 0x16;
const FRIEND_AUTH_OFFSET: usize = 0x17;
const CHANGED_OFFSET: usize = 0x18;
const CONST_OFFSET: usize = 0x19;

/// The contents class the game passes for FFXI.
pub const CONTENTS_CLASS_FFXI: u16 = 1;
/// The contents class word starts at 0x3e8 (`0x10075428`), the value the game
/// reports before its lobby status request sets class 1.
pub const CONTENTS_CLASS_DEFAULT: u16 = 0x3E8;

/// The status fields one request carries. A field the game passes as "keep"
/// is carried over from the last request the service accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatusFields {
    /// The handle index 0..63, or `None` when no handle is open.
    pub handle: Option<u8>,
    /// The character's position among the eight the handle links, or `None`
    /// when no character is active.
    pub character: Option<u8>,
    /// Set for the game's mode 0, its login mode. The game keeps the mode
    /// value itself, which is 0 or 1; the body carries 1 when it is 0.
    pub login_mode: bool,
    pub class: u16,
    /// The open status plus one, zero when no handle is open.
    pub open_status_plus1: u8,
    pub friend_auth: bool,
}

impl StatusFields {
    /// The presence the game holds after PlayOnline sign-in, before its own
    /// lobby status request: handle 0, no character, mode 1, open status 0,
    /// contents class 0x3e8 (`specs/gamecore-slots.presence.txt`, slots
    /// 189/190/204/206/207). The friend-authorisation value is not recorded;
    /// zero is assumed.
    pub fn initial() -> Self {
        Self {
            handle: Some(0),
            character: None,
            login_mode: false,
            class: CONTENTS_CLASS_DEFAULT,
            open_status_plus1: 1,
            friend_auth: false,
        }
    }

    /// The game's lobby call: `(-2, -1, 0, -2, -1, 1)`, which keeps the handle,
    /// names no character, sets mode 0 and contents class 1.
    pub fn lobby(self) -> Self {
        Self {
            character: None,
            login_mode: true,
            class: CONTENTS_CLASS_FFXI,
            ..self
        }
    }

    /// The game's character-select call: `(handle, position, 0, -2, -1, 1)`.
    pub fn character_selected(self, handle: u8, position: u8) -> Self {
        Self {
            handle: Some(handle),
            character: Some(position),
            login_mode: true,
            class: CONTENTS_CLASS_FFXI,
            ..self
        }
    }

    /// The 0x24-byte request body. The changed flag is set because the game
    /// sends a request only when a field changed or on the first call; every
    /// call this type builds changes mode or class from the sign-in values.
    pub fn payload(&self) -> [u8; REQUEST_PAYLOAD_LEN] {
        let mut body = [0u8; REQUEST_PAYLOAD_LEN];
        let handle = self.handle.unwrap_or(0);
        body[HANDLE_OFFSET] = handle;
        body[CHARACTER_FOUND_OFFSET] = u8::from(self.character.is_some());
        body[CHARACTER_INDEX_OFFSET] = self.character.unwrap_or(0);
        body[LOGIN_MODE_OFFSET] = u8::from(self.login_mode);
        body[CLASS_OFFSET..CLASS_OFFSET + 2].copy_from_slice(&self.class.to_le_bytes());
        body[OPEN_STATUS_OFFSET] = if self.handle.is_some() {
            self.open_status_plus1
        } else {
            0
        };
        body[FRIEND_AUTH_OFFSET] = u8::from(self.friend_auth);
        body[CHANGED_OFFSET] = 1;
        body[CONST_OFFSET] = 1;
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lobby_form_is_the_games_lobby_call() {
        let body = StatusFields::initial().lobby().payload();
        assert_eq!(&body[..0x10], &[0u8; 0x10]);
        // handle kept 0, no character, mode 0 -> 1, class 1, openstat+1 1,
        // friendauth 0, changed 1, constant 1.
        assert_eq!(&body[0x10..0x1A], &[0, 0, 0, 1, 1, 0, 1, 0, 1, 1]);
    }

    #[test]
    fn character_select_names_the_handle_and_the_character_slot() {
        let fields = StatusFields::initial().lobby().character_selected(2, 5);
        let body = fields.payload();
        assert_eq!(&body[0x10..0x14], &[2, 1, 5, 1]);
        assert_eq!(&body[0x14..0x16], &[1, 0]);
        assert_eq!(body[0x16], 1);
        assert_eq!(&body[0x18..0x1A], &[1, 1]);
    }

    #[test]
    fn no_handle_zeroes_the_open_status() {
        let mut fields = StatusFields::initial().lobby();
        fields.handle = None;
        fields.open_status_plus1 = 3;
        assert_eq!(fields.payload()[0x16], 0);
    }
}
