include!(concat!(env!("OUT_DIR"), "/zone_dat_table.rs"));

/// The lobby uses this map exclusively for the character selection scene.
pub const ROSTER_MAP: u16 = 744;
pub const ROSTER_MAP_FILE: u32 = 83_935;

pub fn zone_id_to_mzb_file_id(zone_id: u16) -> Option<u32> {
    // The character-selection map is client-only and absent from server zone settings.
    if zone_id == ROSTER_MAP {
        return Some(ROSTER_MAP_FILE);
    }
    ZONE_DAT_TABLE
        .binary_search_by_key(&zone_id, |(z, _)| *z)
        .ok()
        .map(|i| ZONE_DAT_TABLE[i].1)
}

/// Whether `file_id` is the model DAT of some zone, as [`zone_id_to_mzb_file_id`]
/// maps them. Generator positions in these files are zone coordinates.
pub fn is_zone_model_file(file_id: u32) -> bool {
    file_id == ROSTER_MAP_FILE || ZONE_DAT_TABLE.iter().any(|&(_, file)| file == file_id)
}

/// Mog House interior MODEL id (the 0x00A `MyroomMapNumber`, produced by
/// GetMogHouseModelID — vendor/server/src/map/packets/s2c/0x00a_login.cpp)
/// → MZB DAT file id. Model ids are NOT zone ids; never feed them to
/// [`zone_id_to_mzb_file_id`]. File ids verified against
/// research/xim/src/jsMain/kotlin/xim/poc/tools/ZoneChanger.kt MogHouseConfig; an explicit
/// table because the model interval between the classic and WoTG blocks is
/// unobserved and XIM hard-codes the high entries. The Feretory alias model
/// (ffxi-proto `MYROOM_FERETORY`) is excluded: no verified file id.
const MOGHOUSE_MODEL_DAT_TABLE: [(u16, u32); 16] = [
    (199, 299),   // Bastok [S]
    (214, 314),   // Al Zahbi / Whitegate
    (219, 319),   // Windurst [S]
    (256, 356),   // Jeuno (also LSB default)
    (257, 357),   // San d'Oria rental
    (258, 358),   // Bastok rental
    (288, 388),   // Windurst rental
    (289, 389),   // San d'Oria home nation
    (290, 390),   // Bastok home nation
    (291, 391),   // Windurst home nation
    (292, 392),   // Adoulin
    (615, 83806), // 2F San d'Oria style
    (616, 83807), // 2F Bastok style
    (617, 83808), // 2F Windurst style
    (618, 83809), // 2F Patio style
    (745, 83936), // San d'Oria [S]
];

pub fn moghouse_model_to_mzb_file_id(model: u16) -> Option<u32> {
    MOGHOUSE_MODEL_DAT_TABLE
        .binary_search_by_key(&model, |(m, _)| *m)
        .ok()
        .map(|i| MOGHOUSE_MODEL_DAT_TABLE[i].1)
}

/// Whether `file_id` is the model DAT of a Mog House interior, as
/// [`moghouse_model_to_mzb_file_id`] maps them. The client loads it in place of a zone DAT.
pub fn is_moghouse_model_file(file_id: u32) -> bool {
    MOGHOUSE_MODEL_DAT_TABLE
        .iter()
        .any(|&(_, file)| file == file_id)
}

/// The model DAT of `zone_id` by the zone-id file formula alone, with no
/// zone-table membership check.
pub fn zone_model_dat_file_id(zone_id: u16) -> u32 {
    let id = u32::from(zone_id);
    if zone_id < ZONE_DAT_THRESHOLD {
        id + ZONE_DAT_LO_OFFSET
    } else {
        id + ZONE_DAT_HI_OFFSET
    }
}

/// First scene map selector of the high file block.
const SCENE_MAP_HIGH_MIN: u16 = 600;
const SCENE_MAP_LOW_OFFSET: u32 = 100;
const SCENE_MAP_HIGH_OFFSET: u32 = 83_191;

/// The model DAT an event scene map (opcode 0x34 or 0x35) draws for `selector`.
///
/// A selector is not a zone id: from 700 up it names the zones from 256 up, so
/// 705 is zone 261 and [`ROSTER_MAP`] is [`ROSTER_MAP_FILE`]
/// (docs/event36-end-scene-and-opcode-ac-static-implement-084c-w196-20261224.json).
pub fn scene_map_dat_file_id(selector: u16) -> u32 {
    let offset = if selector < SCENE_MAP_HIGH_MIN {
        SCENE_MAP_LOW_OFFSET
    } else {
        SCENE_MAP_HIGH_OFFSET
    };
    u32::from(selector) + offset
}

/// Whether scene map `selector` draws the model DAT of `zone_id` itself.
pub fn scene_map_is_zone(selector: u16, zone_id: u16) -> bool {
    scene_map_dat_file_id(selector) == zone_model_dat_file_id(zone_id)
}

/// Whether `zone_id` is one of the \[S\] zones, by the rule of `FFXiMain.dll 30261102_0`
/// `f_100fd4f0`. The client refuses to dig there on a rented chocobo, and draws it armoured.
pub fn is_past_zone(zone_id: u16) -> bool {
    matches!(zone_id, 80..=99 | 136 | 137)
}

/// The single render key: which MZB DAT file the client should draw. The Mog House
/// interior model (when the player is in one) overrides the surrounding city's zone
/// DAT — inside the MH the server keeps `zone_id` equal to the city.
pub fn effective_zone_dat_file_id(zone_id: Option<u16>, myroom_model: Option<u16>) -> Option<u32> {
    myroom_model
        .and_then(moghouse_model_to_mzb_file_id)
        .or_else(|| zone_id.and_then(zone_id_to_mzb_file_id))
}

// research/xi-tools/docs/reference/ps2_decomp_crosscheck.md "Per-zone DAT ids": xievent.cpp.
pub const STRING_DAT_LO_OFFSET: u32 = 6420;

// research/XiEvents/Event DAT Files.md Feretory NA row; verified on horizonxi-2023 and retail-2026-09.
pub const STRING_DAT_HI_OFFSET: u32 = 85335;

/// First table id of the reference's third and fourth file bands.
pub const SHARED_TABLE_MIN: u16 = 1000;
pub const OVERLAY_TABLE_MIN: u16 = 2000;

/// Added to a table id in [`SHARED_TABLE_MIN`]..[`OVERLAY_TABLE_MIN`], and from
/// [`OVERLAY_TABLE_MIN`] up. Static research:
/// docs/ui-quad-zone-string-resolver-static-research-20261202.md.
pub const STRING_DAT_SHARED_OFFSET: u32 = 56_945;
pub const STRING_DAT_OVERLAY_OFFSET: u32 = 66_511;

pub fn string_dat_file_id(zone_id: u16) -> u32 {
    let id = u32::from(zone_id);
    if zone_id < ZONE_DAT_THRESHOLD {
        id + STRING_DAT_LO_OFFSET
    } else if zone_id < SHARED_TABLE_MIN {
        id + STRING_DAT_HI_OFFSET
    } else if zone_id < OVERLAY_TABLE_MIN {
        id + STRING_DAT_SHARED_OFFSET
    } else {
        id + STRING_DAT_OVERLAY_OFFSET
    }
}

/// First and last `ZoneSubNo` that select an instance overlay in place of the zone's own tables.
pub const OVERLAY_SUB_NO_MIN: u16 = 1000;
pub const OVERLAY_SUB_NO_MAX: u16 = 1299;

/// An overlay `ZoneSubNo` selects event area number `ZoneSubNo + OVERLAY_AREA_OFFSET`.
/// Static research: docs/retail-only-candidates-research-zz79-20261202.md,
/// "Shared finding: the 0x00A text-table selector".
pub const OVERLAY_AREA_OFFSET: u32 = 1000;

/// Dialog table file id of the first overlay area (`ZoneSubNo` [`OVERLAY_SUB_NO_MIN`]), from the
/// dialog loader table in the same research record.
pub const OVERLAY_STRING_DAT_FILE_ID_BASE: u32 = 68_511;

/// File id of the overlay dialog table an instance zone-in selects with `ZoneSubNo`.
/// `None` outside the overlay range. Static research: kuluu-next-f6s0.27.2.35 and
/// docs/retail-only-candidates-research-zz79-20261202.md.
pub fn overlay_string_dat_file_id(sub_no: u16) -> Option<u32> {
    (OVERLAY_SUB_NO_MIN..=OVERLAY_SUB_NO_MAX)
        .contains(&sub_no)
        .then(|| OVERLAY_STRING_DAT_FILE_ID_BASE + u32::from(sub_no - OVERLAY_SUB_NO_MIN))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_dat_offsets_switch_at_the_zone_dat_threshold() {
        assert_eq!(string_dat_file_id(0), STRING_DAT_LO_OFFSET);
        assert_eq!(
            string_dat_file_id(ZONE_DAT_THRESHOLD - 1),
            u32::from(ZONE_DAT_THRESHOLD - 1) + STRING_DAT_LO_OFFSET
        );
        assert_eq!(
            string_dat_file_id(ZONE_DAT_THRESHOLD),
            u32::from(ZONE_DAT_THRESHOLD) + STRING_DAT_HI_OFFSET
        );
    }

    #[test]
    fn konschtat_highlands_maps_to_file_208() {
        assert_eq!(zone_id_to_mzb_file_id(108), Some(208));
    }

    #[test]
    fn west_ronfaure_maps_to_file_200() {
        assert_eq!(zone_id_to_mzb_file_id(100), Some(200));
    }

    #[test]
    fn east_sarutabaruta_maps_to_file_216() {
        assert_eq!(zone_id_to_mzb_file_id(116), Some(216));
    }

    #[test]
    fn bastok_markets_maps_to_file_335() {
        assert_eq!(zone_id_to_mzb_file_id(235), Some(335));
    }

    #[test]
    fn dangruf_wadi_model_file_is_a_zone_model_file() {
        assert_eq!(zone_id_to_mzb_file_id(191), Some(291));
        assert!(is_zone_model_file(291));
        assert!(is_zone_model_file(ROSTER_MAP_FILE));
        assert!(!is_zone_model_file(3310), "the level-up effect DAT");
    }

    #[test]
    fn unknown_zone_returns_none() {
        assert_eq!(zone_id_to_mzb_file_id(9999), None);
    }

    #[test]
    fn high_zone_branch_is_reachable() {
        let any_high = ZONE_DAT_TABLE
            .iter()
            .any(|(z, f)| *z >= ZONE_DAT_THRESHOLD && *f == *z as u32 + ZONE_DAT_HI_OFFSET);
        assert!(
            any_high,
            "no zone_id >= {ZONE_DAT_THRESHOLD} found applying the high-branch formula"
        );
    }

    #[test]
    fn table_is_sorted_by_zone_id() {
        for window in ZONE_DAT_TABLE.windows(2) {
            assert!(
                window[0].0 < window[1].0,
                "ZONE_DAT_TABLE not strictly sorted: {} >= {}",
                window[0].0,
                window[1].0
            );
        }
    }

    #[test]
    fn table_has_reasonable_coverage() {
        assert!(
            ZONE_DAT_TABLE.len() > 250,
            "expected >250 zones, got {}",
            ZONE_DAT_TABLE.len()
        );
    }

    #[test]
    fn moghouse_table_spot_pins_and_count() {
        // One pin per source branch of research/xim ZoneChanger.kt MogHouseConfig ×
        // vendor/server 0x00a_login.cpp GetMogHouseModelID (classic low, WoTG high, 2F range),
        // plus the count — the exhaustive pair list lives only in the table.
        assert_eq!(MOGHOUSE_MODEL_DAT_TABLE.len(), 16);
        assert_eq!(moghouse_model_to_mzb_file_id(256), Some(356), "Jeuno");
        assert_eq!(
            moghouse_model_to_mzb_file_id(745),
            Some(83936),
            "San d'Oria [S]"
        );
        assert_eq!(moghouse_model_to_mzb_file_id(615), Some(83806), "2F");
    }

    #[test]
    fn moghouse_table_rejects_sentinel_and_unknown_models() {
        assert_eq!(moghouse_model_to_mzb_file_id(0x01FF), None, "MYROOM_NONE");
        assert_eq!(
            moghouse_model_to_mzb_file_id(729),
            None,
            "Feretory unverified"
        );
        assert_eq!(moghouse_model_to_mzb_file_id(0), None);
    }

    #[test]
    fn moghouse_model_is_not_a_zone_id() {
        // Model 256 (Jeuno MH) must resolve via the MH table, not collide with
        // zone 256 (Western Adoulin).
        assert_ne!(
            moghouse_model_to_mzb_file_id(256),
            zone_id_to_mzb_file_id(256)
        );
    }

    #[test]
    fn moghouse_table_is_sorted_for_binary_search() {
        for w in MOGHOUSE_MODEL_DAT_TABLE.windows(2) {
            assert!(
                w[0].0 < w[1].0,
                "not strictly sorted: {} >= {}",
                w[0].0,
                w[1].0
            );
        }
    }

    #[test]
    fn effective_file_id_prefers_myroom_model() {
        assert_eq!(effective_zone_dat_file_id(Some(243), Some(256)), Some(356));
        assert_eq!(effective_zone_dat_file_id(Some(230), None), Some(330));
        assert_eq!(effective_zone_dat_file_id(None, Some(617)), Some(83808));
        assert_eq!(effective_zone_dat_file_id(None, None), None);
        assert_eq!(zone_model_dat_file_id(300), 83935);
        assert_eq!(zone_model_dat_file_id(230), 330);
    }

    #[test]
    fn scene_map_selectors_switch_file_block_at_600() {
        for (selector, file_id) in [
            (6, 106),
            (540, 640),
            (599, 699),
            (600, 83_791),
            (700, 83_891),
            (712, 83_903),
            (ROSTER_MAP, ROSTER_MAP_FILE),
        ] {
            assert_eq!(scene_map_dat_file_id(selector), file_id, "{selector}");
        }
        assert_eq!(
            moghouse_model_to_mzb_file_id(745),
            Some(scene_map_dat_file_id(745))
        );
    }

    /// Zone 261 event 36 loads selector 712 at 0x25BA and its own zone, 705, at 0x27FC.
    #[test]
    fn a_high_zone_is_the_scene_map_444_above_its_id() {
        assert!(scene_map_is_zone(705, 261));
        assert!(scene_map_is_zone(712, 268));
        assert!(scene_map_is_zone(31, 31));
        assert!(!scene_map_is_zone(712, 261));
        assert!(
            !scene_map_is_zone(261, 261),
            "file 361 is a Mog House interior"
        );
    }

    #[test]
    fn unmapped_myroom_model_falls_back_to_zone_dat() {
        // LSB sends LoginState MYROOM plus the Feretory alias model (ffxi-proto
        // `MYROOM_FERETORY`) for ZONE_FERETORY, a zone with no real Mog House
        // (vendor/server/src/map/packets/s2c/0x00a_login.cpp GP_SERV_COMMAND_LOGIN::GP_SERV_COMMAND_LOGIN); the model
        // is deliberately unmapped, so the zone fallback is what keeps a MYROOM
        // login renderable.
        let feretory = effective_zone_dat_file_id(Some(285), Some(729));
        assert_eq!(feretory, zone_id_to_mzb_file_id(285));
        assert!(
            feretory.is_some(),
            "Feretory must fall back to the zone DAT"
        );
    }
}

#[cfg(test)]
mod overlay_tests {
    use super::*;

    #[test]
    fn overlay_ids_cover_only_the_selector_range() {
        assert_eq!(overlay_string_dat_file_id(999), None);
        assert_eq!(overlay_string_dat_file_id(1300), None);
        assert_eq!(
            overlay_string_dat_file_id(OVERLAY_SUB_NO_MIN),
            Some(OVERLAY_STRING_DAT_FILE_ID_BASE)
        );
        assert_eq!(overlay_string_dat_file_id(1025), Some(68_536));
    }
}

#[cfg(test)]
mod overlay_install_tests {
    use super::*;
    use crate::dmsg::StringDat;

    #[test]
    fn overlay_1025_dialog_table_holds_the_gaol_amplifier_lines() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        // Entry 7259 holds the Gaol amplifier line only in the retail-* install profiles;
        // the HorizonXI 2023 install's table 68536 lacks it.
        if !crate::archive::is_retail_test_install(&root) {
            return;
        }
        let id = overlay_string_dat_file_id(1025).unwrap();
        let Ok(loc) = root.resolve(id) else {
            eprintln!("overlay table {id} absent in this install");
            return;
        };
        let dat = StringDat::parse(&std::fs::read(loc.path_under(&root)).unwrap()).unwrap();
        assert!(dat.text(7259).is_some_and(|t| t.contains("RP")));
    }
}
