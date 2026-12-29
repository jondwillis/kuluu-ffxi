//! Which targets let an action finish start its `main`.

use super::*;
use kuluu_render_actors::ffxi_actor_render::{FfxiRenderRoot, LookChangeGap};
use kuluu_render_core::components::{EntityModel, LookComp, WorldEntity};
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
struct Admitted(Option<bool>);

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

fn admitted(app: &mut App) -> bool {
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
    assert!(admitted(&mut app));
    assert!(!results_due(&app));
}

#[test]
fn a_costume_from_the_same_action_drops_the_finish_and_releases_its_results() {
    let (mut app, target) = app();
    app.insert_resource(SwinglessRounds::default());
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .entities[0]
        .costume = Some(COSTUME);
    assert!(!admitted(&mut app), "the look change is still to come");
    assert!(results_due(&app));

    let costume = EntityLook::Standard { modelid: COSTUME };
    app.world_mut()
        .entity_mut(target)
        .insert(LookComp(costume))
        .remove::<FfxiRenderRoot>();
    assert!(!admitted(&mut app), "the new model is loading");

    let root = app.world_mut().spawn_empty().id();
    app.world_mut()
        .entity_mut(target)
        .insert(FfxiRenderRoot(root));
    assert!(admitted(&mut app), "the new model is built");

    app.world_mut()
        .entity_mut(target)
        .insert(LookChangeGap::default());
    assert!(!admitted(&mut app), "a model change frees the old model");
}

#[test]
fn a_caster_that_targets_itself_keeps_its_finish() {
    let (mut app, target) = app();
    app.world_mut()
        .entity_mut(target)
        .remove::<FfxiRenderRoot>();
    assert!(!admitted(&mut app));
    app.world_mut().resource_mut::<Finish>().caster = target;
    assert!(admitted(&mut app));
}
