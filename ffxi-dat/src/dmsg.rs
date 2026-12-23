//! Parser for FFXI per-zone **dialog string DAT** files — the `DialogTable`
//! format that holds the text the event VM renders (NPC speech, menu prompts).
//! Each zone's event bytecode references these entries by index.
//!
//! Format and the XOR-0x80 obfuscation re-expressed from POLUtils
//! `PlayOnline.FFXI/FileTypes/DialogTable.cs` + `Things/DialogTableEntry.cs`
//! (vendored, build-time reference), verified against a retail install:
//!
//! ```text
//! u32 magic     = 0x10000000 + (file_len - 4)
//! u32 offsets[] ^ 0x80808080   // [0] = 4*count = table size; offsets rel. byte 4
//! u8  text[]    ^ 0x80         // per-entry, sliced by adjacent offsets
//! ```
//!
//! Text decode handles ASCII, the control-code placeholder system and standard
//! Shift-JIS (cp932) double-byte characters. Double-byte codes outside the
//! standard, which the game uses for its own symbols, surface as `\u{FFFD}`.

const TEXT_XOR: u8 = 0x80;
/// Offset entries in the DialogTable header are stored XORed with this value;
/// exported so other crates' fixtures can synthesise a valid table without
/// re-typing the format's value.
pub const OFFSET_XOR: u32 = 0x8080_8080;
const MAGIC_BASE: u32 = 0x1000_0000;

// DialogTable control codes (POLUtils Things/DialogTableEntry.cs).
/// Text X position for the message-box renderer: two position bytes
/// (`p1 << 8 | p0`), no visible text. The zone-230 event-503 narration lines
/// open with `set_x(80)` so their subtitles anchor off the dialog frame —
/// consuming the pair keeps its parameter bytes from leaking as "PT".
/// (research/cexi-docs/dialog/format.md, set_x row.)
const CC_SET_X: u8 = 0x02;
/// Text Y position — see [`CC_SET_X`]; the narration lines' `set_y(340)`.
/// The reference stores it and draws the line frameless at the stored X,Y
/// (docs/event-hud-hide-triggers-paired-20261215.json, case D5).
const CC_SET_Y: u8 = 0x03;
pub(crate) const CC_NEWLINE: u8 = 0x07;
const CC_PLAYER_NAME: u8 = 0x08;
const CC_SPEAKER_NAME: u8 = 0x09;
pub(crate) const CC_NUM: u8 = 0x0a;
const CC_SELECTION: u8 = 0x0b;
const CC_CHOICE: u8 = 0x0c;
/// `0x0E <n>`: a non-printing message cue. The pinned reference's dialog text
/// processor (recomp `f_100c1650`, jump target `0x100c288c`) consumes the code
/// and one parameter byte. It passes the value of message parameter slot `n`
/// to a sound request and writes no text. The parameter byte can equal
/// a double-byte lead or a control code (Upper Jeuno 244 #13806 has `0E 1E`),
/// so the code consumes it. See [`MARKER_MESSAGE_CUE`].
const CC_MESSAGE_CUE: u8 = 0x0e;
const CC_ITEM: u8 = 0x19;
const CC_KEY_ITEM: u8 = 0x1a;
const CC_CHOCOBO_NAME: u8 = 0x1c;
const CC_SET_COLOR: u8 = 0x1e;
/// `0x1F <mode>`: the chat-log message type of the line. The mode byte can
/// equal a double-byte lead, so the code consumes it.
const CC_LOG_MODE: u8 = 0x1f;
pub(crate) const CC_AUTO: u8 = 0x7f;
/// `0x7F 0x85`: the `[male/female]` alternative that follows is chosen by the
/// local player's gender; see [`MARKER_PLAYER_GENDER`]. It is the one 0x7f code
/// with no parameter byte (POLUtils Things/DialogTableEntry.cs, the 0x7f
/// branch). ROM/25/41.DAT of game 30261102_0 reads `Hey, 7F 85 [mister/miss]!`.
const AUTO_GENDER_CHOICE: u8 = 0x85;
/// `0x7F 0x94 <n>`: numeric parameter `n` printed with at least two digits.
const AUTO_PADDED_NUM: u8 = 0x94;
/// `0x7F 0x80 <mode>`: sets the case mode (1..4) of the next substitution;
/// see [`apply_case_mode`]. The reference stores the mode and clears it after
/// the next substituted string.
const AUTO_CAPITALIZE: u8 = 0x80;
/// `0x7F 0x95 <n>`: event parameter `n` printed as `$` plus hexadecimal.
const AUTO_HEX_E: u8 = 0x95;
/// `0x7F 0x96 <n>`: event parameter `n` printed as `%` plus binary.
const AUTO_BINARY_E: u8 = 0x96;
/// `0x7F 0x97 <n>`: battle parameter `n` printed as `$` plus hexadecimal.
const AUTO_HEX_B: u8 = 0x97;
/// `0x7F 0x92 <n>`: the `[singular/plural]` alternative that follows is
/// chosen by numeric parameter `n`; see [`MARKER_PLURAL`]. Zone 230 entry 63
/// reads `within <n1> minute 7F 92 01 [/s].`.
const AUTO_PLURAL: u8 = 0x92;
/// `0x7F 0xB4 <n>`: numeric parameter `n` printed as a grouped gil amount,
/// "1,500 gil". Mog Garden entry 7592 reads `GIL:7F B4 00`.
const AUTO_GIL: u8 = 0xB4;
/// `0x7F 0x93`: the line's string argument. The code is two bytes long, so
/// the next byte is text: zone 101 entry 11011 reads `I'm 7F 93, your`.
const AUTO_LINE_STRING: u8 = 0x93;
/// `0x7F <kind> <n>`: one calendar field of the timestamp in parameter `n`,
/// or a whole Earth or Vana'diel date string (0xAB, 0xAC). The field kinds
/// and their widths are in docs/sysmes-7f-b7-research-20261202.md.
const AUTO_DATE_FIELDS: [(u8, &str); 13] = [
    (0xA0, MARKER_DATE_YEAR),
    (0xA1, MARKER_DATE_MONTH),
    (0xA2, MARKER_DATE_DAY),
    (0xA3, MARKER_DATE_HOUR),
    (0xA4, MARKER_DATE_MINUTE_UNPADDED),
    (0xA5, MARKER_DATE_SECOND_UNPADDED),
    (0xA6, MARKER_DATE_MONTH_PADDED),
    (0xA7, MARKER_DATE_DAY_PADDED),
    (0xA8, MARKER_DATE_HOUR_PADDED),
    (0xA9, MARKER_DATE_MINUTE),
    (0xAA, MARKER_DATE_SECOND),
    (0xAB, MARKER_EARTH_TIME),
    (0xAC, MARKER_VANA_TIME),
];
pub(crate) const PRINTABLE: std::ops::RangeInclusive<u8> = 0x20..=0x7e;

// Inline substitution tag: `01 <len> <kind> <data…>` where `len` is the whole
// tag's byte count and `data` holds `82 <0x80|param>` message-parameter
// references — the newer FFXiMain tag family POLUtils predates and decodes as
// garbage. Grammar verified byte-for-byte against the zone-230 DialogTable
// (horizonxi-2023 ROM/25/39 entries 6428/6434/6437/6440/6446/6447;
// retail-2026-09 carries them 3-5 entries higher) cross-checked with the LSB
// messageSpecial call signatures that fill their parameters
// (vendor/server/scripts/globals/npc_util.lua giveKeyItem,
// vendor/server/scripts/globals/sparkshop.lua YOU_OBTAIN_ITEM(item, count)).
pub(crate) const CC_INLINE_TAG: u8 = 0x01;
/// `01 <len> <kind>` — anything shorter cannot be a tag.
const INLINE_TAG_MIN_LEN: usize = 3;
const INLINE_TAG_PARAM_REF: u8 = 0x82;
/// Param indexes arrive offset into the high-bit range: `0x80 | index`.
const INLINE_TAG_PARAM_BASE: u8 = 0x80;
pub(crate) const INLINE_KIND_NUM: u8 = 0x03;
/// The second numeric kind, carrying the count that an adjacent
/// [`INLINE_KIND_ITEM_COUNTED_PLURAL`] tag pluralizes ("You synthesized 2 fire
/// crystals." in the system-message table, entry 160).
pub(crate) const INLINE_KIND_NUM2: u8 = 0x04;
/// Item-name substitutions. The kinds differ only in the grammatical form the
/// client selects — the surrounding article ("a", "the") and any count come
/// from separate slots in the entry, so every one of them renders as the plain
/// item name. Kinds observed across the horizonxi-2023 zone DialogTables and the
/// system-message table (ROM/27/76.DAT): 0x23 bare, 0x25 plural, 0x26 after
/// "the", 0x27 after the a/an article slot, 0x28 after "any", 0x29 counted,
/// 0x2A counted plural.
pub(crate) const INLINE_KIND_ITEM: u8 = 0x23;
/// Singular item directly behind the a/an article slot — the fishing "caught a
/// <item>!" and digging "You dig up a <item>" lines use it.
pub(crate) const INLINE_KIND_ITEM_SINGULAR_ARTICLED: u8 = 0x24;
pub(crate) const INLINE_KIND_ITEM_PLURAL: u8 = 0x25;
pub(crate) const INLINE_KIND_ITEM_DEFINITE: u8 = 0x26;
pub(crate) const INLINE_KIND_ITEM_ARTICLED: u8 = 0x27;
pub(crate) const INLINE_KIND_ITEM_ANY: u8 = 0x28;
pub(crate) const INLINE_KIND_ITEM_COUNTED: u8 = 0x29;
pub(crate) const INLINE_KIND_ITEM_COUNTED_PLURAL: u8 = 0x2a;
pub(crate) const INLINE_KIND_KEY_ITEM: u8 = 0x33;
/// Key-item name in its plural form ("moglophones II"). The Pilgrim Moogle's
/// Gaol line (zone 247 entry 12230 on game 30261102_0) opens with it; the
/// pinned reference prints "Moglophones II". The install's key-item table
/// holds the plural in the column after the in-text name.
pub(crate) const INLINE_KIND_KEY_ITEM_PLURAL: u8 = 0x35;
/// Key-item name behind its own article. Zone 234 entry 6781 (game
/// 30261102_0), "you must possess <tag> and have ...", uses it with the
/// key-item id in parameter 7. The pinned reference prints "a chocobo
/// license" there.
pub(crate) const INLINE_KIND_KEY_ITEM_ARTICLED: u8 = 0x36;
/// Status-effect name. Observed in the basic-message table's effect lines,
/// whose LSB counterpart names the slot `<status>`
/// (vendor/server/src/map/enums/msg_basic.h MsgBasic UsesSkillGainsEffect).
pub(crate) const INLINE_KIND_STATUS: u8 = 0x13;
/// Status-effect name in its adjective form ("paralyzed") for the effect id
/// the parameter holds. The "is <status>" lines of the basic-message table
/// (entries 203 and 236) use it.
pub(crate) const INLINE_KIND_STATUS_ADJECTIVE: u8 = 0x14;
/// Records of Eminence objective name of the objective id the parameter
/// holds. Basic-message entry 704 ("You have undertaken ...") uses it
/// (docs/roe-data-sources-20261215.md section 3).
pub(crate) const INLINE_KIND_ROE_OBJECTIVE: u8 = 0x41;
/// Records of Eminence objective name in event text, by the message
/// parameter that holds the objective id. Zone 230 entry 16179 (game
/// 30261102_0, Unity join dialogue, event 3526) uses it: "Why, sweetie--is
/// that <tag> you have set there?". The pinned reference prints the
/// objective's name there in the objective colour.
pub(crate) const INLINE_KIND_EVENT_ROE_OBJECTIVE: u8 = 0x40;
/// Title name of the title id the parameter holds. The title changer's
/// menu rows and song in zone 230 use it: entry 8991 lists rows for
/// parameters 1 to 28, and entry 8984 opens with parameter 6
/// (docs/npc-title-selection-observations-20261122.json).
pub(crate) const INLINE_KIND_TITLE: u8 = 0x12;
/// Weather name, adjective form ("dusty"), of the weather id the parameter
/// holds. The weather forecaster's lines in zone 245 use it and
/// [`INLINE_KIND_WEATHER`].
pub(crate) const INLINE_KIND_WEATHER_ADJECTIVE: u8 = 0x17;
/// Weather name, noun form ("dust storms"), of the weather id the parameter
/// holds.
pub(crate) const INLINE_KIND_WEATHER: u8 = 0x18;
/// Zone name: `01 05 37 82 <n0> <n1> <n2>`. The length byte counts the bytes
/// after itself, and the 7-bit groups are the zone id itself, not a parameter
/// index. Every use in the zone dialogs of game 30261102_0 has this form
/// (docs/escutcheon-proximity-observations-20261122.json; system-message table
/// entry 318 lists linkshell-concierge zones).
pub(crate) const INLINE_KIND_ZONE: u8 = 0x37;
/// Area name of the zone id that the parameter holds. The Home Point menus
/// use it for their destination rows (docs/event-map-query-observations.md).
pub(crate) const INLINE_KIND_AREA_NAME: u8 = 0x38;
/// Mission name: `01 08 83 81 <g0> <g1> 82 <n0> <n1> <n2>`. The length byte
/// counts the bytes after itself. `81 <g0> <g1>` is an immediate byte, the
/// mission group (`g0 & 0x7F`, bit 7 from `g1 & 1`). `82 <n0> <n1> <n2>` is
/// the message-parameter index that holds the mission id, in 7-bit groups.
/// Every Assault start line ("Commencing <name>!", zone 69 entry 7468 on game
/// 30261102_0) uses group 5, the Assault table. The pinned executable formats
/// kinds 0x81 to 0x8A in one switch and reads 0x83 as a mission title.
pub(crate) const INLINE_KIND_MISSION_NAME: u8 = 0x83;
/// Quest name: the mission-name tag shape with kind 0x81. The immediate is
/// the quest area. East Ronfaure [S] zone 81 entry 7659 names Crystal War
/// quests (area 7) beside missions of groups 7 and 8.
pub(crate) const INLINE_KIND_QUEST_NAME: u8 = 0x81;
/// Chocobo naming word: `01 05 86 82 <n0> <n1> <n2>`. Like the mission-name
/// tag, the length byte counts the bytes after itself. The operand names the
/// message parameter whose value indexes the naming word table
/// ([`crate::menu_text::NAMING_WORD_FILE_ID`]). Message 10699 of zone 230 lists
/// its 30 rows this way.
pub(crate) const INLINE_KIND_NAMING_WORD: u8 = 0x86;
pub(crate) const INLINE_KIND_EVENT_NAME: u8 = 0x87;
/// Event name slot: `01 05 84 82 <n0> <n1> <n2>`. The operand names the message
/// parameter whose value is the slot number
/// (docs/event-text-name-slot-codes-implement-1462-w47-20261222.json).
pub(crate) const INLINE_KIND_SLOT_NAME: u8 = 0x84;
/// The same operand in front of a `[a/b]` bracket. The slot's number picks the
/// alternative.
pub(crate) const INLINE_KIND_SLOT_CHOICE: u8 = 0x85;
/// Bytes of an inline tag before its length byte counts: `01 <len>`.
const INLINE_TAG_HEADER_LEN: usize = 2;
const MISSION_NAME_TAG_LEN: u8 = 8;
const TAG_OPERAND_BYTE: u8 = 0x81;
const TAG_OPERAND_WORD: u8 = 0x82;

/// Names [`StringDat::text`] wraps as `{Name}` (plain, via [`plain_marker`]) or
/// `{Name:param}` (parameterized) for each control code. Render-layer
/// post-processing matches on these, so they are defined here with the decoder
/// that emits them — the single source of truth.
/// `render_markers_match_emitted_output` guards the wrapping.
pub const MARKER_PLAYER_NAME: &str = "PlayerName";
pub const MARKER_SPEAKER_NAME: &str = "SpeakerName";
/// `{LineString}`: the string argument a zone-text packet carries (the 0x02A
/// name field). The render layer substitutes it; with no string it prints
/// nothing.
pub const MARKER_LINE_STRING: &str = "LineString";
/// `{PlayerGender}` directly before a `[male/female]` alternative: the
/// alternative follows the local player's gender.
pub const MARKER_PLAYER_GENDER: &str = "PlayerGender";
pub const MARKER_SELECTION: &str = "Selection";
pub const MARKER_NUM: &str = "Num";
/// A numeric parameter the game prints with at least two digits.
pub const MARKER_PADDED_NUM: &str = "PaddedNum";
/// A numeric parameter the game prints as a grouped gil amount (`7F B4`).
pub const MARKER_GIL: &str = "Gil";
pub const MARKER_CHOICE: &str = "Choice";
pub const MARKER_ITEM: &str = "Item";
pub const MARKER_KEY_ITEM: &str = "KeyItem";
/// A key-item name with its article in front ("a chocobo license").
pub const MARKER_KEY_ITEM_ARTICLED: &str = "KeyItemArticled";
pub const MARKER_KEY_ITEM_PLURAL: &str = "KeyItemPlural";
/// The area name of the zone id in the parameter.
pub const MARKER_AREA_NAME: &str = "AreaName";
/// `{ZoneName:Z}`: the area name of zone `Z`, which the entry itself names.
pub const MARKER_ZONE_NAME: &str = "ZoneName";
/// The noun form of the weather name for the weather id in the parameter.
pub const MARKER_WEATHER: &str = "Weather";
/// `{RoeObjective:N}`: the name of the Records of Eminence objective whose id
/// is in parameter `N`.
pub const MARKER_ROE_OBJECTIVE: &str = "RoeObjective";
/// The title name of the title id in the parameter.
pub const MARKER_TITLE: &str = "Title";
/// `{MissionName:N:G}`: the title of the mission whose id is in parameter
/// `N`, from mission group `G` (see [`crate::journal_metadata`]).
pub const MARKER_MISSION_NAME: &str = "MissionName";
/// `{QuestName:N:A}`: the title of the quest whose id is in parameter `N`,
/// from quest area `A` (see [`crate::journal_metadata`]).
pub const MARKER_QUEST_NAME: &str = "QuestName";
/// `{NamingWord:N}`: the chocobo naming word whose table index is in
/// parameter `N`.
pub const MARKER_NAMING_WORD: &str = "NamingWord";
pub const MARKER_EVENT_NAME: &str = "EventName";
/// `{SlotName:N}`: the name in the event name slot that parameter `N` numbers.
pub const MARKER_SLOT_NAME: &str = "SlotName";
/// `{SlotChoice:N}` directly before a `[a/b]` alternative: the number in the
/// event name slot that parameter `N` numbers picks the alternative.
pub const MARKER_SLOT_CHOICE: &str = "SlotChoice";
/// The adjective form of the weather name for the weather id in the parameter.
pub const MARKER_WEATHER_ADJECTIVE: &str = "WeatherAdjective";
/// The a/an slot in front of an item name. Its parameter is the item's
/// message-parameter index, taken from the item tag that follows the slot.
pub const MARKER_ITEM_ARTICLE: &str = "ItemArticle";
/// The year, month, day, hour, minute and second of the timestamp in the
/// parameter. Month, day and hour print without padding; minute and second
/// print as two digits.
pub const MARKER_DATE_YEAR: &str = "DateYear";
pub const MARKER_DATE_MONTH: &str = "DateMonth";
pub const MARKER_DATE_DAY: &str = "DateDay";
pub const MARKER_DATE_HOUR: &str = "DateHour";
pub const MARKER_DATE_MINUTE: &str = "DateMinute";
pub const MARKER_DATE_SECOND: &str = "DateSecond";
/// The other widths of the same fields: two-digit month, day and hour, and
/// unpadded minute and second.
pub const MARKER_DATE_MONTH_PADDED: &str = "DateMonth2";
pub const MARKER_DATE_DAY_PADDED: &str = "DateDay2";
pub const MARKER_DATE_HOUR_PADDED: &str = "DateHour2";
pub const MARKER_DATE_MINUTE_UNPADDED: &str = "DateMinute1";
pub const MARKER_DATE_SECOND_UNPADDED: &str = "DateSecond1";
/// The timestamp as an Earth date and time string in the player's time zone.
pub const MARKER_EARTH_TIME: &str = "EarthTime";
/// The timestamp as a Vana'diel date and time string.
pub const MARKER_VANA_TIME: &str = "VanaTime";
pub const MARKER_CHOCOBO_NAME: &str = "ChocoboName";
pub const MARKER_SET_COLOR: &str = "SetColor";
/// `{MessageCue:N}` for `0x0E <n>`: a sound cue carried in the text. The
/// render layer strips it. No consumer plays the sound yet.
pub const MARKER_MESSAGE_CUE: &str = "MessageCue";
pub const MARKER_AUTO: &str = "Auto";
/// `7F 80 <n>`: the next substituted name starts with a capital letter. The
/// code opens "Obtained key item: <name>." and the item lines that start with
/// a name; a name in mid-sentence ("a chocobo license") has no such code.
pub const MARKER_CAPITALIZE: &str = "Capitalize";
/// `7F 80 02`: the next substituted text is all upper case.
pub const MARKER_CASE_UPPER: &str = "CaseUpper";
/// `7F 80 03`: the next substituted text is all lower case.
pub const MARKER_CASE_LOWER: &str = "CaseLower";
/// `7F 80 04`: the next substituted text alternates case, starting upper.
pub const MARKER_CASE_ALTERNATING: &str = "CaseAlternating";
/// `7F 95 <n>`: event parameter `n` as `$` plus hexadecimal.
pub const MARKER_HEX_E: &str = "HexE";
/// `7F 96 <n>`: event parameter `n` as `%` plus binary.
pub const MARKER_BINARY_E: &str = "BinaryE";
/// `7F 97 <n>`: battle parameter `n` as `$` plus hexadecimal.
pub const MARKER_HEX_B: &str = "HexB";
/// `{ItemNumber:C}` directly before `{Item:N}`: a counted item kind (0x29,
/// 0x2A) whose count is parameter `C`. A count other than one selects the
/// plural log name ("You obtain 12 pickaxes!").
pub const MARKER_ITEM_NUMBER: &str = "ItemNumber";
/// `{ItemPlural}` directly before `{Item:N}`: a plural item kind (0x25, 0x28)
/// that always prints the plural log name.
pub const MARKER_ITEM_PLURAL: &str = "ItemPlural";

/// `{Auto` — prefix the render layer strips (an `{Auto:N}` formatting terminator,
/// or bare `{Auto}`); derived from [`MARKER_AUTO`].
pub const AUTO_MARKER_PREFIX: &str = "{Auto";
/// `{SetColor` — prefix the render layer strips (a text-color code, not visible
/// text); derived from [`MARKER_SET_COLOR`].
pub const SET_COLOR_MARKER_PREFIX: &str = "{SetColor";
/// `{MessageCue:` — prefix the render layer strips (a sound cue, not visible
/// text); derived from [`MARKER_MESSAGE_CUE`].
pub const MESSAGE_CUE_MARKER_PREFIX: &str = "{MessageCue:";
/// `{Choice:` — prefix the render layer resolves (`{Choice:N}[a/b]`); derived from
/// [`MARKER_CHOICE`].
pub const CHOICE_MARKER_PREFIX: &str = "{Choice:";
/// `{Plural:N}` directly before a `[singular/plural]` alternative: the
/// alternative follows the number in parameter `N`.
pub const MARKER_PLURAL: &str = "Plural";
/// `{Plural:` — prefix the render layer resolves (`{Plural:N}[a/b]`); derived
/// from [`MARKER_PLURAL`].
pub const PLURAL_MARKER_PREFIX: &str = "{Plural:";

// The event-message box's continue-prompt codes (research/cexi-docs/dialog/
// format.md): the box renders the entry's text and then waits at the prompt
// code that ends the displayed text — manual codes show the ▼ prompt and wait
// for a key press, auto codes self-advance after their seconds parameter.
const PROMPT_MANUAL: [u8; 4] = [0x31, 0x32, 0x33, 0x37];
const PROMPT_AUTO: [u8; 3] = [0x34, 0x35, 0x36];
/// `7F 38 NN MM` — timed prompt whose two parameter bytes give raw sixtieths
/// of a second, `NN + 256 * MM`.
const PROMPT_VARIANT: u8 = 0x38;

/// How the event-message box advances past an entry's text — the
/// continue-prompt code that ends the displayed text
/// (research/cexi-docs/dialog/format.md, "the continue-prompt codes").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogPrompt {
    /// `7F 31` / `7F 32` / `7F 33` / `7F 37` — show the ▼ prompt, wait for a
    /// key press. Retail's standard prompt.
    Manual,
    /// `7F 34 NN` / `7F 35 NN` / `7F 36 NN` — self-advances after `NN`
    /// seconds, no key press needed (the cutscene narration's timed
    /// progression).
    Auto { seconds: u8 },
    /// No continue-prompt code anywhere in the entry: the text prints and the
    /// script runs on without input. Observed on the pinned reference, where
    /// such a line appears together with the menu that follows it
    /// (docs/event-homepoint-live-observations.json).
    Unprompted,
}

impl DialogPrompt {
    /// Seconds the frame holds before it advances on its own: the authored
    /// count for an auto prompt, zero for an unprompted entry, `None` for a
    /// manual prompt.
    pub fn auto_seconds(self) -> Option<u8> {
        match self {
            Self::Auto { seconds } => Some(seconds),
            Self::Unprompted => Some(0),
            Self::Manual => None,
        }
    }
}

/// How one prompt segment of an event message ends. A tick is 1/60 s
/// (docs/event-prompt-codes-research-20261202.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SegmentWait {
    /// `7F 31`, `7F 33`, `7F 37`: waits for a confirm; no timer.
    Confirm,
    /// `7F 32`, `7F 34 NN`, `7F 36 NN`, `7F 38 NN MM`: only the timer ends it.
    /// A confirm does not skip it.
    Ticks(u32),
    /// `7F 35 NN`, or no prompt code (zero ticks): the timer or a confirm ends it.
    TicksOrConfirm(u32),
}

impl SegmentWait {
    /// Whether a confirm ends this segment.
    pub fn accepts_confirm(self) -> bool {
        !matches!(self, Self::Ticks(_))
    }

    /// The timer length in ticks, `None` when only a confirm ends the segment.
    pub fn ticks(self) -> Option<u32> {
        match self {
            Self::Confirm => None,
            Self::Ticks(t) | Self::TicksOrConfirm(t) => Some(t),
        }
    }

    /// The coarse [`DialogPrompt`] a frame shows while this segment waits.
    pub fn prompt(self) -> DialogPrompt {
        match self {
            Self::Confirm => DialogPrompt::Manual,
            Self::TicksOrConfirm(0) => DialogPrompt::Unprompted,
            Self::Ticks(t) | Self::TicksOrConfirm(t) => DialogPrompt::Auto {
                seconds: t.div_ceil(60).min(u32::from(u8::MAX)) as u8,
            },
        }
    }
}

/// One piece of an event message: the text up to a `7F` prompt code and the
/// wait that code sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptSegment {
    /// Decoded text of the piece; the prompt code itself is not in it.
    pub text: String,
    pub wait: SegmentWait,
    /// The window clears its rows when this segment ends (`7F 32`, `7F 33`).
    pub clear_after: bool,
}

/// The `{Name}` text the decoder emits for a plain control code — the single
/// place the plain-marker wrapping is spelled, shared by the decoder and the
/// render layer that substitutes `{PlayerName}` / `{SpeakerName}`.
/// Where an entry places its text: the operands of its `0x02` (X) and `0x03`
/// (Y) codes, in pixels of the reference's 720-line frame. The nation
/// opening narrations carry them, for example San d'Oria (80, 340) and
/// Windurst (86, 80), (100, 340) and (135, 180).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextPlacement {
    pub x: u16,
    pub y: u16,
}

pub fn plain_marker(name: &str) -> String {
    format!("{{{name}}}")
}

/// A number as the reference prints `7F 95` and `7F 97`: `$` plus lower-case
/// hexadecimal of the 32-bit parameter, with no padding (`$%x`).
pub fn format_hex(value: i64) -> String {
    format!("${:x}", value as u32)
}

/// A number as the reference prints `7F 96`: `%` plus binary of the 32-bit
/// parameter, with no padding (`%` then the bits, `0` for zero).
pub fn format_binary(value: i64) -> String {
    format!("%{:b}", value as u32)
}

/// Apply a `7F 80 <mode>` case mode to the next substituted string. Mode 1
/// upper-cases the first character only, 2 upper-cases all, 3 lower-cases all,
/// and 4 alternates starting upper. Any other mode copies the text unchanged.
pub fn apply_case_mode(mode: u8, text: &str) -> String {
    match mode {
        1 => {
            let mut chars = text.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().chain(chars).collect(),
                None => String::new(),
            }
        }
        2 => text.chars().flat_map(char::to_uppercase).collect(),
        3 => text.chars().flat_map(char::to_lowercase).collect(),
        4 => text
            .chars()
            .enumerate()
            .flat_map(|(i, c)| {
                if i % 2 == 0 {
                    c.to_uppercase().collect::<Vec<_>>()
                } else {
                    c.to_lowercase().collect::<Vec<_>>()
                }
            })
            .collect(),
        _ => text.to_string(),
    }
}

/// Split a trailing case marker from `text`, returning the text before it and
/// the mode it selects. Mode 0 means no marker was present.
pub fn split_case_marker(text: &str) -> (&str, u8) {
    for (marker, mode) in [
        (MARKER_CAPITALIZE, 1),
        (MARKER_CASE_UPPER, 2),
        (MARKER_CASE_LOWER, 3),
        (MARKER_CASE_ALTERNATING, 4),
    ] {
        let open = plain_marker(marker);
        if let Some(before) = text.strip_suffix(open.as_str()) {
            return (before, mode);
        }
    }
    (text, 0)
}

/// Remove every case marker from `text`.
pub fn strip_case_markers(text: &str) -> String {
    let mut out = text.to_string();
    for marker in [
        MARKER_CAPITALIZE,
        MARKER_CASE_UPPER,
        MARKER_CASE_LOWER,
        MARKER_CASE_ALTERNATING,
    ] {
        out = out.replace(&plain_marker(marker), "");
    }
    out
}

/// Markers whose parameter is a timestamp the client prints as a date or time.
const TIMESTAMP_MARKERS: [&str; 13] = [
    MARKER_DATE_YEAR,
    MARKER_DATE_MONTH,
    MARKER_DATE_DAY,
    MARKER_DATE_HOUR,
    MARKER_DATE_MINUTE,
    MARKER_DATE_SECOND,
    MARKER_DATE_MONTH_PADDED,
    MARKER_DATE_DAY_PADDED,
    MARKER_DATE_HOUR_PADDED,
    MARKER_DATE_MINUTE_UNPADDED,
    MARKER_DATE_SECOND_UNPADDED,
    MARKER_EARTH_TIME,
    MARKER_VANA_TIME,
];

/// The markers whose `:param` indexes the message-parameter bank a TALKNUM
/// packet carries in `num[]`. [`MARKER_CHOCOBO_NAME`] is excluded because its
/// parameter selects a *name* the packet carries as a string, and
/// [`MARKER_AUTO`] / [`MARKER_SET_COLOR`] because their byte is a formatting
/// kind, not a parameter index.
const NUM_PARAM_MARKERS: [&str; 33] = [
    MARKER_SLOT_NAME,
    MARKER_SLOT_CHOICE,
    MARKER_HEX_E,
    MARKER_ROE_OBJECTIVE,
    MARKER_BINARY_E,
    MARKER_HEX_B,
    MARKER_EVENT_NAME,
    MARKER_NAMING_WORD,
    MARKER_MISSION_NAME,
    MARKER_QUEST_NAME,
    MARKER_DATE_YEAR,
    MARKER_DATE_MONTH,
    MARKER_DATE_DAY,
    MARKER_DATE_HOUR,
    MARKER_DATE_MINUTE,
    MARKER_DATE_SECOND,
    MARKER_DATE_MONTH_PADDED,
    MARKER_DATE_DAY_PADDED,
    MARKER_DATE_HOUR_PADDED,
    MARKER_DATE_MINUTE_UNPADDED,
    MARKER_DATE_SECOND_UNPADDED,
    MARKER_EARTH_TIME,
    MARKER_VANA_TIME,
    MARKER_NUM,
    MARKER_PADDED_NUM,
    MARKER_GIL,
    MARKER_CHOICE,
    MARKER_ITEM,
    MARKER_KEY_ITEM,
    MARKER_KEY_ITEM_ARTICLED,
    MARKER_KEY_ITEM_PLURAL,
    MARKER_WEATHER,
    MARKER_WEATHER_ADJECTIVE,
];

/// Highest message-parameter index [`StringDat::param_slots`] reports; the
/// widest TALKNUM body carries `num1[4]` + `num2[8]`
/// (`ffxi_proto::decode::TalkNumWork2`).
pub const MAX_PARAM_SLOT: u32 = 31;

// Emote chat-text control sequences, observed in the emote DialogTable
// (ROM/27/70.DAT, byte-identical on horizonxi-2023 and retail-2026-09; see
// [`EmoteTextDat`]). Each line wraps its slots in CC_AUTO (0x7f) sequences the generic
// decoder (POLUtils Things/DialogTableEntry.cs, the 0x7f branch) only knows as `{Auto:N}`:
//   7f fc <caster-name slot> 7f fb   — leading caster block
//   7f 88 01 "[the /]" <target-name slot> — article alternative + target
//   7f 90 "[his/her]"                — caster-gender alternative
//   7f 31 00                          — line terminator
// A name slot is the 3-byte sequence 01 01 <id>.
// `emote_control_sequences_compose_observed_layout` guards this grammar.
pub const AUTO_EMOTE_CASTER_OPEN: u8 = 0xFC;
pub const AUTO_EMOTE_CASTER_CLOSE: u8 = 0xFB;
pub const AUTO_EMOTE_TARGET_ARTICLE: u8 = 0x88;
pub const AUTO_EMOTE_GENDER: u8 = 0x90;
pub const AUTO_EMOTE_END: u8 = 0x31;
const EMOTE_NAME_SLOT_PREFIX: [u8; 2] = [0x01, 0x01];
const EMOTE_NAME_SLOT_CASTER: u8 = 0x10;
const EMOTE_NAME_SLOT_TARGET: u8 = 0x11;
pub(crate) const ALT_OPEN: u8 = b'[';
/// Control byte standing for the caster's compass direction.
const EMOTE_DIRECTION_SLOT: u8 = 0x1d;
const ALT_SPLIT: u8 = b'/';
const ALT_CLOSE: u8 = b']';

/// Names substituted into an emote line's control-code slots.
#[derive(Debug, Clone, Copy)]
pub struct EmoteLineContext<'a> {
    pub caster: &'a str,
    pub target: Option<&'a str>,
    /// Keep the leading article of the target's `[the /]` alternative (NPC/mob
    /// targets read "…points at the Wild Rabbit."; PCs drop it).
    pub target_article: bool,
    /// Compass word for the caster's facing, substituted for the direction
    /// placeholder (0x1d) of an untargeted /point.
    pub direction: Option<&'a str>,
    /// Takes the second branch of the caster's `[his/her]` alternative.
    pub caster_female: bool,
}

/// Which `[a/b]` alternative the pending 0x7f code selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EmoteAlt {
    None,
    Article,
    Gender,
}

/// Render one raw emote DialogTable entry to a finished chat line,
/// substituting caster/target names and resolving `[a/b]` alternatives.
pub fn compose_emote_line(entry: &[u8], ctx: &EmoteLineContext) -> String {
    let mut out = String::with_capacity(entry.len());
    let mut alt = EmoteAlt::None;
    let mut i = 0;
    while i < entry.len() {
        let b = entry[i];
        if b == CC_AUTO {
            match entry.get(i + 1) {
                Some(&AUTO_EMOTE_END) => break,
                Some(&AUTO_EMOTE_TARGET_ARTICLE) => {
                    alt = EmoteAlt::Article;
                    // consumes one param byte after the code
                    i += 3;
                    continue;
                }
                Some(&AUTO_EMOTE_GENDER) => {
                    alt = EmoteAlt::Gender;
                    i += 2;
                    continue;
                }
                Some(&AUTO_EMOTE_CASTER_OPEN) | Some(&AUTO_EMOTE_CASTER_CLOSE) => {
                    i += 2;
                    continue;
                }
                _ => {
                    i += 2;
                    continue;
                }
            }
        }
        if entry[i..].starts_with(&EMOTE_NAME_SLOT_PREFIX) {
            match entry.get(2 + i) {
                Some(&EMOTE_NAME_SLOT_CASTER) => {
                    out.push_str(ctx.caster);
                    i += 3;
                    continue;
                }
                Some(&EMOTE_NAME_SLOT_TARGET) => {
                    if let Some(t) = ctx.target {
                        out.push_str(t);
                    }
                    i += 3;
                    continue;
                }
                _ => {}
            }
        }
        if b == EMOTE_DIRECTION_SLOT {
            if let Some(d) = ctx.direction {
                out.push_str(d);
            }
            i += 1;
            continue;
        }
        if b == ALT_OPEN && alt != EmoteAlt::None {
            if let Some((first, second, after)) = split_alternative(&entry[i..]) {
                let keep_first = match alt {
                    EmoteAlt::Article => ctx.target_article,
                    _ => !ctx.caster_female,
                };
                out.push_str(if keep_first { first } else { second });
                alt = EmoteAlt::None;
                i += after;
                continue;
            }
        }
        if PRINTABLE.contains(&b) {
            out.push(b as char);
        }
        i += 1;
    }
    // Untargeted /point carries an unresolved direction placeholder (0x1d)
    // between "points" and "." — dropping it leaves a stray space.
    if let Some(s) = out.strip_suffix(" .") {
        out.truncate(s.len());
        out.push('.');
    }
    out
}

/// The `index`-th `/`-separated branch of a leading `[a/b]` run and the
/// byte length of the whole bracketed block. An index past the last branch
/// yields an empty branch, as the reference prints nothing there.
pub(crate) fn select_alternative(bytes: &[u8], index: usize) -> Option<(&str, usize)> {
    let close = bytes.iter().position(|&b| b == ALT_CLOSE)?;
    let branch = bytes[1..close]
        .split(|&b| b == ALT_SPLIT)
        .nth(index)
        .unwrap_or(&[]);
    let text = std::str::from_utf8(branch).ok()?;
    Some((text, close + 1))
}

/// Split a leading `[a/b]` run into its branches; returns the byte length of
/// the whole bracketed block as the third element.
pub(crate) fn split_alternative(bytes: &[u8]) -> Option<(&str, &str, usize)> {
    let close = bytes.iter().position(|&b| b == ALT_CLOSE)?;
    let split = bytes[..close].iter().position(|&b| b == ALT_SPLIT)?;
    let first = std::str::from_utf8(&bytes[1..split]).ok()?;
    let second = std::str::from_utf8(&bytes[split + 1..close]).ok()?;
    Some((first, second, close + 1))
}

/// Entry index for a MesNum: lines come in (targeted, untargeted) pairs —
/// entry = 2*MesNum + 0 for targeted, +1 for untargeted (verified on
/// horizonxi-2023 and retail-2026-09: 0/1 point, 2/3 bow, 4/5 salute, …).
pub fn emote_line_index(mes_num: u16, targeted: bool) -> usize {
    mes_num as usize * 2 + usize::from(!targeted)
}

/// MesNum 0..=96 (LSB Emote::Point..=Emote::Aim) each carry a
/// (targeted, untargeted) line pair, so a plausible emote table holds at least
/// 2*97 entries (ROM/27/70.DAT has 198 on horizonxi-2023 and retail-2026-09).
pub const EMOTE_TABLE_MIN_ENTRIES: usize = 2 * 97;

/// The canned-emote chat-text DialogTable of the NA install (empirical — found
/// by scan, not by a documented file id; another region may hold a different
/// table at this id, hence the parse-shape validation on open).
pub struct EmoteTextDat {
    dat: StringDat,
}

/// The emote table's file id; `ROM/27/70.DAT` on the horizonxi-2023 and
/// retail-2026-09 [`crate::client_profile::KNOWN_CLIENTS`] rows.
pub const EMOTE_TEXT_FILE_ID: u32 = 7025;

impl EmoteTextDat {
    pub fn open(root: &crate::DatRoot) -> Option<Self> {
        let path = root.resolve(EMOTE_TEXT_FILE_ID).ok()?.path_under(root);
        let bytes = std::fs::read(path).ok()?;
        let dat = StringDat::parse(&bytes).ok()?;
        (dat.len() >= EMOTE_TABLE_MIN_ENTRIES).then_some(Self { dat })
    }

    /// The composed chat line for a MesNum, or `None` when the table has no
    /// such entry.
    pub fn line(&self, mes_num: u16, targeted: bool, ctx: &EmoteLineContext) -> Option<String> {
        let raw = self.dat.raw(emote_line_index(mes_num, targeted))?;
        Some(compose_emote_line(raw, ctx))
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StringDatError {
    #[error("not a DialogTable: file too short ({0} bytes)")]
    TooShort(usize),
    #[error("not a DialogTable: header word 0x{got:08x} != expected 0x{want:08x}")]
    BadMagic { got: u32, want: u32 },
    #[error("corrupt DialogTable: first-text offset {0} invalid")]
    BadOffsetTable(u32),
    #[error("corrupt DialogTable: entry {index} offset {offset} out of range")]
    BadEntry { index: usize, offset: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StringDat {
    /// XOR-decoded raw bytes per entry, indexed by string id (offset-table order).
    entries: Vec<Vec<u8>>,
}

impl StringDat {
    pub fn parse(buf: &[u8]) -> Result<Self, StringDatError> {
        if buf.len() < 8 {
            return Err(StringDatError::TooShort(buf.len()));
        }
        let want_magic = MAGIC_BASE.wrapping_add(buf.len() as u32 - 4);
        let magic = rd_u32(buf, 0);
        if magic != want_magic {
            return Err(StringDatError::BadMagic {
                got: magic,
                want: want_magic,
            });
        }

        // Offsets are relative to byte 4; offsets[0] doubles as the table size.
        let first = rd_u32(buf, 4) ^ OFFSET_XOR;
        let data_len = buf.len() as u32 - 4;
        if first < 4 || !first.is_multiple_of(4) || first > data_len {
            return Err(StringDatError::BadOffsetTable(first));
        }
        let count = (first / 4) as usize;

        let mut offsets = Vec::with_capacity(count);
        offsets.push(first);
        for i in 1..count {
            offsets.push(rd_u32(buf, 4 + i * 4) ^ OFFSET_XOR);
        }

        // Each entry runs to the next offset in ascending order (entries are laid
        // out contiguously), bounded by data_len.
        let mut sorted = offsets.clone();
        sorted.push(data_len);
        sorted.sort_unstable();

        let mut entries = Vec::with_capacity(count);
        for (index, &start) in offsets.iter().enumerate() {
            if start < first || start > data_len {
                return Err(StringDatError::BadEntry {
                    index,
                    offset: start,
                });
            }
            let end = *sorted
                .iter()
                .find(|&&b| b > start)
                .unwrap_or(&data_len)
                .min(&data_len);
            let lo = 4 + start as usize;
            let hi = 4 + end as usize;
            let mut bytes = buf[lo..hi.max(lo)].to_vec();
            for b in &mut bytes {
                *b ^= TEXT_XOR;
            }
            entries.push(bytes);
        }
        Ok(Self { entries })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// XOR-decoded raw bytes of entry `index` (no text interpretation).
    pub fn raw(&self, index: usize) -> Option<&[u8]> {
        self.entries.get(index).map(Vec::as_slice)
    }

    /// Index of the first entry whose decoded text starts with `prefix`.
    pub fn first_entry_starting_with(&self, prefix: &str) -> Option<usize> {
        (0..self.len()).find(|&i| self.text(i).is_some_and(|t| t.starts_with(prefix)))
    }

    /// Decode entry `index` to display text: ASCII passthrough, control-code
    /// placeholders as `{…}` markers, newlines from 0x07.
    pub fn text(&self, index: usize) -> Option<String> {
        self.entries.get(index).map(|b| decode_dialog_text(b))
    }

    /// The chat-log message type entry `index` selects for its line, when it
    /// carries one.
    pub fn log_mode(&self, index: usize) -> Option<u8> {
        decode_dialog_entry(self.entries.get(index)?).log_mode
    }

    /// The text placement entry `index` sets, when it carries a `0x03` code.
    /// An X with no `0x02` before it is 0.
    pub fn placement(&self, index: usize) -> Option<TextPlacement> {
        decode_dialog_entry(self.entries.get(index)?).placement
    }

    /// Which message parameters entry `index` substitutes, as a bitmask over
    /// `num[]` slots (bit N = `{Num:N}` / `{Item:N}` / `{KeyItem:N}` /
    /// `{Choice:N}`). Slots past [`MAX_PARAM_SLOT`] are dropped.
    ///
    /// This is the entry's *shape*: it identifies which line a TALKNUM message
    /// is addressing independently of the dialog index, which the server and an
    /// installed DAT of another client era number differently.
    pub fn param_slots(&self, index: usize) -> Option<u32> {
        Some(param_slots_of(&self.text(index)?))
    }

    /// The `num[]` slots entry `index` reads as a timestamp: its date and
    /// time codes. `None` when the index is out of range.
    pub fn timestamp_slots(&self, index: usize) -> Option<u32> {
        Some(marker_slots(&self.text(index)?, &TIMESTAMP_MARKERS))
    }

    /// Whether entry `index` carries a `7F` code the decoder leaves as an
    /// `{Auto:N}` marker and that is not a prompt. Such a code can read a
    /// message parameter this decoder does not model (`7F B4` prints the
    /// basic-message gil amount), so [`Self::param_slots`] undercounts the
    /// entry's reads and cannot rule it out as the line a message addresses.
    pub fn has_unmodelled_code(&self, index: usize) -> bool {
        let Some(text) = self.text(index) else {
            return false;
        };
        text.split(AUTO_MARKER_PREFIX).skip(1).any(|tail| {
            let kind = tail
                .strip_prefix(':')
                .and_then(|t| t.split('}').next())
                .and_then(|k| k.parse::<u8>().ok());
            kind.is_some_and(|k| {
                !PROMPT_MANUAL.contains(&k) && !PROMPT_AUTO.contains(&k) && k != PROMPT_VARIANT
            })
        })
    }

    /// Decode entry `index` as a selection menu: text before the `CC_SELECTION`
    /// marker is the prompt, text after it the options, one per `CC_NEWLINE`.
    /// `None` if the entry has no Selection marker — i.e. plain speech, not a menu.
    ///
    /// The entry is decoded before it is split, so a control-code parameter
    /// equal to `CC_NEWLINE` or `CC_SELECTION` (the 7 of `{Num:7}`, the 11 of
    /// `{Num:11}`) stays inside its marker. Every row is returned, blank ones included: a row's position is
    /// the option id that the hide mask, the default index and the reply use.
    pub fn menu(&self, index: usize) -> Option<(String, Vec<String>)> {
        let bytes = self.entries.get(index)?;
        let text = decode_dialog_text(bytes);
        let (prompt, options) = text.split_once(&format!("{{{MARKER_SELECTION}}}"))?;
        let prompt = prompt.trim().to_string();
        let options = options.split('\n').map(|s| s.trim().to_string()).collect();
        Some((prompt, options))
    }

    /// The entry's first continue-prompt: how the event-message box waits
    /// after it shows the first segment (see [`Self::prompt_segments`]). An
    /// entry with no prompt code at all is [`DialogPrompt::Unprompted`].
    pub fn prompt(&self, index: usize) -> Option<DialogPrompt> {
        let segments = self.prompt_segments(index)?;
        Some(
            segments
                .first()
                .map_or(DialogPrompt::Unprompted, |segment| segment.wait.prompt()),
        )
    }

    /// Cut entry `index` at every `7F` prompt code into the segments the
    /// reference's splitter yields (docs/event-prompt-codes-research-20261202.md).
    /// Text after the last code is a segment that waits no time. A trailing
    /// segment with no visible text ends the message, so a bare `7F 31` after
    /// a timed code adds nothing. The walk stops at the first NUL that is not
    /// a code operand.
    pub fn prompt_segments(&self, index: usize) -> Option<Vec<PromptSegment>> {
        let bytes = self.entries.get(index)?;
        let mut segments: Vec<PromptSegment> = Vec::new();
        let mut start = 0;
        let mut i = 0;
        let mut end = bytes.len();
        while i < bytes.len() {
            match bytes[i] {
                0x00 => {
                    end = i;
                    break;
                }
                CC_SET_X | CC_SET_Y => i += 3,
                CC_MESSAGE_CUE => i += 2,
                CC_NUM | CC_CHOICE | CC_ITEM | CC_KEY_ITEM | CC_CHOCOBO_NAME | CC_SET_COLOR => {
                    i += 2;
                }
                CC_AUTO => {
                    let Some(&kind) = bytes.get(i + 1) else {
                        i += 1;
                        continue;
                    };
                    let operand = |n: usize| bytes.get(i + 2 + n).copied();
                    let (len, wait, clear_after) = match kind {
                        0x31 | 0x37 => (2, SegmentWait::Confirm, false),
                        0x32 => (2, SegmentWait::Ticks(0), true),
                        0x33 => {
                            let len = if operand(0) == Some(0x07) { 3 } else { 2 };
                            (len, SegmentWait::Confirm, true)
                        }
                        0x34..=0x36 => {
                            let Some(seconds) = operand(0) else {
                                i += 2;
                                continue;
                            };
                            let ticks = u32::from(seconds) * 60;
                            let wait = if kind == 0x35 {
                                SegmentWait::TicksOrConfirm(ticks)
                            } else {
                                SegmentWait::Ticks(ticks)
                            };
                            (3, wait, false)
                        }
                        PROMPT_VARIANT => {
                            let (Some(lo), Some(hi)) = (operand(0), operand(1)) else {
                                i += 2;
                                continue;
                            };
                            let ticks = u32::from(lo) + 256 * u32::from(hi);
                            (4, SegmentWait::Ticks(ticks), false)
                        }
                        _ if auto_code_has_operand(kind) => {
                            i += 3;
                            continue;
                        }
                        _ => {
                            i += 2; // other 7F codes (emote slots, gender choice)
                            continue;
                        }
                    };
                    segments.push(PromptSegment {
                        text: decode_dialog_text(&bytes[start..i]),
                        wait,
                        clear_after,
                    });
                    i += len;
                    start = i;
                }
                CC_INLINE_TAG if mission_name_tag(bytes, i).is_some() => {
                    i += mission_name_tag(bytes, i).map_or(1, |tag| tag.len);
                }
                CC_INLINE_TAG => {
                    i += parse_inline_tag(bytes, i).map_or(1, |tag| tag.len);
                }
                b if PRINTABLE.contains(&b) => i += 1,
                b if is_sjis_lead(b) => i += 2,
                _ => i += 1,
            }
        }
        let tail = decode_dialog_text(&bytes[start.min(end)..end]);
        if segments.is_empty() || !tail.trim().is_empty() {
            segments.push(PromptSegment {
                text: tail,
                wait: SegmentWait::TicksOrConfirm(0),
                clear_after: false,
            });
        }
        while segments.len() > 1 && segments.last().is_some_and(|s| s.text.trim().is_empty()) {
            segments.pop();
        }
        Some(segments)
    }
}

/// True for a `0x7F` code that carries one operand byte, as the decoder reads it.
fn auto_code_has_operand(kind: u8) -> bool {
    matches!(
        kind,
        AUTO_CAPITALIZE | AUTO_PADDED_NUM | AUTO_PLURAL | AUTO_GIL
    ) || AUTO_DATE_FIELDS.iter().any(|(k, _)| *k == kind)
}

/// The `num[]` slots `text` substitutes. Reads the rendered markers, so the mask
/// reflects exactly what the line prints.
fn param_slots_of(text: &str) -> u32 {
    marker_slots(text, &NUM_PARAM_MARKERS)
}

fn marker_slots(text: &str, markers: &[&str]) -> u32 {
    let mut mask = 0u32;
    for tail in text.split('{').skip(1) {
        let Some(body) = tail.split('}').next() else {
            continue;
        };
        let Some((name, param)) = body.split_once(':') else {
            continue;
        };
        if !markers.contains(&name) {
            continue;
        }
        // A marker can carry a second field after its parameter index.
        let param = param.split(':').next().unwrap_or(param);
        if let Ok(slot) = param.parse::<u32>() {
            if slot <= MAX_PARAM_SLOT {
                mask |= 1 << slot;
            }
        }
    }
    mask
}

fn rd_u32(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}

pub(crate) use ffxi_proto::text::{is_sjis_lead, sjis_pair};
pub use ffxi_proto::text::{ELEMENT_ICON_BASE, ELEMENT_ICON_COUNT};

/// Decode an XOR-decoded dialog entry. Control codes per POLUtils
/// `Things/DialogTableEntry.cs`; the parameterized ones consume a following byte.
fn decode_dialog_text(bytes: &[u8]) -> String {
    decode_dialog_entry(bytes).text
}

/// One decoded entry: its display text and the codes that print nothing.
struct DecodedEntry {
    text: String,
    /// The mode of the entry's first `0x1F` code.
    log_mode: Option<u8>,
    placement: Option<TextPlacement>,
}

fn decode_dialog_entry(bytes: &[u8]) -> DecodedEntry {
    let mut out = String::with_capacity(bytes.len());
    let mut log_mode = None;
    let mut x = 0;
    let mut placement = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            CC_SET_X | CC_SET_Y => {
                let operand = u16::from_le_bytes([
                    bytes.get(i + 1).copied().unwrap_or(0),
                    bytes.get(i + 2).copied().unwrap_or(0),
                ]);
                if b == CC_SET_X {
                    x = operand;
                } else {
                    placement = Some(TextPlacement { x, y: operand });
                }
                i += 2;
            }
            CC_NEWLINE => out.push('\n'),
            CC_PLAYER_NAME => push_plain(&mut out, MARKER_PLAYER_NAME),
            CC_SPEAKER_NAME => push_plain(&mut out, MARKER_SPEAKER_NAME),
            CC_SELECTION => push_plain(&mut out, MARKER_SELECTION),
            CC_NUM => push_param(&mut out, bytes, &mut i, MARKER_NUM),
            CC_CHOICE => push_param(&mut out, bytes, &mut i, MARKER_CHOICE),
            CC_MESSAGE_CUE => push_param(&mut out, bytes, &mut i, MARKER_MESSAGE_CUE),
            CC_ITEM => push_param(&mut out, bytes, &mut i, MARKER_ITEM),
            CC_KEY_ITEM => push_param(&mut out, bytes, &mut i, MARKER_KEY_ITEM),
            CC_CHOCOBO_NAME => push_param(&mut out, bytes, &mut i, MARKER_CHOCOBO_NAME),
            CC_SET_COLOR => push_param(&mut out, bytes, &mut i, MARKER_SET_COLOR),
            CC_LOG_MODE => {
                i += 1;
                log_mode = log_mode.or(bytes.get(i).copied());
            }
            CC_AUTO => match bytes.get(i + 1) {
                Some(&AUTO_CAPITALIZE) if i + 2 < bytes.len() => {
                    match bytes[i + 2] {
                        1 => push_plain(&mut out, MARKER_CAPITALIZE),
                        2 => push_plain(&mut out, MARKER_CASE_UPPER),
                        3 => push_plain(&mut out, MARKER_CASE_LOWER),
                        4 => push_plain(&mut out, MARKER_CASE_ALTERNATING),
                        _ => {}
                    }
                    i += 2;
                }
                Some(&AUTO_HEX_E) if i + 2 < bytes.len() => {
                    out.push_str(&format!("{{{MARKER_HEX_E}:{}}}", bytes[i + 2]));
                    i += 2;
                }
                Some(&AUTO_BINARY_E) if i + 2 < bytes.len() => {
                    out.push_str(&format!("{{{MARKER_BINARY_E}:{}}}", bytes[i + 2]));
                    i += 2;
                }
                Some(&AUTO_HEX_B) if i + 2 < bytes.len() => {
                    out.push_str(&format!("{{{MARKER_HEX_B}:{}}}", bytes[i + 2]));
                    i += 2;
                }
                Some(&AUTO_PADDED_NUM) if i + 2 < bytes.len() => {
                    out.push_str(&format!("{{{MARKER_PADDED_NUM}:{}}}", bytes[i + 2]));
                    i += 2;
                }
                Some(&AUTO_PLURAL) if i + 2 < bytes.len() => {
                    out.push_str(&format!("{{{MARKER_PLURAL}:{}}}", bytes[i + 2]));
                    i += 2;
                }
                Some(&AUTO_GIL) if i + 2 < bytes.len() => {
                    out.push_str(&format!("{{{MARKER_GIL}:{}}}", bytes[i + 2]));
                    i += 2;
                }
                Some(&AUTO_LINE_STRING) => {
                    push_plain(&mut out, MARKER_LINE_STRING);
                    i += 1;
                }
                Some(&kind)
                    if i + 2 < bytes.len() && AUTO_DATE_FIELDS.iter().any(|(k, _)| *k == kind) =>
                {
                    let marker = AUTO_DATE_FIELDS
                        .iter()
                        .find(|(k, _)| *k == kind)
                        .map(|f| f.1);
                    out.push_str(&format!(
                        "{{{}:{}}}",
                        marker.unwrap_or_default(),
                        bytes[i + 2] & 0x7f
                    ));
                    i += 2;
                }
                Some(&AUTO_GENDER_CHOICE) => {
                    push_plain(&mut out, MARKER_PLAYER_GENDER);
                    i += 1;
                }
                Some(&kind) => {
                    out.push_str(&format!("{{{MARKER_AUTO}:{kind}}}"));
                    i += 1;
                    if i + 1 < bytes.len() {
                        i += 1;
                    }
                }
                None => push_plain(&mut out, MARKER_AUTO),
            },
            CC_INLINE_TAG if item_article_param(bytes, i).is_some() => {
                let param = item_article_param(bytes, i).unwrap_or(0);
                out.push_str(&format!("{{{MARKER_ITEM_ARTICLE}:{param}}}"));
                i += ARTICLE_SLOT.len() - 1;
            }
            CC_INLINE_TAG if mission_name_tag(bytes, i).is_some() => {
                if let Some(tag) = mission_name_tag(bytes, i) {
                    out.push_str(&format!("{{{}:{}:{}}}", tag.marker, tag.param, tag.group));
                    i += tag.len - 1;
                }
            }
            CC_INLINE_TAG if zone_name_tag(bytes, i).is_some() => {
                if let Some((zone, len)) = zone_name_tag(bytes, i) {
                    out.push_str(&format!("{{{MARKER_ZONE_NAME}:{zone}}}"));
                    i += len - 1;
                }
            }
            // A malformed tag drops only the 0x01, like other control bytes.
            CC_INLINE_TAG => {
                if let Some(tag) = parse_inline_tag(bytes, i) {
                    if let Some(marker) = tag.marker {
                        push_item_number(&mut out, &tag);
                        out.push_str(&format!("{{{marker}:{}}}", tag.param));
                    }
                    i += tag.len - 1;
                }
            }
            _ if PRINTABLE.contains(&b) => out.push(b as char),
            _ if is_sjis_lead(b) => {
                out.push(sjis_pair(b, bytes.get(i + 1).copied()).unwrap_or('\u{FFFD}'));
                i += 1; // skip the trail byte too
            }
            _ => {} // other control bytes: drop
        }
        i += 1;
    }
    DecodedEntry {
        text: out,
        log_mode,
        placement,
    }
}

/// The a/an slot: an inline tag with no kind data.
const ARTICLE_SLOT: [u8; 3] = [CC_INLINE_TAG, 0x01, 0x01];

/// The message-parameter index of the item an article slot at `at` belongs
/// to. Observed shape: the slot, one space, then a singular articled item tag
/// (zone 234 "It's <slot> <item>.").
fn item_article_param(bytes: &[u8], at: usize) -> Option<u8> {
    let after = at + ARTICLE_SLOT.len();
    if bytes.get(at..after)? != ARTICLE_SLOT || *bytes.get(after)? != b' ' {
        return None;
    }
    let tag = parse_inline_tag(bytes, after + 1)?;
    (tag.kind == INLINE_KIND_ITEM_SINGULAR_ARTICLED).then_some(tag.param)
}

/// A decoded [`INLINE_KIND_MISSION_NAME`] or [`INLINE_KIND_QUEST_NAME`] tag.
struct MissionNameTag {
    /// [`MARKER_MISSION_NAME`] or [`MARKER_QUEST_NAME`].
    marker: &'static str,
    /// Message-parameter index that holds the mission id.
    param: u16,
    /// Mission group or quest area: the index into the title tables.
    group: u8,
    /// Byte count of the whole tag, from its `0x01`.
    len: usize,
}

/// The mission-name tag at `at`, when its bytes have the observed shape: a
/// byte immediate, then a parameter reference. Any other operand form is left
/// to [`parse_inline_tag`], which consumes the tag without text.
fn mission_name_tag(bytes: &[u8], at: usize) -> Option<MissionNameTag> {
    let tag = bytes.get(at..at + 2 + usize::from(MISSION_NAME_TAG_LEN))?;
    let [CC_INLINE_TAG, MISSION_NAME_TAG_LEN, kind, TAG_OPERAND_BYTE, g0, g1, TAG_OPERAND_WORD, n0, n1, n2] =
        *tag
    else {
        return None;
    };
    let marker = match kind {
        INLINE_KIND_MISSION_NAME => MARKER_MISSION_NAME,
        INLINE_KIND_QUEST_NAME => MARKER_QUEST_NAME,
        _ => return None,
    };
    let group = (g0 & 0x7f) | ((g1 & 1) << 7);
    let param = u16::from(n0 & 0x7f) | (u16::from(n1 & 0x7f) << 7) | (u16::from(n2 & 0x03) << 14);
    Some(MissionNameTag {
        marker,
        param,
        group,
        len: tag.len(),
    })
}

/// The zone id and byte count of the [`INLINE_KIND_ZONE`] tag at `at`.
pub(crate) fn zone_name_tag(bytes: &[u8], at: usize) -> Option<(u16, usize)> {
    let tag = parse_inline_tag(bytes, at).filter(|tag| tag.kind == INLINE_KIND_ZONE)?;
    let &[TAG_OPERAND_WORD, n0, n1, n2] =
        bytes.get(at + INLINE_TAG_HEADER_LEN + 1..at + tag.len)?
    else {
        return None;
    };
    let zone = u16::from(n0 & 0x7f) | (u16::from(n1 & 0x7f) << 7) | (u16::from(n2 & 0x03) << 14);
    Some((zone, tag.len))
}

pub(crate) struct InlineTag {
    /// Marker name to emit, `None` for a recognized-but-unrenderable kind
    /// (the tag is still consumed whole so its data bytes never leak as text).
    pub(crate) marker: Option<&'static str>,
    /// The raw kind byte, kept because several kinds share one marker (or
    /// none) in the rendered text and a composer may need to tell them apart.
    pub(crate) kind: u8,
    /// Message-parameter index from the tag's last `82 <0x80|n>` reference —
    /// for item kinds that also carry a count/plural reference, the id ref
    /// comes last (observed: `01 09 29 82 81 80 80 82 80` = count param 1,
    /// item id param 0).
    pub(crate) param: u8,
    /// The first parameter reference of a tag that carries two: the count of
    /// a counted item kind.
    pub(crate) count_param: Option<u8>,
    pub(crate) len: usize,
}

/// The kinds whose length byte counts the bytes after itself and whose data is
/// one `82 n0 n1 n2` word operand.
fn is_word_operand_kind(kind: u8) -> bool {
    matches!(
        kind,
        INLINE_KIND_NAMING_WORD
            | INLINE_KIND_EVENT_NAME
            | INLINE_KIND_SLOT_NAME
            | INLINE_KIND_SLOT_CHOICE
            | INLINE_KIND_ZONE
    )
}

pub(crate) fn parse_inline_tag(bytes: &[u8], at: usize) -> Option<InlineTag> {
    let mut len = *bytes.get(at + 1)? as usize;
    if bytes.get(at + 2).copied().is_some_and(is_word_operand_kind) {
        len += INLINE_TAG_HEADER_LEN;
    }
    if len < INLINE_TAG_MIN_LEN || at + len > bytes.len() {
        return None;
    }
    let data = &bytes[at + 3..at + len];
    if !data.iter().all(|&b| b & INLINE_TAG_PARAM_BASE != 0) {
        return None; // tag data lives in the high-bit range; printable text does not
    }
    let marker = match bytes[at + 2] {
        INLINE_KIND_NUM | INLINE_KIND_NUM2 => Some(MARKER_NUM),
        INLINE_KIND_ITEM
        | INLINE_KIND_ITEM_SINGULAR_ARTICLED
        | INLINE_KIND_ITEM_PLURAL
        | INLINE_KIND_ITEM_DEFINITE
        | INLINE_KIND_ITEM_ARTICLED
        | INLINE_KIND_ITEM_ANY
        | INLINE_KIND_ITEM_COUNTED
        | INLINE_KIND_ITEM_COUNTED_PLURAL => Some(MARKER_ITEM),
        INLINE_KIND_KEY_ITEM => Some(MARKER_KEY_ITEM),
        INLINE_KIND_KEY_ITEM_ARTICLED => Some(MARKER_KEY_ITEM_ARTICLED),
        INLINE_KIND_KEY_ITEM_PLURAL => Some(MARKER_KEY_ITEM_PLURAL),
        INLINE_KIND_AREA_NAME => Some(MARKER_AREA_NAME),
        INLINE_KIND_TITLE => Some(MARKER_TITLE),
        INLINE_KIND_EVENT_ROE_OBJECTIVE => Some(MARKER_ROE_OBJECTIVE),
        INLINE_KIND_NAMING_WORD => Some(MARKER_NAMING_WORD),
        INLINE_KIND_EVENT_NAME => Some(MARKER_EVENT_NAME),
        INLINE_KIND_SLOT_NAME => Some(MARKER_SLOT_NAME),
        INLINE_KIND_SLOT_CHOICE => Some(MARKER_SLOT_CHOICE),
        INLINE_KIND_WEATHER => Some(MARKER_WEATHER),
        INLINE_KIND_WEATHER_ADJECTIVE => Some(MARKER_WEATHER_ADJECTIVE),
        // Recognized but not rendered: consumed whole so its data bytes never
        // leak as text.
        INLINE_KIND_ZONE => None,
        _ => None,
    };
    let mut refs = data
        .windows(2)
        .filter(|w| w[0] == INLINE_TAG_PARAM_REF)
        .map(|w| w[1] & !INLINE_TAG_PARAM_BASE);
    let first = refs.next();
    let last = refs.next_back();
    // Row 2 of the naming list is `82 82 80 80`: the operand byte equals the
    // reference marker, so the window scan above reads a second reference
    // there. The operand is one `82 n0 n1 n2` group.
    let word_param = match (bytes[at + 2], data) {
        (kind, &[INLINE_TAG_PARAM_REF, n0, n1, _]) if is_word_operand_kind(kind) => Some(
            u8::try_from(
                u32::from(n0 & !INLINE_TAG_PARAM_BASE)
                    | u32::from(n1 & !INLINE_TAG_PARAM_BASE) << 7,
            )
            .unwrap_or(u8::MAX),
        ),
        _ => None,
    };
    Some(InlineTag {
        marker,
        kind: bytes[at + 2],
        param: word_param.or(last).or(first).unwrap_or(0),
        count_param: if word_param.is_some() {
            None
        } else {
            last.and(first)
        },
        len,
    })
}

/// Emit the grammatical-number prefix of an item tag: [`MARKER_ITEM_NUMBER`]
/// for a counted kind, [`MARKER_ITEM_PLURAL`] for a plural kind. The rule
/// matches the system-message composer's item name selection.
fn push_item_number(out: &mut String, tag: &InlineTag) {
    if tag.marker != Some(MARKER_ITEM) {
        return;
    }
    match tag.count_param {
        Some(count) => out.push_str(&format!("{{{MARKER_ITEM_NUMBER}:{count}}}")),
        None if matches!(tag.kind, INLINE_KIND_ITEM_PLURAL | INLINE_KIND_ITEM_ANY) => {
            push_plain(out, MARKER_ITEM_PLURAL)
        }
        None => {}
    }
}

/// Emit `{name}` for a control code with no parameter.
fn push_plain(out: &mut String, name: &str) {
    out.push_str(&plain_marker(name));
}

/// Emit `{name:N}` for a parameterized control code, consuming the param byte.
fn push_param(out: &mut String, bytes: &[u8], i: &mut usize, name: &str) {
    if let Some(&p) = bytes.get(*i + 1) {
        out.push_str(&format!("{{{name}:{p}}}"));
        *i += 1;
    } else {
        push_plain(out, name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a synthetic DialogTable from per-entry (already-plain) text bytes.
    fn synth(entries: &[&[u8]]) -> Vec<u8> {
        let count = entries.len();
        let table_size = 4 * count;
        let mut offsets = Vec::with_capacity(count);
        let mut running = table_size as u32; // first entry begins after the table
        for e in entries {
            offsets.push(running);
            running += e.len() as u32;
        }
        let data_len = table_size as u32 + entries.iter().map(|e| e.len() as u32).sum::<u32>();

        let mut buf = Vec::new();
        buf.extend_from_slice(&(MAGIC_BASE + data_len).to_le_bytes());
        for off in &offsets {
            buf.extend_from_slice(&(off ^ OFFSET_XOR).to_le_bytes());
        }
        for e in entries {
            buf.extend(e.iter().map(|b| b ^ TEXT_XOR));
        }
        buf
    }

    /// A blank dialog line is two ideographic spaces. Codes the standard
    /// leaves unassigned, and a lead byte at the end, keep the replacement.
    #[test]
    fn game_symbols_and_the_log_mode_decode() {
        assert_eq!(
            decode_dialog_text(&[0x87, 0xB2, b'A', 0x87, 0xB3]),
            "\u{201C}A\u{201D}"
        );
        assert_eq!(
            decode_dialog_text(&[0xEF, 0x1F, b'/', 0xEF, 0x26, 0xEF, 0x27]),
            "\u{E000}/\u{E007}\u{FFFD}"
        );
        let entry = decode_dialog_entry(&[CC_LOG_MODE, 0x8D, 0xEF, 0x1F, b'1']);
        assert_eq!(
            (entry.text, entry.log_mode),
            ("\u{E000}1".to_string(), Some(0x8D))
        );
        assert_eq!(decode_dialog_entry(b"plain").log_mode, None);
        assert_eq!(
            decode_dialog_text(&[0xEF, 0x20, CC_AUTO, AUTO_PADDED_NUM, 0x01, b' ']),
            "\u{E001}{PaddedNum:1} "
        );
    }

    #[test]
    fn standard_double_byte_characters_decode() {
        assert_eq!(
            decode_dialog_text(&[0x81, 0x40, 0x81, 0x40]),
            "\u{3000}\u{3000}"
        );
        assert_eq!(
            decode_dialog_text(&[b'K', b'u', 0x81, 0x60, 0x81, 0x9a, 0x82, 0x4f]),
            "Ku\u{FF5E}\u{2605}\u{FF10}"
        );
        assert_eq!(decode_dialog_text(&[0xef, 0x27, b'a']), "\u{FFFD}a");
        assert_eq!(decode_dialog_text(&[b'a', 0x81]), "a\u{FFFD}");
    }

    #[test]
    fn parses_ascii_entries_and_newline() {
        let dat = StringDat::parse(&synth(&[b"Hello", b"Bye\x07!"])).expect("parse");
        assert_eq!(dat.len(), 2);
        assert_eq!(dat.text(0).as_deref(), Some("Hello"));
        assert_eq!(dat.text(1).as_deref(), Some("Bye\n!"));
        assert_eq!(dat.text(2), None);
    }

    #[test]
    fn decodes_placeholder_control_codes() {
        // "Hi " + PlayerName + ", " + Num(5)
        let entry = [b'H', b'i', b' ', 0x08, b',', b' ', 0x0a, 5];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("Hi {PlayerName}, {Num:5}"));
    }

    /// The event-503 narration lines open with `set_x(80)` + NUL + `set_y(340)`:
    /// the position bytes must not leak as "PT" before the text, and the NUL
    /// between them does not stop decoding (the text lives in the second
    /// NUL-separated sub-string).
    #[test]
    fn narration_position_prefix_decodes_clean() {
        let entry = [
            CC_SET_X, 0x50, 0x00, CC_SET_Y, 0x54, 0x01, b'T', b'h', b'e', CC_NEWLINE, b'n', b'o',
            b'r', b't', b'h', CC_AUTO, 0x34, 9, CC_AUTO, 0x31, 0x00, CC_NEWLINE,
        ];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        assert_eq!(
            dat.text(0).as_deref(),
            Some("The\nnorth{Auto:52}{Auto:49}\n")
        );
    }

    /// `02 x x` stores X and `03 y y` places the line at X,Y; the operands
    /// are little-endian words. The Windurst narration's `set_x(135)`
    /// `set_y(180)` and an entry with no `0x03` show both cases.
    #[test]
    fn placement_codes_carry_their_position() {
        let dat = StringDat::parse(&synth(&[
            &[CC_SET_X, 0x50, 0x00, CC_SET_Y, 0x54, 0x01, b'T', b'h', b'e'],
            &[CC_SET_X, 0x87, 0x00, CC_SET_Y, 0xB4, 0x00, b'A'],
            &[CC_SET_Y, 0x50, 0x00, b'A'],
            b"No placement",
            &[CC_SET_X, 0x50, 0x00, b'X', b' ', b'o', b'n', b'l', b'y'],
        ]))
        .expect("parse");
        assert_eq!(dat.placement(0), Some(TextPlacement { x: 80, y: 340 }));
        assert_eq!(dat.placement(1), Some(TextPlacement { x: 135, y: 180 }));
        assert_eq!(dat.placement(2), Some(TextPlacement { x: 0, y: 80 }));
        assert_eq!(dat.placement(3), None);
        assert_eq!(dat.placement(4), None);
        assert_eq!(dat.text(4).as_deref(), Some("X only"));
        assert_eq!(dat.placement(5), None);
    }

    /// The continue-prompt codes: the prompt that ends the displayed text
    /// governs the wait (research/cexi-docs/dialog/format.md).
    #[test]
    fn prompt_codes_govern_the_wait() {
        // Retail-standard manual prompt (zone-235 NPC lines end `7f 31 00 07`).
        let dat = StringDat::parse(&synth(&[b"Hey, Gwill!\x07Is it true?\x7f\x31\x00\x07"]))
            .expect("parse");
        assert_eq!(dat.prompt(0), Some(DialogPrompt::Manual));

        // Auto prompt with its seconds parameter (the Bastok narration ends
        // `7f 34 05 00 07` / `7f 34 07 00 07` in zone 235).
        let dat = StringDat::parse(&synth(&[
            b"In the Gustaberg Mountains\x7f\x34\x05\x00\x07",
            b"But a newborn nation\x7f\x34\x07\x00\x07",
            b"A 7F 35 line\x7f\x35\x03\x00\x07",
            b"A 7F 36 line\x7f\x36\x02\x00\x07",
        ]))
        .expect("parse");
        assert_eq!(dat.prompt(0), Some(DialogPrompt::Auto { seconds: 5 }));
        assert_eq!(dat.prompt(1), Some(DialogPrompt::Auto { seconds: 7 }));
        assert_eq!(dat.prompt(2), Some(DialogPrompt::Auto { seconds: 3 }));
        assert_eq!(dat.prompt(3), Some(DialogPrompt::Auto { seconds: 2 }));
    }

    fn segments_of(entry: &[u8]) -> Vec<(String, SegmentWait, bool)> {
        let dat = StringDat::parse(&synth(&[entry])).expect("parse");
        dat.prompt_segments(0)
            .expect("segments")
            .into_iter()
            .map(|s| (s.text, s.wait, s.clear_after))
            .collect()
    }

    /// One entry per prompt code: the wait, the confirm rule and the clear flag.
    #[test]
    fn each_prompt_code_sets_its_wait() {
        let one = |entry: &[u8]| segments_of(entry)[0].clone();
        let text = |wait, clear| ("Hi".to_string(), wait, clear);
        assert_eq!(one(b"Hi\x7f\x31\x00"), text(SegmentWait::Confirm, false));
        assert_eq!(one(b"Hi\x7f\x37\x00"), text(SegmentWait::Confirm, false));
        assert_eq!(one(b"Hi\x7f\x33\x07\x00"), text(SegmentWait::Confirm, true));
        assert_eq!(one(b"Hi\x7f\x32\x00"), text(SegmentWait::Ticks(0), true));
        assert_eq!(
            one(b"Hi\x7f\x34\x02\x00"),
            text(SegmentWait::Ticks(120), false)
        );
        assert_eq!(
            one(b"Hi\x7f\x36\x03\x00"),
            text(SegmentWait::Ticks(180), false)
        );
        assert_eq!(
            one(b"Hi\x7f\x35\x04\x00"),
            text(SegmentWait::TicksOrConfirm(240), false)
        );
        // 7F 38 holds raw sixtieths: `C8 00` is 200, `94 02` is 660.
        assert_eq!(
            one(b"Hi\x7f\x38\xc8\x00\x00"),
            text(SegmentWait::Ticks(200), false)
        );
        assert_eq!(
            one(b"Hi\x7f\x38\x94\x02\x00"),
            text(SegmentWait::Ticks(660), false)
        );
        // No prompt code: zero ticks, a confirm is accepted.
        assert_eq!(one(b"Hi\x00"), text(SegmentWait::TicksOrConfirm(0), false));
    }

    /// A bare `7F 31` after a timed code is an empty remainder: the message
    /// ends with the timer. `7F 34 00` consumes its NUL operand first.
    #[test]
    fn a_bare_confirm_after_a_timed_code_is_ignored() {
        assert_eq!(
            segments_of(b"Incoming ship!\x7f\x34\x01\x7f\x31\x00"),
            [("Incoming ship!".to_string(), SegmentWait::Ticks(60), false)]
        );
        assert_eq!(
            segments_of(b"Ah-choo!\x7f\x34\x00\x7f\x31\x00"),
            [("Ah-choo!".to_string(), SegmentWait::Ticks(0), false)]
        );
        // A lone confirm code keeps its (empty) first segment.
        assert_eq!(
            segments_of(b"\x7f\x31\x00"),
            [(String::new(), SegmentWait::Confirm, false)]
        );
    }

    /// `A 7F 36 02 07 B 7F 31` shows A, waits two seconds, then adds B.
    #[test]
    fn a_mid_entry_timed_code_splits_the_entry() {
        let segments = segments_of(b"A\x7f\x36\x02\x07B\x7f\x31\x00");
        assert_eq!(
            segments,
            [
                ("A".to_string(), SegmentWait::Ticks(120), false),
                ("\nB".to_string(), SegmentWait::Confirm, false)
            ]
        );
        assert_eq!(
            StringDat::parse(&synth(&[b"A\x7f\x36\x02\x07B\x7f\x31\x00"]))
                .unwrap()
                .prompt(0),
            Some(DialogPrompt::Auto { seconds: 2 })
        );
    }

    /// Zone-235 entry 8756 is `Right, Uka? 7f 36 02 | Uka? 7f 36 02 | Leaping
    /// lizards, where could she have run off to?`. The first prompt is the
    /// timed code; the text after the last code is a segment that waits no time.
    #[test]
    fn text_after_the_last_prompt_waits_no_time() {
        let entry = b"Right, Uka?\x7f\x36\x02\x07Uka?\x7f\x36\x02\x07Leaping lizards?\x00\x07";
        let dat = StringDat::parse(&synth(&[entry])).expect("parse");
        assert_eq!(dat.prompt(0), Some(DialogPrompt::Auto { seconds: 2 }));
        let waits: Vec<_> = dat
            .prompt_segments(0)
            .expect("segments")
            .into_iter()
            .map(|s| s.wait)
            .collect();
        assert_eq!(
            waits,
            [
                SegmentWait::Ticks(120),
                SegmentWait::Ticks(120),
                SegmentWait::TicksOrConfirm(0)
            ]
        );

        // No prompt code at all: the line does not hold for input.
        let dat = StringDat::parse(&synth(&[b"Just a line\x00\x07"])).expect("parse");
        assert_eq!(dat.prompt(0), Some(DialogPrompt::Unprompted));
        assert_eq!(DialogPrompt::Unprompted.auto_seconds(), Some(0));

        // The position prefix and its parameter NUL must not confuse the walk:
        // set_x(80) is `02 50 00`, and the auto prompt after the text governs.
        let entry = [
            CC_SET_X, 0x50, 0x00, CC_SET_Y, 0x54, 0x01, b'T', b'h', b'e', CC_AUTO, 0x34, 9, 0x00,
            CC_NEWLINE,
        ];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        assert_eq!(dat.prompt(0), Some(DialogPrompt::Auto { seconds: 9 }));

        // Out of range: None.
        assert_eq!(dat.prompt(1), None);
    }

    /// Mog Cowboy zone 100 entry 8328 reads `7F 92 00 [brand/brands], pardner.`
    /// then `7F 31`. The plural operand is 0; it is not the end of the text, so
    /// the manual prompt after it governs and the frame waits for a key press.
    #[test]
    fn a_zero_operand_after_a_plural_marker_does_not_hide_the_prompt() {
        let entry = [
            b'b',
            b'o',
            b'v',
            b'i',
            b'n',
            b'e',
            b' ',
            CC_AUTO,
            AUTO_PLURAL,
            0x00,
            b'[',
            b'a',
            b'/',
            b'b',
            b']',
            b'.',
            CC_AUTO,
            0x31,
            0x00,
        ];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        assert_eq!(dat.prompt(0), Some(DialogPrompt::Manual));
    }

    /// Decodes the real zone-230 event-503 narration line to clean text — no
    /// "PT" position-byte leak. Self-skips without game files; located by
    /// content in a window around the observed index, which drifts with client
    /// patch level.
    #[test]
    fn real_zone230_event503_narration_line_decodes_clean() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        const NARRATION_LINE_PIN: usize = 7668;
        let file_id = crate::zone_dat::string_dat_file_id(ZONE230_ID);
        let loc = root.resolve(file_id).expect("string DAT resolves");
        let bytes = std::fs::read(loc.path_under(&root)).expect("string DAT readable");
        let dat = StringDat::parse(&bytes).expect("zone 230 dialog table parses");
        let pin = NARRATION_LINE_PIN;
        let lo = pin.saturating_sub(256);
        let hi = pin + 512;
        let text = (lo..hi.min(dat.len()))
            .filter_map(|i| dat.text(i))
            .find(|t| t.contains("fortress city of San d'Oria"));
        let Some(text) = text else {
            panic!(
                "no 'fortress city of San d'Oria' entry in {lo}..{hi} of a {}-entry table; \n                 install patch skew beyond the window (pin {pin} holds {:?})",
                dat.len(),
                dat.text(pin)
            );
        };
        assert!(
            text.starts_with("The fortress city"),
            "position bytes leaked into the narration line: {text:?}"
        );
        let index = (lo..hi.min(dat.len()))
            .find(|&i| {
                dat.text(i)
                    .is_some_and(|t| t.contains("fortress city of San d'Oria"))
            })
            .expect("found above");
        assert_eq!(dat.placement(index), Some(TextPlacement { x: 80, y: 340 }));
    }

    /// "You obtain {Num:1} {Item:0}!" — the parameterized shape that tells the entry apart
    /// from the parameterless lines it shares a block with.
    #[test]
    fn param_slots_reports_the_num_bank_an_entry_reads() {
        let obtain = [b'x', CC_NUM, 1, b' ', CC_ITEM, 0, b'!'];
        let dat = StringDat::parse(&synth(&[&obtain])).expect("parse");
        assert_eq!(dat.param_slots(0), Some(0b11));

        let key_item = StringDat::parse(&synth(&[&[CC_KEY_ITEM, 2]])).expect("parse");
        assert_eq!(key_item.param_slots(0), Some(0b100));
        let choice = StringDat::parse(&synth(&[&[CC_CHOICE, 3]])).expect("parse");
        assert_eq!(choice.param_slots(0), Some(0b1000));

        assert_eq!(dat.param_slots(1), None, "out of range");
    }

    /// The Mog Locker lease line: calendar fields of parameter 0 count as a
    /// slot the line reads, and render as markers the Auto stripper keeps.
    #[test]
    fn date_fields_read_their_timestamp_parameter() {
        let entry = [
            b'u', CC_AUTO, 0xA0, 0, b'/', CC_AUTO, 0xA1, 0, b'/', CC_AUTO, 0xA2, 0, b' ', CC_AUTO,
            0xA3, 0, b':', CC_AUTO, 0xA9, 0, b':', CC_AUTO, 0xAA, 0, b'.', CC_AUTO, 0x31, 0,
        ];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        assert_eq!(
            dat.text(0).as_deref(),
            Some(
                "u{DateYear:0}/{DateMonth:0}/{DateDay:0} {DateHour:0}:{DateMinute:0}:\
                 {DateSecond:0}.{Auto:49}"
            )
        );
        assert_eq!(dat.param_slots(0), Some(1));
    }

    /// Zone 280 entry 7592 is `GIL:` then `7F B4`; prompt codes read nothing.
    #[test]
    fn unmodelled_codes_exclude_prompts() {
        let gil = [b'G', b'I', b'L', b':', CC_AUTO, 0xB4, 0x00];
        let unmodelled = [b'x', CC_AUTO, 0x9C, 0x00];
        let prompted = [b'H', b'i', CC_AUTO, 0x31, CC_AUTO, 0x34, 9];
        let dat = StringDat::parse(&synth(&[&gil, &prompted, &unmodelled])).expect("parse");
        assert!(!dat.has_unmodelled_code(0), "7F B4 is modelled");
        assert!(!dat.has_unmodelled_code(1));
        assert!(dat.has_unmodelled_code(2));
        assert!(!dat.has_unmodelled_code(3), "out of range");
    }

    /// `7F B4 <n>` is the gil amount of parameter `n`, so the entry reads
    /// that slot.
    #[test]
    fn gil_code_reads_its_parameter_slot() {
        let gil = [b'G', b'I', b'L', b':', CC_AUTO, 0xB4, 0x00];
        let dat = StringDat::parse(&synth(&[&gil])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("GIL:{Gil:0}"));
        assert_eq!(dat.param_slots(0), Some(1));
    }

    /// `7F 95`/`7F 96` read the event array E and `7F 97` reads the battle
    /// array B; each consumes its parameter byte and records the slot.
    #[test]
    fn hex_and_binary_codes_emit_their_markers() {
        let entry = [
            CC_AUTO,
            AUTO_HEX_E,
            0x00,
            b' ',
            CC_AUTO,
            AUTO_BINARY_E,
            0x01,
            b' ',
            CC_AUTO,
            AUTO_HEX_B,
            0x02,
        ];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        assert_eq!(
            dat.text(0).as_deref(),
            Some("{HexE:0} {BinaryE:1} {HexB:2}")
        );
        assert_eq!(dat.param_slots(0), Some(0b111));
    }

    /// `7F 80 <mode>` selects the case mode of the next substitution; modes
    /// 1..4 have markers and any other mode copies through unchanged.
    #[test]
    fn case_modes_emit_their_markers() {
        let cases: [(&[u8], Option<&str>); 5] = [
            (&[0x01], Some("{Capitalize}")),
            (&[0x02], Some("{CaseUpper}")),
            (&[0x03], Some("{CaseLower}")),
            (&[0x04], Some("{CaseAlternating}")),
            (&[0x00], None),
        ];
        let entries: Vec<Vec<u8>> = cases
            .iter()
            .map(|(mode, _)| {
                let mut e = vec![b'x', CC_AUTO, AUTO_CAPITALIZE];
                e.extend_from_slice(mode);
                e.push(b'y');
                e
            })
            .collect();
        let refs: Vec<&[u8]> = entries.iter().map(Vec::as_slice).collect();
        let dat = StringDat::parse(&synth(&refs)).expect("parse");
        for (i, (_, want)) in cases.iter().enumerate() {
            let want = match want {
                Some(m) => format!("x{m}y"),
                None => "xy".to_string(),
            };
            assert_eq!(dat.text(i).as_deref(), Some(want.as_str()), "case {i}");
        }
    }

    #[test]
    fn param_slots_ignores_markers_that_do_not_read_the_num_bank() {
        let entry = [
            CC_AUTO,
            0x31,
            CC_SET_COLOR,
            1,
            CC_CHOCOBO_NAME,
            2,
            CC_PLAYER_NAME,
        ];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        assert_eq!(dat.param_slots(0), Some(0));
    }

    /// Upper Jeuno 244 #13806 is `Or maybe not!` then `0E 1E 7F 31 00 07`.
    /// The cue consumes the 0x1E byte, so 0x1E does not read as `SetColor`
    /// and swallow the 0x7F; the `7F 31` stays a manual prompt and adds no
    /// stray `1` to the text.
    #[test]
    fn message_cue_consumes_its_parameter_byte() {
        let mut entry = b"Or maybe not!".to_vec();
        entry.extend([
            CC_MESSAGE_CUE,
            CC_SET_COLOR,
            CC_AUTO,
            0x31,
            0x00,
            CC_NEWLINE,
        ]);
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        let text = dat.text(0).expect("entry");
        assert_eq!(
            text,
            format!("Or maybe not!{{{MARKER_MESSAGE_CUE}:{CC_SET_COLOR}}}{{{MARKER_AUTO}:49}}\n")
        );
        assert!(!text.contains(SET_COLOR_MARKER_PREFIX));
        assert_eq!(dat.param_slots(0), Some(0));
        assert_eq!(dat.prompt(0), Some(DialogPrompt::Manual));

        let mut entry = vec![CC_MESSAGE_CUE, CC_SET_COLOR];
        entry.extend(b"text");
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        assert_eq!(
            dat.text(0).as_deref(),
            Some(format!("{{{MARKER_MESSAGE_CUE}:{CC_SET_COLOR}}}text").as_str())
        );
    }

    /// The Trove tier lines (Horlais 7989-7999) carry `1F 79 0E 00`: the cue's
    /// parameter is 0. Without the cue marker the text is what the decoder
    /// gave when it dropped `0E` and the non-printing `00`.
    #[test]
    fn message_cue_zero_keeps_the_visible_text() {
        let entry = [
            CC_LOG_MODE,
            0x79,
            CC_MESSAGE_CUE,
            0x00,
            b'Y',
            b'o',
            b'u',
            b' ',
            b'h',
            b'e',
            b'a',
            b'r',
            CC_AUTO,
            0x31,
        ];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        let text = dat.text(0).expect("entry");
        let cue = format!("{{{MARKER_MESSAGE_CUE}:0}}");
        assert_eq!(text, format!("{cue}You hear{{{MARKER_AUTO}:49}}"));
        assert_eq!(text.replace(&cue, ""), "You hear{Auto:49}");
        assert_eq!(dat.log_mode(0), Some(0x79));
        assert_eq!(dat.prompt(0), Some(DialogPrompt::Manual));
    }

    /// The cue is not visible text: its parameter is not a newline in a menu
    /// row, and a cue before the prompt does not count as displayed text.
    #[test]
    fn menu_splits_after_a_parameter_equal_to_the_selection_code() {
        let entry = [
            b'A',
            CC_NUM,
            CC_SELECTION,
            b'?',
            CC_NEWLINE,
            CC_SELECTION,
            b'Y',
            CC_NEWLINE,
            b'N',
        ];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        let (prompt, options) = dat.menu(0).expect("menu");
        assert_eq!(prompt, format!("A{{{MARKER_NUM}:11}}?"));
        assert_eq!(options, ["Y", "N"]);
    }

    #[test]
    fn message_cue_is_not_layout_or_displayed_text() {
        let entry = [b'A', CC_SELECTION, b'B', CC_MESSAGE_CUE, CC_NEWLINE, b'C'];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        let (_, options) = dat.menu(0).expect("is a menu");
        assert_eq!(
            options,
            vec![format!("B{{{MARKER_MESSAGE_CUE}:{CC_NEWLINE}}}C")]
        );

        let entry = [CC_MESSAGE_CUE, 0x00, CC_AUTO, 0x31];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        assert_eq!(dat.prompt(0), Some(DialogPrompt::Manual));
    }

    #[test]
    fn render_markers_match_emitted_output() {
        // The render layer strips {Auto…}/{SetColor…}, resolves {Choice:…}, and
        // substitutes plain {PlayerName}; every prefix/marker it keys off must
        // match what the decoder actually emits, and derive from the names.
        let auto = StringDat::parse(&synth(&[&[CC_AUTO, 0x31]])).expect("parse");
        assert!(auto.text(0).unwrap().starts_with(AUTO_MARKER_PREFIX));
        let color = StringDat::parse(&synth(&[&[CC_SET_COLOR, 1]])).expect("parse");
        assert!(color.text(0).unwrap().starts_with(SET_COLOR_MARKER_PREFIX));
        let choice = StringDat::parse(&synth(&[&[CC_CHOICE, 0]])).expect("parse");
        assert!(choice.text(0).unwrap().starts_with(CHOICE_MARKER_PREFIX));
        let name = StringDat::parse(&synth(&[&[CC_PLAYER_NAME]])).expect("parse");
        assert_eq!(name.text(0).unwrap(), plain_marker(MARKER_PLAYER_NAME));
        // The chat/dialog render layer resolves {KeyItem:N}/{Item:N} through
        // the scraped name tables keyed on these exact prefixes.
        let key_item = StringDat::parse(&synth(&[&[CC_KEY_ITEM, 0]])).expect("parse");
        assert_eq!(
            key_item.text(0).unwrap(),
            format!("{{{MARKER_KEY_ITEM}:0}}")
        );
        let item = StringDat::parse(&synth(&[&[CC_ITEM, 1]])).expect("parse");
        assert_eq!(item.text(0).unwrap(), format!("{{{MARKER_ITEM}:1}}"));

        let line_string =
            StringDat::parse(&synth(&[&[CC_AUTO, AUTO_LINE_STRING, b',']])).expect("parse");
        assert_eq!(
            line_string.text(0).unwrap(),
            format!("{},", plain_marker(MARKER_LINE_STRING))
        );

        assert!(AUTO_MARKER_PREFIX.ends_with(MARKER_AUTO));
        assert!(SET_COLOR_MARKER_PREFIX.ends_with(MARKER_SET_COLOR));
        assert_eq!(
            MESSAGE_CUE_MARKER_PREFIX,
            format!("{{{MARKER_MESSAGE_CUE}:")
        );
        assert_eq!(CHOICE_MARKER_PREFIX, format!("{{{MARKER_CHOICE}:"));
        assert_eq!(PLURAL_MARKER_PREFIX, format!("{{{MARKER_PLURAL}:"));
    }

    /// The zone-245 forecast entry: kind 0x17 names the adjective of
    /// parameter 0, kind 0x18 the noun of parameter 1.
    #[test]
    fn weather_tags_decode_to_weather_markers() {
        let mut entry = b"will be ".to_vec();
        entry.extend([CC_INLINE_TAG, 0x05, 0x17, 0x82, 0x80, 0x80, 0x80]);
        entry.extend(b" with a chance of ");
        entry.extend([CC_INLINE_TAG, 0x05, 0x18, 0x82, 0x81, 0x80, 0x80]);
        entry.push(b'.');
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        assert_eq!(
            dat.text(0).unwrap(),
            format!(
                "will be {{{MARKER_WEATHER_ADJECTIVE}:0}} with a chance of {{{MARKER_WEATHER}:1}}."
            )
        );
        assert_eq!(dat.param_slots(0), Some(0b11));
    }

    #[test]
    fn menu_splits_prompt_and_options_on_selection_marker() {
        let entry = [
            b'P',
            b'i',
            b'c',
            b'k',
            b':',
            CC_NEWLINE,
            CC_SELECTION,
            b'A',
            CC_NEWLINE,
            b'B',
            CC_NEWLINE,
            b'C',
        ];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        let (prompt, options) = dat.menu(0).expect("is a menu");
        assert_eq!(prompt, "Pick:");
        assert_eq!(options, vec!["A", "B", "C"]);
        let plain = StringDat::parse(&synth(&[b"Hello"])).expect("parse");
        assert_eq!(plain.menu(0), None);
    }

    #[test]
    fn menu_rows_keep_num_parameters_and_blank_rows() {
        // `{Num:7}` carries the newline byte as its parameter; U+3000 rows
        // are blank but still hold their option ids.
        let mut entry = b"Pick:".to_vec();
        entry.push(CC_SELECTION);
        entry.extend_from_slice(b"A ");
        entry.extend_from_slice(&[CC_NUM, CC_NEWLINE]);
        entry.push(CC_NEWLINE);
        entry.extend_from_slice(&[0x81, 0x40]);
        entry.push(CC_NEWLINE);
        entry.extend_from_slice(b"Never mind.");
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        let (_, options) = dat.menu(0).expect("is a menu");
        assert_eq!(options, vec!["A {Num:7}", "", "Never mind."]);
    }

    #[test]
    fn rejects_bad_magic() {
        let mut buf = synth(&[b"x"]);
        buf[0] ^= 0xFF;
        assert!(matches!(
            StringDat::parse(&buf),
            Err(StringDatError::BadMagic { .. })
        ));
    }

    #[test]
    fn rejects_too_short() {
        assert_eq!(
            StringDat::parse(&[0u8; 4]),
            Err(StringDatError::TooShort(4))
        );
    }

    const CASTER_SLOT: [u8; 3] = [0x01, 0x01, EMOTE_NAME_SLOT_CASTER];
    const TARGET_SLOT: [u8; 3] = [0x01, 0x01, EMOTE_NAME_SLOT_TARGET];

    /// Byte-for-byte the observed ROM/27/70 entry layouts (targeted /point,
    /// untargeted /bow, untargeted /bell) — the grammar the AUTO_EMOTE_* consts
    /// pin.
    fn emote_entry(parts: &[&[u8]]) -> Vec<u8> {
        parts.concat()
    }

    #[test]
    fn emote_control_sequences_compose_observed_layout() {
        let targeted_point = emote_entry(&[
            &[CC_AUTO, AUTO_EMOTE_CASTER_OPEN],
            &CASTER_SLOT,
            &[CC_AUTO, AUTO_EMOTE_CASTER_CLOSE],
            b" points at ",
            &[CC_AUTO, AUTO_EMOTE_TARGET_ARTICLE, 0x01],
            b"[the /]",
            &TARGET_SLOT,
            b".",
            &[CC_AUTO, AUTO_EMOTE_END, 0x00, CC_NEWLINE],
        ]);
        let npc = EmoteLineContext {
            caster: "Kupo",
            target: Some("Wild Rabbit"),
            target_article: true,
            direction: None,
            caster_female: false,
        };
        assert_eq!(
            compose_emote_line(&targeted_point, &npc),
            "Kupo points at the Wild Rabbit."
        );
        let pc = EmoteLineContext {
            target_article: false,
            ..npc
        };
        assert_eq!(
            compose_emote_line(&targeted_point, &pc),
            "Kupo points at Wild Rabbit."
        );

        let untargeted_bow = emote_entry(&[
            &[CC_AUTO, AUTO_EMOTE_CASTER_OPEN],
            &CASTER_SLOT,
            &[CC_AUTO, AUTO_EMOTE_CASTER_CLOSE],
            b" bows.",
            &[CC_AUTO, AUTO_EMOTE_END, 0x00, CC_NEWLINE],
        ]);
        let solo = EmoteLineContext {
            caster: "Kupo",
            target: None,
            target_article: false,
            direction: None,
            caster_female: false,
        };
        assert_eq!(compose_emote_line(&untargeted_bow, &solo), "Kupo bows.");

        let untargeted_bell = emote_entry(&[
            &[CC_AUTO, AUTO_EMOTE_CASTER_OPEN],
            &CASTER_SLOT,
            &[CC_AUTO, AUTO_EMOTE_CASTER_CLOSE],
            b" rings ",
            &[CC_AUTO, AUTO_EMOTE_GENDER],
            b"[his/her] bell.",
            &[CC_AUTO, AUTO_EMOTE_END, 0x00, CC_NEWLINE],
        ]);
        assert_eq!(
            compose_emote_line(&untargeted_bell, &solo),
            "Kupo rings his bell."
        );
        let female = EmoteLineContext {
            caster_female: true,
            ..solo
        };
        assert_eq!(
            compose_emote_line(&untargeted_bell, &female),
            "Kupo rings her bell."
        );
    }

    #[test]
    fn stray_direction_placeholder_space_is_tidied() {
        // Untargeted /point: "points <0x1d>." — the placeholder drops, and so
        // must the space it leaves behind.
        let entry = emote_entry(&[
            &CASTER_SLOT,
            b" points ",
            &[0x1d],
            b".",
            &[CC_AUTO, AUTO_EMOTE_END],
        ]);
        let ctx = EmoteLineContext {
            caster: "Kupo",
            target: None,
            target_article: false,
            direction: None,
            caster_female: false,
        };
        assert_eq!(compose_emote_line(&entry, &ctx), "Kupo points.");
        let facing = EmoteLineContext {
            direction: Some("northwest"),
            caster_female: false,
            ..ctx
        };
        assert_eq!(
            compose_emote_line(&entry, &facing),
            "Kupo points northwest."
        );
    }

    /// The (targeted, untargeted) pairing invariant: entry = 2*MesNum + 0|1.
    #[test]
    fn emote_line_index_pairs_targeted_first() {
        assert_eq!(emote_line_index(0, true), 0);
        assert_eq!(emote_line_index(0, false), 1);
        assert_eq!(emote_line_index(1, true), 2);
        assert_eq!(emote_line_index(96, false), 193);
        assert!(emote_line_index(96, false) < EMOTE_TABLE_MIN_ENTRIES);
    }

    /// Composes real lines from the retail install when present; self-skips
    /// without game files.
    #[test]
    fn real_emote_table_composes_bow_lines() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let Some(table) = EmoteTextDat::open(&root) else {
            eprintln!("skipping: no ROM/27/70.DAT emote table");
            return;
        };
        let ctx = EmoteLineContext {
            caster: "Kupo",
            target: Some("Naji"),
            target_article: false,
            direction: None,
            caster_female: false,
        };
        assert_eq!(
            table.line(1, true, &ctx).as_deref(),
            Some("Kupo bows courteously to Naji.")
        );
        assert_eq!(table.line(1, false, &ctx).as_deref(), Some("Kupo bows."));
    }

    #[test]
    fn decodes_inline_substitution_tags() {
        // Byte-for-byte the zone-230 DialogTable layouts (horizonxi-2023
        // ROM/25/39 entries; retail-2026-09 carries them 3-5 entries higher):
        // entry 6437 "Obtained key item: <keyitem>." wraps its tag in a
        // three-byte `7f 80 01` code, entry 6440 "You obtain <n> <item>!"
        // carries a number tag (param 1) and a counted item tag (id param 0).
        let key_item = [
            b'k',
            b'i',
            b':',
            b' ',
            CC_AUTO,
            0x80,
            0x01,
            CC_INLINE_TAG,
            0x05,
            INLINE_KIND_KEY_ITEM,
            0x82,
            0x80,
            0x80,
            0x80,
            b'.',
        ];
        let dat = StringDat::parse(&synth(&[&key_item])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("ki: {Capitalize}{KeyItem:0}."));

        // Zone 234 entry 6781: "possess <articled key item param 7> and".
        let articled = [
            b'x',
            b' ',
            CC_INLINE_TAG,
            0x05,
            INLINE_KIND_KEY_ITEM_ARTICLED,
            0x82,
            0x87,
            0x80,
            0x80,
            b' ',
            b'y',
        ];
        let dat = StringDat::parse(&synth(&[&articled])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("x {KeyItemArticled:7} y"));
        assert_eq!(dat.param_slots(0), Some(1 << 7));

        let obtain = [
            b'g',
            b'e',
            b't',
            b' ',
            CC_INLINE_TAG,
            0x05,
            INLINE_KIND_NUM,
            0x82,
            0x81,
            b' ',
            CC_INLINE_TAG,
            0x09,
            INLINE_KIND_ITEM_COUNTED,
            0x82,
            0x81,
            0x80,
            0x80,
            0x82,
            0x80,
            b'!',
        ];
        let dat = StringDat::parse(&synth(&[&obtain])).expect("parse");
        assert_eq!(
            dat.text(0).as_deref(),
            Some("get {Num:1} {ItemNumber:1}{Item:0}!")
        );

        let singular = [CC_INLINE_TAG, 0x05, INLINE_KIND_ITEM, 0x82, 0x80];
        let dat = StringDat::parse(&synth(&[&singular])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("{Item:0}"));

        let plural = [CC_INLINE_TAG, 0x05, INLINE_KIND_ITEM_PLURAL, 0x82, 0x80];
        let dat = StringDat::parse(&synth(&[&plural])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("{ItemPlural}{Item:0}"));
        assert_eq!(dat.param_slots(0), Some(1), "the prefix adds no slot");

        // The fishing/digging "caught a <item>!" lines use the 0x24 kind.
        let articled = [
            CC_INLINE_TAG,
            0x05,
            INLINE_KIND_ITEM_SINGULAR_ARTICLED,
            0x82,
            0x80,
        ];
        let dat = StringDat::parse(&synth(&[&articled])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("{Item:0}"));
    }

    /// A favorite row of the Home Point menu: the area name of parameter 2,
    /// then the number in parameter 18.
    #[test]
    fn an_area_name_tag_names_its_parameter() {
        let row = [
            CC_INLINE_TAG,
            0x05,
            INLINE_KIND_AREA_NAME,
            0x82,
            0x82,
            0x80,
            0x80,
            b' ',
            b'#',
            CC_NUM,
            0x12,
            b'.',
        ];
        let dat = StringDat::parse(&synth(&[&row])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("{AreaName:2} #{Num:18}."));
    }

    /// The Escutcheon deliveries of zone 230 (entries 16584, 16586 and 16587)
    /// and an id of two groups from entry 16814.
    #[test]
    fn a_zone_name_tag_names_the_zone_itself() {
        for (n0, n1, zone) in [
            (0xe4, 0x80, 100),
            (0xec, 0x81, 236),
            (0xf5, 0x81, 245),
            (0x81, 0x82, 257),
        ] {
            let line = [
                b'i',
                b'n',
                b' ',
                CC_INLINE_TAG,
                0x05,
                INLINE_KIND_ZONE,
                TAG_OPERAND_WORD,
                n0,
                n1,
                0x80,
                b'.',
            ];
            let dat = StringDat::parse(&synth(&[&line])).expect("parse");
            assert_eq!(dat.text(0), Some(format!("in {{ZoneName:{zone}}}.")));
            assert_eq!(dat.param_slots(0), Some(0), "the zone is no parameter");
        }
    }

    /// The Synergy furnace claim line of zone 230 (entry 63): the plural
    /// code names parameter 1 and keeps the alternative after it.
    #[test]
    fn a_plural_code_names_its_parameter() {
        let line = [
            b'w',
            b'i',
            b't',
            b'h',
            b'i',
            b'n',
            b' ',
            CC_NUM,
            0x01,
            b' ',
            b'm',
            b'i',
            b'n',
            b'u',
            b't',
            b'e',
            CC_AUTO,
            AUTO_PLURAL,
            0x01,
            b'[',
            b'/',
            b's',
            b']',
            b'.',
        ];
        let dat = StringDat::parse(&synth(&[&line])).expect("parse");
        assert_eq!(
            dat.text(0).as_deref(),
            Some("within {Num:1} minute{Plural:1}[/s].")
        );
    }

    /// `7F 85` takes no parameter byte: the bracket after it stays whole and
    /// the gender marker replaces the old `{Auto:133}`.
    #[test]
    fn the_gender_code_marks_the_bracket_that_follows() {
        let line = [
            b"Hey, ".as_slice(),
            &[CC_AUTO, AUTO_GENDER_CHOICE],
            b"[mister/miss]!",
        ]
        .concat();
        let dat = StringDat::parse(&synth(&[&line])).expect("parse");
        assert_eq!(
            dat.text(0).as_deref(),
            Some("Hey, {PlayerGender}[mister/miss]!")
        );
        assert_eq!(
            plain_marker(MARKER_PLAYER_GENDER),
            "{PlayerGender}",
            "the session resolver keys off this marker"
        );
    }

    /// The Assault start line: the mission-name tag names group 5 and
    /// parameter 0, consumes all ten of its bytes, and fills one slot.
    #[test]
    fn a_mission_name_tag_names_its_group_and_parameter() {
        let tag = [
            CC_INLINE_TAG,
            MISSION_NAME_TAG_LEN,
            INLINE_KIND_MISSION_NAME,
            TAG_OPERAND_BYTE,
            0x85,
            0x80,
            TAG_OPERAND_WORD,
            0x80,
            0x80,
            0x80,
        ];
        let line = [b"Commencing ".as_slice(), &tag, b"!", &[CC_AUTO, 0x31]].concat();
        let dat = StringDat::parse(&synth(&[&line])).expect("parse");
        assert_eq!(
            dat.text(0).as_deref(),
            Some("Commencing {MissionName:0:5}!{Auto:49}")
        );
        assert_eq!(dat.param_slots(0), Some(1));
        assert_eq!(dat.prompt(0), Some(DialogPrompt::Manual));

        // The 7-bit operand groups: group 130, parameter 9.
        let wide = [
            CC_INLINE_TAG,
            MISSION_NAME_TAG_LEN,
            INLINE_KIND_MISSION_NAME,
            TAG_OPERAND_BYTE,
            0x82,
            0x81,
            TAG_OPERAND_WORD,
            0x89,
            0x80,
            0x80,
        ];
        let dat = StringDat::parse(&synth(&[&wide])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("{MissionName:9:130}"));
        assert_eq!(dat.param_slots(0), Some(1 << 9));
    }

    /// Kind 0x81 has the mission-name shape and names a quest by area.
    #[test]
    fn a_quest_name_tag_names_its_area_and_parameter() {
        let tag = [
            CC_INLINE_TAG,
            MISSION_NAME_TAG_LEN,
            INLINE_KIND_QUEST_NAME,
            TAG_OPERAND_BYTE,
            0x87,
            0x80,
            TAG_OPERAND_WORD,
            0x82,
            0x80,
            0x80,
        ];
        let line = [&tag, b".".as_slice()].concat();
        let dat = StringDat::parse(&synth(&[&line])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("{QuestName:2:7}."));
        assert_eq!(dat.param_slots(0), Some(1 << 2));
    }

    /// East Ronfaure [S] zone 81 entry 7659 of game 30261102_0: an objective
    /// menu with two missions and six Crystal War quests.
    #[test]
    fn installed_objective_menu_names_its_quests() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let loc = root
            .resolve(crate::zone_dat::string_dat_file_id(81))
            .expect("zone 81 dialog resolves");
        let bytes = std::fs::read(loc.path_under(&root)).expect("zone 81 dialog readable");
        let dat = StringDat::parse(&bytes).expect("zone 81 dialog parses");
        let text = dat.text(7659).expect("entry 7659");
        assert!(
            text.starts_with("Attempt which objective?\n{Selection}None.\n{MissionName:0:7}.\n{MissionName:1:8}.\n{QuestName:2:7}.\n{QuestName:3:7}."),
            "{text:?}"
        );
    }

    /// Nashmau zone 53 entry 11281 of game 30261102_0: the Maelstrom
    /// Company line names a quest of area 6 (Aht Urhgan).
    #[test]
    fn installed_mercenary_line_names_its_quest() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let loc = root
            .resolve(crate::zone_dat::string_dat_file_id(53))
            .expect("zone 53 dialog resolves");
        let bytes = std::fs::read(loc.path_under(&root)).expect("zone 53 dialog readable");
        let dat = StringDat::parse(&bytes).expect("zone 53 dialog parses");
        assert_eq!(
            dat.text(11281).as_deref(),
            Some(
                "Right, so I'm takin' yer {Num:1} {ItemNumber:1}{Item:0} in exchange fer lettin' you take on \u{201c}{QuestName:2:6}.\u{201d}{Auto:49}\n"
            )
        );
        assert_eq!(dat.param_slots(11281), Some(1 << 0 | 1 << 1 | 1 << 2));
    }

    /// Zone dialog lines with the two-byte string code and the other date
    /// field widths (docs/sysmes-7f-b7-research-20261202.md).
    #[test]
    fn installed_lines_keep_the_text_after_the_string_code_and_name_each_date_width() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let text = |zone: u16, entry: usize| {
            let loc = root
                .resolve(crate::zone_dat::string_dat_file_id(zone))
                .expect("zone dialog resolves");
            let bytes = std::fs::read(loc.path_under(&root)).expect("zone dialog readable");
            let dat = StringDat::parse(&bytes).expect("zone dialog parses");
            dat.text(entry).expect("entry")
        };
        assert!(
            text(101, 11011).starts_with("Hi there! I'm {LineString}, your friendly"),
            "{:?}",
            text(101, 11011)
        );
        assert!(text(110, 12275).starts_with(
            "Month: {DateMonth:0}, Day: {DateDay:0}, Year: {DateYear:0}\n\
             Time: {DateHour:0}:{DateMinute1:0}:{DateSecond1:0}."
        ));
        assert!(text(182, 7283).contains(
            "now :{DateYear:0}/{DateMonth2:0}/{DateDay2:0} {DateHour2:0}:{DateMinute:0}:\
             {DateSecond:0}\n"
        ));
        assert!(text(80, 12964).starts_with(
            "Your current Sigil will expire on {VanaTime:8} ({EarthTime:8} Earth time)."
        ));
    }

    /// A mission-name tag with another operand form prints nothing, as before
    /// the tag was known. A truncated tag emits no mission marker.
    #[test]
    fn a_malformed_mission_name_tag_prints_no_name() {
        let register_operand = [
            CC_INLINE_TAG,
            MISSION_NAME_TAG_LEN,
            INLINE_KIND_MISSION_NAME,
            0xC5,
            0x85,
            0x80,
            TAG_OPERAND_WORD,
            0x80,
            0x80,
            0x80,
        ];
        let truncated = [
            CC_INLINE_TAG,
            MISSION_NAME_TAG_LEN,
            INLINE_KIND_MISSION_NAME,
            TAG_OPERAND_BYTE,
            0x85,
        ];
        let line = [b"Commencing ".as_slice(), &register_operand, b"!"].concat();
        let dat = StringDat::parse(&synth(&[&line])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("Commencing !"));
        let dat = StringDat::parse(&synth(&[&truncated])).expect("parse");
        let text = dat.text(0).unwrap_or_default();
        assert!(!text.contains(MARKER_MISSION_NAME), "{text:?}");
    }

    /// Zone 69 entry 7468 of game 30261102_0, the line the server sends for
    /// Leujaoam Cleansing, carries the mission-name tag for group 5.
    #[test]
    fn real_zone69_assault_start_line_names_its_mission() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let file_id = crate::zone_dat::string_dat_file_id(69);
        let loc = root.resolve(file_id).expect("string DAT resolves");
        let bytes = std::fs::read(loc.path_under(&root)).expect("string DAT readable");
        let dat = StringDat::parse(&bytes).expect("zone 69 dialog table parses");
        assert_eq!(
            dat.text(7468).as_deref(),
            Some("Commencing {MissionName:0:5}!\nObjective: Remove all threats{Auto:49}\n")
        );
        assert_eq!(dat.param_slots(7468), Some(1));
    }

    /// A row of the chocobo naming list in zone 230 (entry 10699): the tag
    /// `01 05 86 82 <0x80|row> 80 80` names the parameter that holds the word
    /// index. Text after the tag stays in place.
    /// Zone 230 entries 11194 and 11196 carry these tags. An operand byte equal
    /// to the reference marker is not a second reference.
    #[test]
    fn a_name_slot_tag_names_its_parameter() {
        let cases: [(&[u8], &str); 4] = [
            (b"\x01\x05\x84\x82\x80\x80\x80's", "{SlotName:0}'s"),
            (b"\x01\x05\x84\x82\x81\x80\x80!", "{SlotName:1}!"),
            (b"\x01\x05\x84\x82\x82\x80\x80x", "{SlotName:2}x"),
            (
                b"a \x01\x05\x85\x82\x80\x80\x80[male/female]!",
                "a {SlotChoice:0}[male/female]!",
            ),
        ];
        for (bytes, text) in cases {
            let dat = StringDat::parse(&synth(&[bytes])).unwrap();
            assert_eq!(dat.text(0).as_deref(), Some(text));
        }
    }

    #[test]
    fn a_naming_word_tag_names_its_parameter() {
        let row = |param: u8| {
            [
                &[
                    CC_INLINE_TAG,
                    0x05,
                    INLINE_KIND_NAMING_WORD,
                    0x82,
                    0x80 | param,
                    0x80,
                    0x80,
                ][..],
                b"|",
            ]
            .concat()
        };
        let dat = StringDat::parse(&synth(&[&row(0), &row(29)])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("{NamingWord:0}|"));
        assert_eq!(dat.text(1).as_deref(), Some("{NamingWord:29}|"));
        assert_eq!(dat.param_slots(1), Some(1 << 29));
    }

    /// Row 2 encodes as `82 82 80 80`, which holds the reference marker twice.
    /// Every row of the 30 must name its own parameter.
    #[test]
    fn every_naming_word_row_names_its_own_parameter() {
        let rows: Vec<Vec<u8>> = (0..30u8)
            .map(|param| {
                vec![
                    CC_INLINE_TAG,
                    0x05,
                    INLINE_KIND_NAMING_WORD,
                    0x82,
                    0x80 | param,
                    0x80,
                    0x80,
                ]
            })
            .collect();
        let refs: Vec<&[u8]> = rows.iter().map(Vec::as_slice).collect();
        let dat = StringDat::parse(&synth(&refs)).expect("parse");
        for param in 0..30 {
            assert_eq!(
                dat.text(param).as_deref(),
                Some(format!("{{NamingWord:{param}}}").as_str())
            );
        }
    }

    /// A row of the title changer's menu in zone 230 (entry 8991): the
    /// title name of parameter 1, then a full stop.
    #[test]
    fn a_title_tag_names_its_parameter() {
        let row = [
            CC_INLINE_TAG,
            0x05,
            INLINE_KIND_TITLE,
            0x82,
            0x81,
            0x80,
            0x80,
            b'.',
        ];
        let dat = StringDat::parse(&synth(&[&row])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("{Title:1}."));
    }

    /// Zone 230 entry 16179 (Unity join dialogue): the objective name of
    /// parameter 1 sits between two spaces.
    #[test]
    fn an_event_objective_tag_names_its_parameter() {
        let mut line = b"is that ".to_vec();
        line.extend_from_slice(&[
            CC_INLINE_TAG,
            0x05,
            INLINE_KIND_EVENT_ROE_OBJECTIVE,
            0x82,
            0x81,
            0x80,
            0x80,
        ]);
        line.extend_from_slice(b" you set");
        let dat = StringDat::parse(&synth(&[&line])).expect("parse");
        assert_eq!(
            dat.text(0).as_deref(),
            Some("is that {RoeObjective:1} you set")
        );
    }

    #[test]
    fn article_slot_before_an_item_names_that_item() {
        // Zone 234, "Oh, and take this. It's <slot> <item 7>."
        let line = [
            b's',
            b' ',
            0x01,
            0x01,
            0x01,
            b' ',
            CC_INLINE_TAG,
            0x05,
            INLINE_KIND_ITEM_SINGULAR_ARTICLED,
            0x82,
            0x87,
            0x80,
            0x80,
            b'.',
        ];
        let dat = StringDat::parse(&synth(&[&line])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("s {ItemArticle:7} {Item:7}."));

        // A slot with no item behind it prints nothing, as before.
        let bare = [b'a', 0x01, 0x01, 0x01, b' ', b'b'];
        let dat = StringDat::parse(&synth(&[&bare])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("a b"));
    }

    #[test]
    fn inline_tag_unknown_kind_is_consumed_silently() {
        let entry = [b'a', CC_INLINE_TAG, 0x05, 0x77, 0x82, 0x81, b'b'];
        let dat = StringDat::parse(&synth(&[&entry])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("ab"));
    }

    #[test]
    fn inline_tag_malformed_drops_only_the_control_byte() {
        // Truncated length and printable-range "data" must not swallow text.
        let overrun = [b'x', CC_INLINE_TAG, 0x41, b'A'];
        let dat = StringDat::parse(&synth(&[&overrun])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("xAA"));

        let low_data = [CC_INLINE_TAG, 0x05, INLINE_KIND_ITEM, b'h', b'i'];
        let dat = StringDat::parse(&synth(&[&low_data])).expect("parse");
        assert_eq!(dat.text(0).as_deref(), Some("#hi"), "kind byte re-renders");
    }

    /// Message index Southern San d'Oria event 503's epilogue SAY references —
    /// the "give coupon" line that inlines the Adventurer's Coupon name
    /// (vendor/server/sql/item_basic.sql item 536) through an item inline tag.
    const ZONE230_EVENT503_COUPON_LINE: usize = 7747;
    const ZONE230_ID: u16 = 230;
    const KEYITEM_OBTAINED_PREFIX: &str = "Obtained key item:";
    /// Southern San d'Oria (zone 230) KEYITEM_OBTAINED per KNOWN_CLIENTS row.
    /// LSB text ids are identity DAT entry indexes for the client era LSB was
    /// synced to: the vendored vendor/server/scripts/zones/Southern_San_dOria/IDs.lua
    /// (CLIENT_VER 30260904_1) pins 6442, which retail-2026-09 matches
    /// exactly; horizonxi-2023 sits 5 below it. The index moves between rows because SE inserts dialog
    /// entries over time — client-build skew, not an index-base convention.
    const HORIZONXI_2023_KEYITEM_OBTAINED: usize = 6437;
    const RETAIL_2026_09_KEYITEM_OBTAINED: usize = 6442;
    /// October and November keep the September index: the November edits to
    /// this table start at entry 6868 (docs/november-game-data-diff.json).
    const RETAIL_2026_10_KEYITEM_OBTAINED: usize = 6442;
    const RETAIL_2026_11_KEYITEM_OBTAINED: usize = 6442;

    const MEASURED_KEYITEM_OBTAINED_ROWS: &[(&str, usize)] = &[
        ("horizonxi-2023", HORIZONXI_2023_KEYITEM_OBTAINED),
        ("retail-2026-09", RETAIL_2026_09_KEYITEM_OBTAINED),
        ("retail-2026-10", RETAIL_2026_10_KEYITEM_OBTAINED),
        ("retail-2026-11", RETAIL_2026_11_KEYITEM_OBTAINED),
    ];

    fn keyitem_obtained_index_for(profile: &str) -> Option<usize> {
        MEASURED_KEYITEM_OBTAINED_ROWS
            .iter()
            .find(|(name, _)| *name == profile)
            .map(|(_, index)| *index)
    }

    /// A renamed KNOWN_CLIENTS row would otherwise turn the index pin into a
    /// silent skip.
    #[test]
    fn measured_keyitem_rows_are_known_clients() {
        for (name, _) in MEASURED_KEYITEM_OBTAINED_ROWS {
            assert!(
                crate::client_profile::KNOWN_CLIENTS
                    .iter()
                    .any(|k| k.name == *name),
                "{name} is not a KNOWN_CLIENTS row"
            );
        }
    }

    /// Decodes the real zone-230 KEYITEM_OBTAINED entry to the `{KeyItem:0}`
    /// marker (pre-fix the inline tag leaked as `{Auto:128}3\u{FFFD}`) and
    /// pins its physical index for the measured KNOWN_CLIENTS rows. The entry
    /// is located by content, which is unambiguous: the next entry starting
    /// with the prefix sits thousands of entries later in every zone table.
    /// Self-skips without game files.
    #[test]
    fn real_zone230_keyitem_obtained_decodes_marker() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let file_id = crate::zone_dat::string_dat_file_id(ZONE230_ID);
        let loc = root.resolve(file_id).expect("string DAT resolves");
        let bytes = std::fs::read(loc.path_under(&root)).expect("string DAT readable");
        let dat = StringDat::parse(&bytes).expect("zone 230 dialog table parses");
        let index = dat
            .first_entry_starting_with(KEYITEM_OBTAINED_PREFIX)
            .unwrap_or_else(|| {
                panic!(
                    "no {KEYITEM_OBTAINED_PREFIX:?} entry in a {}-entry table",
                    dat.len()
                )
            });
        let text = dat.text(index).expect("located entry decodes");
        assert!(
            text.contains(&format!("{{{MARKER_KEY_ITEM}:0}}")),
            "expected a {{KeyItem:0}} marker, got {text:?}"
        );
        let profile = root.profile().name();
        match keyitem_obtained_index_for(profile) {
            Some(expected) => assert_eq!(
                index,
                expected,
                "{profile} zone-230 KEYITEM_OBTAINED index (table has {} entries)",
                dat.len()
            ),
            None => eprintln!(
                "skipping index pin: client profile {profile} has no measured \
                 zone-230 KEYITEM_OBTAINED index (located at {index})"
            ),
        }
    }

    /// Decodes the real zone-230 event-503 coupon line to an `{Item:0}` marker
    /// (the tag's `82 80` word is a message-parameter reference to slot 0; the
    /// byte after the tag drops as an unknown control code). Self-skips without
    /// game files; located by content in a window around the observed index,
    /// which drifts with client patch level.
    #[test]
    fn real_zone230_event503_coupon_line_decodes_item_marker() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let file_id = crate::zone_dat::string_dat_file_id(ZONE230_ID);
        let loc = root.resolve(file_id).expect("string DAT resolves");
        let bytes = std::fs::read(loc.path_under(&root)).expect("string DAT readable");
        let dat = StringDat::parse(&bytes).expect("zone 230 dialog table parses");
        let pin = ZONE230_EVENT503_COUPON_LINE;
        let lo = pin.saturating_sub(256);
        let hi = pin + 512;
        let text = (lo..hi.min(dat.len()))
            .filter_map(|i| dat.text(i))
            .find(|t| t.contains("Give it to Ailevia"));
        let Some(text) = text else {
            panic!(
                "no 'Give it to Ailevia' entry in {lo}..{hi} of a {}-entry table; \n                 install patch skew beyond the window (pin {pin} holds {:?})",
                dat.len(),
                dat.text(pin)
            );
        };
        assert!(
            text.contains(&format!("{{{MARKER_ITEM}:0}}")),
            "expected an {{Item:0}} marker, got {text:?}"
        );
        assert!(
            !text.contains(char::REPLACEMENT_CHARACTER),
            "tag bytes leaked as unmapped text: {text:?}"
        );
    }

    /// Loads a real DialogTable from the retail install when present; self-skips
    /// on a machine without game files. ROM3/2/11.DAT is a verified dialog table.
    #[test]
    fn loads_real_dialog_table_when_install_present() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let path = root.root().join("ROM3").join("2").join("11.DAT");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skipping: {} not present", path.display());
            return;
        };
        let dat = StringDat::parse(&bytes).expect("real dialog table parses");
        assert!(!dat.is_empty());
        let any_text = (0..dat.len()).any(|i| dat.text(i).is_some_and(|t| !t.is_empty()));
        assert!(any_text, "expected at least one non-empty dialog string");
    }
}
