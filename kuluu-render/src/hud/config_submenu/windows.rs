//! The Windows pages: Shared, Window 1 and Window 2.
//!
//! The chat log does not read these fields yet except Timestamp, which the
//! host binds to the `/timestamp` state. Slider ranges are estimates:
//! Maximum lines showed "10" at about half fill and stepped one line per
//! press; the Window Width and Resize Time scales are unobserved.

use super::{choice, field, option, slider};
use crate::hud::config_page::{ChoiceOption, ConfigKey, ConfigPage, ConfigSection, LabelPlacement};

/// The Shared page's Timestamp field. Values are option positions:
/// 0 minutes, 1 seconds, 2 off.
pub const CHAT_TIMESTAMP: ConfigKey = ConfigKey::new("chat_timestamp");

/// A choice row whose section heading is its only label. The page presenter
/// draws no label for a choice row placed at its control.
const HEADING_ONLY: LabelPlacement = LabelPlacement::AtControl;

const MULTI_WINDOW: &[ChoiceOption] = &[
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

/// The most log lines the line sliders reach. Unobserved; 20 puts the
/// observed 10 at half fill.
const LINE_LEVELS: u16 = 20;
const LEVELS: u16 = 100;

pub static WINDOWS_SHARED: ConfigPage = ConfigPage {
    category: "Windows",
    title: "Window Settings (Shared)",
    sections: &[
        ConfigSection {
            heading: "Log Window",
            fields: &[
                field(
                    "multi_window",
                    "Multi-window",
                    LabelPlacement::OwnLine,
                    choice(MULTI_WINDOW, 2),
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
                HEADING_ONLY,
                choice(WINDOW_TYPE, 0),
            )],
        },
        ConfigSection {
            heading: "Window Effect",
            fields: &[field(
                "window_effect",
                "Window Effect",
                HEADING_ONLY,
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
                        slider(LINE_LEVELS, 10, 683, true),
                    ),
                    field(
                        concat!($prefix, "_min_lines"),
                        "Minimum lines displayed",
                        LabelPlacement::OwnLine,
                        slider(LINE_LEVELS, 0, 684, true),
                    ),
                    field(
                        concat!($prefix, "_width"),
                        "Window Width",
                        LabelPlacement::OwnLine,
                        slider(LEVELS, LEVELS, 685, false),
                    ),
                    field(
                        concat!($prefix, "_resize_time"),
                        "Resize Time",
                        LabelPlacement::OwnLine,
                        slider(LEVELS, 6, 197, false),
                    ),
                ],
            }],
        }
    };
}

pub static WINDOWS_ONE: ConfigPage = window_page!("Window Settings (Window 1)", "log1");
pub static WINDOWS_TWO: ConfigPage = window_page!("Window Settings (Window 2)", "log2");
