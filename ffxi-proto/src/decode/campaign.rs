use super::DecodeError;

/// Zones the Campaign block can name; records past it are dropped.
pub const CAMPAIGN_ZONES: usize = 26;
pub const CAMPAIGN_NATIONS: usize = 7;
/// Zone records one packet can carry.
const ZONES_PER_PACKET: usize = 13;

/// The Campaign mode of s2c 0x071 GP_SERV_COMMAND_INFLUENCE. The field use is
/// the reference client's (`docs/campaign-research-20261202.md` F1 and F4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignInfluencePacket {
    pub zone_offset: u8,
    pub allied_notes: i32,
    /// Controlled area counts, in packet order.
    pub controlled: [u8; 4],
    pub nations: [CampaignNationWord; CAMPAIGN_NATIONS],
    /// The records that land in the table, from `zone_offset` on.
    pub zones: Vec<CampaignZoneRecord>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CampaignNationWord {
    pub reconnaissance: u8,
    pub morale: u8,
    pub prosperity: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CampaignZoneRecord {
    pub battle: bool,
    pub owner: u8,
    pub fortifications: u16,
    pub fortifications_max: u16,
    pub resources: u16,
    pub resources_max: u16,
    pub heroism: u8,
    pub influence: [u8; 4],
}

impl CampaignInfluencePacket {
    const MODE_CAMPAIGN: u8 = 2;
    const ZONE_OFFSET: usize = 5;
    const ALLIED_NOTES: usize = 8;
    const CONTROLLED: usize = 12;
    const NATIONS: usize = 16;
    const ZONES: usize = 44;
    const ZONE_STRIDE: usize = 12;
    /// Highest owner code the reference draws.
    const OWNER_MAX: u32 = 4;

    /// `Ok(None)` for another mode of the same opcode.
    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        match body.first() {
            Some(&Self::MODE_CAMPAIGN) => {}
            Some(_) => return Ok(None),
            None => return Err(DecodeError::Truncated(Self::ZONES, 0)),
        }
        if body.len() < Self::ZONES {
            return Err(DecodeError::Truncated(Self::ZONES, body.len()));
        }
        let word = |o: usize| u32::from_le_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]);
        let zone_offset = body[Self::ZONE_OFFSET];
        let count = CAMPAIGN_ZONES
            .saturating_sub(usize::from(zone_offset))
            .min(ZONES_PER_PACKET);
        let need = Self::ZONES + count * Self::ZONE_STRIDE;
        if body.len() < need {
            return Err(DecodeError::Truncated(need, body.len()));
        }
        let controlled = word(Self::CONTROLLED);
        let zones = (0..count)
            .map(|i| {
                let at = Self::ZONES + i * Self::ZONE_STRIDE;
                let (first, limits) = (word(at), word(at + 8));
                CampaignZoneRecord {
                    battle: first & 1 != 0,
                    owner: ((first >> 1) & 7).min(Self::OWNER_MAX) as u8,
                    fortifications: ((first >> 4) & 0x3FF) as u16,
                    resources: ((first >> 14) & 0x3FF) as u16,
                    heroism: (first >> 25) as u8,
                    influence: word(at + 4).to_le_bytes(),
                    fortifications_max: (limits & 0x3FF) as u16,
                    resources_max: ((limits >> 10) & 0x3FF) as u16,
                }
            })
            .collect();
        Ok(Some(Self {
            zone_offset,
            allied_notes: word(Self::ALLIED_NOTES) as i32,
            controlled: std::array::from_fn(|i| ((controlled >> (5 * i)) & 0x1F) as u8),
            nations: std::array::from_fn(|i| {
                let nation = word(Self::NATIONS + 4 * i);
                CampaignNationWord {
                    reconnaissance: (nation & 0xF) as u8,
                    morale: ((nation >> 18) & 0x7F) as u8,
                    prosperity: (nation >> 25) as u8,
                }
            }),
            zones,
        }))
    }

    /// The last part of a table: the reference refreshes its panels on it.
    pub fn completes_table(&self) -> bool {
        usize::from(self.zone_offset) + ZONES_PER_PACKET >= CAMPAIGN_ZONES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: usize = 200;

    fn body(zone_offset: u8) -> Vec<u8> {
        let mut b = vec![0u8; BODY];
        b[0] = 2;
        b[5] = zone_offset;
        b[8..12].copy_from_slice(&123_456i32.to_le_bytes());
        let controlled: u32 = 1 | (2 << 5) | (3 << 10) | (31 << 15);
        b[12..16].copy_from_slice(&controlled.to_le_bytes());
        let nation: u32 = 9 | (101 << 18) | (77 << 25);
        b[16 + 4 * 6..20 + 4 * 6].copy_from_slice(&nation.to_le_bytes());
        let first: u32 = 1 | (7 << 1) | (1000 << 4) | (999 << 14) | (100 << 25);
        b[44..48].copy_from_slice(&first.to_le_bytes());
        b[48..52].copy_from_slice(&[10, 20, 30, 250]);
        let limits: u32 = 512 | (640 << 10);
        b[52..56].copy_from_slice(&limits.to_le_bytes());
        b
    }

    #[test]
    fn each_bit_range_decodes() {
        let p = CampaignInfluencePacket::decode(&body(0)).unwrap().unwrap();
        assert_eq!(p.allied_notes, 123_456);
        assert_eq!(p.controlled, [1, 2, 3, 31]);
        assert_eq!(
            p.nations[6],
            CampaignNationWord {
                reconnaissance: 9,
                morale: 101,
                prosperity: 77
            }
        );
        assert_eq!(
            p.zones[0],
            CampaignZoneRecord {
                battle: true,
                owner: 4,
                fortifications: 1000,
                fortifications_max: 512,
                resources: 999,
                resources_max: 640,
                heroism: 100,
                influence: [10, 20, 30, 250],
            }
        );
    }

    #[test]
    fn parts_and_header_only_packets_size_the_record_list() {
        let part = |offset| {
            CampaignInfluencePacket::decode(&body(offset))
                .unwrap()
                .unwrap()
        };
        assert_eq!(
            (part(0).zones.len(), part(0).completes_table()),
            (13, false)
        );
        assert_eq!(
            (part(13).zones.len(), part(13).completes_table()),
            (13, true)
        );
        let header = CampaignInfluencePacket::decode(&body(26)[..44])
            .unwrap()
            .unwrap();
        assert!(header.zones.is_empty() && header.completes_table());
        assert_eq!(part(20).zones.len(), 6);
    }

    #[test]
    fn other_modes_and_short_bodies_are_not_campaign_data() {
        let mut other = body(0);
        other[0] = 3;
        assert!(matches!(CampaignInfluencePacket::decode(&other), Ok(None)));
        assert!(CampaignInfluencePacket::decode(&body(0)[..100]).is_err());
        assert!(CampaignInfluencePacket::decode(&[]).is_err());
    }
}
