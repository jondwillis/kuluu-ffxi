//! Config categories that open a submenu before their pages: Windows, Log
//! and Font Colors.
//!
//! Observed in the reference (docs/config-page-observations.md):
//! - The submenu replaces the category list at the right, under the same
//!   "Config" title. Up and Down wrap. Escape returns to the category row.
//! - Windows > Shared, Window 1 and Window 2 open field pages at the left.
//!   The submenu stays drawn with its cursor on the chosen row.
//! - Log > Window 1 and Window 2 open a second submenu at the same place.
//!   Its Chat row opens a list of the chat categories, each ON or OFF for that
//!   window. Left and Right switch the list between the two windows and keep
//!   the row.
//! - Font Colors > Chat opens the chat categories with a sample line in the
//!   category's colour. Enter opens an RGB editor: R, G and B sliders, OK and
//!   Cancel.
//!
//! The submenus are ordinary menu levels ([`MenuKind::ConfigSubmenu`]); the
//! generic menu draws and navigates them. The lists ([`MenuKind::ConfigList`])
//! have their own cursor model here and their own window in [`presenter`].
//! Every row value is a [`ConfigKey`] in [`ConfigFieldValues`], so the host
//! binds and stores them like page fields.

mod chat_rows;
mod presenter;
mod windows;

use bevy::prelude::*;

pub use chat_rows::{ChatRow, CHAT_ROWS};
pub use presenter::{rgb as level_color, ConfigSubmenuHelp, ConfigSubmenuPresenterPlugin};
pub use windows::{CHAT_TIMESTAMP, WINDOWS_ONE, WINDOWS_SHARED, WINDOWS_TWO};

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

/// A submenu row: its help entry and the level Enter opens. `None` rows are
/// inert: their pages are unobserved.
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
    row("Default", 906, None),
];
const LOG_LABELS: &[&str] = &["Window 1", "Window 2", "Default"];

/// For Self and System help: the table entries read "Desginate"; the
/// reference screen was not legible enough to confirm the spelling it shows.
const fn log_window_rows(window: LogWindow) -> [SubmenuRow; 4] {
    [
        row(
            "Chat",
            901,
            Some(MenuKind::ConfigList(ConfigListId::LogChat(window))),
        ),
        row("For Self", 902, None),
        row("For Others", 903, None),
        row("System", 904, None),
    ]
}
const LOG_WINDOW_ONE_ROWS: &[SubmenuRow] = &log_window_rows(LogWindow::One);
const LOG_WINDOW_TWO_ROWS: &[SubmenuRow] = &log_window_rows(LogWindow::Two);
const LOG_WINDOW_LABELS: &[&str] = &["Chat", "For Self", "For Others", "System"];

const FONT_COLORS_ROWS: &[SubmenuRow] = &[
    row(
        "Chat",
        234,
        Some(MenuKind::ConfigList(ConfigListId::FontColorsChat)),
    ),
    row("For Self", 235, None),
    row("For Others", 236, None),
    row("System", 237, None),
    row("Default", 238, None),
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

/// A list page opened from a submenu row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConfigListId {
    /// The chat categories shown in one log window.
    LogChat(LogWindow),
    /// The chat categories' font colours.
    FontColorsChat,
}

impl ConfigListId {
    pub fn title(self) -> &'static str {
        match self {
            Self::LogChat(_) => "Log Settings",
            Self::FontColorsChat => "Font Colors",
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

/// The highest level of a colour channel.
pub const COLOR_LEVELS: u16 = 255;

/// The RGB editor's cursor stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorFocus {
    Channel(usize),
    Ok,
    Cancel,
}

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

/// Each list's cursor, kept while the list is closed. The log lists of both
/// windows share one row, as Left and Right keep it.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConfigListCursors {
    pub log_row: usize,
    pub colors: ColorListCursor,
}

/// What a key press did to a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListOutcome {
    Stay,
    Edits(Vec<ConfigFieldEdited>),
    /// Replace the list level with another list, keeping the stack below.
    Replace(MenuKind),
    Close,
}

impl ConfigListCursors {
    /// Applies one key to `list`.
    pub fn press(
        &mut self,
        list: ConfigListId,
        values: &ConfigFieldValues,
        key: PageKey,
    ) -> ListOutcome {
        let last = CHAT_ROWS.len() - 1;
        match list {
            ConfigListId::LogChat(window) => match key {
                // Down at the last row stays there; Up at the first is
                // assumed to clamp the same way.
                PageKey::Up => self.log_row = self.log_row.saturating_sub(1),
                PageKey::Down => self.log_row = (self.log_row + 1).min(last),
                PageKey::Left | PageKey::Right => {
                    return ListOutcome::Replace(MenuKind::ConfigList(ConfigListId::LogChat(
                        window.other(),
                    )));
                }
                // Enter flips the row. Unobserved: the trial changed no row.
                PageKey::Confirm => {
                    let key = CHAT_ROWS[self.log_row.min(last)].log[window.index()];
                    let value = u16::from(values.get(key) == 0);
                    return ListOutcome::Edits(vec![ConfigFieldEdited { key, value }]);
                }
                PageKey::Cancel => return ListOutcome::Close,
            },
            ConfigListId::FontColorsChat => return self.colors.press(values, key),
        }
        ListOutcome::Stay
    }

    /// The help entry for the cursor in `list`.
    pub fn help(&self, list: ConfigListId) -> HelpEntry {
        match list {
            ConfigListId::LogChat(_) => HelpEntry(907),
            ConfigListId::FontColorsChat => match self.colors.editor.map(|e| e.focus) {
                None => HelpEntry(488),
                Some(EditorFocus::Channel(_)) => HelpEntry(489),
                Some(EditorFocus::Ok) => HelpEntry(490),
                Some(EditorFocus::Cancel) => HelpEntry(491),
            },
        }
    }
}

impl ColorListCursor {
    /// The colour the sample line shows: the editor's working colour while
    /// it is open, else the stored one.
    pub fn sample_rgb(&self, values: &ConfigFieldValues) -> [u16; 3] {
        match self.editor {
            Some(editor) => editor.working,
            None => CHAT_ROWS[self.row.min(CHAT_ROWS.len() - 1)]
                .color
                .map(|key| values.get(key)),
        }
    }

    fn press(&mut self, values: &ConfigFieldValues, key: PageKey) -> ListOutcome {
        let last = CHAT_ROWS.len() - 1;
        let Some(mut editor) = self.editor else {
            match key {
                PageKey::Up => self.row = self.row.saturating_sub(1),
                PageKey::Down => self.row = (self.row + 1).min(last),
                PageKey::Left | PageKey::Right => {}
                PageKey::Confirm => {
                    self.editor = Some(ColorEditor {
                        focus: EditorFocus::Channel(0),
                        grabbed: false,
                        working: CHAT_ROWS[self.row.min(last)]
                            .color
                            .map(|key| values.get(key)),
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
                let keys = CHAT_ROWS[self.row.min(last)].color;
                let edits = keys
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
    /// Observed: Down cycles R, G, B and back to R; Right from a slider goes
    /// to OK, Right again to Cancel, Left back to OK; Up on OK stays; Enter
    /// on Cancel closes with no change. Left from OK, the grab and Escape
    /// are unobserved; Left returns to the first slider and Escape cancels.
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
        match (self.focus, key) {
            (_, PageKey::Cancel) | (EditorFocus::Cancel, PageKey::Confirm) => {
                return EditorOutcome::Discard;
            }
            (EditorFocus::Ok, PageKey::Confirm) => return EditorOutcome::Apply,
            (EditorFocus::Channel(_), PageKey::Confirm) => self.grabbed = true,
            (EditorFocus::Channel(c), PageKey::Down) => {
                self.focus = EditorFocus::Channel((c + 1) % 3)
            }
            (EditorFocus::Channel(c), PageKey::Up) => {
                self.focus = EditorFocus::Channel((c + 2) % 3)
            }
            (EditorFocus::Channel(_), PageKey::Right) => self.focus = EditorFocus::Ok,
            (EditorFocus::Ok, PageKey::Right) => self.focus = EditorFocus::Cancel,
            (EditorFocus::Ok, PageKey::Left) => self.focus = EditorFocus::Channel(0),
            (EditorFocus::Cancel, PageKey::Left) => self.focus = EditorFocus::Ok,
            _ => {}
        }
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

const fn slider(max: u16, initial: u16, help: u16, value_text: bool) -> ConfigControl {
    ConfigControl::Slider(SliderSpec {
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
    chat_rows::LIST_FIELDS.iter()
}

#[cfg(test)]
mod tests;
