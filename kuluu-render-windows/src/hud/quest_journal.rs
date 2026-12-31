//! The Quests window: its root with the Records of Eminence block, the
//! regional Current and Completed quest lists and the quest card.
//!
//! The Quests owner publishes one provider row per selectable entry and
//! describes the rest in [`QuestJournalView`]. The reference layout is
//! described in docs/quest-journal-paired-observations-20261221.json: one
//! window of the same size holds the root, a region list or a quest card. The
//! root groups Current and Completed above a Records of Eminence block with
//! its counters, and each region page has its title between two arrows over
//! the quest rows or an empty-state line. Layout is flexbox with scalable
//! units; no reference pixel positions are used.
//!
//! The Missions owner's pages share the window: one scrolled list of the
//! current line and the completed missions, and the same card
//! (docs/mission-journal-observations-20261222.json).

use crate::hud::list_hover::ListHover;
use bevy::picking::{events::PointerRelease, hover::Hovered};
use bevy::prelude::*;
use bevy::text::LetterSpacing;
use bevy::ui_widgets::Button;

use super::list_view::{self, ScrollGripDrag, ScrollGripKey};
use super::menu::{DynamicMenu, MenuRowActivated};
use super::menu_cell_art::{self, MenuCellCursor};
use super::menu_navigation::{
    MenuNavigationSet, MenuPageId, MenuProjection, MenuProjectionKey, MenuProviderHovered,
    MenuRoute, MenuRowSelection,
};
use super::style::{self, space, text_size, theme, Length};
use super::typography::list_row_face;
use super::vanabout_list::{bead_mark, spawn_header};
use super::{chrome, item_screen::CoversCompassClock, menu_list};
use crate::hud::window_effect::WindowIdentity;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::list_cursor::ListViewport;

/// The areas the region arrows step through, in the order of the s2c 0x056
/// quest areas. The last is [`COALITION_AREA`].
pub const REGIONS: [&str; 11] = [
    "San d'Oria",
    "Bastok",
    "Windurst",
    "Jeuno",
    "Other Areas",
    "Outlands",
    "Aht Urhgan",
    "Crystal War",
    "Abyssea",
    "Adoulin",
    "Coalition",
];

/// The area whose pages list assignments, not quests
/// (docs/quest-journal-paired-observations-20261221.json).
const COALITION_AREA: usize = 10;

/// The visible quest rows before the list scrolls.
pub const VISIBLE_ROWS: usize = 8;

const CURRENT_BASE: u64 = 0x2_0000;
const COMPLETED_BASE: u64 = 0x2_0100;
const DETAIL_BASE: u64 = 0x3_0000;
const DETAIL_AREA_STRIDE: u64 = 0x1_0000;

/// The list page of `area`, Current or Completed.
pub const fn list_page(completed: bool, area: usize) -> MenuPageId {
    let base = if completed {
        COMPLETED_BASE
    } else {
        CURRENT_BASE
    };
    MenuPageId(base + area as u64)
}

/// The kind and area of a quest list page.
pub fn page_area(page: MenuPageId) -> Option<(bool, usize)> {
    [(false, CURRENT_BASE), (true, COMPLETED_BASE)]
        .into_iter()
        .find_map(|(completed, base)| {
            let area = usize::try_from(page.0.checked_sub(base)?).ok()?;
            (area < REGIONS.len()).then_some((completed, area))
        })
}

/// The card page of quest `id` in `area`.
pub const fn detail_page(area: usize, id: u32) -> MenuPageId {
    MenuPageId(DETAIL_BASE + area as u64 * DETAIL_AREA_STRIDE + id as u64)
}

/// The list page one region step from `page`, wrapping at both ends.
pub fn step_region(page: MenuPageId, step: i64) -> Option<MenuPageId> {
    let (completed, area) = page_area(page)?;
    let next = (area as i64 + step).rem_euclid(REGIONS.len() as i64) as usize;
    Some(list_page(completed, next))
}

/// The window title of a region page.
pub fn region_title(completed: bool, area: usize) -> String {
    let kind = if completed { "Completed" } else { "Current" };
    let noun = if area == COALITION_AREA {
        "Assignments"
    } else {
        "Quests"
    };
    format!(
        "{}: {kind} {noun}",
        REGIONS.get(area).copied().unwrap_or_default()
    )
}

/// The mission pages the title arrows step through, as indices into the
/// mission table list (`MISSION_METADATA_ASSETS`), with their titles.
pub const MISSION_PAGES: [(usize, &str); 14] = [
    (0, "San d'Oria"),
    (1, "Bastok"),
    (2, "Windurst"),
    (3, "Rise of the Zilart"),
    (4, "Chains of Promathia"),
    (5, "Assault"),
    (6, "Treasures of Aht Urhgan"),
    (7, "Campaign"),
    (8, "Wings of the Goddess"),
    (9, "Seekers of Adoulin"),
    (10, "Rhapsodies of Vana'diel"),
    (12, "A Crystalline Prophecy"),
    (13, "A Moogle Kupo d'Etat"),
    (14, "A Shantotto Ascension"),
];

const MISSION_BASE: u64 = 0x100_0000;
const MISSION_CARD_BASE: u64 = 0x200_0000;
const MISSION_CARD_STRIDE: u64 = 0x1_0000;

/// The Current and Completed page of mission table `table`.
pub const fn mission_page(table: usize) -> MenuPageId {
    MenuPageId(MISSION_BASE + table as u64)
}

/// The card page of source row `row` in mission table `table`.
pub const fn mission_card_page(table: usize, row: u32) -> MenuPageId {
    MenuPageId(MISSION_CARD_BASE + table as u64 * MISSION_CARD_STRIDE + row as u64)
}

/// The mission page one title-arrow step from `page`, wrapping at both ends.
pub fn step_mission(page: MenuPageId, step: i64) -> Option<MenuPageId> {
    let at = MISSION_PAGES
        .iter()
        .position(|&(table, _)| mission_page(table) == page)?;
    let next = (at as i64 + step).rem_euclid(MISSION_PAGES.len() as i64) as usize;
    Some(mission_page(MISSION_PAGES[next].0))
}

/// What one journal page shows besides its provider rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuestJournalPage {
    /// A region list; `empty` is drawn when it has no rows.
    List { title: String, empty: String },
    /// A quest or mission card.
    Card { name: String, lines: Vec<String> },
    /// A mission page. Its first provider row is the current line, the others
    /// are the completed missions.
    Missions {
        title: String,
        /// False when the current line is the empty or refusal text.
        current_orb: bool,
        /// The indent steps of each completed row.
        indents: Vec<u8>,
        /// Drawn when there is no completed row.
        empty_completed: String,
    },
}

/// The Records of Eminence block of the root.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestsRootView {
    pub heading: String,
    /// The value drawn beside the Records of Eminence Current row.
    pub current_count: String,
    /// The counter panel's label and value lines.
    pub counters: Vec<(String, String)>,
}

/// The first root rows drawn above the Records of Eminence heading.
pub const ROOT_QUEST_ROWS: usize = 2;
/// The root row that carries the Records of Eminence Current count.
pub const ROOT_COUNT_ROW: usize = 2;

/// What the owner says about the pages.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct QuestJournalView {
    pub root: Option<QuestsRootView>,
    pub pages: Vec<(MenuPageId, QuestJournalPage)>,
    /// The Missions owner's pages; their ids do not meet the quest ids.
    pub missions: Vec<(MenuPageId, QuestJournalPage)>,
}

impl QuestJournalView {
    pub fn page(&self, page: MenuPageId) -> Option<&QuestJournalPage> {
        self.pages
            .iter()
            .chain(&self.missions)
            .find(|(id, _)| *id == page)
            .map(|(_, content)| content)
    }
}

/// Present while this plugin draws the pages. The Quests owner publishes them
/// as feature-owned only then.
#[derive(Resource)]
pub struct QuestJournalPresentationAvailable;

const WINDOW_WIDTH: Length = Length::points(366.0);
/// Title line, [`VISIBLE_ROWS`] rows and the padding twice.
const WINDOW_HEIGHT: Length = ROW_HEIGHT
    .times(VISIBLE_ROWS as f32 + 1.0)
    .plus(space::GUTTER.times(2.0));
const ROW_HEIGHT: Length = Length::points(25.0);
const ROOT_ROW_HEIGHT: Length = Length::points(30.0);
const COUNTER_HEIGHT: Length = Length::points(20.0);
// The root's two columns and top gap, read from the reference at 1280x720
// (docs/quest-journal-paired-observations-20261221.json and the root frame of
// kuluu-next-zqlo.31.114).
/// The name column of a root row that has a second column, which then starts
/// just past the middle of the window.
const ROOT_NAME_COLUMN: Length = WINDOW_WIDTH.times(0.5).plus(space::GUTTER.times(-2.0));
/// The second column of a counter line.
const COUNTER_COLUMN: Length = WINDOW_WIDTH.times(0.5);
const COUNTER_GAP: Length = space::GUTTER.times(4.0);
/// Room right of the root's second column.
const ROOT_END_INSET: Length = space::GUTTER.times(7.0);
const ROOT_TOP_PADDING: Length = space::GUTTER.times(3.0);
const HEADING_INSET: Length = Length::points(20.0);
const NAME_INSET: Length = Length::points(56.0);
const ORB_LEFT: Length = Length::points(40.0);
const NO_INDENT: Length = Length::points(0.0);
const INDENT_STEP: Length = Length::points(12.0);

#[derive(Component)]
struct Surface(DrawKey);

#[derive(Clone, PartialEq)]
struct DrawKey {
    projection: MenuProjectionKey,
    content: Drawn,
    cursor: usize,
    first: usize,
}

#[derive(Clone, PartialEq)]
enum Drawn {
    Root(QuestsRootView),
    Page(QuestJournalPage),
}

#[derive(Component)]
struct Row {
    index: usize,
    selection: MenuRowSelection,
}

pub struct QuestJournalPresentationPlugin;

impl Plugin for QuestJournalPresentationPlugin {
    fn build(&self, app: &mut App) {
        list_view::add_scroll_grip(app);
        app.insert_resource(QuestJournalPresentationAvailable)
            .add_systems(
                Update,
                drag_grip
                    .run_if(resource_exists::<InputMode>)
                    .before(MenuNavigationSet::Presentation),
            )
            .init_resource::<QuestJournalView>()
            .init_resource::<QuestJournalTop>()
            .add_message::<PointerRelease>()
            .add_message::<MenuRowActivated>()
            .add_message::<MenuProviderHovered>()
            .add_systems(Update, pointer_intents.in_set(MenuNavigationSet::Pointer))
            .add_systems(
                Update,
                update_surface
                    .after(MenuNavigationSet::Presentation)
                    .before(chrome::apply_panel_chrome),
            );
    }
}

const GRIP: ScrollGripKey = ScrollGripKey("quest-journal");

/// The first line shown on the open page. The page draws from it, and the menu input moves it with
/// a page turn.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestJournalTop(pub usize);

impl QuestJournalTop {
    /// One page of a quest list, or of a mission page. The cursor keeps its drawn line; at an end
    /// of the list it goes to the first or last row. Returns the new cursor row.
    pub fn page(&mut self, page: MenuPageId, cursor: usize, rows: usize, forward: bool) -> usize {
        let missions = step_mission(page, 0).is_some();
        let (line, lines) = if missions {
            (mission_line(cursor), mission_lines(rows))
        } else {
            (cursor, rows)
        };
        let mut window = ListViewport { start: self.0 };
        let line = window.page_rows_keeping_row(line, lines, VISIBLE_ROWS, forward);
        self.0 = window.start;
        let row = if missions { mission_row(line) } else { line };
        row.min(rows.saturating_sub(1))
    }
}

/// Scrolls the open list by the pointer.
fn drag_grip(
    mut mode: ResMut<InputMode>,
    mut drag: ResMut<ScrollGripDrag>,
    mut first: ResMut<QuestJournalTop>,
    dynamic: Option<Res<DynamicMenu>>,
    view: Res<QuestJournalView>,
) {
    let Some((content, cursor, projection)) = open_page(Some(&mode), dynamic.as_deref(), &view)
    else {
        return;
    };
    let rows = projection.rows.len();
    let next = match content {
        Drawn::Page(QuestJournalPage::List { .. }) => {
            drag.page_for(GRIP, first.0, cursor, rows, VISIBLE_ROWS)
        }
        Drawn::Page(QuestJournalPage::Missions { .. }) => drag
            .page_for(
                GRIP,
                first.0,
                mission_line(cursor),
                mission_lines(rows),
                VISIBLE_ROWS,
            )
            .map(|(start, line)| (start, mission_row(line).min(rows.saturating_sub(1)))),
        Drawn::Root(_) | Drawn::Page(QuestJournalPage::Card { .. }) => None,
    };
    let (Some((start, cursor)), InputMode::Menu(stack)) = (next, &mut *mode) else {
        return;
    };
    if let Some(level) = stack.current_mut() {
        first.0 = start;
        level.cursor = cursor;
    }
}

/// The first row index shown after the cursor moves: the window keeps its
/// place while the cursor stays inside it.
pub fn first_visible_row(previous: usize, cursor: usize, rows: usize) -> usize {
    let last_top = rows.saturating_sub(VISIBLE_ROWS);
    previous
        .clamp(cursor.saturating_sub(VISIBLE_ROWS - 1), cursor)
        .min(last_top)
}

/// The line of a mission row: "Current:" is line 0, the current row line 1,
/// "Completed:" line 2, then the completed rows.
const fn mission_line(row: usize) -> usize {
    if row == 0 {
        1
    } else {
        row + 2
    }
}

/// The mission row at a line, or the first row under a heading line.
const fn mission_row(line: usize) -> usize {
    match line {
        0 | 1 => 0,
        2 => 1,
        _ => line - 2,
    }
}

/// The lines of a mission page with `rows` provider rows. An empty completed
/// list still takes one line.
fn mission_lines(rows: usize) -> usize {
    mission_line(rows.max(2) - 1) + 1
}

/// The first line shown. The current row brings the top of the page back.
pub fn first_mission_line(previous: usize, cursor: usize, rows: usize) -> usize {
    if cursor == 0 {
        0
    } else {
        first_visible_row(previous, mission_line(cursor), mission_lines(rows))
    }
}

fn open_page<'a>(
    mode: Option<&InputMode>,
    dynamic: Option<&'a DynamicMenu>,
    view: &QuestJournalView,
) -> Option<(Drawn, usize, &'a MenuProjection)> {
    let InputMode::Menu(stack) = mode? else {
        return None;
    };
    let level = stack.current()?;
    let MenuKind::Provided { route, page } = level.kind else {
        return None;
    };
    if !matches!(route, MenuRoute::Quests | MenuRoute::Missions)
        || (route == MenuRoute::Missions && page == MenuPageId::ROOT)
    {
        return None;
    }
    let content = if page == MenuPageId::ROOT {
        Drawn::Root(view.root.clone()?)
    } else {
        Drawn::Page(view.page(page)?.clone())
    };
    let projection = dynamic?.provider_projection(level.kind)?;
    Some((content, level.cursor, projection))
}

fn update_surface(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    view: Res<QuestJournalView>,
    surfaces: Query<(Entity, &Surface)>,
    mut first: ResMut<QuestJournalTop>,
) {
    let Some((content, cursor, projection)) = open_page(mode.as_deref(), dynamic.as_deref(), &view)
    else {
        first.set_if_neq(QuestJournalTop(0));
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    let top = match &content {
        Drawn::Page(QuestJournalPage::Missions { .. }) => {
            first_mission_line(first.0, cursor, projection.rows.len())
        }
        _ => first_visible_row(first.0, cursor, projection.rows.len()),
    };
    let key = DrawKey {
        projection: projection.key,
        content,
        cursor,
        first: top,
    };
    first.set_if_neq(QuestJournalTop(key.first));
    if surfaces.iter().any(|(_, surface)| surface.0 == key) {
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    spawn_surface(&mut commands, key, projection);
}

fn line(text: impl Into<String>, colour: Color) -> impl Bundle {
    (
        Text::new(text),
        style::text_font(text_size::BODY),
        style::text_outline(),
        TextColor(colour),
        list_row_face(),
    )
}

/// A [`line`] that stays on one line, as the reference root draws its labels
/// and counters. Its column takes at least its width.
fn unbroken_line(text: impl Into<String>, colour: Color) -> impl Bundle {
    (line(text, colour), TextLayout::no_wrap())
}

fn spawn_surface(commands: &mut Commands, key: DrawKey, projection: &MenuProjection) {
    let cursor = key.cursor;
    let first = key.first;
    let content = key.content.clone();
    let rows: Vec<(usize, MenuRowSelection, String, bool)> = projection
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let selection = MenuRowSelection {
                projection: projection.key,
                row: row.id,
            };
            (index, selection, row.label.clone(), row.enabled)
        })
        .collect();
    let (mut node, background, border) = chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.left = space::MARGIN.val();
    node.top = space::BELOW_TOP_ROW.val();
    node.width = WINDOW_WIDTH.val();
    node.min_height = WINDOW_HEIGHT.val();
    node.flex_direction = FlexDirection::Column;
    node.padding = window_padding(&content);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            WindowIdentity::page("quest-journal", key.projection.route, key.projection.page.0),
            Surface(key),
            CoversCompassClock,
            node,
            background,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|panel| match content {
            Drawn::Root(root) => spawn_root(panel, &root, &rows, cursor),
            Drawn::Page(QuestJournalPage::List { title, empty }) => {
                spawn_list(panel, &title, &empty, &rows, cursor, first)
            }
            Drawn::Page(QuestJournalPage::Card { name, lines }) => spawn_card(panel, &name, &lines),
            Drawn::Page(QuestJournalPage::Missions {
                title,
                current_orb,
                indents,
                empty_completed,
            }) => spawn_missions(
                panel,
                &title,
                &MissionRows {
                    rows: &rows,
                    current_orb,
                    indents: &indents,
                    empty_completed: &empty_completed,
                },
                cursor,
                first,
            ),
        });
}

/// The frame's padding. The root stands a little below the top rule.
fn window_padding(content: &Drawn) -> UiRect {
    let top = match content {
        Drawn::Root(_) => ROOT_TOP_PADDING,
        Drawn::Page(_) => space::GUTTER,
    };
    UiRect {
        top: top.val(),
        bottom: space::GUTTER.val(),
        ..UiRect::ZERO
    }
}

/// The letter spacing of a root value. The reference draws these numbers on a
/// closer digit pitch than the list face sets them
/// (docs/roe-quests-stage2-kuluu-check-implement-084c-w427-20261225.json).
const VALUE_TRACKING_PX: f32 = -0.8;

/// Draws a root value: an [`unbroken_line`] with [`VALUE_TRACKING_PX`]. The
/// margin gives back the spacing taken from the last digit, so that a value
/// that ends its column keeps its right edge.
fn spawn_value(column: &mut ChildSpawnerCommands, value: &str, colour: Color) {
    column.spawn(unbroken_line(value, colour)).insert((
        LetterSpacing::Px(VALUE_TRACKING_PX),
        Node {
            margin: UiRect::right(
                Length::points(text_size::LIST_ROW_TRACKING_PX - VALUE_TRACKING_PX).val(),
            ),
            ..default()
        },
    ));
}

/// A counter's label at the left of its column and its value at the right. A
/// column without a `width` takes the room that is left.
fn spawn_counter(
    columns: &mut ChildSpawnerCommands,
    counter: Option<&(String, String)>,
    width: Option<Length>,
) {
    let (width, grow, shrink) = match width {
        Some(width) => (width.val(), 0.0, 0.0),
        None => (Val::Auto, 1.0, 1.0),
    };
    columns
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: space::GUTTER.val(),
            flex_basis: width,
            width,
            flex_grow: grow,
            flex_shrink: shrink,
            ..default()
        })
        .with_children(|column| {
            if let Some((label, value)) = counter {
                column.spawn(unbroken_line(format!("{label} :"), theme::TEXT));
                spawn_value(column, value, theme::TEXT);
            }
        });
}

fn counter_line() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        height: COUNTER_HEIGHT.val(),
        column_gap: COUNTER_GAP.val(),
        padding: UiRect {
            left: HEADING_INSET.val(),
            right: ROOT_END_INSET.val(),
            ..default()
        },
        ..default()
    }
}

/// The root: the quest rows, the Records of Eminence heading and rows with the
/// first counter beside the last of them, then the other counters in pairs.
fn spawn_root(
    panel: &mut ChildSpawnerCommands,
    root: &QuestsRootView,
    rows: &[(usize, MenuRowSelection, String, bool)],
    cursor: usize,
) {
    for row in rows.iter().take(ROOT_QUEST_ROWS) {
        spawn_row(panel, row, cursor, ROOT_ROW_HEIGHT, None, Some(NO_INDENT));
    }
    panel
        .spawn(Node {
            align_items: AlignItems::Center,
            height: ROOT_ROW_HEIGHT.val(),
            padding: UiRect::left(HEADING_INSET.val()),
            ..default()
        })
        .with_children(|slot| {
            slot.spawn(unbroken_line(root.heading.clone(), theme::TEXT));
        });
    let block: Vec<_> = rows.iter().skip(ROOT_QUEST_ROWS).collect();
    for (position, row) in block.iter().enumerate() {
        let beside = (position + 1 == block.len())
            .then(|| root.counters.first())
            .flatten();
        let value = (row.0 == ROOT_COUNT_ROW).then_some(root.current_count.as_str());
        spawn_row(
            panel,
            row,
            cursor,
            ROOT_ROW_HEIGHT,
            Some(RowSide { value, beside }),
            Some(NO_INDENT),
        );
    }
    for pair in root.counters.get(1..).unwrap_or_default().chunks(2) {
        panel.spawn(counter_line()).with_children(|columns| {
            spawn_counter(columns, pair.first(), None);
            spawn_counter(columns, pair.get(1), Some(COUNTER_COLUMN));
        });
    }
}

fn spawn_list(
    panel: &mut ChildSpawnerCommands,
    title: &str,
    empty: &str,
    rows: &[(usize, MenuRowSelection, String, bool)],
    cursor: usize,
    first: usize,
) {
    spawn_header(panel, title.to_owned());
    if rows.is_empty() {
        panel.spawn((
            line(empty, theme::TEXT),
            Node {
                margin: UiRect::left(HEADING_INSET.val()),
                align_self: AlignSelf::FlexStart,
                ..default()
            },
        ));
    }
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: space::GUTTER.val(),
            ..default()
        })
        .with_children(|list| {
            for row in rows.iter().skip(first).take(VISIBLE_ROWS) {
                spawn_row(list, row, cursor, ROW_HEIGHT, None, Some(NO_INDENT));
            }
            spawn_scroll_bar(list, first, rows.len());
        });
}

/// The page bar over the right edge of a column of rows, drawn only when they overflow.
fn spawn_scroll_bar(list: &mut ChildSpawnerCommands, first: usize, total: usize) {
    list_view::spawn_page_scrollbar(
        list,
        Node {
            position_type: PositionType::Absolute,
            right: Val::ZERO,
            top: Val::ZERO,
            bottom: Val::ZERO,
            width: space::SCROLL_BAR_WIDTH.val(),
            ..default()
        },
        (Color::NONE, theme::TEXT),
        GRIP,
        first,
        total,
        VISIBLE_ROWS,
    );
}

/// A plain line at the inset of a section heading.
fn spawn_text(panel: &mut ChildSpawnerCommands, text: &str, inset: Length) {
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            height: ROW_HEIGHT.val(),
            padding: UiRect::left(inset.val()),
            ..default()
        })
        .with_children(|slot| {
            slot.spawn(line(text, theme::TEXT));
        });
}

struct MissionRows<'a> {
    rows: &'a [(usize, MenuRowSelection, String, bool)],
    current_orb: bool,
    indents: &'a [u8],
    empty_completed: &'a str,
}

/// The title, then "Current:", the current line, "Completed:" and the completed
/// missions, scrolled as one list with a bar when it overflows.
fn spawn_missions(
    panel: &mut ChildSpawnerCommands,
    title: &str,
    page: &MissionRows,
    cursor: usize,
    first: usize,
) {
    spawn_header(panel, title.to_owned());
    let total = mission_lines(page.rows.len());
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            ..default()
        })
        .with_children(|list| {
            for at in first..total.min(first + VISIBLE_ROWS) {
                match at {
                    0 => spawn_text(list, "Current:", HEADING_INSET),
                    2 => spawn_text(list, "Completed:", HEADING_INSET),
                    _ => {
                        let index = if at == 1 { 0 } else { at - 2 };
                        let Some(row) = page.rows.get(index) else {
                            spawn_text(list, page.empty_completed, NAME_INSET);
                            continue;
                        };
                        let (orbed, steps) = match index.checked_sub(1) {
                            None => (page.current_orb, 0),
                            Some(done) => (true, page.indents.get(done).copied().unwrap_or(0)),
                        };
                        let indent = INDENT_STEP.times(f32::from(steps));
                        spawn_row(list, row, cursor, ROW_HEIGHT, None, orbed.then_some(indent));
                    }
                }
            }
            spawn_scroll_bar(list, first, total);
        });
}

/// The bead before a row or a card's name.
fn orb(row_height: Length) -> impl Bundle {
    bead_mark(ORB_LEFT, row_height)
}

fn spawn_card(panel: &mut ChildSpawnerCommands, name: &str, lines: &[String]) {
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            height: ROW_HEIGHT.val(),
            padding: UiRect::left(NAME_INSET.val()),
            margin: UiRect::bottom(space::GUTTER.val()),
            ..default()
        })
        .with_children(|title| {
            title.spawn(orb(ROW_HEIGHT));
            title.spawn(line(name, theme::TEXT));
        });
    for text in lines {
        panel.spawn((
            line(text.clone(), theme::TEXT),
            Node {
                margin: UiRect::left(ORB_LEFT.val()),
                align_self: AlignSelf::FlexStart,
                ..default()
            },
        ));
    }
}

/// What a root Records of Eminence row carries to its right.
struct RowSide<'a> {
    value: Option<&'a str>,
    beside: Option<&'a (String, String)>,
}

fn spawn_row(
    panel: &mut ChildSpawnerCommands,
    (index, selection, label, enabled): &(usize, MenuRowSelection, String, bool),
    cursor: usize,
    height: Length,
    side: Option<RowSide>,
    orb_indent: Option<Length>,
) {
    let selected = *index == cursor;
    let colour = if selected {
        theme::CURSOR_ROW_TEXT
    } else if *enabled {
        theme::TEXT
    } else {
        theme::MUTED
    };
    let end = if side.is_some() {
        ROOT_END_INSET
    } else {
        space::GUTTER
    };
    panel
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                column_gap: space::GUTTER.val(),
                height: height.val(),
                padding: UiRect::right(end.val()),
                ..default()
            },
            Row {
                index: *index,
                selection: *selection,
            },
            Button,
            Hovered::default(),
        ))
        .with_children(|entry| {
            if selected {
                // The hand stands beside the row's bullet, inside the panel.
                let left = ORB_LEFT
                    .plus(orb_indent.unwrap_or(NO_INDENT))
                    .plus(space::GUTTER.times(-1.0));
                entry
                    .spawn((
                        MenuCellCursor::Side,
                        Node {
                            position_type: PositionType::Absolute,
                            left: left.val(),
                            top: height
                                .plus(menu_list::FOCUS_BAR_HEIGHT.times(-1.0))
                                .times(0.5)
                                .val(),
                            height: menu_list::FOCUS_BAR_HEIGHT.val(),
                            ..default()
                        },
                    ))
                    .with_children(menu_cell_art::spawn_list_pointer_anchor);
            }
            if let Some(indent) = orb_indent {
                entry
                    .spawn(orb(height))
                    .entry::<Node>()
                    .and_modify(move |mut node| node.left = ORB_LEFT.plus(indent).val());
            }
            let mut name_column = Node {
                align_items: AlignItems::Center,
                flex_grow: 1.0,
                padding: UiRect::left(NAME_INSET.plus(orb_indent.unwrap_or(NO_INDENT)).val()),
                ..default()
            };
            if side.is_some() {
                name_column.width = ROOT_NAME_COLUMN.val();
                name_column.flex_grow = 0.0;
                name_column.flex_shrink = 0.0;
            }
            entry.spawn(name_column).with_children(|name| {
                name.spawn(unbroken_line(label.clone(), colour));
            });
            match side {
                Some(RowSide {
                    value: Some(value), ..
                }) => {
                    entry
                        .spawn(Node {
                            justify_content: JustifyContent::FlexStart,
                            align_items: AlignItems::Center,
                            flex_grow: 1.0,
                            ..default()
                        })
                        .with_children(|column| {
                            spawn_value(column, value, colour);
                        });
                }
                Some(side) => spawn_counter(entry, side.beside, None),
                None => {}
            }
        });
}

fn pointer_intents(
    mut releases: MessageReader<PointerRelease>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    view: Res<QuestJournalView>,
    rows: Query<&Row>,
    mut pointing: ListHover,
    hovered: Query<(Entity, &Row, &Hovered)>,
    parents: Query<&ChildOf>,
    mut hover: MessageWriter<MenuProviderHovered>,
    mut activate: MessageWriter<MenuRowActivated>,
) {
    let pointed = pointing.take(hovered.iter().map(|(row, _, over)| (row, over.0)));
    let pressed = super::primary_released_rows(&mut releases, &rows, &parents);
    if open_page(mode.as_deref(), dynamic.as_deref(), &view).is_none() {
        return;
    }
    if let Some((_, row, _)) = pointed.and_then(|row| hovered.get(row).ok()) {
        hover.write(MenuProviderHovered(row.selection));
    }
    for row in pressed {
        activate.write(MenuRowActivated {
            slot: row.index,
            provider: Some(row.selection),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::pixel_shape;
    use bevy::text::LineBreak;
    use kuluu_render_ui::menu_nav::{MenuProjectionGeneration, MenuRowId};

    #[test]
    fn list_pages_round_trip_and_the_arrows_wrap() {
        for completed in [false, true] {
            for area in 0..REGIONS.len() {
                assert_eq!(
                    page_area(list_page(completed, area)),
                    Some((completed, area))
                );
            }
            assert_eq!(
                step_region(list_page(completed, 0), -1),
                Some(list_page(completed, COALITION_AREA))
            );
            assert_eq!(
                step_region(list_page(completed, COALITION_AREA), 1),
                Some(list_page(completed, 0))
            );
        }
        assert_eq!(page_area(MenuPageId::ROOT), None);
        assert_eq!(page_area(detail_page(0, 4)), None);
    }

    #[test]
    fn region_titles_name_the_area_and_the_kind() {
        assert_eq!(region_title(false, 0), "San d'Oria: Current Quests");
        assert_eq!(region_title(true, 9), "Adoulin: Completed Quests");
        assert_eq!(
            region_title(false, COALITION_AREA),
            "Coalition: Current Assignments"
        );
    }

    #[test]
    fn the_window_scrolls_only_to_keep_the_cursor_visible() {
        assert_eq!(first_visible_row(0, 7, 20), 0);
        assert_eq!(first_visible_row(0, 8, 20), 1);
        assert_eq!(first_visible_row(5, 2, 20), 2);
        assert_eq!(first_visible_row(5, 0, 3), 0);
    }

    #[test]
    fn a_page_turn_keeps_the_drawn_line_and_ends_on_the_last_row() {
        let list = list_page(false, 0);
        let mut top = QuestJournalTop(0);
        assert_eq!(top.page(list, 2, 20, true), 10);
        assert_eq!(top.0, 8);
        assert_eq!(top.page(list, 10, 20, true), 14);
        assert_eq!(top.0, 12, "the last page is a full page");
        assert_eq!(top.page(list, 14, 20, true), 19);
        assert_eq!(top.page(list, 19, 20, false), 11);
        assert_eq!(top.0, 4);

        let missions = mission_page(0);
        let mut top = QuestJournalTop(0);
        assert_eq!(top.page(missions, 1, 20, true), 9);
        assert_eq!(top.0, 8);
    }

    #[test]
    fn the_root_labels_and_counters_stay_on_one_line() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            let projection = MenuProjectionKey {
                route: MenuRoute::Quests,
                page: MenuPageId::ROOT,
                generation: MenuProjectionGeneration::new(1),
            };
            let row = MenuRowId(0);
            let selection = MenuRowSelection { projection, row };
            let rows: Vec<_> = [
                "Current",
                "Completed",
                "Current",
                "Objective List",
                "Vana'Bout",
            ]
            .into_iter()
            .enumerate()
            .map(|(at, label)| (at, selection, label.to_owned(), true))
            .collect();
            let root = QuestsRootView {
                heading: "Records of Eminence".into(),
                current_count: "0/30".into(),
                counters: [
                    "Plaudits",
                    "Sparks",
                    "Unity Accolades",
                    "Deeds",
                    "Number Completed",
                ]
                .map(|label| (label.to_owned(), "0".to_owned()))
                .to_vec(),
            };
            commands
                .spawn(Node::default())
                .with_children(|panel| spawn_root(panel, &root, &rows, 0));
        });
        app.update();
        let world = app.world_mut();
        let drawn: Vec<_> = world
            .query::<(&Text, &TextLayout)>()
            .iter(world)
            .map(|(text, layout)| (text.0.clone(), layout.linebreak))
            .collect();
        for label in ["Objective List", "Number Completed :", "Unity Accolades :"] {
            assert!(
                drawn.contains(&(label.to_owned(), LineBreak::NoWrap)),
                "{label}"
            );
        }
    }

    fn root_app() -> App {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            let projection = MenuProjectionKey {
                route: MenuRoute::Quests,
                page: MenuPageId::ROOT,
                generation: MenuProjectionGeneration::new(1),
            };
            let selection = MenuRowSelection {
                projection,
                row: MenuRowId(0),
            };
            let rows: Vec<_> = ["Current", "Completed", "Current", "Vana'Bout"]
                .into_iter()
                .enumerate()
                .map(|(at, label)| (at, selection, label.to_owned(), true))
                .collect();
            let root = QuestsRootView {
                heading: "Records of Eminence".into(),
                current_count: "1/30".into(),
                counters: ["Plaudits", "Sparks", "Unity Accolades"]
                    .map(|label| (label.to_owned(), "0".to_owned()))
                    .to_vec(),
            };
            commands
                .spawn(Node::default())
                .with_children(|panel| spawn_root(panel, &root, &rows, 0));
        });
        app.update();
        app
    }

    fn parent_of(world: &mut World, label: &str) -> Entity {
        world
            .query::<(&Text, &ChildOf)>()
            .iter(world)
            .find(|(text, _)| text.0 == label)
            .map(|(_, child_of)| child_of.parent())
            .expect("the text is drawn")
    }

    #[test]
    fn the_root_count_and_counters_start_their_second_column() {
        let mut app = root_app();
        let world = app.world_mut();
        let count_column = parent_of(world, "1/30");
        let row = world.get::<ChildOf>(count_column).unwrap().parent();
        assert!(world.get::<Row>(row).is_some(), "a column of the row");
        let columns: Vec<Entity> = world.get::<Children>(row).unwrap().iter().collect();
        assert_eq!(columns.last(), Some(&count_column));
        let name_column = columns[columns.len() - 2];
        let name = world.get::<Node>(name_column).unwrap();
        assert_eq!(name.width, ROOT_NAME_COLUMN.val());
        assert_eq!(name.flex_shrink, 0.0);
        assert_eq!(
            world.get::<Node>(count_column).unwrap().justify_content,
            JustifyContent::FlexStart
        );
        assert_eq!(
            world.get::<Node>(row).unwrap().padding.right,
            ROOT_END_INSET.val()
        );

        let column = parent_of(world, "Unity Accolades :");
        let node = world.get::<Node>(column).unwrap();
        assert_eq!(node.width, COUNTER_COLUMN.val());
        assert_eq!(node.flex_shrink, 0.0);
        let line = world.get::<ChildOf>(column).unwrap().parent();
        let line = world.get::<Node>(line).unwrap();
        assert_eq!(line.padding.right, ROOT_END_INSET.val());
        assert_eq!(line.column_gap, COUNTER_GAP.val());
    }

    #[test]
    fn root_values_close_up_their_digits_and_keep_their_right_edge() {
        let mut app = root_app();
        let world = app.world_mut();
        let values: Vec<_> = world
            .query::<(&Text, &LetterSpacing, &Node)>()
            .iter(world)
            .filter(|(text, ..)| text.0 == "1/30" || text.0 == "0")
            .map(|(_, spacing, node)| (*spacing, node.margin.right))
            .collect();
        assert_eq!(values.len(), 4, "the count and three counters");
        for (spacing, margin) in values {
            assert_eq!(spacing, LetterSpacing::Px(VALUE_TRACKING_PX));
            assert_eq!(
                margin,
                Length::points(text_size::LIST_ROW_TRACKING_PX - VALUE_TRACKING_PX).val()
            );
        }
    }

    #[test]
    fn the_records_heading_is_centred_in_a_row_and_the_root_has_a_top_gap() {
        let mut app = root_app();
        let world = app.world_mut();
        let slot = parent_of(world, "Records of Eminence");
        let slot = world.get::<Node>(slot).unwrap();
        assert_eq!(slot.height, ROOT_ROW_HEIGHT.val());
        assert_eq!(slot.align_items, AlignItems::Center);
        assert_eq!(
            window_padding(&Drawn::Root(QuestsRootView::default())).top,
            ROOT_TOP_PADDING.val()
        );
        let list = Drawn::Page(QuestJournalPage::Card {
            name: String::new(),
            lines: Vec::new(),
        });
        assert_eq!(window_padding(&list).top, space::GUTTER.val());
    }

    #[test]
    fn the_journal_text_takes_the_proportional_list_face() {
        use crate::hud::typography::ProportionalFace;
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|panel| {
                spawn_list(panel, "Bastok: Current Quests", "No quests.", &[], 0, 0);
            });
            commands.spawn(Node::default()).with_children(|panel| {
                spawn_card(panel, "Father and Son", &["Client: Leaute".to_owned()]);
            });
        });
        app.update();
        let world = app.world_mut();
        let drawn: Vec<_> = world
            .query::<(&Text, Has<ProportionalFace>, Option<&LetterSpacing>)>()
            .iter(world)
            .collect();
        assert_eq!(drawn.len(), 4, "title, empty line, name and card line");
        for (text, proportional, spacing) in drawn {
            assert!(proportional, "{}", text.0);
            assert!(
                matches!(spacing, Some(LetterSpacing::Px(px)) if *px == text_size::LIST_ROW_TRACKING_PX),
                "{}",
                text.0
            );
        }
    }

    #[test]
    fn the_cursor_row_takes_the_shared_side_pointer() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            let projection = MenuProjectionKey {
                route: MenuRoute::Quests,
                page: MenuPageId::ROOT,
                generation: MenuProjectionGeneration::new(1),
            };
            let rows: Vec<_> = (0..3)
                .map(|id| {
                    let row = MenuRowId(id);
                    let selection = MenuRowSelection { projection, row };
                    (id as usize, selection, format!("Quest {id}"), true)
                })
                .collect();
            commands.spawn(Node::default()).with_children(|panel| {
                spawn_list(panel, "Bastok", "", &rows, 1, 0);
            });
        });
        app.update();
        let world = app.world_mut();
        let cells: Vec<(MenuCellCursor, Entity)> = world
            .query::<(&MenuCellCursor, &ChildOf)>()
            .iter(world)
            .map(|(cursor, parent)| (*cursor, parent.parent()))
            .collect();
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].0, MenuCellCursor::Side);
        assert_eq!(world.get::<Row>(cells[0].1).unwrap().index, 1);
        assert_eq!(
            world
                .query_filtered::<(), With<menu_cell_art::ListMenuPointerAnchor>>()
                .iter(world)
                .count(),
            1
        );
    }

    #[test]
    fn list_and_mission_titles_take_the_shared_page_arrows_and_start_at_the_left() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|panel| {
                spawn_list(panel, "Bastok: Current Quests", "", &[], 0, 0);
            });
            commands.spawn(Node::default()).with_children(|panel| {
                let page = MissionRows {
                    rows: &[],
                    current_orb: false,
                    indents: &[],
                    empty_completed: "",
                };
                spawn_missions(panel, "Rise of the Zilart", &page, 0, 0);
            });
        });
        app.update();
        let world = app.world_mut();
        for title in ["Bastok: Current Quests", "Rise of the Zilart"] {
            let (grow, linebreak, line) = world
                .query::<(&Text, &TextLayout, &Node, &ChildOf)>()
                .iter(world)
                .find(|(text, ..)| text.0 == title)
                .map(|(_, layout, node, parent)| {
                    (node.flex_grow, layout.linebreak, parent.parent())
                })
                .expect("the title is drawn");
            assert_eq!(grow, 1.0, "{title} fills the line from the left");
            assert_eq!(linebreak, LineBreak::NoWrap, "{title}");
            let sides: Vec<bool> = world
                .get::<Children>(line)
                .expect("the title line")
                .iter()
                .filter_map(|child| world.get::<pixel_shape::PageArrow>(child))
                .map(|arrow| arrow.points_left)
                .collect();
            assert_eq!(sides, [true, false], "{title}");
        }
    }

    #[test]
    fn a_scrolled_mission_page_puts_the_cursor_on_a_row_and_not_on_a_heading() {
        for row in 0..12 {
            assert_eq!(mission_row(mission_line(row)), row);
        }
        assert_eq!((mission_row(0), mission_row(2)), (0, 1));
    }

    #[test]
    fn a_scroll_bar_takes_the_shared_width() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            let projection = MenuProjectionKey {
                route: MenuRoute::Quests,
                page: MenuPageId::ROOT,
                generation: MenuProjectionGeneration::new(1),
            };
            let rows: Vec<_> = (0..VISIBLE_ROWS as u64 + 4)
                .map(|id| {
                    let row = MenuRowId(id);
                    let selection = MenuRowSelection { projection, row };
                    (id as usize, selection, format!("Mission {id}"), true)
                })
                .collect();
            commands.spawn(Node::default()).with_children(|panel| {
                let page = MissionRows {
                    rows: &rows,
                    current_orb: false,
                    indents: &[],
                    empty_completed: "",
                };
                spawn_missions(panel, "Missions", &page, 0, 0);
            });
        });
        app.update();
        assert_eq!(
            list_view::drawn_bar_width(app.world_mut(), theme::TEXT),
            Some(space::SCROLL_BAR_WIDTH.val())
        );
    }

    #[test]
    fn a_quest_list_takes_the_scroll_bar_only_past_one_page() {
        for (count, bar) in [
            (VISIBLE_ROWS, None),
            (VISIBLE_ROWS + 1, Some(space::SCROLL_BAR_WIDTH.val())),
        ] {
            let mut app = App::new();
            app.add_systems(Startup, move |mut commands: Commands| {
                let projection = MenuProjectionKey {
                    route: MenuRoute::Quests,
                    page: MenuPageId::ROOT,
                    generation: MenuProjectionGeneration::new(1),
                };
                let rows: Vec<_> = (0..count as u64)
                    .map(|id| {
                        let row = MenuRowId(id);
                        let selection = MenuRowSelection { projection, row };
                        (id as usize, selection, format!("Quest {id}"), true)
                    })
                    .collect();
                commands.spawn(Node::default()).with_children(|panel| {
                    spawn_list(panel, "Quests", "", &rows, 0, 0);
                });
            });
            app.update();
            assert_eq!(
                list_view::drawn_bar_width(app.world_mut(), theme::TEXT),
                bar,
                "{count} rows"
            );
        }
    }
}
