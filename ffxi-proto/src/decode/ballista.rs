use super::DecodeError;

/// s2c 0x0E6 GP_SERV_COMMAND_BALLISTA, read from the body after the 4-byte
/// header. The wire contract is recorded in kuluu-next-f6s0.27.2.3 notes.
#[derive(Debug, Clone, PartialEq)]
pub enum BallistaPacket {
    /// Mode 1: two words the reference stores and never shows.
    Mode1 { a: u32, b: u32 },
    /// Mode 2: the match scoreboard values the reference keeps on the player.
    Scoreboard(BallistaScoreboard),
    /// Mode 3: the Scout answer.
    Scout(BallistaScout),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BallistaScoreboard {
    pub petra_count: i32,
    pub score: [i32; 3],
    /// Entry 0 is kept as 2 when the wire value is 3 or more.
    pub scoreboard: [u16; 2],
    pub match_points: [u8; 3],
    pub match_set: u8,
    pub flammes: u32,
    pub flamme_flg: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BallistaScout {
    pub rook_unique_no: u32,
    pub rook_pos: [f32; 3],
    pub distance: f32,
}

/// Sixteen compass sectors, indexed as the compass words are: N first, then
/// clockwise.
pub const COMPASS_POINTS: usize = 16;

impl BallistaScout {
    const FLAGS_MODE_OFFSET: usize = 0;
    const FLAGS_MASK: u16 = 0x3F;
    const MODE_SHIFT: u32 = 6;

    /// The Scout line names a Rook only for a nonzero unique number.
    pub fn has_rook(&self) -> bool {
        self.rook_unique_no > 0
    }

    /// Yalms as the line prints them: the raw distance scaled by 0.914 and
    /// rounded half up.
    pub fn display_distance(&self) -> i32 {
        (f64::from(self.distance) * 0.914 + 0.5) as i32
    }

    /// Sector of the bearing from `from` (server X, Z) to the Rook. +Z is
    /// sector 0, +X is 4, -Z is 8 and -X is 12. A Rook on the player's spot
    /// reads as sector 0.
    pub fn compass_index(&self, from: (f32, f32)) -> usize {
        compass_index(self.rook_pos[0] - from.0, self.rook_pos[2] - from.1)
    }
}

/// See [`BallistaScout::compass_index`].
pub fn compass_index(dx: f32, dz: f32) -> usize {
    if dx * dx + dz * dz < 1e-4 {
        return 0;
    }
    let turns = f64::from(dx).atan2(f64::from(dz)) / std::f64::consts::TAU;
    let sector = (turns * COMPASS_POINTS as f64).round() as i64;
    sector.rem_euclid(COMPASS_POINTS as i64) as usize
}

impl BallistaPacket {
    /// `Ok(None)` for a packet the reference drops: flags other than 1, or a
    /// mode other than 1, 2 or 3.
    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        let word = |o: usize| {
            body.get(o..o + 4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        };
        let float = |o: usize| word(o).map(f32::from_bits);
        let short = |o: usize| {
            body.get(o..o + 2)
                .map(|b| u16::from_le_bytes(b.try_into().unwrap()))
        };
        let head =
            short(BallistaScout::FLAGS_MODE_OFFSET).ok_or(DecodeError::Truncated(2, body.len()))?;
        if head & BallistaScout::FLAGS_MASK != 1 {
            return Ok(None);
        }
        let short_of = |size: usize| DecodeError::Truncated(size, body.len());
        Ok(match head >> BallistaScout::MODE_SHIFT {
            1 => {
                let (a, b) = word(4).zip(word(8)).ok_or_else(|| short_of(12))?;
                Some(Self::Mode1 { a, b })
            }
            2 => {
                let all = (|| {
                    let mut scoreboard = [short(20)?, short(22)?];
                    if scoreboard[0] >= 3 {
                        scoreboard[0] = 2;
                    }
                    Some(BallistaScoreboard {
                        petra_count: word(4)? as i32,
                        score: [word(8)? as i32, word(12)? as i32, word(16)? as i32],
                        scoreboard,
                        match_points: [*body.get(24)?, *body.get(25)?, *body.get(26)?],
                        match_set: *body.get(27)?,
                        flammes: word(28)?,
                        flamme_flg: word(32)? as i32,
                    })
                })();
                Some(Self::Scoreboard(all.ok_or_else(|| short_of(36))?))
            }
            3 => {
                let all = (|| {
                    Some(BallistaScout {
                        rook_unique_no: word(4)?,
                        rook_pos: [float(12)?, float(16)?, float(20)?],
                        distance: float(28)?,
                    })
                })();
                Some(Self::Scout(all.ok_or_else(|| short_of(32))?))
            }
            _ => None,
        })
    }
}

/// s2c 0x072 type 0, the values of the Ballista match HUD of zone 286, read
/// from the body after the 4-byte header
/// (docs/ballista-zone286-0x072-hud-observations-implement-084c-w362-20261225.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BallistaGaugesPacket {
    /// The blue top row.
    pub blue: BallistaGaugeRecord,
    /// The red bottom row.
    pub red: BallistaGaugeRecord,
    /// The count beside the star, 0 to 7.
    pub stars: u8,
}

/// The values of one team row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BallistaGaugeRecord {
    /// The first bar, in percent of its width.
    pub percent: u8,
    /// This team's part of the share gauge.
    pub share: u16,
    /// The second bar, as the wire carries it.
    pub second: u16,
}

impl BallistaGaugeRecord {
    const PERCENT_MASK: u32 = 0x7F;
    const SHARE_SHIFT: u32 = 7;
    const SHARE_MASK: u32 = 0x3FF;
    const SECOND_SHIFT: u32 = 17;
    const SECOND_MASK: u32 = 0x3FFF;

    fn unpack(word: u32) -> Self {
        Self {
            percent: (word & Self::PERCENT_MASK) as u8,
            share: ((word >> Self::SHARE_SHIFT) & Self::SHARE_MASK) as u16,
            second: ((word >> Self::SECOND_SHIFT) & Self::SECOND_MASK) as u16,
        }
    }
}

impl BallistaGaugesPacket {
    const SIZE: usize = 16;
    const TYPE_OFFSET: usize = 0;
    const RED_OFFSET: usize = 4;
    const BLUE_OFFSET: usize = 8;
    const FLAGS_OFFSET: usize = 12;
    const STARS_SHIFT: u32 = 1;
    const STARS_MASK: u32 = 7;

    /// `Ok(None)` for another packet type. Type 1 holds map markers, which the
    /// reference draws on no map it can open
    /// (docs/map-markers-0x072-draw-gate-static-research-survey-67d9-w18-20261205.json).
    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        let short_of = || DecodeError::Truncated(Self::SIZE, body.len());
        if *body.get(Self::TYPE_OFFSET).ok_or_else(short_of)? != 0 {
            return Ok(None);
        }
        let word = |o: usize| {
            body.get(o..o + 4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .ok_or_else(short_of)
        };
        Ok(Some(Self {
            blue: BallistaGaugeRecord::unpack(word(Self::BLUE_OFFSET)?),
            red: BallistaGaugeRecord::unpack(word(Self::RED_OFFSET)?),
            stars: ((word(Self::FLAGS_OFFSET)? >> Self::STARS_SHIFT) & Self::STARS_MASK) as u8,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(mode: u16, size: usize) -> Vec<u8> {
        let mut b = vec![0; size];
        b[..2].copy_from_slice(&(1 | mode << 6).to_le_bytes());
        b
    }

    fn scout(unique: u32, pos: [f32; 3], distance: f32) -> Vec<u8> {
        let mut b = packet(3, 32);
        assert_eq!(u16::from_le_bytes([b[0], b[1]]), 193);
        b[4..8].copy_from_slice(&unique.to_le_bytes());
        for (i, v) in pos.iter().enumerate() {
            b[12 + i * 4..16 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        b[28..32].copy_from_slice(&distance.to_le_bytes());
        b
    }

    #[test]
    fn decodes_the_rook_fixture() {
        let body = scout(1, [-60.0, 2.0, -20.0], 25.0);
        let Some(BallistaPacket::Scout(s)) = BallistaPacket::decode(&body).unwrap() else {
            panic!("scout");
        };
        assert!(s.has_rook());
        assert_eq!(s.rook_pos, [-60.0, 2.0, -20.0]);
        assert_eq!(s.distance, 25.0);
        let none = scout(0, [0.0; 3], 0.0);
        let Some(BallistaPacket::Scout(s)) = BallistaPacket::decode(&none).unwrap() else {
            panic!("scout");
        };
        assert!(!s.has_rook());
    }

    #[test]
    fn decodes_mode_one_and_the_scoreboard() {
        let mut m1 = packet(1, 12);
        m1[4..8].copy_from_slice(&7u32.to_le_bytes());
        m1[8..12].copy_from_slice(&9u32.to_le_bytes());
        assert_eq!(
            BallistaPacket::decode(&m1).unwrap(),
            Some(BallistaPacket::Mode1 { a: 7, b: 9 })
        );
        let mut m2 = packet(2, 36);
        m2[4..8].copy_from_slice(&3i32.to_le_bytes());
        m2[8..12].copy_from_slice(&10i32.to_le_bytes());
        m2[12..16].copy_from_slice(&(-4i32).to_le_bytes());
        m2[20..22].copy_from_slice(&5u16.to_le_bytes());
        m2[22..24].copy_from_slice(&1u16.to_le_bytes());
        m2[24..28].copy_from_slice(&[1, 2, 3, 4]);
        m2[28..32].copy_from_slice(&6u32.to_le_bytes());
        m2[32..36].copy_from_slice(&(-1i32).to_le_bytes());
        let Some(BallistaPacket::Scoreboard(s)) = BallistaPacket::decode(&m2).unwrap() else {
            panic!("scoreboard");
        };
        assert_eq!(s.petra_count, 3);
        assert_eq!(s.score, [10, -4, 0]);
        assert_eq!(s.scoreboard, [2, 1]);
        assert_eq!(s.match_points, [1, 2, 3]);
        assert_eq!(s.match_set, 4);
        assert_eq!((s.flammes, s.flamme_flg), (6, -1));
    }

    #[test]
    fn drops_other_flags_modes_and_short_bodies() {
        let mut b = scout(1, [0.0; 3], 1.0);
        b[..2].copy_from_slice(&192u16.to_le_bytes());
        assert_eq!(BallistaPacket::decode(&b).unwrap(), None);
        b[..2].copy_from_slice(&128u16.to_le_bytes());
        assert_eq!(BallistaPacket::decode(&b).unwrap(), None);
        assert_eq!(BallistaPacket::decode(&packet(4, 32)).unwrap(), None);
        assert!(BallistaPacket::decode(&scout(1, [0.0; 3], 1.0)[..20]).is_err());
        assert!(BallistaPacket::decode(&[1]).is_err());
    }

    #[test]
    fn distance_rounds_half_up_after_scaling() {
        let d = |distance| {
            BallistaScout {
                rook_unique_no: 1,
                rook_pos: [0.0; 3],
                distance,
            }
            .display_distance()
        };
        assert_eq!(d(25.0), 23);
        assert_eq!(d(0.0), 0);
        assert_eq!(d(1.0), 1);
        assert_eq!(d(0.5), 0);
        assert_eq!(d(100.0), 91);
    }

    #[test]
    fn compass_follows_plus_x_east_plus_z_north() {
        assert_eq!(compass_index(25.0, 0.0), 4);
        assert_eq!(compass_index(0.0, 25.0), 0);
        assert_eq!(compass_index(0.0, -25.0), 8);
        assert_eq!(compass_index(-25.0, 0.0), 12);
        assert_eq!(compass_index(1.0, 1.0), 2);
        assert_eq!(compass_index(0.0, 0.0), 0);
        assert_eq!(compass_index(0.005, 0.005), 0);
        // Sector edges sit at 11.25 degrees either side of a point.
        let at = |deg: f64| {
            let r = deg.to_radians();
            compass_index((r.sin() * 100.0) as f32, (r.cos() * 100.0) as f32)
        };
        assert_eq!(at(11.0), 0);
        assert_eq!(at(11.5), 1);
        assert_eq!(at(-11.0), 0);
        assert_eq!(at(-11.5), 15);
        assert_eq!(at(180.0), 8);
        assert_eq!(at(247.5), 11);
    }

    #[test]
    fn scout_bearing_uses_the_player_position() {
        let s = BallistaScout {
            rook_unique_no: 1,
            rook_pos: [-569.0, 0.0, -442.0],
            distance: 25.0,
        };
        assert_eq!(s.compass_index((-594.0, -442.0)), 4);
    }

    #[test]
    fn decodes_the_type_zero_gauges() {
        let mut body = [0u8; 16];
        body[4..8].copy_from_slice(&(25u32 | 300 << 7 | 16_383 << 17).to_le_bytes());
        body[8..12].copy_from_slice(&78_656_100u32.to_le_bytes());
        body[12..16].copy_from_slice(&10u32.to_le_bytes());
        let gauges = BallistaGaugesPacket::decode(&body).unwrap().unwrap();
        assert_eq!(
            gauges.blue,
            BallistaGaugeRecord {
                percent: 100,
                share: 100,
                second: 600,
            }
        );
        assert_eq!(
            gauges.red,
            BallistaGaugeRecord {
                percent: 25,
                share: 300,
                second: 16_383,
            }
        );
        assert_eq!(gauges.stars, 5);
    }

    #[test]
    fn gauges_skip_other_types_and_reject_short_bodies() {
        let mut body = [0u8; 16];
        body[0] = 1;
        assert_eq!(BallistaGaugesPacket::decode(&body).unwrap(), None);
        assert!(BallistaGaugesPacket::decode(&[0; 15]).is_err());
        assert!(BallistaGaugesPacket::decode(&[]).is_err());
    }
}
