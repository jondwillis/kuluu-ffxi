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

/// s2c 0x110 GP_SERV_COMMAND_UNITY body: the Records of Eminence
/// currency totals. Server contract: vendor/server/src/map/packets/s2c/
/// 0x110_unity.h. Reference observation: docs/roe-data-sources-20261215.md
/// section 2 (handler layout at packet offsets 0x04, 0x08, 0x0A, 0x0C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoeCurrencies {
    /// Sparks of Eminence, bits 0-23 of the first word.
    pub sparks: u32,
    pub deeds: u16,
    pub plaudits: u16,
    /// Unity shared daily index (byte 0 of the trailing 8 bytes).
    pub unity_daily_index: u8,
    /// Unity leader weekly index (byte 1 of the trailing 8 bytes).
    pub unity_weekly_index: u8,
}

impl RoeCurrencies {
    pub(crate) const SIZE: usize = 16;
    const SPARKS_MASK: u32 = 0x00FF_FFFF;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        Ok(Self {
            sparks: u32::from_le_bytes([body[0], body[1], body[2], body[3]]) & Self::SPARKS_MASK,
            deeds: u16::from_le_bytes([body[4], body[5]]),
            plaudits: u16::from_le_bytes([body[6], body[7]]),
            unity_daily_index: body[8],
            unity_weekly_index: body[9],
        })
    }
}

/// s2c 0x112 GP_SERV_COMMAND_ROE_LOG body: one 128-byte page of the
/// completed-objective bit set. Four pages make 512 bytes; objective `N` is
/// bit `N & 7` of byte `N >> 3`. Server contract: vendor/server/src/map/packets/
/// s2c/0x112_roe_log.h. Reference observation: docs/roe-data-sources-20261215.md
/// section 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoeCompletedPage {
    pub page: u16,
    pub bits: [u8; Self::PAGE_BYTES],
}

impl RoeCompletedPage {
    pub const PAGE_BYTES: usize = 128;
    pub const PAGES: u16 = 4;
    pub(crate) const SIZE: usize = Self::PAGE_BYTES + 2;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let mut bits = [0u8; Self::PAGE_BYTES];
        bits.copy_from_slice(&body[..Self::PAGE_BYTES]);
        Ok(Self {
            page: u16::from_le_bytes([body[Self::PAGE_BYTES], body[Self::PAGE_BYTES + 1]]),
            bits,
        })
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

    #[test]
    fn currencies_split_the_packed_sparks_word() {
        let mut body = [0u8; 16];
        body[0..4].copy_from_slice(&(0xAB00_0000u32 | 12_345).to_le_bytes());
        body[4..6].copy_from_slice(&7u16.to_le_bytes());
        body[6..8].copy_from_slice(&9u16.to_le_bytes());
        body[8] = 3;
        body[9] = 5;
        body[10..16].fill(0xFF);
        let c = RoeCurrencies::decode(&body).unwrap();
        assert_eq!(
            c,
            RoeCurrencies {
                sparks: 12_345,
                deeds: 7,
                plaudits: 9,
                unity_daily_index: 3,
                unity_weekly_index: 5,
            }
        );
        assert!(matches!(
            RoeCurrencies::decode(&body[..15]),
            Err(DecodeError::Truncated(16, 15))
        ));
    }

    #[test]
    fn completed_page_carries_128_bytes_and_its_page_number() {
        let mut body = [0u8; 132];
        body[0] = 0b10;
        body[127] = 0x80;
        body[128] = 3;
        let p = RoeCompletedPage::decode(&body).unwrap();
        assert_eq!(p.page, 3);
        assert_eq!(p.bits[0], 0b10);
        assert_eq!(p.bits[127], 0x80);
        assert!(matches!(
            RoeCompletedPage::decode(&body[..129]),
            Err(DecodeError::Truncated(130, 129))
        ));
    }
}
