//! Stage 0x2C, which draws the ribbon of a [`crate::weapon_trace::WeaponTrace`]
//! (docs/charts/effects-stages-and-commands-ignored.md).

use super::StageKind;

pub(super) const WEAPON_TRACE_OPCODE: u8 = 0x2C;
pub(super) const WEAPON_TRACE_PAYLOAD_LEN: usize = SPEED_OFFSET + 2;
const OUTER_COLOR_OFFSET: usize = 0x10;
const INNER_COLOR_OFFSET: usize = 0x14;
const FADE_OFFSET: usize = 0x18;
/// The red, green and blue steps before it have no effect in the reference.
const INNER_ALPHA_FADE_OFFSET: usize = 0x34;
const MIDDLE_LINE_OFFSET: usize = 0x44;
const SPEED_OFFSET: usize = 0x56;
const FULL_SPEED_PERCENT: f32 = 100.0;

/// How a ribbon changes with age. Colours count in bytes, and a step is one reference frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TraceFade {
    /// The loss of red, green and blue on both edges for each step after the hold.
    pub rgb: [f32; 3],
    /// The loss of alpha for each step. It starts at once.
    pub outer_alpha: f32,
    pub inner_alpha: f32,
    /// How far each edge moves toward the other for each step, in yalms.
    pub outer_shrink: f32,
    pub inner_shrink: f32,
    /// Sixtieths of a second before `rgb` starts.
    pub color_hold: f32,
}

/// The operands of a weapon trace stage. The numbers keep their authored bits, so [`StageKind`]
/// stays `Eq`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WeaponTraceStage {
    /// Red, green, blue and alpha at the outer edge of a new section.
    pub outer_color: [u8; 4],
    pub inner_color: [u8; 4],
    /// Whether the ribbon has a middle line of the outer colour.
    pub middle_line: bool,
    speed_percent: u16,
    /// The fields of [`TraceFade`] in stage order.
    fade: [u32; 8],
}

impl WeaponTraceStage {
    pub fn new(
        outer_color: [u8; 4],
        inner_color: [u8; 4],
        middle_line: bool,
        speed_percent: u16,
        fade: TraceFade,
    ) -> Self {
        let [r, g, b] = fade.rgb;
        Self {
            outer_color,
            inner_color,
            middle_line,
            speed_percent,
            fade: [
                r,
                g,
                b,
                fade.outer_alpha,
                fade.inner_alpha,
                fade.outer_shrink,
                fade.inner_shrink,
                fade.color_hold,
            ]
            .map(f32::to_bits),
        }
    }

    fn parse(record: &[u8]) -> Self {
        fn field<const N: usize>(record: &[u8], at: usize) -> [u8; N] {
            std::array::from_fn(|i| record.get(at + i).copied().unwrap_or(0))
        }
        let word = |at: usize| u32::from_le_bytes(field(record, at));
        let fade_word = |i: usize| match i {
            0..=3 => word(FADE_OFFSET + i * 4),
            _ => word(INNER_ALPHA_FADE_OFFSET + (i - 4) * 4),
        };
        Self {
            outer_color: field(record, OUTER_COLOR_OFFSET),
            inner_color: field(record, INNER_COLOR_OFFSET),
            middle_line: word(MIDDLE_LINE_OFFSET) != 0,
            speed_percent: u16::from_le_bytes(field(record, SPEED_OFFSET)),
            fade: std::array::from_fn(fade_word),
        }
    }

    pub fn fade(self) -> TraceFade {
        let [r, g, b, outer_alpha, inner_alpha, outer_shrink, inner_shrink, color_hold] =
            self.fade.map(f32::from_bits);
        TraceFade {
            rgb: [r, g, b],
            outer_alpha,
            inner_alpha,
            outer_shrink,
            inner_shrink,
            color_hold,
        }
    }

    /// The factor on the speed that the stage duration gives. An authored 0 is full speed.
    pub fn speed(self) -> f32 {
        match self.speed_percent {
            0 => 1.0,
            percent => f32::from(percent) / FULL_SPEED_PERCENT,
        }
    }
}

impl StageKind {
    /// The kind with the operands of its record, for a weapon trace.
    pub(super) fn with_weapon_trace(self, record: &[u8]) -> Self {
        match self {
            Self::WeaponTrace(_) => Self::WeaponTrace(WeaponTraceStage::parse(record)),
            kind => kind,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::{Scheduler, SCHEDULER_HEADER_LEN};

    const FADE: TraceFade = TraceFade {
        rgb: [1.0, 2.0, 3.0],
        outer_alpha: 4.0,
        inner_alpha: 5.0,
        outer_shrink: 0.25,
        inner_shrink: 0.5,
        color_hold: 20.0,
    };

    fn parse(words: u8, speed_percent: u16) -> crate::scheduler::TimedStage {
        let mut stage = vec![0u8; 22 * 4];
        stage[0] = WEAPON_TRACE_OPCODE;
        stage[1] = words;
        stage[4..6].copy_from_slice(&20i16.to_le_bytes());
        stage[6..8].copy_from_slice(&70i16.to_le_bytes());
        stage[8..12].copy_from_slice(b"b0a?");
        stage[0x10..0x18].copy_from_slice(&[10, 20, 30, 64, 40, 50, 60, 70]);
        // The three values of 9 stand for the steps that have no effect.
        let floats = [1.0, 2.0, 3.0, 4.0, 9.0, 9.0, 9.0, 5.0, 0.25, 0.5, 20.0f32];
        for (i, value) in floats.into_iter().enumerate() {
            let at = 0x18 + i * 4;
            stage[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        stage[0x44] = 1;
        stage[0x56..0x58].copy_from_slice(&speed_percent.to_le_bytes());
        stage.truncate(usize::from(words) * 4);
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(stage);
        body.extend([0, 1, 0, 0]);
        Scheduler::parse(*b"main", &body)
            .expect("the routine parses")
            .stages[0]
    }

    #[test]
    fn the_stage_parses_to_its_name_colours_and_fade() {
        let timed = parse(22, 50);
        let expected = WeaponTraceStage::new([10, 20, 30, 64], [40, 50, 60, 70], true, 50, FADE);
        assert_eq!(timed.stage.kind, StageKind::WeaponTrace(expected));
        assert_eq!(expected.fade(), FADE);
        assert_eq!(expected.speed(), 0.5);
        assert_eq!(timed.stage.id, *b"b0a?");
        assert_eq!(
            (timed.stage.delay_frames, timed.stage.duration_frames),
            (20, 70)
        );
    }

    #[test]
    fn a_speed_of_zero_is_full_speed() {
        let StageKind::WeaponTrace(stage) = parse(22, 0).stage.kind else {
            panic!("a weapon trace");
        };
        assert_eq!(stage.speed(), 1.0);
    }

    #[test]
    fn a_short_record_is_unknown() {
        assert_eq!(parse(21, 100).stage.kind, StageKind::Unknown);
    }
}
