//! Macro book editor grid.
//!
//! Book Options Confirm opens two rows of ten buttons at the top, Ctrl1-0 over
//! Alt1-0. Left/Right wrap within a row. Down from Ctrl goes to Alt; Down from
//! Alt goes to the next set's Ctrl row. Up mirrors it through the previous
//! set's Alt row. Sets wrap 1..10. The set shown becomes the active set, and
//! the editor reopens on it with the last slot. Escape returns to the book
//! list. The help names the cursor macro ("Edit Macros" when empty) and the
//! set. An Options box ("+ : Button Edit": Copy, Paste, Delete) sits at the
//! right; the edit window has "+ : Line Edit". While Ctrl or Alt stays down, the
//! grid's Options act on the whole set, and its Paste and Delete ask first.
use crate::hud::chat_panel::segment_chat_line;
use crate::hud::window_pane::{MacroControl, WindowPane};
use bevy::prelude::*;

use crate::hud::chrome::{clear_title, spawn_title_row_at, TitlePlace};
use crate::hud::item_ui::{text_font, theme};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::macro_bar::{
    Macro, MacroLibrary, MacroPaletteLayout, MacroPaletteSize, MacroRow, MACRO_LINES,
    SETS_PER_BOOK, SLOTS_PER_ROW,
};
use crate::hud::macro_menu::MACRO_BOOK_OPTIONS;
use crate::hud::menu::MainPaneRows;
use crate::hud::menu_cell_art::FOCUS_TINT;
use crate::hud::menu_field::{self, MenuField, MenuFieldKind, MenuFieldPlugin};
use crate::hud::menu_list::{self, MenuList, MenuListRow};
use crate::hud::phrase_picker::PhrasePickerView;
use crate::hud::pixel_shape;
use crate::hud::style::{self, space, text_size, Length};
use crate::hud::typography::MenuLabelFace;
use crate::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render_ui::input_mode::{ChatBuffer, InputMode, MenuKind};
pub use kuluu_render_ui::menu_nav::MacroBookAsk;

pub const EDITOR_EMPTY_TITLE: &str = "Edit Macros";
pub const BUTTON_EDIT_LABEL: &str = "Button Edit";
pub const BUTTON_EDIT_OPTIONS: &[&str] = &["Copy", "Paste", "Delete"];
pub const LINE_EDIT_LABEL: &str = "Line Edit";
pub const LINE_EDIT_OPTIONS: &[&str] = &["Copy Line", "Paste Line", "Delete Line"];
/// Help text per option.
pub const BUTTON_EDIT_HELP: &[&str] = &[
    "Copy macro button content into temporary memory.",
    "Paste macro button content from temporary memory.",
    "Delete macro button content.",
];
/// Help text per option of the button box while it acts on the whole set.
pub const SET_EDIT_HELP: &[&str] = &["Copy macro set.", "Paste macro set.", "Delete macro set."];
pub const LINE_EDIT_HELP: &[&str] = &[
    "Copy current command line into temporary memory.",
    "Paste command line from temporary memory.",
    "Delete current command line.",
];
pub const OPTION_COPY: usize = 0;
pub const OPTION_PASTE: usize = 1;
pub const OPTION_DELETE: usize = 2;

/// Unobserved limits (kuluu-next-zdd.8.3): the reference name and line fields.
pub const NAME_MAX: usize = 8;
pub const LINE_MAX: usize = 60;

/// Edit window fields (frames 22-30): Prev, Next, the name, then six lines.
pub const FIELD_PREV: usize = 0;
pub const FIELD_NEXT: usize = 1;
pub const FIELD_NAME: usize = 2;
pub const FIELD_LINE1: usize = 3;
pub const FIELD_LAST: usize = FIELD_LINE1 + MACRO_LINES - 1;

/// One edit window move (frames 23-30). Down from Next and Down on line 6
/// are unobserved: Name and stay.
pub fn edit_field_step(field: usize, key: GridKey) -> usize {
    match key {
        GridKey::Down => match field {
            FIELD_PREV | FIELD_NEXT => FIELD_NAME,
            f if f < FIELD_LAST => f + 1,
            f => f,
        },
        GridKey::Up => match field {
            FIELD_NAME => FIELD_PREV,
            f if f > FIELD_NAME => f - 1,
            f => f,
        },
        GridKey::Right => FIELD_NEXT,
        GridKey::Left if field == FIELD_NEXT => FIELD_PREV,
        GridKey::Left => field,
    }
}

/// Copy/Paste memory for buttons and lines. It lasts for the client session
/// (its lifetime is unobserved); button and line memories are separate.
#[derive(Resource, Debug, Clone, Default)]
pub struct MacroClipboard {
    pub button: Option<Macro>,
    pub line: Option<String>,
}

/// Options box focus: the option row while a box has the cursor, and the row
/// each box reopens on.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MacroOptionsFocus {
    pub button: Option<usize>,
    pub button_last: usize,
    /// The button box acts on the whole set, not on the cursor button.
    pub whole_set: bool,
    pub line: Option<usize>,
    pub line_last: usize,
}

/// One Options cursor move. The row wraps at both ends
/// (docs/charts/ui-menus-cursor-ends.md).
pub fn option_step(row: usize, down: bool) -> usize {
    let count = OPTION_DELETE + 1;
    (row + if down { 1 } else { count - 1 }) % count
}

/// The macro being edited and the field text under edit, if any.
#[derive(Resource, Debug, Clone, Default)]
pub struct MacroEditDraft {
    /// (book, set, slot) the draft belongs to.
    pub target: Option<(u8, u8, usize)>,
    pub draft: Macro,
    pub editing: Option<ChatBuffer>,
}

impl MacroEditDraft {
    pub fn field_text(&self, field: usize) -> &str {
        match field {
            FIELD_NAME => &self.draft.name,
            f if (FIELD_LINE1..=FIELD_LAST).contains(&f) => &self.draft.lines[f - FIELD_LINE1],
            _ => "",
        }
    }

    pub fn set_field(&mut self, field: usize, text: String) {
        match field {
            FIELD_NAME => self.draft.name = text,
            f if (FIELD_LINE1..=FIELD_LAST).contains(&f) => {
                self.draft.lines[f - FIELD_LINE1] = text
            }
            _ => {}
        }
    }
}

/// The help while the edit window is on top (frames 32-54): "Edit Macros"
/// while editing or with no name, else the name. The text is empty, or the
/// focused Line Edit option's help.
pub fn edit_window_help(draft: &MacroEditDraft, line_option: Option<usize>) -> (String, String) {
    let title = if draft.editing.is_some() || draft.draft.name.is_empty() {
        EDITOR_EMPTY_TITLE.to_string()
    } else {
        ffxi_proto::text::display(&draft.draft.name)
    };
    let text = line_option
        .and_then(|row| LINE_EDIT_HELP.get(row))
        .map(|t| t.to_string())
        .unwrap_or_default();
    (title, text)
}

/// The edit window level on top: (book, set, slot, field).
pub fn edit_window_on_top(mode: &InputMode) -> Option<(u8, u8, usize, usize)> {
    match mode {
        InputMode::Menu(stack) => stack.current().and_then(|l| match l.kind {
            MenuKind::MacroEdit { book, set, slot } => {
                Some((book, set, usize::from(slot), l.cursor))
            }
            _ => None,
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridKey {
    Up,
    Down,
    Left,
    Right,
}

/// One grid move: the new set and cursor (`row * 10 + column`).
pub fn editor_step(set: u8, cursor: usize, key: GridKey) -> (u8, usize) {
    let cols = usize::from(SLOTS_PER_ROW);
    let (row, col) = (cursor / cols % 2, cursor % cols);
    let prev_set = (set + SETS_PER_BOOK - 1) % SETS_PER_BOOK;
    let next_set = (set + 1) % SETS_PER_BOOK;
    match key {
        GridKey::Left => (set, row * cols + (col + cols - 1) % cols),
        GridKey::Right => (set, row * cols + (col + 1) % cols),
        GridKey::Down if row == 0 => (set, cols + col),
        GridKey::Down => (next_set, col),
        GridKey::Up if row == 1 => (set, col),
        GridKey::Up => (prev_set, cols + col),
    }
}

/// The editor's help title and text while it is on top.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct MacroEditorHelp(pub Option<(String, String)>);

/// The last grid slot, restored when the editor reopens (frames 64-68).
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MacroEditorMemory {
    pub slot: usize,
    /// The edit window field the cursor was last on; the window reopens there.
    pub field: usize,
}

/// Hosts order this after the menu keys run, so a freshly opened editor and
/// a set change show the right set in the same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct MacroEditorSyncSet;

#[derive(Component)]
struct MacroGridRoot;

#[derive(Component)]
struct MacroGridOptions;

#[derive(Component, Clone, Copy)]
struct GridCell(usize);

#[derive(Component)]
struct GridStrip;

#[derive(Component, Clone, Copy)]
struct GridName(usize);

#[derive(Component, Clone, Copy)]
struct GridKeyLabel(usize);

/// Both Options windows stand in the right menu column. The button one starts
/// below the height of the two button strips.
const BUTTON_OPTIONS_DROP: Length = menu_field::STRIP_HEIGHT
    .times(2.0)
    .plus(space::GUTTER.times(3.0));
/// The reference Options windows close this far below their last row, which
/// makes the button one 74 points tall and the line one 80.
const OPTIONS_BOTTOM: Length = Length::points(9.0);
/// The Prev and Next arrows.
const ARROW_WIDTH: f32 = 18.0;
const ARROW_ROWS: u8 = 9;
/// How far a grid cell's name box runs past the cell's content box. The
/// reference shows "Nomin", which is wider than the content box, and cuts
/// "LeftAns" to "LeftA".
const NAME_OVERHANG: Length = Length::points(1.5);
/// Bevy's default line height, so that a macro name clips to its first line.
const NAME_LINE: Length = text_size::VALUE.times(1.2);

/// Presents the editor grid over [`MacroLibrary`] and keeps the library's
/// active set and the slot memory in step with the editor level.
pub struct MacroEditorPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl MacroEditorPlugin {
    /// `schedule` spawns the grid and edit window. Pass the in-game entry
    /// schedule so a new session recreates the roots after the host's
    /// teardown despawns them.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for MacroEditorPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MenuFieldPlugin>() {
            app.add_plugins(MenuFieldPlugin);
        }
        app.init_resource::<MacroLibrary>()
            .init_resource::<MacroEditorHelp>()
            .init_resource::<MacroEditorMemory>()
            .init_resource::<MacroEditDraft>()
            .init_resource::<MacroClipboard>()
            .init_resource::<MacroOptionsFocus>()
            .init_resource::<MacroPaletteLayout>()
            .init_resource::<YesNoPrompt>()
            .add_systems(
                self.spawn_schedule,
                (
                    spawn_macro_grid,
                    spawn_edit_window,
                    spawn_macro_book_options,
                ),
            )
            .add_systems(
                Update,
                (present_book_options, publish_question).before(menu_list::MenuListSet),
            )
            .add_systems(
                Update,
                (
                    sync_macro_editor,
                    sync_edit_window,
                    update_macro_grid,
                    size_macro_grid,
                    update_edit_window,
                )
                    .chain()
                    .in_set(MacroEditorSyncSet)
                    .before(menu_list::MenuListSet),
            );
    }
}

/// The book Options level on top, its list row, and its cursor:
/// (list row, book, cursor).
pub fn book_options_place(mode: &InputMode) -> Option<(usize, u8, usize)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let top = stack.current()?;
    let MenuKind::MacroBookOptions { book } = top.kind else {
        return None;
    };
    let list = stack.levels.get(stack.levels.len().checked_sub(2)?)?;
    matches!(list.kind, MenuKind::MacroBooks { .. }).then_some((list.cursor, book, top.cursor))
}

/// The book question level on top: (book, ask, cursor).
pub fn book_confirm_on_top(mode: &InputMode) -> Option<(u8, MacroBookAsk, usize)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let level = stack.current()?;
    match level.kind {
        MenuKind::MacroBookConfirm { book, ask } => Some((book, ask, level.cursor.min(1))),
        _ => None,
    }
}

/// The whole-set question on top: (ask, cursor).
pub fn set_confirm_on_top(mode: &InputMode) -> Option<(MacroBookAsk, usize)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let level = stack.current()?;
    match level.kind {
        MenuKind::MacroSetConfirm { ask, .. } => Some((ask, level.cursor.min(1))),
        _ => None,
    }
}

#[derive(Component)]
struct BookOptionsWindow;

/// Spawns the book Options window; it anchors beside the book list row.
fn spawn_macro_book_options(mut commands: Commands) {
    let (list, mut node, fill, border) = menu_list::frame();
    clear_title(&mut node);
    node.position_type = PositionType::Absolute;
    node.right = Val::Percent(100.0);
    node.top = Val::ZERO;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            BookOptionsWindow,
            list,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z + 1),
        ))
        .with_children(|pane| {
            menu_list::spawn_heading(pane, "Options", None);
            menu_list::spawn_slots(pane, MACRO_BOOK_OPTIONS.len(), |_, _| {});
        });
}

/// Draws the book Options window beside its list row while it is open.
fn present_book_options(
    mut commands: Commands,
    mode: Res<InputMode>,
    library: Res<MacroLibrary>,
    rows: MainPaneRows,
    mut window: Query<
        (Entity, Option<&ChildOf>, &mut Node, &mut MenuList),
        With<BookOptionsWindow>,
    >,
) {
    let Ok((entity, parent, mut node, mut list)) = window.single_mut() else {
        return;
    };
    let place = book_options_place(&mode);
    let anchor = place.and_then(|(row, _, _)| rows.at(row));
    if let Some(anchor) = anchor.filter(|a| parent.is_none_or(|p| p.parent() != *a)) {
        commands.entity(entity).insert(ChildOf(anchor));
    }
    let want = place
        .filter(|_| anchor.is_some())
        .map(|(_, _, cursor)| MenuList {
            rows: MACRO_BOOK_OPTIONS
                .iter()
                .map(|label| MenuListRow {
                    enabled: *label != "Paste" || library.book_clipboard.is_some(),
                    ..MenuListRow::pill(*label)
                })
                .collect(),
            cursor: Some(cursor),
            focused: true,
            ..default()
        });
    menu_list::present(&mut node, &mut list, want);
}

fn is_own_question(text: &str) -> bool {
    [MacroBookAsk::Paste, MacroBookAsk::Delete]
        .iter()
        .any(|ask| ask.question() == text || ask.set_question() == text)
}

/// Shows the book or set question in the shared Yes/No window while its level
/// is on top, and clears it when the level leaves.
fn publish_question(mode: Res<InputMode>, mut prompt: ResMut<YesNoPrompt>) {
    let asked = book_confirm_on_top(&mode)
        .map(|(_, ask, cursor)| (ask.question(), cursor))
        .or_else(|| set_confirm_on_top(&mode).map(|(ask, cursor)| (ask.set_question(), cursor)));
    match asked {
        Some((question, cursor)) => {
            let want = (question.to_owned(), cursor);
            if prompt.0.as_ref() != Some(&want) {
                prompt.0 = Some(want);
            }
        }
        None => {
            if prompt
                .0
                .as_ref()
                .is_some_and(|(text, _)| is_own_question(text))
            {
                prompt.0 = None;
            }
        }
    }
}

/// The editor grid level on top: (book, set, cursor).
pub fn editor_on_top(mode: &InputMode) -> Option<(u8, u8, usize)> {
    match mode {
        InputMode::Menu(stack) => stack.current().and_then(|l| match l.kind {
            MenuKind::MacroEditor { book, set } => Some((book, set, l.cursor)),
            _ => None,
        }),
        _ => None,
    }
}

/// The grid to draw: the one on top, or the one under its set question.
fn grid_shown(mode: &InputMode) -> Option<(u8, u8, usize)> {
    if set_confirm_on_top(mode).is_none() {
        return editor_on_top(mode);
    }
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    let under = stack.levels.get(stack.levels.len().checked_sub(2)?)?;
    match under.kind {
        MenuKind::MacroEditor { book, set } => Some((book, set, under.cursor)),
        _ => None,
    }
}

/// The help-bar title over the grid: the name of the cursor macro.
fn grid_title(library: &MacroLibrary, cursor: usize) -> String {
    library
        .active_macro(cursor)
        .map(|m| ffxi_proto::text::display(&m.name))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| EDITOR_EMPTY_TITLE.to_string())
}

fn sync_macro_editor(
    mut mode: ResMut<InputMode>,
    mut library: ResMut<MacroLibrary>,
    mut memory: ResMut<MacroEditorMemory>,
    mut help: ResMut<MacroEditorHelp>,
    mut focus: ResMut<MacroOptionsFocus>,
    mut was_open: Local<bool>,
) {
    let Some((book, set, cursor)) = editor_on_top(mode.bypass_change_detection()) else {
        if focus.button.is_some() {
            focus.button = None;
        }
        if let Some((ask, _)) = set_confirm_on_top(&mode) {
            let row = match ask {
                MacroBookAsk::Paste => OPTION_PASTE,
                MacroBookAsk::Delete => OPTION_DELETE,
            };
            let next = Some((
                grid_title(&library, memory.slot),
                SET_EDIT_HELP[row].to_string(),
            ));
            if help.0 != next {
                help.0 = next;
            }
            return;
        }
        // The grid stays open under its edit window, which moves its cursor.
        if edit_window_on_top(&mode).is_none() {
            *was_open = false;
            // The Options box of a reopened editor starts on Copy.
            if focus.button_last != OPTION_COPY {
                focus.button_last = OPTION_COPY;
            }
            if help.0.is_some() {
                help.0 = None;
            }
        }
        return;
    };
    let (set, cursor) = if *was_open {
        (set, cursor)
    } else {
        // A fresh editor opens on the active set and the remembered slot.
        *was_open = true;
        let (set, slot) = (library.set, memory.slot);
        if let InputMode::Menu(stack) = &mut *mode {
            if let Some(level) = stack.current_mut() {
                level.kind = MenuKind::MacroEditor { book, set };
                level.cursor = slot;
            }
        }
        (set, slot)
    };
    if library.book != book || library.set != set {
        library.book = book;
        library.set = set;
    }
    memory.slot = cursor;
    let title = grid_title(&library, cursor);
    let row_help = if focus.whole_set {
        SET_EDIT_HELP
    } else {
        BUTTON_EDIT_HELP
    };
    // A focused option replaces the set caption with its help (frame 07).
    let text = focus
        .button
        .and_then(|row| row_help.get(row))
        .map(|t| t.to_string())
        .unwrap_or_else(|| library.set_caption());
    let next = Some((title, text));
    if help.0 != next {
        help.0 = next;
    }
}

pub(crate) fn spawn_macro_grid(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            MacroGridRoot,
            WindowPane::MacroGrid,
            HudPlace::at(HudRegion::LeftStack),
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: space::GUTTER.val(),
                display: Display::None,
                // At a large UI Scale the cells share the width that is left.
                min_width: Val::ZERO,
                ..default()
            },
            GlobalZIndex(crate::hud::item_ui::WINDOW_Z),
        ))
        .with_children(|grid| {
            for row in [MacroRow::Ctrl, MacroRow::Alt] {
                let (mut node, fill, border) = menu_field::strip();
                node.min_width = Val::ZERO;
                grid.spawn((GridStrip, node, fill, border))
                    .with_children(|cells| {
                        for col in 0..SLOTS_PER_ROW {
                            spawn_grid_cell(cells, row, col);
                        }
                    });
            }
        });

    spawn_options_window(
        &mut commands,
        (MacroGridOptions, WindowPane::MacroGridOptions),
        BUTTON_OPTIONS_DROP,
        BUTTON_EDIT_LABEL,
        BUTTON_EDIT_OPTIONS.len(),
        MacroControl::ButtonOption,
    );
}

/// The set view's cell width and gap. It follows Config > Misc. 2 Macro Palette
/// Size: the reference draws the cells 80 wide at pitch 86 with Full and 41 at
/// pitch 48 with Compact.
fn grid_cell_size(size: MacroPaletteSize) -> (Length, Length) {
    match size {
        MacroPaletteSize::Full => (size.cell_width(), menu_field::CELL_GAP),
        MacroPaletteSize::Compact => (menu_field::PLATE_WIDTH, menu_field::PLATE_GAP),
    }
}

fn size_macro_grid(
    layout: Res<MacroPaletteLayout>,
    mut strips: Query<&mut Node, (With<GridStrip>, Without<GridCell>)>,
    mut cells: Query<&mut Node, (With<GridCell>, Without<GridStrip>)>,
) {
    let (width, gap) = grid_cell_size(layout.size);
    for mut node in &mut strips {
        if node.column_gap != gap.val() {
            node.column_gap = gap.val();
        }
    }
    for mut node in &mut cells {
        if node.width != width.val() {
            node.width = width.val();
        }
    }
}

/// One button plate: the macro name at the top, its key at the bottom right.
fn spawn_grid_cell(cells: &mut ChildSpawnerCommands, row: MacroRow, col: u8) {
    let slot = row.base() + usize::from(col);
    let (state, mut node, fill, border) = menu_field::field(MenuFieldKind::Plate);
    node.width = grid_cell_size(MacroPaletteSize::default()).0.val();
    node.min_width = Val::ZERO;
    node.flex_shrink = 1.0;
    node.height = menu_field::PLATE_HEIGHT.val();
    node.flex_direction = FlexDirection::Column;
    node.align_items = AlignItems::Stretch;
    node.justify_content = JustifyContent::SpaceBetween;
    cells
        .spawn((
            GridCell(slot),
            MacroControl::Button(slot),
            state,
            node,
            fill,
            border,
        ))
        .with_children(|cell| {
            // The name clips itself: a clipping plate would cut its pointer.
            // Letters that do not fit wrap onto a hidden line, so the name is
            // cut between letters.
            cell.spawn(Node {
                height: NAME_LINE.val(),
                flex_shrink: 0.0,
                margin: UiRect::right((-NAME_OVERHANG).val()),
                overflow: Overflow::clip(),
                align_items: AlignItems::FlexStart,
                ..default()
            })
            .with_children(|name| {
                name.spawn((
                    GridName(slot),
                    MenuLabelFace,
                    Text::new(""),
                    text_font(text_size::VALUE),
                    TextColor(theme::TEXT),
                    TextLayout::linebreak(bevy::text::LineBreak::AnyCharacter),
                    Node {
                        width: Val::Percent(100.0),
                        min_width: Val::ZERO,
                        ..default()
                    },
                    style::text_outline(),
                ));
            });
            cell.spawn((
                GridKeyLabel(slot),
                MenuLabelFace,
                Text::new(row.slot_label(col)),
                text_font(text_size::SMALL),
                TextColor(theme::TEXT),
                Node {
                    align_self: AlignSelf::FlexEnd,
                    ..default()
                },
                style::text_outline(),
            ));
            menu_field::spawn_pointer(cell);
        });
}

/// A titled Options window: the "+ : <name>" line over its pill rows. It draws no
/// focus of its own until the keypad plus gives it input.
fn spawn_options_window(
    commands: &mut Commands,
    marker: impl Bundle,
    drop: Length,
    subtitle: &'static str,
    rows: usize,
    control: fn(usize) -> MacroControl,
) {
    let (list, mut node, fill, border) = menu_list::frame();
    node.margin = UiRect::top(drop.val());
    // The right column's width, whatever the subtitle measures.
    node.width = space::PANEL_WIDTH.val();
    node.padding.bottom = OPTIONS_BOTTOM.val();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            marker,
            HudPlace::at(HudRegion::RightMenus),
            list,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z + 1),
        ))
        .with_children(|pane| {
            menu_list::spawn_heading(pane, "Options", Some(subtitle));
            menu_list::spawn_slots(pane, rows, |row, slot| {
                row.insert(control(slot));
            });
        });
}

/// An Options window's rows. The cursor row is the focused one, or the row the
/// window reopens on; Paste is dim while nothing is copied.
fn options_list(labels: &[&str], focused: Option<usize>, last: usize, can_paste: bool) -> MenuList {
    MenuList {
        question: None,
        rows: labels
            .iter()
            .enumerate()
            .map(|(row, label)| MenuListRow {
                enabled: row != OPTION_PASTE || can_paste,
                ..MenuListRow::pill(*label)
            })
            .collect(),
        cursor: Some(focused.unwrap_or(last)),
        focused: focused.is_some(),
    }
}

/// Opens a draft for a fresh edit window, and publishes its help.
fn sync_edit_window(
    mode: Res<InputMode>,
    library: Res<MacroLibrary>,
    mut draft: ResMut<MacroEditDraft>,
    mut help: ResMut<MacroEditorHelp>,
    mut focus: ResMut<MacroOptionsFocus>,
    mut memory: ResMut<MacroEditorMemory>,
) {
    let Some((book, set, slot, field)) = edit_window_on_top(&mode) else {
        if draft.target.is_some() {
            *draft = MacroEditDraft::default();
        }
        if focus.line.is_some() {
            focus.line = None;
        }
        return;
    };
    if memory.field != field {
        memory.field = field;
    }
    if draft.target != Some((book, set, slot)) {
        // The grid's Options reopen on Copy after the window (frame 37).
        focus.button_last = OPTION_COPY;
        focus.line = None;
        *draft = MacroEditDraft {
            target: Some((book, set, slot)),
            draft: library
                .sets
                .get(&MacroLibrary::set_index(book, set))
                .and_then(|s| s.get(slot))
                .cloned()
                .unwrap_or_default(),
            editing: None,
        };
    }
    let next = Some(edit_window_help(&draft, focus.line));
    if help.0 != next {
        help.0 = next;
    }
}

#[derive(Component)]
pub(crate) struct EditWindowRoot;

#[derive(Component)]
struct EditWindowOptions;

/// The box of one edit window field, by field number.
#[derive(Component, Clone, Copy)]
pub(crate) struct EditField(pub(crate) usize);

#[derive(Component, Clone, Copy)]
#[require(kuluu_render_ui::ui_font::TypedText)]
struct EditFieldText(usize);

#[derive(Component)]
struct EditKeyLabel;

fn spawn_edit_window(mut commands: Commands) {
    let (mut node, fill, border) = crate::hud::chrome::menu_frame();
    node.width = menu_field::FORM_WIDTH.val();
    node.padding = menu_field::form_padding();
    node.row_gap = menu_field::FIELD_GAP.val();
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            EditWindowRoot,
            WindowPane::MacroLines,
            HudPlace::at(HudRegion::LeftStack),
            node,
            fill,
            border,
            GlobalZIndex(crate::hud::item_ui::WINDOW_Z),
        ))
        .with_children(|w| {
            spawn_title_row_at(w, TitlePlace::RightOfCentre, |row| {
                style::spawn_title(row, (), "Macro")
            });
            w.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                height: menu_list::ROW_HEIGHT.val(),
                margin: UiRect::bottom(space::GUTTER.val()),
                ..default()
            })
            .with_children(|row| {
                spawn_header_label(row, FIELD_PREV, "Prev", true);
                spawn_header_label(row, FIELD_NEXT, "Next", false);
            });
            w.spawn(Node {
                column_gap: menu_field::KEY_NAME_GAP.val(),
                // Sets the lines off from the key plate and the name.
                margin: UiRect::bottom(space::GUTTER.times(3.0).val()),
                ..default()
            })
            .with_children(|row| {
                let (state, mut node, fill, border) = menu_field::field(MenuFieldKind::Plate);
                node.width = menu_field::KEY_PLATE_WIDTH.val();
                node.height = menu_field::FIELD_HEIGHT.val();
                node.justify_content = JustifyContent::Center;
                row.spawn((state, node, fill, border))
                    .with_children(|plate| {
                        plate.spawn((
                            EditKeyLabel,
                            Text::new(""),
                            text_font(text_size::NAME),
                            TextColor(theme::TEXT),
                            style::text_outline(),
                        ));
                    });
                spawn_text_field(row, FIELD_NAME, menu_field::NAME_FIELD_WIDTH.val());
            });
            for field in FIELD_LINE1..=FIELD_LAST {
                spawn_text_field(w, field, Val::Percent(100.0));
            }
        });

    spawn_options_window(
        &mut commands,
        (EditWindowOptions, WindowPane::MacroLineOptions),
        Length::points(0.0),
        LINE_EDIT_LABEL,
        LINE_EDIT_OPTIONS.len(),
        MacroControl::LineOption,
    );
}

/// Prev or Next, with the arrow on its outer side.
fn spawn_header_label(row: &mut ChildSpawnerCommands, field: usize, label: &str, leads: bool) {
    let (state, mut node, fill, border) = menu_field::field(MenuFieldKind::Label);
    node.column_gap = space::GUTTER.val();
    let arrow = |head: &mut ChildSpawnerCommands| {
        pixel_shape::spawn_shape(
            head,
            ARROW_WIDTH,
            f32::from(ARROW_ROWS),
            &pixel_shape::side_triangle(ARROW_WIDTH, ARROW_ROWS, leads),
            theme::DANGER,
        );
    };
    let field_mark = (EditField(field), MacroControl::Field(field));
    row.spawn((field_mark, state, node, fill, border))
        .with_children(|head| {
            if leads {
                arrow(head);
            }
            head.spawn((
                EditFieldText(field),
                MenuLabelFace,
                Text::new(label),
                text_font(text_size::NAME),
                TextColor(theme::TEXT),
                style::text_outline(),
            ));
            if !leads {
                arrow(head);
            }
            menu_field::spawn_pointer(head);
        });
}

/// The name box or one command line box.
fn spawn_text_field(parent: &mut ChildSpawnerCommands, field: usize, width: Val) {
    let (state, mut node, fill, border) = menu_field::field(MenuFieldKind::Text);
    node.width = width;
    node.height = menu_field::FIELD_HEIGHT.val();
    node.padding = UiRect::horizontal(menu_field::FIELD_INSET.val());
    let field_mark = (EditField(field), MacroControl::Field(field));
    parent
        .spawn((field_mark, state, node, fill, border))
        .with_children(|f| {
            f.spawn((
                EditFieldText(field),
                Text::new(""),
                text_font(text_size::NAME),
                TextColor(theme::TEXT),
                TextLayout::no_wrap(),
            ));
            menu_field::spawn_pointer(f);
        });
}

/// The shown text of a field, its phrases marked: the edit buffer with a caret
/// while editing.
fn field_display(draft: &MacroEditDraft, field: usize, cursor: usize) -> String {
    match (&draft.editing, field == cursor) {
        (Some(buffer), true) => {
            let at = buffer.cursor();
            format!(
                "{}|{}",
                ffxi_proto::text::display_marked(&buffer.text[..at]),
                ffxi_proto::text::display_marked(&buffer.text[at..])
            )
        }
        _ => ffxi_proto::text::display_marked(draft.field_text(field)),
    }
}

/// A field's coloured runs. `preview` is the open phrase list's highlighted
/// entry, drawn after the caret of the line under edit.
fn field_runs(
    draft: &MacroEditDraft,
    field: usize,
    cursor: usize,
    preview: Option<&str>,
) -> Vec<(String, Color)> {
    let (Some(buffer), Some(preview), true) = (&draft.editing, preview, field == cursor) else {
        return segment_chat_line(&field_display(draft, field, cursor), theme::TEXT);
    };
    let (before, after) = buffer.text.split_at(buffer.cursor());
    let before = format!("{}|", ffxi_proto::text::display_marked(before));
    let mut runs = segment_chat_line(&before, theme::TEXT);
    runs.push((preview.to_owned(), style::theme::CHAT_DRAFT_PREVIEW));
    if !after.is_empty() {
        let after = ffxi_proto::text::display_marked(after);
        runs.extend(segment_chat_line(&after, theme::TEXT));
    }
    runs
}

/// Writes a field's text. A line of more than one run takes one span for each,
/// so that phrase brackets and the preview keep their colours.
fn set_field_text(
    commands: &mut Commands,
    entity: Entity,
    text: &mut Mut<Text>,
    mut runs: Vec<(String, Color)>,
) {
    let plain = if runs.len() == 1 {
        runs.pop().map(|(run, _)| run).unwrap_or_default()
    } else {
        String::new()
    };
    text.0 = plain;
    // Removing the last span removes `Children`, which Bevy's text change
    // detection does not see, so the write above must always mark a change.
    commands
        .entity(entity)
        .despawn_related::<Children>()
        .with_children(|line| {
            for (run, colour) in runs {
                line.spawn((
                    TextSpan::new(run),
                    text_font(text_size::NAME),
                    TextColor(colour),
                ));
            }
        });
}

#[allow(clippy::type_complexity)]
fn update_edit_window(
    mut commands: Commands,
    mode: Res<InputMode>,
    draft: Res<MacroEditDraft>,
    mut root_q: Query<&mut Node, (With<EditWindowRoot>, Without<EditWindowOptions>)>,
    mut options_q: Query<(&mut MenuList, &mut Node), With<EditWindowOptions>>,
    mut field_q: Query<(&EditField, &mut MenuField)>,
    mut text_q: Query<(Entity, &EditFieldText, &mut Text, &mut TextColor), Without<EditKeyLabel>>,
    mut key_q: Query<&mut Text, (With<EditKeyLabel>, Without<EditFieldText>)>,
    focus: Res<MacroOptionsFocus>,
    clipboard: Res<MacroClipboard>,
    picker: Option<Res<PhrasePickerView>>,
) {
    let open = edit_window_on_top(&mode);
    let display = if open.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut root_q {
        if node.display != display {
            node.display = display;
        }
    }
    let want = open.map(|_| {
        options_list(
            LINE_EDIT_OPTIONS,
            focus.line,
            focus.line_last,
            clipboard.line.is_some(),
        )
    });
    for (mut list, mut node) in &mut options_q {
        menu_list::present(&mut node, &mut list, want.clone());
    }
    let Some((_, _, slot, cursor)) = open else {
        for (_, mut state) in &mut field_q {
            MenuField::set(&mut state, false, false);
        }
        return;
    };
    // The phrase list and the Options window each take input from the lines: the edited line stays lit and loses
    // its pointer.
    let fields_have_input =
        focus.line.is_none() && picker.as_ref().is_none_or(|view| view.position.is_none());
    for (field, mut state) in &mut field_q {
        let lit = field.0 == cursor;
        MenuField::set(&mut state, lit, lit && fields_have_input);
    }
    let picker_changed = picker.as_ref().is_some_and(|view| view.is_changed());
    if !mode.is_changed() && !draft.is_changed() && !picker_changed {
        return;
    }
    let preview = picker.as_ref().and_then(|view| view.preview.as_deref());
    for (entity, field, mut text, mut color) in &mut text_q {
        if field.0 >= FIELD_NAME {
            let runs = field_runs(&draft, field.0, cursor, preview);
            set_field_text(&mut commands, entity, &mut text, runs);
        }
        color.0 = if field.0 == cursor && field.0 < FIELD_NAME {
            FOCUS_TINT
        } else {
            theme::TEXT
        };
    }
    let row = if slot < usize::from(SLOTS_PER_ROW) {
        MacroRow::Ctrl
    } else {
        MacroRow::Alt
    };
    let label = row.slot_label((slot % usize::from(SLOTS_PER_ROW)) as u8);
    // The window writes "Ctrl 1"/"Alt 5" with a space (frame 22).
    let label = label.replacen("Ctrl", "Ctrl ", 1);
    for mut text in &mut key_q {
        if **text != label {
            **text = label.clone();
        }
    }
}

#[allow(clippy::type_complexity)]
fn update_macro_grid(
    mode: Res<InputMode>,
    library: Res<MacroLibrary>,
    mut root_q: Query<&mut Node, (With<MacroGridRoot>, Without<MacroGridOptions>)>,
    mut options_q: Query<(&mut MenuList, &mut Node), With<MacroGridOptions>>,
    mut cell_q: Query<(&GridCell, &mut MenuField)>,
    mut name_q: Query<(&GridName, &mut Text), Without<GridKeyLabel>>,
    mut key_q: Query<(&GridKeyLabel, &mut TextColor), Without<GridName>>,
    focus: Res<MacroOptionsFocus>,
    clipboard: Res<MacroClipboard>,
) {
    let open = grid_shown(&mode);
    let display = if open.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut root_q {
        if node.display != display {
            node.display = display;
        }
    }
    let want = open.map(|_| {
        options_list(
            BUTTON_EDIT_OPTIONS,
            focus.button,
            focus.button_last,
            if focus.whole_set {
                library.set_clipboard.is_some()
            } else {
                clipboard.button.is_some()
            },
        )
    });
    for (mut list, mut node) in &mut options_q {
        menu_list::present(&mut node, &mut list, want.clone());
    }
    let Some((_, _, cursor)) = open else {
        for (_, mut state) in &mut cell_q {
            MenuField::set(&mut state, false, false);
        }
        return;
    };
    let grid_has_input = focus.button.is_none() && set_confirm_on_top(&mode).is_none();
    for (cell, mut state) in &mut cell_q {
        let lit = cell.0 == cursor;
        MenuField::set(&mut state, lit, lit && grid_has_input);
    }
    if !mode.is_changed() && !library.is_changed() {
        return;
    }
    for (name, mut text) in &mut name_q {
        let label = library
            .active_macro(name.0)
            .map(|m| ffxi_proto::text::display(&m.name))
            .unwrap_or_default();
        if **text != label {
            **text = label;
        }
    }
    for (key, mut color) in &mut key_q {
        color.0 = if key.0 == cursor {
            FOCUS_TINT
        } else {
            theme::TEXT
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::chrome::PanelChrome;
    use kuluu_render_ui::input_mode::MenuStack;

    #[test]
    fn the_options_row_wraps_at_both_ends() {
        assert_eq!(option_step(OPTION_COPY, true), OPTION_PASTE);
        assert_eq!(option_step(OPTION_DELETE, true), OPTION_COPY);
        assert_eq!(option_step(OPTION_COPY, false), OPTION_DELETE);
    }

    /// The reference keeps "Nomin" and cuts "LeftAns" to "LeftA" and "Right..."
    /// to "Right" in a set grid cell.
    #[test]
    fn the_name_box_holds_the_widest_name_the_reference_shows_and_no_more() {
        let width =
            |name| kuluu_render_ui::ui_font::menu_text_width_px(name, text_size::VALUE.pt());
        let border = 2.0;
        let name_box = menu_field::PLATE_WIDTH.pt() - border + NAME_OVERHANG.pt();
        assert!(width("Nomin") <= name_box);
        assert!(width("SoloPl") <= name_box);
        assert!(width("LeftAn") > name_box);
        assert!(width("RightT") > name_box);
    }

    /// Frames 09-20: row wrap, row changes, and set paging through the edges.
    #[test]
    fn grid_moves_wrap_rows_and_page_sets() {
        assert_eq!(editor_step(0, 0, GridKey::Right), (0, 1));
        assert_eq!(editor_step(0, 1, GridKey::Down), (0, 11));
        assert_eq!(editor_step(0, 11, GridKey::Left), (0, 10));
        assert_eq!(editor_step(0, 10, GridKey::Left), (0, 19));
        assert_eq!(editor_step(0, 19, GridKey::Up), (0, 9));
        assert_eq!(editor_step(0, 9, GridKey::Up), (9, 19));
        assert_eq!(editor_step(9, 19, GridKey::Down), (0, 9));
        assert_eq!(editor_step(0, 9, GridKey::Right), (0, 0));
    }

    /// Frames 23-30: Prev -> Name -> Line 1; Right -> Next; Left -> Prev.
    #[test]
    fn edit_fields_follow_the_reference_moves() {
        assert_eq!(edit_field_step(FIELD_PREV, GridKey::Down), FIELD_NAME);
        assert_eq!(edit_field_step(FIELD_NAME, GridKey::Down), FIELD_LINE1);
        assert_eq!(edit_field_step(FIELD_LINE1, GridKey::Right), FIELD_NEXT);
        assert_eq!(edit_field_step(FIELD_NEXT, GridKey::Left), FIELD_PREV);
        assert_eq!(edit_field_step(FIELD_LINE1, GridKey::Up), FIELD_NAME);
        assert_eq!(edit_field_step(FIELD_NAME, GridKey::Up), FIELD_PREV);
        assert_eq!(edit_field_step(FIELD_LAST, GridKey::Down), FIELD_LAST);
    }

    #[test]
    fn the_set_view_cells_follow_the_palette_size() {
        let mut app = app();
        for (size, width, gap) in [
            (
                MacroPaletteSize::Full,
                menu_field::CELL_WIDTH,
                menu_field::CELL_GAP,
            ),
            (
                MacroPaletteSize::Compact,
                menu_field::PLATE_WIDTH,
                menu_field::PLATE_GAP,
            ),
        ] {
            app.world_mut().resource_mut::<MacroPaletteLayout>().size = size;
            app.update();
            let mut cells = app.world_mut().query_filtered::<&Node, With<GridCell>>();
            assert!(cells.iter(app.world()).all(|n| n.width == width.val()));
            let mut strips = app.world_mut().query_filtered::<&Node, With<GridStrip>>();
            assert!(strips.iter(app.world()).all(|n| n.column_gap == gap.val()));
        }
    }

    #[test]
    fn a_macro_name_is_cut_between_letters() {
        let mut app = app();
        app.update();
        let mut names = app
            .world_mut()
            .query_filtered::<(&TextLayout, &ChildOf), With<GridName>>();
        let found: Vec<(bevy::text::LineBreak, Entity)> = names
            .iter(app.world())
            .map(|(layout, parent)| (layout.linebreak, parent.parent()))
            .collect();
        assert!(!found.is_empty());
        for (linebreak, holder) in found {
            assert_eq!(linebreak, bevy::text::LineBreak::AnyCharacter);
            let node = app.world().get::<Node>(holder).unwrap();
            assert_eq!(
                (node.height, node.overflow),
                (NAME_LINE.val(), Overflow::clip())
            );
        }
    }

    #[test]
    fn the_editor_windows_take_their_places_from_hud_regions() {
        let mut app = app();
        app.update();
        let mut windows = app.world_mut().query_filtered::<(&HudPlace, &Node), Or<(
            With<MacroGridRoot>,
            With<EditWindowRoot>,
            With<MacroGridOptions>,
            With<EditWindowOptions>,
        )>>();
        let placed: Vec<_> = windows.iter(app.world()).collect();
        assert_eq!(placed.len(), 4);
        assert!(placed
            .iter()
            .all(|(_, node)| node.position_type == PositionType::Relative));
        let right = placed
            .iter()
            .filter(|(place, _)| place.region == HudRegion::RightMenus)
            .count();
        assert_eq!(right, 2);
    }

    #[test]
    fn both_options_windows_are_one_right_column_wide() {
        let mut app = app();
        app.update();
        let mut windows = app
            .world_mut()
            .query_filtered::<&Node, Or<(With<MacroGridOptions>, With<EditWindowOptions>)>>();
        let nodes: Vec<(Val, Val)> = windows
            .iter(app.world())
            .map(|node| (node.width, node.padding.bottom))
            .collect();
        assert_eq!(nodes, [(space::PANEL_WIDTH.val(), OPTIONS_BOTTOM.val()); 2]);
    }

    #[test]
    fn edit_help_names_the_macro_unless_editing() {
        let mut draft = MacroEditDraft::default();
        assert_eq!(edit_window_help(&draft, None).0, "Edit Macros");
        draft.draft.name = "KT".to_string();
        assert_eq!(
            edit_window_help(&draft, None),
            ("KT".to_string(), String::new())
        );
        assert_eq!(
            edit_window_help(&draft, Some(OPTION_DELETE)).1,
            "Delete current command line."
        );
        draft.editing = Some(ChatBuffer::with_prefix("KT"));
        assert_eq!(edit_window_help(&draft, None).0, "Edit Macros");
    }

    #[test]
    fn opening_the_edit_window_copies_the_slot_into_a_draft() {
        let mut app = app();
        let mut set = vec![Macro::default(); 20];
        set[14].name = "KT".to_string();
        app.world_mut()
            .resource_mut::<MacroLibrary>()
            .sets
            .insert(MacroLibrary::set_index(0, 9), set);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::MacroEditor { book: 0, set: 9 });
        stack.push(MenuKind::MacroEdit {
            book: 0,
            set: 9,
            slot: 14,
        });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        let draft = app.world().resource::<MacroEditDraft>();
        assert_eq!(draft.target, Some((0, 9, 14)));
        assert_eq!(draft.draft.name, "KT");
        assert_eq!(
            app.world().resource::<MacroEditorHelp>().0,
            Some(("KT".to_string(), String::new()))
        );
    }

    /// The open list's highlighted entry shows at the caret of the edited line
    /// only, in the chat line's preview colour.
    #[test]
    fn the_edited_line_previews_the_highlighted_phrase() {
        let mut draft = MacroEditDraft::default();
        draft.draft.lines[1] = "/p".to_string();
        draft.editing = Some(ChatBuffer::with_prefix("/s "));
        let runs = field_runs(&draft, FIELD_LINE1, FIELD_LINE1, Some("Hello!"));
        assert_eq!(
            runs,
            [
                ("/s |".to_string(), theme::TEXT),
                ("Hello!".to_string(), style::theme::CHAT_DRAFT_PREVIEW),
            ]
        );
        assert_eq!(
            field_runs(&draft, FIELD_LINE1 + 1, FIELD_LINE1, Some("Hello!")),
            [("/p".to_string(), theme::TEXT)]
        );
    }

    /// A line that loses its phrase spans must be laid out again, or the old
    /// phrase stays drawn.
    #[test]
    fn an_empty_line_after_a_phrase_line_is_marked_changed() {
        #[derive(Resource, Default)]
        struct Changed(bool);
        fn watch(texts: Query<(&EditFieldText, Ref<Text>)>, mut changed: ResMut<Changed>) {
            changed.0 = texts
                .iter()
                .any(|(field, text)| field.0 == FIELD_LINE1 && text.is_changed());
        }
        let mut app = app();
        app.init_resource::<Changed>()
            .add_systems(Update, watch.after(MacroEditorSyncSet));
        let mut set = vec![Macro::default(); 20];
        set[0].lines[0] = ffxi_proto::autotranslate::draft_token(1, 2).to_string();
        app.world_mut()
            .resource_mut::<MacroLibrary>()
            .sets
            .insert(MacroLibrary::set_index(0, 0), set);
        let show = |app: &mut App, slot: u8| {
            let mut stack = MenuStack::root();
            stack.push(MenuKind::MacroEditor { book: 0, set: 0 });
            stack.push(MenuKind::MacroEdit {
                book: 0,
                set: 0,
                slot,
            });
            *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
            app.update();
        };
        show(&mut app, 0);
        app.update();
        assert!(!app.world().resource::<Changed>().0);
        show(&mut app, 1);
        assert!(app.world().resource::<Changed>().0);
    }

    /// A focused option's help replaces the set
    /// caption, and the box reopens on Copy after the edit window.
    #[test]
    fn button_options_help_and_reopen_row() {
        let mut app = app();
        open(&mut app, 0);
        app.update();
        app.world_mut().resource_mut::<MacroOptionsFocus>().button = Some(OPTION_PASTE);
        app.update();
        assert_eq!(
            app.world().resource::<MacroEditorHelp>().0,
            Some((
                "Edit Macros".to_string(),
                "Paste macro button content from temporary memory.".to_string()
            ))
        );
        {
            let mut focus = app.world_mut().resource_mut::<MacroOptionsFocus>();
            focus.button = None;
            focus.button_last = OPTION_PASTE;
        }
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.push(MenuKind::MacroEdit {
                book: 0,
                set: 0,
                slot: 0,
            });
        }
        app.update();
        assert_eq!(
            app.world().resource::<MacroOptionsFocus>().button_last,
            OPTION_COPY
        );
    }

    #[test]
    fn a_closed_editor_reopens_its_options_on_copy() {
        let mut app = app();
        open(&mut app, 0);
        app.update();
        app.world_mut()
            .resource_mut::<MacroOptionsFocus>()
            .button_last = OPTION_PASTE;
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(
            app.world().resource::<MacroOptionsFocus>().button_last,
            OPTION_COPY
        );
    }

    #[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
    struct EnterGame;

    fn app() -> App {
        let mut app = App::new();
        app.insert_resource(InputMode::World);
        app.init_schedule(EnterGame);
        app.add_plugins(MacroEditorPlugin::new(EnterGame));
        app.world_mut().run_schedule(EnterGame);
        app
    }

    fn open(app: &mut App, book: u8) {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::MacroBooks { page: 0 });
        stack.push(MenuKind::MacroEditor { book, set: 0 });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
    }

    fn top(app: &App) -> (MenuKind, usize) {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.current().map(|l| (l.kind, l.cursor)).unwrap(),
            _ => panic!("menu closed"),
        }
    }

    /// Frames 64-68: the editor reopens on the active set with the last slot,
    /// and the set shown becomes the active set.
    #[test]
    fn editor_reopens_on_the_active_set_and_last_slot() {
        let mut app = app();
        app.world_mut().resource_mut::<MacroLibrary>().set = 9;
        app.world_mut().resource_mut::<MacroEditorMemory>().slot = 14;
        open(&mut app, 2);
        app.update();
        assert_eq!(top(&app), (MenuKind::MacroEditor { book: 2, set: 9 }, 14));
        let library = app.world().resource::<MacroLibrary>();
        assert_eq!((library.book, library.set), (2, 9));
        assert_eq!(
            app.world().resource::<MacroEditorHelp>().0,
            Some((
                "Edit Macros".to_string(),
                "Macro Set Book03 (#10)".to_string()
            ))
        );

        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            let level = stack.current_mut().unwrap();
            level.kind = MenuKind::MacroEditor { book: 2, set: 0 };
            level.cursor = 3;
        }
        app.update();
        assert_eq!(app.world().resource::<MacroLibrary>().set, 0);
        assert_eq!(app.world().resource::<MacroEditorMemory>().slot, 3);

        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(app.world().resource::<MacroEditorHelp>().0, None);
    }

    #[test]
    fn the_grid_keeps_the_cursor_the_edit_window_left_it_on() {
        let mut app = app();
        open(&mut app, 0);
        app.update();
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.push(MenuKind::MacroEdit {
                book: 0,
                set: 0,
                slot: 0,
            });
        }
        app.update();
        // A Next step in the window moves the grid level under it.
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            let below = stack.levels.len() - 2;
            stack.levels[below].cursor = 2;
        }
        app.update();
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.pop();
        }
        app.update();

        assert_eq!(top(&app), (MenuKind::MacroEditor { book: 0, set: 0 }, 2));
        assert_eq!(app.world().resource::<MacroEditorMemory>().slot, 2);
    }

    #[test]
    fn button_paste_is_dim_until_a_button_is_copied() {
        let mut app = app();
        open(&mut app, 0);
        app.update();
        let rows = |app: &mut App| {
            app.world_mut()
                .query_filtered::<&MenuList, With<MacroGridOptions>>()
                .single(app.world())
                .unwrap()
                .clone()
        };
        let list = rows(&mut app);
        assert_eq!(
            list.rows.iter().map(|r| r.enabled).collect::<Vec<_>>(),
            [true, false, true],
            "nothing copied"
        );
        assert!(list.rows.iter().all(|r| r.pill));
        assert_eq!((list.cursor, list.focused), (Some(OPTION_COPY), false));
        app.world_mut().resource_mut::<MacroClipboard>().button = Some(Macro::default());
        app.update();
        assert!(rows(&mut app).rows[OPTION_PASTE].enabled, "after Copy");
    }

    /// Every editor window draws the shared menu chrome, and the shared
    /// pointer leaves the fields when the Options window takes input.
    #[test]
    fn editor_windows_use_the_shared_chrome_and_boxes() {
        let mut app = app();
        let chrome = |app: &mut App| {
            app.world_mut()
                .query_filtered::<(), (
                    With<PanelChrome>,
                    Or<(
                        With<EditWindowRoot>,
                        With<EditWindowOptions>,
                        With<MacroGridOptions>,
                    )>,
                )>()
                .iter(app.world())
                .count()
        };
        assert_eq!(chrome(&mut app), 3);
        let pointed = |app: &mut App| {
            app.world_mut()
                .query::<(&EditField, &MenuField)>()
                .iter(app.world())
                .filter(|(_, state)| state.pointed)
                .map(|(field, _)| field.0)
                .collect::<Vec<_>>()
        };
        let mut stack = MenuStack::root();
        stack.push(MenuKind::MacroEditor { book: 0, set: 0 });
        stack.push(MenuKind::MacroEdit {
            book: 0,
            set: 0,
            slot: 0,
        });
        stack.current_mut().unwrap().cursor = FIELD_LINE1;
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        assert_eq!(pointed(&mut app), [FIELD_LINE1]);
        app.world_mut().insert_resource(PhrasePickerView {
            position: Some((1, 20)),
            ..Default::default()
        });
        app.update();
        assert!(pointed(&mut app).is_empty(), "the phrase list has input");
        assert!(app
            .world_mut()
            .query::<(&EditField, &MenuField)>()
            .iter(app.world())
            .any(|(field, state)| field.0 == FIELD_LINE1 && state.lit));
        app.world_mut().insert_resource(PhrasePickerView::default());
        app.update();
        assert_eq!(pointed(&mut app), [FIELD_LINE1]);
        app.world_mut().resource_mut::<MacroOptionsFocus>().line = Some(OPTION_COPY);
        app.update();
        assert!(pointed(&mut app).is_empty());
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert!(app
            .world_mut()
            .query::<&MenuField>()
            .iter(app.world())
            .all(|state| !state.lit && !state.pointed));
    }

    /// The book Options window hangs from the book list row, dims Paste until
    /// a book is copied, and the Paste/Delete questions publish the shared
    /// Yes/No prompt with the cursor on No (r77, r87).
    #[test]
    fn book_options_anchor_and_questions_publish() {
        let mut app = app();
        menu_list::probe::add_draw(&mut app);
        let pane = app
            .world_mut()
            .spawn((crate::hud::menu::MainMenuPane, Node::default()))
            .id();
        let row = app
            .world_mut()
            .spawn((
                crate::hud::menu::MainMenuRow { slot: 0 },
                Node::default(),
                ChildOf(pane),
            ))
            .id();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Macros);
        stack.push(MenuKind::MacroBooks { page: 0 });
        stack.push(MenuKind::MacroBookOptions { book: 0 });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        app.update();
        let window = app
            .world_mut()
            .query_filtered::<Entity, With<BookOptionsWindow>>()
            .single(app.world())
            .unwrap();
        assert_eq!(
            app.world().get::<ChildOf>(window).map(ChildOf::parent),
            Some(row)
        );
        let labels: Vec<_> = menu_list::probe::shown(app.world(), window)
            .into_iter()
            .map(|shown| shown.label)
            .collect();
        assert_eq!(labels, MACRO_BOOK_OPTIONS);
        assert!(!app.world().get::<MenuList>(window).unwrap().rows[3].enabled);
        app.world_mut().resource_mut::<MacroLibrary>().copy_book(0);
        app.update();
        assert!(app.world().get::<MenuList>(window).unwrap().rows[3].enabled);

        let mut stack = MenuStack::root();
        stack.push(MenuKind::Macros);
        stack.push(MenuKind::MacroBooks { page: 0 });
        stack.push(MenuKind::MacroBookConfirm {
            book: 0,
            ask: MacroBookAsk::Paste,
        });
        stack.current_mut().unwrap().cursor = 1;
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some((MacroBookAsk::Paste.question().to_owned(), 1))
        );
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);
    }

    /// While the Options act on the whole set, their help names the set and
    /// Paste waits for a copied set, not for a copied button.
    #[test]
    fn whole_set_options_change_the_help_and_the_dim_row() {
        let mut app = app();
        open(&mut app, 0);
        app.world_mut().resource_mut::<MacroClipboard>().button = Some(Macro::default());
        {
            let mut focus = app.world_mut().resource_mut::<MacroOptionsFocus>();
            focus.button = Some(OPTION_DELETE);
            focus.whole_set = true;
        }
        app.update();
        app.update();
        let help = |app: &App| app.world().resource::<MacroEditorHelp>().0.clone();
        assert_eq!(help(&app).unwrap().1, "Delete macro set.");
        let paste_enabled = |app: &mut App| {
            app.world_mut()
                .query_filtered::<&MenuList, With<MacroGridOptions>>()
                .single(app.world())
                .unwrap()
                .rows[OPTION_PASTE]
                .enabled
        };
        assert!(!paste_enabled(&mut app));
        app.world_mut()
            .resource_mut::<MacroLibrary>()
            .copy_set(0, 0);
        app.update();
        assert!(paste_enabled(&mut app));
    }

    /// The question on a set keeps the grid and its Options drawn under it.
    #[test]
    fn a_set_question_stands_over_the_grid() {
        let mut app = app();
        open(&mut app, 0);
        app.update();
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.push(MenuKind::MacroSetConfirm {
                book: 0,
                set: 0,
                ask: MacroBookAsk::Delete,
            });
            stack.current_mut().unwrap().cursor = 1;
        }
        app.update();
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some((MacroBookAsk::Delete.set_question().to_owned(), 1))
        );
        assert_eq!(
            app.world().resource::<MacroEditorHelp>().0,
            Some(("Edit Macros".to_string(), "Delete macro set.".to_string()))
        );
        let grid = app
            .world_mut()
            .query_filtered::<&Node, With<MacroGridRoot>>()
            .single(app.world())
            .unwrap()
            .display;
        assert_eq!(grid, Display::Flex);
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::hud::row_budget_probe::{app, assert_fixed, cases};
    use kuluu_render_ui::input_mode::MenuStack;

    fn open(window: UVec2, scale: f32, top: MenuKind) -> App {
        let mut laid = app(window, scale);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::MacroBooks { page: 0 });
        stack.push(MenuKind::MacroEditor { book: 0, set: 0 });
        if top != (MenuKind::MacroEditor { book: 0, set: 0 }) {
            stack.push(top);
        }
        laid.insert_resource(InputMode::Menu(stack))
            .add_plugins(MacroEditorPlugin::new(Startup));
        laid
    }

    #[test]
    fn the_window_is_clear_of_the_log_or_may_cover_it() {
        for (window, scale) in cases() {
            let case = format!("{window} x{scale}");
            let mut grid = open(window, scale, MenuKind::MacroEditor { book: 0, set: 0 });
            assert_fixed::<MacroGridRoot>(&mut grid, window, scale, None, &case);
            let edit = MenuKind::MacroEdit {
                book: 0,
                set: 0,
                slot: 0,
            };
            let mut laid = open(window, scale, edit);
            assert_fixed::<EditWindowRoot>(&mut laid, window, scale, Some(2.0), &case);
        }
    }
}
