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
        "bt_target_id": 0,
        "look": {"kind": "equipped", "face": 0, "race": 1, "head": 0, "body": 0,
                 "hands": 0, "legs": 0, "feet": 0, "main": 0, "sub": 0, "ranged": 0}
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

/// Tracks an NPC and gives it a wire entity with `look` in the entity table, with no render
/// child yet (its model is still loading).
fn track_npc(app: &mut App, id: u32, look: serde_json::Value) -> Entity {
    let entity: kuluu_snapshot::Entity = serde_json::from_value(serde_json::json!({
        "id": id, "act_index": 500, "kind": "npc", "name": "Npc",
        "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": null,
        "bt_target_id": 0, "look": look
    }))
    .expect("a minimal npc entity");
    app.world_mut()
        .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
        .upsert(&entity);
    track(app, id)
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

/// A standard-look actor's model class (0x10331F40, vtable +0x298 = 0x100CEE40) searches the
/// global Scheduler tree, so a common routine starts while the model files still load
/// (docs/charts/effects-routine-on-unloaded-actor.md).
#[test]
fn a_standard_look_npc_starts_a_global_routine_before_its_model_loads() {
    let (mut app, _) = app();
    let npc = track_npc(
        &mut app,
        PARTNER_ID,
        serde_json::json!({"kind": "standard", "modelid": 82}),
    );
    cue(&mut app, PARTNER, CutsceneActor::LocalPlayer);
    assert_eq!(running(&app, npc), 1, "the common routine starts at once");
    assert_eq!(reported_done(&app), 0);
}

/// A model class with no global fallback (look type 2, door) still drops a global-only key
/// when its model is not loaded.
#[test]
fn a_door_look_actor_without_a_loaded_model_drops_a_global_routine() {
    let (mut app, _) = app();
    let door = track_npc(
        &mut app,
        PARTNER_ID,
        serde_json::json!({"kind": "door", "size": 2}),
    );
    cue(&mut app, PARTNER, CutsceneActor::LocalPlayer);
    assert_eq!(running(&app, door), 0);
    assert_eq!(reported_done(&app), 1);
}
