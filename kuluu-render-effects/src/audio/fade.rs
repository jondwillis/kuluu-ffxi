//! Volume fades on playing music and effect sinks: a fade component moves a sink's level
//! over its duration, then despawns the sound or drops the component.

use bevy::prelude::*;

use super::{db_fade_level, gain_to_millibel, AudioMuteState};

#[derive(Component, Debug, Clone, Copy)]
pub struct AudioFade {
    pub from: f32,
    pub to: f32,
    pub t: f32,
    pub duration: f32,
    pub despawn_on_end: bool,
    /// The fade scales with the effects gain, not the music gain.
    pub effect: bool,
    /// The fade-out falls linearly in decibels ([`db_linear_gain`](super::db_linear_gain)) instead of in amplitude.
    pub db_linear: bool,
}

impl AudioFade {
    pub(super) fn db_fade_out(duration: f32) -> Self {
        Self {
            db_linear: true,
            ..Self::fade_out(duration)
        }
    }
    pub(super) fn starting_at(self, from: f32) -> Self {
        Self { from, ..self }
    }
    pub(super) fn fade_in(duration: f32) -> Self {
        Self {
            from: 0.0,
            to: 1.0,
            t: 0.0,
            duration,
            despawn_on_end: false,
            effect: false,
            db_linear: false,
        }
    }
    pub(super) fn fade_out(duration: f32) -> Self {
        Self {
            from: 1.0,
            to: 0.0,
            t: 0.0,
            duration,
            despawn_on_end: true,
            effect: false,
            db_linear: false,
        }
    }
    pub(super) fn on_effects(self) -> Self {
        Self {
            effect: true,
            ..self
        }
    }
}

pub fn tick_audio_fades(
    time: Res<Time>,
    mute: Res<AudioMuteState>,
    mut q: Query<(Entity, &mut AudioFade, Option<&mut bevy::audio::AudioSink>)>,
    mut commands: Commands,
) {
    // The channel's gain scales the fade curve so a fade-in lands on the
    // user's chosen level, not a hard 1.0.
    let dt = time.delta_secs();
    for (entity, mut fade, sink) in q.iter_mut() {
        fade.t += dt;
        let t = (fade.t / fade.duration).clamp(0.0, 1.0);
        let gain = if fade.effect {
            mute.sfx_gain()
        } else {
            mute.bgm_gain()
        };
        let level = if fade.db_linear {
            db_fade_level(fade.from, t)
        } else {
            fade.from + (fade.to - fade.from) * t
        };
        let vol = level * gain;
        if fade.db_linear {
            // Millibels are the unit of the reference's sound-volume log, so the two fades
            // compare step by step.
            let millibel = gain_to_millibel(vol).round() as i32;
            info!(target: "audio::fade", ?entity, t = fade.t, millibel, "db-linear fade step");
        }
        if let Some(mut s) = sink {
            s.set_volume(bevy::audio::Volume::Linear(vol));
        }
        if fade.t >= fade.duration {
            if fade.despawn_on_end {
                commands.entity(entity).try_despawn();
            } else {
                commands.entity(entity).try_remove::<AudioFade>();
            }
        }
    }
}
