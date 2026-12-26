//! Tables the extdata detail builders read from the installed client
//! (docs/extdata-detail-builders-20261202.md). The DLL tables are in its
//! unpacked data sections and are found by their leading entries, so no table
//! address is assumed.

use crate::DatRoot;

/// Bytes of one Evolith effect entry: label and format string ids, then one
/// signed value for each value index.
const EFFECT_STRIDE: usize = 20;
/// Entries of the Evolith effect table.
const EFFECT_COUNT: usize = 0x146;
/// Values of one effect entry.
pub const EFFECT_VALUES: usize = 16;

/// The leading bytes of the effect table: the empty entry 0, then the label and
/// format ids of entry 1.
const EFFECT_HEAD: [u8; 24] = [
    0xFE, 0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x00, 0x04, 0x13, 0x00,
];

/// Entries of the cap-15 RP table.
const RANK15_RANKS: usize = 32;
/// Entries of the cap-15 augment map, one for each augment code.
const RANK15_CODES: usize = 256;
/// The leading RP values of the cap-15 table.
const RANK15_RP_HEAD: [u16; 8] = [30, 50, 80, 120, 170, 220, 280, 340];
/// The leading entries of the cap-15 augment map: nothing, dashes, then HP and
/// MP pairs.
const RANK15_MAP_HEAD: [u16; 8] = [0, 0x3FF, 9, 9, 0xA, 0xA, 0x7FE, 0x7FE];

/// One Evolith effect (section 2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvolithEffect {
    pub label: u16,
    pub format: u16,
    pub values: [i8; EFFECT_VALUES],
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtdataTables {
    pub effects: Vec<EvolithEffect>,
    /// RP needed for the next rank, by rank (cap 15).
    pub rank15_rp: Vec<u16>,
    /// The token entry of each augment code of the cap-15 layout.
    pub rank15_augments: Vec<u16>,
}

impl ExtdataTables {
    /// Empty tables when the client DLL is absent or does not hold them.
    pub fn open(root: &DatRoot) -> Self {
        let path = root.root().join("FFXiMain.dll");
        match std::fs::read(&path) {
            Ok(dll) => Self::parse_dll(&dll),
            Err(error) => {
                eprintln!("extdata tables: {} unreadable ({error})", path.display());
                Self::default()
            }
        }
    }

    pub fn parse_dll(dll: &[u8]) -> Self {
        Self {
            effects: read_effects(dll),
            rank15_rp: read_words(dll, &RANK15_RP_HEAD, RANK15_RANKS),
            rank15_augments: read_words(dll, &RANK15_MAP_HEAD, RANK15_CODES),
        }
    }
}

/// The bytes of a table of `len` bytes that begins with `head`.
fn table_at<'a>(dll: &'a [u8], head: &[u8], len: usize) -> Option<&'a [u8]> {
    let start = dll.windows(head.len()).position(|window| window == head)?;
    dll.get(start..start + len)
}

/// `count` little-endian words from the table that begins with `head`.
fn read_words(dll: &[u8], head: &[u16], count: usize) -> Vec<u16> {
    let head: Vec<u8> = head.iter().flat_map(|word| word.to_le_bytes()).collect();
    table_at(dll, &head, count * 2)
        .map(|table| {
            table
                .chunks_exact(2)
                .map(|word| u16::from_le_bytes([word[0], word[1]]))
                .collect()
        })
        .unwrap_or_default()
}

fn read_effects(dll: &[u8]) -> Vec<EvolithEffect> {
    let Some(table) = table_at(dll, &EFFECT_HEAD, EFFECT_COUNT * EFFECT_STRIDE) else {
        return Vec::new();
    };
    table
        .chunks_exact(EFFECT_STRIDE)
        .map(|entry| {
            let mut values = [0i8; EFFECT_VALUES];
            for (value, byte) in values.iter_mut().zip(&entry[4..]) {
                *value = *byte as i8;
            }
            EvolithEffect {
                label: u16::from_le_bytes([entry[0], entry[1]]),
                format: u16::from_le_bytes([entry[2], entry[3]]),
                values,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_found_by_its_leading_entries() {
        let mut dll = vec![0xAAu8; 16];
        for word in RANK15_RP_HEAD.iter().copied().chain([0; 24]) {
            dll.extend(word.to_le_bytes());
        }
        let tables = ExtdataTables::parse_dll(&dll);
        assert_eq!(tables.rank15_rp.len(), RANK15_RANKS);
        assert_eq!(tables.rank15_rp[..8], RANK15_RP_HEAD);
        assert!(tables.rank15_augments.is_empty());
        assert!(tables.effects.is_empty());
    }
}
