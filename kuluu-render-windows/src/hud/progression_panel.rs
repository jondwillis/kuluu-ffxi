//! The readout panel under the Merit Points and Job Points lists: counters
//! with their values, and a description box. The progression owner fills
//! [`ProgressionPanelView`]; this plugin draws it and removes it when the
//! owner clears it. The reference pages are described in
//! docs/merit-job-master-level-register-20261213.md.

use bevy::prelude::*;
use bevy::text::LetterSpacing;

use super::config_page::{row_label, row_tracking_px};
use super::list_page_turn::{self, ListPageTurn};
use super::list_view::{self, ScrollGripDrag, ScrollGripKey};
use super::menu::DynamicMenu;
use super::menu_navigation::{MenuPageId, MenuProjectionKey, MenuRoute};
use super::style::{self, space, text_size, theme, Length};
use super::{chrome, item_screen::CoversCompassClock};
use crate::hud::window_effect::WindowIdentity;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::ui_font;

const ROW_HEIGHT: Length = Length::points(16.0);
const PADDING: Length = Length::points(8.0);
const LIST_WIDTH: Length = Length::points(366.0);
/// Rows the reference list window shows at once (Categories: HP/MP to Red Mage).
const LIST_ROWS: usize = 11;
const LIST_PADDING: Length = Length::points(4.0);
/// The gap between the scroll bar and the frame of the list window.
const SCROLL_BAR_INSET: Length = Length::points(2.0);
/// The right padding of a list that scrolls: the rows end before the bar.
const SCROLL_PADDING: Length = SCROLL_BAR_INSET
    .plus(space::SCROLL_BAR_WIDTH)
    .plus(LIST_PADDING);
const FRAME_BORDER: Length = Length::points(1.0);
const DESCRIPTION_WIDTH: Length = Length::points(330.0);
const HEADER_ARROW: Color = Color::Srgba(Srgba::new(0.85, 0.25, 0.25, 1.0));
const DIM_ROW: Color = Color::Srgba(Srgba::new(0.62, 0.62, 0.70, 1.0));
const TRACK: Color = Color::Srgba(Srgba::new(0.47, 0.50, 0.70, 1.0));
const THUMB: Color = Color::Srgba(Srgba::new(1.0, 0.88, 0.89, 1.0));

/// The width a row leaves its label: the list window less its borders and
/// padding and the texts at the right end of the row.
fn label_room_pt(right_padding: Length, right_texts: &[&str]) -> f32 {
    let right: f32 = right_texts
        .iter()
        .map(|text| ui_font::text_width_px(text, text_size::SMALL.pt()) + space::GUTTER.pt())
        .sum();
    LIST_WIDTH.pt() - 2.0 * FRAME_BORDER.pt() - LIST_PADDING.pt() - right_padding.pt() - right
}

/// The page of the Job Points job list. The Status rows that opened it stay
/// drawn under it and under the pages it opens.
pub const JOB_LIST_PAGE: MenuPageId = MenuPageId(5);

/// What the panel shows. An empty view draws nothing.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct ProgressionPanelView {
    /// Label and value, one per row.
    pub counters: Vec<(String, String)>,
    /// A title line, then the description lines.
    pub description: Vec<String>,
    /// The page is a list the panel draws in the large left window, with the
    /// counters and description in boxes under it, instead of the sidebar.
    pub list: bool,
    /// A value drawn at the right end of each list row.
    pub values: Vec<String>,
    /// The values drawn dim, by row. The row label keeps its color.
    pub dim_values: Vec<bool>,
    /// The row labels drawn dim, by row.
    pub dim_rows: Vec<bool>,
    /// A second right column after the value, by row, drawn dim when its flag
    /// is set.
    pub costs: Vec<Option<(String, bool)>>,
    /// A title line over the list rows, drawn between side arrows.
    pub header: Option<String>,
    /// A second title on the header line.
    pub header_note: Option<String>,
    /// The rows of the menu the list opened from, drawn at the top right
    /// while the list is open, and the row the list came from.
    pub menu: Vec<String>,
    pub menu_cursor: usize,
    /// The menu levels open above the list, such as Raise/Lower and its
    /// questions. The list stays drawn under them.
    pub levels_above: usize,
    /// The list rows when levels are open above it. Only the top page has a
    /// provider projection, so the page supplies the rows it keeps drawn.
    pub rows: Vec<String>,
}

impl ProgressionPanelView {
    pub fn is_empty(&self) -> bool {
        self.counters.is_empty() && self.description.is_empty()
    }

    /// Rows of the list in view; a header takes one of them.
    pub fn page_rows(&self) -> usize {
        LIST_ROWS - usize::from(self.header.is_some())
    }
}

#[derive(Component)]
struct Surface(ProgressionPanelView);

/// The systems that draw [`ProgressionPanelView`]. Its writer runs before
/// this set.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProgressionPanelSystems;

pub struct ProgressionPresentationPlugin;

impl Plugin for ProgressionPresentationPlugin {
    fn build(&self, app: &mut App) {
        list_view::add_scroll_grip(app);
        app.init_resource::<ProgressionPanelView>()
            .init_resource::<ListWindow>()
            .add_message::<ListPageTurn>()
            .add_systems(
                Update,
                (
                    update_surface,
                    (drag_grip, turn_page).run_if(resource_exists::<InputMode>),
                    update_list,
                )
                    .chain()
                    .in_set(ProgressionPanelSystems)
                    .before(chrome::apply_panel_chrome),
            );
    }
}

fn update_surface(
    mut commands: Commands,
    view: Res<ProgressionPanelView>,
    surfaces: Query<(Entity, &Surface)>,
    sidebars: Query<Entity, With<super::status_sidebar::StatusSidebar>>,
) {
    let wanted = (!view.is_empty() && !view.list).then(|| view.clone());
    if surfaces
        .iter()
        .any(|(_, surface)| Some(&surface.0) == wanted.as_ref())
        && surfaces.iter().count() == 1
    {
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    let Some(view) = wanted else {
        return;
    };
    let Ok(sidebar) = sidebars.single() else {
        return;
    };
    let (mut node, background, border) = chrome::menu_frame();
    node.width = space::PANEL_WIDTH.val();
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::all(PADDING.val());
    // The reference stacks the readouts under the Status identity panel.
    commands
        .spawn((
            Surface(view.clone()),
            CoversCompassClock,
            WindowIdentity::new("progression-status"),
            node,
            background,
            border,
        ))
        .insert(ChildOf(sidebar))
        .with_children(|panel| {
            spawn_counters(panel, &view.counters, true);
            for line in &view.description {
                panel.spawn((
                    Text::new(line.clone()),
                    style::text_font(text_size::BODY),
                    style::text_outline(),
                    TextColor(theme::TEXT),
                    Node {
                        min_height: ROW_HEIGHT.val(),
                        ..default()
                    },
                ));
            }
        });
}

/// Counters under the Status identity panel stack the label over the value,
/// as the reference Mode Switch page does. The list footer keeps each counter
/// on one line.
fn spawn_counters(panel: &mut ChildSpawnerCommands, counters: &[(String, String)], stacked: bool) {
    for (label, value) in counters {
        let node = if stacked {
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexEnd,
                min_height: ROW_HEIGHT.times(2.0).val(),
                ..default()
            }
        } else {
            Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: space::GUTTER.val(),
                min_height: ROW_HEIGHT.val(),
                ..default()
            }
        };
        panel.spawn(node).with_children(|row| {
            for (index, text) in [label, value].into_iter().enumerate() {
                row.spawn((
                    Text::new(text.clone()),
                    style::text_font(text_size::BODY),
                    style::text_outline(),
                    TextColor(theme::TEXT),
                    Node {
                        align_self: if stacked && index == 0 {
                            AlignSelf::FlexStart
                        } else {
                            AlignSelf::Auto
                        },
                        ..default()
                    },
                ));
            }
        });
    }
}

#[derive(Component)]
struct ListSurface {
    view: ProgressionPanelView,
    key: ListKey,
}

#[derive(Clone, PartialEq, Eq)]
struct ListKey {
    projection: Option<MenuProjectionKey>,
    cursor: usize,
    start: usize,
}

const GRIP: ScrollGripKey = ScrollGripKey("progression");

/// Pages the list while its scroll grip is held; the cursor keeps its drawn row. A list
/// drawn under a menu above it is not paged.
fn drag_grip(
    mut mode: ResMut<InputMode>,
    mut drag: ResMut<ScrollGripDrag>,
    mut window: ResMut<ListWindow>,
    dynamic: Option<Res<DynamicMenu>>,
    view: Res<ProgressionPanelView>,
) {
    if !view.list || view.is_empty() || view.levels_above > 0 {
        return;
    }
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    let Some(level) = stack.current_mut() else {
        return;
    };
    let MenuKind::Provided {
        route: MenuRoute::Progression,
        page,
    } = level.kind
    else {
        return;
    };
    let Some(projection) = dynamic
        .as_deref()
        .filter(|_| window.page == Some(page))
        .and_then(|dynamic| dynamic.provider_projection(level.kind))
    else {
        return;
    };
    if let Some((start, cursor)) = drag.page_for(
        GRIP,
        window.start,
        level.cursor,
        projection.rows.len(),
        view.page_rows(),
    ) {
        window.start = start;
        level.cursor = cursor;
        mode.set_changed();
    }
}

/// Turns the drawn list one page. A list under a menu above it takes no turn.
fn turn_page(
    mut turns: MessageReader<ListPageTurn>,
    mut mode: ResMut<InputMode>,
    mut window: ResMut<ListWindow>,
    dynamic: Option<Res<DynamicMenu>>,
    view: Res<ProgressionPanelView>,
) {
    if turns.is_empty() {
        return;
    }
    let drawn = view.list && !view.is_empty() && view.levels_above == 0;
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        turns.clear();
        return;
    };
    let list = stack.current_mut().filter(|_| drawn).and_then(|level| {
        let MenuKind::Provided {
            route: MenuRoute::Progression,
            page,
        } = level.kind
        else {
            return None;
        };
        let projection = dynamic.as_deref()?.provider_projection(level.kind)?;
        (window.page == Some(page)).then_some((level, projection.rows.len()))
    });
    let Some((level, total)) = list else {
        turns.clear();
        return;
    };
    let rows = view.page_rows();
    if list_page_turn::apply(
        &mut turns,
        &mut window.start,
        &mut level.cursor,
        total,
        rows,
    ) {
        mode.set_changed();
    }
}

/// The first row in view; it follows the cursor and resets with the page.
#[derive(Resource, Default)]
struct ListWindow {
    page: Option<MenuPageId>,
    start: usize,
}

fn update_list(
    mut commands: Commands,
    view: Res<ProgressionPanelView>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    surfaces: Query<(Entity, &ListSurface)>,
    mut window: ResMut<ListWindow>,
) {
    let open = (view.list && !view.is_empty())
        .then(|| {
            let InputMode::Menu(stack) = mode.as_deref()? else {
                return None;
            };
            let depth = stack.levels.len().checked_sub(1 + view.levels_above)?;
            let level = stack.levels.get(depth)?;
            let MenuKind::Provided {
                route: MenuRoute::Progression,
                page,
            } = level.kind
            else {
                return None;
            };
            let (rows, key): (Vec<(String, bool)>, _) = if view.levels_above > 0 {
                (
                    view.rows.iter().map(|row| (row.clone(), true)).collect(),
                    None,
                )
            } else {
                let projection = dynamic.as_deref()?.provider_projection(level.kind)?;
                let rows = projection
                    .rows
                    .iter()
                    .map(|row| (row.label.clone(), row.enabled));
                (rows.collect(), Some(projection.key))
            };
            Some((page, level.cursor, rows, key))
        })
        .flatten();
    let Some((page, cursor, rows, projection_key)) = open else {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
        return;
    };
    let total = rows.len();
    let cursor = cursor.min(total.saturating_sub(1));
    if window.page != Some(page) {
        window.page = Some(page);
        window.start = 0;
    }
    let page_rows = view.page_rows();
    if cursor < window.start {
        window.start = cursor;
    } else if cursor >= window.start + page_rows {
        window.start = cursor + 1 - page_rows;
    }
    window.start = window.start.min(total.saturating_sub(page_rows));
    let key = ListKey {
        projection: projection_key,
        cursor,
        start: window.start,
    };
    if surfaces
        .iter()
        .any(|(_, surface)| surface.key == key && surface.view == *view)
    {
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    let end = (key.start + page_rows).min(total);
    let (mut list_node, list_background, list_border) = chrome::menu_frame();
    list_node.width = LIST_WIDTH.val();
    list_node.height = ROW_HEIGHT
        .times(LIST_ROWS as f32)
        .plus(LIST_PADDING.times(2.0))
        .val();
    list_node.flex_direction = FlexDirection::Column;
    list_node.row_gap = Val::ZERO;
    let right_padding = if total > page_rows {
        SCROLL_PADDING
    } else {
        LIST_PADDING
    };
    list_node.padding = UiRect {
        right: right_padding.val(),
        ..UiRect::all(LIST_PADDING.val())
    };
    list_node.overflow = Overflow::clip();
    let (mut counter_node, counter_background, counter_border) = chrome::menu_frame();
    counter_node.min_width = space::PANEL_WIDTH.val();
    counter_node.flex_shrink = 0.0;
    counter_node.flex_direction = FlexDirection::Column;
    counter_node.padding = UiRect::all(LIST_PADDING.val());
    let (mut description_node, description_background, description_border) = chrome::menu_frame();
    description_node.width = DESCRIPTION_WIDTH.val();
    // A page with a header describes its rows in a title and up to three lines.
    let lines = if view.header.is_some() { 4.0 } else { 3.0 };
    description_node.min_height = ROW_HEIGHT.times(lines).plus(LIST_PADDING.times(2.0)).val();
    description_node.flex_direction = FlexDirection::Column;
    description_node.padding = UiRect::all(LIST_PADDING.val());
    let view = view.clone();
    let identity = |window| WindowIdentity::page(window, MenuRoute::Progression, page.0);
    commands
        .spawn((
            ListSurface {
                view: view.clone(),
                key: key.clone(),
            },
            CoversCompassClock,
            Node {
                position_type: PositionType::Absolute,
                left: space::MARGIN.val(),
                right: space::MARGIN.val(),
                top: space::BELOW_TOP_ROW.val(),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::FlexStart,
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
            kuluu_render_core::components::InGameEntity,
        ))
        .with_children(|root| {
            root.spawn(Node {
                min_width: LIST_WIDTH.val(),
                flex_direction: FlexDirection::Column,
                row_gap: space::GUTTER.val(),
                ..default()
            })
            .with_children(|root| {
                root.spawn((
                    identity("progression-list"),
                    list_node,
                    list_background,
                    list_border,
                ))
                .with_children(|list| {
                    if let Some(header) = &view.header {
                        spawn_header(list, header, view.header_note.as_deref());
                    }
                    for (index, (row, enabled)) in rows.iter().enumerate().take(end).skip(key.start)
                    {
                        let value = view.values.get(index);
                        let cost = view.costs.get(index).and_then(Option::as_ref);
                        let right_texts: Vec<&str> = value
                            .into_iter()
                            .chain(cost.map(|(cost, _)| cost))
                            .map(String::as_str)
                            .collect();
                        let label_room = label_room_pt(right_padding, &right_texts);
                        let color = if index == key.cursor {
                            theme::CURSOR_ROW_TEXT
                        } else if !enabled || view.dim_rows.get(index) == Some(&true) {
                            DIM_ROW
                        } else {
                            theme::TEXT
                        };
                        let value_color = if view.dim_values.get(index) == Some(&true) {
                            DIM_ROW
                        } else {
                            theme::TEXT
                        };
                        list.spawn(Node {
                            height: ROW_HEIGHT.val(),
                            flex_shrink: 0.0,
                            justify_content: JustifyContent::SpaceBetween,
                            column_gap: space::GUTTER.val(),
                            ..default()
                        })
                        .with_children(|line| {
                            line.spawn(row_label(row, color))
                                .insert(LetterSpacing::Px(row_tracking_px(row, label_room)));
                            line.spawn(Node {
                                column_gap: space::GUTTER.val(),
                                flex_shrink: 0.0,
                                ..default()
                            })
                            .with_children(|right| {
                                if let Some(value) = value {
                                    right.spawn((
                                        Text::new(value.clone()),
                                        style::text_font(text_size::SMALL),
                                        TextColor(value_color),
                                    ));
                                }
                                if let Some((cost, dim)) = cost {
                                    right.spawn((
                                        Text::new(cost.clone()),
                                        style::text_font(text_size::SMALL),
                                        TextColor(if *dim { DIM_ROW } else { theme::TEXT }),
                                    ));
                                }
                            });
                        });
                    }
                    list_view::spawn_page_scrollbar(
                        list,
                        Node {
                            position_type: PositionType::Absolute,
                            right: SCROLL_BAR_INSET.val(),
                            top: SCROLL_BAR_INSET.val(),
                            bottom: SCROLL_BAR_INSET.val(),
                            width: space::SCROLL_BAR_WIDTH.val(),
                            ..default()
                        },
                        (TRACK, THUMB),
                        GRIP,
                        key.start,
                        total,
                        page_rows,
                    );
                });
                root.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: space::GUTTER.val(),
                    ..default()
                })
                .with_children(|footer| {
                    footer
                        .spawn((
                            identity("progression-counters"),
                            counter_node,
                            counter_background,
                            counter_border,
                        ))
                        .with_children(|panel| spawn_counters(panel, &view.counters, false));
                    footer
                        .spawn((
                            identity("progression-description"),
                            description_node,
                            description_background,
                            description_border,
                        ))
                        .with_children(|panel| {
                            // One text block: a box of separate lines is sized
                            // before they wrap, so a wrapped line overlaps the
                            // next.
                            panel.spawn((
                                Text::new(view.description.join("\n")),
                                style::text_font(text_size::BODY),
                                style::text_outline(),
                                TextColor(theme::TEXT),
                            ));
                        });
                });
            });
            if !view.menu.is_empty() {
                spawn_menu(
                    root,
                    identity("progression-menu"),
                    &view.menu,
                    view.menu_cursor,
                );
            }
        });
}

/// The title line: side arrows at its ends, the title, and the second title.
fn spawn_header(list: &mut ChildSpawnerCommands, title: &str, note: Option<&str>) {
    list.spawn(Node {
        height: ROW_HEIGHT.val(),
        flex_shrink: 0.0,
        justify_content: JustifyContent::SpaceBetween,
        column_gap: space::GUTTER.val(),
        ..default()
    })
    .with_children(|line| {
        let arrow = |line: &mut ChildSpawnerCommands, glyph: &str| {
            line.spawn((
                Text::new(glyph),
                style::text_font(text_size::SMALL),
                TextColor(HEADER_ARROW),
            ));
        };
        arrow(line, "\u{25C0}");
        line.spawn(Node {
            flex_grow: 1.0,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: space::GUTTER.val(),
            padding: UiRect::right(PADDING.val()),
            ..default()
        })
        .with_children(|titles| {
            for text in std::iter::once(title).chain(note) {
                titles.spawn((
                    Text::new(text),
                    style::text_font(text_size::BODY),
                    style::text_outline(),
                    TextColor(theme::TEXT),
                ));
            }
        });
        arrow(line, "\u{25B6}");
    });
}

/// The menu the lists were opened from, drawn at the top right.
fn spawn_menu(
    root: &mut ChildSpawnerCommands,
    identity: WindowIdentity,
    rows: &[String],
    cursor: usize,
) {
    let (mut node, background, border) = chrome::menu_frame();
    node.padding = UiRect::all(LIST_PADDING.val());
    root.spawn((identity, node, background, border))
        .with_children(|menu| {
            for (index, label) in rows.iter().enumerate() {
                let color = if index == cursor {
                    theme::CURSOR_ROW_TEXT
                } else {
                    theme::TEXT
                };
                menu.spawn((
                    Text::new(label.clone()),
                    style::text_font(text_size::BODY),
                    style::text_outline(),
                    TextColor(color),
                    Node {
                        height: ROW_HEIGHT.val(),
                        ..default()
                    },
                ));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect()
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<ProgressionPanelView>()
            .add_systems(Update, update_surface);
        app.world_mut()
            .spawn(super::super::status_sidebar::StatusSidebar);
        app
    }

    #[test]
    fn the_panel_draws_counters_then_description() {
        let mut app = app();
        *app.world_mut().resource_mut::<ProgressionPanelView>() = ProgressionPanelView {
            counters: vec![("Merit Points".into(), "30 P".into())],
            description: vec!["HP/MP".into()],
            ..default()
        };
        app.update();
        assert_eq!(texts(&mut app), ["Merit Points", "30 P", "HP/MP"]);
    }

    #[test]
    fn clearing_the_view_removes_the_panel_and_a_change_redraws_it() {
        let mut app = app();
        app.world_mut()
            .resource_mut::<ProgressionPanelView>()
            .counters = vec![("A".into(), "1".into())];
        app.update();
        app.world_mut()
            .resource_mut::<ProgressionPanelView>()
            .counters = vec![("A".into(), "2".into())];
        app.update();
        assert_eq!(texts(&mut app), ["A", "2"]);
        *app.world_mut().resource_mut::<ProgressionPanelView>() = default();
        app.update();
        assert!(texts(&mut app).is_empty());
    }

    fn counter_direction(stacked: bool) -> FlexDirection {
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|panel| {
                spawn_counters(panel, &[("Merit Points".into(), "30 P".into())], stacked);
            });
        });
        app.update();
        let world = app.world_mut();
        world
            .query::<(&Node, &Children)>()
            .iter(world)
            .find(|(_, children)| children.len() == 2)
            .map(|(node, _)| node.flex_direction)
            .unwrap()
    }

    #[test]
    fn list_counters_share_one_row_and_the_sidebar_stacks() {
        assert_eq!(counter_direction(false), FlexDirection::Row);
        assert_eq!(counter_direction(true), FlexDirection::Column);
    }

    #[test]
    fn the_list_window_shows_the_reference_row_count() {
        assert_eq!(LIST_ROWS, 11);
        let mut view = ProgressionPanelView::default();
        assert_eq!(view.page_rows(), 11);
        view.header = Some("Gifts".into());
        assert_eq!(view.page_rows(), 10);
    }

    #[test]
    fn the_longest_gift_name_stays_on_one_line_before_its_points() {
        let name = "Avatar/Spirit Phys. Atk. & Def. Bonus";
        let room = label_room_pt(SCROLL_PADDING, &["1620"]);
        let width = ui_font::list_text_width_px(name, text_size::LIST.pt())
            + row_tracking_px(name, room) * name.chars().count() as f32;
        assert!(width <= room + 0.01, "{width} in {room}");
        let points = ui_font::text_width_px("1620", text_size::SMALL.pt());
        let bar_left = LIST_WIDTH.pt()
            - 2.0 * FRAME_BORDER.pt()
            - SCROLL_BAR_INSET.pt()
            - space::SCROLL_BAR_WIDTH.pt();
        assert!(LIST_PADDING.pt() + room + space::GUTTER.pt() + points <= bar_left);
    }

    #[test]
    fn a_scroll_bar_takes_the_shared_width() {
        let mut stack = kuluu_render_ui::input_mode::MenuStack::direct(MenuKind::Provided {
            route: MenuRoute::Progression,
            page: MenuPageId::ROOT,
        });
        stack.push(MenuKind::Status);
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(stack))
            .insert_resource(ProgressionPanelView {
                counters: vec![("Merit Points".into(), "30 P".into())],
                list: true,
                levels_above: 1,
                rows: (0..LIST_ROWS * 2)
                    .map(|index| format!("Row {index}"))
                    .collect(),
                ..default()
            })
            .init_resource::<ListWindow>()
            .add_systems(Update, update_list);
        app.update();
        assert_eq!(
            list_view::drawn_bar_width(app.world_mut(), THUMB),
            Some(space::SCROLL_BAR_WIDTH.val())
        );
    }
}
