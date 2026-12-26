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
        }
    }
}

/// The bytes of a table of `len` bytes that begins with `head`.
fn table_at<'a>(dll: &'a [u8], head: &[u8], len: usize) -> Option<&'a [u8]> {
    let start = dll.windows(head.len()).position(|window| window == head)?;
    dll.get(start..start + len)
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
