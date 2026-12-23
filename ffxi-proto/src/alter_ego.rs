//! Alter ego points: s2c 0x08E and the c2s 0x0C1 and 0x0C2 bodies.
//!
//! Offsets count from the start of the sub-packet body, which excludes the
//! 4-byte header. The layouts are in
//! docs/trust-ascension-spend-research-20261202.md, "Wire contracts".

use serde::{Deserialize, Serialize};

use crate::decode::DecodeError;

/// Category ids the two arrays of s2c 0x08E cover, 0 to 31.
pub const CATEGORY_SLOTS: usize = 32;

const POINTS: usize = 0;
/// The u16 the reference stores and never reads.
const UNKNOWN: usize = 2;
const UPGRADES: usize = 4;
const COSTS: usize = UPGRADES + CATEGORY_SLOTS;
const POINTS_BYTES: usize = COSTS + CATEGORY_SLOTS * 2;
/// The c2s 0x0C1 body: the category id and two bytes the reference leaves
/// unwritten. Kuluu sends zeros there.
pub const SPEND_BODY_BYTES: usize = 4;

/// The whole table of s2c 0x08E; each packet replaces it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlterEgoPoints {
    pub points: u16,
    pub unknown: u16,
    /// Current level by category id.
    pub upgrades: [u8; CATEGORY_SLOTS],
    /// Next-level cost by category id.
    pub costs: [u16; CATEGORY_SLOTS],
}

impl AlterEgoPoints {
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < POINTS_BYTES {
            return Err(DecodeError::Truncated(POINTS_BYTES, body.len()));
        }
        let word = |at: usize| u16::from_le_bytes([body[at], body[at + 1]]);
        let mut upgrades = [0; CATEGORY_SLOTS];
        upgrades.copy_from_slice(&body[UPGRADES..COSTS]);
        Ok(Self {
            points: word(POINTS),
            unknown: word(UNKNOWN),
            upgrades,
            costs: std::array::from_fn(|id| word(COSTS + id * 2)),
        })
    }
}

/// The body of c2s 0x0C1: spend alter ego points on one category.
pub fn spend_body(category: u16) -> [u8; SPEND_BODY_BYTES] {
    let [low, high] = category.to_le_bytes();
    [low, high, 0, 0]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The synthetic provider fixture `trust-ascension-points-0x08e`.
    fn fixture() -> Vec<u8> {
        let mut body = vec![0; POINTS_BYTES];
        body[POINTS..POINTS + 2].copy_from_slice(&50u16.to_le_bytes());
        for (id, level) in [(8usize, 3u8), (9, 60), (10, 1), (17, 5)] {
            body[UPGRADES + id] = level;
        }
        for (id, cost) in [(8usize, 4u16), (10, 2), (17, 6), (18, 75)] {
            body[COSTS + id * 2..COSTS + id * 2 + 2].copy_from_slice(&cost.to_le_bytes());
        }
        body
    }

    #[test]
    fn points_decode_the_balance_levels_and_costs() {
        let body = fixture();
        assert_eq!(body.len(), 100);
        let points = AlterEgoPoints::decode(&body).unwrap();
        assert_eq!(points.points, 50);
        assert_eq!(points.upgrades[8], 3);
        assert_eq!(points.upgrades[9], 60);
        assert_eq!(points.upgrades[17], 5);
        assert_eq!(points.costs[8], 4);
        assert_eq!(points.costs[18], 75);
        assert_eq!(points.costs[31], 0);
        assert!(AlterEgoPoints::decode(&body[..POINTS_BYTES - 1]).is_err());
    }

    #[test]
    fn spend_body_carries_the_category_and_zero_padding() {
        assert_eq!(spend_body(8), [8, 0, 0, 0]);
    }
}
