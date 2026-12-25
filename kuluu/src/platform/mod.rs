//! The one owner of per-OS facts and form-factor detection.
//!
//! [`PlatformProfile`] is computed once per process from the environment, the
//! build target, and (on Linux) the DMI board name. Feature code reads the
//! profile to choose defaults; it does not test `target_os` or Steam
//! environment variables itself.

#[cfg(feature = "native-window")]
pub mod defaults;
#[cfg(feature = "native-window")]
mod plugin;

#[cfg(feature = "native-window")]
pub use plugin::PlatformPlugin;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Environment variables that [`detect`] reads.
const ENV_MARKERS: &[&str] = &[
    "KULUU_FORM_FACTOR",
    "SteamDeck",
    "GAMESCOPE_WAYLAND_DISPLAY",
    "SteamGamepadUI",
    "SteamAppId",
    "SteamGameId",
];

/// Holds the board name on Linux. Jupiter is the Steam Deck LCD and Galileo
/// the Steam Deck OLED.
const DMI_BOARD_NAME: &str = "/sys/class/dmi/id/board_name";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    MacOs,
    Windows,
    Linux,
    Other,
}

impl Os {
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Os::MacOs
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else if cfg!(target_os = "linux") {
            Os::Linux
        } else {
            Os::Other
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormFactor {
    Desktop,
    SteamDeck,
    /// A gamepad-first session that is not a known Deck, such as gamescope
    /// or Steam Big Picture on another handheld.
    Handheld,
}

impl std::str::FromStr for FormFactor {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "desktop" => Ok(FormFactor::Desktop),
            "steamdeck" | "steam-deck" | "deck" => Ok(FormFactor::SteamDeck),
            "handheld" => Ok(FormFactor::Handheld),
            other => Err(format!(
                "KULUU_FORM_FACTOR must be desktop, steam-deck or handheld, not {other:?}"
            )),
        }
    }
}

/// How text entry reaches a player who may have no physical keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnScreenKeyboard {
    /// Steam's overlay keyboard, opened with `steam://open/keyboard`. Only a
    /// Linux process started by Steam can request it this way.
    SteamOsk,
    /// The compositor shows a keyboard when the window enables IME, as
    /// gamescope does.
    Ime,
    /// A physical keyboard is assumed.
    None,
}

/// Facts about the host that change defaults, not code paths.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "native-window", derive(bevy::prelude::Resource))]
pub struct PlatformProfile {
    pub os: Os,
    pub form_factor: FormFactor,
    /// Steam started this process, including as a non-Steam shortcut.
    pub launched_by_steam: bool,
    pub gamescope: bool,
    pub osk: OnScreenKeyboard,
    /// Where `kuluu.log` goes when no `KULUU_LOG_FILE` names a file. `None`
    /// keeps log lines on stderr.
    pub log_dir: Option<PathBuf>,
    /// Why a set `KULUU_FORM_FACTOR` was ignored. Detection runs before the
    /// log exists, so [`PlatformProfile::log_rejected_override`] reports it.
    pub rejected_override: Option<String>,
}

impl Default for PlatformProfile {
    /// A desktop with a terminal and a keyboard: every default stays as it
    /// was before form factors existed.
    fn default() -> Self {
        PlatformProfile {
            os: Os::current(),
            form_factor: FormFactor::Desktop,
            launched_by_steam: false,
            gamescope: false,
            osk: OnScreenKeyboard::None,
            log_dir: None,
            rejected_override: None,
        }
    }
}

impl PlatformProfile {
    /// The profile for this process, detected on first use.
    pub fn current() -> &'static PlatformProfile {
        static PROFILE: OnceLock<PlatformProfile> = OnceLock::new();
        PROFILE.get_or_init(|| detect(&PlatformInputs::capture()))
    }

    /// Warns about an ignored `KULUU_FORM_FACTOR`. Call it once the log is up.
    pub fn log_rejected_override(&self) {
        if let Some(error) = &self.rejected_override {
            tracing::warn!(target: "platform", %error, "ignoring KULUU_FORM_FACTOR");
        }
    }

    /// The launcher starts with its focus ring shown, so the first d-pad
    /// press moves focus instead of only revealing it.
    pub fn pad_first(&self) -> bool {
        self.form_factor != FormFactor::Desktop
    }
}

/// Everything [`detect`] reads, captured so tests can supply fixtures.
#[derive(Debug, Clone, Default)]
pub struct PlatformInputs {
    pub os: Option<Os>,
    pub env: BTreeMap<String, String>,
    pub board_name: Option<String>,
    pub stderr_is_terminal: bool,
    pub exe_dir: Option<PathBuf>,
    /// The `.AppImage` file the runtime exports in `APPIMAGE`.
    pub appimage: Option<PathBuf>,
}

impl PlatformInputs {
    pub fn capture() -> Self {
        let os = Os::current();
        let env = ENV_MARKERS
            .iter()
            .filter_map(|name| Some((name.to_string(), std::env::var(name).ok()?)))
            .collect();
        let board_name = (os == Os::Linux)
            .then(|| std::fs::read_to_string(DMI_BOARD_NAME).ok())
            .flatten();
        PlatformInputs {
            os: Some(os),
            env,
            board_name,
            stderr_is_terminal: std::io::IsTerminal::is_terminal(&std::io::stderr()),
            exe_dir: std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(PathBuf::from)),
            appimage: std::env::var_os("APPIMAGE")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from),
        }
    }

    fn var(&self, name: &str) -> Option<&str> {
        self.env
            .get(name)
            .map(String::as_str)
            .filter(|value| !value.is_empty())
    }

    fn flag(&self, name: &str) -> bool {
        self.var(name).is_some_and(|value| value != "0")
    }
}

/// Derives the profile from captured inputs. An invalid `KULUU_FORM_FACTOR`
/// is kept in [`PlatformProfile::rejected_override`] and detection proceeds.
pub fn detect(inputs: &PlatformInputs) -> PlatformProfile {
    let os = inputs.os.unwrap_or_else(Os::current);
    let deck_board = inputs
        .board_name
        .as_deref()
        .is_some_and(|board| matches!(board.trim(), "Jupiter" | "Galileo"));
    let deck = deck_board || inputs.flag("SteamDeck");
    let gamescope = inputs.var("GAMESCOPE_WAYLAND_DISPLAY").is_some();
    let gamepad_ui = inputs.flag("SteamGamepadUI");
    let launched_by_steam = inputs.flag("SteamAppId") || inputs.flag("SteamGameId");
    let detected = if deck {
        FormFactor::SteamDeck
    } else if gamescope || gamepad_ui {
        FormFactor::Handheld
    } else {
        FormFactor::Desktop
    };
    let (form_factor, rejected_override) =
        match inputs.var("KULUU_FORM_FACTOR").map(str::parse).transpose() {
            Ok(chosen) => (chosen.unwrap_or(detected), None),
            Err(error) => (detected, Some(error)),
        };
    // SteamDeck=1 is present in Desktop Mode too, where Steam may still own
    // the overlay keyboard.
    let osk = if os == Os::Linux && (launched_by_steam || inputs.flag("SteamDeck")) {
        OnScreenKeyboard::SteamOsk
    } else if gamescope {
        OnScreenKeyboard::Ime
    } else {
        OnScreenKeyboard::None
    };
    // Steam Game Mode starts the client with no terminal, so on Linux stderr
    // lines would vanish. On the Deck the executable folder is the deploy
    // folder, which returns the file to the machine that built the client.
    // Inside an AppImage that folder is a read-only mount, so the log goes
    // beside the AppImage file.
    let log_dir = (os == Os::Linux && !inputs.stderr_is_terminal)
        .then(|| {
            inputs
                .appimage
                .as_deref()
                .and_then(Path::parent)
                .map(PathBuf::from)
                .or_else(|| inputs.exe_dir.clone())
        })
        .flatten();
    PlatformProfile {
        os,
        form_factor,
        launched_by_steam,
        gamescope,
        osk,
        log_dir,
        rejected_override,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs(os: Os, env: &[(&str, &str)], board: Option<&str>) -> PlatformInputs {
        PlatformInputs {
            os: Some(os),
            env: env
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            board_name: board.map(str::to_string),
            stderr_is_terminal: true,
            exe_dir: Some(PathBuf::from("/opt/kuluu")),
            appimage: None,
        }
    }

    #[test]
    fn macos_desktop_keeps_every_default() {
        let profile = detect(&inputs(Os::MacOs, &[], None));
        assert_eq!(
            profile,
            PlatformProfile {
                os: Os::MacOs,
                ..PlatformProfile::default()
            }
        );
        assert!(!profile.pad_first());
    }

    #[test]
    fn deck_lcd_board_in_game_mode() {
        let profile = detect(&inputs(
            Os::Linux,
            &[
                ("SteamDeck", "1"),
                ("SteamGameId", "17234893"),
                ("GAMESCOPE_WAYLAND_DISPLAY", "gamescope-0"),
                ("SteamGamepadUI", "1"),
            ],
            Some("Jupiter\n"),
        ));
        assert_eq!(profile.form_factor, FormFactor::SteamDeck);
        assert!(profile.launched_by_steam && profile.gamescope);
        assert_eq!(profile.osk, OnScreenKeyboard::SteamOsk);
        assert!(profile.pad_first());
    }

    #[test]
    fn deck_oled_board_alone_is_a_deck() {
        let profile = detect(&inputs(Os::Linux, &[], Some("Galileo")));
        assert_eq!(profile.form_factor, FormFactor::SteamDeck);
        assert!(!profile.launched_by_steam);
        assert_eq!(profile.osk, OnScreenKeyboard::None);
    }

    #[test]
    fn gamescope_without_a_deck_is_a_handheld() {
        let profile = detect(&inputs(
            Os::Linux,
            &[("GAMESCOPE_WAYLAND_DISPLAY", "gamescope-0")],
            Some("Other Board"),
        ));
        assert_eq!(profile.form_factor, FormFactor::Handheld);
        assert_eq!(profile.osk, OnScreenKeyboard::Ime);
    }

    #[test]
    fn override_wins_and_a_bad_override_is_ignored() {
        let forced = detect(&inputs(
            Os::MacOs,
            &[("KULUU_FORM_FACTOR", "steam-deck")],
            None,
        ));
        assert_eq!(forced.form_factor, FormFactor::SteamDeck);
        assert_eq!(forced.osk, OnScreenKeyboard::None);
        let desk = detect(&inputs(
            Os::Linux,
            &[("KULUU_FORM_FACTOR", "Desktop")],
            Some("Jupiter"),
        ));
        assert_eq!(desk.form_factor, FormFactor::Desktop);
        let bad = detect(&inputs(
            Os::Linux,
            &[("KULUU_FORM_FACTOR", "toaster")],
            Some("Jupiter"),
        ));
        assert_eq!(bad.form_factor, FormFactor::SteamDeck);
        assert!(bad
            .rejected_override
            .is_some_and(|error| error.contains("toaster")));
        assert_eq!(desk.rejected_override, None);
    }

    #[test]
    fn zero_or_empty_markers_do_not_count() {
        let profile = detect(&inputs(
            Os::Linux,
            &[("SteamDeck", "0"), ("SteamGameId", ""), ("SteamAppId", "0")],
            None,
        ));
        assert_eq!(profile.form_factor, FormFactor::Desktop);
        assert!(!profile.launched_by_steam);
        assert_eq!(profile.osk, OnScreenKeyboard::None);
    }

    #[test]
    fn log_dir_only_for_linux_without_a_terminal() {
        let mut linux = inputs(Os::Linux, &[], None);
        assert_eq!(detect(&linux).log_dir, None);
        linux.stderr_is_terminal = false;
        assert_eq!(detect(&linux).log_dir, Some(PathBuf::from("/opt/kuluu")));
        let mut mac = inputs(Os::MacOs, &[], None);
        mac.stderr_is_terminal = false;
        assert_eq!(detect(&mac).log_dir, None);
    }

    #[test]
    fn an_appimage_logs_beside_its_file_not_in_the_mount() {
        let mut linux = inputs(Os::Linux, &[], None);
        linux.exe_dir = Some(PathBuf::from("/tmp/.mount_KuluuAbc/usr/bin"));
        linux.appimage = Some(PathBuf::from(
            "/home/deck/ffxi-client/Kuluu-x86_64.AppImage",
        ));
        assert_eq!(detect(&linux).log_dir, None);
        linux.stderr_is_terminal = false;
        assert_eq!(
            detect(&linux).log_dir,
            Some(PathBuf::from("/home/deck/ffxi-client"))
        );
    }

    #[test]
    fn steam_launch_on_windows_has_no_steam_osk_request() {
        let profile = detect(&inputs(Os::Windows, &[("SteamAppId", "39210")], None));
        assert!(profile.launched_by_steam);
        assert_eq!(profile.osk, OnScreenKeyboard::None);
    }
}
