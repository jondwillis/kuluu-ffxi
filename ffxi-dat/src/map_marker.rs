//! Map markers an event menu can preview, such as the Home Point crystals.
//!
//! The layout is recorded in docs/event-map-query-observations.md under
//! "Marker records".

/// The marker table's file id for the English client.
pub const MAP_MARKER_FILE_ID: u32 = 55504;

const RECORD_LEN: usize = 0x1400;
/// A record starts with its u32 record id.
const RECORD_HEADER_LEN: usize = 4;
const ENTRIES_PER_RECORD: usize = 32;
const ENTRY_LEN: usize = 20;
/// Each stored byte is rotated left by this count.
const BYTE_ROTATION: u32 = 5;
/// The file stores positions in thousandths of a world unit.
const POSITION_UNITS: f32 = 1000.0;

/// One marker: a place on one map of one zone.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapMarker {
    pub id: u16,
    pub category: u16,
    pub zone: u16,
    /// The sub-zone id of the zone map that holds the marker.
    pub sub_map: u8,
    /// The bit of the marker's category in the registration mask block. It
    /// equals `id` only for Home Points.
    pub registration_bit: u8,
    /// World X and Z.
    pub position: [f32; 2],
}

/// Every used marker of the table, in file order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MapMarkerTable {
    markers: Vec<MapMarker>,
}

impl MapMarkerTable {
    /// `None` when the bytes are not a whole number of records.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.is_empty() || !bytes.len().is_multiple_of(RECORD_LEN) {
            return None;
        }
        let mut markers = Vec::new();
        for record in bytes.as_chunks::<RECORD_LEN>().0 {
            let entries = &record[RECORD_HEADER_LEN..][..ENTRIES_PER_RECORD * ENTRY_LEN];
            for stored in entries.as_chunks::<ENTRY_LEN>().0 {
                let mut entry = [0u8; ENTRY_LEN];
                for (plain, byte) in entry.iter_mut().zip(stored) {
                    *plain = byte.rotate_right(BYTE_ROTATION);
                }
                let word = |at: usize| u16::from_le_bytes([entry[at], entry[at + 1]]);
                let coordinate = |at: usize| {
                    let raw = i32::from_le_bytes([
                        entry[at],
                        entry[at + 1],
                        entry[at + 2],
                        entry[at + 3],
                    ]);
                    raw as f32 / POSITION_UNITS
                };
                // Zone 0 marks an unused entry.
                if word(4) == 0 {
                    continue;
                }
                markers.push(MapMarker {
                    id: word(0),
                    category: word(2),
                    zone: word(4),
                    sub_map: entry[6],
                    registration_bit: entry[7],
                    position: [coordinate(8), coordinate(12)],
                });
            }
        }
        Some(Self { markers })
    }

    /// Every marker placed on one map, in file order.
    pub fn in_map(&self, zone: u16, sub_map: u8) -> impl Iterator<Item = &MapMarker> + '_ {
        self.markers
            .iter()
            .filter(move |marker| marker.zone == zone && marker.sub_map == sub_map)
    }

    pub fn find(&self, category: u16, id: u16) -> Option<&MapMarker> {
        self.markers
            .iter()
            .find(|marker| marker.category == category && marker.id == id)
    }

    /// The markers of one category on one map.
    pub fn on_map(
        &self,
        category: u16,
        zone: u16,
        sub_map: u8,
    ) -> impl Iterator<Item = &MapMarker> + '_ {
        self.markers.iter().filter(move |marker| {
            marker.category == category && marker.zone == zone && marker.sub_map == sub_map
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored_entry(id: u16, category: u16, zone: u16, sub_map: u8, x: i32, z: i32) -> Vec<u8> {
        let mut entry = Vec::with_capacity(ENTRY_LEN);
        entry.extend(id.to_le_bytes());
        entry.extend(category.to_le_bytes());
        entry.extend(zone.to_le_bytes());
        entry.extend([sub_map, id as u8]);
        entry.extend(x.to_le_bytes());
        entry.extend(z.to_le_bytes());
        entry.resize(ENTRY_LEN, 0);
        entry.iter().map(|b| b.rotate_left(BYTE_ROTATION)).collect()
    }

    #[test]
    fn used_entries_decode_and_unused_ones_are_dropped() {
        let mut bytes = vec![0u8; RECORD_LEN * 2];
        let second = RECORD_LEN + RECORD_HEADER_LEN + ENTRY_LEN;
        bytes[RECORD_HEADER_LEN..][..ENTRY_LEN]
            .copy_from_slice(&stored_entry(0, 0, 230, 0, -85_468, -66_454));
        bytes[second..][..ENTRY_LEN].copy_from_slice(&stored_entry(17, 0, 238, 1, 1_000, -2_000));
        let table = MapMarkerTable::parse(&bytes).unwrap();
        assert_eq!(table.markers.len(), 2);
        let first = table.find(0, 0).unwrap();
        assert_eq!((first.zone, first.sub_map), (230, 0));
        assert!((first.position[0] + 85.468).abs() < 1e-3);
        assert!((first.position[1] + 66.454).abs() < 1e-3);
        assert_eq!(table.on_map(0, 238, 1).count(), 1);
        assert!(table.find(1, 0).is_none());
        assert_eq!(table.find(0, 17).map(|m| m.registration_bit), Some(17));
    }

    #[test]
    fn a_partial_record_is_refused() {
        assert!(MapMarkerTable::parse(&[0u8; RECORD_LEN - 1]).is_none());
        assert!(MapMarkerTable::parse(&[]).is_none());
    }

    /// The Home Point entries the event research decoded from the game data.
    #[test]
    #[ignore = "needs the game install (FFXI_DAT_PATH)"]
    fn canonical_home_point_markers_match_the_recorded_entries() {
        let root = crate::archive::open_test_install().expect("game install");
        let path = root.resolve(MAP_MARKER_FILE_ID).unwrap().path_under(&root);
        let table = MapMarkerTable::parse(&std::fs::read(path).unwrap()).unwrap();
        let bastok_markets = table.find(0, 11).unwrap();
        assert_eq!((bastok_markets.zone, bastok_markets.sub_map), (235, 0));
        assert_eq!(bastok_markets.position, [-344.0, -155.0]);
        assert_eq!(
            table.find(0, 17).map(|m| (m.zone, m.sub_map)),
            Some((238, 1))
        );
        assert_eq!(
            table.markers.iter().filter(|m| m.category == 0).count(),
            121
        );
    }
}
