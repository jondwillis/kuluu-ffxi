//! Lobby wording: the lobby text table entries the screens show, and the
//! names the roster info block reads from the install.

use bevy::prelude::*;
use ffxi_dat::menu_text::{MenuTextTable, JOB_NAME_FILE_ID};
use ffxi_dat::xistring::XiStringTable;
use ffxi_dat::zone_short_names::{read_area_short_names, ZONE_SHORT_NAMES_FILE_ID};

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
    pub(crate) const CONFIG_HELP: (usize, &str) = (244, "Change the game's options.");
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

/// Lobby label text: body size with a soft shadow, so it reads over the
/// backdrop scene without a panel behind it.
pub(super) fn label(text: impl Into<String>) -> impl Bundle {
    (
        Text::new(text.into()),
        TextFont {
            font_size: kuluu_render::hud::style::text_size::BODY.into(),
            ..default()
        },
        TextColor(Color::WHITE),
        TextShadow::default(),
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
