//! The Quests > Vana'Bout objective list, drawn as the left list window.
//!
//! The Quests owner publishes one provider row per objective and describes
//! each row's progress in [`VanaboutListView`]. This plugin draws the window
//! under the help-bar title: a left-aligned heading, then per objective an orb,
//! the objective name and a progress gauge with its `count/required` text.
//! At most [`VISIBLE_ROWS`] rows show; the window scrolls with the cursor.
//! The reference list is described in docs/vanabout-row-unlock-research-20261202.md,
//! docs/9mxi-lock-bundle-paired-observations-zz67-20261202.json (seven
//! visible rows, a bar and count per row) and result V2 of
//! docs/lock-bundle-ak76-paired-observations-20261204-w46.json.
//!
//! Row text, orb and gauge colours follow the row class (see
//! [`VanaboutRowClass::look`]); the palette comes from the paired observation
//! docs/vanabout-gate-list-paired-observations-impl-vb-w21-20261205.json.
//! The window also draws the shared hand pointer on the cursor row, red
//! header page arrows, a scrollbar and eight full rows; the cursor reaches the
//! eighth before the list scrolls. Each gauge sits on the lower edge of its
//! row, below the name, with its count drawn over it
//! (docs/title-track-vanabout-cursor-delivery-count-observations-implement-084c-w248-20261225.json
//! and its reference frame).
//!
//! The same window draws each page in [`QuestsListPages`]: the Records of
//! Eminence Current list and Objective List levels share the reference list
//! layout (docs/roe-observations.json). Such a page sets its own heading and
//! an optional text for an empty list. A row with a name and no progress,
//! such as a category, draws the small row mark and its name. A completed or
//! claimable Records of Eminence record draws the small tan dot
//! (docs/ui-open-questions-reference-implement-084c-w443-20261225.json).
//!
//! An open objective detail takes the list's place, so no row shows under it.

use crate::hud::list_hover::ListHover;
use bevy::picking::{events::PointerRelease, hover::Hovered};
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use super::list_page_turn::{self, ListPageTurn};
use super::list_view::{self, ScrollGripDrag, ScrollGripKey};
use super::menu::{DynamicMenu, MenuRowActivated};
use super::menu_cell_art::{self, MenuCellCursor};
use super::menu_list;
use super::menu_navigation::{
    MenuNavigationSet, MenuPageId, MenuProjection, MenuProjectionKey, MenuProviderHovered,
    MenuRoute, MenuRowSelection,
};
use super::style::{self, space, text_size, theme, Length};
use super::typography::list_row_face;
use super::vanabout_detail::{
    QuestsDetailOverlay, VanaboutDetailPresentationAvailable, VanaboutDetailView,
};
use super::window_effect::{WindowCovered, WindowIdentity};
use super::{chrome, item_screen::CoversCompassClock, pixel_shape};
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

/// The page of the Quests route that this plugin draws.
pub const VANABOUT_PAGE: MenuPageId = MenuPageId(4);

/// The heading inside the window (77.DAT entry 520).
pub const HEADING: &str = "Vana'Bout";

/// The reference shows eight full objective rows at once (paired trial
/// impl-vb-w26); the first scroll happens on the ninth row.
pub const VISIBLE_ROWS: usize = 8;

const WINDOW_WIDTH: Length = Length::points(366.0);
const HEADING_HEIGHT: Length = Length::points(25.0);
/// Row pitch is about 25/247 of the panel height in the reference.
const ROW_HEIGHT: Length = Length::points(25.0);
/// Heading, eight rows and this padding twice give a panel of 247 points.
const TOP_PADDING: Length = Length::points(11.0);
const NAME_INSET: Length = Length::points(56.0);
const ORB_LEFT: Length = Length::points(38.0);
const ORB_LARGE: Length = Length::points(12.0);
const ORB_SMALL: Length = Length::points(8.0);
const HEADER_ARROW_INSET: Length = space::GUTTER.times(5.0);
/// The width of a heading that has a count, so that the count starts at the
/// middle of the window.
const COUNTED_HEADING_WIDTH: Length = WINDOW_WIDTH.times(0.5).plus(NAME_INSET.times(-1.0));
const GAUGE_WIDTH: Length = Length::points(72.0);
const GAUGE_HEIGHT: Length = Length::points(7.0);
const GAUGE_RIGHT: Length = Length::points(14.0);

pub(super) const fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color::Srgba(Srgba::new(
        r as f32 / 255.0,
        g as f32 / 255.0,
        b as f32 / 255.0,
        1.0,
    ))
}

/// Row colours, sampled from reference frames (approximate brightest pixels).
pub(super) const TEXT_DONE: Color = rgb8(152, 151, 182);
const ORB_DONE: Color = rgb8(182, 163, 107);
const TEXT_COMPLETABLE: Color = rgb8(255, 255, 195);
const TEXT_IN_LOG: Color = rgb8(194, 255, 243);
const ORB_COMPLETABLE: Color = rgb8(207, 236, 174);
const ORB_IN_LOG: Color = rgb8(255, 255, 179);
/// A partial fill is pink on every row class, including the cursor row.
const GAUGE_FILL: Color = rgb8(255, 175, 215);
/// The grey-blue track stays visible when the fill is a sliver (6/1000).
const GAUGE_TRACK: Color = rgb8(112, 124, 168);

/// Present while this plugin draws the page. The Quests owner publishes the
/// page as feature-owned only then.
#[derive(Resource)]
pub struct VanaboutListPresentationAvailable;

/// The colour class of a list row, in the order the reference tests them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VanaboutRowClass {
    /// A completed objective that cannot be repeated.
    Done,
    /// The count has reached the required count.
    Completable,
    /// The objective id is also in log slot 63 or 42.
    Pinned,
    InLog,
    /// A category of the Records of Eminence Objective List, which holds no
    /// objective state: the in-log mark beside a plain list name.
    Category,
}

/// How a row class is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowLook {
    pub text: Color,
    pub orb: Color,
    pub orb_size: Length,
    pub gauge_fill: Color,
}

impl VanaboutRowClass {
    /// The text, orb and gauge look of the class. The reference palette has
    /// no separate sample for pinned rows, so they look like in-log rows.
    pub fn look(self) -> RowLook {
        match self {
            Self::Done => RowLook {
                text: TEXT_DONE,
                orb: ORB_DONE,
                orb_size: ORB_SMALL,
                gauge_fill: GAUGE_FILL,
            },
            Self::Completable => RowLook {
                text: TEXT_COMPLETABLE,
                orb: ORB_COMPLETABLE,
                orb_size: ORB_SMALL,
                gauge_fill: GAUGE_FILL,
            },
            Self::Pinned | Self::InLog => RowLook {
                text: TEXT_IN_LOG,
                orb: ORB_IN_LOG,
                orb_size: ORB_LARGE,
                gauge_fill: GAUGE_FILL,
            },
            Self::Category => RowLook {
                text: theme::TEXT,
                ..Self::InLog.look()
            },
        }
    }

    /// The name colour: the cursor row overrides the class colour.
    pub fn text_colour(self, selected: bool) -> Color {
        if selected {
            theme::CURSOR_ROW_TEXT
        } else {
            self.look().text
        }
    }
}

/// One objective row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VanaboutListRow {
    pub slot: u8,
    pub id: u16,
    /// `None` when the install has no record for the id. The reference
    /// leaves such a row blank but keeps it in the list.
    pub name: Option<String>,
    pub count: u32,
    pub required: Option<u32>,
    /// Log slots 43 to 52 hold objectives the player can remove. Slots 53
    /// to 62 hold fixed ones.
    pub removable: bool,
    pub class: VanaboutRowClass,
    /// A completed or claimable Records of Eminence record, which draws the
    /// small tan dot in place of its class mark. Vana'Bout rows never set it.
    pub record_dot: bool,
}

impl VanaboutListRow {
    /// The `count/required` text, or `None` for a row without a record.
    pub fn progress_text(&self) -> Option<String> {
        self.required
            .map(|required| format!("{}/{required}", self.count))
    }

    /// The filled part of the gauge, clamped at full.
    pub fn gauge_fraction(&self) -> f32 {
        match self.required {
            None => 0.0,
            Some(0) => 1.0,
            Some(required) => (self.count as f32 / required as f32).min(1.0),
        }
    }
}

/// What the owner says about the drawing: one entry per provider row, in
/// the same order.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct VanaboutListView {
    pub rows: Vec<VanaboutListRow>,
}

/// One more Quests list page that this window draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestsListPage {
    pub heading: String,
    /// The count drawn in its own column after the heading.
    pub count: Option<String>,
    /// One entry per provider row, in the same order.
    pub rows: Vec<VanaboutListRow>,
    /// The text drawn when the page has no rows.
    pub empty: Option<String>,
}

/// The Quests list pages other than Vana'Bout, by page id.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct QuestsListPages(pub Vec<(MenuPageId, QuestsListPage)>);

impl QuestsListPages {
    pub fn get(&self, page: MenuPageId) -> Option<&QuestsListPage> {
        self.0
            .iter()
            .find(|(id, _)| *id == page)
            .map(|(_, content)| content)
    }
}

#[derive(Component)]
struct Surface(DrawKey);

#[derive(Clone, PartialEq)]
struct DrawKey {
    projection: MenuProjectionKey,
    heading: String,
    count: Option<String>,
    empty: Option<String>,
    rows: Vec<VanaboutListRow>,
    cursor: usize,
    first: usize,
}

#[derive(Component)]
struct Row {
    index: usize,
    selection: MenuRowSelection,
}

pub struct VanaboutListPresentationPlugin;

impl Plugin for VanaboutListPresentationPlugin {
    fn build(&self, app: &mut App) {
        list_view::add_scroll_grip(app);
        app.insert_resource(VanaboutListPresentationAvailable)
            .init_resource::<VanaboutWindow>()
            .add_systems(
                Update,
                (drag_grip, turn_page)
                    .run_if(resource_exists::<InputMode>)
                    .before(MenuNavigationSet::Presentation),
            )
            .init_resource::<VanaboutListView>()
            .init_resource::<QuestsListPages>()
            .add_message::<ListPageTurn>()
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

const GRIP: ScrollGripKey = ScrollGripKey("vanabout");

/// The first row the open list shows.
#[derive(Resource, Default)]
struct VanaboutWindow(usize);

/// Pages the list while its scroll grip is held; the cursor keeps its drawn row.
fn drag_grip(
    mut mode: ResMut<InputMode>,
    mut drag: ResMut<ScrollGripDrag>,
    mut first: ResMut<VanaboutWindow>,
    dynamic: Option<Res<DynamicMenu>>,
    pages: Option<Res<QuestsListPages>>,
) {
    let Some((_, cursor, projection)) =
        open_page(Some(&mode), dynamic.as_deref(), pages.as_deref())
    else {
        return;
    };
    let Some((start, cursor)) =
        drag.page_for(GRIP, first.0, cursor, projection.rows.len(), VISIBLE_ROWS)
    else {
        return;
    };
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    if let Some(level) = stack.current_mut() {
        first.0 = start;
        level.cursor = cursor;
    }
}

/// Turns the open list one page.
fn turn_page(
    mut turns: MessageReader<ListPageTurn>,
    mut mode: ResMut<InputMode>,
    mut first: ResMut<VanaboutWindow>,
    dynamic: Option<Res<DynamicMenu>>,
    pages: Option<Res<QuestsListPages>>,
) {
    if turns.is_empty() {
        return;
    }
    let open = open_page(Some(&mode), dynamic.as_deref(), pages.as_deref())
        .map(|(_, cursor, projection)| (cursor, projection.rows.len()));
    let Some((mut cursor, total)) = open else {
        turns.clear();
        return;
    };
    list_page_turn::apply(&mut turns, &mut first.0, &mut cursor, total, VISIBLE_ROWS);
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    if let Some(level) = stack.current_mut() {
        level.cursor = cursor;
    }
}

/// The first row index shown after the cursor moves. The window keeps its
/// place while the cursor stays inside it and moves only far enough to show
/// the cursor, as the reference does after Up wraps to the last row.
pub fn first_visible_row(previous: usize, cursor: usize, rows: usize) -> usize {
    let last_top = rows.saturating_sub(VISIBLE_ROWS);
    previous
        .clamp(cursor.saturating_sub(VISIBLE_ROWS - 1), cursor)
        .min(last_top)
}

/// The open list page, its cursor and projection: the Vana'Bout page or a
/// page in [`QuestsListPages`].
fn open_page<'a>(
    mode: Option<&InputMode>,
    dynamic: Option<&'a DynamicMenu>,
    pages: Option<&QuestsListPages>,
) -> Option<(MenuPageId, usize, &'a MenuProjection)> {
    let InputMode::Menu(stack) = mode? else {
        return None;
    };
    let level = stack.current()?;
    let MenuKind::Provided { route, page } = level.kind else {
        return None;
    };
    let listed = page == VANABOUT_PAGE || pages.is_some_and(|pages| pages.get(page).is_some());
    if route != MenuRoute::Quests || !listed {
        return None;
    }
    let projection = dynamic?.provider_projection(level.kind)?;
    Some((page, level.cursor, projection))
}

fn update_surface(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    view: Res<VanaboutListView>,
    pages: Option<Res<QuestsListPages>>,
    detail: Option<Res<VanaboutDetailView>>,
    overlay: Option<Res<QuestsDetailOverlay>>,
    overlay_drawn: Option<Res<VanaboutDetailPresentationAvailable>>,
    surfaces: Query<(Entity, &Surface)>,
    covers: Query<(Entity, &WindowCovered)>,
    mut first: ResMut<VanaboutWindow>,
) {
    let open = open_page(mode.as_deref(), dynamic.as_deref(), pages.as_deref());
    // The detail takes the list's place on the Vana'Bout page.
    let open = open.filter(|(page, ..)| {
        *page != VANABOUT_PAGE || detail.as_deref().is_none_or(|view| view.0.is_none())
    });
    let Some((page, cursor, projection)) = open else {
        // A list whose level stays on the stack is covered, not closed.
        let beneath = listed_level(mode.as_deref(), pages.as_deref());
        if beneath.is_none() {
            first.0 = 0;
        }
        hold_covered(&mut commands, beneath, &surfaces, &covers);
        return;
    };
    // A detail held over another Quests list takes its place too. The window
    // keeps its scroll for when the detail closes.
    let covered = overlay_drawn.is_some()
        && overlay
            .as_deref()
            .and_then(|overlay| overlay.0.as_ref())
            .is_some_and(|view| view.list_page == page);
    if covered {
        hold_covered(&mut commands, Some(page), &surfaces, &covers);
        return;
    }
    for (entity, _) in &covers {
        commands.entity(entity).despawn();
    }
    let (heading, count, empty, rows) = match pages.as_deref().and_then(|pages| pages.get(page)) {
        Some(content) if page != VANABOUT_PAGE => (
            content.heading.clone(),
            content.count.clone(),
            content.empty.clone(),
            content.rows.clone(),
        ),
        _ => (HEADING.to_owned(), None, None, view.rows.clone()),
    };
    let key = DrawKey {
        projection: projection.key,
        heading,
        count,
        empty,
        rows,
        cursor,
        first: first_visible_row(first.0, cursor, projection.rows.len()),
    };
    first.0 = key.first;
    if surfaces.iter().any(|(_, surface)| surface.0 == key) {
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    spawn_surface(&mut commands, key, projection);
}

fn identity(page: MenuPageId) -> WindowIdentity {
    WindowIdentity::page("quests-list", MenuRoute::Quests, page.0)
}

/// The list page of the deepest Quests list level on the menu stack.
fn listed_level(mode: Option<&InputMode>, pages: Option<&QuestsListPages>) -> Option<MenuPageId> {
    let InputMode::Menu(stack) = mode? else {
        return None;
    };
    stack
        .levels
        .iter()
        .rev()
        .find_map(|level| match level.kind {
            MenuKind::Provided {
                route: MenuRoute::Quests,
                page,
            } if page == VANABOUT_PAGE || pages.is_some_and(|pages| pages.get(page).is_some()) => {
                Some(page)
            }
            _ => None,
        })
}

/// Removes the drawn list. A list of `page` stays open behind what covers it.
fn hold_covered(
    commands: &mut Commands,
    page: Option<MenuPageId>,
    surfaces: &Query<(Entity, &Surface)>,
    covers: &Query<(Entity, &WindowCovered)>,
) {
    for (entity, _) in surfaces {
        commands.entity(entity).despawn();
    }
    let want = page.map(identity);
    let mut held = false;
    for (entity, cover) in covers {
        if Some(cover.0) == want {
            held = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    if let (Some(want), false) = (want, held) {
        commands.spawn((
            kuluu_render_core::components::InGameEntity,
            WindowCovered(want),
        ));
    }
}

fn spawn_surface(commands: &mut Commands, key: DrawKey, projection: &MenuProjection) {
    let (mut node, background, border) = chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.left = space::MARGIN.val();
    node.top = space::BELOW_TOP_ROW.val();
    node.width = WINDOW_WIDTH.val();
    node.min_height = HEADING_HEIGHT
        .plus(ROW_HEIGHT.times(VISIBLE_ROWS as f32))
        .plus(TOP_PADDING.times(2.0))
        .val();
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::vertical(TOP_PADDING.val());
    let cursor = key.cursor;
    let total = projection.rows.len();
    let first = key.first;
    let heading = key.heading.clone();
    let count = key.count.clone();
    let empty = key.empty.clone().filter(|_| total == 0);
    let shown: Vec<(usize, MenuRowSelection, VanaboutListRow)> = projection
        .rows
        .iter()
        .zip(&key.rows)
        .enumerate()
        .skip(first)
        .take(VISIBLE_ROWS)
        .map(|(index, (row, view))| {
            let selection = MenuRowSelection {
                projection: projection.key,
                row: row.id,
            };
            (index, selection, view.clone())
        })
        .collect();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            identity(key.projection.page),
            Surface(key),
            CoversCompassClock,
            node,
            background,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|panel| {
            spawn_counted_header(panel, heading, count);
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    height: ROW_HEIGHT.times(VISIBLE_ROWS as f32).val(),
                    ..default()
                })
                .with_children(|rows| {
                    if let Some(empty) = empty {
                        rows.spawn((
                            Text::new(empty),
                            style::text_font(text_size::BODY),
                            style::text_outline(),
                            TextColor(theme::TEXT),
                            list_row_face(),
                            Node {
                                align_self: AlignSelf::Center,
                                ..default()
                            },
                        ));
                    }
                    for (index, selection, row) in shown {
                        spawn_row(rows, index, selection, &row, index == cursor);
                    }
                });
            // The reference track runs the whole window, beside the heading too.
            list_view::spawn_docked_page_scrollbar(panel, GRIP, first, total, VISIBLE_ROWS);
        });
}

/// The heading line of a Quests or Missions list window: the heading, level
/// with the row names, between the page arrows. The reference draws both arrows
/// red at the top of a list that only scrolls down, so neither dims.
pub(super) fn spawn_header(panel: &mut ChildSpawnerCommands, heading: String) {
    spawn_counted_header(panel, heading, None);
}

/// [`spawn_header`] with an optional count in a second column of the line.
fn spawn_counted_header(panel: &mut ChildSpawnerCommands, heading: String, count: Option<String>) {
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            min_height: HEADING_HEIGHT.val(),
            padding: UiRect::horizontal(HEADER_ARROW_INSET.val()),
            ..default()
        })
        .with_children(|header| {
            header
                .spawn(Node {
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|line| {
                    let left = Node {
                        width: NAME_INSET.plus(-HEADER_ARROW_INSET).val(),
                        flex_shrink: 0.0,
                        ..default()
                    };
                    pixel_shape::spawn_page_arrow(line, left, true);
                    let column = match count {
                        Some(_) => Node {
                            width: COUNTED_HEADING_WIDTH.val(),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        None => Node {
                            flex_grow: 1.0,
                            ..default()
                        },
                    };
                    line.spawn((header_text(heading), column));
                    if let Some(count) = count {
                        line.spawn((
                            header_text(count),
                            Node {
                                flex_grow: 1.0,
                                ..default()
                            },
                        ));
                    }
                    pixel_shape::spawn_page_arrow(line, Node::default(), false);
                });
        });
}

/// One text of the header line. The longest area title takes the right
/// padding instead of a second line.
fn header_text(text: String) -> impl Bundle {
    (
        Text::new(text),
        style::text_font(text_size::BODY),
        style::text_outline(),
        TextColor(theme::TEXT),
        list_row_face(),
        TextLayout::no_wrap(),
    )
}

/// The size and ink of the small mark a completed or claimable Records of
/// Eminence record draws.
pub(super) const ROE_DOT_MARK: (Length, Color) = (ORB_SMALL, theme::ROE_DOT);

/// The round mark at the start of a list row or card name. `left` is the
/// edge of a mark `size` wide, centred on a row `row_height` high.
pub(super) fn row_mark(
    left: Length,
    row_height: Length,
    size: Length,
    colour: Color,
) -> impl Bundle {
    (mark_node(left, row_height, size), BackgroundColor(colour))
}

/// The shared row bead where [`row_mark`] would put a mark of its size.
pub(super) fn bead_mark(left: Length, row_height: Length) -> impl Bundle {
    menu_list::bead_in(mark_node(left, row_height, menu_list::BEAD_SIZE))
}

fn mark_node(left: Length, row_height: Length, size: Length) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: left.val(),
        top: row_height.plus(size.times(-1.0)).times(0.5).val(),
        width: size.val(),
        height: size.val(),
        border_radius: BorderRadius::all(Val::Percent(50.0)),
        ..default()
    }
}

/// The left edge of a mark `size` wide, centred in the column of the largest mark.
fn objective_mark_left(size: Length) -> Length {
    ORB_LEFT.plus(ORB_LARGE.plus(size.times(-1.0)).times(0.5))
}

/// The mark of an objective row.
fn objective_mark(size: Length, colour: Color) -> impl Bundle {
    row_mark(objective_mark_left(size), ROW_HEIGHT, size, colour)
}

/// The shared hand pointer beside the cursor row's orb.
fn spawn_cursor_pointer(line: &mut ChildSpawnerCommands) {
    line.spawn((
        MenuCellCursor::Side,
        Node {
            position_type: PositionType::Absolute,
            left: ORB_LEFT.plus(space::GUTTER.times(-1.0)).val(),
            top: ROW_HEIGHT
                .plus(menu_list::FOCUS_BAR_HEIGHT.times(-1.0))
                .times(0.5)
                .val(),
            height: menu_list::FOCUS_BAR_HEIGHT.val(),
            ..default()
        },
    ))
    .with_children(menu_cell_art::spawn_list_pointer_anchor);
}

fn row_name(name: &str, colour: Color) -> impl Bundle {
    (
        Text::new(name),
        style::text_font(text_size::BODY),
        style::text_outline(),
        TextColor(colour),
        list_row_face(),
    )
}

fn spawn_row(
    panel: &mut ChildSpawnerCommands,
    index: usize,
    selection: MenuRowSelection,
    row: &VanaboutListRow,
    selected: bool,
) {
    panel
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                height: ROW_HEIGHT.val(),
                padding: UiRect::left(NAME_INSET.val()),
                ..default()
            },
            Row { index, selection },
            Button,
            Hovered::default(),
        ))
        .with_children(|line| {
            if selected {
                spawn_cursor_pointer(line);
            }
            let Some(progress) = row.progress_text() else {
                if let Some(name) = &row.name {
                    // The reference marks a category row with the quest list's
                    // bead.
                    line.spawn(bead_mark(
                        objective_mark_left(menu_list::BEAD_SIZE),
                        ROW_HEIGHT,
                    ));
                    line.spawn(row_name(name, row.class.text_colour(selected)));
                }
                return;
            };
            let look = row.class.look();
            let (orb_size, orb) = if row.record_dot {
                ROE_DOT_MARK
            } else {
                (look.orb_size, look.orb)
            };
            line.spawn(objective_mark(orb_size, orb));
            line.spawn(row_name(
                &row.name.clone().unwrap_or_default(),
                row.class.text_colour(selected),
            ));
            spawn_gauge(line, progress, row.gauge_fraction(), look.gauge_fill);
        });
}

/// Marks a row's progress gauge.
#[derive(Component)]
struct RowGauge;

/// The gauge centred on the row's lower edge, so it covers no name, with the
/// count drawn over its right end.
fn spawn_gauge(line: &mut ChildSpawnerCommands, progress: String, fraction: f32, fill: Color) {
    line.spawn((
        RowGauge,
        Node {
            position_type: PositionType::Absolute,
            right: GAUGE_RIGHT.val(),
            bottom: GAUGE_HEIGHT.times(-0.5).val(),
            width: GAUGE_WIDTH.val(),
            height: GAUGE_HEIGHT.val(),
            justify_content: JustifyContent::FlexEnd,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(GAUGE_HEIGHT.val()),
            ..default()
        },
        BackgroundColor(GAUGE_TRACK),
    ))
    .with_children(|track| {
        track.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                width: Val::Percent(fraction * 100.0),
                height: Val::Percent(100.0),
                border_radius: BorderRadius::all(GAUGE_HEIGHT.val()),
                ..default()
            },
            BackgroundColor(fill),
        ));
        track.spawn((
            Text::new(progress),
            style::text_font(text_size::SMALL),
            style::text_outline(),
            TextColor(theme::TEXT),
            list_row_face(),
            Node {
                margin: UiRect::right(space::GUTTER.val()),
                ..default()
            },
        ));
    });
}

fn pointer_intents(
    mut releases: MessageReader<PointerRelease>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    pages: Option<Res<QuestsListPages>>,
    rows: Query<&Row>,
    mut pointing: ListHover,
    hovered: Query<(Entity, &Row, &Hovered)>,
    parents: Query<&ChildOf>,
    mut hover: MessageWriter<MenuProviderHovered>,
    mut activate: MessageWriter<MenuRowActivated>,
) {
    let pointed = pointing.take(hovered.iter().map(|(row, _, over)| (row, over.0)));
    let pressed = super::primary_released_rows(&mut releases, &rows, &parents);
    if open_page(mode.as_deref(), dynamic.as_deref(), pages.as_deref()).is_none() {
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

    use crate::hud::menu_navigation::{
        MenuPageContent, MenuPresentation, MenuProviderId, MenuProviderRow, MenuProviders,
        MenuRowAction, MenuRowId, MenuSurface, MenuVerticalPolicy,
    };
    use crate::hud::vanabout_detail::{
        DetailQuestion, DetailState, QuestsDetailOverlayView, VanaboutDetail,
    };
    use kuluu_render_ui::input_mode::MenuStack;

    fn view_row(
        slot: u8,
        name: Option<&str>,
        count: u32,
        required: Option<u32>,
    ) -> VanaboutListRow {
        VanaboutListRow {
            slot,
            id: u16::from(slot),
            name: name.map(str::to_owned),
            count,
            required,
            removable: slot <= 52,
            class: VanaboutRowClass::InLog,
            record_dot: false,
        }
    }

    fn app(rows: Vec<VanaboutListRow>, cursor: usize) -> App {
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("vanabout-list-test");
        providers.register(MenuRoute::Quests, owner).unwrap();
        providers
            .publish_presented(
                MenuRoute::Quests,
                owner,
                VANABOUT_PAGE,
                MenuPageContent {
                    title: "RoE".into(),
                    rows: rows
                        .iter()
                        .map(|row| MenuProviderRow {
                            note: None,
                            id: MenuRowId(u64::from(row.slot)),
                            label: row.name.clone().unwrap_or_default(),
                            help: String::new(),
                            enabled: true,
                            action: MenuRowAction::ReadOnly,
                        })
                        .collect(),
                    vertical: MenuVerticalPolicy::Clamp,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        ..default()
                    },
                },
            )
            .unwrap();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Provided {
            route: MenuRoute::Quests,
            page: VANABOUT_PAGE,
        });
        stack.current_mut().unwrap().cursor = cursor;
        let projection = providers
            .projection(MenuRoute::Quests, VANABOUT_PAGE)
            .cloned();
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(stack))
            .insert_resource(DynamicMenu {
                provider: projection,
                ..default()
            })
            .insert_resource(VanaboutListView { rows })
            .init_resource::<VanaboutWindow>()
            .add_systems(Update, update_surface);
        app
    }

    fn app_with_cursor_at_top() -> App {
        let rows = (43..57)
            .map(|slot| view_row(slot, Some("Row"), 0, Some(1)))
            .collect();
        app(rows, 0)
    }

    fn texts(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect()
    }

    /// The reference detail takes the list's place: no row and no row pointer
    /// shows while it is open, after its prompt closes too.
    #[test]
    fn a_detail_held_over_a_list_page_hides_the_list() {
        let page = MenuPageId(100);
        let rows: Vec<_> = (43..46)
            .map(|slot| view_row(slot, Some("Row"), 0, Some(1)))
            .collect();
        let mut app = app(rows, 1);
        app.insert_resource(VanaboutDetailPresentationAvailable);
        let detail = VanaboutDetail {
            title: "Row".into(),
            description: String::new(),
            count: 0,
            required: 1,
            rewards: String::new(),
            repeatable: false,
            state: DetailState::InLog,
            completed: false,
            has_next_page: false,
            prompt: false,
            question: DetailQuestion::Set,
            hold: 0.0,
            hold_bar: true,
        };
        let held = |list_page| {
            QuestsDetailOverlay(Some(QuestsDetailOverlayView {
                detail: detail.clone(),
                prompt_page: page,
                list_page,
            }))
        };
        let shown = |app: &mut App| app.world_mut().query::<&Row>().iter(app.world()).count();
        app.insert_resource(held(page));
        app.update();
        assert_eq!(shown(&mut app), 3, "a detail held over another page");
        app.insert_resource(held(VANABOUT_PAGE));
        app.update();
        assert_eq!(shown(&mut app), 0);
        assert!(texts(&mut app).is_empty(), "the heading goes with the rows");
        let pointers = app
            .world_mut()
            .query_filtered::<(), With<menu_cell_art::ListMenuPointerAnchor>>()
            .iter(app.world())
            .count();
        assert_eq!(pointers, 0, "no row pointer over the detail");
        app.insert_resource(QuestsDetailOverlay::default());
        app.update();
        assert_eq!(shown(&mut app), 3);
    }

    #[test]
    fn redrawing_the_list_keeps_its_window_open() {
        use crate::hud::window_effect::{
            EffectGhost, WindowEffectPlugin, WindowHeldBack, EFFECT_FRAMES, FRAME_SECONDS,
        };
        let mut app = app_with_cursor_at_top();
        app.add_plugins(WindowEffectPlugin)
            .init_resource::<Time<Real>>();
        let tick = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(std::time::Duration::from_secs_f32(FRAME_SECONDS));
            app.update();
        };
        let held = |app: &mut App| {
            app.world_mut()
                .query_filtered::<(), (With<Surface>, With<WindowHeldBack>)>()
                .iter(app.world())
                .count()
        };
        let ghosts = |app: &mut App| {
            app.world_mut()
                .query::<&EffectGhost>()
                .iter(app.world())
                .count()
        };
        for _ in 0..=EFFECT_FRAMES {
            tick(&mut app);
        }
        assert_eq!((held(&mut app), ghosts(&mut app)), (0, 0));

        let InputMode::Menu(mut stack) = app.world().resource::<InputMode>().clone() else {
            unreachable!()
        };
        stack.current_mut().unwrap().cursor = 1;
        app.insert_resource(InputMode::Menu(stack.clone()));
        tick(&mut app);
        assert_eq!((held(&mut app), ghosts(&mut app)), (0, 0), "cursor move");

        app.world_mut().resource_mut::<VanaboutListView>().rows[0].count = 1;
        tick(&mut app);
        assert_eq!((held(&mut app), ghosts(&mut app)), (0, 0), "data update");

        let surface = app
            .world_mut()
            .query_filtered::<Entity, With<Surface>>()
            .single(app.world())
            .unwrap();
        let mut node = app.world_mut().get_mut::<ComputedNode>(surface).unwrap();
        node.size = Vec2::new(200.0, 100.0);
        node.inverse_scale_factor = 1.0;
        tick(&mut app);
        app.insert_resource(InputMode::Menu(MenuStack::root()));
        tick(&mut app);
        assert_eq!(ghosts(&mut app), 1, "a real close");
        for _ in 0..=EFFECT_FRAMES {
            tick(&mut app);
        }
        app.insert_resource(InputMode::Menu(stack));
        tick(&mut app);
        assert_eq!(held(&mut app), 1, "a real open");
    }

    #[test]
    fn the_gauge_is_clamped_at_full() {
        assert_eq!(view_row(43, Some("A"), 1, Some(4)).gauge_fraction(), 0.25);
        assert_eq!(view_row(44, Some("B"), 2, Some(1)).gauge_fraction(), 1.0);
        assert_eq!(view_row(45, None, 2, None).gauge_fraction(), 0.0);
        assert_eq!(
            view_row(44, Some("B"), 2, Some(1))
                .progress_text()
                .as_deref(),
            Some("2/1")
        );
    }

    #[test]
    fn each_row_draws_its_name_and_progress_and_a_blank_row_draws_nothing() {
        let mut app = app(
            vec![
                view_row(43, Some("Thanks and Come Again! (VB)"), 1, Some(3)),
                view_row(44, None, 1, None),
                view_row(62, Some("Lizard Skins (VBD)"), 0, Some(1)),
            ],
            0,
        );
        app.update();
        assert_eq!(
            texts(&mut app),
            [
                HEADING,
                "Thanks and Come Again! (VB)",
                "1/3",
                "Lizard Skins (VBD)",
                "0/1"
            ]
        );
        assert_eq!(app.world_mut().query::<&Row>().iter(app.world()).count(), 3);
    }

    #[test]
    fn the_row_class_picks_text_orb_and_gauge_colours() {
        let done = VanaboutRowClass::Completable;
        let log = VanaboutRowClass::InLog;
        assert_eq!(done.look().text, TEXT_COMPLETABLE);
        assert_eq!(log.look().text, TEXT_IN_LOG);
        assert_eq!(VanaboutRowClass::Pinned.look(), log.look());
        assert_eq!(done.look().gauge_fill, GAUGE_FILL);
        assert_eq!(log.look().gauge_fill, GAUGE_FILL);
        assert_eq!(VanaboutRowClass::Pinned.look().gauge_fill, GAUGE_FILL);
        assert_eq!(done.look().orb, ORB_COMPLETABLE);
        assert_eq!(log.look().orb, ORB_IN_LOG);
        assert!(done.look().orb_size.pt() < log.look().orb_size.pt());
        assert_eq!(done.text_colour(true), theme::CURSOR_ROW_TEXT);
        assert_eq!(log.text_colour(true), theme::CURSOR_ROW_TEXT);
        assert_eq!(done.text_colour(false), TEXT_COMPLETABLE);
        let category = VanaboutRowClass::Category;
        assert_eq!(category.text_colour(false), theme::TEXT);
        assert_eq!(category.text_colour(true), theme::CURSOR_ROW_TEXT);
        assert_eq!(category.look().orb, log.look().orb);
        assert_eq!(category.look().orb_size, log.look().orb_size);
    }

    #[test]
    fn after_wrapping_to_the_last_row_up_walks_the_cursor_inside_a_fixed_window() {
        // Up on row 0 wraps to row 13 of 14: the window shows rows 6-13.
        let first = first_visible_row(0, 13, 14);
        assert_eq!(first, 6);
        // Further Up keeps the window until the cursor passes its top row.
        assert_eq!(first_visible_row(first, 12, 14), 6);
        assert_eq!(first_visible_row(first, 6, 14), 6);
        assert_eq!(first_visible_row(6, 5, 14), 5);
        // Down wrapping to row 0 jumps the window back to the top.
        assert_eq!(first_visible_row(6, 0, 14), 0);
    }

    #[test]
    fn eight_rows_show_and_the_list_scrolls_on_the_ninth() {
        assert_eq!(VISIBLE_ROWS, 8);
        assert_eq!(first_visible_row(0, 0, 14), 0);
        assert_eq!(
            first_visible_row(0, 7, 14),
            0,
            "the cursor reaches row 8 first"
        );
        assert_eq!(first_visible_row(0, 8, 14), 1);
        assert_eq!(first_visible_row(0, 13, 14), 6);
        assert_eq!(first_visible_row(0, 3, 5), 0);
        let rows = (43..57)
            .map(|slot| view_row(slot, Some("Row"), 0, Some(1)))
            .collect();
        let mut app = app(rows, 13);
        app.update();
        let shown: Vec<usize> = app
            .world_mut()
            .query::<&Row>()
            .iter(app.world())
            .map(|row| row.index)
            .collect();
        assert_eq!(shown.len(), VISIBLE_ROWS);
        assert!(shown.contains(&13) && shown.contains(&6) && !shown.contains(&5));
        let mut app = app_with_cursor_at_top();
        app.update();
        let shown = app.world_mut().query::<&Row>().iter(app.world()).count();
        assert_eq!(shown, VISIBLE_ROWS, "no clipped extra row is spawned");
    }

    #[test]
    fn a_partial_gauge_fill_is_pink_on_every_class_and_the_track_differs() {
        for class in [
            VanaboutRowClass::Completable,
            VanaboutRowClass::Pinned,
            VanaboutRowClass::InLog,
        ] {
            assert_eq!(class.look().gauge_fill, rgb8(255, 175, 215));
        }
        assert_ne!(GAUGE_TRACK, GAUGE_FILL);
        assert_eq!(
            view_row(43, Some("A"), 6, Some(1000)).gauge_fraction(),
            0.006
        );
    }

    /// A page from [`QuestsListPages`] draws its heading, its empty text and
    /// a name-only row for a row without progress.
    #[test]
    fn a_listed_page_draws_its_heading_empty_text_and_name_only_rows() {
        let page = MenuPageId(6);
        let mut app = app(Vec::new(), 0);
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("roe-list-test");
        providers.register(MenuRoute::Quests, owner).unwrap();
        let publish = |providers: &mut MenuProviders, labels: &[&str]| {
            let rows = labels
                .iter()
                .enumerate()
                .map(|(index, label)| MenuProviderRow {
                    note: None,
                    id: MenuRowId(index as u64),
                    label: (*label).into(),
                    help: String::new(),
                    enabled: true,
                    action: MenuRowAction::ReadOnly,
                })
                .collect();
            let content = MenuPageContent {
                title: "RoE".into(),
                rows,
                vertical: MenuVerticalPolicy::Wrap,
                presentation: MenuPresentation {
                    surface: MenuSurface::FeatureOwned,
                    ..default()
                },
            };
            providers
                .publish_presented(MenuRoute::Quests, owner, page, content)
                .unwrap();
            providers.projection(MenuRoute::Quests, page).cloned()
        };
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Provided {
            route: MenuRoute::Quests,
            page,
        });
        app.insert_resource(InputMode::Menu(stack));
        app.insert_resource(DynamicMenu {
            provider: publish(&mut providers, &[]),
            ..default()
        });
        app.insert_resource(QuestsListPages(vec![(
            page,
            QuestsListPage {
                heading: "Current 0/30".into(),
                count: None,
                rows: Vec::new(),
                empty: Some("No current objectives.".into()),
            },
        )]));
        app.update();
        let drawn = texts(&mut app);
        assert!(drawn.contains(&"Current 0/30".to_owned()));
        assert!(drawn.contains(&"No current objectives.".to_owned()));
        assert!(!drawn.contains(&HEADING.to_owned()));

        app.insert_resource(DynamicMenu {
            provider: publish(&mut providers, &["Tutorial"]),
            ..default()
        });
        app.insert_resource(QuestsListPages(vec![(
            page,
            QuestsListPage {
                heading: "Objective List".into(),
                count: None,
                rows: vec![view_row(0, Some("Tutorial"), 0, None)],
                empty: None,
            },
        )]));
        app.update();
        let drawn = texts(&mut app);
        assert!(drawn.contains(&"Tutorial".to_owned()));
        assert!(drawn.iter().all(|text| !text.contains('/')), "{drawn:?}");
    }

    #[test]
    fn the_list_window_text_takes_the_proportional_list_face() {
        use crate::hud::typography::ProportionalFace;
        use bevy::text::LetterSpacing;
        let mut app = app(
            vec![view_row(43, Some("Lizard Skins (VBD)"), 0, Some(1))],
            0,
        );
        app.update();
        let world = app.world_mut();
        let drawn: Vec<_> = world
            .query::<(&Text, Has<ProportionalFace>, Option<&LetterSpacing>)>()
            .iter(world)
            .collect();
        assert_eq!(drawn.len(), 3, "heading, name and count");
        for (text, proportional, spacing) in drawn {
            assert!(proportional, "{}", text.0);
            assert!(
                matches!(spacing, Some(LetterSpacing::Px(px)) if *px == style::text_size::LIST_ROW_TRACKING_PX),
                "{}",
                text.0
            );
        }
    }

    #[test]
    fn a_heading_count_starts_at_the_middle_of_the_window() {
        let page = MenuPageId(6);
        let mut app = app(Vec::new(), 0);
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("roe-count-test");
        providers.register(MenuRoute::Quests, owner).unwrap();
        providers
            .publish_presented(
                MenuRoute::Quests,
                owner,
                page,
                MenuPageContent {
                    title: "RoE".into(),
                    rows: Vec::new(),
                    vertical: MenuVerticalPolicy::Wrap,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        ..default()
                    },
                },
            )
            .unwrap();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Provided {
            route: MenuRoute::Quests,
            page,
        });
        app.insert_resource(InputMode::Menu(stack));
        app.insert_resource(DynamicMenu {
            provider: providers.projection(MenuRoute::Quests, page).cloned(),
            ..default()
        });
        app.insert_resource(QuestsListPages(vec![(
            page,
            QuestsListPage {
                heading: "Current".into(),
                count: Some("0/30".into()),
                rows: Vec::new(),
                empty: None,
            },
        )]));
        app.update();
        let world = app.world_mut();
        let cells: Vec<(String, Node, Entity)> = world
            .query::<(&Text, &Node, &ChildOf)>()
            .iter(world)
            .map(|(text, node, parent)| (text.0.clone(), node.clone(), parent.parent()))
            .collect();
        let find = |label: &str| {
            cells
                .iter()
                .find(|(text, ..)| text == label)
                .expect("the header text is drawn")
        };
        let (_, heading, line) = find("Current");
        assert_eq!(find("0/30").2, *line, "one line");
        assert_eq!(
            heading.width,
            WINDOW_WIDTH.times(0.5).plus(NAME_INSET.times(-1.0)).val()
        );
        assert_eq!(heading.flex_shrink, 0.0);
    }

    #[test]
    fn a_row_with_a_name_and_no_progress_takes_the_row_bead() {
        let mut app = app(
            vec![
                view_row(43, Some("Tutorial"), 0, None),
                view_row(44, None, 0, None),
            ],
            1,
        );
        app.update();
        let world = app.world_mut();
        let marks: Vec<_> = world
            .query_filtered::<&Node, With<menu_list::RowBead>>()
            .iter(world)
            .map(|node| (node.width, node.height))
            .collect();
        let size = menu_list::BEAD_SIZE.val();
        assert_eq!(marks, [(size, size)]);
    }

    /// Mark size follows completion in the reference lists: a completed or
    /// claimable record draws the small tan dot whatever its row class is
    /// (docs/ui-open-questions-reference-implement-084c-w443-20261225.json).
    #[test]
    fn a_record_dot_row_draws_the_small_tan_dot_and_others_keep_their_class_mark() {
        for class in [VanaboutRowClass::InLog, VanaboutRowClass::Completable] {
            for record_dot in [false, true] {
                let mut row = view_row(43, Some("Row"), 0, Some(1));
                row.class = class;
                row.record_dot = record_dot;
                let mut app = app(vec![row], 0);
                app.update();
                let look = class.look();
                let (size, colour) = if record_dot {
                    ROE_DOT_MARK
                } else {
                    (look.orb_size, look.orb)
                };
                let world = app.world_mut();
                let marks: Vec<_> = world
                    .query::<(&Node, &BackgroundColor)>()
                    .iter(world)
                    .filter(|(node, _)| node.border_radius == BorderRadius::all(Val::Percent(50.0)))
                    .map(|(node, fill)| (node.width, fill.0))
                    .collect();
                assert_eq!(marks, [(size.val(), colour)], "{class:?} {record_dot}");
            }
        }
    }

    #[test]
    fn an_open_detail_replaces_the_vanabout_list() {
        use super::super::vanabout_detail::{DetailQuestion, DetailState, VanaboutDetail};
        let mut app = app_with_cursor_at_top();
        app.init_resource::<VanaboutDetailView>();
        app.update();
        assert!(!texts(&mut app).is_empty());
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = Some(VanaboutDetail {
            title: "Domain Invasion (VBD)".into(),
            description: String::new(),
            count: 1,
            required: 80,
            rewards: String::new(),
            state: DetailState::Plain,
            completed: false,
            repeatable: false,
            has_next_page: false,
            prompt: false,
            question: DetailQuestion::Remove,
            hold: 0.0,
            hold_bar: true,
        });
        app.update();
        assert!(texts(&mut app).is_empty());
        app.world_mut().resource_mut::<VanaboutDetailView>().0 = None;
        app.update();
        assert!(!texts(&mut app).is_empty());
    }

    #[test]
    fn the_surface_is_removed_when_the_page_closes() {
        let mut app = app(
            vec![view_row(62, Some("Lizard Skins (VBD)"), 0, Some(1))],
            0,
        );
        app.update();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert!(texts(&mut app).is_empty());
    }

    #[test]
    fn the_cursor_row_takes_the_shared_hand_pointer() {
        let mut app = app_with_cursor_at_top();
        app.update();
        let world = app.world_mut();
        let cells: Vec<(MenuCellCursor, Entity)> = world
            .query::<(&MenuCellCursor, &ChildOf)>()
            .iter(world)
            .map(|(cursor, parent)| (*cursor, parent.parent()))
            .collect();
        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].0, MenuCellCursor::Side);
        assert_eq!(world.get::<Row>(cells[0].1).unwrap().index, 0);
        assert_eq!(
            world
                .query_filtered::<(), With<menu_cell_art::ListMenuPointerAnchor>>()
                .iter(world)
                .count(),
            1
        );
    }

    #[test]
    fn each_gauge_sits_on_the_lower_edge_of_its_row() {
        let mut app = app_with_cursor_at_top();
        app.update();
        let world = app.world_mut();
        let gauges: Vec<Node> = world
            .query_filtered::<&Node, With<RowGauge>>()
            .iter(world)
            .cloned()
            .collect();
        assert_eq!(gauges.len(), VISIBLE_ROWS);
        for node in gauges {
            assert_eq!(node.top, Val::Auto, "not centred over the name");
            assert_eq!(node.bottom, GAUGE_HEIGHT.times(-0.5).val());
        }
    }

    #[test]
    fn the_header_draws_the_shared_page_arrows() {
        let mut app = app_with_cursor_at_top();
        app.update();
        let world = app.world_mut();
        let mut sides: Vec<bool> = world
            .query::<&pixel_shape::PageArrow>()
            .iter(world)
            .map(|arrow| arrow.points_left)
            .collect();
        sides.sort_unstable();
        assert_eq!(sides, [false, true]);
    }

    #[test]
    fn the_heading_starts_level_with_the_row_names_after_the_left_arrow() {
        let mut app = app_with_cursor_at_top();
        app.update();
        let world = app.world_mut();
        let (node, line) = world
            .query::<(&Text, &Node, &ChildOf)>()
            .iter(world)
            .find(|(text, ..)| text.0 == HEADING)
            .map(|(_, node, parent)| (node.clone(), parent.parent()))
            .expect("the heading is drawn");
        assert_eq!(node.align_self, AlignSelf::Auto, "not centred");
        assert_eq!(node.margin, UiRect::DEFAULT);
        assert_eq!(node.flex_grow, 1.0);

        let left = world.get::<Children>(line).expect("the heading line")[0];
        assert!(world
            .get::<pixel_shape::PageArrow>(left)
            .is_some_and(|arrow| arrow.points_left));
        let header = world.get::<ChildOf>(line).expect("the header").parent();
        assert_eq!(
            world.get::<Node>(header).unwrap().padding,
            UiRect::horizontal(HEADER_ARROW_INSET.val())
        );
        assert_eq!(
            world.get::<Node>(left).unwrap().width,
            NAME_INSET.plus(-HEADER_ARROW_INSET).val()
        );
    }

    #[test]
    fn a_scroll_bar_runs_the_whole_window_in_the_shared_dock() {
        let mut app = app_with_cursor_at_top();
        app.update();
        let thumb = list_view::list_bar_colors().1;
        assert_eq!(
            list_view::drawn_bar_width(app.world_mut(), thumb),
            Some(space::SCROLL_BAR_WIDTH.val())
        );
        let world = app.world_mut();
        let grip = world
            .query_filtered::<Entity, With<ScrollGripKey>>()
            .single(world)
            .unwrap();
        let track = world.get::<ChildOf>(grip).unwrap().parent();
        let dock = world.get::<ChildOf>(track).unwrap().parent();
        let want = list_view::scrollbar_dock().1;
        let node = world.get::<Node>(dock).unwrap();
        assert_eq!(
            (node.position_type, node.top, node.bottom, node.right),
            (want.position_type, want.top, want.bottom, want.right)
        );
        let window = world.get::<ChildOf>(dock).unwrap().parent();
        assert!(world.get::<Surface>(window).is_some());
    }
}
