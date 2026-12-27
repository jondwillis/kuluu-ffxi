//! Status list labels and help lines from the installed game data.
//!
//! The help line of every Status row is an entry of the menu help table
//! (`ffxi_dat::menu_text::MENU_HELP_FILE_ID`); the indices are the same on
//! games 30261006_0 and 30261102_0. Most row labels are drawn button text
//! with no entry in the text tables, so they stay as literals in
//! [`super::status_panel::STATUS_ENTRIES`]. The last row is the exception:
//! game 30261102_0 renamed it from "Alter Ego Points" to "Trust Ascension",
//! appended that name to the label table and appended the new help line
//! (`status_list` in `docs/november-game-data-diff.json`). The row's text
//! therefore follows the install.

use bevy::prelude::*;
use ffxi_dat::zone_short_names::read_area_short_names;
use ffxi_dat::MenuTextTable;

use super::menu::DynamicMenu;
use super::status_panel::StatusEntryKind;
use kuluu_render_core::dat_root::SharedDatRoot;

/// Label-table entry that game 30261102_0 appended: "Trust Ascension".
pub const TRUST_ASCENSION_LABEL: u16 = 201;

/// Help-table entry of the Trust Ascension row on game 30261102_0.
pub const TRUST_ASCENSION_HELP: u16 = 1099;

/// Help-table entry of the Alter Ego Points row on game 30261006_0.
pub const ALTER_EGO_POINTS_HELP: u16 = 1096;

/// Entries of the menu label table (`MENU_LABEL_FILE_ID`) that name the
/// master level lines of the Status panel.
pub const MASTER_LEVEL_LABEL: u16 = 515;
pub const EXEMPLAR_POINTS_LABEL: u16 = 516;
pub const NEXT_MASTER_LEVEL_LABEL: u16 = 517;

/// Help-table entry of the Profile page's title line; the title name follows.
pub const PROFILE_TITLE_HELP: u16 = 78;

/// The reference's placeholder for a value the server has not sent.
pub const MISSING_VALUE: &str = "—";

/// Which name the install gives the Status list's last row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AlterEgoRow {
    /// Games up to 30261006_0, and any install whose tables are unavailable.
    #[default]
    AlterEgoPoints,
    /// Game 30261102_0 and later: the label table holds the new name.
    TrustAscension,
}

impl AlterEgoRow {
    pub fn label(self) -> &'static str {
        match self {
            Self::AlterEgoPoints => "Alter Ego Points",
            Self::TrustAscension => "Trust Ascension",
        }
    }

    fn help_index(self) -> u16 {
        match self {
            Self::AlterEgoPoints => ALTER_EGO_POINTS_HELP,
            Self::TrustAscension => TRUST_ASCENSION_HELP,
        }
    }

    /// The October line, used when the help table is unavailable.
    fn fallback_help(self) -> &'static str {
        match self {
            Self::AlterEgoPoints => {
                "Displays Categories for which alter ego points may be spent to increase attributes."
            }
            Self::TrustAscension => "View Faith Points and change Celestite for each alter ego type.",
        }
    }
}

/// The menu label, help and job-name tables of the selected install. All are
/// empty on builds whose entry indices are unobserved.
#[derive(Resource, Default)]
pub struct StatusText {
    pub labels: MenuTextTable,
    pub help: MenuTextTable,
    pub jobs: MenuTextTable,
    /// The menu label table, which holds the master level line labels.
    pub menu: MenuTextTable,
    /// Title names indexed by title id.
    pub titles: MenuTextTable,
    /// Race names indexed by race look minus one.
    pub races: MenuTextTable,
    /// Area short names indexed by zone id.
    pub area_short_names: Vec<String>,
}

impl StatusText {
    /// An entry of the menu help table, or `None` without the table.
    pub fn menu_help(&self, index: u16) -> Option<&str> {
        self.help.get(index)
    }

    /// The game's name for a job id. The build-time list fills in when the
    /// table is unavailable, and also bounds the ids: the table continues
    /// past the last job with placeholder entries.
    pub fn job_name(&self, job: u8) -> Option<&str> {
        let fallback = ffxi_vocab::job_names::lookup(job.into())?;
        Some(
            self.jobs
                .get(job.into())
                .filter(|name| !name.is_empty())
                .unwrap_or(fallback),
        )
    }

    /// A master level line label, with the October text when the table is
    /// unavailable.
    pub fn master_label(&self, index: u16) -> &str {
        let fallback = match index {
            MASTER_LEVEL_LABEL => "M. Level",
            EXEMPLAR_POINTS_LABEL => "Exemplar Points",
            _ => "Next M. Level",
        };
        self.menu
            .get(index)
            .filter(|label| !label.is_empty())
            .unwrap_or(fallback)
    }

    /// The title name for a title id, or `None` for no title.
    pub fn title_name(&self, id: u16) -> Option<&str> {
        self.titles.get(id).filter(|name| !name.is_empty())
    }

    /// The Profile help line: the "Title: " prefix and the earned title name.
    pub fn title_help(&self, id: u16) -> String {
        let prefix = self
            .help
            .get(PROFILE_TITLE_HELP)
            .filter(|line| !line.is_empty())
            .unwrap_or("Title: ");
        format!("{prefix}{}", self.title_name(id).unwrap_or(MISSING_VALUE))
    }

    /// The race name of a race look byte (1 Hume Male through 8 Galka). The
    /// look byte 0 draws as Hume. The table entry's first word is the race.
    pub fn race_name(&self, race: u8) -> &str {
        const FALLBACK: [&str; 8] = [
            "Hume", "Hume", "Elvaan", "Elvaan", "Tarutaru", "Tarutaru", "Mithra", "Galka",
        ];
        let look = race.clamp(1, 8);
        self.races
            .get(u16::from(look - 1))
            .and_then(|name| name.split_whitespace().next())
            .unwrap_or(FALLBACK[usize::from(look - 1)])
    }

    /// The area short name for a zone id, such as "SSandOria" for 230.
    pub fn area_short_name(&self, zone: u16) -> Option<&str> {
        self.area_short_names
            .get(usize::from(zone))
            .filter(|name| !name.is_empty())
            .map(String::as_str)
    }

    /// The Prestige line label from the menu label table.
    pub fn prestige_label(&self) -> &str {
        self.menu
            .get(super::currencies::PRESTIGE_LABEL)
            .filter(|label| !label.is_empty())
            .unwrap_or("Prestige")
    }

    pub fn alter_ego_row(&self) -> AlterEgoRow {
        if self
            .labels
            .get(TRUST_ASCENSION_LABEL)
            .is_some_and(|label| !label.is_empty())
        {
            AlterEgoRow::TrustAscension
        } else {
            AlterEgoRow::AlterEgoPoints
        }
    }

    /// The help line the reference shows with the cursor on this row.
    pub fn help(&self, kind: StatusEntryKind) -> &str {
        let row = self.alter_ego_row();
        self.help
            .get(help_index(kind, row))
            .filter(|line| !line.is_empty())
            .unwrap_or_else(|| fallback_help(kind, row))
    }
}

/// The October line for a row, for hosts without [`StatusTextPlugin`].
pub fn default_help(kind: StatusEntryKind) -> &'static str {
    fallback_help(kind, AlterEgoRow::default())
}

fn help_index(kind: StatusEntryKind, row: AlterEgoRow) -> u16 {
    match kind {
        StatusEntryKind::Profile => 480,
        StatusEntryKind::JobLevels => 481,
        StatusEntryKind::MasterLevels => 1053,
        StatusEntryKind::CombatSkill => 482,
        StatusEntryKind::MagicSkill => 483,
        StatusEntryKind::CraftSkill => 484,
        StatusEntryKind::Currencies | StatusEntryKind::Currencies2 => 720,
        StatusEntryKind::Unity => 885,
        StatusEntryKind::PlayTime => 476,
        StatusEntryKind::MeritPoints => 606,
        StatusEntryKind::JobPoints => 799,
        StatusEntryKind::AlterEgoPoints => row.help_index(),
    }
}

/// The lines the reference showed on game 30261006_0, for installs without a
/// readable help table.
fn fallback_help(kind: StatusEntryKind, row: AlterEgoRow) -> &'static str {
    match kind {
        StatusEntryKind::Profile => "View your profile including current allegiance and title.",
        StatusEntryKind::JobLevels => "View all job levels achieved so far.",
        StatusEntryKind::MasterLevels => "View all master levels achieved so far.",
        StatusEntryKind::CombatSkill => "View current combat skills.",
        StatusEntryKind::MagicSkill => "View current magic skills.",
        StatusEntryKind::CraftSkill => "View current craft skills.",
        StatusEntryKind::Currencies | StatusEntryKind::Currencies2 => {
            "Displays the currencies earned from various pieces of content."
        }
        StatusEntryKind::Unity => "Display a list of items related to Unity Concord.",
        StatusEntryKind::PlayTime => "Display total time spent in Vana'diel.",
        StatusEntryKind::MeritPoints => {
            "Specialize your character by trading merit points for various skill and attribute adjustments."
        }
        StatusEntryKind::JobPoints => "Displays the list of jobs to which you may apply job points.",
        StatusEntryKind::AlterEgoPoints => row.fallback_help(),
    }
}

/// Loads [`StatusText`] from the install and tells the menu list which name
/// the last Status row has. Omitting it leaves the October text.
pub struct StatusTextPlugin;

impl Plugin for StatusTextPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StatusText>()
            .init_resource::<DynamicMenu>()
            .add_systems(
                Update,
                load_status_text.run_if(resource_exists_and_changed::<SharedDatRoot>),
            );
    }
}

/// Re-reads the tables whenever the launcher swaps the install.
fn load_status_text(
    root: Res<SharedDatRoot>,
    mut text: ResMut<StatusText>,
    mut dynamic: ResMut<DynamicMenu>,
) {
    *text = match root.get() {
        Some(root) => StatusText {
            labels: MenuTextTable::open_from_root(
                root,
                ffxi_dat::menu_text::MENU_ROW_LABEL_FILE_ID,
            ),
            help: MenuTextTable::open_from_root(root, ffxi_dat::menu_text::MENU_HELP_FILE_ID),
            jobs: MenuTextTable::open_from_root(root, ffxi_dat::menu_text::JOB_NAME_FILE_ID),
            menu: MenuTextTable::open_from_root(root, ffxi_dat::menu_text::MENU_LABEL_FILE_ID),
            titles: MenuTextTable::open_from_root(root, ffxi_dat::menu_text::TITLE_NAME_FILE_ID),
            races: MenuTextTable::open_from_root(root, ffxi_dat::menu_text::RACE_NAME_FILE_ID),
            area_short_names: read_area_short_names(root),
        },
        None => StatusText::default(),
    };
    dynamic.status_alter_ego_row = text.alter_ego_row();
}

/// A menu text table of the given entries for tests.
#[cfg(test)]
pub(crate) fn test_table(entries: &[(u16, &str)]) -> MenuTextTable {
    let len = entries
        .iter()
        .map(|(i, _)| *i as usize + 1)
        .max()
        .unwrap_or(0);
    let mut rows = vec![String::new(); len];
    for (i, text) in entries {
        rows[*i as usize] = text.to_string();
    }
    MenuTextTable::from_entries(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(entries: &[(u16, &str)]) -> MenuTextTable {
        test_table(entries)
    }

    #[test]
    fn the_last_row_follows_the_install() {
        let october = StatusText {
            labels: table(&[(200, "Category")]),
            help: table(&[(ALTER_EGO_POINTS_HELP, "October line")]),
            ..Default::default()
        };
        assert_eq!(october.alter_ego_row(), AlterEgoRow::AlterEgoPoints);
        assert_eq!(
            october.help(StatusEntryKind::AlterEgoPoints),
            "October line"
        );

        let november = StatusText {
            labels: table(&[(TRUST_ASCENSION_LABEL, "Trust Ascension")]),
            help: table(&[(TRUST_ASCENSION_HELP, "November line")]),
            ..Default::default()
        };
        assert_eq!(november.alter_ego_row(), AlterEgoRow::TrustAscension);
        assert_eq!(
            november.help(StatusEntryKind::AlterEgoPoints),
            "November line"
        );
    }

    #[test]
    fn job_names_come_from_the_table_within_the_known_ids() {
        let text = StatusText {
            jobs: table(&[(18, "Puppetmaster"), (23, "???")]),
            ..Default::default()
        };
        assert_eq!(text.job_name(18), Some("Puppetmaster"));
        assert_eq!(
            text.job_name(3),
            Some("White Mage"),
            "empty entry falls back"
        );
        assert_eq!(text.job_name(23), None);
    }

    #[test]
    fn missing_tables_keep_the_october_text() {
        let text = StatusText::default();
        assert_eq!(text.alter_ego_row().label(), "Alter Ego Points");
        assert_eq!(
            text.help(StatusEntryKind::JobLevels),
            "View all job levels achieved so far."
        );
    }

    /// Reads both installs when they are present. The strings are the ones
    /// observed in the reference Status list on each build.
    #[test]
    fn both_installs_give_their_observed_text() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../build/game-installs");
        for (game, label, help) in [
            (
                "30261006_0",
                "Alter Ego Points",
                "Displays Categories for which alter ego points may be spent to increase attributes.",
            ),
            (
                "30261102_0",
                "Trust Ascension",
                "View Faith Points and change Celestite for each alter ego type.",
            ),
        ] {
            let Ok(dat) = ffxi_dat::DatRoot::open(root.join(game)) else {
                eprintln!("skip: install {game} not present");
                continue;
            };
            let text = StatusText {
                labels: MenuTextTable::open_from_root(
                    &dat,
                    ffxi_dat::menu_text::MENU_ROW_LABEL_FILE_ID,
                ),
                help: MenuTextTable::open_from_root(&dat, ffxi_dat::menu_text::MENU_HELP_FILE_ID),
                jobs: MenuTextTable::open_from_root(&dat, ffxi_dat::menu_text::JOB_NAME_FILE_ID),
                menu: MenuTextTable::open_from_root(&dat, ffxi_dat::menu_text::MENU_LABEL_FILE_ID),
                titles: MenuTextTable::open_from_root(&dat, ffxi_dat::menu_text::TITLE_NAME_FILE_ID),
                races: MenuTextTable::open_from_root(&dat, ffxi_dat::menu_text::RACE_NAME_FILE_ID),
                area_short_names: read_area_short_names(&dat),
            };
            assert_eq!(text.master_label(MASTER_LEVEL_LABEL), "M. Level", "{game}");
            assert_eq!(text.master_label(EXEMPLAR_POINTS_LABEL), "Exemplar Points", "{game}");
            assert_eq!(text.master_label(NEXT_MASTER_LEVEL_LABEL), "Next M. Level", "{game}");
            assert_eq!(text.job_name(3), Some("White Mage"), "{game}");
            assert_eq!(text.job_name(18), Some("Puppetmaster"), "{game}");
            assert_eq!(text.job_name(23), None, "{game}: no job past Rune Fencer");
            assert!(!text.help.is_empty(), "{game}: help table unreadable");
            assert_eq!(text.alter_ego_row().label(), label, "{game}");
            assert_eq!(text.help(StatusEntryKind::AlterEgoPoints), help, "{game}");
            assert_eq!(
                text.help(StatusEntryKind::Profile),
                "View your profile including current allegiance and title.",
                "{game}"
            );
            assert_eq!(text.title_name(206), Some("New Adventurer"), "{game}");
            assert_eq!(text.title_name(45), Some("Bean Cuisine Salter"), "{game}");
            assert_eq!(text.title_help(206), "Title: New Adventurer", "{game}");
            assert_eq!(text.race_name(1), "Hume", "{game}");
            assert_eq!(text.area_short_name(230), Some("SSandOria"), "{game}");
            assert_eq!(text.prestige_label(), "Prestige", "{game}");
        }
    }

    #[test]
    fn profile_helpers_use_the_tables_and_fall_back_without_them() {
        let text = StatusText {
            help: table(&[(PROFILE_TITLE_HELP, "Title: ")]),
            titles: table(&[(45, "Bean Cuisine Salter")]),
            races: table(&[(0, "Hume Male"), (1, "Hume Female"), (7, "Galka")]),
            area_short_names: vec![String::new(); 230]
                .into_iter()
                .chain(std::iter::once("SSandOria".to_string()))
                .collect(),
            menu: table(&[(super::super::currencies::PRESTIGE_LABEL, "Prestige")]),
            ..Default::default()
        };
        assert_eq!(text.title_help(45), "Title: Bean Cuisine Salter");
        assert_eq!(
            text.title_help(0),
            "Title: —",
            "no title id shows placeholder"
        );
        assert_eq!(text.race_name(1), "Hume");
        assert_eq!(text.race_name(8), "Galka");
        assert_eq!(text.race_name(0), "Hume", "look 0 draws as Hume");
        assert_eq!(text.area_short_name(230), Some("SSandOria"));
        assert_eq!(text.area_short_name(1), None);
        assert_eq!(text.prestige_label(), "Prestige");

        let empty = StatusText::default();
        assert_eq!(empty.title_help(45), "Title: —");
        assert_eq!(empty.race_name(4), "Elvaan");
        assert_eq!(empty.race_name(5), "Tarutaru");
        assert_eq!(empty.prestige_label(), "Prestige");
    }
}
