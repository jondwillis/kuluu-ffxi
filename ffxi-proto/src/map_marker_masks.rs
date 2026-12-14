//! Map marker registration masks: s2c 0x063 MISCDATA type 6.
//!
//! The reference copies 64 bytes from packet offset 8 into its mask block and
//! tests one bit for each marker it draws (docs/event-map-query-observations.md,
//! R8 and R9). Offsets here count from the sub-packet body, 4 below the packet.

use crate::decode::DecodeError;

/// The s2c 0x063 type that carries the registration masks.
pub const MISC_TYPE_MARKER_MASKS: u16 = 6;

/// Dwords in the mask block.
pub const MASK_WORDS: usize = 16;

const MASKS_AT: usize = 4;
const MASKS_END: usize = MASKS_AT + MASK_WORDS * 4;

/// The mask block as sent, one dword per 32 registration bits.
pub fn decode(body: &[u8]) -> Result<Option<[u32; MASK_WORDS]>, DecodeError> {
    if body.len() < 2 || u16::from_le_bytes([body[0], body[1]]) != MISC_TYPE_MARKER_MASKS {
        return Ok(None);
    }
    if body.len() < MASKS_END {
        return Err(DecodeError::Truncated(MASKS_END, body.len()));
    }
    let mut words = [0u32; MASK_WORDS];
    for (i, word) in words.iter_mut().enumerate() {
        let at = MASKS_AT + i * 4;
        *word = u32::from_le_bytes([body[at], body[at + 1], body[at + 2], body[at + 3]]);
    }
    Ok(Some(words))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_word_is_the_home_point_mask() {
        let mut body = [0u8; MASKS_END];
        body[0] = 6;
        body[MASKS_AT..MASKS_AT + 4].copy_from_slice(&0x13u32.to_le_bytes());
        body[MASKS_AT + 0x30] = 1;
        let words = decode(&body).unwrap().unwrap();
        assert_eq!(words[0], 0x13);
        assert_eq!(words[12], 1);
    }

    #[test]
    fn other_types_are_not_masks_and_short_bodies_are_errors() {
        assert_eq!(decode(&[7, 0, 0, 0]).unwrap(), None);
        assert!(decode(&[6, 0, 0, 0]).is_err());
    }
}
