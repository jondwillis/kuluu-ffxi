//! Merit and Job Point balances: s2c 0x063 MISCDATA types 2 and 5. Merit
//! levels: s2c 0x08C. Merit Raise and Lower: c2s 0x0BE. Job point levels:
//! s2c 0x08D. Job point spend: c2s 0x0BF.
//!
//! Offsets count from the start of the sub-packet body, which excludes the
//! 4-byte header. The layouts are the server's packet definitions; the
//! values the reference shows for them are in
//! docs/merit-spend-observations-20261122.json.

use serde::{Deserialize, Serialize};

use crate::decode::DecodeError;

/// s2c 0x063 type that carries the Limit Point and Merit Point balances.
pub const MISC_TYPE_MERITS: u16 = 2;
/// s2c 0x063 type that carries the Job Point balances.
pub const MISC_TYPE_JOB_POINTS: u16 = 5;

/// Job slots in the Job Point block, index 0 unused.
pub const JOB_SLOTS: usize = 24;

const LIMIT_POINTS: usize = 4;
const MERIT_WORD: usize = 6;
/// The reference's 0x063 type 2 carried 0x201E with EXP mode and 0xE01E with
/// Limit Points mode: bits 15 and 14 follow the mode.
const LIMIT_MODE_BIT: u16 = 0x8000;
/// Set with experience at the level cap, and with Limit Points mode
/// (vendor/server/src/map/packets/s2c/0x063_miscdata_merits.cpp).
const EXP_CAPPED_BIT: u16 = 0x4000;
/// Set at main job level 75 with the Limit Breaker key item.
const CAN_USE_MERIT_BIT: u16 = 0x2000;
/// Bits 23 to 28 of the first 32-bit word, which are these bits of the merit
/// word (docs/blue-set-capacity-cost-observations.json, `optional_adjustment`).
const BLUE_POINTS_SHIFT: u32 = 7;
const BLUE_POINTS_MASK: u16 = 0x3f;
const MAX_MERITS: usize = 8;
const MERITS_BYTES: usize = 9;
const ACCESS: usize = 4;
const JOBS: usize = 8;
const JOB_BYTES: usize = 6;
const JOB_POINTS_BYTES: usize = JOBS + JOB_SLOTS * JOB_BYTES;

/// The balances of s2c 0x063 type 2.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeritBalances {
    pub limit_points: u16,
    pub merit_points: u8,
    pub max_merit_points: u8,
    /// True while Limit Points are earned in place of experience points.
    pub limit_mode: bool,
    /// Experience is at the level cap, or Limit Points mode is on.
    pub exp_capped: bool,
    pub can_use_merit: bool,
    /// Points added to the Blue Magic set-point maximum.
    pub blue_magic_points: u8,
}

impl MeritBalances {
    /// None for any other MISCDATA type.
    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        if body.len() < 2 || u16::from_le_bytes([body[0], body[1]]) != MISC_TYPE_MERITS {
            return Ok(None);
        }
        if body.len() < MERITS_BYTES {
            return Err(DecodeError::Truncated(MERITS_BYTES, body.len()));
        }
        let word = u16::from_le_bytes([body[MERIT_WORD], body[MERIT_WORD + 1]]);
        Ok(Some(Self {
            limit_points: u16::from_le_bytes([body[LIMIT_POINTS], body[LIMIT_POINTS + 1]]),
            merit_points: (word & 0x7f) as u8,
            max_merit_points: body[MAX_MERITS],
            limit_mode: word & LIMIT_MODE_BIT != 0,
            exp_capped: word & EXP_CAPPED_BIT != 0,
            can_use_merit: word & CAN_USE_MERIT_BIT != 0,
            blue_magic_points: ((word >> BLUE_POINTS_SHIFT) & BLUE_POINTS_MASK) as u8,
        }))
    }
}

/// One job's balances.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobPointBalance {
    pub capacity_points: u16,
    pub job_points: u16,
    pub spent: u16,
}

/// The balances of s2c 0x063 type 5, indexed by job id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobPointBalances {
    pub access: bool,
    pub jobs: [JobPointBalance; JOB_SLOTS],
}

impl JobPointBalances {
    /// None for any other MISCDATA type.
    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        if body.len() < 2 || u16::from_le_bytes([body[0], body[1]]) != MISC_TYPE_JOB_POINTS {
            return Ok(None);
        }
        if body.len() < JOB_POINTS_BYTES {
            return Err(DecodeError::Truncated(JOB_POINTS_BYTES, body.len()));
        }
        let mut jobs = [JobPointBalance::default(); JOB_SLOTS];
        for (slot, job) in jobs.iter_mut().enumerate() {
            let at = JOBS + slot * JOB_BYTES;
            let word = |i: usize| u16::from_le_bytes([body[at + i], body[at + i + 1]]);
            *job = JobPointBalance {
                capacity_points: word(0),
                job_points: word(2),
                spent: word(4),
            };
        }
        Ok(Some(Self {
            access: body[ACCESS] != 0,
            jobs,
        }))
    }

    pub fn job(&self, job_id: u8) -> Option<&JobPointBalance> {
        self.jobs.get(usize::from(job_id)).filter(|_| job_id != 0)
    }
}

const JOB_POINT_SLOTS: usize = 64;
const JOB_POINT_SLOT_BYTES: usize = 4;
const JOB_POINT_SPEND_BYTES: usize = 4;
const JOB_POINT_NEXT_BITS: u16 = 10;

/// One category of s2c 0x08D: its id (`job << 5 | category`), the cost of its
/// next level, and its level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobPointEntry {
    pub id: u16,
    pub next_cost: u16,
    pub level: u8,
}

impl JobPointEntry {
    /// The body of s2c 0x08D: 64 slots of u16 id and u16 holding the next cost
    /// in the low 10 bits and the level above them. Empty slots have id 0.
    pub fn decode_list(body: &[u8]) -> Result<Vec<Self>, DecodeError> {
        let want = JOB_POINT_SLOTS * JOB_POINT_SLOT_BYTES;
        if body.len() < want {
            return Err(DecodeError::Truncated(want, body.len()));
        }
        Ok(body[..want]
            .as_chunks::<JOB_POINT_SLOT_BYTES>()
            .0
            .iter()
            .filter_map(|&[id_low, id_high, low, high]| {
                let id = u16::from_le_bytes([id_low, id_high]);
                let word = u16::from_le_bytes([low, high]);
                (id != 0).then_some(Self {
                    id,
                    next_cost: word & ((1 << JOB_POINT_NEXT_BITS) - 1),
                    level: (word >> JOB_POINT_NEXT_BITS) as u8,
                })
            })
            .collect())
    }
}

/// The body of c2s 0x0BF: the category id as u16 and two zero bytes.
pub fn job_point_spend_body(id: u16) -> [u8; JOB_POINT_SPEND_BYTES] {
    let [low, high] = id.to_le_bytes();
    [low, high, 0, 0]
}

const MERIT_COUNT: usize = 0;
const MERIT_ENTRIES: usize = 4;
const MERIT_ENTRY_BYTES: usize = 4;
const MERIT_SPEND_BYTES: usize = 8;
const MERIT_SPEND_KIND: u8 = 0x03;
const MERIT_MODE_KIND: u8 = 0x02;

/// One merit of s2c 0x08C: its id, the cost of its next level, and its level.
///
/// The reference received the whole list in several packets at zone-in, and
/// one packet with only the changed merit after each Raise or Lower
/// (docs/merit-spend-packets-20261214.md).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeritEntry {
    pub id: u16,
    pub next_cost: u8,
    pub level: u8,
}

impl MeritEntry {
    /// The body of s2c 0x08C: u16 count, two pad bytes, then `count` entries
    /// of [u16 id][u8 next cost][u8 level].
    pub fn decode_list(body: &[u8]) -> Result<Vec<Self>, DecodeError> {
        if body.len() < MERIT_ENTRIES {
            return Err(DecodeError::Truncated(MERIT_ENTRIES, body.len()));
        }
        let count = usize::from(u16::from_le_bytes([
            body[MERIT_COUNT],
            body[MERIT_COUNT + 1],
        ]));
        let need = MERIT_ENTRIES + count * MERIT_ENTRY_BYTES;
        if body.len() < need {
            return Err(DecodeError::Truncated(need, body.len()));
        }
        Ok(body[MERIT_ENTRIES..need]
            .as_chunks::<MERIT_ENTRY_BYTES>()
            .0
            .iter()
            .map(|entry| Self {
                id: u16::from_le_bytes([entry[0], entry[1]]),
                next_cost: entry[2],
                level: entry[3],
            })
            .collect())
    }
}

/// The body of c2s 0x0BE for one merit Raise or Lower. The reference sent
/// 0x03, 1 for Raise or 0 for Lower, the merit id halved as u16, and four
/// zero bytes (Max HP, id 0x0040, sends 0x0020).
pub fn merit_spend_body(merit_id: u16, raise: bool) -> [u8; MERIT_SPEND_BYTES] {
    let mut body = [0u8; MERIT_SPEND_BYTES];
    body[0] = MERIT_SPEND_KIND;
    body[1] = u8::from(raise);
    body[2..4].copy_from_slice(&(merit_id / 2).to_le_bytes());
    body
}

/// The body of c2s 0x0BE for the Mode Switch rows. The reference sent
/// `02 00` for EXP and `02 01` for Limit Points, then six zero bytes.
pub fn merit_mode_body(limit: bool) -> [u8; MERIT_SPEND_BYTES] {
    let mut body = [0u8; MERIT_SPEND_BYTES];
    body[0] = MERIT_MODE_KIND;
    body[1] = u8::from(limit);
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 0x08C the reference received after Raise Max HP:
    /// `8c08d100 01000000 40000201 00000000`.
    #[test]
    fn merit_list_reads_the_changed_entry() {
        let body = [1, 0, 0, 0, 0x40, 0, 2, 1, 0, 0, 0, 0];
        assert_eq!(
            MeritEntry::decode_list(&body).unwrap(),
            vec![MeritEntry {
                id: 0x40,
                next_cost: 2,
                level: 1
            }]
        );
        assert!(MeritEntry::decode_list(&[2, 0, 0, 0, 0x40, 0, 2, 1]).is_err());
    }

    /// Raise Max MP sent `03 01 2100 00000000`; Lower Max HP `03 00 2000 00000000`.
    #[test]
    fn merit_spend_matches_the_reference_bytes() {
        assert_eq!(merit_spend_body(0x42, true), [3, 1, 0x21, 0, 0, 0, 0, 0]);
        assert_eq!(merit_spend_body(0x40, false), [3, 0, 0x20, 0, 0, 0, 0, 0]);
    }

    /// Switching to EXP sent `be069f00 02000000 00000000`, to Limit Points
    /// `be06b100 02010000 00000000`; the 0x063 answers carried 0x201E and 0xE01E.
    #[test]
    fn merit_mode_matches_the_reference_bytes() {
        assert_eq!(merit_mode_body(false), [2, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(merit_mode_body(true), [2, 1, 0, 0, 0, 0, 0, 0]);
        let mut body = [0u8; 12];
        body[0] = 2;
        body[6..8].copy_from_slice(&0xE01Eu16.to_le_bytes());
        body[8] = 30;
        assert!(MeritBalances::decode(&body).unwrap().unwrap().limit_mode);
        body[6..8].copy_from_slice(&0x201Eu16.to_le_bytes());
        let exp = MeritBalances::decode(&body).unwrap().unwrap();
        assert!(!exp.limit_mode);
        assert_eq!(exp.merit_points, 30);
    }

    /// The words the paired runs read
    /// (docs/status-gates-and-job-line-colour-paired-implement-1462-w38-20261222.json).
    #[test]
    fn merit_word_carries_the_cap_and_access_bits_apart() {
        for (word, exp_capped, can_use_merit) in [
            (0x001Eu16, false, false),
            (0x201E, false, true),
            (0x401E, true, false),
            (0x601E, true, true),
            (0xE01E, true, true),
        ] {
            let mut body = [0u8; 12];
            body[0] = 2;
            body[6..8].copy_from_slice(&word.to_le_bytes());
            let merit = MeritBalances::decode(&body).unwrap().unwrap();
            assert_eq!(merit.exp_capped, exp_capped, "{word:#06x}");
            assert_eq!(merit.can_use_merit, can_use_merit, "{word:#06x}");
        }
    }

    #[test]
    fn merits_read_limit_points_balance_and_cap() {
        let mut body = [0u8; 12];
        body[0] = 2;
        body[4..6].copy_from_slice(&1234u16.to_le_bytes());
        body[6..8].copy_from_slice(&30u16.to_le_bytes());
        body[8] = 30;
        let merits = MeritBalances::decode(&body).unwrap().unwrap();
        assert_eq!(merits.limit_points, 1234);
        assert_eq!(merits.merit_points, 30);
        assert_eq!(merits.max_merit_points, 30);
    }

    #[test]
    fn merits_read_the_blue_magic_point_bonus_from_its_six_bits() {
        for (word, points) in [(0x001Eu16, 0), (0x009E, 1), (0x1F9E, 63), (0xE07F, 0)] {
            let mut body = [0u8; 12];
            body[0] = 2;
            body[6..8].copy_from_slice(&word.to_le_bytes());
            let merit = MeritBalances::decode(&body).unwrap().unwrap();
            assert_eq!(merit.blue_magic_points, points, "{word:#06x}");
        }
    }

    #[test]
    fn other_types_and_short_bodies_are_not_merits() {
        assert_eq!(MeritBalances::decode(&[7, 0, 0, 0]).unwrap(), None);
        assert!(MeritBalances::decode(&[2, 0, 0, 0]).is_err());
    }

    #[test]
    fn job_points_index_by_job_and_skip_slot_zero() {
        let mut body = vec![0u8; JOB_POINTS_BYTES + 4];
        body[0] = 5;
        body[ACCESS] = 1;
        let at = JOBS + 6 * JOB_BYTES;
        body[at..at + 2].copy_from_slice(&300u16.to_le_bytes());
        body[at + 2..at + 4].copy_from_slice(&29u16.to_le_bytes());
        body[at + 4..at + 6].copy_from_slice(&1u16.to_le_bytes());
        let points = JobPointBalances::decode(&body).unwrap().unwrap();
        assert!(points.access);
        let job = points.job(6).unwrap();
        assert_eq!(
            (job.capacity_points, job.job_points, job.spent),
            (300, 29, 1)
        );
        assert!(points.job(0).is_none());
        assert!(JobPointBalances::decode(&body[..20]).is_err());
    }

    #[test]
    fn job_point_levels_skip_empty_slots() {
        let mut body = vec![0u8; 256];
        body[4..8].copy_from_slice(&[0x20, 0x00, 0x02, 0x04]);
        assert_eq!(
            JobPointEntry::decode_list(&body).unwrap(),
            vec![JobPointEntry {
                id: 32,
                next_cost: 2,
                level: 1
            }]
        );
        assert!(JobPointEntry::decode_list(&body[..100]).is_err());
        assert_eq!(job_point_spend_body(32), [0x20, 0, 0, 0]);
    }
}
