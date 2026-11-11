//! Zone short names ("NSandOria", "RuLudeGard"): the abbreviations the party
//! list shows beside an out-of-zone member (kuluu-next-5te). Stored in file id
//! 66 (ROM/97/54.DAT) as an XISTRING table.
//!
//! Layout, as read from the install: an `XISTRING` header of 0x40 bytes whose
//! u32 at 0x24 is the entry count and u32 at 0x2C the string-data size; then
//! 12-byte entries `{u32 flags, u32 offset, u32 length}`; the string data fills
//! the end of the file. Entry `i` names zone `i + 1`; offset 0 holds the
//! "unknown" placeholder for zone 0. The install's count says 256, but the
//! string data begins inside the 256th slot, so only whole entries before the
//! data are read.

const MAGIC: &[u8; 8] = b"XISTRING";
const HEADER_LEN: usize = 0x40;
const ENTRY_COUNT_OFFSET: usize = 0x24;
const STRING_SIZE_OFFSET: usize = 0x2C;
const ENTRY_LEN: usize = 12;

/// DAT file id of the zone short-name table.
pub const ZONE_SHORT_NAMES_FILE_ID: u32 = 66;

/// DAT file id of the full area-name table (ROM/97/53.DAT). It has the
/// short-name layout and indexing; an unnamed zone reads "none".
pub const ZONE_NAMES_FILE_ID: u32 = 65;

fn read_u32(b: &[u8], o: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize)
}

/// Full area names indexed by zone id, read from the install at `root`.
pub fn read_zone_names(root: &crate::archive::DatRoot) -> Option<Vec<String>> {
    let location = root.resolve(ZONE_NAMES_FILE_ID).ok()?;
    parse_zone_short_names(&std::fs::read(location.path_under(root)).ok()?)
}

/// Short names indexed by zone id. Index 0 is the table's "unknown" entry.
pub fn parse_zone_short_names(bytes: &[u8]) -> Option<Vec<String>> {
    if bytes.get(..MAGIC.len())? != MAGIC {
        return None;
    }
    let count = read_u32(bytes, ENTRY_COUNT_OFFSET)?;
    let data_len = read_u32(bytes, STRING_SIZE_OFFSET)?;
    let data_start = bytes.len().checked_sub(data_len)?;
    let data = bytes.get(data_start..)?;
    let count = count.min(data_start.checked_sub(HEADER_LEN)? / ENTRY_LEN);
    let string_at = |offset: usize, len: Option<usize>| -> Option<String> {
        let tail = data.get(offset..)?;
        let end = len.unwrap_or(tail.len()).min(tail.len());
        let raw = &tail[..end];
        let raw = &raw[..raw.iter().position(|&b| b == 0).unwrap_or(raw.len())];
        Some(raw.iter().map(|&b| b as char).collect())
    };
    let mut names = Vec::with_capacity(count + 1);
    names.push(string_at(0, None)?);
    for i in 0..count {
        let e = HEADER_LEN + i * ENTRY_LEN;
        let offset = read_u32(bytes, e + 4)?;
        let len = read_u32(bytes, e + 8)?;
        names.push(string_at(offset, Some(len))?);
    }
    Some(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A two-zone table in the install's layout.
    fn table() -> Vec<u8> {
        let data = b"unknown\0Alpha\0BetaZone\0".to_vec();
        let mut b = vec![0u8; HEADER_LEN];
        b[..8].copy_from_slice(MAGIC);
        b[ENTRY_COUNT_OFFSET..ENTRY_COUNT_OFFSET + 4].copy_from_slice(&2u32.to_le_bytes());
        b[STRING_SIZE_OFFSET..STRING_SIZE_OFFSET + 4]
            .copy_from_slice(&(data.len() as u32).to_le_bytes());
        for (offset, len) in [(8u32, 6u32), (14, 9)] {
            b.extend_from_slice(&0u32.to_le_bytes());
            b.extend_from_slice(&offset.to_le_bytes());
            b.extend_from_slice(&len.to_le_bytes());
        }
        b.extend_from_slice(&data);
        b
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
        t.truncate(HEADER_LEN + 4);
        assert!(parse_zone_short_names(&t).is_none());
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
    }
}
