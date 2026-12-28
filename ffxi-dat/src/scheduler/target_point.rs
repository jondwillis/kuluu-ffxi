//! Stage 0x7A, which holds the routine's actor at a point of the target
//! (docs/routine-stage-7a-point-hold-static-implement-d433-w301-20261227.json).

use super::StageKind;

pub(super) const TARGET_POINT_HOLD_OPCODE: u8 = 0x7A;
pub(super) const TARGET_POINT_HOLD_PAYLOAD_LEN: usize = POINT_OFFSET + 4;
const OFFSET_OFFSET: usize = 0x10;
const POINT_OFFSET: usize = 0x20;

/// The operands of a target point hold. The offset keeps its authored bits, so [`StageKind`]
/// stays `Eq`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TargetPoint {
    /// The skeleton reference of the target.
    pub reference: u32,
    offset: [u32; 3],
}

impl TargetPoint {
    pub fn new(reference: u32, offset: [f32; 3]) -> Self {
        Self {
            reference,
            offset: offset.map(f32::to_bits),
        }
    }

    /// The offset from the reference in FFXI axes. It turns with the target's yaw.
    pub fn offset(self) -> [f32; 3] {
        self.offset.map(f32::from_bits)
    }
}

impl StageKind {
    /// The kind with the operands of its record, for a target point hold.
    pub(super) fn with_target_point(self, record: &[u8]) -> Self {
        let operand = |at: usize| {
            record
                .get(at..at + 4)
                .and_then(|bytes| bytes.try_into().ok())
                .map_or(0, u32::from_le_bytes)
        };
        match self {
            Self::TargetPointHold(_) => Self::TargetPointHold(TargetPoint {
                reference: operand(POINT_OFFSET),
                offset: [0, 4, 8].map(|axis| operand(OFFSET_OFFSET + axis)),
            }),
            kind => kind,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::{Scheduler, NO_STAGE_ID, SCHEDULER_HEADER_LEN};

    fn parse(words: u8, reference: u32, offset: [f32; 3]) -> crate::scheduler::TimedStage {
        let mut stage = vec![0u8; usize::from(words) * 4];
        stage[0] = TARGET_POINT_HOLD_OPCODE;
        stage[1] = words;
        stage[4..6].copy_from_slice(&6i16.to_le_bytes());
        stage[6..8].copy_from_slice(&98i16.to_le_bytes());
        for (axis, value) in offset.into_iter().enumerate() {
            let at = OFFSET_OFFSET + axis * 4;
            stage[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        if let Some(point) = stage.get_mut(POINT_OFFSET..POINT_OFFSET + 4) {
            point.copy_from_slice(&reference.to_le_bytes());
        }
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(stage);
        body.extend([0, 1, 0, 0]);
        Scheduler::parse(*b"ft00", &body)
            .expect("the routine parses")
            .stages[0]
    }

    #[test]
    fn the_stage_parses_to_its_point_and_offset() {
        let timed = parse(12, 2, [1.0, 1.2, 0.0]);
        let point = TargetPoint::new(2, [1.0, 1.2, 0.0]);
        assert_eq!(timed.stage.kind, StageKind::TargetPointHold(point));
        assert_eq!(point.offset(), [1.0, 1.2, 0.0]);
        assert_eq!(
            (timed.stage.delay_frames, timed.stage.duration_frames),
            (6, 98)
        );
        assert_eq!(timed.stage.id, NO_STAGE_ID);
    }

    #[test]
    fn a_record_without_its_point_is_unknown() {
        assert_eq!(parse(8, 0, [0.0; 3]).stage.kind, StageKind::Unknown);
    }
}
