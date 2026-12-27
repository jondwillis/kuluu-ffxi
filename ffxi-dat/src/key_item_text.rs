use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::archive::DatRoot;
pub(crate) use crate::le_read::{read_u16_le, read_u32_le};

// kuluu-next-zdd.3 data specification: the English key-item text is a fixed-entry
// `d_msg` table. The older `sc_item_` menu section (crate::key_item) stops at id
// 2047, so newer key items such as the job gestures carry their description only
// here.

/// VTABLE/FTABLE file id of the English key-item `d_msg` table.
pub const KEY_ITEM_DMSG_FILE_ID: u32 = 55695;

pub(crate) const KEY_ITEM_DMSG_ERA_ROM_PATH: &str = "ROM/175/35.DAT";

pub(crate) const MAGIC: &[u8; 8] = b"d_msg\0\0\0";

pub(crate) const ENCRYPTED_FLAG_OFFSET: usize = 0x0A;
pub(crate) const HEADER_SIZE_OFFSET: usize = 0x18;
pub(crate) const INDEX_SIZE_OFFSET: usize = 0x1C;
pub(crate) const ENTRY_SIZE_OFFSET: usize = 0x20;
pub(crate) const ENTRY_COUNT_OFFSET: usize = 0x28;

/// Encrypted tables store every body byte inverted.
pub(crate) const TEXT_XOR: u8 = 0xFF;

/// The header size the synthetic `d_msg` fixtures of this crate's tests write.
#[cfg(test)]
pub(crate) const FIXTURE_HEADER_LEN: usize = 0x40;

const FIELD_TYPE_STRING: u32 = 0;
const FIELD_TYPE_INTEGER: u32 = 1;

/// A string field opens with a 28-byte prefix before its NUL-terminated text.
const STRING_PREFIX_LEN: usize = 28;

const FIELD_ID: usize = 0;
const FIELD_CATEGORY: usize = 1;
const FIELD_NAME: usize = 4;
const FIELD_PLURAL: usize = 5;
const FIELD_DESCRIPTION: usize = 6;

/// Rows with id 0 are column headers and list separators, not key items.
const HEADER_ROW_ID: u32 = 0;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyItemTextError {
    #[error("not a d_msg table")]
    NotDmsg,

    #[error("variable-size d_msg tables are not supported (index size {0})")]
    IndexedTable(u32),

    #[error("{count} entries of {entry_size} bytes do not fit in {len} bytes")]
    EntriesOutOfRange {
        count: u32,
        entry_size: u32,
        len: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyItemText {
    /// The table's second column. [`KeyItemText::article`] reads it as the
    /// article code of [`Self::name`].
    pub category: u32,
    /// Index into [`KeyItemTextTable::sections`]: the menu category whose
    /// header row follows this row. `None` after the last header.
    pub section: Option<u8>,
    /// The in-text name, as the game writes it mid-sentence ("job gesture: warrior").
    pub name: String,
    /// The in-text plural ("moglophones II"), as the table's column after the name.
    /// Empty when the row carries none.
    pub plural: String,
    /// Lines split at the table's explicit newlines; a leading empty line is kept.
    pub description: Vec<String>,
}

/// Article codes of the key-item table's second column, from the names they
/// accompany in game 30261102_0: 1 heads titles and proper names ("Annals of
/// Truth"), 2 consonant names ("chocobo license"), 3 vowel names ("airship
/// pass") and 4 mass nouns ("cold medicine").
const ARTICLES: [(u32, &str); 4] = [(1, "the"), (2, "a"), (3, "an"), (4, "some")];

impl KeyItemText {
    /// The article the game writes in front of the in-text name, or `None`
    /// for a code outside the table above.
    pub fn article(&self) -> Option<&'static str> {
        ARTICLES
            .iter()
            .find(|(code, _)| *code == self.category)
            .map(|(_, word)| *word)
    }
}

enum Field {
    Integer(u32),
    Text(String),
}

fn read_field(entry: &[u8], index: usize) -> Option<Field> {
    let count = read_u32_le(entry, 0)? as usize;
    if index >= count {
        return None;
    }
    let at = size_of::<u32>() + index * 2 * size_of::<u32>();
    let offset = read_u32_le(entry, at)? as usize;
    match read_u32_le(entry, at + size_of::<u32>())? {
        FIELD_TYPE_INTEGER => read_u32_le(entry, offset).map(Field::Integer),
        FIELD_TYPE_STRING => {
            let text = entry.get(offset + STRING_PREFIX_LEN..)?;
            let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
            Some(Field::Text(ffxi_proto::text::decode(&text[..end])))
        }
        _ => None,
    }
}

pub(crate) fn integer(entry: &[u8], index: usize) -> Option<u32> {
    match read_field(entry, index)? {
        Field::Integer(v) => Some(v),
        Field::Text(_) => None,
    }
}

pub(crate) fn text(entry: &[u8], index: usize) -> Option<String> {
    match read_field(entry, index)? {
        Field::Text(s) => Some(s),
        Field::Integer(_) => None,
    }
}

/// Section header rows carry id 0 and a `-` name prefix ("-Permanent Key
/// Items"); each header closes the rows since the previous header.
const SECTION_PREFIX: char = '-';

pub fn parse_key_item_text(dat_bytes: &[u8]) -> Result<KeyItemTextTable, KeyItemTextError> {
    if dat_bytes.get(..MAGIC.len()) != Some(MAGIC.as_slice()) {
        return Err(KeyItemTextError::NotDmsg);
    }
    let encrypted = read_u16_le(dat_bytes, ENCRYPTED_FLAG_OFFSET).unwrap_or(0) != 0;
    let header_size =
        read_u32_le(dat_bytes, HEADER_SIZE_OFFSET).ok_or(KeyItemTextError::NotDmsg)?;
    let index_size = read_u32_le(dat_bytes, INDEX_SIZE_OFFSET).ok_or(KeyItemTextError::NotDmsg)?;
    if index_size != 0 {
        return Err(KeyItemTextError::IndexedTable(index_size));
    }
    let entry_size = read_u32_le(dat_bytes, ENTRY_SIZE_OFFSET).ok_or(KeyItemTextError::NotDmsg)?;
    let count = read_u32_le(dat_bytes, ENTRY_COUNT_OFFSET).ok_or(KeyItemTextError::NotDmsg)?;

    let body = dat_bytes
        .get(header_size as usize..)
        .ok_or(KeyItemTextError::NotDmsg)?;
    let fits = (count as usize)
        .checked_mul(entry_size as usize)
        .is_some_and(|len| entry_size > 0 && len <= body.len());
    if !fits {
        return Err(KeyItemTextError::EntriesOutOfRange {
            count,
            entry_size,
            len: body.len(),
        });
    }
    let body: Vec<u8> = if encrypted {
        body.iter().map(|&b| b ^ TEXT_XOR).collect()
    } else {
        body.to_vec()
    };

    let mut table: BTreeMap<u16, KeyItemText> = BTreeMap::new();
    let mut sections: Vec<String> = Vec::new();
    let mut open_section: Vec<u16> = Vec::new();
    let mut row_of: HashMap<u16, usize> = HashMap::new();
    for entry in body.chunks_exact(entry_size as usize).take(count as usize) {
        let Some(id) = integer(entry, FIELD_ID) else {
            continue;
        };
        if id == HEADER_ROW_ID {
            let header = text(entry, FIELD_NAME).unwrap_or_default();
            if let Some(name) = header.strip_prefix(SECTION_PREFIX) {
                let index = u8::try_from(sections.len()).ok();
                for id in open_section.drain(..) {
                    if let Some(row) = table.get_mut(&id) {
                        row.section = index;
                    }
                }
                sections.push(name.to_string());
            }
            continue;
        }
        if id > u32::from(u16::MAX) {
            continue;
        }
        let (Some(category), Some(name), Some(description)) = (
            integer(entry, FIELD_CATEGORY),
            text(entry, FIELD_NAME),
            text(entry, FIELD_DESCRIPTION),
        ) else {
            continue;
        };
        table.insert(
            id as u16,
            KeyItemText {
                category,
                section: None,
                name,
                plural: text(entry, FIELD_PLURAL).unwrap_or_default(),
                description: description.split('\n').map(str::to_string).collect(),
            },
        );
        open_section.push(id as u16);
        let row = row_of.len();
        row_of.entry(id as u16).or_insert(row);
    }
    Ok(KeyItemTextTable {
        entries: table,
        sections,
        row_of,
    })
}

/// The installed client's key-item names and descriptions, keyed by the id
/// `vendor/server/data/enums/key_item.yaml` uses. Empty when the DAT is
/// missing or malformed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct KeyItemTextTable {
    entries: BTreeMap<u16, KeyItemText>,
    sections: Vec<String>,
    /// Each id's place in the table's row order, which the client lists a
    /// category in.
    row_of: HashMap<u16, usize>,
}

impl KeyItemTextTable {
    pub fn from_entries(entries: BTreeMap<u16, KeyItemText>) -> Self {
        Self::from_parts(entries, Vec::new())
    }

    pub fn from_parts(entries: BTreeMap<u16, KeyItemText>, sections: Vec<String>) -> Self {
        Self {
            entries,
            sections,
            row_of: HashMap::new(),
        }
    }

    /// The row position of `key_item_id`; ids the table lacks, or a table
    /// built without row order, sort after by id.
    pub fn row_rank(&self, key_item_id: u16) -> (usize, u16) {
        let row = self.row_of.get(&key_item_id).copied();
        (row.unwrap_or(usize::MAX), key_item_id)
    }

    /// Menu category names in table order, without the `-` header prefix.
    pub fn sections(&self) -> &[String] {
        &self.sections
    }

    pub fn open_from_root(root: &DatRoot) -> KeyItemTextTable {
        let path = match root.resolve(KEY_ITEM_DMSG_FILE_ID) {
            Ok(loc) => loc.path_under(root),
            Err(e) => {
                let fallback = root.root().join(KEY_ITEM_DMSG_ERA_ROM_PATH);
                eprintln!(
                    "key item text: file id {KEY_ITEM_DMSG_FILE_ID} unresolved under {} ({e}); using {}",
                    root.root().display(),
                    fallback.display()
                );
                fallback
            }
        };
        Self::open_path(&path)
    }

    pub(crate) fn open_path(path: &Path) -> KeyItemTextTable {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("key item text: {} unreadable ({e})", path.display());
                return KeyItemTextTable::default();
            }
        };
        match parse_key_item_text(&bytes) {
            Ok(table) => table,
            Err(e) => {
                eprintln!("key item text: {} rejected ({e})", path.display());
                KeyItemTextTable::default()
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, key_item_id: u16) -> Option<&KeyItemText> {
        self.entries.get(&key_item_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELDS: usize = 7;

    fn synth_entry(entry_size: usize, id: u32, category: u32, name: &str, desc: &str) -> Vec<u8> {
        let mut e = vec![0u8; entry_size];
        e[..4].copy_from_slice(&(FIELDS as u32).to_le_bytes());
        let mut data = 4 + FIELDS * 8;
        let strings = ["", "", name, &format!("{name}s"), desc];
        for k in 0..FIELDS {
            let (typ, len) = if k < 2 {
                (FIELD_TYPE_INTEGER, 4)
            } else {
                (
                    FIELD_TYPE_STRING,
                    STRING_PREFIX_LEN + strings[k - 2].len() + 1,
                )
            };
            e[4 + k * 8..8 + k * 8].copy_from_slice(&(data as u32).to_le_bytes());
            e[8 + k * 8..12 + k * 8].copy_from_slice(&typ.to_le_bytes());
            if k == 0 {
                e[data..data + 4].copy_from_slice(&id.to_le_bytes());
            } else if k == 1 {
                e[data..data + 4].copy_from_slice(&category.to_le_bytes());
            } else {
                e[data..data + 4].copy_from_slice(&1u32.to_le_bytes());
                let s = strings[k - 2].as_bytes();
                e[data + STRING_PREFIX_LEN..data + STRING_PREFIX_LEN + s.len()].copy_from_slice(s);
            }
            data += len.div_ceil(4) * 4;
        }
        e
    }

    fn synth_table(encrypted: bool, rows: &[(u32, u32, &str, &str)]) -> Vec<u8> {
        let entry_size = 512;
        let mut body = Vec::new();
        for &(id, cat, name, desc) in rows {
            body.extend(synth_entry(entry_size, id, cat, name, desc));
        }
        if encrypted {
            body.iter_mut().for_each(|b| *b ^= TEXT_XOR);
        }
        let mut h = vec![0u8; FIXTURE_HEADER_LEN];
        h[..8].copy_from_slice(MAGIC);
        h[0x08..0x0A].copy_from_slice(&1u16.to_le_bytes());
        h[ENCRYPTED_FLAG_OFFSET..ENCRYPTED_FLAG_OFFSET + 2]
            .copy_from_slice(&u16::from(encrypted).to_le_bytes());
        h[0x14..0x18].copy_from_slice(&((FIXTURE_HEADER_LEN + body.len()) as u32).to_le_bytes());
        h[HEADER_SIZE_OFFSET..HEADER_SIZE_OFFSET + 4]
            .copy_from_slice(&(FIXTURE_HEADER_LEN as u32).to_le_bytes());
        h[ENTRY_SIZE_OFFSET..ENTRY_SIZE_OFFSET + 4]
            .copy_from_slice(&(entry_size as u32).to_le_bytes());
        h[0x24..0x28].copy_from_slice(&(body.len() as u32).to_le_bytes());
        h[ENTRY_COUNT_OFFSET..ENTRY_COUNT_OFFSET + 4]
            .copy_from_slice(&(rows.len() as u32).to_le_bytes());
        h.extend(body);
        h
    }

    #[test]
    fn encrypted_rows_decode_with_split_description() {
        let bytes = synth_table(
            true,
            &[
                (0, 3, "in-text name", "English Description"),
                (
                    1738,
                    2,
                    "job gesture: warrior",
                    "Strike a pose befitting a mighty\nwarrior.",
                ),
            ],
        );
        let table = parse_key_item_text(&bytes).unwrap();
        assert_eq!(table.len(), 1, "the id-0 header row is skipped");
        let row = table.get(1738).unwrap();
        assert_eq!(row.category, 2);
        assert_eq!(row.article(), Some("a"));
        assert_eq!(row.name, "job gesture: warrior");
        assert_eq!(
            row.description,
            ["Strike a pose befitting a mighty", "warrior."]
        );
    }

    #[test]
    fn a_name_that_opens_with_the_music_note_decodes_as_shift_jis() {
        let mut bytes = synth_table(false, &[(3072, 2, "??Chocobo companion", "")]);
        while let Some(at) = bytes.windows(2).position(|w| w == b"??") {
            bytes[at..at + 2].copy_from_slice(&[0x81, 0xF4]);
        }
        let table = parse_key_item_text(&bytes).unwrap();
        assert_eq!(table.get(3072).unwrap().name, "\u{266A}Chocobo companion");
    }

    #[test]
    fn leading_empty_line_is_kept() {
        let bytes = synth_table(false, &[(1, 1, "Zeruhn report", "\n\"The Galka,")]);
        let table = parse_key_item_text(&bytes).unwrap();
        assert_eq!(table.get(1).unwrap().description, ["", "\"The Galka,"]);
    }

    #[test]
    fn article_codes_map_to_words() {
        let row = |category| KeyItemText {
            category,
            section: None,
            name: String::new(),
            plural: String::new(),
            description: Vec::new(),
        };
        assert_eq!(row(1).article(), Some("the"));
        assert_eq!(row(3).article(), Some("an"));
        assert_eq!(row(4).article(), Some("some"));
        assert_eq!(row(0).article(), None);
    }

    #[test]
    fn each_section_header_closes_the_rows_before_it() {
        let bytes = synth_table(
            true,
            &[
                (0, 3, "in-text name", "English Description"),
                (1, 1, "Zeruhn report", "a"),
                (0, 2, "-Temporary Key Items", ""),
                (8, 3, "airship pass", "b"),
                (1738, 2, "job gesture: warrior", "c"),
                (0, 2, "-Permanent Key Items", ""),
                (9, 2, "trailing row", "d"),
            ],
        );
        let table = parse_key_item_text(&bytes).unwrap();
        assert_eq!(
            table.sections(),
            ["Temporary Key Items", "Permanent Key Items"]
        );
        let section = |id| table.get(id).unwrap().section;
        assert_eq!(section(1), Some(0));
        assert_eq!(section(8), Some(1));
        assert_eq!(section(1738), Some(1));
        assert_eq!(section(9), None, "no header follows the last row");
        assert!(table.row_rank(1738) < table.row_rank(9));
        assert!(table.row_rank(8) < table.row_rank(1738));
        assert!(table.row_rank(1) < table.row_rank(8));
    }

    #[test]
    fn rejects_other_files_and_truncated_tables() {
        assert_eq!(
            parse_key_item_text(b"menu    "),
            Err(KeyItemTextError::NotDmsg)
        );
        let mut bytes = synth_table(true, &[(5, 1, "x", "y")]);
        bytes.truncate(FIXTURE_HEADER_LEN + 10);
        assert!(matches!(
            parse_key_item_text(&bytes),
            Err(KeyItemTextError::EntriesOutOfRange { .. })
        ));
    }

    #[test]
    fn retail_table_carries_job_gesture_descriptions() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let table = KeyItemTextTable::open_from_root(&root);
        assert!(
            !table.is_empty(),
            "a usable install must yield key-item text"
        );
        let Some(row) = table.get(1738) else {
            eprintln!("SKIP: install has no key item 1738");
            return;
        };
        assert_eq!(row.name, "job gesture: warrior");
        assert_eq!(
            row.description.first().map(String::as_str),
            Some("Strike a pose befitting a mighty")
        );
        let sections = table.sections();
        assert_eq!(
            sections.first().map(String::as_str),
            Some("Temporary Key Items")
        );
        let permanent = sections.iter().position(|s| s == "Permanent Key Items");
        assert_eq!(row.section.map(usize::from), permanent);
    }
}
