//! Config page, submenu and list ids that the input mode carries.
//!
//! Each type here is plain data. The `hud::config_page`,
//! `hud::config_submenu` and `hud::chat_log_settings` modules add the page
//! and row tables through extension traits and re-export the types under
//! their old paths.

/// A Config page that opens from a category row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConfigPageId {
    Gameplay,
    Misc,
    Misc2,
    Misc3,
    Misc4,
    MouseCam,
    Global,
    ChatFilters,
    Effects,
    /// Windows > Shared, Window 1 and Window 2, opened from the Windows
    /// submenu (`hud::config_submenu`).
    WindowsShared,
    WindowsOne,
    WindowsTwo,
}

impl ConfigPageId {
    pub const ALL: [Self; 12] = [
        Self::Gameplay,
        Self::Misc,
        Self::Misc2,
        Self::Misc3,
        Self::Misc4,
        Self::MouseCam,
        Self::Global,
        Self::ChatFilters,
        Self::Effects,
        Self::WindowsShared,
        Self::WindowsOne,
        Self::WindowsTwo,
    ];
}

/// One of the two log windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LogWindow {
    One,
    Two,
}

impl LogWindow {
    pub const ALL: [Self; 2] = [Self::One, Self::Two];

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

const WINDOWS_LABELS: &[&str] = &["Shared", "Window 1", "Window 2"];
const LOG_LABELS: &[&str] = &["Window 1", "Window 2", "Default"];
const LOG_WINDOW_LABELS: &[&str] = &["Chat", "For Self", "For Others", "System"];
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

/// A group of categories: one row of the Font Colors submenu and of each
/// Log window submenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RowGroup {
    Chat,
    ForSelf,
    ForOthers,
    System,
}

impl RowGroup {
    pub const ALL: [Self; 4] = [Self::Chat, Self::ForSelf, Self::ForOthers, Self::System];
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
