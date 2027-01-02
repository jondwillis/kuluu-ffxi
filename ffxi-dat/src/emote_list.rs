//! The rows of the Emote List window: which list holds each row, and the slash
//! command it stands for. Their names and help lines are in
//! [`crate::menu_text::EMOTE_LIST_FILE_ID`].

use crate::DatRoot;

/// VTABLE/FTABLE file id of the row table (`ROM/327/122.DAT` on game
/// 30261102_0).
pub const EMOTE_ROWS_FILE_ID: u32 = 96;

const HEADER_LEN: usize = 4;
const RECORD_LEN: usize = 32;
const WORD_AT: usize = 8;
const ARGUMENT_AT: usize = 0x18;
/// The parent of a record that no list shows.
const NO_LIST: u16 = u16::MAX;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmoteListRow {
    pub id: u8,
    /// Entries of the text table.
    pub name: u16,
    pub help: u16,
    /// The row that opens the list this row is in, or 0 for the first list.
    pub parent: u8,
    /// The command word without its slash. Empty on a row that opens a list.
    pub word: String,
    pub argument: String,
}

/// The rows that a list shows, in file order. Record 0 is a blank placeholder that no list shows:
/// its id stands for the first list. A short file ends the rows.
pub fn parse_emote_rows(bytes: &[u8]) -> Vec<EmoteListRow> {
    let Some((count, records)) = bytes.split_at_checked(HEADER_LEN) else {
        return Vec::new();
    };
    let count = u32::from_le_bytes([count[0], count[1], count[2], count[3]]) as usize;
    records
        .as_chunks::<RECORD_LEN>()
        .0
        .iter()
        .take(count)
        .filter_map(|record| {
            let half = |at: usize| u16::from_le_bytes([record[at], record[at + 1]]);
            let text = |field: &[u8]| {
                let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
                String::from_utf8_lossy(&field[..end]).into_owned()
            };
            let parent = Some(half(6)).filter(|&parent| parent != NO_LIST)?;
            let id = u8::try_from(half(0)).ok().filter(|&id| id != 0)?;
            Some(EmoteListRow {
                id,
                name: half(2),
                help: half(4),
                parent: u8::try_from(parent).ok()?,
                word: text(&record[WORD_AT..ARGUMENT_AT]),
                argument: text(&record[ARGUMENT_AT..]),
            })
        })
        .collect()
}

/// The rows of the install under `root`. Empty when the file cannot be read.
pub fn open_emote_rows(root: &DatRoot) -> Vec<EmoteListRow> {
    root.resolve(EMOTE_ROWS_FILE_ID)
        .ok()
        .and_then(|location| std::fs::read(location.path_under(root)).ok())
        .map(|bytes| parse_emote_rows(&bytes))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: u16, parent: u16, word: &str, argument: &str) -> Vec<u8> {
        let mut out = Vec::new();
        for half in [id, id * 2, id * 2 + 1, parent] {
            out.extend(half.to_le_bytes());
        }
        out.resize(RECORD_LEN, 0);
        out[WORD_AT..][..word.len()].copy_from_slice(word.as_bytes());
        out[ARGUMENT_AT..][..argument.len()].copy_from_slice(argument.as_bytes());
        out
    }

    #[test]
    fn rows_name_their_list_and_command_and_skip_the_records_no_list_shows() {
        let mut bytes = 4u32.to_le_bytes().to_vec();
        bytes.extend(record(0, 0, "", ""));
        bytes.extend(record(5, NO_LIST, "", ""));
        bytes.extend(record(38, 0, "", ""));
        bytes.extend(record(99, 38, "sitchair", "1"));
        bytes.extend(record(1, 0, "past the count", ""));
        let rows = parse_emote_rows(&bytes);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].id, rows[0].parent), (38, 0));
        assert_eq!(rows[0].word, "");
        assert_eq!((rows[1].name, rows[1].help, rows[1].parent), (198, 199, 38));
        assert_eq!((&*rows[1].word, &*rows[1].argument), ("sitchair", "1"));
        assert!(parse_emote_rows(&bytes[..3]).is_empty());
    }
}
