//! Mission table metadata from the resources identified in journal-metadata-observations.json.
//!
//! Row identity, progress identity, and literal titles remain separate. This adapter does not classify progress.

use std::path::PathBuf;

use crate::archive::DatRoot;
use crate::key_item_text::{
    read_u16_le, read_u32_le, text, ENCRYPTED_FLAG_OFFSET, ENTRY_COUNT_OFFSET, ENTRY_SIZE_OFFSET,
    HEADER_SIZE_OFFSET, INDEX_SIZE_OFFSET, MAGIC, TEXT_XOR,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissionMetadataAsset {
    pub file_id: u32,
}

/// Mission metadata resources in group order. The fixed-entry table shape and each row's
/// column descriptors qualify a resource. Installs may change unread columns, as
/// HorizonXI 55721 does, without changing progress IDs or titles.
pub const MISSION_METADATA_ASSETS: [MissionMetadataAsset; 15] = [
    MissionMetadataAsset { file_id: 55715 },
    MissionMetadataAsset { file_id: 55716 },
    MissionMetadataAsset { file_id: 55717 },
    MissionMetadataAsset { file_id: 55718 },
    MissionMetadataAsset { file_id: 55719 },
    MissionMetadataAsset { file_id: 55720 },
    MissionMetadataAsset { file_id: 55721 },
    MissionMetadataAsset { file_id: 55724 },
    MissionMetadataAsset { file_id: 55723 },
    MissionMetadataAsset { file_id: 55738 },
    MissionMetadataAsset { file_id: 55741 },
    MissionMetadataAsset { file_id: 55742 },
    MissionMetadataAsset { file_id: 55735 },
    MissionMetadataAsset { file_id: 55736 },
    MissionMetadataAsset { file_id: 55737 },
];

/// Quest title resources in quest-area order: San d'Oria to Aht Urhgan (0-6),
/// Crystal War (7), Abyssea (8), Adoulin (9) and Coalition (10). The order is
/// the pinned executable's quest area-to-file map for dialog quest names
/// (kuluu-next-yxn4.52). The tables share the mission table shape.
pub const QUEST_METADATA_ASSETS: [MissionMetadataAsset; 11] = [
    MissionMetadataAsset { file_id: 55706 },
    MissionMetadataAsset { file_id: 55707 },
    MissionMetadataAsset { file_id: 55708 },
    MissionMetadataAsset { file_id: 55709 },
    MissionMetadataAsset { file_id: 55710 },
    MissionMetadataAsset { file_id: 55711 },
    MissionMetadataAsset { file_id: 55712 },
    MissionMetadataAsset { file_id: 55722 },
    MissionMetadataAsset { file_id: 55713 },
    MissionMetadataAsset { file_id: 55739 },
    MissionMetadataAsset { file_id: 55740 },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionMetadataRow {
    pub source_row: u32,
    pub progress_id: u32,
    pub title: String,
    /// The quest card text (client and summary), with the table's own line
    /// breaks. Empty for a row without that column, as mission rows are.
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionMetadataTable {
    file_id: u32,
    rows: Vec<MissionMetadataRow>,
}

#[derive(Debug, thiserror::Error)]
pub enum JournalMetadataError {
    #[error("mission metadata file ID {0} is outside the observed resource set")]
    UnsupportedTable(u32),
    #[error("cannot resolve mission metadata file ID {file_id}: {source}")]
    Resolve {
        file_id: u32,
        #[source]
        source: crate::DatError,
    },
    #[error("cannot read mission metadata {}: {source}", .path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid fixed-entry mission d_msg header or row bounds")]
    InvalidTable,
    #[error("invalid mission metadata columns at source row {0}")]
    InvalidRow(u32),
}

fn asset(file_id: u32) -> Result<&'static MissionMetadataAsset, JournalMetadataError> {
    MISSION_METADATA_ASSETS
        .iter()
        .chain(&QUEST_METADATA_ASSETS)
        .find(|asset| asset.file_id == file_id)
        .ok_or(JournalMetadataError::UnsupportedTable(file_id))
}

/// The file ID of mission group `group`. [`MISSION_METADATA_ASSETS`] lists the
/// groups in order (docs/journal-metadata-observations.json, `group`). Dialog
/// text names a mission by group and id; see
/// [`crate::dmsg::MARKER_MISSION_NAME`].
pub fn mission_group_file_id(group: u8) -> Option<u32> {
    MISSION_METADATA_ASSETS
        .get(usize::from(group))
        .map(|asset| asset.file_id)
}

/// The file ID of quest area `area` (see [`QUEST_METADATA_ASSETS`]). Dialog
/// text names a quest by area and id; see [`crate::dmsg::MARKER_QUEST_NAME`].
pub fn quest_area_file_id(area: u8) -> Option<u32> {
    QUEST_METADATA_ASSETS
        .get(usize::from(area))
        .map(|asset| asset.file_id)
}

impl MissionMetadataTable {
    /// A table with the rows given, for callers' tests without an install.
    pub fn from_rows(file_id: u32, rows: Vec<MissionMetadataRow>) -> Self {
        Self { file_id, rows }
    }

    pub fn file_id(&self) -> u32 {
        self.file_id
    }

    pub fn rows(&self) -> &[MissionMetadataRow] {
        &self.rows
    }

    /// The title dialog text prints for mission `progress_id`: the first row
    /// with that id, without its leading underscores ("__Rumor" prints
    /// "Rumor"). The pinned executable's mission-title lookup for dialog text
    /// skips them. Which row wins for a duplicate id is not observed.
    pub fn text_title(&self, progress_id: u32) -> Option<&str> {
        self.rows
            .iter()
            .find(|row| row.progress_id == progress_id)
            .map(|row| row.title.trim_start_matches('_'))
    }

    /// The title dialog text prints for quest `quest_id`: the first row with
    /// that id, without one leading '+'. The pinned executable's quest-title
    /// lookup for dialog text drops it (kuluu-next-yxn4.52).
    pub fn quest_text_title(&self, quest_id: u32) -> Option<&str> {
        self.rows
            .iter()
            .find(|row| row.progress_id == quest_id)
            .map(|row| row.title.strip_prefix('+').unwrap_or(&row.title))
    }

    /// Resolves and decodes one listed resource. The decode checks the table shape.
    pub fn open(root: &DatRoot, file_id: u32) -> Result<Self, JournalMetadataError> {
        let location = root
            .resolve(file_id)
            .map_err(|source| JournalMetadataError::Resolve { file_id, source })?;
        let path = location.path_under(root);
        let bytes =
            std::fs::read(&path).map_err(|source| JournalMetadataError::Read { path, source })?;
        parse_mission_metadata(file_id, &bytes)
    }
}

/// Decodes one listed resource and rejects the whole table on any header or row fault.
pub fn parse_mission_metadata(
    file_id: u32,
    bytes: &[u8],
) -> Result<MissionMetadataTable, JournalMetadataError> {
    asset(file_id)?;
    let invalid = || JournalMetadataError::InvalidTable;
    if bytes.get(..MAGIC.len()) != Some(MAGIC.as_slice()) {
        return Err(invalid());
    }
    let header_size = read_u32_le(bytes, HEADER_SIZE_OFFSET).ok_or_else(invalid)? as usize;
    let index_size = read_u32_le(bytes, INDEX_SIZE_OFFSET).ok_or_else(invalid)?;
    let entry_size = read_u32_le(bytes, ENTRY_SIZE_OFFSET).ok_or_else(invalid)? as usize;
    let count = read_u32_le(bytes, ENTRY_COUNT_OFFSET).ok_or_else(invalid)?;
    let encrypted = read_u16_le(bytes, ENCRYPTED_FLAG_OFFSET).ok_or_else(invalid)? != 0;
    if header_size < ENTRY_COUNT_OFFSET + 4 || index_size != 0 || entry_size == 0 {
        return Err(invalid());
    }
    let body = bytes.get(header_size..).ok_or_else(invalid)?;
    let size = (count as usize)
        .checked_mul(entry_size)
        .ok_or_else(invalid)?;
    let body: Vec<u8> = body
        .get(..size)
        .ok_or_else(invalid)?
        .iter()
        .map(|byte| if encrypted { byte ^ TEXT_XOR } else { *byte })
        .collect();
    let mut rows = Vec::with_capacity(count as usize);
    for (source_row, entry) in body.chunks_exact(entry_size).enumerate() {
        let source_row = source_row as u32;
        let invalid_row = || JournalMetadataError::InvalidRow(source_row);
        let fields = read_u32_le(entry, 0).ok_or_else(invalid_row)? as usize;
        let descriptors_end = fields
            .checked_mul(8)
            .and_then(|size| size.checked_add(4))
            .filter(|end| fields >= 2 && *end <= entry.len())
            .ok_or_else(invalid_row)?;
        // d_msg descriptors hold a relative data offset and a typed column tag.
        let integer_offset = read_u32_le(entry, 4).ok_or_else(invalid_row)? as usize;
        let title_offset = read_u32_le(entry, 12).ok_or_else(invalid_row)? as usize;
        if read_u32_le(entry, 8) != Some(1)
            || read_u32_le(entry, 16) != Some(0)
            || integer_offset < descriptors_end
            || title_offset < descriptors_end
        {
            return Err(invalid_row());
        }
        integer_offset
            .checked_add(4)
            .filter(|end| *end <= entry.len())
            .ok_or_else(invalid_row)?;
        let progress_id = read_u32_le(entry, integer_offset).ok_or_else(invalid_row)?;
        let title_start = title_offset.checked_add(28).ok_or_else(invalid_row)?;
        let title_bytes = entry.get(title_start..).ok_or_else(invalid_row)?;
        if !title_bytes.contains(&0) {
            return Err(invalid_row());
        }
        let title = text(entry, 1).ok_or_else(invalid_row)?;
        let detail = text(entry, 2).unwrap_or_default();
        rows.push(MissionMetadataRow {
            source_row,
            progress_id,
            title,
            detail,
        });
    }
    Ok(MissionMetadataTable { file_id, rows })
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;

    const FILE_ID: u32 = 55738;
    const HEADER: usize = 64;
    const ENTRY: usize = 128;

    fn table(rows: &[(u32, &str)], encrypted: bool) -> Vec<u8> {
        let mut bytes = vec![0; HEADER];
        bytes[..8].copy_from_slice(MAGIC);
        bytes[ENCRYPTED_FLAG_OFFSET..ENCRYPTED_FLAG_OFFSET + 2]
            .copy_from_slice(&u16::from(encrypted).to_le_bytes());
        for (offset, value) in [
            (HEADER_SIZE_OFFSET, HEADER as u32),
            (ENTRY_SIZE_OFFSET, ENTRY as u32),
            (ENTRY_COUNT_OFFSET, rows.len() as u32),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (id, title) in rows {
            let mut entry = vec![0; ENTRY];
            for (offset, value) in [(0, 2u32), (4, 20), (8, 1), (12, 24), (16, 0), (20, *id)] {
                entry[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            }
            entry[52..52 + title.len()].copy_from_slice(title.as_bytes());
            bytes.extend(
                entry
                    .into_iter()
                    .map(|byte| if encrypted { byte ^ TEXT_XOR } else { byte }),
            );
        }
        bytes
    }

    #[test]
    fn preserves_source_identity_order_duplicate_ids_and_literal_titles() {
        for encrypted in [false, true] {
            let parsed = parse_mission_metadata(
                FILE_ID,
                &table(&[(110, "Capital"), (110, "__Rumor"), (0, "")], encrypted),
            )
            .unwrap();
            assert_eq!(parsed.file_id(), FILE_ID);
            assert_eq!(
                parsed.rows(),
                &[
                    MissionMetadataRow {
                        source_row: 0,
                        progress_id: 110,
                        title: "Capital".into(),
                        detail: String::new()
                    },
                    MissionMetadataRow {
                        source_row: 1,
                        progress_id: 110,
                        title: "__Rumor".into(),
                        detail: String::new()
                    },
                    MissionMetadataRow {
                        source_row: 2,
                        progress_id: 0,
                        title: String::new(),
                        detail: String::new()
                    },
                ]
            );
        }
    }

    #[test]
    fn text_title_takes_the_first_row_of_an_id_without_nesting_underscores() {
        let parsed = parse_mission_metadata(
            FILE_ID,
            &table(&[(110, "__Rumor"), (110, "Capital"), (2, "Plain")], true),
        )
        .unwrap();
        assert_eq!(parsed.text_title(110), Some("Rumor"));
        assert_eq!(parsed.text_title(2), Some("Plain"));
        assert_eq!(parsed.text_title(3), None);
    }

    #[test]
    fn mission_groups_follow_the_observed_asset_order() {
        assert_eq!(mission_group_file_id(0), Some(55715));
        assert_eq!(mission_group_file_id(5), Some(55720));
        assert_eq!(mission_group_file_id(7), Some(55724));
        assert_eq!(mission_group_file_id(14), Some(55737));
        assert_eq!(mission_group_file_id(15), None);
    }

    #[test]
    fn quest_areas_follow_the_executable_map_and_drop_one_plus() {
        assert_eq!(quest_area_file_id(6), Some(55712));
        assert_eq!(quest_area_file_id(7), Some(55722));
        assert_eq!(quest_area_file_id(8), Some(55713));
        assert_eq!(quest_area_file_id(10), Some(55740));
        assert_eq!(quest_area_file_id(11), None);
        let parsed = parse_mission_metadata(
            55722,
            &table(&[(4, "+Plus"), (5, "++Two"), (6, "_Under")], false),
        )
        .unwrap();
        assert_eq!(parsed.quest_text_title(4), Some("Plus"));
        assert_eq!(parsed.quest_text_title(5), Some("+Two"));
        assert_eq!(parsed.quest_text_title(6), Some("_Under"));
        assert_eq!(parsed.quest_text_title(7), None);
    }

    /// Row counts and first titles of each quest table on game 30261102_0.
    #[test]
    fn installed_quest_tables_decode_in_the_mission_shape() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: quest table rows observed on retail-2026-11 only");
            return;
        }
        let observed = [
            (112, 0, "A Sentry's Peril"),
            (100, 0, "The Siren's Tear"),
            (100, 5, "In a Pickle"),
            (159, 0, "Crest of Davoi"),
            (131, 0, "Rycharde the Chef"),
            (219, 1, "The Firebloom Tree"),
            (128, 0, "Keeping Notes"),
            (128, 0, "Lost in Translocation"),
            (192, 0, "Catering Capers"),
            (99, 0, "Twitherym Dust"),
            (96, 0, "Procure: Ceizak Battlegrounds"),
        ];
        for (asset, (rows, id, title)) in QUEST_METADATA_ASSETS.iter().zip(observed) {
            let table = MissionMetadataTable::open(&root, asset.file_id).unwrap();
            assert_eq!(table.rows().len(), rows, "{}", asset.file_id);
            assert_eq!(table.quest_text_title(id), Some(title), "{}", asset.file_id);
        }
        let aht_urhgan = MissionMetadataTable::open(&root, quest_area_file_id(6).unwrap()).unwrap();
        assert_eq!(
            aht_urhgan
                .rows()
                .iter()
                .find(|row| row.progress_id == 101)
                .map(|row| row.title.as_str()),
            Some("+Scouting the Ashu Talif")
        );
        assert_eq!(
            aht_urhgan.quest_text_title(101),
            Some("Scouting the Ashu Talif")
        );
        let crystal_war =
            MissionMetadataTable::open(&root, quest_area_file_id(7).unwrap()).unwrap();
        assert_eq!(crystal_war.quest_text_title(7), Some("The Fighting Fourth"));
    }

    /// Quest title resources are hash-checked in the mission-table shape,
    /// like the mission resources above. The hash covers each row's title in
    /// order. Rows observed on retail-2026-11 (kuluu-next-yxn4.52).
    #[test]
    fn canonical_installed_quest_resources_match_observed_rows_and_title_hashes() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: quest table rows observed on retail-2026-11 only");
            return;
        }
        let observed = [
            (
                55706,
                112,
                "a3f2ebec1651578b8a709297069ad74c07f88b51c8da3b540b369ff27a3423a0",
            ),
            (
                55707,
                100,
                "b8dd697df80b843bca988a8ba5c524602629b4430ea0703d299d8c2a413d3176",
            ),
            (
                55708,
                100,
                "7a3b6b8c4e028eb6930ac4c997b7562e77387cc115ee7ee8cc7b7d4a560914fc",
            ),
            (
                55709,
                159,
                "c8f2abdf6ecb752874c19e034088ede358ad49c1cc6d4774931d5a5eb96c407d",
            ),
            (
                55710,
                131,
                "a6fa6d76db7a314fdd0b18b670653b828cbb09f256a5866a73f24dbc939f0cac",
            ),
            (
                55711,
                219,
                "57ce8867afc452dc32a47dd04fc7a48eba841b0efb2f8b5683f141dcf538a099",
            ),
            (
                55712,
                128,
                "2ce47d8d222ea0c41a4af7a672fcad5f88d69636ecf8895170b5b64eafc55633",
            ),
            (
                55722,
                128,
                "3741de2d0c6cde8f5bd31859b7a4c074a4bdddb40f31aab3db31be517fb1b5cd",
            ),
            (
                55713,
                192,
                "f0187979ef3d394af995c724b2a0a561234de5d05094e6c0f81b13409ad5c21d",
            ),
            (
                55739,
                99,
                "431b9d07a1e1d544dc54e3da167a1c7276fea2dcf8175949c777d5c07c251e4b",
            ),
            (
                55740,
                96,
                "fc761f90b9c181914631ce7aebf08c2d090732e6dc36ed2e54819243544be472",
            ),
        ];
        for (asset, (file_id, rows, title_hash)) in QUEST_METADATA_ASSETS.iter().zip(observed) {
            assert_eq!(asset.file_id, file_id);
            let table = MissionMetadataTable::open(&root, file_id).unwrap();
            assert_eq!(table.rows().len(), rows, "{file_id}");
            let mut hasher = Sha256::new();
            for row in table.rows() {
                hasher.update((row.title.len() as u32).to_le_bytes());
                hasher.update(row.title.as_bytes());
            }
            assert_eq!(
                hasher
                    .finalize()
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>(),
                title_hash,
                "{file_id}"
            );
        }
    }

    #[test]
    fn installed_assault_group_names_leujaoam_cleansing() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let file_id = mission_group_file_id(5).unwrap();
        let Ok(table) = MissionMetadataTable::open(&root, file_id) else {
            eprintln!("skipping: mission group 5 is not the observed resource");
            return;
        };
        assert_eq!(table.text_title(1), Some("Leujaoam Cleansing"));
    }

    #[test]
    fn rejects_unsupported_resource() {
        assert!(matches!(
            parse_mission_metadata(55672, &[]),
            Err(JournalMetadataError::UnsupportedTable(55672))
        ));
    }

    #[test]
    fn open_reports_missing_resources_and_admits_any_well_formed_table() {
        let dir = tempfile::tempdir().unwrap();
        let mut vtable = vec![0; FILE_ID as usize + 1];
        vtable[FILE_ID as usize] = 1;
        std::fs::write(dir.path().join("VTABLE.DAT"), vtable).unwrap();
        std::fs::write(
            dir.path().join("FTABLE.DAT"),
            vec![0; (FILE_ID as usize + 1) * 2],
        )
        .unwrap();
        let root = DatRoot::open(dir.path()).unwrap().with_overlays(Vec::new());
        assert!(matches!(
            MissionMetadataTable::open(&root, FILE_ID),
            Err(JournalMetadataError::Read { .. })
        ));
        std::fs::create_dir_all(dir.path().join("ROM/0")).unwrap();
        std::fs::write(
            dir.path().join("ROM/0/0.DAT"),
            table(&[(1, "Synthetic")], false),
        )
        .unwrap();
        let opened = MissionMetadataTable::open(&root, FILE_ID).unwrap();
        assert_eq!(opened.file_id(), FILE_ID);
        assert_eq!(
            opened
                .rows()
                .iter()
                .map(|row| (row.source_row, row.progress_id, row.title.as_str()))
                .collect::<Vec<_>>(),
            [(0, 1, "Synthetic")]
        );
        assert!(matches!(
            MissionMetadataTable::open(&root, 55715),
            Err(JournalMetadataError::Resolve { .. })
        ));
    }

    #[test]
    fn malformed_rows_reject_the_whole_table() {
        let bytes = table(&[(1, "First"), (2, "Second")], false);
        for (offset, value) in [
            (HEADER + ENTRY + 8, 0),
            (HEADER + ENTRY + 4, u32::MAX),
            (HEADER + ENTRY + 12, u32::MAX),
            (HEADER + ENTRY, u32::MAX),
        ] {
            let mut malformed = bytes.clone();
            malformed[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(matches!(
                parse_mission_metadata(FILE_ID, &malformed),
                Err(JournalMetadataError::InvalidRow(1))
            ));
        }
        let mut unterminated = bytes;
        unterminated[HEADER + ENTRY + 52..].fill(b'x');
        assert!(matches!(
            parse_mission_metadata(FILE_ID, &unterminated),
            Err(JournalMetadataError::InvalidRow(1))
        ));
    }

    #[test]
    fn unread_bytes_do_not_change_admission_or_rows() {
        for encrypted in [false, true] {
            let bytes = table(&[(7, "First"), (8, "Second")], encrypted);
            let expected = parse_mission_metadata(FILE_ID, &bytes).unwrap();
            let mut changed = bytes;
            // Bytes after the second row's title terminator, like HorizonXI's 55721 description column.
            changed[HEADER + ENTRY + 80..HEADER + 2 * ENTRY].fill(b'z');
            assert_eq!(parse_mission_metadata(FILE_ID, &changed).unwrap(), expected);
        }
    }

    #[test]
    fn rejects_bad_headers_and_truncated_or_indexed_tables() {
        assert!(matches!(
            parse_mission_metadata(FILE_ID, b"invalid"),
            Err(JournalMetadataError::InvalidTable)
        ));
        let bytes = table(&[(1, "Title")], false);
        assert!(parse_mission_metadata(FILE_ID, &bytes[..bytes.len() - 1]).is_err());
        for (offset, value) in [
            (HEADER_SIZE_OFFSET, 0),
            (INDEX_SIZE_OFFSET, 8),
            (ENTRY_SIZE_OFFSET, 0),
            (ENTRY_COUNT_OFFSET, u32::MAX),
        ] {
            let mut malformed = bytes.clone();
            malformed[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(matches!(
                parse_mission_metadata(FILE_ID, &malformed),
                Err(JournalMetadataError::InvalidTable)
            ));
        }
    }

    fn canonical_mission_tables(
        explicit_install: bool,
        mut open: impl FnMut(u32) -> Result<MissionMetadataTable, JournalMetadataError>,
    ) -> Result<Option<Vec<MissionMetadataTable>>, JournalMetadataError> {
        let mut tables = Vec::with_capacity(MISSION_METADATA_ASSETS.len());
        for asset in MISSION_METADATA_ASSETS {
            match open(asset.file_id) {
                Ok(table) => tables.push(table),
                Err(
                    error @ (JournalMetadataError::Resolve { .. }
                    | JournalMetadataError::Read { .. }),
                ) if !explicit_install => {
                    eprintln!("SKIP canonical mission resources: default install lacks a mission resource ({error})");
                    return Ok(None);
                }
                Err(error) => return Err(error),
            }
        }
        Ok(Some(tables))
    }

    #[test]
    fn canonical_preflight_retains_the_complete_qualified_set() {
        for explicit_install in [false, true] {
            let tables = canonical_mission_tables(explicit_install, |file_id| {
                parse_mission_metadata(file_id, &table(&[(1, "Qualified fixture")], false))
            })
            .unwrap()
            .unwrap();
            assert_eq!(
                tables
                    .iter()
                    .map(|table| table.file_id())
                    .collect::<Vec<_>>(),
                MISSION_METADATA_ASSETS.map(|asset| asset.file_id)
            );
        }
    }

    #[test]
    fn canonical_preflight_skips_default_absences_but_rejects_explicit_ones() {
        for failed_asset in MISSION_METADATA_ASSETS {
            for explicit_install in [false, true] {
                let result = canonical_mission_tables(explicit_install, |file_id| {
                    if file_id == failed_asset.file_id {
                        return Err(JournalMetadataError::Read {
                            path: PathBuf::from(format!("{file_id}.DAT")),
                            source: std::io::Error::from(std::io::ErrorKind::NotFound),
                        });
                    }
                    parse_mission_metadata(file_id, &table(&[(1, "Qualified fixture")], false))
                });
                if explicit_install {
                    assert!(
                        matches!(&result, Err(JournalMetadataError::Read { path, .. })
                        if path.as_os_str() == format!("{}.DAT", failed_asset.file_id).as_str())
                    );
                } else {
                    assert!(result.unwrap().is_none());
                }
            }
        }
    }

    #[test]
    fn canonical_preflight_does_not_skip_parser_failures() {
        for explicit_install in [false, true] {
            for invalid_row in [false, true] {
                let result = canonical_mission_tables(explicit_install, |_| {
                    Err(if invalid_row {
                        JournalMetadataError::InvalidRow(1)
                    } else {
                        JournalMetadataError::InvalidTable
                    })
                });
                assert!(matches!(
                    result,
                    Err(JournalMetadataError::InvalidTable | JournalMetadataError::InvalidRow(1))
                ));
            }
        }
    }

    #[test]
    fn canonical_installed_mission_resources_match_observed_rows_and_title_hashes() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Some(tables) = canonical_mission_tables(
            std::env::var_os(crate::archive::DAT_PATH_ENV).is_some(),
            |file_id| MissionMetadataTable::open(&root, file_id),
        )
        .expect("canonical resources open and decode") else {
            return;
        };
        let title_hashes = [
            (
                55715,
                "36bfd3c13b2be055679415b3d318823ae18a6721c01c118001af1589a4abd209",
            ),
            (
                55716,
                "819dc6ad805007136f49aac0f24350449beeb7ec0e06cb11f887a9f65f8fc902",
            ),
            (
                55717,
                "a326ff90866839c1310a95cc02ad6dc93ad6648084c60ab273ee1636e1dd211d",
            ),
            (
                55718,
                "a9b9a34b1bf40cda8a26b99ce9f5b9780282712ffd01b6f00674f91f4672b776",
            ),
            (
                55719,
                "1cdb900d533c5a36c4d602b21b6933a238b631ac601465ccf584ad5eb9b9a03d",
            ),
            (
                55720,
                "d06c2a65404df55562978e7c0f5007da2b8a9919892b8bf8a8742992796234eb",
            ),
            (
                55721,
                "e7747c2275e27bec8feb2da4d2b92b8b9d24e38e441401a05d3f89440504b299",
            ),
            (
                55724,
                "94b66d107f7bcf1c7c6406fc68e5b823516e9430d8fe01e37e82e02c39fb5d11",
            ),
            (
                55723,
                "3dc5dfd8934a407b103e0e44aa672eb230041721866ba084d621f12ee24635ad",
            ),
            (
                55738,
                "bba2eeb29c99b526c7465e0a719106113ec56ac922fb6719a67de1aa999f5ab5",
            ),
            (
                55741,
                "f9f4e2967cc794813566f18a8a933bc25c9f4e33e334673a1ceef2a196a16052",
            ),
            (
                55742,
                "62522524d3395634f6e1cea320fb3d2bb2330411b5f34448bac1ccea0462ef1b",
            ),
            (
                55735,
                "cd51d847271157a9ddd082da1f5342a181ff171e7decf00d430a3a7249c21cc1",
            ),
            (
                55736,
                "28e7c9cce03f7716a4a2713f9d2cbec6e265cfcc10e4d803cd696abb2f9f4b9e",
            ),
            (
                55737,
                "dad23a4cd5e987ebd3d6699b09501e9fbf5b14d36058eeeea91ee24c0329663f",
            ),
        ];
        for ((expected, (file_id, title_hash)), parsed) in
            MISSION_METADATA_ASSETS.iter().zip(title_hashes).zip(tables)
        {
            assert_eq!(expected.file_id, file_id);
            assert_eq!(parsed.file_id(), file_id);
            assert!(!parsed.rows().is_empty());
            let mut hasher = Sha256::new();
            for (index, row) in parsed.rows().iter().enumerate() {
                assert_eq!(row.source_row as usize, index);
                hasher.update((row.title.len() as u32).to_le_bytes());
                hasher.update(row.title.as_bytes());
            }
            assert_eq!(
                hasher
                    .finalize()
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>(),
                title_hash
            );
            if file_id == 55719 {
                assert_eq!(
                    (
                        parsed.rows()[0].progress_id,
                        parsed.rows()[0].title.as_str()
                    ),
                    (101, "Ancient Flames Beckon")
                );
            }
            if file_id == 55738 {
                assert_eq!(
                    (
                        parsed.rows()[0].progress_id,
                        parsed.rows()[0].title.as_str()
                    ),
                    (110, "The Sacred City of Adoulin")
                );
                assert_eq!(
                    (
                        parsed.rows()[1].progress_id,
                        parsed.rows()[1].title.as_str()
                    ),
                    (110, "__Rumors from the West")
                );
            }
        }
    }
}
