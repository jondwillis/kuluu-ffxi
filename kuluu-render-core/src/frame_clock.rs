// research/xim util/Fps.kt — `internalFps = 60.0` is the clock every effect routine and
// particle generator is authored against (poc/MainTool.kt internalLoop feeds the raw elapsed frames to
// EffectManager). Only the skeleton domain is halved: poc/ActorManager.kt updateAll "In game,
// skeletal animations are only updated every other frame", see SKELETON_FRAME_DIVISOR. DAT stage
// durations count whole frames of this clock; DAT transition fields (CompletionMotion's HalfFrames)
// count half-frames, so a stored V plays as V/2 whole frames at ROUTINE_FPS.
pub const ROUTINE_FPS: f32 = 60.0;

// research/xim poc/ActorManager.kt updateAll — `elapsedFrames / 2f` into updateAnimation.
pub const SKELETON_FRAME_DIVISOR: f32 = 2.0;

// The rate the retail/vanilla client renders at, distinct from the 60 fps routine clock above.
// Anything authored per *rendered* frame — cloud texture-coordinate velocities, the targeted
// nameplate pulse — advances on this one.
pub const RETAIL_FPS: f32 = 30.0;

/// The reference's frame divisor at its baseline: it sleeps until a frame lasts this many
/// [`ROUTINE_FPS`] frames.
pub const REFERENCE_FRAME_DIVISOR: f32 = 2.0;

/// The most one reference frame time counts, in [`ROUTINE_FPS`] frames.
const MEAN_FRAME_MAX: f32 = 20.0;

/// The reference's second frame time, which most of its timers take: the whole part of the mean
/// of the last four frame times, from the frame divisor to 20
/// (docs/charts/effects-footmark-lifetime.md, "Frame rate").
#[derive(Debug, Clone, Copy, Default)]
pub struct MeanFrameClock {
    recent: [f32; 4],
    next: usize,
}

impl MeanFrameClock {
    /// Records a frame of `frames` [`ROUTINE_FPS`] frames and returns the time a timer on this
    /// clock advances by. The reference holds no frame shorter than its divisor. Kuluu has no
    /// such pacing, so under a mean below the divisor a frame counts its own time, and at most
    /// the divisor.
    pub fn advance(&mut self, frames: f32) -> f32 {
        self.recent[self.next] = frames;
        self.next = (self.next + 1) % self.recent.len();
        let mean = self.recent.iter().sum::<f32>() / self.recent.len() as f32;
        if mean < REFERENCE_FRAME_DIVISOR {
            frames.min(REFERENCE_FRAME_DIVISOR)
        } else {
            mean.trunc().min(MEAN_FRAME_MAX)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_uneven_run_of_frames_counts_the_truncated_mean_of_the_last_four() {
        let mut clock = MeanFrameClock::default();
        for _ in 0..3 {
            clock.advance(3.0);
        }
        assert_eq!(clock.advance(3.0), 3.0);
        assert_eq!(clock.advance(6.0), 3.0);
        assert_eq!(clock.advance(6.0), 4.0);
        assert_eq!(clock.advance(40.0), 13.0);
        assert_eq!(clock.advance(40.0), 20.0);
    }

    #[test]
    fn frames_faster_than_the_divisor_keep_their_own_time() {
        let mut clock = MeanFrameClock::default();
        for _ in 0..8 {
            assert_eq!(clock.advance(0.5), 0.5);
        }
    }

    #[test]
    fn a_long_frame_among_short_ones_counts_the_divisor() {
        let mut clock = MeanFrameClock::default();
        for _ in 0..4 {
            clock.advance(1.5);
        }
        assert_eq!(clock.advance(2.75), REFERENCE_FRAME_DIVISOR);
    }
}
