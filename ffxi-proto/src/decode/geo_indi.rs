//! The Geomancer Indi aura byte that s2c 0x037 and 0x00D carry for a character.
//!
//! FFXiMain.dll 30261102_0 reads the byte at packet offset 0x58 in the 0x037 handler
//! (VA 0x1009D8E9) and at packet offset 0x42 in the 0x00D handler (VA 0x1009AA11). The 0x00D
//! read sits inside the SendFlg 0x04 block. Both pass the same fields to one actor setter
//! (VA 0x1009AD20). Body offsets below exclude the four-byte subpacket header.

/// The Indi aura state of one character: which element, which size, and whether it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GeoIndi {
    /// The aura element in the low nibble. 0..=7 are the ally auras fire, ice, wind, earth,
    /// thunder, water, light and dark; 8..=15 are the same elements for enemies.
    pub element: u8,
    /// The aura size, 0..=3. Indi-Fury sends 1; Widened Compass sends 2.
    pub size: u8,
    /// Whether the aura shows. The reference starts and stops the aura on this bit alone.
    pub active: bool,
}

impl GeoIndi {
    /// Body offset of the byte in a 0x037 CHAR_STATUS.
    pub const CHAR_STATUS_OFFSET: usize = 0x54;
    /// Body offset of the byte in a 0x00D CHAR_PC, inside the SendFlg 0x04 block.
    pub const CHAR_PC_OFFSET: usize = 0x3E;

    const ELEMENT_MASK: u8 = 0x0F;
    const SIZE_SHIFT: u32 = 4;
    const SIZE_MASK: u8 = 0x03;
    const ACTIVE_BIT: u8 = 1 << 6;

    /// Splits the packed byte into its three fields.
    pub fn from_byte(byte: u8) -> Self {
        Self {
            element: byte & Self::ELEMENT_MASK,
            size: (byte >> Self::SIZE_SHIFT) & Self::SIZE_MASK,
            active: byte & Self::ACTIVE_BIT != 0,
        }
    }

    /// The aura of a 0x037 body, or `None` when the body stops short of the byte.
    pub fn from_char_status(body: &[u8]) -> Option<Self> {
        body.get(Self::CHAR_STATUS_OFFSET)
            .copied()
            .map(Self::from_byte)
    }

    /// The aura of a 0x00D body, or `None` when the body stops short of the byte. The caller
    /// checks the SendFlg 0x04 bit: without it the byte is not part of the update.
    pub fn from_char_pc(body: &[u8]) -> Option<Self> {
        body.get(Self::CHAR_PC_OFFSET).copied().map(Self::from_byte)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_byte_packs_element_size_and_the_active_bit() {
        // Indi-Fury: fire (0), size 1, active.
        assert_eq!(
            GeoIndi::from_byte(0x50),
            GeoIndi {
                element: 0,
                size: 1,
                active: true
            }
        );
        // Bit 7 is not part of any field.
        assert_eq!(
            GeoIndi::from_byte(0xAF),
            GeoIndi {
                element: 15,
                size: 2,
                active: false
            }
        );
    }

    #[test]
    fn each_packet_reads_its_own_offset() {
        let mut status = vec![0u8; GeoIndi::CHAR_STATUS_OFFSET + 1];
        status[GeoIndi::CHAR_STATUS_OFFSET] = 0x63;
        assert_eq!(
            GeoIndi::from_char_status(&status),
            Some(GeoIndi {
                element: 3,
                size: 2,
                active: true
            })
        );
        assert_eq!(
            GeoIndi::from_char_status(&status[..GeoIndi::CHAR_STATUS_OFFSET]),
            None
        );

        let mut pc = vec![0u8; GeoIndi::CHAR_PC_OFFSET + 1];
        pc[GeoIndi::CHAR_PC_OFFSET] = 0x41;
        assert_eq!(
            GeoIndi::from_char_pc(&pc),
            Some(GeoIndi {
                element: 1,
                size: 0,
                active: true
            })
        );
        assert_eq!(GeoIndi::from_char_pc(&pc[..GeoIndi::CHAR_PC_OFFSET]), None);
    }
}
