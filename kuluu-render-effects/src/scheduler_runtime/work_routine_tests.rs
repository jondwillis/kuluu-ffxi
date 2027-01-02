use super::*;
use kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test;
use kuluu_render_actors::scene::TrackedEntities;
use kuluu_render_core::snapshot::SceneState;

/// File id of a standard model's DAT, less the model id.
const MODEL_FILE_BASE: u32 = 1300;
/// The model of Ramua, the hammering guild worker.
const RAMUA_MODEL: u32 = 204;
/// The model of Amarefice, the sawing guild worker.
const AMAREFICE_MODEL: u32 = 201;

struct Scene {
    app: App,
    npc: Entity,
    root: Entity,
}

fn work_actor() -> FfxiRenderActor {
    let work = Scheduler {
        name: WORK_ROUTINE,
        stages: Vec::new(),
    };
    let id = ffxi_dat::datid::DatId::from_name(&WORK_ROUTINE);
    render_actor_with_routines_for_test(wire(0).id, [(id, work)].into_iter().collect())
}

fn wire(animationsub: u8) -> kuluu_snapshot::Entity {
    kuluu_snapshot::Entity {
        animationsub,
        ..npc_turn::tests::npc()
    }
}

impl Scene {
    fn new(animationsub: u8) -> Self {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .init_resource::<CutsceneActorState>()
            .add_plugins(WorkRoutinePlugin);
        let world = app.world_mut();
        let npc = world.spawn_empty().id();
        let root = world.spawn((work_actor(), ChildOf(npc))).id();
        let wire = wire(animationsub);
        world
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(wire.id, npc);
        world
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .push(wire);
        app.update();
        Self { app, npc, root }
    }

    fn update(&mut self, change: impl FnOnce(&mut kuluu_snapshot::Entity)) {
        let mut state = self.app.world_mut().resource_mut::<SceneState>();
        change(&mut state.snapshot.entities[0]);
        self.app.update();
    }

    /// Runs one frame after event opcode 0x95 gave `variant` to the actor `id`, or 0x96 took it back.
    fn event_stance(&mut self, id: u32, variant: Option<u8>) {
        use kuluu_snapshot::EventActorFlag::{ModelMode, ModelVariantHigh, ModelVariantLow};
        let mut cutscene = self.app.world_mut().resource_mut::<CutsceneActorState>();
        cutscene.assign_event_flag(id, ModelMode, variant.is_some());
        if let Some(variant) = variant {
            cutscene.assign_event_flag(id, ModelVariantLow, variant & 1 != 0);
            cutscene.assign_event_flag(id, ModelVariantHigh, variant & 2 != 0);
        }
        self.app.update();
    }

    fn works(&self) -> usize {
        self.app
            .world()
            .get::<ActiveSchedulers>(self.npc)
            .map_or(0, |scheds| {
                scheds
                    .routines
                    .iter()
                    .filter(|routine| routine.name == WORK_ROUTINE)
                    .count()
            })
    }
}

#[test]
fn only_an_actor_created_in_the_work_stance_works() {
    for (sub, works) in [(0, 0), (1, 0), (2, 0), (3, 1)] {
        assert_eq!(Scene::new(sub).works(), works, "animationsub {sub}");
    }
}

#[test]
fn a_live_change_stops_the_work_and_does_not_start_it() {
    let mut scene = Scene::new(3);
    scene.update(|wire| wire.animationsub = 0);
    assert_eq!(scene.works(), 0, "another stance stops it");
    scene.update(|wire| wire.animationsub = 3);
    assert_eq!(scene.works(), 0, "a live change does not start it");
}

/// Zone 235 event 434: 0x95 with variant 0 stops the dance of the puppet Valkeng, and 0x96 near the
/// end of the event brings it back.
#[test]
fn an_event_stance_stops_the_work_until_the_event_takes_it_back() {
    let mut scene = Scene::new(3);
    let id = wire(3).id;
    scene.event_stance(id, Some(0));
    assert_eq!(scene.works(), 0);
    scene.update(|_| {});
    assert_eq!(
        scene.works(),
        0,
        "the work does not start again in the event"
    );
    scene.event_stance(id, None);
    assert_eq!(
        scene.works(),
        1,
        "0x96 builds a body in the server's stance"
    );
}

#[test]
fn an_event_stance_starts_the_work_of_an_idle_actor() {
    let mut scene = Scene::new(0);
    let id = wire(0).id;
    scene.event_stance(id, Some(WORK_STANCE));
    assert_eq!(scene.works(), 1);
    scene.event_stance(id, None);
    assert_eq!(scene.works(), 0);
}

#[test]
fn an_event_stance_of_another_actor_leaves_the_worker_alone() {
    let mut scene = Scene::new(3);
    scene.event_stance(wire(3).id + 1, Some(0));
    assert_eq!(scene.works(), 1);
}

#[test]
fn a_new_creation_in_the_work_stance_works_again() {
    let mut scene = Scene::new(0);
    scene.update(|wire| wire.animationsub = 3);
    assert_eq!(scene.works(), 0);
    let world = scene.app.world_mut();
    world.despawn(scene.root);
    world.spawn((work_actor(), ChildOf(scene.npc)));
    scene.app.update();
    assert_eq!(scene.works(), 1, "a rebuilt model");

    let mut scene = Scene::new(0);
    scene.update(|wire| wire.status = INVISIBLE_STATUS);
    scene.update(|wire| {
        wire.status = 0;
        wire.animationsub = 3;
    });
    assert_eq!(scene.works(), 1, "a hidden actor that returns");
}

#[test]
fn the_work_starts_again_after_it_ends_and_never_twice_at_once() {
    let mut scene = Scene::new(3);
    scene.update(|_| {});
    assert_eq!(scene.works(), 1, "a running routine is not started again");
    scene
        .app
        .world_mut()
        .entity_mut(scene.npc)
        .remove::<ActiveSchedulers>();
    scene.update(|_| {});
    assert_eq!(scene.works(), 1);
}

/// Ramua's routine plays three to five strokes one after another, then the pause clip once.
#[test]
fn model_204_strokes_one_after_another_and_then_pauses() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let loc = root
        .resolve(MODEL_FILE_BASE + RAMUA_MODEL)
        .expect("model 204 resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("file reads");
    let schedulers = ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes).collect_schedulers();
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let mut counts = std::collections::HashSet::new();
    for _ in 0..40 {
        let mut work = ActiveScheduler::model_task_graph(&lookup, &WORK_ROUTINE).expect("routine");
        let mut motions = Vec::new();
        let mut tick = 0;
        while !work.finished() {
            for (_, stage) in work.tick_tasks(1.0 / ROUTINE_FPS) {
                if stage.stage.kind == StageKind::Motion {
                    motions.push((tick, stage.stage.id, stage.stage.duration_u32()));
                }
            }
            tick += 1;
            assert!(tick < 3000, "the routine ends");
        }
        let (pause, strokes) = motions.split_last().expect("motions");
        assert_eq!(pause.1, *b"g01?");
        assert!(strokes.iter().all(|stroke| stroke.1 == *b"g00?"));
        assert!(
            (3..=5).contains(&strokes.len()),
            "{} strokes",
            strokes.len()
        );
        for pair in motions.windows(2) {
            assert!(
                pair[1].0 - pair[0].0 >= pair[0].2,
                "clips overlap: {pair:?}"
            );
        }
        counts.insert(strokes.len());
    }
    assert!(counts.len() > 1, "each start picks its stroke count again");
}

/// Amarefice's stroke starts `noko` without blocking, and `noko` runs past the end of the work
/// routine. The next round starts at once all the same.
#[test]
fn model_201_works_again_while_its_last_stroke_still_runs_a_child() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let loc = root
        .resolve(MODEL_FILE_BASE + AMAREFICE_MODEL)
        .expect("model 201 resolves");
    let bytes = std::fs::read(loc.path_under(&root)).expect("file reads");
    let schedulers = ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes).collect_schedulers();
    let lookup = RoutineLookup::new().with_dat(&schedulers);
    let mut work = ActiveScheduler::model_task_graph(&lookup, &WORK_ROUTINE).expect("routine");
    let mut tick = 0;
    while !work.root_ended() {
        work.tick_tasks(1.0 / ROUTINE_FPS);
        tick += 1;
        assert!(tick < 3000, "the routine ends");
    }
    assert!(!work.finished(), "`noko` still runs");

    let mut scene = Scene::new(3);
    let mut scheds = ActiveSchedulers::default();
    scheds.push(work);
    scene.app.world_mut().entity_mut(scene.npc).insert(scheds);
    scene.update(|_| {});
    assert_eq!(scene.works(), 2, "the next round runs beside `noko`");
}
