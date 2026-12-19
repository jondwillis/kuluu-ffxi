//! Search criteria windows: Name, Job, Country, Race, Level, Master Level and
//! Rank, and the refine menu that replaces the Search rows after a result.
//!
//! The reference opens each criterion in the right-hand Search window. Job,
//! Country, Race and Rank draw pill lists; Name and the two level criteria draw
//! a small form with OK and Cancel. The refine menu is the same window with
//! fifteen rows. Labels come from the install's tables where they exist
//! (`ffxi_dat::menu_text`), and the help lines come from its menu help table.
//! The menu stack carries the open window; the native owner changes it and
//! this module draws it.

use bevy::prelude::*;
use ffxi_dat::MenuTextTable;

use super::chrome::menu_frame;
use super::layout::{HudPlace, HudRegion};
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use super::style::{self, space, text_size, theme, Length};
use crate::dat_root::SharedDatRoot;
use crate::input_mode::{InputMode, MenuKind};

/// The help bar title while a criteria window or the refine menu is open.
pub const HELP_TITLE: &str = "Search";
/// Rows the refine menu draws, in the reference's order.
pub const REFINE_ROWS: [&str; 15] = [
    "Area",
    "Name",
    "Job",
    "Country",
    "Race",
    "Level",
    "Master Level",
    "Rank",
    "Request",
    "Unity",
    "Friend",
    "Linkshell",
    "Linkshell 2",
    "Ballista",
    "Comment",
];
/// The longest name the Name field takes.
pub const NAME_MAX_LEN: usize = 15;
/// Level range bounds.
pub const LEVEL_MIN: u8 = 1;
pub const LEVEL_MAX: u8 = 99;
/// Master level range bounds. The upper bound was not observed; 50 is the
/// current game cap.
pub const MASTER_LEVEL_MIN: u8 = 0;
pub const MASTER_LEVEL_MAX: u8 = 50;

/// Help-table entries of the Name form and the shared buttons.
pub const NAME_FIELD_HELP: u16 = 425;
pub const BEGIN_SEARCH_HELP: u16 = 420;
pub const CANCEL_SEARCH_HELP: u16 = 421;
/// Help-table entries of the Level and Master Level forms.
pub const LEVEL_MIN_HELP: u16 = 418;
pub const LEVEL_MAX_HELP: u16 = 419;
pub const MASTER_LEVEL_MIN_HELP: u16 = 1056;
pub const MASTER_LEVEL_MAX_HELP: u16 = 1057;

/// Help-table entries of the Job rows, in job-id order 1..=22.
pub const JOB_HELP_INDICES: [u16; 22] = [
    110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 439, 440, 441, 442, 634, 635, 636, 657,
    658, 691, 692,
];
/// Help-table entries of the Country rows: San d'Oria, Bastok, Windurst.
pub const COUNTRY_HELP_INDICES: [u16; 3] = [131, 132, 133];
/// Help-table entries of the Race rows.
pub const RACE_HELP_INDICES: [u16; 5] = [134, 135, 136, 137, 138];
/// Help-table entries of Rank 1 through Rank 10.
pub const RANK_HELP_INDICES: [u16; 10] = [443, 444, 445, 446, 447, 448, 449, 450, 451, 452];
/// Help-table entries of the refine menu rows.
pub const REFINE_HELP_INDICES: [u16; 15] = [
    429, 430, 431, 432, 433, 434, 1055, 435, 968, 890, 436, 437, 913, 603, 438,
];

/// The job names as the reference frames show them, used without an install.
pub const JOB_NAMES: [&str; 22] = [
    "Warrior",
    "Monk",
    "White Mage",
    "Black Mage",
    "Red Mage",
    "Thief",
    "Paladin",
    "Dark Knight",
    "Beastmaster",
    "Bard",
    "Ranger",
    "Samurai",
    "Ninja",
    "Dragoon",
    "Summoner",
    "Blue Mage",
    "Corsair",
    "Puppetmaster",
    "Dancer",
    "Scholar",
    "Geomancer",
    "Rune Fencer",
];
/// The nation names as the reference frames show them, used without an install.
pub const COUNTRY_NAMES: [&str; 3] = ["San d'Oria", "Bastok", "Windurst"];
/// The race names as the reference frames show them.
pub const RACE_NAMES: [&str; 5] = ["Hume", "Elvaan", "Tarutaru", "Mithra", "Galka"];

/// Help lines observed in the reference frames, used without an install.
const WARRIOR_HELP: &str = "Search for warriors.";
const SAN_DORIA_HELP: &str = "Search for San d'Orians.";
const HUME_HELP: &str = "Search for Humes.";
const RANK_ONE_HELP: &str = "Search for people with mission rank one.";
const NAME_HELP: &str = "Enter name to search.";
const BEGIN_HELP: &str = "Begin search.";
const CANCEL_HELP: &str = "Cancel search.";
const LEVEL_MIN_TEXT: &str = "Enter the minimum level to search.";
const LEVEL_MAX_TEXT: &str = "Enter the maximum level to search.";
const MASTER_MIN_TEXT: &str = "Enter the minimum master level to search.";
const REFINE_AREA_HELP: &str = "Refine search by area.";

/// The open criteria window kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CriteriaKind {
    Name,
    Job,
    Country,
    Race,
    Level,
    MasterLevel,
    Rank,
}

impl CriteriaKind {
    /// The Search row label that opens this window.
    pub fn from_search_label(label: &str) -> Option<Self> {
        match label {
            "Name" => Some(Self::Name),
            "Job" => Some(Self::Job),
            "Country" => Some(Self::Country),
            "Race" => Some(Self::Race),
            "Level" => Some(Self::Level),
            "Master Level" => Some(Self::MasterLevel),
            "Rank" => Some(Self::Rank),
            _ => None,
        }
    }

    /// The title line of the level form.
    pub fn form_title(self) -> &'static str {
        match self {
            Self::MasterLevel => "Master Level",
            _ => "Level",
        }
    }

    pub fn is_list(self) -> bool {
        matches!(self, Self::Job | Self::Country | Self::Race | Self::Rank)
    }
}

/// The focused control of the Name form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NameFocus {
    #[default]
    Field,
    Ok,
    Cancel,
}

/// The focused control of a level form.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RangeField {
    #[default]
    Min,
    Max,
    Ok,
    Cancel,
}

/// The open criteria window on the Search level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchCriteriaNav {
    pub kind: CriteriaKind,
    /// The selected row of a list window.
    pub list_cursor: usize,
    pub name_text: String,
    /// The Name field takes letters.
    pub name_editing: bool,
    pub name_focus: NameFocus,
    pub range_min: u8,
    pub range_max: u8,
    pub range_field: RangeField,
    /// A level form field takes Up and Down as number edits.
    pub range_numeric: bool,
}

impl SearchCriteriaNav {
    pub fn name(text: String, focus: NameFocus) -> Self {
        Self {
            kind: CriteriaKind::Name,
            list_cursor: 0,
            name_text: text,
            name_editing: false,
            name_focus: focus,
            range_min: LEVEL_MIN,
            range_max: LEVEL_MIN,
            range_field: RangeField::Min,
            range_numeric: false,
        }
    }

    pub fn list(kind: CriteriaKind, cursor: usize) -> Self {
        Self {
            kind,
            list_cursor: cursor.min(list_len(kind).saturating_sub(1)),
            name_text: String::new(),
            name_editing: false,
            name_focus: NameFocus::Field,
            range_min: LEVEL_MIN,
            range_max: LEVEL_MIN,
            range_field: RangeField::Min,
            range_numeric: false,
        }
    }

    pub fn range(kind: CriteriaKind, min: u8, max: u8, field: RangeField) -> Self {
        Self {
            kind,
            list_cursor: 0,
            name_text: String::new(),
            name_editing: false,
            name_focus: NameFocus::Field,
            range_min: min,
            range_max: max,
            range_field: field,
            range_numeric: false,
        }
    }

    fn range_bounds(&self) -> (u8, u8) {
        match self.kind {
            CriteriaKind::MasterLevel => (MASTER_LEVEL_MIN, MASTER_LEVEL_MAX),
            _ => (LEVEL_MIN, LEVEL_MAX),
        }
    }

    /// One Up, Down, Left, Right, Enter, Escape or letter on the open window.
    pub fn apply_key(&mut self, key: CriteriaKey) -> CriteriaOutcome {
        match self.kind {
            CriteriaKind::Name => self.name_key(key),
            CriteriaKind::Job | CriteriaKind::Country | CriteriaKind::Race | CriteriaKind::Rank => {
                self.list_key(key)
            }
            CriteriaKind::Level | CriteriaKind::MasterLevel => self.range_key(key),
        }
    }

    fn list_key(&mut self, key: CriteriaKey) -> CriteriaOutcome {
        let len = list_len(self.kind);
        match key {
            CriteriaKey::Up => {
                self.list_cursor = self.list_cursor.saturating_sub(1);
                CriteriaOutcome::None
            }
            CriteriaKey::Down => {
                self.list_cursor = (self.list_cursor + 1).min(len.saturating_sub(1));
                CriteriaOutcome::None
            }
            CriteriaKey::Confirm => match self.kind {
                CriteriaKind::Job => CriteriaOutcome::SubmitJob((self.list_cursor + 1) as u8),
                // The requests of these criteria were not captured; Enter stays inert.
                _ => CriteriaOutcome::None,
            },
            CriteriaKey::Cancel => CriteriaOutcome::Close,
            _ => CriteriaOutcome::None,
        }
    }

    fn name_key(&mut self, key: CriteriaKey) -> CriteriaOutcome {
        if self.name_editing {
            return match key {
                CriteriaKey::Text(letter) => {
                    if (letter.is_ascii_alphanumeric() || letter == ' ')
                        && self.name_text.len() < NAME_MAX_LEN
                    {
                        self.name_text.push(letter);
                    }
                    CriteriaOutcome::None
                }
                CriteriaKey::Backspace => {
                    self.name_text.pop();
                    CriteriaOutcome::None
                }
                CriteriaKey::Confirm => {
                    self.name_editing = false;
                    self.name_focus = NameFocus::Field;
                    CriteriaOutcome::None
                }
                // Escape leaves the text field without closing the window; the
                // reference's Escape during text editing was not observed.
                CriteriaKey::Cancel => {
                    self.name_editing = false;
                    CriteriaOutcome::None
                }
                _ => CriteriaOutcome::None,
            };
        }
        match key {
            CriteriaKey::Up => {
                if self.name_focus != NameFocus::Field {
                    self.name_focus = NameFocus::Field;
                }
                CriteriaOutcome::None
            }
            CriteriaKey::Down => {
                if self.name_focus == NameFocus::Field {
                    self.name_focus = NameFocus::Ok;
                }
                CriteriaOutcome::None
            }
            CriteriaKey::Left => {
                if self.name_focus == NameFocus::Cancel {
                    self.name_focus = NameFocus::Ok;
                }
                CriteriaOutcome::None
            }
            CriteriaKey::Right => {
                if self.name_focus == NameFocus::Ok {
                    self.name_focus = NameFocus::Cancel;
                }
                CriteriaOutcome::None
            }
            CriteriaKey::Confirm => match self.name_focus {
                NameFocus::Field => {
                    self.name_editing = true;
                    CriteriaOutcome::None
                }
                NameFocus::Ok => {
                    if self.name_text.is_empty() {
                        CriteriaOutcome::None
                    } else {
                        CriteriaOutcome::SubmitName(self.name_text.clone())
                    }
                }
                NameFocus::Cancel => CriteriaOutcome::Close,
            },
            CriteriaKey::Cancel => CriteriaOutcome::Close,
            _ => CriteriaOutcome::None,
        }
    }

    fn range_key(&mut self, key: CriteriaKey) -> CriteriaOutcome {
        let (low, high) = self.range_bounds();
        if self.range_numeric {
            return match key {
                CriteriaKey::Up => {
                    match self.range_field {
                        RangeField::Min => {
                            self.range_min = self.range_min.saturating_add(1).min(high);
                            if self.range_min > self.range_max {
                                self.range_max = self.range_min;
                            }
                        }
                        RangeField::Max => {
                            self.range_max = self.range_max.saturating_add(1).min(high);
                        }
                        _ => {}
                    }
                    CriteriaOutcome::None
                }
                CriteriaKey::Down => {
                    match self.range_field {
                        RangeField::Min => {
                            self.range_min = self.range_min.saturating_sub(1).max(low);
                        }
                        RangeField::Max => {
                            self.range_max = self.range_max.saturating_sub(1).max(low);
                            if self.range_max < self.range_min {
                                self.range_min = self.range_max;
                            }
                        }
                        _ => {}
                    }
                    CriteriaOutcome::None
                }
                CriteriaKey::Right => {
                    if self.range_field == RangeField::Min {
                        self.range_field = RangeField::Max;
                    }
                    CriteriaOutcome::None
                }
                CriteriaKey::Left => {
                    if self.range_field == RangeField::Max {
                        self.range_field = RangeField::Min;
                    }
                    CriteriaOutcome::None
                }
                // Enter exits numeric mode without submitting.
                CriteriaKey::Confirm => {
                    self.range_numeric = false;
                    CriteriaOutcome::None
                }
                // The first Escape exits numeric mode and keeps the values.
                CriteriaKey::Cancel => {
                    self.range_numeric = false;
                    CriteriaOutcome::None
                }
                _ => CriteriaOutcome::None,
            };
        }
        match key {
            CriteriaKey::Up => {
                self.range_field = match self.range_field {
                    RangeField::Cancel => RangeField::Max,
                    _ => RangeField::Min,
                };
                CriteriaOutcome::None
            }
            CriteriaKey::Down => {
                self.range_field = match self.range_field {
                    RangeField::Min | RangeField::Ok => RangeField::Ok,
                    RangeField::Max | RangeField::Cancel => RangeField::Cancel,
                };
                CriteriaOutcome::None
            }
            CriteriaKey::Left => {
                self.range_field = match self.range_field {
                    RangeField::Cancel => RangeField::Ok,
                    RangeField::Max => RangeField::Min,
                    other => other,
                };
                CriteriaOutcome::None
            }
            CriteriaKey::Right => {
                self.range_field = match self.range_field {
                    RangeField::Min => RangeField::Max,
                    RangeField::Ok => RangeField::Cancel,
                    other => other,
                };
                CriteriaOutcome::None
            }
            CriteriaKey::Confirm => match self.range_field {
                RangeField::Min | RangeField::Max => {
                    self.range_numeric = true;
                    CriteriaOutcome::None
                }
                RangeField::Ok => match self.kind {
                    CriteriaKind::Level => {
                        CriteriaOutcome::SubmitLevels(self.range_min, self.range_max)
                    }
                    // The master level request was not captured; Enter stays inert.
                    _ => CriteriaOutcome::None,
                },
                RangeField::Cancel => CriteriaOutcome::Close,
            },
            CriteriaKey::Cancel => CriteriaOutcome::Close,
            _ => CriteriaOutcome::None,
        }
    }
}

/// One logical key on a criteria window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CriteriaKey {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
    Backspace,
    Text(char),
}

/// What a key does to the open criteria window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CriteriaOutcome {
    None,
    /// Close the window and return to the Search rows or the refine menu.
    Close,
    SubmitName(String),
    SubmitJob(u8),
    SubmitLevels(u8, u8),
}

/// The number of rows a list criterion draws.
pub fn list_len(kind: CriteriaKind) -> usize {
    match kind {
        CriteriaKind::Job => JOB_NAMES.len(),
        CriteriaKind::Country => COUNTRY_NAMES.len(),
        CriteriaKind::Race => RACE_NAMES.len(),
        CriteriaKind::Rank => 10,
        _ => 0,
    }
}

/// The open criteria window on the Search level.
pub fn open(mode: &InputMode) -> Option<&SearchCriteriaNav> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    stack
        .current()
        .is_some_and(|level| level.kind == MenuKind::Search)
        .then_some(stack.search_criteria.as_deref())
        .flatten()
}

/// The refine menu cursor while it is open on the Search level.
pub fn refine_cursor(mode: &InputMode) -> Option<usize> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    stack
        .current()
        .is_some_and(|level| level.kind == MenuKind::Search)
        .then_some(stack.search_refine)
        .flatten()
}

/// True while a criteria window or the refine menu takes input.
pub fn active(mode: &InputMode) -> bool {
    open(mode).is_some() || refine_cursor(mode).is_some()
}

/// The help table entries the criteria windows and refine menu read.
#[derive(Resource, Default)]
pub struct SearchCriteriaText {
    pub help: MenuTextTable,
    pub jobs: MenuTextTable,
    pub rows: MenuTextTable,
}

impl SearchCriteriaText {
    fn line(&self, index: u16, fallback: &'static str) -> &str {
        self.help
            .get(index)
            .filter(|line| !line.is_empty())
            .unwrap_or(fallback)
    }

    pub fn job_name(&self, cursor: usize) -> &str {
        self.jobs
            .get(cursor as u16 + 1)
            .filter(|name| !name.is_empty())
            .or_else(|| JOB_NAMES.get(cursor).copied())
            .unwrap_or("")
    }

    pub fn country_name(&self, cursor: usize) -> &str {
        self.rows
            .get(21 + cursor as u16)
            .filter(|name| !name.is_empty())
            .or_else(|| COUNTRY_NAMES.get(cursor).copied())
            .unwrap_or("")
    }

    pub fn race_name(&self, cursor: usize) -> &str {
        RACE_NAMES.get(cursor).copied().unwrap_or("")
    }

    pub fn rank_name(&self, cursor: usize) -> String {
        format!("Rank {}", cursor + 1)
    }

    fn job_help(&self, cursor: usize) -> &str {
        let index = JOB_HELP_INDICES.get(cursor).copied().unwrap_or(0);
        let fallback = if cursor == 0 { WARRIOR_HELP } else { "" };
        self.line(index, fallback)
    }

    fn country_help(&self, cursor: usize) -> &str {
        let index = COUNTRY_HELP_INDICES.get(cursor).copied().unwrap_or(0);
        let fallback = if cursor == 0 { SAN_DORIA_HELP } else { "" };
        self.line(index, fallback)
    }

    fn race_help(&self, cursor: usize) -> &str {
        let index = RACE_HELP_INDICES.get(cursor).copied().unwrap_or(0);
        let fallback = if cursor == 0 { HUME_HELP } else { "" };
        self.line(index, fallback)
    }

    fn rank_help(&self, cursor: usize) -> &str {
        let index = RANK_HELP_INDICES.get(cursor).copied().unwrap_or(0);
        let fallback = if cursor == 0 { RANK_ONE_HELP } else { "" };
        self.line(index, fallback)
    }

    fn refine_help(&self, cursor: usize) -> &str {
        let index = REFINE_HELP_INDICES.get(cursor).copied().unwrap_or(0);
        let fallback = if cursor == 0 { REFINE_AREA_HELP } else { "" };
        self.line(index, fallback)
    }
}

/// The help line of a criteria window, from the install when available.
pub fn help_line<'a>(nav: &SearchCriteriaNav, text: Option<&'a SearchCriteriaText>) -> &'a str {
    let line = |index: u16, fallback: &'static str| match text {
        Some(text) => text.line(index, fallback),
        None => fallback,
    };
    match nav.kind {
        CriteriaKind::Name => match nav.name_focus {
            NameFocus::Field => line(NAME_FIELD_HELP, NAME_HELP),
            NameFocus::Ok => line(BEGIN_SEARCH_HELP, BEGIN_HELP),
            NameFocus::Cancel => line(CANCEL_SEARCH_HELP, CANCEL_HELP),
        },
        CriteriaKind::Job => match text {
            Some(text) => text.job_help(nav.list_cursor),
            None if nav.list_cursor == 0 => WARRIOR_HELP,
            None => "",
        },
        CriteriaKind::Country => match text {
            Some(text) => text.country_help(nav.list_cursor),
            None if nav.list_cursor == 0 => SAN_DORIA_HELP,
            None => "",
        },
        CriteriaKind::Race => match text {
            Some(text) => text.race_help(nav.list_cursor),
            None if nav.list_cursor == 0 => HUME_HELP,
            None => "",
        },
        CriteriaKind::Rank => match text {
            Some(text) => text.rank_help(nav.list_cursor),
            None if nav.list_cursor == 0 => RANK_ONE_HELP,
            None => "",
        },
        CriteriaKind::Level => match nav.range_field {
            RangeField::Min => line(LEVEL_MIN_HELP, LEVEL_MIN_TEXT),
            RangeField::Max => line(LEVEL_MAX_HELP, LEVEL_MAX_TEXT),
            RangeField::Ok => line(BEGIN_SEARCH_HELP, BEGIN_HELP),
            RangeField::Cancel => line(CANCEL_SEARCH_HELP, CANCEL_HELP),
        },
        CriteriaKind::MasterLevel => match nav.range_field {
            RangeField::Min => line(MASTER_LEVEL_MIN_HELP, MASTER_MIN_TEXT),
            RangeField::Max => line(MASTER_LEVEL_MAX_HELP, ""),
            RangeField::Ok => line(BEGIN_SEARCH_HELP, BEGIN_HELP),
            RangeField::Cancel => line(CANCEL_SEARCH_HELP, CANCEL_HELP),
        },
    }
}

/// The help line of the refine menu row at `cursor`.
pub fn refine_help(cursor: usize, text: Option<&SearchCriteriaText>) -> &str {
    match text {
        Some(text) => text.refine_help(cursor),
        None if cursor == 0 => REFINE_AREA_HELP,
        None => "",
    }
}

/// The help line of whichever criteria surface is open.
pub fn active_help(mode: &InputMode, text: Option<&SearchCriteriaText>) -> String {
    if let Some(nav) = open(mode) {
        return help_line(nav, text).to_string();
    }
    if let Some(cursor) = refine_cursor(mode) {
        return refine_help(cursor, text).to_string();
    }
    String::new()
}

/// The rows of a list criterion, in the reference's order.
pub fn list_rows(kind: CriteriaKind, text: Option<&SearchCriteriaText>) -> Vec<String> {
    match kind {
        CriteriaKind::Job => (0..JOB_NAMES.len())
            .map(|i| match text {
                Some(t) => t.job_name(i).to_string(),
                None => JOB_NAMES[i].to_string(),
            })
            .collect(),
        CriteriaKind::Country => (0..COUNTRY_NAMES.len())
            .map(|i| match text {
                Some(t) => t.country_name(i).to_string(),
                None => COUNTRY_NAMES[i].to_string(),
            })
            .collect(),
        CriteriaKind::Race => (0..RACE_NAMES.len())
            .map(|i| match text {
                Some(t) => t.race_name(i).to_string(),
                None => RACE_NAMES[i].to_string(),
            })
            .collect(),
        CriteriaKind::Rank => (0..10)
            .map(|i| match text {
                Some(t) => t.rank_name(i),
                None => format!("Rank {}", i + 1),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The rows the shared criteria list window draws, or `None` while it is closed.
pub(super) fn list_model(
    mode: &InputMode,
    text: Option<&SearchCriteriaText>,
) -> Option<(String, MenuList)> {
    if let Some(nav) = open(mode) {
        if !nav.kind.is_list() {
            return None;
        }
        let rows = list_rows(nav.kind, text)
            .into_iter()
            .map(MenuListRow::pill)
            .collect();
        return Some((
            HELP_TITLE.to_string(),
            MenuList {
                rows,
                cursor: Some(nav.list_cursor),
                focused: true,
                ..default()
            },
        ));
    }
    let cursor = refine_cursor(mode)?;
    Some((
        HELP_TITLE.to_string(),
        MenuList {
            rows: REFINE_ROWS
                .iter()
                .map(|row| MenuListRow::pill(*row))
                .collect(),
            cursor: Some(cursor.min(REFINE_ROWS.len() - 1)),
            focused: true,
            ..default()
        },
    ))
}

/// Draws the criteria windows and the refine menu.
pub struct SearchCriteriaPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl SearchCriteriaPresentationPlugin {
    /// `schedule` spawns the windows; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for SearchCriteriaPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.init_resource::<SearchCriteriaText>()
            .add_systems(self.spawn_schedule, (spawn_list_window, spawn_form_windows))
            .add_systems(
                Update,
                (
                    load_search_criteria_text.run_if(resource_exists_and_changed::<SharedDatRoot>),
                    update_list_window.before(MenuListSet),
                    update_forms,
                ),
            );
    }
}

fn load_search_criteria_text(root: Res<SharedDatRoot>, mut text: ResMut<SearchCriteriaText>) {
    let Some(root) = root.get() else {
        *text = SearchCriteriaText::default();
        return;
    };
    text.help = MenuTextTable::open_from_root(root, ffxi_dat::menu_text::MENU_HELP_FILE_ID);
    text.jobs = MenuTextTable::open_from_root(root, ffxi_dat::menu_text::JOB_NAME_FILE_ID);
    text.rows = MenuTextTable::open_from_root(root, ffxi_dat::menu_text::MENU_ROW_LABEL_FILE_ID);
}

const LIST_SLOTS: usize = 22;

#[derive(Component)]
struct CriteriaListWindow;

#[derive(Component)]
struct CriteriaListTitle;

#[derive(Component)]
struct CriteriaFormTitle;

fn spawn_list_window(mut commands: Commands) {
    let (list, mut node, fill, border) = menu_list::frame();
    node.margin = UiRect::top(style::space::TITLE_PROTRUSION.val());
    commands
        .spawn((
            crate::components::InGameEntity,
            CriteriaListWindow,
            HudPlace::at(HudRegion::RightMenus),
            list,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|list| {
            crate::hud::chrome::spawn_title_row(list, |row| {
                style::spawn_title(row, CriteriaListTitle, HELP_TITLE);
            });
            menu_list::spawn_slots(list, LIST_SLOTS, |_, _| {});
        });
}

fn update_list_window(
    mode: Option<Res<InputMode>>,
    text: Option<Res<SearchCriteriaText>>,
    mut lists: Query<(&mut Node, &mut MenuList), With<CriteriaListWindow>>,
    mut titles: Query<&mut Text, With<CriteriaListTitle>>,
) {
    let want = mode
        .as_deref()
        .and_then(|mode| list_model(mode, text.as_deref()));
    if let Ok(mut title) = titles.single_mut() {
        let text = want
            .as_ref()
            .map_or(HELP_TITLE, |(title, _)| title.as_str());
        if title.0 != text {
            title.0 = text.to_string();
        }
    }
    let Ok((mut node, mut list)) = lists.single_mut() else {
        return;
    };
    menu_list::present(&mut node, &mut list, want.map(|(_, list)| list));
}

/// Which form window a node belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FormRoot {
    Range,
    Name,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
struct FormRootMarker(FormRoot);

/// One text or box part of a form window.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum FormPart {
    Header,
    MinLabel,
    MaxLabel,
    Tilde,
    MinPointer,
    MaxPointer,
    MinBox,
    MaxBox,
    MinValue,
    MaxValue,
    OkPointer,
    CancelPointer,
    OkBox,
    CancelBox,
    OkLabel,
    CancelLabel,
    NamePointer,
    NameBox,
    NameLabel,
    NameValue,
    NameCaret,
}

fn form_text(part: FormPart, text: &str, size: Length, color: Color) -> impl Bundle {
    (
        part,
        Node::default(),
        Text::new(text),
        style::text_font(size),
        TextColor(color),
        style::text_outline(),
        TextLayout::no_wrap(),
    )
}

fn form_box(part: FormPart, width: Option<f32>, fill: Color) -> impl Bundle {
    (
        part,
        Node {
            min_width: width.map(|w| Length::points(w).val()).unwrap_or(Val::Auto),
            padding: UiRect::horizontal(space::GUTTER.times(2.0).val()),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(Length::points(1.0).val()),
            border_radius: BorderRadius::all(Length::points(5.0).val()),
            flex_grow: if matches!(part, FormPart::NameBox) {
                1.0
            } else {
                0.0
            },
            ..default()
        },
        BackgroundColor(fill),
        BorderColor::all(theme::CELL_EDGE),
    )
}

fn spawn_form_windows(mut commands: Commands) {
    spawn_range_window(&mut commands);
    spawn_name_window(&mut commands);
}

fn spawn_range_window(commands: &mut Commands) {
    let (mut node, fill, border) = menu_frame();
    node.display = Display::None;
    node.flex_direction = FlexDirection::Column;
    node.align_items = AlignItems::FlexStart;
    node.padding = UiRect::axes(
        space::GUTTER.times(2.0).val(),
        menu_list::FRAME_PADDING.val(),
    );
    node.margin = UiRect::top(style::space::TITLE_PROTRUSION.val());
    node.min_width = space::PANEL_WIDTH.val();
    commands
        .spawn((
            crate::components::InGameEntity,
            FormRootMarker(FormRoot::Range),
            HudPlace::at(HudRegion::RightMenus),
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|root| {
            crate::hud::chrome::spawn_title_row(root, |row| {
                style::spawn_title(row, CriteriaFormTitle, HELP_TITLE);
            });
            root.spawn(form_text(
                FormPart::Header,
                "Level",
                text_size::TITLE,
                theme::TITLE,
            ));
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                width: Val::Percent(100.0),
                ..default()
            })
            .with_children(|labels| {
                labels.spawn(form_text(
                    FormPart::MinLabel,
                    "Min",
                    text_size::SMALL,
                    theme::TEXT,
                ));
                labels.spawn(form_text(
                    FormPart::Tilde,
                    "~",
                    text_size::SMALL,
                    theme::TEXT,
                ));
                labels.spawn(form_text(
                    FormPart::MaxLabel,
                    "Max",
                    text_size::SMALL,
                    theme::TEXT,
                ));
            });
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                width: Val::Percent(100.0),
                ..default()
            })
            .with_children(|row| {
                row.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: space::GUTTER.times(1.0).val(),
                    ..default()
                })
                .with_children(|left| {
                    left.spawn(form_text(
                        FormPart::MinPointer,
                        "\u{25b6}",
                        Length::points(8.0),
                        theme::CURSOR,
                    ));
                    left.spawn(form_box(FormPart::MinBox, Some(28.0), theme::CELL_BG))
                        .with_children(|b| {
                            b.spawn(form_text(
                                FormPart::MinValue,
                                "0",
                                text_size::VALUE,
                                theme::TEXT,
                            ));
                        });
                });
                row.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: space::GUTTER.times(1.0).val(),
                    ..default()
                })
                .with_children(|right| {
                    right.spawn(form_text(
                        FormPart::MaxPointer,
                        "\u{25b6}",
                        Length::points(8.0),
                        theme::CURSOR,
                    ));
                    right
                        .spawn(form_box(FormPart::MaxBox, Some(28.0), theme::CELL_BG))
                        .with_children(|b| {
                            b.spawn(form_text(
                                FormPart::MaxValue,
                                "0",
                                text_size::VALUE,
                                theme::TEXT,
                            ));
                        });
                });
            });
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                align_self: AlignSelf::Center,
                column_gap: space::GUTTER.times(1.0).val(),
                ..default()
            })
            .with_children(|row| {
                row.spawn(form_text(
                    FormPart::OkPointer,
                    "\u{25b6}",
                    Length::points(8.0),
                    theme::CURSOR,
                ));
                row.spawn(form_box(FormPart::OkBox, None, theme::CELL_BG))
                    .with_children(|b| {
                        b.spawn(form_text(
                            FormPart::OkLabel,
                            "OK",
                            text_size::SMALL,
                            theme::TEXT,
                        ));
                    });
                row.spawn(form_text(
                    FormPart::CancelPointer,
                    "\u{25b6}",
                    Length::points(8.0),
                    theme::CURSOR,
                ));
                row.spawn(form_box(FormPart::CancelBox, None, theme::CELL_BG))
                    .with_children(|b| {
                        b.spawn(form_text(
                            FormPart::CancelLabel,
                            "Cancel",
                            text_size::SMALL,
                            theme::TEXT,
                        ));
                    });
            });
        });
}

fn spawn_name_window(commands: &mut Commands) {
    let (mut node, fill, border) = menu_frame();
    node.display = Display::None;
    node.flex_direction = FlexDirection::Column;
    node.align_items = AlignItems::FlexStart;
    node.padding = UiRect::axes(
        space::GUTTER.times(2.0).val(),
        menu_list::FRAME_PADDING.val(),
    );
    node.margin = UiRect::top(style::space::TITLE_PROTRUSION.val());
    node.min_width = space::PANEL_WIDTH.val();
    commands
        .spawn((
            crate::components::InGameEntity,
            FormRootMarker(FormRoot::Name),
            HudPlace::at(HudRegion::RightMenus),
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|root| {
            crate::hud::chrome::spawn_title_row(root, |row| {
                style::spawn_title(row, CriteriaFormTitle, HELP_TITLE);
            });
            root.spawn(form_text(
                FormPart::NameLabel,
                "Name",
                text_size::SMALL,
                theme::TEXT,
            ));
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                width: Val::Percent(100.0),
                column_gap: space::GUTTER.times(1.0).val(),
                ..default()
            })
            .with_children(|row| {
                row.spawn(form_text(
                    FormPart::NamePointer,
                    "\u{25b6}",
                    Length::points(8.0),
                    theme::CURSOR,
                ));
                row.spawn(form_box(FormPart::NameBox, Some(96.0), theme::CELL_BG))
                    .with_children(|b| {
                        b.spawn(form_text(
                            FormPart::NameValue,
                            "",
                            text_size::VALUE,
                            theme::TEXT,
                        ));
                        b.spawn(form_text(
                            FormPart::NameCaret,
                            "|",
                            text_size::VALUE,
                            theme::TEXT,
                        ));
                    });
            });
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                align_self: AlignSelf::Center,
                column_gap: space::GUTTER.times(1.0).val(),
                ..default()
            })
            .with_children(|row| {
                row.spawn(form_text(
                    FormPart::OkPointer,
                    "\u{25b6}",
                    Length::points(8.0),
                    theme::CURSOR,
                ));
                row.spawn(form_box(FormPart::OkBox, None, theme::CELL_BG))
                    .with_children(|b| {
                        b.spawn(form_text(
                            FormPart::OkLabel,
                            "OK",
                            text_size::SMALL,
                            theme::TEXT,
                        ));
                    });
                row.spawn(form_text(
                    FormPart::CancelPointer,
                    "\u{25b6}",
                    Length::points(8.0),
                    theme::CURSOR,
                ));
                row.spawn(form_box(FormPart::CancelBox, None, theme::CELL_BG))
                    .with_children(|b| {
                        b.spawn(form_text(
                            FormPart::CancelLabel,
                            "Cancel",
                            text_size::SMALL,
                            theme::TEXT,
                        ));
                    });
            });
        });
}

fn update_forms(
    mode: Option<Res<InputMode>>,
    mut roots: Query<(&FormRootMarker, &mut Node), (With<FormRootMarker>, Without<FormPart>)>,
    mut parts: Query<(
        &FormPart,
        &mut Node,
        Option<&mut Text>,
        Option<&mut TextColor>,
        Option<&mut BackgroundColor>,
    )>,
) {
    let nav = mode.as_deref().and_then(open);
    let range =
        nav.filter(|nav| matches!(nav.kind, CriteriaKind::Level | CriteriaKind::MasterLevel));
    let name = nav.filter(|nav| nav.kind == CriteriaKind::Name);
    for (root, mut node) in &mut roots {
        let shown = match root.0 {
            FormRoot::Range => range.is_some(),
            FormRoot::Name => name.is_some(),
        };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    for (part, mut node, mut text, mut text_color, fill) in &mut parts {
        let mut display = Display::Flex;
        let mut label = None::<String>;
        let mut color = None::<Color>;
        let mut background = None::<Color>;
        if let Some(nav) = range {
            match part {
                FormPart::Header => label = Some(nav.kind.form_title().to_string()),
                FormPart::MinValue => label = Some(nav.range_min.to_string()),
                FormPart::MaxValue => label = Some(nav.range_max.to_string()),
                FormPart::MinPointer => {
                    display = pointer_display(nav.range_field == RangeField::Min);
                }
                FormPart::MaxPointer => {
                    display = pointer_display(nav.range_field == RangeField::Max);
                }
                FormPart::OkPointer => {
                    display = pointer_display(nav.range_field == RangeField::Ok);
                }
                FormPart::CancelPointer => {
                    display = pointer_display(nav.range_field == RangeField::Cancel);
                }
                FormPart::MinBox => {
                    background = Some(if nav.range_numeric && nav.range_field == RangeField::Min {
                        theme::FIELD_ACTIVE_BG
                    } else {
                        box_fill(nav.range_field == RangeField::Min)
                    });
                }
                FormPart::MaxBox => {
                    background = Some(if nav.range_numeric && nav.range_field == RangeField::Max {
                        theme::FIELD_ACTIVE_BG
                    } else {
                        box_fill(nav.range_field == RangeField::Max)
                    });
                }
                FormPart::OkBox => background = Some(box_fill(nav.range_field == RangeField::Ok)),
                FormPart::CancelBox => {
                    background = Some(box_fill(nav.range_field == RangeField::Cancel));
                }
                FormPart::OkLabel => {
                    color = Some(if nav.range_field == RangeField::Ok {
                        theme::CURSOR
                    } else {
                        theme::TEXT
                    });
                }
                FormPart::CancelLabel => {
                    color = Some(if nav.range_field == RangeField::Cancel {
                        theme::CURSOR
                    } else {
                        theme::TEXT
                    });
                }
                _ => {}
            }
        } else if let Some(nav) = name {
            match part {
                FormPart::NameValue => label = Some(nav.name_text.clone()),
                FormPart::NameCaret => display = pointer_display(nav.name_editing),
                FormPart::NamePointer => {
                    display = pointer_display(nav.name_focus == NameFocus::Field);
                }
                FormPart::OkPointer => {
                    display = pointer_display(nav.name_focus == NameFocus::Ok);
                }
                FormPart::CancelPointer => {
                    display = pointer_display(nav.name_focus == NameFocus::Cancel);
                }
                FormPart::NameBox => {
                    background = Some(if nav.name_editing {
                        theme::FIELD_ACTIVE_BG
                    } else {
                        box_fill(nav.name_focus == NameFocus::Field)
                    });
                }
                FormPart::OkBox => {
                    background = Some(box_fill(nav.name_focus == NameFocus::Ok));
                }
                FormPart::CancelBox => {
                    background = Some(box_fill(nav.name_focus == NameFocus::Cancel));
                }
                FormPart::OkLabel => {
                    color = Some(if nav.name_focus == NameFocus::Ok {
                        theme::CURSOR
                    } else {
                        theme::TEXT
                    });
                }
                FormPart::CancelLabel => {
                    color = Some(if nav.name_focus == NameFocus::Cancel {
                        theme::CURSOR
                    } else {
                        theme::TEXT
                    });
                }
                _ => {}
            }
        } else {
            display = Display::None;
        }
        if node.display != display {
            node.display = display;
        }
        if let (Some(label), Some(text)) = (label, text.as_deref_mut()) {
            if text.0 != label {
                text.0 = label;
            }
        }
        if let (Some(color), Some(text_color)) = (color, text_color.as_deref_mut()) {
            if text_color.0 != color {
                text_color.0 = color;
            }
        }
        if let Some(background) = background {
            if let Some(mut fill) = fill {
                if fill.0 != background {
                    fill.0 = background;
                }
            }
        }
    }
}

fn pointer_display(shown: bool) -> Display {
    if shown {
        Display::Flex
    } else {
        Display::None
    }
}

fn box_fill(focused: bool) -> Color {
    if focused {
        theme::CURSOR_BG
    } else {
        theme::CELL_BG
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nav(kind: CriteriaKind) -> SearchCriteriaNav {
        SearchCriteriaNav::list(kind, 0)
    }

    #[test]
    fn search_labels_open_the_observed_windows() {
        assert_eq!(
            CriteriaKind::from_search_label("Name"),
            Some(CriteriaKind::Name)
        );
        assert_eq!(
            CriteriaKind::from_search_label("Job"),
            Some(CriteriaKind::Job)
        );
        assert_eq!(
            CriteriaKind::from_search_label("Country"),
            Some(CriteriaKind::Country)
        );
        assert_eq!(
            CriteriaKind::from_search_label("Race"),
            Some(CriteriaKind::Race)
        );
        assert_eq!(
            CriteriaKind::from_search_label("Level"),
            Some(CriteriaKind::Level)
        );
        assert_eq!(
            CriteriaKind::from_search_label("Master Level"),
            Some(CriteriaKind::MasterLevel)
        );
        assert_eq!(
            CriteriaKind::from_search_label("Rank"),
            Some(CriteriaKind::Rank)
        );
        assert_eq!(CriteriaKind::from_search_label("Area"), None);
        assert_eq!(CriteriaKind::from_search_label("Edit Comment"), None);
    }

    #[test]
    fn job_list_has_22_rows_and_submits_on_enter() {
        let mut nav = nav(CriteriaKind::Job);
        assert_eq!(list_len(CriteriaKind::Job), 22);
        let rows = list_rows(CriteriaKind::Job, None);
        assert_eq!(rows[0], "Warrior");
        assert_eq!(rows[21], "Rune Fencer");
        assert_eq!(nav.apply_key(CriteriaKey::Down), CriteriaOutcome::None);
        assert_eq!(nav.list_cursor, 1);
        nav.list_cursor = 0;
        assert_eq!(
            nav.apply_key(CriteriaKey::Confirm),
            CriteriaOutcome::SubmitJob(1)
        );
        assert_eq!(nav.apply_key(CriteriaKey::Cancel), CriteriaOutcome::Close);
    }

    #[test]
    fn country_race_and_rank_lists_follow_the_reference() {
        assert_eq!(
            list_rows(CriteriaKind::Country, None),
            ["San d'Oria", "Bastok", "Windurst"]
        );
        assert_eq!(
            list_rows(CriteriaKind::Race, None),
            ["Hume", "Elvaan", "Tarutaru", "Mithra", "Galka"]
        );
        let ranks = list_rows(CriteriaKind::Rank, None);
        assert_eq!(ranks.len(), 10);
        assert_eq!(ranks[0], "Rank 1");
        assert_eq!(ranks[9], "Rank 10");
        // Their requests are unobserved, so Enter stays inert.
        let mut rank = nav(CriteriaKind::Rank);
        assert_eq!(rank.apply_key(CriteriaKey::Confirm), CriteriaOutcome::None);
    }

    #[test]
    fn name_form_edits_text_and_submits_from_ok() {
        let mut nav = SearchCriteriaNav::name(String::new(), NameFocus::Field);
        assert_eq!(nav.apply_key(CriteriaKey::Confirm), CriteriaOutcome::None);
        assert!(nav.name_editing);
        for letter in "Readability".chars() {
            nav.apply_key(CriteriaKey::Text(letter));
        }
        assert_eq!(nav.name_text, "Readability");
        assert_eq!(nav.apply_key(CriteriaKey::Confirm), CriteriaOutcome::None);
        assert!(!nav.name_editing);
        assert_eq!(nav.apply_key(CriteriaKey::Down), CriteriaOutcome::None);
        assert_eq!(nav.name_focus, NameFocus::Ok);
        assert_eq!(
            nav.apply_key(CriteriaKey::Confirm),
            CriteriaOutcome::SubmitName("Readability".into())
        );
        // Right from OK selects Cancel and Enter closes without a query.
        let mut cancel = SearchCriteriaNav::name("Readability".into(), NameFocus::Ok);
        assert_eq!(cancel.apply_key(CriteriaKey::Right), CriteriaOutcome::None);
        assert_eq!(cancel.name_focus, NameFocus::Cancel);
        assert_eq!(
            cancel.apply_key(CriteriaKey::Confirm),
            CriteriaOutcome::Close
        );
        // Escape returns to the Search rows from navigation mode.
        assert_eq!(nav.apply_key(CriteriaKey::Cancel), CriteriaOutcome::Close);
    }

    #[test]
    fn name_text_caps_length_and_erases() {
        let mut nav = SearchCriteriaNav::name(String::new(), NameFocus::Field);
        nav.apply_key(CriteriaKey::Confirm);
        for _ in 0..20 {
            nav.apply_key(CriteriaKey::Text('a'));
        }
        assert_eq!(nav.name_text.len(), NAME_MAX_LEN);
        nav.apply_key(CriteriaKey::Backspace);
        assert_eq!(nav.name_text.len(), NAME_MAX_LEN - 1);
    }

    #[test]
    fn level_form_couples_minimum_up_and_maximum_down_and_clamps() {
        let mut nav = SearchCriteriaNav::range(CriteriaKind::Level, 1, 1, RangeField::Min);
        assert_eq!(nav.apply_key(CriteriaKey::Confirm), CriteriaOutcome::None);
        assert!(nav.range_numeric);
        assert_eq!(nav.apply_key(CriteriaKey::Up), CriteriaOutcome::None);
        assert_eq!((nav.range_min, nav.range_max), (2, 2));
        assert_eq!(nav.apply_key(CriteriaKey::Right), CriteriaOutcome::None);
        assert_eq!(nav.range_field, RangeField::Max);
        assert_eq!(nav.apply_key(CriteriaKey::Down), CriteriaOutcome::None);
        assert_eq!((nav.range_min, nav.range_max), (1, 1));
        assert_eq!(nav.apply_key(CriteriaKey::Down), CriteriaOutcome::None);
        assert_eq!((nav.range_min, nav.range_max), (1, 1), "clamps at 1");
        assert_eq!(nav.apply_key(CriteriaKey::Up), CriteriaOutcome::None);
        assert_eq!((nav.range_min, nav.range_max), (1, 2), "max rises alone");
        // Escape leaves numeric mode and retains the values.
        assert_eq!(nav.apply_key(CriteriaKey::Cancel), CriteriaOutcome::None);
        assert!(!nav.range_numeric);
        assert_eq!(nav.range_field, RangeField::Max);
        assert_eq!((nav.range_min, nav.range_max), (1, 2));
        // Second Escape closes.
        assert_eq!(nav.apply_key(CriteriaKey::Cancel), CriteriaOutcome::Close);
    }

    #[test]
    fn level_minimum_clamps_at_99_and_numeric_enter_exits() {
        let mut nav = SearchCriteriaNav::range(CriteriaKind::Level, 99, 99, RangeField::Min);
        nav.apply_key(CriteriaKey::Confirm);
        assert_eq!(nav.apply_key(CriteriaKey::Up), CriteriaOutcome::None);
        assert_eq!((nav.range_min, nav.range_max), (99, 99));
        assert_eq!(nav.apply_key(CriteriaKey::Confirm), CriteriaOutcome::None);
        assert!(
            !nav.range_numeric,
            "Enter exits numeric mode without submitting"
        );
        assert_eq!(nav.range_field, RangeField::Min);
        // Down from minimum selects OK; Enter submits once.
        assert_eq!(nav.apply_key(CriteriaKey::Down), CriteriaOutcome::None);
        assert_eq!(nav.range_field, RangeField::Ok);
        assert_eq!(
            nav.apply_key(CriteriaKey::Confirm),
            CriteriaOutcome::SubmitLevels(99, 99)
        );
    }

    #[test]
    fn level_navigation_grid_matches_the_recorded_focus_order() {
        let mut nav = SearchCriteriaNav::range(CriteriaKind::Level, 1, 2, RangeField::Max);
        assert_eq!(nav.apply_key(CriteriaKey::Down), CriteriaOutcome::None);
        assert_eq!(nav.range_field, RangeField::Cancel);
        assert_eq!(nav.apply_key(CriteriaKey::Left), CriteriaOutcome::None);
        assert_eq!(nav.range_field, RangeField::Ok);
        assert_eq!(nav.apply_key(CriteriaKey::Right), CriteriaOutcome::None);
        assert_eq!(nav.range_field, RangeField::Cancel);
        assert_eq!(nav.apply_key(CriteriaKey::Up), CriteriaOutcome::None);
        assert_eq!(nav.range_field, RangeField::Max);
        assert_eq!(nav.apply_key(CriteriaKey::Left), CriteriaOutcome::None);
        assert_eq!(nav.range_field, RangeField::Min);
        assert_eq!(nav.apply_key(CriteriaKey::Down), CriteriaOutcome::None);
        assert_eq!(nav.range_field, RangeField::Ok);
        assert_eq!(
            nav.apply_key(CriteriaKey::Confirm),
            CriteriaOutcome::SubmitLevels(1, 2)
        );
    }

    #[test]
    fn master_level_form_opens_at_zero_and_keeps_submit_inert() {
        let mut nav = SearchCriteriaNav::range(CriteriaKind::MasterLevel, 0, 0, RangeField::Min);
        assert_eq!(nav.kind.form_title(), "Master Level");
        assert_eq!(
            help_line(&nav, None),
            "Enter the minimum master level to search."
        );
        nav.apply_key(CriteriaKey::Confirm);
        assert_eq!(nav.apply_key(CriteriaKey::Up), CriteriaOutcome::None);
        assert_eq!((nav.range_min, nav.range_max), (1, 1));
        nav.apply_key(CriteriaKey::Confirm);
        nav.apply_key(CriteriaKey::Down);
        assert_eq!(nav.range_field, RangeField::Ok);
        assert_eq!(nav.apply_key(CriteriaKey::Confirm), CriteriaOutcome::None);
    }

    #[test]
    fn refine_menu_has_fifteen_rows_without_monstrosity_or_edit_comment() {
        assert_eq!(REFINE_ROWS.len(), 15);
        assert!(!REFINE_ROWS.contains(&"Monstrosity"));
        assert!(!REFINE_ROWS.contains(&"Edit Comment"));
        assert_eq!(REFINE_ROWS[0], "Area");
        assert_eq!(REFINE_ROWS[14], "Comment");
        assert_eq!(refine_help(0, None), "Refine search by area.");
    }

    #[test]
    fn help_lines_use_the_install_table_with_observed_fallbacks() {
        let text = SearchCriteriaText {
            help: MenuTextTable::from_entries(vec![String::new(); 1060]),
            jobs: MenuTextTable::default(),
            rows: MenuTextTable::default(),
        };
        assert_eq!(text.job_name(0), "Warrior");
        assert_eq!(text.job_name(21), "Rune Fencer");
        assert_eq!(text.country_name(0), "San d'Oria");
        assert_eq!(text.race_name(4), "Galka");
        assert_eq!(text.rank_name(9), "Rank 10");
        assert_eq!(help_line(&nav(CriteriaKind::Job), None), WARRIOR_HELP);
        assert_eq!(help_line(&nav(CriteriaKind::Country), None), SAN_DORIA_HELP);
        assert_eq!(help_line(&nav(CriteriaKind::Race), None), HUME_HELP);
        assert_eq!(help_line(&nav(CriteriaKind::Rank), None), RANK_ONE_HELP);
        let mut name = SearchCriteriaNav::name(String::new(), NameFocus::Field);
        assert_eq!(help_line(&name, None), NAME_HELP);
        name.name_focus = NameFocus::Ok;
        assert_eq!(help_line(&name, None), BEGIN_HELP);
        name.name_focus = NameFocus::Cancel;
        assert_eq!(help_line(&name, None), CANCEL_HELP);
        let level = SearchCriteriaNav::range(CriteriaKind::Level, 1, 1, RangeField::Min);
        assert_eq!(help_line(&level, None), LEVEL_MIN_TEXT);
    }
}
