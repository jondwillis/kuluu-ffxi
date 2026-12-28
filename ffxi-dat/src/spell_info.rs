use std::collections::BTreeMap;
use std::path::Path;

use crate::archive::DatRoot;
use crate::chunk;
use crate::le_read::read_u16_le;

// research/xim SpellListSection.kt + DatResource.kt: the retail client reads its own
// spell table from a DAT container whose spell list lives in a section of type
// 0x49 (S49_SpellList). Each spell is a 0x64-byte block obfuscated with the
// per-block rotate scheme in research/xim BlockDecoder.kt.

/// VTABLE/FTABLE file id of the spell table.
pub const SPELL_LIST_FILE_ID: u32 = 81;

/// Where [`SPELL_LIST_FILE_ID`] resolved on the horizonxi-2023 and
/// retail-2026-09 [`crate::client_profile::KNOWN_CLIENTS`] rows; the fallback
/// for a root whose VTABLE/FTABLE cannot place the id, pinned against every
/// install by `ffxi-dat/tests/fixed_dat_ids.rs`.
const SPELL_DAT_ERA_ROM_PATH: &str = "ROM/118/114.DAT";

pub const SPELL_LIST_SECTION_KIND: u8 = 0x49;

pub const SPELL_LIST_CHUNK_NAME: [u8; 4] = *b"mgc_";

pub const SPELL_BLOCK_SIZE: usize = 0x64;

// research/xim SpellListSection.kt SpellInfo.toFrames: castTime/recastDelay are stored
// in units of 0.25s.
const CAST_UNIT_MS: u32 = 250;

// The word at 0x00 is both the block's position and the LSB spell id the client's cast
// lookup keys on; the word at 0x3E (xim's "id") is a per-build menu ordinal that differs
// between horizonxi-2023 and retail-2026-09, so it is not the key.
const OFF_SPELL_ID: usize = 0x00;
const OFF_MAGIC_TYPE: usize = 0x02;
const OFF_CAST_TIME: usize = 0x0C;
const OFF_RECAST: usize = 0x0D;
// Decoded DAT fields qualified in docs/spell-cost-metadata-observations.json.
const OFF_BASE_MP_COST: usize = 10;
const OFF_COST_RESTRICTION_FLAGS: usize = 68;
// Decoded DAT fields qualified in docs/spell-job-target-metadata-observations.json.
const OFF_REQUIRED_LEVELS_BY_JOB: usize = 14;
const OFF_JOB_PERMISSION_MASK: usize = 92;
const OFF_RAW_TARGET_SPECIFICATION: usize = 6;
// Literal rank qualified in docs/magic-two-row-sort-observations.json.
const OFF_SORT_RANK: usize = 62;
// Literal icon selectors qualified in docs/catalogue-art-bindings-observations.json.
const OFF_PRIMARY_ICON_SELECTOR: usize = 64;
const OFF_ALTERNATE_ICON_SELECTOR: usize = 66;
// Area fields, qualified against the server's `spell_list.radius` values and the
// reference ring in docs/area-cursor-hostile-radius-paired-observations-20261208.json.
const OFF_AREA_RADIUS_CODE: usize = 70;
const OFF_AREA_SHAPE: usize = 71;
/// Index into [`crate::command_range`], qualified in
/// docs/sub-target-range-colour-research-implement-d433-w345-20261228.md.
const OFF_RANGE_CODE: usize = 69;
/// Shape word of a circle centred on the target.
const AREA_SHAPE_CIRCLE: u8 = 1;
const ROTATE_KEY_BYTES: [usize; 3] = [0x02, 0x0B, 0x0C];

// research/xim SpellListSection.kt MagicType — the client's own cast-animation class,
// distinct from the LSB magic *skill*. Enfeebling is split across White/Black here.
// Not LSB's SPELLGROUP order (vendor/server/src/map/spell.h SPELLGROUP): only Black,
// Ninjutsu, Geomancy and Trust share a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MagicType {
    None,
    WhiteMagic,
    BlackMagic,
    Summoning,
    Ninjutsu,
    Songs,
    BlueMagic,
    Geomancy,
    Trust,
}

impl MagicType {
    fn from_u16(v: u16) -> MagicType {
        match v {
            1 => MagicType::WhiteMagic,
            2 => MagicType::BlackMagic,
            3 => MagicType::Summoning,
            4 => MagicType::Ninjutsu,
            5 => MagicType::Songs,
            6 => MagicType::BlueMagic,
            7 => MagicType::Geomancy,
            8 => MagicType::Trust,
            _ => MagicType::None,
        }
    }

    // research/xim DatResource.kt::castSuffix — the cast-motion clip is "ca"+suffix.
    pub fn cast_suffix(self) -> Option<&'static str> {
        Some(match self {
            MagicType::None => return None,
            MagicType::WhiteMagic => "wh",
            MagicType::BlackMagic => "bk",
            MagicType::Summoning => "sm",
            MagicType::Ninjutsu => "nj",
            MagicType::Songs => "so",
            MagicType::BlueMagic => "bl",
            MagicType::Geomancy => "ge",
            MagicType::Trust => "fa",
        })
    }
}

/// Decoded record fields; the consuming asset adapter owns source qualification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpellStatic {
    pub magic_type: MagicType,
    /// Literal unmodified scalar; zero is valid and no installed maximum is imposed.
    pub base_mp_cost: u16,
    /// Full decoded byte, without interpreting unknown bits or assigning permission.
    pub cost_restriction_flags: u8,
    /// Literal words indexed by original job code; 65535 remains a present value.
    pub required_levels_by_job: [u16; 24],
    /// Full raw mask, distinct from cost restriction flags; zero does not mean unavailable.
    pub job_permission_mask: u32,
    /// Full decoded target word, preserving unnamed bits without applying target policy.
    pub raw_target_specification: u16,
    /// Literal catalogue rank, without applying menu ordering or collision policy.
    pub sort_rank: u16,
    /// Full literal word; the primary path does not use the alternate family split.
    pub primary_icon_selector: u16,
    /// Full literal word, including the 65535 fallback marker.
    pub alternate_icon_selector: u16,
    /// Literal preparation scalar, separate from the enhanced duration conversion.
    pub preparation_scalar: u8,
    /// Index into the client's distance table. Zero is no area.
    pub area_radius_code: u8,
    /// Area form. Only the circle around the target is qualified.
    pub area_shape: u8,
    /// Index into the client's distance table for the casting range.
    pub range_code: u8,
    pub cast_time_ms: u32,
    pub recast_ms: u32,
}

impl SpellStatic {
    pub fn icon_selectors(&self) -> crate::catalogue_icons::CatalogueIconSelectors {
        crate::catalogue_icons::CatalogueIconSelectors {
            primary: self.primary_icon_selector,
            alternate: self.alternate_icon_selector,
        }
    }

    /// Returns the literal word for original job codes 0 through 23, without assigning eligibility.
    pub fn required_level_for_job(&self, job_code: u8) -> Option<u16> {
        self.required_levels_by_job
            .get(usize::from(job_code))
            .copied()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SpellTableError {
    #[error("no kind 0x{SPELL_LIST_SECTION_KIND:02X} chunk named {}", String::from_utf8_lossy(&SPELL_LIST_CHUNK_NAME))]
    SectionMissing,
    #[error("spell list data is {len} bytes, not a multiple of {SPELL_BLOCK_SIZE}")]
    UnalignedData { len: usize },
    #[error("block {position} decodes to spell id {spell_id}, not its own position")]
    IndexMismatch { position: usize, spell_id: u16 },
}

// research/xim BlockDecoder.kt: the rotate amount is chosen from the popcount of three
// key bytes (0x02, 0x0B, 0x0C), which are themselves left un-rotated.
fn decode_block(block: &mut [u8]) {
    let pop = |b: u8| b.count_ones() as i32;
    // The count can be negative; its magnitude selects the rotation
    // (docs/spell-preparation-budget-observations.json signed_rotation_retrial).
    let factor = (pop(block[0x02]) - pop(block[0x0B]) + pop(block[0x0C])).unsigned_abs();
    let rotate = match factor % 5 {
        0 => 7,
        1 => 1,
        2 => 6,
        3 => 2,
        _ => 5,
    };
    for (i, b) in block.iter_mut().enumerate() {
        if ROTATE_KEY_BYTES.contains(&i) {
            continue;
        }
        *b = b.rotate_right(rotate);
    }
}

fn is_spell_list_chunk(c: &chunk::Chunk<'_>) -> bool {
    c.kind == SPELL_LIST_SECTION_KIND && c.name == SPELL_LIST_CHUNK_NAME
}

pub fn parse_spell_table(dat_bytes: &[u8]) -> Result<BTreeMap<u16, SpellStatic>, SpellTableError> {
    let section = chunk::walk(dat_bytes)
        .filter_map(|r| r.ok())
        .find(is_spell_list_chunk)
        .ok_or(SpellTableError::SectionMissing)?;
    if section.data.len() % SPELL_BLOCK_SIZE != 0 {
        return Err(SpellTableError::UnalignedData {
            len: section.data.len(),
        });
    }

    let mut table = BTreeMap::new();
    for (position, raw) in section
        .data
        .as_chunks::<SPELL_BLOCK_SIZE>()
        .0
        .iter()
        .enumerate()
    {
        let mut block = raw.to_vec();
        decode_block(&mut block);
        let spell_id = read_u16_le(&block, OFF_SPELL_ID).unwrap_or(0);
        if spell_id == 0 {
            continue;
        }
        if usize::from(spell_id) != position {
            return Err(SpellTableError::IndexMismatch { position, spell_id });
        }
        let magic_type = MagicType::from_u16(read_u16_le(&block, OFF_MAGIC_TYPE).unwrap_or(0));
        let cast_time_ms = block[OFF_CAST_TIME] as u32 * CAST_UNIT_MS;
        let recast_ms = block[OFF_RECAST] as u32 * CAST_UNIT_MS;
        table.insert(
            spell_id,
            SpellStatic {
                magic_type,
                base_mp_cost: u16::from_le_bytes([
                    block[OFF_BASE_MP_COST],
                    block[OFF_BASE_MP_COST + 1],
                ]),
                cost_restriction_flags: block[OFF_COST_RESTRICTION_FLAGS],
                required_levels_by_job: std::array::from_fn(|job| {
                    let offset = OFF_REQUIRED_LEVELS_BY_JOB + job * 2;
                    u16::from_le_bytes([block[offset], block[offset + 1]])
                }),
                job_permission_mask: u32::from_le_bytes(
                    block[OFF_JOB_PERMISSION_MASK..OFF_JOB_PERMISSION_MASK + 4]
                        .try_into()
                        .unwrap(),
                ),
                raw_target_specification: u16::from_le_bytes([
                    block[OFF_RAW_TARGET_SPECIFICATION],
                    block[OFF_RAW_TARGET_SPECIFICATION + 1],
                ]),
                sort_rank: u16::from_le_bytes([block[OFF_SORT_RANK], block[OFF_SORT_RANK + 1]]),
                primary_icon_selector: u16::from_le_bytes([
                    block[OFF_PRIMARY_ICON_SELECTOR],
                    block[OFF_PRIMARY_ICON_SELECTOR + 1],
                ]),
                alternate_icon_selector: u16::from_le_bytes([
                    block[OFF_ALTERNATE_ICON_SELECTOR],
                    block[OFF_ALTERNATE_ICON_SELECTOR + 1],
                ]),
                preparation_scalar: block[OFF_CAST_TIME],
                area_radius_code: block[OFF_AREA_RADIUS_CODE],
                area_shape: block[OFF_AREA_SHAPE],
                range_code: block[OFF_RANGE_CODE],
                cast_time_ms,
                recast_ms,
            },
        );
    }
    Ok(table)
}

impl SpellStatic {
    /// Radius in yalms of the circle around the target, for the qualified codes.
    pub fn area_circle_yalms(&self) -> Option<u8> {
        if self.area_shape != AREA_SHAPE_CIRCLE {
            return None;
        }
        match self.area_radius_code {
            3 => Some(4),
            4 => Some(5),
            8 => Some(10),
            11 => Some(16),
            _ => None,
        }
    }
}

/// The retail spell table, keyed by spell id. Empty if the DAT is missing/malformed,
/// so a partial install degrades to the LSB-derived fallback at the call site.
#[derive(Default)]
pub struct SpellTable {
    spells: BTreeMap<u16, SpellStatic>,
}

impl SpellTable {
    /// Overlay-aware: resolves [`SPELL_LIST_FILE_ID`] through the install's
    /// VTABLE/FTABLE, falling back to the era ROM path only when the tables
    /// cannot place it.
    pub fn open_from_root(root: &DatRoot) -> SpellTable {
        let path = match root.resolve(SPELL_LIST_FILE_ID) {
            Ok(loc) => loc.path_under(root),
            Err(e) => {
                let fallback = root.root().join(SPELL_DAT_ERA_ROM_PATH);
                eprintln!(
                    "spell table: file id {SPELL_LIST_FILE_ID} unresolved under {} ({e}); using {}",
                    root.root().display(),
                    fallback.display()
                );
                fallback
            }
        };
        Self::open_path(&path)
    }

    /// For a caller holding only a path: the install's own tables place the id,
    /// and a directory carrying none (a synthetic fixture) falls back to the
    /// era ROM path.
    pub fn open(root_dir: &Path) -> SpellTable {
        match DatRoot::open(root_dir) {
            Ok(root) => Self::open_from_root(&root),
            Err(_) => Self::open_path(&root_dir.join(SPELL_DAT_ERA_ROM_PATH)),
        }
    }

    fn open_path(path: &Path) -> SpellTable {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("spell table: {} unreadable ({e})", path.display());
                return SpellTable::default();
            }
        };
        match parse_spell_table(&bytes) {
            Ok(spells) => SpellTable { spells },
            Err(e) => {
                eprintln!("spell table: {} rejected ({e})", path.display());
                SpellTable::default()
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.spells.is_empty()
    }

    pub fn lookup(&self, spell_id: u16) -> Option<SpellStatic> {
        self.spells.get(&spell_id).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::CHUNK_KIND_MASK;
    use crate::ftable::SubPath;

    #[test]
    fn magic_type_suffixes_match_xim() {
        assert_eq!(MagicType::WhiteMagic.cast_suffix(), Some("wh"));
        assert_eq!(MagicType::BlackMagic.cast_suffix(), Some("bk"));
        assert_eq!(MagicType::Trust.cast_suffix(), Some("fa"));
        assert_eq!(MagicType::None.cast_suffix(), None);
    }

    // Round-trips a block through the exact rotate-left inverse of decode_block so the
    // decoder is pinned without needing the (asset-free) retail DAT.
    fn encode_block(fields: &[(usize, u8)]) -> Vec<u8> {
        let mut plain = vec![0u8; SPELL_BLOCK_SIZE];
        for &(off, v) in fields {
            plain[off] = v;
        }
        // Pick a rotate by seeding the three key bytes, then invert (rotate_left) the
        // non-key bytes so decode_block(rotate_right) reproduces `plain`.
        let pop = |b: u8| b.count_ones() as i32;
        let factor = (pop(plain[0x02]) - pop(plain[0x0B]) + pop(plain[0x0C])).unsigned_abs();
        let rotate = match factor % 5 {
            0 => 7,
            1 => 1,
            2 => 6,
            3 => 2,
            _ => 5,
        };
        let mut enc = plain.clone();
        for (i, b) in enc.iter_mut().enumerate() {
            if ROTATE_KEY_BYTES.contains(&i) {
                continue;
            }
            *b = b.rotate_left(rotate);
        }
        enc
    }

    /// Retail chunk walker (crate::chunk::ChunkWalker): a 16-byte header whose size
    /// field counts 16-byte units; only the name word and the kind/size word are used.
    const CHUNK_HEADER_BYTES: usize = 16;
    const CHUNK_HEADER_USED_BYTES: usize = SPELL_LIST_CHUNK_NAME.len() + size_of::<u32>();

    fn synth_chunk(name: &[u8; 4], kind: u8, body: &[u8]) -> Vec<u8> {
        let total = CHUNK_HEADER_BYTES + body.len();
        let padded_total = total.div_ceil(CHUNK_HEADER_BYTES) * CHUNK_HEADER_BYTES;
        let size_units = (padded_total / CHUNK_HEADER_BYTES) as u32;
        let value = (size_units << 7) | (kind as u32 & CHUNK_KIND_MASK);
        let mut out = Vec::with_capacity(padded_total);
        out.extend_from_slice(name);
        out.extend_from_slice(&value.to_le_bytes());
        out.extend(std::iter::repeat_n(
            0u8,
            CHUNK_HEADER_BYTES - CHUNK_HEADER_USED_BYTES,
        ));
        out.extend_from_slice(body);
        out.extend(std::iter::repeat_n(0u8, padded_total - total));
        out
    }

    fn synthetic_static() -> SpellStatic {
        SpellStatic {
            magic_type: MagicType::None,
            base_mp_cost: 0,
            cost_restriction_flags: 0,
            required_levels_by_job: [0; 24],
            job_permission_mask: 0,
            raw_target_specification: 0,
            sort_rank: 0,
            primary_icon_selector: 0,
            alternate_icon_selector: 0,
            preparation_scalar: 0,
            area_radius_code: 0,
            area_shape: 0,
            range_code: 0,
            cast_time_ms: 0,
            recast_ms: 0,
        }
    }

    #[test]
    fn only_a_circle_around_the_target_has_a_radius() {
        let spell = |area_radius_code, area_shape| SpellStatic {
            area_radius_code,
            area_shape,
            ..synthetic_static()
        };
        assert_eq!(spell(8, 1).area_circle_yalms(), Some(10));
        assert_eq!(spell(11, 1).area_circle_yalms(), Some(16));
        assert_eq!(spell(3, 1).area_circle_yalms(), Some(4));
        assert_eq!(spell(4, 3).area_circle_yalms(), None);
        assert_eq!(spell(0, 0).area_circle_yalms(), None);
    }

    #[test]
    fn preparation_scalar_preserves_every_literal_byte_without_changing_duration_conversion() {
        for scalar in 0..=u8::MAX {
            let data = synth_spell_list(&[
                encode_spell(0, 0, 0, 0),
                encode_spell(1, 1, scalar, 8),
                encode_spell(2, 1, 8, 8),
                encode_spell(3, 1, 2, 8),
            ]);
            let table = parse_spell_table(&data).unwrap();
            assert_eq!(table[&1].preparation_scalar, scalar);
            assert_eq!(table[&1].cast_time_ms, u32::from(scalar) * CAST_UNIT_MS);
            assert_eq!(table[&2].preparation_scalar, 8);
            assert_eq!(table[&3].preparation_scalar, 2);
        }
    }

    #[test]
    fn the_range_code_is_the_byte_before_the_area_code() {
        let mut blocks = well_formed_blocks();
        blocks[1] = encode_block(&[(OFF_SPELL_ID, 1), (69, 12), (OFF_AREA_RADIUS_CODE, 8)]);
        let record = parse_spell_table(&synth_spell_list(&blocks)).unwrap()[&1];
        assert_eq!(record.range_code, 12);
        assert_eq!(record.area_radius_code, 8);
    }

    fn encode_spell(position: u16, magic_type: u8, cast: u8, recast: u8) -> Vec<u8> {
        let [lo, hi] = position.to_le_bytes();
        encode_block(&[
            (OFF_SPELL_ID, lo),
            (OFF_SPELL_ID + 1, hi),
            (OFF_MAGIC_TYPE, magic_type),
            (OFF_CAST_TIME, cast),
            (OFF_RECAST, recast),
        ])
    }

    /// The body is kept a whole number of header-sized units so chunk padding stays
    /// out of the block grid.
    const SYNTH_BLOCKS: usize = 4;
    const _: () = assert!((SYNTH_BLOCKS * SPELL_BLOCK_SIZE).is_multiple_of(CHUNK_HEADER_BYTES));

    fn synth_spell_list(blocks: &[Vec<u8>]) -> Vec<u8> {
        assert_eq!(blocks.len(), SYNTH_BLOCKS);
        let body: Vec<u8> = blocks.concat();
        synth_chunk(&SPELL_LIST_CHUNK_NAME, SPELL_LIST_SECTION_KIND, &body)
    }

    fn well_formed_blocks() -> Vec<Vec<u8>> {
        vec![
            vec![0u8; SPELL_BLOCK_SIZE],
            encode_spell(1, 1, 8, 20),
            encode_spell(2, 2, 2, 8),
            encode_spell(3, 8, 8, 40),
        ]
    }

    #[test]
    fn spell_sort_rank_preserves_full_word_without_changing_neighboring_metadata() {
        let mut fields = vec![
            (0, 2),
            (2, 1),
            (6, 0x34),
            (7, 0x12),
            (10, 8),
            (12, 4),
            (13, 20),
            (60, 0x78),
            (61, 0x56),
            (64, 0xBC),
            (65, 0x9A),
            (66, 0xF0),
            (67, 0xDE),
            (68, 0xA5),
            (92, 0x80),
            (95, 0xFF),
        ];
        let mut blocks = well_formed_blocks();
        blocks[2] = encode_block(&fields);
        let baseline = parse_spell_table(&synth_spell_list(&blocks)).unwrap()[&2];
        for rank in [0u16, 255, 256, 65535] {
            let [low, high] = rank.to_le_bytes();
            fields.extend([(62, low), (63, high)]);
            blocks[2] = encode_block(&fields);
            let record = parse_spell_table(&synth_spell_list(&blocks)).unwrap()[&2];
            let mut expected = baseline;
            expected.sort_rank = rank;
            assert_eq!(record, expected);
            assert_eq!(record.required_levels_by_job[23], 0x5678);
            assert_eq!(record.primary_icon_selector, 0x9ABC);
            assert_eq!(record.alternate_icon_selector, 0xDEF0);
        }
    }

    #[test]
    fn spell_icon_selectors_preserve_full_words_without_changing_legacy_decode() {
        for primary in [0u16, 64, 255, 256, 1000, 0x8000, u16::MAX] {
            for alternate in [0u16, 86, 999, 1000, 1062, u16::MAX] {
                let [primary_low, primary_high] = primary.to_le_bytes();
                let [alternate_low, alternate_high] = alternate.to_le_bytes();
                let mut blocks = well_formed_blocks();
                blocks[2] = encode_block(&[
                    (0, 2),
                    (2, 1),
                    (10, 8),
                    (68, 0xA5),
                    (12, 4),
                    (13, 20),
                    (64, primary_low),
                    (65, primary_high),
                    (66, alternate_low),
                    (67, alternate_high),
                ]);
                let table = parse_spell_table(&synth_spell_list(&blocks)).unwrap();
                let spell = table[&2];
                assert_eq!(
                    (spell.primary_icon_selector, spell.alternate_icon_selector),
                    (primary, alternate)
                );
                assert_eq!(
                    spell.icon_selectors(),
                    crate::catalogue_icons::CatalogueIconSelectors { primary, alternate }
                );
                assert_eq!(
                    (
                        spell.magic_type,
                        spell.base_mp_cost,
                        spell.cost_restriction_flags,
                        spell.cast_time_ms,
                        spell.recast_ms
                    ),
                    (MagicType::WhiteMagic, 8, 0xA5, 1000, 5000)
                );
            }
        }
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October spell assets"]
    fn canonical_spell_icon_selectors_cover_all_physical_records_and_conditional_resource_bounds() {
        use crate::catalogue_icons::{
            CatalogueIconFamily, CatalogueIconOption, CatalogueIconSelectors,
        };
        use crate::qualified_text::read_resource;
        use crate::spell_catalog::{
            OriginalSpellCatalog, SpellCatalogLookupError, SpellId, SPELL_HELP_FILE_ID,
            SPELL_NAMES_FILE_ID,
        };
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let bytes = read_resource(&root, SPELL_LIST_FILE_ID).unwrap();
        let names = read_resource(&root, SPELL_NAMES_FILE_ID).unwrap();
        let help = read_resource(&root, SPELL_HELP_FILE_ID).unwrap();
        let catalog = OriginalSpellCatalog::from_bytes(&bytes, &names, &help).unwrap();
        let section = chunk::walk(&bytes)
            .map(Result::unwrap)
            .find(is_spell_list_chunk)
            .unwrap();
        assert_eq!(section.data.len(), 1024 * 100);
        assert_eq!(catalog.len(), 1023);
        for (ordinal, raw) in section.data.as_chunks::<100>().0.iter().enumerate() {
            let mut decoded = raw.to_vec();
            decode_block(&mut decoded);
            assert_eq!(
                u16::from_le_bytes([decoded[0], decoded[1]]) as usize,
                ordinal
            );
            let selectors = CatalogueIconSelectors {
                primary: u16::from_le_bytes([decoded[64], decoded[65]]),
                alternate: u16::from_le_bytes([decoded[66], decoded[67]]),
            };
            if ordinal == 0 {
                assert_eq!(
                    catalog.metadata(SpellId(0)),
                    Err(SpellCatalogLookupError::MissingMetadata(SpellId(0)))
                );
            } else {
                assert_eq!(
                    catalog
                        .metadata(SpellId(ordinal as u16))
                        .unwrap()
                        .icon_selectors(),
                    selectors
                );
            }
            assert_eq!(selectors.resolve(None), None);
            for option in [CatalogueIconOption::Primary, CatalogueIconOption::Alternate] {
                let icon = selectors.resolve(Some(option)).unwrap();
                let extent = match icon.family {
                    CatalogueIconFamily::Magiconw => 677,
                    CatalogueIconFamily::Magico2w => 89,
                };
                assert!(icon.frame < extent, "spell{ordinal}/{option:?}");
            }
        }
        for (id, primary, alternate) in [(1, 6, 86), (66, 5, 549), (927, 22, 1062)] {
            assert_eq!(
                catalog.metadata(SpellId(id)).unwrap().icon_selectors(),
                CatalogueIconSelectors { primary, alternate }
            );
        }
        for id in [1024, u16::MAX] {
            assert!(catalog.metadata(SpellId(id)).is_err());
        }
    }

    fn job_target_record(levels: [u16; 24], job_mask: u32, target: u16) -> Vec<u8> {
        let mut fields = vec![(0, 2), (2, 1), (10, 8), (68, 0xA5), (12, 4), (13, 20)];
        fields.extend(
            target
                .to_le_bytes()
                .into_iter()
                .enumerate()
                .map(|(i, byte)| (6 + i, byte)),
        );
        for (job, level) in levels.into_iter().enumerate() {
            fields.extend(
                level
                    .to_le_bytes()
                    .into_iter()
                    .enumerate()
                    .map(|(i, byte)| (14 + job * 2 + i, byte)),
            );
        }
        fields.extend(
            job_mask
                .to_le_bytes()
                .into_iter()
                .enumerate()
                .map(|(i, byte)| (92 + i, byte)),
        );
        encode_block(&fields)
    }

    #[test]
    fn required_levels_preserve_every_word_position_and_direct_job_code() {
        for job in 0..24 {
            for level in [0u16, 1, 255, 256, 550, 1200, 32768, u16::MAX] {
                let mut levels = [0xA55A; 24];
                levels[job] = level;
                let mut blocks = well_formed_blocks();
                blocks[2] = job_target_record(levels, 0x8000_0008, 0x8040);
                let table = parse_spell_table(&synth_spell_list(&blocks)).unwrap();
                let spell = table[&2];
                assert_eq!(
                    spell.required_levels_by_job, levels,
                    "job{job}/level{level}"
                );
                for code in 0..24 {
                    assert_eq!(
                        spell.required_level_for_job(code),
                        Some(levels[usize::from(code)])
                    );
                }
                for code in 24..=u8::MAX {
                    assert_eq!(spell.required_level_for_job(code), None);
                }
                assert_eq!(spell.job_permission_mask, 0x8000_0008);
                assert_eq!(spell.raw_target_specification, 0x8040);
            }
        }
    }

    #[test]
    fn job_mask_and_target_word_preserve_all_bits_without_changing_cost_or_timing() {
        let masks = (0..32)
            .map(|bit| 1u32 << bit)
            .chain([0, u32::MAX, 0xA55A_5AA5]);
        for mask in masks {
            let targets = (0..16).map(|bit| 1u16 << bit).chain([0, u16::MAX, 0xA55A]);
            for target in targets {
                let mut blocks = well_formed_blocks();
                blocks[2] = job_target_record([65535; 24], mask, target);
                let table = parse_spell_table(&synth_spell_list(&blocks)).unwrap();
                let spell = table[&2];
                assert_eq!(spell.job_permission_mask, mask);
                assert_eq!(spell.raw_target_specification, target);
                assert_eq!(spell.required_levels_by_job, [65535; 24]);
                assert_eq!(
                    (
                        spell.magic_type,
                        spell.base_mp_cost,
                        spell.cost_restriction_flags,
                        spell.cast_time_ms,
                        spell.recast_ms
                    ),
                    (MagicType::WhiteMagic, 8, 0xA5, 1000, 5000)
                );
                assert_eq!(table[&1].required_levels_by_job, [0; 24]);
                assert_eq!(table[&1].job_permission_mask, 0);
                assert_eq!(table[&1].raw_target_specification, 0);
            }
        }
    }

    #[test]
    fn base_mp_and_full_cost_flags_survive_decode_keys_without_installed_caps() {
        for base in [0u16, 1, 255, 256, 257, 418, 666, 0x8000, u16::MAX] {
            for flags in [0, 1, 2, 3, 5, 6, 16, 32, 64, 128, u8::MAX] {
                let [low, high] = base.to_le_bytes();
                let mut blocks = well_formed_blocks();
                blocks[2] = encode_block(&[
                    (OFF_SPELL_ID, 2),
                    (OFF_MAGIC_TYPE, 2),
                    (OFF_BASE_MP_COST, low),
                    (OFF_BASE_MP_COST + 1, high),
                    (OFF_COST_RESTRICTION_FLAGS, flags),
                    (OFF_CAST_TIME, 4),
                    (OFF_RECAST, 20),
                ]);
                let table = parse_spell_table(&synth_spell_list(&blocks)).unwrap();
                let spell = table[&2];
                assert_eq!(spell.base_mp_cost, base, "base {base}, flags {flags}");
                assert_eq!(spell.cost_restriction_flags, flags);
                assert_eq!(spell.magic_type, MagicType::BlackMagic);
                assert_eq!((spell.cast_time_ms, spell.recast_ms), (1000, 5000));
                assert_eq!(
                    (table[&1].base_mp_cost, table[&1].cost_restriction_flags),
                    (0, 0)
                );
            }
        }
    }

    #[test]
    fn cost_data_does_not_bypass_reserved_or_mismatched_spell_identity() {
        let mut blocks = well_formed_blocks();
        blocks[0] = encode_block(&[
            (OFF_BASE_MP_COST, 255),
            (OFF_BASE_MP_COST + 1, 255),
            (OFF_COST_RESTRICTION_FLAGS, 255),
        ]);
        assert!(!parse_spell_table(&synth_spell_list(&blocks))
            .unwrap()
            .contains_key(&0));
        blocks[2] = encode_block(&[
            (OFF_SPELL_ID, 9),
            (OFF_BASE_MP_COST, 255),
            (OFF_BASE_MP_COST + 1, 255),
            (OFF_COST_RESTRICTION_FLAGS, 255),
        ]);
        assert_eq!(
            parse_spell_table(&synth_spell_list(&blocks)),
            Err(SpellTableError::IndexMismatch {
                position: 2,
                spell_id: 9
            })
        );
    }

    #[test]
    fn a_negative_rotation_selector_rotates_by_its_magnitude() {
        // Rotation for each selector magnitude modulo five.
        const ROTATION: [u32; 5] = [7, 1, 6, 2, 5];
        let ones = |count: i32| ((1u16 << count.clamp(0, 8)) - 1) as u8;
        for selector in -8i32..=16 {
            let mut plain: Vec<u8> = (0..SPELL_BLOCK_SIZE).map(|i| i as u8).collect();
            plain[0x02] = ones(selector);
            plain[0x0B] = ones(-selector);
            plain[0x0C] = ones(selector - 8);
            let rotate = ROTATION[selector.unsigned_abs() as usize % ROTATION.len()];
            let mut block = plain.clone();
            for (i, b) in block.iter_mut().enumerate() {
                if !ROTATE_KEY_BYTES.contains(&i) {
                    *b = b.rotate_left(rotate);
                }
            }
            decode_block(&mut block);
            assert_eq!(block, plain, "selector {selector}");
        }
    }

    #[test]
    fn decode_block_round_trips_fields() {
        // spell id 220 (poison), magicType Black(2), castTime 4 units (1000ms),
        // recast 20 units (5000ms).
        let enc = encode_block(&[
            (OFF_SPELL_ID, 220),
            (OFF_MAGIC_TYPE, 2),
            (OFF_CAST_TIME, 4),
            (OFF_RECAST, 20),
        ]);
        let mut block = enc.clone();
        decode_block(&mut block);
        assert_eq!(read_u16_le(&block, OFF_SPELL_ID), Some(220));
        assert_eq!(read_u16_le(&block, OFF_MAGIC_TYPE), Some(2));
        assert_eq!(block[OFF_CAST_TIME], 4);
        assert_eq!(block[OFF_RECAST], 20);
    }

    #[test]
    fn parses_a_well_formed_synthetic_list() {
        let dat = synth_spell_list(&well_formed_blocks());
        let table = parse_spell_table(&dat).unwrap();
        assert_eq!(table.len(), 3);
        let s = table[&2];
        assert_eq!(s.magic_type, MagicType::BlackMagic);
        assert_eq!(s.cast_time_ms, 2 * CAST_UNIT_MS);
        assert_eq!(s.recast_ms, 8 * CAST_UNIT_MS);
        assert_eq!(table[&3].magic_type, MagicType::Trust);
    }

    #[test]
    fn rejects_a_block_whose_id_is_not_its_position() {
        let mut blocks = well_formed_blocks();
        blocks[2] = encode_spell(5, 2, 2, 8);
        let dat = synth_spell_list(&blocks);
        assert_eq!(
            parse_spell_table(&dat),
            Err(SpellTableError::IndexMismatch {
                position: 2,
                spell_id: 5
            })
        );
    }

    #[test]
    fn rejects_unaligned_section_data() {
        let body: Vec<u8> = well_formed_blocks().concat();
        let dat = synth_chunk(
            &SPELL_LIST_CHUNK_NAME,
            SPELL_LIST_SECTION_KIND,
            &body[..body.len() - CHUNK_HEADER_BYTES],
        );
        assert_eq!(
            parse_spell_table(&dat),
            Err(SpellTableError::UnalignedData {
                len: body.len() - CHUNK_HEADER_BYTES
            })
        );
    }

    #[test]
    fn requires_both_kind_and_name() {
        let body: Vec<u8> = well_formed_blocks().concat();
        let wrong_name = synth_chunk(b"xxxx", SPELL_LIST_SECTION_KIND, &body);
        assert_eq!(
            parse_spell_table(&wrong_name),
            Err(SpellTableError::SectionMissing)
        );
        let wrong_kind = synth_chunk(&SPELL_LIST_CHUNK_NAME, SPELL_LIST_SECTION_KIND + 1, &body);
        assert_eq!(
            parse_spell_table(&wrong_kind),
            Err(SpellTableError::SectionMissing)
        );
    }

    #[test]
    fn malformed_file_yields_an_empty_table() {
        let dir = tempfile::tempdir().unwrap();
        assert!(SpellTable::open(dir.path()).is_empty());
        let path = dir.path().join(SPELL_DAT_ERA_ROM_PATH);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut blocks = well_formed_blocks();
        blocks[1] = encode_spell(9, 1, 8, 20);
        std::fs::write(&path, synth_spell_list(&blocks)).unwrap();
        assert!(SpellTable::open(dir.path()).is_empty());
        std::fs::write(&path, synth_spell_list(&well_formed_blocks())).unwrap();
        assert!(!SpellTable::open(dir.path()).is_empty());
    }

    /// Measured identical on horizonxi-2023 and retail-2026-09: 1024 blocks, block 0 empty.
    const INSTALLED_BLOCK_COUNT: usize = 1024;

    // vendor/server/sql/spell_list.sql rows (spellid, castTime, recastTime); the magic
    // types are the client's own MagicType numbering, not the LSB group column.
    const CURE: u16 = 1;
    const FIRE: u16 = 144;
    const POISON: u16 = 220;
    const POISON_RECAST_MS: u32 = 5000;
    const UTSUSEMI_ICHI: u16 = 338;
    const GEO_REFRESH: u16 = 800;
    const SHANTOTTO: u16 = 896;
    // Fire's cast time is DAT-lineage data, not client-profile data. Three trees have been measured
    // with the same profile name: the LSB-era list (vendor/server/sql/spell_list.sql row 144,
    // castTime 500 ms) at 2 units, a HorizonXI-era tree at 8, and an SE-patched retail-2026-09 tree
    // (no patch.cfg, patch.txt only) at 9. What the pin is for is `decode_block` drifting on a new
    // build, so it holds the measured set rather than one lineage's value.
    const FIRE_CAST_UNITS_MEASURED: [u32; 3] = [2, 8, 9];

    #[test]
    fn installed_spell_list_pins() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let loc = root.resolve(SPELL_LIST_FILE_ID).unwrap();
        assert_eq!(loc.rom_dir, "ROM");
        assert_eq!(
            loc.sub_path,
            SubPath {
                dir: 118,
                file: 114
            }
        );

        let bytes = std::fs::read(loc.path_under(&root)).unwrap();
        let sections: Vec<_> = chunk::walk(&bytes)
            .filter_map(|r| r.ok())
            .filter(is_spell_list_chunk)
            .collect();
        assert_eq!(sections.len(), 1);
        assert_eq!(
            sections[0].data.len(),
            INSTALLED_BLOCK_COUNT * SPELL_BLOCK_SIZE
        );

        let table = SpellTable::open_from_root(&root);
        let poison = table.lookup(POISON).unwrap();
        assert_eq!(poison.magic_type, MagicType::BlackMagic);
        assert_eq!(poison.recast_ms, POISON_RECAST_MS);
        assert_eq!(
            table.lookup(CURE).unwrap().magic_type,
            MagicType::WhiteMagic
        );
        assert_eq!(
            table.lookup(SHANTOTTO).unwrap().magic_type,
            MagicType::Trust
        );
        assert_eq!(
            table.lookup(UTSUSEMI_ICHI).unwrap().magic_type,
            MagicType::Ninjutsu
        );
        assert_eq!(
            table.lookup(GEO_REFRESH).unwrap().magic_type,
            MagicType::Geomancy
        );

        let fire = table.lookup(FIRE).unwrap();
        assert_eq!(fire.cast_time_ms % CAST_UNIT_MS, 0);
        let fire_cast_units = fire.cast_time_ms / CAST_UNIT_MS;
        assert!(
            FIRE_CAST_UNITS_MEASURED.contains(&fire_cast_units),
            "Fire cast time {} ms ({} units) is not a measured DAT lineage",
            fire.cast_time_ms,
            fire_cast_units
        );
    }
}
