//! Gamepad vibration and camera shake requests for particle generators that carry the
//! sec2 0x82 / sec3 0x5F pair (research/xim ParticleInitializers.kt CameraShakeSetup,
//! ParticleUpdaters.kt CameraShakeUpdater). The reference feeds both from the element; the shake
//! itself lives in `camera_shake.rs`. The Config > Effects Screen shaking row (bit 17) skips the
//! element, so it silences both. The strength per frame is the raw track sample times the
//! track's base value, the camera-distance falloff and 255. The reference Comet trace in
//! docs/effects-screen-shake-comet-reference-survey-implement-eccc-w3-20261212.json shows raw
//! samples: strength 55 at track value 0.22, not the PS2-doubled 111. The pad doubles the
//! strength (docs/controller-vibration-research-20261202.md section 2) and bevy_gilrs' PostUpdate
//! handler turns the requests into gilrs force feedback.

use std::time::Duration;

use bevy::ecs::message::MessageWriter;
use bevy::input::gamepad::{Gamepad, GamepadRumbleIntensity, GamepadRumbleRequest};
use bevy::prelude::*;

use crate::camera::OperatorCamera;
use crate::camera_shake::{frame_ticks, CameraShakeState, TICKS_PER_SEC};
use crate::components::IsSelf;
use crate::effect_filter::EffectFilter;
use crate::graphics_settings::GraphicsSettings;
use crate::scheduler_runtime::{ActionTarget, ROUTINE_FPS};
use ffxi_dat::particle_gen::{KeyFrameTrack, RumbleScale};

/// Full inside `near`, linear to zero at `far` — the camera-distance law both the sec3 0x5F
/// rumble falloff and the sec3 0x2E draw-distance alpha fade apply (research/XIClient/src/
/// XIClient/source/World/Generator/CYyGenerator.cpp CYyGenerator::ElemIdle cases 0x2E/0x48;
/// research/xim Utils.kt fallOff).
pub(crate) fn distance_falloff(dist: f32, near: f32, far: f32) -> f32 {
    if dist <= near || far <= near {
        1.0
    } else if dist >= far {
        0.0
    } else {
        (far - dist) / (far - near)
    }
}

/// One Add request outlives a frame by this much, so the pad never goes quiet between
/// 30 fps ticks while the generator is alive; each frame's Stop+Add replaces it.
const RUMBLE_REQUEST_DURATION_MS: u64 = 100;

/// Below this intensity the motors are indistinguishable from off; skip the request pair.
const RUMBLE_MIN_INTENSITY: f32 = 0.01;

/// One live rumble generator: the sec2 0x82 envelope track and the sec3 0x5F
/// camera-distance falloff, over the particle's authored life.
#[derive(Component)]
pub struct RumbleSource {
    /// The raw keyframe track, not PS2-rescaled.
    pub envelope: KeyFrameTrack,
    /// Full intensity inside this camera-to-particle distance (sec3 0x5F near).
    pub near: f32,
    /// Zero intensity beyond this camera-to-particle distance (sec3 0x5F far).
    pub far: f32,
    /// Camera shake factor (sec3 0x5F third word); zero requests no shake.
    pub camera_factor: f32,
    /// The track's base value, a multiplier on the envelope sample.
    pub generator_scale: f32,
    /// The rule that sets `generator_scale` from the caster and its action target on the
    /// first update. The reference fixes the base value when the generator spawns.
    scale_rule: Option<(RumbleScale, Option<Entity>)>,
    /// Seconds of source life elapsed, counted in whole 60 Hz ticks per rendered frame.
    age_secs: f32,
    duration_secs: f32,
    was_active: bool,
}

impl RumbleSource {
    pub fn new(
        envelope: KeyFrameTrack,
        near: f32,
        far: f32,
        camera_factor: f32,
        life_frames: f32,
    ) -> Self {
        Self {
            envelope,
            near,
            far,
            camera_factor,
            generator_scale: 1.0,
            scale_rule: None,
            age_secs: 0.0,
            duration_secs: (life_frames / ROUTINE_FPS).max(1.0 / ROUTINE_FPS),
            was_active: false,
        }
    }

    /// Sets the base value from `rule` on the first update. `caster` is the actor that runs the
    /// effect; its `ActionTarget` is the target.
    pub fn with_scale_rule(mut self, rule: RumbleScale, caster: Option<Entity>) -> Self {
        self.scale_rule = Some((rule, caster));
        self
    }

    /// Full inside `near`, linear to zero at `far` — the sec3 0x5F law.
    fn falloff(&self, dist: f32) -> f32 {
        distance_falloff(dist, self.near, self.far)
    }

    /// Strength in whole units: envelope sample x generator scale x falloff x 255, truncated
    /// toward zero. A negative result is 0 and there is no upper clamp.
    fn strength(&self, sample: f32, falloff: f32) -> f32 {
        (sample * self.generator_scale * falloff * 255.0)
            .trunc()
            .max(0.0)
    }

    /// The camera shake request, or `None` for a source with no camera factor.
    fn shake_request(&self, strength: f32) -> Option<f32> {
        (self.camera_factor != 0.0).then_some(strength * self.camera_factor)
    }

    fn stop(
        &mut self,
        pads: &Query<Entity, With<Gamepad>>,
        requests: &mut MessageWriter<GamepadRumbleRequest>,
    ) {
        if !self.was_active {
            return;
        }
        for pad in pads.iter() {
            requests.write(GamepadRumbleRequest::Stop { gamepad: pad });
        }
        self.was_active = false;
    }
}

/// Per-frame rumble drive. No camera, no vibration setting, or no connected pad makes this
/// a silent no-op (headless and keyboard-only sessions never touch the message queue).
pub fn update_rumble_system(
    settings: Res<GraphicsSettings>,
    time: Res<Time>,
    filter: Option<Res<EffectFilter>>,
    cutscene: Option<Res<crate::cutscene::CutsceneMode>>,
    mut shake: Option<ResMut<CameraShakeState>>,
    q_cam: Query<&Transform, With<OperatorCamera>>,
    q_relation: Query<(Has<IsSelf>, Option<&ActionTarget>)>,
    mut q_rumble: Query<(Entity, &Transform, &mut RumbleSource)>,
    q_pads: Query<Entity, With<Gamepad>>,
    mut requests: MessageWriter<GamepadRumbleRequest>,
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
            let target = caster
                .and_then(|c| q_relation.get(c).ok())
                .and_then(|(_, t)| t.and_then(|t| t.0));
            src.generator_scale = rule.base_value(is_self(caster), is_self(target));
        }
        src.age_secs += frame_ticks(time.delta_secs()) / TICKS_PER_SEC;
        let progress = src.age_secs / src.duration_secs;
        if progress >= 1.0 {
            src.stop(&q_pads, &mut requests);
            commands.entity(entity).despawn();
            continue;
        }
        let dist = cam.translation.distance(xf.translation);
        if shaking_suppressed {
            src.stop(&q_pads, &mut requests);
            continue;
        }
        let sample = src.envelope.sample(progress);
        let falloff = src.falloff(dist);
        if let (Some(shake), Some(request)) = (
            shake.as_mut(),
            src.shake_request(src.strength(sample, falloff)),
        ) {
            debug!(
                "shake request: sample={sample:.4} base={:.3} falloff={falloff:.3} dist={dist:.2} progress={progress:.3} request={request:.5}",
                src.generator_scale
            );
            shake.request(request);
        }
        let intensity = (2.0 * sample * src.generator_scale * falloff).clamp(0.0, 1.0);
        if settings.vibration && intensity >= RUMBLE_MIN_INTENSITY {
            for pad in q_pads.iter() {
                requests.write(GamepadRumbleRequest::Stop { gamepad: pad });
                requests.write(GamepadRumbleRequest::Add {
                    duration: Duration::from_millis(RUMBLE_REQUEST_DURATION_MS),
                    intensity: GamepadRumbleIntensity {
                        strong_motor: intensity,
                        weak_motor: intensity,
                    },
                    gamepad: pad,
                });
            }
            src.was_active = true;
        } else {
            src.stop(&q_pads, &mut requests);
        }
    }
}

pub struct RumblePlugin;

impl Plugin for RumblePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, update_rumble_system);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            .init_resource::<GraphicsSettings>()
            .init_resource::<CameraShakeState>()
            .add_message::<GamepadRumbleRequest>()
            .add_systems(Update, update_rumble_system);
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
            .init_resource::<GraphicsSettings>()
            .init_resource::<CameraShakeState>()
            .add_message::<GamepadRumbleRequest>()
            .add_systems(Update, update_rumble_system);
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
        let comet = app
            .world_mut()
            .spawn(source(RumbleScale::FULL, Some(player)))
            .id();
        let unowned = app.world_mut().spawn(source(RumbleScale::FULL, None)).id();
        app.world_mut()
            .entity_mut(mob)
            .insert(ActionTarget(Some(player)));
        app.update();
        let scale = |e: Entity| app.world().get::<RumbleSource>(e).unwrap().generator_scale;
        assert!((scale(quake_on_mob) - 0.1).abs() < 1e-6);
        assert_eq!(scale(quake_on_player), 1.0);
        assert_eq!(scale(comet), 1.0);
        assert_eq!(scale(unowned), 0.5);

        // Quake's peak at 3.85 yalms: trunc(0.502 x 0.1 x 0.857 x 255) = 10.
        let src = app.world().get::<RumbleSource>(quake_on_mob).unwrap();
        let strength = src.strength(0.502, src.falloff(3.85));
        assert_eq!(strength, 10.0);
        assert!((src.shake_request(strength).unwrap() - 0.004).abs() < 1e-6);
    }

    #[test]
    fn screen_shaking_row_on_requests_no_shake() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<GraphicsSettings>()
            .init_resource::<CameraShakeState>()
            .add_message::<GamepadRumbleRequest>()
            .insert_resource(EffectFilter::default().screen_shaking_suppressed(true))
            .add_systems(Update, update_rumble_system);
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
