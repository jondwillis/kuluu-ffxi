//! The held cast clip `mw0?` of a player: it runs from the server's cast start to the finish
//! clip, on the player's own character and on another player
//! (docs/play-clip-sequences-paired-implement-084c-w316-20261224.json).

use super::pose_resolution_tests::{keyed_test_anim, synth_routines};
use super::*;
use kuluu_render_core::snapshot::{EventLog, SceneState};
use kuluu_snapshot::{EntityKind, SelfCasting, ViewerEvent};

const ID: u32 = 7;

const START_CURE: u32 = u32::from_le_bytes(*b"cawh");
const INTERRUPT: u32 = u32::from_le_bytes(*b"spwh");

/// The spell id a finish carries.
const CURE: u32 = 1;
/// An id past the wire's spell range, which names no effect file.
const NO_SUCH_SPELL: u32 = u32::MAX;

/// A player that ships `mw0?` as its white magic cast clip, seen idle by the live pose system.
struct Caster {
    app: App,
    actor: Entity,
}

impl Caster {
    fn new(is_self: bool) -> Self {
        bevy::tasks::ComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<EventLog>()
            .init_resource::<SpellSuffixCache>()
            .init_resource::<ActorDatRoot>()
            .init_resource::<crate::melee_swing::MeleeTravel>()
            .init_resource::<combat_stance::EntityMotion>()
            .init_resource::<combat_stance::RestStance>()
            .init_resource::<combat_stance::WalkMode>()
            .init_resource::<combat_stance::SelfMoveIntent>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<crate::scene::Target>()
            .init_resource::<crate::scene::TrackedEntities>()
            .add_systems(
                Update,
                (dispatch_action_overlay, tick_live_ffxi_actors).chain(),
            );
        let mut actor = render_actor_stub(ID);
        actor.skin_slot = app
            .world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_skin();
        actor.animations = Arc::new(
            [b"idl0", b"run0", b"wlk0", b"mw00", b"mw10"]
                .map(|id| keyed_test_anim(id, 0, 14))
                .to_vec(),
        );
        actor.routines = Arc::new(synth_routines(&[(b"cawh", b"mw0?")]));
        let actor = app
            .world_mut()
            .spawn((actor, GlobalTransform::default(), Visibility::Inherited))
            .id();
        let snapshot = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
        snapshot.zone_id = Some(230);
        snapshot.self_char_id = is_self.then_some(ID);
        snapshot.entities.push(kuluu_snapshot::Entity {
            id: ID,
            act_index: 1,
            kind: EntityKind::Pc,
            name: Some("Caster".into()),
            pos: Default::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 1,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        });
        let mut caster = Self { app, actor };
        caster.run(3);
        caster
    }

    /// Runs `frames` drawn frames at 30 frames per second.
    fn run(&mut self, frames: usize) {
        for _ in 0..frames {
            self.app
                .world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / FRAME_RATE));
            self.app.update();
        }
    }

    /// Delivers one server action of the caster and draws the frame that reads it.
    fn receive(&mut self, action_kind: u8, action_id: u32, animation: Option<u16>) {
        self.app
            .world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::ActionStarted {
                actor_id: ID,
                action_id,
                action_kind,
                target_id: Some(ID),
                result: None,
                animation,
                outcome: None,
                first_value: None,
                first_resolution: None,
            });
        self.run(1);
    }

    fn set_gauge(&mut self, running: bool) {
        self.app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_casting = running.then(|| SelfCasting {
            name: "Dia".into(),
            elapsed_ms: 0,
            total_ms: 1368,
            interrupted: false,
        });
    }

    fn set_moving(&mut self, moving: bool) {
        let mut intent = self
            .app
            .world_mut()
            .resource_mut::<combat_stance::SelfMoveIntent>();
        intent.moving = moving;
        intent.forward = if moving { 1.0 } else { 0.0 };
    }

    fn actor(&self) -> &FfxiRenderActor {
        self.app.world().get::<FfxiRenderActor>(self.actor).unwrap()
    }

    /// The newest clip on the legs slot.
    fn base_clip(&self) -> String {
        self.actor()
            .motion_playback()
            .layers
            .iter()
            .rfind(|layer| layer.slot == 0)
            .map(|layer| layer.clip.as_str())
            .unwrap_or_default()
    }
}

/// The action event reaches the renderer before the snapshot that carries the Casting Time gauge.
#[test]
fn the_own_cast_clip_starts_before_the_gauge_arrives() {
    let mut caster = Caster::new(true);
    assert_eq!(caster.base_clip(), "idl0");
    caster.receive(MAGIC_START_CATEGORY, START_CURE, None);
    assert_eq!(caster.base_clip(), "mw00");
    caster.set_gauge(true);
    caster.run(10);
    assert_eq!(caster.base_clip(), "mw00");
}

/// The gauge of a short cast (Dia, 1.37 s) ends before the server's finish.
#[test]
fn the_own_cast_clip_outlasts_the_gauge() {
    let mut caster = Caster::new(true);
    caster.set_gauge(true);
    caster.receive(MAGIC_START_CATEGORY, START_CURE, None);
    caster.run(41);
    caster.set_gauge(false);
    caster.run(8);
    assert_eq!(caster.base_clip(), "mw00");
    assert!(caster.actor().cast_posing());
}

#[test]
fn a_server_interrupt_ends_the_own_cast_clip() {
    let mut caster = Caster::new(true);
    caster.set_gauge(true);
    caster.receive(MAGIC_START_CATEGORY, START_CURE, None);
    assert!(caster.actor().cast_posing());
    caster.receive(MAGIC_START_CATEGORY, INTERRUPT, None);
    assert!(!caster.actor().cast_posing());
    assert_eq!(caster.base_clip(), "idl0");
}

/// The server's interrupt arrives seconds after the step that causes it
/// (docs/cast-effect-interrupt-census-implement-b978-w65-20261223.json `rule`).
#[test]
fn a_step_ends_the_own_cast_clip_before_the_interrupt() {
    let mut caster = Caster::new(true);
    caster.set_gauge(true);
    caster.receive(MAGIC_START_CATEGORY, START_CURE, None);
    assert!(caster.actor().cast_posing());
    caster.set_moving(true);
    caster.run(1);
    assert!(!caster.actor().cast_posing());
    caster.set_moving(false);
    caster.run(5);
    assert!(!caster.actor().cast_posing(), "stopping does not resume it");
}

/// The finish routine's clip starts after the pose pass that reads the finish event.
#[test]
fn the_cast_clip_hands_over_to_the_finish_clip_without_idle() {
    for is_self in [false, true] {
        let mut caster = Caster::new(is_self);
        caster.receive(MAGIC_START_CATEGORY, START_CURE, None);
        caster.run(20);
        caster.receive(ffxi_proto::melee::CATEGORY_MAGIC_FINISH, CURE, Some(0));
        assert_eq!(caster.base_clip(), "mw00", "is_self={is_self}");
        caster.run(3);
        assert_eq!(caster.base_clip(), "mw00", "is_self={is_self}");

        let entity = caster.actor;
        caster
            .app
            .world_mut()
            .get_mut::<FfxiRenderActor>(entity)
            .unwrap()
            .begin_completion_motion(
                DatId::from_str("mw1?"),
                CompletionMotion {
                    local_clips: &[],
                    duration_frames: 0.0,
                    max_loops: 1,
                    transition_in: HalfFrames::ZERO,
                    transition_out: HalfFrames::ZERO,
                    clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                },
            );
        caster.run(1);
        assert_eq!(caster.base_clip(), "mw10", "is_self={is_self}");
    }
}

#[test]
fn a_finish_without_an_effect_file_ends_the_cast_clip_at_once() {
    let mut caster = Caster::new(false);
    caster.receive(MAGIC_START_CATEGORY, START_CURE, None);
    caster.receive(
        ffxi_proto::melee::CATEGORY_MAGIC_FINISH,
        NO_SUCH_SPELL,
        None,
    );
    assert!(!caster.actor().cast_posing());
}

#[test]
fn a_finish_clip_that_never_starts_does_not_hold_the_cast_clip() {
    let mut caster = Caster::new(false);
    caster.receive(MAGIC_START_CATEGORY, START_CURE, None);
    caster.receive(ffxi_proto::melee::CATEGORY_MAGIC_FINISH, CURE, Some(0));
    caster.run(150);
    assert!(!caster.actor().cast_posing());
    assert_eq!(caster.base_clip(), "idl0");
}
