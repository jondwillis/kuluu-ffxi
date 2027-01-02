//! Menu label and help text from the installed client's `d_msg` tables
//! (kuluu-next-zdd.9.2). Unlike the key-item table these use an index of
//! `(offset, length)` pairs, so entries vary in size. Each entry's first string
//! field is the text the menu draws.

use std::path::Path;

use crate::archive::DatRoot;
use crate::key_item_text::{
    integer, read_u16_le, read_u32_le, text, KeyItemTextError, ENCRYPTED_FLAG_OFFSET,
    ENTRY_COUNT_OFFSET, ENTRY_SIZE_OFFSET, HEADER_SIZE_OFFSET, INDEX_SIZE_OFFSET, MAGIC, TEXT_XOR,
};

/// VTABLE/FTABLE file id of the menu help table (`ROM/165/75.DAT` on the
/// retail-2026-09 install): the help-bar text for Status pages and lists.
pub const MENU_HELP_FILE_ID: u32 = 55651;

/// VTABLE/FTABLE file id of the menu row-name table (`ROM/165/76.DAT` on the
/// retail-2026-10 and retail-2026-11 installs). retail-2026-11 appends entry
/// 201, "Trust Ascension", the renamed last row of the Status list.
pub const MENU_ROW_LABEL_FILE_ID: u32 = 55652;

/// VTABLE/FTABLE file id of the job names (`ROM/165/86.DAT` on the
/// retail-2026-10 and retail-2026-11 installs), indexed by job id: entry 3
/// reads "White Mage" and entry 18 "Puppetmaster".
pub const JOB_NAME_FILE_ID: u32 = 55467;

/// VTABLE/FTABLE file id of the menu label table (`ROM/165/77.DAT` on the
/// retail-2026-09 install): Currencies row labels among others.
pub const MENU_LABEL_FILE_ID: u32 = 55653;

/// VTABLE/FTABLE file id of the Maze rune help lines (`ROM/219/86.DAT`,
/// game 30261102_0): entry `rune_index * 64 + voucher_index`, both counted from
/// the first item of their range.
pub const MAZE_RUNE_HELP_FILE_ID: u32 = 55691;

/// VTABLE/FTABLE file id of the table of command and action refusals
/// (`ROM/165/70.DAT` on the retail-2026-09 and retail-2026-10 installs),
/// such as "You cannot use that command while healing." Its census is
/// `docs/feature-census-system-messages.json`.
pub const ERROR_MESSAGE_FILE_ID: u32 = 55646;

/// VTABLE/FTABLE file id of the table of client notices, prompts and labels
/// (`ROM/165/72.DAT` on the retail-2026-09 and retail-2026-10 installs). It
/// holds the lines the option commands print, such as "Timestamp off"
/// (`docs/option-command-observations.json`).
pub const NOTICE_MESSAGE_FILE_ID: u32 = 55648;

/// Entry of [`NOTICE_MESSAGE_FILE_ID`] that reads "There are no Rooks nearby."
/// (the Ballista Scout answer without a Rook).
pub const NOTICE_NO_ROOKS_NEARBY: u16 = 223;

/// The two questions of throwing a linkshell away, in
/// [`NOTICE_MESSAGE_FILE_ID`].
pub const NOTICE_SHELL_UNRECYCLED: u16 = 343;
pub const NOTICE_SHELL_DISBANDED: u16 = 344;

/// `You cannot perform that action on the selected target.` in [`ERROR_MESSAGE_FILE_ID`]:
/// the line a refused `/follow` prints (retail-2026-11, observed in the reference).
pub const ERROR_FOLLOW_REFUSED: u16 = 165;

/// VTABLE/FTABLE file id of the compass words (`ROM/165/81.DAT` on game
/// 30261102_0). Entries 8 to 23 are the sixteen points, N first, clockwise.
pub const COMPASS_WORD_FILE_ID: u32 = 55659;

/// First compass point entry of [`COMPASS_WORD_FILE_ID`].
pub const COMPASS_FIRST_ENTRY: u16 = 8;

/// VTABLE/FTABLE file id of the title names (`ROM/180/78.DAT` on the
/// retail-2026-10 install), indexed by title number: entry 206 reads
/// "New Adventurer" (docs/social-status-observations.json).
pub const TITLE_NAME_FILE_ID: u32 = 55704;

/// VTABLE/FTABLE file id of the race names (`ROM/...` d_msg table), indexed
/// by race look minus one: entry 0 reads "Hume Male" and entry 7 "Galka".
pub const RACE_NAME_FILE_ID: u32 = 55469;

/// VTABLE/FTABLE file id of the mount names (`ROM/351/84.DAT` on the
/// retail-2026-10 install), indexed by mount number: entry 0 reads "Chocobo"
/// and entry 1 "Raptor", the numbers the reference sent for those names
/// (docs/action-shorthand-observations.json).
pub const MOUNT_NAME_FILE_ID: u32 = 55681;

/// VTABLE/FTABLE file id of the mount help lines (`ROM/351/85.DAT`), indexed by
/// mount number like [`MOUNT_NAME_FILE_ID`]: entry 0 reads
/// "Calls forth your personal chocobo." (docs/mount-provider-observations.json).
pub const MOUNT_HELP_FILE_ID: u32 = 55682;

/// VTABLE/FTABLE file id of the objective help lines (`ROM/333/16.DAT` on the
/// retail-2026-11 install) that s2c 0x075 names. Entries 1-18 are titles, such
/// as 1 "Objectives"; a description number N reads entry N + 19
/// (docs/objective-utility-0x075-observations-20261201.json).
pub const OBJECTIVE_HELP_FILE_ID: u32 = 55679;

/// The entry offset of an s2c 0x075 description number in
/// [`OBJECTIVE_HELP_FILE_ID`].
pub const OBJECTIVE_DESCRIPTION_BASE: u16 = 19;

/// VTABLE/FTABLE file id of the chocobo naming words (`ROM/202/48.DAT`),
/// indexed from zero: entry 0 reads "G", 12 "Ace", 830 "Firecracker". The
/// reference binds this id as a constant, not through the client language
/// (docs/chocobo-raising-research-20261202.md section 8.1).
pub const NAMING_WORD_FILE_ID: u32 = 55474;

/// VTABLE/FTABLE file id of the words of a Pankration monster's name
/// (`ROM/187/95.DAT` on game 30261102_0): rows 0 to 63 are first words ("Pit"),
/// rows 64 to 127 second words ("Monster").
pub const MONSTER_NAME_WORD_FILE_ID: u32 = 55473;
/// VTABLE/FTABLE file id of the monster family names (`ROM/188/38.DAT`):
/// singular and plural by family id, 1 is "crab".
pub const MONSTER_FAMILY_FILE_ID: u32 = 55690;
/// VTABLE/FTABLE file id of the feral skill names (`ROM/187/70.DAT`): 1 is
/// "Main Job: Warrior". An unused row holds ".".
pub const FERAL_SKILL_FILE_ID: u32 = 55689;

/// VTABLE/FTABLE file id of the Emote List table (`ROM/327/124.DAT` on game
/// 30261102_0): a slash name at each even entry and its help line after it.
pub const EMOTE_LIST_FILE_ID: u32 = 55676;

/// The first client whose entry indices were read.
pub const MENU_TEXT_CLIENT: &str = "retail-2026-09";

/// Builds with directly observed indices for these tables.
/// October uses the same current Currencies bindings, with its installed table census
/// recorded in `docs/feature-census-menu-data.json`. November keeps every October entry
/// of the tables above and appends 13 help entries after index 1098
/// (`docs/november-game-data-diff.json`). Other builds retain safe rejection.
pub const MENU_TEXT_CLIENTS: &[&str] = &[MENU_TEXT_CLIENT, "retail-2026-10", "retail-2026-11"];

/// The full-width colon that some help puts before quoted NPC names.
const FULL_WIDTH_COLON: char = '\u{FF1A}';

/// Entry text by index; an empty string where an entry has no string field.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MenuTextTable {
    entries: Vec<String>,
    numbers: Vec<Option<u32>>,
}

pub fn parse_menu_text(dat_bytes: &[u8]) -> Result<MenuTextTable, KeyItemTextError> {
    let raw = parse_dmsg_entries(dat_bytes)?;
    let entries = raw
        .iter()
        .map(|entry| {
            text(entry, 0)
                .unwrap_or_default()
                .replace(FULL_WIDTH_COLON, ":")
        })
        .collect();
    let numbers = raw
        .iter()
        .map(|entry| {
            let fields = read_u32_le(entry, 0).unwrap_or(0) as usize;
            (0..fields).find_map(|field| integer(entry, field))
        })
        .collect();
    Ok(MenuTextTable { entries, numbers })
}

/// The decoded bytes of each entry of an indexed or fixed-size `d_msg` table.
pub(crate) fn parse_dmsg_entries(dat_bytes: &[u8]) -> Result<Vec<Vec<u8>>, KeyItemTextError> {
    if dat_bytes.get(..MAGIC.len()) != Some(MAGIC.as_slice()) {
        return Err(KeyItemTextError::NotDmsg);
    }
    let encrypted = read_u16_le(dat_bytes, ENCRYPTED_FLAG_OFFSET).unwrap_or(0) != 0;
    let field = |off| read_u32_le(dat_bytes, off).ok_or(KeyItemTextError::NotDmsg);
    let header_size = field(HEADER_SIZE_OFFSET)? as usize;
    let index_size = field(INDEX_SIZE_OFFSET)? as usize;
    let entry_size = field(ENTRY_SIZE_OFFSET)? as usize;
    let count = field(ENTRY_COUNT_OFFSET)?;
    let body: Vec<u8> = dat_bytes
        .get(header_size..)
        .ok_or(KeyItemTextError::NotDmsg)?
        .iter()
        .map(|&b| if encrypted { b ^ TEXT_XOR } else { b })
        .collect();
    let out_of_range = || KeyItemTextError::EntriesOutOfRange {
        count,
        entry_size: entry_size as u32,
        len: body.len(),
    };
    let ranges: Vec<(usize, usize)> = if index_size == 0 {
        if entry_size == 0 {
            return Err(out_of_range());
        }
        (0..count as usize)
            .map(|i| (i * entry_size, entry_size))
            .collect()
    } else {
        (0..count as usize)
            .map(|i| {
                let offset = read_u32_le(&body, i * 8)? as usize;
                let len = read_u32_le(&body, i * 8 + 4)? as usize;
                Some((index_size + offset, len))
            })
            .collect::<Option<_>>()
            .ok_or_else(out_of_range)?
    };
    ranges
        .into_iter()
        .map(|(start, len)| {
            body.get(start..start + len)
                .map(<[u8]>::to_vec)
                .ok_or_else(out_of_range)
        })
        .collect()
}

impl MenuTextTable {
    /// The table with every entry's text passed through `map`.
    pub(crate) fn map_entries(mut self, map: impl Fn(&str) -> String) -> Self {
        for entry in &mut self.entries {
            *entry = map(entry);
        }
        self
    }

    pub fn from_entries(entries: Vec<String>) -> Self {
        Self {
            entries,
            numbers: Vec::new(),
        }
    }

    /// Empty for an unsupported build, unresolved file id, or rejected table.
    pub fn open_from_root(root: &DatRoot, file_id: u32) -> MenuTextTable {
        if !MENU_TEXT_CLIENTS.contains(&root.profile().name()) {
            eprintln!(
                "menu text: client {} has unobserved entry indices; expected a supported client",
                root.profile().name()
            );
            return MenuTextTable::default();
        }
        match root.resolve(file_id) {
            Ok(loc) => Self::open_path(&loc.path_under(root)),
            Err(e) => {
                eprintln!("menu text: file id {file_id} unresolved ({e})");
                MenuTextTable::default()
            }
        }
    }

    fn open_path(path: &Path) -> MenuTextTable {
        let parsed = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| parse_menu_text(&bytes).map_err(|e| e.to_string()));
        parsed.unwrap_or_else(|e| {
            eprintln!("menu text: {} rejected ({e})", path.display());
            MenuTextTable::default()
        })
    }

    pub fn get(&self, index: u16) -> Option<&str> {
        self.entries.get(usize::from(index)).map(String::as_str)
    }

    /// The first integer field of an entry. In the mount name table it is the
    /// row icon: 86 on Chocobo, 87 on Raptor (docs/mount-provider-observations.json).
    pub fn number(&self, index: u16) -> Option<u32> {
        self.numbers.get(usize::from(index)).copied().flatten()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::key_item_text::FIXTURE_HEADER_LEN;
    const STRING_PREFIX_LEN: usize = 28;

    /// One string field: count, (offset 12, type string), prefix, text.
    fn entry(text: &[u8]) -> Vec<u8> {
        let mut e = Vec::new();
        e.extend(1u32.to_le_bytes());
        e.extend(12u32.to_le_bytes());
        e.extend(0u32.to_le_bytes());
        e.extend([0u8; STRING_PREFIX_LEN]);
        e.extend(text);
        e.push(0);
        while e.len() % 4 != 0 {
            e.push(0);
        }
        e
    }

    fn indexed_table(texts: &[&[u8]]) -> Vec<u8> {
        let entries: Vec<Vec<u8>> = texts.iter().map(|t| entry(t)).collect();
        let index_size = texts.len() * 8;
        let mut index = Vec::new();
        let mut offset = 0u32;
        for e in &entries {
            index.extend(offset.to_le_bytes());
            index.extend((e.len() as u32).to_le_bytes());
            offset += e.len() as u32;
        }
        let mut body = index;
        for e in entries {
            body.extend(e);
        }
        let mut out = vec![0u8; FIXTURE_HEADER_LEN];
        out[..8].copy_from_slice(MAGIC);
        out[ENCRYPTED_FLAG_OFFSET..ENCRYPTED_FLAG_OFFSET + 2].copy_from_slice(&1u16.to_le_bytes());
        out[HEADER_SIZE_OFFSET..HEADER_SIZE_OFFSET + 4]
            .copy_from_slice(&(FIXTURE_HEADER_LEN as u32).to_le_bytes());
        out[INDEX_SIZE_OFFSET..INDEX_SIZE_OFFSET + 4]
            .copy_from_slice(&(index_size as u32).to_le_bytes());
        out[ENTRY_COUNT_OFFSET..ENTRY_COUNT_OFFSET + 4]
            .copy_from_slice(&(texts.len() as u32).to_le_bytes());
        out.extend(body.iter().map(|b| b ^ TEXT_XOR));
        out
    }

    #[test]
    fn indexed_table_reads_each_entry_text() {
        let table = parse_menu_text(&indexed_table(&[
            b"Currencies",
            b"Bayld",
            b"NPCs\x81F\"Zurim.\"",
        ]))
        .unwrap();
        assert_eq!(table.len(), 3);
        assert_eq!(table.get(0), Some("Currencies"));
        assert_eq!(table.get(1), Some("Bayld"));
        assert_eq!(table.get(2), Some("NPCs:\"Zurim.\""), "SJIS colon");
        assert_eq!(table.get(3), None);
    }

    #[test]
    fn profile_support_is_explicit_and_bounded() {
        assert!(MENU_TEXT_CLIENTS.contains(&"retail-2026-09"));
        assert!(MENU_TEXT_CLIENTS.contains(&"retail-2026-10"));
        assert!(MENU_TEXT_CLIENTS.contains(&"retail-2026-11"));
        assert!(!MENU_TEXT_CLIENTS.contains(&"horizonxi-2023"));
    }

    #[test]
    fn rejects_non_dmsg_and_truncated_tables() {
        assert_eq!(parse_menu_text(b"nope"), Err(KeyItemTextError::NotDmsg));
        let mut bytes = indexed_table(&[b"Bayld"]);
        bytes.truncate(bytes.len() - 8);
        assert!(parse_menu_text(&bytes).is_err());
    }

    /// The installed title table holds the names the reference printed for
    /// the title changer in zone 230: title 1 in the song and title 206 in
    /// the menu row (docs/npc-title-selection-observations-20261122.json).
    /// Self-skips without a supported install.
    #[test]
    fn installed_title_table_holds_the_observed_names() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if !MENU_TEXT_CLIENTS.contains(&root.profile().name()) {
            eprintln!("skipping: unsupported client {}", root.profile().name());
            return;
        }
        let titles = MenuTextTable::open_from_root(&root, TITLE_NAME_FILE_ID);
        assert_eq!(titles.get(1), Some("Fodderchief Flayer"));
        assert_eq!(titles.get(206), Some("New Adventurer"));
    }

    /// The installed mount name table gives each name and its icon number as
    /// recorded in docs/mount-provider-observations.json. Self-skips without an install.
    #[test]
    fn installed_mount_names_carry_their_icon_numbers() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if !MENU_TEXT_CLIENTS.contains(&root.profile().name()) {
            eprintln!("skipping: unsupported client {}", root.profile().name());
            return;
        }
        let mounts = MenuTextTable::open_from_root(&root, MOUNT_NAME_FILE_ID);
        for (index, name, icon) in [(0, "Chocobo", 86), (1, "Raptor", 87), (2, "Tiger", 87)] {
            assert_eq!(mounts.get(index), Some(name), "entry {index}");
            assert_eq!(mounts.number(index), Some(icon), "entry {index}");
        }
        assert_eq!(mounts.number(u16::MAX), None);
    }

    /// The installed objective help table holds the title and description
    /// lines the reference drew for s2c 0x075. Self-skips without an install.
    #[test]
    fn installed_objective_help_holds_the_observed_lines() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if !MENU_TEXT_CLIENTS.contains(&root.profile().name()) {
            eprintln!("skipping: unsupported client {}", root.profile().name());
            return;
        }
        let help = MenuTextTable::open_from_root(&root, OBJECTIVE_HELP_FILE_ID);
        assert_eq!(help.get(1), Some("Objectives"));
        assert_eq!(help.get(12), Some("\u{2605}Phase 1\u{2605}"));
        assert_eq!(
            help.get(1 + OBJECTIVE_DESCRIPTION_BASE),
            Some("Perform the requisite number of skillchains!")
        );
        assert_eq!(
            help.get(17 + OBJECTIVE_DESCRIPTION_BASE),
            Some("Vanquish the behemoth!")
        );
    }

    #[test]
    fn text_only_entries_have_no_number() {
        let table = parse_menu_text(&indexed_table(&[b"Bayld"])).unwrap();
        assert_eq!(table.number(0), None);
        assert_eq!(
            MenuTextTable::from_entries(vec!["a".into()]).number(0),
            None
        );
    }

    /// The installed naming word table holds the 831 words the research
    /// recorded, grouped by letter count. Self-skips without an install.
    #[test]
    fn installed_naming_words_match_the_recorded_checks() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if !MENU_TEXT_CLIENTS.contains(&root.profile().name()) {
            eprintln!("skipping: unsupported client {}", root.profile().name());
            return;
        }
        let words = MenuTextTable::open_from_root(&root, NAMING_WORD_FILE_ID);
        assert_eq!(words.len(), 831);
        for (index, word) in [
            (0, "G"),
            (5, "Z"),
            (12, "Ace"),
            (59, "XII"),
            (167, "Zero"),
            (342, "Airain"),
            (830, "Firecracker"),
        ] {
            assert_eq!(words.get(index), Some(word), "entry {index}");
        }
    }
}
