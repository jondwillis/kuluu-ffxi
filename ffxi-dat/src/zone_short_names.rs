//! Zone names and short names ("NSandOria", "RuLudeGard"). File id 66
//! (ROM/97/54.DAT) holds short names as an [`XiStringTable`] whose entry
//! number is the zone id; entry 0 is the table's "unknown". The zones it
//! leaves blank have a name in the short area-name table
//! ([`AREA_SHORT_NAMES_SUB_PATH`]).

use crate::archive::DatRoot;
use crate::ftable::SubPath;
use crate::xistring::XiStringTable;

/// DAT file id of the zone short-name table.
pub const ZONE_SHORT_NAMES_FILE_ID: u32 = 66;

/// DAT file id of the full area-name table (ROM/97/53.DAT). It has the
/// short-name layout and indexing; an unnamed zone reads "none".
pub const ZONE_NAMES_FILE_ID: u32 = 65;

/// Base-install location of the area-name `d_msg` table: `ROM/165/84.DAT` on
/// game 30261006_0 and 30261102_0 (docs/feature-census-zone-names.json). Its
/// entry number is the zone id, and it names zones above 255 and the zones
/// file 65 leaves unnamed. Reference observation: the area line printed its
/// wording for zone 132 ("Abyssea - La Theine") and zone 285 ("Feretory")
/// (docs/trial-instance-content-paired-observations-20261201.json) and for
/// zone 289 ("Escha - Ru'Aun")
/// (docs/retrial-chat-config-landed-paired-observations-20261202.json). The
/// table also names zone 291 ("Reisenjima").
pub const AREA_NAMES_SUB_PATH: SubPath = SubPath { dir: 165, file: 84 };

/// Base-install location of the short area-name `d_msg` table:
/// `ROM/165/85.DAT` on game 30261006_0 and 30261102_0
/// (docs/feature-census-zone-names.json). The reference roster printed its
/// "EschaRuAun" for zone 289.
pub const AREA_SHORT_NAMES_SUB_PATH: SubPath = SubPath { dir: 165, file: 85 };

/// File id the census recorded for [`AREA_NAMES_SUB_PATH`] on game
/// 30261006_0 and 30261102_0. Runtime lookup derives the id from the
/// install's index via [`area_names_file_id`].
pub const AREA_NAMES_FILE_ID: u32 = 55465;

/// File id the census recorded for [`AREA_SHORT_NAMES_SUB_PATH`] on game
/// 30261006_0 and 30261102_0. Runtime lookup derives the id from the
/// install's index via [`area_short_names_file_id`].
pub const AREA_SHORT_NAMES_FILE_ID: u32 = 55466;

/// The area-name table's file id in the install's base index, derived at run
/// time from [`AREA_NAMES_SUB_PATH`].
pub fn area_names_file_id(root: &DatRoot) -> Option<u32> {
    root.base_file_id_for_sub_path(AREA_NAMES_SUB_PATH)
}

/// The short area-name table's file id in the install's base index, derived at
/// run time from [`AREA_SHORT_NAMES_SUB_PATH`].
pub fn area_short_names_file_id(root: &DatRoot) -> Option<u32> {
    root.base_file_id_for_sub_path(AREA_SHORT_NAMES_SUB_PATH)
}

/// Area names indexed by zone id from the `d_msg` table, read from the
/// install at `root`. Empty when the install's build is unsupported or the
/// table is missing.
pub fn read_area_names(root: &DatRoot) -> Vec<String> {
    match area_names_file_id(root) {
        Some(file_id) => read_msg_table(root, file_id),
        None => Vec::new(),
    }
}

/// Short area names indexed by zone id from the `d_msg` table, read from the
/// install at `root`. Empty when the table is missing.
pub fn read_area_short_names(root: &DatRoot) -> Vec<String> {
    match area_short_names_file_id(root) {
        Some(file_id) => read_msg_table(root, file_id),
        None => Vec::new(),
    }
}

/// Area names indexed by zone id from the bytes of a `d_msg` area-name table.
pub fn parse_area_names(dat_bytes: &[u8]) -> Vec<String> {
    match crate::menu_text::parse_menu_text(dat_bytes) {
        Ok(table) => names_from_table(&table),
        Err(_) => Vec::new(),
    }
}

fn read_msg_table(root: &DatRoot, file_id: u32) -> Vec<String> {
    names_from_table(&crate::menu_text::MenuTextTable::open_from_root(
        root, file_id,
    ))
}

fn names_from_table(table: &crate::menu_text::MenuTextTable) -> Vec<String> {
    (0..table.len())
        .map(|i| {
            u16::try_from(i)
                .ok()
                .and_then(|i| table.get(i))
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}

/// Full area names indexed by zone id, read from the install at `root`.
pub fn read_zone_names(root: &crate::archive::DatRoot) -> Option<Vec<String>> {
    let location = root.resolve(ZONE_NAMES_FILE_ID).ok()?;
    parse_zone_short_names(&std::fs::read(location.path_under(root)).ok()?)
}

/// Short names indexed by zone id. Index 0 is the table's "unknown" entry.
pub fn parse_zone_short_names(bytes: &[u8]) -> Option<Vec<String>> {
    Some(XiStringTable::parse(bytes)?.texts())
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::key_item_text::{
        ENCRYPTED_FLAG_OFFSET, ENTRY_COUNT_OFFSET, FIXTURE_HEADER_LEN, HEADER_SIZE_OFFSET,
        INDEX_SIZE_OFFSET, MAGIC, TEXT_XOR,
    };

    const STRING_PREFIX_LEN: usize = 28;

    /// One `d_msg` string field: count, (offset 12, type string), prefix, text.
    fn entry(text: &[u8]) -> Vec<u8> {
        let mut e = Vec::new();
        e.extend(1u32.to_le_bytes());
        e.extend(12u32.to_le_bytes());
        e.extend(0u32.to_le_bytes());
        e.extend([0u8; STRING_PREFIX_LEN]);
        e.extend(text);
        e.push(0);
        while e.len() % 4 != 0 {
            e.push(0);
        }
        e
    }

    /// An indexed `d_msg` table, the layout the area-name tables use.
    fn indexed_table(texts: &[&[u8]]) -> Vec<u8> {
        let entries: Vec<Vec<u8>> = texts.iter().map(|t| entry(t)).collect();
        let index_size = texts.len() * 8;
        let mut index = Vec::new();
        let mut offset = 0u32;
        for e in &entries {
            index.extend(offset.to_le_bytes());
            index.extend((e.len() as u32).to_le_bytes());
            offset += e.len() as u32;
        }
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
            .copy_from_slice(&(texts.len() as u32).to_le_bytes());
        out.extend(body.iter().map(|b| b ^ TEXT_XOR));
        out
    }

    fn table() -> Vec<u8> {
        crate::xistring::test_table(&["unknown", "Alpha", "BetaZone"])
    }

    #[test]
    fn fixture_area_names_name_abyssea_feretory_escha_and_reisenjima() {
        let mut texts: Vec<&[u8]> = vec![b"none".as_slice(); 292];
        texts[0] = b"unknown";
        texts[132] = b"Abyssea - La Theine";
        texts[285] = b"Feretory";
        texts[289] = b"Escha - Ru'Aun";
        texts[291] = b"Reisenjima";
        let names = parse_area_names(&indexed_table(&texts));
        assert_eq!(names.len(), 292);
        for (zone, name) in [
            (132, "Abyssea - La Theine"),
            (285, "Feretory"),
            (289, "Escha - Ru'Aun"),
            (291, "Reisenjima"),
        ] {
            assert_eq!(names[zone], name, "zone {zone}");
        }
        assert!(parse_area_names(b"NOTATABLE").is_empty());
    }

    #[test]
    fn entries_name_zones_from_one() {
        let names = parse_zone_short_names(&table()).unwrap();
        assert_eq!(names, ["unknown", "Alpha", "BetaZone"]);
    }

    #[test]
    fn rejects_other_files() {
        assert!(parse_zone_short_names(b"NOTATABLE").is_none());
        let mut t = table();
        t.truncate(t.len() - 4);
        assert!(parse_zone_short_names(&t).is_none());
    }

    #[test]
    fn install_area_names_cover_abyssea_and_zones_above_255() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let names = read_area_names(&root);
        if names.is_empty() {
            eprintln!("SKIP: area-name table unavailable for this build");
            return;
        }
        assert_eq!(
            area_names_file_id(&root),
            Some(AREA_NAMES_FILE_ID),
            "the index derives the census file id"
        );
        assert_eq!(
            root.resolve(AREA_NAMES_FILE_ID)
                .expect("area table")
                .sub_path,
            AREA_NAMES_SUB_PATH
        );
        for (zone, name) in [
            (132, "Abyssea - La Theine"),
            (230, "Southern San d'Oria"),
            (285, "Feretory"),
            (289, "Escha - Ru'Aun"),
            (291, "Reisenjima"),
        ] {
            assert_eq!(names[zone], name, "zone {zone}");
        }
    }

    #[test]
    fn install_short_area_names_cover_zones_above_255() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let names = read_area_short_names(&root);
        if names.is_empty() {
            eprintln!("SKIP: short area-name table unavailable for this build");
            return;
        }
        assert_eq!(
            area_short_names_file_id(&root),
            Some(AREA_SHORT_NAMES_FILE_ID),
            "the index derives the census file id"
        );
        assert_eq!(
            root.resolve(AREA_SHORT_NAMES_FILE_ID)
                .expect("short area table")
                .sub_path,
            AREA_SHORT_NAMES_SUB_PATH
        );
        for (zone, name) in [
            (132, "AbysLaThein"),
            (230, "SSandOria"),
            (243, "RuLudeGard"),
            (256, "WestAdoulin"),
            (289, "EschaRuAun"),
        ] {
            assert_eq!(names[zone], name, "zone {zone}");
        }
    }

    #[test]
    fn install_table_names_san_doria_and_jeuno() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(ZONE_SHORT_NAMES_FILE_ID) else {
            eprintln!("SKIP (real-DAT guard): file id 66 not placed");
            return;
        };
        let path = loc.path_under(&root);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let names = parse_zone_short_names(&bytes).expect("XISTRING table");
        assert_eq!(names[230], "SSandOria");
        assert_eq!(names[231], "NSandOria");
        assert_eq!(names[243], "RuLudeGard");
        assert_eq!(names[1], "PhanauetCh");
        assert_eq!(names[255], "WindRA");
    }

    #[test]
    fn install_area_names_keep_apostrophes_for_ru_lude_gardens() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Some(names) = read_zone_names(&root) else {
            eprintln!("SKIP (real-DAT guard): file id 65 not placed");
            return;
        };
        eprintln!("zone 243 area name: {:?}", names.get(243));
        assert_eq!(names[230], "Southern San d'Oria");
        assert_eq!(names[243], "Ru'Lude Gardens");
    }
}
