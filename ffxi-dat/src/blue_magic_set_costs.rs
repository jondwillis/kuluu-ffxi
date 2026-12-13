//! Blue Magic set-point records qualified by docs/blue-set-cost-resource-observations.json.

use crate::menu_text::MenuTextTable;
use crate::{DatError, DatRoot};

/// English Blue Magic description table (logical text file 55685). Japanese is 55565.
pub const BLUE_MAGIC_DESCRIPTION_FILE_ID: u32 = 55685;
/// Entry texts that stand for "no description" in the English table.
const PLACEHOLDERS: [&str; 3] = ["a line help text", "Help Text", "Help"];

pub const BLUE_MAGIC_SET_COST_FILE_ID: u32 = 90;
const RECORD_COUNT: usize = 256;
const RECORD_BYTES: usize = 6;
const BLOCK_RECORDS: usize = 16;

/// Unsigned resource key, distinct from a full spell ID or an editor slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlueMagicRelativeIndex(pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlueMagicSetCostRecord {
    pub relative_index: BlueMagicRelativeIndex,
    /// Literal unsigned cost; zero and 255 are present values, without eligibility implications.
    pub point_cost: u8,
    /// Preserved bytes without family, trait, level, or validity interpretation.
    pub opaque_metadata: [u8; 4],
}

impl BlueMagicSetCostRecord {
    /// One-based entry of the Blue Magic description table; zero means none.
    pub fn description_entry(&self) -> u8 {
        self.opaque_metadata[0]
    }

    /// Level byte of the record; 255 marks an unused record.
    pub fn level(&self) -> u8 {
        self.opaque_metadata[2]
    }
}

/// Blue Magic description table. Each entry holds the description, an optional stat line and
/// a "Job Trait:" line as literal text, separated by newlines.
#[derive(Debug, Clone, Default)]
pub struct BlueMagicDescriptions {
    table: MenuTextTable,
}

impl BlueMagicDescriptions {
    pub fn open(root: &DatRoot) -> Self {
        Self {
            table: MenuTextTable::open_from_root(root, BLUE_MAGIC_DESCRIPTION_FILE_ID),
        }
    }

    pub fn from_entries(entries: Vec<String>) -> Self {
        Self {
            table: MenuTextTable::from_entries(entries),
        }
    }

    /// Body lines of the record's entry. Empty for a missing, out-of-range or placeholder entry.
    pub fn lines(&self, record: &BlueMagicSetCostRecord) -> Vec<String> {
        let Some(entry) = record.description_entry().checked_sub(1) else {
            return Vec::new();
        };
        let Some(text) = self.table.get(u16::from(entry)) else {
            return Vec::new();
        };
        if !text.is_ascii() || PLACEHOLDERS.contains(&text.trim()) {
            return Vec::new();
        }
        text.lines()
            .map(str::trim_end)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BlueMagicSetCostError {
    #[error(transparent)]
    Resource(#[from] DatError),
    #[error("Blue Magic set-cost resource has {bytes} bytes instead of 1536")]
    Extent { bytes: usize },
}

/// Owns validated metadata only; editor policy and spell eligibility belong to consumers.
#[derive(Debug, Clone)]
pub struct BlueMagicSetCosts {
    records: [BlueMagicSetCostRecord; RECORD_COUNT],
}

impl BlueMagicSetCosts {
    /// Resolves logical resource 90 through the selected install, including its configured overlays.
    pub fn open(root: &DatRoot) -> Result<Self, BlueMagicSetCostError> {
        let path = root.resolve(BLUE_MAGIC_SET_COST_FILE_ID)?.path_under(root);
        let bytes = std::fs::read(&path).map_err(|source| DatError::Io { path, source })?;
        Self::from_bytes(&bytes)
    }

    /// Parses the fixed-record format without assigning meanings to opaque bytes or applying editor policy.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, BlueMagicSetCostError> {
        if bytes.len() != RECORD_COUNT * RECORD_BYTES {
            return Err(BlueMagicSetCostError::Extent { bytes: bytes.len() });
        }
        let records = std::array::from_fn(|position| {
            let offset = position * RECORD_BYTES;
            BlueMagicSetCostRecord {
                relative_index: BlueMagicRelativeIndex(bytes[offset]),
                point_cost: bytes[offset + 1],
                opaque_metadata: bytes[offset + 2..offset + RECORD_BYTES].try_into().unwrap(),
            }
        });
        Ok(Self { records })
    }

    /// Searches only the index's 16-record block; missing matches remain unavailable.
    pub fn lookup(&self, index: BlueMagicRelativeIndex) -> Option<BlueMagicSetCostRecord> {
        let start = usize::from(index.0) / BLOCK_RECORDS * BLOCK_RECORDS;
        self.records[start..start + BLOCK_RECORDS]
            .iter()
            .find(|record| record.relative_index == index)
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        (0..=u8::MAX)
            .flat_map(|index| [index, index.wrapping_mul(17), 0, 255, index, 73])
            .collect()
    }

    fn synthetic(bytes: &[u8]) -> BlueMagicSetCosts {
        BlueMagicSetCosts::from_bytes(bytes).unwrap()
    }

    #[test]
    fn all_unsigned_indices_costs_and_opaque_bytes_survive() {
        let table = synthetic(&fixture());
        for index in 0..=u8::MAX {
            assert_eq!(
                table.lookup(BlueMagicRelativeIndex(index)),
                Some(BlueMagicSetCostRecord {
                    relative_index: BlueMagicRelativeIndex(index),
                    point_cost: index.wrapping_mul(17),
                    opaque_metadata: [0, 255, index, 73],
                })
            );
        }
    }

    #[test]
    fn reordered_keys_are_searched_within_each_block() {
        let bytes: Vec<_> = fixture()
            .as_chunks::<{ BLOCK_RECORDS * RECORD_BYTES }>()
            .0
            .iter()
            .flat_map(|block| {
                block
                    .as_chunks::<RECORD_BYTES>()
                    .0
                    .iter()
                    .rev()
                    .flatten()
                    .copied()
            })
            .collect();
        let table = synthetic(&bytes);
        for index in 0..=u8::MAX {
            assert_eq!(
                table
                    .lookup(BlueMagicRelativeIndex(index))
                    .unwrap()
                    .point_cost,
                index.wrapping_mul(17)
            );
        }
    }

    #[test]
    fn missing_key_does_not_search_another_block_or_assume_position() {
        let mut bytes = fixture();
        bytes.swap(15 * RECORD_BYTES, 16 * RECORD_BYTES);
        bytes.swap(239 * RECORD_BYTES, 240 * RECORD_BYTES);
        let table = synthetic(&bytes);
        for index in [15, 16, 239, 240] {
            assert_eq!(table.lookup(BlueMagicRelativeIndex(index)), None);
        }
        for index in [0, 14, 17, 238, 241, 255] {
            assert!(table.lookup(BlueMagicRelativeIndex(index)).is_some());
        }
    }

    #[test]
    fn incomplete_and_extra_records_are_rejected() {
        let bytes = fixture();
        for len in [0, 1, 6, 95, 96, 1530, 1531, 1535] {
            assert!(
                matches!(BlueMagicSetCosts::from_bytes(&bytes[..len]), Err(BlueMagicSetCostError::Extent { bytes: actual }) if actual == len)
            );
        }
        let mut extra = bytes.clone();
        extra.push(0);
        assert!(matches!(
            BlueMagicSetCosts::from_bytes(&extra),
            Err(BlueMagicSetCostError::Extent { bytes: 1537 })
        ));
    }

    #[test]
    fn loader_uses_logical_tables_and_propagates_missing_resources() {
        let dir = tempfile::tempdir().unwrap();
        let mut volumes = vec![0; 91];
        volumes[90] = 1;
        let mut files = vec![0; 182];
        files[180..182].copy_from_slice(&(3u16 * 128 + 7).to_le_bytes());
        std::fs::write(dir.path().join("VTABLE.DAT"), &volumes).unwrap();
        std::fs::write(dir.path().join("FTABLE.DAT"), files).unwrap();
        let root = DatRoot::open(dir.path()).unwrap().with_overlays(Vec::new());
        assert!(
            matches!(BlueMagicSetCosts::open(&root), Err(BlueMagicSetCostError::Resource(DatError::Io { path, .. })) if path == dir.path().join("ROM/3/7.DAT"))
        );
        std::fs::create_dir_all(dir.path().join("ROM/3")).unwrap();
        std::fs::write(dir.path().join("ROM/3/7.DAT"), fixture()).unwrap();
        let table = BlueMagicSetCosts::open(&root).unwrap();
        assert_eq!(
            table
                .lookup(BlueMagicRelativeIndex(255))
                .unwrap()
                .point_cost,
            239
        );
        volumes[90] = 0;
        std::fs::write(dir.path().join("VTABLE.DAT"), volumes).unwrap();
        let root = DatRoot::open(dir.path()).unwrap().with_overlays(Vec::new());
        assert!(matches!(
            BlueMagicSetCosts::open(&root),
            Err(BlueMagicSetCostError::Resource(DatError::FileNotPresent {
                file_id: 90
            }))
        ));
    }

    #[test]
    #[ignore = "requires FFXI_DAT_PATH and BLUE_MAGIC_SET_COST_ORACLE_TSV with independent semantic expectations"]
    fn installed_costs_match_independent_semantic_oracle() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let path = root
            .resolve(BLUE_MAGIC_SET_COST_FILE_ID)
            .unwrap()
            .path_under(&root);
        assert_eq!(
            crate::resource_sha256(&std::fs::read(path).unwrap()),
            "f27b09010314c96229f23aef500135257e140d32a34f172213aa48a589918867"
        );
        let table = BlueMagicSetCosts::open(&root).unwrap();
        let oracle = std::fs::read_to_string(
            std::env::var_os("BLUE_MAGIC_SET_COST_ORACLE_TSV")
                .expect("set BLUE_MAGIC_SET_COST_ORACLE_TSV"),
        )
        .unwrap();
        let mut seen = [false; RECORD_COUNT];
        for line in oracle.lines() {
            let fields: Vec<_> = line.split_whitespace().collect();
            assert_eq!(fields.len(), 2);
            let index = fields[0].parse::<u8>().unwrap();
            let expected_cost = fields[1].parse::<u8>().unwrap();
            assert!(
                !std::mem::replace(&mut seen[usize::from(index)], true),
                "duplicate index {index}"
            );
            assert_eq!(
                table
                    .lookup(BlueMagicRelativeIndex(index))
                    .unwrap()
                    .point_cost,
                expected_cost,
                "relative index {index}"
            );
        }
        assert!(seen.into_iter().all(|present| present));
    }

    fn record(entry: u8) -> BlueMagicSetCostRecord {
        BlueMagicSetCostRecord {
            relative_index: BlueMagicRelativeIndex(0),
            point_cost: 1,
            opaque_metadata: [entry, 0, 0, 0],
        }
    }

    #[test]
    fn description_lines_skip_placeholders_and_missing_entries() {
        let table = BlueMagicDescriptions::from_entries(vec![
            "Poisons.\nMND+2\nJob Trait: Clear Mind (4)".into(),
            "\n".into(),
            "a line help text\n".into(),
        ]);
        assert_eq!(
            table.lines(&record(1)),
            ["Poisons.", "MND+2", "Job Trait: Clear Mind (4)"]
        );
        for entry in [0, 2, 3, 4] {
            assert!(table.lines(&record(entry)).is_empty(), "entry {entry}");
        }
    }

    #[test]
    fn installed_descriptions_match_the_recorded_pane_text() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        if !crate::menu_text::MENU_TEXT_CLIENTS.contains(&root.profile().name()) {
            return;
        }
        let costs = BlueMagicSetCosts::open(&root).unwrap();
        let text = BlueMagicDescriptions::open(&root);
        let lines = |spell: u16| {
            let record = costs
                .lookup(BlueMagicRelativeIndex((spell - 512) as u8))
                .unwrap();
            text.lines(&record)
        };
        assert_eq!(
            lines(513),
            [
                "Poisons enemies within range and gradually reduces their HP.",
                "MND+2",
                "Job Trait: Clear Mind (4)"
            ]
        );
        assert_eq!(lines(517).len(), 2);
        assert!(lines(591)[0].starts_with("Deals fire breath damage"));
    }
}
