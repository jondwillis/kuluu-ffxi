//! Names the `+` key puts in the name field. The syllables are Kuluu's own;
//! the reference's generator is not copied.

const ONSETS: &[&str] = &[
    "b", "d", "f", "g", "h", "k", "l", "m", "n", "p", "r", "s", "t", "v", "z", "br", "dr", "kr",
    "sh", "th",
];
const VOWELS: &[&str] = &["a", "e", "i", "o", "u", "a", "e", "ia", "ae"];
const CODAS: &[&str] = &["", "", "", "l", "n", "r", "s", "th"];

/// A name of two or three syllables, capitalised. The help line warns that
/// names over eight letters are truncated, so it never is.
pub(in super::super) fn random_name(seed: u64) -> String {
    let mut state = seed | 1;
    let mut pick = |table: &[&'static str]| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        table[(state >> 32) as usize % table.len()]
    };
    let mut name = String::new();
    loop {
        let syllable = format!("{}{}", pick(ONSETS), pick(VOWELS));
        if name.len() + syllable.len() > 7 {
            break;
        }
        name.push_str(&syllable);
        if name.len() >= 6 {
            break;
        }
    }
    let coda = pick(CODAS);
    if name.len() + coda.len() <= 8 {
        name.push_str(coda);
    }
    name[..1].make_ascii_uppercase();
    name
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::launcher_ui::char_create::name_entry;

    #[test]
    fn a_random_name_is_one_the_name_field_keeps_whole() {
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..500_u64 {
            let name = random_name(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            assert!((3..=8).contains(&name.len()), "{name}");
            assert_eq!(name_entry(&name), name);
            seen.insert(name);
        }
        assert!(seen.len() > 400);
    }
}
