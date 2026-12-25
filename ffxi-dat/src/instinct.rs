//! The instinct records (item DAT `ROM/288/80.DAT`): item `0x7400 + value` for
//! each instinct value, with its name, effect text and equip cost.

use crate::client_profile::{ItemBlockLayout, ITEM_BYTE_SHIFT};
use crate::item_dat::{lookup, ITEM_DAT_INSTINCT};

/// Item id of instinct value 0.
const BASE_ITEM_ID: u16 = 0x7400;
/// Instinct values are below this: three tiers for each of 256 species, then
/// 96 special instincts.
pub const INSTINCT_VALUES: u16 = 0x360;
const RECORD_BYTES: usize = ItemBlockLayout::Retail2026.stride();
/// The equip cost word of a record. It equals the "Cost:n" line of each real
/// record's description (game 30261102_0).
const COST_OFFSET: usize = 0x1c;
/// The name of an unused record.
const PLACEHOLDER_NAME: &str = ".";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instinct {
    pub value: u16,
    pub name: String,
    pub log_name: String,
    pub description: String,
    pub cost: u16,
}

impl Instinct {
    /// The description panel of the instinct: the long name with a capital, then
    /// the effect and cost lines.
    pub fn panel_text(&self) -> String {
        let mut letters = self.log_name.chars();
        let title: String = letters
            .next()
            .map(|first| first.to_uppercase().chain(letters).collect())
            .unwrap_or_default();
        format!("{title}\n{}", self.description)
    }
}

/// The first racial instinct value: tier I of the five races, then tier II.
const RACIAL_BASE: u16 = 0x300;
const RACES: u16 = 5;
const RACIAL_TIERS: u16 = 2;

/// Where an instinct sorts in the list: value order, except that each race's
/// two racial instincts are together.
pub fn instinct_list_key(value: u16) -> u16 {
    match value.checked_sub(RACIAL_BASE) {
        Some(racial) if racial < RACES * RACIAL_TIERS => {
            RACIAL_BASE + (racial % RACES) * RACIAL_TIERS + racial / RACES
        }
        _ => value,
    }
}

/// The real records of the instinct DAT, in value order.
pub fn parse_instincts(dat: &[u8]) -> Vec<Instinct> {
    (0..INSTINCT_VALUES)
        .filter_map(|value| {
            let item = BASE_ITEM_ID + value;
            let text = lookup(dat, item)?;
            if text.name == PLACEHOLDER_NAME {
                return None;
            }
            let at = usize::from(value) * RECORD_BYTES + COST_OFFSET;
            let cost = dat.get(at..at + 2)?;
            let cost = u16::from_le_bytes([
                cost[0].rotate_right(ITEM_BYTE_SHIFT),
                cost[1].rotate_right(ITEM_BYTE_SHIFT),
            ]);
            Some(Instinct {
                value,
                name: text.name,
                log_name: text.log_name,
                description: text.description,
                cost,
            })
        })
        .collect()
}

pub fn open_instincts(root: &crate::DatRoot) -> Option<Vec<Instinct>> {
    let path = root.resolve(ITEM_DAT_INSTINCT).ok()?.path_under(root);
    Some(parse_instincts(&std::fs::read(path).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two records: a placeholder at value 0 and a Rabbit instinct at value 1.
    fn synthetic_dat() -> Vec<u8> {
        const STRINGS_AT: usize = 0x2c;
        const COUNT: usize = 5;
        let mut dat = vec![0u8; RECORD_BYTES * 2];
        for (index, (strings, cost)) in [
            ([".", "", ".", ".", "."], 255u16),
            (
                [
                    "Rabbit Ins. I",
                    "",
                    "rabbit instinct I",
                    "rabbit instincts I",
                    "HP+2% AGI+5 Attack+10\nCost:2",
                ],
                2,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let record = &mut dat[index * RECORD_BYTES..(index + 1) * RECORD_BYTES];
            record[..4].copy_from_slice(&u32::from(BASE_ITEM_ID + index as u16).to_le_bytes());
            record[COST_OFFSET..COST_OFFSET + 2].copy_from_slice(&cost.to_le_bytes());
            record[STRINGS_AT..STRINGS_AT + 4].copy_from_slice(&(COUNT as u32).to_le_bytes());
            let mut offset = 4 + COUNT * 8;
            for (slot, text) in strings.iter().enumerate() {
                let meta = STRINGS_AT + 4 + slot * 8;
                record[meta..meta + 4].copy_from_slice(&(offset as u32).to_le_bytes());
                let at = STRINGS_AT + offset;
                record[at..at + 4].copy_from_slice(&1u32.to_le_bytes());
                record[at + 28..at + 28 + text.len()].copy_from_slice(text.as_bytes());
                offset += 28 + (text.len() / 4 + 1) * 4;
            }
            record[RECORD_BYTES - 1] = crate::client_profile::ITEM_BLOCK_TRAILER;
        }
        for byte in &mut dat {
            *byte = byte.rotate_left(ITEM_BYTE_SHIFT);
        }
        dat
    }

    #[test]
    fn a_record_gives_its_name_panel_text_and_cost() {
        let instincts = parse_instincts(&synthetic_dat());
        assert_eq!(instincts.len(), 1);
        let rabbit = &instincts[0];
        assert_eq!(
            (rabbit.value, rabbit.name.as_str(), rabbit.cost),
            (1, "Rabbit Ins. I", 2)
        );
        assert_eq!(
            rabbit.panel_text(),
            "Rabbit instinct I\nHP+2% AGI+5 Attack+10\nCost:2"
        );
    }

    #[test]
    fn the_install_records_read_the_rabbit_costs() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let instincts = open_instincts(&root).expect("instinct records");
        let rabbit: Vec<_> = instincts
            .iter()
            .filter(|instinct| (3..6).contains(&instinct.value))
            .map(|instinct| (instinct.name.as_str(), instinct.cost))
            .collect();
        assert_eq!(
            rabbit,
            [
                ("Rabbit Ins. I", 2),
                ("Rabbit Ins. II", 4),
                ("Rabbit Ins. III", 6)
            ]
        );
    }
}
