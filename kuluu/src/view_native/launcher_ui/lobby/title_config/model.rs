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

/// Volume slider step in percent, as the reference steps it.
const VOLUME_STEP: u8 = 1;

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

    /// The help bar entry while the cursor rests on the row. The Title Music
    /// row shows the entry of the icon under `music_cursor`, not of the
    /// selected one.
    pub(super) fn help(self, settings: &TitleConfig, music_cursor: u8) -> (usize, &'static str) {
        match self {
            Self::TitleMusic => entry::title_music_help(music_cursor),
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
    /// Left (`-1`) or Right (`1`) inside the Background Aspect Ratio slider. The level is
    /// Config > Misc. 2's, not a title value.
    StepAspect(i8),
    /// The Gamepad button: show the button assignments.
    OpenGamepad,
    /// The Display button: show the graphics screen.
    OpenDisplay,
    Close,
}

/// The cursor of the open window. It starts on the first row and the first
/// music icon each time.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ConfigCursor {
    pub row: usize,
    /// The icon under the Title Music cursor. Confirm selects it.
    pub music: u8,
    /// Whether Confirm entered a slider, where Left and Right step it.
    pub editing: bool,
}

impl ConfigCursor {
    pub(super) fn row(self) -> ConfigRow {
        ConfigRow::ALL[self.row.min(ConfigRow::ALL.len() - 1)]
    }

    /// Applies one key. Up and Down stop at the ends. On Title Music, Left and
    /// Right move the icon cursor and Confirm selects. On the volume and aspect rows,
    /// Confirm enters and leaves the slider; inside it, Up and Down do nothing
    /// and Escape leaves the slider only. Unverified lead: whether the
    /// reference wraps at the ends.
    pub(super) fn apply(&mut self, key: LobbyKey, settings: &mut TitleConfig) -> ConfigEvent {
        if self.editing {
            match key {
                LobbyKey::Left => return step(self.row(), settings, -1),
                LobbyKey::Right => return step(self.row(), settings, 1),
                LobbyKey::Confirm | LobbyKey::Cancel => self.editing = false,
                LobbyKey::Up | LobbyKey::Down => {}
            }
            return ConfigEvent::None;
        }
        match key {
            LobbyKey::Up => self.row = self.row.saturating_sub(1),
            LobbyKey::Down => self.row = (self.row + 1).min(ConfigRow::ALL.len() - 1),
            LobbyKey::Cancel => return ConfigEvent::Close,
            LobbyKey::Left => return self.sideways(settings, -1),
            LobbyKey::Right => return self.sideways(settings, 1),
            LobbyKey::Confirm => match self.row() {
                ConfigRow::TitleMusic if settings.music != self.music => {
                    settings.music = self.music;
                    return ConfigEvent::Changed;
                }
                ConfigRow::Volume | ConfigRow::AspectRatio => self.editing = true,
                ConfigRow::Gamepad => return ConfigEvent::OpenGamepad,
                ConfigRow::Display => return ConfigEvent::OpenDisplay,
                _ => {}
            },
        }
        ConfigEvent::None
    }

    fn sideways(&mut self, settings: &mut TitleConfig, direction: i8) -> ConfigEvent {
        match self.row() {
            ConfigRow::TitleMusic => {
                let next = i16::from(self.music) + i16::from(direction);
                self.music = next.clamp(0, MUSIC_CHOICES as i16 - 1) as u8;
                ConfigEvent::None
            }
            ConfigRow::Volume | ConfigRow::AspectRatio => ConfigEvent::None,
            row => step(row, settings, direction),
        }
    }
}

fn step(row: ConfigRow, settings: &mut TitleConfig, direction: i8) -> ConfigEvent {
    let before = settings.clone();
    match row {
        ConfigRow::Volume => settings.volume = slide(settings.volume, direction, VOLUME_STEP),
        ConfigRow::AspectRatio => return ConfigEvent::StepAspect(direction),
        ConfigRow::LogoutDestination => settings.logout_to_roster = direction > 0,
        ConfigRow::TitleMusic | ConfigRow::Gamepad | ConfigRow::Display => {}
    }
    if *settings == before {
        ConfigEvent::None
    } else {
        ConfigEvent::Changed
    }
}

fn slide(value: u8, direction: i8, step: u8) -> u8 {
    let next = i16::from(value) + i16::from(direction) * i16::from(step);
    next.clamp(0, 100) as u8
}
