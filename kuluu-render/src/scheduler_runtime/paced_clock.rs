//! Routine frames from an original paced update cadence, independent of the host frame rate.
//!
//! The original routine walker subtracts the published frame step from each routine's balance once
//! per engine update. At the baseline divisor 2 the pacer holds each update for at least 34 ms and
//! publishes 2 frames, so a routine runs at about 58.8 frames per second, not 60. Title clips
//! measured in the reference run at 58.4 to 58.5 frames per second
//! (docs/title-clip-duration-rule-implement-2660-w47-20261219.json).

use ffxi_actor::motion_clock::{
    CappedClockSettings, CappedMotionClock, ClockReadings, MotionTimestamp, PacingDecision,
};

use super::ROUTINE_FPS;

/// The longest update step searched. Settings that need a longer step fall back to host seconds.
const MAX_STEP_MS: u32 = 2000;

/// A virtual original pacer that turns host time into routine frames.
///
/// Each full paced step of host time publishes one update through [`CappedMotionClock`], and
/// that update adds its frame step, at least one frame. Host time shorter than a step carries
/// over to the next call.
#[derive(Debug, Clone)]
pub struct PacedRoutineClock {
    clock: CappedMotionClock,
    settings: CappedClockSettings,
    step_ms: Option<u32>,
    published_ms: u32,
    pending_ms: f64,
}

impl Default for PacedRoutineClock {
    fn default() -> Self {
        Self::new(CappedClockSettings::default())
    }
}

impl PacedRoutineClock {
    pub fn new(settings: CappedClockSettings) -> Self {
        let clock = CappedMotionClock::new(MotionTimestamp(0));
        let step_ms = (1..=MAX_STEP_MS).find(|&ms| {
            clock.pacing_at(MotionTimestamp(ms), settings) == Ok(PacingDecision::Ready)
        });
        Self {
            clock,
            settings,
            step_ms,
            published_ms: 0,
            pending_ms: 0.0,
        }
    }

    /// The host milliseconds that one paced update lasts, or None when the settings are invalid.
    pub fn step_ms(&self) -> Option<u32> {
        self.step_ms
    }

    /// Adds `seconds` of host time and returns the routine frames that the updates in it publish.
    pub fn advance(&mut self, seconds: f32) -> f32 {
        let Some(step) = self.step_ms else {
            return seconds * ROUTINE_FPS;
        };
        self.pending_ms += f64::from(seconds.max(0.0)) * 1000.0;
        let mut frames = 0.0;
        while self.pending_ms >= f64::from(step) {
            self.pending_ms -= f64::from(step);
            let at = MotionTimestamp(self.published_ms.wrapping_add(step));
            let readings = ClockReadings {
                sample: at,
                budget: at,
                reset: at,
            };
            match self.clock.publish(readings, self.settings) {
                Ok(frame) => frames += frame.delta.effective(),
                Err(_) => return frames + seconds * ROUTINE_FPS,
            }
            self.published_ms = at.0;
        }
        frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_divisor_publishes_two_frames_per_34_ms_update() {
        let mut clock = PacedRoutineClock::default();
        assert_eq!(clock.step_ms(), Some(34));
        assert_eq!(clock.advance(0.033), 0.0);
        assert_eq!(clock.advance(0.0015), 2.0);
        // A 15 FPS host frame covers one full update and carries the rest.
        assert_eq!(clock.advance(1.0 / 15.0), 2.0);
        assert_eq!(clock.advance(1.0 / 15.0), 4.0);
    }

    #[test]
    fn routine_rate_does_not_depend_on_the_host_frame_rate() {
        for fps in [15.0f32, 30.0, 60.0, 144.0] {
            let mut clock = PacedRoutineClock::default();
            let mut frames = 0.0;
            let mut seconds = 0.0f64;
            while frames < 9900.0 {
                frames += clock.advance(1.0 / fps);
                seconds += 1.0 / f64::from(fps);
            }
            // 9900 frames at 2 frames per 34 ms take 168.3 s; the reference title clips of this
            // length measured 169.1 to 169.6 s.
            assert!((seconds - 168.3).abs() < 0.1, "{fps} FPS: {seconds}");
        }
    }

    #[test]
    fn divisor_one_publishes_one_frame_per_17_ms_update() {
        let mut clock = PacedRoutineClock::new(CappedClockSettings {
            divisor: 1,
            rate_multiplier: 1.0,
        });
        assert_eq!(clock.step_ms(), Some(17));
        assert_eq!(clock.advance(0.017 * 10.0), 10.0);
    }

    #[test]
    fn invalid_settings_fall_back_to_host_seconds() {
        let mut clock = PacedRoutineClock::new(CappedClockSettings {
            divisor: 21,
            rate_multiplier: 1.0,
        });
        assert_eq!(clock.step_ms(), None);
        assert_eq!(clock.advance(0.5), 30.0);
    }
}
