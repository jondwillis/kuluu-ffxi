//! The stages that set a value of the routine's actor
//! (docs/charts/effects-stages-and-commands-ignored.md, "Body stages").

use super::StageKind;

const AUTO_RUN_STARTS_OPCODE: u8 = 0x9A;
const VALUE_OFFSET: usize = 8;

/// One value that a routine sets on its actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyStage {
    /// 0x9A - while `off`, a model load and a return from hiding start no auto-run generator.
    /// Generators that run already go on.
    AutoRunStarts { off: bool },
}

impl BodyStage {
    fn parse(opcode: u8, record: &[u8]) -> Option<Self> {
        let value = record.get(VALUE_OFFSET..VALUE_OFFSET + 4)?;
        let value = u32::from_le_bytes(value.try_into().ok()?);
        match opcode {
            AUTO_RUN_STARTS_OPCODE => Some(Self::AutoRunStarts {
                off: value & 1 != 0,
            }),
            _ => None,
        }
    }
}

impl StageKind {
    /// The kind with the operands that its whole record holds.
    pub(super) fn with_record(self, opcode: u8, record: &[u8]) -> Self {
        match self.with_target_point(record).with_weapon_trace(record) {
            Self::Unknown => BodyStage::parse(opcode, record).map_or(Self::Unknown, Self::Body),
            kind => kind,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::{Scheduler, SCHEDULER_HEADER_LEN};

    fn kind(opcode: u8, words: u8, value: u32) -> StageKind {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[opcode, words, 0, 0, 0, 0, 0, 0]);
        if words > 2 {
            body.extend_from_slice(&value.to_le_bytes());
        }
        Scheduler::parse(*b"init", &body).unwrap().stages[0]
            .stage
            .kind
    }

    #[test]
    fn stage_0x9a_reads_the_low_bit_of_its_value() {
        for (value, off) in [(0, false), (1, true), (2, false)] {
            assert_eq!(
                kind(AUTO_RUN_STARTS_OPCODE, 3, value),
                StageKind::Body(BodyStage::AutoRunStarts { off })
            );
        }
    }

    #[test]
    fn a_body_stage_without_its_value_stays_unknown() {
        assert_eq!(kind(AUTO_RUN_STARTS_OPCODE, 2, 0), StageKind::Unknown);
    }
}
