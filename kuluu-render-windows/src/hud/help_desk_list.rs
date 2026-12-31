//! The lists the Help Desk opens below its entry page: the Adventuring Primer
//! topics and entries, the support requests and the Config menu.
//!
//! The Help Desk owner publishes each page through the shared provider
//! projection and describes its drawing in [`HelpDeskListPages`]. This plugin
//! draws the framed list that replaces the Commands window, compass and clock
//! while a page is open, and turns pointer releases into row activation. Rows
//! keep their provider identity, so a stale projection cannot activate.

use crate::hud::list_hover::ListHover;
use std::collections::BTreeMap;

use bevy::ecs::system::SystemParam;
use bevy::picking::{events::PointerRelease, hover::Hovered};
use bevy::prelude::*;
use bevy::text::RemSize;
use bevy::ui::{ComputedNode, ScrollPosition, UiGlobalTransform, UiSystems};
use bevy::ui_widgets::Button;

use super::help_desk::HelpDeskArt;
use super::help_desk_page::PrimerPageView;
use super::item_screen::CoversCompassClock;
use super::layout::{HudPlace, HudRegion};
use super::list_page_turn::{self, ListPageTurn};
use super::list_view::{ScrollGripDrag, ScrollGripKey, ScrollStep};
use super::menu::{DynamicMenu, MenuRowActivated};
use super::menu_navigation::{
    MenuNavigationSet, MenuPageId, MenuProjection, MenuProjectionKey, MenuProviderHovered,
    MenuRoute, MenuRowSelection,
};
use super::style::{space, text_size, theme, Length};
use super::HudCursorArt;
use super::{chrome, list_view, menu_list, style};
use crate::hud::window_effect::WindowIdentity;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::pointer_marks::ScrollGrip;
use kuluu_render_ui::row_budget::{BudgetFixed, RowBudget};
use kuluu_render_ui::ui_element_atlas::spawn_element_quads;
use kuluu_render_ui::ui_layout::HudLayoutSet;

/// The arrows at both ends of an entry list's header.
const HEADER_ARROW: Color = Color::Srgba(Srgba::new(0.85, 0.25, 0.25, 1.0));

const WINDOW_WIDTH: Length = Length::points(366.0);
const WINDOW_HEIGHT: Length = Length::points(248.0);
const ARROW_INSET: Length = Length::points(16.0);
/// Where the hand's tip rests, measured from the window's left edge.
const HAND_TIP: Length = Length::points(34.0);

/// The measured spacing of one kind of list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ListLayout {
    /// The Primer topics: six rows of one line.
    Topics,
    /// A topic's entries under their header: eight rows in view.
    Entries,
    /// Support requests: rows that wrap onto further lines, scrolled within
    /// the fixed window when the page is longer than it.
    Wrapped,
    /// The Config menu: three rows under a left-aligned title, then a notice
    /// paragraph that clips at the window's bottom.
    Config,
}

struct Metrics {
    top_padding: Length,
    row_min_height: Length,
    row_gap: Length,
    label_indent: Length,
    bullet_left: Length,
    visible: usize,
}

impl ListLayout {
    fn metrics(self) -> Metrics {
        match self {
            Self::Topics => Metrics {
                top_padding: Length::points(25.0),
                row_min_height: Length::points(27.0),
                row_gap: Length::points(0.0),
                label_indent: Length::points(55.0),
                bullet_left: Length::points(42.0),
                visible: usize::MAX,
            },
            Self::Entries => Metrics {
                top_padding: Length::points(10.0),
                row_min_height: Length::points(23.0),
                row_gap: Length::points(0.0),
                label_indent: Length::points(55.0),
                bullet_left: Length::points(42.0),
                visible: 8,
            },
            Self::Wrapped => Metrics {
                top_padding: Length::points(5.0),
                row_min_height: Length::points(15.0),
                row_gap: Length::points(9.0),
                label_indent: Length::points(28.0),
                bullet_left: Length::points(12.0),
                visible: usize::MAX,
            },
            Self::Config => Metrics {
                top_padding: Length::points(10.0),
                row_min_height: Length::points(23.0),
                row_gap: Length::points(0.0),
                label_indent: Length::points(28.0),
                bullet_left: Length::points(12.0),
                visible: usize::MAX,
            },
        }
    }
}

/// What the owner says about drawing one page.
#[derive(Debug, Clone, PartialEq)]
pub struct HelpDeskListPage {
    pub layout: ListLayout,
    /// A title across the top with arrows at both ends.
    pub header: Option<String>,
    /// A paragraph above the rows.
    pub intro: Option<String>,
    /// A paragraph below the rows.
    pub notice: Option<String>,
    /// Whether each row draws a bullet. A row past the end draws one.
    pub bullets: Vec<bool>,
}

/// The drawing of every page of the Help Desk route below the entry page.
#[derive(Resource, Default)]
pub struct HelpDeskListPages(BTreeMap<MenuPageId, HelpDeskListPage>);

impl HelpDeskListPages {
    pub fn set(&mut self, page: MenuPageId, drawing: HelpDeskListPage) {
        if self.0.get(&page) != Some(&drawing) {
            self.0.insert(page, drawing);
        }
    }

    pub fn clear(&mut self) {
        if !self.0.is_empty() {
            self.0.clear();
        }
    }
}

#[derive(Component)]
struct Surface {
    epoch: u64,
    key: DrawKey,
}

#[derive(Clone, PartialEq, Eq)]
struct DrawKey {
    projection: MenuProjectionKey,
    cursor: usize,
    start: usize,
    visible: usize,
}

#[derive(Component)]
struct Row {
    index: usize,
    selection: MenuRowSelection,
}

#[derive(Component)]
struct HandFrame(usize);

const GRIP: ScrollGripKey = ScrollGripKey("help-desk");

/// Pages the list while its scroll grip is held; the cursor keeps its drawn row.
fn drag_grip(
    mut mode: ResMut<InputMode>,
    mut drag: ResMut<ScrollGripDrag>,
    mut window: ResMut<ListWindow>,
    dynamic: Option<Res<DynamicMenu>>,
    pages: Res<HelpDeskListPages>,
    budgets: Query<&RowBudget, With<Surface>>,
) {
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    let Some(level) = stack.current_mut() else {
        return;
    };
    let MenuKind::Provided { page, .. } = level.kind else {
        return;
    };
    let Some(visible) = pages
        .0
        .get(&page)
        .map(|drawing| drawing.layout.metrics().visible)
        // A page that shows every row leaves the wheel to [`scroll_wrapped`].
        .filter(|&full| full != usize::MAX)
        .map(|full| budgets.single().map_or(full, RowBudget::visible))
        .filter(|_| window.page == Some(page))
    else {
        return;
    };
    let Some(projection) = dynamic
        .as_deref()
        .and_then(|dynamic| dynamic.provider_projection(level.kind))
    else {
        return;
    };
    if let Some((start, cursor)) = drag.page_for(
        GRIP,
        window.start,
        level.cursor,
        projection.rows.len(),
        visible,
    ) {
        window.start = start;
        level.cursor = cursor;
        mode.set_changed();
    }
}

/// Turns a paged list; the wrapped pages show every row and take no turn.
fn turn_page(
    mut turns: MessageReader<ListPageTurn>,
    mut mode: ResMut<InputMode>,
    mut window: ResMut<ListWindow>,
    dynamic: Option<Res<DynamicMenu>>,
    pages: Res<HelpDeskListPages>,
    budgets: Query<&RowBudget, With<Surface>>,
) {
    if turns.is_empty() {
        return;
    }
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        turns.clear();
        return;
    };
    let list = stack.current_mut().and_then(|level| {
        let MenuKind::Provided { page, .. } = level.kind else {
            return None;
        };
        let full = pages.0.get(&page)?.layout.metrics().visible;
        let projection = dynamic.as_deref()?.provider_projection(level.kind)?;
        (window.page == Some(page) && full != usize::MAX).then_some((
            level,
            projection.rows.len(),
            full,
        ))
    });
    let Some((level, total, full)) = list else {
        turns.clear();
        return;
    };
    let visible = budgets.single().map_or(full, RowBudget::visible);
    if list_page_turn::apply(
        &mut turns,
        &mut window.start,
        &mut level.cursor,
        total,
        visible,
    ) {
        mode.set_changed();
    }
}

/// The first row in view; it follows the cursor and resets with the page. A
/// wrapped page keeps a scroll offset in logical pixels instead, which follows the
/// cursor only when the cursor moves.
#[derive(Resource, Default)]
struct ListWindow {
    page: Option<MenuPageId>,
    start: usize,
    scroll: f32,
    /// The page's content and cursor that the offset followed last.
    followed: Option<(MenuProjectionKey, usize)>,
}

impl ListWindow {
    /// Whether the offset of a wrapped page goes to the cursor `cursor` of `projection` now. A
    /// page that opens on its first row stays at its top, so a long answer is read from there.
    fn follows(&mut self, projection: MenuProjectionKey, cursor: usize) -> Option<Follow> {
        if self.followed == Some((projection, cursor)) {
            return None;
        }
        let opened = self.followed.is_none_or(|(shown, _)| shown != projection);
        self.followed = Some((projection, cursor));
        Some(if opened && cursor == 0 {
            Follow::Top
        } else {
            Follow::Cursor
        })
    }
}

/// Where a wrapped page goes when it follows its cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Follow {
    Top,
    Cursor,
}

/// The scrolled area of a wrapped page.
#[derive(Component)]
struct Viewport;

#[derive(Component)]
struct SelectedRow;

#[derive(Component)]
struct ScrollTrack;

#[derive(Component)]
struct ScrollThumb;

pub struct HelpDeskListPlugin;

impl Plugin for HelpDeskListPlugin {
    fn build(&self, app: &mut App) {
        list_view::add_scroll_grip(app);
        app.init_resource::<HelpDeskListPages>()
            .init_resource::<ListWindow>()
            .init_resource::<HelpDeskArt>()
            .add_message::<PointerRelease>()
            .add_message::<MenuRowActivated>()
            .add_message::<MenuProviderHovered>()
            .add_message::<ListPageTurn>()
            .add_systems(Update, pointer_intents.in_set(MenuNavigationSet::Pointer))
            .add_systems(
                Update,
                (drag_grip, turn_page)
                    .run_if(resource_exists::<InputMode>)
                    .before(MenuNavigationSet::Presentation),
            )
            .add_systems(PostUpdate, scroll_wrapped.after(UiSystems::Layout))
            .add_systems(
                Update,
                (
                    // A redraw despawns the old window before the layout can queue a move
                    // for it, and the layout places the new one before it is measured.
                    update_surface.before(HudLayoutSet),
                    animate_hand,
                )
                    .chain()
                    .after(MenuNavigationSet::Presentation)
                    .before(chrome::apply_panel_chrome),
            );
    }
}

/// What decides whether a list page is open.
#[derive(SystemParam)]
struct OpenList<'w> {
    mode: Option<Res<'w, InputMode>>,
    dynamic: Option<Res<'w, DynamicMenu>>,
    pages: Res<'w, HelpDeskListPages>,
    page_view: Option<Res<'w, PrimerPageView>>,
}

impl OpenList<'_> {
    /// The open list page, its cursor, projection and drawing.
    fn current(&self) -> Option<(MenuPageId, usize, &MenuProjection, HelpDeskListPage)> {
        if self
            .page_view
            .as_deref()
            .is_some_and(PrimerPageView::is_open)
        {
            return None;
        }
        let InputMode::Menu(stack) = self.mode.as_deref()? else {
            return None;
        };
        let level = stack.current()?;
        let MenuKind::Provided { route, page } = level.kind else {
            return None;
        };
        if route != MenuRoute::HelpDesk || page == MenuPageId::ROOT {
            return None;
        }
        let projection = self.dynamic.as_deref()?.provider_projection(level.kind)?;
        let drawing = self.pages.0.get(&page)?.clone();
        Some((page, level.cursor, projection, drawing))
    }
}

fn follow(window: &mut ListWindow, page: MenuPageId, cursor: usize, visible: usize, total: usize) {
    if window.page != Some(page) {
        window.page = Some(page);
        window.start = 0;
        window.scroll = 0.0;
    }
    if cursor < window.start {
        window.start = cursor;
    } else if visible != usize::MAX && cursor >= window.start + visible {
        window.start = cursor + 1 - visible;
    }
    if visible != usize::MAX {
        window.start = window.start.min(total.saturating_sub(visible));
    }
}

fn update_surface(
    mut commands: Commands,
    art: Res<HelpDeskArt>,
    list: OpenList,
    mut window: ResMut<ListWindow>,
    surfaces: Query<(Entity, &Surface, Option<&RowBudget>)>,
) {
    let open = list.current();
    let (Some((page, cursor, projection, drawing)), true) = (open, art.drawable()) else {
        for (entity, ..) in &surfaces {
            commands.entity(entity).despawn();
        }
        window.followed = None;
        return;
    };
    let mut metrics = drawing.layout.metrics();
    // Only a paged layout has a row budget; it outlives each redraw.
    let budget = (metrics.visible != usize::MAX).then(|| {
        surfaces
            .iter()
            .find_map(|(.., budget)| budget.copied())
            .unwrap_or_else(|| RowBudget::new(metrics.visible, metrics.row_min_height.pt()))
    });
    let full = metrics.visible;
    if let Some(budget) = &budget {
        metrics.visible = budget.visible();
    }
    let total = projection.rows.len();
    let cursor = cursor.min(total.saturating_sub(1));
    follow(&mut window, page, cursor, metrics.visible, total);
    let key = DrawKey {
        projection: projection.key,
        cursor,
        start: window.start,
        visible: metrics.visible,
    };
    if surfaces
        .iter()
        .any(|(_, surface, _)| surface.epoch == art.epoch && surface.key == key)
    {
        return;
    }
    for (entity, ..) in &surfaces {
        commands.entity(entity).despawn();
    }
    spawn_surface(
        &mut commands,
        &art,
        art.epoch,
        window.scroll,
        key,
        projection,
        &drawing,
        &metrics,
        budget.map(|budget| (budget, full)),
    );
}

fn spawn_surface(
    commands: &mut Commands,
    art: &HelpDeskArt,
    epoch: u64,
    scroll: f32,
    key: DrawKey,
    projection: &MenuProjection,
    drawing: &HelpDeskListPage,
    metrics: &Metrics,
    budget: Option<(RowBudget, usize)>,
) {
    let (mut node, background, border) = chrome::menu_frame();
    let identity = WindowIdentity::page(
        "help-desk-list",
        key.projection.route,
        key.projection.page.0,
    );
    node.width = WINDOW_WIDTH.val();
    // A cut list takes the height of what it draws.
    node.height = if budget.is_some_and(|(_, full)| metrics.visible < full) {
        Val::Auto
    } else {
        WINDOW_HEIGHT.val()
    };
    node.flex_direction = FlexDirection::Column;
    let wrapped = drawing.layout == ListLayout::Wrapped;
    node.padding = UiRect::top(if wrapped {
        Val::ZERO
    } else {
        metrics.top_padding.val()
    });
    if matches!(drawing.layout, ListLayout::Entries | ListLayout::Config) {
        // Eight entry rows and the Config rows fit the window without the
        // frame's row gap.
        node.row_gap = Val::ZERO;
    }
    node.overflow = Overflow::clip();
    let total = projection.rows.len();
    let end = if metrics.visible == usize::MAX {
        total
    } else {
        (key.start + metrics.visible).min(total)
    };
    let scrolls = metrics.visible != usize::MAX && total > metrics.visible;
    let (cursor, start) = (key.cursor, key.start);
    let spawn_content = |panel: &mut ChildSpawnerCommands| {
        if let Some(header) = &drawing.header {
            spawn_header(panel, header, drawing.layout == ListLayout::Config);
        }
        if let Some(intro) = &drawing.intro {
            panel.spawn((
                BudgetFixed(16.0),
                Text::new(intro.clone()),
                style::text_font(text_size::BODY),
                style::text_outline(),
                TextColor(theme::TEXT),
                Node {
                    margin: UiRect::axes(
                        metrics.bullet_left.val(),
                        Length::points(if wrapped { 4.0 } else { 8.0 }).val(),
                    ),
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
        }
        for (index, row) in projection
            .rows
            .iter()
            .enumerate()
            .skip(start)
            .take(end - start)
        {
            let selected = index == cursor;
            let bullet = drawing.bullets.get(index).copied().unwrap_or(true);
            let set_apart = !bullet
                && index
                    .checked_sub(1)
                    .is_some_and(|before| drawing.bullets.get(before).copied().unwrap_or(true));
            let mut entry = panel.spawn((
                Row {
                    index,
                    selection: MenuRowSelection {
                        projection: projection.key,
                        row: row.id,
                    },
                },
                Button,
                Hovered::default(),
                Node {
                    flex_direction: FlexDirection::Row,
                    flex_shrink: 0.0,
                    align_items: AlignItems::Center,
                    min_height: metrics.row_min_height.val(),
                    margin: UiRect {
                        // A command row is set apart from the list by a blank line.
                        top: if set_apart && drawing.layout == ListLayout::Wrapped {
                            metrics.row_min_height.plus(metrics.row_gap).val()
                        } else {
                            Val::ZERO
                        },
                        bottom: metrics.row_gap.val(),
                        ..default()
                    },
                    padding: UiRect::right(
                        (space::SCROLL_BAR_WIDTH.plus(Length::points(8.0))).val(),
                    ),
                    ..default()
                },
            ));
            if selected {
                entry.insert(SelectedRow);
            }
            entry.with_children(|line| {
                // The bullet and its margin come out of the label indent, so
                // labels stay level with and without one.
                let label_margin = if bullet {
                    line.spawn(menu_list::bead(UiRect::left(metrics.bullet_left.val())));
                    metrics
                        .label_indent
                        .plus(-metrics.bullet_left.plus(menu_list::BEAD_SIZE))
                } else {
                    metrics.label_indent
                };
                line.spawn((
                    Text::new(row.label.clone()),
                    style::text_font(text_size::BODY),
                    style::text_outline(),
                    TextColor(if selected {
                        theme::CURSOR_ROW_TEXT
                    } else if row.enabled {
                        theme::TEXT
                    } else {
                        theme::MUTED
                    }),
                    Node {
                        margin: UiRect::left(label_margin.val()),
                        flex_basis: Val::ZERO,
                        flex_grow: 1.0,
                        ..default()
                    },
                ));
                if selected {
                    spawn_hand(line, art);
                }
            });
        }
        if let Some(notice) = &drawing.notice {
            panel.spawn((
                BudgetFixed(4.0),
                Text::new(notice.clone()),
                style::text_font(text_size::BODY),
                style::text_outline(),
                TextColor(theme::TEXT),
                Node {
                    flex_shrink: 0.0,
                    margin: UiRect {
                        left: metrics.label_indent.val(),
                        right: Length::points(12.0).val(),
                        top: Length::points(4.0).val(),
                        ..default()
                    },
                    ..default()
                },
            ));
        }
    };
    let mut surface = commands.spawn((
        kuluu_render_core::components::InGameEntity,
        identity,
        Surface { epoch, key },
        CoversCompassClock,
        HudPlace::at(HudRegion::LeftStack),
        node,
        background,
        border,
        GlobalZIndex(style::WINDOW_Z),
    ));
    if let Some((budget, _)) = budget {
        surface.insert(budget);
    }
    surface.with_children(|panel| {
        if !wrapped {
            spawn_content(panel);
        } else {
            panel
                .spawn((
                    Viewport,
                    Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.0,
                        min_height: Val::ZERO,
                        padding: UiRect::top(metrics.top_padding.val()),
                        overflow: Overflow::scroll_y(),
                        ..default()
                    },
                    ScrollPosition(Vec2::new(0.0, scroll)),
                ))
                .with_children(spawn_content);
            spawn_wrapped_scrollbar(panel);
        }
        if scrolls {
            list_view::spawn_page_scrollbar(
                panel,
                scrollbar_track(),
                list_view::list_bar_colors(),
                GRIP,
                start,
                total,
                end - start,
            );
        }
    });
}

/// The bar of a wrapped page, shown by [`scroll_wrapped`] once the page's
/// height is known.
fn spawn_wrapped_scrollbar(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            ScrollTrack,
            Node {
                display: Display::None,
                ..scrollbar_track()
            },
            BackgroundColor(list_view::list_bar_colors().0),
        ))
        .with_children(|track| {
            track.spawn((
                ScrollThumb,
                GRIP,
                ScrollGrip,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(list_view::list_bar_colors().1),
            ));
        });
}

fn scrollbar_track() -> Node {
    Node {
        position_type: PositionType::Absolute,
        right: Length::points(2.0).val(),
        top: Length::points(2.0).val(),
        bottom: Length::points(2.0).val(),
        width: space::SCROLL_BAR_WIDTH.val(),
        ..default()
    }
}

/// Where a wrapped page's scroll offset goes so the selected row stays in
/// view with one row of the page below it. All lengths share one unit; `top`
/// and `bottom` are measured from the window's top at the current offset.
fn scroll_for(offset: f32, top: f32, bottom: f32, pitch: f32, view: f32, content: f32) -> f32 {
    let wanted = if bottom + pitch > view {
        offset + bottom + pitch - view
    } else if top < 0.0 {
        offset + top
    } else {
        offset
    };
    wanted.clamp(0.0, (content - view).max(0.0))
}

fn scroll_wrapped(
    mut window: ResMut<ListWindow>,
    mut drag: ResMut<ScrollGripDrag>,
    mut turns: MessageReader<ListPageTurn>,
    rem: Option<Res<RemSize>>,
    surfaces: Query<&Surface>,
    mut viewports: Query<(&ComputedNode, &UiGlobalTransform, &mut ScrollPosition), With<Viewport>>,
    selected: Query<(&ComputedNode, &UiGlobalTransform), With<SelectedRow>>,
    rows: Query<&ComputedNode, With<Row>>,
    mut tracks: Query<&mut Node, (With<ScrollTrack>, Without<ScrollThumb>)>,
    mut thumbs: Query<&mut Node, With<ScrollThumb>>,
) {
    let Ok((view_node, view_at, mut position)) = viewports.single_mut() else {
        turns.clear();
        return;
    };
    let scale = view_node.inverse_scale_factor;
    let view = view_node.size.y * scale;
    let content = view_node.content_size.y * scale;
    if view <= 0.0 {
        turns.clear();
        return;
    }
    // The shortest row is one line, so its height scales the row pitch.
    let line = rows
        .iter()
        .map(|row| row.size.y * scale)
        .fold(f32::INFINITY, f32::min);
    let metrics = ListLayout::Wrapped.metrics();
    let pitch =
        line * (metrics.row_min_height.plus(metrics.row_gap).pt()) / metrics.row_min_height.pt();
    let offset = view_node.scroll_position.y * scale;
    let mut target = window.scroll.min((content - view).max(0.0));
    if let (Ok((row, row_at)), Ok(surface)) = (selected.single(), surfaces.single()) {
        match window.follows(surface.key.projection, surface.key.cursor) {
            Some(Follow::Top) => target = 0.0,
            Some(Follow::Cursor) => {
                let center = (row_at.translation.y - view_at.translation.y) * scale + view / 2.0;
                let half = row.size.y * scale / 2.0;
                target = scroll_for(offset, center - half, center + half, pitch, view, content);
            }
            None => {}
        }
    }
    let rem = rem.map_or_else(RemSize::default, |rem| *rem);
    let per_point = rem.0 / style::ROOT_SIZE;
    for turn in turns.read() {
        let step = ScrollStep::Page {
            forward: turn.forward,
        };
        let next = step.scrolled(target, view, content, per_point);
        if (next - target).abs() >= 0.5 {
            target = next;
            drag.report_page_moved();
        }
    }
    if let Some(next) = drag.offset_for(GRIP, target, view, content, per_point) {
        target = next;
    }
    if (target - window.scroll).abs() > 0.5 || (position.0.y - target).abs() > 0.5 {
        window.scroll = target;
        position.0.y = target;
    }
    let shows = content > view + 0.5;
    for mut track in &mut tracks {
        let display = if shows { Display::Flex } else { Display::None };
        if track.display != display {
            track.display = display;
        }
    }
    if shows {
        for mut thumb in &mut thumbs {
            let top = Val::Percent(window.scroll / content * 100.0);
            let height = Val::Percent(view / content * 100.0);
            if thumb.top != top || thumb.height != height {
                thumb.top = top;
                thumb.height = height;
            }
        }
    }
}

fn spawn_header(panel: &mut ChildSpawnerCommands, header: &str, left_aligned: bool) {
    panel
        .spawn((
            BudgetFixed(5.0),
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: if left_aligned {
                    JustifyContent::Start
                } else {
                    JustifyContent::SpaceBetween
                },
                min_height: Length::points(26.0).val(),
                padding: UiRect::horizontal(if left_aligned {
                    Val::ZERO
                } else {
                    ARROW_INSET.val()
                }),
                margin: UiRect::bottom(Length::points(5.0).val()),
                ..default()
            },
        ))
        .with_children(|bar| {
            let arrow = |bar: &mut ChildSpawnerCommands, glyph: &str| {
                bar.spawn((
                    Text::new(glyph),
                    style::text_font(text_size::SMALL),
                    TextColor(HEADER_ARROW),
                ));
            };
            if !left_aligned {
                arrow(bar, "\u{25C0}");
            }
            bar.spawn((
                Text::new(header),
                style::text_font(text_size::BODY),
                style::text_outline(),
                TextColor(theme::TEXT),
            ));
            if !left_aligned {
                arrow(bar, "\u{25B6}");
            }
        });
}

fn spawn_hand(row: &mut ChildSpawnerCommands, art: &HelpDeskArt) {
    row.spawn(Node {
        position_type: PositionType::Absolute,
        left: HAND_TIP.val(),
        top: Length::points(4.0).val(),
        ..default()
    })
    .with_children(|hand| {
        let Some(frames) = art
            .frames
            .as_ref()
            .filter(|_| art.provider != HudCursorArt::Owned)
        else {
            super::help_desk::spawn_owned_hand(hand);
            return;
        };
        for (index, quads) in frames.iter().enumerate() {
            hand.spawn((
                HandFrame(index),
                if index == 0 {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
            ))
            .with_children(|frame| spawn_element_quads(frame, quads.clone(), None));
        }
    });
}

fn animate_hand(time: Option<Res<Time>>, mut frames: Query<(&HandFrame, &mut Visibility)>) {
    let current = time.map_or(0, |time| {
        (time.elapsed_secs() / list_view::POINTER_FRAME_SECS) as usize % list_view::POINTER_FRAMES
    });
    for (frame, mut visibility) in &mut frames {
        let want = if frame.0 == current {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

fn pointer_intents(
    mut releases: MessageReader<PointerRelease>,
    list: OpenList,
    rows: Query<&Row>,
    mut pointing: ListHover,
    hovered: Query<(Entity, &Row, &Hovered)>,
    parents: Query<&ChildOf>,
    mut hover: MessageWriter<MenuProviderHovered>,
    mut activate: MessageWriter<MenuRowActivated>,
) {
    let pointed = pointing.take(hovered.iter().map(|(row, _, over)| (row, over.0)));
    let pressed = super::primary_released_rows(&mut releases, &rows, &parents);
    if list.current().is_none() {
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
    use super::super::menu_navigation::{
        MenuPageContent, MenuPresentation, MenuProviderId, MenuProviderRow, MenuProviders,
        MenuRowAction, MenuRowId, MenuSurface, MenuVerticalPolicy,
    };
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render_ui::ui_element_atlas::UiElementQuad;

    const PAGE: MenuPageId = MenuPageId(0x100);

    fn quad() -> UiElementQuad {
        UiElementQuad {
            image: Handle::default(),
            rect: Rect::new(-32.0, -2.0, 0.0, 18.0),
            color: Color::WHITE,
            blend: ffxi_dat::ui_element::UiQuadBlend::SourceAlphaOver,
            rotation: Rot2::IDENTITY,
        }
    }

    fn app(row_count: usize, layout: ListLayout, header: Option<&str>) -> App {
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("help-desk-list-test");
        providers.register(MenuRoute::HelpDesk, owner).unwrap();
        providers
            .publish_presented(
                MenuRoute::HelpDesk,
                owner,
                PAGE,
                MenuPageContent {
                    title: "Help Desk".into(),
                    rows: (0..row_count)
                        .map(|index| MenuProviderRow {
                            note: None,
                            id: MenuRowId(index as u64),
                            label: format!("Row {index}"),
                            help: String::new(),
                            enabled: true,
                            action: MenuRowAction::ReadOnly,
                        })
                        .collect(),
                    vertical: MenuVerticalPolicy::Clamp,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        retain_root_backdrop: false,
                        counter: None,
                        underlined_row: None,
                        retain_route_root: false,
                        untitled_list: false,
                        sideways: None,
                    },
                },
            )
            .unwrap();
        let kind = MenuKind::Provided {
            route: MenuRoute::HelpDesk,
            page: PAGE,
        };
        let mut pages = HelpDeskListPages::default();
        pages.set(
            PAGE,
            HelpDeskListPage {
                layout,
                header: header.map(str::to_owned),
                intro: None,
                notice: None,
                bullets: Vec::new(),
            },
        );
        let mut app = App::new();
        app.insert_resource(HelpDeskArt::with_frames(vec![
            vec![quad()];
            list_view::POINTER_FRAMES
        ]))
        .insert_resource(pages)
        .init_resource::<ListWindow>()
        .insert_resource(InputMode::Menu(
            kuluu_render_ui::input_mode::MenuStack::direct(kind),
        ))
        .insert_resource(DynamicMenu {
            provider: providers.projection(MenuRoute::HelpDesk, PAGE).cloned(),
            ..Default::default()
        })
        .add_systems(Update, update_surface);
        app
    }

    fn count<T: Component>(app: &mut App) -> usize {
        app.world_mut().query::<&T>().iter(app.world()).count()
    }

    #[test]
    fn owned_provider_draws_the_vector_hand_with_no_retail_frames() {
        let mut app = app(12, ListLayout::Entries, Some("Basics"));
        app.insert_resource(HelpDeskArt::default());
        app.update();
        assert_eq!(count::<Surface>(&mut app), 1);
        assert_eq!(count::<HandFrame>(&mut app), 0);
        assert_eq!(count::<Row>(&mut app), 8);
    }

    #[test]
    fn a_long_list_draws_eight_rows_with_a_scroll_bar_and_covers_the_hud() {
        let mut app = app(12, ListLayout::Entries, Some("Basics"));
        app.update();
        assert_eq!(count::<Surface>(&mut app), 1);
        assert_eq!(count::<Row>(&mut app), 8);
        assert_eq!(count::<HandFrame>(&mut app), list_view::POINTER_FRAMES);
        assert_eq!(count::<CoversCompassClock>(&mut app), 1);
        assert_eq!(
            list_view::drawn_bar_width(app.world_mut(), list_view::list_bar_colors().1),
            Some(space::SCROLL_BAR_WIDTH.val())
        );
    }

    #[test]
    fn a_short_list_draws_every_row_and_leaving_the_page_clears_the_surface() {
        let mut app = app(6, ListLayout::Topics, None);
        app.update();
        assert_eq!(count::<Row>(&mut app), 6);
        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(count::<Surface>(&mut app), 0);
        assert_eq!(count::<Row>(&mut app), 0);
    }

    #[test]
    fn a_wrapped_page_scrolls_to_keep_one_row_below_the_cursor() {
        // Window 248, rows of 15 at a pitch of 24, content 380 tall.
        assert_eq!(scroll_for(0.0, 36.0, 51.0, 24.0, 248.0, 380.0), 0.0);
        // The last listed answer, 240 below the first row.
        assert_eq!(scroll_for(0.0, 276.0, 291.0, 24.0, 248.0, 380.0), 67.0);
        // Moving back up scrolls until the row's top is in view.
        assert_eq!(scroll_for(67.0, -7.0, 8.0, 24.0, 248.0, 380.0), 60.0);
        // The offset stops at the end of the content.
        assert_eq!(scroll_for(0.0, 360.0, 375.0, 24.0, 248.0, 380.0), 132.0);
    }

    #[test]
    fn a_wrapped_page_follows_the_cursor_only_when_it_moves() {
        let app = app(12, ListLayout::Wrapped, None);
        let key = app
            .world()
            .resource::<DynamicMenu>()
            .provider
            .as_ref()
            .unwrap()
            .key;
        let mut window = ListWindow::default();
        assert_eq!(window.follows(key, 0), Some(Follow::Top));
        assert_eq!(window.follows(key, 0), None);
        assert_eq!(window.follows(key, 11), Some(Follow::Cursor));
        assert_eq!(window.follows(key, 0), Some(Follow::Cursor));
        window.followed = None;
        assert_eq!(window.follows(key, 3), Some(Follow::Cursor));
    }

    #[test]
    fn a_wrapped_page_spawns_every_row_inside_a_viewport() {
        let mut app = app(12, ListLayout::Wrapped, None);
        app.update();
        assert_eq!(count::<Row>(&mut app), 12);
        assert_eq!(count::<Viewport>(&mut app), 1);
        assert_eq!(count::<SelectedRow>(&mut app), 1);
    }

    #[test]
    fn the_header_title_stands_between_its_arrows() {
        let mut app = app(2, ListLayout::Entries, Some("Basics"));
        app.update();
        let world = app.world_mut();
        let mut texts = world.query::<(&Text, &ChildOf)>();
        let bar = texts
            .iter(world)
            .find(|(text, _)| text.0 == "Basics")
            .map(|(_, parent)| parent.parent())
            .expect("the header title");
        let children = world.get::<Children>(bar).expect("the header bar");
        let order: Vec<_> = children
            .iter()
            .filter_map(|child| world.get::<Text>(child).map(|text| text.0.as_str()))
            .collect();
        assert_eq!(order, ["\u{25C0}", "Basics", "\u{25B6}"]);
    }

    #[test]
    fn the_window_follows_the_cursor_and_resets_with_the_page() {
        let mut window = ListWindow::default();
        follow(&mut window, PAGE, 0, 8, 12);
        assert_eq!(window.start, 0);
        follow(&mut window, PAGE, 7, 8, 12);
        assert_eq!(window.start, 0);
        follow(&mut window, PAGE, 8, 8, 12);
        assert_eq!(window.start, 1);
        follow(&mut window, PAGE, 5, 8, 12);
        assert_eq!(window.start, 1);
        follow(&mut window, PAGE, 0, 8, 12);
        assert_eq!(window.start, 0);
        follow(&mut window, PAGE, 11, 8, 12);
        follow(&mut window, MenuPageId(7), 0, 8, 12);
        assert_eq!(window.start, 0);
    }

    #[test]
    fn a_page_turn_moves_the_entries_and_leaves_a_wrapped_page() {
        for (layout, cursors) in [
            (ListLayout::Entries, [6, 11, 7]),
            (ListLayout::Wrapped, [2, 2, 2]),
        ] {
            let mut app = app(12, layout, Some("Basics"));
            app.insert_resource(ListWindow {
                page: Some(PAGE),
                ..default()
            })
            .add_message::<ListPageTurn>();
            let cursor = |app: &App| {
                let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
                    unreachable!()
                };
                stack.current().unwrap().cursor
            };
            {
                let mut mode = app.world_mut().resource_mut::<InputMode>();
                let InputMode::Menu(stack) = &mut *mode else {
                    unreachable!()
                };
                stack.current_mut().unwrap().cursor = 2;
            }
            for (forward, want) in [true, true, false].into_iter().zip(cursors) {
                app.world_mut().write_message(ListPageTurn { forward });
                app.world_mut().run_system_once(turn_page).unwrap();
                app.world_mut()
                    .resource_mut::<Messages<ListPageTurn>>()
                    .clear();
                assert_eq!(cursor(&app), want, "forward {forward}");
            }
        }
    }

    /// The paged list draws whole rows clear of the log and keeps the cursor's
    /// row drawn; at scale 1 it draws its eight rows.
    #[test]
    fn the_list_stays_clear_of_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{
            app as laid_out, assert_rows_clear, cases, rects, settle,
        };
        const ROWS: usize = 12;
        for (window, scale) in cases() {
            // The provider and page resources of the unlaid fixture.
            let mut source = app(ROWS, ListLayout::Entries, Some("Basics"));
            let mut laid = laid_out(window, scale);
            let world = source.world_mut();
            laid.insert_resource(world.remove_resource::<HelpDeskArt>().unwrap())
                .insert_resource(world.remove_resource::<HelpDeskListPages>().unwrap())
                .insert_resource(world.remove_resource::<DynamicMenu>().unwrap())
                .insert_resource(world.remove_resource::<InputMode>().unwrap())
                .init_resource::<ListWindow>()
                .add_systems(Update, update_surface.before(HudLayoutSet));
            for cursor in [0, ROWS - 1, 0] {
                let InputMode::Menu(stack) = &mut *laid.world_mut().resource_mut::<InputMode>()
                else {
                    unreachable!()
                };
                stack.current_mut().unwrap().cursor = cursor;
                settle(&mut laid);
                let case = format!("{window} x{scale} cursor {cursor}");
                let frame = rects::<With<Surface>>(&mut laid)[0];
                let rows = rects::<With<Row>>(&mut laid);
                assert_rows_clear(&mut laid, frame, &rows, 23.0 * scale, &case);
                assert_eq!(count::<SelectedRow>(&mut laid), 1, "{case}");
                if scale == 1.0 {
                    assert_eq!(rows.len(), 8, "{case}");
                }
            }
        }
    }
}
