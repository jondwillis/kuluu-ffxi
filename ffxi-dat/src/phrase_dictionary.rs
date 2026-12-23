//! The English auto-translate dictionary (`ROM/168/25.DAT`): consecutive
//! groups, each a 76-byte header (4-byte key, 32-byte bracketed label, 32-byte
//! plain name, entry count, payload length) and its entries (4-byte key,
//! length, NUL-ended text). An entry `@A68`, `@J6`, `@C2B` or `@Y223` is a
//! hexadecimal index into the area, job, spell or ability name table.
//! Layout and operands: docs/feature-census-phrase-dictionary.json.

use crate::archive::DatRoot;
use crate::command_text::COMMAND_NAMES_FILE_ID;
use crate::le_read::read_u32_le;
use crate::menu_text::{MenuTextTable, JOB_NAME_FILE_ID};
use crate::spell_catalog::SPELL_NAMES_FILE_ID;
use crate::zone_short_names::read_area_names;

pub const PHRASE_DICTIONARY_FILE_ID: u32 = 55665;

const GROUP_HEADER_LEN: usize = 76;
const GROUP_NAME_AT: usize = 36;
const GROUP_NAME_LEN: usize = 32;
const GROUP_COUNT_AT: usize = 68;
const GROUP_PAYLOAD_AT: usize = 72;
const ENTRY_PREFIX_LEN: usize = 5;
/// The key byte that names the group, and the one that numbers its entry.
const KEY_GROUP: usize = 2;
const KEY_INDEX: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhraseGroup {
    pub id: u8,
    pub name: String,
    pub entries: Vec<Phrase>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phrase {
    pub index: u8,
    pub text: String,
}

/// The groups of a dictionary file, operands unresolved. `None` when a group
/// or an entry runs past its declared length.
pub fn parse(bytes: &[u8]) -> Option<Vec<PhraseGroup>> {
    let mut groups = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let header = bytes.get(at..at + GROUP_HEADER_LEN)?;
        let name = &header[GROUP_NAME_AT..GROUP_NAME_AT + GROUP_NAME_LEN];
        let count = read_u32_le(header, GROUP_COUNT_AT)?;
        let payload = read_u32_le(header, GROUP_PAYLOAD_AT)? as usize;
        at += GROUP_HEADER_LEN;
        let body = bytes.get(at..at.checked_add(payload)?)?;
        at += payload;
        let mut entries = Vec::new();
        let mut offset = 0;
        for _ in 0..count {
            let prefix = body.get(offset..offset + ENTRY_PREFIX_LEN)?;
            offset += ENTRY_PREFIX_LEN;
            let len = usize::from(prefix[ENTRY_PREFIX_LEN - 1]);
            let text = body.get(offset..offset + len)?;
            offset += len;
            entries.push(Phrase {
                index: prefix[KEY_INDEX],
                text: c_string(text),
            });
        }
        groups.push(PhraseGroup {
            id: header[KEY_GROUP],
            name: c_string(name),
            entries,
        });
    }
    Some(groups)
}

fn c_string(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// The installed dictionary with its operands replaced by the install's names.
/// Entries with no text are left out. `None` when the file is missing or does
/// not parse.
pub fn open(root: &DatRoot) -> Option<Vec<PhraseGroup>> {
    let location = root.resolve(PHRASE_DICTIONARY_FILE_ID).ok()?;
    let mut groups = parse(&std::fs::read(location.path_under(root)).ok()?)?;
    let areas = read_area_names(root);
    let jobs = MenuTextTable::open_from_root(root, JOB_NAME_FILE_ID);
    let spells = MenuTextTable::open_from_root(root, SPELL_NAMES_FILE_ID);
    let abilities = MenuTextTable::open_from_root(root, COMMAND_NAMES_FILE_ID);
    for group in &mut groups {
        group.entries.retain_mut(|entry| {
            if let Some((table, ordinal)) = operand(&entry.text) {
                let name = match table {
                    'A' => areas.get(usize::from(ordinal)).map(String::as_str),
                    'J' => jobs.get(ordinal),
                    'C' => spells.get(ordinal),
                    'Y' => abilities.get(ordinal),
                    _ => None,
                };
                entry.text = name.unwrap_or_default().to_owned();
            }
            !entry.text.trim().is_empty()
        });
    }
    Some(groups)
}

fn operand(text: &str) -> Option<(char, u16)> {
    let mut chars = text.strip_prefix('@')?.chars();
    let table = chars.next()?;
    Some((table, u16::from_str_radix(chars.as_str(), 16).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_installed_dictionary_has_the_observed_categories() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        if !crate::menu_text::MENU_TEXT_CLIENTS.contains(&root.profile().name()) {
            return;
        }
        let groups = open(&root).expect("dictionary");
        assert_eq!(groups.len(), 42);
        assert_eq!(groups[0].name, "Greetings");
        assert_eq!(groups[0].entries.len(), 20);
        assert_eq!(groups[1].entries.len(), 12);
        let thief = &groups[15].entries[0];
        assert_eq!(
            (groups[15].name.as_str(), thief.text.as_str()),
            ("Jobs", "Thief")
        );
        assert_eq!(groups[41].name, "Job Abilities2");
    }
}
