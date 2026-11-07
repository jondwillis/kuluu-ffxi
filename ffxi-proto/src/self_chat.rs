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

fn require(body: &[u8], count: usize) -> Result<(), DecodeError> {
    if body.len() < count {
        Err(DecodeError::Truncated(count, body.len()))
    } else {
        Ok(())
    }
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

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
