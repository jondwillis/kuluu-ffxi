//! Event routines against the event end and the holds they leave
//! (docs/waypoint-activation-scheduler-observations-20261129.json rules 3 and 4).

use super::*;
use ffxi_dat::scheduler::{SchedulerStage, StageKind};

const DEVICE_ID: u32 = 17_825_973;
const DEVICE: kuluu_snapshot::CutsceneActor = kuluu_snapshot::CutsceneActor::Entity {
    server_id: DEVICE_ID,
};
const HOLD: [u8; 4] = *b"aa1?";
const RELEASE_MOTION: [u8; 4] = *b"aa2?";
const RELEASE_MOTION_FRAME: u32 = 40;
const ORB_HAND_OFF_FRAME: u32 = 160;
const EVENT_END_FRAME: u32 = 8;

pub(super) fn stage(frame: u32, kind: StageKind, raw_type: u8, id: [u8; 4]) -> TimedStage {
    TimedStage {
        frame,
        stage: SchedulerStage {
            kind,
            raw_type,
            stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
            delay_frames: 0,
            duration_frames: 0,
            id,
            max_loops: 0,
            transition_in: 0,
            transition_out: 0,
            model_transform: None,
            follow_points: None,
            screen_color: None,
            afterimage: None,
            actor_fade: None,
            idle_transition_time: None,
            flinch_duration: None,
            flinch_blend: None,
            knockback: None,
            defend_pose: None,
            model_visibility: None,
            look: None,
            death_motion_file_scope: None,
            actor_rotation: None,
            turn_toward_step_degrees: None,
            overlay: None,
            animation_mode: None,
            hand: None,
            spell_effect: None,
            light_multiplier: None,
            sound_range: None,
            clock_window: None,
            hand_off_to: None,
            routine_call: 0,
            control_flow: None,
            random_group: None,
            local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
            motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            random_gate_bit: None,
        },
    }
}

fn marker(frame: u32) -> TimedStage {
    stage(
        frame,
        StageKind::StartRoutineMarker,
        0x01,
        ffxi_dat::scheduler::NO_STAGE_ID,
    )
}

fn routine(name: [u8; 4], stages: Vec<TimedStage>, event: bool) -> ActiveScheduler {
    let mut active = ActiveScheduler::from_scheduler(&Scheduler { name, stages });
    active.cutscene_motion_actor = event.then_some(DEVICE);
    active
}

// The Waypoint's `stp0` shape: start marker, the release motion at 40 and the orb hand-off at
// 160.
fn stp0() -> ActiveScheduler {
    let mut hand_off = stage(
        ORB_HAND_OFF_FRAME,
        StageKind::GeneratorHandOff,
        ffxi_dat::scheduler::GENERATOR_HAND_OFF_OPCODE,
        *b"mj21",
    );
    hand_off.stage.hand_off_to = Some(*b"mj22");
    routine(
        *b"stp0",
        vec![
            marker(0),
            stage(
                RELEASE_MOTION_FRAME,
                StageKind::Motion,
                0x05,
                RELEASE_MOTION,
            ),
            hand_off,
        ],
        true,
    )
}

fn unlimited_hold() -> kuluu_render_actors::ffxi_actor_render::CompletionMotion<'static> {
    kuluu_render_actors::ffxi_actor_render::CompletionMotion {
        local_clips: &[],
        duration_frames: 188.0,
        max_loops: 0,
        transition_in: kuluu_render_actors::ffxi_actor_render::HalfFrames::ZERO,
        transition_out: kuluu_render_actors::ffxi_actor_render::HalfFrames::ZERO,

        clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
    }
}

fn event_end_app() -> App {
    let mut app = App::new();
    app.init_resource::<kuluu_render_core::snapshot::EventLog>()
        .init_resource::<kuluu_render_core::snapshot::SceneState>()
        .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
        .init_resource::<CutsceneActorState>()
        .init_resource::<kuluu_render_core::entity_table::EntityTable>()
        .add_systems(Update, release_cutscene_actors);
    app
}

// The device and its render child, holding the activation pose without a loop limit.
fn spawn_device(app: &mut App, routines: Vec<ActiveScheduler>) -> (Entity, Entity) {
    let mut render =
        kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_skeleton_clips(
            DEVICE_ID,
            Vec::new(),
        );
    render.begin_event_motion(ffxi_dat::datid::DatId::from_name(&HOLD), unlimited_hold());
    let device = app
        .world_mut()
        .spawn((
            WorldEntity {
                id: DEVICE_ID,
                act_index: 181,
                kind: kuluu_snapshot::EntityKind::Npc,
            },
            Transform::default(),
            ActiveSchedulers::many(routines),
            ActionAssets::default(),
            ActionTarget(None),
        ))
        .id();
    let child = app.world_mut().spawn((render, ChildOf(device))).id();
    (device, child)
}

fn routine_names(app: &App, device: Entity) -> Vec<[u8; 4]> {
    app.world()
        .get::<ActiveSchedulers>(device)
        .map(|s| s.routine_names().collect())
        .unwrap_or_default()
}

fn holds(app: &App, child: Entity) -> bool {
    app.world()
        .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
        .unwrap()
        .has_action()
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_event_end_keeps_a_running_event_routine_and_drops_the_pose_it_did_not_start() {
    let mut app = event_end_app();
    let finished = routine(*b"s000", Vec::new(), true);
    let (device, child) = spawn_device(&mut app, vec![finished, stp0()]);
    app.world_mut()
        .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
        .by_id
        .insert(DEVICE_ID, device);
    app.world_mut()
        .resource_mut::<kuluu_render_core::snapshot::EventLog>()
        .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
    app.update();
    assert_eq!(
        routine_names(&app, device),
        [*b"stp0"],
        "only the finished event routine goes"
    );
    assert!(
        !holds_unlimited(&app, child),
        "stp0 has played no motion yet, so the pose of s000 blends back to idle"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_event_end_keeps_the_pose_a_running_event_routine_plays() {
    let mut app = event_end_app();
    let mut playing = routine(
        *b"s000",
        vec![stage(0, StageKind::Motion, 0x05, HOLD), marker(280)],
        true,
    );
    playing.cursor = 1;
    let (device, child) = spawn_device(&mut app, vec![playing]);
    app.world_mut()
        .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
        .by_id
        .insert(DEVICE_ID, device);
    app.world_mut()
        .resource_mut::<kuluu_render_core::snapshot::EventLog>()
        .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
    app.update();
    assert!(holds_unlimited(&app, child));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_event_end_drops_the_pose_no_running_event_routine_owns() {
    let mut app = event_end_app();
    let finished = routine(*b"cast", Vec::new(), true);
    let other = routine(*b"idle", vec![marker(500)], false);
    let (device, child) = spawn_device(&mut app, vec![finished, other]);
    app.world_mut()
        .resource_mut::<kuluu_render_core::snapshot::EventLog>()
        .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
    app.update();
    assert_eq!(routine_names(&app, device), [*b"idle"]);
    assert!(!holds(&app, child), "the finished cast's pose goes");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_zone_change_removes_running_event_routines_too() {
    let mut app = event_end_app();
    let (device, child) = spawn_device(&mut app, vec![stp0()]);
    app.world_mut()
        .resource_mut::<kuluu_render_core::snapshot::EventLog>()
        .push(kuluu_snapshot::ViewerEvent::ZoneChanged {
            from: Some(256),
            to: 256,
        });
    app.update();
    assert!(!app.world().entity(device).contains::<ActiveSchedulers>());
    assert!(!holds(&app, child));
}

#[derive(Resource, Default)]
struct Fired(Vec<(u32, StageKind)>);

// `stp0` starts when the menu result is chosen and the event ends 8 frames later: its release
// motion still fires at 40 and its orb hand-off at 160.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn stp0_runs_on_after_the_event_end() {
    let mut app = event_end_app();
    app.add_message::<SchedulerStageEvent>()
        .add_message::<CutsceneMotionDone>()
        .init_resource::<Time>()
        .init_resource::<Fired>()
        .add_systems(
            Update,
            (
                tick_active_schedulers,
                |mut events: MessageReader<SchedulerStageEvent>, mut fired: ResMut<Fired>| {
                    fired.0.extend(
                        events
                            .read()
                            .map(|ev| (ev.stage.frame, ev.stage.stage.kind)),
                    );
                },
            )
                .chain()
                .before(release_cutscene_actors),
        );
    let (device, _) = spawn_device(&mut app, vec![stp0()]);
    let step = std::time::Duration::from_secs_f32(1.0 / ROUTINE_FPS);
    for frame in 0..=ORB_HAND_OFF_FRAME + 1 {
        if frame == EVENT_END_FRAME {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::CutsceneEnded);
        }
        app.world_mut().resource_mut::<Time>().advance_by(step);
        app.update();
    }
    let fired = &app.world().resource::<Fired>().0;
    assert!(fired.contains(&(RELEASE_MOTION_FRAME, StageKind::Motion)));
    assert!(fired.contains(&(ORB_HAND_OFF_FRAME, StageKind::GeneratorHandOff)));
    assert!(app.world().entity(device).contains::<ActiveSchedulers>());
}

#[derive(Resource, Default)]
struct Reported(Vec<[u8; 4]>);

// Zone 238 event 884: the script waits for the cast pose `cabk`, 33 frames long. Its call `ner1`
// keeps the light around the caster for 1800 frames more.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_event_wait_ends_before_the_light_that_the_routine_started() {
    const POSE_FRAMES: u32 = 33;
    const LIGHT_FRAMES: u32 = 1800;
    let pose = Scheduler {
        name: *b"cabk",
        stages: vec![
            marker(0),
            stage(POSE_FRAMES, StageKind::SubRoutine, 0x03, *b"ner1"),
        ],
    };
    let light = Scheduler {
        name: *b"ner1",
        stages: vec![
            stage(0, StageKind::Particle, 0x02, *b"gn10"),
            stage(LIGHT_FRAMES, StageKind::Particle, 0x02, *b"gn13"),
        ],
    };
    let routines = [pose, light];
    let mut active =
        ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(&routines), b"cabk").unwrap();
    active.cutscene_motion_actor = Some(DEVICE);

    let mut app = event_end_app();
    app.add_message::<SchedulerStageEvent>()
        .add_message::<CutsceneMotionDone>()
        .init_resource::<Time>()
        .init_resource::<Reported>()
        .add_systems(
            Update,
            (
                tick_active_schedulers,
                |mut done: MessageReader<CutsceneMotionDone>, mut reported: ResMut<Reported>| {
                    reported.0.extend(done.read().map(|d| d.key));
                },
            )
                .chain(),
        );
    let (device, _) = spawn_device(&mut app, vec![active]);
    let step = std::time::Duration::from_secs_f32(1.0 / ROUTINE_FPS);
    let run = |app: &mut App, frames: u32| {
        for _ in 0..frames {
            app.world_mut().resource_mut::<Time>().advance_by(step);
            app.update();
        }
        app.world().resource::<Reported>().0.clone()
    };
    assert!(run(&mut app, POSE_FRAMES - 2).is_empty());
    assert_eq!(run(&mut app, 6), [*b"cabk"]);
    assert!(
        app.world().entity(device).contains::<ActiveSchedulers>(),
        "the light runs on"
    );
    assert_eq!(run(&mut app, 60).len(), 1, "one report");
}

fn motion_app(routines: Vec<ActiveScheduler>) -> (App, Entity, Entity, Vec<u64>) {
    let mut app = App::new();
    app.add_message::<SchedulerStageEvent>()
        .add_systems(Update, dispatch_motion_stages);
    let (device, child) = spawn_device(&mut app, routines);
    let instances = app
        .world()
        .get::<ActiveSchedulers>(device)
        .unwrap()
        .routines
        .iter()
        .map(|r| r.instance)
        .collect();
    (app, device, child, instances)
}

fn fire(app: &mut App, device: Entity, instance: u64, slot: usize, stage: TimedStage) {
    app.world_mut().write_message(SchedulerStageEvent {
        identity: RoutineStageIdentity {
            routine_instance: instance,
            stage_slot: slot,
        },
        actor: device,
        target: None,
        stage,
        scheduler: *b"stp0",
    });
    app.update();
}

fn holds_unlimited(app: &App, child: Entity) -> bool {
    app.world()
        .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
        .unwrap()
        .holds_unlimited_motion()
}

// Zone 261 event 36, the player at 117.6 s: `star` holds ri0? without a loop limit. `stop` starts
// 2.3 s later and plays rx2? at its frame 271. The reference repeats ri0? 14 times until rx2?.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_routine_start_keeps_the_held_clip_until_the_routine_plays_its_motion() {
    const STOP_MOTION_FRAME: u32 = 271;
    let mut rise = stage(STOP_MOTION_FRAME, StageKind::Motion, 0x05, *b"rx2?");
    rise.stage.max_loops = 1;
    for event in [true, false] {
        let stop = routine(*b"stop", vec![marker(0), rise], event);
        let (mut app, device, child, instances) = motion_app(vec![stop]);
        fire(&mut app, device, instances[0], 0, marker(0));
        assert!(holds_unlimited(&app, child), "event routine: {event}");
        fire(&mut app, device, instances[0], 1, rise);
        assert!(!holds_unlimited(&app, child), "event routine: {event}");
    }
}

// cs 955: `tlk0` leaves the player holding tl10, and `tlk1` plays tl10 again before tl20. The
// reference starts tl10 once, so the start of `tlk1` keeps the hold and its clip playing.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_event_routine_whose_first_motion_is_the_held_clip_keeps_it_playing() {
    let tlk1 = routine(
        *b"tlk1",
        vec![
            marker(0),
            stage(5, StageKind::Motion, 0x05, HOLD),
            stage(10, StageKind::Motion, 0x05, RELEASE_MOTION),
        ],
        true,
    );
    let (mut app, device, child, instances) = motion_app(vec![tlk1]);
    fire(&mut app, device, instances[0], 0, marker(0));
    assert!(holds_unlimited(&app, child), "the held clip keeps playing");
    let actor = app
        .world()
        .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
        .unwrap();
    assert_eq!(
        actor.active_action_clip(),
        Some(&ffxi_dat::datid::DatId::from_name(&HOLD))
    );
}

// Only an event routine's Motion stage with a loop count of 0 holds without limit; other routines
// keep their one-clip release.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_motion_with_no_loop_count_holds_without_limit() {
    let event = routine(*b"mot0", Vec::new(), true);
    let other = routine(*b"skil", Vec::new(), false);
    let (mut app, device, child, instances) = motion_app(vec![event, other]);
    let hold = stage(0, StageKind::Motion, 0x05, HOLD);
    fire(&mut app, device, instances[1], 1, hold);
    assert!(
        holds_unlimited(&app, child),
        "a non-event routine holds a loop count of 0 too"
    );
    fire(&mut app, device, instances[0], 1, hold);
    assert!(holds_unlimited(&app, child));
    let mut once = hold;
    once.stage.max_loops = 1;
    fire(&mut app, device, instances[0], 2, once);
    assert!(
        !holds_unlimited(&app, child),
        "a counted motion replaces the hold"
    );
}

/// Zone 261 event 36, actor 17846781 at 371.8 s: `tlk1` starts before the held `aa7?` stage of
/// `tlk0`, and the reference never plays that stage
/// (docs/event36-gesture-handover-static-implement-084c-w189-20261224.json).
#[test]
fn a_later_event_routine_ends_the_motion_stages_an_earlier_one_has_left() {
    let held = stage(132, StageKind::Motion, 0x05, *b"aa7?");
    let talk = routine(
        *b"tlk0",
        vec![marker(0), stage(0, StageKind::Motion, 0x05, *b"aa6?"), held],
        true,
    );
    let last = stage(0, StageKind::Motion, 0x05, *b"aa8?");
    let end = routine(*b"tlk1", vec![marker(0), last], true);
    let (mut app, device, child, instances) = motion_app(vec![talk, end]);
    fire(&mut app, device, instances[1], 0, marker(0));
    app.update();
    fire(&mut app, device, instances[1], 1, last);
    app.update();
    fire(&mut app, device, instances[0], 2, held);
    app.update();
    let actor = app
        .world()
        .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
        .unwrap();
    assert_eq!(
        actor.active_action_clip(),
        Some(&ffxi_dat::datid::DatId::from_name(b"aa8?"))
    );
}

/// Zone 261 event 36, actor 17846784: `kak0` plays aec0 once and carries stage 0xBA with 1, and the
/// reference keeps the last frame. `tlk1` has no such stage and returns to idle
/// (docs/event36-input-schedule-and-end-hold-implement-084c-w205-20261224.json).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn only_a_routine_with_the_end_hold_stage_keeps_its_last_frame() {
    const HOLD_STAGE: u8 = ffxi_dat::scheduler::MOTION_END_HOLD_OPCODE;
    let none = ffxi_dat::scheduler::NO_STAGE_ID;
    let mut once = stage(0, StageKind::Motion, 0x05, *b"aec?");
    once.stage.max_loops = 1;
    let end = |kind| stage(240, kind, HOLD_STAGE, none);
    for (tail, held) in [
        (Some(end(StageKind::MotionEndHold)), true),
        (Some(end(StageKind::MotionEndRelease)), false),
        (None, false),
    ] {
        let mut stages = vec![marker(0), once];
        stages.extend(tail);
        let (mut app, device, child, instances) = motion_app(vec![routine(*b"kak0", stages, true)]);
        fire(&mut app, device, instances[0], 1, once);
        let actor = app
            .world()
            .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
            .unwrap();
        assert_eq!(actor.holds_event_motion_end(), held, "{tail:?}");
    }
}

/// Zone 261 event 36, the player at 404 s: `slo1` carries stage 0xBA with 1. The wave emote that
/// follows has no such stage, and the reference keeps its last frame too
/// (docs/event36-player-clips-cause-implement-084c-w247-20261225.json).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn an_end_hold_stage_outlives_its_routine() {
    let end = |kind| {
        stage(
            108,
            kind,
            ffxi_dat::scheduler::MOTION_END_HOLD_OPCODE,
            ffxi_dat::scheduler::NO_STAGE_ID,
        )
    };
    let (hold, release) = (
        end(StageKind::MotionEndHold),
        end(StageKind::MotionEndRelease),
    );
    let mut wave = stage(0, StageKind::Motion, 0x05, *b"wav?");
    wave.stage.max_loops = 1;
    for (played, held) in [
        (vec![], false),
        (vec![hold], true),
        (vec![hold, release], false),
    ] {
        let emote = routine(*b"em02", vec![marker(0), wave], true);
        let (mut app, device, child, instances) = motion_app(vec![
            routine(*b"slo1", vec![marker(0), hold, release], true),
            apply_dispatch_flags(emote, true, false),
        ]);
        for (index, tail) in played.iter().enumerate() {
            fire(&mut app, device, instances[0], index + 1, *tail);
        }
        fire(&mut app, device, instances[1], 1, wave);
        let actor = app
            .world()
            .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
            .unwrap();
        assert_eq!(actor.holds_event_motion_end(), held, "{played:?}");
    }
}

/// Motion DAT 3430: `cmon` takes the camera for its actor and `cmof` gives it up. A routine that no
/// event started leaves the camera alone.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_actor_camera_stage_switches_the_camera_actor_of_an_event() {
    let none = ffxi_dat::scheduler::NO_STAGE_ID;
    let switch = |kind| stage(0, kind, ffxi_dat::scheduler::ACTOR_CAMERA_OPCODE, none);
    let on = switch(StageKind::ActorCamera);
    let off = switch(StageKind::ActorCameraRelease);
    for event in [true, false] {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .init_resource::<CutsceneCameraTasks>()
            .add_systems(
                Update,
                (
                    dispatch_actor_camera_stages,
                    crate::cutscene_camera::mark_actor_camera_driver,
                )
                    .chain(),
            );
        let (device, child) = spawn_device(
            &mut app,
            vec![
                routine(*b"cmon", vec![marker(0), on], event),
                routine(*b"cmof", vec![marker(0), off], event),
            ],
        );
        let instances: Vec<u64> = app
            .world()
            .get::<ActiveSchedulers>(device)
            .unwrap()
            .routines
            .iter()
            .map(|r| r.instance)
            .collect();
        for (instance, stage, driver) in [
            (instances[0], on, event.then_some(device)),
            (instances[1], off, None),
        ] {
            fire(&mut app, device, instance, 1, stage);
            assert_eq!(
                app.world().resource::<CutsceneCameraTasks>().actor_camera(),
                driver
            );
            let actor = app
                .world()
                .get::<kuluu_render_actors::ffxi_actor_render::FfxiRenderActor>(child)
                .unwrap();
            assert_eq!(actor.drives_event_camera(), driver.is_some());
        }
    }
}

/// Zone 261 event 36 at 399 s: `cmof` gives up the camera of 17846796, and the next cue stops every
/// routine of that actor. The first use of motion DAT 3430 loads it, so `cmof` starts in the update
/// that applies the stop. The camera goes free all the same.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_stop_cue_keeps_the_camera_release_of_a_routine_that_just_started() {
    let none = ffxi_dat::scheduler::NO_STAGE_ID;
    let release = stage(
        0,
        StageKind::ActorCameraRelease,
        ffxi_dat::scheduler::ACTOR_CAMERA_OPCODE,
        none,
    );
    for event in [true, false] {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<CutsceneCameraTasks>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<CutsceneActorState>()
            .add_systems(
                Update,
                (
                    apply_cutscene_actor_cues,
                    tick_active_schedulers,
                    dispatch_actor_camera_stages,
                )
                    .chain(),
            );
        let (device, _) = spawn_device(
            &mut app,
            vec![routine(*b"cmof", vec![marker(0), release], event)],
        );
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(DEVICE_ID, device);
        app.world_mut()
            .resource_mut::<CutsceneCameraTasks>()
            .take_actor_camera(device);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorStopAction {
                    actor: DEVICE,
                    key: None,
                },
            });
        app.update();
        assert!(routine_names(&app, device).is_empty(), "the stop ran");
        assert_eq!(
            app.world().resource::<CutsceneCameraTasks>().actor_camera(),
            (!event).then_some(device),
            "only an event routine moves the camera"
        );
    }
}
