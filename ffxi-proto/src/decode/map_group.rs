//! s2c 0x0A0: one party or alliance member's position, the reply to c2s 0x0D2
//! (docs/alliance-map-marker-research-20261202.md, F3).

use super::DecodeError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapGroup {
    pub unique_no: u32,
    pub zone: u16,
    pub x: f32,
    /// Horizontal, as in CHAR_PC. The wire sends it after the height.
    pub y: f32,
    /// Height.
    pub z: f32,
}

impl MapGroup {
    pub const SIZE: usize = 20;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let float = |at: usize| f32::from_le_bytes(body[at..at + 4].try_into().unwrap());
        Ok(Self {
            unique_no: u32::from_le_bytes(body[0..4].try_into().unwrap()),
            zone: u16::from_le_bytes(body[4..6].try_into().unwrap()),
            x: float(8),
            z: float(12),
            y: float(16),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_member_position_decodes_with_the_height_in_the_middle() {
        let mut body = Vec::new();
        body.extend_from_slice(&0x0100_0007u32.to_le_bytes());
        body.extend_from_slice(&230u16.to_le_bytes());
        body.extend_from_slice(&[0, 0]);
        for value in [10.5f32, -2.0, 33.25] {
            body.extend_from_slice(&value.to_le_bytes());
        }
        assert_eq!(
            MapGroup::decode(&body).unwrap(),
            MapGroup {
                unique_no: 0x0100_0007,
                zone: 230,
                x: 10.5,
                y: 33.25,
                z: -2.0,
            }
        );
        assert!(matches!(
            MapGroup::decode(&body[..19]),
            Err(DecodeError::Truncated(MapGroup::SIZE, 19))
        ));
    }

    #[test]
    fn a_captured_member_position_decodes() {
        // One s2c 0x0A0 subpacket off the wire, its 4-byte header included.
        const SUBPACKET: [u8; 24] = [
            0xa0, 0x0c, 0x67, 0x00, 0x1c, 0x00, 0x00, 0x00, 0xe6, 0x00, 0x00, 0x00, 0xcd, 0xcc,
            0x2c, 0xc0, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0xa0, 0xc1,
        ];
        assert_eq!(
            MapGroup::decode(&SUBPACKET[4..]).unwrap(),
            MapGroup {
                unique_no: 28,
                zone: 230,
                x: -2.7,
                y: -20.0,
                z: 2.0,
            }
        );
    }
}
