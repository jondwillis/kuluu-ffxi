//! The English chocobo race names, indexed by the grade in s2c 0x073.

use crate::archive::DatRoot;
use crate::key_item_text::text;
use crate::menu_text::parse_dmsg_entries;

/// VTABLE/FTABLE file id of the table (`ROM/187/69.DAT` on 30261102_0;
/// docs/chocobo-racing-0x069-research-20261201.md).
pub const RACE_NAME_FILE_ID: u32 = 55688;

/// The race names by grade, or `None` when the install lacks the table.
pub fn open_race_names(root: &DatRoot) -> Option<Vec<String>> {
    let path = root.resolve(RACE_NAME_FILE_ID).ok()?.path_under(root);
    let bytes = std::fs::read(path).ok()?;
    let entries = parse_dmsg_entries(&bytes).ok()?;
    Some(
        entries
            .iter()
            .map(|entry| text(entry, 0).unwrap_or_default())
            .collect(),
    )
}
