//! Qualified command icon metadata and explicit catalogue icon selection.

use crate::archive::DatRoot;
use crate::command_text::{CommandOrdinal, CommandTextError};
use crate::qualified_text::read_resource;

pub const COMMAND_ICON_METADATA_FILE_ID: u32 = 81;
pub const COMMAND_ICON_RECORD_COUNT: usize = 2816;

const COMMAND_SECTION_NAME: [u8; 4] = *b"comm";
const COMMAND_SECTION_KIND: u8 = 83;
const COMMAND_RECORD_WIDTH: usize = 48;

/// An alternate selector at or above this value names a Magico2w frame,
/// counted from this base.
pub const MAGICO2W_SELECTOR_BASE: u16 = 1000;

/// A primary selector marking a row with no recorded generic icon. Real
/// command records store the primary selector in one byte, so this value
/// cannot come from a record. The row keeps its alternate icon under either
/// icon choice.
pub const NO_PRIMARY_SELECTOR: u16 = u16::MAX;

/// The original choice must be supplied; no default setting is inferred.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogueIconOption {
    Primary,
    Alternate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogueIconFamily {
    Magiconw,
    Magico2w,
}

impl CatalogueIconFamily {
    pub const fn file_id(self) -> u32 {
        match self {
            Self::Magiconw => 39551,
            Self::Magico2w => 39560,
        }
    }

    pub const fn element_group(self) -> &'static str {
        match self {
            Self::Magiconw => "menu    magiconw",
            Self::Magico2w => "menu    magico2w",
        }
    }
}

/// This binding does not establish that the selected source contains the requested frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogueIcon {
    pub family: CatalogueIconFamily,
    pub frame: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogueIconSelectors {
    pub primary: u16,
    pub alternate: u16,
}

impl CatalogueIconSelectors {
    /// Missing choice stays unavailable, even when both selectors converge.
    pub fn resolve(self, option: Option<CatalogueIconOption>) -> Option<CatalogueIcon> {
        let option = match (option?, self.primary) {
            (CatalogueIconOption::Primary, NO_PRIMARY_SELECTOR) => CatalogueIconOption::Alternate,
            (option, _) => option,
        };
        let (family, frame) = match (option, self.alternate) {
            (CatalogueIconOption::Primary, _) | (CatalogueIconOption::Alternate, u16::MAX) => {
                (CatalogueIconFamily::Magiconw, self.primary)
            }
            (CatalogueIconOption::Alternate, alternate) if alternate < MAGICO2W_SELECTOR_BASE => {
                (CatalogueIconFamily::Magiconw, alternate)
            }
            (CatalogueIconOption::Alternate, alternate) => (
                CatalogueIconFamily::Magico2w,
                alternate - MAGICO2W_SELECTOR_BASE,
            ),
        };
        Some(CatalogueIcon { family, frame })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CommandIconError {
    #[error(transparent)]
    Resource(#[from] CommandTextError),
    #[error("command icon source has an incomplete or invalid chunk at byte {offset}")]
    MalformedChunk { offset: usize },
    #[error("command icon source has no matching comm section")]
    MissingSection,
    #[error("command icon source has more than one matching comm section")]
    DuplicateSection,
    #[error("command icon section has {bytes} record bytes instead of 135168")]
    SectionExtent { bytes: usize },
    #[error("command icon record {ordinal} decodes to ID {record_id}")]
    RecordIdentity { ordinal: u16, record_id: u16 },
}

/// Every record identity is validated before any command lookup becomes available.
#[derive(Debug, Clone)]
pub struct OriginalCommandIconTable {
    entries: Vec<CatalogueIconSelectors>,
    kinds: Vec<u8>,
    member_kinds: Vec<u8>,
    range_codes: Vec<u8>,
    mp_costs: Vec<u16>,
    tp_costs: Vec<u16>,
}

impl OriginalCommandIconTable {
    pub fn open(root: &DatRoot) -> Result<Self, CommandIconError> {
        let bytes = read_resource(root, COMMAND_ICON_METADATA_FILE_ID)?;
        Self::from_bytes(&bytes)
    }

    /// Qualifies resource 81 by its section extent and record identities, independently
    /// from command name/help extents. Installs may change record values, as HorizonXI does.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CommandIconError> {
        let records = command_section(bytes)?;
        if records.len() != COMMAND_ICON_RECORD_COUNT * COMMAND_RECORD_WIDTH {
            return Err(CommandIconError::SectionExtent {
                bytes: records.len(),
            });
        }
        let mut entries = Vec::with_capacity(COMMAND_ICON_RECORD_COUNT);
        let mut kinds = Vec::with_capacity(COMMAND_ICON_RECORD_COUNT);
        let mut member_kinds = Vec::with_capacity(COMMAND_ICON_RECORD_COUNT);
        let mut range_codes = Vec::with_capacity(COMMAND_ICON_RECORD_COUNT);
        let mut mp_costs = Vec::with_capacity(COMMAND_ICON_RECORD_COUNT);
        let mut tp_costs = Vec::with_capacity(COMMAND_ICON_RECORD_COUNT);
        for (ordinal, record) in records
            .as_chunks::<COMMAND_RECORD_WIDTH>()
            .0
            .iter()
            .enumerate()
        {
            let mut decoded: [u8; COMMAND_RECORD_WIDTH] = *record;
            decode_command_record(&mut decoded);
            let record_id = u16::from_le_bytes([decoded[0], decoded[1]]);
            if usize::from(record_id) != ordinal {
                return Err(CommandIconError::RecordIdentity {
                    ordinal: ordinal as u16,
                    record_id,
                });
            }
            entries.push(CatalogueIconSelectors {
                primary: u16::from(decoded[3]),
                alternate: u16::from_le_bytes([decoded[4], decoded[5]]),
            });
            kinds.push(decoded[2]);
            member_kinds.push(decoded[14]);
            range_codes.push(decoded[16]);
            mp_costs.push(u16::from_le_bytes([decoded[6], decoded[7]]));
            tp_costs.push(u16::from_le_bytes([decoded[12], decoded[13]]));
        }
        Ok(Self {
            entries,
            kinds,
            member_kinds,
            range_codes,
            mp_costs,
            tp_costs,
        })
    }

    /// The record's code into [`crate::command_range`], byte 16.
    pub fn range_code(&self, ordinal: CommandOrdinal) -> Option<u8> {
        self.range_codes.get(usize::from(ordinal.0)).copied()
    }

    /// The record's MP cost (byte 6) and TP cost (byte 12). A record with no
    /// TP cost holds `u16::MAX` or 0, and is read as 0.
    pub fn costs(&self, ordinal: CommandOrdinal) -> Option<(u16, u16)> {
        let index = usize::from(ordinal.0);
        let tp = *self.tp_costs.get(index)?;
        Some((
            *self.mp_costs.get(index)?,
            if tp == u16::MAX { 0 } else { tp },
        ))
    }

    /// Command0 is metadata-backed; membership and action eligibility remain separate.
    pub fn entry(&self, ordinal: CommandOrdinal) -> Option<CatalogueIconSelectors> {
        self.entries.get(usize::from(ordinal.0)).copied()
    }

    /// The record's command kind byte, stored unencoded. On the November
    /// install job abilities are 1, pet commands such as Heel and Release 2,
    /// blood pacts 6 and 10, and ready moves 18
    /// (docs/action-shorthand-observations.json).
    pub fn kind(&self, ordinal: CommandOrdinal) -> Option<u8> {
        self.kinds.get(usize::from(ordinal.0)).copied()
    }

    /// The kind of command the record groups under itself, or None for a
    /// record that opens nothing. Byte 14 is nonzero only on the group
    /// records. On the November install it is 8 on Phantom Roll, 9 on Quick
    /// Draw and 15 on Stratagems, the kinds of their members; the pet-command
    /// records hold 6, 10 and 18 (docs/ability-group-records-20261201.txt).
    pub fn member_kind(&self, ordinal: CommandOrdinal) -> Option<u8> {
        self.member_kinds
            .get(usize::from(ordinal.0))
            .copied()
            .filter(|kind| *kind != 0)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

// Reject early terminators and trailing partial chunks before publishing command metadata.
fn command_section(bytes: &[u8]) -> Result<&[u8], CommandIconError> {
    let mut cursor = 0;
    let mut found = None;
    while cursor < bytes.len() {
        let rest = &bytes[cursor..];
        if rest.len() < 16 {
            return Err(CommandIconError::MalformedChunk { offset: cursor });
        }
        let word = u32::from_le_bytes([rest[4], rest[5], rest[6], rest[7]]);
        let total = (((word >> 7) & 0x7FFFF) as usize) * 16;
        let end = cursor
            .checked_add(total)
            .filter(|end| total >= 16 && *end <= bytes.len())
            .ok_or(CommandIconError::MalformedChunk { offset: cursor })?;
        if rest[..4] == COMMAND_SECTION_NAME && (word & 0x7F) as u8 == COMMAND_SECTION_KIND {
            if found.is_some() {
                return Err(CommandIconError::DuplicateSection);
            }
            found = Some(&bytes[cursor + 16..end]);
        }
        cursor = end;
    }
    found.ok_or(CommandIconError::MissingSection)
}

// This command decoder follows the qualified original rule independently of the legacy spell parser.
fn decode_command_record(record: &mut [u8; COMMAND_RECORD_WIDTH]) {
    let key = (record[2].count_ones() as i32 - record[11].count_ones() as i32
        + record[12].count_ones() as i32)
        .unsigned_abs() as usize
        % 5;
    let rotation = [1, 7, 2, 6, 3][key];
    for (offset, byte) in record.iter_mut().enumerate() {
        if ![2, 11, 12].contains(&offset) {
            *byte = byte.rotate_left(rotation);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command_text::COMMAND_TEXT_ENTRY_COUNT;

    fn encoded_record(ordinal: usize, id: u16, primary: u8, alternate: u16) -> [u8; 48] {
        let mut record = [0; 48];
        record[..2].copy_from_slice(&id.to_le_bytes());
        record[3] = primary;
        record[4..6].copy_from_slice(&alternate.to_le_bytes());
        let index = ordinal % 5;
        let seed = ((1u16 << index) - 1) as u8;
        if ordinal % 10 < 5 {
            record[2] = seed;
        } else {
            record[11] = seed;
        }
        let rotation = [1, 7, 2, 6, 3][index];
        for (offset, byte) in record.iter_mut().enumerate() {
            if ![2, 11, 12].contains(&offset) {
                *byte = byte.rotate_right(rotation);
            }
        }
        record
    }

    fn records() -> Vec<u8> {
        (0..COMMAND_ICON_RECORD_COUNT)
            .flat_map(|id| encoded_record(id, id as u16, id as u8, u16::MAX - id as u16))
            .collect()
    }

    fn section(name: [u8; 4], kind: u8, records: &[u8]) -> Vec<u8> {
        assert_eq!(records.len() % 16, 0);
        let mut bytes = vec![0; 16];
        bytes[..4].copy_from_slice(&name);
        let word = (((16 + records.len()) / 16) as u32) << 7 | u32::from(kind);
        bytes[4..8].copy_from_slice(&word.to_le_bytes());
        bytes.extend_from_slice(records);
        bytes
    }

    fn synthetic(bytes: &[u8]) -> Result<OriginalCommandIconTable, CommandIconError> {
        OriginalCommandIconTable::from_bytes(bytes)
    }

    #[test]
    fn costs_read_the_mp_and_tp_words_of_the_record() {
        let mut records = records();
        // Ordinal 0 rotates by one. Byte 12 is stored as it is and counts
        // toward the key; 0x015E has five bits there, which keeps that key.
        for (offset, byte) in [
            (6, 152u8.rotate_right(1)),
            (7, 0),
            (12, 0x5E),
            (13, 1u8.rotate_right(1)),
        ] {
            records[offset] = byte;
        }
        let table = synthetic(&section(*b"comm", 83, &records)).unwrap();
        assert_eq!(table.costs(CommandOrdinal(0)), Some((152, 350)));
        assert_eq!(table.costs(CommandOrdinal(u16::MAX)), None);
    }

    #[test]
    fn command_decoder_uses_absolute_keys_and_preserves_all_three_key_bytes() {
        for (index, expected) in [3, 192, 6, 96, 12].into_iter().enumerate() {
            for negative in [false, true] {
                let mut record = [0x81; 48];
                let seed = ((1u16 << index) - 1) as u8;
                let keys = if negative { [0, seed, 0] } else { [seed, 0, 0] };
                for (offset, key) in [2, 11, 12].into_iter().zip(keys) {
                    record[offset] = key;
                }
                decode_command_record(&mut record);
                assert_eq!([record[2], record[11], record[12]], keys);
                for (offset, byte) in record.into_iter().enumerate() {
                    if ![2, 11, 12].contains(&offset) {
                        assert_eq!(byte, expected);
                    }
                }
            }
        }
    }

    #[test]
    fn complete_command_metadata_preserves_ordinal_zero_full_width_and_text_extent_separation() {
        let records = records();
        let bytes = section(*b"comm", 83, &records);
        let table = synthetic(&bytes).unwrap();
        assert_eq!(table.len(), 2816);
        assert!(!table.is_empty());
        for id in 0..2816u16 {
            assert_eq!(
                table.entry(CommandOrdinal(id)),
                Some(CatalogueIconSelectors {
                    primary: u16::from(id as u8),
                    alternate: u16::MAX - id
                })
            );
        }
        for id in [2816, (COMMAND_TEXT_ENTRY_COUNT - 1) as u16, u16::MAX] {
            assert_eq!(table.entry(CommandOrdinal(id)), None);
            assert_eq!(table.kind(CommandOrdinal(id)), None);
        }
        // The synthetic records keep their key seed in byte 2 for ordinals
        // whose last digit is below five, and zero there otherwise.
        assert_eq!(table.kind(CommandOrdinal(3)), Some(7));
        assert_eq!(table.kind(CommandOrdinal(7)), Some(0));
        for alternate in [0u16, 1, 999, 1000, 1062, 1085, 65534, 65535] {
            let mut changed = records.clone();
            changed[16 * 48..17 * 48].copy_from_slice(&encoded_record(16, 16, 255, alternate));
            let table = synthetic(&section(*b"comm", 83, &changed)).unwrap();
            assert_eq!(
                table.entry(CommandOrdinal(16)),
                Some(CatalogueIconSelectors {
                    primary: 255,
                    alternate
                })
            );
        }
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell and command assets"]
    fn icon_type_styles_map_white_magic_and_job_abilities_to_their_generic_icons() {
        use crate::command_text::{CommandOrdinal, OriginalCommandTextTable};
        use crate::spell_info::{MagicType, SpellTable};
        use CatalogueIconFamily::{Magico2w, Magiconw};
        use CatalogueIconOption::{Alternate, Primary};
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let spells = SpellTable::open_from_root(&root);
        let mut white_magic = Vec::new();
        for id in 1..1024u16 {
            if let Some(spell) = spells.lookup(id) {
                if spell.magic_type == MagicType::WhiteMagic {
                    white_magic.push(spell.icon_selectors());
                }
            }
        }
        assert!(!white_magic.is_empty());
        let white_specific: std::collections::BTreeSet<_> = white_magic
            .iter()
            .map(|selectors| {
                let icon = selectors.resolve(Some(Alternate)).unwrap();
                (matches!(icon.family, Magico2w), icon.frame)
            })
            .collect();
        assert!(white_specific.len() > 1, "type 2 keeps per-spell icons");
        for selectors in &white_magic {
            let generic = selectors.resolve(Some(Primary)).unwrap();
            assert_eq!(generic.family, Magiconw);
            assert!(
                matches!(generic.frame, 0..=7 | 24),
                "white magic generic frame {}",
                generic.frame
            );
        }

        let table = OriginalCommandIconTable::open(&root).unwrap();
        let text = OriginalCommandTextTable::open(&root).unwrap();
        let mut job_abilities = Vec::new();
        for ordinal in 512..1024u16 {
            let ordinal = CommandOrdinal(ordinal);
            if table.kind(ordinal) != Some(1) {
                continue;
            }
            let Some(entry) = text.entry(ordinal) else {
                continue;
            };
            if entry.name.is_empty() || entry.name == "." {
                continue;
            }
            job_abilities.push(table.entry(ordinal).unwrap());
        }
        assert!(!job_abilities.is_empty());
        let job_specific: std::collections::BTreeSet<_> = job_abilities
            .iter()
            .map(|selectors| {
                let icon = selectors.resolve(Some(Alternate)).unwrap();
                (matches!(icon.family, Magico2w), icon.frame)
            })
            .collect();
        assert!(job_specific.len() > 1, "type 2 keeps per-ability icons");
        for selectors in &job_abilities {
            let generic = selectors.resolve(Some(Primary)).unwrap();
            assert_eq!(generic.family, Magiconw);
            assert!(
                matches!(generic.frame, 40..=47),
                "job ability generic frame {}",
                generic.frame
            );
        }
    }

    #[test]
    fn malformed_duplicate_and_partial_command_sources_never_publish() {
        let rows = records();
        let valid = section(*b"comm", 83, &rows);
        assert!(matches!(
            synthetic(&[]),
            Err(CommandIconError::MissingSection)
        ));
        for bad in [vec![0; 15], vec![0; 16], valid[..valid.len() - 1].to_vec()] {
            assert!(matches!(
                synthetic(&bad),
                Err(CommandIconError::MalformedChunk { .. })
            ));
        }
        let mut invalid_suffix = valid.clone();
        invalid_suffix.extend([0; 16]);
        assert!(
            matches!(synthetic(&invalid_suffix), Err(CommandIconError::MalformedChunk { offset }) if offset == valid.len())
        );
        let mut duplicate = valid.clone();
        duplicate.extend_from_slice(&valid);
        assert!(matches!(
            synthetic(&duplicate),
            Err(CommandIconError::DuplicateSection)
        ));
        for (name, kind) in [(*b"comm", 82), (*b"xxxx", 83)] {
            assert!(matches!(
                synthetic(&section(name, kind, &rows)),
                Err(CommandIconError::MissingSection)
            ));
        }
        for remove in [16, 48] {
            assert!(matches!(
                synthetic(&section(*b"comm", 83, &rows[..rows.len() - remove])),
                Err(CommandIconError::SectionExtent { .. })
            ));
        }
        for (ordinal, id) in [(0, 1), (16, 15), (1559, 0), (2815, 2814)] {
            let mut changed = rows.clone();
            changed[ordinal * 48..(ordinal + 1) * 48]
                .copy_from_slice(&encoded_record(ordinal, id, 45, 593));
            assert!(
                matches!(synthetic(&section(*b"comm",83,&changed)),Err(CommandIconError::RecordIdentity { ordinal: got, record_id }) if usize::from(got) == ordinal && record_id == id)
            );
        }
        let mut with_other_sections = section(*b"mgc_", 73, &[0; 16]);
        with_other_sections.extend_from_slice(&valid);
        assert_eq!(synthetic(&with_other_sections).unwrap().len(), 2816);
    }

    #[test]
    fn icon_resolution_requires_choice_and_applies_only_the_alternate_split() {
        use CatalogueIconFamily::{Magico2w, Magiconw};
        use CatalogueIconOption::{Alternate, Primary};
        for (primary, alternate, family, frame) in [
            (6, 86, Magiconw, 86),
            (45, 593, Magiconw, 593),
            (42, 42, Magiconw, 42),
            (22, 999, Magiconw, 999),
            (22, 1000, Magico2w, 0),
            (22, 1062, Magico2w, 62),
            (47, 1085, Magico2w, 85),
            (1, 65534, Magico2w, 64534),
            (1000, 65535, Magiconw, 1000),
            (u16::MAX, 65535, Magiconw, u16::MAX),
        ] {
            let selectors = CatalogueIconSelectors { primary, alternate };
            assert_eq!(selectors.resolve(None), None);
            assert_eq!(
                selectors.resolve(Some(Primary)),
                Some(CatalogueIcon {
                    family: Magiconw,
                    frame: primary
                })
            );
            assert_eq!(
                selectors.resolve(Some(Alternate)),
                Some(CatalogueIcon { family, frame })
            );
        }
        let mount = CatalogueIconSelectors {
            primary: NO_PRIMARY_SELECTOR,
            alternate: 1086,
        };
        for option in [Primary, Alternate] {
            assert_eq!(
                mount.resolve(Some(option)),
                Some(CatalogueIcon {
                    family: Magico2w,
                    frame: 86
                })
            );
        }
        assert_eq!(
            (Magiconw.file_id(), Magiconw.element_group()),
            (39551, "menu    magiconw")
        );
        assert_eq!(
            (Magico2w.file_id(), Magico2w.element_group()),
            (39560, "menu    magico2w")
        );
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October command metadata"]
    fn canonical_command_icons_cover_all_records_and_conditional_resource_bounds() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let table = OriginalCommandIconTable::open(&root).unwrap();
        assert_eq!(table.len(), 2816);
        for (id, primary, alternate) in [
            (0, 46, 46),
            (1, 46, 590),
            (16, 45, 593),
            (890, 47, 1085),
            (1535, 46, 46),
            (1536, 46, 46),
            (1559, 42, 42),
            (1791, 46, 46),
            (1792, 46, 46),
            (2815, 46, 46),
        ] {
            assert_eq!(
                table.entry(CommandOrdinal(id)),
                Some(CatalogueIconSelectors { primary, alternate })
            );
        }
        for id in 0..2816 {
            let selectors = table.entry(CommandOrdinal(id)).unwrap();
            assert_eq!(selectors.resolve(None), None);
            for option in [CatalogueIconOption::Primary, CatalogueIconOption::Alternate] {
                let icon = selectors.resolve(Some(option)).unwrap();
                let extent = match icon.family {
                    CatalogueIconFamily::Magiconw => 677,
                    CatalogueIconFamily::Magico2w => 89,
                };
                assert!(icon.frame < extent, "command{id}/{option:?}");
            }
        }
        for id in [2816, 5887, u16::MAX] {
            assert_eq!(table.entry(CommandOrdinal(id)), None);
        }
    }
}
