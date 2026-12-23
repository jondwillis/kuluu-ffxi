//! The alter ego point category tables: caps (`ROM/384/118.DAT`), groups
//! (`ROM/384/119.DAT`), names and descriptions (`d_msg` resource 0x20) and the
//! NEXT cost label. Layouts are in
//! docs/trust-ascension-spend-research-20261202.md, "Data tables".

use crate::menu_text::{parse_menu_text, MENU_LABEL_FILE_ID};
use crate::sysmes::AlterEgoCategoryDat;
use crate::xistring::{XiStringTable, BALLISTA_TEXT_FILE_ID};
use crate::DatRoot;

/// The entry of string table 50 (`ROM/97/38.DAT`) that asks to raise a
/// category.
pub const SPEND_QUESTION_ENTRY: usize = 123;
/// Opens a substitution code. A code byte and an operand length follow.
const CODE_LEAD: [u8; 2] = [0xFA, 0x40];
const CODE_HEADER: usize = 4;
/// The cost as a number.
const CODE_COST: u8 = 0x8B;
/// Tests the cost; its operands run to the next code.
const CODE_COST_TEST: u8 = 0x83;
/// The noun for a cost of one. Its length counts the next code's header.
const CODE_ONE_NOUN: u8 = 0x86;
/// The noun for any other cost. Its length counts its text.
const CODE_MANY_NOUN: u8 = 0x84;
/// The category name.
const CODE_NAME: u8 = 0x8C;
/// The operand bytes after the name code, whatever its length byte says.
const NAME_OPERANDS: usize = 2;

pub const ALTER_EGO_CAPS_FILE_ID: u32 = 97;
pub const ALTER_EGO_GROUPS_FILE_ID: u32 = 98;
/// The entry of the menu label table that precedes a next-level cost.
pub const NEXT_LABEL_ENTRY: u16 = 90;

const CAP_BYTES: usize = 4;
const CAP_OFFSET: usize = 3;
const GROUP_BYTES: usize = 36;
const GROUP_COUNT: usize = 8;
const GROUP_CATEGORIES: usize = 4;

/// One category: an id that indexes s2c 0x08E's arrays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlterEgoCategory {
    pub id: u16,
    pub name: String,
    pub description: String,
    /// The highest level.
    pub cap: u8,
}

/// One row of the category group list, with its categories in table order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlterEgoGroup {
    pub id: u16,
    pub name: String,
    pub description: String,
    pub categories: Vec<AlterEgoCategory>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlterEgoTables {
    /// The listed groups, top to bottom.
    pub groups: Vec<AlterEgoGroup>,
    /// The word that precedes a next-level cost.
    pub next_label: String,
    /// The unrendered spend question.
    pub question: Vec<u8>,
}

impl AlterEgoTables {
    /// `None` when a table is missing or the names do not match the categories.
    pub fn load(root: &DatRoot) -> Option<Self> {
        let read = |file| {
            let path = root.resolve(file).ok()?.path_under(root);
            std::fs::read(path).ok()
        };
        let names = AlterEgoCategoryDat::open(root)?;
        let labels = parse_menu_text(&read(MENU_LABEL_FILE_ID)?).ok()?;
        let groups = parse_groups(
            &read(ALTER_EGO_GROUPS_FILE_ID)?,
            &read(ALTER_EGO_CAPS_FILE_ID)?,
            &names,
        )?;
        let strings = XiStringTable::open(root, BALLISTA_TEXT_FILE_ID)?;
        Some(Self {
            groups,
            next_label: labels.get(NEXT_LABEL_ENTRY)?.to_owned(),
            question: strings.raw(SPEND_QUESTION_ENTRY)?.to_vec(),
        })
    }

    pub fn category(&self, id: u16) -> Option<&AlterEgoCategory> {
        self.groups
            .iter()
            .flat_map(|group| &group.categories)
            .find(|category| category.id == id)
    }
}

/// Renders the spend question. `None` for a code the question does not use.
pub fn spend_question(raw: &[u8], cost: u16, name: &str) -> Option<String> {
    let latin = |bytes: &[u8]| bytes.iter().map(|&b| char::from(b)).collect::<String>();
    let mut out = String::new();
    let mut rest = raw;
    while let Some(at) = rest.windows(2).position(|w| w == CODE_LEAD) {
        out.push_str(&latin(&rest[..at]));
        let code = *rest.get(at + 2)?;
        let length = usize::from(*rest.get(at + 3)?);
        let body = rest.get(at + CODE_HEADER..)?;
        let next = match code {
            CODE_COST => {
                out.push_str(&cost.to_string());
                length
            }
            CODE_NAME => {
                out.push_str(name);
                NAME_OPERANDS
            }
            CODE_COST_TEST => body.windows(2).position(|w| w == CODE_LEAD)?,
            CODE_ONE_NOUN => {
                let one = body.get(..length.checked_sub(CODE_HEADER)?)?;
                let header = body.get(one.len()..length)?;
                if header.get(..2)? != CODE_LEAD || header[2] != CODE_MANY_NOUN {
                    return None;
                }
                let many = body.get(length..length + usize::from(header[3]))?;
                out.push_str(&latin(if cost == 1 { one } else { many }));
                length + many.len()
            }
            _ => return None,
        };
        rest = body.get(next..)?;
    }
    out.push_str(&latin(rest));
    Some(out.trim_end().to_owned())
}

fn word(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

/// The groups with a nonzero id and first category, in table order.
fn parse_groups(
    groups: &[u8],
    caps: &[u8],
    names: &AlterEgoCategoryDat,
) -> Option<Vec<AlterEgoGroup>> {
    let mut listed = Vec::new();
    for record in groups.as_chunks::<GROUP_BYTES>().0.iter().take(GROUP_COUNT) {
        let id = word(record, 0)?;
        let first = word(record, GROUP_CATEGORIES)?;
        if id == 0 || first == 0 {
            continue;
        }
        let mut categories = Vec::new();
        for at in (GROUP_CATEGORIES..GROUP_BYTES).step_by(2) {
            let category = word(record, at)?;
            if category == 0 {
                continue;
            }
            categories.push(AlterEgoCategory {
                id: category,
                name: names.name(category.into())?.to_owned(),
                description: names.description(category.into())?.to_owned(),
                cap: *caps.get(usize::from(category) * CAP_BYTES + CAP_OFFSET)?,
            });
        }
        listed.push(AlterEgoGroup {
            id,
            name: names.name(id.into())?.to_owned(),
            description: names.description(id.into())?.to_owned(),
            categories,
        });
    }
    Some(listed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_install_tables_list_three_groups_of_eleven_categories() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let tables = AlterEgoTables::load(&root).expect("alter ego tables");
        let ids: Vec<Vec<u16>> = tables
            .groups
            .iter()
            .map(|group| group.categories.iter().map(|c| c.id).collect())
            .collect();
        assert_eq!(
            ids,
            [vec![8, 9], (10..=16).collect::<Vec<_>>(), vec![17, 18]]
        );
        assert!(tables
            .groups
            .iter()
            .flat_map(|group| &group.categories)
            .all(|category| category.cap == 60 && !category.name.is_empty()));
        assert_eq!(tables.groups[0].categories[0].name, "Max HP");
        assert!(tables.groups[0].categories[0]
            .description
            .contains("Max HP by 5"));
        assert!(!tables.next_label.is_empty());
        let max_hp = &tables.category(8).unwrap().name;
        let one = spend_question(&tables.question, 1, max_hp).unwrap();
        let four = spend_question(&tables.question, 4, max_hp).unwrap();
        assert!(one.contains(" 1 ") && one.contains("point to "), "{one}");
        assert!(
            four.contains(" 4 ") && four.contains("points to "),
            "{four}"
        );
        assert!(four.contains("\"Max HP\""), "{four}");
    }

    #[test]
    fn a_question_substitutes_cost_noun_and_name() {
        // A made-up entry with the game entry's code layout.
        let mut raw = b"Pay ".to_vec();
        raw.extend([0xFA, 0x40, CODE_COST, 1, 0x81]);
        raw.push(b' ');
        raw.extend([0xFA, 0x40, CODE_COST_TEST, 1, 0x81, 3, 0x81, 0x80]);
        raw.extend([0xFA, 0x40, CODE_ONE_NOUN, 7]);
        raw.extend(b"gem");
        raw.extend([0xFA, 0x40, CODE_MANY_NOUN, 4]);
        raw.extend(b"gems");
        raw.extend(b" for ");
        raw.extend([0xFA, 0x40, CODE_NAME, 3, 0x80, 0x80]);
        raw.push(b'?');
        assert_eq!(
            spend_question(&raw, 1, "HP").as_deref(),
            Some("Pay 1 gem for HP?")
        );
        assert_eq!(
            spend_question(&raw, 4, "HP").as_deref(),
            Some("Pay 4 gems for HP?")
        );
        assert_eq!(spend_question(&[0xFA, 0x40, 0x01, 0], 1, "HP"), None);
    }
}
