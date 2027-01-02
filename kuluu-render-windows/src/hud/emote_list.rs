//! Communication > Emote List: twelve slash names at the lower left, standing
//! on the chat log, the focused emote's help and Manual Sort, as the reference (pin 4cb22de, game
//! 30261102_0, baseline) drew them.
//!
//! The rows stay in [`DynamicMenu`], so the shared cursor keys move through
//! them. This module owns their catalogue and order, and draws the window and
//! the Option box. The input owner resolves the keys.

use crate::hud::window_pane::WindowPane;
use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::emote_list::{open_emote_rows, EmoteListRow};
use ffxi_dat::menu_text::EMOTE_LIST_FILE_ID;
use ffxi_dat::{DatRoot, MenuTextTable};
use kuluu_render_core::dat_root::ItemDatRoot;
use kuluu_render_ui::input_hints::{HintText, InputHints};
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

use super::chrome::{self, apply_panel_chrome};
use super::list_view;
use super::menu::{self, DynamicMenu, DynamicMenuAction, DynamicMenuRow};
use super::menu_list::{self, CursorRow, LeadingArt, MenuList, MenuListRow, MenuListSet, RowText};
use super::style::{self, space};

/// Rows the reference window shows at once.
const VISIBLE_ROWS: usize = 12;

pub const MANUAL_LABEL: &str = "Manual";
/// The Option box line that names the key opening it.
const OPTION_HINT: HintText = HintText::Window("Sort");
const OPTION_TITLE: &str = "Option";
pub const MANUAL_TITLE: &str = "Manual Sort";
const MANUAL_HELP: &str = "Manually rearrange emotes.";
const SOURCE_HELP: &str = "Select emote to move.";
const DESTINATION_HELP: &str = "Select emote to switch with the first.";

/// The first list of the window. A deeper list is named by the key of the row
/// that opens it.
const FIRST_LIST: u8 = 0;
/// Marks the key of a row that is not one emote. The rest is its row number.
const ROW_KEY: u8 = 0x80;

/// A row that stays locked until s2c 0x11A sets its bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmoteLock {
    /// The job emote of this bit, which is the job number less one.
    Job(u8),
    Chair(u8),
}

impl EmoteLock {
    pub fn locked(self, snapshot: &kuluu_snapshot::SceneSnapshot) -> bool {
        let (bits, bit) = match self {
            Self::Job(bit) => (snapshot.emote_jobs.unwrap_or(0), bit),
            Self::Chair(bit) => (snapshot.emote_chairs.unwrap_or(0).into(), bit),
        };
        bits.checked_shr(bit.into()).unwrap_or(0) & 1 == 0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmoteEntry {
    /// The emote id, or [`ROW_KEY`] with the row number for a row that is not
    /// one emote. The Manual order names rows by it.
    pub emote_id: u8,
    /// The slash name, such as `/bow`.
    pub name: String,
    pub help: String,
    /// The list that shows the row.
    pub list: u8,
    /// Enter opens the list named by this row's key.
    pub opens: bool,
    pub lock: Option<EmoteLock>,
}

/// Where the Manual Sort of the window stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmoteSort {
    #[default]
    Browse,
    /// The Option box holds the cursor.
    Option,
    Source,
    /// The emote chosen to move.
    Destination(u8),
}

#[derive(Resource, Default)]
pub struct EmoteListState {
    /// The installed catalogue in its own order.
    pub catalogue: Vec<EmoteEntry>,
    /// The Manual order by emote id; empty for the catalogue order. The host
    /// may keep it across runs.
    pub order: Vec<u8>,
    pub sort: EmoteSort,
    /// First visible row.
    pub top: usize,
    /// The list that is open: 0, or the key of the row that opened it.
    pub list: u8,
    /// The row each list last stood on, by list. A list opens on its row again.
    pub cursors: std::collections::BTreeMap<u8, usize>,
}

impl EmoteListState {
    /// The entries of the open list, in the shown order.
    pub fn open_entries(&self) -> impl Iterator<Item = &EmoteEntry> {
        self.ordered()
            .into_iter()
            .filter(|entry| entry.list == self.list)
    }

    pub fn entry(&self, row: &DynamicMenuRow) -> Option<&EmoteEntry> {
        let key = row_emote(row)?;
        self.catalogue.iter().find(|entry| entry.emote_id == key)
    }

    /// Opens the list of the row keyed `key`, leaving the present one on
    /// `cursor`. Returns the cursor of the opened list.
    pub fn open_list(&mut self, key: u8, cursor: usize) -> usize {
        self.cursors.insert(self.list, cursor);
        self.list = key;
        self.top = 0;
        self.cursors.get(&key).copied().unwrap_or(0)
    }

    /// Returns from a deeper list to the one that opened it, with the cursor
    /// to place there. `None` in the first list.
    pub fn close_list(&mut self, cursor: usize) -> Option<usize> {
        let parent = self
            .catalogue
            .iter()
            .find(|entry| entry.opens && entry.emote_id == self.list)?
            .list;
        Some(self.open_list(parent, cursor))
    }

    /// The catalogue in the shown order. Ids the order does not name follow.
    pub fn ordered(&self) -> Vec<&EmoteEntry> {
        let mut entries: Vec<&EmoteEntry> = self.catalogue.iter().collect();
        entries.sort_by_key(|entry| {
            self.order
                .iter()
                .position(|&id| id == entry.emote_id)
                .unwrap_or(usize::MAX)
        });
        entries
    }

    /// Reinserts `picked` at the row of `shown` numbered `to`, shifting the
    /// rows between by one. An emote that `shown` leaves out, such as a locked
    /// Job emote, keeps its place in the order.
    pub fn move_to(&mut self, shown: &[DynamicMenuRow], picked: u8, to: usize) {
        let rows: Vec<u8> = shown.iter().filter_map(row_emote).collect();
        let Some(from) = rows.iter().position(|&id| id == picked) else {
            return;
        };
        let to = to.min(rows.len() - 1);
        let mut ids: Vec<u8> = self.ordered().iter().map(|entry| entry.emote_id).collect();
        ids.retain(|&id| id != picked);
        let Some(at) = ids.iter().position(|&id| id == rows[to]) else {
            return;
        };
        ids.insert(if to > from { at + 1 } else { at }, picked);
        self.order = ids;
    }

    /// The help bar's title and line, or `None` to keep the menu title.
    pub fn help(
        &self,
        row: Option<&DynamicMenuRow>,
    ) -> (std::option::Option<&'static str>, String) {
        match self.sort {
            EmoteSort::Option => (Some(MANUAL_TITLE), MANUAL_HELP.to_string()),
            EmoteSort::Source => (None, SOURCE_HELP.to_string()),
            EmoteSort::Destination(_) => (None, DESTINATION_HELP.to_string()),
            EmoteSort::Browse => (
                None,
                row.and_then(|row| self.entry(row))
                    .map_or_else(String::new, |e| e.help.clone()),
            ),
        }
    }

    /// Keeps the cursor inside the shown rows.
    fn scroll_to(&mut self, cursor: usize, len: usize) {
        self.top = self
            .top
            .min(cursor)
            .max((cursor + 1).saturating_sub(VISIBLE_ROWS))
            .min(len.saturating_sub(VISIBLE_ROWS));
    }
}

pub fn row_emote(row: &DynamicMenuRow) -> Option<u8> {
    match row.action {
        DynamicMenuAction::Emote { emote_id } => Some(emote_id),
        _ => None,
    }
}

fn emote_for_name(name: &str) -> Option<u8> {
    let word = name.strip_prefix('/')?;
    if word.eq_ignore_ascii_case("jobemote") {
        return Some(ffxi_proto::map::emote::JOB);
    }
    ffxi_vocab::emote_names::id_for_command(word)
}

/// The entries of the window's row table, with their texts. `None` when a
/// text is missing or a row stands in a list that no row opens.
fn catalogue_of_rows(rows: &[EmoteListRow], texts: &MenuTextTable) -> Option<Vec<EmoteEntry>> {
    let key = |row: &EmoteListRow| {
        texts
            .get(row.name)
            .filter(|_| row.parent == FIRST_LIST)
            .and_then(emote_for_name)
            .unwrap_or(ROW_KEY | row.id)
    };
    // The bit of a job or chair row is its place in its list.
    let place = |row: &EmoteListRow| {
        let before = |other: &&EmoteListRow| {
            other.parent == row.parent && other.id < row.id && !other.argument.is_empty()
        };
        rows.iter().filter(before).count() as u8
    };
    rows.iter()
        .map(|row| {
            let list = match row.parent {
                FIRST_LIST => FIRST_LIST,
                parent => key(rows.iter().find(|opener| opener.id == parent)?),
            };
            Some(EmoteEntry {
                emote_id: key(row),
                name: texts.get(row.name)?.to_string(),
                help: texts.get(row.help).unwrap_or_default().to_string(),
                list,
                opens: row.word.is_empty(),
                lock: match row.word.as_str() {
                    "jobemote" => Some(EmoteLock::Job(place(row))),
                    "sitchair" if !row.argument.is_empty() => Some(EmoteLock::Chair(place(row))),
                    _ => None,
                },
            })
        })
        .collect()
}

/// The table pairs each slash name with its help line. Note rows such as
/// `/bell C3` and names with no emote id are left out.
fn catalogue_from(table: &MenuTextTable) -> Vec<EmoteEntry> {
    (0..table.len())
        .step_by(2)
        .filter_map(|index| {
            let name = table.get(u16::try_from(index).ok()?)?;
            Some(EmoteEntry {
                emote_id: emote_for_name(name)?,
                name: name.to_string(),
                help: table
                    .get(u16::try_from(index + 1).ok()?)
                    .unwrap_or_default()
                    .to_string(),
                ..Default::default()
            })
        })
        .collect()
}

/// The names alone, alphabetical, for an install without the table.
pub(super) fn fallback_catalogue() -> Vec<EmoteEntry> {
    let mut entries: Vec<EmoteEntry> = ffxi_vocab::emote_names::EMOTES
        .iter()
        .filter(|&&(id, _)| !ffxi_proto::map::emote::HELM_ONLY.contains(&id))
        .map(|&(id, _)| EmoteEntry {
            emote_id: id,
            name: format!("/{}", menu::emote_command_word(id)),
            ..Default::default()
        })
        .collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    entries
}

fn load_catalogue(
    root: Option<Res<ItemDatRoot>>,
    mut state: ResMut<EmoteListState>,
    mut source: Local<Option<Arc<DatRoot>>>,
) {
    let Some(root) = root.and_then(|r| r.0.clone()) else {
        if state.catalogue.is_empty() {
            state.catalogue = fallback_catalogue();
        }
        return;
    };
    if source.as_ref().is_some_and(|s| Arc::ptr_eq(s, &root)) {
        return;
    }
    let texts = MenuTextTable::open_from_root(&root, EMOTE_LIST_FILE_ID);
    let entries = catalogue_of_rows(&open_emote_rows(&root), &texts)
        .filter(|entries| !entries.is_empty())
        .unwrap_or_else(|| catalogue_from(&texts));
    state.catalogue = if entries.is_empty() {
        fallback_catalogue()
    } else {
        entries
    };
    *source = Some(root);
}

/// The stack that shows the window: the open menu, or the one a pick from the
/// window returns to.
pub fn shown_stack(mode: &InputMode) -> Option<&kuluu_render_ui::input_mode::MenuStack> {
    let stack = match mode.menu_presentation() {
        InputMode::Menu(stack) => stack,
        InputMode::SubTarget(state) => match &*state.return_to {
            InputMode::Menu(stack) => stack,
            _ => return None,
        },
        _ => return None,
    };
    (stack.current()?.kind == MenuKind::EmoteList).then_some(stack)
}

/// Opens the window on the row its first list last stood on, and keeps the row of each list while
/// Manual Sort is not in use
/// (docs/charts/chat-client-side-lines.md#refusals-of-other-menus).
fn remember_row(
    mut mode: ResMut<InputMode>,
    mut state: ResMut<EmoteListState>,
    mut was_open: Local<bool>,
) {
    let opened = !*was_open;
    let shown = shown_stack(&mode).and_then(|stack| stack.current());
    let Some(cursor) = shown.map(|level| level.cursor) else {
        *was_open = false;
        return;
    };
    *was_open = true;
    if opened && cursor == 0 {
        let last = state.open_entries().count().saturating_sub(1);
        let kept = state.cursors.get(&state.list).copied().unwrap_or(0);
        let row = kept.min(last);
        if row == 0 {
            return;
        }
        if let InputMode::Menu(stack) = &mut *mode {
            if let Some(level) = stack.current_mut() {
                level.cursor = row;
            }
        }
        return;
    }
    if state.sort == EmoteSort::Browse && state.cursors.get(&state.list) != Some(&cursor) {
        let list = state.list;
        state.cursors.insert(list, cursor);
    }
}

#[derive(Component)]
struct EmoteWindow;
#[derive(Component)]
struct EmoteRows;
#[derive(Component)]
struct EmoteScrollTrack;
#[derive(Component)]
struct EmoteScrollThumb;
#[derive(Component)]
struct EmoteOptions;
#[derive(Component)]
struct EmoteOptionList;

fn spawn_window(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            EmoteWindow,
            // The reference hides the compass while the list is open.
            super::item_screen::CoversCompassClock,
            super::layout::HudPlace::at(super::layout::HudRegion::AboveChat),
            GlobalZIndex(super::style::WINDOW_Z),
            Node {
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|root| {
            let (list, mut node, fill, border) = menu_list::frame();
            node.display = Display::Flex;
            node.min_width = space::NARROW_LIST_WIDTH.val();
            // The reference marks the cursor emote with pink text and no bar.
            let mark = CursorRow::Tinted(style::theme::CURSOR_ROW_TEXT);
            let pane = (EmoteRows, WindowPane::EmoteList);
            root.spawn((pane, mark, RowText::List, list, node, fill, border))
                .with_children(|pane| {
                    menu_list::spawn_slots_in(pane, RowText::List, VISIBLE_ROWS, |_, _| {});
                    // Out of the column flow: the rail runs down the right
                    // edge beside the rows.
                    pane.spawn(Node {
                        position_type: PositionType::Absolute,
                        top: Val::ZERO,
                        bottom: Val::ZERO,
                        right: Val::ZERO,
                        ..default()
                    })
                    .with_children(|rail| {
                        list_view::spawn_scrollbar(rail, EmoteScrollTrack, EmoteScrollThumb);
                    });
                });
        });
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            EmoteOptions,
            super::layout::HudPlace::at(super::layout::HudRegion::RightMenus),
            style::command_menu_layer(),
            Node {
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|root| {
            let (list, mut node, fill, border) = menu_list::frame();
            node.display = Display::Flex;
            let pane = (EmoteOptionList, WindowPane::EmoteOptions);
            root.spawn((pane, list, node, fill, border))
                .with_children(|pane| {
                    chrome::spawn_title_row(pane, |row| {
                        style::spawn_title(row, (), OPTION_TITLE);
                    });
                    menu_list::spawn_slots(pane, 2, |_, _| {});
                });
        });
}

type FrameFilter = (
    Or<(With<EmoteWindow>, With<EmoteOptions>)>,
    Without<EmoteScrollTrack>,
    Without<EmoteScrollThumb>,
);
type TrackFilter = (
    With<EmoteScrollTrack>,
    Without<EmoteWindow>,
    Without<EmoteOptions>,
    Without<EmoteScrollThumb>,
);
type ThumbFilter = (
    With<EmoteScrollThumb>,
    Without<EmoteWindow>,
    Without<EmoteOptions>,
    Without<EmoteScrollTrack>,
);

/// Pages the list while its scroll grip is held.
fn drag_grip(
    mut mode: ResMut<InputMode>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    thumbs: Query<Entity, With<EmoteScrollThumb>>,
    dynamic: Res<DynamicMenu>,
    mut state: ResMut<EmoteListState>,
) {
    let Ok(thumb) = thumbs.single() else {
        return;
    };
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    let Some(level) = stack.current_mut() else {
        return;
    };
    if level.kind != MenuKind::EmoteList {
        return;
    }
    if let Some((top, cursor)) = drag.page_for(
        thumb,
        state.top,
        level.cursor,
        dynamic.rows.len(),
        VISIBLE_ROWS,
    ) {
        state.top = top;
        level.cursor = cursor;
        mode.set_changed();
    }
}

fn update_window(
    mode: Res<InputMode>,
    hints: Option<Res<InputHints>>,
    dynamic: Res<DynamicMenu>,
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    mut state: ResMut<EmoteListState>,
    mut frame_q: Query<&mut Node, FrameFilter>,
    mut rows_q: Query<&mut MenuList, (With<EmoteRows>, Without<EmoteOptionList>)>,
    mut option_q: Query<&mut MenuList, (With<EmoteOptionList>, Without<EmoteRows>)>,
    mut track_q: Query<&mut Node, TrackFilter>,
    mut thumb_q: Query<&mut Node, ThumbFilter>,
) {
    let hints = hints.as_deref().copied().unwrap_or_default();
    let shown = shown_stack(&mode);
    let want = if shown.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut frame_q {
        if node.display != want {
            node.display = want;
        }
    }
    let Some(cursor) = shown.and_then(|s| s.current()).map(|level| level.cursor) else {
        // A closed window drops the sort in progress and opens at the top.
        if state.sort != EmoteSort::Browse || state.top != 0 || state.list != FIRST_LIST {
            state.sort = EmoteSort::Browse;
            state.top = 0;
            state.list = FIRST_LIST;
        }
        for mut list in rows_q.iter_mut().chain(option_q.iter_mut()) {
            list.set_if_neq(MenuList::default());
        }
        return;
    };
    let len = dynamic.rows.len();
    state.scroll_to(cursor, len);
    let options_focused = state.sort == EmoteSort::Option;
    let picked = match state.sort {
        EmoteSort::Destination(id) => Some(id),
        _ => None,
    };
    let rows: Vec<MenuListRow> = dynamic
        .rows
        .iter()
        .skip(state.top)
        .take(VISIBLE_ROWS)
        .map(|row| {
            let mut out = MenuListRow::new(row.label.clone());
            out.leading_art = Some(LeadingArt::Face);
            out.enabled = !state
                .entry(row)
                .and_then(|entry| entry.lock)
                .zip(scene.as_deref())
                .is_some_and(|(lock, scene)| lock.locked(&scene.snapshot));
            if picked.is_some() && row_emote(row) == picked {
                out.label_tint = Some(super::menu_cell_art::FOCUS_TINT);
            }
            out
        })
        .collect();
    for mut list in &mut rows_q {
        list.set_if_neq(MenuList {
            rows: rows.clone(),
            cursor: Some(cursor - state.top),
            focused: !options_focused,
            ..default()
        });
    }
    for mut list in &mut option_q {
        list.set_if_neq(MenuList {
            rows: vec![
                MenuListRow::new(OPTION_HINT.line(&hints)),
                MenuListRow::pill(MANUAL_LABEL),
            ],
            cursor: options_focused.then_some(1),
            focused: options_focused,
            ..default()
        });
    }
    if let (Ok(mut track), Ok(mut thumb)) = (track_q.single_mut(), thumb_q.single_mut()) {
        list_view::apply_scrollbar_page(&mut track, &mut thumb, state.top, len, VISIBLE_ROWS);
    }
}

/// The one baseline provider of the Emote List window. Without it the shared
/// cursor still walks the rows, and the direct slash emotes are unchanged.
pub struct EmoteListUiPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl EmoteListUiPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for EmoteListUiPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        list_view::add_scroll_grip(app);
        app.init_resource::<EmoteListState>()
            .add_systems(self.spawn_schedule, spawn_window)
            .add_systems(
                Update,
                (
                    load_catalogue.before(menu::refresh_dynamic_menu_rows),
                    remember_row
                        .run_if(resource_exists::<InputMode>)
                        .in_set(super::command_menu::CommandMenuMemorySet)
                        .before(menu::refresh_dynamic_menu_rows),
                    drag_grip
                        .run_if(resource_exists::<InputMode>)
                        .before(update_window),
                    update_window
                        .after(menu::refresh_dynamic_menu_rows)
                        .before(MenuListSet)
                        .before(apply_panel_chrome),
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u8) -> DynamicMenuRow {
        DynamicMenuRow {
            label: String::new(),
            action: DynamicMenuAction::Emote { emote_id: id },
        }
    }

    fn listed(ids: &[u8]) -> EmoteListState {
        EmoteListState {
            catalogue: ids
                .iter()
                .map(|&emote_id| EmoteEntry {
                    emote_id,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    /// The Job emote is hidden while the main job has not unlocked it.
    #[test]
    fn manual_move_keeps_the_place_of_a_hidden_emote() {
        const HIDDEN: u8 = ffxi_proto::map::emote::JOB;
        let mut state = listed(&[1, HIDDEN, 2, 3]);
        state.move_to(&[row(1), row(2), row(3)], 3, 0);
        assert_eq!(state.order, [3, 1, HIDDEN, 2]);
        state.move_to(&[row(3), row(1), row(2)], 3, 1);
        assert_eq!(state.order, [1, 3, HIDDEN, 2]);
        state.move_to(&[row(1), row(3), row(2)], 1, 2);
        assert_eq!(state.order, [3, HIDDEN, 2, 1]);
    }

    fn table_row(id: u8, parent: u8, word: &str, argument: &str) -> EmoteListRow {
        EmoteListRow {
            id,
            name: 0,
            help: 0,
            parent,
            word: word.into(),
            argument: argument.into(),
        }
    }

    #[test]
    fn a_locked_row_waits_for_its_own_bit() {
        let mut snapshot = kuluu_snapshot::SceneSnapshot::default();
        assert!(EmoteLock::Chair(0).locked(&snapshot));
        assert!(EmoteLock::Job(21).locked(&snapshot));
        snapshot.emote_chairs = Some(1 << 11);
        snapshot.emote_jobs = Some(1 << 21);
        assert!(!EmoteLock::Chair(11).locked(&snapshot));
        assert!(EmoteLock::Chair(10).locked(&snapshot));
        assert!(!EmoteLock::Job(21).locked(&snapshot));
        assert!(EmoteLock::Job(40).locked(&snapshot));
    }

    #[test]
    fn a_table_without_texts_gives_no_catalogue() {
        let rows = [table_row(38, 0, "", "")];
        assert_eq!(catalogue_of_rows(&rows, &MenuTextTable::default()), None);
    }

    #[test]
    fn a_deeper_list_returns_to_the_row_that_opened_it() {
        let mut state = listed(&[1, 2]);
        state.catalogue[1].opens = true;
        state.catalogue.push(EmoteEntry {
            emote_id: ROW_KEY | 99,
            list: 2,
            ..Default::default()
        });
        let shown = |state: &EmoteListState| -> Vec<u8> {
            state.open_entries().map(|entry| entry.emote_id).collect()
        };
        assert_eq!(state.close_list(0), None);
        assert_eq!(shown(&state), [1, 2]);
        assert_eq!(state.open_list(2, 1), 0);
        assert_eq!(shown(&state), [ROW_KEY | 99]);
        assert_eq!(state.close_list(5), Some(1));
        assert_eq!(shown(&state), [1, 2]);
        state.top = 3;
        assert_eq!(state.open_list(2, 1), 5);
        assert_eq!(state.top, 0, "each list opens from its top");
    }

    fn emote_menu() -> InputMode {
        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
        stack.push(MenuKind::EmoteList);
        InputMode::Menu(stack)
    }

    fn memory_app(ids: &[u8]) -> App {
        let mut app = App::new();
        app.insert_resource(listed(ids))
            .insert_resource(emote_menu())
            .add_systems(Update, remember_row);
        app.update();
        app
    }

    fn cursor(app: &App) -> usize {
        shown_stack(app.world().resource::<InputMode>())
            .and_then(|stack| stack.current())
            .unwrap()
            .cursor
    }

    fn move_to_row(app: &mut App, row: usize) {
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = row;
        }
        app.update();
    }

    fn close(app: &mut App) {
        app.insert_resource(InputMode::World);
        app.update();
    }

    fn open(app: &mut App) {
        app.insert_resource(emote_menu());
        app.update();
    }

    #[test]
    fn the_window_opens_on_the_row_it_last_stood_on() {
        let mut app = memory_app(&[1, 2, 3, 4]);
        assert_eq!(cursor(&app), 0, "the first opening");
        move_to_row(&mut app, 3);
        close(&mut app);
        open(&mut app);
        assert_eq!(cursor(&app), 3);
        move_to_row(&mut app, 0);
        assert_eq!(cursor(&app), 0, "a move to the top is not an opening");
        close(&mut app);
        open(&mut app);
        assert_eq!(cursor(&app), 0);
    }

    #[test]
    fn a_shorter_list_opens_on_its_last_row() {
        let mut app = memory_app(&[1, 2, 3, 4]);
        move_to_row(&mut app, 3);
        close(&mut app);
        app.world_mut()
            .resource_mut::<EmoteListState>()
            .catalogue
            .truncate(2);
        open(&mut app);
        assert_eq!(cursor(&app), 1);
    }

    #[test]
    fn a_deeper_list_and_manual_sort_leave_the_row_of_the_first_list() {
        let mut app = memory_app(&[1, 2, 3, 4]);
        move_to_row(&mut app, 2);
        app.world_mut().resource_mut::<EmoteListState>().sort = EmoteSort::Source;
        move_to_row(&mut app, 1);
        assert_eq!(app.world().resource::<EmoteListState>().cursors[&0], 2);

        app.world_mut().resource_mut::<EmoteListState>().sort = EmoteSort::Browse;
        app.world_mut()
            .resource_mut::<EmoteListState>()
            .open_list(4, 3);
        move_to_row(&mut app, 1);
        let kept = &app.world().resource::<EmoteListState>().cursors;
        assert_eq!((kept[&0], kept[&4]), (3, 1));
    }

    #[test]
    #[ignore = "requires FFXI_DAT_PATH with the game 30261102_0 emote list"]
    fn installed_rows_form_the_three_deeper_lists() {
        let root = DatRoot::from_env_or_default().unwrap();
        let texts = MenuTextTable::open_from_root(&root, EMOTE_LIST_FILE_ID);
        let entries = catalogue_of_rows(&open_emote_rows(&root), &texts).unwrap();
        let members = |name: &str| {
            let opener = entries
                .iter()
                .find(|entry| entry.opens && entry.name == name)
                .unwrap();
            entries
                .iter()
                .filter(|entry| entry.list == opener.emote_id)
                .collect::<Vec<_>>()
        };
        let first: Vec<&str> = entries
            .iter()
            .filter(|entry| entry.list == FIRST_LIST)
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!((first.len(), first[0]), (51, "/aim"));
        assert_eq!(members("/bell").len(), 25);
        let jobs = members("/jobemote");
        assert_eq!(jobs.len(), 22);
        assert_eq!(jobs[0].lock, Some(EmoteLock::Job(0)));
        assert_eq!(jobs[21].lock, Some(EmoteLock::Job(21)));
        let chairs = members("/sitchair");
        assert_eq!(chairs.len(), 13);
        assert_eq!(chairs[0].lock, None);
        assert_eq!(chairs[1].lock, Some(EmoteLock::Chair(0)));
        assert_eq!(chairs[12].lock, Some(EmoteLock::Chair(11)));
        let mut keys: Vec<u8> = entries.iter().map(|entry| entry.emote_id).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), entries.len(), "every row has its own key");
    }

    #[test]
    fn manual_move_inserts_and_the_inverse_restores() {
        let mut state = listed(&[1, 2, 3]);
        state.move_to(&[row(1), row(2), row(3)], 1, 2);
        assert_eq!(state.order, [2, 3, 1]);
        state.move_to(&[row(2), row(3), row(1)], 1, 0);
        assert_eq!(state.order, [1, 2, 3]);
    }

    #[test]
    fn the_window_scrolls_with_the_shared_scroll_bar() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_window);
        app.update();
        let world = app.world_mut();
        let mut grips = world.query_filtered::<(), (
            With<EmoteScrollThumb>,
            With<kuluu_render_ui::pointer_marks::ScrollGrip>,
        )>();
        assert_eq!(grips.iter(world).count(), 1);
    }

    #[test]
    fn the_cursor_emote_is_tinted_without_a_bar() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_window);
        app.update();
        let world = app.world_mut();
        let mark = *world
            .query_filtered::<&CursorRow, With<EmoteRows>>()
            .single(world)
            .expect("the emote list sets its cursor mark");
        assert_eq!(mark, CursorRow::Tinted(style::theme::CURSOR_ROW_TEXT));
    }

    #[test]
    fn the_window_stands_on_the_chat_log_at_the_narrow_list_width() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_window);
        app.update();
        let world = app.world_mut();
        let place = *world
            .query_filtered::<&super::super::layout::HudPlace, (
                With<EmoteWindow>,
                With<super::super::item_screen::CoversCompassClock>,
            )>()
            .single(world)
            .expect("the window covers the compass");
        assert_eq!(place.region, super::super::layout::HudRegion::AboveChat);
        let width = world
            .query_filtered::<&Node, With<EmoteRows>>()
            .single(world)
            .expect("the list frame")
            .min_width;
        assert_eq!(width, space::NARROW_LIST_WIDTH.val());
    }

    #[test]
    fn the_option_box_carries_the_shared_title() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_window);
        app.update();
        let world = app.world_mut();
        let pane = world
            .query_filtered::<Entity, With<EmoteOptionList>>()
            .single(world)
            .expect("the option box");
        let (title, _) = world
            .query::<(Entity, &Text)>()
            .iter(world)
            .find(|(_, text)| text.0 == OPTION_TITLE)
            .expect("the title");
        let above: Vec<Entity> = std::iter::successors(Some(title), |&entity| {
            world.get::<ChildOf>(entity).map(ChildOf::parent)
        })
        .collect();
        assert!(above
            .iter()
            .any(|&entity| world.get::<chrome::TitleRow>(entity).is_some()));
        assert!(above.contains(&pane));
    }

    #[test]
    fn scroll_keeps_the_cursor_on_the_last_shown_row() {
        let mut state = EmoteListState::default();
        state.scroll_to(12, 40);
        assert_eq!(state.top, 1);
        state.scroll_to(5, 40);
        assert_eq!(state.top, 1);
        state.scroll_to(0, 40);
        assert_eq!(state.top, 0);
    }

    #[test]
    fn catalogue_keeps_slash_names_with_an_emote_and_skips_note_rows() {
        let table = MenuTextTable::from_entries(
            [
                "",
                "",
                "/aim",
                "Aim.",
                "/bow",
                "Bow politely.",
                "/bell C3",
                "C3.",
            ]
            .map(String::from)
            .to_vec(),
        );
        let names: Vec<String> = catalogue_from(&table).into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["/aim", "/bow"]);
    }
}
