//! Gamepad vibration and camera shake requests for particle generators that carry the
//! sec2 0x82 / sec3 0x5F pair (research/xim ParticleInitializers.kt CameraShakeSetup,
//! ParticleUpdaters.kt CameraShakeUpdater), and the party-chat call pulse. The reference feeds
//! shake and rumble from the element; the shake itself lives in `camera_shake.rs`. The Config >
//! Effects Screen shaking row (bit 17) skips the element, so it silences both; call pulses
//! ignore it. The strength per frame is the raw track sample times the track's base value, the
//! camera-distance falloff and 255. The reference Comet trace in
//! docs/effects-screen-shake-comet-reference-survey-implement-eccc-w3-20261212.json shows raw
//! samples: strength 55 at track value 0.22, not the PS2-doubled 111. The motor rule, the call
//! pulse and their sources are sections 2 and 3 of
//! docs/controller-vibration-research-20261202.md. bevy_gilrs' PostUpdate handler turns the
//! requests into gilrs force feedback.

use std::time::Duration;

use bevy::ecs::message::MessageWriter;
use bevy::input::gamepad::{Gamepad, GamepadRumbleIntensity, GamepadRumbleRequest};
use bevy::prelude::*;
use bevy::window::WindowFocused;

use crate::camera::OperatorCamera;
use crate::camera_shake::{frame_ticks, CameraShakeState, TICKS_PER_SEC};
use crate::system_sound::{CallTagPlugin, CallTagReceived, CallTagSet};
use kuluu_render_core::components::IsSelf;
use kuluu_render_core::effect_filter::EffectFilter;
use kuluu_render_core::input_feedback_settings::InputFeedbackSettings;
use kuluu_render_core::snapshot::SceneState;
pub use kuluu_render_effects::particle_sim::rumble_source::{distance_falloff, RumbleSource};
use kuluu_render_effects::scheduler_runtime::ActionTarget;
use kuluu_snapshot::{PartyCallKind, SceneSnapshot, Vec3 as Vec3f};

/// Ticks between two motor values (reference hold counter).
const SEND_HOLD_TICKS: f32 = 5.0;
/// A doubled level below this is silence.
const MIN_DOUBLED_LEVEL: f32 = 10.0;
const MAX_DOUBLED_LEVEL: f32 = 256.0;
/// One Add request outlives the hold window, so the pad never goes quiet between two sends;
/// each send's Stop+Add replaces it.
const RUMBLE_REQUEST_DURATION_MS: u64 = 250;

/// The call pulse lasts this many ticks (2 s).
const CALL_PULSE_TICKS: f32 = 120.0;
/// The pulse is on while this bit of the truncated remaining ticks is set.
const CALL_PULSE_ON_BIT: i32 = 32;
/// What the pulse adds to the frame's strength while on.
const CALL_PULSE_STRENGTH: f32 = 60.0;
/// `<ncallN>` reaches a sender whose squared integer distance is below this (4 yalms).
const NEAR_CALL_DIST_SQ: i32 = 16;

/// The motor value for one frame's summed strength: double it, drop it below 10, clamp at 256,
/// then scale to the 16-bit motor range, whose peak here is 40000.
pub fn motor_value(strength: f32) -> u16 {
    let doubled = strength.max(0.0) * 2.0;
    if doubled < MIN_DOUBLED_LEVEL {
        return 0;
    }
    let level = doubled.min(MAX_DOUBLED_LEVEL) as u32;
    u16::try_from(level * 10_000 / 256 * 4).unwrap_or(u16::MAX)
}

/// Whole 60 Hz ticks this frame advances the rumble clocks. The fraction a frame does not
/// count carries to the next one, so a jittery 30 FPS frame still counts two ticks on average.
#[derive(Resource, Debug, Default)]
pub struct RumbleClock {
    pub ticks: f32,
    carry: f32,
}

impl RumbleClock {
    fn advance(&mut self, delta_secs: f32) {
        let due = delta_secs * TICKS_PER_SEC + self.carry;
        self.ticks = frame_ticks(due / TICKS_PER_SEC);
        self.carry = (due - self.ticks).clamp(0.0, 1.0);
    }
}

fn tick_rumble_clock(time: Res<Time>, mut clock: ResMut<RumbleClock>) {
    clock.advance(time.delta_secs());
}

/// The strength the frame's sources summed, cleared by the motor output.
#[derive(Resource, Debug, Default)]
pub struct RumbleFrame {
    strength: f32,
}

/// The pulse a call tag starts. One pulse runs at a time.
#[derive(Resource, Debug, Default)]
pub struct CallPulse {
    remaining: f32,
}

impl CallPulse {
    /// Starts a pulse unless one is running.
    pub fn start(&mut self) {
        if self.remaining <= 0.0 {
            self.remaining = CALL_PULSE_TICKS;
        }
    }

    /// Advances by `ticks` and reports the strength the pulse adds this frame.
    pub fn advance(&mut self, ticks: f32) -> f32 {
        if self.remaining <= 0.0 {
            return 0.0;
        }
        self.remaining -= ticks;
        if self.remaining > 0.0 && self.remaining as i32 & CALL_PULSE_ON_BIT != 0 {
            CALL_PULSE_STRENGTH
        } else {
            0.0
        }
    }
}

/// What the motors were last told.
#[derive(Resource, Debug, Default)]
pub struct MotorState {
    hold: f32,
    sent: u16,
    /// A window had focus. A window that never had it does not gate the motors.
    had_focus: bool,
    focus_lost: bool,
}

impl MotorState {
    /// The value to send this frame, or `None` while the hold window runs. A frame inside the
    /// window is discarded, as in the reference.
    fn advance(&mut self, strength: f32, ticks: f32) -> Option<u16> {
        if self.hold > 0.0 {
            self.hold -= ticks;
            if self.hold > 0.0 {
                return None;
            }
        }
        self.hold = SEND_HOLD_TICKS;
        Some(motor_value(strength))
    }
}

/// Whether an `<ncallN>` from a character at `sender` reaches a player at `me`. The distance is
/// the integer one on the ground plane, x and y.
fn near_call_reaches(sender: Vec3f, me: Vec3f) -> bool {
    let (dx, dy) = ((sender.x - me.x) as i32, (sender.y - me.y) as i32);
    dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)) < NEAR_CALL_DIST_SQ
}

/// Whether a call tag from `sender` pulses the controller.
fn call_pulses(kind: PartyCallKind, sender: Option<&str>, snapshot: &SceneSnapshot) -> bool {
    match kind {
        PartyCallKind::Call => true,
        PartyCallKind::Silent => false,
        PartyCallKind::Near => sender.is_none_or(|sender| {
            snapshot.entities.iter().any(|e| {
                e.name.as_deref() == Some(sender) && near_call_reaches(e.pos, snapshot.self_pos.pos)
            })
        }),
    }
}

/// Advances every rumble generator, sums its strength into [`RumbleFrame`] and requests its
/// camera shake.
pub fn update_rumble_system(
    clock: Res<RumbleClock>,
    filter: Option<Res<EffectFilter>>,
    cutscene: Option<Res<crate::cutscene::CutsceneMode>>,
    mut shake: Option<ResMut<CameraShakeState>>,
    mut frame: ResMut<RumbleFrame>,
    q_cam: Query<&Transform, With<OperatorCamera>>,
    q_relation: Query<(Has<IsSelf>, Option<&ActionTarget>)>,
    mut q_rumble: Query<(Entity, &Transform, &mut RumbleSource)>,
    mut commands: Commands,
) {
    let Ok(cam) = q_cam.single() else {
        return;
    };
    // An event in progress forces the element to run even with the row ON.
    let shaking_suppressed = filter.is_some_and(|f| f.is_screen_shaking_suppressed())
        && !cutscene.is_some_and(|c| c.active);
    let is_self = |e: Option<Entity>| e.is_some_and(|e| q_relation.get(e).is_ok_and(|(s, _)| s));
    for (entity, xf, mut src) in q_rumble.iter_mut() {
        if let Some((rule, caster)) = src.scale_rule.take() {
            let target = src.scale_target.or_else(|| {
                caster
                    .and_then(|c| q_relation.get(c).ok())
                    .and_then(|(_, t)| t.and_then(|t| t.0))
            });
            src.generator_scale = rule.base_value(is_self(caster), is_self(target));
        }
        src.age_secs += clock.ticks / TICKS_PER_SEC;
        let progress = src.age_secs / src.duration_secs;
        if progress >= 1.0 {
            commands.entity(entity).despawn();
            continue;
        }
        if shaking_suppressed {
            continue;
        }
        let dist = cam.translation.distance(xf.translation);
        let sample = src.envelope.sample(progress);
        let falloff = src.falloff(dist);
        let strength = src.strength(sample, falloff);
        frame.strength += strength;
        debug!(
            "rumble source: sample={sample:.4} base={:.3} falloff={falloff:.3} dist={dist:.2} progress={progress:.3} strength={strength}",
            src.generator_scale
        );
        if let (Some(shake), Some(request)) = (shake.as_mut(), src.shake_request(strength)) {
            debug!("shake request: {request:.5}");
            shake.request(request);
        }
    }
}

fn update_call_pulse(
    clock: Res<RumbleClock>,
    scene: Option<Res<SceneState>>,
    mut tags: MessageReader<CallTagReceived>,
    mut pulse: ResMut<CallPulse>,
    mut frame: ResMut<RumbleFrame>,
) {
    for tag in tags.read() {
        if scene
            .as_ref()
            .is_some_and(|s| call_pulses(tag.kind, tag.sender.as_deref(), &s.snapshot))
        {
            pulse.start();
        }
    }
    frame.strength += pulse.advance(clock.ticks);
}

/// Sends the frame's summed strength to every pad every five ticks. Disabled vibration, a lost
/// window focus or an app exit stops the motors at once.
fn drive_motors(
    settings: Res<InputFeedbackSettings>,
    clock: Res<RumbleClock>,
    mut focus: MessageReader<WindowFocused>,
    mut exit: MessageReader<AppExit>,
    mut frame: ResMut<RumbleFrame>,
    mut motors: ResMut<MotorState>,
    q_pads: Query<Entity, With<Gamepad>>,
    mut requests: MessageWriter<GamepadRumbleRequest>,
) {
    let strength = std::mem::take(&mut frame.strength);
    for event in focus.read() {
        motors.focus_lost = !event.focused && motors.had_focus;
        motors.had_focus |= event.focused;
    }
    let exiting = exit.read().count() != 0;
    if !settings.vibration || motors.focus_lost || exiting {
        if std::mem::take(&mut motors.sent) != 0 {
            for pad in q_pads.iter() {
                requests.write(GamepadRumbleRequest::Stop { gamepad: pad });
            }
        }
        motors.hold = 0.0;
        return;
    }
    let Some(value) = motors.advance(strength, clock.ticks) else {
        return;
    };
    // An idle pad is not told to stay idle.
    if value == 0 && motors.sent == 0 {
        return;
    }
    motors.sent = value;
    debug!("rumble send: motor={value} strength={strength}");
    let level = f32::from(value) / f32::from(u16::MAX);
    for pad in q_pads.iter() {
        requests.write(GamepadRumbleRequest::Stop { gamepad: pad });
        if value != 0 {
            requests.write(GamepadRumbleRequest::Add {
                duration: Duration::from_millis(RUMBLE_REQUEST_DURATION_MS),
                intensity: GamepadRumbleIntensity {
                    strong_motor: level,
                    weak_motor: level,
                },
                gamepad: pad,
            });
        }
    }
}

/// Owns controller vibration: the effect generators, the call pulse and the motor output.
pub struct RumblePlugin;

impl Plugin for RumblePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<CallTagPlugin>() {
            app.add_plugins(CallTagPlugin);
        }
        app.init_resource::<RumbleClock>()
            .init_resource::<RumbleFrame>()
            .init_resource::<CallPulse>()
            .init_resource::<MotorState>()
            .add_message::<WindowFocused>()
            .add_systems(
                Update,
                (
                    tick_rumble_clock,
                    update_rumble_system,
                    update_call_pulse,
                    drive_motors,
                )
                    .chain()
                    .after(CallTagSet),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::particle_gen::{KeyFrameTrack, RumbleScale};

    #[test]
    fn motor_value_doubles_drops_below_ten_and_peaks_at_forty_thousand() {
        assert_eq!(motor_value(4.0), 0);
        assert_eq!(motor_value(4.9), 0);
        assert_eq!(motor_value(5.0), 1560);
        assert_eq!(motor_value(60.0), 18748);
        assert_eq!(motor_value(128.0), 40000);
        assert_eq!(motor_value(1020.0), 40000);
    }

    #[test]
    fn clock_keeps_the_ticks_a_jittery_frame_would_truncate() {
        let mut clock = RumbleClock::default();
        let mut total = 0.0;
        for i in 0..60 {
            clock.advance(if i % 2 == 0 { 0.0320 } else { 0.0347 });
            assert_eq!(clock.ticks.fract(), 0.0);
            total += clock.ticks;
        }
        assert!((total - 120.0).abs() <= 1.0, "{total}");
    }

    #[test]
    fn motors_take_a_new_value_every_five_ticks_and_discard_the_window() {
        let mut motors = MotorState::default();
        assert_eq!(motors.advance(60.0, 2.0), Some(18748));
        assert_eq!(motors.advance(128.0, 2.0), None);
        assert_eq!(motors.advance(128.0, 2.0), None);
        assert_eq!(motors.advance(0.0, 2.0), Some(0));
    }

    #[test]
    fn call_pulse_is_two_on_windows_over_two_seconds() {
        let mut pulse = CallPulse::default();
        pulse.start();
        let on: Vec<bool> = (0..130).map(|_| pulse.advance(1.0) > 0.0).collect();
        // Remaining ticks 119..=0, one per frame.
        for (i, lit) in on.iter().enumerate() {
            let remaining = 119 - i as i32;
            assert_eq!(
                *lit,
                (96..=119).contains(&remaining) || (32..=63).contains(&remaining),
                "remaining {remaining}"
            );
        }
        assert_eq!(on.iter().filter(|l| **l).count(), 56);
    }

    #[test]
    fn a_call_while_a_pulse_runs_is_ignored() {
        let mut pulse = CallPulse::default();
        pulse.start();
        pulse.advance(60.0);
        pulse.start();
        assert_eq!(pulse.remaining, 60.0);
    }

    #[test]
    fn near_calls_reach_the_player_and_senders_within_four_yalms() {
        let snapshot = SceneSnapshot::default();
        let at = |x, y| Vec3f { x, y, z: 0.0 };
        assert!(near_call_reaches(at(3.9, 0.0), at(0.0, 0.0)));
        assert!(near_call_reaches(at(3.0, 2.0), at(0.0, 0.0)));
        assert!(!near_call_reaches(at(4.0, 0.0), at(0.0, 0.0)));
        assert!(!near_call_reaches(at(3.0, 3.0), at(0.0, 0.0)));
        let pulses = |kind, sender| call_pulses(kind, sender, &snapshot);
        assert!(pulses(PartyCallKind::Call, Some("Gone")));
        assert!(!pulses(PartyCallKind::Silent, None));
        assert!(pulses(PartyCallKind::Near, None));
        assert!(!pulses(PartyCallKind::Near, Some("Gone")));
    }

    fn output_app() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<InputFeedbackSettings>()
            .init_resource::<RumbleClock>()
            .init_resource::<RumbleFrame>()
            .init_resource::<MotorState>()
            .add_message::<GamepadRumbleRequest>()
            .add_message::<WindowFocused>()
            .add_message::<AppExit>()
            .add_systems(Update, drive_motors);
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        (app, pad)
    }

    fn sent(app: &mut App, strength: f32) -> Vec<f32> {
        app.world_mut().resource_mut::<MotorState>().hold = 0.0;
        app.world_mut().resource_mut::<RumbleFrame>().strength = strength;
        app.update();
        app.world_mut()
            .resource_mut::<Messages<GamepadRumbleRequest>>()
            .drain()
            .map(|r| match r {
                GamepadRumbleRequest::Add { intensity, .. } => intensity.strong_motor,
                GamepadRumbleRequest::Stop { .. } => 0.0,
            })
            .collect()
    }

    #[test]
    fn output_stops_once_and_stays_quiet_while_idle() {
        let (mut app, _) = output_app();
        assert_eq!(sent(&mut app, 0.0), Vec::<f32>::new());
        assert_eq!(sent(&mut app, 128.0), vec![0.0, 40000.0 / 65535.0]);
        assert_eq!(sent(&mut app, 0.0), vec![0.0]);
        assert_eq!(sent(&mut app, 0.0), Vec::<f32>::new());
    }

    #[test]
    fn disabled_vibration_and_lost_focus_stop_the_motors() {
        let (mut app, _) = output_app();
        sent(&mut app, 128.0);
        app.world_mut()
            .resource_mut::<InputFeedbackSettings>()
            .vibration = false;
        assert_eq!(sent(&mut app, 128.0), vec![0.0]);
        assert_eq!(sent(&mut app, 128.0), Vec::<f32>::new());
        app.world_mut()
            .resource_mut::<InputFeedbackSettings>()
            .vibration = true;
        sent(&mut app, 128.0);
        let focus = |app: &mut App, focused| {
            app.world_mut().write_message(WindowFocused {
                window: Entity::PLACEHOLDER,
                focused,
            });
        };
        focus(&mut app, false);
        assert_eq!(
            sent(&mut app, 128.0).len(),
            2,
            "never focused does not gate"
        );
        focus(&mut app, true);
        sent(&mut app, 128.0);
        focus(&mut app, false);
        assert_eq!(sent(&mut app, 128.0), vec![0.0]);
        assert_eq!(sent(&mut app, 128.0), Vec::<f32>::new());
    }

    #[test]
    fn vibration_off_from_the_start_sends_nothing() {
        let (mut app, _) = output_app();
        app.world_mut()
            .resource_mut::<InputFeedbackSettings>()
            .vibration = false;
        assert_eq!(sent(&mut app, 128.0), Vec::<f32>::new());
        assert_eq!(sent(&mut app, 0.0), Vec::<f32>::new());
    }

    #[test]
    fn sources_sum_their_strength() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<CameraShakeState>()
            .init_resource::<RumbleClock>()
            .init_resource::<RumbleFrame>()
            .add_systems(Update, (tick_rumble_clock, update_rumble_system).chain());
        app.world_mut()
            .spawn((OperatorCamera, Transform::default()));
        for _ in 0..2 {
            app.world_mut().spawn((
                Transform::default(),
                RumbleSource::new(
                    KeyFrameTrack {
                        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                        points: vec![(0.0, 0.1), (1.0, 0.1)],
                    },
                    2.0,
                    10.0,
                    0.0,
                    600.0,
                ),
            ));
        }
        app.update();
        // trunc(0.1 x 0.5 base x 255) per source.
        let each = app
            .world_mut()
            .query::<&RumbleSource>()
            .iter(app.world())
            .map(|s| s.strength(0.1, 1.0))
            .sum::<f32>();
        assert_eq!(app.world().resource::<RumbleFrame>().strength, each);
        assert!(each > 0.0);
    }

    #[test]
    fn falloff_is_full_inside_near_and_zero_beyond_far() {
        let src = RumbleSource::new(
            KeyFrameTrack {
                curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                points: vec![],
            },
            2.0,
            10.0,
            0.001,
            60.0,
        );
        assert_eq!(src.falloff(0.0), 1.0);
        assert_eq!(src.falloff(2.0), 1.0);
        assert!((src.falloff(6.0) - 0.5).abs() < f32::EPSILON);
        assert_eq!(src.falloff(10.0), 0.0);
        assert_eq!(src.falloff(99.0), 0.0);
    }

    #[test]
    fn falloff_degenerates_to_full_when_far_does_not_exceed_near() {
        let src = RumbleSource::new(
            KeyFrameTrack {
                curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                points: vec![],
            },
            5.0,
            2.0,
            0.001,
            60.0,
        );
        assert_eq!(src.falloff(100.0), 1.0);
    }

    #[test]
    fn intensity_is_envelope_times_falloff() {
        let src = RumbleSource::new(
            KeyFrameTrack {
                curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                points: vec![(0.0, 1.0), (1.0, 0.0)],
            },
            2.0,
            10.0,
            0.001,
            60.0,
        );
        // Mid-life envelope ≈ 0.5 at half progress; camera 4 yalms out → falloff 0.75.
        let mid = src.envelope.sample(0.5) * src.falloff(4.0);
        assert!((mid - 0.375).abs() < 1e-6);
    }

    #[test]
    fn strength_truncates_scales_and_has_no_upper_clamp() {
        let mut src = RumbleSource::new(
            KeyFrameTrack {
                curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                points: vec![],
            },
            2.0,
            10.0,
            0.001,
            60.0,
        );
        assert_eq!(src.strength(0.003, 1.0), 0.0);
        assert_eq!(src.strength(0.004, 1.0), 1.0);
        assert_eq!(src.strength(-1.0, 1.0), 0.0);
        src.generator_scale = 4.0;
        assert_eq!(src.strength(1.0, 1.0), 1020.0);
        assert_eq!(src.strength(1.0, 0.5), 510.0);
    }

    #[test]
    fn shake_request_multiplies_by_the_factor_and_skips_a_zero_factor() {
        let src = RumbleSource::new(
            KeyFrameTrack {
                curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                points: vec![],
            },
            2.0,
            10.0,
            0.001,
            60.0,
        );
        assert!((src.shake_request(255.0).unwrap() - 0.255).abs() < 1e-6);
        let none = RumbleSource::new(
            KeyFrameTrack {
                curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                points: vec![],
            },
            2.0,
            10.0,
            0.0,
            60.0,
        );
        assert_eq!(none.shake_request(255.0), None);
    }

    #[test]
    fn source_life_counts_whole_ticks_per_frame_not_wall_time() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<InputFeedbackSettings>()
            .init_resource::<CameraShakeState>()
            .init_resource::<RumbleClock>()
            .init_resource::<RumbleFrame>()
            .add_systems(Update, (tick_rumble_clock, update_rumble_system).chain());
        app.world_mut()
            .spawn((OperatorCamera, Transform::default()));
        let source = app
            .world_mut()
            .spawn((
                Transform::default(),
                RumbleSource::new(
                    KeyFrameTrack {
                        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                        points: vec![],
                    },
                    2.0,
                    10.0,
                    0.001,
                    600.0,
                ),
            ))
            .id();
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(40));
            app.update();
        }
        // Each frame is at least one 60 Hz tick and at most its delta in whole ticks.
        let age = app.world().get::<RumbleSource>(source).unwrap().age_secs;
        assert!(age >= 3.0 / TICKS_PER_SEC - 1e-6, "age {age}");
        assert!(age <= 0.04 * 4.0 + 1e-6, "age {age}");
        assert!(
            (age * TICKS_PER_SEC).fract().abs() < 1e-3,
            "whole ticks: {age}"
        );
    }

    // pkue g008 (Quake) and mete g018 (Comet) as the DAT carries them: Quake's track peaks at
    // 0.502 with other scale 0.1 and flags 2, Comet's at 1.0 with neither.
    #[test]
    fn base_value_follows_the_local_player_relation() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<InputFeedbackSettings>()
            .init_resource::<CameraShakeState>()
            .init_resource::<RumbleClock>()
            .init_resource::<RumbleFrame>()
            .add_systems(Update, (tick_rumble_clock, update_rumble_system).chain());
        app.world_mut()
            .spawn((OperatorCamera, Transform::default()));
        let mob = app.world_mut().spawn_empty().id();
        let player = app
            .world_mut()
            .spawn((IsSelf, ActionTarget(Some(mob))))
            .id();
        let quake = RumbleScale {
            other_scale: 0.1,
            flags: 2,
        };
        let source = |rule: RumbleScale, caster: Option<Entity>| {
            (
                Transform::default(),
                RumbleSource::new(
                    KeyFrameTrack {
                        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                        points: vec![],
                    },
                    2.0,
                    15.0,
                    0.0004,
                    200.0,
                )
                .with_scale_rule(rule, caster),
            )
        };
        let quake_on_mob = app.world_mut().spawn(source(quake, Some(player))).id();
        let quake_on_player = app.world_mut().spawn(source(quake, Some(mob))).id();
        // The mob attacks the player and casts Quake on itself.
        let (xf, on_itself) = source(quake, Some(mob));
        let quake_on_itself = app
            .world_mut()
            .spawn((xf, on_itself.with_scale_target(Some(mob))))
            .id();
        let comet = app
            .world_mut()
            .spawn(source(RumbleScale::FULL, Some(player)))
            .id();
        let unowned = app.world_mut().spawn(source(RumbleScale::FULL, None)).id();
        let area_pass = |target: Entity| {
            let (at, rumble) = source(quake, Some(mob));
            (at, rumble.with_scale_target(Some(target)))
        };
        let bystander = app.world_mut().spawn_empty().id();
        let pass_on_bystander = app.world_mut().spawn(area_pass(bystander)).id();
        let pass_on_player = app.world_mut().spawn(area_pass(player)).id();
        app.world_mut()
            .entity_mut(mob)
            .insert(ActionTarget(Some(player)));
        app.update();
        let scale = |e: Entity| app.world().get::<RumbleSource>(e).unwrap().generator_scale;
        assert!((scale(quake_on_mob) - 0.1).abs() < 1e-6);
        assert_eq!(scale(quake_on_player), 1.0);
        assert!((scale(quake_on_itself) - 0.1).abs() < 1e-6);
        assert!((scale(pass_on_bystander) - 0.1).abs() < 1e-6);
        assert_eq!(scale(pass_on_player), 1.0);
        assert_eq!(scale(comet), 1.0);
        assert_eq!(scale(unowned), 0.5);

        // Quake's peak at 3.85 yalms: trunc(0.502 x 0.1 x 0.857 x 255) = 10.
        let src = app.world().get::<RumbleSource>(quake_on_mob).unwrap();
        let strength = src.strength(0.502, src.falloff(3.85));
        assert_eq!(strength, 10.0);
        assert!((src.shake_request(strength).unwrap() - 0.004).abs() < 1e-6);
    }

    #[test]
    fn screen_shaking_row_on_sums_no_rumble_strength() {
        let strength = |suppressed| {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins)
                .init_resource::<RumbleClock>()
                .init_resource::<RumbleFrame>()
                .insert_resource(EffectFilter::default().screen_shaking_suppressed(suppressed))
                .add_systems(Update, update_rumble_system);
            app.world_mut()
                .spawn((OperatorCamera, Transform::default()));
            app.world_mut().spawn((
                Transform::default(),
                RumbleSource::new(
                    KeyFrameTrack {
                        curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
                        points: vec![(0.0, 1.0), (1.0, 1.0)],
                    },
                    2.0,
                    10.0,
                    0.0,
                    60.0,
                ),
            ));
            app.update();
            app.world().resource::<RumbleFrame>().strength
        };
        assert_eq!(strength(true), 0.0);
        assert!(strength(false) > 0.0);
    }

    #[test]
    fn screen_shaking_row_on_requests_no_shake() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<InputFeedbackSettings>()
            .init_resource::<CameraShakeState>()
            .init_resource::<RumbleClock>()
            .init_resource::<RumbleFrame>()
            .insert_resource(EffectFilter::default().screen_shaking_suppressed(true))
            .add_systems(Update, (tick_rumble_clock, update_rumble_system).chain());
        let track = KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 1.0), (1.0, 1.0)],
        };
        app.world_mut()
            .spawn((OperatorCamera, Transform::default()));
        app.world_mut().spawn((
            Transform::default(),
            RumbleSource::new(track, 2.0, 10.0, 0.001, 60.0),
        ));
        app.update();
        assert_eq!(
            *app.world().resource::<CameraShakeState>(),
            CameraShakeState::default()
        );
        app.world_mut()
            .insert_resource(crate::cutscene::CutsceneMode::active_locked());
        app.update();
        assert_ne!(
            *app.world().resource::<CameraShakeState>(),
            CameraShakeState::default(),
            "an event in progress exempts the row"
        );
        app.world_mut().resource_mut::<CameraShakeState>().reset();
        app.world_mut()
            .insert_resource(crate::cutscene::CutsceneMode::default());
        app.world_mut().insert_resource(EffectFilter::default());
        app.update();
        assert_ne!(
            *app.world().resource::<CameraShakeState>(),
            CameraShakeState::default(),
            "row OFF requests"
        );
    }
}
