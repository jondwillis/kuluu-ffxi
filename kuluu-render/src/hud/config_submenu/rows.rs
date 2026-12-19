//! The message categories that the Log and Font Colors lists show, in the
//! reference order, with the keys of their log switches and colours.
//!
//! Observed for the trial character and after both Default resets: Window 1
//! shows For Self, For Others and System and no chat; Window 2 shows chat
//! only.

use kuluu_snapshot::ChatChannel;

use super::{choice, field, option, COLOR_LEVELS};
use crate::hud::config_page::{
    ChoiceOption, ConfigControl, ConfigField, ConfigKey, HelpEntry, LabelPlacement, SliderSpec,
};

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

    pub fn rows(self) -> &'static [LogRow] {
        match self {
            Self::Chat => CHAT_ROWS,
            Self::ForSelf => SELF_ROWS,
            Self::ForOthers => OTHERS_ROWS,
            Self::System => SYSTEM_ROWS,
        }
    }
}

/// Every row of every group.
pub fn all_rows() -> impl Iterator<Item = &'static LogRow> {
    RowGroup::ALL.into_iter().flat_map(RowGroup::rows)
}

/// One message category.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogRow {
    /// The Font Colors list label.
    pub label: &'static str,
    /// The Log list label.
    pub log_label: &'static str,
    /// The Font Colors sample line, drawn in the category's colour.
    pub sample: &'static str,
    /// The Kuluu chat channels the row's colour and log switches apply to.
    /// Empty where Kuluu has no such channel yet; the values are then
    /// stored but unused. A message row lists the game messages by the log
    /// mode the reference showed for them.
    pub channels: &'static [ChatChannel],
    /// The reference log modes whose Config > Log Window 1 and 2 rows route
    /// them. Chat rows leave this empty: their channel does the routing.
    /// Unlisted game-message modes have no row and stay in Window 1.
    pub log_modes: &'static [ChatChannel],
    /// The initial R, G and B levels, each 0 to [`COLOR_LEVELS`]. Chat rows
    /// that have a channel take the chat log's channel colour. The other
    /// rows are estimates from the reference editor's bar lengths.
    pub initial: [u16; 3],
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

const fn color_field(key: &'static str, label: &'static str, initial: u16) -> ConfigField {
    field(
        key,
        label,
        LabelPlacement::AtControl,
        ConfigControl::Slider(SliderSpec {
            min: 0,
            max: COLOR_LEVELS,
            initial,
            help: HelpEntry(489),
            end_marks: false,
            label_tint: None,
            value_text: false,
            level_labels: None,
        }),
    )
}

/// A game message of one reference log mode.
const fn game(log_mode: u8) -> ChatChannel {
    ChatChannel::GameMessage {
        log_mode: Some(log_mode),
    }
}

/// The level whose drawn brightness is nearest an 8-bit channel value.
const fn level_of(channel: u8) -> u16 {
    (channel as u16 * 32 + 127) / 255
}

/// Builds one group's rows and fields from one table, so each row's keys
/// and fields cannot drift apart. `$w1` and `$w2` are the group's initial
/// switch in each log window.
macro_rules! log_rows {
    ($rows:ident, $fields:ident, $w1:literal, $w2:literal, $level:path, [$(
        ($id:literal, $label:literal, $log_label:literal, $sample:literal, $channel:expr,
         $log_modes:expr, [$r:literal, $g:literal, $b:literal])
    ),* $(,)?]) => {
        pub static $rows: &[LogRow] = &[$(
            LogRow {
                label: $label,
                log_label: $log_label,
                sample: $sample,
                channels: $channel,
                log_modes: $log_modes,
                initial: [$level($r), $level($g), $level($b)],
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

        static $fields: &[ConfigField] = &[$(
            log_field(concat!("log_window1_", $id), $log_label, $w1),
            log_field(concat!("log_window2_", $id), $log_label, $w2),
            color_field(concat!("font_color_", $id, "_r"), "R", $level($r)),
            color_field(concat!("font_color_", $id, "_g"), "G", $level($g)),
            color_field(concat!("font_color_", $id, "_b"), "B", $level($b)),
        )*];
    };
}

const fn level(level: u16) -> u16 {
    level
}

/// The list rows' fields, for key lookup and stored-value admission.
pub(super) fn list_fields() -> impl Iterator<Item = &'static ConfigField> {
    [CHAT_FIELDS, SELF_FIELDS, OTHERS_FIELDS, SYSTEM_FIELDS]
        .into_iter()
        .flatten()
}

// Samples observed: Say, Yell, Message and NPC. The others follow the
// observed prefixes (">>" for Tell, "(Player)" for Party, "<Player>" for
// Linkshell, "Sample(J):" for Assist) with unconfirmed wording.
log_rows!(
    CHAT_ROWS,
    CHAT_FIELDS,
    0,
    1,
    level_of,
    [
        (
            "say",
            "Immediate vicinity (\"Say\")",
            "Immediate vicinity (\"Say\")",
            "Player: Color of \"say\" text",
            &[ChatChannel::Say],
            &[],
            [255, 255, 255]
        ),
        (
            "tell",
            "Tell target only (\"Tell\")",
            "Tell target only (\"Tell\")",
            ">>Player : Color of \"tell\" text",
            &[ChatChannel::Tell],
            &[],
            [255, 168, 255]
        ),
        (
            "party",
            "All party members (\"Party\")",
            "All party members (\"Party\")",
            "(Player) Color of \"party\" text",
            &[ChatChannel::Party],
            &[],
            [95, 255, 255]
        ),
        (
            "linkshell",
            "Linkshell group (\"Linkshell\")",
            "Linkshell group (\"Linkshell\")",
            "<Player> Color of \"linkshell\" text",
            &[ChatChannel::Linkshell],
            &[],
            [197, 255, 255]
        ),
        (
            "linkshell2",
            "Linkshell group 2 (\"Linkshell 2\")",
            "Linkshell group 2 (\"Linkshell 2\")",
            "<Player> Color of \"linkshell 2\" text",
            &[],
            &[],
            [25, 255, 73]
        ),
        (
            "assist_j",
            "Assistance in Japanese (\"Assist J\")",
            "Assistance in Japanese (\"Assist J\")",
            "Sample(J): AssistJ text color",
            &[],
            &[],
            [31, 170, 255]
        ),
        (
            "assist_e",
            "Assistance in English (\"Assist E\")",
            "Assistance in English (\"Assist E\")",
            "Sample(E): AssistE text color",
            &[],
            &[],
            [31, 222, 255]
        ),
        (
            "unity",
            "Unity group (\"Unity\")",
            "Unity group (\"Unity\")",
            "{Player} Color of \"unity\" text",
            &[ChatChannel::Unity],
            &[],
            [255, 255, 136]
        ),
        (
            "emotes",
            "Emotes",
            "Emotes",
            "Player: Color of emote text",
            &[ChatChannel::Emote],
            &[],
            [209, 176, 255]
        ),
        (
            "messages",
            "Messages (\"Message\")",
            "Messages (\"Message\")",
            "Message: Color of Friend List messages",
            &[],
            &[],
            [255, 255, 255]
        ),
        (
            "npc",
            "NPC conversations",
            "NPC conversations",
            "Townswoman : Color of NPC text",
            &[],
            &[],
            [255, 255, 255]
        ),
        (
            "shout",
            "Wide area (\"Shout\")",
            "Wide area (\"Shout\")",
            "Player: Color of \"shout\" text",
            &[ChatChannel::Shout],
            &[],
            [255, 170, 151]
        ),
        (
            "yell",
            "Extremely wide area (\"Yell\")",
            "Extremely wide area (\"Yell\")",
            "Player: Color of \"yell\" text",
            &[ChatChannel::Yell],
            &[],
            [255, 128, 128]
        ),
    ]
);

// Levels follow the reference editor's bar lengths: about 1 px of the 66 px
// track for each level. The log modes are the ones the reference gave the
// lines that took each row's colour; rows with none were not observed.
log_rows!(
    SELF_ROWS,
    SELF_FIELDS,
    1,
    0,
    level,
    [
        (
            "self_recover",
            "HP/MP you recover",
            "HP/MP you recover",
            "Player recovers 10 HP.",
            &[game(31)],
            &[game(31)],
            [26, 38, 50]
        ),
        (
            "self_lose",
            "HP/MP you lose",
            "HP/MP you lose",
            "Enemy hits Player for 1 point of damage.",
            &[game(28)],
            &[game(28)],
            [42, 20, 20]
        ),
        (
            "self_beneficial",
            "Beneficial effects you are granted",
            "Beneficial effects you are granted",
            "Player gains beneficial effect.",
            &[],
            &[game(56), game(101)],
            [34, 34, 34]
        ),
        (
            "self_detrimental",
            "Detrimental effects you receive",
            "Detrimental effects you receive",
            "Player receives detrimental effect.",
            &[],
            &[game(102)],
            [34, 34, 34]
        ),
        (
            "self_resist",
            "Effects you resist",
            "Effects you resist",
            "No effect on Player.",
            &[],
            &[game(59)],
            [34, 34, 24]
        ),
        (
            "self_evade",
            "Actions you evade",
            "Actions you evade",
            "Enemy misses Player.",
            &[game(29)],
            &[game(29)],
            [34, 34, 34]
        ),
    ]
);

log_rows!(
    OTHERS_ROWS,
    OTHERS_FIELDS,
    1,
    0,
    level,
    [
        (
            "others_recover",
            "HP/MP others recover",
            "HP/MP others recover",
            "Ally recovers 10 HP.",
            &[],
            &[game(24), game(43)],
            [38, 50, 61]
        ),
        (
            "others_lose",
            "HP/MP others lose",
            "HP/MP others lose",
            "Enemy hits Ally for 10 points of damage.",
            &[game(20)],
            &[game(20), game(25), game(32), game(40)],
            [50, 34, 34]
        ),
        (
            "others_beneficial",
            "Beneficial effects others are granted",
            "Beneficial effects others are granted",
            "Ally gains beneficial effect.",
            &[],
            &[game(64), game(111)],
            [34, 34, 34]
        ),
        (
            "others_detrimental",
            "Detrimental effects others receive",
            "Detrimental effects others receive",
            "Ally receives detrimental effect.",
            &[],
            &[game(107)],
            [34, 34, 34]
        ),
        (
            "others_resist",
            "Effects others resist",
            "Effects others resist",
            "No effect on Enemy.",
            &[],
            &[game(63), game(69)],
            [42, 34, 20]
        ),
        (
            "others_evade",
            "Actions others evade",
            "Actions others evade",
            "Enemy misses Ally.",
            &[game(21)],
            &[game(21), game(33), game(41)],
            [31, 31, 31]
        ),
    ]
);

log_rows!(
    SYSTEM_ROWS,
    SYSTEM_FIELDS,
    1,
    0,
    level,
    [
        (
            "system_battle",
            "Standard battle messages",
            "Battle Messages",
            "Player starts casting Spell.",
            &[game(90), game(122)],
            &[
                game(51),
                game(52),
                game(90),
                game(100),
                game(105),
                game(110),
                game(112),
                game(122),
                game(177)
            ],
            [34, 34, 9]
        ),
        (
            "system_help",
            "Calls for help",
            "Calls for help",
            "Player calls for help!",
            &[game(16)],
            &[game(16)],
            [50, 27, 53]
        ),
        (
            "system_basic",
            "Basic system messages",
            "Basic system messages",
            "Player's craft skill rises 0.1 points!",
            // The reference Log switch also hid the /clock lines (mode
            // 140); whether this colour applies to them is unobserved.
            &[game(129), game(133), game(140)],
            &[game(121), game(127), game(129), game(133), game(140)],
            [50, 50, 24]
        ),
    ]
);
