//! Target clips of a server-triggered cast: the flinch and knockback stages of s2c 0x03A files
//! 3000 and 3800 on a Tarutaru (skips without an install).
//! docs/flare-lantern-target-clip-specs-implement-8d80-w6-20261223.json

use super::*;
use ffxi_actor::motion_queue::MotionRole;
use kuluu_render_actors::ffxi_actor_render::{FfxiRenderActor, FfxiRenderRoot, SelfKnockback};

const TARUTARU_RACE: u8 = 5;
const FILE_200: u32 = 3000;
const FILE_1000: u32 = 3800;
const CASTER_ID: u32 = 1;
const TARGET_ID: u32 = 2;
/// The prepared queue role of a hit reaction.
const REACTION_ROLE: usize = 5;

fn main_routine(root: &ffxi_dat::DatRoot, file: u32) -> ActiveScheduler {
    let loc = root.resolve(file).expect("the cast file resolves");
    let bytes = std::fs::read(loc.path_under(root)).expect("the cast file reads");
    let (schedulers, _, _) = parse_action_bytes(&bytes);
    ActiveScheduler::from_main(&schedulers, b"main").expect("the cast file has `main`")
}

fn stage_of(routine: &ActiveScheduler, kind: StageKind) -> TimedStage {
    *routine
        .stages
        .iter()
        .find(|t| t.stage.kind == kind)
        .unwrap_or_else(|| panic!("no {kind:?} stage in {:?}", routine.stages))
}

fn tarutaru(root: &ffxi_dat::DatRoot, npc_default_motion: bool) -> FfxiRenderActor {
    let loaded = kuluu_render_actors::ffxi_actor_render::load_pc_with_motion_family(
        root,
        TARUTARU_RACE,
        false,
        &[],
        None,
        None,
        None,
        None,
        None,
        npc_default_motion,
    )
    .expect("the Tarutaru loads");
    let mut actor = kuluu_render_actors::ffxi_actor_render::make_render_actor(
        &loaded,
        0,
        Vec::new(),
        TARGET_ID,
        0.0,
        1.0,
    );
    kuluu_render_actors::ffxi_actor_render::settle_baseline_idle_for_test(
        &mut actor,
        npc_default_motion,
    );
    assert!(actor.is_pose_idle(), "the settled actor is pose-idle");
    actor
}

fn reaction_clips(app: &App, child: Entity) -> Vec<String> {
    app.world()
        .get::<FfxiRenderActor>(child)
        .expect("the render actor")
        .prepared_motions()
        .expect("prepared")
        .nodes(MotionRole::try_from(REACTION_ROLE).expect("reaction role"))
        .map(|node| node.clip.as_str().to_owned())
        .collect()
}

/// A scene with a caster and a target that is the local player, so its heading is known. The
/// caster stands `ahead_yalms` along the target's forward axis. Returns the caster, the target
/// and the target's render child.
fn scene(app: &mut App, actor: FfxiRenderActor, ahead_yalms: f32) -> (Entity, Entity, Entity) {
    let mut state = kuluu_render_core::snapshot::SceneState::default();
    state.snapshot.self_char_id = Some(TARGET_ID);
    let mut pos = state.snapshot.self_pos.pos;
    pos.x += ahead_yalms;
    state.snapshot.entities.push(kuluu_snapshot::Entity {
        id: CASTER_ID,
        pos,
        heading: 0,
        act_index: 1,
        kind: kuluu_snapshot::EntityKind::Npc,
        name: None,
        hp_pct: None,
        bt_target_id: 0,
        name_vis: None,
        face_target: 0,
        position_update: None,
        claim_id: 0,
        speed: 0,
        speed_base: 0,
        look: None,
        animation: 0,
        animationsub: 0,
        mount: None,
        status: 0,
        char_flags: Default::default(),
        monstrosity: false,
        monster_name: None,
        costume: None,
    });
    app.insert_resource(state);
    let world = |id| kuluu_render_core::components::WorldEntity {
        id,
        act_index: 0,
        kind: kuluu_snapshot::EntityKind::Npc,
    };
    let caster = app
        .world_mut()
        .spawn((world(CASTER_ID), Transform::from_xyz(ahead_yalms, 0.0, 0.0)))
        .id();
    let child = app.world_mut().spawn(actor).id();
    let target = app
        .world_mut()
        .spawn((
            world(TARGET_ID),
            Transform::default(),
            FfxiRenderRoot(child),
        ))
        .id();
    app.world_mut().entity_mut(child).insert(ChildOf(target));
    app.world_mut()
        .entity_mut(caster)
        .insert(ActionTarget(Some(target)));
    let mut tracked = kuluu_render_actors::scene::TrackedEntities::default();
    tracked.by_id.insert(CASTER_ID, caster);
    tracked.by_id.insert(TARGET_ID, target);
    app.insert_resource(tracked);
    (caster, target, child)
}

fn fire(app: &mut App, caster: Entity, target: Entity, instance: u64, stage: TimedStage) {
    app.world_mut().write_message(SchedulerStageEvent {
        identity: RoutineStageIdentity {
            routine_instance: instance,
            stage_slot: 0,
        },
        actor: caster,
        target: Some(target),
        stage,
        scheduler: *b"main",
    });
    app.update();
}

#[test]
fn a_flinch_stage_asks_only_for_the_battle_flinch() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let stage = stage_of(&main_routine(&root, FILE_200), StageKind::FlinchOnTarget);

    for (npc_default_motion, ahead_yalms, want) in [
        (true, 2.0, &[][..]),
        (false, 2.0, &["dfi6"][..]),
        (false, -2.0, &["dbi6"][..]),
    ] {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_systems(Update, dispatch_flinch_stages);
        let actor = tarutaru(&root, npc_default_motion);
        let (caster, target, child) = scene(&mut app, actor, ahead_yalms);
        fire(&mut app, caster, target, 0, stage);

        assert_eq!(reaction_clips(&app, child), want);
        assert!(app
            .world()
            .get::<FfxiRenderActor>(child)
            .expect("the render actor")
            .active_action_clip()
            .is_none());
    }
}

#[test]
fn a_flinch_stage_reaches_an_actor_whose_pose_is_not_idle() {
    use ffxi_proto::decode::animation;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let stage = stage_of(&main_routine(&root, FILE_200), StageKind::FlinchOnTarget);

    for (status, want) in [
        (animation::ATTACK, &["dfi6"][..]),
        (animation::DEATH, &[][..]),
        (animation::CHOCOBO, &[][..]),
        (animation::MOUNT, &[][..]),
    ] {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_systems(Update, dispatch_flinch_stages);
        let mut actor = tarutaru(&root, false);
        kuluu_render_actors::ffxi_actor_render::hold_action_pose_for_test(
            &mut actor,
            ffxi_dat::datid::DatId::from_str("wlk?"),
        );
        assert!(!actor.is_pose_idle(), "the action owns the pose");
        let (caster, target, child) = scene(&mut app, actor, 2.0);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .self_server_status = status;
        fire(&mut app, caster, target, 0, stage);

        assert_eq!(reaction_clips(&app, child), want, "status {status}");
    }
}

#[test]
fn a_requested_knockback_from_behind_plays_the_rear_clip_on_the_self_player() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let stage = stage_of(&main_routine(&root, FILE_1000), StageKind::Knockback);
    for (ahead_yalms, want) in [(2.0, "bf0?"), (-2.0, "bb0?")] {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .init_resource::<PendingKnockbacks>()
            .init_resource::<SelfKnockback>()
            .add_systems(Update, dispatch_knockback_stages);
        let actor = tarutaru(&root, true);
        let (caster, target, child) = scene(&mut app, actor, ahead_yalms);
        app.world_mut().resource_mut::<PendingKnockbacks>().observe(
            &kuluu_snapshot::ViewerEvent::Knockbacks {
                actor_id: CASTER_ID,
                hits: vec![(TARGET_ID, 1)],
            },
        );
        let running = ActiveSchedulers::one(main_routine(&root, FILE_1000));
        let instance = running.routines[0].instance;
        app.world_mut().entity_mut(caster).insert(running);
        fire(&mut app, caster, target, instance, stage);

        let actor = app
            .world()
            .get::<FfxiRenderActor>(child)
            .expect("the render actor");
        assert_eq!(
            actor.active_action_clip().map(|id| id.as_str().to_owned()),
            Some(want.to_owned())
        );
    }
}

#[test]
fn a_knockback_stage_without_a_request_knocks_the_target_back_at_level_one() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let stage = stage_of(&main_routine(&root, FILE_1000), StageKind::Knockback);

    for (without_request, ahead_yalms, want) in [
        (true, 2.0, Some("bf0?")),
        (true, -2.0, Some("bb0?")),
        (false, 2.0, None),
    ] {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .init_resource::<PendingKnockbacks>()
            .init_resource::<SelfKnockback>()
            .add_systems(Update, dispatch_knockback_stages);
        let actor = tarutaru(&root, true);
        let (caster, target, child) = scene(&mut app, actor, ahead_yalms);
        let mut routine = main_routine(&root, FILE_1000);
        if without_request {
            routine = routine.marked_without_action_request();
        }
        let running = ActiveSchedulers::one(routine);
        let instance = running.routines[0].instance;
        app.world_mut().entity_mut(caster).insert(running);
        fire(&mut app, caster, target, instance, stage);

        let actor = app
            .world()
            .get::<FfxiRenderActor>(child)
            .expect("the render actor");
        assert_eq!(
            actor.active_action_clip().map(|id| id.as_str().to_owned()),
            want.map(str::to_owned)
        );
        assert_eq!(actor.knockback_active(), want.is_some());
    }
}

/// Skill 485 (Blood Saber) flinches its target from `sub1`, a routine `main` calls.
#[test]
fn a_finish_flinches_at_the_level_of_its_hit_distortion() {
    const BLOOD_SABER_FILE: u32 = 4129;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let parsed = load_action_dat(Some(Arc::new(root)), BLOOD_SABER_FILE);
    for (hit_distortion, level) in [(Some(0), 0), (Some(3), 3), (None, 1)] {
        let mut world = World::new();
        let caster = world.spawn_empty().id();
        let target = world.spawn_empty().id();
        apply_action_dispatch(
            &parsed,
            None,
            None,
            caster,
            Some(target),
            CompletionExecutor::Flatten,
            ActionResultFields {
                hit_distortion,
                ..Default::default()
            },
            ActionTargets::default(),
            false,
            false,
            FinishStart::Main,
            &mut world.commands(),
        );
        world.flush();
        let running = world
            .get::<ActiveSchedulers>(caster)
            .expect("the finish routine runs");
        let routine = &running.routines[0];
        stage_of(routine, StageKind::FlinchOnTarget);
        assert_eq!(
            running.routine_flinch_level(routine.instance),
            level,
            "hit distortion {hit_distortion:?}"
        );
    }
}

/// The cast files hold no routine with control flow, so marking their `main` as without a
/// request changes no branch.
#[test]
fn the_cast_files_read_no_condition_field() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    for file in [FILE_200, FILE_1000] {
        let loc = root.resolve(file).expect("the cast file resolves");
        let bytes = std::fs::read(loc.path_under(&root)).expect("the cast file reads");
        let (schedulers, _, _) = parse_action_bytes(&bytes);
        for scheduler in schedulers {
            assert!(!scheduler.has_control_flow(), "file {file}");
        }
    }
}

#[test]
fn a_despawned_victim_releases_the_knockback_lock() {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<kuluu_render_core::snapshot::SceneState>()
        .insert_resource(SelfKnockback {
            active: true,
            ..Default::default()
        })
        .add_systems(Update, tick_knockbacks);
    app.update();
    assert!(!app.world().resource::<SelfKnockback>().active);
}
