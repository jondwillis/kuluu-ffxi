//! A sound whose generator follows its attach frame moves with the actor while it plays
//! (docs/attached-sound-follow-static-read-implement-2d89-w269-20261230.json).

use super::*;
use crate::audio::{follow_sfx_voices, SfxEvent, SfxVoice};
use ffxi_dat::particle_gen::{
    attach_mode, AssociationFollow, AttachType, SoundGeneratorDef, ASSOCIATION_FOLLOW_RATE_SNAP,
};

const CASTER_WORLD: Vec3 = Vec3::new(4.0, 1.0, -2.0);
const TARGET_WORLD: Vec3 = Vec3::new(9.0, 1.5, 3.0);
const WALK: Vec3 = Vec3::new(20.0, 0.0, -7.0);

const POSITION_FOLLOW: AssociationFollow = AssociationFollow {
    follow_position: true,
    follow_facing: false,
    factor: ASSOCIATION_FOLLOW_RATE_SNAP,
};

struct Playing {
    app: App,
    caster: Entity,
    target: Entity,
    voice: Entity,
}

impl Playing {
    /// Starts `sound` on a caster aimed at a target and holds its cue as a playing voice.
    fn start(sound: SoundGeneratorDef) -> Self {
        let skeleton = synthetic_skeleton();
        let pose = synthetic_pose(&skeleton);
        let mut app = particle_app();
        app.init_resource::<Time>()
            .add_systems(Update, follow_sfx_voices.after(spawn_particle_generators));
        let caster = spawn_posed_actor(&mut app, &skeleton, &pose, CASTER_WORLD);
        let target = spawn_posed_actor(&mut app, &skeleton, &pose, TARGET_WORLD);
        let mut assets = crate::scheduler_runtime::ActionAssets::default();
        assets.sound_defs.insert(
            SYNTHETIC_GENERATOR,
            SoundGeneratorDef {
                sep_id: SYNTHETIC_SEP,
                ..sound
            },
        );
        let mut sep = vec![0u8; 16];
        sep[8..12].copy_from_slice(&SYNTHETIC_SE.to_le_bytes());
        assets.seps.insert(
            SYNTHETIC_SEP,
            ffxi_dat::sep::Sep::parse(SYNTHETIC_SEP, &sep).unwrap(),
        );
        app.world_mut()
            .entity_mut(caster)
            .insert((assets, crate::scheduler_runtime::ActionTarget(Some(target))));
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor: caster,
            target: Some(target),
            stage: particle_stage(SYNTHETIC_GENERATOR),
            scheduler: SYNTHETIC_GENERATOR,
        });
        app.update();
        let cues: Vec<SfxEvent> = drain_sfx(&mut app);
        only_emitter(&cues, SYNTHETIC_SE);
        let voice = app.world_mut().spawn(SfxVoice::for_request(cues[0])).id();
        Self {
            app,
            caster,
            target,
            voice,
        }
    }

    fn emitter(&self) -> Vec3 {
        self.app
            .world()
            .get::<SfxVoice>(self.voice)
            .and_then(SfxVoice::emitter)
            .expect("the voice keeps a point")
    }

    fn walk(&mut self, actor: Entity) -> Vec3 {
        let mut transform = self.app.world_mut().get_mut::<Transform>(actor).unwrap();
        transform.translation += WALK;
        self.app.update();
        self.emitter()
    }
}

fn on_source(association: Option<AssociationFollow>) -> SoundGeneratorDef {
    SoundGeneratorDef {
        attach_type: AttachType::SourceActor,
        attach_mode: attach_mode::SOURCE,
        attach_eid: 1,
        association,
        ..Default::default()
    }
}

fn on_target(association: Option<AssociationFollow>) -> SoundGeneratorDef {
    SoundGeneratorDef {
        attach_type: AttachType::TargetActor,
        attach_mode: attach_mode::TARGET,
        attach_target_reference: 1,
        association,
        ..Default::default()
    }
}

#[test]
fn a_following_sound_moves_with_its_actor() {
    let mut playing = Playing::start(on_source(Some(POSITION_FOLLOW)));
    let start = playing.emitter();
    let moved = playing.walk(playing.caster);
    assert!(
        moved.distance(start + WALK) < FRAME_TOLERANCE,
        "{moved:?} must follow the caster from {start:?}"
    );

    let mut playing = Playing::start(on_target(Some(POSITION_FOLLOW)));
    let start = playing.emitter();
    assert_eq!(playing.walk(playing.caster), start);
    let moved = playing.walk(playing.target);
    assert!(
        moved.distance(start + WALK) < FRAME_TOLERANCE,
        "{moved:?} must follow the target from {start:?}"
    );
}

#[test]
fn a_sound_without_the_follow_word_stays_where_it_started() {
    let mut playing = Playing::start(on_source(None));
    let start = playing.emitter();
    assert_eq!(playing.walk(playing.caster), start);
}

#[test]
fn an_unattached_sound_stays() {
    let unattached = SoundGeneratorDef {
        base_position: CASTER_WORLD.to_array(),
        association: Some(POSITION_FOLLOW),
        ..Default::default()
    };
    let mut playing = Playing::start(unattached);
    let start = playing.emitter();
    assert_eq!(playing.walk(playing.caster), start);
}

#[test]
fn a_removed_actor_leaves_the_sound_at_its_last_point() {
    for (sound, removes_target) in [
        (on_source(Some(POSITION_FOLLOW)), false),
        (on_target(Some(POSITION_FOLLOW)), true),
    ] {
        let mut playing = Playing::start(sound);
        let actor = if removes_target {
            playing.target
        } else {
            playing.caster
        };
        let last = playing.walk(actor);
        playing.app.world_mut().entity_mut(actor).despawn();
        playing.app.update();
        assert_eq!(playing.emitter(), last);
    }
}
