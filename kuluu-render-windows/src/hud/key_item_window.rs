//! The Key Items window.
//!
//! The reference draws the key-item categories and a category's contents in
//! a window at the upper left. The Commands column stays drawn at the right,
//! with Key Items in the cursor colour. Each label follows a bullet, and the
//! window scrolls one row at a time with a bar at its right edge.
//!
//! This plugin owns the window, its viewport and its pointer rows. The menu
//! stack keeps the cursor, and the keyboard handler moves it. The examine
//! prompt with its Yes and No rows, and the item's name and description,
//! replace the list inside this same window, as in the reference.

use crate::hud::list_hover::ListHover;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use super::key_item_detail::KeyItemDescriptions;
use super::layout::{HudPlace, HudRegion};
use super::list_view;
use super::menu::{self, DynamicMenu, MenuRowActivated, DROP_CONFIRM_ENTRIES, KEY_ITEMS_EMPTY};
use super::menu_list::{
    self, AnswerLayout, CursorRow, MenuList, MenuListRow, MenuListSet, RowText, FRAME_PADDING,
};
use super::menu_navigation::MenuNavigationSet;
use super::style;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};

/// Rows the window draws. The category list and a category's contents use
/// the same window height.
const PAGE_ROWS: usize = 8;
const BULLET: &str = "\u{2022} ";
/// The reference rows stand almost twice as far apart as other menu rows.
pub(super) const KEY_ITEM_ROW_HEIGHT: style::Length = style::Length::points(29.0);
/// Room before the pointer, so that the bullets and labels align with the
/// reference columns.
pub(super) const LIST_INDENT: style::Length = style::Length::points(40.0);
/// The examine question starts left of its answers, as in the reference.
const QUESTION_INDENT: style::Length = style::Length::points(22.0);
/// Room above the examine question, its answers' row height and the room
/// between the question and the first answer. The reference stands them lower
/// and further apart than the list rows.
const EXAMINE_TOP: style::Length = style::space::MARGIN.times(1.5);
const EXAMINE_ROW_HEIGHT: style::Length = style::space::MARGIN.times(2.5);
const EXAMINE_ANSWER_GAP: style::Length = style::space::MARGIN;
/// Room that sets the examine answers right of their question. The reference
/// answers stand twice as far from the frame as the question does.
const EXAMINE_ANSWER_INDENT: style::Length = style::space::MARGIN.times(1.5);
/// Orb mark of a not yet examined item: diameter, and room left of it in its
/// row. The reference orb is yellow (sampled 213, 213, 98).
const ORB_SIZE: style::Length = style::Length::points(8.0);
const ORB_LEFT: style::Length = style::Length::points(6.0);
const ORB_RGB: [u8; 3] = [217, 217, 97];
/// Room before the label of an orb row, which keeps it in the bullet rows'
/// label column.
const ORB_LABEL_INSET: style::Length = style::Length::points(12.0);

pub struct KeyItemWindowPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl KeyItemWindowPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for KeyItemWindowPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.init_resource::<DynamicMenu>();
        // The general pane keeps the Commands column behind this window.
        app.world_mut()
            .resource_mut::<DynamicMenu>()
            .key_item_window = true;
        list_view::add_scroll_grip(app);
        app.init_resource::<KeyItemViewport>()
            .add_message::<MenuRowActivated>()
            .add_systems(self.spawn_schedule, spawn_key_item_window)
            .add_systems(Update, drag_key_item_grip.before(update_key_item_window))
            .add_systems(
                Update,
                (
                    update_key_item_window.before(MenuListSet),
                    style_key_item_rows
                        .after(update_key_item_window)
                        .before(MenuListSet),
                    (key_item_window_hover, key_item_window_click)
                        .in_set(MenuNavigationSet::Pointer),
                ),
            );
    }
}

/// Kinds this window draws.
pub(crate) fn is_key_item_list(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::KeyItemCategories | MenuKind::KeyItems { .. }
    )
}

/// Kinds this window draws: the lists, the examine prompt and the detail.
pub(crate) fn is_key_item_view(kind: MenuKind) -> bool {
    is_key_item_list(kind)
        || matches!(
            kind,
            MenuKind::KeyItemExamine { .. } | MenuKind::KeyItemDetail { .. }
        )
}

#[derive(Component)]
struct KeyItemWindow;

#[derive(Component)]
struct KeyItemWindowList;

#[derive(Component, Clone, Copy)]
struct KeyItemWindowRow(usize);

/// The orb mark of one row slot.
#[derive(Component, Clone, Copy)]
struct KeyItemOrb(usize);

#[derive(Component)]
struct KeyItemScrollTrack;

#[derive(Component)]
struct KeyItemScrollThumb;

/// The first drawn row. It resets when the window changes list.
#[derive(Resource, Debug, Default, PartialEq)]
struct KeyItemViewport {
    kind: Option<MenuKind>,
    start: usize,
}

impl KeyItemViewport {
    /// Moves the page just far enough to keep `cursor` drawn.
    fn follow(&mut self, kind: MenuKind, cursor: usize, total: usize) {
        if self.kind != Some(kind) {
            *self = Self {
                kind: Some(kind),
                start: 0,
            };
        }
        let rows = PAGE_ROWS;
        if cursor < self.start {
            self.start = cursor;
        } else if cursor >= self.start + rows {
            self.start = cursor + 1 - rows;
        }
        self.start = self.start.min(total.saturating_sub(rows));
    }
}

/// Pages the key item list while its scroll grip is held.
fn drag_key_item_grip(
    mut mode: ResMut<InputMode>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<KeyItemScrollThumb>>,
    mut viewport: ResMut<KeyItemViewport>,
    scene: Res<SceneState>,
    texts: Option<Res<KeyItemDescriptions>>,
) {
    let Ok(thumb) = thumbs.single() else {
        return;
    };
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    let Some((index, true)) = window_level(stack) else {
        return;
    };
    let kind = stack.levels[index].kind;
    if !is_key_item_list(kind) {
        return;
    }
    let total = list_labels(kind, &scene.snapshot, texts.as_deref()).len();
    let level = &mut stack.levels[index];
    if let Some((start, cursor)) =
        drag.page_for(thumb, viewport.start, level.cursor, total, PAGE_ROWS)
    {
        viewport.start = start;
        level.cursor = cursor;
        mode.set_changed();
    }
}

/// The list level this window draws, and whether it takes input.
fn window_level(stack: &MenuStack) -> Option<(usize, bool)> {
    let index = stack
        .levels
        .iter()
        .rposition(|level| is_key_item_view(level.kind))?;
    Some((index, index + 1 == stack.levels.len()))
}

fn list_labels(
    kind: MenuKind,
    snap: &kuluu_snapshot::SceneSnapshot,
    texts: Option<&KeyItemDescriptions>,
) -> Vec<String> {
    let rows = match kind {
        MenuKind::KeyItemCategories => menu::key_item_category_rows(texts),
        MenuKind::KeyItems { section } => menu::key_item_rows(snap, texts, section),
        MenuKind::KeyItemExamine { .. } => {
            return DROP_CONFIRM_ENTRIES
                .iter()
                .map(|label| label.to_string())
                .collect();
        }
        MenuKind::KeyItemDetail { id } => {
            return super::key_item_detail::key_item_detail_lines(id, texts)
                .into_iter()
                .enumerate()
                .map(|(slot, line)| if slot == 0 { line } else { format!("  {line}") })
                .collect();
        }
        _ => Vec::new(),
    };
    rows.into_iter().map(|row| row.label).collect()
}

/// For a section list, whether each row is a key item not yet examined,
/// from the row's id and the snapshot's seen set.
fn unseen_rows(
    kind: MenuKind,
    snap: &kuluu_snapshot::SceneSnapshot,
    texts: Option<&KeyItemDescriptions>,
) -> Vec<bool> {
    let MenuKind::KeyItems { section } = kind else {
        return Vec::new();
    };
    menu::key_item_rows(snap, texts, section)
        .into_iter()
        .map(|row| match row.action {
            menu::DynamicMenuAction::KeyItem { id } => {
                snap.key_items_seen.binary_search(&id).is_err()
            }
            _ => false,
        })
        .collect()
}

fn spawn_key_item_window(mut commands: Commands) {
    let (mut node, fill, border) = super::chrome::menu_frame();
    node.display = Display::None;
    node.flex_direction = FlexDirection::Row;
    node.min_width = style::space::PANEL_WIDTH.times(3.25).val();
    node.padding = UiRect::vertical(FRAME_PADDING.val());
    node.min_height = KEY_ITEM_ROW_HEIGHT
        .times(PAGE_ROWS as f32)
        .plus(FRAME_PADDING.times(2.0))
        .val();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            KeyItemWindow,
            crate::hud::item_screen::CoversCompassClock,
            HudPlace::at(HudRegion::LeftStack),
            node,
            fill,
            border,
            // The status icons share this cell and must not draw over it.
            GlobalZIndex(super::item_ui::WINDOW_Z),
        ))
        .with_children(|window| {
            window
                .spawn((
                    KeyItemWindowList,
                    MenuList::default(),
                    AnswerLayout::Stacked,
                    RowText::Menu,
                    CursorRow::Bar,
                    Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.0,
                        padding: UiRect::left(LIST_INDENT.val()),
                        ..default()
                    },
                ))
                .with_children(|list| {
                    menu_list::spawn_slots(list, PAGE_ROWS, |row, slot| {
                        row.insert(KeyItemWindowRow(slot))
                            .entry::<Node>()
                            .and_modify(|mut node| node.height = KEY_ITEM_ROW_HEIGHT.val());
                        row.with_children(|row| {
                            row.spawn((
                                KeyItemOrb(slot),
                                Node {
                                    display: Display::None,
                                    position_type: PositionType::Absolute,
                                    left: ORB_LEFT.val(),
                                    top: Val::Percent(50.0),
                                    margin: UiRect::top(ORB_SIZE.times(-0.5).val()),
                                    width: ORB_SIZE.val(),
                                    height: ORB_SIZE.val(),
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                },
                                BackgroundColor(Color::srgb_u8(ORB_RGB[0], ORB_RGB[1], ORB_RGB[2])),
                            ));
                        });
                    });
                });
            list_view::spawn_scrollbar(window, KeyItemScrollTrack, KeyItemScrollThumb);
        });
}

type WindowNode = (
    With<KeyItemWindow>,
    Without<KeyItemWindowList>,
    Without<KeyItemScrollTrack>,
    Without<KeyItemScrollThumb>,
);
type ListNode = (
    With<KeyItemWindowList>,
    Without<KeyItemWindow>,
    Without<KeyItemScrollTrack>,
    Without<KeyItemScrollThumb>,
);
type TrackNode = (
    With<KeyItemScrollTrack>,
    Without<KeyItemWindow>,
    Without<KeyItemWindowList>,
    Without<KeyItemScrollThumb>,
);
type ThumbNode = (
    With<KeyItemScrollThumb>,
    Without<KeyItemWindow>,
    Without<KeyItemWindowList>,
    Without<KeyItemScrollTrack>,
);

fn update_key_item_window(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    texts: Option<Res<KeyItemDescriptions>>,
    mut viewport: ResMut<KeyItemViewport>,
    mut window_q: Query<&mut Node, WindowNode>,
    mut list_q: Query<(&mut MenuList, &mut Node, &mut RowText, &mut CursorRow), ListNode>,
    mut track_q: Query<&mut Node, TrackNode>,
    mut thumb_q: Query<&mut Node, ThumbNode>,
) {
    let (Ok(mut window), Ok((mut list, mut list_node, mut text_role, mut cursor_mark))) =
        (window_q.single_mut(), list_q.single_mut())
    else {
        return;
    };
    let level = match &*mode {
        InputMode::Menu(stack) => {
            window_level(stack).map(|(index, focused)| (stack.levels[index].clone(), focused))
        }
        _ => None,
    };
    let Some((level, focused)) = level else {
        if window.display != Display::None {
            window.display = Display::None;
        }
        // A hidden list must not keep the pointer.
        if *list != MenuList::default() {
            *list = MenuList::default();
        }
        *viewport = KeyItemViewport::default();
        return;
    };
    if window.display != Display::Flex {
        window.display = Display::Flex;
    }
    let rows = PAGE_ROWS;
    let labels = list_labels(level.kind, &scene.snapshot, texts.as_deref());
    let unseen_ids = unseen_rows(level.kind, &scene.snapshot, texts.as_deref());
    // The empty-category text, the prompt and the detail start left of the
    // bullet column of the lists.
    let is_list = is_key_item_list(level.kind);
    let examining = matches!(level.kind, MenuKind::KeyItemExamine { .. });
    let top = if examining {
        EXAMINE_TOP.val()
    } else {
        Val::ZERO
    };
    // The examine answers read as list text. In every state the selected row is pink with no bar.
    let role = if examining {
        RowText::List
    } else {
        RowText::Menu
    };
    text_role.set_if_neq(role);
    cursor_mark.set_if_neq(CursorRow::Tinted(style::theme::CURSOR_ROW_TEXT));
    if list_node.padding.top != top {
        list_node.padding.top = top;
    }
    let indent = if examining {
        QUESTION_INDENT.val()
    } else if labels.is_empty() || !is_list {
        Val::ZERO
    } else {
        LIST_INDENT.val()
    };
    if list_node.padding.left != indent {
        list_node.padding.left = indent;
    }
    if is_list {
        viewport.follow(level.kind, level.cursor, labels.len());
    }
    let want = if let MenuKind::KeyItemExamine { id } = level.kind {
        MenuList {
            question: Some(super::key_item_detail::key_item_examine_prompt(
                id,
                texts.as_deref(),
            )),
            rows: labels.iter().map(MenuListRow::new).collect(),
            cursor: Some(level.cursor).filter(|&slot| slot < labels.len()),
            focused,
        }
    } else if let MenuKind::KeyItemDetail { .. } = level.kind {
        // The detail has no cursor.
        MenuList {
            rows: labels.iter().take(rows).map(MenuListRow::new).collect(),
            focused,
            ..default()
        }
    } else if labels.is_empty() {
        // The reference empty-category text has no cursor.
        MenuList {
            rows: vec![MenuListRow::new(KEY_ITEMS_EMPTY)],
            focused,
            ..default()
        }
    } else {
        MenuList {
            rows: labels
                .iter()
                .skip(viewport.start)
                .take(rows)
                .enumerate()
                .map(|(row, label)| match level.kind {
                    // Item rows bring their own bullet. An unseen item's orb is
                    // drawn as a yellow mark, not as text; seen state comes from
                    // the snapshot by id, never from the label.
                    MenuKind::KeyItems { .. }
                        if unseen_ids
                            .get(viewport.start + row)
                            .copied()
                            .unwrap_or(false) =>
                    {
                        MenuListRow {
                            label_inset: Some(ORB_LABEL_INSET),
                            ..MenuListRow::new(
                                label
                                    .strip_prefix(menu::KEY_ITEM_NEW_ORB)
                                    .unwrap_or(label)
                                    .trim_start(),
                            )
                        }
                    }
                    MenuKind::KeyItems { .. } => MenuListRow::new(label),
                    _ => MenuListRow::new(format!("{BULLET}{label}")),
                })
                .collect(),
            cursor: level
                .cursor
                .checked_sub(viewport.start)
                .filter(|&slot| slot < rows),
            focused,
            ..default()
        }
    };
    if *list != want {
        *list = want;
    }
    if let (Ok(mut track), Ok(mut thumb)) = (track_q.single_mut(), thumb_q.single_mut()) {
        let scrolled = if is_list { labels.len() } else { 0 };
        list_view::apply_scrollbar_page(&mut track, &mut thumb, viewport.start, scrolled, rows);
    }
}

/// Row pitch and marks that follow the drawn list: the detail text uses the
/// plain menu pitch, the examine answers stand right of their question, and orb
/// rows show their mark.
fn style_key_item_rows(
    mode: Res<InputMode>,
    lists: Query<&MenuList, (With<KeyItemWindowList>, Changed<MenuList>)>,
    mut rows: Query<(&KeyItemWindowRow, &mut Node), Without<KeyItemOrb>>,
    mut orbs: Query<(&KeyItemOrb, &mut Node), Without<KeyItemWindowRow>>,
) {
    let Ok(list) = lists.single() else {
        return;
    };
    let kind = match &*mode {
        InputMode::Menu(stack) => window_level(stack).map(|(index, _)| stack.levels[index].kind),
        _ => None,
    };
    let (height, margin) = match kind {
        Some(MenuKind::KeyItemDetail { .. }) => (menu_list::ROW_HEIGHT, style::Length::points(0.0)),
        Some(MenuKind::KeyItemExamine { .. }) => (EXAMINE_ROW_HEIGHT, EXAMINE_ANSWER_INDENT),
        _ => (KEY_ITEM_ROW_HEIGHT, style::Length::points(0.0)),
    };
    let examining = matches!(kind, Some(MenuKind::KeyItemExamine { .. }));
    for (row, mut node) in &mut rows {
        let top = if examining && row.0 == 0 {
            EXAMINE_ANSWER_GAP.val()
        } else {
            Val::ZERO
        };
        if node.margin.top != top {
            node.margin.top = top;
        }
        if node.height != height.val() {
            node.height = height.val();
        }
        if node.margin.left != margin.val() {
            node.margin.left = margin.val();
        }
    }
    for (orb, mut node) in &mut orbs {
        let want = if list
            .rows
            .get(orb.0)
            .is_some_and(|row| row.label_inset.is_some())
        {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
}

/// The list index under a pointer row, when this window takes input.
fn pointed_index(
    stack: &MenuStack,
    viewport: &KeyItemViewport,
    slot: usize,
    snap: &kuluu_snapshot::SceneSnapshot,
    texts: Option<&KeyItemDescriptions>,
) -> Option<usize> {
    let (index, true) = window_level(stack)? else {
        return None;
    };
    let kind = stack.levels[index].kind;
    if matches!(kind, MenuKind::KeyItemDetail { .. }) {
        return None;
    }
    let total = list_labels(kind, snap, texts).len();
    let list_index = if is_key_item_list(kind) {
        viewport.start + slot
    } else {
        slot
    };
    (slot < PAGE_ROWS && list_index < total).then_some(list_index)
}

fn key_item_window_hover(
    mut mode: ResMut<InputMode>,
    scene: Res<SceneState>,
    texts: Option<Res<KeyItemDescriptions>>,
    viewport: Res<KeyItemViewport>,
    mut hover: ListHover,
    rows: Query<(Entity, &Hovered, &KeyItemWindowRow)>,
) {
    let pointed = hover.take(rows.iter().map(|(row, hovered, _)| (row, hovered.0)));
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let Some((_, _, row)) = pointed.and_then(|row| rows.get(row).ok()) else {
        return;
    };
    let Some(index) = pointed_index(stack, &viewport, row.0, &scene.snapshot, texts.as_deref())
    else {
        return;
    };
    if let Some(level) = stack.current_mut().filter(|level| level.cursor != index) {
        level.cursor = index;
    }
}

fn key_item_window_click(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    texts: Option<Res<KeyItemDescriptions>>,
    viewport: Res<KeyItemViewport>,
    rows: Query<&KeyItemWindowRow>,
    mut presses: MessageReader<bevy::picking::events::PointerPress>,
    parents: Query<&ChildOf>,
    mut out: MessageWriter<MenuRowActivated>,
) {
    let pressed = super::primary_pressed_rows(&mut presses, &rows, &parents);
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    for row in pressed {
        if let Some(slot) =
            pointed_index(stack, &viewport, row.0, &scene.snapshot, texts.as_deref())
        {
            out.write(MenuRowActivated {
                slot,
                provider: None,
            });
        }
    }
}

#[cfg(test)]
mod tests;
