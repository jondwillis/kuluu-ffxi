//! Title Config state: the six rows, the values and what each key does.

use bevy::prelude::*;

use super::super::input::LobbyKey;
use super::super::text::entry;
use crate::launcher_store::TitleConfig;

/// Where `/logout` returns. The reference offers the title screen or the
/// character selection screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LogoutDestination {
    TitleScreen,
    SelectCharacter,
}

/// The title Config values, read from the launcher store when the lobby
/// starts and written back on each change.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct TitleSettings(pub TitleConfig);

impl TitleSettings {
    pub(crate) fn logout_destination(&self) -> LogoutDestination {
        if self.0.logout_to_roster {
            LogoutDestination::SelectCharacter
        } else {
            LogoutDestination::TitleScreen
        }
    }
}

/// The title music icons: the newest song, songs 1 to 6, then random.
pub(super) const MUSIC_CHOICES: usize = 8;

/// Slider step in percent. Unverified lead: the reference step size.
pub(super) const SLIDER_STEP: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConfigRow {
    TitleMusic,
    Volume,
    LogoutDestination,
    AspectRatio,
    Gamepad,
    Display,
}

impl ConfigRow {
    /// The reference order, top to bottom.
    pub(super) const ALL: [Self; 6] = [
        Self::TitleMusic,
        Self::Volume,
        Self::LogoutDestination,
        Self::AspectRatio,
        Self::Gamepad,
        Self::Display,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::TitleMusic => "Title Music",
            Self::Volume => "Title Music and Sound Effects Volume",
            Self::LogoutDestination => "Logout Destination",
            Self::AspectRatio => "Background Aspect Ratio",
            Self::Gamepad => "Gamepad Settings",
            Self::Display => "Display Settings",
        }
    }

    /// The help bar entry while the cursor rests on the row. The reference
    /// shows the entry of the highlighted choice. Unverified lead: the help
    /// of music icons 1 to 6, which follows the table order.
    pub(super) fn help(self, settings: &TitleConfig) -> (usize, &'static str) {
        match self {
            Self::TitleMusic => entry::title_music_help(settings.music),
            Self::Volume => entry::TITLE_VOLUME_HELP,
            Self::LogoutDestination if settings.logout_to_roster => entry::LOGOUT_TO_ROSTER_HELP,
            Self::LogoutDestination => entry::LOGOUT_TO_TITLE_HELP,
            Self::AspectRatio => entry::ASPECT_RATIO_HELP,
            Self::Gamepad => entry::GAMEPAD_HELP,
            Self::Display => entry::NO_HELP,
        }
    }
}

/// What a key did to the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ConfigEvent {
    None,
    /// A value changed; write it to the store.
    Changed,
    Close,
}

/// The cursor row of the open window. It starts on the first row each time.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ConfigCursor(pub usize);

impl ConfigCursor {
    pub(super) fn row(self) -> ConfigRow {
        ConfigRow::ALL[self.0.min(ConfigRow::ALL.len() - 1)]
    }

    /// Applies one key. Up and Down stop at the ends; Left and Right pick a
    /// value on the cursor row; Escape closes. Unverified lead: whether the
    /// reference wraps at the ends.
    pub(super) fn apply(&mut self, key: LobbyKey, settings: &mut TitleConfig) -> ConfigEvent {
        match key {
            LobbyKey::Up => self.0 = self.0.saturating_sub(1),
            LobbyKey::Down => self.0 = (self.0 + 1).min(ConfigRow::ALL.len() - 1),
            LobbyKey::Cancel => return ConfigEvent::Close,
            LobbyKey::Left => return step(self.row(), settings, -1),
            LobbyKey::Right => return step(self.row(), settings, 1),
            LobbyKey::Confirm => {}
        }
        ConfigEvent::None
    }
}

fn step(row: ConfigRow, settings: &mut TitleConfig, direction: i8) -> ConfigEvent {
    let before = settings.clone();
    match row {
        ConfigRow::TitleMusic => {
            let next = i16::from(settings.music) + i16::from(direction);
            settings.music = next.clamp(0, MUSIC_CHOICES as i16 - 1) as u8;
        }
        ConfigRow::Volume => settings.volume = slide(settings.volume, direction),
        ConfigRow::AspectRatio => settings.aspect = slide(settings.aspect, direction),
        ConfigRow::LogoutDestination => settings.logout_to_roster = direction > 0,
        ConfigRow::Gamepad | ConfigRow::Display => {}
    }
    if *settings == before {
        ConfigEvent::None
    } else {
        ConfigEvent::Changed
    }
}

fn slide(value: u8, direction: i8) -> u8 {
    let next = i16::from(value) + i16::from(direction) * i16::from(SLIDER_STEP);
    next.clamp(0, 100) as u8
}
