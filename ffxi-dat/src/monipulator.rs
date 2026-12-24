//! The monipulator species records (item DAT `ROM/288/67.DAT`): each species'
//! name and the monster skills it learns, with the species level of each.

use crate::chunk::walk;
use crate::client_profile::ITEM_BYTE_SHIFT;
use crate::item_dat::ITEM_DAT_MONIPULATOR;
use crate::le_read::{read_u16_le, read_u32_le};

/// Item id of species 0.
const BASE_ITEM_ID: u32 = 0xF000;
const RECORD_BYTES: usize = 0x1400;
const NAME_OFFSET: usize = 0x08;
const NAME_BYTES: usize = 32;
const SKILLS_OFFSET: usize = 0x34;
const SKILL_SLOTS: usize = 16;
/// A slot is a skill id word, a level byte and a byte whose meaning is not
/// established. An id of 0 is an unused slot.
const SKILL_SLOT_BYTES: usize = 4;

/// VTABLE/FTABLE file id of the DAT that holds the species list order
/// (`ROM/118/114.DAT`, game 30261102_0).
pub const SPECIES_ORDER_FILE_ID: u32 = 81;
const ORDER_CHUNK: [u8; 4] = *b"mon_";
const ORDER_PAYLOAD_OFFSET: usize = 0x30;
const ORDER_ENTRIES: usize = 512;
/// Species codes from here on are variants; code `VARIANT_BASE + n` is variant n.
pub const VARIANT_BASE: u16 = 0x100;

/// The species codes in list order, each variant after its base species.
/// Empty entries are dropped. `None` when the DAT holds no order table.
pub fn parse_species_order(dat: &[u8]) -> Option<Vec<u16>> {
    let chunk = walk(dat)
        .filter_map(Result::ok)
        .find(|chunk| chunk.name == ORDER_CHUNK)?;
    let table = chunk
        .data
        .get(ORDER_PAYLOAD_OFFSET..ORDER_PAYLOAD_OFFSET + ORDER_ENTRIES * 2)?;
    Some(
        table
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .filter(|&code| code != 0)
            .collect(),
    )
}

pub fn open_species_order(root: &crate::DatRoot) -> Option<Vec<u16>> {
    let path = root.resolve(SPECIES_ORDER_FILE_ID).ok()?.path_under(root);
    parse_species_order(&std::fs::read(path).ok()?)
}

/// The descriptor words of Naming are a table in this client module, not a DAT.
const NAME_WORD_MODULE: &str = "FFXiMain.dll";
/// Words 1..=248; word 0 is the blank choice.
pub const NAME_WORDS: usize = 248;
const NAME_WORD_BYTES: usize = 16;
/// The NUL-padded first two words, which locate the table without an address.
const NAME_WORD_ANCHOR: &[u8; NAME_WORD_BYTES * 2] =
    b"Abashed\0\0\0\0\0\0\0\0\0Abdicant\0\0\0\0\0\0\0\0";

/// The descriptor words indexed by their c2s 0x102 value, so entry 0 is empty.
/// `None` when `module` holds no whole table.
pub fn parse_name_words(module: &[u8]) -> Option<Vec<String>> {
    let start = module
        .windows(NAME_WORD_ANCHOR.len())
        .position(|window| window == NAME_WORD_ANCHOR)?;
    let table = module.get(start..start + NAME_WORDS * NAME_WORD_BYTES)?;
    let words = table.chunks_exact(NAME_WORD_BYTES).map(|entry| {
        let word = entry.split(|&byte| byte == 0).next().unwrap_or_default();
        String::from_utf8_lossy(word).into_owned()
    });
    Some(std::iter::once(String::new()).chain(words).collect())
}

pub fn open_name_words(root: &crate::DatRoot) -> Option<Vec<String>> {
    parse_name_words(&std::fs::read(root.root().join(NAME_WORD_MODULE)).ok()?)
}

fn name_word(words: &[String], index: u8) -> Option<&str> {
    words
        .get(usize::from(index))
        .map(String::as_str)
        .filter(|word| !word.is_empty())
}

/// The nameplate of a monipulator: the chosen words, then the species.
pub fn monster_name(words: &[String], picks: [u8; 2], species: &str) -> String {
    let mut name = String::new();
    for word in picks.into_iter().filter_map(|pick| name_word(words, pick)) {
        name.push_str(word);
        name.push(' ');
    }
    name.push_str(species);
    name
}

/// The status panel's form of [`monster_name`]: each word as its initial.
pub fn monster_short_name(words: &[String], picks: [u8; 2], species: &str) -> String {
    let mut name = String::new();
    for word in picks.into_iter().filter_map(|pick| name_word(words, pick)) {
        name.extend(word.chars().next());
        name.push('.');
    }
    name.push_str(species);
    name
}

/// One monster skill of a species.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonsterSkill {
    /// The mob skill id, as the battle action packet names it.
    pub id: u16,
    pub level: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonipulatorSpecies {
    pub name: String,
    pub skills: Vec<MonsterSkill>,
}

#[derive(Debug, Default)]
pub struct MonipulatorTable {
    bytes: Vec<u8>,
}

impl MonipulatorTable {
    pub fn open(root: &crate::DatRoot) -> Option<Self> {
        let path = root.resolve(ITEM_DAT_MONIPULATOR).ok()?.path_under(root);
        Some(Self::parse(std::fs::read(path).ok()?))
    }

    /// `bytes` is the whole DAT, still byte-rotated.
    pub fn parse(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }

    /// The record of `species`, or `None` past the table or for an empty slot.
    pub fn species(&self, species: u16) -> Option<MonipulatorSpecies> {
        let start = usize::from(species).checked_mul(RECORD_BYTES)?;
        let record: Vec<u8> = self
            .bytes
            .get(start..start.checked_add(RECORD_BYTES)?)?
            .iter()
            .map(|byte| byte.rotate_right(ITEM_BYTE_SHIFT))
            .collect();
        if read_u32_le(&record, 0)? != BASE_ITEM_ID + u32::from(species) {
            return None;
        }
        let name = record.get(NAME_OFFSET..NAME_OFFSET + NAME_BYTES)?;
        let name = name.split(|&byte| byte == 0).next()?;
        if name.is_empty() {
            return None;
        }
        let skills = (0..SKILL_SLOTS)
            .filter_map(|slot| {
                let at = SKILLS_OFFSET + slot * SKILL_SLOT_BYTES;
                let id = read_u16_le(&record, at)?;
                let level = *record.get(at + 2)?;
                (id != 0).then_some(MonsterSkill { id, level })
            })
            .collect();
        Some(MonipulatorSpecies {
            name: String::from_utf8_lossy(name).into_owned(),
            skills,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_gives_its_name_and_skips_unused_skill_slots() {
        let mut record = vec![0u8; RECORD_BYTES * 2];
        let second = &mut record[RECORD_BYTES..];
        second[..4].copy_from_slice(&(BASE_ITEM_ID + 1).to_le_bytes());
        second[NAME_OFFSET..NAME_OFFSET + 6].copy_from_slice(b"Rabbit");
        second[SKILLS_OFFSET..SKILLS_OFFSET + 12]
            .copy_from_slice(&[1, 1, 1, 0xff, 0, 0, 0, 0, 2, 1, 10, 0xff]);
        for byte in &mut record {
            *byte = byte.rotate_left(ITEM_BYTE_SHIFT);
        }
        let table = MonipulatorTable::parse(record);
        let rabbit = table.species(1).expect("species 1");
        assert_eq!(rabbit.name, "Rabbit");
        assert_eq!(
            rabbit.skills,
            [
                MonsterSkill { id: 257, level: 1 },
                MonsterSkill { id: 258, level: 10 }
            ]
        );
        assert_eq!(table.species(0), None);
        assert_eq!(table.species(2), None);
    }

    #[test]
    fn the_name_words_are_indexed_from_a_blank_entry() {
        let mut module = vec![0x13u8; 40];
        let at = module.len();
        module.extend_from_slice(NAME_WORD_ANCHOR);
        module.resize(at + NAME_WORDS * NAME_WORD_BYTES, 0);
        let last = at + (NAME_WORDS - 1) * NAME_WORD_BYTES;
        module[last..last + 7].copy_from_slice(b"Zymotic");
        let words = parse_name_words(&module).expect("table");
        assert_eq!(words.len(), 249);
        assert_eq!(
            (words[0].as_str(), words[1].as_str(), words[248].as_str()),
            ("", "Abashed", "Zymotic")
        );
        assert_eq!(parse_name_words(&module[..last]), None);
        assert_eq!(
            monster_name(&words, [248, 1], "Rabbit"),
            "Zymotic Abashed Rabbit"
        );
        assert_eq!(monster_name(&words, [0, 1], "Rabbit"), "Abashed Rabbit");
        assert_eq!(monster_short_name(&words, [248, 1], "Rabbit"), "Z.A.Rabbit");
        assert_eq!(monster_short_name(&words, [0, 0], "Rabbit"), "Rabbit");
    }

    #[test]
    fn the_order_table_skips_empty_entries() {
        let mut data = vec![0u8; ORDER_PAYLOAD_OFFSET + ORDER_ENTRIES * 2];
        for (index, code) in [(1usize, 1u16), (2, 0x100), (4, 2)] {
            let at = ORDER_PAYLOAD_OFFSET + index * 2;
            data[at..at + 2].copy_from_slice(&code.to_le_bytes());
        }
        let size_units = (16 + data.len()).div_ceil(16);
        data.resize(size_units * 16 - 16, 0);
        let mut dat = ORDER_CHUNK.to_vec();
        dat.extend_from_slice(&((size_units as u32) << 7 | 4).to_le_bytes());
        dat.extend_from_slice(&[0; 8]);
        dat.extend_from_slice(&data);
        assert_eq!(parse_species_order(&dat), Some(vec![1, 0x100, 2]));
    }

    #[test]
    fn the_install_order_table_starts_with_the_rabbit_family() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let order = open_species_order(&root).expect("species order");
        assert_eq!(order[..5], [1, 0x100, 0x101, 0x102, 2]);
        assert_eq!(order.len(), 160);
    }

    #[test]
    fn the_install_table_reads_the_rabbit_skills() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let rabbit = MonipulatorTable::open(&root)
            .expect("monipulator DAT")
            .species(1)
            .expect("Rabbit");
        assert_eq!(rabbit.name, "Rabbit");
        let skills: Vec<_> = rabbit.skills.iter().map(|s| (s.id, s.level)).collect();
        assert_eq!(skills, [(257, 1), (258, 10), (259, 20), (314, 30)]);
    }
}
