//! Source-qualified current-job fields, separate from CLISTATUS.

use crate::decode::DecodeError;

/// Qualifies the LOGIN field extent only; callers own identity and lifecycle admission.
pub fn login_jobs(body: &[u8]) -> Result<[u8; 2], DecodeError> {
    require(body, 180)?;
    Ok([body[176], body[179]])
}

/// Requires the complete original handler span without changing the shorter legacy decoder.
pub fn job_info_jobs(body: &[u8]) -> Result<[u8; 2], DecodeError> {
    require(body, 128)?;
    Ok([body[4], body[7]])
}

fn require(body: &[u8], length: usize) -> Result<(), DecodeError> {
    if body.len() < length {
        Err(DecodeError::Truncated(length, body.len()))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_pair_sources_have_distinct_completeness_gates() {
        let mut login = [0; 180];
        login[176] = 16;
        login[179] = 1;
        for length in 0..180 {
            assert!(login_jobs(&login[..length]).is_err());
        }
        assert_eq!(login_jobs(&login).unwrap(), [16, 1]);
        let mut job = [0; 128];
        job[4] = 1;
        job[7] = 16;
        for length in 0..128 {
            assert!(job_info_jobs(&job[..length]).is_err());
        }
        assert_eq!(job_info_jobs(&job).unwrap(), [1, 16]);
    }
}
