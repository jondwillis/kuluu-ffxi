//! `XISTRING` tables: short client strings addressed by entry number.
//!
//! Layout, as read from the install: a 0x38-byte header that opens with
//! `XISTRING` and holds the entry count at 0x24, the index size at 0x28 and
//! the string-data size at 0x2C; then one 12-byte index entry per string,
//! `{u32 offset, u16 length, u16 flags, u32 zero}`; then the string data.
//! Offsets count from the start of the string data and lengths include the
//! zero byte that ends each string.

use ffxi_proto::text::decode;

use crate::le_read::{read_u16_le, read_u32_le};

const MAGIC: &[u8; 8] = b"XISTRING";
const HEADER_LEN: usize = 0x38;
const ENTRY_COUNT_OFFSET: usize = 0x24;
const INDEX_SIZE_OFFSET: usize = 0x28;
const ENTRY_LEN: usize = 12;

/// DAT file id of the client's format strings (`ROM/165/73.DAT` on the
/// retail-2026-10 install), such as `%s's title: %s`.
pub const FORMAT_TEXT_FILE_ID: u32 = 55649;

/// DAT file id of the client's refusal strings (`ROM/97/35.DAT` on the
/// retail-2026-11 install), such as `There is no map for this area.`.
pub const REFUSAL_TEXT_FILE_ID: u32 = 47;

/// Entries of [`REFUSAL_TEXT_FILE_ID`] on the [`FORMAT_TEXT_CLIENTS`] installs.
pub mod refusal_text {
    /// `There is no map for this area.`: the line `/map` prints in the world
    /// when the current position has no applicable zone-map row.
    pub const NO_MAP_FOR_AREA: usize = 97;
    /// `You must specify the correct materials.`: OK on an empty synthesis
    /// grid (docs/synthesis-observations.md).
    pub const NO_SYNTHESIS_MATERIALS: usize = 98;
    /// `Recipient's delivery box is full.`: the line a refused Delivery Box
    /// Send prints (docs/craft-commerce-paired-observations-20261128.json,
    /// case delivery-cap).
    pub const RECIPIENT_DELIVERY_BOX_FULL: usize = 134;
    /// The ending dialog's text, with its line breaks: `There was no input
    /// within set time, so the program automatically disconnected itself from
    /// the game server. Now ending FINAL FANTASY XI and returning to
    /// PlayOnline.` (docs/config-client-local-paired-observations-20261128.json,
    /// case auto-disconnect).
    pub const AUTO_DISCONNECT_ENDING: usize = 149;
}

/// DAT file id of the lobby's strings (`ROM/97/36.DAT` on game
/// 30261102_0): progress lines, prompts and notices of the title menu,
/// character creation and deletion.
pub const LOBBY_TEXT_FILE_ID: u32 = 48;

/// Entries of [`LOBBY_TEXT_FILE_ID`] on game 30261102_0.
pub mod lobby_text {
    /// `Setting up connection.`: the first progress line of a sign-in.
    pub const SETTING_UP_CONNECTION: usize = 5;
    /// `Acquiring player data.`: the second.
    pub const ACQUIRING_PLAYER_DATA: usize = 6;
    /// `Acquiring FINAL FANTASY XI server data.`: the third.
    pub const ACQUIRING_SERVER_DATA: usize = 7;
    /// `Acquiring character list.`
    pub const ACQUIRING_CHARACTER_LIST: usize = 8;
    /// `Resolving PlayOnline handle associations. (4)`: progress while a login
    /// is answered.
    pub const RESOLVING_HANDLE: usize = 15;
    /// `Setting up PlayOnline active character. (2)`: progress once it is.
    pub const SETTING_UP_CHARACTER: usize = 17;
    /// `Registering character data onto the lobby server.`
    pub const REGISTERING_CHARACTER: usize = 22;
    /// `Checking name and Gold World Pass.`: progress while the server checks
    /// a new character's name.
    pub const CHECKING_NAME_AND_PASS: usize = 23;
    /// `Player data registered.`: OK after a character is created.
    pub const PLAYER_DATA_REGISTERED: usize = 130;
    /// `There are currently unused options on this ID.` and five more lines:
    /// OK after a deletion leaves an unused content ID.
    pub const UNUSED_CONTENT_IDS: usize = 131;
    /// `Expansion pack data has not been installed.` and one more sentence.
    pub const EXPANSION_NOT_INSTALLED: usize = 215;
    /// The user agreement shown after sign-in, with its line breaks.
    pub const AGREEMENT: usize = 160;
    /// `Register "%s"`: first line of the final creation prompt.
    pub const REGISTER_NAME: usize = 175;
    /// `and begin play?`: second line of the final creation prompt.
    pub const AND_BEGIN_PLAY: usize = 176;
}

/// DAT file id of the string table that holds the synthesis result lines
/// (`ROM/97/37.DAT` on game 30261102_0).
pub const SYNTHESIS_RESULT_FILE_ID: u32 = 49;

/// Entries of [`SYNTHESIS_RESULT_FILE_ID`] on the [`FORMAT_TEXT_CLIENTS`]
/// installs. The server result code each answers is in
/// docs/synthesis-observations.md "Server results".
pub mod synthesis_result {
    /// `Synthesis canceled. That combination of materials cannot be synthesized.`
    pub const BAD_RECIPE: usize = 9;
    /// `Synthesis failed. You lost the crystal you were using.`
    pub const FAILED: usize = 10;
    /// `Synthesis interrupted. You lost the crystal and materials you were using.`
    pub const INTERRUPTED: usize = 12;
    /// `Synthesis canceled. That formula is beyond your current craft skill level.`
    pub const SKILL_TOO_LOW: usize = 13;
    /// `Synthesis canceled.`
    pub const CANCELED: usize = 14;
    /// `Synthesis canceled. You cannot hold more than one item of that type.`
    pub const RARE_ITEM: usize = 16;
    /// `Executing auto-disconnect.`: the line the idle timer prints as it
    /// closes the session.
    pub const EXECUTING_AUTO_DISCONNECT: usize = 73;
}

/// DAT file id of the string table that holds the Ballista Scout line
/// (`ROM/97/38.DAT` on game 30261102_0).
pub const BALLISTA_TEXT_FILE_ID: u32 = 50;

/// Entries of [`BALLISTA_TEXT_FILE_ID`] on game 30261102_0.
pub mod ballista_text {
    /// `The nearest Rook is %d[Ym], dir: %s.`: the Scout answer's line.
    pub const NEAREST_ROOK: usize = 57;
}

/// KNOWN_CLIENTS rows whose [`FORMAT_TEXT_FILE_ID`] entries
/// [`format_text`] describes. The table is byte-identical on these installs
/// (docs/november-game-data-diff.json).
pub const FORMAT_TEXT_CLIENTS: &[&str] = &["retail-2026-10", "retail-2026-11"];

/// Entries of [`FORMAT_TEXT_FILE_ID`] on the [`FORMAT_TEXT_CLIENTS`] installs.
pub mod format_text {
    /// `%s's title: %s`: the line an examiner's log gains for a checked
    /// player (docs/social-status-observations.json).
    pub const TITLE_LINE: usize = 51;
    /// `You do not possess a map of %s.`: the line the Map window opens with
    /// when the player lacks the zone's map key item
    /// (docs/map-ownership-observations.md).
    pub const NO_MAP_LINE: usize = 7;
    /// `Really dispose of the %s?`: the second question of dropping a
    /// protected item.
    pub const DISPOSE_PROTECTED: usize = 48;
    /// `Current setting: %s is the party quartermaster.`: the line Party >
    /// Distribution prints while one member collects the treasure.
    pub const TREASURE_QUARTERMASTER: usize = 2;
    /// `Auto-disconnect in %d seconds.`: the idle timer's warning line.
    pub const AUTO_DISCONNECT_WARNING: usize = 43;
    /// `The shop is closed.` and `This shop's hours are %d to %d.`, two log
    /// lines: a guild merchant's answer outside its opening hours.
    pub const GUILD_CLOSED_HOURS: usize = 25;
    /// `The shop is closed.` and `%s is this shop's weekly holiday.`: a guild
    /// merchant's answer on its holiday, with the weekday's name.
    pub const GUILD_HOLIDAY: usize = 26;
    /// `Search result: %d people found in this area.`, with its one-person
    /// branch: the line a Current Area player search prints
    /// (docs/slash-command-november-followup-observations.json `player_search`).
    /// Read it with [`super::count_text`].
    pub const SEARCH_RESULT_AREA: usize = 5;
    /// The same line for a search of all known areas.
    pub const SEARCH_RESULT_WORLD: usize = 6;
    /// The same line for a Current Region search: "in this region".
    pub const SEARCH_RESULT_REGION: usize = 53;
}

/// DAT file id of the weekday names (`ROM/97/45.DAT` on the retail-2026-11
/// install), Firesday first, in the order of the Vana'diel week.
pub const WEEKDAY_NAME_FILE_ID: u32 = 57;

/// The strings of one table, without their ending zero byte.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XiStringTable {
    entries: Vec<Vec<u8>>,
}

impl XiStringTable {
    /// `None` for another file kind or an index that leaves the file.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.get(..MAGIC.len())? != MAGIC {
            return None;
        }
        let count = read_u32_le(bytes, ENTRY_COUNT_OFFSET)? as usize;
        let index_size = read_u32_le(bytes, INDEX_SIZE_OFFSET)? as usize;
        if count.checked_mul(ENTRY_LEN)? > index_size {
            return None;
        }
        let data = bytes.get(HEADER_LEN.checked_add(index_size)?..)?;
        let entries = (0..count)
            .map(|i| {
                let e = HEADER_LEN + i * ENTRY_LEN;
                let offset = read_u32_le(bytes, e)? as usize;
                let len = usize::from(read_u16_le(bytes, e + 4)?);
                let raw = data.get(offset..offset.checked_add(len)?)?;
                let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                Some(raw[..end].to_vec())
            })
            .collect::<Option<_>>()?;
        Some(Self { entries })
    }

    /// The table with file id `file_id` in the install at `root`.
    pub fn open(root: &crate::archive::DatRoot, file_id: u32) -> Option<Self> {
        let location = root.resolve(file_id).ok()?;
        Self::parse(&std::fs::read(location.path_under(root)).ok()?)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn raw(&self, index: usize) -> Option<&[u8]> {
        self.entries.get(index).map(Vec::as_slice)
    }

    /// The entry decoded as the game's Shift-JIS text. Entries that carry
    /// substitution codes need [`Self::raw`].
    pub fn text(&self, index: usize) -> Option<String> {
        Some(decode(self.raw(index)?))
    }

    /// Every entry as [`Self::text`] reads it, in entry order.
    pub fn texts(&self) -> Vec<String> {
        (0..self.len()).filter_map(|i| self.text(i)).collect()
    }
}

/// Fills the `%s` fields of a format entry in order. A field without a value
/// stays in the text.
pub fn fill_text_fields(format: &str, values: &[&str]) -> String {
    let mut out = String::with_capacity(format.len());
    let mut values = values.iter();
    let mut rest = format;
    while let Some(at) = rest.find("%s") {
        out.push_str(&rest[..at]);
        match values.next() {
            Some(value) => out.push_str(value),
            None => out.push_str("%s"),
        }
        rest = &rest[at + 2..];
    }
    out.push_str(rest);
    out
}

/// Opens a substitution code. A code byte and its operands follow.
const CODE_LEAD: [u8; 2] = [0xFA, 0x40];
/// Opens a count test; its operands run to the next code.
const CODE_COUNT_TEST: u8 = 0x83;
/// The branch for any count but one. Its length byte counts the bytes up to
/// the end of the other branch's code.
const CODE_MANY_BRANCH: u8 = 0x85;
/// The branch for a count of one. Its length byte counts its text.
const CODE_ONE_BRANCH: u8 = 0x84;
/// The count itself, with two operand bytes.
const CODE_NUMBER: u8 = 0x8B;

/// Renders an entry built as one count test: the text before the test, then
/// the many branch with the count in it, or the one branch, then the text
/// after both branches. The branch choice follows the reference's lines:
/// it printed the one branch for one result, and the many branch for 0, 2,
/// 4, 6 and 7 results. `None` when the entry has another shape.
pub fn count_text(raw: &[u8], count: u32) -> Option<String> {
    let at = |from: usize, code: u8| {
        raw.get(from..)?
            .windows(3)
            .position(|w| w[..2] == CODE_LEAD && w[2] == code)
            .map(|p| from + p)
    };
    let test = at(0, CODE_COUNT_TEST)?;
    let many = at(test, CODE_MANY_BRANCH)?;
    let many_start = many + 4;
    let many_end = many_start + usize::from(*raw.get(many + 3)?);
    let one = at(many_start, CODE_ONE_BRANCH)?;
    if one + 4 != many_end {
        return None;
    }
    let one_end = many_end + usize::from(*raw.get(one + 3)?);
    let tail = raw.get(one_end..)?;
    let mut out = decode(&raw[..test]);
    if count == 1 {
        out.push_str(&decode(raw.get(many_end..one_end)?));
    } else {
        let number = at(many_start, CODE_NUMBER).filter(|&n| n < one)?;
        out.push_str(&decode(&raw[many_start..number]));
        out.push_str(&count.to_string());
        out.push_str(&decode(raw.get(number + 5..one)?));
    }
    out.push_str(&decode(tail));
    Some(out)
}

/// A table in the install's layout, for tests in this crate.
#[cfg(test)]
pub(crate) fn test_table(strings: &[&str]) -> Vec<u8> {
    let mut data = Vec::new();
    let mut index = Vec::new();
    for s in strings {
        index.extend_from_slice(&(data.len() as u32).to_le_bytes());
        index.extend_from_slice(&(s.len() as u16 + 1).to_le_bytes());
        index.extend_from_slice(&[0; 6]);
        data.extend_from_slice(s.as_bytes());
        data.push(0);
    }
    let mut b = vec![0u8; HEADER_LEN];
    b[..8].copy_from_slice(MAGIC);
    b[ENTRY_COUNT_OFFSET..ENTRY_COUNT_OFFSET + 4]
        .copy_from_slice(&(strings.len() as u32).to_le_bytes());
    b[INDEX_SIZE_OFFSET..INDEX_SIZE_OFFSET + 4]
        .copy_from_slice(&(index.len() as u32).to_le_bytes());
    b.extend_from_slice(&index);
    b.extend_from_slice(&data);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_read_in_index_order() {
        let table = XiStringTable::parse(&test_table(&["first", "", "third one"])).unwrap();
        assert_eq!(table.texts(), ["first", "", "third one"]);
        assert_eq!(table.raw(2), Some(&b"third one"[..]));
        assert_eq!(table.text(3), None);
    }

    #[test]
    fn a_symbol_pair_decodes_as_one_character() {
        let mut bytes = test_table(&["1 ?? 2"]);
        let at = bytes.windows(2).position(|w| w == b"??").unwrap();
        bytes[at..at + 2].copy_from_slice(&[0x81, 0xA8]);
        let table = XiStringTable::parse(&bytes).unwrap();
        assert_eq!(table.text(0).as_deref(), Some("1 \u{2192} 2"));
    }

    #[test]
    fn other_files_and_broken_indices_are_rejected() {
        assert!(XiStringTable::parse(b"NOTATABLE").is_none());
        let mut cut = test_table(&["first", "second"]);
        cut.truncate(cut.len() - 3);
        assert!(XiStringTable::parse(&cut).is_none());
        let mut short_index = test_table(&["first", "second"]);
        short_index[INDEX_SIZE_OFFSET] = ENTRY_LEN as u8;
        assert!(XiStringTable::parse(&short_index).is_none());
    }

    #[test]
    fn fields_fill_in_order() {
        assert_eq!(
            fill_text_fields("%s's title: %s", &["Daisy", "New Adventurer"]),
            "Daisy's title: New Adventurer"
        );
        assert_eq!(fill_text_fields("%s and %s", &["one"]), "one and %s");
        assert_eq!(fill_text_fields("plain", &["unused"]), "plain");
    }

    #[test]
    fn format_text_clients_are_known_clients() {
        for name in FORMAT_TEXT_CLIENTS {
            assert!(
                crate::client_profile::KNOWN_CLIENTS
                    .iter()
                    .any(|k| k.name == *name),
                "{name}"
            );
        }
    }

    #[test]
    fn the_install_holds_the_lobby_lines() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("SKIP: no measured lobby text for {}", root.profile());
            return;
        }
        let lobby = XiStringTable::open(&root, LOBBY_TEXT_FILE_ID).expect("lobby table");
        let text = |index| lobby.text(index).unwrap_or_default();
        assert_eq!(
            text(lobby_text::SETTING_UP_CONNECTION),
            "Setting up connection."
        );
        assert_eq!(
            text(lobby_text::ACQUIRING_PLAYER_DATA),
            "Acquiring player data."
        );
        assert_eq!(
            text(lobby_text::ACQUIRING_SERVER_DATA),
            "Acquiring FINAL FANTASY XI server data."
        );
        assert_eq!(
            text(lobby_text::ACQUIRING_CHARACTER_LIST),
            "Acquiring character list."
        );
        assert_eq!(
            text(lobby_text::PLAYER_DATA_REGISTERED),
            "Player data registered."
        );
        assert!(text(lobby_text::UNUSED_CONTENT_IDS)
            .starts_with("There are currently unused options on this ID.\n"));
        assert!(text(lobby_text::AGREEMENT).starts_with("FINAL FANTASY XI is a massively"));
        assert_eq!(text(lobby_text::REGISTER_NAME), "Register \"%s\"");
        assert_eq!(text(lobby_text::AND_BEGIN_PLAY), "and begin play?");
    }

    #[test]
    fn the_install_holds_the_synthesis_lines() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        if !FORMAT_TEXT_CLIENTS.contains(&root.profile().name()) {
            eprintln!("SKIP: no measured synthesis text for {}", root.profile());
            return;
        }
        let results = XiStringTable::open(&root, SYNTHESIS_RESULT_FILE_ID).expect("result table");
        assert_eq!(
            results.text(synthesis_result::FAILED).as_deref(),
            Some("Synthesis failed. You lost the crystal you were using.")
        );
        assert_eq!(
            results.text(synthesis_result::BAD_RECIPE).as_deref(),
            Some("Synthesis canceled. That combination of materials cannot be synthesized.")
        );
        assert_eq!(
            results.text(synthesis_result::CANCELED).as_deref(),
            Some("Synthesis canceled.")
        );
        assert_eq!(
            results
                .text(synthesis_result::EXECUTING_AUTO_DISCONNECT)
                .as_deref(),
            Some("Executing auto-disconnect.")
        );
        let refusals = XiStringTable::open(&root, REFUSAL_TEXT_FILE_ID).expect("refusal table");
        assert!(refusals
            .text(refusal_text::AUTO_DISCONNECT_ENDING)
            .is_some_and(|text| text.starts_with("There was no input within set time")));
        assert_eq!(
            refusals
                .text(refusal_text::NO_SYNTHESIS_MATERIALS)
                .as_deref(),
            Some("You must specify the correct materials.")
        );
        assert_eq!(
            refusals
                .text(refusal_text::RECIPIENT_DELIVERY_BOX_FULL)
                .as_deref(),
            Some("Recipient's delivery box is full.")
        );
    }

    #[test]
    fn the_install_holds_the_title_line() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        if !FORMAT_TEXT_CLIENTS.contains(&root.profile().name()) {
            eprintln!("SKIP: no measured format text for {}", root.profile());
            return;
        }
        let table = XiStringTable::open(&root, FORMAT_TEXT_FILE_ID).expect("format text table");
        assert_eq!(
            table.text(format_text::TITLE_LINE).as_deref(),
            Some("%s's title: %s")
        );
        assert_eq!(
            table.text(format_text::DISPOSE_PROTECTED).as_deref(),
            Some("Really dispose of the %s?")
        );
    }

    /// The area entry's shape: a prefix, the count test, the many branch with
    /// the count, the one branch, and the shared tail.
    fn area_entry() -> Vec<u8> {
        let mut raw = b"Search result: ".to_vec();
        raw.extend([0xFA, 0x40, 0x83, 0x01, 0x81, 0x03, 0x81, 0x80]);
        raw.extend([0xFA, 0x40, 0x85, 0x11]);
        raw.extend([0xFA, 0x40, 0x8B, 0x01, 0x81]);
        raw.extend(b" people ");
        raw.extend([0xFA, 0x40, 0x84, 0x10]);
        raw.extend(b"Only one person ");
        raw.extend(b"found in this area.");
        raw
    }

    #[test]
    fn count_text_takes_the_one_branch_only_for_one() {
        let raw = area_entry();
        assert_eq!(
            count_text(&raw, 1).as_deref(),
            Some("Search result: Only one person found in this area.")
        );
        assert_eq!(
            count_text(&raw, 2).as_deref(),
            Some("Search result: 2 people found in this area.")
        );
        assert_eq!(
            count_text(&raw, 0).as_deref(),
            Some("Search result: 0 people found in this area.")
        );
        assert_eq!(count_text(b"%s's title: %s", 2), None);
    }

    #[test]
    fn the_install_holds_the_search_result_lines() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        if !FORMAT_TEXT_CLIENTS.contains(&root.profile().name()) {
            eprintln!("SKIP: no measured format text for {}", root.profile());
            return;
        }
        let table = XiStringTable::open(&root, FORMAT_TEXT_FILE_ID).expect("format text table");
        let line = |index, count| count_text(table.raw(index).unwrap(), count);
        assert_eq!(
            line(format_text::SEARCH_RESULT_AREA, 2).as_deref(),
            Some("Search result: 2 people found in this area.")
        );
        assert_eq!(
            line(format_text::SEARCH_RESULT_AREA, 1).as_deref(),
            Some("Search result: Only one person found in this area.")
        );
        assert_eq!(
            line(format_text::SEARCH_RESULT_WORLD, 4).as_deref(),
            Some("Search result: 4 people found in all known areas.")
        );
        assert_eq!(
            line(format_text::SEARCH_RESULT_REGION, 1).as_deref(),
            Some("Search result: Only one person found in this region.")
        );
    }
}
