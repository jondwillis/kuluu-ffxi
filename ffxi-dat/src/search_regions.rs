//! The region rows and zone labels of Search > Area.
//!
//! The area list draws regions after its three scope rows. Each region holds
//! a zone list, and a row shows how many of those zones the character has
//! visited. The zone lists and the zone names live in `FFXiMain.dll`'s `.data`
//! section, so they are read from the install, not copied
//! (docs/search-region-table-observations-20261201.json):
//!
//! * The region table is zero-terminated runs of u16 zone ids, one run per
//!   region, found by the run of the four San d'Oria zones that opens it.
//! * The zone names are 12-byte records indexed by zone id: a pointer to the
//!   full name, a zero word, and a pointer to the short name.
//!
//! Which regions the list draws, in which order and under which names is not
//! in the table. [`REGION_LAYOUT`] holds what the reference list drew.

use std::collections::BTreeMap;
use std::path::Path;

use crate::pol1;

/// Regions in the table, and in the list when every zone is visited.
pub const REGION_COUNT: usize = 49;

/// The first zones of the table, which locate it.
const TABLE_ANCHOR: [u16; 12] = [230, 231, 232, 233, 0, 0, 234, 235, 236, 237, 0, 0];

/// Bytes of one zone name record.
const RECORD_SIZE: usize = 12;
/// The zone whose full name anchors the record table.
const ANCHOR_ZONE: u16 = 230;
const ANCHOR_NAME: &str = "Southern San d'Oria";
const ANCHOR_SHORT: &str = "SSandOria";
/// Zone ids the area list never offers and a Current Region query never
/// sends. The reference list omitted one zone from each of three regions even
/// with every zone visited: Throne Room [S], Ra'Kaznar Turris and Mount
/// Kamihr. Its Current Region results also left out players in Throne Room [S]
/// and Mount Kamihr; no query was tried with a player in Ra'Kaznar Turris.
pub const OMITTED_ZONES: [u16; 3] = [156, 277, 282];

/// What the reference area list drew, in order: the label of each region row
/// and its row in the zone table. The labels are the reference's text.
/// Table rows 0 to 27 and 29 to 32 name the same regions as the entries of
/// the region name table (ROM/97/48.DAT) from entry 29 on; the labels of
/// rows 33 and up are in no data file the install holds.
pub const REGION_LAYOUT: [(&str, usize); REGION_COUNT] = [
    ("San d'Oria", 0),
    ("Bastok", 1),
    ("Windurst", 2),
    ("Jeuno", 3),
    ("West Aht Urhgan", 28),
    ("The Adoulin Islands", 44),
    ("Ronfaure", 4),
    ("Zulkheim", 5),
    ("Norvallen", 6),
    ("Gustaberg", 7),
    ("Derfland", 8),
    ("Sarutabaruta", 9),
    ("Kolshushu", 10),
    ("Aragoneu", 11),
    ("Fauregandi", 12),
    ("Valdeaunia", 13),
    ("Qufim", 14),
    ("Li'Telor", 15),
    ("Kuzotz", 16),
    ("Vollbow", 17),
    ("Elshimo Lowlands", 18),
    ("Elshimo Uplands", 19),
    ("Tu'Lia", 20),
    ("Dynamis", 21),
    ("Movalpolos", 22),
    ("Tavnazian Marquisate", 23),
    ("Tavnazian Archipelago", 24),
    ("Promyvion", 25),
    ("Lumoria", 26),
    ("Limbus", 27),
    ("Mamool Ja Savagelands", 29),
    ("Halvung Territory", 30),
    ("Arrapago Islands", 31),
    ("Ruins of Alzadaal", 32),
    ("The Ronfaure Front", 33),
    ("The Norvallen Front", 34),
    ("The Gustaberg Front", 35),
    ("The Derfland Front", 36),
    ("The Sarutabaruta Front", 37),
    ("The Aragoneu Front", 38),
    ("The Fauregandi Front", 39),
    ("The Valdeaunia Front", 40),
    ("Abyssea", 41),
    ("The Threshold", 42),
    ("Abdhaljs", 43),
    ("East Ulbuka Territory", 45),
    ("Ra'Kaznar", 46),
    ("Escha", 47),
    ("Far East", 48),
];

/// One region row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRegion {
    pub name: &'static str,
    /// Every zone of the region in table order, visited or not.
    pub zones: Vec<u16>,
}

/// A zone's two names: the full name a list row draws and the short name in
/// parentheses beside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneLabel {
    pub name: String,
    pub short: String,
}

/// The area list's regions and the zones' labels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchAreas {
    regions: Vec<SearchRegion>,
    labels: BTreeMap<u16, ZoneLabel>,
}

impl SearchAreas {
    /// Reads the tables from the install at `root`. `None` when the
    /// executable is missing or its tables are absent or ambiguous.
    pub fn read(root: &Path) -> Option<Self> {
        Self::parse(&std::fs::read(root.join("FFXiMain.dll")).ok()?)
    }

    /// Reads the tables from the bytes of `FFXiMain.dll`.
    pub fn parse(dll: &[u8]) -> Option<Self> {
        let data = pol1::find_section(dll, b".data\0\0\0")?;
        let start = data.pointer_to_raw_data as usize;
        let section = dll.get(start..start.checked_add(data.size_of_raw_data as usize)?)?;
        let first_byte = image_base(dll)?.checked_add(data.virtual_address)?;
        parse_data(section, first_byte)
    }

    /// Builds the tables from the zone rows of the table and a source of zone
    /// labels, for hosts and tests that hold no executable.
    ///
    /// # Panics
    ///
    /// Panics when `rows` holds fewer rows than [`REGION_LAYOUT`] reads.
    pub fn from_rows(rows: Vec<Vec<u16>>, label: impl Fn(u16) -> Option<ZoneLabel>) -> Self {
        let labels = rows
            .iter()
            .flatten()
            .filter_map(|zone| Some((*zone, label(*zone)?)))
            .collect();
        let regions = REGION_LAYOUT
            .iter()
            .map(|(name, row)| SearchRegion {
                name,
                zones: rows[*row].clone(),
            })
            .collect();
        Self { regions, labels }
    }

    /// The regions in the order the list draws them when every zone is
    /// visited.
    pub fn regions(&self) -> &[SearchRegion] {
        &self.regions
    }

    pub fn label(&self, zone: u16) -> Option<&ZoneLabel> {
        self.labels.get(&zone)
    }

    /// The zones the character can pick in `region`: its visited zones that
    /// have a name and are not omitted, in table order.
    pub fn listed_zones(&self, region: usize, visited: impl Fn(u16) -> bool) -> Vec<u16> {
        let Some(region) = self.regions.get(region) else {
            return Vec::new();
        };
        region
            .zones
            .iter()
            .copied()
            .filter(|zone| {
                visited(*zone) && self.labels.contains_key(zone) && !OMITTED_ZONES.contains(zone)
            })
            .collect()
    }

    /// The regions with at least one listed zone, as `(region, zones)`.
    pub fn listed_regions(&self, visited: impl Fn(u16) -> bool + Copy) -> Vec<(usize, usize)> {
        (0..self.regions.len())
            .filter_map(|region| {
                let count = self.listed_zones(region, visited).len();
                (count > 0).then_some((region, count))
            })
            .collect()
    }

    /// The region holding `zone`: the first in list order that lists it.
    pub fn region_of(&self, zone: u16) -> Option<usize> {
        self.regions
            .iter()
            .position(|region| region.zones.contains(&zone))
    }

    /// The zones a Current Region query sends: every zone of the region, not
    /// only the visited ones, in the reverse of the list's order, without the
    /// omitted ones.
    pub fn query_zones(&self, region: usize) -> Vec<u16> {
        self.regions
            .get(region)
            .map(|region| {
                region
                    .zones
                    .iter()
                    .rev()
                    .copied()
                    .filter(|zone| !OMITTED_ZONES.contains(zone))
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn image_base(dll: &[u8]) -> Option<u32> {
    const PE_POINTER: usize = 0x3C;
    const OPTIONAL_HEADER: usize = 24;
    const IMAGE_BASE: usize = 28;
    let pe = u32::from_le_bytes(dll.get(PE_POINTER..PE_POINTER + 4)?.try_into().ok()?) as usize;
    let at = pe.checked_add(OPTIONAL_HEADER + IMAGE_BASE)?;
    Some(u32::from_le_bytes(dll.get(at..at + 4)?.try_into().ok()?))
}

/// `section` is the raw `.data` bytes, loaded at address `first_byte`.
fn parse_data(section: &[u8], first_byte: u32) -> Option<SearchAreas> {
    let table = read_rows(section)?;
    let records = find_records(section, first_byte)?;
    let mut labels = BTreeMap::new();
    for zone in table.iter().flatten().copied() {
        if let Some(label) = read_label(section, first_byte, records, zone) {
            labels.insert(zone, label);
        }
    }
    let regions = REGION_LAYOUT
        .iter()
        .map(|(name, row)| {
            Some(SearchRegion {
                name,
                zones: table.get(*row)?.clone(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(SearchAreas { regions, labels })
}

/// The table's runs of zone ids, or `None` unless exactly one table opens
/// with [`TABLE_ANCHOR`] and holds [`REGION_COUNT`] runs.
fn read_rows(section: &[u8]) -> Option<Vec<Vec<u16>>> {
    let anchor: Vec<u8> = TABLE_ANCHOR.iter().flat_map(|v| v.to_le_bytes()).collect();
    let mut found = section
        .windows(anchor.len())
        .enumerate()
        .filter(|(at, window)| at % 2 == 0 && *window == anchor.as_slice())
        .map(|(at, _)| at);
    let start = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let mut rows = Vec::new();
    let mut run = Vec::new();
    for pair in section[start..].as_chunks::<2>().0 {
        let value = u16::from_le_bytes(*pair);
        if value == 0 {
            if !run.is_empty() {
                rows.push(std::mem::take(&mut run));
                if rows.len() == REGION_COUNT {
                    return Some(rows);
                }
            }
        } else if value < 1024 {
            run.push(value);
        } else {
            return None;
        }
    }
    None
}

fn offset_of(section: &[u8], first_byte: u32, address: u32) -> Option<usize> {
    let offset = address.checked_sub(first_byte)? as usize;
    (offset < section.len()).then_some(offset)
}

fn read_string(section: &[u8], first_byte: u32, address: u32) -> Option<String> {
    let start = offset_of(section, first_byte, address)?;
    let tail = section.get(start..)?;
    let end = tail.iter().position(|b| *b == 0)?;
    let text = std::str::from_utf8(&tail[..end]).ok()?;
    (!text.is_empty() && text.is_ascii()).then(|| text.to_string())
}

/// The offset of the record for zone 0: the record whose names are the
/// anchor zone's, minus that zone's index.
fn find_records(section: &[u8], first_byte: u32) -> Option<usize> {
    let mut found = None;
    for at in (0..section.len().saturating_sub(RECORD_SIZE)).step_by(4) {
        let word =
            |i: usize| u32::from_le_bytes(section[at + 4 * i..at + 4 * i + 4].try_into().unwrap());
        if word(1) != 0
            || read_string(section, first_byte, word(0)).as_deref() != Some(ANCHOR_NAME)
            || read_string(section, first_byte, word(2)).as_deref() != Some(ANCHOR_SHORT)
        {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(at.checked_sub(usize::from(ANCHOR_ZONE) * RECORD_SIZE)?);
    }
    found
}

fn read_label(section: &[u8], first_byte: u32, records: usize, zone: u16) -> Option<ZoneLabel> {
    let at = records.checked_add(usize::from(zone) * RECORD_SIZE)?;
    let record = section.get(at..at + RECORD_SIZE)?;
    let word = |i: usize| u32::from_le_bytes(record[4 * i..4 * i + 4].try_into().unwrap());
    Some(ZoneLabel {
        name: read_string(section, first_byte, word(0))?,
        short: read_string(section, first_byte, word(2))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: u32 = 0x1036_0000;

    /// A `.data` image with the region table, a name record table and the
    /// strings: `rows` runs of zones, labels for the zones in `named`.
    fn image(rows: &[&[u16]], named: &[(u16, &str, &str)]) -> Vec<u8> {
        let mut data = vec![0u8; 0x100];
        for v in rows.iter().flat_map(|row| row.iter().chain(&[0, 0])) {
            data.extend_from_slice(&v.to_le_bytes());
        }
        let mut strings = Vec::new();
        let pointer = |text: &str, data_len: usize, strings: &mut Vec<u8>| {
            let at = data_len + strings.len();
            strings.extend_from_slice(text.as_bytes());
            strings.push(0);
            while !strings.len().is_multiple_of(4) {
                strings.push(0);
            }
            BASE + at as u32
        };
        let records_at = (data.len() + 3) & !3;
        data.resize(records_at, 0);
        let record_bytes = (usize::from(ANCHOR_ZONE) + 40) * RECORD_SIZE;
        let strings_at = records_at + record_bytes;
        let mut records = vec![0u8; record_bytes];
        for (zone, name, short) in named {
            let long = pointer(name, strings_at, &mut strings);
            let short = pointer(short, strings_at, &mut strings);
            let at = usize::from(*zone) * RECORD_SIZE;
            records[at..at + 4].copy_from_slice(&long.to_le_bytes());
            records[at + 8..at + 12].copy_from_slice(&short.to_le_bytes());
        }
        data.extend_from_slice(&records);
        data.extend_from_slice(&strings);
        data
    }

    fn rows() -> Vec<Vec<u16>> {
        let mut rows: Vec<Vec<u16>> = vec![vec![230, 231, 232, 233], vec![234, 235, 236, 237]];
        for i in 2..REGION_COUNT {
            rows.push(vec![240 + i as u16, 300 + i as u16]);
        }
        rows
    }

    fn areas() -> SearchAreas {
        let rows = rows();
        let refs: Vec<&[u16]> = rows.iter().map(Vec::as_slice).collect();
        let data = image(
            &refs,
            &[
                (230, ANCHOR_NAME, ANCHOR_SHORT),
                (231, "Northern San d'Oria", "NSandOria"),
                (232, "Port San d'Oria", "PSandOria"),
                (156, "Throne Room [S]", "ThroneRm_S"),
            ],
        );
        parse_data(&data, BASE).expect("tables")
    }

    #[test]
    fn regions_follow_the_reference_layout_over_the_table_rows() {
        let areas = areas();
        assert_eq!(areas.regions().len(), REGION_COUNT);
        assert_eq!(areas.regions()[0].name, "San d'Oria");
        assert_eq!(areas.regions()[0].zones, [230, 231, 232, 233]);
        // West Aht Urhgan and The Adoulin Islands draw before Ronfaure but
        // read table rows 28 and 44.
        assert_eq!(areas.regions()[4].name, "West Aht Urhgan");
        assert_eq!(areas.regions()[4].zones, [268, 328]);
        assert_eq!(areas.regions()[6].name, "Ronfaure");
        assert_eq!(areas.regions()[6].zones, [244, 304]);
    }

    #[test]
    fn a_region_lists_its_visited_named_zones_in_table_order() {
        let areas = areas();
        let visited = |zone: u16| matches!(zone, 230 | 232 | 233);
        assert_eq!(
            areas.listed_zones(0, visited),
            [230, 232],
            "233 has no name"
        );
        assert_eq!(areas.listed_regions(visited), [(0, 2)]);
        assert_eq!(areas.label(231).unwrap().short, "NSandOria");
        assert!(areas.label(233).is_none());
    }

    #[test]
    fn an_omitted_zone_is_never_listed() {
        let mut rows = rows();
        rows[2] = vec![155, 156];
        let refs: Vec<&[u16]> = rows.iter().map(Vec::as_slice).collect();
        let data = image(
            &refs,
            &[
                (230, ANCHOR_NAME, ANCHOR_SHORT),
                (155, "Castle Zvahl Keep [S]", "ZvKeep_S"),
                (156, "Throne Room [S]", "ThroneRm_S"),
            ],
        );
        let areas = parse_data(&data, BASE).unwrap();
        assert_eq!(areas.listed_zones(2, |_| true), [155]);
    }

    #[test]
    fn current_region_never_sends_an_omitted_zone() {
        let mut rows = rows();
        rows[2] = vec![155, 156, 277, 282];
        let refs: Vec<&[u16]> = rows.iter().map(Vec::as_slice).collect();
        let data = image(&refs, &[(230, ANCHOR_NAME, ANCHOR_SHORT)]);
        let areas = parse_data(&data, BASE).unwrap();
        let region = areas
            .region_of(156)
            .expect("an omitted zone keeps its region");
        assert_eq!(areas.query_zones(region), [155]);
    }

    #[test]
    fn current_region_sends_every_zone_reversed() {
        let areas = areas();
        let region = areas.region_of(232).unwrap();
        assert_eq!(region, 0);
        assert_eq!(areas.query_zones(region), [233, 232, 231, 230]);
        assert_eq!(areas.region_of(999), None);
    }

    #[test]
    fn a_missing_or_repeated_table_is_refused() {
        assert!(parse_data(&[0; 64], BASE).is_none());
        let rows = rows();
        let refs: Vec<&[u16]> = rows.iter().map(Vec::as_slice).collect();
        let once = image(&refs, &[(230, ANCHOR_NAME, ANCHOR_SHORT)]);
        let twice = [once.as_slice(), once.as_slice()].concat();
        assert!(parse_data(&twice, BASE).is_none());
    }

    /// The installed table matches the reference list: the order, counts and
    /// zone lists read from the Search area list with every zone visited, and
    /// the Gustaberg and Fauregandi Current Region queries.
    #[test]
    fn installed_tables_match_the_reference_list() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Some(areas) = SearchAreas::read(root.root()) else {
            eprintln!("SKIP: FFXiMain.dll holds no search region table");
            return;
        };
        let counts: Vec<usize> = (0..REGION_COUNT)
            .map(|region| areas.listed_zones(region, |_| true).len())
            .collect();
        assert_eq!(
            counts,
            [
                4, 4, 5, 4, 4, 7, 7, 6, 7, 6, 5, 6, 7, 6, 4, 4, 5, 5, 4, 4, 4, 4, 3, 14, 2, 1, 6,
                4, 3, 2, 3, 2, 4, 6, 2, 5, 4, 5, 4, 4, 1, 3, 9, 3, 4, 15, 5, 2, 2
            ]
        );
        let gustaberg = areas.region_of(107).unwrap();
        assert_eq!(areas.regions()[gustaberg].name, "Gustaberg");
        assert_eq!(areas.query_zones(gustaberg), [173, 191, 143, 172, 107, 106]);
        let fauregandi = areas.region_of(111).unwrap();
        assert_eq!(areas.query_zones(fauregandi), [9, 204, 166, 111]);
        for omitted in OMITTED_ZONES {
            let region = areas.region_of(omitted).unwrap();
            assert!(!areas.query_zones(region).contains(&omitted), "{omitted}");
        }
        let sandoria = &areas.regions()[0].zones;
        let names: Vec<_> = sandoria
            .iter()
            .map(|zone| areas.label(*zone).unwrap().name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "Southern San d'Oria",
                "Northern San d'Oria",
                "Port San d'Oria",
                "Chateau d'Oraguille"
            ]
        );
        assert_eq!(areas.label(256).unwrap().short, "WestAdoulin");
    }
}
