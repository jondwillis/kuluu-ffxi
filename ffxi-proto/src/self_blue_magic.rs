//! Complete received Blue Magic selection records.

use crate::decode::DecodeError;

pub const EXTENDED_JOB_OPCODE: u16 = 0x044;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtendedJob {
    pub job: u8,
    pub table: usize,
    pub selected: [u8; 20],
}

impl ExtendedJob {
    pub fn decode(body: &[u8]) -> Result<Option<Self>, DecodeError> {
        require(body, 156)?;
        if body[1] > 1 {
            return Ok(None);
        }
        Ok(Some(Self {
            job: body[0],
            table: usize::from(body[1]),
            selected: body[4..24]
                .try_into()
                .expect("complete record contains selected fields"),
        }))
    }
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
    fn complete_record_preserves_all_slots_and_rejects_every_partial_length() {
        let mut body = [0; 160];
        body[0] = 16;
        for length in 0..156 {
            assert!(ExtendedJob::decode(&body[..length]).is_err());
        }
        for table in 0..=255u8 {
            body[1] = table;
            assert_eq!(ExtendedJob::decode(&body).unwrap().is_some(), table < 2);
        }
        body[1] = 1;
        body[4..24].copy_from_slice(&std::array::from_fn::<_, 20, _>(|slot| slot as u8));
        assert_eq!(
            ExtendedJob::decode(&body).unwrap().unwrap().selected,
            std::array::from_fn(|slot| slot as u8)
        );
        assert_eq!(
            ExtendedJob::decode(&body[..156]).unwrap(),
            ExtendedJob::decode(&body).unwrap()
        );
        for value in 0..=255u8 {
            body[4..24].fill(value);
            let decoded = ExtendedJob::decode(&body).unwrap().unwrap();
            assert_eq!(decoded.selected, [value; 20]);
            assert_eq!(decoded.table, 1);
            assert_eq!(decoded.job, 16);
        }
    }
}
