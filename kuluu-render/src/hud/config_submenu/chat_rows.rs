//! The chat categories that the Log and Font Colors lists show, in the
//! reference order, with the keys of their log switches and colours.

use kuluu_snapshot::ChatChannel;

use super::{choice, field, option, COLOR_LEVELS};
use crate::hud::config_page::{
    ChoiceOption, ConfigControl, ConfigField, ConfigKey, HelpEntry, LabelPlacement, SliderSpec,
};

/// One chat category.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChatRow {
    pub label: &'static str,
    /// The Font Colors sample line, drawn in the category's colour.
    pub sample: &'static str,
    /// The Kuluu chat channel the colour applies to. `None` where Kuluu has
    /// no such channel yet; the colour is then stored but unused.
    pub channel: Option<ChatChannel>,
    /// The initial colour. Mapped rows take the chat log's current channel
    /// colour; the others are unmeasured estimates of the reference sample.
    pub initial_rgb: [u8; 3],
    /// Whether the row shows in log Window 1 and Window 2.
    pub log: [ConfigKey; 2],
    /// The R, G and B levels.
    pub color: [ConfigKey; 3],
}

const LOG_SWITCH: &[ChoiceOption] = &[option("ON", 1, 907), option("OFF", 0, 907)];

const fn log_field(key: &'static str, label: &'static str, initial: u16) -> ConfigField {
    field(
        key,
        label,
        LabelPlacement::OwnLine,
        choice(LOG_SWITCH, initial),
    )
}

const fn color_field(key: &'static str, label: &'static str, initial: u8) -> ConfigField {
    field(
        key,
        label,
        LabelPlacement::AtControl,
        ConfigControl::Slider(SliderSpec {
            max: COLOR_LEVELS,
            initial: initial as u16,
            help: HelpEntry(489),
            end_marks: false,
            label_tint: None,
            value_text: false,
        }),
    )
}

/// Builds [`CHAT_ROWS`] and [`LIST_FIELDS`] from one table, so each row's
/// keys and fields cannot drift apart.
macro_rules! chat_rows {
    ($( ($id:literal, $label:literal, $sample:literal, $channel:expr, [$r:literal, $g:literal, $b:literal]) ),* $(,)?) => {
        pub static CHAT_ROWS: &[ChatRow] = &[$(
            ChatRow {
                label: $label,
                sample: $sample,
                channel: $channel,
                initial_rgb: [$r, $g, $b],
                log: [
                    ConfigKey::new(concat!("log_window1_", $id)),
                    ConfigKey::new(concat!("log_window2_", $id)),
                ],
                color: [
                    ConfigKey::new(concat!("font_color_", $id, "_r")),
                    ConfigKey::new(concat!("font_color_", $id, "_g")),
                    ConfigKey::new(concat!("font_color_", $id, "_b")),
                ],
            },
        )*];

        /// Window 1 starts with every row OFF and Window 2 with every row
        /// ON, as the reference trial character showed them.
        pub(super) static LIST_FIELDS: &[ConfigField] = &[$(
            log_field(concat!("log_window1_", $id), $label, 0),
            log_field(concat!("log_window2_", $id), $label, 1),
            color_field(concat!("font_color_", $id, "_r"), "R", $r),
            color_field(concat!("font_color_", $id, "_g"), "G", $g),
            color_field(concat!("font_color_", $id, "_b"), "B", $b),
        )*];
    };
}

// Samples observed: Say, Yell, Message and NPC. The others follow the
// observed prefixes (">>" for Tell, "(Player)" for Party, "<Player>" for
// Linkshell, "Sample(J):" for Assist) with unconfirmed wording.
chat_rows![
    (
        "say",
        "Immediate vicinity (\"Say\")",
        "Player: Color of \"say\" text",
        Some(ChatChannel::Say),
        [255, 255, 255]
    ),
    (
        "tell",
        "Tell target only (\"Tell\")",
        ">>Player : Color of \"tell\" text",
        Some(ChatChannel::Tell),
        [242, 102, 242]
    ),
    (
        "party",
        "All party members (\"Party\")",
        "(Player) Color of \"party\" text",
        Some(ChatChannel::Party),
        [128, 166, 255]
    ),
    (
        "linkshell",
        "Linkshell group (\"Linkshell\")",
        "<Player> Color of \"linkshell\" text",
        Some(ChatChannel::Linkshell),
        [102, 242, 128]
    ),
    (
        "linkshell2",
        "Linkshell group 2 (\"Linkshell 2\")",
        "<Player> Color of \"linkshell 2\" text",
        None,
        [140, 230, 140]
    ),
    (
        "assist_j",
        "Assistance in Japanese (\"Assist J\")",
        "Sample(J): AssistJ text color",
        None,
        [140, 170, 255]
    ),
    (
        "assist_e",
        "Assistance in English (\"Assist E\")",
        "Sample(E): AssistE text color",
        None,
        [140, 170, 255]
    ),
    (
        "unity",
        "Unity group (\"Unity\")",
        "{Player} Color of \"unity\" text",
        None,
        [255, 240, 120]
    ),
    (
        "emotes",
        "Emotes",
        "Player: Color of emote text",
        Some(ChatChannel::Emote),
        [232, 235, 242]
    ),
    (
        "messages",
        "Messages (\"Message\")",
        "Message: Color of Friend List messages",
        None,
        [255, 255, 255]
    ),
    (
        "npc",
        "NPC conversations",
        "Townswoman : Color of NPC text",
        None,
        [255, 255, 255]
    ),
    (
        "shout",
        "Wide area (\"Shout\")",
        "Player: Color of \"shout\" text",
        Some(ChatChannel::Shout),
        [255, 166, 115]
    ),
    (
        "yell",
        "Extremely wide area (\"Yell\")",
        "Player: Color of \"yell\" text",
        Some(ChatChannel::Yell),
        [255, 128, 128]
    ),
];
