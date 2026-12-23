/// Strongholds the Besieged block describes, in packet order.
pub const BESIEGED_STRONGHOLDS: usize = 3;

/// The Besieged block of s2c 0x05E. The bit layout is the reference client's
/// (`docs/besieged-research-20261202.md` F1 and F2), which differs from LSB's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BesiegedRegionInfo {
    /// Al Zahbi's standing orders.
    pub al_zahbi_orders: u8,
    /// Index of the marker that holds the Astral Candescence, 1 to 4.
    pub astral_candescence: u8,
    pub strongholds: [BesiegedStronghold; BESIEGED_STRONGHOLDS],
    pub imperial_standing: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BesiegedStronghold {
    /// Level shown on the overview page.
    pub overview_level: u8,
    pub overview_orders: u8,
    pub orders: u8,
    pub forces: u8,
    pub level: u8,
    /// The two counts of the stronghold page, in packet order.
    pub counts: [u8; 2],
}

impl BesiegedRegionInfo {
    const GATE: usize = 0x98;
    const OVERVIEW: usize = 0x9C;
    const STRONGHOLDS: usize = 0xA0;
    const STANDING: usize = 0xAC;
    pub const END: usize = Self::STANDING + 4;

    /// `None` when the server marks the data unavailable, or the body is short.
    pub fn decode(body: &[u8]) -> Option<Self> {
        if body.len() < Self::END {
            return None;
        }
        let word = |o: usize| u32::from_le_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]);
        if word(Self::GATE) == 0 {
            return None;
        }
        let overview = word(Self::OVERVIEW);
        let bits =
            |value: u32, shift: u32, width: u32| ((value >> shift) & ((1 << width) - 1)) as u8;
        Some(Self {
            al_zahbi_orders: bits(overview, 2, 2),
            astral_candescence: bits(overview, 0, 2) + 1,
            strongholds: std::array::from_fn(|i| {
                let own = word(Self::STRONGHOLDS + 4 * i);
                let i = i as u32;
                BesiegedStronghold {
                    overview_level: bits(overview, 4 + 4 * i, 4),
                    overview_orders: bits(overview, 16 + 3 * i, 3),
                    orders: bits(own, 0, 3),
                    forces: bits(own, 3, 8),
                    level: bits(own, 11, 4),
                    counts: [bits(own, 15, 4), bits(own, 19, 4)],
                }
            }),
            imperial_standing: word(Self::STANDING),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(gate: u32) -> [u8; BesiegedRegionInfo::END] {
        let mut b = [0; BesiegedRegionInfo::END];
        b[0x98..0x9C].copy_from_slice(&gate.to_le_bytes());
        // Candescence 2, Al Zahbi orders 1, levels 5/7/12, orders 1/2/3.
        let overview: u32 =
            1 | (1 << 2) | (5 << 4) | (7 << 8) | (12 << 12) | (1 << 16) | (2 << 19) | (3 << 22);
        b[0x9C..0xA0].copy_from_slice(&overview.to_le_bytes());
        let arrapago: u32 = 5 | (201 << 3) | (9 << 11) | (13 << 15) | (6 << 19);
        b[0xA8..0xAC].copy_from_slice(&arrapago.to_le_bytes());
        b[0xAC..0xB0].copy_from_slice(&98_765u32.to_le_bytes());
        b
    }

    #[test]
    fn client_bit_layout_decodes() {
        let info = BesiegedRegionInfo::decode(&body(1)).unwrap();
        assert_eq!(info.al_zahbi_orders, 1);
        assert_eq!(info.astral_candescence, 2);
        assert_eq!(info.strongholds.map(|s| s.overview_level), [5, 7, 12]);
        assert_eq!(info.strongholds.map(|s| s.overview_orders), [1, 2, 3]);
        assert_eq!(
            info.strongholds[2],
            BesiegedStronghold {
                overview_level: 12,
                overview_orders: 3,
                orders: 5,
                forces: 201,
                level: 9,
                counts: [13, 6],
            }
        );
        assert_eq!(info.imperial_standing, 98_765);
    }

    #[test]
    fn a_zero_gate_is_unavailable() {
        assert_eq!(BesiegedRegionInfo::decode(&body(0)), None);
        assert_eq!(BesiegedRegionInfo::decode(&body(1)[..0xAF]), None);
    }
}
