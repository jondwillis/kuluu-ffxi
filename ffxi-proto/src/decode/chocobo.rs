//! s2c 0x073 CHOCOBO_TOTEBOARD and 0x074 CHOCOBO_LIST, the replies to c2s
//! 0x09B CHOCOBO_RACE_REQ.
//!
//! Field positions are body offsets (packet offset less the 4-byte header),
//! from vendor/server/src/map/packets/s2c/0x073_chocobo_toteboard.h,
//! 0x074_chocobo_list.h and ChocoboParam in 0x069_chocobo_racing.h. The pinned
//! client's handlers agree (Bead kuluu-next-f6s0.27.8.1).

use super::DecodeError;

/// Quinella pair odds in order 1-2..1-8, 2-3..2-8, ..., 7-8.
pub const TOTEBOARD_PAIRS: usize = 28;
pub const RACE_ENTRANTS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChocoboToteboard {
    pub race_number: u32,
    pub grade: u16,
    pub odds: [u16; TOTEBOARD_PAIRS],
}

impl ChocoboToteboard {
    const IDENT: usize = 4;
    const ODDS: usize = 12;
    const SIZE: usize = Self::ODDS + TOTEBOARD_PAIRS * 2;
    const RACE_NUMBER_BITS: u32 = 18;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let ident = u32_at(body, Self::IDENT);
        Ok(Self {
            race_number: ident & ((1 << Self::RACE_NUMBER_BITS) - 1),
            grade: (ident >> Self::RACE_NUMBER_BITS) as u16,
            odds: std::array::from_fn(|i| {
                let at = Self::ODDS + i * 2;
                u16::from_le_bytes([body[at], body[at + 1]])
            }),
        })
    }
}

/// One racecard entrant; the bit positions are the server's `ChocoboParam`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChocoboEntrantStats {
    pub order: u8,
    /// STR, END, DSC and RCP ranks, 0..=7.
    pub ranks: [u8; 4],
    pub abilities: [u8; 2],
    pub temperament: u8,
    pub weather: u8,
    pub gender: u8,
    pub color: u8,
    pub size: u8,
}

impl ChocoboEntrantStats {
    const SIZE: usize = 12;
    const RANKS: usize = 4;
    const RANK_SHIFT: u8 = 5;
    const BITS: usize = 8;

    fn read(record: &[u8]) -> Self {
        let bits = u32_at(record, Self::BITS);
        let field = |shift: u32, width: u32| ((bits >> shift) & ((1 << width) - 1)) as u8;
        Self {
            order: record[0] & 0x0F,
            ranks: std::array::from_fn(|i| record[Self::RANKS + i] >> Self::RANK_SHIFT),
            abilities: [field(9, 4), field(13, 4)],
            temperament: field(17, 3),
            weather: field(20, 4),
            gender: field(24, 1),
            color: field(25, 3),
            size: field(28, 3),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChocoboList {
    /// Mode 1: a new race; the client clears the card.
    Race { params: [u32; 2] },
    /// Mode 2: entrant records from `start`.
    Stats {
        start: usize,
        entrants: Vec<ChocoboEntrantStats>,
    },
    /// Mode 3: entrant names from `start`.
    Names { start: usize, names: Vec<String> },
    /// Mode 4: the exchange is complete.
    End,
}

impl ChocoboList {
    const MODE: usize = 12;
    const START: usize = 13;
    const PAYLOAD: usize = 16;
    const NAME_STRIDE: usize = 20;
    const NAME_PADDING: usize = 4;
    const SIZE: usize = 176;

    pub fn decode(body: &[u8]) -> Result<Self, DecodeError> {
        if body.len() < Self::SIZE {
            return Err(DecodeError::Truncated(Self::SIZE, body.len()));
        }
        let start = usize::from(body[Self::START]);
        let room = RACE_ENTRANTS.saturating_sub(start);
        Ok(match body[Self::MODE] {
            1 => Self::Race {
                params: [u32_at(body, Self::PAYLOAD), u32_at(body, Self::PAYLOAD + 4)],
            },
            2 => Self::Stats {
                start,
                entrants: body[Self::PAYLOAD..]
                    .as_chunks::<{ ChocoboEntrantStats::SIZE }>()
                    .0
                    .iter()
                    .take(room)
                    .map(|record| ChocoboEntrantStats::read(record))
                    .collect(),
            },
            3 => Self::Names {
                start,
                names: body[Self::PAYLOAD..]
                    .as_chunks::<{ Self::NAME_STRIDE }>()
                    .0
                    .iter()
                    .take(room)
                    .map(|record| {
                        let raw = &record[Self::NAME_PADDING..];
                        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                        String::from_utf8_lossy(&raw[..end]).into_owned()
                    })
                    .collect(),
            },
            4 => Self::End,
            mode => return Err(DecodeError::UnknownDiscriminant(mode)),
        })
    }
}

fn u32_at(body: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([body[at], body[at + 1], body[at + 2], body[at + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// The `chocobet-odds-0x073` synthetic fixture, body only.
    const BOARD: &str = "000000002a000400000000009600c700c800f401e703e803d007b70bb80b6f1770170f2778005401dc0594116500ca002f019401f9015e02c30228038d035704ae08050d";

    #[test]
    fn toteboard_reads_race_grade_and_pair_odds() {
        let board = ChocoboToteboard::decode(&hex(BOARD)).unwrap();
        assert_eq!((board.race_number, board.grade), (42, 1));
        assert_eq!(&board.odds[..4], &[150, 199, 200, 500]);
        assert_eq!(board.odds[27], 3333);
    }

    #[test]
    fn list_modes_read_stats_and_names() {
        let mut body = vec![0u8; 176];
        body[12] = 2;
        body[16] = 0x03;
        body[20..24].copy_from_slice(&[0x20, 0x40, 0x60, 0x00]);
        // Gender bit 24, color 5 at bits 25..28, weather 2 at bits 20..24.
        body[24..28].copy_from_slice(&((1u32 << 24) | (5 << 25) | (2 << 20)).to_le_bytes());
        let ChocoboList::Stats { start, entrants } = ChocoboList::decode(&body).unwrap() else {
            panic!("stats mode");
        };
        assert_eq!((start, entrants.len()), (0, RACE_ENTRANTS));
        let first = entrants[0];
        assert_eq!(first.order, 3);
        assert_eq!(first.ranks, [1, 2, 3, 0]);
        assert_eq!((first.gender, first.color, first.weather), (1, 5, 2));

        let mut body = vec![0u8; 176];
        body[12] = 3;
        body[20..26].copy_from_slice(b"Probe1");
        let ChocoboList::Names { names, .. } = ChocoboList::decode(&body).unwrap() else {
            panic!("names mode");
        };
        assert_eq!(names[0], "Probe1");
        assert_eq!(names.len(), RACE_ENTRANTS);
    }
}
