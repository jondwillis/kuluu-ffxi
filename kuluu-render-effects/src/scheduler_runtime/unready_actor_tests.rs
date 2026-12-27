//! A model routine an event names, against actors that are not there to play it
//! (docs/routine-start-unready-actor-static-read-implement-084c-w826-20261227.json).

use super::*;
use kuluu_snapshot::{CutsceneActor, CutsceneCue, ViewerEvent};

const PLAYER_ID: u32 = 7;
const PARTNER_ID: u32 = 8;
const PARTNER: CutsceneActor = CutsceneActor::Entity {
    server_id: PARTNER_ID,
};
const KEY: [u8; 4] = *b"bind";

/// The event motion dispatch with a tracked player whose model has not loaded. Only the global
/// tree can hold [`KEY`] for it.
fn app() -> (App, Entity) {
    let mut app = App::new();
    app.add_message::<CutsceneMotionDone>()
        .init_resource::<kuluu_render_core::snapshot::EventLog>()
        .init_resource::<kuluu_render_core::entity_table::EntityTable>()
        .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
        .init_resource::<ActionDatCache>()
        .insert_resource(GlobalEffectDir {
            schedulers: vec![Scheduler {
                name: KEY,
                stages: Vec::new(),
            }],
            assets: Default::default(),
            resource_tree: None,
        })
        .add_systems(Update, dispatch_cutscene_motion);
    let entity: kuluu_snapshot::Entity = serde_json::from_value(serde_json::json!({
        "id": PLAYER_ID, "act_index": 72, "kind": "pc", "name": "Player",
        "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": null,
        "bt_target_id": 0
    }))
    .expect("a minimal player entity");
    let mut table = app
        .world_mut()
        .resource_mut::<kuluu_render_core::entity_table::EntityTable>();
    table.upsert(&entity);
    table.set_self_id(Some(PLAYER_ID));
    let player = track(&mut app, PLAYER_ID);
    (app, player)
}

fn track(app: &mut App, id: u32) -> Entity {
    let entity = app.world_mut().spawn(Transform::default()).id();
    app.world_mut()
        .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
        .by_id
        .insert(id, entity);
    entity
}

fn cue(app: &mut App, actor: CutsceneActor, partner: CutsceneActor) {
    app.world_mut()
        .resource_mut::<kuluu_render_core::snapshot::EventLog>()
        .push(ViewerEvent::Cutscene {
            cue: CutsceneCue::ActorMotion {
                actor,
                partner,
                key: KEY,
            },
        });
    app.update();
}

fn running(app: &App, entity: Entity) -> usize {
    app.world()
        .get::<ActiveSchedulers>(entity)
        .map_or(0, |s| s.routines.len())
}

fn reported_done(app: &App) -> usize {
    app.world()
        .resource::<bevy::ecs::message::Messages<CutsceneMotionDone>>()
        .iter_current_update_messages()
        .count()
}

#[test]
fn a_routine_whose_partner_is_absent_is_dropped_and_not_played_later() {
    let (mut app, player) = app();
    cue(&mut app, CutsceneActor::LocalPlayer, PARTNER);
    assert_eq!(running(&app, player), 0);
    assert_eq!(reported_done(&app), 1, "the event wait must not hang");

    track(&mut app, PARTNER_ID);
    app.update();
    assert_eq!(running(&app, player), 0, "the cue is not kept");

    cue(&mut app, CutsceneActor::LocalPlayer, PARTNER);
    assert_eq!(running(&app, player), 1);
}

#[test]
fn an_npc_whose_model_has_not_loaded_drops_its_routine() {
    let (mut app, _) = app();
    let npc = track(&mut app, PARTNER_ID);
    cue(&mut app, PARTNER, CutsceneActor::LocalPlayer);
    assert_eq!(running(&app, npc), 0);
    assert_eq!(reported_done(&app), 1);
}
