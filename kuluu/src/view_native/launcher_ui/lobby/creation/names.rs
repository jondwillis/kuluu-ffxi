//! Names the `+` key puts in the name field, by race and gender. Hume and Galka names come from
//! the installed word lists. The syllables of the other races are Kuluu's own; the reference's
//! generator is not copied.

use ffxi_dat::{name_words, DatRoot};

use crate::view_native::launcher_ui::char_create::name_entry;

/// A race whose names are built from syllables: an opening, `middles` inner parts and a close.
struct Style {
    first: &'static [&'static str],
    middle: &'static [&'static str],
    middles: (usize, usize),
    last: &'static [&'static str],
}

const ELVAAN_MALE: Style = Style {
    first: &[
        "Au", "Bel", "Cha", "Dau", "Fer", "Gau", "Jou", "Mau", "Rai", "Val",
    ],
    middle: &["bel", "cor", "de", "mi", "ren", "vi", "lou"],
    middles: (0, 1),
    last: &["ant", "ard", "bert", "gnac", "lan", "mont", "riand", "teau"],
};

const ELVAAN_FEMALE: Style = Style {
    first: &[
        "Aur", "Cel", "Del", "Elo", "Ghis", "Isa", "Lau", "Mar", "Syl", "Vio",
    ],
    middle: &["a", "bel", "in", "ne", "vi", "ma"],
    middles: (0, 1),
    last: &["elle", "ette", "ienne", "ine", "ise", "lie", "aine"],
};

const TARUTARU_MALE: Style = Style {
    first: &["Ko", "Ru", "Pi", "Cha", "Zo", "Mo", "Nu", "Shu", "Wa"],
    middle: &["ru", "ki", "pa", "mo", "chu", "bu", "to"],
    middles: (1, 2),
    last: &[
        "rura", "chochi", "bibi", "koko", "lulu", "nono", "pupu", "jaja",
    ],
};

const TARUTARU_FEMALE: Style = Style {
    first: &["Mi", "Chi", "Pa", "Ri", "Ti", "Yu", "Ku", "Na"],
    middle: &["ra", "mi", "lu", "pi", "ri", "mo"],
    middles: (1, 2),
    last: &["lili", "mimi", "rere", "nana", "pipi", "roro", "chacha"],
};

const MITHRA: Style = Style {
    first: &["Sha", "Ra", "Ki", "Mee", "Nyu", "Vha", "Zha", "Pha", "Jee"],
    middle: &["ra", "li", "ma", "nu", "kee", "ro"],
    middles: (0, 1),
    last: &["ha", "mih", "pho", "ya", "hn", "kka", "ree"],
};

/// For a creation without game data, or a race number the lobby does not list.
const PLAIN: Style = Style {
    first: &["Ba", "Do", "Ha", "Ku", "Ma", "Pu", "Re", "Ti", "Va", "Zo"],
    middle: &["hu", "li", "bra", "ro", "se", "na"],
    middles: (0, 1),
    last: &["ba", "e", "ar", "in", "os", "th"],
};

/// Pairs tried before a Galka name that the field would cut falls back to [`PLAIN`].
const PAIR_TRIES: usize = 16;

/// An xorshift draw.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as usize % n
    }

    fn pick<'a, T: AsRef<str>>(&mut self, table: &'a [T]) -> &'a str {
        table[self.below(table.len())].as_ref()
    }
}

/// A capitalised name of at most the field's length for lobby race `race` (1 to 8).
pub(in super::super) fn random_name(race: u8, root: Option<&DatRoot>, seed: u64) -> String {
    name_from(race, seed, |file_id| {
        root.and_then(|root| name_words::open(root, file_id))
    })
}

fn name_from(race: u8, seed: u64, words: impl Fn(u32) -> Option<Vec<String>>) -> String {
    let mut dice = Dice(seed | 1);
    let listed = match race {
        1 => listed_name(&mut dice, &[words(name_words::HUME_MALE_FILE_ID)]),
        2 => listed_name(&mut dice, &[words(name_words::HUME_FEMALE_FILE_ID)]),
        8 => listed_name(
            &mut dice,
            &[
                words(name_words::GALKA_ADJECTIVE_FILE_ID),
                words(name_words::GALKA_NOUN_FILE_ID),
            ],
        ),
        _ => None,
    };
    listed.unwrap_or_else(|| {
        let style = match race {
            3 => &ELVAAN_MALE,
            4 => &ELVAAN_FEMALE,
            5 => &TARUTARU_MALE,
            6 => &TARUTARU_FEMALE,
            7 => &MITHRA,
            _ => &PLAIN,
        };
        built_name(&mut dice, style)
    })
}

/// One word of each list, joined and capitalised. `None` when a list is missing or no join fits
/// the name field.
fn listed_name(dice: &mut Dice, lists: &[Option<Vec<String>>]) -> Option<String> {
    (0..PAIR_TRIES).find_map(|_| {
        let mut name = String::new();
        for list in lists {
            name.push_str(dice.pick(list.as_deref()?));
        }
        if name.is_empty() || name_entry(&name) != name {
            return None;
        }
        name[..1].make_ascii_uppercase();
        Some(name)
    })
}

fn built_name(dice: &mut Dice, style: &Style) -> String {
    let (least, most) = style.middles;
    let mut name = dice.pick(style.first).to_owned();
    for _ in 0..least + dice.below(most - least + 1) {
        name.push_str(dice.pick(style.middle));
    }
    name.push_str(dice.pick(style.last));
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeds() -> impl Iterator<Item = u64> {
        (0..500_u64).map(|seed| seed.wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    fn lists(file_id: u32) -> Option<Vec<String>> {
        let words: &[&str] = match file_id {
            name_words::HUME_MALE_FILE_ID => &["adal", "borin"],
            name_words::HUME_FEMALE_FILE_ID => &["cela", "dina"],
            name_words::GALKA_ADJECTIVE_FILE_ID => &["bare", "remarkable"],
            name_words::GALKA_NOUN_FILE_ID => &["punch", "porcupine"],
            _ => return None,
        };
        Some(words.iter().map(|&word| word.to_owned()).collect())
    }

    fn drawn(race: u8) -> std::collections::BTreeSet<String> {
        seeds().map(|seed| name_from(race, seed, lists)).collect()
    }

    #[test]
    fn hume_and_galka_names_come_from_their_lists() {
        assert_eq!(
            drawn(1),
            std::collections::BTreeSet::from(["Adal", "Borin"].map(String::from))
        );
        assert_eq!(
            drawn(2),
            std::collections::BTreeSet::from(["Cela", "Dina"].map(String::from))
        );
        // "remarkableporcupine" is past the field's 15 letters.
        assert_eq!(
            drawn(8),
            std::collections::BTreeSet::from(
                ["Barepunch", "Bareporcupine", "Remarkablepunch"].map(String::from)
            )
        );
    }

    #[test]
    fn each_syllable_race_uses_its_own_table() {
        let styles = [
            (3, &ELVAAN_MALE),
            (4, &ELVAAN_FEMALE),
            (5, &TARUTARU_MALE),
            (6, &TARUTARU_FEMALE),
            (7, &MITHRA),
        ];
        for (race, style) in styles {
            for name in drawn(race) {
                assert!(
                    style.first.iter().any(|part| name.starts_with(part)),
                    "{race} {name}"
                );
                assert!(
                    style.last.iter().any(|part| name.ends_with(part)),
                    "{race} {name}"
                );
            }
        }
        for (at, (_, style)) in styles.iter().enumerate() {
            for (_, other) in &styles[at + 1..] {
                assert_ne!(style.first, other.first);
                assert_ne!(style.last, other.last);
            }
        }
    }

    #[test]
    fn every_name_is_capitalised_and_kept_whole_by_the_field() {
        for race in 0..=8 {
            for seed in seeds() {
                for name in [name_from(race, seed, lists), random_name(race, None, seed)] {
                    assert!(name.starts_with(|c: char| c.is_ascii_uppercase()), "{name}");
                    assert_eq!(name_entry(&name), name, "{race}");
                }
            }
        }
    }
}
