//! The stages that set a value of the routine's actor
//! (docs/charts/effects-stages-and-commands-ignored.md, "Body stages").

use super::{SchedulerStage, StageKind};

const SCENE_SHIFT_SOURCE_OPCODE: u8 = 0x48;
const SCENE_SHIFT_TARGET_OPCODE: u8 = 0x49;
const BODY_SIZE_OPCODE: u8 = 0x99;
const AUTO_RUN_STARTS_OPCODE: u8 = 0x9A;
const MARKER_REFERENCE_OPCODE: u8 = 0x9E;
const DEATH_ROUTINE_OPCODE: u8 = 0xAC;
const LOCK_POINT_OPCODE: u8 = 0xAD;
const ANCHOR_LIFT_OPCODE: u8 = 0xB4;
const RESTING_WEAPONS_OPCODE: u8 = 0xB6;
const BODY_RACE_OPCODE: u8 = 0xB7;
const FORCED_STEPS_OPCODE: u8 = 0xBC;
const CAMERA_POINT_OPCODE: u8 = 0xBD;
const VALUE_OFFSET: usize = 8;

/// An authored float that keeps its bits, so [`StageKind`] stays `Eq`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageFloat(u32);

impl StageFloat {
    pub fn get(self) -> f32 {
        f32::from_bits(self.0)
    }
}

/// One value that a routine sets on its actor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyStage {
    /// 0x48 and 0x49 - over `duration_frames`, moves the shift of the scene picture that a fading
    /// body shows to `end`. The picture lies twice that value, in yalms, to the right and down.
    /// It acts on the target of the routine for `target`, and on its actor otherwise. An end of 0
    /// turns the picture off.
    SceneShift { target: bool, end: StageFloat },
    /// 0x9A - while `off`, a model load and a return from hiding start no auto-run generator.
    /// Generators that run already go on.
    AutoRunStarts { off: bool },
    /// 0x9E - the skeleton reference that the target arrow points at.
    MarkerReference(u8),
    /// 0xAD - the skeleton reference that a camera locked on this actor aims at.
    LockPoint(u8),
    /// 0xBD - the skeleton reference that the free camera looks at while it follows this actor.
    CameraPoint(u8),
    /// 0xB4 - for `duration_frames`, moves the name and the target arrow by yalms in DAT axes,
    /// where negative is up.
    AnchorLift(StageFloat),
    /// 0x99 - the size of the body on all axes. A negative value removes it.
    Size(StageFloat),
    /// 0xAC - the routine that the next death runs: `1ead` for `second`, else `dead`.
    DeathRoutine { second: bool },
    /// 0xBC - for `duration_frames`, each landing foot makes a step, whatever the actor does.
    ForcedSteps,
    /// 0xB6 - while `shown`, each idle, walk or run motion that starts shows the hand weapons of
    /// the actor and hides the ranged one, although the actor is not engaged.
    RestingWeapons { shown: bool },
    /// 0xB7 - the race of an actor whose look is a model id. 0 leaves the race to the server's
    /// look again.
    Race(u8),
}

/// The body size that a routine leaves on its actor.
pub fn routine_body_size<'a>(stages: impl IntoIterator<Item = &'a SchedulerStage>) -> Option<f32> {
    stages
        .into_iter()
        .filter_map(|stage| match stage.kind {
            StageKind::Body(BodyStage::Size(size)) => Some(size.get()),
            _ => None,
        })
        .last()
        .filter(|size| *size >= 0.0)
}

impl BodyStage {
    fn parse(opcode: u8, record: &[u8]) -> Option<Self> {
        if opcode == FORCED_STEPS_OPCODE {
            return Some(Self::ForcedSteps);
        }
        let value = record.get(VALUE_OFFSET..VALUE_OFFSET + 4)?;
        let value = u32::from_le_bytes(value.try_into().ok()?);
        match opcode {
            SCENE_SHIFT_SOURCE_OPCODE | SCENE_SHIFT_TARGET_OPCODE => Some(Self::SceneShift {
                target: opcode == SCENE_SHIFT_TARGET_OPCODE,
                end: StageFloat(value),
            }),
            AUTO_RUN_STARTS_OPCODE => Some(Self::AutoRunStarts {
                off: value & 1 != 0,
            }),
            MARKER_REFERENCE_OPCODE => Some(Self::MarkerReference(value as u8)),
            LOCK_POINT_OPCODE => Some(Self::LockPoint(value as u8)),
            CAMERA_POINT_OPCODE => Some(Self::CameraPoint(value as u8)),
            ANCHOR_LIFT_OPCODE => Some(Self::AnchorLift(StageFloat(value))),
            BODY_SIZE_OPCODE => Some(Self::Size(StageFloat(value))),
            DEATH_ROUTINE_OPCODE => Some(Self::DeathRoutine {
                second: value & 1 != 0,
            }),
            RESTING_WEAPONS_OPCODE => Some(Self::RestingWeapons {
                shown: value & 1 != 0,
            }),
            BODY_RACE_OPCODE => Some(Self::Race(value as u8)),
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
    fn the_scene_shift_stages_read_their_end_value_and_their_actor() {
        let end: f32 = 0.1;
        for (opcode, target) in [
            (SCENE_SHIFT_SOURCE_OPCODE, false),
            (SCENE_SHIFT_TARGET_OPCODE, true),
        ] {
            assert_eq!(
                kind(opcode, 3, end.to_bits()),
                StageKind::Body(BodyStage::SceneShift {
                    target,
                    end: StageFloat(end.to_bits()),
                })
            );
        }
    }

    #[test]
    fn stage_0xb6_reads_the_low_bit_of_its_value() {
        for (value, shown) in [(0, false), (1, true), (2, false)] {
            assert_eq!(
                kind(RESTING_WEAPONS_OPCODE, 3, value),
                StageKind::Body(BodyStage::RestingWeapons { shown })
            );
        }
    }

    #[test]
    fn the_point_and_lift_stages_read_their_values() {
        assert_eq!(
            kind(MARKER_REFERENCE_OPCODE, 3, 30),
            StageKind::Body(BodyStage::MarkerReference(30))
        );
        assert_eq!(
            kind(LOCK_POINT_OPCODE, 3, 2),
            StageKind::Body(BodyStage::LockPoint(2))
        );
        assert_eq!(
            kind(CAMERA_POINT_OPCODE, 3, 31),
            StageKind::Body(BodyStage::CameraPoint(31))
        );
        let lift: f32 = -1.5;
        let StageKind::Body(BodyStage::AnchorLift(value)) =
            kind(ANCHOR_LIFT_OPCODE, 3, lift.to_bits())
        else {
            panic!("not a lift");
        };
        assert_eq!(value.get(), lift);
    }

    #[test]
    fn the_last_size_of_a_routine_stays_and_a_negative_one_removes_it() {
        let sizes = |values: &[f32]| {
            let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
            for value in values {
                body.extend_from_slice(&[BODY_SIZE_OPCODE, 3, 0, 0, 0, 0, 0, 0]);
                body.extend_from_slice(&value.to_le_bytes());
            }
            let routine = Scheduler::parse(*b"init", &body).unwrap();
            routine_body_size(routine.stages.iter().map(|timed| &timed.stage))
        };
        assert_eq!(sizes(&[1.25]), Some(1.25));
        assert_eq!(sizes(&[1.25, 1.5]), Some(1.5));
        assert_eq!(sizes(&[1.25, -1.0]), None);
        assert_eq!(sizes(&[]), None);
    }

    #[test]
    fn the_death_stage_reads_its_choice_and_the_step_stage_needs_no_value() {
        for (value, second) in [(0, false), (1, true)] {
            assert_eq!(
                kind(DEATH_ROUTINE_OPCODE, 3, value),
                StageKind::Body(BodyStage::DeathRoutine { second })
            );
        }
        for words in [2, 3] {
            assert_eq!(
                kind(FORCED_STEPS_OPCODE, words, 0),
                StageKind::Body(BodyStage::ForcedSteps)
            );
        }
    }

    #[test]
    fn stage_0xb7_reads_the_race_byte() {
        for race in [0, 7] {
            assert_eq!(
                kind(BODY_RACE_OPCODE, 3, u32::from(race)),
                StageKind::Body(BodyStage::Race(race))
            );
        }
    }

    #[test]
    fn a_body_stage_without_its_value_stays_unknown() {
        assert_eq!(kind(AUTO_RUN_STARTS_OPCODE, 2, 0), StageKind::Unknown);
    }
}
