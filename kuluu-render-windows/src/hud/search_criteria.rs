//! Search criteria windows: Name, Job, Country, Race, Level, Master Level and
//! Rank, and the refine menu that replaces the Search rows after a result.
//!
//! The reference opens each criterion in the right-hand Search window. Job,
//! Country, Race and Rank draw pill lists; Name and the two level criteria draw
//! a small form with OK and Cancel. The refine menu is the same window with
//! fifteen rows. The Unity and Monstrosity rows open a list over the chat log,
//! and the Comment row opens the Options list. A form box takes the shared pointer until it is being typed in.
//! Labels come from the install's tables where they exist
//! (`ffxi_dat::menu_text`), and the help lines come from its menu help table.
//! The menu stack carries the open window; the native owner changes it and
//! this module draws it.

use bevy::prelude::*;
use ffxi_dat::MenuTextTable;
use ffxi_proto::map::search_comment::Genre;

use super::chrome::menu_frame;
use super::layout::{HudPlace, HudRegion};
use super::menu_cell_art::MenuCellArtPlugin;
use super::menu_field::{self, MenuField, MenuFieldKind, MenuFieldPlugin};
use super::menu_list::{self, MenuList, MenuListRow, MenuListSet, FRAME_PADDING, ROW_HEIGHT};
use super::player_search::{
    belligerency_cap, cap_note, monstrosity_rows, AreaRow, PassageTable, SearchArea,
    SearchAreaTable, AREA_HELP, AREA_VISIBLE_ROWS, SEARCH_BY_AREA_TITLE,
};
use super::search_comment::{self, SearchCommentText};
use super::style::{self, space, text_size, theme, Length};
use super::typography::MenuLabelFace;
use kuluu_render_core::dat_root::SharedDatRoot;
use kuluu_render_ui::input_mode::InputMode;

pub use kuluu_render_ui::search_nav::{
    list_len, CriteriaKey, CriteriaKind, CriteriaOutcome, NameFocus, RangeField, SearchCriteriaNav,
    SearchPickKind, SearchPickNav, COUNTRY_NAMES, JOB_COUNT, LEVEL_MAX, LEVEL_MIN,
    MASTER_LEVEL_MAX, MASTER_LEVEL_MIN, NAME_MAX_LEN, RACE_NAMES, UNITY_LEADERS, UNITY_PICK_ROWS,
};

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

/// The Comment list's help-bar title once a search was sent.
const COMMENT_PICK_TITLE: &str = "Comment Type";

/// The help line of the Unity list.
pub const UNITY_HELP: &str = "Select a Unity.";
/// The Unity list's first row, the player's own Unity.
const OWN_UNITY_ROW: &str = "Unity";
/// The Unity leaders in id order, used without an install.
const UNITY_NAMES: [&str; UNITY_LEADERS] = [
    "Pieuje",
    "Ayame",
    "Invincible Shield",
    "Apururu",
    "Maat",
    "Aldo",
    "Jakoh Wahcondalo",
    "Naja Salaheem",
    "Flaviria",
    "Yoran-Oran",
    "Sylvie",
];
/// The short names the reference draws beside the Unity list. Maat's and
/// Aldo's rows were not captured.
const UNITY_SHORT_NAMES: [&str; UNITY_PICK_ROWS] = [
    "Unity", "Pieuje", "Ayame", "IShield", "Apururu", "Maat", "Aldo", "Jakoh", "Naja", "Flaviria",
    "Yoran", "Sylvie",
];
/// The menu text entry of Unity 1; the others follow it in id order.
const FIRST_UNITY_ENTRY: u16 = 419;
/// Width of the pick list in panels, as the area list draws.
const PICK_WIDTH_PANELS: f32 = 3.25;

/// The fallback job name for a zero-based row, from the shared job-name
/// table, used when the install's table is unavailable.
fn fallback_job_name(cursor: usize) -> &'static str {
    ffxi_vocab::job_names::lookup(cursor as u16 + 1).unwrap_or("")
}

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

/// Refine rows dimmed under a Find Member list and under the Mute List; the
/// cursor still lands on them.
const MEMBER_LIST_DIM_ROWS: [&str; 3] = ["Request", "Friend", "Ballista"];
/// Refine rows dimmed under a Search result or a View Request list.
const SEARCH_DIM_ROWS: [&str; 2] = ["Friend", "Ballista"];

/// The dimmed rows of the refine menu by the list the results came from, apart
/// from the linkshell rows, which follow the equipped slots
/// (docs/search-refine-request-bytes-reference-implement-084c-w484-20261225.json
/// `rules.dim_rows`).
fn refine_dim_rows(mode: &InputMode) -> &'static [&'static str] {
    let focus = match mode {
        InputMode::Menu(stack) => stack.search_results,
        _ => None,
    };
    match focus {
        Some(focus) if focus.seekers || focus.mute_list => &MEMBER_LIST_DIM_ROWS,
        Some(focus) if focus.requests || !focus.over_party => &SEARCH_DIM_ROWS,
        _ => &[],
    }
}

/// The open criteria window on the Search level, or on the Party level under
/// its results window.
pub fn open(mode: &InputMode) -> Option<&SearchCriteriaNav> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    super::player_search::holds_results_level(stack)
        .then_some(stack.search_criteria.as_deref())
        .flatten()
}

/// The refine menu cursor while it is open on the Search level.
pub fn refine_cursor(mode: &InputMode) -> Option<usize> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    super::player_search::holds_results_level(stack)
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
    /// The menu labels, which hold the Unity names.
    pub labels: MenuTextTable,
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
            .unwrap_or_else(|| fallback_job_name(cursor))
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

    /// The name of Unity leader `leader`, from 1.
    pub fn unity_name(&self, leader: usize) -> &str {
        leader
            .checked_sub(1)
            .and_then(|index| {
                self.labels
                    .get(FIRST_UNITY_ENTRY + index as u16)
                    .filter(|name| !name.is_empty())
                    .or_else(|| UNITY_NAMES.get(index).copied())
            })
            .unwrap_or("")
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

/// The open pick list on the Search level.
pub fn pick_open(mode: &InputMode) -> Option<SearchPickNav> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    super::player_search::holds_results_level(stack)
        .then_some(stack.search_pick)
        .flatten()
}

/// True once a pick list may replace the Search title: a search was sent in this
/// Search menu session, and the refine menu did not open the list
/// (docs/search-refine-request-bytes-reference-implement-084c-w484-20261225.json).
pub fn pick_titles_itself(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Menu(stack) if stack.search_sent && stack.search_refine.is_none())
}

/// The help-bar title a pick list takes when [`pick_titles_itself`], or `None`
/// for the Search title. The Unity list's was not observed.
pub fn pick_title(pick: SearchPickNav, sent: bool) -> Option<&'static str> {
    if !sent {
        return None;
    }
    match pick.kind {
        SearchPickKind::Monstrosity => Some(SEARCH_BY_AREA_TITLE),
        SearchPickKind::Comment => Some(COMMENT_PICK_TITLE),
        SearchPickKind::Unity => None,
    }
}

/// The help line of a pick list's cursor row. `scope` are the scope rows the Monstrosity list
/// opens with; its zone rows take the line of an area
/// (docs/reference-search-lists-party-pick-mog-wall-implement-084c-w372-20261225.json
/// `monstrosity_rows`).
pub fn pick_help(
    pick: SearchPickNav,
    comment: Option<&SearchCommentText>,
    scope: &[SearchArea],
) -> String {
    match pick.kind {
        SearchPickKind::Unity => UNITY_HELP.to_string(),
        SearchPickKind::Monstrosity => scope
            .get(pick.focus.cursor)
            .map_or(AREA_HELP, |area| area.help())
            .to_string(),
        SearchPickKind::Comment => {
            let genre = Genre::from_index(pick.focus.cursor).unwrap_or_default();
            let fallback = SearchCommentText::default();
            comment.unwrap_or(&fallback).genre_help(genre).to_string()
        }
    }
}

/// The rows the list over the chat log draws for a Unity or Monstrosity pick.
fn chat_pick_list(
    mode: &InputMode,
    text: Option<&SearchCriteriaText>,
    table: Option<&ffxi_dat::search_regions::SearchAreas>,
    passage: &[ffxi_dat::main_dll::PassageZone],
    snapshot: &kuluu_snapshot::SceneSnapshot,
) -> Option<MenuList> {
    let pick = pick_open(mode)?;
    let row = |label: &str, note: String| MenuListRow {
        note: Some(note),
        ..MenuListRow::new(label)
    };
    let rows: Vec<MenuListRow> = match pick.kind {
        SearchPickKind::Unity => (0..UNITY_PICK_ROWS)
            .map(|index| {
                let label = match index {
                    0 => OWN_UNITY_ROW,
                    leader => match text {
                        Some(text) => text.unity_name(leader),
                        None => UNITY_NAMES[leader - 1],
                    },
                };
                row(label, format!("({})", UNITY_SHORT_NAMES[index]))
            })
            .collect(),
        SearchPickKind::Monstrosity => monstrosity_rows(table, passage, snapshot)
            .into_iter()
            .filter_map(|entry| match entry {
                AreaRow::Scope(area) => Some(row(area.label(), area.tag().to_string())),
                AreaRow::Zone(zone) => Some(row(
                    &table?.label(zone)?.name,
                    cap_note(belligerency_cap(passage, zone)?),
                )),
                AreaRow::Region { .. } => None,
            })
            .collect(),
        SearchPickKind::Comment => return None,
    };
    Some(MenuList {
        rows: rows
            .into_iter()
            .skip(pick.focus.top)
            .take(AREA_VISIBLE_ROWS)
            .collect(),
        cursor: Some(pick.focus.cursor - pick.focus.top),
        focused: true,
        ..default()
    })
}

/// The rows of a list criterion, in the reference's order.
pub fn list_rows(kind: CriteriaKind, text: Option<&SearchCriteriaText>) -> Vec<String> {
    match kind {
        CriteriaKind::Job => (0..JOB_COUNT)
            .map(|i| match text {
                Some(t) => t.job_name(i).to_string(),
                None => fallback_job_name(i).to_string(),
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
    shells: [bool; 2],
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
    if let Some(pick) = pick_open(mode).filter(|pick| pick.kind == SearchPickKind::Comment) {
        return Some((
            search_comment::GENRE_TITLE.to_string(),
            search_comment::genre_list(pick.focus.cursor),
        ));
    }
    // The Unity list has its own window, which takes the refine menu's place.
    if pick_open(mode).is_some() {
        return None;
    }
    let cursor = refine_cursor(mode)?;
    let dimmed = refine_dim_rows(mode);
    Some((
        HELP_TITLE.to_string(),
        MenuList {
            rows: REFINE_ROWS
                .iter()
                .map(|row| MenuListRow {
                    enabled: !dimmed.contains(row)
                        && !super::menu::linkshell_row_slot(row).is_some_and(|slot| !shells[slot]),
                    ..MenuListRow::pill(*row)
                })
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
        if !app.is_plugin_added::<MenuFieldPlugin>() {
            app.add_plugins(MenuFieldPlugin);
        }
        if !app.is_plugin_added::<MenuCellArtPlugin>() {
            app.add_plugins(MenuCellArtPlugin);
        }
        app.init_resource::<SearchCriteriaText>()
            .add_systems(
                self.spawn_schedule,
                (spawn_list_window, spawn_pick_list, spawn_form_windows),
            )
            .add_systems(
                Update,
                (
                    load_search_criteria_text.run_if(resource_exists_and_changed::<SharedDatRoot>),
                    update_list_window.before(MenuListSet),
                    update_pick_list.before(MenuListSet),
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
    text.labels = MenuTextTable::open_from_root(root, ffxi_dat::menu_text::MENU_LABEL_FILE_ID);
}

const LIST_SLOTS: usize = 22;

/// Height of a text field and of the OK and Cancel pills. This and the form
/// sizes below are from the reference Name and Level windows.
const FORM_BOX_HEIGHT: Length = Length::points(16.0);
const FORM_PADDING_TOP: Length = Length::points(9.0);
const FORM_PADDING_BOTTOM: Length = Length::points(6.0);
/// The pills span the window almost to its edges.
const FORM_PADDING_X: Length = Length::points(1.0);
/// Room left of a heading or field label, inside the padding.
const FORM_LABEL_INSET: Length = Length::points(3.0);
/// Room beside the Min and Max columns, inside the padding.
const RANGE_INSET: Length = Length::points(9.0);
const NAME_INSET_LEFT: Length = Length::points(11.0);
const NAME_INSET_RIGHT: Length = Length::points(1.0);
/// Room over the pills, added to the gap between form rows.
const BUTTONS_GAP: Length = Length::points(5.0);
/// The width shares of OK and Cancel.
const OK_SHARE: f32 = 2.0;
const CANCEL_SHARE: f32 = 3.0;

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
            kuluu_render_core::components::InGameEntity,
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
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    mut lists: Query<(&mut Node, &mut MenuList), With<CriteriaListWindow>>,
    mut titles: Query<&mut Text, With<CriteriaListTitle>>,
) {
    let shells = [0, 1].map(|slot| {
        scene
            .as_deref()
            .is_some_and(|scene| super::menu::linkshell_equipped(&scene.snapshot, slot))
    });
    let want = mode
        .as_deref()
        .and_then(|mode| list_model(mode, text.as_deref(), shells));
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

#[derive(Component)]
struct CriteriaPickList;

fn spawn_pick_list(mut commands: Commands) {
    let (list, node, fill, border) = menu_list::frame();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            CriteriaPickList,
            // The list stands on the chat log, as the reference's does.
            HudPlace::at(HudRegion::AboveChat),
            list,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|list| menu_list::spawn_slots(list, AREA_VISIBLE_ROWS, |_, _| {}));
}

fn update_pick_list(
    mode: Option<Res<InputMode>>,
    text: Option<Res<SearchCriteriaText>>,
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    table: Option<Res<SearchAreaTable>>,
    passage: Option<Res<PassageTable>>,
    mut lists: Query<(&mut Node, &mut MenuList), With<CriteriaPickList>>,
) {
    let Ok((mut node, mut list)) = lists.single_mut() else {
        return;
    };
    let want = mode.as_deref().zip(scene).and_then(|(mode, scene)| {
        chat_pick_list(
            mode,
            text.as_deref(),
            table.as_deref().and_then(|table| table.0.as_ref()),
            passage
                .as_deref()
                .map_or(&[][..], |passage| passage.0.as_slice()),
            &scene.snapshot,
        )
    });
    menu_list::present_with_min_width(
        &mut node,
        &mut list,
        want,
        space::PANEL_WIDTH.times(PICK_WIDTH_PANELS).val(),
    );
    // The frame keeps its five-row height when a list has fewer rows.
    let height = ROW_HEIGHT
        .times(AREA_VISIBLE_ROWS as f32)
        .plus(FRAME_PADDING.times(2.0))
        .val();
    if node.min_height != height {
        node.min_height = height;
    }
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
    MinBox,
    MaxBox,
    MinValue,
    MaxValue,
    OkBox,
    CancelBox,
    OkLabel,
    CancelLabel,
    NameBox,
    NameLabel,
    NameValue,
    NameCaret,
}

fn form_text(part: FormPart, text: &str, color: Color) -> impl Bundle {
    (
        part,
        Node::default(),
        Text::new(text),
        style::text_font(text_size::VALUE),
        TextColor(color),
        style::text_outline(),
        TextLayout::no_wrap(),
    )
}

/// A heading, label or number of a form window, in the italic menu face the
/// reference draws them in.
fn form_caption<'a>(
    parent: &'a mut ChildSpawnerCommands,
    part: FormPart,
    text: &str,
    color: Color,
) -> EntityCommands<'a> {
    parent.spawn((form_text(part, text, color), MenuLabelFace))
}

/// Spawns a shared text field or button plate holding `content`.
fn spawn_form_box(
    parent: &mut ChildSpawnerCommands,
    part: FormPart,
    kind: MenuFieldKind,
    width: Option<f32>,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    let (state, mut node, fill, edge) = menu_field::field(kind);
    node.min_width = width.map(|w| Length::points(w).val()).unwrap_or(Val::Auto);
    // An empty field has no text to give it a height.
    node.min_height = FORM_BOX_HEIGHT.val();
    node.padding = UiRect::horizontal(space::GUTTER.times(2.0).val());
    node.justify_content = JustifyContent::Center;
    node.border_radius = BorderRadius::all(Length::points(5.0).val());
    match part {
        FormPart::NameBox => {
            node.flex_grow = 1.0;
            // The typed name and its caret start at the field's left edge. The
            // caret glyph's own side bearing is the reference's whole inset.
            node.justify_content = JustifyContent::FlexStart;
            node.padding.left = Val::ZERO;
        }
        FormPart::OkBox | FormPart::CancelBox => {
            node.flex_grow = if part == FormPart::OkBox {
                OK_SHARE
            } else {
                CANCEL_SHARE
            };
            node.flex_basis = Val::ZERO;
        }
        _ => {}
    }
    parent
        .spawn((part, state, node, fill, edge))
        .with_children(|b| {
            content(b);
            menu_field::spawn_pointer(b);
        });
}

fn spawn_form_windows(mut commands: Commands) {
    spawn_range_window(&mut commands);
    spawn_name_window(&mut commands);
}

/// The frame of a form window, hidden until its criterion opens.
fn form_frame() -> (
    Node,
    BackgroundColor,
    (BorderColor, super::chrome::PanelChrome),
) {
    let (mut node, fill, border) = menu_frame();
    node.display = Display::None;
    node.flex_direction = FlexDirection::Column;
    node.align_items = AlignItems::FlexStart;
    node.row_gap = space::GUTTER.val();
    node.padding = UiRect {
        left: FORM_PADDING_X.val(),
        right: FORM_PADDING_X.val(),
        top: FORM_PADDING_TOP.val(),
        bottom: FORM_PADDING_BOTTOM.val(),
    };
    node.margin = UiRect::top(style::space::TITLE_PROTRUSION.val());
    node.min_width = space::PANEL_WIDTH.val();
    (node, fill, border)
}

/// A heading or field label of a form window.
fn form_label(root: &mut ChildSpawnerCommands, part: FormPart, text: &'static str, color: Color) {
    form_caption(root, part, text, color).insert(Node {
        margin: UiRect::left(FORM_LABEL_INSET.val()),
        ..default()
    });
}

/// The OK and Cancel pills across the foot of a form window.
fn spawn_form_buttons(root: &mut ChildSpawnerCommands) {
    root.spawn(Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        width: Val::Percent(100.0),
        margin: UiRect::top(BUTTONS_GAP.val()),
        column_gap: space::GUTTER.val(),
        ..default()
    })
    .with_children(|row| {
        spawn_form_box(row, FormPart::OkBox, MenuFieldKind::Plate, None, |b| {
            form_caption(b, FormPart::OkLabel, "OK", theme::TEXT);
        });
        spawn_form_box(row, FormPart::CancelBox, MenuFieldKind::Plate, None, |b| {
            form_caption(b, FormPart::CancelLabel, "Cancel", theme::TEXT);
        });
    });
}

fn spawn_range_window(commands: &mut Commands) {
    let (node, fill, border) = form_frame();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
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
            form_label(root, FormPart::Header, "Level", theme::TITLE);
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                width: Val::Percent(100.0),
                padding: UiRect::horizontal(RANGE_INSET.val()),
                ..default()
            })
            .with_children(|labels| {
                form_caption(labels, FormPart::MinLabel, "Min", theme::TEXT);
                form_caption(labels, FormPart::Tilde, "~", theme::TEXT);
                form_caption(labels, FormPart::MaxLabel, "Max", theme::TEXT);
            });
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                width: Val::Percent(100.0),
                padding: UiRect::horizontal(RANGE_INSET.val()),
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
                    spawn_form_box(
                        left,
                        FormPart::MinBox,
                        MenuFieldKind::Text,
                        Some(28.0),
                        |b| {
                            form_caption(b, FormPart::MinValue, "0", theme::TEXT);
                        },
                    );
                });
                row.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: space::GUTTER.times(1.0).val(),
                    ..default()
                })
                .with_children(|right| {
                    spawn_form_box(
                        right,
                        FormPart::MaxBox,
                        MenuFieldKind::Text,
                        Some(28.0),
                        |b| {
                            form_caption(b, FormPart::MaxValue, "0", theme::TEXT);
                        },
                    );
                });
            });
            spawn_form_buttons(root);
        });
}

fn spawn_name_window(commands: &mut Commands) {
    let (node, fill, border) = form_frame();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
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
            form_label(root, FormPart::NameLabel, "Name", theme::TEXT);
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                width: Val::Percent(100.0),
                padding: UiRect {
                    left: NAME_INSET_LEFT.val(),
                    right: NAME_INSET_RIGHT.val(),
                    ..default()
                },
                ..default()
            })
            .with_children(|row| {
                spawn_form_box(
                    row,
                    FormPart::NameBox,
                    MenuFieldKind::Text,
                    Some(96.0),
                    |b| {
                        b.spawn(form_text(FormPart::NameValue, "", theme::TEXT));
                        b.spawn(form_text(FormPart::NameCaret, "|", theme::TEXT));
                    },
                );
            });
            spawn_form_buttons(root);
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
        Option<&mut MenuField>,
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
    for (part, mut node, mut text, mut text_color, field) in &mut parts {
        let mut display = Display::Flex;
        let mut label = None::<String>;
        let mut color = None::<Color>;
        let mut cursor = (false, false);
        if let Some(nav) = range {
            let at = |field: RangeField| {
                let lit = nav.range_field == field;
                let editing =
                    nav.range_numeric && matches!(field, RangeField::Min | RangeField::Max);
                (lit, lit && !editing)
            };
            let chosen = |field: RangeField| {
                if nav.range_field == field {
                    theme::CURSOR
                } else {
                    theme::TEXT
                }
            };
            let typed = |field: RangeField| {
                if nav.range_numeric {
                    chosen(field)
                } else {
                    theme::TEXT
                }
            };
            match part {
                FormPart::Header => label = Some(nav.kind.form_title().to_string()),
                FormPart::MinValue => {
                    label = Some(nav.range_min.to_string());
                    color = Some(typed(RangeField::Min));
                }
                FormPart::MaxValue => {
                    label = Some(nav.range_max.to_string());
                    color = Some(typed(RangeField::Max));
                }
                FormPart::MinBox => cursor = at(RangeField::Min),
                FormPart::MaxBox => cursor = at(RangeField::Max),
                FormPart::OkBox => cursor = at(RangeField::Ok),
                FormPart::CancelBox => cursor = at(RangeField::Cancel),
                FormPart::OkLabel => color = Some(chosen(RangeField::Ok)),
                FormPart::CancelLabel => color = Some(chosen(RangeField::Cancel)),
                _ => {}
            }
        } else if let Some(nav) = name {
            let at = |focus: NameFocus| {
                let lit = nav.name_focus == focus;
                (lit, lit && !nav.name_editing)
            };
            let chosen = |focus: NameFocus| {
                if nav.name_focus == focus {
                    theme::CURSOR
                } else {
                    theme::TEXT
                }
            };
            match part {
                FormPart::NameValue => label = Some(nav.name_text.clone()),
                FormPart::NameCaret => display = shown_display(nav.name_editing),
                FormPart::NameBox => cursor = at(NameFocus::Field),
                FormPart::OkBox => cursor = at(NameFocus::Ok),
                FormPart::CancelBox => cursor = at(NameFocus::Cancel),
                FormPart::OkLabel => color = Some(chosen(NameFocus::Ok)),
                FormPart::CancelLabel => color = Some(chosen(NameFocus::Cancel)),
                _ => {}
            }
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
        if let Some(mut field) = field {
            let (lit, pointed) = cursor;
            MenuField::set(&mut field, lit, pointed);
        }
    }
}

fn shown_display(shown: bool) -> Display {
    if shown {
        Display::Flex
    } else {
        Display::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nav(kind: CriteriaKind) -> SearchCriteriaNav {
        SearchCriteriaNav::list(kind, 0)
    }

    #[test]
    fn form_boxes_keep_their_height_and_the_pills_share_the_width() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_form_windows);
        app.update();
        let mut parts = app
            .world_mut()
            .query::<(&FormPart, &Node, Option<&TextFont>)>();
        for (part, node, font) in parts.iter(app.world()) {
            match part {
                FormPart::NameBox => {
                    assert_eq!(node.min_height, FORM_BOX_HEIGHT.val());
                    assert_eq!(node.padding.left, Val::ZERO);
                    assert_eq!(node.justify_content, JustifyContent::FlexStart);
                }
                FormPart::OkBox => assert_eq!(node.flex_grow, OK_SHARE),
                FormPart::CancelBox => assert_eq!(node.flex_grow, CANCEL_SHARE),
                _ => {}
            }
            if let Some(font) = font {
                assert_eq!(font.font_size, text_size::VALUE.into(), "{part:?}");
            }
        }
    }

    /// docs/reference-search-lists-party-pick-mog-wall-implement-084c-w372-20261225.json
    #[test]
    fn the_monstrosity_help_follows_the_cursor_row() {
        let mut pick = SearchPickNav::new(SearchPickKind::Monstrosity);
        let mut lines = Vec::new();
        for _ in 0..SearchPickKind::Monstrosity.rows() {
            lines.push(pick_help(pick, None, &SearchArea::ROWS));
            pick.step(true);
        }
        assert_eq!(
            lines,
            [
                "Select area to search.",
                "Search current region.",
                "Search all areas."
            ]
        );
    }

    #[test]
    fn a_pick_list_takes_its_own_title_only_after_a_send() {
        let title = |kind, sent| pick_title(SearchPickNav::new(kind), sent);
        for kind in [SearchPickKind::Monstrosity, SearchPickKind::Comment] {
            assert_eq!(title(kind, false), None);
        }
        assert_eq!(
            title(SearchPickKind::Monstrosity, true),
            Some("Search by Area")
        );
        assert_eq!(title(SearchPickKind::Comment, true), Some("Comment Type"));
        assert_eq!(title(SearchPickKind::Unity, true), None);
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
        let mut rank = nav(CriteriaKind::Rank);
        assert_eq!(
            rank.apply_key(CriteriaKey::Confirm),
            CriteriaOutcome::SubmitRank(1)
        );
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
    fn name_field_takes_letters_only() {
        let mut nav = SearchCriteriaNav::name(String::new(), NameFocus::Field);
        nav.apply_key(CriteriaKey::Confirm);
        for typed in "a1 B-_.!z123xy 45".chars() {
            nav.apply_key(CriteriaKey::Text(typed));
        }
        assert_eq!(nav.name_text, "aBzxy");
    }

    #[test]
    fn name_field_edit_starts_empty_and_escape_keeps_the_window() {
        let mut nav = SearchCriteriaNav::name("hello".into(), NameFocus::Field);
        nav.apply_key(CriteriaKey::Confirm);
        assert_eq!(nav.name_text, "");
        assert_eq!(nav.apply_key(CriteriaKey::Cancel), CriteriaOutcome::None);
        assert!(!nav.name_editing);
        assert_eq!(nav.name_text, "");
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
    fn master_level_form_opens_at_zero_and_submits_its_range() {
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
        assert_eq!(
            nav.apply_key(CriteriaKey::Confirm),
            CriteriaOutcome::SubmitMasterLevels(1, 1)
        );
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
    fn the_refine_menu_dims_rows_by_the_party_list_it_came_from() {
        use kuluu_render_ui::input_mode::MenuKind;
        use kuluu_render_ui::menu_nav::SearchResultsFocus;
        let dimmed_with = |focus: SearchResultsFocus, shells: [bool; 2]| {
            let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
            stack.push(if focus.over_party {
                MenuKind::Party(Default::default())
            } else {
                MenuKind::Search
            });
            stack.search_results = Some(focus);
            stack.search_refine = Some(0);
            let (_, list) = list_model(&InputMode::Menu(stack), None, shells).expect("refine menu");
            list.rows
                .into_iter()
                .filter(|row| !row.enabled)
                .map(|row| row.label)
                .collect::<Vec<_>>()
        };
        let dimmed = |focus| dimmed_with(focus, [true, true]);
        let over_party = SearchResultsFocus {
            over_party: true,
            ..Default::default()
        };
        assert_eq!(
            dimmed(SearchResultsFocus {
                seekers: true,
                ..over_party
            }),
            MEMBER_LIST_DIM_ROWS
        );
        assert_eq!(
            dimmed(SearchResultsFocus {
                mute_list: true,
                ..Default::default()
            }),
            MEMBER_LIST_DIM_ROWS
        );
        assert_eq!(
            dimmed(SearchResultsFocus {
                requests: true,
                ..over_party
            }),
            SEARCH_DIM_ROWS
        );
        assert_eq!(dimmed(SearchResultsFocus::default()), SEARCH_DIM_ROWS);
        assert_eq!(
            dimmed_with(SearchResultsFocus::default(), [true, false]),
            ["Friend", "Linkshell 2", "Ballista"]
        );
    }

    #[test]
    fn help_lines_use_the_install_table_with_observed_fallbacks() {
        let text = SearchCriteriaText {
            help: MenuTextTable::from_entries(vec![String::new(); 1060]),
            jobs: MenuTextTable::default(),
            rows: MenuTextTable::default(),
            labels: MenuTextTable::default(),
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

    #[test]
    fn the_name_field_starts_at_the_left_and_captions_take_the_menu_face() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_form_windows);
        app.update();
        let mut parts = app
            .world_mut()
            .query::<(&FormPart, &Node, Has<MenuLabelFace>)>();
        for (part, node, menu_face) in parts.iter(app.world()) {
            if *part == FormPart::NameBox {
                assert_eq!(node.justify_content, JustifyContent::FlexStart);
            }
            let caption = matches!(
                part,
                FormPart::Header
                    | FormPart::MinLabel
                    | FormPart::Tilde
                    | FormPart::MaxLabel
                    | FormPart::MinValue
                    | FormPart::MaxValue
                    | FormPart::OkLabel
                    | FormPart::CancelLabel
                    | FormPart::NameLabel
            );
            assert_eq!(menu_face, caption, "{part:?}");
        }
    }

    #[test]
    fn form_boxes_are_shared_fields_and_typing_puts_the_pointer_away() {
        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
        stack.push(kuluu_render_ui::input_mode::MenuKind::Search);
        stack.search_criteria = Some(Box::new(SearchCriteriaNav::name(
            String::new(),
            NameFocus::Field,
        )));
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(stack))
            .add_systems(Startup, spawn_form_windows)
            .add_systems(Update, update_forms);
        let pointed = |app: &mut App| {
            let mut query = app.world_mut().query::<(&FormPart, &MenuField)>();
            query
                .iter(app.world())
                .filter(|(_, field)| field.pointed)
                .map(|(part, _)| *part)
                .collect::<Vec<_>>()
        };
        app.update();
        assert_eq!(pointed(&mut app), vec![FormPart::NameBox]);

        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.search_criteria.as_deref_mut().unwrap().name_editing = true;
        }
        app.update();
        assert_eq!(pointed(&mut app), Vec::new());

        app.insert_resource(InputMode::World);
        app.update();
        let mut fields = app.world_mut().query::<&MenuField>();
        assert!(fields
            .iter(app.world())
            .all(|field| !field.lit && !field.pointed));
    }
}
