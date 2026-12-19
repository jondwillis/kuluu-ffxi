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
//! The area list carries three scope rows and then one row per region the
//! character has visited a zone of, with that count. Enter on a region row
//! opens its zone list in place of the area list. The five-row list scrolls
//! with its cursor. The regions and zone names are read from the install
//! ([`SearchAreaTable`]); the visited zones come from the zone-in packet.
//!
//! The menu stack carries `search_area` while the area list is open,
//! `search_zones` while a region's zone list is open over it, and
//! `search_results` while the window is open. The player search owner sets
//! and clears them; this module only draws.

use bevy::prelude::*;
use ffxi_dat::search_regions::SearchAreas;
use kuluu_snapshot::{PlayerSearchRow, PlayerSearchState, PlayerSearchView, SceneSnapshot};

use super::layout::{HudPlace, HudRegion};
use super::menu_list::{
    self, MenuList, MenuListRow, MenuListSet, FRAME_PADDING, ROW_END, ROW_HEIGHT,
};
use super::style::{self, space, theme, Length};
use crate::input_mode::{InputMode, MenuKind};
use crate::snapshot::SceneState;

/// The help line while the area list is open.
pub const AREA_HELP: &str = "Select area to search.";
/// The help line while the results window is open.
pub const RESULTS_HELP: &str = "Add condition to search.";
/// One side of a shown row's details when that job is unset, as the
/// reference draws a player without a support job: the brackets stay and
/// the side is blank, as wide as a code and level such as "BLM49".
const BLANK_JOB: &str = "     ";
/// Player rows the window draws under its title row. The reference frame is
/// this tall; how it pages a longer answer through `more…` is unobserved.
pub const MAX_ROWS: usize = 14;
const WINDOW_WIDTH_PANELS: f32 = 3.25;
const DETAIL_WIDTH: Length = Length::points(116.0);
const NAME_WIDTH: Length = Length::points(96.0);
const MARK_SIZE: Length = Length::points(14.0);
const LABEL_SIZE: Length = Length::points(12.0);
const HIDDEN_DETAILS: &str = "[      /      ]";
const MORE_MARK: &str = "\u{25B6}more\u{2026}";

/// The open results window. Row 0 is the title row; player rows follow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SearchResultsFocus {
    pub cursor: usize,
    /// Opened by a command with no Search rows behind it, so the Search rows
    /// stay hidden and Escape returns to the world.
    pub direct: bool,
}

/// The scope rows that open the Search > Area list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchArea {
    CurrentArea,
    CurrentRegion,
    AllAreas,
}

impl SearchArea {
    /// The scope rows in the reference's order. The region rows follow.
    pub const ROWS: [Self; 3] = [Self::CurrentArea, Self::CurrentRegion, Self::AllAreas];

    pub fn label(self) -> &'static str {
        match self {
            Self::CurrentArea => "Current Area",
            Self::CurrentRegion => "Current Region",
            Self::AllAreas => "All Areas",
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

/// Rows the Search > Area list and a region's zone list draw at once.
pub const AREA_VISIBLE_ROWS: usize = 5;

/// The cursor of a list that scrolls, and the first row it draws. The cursor
/// stops at the first and last rows. It scrolls the list only when it leaves
/// the drawn rows, so the cursor row stays at the bottom after a scroll down.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ListFocus {
    pub cursor: usize,
    pub top: usize,
}

impl ListFocus {
    /// The focus after one Down or Up press in a list of `len` rows.
    pub fn step(self, down: bool, len: usize) -> Self {
        let last = len.saturating_sub(1);
        let cursor = if down {
            (self.cursor + 1).min(last)
        } else {
            self.cursor.saturating_sub(1)
        };
        let top = if cursor < self.top {
            cursor
        } else if cursor >= self.top + AREA_VISIBLE_ROWS {
            cursor + 1 - AREA_VISIBLE_ROWS
        } else {
            self.top
        };
        Self { cursor, top }
    }
}

/// A region's zone list, open over the area list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ZoneListFocus {
    /// The region's index in [`SearchAreas::regions`].
    pub region: usize,
    pub list: ListFocus,
}

/// The loaded Search area tables, or `None` without an install. Without
/// them the area list holds only its scope rows.
#[derive(Resource, Default)]
pub struct SearchAreaTable(pub Option<SearchAreas>);

/// A row of the Search > Area list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaRow {
    Scope(SearchArea),
    /// A region with `count` zones the character has visited.
    Region {
        region: usize,
        count: usize,
    },
}

/// The rows of the area list: the scope rows, then every region with a
/// visited zone in the reference's order.
pub fn area_rows(table: Option<&SearchAreas>, snapshot: &SceneSnapshot) -> Vec<AreaRow> {
    let mut rows: Vec<AreaRow> = SearchArea::ROWS
        .iter()
        .copied()
        .map(AreaRow::Scope)
        .collect();
    if let Some(table) = table {
        rows.extend(
            table
                .listed_regions(|zone| snapshot.zone_visited(zone))
                .into_iter()
                .map(|(region, count)| AreaRow::Region { region, count }),
        );
    }
    rows
}

/// The zones of `region`'s zone list: the visited ones, in table order.
pub fn zone_rows(table: &SearchAreas, region: usize, snapshot: &SceneSnapshot) -> Vec<u16> {
    table.listed_zones(region, |zone| snapshot.zone_visited(zone))
}

fn search_stack(mode: &InputMode) -> Option<&crate::input_mode::MenuStack> {
    match mode {
        InputMode::Menu(stack) if stack.current().is_some_and(|l| l.kind == MenuKind::Search) => {
            Some(stack)
        }
        _ => None,
    }
}

/// True while the Search level is on top with its area list open.
pub fn area_list_open(mode: &InputMode) -> bool {
    search_stack(mode).is_some_and(|stack| stack.search_area.is_some())
}

/// True while the Search level is on top with its results window open.
pub fn results_open(mode: &InputMode) -> bool {
    search_stack(mode).is_some_and(|stack| stack.search_results.is_some())
}

/// The help line while the results window is open: the title row's line,
/// and none while the cursor is on a player row, as the reference shows.
pub fn results_help(mode: &InputMode) -> &'static str {
    match search_stack(mode).and_then(|stack| stack.search_results) {
        Some(focus) if focus.cursor > 0 => "",
        _ => RESULTS_HELP,
    }
}

/// True when the results window stands without the Search rows.
pub fn hides_search_rows(stack: &crate::input_mode::MenuStack) -> bool {
    stack.current().is_some_and(|l| l.kind == MenuKind::Search)
        && (stack.search_results.is_some_and(|focus| focus.direct)
            || stack.search_comment.is_some()
            || stack.search_criteria.is_some()
            || stack.search_refine.is_some())
}

/// The nation rank badge of a shown row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Emblem {
    pub nation: u8,
    pub rank: u8,
}

/// What one player row draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowView {
    /// The `?` mark of a player who hides their details.
    pub unknown_mark: bool,
    pub details: String,
    pub emblem: Option<Emblem>,
    pub name: String,
    /// The player's zone when it differs from the viewer's own.
    pub zone: Option<u16>,
}

/// What the window draws for one answer.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// The window's content, or `None` until rows arrive.
pub fn project(view: &PlayerSearchView, own_zone: Option<u16>) -> Option<ResultsView> {
    (view.state == PlayerSearchState::Rows).then(|| ResultsView {
        total: view.total,
        rows: view
            .rows
            .iter()
            .take(row_count(view))
            .map(|row| project_row(row, own_zone))
            .collect(),
    })
}

/// One job of a shown row: its code and a two-digit level ("BLM06"), or
/// blank for an unset job. The reference padded a support level of 6; a
/// main level under 10 takes the same form but is unobserved.
fn job_field(job: u8, level: u8) -> String {
    if job == 0 {
        return BLANK_JOB.to_string();
    }
    format!("{}{level:02}", super::status_panel::job_abbrev(job))
}

pub fn project_row(row: &PlayerSearchRow, own_zone: Option<u16>) -> RowView {
    let shown = !row.anonymous;
    let details = match (shown, row.jobs, row.levels) {
        (true, Some((main, sub)), Some((main_level, sub_level))) => format!(
            "[{}/{}]{}",
            job_field(main, main_level),
            job_field(sub, sub_level),
            super::party_member_list::race_abbrev(row.race),
        ),
        _ => HIDDEN_DETAILS.to_string(),
    };
    let emblem = match (shown, row.nation, row.nation_rank) {
        (true, Some(nation), Some(rank)) => Some(Emblem { nation, rank }),
        _ => None,
    };
    RowView {
        unknown_mark: !shown,
        details,
        emblem,
        name: row.name.clone(),
        zone: row.zone.filter(|zone| Some(*zone) != own_zone),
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
        app.add_systems(self.spawn_schedule, (spawn_area_list, spawn_results_window))
            .add_systems(
                Update,
                (update_area_list.before(MenuListSet), update_results_window),
            );
    }
}

#[derive(Component)]
struct AreaList;

fn spawn_area_list(mut commands: Commands) {
    let (list, node, fill, border) = menu_list::frame();
    commands
        .spawn((
            crate::components::InGameEntity,
            AreaList,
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

/// The list the area or zone rows draw, or `None` while both are closed.
fn area_list(
    mode: &InputMode,
    table: Option<&SearchAreas>,
    snapshot: &SceneSnapshot,
) -> Option<MenuList> {
    let stack = search_stack(mode)?;
    let focus = stack.search_area?;
    let (rows, list) = match (stack.search_zones, table) {
        (Some(zones), Some(table)) => {
            let rows = zone_rows(table, zones.region, snapshot)
                .into_iter()
                .filter_map(|zone| table.label(zone))
                .map(|label| MenuListRow {
                    note: Some(format!("({})", label.short)),
                    ..MenuListRow::new(label.name.clone())
                })
                .collect();
            (rows, zones.list)
        }
        _ => {
            let rows = area_rows(table, snapshot)
                .into_iter()
                .map(|row| match row {
                    AreaRow::Scope(area) => MenuListRow {
                        note: Some(area.tag().into()),
                        ..MenuListRow::new(area.label())
                    },
                    AreaRow::Region { region, count } => MenuListRow {
                        note: Some(format!("[{count}]")),
                        ..MenuListRow::new(table.map_or("", |t| t.regions()[region].name))
                    },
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

fn update_area_list(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    table: Option<Res<SearchAreaTable>>,
    mut lists: Query<(&mut Node, &mut MenuList), With<AreaList>>,
) {
    let Ok((mut node, mut list)) = lists.single_mut() else {
        return;
    };
    let want = area_list(
        &mode,
        table.as_deref().and_then(|table| table.0.as_ref()),
        &scene.snapshot,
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
struct ResultsWindow;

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
}

/// A mark node that hides as a unit.
#[derive(Component, Clone, Copy)]
enum Mark {
    Unknown,
    Emblem,
}

fn spawn_results_window(mut commands: Commands) {
    let (mut node, fill, border) = super::chrome::menu_frame();
    node.display = Display::None;
    node.flex_direction = FlexDirection::Column;
    node.min_width = space::PANEL_WIDTH.times(WINDOW_WIDTH_PANELS).val();
    node.padding = UiRect::vertical(FRAME_PADDING.val());
    node.min_height = ROW_HEIGHT
        .times(MAX_ROWS as f32 + 1.0)
        .plus(FRAME_PADDING.times(2.0))
        .val();
    commands
        .spawn((
            crate::components::InGameEntity,
            ResultsWindow,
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
                window
                    .spawn((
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
                    ))
                    .with_children(|row| {
                        if slot == 0 {
                            spawn_title_row(row);
                        } else {
                            spawn_player_row(row);
                        }
                    });
            }
        });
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
    row.spawn(menu_list::focus_cell(false).0)
        .with_children(|cell| {
            cell.spawn((
                Text::new("Search Results"),
                TextLayout::no_wrap(),
                style::text_font(LABEL_SIZE),
                TextColor(theme::TEXT),
                style::text_outline(),
            ));
        });
    row.spawn(text_part(Part::Count, LABEL_SIZE, theme::TEXT));
    row.spawn(text_part(Part::More, LABEL_SIZE, theme::TEXT));
}

fn spawn_player_row(row: &mut ChildSpawnerCommands) {
    // The hidden mark keeps its column on every row so the details align.
    row.spawn(mark_node(Mark::Unknown, theme::CURSOR_BG))
        .with_children(|mark| {
            mark.spawn((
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
        cell.spawn(text_part(Part::Details, LABEL_SIZE, theme::TEXT));
    });
    row.spawn(mark_node(Mark::Emblem, theme::DANGER))
        .with_children(|mark| {
            mark.spawn((
                Part::EmblemRank,
                Text::new(""),
                style::text_font(Length::points(9.0)),
                TextColor(Color::WHITE),
            ));
        });
    row.spawn(Node {
        width: NAME_WIDTH.val(),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|cell| {
        cell.spawn(text_part(Part::Name, LABEL_SIZE, theme::TEXT));
    });
    row.spawn(text_part(Part::Zone, LABEL_SIZE, theme::TEXT));
}

fn mark_node(mark: Mark, fill: Color) -> impl Bundle {
    (
        mark,
        Node {
            width: MARK_SIZE.val(),
            height: MARK_SIZE.val(),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(Length::points(1.0).val()),
            border_radius: BorderRadius::all(Length::points(3.0).val()),
            ..default()
        },
        BackgroundColor(fill),
        BorderColor::all(theme::FRAME_EDGE),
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
    &'static mut Visibility,
    &'static mut BackgroundColor,
);
type MarkNodes = (Without<ResultsWindow>, Without<RowSlot>);

/// The window's row nodes and the parts inside them.
#[derive(bevy::ecs::system::SystemParam)]
struct ResultsParts<'w, 's> {
    slots: Query<'w, 's, SlotNodes, Without<ResultsWindow>>,
    marks: Query<'w, 's, MarkParts, MarkNodes>,
    texts: Query<'w, 's, (&'static Part, &'static mut Text)>,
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
) {
    let Ok(mut window) = window_q.single_mut() else {
        return;
    };
    let focus_state = search_stack(&mode).and_then(|stack| stack.search_results);
    let view =
        focus_state.and_then(|_| project(&scene.snapshot.player_search, scene.snapshot.zone_id));
    let want = if view.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if window.display != want {
        window.display = want;
    }
    let (Some(view), Some(focus_state)) = (view, focus_state) else {
        return;
    };
    let ResultsParts {
        slots,
        marks,
        texts,
        children: children_q,
    } = &mut parts;
    for (slot, mut node, mut fill, row_children) in slots.iter_mut() {
        let content = if slot.0 == 0 {
            Some(SlotContent::Title(view.total))
        } else {
            view.rows.get(slot.0 - 1).map(SlotContent::Player)
        };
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
        let lit = menu_list::focus_cell(slot.0 == focus_state.cursor).1;
        if *fill != lit {
            *fill = lit;
        }
        for &child in row_children {
            if let (Ok((mark, mut visibility, mut color)), SlotContent::Player(row)) =
                (marks.get_mut(child), &content)
            {
                let (shown, tint) = match (mark, row.emblem) {
                    (Mark::Unknown, _) => (row.unknown_mark, None),
                    (Mark::Emblem, Some(e)) => {
                        (true, Some(super::party_member_list::emblem_color(e.nation)))
                    }
                    (Mark::Emblem, None) => (false, None),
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
                let Ok((part, mut text)) = texts.get_mut(descendant) else {
                    continue;
                };
                let want = match (&content, part) {
                    (SlotContent::Title(total), Part::Count) => format!("[{total}]"),
                    (SlotContent::Title(_), Part::More) => MORE_MARK.to_string(),
                    (SlotContent::Player(row), Part::Details) => row.details.clone(),
                    (SlotContent::Player(row), Part::Name) => row.name.clone(),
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
    use crate::input_mode::MenuStack;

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
        let results = project(&view, Some(107)).expect("rows");
        assert_eq!(results.total, 4);
        let first = &results.rows[0];
        assert_eq!(first.details, "[SCH99/WHM49]Hum");
        assert_eq!(first.emblem, Some(Emblem { nation: 0, rank: 1 }));
        assert!(!first.unknown_mark);
        assert_eq!(first.zone, Some(248));
        let second = &results.rows[1];
        assert_eq!(second.details, "[      /      ]");
        assert!(second.unknown_mark);
        assert_eq!(second.emblem, None);
        assert_eq!(second.zone, None);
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
        let rows = project(&view, None).expect("rows").rows;
        assert_eq!(rows[0].details, "[WHM99/BLM06]Hum");
        assert_eq!(rows[1].details, "[WHM99/     ]Hum");
    }

    #[test]
    fn the_help_line_is_blank_on_a_player_row() {
        let mut stack = MenuStack::direct(MenuKind::Search);
        stack.search_results = Some(SearchResultsFocus {
            cursor: 0,
            direct: true,
        });
        assert_eq!(results_help(&InputMode::Menu(stack.clone())), RESULTS_HELP);
        stack.search_results = Some(SearchResultsFocus {
            cursor: 2,
            direct: true,
        });
        assert_eq!(results_help(&InputMode::Menu(stack)), "");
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
            assert_eq!(project(&view, None), None);
        }
        let many = answer(vec![hidden("A", 1); MAX_ROWS + 3], 17);
        assert_eq!(project(&many, None).unwrap().rows.len(), MAX_ROWS);
    }

    fn snapshot_with(zones: &[u16]) -> SceneSnapshot {
        let mut bits = vec![0u8; 38];
        for zone in zones {
            bits[usize::from(*zone) / 8] |= 1 << (zone % 8);
        }
        SceneSnapshot {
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
        assert!(area_list(&InputMode::Menu(stack.clone()), None, &snapshot).is_none());
        stack.search_area = Some(ListFocus { cursor: 1, top: 0 });
        let list = area_list(&InputMode::Menu(stack), None, &snapshot).expect("open");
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
        let rows = area_rows(Some(&table), &snapshot);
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
            area_rows(None, &snapshot).len(),
            3,
            "no install, no regions"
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
        let regions = area_list(&mode, Some(&table), &snapshot).unwrap();
        assert_eq!(regions.rows.len(), AREA_VISIBLE_ROWS);
        assert_eq!(regions.rows[3].label, "San d'Oria");
        assert_eq!(regions.rows[3].note.as_deref(), Some("[2]"));
        stack.search_zones = Some(ZoneListFocus {
            region: 0,
            list: ListFocus { cursor: 1, top: 0 },
        });
        let zones = area_list(&InputMode::Menu(stack), Some(&table), &snapshot).unwrap();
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
    fn the_window_draws_title_and_rows_while_open() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_results_window)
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
}
