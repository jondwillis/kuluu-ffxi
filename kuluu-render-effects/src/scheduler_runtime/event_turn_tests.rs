//! The turn of a standing NPC to the talker, and back at the event end, against the reference
//! trace in docs/npc-talk-turn-observations-implement-084c-w314-20261224.json.

use super::*;
use kuluu_render_actors::combat_stance::{
    heading_to_rad, predict_entities_system, EntityPrediction, MotionProbe, RemoteTransformSet,
};
use kuluu_render_core::test_support::SELF_ID;
use std::f32::consts::{PI, TAU};

/// Femitte in Southern San d'Oria, as the server places her.
const FEMITTE: u32 = 17_719_491;
const REST_HEADING: u8 = 97;
const PLACE: kuluu_snapshot::Vec3 = kuluu_snapshot::Vec3 {
    x: -17.154,
    y: 12.203,
    z: 2.1,
};
/// The talk places of the trace, as ground coordinates of the player.
const BEHIND: (f32, f32) = (-15.0, 14.3);
const SIDE: (f32, f32) = (-15.1, 10.0);

const RIGHT: [u8; 4] = *b"@tr0";
const LEFT: [u8; 4] = *b"@tl0";

/// One reference frame of the trace.
const FRAME_SECS: f32 = 4.0 / 60.0;
/// The angle that is left after each frame of the trace, as a share of the whole turn.
const LEFT_AFTER_FRAME: [f32; 5] = [0.586, 0.344, 0.201, 0.118, 0.069];
/// Frames after which the trace shows no turn.
const SETTLED_FRAMES: usize = 40;

#[derive(Resource, Default)]
struct Reports(Vec<CutsceneMotionDone>);

fn collect_reports(mut done: MessageReader<CutsceneMotionDone>, mut reports: ResMut<Reports>) {
    reports.0.extend(done.read().copied());
}

struct Talk {
    app: App,
    npc: Entity,
}

impl Talk {
    fn new(player: (f32, f32)) -> Self {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<EntityPrediction>()
            .init_resource::<CutsceneActorState>()
            .init_resource::<Reports>()
            .insert_resource(MotionProbe::init())
            .add_plugins(NpcTurnRoutinePlugin)
            .add_systems(
                Update,
                (
                    predict_entities_system.in_set(RemoteTransformSet),
                    apply_cutscene_actor_cues,
                    release_cutscene_actors,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                collect_reports.after(event_turn::drive_event_actor_turns),
            );
        let world = app.world_mut();
        world
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .entities
            .push(femitte());
        let place = kuluu_render_core::coords::ffxi_to_bevy(PLACE);
        world
            .resource_mut::<EntityPrediction>()
            .observe(FEMITTE, place, REST_HEADING, 40, 40);
        world
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .set_self_id(Some(SELF_ID));
        let entity = |id, kind| WorldEntity {
            id,
            act_index: 0,
            kind,
        };
        let npc = world
            .spawn((
                entity(FEMITTE, kuluu_snapshot::EntityKind::Npc),
                Transform::from_translation(place)
                    .with_rotation(kuluu_render_core::coords::heading_to_quat(REST_HEADING)),
            ))
            .id();
        let routines = [LEFT, RIGHT].map(|name| {
            (
                ffxi_dat::datid::DatId::from_name(&name),
                Scheduler {
                    name,
                    stages: Vec::new(),
                },
            )
        });
        world.spawn((
            kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test(
                FEMITTE,
                routines.into_iter().collect(),
            ),
            ChildOf(npc),
        ));
        let me = world
            .spawn((
                entity(SELF_ID, kuluu_snapshot::EntityKind::Pc),
                IsSelf,
                Transform::from_translation(kuluu_render_core::coords::ffxi_to_bevy(
                    kuluu_snapshot::Vec3 {
                        x: player.0,
                        y: player.1,
                        z: PLACE.z,
                    },
                )),
            ))
            .id();
        let mut tracked = world.resource_mut::<kuluu_render_actors::scene::TrackedEntities>();
        tracked.by_id.insert(FEMITTE, npc);
        tracked.by_id.insert(SELF_ID, me);
        let mut talk = Self { app, npc };
        talk.frame();
        talk
    }

    /// A player who stands `turn` heading steps (256 a circle) from where Femitte faces.
    fn at_turn(turn: f32) -> Self {
        let heading = (f32::from(REST_HEADING) + turn) * TAU / 256.0;
        Self::new((PLACE.x + 3.0 * heading.cos(), PLACE.y - 3.0 * heading.sin()))
    }

    fn push(&mut self, event: kuluu_snapshot::ViewerEvent) {
        self.app
            .world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(event);
    }

    /// The turn of 0x1E.
    fn look_at_player(&mut self) {
        self.look_at_player_with(true);
    }

    fn look_at_player_with(&mut self, turn_step: bool) {
        self.push(kuluu_snapshot::ViewerEvent::Cutscene {
            cue: CutsceneCue::ActorLookAt {
                actor: kuluu_snapshot::CutsceneActor::Entity { server_id: FEMITTE },
                target: kuluu_snapshot::CutsceneActor::LocalPlayer,
                turn_step,
            },
        });
    }

    fn yaw(&mut self, heading: i32) {
        self.push(kuluu_snapshot::ViewerEvent::Cutscene {
            cue: CutsceneCue::ActorTurn {
                actor: kuluu_snapshot::CutsceneActor::Entity { server_id: FEMITTE },
                heading,
            },
        });
    }

    fn reports(&self) -> &[CutsceneMotionDone] {
        &self.app.world().resource::<Reports>().0
    }

    fn leave_model_mode(&mut self) {
        self.push(kuluu_snapshot::ViewerEvent::Cutscene {
            cue: CutsceneCue::ActorFlag {
                target: kuluu_snapshot::CutsceneActor::Entity { server_id: FEMITTE },
                flag: kuluu_snapshot::EventActorFlag::ModelMode,
                set: false,
            },
        });
    }

    fn stop_routines(&mut self) {
        self.app
            .world_mut()
            .entity_mut(self.npc)
            .remove::<ActiveSchedulers>();
    }

    fn end_event(&mut self) {
        self.push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
    }

    fn frame(&mut self) {
        self.app
            .world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(FRAME_SECS));
        self.app.update();
    }

    fn settle(&mut self) {
        for _ in 0..SETTLED_FRAMES {
            self.frame();
        }
    }

    fn drawn_heading(&self) -> f32 {
        let transform = self.app.world().get::<Transform>(self.npc).unwrap();
        -transform.rotation.to_euler(EulerRot::YXZ).0
    }

    fn started(&self) -> Vec<[u8; 4]> {
        self.app
            .world()
            .get::<ActiveSchedulers>(self.npc)
            .map(|running| running.routine_names().collect())
            .unwrap_or_default()
    }

    /// Runs the first frames of a turn of `turn` radians to `target`, positive for an increasing
    /// heading, and checks the angle that each one leaves.
    fn assert_eases(&mut self, target: f32, turn: f32) {
        for (index, share) in LEFT_AFTER_FRAME.into_iter().enumerate() {
            self.frame();
            let left = signed_angle(target - self.drawn_heading());
            assert!(
                (left - turn * share).abs() < 0.02,
                "frame {index}: {left} rad left, the reference has {}",
                turn * share
            );
        }
    }
}

fn signed_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

fn heading_towards(player: (f32, f32)) -> f32 {
    -(player.1 - PLACE.y).atan2(player.0 - PLACE.x)
}

fn femitte() -> kuluu_snapshot::Entity {
    kuluu_snapshot::Entity {
        id: FEMITTE,
        act_index: 195,
        kind: kuluu_snapshot::EntityKind::Npc,
        name: None,
        pos: PLACE,
        heading: REST_HEADING,
        hp_pct: Some(100),
        bt_target_id: 0,
        face_target: 0,
        position_update: None,
        claim_id: 0,
        speed: 40,
        speed_base: 40,
        look: None,
        animation: 0,
        animationsub: 0,
        mount: None,
        status: kuluu_snapshot::status_type::NORMAL,
        char_flags: Default::default(),
        monstrosity: false,
        monster_name: None,
        costume: None,
        name_vis: None,
    }
}

/// The turn is 127.55 steps, so the rounded heading bytes 97 and 225 name the wrong side.
#[test]
fn a_talk_from_behind_steps_right_once() {
    let mut talk = Talk::new(BEHIND);
    talk.look_at_player();
    talk.settle();
    assert_eq!(talk.started(), [RIGHT]);
    talk.look_at_player();
    talk.settle();
    assert_eq!(
        talk.started(),
        [RIGHT],
        "a second look at the same place turns nothing"
    );
}

/// The two event 36 witnesses in radians: 1.82 is 17846783 in its dft0 gesture, and 2.32 is
/// 17846781 standing idle. Neither played a step in the reference
/// (docs/event36-op4a-turn-step-reference-implement-084c-w759-20261226.json).
#[test]
fn a_turn_without_a_step_eases_like_a_talk_turn_and_plays_none() {
    for turn in [1.82_f32, -2.32] {
        let heading = f32::from(REST_HEADING) * TAU / 256.0 + turn;
        let player = (PLACE.x + 3.0 * heading.cos(), PLACE.y - 3.0 * heading.sin());
        let mut talk = Talk::new(player);
        talk.look_at_player_with(false);
        talk.settle();
        assert_eq!(talk.started(), Vec::<[u8; 4]>::new(), "turn {turn}");
        assert!(
            signed_angle(heading_towards(player) - talk.drawn_heading()).abs() < 0.02,
            "turn {turn}: the yaw still turns"
        );
    }
}

#[test]
fn a_talk_from_the_side_steps_left_once() {
    let mut talk = Talk::new(SIDE);
    talk.look_at_player();
    talk.settle();
    assert_eq!(talk.started(), [LEFT]);
}

/// 0x59 case 1 with 5 percent, as zone 94 event 174 runs it: each tick closes 1/160 of the angle.
/// The turn back after the event runs at the usual rate.
#[test]
fn an_event_turn_rate_slows_the_turn_until_the_event_ends() {
    const PERCENT: i32 = 5;
    const FRAMES: usize = 15;
    let mut talk = Talk::new(SIDE);
    let rest = talk.drawn_heading();
    let turn = signed_angle(heading_towards(SIDE) - rest);
    talk.push(kuluu_snapshot::ViewerEvent::Cutscene {
        cue: CutsceneCue::ActorFlag {
            target: kuluu_snapshot::CutsceneActor::Entity { server_id: FEMITTE },
            flag: kuluu_snapshot::EventActorFlag::TurnRate { percent: PERCENT },
            set: true,
        },
    });
    talk.look_at_player();
    for _ in 0..FRAMES {
        talk.frame();
    }
    let ticks = FRAMES as f32 * FRAME_SECS * 60.0;
    let left = signed_angle(heading_towards(SIDE) - talk.drawn_heading());
    assert!(
        (left - turn * (159.0_f32 / 160.0).powf(ticks)).abs() < 0.01,
        "{left} rad left of {turn}"
    );

    let turned = signed_angle(talk.drawn_heading() - rest);
    talk.end_event();
    talk.assert_eases(rest, -turned);
}

#[test]
fn a_talk_turn_eases_by_the_routine_frames_of_the_update() {
    let mut talk = Talk::new(SIDE);
    talk.app.insert_resource(RoutineClock::paced());
    let start = talk.drawn_heading();
    let target = heading_towards(SIDE);
    talk.look_at_player();
    talk.frame();
    assert!(signed_angle(talk.drawn_heading() - start).abs() < 1e-4);

    talk.app
        .world_mut()
        .resource_mut::<RoutineClock>()
        .advance(0.035);
    talk.frame();
    let left = signed_angle(target - talk.drawn_heading());
    let two_ticks = signed_angle(target - start) * 0.875 * 0.875;
    assert!((left - two_ticks).abs() < 1e-3, "{left} {two_ticks}");
}

#[test]
fn a_talk_turn_eases_as_the_reference_does() {
    for (player, turn) in [(BEHIND, 3.1305), (SIDE, -1.5603)] {
        let mut talk = Talk::new(player);
        talk.look_at_player();
        talk.assert_eases(heading_towards(player), turn);
    }
}

#[test]
fn a_talk_turn_of_32_steps_or_less_eases_without_a_step() {
    for (turn, step) in [
        (31.6, None),
        (-31.6, None),
        (32.6, Some(RIGHT)),
        (-32.6, Some(LEFT)),
    ] {
        let mut talk = Talk::at_turn(turn);
        talk.look_at_player();
        let radians = turn * TAU / 256.0;
        talk.assert_eases(heading_to_rad(REST_HEADING) + radians, radians);
        assert_eq!(talk.started(), Vec::from_iter(step), "a turn of {turn}");
    }
}

#[test]
fn a_talk_turn_takes_the_short_way_round() {
    for (turn, step) in [(127.8, RIGHT), (128.3, LEFT)] {
        let mut talk = Talk::at_turn(turn);
        talk.look_at_player();
        talk.settle();
        assert_eq!(talk.started(), [step], "a turn of {turn}");
    }
}

#[test]
fn the_event_end_turns_the_npc_back_with_the_step() {
    for (player, turn, steps) in [
        (BEHIND, -3.1305, [RIGHT, LEFT]),
        (SIDE, 1.5603, [LEFT, RIGHT]),
    ] {
        let mut talk = Talk::new(player);
        talk.look_at_player();
        talk.settle();
        talk.end_event();
        talk.assert_eases(heading_to_rad(REST_HEADING), turn);
        assert_eq!(talk.started(), steps);
        talk.settle();
        assert!(
            signed_angle(heading_to_rad(REST_HEADING) - talk.drawn_heading()).abs() < 1e-3,
            "the NPC ends at its rest heading"
        );
        assert_eq!(talk.started(), steps, "the return steps once");
    }
}

#[test]
fn the_event_end_returns_a_small_turn_without_a_step() {
    let mut talk = Talk::at_turn(31.6);
    talk.look_at_player();
    talk.settle();
    talk.end_event();
    talk.assert_eases(heading_to_rad(REST_HEADING), -31.6 * TAU / 256.0);
    assert_eq!(talk.started(), Vec::<[u8; 4]>::new());
}

#[test]
fn a_heading_cue_ends_the_turn() {
    const HEADING: i32 = 1024;
    let mut talk = Talk::new(BEHIND);
    talk.look_at_player();
    talk.frame();
    talk.push(kuluu_snapshot::ViewerEvent::Cutscene {
        cue: CutsceneCue::ActorFace {
            actor: kuluu_snapshot::CutsceneActor::Entity { server_id: FEMITTE },
            heading: HEADING,
        },
    });
    for _ in 0..3 {
        talk.frame();
        let left = signed_angle(TAU / 4.0 - talk.drawn_heading());
        assert!(left.abs() < 1e-3, "{left} rad from the cue's heading");
    }
}

#[test]
fn a_flagged_npc_turns_to_the_talker_without_a_step() {
    let mut talk = Talk::new(SIDE);
    talk.app
        .world_mut()
        .resource_mut::<kuluu_render_core::snapshot::SceneState>()
        .snapshot
        .entities[0]
        .char_flags
        .no_turn_routine = true;
    talk.look_at_player();
    talk.assert_eases(heading_towards(SIDE), -1.5603);
    assert_eq!(talk.started(), Vec::<[u8; 4]>::new());
}

#[test]
fn an_actor_whose_event_flag_forbids_the_step_turns_without_one() {
    let mut talk = Talk::new(SIDE);
    talk.push(kuluu_snapshot::ViewerEvent::Cutscene {
        cue: CutsceneCue::ActorFlag {
            target: kuluu_snapshot::CutsceneActor::Entity { server_id: FEMITTE },
            flag: kuluu_snapshot::EventActorFlag::Op86,
            set: true,
        },
    });
    talk.look_at_player();
    talk.assert_eases(heading_towards(SIDE), -1.5603);
    assert_eq!(talk.started(), Vec::<[u8; 4]>::new());
}

const TURN_REPORT: CutsceneMotionDone = CutsceneMotionDone {
    actor: kuluu_snapshot::CutsceneActor::Entity { server_id: FEMITTE },
    key: ffxi_event::TURN_HOLD_KEY,
};

/// A yaw of 121.5 degrees (1382 of 4096) from the rest heading, as line 3 of event 758 has.
#[test]
fn a_yaw_eases_and_reports_when_the_drawn_heading_is_within_the_window() {
    const YAW: i32 = 97 * 16 + 1382;
    let turn = 1382.0 * TAU / 4096.0;
    let target = heading_to_rad(REST_HEADING) + turn;
    let mut talk = Talk::new(SIDE);
    talk.yaw(YAW);
    talk.assert_eases(target, turn);
    assert_eq!(talk.started(), [RIGHT]);
    assert_eq!(talk.reports(), []);
    let mut frames = LEFT_AFTER_FRAME.len();
    while talk.reports().is_empty() && frames < SETTLED_FRAMES {
        talk.frame();
        frames += 1;
    }
    assert_eq!(talk.reports(), [TURN_REPORT]);
    assert_eq!(frames, 9, "36 ticks of 1/60 s leave 16/4096 or less");
    talk.settle();
    assert_eq!(talk.reports(), [TURN_REPORT], "one report for each cue");
}

#[test]
fn a_yaw_inside_the_window_reports_at_once() {
    let mut talk = Talk::new(SIDE);
    talk.yaw(97 * 16 + 16);
    talk.frame();
    assert_eq!(talk.reports(), [TURN_REPORT]);
}

#[test]
fn a_yaw_of_an_actor_that_is_not_drawn_reports_at_once() {
    let mut talk = Talk::new(SIDE);
    talk.app
        .world_mut()
        .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
        .by_id
        .remove(&FEMITTE);
    talk.yaw(97 * 16 + 1382);
    talk.frame();
    assert_eq!(talk.reports(), [TURN_REPORT]);
}

#[test]
fn an_actor_that_despawns_in_a_turn_reports() {
    let mut talk = Talk::new(SIDE);
    talk.yaw(97 * 16 + 1382);
    talk.frame();
    assert_eq!(talk.reports(), []);
    talk.app
        .world_mut()
        .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
        .by_id
        .remove(&FEMITTE);
    talk.frame();
    assert_eq!(talk.reports(), [TURN_REPORT]);
}

/// Zone 252 event 189 runs 0x96 and ends with no wait. The reference has no model for the actor
/// when the turn back would step, and it shows the idle only.
#[test]
fn an_end_that_rebuilds_the_model_turns_back_without_a_step() {
    let mut talk = Talk::new(BEHIND);
    talk.look_at_player();
    talk.settle();
    talk.stop_routines();
    talk.leave_model_mode();
    talk.end_event();
    talk.assert_eases(heading_to_rad(REST_HEADING), -3.1305);
    talk.settle();
    assert_eq!(talk.started(), Vec::<[u8; 4]>::new());
}

/// The script asks for the rebuild a moment before its end, and Kuluu has the new model at once.
#[test]
fn an_end_soon_after_a_rebuild_turns_back_without_a_step() {
    let mut talk = Talk::new(BEHIND);
    talk.look_at_player();
    talk.settle();
    talk.stop_routines();
    talk.leave_model_mode();
    for _ in 0..4 {
        talk.frame();
    }
    talk.end_event();
    talk.settle();
    assert_eq!(talk.started(), Vec::<[u8; 4]>::new());
}

#[test]
fn a_rebuild_before_the_end_keeps_the_step_of_the_turn_back() {
    let mut talk = Talk::new(BEHIND);
    talk.look_at_player();
    talk.settle();
    talk.stop_routines();
    talk.leave_model_mode();
    talk.settle();
    talk.end_event();
    talk.settle();
    assert_eq!(talk.started(), [LEFT]);
}

#[test]
fn a_turn_while_the_model_builds_plays_no_step() {
    let mut talk = Talk::new(BEHIND);
    talk.app
        .world_mut()
        .entity_mut(talk.npc)
        .insert(kuluu_render_actors::routine_timeline::ActorBuildPending);
    talk.look_at_player();
    talk.settle();
    talk.app
        .world_mut()
        .entity_mut(talk.npc)
        .remove::<kuluu_render_actors::routine_timeline::ActorBuildPending>();
    talk.settle();
    assert_eq!(talk.started(), Vec::<[u8; 4]>::new(), "the step is lost");
}
