//! Stage 0x52, the clock gate: it starts the rest of its routine at set times of the
//! Vana'diel day (docs/scheduler-0x52-wait-reference-implement-084c-w511-20261225.json).
//!
//! The routine instance that reaches the gate never passes it. When the gate opens, it starts a
//! copy of the instance at the next stage, and the instance itself waits for the next opening.

use super::{Scheduler, StageKind};

/// Clock ticks in one Vana'diel second. All times here count these ticks.
pub const CLOCK_TICKS_PER_VANA_SECOND: i64 = 60;
/// Clock ticks in one Vana'diel day.
pub const CLOCK_TICKS_PER_DAY: i64 = 24 * 60 * 60 * CLOCK_TICKS_PER_VANA_SECOND;

pub(super) const CLOCK_GATE_OPCODE: u8 = 0x52;
pub(super) const CLOCK_GATE_PAYLOAD_LEN: usize = 24;
const START_OFFSET: usize = 8;
const END_OFFSET: usize = 12;
const PERIOD_OFFSET: usize = 16;
const TOLERANCE_OFFSET: usize = 20;

/// The operands of a clock gate: a daily window and the opening times inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockWindow {
    /// The time of day the window begins.
    pub start: i32,
    /// The time of day the window ends. A window can run past midnight, and one that ends where
    /// it begins lasts the whole day.
    pub end: i32,
    /// The gate opens at `start` and again each `period` inside the window.
    pub period: i32,
    /// How far from an opening time a check still opens the gate, on either side.
    pub tolerance: i32,
}

/// What a clock gate does at one check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockGateCheck {
    /// The gate is open: the stages after it start now.
    pub opens: bool,
    /// Clock ticks until the next check. Always above zero.
    pub wait: i64,
}

impl ClockWindow {
    /// Reads the operands of a stage of `kind` that starts at `record`. `None` for another kind
    /// or a period that is not positive.
    pub(super) fn of_stage(kind: StageKind, record: &[u8]) -> Option<Self> {
        if kind != StageKind::ClockGate {
            return None;
        }
        let operand = |at: usize| {
            let bytes = record.get(at..at + 4)?.try_into().ok()?;
            Some(i32::from_le_bytes(bytes))
        };
        let window = Self {
            start: operand(START_OFFSET)?,
            end: operand(END_OFFSET)?,
            period: operand(PERIOD_OFFSET)?,
            tolerance: operand(TOLERANCE_OFFSET)?,
        };
        (window.period > 0).then_some(window)
    }

    /// Checks the gate at clock tick `now`, counted from any midnight.
    pub fn check(self, now: i64) -> ClockGateCheck {
        let (start, end) = (i64::from(self.start), i64::from(self.end));
        let (period, tolerance) = (i64::from(self.period), i64::from(self.tolerance));
        let elapsed = (now - start).rem_euclid(CLOCK_TICKS_PER_DAY);
        let length = match (end - start).rem_euclid(CLOCK_TICKS_PER_DAY) {
            0 => CLOCK_TICKS_PER_DAY,
            length => length,
        };
        if elapsed >= length {
            return ClockGateCheck {
                opens: false,
                wait: CLOCK_TICKS_PER_DAY - elapsed,
            };
        }
        let phase = elapsed % period;
        ClockGateCheck {
            opens: phase < tolerance || (phase + tolerance) % period < tolerance,
            wait: period - phase,
        }
    }
}

/// A routine cut at its first clock gate (see [`Scheduler::split_at_clock_gate`]).
#[derive(Debug, Clone)]
pub struct ClockGatedRoutine {
    /// The stages before the gate. They run once, when the routine starts.
    pub before: Scheduler,
    /// The frame the routine reaches the gate.
    pub gate_frame: u32,
    pub window: ClockWindow,
    /// The stages after the gate, with frames counted from an opening. They can hold another
    /// gate.
    pub after: Scheduler,
}

impl Scheduler {
    /// Cuts the routine at its first clock gate, or `None` when it has none. A routine with
    /// control flow is not cut, because its branches can span the gate; no shipped routine has
    /// both.
    pub fn split_at_clock_gate(&self) -> Option<ClockGatedRoutine> {
        if self.has_control_flow() {
            return None;
        }
        let (at, gate) = self
            .stages
            .iter()
            .enumerate()
            .find(|(_, t)| t.stage.kind == StageKind::ClockGate)?;
        let window = gate.stage.clock_window?;
        let mut after = self.stages[at + 1..].to_vec();
        for timed in &mut after {
            timed.frame = timed.frame.saturating_sub(gate.frame);
        }
        Some(ClockGatedRoutine {
            before: Scheduler {
                name: self.name,
                stages: self.stages[..at].to_vec(),
            },
            gate_frame: gate.frame,
            window,
            after: Scheduler {
                name: self.name,
                stages: after,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler::SCHEDULER_HEADER_LEN;

    const HOUR: i64 = 60 * 60 * CLOCK_TICKS_PER_VANA_SECOND;
    const MINUTE: i64 = HOUR / 60;

    // Mount Zhayolm `f_ma/effe/krav` `tim1` and `tim3` (ROM4/0/14.DAT).
    const MIDNIGHT_ERUPTION: ClockWindow = ClockWindow {
        start: 0,
        end: 3_600,
        period: 3_600,
        tolerance: 3_600,
    };
    const NOON_ERUPTION: ClockWindow = ClockWindow {
        start: 2_592_000,
        end: 2_595_600,
        period: 3_600,
        tolerance: 3_600,
    };

    fn stage(opcode: u8, delay: i16, payload: &[i32]) -> Vec<u8> {
        let mut bytes = vec![opcode, 2 + payload.len() as u8, 0, 0];
        bytes.extend(delay.to_le_bytes());
        bytes.extend(0i16.to_le_bytes());
        bytes.extend(payload.iter().flat_map(|word| word.to_le_bytes()));
        bytes
    }

    fn routine(stages: &[Vec<u8>]) -> Scheduler {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend(stages.concat());
        body.extend([0, 1, 0, 0]);
        Scheduler::parse(*b"tim3", &body).expect("the routine parses")
    }

    #[test]
    fn the_stage_parses_to_a_clock_gate_with_its_operands() {
        let parsed = routine(&[stage(
            CLOCK_GATE_OPCODE,
            5,
            &[2_592_000, 2_595_600, 3_600, 3_600],
        )]);
        let gate = parsed.stages[0].stage;
        assert_eq!(gate.kind, StageKind::ClockGate);
        assert_eq!(gate.clock_window, Some(NOON_ERUPTION));
        assert_eq!(gate.id, crate::scheduler::NO_STAGE_ID);
        assert_eq!(gate.delay_frames, 5);
    }

    #[test]
    fn a_short_stage_or_a_zero_period_is_no_clock_gate() {
        let short = routine(&[stage(CLOCK_GATE_OPCODE, 0, &[0, 3_600, 3_600])]);
        assert_eq!(short.stages[0].stage.kind, StageKind::Unknown);
        let still = routine(&[stage(CLOCK_GATE_OPCODE, 0, &[0, 3_600, 0, 3_600])]);
        assert_eq!(still.stages[0].stage.clock_window, None);
        assert!(still.split_at_clock_gate().is_none());
    }

    /// A reference launch read a wait of 989940 on `tim1` and 3581940 on `tim3`. One clock time,
    /// 19:25:01, gives both.
    #[test]
    fn the_crater_gates_wait_as_long_as_the_reference_reads() {
        let now = 19 * HOUR + 25 * MINUTE + CLOCK_TICKS_PER_VANA_SECOND;
        let shut = |wait| ClockGateCheck { opens: false, wait };
        assert_eq!(MIDNIGHT_ERUPTION.check(now), shut(989_940));
        assert_eq!(NOON_ERUPTION.check(now), shut(3_581_940));
    }

    #[test]
    fn a_crater_gate_opens_once_a_day() {
        let mut now = 5 * CLOCK_TICKS_PER_DAY + 19 * HOUR;
        let mut opened = Vec::new();
        while now < 8 * CLOCK_TICKS_PER_DAY {
            let check = NOON_ERUPTION.check(now);
            if check.opens {
                opened.push(now);
            }
            now += check.wait;
        }
        assert_eq!(
            opened,
            [
                6 * CLOCK_TICKS_PER_DAY + 12 * HOUR,
                7 * CLOCK_TICKS_PER_DAY + 12 * HOUR
            ]
        );
    }

    /// The `s001` bird routine of ROM9/0/13.DAT: 11:00 to 15:30, every 20 minutes.
    #[test]
    fn a_gate_opens_only_near_a_period_inside_the_window() {
        let birds = ClockWindow {
            start: 2_376_000,
            end: 3_348_000,
            period: 72_000,
            tolerance: 10_800,
        };
        let opens = |now| birds.check(now).opens;
        assert!(opens(11 * HOUR));
        assert!(opens(11 * HOUR + 2 * MINUTE));
        assert!(!opens(11 * HOUR + 3 * MINUTE), "the tolerance has passed");
        assert!(!opens(11 * HOUR + 10 * MINUTE));
        assert!(opens(11 * HOUR + 17 * MINUTE), "the next period is near");
        assert!(opens(11 * HOUR + 20 * MINUTE));
        assert!(!opens(11 * HOUR - 1), "the window has not begun");
        assert!(!opens(15 * HOUR + 30 * MINUTE), "the window has ended");
        assert_eq!(birds.check(11 * HOUR + 10 * MINUTE).wait, 10 * MINUTE);
        assert_eq!(birds.check(16 * HOUR).wait, 19 * HOUR);
    }

    #[test]
    fn a_window_can_pass_midnight_or_last_the_day() {
        let night = ClockWindow {
            start: 4_860_000,
            end: 1_080_000,
            period: 108_000,
            tolerance: 3_600,
        };
        assert!(night.check(22 * HOUR + 30 * MINUTE).opens);
        assert!(night.check(CLOCK_TICKS_PER_DAY).opens);
        assert_eq!(
            night.check(5 * HOUR),
            ClockGateCheck {
                opens: false,
                wait: 17 * HOUR + 30 * MINUTE
            }
        );
        let all_day = ClockWindow {
            start: 0,
            end: 0,
            period: 216_000,
            tolerance: 3_600,
        };
        assert!(all_day.check(23 * HOUR).opens);
    }

    #[test]
    fn a_split_keeps_each_gate_delay_and_leaves_the_next_gate() {
        let window = [0, 3_600, 3_600, 3_600];
        let split = routine(&[
            stage(0x02, 30, &[0]),
            stage(CLOCK_GATE_OPCODE, 5, &window),
            stage(0x02, 100, &[0]),
            stage(CLOCK_GATE_OPCODE, 0, &window),
            stage(0x02, 0, &[0]),
        ])
        .split_at_clock_gate()
        .expect("the routine has a gate");
        assert_eq!(split.before.stages.len(), 1);
        assert_eq!(split.gate_frame, 30);
        assert_eq!(split.window, MIDNIGHT_ERUPTION);
        assert_eq!(split.after.stages[0].frame, 5);
        let next = split.after.split_at_clock_gate().expect("a second gate");
        assert_eq!(next.gate_frame, 105);
        assert!(next.after.split_at_clock_gate().is_none());
    }
}
