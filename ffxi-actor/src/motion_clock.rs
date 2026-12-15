//! Shared capped motion timing from explicit millisecond measurement boundaries.

use crate::motion_queue::OriginalMotionDelta;

/// Unsigned milliseconds from one monotonic provider, wrapping at the counter width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MotionTimestamp(pub u32);

/// The longest paced step [`CappedMotionClock::paced_boundary`] searches. A slower setting
/// publishes at the host time instead.
const MAX_PACED_STEP_MS: u32 = 2000;

#[derive(Debug, Clone, Copy)]
pub struct ClockReadings {
    pub sample: MotionTimestamp,
    pub budget: MotionTimestamp,
    pub reset: MotionTimestamp,
}

#[derive(Debug, Clone, Copy)]
pub struct CappedClockSettings {
    /// Native support is limited to divisors zero through twenty.
    pub divisor: u32,
    pub rate_multiplier: f32,
}

impl Default for CappedClockSettings {
    fn default() -> Self {
        Self {
            divisor: 2,
            rate_multiplier: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacingDecision {
    Ready,
    WaitOneMillisecond,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockError {
    UnsupportedDivisor,
    InvalidMultiplier,
    ArithmeticOverflow,
    PacingRequired,
}

impl std::fmt::Display for ClockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unsupported capped clock input: {self:?}")
    }
}
impl std::error::Error for ClockError {}

/// A publication shared by every actor during one host frame.
#[derive(Debug, Clone, Copy)]
pub struct MotionClockFrame {
    pub delta: OriginalMotionDelta,
    pub stored_delta: f32,
    pub raw_delta: f32,
    pub mean: f32,
    pub whole_budget: u32,
    pub fractional_carry: f32,
    pub frame_counter: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MotionClockHistory {
    samples: [f32; 4],
    index: usize,
}

impl MotionClockHistory {
    pub fn samples(&self) -> &[f32; 4] {
        &self.samples
    }
    pub fn index(&self) -> usize {
        self.index
    }
}

/// Owns shared sample history and one clock object's timestamp, budget carry and counter.
/// Resetting an actor queue does not reset this clock.
#[derive(Debug, Clone)]
pub struct CappedMotionClock {
    history: MotionClockHistory,
    last_reset: MotionTimestamp,
    fractional_carry: f32,
    frame_counter: u32,
}

impl CappedMotionClock {
    pub fn new(timestamp: MotionTimestamp) -> Self {
        Self {
            history: MotionClockHistory::default(),
            last_reset: timestamp,
            fractional_carry: 0.0,
            frame_counter: 0,
        }
    }

    pub fn history(&self) -> MotionClockHistory {
        self.history
    }

    /// Resets object-local timing while retaining the process-wide sample history.
    pub fn reset_object(&mut self, timestamp: MotionTimestamp) {
        self.last_reset = timestamp;
        self.fractional_carry = 0.0;
        self.frame_counter = 0;
    }

    /// The measurement boundary a host frame at `now` publishes at, or None while the original
    /// pacer would still wait. The original waits in one-millisecond requests until the derived
    /// delta reaches the divisor, so a host that runs sooner publishes at that first ready
    /// millisecond, not at its own later time. A host that runs more than one paced step late
    /// publishes one step before `now`, so the boundary trails the host by at most one step.
    pub fn paced_boundary(
        &self,
        now: MotionTimestamp,
        settings: CappedClockSettings,
    ) -> Result<Option<MotionTimestamp>, ClockError> {
        let elapsed = now.0.wrapping_sub(self.last_reset.0);
        let mut step = None;
        for candidate in 1..=elapsed.min(MAX_PACED_STEP_MS) {
            let at = MotionTimestamp(self.last_reset.0.wrapping_add(candidate));
            if self.pacing_at(at, settings)? == PacingDecision::Ready {
                step = Some(candidate);
                break;
            }
        }
        Ok(match step {
            Some(step) => Some(MotionTimestamp(
                self.last_reset
                    .0
                    .wrapping_add(step.max(elapsed.saturating_sub(step))),
            )),
            None => (elapsed > MAX_PACED_STEP_MS).then_some(now),
        })
    }

    pub fn pacing_at(
        &self,
        timestamp: MotionTimestamp,
        settings: CappedClockSettings,
    ) -> Result<PacingDecision, ClockError> {
        let sample = self.sample(timestamp, settings)?;
        Ok(if sample < f64::from(settings.divisor) {
            PacingDecision::WaitOneMillisecond
        } else {
            PacingDecision::Ready
        })
    }

    /// Publishes only after pacing succeeds; errors leave all clock state unchanged.
    /// Readings are successive measurement boundaries, using unsigned millisecond rollover.
    pub fn publish(
        &mut self,
        readings: ClockReadings,
        settings: CappedClockSettings,
    ) -> Result<MotionClockFrame, ClockError> {
        let sample = self.sample(readings.sample, settings)?;
        if sample < f64::from(settings.divisor) {
            return Err(ClockError::PacingRequired);
        }
        let sample = sample as f32;
        let mut history = self.history;
        history.index = (history.index + 1) % history.samples.len();
        history.samples[history.index] = sample;
        let sum = history
            .samples
            .iter()
            .fold(0.0f32, |sum, value| sum + value);
        let mean = sum * 0.25;
        if !mean.is_finite() {
            return Err(ClockError::ArithmeticOverflow);
        }
        let stored_delta = mean.trunc().max(settings.divisor as f32).min(20.0);
        let budget_rate = timer_rate(readings.budget.0.wrapping_sub(self.last_reset.0));
        let budget = 60.0 / f64::from(budget_rate) + f64::from(self.fractional_carry);
        let whole_budget = budget.trunc() as u32;
        let fractional_carry = (budget - f64::from(whole_budget)) as f32;
        let frame_counter = self.frame_counter.wrapping_add(1).max(1);
        let frame = MotionClockFrame {
            delta: OriginalMotionDelta::new(stored_delta)
                .map_err(|_| ClockError::ArithmeticOverflow)?,
            stored_delta,
            raw_delta: sample.min(20.0),
            mean,
            whole_budget,
            fractional_carry,
            frame_counter,
        };
        self.history = history;
        self.last_reset = readings.reset;
        self.fractional_carry = fractional_carry;
        self.frame_counter = frame_counter;
        Ok(frame)
    }

    fn sample(
        &self,
        timestamp: MotionTimestamp,
        settings: CappedClockSettings,
    ) -> Result<f64, ClockError> {
        if settings.divisor > 20 {
            return Err(ClockError::UnsupportedDivisor);
        }
        if !settings.rate_multiplier.is_finite() || settings.rate_multiplier <= 0.0 {
            return Err(ClockError::InvalidMultiplier);
        }
        let rate = timer_rate(timestamp.0.wrapping_sub(self.last_reset.0));
        let product = (f64::from(rate) * f64::from(settings.rate_multiplier)) as f32;
        let sample = 60.0 / f64::from(product);
        if !product.is_finite() || product <= 0.0 || !(sample as f32).is_finite() {
            return Err(ClockError::ArithmeticOverflow);
        }
        Ok(sample)
    }
}

fn timer_rate(elapsed: u32) -> f32 {
    (1000.0 / f64::from(elapsed.max(1))) as f32
}

#[cfg(test)]
mod tests;
