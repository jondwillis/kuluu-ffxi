//! Presents player search: the Search > Area list and the Search Results
//! window.
//!
//! The reference draws the area list at the lower left while the Search rows
//! stay drawn with Area lit. Each row names a scope and its kind in
//! parentheses. A search opens a results window at the upper left: a title row
//! with the count and a `more…` mark, then one row per player with a hidden
//! mark, the job details, a rank badge, the name and the zone of a player in
//! another zone (docs/slash-command-november-followup-observations.json
//! `player_search`).
//!
//! The area list carries the scope rows and then one row per region the
//! character has visited a zone of, with that count. Current Region is one of
//! them only when the player's region holds more than one zone. Enter on a region row
//! opens its zone list in place of the area list. The five-row list scrolls
//! with its cursor. The regions and zone names are read from the install
//! ([`SearchAreaTable`]); the visited zones come from the zone-in packet.
//!
//! The results window opens when a search is sent, as an empty frame with the
//! "Downloading data" indicator on the help bar, and draws its title and rows
//! once the answer arrives
//! (docs/search-results-open-burst-paired-implement-084c-w697-20261226.json).
//!
//! A mouse movement over a row of either list moves its cursor, and a primary
//! press reports the row with [`AreaRowPressed`], which the player search
//! owner confirms as Enter does.
//!
//! The menu stack carries `search_area` while the area list is open,
//! `search_zones` while a region's zone list is open over it, and
//! `search_results` while the window is open. The player search owner sets
//! and clears them; this module only draws.

use bevy::ecs::system::SystemParam;
use bevy::picking::events::PointerRelease;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use ffxi_dat::main_dll::PassageZone;
use ffxi_dat::search_regions::SearchAreas;
use kuluu_render_ui::list_cursor::ListViewport;
use kuluu_render_ui::row_budget::{BudgetCard, BudgetFixed, RowBudget, UncutCard};
use kuluu_snapshot::{
    AreaPickList, PlayerSearchRow, PlayerSearchState, PlayerSearchView, SceneSnapshot,
};

use super::layout::{HudPlace, HudRegion};
use super::list_hover::ListHover;
use super::menu_list::{
    self, MenuList, MenuListRow, MenuListSet, RowText, FRAME_PADDING, ROW_END, ROW_HEIGHT,
};
use super::style::{self, space, theme, Length};
use super::typography::CatalogueItalic;
use super::yes_no_prompt::YesNoPrompt;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
pub use kuluu_render_ui::menu_nav::{
    ListFocus, MuteRemoval, SearchResultsFocus, ZoneListFocus, AREA_VISIBLE_ROWS,
};

/// The help line of the area list's Current Area row, its region rows and a zone list.
pub const AREA_HELP: &str = "Select area to search.";
const CURRENT_REGION_HELP: &str = "Search current region.";
const ALL_AREAS_HELP: &str = "Search all areas.";
/// Help-bar title over an area choice: the map's area picker, and the
/// Monstrosity list after a search.
pub const SEARCH_BY_AREA_TITLE: &str = "Search by Area";
/// The help line while the results window is open.
pub const RESULTS_HELP: &str = "Add condition to search.";
pub const MUTE_LIST_TITLE: &str = "Mute List";
/// The help title over the Find Member results.
pub const FIND_MEMBER_TITLE: &str = "Party";
pub const REMOVE_QUESTION: &str = "Remove from the Mute list?";
pub const REMOVE_HELP: &str = "Remove from the Mute list.";
pub const CANNOT_REMOVE_HELP: &str =
    "You do not have the ability to remove someone from the Mute list.";

/// Whether the player may remove a name from the Mute List. The owner of the
/// removal writes it; without one the Delete option stays dimmed.
#[derive(Resource, Debug, Default, PartialEq, Eq)]
pub struct MuteRemoveGate(pub bool);
/// One side of a shown row's details when that job is unset, as the
/// reference draws a player without a support job: the brackets stay and
/// the side is blank, as wide as a code and level such as "BLM49".
const BLANK_JOB: &str = "     ";
/// Player rows the window draws under its title row. The reference frame is
/// this tall; how it pages a longer answer through `more…` is unobserved.
pub const MAX_ROWS: usize = 14;
const WINDOW_WIDTH_PANELS: f32 = 3.25;

/// Room left of an Area row, and between its cursor band and its label, as the reference
/// draws them at 1280x720.
const AREA_ROW_INDENT: Length = Length::points(14.0);
const AREA_LABEL_INSET: Length = Length::points(6.0);
/// Label column widths, which start the scope tags two panel widths into a row and the region
/// counts half a panel further.
const AREA_TAG_COLUMN: Length = space::PANEL_WIDTH.times(2.0);
const AREA_COUNT_COLUMN: Length = space::PANEL_WIDTH.times(2.5);

/// One Area or zone row with its second column.
fn area_row(label: &str, note: String, column: Length) -> MenuListRow {
    MenuListRow {
        note: Some(note),
        note_tint: Some(theme::LIST_TEXT),
        indent: Some(AREA_ROW_INDENT),
        label_inset: Some(AREA_LABEL_INSET),
        label_width: Some(column),
        ..MenuListRow::new(label)
    }
}

/// The text of a player row, here and in the Member List.
pub(super) const ROW_TEXT_SIZE: Length = style::text_size::TITLE;
/// Characters of a shown row's widest details, such as "[NIN99/WHM49]Tar".
const DETAIL_GLYPHS: f32 = 16.0;
/// The details column, as wide as its text in the monospaced face.
pub(super) const DETAIL_WIDTH: Length = ROW_TEXT_SIZE.times(style::MONO_ADVANCE_EM * DETAIL_GLYPHS);
const NAME_WIDTH: Length = Length::points(96.0);
/// Advances of the reference name face, `font    fontshp ` in `ROM/119/51.DAT` of game
/// 30261102_0, for ' ' to '~': each glyph's width less one.
const NAME_ADVANCES: [u8; 95] = [
    3, 5, 7, 9, 9, 9, 9, 4, 5, 5, 9, 7, 5, 7, 3, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 4, 5, 7, 7, 7, 8,
    8, 8, 8, 8, 8, 8, 8, 8, 8, 5, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 6, 8, 6, 7, 7,
    4, 7, 8, 8, 8, 8, 6, 8, 8, 4, 7, 8, 5, 8, 8, 8, 8, 8, 6, 8, 5, 8, 8, 8, 8, 8, 8, 7, 3, 7, 9,
];
/// The part of the name column a name fills, in the units of [`NAME_ADVANCES`], one to a point.
/// The reference drew a name of 79 units whole
/// (docs/stage47-checks-implement-d433-w321-20261228.json) and cut one of 80
/// (docs/stage44-check-implement-d433-w263-20261227.json).
const NAME_TEXT_SHARE: f32 = 0.825;
/// Room a cut name leaves at the end of its text width: three dots in the name face. The
/// reference's cuts, a name of 64 units kept where 72 was not and one of 68 kept, put it
/// between 7.2 and 11.2.
const NAME_CUT_RESERVE: f32 = 9.0;

/// The advance of `glyph` in the reference name face; the widest for a glyph the table lacks.
fn name_advance(glyph: char) -> f32 {
    let advance = u32::from(glyph)
        .checked_sub(u32::from(' '))
        .and_then(|index| NAME_ADVANCES.get(index as usize));
    f32::from(advance.copied().unwrap_or(9))
}

/// `name` as a result row prints it in a name column `column` wide: whole if the reference
/// draws it within the column's text width, else its longest start that leaves the reserve,
/// with an ellipsis.
fn shorten_name(name: &str, column: Length) -> String {
    let room = column.pt() * NAME_TEXT_SHARE;
    if name.chars().map(name_advance).sum::<f32>() <= room {
        return name.to_string();
    }
    let mut used = NAME_CUT_RESERVE;
    let mut kept: String = name
        .chars()
        .take_while(|&glyph| {
            used += name_advance(glyph);
            used <= room
        })
        .collect();
    kept.push('\u{2026}');
    kept
}
pub(super) const MARK_SIZE: Length = Length::points(14.0);
const LABEL_SIZE: Length = Length::points(12.0);
/// The title's column: a result row's mark, details and emblem columns, so the result count
/// starts in the name column.
const TITLE_WIDTH: Length = MARK_SIZE
    .plus(ROW_END)
    .plus(DETAIL_WIDTH)
    .plus(ROW_END)
    .plus(MARK_SIZE);
/// The mark a result row draws in its first column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowMark {
    None,
    /// An anonymous player, drawn as '?'.
    Hidden,
    Seeking,
    AutoParty,
    Away,
}

impl RowMark {
    /// Away comes before auto party, as the reference draws a player with both
    /// (docs/search-result-row-marks-20261222.json). Where seeking stands
    /// against those two is not observed, so that order is Kuluu's own.
    fn of(row: &PlayerSearchRow) -> Self {
        if row.anonymous {
            Self::Hidden
        } else if row.seeking {
            Self::Seeking
        } else if row.away {
            Self::Away
        } else if row.auto_party {
            Self::AutoParty
        } else {
            Self::None
        }
    }

    fn fill(self) -> Option<Color> {
        match self {
            Self::None => None,
            Self::Hidden => Some(theme::SEARCH_HIDDEN_MARK),
            Self::Seeking => Some(theme::SEARCH_SEEK_MARK),
            Self::AutoParty => Some(theme::SEARCH_AUTO_PARTY_MARK),
            Self::Away => Some(theme::SEARCH_AWAY_MARK),
        }
    }

    /// The reference draws a round mark for every flag but the anonymous '?', whose outline is
    /// not recorded.
    fn is_round(self) -> bool {
        matches!(self, Self::Seeking | Self::AutoParty | Self::Away)
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::Hidden => "?",
            Self::Away => "-",
            _ => "",
        }
    }
}

/// The language letters of a seeking, auto-party or mentor player, in the order of the bits
/// from 1 to 8. Each has a fixed cell, blank when its bit is clear (docs/search-result-row-marks-20261222.json).
const LANGUAGE_LETTERS: [&str; 4] = ["J", "E", "G", "F"];
const LANGUAGE_CELL: Length = Length::points(8.0);
const LANGUAGE_SIZE: Length = Length::points(9.0);
const HIDDEN_DETAILS: &str = "[      /      ]";
const MORE_MARK: &str = "\u{25B6}more\u{2026}";

/// The scope rows that open the Search > Area list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchArea {
    CurrentArea,
    CurrentRegion,
    AllAreas,
}

impl SearchArea {
    /// Every scope row in the reference's order. [`scope_rows`] gives those a list holds.
    pub const ROWS: [Self; 3] = [Self::CurrentArea, Self::CurrentRegion, Self::AllAreas];

    pub fn label(self) -> &'static str {
        match self {
            Self::CurrentArea => "Current Area",
            Self::CurrentRegion => "Current Region",
            Self::AllAreas => "All Areas",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Self::CurrentArea => AREA_HELP,
            Self::CurrentRegion => CURRENT_REGION_HELP,
            Self::AllAreas => ALL_AREAS_HELP,
        }
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::CurrentArea => "(Area)",
            Self::CurrentRegion => "(Region)",
            Self::AllAreas => "(World)",
        }
    }
}

/// The loaded Search area tables, or `None` without an install. Without
/// them the area list holds only its scope rows, all three.
#[derive(Resource, Default)]
pub struct SearchAreaTable(pub Option<SearchAreas>);

/// The install's Odyssean Passage zone table, which the Monstrosity list of Search filters by.
/// Empty without an install.
#[derive(Resource, Default)]
pub struct PassageTable(pub Vec<PassageZone>);

/// A zone's Belligerency cap, or `None` for a zone without one.
pub fn belligerency_cap(passage: &[PassageZone], zone: u16) -> Option<u8> {
    let row = passage.iter().find(|row| row.zone == zone)?;
    (row.belligerency_cap > 0).then_some(row.belligerency_cap)
}

/// The note of a zone row that shows the Belligerency cap.
pub fn cap_note(cap: u8) -> String {
    format!("~Lv{cap:>2}")
}

/// A row of the Search > Area list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaRow {
    Scope(SearchArea),
    /// A region with `count` zones the character has visited.
    Region {
        region: usize,
        count: usize,
    },
    Zone(u16),
}

/// What the area list shows under its scope rows: regions, or the zones of every region.
/// The window key changes it, and it stays for the next time the list opens
/// (docs/charts/ui-menus-window-key-panes.md#search-area-list).
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AreaListView {
    #[default]
    Regions,
    Zones,
}

impl AreaListView {
    /// The view of an event's zone window. Its Belligerency list has no region rows
    /// (docs/charts/ui-menus-window-key-panes.md#search-area-list).
    pub fn for_event(self, belligerency: bool) -> Self {
        if belligerency {
            Self::Zones
        } else {
            self
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Regions => Self::Zones,
            Self::Zones => Self::Regions,
        }
    }
}

/// The scope rows of the area list for a player in `zone`. Current Region stands only when the
/// region of `zone` holds more than one zone, visited or not
/// (docs/charts/ui-menus-window-key-panes.md#search-area-list). Without the tables all three stand.
pub fn scope_rows(table: Option<&SearchAreas>, zone: Option<u16>) -> Vec<SearchArea> {
    let has_region = table.is_none_or(|table| {
        zone.and_then(|zone| table.region_of(zone))
            .is_some_and(|region| table.regions()[region].zones.len() > 1)
    });
    SearchArea::ROWS
        .into_iter()
        .filter(|area| has_region || *area != SearchArea::CurrentRegion)
        .collect()
}

/// The rows of the area list: the scope rows, then every region with a
/// visited zone in the reference's order, or the zones of those regions.
pub fn area_rows(
    table: Option<&SearchAreas>,
    snapshot: &SceneSnapshot,
    view: AreaListView,
) -> Vec<AreaRow> {
    let mut rows: Vec<AreaRow> = scope_rows(table, snapshot.zone_id)
        .into_iter()
        .map(AreaRow::Scope)
        .collect();
    if let Some(table) = table {
        rows.extend(region_or_zone_rows(table, view, |zone| {
            snapshot.zone_visited(zone)
        }));
    }
    rows
}

/// Every region with a `listed` zone, or the listed zones of every region, in region order.
fn region_or_zone_rows(
    table: &SearchAreas,
    view: AreaListView,
    listed: impl Fn(u16) -> bool + Copy,
) -> Vec<AreaRow> {
    let regions = table.listed_regions(listed).into_iter();
    match view {
        AreaListView::Regions => regions
            .map(|(region, count)| AreaRow::Region { region, count })
            .collect(),
        AreaListView::Zones => regions
            .flat_map(|(region, _)| table.listed_zones(region, listed))
            .map(AreaRow::Zone)
            .collect(),
    }
}

/// The rows of Search > Monstrosity: the scope rows, then each visited zone with a Belligerency
/// cap, in region order. The window key does not change them
/// (docs/charts/ui-menus-window-key-panes.md#search-area-list).
pub fn monstrosity_rows(
    table: Option<&SearchAreas>,
    passage: &[PassageZone],
    snapshot: &SceneSnapshot,
) -> Vec<AreaRow> {
    let mut rows: Vec<AreaRow> = scope_rows(table, snapshot.zone_id)
        .into_iter()
        .map(AreaRow::Scope)
        .collect();
    if let Some(table) = table {
        rows.extend(region_or_zone_rows(table, AreaListView::Zones, |zone| {
            snapshot.zone_visited(zone) && belligerency_cap(passage, zone).is_some()
        }));
    }
    rows
}

/// The rows of an event's zone window: those of the area list without its scope rows, over the
/// zones the event offers. `opened` is the region whose zones it shows
/// (docs/charts/ui-menus-window-key-panes.md#search-area-list).
pub fn event_area_rows(
    table: Option<&SearchAreas>,
    offered: &AreaPickList,
    view: AreaListView,
    opened: Option<usize>,
    visited: impl Fn(u16) -> bool,
) -> Vec<AreaRow> {
    let Some(table) = table else {
        return Vec::new();
    };
    let listed = |zone: u16| visited(zone) && offered.level(zone).is_some();
    match opened {
        Some(region) => table
            .listed_zones(region, listed)
            .into_iter()
            .map(AreaRow::Zone)
            .collect(),
        None => region_or_zone_rows(table, view.for_event(offered.belligerency), listed),
    }
}

/// The zones of `region`'s zone list: the visited ones, in table order.
pub fn zone_rows(table: &SearchAreas, region: usize, snapshot: &SceneSnapshot) -> Vec<u16> {
    table.listed_zones(region, |zone| snapshot.zone_visited(zone))
}

fn search_stack(mode: &InputMode) -> Option<&kuluu_render_ui::input_mode::MenuStack> {
    match mode {
        InputMode::Menu(stack) if holds_results_level(stack) => Some(stack),
        _ => None,
    }
}

/// The Search level holds these windows. The View Request list also stands on
/// the Party level, whose rows stay drawn beside it.
pub fn holds_results_level(stack: &kuluu_render_ui::input_mode::MenuStack) -> bool {
    stack.current().is_some_and(|level| match level.kind {
        MenuKind::Search => true,
        MenuKind::Party(_) => stack.search_results.is_some_and(|focus| focus.over_party),
        _ => false,
    })
}

/// True while the Search level is on top with its area list open.
pub fn area_list_open(mode: &InputMode) -> bool {
    search_stack(mode).is_some_and(|stack| stack.search_area.is_some())
}

/// The help line while the area list is open: the cursor row's, and a zone list's own.
pub fn area_help(mode: &InputMode, table: Option<&SearchAreas>, zone: Option<u16>) -> &'static str {
    search_stack(mode)
        .filter(|stack| stack.search_zones.is_none())
        .and_then(|stack| stack.search_area)
        .and_then(|focus| scope_rows(table, zone).get(focus.cursor).copied())
        .map_or(AREA_HELP, SearchArea::help)
}

/// True while a list opened from the Search rows takes the keys beside them. Those rows then
/// keep their cursor and give up the pointer.
pub fn child_list_open(stack: &kuluu_render_ui::input_mode::MenuStack) -> bool {
    stack.search_area.is_some()
        || stack.search_pick.is_some()
        || stack
            .search_results
            .is_some_and(|focus| focus.removal.is_some())
}

/// True while the Search level is on top with its results window open.
pub fn results_open(mode: &InputMode) -> bool {
    search_stack(mode).is_some_and(|stack| stack.search_results.is_some())
}

/// True while the results window waits for its answer and owns the help line.
pub fn results_pending(mode: &InputMode) -> bool {
    results_focus(mode).is_some_and(|focus| focus.awaiting.is_some())
}

/// The results window's state while it owns the help line.
pub fn results_focus(mode: &InputMode) -> Option<SearchResultsFocus> {
    search_stack(mode)
        .filter(|stack| {
            stack.search_area.is_none()
                && stack.search_pick.is_none()
                && stack.search_criteria.is_none()
                && stack.search_refine.is_none()
        })
        .and_then(|stack| stack.search_results)
}

/// The help line while the results window is open: the title row's line, and
/// none while the window waits for its answer or the cursor is on a player row, as the reference shows. The Mute
/// List's Delete option states whether it can act.
pub fn results_help(mode: &InputMode, may_remove: bool) -> &'static str {
    match search_stack(mode).and_then(|stack| stack.search_results) {
        Some(focus) if focus.awaiting.is_some() => "",
        Some(focus) => match focus.removal {
            Some(MuteRemoval::Options) if may_remove => REMOVE_HELP,
            Some(MuteRemoval::Options) => CANNOT_REMOVE_HELP,
            Some(MuteRemoval::Confirm { .. }) => "",
            None if focus.cursor > 0 || focus.row_option.is_some() => "",
            None => RESULTS_HELP,
        },
        None => RESULTS_HELP,
    }
}

/// The help-bar title over the results window.
pub fn results_title(mode: &InputMode) -> &'static str {
    match search_stack(mode).and_then(|stack| stack.search_results) {
        Some(focus) if focus.mute_list => MUTE_LIST_TITLE,
        Some(focus) if focus.seekers => FIND_MEMBER_TITLE,
        _ => "Search",
    }
}

/// True when the results window stands without the rows under it: the Search
/// rows, or the Party rows while the Search criteria menu or a criterion window
/// takes their place
/// (docs/party-submenu-kuluu-check-implement-084c-w14-20261224.json
/// `find_member`).
pub fn hides_search_rows(stack: &kuluu_render_ui::input_mode::MenuStack) -> bool {
    let criteria = stack.search_criteria.is_some()
        || stack.search_refine.is_some()
        || stack
            .search_pick
            .is_some_and(|pick| pick.kind == kuluu_render_ui::search_nav::SearchPickKind::Comment);
    stack.current().is_some_and(|level| match level.kind {
        MenuKind::Search => {
            stack.search_mentor
                || stack.search_results.is_some_and(|focus| focus.direct)
                || stack.search_comment.is_some()
                || criteria
        }
        MenuKind::Party(_) => criteria && holds_results_level(stack),
        _ => false,
    })
}

/// The nation rank badge of a shown row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Emblem {
    pub nation: u8,
    pub rank: u8,
}

/// What one player row draws.
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    /// The `?` mark of a player who hides their details.
    pub mark: RowMark,
    pub details: String,
    pub emblem: Option<Emblem>,
    pub name: String,
    /// The player's zone when it differs from the viewer's own.
    pub zone: Option<u16>,
    pub relation: NameRelation,
    /// The language bits the row prints; 0 unless the player seeks a party, auto-invites or
    /// is a mentor (docs/paired-readings-implement-d433-w229-20261227.json).
    pub languages: u16,
    /// The mark before the name of a player with a search comment.
    pub comment: Option<Color>,
}

/// The colour of the comment mark, the genre's. A type outside the known
/// genres still marks the row.
pub(super) fn comment_color(comment: Option<u32>) -> Option<Color> {
    use ffxi_proto::map::search_comment::Genre;
    comment.map(|kind| {
        super::search_comment::genre_color(Genre::from_comment_type(kind).unwrap_or(Genre::Others))
    })
}

const COMMENT_MARK_SIZE: Length = Length::points(5.0);

/// The round comment mark. It sits in the gap before the name and takes no width of its own,
/// so a row's name starts where the reference draws it.
pub(super) fn comment_mark<M: Component>(mark: M) -> impl Bundle {
    (
        mark,
        Node {
            width: COMMENT_MARK_SIZE.val(),
            height: COMMENT_MARK_SIZE.val(),
            flex_shrink: 0.0,
            align_self: AlignSelf::FlexStart,
            margin: UiRect {
                left: ROW_END.times(-1.0).val(),
                right: COMMENT_MARK_SIZE.times(-1.0).val(),
                top: COMMENT_MARK_SIZE.times(0.5).val(),
                ..UiRect::ZERO
            },
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(Color::NONE),
        Visibility::Hidden,
    )
}

/// What the window draws for one answer.
#[derive(Debug, Clone, PartialEq)]
pub struct ResultsView {
    /// The server's count, shown in the title row.
    pub total: u16,
    pub rows: Vec<RowView>,
}

/// The rows the window draws, at most [`MAX_ROWS`].
pub fn row_count(view: &PlayerSearchView) -> usize {
    if view.state == PlayerSearchState::Rows {
        view.rows.len().min(MAX_ROWS)
    } else {
        0
    }
}

/// The zone whose name the window's rows leave out: the player's own, except
/// on a Unity's members, where every row names its zone
/// (docs/unity-lists-observations-20261221.json `observed_rows`).
fn unnamed_zone(focus: SearchResultsFocus, own_zone: Option<u16>) -> Option<u16> {
    own_zone.filter(|_| !focus.unity)
}

/// The window's content, or `None` until rows arrive.
pub fn project(
    view: &PlayerSearchView,
    own_zone: Option<u16>,
    party: &PartyNames,
) -> Option<ResultsView> {
    (view.state == PlayerSearchState::Rows).then(|| ResultsView {
        total: view.total,
        rows: view
            .rows
            .iter()
            .take(row_count(view))
            .map(|row| project_row(row, own_zone, party))
            .collect(),
    })
}

/// One job of a shown row: its code and a two-digit level ("BLM06"), or
/// blank for [`super::status_panel::job_slot_blank`]. The reference padded a support level of 6; a
/// main level under 10 takes the same form but is unobserved.
pub(super) fn job_field(job: u8, level: u8) -> String {
    if super::status_panel::job_slot_blank(job) {
        return BLANK_JOB.to_string();
    }
    format!("{}{level:02}", super::status_panel::job_abbrev(job))
}

/// The names the player's own party gives the result rows. It is empty while the player is in no
/// party, as the reference colours no name then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartyNames {
    own: Option<String>,
    others: Vec<String>,
}

impl PartyNames {
    pub fn of(snapshot: &SceneSnapshot) -> Self {
        let Some(own) = snapshot.self_char_id.and_then(|id| {
            snapshot
                .party
                .iter()
                .find(|member| member.id == id)
                .map(|member| (id, member.party_no, member.name.clone()))
        }) else {
            return Self::default();
        };
        let (id, party_no, name) = own;
        let others: Vec<String> = snapshot
            .party
            .iter()
            .filter(|member| member.id != id && member.party_no == party_no)
            .filter_map(|member| member.name.clone())
            .collect();
        if others.is_empty() {
            return Self::default();
        }
        Self { own: name, others }
    }

    pub(super) fn relation(&self, name: &str) -> NameRelation {
        if self.own.as_deref() == Some(name) {
            NameRelation::Own
        } else if self.others.iter().any(|member| member == name) {
            NameRelation::Party
        } else {
            NameRelation::Other
        }
    }
}

/// Who a result row names, relative to the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameRelation {
    Own,
    Party,
    Other,
}

impl NameRelation {
    pub(super) fn color(self) -> Color {
        match self {
            Self::Own => theme::SEARCH_SELF_NAME,
            Self::Party => theme::SEARCH_PARTY_NAME,
            Self::Other => theme::TEXT,
        }
    }
}

pub fn project_row(row: &PlayerSearchRow, own_zone: Option<u16>, party: &PartyNames) -> RowView {
    let shown = !row.anonymous;
    let details = match (shown, row.jobs, row.levels) {
        (true, Some((main, sub)), Some((main_level, sub_level))) => format!(
            "[{}/{}]{}",
            job_field(main, main_level),
            job_field(sub, sub_level),
            super::party_member_list::race_tag(main, sub, row.race),
        ),
        _ => HIDDEN_DETAILS.to_string(),
    };
    let emblem = match (shown, row.nation, row.nation_rank) {
        (true, Some(nation), Some(rank)) => Some(Emblem { nation, rank }),
        _ => None,
    };
    RowView {
        mark: RowMark::of(row),
        details,
        emblem,
        name: row.name.clone(),
        relation: party.relation(&row.name),
        languages: if row.seeking || row.auto_party || row.mentor {
            row.languages
        } else {
            0
        },
        zone: row.zone.filter(|zone| Some(*zone) != own_zone),
        comment: comment_color(row.comment),
    }
}

pub struct PlayerSearchPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl PlayerSearchPresentationPlugin {
    /// `schedule` spawns both windows; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for PlayerSearchPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        super::list_view::add_scroll_grip(app);
        app.init_resource::<MuteRemoveGate>()
            .init_resource::<ResultsList>()
            .add_message::<PointerRelease>()
            .add_message::<AreaRowPressed>()
            .init_resource::<AreaListView>()
            .add_systems(Update, (area_list_hover, area_list_press))
            .add_systems(
                self.spawn_schedule,
                (spawn_area_list, spawn_results_window, spawn_remove_option),
            )
            .add_systems(
                Update,
                (
                    update_area_list.before(MenuListSet),
                    (drag_results_grip, update_results_window)
                        .chain()
                        .before(super::item_screen::yield_compass_and_clock),
                    update_remove_option.before(MenuListSet),
                    update_remove_question.before(MenuListSet),
                ),
            );
    }
}

#[derive(Component)]
struct RemoveOption;
#[derive(Component)]
struct RemoveOptionList;

/// The Mute List's Options box: one Delete row at the right of the frame.
fn spawn_remove_option(mut commands: Commands) {
    let (list, mut body, fill, border) = menu_list::frame();
    body.width = Val::Percent(100.0);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            RemoveOption,
            Node {
                position_type: PositionType::Absolute,
                top: space::BELOW_TOP_ROW.val(),
                right: space::MARGIN.val(),
                width: space::PANEL_WIDTH.val(),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z + 1),
        ))
        .with_children(|panel| {
            style::spawn_title(panel, (), super::blacklist::OPTIONS_TITLE);
            panel
                .spawn((RemoveOptionList, list, body, fill, border))
                .with_children(|list| menu_list::spawn_slots(list, 1, |_, _| {}));
        });
}

fn update_remove_option(
    mode: Res<InputMode>,
    gate: Res<MuteRemoveGate>,
    mut panel: Query<&mut Node, (With<RemoveOption>, Without<RemoveOptionList>)>,
    mut lists: Query<(&mut MenuList, &mut Node), (With<RemoveOptionList>, Without<RemoveOption>)>,
) {
    let removal = search_stack(&mode)
        .and_then(|stack| stack.search_results)
        .and_then(|focus| focus.removal);
    let want = if removal.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if let Ok(mut node) = panel.single_mut() {
        if node.display != want {
            node.display = want;
        }
    }
    let want = removal.map(|removal| MenuList {
        question: None,
        rows: vec![MenuListRow {
            enabled: gate.0,
            ..MenuListRow::pill(super::blacklist::DELETE_LABEL)
        }],
        cursor: Some(0),
        focused: matches!(removal, MuteRemoval::Options),
    });
    for (mut list, mut node) in &mut lists {
        menu_list::present(&mut node, &mut list, want.clone());
    }
}

/// Shows the removal question in the shared prompt while it is up, and clears
/// only this question.
fn update_remove_question(mode: Res<InputMode>, prompt: Option<ResMut<YesNoPrompt>>) {
    let Some(mut prompt) = prompt else {
        return;
    };
    let want = search_stack(&mode)
        .and_then(|stack| stack.search_results)
        .and_then(|focus| match focus.removal {
            Some(MuteRemoval::Confirm { yes }) => {
                Some((REMOVE_QUESTION.to_owned(), usize::from(!yes)))
            }
            _ => None,
        });
    let owned = prompt
        .0
        .as_ref()
        .is_some_and(|(text, _)| text == REMOVE_QUESTION);
    if (want.is_some() || owned) && prompt.0 != want {
        prompt.0 = want;
    }
}

#[derive(Component)]
pub(super) struct AreaList;

pub(super) fn spawn_area_list(mut commands: Commands) {
    let (list, node, fill, border) = menu_list::frame();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            AreaList,
            BudgetCard,
            UncutCard,
            // The list stands on the chat log, as the reference's does.
            HudPlace::at(HudRegion::AboveChat),
            RowText::Tagged,
            list,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|list| {
            menu_list::spawn_slots_in(list, RowText::Tagged, AREA_VISIBLE_ROWS, |row, slot| {
                row.insert(AreaListSlot(slot));
            })
        });
}

#[derive(Component, Clone, Copy)]
struct AreaListSlot(usize);

/// A primary press on the area or zone list row at `index` of the whole list.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AreaRowPressed {
    pub index: usize,
}

/// The first drawn row and the row count of the list that takes the pointer:
/// the zone list over the area list, else the area list. `None` while another
/// window owns the input.
fn pointed_list(
    mode: &InputMode,
    table: Option<&SearchAreas>,
    snapshot: &SceneSnapshot,
    view: AreaListView,
) -> Option<(usize, usize)> {
    let stack = search_stack(mode)?;
    if !holds_results_level(stack)
        || stack.search_criteria.is_some()
        || stack.search_refine.is_some()
        || stack.search_pick.is_some()
    {
        return None;
    }
    let focus = stack.search_area?;
    Some(match (stack.search_zones, table) {
        (Some(zones), Some(table)) => (
            zones.list.top,
            zone_rows(table, zones.region, snapshot).len(),
        ),
        _ => (focus.top, area_rows(table, snapshot, view).len()),
    })
}

fn area_list_hover(
    mut mode: ResMut<InputMode>,
    scene: Res<SceneState>,
    table: Option<Res<SearchAreaTable>>,
    view: Option<Res<AreaListView>>,
    mut hover: ListHover,
    rows: Query<(Entity, &Hovered, &AreaListSlot)>,
) {
    let pointed = hover.take(rows.iter().map(|(row, hovered, _)| (row, hovered.0)));
    let Some((_, _, slot)) = pointed.and_then(|row| rows.get(row).ok()) else {
        return;
    };
    let table = table.as_deref().and_then(|table| table.0.as_ref());
    let view = view.as_deref().copied().unwrap_or_default();
    let Some((top, len)) = pointed_list(&mode, table, &scene.snapshot, view) else {
        return;
    };
    let cursor = top + slot.0;
    if cursor >= len {
        return;
    }
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    match (stack.search_zones.as_mut(), table) {
        (Some(zones), Some(_)) => zones.list.cursor = cursor,
        _ => {
            if let Some(focus) = stack.search_area.as_mut() {
                focus.cursor = cursor;
            }
        }
    }
}

fn area_list_press(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    table: Option<Res<SearchAreaTable>>,
    view: Option<Res<AreaListView>>,
    rows: Query<&AreaListSlot>,
    mut releases: MessageReader<PointerRelease>,
    parents: Query<&ChildOf>,
    mut pressed: MessageWriter<AreaRowPressed>,
) {
    let slots = super::primary_released_rows(&mut releases, &rows, &parents);
    let table = table.as_deref().and_then(|table| table.0.as_ref());
    let view = view.as_deref().copied().unwrap_or_default();
    let Some((top, len)) = pointed_list(&mode, table, &scene.snapshot, view) else {
        return;
    };
    for slot in slots {
        let index = top + slot.0;
        if index < len {
            pressed.write(AreaRowPressed { index });
        }
    }
}

/// The five rows an open list draws from `focus.top`, with the cursor
/// relative to them.
fn visible_window(rows: Vec<MenuListRow>, focus: ListFocus) -> (Vec<MenuListRow>, usize) {
    let shown = rows
        .into_iter()
        .skip(focus.top)
        .take(AREA_VISIBLE_ROWS)
        .collect();
    (shown, focus.cursor - focus.top)
}

/// A zone's row, or `None` for a zone without a name.
fn zone_row(table: &SearchAreas, zone: u16) -> Option<MenuListRow> {
    let label = table.label(zone)?;
    Some(area_row(
        &label.name,
        format!("({})", label.short),
        AREA_TAG_COLUMN,
    ))
}

/// The list the area or zone rows draw, or `None` while both are closed.
fn area_list(
    mode: &InputMode,
    table: Option<&SearchAreas>,
    snapshot: &SceneSnapshot,
    view: AreaListView,
) -> Option<MenuList> {
    let stack = search_stack(mode)?;
    let focus = stack.search_area?;
    let (rows, list) = match (stack.search_zones, table) {
        (Some(zones), Some(table)) => {
            let rows = zone_rows(table, zones.region, snapshot)
                .into_iter()
                .filter_map(|zone| zone_row(table, zone))
                .collect();
            (rows, zones.list)
        }
        _ => {
            let rows = area_rows(table, snapshot, view)
                .into_iter()
                .filter_map(|row| match row {
                    AreaRow::Scope(area) => {
                        Some(area_row(area.label(), area.tag().into(), AREA_TAG_COLUMN))
                    }
                    AreaRow::Region { region, count } => Some(area_row(
                        table.map_or("", |t| t.regions()[region].name),
                        format!("[{count}]"),
                        AREA_COUNT_COLUMN,
                    )),
                    AreaRow::Zone(zone) => zone_row(table?, zone),
                })
                .collect();
            (rows, focus)
        }
    };
    let (rows, cursor) = visible_window(rows, list);
    Some(MenuList {
        rows,
        cursor: Some(cursor),
        focused: true,
        ..default()
    })
}

pub(super) fn update_area_list(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    table: Option<Res<SearchAreaTable>>,
    view: Option<Res<AreaListView>>,
    mut lists: Query<(&mut Node, &mut MenuList), With<AreaList>>,
) {
    let Ok((mut node, mut list)) = lists.single_mut() else {
        return;
    };
    let want = area_list(
        &mode,
        table.as_deref().and_then(|table| table.0.as_ref()),
        &scene.snapshot,
        view.as_deref().copied().unwrap_or_default(),
    );
    menu_list::present_with_min_width(
        &mut node,
        &mut list,
        want,
        space::PANEL_WIDTH.times(WINDOW_WIDTH_PANELS).val(),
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

#[derive(Component)]
pub(super) struct ResultsWindow;

/// Slot 0 is the title row; slot `n` draws player row `n - 1`.
#[derive(Component, Clone, Copy)]
struct RowSlot(usize);

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Part {
    Details,
    Name,
    Zone,
    EmblemRank,
    Count,
    More,
    MarkGlyph,
    Language(usize),
}

/// A mark node that hides as a unit.
#[derive(Component, Clone, Copy)]
enum Mark {
    Unknown,
    Emblem,
    Comment,
}

fn spawn_results_window(mut commands: Commands) {
    let (mut node, fill, border) = super::chrome::menu_frame();
    node.display = Display::None;
    node.flex_direction = FlexDirection::Column;
    node.min_width = space::PANEL_WIDTH.times(WINDOW_WIDTH_PANELS).val();
    node.padding = UiRect::vertical(FRAME_PADDING.val());
    // The reference stacks the rows with no gap: its frame holds the title and 14 rows.
    node.row_gap = Val::ZERO;
    node.min_height = results_min_height(MAX_ROWS);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ResultsWindow,
            RowBudget::new(MAX_ROWS, ROW_HEIGHT.pt()),
            super::item_screen::CoversCompassClock,
            HudPlace::at(HudRegion::LeftStack),
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            for slot in 0..=MAX_ROWS {
                // The cursor bar spans the whole row, as the reference's does.
                let (cell, fill) = menu_list::focus_cell(false);
                let mut spawned = window.spawn((
                    RowSlot(slot),
                    Node {
                        display: Display::None,
                        align_items: AlignItems::Center,
                        column_gap: ROW_END.val(),
                        height: ROW_HEIGHT.val(),
                        padding: UiRect::horizontal(ROW_END.val()),
                        border_radius: cell.border_radius,
                        ..default()
                    },
                    fill,
                ));
                if slot == 0 {
                    spawned.insert(BudgetFixed(0.0));
                }
                spawned.with_children(|row| {
                    if slot == 0 {
                        spawn_title_row(row);
                    } else {
                        spawn_player_row(row);
                    }
                });
            }
            window
                .spawn(super::list_view::scrollbar_dock())
                .with_children(|dock| {
                    super::list_view::spawn_scrollbar(dock, ResultsTrack, ResultsThumb);
                });
        });
}

#[derive(Component)]
struct ResultsTrack;

#[derive(Component)]
struct ResultsThumb;

/// The height of a window whose list draws `rows` under its title row.
fn results_min_height(rows: usize) -> Val {
    ROW_HEIGHT
        .times(rows as f32 + 1.0)
        .plus(FRAME_PADDING.times(2.0))
        .val()
}

/// The page of the results window. The pointer scrolls it.
#[derive(Resource, Debug, Default)]
struct ResultsList {
    viewport: ListViewport,
    total: usize,
    visible: usize,
}

/// Scrolls the results by the pointer.
fn drag_results_grip(
    mut mode: ResMut<InputMode>,
    mut list: ResMut<ResultsList>,
    mut drag: ResMut<super::list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<ResultsThumb>>,
) {
    let focus = search_stack(&mode).and_then(|stack| stack.search_results);
    let Some(focus) = focus.filter(|focus| focus.awaiting.is_none() && focus.removal.is_none())
    else {
        return;
    };
    let Ok(thumb) = thumbs.single() else {
        return;
    };
    // The cursor counts the title row, and the page does not.
    let row = focus.cursor.saturating_sub(1);
    let start = list.viewport.start;
    let next = drag.page_for_own_cursor(thumb, start, row, list.total, list.visible);
    let Some((start, row)) = next else {
        return;
    };
    list.viewport.start = start;
    if let InputMode::Menu(stack) = &mut *mode {
        if let Some(focus) = stack.search_results.as_mut() {
            focus.cursor = row + 1;
        }
    }
}

/// The first drawn result row and the bar over it.
#[derive(SystemParam)]
struct ResultsPage<'w, 's> {
    list: ResMut<'w, ResultsList>,
    budgets: Query<'w, 's, &'static RowBudget, With<ResultsWindow>>,
    tracks: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<ResultsTrack>,
            Without<ResultsThumb>,
            Without<ResultsWindow>,
            Without<RowSlot>,
            Without<Mark>,
        ),
    >,
    thumbs: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<ResultsThumb>,
            Without<ResultsTrack>,
            Without<ResultsWindow>,
            Without<RowSlot>,
            Without<Mark>,
        ),
    >,
}

fn text_part(part: Part, size: Length, color: Color) -> impl Bundle {
    (
        part,
        Text::new(""),
        TextLayout::no_wrap(),
        style::text_font(size),
        TextColor(color),
        style::text_outline(),
    )
}

fn spawn_title_row(row: &mut ChildSpawnerCommands) {
    row.spawn(Node {
        width: TITLE_WIDTH.val(),
        flex_grow: 0.0,
        flex_shrink: 0.0,
        ..menu_list::focus_cell(false).0
    })
    .with_children(|cell| {
        cell.spawn((
            Text::new("Search Results"),
            TextLayout::no_wrap(),
            style::text_font(LABEL_SIZE),
            super::list_view::list_heading_style(),
            TextColor(theme::TEXT),
            style::text_outline(),
        ));
    });
    row.spawn(text_part(Part::Count, LABEL_SIZE, theme::TEXT));
    row.spawn((
        text_part(Part::More, LABEL_SIZE, theme::TEXT),
        Node {
            margin: UiRect::left(Val::Auto),
            ..default()
        },
    ));
}

fn spawn_player_row(row: &mut ChildSpawnerCommands) {
    // The hidden mark keeps its column on every row so the details align.
    row.spawn(mark_node(Mark::Unknown, theme::SEARCH_HIDDEN_MARK))
        .with_children(|mark| {
            mark.spawn((
                Part::MarkGlyph,
                Text::new("?"),
                style::text_font(Length::points(10.0)),
                TextColor(Color::WHITE),
            ));
        });
    row.spawn(Node {
        width: DETAIL_WIDTH.val(),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|cell| {
        cell.spawn(text_part(Part::Details, ROW_TEXT_SIZE, theme::TEXT));
    });
    row.spawn(mark_node(Mark::Emblem, theme::DANGER))
        .with_children(|mark| {
            mark.spawn((
                Part::EmblemRank,
                CatalogueItalic,
                Text::new(""),
                style::text_font(Length::points(9.0)),
                TextColor(Color::WHITE),
            ));
        });
    row.spawn(comment_mark(Mark::Comment));
    row.spawn(Node {
        width: NAME_WIDTH.val(),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|cell| {
        cell.spawn((
            text_part(Part::Name, ROW_TEXT_SIZE, theme::TEXT),
            CatalogueItalic,
        ));
    });
    row.spawn(Node {
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|letters| {
        for slot in 0..LANGUAGE_LETTERS.len() {
            letters
                .spawn(Node {
                    width: LANGUAGE_CELL.val(),
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|cell| {
                    cell.spawn(text_part(Part::Language(slot), LANGUAGE_SIZE, theme::TEXT));
                });
        }
    });
    row.spawn(text_part(Part::Zone, ROW_TEXT_SIZE, theme::TEXT));
}

fn mark_node(mark: Mark, fill: Color) -> impl Bundle {
    (
        mark,
        crate::hud::chrome::mark_badge(MARK_SIZE, fill),
        Visibility::Hidden,
    )
}

type WindowNode = (With<ResultsWindow>, Without<RowSlot>);
type SlotNodes = (
    &'static RowSlot,
    &'static mut Node,
    &'static mut BackgroundGradient,
    &'static Children,
);
type MarkParts = (
    &'static Mark,
    &'static mut Node,
    &'static mut Visibility,
    &'static mut BackgroundColor,
);
type MarkNodes = (Without<ResultsWindow>, Without<RowSlot>);

/// The window's row nodes and the parts inside them.
#[derive(bevy::ecs::system::SystemParam)]
struct ResultsParts<'w, 's> {
    slots: Query<'w, 's, SlotNodes, Without<ResultsWindow>>,
    marks: Query<'w, 's, MarkParts, MarkNodes>,
    texts: Query<'w, 's, (&'static Part, &'static mut Text, &'static mut TextColor)>,
    children: Query<'w, 's, &'static Children>,
}

/// What one slot shows: the title row, a player row or nothing.
enum SlotContent<'a> {
    Title(u16),
    Player(&'a RowView),
}

fn update_results_window(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    short_names: Option<Res<super::party_frame::ZoneShortNames>>,
    mut window_q: Query<&mut Node, WindowNode>,
    mut parts: ResultsParts,
    mut page: ResultsPage,
) {
    let Ok(mut window) = window_q.single_mut() else {
        return;
    };
    let presented = mode.menu_presentation();
    let focus_state = search_stack(presented).and_then(|stack| stack.search_results);
    let view = focus_state
        .filter(|focus| focus.awaiting.is_none())
        .and_then(|focus| {
            project(
                &scene.snapshot.player_search,
                unnamed_zone(focus, scene.snapshot.zone_id),
                &PartyNames::of(&scene.snapshot),
            )
        });
    // The frame stands while it waits, so the open transition runs from the
    // send and the content shows at the later of its end and the answer.
    let want = if focus_state.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if window.display != want {
        window.display = want;
    }
    let Some(focus_state) = focus_state else {
        *page.list = ResultsList::default();
        return;
    };
    let visible = page.budgets.single().map_or(MAX_ROWS, RowBudget::visible);
    let min_height = results_min_height(visible);
    if window.min_height != min_height {
        window.min_height = min_height;
    }
    let total = view.as_ref().map_or(0, |view| view.rows.len());
    page.list.total = total;
    page.list.visible = visible;
    page.list
        .viewport
        .follow_rows(focus_state.cursor.saturating_sub(1), total, visible);
    let start = page.list.viewport.start;
    if let (Ok(mut track), Ok(mut thumb)) = (page.tracks.single_mut(), page.thumbs.single_mut()) {
        super::list_view::apply_scrollbar_page(&mut track, &mut thumb, start, total, visible);
    }
    let ResultsParts {
        slots,
        marks,
        texts,
        children: children_q,
    } = &mut parts;
    // The list behind the Mute List's Delete option dims its text. The list
    // behind any box, and under a chat line, draws no cursor.
    let dimmed = focus_state.removal.is_some();
    let lit_row =
        (!dimmed && focus_state.row_option.is_none() && matches!(&*mode, InputMode::Menu(_)))
            .then_some(focus_state.cursor);
    for (slot, mut node, mut fill, row_children) in slots.iter_mut() {
        // The list row this slot draws, as the cursor numbers it: 0 is the title.
        let row = if slot.0 == 0 { 0 } else { start + slot.0 };
        let content = view.as_ref().and_then(|view| {
            if slot.0 == 0 {
                Some(SlotContent::Title(view.total))
            } else if slot.0 <= visible {
                view.rows.get(row - 1).map(SlotContent::Player)
            } else {
                None
            }
        });
        let display = if content.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let Some(content) = content else {
            continue;
        };
        let lit = menu_list::focus_cell(lit_row == Some(row)).1;
        if *fill != lit {
            *fill = lit;
        }
        for &child in row_children {
            if let (Ok((mark, mut node, mut visibility, mut color)), SlotContent::Player(row)) =
                (marks.get_mut(child), &content)
            {
                if matches!(mark, Mark::Unknown) {
                    let radius = crate::hud::chrome::mark_radius(row.mark.is_round());
                    if node.border_radius != radius {
                        node.border_radius = radius;
                    }
                }
                let (shown, tint) = match (mark, row.emblem) {
                    (Mark::Unknown, _) => (row.mark != RowMark::None, row.mark.fill()),
                    (Mark::Emblem, Some(e)) => {
                        (true, Some(super::party_member_list::emblem_color(e.nation)))
                    }
                    (Mark::Emblem, None) => (false, None),
                    (Mark::Comment, _) => (row.comment.is_some(), row.comment),
                };
                let want = if shown {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                if *visibility != want {
                    *visibility = want;
                }
                if let Some(tint) = tint {
                    color.0 = tint;
                }
            }
            for descendant in std::iter::once(child).chain(children_q.iter_descendants(child)) {
                let Ok((part, mut text, mut text_color)) = texts.get_mut(descendant) else {
                    continue;
                };
                let plain = if dimmed { theme::MUTED } else { theme::TEXT };
                let badge = matches!(part, Part::MarkGlyph | Part::EmblemRank);
                if !badge && text_color.0 != plain {
                    text_color.0 = plain;
                }
                let want = match (&content, part) {
                    (SlotContent::Title(total), Part::Count) => format!("[{total}]"),
                    (SlotContent::Title(_), Part::More) => MORE_MARK.to_string(),
                    (SlotContent::Player(row), Part::Details) => row.details.clone(),
                    (SlotContent::Player(row), Part::Name) => {
                        let color = if dimmed { plain } else { row.relation.color() };
                        if text_color.0 != color {
                            text_color.0 = color;
                        }
                        shorten_name(&row.name, NAME_WIDTH)
                    }
                    (SlotContent::Player(row), Part::MarkGlyph) => row.mark.glyph().to_string(),
                    (SlotContent::Player(row), Part::Language(slot)) => {
                        if row.languages & (1 << slot) != 0 {
                            LANGUAGE_LETTERS[*slot].to_string()
                        } else {
                            String::new()
                        }
                    }
                    (SlotContent::Player(row), Part::Zone) => row
                        .zone
                        .and_then(|zone| short_names.as_ref().and_then(|names| names.get(zone)))
                        .unwrap_or("")
                        .to_string(),
                    (SlotContent::Player(row), Part::EmblemRank) => {
                        row.emblem.map(|e| e.rank.to_string()).unwrap_or_default()
                    }
                    _ => continue,
                };
                if text.0 != want {
                    text.0 = want;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;

    fn hidden(name: &str, zone: u16) -> PlayerSearchRow {
        PlayerSearchRow {
            name: name.into(),
            zone: Some(zone),
            anonymous: true,
            ..Default::default()
        }
    }

    fn shown() -> PlayerSearchRow {
        PlayerSearchRow {
            name: "Surveyfivn".into(),
            zone: Some(248),
            jobs: Some((20, 3)),
            levels: Some((99, 49)),
            race: Some(1),
            nation: Some(0),
            nation_rank: Some(1),
            ..Default::default()
        }
    }

    /// The reference draws the header bold italic, and each row's name and party number italic.
    #[test]
    fn the_results_header_names_and_party_number_are_italic() {
        use crate::hud::typography::{CatalogueItalic, MenuLabelFace};
        use bevy::text::LetterSpacing;
        let mut app = App::new();
        app.add_systems(Startup, spawn_results_window);
        app.update();
        let world = app.world_mut();
        for (part, italic) in world.query::<(&Part, Has<CatalogueItalic>)>().iter(world) {
            let want = matches!(part, Part::Name | Part::EmblemRank);
            assert_eq!(italic, want);
        }
        let header = world
            .query_filtered::<(&Text, &LetterSpacing), With<MenuLabelFace>>()
            .iter(world)
            .map(|(text, spacing)| (text.0.clone(), *spacing))
            .collect::<Vec<_>>();
        assert_eq!(
            header,
            [(
                "Search Results".to_string(),
                LetterSpacing::Px(style::text_size::FORM_TRACKING_PX)
            )]
        );
    }

    /// The reference count stands just after the title, in the column where a result row's name
    /// starts, and `more` stays at the right end.
    #[test]
    fn the_result_count_stands_after_the_title_in_the_name_column() {
        use crate::hud::style::points_of;
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.run_system_once(spawn_results_window).unwrap();
        world.flush();
        let rows: Vec<(Entity, usize)> = world
            .query::<(Entity, &RowSlot)>()
            .iter(&world)
            .map(|(entity, slot)| (entity, slot.0))
            .collect();
        let row = |want: usize| rows.iter().find(|(_, slot)| *slot == want).unwrap().0;
        let px = |val: Val| points_of(val).unwrap_or(0.0);
        let column_start = |parent: Entity, want: fn(&Part) -> bool| {
            let gap = px(world.get::<Node>(parent).unwrap().column_gap);
            let mut start = 0.0;
            for cell in world.get::<Children>(parent).unwrap().to_vec() {
                let holds = std::iter::once(cell)
                    .chain(world.get::<Children>(cell).into_iter().flatten().copied())
                    .any(|entity| world.get::<Part>(entity).is_some_and(want));
                if holds {
                    return start;
                }
                let node = world.get::<Node>(cell).unwrap();
                start += px(node.width) + px(node.margin.left) + px(node.margin.right) + gap;
            }
            panic!("the row draws the part");
        };
        let count = column_start(row(0), |part| matches!(part, Part::Count));
        let name = column_start(row(1), |part| matches!(part, Part::Name));
        assert!((count - name).abs() < 0.01, "count {count}, name {name}");

        let title = world.get::<Children>(row(0)).unwrap()[0];
        assert_eq!(world.get::<Node>(title).unwrap().flex_grow, 0.0);
        let more = world.get::<Children>(row(0)).unwrap()[2];
        assert!(matches!(world.get::<Part>(more), Some(Part::More)));
        assert_eq!(world.get::<Node>(more).unwrap().margin.left, Val::Auto);
    }

    #[test]
    fn the_results_window_takes_the_menu_chrome() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_results_window);
        app.update();
        let chrome = app
            .world_mut()
            .query_filtered::<&super::super::chrome::PanelChrome, With<ResultsWindow>>()
            .single(app.world())
            .unwrap();
        assert!(chrome.is_menu_window());
    }

    /// A result row has the columns of a Member List row, whose name the reference starts
    /// 133 px right of the opening bracket.
    #[test]
    fn a_result_row_places_the_name_as_the_reference_does() {
        use crate::hud::style::{points_of, text_size};
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.run_system_once(spawn_results_window).unwrap();
        world.flush();
        let row = world
            .query::<(Entity, &RowSlot)>()
            .iter(&world)
            .find_map(|(entity, slot)| (slot.0 == 1).then_some(entity))
            .unwrap();
        let children: Vec<Entity> = world.get::<Children>(row).unwrap().to_vec();
        let part_of = |cell: Entity| {
            world
                .get::<Children>(cell)
                .and_then(|texts| texts.iter().find_map(|t| world.get::<Part>(t)))
        };
        let at = |want: fn(&Part) -> bool| {
            children
                .iter()
                .position(|cell| part_of(*cell).is_some_and(want))
                .unwrap()
        };
        let details = at(|part| matches!(part, Part::Details));
        let name = at(|part| matches!(part, Part::Name));

        let px = |val: Val| points_of(val).unwrap_or(0.0);
        let gap = px(world.get::<Node>(row).unwrap().column_gap);
        let offset: f32 = children[details..name]
            .iter()
            .map(|cell| {
                let node = world.get::<Node>(*cell).unwrap();
                px(node.width) + px(node.margin.left) + px(node.margin.right) + gap
            })
            .sum();
        let ratio = offset / 133.0;
        assert!((0.9..=1.1).contains(&ratio), "name column: {ratio}");

        for cell in [children[details], children[name]] {
            let text = world.get::<Children>(cell).unwrap()[0];
            assert_eq!(
                world.get::<TextFont>(text).unwrap().font_size,
                bevy::text::FontSize::from(text_size::TITLE)
            );
        }
    }

    fn answer(rows: Vec<PlayerSearchRow>, total: u16) -> PlayerSearchView {
        PlayerSearchView {
            state: PlayerSearchState::Rows,
            revision: 1,
            total,
            rows,
            ..Default::default()
        }
    }

    /// '/sea all' in South Gustaberg: '[SCH99/WHM49]Hum' with its rank
    /// badge and the zone of the remote players; empty brackets and the
    /// hidden mark for anonymous ones, with no zone in the viewer's zone.
    #[test]
    fn rows_show_details_badge_and_remote_zones_as_observed() {
        let view = answer(vec![shown(), hidden("Surveynat", 107)], 4);
        let results = project(&view, Some(107), &PartyNames::default()).expect("rows");
        assert_eq!(results.total, 4);
        let first = &results.rows[0];
        assert_eq!(first.details, "[SCH99/WHM49]Hum");
        assert_eq!(first.emblem, Some(Emblem { nation: 0, rank: 1 }));
        assert_eq!(first.mark, RowMark::None);
        assert_eq!(first.zone, Some(248));
        let second = &results.rows[1];
        assert_eq!(second.details, "[      /      ]");
        assert_eq!(second.mark, RowMark::Hidden);
        assert_eq!(second.emblem, None);
        assert_eq!(second.zone, None);
    }

    #[test]
    fn unity_member_rows_name_the_viewers_zone() {
        let view = answer(vec![hidden("Surveynat", 107)], 1);
        let zone = |unity| {
            let focus = SearchResultsFocus {
                unity,
                ..Default::default()
            };
            project(
                &view,
                unnamed_zone(focus, Some(107)),
                &PartyNames::default(),
            )
            .expect("rows")
            .rows[0]
                .zone
        };
        assert_eq!(zone(true), Some(107));
        assert_eq!(zone(false), None);
    }

    /// A Monstrosity job slot is blank and the row has no race tag.
    #[test]
    fn a_monstrosity_job_is_blank_and_omits_the_race() {
        let main = PlayerSearchRow {
            jobs: Some((23, 23)),
            levels: Some((99, 99)),
            ..shown()
        };
        let sub = PlayerSearchRow {
            jobs: Some((13, 23)),
            levels: Some((99, 1)),
            ..shown()
        };
        let rows = project(&answer(vec![main, sub], 2), None, &PartyNames::default())
            .expect("rows")
            .rows;
        assert_eq!(rows[0].details, "[     /     ]");
        assert_eq!(rows[1].details, "[NIN99/     ]");
    }

    /// '/sea all' in Southern San d'Oria: a support level of 6 reads
    /// 'BLM06', and a player without a support job keeps the brackets with
    /// that side blank ('[WHM99/     ]Hum').
    #[test]
    fn levels_take_two_digits_and_an_unset_job_is_blank() {
        let padded = PlayerSearchRow {
            jobs: Some((3, 4)),
            levels: Some((99, 6)),
            ..shown()
        };
        let no_support = PlayerSearchRow {
            jobs: Some((3, 0)),
            levels: Some((99, 0)),
            ..shown()
        };
        let view = answer(vec![padded, no_support], 2);
        let rows = project(&view, None, &PartyNames::default())
            .expect("rows")
            .rows;
        assert_eq!(rows[0].details, "[WHM99/BLM06]Hum");
        assert_eq!(rows[1].details, "[WHM99/     ]Hum");
    }

    #[test]
    fn a_party_colours_the_own_and_member_names() {
        let member = |id, name: &str, party_no| kuluu_snapshot::PartyMember {
            id,
            name: Some(name.into()),
            party_no,
            act_index: 0,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            is_level_sync: false,
            in_mog_house: false,
        };
        let mut snapshot = SceneSnapshot {
            self_char_id: Some(7),
            ..Default::default()
        };
        let relation = |snapshot: &SceneSnapshot, name: &str| {
            project_row(&hidden(name, 1), None, &PartyNames::of(snapshot)).relation
        };
        snapshot.party = vec![member(7, "Surveyref", 0)];
        assert_eq!(relation(&snapshot, "Surveyref"), NameRelation::Other);
        snapshot.party.push(member(8, "Surveynat", 0));
        snapshot.party.push(member(9, "Surveytwo", 1));
        assert_eq!(relation(&snapshot, "Surveyref"), NameRelation::Own);
        assert_eq!(relation(&snapshot, "Surveynat"), NameRelation::Party);
        assert_eq!(relation(&snapshot, "Surveytwo"), NameRelation::Other);
    }

    #[test]
    fn only_a_seeking_auto_party_or_mentor_player_prints_languages() {
        let mut row = shown();
        row.languages = 0b0110;
        let read = |row: &PlayerSearchRow| {
            let view = project_row(row, None, &PartyNames::default());
            (view.mark, view.languages)
        };
        assert_eq!(read(&row), (RowMark::None, 0));
        row.away = true;
        assert_eq!(read(&row), (RowMark::Away, 0));
        row.auto_party = true;
        assert_eq!(
            read(&row),
            (RowMark::Away, 0b0110),
            "away outranks auto party"
        );
        row.away = false;
        assert_eq!(read(&row), (RowMark::AutoParty, 0b0110));
        row.seeking = true;
        assert_eq!(read(&row), (RowMark::Seeking, 0b0110));
        row.anonymous = true;
        assert_eq!(read(&row), (RowMark::Hidden, 0b0110));

        let mut row = hidden("Surveythrn", 230);
        row.languages = 0b0010;
        assert_eq!(read(&row), (RowMark::Hidden, 0));
        row.mentor = true;
        assert_eq!(read(&row), (RowMark::Hidden, 0b0010));
    }

    #[test]
    fn the_area_list_help_follows_its_cursor_row() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        let help = |stack: &MenuStack| area_help(&InputMode::Menu(stack.clone()), None, None);
        for (cursor, want) in [
            (0, AREA_HELP),
            (1, "Search current region."),
            (2, "Search all areas."),
            (3, AREA_HELP),
        ] {
            stack.search_area = Some(ListFocus { cursor, top: 0 });
            assert_eq!(help(&stack), want, "row {cursor}");
        }
        stack.search_area = Some(ListFocus { cursor: 3, top: 0 });
        stack.search_zones = Some(ZoneListFocus {
            region: 0,
            list: ListFocus { cursor: 2, top: 0 },
        });
        assert_eq!(help(&stack), AREA_HELP);
    }

    #[test]
    fn the_help_line_is_blank_on_a_player_row() {
        let mut stack = MenuStack::direct(MenuKind::Search);
        stack.search_results = Some(SearchResultsFocus {
            cursor: 0,
            direct: true,
            ..Default::default()
        });
        assert_eq!(
            results_help(&InputMode::Menu(stack.clone()), false),
            RESULTS_HELP
        );
        stack.search_results = Some(SearchResultsFocus {
            cursor: 2,
            direct: true,
            ..Default::default()
        });
        assert_eq!(results_help(&InputMode::Menu(stack), false), "");
    }

    #[test]
    fn nothing_draws_before_rows_arrive_and_rows_are_capped() {
        for state in [
            PlayerSearchState::Idle,
            PlayerSearchState::Pending,
            PlayerSearchState::Unavailable,
        ] {
            let view = PlayerSearchView {
                state,
                ..answer(vec![shown()], 1)
            };
            assert_eq!(project(&view, None, &PartyNames::default()), None);
        }
        let many = answer(vec![hidden("A", 1); MAX_ROWS + 3], 17);
        assert_eq!(
            project(&many, None, &PartyNames::default())
                .unwrap()
                .rows
                .len(),
            MAX_ROWS
        );
    }

    fn snapshot_with(zones: &[u16]) -> SceneSnapshot {
        let mut bits = vec![0u8; 38];
        for zone in zones {
            bits[usize::from(*zone) / 8] |= 1 << (zone % 8);
        }
        SceneSnapshot {
            zone_id: Some(107),
            zones_visited: bits,
            ..Default::default()
        }
    }

    #[test]
    fn the_area_rows_follow_the_reference_order() {
        let labels: Vec<_> = SearchArea::ROWS
            .iter()
            .map(|a| (a.label(), a.tag()))
            .collect();
        assert_eq!(
            labels,
            [
                ("Current Area", "(Area)"),
                ("Current Region", "(Region)"),
                ("All Areas", "(World)")
            ]
        );
        let snapshot = SceneSnapshot::default();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        assert!(area_list(
            &InputMode::Menu(stack.clone()),
            None,
            &snapshot,
            AreaListView::Regions
        )
        .is_none());
        stack.search_area = Some(ListFocus { cursor: 1, top: 0 });
        let list = area_list(
            &InputMode::Menu(stack),
            None,
            &snapshot,
            AreaListView::Regions,
        )
        .expect("open");
        assert_eq!(list.cursor, Some(1));
        assert_eq!(list.rows[1].note.as_deref(), Some("(Region)"));
    }

    #[test]
    fn the_cursor_scrolls_the_five_row_list_only_at_its_edges() {
        let mut focus = ListFocus::default();
        let tops: Vec<_> = (0..8)
            .map(|_| {
                focus = focus.step(true, 7);
                (focus.cursor, focus.top)
            })
            .collect();
        assert_eq!(
            tops,
            [
                (1, 0),
                (2, 0),
                (3, 0),
                (4, 0),
                (5, 1),
                (6, 2),
                (6, 2),
                (6, 2)
            ],
            "stops on the last row"
        );
        let up = focus.step(false, 7);
        assert_eq!(
            (up.cursor, up.top),
            (5, 2),
            "the list stays until the top row"
        );
        let mut focus = ListFocus { cursor: 2, top: 2 };
        focus = focus.step(false, 7);
        assert_eq!((focus.cursor, focus.top), (1, 1));
        assert_eq!(ListFocus::default().step(false, 7), ListFocus::default());
        assert_eq!(ListFocus::default().step(true, 0), ListFocus::default());
    }

    /// A one-region table over the reference's San d'Oria zones.
    fn table() -> SearchAreas {
        let rows: Vec<Vec<u16>> = (0..ffxi_dat::search_regions::REGION_COUNT)
            .map(|row| match row {
                0 => vec![230, 231, 232, 233],
                // Table row 9 is Sarutabaruta, the list's twelfth region.
                9 => vec![106, 107],
                _ => vec![300 + row as u16],
            })
            .collect();
        SearchAreas::from_rows(rows, |zone| {
            Some(ffxi_dat::search_regions::ZoneLabel {
                name: format!("Zone {zone}"),
                short: format!("Z{zone}"),
            })
        })
    }

    #[test]
    fn regions_follow_the_scope_rows_with_their_visited_counts() {
        let table = table();
        let snapshot = snapshot_with(&[230, 232, 107]);
        let rows = area_rows(Some(&table), &snapshot, AreaListView::Regions);
        assert_eq!(
            rows,
            [
                AreaRow::Scope(SearchArea::CurrentArea),
                AreaRow::Scope(SearchArea::CurrentRegion),
                AreaRow::Scope(SearchArea::AllAreas),
                AreaRow::Region {
                    region: 0,
                    count: 2
                },
                AreaRow::Region {
                    region: 11,
                    count: 1
                },
            ]
        );
        assert_eq!(zone_rows(&table, 0, &snapshot), [230, 232]);
        assert_eq!(
            area_rows(None, &snapshot, AreaListView::Regions).len(),
            3,
            "no install, no regions"
        );
    }

    #[test]
    fn the_monstrosity_list_adds_each_visited_zone_with_a_cap_to_the_scope_rows() {
        let passage = |zone, belligerency_cap| PassageZone {
            zone,
            size: 2,
            level: 1,
            belligerency_cap,
        };
        let zones = [passage(230, 30), passage(231, 0), passage(232, 40)];
        let rows = monstrosity_rows(Some(&table()), &zones, &snapshot_with(&[230, 231, 107]));
        assert_eq!(
            rows,
            [
                AreaRow::Scope(SearchArea::CurrentArea),
                AreaRow::Scope(SearchArea::CurrentRegion),
                AreaRow::Scope(SearchArea::AllAreas),
                AreaRow::Zone(230),
            ]
        );
        assert_eq!(cap_note(9), "~Lv 9");
        assert_eq!(
            monstrosity_rows(None, &zones, &snapshot_with(&[230])).len(),
            3,
            "no install, no zones"
        );
    }

    #[test]
    fn current_region_is_listed_only_for_a_region_of_more_than_one_zone() {
        let table = table();
        let full = SearchArea::ROWS.to_vec();
        let short = [SearchArea::CurrentArea, SearchArea::AllAreas];
        assert_eq!(scope_rows(Some(&table), Some(233)), full, "nothing visited");
        assert_eq!(scope_rows(Some(&table), Some(301)), short, "one zone");
        assert_eq!(scope_rows(Some(&table), Some(999)), short, "no region");
        assert_eq!(scope_rows(Some(&table), None), short);
        assert_eq!(scope_rows(None, Some(301)), full);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        stack.search_area = Some(ListFocus { cursor: 1, top: 0 });
        let mode = InputMode::Menu(stack);
        assert_eq!(area_help(&mode, Some(&table), Some(301)), ALL_AREAS_HELP);
        assert_eq!(
            area_help(&mode, Some(&table), Some(107)),
            CURRENT_REGION_HELP
        );
    }

    #[test]
    fn an_event_zone_window_lists_regions_or_zones_and_belligerency_only_zones() {
        let table = table();
        let mut offered = AreaPickList {
            zones: [(230, 3), (232, 5), (233, 8), (107, 1)]
                .map(|(zone, level)| kuluu_snapshot::AreaPickZone { zone, level })
                .to_vec(),
            belligerency: false,
        };
        let visited = |zone: u16| zone != 233;
        let rows = |offered: &AreaPickList, view, opened| {
            event_area_rows(Some(&table), offered, view, opened, visited)
        };
        let regions = [
            AreaRow::Region {
                region: 0,
                count: 2,
            },
            AreaRow::Region {
                region: 11,
                count: 1,
            },
        ];
        let zones = [AreaRow::Zone(230), AreaRow::Zone(232), AreaRow::Zone(107)];
        assert_eq!(rows(&offered, AreaListView::Regions, None), regions);
        assert_eq!(rows(&offered, AreaListView::Zones, None), zones);
        assert_eq!(
            rows(&offered, AreaListView::Regions, Some(0)),
            zones[..2],
            "one region's zones"
        );
        offered.belligerency = true;
        assert_eq!(rows(&offered, AreaListView::Regions, None), zones);
    }

    #[test]
    fn the_flat_area_list_holds_the_zones_of_every_region_and_no_region_row() {
        let table = table();
        let snapshot = snapshot_with(&[230, 232, 107]);
        let rows = area_rows(Some(&table), &snapshot, AreaListView::Zones);
        assert_eq!(
            rows[SearchArea::ROWS.len()..],
            [AreaRow::Zone(230), AreaRow::Zone(232), AreaRow::Zone(107)]
        );
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        stack.search_area = Some(ListFocus { cursor: 5, top: 1 });
        let mode = InputMode::Menu(stack);
        let list = area_list(&mode, Some(&table), &snapshot, AreaListView::Zones).unwrap();
        let last = list.rows.last().unwrap();
        assert_eq!(
            (last.label.as_str(), last.note.as_deref()),
            ("Zone 107", Some("(Z107)"))
        );
        assert_eq!(
            pointed_list(&mode, Some(&table), &snapshot, AreaListView::Zones),
            Some((1, 6))
        );
    }

    #[test]
    fn an_open_zone_list_draws_names_with_short_names_in_parentheses() {
        let table = table();
        let snapshot = snapshot_with(&[230, 232, 107]);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        stack.search_area = Some(ListFocus { cursor: 3, top: 0 });
        let mode = InputMode::Menu(stack.clone());
        let regions = area_list(&mode, Some(&table), &snapshot, AreaListView::Regions).unwrap();
        assert_eq!(regions.rows.len(), AREA_VISIBLE_ROWS);
        assert_eq!(regions.rows[3].label, "San d'Oria");
        assert_eq!(regions.rows[3].note.as_deref(), Some("[2]"));
        stack.search_zones = Some(ZoneListFocus {
            region: 0,
            list: ListFocus { cursor: 1, top: 0 },
        });
        let zones = area_list(
            &InputMode::Menu(stack),
            Some(&table),
            &snapshot,
            AreaListView::Regions,
        )
        .unwrap();
        let rows: Vec<_> = zones
            .rows
            .iter()
            .map(|row| (row.label.as_str(), row.note.as_deref().unwrap()))
            .collect();
        assert_eq!(rows, [("Zone 230", "(Z230)"), ("Zone 232", "(Z232)")]);
        assert_eq!(zones.cursor, Some(1));
    }

    #[test]
    fn a_direct_window_hides_the_search_rows() {
        let mut stack = MenuStack::direct(MenuKind::Search);
        assert!(!hides_search_rows(&stack));
        stack.search_results = Some(SearchResultsFocus {
            cursor: 0,
            direct: true,
            ..Default::default()
        });
        assert!(hides_search_rows(&stack));
        let mut menu = MenuStack::root();
        menu.push(MenuKind::Search);
        menu.search_results = Some(SearchResultsFocus::default());
        assert!(!hides_search_rows(&menu));
        assert!(results_open(&InputMode::Menu(menu.clone())));
        // Leaving the Search level closes the window and the list.
        menu.search_area = Some(ListFocus::default());
        menu.search_zones = Some(ZoneListFocus::default());
        menu.pop();
        assert_eq!(
            (menu.search_area, menu.search_zones, menu.search_results),
            (None, None, None)
        );
    }

    #[test]
    fn the_criteria_menu_takes_the_party_rows_place() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(Default::default()));
        stack.search_results = Some(SearchResultsFocus {
            over_party: true,
            seekers: true,
            ..Default::default()
        });
        assert!(!hides_search_rows(&stack));
        stack.search_refine = Some(0);
        assert!(hides_search_rows(&stack));
    }

    #[test]
    fn the_window_draws_title_and_rows_while_open() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_results_window)
            .init_resource::<ResultsList>()
            .add_systems(Update, update_results_window);
        let mut scene = SceneState::default();
        scene.snapshot.zone_id = Some(107);
        scene.snapshot.player_search =
            answer(vec![hidden("Surveynat", 107), hidden("Surveyref", 107)], 2);
        app.insert_resource(scene);
        let mut stack = MenuStack::direct(MenuKind::Search);
        stack.search_results = Some(SearchResultsFocus {
            cursor: 0,
            direct: true,
            ..Default::default()
        });
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        app.update();

        let world = app.world_mut();
        let mut shown: Vec<usize> = world
            .query::<(&RowSlot, &Node)>()
            .iter(world)
            .filter(|(_, node)| node.display == Display::Flex)
            .map(|(slot, _)| slot.0)
            .collect();
        shown.sort();
        assert_eq!(shown, [0, 1, 2]);
        let texts: Vec<(Part, String)> = world
            .query::<(&Part, &Text)>()
            .iter(world)
            .filter(|(_, text)| !text.0.is_empty())
            .map(|(part, text)| (*part, text.0.clone()))
            .collect();
        assert!(texts.contains(&(Part::Count, "[2]".into())));
        assert!(texts.contains(&(Part::Name, "Surveyref".into())));

        *world.resource_mut::<InputMode>() = InputMode::World;
        app.update();
        let world = app.world_mut();
        let window = world
            .query::<(&ResultsWindow, &Node)>()
            .single(world)
            .unwrap();
        assert_eq!(window.1.display, Display::None);
    }

    #[test]
    fn a_result_name_is_cut_by_its_drawn_width() {
        let repeat =
            |first: char, rest: &str, count: usize| format!("{first}{}", rest.repeat(count - 1));
        for whole in [
            "Surveyfoun".to_string(),
            "Surveyfour".to_string(),
            "Surveysixn".to_string(),
            "Surveysixr".to_string(),
            "Shadenative".to_string(),
            "Shadecheck".to_string(),
            repeat('I', "i", 10),
            repeat('I', "i", 15),
            repeat('W', "w", 8),
        ] {
            assert_eq!(shorten_name(&whole, NAME_WIDTH), whole);
        }
        for (name, cut) in [
            ("Surveyfounx".to_string(), "Surveyfou\u{2026}"),
            ("Surveyfounxy".to_string(), "Surveyfou\u{2026}"),
            (repeat('W', "w", 10), "Wwwwwwww\u{2026}"),
        ] {
            assert_eq!(shorten_name(&name, NAME_WIDTH), cut);
        }
    }

    #[test]
    fn the_window_shortens_only_a_name_too_wide_for_its_column() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_results_window)
            .init_resource::<ResultsList>()
            .add_systems(Update, update_results_window);
        let mut scene = SceneState::default();
        scene.snapshot.player_search = answer(
            vec![hidden("Surveyfounx", 107), hidden("Surveysixn", 107)],
            2,
        );
        app.insert_resource(scene);
        let mut stack = MenuStack::direct(MenuKind::Search);
        stack.search_results = Some(SearchResultsFocus {
            direct: true,
            ..Default::default()
        });
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        app.update();

        let world = app.world_mut();
        let names: Vec<String> = world
            .query::<(&Part, &Text)>()
            .iter(world)
            .filter(|(part, text)| **part == Part::Name && !text.0.is_empty())
            .map(|(_, text)| text.0.clone())
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(
            names.contains(&"Surveyfou\u{2026}".to_string()),
            "{names:?}"
        );
        assert!(names.contains(&"Surveysixn".to_string()), "{names:?}");
    }

    #[test]
    fn a_waiting_window_is_an_empty_frame_until_its_answer() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_results_window)
            .init_resource::<ResultsList>()
            .add_systems(Update, update_results_window);
        let mut scene = SceneState::default();
        // The rows of an older query must not show under the new one.
        scene.snapshot.player_search = answer(vec![hidden("Surveyref", 107)], 1);
        app.insert_resource(scene);
        let mut stack = MenuStack::direct(MenuKind::Search);
        stack.search_results = Some(SearchResultsFocus {
            direct: true,
            awaiting: Some(2),
            ..Default::default()
        });
        app.insert_resource(InputMode::Menu(stack.clone()));
        app.update();
        app.update();

        let shown = |app: &mut App| {
            let world = app.world_mut();
            let window = world
                .query::<(&ResultsWindow, &Node)>()
                .single(world)
                .unwrap()
                .1
                .display;
            let rows = world
                .query::<(&RowSlot, &Node)>()
                .iter(world)
                .filter(|(_, node)| node.display == Display::Flex)
                .count();
            (window, rows)
        };
        assert_eq!(shown(&mut app), (Display::Flex, 0));
        let mode = app.world().resource::<InputMode>();
        assert!(results_pending(mode));
        assert_eq!(results_help(mode, false), "");

        stack.search_results = Some(SearchResultsFocus {
            direct: true,
            ..Default::default()
        });
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        assert_eq!(shown(&mut app), (Display::Flex, 2));
        let mode = app.world().resource::<InputMode>();
        assert!(!results_pending(mode));
        assert_eq!(results_help(mode, false), RESULTS_HELP);
    }

    /// docs/search-result-row-marks-20261222.json records the seeking, auto party and away marks
    /// as round.
    #[test]
    fn the_flag_marks_are_round_and_the_hidden_mark_keeps_the_badge() {
        use crate::hud::chrome::mark_radius;

        let row = |set: fn(&mut PlayerSearchRow)| {
            let mut row = hidden("Fixture", 107);
            row.anonymous = false;
            set(&mut row);
            row
        };
        let rows = vec![
            row(|r| r.seeking = true),
            row(|r| r.auto_party = true),
            row(|r| r.away = true),
            row(|r| r.anonymous = true),
        ];
        let count = rows.len();
        let mut app = App::new();
        app.add_systems(Startup, spawn_results_window)
            .init_resource::<ResultsList>()
            .add_systems(Update, update_results_window);
        let mut scene = SceneState::default();
        scene.snapshot.player_search = answer(rows, count as u16);
        let mut stack = MenuStack::direct(MenuKind::Search);
        stack.search_results = Some(SearchResultsFocus {
            direct: true,
            ..Default::default()
        });
        app.insert_resource(scene)
            .insert_resource(InputMode::Menu(stack));
        app.update();

        let world = app.world_mut();
        let mut round: Vec<(usize, bool)> = world
            .query::<(&Mark, &Node, &ChildOf)>()
            .iter(world)
            .filter(|(mark, ..)| matches!(mark, Mark::Unknown))
            .filter_map(|(_, node, parent)| {
                let slot = world.get::<RowSlot>(parent.parent())?.0;
                (1..=count)
                    .contains(&slot)
                    .then(|| (slot, node.border_radius == mark_radius(true)))
            })
            .collect();
        round.sort();
        assert_eq!(round, [(1, true), (2, true), (3, true), (4, false)]);
    }

    #[test]
    fn the_compass_and_clock_yield_to_the_results_window() {
        use super::super::item_screen::{yield_compass_and_clock, CompassClockCluster};

        let mut app = App::new();
        app.init_resource::<ResultsList>()
            .add_systems(Startup, spawn_results_window)
            .add_systems(
                Update,
                (update_results_window, yield_compass_and_clock).chain(),
            );
        let mut scene = SceneState::default();
        scene.snapshot.player_search = answer(vec![hidden("Surveyref", 107)], 1);
        app.insert_resource(scene).insert_resource(InputMode::World);
        let cluster = app
            .world_mut()
            .spawn((CompassClockCluster, Node::default()))
            .id();
        let display = |app: &App| app.world().get::<Node>(cluster).unwrap().display;
        app.update();
        assert_eq!(display(&app), Display::Flex);

        let mut stack = MenuStack::direct(MenuKind::Search);
        stack.search_results = Some(SearchResultsFocus {
            direct: true,
            ..Default::default()
        });
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        assert_eq!(display(&app), Display::None);

        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(display(&app), Display::Flex);
    }

    #[test]
    fn a_pointed_area_row_takes_the_cursor_and_a_press_reports_it() {
        use crate::hud::list_hover::test_pointer::move_mouse;
        use bevy::camera::NormalizedRenderTarget;
        use bevy::picking::backend::HitData;
        use bevy::picking::events::Pointer;
        use bevy::picking::pointer::{Location, PointerButton, PointerId, PointerInput};

        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        // Scrolled by one: slot 1 draws row 2, All Areas.
        stack.search_area = Some(ListFocus { cursor: 1, top: 1 });
        let mut app = App::new();
        app.add_message::<PointerInput>()
            .add_message::<PointerRelease>()
            .add_message::<AreaRowPressed>()
            .insert_resource(InputMode::Menu(stack))
            .init_resource::<SceneState>()
            .insert_resource(SearchAreaTable::default())
            .add_systems(Startup, spawn_area_list)
            .add_systems(Update, (area_list_hover, area_list_press));
        app.update();
        let world = app.world_mut();
        let row = world
            .query::<(Entity, &AreaListSlot)>()
            .iter(world)
            .find_map(|(row, slot)| (slot.0 == 1).then_some(row))
            .unwrap();
        app.world_mut().entity_mut(row).insert(Hovered(true));
        move_mouse(&mut app);
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu");
        };
        assert_eq!(stack.search_area, Some(ListFocus { cursor: 2, top: 1 }));
        app.world_mut().write_message(PointerRelease {
            entity: row,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: NormalizedRenderTarget::None {
                        width: 1280,
                        height: 720,
                    },
                    position: Vec2::ZERO,
                },
            ),
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
        });
        app.update();
        let pressed: Vec<AreaRowPressed> = app
            .world_mut()
            .resource_mut::<Messages<AreaRowPressed>>()
            .drain()
            .collect();
        assert_eq!(pressed, [AreaRowPressed { index: 2 }]);
    }

    #[test]
    fn the_list_stays_clear_of_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            let mut scene = SceneState::default();
            scene.snapshot.player_search = PlayerSearchView {
                state: PlayerSearchState::Rows,
                total: MAX_ROWS as u16,
                rows: (0..MAX_ROWS).map(|_| shown()).collect(),
                ..Default::default()
            };
            laid.insert_resource(scene)
                .add_systems(Startup, spawn_results_window)
                .init_resource::<ResultsList>()
                .add_systems(Update, update_results_window);
            for cursor in [1, MAX_ROWS, 1] {
                let mut stack = MenuStack::root();
                stack.push(MenuKind::Search);
                stack.search_results = Some(SearchResultsFocus {
                    cursor,
                    ..Default::default()
                });
                laid.insert_resource(InputMode::Menu(stack));
                settle(&mut laid);
                let case = format!("{window} x{scale} cursor {cursor}");
                let frame = rects::<With<ResultsWindow>>(&mut laid)[0];
                let rows = rects::<With<RowSlot>>(&mut laid);
                assert_rows_clear(&mut laid, frame, &rows, ROW_HEIGHT.pt() * scale, &case);
                let visible = laid
                    .world_mut()
                    .query::<&RowBudget>()
                    .single(laid.world())
                    .unwrap()
                    .visible();
                assert_eq!(rows.len(), visible + 1, "{case}");
                if scale == 1.0 {
                    assert_eq!(visible, MAX_ROWS, "{case}");
                }
            }
        }
    }
}
