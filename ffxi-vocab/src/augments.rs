//! Standard augment ids and the lines the item description shows for them.
//!
//! The id numbering is the wire contract of the item's augment words
//! (vendor/server/sql/augments.sql, "the IDs follow the packet"). The line
//! text and the value rule were observed on the reference only for ids 1, 9
//! and 23 (Bronze Cap, '!additem 12448 1 1 10 9 15 23 3' shows
//! `HP+11 MP+16 Accuracy+4`: the stored value adds to the id's base). The
//! other listed ids follow the same rule and have no reference observation.
//! An id outside the table yields no line.

/// One stat a table id changes: its label, the base amount at stored value 0
/// and the suffix after the number.
struct Stat {
    label: &'static str,
    base: i16,
    suffix: &'static str,
}

const fn stat(label: &'static str, base: i16) -> Stat {
    Stat {
        label,
        base,
        suffix: "",
    }
}

const fn pct(label: &'static str, base: i16) -> Stat {
    Stat {
        label,
        base,
        suffix: "%",
    }
}

/// The stats of augment `id`; combined ids list each part in display order.
fn stats(id: u16) -> Vec<Stat> {
    const HP_MP: [i16; 4] = [1, 33, 65, 97];
    match id {
        1..=4 => vec![stat("HP", HP_MP[(id - 1) as usize])],
        5..=8 => vec![stat("HP", -HP_MP[(id - 5) as usize])],
        9..=12 => vec![stat("MP", HP_MP[(id - 9) as usize])],
        13..=16 => vec![stat("MP", -HP_MP[(id - 13) as usize])],
        17 => vec![stat("HP", 1), stat("MP", 1)],
        18 => vec![stat("HP", 33), stat("MP", 33)],
        19 => vec![stat("HP", 1), stat("MP", -1)],
        20 => vec![stat("HP", 33), stat("MP", -33)],
        21 => vec![stat("HP", -1), stat("MP", 1)],
        22 => vec![stat("HP", -33), stat("MP", 33)],
        23 | 24 => vec![stat("Accuracy", sign(id, 23))],
        25 | 26 => vec![stat("Attack", sign(id, 25))],
        27 | 28 => vec![stat("Rng.Acc.", sign(id, 27))],
        29 | 30 => vec![stat("Rng.Atk.", sign(id, 29))],
        31 | 32 => vec![stat("Evasion", sign(id, 31))],
        33 | 34 => vec![stat("DEF", sign(id, 33))],
        35 | 36 => vec![stat("Mag.Acc.", sign(id, 35))],
        37 | 38 => vec![stat("Mag.Evasion", sign(id, 37))],
        39 | 40 => vec![stat("Enmity", sign(id, 39))],
        41 => vec![pct("Crit.hit rate", 1)],
        42 => vec![pct("Enemy crit. hit rate", -1)],
        51 => vec![stat("HP recovered while healing", 1)],
        52 => vec![stat("MP recovered while healing", 1)],
        53 => vec![pct("Spell interruption rate", -1)],
        54 => vec![pct("Phys. dmg. taken", -1)],
        55 => vec![pct("Magic dmg. taken", -1)],
        56 => vec![pct("Breath dmg. taken", -1)],
        57 => vec![pct("Magic crit. hit rate", 1)],
        58 => vec![stat("Mag.Def.Bns.", -1)],
        62 => vec![stat("Accuracy", 33)],
        63 => vec![stat("Rng.Acc.", 33)],
        64 => vec![stat("Mag.Acc.", 33)],
        65 => vec![stat("Attack", 33)],
        66 => vec![stat("Rng.Atk.", 33)],
        _ => Vec::new(),
    }
}

/// Plus ids come first of each pair, minus ids second.
fn sign(id: u16, plus_id: u16) -> i16 {
    if id == plus_id {
        1
    } else {
        -1
    }
}

/// The text of one augment word (id in the low 11 bits, value in the high 5),
/// or `None` for an empty word or an id outside the table.
pub fn word_text(word: u16) -> Option<String> {
    let id = word & 0x7FF;
    let value = (word >> 11) as i16;
    let parts: Vec<String> = stats(id)
        .into_iter()
        .map(|s| {
            let amount = s.base + value * s.base.signum();
            format!("{}{:+}{}", s.label, amount, s.suffix)
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The description line for an item's augment words: each text in slot
/// order, joined by one space. `None` when no word has a known text.
pub fn description_line(words: &[u16]) -> Option<String> {
    let texts: Vec<String> = words.iter().filter_map(|w| word_text(*w)).collect();
    (!texts.is_empty()).then(|| texts.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(id: u16, value: u16) -> u16 {
        (value << 11) | id
    }

    #[test]
    fn bronze_cap_fixture_reads_as_observed() {
        let words = [word(1, 10), word(9, 15), word(23, 3), 0, 0];
        assert_eq!(word_text(words[0]).as_deref(), Some("HP+11"));
        assert_eq!(word_text(words[1]).as_deref(), Some("MP+16"));
        assert_eq!(word_text(words[2]).as_deref(), Some("Accuracy+4"));
        assert_eq!(
            description_line(&words).as_deref(),
            Some("HP+11 MP+16 Accuracy+4")
        );
    }

    #[test]
    fn negative_percent_and_combined_ids_follow_the_value_rule() {
        assert_eq!(word_text(word(24, 2)).as_deref(), Some("Accuracy-3"));
        assert_eq!(word_text(word(41, 1)).as_deref(), Some("Crit.hit rate+2%"));
        assert_eq!(word_text(word(19, 0)).as_deref(), Some("HP+1 MP-1"));
    }

    #[test]
    fn empty_and_unknown_words_have_no_text() {
        assert_eq!(word_text(0), None);
        assert_eq!(word_text(word(2000, 3)), None);
        assert_eq!(description_line(&[0; 5]), None);
    }
}
