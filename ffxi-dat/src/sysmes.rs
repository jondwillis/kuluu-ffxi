//! The client's locally composed message tables — the strings retail builds
//! itself rather than receiving as text. Two share this grammar and this
//! composer: the **system-message table** ([`SysMesDat`], every treasure-pool
//! line) and the **basic-message table** ([`MesBasicDat`], the battle log the
//! `MesNo` of a battle-message packet indexes).
//!
//! Same container format as [`crate::dmsg::StringDat`]; what differs is the
//! control-code grammar, which carries substitution slots the zone dialog
//! tables do not use. [`SYS_MES_FILE_ID`] and [`MES_BASIC_FILE_ID`] are
//! empirical — found by scanning for known wording, like the emote table next
//! to them — so each `open` validates the shape rather than trusting the id.
//!
//! Composition returns spans, not a flat string, because retail colours the
//! item-name substitution differently from the text around it — "You find a
//! [pair of bounding boots] on Leaping Lizzy." renders the bracketed item green
//! against white. Unverified: read the colours of a loot line in the reference.

use crate::dmsg::codes::{
    code_len, AUTO_PADDED_NUM3, AUTO_PADDED_NUM4, AUTO_PADDED_NUM5, CC_MOOGLE_MOTION,
};
use crate::dmsg::{
    self, apply_case_mode, format_binary, format_hex, parse_inline_tag, select_alternative,
    split_alternative, InlineTag, StringDat, ALT_OPEN, CC_AUTO, CC_INLINE_TAG, CC_NEWLINE, CC_NUM,
    INLINE_KIND_AUGMENT_TEXT, INLINE_KIND_BATTLE_KEY_ITEM, INLINE_KIND_BATTLE_KEY_ITEM_ARTICLED,
    INLINE_KIND_ITEM_ANY, INLINE_KIND_ITEM_PLURAL, INLINE_KIND_NUM2, INLINE_KIND_ROE_OBJECTIVE,
    INLINE_KIND_STATUS, INLINE_KIND_STATUS_ADJECTIVE, MARKER_ITEM, MARKER_KEY_ITEM, PRINTABLE,
};

mod moogle;

/// The system-message table's file id; `ROM/27/76.DAT` on the horizonxi-2023
/// and retail-2026-09 [`crate::client_profile::KNOWN_CLIENTS`] rows.
pub const SYS_MES_FILE_ID: u32 = 7031;

/// The basic-message table's file id; `ROM/27/72.DAT` on the horizonxi-2023 and
/// retail-2026-09 [`crate::client_profile::KNOWN_CLIENTS`] rows, both resolved
/// through the install's FTABLE.
pub const MES_BASIC_FILE_ID: u32 = 7027;

/// Entry whose NA text is the untranslated placeholder `sysmes262`, used to
/// tell a real system-message table from any other DialogTable that happens to
/// parse.
const SHAPE_PROBE_INDEX: usize = 262;
const SHAPE_PROBE_TEXT: &str = "sysmes";

/// Entry 0 of the basic-message table is the unused `dummy` slot msg number 0
/// maps to, on both measured rows; it tells a real table from any other
/// DialogTable that happens to parse.
const MES_BASIC_PROBE_INDEX: usize = 0;
const MES_BASIC_PROBE_TEXT: &str = "dummy";

/// Leading `0x1F <mode>`: the retail chat-log message type, which selects the
/// line's colour from the player's Config → Font Colors. Distinct from `0x1E`
/// (`CC_SET_COLOR`), which sets an inline colour and appears nowhere in this
/// table.
const CC_LOG_MODE: u8 = 0x1f;
/// `0x1C <n>`: text parameter `n`. POLUtils names this code `ChocoboName`; in
/// the system-message table it is plainly a generic string slot (player names,
/// and the lot value in entry 17).
const CC_TEXT_PARAM: u8 = 0x1c;
/// `0x0C <p>`: choose the `E[p]`-th branch of the `[a/b]` run that follows.
const CC_ALT_INDEX: u8 = 0x0c;
/// `0x12 <n>`: numeric parameter `n`, a second family alongside [`CC_NUM`].
const CC_NUM2: u8 = 0x12;
/// `0x14 <n>`: parameter `n` as hours, minutes, and seconds.
const CC_DURATION: u8 = 0x14;

/// `0x01 0x01 <slot>` — a bare substitution slot, sharing its prefix with the
/// emote table's caster/target slots (0x10/0x11).
const SLOT_PREFIX: [u8; 2] = [0x01, 0x01];
/// The a/an article chosen for the item named by the next inline item tag.
const SLOT_ARTICLE: u8 = 0x01;
/// The entity the message is about — the mob or object that dropped the item,
/// or a battle line's target.
const SLOT_TARGET_NAME: u8 = 0x11;
/// The entity the message is by — a battle line's actor.
const SLOT_CASTER_NAME: u8 = 0x10;

/// Resource-name codes: `<code> <n>` names the resource whose id the caller put
/// in message parameter `n`. Which table each resolves against is the caller's
/// business, so composition takes the finished name from
/// [`SysMesParams::names`]; [`MesBasicDat::resource_refs`] reports the pairing.
/// Combat-skill name ("Dagger", "Evasion").
const CC_COMBAT_SKILL: u8 = 0x05;
/// Spell name.
const CC_SPELL: u8 = 0x10;
/// Weapon-skill / mob-skill name.
const CC_WEAPON_SKILL: u8 = 0x16;

// `0x7F <kind> [<param>]` sequences. The emote table's caster-emphasis pair
// (0xFC/0xFB), article alternative (0x88) and terminator (0x31) are shared;
// see [`crate::dmsg`] for those.
/// Set the case mode (1..4) of the next substitution.
const AUTO_CAPITALIZE: u8 = 0x80;
/// `[singular/plural]` chosen by numeric parameter `n`.
const AUTO_PLURAL_WORD: u8 = 0x86;
/// `[/s]` — the bare plural suffix, chosen by numeric parameter `n`.
const AUTO_PLURAL_SUFFIX: u8 = 0x92;
/// A gil amount from numeric parameter `n`, rendered with its unit.
const AUTO_GIL: u8 = 0xb4;
/// Merit category name from the Merit Points menu table (basic messages 380,
/// 381). The reference loads the table only inside that menu; without the
/// caller's [`SysMesParams::merit_names`] the line fails.
const AUTO_MERIT_CATEGORY: u8 = 0xb0;
/// Job point category name from the Job Points menu table (basic message 720).
/// Without the caller's [`SysMesParams::job_point_names`] the line fails.
const AUTO_JOB_POINT_CATEGORY: u8 = 0xb1;
/// Alter ego category name from [`AlterEgoCategoryDat`] (basic message 828).
/// Without the caller's [`SysMesParams::category_names`] the line fails.
const AUTO_ALTER_EGO_CATEGORY: u8 = 0xb7;
/// Job-ability name from message parameter `n`.
const AUTO_JOB_ABILITY: u8 = 0x8f;
/// `[singular/plural]` chosen by the grammatical number of the actor (`n` 0)
/// or the target (any other `n`).
const AUTO_SUBJECT_AGREEMENT: u8 = 0x87;
/// A numeric parameter carrying tenths, rendered with one decimal place: the
/// horizonxi-2023 table spells the same slot as a literal `0.` ahead of a bare
/// [`CC_NUM2`], which retail-2026-09 folded into this code.
const AUTO_TENTHS: u8 = 0x9b;
/// The result words ("Resist! ") of the bits set in [`RESULT_WORD_PARAM`], from
/// bank `n` of [`ResultWordDat`].
const AUTO_RESULT_WORDS: u8 = 0x84;
/// The battle parameter whose bits select result words.
pub const RESULT_WORD_PARAM: usize = 4;
/// `E[p]` as `%02d`.
const AUTO_PADDED_NUM: u8 = 0x94;
/// `E[p]` as `$` plus hexadecimal.
const AUTO_HEX_E: u8 = 0x95;
/// `E[p]` as `%` plus binary.
const AUTO_BINARY_E: u8 = 0x96;
/// `B[p]` as `$` plus hexadecimal.
const AUTO_HEX_B: u8 = 0x97;
/// `[his/her]` for the target. Two bytes, not three — the gender comes from the
/// entity, not from a parameter ([`crate::dmsg::AUTO_EMOTE_GENDER`] is the
/// actor's, shared with the emote table).
const AUTO_GENDER_TARGET: u8 = 0x91;

/// Tenths per whole unit, for [`AUTO_TENTHS`].
const TENTHS_PER_UNIT: i64 = 10;

/// Retail writes gil amounts with thousands separators.
const GIL_GROUP_DIGITS: usize = 3;
const GIL_UNIT: &str = "gil";

/// Substitution slots addressable by a `<n>` parameter byte. The table's
/// highest observed reference is 4 (entry 219's chevron counts).
pub const PARAM_SLOTS: usize = 8;

/// Which retail colour a composed span takes. Item, key-item and objective
/// names are coloured apart from the line's log-mode colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanKind {
    Text,
    Item,
    KeyItem,
    Objective,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub kind: SpanKind,
}

/// One composed system message. `lines` holds one entry per retail log line —
/// a `0x07` inside an entry starts a new one rather than wrapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SysMesLine {
    pub log_mode: Option<u8>,
    pub lines: Vec<Vec<Span>>,
    /// The routine that the Mog House Moogle starts as the line prints.
    pub moogle_motion: Option<[u8; 4]>,
}

impl SysMesLine {
    /// The whole message as plain text, log lines joined by `\n`. For tests and
    /// for consumers that have nowhere to put colour.
    pub fn to_plain(&self) -> String {
        self.lines
            .iter()
            .map(|spans| spans.iter().map(|s| s.text.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Values substituted into an entry's slots, indexed by the parameter byte the
/// entry references. `items` is pre-resolved by the caller because item-id →
/// name lives outside this crate.
#[derive(Debug, Default, Clone)]
pub struct SysMesParams<'a> {
    /// The actor and the target take the second branch of `[his/her]`.
    pub caster_female: bool,
    pub target_female: bool,
    /// The entity's name is a plural: it takes the second branch of `[is/are]`.
    pub caster_plural: bool,
    pub target_plural: bool,
    pub strings: [Option<&'a str>; PARAM_SLOTS],
    /// The battle parameter array `B`. The reference fills it from s2c 0x029
    /// and 0x02D battle messages. Codes `0x12`, `0x14`, `0x86`, `0x8F`, `0x97`,
    /// `0x9B`, `0xB0`, `0xB1`, `0xB4` and `0xB7`, inline item and count tags,
    /// and the item and resource lookups read it.
    pub b_numbers: [i64; PARAM_SLOTS],
    /// The event parameter array `E`. The reference fills it from event
    /// parameters and from s2c 0x053 system messages. Codes `0x0A`, `0x92`,
    /// `0x94`..`0x9A`, `0xA0`..`0xAC`, `0xB5` and `0x81` read it.
    pub e_numbers: [i64; PARAM_SLOTS],
    pub items: [Option<&'a str>; PARAM_SLOTS],
    /// Plural log names. An item tag that names more than one item takes its
    /// name here and falls back to [`Self::items`].
    pub item_plurals: [Option<&'a str>; PARAM_SLOTS],
    /// The a/an article of each item. Without one the composer derives the
    /// article from the name's first letter.
    pub item_articles: [Option<&'a str>; PARAM_SLOTS],
    pub key_items: [Option<&'a str>; PARAM_SLOTS],
    /// Area names by zone id, for the entries that name a zone themselves
    /// (system message 318 lists three). Without them the line is not fully
    /// rendered.
    pub area_names: &'a [String],
    /// Resource names for the entry's [`MesBasicDat::resource_refs`], indexed
    /// by the same parameter slot the id was read from.
    pub names: [Option<&'a str>; PARAM_SLOTS],
    /// Merit category names for code `0xB0`, indexed by the parameter slot the
    /// code reads. The reference reads them from the Merit menu's table; a slot
    /// left `None` keeps the line from rendering.
    pub merit_names: [Option<&'a str>; PARAM_SLOTS],
    /// Job point category names, by message parameter.
    pub job_point_names: [Option<&'a str>; PARAM_SLOTS],
    /// The words code `0x84` prints. Without them the code prints nothing.
    pub result_words: Option<&'a ResultWordDat>,
    /// Alter ego category names for code `0xB7`, indexed by the parameter slot
    /// the code reads. A slot left `None` keeps the line from rendering.
    pub category_names: [Option<&'a str>; PARAM_SLOTS],
    /// Fills [`SLOT_TARGET_NAME`].
    pub target_name: Option<&'a str>,
    /// Keep the leading article of a `[the /]` alternative — cleared for a
    /// named entity, which retail refers to without "the".
    pub target_article: bool,
    /// Fills [`SLOT_CASTER_NAME`].
    pub caster_name: Option<&'a str>,
    /// [`Self::target_article`] for the actor.
    pub caster_article: bool,
}

impl<'a> SysMesParams<'a> {
    /// Whether the entity that [`AUTO_SUBJECT_AGREEMENT`] names by `operand`
    /// has a plural name.
    fn name_is_plural(&self, operand: usize) -> bool {
        if operand == 0 {
            self.caster_plural
        } else {
            self.target_plural
        }
    }

    /// What [`AUTO_RESULT_WORDS`] prints for word bank `bank`.
    fn result_words(&self, bank: usize) -> String {
        let bits = self.b_numbers[RESULT_WORD_PARAM] as u32;
        self.result_words
            .map(|table| table.words(bank, bits))
            .unwrap_or_default()
    }

    /// The name the caller supplied from a menu table, for the category code
    /// `kind`.
    fn menu_name(&self, kind: u8, param: usize) -> Option<&'a str> {
        let names = match kind {
            AUTO_MERIT_CATEGORY => &self.merit_names,
            AUTO_JOB_POINT_CATEGORY => &self.job_point_names,
            _ => &self.category_names,
        };
        names.get(param).copied().flatten()
    }
}

pub struct SysMesDat {
    dat: StringDat,
}

impl SysMesDat {
    pub fn open(root: &crate::DatRoot) -> Option<Self> {
        let path = root.resolve(SYS_MES_FILE_ID).ok()?.path_under(root);
        let bytes = std::fs::read(path).ok()?;
        let dat = StringDat::parse(&bytes).ok()?;
        dat.text(SHAPE_PROBE_INDEX)?
            .contains(SHAPE_PROBE_TEXT)
            .then_some(Self { dat })
    }

    pub fn len(&self) -> usize {
        self.dat.len()
    }

    pub fn is_empty(&self) -> bool {
        self.dat.is_empty()
    }

    pub fn message(&self, index: usize, params: &SysMesParams) -> Option<SysMesLine> {
        Some(compose(self.dat.raw(index)?, params).line)
    }
}

/// Which table a [`CC_COMBAT_SKILL`]-family resource code resolves its
/// parameter against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MesBasicResource {
    CombatSkill,
    Spell,
    WeaponSkill,
    JobAbility,
    StatusEffect,
    /// The effect's adjective form ("paralyzed"), see [`StatusNameDat`].
    StatusAdjective,
    /// A Records of Eminence objective's name, by objective id.
    RoeObjective,
    /// A key item's in-text name.
    KeyItem,
    /// A key item's in-text name after its article.
    KeyItemArticled,
    /// A row of the augment text table ([`crate::augment_text`]).
    AugmentText,
}

/// The English status-effect name table, `ROM/180/102.DAT` on the
/// retail-2026-10 and retail-2026-11 installs. The original status loader
/// selects it (docs/feature-census-status-effects.json). Row `id` is a
/// `d_msg` entry whose first field is the noun a gain or wear-off line
/// prints ("stun", "Protect") and whose second field is the adjective an
/// "is <status>" line prints ("stunned", "weighed down").
pub const STATUS_NAME_FILE_ID: u32 = 55732;
const STATUS_NOUN_FIELD: usize = 0;
const STATUS_ADJECTIVE_FIELD: usize = 1;
const STATUS_NAME_PROBE_INDEX: usize = 4;
const STATUS_NAME_PROBE_TEXT: &str = "paralysis";

pub struct StatusNameDat {
    rows: Vec<Vec<u8>>,
}

impl StatusNameDat {
    pub fn open(root: &crate::DatRoot) -> Option<Self> {
        let path = root.resolve(STATUS_NAME_FILE_ID).ok()?.path_under(root);
        Self::parse(&std::fs::read(path).ok()?)
    }

    /// `None` unless `bytes` is a `d_msg` table whose paralysis row reads
    /// "paralysis".
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let rows = crate::menu_text::parse_dmsg_entries(bytes).ok()?;
        let table = Self { rows };
        table
            .field(STATUS_NAME_PROBE_INDEX as u16, STATUS_NOUN_FIELD)?
            .eq(STATUS_NAME_PROBE_TEXT)
            .then_some(table)
    }

    /// The effect's noun form, `None` for a placeholder or absent entry.
    pub fn noun(&self, status_id: u16) -> Option<String> {
        self.field(status_id, STATUS_NOUN_FIELD)
    }

    /// The effect's adjective form, `None` for a placeholder or absent entry.
    pub fn adjective(&self, status_id: u16) -> Option<String> {
        self.field(status_id, STATUS_ADJECTIVE_FIELD)
    }

    fn field(&self, status_id: u16, field: usize) -> Option<String> {
        let text = crate::key_item_text::text(self.rows.get(status_id as usize)?, field)?;
        let placeholder = text.is_empty()
            || text == "."
            || (text.starts_with('(') && text.ends_with(')'))
            || (text.starts_with("ST") && text[2..].bytes().all(|b| b.is_ascii_digit()));
        (!placeholder).then_some(text)
    }
}

/// The combat-skill name table, `ROM/27/68.DAT` on the horizonxi-2023 row and
/// `ROM/27/66.DAT` on game 30261102_0. Entry `id` is the skill's lower-case
/// name ("hand-to-hand", "leatherworking"); the entries from
/// [`SKILL_NAME_CHECK_FIRST`] on are not skills but the difficulty phrases a
/// `/check` line names with the same `<skill>` tag ("too weak to be
/// worthwhile").
pub const SKILL_NAME_FILE_ID: u32 = 7021;
const SKILL_NAME_PROBE_INDEX: usize = 2;
const SKILL_NAME_PROBE_TEXT: &str = "dagger";
/// First entry of the `/check` difficulty phrases; the packet carries it as
/// the check-line tier base.
pub const SKILL_NAME_CHECK_FIRST: usize = 64;

pub struct SkillNameDat {
    dat: StringDat,
}

impl SkillNameDat {
    pub fn open(root: &crate::DatRoot) -> Option<Self> {
        let path = root.resolve(SKILL_NAME_FILE_ID).ok()?.path_under(root);
        let bytes = std::fs::read(path).ok()?;
        let dat = StringDat::parse(&bytes).ok()?;
        dat.text(SKILL_NAME_PROBE_INDEX)?
            .eq_ignore_ascii_case(SKILL_NAME_PROBE_TEXT)
            .then_some(Self { dat })
    }

    /// What the `<skill>` tag prints for `id`: the skill's lower-case name
    /// below [`SKILL_NAME_CHECK_FIRST`], a `/check` difficulty phrase from
    /// there on. `None` for an absent or empty entry.
    pub fn name(&self, id: usize) -> Option<String> {
        self.dat.text(id).filter(|t| !t.is_empty())
    }
}

/// The result words that a battle line prints before its result.
pub const RESULT_WORD_FILE_ID: u32 = 7023;
/// Words per bank: one for each bit of the parameter.
const RESULT_WORD_BANK_LEN: usize = 32;
const RESULT_WORD_PROBE_INDEX: usize = 1;
const RESULT_WORD_PROBE_TEXT: &str = "Resist!";

#[derive(Debug, Clone)]
pub struct ResultWordDat {
    dat: StringDat,
}

impl ResultWordDat {
    pub fn open(root: &crate::DatRoot) -> Option<Self> {
        let path = root.resolve(RESULT_WORD_FILE_ID).ok()?.path_under(root);
        Self::parse(&std::fs::read(path).ok()?)
    }

    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let dat = StringDat::parse(bytes).ok()?;
        (dat.text(RESULT_WORD_PROBE_INDEX)?.trim_end() == RESULT_WORD_PROBE_TEXT)
            .then_some(Self { dat })
    }

    /// The words of the set bits, low bit first, with one space between two
    /// words. A word keeps the trailing space the table may give it.
    fn words(&self, bank: usize, bits: u32) -> String {
        (0..RESULT_WORD_BANK_LEN)
            .filter(|bit| (bits >> bit) & 1 != 0)
            .filter_map(|bit| self.dat.text(bank * RESULT_WORD_BANK_LEN + bit))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The monster TP move name table, `ROM/27/80.DAT` on game 30261102_0.
/// Entry `n` names action id `n + MOB_SKILL_FIRST_ID`, the skill id the
/// server sends in the battle action packet: ids 275 and 4167 read "Sandblast"
/// and "Ka-thwack", 259 reads "Whirl Claws", 3840 (a jug pet skill) reads
/// "Foot Kick" from entry 3584, and 511 reads "Self-Destruct" from entry 255.
/// LSB's `mob_skills.mob_skill_name` identifiers are server-side labels and do
/// not name the displayed move.
pub const MOB_SKILL_NAME_FILE_ID: u32 = 7035;
/// The first action id the table names; lower ids are weapon skills.
pub const MOB_SKILL_FIRST_ID: u32 = 256;
const MOB_SKILL_PROBE_INDEX: usize = 1;
const MOB_SKILL_PROBE_TEXT: &str = "Foot Kick";

pub struct MobSkillNameDat {
    dat: StringDat,
}

impl MobSkillNameDat {
    pub fn open(root: &crate::DatRoot) -> Option<Self> {
        let path = root.resolve(MOB_SKILL_NAME_FILE_ID).ok()?.path_under(root);
        Self::parse(&std::fs::read(path).ok()?)
    }

    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let dat = StringDat::parse(bytes).ok()?;
        (dat.text(MOB_SKILL_PROBE_INDEX)? == MOB_SKILL_PROBE_TEXT).then_some(Self { dat })
    }

    /// The name of mob action `id`. `None` below [`MOB_SKILL_FIRST_ID`], for an
    /// absent entry, or for a `#N` placeholder entry.
    pub fn name(&self, id: u32) -> Option<String> {
        let index = id.checked_sub(MOB_SKILL_FIRST_ID)? as usize;
        self.dat
            .text(index)
            .filter(|t| !t.is_empty() && !t.starts_with('#'))
    }
}

/// The alter ego category table, `d_msg` language resource 0x20
/// (`ROM/384/121.DAT` in English). Category `id` is entry `2 * id`; the odd
/// entries are help text. The reference loads it only inside the `fp_cat` menu
/// (docs/sysmes-7f-b7-research-20261202.md).
pub const ALTER_EGO_CATEGORY_FILE_ID: u32 = 55683;
const ALTER_EGO_CATEGORY_ENTRIES_PER_ID: usize = 2;
const ALTER_EGO_CATEGORY_ID_MASK: u32 = 0xffff;
const ALTER_EGO_CATEGORY_PROBE_ID: u32 = 8;
const ALTER_EGO_CATEGORY_PROBE_TEXT: &str = "Max HP";

pub struct AlterEgoCategoryDat {
    table: crate::menu_text::MenuTextTable,
}

impl AlterEgoCategoryDat {
    pub fn open(root: &crate::DatRoot) -> Option<Self> {
        let path = root
            .resolve(ALTER_EGO_CATEGORY_FILE_ID)
            .ok()?
            .path_under(root);
        Self::parse(&std::fs::read(path).ok()?)
    }

    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let dat = Self {
            table: crate::menu_text::parse_menu_text(bytes).ok()?,
        };
        (dat.name(ALTER_EGO_CATEGORY_PROBE_ID)? == ALTER_EGO_CATEGORY_PROBE_TEXT).then_some(dat)
    }

    /// The category name for the low 16 bits of `id`; `None` past the table.
    pub fn name(&self, id: u32) -> Option<&str> {
        let index = (id & ALTER_EGO_CATEGORY_ID_MASK) as usize * ALTER_EGO_CATEGORY_ENTRIES_PER_ID;
        self.table.get(u16::try_from(index).ok()?)
    }

    /// The help text of the category, the entry after its name.
    pub fn description(&self, id: u32) -> Option<&str> {
        let index = (id & ALTER_EGO_CATEGORY_ID_MASK) as usize * ALTER_EGO_CATEGORY_ENTRIES_PER_ID;
        self.table.get(u16::try_from(index + 1).ok()?)
    }
}

/// One resource name a basic-message entry needs: the id sits in message
/// parameter `slot`, and its name belongs in [`SysMesParams::names`] at the
/// same index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MesBasicResourceRef {
    pub kind: MesBasicResource,
    pub slot: usize,
}

/// The battle log's message table, indexed by a battle-message packet's
/// `MesNo`. Entry count is stable across the measured rows but the wording is
/// not, which is why it is read from the install rather than pinned.
pub struct MesBasicDat {
    dat: StringDat,
}

impl MesBasicDat {
    pub fn open(root: &crate::DatRoot) -> Option<Self> {
        let path = root.resolve(MES_BASIC_FILE_ID).ok()?.path_under(root);
        let bytes = std::fs::read(path).ok()?;
        let dat = StringDat::parse(&bytes).ok()?;
        dat.text(MES_BASIC_PROBE_INDEX)?
            .contains(MES_BASIC_PROBE_TEXT)
            .then_some(Self { dat })
    }

    pub fn len(&self) -> usize {
        self.dat.len()
    }

    pub fn is_empty(&self) -> bool {
        self.dat.is_empty()
    }

    pub fn resource_refs(&self, index: usize) -> Vec<MesBasicResourceRef> {
        self.dat
            .raw(index)
            .map(|entry| compose(entry, &SysMesParams::default()).resources)
            .unwrap_or_default()
    }

    /// The message-parameter slots whose item id the entry names inline; the
    /// caller resolves each id and supplies the name in
    /// [`SysMesParams::items`] at the same index.
    pub fn item_refs(&self, index: usize) -> Vec<usize> {
        self.dat
            .raw(index)
            .map(|entry| compose(entry, &SysMesParams::default()).item_slots)
            .unwrap_or_default()
    }

    /// Whether the table has a raw entry at `index`, rendered or not.
    pub fn has_entry(&self, index: usize) -> bool {
        self.dat.raw(index).is_some()
    }

    /// `None` when the entry is absent, empty, or carries a control code this
    /// composer cannot render — a caller with a second wording source must use
    /// it rather than print a line with a hole in it.
    pub fn message(&self, index: usize, params: &SysMesParams) -> Option<SysMesLine> {
        let composed = compose(self.dat.raw(index)?, params);
        (composed.fully_rendered && !composed.line.lines.is_empty()).then_some(composed.line)
    }
}

/// Indices of the treasure-pool messages, read out of `ROM/27/76.DAT`; the
/// horizonxi-2023 and retail-2026-09 tables both hold 326 entries and differ
/// only at entry 317, so the indexes hold on either row.
/// The client picks between the pairs by packet flags: `IsContainer` selects
/// [`FIND_IN`] over [`FIND_ON`], and a zero `LootUniqueNo`/`EntryUniqueNo`
/// selects the first-person wording (research/XiPackets/world/server/0x00D3).
pub mod treasure {
    /// `<name> does not meet the necessary requirements to obtain the <item>.`
    /// plus a second line, `<item> lost.`
    pub const OTHER_INELIGIBLE: usize = 15;
    /// `You find a <item> on [the ]<mob>.`
    pub const FIND_ON: usize = 16;
    /// `<name>'s lot for the <item>: <n> points.`
    pub const LOT: usize = 17;
    /// `<name> obtains a <item>.`
    pub const OBTAINS_ITEM: usize = 18;
    /// `<name> obtains <n> gil.`
    pub const OBTAINS_GIL: usize = 19;
    /// `You do not meet the requirements to obtain the <item>.` plus `<item> lost.`
    pub const YOU_INELIGIBLE: usize = 31;
    /// `You cast lots for the <item>.`
    pub const YOU_CAST_LOTS: usize = 130;
    /// `You obtain a <item>.`
    pub const YOU_OBTAIN: usize = 131;
    /// `A <item> was lost.`
    pub const WAS_LOST: usize = 164;
    /// `You find a <item> in the <container>.`
    pub const FIND_IN: usize = 218;
}

/// Shop entries. The count and the item form come from the entry's tags.
pub mod shop {
    /// `You buy <count or article> <item> from the shop.`
    pub const BUY: usize = 230;
    /// `You sell <count or article> <item> to the shop.` for a sale of more than
    /// one item (s2c 0x03D Type 1 with Count > 1).
    pub const SELL: usize = 232;
    /// `You sell <count or article> <item> to the shop.` for a single-item
    /// sale (s2c 0x03D Type 1 with Count of 1 or less).
    pub const SELL_ONE: usize = 233;
}

/// Bazaar entries.
pub mod bazaar {
    /// The seller's line when a customer buys from their bazaar.
    pub const SALE: usize = 92;
    /// The confirmation line a customer sees before buying from a bazaar.
    pub const PURCHASE_PROMPT: usize = 94;
}

/// Entries for guild shop trades. The reference printed "You buy a wolf hide
/// from the guild.", "You buy 12 wolf hides from the guild." and "You sell a
/// wolf hide to the guild." for single and stacked trades.
pub mod guild {
    /// `You buy <count or article> <item> from the guild.`
    pub const BUY: usize = 165;
    /// `You sell <count or article> <item> to the guild.`
    pub const SELL: usize = 167;
}

/// Delivery box entries, measured on the game 30261102_0 table. Each prints
/// in chat mode 121; the slot lines are two log lines, "Slot N:" and the
/// body. docs/delivery-box-0x04b.md records the reference texts.
pub mod delivery {
    use super::{SysMesDat, SysMesLine, SysMesParams};

    /// `Slot <n>:` / `<amount> gil, sent to you by <sender>.`
    pub const SLOT_GIL_SENT: usize = 170;
    /// `Slot <n>:` / `The money the buyer paid for the <item> you put on
    /// auction, <amount> gil.`
    pub const SLOT_AUCTION_PROCEEDS: usize = 171;
    /// [`SLOT_AUCTION_PROCEEDS`] for a sale of more than one item:
    /// `... for the <count> <items> you put on auction, ...`.
    pub const SLOT_AUCTION_PROCEEDS_COUNTED: usize = 199;
    /// `You take the <amount> gil out of <box> slot <n>.`
    pub const TAKE_GIL: usize = 190;
    /// `You dispose of the <amount> gil in <box> slot <n>.`
    pub const DISPOSE_GIL: usize = 191;
    /// `You return the <amount> gil in <box> slot <n> to its sender.`
    pub const RETURN_GIL: usize = 192;
    /// `You take the <item> out of <box> slot <n>.`
    pub const TAKE_ITEM: usize = 193;
    /// `You take the <count> <items> out of <box> slot <n>.`
    pub const TAKE_ITEMS: usize = 194;
    /// `You dispose of the <item> in <box> slot <n>.`
    pub const DISPOSE_ITEM: usize = 195;
    /// `You dispose of the <count> <items> in <box> slot <n>.`
    pub const DISPOSE_ITEMS: usize = 196;
    /// `You return the <item> in <box> slot <n> to its sender.`
    pub const RETURN_ITEM: usize = 197;

    /// The box name the reference printed in the take and return lines of
    /// the Receive window ("delivery slot 3").
    pub const BOX_NAME: &str = "delivery";

    /// The log forms of an item name, as the item DAT gives them.
    #[derive(Debug, Clone, Copy)]
    pub struct ItemNames<'a> {
        pub singular: &'a str,
        pub plural: &'a str,
    }

    /// One delivery box line and its values. `slot` is the 1-based number
    /// the line prints.
    #[derive(Debug, Clone, Copy)]
    pub enum DeliveryLine<'a> {
        /// Gil a player sent, printed when the cursor reaches its slot.
        SlotGilSent {
            slot: u8,
            gil: u32,
            sender: &'a str,
        },
        /// Auction proceeds, printed when the cursor reaches their slot.
        SlotAuctionProceeds {
            slot: u8,
            gil: u32,
            item: ItemNames<'a>,
            count: u16,
        },
        TakeGil {
            slot: u8,
            gil: u32,
        },
        DisposeGil {
            slot: u8,
            gil: u32,
        },
        ReturnGil {
            slot: u8,
            gil: u32,
        },
        TakeItem {
            slot: u8,
            item: ItemNames<'a>,
            count: u32,
        },
        DisposeItem {
            slot: u8,
            item: ItemNames<'a>,
            count: u32,
        },
        ReturnItem {
            slot: u8,
            item: ItemNames<'a>,
        },
    }

    impl<'a> DeliveryLine<'a> {
        /// The line composed from the table, or `None` without the entry.
        pub fn compose(&self, dat: &SysMesDat) -> Option<SysMesLine> {
            let mut params = SysMesParams::default();
            let filled = |name: &'a str| (!name.is_empty()).then_some(name);
            let name_item = |slot: usize, item: ItemNames<'a>, params: &mut SysMesParams<'a>| {
                params.items[slot] = filled(item.singular);
                params.item_plurals[slot] = filled(item.plural);
            };
            // Every entry reads the slot number from parameter 0; the take and
            // return entries read the box name from text parameter 2. Amounts,
            // counts and the item sit where each entry's codes name them.
            let index = match *self {
                Self::SlotGilSent { slot, gil, sender } => {
                    params.b_numbers[0] = i64::from(slot);
                    params.b_numbers[1] = i64::from(gil);
                    params.strings[2] = Some(sender);
                    SLOT_GIL_SENT
                }
                Self::SlotAuctionProceeds {
                    slot,
                    gil,
                    item,
                    count,
                } => {
                    params.b_numbers[0] = i64::from(slot);
                    params.b_numbers[1] = i64::from(gil);
                    params.b_numbers[3] = i64::from(count);
                    name_item(2, item, &mut params);
                    if count > 1 {
                        SLOT_AUCTION_PROCEEDS_COUNTED
                    } else {
                        SLOT_AUCTION_PROCEEDS
                    }
                }
                Self::TakeGil { slot, gil }
                | Self::DisposeGil { slot, gil }
                | Self::ReturnGil { slot, gil } => {
                    params.b_numbers[0] = i64::from(slot);
                    params.b_numbers[2] = i64::from(gil);
                    params.strings[2] = Some(BOX_NAME);
                    match self {
                        Self::TakeGil { .. } => TAKE_GIL,
                        Self::DisposeGil { .. } => DISPOSE_GIL,
                        _ => RETURN_GIL,
                    }
                }
                Self::TakeItem { slot, item, count } | Self::DisposeItem { slot, item, count } => {
                    params.b_numbers[0] = i64::from(slot);
                    params.b_numbers[2] = i64::from(count);
                    params.strings[2] = Some(BOX_NAME);
                    name_item(1, item, &mut params);
                    match (self, count > 1) {
                        (Self::TakeItem { .. }, false) => TAKE_ITEM,
                        (Self::TakeItem { .. }, true) => TAKE_ITEMS,
                        (_, false) => DISPOSE_ITEM,
                        (_, true) => DISPOSE_ITEMS,
                    }
                }
                Self::ReturnItem { slot, item } => {
                    params.b_numbers[0] = i64::from(slot);
                    params.strings[2] = Some(BOX_NAME);
                    name_item(1, item, &mut params);
                    RETURN_ITEM
                }
            };
            // System messages fill both arrays alike in the reference (s2c
            // 0x053 copies the same parameters into B and E).
            params.e_numbers = params.b_numbers;
            dat.message(index, &params)
        }
    }
}

/// Which parameter array a numeric code reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumArray {
    B,
    E,
}

/// Which `[a/b]` alternative the pending `0x7F` code selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Alt {
    None,
    /// `[the /]` — keep the first branch for an unnamed entity.
    Article,
    /// `[singular/plural]` or `[/s]`, decided by a numeric parameter in the
    /// named array.
    Plural(NumArray, usize),
    /// `[is/are]` — keep the first branch unless the entity's name is a plural.
    Entity(bool),
    /// `[his/her]` for an entity that is female when the flag is set.
    Gender(bool),
    /// The `E[p]`-th branch of `[a/b]`; zero or a negative value picks the
    /// first branch.
    Index(usize),
}

/// What [`compose`] produced, beyond the line itself.
struct Composed {
    line: SysMesLine,
    /// Every control code in the entry was rendered. False once a code this
    /// composer does not know was skipped, so the text has a hole in it.
    fully_rendered: bool,
    resources: Vec<MesBasicResourceRef>,
    /// Parameter slots the entry's inline item tags read, in entry order.
    item_slots: Vec<usize>,
}

struct Composer {
    lines: Vec<Vec<Span>>,
    pending: String,
    alt: Alt,
    case_mode: u8,
    fully_rendered: bool,
    resources: Vec<MesBasicResourceRef>,
    item_slots: Vec<usize>,
}

impl Composer {
    fn new() -> Self {
        Self {
            lines: vec![Vec::new()],
            pending: String::new(),
            alt: Alt::None,
            case_mode: 0,
            fully_rendered: true,
            resources: Vec::new(),
            item_slots: Vec::new(),
        }
    }

    /// Record the resource the caller has to name, and substitute whatever it
    /// supplied for that slot.
    fn push_resource(&mut self, kind: MesBasicResource, slot: usize, params: &SysMesParams) {
        self.push_resource_span(kind, slot, params, SpanKind::Text);
    }

    fn push_resource_span(
        &mut self,
        kind: MesBasicResource,
        slot: usize,
        params: &SysMesParams,
        span_kind: SpanKind,
    ) {
        self.resources.push(MesBasicResourceRef { kind, slot });
        match params.names.get(slot).copied().flatten() {
            Some(name) => self.push_span(name, span_kind),
            None => self.fully_rendered = false,
        }
    }

    fn flush_text(&mut self) {
        if !self.pending.is_empty() {
            let text = std::mem::take(&mut self.pending);
            self.current().push(Span {
                text,
                kind: SpanKind::Text,
            });
        }
    }

    fn current(&mut self) -> &mut Vec<Span> {
        self.lines.last_mut().expect("always one open line")
    }

    fn push_text(&mut self, s: &str) {
        let s = self.take_case_mode(s);
        self.pending.push_str(&s);
    }

    fn push_span(&mut self, text: &str, kind: SpanKind) {
        if text.is_empty() {
            return;
        }
        let text = self.take_case_mode(text);
        self.flush_text();
        self.current().push(Span { text, kind });
    }

    /// Apply the pending `7F 80` case mode to the next substitution and clear
    /// it, as the reference does after one substituted string.
    fn take_case_mode(&mut self, s: &str) -> String {
        let mode = std::mem::replace(&mut self.case_mode, 0);
        apply_case_mode(mode, s)
    }

    fn newline(&mut self) {
        self.flush_text();
        self.lines.push(Vec::new());
    }

    fn finish(mut self) -> Vec<Vec<Span>> {
        self.flush_text();
        self.lines.retain(|l| !l.is_empty());
        self.lines
    }
}

fn compose(entry: &[u8], params: &SysMesParams) -> Composed {
    let mut log_mode = None;
    let mut moogle_motion = None;
    let mut c = Composer::new();
    let mut i = 0;
    while i < entry.len() {
        let b = entry[i];

        if b == CC_LOG_MODE {
            log_mode = entry.get(i + 1).copied();
            i += 2;
            continue;
        }

        if b == CC_MOOGLE_MOTION {
            moogle_motion = entry.get(i + 1).and_then(|&number| moogle::motion(number));
            i += 2;
            continue;
        }

        if b == CC_AUTO {
            let Some(&kind) = entry.get(i + 1) else {
                break;
            };
            let param = entry.get(i + 2).copied().unwrap_or(0) as usize;
            match kind {
                dmsg::AUTO_EMOTE_END => break,
                AUTO_CAPITALIZE => c.case_mode = param as u8,
                dmsg::AUTO_EMOTE_TARGET_ARTICLE => c.alt = Alt::Article,
                AUTO_PLURAL_WORD => c.alt = Alt::Plural(NumArray::B, param),
                AUTO_PLURAL_SUFFIX => c.alt = Alt::Plural(NumArray::E, param),
                AUTO_GIL => {
                    let n = params.b_numbers.get(param).copied().unwrap_or(0);
                    c.push_text(&format_gil(n));
                }
                AUTO_TENTHS => {
                    let n = params.b_numbers.get(param).copied().unwrap_or(0);
                    c.push_text(&format_tenths(n));
                }
                AUTO_PADDED_NUM => {
                    let n = params.e_numbers.get(param).copied().unwrap_or(0);
                    c.push_text(&format!("{n:02}"));
                }
                AUTO_HEX_E => {
                    let n = params.e_numbers.get(param).copied().unwrap_or(0);
                    c.push_text(&format_hex(n));
                }
                AUTO_BINARY_E => {
                    let n = params.e_numbers.get(param).copied().unwrap_or(0);
                    c.push_text(&format_binary(n));
                }
                AUTO_HEX_B => {
                    let n = params.b_numbers.get(param).copied().unwrap_or(0);
                    c.push_text(&format_hex(n));
                }
                AUTO_PADDED_NUM3 | AUTO_PADDED_NUM4 | AUTO_PADDED_NUM5 => {
                    let n = params.e_numbers.get(param).copied().unwrap_or(0);
                    let width = match kind {
                        AUTO_PADDED_NUM3 => 3,
                        AUTO_PADDED_NUM4 => 4,
                        _ => 5,
                    };
                    c.push_text(&format!("{n:0width$}"));
                }
                AUTO_JOB_ABILITY => c.push_resource(MesBasicResource::JobAbility, param, params),
                AUTO_SUBJECT_AGREEMENT => c.alt = Alt::Entity(params.name_is_plural(param)),
                // The words are copied without the pending case mode.
                AUTO_RESULT_WORDS => c.pending.push_str(&params.result_words(param)),
                // Menu-only category tables: without their menu the reference
                // expander fails the whole line (basic messages 380, 381, 720).
                AUTO_MERIT_CATEGORY | AUTO_JOB_POINT_CATEGORY | AUTO_ALTER_EGO_CATEGORY => {
                    match params.menu_name(kind, param) {
                        Some(name) => c.push_text(name),
                        None => c.fully_rendered = false,
                    }
                }
                // The caster-emphasis pair prints nothing.
                dmsg::AUTO_EMOTE_CASTER_OPEN | dmsg::AUTO_EMOTE_CASTER_CLOSE => {}
                dmsg::AUTO_EMOTE_GENDER => c.alt = Alt::Gender(params.caster_female),
                AUTO_GENDER_TARGET => c.alt = Alt::Gender(params.target_female),
                _ => c.fully_rendered = false,
            }
            i += code_len(entry, i);
            continue;
        }

        if entry[i..].starts_with(&SLOT_PREFIX) {
            match entry.get(i + 2) {
                Some(&SLOT_ARTICLE) => {
                    c.push_text(next_item_article(entry, i, params));
                    i += 3;
                    continue;
                }
                Some(&SLOT_TARGET_NAME) => {
                    let name = params.target_name.unwrap_or_default().to_string();
                    c.push_text(&name);
                    i += 3;
                    continue;
                }
                Some(&SLOT_CASTER_NAME) => {
                    let name = params.caster_name.unwrap_or_default().to_string();
                    c.push_text(&name);
                    i += 3;
                    continue;
                }
                _ => {}
            }
        }

        if b == CC_INLINE_TAG {
            if let Some(len) = push_zone_name(&mut c, entry, i, params) {
                i += len;
                continue;
            }
            // A malformed tag drops only the 0x01, like other control bytes.
            if let Some(tag) = parse_inline_tag(entry, i) {
                let slot = tag.param as usize;
                match tag.marker {
                    Some(MARKER_ITEM) => {
                        c.item_slots.push(slot);
                        c.push_span(item_name(&tag, params), SpanKind::Item);
                    }
                    Some(MARKER_KEY_ITEM) => {
                        let name = params
                            .key_items
                            .get(slot)
                            .copied()
                            .flatten()
                            .unwrap_or_default();
                        c.push_span(name, SpanKind::KeyItem);
                    }
                    // No system message is known to name a weather, a title
                    // or an articled key item; the line stays not fully
                    // rendered, as it was before the decoder named these tags.
                    Some(
                        dmsg::MARKER_WEATHER
                        | dmsg::MARKER_WEATHER_ADJECTIVE
                        | dmsg::MARKER_TITLE
                        | dmsg::MARKER_KEY_ITEM_ARTICLED
                        | dmsg::MARKER_KEY_ITEM_PLURAL,
                    ) => c.fully_rendered = false,
                    // The count ahead of a counted item. The reference
                    // prints the item's article for a count of one: "You buy
                    // an antidote from the shop." and "You buy 2 antidotes
                    // from the shop." both come from entry 230.
                    Some(_)
                        if tag.kind == INLINE_KIND_NUM2
                            && params.b_numbers.get(slot).copied() == Some(1)
                            && counted_item_follows(entry, i + tag.len, tag.param) =>
                    {
                        c.push_text(next_item_article(entry, i + tag.len, params));
                    }
                    Some(_) => {
                        let n = params.b_numbers.get(slot).copied().unwrap_or(0);
                        c.push_text(&n.to_string());
                    }
                    None => match resource_tag(tag.kind) {
                        Some((kind, span)) => c.push_resource_span(kind, slot, params, span),
                        None => c.fully_rendered = false,
                    },
                }
                i += tag.len;
                continue;
            }
            i += 1;
            continue;
        }

        if b == CC_DURATION {
            let slot = entry.get(i + 1).copied().unwrap_or(0) as usize;
            let seconds = params.b_numbers.get(slot).copied().unwrap_or(0).max(0);
            c.push_text(&format_duration(seconds));
            i += 2;
            continue;
        }

        if b == CC_ALT_INDEX {
            let slot = entry.get(i + 1).copied().unwrap_or(0) as usize;
            let n = params.e_numbers.get(slot).copied().unwrap_or(0);
            c.alt = Alt::Index(usize::try_from(n).unwrap_or(0));
            i += 2;
            continue;
        }

        if matches!(b, CC_NUM | CC_NUM2) {
            let slot = entry.get(i + 1).copied().unwrap_or(0) as usize;
            let numbers = if b == CC_NUM {
                &params.e_numbers
            } else {
                &params.b_numbers
            };
            let n = numbers.get(slot).copied().unwrap_or(0);
            c.push_text(&n.to_string());
            i += 2;
            continue;
        }

        if let Some(kind) = resource_code(b) {
            let slot = entry.get(i + 1).copied().unwrap_or(0) as usize;
            c.push_resource(kind, slot, params);
            i += 2;
            continue;
        }

        if b == CC_TEXT_PARAM {
            let slot = entry.get(i + 1).copied().unwrap_or(0) as usize;
            let s = params
                .strings
                .get(slot)
                .copied()
                .flatten()
                .unwrap_or_default()
                .to_string();
            c.push_text(&s);
            i += 2;
            continue;
        }

        if b == ALT_OPEN && c.alt != Alt::None {
            if let Alt::Index(index) = c.alt {
                if let Some((branch, after)) = select_alternative(&entry[i..], index) {
                    c.push_text(branch);
                    c.alt = Alt::None;
                    i += after;
                    continue;
                }
            } else if let Some((first, second, after)) = split_alternative(&entry[i..]) {
                let keep_first = match c.alt {
                    Alt::Article => next_name_article(entry, i, params),
                    Alt::Plural(array, slot) => {
                        let numbers = match array {
                            NumArray::B => &params.b_numbers,
                            NumArray::E => &params.e_numbers,
                        };
                        numbers.get(slot).copied().unwrap_or(0) == 1
                    }
                    Alt::Gender(female) => !female,
                    Alt::Entity(plural) => !plural,
                    Alt::None | Alt::Index(_) => true,
                };
                let branch = if keep_first { first } else { second }.to_string();
                c.push_text(&branch);
                c.alt = Alt::None;
                i += after;
                continue;
            }
        }

        if b == CC_NEWLINE {
            c.newline();
        } else if PRINTABLE.contains(&b) {
            let ch = b as char;
            c.push_text(ch.encode_utf8(&mut [0u8; 4]));
        } else if dmsg::is_sjis_lead(b) {
            match dmsg::sjis_pair(b, entry.get(i + 1).copied()) {
                Some(ch) => c.push_text(ch.encode_utf8(&mut [0u8; 4])),
                None => {
                    c.push_text("\u{FFFD}");
                    c.fully_rendered = false;
                }
            }
        }
        i += code_len(entry, i);
    }

    let fully_rendered = c.fully_rendered;
    let resources = std::mem::take(&mut c.resources);
    let item_slots = std::mem::take(&mut c.item_slots);
    Composed {
        line: SysMesLine {
            log_mode,
            lines: c.finish(),
            moogle_motion,
        },
        fully_rendered,
        resources,
        item_slots,
    }
}

/// Pushes the area name of the zone tag at `at` and returns the tag's length,
/// or `None` when no zone tag starts there.
fn push_zone_name(
    c: &mut Composer,
    entry: &[u8],
    at: usize,
    params: &SysMesParams,
) -> Option<usize> {
    let (zone, len) = dmsg::zone_name_tag(entry, at)?;
    match params.area_names.get(usize::from(zone)) {
        Some(name) => c.push_text(name),
        None => c.fully_rendered = false,
    }
    Some(len)
}

fn format_duration(seconds: i64) -> String {
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// The resource that an inline tag of `kind` names, and the colour of the name.
fn resource_tag(kind: u8) -> Option<(MesBasicResource, SpanKind)> {
    Some(match kind {
        INLINE_KIND_STATUS => (MesBasicResource::StatusEffect, SpanKind::Text),
        INLINE_KIND_STATUS_ADJECTIVE => (MesBasicResource::StatusAdjective, SpanKind::Text),
        INLINE_KIND_ROE_OBJECTIVE => (MesBasicResource::RoeObjective, SpanKind::Objective),
        INLINE_KIND_BATTLE_KEY_ITEM => (MesBasicResource::KeyItem, SpanKind::KeyItem),
        INLINE_KIND_BATTLE_KEY_ITEM_ARTICLED => {
            (MesBasicResource::KeyItemArticled, SpanKind::KeyItem)
        }
        INLINE_KIND_AUGMENT_TEXT => (MesBasicResource::AugmentText, SpanKind::Text),
        _ => return None,
    })
}

fn resource_code(b: u8) -> Option<MesBasicResource> {
    match b {
        CC_COMBAT_SKILL => Some(MesBasicResource::CombatSkill),
        CC_SPELL => Some(MesBasicResource::Spell),
        CC_WEAPON_SKILL => Some(MesBasicResource::WeaponSkill),
        _ => None,
    }
}

/// Whether the entity the pending `[the /]` introduces keeps its article. The
/// alternative sits ahead of the name slot it qualifies, and an entry may
/// qualify either entity, so the branch follows the next slot rather than a
/// fixed one.
fn next_name_article(entry: &[u8], from: usize, params: &SysMesParams) -> bool {
    let mut i = from;
    while i + 2 < entry.len() {
        if entry[i..].starts_with(&SLOT_PREFIX) {
            match entry[i + 2] {
                SLOT_CASTER_NAME => return params.caster_article,
                SLOT_TARGET_NAME => return params.target_article,
                _ => {}
            }
        }
        i += code_len(entry, i);
    }
    params.target_article
}

/// The next inline item tag at or after `from`. An article or a count sits
/// ahead of its item, so both look forward.
fn next_item_tag(entry: &[u8], from: usize) -> Option<InlineTag> {
    let mut i = from;
    while i < entry.len() {
        if entry[i] == CC_INLINE_TAG {
            if let Some(tag) = parse_inline_tag(entry, i) {
                if tag.marker == Some(MARKER_ITEM) {
                    return Some(tag);
                }
            }
        }
        i += code_len(entry, i);
    }
    None
}

/// The a/an article of the next item: the caller's article for that item, or
/// one derived from its singular name.
fn next_item_article<'a>(entry: &[u8], from: usize, params: &SysMesParams<'a>) -> &'a str {
    let slot = next_item_tag(entry, from).map(|tag| tag.param as usize);
    let at = |list: &[Option<&'a str>; PARAM_SLOTS]| {
        slot.and_then(|slot| list.get(slot).copied().flatten())
    };
    at(&params.item_articles).unwrap_or_else(|| article_for(at(&params.items).unwrap_or_default()))
}

/// True when the next item tag takes its count from parameter `count_slot`.
fn counted_item_follows(entry: &[u8], from: usize, count_slot: u8) -> bool {
    next_item_tag(entry, from).is_some_and(|tag| tag.count_param == Some(count_slot))
}

/// The name an item tag prints. A plural kind, and a counted kind whose count
/// is not one, take the plural name when the caller gave one.
fn item_name<'a>(tag: &InlineTag, params: &SysMesParams<'a>) -> &'a str {
    let slot = tag.param as usize;
    let plural = match tag.count_param {
        Some(count) => params.b_numbers.get(count as usize).copied() != Some(1),
        None => matches!(tag.kind, INLINE_KIND_ITEM_PLURAL | INLINE_KIND_ITEM_ANY),
    };
    let singular = params.items.get(slot).copied().flatten();
    let name = if plural {
        params
            .item_plurals
            .get(slot)
            .copied()
            .flatten()
            .or(singular)
    } else {
        singular
    };
    name.unwrap_or_default()
}

/// Retail writes "a lizard tail" and "a pair of bounding boots" — the article
/// follows the item name's leading sound, approximated by its leading letter.
/// An empty name yields "a", matching the entry's fallback spacing.
fn article_for(item_name: &str) -> &'static str {
    const VOWELS: [char; 5] = ['a', 'e', 'i', 'o', 'u'];
    match item_name.chars().next() {
        Some(c) if VOWELS.contains(&c.to_ascii_lowercase()) => "an",
        _ => "a",
    }
}

/// One decimal place, from a value the table carries in tenths.
fn format_tenths(tenths: i64) -> String {
    format!(
        "{}.{}",
        tenths / TENTHS_PER_UNIT,
        (tenths % TENTHS_PER_UNIT).abs()
    )
}

/// A gil amount with thousands separators and the unit, "1,234 gil".
pub fn format_gil(amount: i64) -> String {
    let mut grouped = String::new();
    let digits = amount.abs().to_string();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(GIL_GROUP_DIGITS) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let sign = if amount < 0 { "-" } else { "" };
    format!("{sign}{grouped} {GIL_UNIT}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn mob_skill_names_read_the_install_table() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let names = super::MobSkillNameDat::open(&root).expect("ROM/27/80 mob skill table");
        assert_eq!(names.name(275).as_deref(), Some("Sandblast"));
        assert_eq!(names.name(4167).as_deref(), Some("Ka-thwack"));
        assert_eq!(names.name(257).as_deref(), Some("Foot Kick"));
        // A jug pet skill and an ordinary mob skill take their game-data names.
        assert_eq!(names.name(3840).as_deref(), Some("Foot Kick"));
        assert_eq!(names.name(259).as_deref(), Some("Whirl Claws"));
        assert_eq!(names.name(511).as_deref(), Some("Self-Destruct"));
        // Weapon-skill ids and placeholder entries stay unnamed here.
        assert_eq!(names.name(1), None);
        assert_eq!(names.name(256), None);
    }

    use super::*;

    const ATTRIBUTE_INCREASED_ENTRY: &[u8] =
        b"\x7f\xb7\x00 attribute increased to \x12\x01.\x7f1\x00\x07";

    #[test]
    fn an_alter_ego_category_code_takes_the_caller_name_or_fails() {
        let mut p = SysMesParams {
            b_numbers: [8, 4, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        assert!(!compose(ATTRIBUTE_INCREASED_ENTRY, &p).fully_rendered);
        p.category_names[0] = Some("Max HP");
        let composed = compose(ATTRIBUTE_INCREASED_ENTRY, &p);
        assert!(composed.fully_rendered);
        assert_eq!(composed.line.to_plain(), "Max HP attribute increased to 4.");
    }

    #[test]
    fn alter_ego_categories_read_the_install_table() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let names = AlterEgoCategoryDat::open(&root).expect("ROM/384/121 category table");
        assert_eq!(names.name(8), Some("Max HP"));
        assert_eq!(names.name(18), Some("Magic Skills"));
        assert_eq!(names.name(0x1_0008), Some("Max HP"));
        assert_eq!(names.name(256).map(str::is_empty), Some(false));
        assert_eq!(names.name(257), None);
    }

    fn spans(text: &str) -> Vec<Span> {
        vec![Span {
            text: text.to_string(),
            kind: SpanKind::Text,
        }]
    }

    #[test]
    fn article_follows_the_leading_letter() {
        assert_eq!(article_for("lizard tail"), "a");
        assert_eq!(article_for("pair of bounding boots"), "a");
        assert_eq!(article_for("ingot"), "an");
        assert_eq!(article_for("Emperor's Ring"), "an");
        assert_eq!(article_for(""), "a");
    }

    #[test]
    fn gil_is_grouped_in_thousands() {
        assert_eq!(format_gil(0), "0 gil");
        assert_eq!(format_gil(42), "42 gil");
        assert_eq!(format_gil(1_200), "1,200 gil");
        assert_eq!(format_gil(1_234_567), "1,234,567 gil");
    }

    /// `1f 79` log mode, literal text, `1c 02` text param, `0a 00` number.
    #[test]
    fn log_mode_and_params_substitute() {
        let entry = b"\x1fy\x1c\x02 rolls \x0a\x00!";
        let mut p = SysMesParams::default();
        p.strings[2] = Some("Daisy");
        p.e_numbers[0] = 7;
        let line = compose(entry, &p).line;
        assert_eq!(line.log_mode, Some(0x79));
        assert_eq!(line.to_plain(), "Daisy rolls 7!");
    }

    #[test]
    fn duration_slot_formats_elapsed_seconds() {
        let mut p = SysMesParams::default();
        for (seconds, expected) in [(59, "0:00:59"), (60, "0:01:00"), (3661, "1:01:01")] {
            p.b_numbers[0] = seconds;
            assert_eq!(
                compose(b"Time left: (\x14\x00)", &p).line.to_plain(),
                format!("Time left: ({expected})")
            );
        }
        assert_eq!(compose(b"Next: \x0a\x01", &p).line.to_plain(), "Next: 0");
    }

    /// Entries 706, 758 and 782 as the install holds them. A name that the
    /// caller does not supply keeps the line back.
    #[test]
    fn reward_and_condition_tags_name_their_resource() {
        let line = |entry: &[u8], names: &[Option<&'static str>]| {
            let mut p = SysMesParams::default();
            p.names[..names.len()].copy_from_slice(names);
            let composed = compose(entry, &p);
            composed.fully_rendered.then_some(composed.line)
        };
        let reward = b"\x1fyYou have obtained \x01\x05E\x82\x80\x80\x80 as a special reward!";
        let composed = line(reward, &[Some("a moghancement: fire")]).expect("rendered");
        assert_eq!(
            composed.to_plain(),
            "You have obtained a moghancement: fire as a special reward!"
        );
        assert_eq!(composed.lines[0][1].kind, SpanKind::KeyItem);
        assert_eq!(line(reward, &[]), None);

        let obtained = b"Obtained key item: \x01\x05B\x82\x81\x80\x80.";
        assert_eq!(
            line(obtained, &[None, Some("Zeruhn report")])
                .expect("rendered")
                .to_plain(),
            "Obtained key item: Zeruhn report."
        );
        let condition = b"It has changed to \x01\x05\x8a\x82\x80\x80\x80!";
        assert_eq!(
            line(condition, &[Some("Craft on Darksday")])
                .expect("rendered")
                .to_plain(),
            "It has changed to Craft on Darksday!"
        );
    }

    /// Entry 704 as the install holds it: text, quote pair around a kind 0x41
    /// tag on parameter 0. Reference frames ro13.png and rbp1.png draw the
    /// curly quotes and colour the name.
    #[test]
    fn a_roe_objective_name_keeps_its_quote_pair() {
        let entry = b"You have undertaken \x87\xB2\x01\x05A\x82\x80\x80\x80.\x87\xB3";
        let mut p = SysMesParams::default();
        p.names[0] = Some("First Step Forward");
        let composed = compose(entry, &p);
        assert!(composed.fully_rendered);
        assert_eq!(
            composed.resources,
            vec![MesBasicResourceRef {
                kind: MesBasicResource::RoeObjective,
                slot: 0
            }]
        );
        assert_eq!(
            composed.line.to_plain(),
            "You have undertaken \u{201C}First Step Forward.\u{201D}"
        );
        assert_eq!(
            composed.line.lines[0]
                .iter()
                .map(|span| (span.text.as_str(), span.kind))
                .collect::<Vec<_>>(),
            vec![
                ("You have undertaken \u{201C}", SpanKind::Text),
                ("First Step Forward", SpanKind::Objective),
                (".\u{201D}", SpanKind::Text),
            ]
        );
    }

    #[test]
    fn an_item_tag_becomes_its_own_span() {
        // `01 05 27 82 80 80 80` — item name from parameter 0.
        let entry = b"\x1fyYou obtain \x01\x01\x01 \x01\x05'\x82\x80\x80\x80.";
        let mut p = SysMesParams::default();
        p.items[0] = Some("lizard tail");
        let composed = compose(entry, &p);
        assert_eq!(
            composed.item_slots,
            vec![0],
            "the entry reports which parameter slot its item tag reads"
        );
        let line = composed.line;
        assert_eq!(line.lines.len(), 1);
        assert_eq!(
            line.lines[0],
            vec![
                Span {
                    text: "You obtain a ".into(),
                    kind: SpanKind::Text
                },
                Span {
                    text: "lizard tail".into(),
                    kind: SpanKind::Item
                },
                Span {
                    text: ".".into(),
                    kind: SpanKind::Text
                },
            ],
            "the item name must be isolated so it can take retail's green"
        );
    }

    #[test]
    fn article_looks_ahead_to_the_item_it_introduces() {
        let entry = b"You find \x01\x01\x01 \x01\x05'\x82\x80\x80\x80.";
        let mut p = SysMesParams::default();
        p.items[0] = Some("ingot");
        assert_eq!(compose(entry, &p).line.to_plain(), "You find an ingot.");
    }

    #[test]
    fn the_article_alternative_drops_for_a_named_entity() {
        let entry = b"on \x7f\x88\x01[the /]\x01\x01\x11.";
        let mut p = SysMesParams {
            target_name: Some("Leaping Lizzy"),
            target_article: false,
            ..Default::default()
        };
        assert_eq!(compose(entry, &p).line.to_plain(), "on Leaping Lizzy.");
        p.target_article = true;
        p.target_name = Some("Rock Lizard");
        assert_eq!(compose(entry, &p).line.to_plain(), "on the Rock Lizard.");
    }

    #[test]
    fn his_her_follows_the_gender_of_the_actor_or_the_target() {
        let entry = b"\x7f\x90[his/her] shield, \x7f\x91[his/her] blade.";
        let p = SysMesParams {
            target_female: true,
            ..Default::default()
        };
        assert_eq!(compose(entry, &p).line.to_plain(), "his shield, her blade.");
    }

    #[test]
    fn a_counted_item_takes_its_article_for_one_and_its_plural_for_more() {
        let entry = b"You buy \x01\x05\x04\x82\x81\x80\x80 \x01\x09\x2a\x82\x81\x80\x80\x82\x80\x80\x80 from the shop.";
        let mut p = SysMesParams::default();
        p.items[0] = Some("antidote");
        p.item_plurals[0] = Some("antidotes");
        p.item_articles[0] = Some("an");
        p.b_numbers[1] = 1;
        let one = compose(entry, &p).line;
        assert_eq!(one.to_plain(), "You buy an antidote from the shop.");
        assert_eq!(one.lines[0][1].kind, SpanKind::Item);
        p.b_numbers[1] = 2;
        assert_eq!(
            compose(entry, &p).line.to_plain(),
            "You buy 2 antidotes from the shop."
        );
    }

    #[test]
    fn a_plural_item_kind_falls_back_to_the_singular_name() {
        let entry = b"any \x01\x05\x28\x82\x80\x80\x80.";
        let mut p = SysMesParams::default();
        p.items[0] = Some("bunch of gysahl greens");
        assert_eq!(
            compose(entry, &p).line.to_plain(),
            "any bunch of gysahl greens."
        );
        p.item_plurals[0] = Some("bunches of gysahl greens");
        assert_eq!(
            compose(entry, &p).line.to_plain(),
            "any bunches of gysahl greens."
        );
    }

    #[test]
    fn plural_alternative_follows_its_numeric_parameter() {
        let entry = b"\x12\x00 \x7f\x86\x00[second/seconds] left";
        let mut p = SysMesParams::default();
        p.b_numbers[0] = 1;
        assert_eq!(compose(entry, &p).line.to_plain(), "1 second left");
        p.b_numbers[0] = 9;
        assert_eq!(compose(entry, &p).line.to_plain(), "9 seconds left");
    }

    #[test]
    fn a_newline_starts_a_second_log_line() {
        let entry = b"\x1f{first\x07second";
        let line = compose(entry, &SysMesParams::default()).line;
        assert_eq!(line.lines, vec![spans("first"), spans("second")]);
        assert_eq!(line.to_plain(), "first\nsecond");
    }

    #[test]
    fn capitalize_code_uppercases_the_next_substitution() {
        let entry = b"\x7f\x80\x01\x01\x05&\x82\x80\x80\x80 lost.";
        let mut p = SysMesParams::default();
        p.items[0] = Some("lizard tail");
        assert_eq!(compose(entry, &p).line.to_plain(), "Lizard tail lost.");
    }

    #[test]
    fn gil_slot_renders_with_its_unit() {
        let entry = b"\x1f\x7f\x1c\x00 obtains \x7f\xb4\x00.";
        let mut p = SysMesParams::default();
        p.strings[0] = Some("Daisy");
        p.b_numbers[0] = 1_200;
        let line = compose(entry, &p).line;
        assert_eq!(line.log_mode, Some(0x7f));
        assert_eq!(line.to_plain(), "Daisy obtains 1,200 gil.");
    }

    #[test]
    fn a_merit_category_renders_only_with_its_name() {
        let entry = b"Your \x7f\xb0\x00 modification has risen to level \x12\x01.";
        let mut p = SysMesParams::default();
        p.b_numbers[0] = 0x20;
        p.b_numbers[1] = 1;
        assert!(!compose(entry, &p).fully_rendered);
        p.merit_names[0] = Some("Max HP");
        let composed = compose(entry, &p);
        assert!(composed.fully_rendered);
        assert_eq!(
            composed.line.to_plain(),
            "Your Max HP modification has risen to level 1."
        );
    }

    /// Entry 100's shape: `[The /]<caster> [uses/use] <ability>.`
    #[test]
    fn a_battle_entry_names_both_entities_and_its_resource() {
        let entry = b"\x7f\x88\x00[The /]\x01\x01\x10 \x7f\x87\x00[uses/use] \x7f\x8f\x00 on \x7f\x88\x01[the /]\x01\x01\x11.\x7f1\x00\x07";
        let mut names = [None; PARAM_SLOTS];
        names[0] = Some("Boost");
        let params = SysMesParams {
            names,
            caster_name: Some("Daisy"),
            caster_article: false,
            target_name: Some("Rock Lizard"),
            target_article: true,
            ..Default::default()
        };
        let composed = compose(entry, &params);
        assert!(composed.fully_rendered);
        assert_eq!(
            composed.line.to_plain(),
            "Daisy uses Boost on the Rock Lizard."
        );
        assert_eq!(
            composed.resources,
            vec![MesBasicResourceRef {
                kind: MesBasicResource::JobAbility,
                slot: 0,
            }]
        );
    }

    /// The `[the /]` alternative sits ahead of the slot it qualifies, and an
    /// entry may qualify either entity, so it follows the next name slot.
    #[test]
    fn the_article_alternative_follows_the_entity_it_introduces() {
        let entry = b"\x7f\x88\x01[The /]\x01\x01\x11 hits \x7f\x88\x00[the /]\x01\x01\x10.";
        let params = SysMesParams {
            caster_name: Some("Daisy"),
            caster_article: false,
            target_name: Some("Rock Lizard"),
            target_article: true,
            ..Default::default()
        };
        assert_eq!(
            compose(entry, &params).line.to_plain(),
            "The Rock Lizard hits Daisy."
        );
    }

    #[test]
    fn a_verb_agrees_with_the_entity_its_code_names() {
        let entry =
            b"\x01\x01\x10 \x7f\x87\x00[hits/hit] \x01\x01\x11. It \x7f\x87\x01[falls/fall].";
        let line = |caster_plural, target_plural| {
            let params = SysMesParams {
                caster_name: Some("Gears"),
                target_name: Some("Hares"),
                caster_plural,
                target_plural,
                ..Default::default()
            };
            compose(entry, &params).line.to_plain()
        };
        assert_eq!(line(false, false), "Gears hits Hares. It falls.");
        assert_eq!(line(true, false), "Gears hit Hares. It falls.");
        assert_eq!(line(false, true), "Gears hits Hares. It fall.");
    }

    #[test]
    fn resource_codes_report_their_slot_and_table() {
        let cases: [(&[u8], MesBasicResource); 4] = [
            (b"\x05\x02", MesBasicResource::CombatSkill),
            (b"\x10\x02", MesBasicResource::Spell),
            (b"\x16\x02", MesBasicResource::WeaponSkill),
            (b"\x7f\x8f\x02", MesBasicResource::JobAbility),
        ];
        for (entry, kind) in cases {
            let mut names = [None; PARAM_SLOTS];
            names[2] = Some("Combo");
            let params = SysMesParams {
                names,
                ..Default::default()
            };
            let composed = compose(entry, &params);
            assert_eq!(composed.line.to_plain(), "Combo");
            assert_eq!(
                composed.resources,
                vec![MesBasicResourceRef { kind, slot: 2 }],
                "entry {entry:?}"
            );
        }
    }

    /// A table of the result words, with the trailing spaces as installed.
    fn result_words() -> ResultWordDat {
        let mut entries: Vec<&[u8]> = vec![b"dummy\0".as_slice(); RESULT_WORD_BANK_LEN + 1];
        entries[..4].copy_from_slice(&[b"Cover! \0", b"Resist! \0", b"Burst! \0", b"Break!\0"]);
        entries[RESULT_WORD_BANK_LEN] = b"Fire\0";
        ResultWordDat::parse(&crate::dmsg::tests::synth(&entries)).expect("word table")
    }

    #[test]
    fn result_words_print_one_word_for_each_set_bit() {
        let words = result_words();
        let line = |entry: &[u8], bits: i64| {
            let mut params = SysMesParams {
                target_name: Some("Hare"),
                result_words: Some(&words),
                ..Default::default()
            };
            params.b_numbers[RESULT_WORD_PARAM] = bits;
            compose(entry, &params).line.to_plain()
        };
        let entry = b"You cast.\x07\x7f\x84\x00\x01\x01\x11 falls.";
        assert_eq!(line(entry, 0), "You cast.\nHare falls.");
        assert_eq!(line(entry, 0b10), "You cast.\nResist! Hare falls.");
        assert_eq!(line(entry, 0b11), "You cast.\nCover!  Resist! Hare falls.");
        assert_eq!(line(entry, 0b1000), "You cast.\nBreak!Hare falls.");
        assert_eq!(line(b"\x7f\x84\x01.", 1), "Fire.");
        assert_eq!(
            line(b"\x7f\x80\x02\x7f\x84\x00\x01\x01\x11", 1),
            "Cover! HARE"
        );
    }

    #[test]
    fn result_words_print_nothing_without_their_table() {
        let mut params = SysMesParams::default();
        params.b_numbers[RESULT_WORD_PARAM] = 0b10;
        let composed = compose(b"\x7f\x84\x00Done.", &params);
        assert!(composed.fully_rendered);
        assert_eq!(composed.line.to_plain(), "Done.");
    }

    /// `01 05 13 82 81 80 80` — status effect from parameter 1.
    #[test]
    fn a_status_tag_asks_for_the_effect_name() {
        let entry = b"gains the effect of \x01\x05\x13\x82\x81\x80\x80.";
        let mut names = [None; PARAM_SLOTS];
        names[1] = Some("Protect");
        let params = SysMesParams {
            names,
            ..Default::default()
        };
        let composed = compose(entry, &params);
        assert_eq!(composed.line.to_plain(), "gains the effect of Protect.");
        assert_eq!(
            composed.resources,
            vec![MesBasicResourceRef {
                kind: MesBasicResource::StatusEffect,
                slot: 1,
            }]
        );
    }

    #[test]
    fn tenths_render_with_one_decimal_place() {
        let entry = b"rises \x7f\x9b\x01 points.";
        let mut params = SysMesParams::default();
        params.b_numbers[1] = 15;
        assert_eq!(compose(entry, &params).line.to_plain(), "rises 1.5 points.");
        params.b_numbers[1] = 3;
        assert_eq!(compose(entry, &params).line.to_plain(), "rises 0.3 points.");
    }

    /// A code the composer does not know leaves a hole, so the entry must say
    /// so rather than hand back text a caller would print: the merit-name code
    /// (no parameter array here) and an unresolved resource — AUTO_JOB_ABILITY
    /// with a missing parameter — are the same failure from the caller's side.
    #[test]
    fn an_unknown_code_clears_fully_rendered() {
        let known = b"plain text";
        assert!(compose(known, &SysMesParams::default()).fully_rendered);
        let merit = b"Your \x7f\xb0\x00 rose.";
        assert!(!compose(merit, &SysMesParams::default()).fully_rendered);
        let job_point = b"Your \x7f\xb1\x00 rose.";
        assert!(!compose(job_point, &SysMesParams::default()).fully_rendered);
        let unresolved = b"\x7f\x8f\x00";
        assert!(!compose(unresolved, &SysMesParams::default()).fully_rendered);
    }

    #[test]
    fn the_terminator_stops_composition() {
        let entry = b"done.\x7f1\x00\x07trailing";
        assert_eq!(
            compose(entry, &SysMesParams::default()).line.to_plain(),
            "done."
        );
    }

    #[test]
    fn missing_parameters_render_empty_rather_than_panicking() {
        let entry = b"\x1fy\x1c\x07 finds \x01\x05'\x82\x87\x80\x80 at \x0a\x07.";
        let line = compose(entry, &SysMesParams::default()).line;
        assert_eq!(line.to_plain(), " finds  at 0.");
    }

    /// The reference gain, wear-off and "is no longer" lines name these forms
    /// (kuluu-next-f6s0.35.1 paired trials). Self-skips without game files.
    #[test]
    fn install_status_names_keep_the_table_case_and_adjectives() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Some(names) = StatusNameDat::open(&root) else {
            eprintln!("SKIP (real-DAT guard): status name table {STATUS_NAME_FILE_ID} not read");
            return;
        };
        let cases: [(u16, &str, &str); 12] = [
            (3, "poison", "poisoned"),
            (10, "stun", "stunned"),
            (12, "weight", "weighed down"),
            (13, "slow", "slowed"),
            (16, "amnesia", "amnesic"),
            (28, "terror", "terrorized"),
            (40, "Protect", "Protect"),
            (41, "Shell", "Shell"),
            (42, "Regen", "regenerating"),
            (177, "encumbrance", "encumbered"),
            (251, "Food", "Food"),
            (259, "encumbrance", "encumbered"),
        ];
        for (id, noun, adjective) in cases {
            assert_eq!(names.noun(id).as_deref(), Some(noun), "noun {id}");
            assert_eq!(
                names.adjective(id).as_deref(),
                Some(adjective),
                "adjective {id}"
            );
        }
        for marker_row in [24, 232, 244, 255, 372, 640, 1023, 4096] {
            assert_eq!(names.noun(marker_row), None, "row {marker_row}");
        }
    }

    #[test]
    fn status_names_reject_a_table_without_the_paralysis_row() {
        assert!(StatusNameDat::parse(b"d_msg\0\0\0").is_none());
        assert!(StatusNameDat::parse(b"XISTRING").is_none());
    }

    /// `7F 80 <mode>`: mode 1 upper-cases the first character only, 2 all
    /// characters, 3 lower-cases all, and 4 alternates starting upper. Any
    /// other mode copies the next substitution unchanged.
    #[test]
    fn case_modes_apply_to_the_next_substitution() {
        let mut p = SysMesParams::default();
        p.strings[0] = Some("aLl MiXeD wOrD");
        let cases: [(u8, &str); 6] = [
            (1, "ALl MiXeD wOrD"),
            (2, "ALL MIXED WORD"),
            (3, "all mixed word"),
            (4, "AlL MiXeD WoRd"),
            (0, "aLl MiXeD wOrD"),
            (5, "aLl MiXeD wOrD"),
        ];
        for (mode, want) in cases {
            let entry = [CC_AUTO, AUTO_CAPITALIZE, mode, CC_TEXT_PARAM, 0];
            assert_eq!(compose(&entry, &p).line.to_plain(), want, "mode {mode}");
        }
    }

    /// `7F 95` and `7F 96` print event parameter `E[p]` as `$` plus hex and
    /// `%` plus binary; `7F 97` prints battle parameter `B[p]` as `$` plus
    /// hex. The digits are lower-case with no padding.
    #[test]
    fn hex_and_binary_codes_read_their_arrays() {
        let mut p = SysMesParams::default();
        p.e_numbers[0] = 0x1f;
        p.b_numbers[0] = 0xab;
        p.e_numbers[1] = 5;
        p.b_numbers[1] = 5;
        assert_eq!(
            compose(&[CC_AUTO, AUTO_HEX_E, 0], &p).line.to_plain(),
            "$1f"
        );
        assert_eq!(
            compose(&[CC_AUTO, AUTO_BINARY_E, 1], &p).line.to_plain(),
            "%101"
        );
        assert_eq!(
            compose(&[CC_AUTO, AUTO_HEX_B, 0], &p).line.to_plain(),
            "$ab"
        );
        // Each code reads only its own array.
        let only_b = SysMesParams {
            b_numbers: p.b_numbers,
            ..Default::default()
        };
        assert_eq!(
            compose(&[CC_AUTO, AUTO_HEX_E, 0], &only_b).line.to_plain(),
            "$0"
        );
        let only_e = SysMesParams {
            e_numbers: p.e_numbers,
            ..Default::default()
        };
        assert_eq!(
            compose(&[CC_AUTO, AUTO_HEX_B, 0], &only_e).line.to_plain(),
            "$0"
        );
    }

    /// First-level code `0x0C` picks the `E[p]`-th branch of `[a/b]`.
    #[test]
    fn alternative_index_code_reads_the_event_array() {
        let entry = b"in \x0a\x00 \x0c\x01[minute/hour]\x7f\x92\x00[/s].";
        let p = SysMesParams {
            e_numbers: [5, 0, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        assert_eq!(compose(entry, &p).line.to_plain(), "in 5 minutes.");
        let p = SysMesParams {
            e_numbers: [1, 1, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        assert_eq!(compose(entry, &p).line.to_plain(), "in 1 hour.");
        let p = SysMesParams {
            e_numbers: [1, 2, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        assert_eq!(compose(entry, &p).line.to_plain(), "in 1 .");
    }

    /// Basic message 740 reads `B[0]` and `B[1]` as hex around the target
    /// name.
    #[test]
    fn basic_message_740_prints_battle_parameters_in_hex() {
        let entry = b"\x01\x01\x11:< \x7f\x97\x00/\x7f\x97\x01 >\x7f1\x00\x07";
        let p = SysMesParams {
            b_numbers: [255, 16, 0, 0, 0, 0, 0, 0],
            target_name: Some("Chest"),
            ..Default::default()
        };
        assert_eq!(compose(entry, &p).line.to_plain(), "Chest:< $ff/$10 >");
    }

    /// The `E`-only and `B`-only codes pick their own array: `7F 92` reads
    /// `E[p]` while `7F 86` reads `B[p]`, and first-level `0x0A` reads `E[p]`
    /// while `0x12` reads `B[p]`.
    #[test]
    fn plural_codes_and_number_codes_select_their_array() {
        let entry = b"\x0a\x00 \x12\x00 \x7f\x86\x00[one/ones] \x7f\x92\x00[/s]";
        let p = SysMesParams {
            b_numbers: [2, 0, 0, 0, 0, 0, 0, 0],
            e_numbers: [7, 0, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        assert_eq!(compose(entry, &p).line.to_plain(), "7 2 ones s");
        let p = SysMesParams {
            b_numbers: [1, 0, 0, 0, 0, 0, 0, 0],
            e_numbers: [1, 0, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        assert_eq!(compose(entry, &p).line.to_plain(), "1 1 one ");
    }

    /// `7F 94` and `7F 98`..`7F 9A` print `E[p]` with two to five digits.
    #[test]
    fn padded_number_codes_read_the_event_array() {
        let p = SysMesParams {
            e_numbers: [7, 0, 0, 0, 0, 0, 0, 0],
            ..Default::default()
        };
        for (kind, want) in [
            (AUTO_PADDED_NUM, "07"),
            (AUTO_PADDED_NUM3, "007"),
            (AUTO_PADDED_NUM4, "0007"),
            (AUTO_PADDED_NUM5, "00007"),
        ] {
            assert_eq!(
                compose(&[CC_AUTO, kind, 0], &p).line.to_plain(),
                want,
                "kind {kind:#x}"
            );
        }
    }
}
