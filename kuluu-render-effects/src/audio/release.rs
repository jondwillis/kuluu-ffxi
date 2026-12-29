//! How a generator voice ends early: the release ramp, then the stop.

use bevy::audio::{AudioSink, AudioSinkPlayback, Volume};
use bevy::prelude::*;

use super::{se_mixer, AudioMuteState, OneShotSfxId, SfxAimedAt, SfxSource, SfxVoice};

/// Length of one level step of the reference's sound voice.
const STEP_SECS: f32 = 0.02;
/// Level steps in one second of the reference's voice tick.
const STEPS_PER_SECOND: i32 = 50;
/// Element life frames in one second.
const FRAMES_PER_SECOND: i32 = 60;
/// The volume index on which a release ends.
const RELEASE_END_INDEX: u8 = 1;

/// What the release of a generator voice starts from. The mixer keeps `level` and `pan` current.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct SfxRelease {
    /// Life frames of the sound element.
    pub(super) frames: f32,
    /// Mixed level, before Kuluu's master volume.
    pub(super) level: f32,
    pub(super) pan: u8,
}

/// A voice whose level falls to the release end. It answers no further stop.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct SfxReleasing {
    from: f32,
    to: f32,
    elapsed: f32,
    secs: f32,
    generator: [u8; 4],
}

impl SfxReleasing {
    /// The level before the master volume. It falls linearly in decibels.
    fn level(&self) -> f32 {
        let t = (self.elapsed / self.secs).clamp(0.0, 1.0);
        self.from * (self.to / self.from).powf(t)
    }
}

/// Seconds that a sound element of `frames` life takes to release its voice.
fn release_secs(frames: f32) -> f32 {
    let steps = frames.max(0.0) as i32 * STEPS_PER_SECOND / FRAMES_PER_SECOND;
    steps as f32 * STEP_SECS
}

/// Ends a generator voice as the reference ends a destroyed sound element.
///
/// The element's destructor (FFXiMain.dll 30261102_0 VA 0x10036AF0) asks its voice to ramp to
/// volume index 1 over the element's life and then stop (VA 0x1024C330; 20 ms steps). An element
/// with no life stops at once.
pub(super) fn end_voice(
    commands: &mut Commands,
    entity: Entity,
    se_id: u32,
    generator: [u8; 4],
    release: Option<&SfxRelease>,
) {
    let ramp = release
        .map(|r| (r, release_secs(r.frames)))
        .filter(|(r, secs)| *secs > 0.0 && r.level > 0.0);
    let Some((release, secs)) = ramp else {
        info!(target: "audio::sfx", se_id, ?generator, "sfx stopped");
        commands.entity(entity).try_despawn();
        return;
    };
    info!(target: "audio::sfx", se_id, ?generator, secs, "sfx release");
    commands
        .entity(entity)
        .try_remove::<(SfxVoice, SfxSource, SfxAimedAt, SfxRelease)>()
        .try_insert(SfxReleasing {
            from: release.level,
            to: se_mixer::index_amplitude(RELEASE_END_INDEX, release.pan),
            elapsed: 0.0,
            secs,
            generator,
        });
}

pub(super) fn tick_voice_releases(
    time: Res<Time>,
    mute: Res<AudioMuteState>,
    mut voices: Query<(
        Entity,
        &OneShotSfxId,
        &mut SfxReleasing,
        Option<&mut AudioSink>,
    )>,
    mut commands: Commands,
) {
    for (entity, sound, mut releasing, sink) in &mut voices {
        releasing.elapsed += time.delta_secs();
        if releasing.elapsed >= releasing.secs {
            info!(target: "audio::sfx", se_id = sound.0, generator = ?releasing.generator, "sfx stopped");
            commands.entity(entity).try_despawn();
            continue;
        }
        let level = if mute.sfx {
            0.0
        } else {
            releasing.level() * mute.master
        };
        debug!(
            target: "audio::sfx",
            se_id = sound.0,
            millibel = super::gain_to_millibel(releasing.level()).round() as i32,
            "release step"
        );
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(level));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{stop_sfx_voices, SfxStop};
    use std::time::Duration;

    const CASTING_LIFE_FRAMES: f32 = 30.0;

    fn release_app() -> App {
        let mut app = App::new();
        app.add_message::<SfxStop>()
            .init_resource::<Time>()
            .init_resource::<AudioMuteState>()
            .add_systems(Update, (stop_sfx_voices, tick_voice_releases).chain());
        app
    }

    fn voice(app: &mut App, source: SfxSource, frames: f32) -> Entity {
        app.world_mut()
            .spawn((
                source,
                OneShotSfxId(5015),
                SfxRelease {
                    frames,
                    level: se_mixer::index_amplitude(100, se_mixer::CENTRE_PAN),
                    pan: se_mixer::CENTRE_PAN,
                },
            ))
            .id()
    }

    fn step(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(secs));
        app.update();
    }

    fn casting_source(app: &mut App) -> SfxSource {
        SfxSource {
            owner: app.world_mut().spawn_empty().id(),
            generator: *b"gn1s",
            target: None,
        }
    }

    #[test]
    fn a_stop_for_one_target_keeps_the_voice_of_another() {
        let mut app = App::new();
        app.add_message::<SfxStop>()
            .add_systems(Update, stop_sfx_voices);
        let [caster, a, b] = std::array::from_fn(|_| app.world_mut().spawn_empty().id());
        let source = |target| SfxSource {
            owner: caster,
            generator: *b"kr00",
            target,
        };
        let [aimed_a, aimed_b, unbound] = [Some(a), Some(b), None].map(|target| {
            app.world_mut()
                .spawn((source(target), OneShotSfxId(5015)))
                .id()
        });

        app.world_mut().write_message(SfxStop(source(Some(b))));
        app.update();

        assert!(app.world().get_entity(aimed_a).is_ok());
        assert!(app.world().get_entity(aimed_b).is_err());
        assert!(app.world().get_entity(unbound).is_err());
    }

    #[test]
    fn a_casting_sound_releases_in_twenty_five_steps() {
        assert_eq!(release_secs(CASTING_LIFE_FRAMES), 25.0 * STEP_SECS);
        assert_eq!(release_secs(0.0), 0.0);
        assert_eq!(release_secs(-32748.0), 0.0);
    }

    #[test]
    fn a_stopped_cast_voice_falls_in_decibels_and_then_stops() {
        let mut app = release_app();
        let source = casting_source(&mut app);
        let fading = voice(&mut app, source, CASTING_LIFE_FRAMES);
        app.world_mut().write_message(SfxStop(source));
        step(&mut app, 0.0);

        let mut levels = Vec::new();
        for _ in 0..4 {
            step(&mut app, 0.1);
            levels.push(app.world().get::<SfxReleasing>(fading).unwrap().level());
        }
        let ratios: Vec<f32> = levels.windows(2).map(|pair| pair[1] / pair[0]).collect();
        assert!(ratios.iter().all(|r| *r < 1.0), "{levels:?}");
        assert!(
            ratios.windows(2).all(|r| (r[0] - r[1]).abs() < 1e-3),
            "{ratios:?}"
        );
        let end = se_mixer::index_amplitude(RELEASE_END_INDEX, se_mixer::CENTRE_PAN);
        assert!(levels[3] > end, "{levels:?}");

        step(&mut app, 0.11);
        assert!(app.world().get_entity(fading).is_err());
    }

    #[test]
    fn a_new_cast_during_a_release_keeps_its_own_voice() {
        let mut app = release_app();
        let source = casting_source(&mut app);
        let old = voice(&mut app, source, CASTING_LIFE_FRAMES);
        app.world_mut().write_message(SfxStop(source));
        step(&mut app, 0.0);
        let new = voice(&mut app, source, CASTING_LIFE_FRAMES);
        step(&mut app, 0.25);
        assert!(app.world().get::<SfxReleasing>(new).is_none());

        app.world_mut().write_message(SfxStop(source));
        step(&mut app, 0.3);
        assert!(app.world().get_entity(old).is_err());
        assert!(app.world().get::<SfxReleasing>(new).is_some());
        step(&mut app, 0.5);
        assert!(app.world().get_entity(new).is_err());
    }

    #[test]
    fn a_sound_with_no_element_life_stops_at_once() {
        let mut app = release_app();
        let source = casting_source(&mut app);
        let ended = voice(&mut app, source, 0.0);
        app.world_mut().write_message(SfxStop(source));
        step(&mut app, 0.0);
        assert!(app.world().get_entity(ended).is_err());
    }
}
