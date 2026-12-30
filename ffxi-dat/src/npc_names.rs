use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::archive::DatRoot;
use crate::zone_dat::ZONE_DAT_THRESHOLD;
use crate::{DatError, Result};

/// Added to a zone id below [`ZONE_DAT_THRESHOLD`] to address its NPC-name
/// list. On both installs (30261102_0, 30261006_0) every such file embeds its
/// own zone's entity ids.
pub const NPC_LIST_FILE_ID_BASE: u32 = 6720;

/// The same addition for zone ids from [`ZONE_DAT_THRESHOLD`] up. Measured on
/// both installs: zone 256 addresses file id 86491 (ROM9/6/45.DAT), and every
/// present list for zones 256..=299 embeds its own zone's entity ids.
pub const NPC_LIST_HIGH_FILE_ID_BASE: u32 = 86235;

/// VTABLE/FTABLE file id of a zone's NPC-name list.
pub fn npc_list_file_id(zone_id: u16) -> u32 {
    let id = u32::from(zone_id);
    if zone_id < ZONE_DAT_THRESHOLD {
        id + NPC_LIST_FILE_ID_BASE
    } else {
        id + NPC_LIST_HIGH_FILE_ID_BASE
    }
}

/// Added to an overlay `ZoneSubNo` to address its NPC name list.
pub const OVERLAY_NPC_LIST_FILE_ID_BASE: u32 = 66_911;

/// File id of the overlay NPC name list an instance zone-in selects with `ZoneSubNo`.
/// `None` outside the overlay range.
pub fn overlay_npc_list_file_id(sub_no: u16) -> Option<u32> {
    (crate::zone_dat::OVERLAY_SUB_NO_MIN..=crate::zone_dat::OVERLAY_SUB_NO_MAX)
        .contains(&sub_no)
        .then(|| OVERLAY_NPC_LIST_FILE_ID_BASE + u32::from(sub_no))
}

pub const RECORD_SIZE: usize = 0x20;

pub const NAME_LEN: usize = 0x1C;

/// Bytes of the 28-byte name field the reference copies into an actor name.
const NAME_COPY_LEN: usize = 24;

const ID_OFFSET: usize = NAME_LEN;

const ID_MARKER: u32 = 0x0100_0000;
const ID_MARKER_MASK: u32 = 0xFF00_0000;
const ZONE_FIELD_MASK: u32 = 0xFFF;
const SLOT_MASK: u16 = 0xFFF;
const WIDE_SCAN_INDEX_MASK: u32 = 0x3FF;

const MAX_ZONE_ID: u16 = 0x0FFF;

#[derive(Debug)]
pub struct NpcNameTable {
    zone_id: u16,
    source: PathBuf,
    bytes: Box<[u8]>,
    by_id: HashMap<u32, usize>,
}

impl NpcNameTable {
    pub fn open(root: &DatRoot, zone_id: u16) -> Result<Self> {
        let location = root.resolve(npc_list_file_id(zone_id))?;
        let path = location.path_under(root);
        let bytes = fs::read(&path).map_err(|source| DatError::Io {
            path: path.clone(),
            source,
        })?;
        Ok(Self::new(zone_id, path, bytes.into_boxed_slice()))
    }

    /// The overlay list `sub_no` selects, keyed to `zone_id` for id lookups.
    pub fn open_overlay(root: &DatRoot, zone_id: u16, sub_no: u16) -> Result<Self> {
        let file_id = overlay_npc_list_file_id(sub_no).ok_or(DatError::Io {
            path: PathBuf::new(),
            source: std::io::Error::other("ZoneSubNo outside the overlay range"),
        })?;
        let location = root.resolve(file_id)?;
        let path = location.path_under(root);
        let bytes = fs::read(&path).map_err(|source| DatError::Io {
            path: path.clone(),
            source,
        })?;
        Ok(Self::new(zone_id, path, bytes.into_boxed_slice()))
    }

    pub fn from_bytes(zone_id: u16, bytes: impl Into<Box<[u8]>>) -> Self {
        Self::new(zone_id, PathBuf::from("<in-memory>"), bytes.into())
    }

    fn new(zone_id: u16, source: PathBuf, bytes: Box<[u8]>) -> Self {
        let by_id = index_by_embedded_id(&bytes);
        Self {
            zone_id,
            source,
            bytes,
            by_id,
        }
    }

    pub fn zone_id(&self) -> u16 {
        self.zone_id
    }

    pub fn source(&self) -> &Path {
        &self.source
    }

    pub fn len(&self) -> usize {
        self.bytes.len() / RECORD_SIZE
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn record_id(&self, index: usize) -> Option<u32> {
        record_id(&self.bytes, index)
    }

    pub fn lookup_by_slot(&self, slot: u16) -> Option<&str> {
        if slot == 0 {
            return None;
        }
        record_name(&self.bytes, usize::from(slot))
    }

    fn record_index_by_id(&self, npc_id: u32) -> Option<usize> {
        if (npc_id & ID_MARKER_MASK) != ID_MARKER {
            return None;
        }
        let zone_bits = ((npc_id >> 12) & ZONE_FIELD_MASK) as u16;
        if zone_bits != self.zone_id {
            return None;
        }
        if let Some(&index) = self.by_id.get(&npc_id) {
            return Some(index);
        }
        if self.by_id.is_empty() {
            let slot = (npc_id & u32::from(SLOT_MASK)) as u16;
            if slot == 0 {
                return None;
            }
            let index = usize::from(slot);
            let end = index.checked_mul(RECORD_SIZE)?.checked_add(RECORD_SIZE)?;
            if end <= self.bytes.len() {
                return Some(index);
            }
        }
        None
    }

    pub fn lookup_by_id(&self, npc_id: u32) -> Option<&str> {
        let index = self.record_index_by_id(npc_id)?;
        record_name(&self.bytes, index)
    }

    /// Looks up the record whose embedded id is `npc_id` and keeps an empty
    /// name: `Some("")` is a record with no name, `None` is no record. The
    /// reference takes the first 24 bytes of the 28-byte name field and uses an
    /// empty name as is (docs/npc-0x00e-name-selection-research-20261204-w12.json).
    pub fn lookup_record_by_id(&self, npc_id: u32) -> Option<String> {
        self.copied_name(self.record_index_by_id(npc_id)?)
    }

    /// The name a Wide Scan entry takes: the first record in file order whose id
    /// has the low ten bits of `act_index`, the leading `none` record included
    /// (docs/charts/map-wide-scan-unnamed-entry.md). `Some("")` is a record with
    /// no name.
    pub fn lookup_by_wide_scan_index(&self, act_index: u16) -> Option<String> {
        let wanted = u32::from(act_index) & WIDE_SCAN_INDEX_MASK;
        let index = (0..self.len()).find(|&index| {
            record_id(&self.bytes, index).is_some_and(|id| id & WIDE_SCAN_INDEX_MASK == wanted)
        })?;
        self.copied_name(index)
    }

    fn copied_name(&self, index: usize) -> Option<String> {
        let offset = index.checked_mul(RECORD_SIZE)?;
        let field = self.bytes.get(offset..offset.checked_add(NAME_COPY_LEN)?)?;
        let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
        Some(String::from_utf8_lossy(&field[..end]).into_owned())
    }
}

fn record_id(bytes: &[u8], index: usize) -> Option<u32> {
    let offset = index.checked_mul(RECORD_SIZE)?;
    let end = offset.checked_add(RECORD_SIZE)?;
    let raw = bytes.get(offset + ID_OFFSET..end)?;
    Some(u32::from_le_bytes(raw.try_into().ok()?))
}

fn record_name(bytes: &[u8], index: usize) -> Option<&str> {
    let offset = index.checked_mul(RECORD_SIZE)?;
    let name_bytes = bytes.get(offset..offset.checked_add(NAME_LEN)?)?;
    let end = name_bytes.iter().position(|&b| b == 0).unwrap_or(NAME_LEN);
    let trimmed = &name_bytes[..end];
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.iter().all(|&b| (0x20..=0x7E).contains(&b)) {
        return None;
    }
    std::str::from_utf8(trimmed).ok()
}

fn index_by_embedded_id(bytes: &[u8]) -> HashMap<u32, usize> {
    let mut map: HashMap<u32, usize> = HashMap::new();
    for index in 0..bytes.len() / RECORD_SIZE {
        let Some(id) = record_id(bytes, index).filter(|&id| id != 0) else {
            continue;
        };
        match map.entry(id) {
            Entry::Vacant(slot) => {
                slot.insert(index);
            }
            Entry::Occupied(mut slot) => {
                if record_name(bytes, *slot.get()).is_none() && record_name(bytes, index).is_some()
                {
                    slot.insert(index);
                }
            }
        }
    }
    map
}

/// Inverse of [`split_id`]: the full entity unique-no for a zone-static
/// entity's 12-bit slot (targid), e.g. to name a wide-scan ActIndex.
pub fn compose_id(zone_id: u16, slot: u16) -> u32 {
    ID_MARKER | (u32::from(zone_id) << 12) | u32::from(slot & SLOT_MASK)
}

pub fn split_id(npc_id: u32) -> Option<(u16, u16)> {
    if (npc_id & ID_MARKER_MASK) != ID_MARKER {
        return None;
    }
    let zone = ((npc_id >> 12) & ZONE_FIELD_MASK) as u16;
    if zone > MAX_ZONE_ID {
        return None;
    }
    let slot = (npc_id & u32::from(SLOT_MASK)) as u16;
    Some((zone, slot))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_ZONE_ID: u16 = 230;

    fn entity_id(zone_id: u16, slot: u16) -> u32 {
        compose_id(zone_id, slot)
    }

    #[test]
    fn compose_id_roundtrips_through_split_id() {
        assert_eq!(split_id(compose_id(230, 10)), Some((230, 10)));
        assert_eq!(compose_id(230, 10), 17_719_306);
    }

    fn synth_table(zone_id: u16) -> NpcNameTable {
        let mut buf = vec![0u8; 11 * RECORD_SIZE];

        write_record(&mut buf, 0, b"none", 0);

        write_record(&mut buf, 1, b"Ceraule", entity_id(zone_id, 1));

        write_record(&mut buf, 10, b"Apairemant", entity_id(zone_id, 10));
        NpcNameTable::from_bytes(zone_id, buf)
    }

    fn synth_shifted_table(zone_id: u16) -> NpcNameTable {
        let mut buf = vec![0u8; 8 * RECORD_SIZE];
        write_record(&mut buf, 3, b"Voidwatch Purveyor", entity_id(zone_id, 5));
        write_record(&mut buf, 5, b"Rolandienne", entity_id(zone_id, 7));
        NpcNameTable::from_bytes(zone_id, buf)
    }

    fn write_record(buf: &mut [u8], index: usize, name: &[u8], id: u32) {
        let off = index * RECORD_SIZE;
        buf[off..off + name.len()].copy_from_slice(name);

        buf[off + ID_OFFSET..off + RECORD_SIZE].copy_from_slice(&id.to_le_bytes());
    }

    #[test]
    fn npc_list_file_id_switches_base_at_the_zone_dat_threshold() {
        assert_eq!(npc_list_file_id(230), 6950);
        assert_eq!(
            npc_list_file_id(ZONE_DAT_THRESHOLD - 1),
            u32::from(ZONE_DAT_THRESHOLD - 1) + NPC_LIST_FILE_ID_BASE
        );
        assert_eq!(npc_list_file_id(256), 86_491);
        assert_eq!(npc_list_file_id(299), 86_534);
    }

    #[test]
    fn split_id_extracts_zone_and_slot() {
        assert_eq!(split_id(17_719_306), Some((230, 10)));

        assert_eq!(split_id(0x0000_0000), None);
        assert_eq!(split_id(0x0200_0000), None);
    }

    #[test]
    fn a_wide_scan_index_takes_the_first_row_with_its_low_ten_bits() {
        let t = synth_table(230);
        let name = |act_index| t.lookup_by_wide_scan_index(act_index);
        assert_eq!(name(10).as_deref(), Some("Apairemant"));
        assert_eq!(name(0x40a).as_deref(), Some("Apairemant"));
        assert_eq!(name(0x400).as_deref(), Some("none"));
        assert_eq!(name(11), None);
    }

    #[test]
    fn lookup_by_slot_returns_name_at_slot() {
        let t = synth_table(230);
        assert_eq!(t.lookup_by_slot(1), Some("Ceraule"));
        assert_eq!(t.lookup_by_slot(10), Some("Apairemant"));
    }

    #[test]
    fn lookup_by_slot_zero_is_always_none() {
        let t = synth_table(230);
        assert_eq!(t.lookup_by_slot(0), None);
    }

    #[test]
    fn lookup_by_slot_returns_none_for_empty_record() {
        let t = synth_table(230);

        assert_eq!(t.lookup_by_slot(2), None);
    }

    #[test]
    fn lookup_by_slot_returns_none_for_out_of_range_slot() {
        let t = synth_table(230);
        assert_eq!(t.lookup_by_slot(999), None);
    }

    #[test]
    fn lookup_by_slot_rejects_non_ascii_name() {
        let mut buf = vec![0u8; 2 * RECORD_SIZE];
        write_record(&mut buf, 1, b"\x80valid?", 1);
        let t = NpcNameTable::from_bytes(230, buf);
        assert_eq!(t.lookup_by_slot(1), None);
    }

    #[test]
    fn lookup_by_slot_accepts_space_in_name() {
        let mut buf = vec![0u8; 2 * RECORD_SIZE];
        write_record(&mut buf, 1, b"Synergy Engineer", 1);
        let t = NpcNameTable::from_bytes(230, buf);
        assert_eq!(t.lookup_by_slot(1), Some("Synergy Engineer"));
    }

    #[test]
    fn lookup_by_id_returns_name_for_matching_zone() {
        let t = synth_table(230);
        assert_eq!(t.lookup_by_id(17_719_306), Some("Apairemant"));
    }

    #[test]
    fn lookup_by_id_rejects_wrong_zone() {
        let t = synth_table(230);

        let wrong_zone_id = 0x0100_0000 | (100u32 << 12) | 10;
        assert_eq!(t.lookup_by_id(wrong_zone_id), None);
    }

    #[test]
    fn lookup_by_id_rejects_ids_without_entity_marker() {
        let t = synth_table(230);

        assert_eq!(t.lookup_by_id(0x000E_600A), None);
    }

    #[test]
    fn lookup_record_by_id_distinguishes_an_empty_record_from_no_record() {
        let mut buf = vec![0u8; 4 * RECORD_SIZE];
        write_record(&mut buf, 1, b"", entity_id(TEST_ZONE_ID, 2));
        write_record(&mut buf, 2, b"Ceraule", entity_id(TEST_ZONE_ID, 3));
        let t = NpcNameTable::from_bytes(TEST_ZONE_ID, buf);

        assert_eq!(t.lookup_by_id(entity_id(TEST_ZONE_ID, 2)), None);
        assert_eq!(
            t.lookup_record_by_id(entity_id(TEST_ZONE_ID, 2)).as_deref(),
            Some("")
        );
        assert_eq!(
            t.lookup_record_by_id(entity_id(TEST_ZONE_ID, 3)).as_deref(),
            Some("Ceraule")
        );
        assert_eq!(t.lookup_record_by_id(entity_id(TEST_ZONE_ID, 4)), None);
        assert_eq!(
            t.lookup_record_by_id(0x0100_0000 | (100u32 << 12) | 3),
            None
        );
    }

    #[test]
    fn lookup_record_by_id_copies_at_most_24_bytes_of_the_name() {
        let mut buf = vec![0u8; 2 * RECORD_SIZE];
        write_record(
            &mut buf,
            1,
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZ12",
            entity_id(TEST_ZONE_ID, 5),
        );
        let t = NpcNameTable::from_bytes(TEST_ZONE_ID, buf);

        assert_eq!(
            t.lookup_record_by_id(entity_id(TEST_ZONE_ID, 5)).as_deref(),
            Some("ABCDEFGHIJKLMNOPQRSTUVWX")
        );
        assert_eq!(
            t.lookup_by_id(entity_id(TEST_ZONE_ID, 5)),
            Some("ABCDEFGHIJKLMNOPQRSTUVWXYZ12")
        );
    }

    #[test]
    fn record_id_reads_the_embedded_entity_id() {
        let t = synth_shifted_table(TEST_ZONE_ID);
        assert_eq!(t.record_id(3), Some(entity_id(TEST_ZONE_ID, 5)));
        assert_eq!(t.record_id(4), Some(0));
        assert_eq!(t.record_id(t.len()), None);
    }

    #[test]
    fn lookup_by_id_addresses_records_by_embedded_id_not_record_index() {
        let t = synth_shifted_table(TEST_ZONE_ID);

        assert_eq!(
            t.lookup_by_id(entity_id(TEST_ZONE_ID, 5)),
            Some("Voidwatch Purveyor")
        );
        assert_eq!(
            t.lookup_by_id(entity_id(TEST_ZONE_ID, 7)),
            Some("Rolandienne")
        );

        assert_eq!(t.lookup_by_slot(3), Some("Voidwatch Purveyor"));
        assert_eq!(t.lookup_by_slot(5), Some("Rolandienne"));
    }

    #[test]
    fn lookup_by_id_returns_none_rather_than_the_name_at_that_record_index() {
        let t = synth_shifted_table(TEST_ZONE_ID);
        assert_eq!(t.lookup_by_id(entity_id(TEST_ZONE_ID, 3)), None);
    }

    #[test]
    fn lookup_by_id_prefers_a_named_record_over_a_blank_duplicate() {
        let mut buf = vec![0u8; 4 * RECORD_SIZE];
        write_record(&mut buf, 1, b"", entity_id(TEST_ZONE_ID, 9));
        write_record(&mut buf, 2, b"Ceraule", entity_id(TEST_ZONE_ID, 9));
        let t = NpcNameTable::from_bytes(TEST_ZONE_ID, buf);

        assert_eq!(t.lookup_by_id(entity_id(TEST_ZONE_ID, 9)), Some("Ceraule"));
    }

    #[test]
    fn lookup_by_id_falls_back_to_slot_addressing_when_no_record_carries_an_id() {
        let mut buf = vec![0u8; 4 * RECORD_SIZE];
        write_record(&mut buf, 2, b"Ceraule", 0);
        let t = NpcNameTable::from_bytes(TEST_ZONE_ID, buf);

        assert_eq!(t.lookup_by_id(entity_id(TEST_ZONE_ID, 2)), Some("Ceraule"));
    }

    fn retail_table(zone_id: u16) -> Option<NpcNameTable> {
        let root = crate::archive::open_test_install()?;
        match NpcNameTable::open(&root, zone_id) {
            Ok(table) => Some(table),
            Err(err) => {
                eprintln!("skipping: no NPC-name table for zone {zone_id} ({err})");
                None
            }
        }
    }

    #[test]
    fn retail_table_resolves_every_named_record_through_its_own_embedded_id() {
        let Some(table) = retail_table(TEST_ZONE_ID) else {
            return;
        };

        let mut checked = 0usize;
        let mut shifted = 0usize;
        for index in 0..table.len() {
            let Some(id) = table.record_id(index).filter(|&id| id != 0) else {
                continue;
            };
            let Some((zone, slot)) = split_id(id) else {
                panic!("record {index} carries a non-entity id {id:#010x}");
            };
            assert_eq!(zone, TEST_ZONE_ID, "record {index} id {id:#010x}");
            if usize::from(slot) != index {
                shifted += 1;
            }
            let Some(name) = table.lookup_by_slot(index as u16) else {
                continue;
            };
            assert_eq!(
                table.lookup_by_id(id),
                Some(name),
                "record {index} id {id:#010x}"
            );
            checked += 1;
        }

        assert!(
            checked > 0,
            "zone {TEST_ZONE_ID} table had no named records"
        );
        assert!(
            shifted > 0,
            "zone {TEST_ZONE_ID} table has no index/slot drift, so this test is vacuous"
        );
    }

    /// Western Adoulin, the first zone whose list sits in the high block.
    const HIGH_TEST_ZONE_ID: u16 = 256;

    #[test]
    fn retail_high_zone_table_names_npcs_the_server_sends_without_a_name() {
        let Some(table) = retail_table(HIGH_TEST_ZONE_ID) else {
            return;
        };
        // The trial server sends these NPCs' 0x00E updates with the name bit
        // clear, so this list is their only name source, and the reference
        // draws their names. On 30261102_0 they are Clemmar, Kipligg and
        // Farso-Dafarso; older builds name the slots differently.
        for slot in [0x108, 0x131, 0x157] {
            let id = compose_id(HIGH_TEST_ZONE_ID, slot);
            assert!(table.lookup_by_id(id).is_some(), "npc {id} has no name");
        }
    }

    /// High-block NPCs that the reference names in paired trials on game
    /// 30261102_0, where Kuluu showed the wire name or `???` (kuluu-next-n2df.15).
    /// The list holds the full name, past the 16-byte wire field.
    #[test]
    fn retail_high_zone_lists_give_the_names_the_reference_draws() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        // Names observed on retail 30261102_0; the HorizonXI list names these slots differently.
        if !crate::archive::is_retail_test_install(&root) {
            return;
        }
        for (zone, npc_id, name) in [
            (289, 17_961_728, "???"),
            (289, 17_961_712, "Register of Deeds"),
            (289, 17_961_711, "Dremi"),
            (280, 17_924_125, "Green Thumb Moogle"),
            (256, 17_826_044, "Ruth"),
            (256, 17_826_074, "Dangueubert"),
        ] {
            assert_eq!(
                npc_list_file_id(zone),
                NPC_LIST_HIGH_FILE_ID_BASE + u32::from(zone)
            );
            let table = NpcNameTable::open(&root, zone)
                .unwrap_or_else(|err| panic!("zone {zone} list: {err}"));
            assert_eq!(table.lookup_by_id(npc_id), Some(name), "npc {npc_id}");
        }
    }

    #[test]
    fn retail_lists_embed_their_own_zone_ids_on_both_sides_of_the_threshold() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let mut low = 0usize;
        let mut high = 0usize;
        for zone in 0..=299u16 {
            let Ok(table) = NpcNameTable::open(&root, zone) else {
                continue;
            };
            let zones: Vec<u16> = (0..table.len())
                .filter_map(|index| table.record_id(index).and_then(split_id))
                .map(|(z, _)| z)
                .collect();
            if zones.is_empty() {
                continue;
            }
            let own = zones.iter().filter(|&&z| z == zone).count();
            assert!(
                own * 2 > zones.len(),
                "zone {zone} list embeds {own} of {} ids from its own zone",
                zones.len()
            );
            if zone < ZONE_DAT_THRESHOLD {
                low += 1;
            } else {
                high += 1;
            }
        }
        assert!(low > 0 && high > 0, "lists checked: {low} low, {high} high");
    }

    /// LSB's display names for the test zone: data/zones/southern_san_doria/npcs.yaml
    /// (zone 230's directory is its enum key in vendor/server/data/enums/zone.yaml).
    const LSB_TEST_ZONE_NPCS_YAML: &str = "vendor/server/data/zones/southern_san_doria/npcs.yaml";

    fn lsb_npc_list() -> Option<HashMap<u32, String>> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()?
            .join(LSB_TEST_ZONE_NPCS_YAML);
        let src = match fs::read_to_string(&path) {
            Ok(src) => src,
            Err(err) => {
                eprintln!("skipping: {} unreadable ({err})", path.display());
                return None;
            }
        };
        let npcs = lsb_scrape::parse_yaml_npcs(&src)
            .unwrap_or_else(|e| panic!("{}: {e:#}", path.display()));
        Some(
            npcs.into_iter()
                .filter_map(|(id, npc)| {
                    let name: Option<String> = npc
                        .field("display_name")
                        .unwrap_or_else(|e| panic!("{}: npc {id}: {e:#}", path.display()));
                    name.map(|name| (id, name))
                })
                .collect(),
        )
    }

    #[test]
    fn retail_names_match_the_lsb_npc_list_for_the_reported_ids() {
        const REPORTED_IDS: [u32; 3] = [17_719_636, 17_719_638, 17_719_640];

        let Some(table) = retail_table(TEST_ZONE_ID) else {
            return;
        };
        let Some(npc_list) = lsb_npc_list() else {
            return;
        };

        for id in REPORTED_IDS {
            let expected = npc_list
                .get(&id)
                .unwrap_or_else(|| panic!("{LSB_TEST_ZONE_NPCS_YAML} has no row for {id}"));
            assert_eq!(table.lookup_by_id(id), Some(expected.as_str()), "npc {id}");
        }
    }
}
