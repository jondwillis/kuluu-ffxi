//! The Change Map "Search by Area" groups: the rows the Map window lists as
//! regions, each with the zones it opens.
//!
//! Layout, as observed in `FFXiMain.dll` of both pinned installs
//! (docs/change-map-region-observations.json): a run of 50 `u32` pointers to
//! zero-terminated `u16` zone lists, followed by 50 bytes of region name ids,
//! one per row. A region name id indexes the `d_msg` table
//! [`REGION_NAMES_FILE_ID`]. The run is found from the first list, which starts
//! with the four San d'Oria zones, so no table address is stored here.

use crate::key_item_text::text;
use crate::menu_text::parse_dmsg_entries;

/// DAT file id of the region name table (`ROM/165/78.DAT`). The XISTRING table
/// in `ROM/97/48.DAT` holds only the first 34 names.
pub const REGION_NAMES_FILE_ID: u32 = 55654;

/// Rows in the observed table.
const ROW_COUNT: usize = 50;
/// The first row's zone list, with the empty entries that follow it.
const FIRST_LIST: [u16; 10] = [230, 231, 232, 233, 0, 0, 234, 235, 236, 237];
/// How far before its pointer run the first list lies at most.
const POINTER_SEARCH_SPAN: usize = 0x1000;
const PE_E_LFANEW: usize = 0x3C;
/// Offsets inside the COFF header, which follows the `PE` signature.
const PE_SECTION_COUNT: usize = 6;
const PE_OPTIONAL_SIZE: usize = 20;
const PE_OPTIONAL_HEADER: usize = 24;
const PE_IMAGE_BASE: usize = 28;
const SECTION_HEADER_SIZE: usize = 40;

/// One Change Map region row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapRegionRow {
    /// Index into the region name tables.
    pub name_id: u8,
    /// Zone ids in table order. Empty when the row's list is not stored in the
    /// file image.
    pub zones: Vec<u16>,
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// Maps a virtual address to a file offset through the PE section table.
/// `None` for an address outside the raw data, such as zero-filled tail.
fn file_offset(image: &[u8], address: u32) -> Option<usize> {
    let pe = u32_at(image, PE_E_LFANEW)? as usize;
    if image.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let count = usize::from(u16_at(image, pe + PE_SECTION_COUNT)?);
    let optional = usize::from(u16_at(image, pe + PE_OPTIONAL_SIZE)?);
    let base = u32_at(image, pe + PE_OPTIONAL_HEADER + PE_IMAGE_BASE)?;
    let rva = address.checked_sub(base)?;
    let table = pe + PE_OPTIONAL_HEADER + optional;
    (0..count).find_map(|i| {
        let header = table + i * SECTION_HEADER_SIZE;
        let virtual_size = u32_at(image, header + 8)?;
        let virtual_address = u32_at(image, header + 12)?;
        let raw_size = u32_at(image, header + 16)?;
        let raw_pointer = u32_at(image, header + 20)?;
        let within = rva.checked_sub(virtual_address)?;
        (within < virtual_size.min(raw_size)).then(|| (raw_pointer + within) as usize)
    })
}

fn zone_list(image: &[u8], address: u32) -> Vec<u16> {
    let Some(mut at) = file_offset(image, address) else {
        return Vec::new();
    };
    let mut zones = Vec::new();
    while let Some(zone) = u16_at(image, at).filter(|&zone| zone != 0) {
        zones.push(zone);
        at += 2;
    }
    zones
}

/// Reads the region rows from a `FFXiMain.dll` image. Empty when the table is
/// not found.
pub fn parse_change_map_regions(image: &[u8]) -> Vec<MapRegionRow> {
    let needle: Vec<u8> = FIRST_LIST.iter().flat_map(|z| z.to_le_bytes()).collect();
    let Some(first_list) = image
        .windows(needle.len())
        .position(|window| window == needle.as_slice())
    else {
        return Vec::new();
    };
    let search_end = image.len().min(first_list + POINTER_SEARCH_SPAN);
    let Some(first_address) = (0..search_end)
        .step_by(4)
        .filter_map(|o| u32_at(image, o))
        .find(|&a| file_offset(image, a) == Some(first_list))
    else {
        return Vec::new();
    };
    let Some(pointers) = (0..image.len())
        .step_by(4)
        .find(|&o| u32_at(image, o) == Some(first_address))
    else {
        return Vec::new();
    };
    let names = pointers + ROW_COUNT * 4;
    (0..ROW_COUNT)
        .map_while(|row| {
            Some(MapRegionRow {
                name_id: *image.get(names + row)?,
                zones: zone_list(image, u32_at(image, pointers + row * 4)?),
            })
        })
        .collect()
}

/// Region names indexed by name id, from the install's name table.
/// Empty when the table cannot be read.
pub fn read_region_names(root: &crate::archive::DatRoot) -> Vec<String> {
    let Ok(location) = root.resolve(REGION_NAMES_FILE_ID) else {
        return Vec::new();
    };
    std::fs::read(location.path_under(root))
        .map(|bytes| parse_region_names(&bytes))
        .unwrap_or_default()
}

fn parse_region_names(dat_bytes: &[u8]) -> Vec<String> {
    parse_dmsg_entries(dat_bytes)
        .map(|entries| {
            entries
                .iter()
                .map(|entry| text(entry, 0).unwrap_or_default())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: u32 = 0x1000_0000;
    const SECTION_VA: u32 = 0x1000;
    const SECTION_RAW: usize = 0x400;

    /// A one-section image: the lists, a filler word, the pointer run, then the
    /// name ids. Unused rows point at the first list.
    fn image(lists: &[&[u16]], ids: &[u8]) -> Vec<u8> {
        let pe = 0x80usize;
        let mut b = vec![0u8; SECTION_RAW];
        b[PE_E_LFANEW..PE_E_LFANEW + 4].copy_from_slice(&(pe as u32).to_le_bytes());
        b[pe..pe + 4].copy_from_slice(b"PE\0\0");
        b[pe + PE_SECTION_COUNT..pe + PE_SECTION_COUNT + 2].copy_from_slice(&1u16.to_le_bytes());
        b[pe + PE_OPTIONAL_SIZE..pe + PE_OPTIONAL_SIZE + 2].copy_from_slice(&0xE0u16.to_le_bytes());
        let base = pe + PE_OPTIONAL_HEADER + PE_IMAGE_BASE;
        b[base..base + 4].copy_from_slice(&BASE.to_le_bytes());
        let header = pe + PE_OPTIONAL_HEADER + 0xE0;
        for (at, v) in [
            (8, 0x2000u32),
            (12, SECTION_VA),
            (16, 0x2000),
            (20, SECTION_RAW as u32),
        ] {
            b[header + at..header + at + 4].copy_from_slice(&v.to_le_bytes());
        }
        let mut data = Vec::new();
        let mut addresses = Vec::new();
        for list in lists {
            addresses.push(BASE + SECTION_VA + data.len() as u32);
            data.extend(list.iter().flat_map(|z| z.to_le_bytes()));
        }
        addresses.resize(ROW_COUNT, BASE + SECTION_VA);
        // The pointer run is word aligned in the real image.
        data.resize(data.len().next_multiple_of(4) + 4, 0xAA);
        data.extend(addresses.iter().flat_map(|a| a.to_le_bytes()));
        let mut all_ids = ids.to_vec();
        all_ids.resize(ROW_COUNT, 0);
        data.extend(all_ids);
        b.extend(data);
        b
    }

    #[test]
    fn rows_pair_each_zone_list_with_its_name_id() {
        let first: &[u16] = &[230, 231, 232, 233, 0, 0];
        let second: &[u16] = &[234, 235, 236, 237, 0];
        let rows = parse_change_map_regions(&image(&[first, second], &[0, 1]));
        assert_eq!(rows.len(), ROW_COUNT);
        assert_eq!(rows[0].name_id, 0);
        assert_eq!(rows[0].zones, [230, 231, 232, 233]);
        assert_eq!(rows[1].name_id, 1);
        assert_eq!(rows[1].zones, [234, 235, 236, 237]);
    }

    #[test]
    fn an_image_without_the_table_gives_no_rows() {
        assert!(parse_change_map_regions(&[0u8; 0x200]).is_empty());
    }

    #[test]
    fn a_list_outside_the_file_image_is_empty() {
        let image = image(&[&[230, 231, 232, 233, 0, 0, 234, 235, 236, 237, 0]], &[0]);
        assert!(zone_list(&image, 0x2000_0000).is_empty());
    }

    #[test]
    fn a_file_that_is_not_d_msg_gives_no_names() {
        assert!(parse_region_names(&[0u8; 64]).is_empty());
    }

    #[test]
    fn install_table_lists_the_observed_regions() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Ok(dll) = std::fs::read(root.root().join("FFXiMain.dll")) else {
            return;
        };
        let rows = parse_change_map_regions(&dll);
        assert_eq!(rows.len(), ROW_COUNT);
        let names = read_region_names(&root);
        assert_eq!(names[usize::from(rows[0].name_id)], "San d'Oria");
        assert_eq!(rows[0].zones, [230, 231, 232, 233]);
        assert_eq!(names[usize::from(rows[6].name_id)], "Ronfaure");
        assert_eq!(rows[6].zones, [100, 101, 140, 141, 142, 190, 167]);
        assert_eq!(rows[8].zones, [104, 105, 195, 149, 150, 1, 2]);
        assert!(rows
            .iter()
            .all(|row| usize::from(row.name_id) < names.len()));
    }
}
