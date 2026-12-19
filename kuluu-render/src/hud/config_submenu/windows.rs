//! The Windows pages: Shared, Window 1 and Window 2.
//!
//! The host binds Timestamp to the `/timestamp` state, Multi-window to the
//! graphics settings' chat layout, and the Window 1 and Window 2 fields to
//! [`ChatLogSettings`](crate::hud::chat_log_settings::ChatLogSettings).
//! Window Type and Window Effect are published as the
//! [`WindowPattern`](crate::hud::window_pattern::WindowPattern) that the
//! shared window chrome reads.
//!
//! Observed slider scales: Maximum lines 4 to 20 and Minimum lines 0 to 20,
//! one line for each press, with the number shown; Window Width 11 levels,
//! full at first; Resize Time 28 levels, at level 2 at first. The two line
//! sliders push each other: see [`line_limit_follow`].

use super::{choice, field, option, slider};
use crate::hud::chat_log_settings::{DEFAULT_RESIZE_LEVEL, RESIZE_LEVELS, WIDTH_LEVELS};
use crate::hud::config_page::ConfigFieldValuesExt;
use crate::hud::config_page::{
    ChoiceOption, ConfigControl, ConfigFieldEdited, ConfigFieldValues, ConfigKey, ConfigPage,
    ConfigSection, LabelPlacement, PillSize,
};

/// The Shared page's Multi-window field. Values are option positions:
/// 0 Vertical, 1 Horizontal, 2 OFF.
pub const MULTI_WINDOW: ConfigKey = ConfigKey::new("multi_window");

/// The Shared page's Timestamp field. Values are option positions:
/// 0 minutes, 1 seconds, 2 off.
pub const CHAT_TIMESTAMP: ConfigKey = ConfigKey::new("chat_timestamp");

const MULTI_WINDOW_OPTIONS: &[ChoiceOption] = &[
    option("Vertical", 0, 914),
    option("Horizontal", 1, 915),
    option("OFF", 2, 897),
];
const TIMESTAMP: &[ChoiceOption] = &[
    option("00:00", 0, 924),
    option("00:00:00", 1, 925),
    option("OFF", 2, 899),
];
const WINDOW_TYPE: &[ChoiceOption] = &[
    option("1", 0, 198),
    option("2", 1, 199),
    option("3", 2, 200),
    option("4", 3, 201),
    option("5", 4, 202),
    option("6", 5, 203),
    option("7", 6, 204),
    option("8", 7, 205),
];
const WINDOW_EFFECT: &[ChoiceOption] = &[option("ON", 1, 710), option("OFF", 0, 711)];
const REACTIVE: &[ChoiceOption] = &[option("ON", 1, 184), option("OFF", 0, 185)];

const MAX_LINES: (u16, u16) = (4, 20);
const MIN_LINES: (u16, u16) = (0, 20);

/// The keys of one log window's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogWindowKeys {
    pub reactive: ConfigKey,
    pub max_lines: ConfigKey,
    pub min_lines: ConfigKey,
    pub width: ConfigKey,
    pub resize_time: ConfigKey,
}

macro_rules! log_window_keys {
    ($prefix:literal) => {
        LogWindowKeys {
            reactive: ConfigKey::new(concat!($prefix, "_reactive")),
            max_lines: ConfigKey::new(concat!($prefix, "_max_lines")),
            min_lines: ConfigKey::new(concat!($prefix, "_min_lines")),
            width: ConfigKey::new(concat!($prefix, "_width")),
            resize_time: ConfigKey::new(concat!($prefix, "_resize_time")),
        }
    };
}

/// The keys of the Window 1 and Window 2 pages, by
/// [`LogWindow::index`](crate::hud::chat_log_settings::LogWindow::index).
pub const LOG_WINDOW_KEYS: [LogWindowKeys; 2] =
    [log_window_keys!("log1"), log_window_keys!("log2")];

/// The edit that keeps a window's line limits in order after `edited`
/// changed. Raising Minimum above Maximum raises Maximum to it; lowering
/// Maximum below Minimum lowers Minimum to it. The pushed slider does not
/// return when the other moves back.
pub fn line_limit_follow(
    edited: ConfigKey,
    values: &ConfigFieldValues,
) -> Option<ConfigFieldEdited> {
    LOG_WINDOW_KEYS.into_iter().find_map(|keys| {
        let (max, min) = (keys.max_lines, keys.min_lines);
        let (most, least) = (values.get(max), values.get(min));
        if most >= least {
            return None;
        }
        if edited == min {
            Some(ConfigFieldEdited {
                key: max,
                value: least,
            })
        } else if edited == max {
            Some(ConfigFieldEdited {
                key: min,
                value: most,
            })
        } else {
            None
        }
    })
}

pub static WINDOWS_SHARED: ConfigPage = ConfigPage {
    category: "Windows",
    title: "Window Settings (Shared)",
    sections: &[
        ConfigSection {
            heading: "Log Window",
            fields: &[
                field(
                    MULTI_WINDOW.name(),
                    "Multi-window",
                    LabelPlacement::OwnLine,
                    choice(MULTI_WINDOW_OPTIONS, 2),
                ),
                field(
                    CHAT_TIMESTAMP.name(),
                    "Timestamp",
                    LabelPlacement::OwnLine,
                    choice(TIMESTAMP, 2),
                ),
            ],
        },
        ConfigSection {
            heading: "Window Type",
            fields: &[field(
                "window_type",
                "Window Type",
                LabelPlacement::Heading,
                ConfigControl::Choice {
                    options: WINDOW_TYPE,
                    initial: 0,
                    size: PillSize::Dot,
                },
            )],
        },
        ConfigSection {
            heading: "Window Effect",
            fields: &[field(
                "window_effect",
                "Window Effect",
                LabelPlacement::Heading,
                choice(WINDOW_EFFECT, 1),
            )],
        },
    ],
};

/// Builds a log window page; the two pages differ only in their keys.
macro_rules! window_page {
    ($title:literal, $prefix:literal) => {
        ConfigPage {
            category: "Windows",
            title: $title,
            sections: &[ConfigSection {
                heading: "Log Window",
                fields: &[
                    field(
                        concat!($prefix, "_reactive"),
                        "Reactive window sizing",
                        LabelPlacement::OwnLine,
                        choice(REACTIVE, 1),
                    ),
                    field(
                        concat!($prefix, "_max_lines"),
                        "Maximum lines displayed",
                        LabelPlacement::OwnLine,
                        slider(MAX_LINES, 10, 683, true),
                    ),
                    field(
                        concat!($prefix, "_min_lines"),
                        "Minimum lines displayed",
                        LabelPlacement::OwnLine,
                        slider(MIN_LINES, 0, 684, true),
                    ),
                    field(
                        concat!($prefix, "_width"),
                        "Window Width",
                        LabelPlacement::OwnLine,
                        slider((0, WIDTH_LEVELS), WIDTH_LEVELS, 685, false),
                    ),
                    field(
                        concat!($prefix, "_resize_time"),
                        "Resize Time",
                        LabelPlacement::OwnLine,
                        slider((0, RESIZE_LEVELS), DEFAULT_RESIZE_LEVEL, 197, false),
                    ),
                ],
            }],
        }
    };
}

pub static WINDOWS_ONE: ConfigPage = window_page!("Window Settings (Window 1)", "log1");
pub static WINDOWS_TWO: ConfigPage = window_page!("Window Settings (Window 2)", "log2");
