use super::*;

/// s2c 0x111 GP_SERV_COMMAND_ROE_ACTIVELOG: the whole Records of Eminence
/// log. The body is 64 little-endian u32 words, one per log slot. A word is
/// an objective id in bits 0-11 and its progress count in bits 12-31.
/// vendor/server/src/map/packets/s2c/0x111_roe_activelog.h declares the same
/// `record_t records[64]`, and docs/vanabout-row-unlock-research-20261202.md
/// records the pinned client reading slot k at packet offset `4 + 4k`.
///
/// Each packet replaces the whole log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoeActiveLog {
    pub words: [u32; Self::SLOTS],
}

impl RoeActiveLog {
    pub const SLOTS: usize = 64;
    pub(crate) const SIZE: usize = Self::SLOTS * 4;
    const ID_MASK: u32 = 0xFFF;
    const COUNT_SHIFT: u32 = 12;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let mut words = [0u32; Self::SLOTS];
        for (slot, word) in words.iter_mut().enumerate() {
            let o = slot * 4;
            *word = u32::from_le_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]);
        }
        Ok(Self { words })
    }

    /// The objective id of `word`. Zero is an empty slot.
    pub const fn record_id(word: u32) -> u16 {
        (word & Self::ID_MASK) as u16
    }

    /// The progress count of `word`.
    pub const fn count(word: u32) -> u32 {
        word >> Self::COUNT_SHIFT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_word_splits_into_a_12_bit_id_and_a_20_bit_count() {
        let mut body = vec![0u8; RoeActiveLog::SIZE];
        body[43 * 4..43 * 4 + 4].copy_from_slice(&(2987u32 | (1 << 12)).to_le_bytes());
        body[62 * 4..62 * 4 + 4].copy_from_slice(&3106u32.to_le_bytes());
        body[63 * 4..63 * 4 + 4].copy_from_slice(&(0xFFFu32 | (0xF_FFFF << 12)).to_le_bytes());
        let log = RoeActiveLog::decode(&body).unwrap();
        assert_eq!(RoeActiveLog::record_id(log.words[43]), 2987);
        assert_eq!(RoeActiveLog::count(log.words[43]), 1);
        assert_eq!(RoeActiveLog::record_id(log.words[62]), 3106);
        assert_eq!(RoeActiveLog::count(log.words[62]), 0);
        assert_eq!(RoeActiveLog::record_id(log.words[63]), 0xFFF);
        assert_eq!(RoeActiveLog::count(log.words[63]), 0xF_FFFF);
        assert_eq!(log.words[0], 0);
    }

    #[test]
    fn a_short_body_is_rejected() {
        assert!(matches!(
            RoeActiveLog::decode(&[0; 255]),
            Err(DecodeError::Truncated(256, 255))
        ));
    }
}
