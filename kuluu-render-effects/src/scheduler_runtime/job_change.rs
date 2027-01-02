//! The Mog House job-change effect (docs/mog-house-job-change-effect-observations-20261214.json).
//!
//! Reference observation: a job pick in the job grid starts routine `main` of the `jobc`
//! effect DAT (ROM/16/100.DAT) at once, with the c2s 0x100 request. The player is the caster
//! and the Moogle is the target. The effect does not wait for the server's job reply.
//! A static read adds that a main and a support job start it, in an own Mog House and at a
//! Nomad Moogle (docs/charts/packet-request-bytes.md, Job change request).
//!
//! The routine data drives the rest through the shared scheduler runtime: the generators,
//! the two sounds, the player lock, and the caster colour stages that fade the player out
//! and back in. The Moogle's motion comes from the menu, not from this routine: picking
//! Change Jobs starts the Moogle model's `job0`
//! ([`kuluu_snapshot::ViewerEvent::MoogleJobMenuOpened`]).

use super::*;

/// The file id of ROM/16/100.DAT, the only DAT whose first chunk is the `jobc` directory.
pub const JOB_CHANGE_EFFECT_DAT_ID: u32 = 5038;

/// The name of the house Moogle NPC, the effect's target. The reference aimed the effect at
/// the Moogle at index 141. Kuluu finds it by name, because the house NPC indices are not
/// recorded for other Mog House layouts.
#[cfg(not(target_arch = "wasm32"))]
const HOUSE_MOOGLE_NAME: &str = "Moogle";

/// The NPC models that the reference takes as the Moogle of this effect.
#[cfg(not(target_arch = "wasm32"))]
const MOOGLE_MODELS: [u16; 4] = [0x052, 0x3D5, 0x58A, 0x939];

/// Starts the job-change effect on each
/// [`kuluu_snapshot::ViewerEvent::JobChangeEffectStarted`]. Needs [`SchedulerRuntimePlugin`],
/// which owns the routine cache. The wasm build has no routine cache, so there the plugin
/// does nothing.
pub struct JobChangeEffectPlugin;

impl Plugin for JobChangeEffectPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            dispatch_job_change_effect
                .after(dispatch_level_up)
                .before(dispatch_cutscene_motion),
        );
        #[cfg(target_arch = "wasm32")]
        let _ = app;
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// The house Moogle model's routine for the Change Jobs row: `job?` once, then `jo1?` looping.
pub(super) const HOUSE_MOOGLE_JOB_ROUTINE: [u8; 4] = *b"job0";

#[cfg(not(target_arch = "wasm32"))]
/// The server id of the house Moogle in `snapshot`, if one is drawn.
pub(super) fn house_moogle_id(snapshot: &kuluu_snapshot::SceneSnapshot) -> Option<u32> {
    snapshot
        .entities
        .iter()
        .find(|e| {
            e.kind == kuluu_snapshot::EntityKind::Npc
                && e.name.as_deref() == Some(HOUSE_MOOGLE_NAME)
        })
        .map(|e| e.id)
}

#[cfg(not(target_arch = "wasm32"))]
/// The server id of the Moogle that serves the player: the nearest one by model, or the house
/// Moogle by name. The reference takes the one that the player last talked to.
fn serving_moogle_id(snapshot: &kuluu_snapshot::SceneSnapshot) -> Option<u32> {
    let own = snapshot.self_pos.pos;
    let distance = |e: &kuluu_snapshot::Entity| {
        [e.pos.x - own.x, e.pos.y - own.y, e.pos.z - own.z]
            .iter()
            .map(|d| d * d)
            .sum::<f32>()
    };
    snapshot
        .entities
        .iter()
        .filter(|e| {
            e.kind == kuluu_snapshot::EntityKind::Npc
                && matches!(e.look, Some(kuluu_snapshot::EntityLook::Standard { modelid })
                    if MOOGLE_MODELS.contains(&modelid))
        })
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .map(|e| e.id)
        .or_else(|| house_moogle_id(snapshot))
}

#[cfg(not(target_arch = "wasm32"))]
/// Defers `main` of the job-change DAT on the player, aimed at the serving Moogle. With no
/// tracked Moogle the player is also the target, so the player's half of the effect still
/// plays. An untracked player starts nothing.
pub fn dispatch_job_change_effect(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    tracked: Res<kuluu_render_actors::scene::TrackedEntities>,
    mut cache: ResMut<ActionDatCache>,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::JobChangeEffectStarted { player_id } = *ev else {
            continue;
        };
        if !tracked.by_id.contains_key(&player_id) {
            continue;
        }
        let target_id = serving_moogle_id(&scene.snapshot)
            .filter(|id| tracked.by_id.contains_key(id))
            .unwrap_or(player_id);
        cache.defer(
            JOB_CHANGE_EFFECT_DAT_ID,
            PendingActionDispatch::Routine {
                actor_id: player_id,
                target_id,
                routine: *b"main",
                duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                cutscene_actor: None,
                fit_motion: false,
                motion_key: None,
                no_action_request: false,
                event_hidden_at_start: None,
                waist_file: None,
            },
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Marks a routine of the job-change DAT, which a released held look ends
/// ([`kuluu_render_actors::held_look_change`]).
pub(super) fn mark_job_change_routine(file_id: u32, active: ActiveScheduler) -> ActiveScheduler {
    if file_id == JOB_CHANGE_EFFECT_DAT_ID {
        active.ending_on_held_look()
    } else {
        active
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod job_change_tests {
    use super::*;

    const PLAYER: u32 = 0x0100_0007;
    const MOOGLE: u32 = 0x010E_608D;

    /// An app that draws the house Moogle and tracks the `tracked` ids.
    fn app_with(tracked: &[u32]) -> App {
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<ActionDatCache>()
            .add_plugins(JobChangeEffectPlugin);
        for &id in tracked {
            let entity = app.world_mut().spawn(Transform::default()).id();
            app.world_mut()
                .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
                .by_id
                .insert(id, entity);
        }
        let moogle: kuluu_snapshot::Entity = serde_json::from_value(serde_json::json!({
            "id": MOOGLE, "act_index": 141, "kind": "npc", "name": HOUSE_MOOGLE_NAME,
            "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0, "hp_pct": null,
            "bt_target_id": 0
        }))
        .expect("a minimal NPC entity");
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .entities
            .push(moogle);
        app
    }

    fn start(app: &mut App, player_id: u32) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::JobChangeEffectStarted { player_id });
        app.update();
    }

    fn pending(app: &App) -> Vec<(u32, u32, u32, [u8; 4])> {
        app.world()
            .resource::<ActionDatCache>()
            .pending
            .iter()
            .map(|(file_id, dispatch)| match dispatch {
                PendingActionDispatch::Routine {
                    actor_id,
                    target_id,
                    routine,
                    ..
                } => (*file_id, *actor_id, *target_id, *routine),
                _ => panic!("the job-change effect defers a Routine dispatch"),
            })
            .collect()
    }

    #[test]
    fn job_pick_defers_main_on_the_player_aimed_at_the_moogle() {
        let mut app = app_with(&[PLAYER, MOOGLE]);
        start(&mut app, PLAYER);
        assert_eq!(
            pending(&app),
            [(JOB_CHANGE_EFFECT_DAT_ID, PLAYER, MOOGLE, *b"main")]
        );
        app.update();
        assert_eq!(pending(&app).len(), 1, "one pick defers one dispatch");
    }

    #[test]
    fn the_nearest_npc_with_a_moogle_model_is_the_target() {
        const NOMAD: u32 = 0x010F_9084;
        let mut app = app_with(&[PLAYER, MOOGLE, NOMAD]);
        let npc = |id: u32, x: f32, modelid: u16| {
            let mut entity = app
                .world()
                .resource::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .entities[0]
                .clone();
            entity.id = id;
            entity.name = Some("Nomad Moogle".into());
            entity.pos.x = x;
            entity.look = Some(kuluu_snapshot::EntityLook::Standard { modelid });
            entity
        };
        let others = [
            npc(0x010F_9085, 40.0, MOOGLE_MODELS[0]),
            npc(NOMAD, 3.0, MOOGLE_MODELS[0]),
            npc(0x010F_9086, 1.0, 0x053),
        ];
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .entities
            .extend(others);
        start(&mut app, PLAYER);
        assert_eq!(
            pending(&app),
            [(JOB_CHANGE_EFFECT_DAT_ID, PLAYER, NOMAD, *b"main")]
        );
    }

    #[test]
    fn without_a_tracked_moogle_the_player_is_the_target() {
        let mut app = app_with(&[PLAYER]);
        start(&mut app, PLAYER);
        assert_eq!(
            pending(&app),
            [(JOB_CHANGE_EFFECT_DAT_ID, PLAYER, PLAYER, *b"main")]
        );
    }

    #[test]
    fn an_untracked_player_starts_nothing() {
        let mut app = app_with(&[MOOGLE]);
        start(&mut app, PLAYER);
        assert!(pending(&app).is_empty());
    }

    #[test]
    fn only_the_job_change_file_marks_its_routine_to_end_on_a_held_look() {
        let routine = || ActiveScheduler::from_scheduler(&Default::default());
        let other = JOB_CHANGE_EFFECT_DAT_ID + 1;
        assert!(!mark_job_change_routine(other, routine()).ends_on_held_look());
        assert!(mark_job_change_routine(JOB_CHANGE_EFFECT_DAT_ID, routine()).ends_on_held_look());
    }

    /// Install-gated: the file id resolves to ROM/16/100.DAT, and its `main` carries the
    /// caster colour stages that hide the player.
    #[test]
    fn real_dat_job_change_file_is_jobc_with_a_main_routine() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let path = root
            .resolve(JOB_CHANGE_EFFECT_DAT_ID)
            .expect("the install holds the job-change DAT")
            .path_under(&root);
        let lossy = path.to_string_lossy().replace('\\', "/");
        assert!(lossy.ends_with("ROM/16/100.DAT"), "got {lossy}");
        let bytes = std::fs::read(&path).expect("the job-change DAT is readable");
        let (schedulers, _assets, report, _) = parse_action_bytes_reporting(&bytes);
        let active = ActiveScheduler::from_main(&schedulers, b"main")
            .expect("the jobc DAT ships a main routine");
        let caster_colours = active
            .stages
            .iter()
            .filter(|t| t.stage.raw_type == 0x29)
            .count();
        assert_eq!(caster_colours, 2, "one fade-out and one fade-in stage");
        assert!(
            report.unknown_stages.is_empty(),
            "unknown stages: {:?}",
            report.unknown_stages
        );
    }
}
