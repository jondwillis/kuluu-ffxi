//! Records of Eminence objective records, read from the install.
//!
//! Provenance: the client's FTABLE maps file id
//! 55672 to `ROM/307/16.DAT` on game 30261102_0. The layout below was read
//! from that file and is recorded in docs/vanabout-research-20261202.md under
//! "RoE objective DAT (file 55672)". The reference looks a record up by
//! `0xE000 + id` (docs/vanabout-row-unlock-research-20261202.md).
//!
//! The file holds 0x1400-byte records, one per objective id, and every byte
//! is rotated left by 5 bits. A record opens with eight u32 values: the
//! record key `0xE000 + id`, a `YYYYMMDD` date, a repeatable flag (0 is not
//! repeatable), the required count, sparks, EXP, capacity points, and Unity
//! accolades (docs/roe-data-sources-20261215.md section 1). A d_msg field
//! table follows at 0x20: short name, an integer, full name, ".",
//! description, and a second page of description that is empty in most
//! records.

use std::collections::HashMap;

use crate::archive::DatRoot;
use crate::key_item_text::{read_u32_le, text};

/// File id of the English objective table (`ROM/307/16.DAT` on game
/// 30261102_0).
pub const ROE_OBJECTIVE_FILE_ID: u32 = 55672;

/// Builds whose table was read. Others keep safe rejection.
pub const ROE_OBJECTIVE_CLIENTS: &[&str] = &["retail-2026-11"];

pub(crate) const RECORD_LEN: usize = 0x1400;
const BYTE_ROTATION: u32 = 5;
const RECORD_KEY_BASE: u32 = 0xE000;
const KEY_WORD: usize = 0;
const DATE_WORD: usize = 1;
const REPEATABLE_WORD: usize = 2;
const REQUIRED_WORD: usize = 3;
const SPARKS_WORD: usize = 4;
const EXP_WORD: usize = 5;
const CAPACITY_WORD: usize = 6;
const ACCOLADES_WORD: usize = 7;
const FIELDS_OFFSET: usize = 0x20;
const NAME_FIELD: usize = 0;
const DESCRIPTION_FIELD: usize = 4;
const NEXT_PAGE_FIELD: usize = 5;

/// One objective of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoeObjective {
    pub id: u16,
    /// `YYYYMMDD` of the record.
    pub date: u32,
    /// False when the detail draws "(Not Repeatable)".
    pub repeatable: bool,
    pub name: String,
    pub description: String,
    /// The description's second page, empty when it has none.
    pub next_page: String,
    /// The count that completes the objective.
    pub required: u32,
    pub sparks: u32,
    pub exp: u32,
    /// Capacity point reward; 0 in most records.
    pub capacity_points: u32,
    pub accolades: u32,
}

/// Every named objective of the table, by objective id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoeObjectiveTable {
    objectives: HashMap<u16, RoeObjective>,
}

impl RoeObjectiveTable {
    /// `None` when the bytes are not a whole number of records. Records
    /// without the expected key or without a name are skipped.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.is_empty() || !bytes.len().is_multiple_of(RECORD_LEN) {
            return None;
        }
        let mut objectives = HashMap::new();
        for stored in bytes.as_chunks::<RECORD_LEN>().0 {
            let record = unrotate(stored);
            if let Some(objective) = parse_record(&record) {
                objectives.insert(objective.id, objective);
            }
        }
        Some(Self { objectives })
    }

    /// Empty for an unsupported build, unresolved file id, or rejected table.
    pub fn open_from_root(root: &DatRoot) -> Self {
        if !ROE_OBJECTIVE_CLIENTS.contains(&root.profile().name()) {
            eprintln!(
                "roe objectives: client {} was not read; expected a supported client",
                root.profile().name()
            );
            return Self::default();
        }
        let path = match root.resolve(ROE_OBJECTIVE_FILE_ID) {
            Ok(loc) => loc.path_under(root),
            Err(e) => {
                eprintln!("roe objectives: file id {ROE_OBJECTIVE_FILE_ID} unresolved ({e})");
                return Self::default();
            }
        };
        let table = std::fs::read(&path).ok().and_then(|b| Self::parse(&b));
        table.unwrap_or_else(|| {
            eprintln!("roe objectives: {} rejected", path.display());
            Self::default()
        })
    }

    pub fn from_objectives(objectives: impl IntoIterator<Item = RoeObjective>) -> Self {
        Self {
            objectives: objectives.into_iter().map(|o| (o.id, o)).collect(),
        }
    }

    pub fn get(&self, id: u16) -> Option<&RoeObjective> {
        self.objectives.get(&id)
    }

    pub fn len(&self) -> usize {
        self.objectives.len()
    }

    pub fn is_empty(&self) -> bool {
        self.objectives.is_empty()
    }
}

/// Plain bytes of one stored record or file chunk.
pub(crate) fn unrotate(stored: &[u8]) -> Vec<u8> {
    stored
        .iter()
        .map(|b| b.rotate_right(BYTE_ROTATION))
        .collect()
}

/// The shared text reader maps each byte to one character. A Shift-JIS lead
/// byte and its trail, such as the black star in an objective description,
/// are rejoined here into the character the pair encodes.
fn pair_symbols(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let lead = u8::try_from(u32::from(ch))
            .ok()
            .filter(|b| crate::dmsg::is_sjis_lead(*b));
        let pair = lead.and_then(|lead| {
            let trail = chars
                .peek()
                .and_then(|c| u8::try_from(u32::from(*c)).ok())?;
            crate::dmsg::sjis_pair(lead, Some(trail))
        });
        match pair {
            Some(symbol) => {
                chars.next();
                out.push(symbol);
            }
            None => out.push(ch),
        }
    }
    out
}

fn parse_record(record: &[u8]) -> Option<RoeObjective> {
    let word = |index: usize| read_u32_le(record, index * size_of::<u32>());
    let id = word(KEY_WORD)?.checked_sub(RECORD_KEY_BASE)?;
    let id = u16::try_from(id).ok()?;
    let fields = record.get(FIELDS_OFFSET..)?;
    let name = text(fields, NAME_FIELD).filter(|n| !n.is_empty())?;
    Some(RoeObjective {
        id,
        date: word(DATE_WORD)?,
        repeatable: word(REPEATABLE_WORD)? != 0,
        name,
        description: text(fields, DESCRIPTION_FIELD)
            .map(|text| pair_symbols(&text))
            .unwrap_or_default(),
        next_page: text(fields, NEXT_PAGE_FIELD)
            .map(|text| pair_symbols(&text))
            .unwrap_or_default(),
        required: word(REQUIRED_WORD)?,
        sparks: word(SPARKS_WORD)?,
        exp: word(EXP_WORD)?,
        capacity_points: word(CAPACITY_WORD)?,
        accolades: word(ACCOLADES_WORD)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRING_PREFIX_LEN: usize = 28;
    const FIELD_TYPE_STRING: u32 = 0;

    /// One stored record: header words, then a field table of strings.
    fn stored_record(key: u32, required: u32, strings: &[&str]) -> Vec<u8> {
        let mut plain = vec![0u8; RECORD_LEN];
        let header = [key, 20261110, 1, required, 500, 2500, 7, 0];
        for (i, w) in header.iter().enumerate() {
            plain[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        let mut fields = Vec::new();
        fields.extend((strings.len() as u32).to_le_bytes());
        let mut offset = 4 + strings.len() * 8;
        let mut blob = Vec::new();
        for s in strings {
            fields.extend((offset as u32).to_le_bytes());
            fields.extend(FIELD_TYPE_STRING.to_le_bytes());
            let mut value = vec![0u8; STRING_PREFIX_LEN];
            value.extend(s.as_bytes());
            value.push(0);
            offset += value.len();
            blob.extend(value);
        }
        fields.extend(blob);
        plain[FIELDS_OFFSET..FIELDS_OFFSET + fields.len()].copy_from_slice(&fields);
        plain.iter().map(|b| b.rotate_left(BYTE_ROTATION)).collect()
    }

    #[test]
    fn records_are_keyed_by_their_objective_id() {
        let mut bytes = stored_record(RECORD_KEY_BASE, 0, &[""]);
        let fields = ["Lizard Skins (VBD)", "", "Lizard Skins (VBD)", ".", "Hunt."];
        bytes.extend(stored_record(RECORD_KEY_BASE + 3106, 1, &fields));
        let table = RoeObjectiveTable::parse(&bytes).unwrap();
        assert_eq!(table.len(), 1, "a record without a name is skipped");
        let lizard = table.get(3106).unwrap();
        assert_eq!(lizard.name, "Lizard Skins (VBD)");
        assert_eq!(lizard.description, "Hunt.");
        assert_eq!((lizard.required, lizard.sparks, lizard.exp), (1, 500, 2500));
        assert_eq!(lizard.date, 20261110);
        assert!(lizard.repeatable);
        assert_eq!(lizard.capacity_points, 7);
    }

    #[test]
    fn a_second_string_after_the_description_is_the_next_page() {
        let one = ["A", "", "A", ".", "Hunt.", ""];
        let two = ["B", "", "B", ".", "Hunt.", "Where."];
        let mut bytes = stored_record(RECORD_KEY_BASE + 1, 1, &one);
        bytes.extend(stored_record(RECORD_KEY_BASE + 2, 1, &two));
        let table = RoeObjectiveTable::parse(&bytes).unwrap();
        assert_eq!(table.get(1).unwrap().next_page, "");
        assert_eq!(table.get(2).unwrap().next_page, "Where.");
    }

    #[test]
    fn a_partial_record_is_rejected() {
        assert_eq!(RoeObjectiveTable::parse(&[]), None);
        assert_eq!(RoeObjectiveTable::parse(&[0; RECORD_LEN + 1]), None);
    }

    /// The installed table holds the Vana'Bout records listed in
    /// docs/vanabout-research-20261202.md. Self-skips without an install.
    #[test]
    fn installed_table_holds_the_recorded_vanabout_objectives() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if !ROE_OBJECTIVE_CLIENTS.contains(&root.profile().name()) {
            eprintln!("skipping: unsupported client {}", root.profile().name());
            return;
        }
        let table = RoeObjectiveTable::open_from_root(&root);
        for (id, name, required) in [
            (2987, "Thanks and Come Again! (VB)", 3),
            (2988, "Here We Go Again (VB)", 1),
            (2995, "Mighty Sortie (VB)", 1000),
            (3064, "Domain Invasion (VBD)", 80),
            (3106, "Lizard Skins (VBD)", 1),
        ] {
            let objective = table.get(id).unwrap_or_else(|| panic!("objective {id}"));
            assert_eq!(
                (objective.name.as_str(), objective.required),
                (name, required)
            );
        }
        for (ids, suffix) in [
            (&[2987, 2988, 2990, 2991, 2992, 2995, 2999][..], "(VB)"),
            (&[3064, 3077, 3089, 3090, 3095, 3105, 3106][..], "(VBD)"),
        ] {
            for &id in ids {
                let objective = table.get(id).unwrap_or_else(|| panic!("objective {id}"));
                assert!(objective.name.ends_with(suffix), "objective {id}");
            }
        }
        assert_eq!(
            table.get(1).map(|o| o.name.as_str()),
            Some("First Step Forward")
        );
        // The reference marks a next page on the first and not on the second.
        let deeds = table.get(1061).expect("Deeds are the Best!");
        assert!(deeds.next_page.starts_with("A.M.A.N. Validator locations:"));
        assert_eq!(table.get(932).expect("Call Forth").next_page, "");
        let star = &table.get(2988).unwrap().description;
        assert!(star.contains("from \u{2605}Return"), "{star:?}");
    }

    /// Record 1 against the observation in docs/roe-data-sources-20261215.md.
    #[test]
    fn installed_first_step_forward_decodes_every_word() {
        let Some(root) = crate::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if !ROE_OBJECTIVE_CLIENTS.contains(&root.profile().name()) {
            eprintln!("skipping: unsupported client {}", root.profile().name());
            return;
        }
        let table = RoeObjectiveTable::open_from_root(&root);
        let first = table.get(1).expect("objective 1");
        assert_eq!(first.name, "First Step Forward");
        assert_eq!(first.date, 20131211);
        assert!(!first.repeatable);
        assert_eq!((first.required, first.sparks, first.exp), (1, 100, 300));
        assert_eq!((first.capacity_points, first.accolades), (0, 0));
        assert!(first
            .description
            .starts_with("Speak to one of the following"));
    }
}
