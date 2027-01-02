//! Actions with several targets or results from their `ActionTargets` event to the stages of the shipped effect files (the
//! file tests skip without an install).

use super::*;
use kuluu_snapshot::{ActionTargetResult, ViewerEvent};

const CASTER_ID: u32 = 1;
const FIRST_TARGET_ID: u32 = 10;
const CURAGA_FILE: u32 = 2807;
const PROTECTRA_FILE: u32 = 2927;
const CURAGA_ANIMATION: u16 = 7;
/// Hume male Combo, whose `main` has no target block, and Circle Blade, whose block starts `g060` through
/// `hit1`.
const COMBO_FILE: u32 = 33243;
const CIRCLE_BLADE_FILE: u32 = 33234;
const CIRCLE_BLADE_HIT: [u8; 4] = *b"g060";
/// Skillchain kind 13, an effect file without a target block.
const DETONATION_FILE: u32 = 3270;

type GeneratorStart = ([u8; 4], f32, Option<Entity>);

struct Scene {
    app: App,
    caster: Entity,
    targets: Vec<Entity>,
}

impl Scene {
    fn new(targets: usize) -> Self {
        // An action whose DAT is not cached starts its load on this pool.
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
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

    /// `count` results on the first target.
    fn hits(&self, count: usize) -> Vec<ActionTargetResult> {
        vec![self.results()[0]; count]
    }

    /// Runs a spell `file` on every target.
    fn play(&mut self, file: &ParsedActionDat) -> Vec<GeneratorStart> {
        let area = AreaRequest::new(ffxi_proto::melee::CATEGORY_MAGIC_FINISH, self.results());
        self.play_as(file, CompletionExecutor::Tasks, area)
    }

    /// Runs a weapon skill `file` for an action with `entries`.
    fn play_skill(
        &mut self,
        file: &ParsedActionDat,
        entries: Vec<ActionTargetResult>,
    ) -> Vec<GeneratorStart> {
        let area = AreaRequest::new(ffxi_proto::melee::CATEGORY_SKILL_FINISH, entries);
        self.play_as(file, CompletionExecutor::Flatten, area)
    }

    /// Runs `file` for the entries of `area` and returns when each generator starts, in seconds, and on
    /// which target.
    fn play_as(
        &mut self,
        file: &ParsedActionDat,
        executor: CompletionExecutor,
        area: AreaRequest,
    ) -> Vec<GeneratorStart> {
        let world = self.app.world_mut();
        let targets =
            area.scene_targets(world.resource::<kuluu_render_actors::scene::TrackedEntities>());
        apply_action_dispatch(
            file,
            None,
            None,
            self.caster,
            Some(self.targets[0]),
            executor,
            ActionResultFields::default(),
            targets,
            area.shortens_time,
            false,
            FinishStart::Main,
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

/// The target block length of each file is its label delay plus its link delay, less the update
/// that the link takes from the block's wait.
#[test]
fn shipped_area_spells_play_on_each_target() {
    const UPDATE_TICKS: f32 = 2.0;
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
                    (gap - (block_length - UPDATE_TICKS) * 0.7).abs() <= 1.0,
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

/// Skill 2893's knockback stage runs more than 3 s after its 0x028.
#[test]
fn parked_knockback_levels_last_until_the_actors_next_action_of_that_kind() {
    let started = |action_kind| ViewerEvent::ActionStarted {
        actor_id: CASTER_ID,
        action_id: 0,
        action_kind,
        target_id: Some(10),
        result: None,
        animation: None,
        outcome: None,
        first_value: None,
        first_resolution: None,
    };
    let skill = ffxi_proto::melee::CATEGORY_MOB_SKILL_FINISH;
    let swing = ffxi_proto::melee::CATEGORY_BASIC_ATTACK;
    let mut pending = PendingKnockbacks::default();
    pending.observe(&started(skill));
    pending.observe(&ViewerEvent::Knockbacks {
        actor_id: CASTER_ID,
        hits: vec![(10, 1)],
    });
    pending.observe(&started(swing));
    assert_eq!(pending.take_hit(CASTER_ID, 10), Some(vec![(10, 1)]));

    pending.observe(&started(skill));
    pending.observe(&ViewerEvent::Knockbacks {
        actor_id: CASTER_ID,
        hits: vec![(10, 1)],
    });
    pending.observe(&started(skill));
    assert_eq!(pending.take_hit(CASTER_ID, 10), None);
}

#[test]
fn a_knockback_stage_takes_the_hits_of_its_own_target() {
    let mut pending = PendingKnockbacks::default();
    pending.observe(&ViewerEvent::Knockbacks {
        actor_id: CASTER_ID,
        hits: vec![(10, 2), (11, 3)],
    });
    assert_eq!(pending.take_hit(CASTER_ID, 11), Some(vec![(11, 3)]));
    assert_eq!(pending.take_hit(CASTER_ID, 12), None);
    assert_eq!(pending.take_hit(CASTER_ID, 10), Some(vec![(10, 2)]));
    assert_eq!(pending, PendingKnockbacks::default());
}

fn assert_shortened(one: &[GeneratorStart], several: &[GeneratorStart], what: &str) {
    assert!(!one.is_empty(), "{what}");
    assert_eq!(one.len(), several.len(), "{what}");
    for (authored, short) in one.iter().zip(several) {
        assert_eq!(authored.0, short.0, "{what}");
        assert!(
            (short.1 - authored.1 * 0.7).abs() * 60.0 <= 1.5,
            "{what}: {authored:?} {short:?}"
        );
    }
}

#[test]
fn a_shipped_weapon_skill_shortens_for_several_results_on_one_target() {
    let Some(combo) = shipped(COMBO_FILE) else {
        return;
    };
    let mut scene = Scene::new(1);
    let hits = scene.hits(1);
    let one = scene.play_skill(&combo, hits);
    for count in [2, 3, 8] {
        let mut scene = Scene::new(1);
        let hits = scene.hits(count);
        let several = scene.play_skill(&combo, hits);
        assert_shortened(&one, &several, "Combo");
    }
}

/// The block length is the delay of its `hit1` link, less the update that the link takes from it.
/// The reference shows the second pass 34 ms after the first.
#[test]
fn a_shipped_target_block_repeats_for_each_entry() {
    const LINK_DELAY: f32 = 5.0;
    const UPDATE_TICKS: f32 = 2.0;
    let Some(circle_blade) = shipped(CIRCLE_BLADE_FILE) else {
        return;
    };
    let on = |entries: fn(&Scene) -> Vec<ActionTargetResult>| {
        let mut scene = Scene::new(2);
        let entries = entries(&scene);
        let starts = scene.play_skill(&circle_blade, entries);
        let hits: Vec<_> = starts.iter().filter(|s| s.0 == CIRCLE_BLADE_HIT).collect();
        for pair in hits.windows(2) {
            let gap = (pair[1].1 - pair[0].1) * 60.0;
            assert!(
                (gap - (LINK_DELAY * 0.7 - UPDATE_TICKS)).abs() <= 1.0,
                "{gap} frames"
            );
        }
        let index = |target| scene.targets.iter().position(|t| Some(*t) == target);
        hits.iter().map(|s| index(s.2)).collect::<Vec<_>>()
    };
    assert_eq!(on(|scene| scene.hits(1)), [Some(0)]);
    assert_eq!(on(|scene| scene.hits(3)), [Some(0); 3]);
    assert_eq!(on(|scene| scene.results()), [Some(0), Some(1)]);
}

#[test]
fn a_shipped_additional_effect_plays_once_on_the_first_target_at_the_actions_clock() {
    let Some(detonation) = shipped(DETONATION_FILE) else {
        return;
    };
    let mut scene = Scene::new(1);
    let entries = scene.hits(1);
    let one = scene.play_skill(&detonation, entries);
    let mut scene = Scene::new(2);
    let entries = scene.results();
    let area = scene.play_skill(&detonation, entries);
    assert_shortened(&one, &area, "Detonation");
    assert!(area.iter().all(|s| s.2 == Some(scene.targets[0])));
}

#[test]
fn a_weapon_skill_dance_or_run_finish_lacks_a_target_when_one_is_absent() {
    use ffxi_proto::melee::{
        CATEGORY_DANCE_FINISH, CATEGORY_MAGIC_FINISH, CATEGORY_MOB_SKILL_FINISH,
        CATEGORY_RUN_FINISH, CATEGORY_SKILL_FINISH,
    };
    const ABSENT_ID: u32 = 99;
    let scene = Scene::new(2);
    let tracked = scene
        .app
        .world()
        .resource::<kuluu_render_actors::scene::TrackedEntities>();
    let mut mixed = scene.results();
    mixed[1].target_id = ABSENT_ID;
    for category in [
        CATEGORY_SKILL_FINISH,
        CATEGORY_DANCE_FINISH,
        CATEGORY_RUN_FINISH,
    ] {
        let one = AreaRequest::new(category, Vec::new());
        assert!(one.lacks_a_target(Some(ABSENT_ID), tracked));
        assert!(!one.lacks_a_target(Some(FIRST_TARGET_ID), tracked));
        assert!(!one.lacks_a_target(None, tracked));
        let both = AreaRequest::new(category, scene.results());
        assert!(!both.lacks_a_target(Some(FIRST_TARGET_ID), tracked));
        let area = AreaRequest::new(category, mixed.clone());
        assert!(area.lacks_a_target(Some(FIRST_TARGET_ID), tracked));
    }
    for category in [CATEGORY_MAGIC_FINISH, CATEGORY_MOB_SKILL_FINISH] {
        let area = AreaRequest::new(category, mixed.clone());
        assert!(!area.lacks_a_target(Some(ABSENT_ID), tracked));
    }
}
