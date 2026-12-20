//! Camera shake from particle sec3 0x5F generators.
//!
//! Rumble sources report a request (`strength x camera factor`) into
//! [`CameraShakeState`] each frame. The state is a displacement, a step and a
//! random multiplier. [`camera_shake_advance_system`] moves the displacement
//! toward zero once per rendered frame, before that frame's requests.
//! [`camera_shake_system`] then tilts the look direction of the operator
//! camera after the camera pose is solved. The eye never moves.
//!
//! The rules are the recorded ones in
//! `docs/effects-screen-shake-rules-static-research-20261212.md`, checked
//! against the Comet trace of
//! `docs/effects-screen-shake-comet-reference-survey-implement-eccc-w3-20261212.json`.

use bevy::prelude::*;

use crate::camera::OperatorCamera;

/// The frame delta is counted in these ticks per second.
pub(crate) const TICKS_PER_SEC: f32 = 60.0;
/// One frame advances at most this many ticks.
const MAX_TICKS_PER_FRAME: f32 = 8.0;
/// A request above this multiple of the step magnitude raises the step.
const STEP_RAISE_RATIO: f32 = 2.0;
/// The step becomes `request / STEP_DIVISOR`.
const STEP_DIVISOR: f32 = 8.0;
/// Displacement kept at each reversal.
const REVERSAL_DECAY: f32 = 0.86;
/// The shake stops at a reversal when displacement and step are both below this.
const STOP_THRESHOLD: f32 = 1e-4;
/// The random multiplier is drawn uniformly from `[0, MULTIPLIER_RANGE)`.
const MULTIPLIER_RANGE: f32 = 2.0;

/// Whole ticks one frame advances: the delta in 60 Hz ticks, clamped to 1..=8, truncated.
pub fn frame_ticks(delta_secs: f32) -> f32 {
    (delta_secs * TICKS_PER_SEC)
        .clamp(1.0, MAX_TICKS_PER_FRAME)
        .trunc()
}

/// The camera shake state.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct CameraShakeState {
    displacement: f32,
    step: f32,
    multiplier: f32,
    rng: u32,
}

impl Default for CameraShakeState {
    fn default() -> Self {
        Self {
            displacement: 0.0,
            step: 0.0,
            multiplier: 1.0,
            rng: 0x9E37_79B9,
        }
    }
}

impl CameraShakeState {
    /// Accepts one request. Several requests in a frame apply in sequence.
    pub fn request(&mut self, amount: f32) {
        if self.step == 0.0 {
            self.multiplier = 1.0;
            self.displacement = amount;
        }
        if amount > STEP_RAISE_RATIO * self.step.abs() {
            self.step = amount / STEP_DIVISOR;
        }
    }

    /// The signed displacement now.
    pub fn displacement(&self) -> f32 {
        self.displacement
    }

    /// The displacement times the random multiplier: the amount added to the vertical
    /// component of the unit look direction.
    pub fn view_offset(&self) -> f32 {
        self.displacement * self.multiplier
    }

    /// Whether the shake is running.
    pub fn is_active(&self) -> bool {
        self.displacement != 0.0 || self.step != 0.0
    }

    /// Stops the shake.
    pub fn reset(&mut self) {
        let rng = self.rng;
        *self = Self::default();
        self.rng = rng;
    }

    fn next_multiplier(&mut self) -> f32 {
        // xorshift32 mapped to [0, 2).
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        MULTIPLIER_RANGE * (self.rng >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Moves the displacement toward zero by `ticks x step` in one move.
    pub fn advance(&mut self, ticks: f32) {
        if !self.is_active() {
            return;
        }
        let from_positive = self.displacement > 0.0;
        let moved = if from_positive {
            self.displacement - ticks * self.step
        } else {
            self.displacement + ticks * self.step
        };
        let reversed = if from_positive {
            moved < 0.0
        } else {
            moved > 0.0
        };
        if !reversed {
            self.displacement = moved;
            return;
        }
        if moved.abs() < STOP_THRESHOLD && self.step.abs() < STOP_THRESHOLD {
            self.displacement = 0.0;
            self.step = 0.0;
            return;
        }
        self.displacement = moved * REVERSAL_DECAY;
        self.step = self.displacement.abs() / STEP_DIVISOR;
        self.multiplier = self.next_multiplier();
    }
}

/// Tilts a rotation's look direction by adding `offset` to the world-vertical component of
/// the unit look vector and normalising. The up vector is not otherwise touched.
pub fn tilt_look(rotation: Quat, offset: f32) -> Quat {
    let look = rotation * Vec3::NEG_Z;
    let tilted = (look + Vec3::Y * offset).normalize_or_zero();
    if tilted == Vec3::ZERO {
        return rotation;
    }
    Quat::from_rotation_arc(look, tilted) * rotation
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

/// Advances the shake once per rendered frame. It runs before the rumble sources add
/// this frame's requests.
pub fn camera_shake_advance_system(time: Res<Time>, mut state: ResMut<CameraShakeState>) {
    let ticks = frame_ticks(time.delta_secs());
    state.advance(ticks);
    if state.is_active() {
        debug!(
            "shake state: ticks={ticks} displacement={:.5} step={:.5} multiplier={:.3}",
            state.displacement, state.step, state.multiplier
        );
    }
}

/// Tilts the operator camera's look direction by the shake, after the camera pose is solved.
///
/// A camera system that rewrites the rotation each frame already dropped last
/// frame's shake. A rotation still equal to the applied one is rewound first,
/// so the shake never accumulates.
pub fn camera_shake_system(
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
    if state.view_offset() == 0.0 {
        if base != xf.rotation {
            xf.rotation = base;
        }
        applied.0 = None;
        return;
    }
    let shaken = tilt_look(base, state.view_offset());
    xf.rotation = shaken;
    applied.0 = Some((base, shaken));
}

/// Registers the camera shake owner.
pub struct CameraShakePlugin;

impl Plugin for CameraShakePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraShakeState>().add_systems(
            Update,
            (
                camera_shake_advance_system.before(crate::rumble::update_rumble_system),
                camera_shake_system
                    .after(kuluu_render_core::schedule_sets::ActorPresentationSet::Camera)
                    .after(crate::rumble::update_rumble_system),
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMET: &str = include_str!(
        "../../docs/effects-screen-shake-comet-reference-survey-implement-eccc-w3-20261212.json"
    );

    #[test]
    fn idle_state_ignores_advance() {
        let mut s = CameraShakeState::default();
        s.advance(3.0);
        assert!(!s.is_active());
        assert_eq!(s.displacement(), 0.0);
    }

    #[test]
    fn idle_request_sets_displacement_multiplier_and_step() {
        let mut s = CameraShakeState {
            multiplier: 0.4,
            ..Default::default()
        };
        s.request(0.001);
        assert_eq!(s.displacement(), 0.001);
        assert_eq!(s.multiplier, 1.0);
        assert!((s.step - 0.000125).abs() < 1e-9);
    }

    #[test]
    fn a_request_raises_the_step_only_above_twice_its_magnitude() {
        let mut s = CameraShakeState::default();
        s.request(0.008);
        s.request(0.002);
        assert!((s.step - 0.001).abs() < 1e-9, "not above 2 x step");
        s.request(0.0021);
        assert!((s.step - 0.0021 / 8.0).abs() < 1e-9);
        assert_eq!(s.displacement(), 0.008, "only an idle camera sets it");
    }

    #[test]
    fn advance_moves_by_ticks_times_step_in_one_move() {
        let mut s = CameraShakeState::default();
        s.request(0.008);
        s.advance(3.0);
        assert!((s.displacement() - 0.005).abs() < 1e-9);
    }

    #[test]
    fn a_reversal_decays_by_0_86_and_redraws_the_multiplier() {
        let mut s = CameraShakeState::default();
        s.request(0.008);
        s.advance(10.0);
        // 0.008 - 0.010 = -0.002, kept at 0.86.
        assert!((s.displacement() + 0.00172).abs() < 1e-8);
        assert!((s.step - 0.00172 / 8.0).abs() < 1e-9);
        assert!((0.0..2.0).contains(&s.multiplier) && s.multiplier != 1.0);
        s.advance(10.0);
        assert!(s.displacement() > 0.0, "alternates sign");
    }

    #[test]
    fn a_small_reversal_stops_the_shake() {
        let mut s = CameraShakeState::default();
        s.request(0.0004);
        s.advance(9.0);
        assert!(!s.is_active());
        assert_eq!(s.view_offset(), 0.0);
    }

    #[test]
    fn multiplier_draws_stay_in_zero_to_two() {
        let mut s = CameraShakeState::default();
        let draws: Vec<f32> = (0..2000).map(|_| s.next_multiplier()).collect();
        assert!(draws.iter().all(|m| (0.0..2.0).contains(m)));
        assert!(draws.iter().any(|m| *m < 0.1) && draws.iter().any(|m| *m > 1.9));
    }

    #[test]
    fn frame_ticks_clamp_and_truncate() {
        assert_eq!(frame_ticks(0.001), 1.0);
        assert_eq!(frame_ticks(0.034), 2.0);
        assert_eq!(frame_ticks(0.060), 3.0);
        assert_eq!(frame_ticks(5.0), 8.0);
    }

    #[test]
    fn tilt_adds_to_the_vertical_component_of_the_unit_look() {
        let level = Quat::IDENTITY;
        let look = tilt_look(level, 0.05) * Vec3::NEG_Z;
        assert!((look.length() - 1.0).abs() < 1e-6);
        assert!((look.y - 0.05 / (1.0f32 + 0.0025).sqrt()).abs() < 1e-6);
        assert_eq!(tilt_look(level, 0.0), level);
    }

    /// Replays every frame transition of the w3 Comet trace. Each frame starts from the
    /// sampled state, advances by a whole tick count, and then accepts the request the
    /// sampled step implies. The sampler stamps frames with its own clock, which differs
    /// from the camera's tick count by up to a tick and a half, so a transition may use any
    /// whole tick count within that distance of its time step.
    #[test]
    fn replays_the_w3_comet_trace() {
        let doc: serde_json::Value = serde_json::from_str(COMET).unwrap();
        let rows = doc["cases"][0]["timeline"].as_array().unwrap();
        assert_eq!(rows.len(), 97);
        let f = |row: &serde_json::Value, i: usize| row[i].as_f64().unwrap() as f32;
        let mut requests = 0;
        for pair in rows.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            let raw = (f(b, 0) - f(a, 0)) * TICKS_PER_SEC;
            let fit = (1..=4).find_map(|ticks| {
                let mut s = CameraShakeState {
                    displacement: f(a, 1),
                    step: f(a, 2),
                    ..Default::default()
                };
                s.advance(ticks as f32);
                let near = (ticks as f32 - raw).abs() < 1.4;
                (near && (s.displacement() - f(b, 1)).abs() < 8e-5).then_some(s)
            });
            let mut s = fit.unwrap_or_else(|| panic!("no tick count fits t={}", f(b, 0)));
            if (s.step - f(b, 2)).abs() > 3e-5 {
                s.request(8.0 * f(b, 2));
                requests += 1;
            }
            assert!(
                (s.step - f(b, 2)).abs() < 3e-5,
                "t={} step {} vs {}",
                f(b, 0),
                s.step,
                f(b, 2)
            );
        }
        assert!(requests > 20, "the ramp and cap are requests: {requests}");
    }

    fn app_with_camera() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<CameraShakeState>()
            .add_systems(
                Update,
                (camera_shake_advance_system, camera_shake_system).chain(),
            );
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

    #[test]
    fn rotation_shakes_without_accumulating_and_returns_to_the_solved_pose() {
        let mut app = app_with_camera();
        app.world_mut()
            .resource_mut::<CameraShakeState>()
            .request(0.02);
        let mut moved = false;
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(17));
            app.update();
            moved |= camera_rotation(&mut app) != Quat::IDENTITY;
        }
        assert!(moved);
        assert!(!app.world().resource::<CameraShakeState>().is_active());
        assert_eq!(camera_rotation(&mut app), Quat::IDENTITY);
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
