//! Merit and Job Point balances: s2c 0x063 MISCDATA types 2 and 5.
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
