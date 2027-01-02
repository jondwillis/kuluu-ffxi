//! What an action finish plays for the state of its targets.

use super::*;
use kuluu_render_actors::ffxi_actor_render::{FfxiRenderRoot, LookChangeGap};
use kuluu_render_core::components::{EntityModel, LookComp, ReplacedLook, WorldEntity};
use kuluu_render_core::snapshot::SceneState;
use kuluu_snapshot::EntityLook;

const CASTER_ID: u32 = 1;
const TARGET_ID: u32 = 7;
const OWN_LOOK: EntityLook = EntityLook::Standard { modelid: 1000 };
const COSTUME: u16 = 1812;

#[derive(Resource)]
struct Finish {
    caster: Entity,
    target: Entity,
}

#[derive(Resource, Default)]
struct Admitted(Option<FinishStart>);

fn ask(
    finish: Res<Finish>,
    mut targets: FinishTargets,
    q_scheds: Query<&mut ActiveSchedulers>,
    mut admitted: ResMut<Admitted>,
) {
    admitted.0 = Some(targets.admit(
        (CASTER_ID, finish.caster),
        Some(finish.target),
        &ActionTargets::default(),
        &q_scheds,
    ));
}

/// A target with a built model that the server lists with its own look.
fn app() -> (App, Entity) {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<SwinglessRounds>()
        .init_resource::<SceneState>()
        .init_resource::<Admitted>()
        .add_systems(Update, ask);
    let root = app.world_mut().spawn_empty().id();
    let target = app
        .world_mut()
        .spawn((
            WorldEntity {
                id: TARGET_ID,
                act_index: 1025,
                kind: kuluu_snapshot::EntityKind::Pc,
            },
            LookComp(OWN_LOOK),
            EntityModel {
                npc_motion: false,
                look: OWN_LOOK,
                mounted: false,
                graph_size: 0,
                scale_percent: None,
            },
            FfxiRenderRoot(root),
        ))
        .id();
    let caster = app.world_mut().spawn_empty().id();
    app.insert_resource(Finish { caster, target });
    let record: kuluu_snapshot::Entity = serde_json::from_value(serde_json::json!({
        "id": TARGET_ID, "act_index": 1025, "kind": "pc", "name": "Target",
        "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": null,
        "bt_target_id": 0
    }))
    .expect("a minimal player entity");
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .entities
        .push(kuluu_snapshot::Entity {
            look: Some(OWN_LOOK),
            ..record
        });
    // The first run of a system sees every component as changed.
    app.update();
    (app, target)
}

fn admitted(app: &mut App) -> FinishStart {
    app.update();
    app.world().resource::<Admitted>().0.expect("the ask ran")
}

fn results_due(app: &App) -> bool {
    app.world()
        .resource::<SwinglessRounds>()
        .due_finishes(0.0)
        .any(|id| id == CASTER_ID)
}

#[test]
fn a_target_with_its_own_model_lets_the_finish_start() {
    let (mut app, _) = app();
    app.insert_resource(SwinglessRounds::default());
    assert_eq!(admitted(&mut app), FinishStart::Main);
    assert!(!results_due(&app));
}

#[test]
fn a_target_that_draws_a_replaced_look_waits_for_no_look_change() {
    let (mut app, target) = app();
    app.world_mut().entity_mut(target).insert((
        LookComp(EntityLook::Standard { modelid: COSTUME }),
        ReplacedLook(OWN_LOOK),
    ));
    app.update();
    assert_eq!(admitted(&mut app), FinishStart::Main);
}

#[test]
fn a_costume_from_the_same_action_releases_the_results_and_keeps_the_opening_motions() {
    let (mut app, target) = app();
    app.insert_resource(SwinglessRounds::default());
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .entities[0]
        .costume = Some(COSTUME);
    assert_eq!(
        admitted(&mut app),
        FinishStart::OpeningMotions,
        "the old model is still built"
    );
    assert!(results_due(&app));

    let costume = EntityLook::Standard { modelid: COSTUME };
    app.world_mut()
        .entity_mut(target)
        .insert(LookComp(costume))
        .remove::<FfxiRenderRoot>();
    assert_eq!(
        admitted(&mut app),
        FinishStart::Nothing,
        "the new model is loading"
    );

    let root = app.world_mut().spawn_empty().id();
    app.world_mut()
        .entity_mut(target)
        .insert(FfxiRenderRoot(root));
    assert_eq!(
        admitted(&mut app),
        FinishStart::Main,
        "the new model is built"
    );

    app.world_mut()
        .entity_mut(target)
        .insert(LookChangeGap::default());
    assert_eq!(
        admitted(&mut app),
        FinishStart::Nothing,
        "a model change frees the old model"
    );
}

#[test]
fn a_caster_that_targets_itself_keeps_its_finish() {
    let (mut app, target) = app();
    app.world_mut()
        .entity_mut(target)
        .remove::<FfxiRenderRoot>();
    assert_eq!(admitted(&mut app), FinishStart::Nothing);
    app.world_mut().resource_mut::<Finish>().caster = target;
    assert_eq!(admitted(&mut app), FinishStart::Main);
}

/// The stages that a finish leaves running on the caster, as kind and id.
fn dispatched(start: FinishStart) -> Vec<(StageKind, [u8; 4])> {
    use super::tests::{make_scheduler, stage};
    let parsed = ParsedActionDat {
        schedulers: vec![make_scheduler(
            *b"main",
            vec![
                stage(0, StageKind::Particle, 0x02, *b"gen0"),
                stage(0, StageKind::Motion, 0x05, *b"wz0?"),
                stage(20, StageKind::Motion, 0x05, *b"wz1?"),
                stage(60, StageKind::Particle, 0x02, *b"gen1"),
            ],
        )],
        assets: Arc::new(ActionAssets::default()),
        cameras: Default::default(),
        auto_starts: Vec::new(),
        looping_routines: Default::default(),
        prop_model: None,
    };
    let mut world = World::new();
    let caster = world.spawn_empty().id();
    apply_action_dispatch(
        &parsed,
        None,
        None,
        caster,
        None,
        CompletionExecutor::Flatten,
        ActionResultFields::default(),
        ActionTargets::default(),
        false,
        false,
        start,
        &mut world.commands(),
    );
    world.flush();
    world
        .get::<ActiveSchedulers>(caster)
        .into_iter()
        .flat_map(|running| &running.routines)
        .flat_map(|routine| &routine.stages)
        .map(|timed| (timed.stage.kind, timed.stage.id))
        .collect()
}

#[test]
fn opening_motions_are_the_motion_stages_before_any_delay_and_nothing_else() {
    assert_eq!(
        dispatched(FinishStart::OpeningMotions),
        vec![(StageKind::Motion, *b"wz0?")]
    );
}

#[test]
fn a_finish_without_a_model_starts_no_stage() {
    assert!(dispatched(FinishStart::Nothing).is_empty());
}

#[test]
fn a_ready_finish_plays_all_of_main() {
    assert_eq!(dispatched(FinishStart::Main).len(), 4);
}

#[test]
fn a_dropped_finish_releases_the_results_of_its_caster() {
    fn drop_finish(mut targets: FinishTargets, mut admitted: ResMut<Admitted>) {
        admitted.0 = Some(targets.release(CASTER_ID));
    }
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<SwinglessRounds>()
        .init_resource::<Admitted>()
        .add_systems(Update, drop_finish);
    assert_eq!(admitted(&mut app), FinishStart::Nothing);
    assert!(results_due(&app));
}
