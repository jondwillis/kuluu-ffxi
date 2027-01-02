//! The message categories that the Log and Font Colors lists show, in the
//! reference order, with the keys of their log switches and colours.
//!
//! Observed for the trial character and after both Default resets: Window 1
//! shows For Self, For Others and System and no chat; Window 2 shows chat
//! only.

use std::sync::LazyLock;

use kuluu_snapshot::ChatChannel;

use super::{choice, field, option, COLOR_LEVELS};
use crate::hud::config_page::{
    ChoiceOption, ConfigControl, ConfigField, ConfigKey, HelpEntry, LabelPlacement, SliderSpec,
};

pub use kuluu_render_ui::config_ids::RowGroup;

/// The category table side of [`RowGroup`].
pub trait RowGroupExt {
    fn rows(self) -> &'static [LogRow];
}

impl RowGroupExt for RowGroup {
    fn rows(self) -> &'static [LogRow] {
        match self {
            Self::Chat => CHAT_ROWS,
            Self::ForSelf => SELF_ROWS,
            Self::ForOthers => OTHERS_ROWS,
            Self::System => SYSTEM_ROWS,
        }
    }
}

/// The position in [`all_rows`] of the row that lists `channel`.
pub fn row_of(channel: ChatChannel) -> Option<usize> {
    static BY_MODE: LazyLock<[Option<u8>; 256]> = LazyLock::new(|| {
        std::array::from_fn(|mode| u8::try_from(find_row(game(mode as u8))?).ok())
    });
    match channel {
        ChatChannel::GameMessage { log_mode } => BY_MODE[usize::from(log_mode?)].map(usize::from),
        channel => find_row(channel),
    }
}

fn find_row(channel: ChatChannel) -> Option<usize> {
    all_rows().position(|row| row.channels.contains(&channel))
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
    /// The channels the row's colour and Config > Log switches apply to: the
    /// one table for both, as in the reference
    /// (docs/charts/config-options-without-effect.md#chat-rows-that-no-line-uses,
    /// docs/font-colors-mode-to-row-map-implement-1462-w15-20261222.json).
    /// Unlisted channels and modes have no row and stay in Window 1.
    pub channels: &'static [ChatChannel],
    /// The initial R, G and B levels, each 0 to [`COLOR_LEVELS`]: the
    /// reference defaults read in each row's editor after Font Colors Default.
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
        }),
    )
}

/// A game message of one reference log mode.
const fn game(log_mode: u8) -> ChatChannel {
    ChatChannel::GameMessage {
        log_mode: Some(log_mode),
    }
}

/// The game messages of one row's reference log modes.
macro_rules! modes {
    ($($mode:literal),*) => {
        [$(game($mode)),*]
    };
}

/// Builds one group's rows and fields from one table, so each row's keys
/// and fields cannot drift apart. `$w1` and `$w2` are the group's initial
/// switch in each log window.
macro_rules! log_rows {
    ($rows:ident, $fields:ident, $w1:literal, $w2:literal, $level:path, [$(
        ($id:literal, $label:literal, $log_label:literal, $sample:literal, $channel:expr,
         [$r:literal, $g:literal, $b:literal])
    ),* $(,)?]) => {
        pub static $rows: &[LogRow] = &[$(
            LogRow {
                label: $label,
                log_label: $log_label,
                sample: $sample,
                channels: $channel,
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

// Levels are the reference defaults read in each Chat editor after Font
// Colors Default, recorded in
// docs/font-color-defaults-live-survey-w49-20261219.json (levels 0 to 63).
// Samples observed: Say, Yell, Message and NPC. The others follow the observed prefixes (">>" for Tell, "(Player)" for
// Party, "<Player>" for Linkshell, "Sample(J):" for Assist) with unconfirmed
// wording.
log_rows!(
    CHAT_ROWS,
    CHAT_FIELDS,
    0,
    1,
    level,
    [
        (
            "say",
            "Immediate vicinity (\"Say\")",
            "Immediate vicinity (\"Say\")",
            "Player: Color of \"say\" text",
            &[ChatChannel::Say, game(1), game(9)],
            [32, 32, 32]
        ),
        (
            "tell",
            "Tell target only (\"Tell\")",
            "Tell target only (\"Tell\")",
            ">>Player : Color of \"tell\" text",
            &[ChatChannel::Tell, game(4), game(12)],
            [40, 16, 40]
        ),
        (
            "party",
            "All party members (\"Party\")",
            "All party members (\"Party\")",
            "(Player) Color of \"party\" text",
            &[ChatChannel::Party, game(5), game(13), game(210)],
            [8, 48, 40]
        ),
        (
            "linkshell",
            "Linkshell group (\"Linkshell\")",
            "Linkshell group (\"Linkshell\")",
            "<Player> Color of \"linkshell\" text",
            &[ChatChannel::Linkshell, game(6), game(14), game(205)],
            [20, 63, 24]
        ),
        (
            "linkshell2",
            "Linkshell group 2 (\"Linkshell 2\")",
            "Linkshell group 2 (\"Linkshell 2\")",
            "<Player> Color of \"linkshell 2\" text",
            &[ChatChannel::Linkshell2, game(213), game(214), game(217)],
            [0, 51, 0]
        ),
        (
            "assist_j",
            "Assistance in Japanese (\"Assist J\")",
            "Assistance in Japanese (\"Assist J\")",
            "Sample(J): AssistJ text color",
            &[ChatChannel::AssistJ, game(219), game(220)],
            [0, 20, 63]
        ),
        (
            "assist_e",
            "Assistance in English (\"Assist E\")",
            "Assistance in English (\"Assist E\")",
            "Sample(E): AssistE text color",
            &[ChatChannel::AssistE, game(221), game(222)],
            [0, 28, 63]
        ),
        (
            "unity",
            "Unity group (\"Unity\")",
            "Unity group (\"Unity\")",
            "{Player} Color of \"unity\" text",
            &[ChatChannel::Unity, game(211), game(212)],
            [63, 43, 15]
        ),
        (
            "emotes",
            "Emotes",
            "Emotes",
            "Player: Color of emote text",
            &[ChatChannel::Emote, game(7), game(15), game(208)],
            [24, 20, 40]
        ),
        (
            "messages",
            "Messages (\"Message\")",
            "Messages (\"Message\")",
            "Message: Color of Friend List messages",
            // The reference's modes 17 and 18, which no known line uses.
            &[],
            [40, 52, 52]
        ),
        (
            "npc",
            "NPC conversations",
            "NPC conversations",
            "Townswoman : Color of NPC text",
            &modes![142, 143, 144, 145, 146, 147, 148, 149, 150, 151, 152, 153, 190],
            [32, 32, 32]
        ),
        (
            "shout",
            "Wide area (\"Shout\")",
            "Wide area (\"Shout\")",
            "Player: Color of \"shout\" text",
            &[ChatChannel::Shout, game(2), game(10)],
            [40, 20, 16]
        ),
        (
            "yell",
            "Extremely wide area (\"Yell\")",
            "Extremely wide area (\"Yell\")",
            "Player: Color of \"yell\" text",
            &[ChatChannel::Yell, game(3), game(11)],
            [40, 16, 12]
        ),
    ]
);

// Levels of the For Self, For Others and System rows are the reference
// defaults read in each editor after Font Colors Default, recorded in
// docs/font-color-defaults-message-rows-implement-846d-w47-20261221.json.
// A row's log modes are the reference's colour table for it.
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
            &modes![30, 31],
            [24, 36, 48]
        ),
        (
            "self_lose",
            "HP/MP you lose",
            "HP/MP you lose",
            "Enemy hits Player for 1 point of damage.",
            &modes![28],
            [40, 16, 16]
        ),
        (
            "self_beneficial",
            "Beneficial effects you are granted",
            "Beneficial effects you are granted",
            "Player gains beneficial effect.",
            &modes![56, 81, 101],
            [32, 32, 32]
        ),
        (
            "self_detrimental",
            "Detrimental effects you receive",
            "Detrimental effects you receive",
            "Player receives detrimental effect.",
            &modes![57, 82, 102],
            [32, 32, 32]
        ),
        (
            "self_resist",
            "Effects you resist",
            "Effects you resist",
            "No effect on Player.",
            &modes![59],
            [32, 32, 20]
        ),
        (
            "self_evade",
            "Actions you evade",
            "Actions you evade",
            "Enemy misses Player.",
            &modes![29, 70, 84, 104],
            [32, 32, 32]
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
            &modes![22, 23, 24, 27, 34, 35, 42, 43, 162, 165, 187, 188],
            [36, 48, 60]
        ),
        (
            "others_lose",
            "HP/MP others lose",
            "HP/MP others lose",
            "Enemy hits Ally for 10 points of damage.",
            &modes![20, 25, 32, 40, 163, 185],
            [48, 32, 32]
        ),
        (
            "others_beneficial",
            "Beneficial effects others are granted",
            "Beneficial effects others are granted",
            "Ally gains beneficial effect.",
            &modes![60, 64, 86, 91, 106, 111, 175, 178, 183],
            [32, 32, 32]
        ),
        (
            "others_detrimental",
            "Detrimental effects others receive",
            "Detrimental effects others receive",
            "Ally receives detrimental effect.",
            &modes![61, 65, 87, 92, 107, 112, 174, 176, 182],
            [32, 32, 32]
        ),
        (
            "others_resist",
            "Effects others resist",
            "Effects others resist",
            "No effect on Enemy.",
            &modes![63, 67, 68, 69, 170, 189],
            [40, 32, 16]
        ),
        (
            "others_evade",
            "Actions others evade",
            "Actions others evade",
            "Enemy misses Ally.",
            &modes![21, 26, 33, 41, 71, 72, 89, 94, 109, 114, 164, 173, 181, 184, 186],
            [28, 28, 28]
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
            &modes![
                50, 51, 52, 55, 58, 62, 66, 80, 83, 85, 88, 90, 93, 100, 103, 105, 108, 110, 113,
                122, 168, 169, 171, 172, 177, 179, 180
            ],
            [32, 32, 4]
        ),
        (
            "system_help",
            "Calls for help",
            "Calls for help",
            "Player calls for help!",
            &modes![8, 16],
            [48, 24, 52]
        ),
        (
            "system_basic",
            "Basic system messages",
            "Basic system messages",
            "Player's craft skill rises 0.1 points!",
            &modes![121, 127, 128, 129, 130, 131, 132, 133, 134, 135, 136, 137, 138, 139, 140],
            [48, 48, 20]
        ),
    ]
);
