//! The marker tables of the Besieged, Campaign and Colonization maps.
//!
//! The pinned reference keeps one static table per map in `FFXiMain.dll`
//! `.data`, beside the Conquest tables. Each 32-byte entry has a position,
//! a label side and a kind, and takes an 8-byte label record that names the
//! region, the zone and the text. The records sit at fixed places from the
//! Conquest label anchor, so the reader finds them without build addresses.
//! The table order is game data: the Besieged block of s2c 0x05E indexes it.

use std::path::Path;

use crate::conquest_regions::{label_anchor, LabelSide};
use crate::pol1;

/// Which expansion map a table belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegionMarkerMap {
    Besieged,
    Campaign,
    Colonization,
}

/// How an entry is drawn and when it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionMarkerKind {
    /// A city or a nation.
    Seat,
    /// A region of the map.
    Territory,
    /// A zone of a region.
    Zone,
    /// A front's name, with no marker.
    Front,
    /// A beastman stronghold of the Campaign map.
    Stronghold,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionMarker {
    /// The region the entry is or belongs to.
    pub region: u16,
    /// The zone of a [`RegionMarkerKind::Zone`] entry.
    pub zone: Option<u16>,
    pub text_id: u16,
    /// `text_id` indexes the zone names, not the region names.
    pub zone_name: bool,
    pub map_x: f32,
    pub map_y: f32,
    pub label_side: LabelSide,
    pub kind: RegionMarkerKind,
    /// The reference's sprite number for the marker.
    pub sprite: u16,
    /// The place of a Campaign area's record in s2c 0x071 mode 2; zero for
    /// every other entry.
    pub area: u8,
    /// False for an entry the reference never draws.
    pub used: bool,
}

const ENTRY_STRIDE: usize = 32;
const RECORD_STRIDE: usize = 8;
const FLAG_USED: u8 = 0x40;
const SPRITE_OFFSET: usize = 2;
const X_OFFSET: usize = 6;
const Y_OFFSET: usize = 8;
const SIDE_OFFSET: usize = 15;
const KIND_OFFSET: usize = 16;
const MAP_EXTENT: u16 = 512;
/// A record's zone field when the entry names no zone.
const NO_ZONE: [u16; 2] = [u16::MAX, u16::MAX - 1];

/// The Ra'Kaznar region of the Colonization map.
const RA_KAZNAR: u16 = 9;

/// Places relative to the Conquest label anchor: the marker table, then each
/// run of label records as (offset, count), in table order.
struct Layout {
    table: isize,
    records: [(isize, usize); 3],
    mode: u8,
}

impl RegionMarkerMap {
    const fn layout(self) -> Layout {
        match self {
            Self::Besieged => Layout {
                table: 0x1D20,
                records: [(-0x54, 1), (0x98, 5), (0x5F0, 28)],
                mode: 1,
            },
            Self::Campaign => Layout {
                table: 0x2160,
                records: [(-0x48, 8), (0xC0, 8), (0x6D0, 26)],
                mode: 2,
            },
            Self::Colonization => Layout {
                table: 0x26A0,
                records: [(-0x8, 1), (0x100, 8), (0x7A0, 12)],
                mode: 3,
            },
        }
    }
}

/// Reads one map's markers, in table order, from the installed game
/// executable. Returns None when the tables are missing or malformed.
pub fn read_region_markers(root: &Path, map: RegionMarkerMap) -> Option<Vec<RegionMarker>> {
    let bytes = std::fs::read(root.join("FFXiMain.dll")).ok()?;
    let data = pol1::find_section(&bytes, b".data\0\0\0")?;
    let start = data.pointer_to_raw_data as usize;
    let end = start.checked_add(data.size_of_raw_data as usize)?;
    parse_region_markers(bytes.get(start..end)?, map)
}

fn parse_region_markers(data: &[u8], map: RegionMarkerMap) -> Option<Vec<RegionMarker>> {
    let anchor = label_anchor(data)?;
    let layout = map.layout();
    let records = layout.records.iter().flat_map(|(offset, count)| {
        (0..*count).map(move |i| anchor.checked_add_signed(offset + (i * RECORD_STRIDE) as isize))
    });
    let table = anchor.checked_add_signed(layout.table)?;
    records
        .enumerate()
        .map(|(index, record)| {
            let record = data.get(record?..)?.get(..RECORD_STRIDE)?;
            let entry = data
                .get(table + index * ENTRY_STRIDE..)?
                .get(..ENTRY_STRIDE)?;
            let half = |bytes: &[u8], at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
            // The high byte of a Campaign record's mode numbers the area.
            if record[6] != layout.mode {
                return None;
            }
            let zone = half(record, 2);
            let (map_x, map_y) = (half(entry, X_OFFSET), half(entry, Y_OFFSET));
            if map_x > MAP_EXTENT || map_y > MAP_EXTENT {
                return None;
            }
            let kind = match entry[KIND_OFFSET] {
                0 => RegionMarkerKind::Seat,
                1 => RegionMarkerKind::Territory,
                2 => RegionMarkerKind::Zone,
                3 => RegionMarkerKind::Front,
                4 => RegionMarkerKind::Stronghold,
                _ => return None,
            };
            let region = half(record, 0);
            let zone = (!NO_ZONE.contains(&zone)).then_some(zone);
            // The Adoulin regions are named after their first zones, except
            // the city and Ra'Kaznar.
            let zone_name = match map {
                RegionMarkerMap::Colonization => {
                    index != 0 && !(kind == RegionMarkerKind::Territory && region == RA_KAZNAR)
                }
                RegionMarkerMap::Besieged | RegionMarkerMap::Campaign => zone.is_some(),
            };
            Some(RegionMarker {
                region,
                zone,
                text_id: half(record, 4),
                zone_name,
                map_x: f32::from(map_x) / f32::from(MAP_EXTENT),
                map_y: f32::from(map_y) / f32::from(MAP_EXTENT),
                label_side: LabelSide::from_marker(entry[SIDE_OFFSET]),
                kind,
                sprite: half(entry, SPRITE_OFFSET),
                area: record[7],
                used: entry[0] & FLAG_USED != 0,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_region_markers_read_when_available() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let read = |map| read_region_markers(root.root(), map).expect("installed marker table");
        let besieged = read(RegionMarkerMap::Besieged);
        assert_eq!(besieged.len(), 34);
        assert_eq!(
            (besieged[0].text_id, besieged[0].kind),
            (28, RegionMarkerKind::Seat)
        );
        // The three strongholds that have their own panel.
        assert_eq!([2, 3, 4].map(|i: usize| besieged[i].text_id), [30, 31, 32]);
        assert_eq!(besieged[6].zone, Some(48));
        assert!(!besieged[8].used);

        let campaign = read(RegionMarkerMap::Campaign);
        assert_eq!(campaign.len(), 42);
        assert_eq!(
            (campaign[3].text_id, campaign[3].kind),
            (3, RegionMarkerKind::Seat)
        );
        assert_eq!(campaign[8].kind, RegionMarkerKind::Front);
        assert_eq!(campaign[16].zone, Some(80));
        assert_eq!([campaign[16].area, campaign[41].area], [0, 25]);

        let colonization = read(RegionMarkerMap::Colonization);
        assert_eq!(colonization.len(), 21);
        assert_eq!(colonization[0].text_id, 49);
        assert_eq!(colonization[9].zone, Some(256));
        assert_eq!(colonization[9].region, colonization[0].region);
    }
}
