//! The rumble generator component and its camera-distance falloff, spawned by the particle
//! generator and consumed by `rumble::update_rumble_system`.

use bevy::ecs::message::MessageWriter;
use bevy::input::gamepad::{Gamepad, GamepadRumbleRequest};
use bevy::prelude::*;
use ffxi_dat::particle_gen::{KeyFrameTrack, RumbleScale};

use crate::scheduler_runtime::ROUTINE_FPS;

/// Full inside `near`, linear to zero at `far` — the camera-distance law both the sec3 0x5F
/// rumble falloff and the sec3 0x2E draw-distance alpha fade apply (research/XIClient/src/
/// XIClient/source/World/Generator/CYyGenerator.cpp CYyGenerator::ElemIdle cases 0x2E/0x48;
/// research/xim Utils.kt fallOff).
pub fn distance_falloff(dist: f32, near: f32, far: f32) -> f32 {
    if dist <= near || far <= near {
        1.0
    } else if dist >= far {
        0.0
    } else {
        (far - dist) / (far - near)
    }
}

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
    pub scale_rule: Option<(RumbleScale, Option<Entity>)>,
    /// Seconds of source life elapsed, counted in whole 60 Hz ticks per rendered frame.
    pub age_secs: f32,
    pub duration_secs: f32,
    pub was_active: bool,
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
    pub fn falloff(&self, dist: f32) -> f32 {
        distance_falloff(dist, self.near, self.far)
    }

    /// Strength in whole units: envelope sample x generator scale x falloff x 255, truncated
    /// toward zero. A negative result is 0 and there is no upper clamp.
    pub fn strength(&self, sample: f32, falloff: f32) -> f32 {
        (sample * self.generator_scale * falloff * 255.0)
            .trunc()
            .max(0.0)
    }

    /// The camera shake request, or `None` for a source with no camera factor.
    pub fn shake_request(&self, strength: f32) -> Option<f32> {
        (self.camera_factor != 0.0).then_some(strength * self.camera_factor)
    }

    pub fn stop(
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
