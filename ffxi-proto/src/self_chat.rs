//! Qualified incoming fields for the original self chat-mode getters.

use crate::decode::DecodeError;

pub const LINKSHELL_SLOT_OPCODE: u16 = 0x0e0;
pub const LINKSHELL_BYPASS_OPCODE: u16 = 0x0b4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkshellSlot {
    pub slot: u8,
    pub index: u8,
    pub container: u8,
}
impl LinkshellSlot {
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        require(body, 3)?;
        Ok(Self {
            slot: body[0],
            index: body[1],
            container: body[2],
        })
    }
}

pub fn linkshell_bypass(body: &[u8]) -> Result<u16, DecodeError> {
    require(body, 15)?;
    Ok(u16::from_le_bytes([body[12], body[13]]))
}

pub fn unity_affiliation(body: &[u8]) -> Result<u8, DecodeError> {
    require(body, 108)?;
    Ok(body[84] & 31)
}

/// Unity chat preference word of s2c 0x061. Nonzero shows the Unity name bright.
pub fn unity_chat_preference(body: &[u8]) -> Result<u32, DecodeError> {
    require(body, 108)?;
    Ok(u32::from_le_bytes([
        body[0x5c], body[0x5d], body[0x5e], body[0x5f],
    ]))
}

fn require(body: &[u8], count: usize) -> Result<(), DecodeError> {
    if body.len() < count {
        Err(DecodeError::Truncated(count, body.len()))
    } else {
        Ok(())
    }
}

/// The group colour of a Linkshell item: red, green and blue levels from 0 to
/// 15, one per nibble of the little-endian word at item data 6..8.
pub fn linkshell_colour_levels(extdata: &[u8; 24]) -> [u8; 3] {
    let colour = u16::from_le_bytes([extdata[6], extdata[7]]);
    [0, 4, 8].map(|shift| (colour >> shift & 0xF) as u8)
}

/// The original self-item name alphabet differs from the existing server-derived check-name codec.
/// Malformed leading-zero data remains unavailable instead of inventing the original scratch-buffer contents.
pub fn linkshell_item_name(extdata: &[u8; 24]) -> Option<String> {
    let packed = &extdata[9..];
    if packed[0] == 0 {
        return None;
    }
    let mut name = String::new();
    for index in 0..20 {
        let bit = index * 6;
        let byte = bit / 8;
        let shift = bit % 8;
        let pair = u16::from_be_bytes([packed[byte], packed.get(byte + 1).copied().unwrap_or(0)]);
        let code = ((pair >> (10 - shift)) & 63) as u8;
        match code {
            0..=26 => name.push(char::from(code + 96)),
            27..=52 => name.push(char::from(code + 38)),
            62 => name.push(' '),
            _ => break,
        }
    }
    Some(name)
}

/// Packs a linkshell name for c2s 0x0C4 with the alphabet [`linkshell_item_name`] reads.
/// 1-bits fill the last byte; a name that ends on a byte boundary gets one 0xFC byte when it fits.
/// Observed on the reference client (pin 4cb22de, game 30261102_0): "ls", "Aprobe" and "Abcdefgh".
/// Returns `None` for an empty name, a name over 20 letters, or a character outside A-Z and a-z.
pub fn encode_linkshell_item_name(name: &str) -> Option<[u8; 15]> {
    if name.is_empty() || name.len() > 20 {
        return None;
    }
    let mut out = [0u8; 15];
    let mut bit = 0;
    for letter in name.bytes() {
        let code = match letter {
            b'a'..=b'z' => letter - 96,
            b'A'..=b'Z' => letter - 38,
            _ => return None,
        };
        for offset in 0..6 {
            out[bit / 8] |= ((code >> (5 - offset)) & 1) << (7 - bit % 8);
            bit += 1;
        }
    }
    if bit % 8 == 0 {
        if let Some(end) = out.get_mut(bit / 8) {
            *end = 0xFC;
        }
    } else {
        out[bit / 8] |= 0xFF >> (bit % 8);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Colour bytes 77 F7 and 25 A5 of the two observed pearls
    /// (docs/chat-positive-paired-observations-20261130.json fixture).
    #[test]
    fn linkshell_colour_levels_read_one_nibble_per_channel() {
        let mut bytes = [0; 24];
        bytes[6..8].copy_from_slice(&[0x77, 0xF7]);
        assert_eq!(linkshell_colour_levels(&bytes), [7, 7, 7]);
        bytes[6..8].copy_from_slice(&[0x25, 0xA5]);
        assert_eq!(linkshell_colour_levels(&bytes), [5, 2, 5]);
    }

    fn encoded(codes: &[u8]) -> [u8; 24] {
        let mut out = [0; 24];
        for (index, code) in codes.iter().copied().enumerate() {
            for offset in 0..6 {
                let bit = index * 6 + offset;
                out[9 + bit / 8] |= ((code >> (5 - offset)) & 1) << (7 - bit % 8);
            }
        }
        out
    }
    #[test]
    fn original_self_name_is_msb_first_with_space_and_original_terminators() {
        assert_eq!(
            linkshell_item_name(&encoded(&[27, 2, 62, 52, 63])),
            Some("Ab Z".into())
        );
        for stop in 53..=61 {
            assert_eq!(
                linkshell_item_name(&encoded(&[27, stop, 2])),
                Some("A".into())
            );
        }
        assert_eq!(
            linkshell_item_name(&encoded(&[27, 0, 63])),
            Some("A`".into())
        );
        assert_eq!(
            linkshell_item_name(&encoded(&[1; 20])),
            Some("a".repeat(20))
        );
        assert_eq!(linkshell_item_name(&[0; 24]), None);
    }
    #[test]
    fn name_encoder_reproduces_the_observed_packet_fields() {
        fn field(prefix: &[u8]) -> Option<[u8; 15]> {
            let mut out = [0; 15];
            out[..prefix.len()].copy_from_slice(prefix);
            Some(out)
        }
        assert_eq!(encode_linkshell_item_name("ls"), field(&[0x31, 0x3f]));
        assert_eq!(
            encode_linkshell_item_name("Aprobe"),
            field(&[0x6d, 0x04, 0x8f, 0x08, 0x5f])
        );
        assert_eq!(
            encode_linkshell_item_name("Abcdefgh"),
            field(&[0x6c, 0x20, 0xc4, 0x14, 0x61, 0xc8, 0xfc])
        );
        let longest = encode_linkshell_item_name(&"a".repeat(20)).unwrap();
        let mut extdata = [0; 24];
        extdata[9..].copy_from_slice(&longest);
        assert_eq!(linkshell_item_name(&extdata), Some("a".repeat(20)));
        for name in ["", "a1", "a b", "a_b", &"a".repeat(21)] {
            assert_eq!(encode_linkshell_item_name(name), None);
        }
        for name in ["Abcdefgh", "Aprobe", "Zz"] {
            let mut extdata = [0; 24];
            extdata[9..].copy_from_slice(&encode_linkshell_item_name(name).unwrap());
            assert_eq!(linkshell_item_name(&extdata).as_deref(), Some(name));
        }
    }
    #[test]
    fn packet_sources_distinguish_empty_fields_from_truncation() {
        assert!(LinkshellSlot::decode(&[1, 0]).is_err());
        assert_eq!(
            LinkshellSlot::decode(&[2, 0, 4]).unwrap(),
            LinkshellSlot {
                slot: 2,
                index: 0,
                container: 4
            }
        );
        assert!(linkshell_bypass(&[0; 14]).is_err());
        assert_eq!(linkshell_bypass(&[0; 15]).unwrap(), 0);
        assert!(unity_affiliation(&[0; 107]).is_err());
        let mut body = [0; 108];
        body[84] = 0xe7;
        assert_eq!(unity_affiliation(&body).unwrap(), 7);
        assert!(unity_chat_preference(&[0; 107]).is_err());
        assert_eq!(unity_chat_preference(&body).unwrap(), 0);
        body[0x5c] = 1;
        body[0x5f] = 2;
        assert_eq!(unity_chat_preference(&body).unwrap(), 0x0200_0001);
    }
}
