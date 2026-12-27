//! Area actions from their `ActionTargets` event to the stages of the shipped effect files (the
//! file tests skip without an install).

use super::*;
use kuluu_snapshot::{ActionTargetResult, ViewerEvent};

const CASTER_ID: u32 = 1;
const FIRST_TARGET_ID: u32 = 10;
const CURAGA_FILE: u32 = 2807;
const PROTECTRA_FILE: u32 = 2927;
const CURAGA_ANIMATION: u16 = 7;

struct Scene {
    app: App,
    caster: Entity,
    targets: Vec<Entity>,
}

impl Scene {
    fn new(targets: usize) -> Self {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .init_resource::<Time>()
            .init_resource::<ActionDatCache>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .add_systems(Update, dispatch_action_started);
        let caster = app.world_mut().spawn_empty().id();
        let targets: Vec<_> = (0..targets)
            .map(|_| app.world_mut().spawn_empty().id())
            .collect();
        let by_id = &mut app
            .world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .into_inner()
            .by_id;
        by_id.insert(CASTER_ID, caster);
        by_id.extend((FIRST_TARGET_ID..).zip(targets.iter().copied()));
        Self {
            app,
            caster,
            targets,
        }
    }

    fn results(&self) -> Vec<ActionTargetResult> {
        (FIRST_TARGET_ID..)
            .take(self.targets.len())
            .map(|target_id| ActionTargetResult {
                target_id,
                ..Default::default()
            })
            .collect()
    }

    fn push(&mut self, event: ViewerEvent) {
        self.app
            .world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(event);
    }

    /// Runs `file` on every target and returns when each generator starts, in seconds, and on
    /// which target.
    fn play(&mut self, file: &ParsedActionDat) -> Vec<([u8; 4], f32, Option<Entity>)> {
        let area = AreaRequest::new(ffxi_proto::melee::CATEGORY_MAGIC_FINISH, self.results());
        let world = self.app.world_mut();
        let targets =
            area.scene_targets(world.resource::<kuluu_render_actors::scene::TrackedEntities>());
        apply_action_dispatch(
            file,
            None,
            None,
            self.caster,
            Some(self.targets[0]),
            CompletionExecutor::Tasks,
            ActionResultFields::default(),
            targets,
            area.shortens_time,
            false,
            &mut world.commands(),
        );
        world.flush();
        self.app.add_systems(Update, tick_active_schedulers);
        let mut starts = Vec::new();
        for frame in 1..600 {
            let step = std::time::Duration::from_secs_f64(1.0 / 60.0);
            self.app.world_mut().resource_mut::<Time>().advance_by(step);
            self.app.update();
            let mut events = self
                .app
                .world_mut()
                .resource_mut::<Messages<SchedulerStageEvent>>();
            starts.extend(
                events
                    .drain()
                    .filter(|ev| ev.stage.stage.kind == StageKind::Particle)
                    .map(|ev| (ev.stage.stage.id, frame as f32 / 60.0, ev.target)),
            );
        }
        starts
    }
}

fn shipped(file: u32) -> Option<Arc<ParsedActionDat>> {
    let root = ffxi_dat::archive::open_test_install()?;
    Some(Arc::new(load_action_dat(Some(Arc::new(root)), file)))
}

/// The target block length of each file is its label delay plus its link delay.
#[test]
fn shipped_area_spells_play_on_each_target() {
    for (file, burst, each, block_length) in [
        (CURAGA_FILE, *b"une1", *b"une0", 8.0),
        (PROTECTRA_FILE, *b"pik7", *b"pik1", 90.0),
    ] {
        let Some(parsed) = shipped(file) else {
            return;
        };
        for count in [1, 2, 3] {
            let mut scene = Scene::new(count);
            let starts = scene.play(&parsed);
            let of = |id: [u8; 4]| -> Vec<(f32, Option<Entity>)> {
                let named = starts.iter().filter(|s| s.0 == id);
                named.map(|s| (s.1, s.2)).collect()
            };
            let first = Some(scene.targets[0]);
            assert_eq!(of(burst).iter().map(|s| s.1).collect::<Vec<_>>(), [first]);
            let on: Vec<_> = of(each).iter().map(|s| s.1).collect();
            let all: Vec<_> = scene.targets.iter().copied().map(Some).collect();
            assert_eq!(on, all, "file {file}, {count} targets");
            for pair in of(each).windows(2) {
                let gap = (pair[1].0 - pair[0].0) * 60.0;
                assert!(
                    (gap - block_length * 0.7).abs() <= 1.0,
                    "file {file}: {gap} frames between two targets"
                );
            }
        }
    }
}

#[test]
fn the_target_list_reaches_the_action_that_follows_it() {
    let mut scene = Scene::new(3);
    let finish = || ViewerEvent::ActionStarted {
        actor_id: CASTER_ID,
        action_id: 7,
        action_kind: ffxi_proto::melee::CATEGORY_MAGIC_FINISH,
        target_id: Some(FIRST_TARGET_ID),
        result: None,
        animation: Some(CURAGA_ANIMATION),
        outcome: None,
        first_value: None,
        first_resolution: None,
    };
    let targets = scene.results();
    scene.push(ViewerEvent::ActionTargets {
        actor_id: CASTER_ID,
        targets: targets.clone(),
    });
    scene.app.update();
    scene.push(finish());
    scene.push(finish());
    scene.app.update();
    let cache = scene.app.world().resource::<ActionDatCache>();
    let listed: Vec<_> = cache
        .pending
        .iter()
        .filter_map(|(_, dispatch)| match dispatch {
            PendingActionDispatch::Action { area, .. } => Some(area.targets.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(listed, [targets, Vec::new()]);
}

#[test]
fn a_knockback_stage_takes_the_hits_of_its_own_target() {
    let mut pending = PendingKnockbacks::default();
    pending
        .by_actor
        .insert(CASTER_ID, (vec![(10, 2), (11, 3)], 1.0));
    assert_eq!(pending.take_hit(CASTER_ID, 11), Some(vec![(11, 3)]));
    assert_eq!(pending.take_hit(CASTER_ID, 12), None);
    assert_eq!(pending.take_hit(CASTER_ID, 10), Some(vec![(10, 2)]));
    assert_eq!(pending, PendingKnockbacks::default());
}
