//! The English weather names that dialog text prints for a weather id. Each
//! entry holds two forms: a noun ("dust storms") and an adjective ("dusty").
//! The weather forecaster's lines use both, for example "will be dusty with a
//! chance of sunshine."

use crate::archive::DatRoot;
use crate::key_item_text::{text, KeyItemTextError};
use crate::menu_text::parse_dmsg_entries;

/// VTABLE/FTABLE file id of the weather name table (`ROM/165/79.DAT` on the
/// horizonxi-2023 and retail-2026-09 installs, with the same text on both).
pub const WEATHER_NAME_FILE_ID: u32 = 55657;

/// Weather ids 0..=19, from "fine patches" to "darkness".
pub const WEATHER_COUNT: usize = 20;

const FIELD_NOUN: usize = 0;
const FIELD_ADJECTIVE: usize = 1;

/// The noun and adjective of each weather id.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct WeatherNames {
    entries: Vec<WeatherName>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WeatherName {
    noun: String,
    adjective: String,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum WeatherNamesError {
    #[error(transparent)]
    Dmsg(#[from] KeyItemTextError),
    #[error("weather name table has {0} entries, expected {WEATHER_COUNT}")]
    EntryCount(usize),
    #[error("weather name entry {0} lacks its noun or adjective")]
    MissingForm(usize),
}

impl WeatherNames {
    /// Parse the table. A table with another entry count, or an entry without
    /// both forms, is rejected rather than read at shifted ids.
    pub fn parse(dat_bytes: &[u8]) -> Result<Self, WeatherNamesError> {
        let raw = parse_dmsg_entries(dat_bytes)?;
        if raw.len() != WEATHER_COUNT {
            return Err(WeatherNamesError::EntryCount(raw.len()));
        }
        let entries = raw
            .iter()
            .enumerate()
            .map(|(id, entry)| {
                let noun = text(entry, FIELD_NOUN).filter(|s| !s.is_empty());
                let adjective = text(entry, FIELD_ADJECTIVE).filter(|s| !s.is_empty());
                match (noun, adjective) {
                    (Some(noun), Some(adjective)) => Ok(WeatherName { noun, adjective }),
                    _ => Err(WeatherNamesError::MissingForm(id)),
                }
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { entries })
    }

    /// A table of `(noun, adjective)` pairs indexed by weather id, for callers
    /// that test without an install.
    pub fn from_forms(forms: Vec<(String, String)>) -> Self {
        let entries = forms
            .into_iter()
            .map(|(noun, adjective)| WeatherName { noun, adjective })
            .collect();
        Self { entries }
    }

    /// The table in the install at `root`; `None` when it cannot be read or
    /// does not have the expected shape.
    pub fn open(root: &DatRoot) -> Option<Self> {
        let path = root.resolve(WEATHER_NAME_FILE_ID).ok()?.path_under(root);
        Self::parse(&std::fs::read(path).ok()?).ok()
    }

    /// The noun form, such as "sunshine" for weather id 1.
    pub fn noun(&self, weather: usize) -> Option<&str> {
        self.entries.get(weather).map(|e| e.noun.as_str())
    }

    /// The adjective form, such as "sunny" for weather id 1.
    pub fn adjective(&self, weather: usize) -> Option<&str> {
        self.entries.get(weather).map(|e| e.adjective.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_item_text::{
        ENCRYPTED_FLAG_OFFSET, ENTRY_COUNT_OFFSET, HEADER_SIZE_OFFSET, INDEX_SIZE_OFFSET, MAGIC,
        TEXT_XOR,
    };

    use crate::key_item_text::FIXTURE_HEADER_LEN;
    const STRING_PREFIX_LEN: usize = 28;

    /// An entry of string fields: count, (offset, type string) pairs, then
    /// each field's prefix and zero-ended text.
    fn entry(fields: &[&str]) -> Vec<u8> {
        let mut data = Vec::new();
        let mut offsets = Vec::new();
        let table_len = 4 + fields.len() * 8;
        for field in fields {
            offsets.push(table_len + data.len());
            data.extend([0u8; STRING_PREFIX_LEN]);
            data.extend(field.as_bytes());
            data.push(0);
            while data.len() % 4 != 0 {
                data.push(0);
            }
        }
        let mut e = Vec::new();
        e.extend((fields.len() as u32).to_le_bytes());
        for offset in offsets {
            e.extend((offset as u32).to_le_bytes());
            e.extend(0u32.to_le_bytes());
        }
        e.extend(data);
        e
    }

    fn table(entries: &[Vec<u8>]) -> Vec<u8> {
        let mut index = Vec::new();
        let mut offset = 0u32;
        for e in entries {
            index.extend(offset.to_le_bytes());
            index.extend((e.len() as u32).to_le_bytes());
            offset += e.len() as u32;
        }
        let index_size = index.len();
        let mut body = index;
        for e in entries {
            body.extend(e);
        }
        let mut out = vec![0u8; FIXTURE_HEADER_LEN];
        out[..8].copy_from_slice(MAGIC);
        out[ENCRYPTED_FLAG_OFFSET..ENCRYPTED_FLAG_OFFSET + 2].copy_from_slice(&1u16.to_le_bytes());
        out[HEADER_SIZE_OFFSET..HEADER_SIZE_OFFSET + 4]
            .copy_from_slice(&(FIXTURE_HEADER_LEN as u32).to_le_bytes());
        out[INDEX_SIZE_OFFSET..INDEX_SIZE_OFFSET + 4]
            .copy_from_slice(&(index_size as u32).to_le_bytes());
        out[ENTRY_COUNT_OFFSET..ENTRY_COUNT_OFFSET + 4]
            .copy_from_slice(&(entries.len() as u32).to_le_bytes());
        out.extend(body.iter().map(|b| b ^ TEXT_XOR));
        out
    }

    fn full_table() -> Vec<u8> {
        let entries: Vec<Vec<u8>> = (0..WEATHER_COUNT)
            .map(|id| match id {
                1 => entry(&["sunshine", "sunny"]),
                8 => entry(&["dust storms", "dusty"]),
                _ => entry(&["noun", "adjective"]),
            })
            .collect();
        table(&entries)
    }

    #[test]
    fn reads_the_noun_and_adjective_of_each_weather_id() {
        let names = WeatherNames::parse(&full_table()).unwrap();
        assert_eq!(names.noun(1), Some("sunshine"));
        assert_eq!(names.adjective(1), Some("sunny"));
        assert_eq!(names.noun(8), Some("dust storms"));
        assert_eq!(names.adjective(8), Some("dusty"));
        assert_eq!(names.noun(WEATHER_COUNT), None);
    }

    #[test]
    fn rejects_a_table_of_another_shape() {
        let short: Vec<Vec<u8>> = vec![entry(&["sunshine", "sunny"])];
        assert_eq!(
            WeatherNames::parse(&table(&short)),
            Err(WeatherNamesError::EntryCount(1))
        );
        let mut one_form: Vec<Vec<u8>> = (0..WEATHER_COUNT)
            .map(|_| entry(&["noun", "adjective"]))
            .collect();
        one_form[3] = entry(&["fog"]);
        assert_eq!(
            WeatherNames::parse(&table(&one_form)),
            Err(WeatherNamesError::MissingForm(3))
        );
    }

    /// The installed table matches the names the reference printed for
    /// Valkurm Dunes in the reference trial. Self-skips without an install.
    #[test]
    fn installed_table_holds_the_observed_names() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let names = WeatherNames::open(&root).expect("weather name table");
        assert_eq!(names.adjective(8), Some("dusty"));
        assert_eq!(names.noun(1), Some("sunshine"));
        assert_eq!(names.adjective(1), Some("sunny"));
        assert_eq!(names.noun(8), Some("dust storms"));
        assert_eq!(names.noun(19), Some("darkness"));
    }
}
