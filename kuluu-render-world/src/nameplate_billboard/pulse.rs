//! Which name pulses, and on which frame of the pulse it is
//! (docs/charts/nameplate-target-pulse.md).

use super::target_alpha_pulse;
use bevy::prelude::*;
use kuluu_render_actors::scene::Target;
use kuluu_render_core::frame_clock::RETAIL_FPS;
use kuluu_render_ui::input_mode::{InputMode, SubTargetState};

/// The part of a reference frame a rendered frame may fall short by and still step, so pacing
/// jitter at 30 FPS does not skip a step.
const PACING_SLACK: f32 = 0.1;

/// The vertex factor, over 128, from which a pulsing name is solid. Measured: the reference name
/// holds full brightness for about 13 of the 22.5 frames of a cycle
/// (docs/input-hud-nameplate-paired-observations-survey-b64a-w100-20261227.json). The factor is at
/// least 88 on 26 of the 45 sampled angles. The cause, the name pass's 4x alpha clamping on the
/// font's texel alpha, is inferred: that alpha was not read.
const SOLID_FACTOR: f32 = 88.0 / 128.0;

/// Carries an opacity that the reference blends on encoded colour into Kuluu's linear-light blend.
const BLEND_GAMMA: f32 = 2.2;

/// The alpha of a pulsing name on counter `frame`: `min(1, factor / 88) ^ 2.2`, with the factor of
/// [`target_alpha_pulse`] out of 128. The dip is inferred to reach 64/88 in the reference's blend,
/// which is 0.50 here. Measured: a 0.50 trough dimmed Kuluu's name to 0.84 of its peak, against the
/// reference's 0.83 (the same record).
pub(super) fn pulse_alpha(frame: u32) -> f32 {
    (target_alpha_pulse(frame) / SOLID_FACTOR)
        .min(1.0)
        .powf(BLEND_GAMMA)
}

/// The pulse all names share, so a new target does not restart it.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NameplatePulse {
    pub actor: Option<u32>,
    pub frame: u32,
}

/// Paces the counter as the reference's 30 FPS frame loop does: one step a rendered frame, and
/// no more than [`RETAIL_FPS`] steps a second.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct PulseClock {
    /// Reference frames of time not yet stepped.
    owed: f32,
}

impl PulseClock {
    /// Whether a rendered frame of `seconds` steps the counter.
    fn steps(&mut self, seconds: f32) -> bool {
        self.owed += seconds * RETAIL_FPS;
        let step = self.owed >= 1.0 - PACING_SLACK;
        if step {
            // A slow frame steps once; the time it has over does not pile up.
            self.owed = (self.owed - 1.0).min(1.0);
        }
        step
    }
}

/// The part of a plate's texture that takes the pulse, as `(u0, v0, u1, v1)`:
/// the name's letters. Icons and the HP bar lie outside it and stay steady.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct PulseRegion(pub Vec4);

impl Default for PulseRegion {
    fn default() -> Self {
        Self(Vec4::new(0.0, 0.0, 1.0, 1.0))
    }
}

impl PulseRegion {
    /// The texel box `min`..`max` of a `size` texture.
    pub(super) fn of_texels(min: Vec2, max: Vec2, size: UVec2) -> Self {
        let size = size.max(UVec2::ONE).as_vec2();
        let min = (min / size).clamp(Vec2::ZERO, Vec2::ONE);
        let max = (max / size).clamp(Vec2::ZERO, Vec2::ONE);
        Self(Vec4::new(min.x, min.y, max.x, max.y))
    }
}

/// The open sub-target cursor, also under a chat line.
pub(super) fn open_cursor(mode: Option<&InputMode>) -> Option<&SubTargetState> {
    match mode {
        Some(InputMode::SubTarget(state)) => Some(state),
        Some(InputMode::Chat(buffer)) => buffer.under_sub_target.as_deref(),
        _ => None,
    }
}

/// The sub-target candidate while a sub-target cursor is open, else the main target.
fn pulse_actor(mode: Option<&InputMode>, target: Option<u32>) -> Option<u32> {
    open_cursor(mode)
        .and_then(|cursor| cursor.candidate)
        .or(target)
}

pub(super) fn step_nameplate_pulse(
    mode: Option<Res<InputMode>>,
    target: Option<Res<Target>>,
    time: Option<Res<Time>>,
    mut clock: Local<PulseClock>,
    mut pulse: ResMut<NameplatePulse>,
) {
    if time.is_some_and(|time| clock.steps(time.delta_secs())) {
        pulse.frame = pulse.frame.wrapping_add(1);
    }
    pulse.actor = pulse_actor(mode.as_deref(), target.and_then(|target| target.id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::SubTargetAction;

    fn cursor_on(candidate: u32) -> InputMode {
        let mut state = SubTargetState::open(SubTargetAction::PickSub, 0, InputMode::World);
        state.candidate = Some(candidate);
        InputMode::SubTarget(state)
    }

    #[test]
    fn the_pulse_moves_to_the_sub_target_candidate_and_back() {
        assert_eq!(pulse_actor(Some(&InputMode::World), Some(7)), Some(7));
        assert_eq!(pulse_actor(Some(&cursor_on(9)), Some(7)), Some(9));
        assert_eq!(pulse_actor(Some(&InputMode::World), Some(7)), Some(7));
        assert_eq!(pulse_actor(Some(&InputMode::World), None), None);
    }

    /// The counter after `seconds` of frames at `fps`.
    fn counted(fps: u32, seconds: u32) -> u32 {
        let mut app = App::new();
        app.init_resource::<NameplatePulse>()
            .init_resource::<Time>()
            .add_systems(Update, step_nameplate_pulse);
        for _ in 0..fps * seconds {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f64(1.0 / f64::from(fps)));
            app.update();
        }
        app.world().resource::<NameplatePulse>().frame
    }

    #[test]
    fn the_counter_steps_once_a_frame_and_at_most_thirty_times_a_second() {
        assert_eq!(counted(15, 4), 60, "once a frame below 30 FPS");
        assert_eq!(counted(30, 4), 120);
        for fps in [60, 144] {
            let steps = counted(fps, 4);
            assert!((119..=121).contains(&steps), "{fps} FPS counted {steps}");
        }
    }

    #[test]
    fn a_pulse_cycle_is_solid_for_13_of_its_22_and_a_half_frames_and_dips_to_half() {
        // Two cycles, the 45 frames after which the sampled angles repeat.
        let alphas: Vec<f32> = (0..45).map(pulse_alpha).collect();
        let solid = alphas.iter().filter(|alpha| **alpha == 1.0).count();
        assert_eq!(solid, 26);
        let lowest = alphas.iter().copied().fold(1.0, f32::min);
        assert!((lowest - 0.496).abs() < 0.002, "{lowest}");
    }

    #[test]
    fn a_texel_box_becomes_texture_coordinates() {
        let region = PulseRegion::of_texels(
            Vec2::new(10.0, 5.0),
            Vec2::new(90.0, 45.0),
            UVec2::new(100, 50),
        );
        assert_eq!(region.0, Vec4::new(0.1, 0.1, 0.9, 0.9));
    }
}
