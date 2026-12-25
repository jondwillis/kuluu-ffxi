use super::DecodeError;

/// The coalitions s2c 0x071 ranks, in packet order.
pub const COALITIONS: usize = 6;
/// The Adoulin areas s2c 0x071 mode 3 carries, in packet order: Yahse Hunting
/// Grounds, Ceizak Battlegrounds, Foret de Hennetiel, Yorcia Weald, Morimar
/// Basalt Fields, Marjami Ravine, Kamihr Drifts and Ra'Kaznar.
pub const COLONIZATION_AREAS: usize = 8;

/// One area's word.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ColonizationArea {
    /// Colonization rate in percent.
    pub rate: u8,
    pub bivouacs: u8,
    pub bivouacs_max: u8,
}

/// The Colonization mode of s2c 0x071 GP_SERV_COMMAND_INFLUENCE, as far as
/// the reference client draws it: the coalition ranks, the area rates and
/// bivouac counts, and Bayld
/// (docs/lock-bundle-4y3c-q2-paired-observations-w75-20261204.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColonizationPacket {
    pub coalition_ranks: [u8; COALITIONS],
    pub areas: [ColonizationArea; COLONIZATION_AREAS],
    pub bayld: i32,
}

impl ColonizationPacket {
    const MODE_COLONIZATION: u8 = 3;
    const RANKS: usize = 12;
    const AREAS: usize = 20;
    const BAYLD: usize = 52;
    const END: usize = Self::BAYLD + 4;
    // An area word's fields: ColonizationRate:7, CurrentBivouacs:3, MaxBivouacs:3
    // (`colonizationzone_t`, vendor/server/src/map/packets/s2c/0x071_influence_colonization.h).
    const RATE_MASK: u32 = 0x7F;
    const BIVOUACS_SHIFT: u32 = 7;
    const MAX_BIVOUACS_SHIFT: u32 = 10;
    const BIVOUACS_MASK: u32 = 0x7;

    /// `Ok(None)` for another mode of the same opcode.
    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        match body.first() {
            Some(&Self::MODE_COLONIZATION) => {}
            Some(_) => return Ok(None),
            None => return Err(DecodeError::Truncated(Self::END, 0)),
        }
        if body.len() < Self::END {
            return Err(DecodeError::Truncated(Self::END, body.len()));
        }
        let word = |o: usize| u32::from_le_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]);
        let ranks = word(Self::RANKS);
        Ok(Some(Self {
            coalition_ranks: std::array::from_fn(|i| ((ranks >> (4 * i)) & 0xF) as u8),
            areas: std::array::from_fn(|i| {
                let area = word(Self::AREAS + 4 * i);
                ColonizationArea {
                    rate: (area & Self::RATE_MASK) as u8,
                    bivouacs: ((area >> Self::BIVOUACS_SHIFT) & Self::BIVOUACS_MASK) as u8,
                    bivouacs_max: ((area >> Self::MAX_BIVOUACS_SHIFT) & Self::BIVOUACS_MASK) as u8,
                }
            }),
            bayld: word(Self::BAYLD) as i32,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_three_carries_the_ranks_and_bayld() {
        let mut body = [0u8; 200];
        body[0] = 3;
        body[12..16].copy_from_slice(&0x0076_5432u32.to_le_bytes());
        body[52..56].copy_from_slice(&123_456i32.to_le_bytes());
        // Rate 50 with bivouacs 2 of 3, and rate 60 with 4 of 5.
        body[20..24].copy_from_slice(&3378u32.to_le_bytes());
        body[48..52].copy_from_slice(&5692u32.to_le_bytes());
        let area = |rate, bivouacs, bivouacs_max| ColonizationArea {
            rate,
            bivouacs,
            bivouacs_max,
        };
        let mut areas = [area(0, 0, 0); COLONIZATION_AREAS];
        areas[0] = area(50, 2, 3);
        areas[7] = area(60, 4, 5);
        assert_eq!(
            ColonizationPacket::decode(&body).unwrap(),
            Some(ColonizationPacket {
                coalition_ranks: [2, 3, 4, 5, 6, 7],
                areas,
                bayld: 123_456,
            })
        );
        assert!(ColonizationPacket::decode(&body[..55]).is_err());
        body[0] = 2;
        assert_eq!(ColonizationPacket::decode(&body).unwrap(), None);
    }
}
