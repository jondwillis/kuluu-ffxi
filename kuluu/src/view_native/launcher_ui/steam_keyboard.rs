//! Asks Steam to show its on-screen keyboard when a launcher text field is entered.
//!
//! Game Mode gives the client a gamepad and trackpads and no keyboard. Steam
//! types into the focused window from its own overlay keyboard, which an app
//! that does not use SDL text input has to request. Steam handles the
//! `steam://open/keyboard` URL for that. The request is unverified on a Deck
//! until a Game Mode log shows the keyboard opening.

use std::time::{Duration, Instant};

use crate::platform::{OnScreenKeyboard, PlatformProfile};

/// A click reaches the observer once per ancestor it bubbles through, and a
/// second request while the keyboard is up would toggle it shut.
const REQUEST_COOLDOWN: Duration = Duration::from_millis(1500);

/// Sent when pad text entry starts on a field; [`osk_system`] turns it into
/// the platform keyboard request.
#[derive(bevy::prelude::Message, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct OskRequest;

/// Forwards each [`OskRequest`] to the Steam keyboard request.
pub(super) fn osk_system(
    mut requests: bevy::prelude::MessageReader<OskRequest>,
    mut state: bevy::prelude::Local<SteamKeyboardRequests>,
    profile: bevy::prelude::Res<PlatformProfile>,
) {
    if requests.read().next().is_some() {
        request(&profile, &mut state);
    }
}

#[derive(Default)]
pub(super) struct SteamKeyboardRequests {
    last: Option<Instant>,
}

impl SteamKeyboardRequests {
    fn due(&mut self, now: Instant) -> bool {
        if self
            .last
            .is_some_and(|at| now.duration_since(at) < REQUEST_COOLDOWN)
        {
            return false;
        }
        self.last = Some(now);
        true
    }
}

/// Only a Steam-started Linux process has a Steam keyboard to ask for. An
/// IME keyboard opens from the window's IME state and needs no request.
fn wants_steam_keyboard(profile: &PlatformProfile) -> bool {
    profile.osk == OnScreenKeyboard::SteamOsk
}

/// Opens the Steam keyboard when the profile says Steam owns it.
pub(super) fn request(profile: &PlatformProfile, state: &mut SteamKeyboardRequests) {
    if !wants_steam_keyboard(profile) || !state.due(Instant::now()) {
        return;
    }
    match std::process::Command::new("xdg-open")
        .arg("steam://open/keyboard")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(_) => tracing::info!(target: "launcher_input", "asked Steam to open its keyboard"),
        Err(error) => {
            tracing::warn!(target: "launcher_input", %error, "could not ask Steam for its keyboard")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_osk(osk: OnScreenKeyboard) -> PlatformProfile {
        PlatformProfile {
            osk,
            ..PlatformProfile::default()
        }
    }

    #[test]
    fn only_a_steam_osk_profile_asks_steam() {
        assert!(wants_steam_keyboard(&with_osk(OnScreenKeyboard::SteamOsk)));
        assert!(!wants_steam_keyboard(&with_osk(OnScreenKeyboard::Ime)));
        assert!(!wants_steam_keyboard(&with_osk(OnScreenKeyboard::None)));
        assert!(!wants_steam_keyboard(&PlatformProfile::default()));
    }

    #[test]
    fn requests_inside_the_cooldown_are_dropped() {
        let mut requests = SteamKeyboardRequests::default();
        let start = Instant::now();
        assert!(requests.due(start));
        assert!(!requests.due(start + Duration::from_millis(300)));
        assert!(requests.due(start + REQUEST_COOLDOWN));
    }
}
