//! The sound-effect voice limit. The reference counts the busy slots of its voice pool before it
//! starts an effect, and refuses the new one at the limit; no older voice is stopped
//! (docs/se-mixer-reference-observations-20261201.md, Voice limit). Music holds no [`SeVoice`].

use bevy::audio::{AudioSink, AudioSinkPlayback};
use bevy::prelude::*;
use kuluu_snapshot::{CutsceneCue, ViewerEvent};

use super::fade::AudioFade;

/// Busy voices at which a start is refused (config entry 0x1D, registry value 0029).
pub const SE_VOICE_LIMIT: usize = 12;
/// The limit while an event's opcode 0xD9 holds it raised: the whole pool.
pub const SE_VOICE_LIMIT_RAISED: usize = 20;

/// A playing sound effect that holds one voice slot.
#[derive(Component, Debug, Default)]
pub struct SeVoice;

/// The busy voices of this frame and the limit that applies to them.
#[derive(Resource, Debug, Default)]
pub struct SeVoicePool {
    busy: usize,
    raised: bool,
}

impl SeVoicePool {
    pub fn busy(&self) -> usize {
        self.busy
    }

    pub fn limit(&self) -> usize {
        if self.raised {
            SE_VOICE_LIMIT_RAISED
        } else {
            SE_VOICE_LIMIT
        }
    }

    /// Takes a slot for a new voice, or refuses it when the limit is reached.
    pub fn claim(&mut self) -> bool {
        let free = self.busy < self.limit();
        self.busy += usize::from(free);
        free
    }
}

/// Counts the voices still busy. A voice that is fading out to its end has given up its slot,
/// and so has one whose sink has run out of samples.
fn count_busy_voices(
    voices: Query<(Option<&AudioSink>, Option<&AudioFade>), With<SeVoice>>,
    mut pool: ResMut<SeVoicePool>,
) {
    pool.busy = voices
        .iter()
        .filter(|(sink, fade)| {
            !sink.is_some_and(AudioSinkPlayback::empty) && !fade.is_some_and(|f| f.despawn_on_end)
        })
        .count();
}

/// Applies the event's 0xD9 to the limit. The raise ends with the event, a zone change or the
/// session.
fn apply_voice_limit_cues(
    events: Option<Res<kuluu_render_core::snapshot::EventLog>>,
    mut pool: ResMut<SeVoicePool>,
    mut cursor: Local<u64>,
) {
    let Some(events) = events else { return };
    let first_global = events
        .pushed_total
        .saturating_sub(events.recent.len() as u64);
    for g in (*cursor).max(first_global)..events.pushed_total {
        match &events.recent[(g - first_global) as usize] {
            ViewerEvent::Cutscene {
                cue: CutsceneCue::SoundEffectLimit { raised },
            } => pool.raised = *raised,
            ViewerEvent::CutsceneEnded
            | ViewerEvent::ZoneChanged { .. }
            | ViewerEvent::Disconnected { .. } => pool.raised = false,
            _ => {}
        }
    }
    *cursor = events.pushed_total;
}

/// Owns [`SeVoicePool`]. Every sound-effect start asks it for a slot first.
pub struct SeVoicePoolPlugin;

impl Plugin for SeVoicePoolPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SeVoicePool>()
            .add_systems(PreUpdate, (apply_voice_limit_cues, count_busy_voices));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .add_plugins(SeVoicePoolPlugin);
        app
    }

    fn claims(app: &mut App, requests: usize) -> usize {
        let mut pool = app.world_mut().resource_mut::<SeVoicePool>();
        (0..requests).filter(|_| pool.claim()).count()
    }

    #[test]
    fn a_full_pool_refuses_the_new_voice_and_fading_voices_free_their_slot() {
        let mut app = app();
        for _ in 0..SE_VOICE_LIMIT {
            app.world_mut().spawn(SeVoice);
        }
        app.update();
        assert_eq!(claims(&mut app, 1), 0);
        app.world_mut().spawn((SeVoice, AudioFade::fade_out(1.0)));
        app.update();
        assert_eq!(app.world().resource::<SeVoicePool>().busy(), SE_VOICE_LIMIT);
    }

    #[test]
    fn the_event_raises_the_limit_until_it_ends() {
        let mut app = app();
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(ViewerEvent::Cutscene {
                cue: CutsceneCue::SoundEffectLimit { raised: true },
            });
        app.update();
        assert_eq!(claims(&mut app, 30), SE_VOICE_LIMIT_RAISED);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(ViewerEvent::CutsceneEnded);
        app.update();
        assert_eq!(claims(&mut app, 30), SE_VOICE_LIMIT);
    }
}
