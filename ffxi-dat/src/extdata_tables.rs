//! Tables the extdata detail builders read from the installed client
//! (docs/extdata-detail-builders-20261202.md). The DLL tables are in its
//! unpacked data sections and are found by their leading entries, so no table
//! address is assumed.

use crate::{chunk, DatRoot};

/// VTABLE/FTABLE file id of the file holding the variable-cap rank data
/// (`ROM/118/114.DAT`).
pub const RANK_DATA_FILE_ID: u32 = 81;
/// Name of the chunk holding the rank data.
const RANK_CHUNK: [u8; 4] = *b"mnc2";
/// Byte layout of the rank chunk (section 5).
const RP_TABLE_STRIDE: usize = 0x40;
const GEAR_ROWS_AT: usize = 0x80;
const GEAR_ROWS: usize = 1024;
const GEAR_ROW_STRIDE: usize = 12;
const AUGMENTS_AT: usize = 0x3080;
const AUGMENTS: usize = 1996;
const AUGMENT_STRIDE: usize = 76;
/// Ranks each augment definition holds a value for.
const RANK_VALUES: usize = 32;
/// Augments one gear row can name.
pub const ROW_AUGMENTS: usize = 4;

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
    /// The variable-cap rank data, when file 81 holds it.
    pub ranks: Option<RankData>,
}

impl ExtdataTables {
    /// Empty tables when the client files are absent or do not hold them.
    pub fn open(root: &DatRoot) -> Self {
        let path = root.root().join("FFXiMain.dll");
        let tables = match std::fs::read(&path) {
            Ok(dll) => Self::parse_dll(&dll),
            Err(error) => {
                eprintln!("extdata tables: {} unreadable ({error})", path.display());
                Self::default()
            }
        };
        Self {
            ranks: RankData::open(root),
            ..tables
        }
    }

    pub fn parse_dll(dll: &[u8]) -> Self {
        Self {
            effects: read_effects(dll),
            rank15_rp: read_words(dll, &RANK15_RP_HEAD, RANK15_RANKS),
            rank15_augments: read_words(dll, &RANK15_MAP_HEAD, RANK15_CODES),
            ranks: None,
        }
    }
}

/// One gear row: the augment definitions it names and its flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GearRow {
    /// Definition ids; a zero ends the list.
    pub augments: [u16; ROW_AUGMENTS],
    pub flags: u32,
}

/// One augment definition of the rank data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RankAugment {
    pub kind: u16,
    pub param: u16,
    /// Value by rank.
    pub values: [i16; RANK_VALUES],
}

/// The body of the rank chunk, read by row and definition.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RankData {
    bytes: Vec<u8>,
}

impl RankData {
    pub fn open(root: &DatRoot) -> Option<Self> {
        let location = root
            .resolve(RANK_DATA_FILE_ID)
            .map_err(|error| eprintln!("rank data: file {RANK_DATA_FILE_ID} ({error})"))
            .ok()?;
        let path = location.path_under(root);
        let file = std::fs::read(&path)
            .map_err(|error| eprintln!("rank data: {} ({error})", path.display()))
            .ok()?;
        Self::parse_file(&file)
    }

    pub fn parse_file(file: &[u8]) -> Option<Self> {
        let found = chunk::walk(file)
            .filter_map(Result::ok)
            .find(|chunk| chunk.name == RANK_CHUNK)?;
        Some(Self::from_body(found.data.to_vec()))
    }

    /// A rank chunk body supplied by the caller.
    pub fn from_body(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }

    fn word(&self, at: usize) -> Option<u16> {
        let bytes = self.bytes.get(at..at + 2)?;
        Some(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    /// RP needed for `rank` in table `selector`.
    pub fn required_rp(&self, selector: u8, rank: u8) -> Option<u16> {
        self.word(usize::from(selector) * RP_TABLE_STRIDE + usize::from(rank) * 2)
    }

    pub fn row(&self, row: usize) -> Option<GearRow> {
        if row >= GEAR_ROWS {
            return None;
        }
        let at = GEAR_ROWS_AT + row * GEAR_ROW_STRIDE;
        let mut augments = [0u16; ROW_AUGMENTS];
        for (i, augment) in augments.iter_mut().enumerate() {
            *augment = self.word(at + i * 2)?;
        }
        let flags = self.bytes.get(at + 8..at + GEAR_ROW_STRIDE)?;
        Some(GearRow {
            augments,
            flags: u32::from_le_bytes([flags[0], flags[1], flags[2], flags[3]]),
        })
    }

    pub fn augment(&self, id: u16) -> Option<RankAugment> {
        if usize::from(id) >= AUGMENTS {
            return None;
        }
        let at = AUGMENTS_AT + usize::from(id) * AUGMENT_STRIDE;
        let mut values = [0i16; RANK_VALUES];
        for (rank, value) in values.iter_mut().enumerate() {
            *value = self.word(at + 12 + rank * 2)? as i16;
        }
        Some(RankAugment {
            kind: self.word(at + 8)?,
            param: self.word(at + 10)?,
            values,
        })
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
                .as_chunks::<2>()
                .0
                .iter()
                .map(|word| u16::from_le_bytes(*word))
                .collect()
        })
        .unwrap_or_default()
}

fn read_effects(dll: &[u8]) -> Vec<EvolithEffect> {
    let Some(table) = table_at(dll, &EFFECT_HEAD, EFFECT_COUNT * EFFECT_STRIDE) else {
        return Vec::new();
    };
    table
        .as_chunks::<EFFECT_STRIDE>()
        .0
        .iter()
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

    #[test]
    fn rank_data_reads_rows_and_definitions_at_their_offsets() {
        let mut body = vec![0u8; AUGMENTS_AT + 2 * AUGMENT_STRIDE];
        body[RP_TABLE_STRIDE + 2 * 10] = 7;
        let row = GEAR_ROWS_AT + GEAR_ROW_STRIDE;
        body[row] = 1;
        body[row + 8] = 1;
        let definition = AUGMENTS_AT + AUGMENT_STRIDE;
        body[definition + 8..definition + 12].copy_from_slice(&[0x02, 0x08, 0x7F, 0]);
        body[definition + 12 + 2 * 10] = 5;
        let data = RankData::from_body(body);
        assert_eq!(data.required_rp(1, 10), Some(7));
        assert_eq!(
            data.row(1),
            Some(GearRow {
                augments: [1, 0, 0, 0],
                flags: 1
            })
        );
        let augment = data.augment(1).unwrap();
        assert_eq!((augment.kind, augment.param), (0x802, 0x7F));
        assert_eq!(augment.values[10], 5);
        assert_eq!(data.row(GEAR_ROWS), None);
    }
}
