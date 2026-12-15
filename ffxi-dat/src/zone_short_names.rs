//! Zone short names ("NSandOria", "RuLudeGard"): the abbreviations the party
//! list shows beside an out-of-zone member. Stored in file id 66
//! (ROM/97/54.DAT) as an [`XiStringTable`] whose entry number is the zone id;
//! entry 0 is the table's "unknown".

use crate::xistring::XiStringTable;

/// DAT file id of the zone short-name table.
pub const ZONE_SHORT_NAMES_FILE_ID: u32 = 66;

/// DAT file id of the full area-name table (ROM/97/53.DAT). It has the
/// short-name layout and indexing; an unnamed zone reads "none".
pub const ZONE_NAMES_FILE_ID: u32 = 65;

/// DAT file id of the area-name `d_msg` table (ROM/165/84.DAT on game
/// 30261102_0). Its entry number is the zone id, and it names zones above
/// 255 and the zones file 65 leaves unnamed. The reference area line printed
/// its wording for zones 132 ("Abyssea - La Theine") and 289 ("Escha -
/// Ru'Aun"), which file 65 does not name.
pub const AREA_NAMES_FILE_ID: u32 = 55465;

/// DAT file id of the short area-name `d_msg` table (ROM/165/85.DAT on game
/// 30261102_0). Its entry number is the zone id, and it names zones above
/// 255, which file 66 does not. The reference roster printed its "EschaRuAun"
/// for zone 289.
pub const AREA_SHORT_NAMES_FILE_ID: u32 = 55466;

/// Area names indexed by zone id from the `d_msg` table, read from the
/// install at `root`. Empty when the install's build is unsupported or the
/// table is missing.
pub fn read_area_names(root: &crate::archive::DatRoot) -> Vec<String> {
    read_msg_table(root, AREA_NAMES_FILE_ID)
}

/// Short area names indexed by zone id from the `d_msg` table, read from the
/// install at `root`. Empty when the table is missing.
pub fn read_area_short_names(root: &crate::archive::DatRoot) -> Vec<String> {
    read_msg_table(root, AREA_SHORT_NAMES_FILE_ID)
}

fn read_msg_table(root: &crate::archive::DatRoot, file_id: u32) -> Vec<String> {
    let table = crate::menu_text::MenuTextTable::open_from_root(root, file_id);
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

    fn table() -> Vec<u8> {
        crate::xistring::test_table(&["unknown", "Alpha", "BetaZone"])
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
