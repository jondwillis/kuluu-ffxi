//! Unity Information values: the evaluation fields of s2c 0x061 and the
//! ranking arrays of s2c 0x063 type 7.
//!
//! Offsets are body offsets, 4 below the packet offsets recorded in
//! docs/unity-info-observations-20261213-w-res-q.json (pin 4cb22de1).

use serde::{Deserialize, Serialize};

use crate::decode::DecodeError;

/// The s2c 0x063 type that carries one ranking array.
pub const MISC_TYPE_RANKING: u16 = 7;

/// Words kept per array: the header word, then Unity 1 to 11.
pub const RANKING_WORDS: usize = 12;

/// Record key of the previous-period member counts. The current period is
/// `+1`; the points arrays are at [`KEY_POINTS_PREVIOUS`].
pub const KEY_MEMBERS_PREVIOUS: u32 = 0x100;
pub const KEY_MEMBERS_CURRENT: u32 = 0x101;
pub const KEY_POINTS_PREVIOUS: u32 = 0x200;
pub const KEY_POINTS_CURRENT: u32 = 0x201;

const UNITY_WORD: usize = 0x54;
const PARTIAL_PERSONAL: usize = 0x58;
const PERSONAL: usize = 0x5a;
const NEEDED: usize = 0x5c;
const RECORD_KEY: usize = 4;
const RECORD_WORDS: usize = 0x0c;

/// The accolade fields of s2c 0x061.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnityEvaluation {
    /// The Unity points shown in the Unity Points box.
    pub unity_points: u32,
    /// Current-period accolades divided by 1000.
    pub partial_personal: u16,
    /// Previous-period accolades divided by 1000.
    pub personal: u16,
}

impl UnityEvaluation {
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < NEEDED {
            return Err(DecodeError::Truncated(NEEDED, body.len()));
        }
        let word = u32::from_le_bytes([
            body[UNITY_WORD],
            body[UNITY_WORD + 1],
            body[UNITY_WORD + 2],
            body[UNITY_WORD + 3],
        ]);
        Ok(Self {
            unity_points: word >> 10 & 0x1ffff,
            partial_personal: u16::from_le_bytes([
                body[PARTIAL_PERSONAL],
                body[PARTIAL_PERSONAL + 1],
            ]),
            personal: u16::from_le_bytes([body[PERSONAL], body[PERSONAL + 1]]),
        })
    }
}

/// One s2c 0x063 type 7 record: its key and the header word plus the 11
/// Unity words, as sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankingRecord {
    pub key: u32,
    pub words: [u32; RANKING_WORDS],
}

impl RankingRecord {
    /// None for any other MISCDATA type or for a key that holds no array.
    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        if body.len() < 2 || u16::from_le_bytes([body[0], body[1]]) != MISC_TYPE_RANKING {
            return Ok(None);
        }
        let end = RECORD_WORDS + RANKING_WORDS * 4;
        if body.len() < end {
            return Err(DecodeError::Truncated(end, body.len()));
        }
        let key = u32::from_le_bytes([
            body[RECORD_KEY],
            body[RECORD_KEY + 1],
            body[RECORD_KEY + 2],
            body[RECORD_KEY + 3],
        ]);
        if !matches!(
            key,
            KEY_MEMBERS_PREVIOUS | KEY_MEMBERS_CURRENT | KEY_POINTS_PREVIOUS | KEY_POINTS_CURRENT
        ) {
            return Ok(None);
        }
        let mut words = [0u32; RANKING_WORDS];
        for (i, word) in words.iter_mut().enumerate() {
            let at = RECORD_WORDS + i * 4;
            *word = u32::from_le_bytes([body[at], body[at + 1], body[at + 2], body[at + 3]]);
        }
        Ok(Some(Self { key, words }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unity_points_read_as_17_bits() {
        let mut body = [0u8; 108];
        body[UNITY_WORD..UNITY_WORD + 4].copy_from_slice(&((70000u32 << 10) | 0x26).to_le_bytes());
        assert_eq!(UnityEvaluation::decode(&body).unwrap().unity_points, 70000);
    }

    #[test]
    fn evaluation_reads_the_three_fields() {
        let mut body = [0u8; 108];
        // unity_accolades 1234 with Unity 1, as observed: dword 0x134821.
        body[UNITY_WORD..UNITY_WORD + 4].copy_from_slice(&0x0013_4821u32.to_le_bytes());
        body[PARTIAL_PERSONAL] = 65;
        body[PERSONAL] = 40;
        let value = UnityEvaluation::decode(&body).unwrap();
        assert_eq!(value.unity_points, 1234);
        assert_eq!(value.partial_personal, 65);
        assert_eq!(value.personal, 40);
    }

    #[test]
    fn a_ranking_record_keeps_the_header_word_first() {
        let mut body = vec![0u8; 0x40];
        body[0] = 7;
        body[RECORD_KEY..RECORD_KEY + 4].copy_from_slice(&KEY_POINTS_CURRENT.to_le_bytes());
        for i in 0..RANKING_WORDS {
            let at = RECORD_WORDS + i * 4;
            body[at..at + 4].copy_from_slice(&(520 + i as u32).to_le_bytes());
        }
        let record = RankingRecord::decode(&body).unwrap().unwrap();
        assert_eq!(record.key, KEY_POINTS_CURRENT);
        assert_eq!(record.words[0], 520);
        assert_eq!(record.words[11], 531);
    }

    #[test]
    fn other_types_and_keys_are_not_rankings() {
        let mut body = vec![0u8; 0x40];
        body[0] = 3;
        assert_eq!(RankingRecord::decode(&body).unwrap(), None);
        body[0] = 7;
        body[RECORD_KEY] = 0x00;
        body[RECORD_KEY + 1] = 0x03;
        assert_eq!(RankingRecord::decode(&body).unwrap(), None);
    }
}
