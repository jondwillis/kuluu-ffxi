//! A monster that engages a target beside or behind it: the turn leads the draw, the drawn yaw
//! waits for the draw to end, and the turn's clips leave the draw on slot 1
//! (docs/engage-draw-during-turn-paired-observation-implement-084c-w295-20261225.json).

use super::baseline_motion_tests::{baseline_actor, frame};
use super::pose_resolution_tests::{keyed_test_anim, synth_routines};
use super::prepared_motion_tests::{clip, role};
use super::*;
use crate::combat_stance::{predict_entities_system, EntityPrediction, MotionProbe};
use ffxi_actor::motion_queue::MotionNodeId;
use kuluu_render_core::components::{IsSelf, WorldEntity};
use kuluu_render_core::snapshot::SceneState;
use kuluu_snapshot::EntityKind;

/// Skeleton frames of the unarmed race draw `ink?`: 18 clip frames at half rate, 1.2 s.
const DRAW_FRAMES: usize = 36;

const ID: u32 = 1;

/// An actor whose weapon draw is `ink?`, seen idle by the live pose system, on its wire entity.
struct Scene {
    app: App,
    actor: Entity,
}

impl Scene {
    fn new(kind: EntityKind) -> Self {
        bevy::tasks::ComputeTaskPool::get_or_init(Default::default);
        let is_self = kind == EntityKind::Pc;
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<EntityPrediction>()
            .init_resource::<crate::cutscene_actor_state::CutsceneActorState>()
            .init_resource::<combat_stance::EntityMotion>()
            .init_resource::<combat_stance::RestStance>()
            .init_resource::<combat_stance::WalkMode>()
            .init_resource::<combat_stance::SelfMoveIntent>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<crate::scene::TrackedEntities>()
            .insert_resource(crate::scene::Target { id: Some(2) })
            .insert_resource(MotionProbe::init())
            .add_systems(
                Update,
                (predict_entities_system, tick_live_ffxi_actors).chain(),
            );
        let mut actor = render_actor_stub(ID);
        actor.skin_slot = app
            .world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_skin();
        actor.animations = Arc::new(vec![keyed_test_anim(b"idl0", 0, 14)]);
        actor.battle_clips = Arc::new(vec![
            keyed_test_anim(b"ink0", 0, DRAW_FRAMES),
            keyed_test_anim(b"btl0", 0, 14),
        ]);
        actor.routines = Arc::new(synth_routines(&[(b"in 0", b"ink?")]));
        let wire = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: ID,
                    act_index: 1,
                    kind,
                },
                Transform::default(),
            ))
            .id();
        if is_self {
            app.world_mut().entity_mut(wire).insert(IsSelf);
        }
        let actor = app
            .world_mut()
            .spawn((
                actor,
                GlobalTransform::default(),
                Visibility::Inherited,
                ChildOf(wire),
            ))
            .id();
        let snapshot = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
        snapshot.zone_id = Some(270);
        snapshot.self_char_id = is_self.then_some(ID);
        snapshot.entities.push(kuluu_snapshot::Entity {
            id: ID,
            act_index: 1,
            kind,
            name: Some("Engager".into()),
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
        let mut scene = Self { app, actor };
        scene.receive(Vec3::ZERO, 0, false);
        scene.run(3);
        scene
    }

    /// One server update: the place, the heading and the battle status in one packet.
    fn receive(&mut self, pos: Vec3, heading: u8, engaged: bool) {
        let world = self.app.world_mut();
        world
            .resource_mut::<EntityPrediction>()
            .observe(ID, pos, heading, 40, 40);
        let status = if engaged {
            ffxi_proto::decode::animation::ATTACK
        } else {
            ffxi_proto::decode::animation::NONE
        };
        let snapshot = &mut world.resource_mut::<SceneState>().snapshot;
        snapshot.entities[0].animation = status;
        snapshot.self_server_status = status;
    }

    /// The own status in the last 0x037.
    fn report(&mut self, status: u8) {
        self.app
            .world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .received_self_server_status = Some(status);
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

    fn drawing(&self) -> bool {
        let actor = self.app.world().get::<FfxiRenderActor>(self.actor).unwrap();
        matches!(actor.engage, EngageMachine::Drawing { .. })
    }

    /// Runs until the draw starts. Returns the frames that passed before the one it started on.
    fn run_to_draw(&mut self) -> usize {
        for before in 0..10 {
            self.run(1);
            if self.drawing() {
                return before;
            }
        }
        panic!("the draw never started");
    }

    /// Degrees the drawn yaw is away from the heading it had before the engage.
    fn turned(&self) -> f32 {
        let prediction = self.app.world().resource::<EntityPrediction>();
        prediction.by_id[&ID]
            .rendered_heading_rad
            .to_degrees()
            .abs()
    }
}

#[test]
fn a_mob_holds_its_drawn_yaw_while_it_draws() {
    for (heading, total) in [(64, 90.0), (128, 180.0)] {
        let mut scene = Scene::new(EntityKind::Mob);
        scene.receive(Vec3::ZERO, heading, true);
        let lead = scene.run_to_draw();
        let held = scene.turned();
        let mut drawn = 0;
        while scene.drawing() {
            assert!(
                (scene.turned() - held).abs() < 0.01,
                "{total}: the yaw went from {held} to {} in draw frame {drawn}",
                scene.turned()
            );
            scene.run(1);
            drawn += 1;
        }
        assert_eq!(drawn, DRAW_FRAMES, "{total}: the draw runs once, whole");
        // The reference holds 50 of 90 and 99 of 180 degrees.
        assert!(
            (0.45..0.65).contains(&(held / total)),
            "{total}: held at {held}"
        );
        assert_eq!(lead, 3, "{total}: the turn leads the draw by 0.1 s");
        scene.run(5);
        assert!(
            total - scene.turned() > 4.0,
            "{total}: the rest of the turn is eased, not cut"
        );
        scene.run(10);
        assert!(
            total - scene.turned() < 2.0,
            "{total}: {} at 0.5 s after the draw",
            scene.turned()
        );
    }
}

/// The record's reference yaw in each frame before the hold: 0.235 of the gap from the first
/// frame on.
#[test]
fn every_frame_of_the_leading_turn_eases_at_the_reference_rate() {
    let mut scene = Scene::new(EntityKind::Mob);
    scene.receive(Vec3::ZERO, 64, true);
    for (frame, reference) in [21.1, 37.2, 49.6].into_iter().enumerate() {
        scene.run(1);
        let turned = scene.turned();
        assert!((turned - reference).abs() < 0.5, "frame {frame}: {turned}");
    }
}

#[test]
fn a_mob_that_faces_its_target_draws_at_once() {
    let mut scene = Scene::new(EntityKind::Mob);
    scene.receive(Vec3::ZERO, 0, true);
    assert_eq!(scene.run_to_draw(), 0);
    for _ in 0..DRAW_FRAMES - 1 {
        scene.run(1);
        assert!(scene.drawing());
        assert_eq!(scene.turned(), 0.0);
    }
    scene.run(1);
    assert!(!scene.drawing());
}

#[test]
fn a_mob_that_disengages_or_moves_off_ends_its_held_turn() {
    for (pos, engaged) in [(Vec3::ZERO, false), (Vec3::new(2.0, 0.0, 0.0), true)] {
        let mut scene = Scene::new(EntityKind::Mob);
        scene.receive(Vec3::ZERO, 64, true);
        scene.run_to_draw();
        scene.run(5);
        scene.receive(pos, 64, engaged);
        // The arrival budget of one server update is half a second.
        scene.run(14);
        assert!(
            90.0 - scene.turned() < 2.0,
            "engaged {engaged}: {}",
            scene.turned()
        );
    }
}

/// The local player's facing is not predicted, so no turn delays its draw, whatever heading the
/// server sent for it.
#[test]
fn the_players_own_draw_does_not_wait_for_a_turn() {
    let mut scene = Scene::new(EntityKind::Pc);
    scene.receive(Vec3::ZERO, 64, true);
    assert_eq!(scene.run_to_draw(), 0);
    scene.run(DRAW_FRAMES - 1);
    assert!(scene.drawing());
    scene.run(1);
    assert!(!scene.drawing());
}

/// The accept alone publishes the engaged byte; the own draw starts on the status the server reports.
#[test]
fn the_players_own_draw_waits_for_the_reported_status() {
    use ffxi_proto::decode::animation::{ATTACK, NONE};
    let mut scene = Scene::new(EntityKind::Pc);
    scene.report(NONE);
    scene.receive(Vec3::ZERO, 0, true);
    scene.run(10);
    assert!(!scene.drawing());
    scene.report(ATTACK);
    assert_eq!(scene.run_to_draw(), 0);
}

/// A clip of `keys` keys that plays `rate` keys per skeleton frame.
pub(super) fn paced_clip(id: &str, keys: usize, rate: f32) -> SkeletonAnimation {
    let mut paced = (*clip(id)).clone();
    paced.num_frames = keys;
    paced.key_frame_duration = rate;
    for frames in paced.key_frame_sets.values_mut() {
        let last = *frames.last().expect("authored keys");
        frames.resize(keys, last);
    }
    paced
}

fn begin_turn_stage(
    actor: &mut FfxiRenderActor,
    id: &str,
    duration_frames: f32,
    transition_in: u16,
) {
    actor.begin_turn_motion(
        DatId::from_str(id),
        CompletionMotion {
            local_clips: &[],
            duration_frames,
            max_loops: 1,
            transition_in: HalfFrames::from_dat(transition_in),
            transition_out: HalfFrames::ZERO,
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        },
    );
}

/// How the draw clip played on one slot.
#[derive(Default)]
struct DrawOnSlot {
    starts: Vec<MotionNodeId>,
    /// The furthest clip frame, of 18.
    reached: f32,
    /// Draw frames from the draw's start on which the slot held it.
    held_for: usize,
}

/// Slots 0 and 1 of an engage whose turn routine starts `turn_at` frames after the draw: `wlk?`,
/// then 0.24 s later `idl?`, which blends in over 0.5 s.
fn draw_with_a_turn(turn_at: Option<i32>) -> [DrawOnSlot; 2] {
    let mut actor = baseline_actor(&[], &[]);
    actor.animations = Arc::new(vec![
        paced_clip("idl0", 15, 1.0),
        paced_clip("idl1", 15, 1.0),
    ]);
    actor.battle_clips = Arc::new(vec![
        paced_clip("wlk0", 9, 1.0),
        paced_clip("wlk1", 9, 1.0),
        paced_clip("ink0", 19, 0.5),
        paced_clip("ink1", 19, 0.5),
        paced_clip("btl0", 15, 1.0),
        paced_clip("btl1", 15, 1.0),
    ]);
    actor.routines = Arc::new(synth_routines(&[(b"in 0", b"ink?")]));

    let mut slots = [DrawOnSlot::default(), DrawOnSlot::default()];
    let mut sequence = 0;
    for at in -5..DRAW_FRAMES as i32 {
        if Some(at) == turn_at {
            begin_turn_stage(&mut actor, "wlk?", 22.0, 10);
        }
        if Some(at) == turn_at.map(|start| start + 7) {
            begin_turn_stage(&mut actor, "idl?", 60.0, 30);
        }
        let state = step_engage(&mut actor, at >= 0, false, 1.0);
        actor.inputs = inputs_for_pose(PoseState::Idle, false);
        actor.inputs.engage_state = state;
        frame(&mut actor, &mut sequence);
        for (index, slot) in slots.iter_mut().enumerate() {
            let queue = actor.prepared_motions().unwrap();
            for node in queue
                .nodes(role(index))
                .filter(|node| node.clip.as_str().starts_with("ink"))
            {
                if !slot.starts.contains(&node.id) {
                    slot.starts.push(node.id);
                }
                slot.reached = slot.reached.max(node.key_clock);
                slot.held_for = at as usize + 1;
            }
        }
    }
    slots
}

#[test]
fn a_turn_clip_leaves_the_draw_on_slot_1() {
    let [body, upper] = draw_with_a_turn(Some(-3));
    assert_eq!(upper.starts.len(), 1, "slot 1 starts the draw once");
    assert_eq!(upper.held_for, DRAW_FRAMES, "slot 1 keeps the draw");
    assert!(upper.reached >= 17.5, "slot 1 stops at {}", upper.reached);
    assert_eq!(body.starts.len(), 1, "slot 0 starts the draw once");
    assert!(
        (9.0..17.0).contains(&body.reached),
        "the turn takes slot 0 at {}",
        body.reached
    );
}

#[test]
fn a_turn_that_starts_in_the_draw_takes_slot_0_only() {
    let [body, upper] = draw_with_a_turn(Some(1));
    assert_eq!(upper.starts.len(), 1, "slot 1 starts the draw once");
    assert_eq!(upper.held_for, DRAW_FRAMES, "slot 1 keeps the draw");
    assert!(upper.reached >= 17.5, "slot 1 stops at {}", upper.reached);
    assert_eq!(body.starts.len(), 1, "slot 0 does not restart the draw");
}

#[test]
fn a_draw_without_a_turn_plays_whole_on_both_slots() {
    for slot in draw_with_a_turn(None) {
        assert_eq!(slot.starts.len(), 1);
        assert_eq!(slot.held_for, DRAW_FRAMES);
        assert!(slot.reached >= 17.5, "stops at {}", slot.reached);
    }
}
