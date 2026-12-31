//! Draws the open list page: a window of fixed-height rows, each with a
//! pointer cell, a state icon and a label, and a scroll bar that runs down
//! the right edge of the whole window.
//!
//! The window and its rows are spawned once. Cursor, values and scroll
//! position restyle the existing nodes, so a long list costs a fixed number
//! of nodes.

use bevy::prelude::*;
use bevy::text::LetterSpacing;
use bevy::ui::UiSystems;

use super::list::{
    ListCursor, ListPage, ListPageCursors, STATE_CHIME, STATE_HOLD, STATE_MASK, STATE_ON,
    VISIBLE_ROWS,
};
use super::presenter::ConfigPageText;
use super::ConfigFieldValuesExt;
use super::ConfigPageIdExt;
use super::{open_page, ConfigFieldValues, ConfigPageHelp, ConfigPageId, ConfigPagePresenterSet};
use crate::hud::chrome::menu_frame;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::list_view;
use crate::hud::menu_cell_art::{self, MenuCellCursor, POINTER_COLUMN};
use crate::hud::menu_list::{LABEL_SIZE as TITLE_SIZE, ROW_HEIGHT};
use crate::hud::style::{self, space, text_size, theme, Length};
use crate::hud::typography::{MenuLabelFace, ProportionalFace};
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::row_budget::RowBudget;

pub(super) const HEADING_INDENT: Length = Length::points(8.0);
const HAIRLINE: Length = Length::points(1.0);
const ICON_SIZE: Length = Length::points(9.0);
const ICON_WIDTH: Length = Length::points(30.0);
const ICON_HEIGHT: Length = Length::points(12.0);
const ICON_GAP: Length = Length::points(6.0);
const SOUND_SIZE: Length = Length::points(5.0);
/// The width a toggle row leaves its label: the pane less the frame border,
/// the pointer column, the icon and the scroll bar.
const LABEL_ROOM_PT: f32 = space::LIST_PANE_WIDTH.pt()
    - 2.0 * HAIRLINE.pt()
    - POINTER_COLUMN.pt()
    - ICON_WIDTH.pt()
    - space::GUTTER.pt()
    - ICON_GAP.pt()
    - space::SCROLL_BAR_WIDTH.pt();

const ICON_OFF: Color = Color::srgb_u8(122, 86, 52);
const ICON_ON: Color = Color::srgb_u8(54, 96, 196);
const ICON_HOLD: Color = Color::srgb_u8(54, 140, 74);
const ICON_EDGE: Color = Color::srgb_u8(30, 34, 70);
/// The width a title strip leaves its text: the pane less the frame border, the
/// indent on each side and the scroll bar.
const TITLE_ROOM_PT: f32 = space::LIST_PANE_WIDTH.pt()
    - 2.0 * HAIRLINE.pt()
    - 2.0 * HEADING_INDENT.pt()
    - space::SCROLL_BAR_WIDTH.pt();
const HEADING_BAR: Color = Color::srgba_u8(115, 102, 140, 140);

/// Spawns the list window in `spawn_schedule` and keeps it current. The
/// window is an `InGameEntity`, so session cleanup removes it.
pub struct ListPagePresenterPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl ListPagePresenterPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for ListPagePresenterPlugin {
    fn build(&self, app: &mut App) {
        list_view::add_scroll_grip(app);
        app.init_resource::<ListPageCursors>()
            .init_resource::<ConfigFieldValues>()
            .init_resource::<ConfigPageHelp>()
            .init_resource::<ConfigPageText>()
            .add_systems(self.spawn_schedule, spawn_list_window)
            .add_systems(
                Update,
                (
                    show_list_window,
                    drag_grip,
                    style_list_rows,
                    publish_list_help,
                )
                    .chain()
                    .in_set(ConfigPagePresenterSet),
            )
            .add_systems(PostUpdate, fit_heading_titles.before(UiSystems::Layout));
    }
}

#[derive(Component)]
struct ListWindow;

#[derive(Component)]
struct ListTitle;

#[derive(Component, Clone, Copy)]
struct ListPointer(usize);

#[derive(Component, Clone, Copy)]
struct ListLabel(usize);

#[derive(Component, Clone, Copy)]
struct ListIcon(usize);

#[derive(Component, Clone, Copy)]
struct ListIconText(usize);

#[derive(Component, Clone, Copy)]
struct ListSoundMark(usize);

#[derive(Component)]
struct ListThumb;

#[derive(Component, Clone, Copy)]
struct ListSlot(usize);

/// The rows' column, which holds the window's row budget.
#[derive(Component)]
struct ListRows;

/// The text of a row in a Config page or colour list: the item list role,
/// whose size the reference draws these rows at.
pub(in crate::hud) fn row_label(text: &str, color: Color) -> impl Bundle {
    (
        Text::new(text),
        style::text_font(text_size::LIST),
        ProportionalFace,
        LetterSpacing::Px(text_size::LIST_ROW_TRACKING_PX),
        TextLayout::no_wrap(),
        TextColor(color),
        style::text_outline(),
        bevy::picking::Pickable::IGNORE,
    )
}

/// The letter spacing of a row label in `room_pt`: the list tracking, or
/// tighter for a label that would run past the window.
pub(in crate::hud) fn row_tracking_px(label: &str, room_pt: f32) -> f32 {
    let chars = label.chars().count().max(1) as f32;
    let width = kuluu_render_ui::ui_font::list_text_width_px(label, text_size::LIST.pt());
    ((room_pt - width) / chars).min(text_size::LIST_ROW_TRACKING_PX)
}

fn spawn_list_window(mut commands: Commands) {
    let (mut node, background, border) = menu_frame();
    node.width = space::LIST_PANE_WIDTH.val();
    node.display = Display::None;
    node.padding = UiRect::axes(Val::ZERO, space::GUTTER.val());
    // The title and rows form one column; the scroll bar stands beside both.
    node.flex_direction = FlexDirection::Row;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ListWindow,
            HudPlace::at(HudRegion::LeftStack),
            crate::hud::item_screen::CoversCompassClock,
            GlobalZIndex(style::WINDOW_Z),
            node,
            background,
            border,
        ))
        .with_children(|window| {
            window
                .spawn(Node {
                    flex_direction: FlexDirection::Column,
                    flex_grow: 1.0,
                    // A flex item is otherwise at least as wide as its widest
                    // row, which would push the scroll bar out of the pane.
                    min_width: Val::ZERO,
                    ..default()
                })
                .with_children(|column| {
                    spawn_title(column, ListTitle);
                    column
                        .spawn((
                            ListRows,
                            RowBudget::new(VISIBLE_ROWS, ROW_HEIGHT.pt()),
                            Node {
                                flex_direction: FlexDirection::Column,
                                ..default()
                            },
                        ))
                        .with_children(|rows| {
                            for slot in 0..VISIBLE_ROWS {
                                spawn_row(rows, slot);
                            }
                        });
                });
            spawn_scroll_bar(window, ListThumb);
        });
}

/// The letter spacing of a title strip's text in `room_pt`: the title tracking,
/// or tighter for a title that would run past the panel.
fn title_tracking_px(title: &str, room_pt: f32) -> f32 {
    let chars = title.chars().count().max(1) as f32;
    let width = kuluu_render_ui::ui_font::menu_text_width_px(title, TITLE_SIZE.pt());
    ((room_pt - width) / chars).min(text_size::RULE_TITLE_TRACKING_PX)
}

/// The main text of a [`spawn_title`] strip. [`ListPagePresenterPlugin`] keeps
/// it inside the panel.
#[derive(Component)]
struct HeadingTitle;

fn fit_heading_titles(
    titles: Query<(&Text, &ChildOf), (Changed<Text>, With<HeadingTitle>)>,
    children: Query<&Children>,
    mut spacings: Query<&mut LetterSpacing>,
) {
    for (text, parent) in &titles {
        let Ok(layers) = children.get(parent.parent()) else {
            continue;
        };
        let spacing = LetterSpacing::Px(title_tracking_px(&text.0, TITLE_ROOM_PT));
        for layer in layers.iter() {
            if let Ok(mut current) = spacings.get_mut(layer) {
                current.set_if_neq(spacing);
            }
        }
    }
}

/// The title strip at the top of a list window. `title` marks its text.
pub(super) fn spawn_title(window: &mut ChildSpawnerCommands, title: impl Bundle) {
    window
        .spawn((
            Node {
                padding: UiRect::axes(HEADING_INDENT.val(), HAIRLINE.val()),
                margin: UiRect::bottom(space::GUTTER.val()),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_right(vec![
                ColorStop::percent(HEADING_BAR, 0.0),
                ColorStop::percent(HEADING_BAR.with_alpha(0.0), 100.0),
            ])),
        ))
        .with_children(|strip| {
            spawn_title_text(strip, Node::default(), (title, HeadingTitle));
        });
}

/// The text of a title strip, also for a strip with its own layout. The
/// reference draws page titles bold oblique, as the menu face does.
pub(in crate::hud) fn spawn_title_text(
    strip: &mut ChildSpawnerCommands,
    container: Node,
    marks: impl Bundle,
) {
    style::spawn_outlined_tracked(
        strip,
        container,
        (marks, MenuLabelFace),
        "",
        TITLE_SIZE,
        theme::TEXT,
        text_size::RULE_TITLE_TRACKING_PX,
    );
}

fn spawn_row(rows: &mut ChildSpawnerCommands, slot: usize) {
    rows.spawn((
        ListSlot(slot),
        Node {
            height: ROW_HEIGHT.val(),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            padding: UiRect::left(POINTER_COLUMN.val()),
            ..default()
        },
    ))
    .with_children(|row| {
        // The pointer hangs from the icon's left edge, so the row keeps the
        // pointer column inside the window.
        row.spawn((
            ListPointer(slot),
            MenuCellCursor::Hidden,
            Node {
                width: ICON_WIDTH.val(),
                height: ROW_HEIGHT.val(),
                align_items: AlignItems::Center,
                margin: UiRect::right(space::GUTTER.val()),
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .with_children(|cell| {
            menu_cell_art::spawn_pointer_anchor(cell);
            spawn_icon(cell, slot);
        });
        row.spawn((ListLabel(slot), row_label("", theme::TEXT)));
        row.spawn((
            ListSoundMark(slot),
            Node {
                width: SOUND_SIZE.val(),
                height: SOUND_SIZE.val(),
                margin: UiRect::left(ICON_GAP.val()),
                border_radius: BorderRadius::all(Val::Percent(50.0)),
                ..default()
            },
            BackgroundColor(theme::DANGER),
            Visibility::Hidden,
        ));
    });
}

fn spawn_icon(cell: &mut ChildSpawnerCommands, slot: usize) {
    cell.spawn((
        ListIcon(slot),
        Node {
            width: ICON_WIDTH.val(),
            height: ICON_HEIGHT.val(),
            border: UiRect::all(HAIRLINE.val()),
            border_radius: BorderRadius::all(Val::Percent(50.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(ICON_OFF),
        BorderColor::all(ICON_EDGE),
    ))
    .with_children(|icon| {
        icon.spawn((
            ListIconText(slot),
            Text::new(""),
            style::text_font(ICON_SIZE),
            TextColor(theme::TEXT),
            bevy::picking::Pickable::IGNORE,
        ));
    });
}

/// The scroll track at a list window's right edge. `thumb` marks the thumb,
/// which [`thumb_extent`] places.
pub(super) fn spawn_scroll_bar(body: &mut ChildSpawnerCommands, thumb: impl Bundle) {
    body.spawn((
        Node {
            width: space::SCROLL_BAR_WIDTH.val(),
            margin: UiRect::left(ICON_GAP.val()),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(theme::SCROLL_TRACK),
    ))
    .with_child((
        thumb,
        kuluu_render_ui::pointer_marks::ScrollGrip,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            ..default()
        },
        BackgroundColor(theme::SCROLL_THUMB),
    ));
}

/// The open list page and its row list, if a list page is open.
fn open_list(mode: &InputMode) -> Option<(ConfigPageId, &'static ListPage)> {
    let page = open_page(mode)?;
    page.list().map(|list| (page, list))
}

fn show_list_window(
    mode: Res<InputMode>,
    mut window: Query<&mut Node, With<ListWindow>>,
    mut title: Query<&mut Text, With<ListTitle>>,
) {
    let open = open_list(&mode);
    if let Ok(mut node) = window.single_mut() {
        let want = if open.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    let (Some((page, _)), Ok(mut text)) = (open, title.single_mut()) else {
        return;
    };
    let want = page.page().title;
    if text.0 != want {
        text.0 = want.to_string();
    }
}

fn set_text(text: &mut Mut<Text>, want: &str) {
    if text.0 != want {
        text.0 = want.to_string();
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct RowParts<'w, 's> {
    pointers: Query<'w, 's, (&'static ListPointer, &'static mut MenuCellCursor)>,
    labels: Query<
        'w,
        's,
        (
            &'static ListLabel,
            &'static mut Text,
            &'static mut LetterSpacing,
        ),
        Without<ListIconText>,
    >,
    icons: Query<'w, 's, (&'static ListIcon, &'static mut BackgroundColor)>,
    icon_texts: Query<'w, 's, (&'static ListIconText, &'static mut Text), Without<ListLabel>>,
    marks: Query<'w, 's, (&'static ListSoundMark, &'static mut Visibility)>,
    thumb: Query<'w, 's, &'static mut Node, (With<ListThumb>, Without<ListSlot>)>,
    slots: Query<'w, 's, (&'static ListSlot, &'static mut Node), Without<ListThumb>>,
    budgets: Query<'w, 's, &'static RowBudget, With<ListRows>>,
}

/// Scrolls the open list page by the pointer.
fn drag_grip(
    mode: Res<InputMode>,
    mut cursors: ResMut<ListPageCursors>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<ListThumb>>,
) {
    let (Some((page, list)), Ok(thumb)) = (open_list(&mode), thumbs.single()) else {
        return;
    };
    let cursor = cursors.get(page);
    let visible = cursors.page_rows();
    let next = drag.page_for_own_cursor(thumb, cursor.top, cursor.row, list.rows.len(), visible);
    if let Some((top, row)) = next {
        *cursors.get_mut(page) = super::list::ListCursor { row, top };
    }
}

fn style_list_rows(
    mode: Res<InputMode>,
    values: Res<ConfigFieldValues>,
    mut cursors: ResMut<ListPageCursors>,
    mut parts: RowParts,
) {
    let Some((page, list)) = open_list(&mode) else {
        // A cell left asking in the closed window would take the one pointer
        // from the next window's cursor row.
        for (_, mut cell) in &mut parts.pointers {
            cell.set_if_neq(MenuCellCursor::Hidden);
        }
        return;
    };
    let visible = parts
        .budgets
        .single()
        .map_or(VISIBLE_ROWS, RowBudget::visible);
    if cursors.page_rows() != visible {
        cursors.set_page_rows(visible);
    }
    let mut cursor = cursors.get(page);
    cursor.reveal_rows(list.rows.len(), visible);
    if cursor != cursors.get(page) {
        *cursors.get_mut(page) = cursor;
    }
    for (slot, mut node) in &mut parts.slots {
        let want = if slot.0 < visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    let row_at = |slot: usize| list.row(cursor.top + slot).filter(|_| slot < visible);
    for (pointer, mut cell) in &mut parts.pointers {
        let here = cursor.top + pointer.0 == cursor.row && row_at(pointer.0).is_some();
        let want = if here {
            MenuCellCursor::Side
        } else {
            MenuCellCursor::Hidden
        };
        if *cell != want {
            *cell = want;
        }
    }
    for (slot, mut text, mut spacing) in &mut parts.labels {
        let label = row_at(slot.0).map_or("", |row| row.label);
        set_text(&mut text, label);
        spacing.set_if_neq(LetterSpacing::Px(row_tracking_px(label, LABEL_ROOM_PT)));
    }
    let state_of = |slot: usize| row_at(slot).map(|row| values.get(row.key) & STATE_MASK);
    for (slot, mut fill) in &mut parts.icons {
        let want = match state_of(slot.0) {
            Some(STATE_ON) => ICON_ON,
            Some(STATE_HOLD) => ICON_HOLD,
            _ => ICON_OFF,
        };
        if fill.0 != want {
            fill.0 = want;
        }
    }
    for (slot, mut text) in &mut parts.icon_texts {
        let want = match state_of(slot.0) {
            None => "",
            Some(STATE_ON) => "ON",
            Some(STATE_HOLD) => "Hold",
            Some(_) => "OFF",
        };
        set_text(&mut text, want);
    }
    for (slot, mut visibility) in &mut parts.marks {
        let chimed = |row: &super::list::ListRow| values.get(row.key) & STATE_CHIME != 0;
        let want = if row_at(slot.0).is_some_and(|row| row.sound && chimed(row)) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    if let Ok(mut thumb) = parts.thumb.single_mut() {
        let (top, height) = thumb_extent(cursor, list.rows.len(), visible);
        if thumb.top != top || thumb.height != height {
            thumb.top = top;
            thumb.height = height;
        }
    }
}

/// The scroll thumb's top and height as shares of the track.
pub(super) fn thumb_extent(cursor: ListCursor, count: usize, rows: usize) -> (Val, Val) {
    let count = count.max(rows) as f32;
    (
        Val::Percent(cursor.top as f32 * 100.0 / count),
        Val::Percent(rows as f32 * 100.0 / count),
    )
}

fn publish_list_help(
    mode: Res<InputMode>,
    text: Res<ConfigPageText>,
    mut help: ResMut<ConfigPageHelp>,
) {
    let Some((_, list)) = open_list(&mode) else {
        return;
    };
    let want = Some((
        list.help_title.to_string(),
        text.help.get(list.help.0).unwrap_or_default().to_string(),
    ));
    if help.0 != want {
        help.0 = want;
    }
}

#[cfg(test)]
mod tests {
    use super::super::list_pages::CHAT_FILTERS;
    use super::super::{ConfigKey, ConfigPagePresenterPlugin, PageKey};
    use super::*;
    use ffxi_dat::MenuTextTable;
    use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

    fn app(page: ConfigPageId) -> App {
        let mut app = App::new();
        app.add_plugins(ConfigPagePresenterPlugin::new(Startup));
        let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
        stack.push(MenuKind::ConfigPage(page));
        app.insert_resource(InputMode::Menu(stack));
        app.world_mut().resource_mut::<ConfigPageText>().help =
            MenuTextTable::from_entries((0..1000).map(|i| format!("help {i}")).collect());
        app.update();
        app.update();
        app
    }

    fn labels(app: &mut App) -> Vec<String> {
        let mut query = app.world_mut().query::<(&ListLabel, &Text)>();
        let mut rows: Vec<_> = query
            .iter(app.world())
            .map(|(s, t)| (s.0, t.0.clone()))
            .collect();
        rows.sort();
        rows.into_iter().map(|(_, t)| t).collect()
    }

    fn pointed(app: &mut App) -> Vec<usize> {
        let mut query = app.world_mut().query::<(&ListPointer, &MenuCellCursor)>();
        query
            .iter(app.world())
            .filter(|(_, c)| **c == MenuCellCursor::Side)
            .map(|(p, _)| p.0)
            .collect()
    }

    #[test]
    fn the_window_shows_the_first_rows_with_their_icons_and_one_help_line() {
        let mut app = app(ConfigPageId::ChatFilters);
        let shown = labels(&mut app);
        assert_eq!(shown.len(), VISIBLE_ROWS);
        assert_eq!(shown[0], "Say");
        assert_eq!(shown[13], "Attacks by you");
        assert_eq!(pointed(&mut app), [0]);
        let mut icons = app.world_mut().query::<(&ListIconText, &Text)>();
        let mut states: Vec<_> = icons
            .iter(app.world())
            .map(|(s, t)| (s.0, t.0.clone()))
            .collect();
        states.sort();
        assert_eq!(states[5].1, "ON", "Assist J");
        assert_eq!(states[0].1, "OFF");
        assert_eq!(
            app.world().resource::<ConfigPageHelp>().0,
            Some(("Filter".into(), "help 594".into()))
        );
        let mut window = app.world_mut().query_filtered::<&Node, With<ListWindow>>();
        assert_eq!(window.single(app.world()).unwrap().display, Display::Flex);
        let mut field_window = app
            .world_mut()
            .query_filtered::<&Node, With<super::super::presenter::ConfigPageWindow>>();
        assert_eq!(
            field_window.single(app.world()).unwrap().display,
            Display::None
        );
    }

    #[test]
    fn rows_stack_at_the_menu_row_pitch_beside_a_window_high_scroll_bar() {
        let mut app = app(ConfigPageId::ChatFilters);
        let world = app.world_mut();
        let cells: Vec<Entity> = world
            .query_filtered::<&ChildOf, With<ListPointer>>()
            .iter(world)
            .map(ChildOf::parent)
            .collect();
        assert_eq!(cells.len(), VISIBLE_ROWS);
        let rows = world.get::<ChildOf>(cells[0]).unwrap().parent();
        assert_eq!(world.get::<Node>(rows).unwrap().row_gap, Val::ZERO);
        for row in cells {
            assert_eq!(world.get::<Node>(row).unwrap().height, ROW_HEIGHT.val());
        }
        let thumb = world
            .query_filtered::<Entity, With<ListThumb>>()
            .single(world)
            .unwrap();
        let track = world.get::<ChildOf>(thumb).unwrap().parent();
        assert_eq!(
            world.get::<Node>(track).unwrap().width,
            space::SCROLL_BAR_WIDTH.val()
        );
        let window = world.get::<ChildOf>(track).unwrap().parent();
        assert!(world.get::<ListWindow>(window).is_some());
    }

    #[test]
    fn a_wide_row_cannot_push_the_scroll_bar_out_of_the_pane() {
        let mut app = app(ConfigPageId::ChatFilters);
        let world = app.world_mut();
        let thumb = world
            .query_filtered::<Entity, With<ListThumb>>()
            .single(world)
            .unwrap();
        let track = world.get::<ChildOf>(thumb).unwrap().parent();
        assert_eq!(world.get::<Node>(track).unwrap().flex_shrink, 0.0);
        let window = world.get::<ChildOf>(track).unwrap().parent();
        let column = world
            .get::<Children>(window)
            .unwrap()
            .iter()
            .find(|child| *child != track && world.get::<Children>(*child).is_some())
            .expect("the title and rows column");
        assert_eq!(world.get::<Node>(column).unwrap().min_width, Val::ZERO);
    }

    /// The window draws whole rows clear of the log, pages by them and keeps
    /// the cursor's row drawn; at scale 1 it draws fourteen.
    #[test]
    fn the_list_stays_clear_of_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            laid.add_plugins(ConfigPagePresenterPlugin::new(Startup));
            let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
            stack.push(MenuKind::ConfigPage(ConfigPageId::ChatFilters));
            laid.insert_resource(InputMode::Menu(stack));
            settle(&mut laid);
            let list = ConfigPageId::ChatFilters.list().expect("a list page");
            let mut keys = vec![None];
            keys.extend([Some(PageKey::Right); 60]);
            keys.extend([Some(PageKey::Left); 60]);
            for key in keys {
                if let Some(key) = key {
                    let mut cursors = laid.world_mut().resource_mut::<ListPageCursors>();
                    let rows = cursors.page_rows();
                    let values = ConfigFieldValues::default();
                    cursors
                        .get_mut(ConfigPageId::ChatFilters)
                        .press_rows(list, &values, key, rows);
                }
                settle(&mut laid);
                let case = format!("{window} x{scale} {key:?}");
                let frame = rects::<With<ListWindow>>(&mut laid)[0];
                let rows = rects::<With<ListSlot>>(&mut laid);
                assert_rows_clear(&mut laid, frame, &rows, ROW_HEIGHT.pt() * scale, &case);
                let cursors = laid.world().resource::<ListPageCursors>();
                let cursor = cursors.get(ConfigPageId::ChatFilters);
                let drawn = cursor.top..cursor.top + rows.len();
                assert!(drawn.contains(&cursor.row), "{case}: {cursor:?}");
                if scale == 1.0 {
                    assert_eq!(rows.len(), VISIBLE_ROWS, "{case}");
                }
            }
            // A cut list at its end, then a smaller UI Scale: the page fills.
            let rows = laid.world().resource::<ListPageCursors>().page_rows();
            for _ in 0..60 {
                let values = ConfigFieldValues::default();
                laid.world_mut()
                    .resource_mut::<ListPageCursors>()
                    .get_mut(ConfigPageId::ChatFilters)
                    .press_rows(list, &values, PageKey::Down, rows);
            }
            settle(&mut laid);
            laid.insert_resource(UiScale(1.0));
            settle(&mut laid);
            let cursor = laid
                .world()
                .resource::<ListPageCursors>()
                .get(ConfigPageId::ChatFilters);
            let page = laid.world().resource::<ListPageCursors>().page_rows();
            assert!(
                cursor.top + page <= list.rows.len().max(page),
                "{window} x{scale}: {cursor:?} {page}"
            );
        }
    }

    #[test]
    fn the_pointer_column_sits_inside_the_window_left_of_the_icons() {
        let mut app = app(ConfigPageId::Effects);
        let world = app.world_mut();
        let cells: Vec<Entity> = world
            .query_filtered::<Entity, With<ListPointer>>()
            .iter(world)
            .collect();
        assert_eq!(cells.len(), VISIBLE_ROWS);
        for cell in cells {
            let row = world.get::<ChildOf>(cell).unwrap().parent();
            let row = world.get::<Node>(row).unwrap();
            assert_eq!(row.padding.left, POINTER_COLUMN.val());
        }
        let icons: Vec<Entity> = world
            .query_filtered::<&ChildOf, With<ListIcon>>()
            .iter(world)
            .map(ChildOf::parent)
            .collect();
        assert!(icons.iter().all(|&e| world.get::<ListPointer>(e).is_some()));
        let mut window = world.query_filtered::<&Node, With<ListWindow>>();
        assert_eq!(
            window.single(world).unwrap().width,
            space::LIST_PANE_WIDTH.val()
        );
    }

    #[test]
    fn toggle_rows_take_the_item_list_text_and_the_title_the_menu_face() {
        let mut app = app(ConfigPageId::ChatFilters);
        let world = app.world_mut();
        let mut rows = world.query_filtered::<(&TextFont, &LetterSpacing), With<ListLabel>>();
        for (font, spacing) in rows.iter(world) {
            assert_eq!(font.font_size, text_size::LIST.into());
            let LetterSpacing::Px(px) = spacing else {
                panic!("row tracking is in pixels");
            };
            assert!(*px <= text_size::LIST_ROW_TRACKING_PX);
        }
        let mut title = world.query_filtered::<&TextFont, (With<ListTitle>, With<MenuLabelFace>)>();
        assert_eq!(title.single(world).unwrap().font_size, TITLE_SIZE.into());
    }

    /// Widths measured on the reference at 1280x720.
    #[test]
    fn row_labels_lay_out_near_the_reference_widths() {
        for (label, reference_px) in [
            ("All effects during battle", 189.0),
            ("Monster \u{2192} non-party PC", 192.0),
            ("Special actions started on/by you", 268.0),
            ("Immediate vicinity (\"Say\")", 205.0),
            ("Assistance in Japanese (\"Assist J\")", 281.0),
        ] {
            let chars = label.chars().count() as f32;
            let width = kuluu_render_ui::ui_font::list_text_width_px(label, text_size::LIST.pt())
                + row_tracking_px(label, LABEL_ROOM_PT) * chars;
            let ratio = width / reference_px;
            assert!((0.9..=1.1).contains(&ratio), "{label}: {ratio}");
        }
    }

    #[test]
    fn list_rows_take_the_shared_list_face() {
        let mut app = app(ConfigPageId::ChatFilters);
        let world = app.world_mut();
        let mut rows = world.query::<(&ListLabel, Has<ProportionalFace>)>();
        assert!(rows.iter(world).all(|(_, faced)| faced));
        assert_eq!(rows.iter(world).count(), VISIBLE_ROWS);
    }

    #[test]
    fn only_a_label_past_the_row_room_is_condensed() {
        assert_eq!(
            row_tracking_px("Say", LABEL_ROOM_PT),
            text_size::LIST_ROW_TRACKING_PX
        );
        let long = "Others' synthesis and fishing results, and more";
        let spacing = row_tracking_px(long, LABEL_ROOM_PT);
        assert!(spacing < text_size::LIST_ROW_TRACKING_PX, "{spacing}");
        let width = kuluu_render_ui::ui_font::list_text_width_px(long, text_size::LIST.pt())
            + spacing * long.chars().count() as f32;
        assert!(width <= LABEL_ROOM_PT + 0.01, "{width}");
    }

    #[test]
    fn scrolling_shows_the_last_rows_and_a_changed_state() {
        let mut app = app(ConfigPageId::ChatFilters);
        *app.world_mut()
            .resource_mut::<ListPageCursors>()
            .get_mut(ConfigPageId::ChatFilters) = ListCursor { row: 54, top: 41 };
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(ConfigKey::new("chat_filter_system_lv_3_countdowns"), 2);
        app.update();
        let shown = labels(&mut app);
        assert_eq!(shown[0], CHAT_FILTERS.rows[41].label);
        assert_eq!(shown[13], "System Lv. 3 (Countdowns)");
        assert_eq!(pointed(&mut app), [13]);
        let mut icons = app.world_mut().query::<(&ListIconText, &Text)>();
        let last = icons
            .iter(app.world())
            .find(|(s, _)| s.0 == 13)
            .map(|(_, t)| t.0.clone());
        assert_eq!(last.as_deref(), Some("Hold"));
    }

    #[test]
    fn effects_draws_all_rows_and_hides_the_window_on_close() {
        let mut app = app(ConfigPageId::Effects);
        let shown = labels(&mut app);
        assert_eq!(shown[0], "All effects during battle");
        assert_eq!(shown[13], "Non-party PC \u{2192} you");
        assert_eq!(
            app.world().resource::<ConfigPageHelp>().0,
            Some(("Filter".into(), "help 599".into()))
        );
        app.insert_resource(InputMode::Menu(MenuStack::direct(
            MenuKind::ConfigCategories,
        )));
        app.update();
        let mut window = app.world_mut().query_filtered::<&Node, With<ListWindow>>();
        assert_eq!(window.single(app.world()).unwrap().display, Display::None);
        assert_eq!(app.world().resource::<ConfigPageHelp>().0, None);
        assert_eq!(
            pointed(&mut app),
            [0usize; 0],
            "a closed list asks for no pointer"
        );
    }
}
