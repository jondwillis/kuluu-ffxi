//! Asks Steam to show its on-screen keyboard when a launcher text field is entered.
//!
//! Game Mode gives the client a gamepad and trackpads and no keyboard. Steam
//! types into the focused window from its own overlay keyboard, which an app
//! that does not use SDL text input has to request. Steam handles the
//! `steam://open/keyboard` URL for that. The request is unverified on a Deck
//! until a Game Mode log shows the keyboard opening.

use std::time::{Duration, Instant};

// Only the Linux request path (and the tests) reads the items below; other targets keep them
// compiled so one definition serves every platform.

/// Steam sets one of these for every game it starts, including non-Steam
/// shortcuts. `SteamDeck=1` is set on a Deck in both modes.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn started_by_steam(var: impl Fn(&str) -> Option<String>) -> bool {
    ["SteamGameId", "SteamAppId", "SteamDeck"]
        .iter()
        .any(|name| var(name).is_some_and(|value| !value.is_empty() && value != "0"))
}

/// A click reaches the observer once per ancestor it bubbles through, and a
/// second request while the keyboard is up would toggle it shut.
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
const REQUEST_COOLDOWN: Duration = Duration::from_millis(1500);

/// Sent when pad text entry starts on a field; [`osk_system`] turns it into
/// the platform keyboard request.
#[derive(bevy::prelude::Message, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct OskRequest;

/// Forwards each [`OskRequest`] to the Steam keyboard request.
pub(super) fn osk_system(
    mut requests: bevy::prelude::MessageReader<OskRequest>,
    mut state: bevy::prelude::Local<SteamKeyboardRequests>,
) {
    if requests.read().next().is_some() {
        request(&mut state);
    }
}

#[derive(Default)]
pub(super) struct SteamKeyboardRequests {
    #[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
    last: Option<Instant>,
}

#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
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

/// Opens the Steam keyboard when this process runs under Steam on Linux.
#[cfg(target_os = "linux")]
pub(super) fn request(state: &mut SteamKeyboardRequests) {
    if !started_by_steam(|name| std::env::var(name).ok()) || !state.due(Instant::now()) {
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

#[cfg(not(target_os = "linux"))]
pub(super) fn request(_state: &mut SteamKeyboardRequests) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
        }
    }

    #[test]
    fn a_process_outside_steam_never_asks() {
        assert!(!started_by_steam(env(&[])));
        assert!(!started_by_steam(env(&[
            ("SteamDeck", "0"),
            ("SteamGameId", "")
        ])));
    }

    #[test]
    fn any_steam_launch_marker_counts() {
        assert!(started_by_steam(env(&[("SteamGameId", "17234893")])));
        assert!(started_by_steam(env(&[("SteamDeck", "1")])));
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
