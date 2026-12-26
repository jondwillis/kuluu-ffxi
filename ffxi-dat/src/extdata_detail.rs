//! Item detail text that the client builds from an item's extdata
//! (docs/extdata-detail-builders-20261202.md): the page lines and the one-line
//! summary. Strings come from the installed client's tables.

use crate::{
    augment_text::AugmentText,
    extdata_tables::{ExtdataTables, EFFECT_VALUES},
    menu_text::MenuTextTable,
    DatRoot,
};
use ffxi_proto::decode::{takes_augments, DETAIL_EXTDATA_LEN, EVOLITH_ITEM};
use ffxi_vocab::augments::format_token;

/// Token string id of the label of an empty slot.
const DASHES: u16 = 0x3FF;
/// Token string id of the value of an empty slot.
const EMPTY_VALUE: u16 = 0x3FE;
/// Shape glyphs by shape number; shape 0 has no glyph (section 2.4).
const SHAPES: [&str; 14] = [
    "", "▼", "◆", "★", "△", "□", "○", "▽", "◇", "☆", "▲", "■", "●", "◎",
];
/// Extdata kind of augmented equipment.
const KIND_AUGMENTS: u8 = 0x02;
/// Kind 2 sub-kind bit of the Evolith slots.
const SUB_KIND_EVOLITH: u8 = 0x80;
/// Kind 2 sub-kind bit of the world serial.
const SUB_KIND_SERIAL: u8 = 0x10;

/// Kind 2 sub-kind bit of the cap-15 rank layout.
const SUB_KIND_RANK15: u8 = 0x20;
/// The highest rank of the cap-15 layout.
const RANK15_CAP: u8 = 15;
/// Token string id of the first stat, STR; a stat mask's bit k is this id + k.
const FIRST_STAT: u16 = 0x0B;
/// Token string ids of the pet and automaton prefixes.
const PET_PREFIX: u16 = 0x80;
const AUTOMATON_PREFIX: u16 = 0x7FD;
/// Summary format of the cap-15 layout in the rank format table.
const RANK15_FORMAT: u16 = 0x3F;

/// VTABLE/FTABLE file id of the rank summary formats (`ROM/187/69.DAT`).
pub const RANK_FORMAT_FILE_ID: u32 = 55688;
/// VTABLE/FTABLE file id of the world names (`ROM/333/34.DAT`).
pub const WORLD_NAME_FILE_ID: u32 = 55680;

/// What one item instance adds to its detail card.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DetailText {
    /// Lines of the description page.
    pub page: Vec<String>,
    /// The summary field, without the angle brackets the card puts round it.
    pub summary: Option<String>,
}

/// The client string tables the builders read.
pub trait DetailStrings {
    /// A token format of the augment table (DAT 55692).
    fn token(&self, id: u16) -> Option<&str>;
    /// A rank summary format (DAT 55688).
    fn rank_format(&self, id: u16) -> Option<&str>;
    /// A world name (DAT 55680).
    fn world(&self, index: u16) -> Option<&str>;
}

/// The installed client's string tables.
#[derive(Debug, Default)]
pub struct DetailData {
    augments: AugmentText,
    rank_formats: MenuTextTable,
    worlds: MenuTextTable,
    tables: ExtdataTables,
}

impl DetailData {
    pub fn open(root: &DatRoot) -> Self {
        Self {
            augments: AugmentText::open(root),
            rank_formats: MenuTextTable::open_from_root(root, RANK_FORMAT_FILE_ID),
            worlds: MenuTextTable::open_from_root(root, WORLD_NAME_FILE_ID),
            tables: ExtdataTables::open(root),
        }
    }

    /// The text for one instance, or `None` when its extdata has no builder of
    /// its own. `element` draws the element icon of an element index.
    pub fn detail(
        &self,
        item_no: u16,
        item_type: u8,
        extdata: &[u8; DETAIL_EXTDATA_LEN],
        element: &dyn Fn(u8) -> String,
    ) -> Option<DetailText> {
        detail_text(&self.tables, self, item_no, item_type, extdata, element)
    }
}

impl DetailStrings for DetailData {
    fn token(&self, id: u16) -> Option<&str> {
        self.augments.format(id)
    }

    fn rank_format(&self, id: u16) -> Option<&str> {
        self.rank_formats.get(id)
    }

    fn world(&self, index: u16) -> Option<&str> {
        self.worlds.get(index)
    }
}

/// The builder an item instance selects (section 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Builder {
    EvolithItem,
    EvolithSlots,
    WorldSerial,
    Rank15,
}

fn builder(item_no: u16, item_type: u8, extdata: &[u8; DETAIL_EXTDATA_LEN]) -> Option<Builder> {
    if item_no == EVOLITH_ITEM {
        return Some(Builder::EvolithItem);
    }
    if !takes_augments(item_no, item_type) {
        return None;
    }
    let [kind, sub_kind, ..] = *extdata;
    match kind {
        KIND_AUGMENTS if sub_kind & SUB_KIND_EVOLITH != 0 => Some(Builder::EvolithSlots),
        KIND_AUGMENTS if sub_kind & SUB_KIND_SERIAL != 0 => Some(Builder::WorldSerial),
        KIND_AUGMENTS if sub_kind & SUB_KIND_RANK15 != 0 => Some(Builder::Rank15),
        _ => None,
    }
}

/// The page lines and summary of one item instance, or `None` when its
/// extdata has no builder of its own.
pub fn detail_text(
    tables: &ExtdataTables,
    strings: &dyn DetailStrings,
    item_no: u16,
    item_type: u8,
    extdata: &[u8; DETAIL_EXTDATA_LEN],
    element: &dyn Fn(u8) -> String,
) -> Option<DetailText> {
    Some(match builder(item_no, item_type, extdata)? {
        Builder::EvolithItem => evolith_item(tables, strings, extdata, element),
        Builder::EvolithSlots => evolith_slots(tables, strings, extdata, element),
        Builder::WorldSerial => world_serial(strings, extdata),
        Builder::Rank15 => rank15(tables, strings, extdata),
    })
}

fn word(extdata: &[u8; DETAIL_EXTDATA_LEN], at: usize) -> u16 {
    u16::from_le_bytes([extdata[at], extdata[at + 1]])
}

fn dword(extdata: &[u8; DETAIL_EXTDATA_LEN], at: usize) -> u32 {
    u32::from_le_bytes([
        extdata[at],
        extdata[at + 1],
        extdata[at + 2],
        extdata[at + 3],
    ])
}

/// The token string `id` printed with `value`; empty when the table lacks it.
fn token(strings: &dyn DetailStrings, id: u16, value: i32) -> String {
    strings
        .token(id)
        .map(|format| format_token(format, value))
        .unwrap_or_default()
}

/// The label and value of effect `id` at `index`.
fn effect_text(tables: &ExtdataTables, strings: &dyn DetailStrings, id: u16, index: u8) -> String {
    let Some(effect) = tables.effects.get(usize::from(id)) else {
        return String::new();
    };
    let value = effect.values[usize::from(index) % EFFECT_VALUES];
    token(strings, effect.label, 0) + &token(strings, effect.format, i32::from(value))
}

/// The element icon, shape and size of one summary record.
fn record_summary(
    shape: u8,
    element_index: u8,
    size: u8,
    element: &dyn Fn(u8) -> String,
) -> String {
    let glyph = SHAPES.get(usize::from(shape)).copied().unwrap_or_default();
    format!("{}{glyph}{}", element(element_index), u16::from(size) + 1)
}

/// The Evolith item: one record in the first dword (section 2.2).
fn evolith_item(
    tables: &ExtdataTables,
    strings: &dyn DetailStrings,
    extdata: &[u8; DETAIL_EXTDATA_LEN],
    element: &dyn Fn(u8) -> String,
) -> DetailText {
    let record = dword(extdata, 0);
    let id = (record & 0x3FF) as u16;
    let shape = (record >> 10 & 0xF) as u8;
    let element_index = (record >> 14 & 0x7) as u8;
    let size = (record >> 17 & 0xF) as u8;
    DetailText {
        page: vec![effect_text(tables, strings, id, size)],
        summary: Some(record_summary(shape, element_index, size, element)),
    }
}

/// One equipment Evolith slot (section 2.1).
struct EvolithSlot {
    effect: u16,
    value_index: u8,
    shape: u8,
    size: u8,
    element: u8,
}

/// The slots that exist, in slot order.
fn evolith_slot_records(extdata: &[u8; DETAIL_EXTDATA_LEN]) -> Vec<EvolithSlot> {
    let words = [word(extdata, 2), word(extdata, 4), word(extdata, 6)];
    let shapes = [extdata[8] & 0xF, extdata[8] >> 4, extdata[9] & 0xF];
    let sizes = [extdata[9] >> 4, extdata[10] & 0xF, extdata[10] >> 4];
    let third_element = extdata[11] >> 6 | ((words[2] >> 15) as u8) << 2;
    let elements = [extdata[11] & 0x7, extdata[11] >> 3 & 0x7, third_element];
    (0..words.len())
        .filter(|&i| shapes[i] != 0)
        .map(|i| EvolithSlot {
            effect: words[i] & 0x7FF,
            value_index: (words[i] >> 11 & 0xF) as u8,
            shape: shapes[i],
            size: sizes[i],
            element: elements[i],
        })
        .collect()
}

fn evolith_slots(
    tables: &ExtdataTables,
    strings: &dyn DetailStrings,
    extdata: &[u8; DETAIL_EXTDATA_LEN],
    element: &dyn Fn(u8) -> String,
) -> DetailText {
    let slots = evolith_slot_records(extdata);
    let page = slots
        .iter()
        .enumerate()
        .map(|(i, slot)| {
            let text = if slot.effect == 0 {
                token(strings, DASHES, 0) + &token(strings, EMPTY_VALUE, 0)
            } else {
                effect_text(tables, strings, slot.effect, slot.value_index)
            };
            format!("[{}]{text}", i + 1)
        })
        .collect();
    let summary = slots
        .iter()
        .enumerate()
        .map(|(i, slot)| {
            let record = record_summary(slot.shape, slot.element, slot.size, element);
            format!("[{}]{record}", i + 1)
        })
        .collect::<Vec<_>>()
        .join(" ");
    DetailText {
        page,
        summary: (!summary.is_empty()).then_some(summary),
    }
}

/// A numbered item of one world: no page text, only the summary (section 3).
fn world_serial(strings: &dyn DetailStrings, extdata: &[u8; DETAIL_EXTDATA_LEN]) -> DetailText {
    let world = u16::from(extdata[4].max(1));
    let serial = word(extdata, 6);
    let name = strings.world(world).unwrap_or_default();
    DetailText {
        page: Vec::new(),
        summary: Some(format!("{name} No. {serial:05}")),
    }
}

/// A rank format with its `%c` and `%d` fields filled in order.
fn fill_rank_format(format: &str, fields: &[String]) -> String {
    let mut fields = fields.iter();
    let mut out = String::new();
    let mut chars = format.chars().peekable();
    while let Some(ch) = chars.next() {
        match (ch, chars.peek()) {
            ('%', Some('c' | 'd')) => {
                chars.next();
                out.push_str(fields.next().map(String::as_str).unwrap_or_default());
            }
            ('%', Some('%')) => {
                chars.next();
                out.push('%');
            }
            _ => out.push(ch),
        }
    }
    out
}

/// The path letter of path number `path`.
fn path_letter(path: u8) -> String {
    char::from(b'A' + path).to_string()
}

/// The line tokens of one cap-15 augment code and raw value (section 4), or an
/// empty string for a code that emits nothing.
fn rank15_slot(tables: &ExtdataTables, strings: &dyn DetailStrings, code: u8, raw: u8) -> String {
    const STRING_BITS: u16 = 0x7FF;
    const STAT_MASK_BIT: u16 = 0x800;
    const NEGATE_BIT: u16 = 0x1000;
    const STAT_BITS: u16 = 0x7F;
    let Some(&entry) = tables.rank15_augments.get(usize::from(code)) else {
        return String::new();
    };
    let is_mask = entry & STAT_MASK_BIT != 0;
    let part = entry & if is_mask { STAT_BITS } else { STRING_BITS };
    if part == 0 {
        return String::new();
    }
    let mut value = i32::from(raw) + 1;
    if code % 2 == 1 && (0x02..=0x5F).contains(&code) {
        value += 256;
    }
    if entry & NEGATE_BIT != 0 {
        value = -value;
    }
    let mut text = match entry >> 14 {
        1 => token(strings, AUTOMATON_PREFIX, 0),
        2 => token(strings, PET_PREFIX, 0),
        _ => String::new(),
    };
    if is_mask {
        for bit in (0..7).filter(|bit| part & (1 << bit) != 0) {
            text += &token(strings, FIRST_STAT + bit, value);
        }
    } else {
        text += &token(strings, part, value);
    }
    text
}

/// Rank augments capped at 15: a header and three code and value pairs. A line
/// keeps the number of its slot, so an empty slot leaves a gap.
fn rank15(
    tables: &ExtdataTables,
    strings: &dyn DetailStrings,
    extdata: &[u8; DETAIL_EXTDATA_LEN],
) -> DetailText {
    let path = extdata[2] & 0x3;
    let rank = extdata[2] >> 2 & 0x1F;
    let next = if rank == RANK15_CAP {
        0
    } else {
        tables
            .rank15_rp
            .get(usize::from(rank))
            .map_or(0, |&needed| needed.saturating_sub(word(extdata, 4)))
    };
    let page = (0..3)
        .filter_map(|slot| {
            let at = 6 + slot * 2;
            let text = rank15_slot(tables, strings, extdata[at], extdata[at + 1]);
            (!text.is_empty()).then(|| format!("[{}]{text}", slot + 1))
        })
        .collect();
    let fields = [path_letter(path), rank.to_string(), next.to_string()];
    let format = strings.rank_format(RANK15_FORMAT).unwrap_or("%c/%d/%d");
    DetailText {
        page,
        summary: Some(fill_rank_format(format, &fields)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extdata_tables::EvolithEffect;

    const BRONZE_CAP: u16 = 12448;
    const ARMOR: u8 = 5;
    const EVOLITH_TYPE: u8 = 26;

    /// The strings and table entries the worked examples read.
    struct Fixture;

    impl DetailStrings for Fixture {
        fn token(&self, id: u16) -> Option<&str> {
            Some(match id {
                DASHES => "----------------",
                EMPTY_VALUE => "",
                0x400 => "Vs. beasts: ",
                0x013 => "Attack%+d ",
                0x009 => "HP%+d ",
                0x029 => "Damage taken %+d%% ",
                0x00B => "STR%+d ",
                0x00C => "DEX%+d ",
                0x00D => "VIT%+d ",
                0x00E => "AGI%+d ",
                0x00F => "INT%+d ",
                0x010 => "MND%+d ",
                0x011 => "CHR%+d ",
                PET_PREFIX => "Pet: ",
                _ => return None,
            })
        }

        fn rank_format(&self, id: u16) -> Option<&str> {
            (id == RANK15_FORMAT).then_some("Type:%c/Rank:%d/RP:%d")
        }

        fn world(&self, index: u16) -> Option<&str> {
            (index == 100).then_some("Bahamut")
        }
    }

    fn element_name(index: u8) -> String {
        [
            "{Fire}",
            "{Ice}",
            "{Wind}",
            "{Earth}",
            "{Lightning}",
            "{Water}",
            "{Light}",
            "{Dark}",
        ][usize::from(index)]
        .to_string()
    }

    fn effect(label: u16, format: u16, values: &[i8]) -> EvolithEffect {
        let mut filled = [*values.last().unwrap(); EFFECT_VALUES];
        filled[..values.len()].copy_from_slice(values);
        EvolithEffect {
            label,
            format,
            values: filled,
        }
    }

    fn tables() -> ExtdataTables {
        let mut effects = vec![effect(0, 0, &[0]); 0x136];
        effects[1] = effect(0x400, 0x013, &[4, 5, 6, 7, 8, 9, 10, 12]);
        effects[0x135] = effect(EMPTY_VALUE, 0x009, &[2, 4, 6, 9, 12, 16, 20, 25]);
        let mut rank15_rp = vec![0u16; 32];
        rank15_rp[5] = 220;
        let mut rank15_augments = vec![0u16; 256];
        rank15_augments[0x08] = 0x013;
        rank15_augments[0x99] = 0x9029;
        rank15_augments[0xCE] = 0x087F;
        ExtdataTables {
            effects,
            rank15_rp,
            rank15_augments,
        }
    }

    fn run(item_no: u16, item_type: u8, extdata: [u8; 12]) -> Option<DetailText> {
        detail_text(
            &tables(),
            &Fixture,
            item_no,
            item_type,
            &extdata,
            &element_name,
        )
    }

    #[test]
    fn the_evolith_item_shows_its_effect_and_summary() {
        let extdata = [0x01, 0x0C, 0x04, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let text = run(EVOLITH_ITEM, EVOLITH_TYPE, extdata).unwrap();
        assert_eq!(text.page, ["Vs. beasts: Attack+6 "]);
        assert_eq!(text.summary.as_deref(), Some("{Fire}★3"));
    }

    #[test]
    fn empty_evolith_slots_show_dashes_and_absent_slots_are_not_numbered() {
        let extdata = [0x02, 0x80, 0x35, 0x19, 0, 0, 0, 0, 0x52, 0x40, 0x01, 0x33];
        let text = run(BRONZE_CAP, ARMOR, extdata).unwrap();
        assert_eq!(text.page, ["[1]HP+9 ", "[2]----------------"]);
        assert_eq!(text.summary.as_deref(), Some("[1]{Earth}◆5 [2]{Light}□2"));
    }

    #[test]
    fn a_world_serial_has_a_summary_and_no_page_lines() {
        let extdata = [0x02, 0x10, 0, 0, 0x64, 0, 0x2A, 0, 0, 0, 0, 0];
        let text = run(BRONZE_CAP, ARMOR, extdata).unwrap();
        assert!(text.page.is_empty());
        assert_eq!(text.summary.as_deref(), Some("Bahamut No. 00042"));
    }

    const RANK15_R1: [u8; 12] = [0x02, 0x20, 0x15, 0, 0x64, 0, 0x08, 4, 0x99, 2, 0xCE, 1];
    const RANK15_R2: [u8; 12] = [0x02, 0x20, 0x3C, 0, 0, 0, 0x08, 4, 0, 0, 0, 0];
    const RANK15_R1_PAGE: [&str; 3] = [
        "[1]Attack+5 ",
        "[2]Pet: Damage taken -3% ",
        "[3]STR+2 DEX+2 VIT+2 AGI+2 INT+2 MND+2 CHR+2 ",
    ];

    #[test]
    fn rank15_augments_keep_their_slot_numbers_and_count_rp_to_the_next_rank() {
        let text = run(BRONZE_CAP, ARMOR, RANK15_R1).unwrap();
        assert_eq!(text.page, RANK15_R1_PAGE);
        assert_eq!(text.summary.as_deref(), Some("Type:B/Rank:5/RP:120"));
        let text = run(BRONZE_CAP, ARMOR, RANK15_R2).unwrap();
        assert_eq!(text.page, ["[1]Attack+5 "]);
        assert_eq!(text.summary.as_deref(), Some("Type:A/Rank:15/RP:0"));
        let mut third_only = RANK15_R2;
        third_only[6..].copy_from_slice(&[0, 0, 0, 0, 0x08, 4]);
        let text = run(BRONZE_CAP, ARMOR, third_only).unwrap();
        assert_eq!(text.page, ["[3]Attack+5 "]);
    }

    #[test]
    fn a_plain_augment_or_an_item_without_augments_has_no_builder() {
        let plain = [0x02, 0x00, 0x0A, 0x50, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(run(BRONZE_CAP, ARMOR, plain), None);
        let slots = [0x02, 0x80, 0x35, 0x19, 0, 0, 0, 0, 0x52, 0x40, 0x01, 0x33];
        assert_eq!(run(BRONZE_CAP, EVOLITH_TYPE, slots), None);
    }

    /// The installed tables, on the game build the spec records.
    fn installed() -> Option<DetailData> {
        let root = crate::archive::open_retail_test_install()?;
        (root.profile().name() == "retail-2026-11").then(|| DetailData::open(&root))
    }

    fn installed_text(item_no: u16, item_type: u8, extdata: [u8; 12]) -> Option<DetailText> {
        installed()?.detail(item_no, item_type, &extdata, &element_name)
    }

    #[test]
    fn installed_tables_reproduce_the_evolith_examples() {
        let item = [0x01, 0x0C, 0x04, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let slots = [0x02, 0x80, 0x35, 0x19, 0, 0, 0, 0, 0x52, 0x40, 0x01, 0x33];
        let Some(text) = installed_text(EVOLITH_ITEM, EVOLITH_TYPE, item) else {
            return;
        };
        assert_eq!(text.page, ["Vs. beasts: Attack+6 "]);
        assert_eq!(text.summary.as_deref(), Some("{Fire}★3"));
        let text = installed_text(BRONZE_CAP, ARMOR, slots).unwrap();
        assert_eq!(text.page, ["[1]HP+9 ", "[2]----------------"]);
        assert_eq!(text.summary.as_deref(), Some("[1]{Earth}◆5 [2]{Light}□2"));
    }

    #[test]
    fn installed_tables_reproduce_the_world_serial_example() {
        let extdata = [0x02, 0x10, 0, 0, 0x64, 0, 0x2A, 0, 0, 0, 0, 0];
        let Some(text) = installed_text(BRONZE_CAP, ARMOR, extdata) else {
            return;
        };
        assert!(text.page.is_empty());
        assert_eq!(text.summary.as_deref(), Some("Bahamut No. 00042"));
    }

    #[test]
    fn installed_tables_reproduce_the_rank15_examples() {
        let Some(text) = installed_text(BRONZE_CAP, ARMOR, RANK15_R1) else {
            return;
        };
        assert_eq!(text.page, RANK15_R1_PAGE);
        assert_eq!(text.summary.as_deref(), Some("Type:B/Rank:5/RP:120"));
        let text = installed_text(BRONZE_CAP, ARMOR, RANK15_R2).unwrap();
        assert_eq!(text.page, ["[1]Attack+5 "]);
        assert_eq!(text.summary.as_deref(), Some("Type:A/Rank:15/RP:0"));
    }
}
