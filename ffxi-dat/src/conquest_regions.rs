use std::path::Path;

use crate::pol1;

const REGION_COUNT: usize = 19;
const ZONE_COUNT: usize = 146;
const ZONE_LABEL_OFFSET: usize = 0x160;
const CITY_COUNT: usize = 4;
const CITY_LABEL_DISTANCE: usize = 0x74;
const LABEL_STRIDE: usize = 8;
const MARKER_STRIDE: usize = 32;
const MARKER_OFFSET: usize = 0x882;
const LABEL_SIDE_OFFSET: usize = 13;
const MAP_EXTENT: f32 = 512.0;

/// The side of a marker where its label is drawn.
/// The sampled labels are in `docs/conquest-region-november-observations.json`
/// under `kuluu_view`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelSide {
    Above,
    Below,
    Left,
    Right,
}

impl LabelSide {
    pub(crate) fn from_marker(value: u8) -> Self {
        match value {
            1 => Self::Below,
            2 => Self::Left,
            3 => Self::Right,
            _ => Self::Above,
        }
    }
}

/// One installed Conquest region in response-entry order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConquestRegion {
    pub text_id: u16,
    pub map_x: f32,
    pub map_y: f32,
    pub label_side: LabelSide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConquestMarker {
    City(usize),
    Region(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConquestLocality {
    pub zone: u16,
    pub region: usize,
    pub text_id: u16,
    pub map_x: f32,
    pub map_y: f32,
    pub label_side: LabelSide,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConquestLocations {
    pub cities: [ConquestRegion; CITY_COUNT],
    pub regions: [ConquestRegion; REGION_COUNT],
    pub localities: Vec<ConquestLocality>,
    zone_markers: Vec<(u16, ConquestMarker)>,
}

impl ConquestLocations {
    pub fn marker_for_zone(&self, zone: u16) -> Option<ConquestMarker> {
        self.zone_markers
            .iter()
            .find_map(|(id, marker)| (*id == zone).then_some(*marker))
    }

    /// Each zone with the city or region marker that stands for it.
    pub fn zone_markers(&self) -> &[(u16, ConquestMarker)] {
        &self.zone_markers
    }
}

/// Reads qualified map-content coordinates from the installed game executable.
/// Returns None when its tables are missing, ambiguous or malformed.
/// The current-build evidence is in `docs/conquest-region-november-observations.json`.
pub fn read_conquest_regions(root: &Path) -> Option<ConquestLocations> {
    let bytes = std::fs::read(root.join("FFXiMain.dll")).ok()?;
    let data = pol1::find_section(&bytes, b".data\0\0\0")?;
    let start = data.pointer_to_raw_data as usize;
    let end = start.checked_add(data.size_of_raw_data as usize)?;
    parse_conquest_regions(bytes.get(start..end)?)
}

/// The offset in `.data` of the region label records, found by content.
pub(crate) fn label_anchor(data: &[u8]) -> Option<usize> {
    let mut signature = Vec::new();
    for (marker, label) in (5_u16..9).zip(4_u16..8) {
        signature.extend_from_slice(&marker.to_le_bytes());
        signature.extend_from_slice(&u16::MAX.to_le_bytes());
        signature.extend_from_slice(&label.to_le_bytes());
        signature.extend_from_slice(&0_u16.to_le_bytes());
    }
    let mut matches = data
        .windows(signature.len())
        .enumerate()
        .filter_map(|(i, bytes)| (bytes == signature).then_some(i));
    let labels = matches.next()?;
    matches.next().is_none().then_some(labels)
}

fn parse_conquest_regions(data: &[u8]) -> Option<ConquestLocations> {
    let labels = label_anchor(data)?;
    let markers = labels.checked_add(MARKER_OFFSET)?;
    let u16_at = |offset: usize| -> Option<u16> {
        Some(u16::from_le_bytes(
            data.get(offset..offset.checked_add(2)?)?.try_into().ok()?,
        ))
    };
    let read_locations = |label_start: usize, marker_start: usize, count: usize, first_id: u16| {
        let mut result = Vec::with_capacity(count);
        for i in 0..count {
            let label = label_start.checked_add(i * LABEL_STRIDE)?;
            if u16_at(label)? != first_id + i as u16
                || u16_at(label + 2)? != u16::MAX
                || u16_at(label + 6)? != 0
            {
                return None;
            }
            let marker = marker_start.checked_add(i * MARKER_STRIDE)?;
            let x = u16_at(marker + 4)?;
            let y = u16_at(marker + 6)?;
            if x > MAP_EXTENT as u16 || y > MAP_EXTENT as u16 {
                return None;
            }
            result.push(ConquestRegion {
                text_id: u16_at(label + 4)?,
                map_x: f32::from(x) / MAP_EXTENT,
                map_y: f32::from(y) / MAP_EXTENT,
                label_side: LabelSide::from_marker(*data.get(marker + LABEL_SIDE_OFFSET)?),
            });
        }
        Some(result)
    };
    let mut zone_markers = Vec::new();
    let mut localities = Vec::new();
    let zone_table = labels.checked_add(ZONE_LABEL_OFFSET)?;
    for i in 0..ZONE_COUNT {
        let entry = zone_table.checked_add(i * LABEL_STRIDE)?;
        let id = u16_at(entry)?;
        let zone = u16_at(entry + 2)?;
        if id == 0 && zone == 0 {
            continue;
        }
        let marker = match id {
            1..=4 => ConquestMarker::City(usize::from(id - 1)),
            5..=23 => ConquestMarker::Region(usize::from(id - 5)),
            _ => return None,
        };
        if zone == 0 || zone_markers.iter().any(|(existing, _)| *existing == zone) {
            return None;
        }
        zone_markers.push((zone, marker));
        if let ConquestMarker::Region(region) = marker {
            let text_id = u16_at(entry + 4)?;
            if text_id != u16::MAX {
                let position = markers.checked_add((REGION_COUNT + i) * MARKER_STRIDE)?;
                let x = u16_at(position + 4)?;
                let y = u16_at(position + 6)?;
                if x > MAP_EXTENT as u16 || y > MAP_EXTENT as u16 {
                    return None;
                }
                localities.push(ConquestLocality {
                    zone,
                    region,
                    text_id,
                    map_x: f32::from(x) / MAP_EXTENT,
                    map_y: f32::from(y) / MAP_EXTENT,
                    label_side: LabelSide::from_marker(*data.get(position + LABEL_SIDE_OFFSET)?),
                });
            }
        }
    }
    Some(ConquestLocations {
        zone_markers,
        localities,
        cities: read_locations(
            labels.checked_sub(CITY_LABEL_DISTANCE)?,
            markers.checked_sub(CITY_COUNT * MARKER_STRIDE)?,
            CITY_COUNT,
            1,
        )?
        .try_into()
        .ok()?,
        regions: read_locations(labels, markers, REGION_COUNT, 5)?
            .try_into()
            .ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut bytes =
            vec![
                0;
                CITY_LABEL_DISTANCE + MARKER_OFFSET + (REGION_COUNT + ZONE_COUNT) * MARKER_STRIDE
            ];
        for i in 0..CITY_COUNT {
            let label = i * LABEL_STRIDE;
            bytes[label..label + 2].copy_from_slice(&(1 + i as u16).to_le_bytes());
            bytes[label + 2..label + 4].copy_from_slice(&u16::MAX.to_le_bytes());
            bytes[label + 4..label + 6].copy_from_slice(&(i as u16).to_le_bytes());
        }
        for i in 0..REGION_COUNT {
            let label = CITY_LABEL_DISTANCE + i * LABEL_STRIDE;
            bytes[label..label + 2].copy_from_slice(&(5 + i as u16).to_le_bytes());
            bytes[label + 2..label + 4].copy_from_slice(&u16::MAX.to_le_bytes());
            bytes[label + 4..label + 6].copy_from_slice(&(4 + i as u16).to_le_bytes());
            let marker = CITY_LABEL_DISTANCE + MARKER_OFFSET + i * MARKER_STRIDE;
            bytes[marker + 4..marker + 6].copy_from_slice(&(10 * i as u16).to_le_bytes());
        }
        let zone = CITY_LABEL_DISTANCE + ZONE_LABEL_OFFSET;
        bytes[zone..zone + 2].copy_from_slice(&1_u16.to_le_bytes());
        bytes[zone + 2..zone + 4].copy_from_slice(&232_u16.to_le_bytes());
        bytes[zone + 4..zone + 6].copy_from_slice(&u16::MAX.to_le_bytes());
        bytes[zone + 8..zone + 10].copy_from_slice(&5_u16.to_le_bytes());
        bytes[zone + 10..zone + 12].copy_from_slice(&100_u16.to_le_bytes());
        bytes[zone + 12..zone + 14].copy_from_slice(&100_u16.to_le_bytes());
        let position = CITY_LABEL_DISTANCE + MARKER_OFFSET + (REGION_COUNT + 1) * MARKER_STRIDE;
        bytes[position + 4..position + 6].copy_from_slice(&162_u16.to_le_bytes());
        bytes[position + 6..position + 8].copy_from_slice(&162_u16.to_le_bytes());
        bytes[position + LABEL_SIDE_OFFSET] = 2;
        bytes
    }

    #[test]
    fn rejects_ambiguous_or_invalid_tables() {
        let bytes = fixture();
        let regions = parse_conquest_regions(&bytes).unwrap();
        assert_eq!(regions.marker_for_zone(232), Some(ConquestMarker::City(0)));
        assert_eq!(regions.marker_for_zone(999), None);
        assert_eq!(regions.localities.len(), 1);
        assert_eq!(regions.localities[0].zone, 100);
        assert_eq!(regions.localities[0].region, 0);
        assert_eq!(regions.localities[0].map_x, 162.0 / MAP_EXTENT);
        assert_eq!(regions.localities[0].label_side, LabelSide::Left);
        assert_eq!(regions.regions[3].label_side, LabelSide::Above);
        assert_eq!(regions.regions[3].text_id, 7);
        assert_eq!(regions.regions[3].map_x, 30.0 / MAP_EXTENT);
        assert!(parse_conquest_regions(&[bytes.as_slice(), bytes.as_slice()].concat()).is_none());
        let mut invalid = bytes;
        invalid[CITY_LABEL_DISTANCE + MARKER_OFFSET + 4..CITY_LABEL_DISTANCE + MARKER_OFFSET + 6]
            .copy_from_slice(&513_u16.to_le_bytes());
        assert!(parse_conquest_regions(&invalid).is_none());
    }

    #[test]
    fn installed_region_labels_and_coordinates_match_qualified_samples() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let regions = read_conquest_regions(root.root()).expect("Conquest regions");
        let labels = crate::MenuTextTable::open_from_root(&root, 55654);
        assert_eq!(regions.marker_for_zone(232), Some(ConquestMarker::City(0)));
        assert_eq!(
            regions.marker_for_zone(100),
            Some(ConquestMarker::Region(0))
        );
        let locality_labels = crate::MenuTextTable::open_from_root(&root, 55661);
        if locality_labels.get(100).is_none() {
            eprintln!("SKIP: this install has no Conquest locality names");
            return;
        }
        let west = regions
            .localities
            .iter()
            .find(|entry| entry.zone == 100)
            .unwrap();
        assert_eq!((west.region, west.text_id), (0, 100));
        assert_eq!(
            (west.map_x, west.map_y),
            (162.0 / MAP_EXTENT, 162.0 / MAP_EXTENT)
        );
        assert_eq!(west.label_side, LabelSide::Left);
        assert_eq!(regions.cities[0].label_side, LabelSide::Above);
        assert_eq!(regions.regions[0].label_side, LabelSide::Right);
        let side_of = |name: &str| {
            regions
                .localities
                .iter()
                .find(|entry| locality_labels.get(entry.text_id) == Some(name))
                .map(|entry| entry.label_side)
        };
        assert_eq!(side_of("E.Ronfaure"), Some(LabelSide::Right));
        assert_eq!(side_of("K.Ranperre Tomb"), Some(LabelSide::Below));
        assert_eq!(locality_labels.get(west.text_id), Some("W.Ronfaure"));
        assert_eq!(labels.get(regions.cities[0].text_id), Some("San d'Oria"));
        assert_eq!(labels.get(regions.cities[3].text_id), Some("Jeuno"));
        for (index, name) in [(0, "Ronfaure"), (2, "Norvallen"), (8, "Fauregandi")] {
            assert_eq!(labels.get(regions.regions[index].text_id), Some(name));
        }
        assert_eq!(
            (regions.regions[0].map_x, regions.regions[0].map_y),
            (177.0 / MAP_EXTENT, 182.0 / MAP_EXTENT)
        );
    }
}
