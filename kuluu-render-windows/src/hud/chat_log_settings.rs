//! The chat log's per-window settings and routing, owned by the chat log
//! plugin ([`ChatPanelPlugin`](super::chat_panel::ChatPanelPlugin)).
//!
//! [`ChatLogSettings`] holds what Config > Windows and Log edit: for each log
//! window the reactive sizing switch, the line limits, the width and the
//! resize time, and which messages it shows. Its default equals the chat
//! log's behaviour without the Config plugins, so omitting them changes
//! nothing. The host writes it from the Config fields.
//!
//! Window 1 is the [`ChatKind::Battle`] panel and Window 2 the
//! [`ChatKind::Social`] panel. With one window (Kuluu's Unified and Tabbed
//! layouts) every panel takes Window 1's settings. The Debug panel always
//! keeps the defaults.
//!
//! Observed rules (docs/config-page-observations.md, "Chat log consumers"):
//! - Reactive ON: each new line adds a row up to Maximum; an idle window
//!   drops its oldest row each [`row_hide_secs`] down to Minimum, and is
//!   hidden at zero rows.
//! - Reactive OFF: the window always shows Maximum rows.
//! - A change of a window's settings redraws it at its maximum and restarts
//!   the shrink timer.

use bevy::prelude::*;
use kuluu_snapshot::ChatChannel;

use super::chat_panel::ChatKind;
use kuluu_render_core::graphics_settings::ChatLayout;

pub use kuluu_render_ui::config_ids::LogWindow;

/// The highest Window Width level: the full width.
pub const WIDTH_LEVELS: u16 = 10;
/// The highest Resize Time level.
pub const RESIZE_LEVELS: u16 = 27;
/// The Resize Time level a window starts at.
pub const DEFAULT_RESIZE_LEVEL: u16 = 2;

/// Window 2 with its Resize Time never edited held its rows 47-53 s after the
/// last line, then lost one row about every 30 s
/// (docs/log-window-idle-shrink-default-paired-observations-20261203.json).
/// After any edit of the field, even back to level 2, it follows the level.
pub const UNTOUCHED_FIRST_SECS: f32 = 50.0;
/// Seconds per row after the first removal of an untouched Window 2.
pub const UNTOUCHED_ROW_SECS: f32 = 30.0;

/// Seconds between two row removals of an idle reactive window at a Resize
/// Time level. Measured 3.07, 5.13, 13.3 and 30.8 s at levels 0, 2, 10 and
/// 27: about 3 s plus 1 s for each level, each about 2.7 % long.
pub const fn row_hide_secs(resize_level: u16) -> f32 {
    3.07 + 1.027 * resize_level as f32
}

/// The share of the HUD width a log window spans at a Window Width level,
/// from its fixed left edge. At 1280 px the frame measured 351 px wide at
/// level 0 and grew about 76.5 px for each level.
pub fn width_fraction(width_level: u16) -> f32 {
    (351.0 + 76.5 * f32::from(width_level.min(WIDTH_LEVELS))) / 1280.0
}

/// One log window's Config > Windows page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogWindowSettings {
    /// Reactive window sizing: grow with new lines and shrink when idle.
    pub reactive: bool,
    /// Maximum lines displayed, 4 to 20.
    pub max_lines: u16,
    /// Minimum lines displayed, 0 to 20. A reactive window does not shrink
    /// below it.
    pub min_lines: u16,
    /// Window Width level, 0 to [`WIDTH_LEVELS`].
    pub width_level: u16,
    /// Resize Time level, 0 to [`RESIZE_LEVELS`].
    pub resize_level: u16,
    /// Whether the Resize Time field was never edited. Window 2 then keeps
    /// its observed slow default ([`UNTOUCHED_FIRST_SECS`] then
    /// [`UNTOUCHED_ROW_SECS`]); Window 1 follows the level either way.
    pub resize_untouched: bool,
}

impl Default for LogWindowSettings {
    fn default() -> Self {
        Self {
            reactive: true,
            max_lines: super::chat_panel::COMPACT_ROWS as u16,
            min_lines: 0,
            width_level: WIDTH_LEVELS,
            resize_level: DEFAULT_RESIZE_LEVEL,
            resize_untouched: true,
        }
    }
}

impl LogWindowSettings {
    /// The rows a redraw shows: the larger line limit.
    pub fn redraw_lines(&self) -> usize {
        usize::from(self.max_lines.max(self.min_lines))
    }

    pub fn secs_per_row(&self) -> f32 {
        row_hide_secs(self.resize_level)
    }

    /// Seconds from the last line to the first removal in `window`.
    pub fn first_drop_secs(&self, window: Option<LogWindow>) -> f32 {
        if self.slow_default(window) {
            UNTOUCHED_FIRST_SECS
        } else {
            self.secs_per_row()
        }
    }

    /// Seconds between removals after the first in `window`.
    pub fn next_drop_secs(&self, window: Option<LogWindow>) -> f32 {
        if self.slow_default(window) {
            UNTOUCHED_ROW_SECS
        } else {
            self.secs_per_row()
        }
    }

    fn slow_default(&self, window: Option<LogWindow>) -> bool {
        window == Some(LogWindow::Two) && self.resize_untouched
    }
}

/// The game-message log modes that have a row in the For Self, For Others
/// or System list, sorted. The rows are in
/// [`config_submenu::rows`](super::config_submenu::rows).
pub const ROUTED_LOG_MODES: [u8; 115] = [
    8, 16, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 40, 41, 42, 43, 50, 51,
    52, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 80, 81, 82, 83, 84,
    85, 86, 87, 88, 89, 90, 91, 92, 93, 94, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110,
    111, 112, 113, 114, 121, 122, 127, 128, 129, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139,
    140, 162, 163, 164, 165, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181,
    182, 183, 184, 185, 186, 187, 188, 189,
];

/// The chat channels that have a row in the Log > Chat list. Other channels
/// follow [`ROUTED_LOG_MODES`] or stay in Window 1 when no row lists them.
pub const ROUTED_CHAT_CHANNELS: [ChatChannel; 11] = [
    ChatChannel::Say,
    ChatChannel::Tell,
    ChatChannel::Party,
    ChatChannel::Linkshell,
    ChatChannel::Linkshell2,
    ChatChannel::AssistJ,
    ChatChannel::AssistE,
    ChatChannel::Emote,
    ChatChannel::Shout,
    ChatChannel::Yell,
    ChatChannel::Unity,
];

/// The log mode of the "<name> examines you." notice. It has no list row of
/// its own: it goes where the Emotes row sends emotes
/// (docs/logwindow-homepoint-weaponeffect-paired-observations-20261202.json).
const EXAMINE_LOG_MODE: u8 = 208;

/// The channel whose Log row routes a line of `channel`.
fn routed_as(channel: ChatChannel) -> ChatChannel {
    match channel {
        ChatChannel::GameMessage {
            log_mode: Some(EXAMINE_LOG_MODE),
        } => ChatChannel::Emote,
        other => other,
    }
}

/// A set of log modes, one bit for each of the 256 mode numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ModeSet([u64; 4]);

impl ModeSet {
    const EMPTY: Self = Self([0; 4]);
    const ROUTED: Self = {
        let mut set = Self::EMPTY;
        let mut i = 0;
        while i < ROUTED_LOG_MODES.len() {
            set = set.with(ROUTED_LOG_MODES[i]);
            i += 1;
        }
        set
    };

    const fn with(mut self, mode: u8) -> Self {
        self.0[(mode / 64) as usize] |= 1 << (mode % 64);
        self
    }

    const fn contains(&self, mode: u8) -> bool {
        self.0[(mode / 64) as usize] & (1 << (mode % 64)) != 0
    }
}

/// Which lines one log window shows while two windows are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogRoute {
    /// One bit for each [`ROUTED_CHAT_CHANNELS`] entry, in order.
    chat: u16,
    /// The shown modes of [`ROUTED_LOG_MODES`].
    modes: ModeSet,
    /// Lines of every channel with no row of its own. The reference kept
    /// these in Window 1 under every Log row setting, including command
    /// errors and server notices (docs/two-client-social-paired-observations-survey-5ef9-w55-20261203.json).
    pub others: bool,
}

impl LogRoute {
    /// Window 1 starts with no chat and the other lines; Window 2 with all
    /// chat and no other lines.
    pub const fn initial(window: LogWindow) -> Self {
        match window {
            LogWindow::One => Self {
                chat: 0,
                modes: ModeSet::ROUTED,
                others: true,
            },
            LogWindow::Two => Self {
                chat: (1 << ROUTED_CHAT_CHANNELS.len()) - 1,
                modes: ModeSet::EMPTY,
                others: false,
            },
        }
    }

    /// A route that shows the routed channels `shown` accepts.
    pub fn new(shown: impl Fn(ChatChannel) -> bool, others: bool) -> Self {
        let chat = ROUTED_CHAT_CHANNELS
            .iter()
            .enumerate()
            .filter(|(_, channel)| shown(**channel))
            .fold(0, |bits, (i, _)| bits | 1 << i);
        let modes = ROUTED_LOG_MODES
            .into_iter()
            .filter(|mode| {
                shown(ChatChannel::GameMessage {
                    log_mode: Some(*mode),
                })
            })
            .fold(ModeSet::EMPTY, ModeSet::with);
        Self {
            chat,
            modes,
            others,
        }
    }

    pub fn shows(&self, channel: ChatChannel) -> bool {
        let channel = routed_as(channel);
        if let Some(i) = ROUTED_CHAT_CHANNELS.iter().position(|c| *c == channel) {
            return self.chat & (1 << i) != 0;
        }
        match channel {
            ChatChannel::GameMessage {
                log_mode: Some(mode),
            } if ModeSet::ROUTED.contains(mode) => self.modes.contains(mode),
            _ => self.others,
        }
    }
}

/// What Config > Windows and Log set for the chat log. Read every frame by
/// the chat panel systems; a change applies at once, also while Config is
/// open.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatLogSettings {
    pub windows: [LogWindowSettings; 2],
    pub routes: [LogRoute; 2],
}

impl Default for ChatLogSettings {
    fn default() -> Self {
        Self {
            windows: [LogWindowSettings::default(); 2],
            routes: LogWindow::ALL.map(LogRoute::initial),
        }
    }
}

/// Whether `layout` draws the two log windows of Config's Multi-window.
pub fn is_multi_window(layout: ChatLayout) -> bool {
    matches!(layout, ChatLayout::Vertical | ChatLayout::SideBySide)
}

/// What one panel draws under: its log window, settings and route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelView {
    pub window: Option<LogWindow>,
    pub settings: LogWindowSettings,
    /// `None` where the panel does not route by window.
    pub route: Option<LogRoute>,
    /// Whether the log shows as one window, stacked or side by side.
    pub multi_window: MultiWindow,
}

/// The Multi-window state a panel draws under.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MultiWindow {
    #[default]
    Off,
    Vertical,
    Horizontal,
}

impl MultiWindow {
    /// Kuluu's Tabbed layout counts as one window.
    pub fn of(layout: ChatLayout) -> Self {
        match layout {
            ChatLayout::Vertical => Self::Vertical,
            ChatLayout::SideBySide => Self::Horizontal,
            ChatLayout::Unified | ChatLayout::Tabbed => Self::Off,
        }
    }
}

impl ChatLogSettings {
    pub fn window(&self, window: LogWindow) -> &LogWindowSettings {
        &self.windows[window.index()]
    }

    pub fn route(&self, window: LogWindow) -> &LogRoute {
        &self.routes[window.index()]
    }

    /// The log window a panel is in `layout`. The Debug panel is in none.
    pub fn panel_window(kind: ChatKind, layout: ChatLayout) -> Option<LogWindow> {
        match (kind, is_multi_window(layout)) {
            (ChatKind::Debug, _) => None,
            (ChatKind::Social, true) => Some(LogWindow::Two),
            _ => Some(LogWindow::One),
        }
    }

    pub fn panel_view(&self, kind: ChatKind, layout: ChatLayout) -> PanelView {
        let window = Self::panel_window(kind, layout);
        PanelView {
            window,
            settings: window.map(|w| *self.window(w)).unwrap_or_default(),
            route: window
                .filter(|_| is_multi_window(layout))
                .map(|w| *self.route(w)),
            multi_window: MultiWindow::of(layout),
        }
    }

    /// Whether a panel shows lines of `channel`. With two windows each
    /// window shows what its route allows, so a line can show in both;
    /// otherwise the panel keeps its layout's own split.
    pub fn panel_accepts(&self, kind: ChatKind, channel: ChatChannel, layout: ChatLayout) -> bool {
        match self.panel_view(kind, layout).route {
            Some(route) => route.shows(channel),
            None => kind.accepts_in_layout(channel, layout),
        }
    }
}

#[cfg(test)]
mod tests;
