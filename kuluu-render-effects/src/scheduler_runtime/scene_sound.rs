//! The 0x8A and 0x8B stages: sounds that a routine starts in a numbered slot and stops by it
//! (docs/charts/effects-routine-camera-end-and-scene-sounds.md).

use bevy::prelude::*;
use ffxi_dat::scheduler::{StageKind, SCENE_SOUND_SLOTS};

use super::{stage_dat_assets, ActionAssets, ActiveSchedulers, SchedulerStageEvent};
use crate::audio::{SceneSound, SceneSoundStop, SfxEvent, SfxSource};

/// The voice that each slot holds. A slot keeps the handle of its last start for the whole
/// session, as the reference does, so a stop of a voice that is over does nothing.
#[derive(Resource, Debug, Default)]
pub struct SceneSoundSlots {
    held: [Option<u32>; SCENE_SOUND_SLOTS],
    started: u32,
}

impl SceneSoundSlots {
    fn start(&mut self, slot: u8) -> u32 {
        self.started = self.started.wrapping_add(1);
        self.held[usize::from(slot)] = Some(self.started);
        self.started
    }

    fn held(&self, slot: u8) -> Option<u32> {
        self.held[usize::from(slot)]
    }
}

/// Requests the sound of each 0x8A stage and the stop of each 0x8B stage. Both look their sound
/// up in the routine's own file, and do nothing without it.
pub fn dispatch_scene_sound_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_actors: Query<&ActionAssets>,
    q_scheds: Query<&ActiveSchedulers>,
    mut slots: ResMut<SceneSoundSlots>,
    mut starts: MessageWriter<SfxEvent>,
    mut stops: MessageWriter<SceneSoundStop>,
) {
    for ev in events.read() {
        let kind = ev.stage.stage.kind;
        if !matches!(
            kind,
            StageKind::SceneSound { .. } | StageKind::SceneSoundStop { .. }
        ) {
            continue;
        }
        let assets = stage_dat_assets(ev, q_scheds.get(ev.actor).ok(), q_actors.get(ev.actor).ok());
        let Some(sep) = assets.and_then(|a| a.seps.get(&ev.stage.stage.id)) else {
            continue;
        };
        match kind {
            StageKind::SceneSound { slot } => {
                let scene = SceneSound {
                    handle: slots.start(slot),
                    loops: sep.loops(),
                };
                // Policy: a loop also ends with its actor. The reference lets it go on.
                let source = scene.loops.then_some(SfxSource {
                    owner: ev.actor,
                    generator: ev.stage.stage.id,
                    target: ev.target,
                });
                starts.write(SfxEvent {
                    scene: Some(scene),
                    source,
                    ..SfxEvent::new(sep.se_id)
                });
            }
            StageKind::SceneSoundStop { slot } => {
                stops.write(SceneSoundStop {
                    handle: slots.held(slot),
                    se_id: sep.se_id,
                });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::message::Messages;

    use super::*;
    use ffxi_dat::scheduler::{Scheduler, SCENE_SOUND_OPCODE, SCENE_SOUND_STOP_OPCODE};

    const SOUND: [u8; 4] = *b"2271";
    const SE: u32 = 2271;
    const LOOP_FLAG: u32 = 0x8000_0000;
    const HEADER_LEN: usize = 0x40;

    fn app(flags: u32) -> (App, Entity) {
        let mut sep = vec![0u8; 16];
        sep[8..12].copy_from_slice(&SE.to_le_bytes());
        sep[12..16].copy_from_slice(&flags.to_le_bytes());
        let mut assets = ActionAssets::default();
        assets
            .seps
            .insert(SOUND, ffxi_dat::sep::Sep::parse(SOUND, &sep).unwrap());
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<SfxEvent>()
            .add_message::<SceneSoundStop>()
            .init_resource::<SceneSoundSlots>()
            .add_systems(Update, dispatch_scene_sound_stages);
        let actor = app.world_mut().spawn(assets).id();
        (app, actor)
    }

    fn fire(app: &mut App, actor: Entity, opcode: u8, id: [u8; 4], slot: u32) {
        let mut body = vec![0u8; HEADER_LEN];
        body.extend_from_slice(&[opcode, 9, 0, 0, 0, 0, 0, 0]);
        body.extend_from_slice(&id);
        body.extend_from_slice(&[0; 20]);
        body.extend_from_slice(&slot.to_le_bytes());
        let stage = Scheduler::parse(*b"seas", &body).unwrap().stages[0];
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor,
            target: None,
            stage,
            scheduler: *b"seas",
        });
        app.update();
    }

    fn drain<M: Message>(app: &mut App) -> Vec<M> {
        app.world_mut()
            .resource_mut::<Messages<M>>()
            .drain()
            .collect()
    }

    #[test]
    fn a_stop_names_the_voice_its_slot_started_last() {
        let (mut app, actor) = app(LOOP_FLAG);
        fire(&mut app, actor, SCENE_SOUND_OPCODE, SOUND, 0);
        fire(&mut app, actor, SCENE_SOUND_OPCODE, SOUND, 1);
        fire(&mut app, actor, SCENE_SOUND_OPCODE, SOUND, 0);
        let scenes: Vec<_> = drain::<SfxEvent>(&mut app)
            .into_iter()
            .map(|ev| {
                assert_eq!((ev.se_id, ev.emitter, ev.volume), (SE, None, 1.0));
                assert!(ev.loops());
                assert_eq!(ev.source.map(|source| source.owner), Some(actor));
                ev.scene.unwrap().handle
            })
            .collect();
        assert_eq!(scenes.len(), 3);

        fire(&mut app, actor, SCENE_SOUND_STOP_OPCODE, SOUND, 0);
        fire(&mut app, actor, SCENE_SOUND_STOP_OPCODE, SOUND, 1);
        fire(&mut app, actor, SCENE_SOUND_STOP_OPCODE, SOUND, 2);
        let stopped: Vec<_> = drain::<SceneSoundStop>(&mut app)
            .into_iter()
            .map(|stop| (stop.handle, stop.se_id))
            .collect();
        assert_eq!(
            stopped,
            [(Some(scenes[2]), SE), (Some(scenes[1]), SE), (None, SE)]
        );
    }

    #[test]
    fn a_sound_the_file_does_not_hold_starts_and_stops_nothing() {
        let (mut app, actor) = app(0);
        fire(&mut app, actor, SCENE_SOUND_OPCODE, *b"none", 0);
        fire(&mut app, actor, SCENE_SOUND_STOP_OPCODE, *b"none", 0);
        assert!(drain::<SfxEvent>(&mut app).is_empty());
        assert!(drain::<SceneSoundStop>(&mut app).is_empty());

        fire(&mut app, actor, SCENE_SOUND_OPCODE, SOUND, 0);
        assert!(drain::<SfxEvent>(&mut app)
            .iter()
            .all(|ev| !ev.loops() && ev.source.is_none()));
    }
}
