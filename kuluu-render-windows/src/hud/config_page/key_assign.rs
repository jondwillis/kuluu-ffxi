//! Config > Misc. 2 > Key Assignment: the two "Keyboard" list windows and the
//! Default prompt.
//!
//! Observed on the pinned reference (docs/key-assignment-observations-20261124.json):
//! - Movement and Commands open a list window in the page slot under the
//!   top-bar title "Keyboard". Each row shows its key in brackets and its
//!   action. The window shows 14 rows and one help line.
//! - The list opens on its first row. Up and Down clamp at the ends.
//! - Right and Left move the window by a page
//!   (docs/key-assignment-accepted-keys-observations-20261221.json).
//! - Pressing an assignable key on a row assigns it at once; Enter does
//!   nothing. Escape returns to Misc. 2 on the button that opened the list.
//! - Default asks "Reset keyboard assignment to default?" with the cursor on
//!   No. Yes resets both tables. No and Escape change nothing.
//!
//! The page stays the menu's top entry while a window is open, so its cursor
//! keeps the opening button. [`KeyAssignView`] holds the open window.

use bevy::input::keyboard::KeyCode;
use bevy::prelude::*;

use super::list::{ListCursor, VISIBLE_ROWS};
use super::list_presenter::{spawn_scroll_bar, spawn_title, thumb_extent};
use super::presenter::ConfigPageText;
use super::{open_page, ConfigPageHelp, ConfigPageId, PageKey};
use crate::hud::chrome::menu_frame;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::list_view;
use crate::hud::menu_list::{
    self, MenuList, MenuListRow, MenuListSet, WrappedQuestion, QUESTION_BOX_WIDTH,
};
use crate::hud::style::{self, space, theme, Length};
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::keybinds::assignment::assign_label;
use kuluu_render_ui::keybinds::{AssignList, AssignRow, KeyAssignments, Preset};
use kuluu_render_ui::row_budget::RowBudget;

/// The top-bar title over both list windows.
pub const KEYBOARD_TITLE: &str = "Keyboard";
pub const RESET_QUESTION: &str = "Reset keyboard assignment to default?";

/// Values of the Misc. 2 Key Assignment buttons.
pub const MOVEMENT_BUTTON: u16 = 0;
pub const COMMANDS_BUTTON: u16 = 1;
pub const DEFAULT_BUTTON: u16 = 2;

const KEY_COLUMN: Length = Length::points(44.0);
const ROW_GAP: Length = Length::points(2.0);

/// A window that Key Assignment opened over Misc. 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAssignScreen {
    List(AssignList),
    /// The Default prompt. `yes` is the answer under the cursor.
    ResetPrompt {
        yes: bool,
    },
}

/// The open Key Assignment window, if any, and the list cursor.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyAssignView {
    pub screen: Option<KeyAssignScreen>,
    pub cursor: ListCursor,
    /// Rows the list window's budget allows. `None` before one is laid out.
    pub(super) rows: Option<usize>,
}

/// The tables the windows show, and the keyboard size that picks the
/// Movement rows. The host publishes them from the saved key preset.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct KeyAssignTables {
    pub assignments: KeyAssignments,
    pub preset: Preset,
    /// The character that owns `assignments`.
    pub char_id: Option<u32>,
}

impl KeyAssignTables {
    fn rows(&self, list: AssignList) -> Vec<&'static AssignRow> {
        list.rows(self.preset).collect()
    }
}

/// What one key press asks the host to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAssignOutcome {
    Stay,
    /// Apply the pressed key to this row with [`KeyAssignments::press`].
    Assign {
        list: AssignList,
        row: &'static AssignRow,
        key: KeyCode,
    },
    /// Reset both tables.
    Reset,
}

impl KeyAssignView {
    /// Opens the window a Key Assignment button opens. Other values do
    /// nothing.
    pub fn open(&mut self, button: u16) {
        let screen = match button {
            MOVEMENT_BUTTON => KeyAssignScreen::List(AssignList::Movement),
            COMMANDS_BUTTON => KeyAssignScreen::List(AssignList::Commands),
            DEFAULT_BUTTON => KeyAssignScreen::ResetPrompt { yes: false },
            _ => return,
        };
        *self = Self {
            screen: Some(screen),
            cursor: ListCursor::default(),
            rows: self.rows,
        };
    }

    /// Rows the list window draws and pages by.
    pub fn page_rows(&self) -> usize {
        self.rows.unwrap_or(VISIBLE_ROWS)
    }

    pub fn is_open(&self) -> bool {
        self.screen.is_some()
    }

    /// The list window that is open, if any.
    pub fn list(&self) -> Option<AssignList> {
        match self.screen {
            Some(KeyAssignScreen::List(list)) => Some(list),
            _ => None,
        }
    }

    /// Applies one key press. `key` is the physical key and `nav` the
    /// navigation key the host's bindings resolve it to. In a list an
    /// assignable key assigns before it navigates, so the compact layouts'
    /// letter navigation keys stay assignable.
    pub fn press(
        &mut self,
        tables: &KeyAssignTables,
        key: KeyCode,
        nav: Option<PageKey>,
    ) -> KeyAssignOutcome {
        match self.screen {
            None => KeyAssignOutcome::Stay,
            Some(KeyAssignScreen::List(list)) => {
                let rows = tables.rows(list);
                let last = rows.len().saturating_sub(1);
                self.cursor.row = self.cursor.row.min(last);
                if assign_label(list, key).is_some() {
                    return match rows.get(self.cursor.row) {
                        Some(row) => KeyAssignOutcome::Assign { list, row, key },
                        None => KeyAssignOutcome::Stay,
                    };
                }
                match nav {
                    Some(PageKey::Up) => self.cursor.row = self.cursor.row.saturating_sub(1),
                    Some(PageKey::Down) => self.cursor.row = (self.cursor.row + 1).min(last),
                    Some(PageKey::Right) => {
                        let page = self.page_rows();
                        page_forward(&mut self.cursor, rows.len(), page);
                    }
                    Some(PageKey::Left) => {
                        let page = self.page_rows();
                        page_back(&mut self.cursor, page);
                    }
                    Some(PageKey::Cancel) => self.screen = None,
                    _ => {}
                }
                let page = self.page_rows();
                self.cursor.reveal_rows(rows.len(), page);
                KeyAssignOutcome::Stay
            }
            Some(KeyAssignScreen::ResetPrompt { yes }) => match nav {
                Some(PageKey::Left | PageKey::Right) => {
                    self.screen = Some(KeyAssignScreen::ResetPrompt { yes: !yes });
                    KeyAssignOutcome::Stay
                }
                Some(PageKey::Confirm) => {
                    self.screen = None;
                    if yes {
                        KeyAssignOutcome::Reset
                    } else {
                        KeyAssignOutcome::Stay
                    }
                }
                Some(PageKey::Cancel) => {
                    self.screen = None;
                    KeyAssignOutcome::Stay
                }
                _ => KeyAssignOutcome::Stay,
            },
        }
    }
}

/// Right: the window moves down a page and the cursor keeps its place in it.
/// A page that would leave one row below it takes that row too. On the last
/// page the cursor goes to the last row.
fn page_forward(cursor: &mut ListCursor, len: usize, page: usize) {
    let max_top = len.saturating_sub(page);
    if cursor.top >= max_top {
        cursor.row = len.saturating_sub(1);
        return;
    }
    let slot = cursor.row.saturating_sub(cursor.top);
    let mut top = (cursor.top + page).min(max_top);
    if top + 1 == max_top {
        top = max_top;
    }
    *cursor = ListCursor {
        row: top + slot,
        top,
    };
}

/// Left: the same page up, and on the first page to the first row. The
/// reference sends a cursor on the top row to the bottom of the window when
/// less than a page is above it. This looks like a defect, and it is kept
/// because it was observed twice.
fn page_back(cursor: &mut ListCursor, page: usize) {
    let slot = cursor.row.saturating_sub(cursor.top);
    let (top, slot) = match cursor.top {
        0 => (0, 0),
        top if top >= page => (top - page, slot),
        _ if slot == 0 => (0, page - 1),
        _ => (0, slot),
    };
    *cursor = ListCursor {
        row: top + slot,
        top,
    };
}

/// Draws the Key Assignment windows. Registered by the Config page
/// presenter, in its set.
pub(super) fn add_systems(
    app: &mut App,
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
) {
    list_view::add_scroll_grip(app);
    app.init_resource::<KeyAssignView>()
        .init_resource::<KeyAssignTables>()
        .add_systems(spawn_schedule, (spawn_list_window, spawn_reset_prompt))
        .configure_sets(Update, super::ConfigPagePresenterSet.before(MenuListSet))
        .add_systems(
            Update,
            close_with_page.before(super::ConfigPagePresenterSet),
        );
}

/// The systems that draw the windows, chained after the field page's.
pub(super) fn present_systems() -> impl IntoScheduleConfigs<bevy::ecs::system::ScheduleSystem, ()> {
    (
        show_list_window,
        drag_grip,
        draw_list_rows,
        draw_reset_prompt,
        publish_help,
    )
        .chain()
}

#[derive(Component)]
struct KeyAssignWindow;

#[derive(Component)]
struct KeyAssignTitle;

#[derive(Component)]
struct KeyAssignList;

#[derive(Component, Clone, Copy)]
struct KeyAssignAction(usize);

#[derive(Component)]
struct KeyAssignThumb;

#[derive(Component)]
struct ResetPrompt;

fn spawn_list_window(mut commands: Commands) {
    let (mut node, background, border) = menu_frame();
    node.width = space::LIST_PANE_WIDTH.val();
    node.display = Display::None;
    node.padding = UiRect::axes(Val::ZERO, ROW_GAP.val());
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            KeyAssignWindow,
            HudPlace::at(HudRegion::LeftStack),
            crate::hud::item_screen::CoversCompassClock,
            GlobalZIndex(style::WINDOW_Z),
            node,
            background,
            border,
        ))
        .with_children(|window| {
            spawn_title(window, KeyAssignTitle);
            window
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    padding: UiRect::right(super::list_presenter::HEADING_INDENT.val()),
                    ..default()
                })
                .with_children(|body| {
                    body.spawn((
                        KeyAssignList,
                        RowBudget::new(VISIBLE_ROWS, menu_list::ROW_HEIGHT.pt()),
                        MenuList::default(),
                        Node {
                            flex_direction: FlexDirection::Column,
                            flex_grow: 1.0,
                            ..default()
                        },
                    ))
                    .with_children(|list| {
                        menu_list::spawn_slots(list, VISIBLE_ROWS, |row, slot| {
                            row.with_children(|row| {
                                style::spawn_outlined(
                                    row,
                                    Node {
                                        flex_grow: 1.0,
                                        ..default()
                                    },
                                    KeyAssignAction(slot),
                                    "",
                                    menu_list::LABEL_SIZE,
                                    theme::TEXT,
                                );
                            });
                        });
                    });
                    spawn_scroll_bar(body, KeyAssignThumb);
                });
        });
}

fn spawn_reset_prompt(mut commands: Commands) {
    let (list, mut node, fill, chrome) = menu_list::frame();
    // The reference wraps the question inside its in-game question box.
    menu_list::shape_column_question_box(&mut node);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ResetPrompt,
            WrappedQuestion,
            // The reference prompt stands at the lower left, where the chat
            // log's top edge is.
            HudPlace::at(HudRegion::AboveChat),
            GlobalZIndex(style::WINDOW_Z),
            list,
            node,
            fill,
            chrome,
        ))
        .with_children(|prompt| menu_list::spawn_slots(prompt, 2, |_, _| {}));
}

/// A window left open when the page closes another way, such as a zone
/// change, closes with it.
fn close_with_page(mode: Res<InputMode>, mut view: ResMut<KeyAssignView>) {
    if view.is_open() && open_page(&mode) != Some(ConfigPageId::Misc2) {
        view.screen = None;
    }
}

fn show_list_window(
    view: Res<KeyAssignView>,
    mut window: Query<&mut Node, With<KeyAssignWindow>>,
    mut title: Query<&mut Text, With<KeyAssignTitle>>,
) {
    let list = view.list();
    if let Ok(mut node) = window.single_mut() {
        let want = if list.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    if let (Some(list), Ok(mut text)) = (list, title.single_mut()) {
        if text.0 != list.title() {
            text.0 = list.title().to_string();
        }
    }
}

/// Scrolls the open key list by the pointer.
fn drag_grip(
    mut view: ResMut<KeyAssignView>,
    tables: Res<KeyAssignTables>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<KeyAssignThumb>>,
) {
    let (Some(list), Ok(thumb)) = (view.list(), thumbs.single()) else {
        return;
    };
    let ListCursor { row, top } = view.cursor;
    let total = tables.rows(list).len();
    let next = drag.page_for_own_cursor(thumb, top, row, total, view.page_rows());
    if let Some((top, row)) = next {
        view.cursor = ListCursor { row, top };
    }
}

fn draw_list_rows(
    mut view: ResMut<KeyAssignView>,
    tables: Res<KeyAssignTables>,
    budgets: Query<&RowBudget, With<KeyAssignList>>,
    mut lists: Query<&mut MenuList, With<KeyAssignList>>,
    mut actions: Query<(&KeyAssignAction, &mut Text)>,
    mut thumb: Query<&mut Node, With<KeyAssignThumb>>,
) {
    let Some(list) = view.list() else {
        // A closed list drops its cursor, so the shared pointer leaves it.
        if let Ok(mut menu) = lists.single_mut() {
            if *menu != MenuList::default() {
                *menu = MenuList::default();
            }
        }
        return;
    };
    let rows = tables.rows(list);
    let visible = budgets.single().map_or(VISIBLE_ROWS, RowBudget::visible);
    if view.page_rows() != visible {
        view.rows = Some(visible);
    }
    let mut cursor = view.cursor;
    cursor.reveal_rows(rows.len(), visible);
    if cursor != view.cursor {
        view.cursor = cursor;
    }
    let shown = || rows.iter().skip(cursor.top).take(visible);
    if let Ok(mut menu) = lists.single_mut() {
        let want = MenuList {
            question: None,
            rows: shown()
                .map(|row| MenuListRow {
                    label_width: Some(KEY_COLUMN),
                    ..MenuListRow::new(tables.assignments.key_text(list, row))
                })
                .collect(),
            cursor: cursor.row.checked_sub(cursor.top),
            focused: true,
        };
        if *menu != want {
            *menu = want;
        }
    }
    let labels: Vec<&str> = shown().map(|row| row.label).collect();
    for (slot, mut text) in &mut actions {
        let want = labels.get(slot.0).copied().unwrap_or_default();
        if text.0 != want {
            text.0 = want.to_string();
        }
    }
    if let Ok(mut node) = thumb.single_mut() {
        let (top, height) = thumb_extent(cursor, rows.len(), visible);
        if node.top != top || node.height != height {
            node.top = top;
            node.height = height;
        }
    }
}

fn draw_reset_prompt(
    view: Res<KeyAssignView>,
    mut prompt: Query<(&mut Node, &mut MenuList), With<ResetPrompt>>,
) {
    let Ok((mut node, mut list)) = prompt.single_mut() else {
        return;
    };
    let want = match view.screen {
        Some(KeyAssignScreen::ResetPrompt { yes }) => Some(MenuList {
            question: Some(RESET_QUESTION.into()),
            rows: vec![MenuListRow::pill("Yes"), MenuListRow::pill("No")],
            cursor: Some(usize::from(!yes)),
            focused: true,
        }),
        _ => None,
    };
    menu_list::present_with_min_width(&mut node, &mut list, want, QUESTION_BOX_WIDTH.val());
}

/// The list windows show "Keyboard" and the list's help line. The prompt
/// empties the help bar, as the reference does.
fn publish_help(
    view: Res<KeyAssignView>,
    text: Res<ConfigPageText>,
    mut help: ResMut<ConfigPageHelp>,
) {
    let want = match view.screen {
        None => return,
        Some(KeyAssignScreen::List(list)) => (
            KEYBOARD_TITLE.to_string(),
            text.help
                .get(list.help_entry())
                .unwrap_or_default()
                .to_string(),
        ),
        Some(KeyAssignScreen::ResetPrompt { .. }) => (String::new(), String::new()),
    };
    if help.0.as_ref() != Some(&want) {
        help.0 = Some(want);
    }
}

#[cfg(test)]
mod tests;
