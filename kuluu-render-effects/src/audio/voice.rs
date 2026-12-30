//! Playing one-shot effects that stand in the world. The reference mixes such a sound again on
//! every frame, so its level and pan follow the listener until the sound ends
//! (docs/home-point-bind-effect-paired-observations-2-20261202.json). A sound whose generator
//! follows its attach frame also moves with it
//! (docs/attached-sound-follow-static-read-implement-2d89-w269-20261230.json).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use bevy::audio::{AudioSink, AudioSinkPlayback, Volume};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render_core::frame_clock::ROUTINE_FPS;

use super::{
    se_mixer, sfx_mix, AudioMuteState, EventSoundGains, SfxCameraEar, SfxEvent, SfxListeners,
    SfxMix, SoundGroup,
};

/// Per-ear gains `[left, right]` that a playing source reads for each frame of samples.
#[derive(Debug, Clone)]
pub struct EarGains(Arc<[AtomicU32; 2]>);

impl EarGains {
    pub fn new(gains: [f32; 2]) -> Self {
        Self(Arc::new(gains.map(|gain| AtomicU32::new(gain.to_bits()))))
    }

    pub fn set(&self, gains: [f32; 2]) {
        for (cell, gain) in self.0.iter().zip(gains) {
            cell.store(gain.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn get(&self) -> [f32; 2] {
        [0, 1].map(|ear| f32::from_bits(self.0[ear].load(Ordering::Relaxed)))
    }
}

/// A playing effect with a world position.
#[derive(Component, Debug)]
pub struct SfxVoice {
    pub(super) request: SfxEvent,
    pub(super) ears: EarGains,
}

#[cfg(test)]
impl SfxVoice {
    pub(crate) fn for_request(request: SfxEvent) -> Self {
        Self {
            request,
            ears: EarGains::new([1.0, 1.0]),
        }
    }

    pub(crate) fn emitter(&self) -> Option<Vec3> {
        self.request.emitter
    }
}

/// The player and the camera, as the listeners of this frame's effects.
#[derive(SystemParam)]
pub struct SfxListenerQuery<'w, 's> {
    player: Query<'w, 's, &'static Transform, With<kuluu_render_core::components::IsSelf>>,
    camera: Query<
        'w,
        's,
        (&'static GlobalTransform, Option<&'static Projection>),
        With<kuluu_render_core::view_camera::OperatorCamera>,
    >,
}

impl SfxListenerQuery<'_, '_> {
    pub fn get(&self) -> SfxListeners {
        SfxListeners {
            player: self.player.iter().next().map(|xf| xf.translation),
            camera: self
                .camera
                .iter()
                .next()
                .map(|(xf, projection)| SfxCameraEar::new(xf, projection)),
        }
    }
}

/// [`sfx_mix`] with the keep-audible floor of `request`.
pub(super) fn voice_mix(request: &SfxEvent, listeners: &SfxListeners, effects: f32) -> SfxMix {
    let mut mix = sfx_mix(request, listeners, effects);
    if request.keep_audible && mix.index == 0 && effects > 0.0 {
        mix.index = 1;
        mix.amplitude = se_mixer::index_amplitude(1, mix.pan);
    }
    mix
}

/// Takes the point of each following voice again, before [`update_sfx_voices`] mixes it. A
/// voice that a stop or a freed actor ended is no [`SfxVoice`] any more, so it keeps its last
/// mix. A voice whose point did not move is not written.
pub(crate) fn follow_sfx_voices(
    attach: crate::particle_sim::AttachQueries,
    time: Res<Time>,
    mut voices: Query<&mut SfxVoice>,
) {
    let frames = time.delta_secs() * ROUTINE_FPS;
    for mut voice in &mut voices {
        let Some(mut follow) = voice.request.follow else {
            continue;
        };
        let Some(point) = crate::particle_sim::follow_sound_point(&mut follow, &attach, frames)
        else {
            continue;
        };
        if voice.request.emitter != Some(point) {
            voice.request.emitter = Some(point);
            voice.request.follow = Some(follow);
        }
    }
}

/// Mixes each playing world effect against this frame's listeners.
pub(super) fn update_sfx_voices(
    listeners: SfxListenerQuery,
    mute: Res<AudioMuteState>,
    mut voices: Query<(
        &SfxVoice,
        &mut AudioSink,
        Option<&mut super::release::SfxRelease>,
    )>,
    gains: Option<Res<EventSoundGains>>,
) {
    if voices.is_empty() {
        return;
    }
    let listeners = listeners.get();
    // Only a sound that stands in the world keeps a voice.
    let gain = gains.map_or(1.0, |g| g.gain(SoundGroup::Effects));
    for (voice, mut sink, release) in &mut voices {
        let mix = voice_mix(&voice.request, &listeners, mute.effects_level() * gain);
        if let Some(mut release) = release {
            release.level = mix.amplitude;
            release.pan = mix.pan;
        }
        let level = if mute.sfx {
            0.0
        } else {
            mix.amplitude * mute.master
        };
        sink.set_volume(Volume::Linear(level));
        voice.ears.set(mix.ear_gains());
        debug!(
            target: "audio::sfx",
            se_id = voice.request.se_id,
            index = mix.index,
            pan = mix.pan,
            "voice mixed"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playing_source_hears_a_pan_change() {
        let ears = EarGains::new([1.0, 1.0]);
        let playing = ears.clone();
        ears.set([0.25, 1.0]);
        assert_eq!(playing.get(), [0.25, 1.0]);
    }

    #[test]
    fn walking_away_lowers_the_level_and_moves_the_pan() {
        let request = SfxEvent::at_ranged(16023, Vec3::ZERO, 3.0, 30.0, 1.0);
        let mixes: Vec<_> = [4.0f32, 10.0, 18.0, 26.0]
            .map(|z| {
                // The camera looks down -Z; the source drifts to its left as it backs away.
                let eye = GlobalTransform::from_xyz(z * 0.2, 0.0, z);
                let listeners = SfxListeners {
                    player: None,
                    camera: Some(SfxCameraEar::new(&eye, None)),
                };
                voice_mix(&request, &listeners, 1.0)
            })
            .into_iter()
            .collect();
        for pair in mixes.windows(2) {
            assert!(pair[1].index < pair[0].index, "{mixes:?}");
        }
        assert!(
            mixes.iter().all(|mix| mix.pan != se_mixer::CENTRE_PAN),
            "{mixes:?}"
        );
    }
}
