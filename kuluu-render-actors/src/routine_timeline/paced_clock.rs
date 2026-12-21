//! Routine frames from an original paced update cadence, independent of the host frame rate.
//!
//! The original routine walker subtracts the published frame step from each routine's balance once
//! per engine update. At the baseline divisor 2 the pacer holds each update for at least 34 ms and
//! publishes 2 frames, so a routine runs at about 58.8 frames per second, not 60. Title clips
//! measured in the reference run at 58.4 to 58.5 frames per second
//! (docs/title-clip-duration-rule-implement-2660-w47-20261219.json). Routines in a world zone run
//! at the same rate (docs/world-routine-clock-rate-implement-2660-w47-20261219.json).

use bevy::prelude::*;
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

/// The routine frames of the current update, shared by every routine runtime.
///
/// [`advance_routine_clock`] sets it once per frame, before any system reads it. A runtime reads
/// it through [`routine_delta_secs`], which uses host time when the resource is absent.
#[derive(Resource, Debug, Clone)]
pub struct RoutineClock {
    pacer: Option<PacedRoutineClock>,
    frames: f32,
    total_frames: f64,
    total_host_secs: f64,
}

impl RoutineClock {
    /// Routine frames follow the original pacer at the baseline divisor.
    pub fn paced() -> Self {
        Self {
            pacer: Some(PacedRoutineClock::default()),
            frames: 0.0,
            total_frames: 0.0,
            total_host_secs: 0.0,
        }
    }

    /// Routine frames follow host time at 60 frames per second.
    pub fn host_rate() -> Self {
        Self {
            pacer: None,
            frames: 0.0,
            total_frames: 0.0,
            total_host_secs: 0.0,
        }
    }

    /// Adds `seconds` of host time and stores the routine frames of this update.
    pub fn advance(&mut self, seconds: f32) {
        self.frames = match &mut self.pacer {
            Some(pacer) => pacer.advance(seconds),
            None => seconds.max(0.0) * ROUTINE_FPS,
        };
        self.total_frames += f64::from(self.frames);
        self.total_host_secs += f64::from(seconds.max(0.0));
    }

    /// Whether routine frames follow the original pacer.
    pub fn is_paced(&self) -> bool {
        self.pacer.is_some()
    }

    /// The routine frames of every update so far.
    pub fn total_frames(&self) -> f64 {
        self.total_frames
    }

    /// The host seconds of every update so far.
    pub fn total_host_secs(&self) -> f64 {
        self.total_host_secs
    }

    /// The routine frames of the current update.
    pub fn frames(&self) -> f32 {
        self.frames
    }

    /// The current update's routine frames as seconds at [`ROUTINE_FPS`].
    pub fn delta_secs(&self) -> f32 {
        self.frames / ROUTINE_FPS
    }
}

/// The routine seconds of this frame: the shared clock when present, otherwise host time.
pub fn routine_delta_secs(time: &Time, clock: Option<&RoutineClock>) -> f32 {
    clock.map_or_else(|| time.delta_secs(), RoutineClock::delta_secs)
}

/// Advances the shared routine clock by this frame's host time.
pub fn advance_routine_clock(time: Res<Time>, mut clock: ResMut<RoutineClock>) {
    clock.advance(time.delta_secs());
}

/// Runs routines on the original paced clock. Omit it to run routines on host time.
pub struct BaselineRoutineClockPlugin;

impl Plugin for BaselineRoutineClockPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(RoutineClock::paced())
            .add_systems(First, advance_routine_clock.after(bevy::time::TimeSystems));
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

    #[test]
    fn shared_clock_holds_the_frames_of_the_last_update() {
        let mut clock = RoutineClock::paced();
        clock.advance(1.0 / 15.0);
        assert_eq!(clock.frames(), 2.0);
        assert_eq!(clock.delta_secs(), 2.0 / ROUTINE_FPS);
        clock.advance(0.0);
        assert_eq!(clock.frames(), 0.0);
        assert_eq!(clock.total_frames(), 2.0);
        assert!((clock.total_host_secs() - 1.0 / 15.0).abs() < 1e-6);

        let mut host = RoutineClock::host_rate();
        host.advance(0.5);
        assert_eq!(host.frames(), 30.0);
    }

    #[test]
    fn routine_seconds_fall_back_to_host_time_without_the_clock() {
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_millis(50));
        assert!((routine_delta_secs(&time, None) - 0.05).abs() < 1e-6);
        let mut clock = RoutineClock::paced();
        clock.advance(0.05);
        assert_eq!(routine_delta_secs(&time, Some(&clock)), 2.0 / ROUTINE_FPS);
    }

    #[test]
    fn plugin_advances_the_clock_once_per_frame_before_update() {
        #[derive(Resource, Default)]
        struct Seen(Vec<(f32, f32)>);

        let mut app = App::new();
        app.add_plugins(bevy::time::TimePlugin)
            .add_plugins(BaselineRoutineClockPlugin)
            .init_resource::<Seen>()
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f32(1.0 / 15.0),
            ))
            .add_systems(
                Update,
                |time: Res<Time>, clock: Res<RoutineClock>, mut seen: ResMut<Seen>| {
                    seen.0.push((time.delta_secs(), clock.frames()));
                },
            );
        for _ in 0..6 {
            app.update();
        }
        let seen = &app.world().resource::<Seen>().0;
        let mut expected = PacedRoutineClock::default();
        for &(delta, frames) in seen {
            assert_eq!(frames, expected.advance(delta));
        }
        assert!(seen.iter().map(|&(_, frames)| frames).sum::<f32>() >= 6.0);
    }
}
