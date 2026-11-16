//! Config categories that open a submenu before their pages: Windows, Log
//! and Font Colors.
//!
//! Observed in the reference (docs/config-page-observations.md):
//! - The submenu replaces the category list at the right, under the same
//!   "Config" title. Up and Down wrap. Escape returns to the category row.
//! - Windows > Shared, Window 1 and Window 2 open field pages at the left.
//!   The submenu stays drawn with its cursor on the chosen row.
//! - Log > Window 1 and Window 2 open a second submenu at the same place.
//!   Each of its rows opens a list of message categories, each ON or OFF for
//!   that window. Enter flips a row at once. Left and Right switch the list
//!   between the two windows and keep the row.
//! - Each Font Colors group opens its categories with a sample line in the
//!   category's colour. Enter opens an RGB editor: R, G and B sliders, OK and
//!   Cancel.
//! - The Default rows of Log and Font Colors open a Yes/No box under the
//!   submenu with the cursor on No. Yes restores the initial switches or
//!   colours and prints nothing.
//!
//! The submenus are ordinary menu levels ([`MenuKind::ConfigSubmenu`]); the
//! generic menu draws and navigates them. The lists ([`MenuKind::ConfigList`])
//! have their own cursor model here and their own window in [`presenter`].
//! Every row value is a [`ConfigKey`] in [`ConfigFieldValues`], so the host
//! binds and stores them like page fields.

mod presenter;
mod rows;
mod windows;

use bevy::prelude::*;

pub use presenter::{rgb as level_color, ConfigSubmenuHelp, ConfigSubmenuPresenterPlugin};
pub use rows::{all_rows, LogRow, RowGroup, CHAT_ROWS};
pub use windows::{line_limit_follow, CHAT_TIMESTAMP, WINDOWS_ONE, WINDOWS_SHARED, WINDOWS_TWO};

use crate::hud::config_page::{
    ChoiceOption, ConfigControl, ConfigField, ConfigFieldEdited, ConfigFieldValues, ConfigKey,
    ConfigPageId, HelpEntry, LabelPlacement, PageKey, PillSize, SliderSpec,
};
use crate::input_mode::{InputMode, MenuKind};

/// One of the two log windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LogWindow {
    One,
    Two,
}

impl LogWindow {
    pub const fn index(self) -> usize {
        match self {
            Self::One => 0,
            Self::Two => 1,
        }
    }

    pub const fn other(self) -> Self {
        match self {
            Self::One => Self::Two,
            Self::Two => Self::One,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::One => "Window 1",
            Self::Two => "Window 2",
        }
    }
}

/// A submenu that replaces the Config category list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConfigSubmenuId {
    Windows,
    Log,
    /// The categories of one log window, under Log.
    LogWindow(LogWindow),
    FontColors,
}

/// A submenu row: its help entry and the level Enter opens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubmenuRow {
    pub label: &'static str,
    pub help: HelpEntry,
    pub opens: Option<MenuKind>,
}

const fn row(label: &'static str, help: u16, opens: Option<MenuKind>) -> SubmenuRow {
    SubmenuRow {
        label,
        help: HelpEntry(help),
        opens,
    }
}

const WINDOWS_ROWS: &[SubmenuRow] = &[
    row(
        "Shared",
        894,
        Some(MenuKind::ConfigPage(ConfigPageId::WindowsShared)),
    ),
    row(
        "Window 1",
        895,
        Some(MenuKind::ConfigPage(ConfigPageId::WindowsOne)),
    ),
    row(
        "Window 2",
        895,
        Some(MenuKind::ConfigPage(ConfigPageId::WindowsTwo)),
    ),
];
const WINDOWS_LABELS: &[&str] = &["Shared", "Window 1", "Window 2"];

const LOG_ROWS: &[SubmenuRow] = &[
    row(
        "Window 1",
        905,
        Some(MenuKind::ConfigSubmenu(ConfigSubmenuId::LogWindow(
            LogWindow::One,
        ))),
    ),
    row(
        "Window 2",
        905,
        Some(MenuKind::ConfigSubmenu(ConfigSubmenuId::LogWindow(
            LogWindow::Two,
        ))),
    ),
    row(
        "Default",
        906,
        Some(MenuKind::ConfigList(ConfigListId::Reset(ResetTarget::Log))),
    ),
];
const LOG_LABELS: &[&str] = &["Window 1", "Window 2", "Default"];

const fn log_list(window: LogWindow, group: RowGroup) -> Option<MenuKind> {
    Some(MenuKind::ConfigList(ConfigListId::Log(window, group)))
}

/// For Self and System help: the table entries read "Desginate"; the
/// reference screen was not legible enough to confirm the spelling it shows.
const fn log_window_rows(window: LogWindow) -> [SubmenuRow; 4] {
    [
        row("Chat", 901, log_list(window, RowGroup::Chat)),
        row("For Self", 902, log_list(window, RowGroup::ForSelf)),
        row("For Others", 903, log_list(window, RowGroup::ForOthers)),
        row("System", 904, log_list(window, RowGroup::System)),
    ]
}
const LOG_WINDOW_ONE_ROWS: &[SubmenuRow] = &log_window_rows(LogWindow::One);
const LOG_WINDOW_TWO_ROWS: &[SubmenuRow] = &log_window_rows(LogWindow::Two);
const LOG_WINDOW_LABELS: &[&str] = &["Chat", "For Self", "For Others", "System"];

const fn color_list(group: RowGroup) -> Option<MenuKind> {
    Some(MenuKind::ConfigList(ConfigListId::FontColors(group)))
}

const FONT_COLORS_ROWS: &[SubmenuRow] = &[
    row("Chat", 234, color_list(RowGroup::Chat)),
    row("For Self", 235, color_list(RowGroup::ForSelf)),
    row("For Others", 236, color_list(RowGroup::ForOthers)),
    row("System", 237, color_list(RowGroup::System)),
    row(
        "Default",
        238,
        Some(MenuKind::ConfigList(ConfigListId::Reset(
            ResetTarget::FontColors,
        ))),
    ),
];
const FONT_COLORS_LABELS: &[&str] = &["Chat", "For Self", "For Others", "System", "Default"];

impl ConfigSubmenuId {
    /// The submenu a Config category row opens, if it has one.
    pub fn for_category(label: &str) -> Option<Self> {
        match label {
            "Windows" => Some(Self::Windows),
            "Log" => Some(Self::Log),
            "Font Colors" => Some(Self::FontColors),
            _ => None,
        }
    }

    pub fn rows(self) -> &'static [SubmenuRow] {
        match self {
            Self::Windows => WINDOWS_ROWS,
            Self::Log => LOG_ROWS,
            Self::LogWindow(LogWindow::One) => LOG_WINDOW_ONE_ROWS,
            Self::LogWindow(LogWindow::Two) => LOG_WINDOW_TWO_ROWS,
            Self::FontColors => FONT_COLORS_ROWS,
        }
    }

    /// Row labels, as the generic menu lists them.
    pub fn labels(self) -> &'static [&'static str] {
        match self {
            Self::Windows => WINDOWS_LABELS,
            Self::Log => LOG_LABELS,
            Self::LogWindow(_) => LOG_WINDOW_LABELS,
            Self::FontColors => FONT_COLORS_LABELS,
        }
    }

    /// The help bar's title cell.
    pub fn title(self) -> &'static str {
        match self {
            Self::Windows => "Windows",
            Self::Log | Self::LogWindow(_) => "Log Settings",
            Self::FontColors => "Font Colors",
        }
    }
}

/// The level a row of `kind` opens: a submenu from a Config category, or a
/// page, submenu or list from a submenu row.
pub fn row_opens(kind: MenuKind, label: &str) -> Option<MenuKind> {
    match kind {
        MenuKind::ConfigCategories => {
            ConfigSubmenuId::for_category(label).map(MenuKind::ConfigSubmenu)
        }
        MenuKind::ConfigSubmenu(id) => id.rows().iter().find(|row| row.label == label)?.opens,
        _ => None,
    }
}

/// What a Default row restores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ResetTarget {
    /// Every Font Colors level.
    FontColors,
    /// Every Log switch of both windows. Multi-window keeps its value.
    Log,
}

/// A list page opened from a submenu row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConfigListId {
    /// One group's categories as shown in one log window.
    Log(LogWindow, RowGroup),
    /// One group's font colours.
    FontColors(RowGroup),
    /// The Yes/No box of a Default row.
    Reset(ResetTarget),
}

impl ConfigListId {
    /// The help bar's title cell. The reference cell cuts the Log reset
    /// title to "Default Log S..."; the full wording is assumed.
    pub fn title(self) -> &'static str {
        match self {
            Self::Log(..) => "Log Settings",
            Self::FontColors(_) => "Font Colors",
            Self::Reset(ResetTarget::FontColors) => "Default",
            Self::Reset(ResetTarget::Log) => "Default Log Settings",
        }
    }
}

/// The open list, from the menu stack.
pub fn open_list(mode: &InputMode) -> Option<ConfigListId> {
    match mode {
        InputMode::Menu(stack) => match stack.current()?.kind {
            MenuKind::ConfigList(list) => Some(list),
            _ => None,
        },
        _ => None,
    }
}

/// Rows the Font Colors list shows at once; a scroll bar marks the rest.
pub const COLOR_LIST_ROWS: usize = 10;

/// The highest level of a colour channel: 63 presses take a bar from empty
/// to full.
pub const COLOR_LEVELS: u16 = 63;

/// The RGB editor's cursor stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorFocus {
    Channel(usize),
    Ok,
    Cancel,
}

impl Default for EditorFocus {
    /// The first editor of a session opens on the R bar.
    fn default() -> Self {
        Self::Channel(0)
    }
}

/// The G bar: where the cursor enters the bar column from OK or Cancel.
const ENTRY_CHANNEL: EditorFocus = EditorFocus::Channel(1);

/// The open RGB editor. `working` holds the edited colour until OK.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorEditor {
    pub focus: EditorFocus,
    pub grabbed: bool,
    pub working: [u16; 3],
}

/// The Font Colors list cursor, with the first visible row and the editor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ColorListCursor {
    pub row: usize,
    pub top: usize,
    pub editor: Option<ColorEditor>,
}

/// The lists' cursors.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConfigListCursors {
    /// The Log list row. Both windows share it, as Left and Right keep it.
    pub log_row: usize,
    pub colors: ColorListCursor,
    /// Where the editor's cursor was last. The next editor opens there,
    /// for any row of any group.
    pub editor_focus: EditorFocus,
    /// Whether the reset box's cursor is on Yes.
    pub reset_yes: bool,
    /// The list these cursors were last placed for.
    shown: Option<ConfigListId>,
}

/// What a key press did to a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListOutcome {
    Stay,
    Edits(Vec<ConfigFieldEdited>),
    /// Replace the list level with another list, keeping the stack below.
    Replace(MenuKind),
    Close,
    /// Apply the edits, then close.
    EditsThenClose(Vec<ConfigFieldEdited>),
}

impl ResetTarget {
    /// The edits that return each of the target's fields that differs to
    /// its initial value.
    fn edits(self, values: &ConfigFieldValues) -> Vec<ConfigFieldEdited> {
        all_rows()
            .flat_map(|row| match self {
                Self::FontColors => row.color.to_vec(),
                Self::Log => row.log.to_vec(),
            })
            .filter(|key| values.get(*key) != key.initial())
            .map(|key| ConfigFieldEdited {
                key,
                value: key.initial(),
            })
            .collect()
    }
}

impl ConfigListCursors {
    /// Places the cursors for the list that is now open. A list opens on its
    /// first row and the reset box on No. Switching the log window keeps the
    /// row. Observed for Font Colors; assumed for the Log lists.
    pub fn follow(&mut self, list: Option<ConfigListId>) {
        if self.shown == list {
            return;
        }
        let same_log_group = matches!(
            (self.shown, list),
            (Some(ConfigListId::Log(_, from)), Some(ConfigListId::Log(_, to))) if from == to
        );
        match list {
            Some(ConfigListId::Log(..)) if !same_log_group => self.log_row = 0,
            Some(ConfigListId::FontColors(_)) => self.colors = ColorListCursor::default(),
            Some(ConfigListId::Reset(_)) => self.reset_yes = false,
            _ => {}
        }
        self.shown = list;
    }

    /// The list the cursors are placed for.
    pub fn shown(&self) -> Option<ConfigListId> {
        self.shown
    }

    /// Applies one key to `list`.
    pub fn press(
        &mut self,
        list: ConfigListId,
        values: &ConfigFieldValues,
        key: PageKey,
    ) -> ListOutcome {
        self.follow(Some(list));
        match list {
            ConfigListId::Log(window, group) => {
                let rows = group.rows();
                let last = rows.len() - 1;
                self.log_row = self.log_row.min(last);
                match key {
                    PageKey::Up => self.log_row = self.log_row.saturating_sub(1),
                    PageKey::Down => self.log_row = (self.log_row + 1).min(last),
                    PageKey::Left | PageKey::Right => {
                        return ListOutcome::Replace(MenuKind::ConfigList(ConfigListId::Log(
                            window.other(),
                            group,
                        )));
                    }
                    PageKey::Confirm => {
                        let key = rows[self.log_row].log[window.index()];
                        let value = u16::from(values.get(key) == 0);
                        return ListOutcome::Edits(vec![ConfigFieldEdited { key, value }]);
                    }
                    PageKey::Cancel => return ListOutcome::Close,
                }
                ListOutcome::Stay
            }
            ConfigListId::FontColors(group) => {
                let outcome = self
                    .colors
                    .press(group.rows(), self.editor_focus, values, key);
                if let Some(editor) = self.colors.editor {
                    self.editor_focus = editor.focus;
                }
                outcome
            }
            ConfigListId::Reset(target) => match key {
                PageKey::Up | PageKey::Down => {
                    self.reset_yes = !self.reset_yes;
                    ListOutcome::Stay
                }
                PageKey::Left | PageKey::Right => ListOutcome::Stay,
                PageKey::Confirm if self.reset_yes => {
                    ListOutcome::EditsThenClose(target.edits(values))
                }
                PageKey::Confirm | PageKey::Cancel => ListOutcome::Close,
            },
        }
    }

    /// The help entry for the cursor in `list`.
    pub fn help(&self, list: ConfigListId) -> HelpEntry {
        match list {
            ConfigListId::Log(..) => HelpEntry(907),
            ConfigListId::FontColors(_) => match self.colors.editor.map(|e| e.focus) {
                None => HelpEntry(488),
                Some(EditorFocus::Channel(_)) => HelpEntry(489),
                Some(EditorFocus::Ok) => HelpEntry(490),
                Some(EditorFocus::Cancel) => HelpEntry(491),
            },
            ConfigListId::Reset(_) => HelpEntry(239),
        }
    }
}

impl ColorListCursor {
    /// The colour the sample line shows: the editor's working colour while
    /// it is open, else the stored one.
    pub fn sample_rgb(&self, rows: &[LogRow], values: &ConfigFieldValues) -> [u16; 3] {
        match self.editor {
            Some(editor) => editor.working,
            None => rows[self.row.min(rows.len() - 1)]
                .color
                .map(|key| values.get(key)),
        }
    }

    fn press(
        &mut self,
        rows: &[LogRow],
        editor_focus: EditorFocus,
        values: &ConfigFieldValues,
        key: PageKey,
    ) -> ListOutcome {
        let last = rows.len() - 1;
        self.row = self.row.min(last);
        let Some(mut editor) = self.editor else {
            match key {
                PageKey::Up => self.row = self.row.saturating_sub(1),
                PageKey::Down => self.row = (self.row + 1).min(last),
                PageKey::Left | PageKey::Right => {}
                PageKey::Confirm => {
                    self.editor = Some(ColorEditor {
                        focus: editor_focus,
                        grabbed: false,
                        working: rows[self.row].color.map(|key| values.get(key)),
                    });
                }
                PageKey::Cancel => return ListOutcome::Close,
            }
            self.top = self
                .top
                .min(self.row)
                .max((self.row + 1).saturating_sub(COLOR_LIST_ROWS));
            return ListOutcome::Stay;
        };
        let outcome = editor.press(key);
        self.editor = match outcome {
            EditorOutcome::Stay => Some(editor),
            EditorOutcome::Discard => None,
            EditorOutcome::Apply => {
                self.editor = None;
                let edits = rows[self.row]
                    .color
                    .into_iter()
                    .zip(editor.working)
                    .filter(|(key, value)| values.get(*key) != *value)
                    .map(|(key, value)| ConfigFieldEdited { key, value })
                    .collect();
                return ListOutcome::Edits(edits);
            }
        };
        ListOutcome::Stay
    }
}

enum EditorOutcome {
    Stay,
    Apply,
    Discard,
}

impl ColorEditor {
    /// Observed: Up and Down cycle R, G and B with wrap and do nothing on OK
    /// or Cancel. Left and Right walk the ring bars, OK, Cancel with wrap,
    /// and enter the bars on G. Enter grabs a bar; Left and Right then step
    /// its level and clamp. Escape releases a grab and keeps the level; with
    /// no grab it closes the editor and discards the edit. Enter on a
    /// grabbed bar is unobserved and releases it too.
    fn press(&mut self, key: PageKey) -> EditorOutcome {
        if self.grabbed {
            let EditorFocus::Channel(channel) = self.focus else {
                self.grabbed = false;
                return EditorOutcome::Stay;
            };
            let level = &mut self.working[channel];
            match key {
                PageKey::Left => *level = level.saturating_sub(1),
                PageKey::Right => *level = (*level + 1).min(COLOR_LEVELS),
                PageKey::Confirm | PageKey::Cancel => self.grabbed = false,
                PageKey::Up | PageKey::Down => {}
            }
            return EditorOutcome::Stay;
        }
        self.focus = match (self.focus, key) {
            (_, PageKey::Cancel) | (EditorFocus::Cancel, PageKey::Confirm) => {
                return EditorOutcome::Discard;
            }
            (EditorFocus::Ok, PageKey::Confirm) => return EditorOutcome::Apply,
            (EditorFocus::Channel(_), PageKey::Confirm) => {
                self.grabbed = true;
                self.focus
            }
            (EditorFocus::Channel(c), PageKey::Down) => EditorFocus::Channel((c + 1) % 3),
            (EditorFocus::Channel(c), PageKey::Up) => EditorFocus::Channel((c + 2) % 3),
            (EditorFocus::Channel(_), PageKey::Right) => EditorFocus::Ok,
            (EditorFocus::Channel(_), PageKey::Left) => EditorFocus::Cancel,
            (EditorFocus::Ok, PageKey::Right) => EditorFocus::Cancel,
            (EditorFocus::Ok, PageKey::Left) => ENTRY_CHANNEL,
            (EditorFocus::Cancel, PageKey::Left) => EditorFocus::Ok,
            (EditorFocus::Cancel, PageKey::Right) => ENTRY_CHANNEL,
            (focus @ (EditorFocus::Ok | EditorFocus::Cancel), PageKey::Up | PageKey::Down) => focus,
        };
        EditorOutcome::Stay
    }
}

// Field constructors for this module's data. The page data in
// `config_page::pages` has its own helpers; these stay local so the two
// sets of page data do not depend on each other.

const fn option(label: &'static str, value: u16, help: u16) -> ChoiceOption {
    ChoiceOption {
        label,
        value,
        help: HelpEntry(help),
        greyed: false,
    }
}

const fn choice(options: &'static [ChoiceOption], initial: u16) -> ConfigControl {
    ConfigControl::Choice {
        options,
        initial,
        size: PillSize::Wide,
    }
}

const fn slider(
    (min, max): (u16, u16),
    initial: u16,
    help: u16,
    value_text: bool,
) -> ConfigControl {
    ConfigControl::Slider(SliderSpec {
        min,
        max,
        initial,
        help: HelpEntry(help),
        end_marks: true,
        label_tint: None,
        value_text,
    })
}

const fn field(
    key: &'static str,
    label: &'static str,
    placement: LabelPlacement,
    control: ConfigControl,
) -> ConfigField {
    ConfigField {
        key: ConfigKey::new(key),
        label,
        placement,
        control,
    }
}

/// The list rows' fields, for key lookup and stored-value admission. No
/// page draws them.
pub fn list_fields() -> impl Iterator<Item = &'static ConfigField> {
    rows::list_fields()
}

#[cfg(test)]
mod tests;
