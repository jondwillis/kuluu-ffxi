//! The voices of the 0x8A stages of routines: a sound with no world position that a 0x8B stage
//! ends by its slot (docs/charts/effects-routine-camera-end-and-scene-sounds.md).
//!
//! The reference ends such a voice only at the end of its file or at a 0x8B stage. It keeps the
//! voice when the event ends, so a loop whose stop stage was skipped goes on until the client
//! stops its sound driver. Policy: Kuluu ends a loop with its event, at a zone change and at a
//! disconnect. A sound that ends by itself plays out, as in the reference.

use bevy::prelude::*;
use kuluu_render_core::snapshot::EventLog;
use kuluu_snapshot::ViewerEvent;

use super::{play_sfx_system, AudioSet, OneShotSfxId, SceneSound, SceneSoundStop};

pub(super) struct SceneSoundPlugin;

impl Plugin for SceneSoundPlugin {
    fn build(&self, app: &mut App) {
        // After the player, so that a stop of this frame finds a voice of this frame.
        app.add_message::<SceneSoundStop>().add_systems(
            Update,
            (stop_scene_sounds, end_scene_loops)
                .chain()
                .after(play_sfx_system)
                .in_set(AudioSet::Play),
        );
    }
}

/// Ends the voice that each stop names, without a fade.
fn stop_scene_sounds(
    mut stops: MessageReader<SceneSoundStop>,
    voices: Query<(Entity, &OneShotSfxId, Option<&SceneSound>)>,
    mut commands: Commands,
) {
    for stop in stops.read() {
        let mut ended = 0;
        for (entity, sound, scene) in &voices {
            let named = match stop.handle {
                Some(handle) => scene.is_some_and(|scene| scene.handle == handle),
                None => sound.0 == stop.se_id,
            };
            if named {
                commands.entity(entity).try_despawn();
                ended += 1;
            }
        }
        info!(target: "audio::sfx", se_id = stop.se_id, handle = ?stop.handle, ended, "scene sound stop");
    }
}

/// Ends the looping scene sounds when their scene is over.
fn end_scene_loops(
    events: Option<Res<EventLog>>,
    mut cursor: Local<u64>,
    voices: Query<(Entity, &OneShotSfxId, &SceneSound)>,
    mut commands: Commands,
) {
    let Some(events) = events else { return };
    let total = events.pushed_total;
    let first = total.saturating_sub(events.recent.len() as u64);
    let over = ((*cursor).max(first)..total).any(|g| {
        matches!(
            events.recent[(g - first) as usize],
            ViewerEvent::CutsceneEnded
                | ViewerEvent::ZoneChanged { .. }
                | ViewerEvent::Disconnected { .. }
        )
    });
    *cursor = total;
    if !over {
        return;
    }
    for (entity, sound, _) in voices.iter().filter(|(.., scene)| scene.loops) {
        info!(target: "audio::sfx", se_id = sound.0, "scene loop ended with its scene");
        commands.entity(entity).try_despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SE: u32 = 36_040;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .add_message::<SceneSoundStop>()
            .add_systems(Update, (stop_scene_sounds, end_scene_loops).chain());
        app
    }

    fn voice(app: &mut App, handle: u32, loops: bool) -> Entity {
        app.world_mut()
            .spawn((OneShotSfxId(SE), SceneSound { handle, loops }))
            .id()
    }

    fn plays(app: &App, voice: Entity) -> bool {
        app.world().get_entity(voice).is_ok()
    }

    #[test]
    fn a_stop_ends_the_voice_of_its_slot_and_no_later_one() {
        let mut app = app();
        let held = voice(&mut app, 1, false);
        let restarted = voice(&mut app, 2, false);
        let handle = Some(1);
        app.world_mut()
            .write_message(SceneSoundStop { handle, se_id: SE });
        app.update();
        assert!(!plays(&app, held));
        assert!(plays(&app, restarted));
    }

    #[test]
    fn a_stop_of_an_unused_slot_ends_every_voice_of_the_sound() {
        let mut app = app();
        let scene = voice(&mut app, 1, false);
        let other = app.world_mut().spawn(OneShotSfxId(SE)).id();
        let unrelated = app.world_mut().spawn(OneShotSfxId(SE + 1)).id();
        app.world_mut().write_message(SceneSoundStop {
            handle: None,
            se_id: SE,
        });
        app.update();
        assert!(!plays(&app, scene) && !plays(&app, other));
        assert!(plays(&app, unrelated));
    }

    #[test]
    fn a_loop_ends_with_its_event_and_a_one_shot_plays_out() {
        let mut app = app();
        let repeating = voice(&mut app, 1, true);
        let once = voice(&mut app, 2, false);
        app.update();
        assert!(plays(&app, repeating));
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::CutsceneEnded);
        app.update();
        assert!(!plays(&app, repeating));
        assert!(plays(&app, once));

        // The event that ended the first loop does not end a loop of the next one.
        let next = voice(&mut app, 3, true);
        app.update();
        assert!(plays(&app, next));
    }
}
