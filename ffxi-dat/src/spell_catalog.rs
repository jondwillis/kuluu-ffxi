//! Source-qualified spell metadata and literal English text.

use std::collections::BTreeMap;

use crate::archive::DatRoot;
use crate::command_text::CommandTextError;
use crate::menu_text::MenuTextTable;
use crate::qualified_text::{qualified_table, qualify_hash, read_resource, ResourceSpec};
use crate::spell_info::{
    parse_spell_table, MagicType, SpellStatic, SpellTableError, SPELL_LIST_FILE_ID,
};

pub const SPELL_NAMES_FILE_ID: u32 = 55702;
pub const SPELL_HELP_FILE_ID: u32 = 55734;
pub const SPELL_TEXT_SLOT_COUNT: usize = 1024;
pub const SPELL_METADATA_ENTRY_COUNT: usize = 1023;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpellId(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpellCatalogEntry<'a> {
    pub category: MagicType,
    pub base_mp_cost: u16,
    pub cost_restriction_flags: u8,
    pub sort_rank: u16,
    pub name: &'a str,
    pub help: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellCatalogLookupError {
    MissingMetadata(SpellId),
    MissingText(SpellId),
}

#[derive(Debug, thiserror::Error)]
pub enum SpellCatalogError {
    #[error(transparent)]
    Resource(#[from] CommandTextError),
    #[error("cannot decode original spell metadata: {0}")]
    Metadata(#[from] SpellTableError),
    #[error("original spell metadata does not contain the complete qualified ID extent")]
    MetadataShape,
}

#[derive(Debug, Clone)]
pub struct OriginalSpellCatalog {
    metadata: BTreeMap<u16, SpellStatic>,
    names: MenuTextTable,
    help: MenuTextTable,
}

#[derive(Clone, Copy)]
struct CatalogSpec<'a> {
    metadata_hash: &'a str,
    names_hash: &'a str,
    help_hash: &'a str,
    metadata_count: usize,
    text_count: usize,
}

const SPEC: CatalogSpec<'static> = CatalogSpec {
    metadata_hash: "cea25d834e122d1d4caa38a044cb4f68a4085129b7732edd6df19a02817d5d16",
    names_hash: "de54143568c38b13112376b4d19638a6127136bffcfd089b9b4a79936ea2e534",
    help_hash: "f45765bbdba6cadd296f3d1931f05f980a05b13f40910feb9fd72a12cf271fdf",
    metadata_count: SPELL_METADATA_ENTRY_COUNT,
    text_count: SPELL_TEXT_SLOT_COUNT,
};

fn spell_text(
    bytes: &[u8],
    file_id: u32,
    sha256: &str,
    count: usize,
) -> Result<MenuTextTable, CommandTextError> {
    qualified_table(
        bytes,
        ResourceSpec {
            file_id,
            sha256,
            stride: None,
            count,
        },
    )
}

impl OriginalSpellCatalog {
    pub fn open(root: &DatRoot) -> Result<Self, SpellCatalogError> {
        let metadata = read_resource(root, SPELL_LIST_FILE_ID)?;
        let names = read_resource(root, SPELL_NAMES_FILE_ID)?;
        let help = read_resource(root, SPELL_HELP_FILE_ID)?;
        Self::from_bytes(&metadata, &names, &help)
    }

    /// Qualifies the three assets, without establishing whole-install behavior or learned membership.
    pub fn from_bytes(
        metadata: &[u8],
        names: &[u8],
        help: &[u8],
    ) -> Result<Self, SpellCatalogError> {
        Self::with_spec(metadata, names, help, SPEC)
    }

    fn with_spec(
        metadata: &[u8],
        names: &[u8],
        help: &[u8],
        spec: CatalogSpec<'_>,
    ) -> Result<Self, SpellCatalogError> {
        qualify_hash(metadata, SPELL_LIST_FILE_ID, spec.metadata_hash)?;
        let metadata = parse_spell_table(metadata)?;
        if metadata.len() != spec.metadata_count
            || metadata
                .keys()
                .copied()
                .enumerate()
                .any(|(index, id)| usize::from(id) != index + 1)
            || spec.metadata_count >= spec.text_count
        {
            return Err(SpellCatalogError::MetadataShape);
        }
        let names = spell_text(names, SPELL_NAMES_FILE_ID, spec.names_hash, spec.text_count)?;
        let help = spell_text(help, SPELL_HELP_FILE_ID, spec.help_hash, spec.text_count)?;
        Ok(Self {
            metadata,
            names,
            help,
        })
    }

    /// Returns the complete record from the qualified metadata asset, without learned or use permission.
    pub fn metadata(&self, id: SpellId) -> Result<&SpellStatic, SpellCatalogLookupError> {
        self.metadata
            .get(&id.0)
            .ok_or(SpellCatalogLookupError::MissingMetadata(id))
    }

    /// Reserved ID zero lacks metadata even when its text slot exists. Literal entries remain unchanged.
    pub fn entry(&self, id: SpellId) -> Result<SpellCatalogEntry<'_>, SpellCatalogLookupError> {
        let metadata = self.metadata(id)?;
        let name = self
            .names
            .get(id.0)
            .ok_or(SpellCatalogLookupError::MissingText(id))?;
        let help = self
            .help
            .get(id.0)
            .ok_or(SpellCatalogLookupError::MissingText(id))?;
        Ok(SpellCatalogEntry {
            category: metadata.magic_type,
            base_mp_cost: metadata.base_mp_cost,
            cost_restriction_flags: metadata.cost_restriction_flags,
            sort_rank: metadata.sort_rank,
            name,
            help,
        })
    }

    /// Counts metadata-backed entries, excluding the reserved text slot zero.
    pub fn len(&self) -> usize {
        self.metadata.len()
    }

    pub fn is_empty(&self) -> bool {
        self.metadata.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_item_text::{ENTRY_COUNT_OFFSET, ENTRY_SIZE_OFFSET, HEADER_SIZE_OFFSET, MAGIC};
    use crate::qualified_text::digest;
    use crate::spell_info::{SPELL_BLOCK_SIZE, SPELL_LIST_CHUNK_NAME, SPELL_LIST_SECTION_KIND};

    fn metadata(categories: &[u8]) -> Vec<u8> {
        metadata_with_cost(
            &categories
                .iter()
                .map(|&category| (category, 0, 0, 0, 0))
                .collect::<Vec<_>>(),
        )
    }

    fn metadata_with_cost(records: &[(u8, u16, u8, u8, u8)]) -> Vec<u8> {
        metadata_with_sort_rank(
            &records
                .iter()
                .map(|&(category, base, flags, cast, recast)| {
                    (category, base, flags, cast, recast, 0)
                })
                .collect::<Vec<_>>(),
        )
    }

    fn metadata_with_sort_rank(records: &[(u8, u16, u8, u8, u8, u16)]) -> Vec<u8> {
        let mut body = vec![0; SPELL_BLOCK_SIZE];
        for (index, (category, base, flags, cast, recast, rank)) in
            records.iter().copied().enumerate()
        {
            let mut block = vec![0u8; SPELL_BLOCK_SIZE];
            block[..2].copy_from_slice(&((index + 1) as u16).to_le_bytes());
            block[2] = category;
            block[10..12].copy_from_slice(&base.to_le_bytes());
            block[68] = flags;
            block[12] = cast;
            block[13] = recast;
            block[62..64].copy_from_slice(&rank.to_le_bytes());
            let factor = (block[2].count_ones() as i32 - block[11].count_ones() as i32
                + block[12].count_ones() as i32)
                % 5;
            let rotate = match factor {
                0 => 7,
                1 => 1,
                2 => 6,
                3 => 2,
                4 => 5,
                _ => 0,
            };
            for (offset, byte) in block.iter_mut().enumerate() {
                if ![2, 11, 12].contains(&offset) {
                    *byte = byte.rotate_left(rotate);
                }
            }
            body.extend(block);
        }
        assert_eq!(body.len() % 16, 0);
        let mut out = vec![0; 16];
        out[..4].copy_from_slice(&SPELL_LIST_CHUNK_NAME);
        let kind_size = (((body.len() + 16) / 16) as u32) << 7 | u32::from(SPELL_LIST_SECTION_KIND);
        out[4..8].copy_from_slice(&kind_size.to_le_bytes());
        out.extend(body);
        out
    }

    fn text(rows: &[&str]) -> Vec<u8> {
        let stride = 96;
        let mut bytes = vec![0; 64];
        bytes[..8].copy_from_slice(MAGIC);
        for (offset, value) in [
            (HEADER_SIZE_OFFSET, 64),
            (ENTRY_SIZE_OFFSET, stride),
            (ENTRY_COUNT_OFFSET, rows.len()),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes());
        }
        for row in rows {
            let mut entry = vec![0; stride];
            entry[..4].copy_from_slice(&1u32.to_le_bytes());
            entry[4..8].copy_from_slice(&12u32.to_le_bytes());
            entry[40..40 + row.len()].copy_from_slice(row.as_bytes());
            bytes.extend(entry);
        }
        bytes
    }

    fn synthetic(
        metadata: &[u8],
        names: &[u8],
        help: &[u8],
    ) -> Result<OriginalSpellCatalog, SpellCatalogError> {
        OriginalSpellCatalog::with_spec(
            metadata,
            names,
            help,
            CatalogSpec {
                metadata_hash: &digest(metadata),
                names_hash: &digest(names),
                help_hash: &digest(help),
                metadata_count: 3,
                text_count: 4,
            },
        )
    }

    #[test]
    fn qualified_entry_projects_literal_rank_without_reordering_ids() {
        for rank in [0u16, 255, 256, 65535] {
            let catalog = synthetic(
                &metadata_with_sort_rank(&[
                    (1, 8, 1, 4, 20, rank),
                    (1, 0, 0, 0, 0, 0),
                    (1, 0, 0, 0, 0, 65535),
                ]),
                &text(&["Reserved", "First", "Second", "Third"]),
                &text(&["Reserved", "Help", "", ""]),
            )
            .unwrap();
            let entry = catalog.entry(SpellId(1)).unwrap();
            assert_eq!(entry.sort_rank, rank);
            assert_eq!(catalog.metadata(SpellId(1)).unwrap().sort_rank, rank);
            assert_eq!(
                (entry.name, entry.base_mp_cost, entry.cost_restriction_flags),
                ("First", 8, 1)
            );
            assert_eq!(catalog.entry(SpellId(2)).unwrap().sort_rank, 0);
            assert_eq!(catalog.entry(SpellId(3)).unwrap().sort_rank, 65535);
        }
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell assets"]
    fn canonical_spell_sort_ranks_match_recorded_five_examples() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let catalog = OriginalSpellCatalog::open(&root).unwrap();
        for (id, rank) in [(1, 1), (2, 2), (12, 16), (13, 17), (93, 12)] {
            assert_eq!(
                catalog.metadata(SpellId(id)).unwrap().sort_rank,
                rank,
                "spell{id}"
            );
            assert_eq!(
                catalog.entry(SpellId(id)).unwrap().sort_rank,
                rank,
                "spell{id}"
            );
        }
    }

    #[test]
    fn qualified_ids_join_categories_and_literal_text_without_offsets() {
        let catalog = synthetic(
            &metadata(&[1, 0, 8]),
            &text(&["Reserved", "Twin", ".", ""]),
            &text(&["Reserved", "Help one", ".", ""]),
        )
        .unwrap();
        assert_eq!(catalog.len(), 3);
        assert!(!catalog.is_empty());
        for (id, category, name, help) in [
            (1, MagicType::WhiteMagic, "Twin", "Help one"),
            (2, MagicType::None, ".", "."),
            (3, MagicType::Trust, "", ""),
        ] {
            assert_eq!(
                catalog.entry(SpellId(id)),
                Ok(SpellCatalogEntry {
                    category,
                    base_mp_cost: 0,
                    cost_restriction_flags: 0,
                    sort_rank: 0,
                    name,
                    help
                })
            );
        }
        for id in [0, 4, u16::MAX] {
            assert_eq!(
                catalog.entry(SpellId(id)),
                Err(SpellCatalogLookupError::MissingMetadata(SpellId(id)))
            );
        }
    }

    #[test]
    fn qualified_catalog_retains_full_metadata_and_cost_bits_for_literal_rows() {
        let catalog = synthetic(
            &metadata_with_cost(&[
                (1, 0, 0, 4, 8),
                (2, u16::MAX, u8::MAX, 8, 20),
                (8, 666, 128, 2, 3),
            ]),
            &text(&["Reserved", "Zero", "dummy", "."]),
            &text(&["Reserved", "Help", "Literal dummy", "."]),
        )
        .unwrap();
        for (id, base, flags) in [(1, 0, 0), (2, u16::MAX, u8::MAX), (3, 666, 128)] {
            let entry = catalog.entry(SpellId(id)).unwrap();
            assert_eq!(
                (entry.base_mp_cost, entry.cost_restriction_flags),
                (base, flags)
            );
        }
        assert_eq!(
            (
                catalog.metadata(SpellId(2)).unwrap().cast_time_ms,
                catalog.metadata(SpellId(2)).unwrap().recast_ms
            ),
            (2000, 5000)
        );
        assert_eq!(catalog.entry(SpellId(2)).unwrap().name, "dummy");
        assert_eq!(catalog.entry(SpellId(3)).unwrap().name, ".");
        assert_eq!(
            catalog.entry(SpellId(0)),
            Err(SpellCatalogLookupError::MissingMetadata(SpellId(0)))
        );
    }

    #[test]
    fn source_hash_metadata_and_text_shape_rejections_never_publish_partial_catalog() {
        let metadata = metadata(&[1, 2, 8]);
        let names = text(&["Zero", "One", "Two", "Three"]);
        let help = text(&["Zero", "Help one", "Help two", "Help three"]);
        let mh = digest(&metadata);
        let nh = digest(&names);
        let hh = digest(&help);
        let spec = CatalogSpec {
            metadata_hash: &mh,
            names_hash: &nh,
            help_hash: &hh,
            metadata_count: 3,
            text_count: 4,
        };
        assert!(matches!(
            OriginalSpellCatalog::from_bytes(&metadata, &names, &help),
            Err(SpellCatalogError::Resource(
                CommandTextError::WrongResource {
                    file_id: SPELL_LIST_FILE_ID,
                    ..
                }
            ))
        ));
        for (m, n, h, expected_id) in [
            (&[][..], &names[..], &help[..], SPELL_LIST_FILE_ID),
            (&metadata[..], &[][..], &help[..], SPELL_NAMES_FILE_ID),
            (&metadata[..], &names[..], &names[..], SPELL_HELP_FILE_ID),
        ] {
            assert!(
                matches!(OriginalSpellCatalog::with_spec(m, n, h, spec), Err(SpellCatalogError::Resource(CommandTextError::WrongResource { file_id, .. })) if file_id == expected_id)
            );
        }
        assert!(matches!(
            synthetic(&[], &names, &help),
            Err(SpellCatalogError::Metadata(_))
        ));
        assert!(matches!(
            synthetic(&metadata, &text(&["Short"]), &help),
            Err(SpellCatalogError::Resource(CommandTextError::Shape {
                file_id: SPELL_NAMES_FILE_ID
            }))
        ));
        let mut malformed = names.clone();
        malformed[0] ^= 1;
        assert!(matches!(
            synthetic(&metadata, &malformed, &help),
            Err(SpellCatalogError::Resource(CommandTextError::Parse {
                file_id: SPELL_NAMES_FILE_ID,
                ..
            }))
        ));
        for (offset, value) in [(ENTRY_SIZE_OFFSET, 0u32), (HEADER_SIZE_OFFSET, 32u32)] {
            let mut malformed = names.clone();
            malformed[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(matches!(
                synthetic(&metadata, &malformed, &help),
                Err(SpellCatalogError::Resource(CommandTextError::Shape {
                    file_id: SPELL_NAMES_FILE_ID
                }))
            ));
        }
        let mut truncated = help.clone();
        truncated.pop();
        assert!(matches!(
            synthetic(&metadata, &names, &truncated),
            Err(SpellCatalogError::Resource(CommandTextError::Shape {
                file_id: SPELL_HELP_FILE_ID
            }))
        ));
        let mut missing_id = metadata.clone();
        missing_id[16 + 2 * SPELL_BLOCK_SIZE..16 + 3 * SPELL_BLOCK_SIZE].fill(0);
        assert!(matches!(
            synthetic(&missing_id, &names, &help),
            Err(SpellCatalogError::MetadataShape)
        ));
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell assets"]
    fn canonical_spell_catalog_has_all_metadata_ids_and_observed_eight_category_text() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let catalog = OriginalSpellCatalog::open(&root).unwrap();
        assert_eq!(catalog.len(), SPELL_METADATA_ENTRY_COUNT);
        for id in 1..=1023 {
            catalog.entry(SpellId(id)).unwrap();
        }
        for id in [0, 1024, u16::MAX] {
            assert_eq!(
                catalog.entry(SpellId(id)),
                Err(SpellCatalogLookupError::MissingMetadata(SpellId(id)))
            );
        }
        for (id, category, name, help) in [
            (1, MagicType::WhiteMagic, "Cure", "Restores target's HP. Afflatus Solace: Grants the effect of \"Stoneskin.\""),
            (144, MagicType::BlackMagic, "Fire", "Deals fire damage to an enemy."),
            (368, MagicType::Songs, "Foe Requiem", "Deals sonic damage to enemies."),
            (320, MagicType::Ninjutsu, "Katon: Ichi", "Uses the ninja tool \"uchitake.\" Deals fire damage to an enemy and lowers its resistance against water."),
            (288, MagicType::Summoning, "Fire Spirit", "Summons a Fire Spirit to fight by your side."),
            (513, MagicType::BlueMagic, "Venom Shell", "Poisons enemies within range and gradually reduces their HP."),
            (768, MagicType::Geomancy, "Indi-Regen", "Gradually restores HP for party members within range."),
            (898, MagicType::Trust, "Kupipi", "Calls an alter ego of Kupipi."),
            (338, MagicType::Ninjutsu, "Utsusemi: Ichi", "Uses the ninja tool \"shihei.\" Creates shadow images that each absorb a single attack directed at you."),
            (512, MagicType::BlueMagic, "dummy", "a line help text"),
        ] {
            let entry = catalog.entry(SpellId(id)).unwrap();
            assert_eq!((entry.category, entry.name, entry.help), (category, name, help));
        }
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell assets"]
    fn canonical_spell_cost_fields_match_all_twenty_one_recorded_examples() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let catalog = OriginalSpellCatalog::open(&root).unwrap();
        assert_eq!(catalog.len(), 1023);
        for (id, category, name, base, flags) in [
            (1, MagicType::WhiteMagic, "Cure", 8, 1),
            (144, MagicType::BlackMagic, "Fire", 7, 0),
            (368, MagicType::Songs, "Foe Requiem", 0, 0),
            (338, MagicType::Ninjutsu, "Utsusemi: Ichi", 0, 0),
            (288, MagicType::Summoning, "Fire Spirit", 10, 0),
            (513, MagicType::BlueMagic, "Venom Shell", 86, 0),
            (768, MagicType::Geomancy, "Indi-Regen", 37, 0),
            (898, MagicType::Trust, "Kupipi", 0, 0),
            (220, MagicType::BlackMagic, "Poison", 5, 2),
            (14, MagicType::WhiteMagic, "Poisona", 8, 5),
            (253, MagicType::BlackMagic, "Sleep", 19, 6),
            (478, MagicType::WhiteMagic, "Embrava", 1, 9),
            (502, MagicType::BlackMagic, "Kaustra", 1, 10),
            (218, MagicType::BlackMagic, "Meteor", 418, 16),
            (798, MagicType::Geomancy, "Geo-Regen", 74, 32),
            (828, MagicType::BlackMagic, "Fira", 93, 64),
            (367, MagicType::BlackMagic, "Death", 1, 128),
            (893, MagicType::WhiteMagic, "Full Cure", 1, 128),
            (503, MagicType::BlackMagic, "Impact", 666, 0),
            (512, MagicType::BlueMagic, "dummy", 1, 0),
            (1023, MagicType::Trust, ".", 0, 0),
        ] {
            let entry = catalog.entry(SpellId(id)).unwrap();
            assert_eq!(
                (
                    entry.category,
                    entry.name,
                    entry.base_mp_cost,
                    entry.cost_restriction_flags
                ),
                (category, name, base, flags),
                "spell {id}"
            );
        }
        for id in [0, 1024, u16::MAX] {
            assert_eq!(
                catalog.entry(SpellId(id)),
                Err(SpellCatalogLookupError::MissingMetadata(SpellId(id)))
            );
        }
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell assets"]
    fn canonical_spell_job_target_fields_match_all_twenty_nine_recorded_examples() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let catalog = OriginalSpellCatalog::open(&root).unwrap();
        type Example<'a> = (u16, &'a str, u32, u16, &'a [(u8, u16)]);
        let examples: &[Example<'_>] = &[
            (0, "(NULL)", 0, 63, &[]),
            (
                1,
                "Cure",
                0,
                63,
                &[(3, 1), (5, 3), (7, 5), (20, 5), (23, 1)],
            ),
            (
                2,
                "Cure II",
                0,
                63,
                &[(3, 11), (5, 14), (7, 17), (20, 17), (23, 11)],
            ),
            (7, "Curaga", 0, 5, &[(3, 16), (23, 16)]),
            (12, "Raise", 0, 157, &[(3, 25), (5, 38), (7, 50), (20, 35)]),
            (14, "Poisona", 0, 29, &[(3, 6), (20, 10), (23, 6)]),
            (21, "Holy", 0, 32, &[(3, 50), (7, 55), (23, 50)]),
            (
                53,
                "Blink",
                0,
                1,
                &[(3, 19), (5, 23), (20, 29), (22, 35), (23, 19)],
            ),
            (
                144,
                "Fire",
                0,
                32,
                &[(4, 13), (5, 19), (8, 23), (20, 16), (21, 19), (23, 13)],
            ),
            (
                148,
                "Fire V",
                2097184,
                32,
                &[(4, 86), (5, 100), (20, 91), (21, 100), (23, 86)],
            ),
            (288, "Fire Spirit", 0, 1, &[(15, 1)]),
            (338, "Utsusemi: Ichi", 0, 1, &[(13, 12), (23, 12)]),
            (340, "Utsusemi: San", 8192, 1, &[(13, 100), (23, 62)]),
            (367, "Death", 16, 32, &[(4, 1200)]),
            (368, "Foe Requiem", 0, 32, &[(10, 7), (23, 7)]),
            (493, "Temper", 4194304, 1, &[(5, 95), (22, 550), (23, 95)]),
            (512, "dummy", 0, 32, &[]),
            (513, "Venom Shell", 0, 32, &[(16, 42)]),
            (768, "Indi-Regen", 0, 1, &[(21, 15), (23, 15)]),
            (848, "Reraise IV", 8, 1, &[(3, 100)]),
            (855, "Enlight II", 128, 1, &[(7, 100)]),
            (856, "Endark II", 256, 1, &[(8, 100)]),
            (857, "Sandstorm II", 1048576, 5, &[(20, 100)]),
            (865, "Fira III", 2097152, 32, &[(21, 1200)]),
            (871, "Fire Threnody II", 1024, 32, &[(10, 100)]),
            (881, "Aspir III", 2097168, 32, &[(4, 550), (21, 550)]),
            (882, "Distract III", 32, 32, &[(5, 550)]),
            (
                898,
                "Kupipi",
                0,
                1,
                &[
                    (1, 1),
                    (2, 1),
                    (3, 1),
                    (4, 1),
                    (5, 1),
                    (6, 1),
                    (7, 1),
                    (8, 1),
                    (9, 1),
                    (10, 1),
                    (11, 1),
                    (12, 1),
                    (13, 1),
                    (14, 1),
                    (15, 1),
                    (16, 1),
                    (17, 1),
                    (18, 1),
                    (19, 1),
                    (20, 1),
                    (21, 1),
                    (22, 1),
                ],
            ),
            (1023, ".", 0, 1, &[]),
        ];
        assert_eq!(examples.len(), 29);
        for &(id, name, mask, target, requirements) in examples {
            if id == 0 {
                assert_eq!(
                    catalog.metadata(SpellId(id)),
                    Err(SpellCatalogLookupError::MissingMetadata(SpellId(id)))
                );
                continue;
            }
            let record = catalog.metadata(SpellId(id)).unwrap();
            let mut levels = [65535; 24];
            for &(job, value) in requirements {
                levels[usize::from(job)] = value;
            }
            assert_eq!(record.required_levels_by_job, levels, "spell{id}");
            for code in 0..24 {
                assert_eq!(
                    record.required_level_for_job(code),
                    Some(levels[usize::from(code)]),
                    "spell{id}/job{code}"
                );
            }
            assert_eq!(record.required_level_for_job(24), None);
            assert_eq!(record.required_level_for_job(u8::MAX), None);
            assert_eq!(record.job_permission_mask, mask, "spell{id}");
            assert_eq!(record.raw_target_specification, target, "spell{id}");
            assert_eq!(catalog.entry(SpellId(id)).unwrap().name, name);
        }
        for id in [0, 1024, u16::MAX] {
            assert_eq!(
                catalog.metadata(SpellId(id)),
                Err(SpellCatalogLookupError::MissingMetadata(SpellId(id)))
            );
        }
        for (id, name) in [(512, "dummy"), (1023, ".")] {
            assert_eq!(catalog.entry(SpellId(id)).unwrap().name, name);
            assert_eq!(
                catalog
                    .metadata(SpellId(id))
                    .unwrap()
                    .required_levels_by_job,
                [65535; 24]
            );
        }
        assert_eq!(
            catalog
                .metadata(SpellId(1))
                .unwrap()
                .required_level_for_job(3),
            Some(1)
        );
        assert_eq!(
            catalog
                .metadata(SpellId(2))
                .unwrap()
                .required_level_for_job(3),
            Some(11)
        );
    }
}
