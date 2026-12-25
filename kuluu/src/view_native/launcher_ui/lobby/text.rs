//! Lobby wording: the lobby text table entries the screens show, and the
//! names the roster info block reads from the install.

use bevy::prelude::*;
use bevy::text::LetterSpacing;
use ffxi_dat::menu_text::{MenuTextTable, JOB_NAME_FILE_ID};
use ffxi_dat::xistring::XiStringTable;
use ffxi_dat::zone_short_names::{read_area_short_names, ZONE_SHORT_NAMES_FILE_ID};
use kuluu_render::hud::style::{text_outline, text_size, Length};
use kuluu_render::hud::typography::ProportionalFace;

use crate::view_native::DatRootRes;

/// Lobby text table entries (`LOBBY_TEXT_FILE_ID`) with the game 30261102_0
/// text as the fallback.
pub(super) mod entry {
    pub(crate) const SELECT_CHARACTER_HELP: (usize, &str) =
        (100, "Select a character to log on with.");
    pub(crate) const CREATE_CHARACTER_HELP: (usize, &str) = (101, "Create a new character.");
    pub(crate) const DELETE_CHARACTER_HELP: (usize, &str) = (102, "Delete a character.");
    /// Unverified lead: the reference Back help was not captured. This entry
    /// is the table's only "previous screen" line.
    pub(crate) const BACK_HELP: (usize, &str) = (103, "Return to the previous screen.");
    pub(crate) const PLAY_ROSTER_HELP: (usize, &str) = (105, "Select a character to play.");
    pub(crate) const DELETE_ROSTER_HELP: (usize, &str) = (
        106,
        "Select a character to delete. Deleted characters cannot be restored.",
    );
    /// The box that opens on a rename-required character.
    pub(crate) const RENAME_PROMPT: (usize, &str) = (
        218,
        "You need to change this character's name.\nPlease enter a new name.",
    );
    /// The progress line while the server answers a rename.
    pub(crate) const CHECKING_NAME: (usize, &str) = (24, "Checking name.");
    pub(crate) const CONFIG_HELP: (usize, &str) = (244, "Change the game's options.");
    pub(crate) const TITLE_VOLUME_HELP: (usize, &str) = (
        245,
        "Adjust the volume of the title screen music and sound effects.",
    );
    pub(crate) const LOGOUT_TO_TITLE_HELP: (usize, &str) = (
        246,
        "Set the game to return to the title screen upon logging out.",
    );
    pub(crate) const LOGOUT_TO_ROSTER_HELP: (usize, &str) = (
        247,
        "Set the game to return to the character selection screen upon logging out.",
    );
    pub(crate) const ASPECT_RATIO_HELP: (usize, &str) = (
        248,
        "Adjust the background screen proportions to match your monitor's aspect ratio. Recommended for monitors with an aspect ratio other than 4:3.",
    );
    /// The Gamepad row help is not in the lobby text table; the wording is
    /// the observed reference line. The index is out of range, so the
    /// fallback shows.
    pub(crate) const GAMEPAD_HELP: (usize, &str) = (
        usize::MAX,
        "Boots up the FINAL FANTASY XI GAMEPAD Config program.",
    );
    /// The reference shows an empty help line on the Display row.
    pub(crate) const NO_HELP: (usize, &str) = (usize::MAX, "");

    /// The help of title music icon `choice`: 0 the newest song, 1 to 6 the
    /// numbered songs, 7 random.
    pub(crate) fn title_music_help(choice: u8) -> (usize, &'static str) {
        match choice {
            0 => (
                251,
                "Set title music as the title song for the most recent version of the game installed.",
            ),
            1 => (
                252,
                "Set title music as \"Vana'diel March\" from the base game and Rise of the Zilart.",
            ),
            2 => (253, "Set title music as \"Unity\" from Chains of Promathia."),
            3 => (
                254,
                "Set title music as \"Vana'diel March #4\" from Treasures of Aht Urhgan.",
            ),
            4 => (
                255,
                "Set title music as \"Wings of the Goddess\" from the eponymous expansion.",
            ),
            5 => (
                256,
                "Set title music as \"A New Direction\" from Seekers of Adoulin.",
            ),
            6 => (270, "Set title music as \"We Are Vana'diel\"."),
            _ => (
                257,
                "Set title music at random from the various title songs for each version of the game installed.",
            ),
        }
    }
}

/// The entry's installed text, or its fallback.
pub(super) fn lobby_entry(dat: Option<&DatRootRes>, (index, fallback): (usize, &str)) -> String {
    super::super::lobby_dialog::lobby_text(dat, index, fallback)
}

/// The race and gender label for a lobby race id. Only "Hume Male" (id 1) is
/// observed in the reference roster; the other labels follow the creation
/// screen's race order and are unverified.
pub(super) fn race_label(race: u8) -> &'static str {
    match race {
        1 => "Hume Male",
        2 => "Hume Female",
        3 => "Elvaan Male",
        4 => "Elvaan Female",
        5 => "Tarutaru Male",
        6 => "Tarutaru Female",
        7 => "Mithra",
        8 => "Galka",
        _ => "",
    }
}

/// Install names for the roster info block. Empty when no install is set up.
#[derive(Default)]
pub(super) struct RosterNames {
    jobs: Option<MenuTextTable>,
    /// The short area names of the `d_msg` table, which name zones above 255.
    areas: Vec<String>,
    /// File 66 short names, for installs whose `d_msg` table is not read.
    legacy_areas: Vec<String>,
}

impl RosterNames {
    pub(super) fn load(dat: Option<&DatRootRes>) -> Self {
        let Some(root) = dat.and_then(DatRootRes::get) else {
            return Self::default();
        };
        Self {
            jobs: Some(MenuTextTable::open_from_root(root, JOB_NAME_FILE_ID)),
            areas: read_area_short_names(root),
            legacy_areas: XiStringTable::open(root, ZONE_SHORT_NAMES_FILE_ID)
                .map(|table| table.texts())
                .unwrap_or_default(),
        }
    }

    pub(super) fn job(&self, job: u8) -> String {
        self.jobs
            .as_ref()
            .and_then(|table| table.get(u16::from(job)))
            .unwrap_or_default()
            .to_owned()
    }

    /// The short area name, such as "Selbina" or "SSandOria".
    pub(super) fn area(&self, zone_id: u16) -> String {
        let table = if self.areas.is_empty() {
            &self.legacy_areas
        } else {
            &self.areas
        };
        table.get(usize::from(zone_id)).cloned().unwrap_or_default()
    }
}

/// Lobby label text: body size with the thin dark HUD shadow, so it reads over
/// the backdrop scene without a panel behind it. A wider shadow read as
/// doubled text.
pub(super) fn label(text: impl Into<String>) -> impl Bundle {
    (
        Text::new(text.into()),
        TextFont {
            font_size: text_size::BODY.into(),
            ..default()
        },
        TextColor(Color::WHITE),
        text_outline(),
    )
}

/// [`proportional`] at another size and letter spacing.
pub(super) fn proportional_at(
    text: impl Into<String>,
    size: Length,
    tracking_px: f32,
) -> impl Bundle {
    (
        Text::new(text.into()),
        TextFont {
            font_size: size.into(),
            ..default()
        },
        TextColor(Color::WHITE),
        text_outline(),
        ProportionalFace,
        LetterSpacing::Px(tracking_px),
    )
}

/// [`label`] in the proportional list face, for the box prompts, answers and
/// help line the reference draws proportional
/// (docs/ui-check-fixed-pitch-surfaces-implement-084c-w336-20261225.json).
pub(in crate::view_native::launcher_ui) fn proportional(text: impl Into<String>) -> impl Bundle {
    (
        label(text),
        ProportionalFace,
        LetterSpacing::Px(text_size::LIST_ROW_TRACKING_PX),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn race_labels_cover_the_eight_lobby_races() {
        assert_eq!(race_label(1), "Hume Male");
        assert_eq!(race_label(8), "Galka");
        assert_eq!(race_label(0), "");
    }

    /// Without an install the info block shows labels with empty values.
    #[test]
    fn names_are_empty_without_an_install() {
        let names = RosterNames::load(None);
        assert_eq!(names.job(3), "");
        assert_eq!(names.area(248), "");
    }
}
