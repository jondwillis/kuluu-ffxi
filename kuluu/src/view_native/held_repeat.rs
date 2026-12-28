//! The clock a held direction repeats on, shared by the pad, the menu direction keys and the
//! ground-target keys (docs/charts/input-menu-repeat.md#held-direction-repeat).

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render::graphics_settings::GraphicsSettings;

/// A held direction fires again after more than this many ticks...
const REPEAT_DELAY_TICKS: u32 = 16;
/// ...and the count restarts here, so later steps come every second frame at 30 FPS.
const REPEAT_RESTART_TICKS: u32 = 14;

/// Frames shorter than this many ticks carry their time over to a later frame.
const SHORT_FRAME_TICKS: f32 = 0.75;

/// One press and hold of a direction. It fires at most once a frame.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Repeat(Option<u32>);

impl Repeat {
    /// Whether this frame steps: on the press, then on the repeat count. `ticks` is the
    /// frame length in 1/60 s.
    pub(crate) fn step(&mut self, pressed: bool, ticks: u32) -> bool {
        if !pressed {
            self.0 = None;
            return false;
        }
        let Some(count) = self.0 else {
            self.0 = Some(0);
            return true;
        };
        let count = count.saturating_add(ticks);
        let fire = count > REPEAT_DELAY_TICKS;
        self.0 = Some(if fire { REPEAT_RESTART_TICKS } else { count });
        fire
    }

    /// Starts the delay over for a direction that is already held, with no step.
    pub(crate) fn restart(&mut self) {
        self.0 = Some(0);
    }
}

/// The 1/60 s ticks the frame stands for. Under a frame cap it is a whole number of
/// capped frames, as the reference counts them, so pacing jitter does not change the step.
pub(crate) fn frame_ticks(seconds: f32, fps_cap: u32) -> u32 {
    let seconds = match fps_cap {
        0 => seconds,
        cap => (seconds * cap as f32).round().max(1.0) / cap as f32,
    };
    (seconds * 60.0).round().max(1.0) as u32
}

/// The ticks a repeat clock counts for this frame. Above 60 FPS a frame is less than one tick,
/// so `carry` holds the fraction and the repeat rate does not rise with the frame rate.
fn repeat_ticks(seconds: f32, fps_cap: u32, carry: &mut f32) -> u32 {
    let ticks = seconds * 60.0;
    if fps_cap > 60 || (fps_cap == 0 && ticks < SHORT_FRAME_TICKS) {
        *carry += ticks;
        let whole = carry.floor();
        *carry -= whole;
        whole as u32
    } else {
        *carry = 0.0;
        frame_ticks(seconds, fps_cap)
    }
}

/// The frame time a menu repeat clock reads. It is real time, which runs on the launcher too.
#[derive(SystemParam)]
pub(crate) struct FrameClock<'w> {
    time: Res<'w, Time<Real>>,
    graphics: Option<Res<'w, GraphicsSettings>>,
}

impl FrameClock<'_> {
    pub(crate) fn ticks(&self, carry: &mut f32) -> u32 {
        let fps_cap = self.graphics.as_deref().map_or(0, |g| g.fps_cap);
        repeat_ticks(self.time.delta_secs(), fps_cap, carry)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held_steps(ticks: u32, frames: usize) -> Vec<usize> {
        let mut repeat = Repeat::default();
        (0..frames).filter(|_| repeat.step(true, ticks)).collect()
    }

    #[test]
    fn a_held_direction_steps_on_the_reference_frames_at_each_frame_length() {
        assert_eq!(held_steps(2, 16), [0, 9, 11, 13, 15]);
        assert_eq!(held_steps(1, 27), [0, 17, 20, 23, 26]);
        assert_eq!(held_steps(3, 10), [0, 6, 7, 8, 9]);
        assert_eq!(held_steps(20, 4), [0, 1, 2, 3]);
    }

    #[test]
    fn a_release_clears_the_clock_and_a_restart_gives_no_step() {
        let mut repeat = Repeat::default();
        assert!(repeat.step(true, 2));
        assert!(!repeat.step(false, 2));
        assert!(repeat.step(true, 2));
        repeat.restart();
        assert!(!repeat.step(true, 16));
        assert!(repeat.step(true, 1));
    }

    #[test]
    fn frames_above_sixty_a_second_count_the_same_ticks_in_a_second() {
        for (fps, cap) in [(90, 0), (120, 0), (144, 144), (60, 0), (30, 30)] {
            let mut carry = 0.0;
            let total: u32 = (0..fps)
                .map(|_| repeat_ticks(1.0 / fps as f32, cap, &mut carry))
                .sum();
            assert!((59..=60).contains(&total), "{fps} FPS counted {total}");
        }
    }
}
