//! Trust Ascension: s2c 0x08F and the c2s 0x0C5 and 0x0C6 bodies.
//!
//! Offsets count from the start of the sub-packet body, which excludes the
//! 4-byte header. The layouts are in docs/trust-ascension-research-20261202.md,
//! F5.

use serde::{Deserialize, Serialize};

use crate::decode::DecodeError;

/// Alter ego types: tank, melee, ranged, offensive caster, healer and support.
pub const TYPES: usize = 6;

/// Celestite slots of one type.
pub const SLOTS: usize = 10;

/// Bytes of the Owned mask; bit n stands for item [`CELESTITE_ITEM_BASE`] + n.
pub const OWNED_BYTES: usize = 32;

/// The item id of Celestite index 0; index n is this plus n.
pub const CELESTITE_ITEM_BASE: u16 = 29424;

/// Each category holds Kind[10] then Equipped[10]. Category 0 is never read;
/// type t is category t + 1.
const CATEGORY_BYTES: usize = SLOTS * 2;
const TABLE_BYTES: usize = OWNED_BYTES + CATEGORY_BYTES * (TYPES + 1);

/// The c2s 0x0C5 body: type + 1, ten Equipped ids and one pad byte.
pub const REGISTER_BODY_BYTES: usize = 12;

/// The whole table of s2c 0x08F; each packet replaces it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CelestiteTable {
    pub owned: [u8; OWNED_BYTES],
    /// Slot level by type and slot; 0 is a locked slot.
    pub kind: [[u8; SLOTS]; TYPES],
    /// Celestite index by type and slot; 0 is an empty slot.
    pub equipped: [[u8; SLOTS]; TYPES],
}

impl CelestiteTable {
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < TABLE_BYTES {
            return Err(DecodeError::Truncated(TABLE_BYTES, body.len()));
        }
        let mut table = Self::default();
        table.owned.copy_from_slice(&body[..OWNED_BYTES]);
        for kind in 0..TYPES {
            let at = OWNED_BYTES + CATEGORY_BYTES * (kind + 1);
            table.kind[kind].copy_from_slice(&body[at..at + SLOTS]);
            table.equipped[kind].copy_from_slice(&body[at + SLOTS..at + CATEGORY_BYTES]);
        }
        Ok(table)
    }
}

/// The body of c2s 0x0C5: the full slot list of one type, `kind` 0 to 5.
pub fn register_body(kind: u8, slots: [u8; SLOTS]) -> [u8; REGISTER_BODY_BYTES] {
    let mut body = [0; REGISTER_BODY_BYTES];
    body[0] = kind + 1;
    body[1..=SLOTS].copy_from_slice(&slots);
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body() -> Vec<u8> {
        vec![0; TABLE_BYTES]
    }

    #[test]
    fn a_zero_body_is_an_empty_table() {
        assert_eq!(body().len(), 172);
        let table = CelestiteTable::decode(&body()).unwrap();
        assert_eq!(table, CelestiteTable::default());
        assert!(CelestiteTable::decode(&body()[..TABLE_BYTES - 1]).is_err());
    }

    /// The synthetic provider fixture `trust-ascension-equipment-0x08f-probe`:
    /// the u16 values 1 to 86, so each byte names its own offset.
    #[test]
    fn the_offset_probe_places_every_category_and_skips_category_0() {
        let probe: Vec<u8> = (1..=86u16).flat_map(u16::to_le_bytes).collect();
        let table = CelestiteTable::decode(&probe).unwrap();
        assert_eq!(table.owned[..4], [1, 0, 2, 0]);
        assert_eq!(table.kind[0], [27, 0, 28, 0, 29, 0, 30, 0, 31, 0]);
        assert_eq!(table.equipped[0], [32, 0, 33, 0, 34, 0, 35, 0, 36, 0]);
        assert_eq!(table.equipped[5], [82, 0, 83, 0, 84, 0, 85, 0, 86, 0]);
    }

    /// Fields of the synthetic provider fixture
    /// `trust-ascension-equipment-0x08f-slots`; category 0 holds a sentinel.
    #[test]
    fn category_0_bytes_reach_no_type() {
        let mut body = body();
        body[..2].copy_from_slice(&[0xfe, 0x1f]);
        body[32..52].fill(0x63);
        body[52] = 1;
        body[62] = 1;
        let table = CelestiteTable::decode(&body).unwrap();
        assert_eq!(table.owned[..2], [0xfe, 0x1f]);
        assert_eq!(table.kind[0], [1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(table.equipped[0], [1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert!(table.kind[1..].iter().flatten().all(|&v| v == 0));
    }

    /// The reference's recorded pick
    /// (docs/lock-bundle-ak76-c2s-paired-observations-20261204-w10.json, T1).
    #[test]
    fn register_body_carries_the_type_and_the_whole_list() {
        assert_eq!(
            register_body(0, [4, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            [1, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
    }
}
