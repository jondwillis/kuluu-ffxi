use super::DecodeError;

/// The qualified fields of a Conquest response. Other fields remain undecoded.
/// See `docs/conquest-region-november-observations.json` for the sampled values.
/// Zero ranks and unrecognized control values are preserved without interpretation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConquestResponse {
    pub ranks: [u8; 3],
    pub controls: [ConquestControl; 19],
    /// The influence summary byte of each region, uninterpreted.
    pub influence: [u8; 19],
    /// The influence share of the current zone's region, in percent: San d'Oria,
    /// Bastok, Windurst, then the beastmen. Server contract: s2c 0x05E
    /// `CurrentRegion*`, the fields whose divisor includes the beastmen.
    pub current_shares: [u8; 4],
    pub points: u32,
    pub tally_days: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConquestControl {
    Neutral,
    SanDOria,
    Bastok,
    Windurst,
    Beastmen,
    Unknown(u8),
}

impl ConquestResponse {
    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        const BODY_SIZE: usize = 176;
        const REGION_START: usize = 25;
        const REGION_STRIDE: usize = 4;
        const POINTS_OFFSET: usize = 140;
        const CURRENT_SHARE_OFFSETS: [usize; 4] = [130, 131, 132, 144];
        if body.len() < BODY_SIZE {
            return Err(DecodeError::Truncated(BODY_SIZE, body.len()));
        }
        let ranks = std::array::from_fn(|i| (body[0] >> (i * 2)) & 3);
        let controls = std::array::from_fn(|i| match body[REGION_START + i * REGION_STRIDE] {
            0 => ConquestControl::Neutral,
            1 => ConquestControl::SanDOria,
            2 => ConquestControl::Bastok,
            3 => ConquestControl::Windurst,
            4 => ConquestControl::Beastmen,
            value => ConquestControl::Unknown(value),
        });
        let influence = std::array::from_fn(|i| body[REGION_START - 1 + i * REGION_STRIDE]);
        let points = u32::from_le_bytes(body[POINTS_OFFSET..POINTS_OFFSET + 4].try_into().unwrap());
        Ok(Self {
            ranks,
            controls,
            influence,
            current_shares: CURRENT_SHARE_OFFSETS.map(|offset| body[offset]),
            points,
            tally_days: body[136],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_sampled_ranking_control_and_points() {
        let mut body = [0; 176];
        body[0] = 0b11_10_01;
        body[25] = 1;
        body[32] = 0x40;
        body[33] = 3;
        body[57] = 2;
        body[136] = 146;
        body[140..144].copy_from_slice(&12345_u32.to_le_bytes());
        let decoded = ConquestResponse::decode(&body).unwrap();
        assert_eq!(decoded.ranks, [1, 2, 3]);
        assert_eq!(decoded.controls[0], ConquestControl::SanDOria);
        assert_eq!(decoded.controls[2], ConquestControl::Windurst);
        assert_eq!(decoded.controls[8], ConquestControl::Bastok);
        assert_eq!(decoded.influence[2], 0x40);
        assert_eq!(decoded.influence[0], 0);
        assert_eq!(decoded.points, 12345);
        assert_eq!(decoded.tally_days, 146);
    }

    #[test]
    fn decodes_the_current_region_influence_shares() {
        for (nations, beastmen) in [([60, 30, 10], 0), ([10, 10, 80], 0), ([20, 30, 10], 40)] {
            let mut body = [0; 176];
            body[130..133].copy_from_slice(&nations);
            // The shares over the three nations alone, which the panel does not draw.
            body[133..136].copy_from_slice(&[1, 2, 3]);
            body[144] = beastmen;
            let decoded = ConquestResponse::decode(&body).unwrap();
            assert_eq!(
                decoded.current_shares,
                [nations[0], nations[1], nations[2], beastmen]
            );
        }
    }

    #[test]
    fn preserves_unrecognized_inputs_and_rejects_short_bodies() {
        let mut body = [0; 176];
        body[25] = 4;
        body[29] = 9;
        let decoded = ConquestResponse::decode(&body).unwrap();
        assert_eq!(decoded.ranks, [0; 3]);
        assert_eq!(decoded.controls[0], ConquestControl::Beastmen);
        assert_eq!(decoded.controls[1], ConquestControl::Unknown(9));
        assert!(matches!(
            ConquestResponse::decode(&body[..175]),
            Err(DecodeError::Truncated(176, 175))
        ));
    }
}
