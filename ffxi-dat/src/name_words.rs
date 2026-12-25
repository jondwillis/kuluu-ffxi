//! The word lists the random-name key of character creation draws Hume and Galka names from: flat
//! arrays of NUL-padded lowercase ASCII words
//! (docs/character-creation-pose-and-name-stage-paired-implement-084c-w221-20261224.json).

use crate::DatRoot;

pub const HUME_FEMALE_FILE_ID: u32 = 31748;
pub const HUME_MALE_FILE_ID: u32 = 31749;
pub const GALKA_ADJECTIVE_FILE_ID: u32 = 31750;
pub const GALKA_NOUN_FILE_ID: u32 = 31751;

const RECORD_LEN: usize = 16;

/// The words of one list, without its empty records.
pub fn parse(bytes: &[u8]) -> Vec<String> {
    bytes
        .as_chunks::<RECORD_LEN>()
        .0
        .iter()
        .filter_map(|record| {
            let word = record.split(|&b| b == 0).next()?;
            (!word.is_empty() && word.iter().all(u8::is_ascii_alphabetic))
                .then(|| word.iter().map(|&b| char::from(b)).collect())
        })
        .collect()
}

/// The words of `file_id`, or `None` when the install does not hold the file.
pub fn open(root: &DatRoot, file_id: u32) -> Option<Vec<String>> {
    let location = root.resolve(file_id).ok()?;
    let words = parse(&std::fs::read(location.path_under(root)).ok()?);
    (!words.is_empty()).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_is_its_nul_padded_words() {
        let mut bytes = Vec::new();
        for word in ["adal", "", "sixteenletterword"] {
            let mut record = [0_u8; RECORD_LEN];
            let taken = word.len().min(RECORD_LEN);
            record[..taken].copy_from_slice(&word.as_bytes()[..taken]);
            bytes.extend(record);
        }
        bytes.extend(b"cut");
        assert_eq!(parse(&bytes), ["adal", "sixteenletterwor"]);
    }
}
