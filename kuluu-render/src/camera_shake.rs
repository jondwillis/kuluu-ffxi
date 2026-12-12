//! Camera shake from particle sec3 0x5F generators.
//!
//! One system owns the view jitter. Rumble sources report a per-frame request
//! (`strength × camera factor`) into [`CameraShakeState`]. A fixed 30 Hz tick
//! turns the requests into a displacement that alternates sign each tick, and
//! [`camera_shake_system`] rotates the operator camera by it after the camera
//! pose is solved. The eye never moves.
//!
//! The rules follow the Comet observation of
//! `docs/effects-screen-shake-comet-reference-survey-implement-eccc-w3-20261212.json`
//! (3.8 s of shake, amplitude steps of request/8 up to 0.031875, displacement
//! peak near 0.054). Units are the reference's: the displacement is a small
//! rotation, applied as radians about the camera's right axis. The jitter
//! scale `JITTER_BASE + JITTER_SPREAD × factor` is calibrated to the sampled
//! peak, not read from a source rule.

use bevy::prelude::*;

use crate::camera::OperatorCamera;
use crate::effect_filter::EffectFilter;

/// The shake state advances at the reference's 30 fps sampling rate, not per rendered frame.
pub const SHAKE_TICK_HZ: f32 = 30.0;
const SHAKE_TICK_SECS: f32 = 1.0 / SHAKE_TICK_HZ;
/// A request raises the amplitude step to `request / STEP_DIVISOR`.
const STEP_DIVISOR: f32 = 8.0;
/// Amplitude lost per tick once the request falls below it (Comet tail, about 0.0007).
const DECAY_PER_TICK: f32 = 0.0007;
/// The shake ends below this amplitude.
const STOP_THRESHOLD: f32 = 0.0001;
/// Ticks one frame may run at most, so a stalled frame does not replay a long shake.
const MAX_TICKS_PER_FRAME: u32 = 4;
const JITTER_BASE: f32 = 0.7;
const JITTER_SPREAD: f32 = 0.5;

/// The camera shake state and the request collected this frame.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct CameraShakeState {
    /// Strongest request reported since the last tick.
    request: f32,
    amplitude: f32,
    step: f32,
    positive: bool,
    displacement: f32,
    tick_clock: f32,
    rng: u32,
}

impl Default for CameraShakeState {
    fn default() -> Self {
        Self {
            request: 0.0,
            amplitude: 0.0,
            step: 0.0,
            positive: false,
            displacement: 0.0,
            tick_clock: 0.0,
            rng: 0x9E37_79B9,
        }
    }
}

impl CameraShakeState {
    /// Reports one shake request. The strongest request of a tick wins.
    pub fn request(&mut self, amount: f32) {
        if amount > self.request {
            self.request = amount;
        }
    }

    /// The signed rotation the camera takes now, in radians.
    pub fn displacement(&self) -> f32 {
        self.displacement
    }

    /// Whether the shake is running.
    pub fn is_active(&self) -> bool {
        self.amplitude > 0.0
    }

    /// Stops the shake and drops pending requests.
    pub fn reset(&mut self) {
        let rng = self.rng;
        *self = Self::default();
        self.rng = rng;
    }

    fn next_factor(&mut self) -> f32 {
        // xorshift32: a repeatable 0.1 to 2.0 factor per tick.
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        0.1 + 1.9 * (self.rng as f32 / u32::MAX as f32)
    }

    /// One 30 Hz tick with the pending request, which it consumes.
    fn tick(&mut self) {
        let request = std::mem::take(&mut self.request);
        let target = request / STEP_DIVISOR;
        if target > self.step {
            self.step = target;
        }
        if self.amplitude < target {
            self.amplitude = (self.amplitude + self.step).min(target);
        } else {
            self.amplitude = (self.amplitude - DECAY_PER_TICK).max(target);
        }
        if self.amplitude < STOP_THRESHOLD && target < STOP_THRESHOLD {
            self.amplitude = 0.0;
            self.step = 0.0;
            self.displacement = 0.0;
            return;
        }
        self.positive = !self.positive;
        let sign = if self.positive { 1.0 } else { -1.0 };
        let jitter = JITTER_BASE + JITTER_SPREAD * self.next_factor();
        self.displacement = sign * self.amplitude * jitter;
    }

    /// Advances by `dt` seconds of rendered time, in whole ticks.
    fn advance(&mut self, dt: f32) {
        self.tick_clock += dt;
        let mut ticks = 0;
        while self.tick_clock >= SHAKE_TICK_SECS && ticks < MAX_TICKS_PER_FRAME {
            self.tick_clock -= SHAKE_TICK_SECS;
            self.tick();
            ticks += 1;
        }
        self.tick_clock = self.tick_clock.min(SHAKE_TICK_SECS);
    }
}

/// Rotation before and after the shake, as this system left them last frame.
#[derive(Default)]
pub struct AppliedShake(Option<(Quat, Quat)>);

impl AppliedShake {
    /// The pose the camera solved, with last frame's shake taken out when the
    /// camera system left the rotation alone.
    fn solved(&self, current: Quat) -> Quat {
        match self.0 {
            Some((pre, post)) if current == post => pre,
            _ => current,
        }
    }
}

/// Rotates the operator camera about its right axis by the shake displacement,
/// after the camera pose is solved.
///
/// A camera system that rewrites the rotation each frame already dropped last
/// frame's shake. A rotation still equal to the applied one is rewound first,
/// so the shake never accumulates.
pub fn camera_shake_system(
    time: Res<Time>,
    filter: Option<Res<EffectFilter>>,
    mut state: ResMut<CameraShakeState>,
    mut applied: Local<AppliedShake>,
    mut cameras: Query<&mut Transform, With<OperatorCamera>>,
) {
    let Ok(mut xf) = cameras.single_mut() else {
        state.reset();
        applied.0 = None;
        return;
    };
    let base = applied.solved(xf.rotation);
    if filter.is_some_and(|f| f.is_screen_shaking_suppressed()) {
        state.reset();
    } else {
        state.advance(time.delta_secs());
    }
    if state.displacement() == 0.0 {
        if base != xf.rotation {
            xf.rotation = base;
        }
        applied.0 = None;
        return;
    }
    let shaken = base * Quat::from_rotation_x(state.displacement());
    xf.rotation = shaken;
    applied.0 = Some((base, shaken));
}

/// Registers the camera shake owner.
pub struct CameraShakePlugin;

impl Plugin for CameraShakePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraShakeState>().add_systems(
            Update,
            camera_shake_system
                .after(crate::ActorPresentationSet::Camera)
                .after(crate::rumble::update_rumble_system),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(state: &mut CameraShakeState, requests: &[f32]) -> Vec<f32> {
        requests
            .iter()
            .map(|r| {
                state.request(*r);
                state.tick();
                state.displacement()
            })
            .collect()
    }

    #[test]
    fn idle_state_has_no_displacement() {
        let mut s = CameraShakeState::default();
        assert_eq!(run(&mut s, &[0.0; 5]), vec![0.0; 5]);
        assert!(!s.is_active());
    }

    #[test]
    fn first_request_sets_step_to_an_eighth_and_alternates_sign() {
        let mut s = CameraShakeState::default();
        let d = run(&mut s, &[0.001; 4]);
        assert!((s.step - 0.000125).abs() < 1e-9);
        assert!(d[0] > 0.0 && d[1] < 0.0 && d[2] > 0.0 && d[3] < 0.0);
    }

    #[test]
    fn amplitude_ramps_by_the_step_up_to_the_request_cap() {
        let mut s = CameraShakeState::default();
        s.request(0.001);
        s.tick();
        assert!((s.amplitude - 0.000125).abs() < 1e-8);
        // Request 0.255 caps the amplitude at 0.031875.
        for _ in 0..3 {
            s.request(0.255);
            s.tick();
        }
        assert!((s.amplitude - 0.031875).abs() < 1e-6);
        s.request(0.255);
        s.tick();
        assert!((s.amplitude - 0.031875).abs() < 1e-6, "holds at the cap");
    }

    #[test]
    fn a_larger_request_raises_the_step() {
        let mut s = CameraShakeState::default();
        run(&mut s, &[0.001, 0.008]);
        assert!((s.step - 0.001).abs() < 1e-9);
    }

    #[test]
    fn amplitude_decays_when_requests_stop_and_ends_below_threshold() {
        let mut s = CameraShakeState::default();
        run(&mut s, &[0.255; 5]);
        let peak = s.amplitude;
        run(&mut s, &[0.0]);
        assert!((peak - s.amplitude - DECAY_PER_TICK).abs() < 1e-7);
        for _ in 0..80 {
            run(&mut s, &[0.0]);
        }
        assert!(!s.is_active());
        assert_eq!(s.displacement(), 0.0);
    }

    #[test]
    fn comet_like_request_envelope_matches_the_reference_peak_and_duration() {
        // Request ramps 0.001 to 0.0675 over 37 ticks, holds 0.255 for 30 ticks,
        // falls linearly to zero over 40 ticks (the sampled Comet timeline).
        let mut requests = Vec::new();
        for i in 0..37 {
            requests.push(0.001 + 0.0665 * i as f32 / 36.0);
        }
        requests.extend([0.255; 30]);
        for i in 0..40 {
            requests.push(0.255 * (1.0 - i as f32 / 40.0));
        }
        requests.extend([0.0; 60]);
        let mut s = CameraShakeState::default();
        let d = run(&mut s, &requests);
        let peak = d.iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        assert!((0.0405..=0.0675).contains(&peak), "peak {peak}");
        let last = d.iter().rposition(|v| *v != 0.0).unwrap();
        let secs = (last + 1) as f32 / SHAKE_TICK_HZ;
        assert!((3.3..=4.3).contains(&secs), "duration {secs}");
        let live: Vec<f32> = d.iter().copied().filter(|v| *v != 0.0).collect();
        assert!(live.windows(2).all(|w| w[0] * w[1] < 0.0), "alternates");
    }

    #[test]
    fn advance_runs_whole_ticks_and_caps_a_stalled_frame() {
        let mut s = CameraShakeState::default();
        s.request(0.255);
        s.advance(1.0 / 30.0 * 0.5);
        assert_eq!(s.amplitude, 0.0);
        s.advance(1.0 / 30.0 * 0.6);
        assert!(s.amplitude > 0.0);
        let mut s2 = CameraShakeState::default();
        s2.request(0.001);
        s2.advance(5.0);
        assert!(s2.tick_clock <= SHAKE_TICK_SECS);
    }

    fn app_with_camera(suppressed: bool) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(EffectFilter::default().screen_shaking_suppressed(suppressed))
            .init_resource::<CameraShakeState>()
            .add_systems(Update, camera_shake_system);
        app.world_mut()
            .spawn((OperatorCamera, Transform::default()));
        app
    }

    fn camera_rotation(app: &mut App) -> Quat {
        app.world_mut()
            .query_filtered::<&Transform, With<OperatorCamera>>()
            .single(app.world())
            .unwrap()
            .rotation
    }

    fn frame(app: &mut App, request: f32) {
        app.world_mut()
            .resource_mut::<CameraShakeState>()
            .request(request);
        std::thread::sleep(std::time::Duration::from_millis(35));
        app.update();
    }

    #[test]
    fn rotation_shakes_without_accumulating_and_returns_to_the_solved_pose() {
        let mut app = app_with_camera(false);
        for _ in 0..30 {
            frame(&mut app, 0.255);
        }
        let angle = camera_rotation(&mut app).angle_between(Quat::IDENTITY);
        assert!(angle > 0.0 && angle < 0.1, "angle {angle}");
        for _ in 0..70 {
            frame(&mut app, 0.0);
        }
        assert_eq!(camera_rotation(&mut app), Quat::IDENTITY);
    }

    #[test]
    fn screen_shaking_row_on_leaves_the_camera_untouched() {
        let mut app = app_with_camera(true);
        for _ in 0..10 {
            frame(&mut app, 0.255);
        }
        assert_eq!(camera_rotation(&mut app), Quat::IDENTITY);
        assert!(!app.world().resource::<CameraShakeState>().is_active());
    }

    #[test]
    fn plugin_omitted_leaves_the_camera_unchanged() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.world_mut()
            .spawn((OperatorCamera, Transform::default()));
        app.update();
        assert_eq!(camera_rotation(&mut app), Quat::IDENTITY);
    }
}
