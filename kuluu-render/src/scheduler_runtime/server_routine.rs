//! Server-started routines. s2c 0x038 SCHEDULOR names a routine for an actor and a target
//! (docs/s2c-038-schedulor-spec-20261205.md). The reference searches the caster model's own
//! routines, then the global system DAT, and never the zone DAT
//! (docs/s2c-038-routine-lookup-research-20261206.md). s2c 0x039 MAPSCHEDULOR searches the
//! current zone DAT only. With no actor it starts on the local player
//! (docs/s2c-039-mapschedulor-spec-20261206.md); with actors it uses the caster as host and
//! the target as target. The Dangruf Wadi geysers (`kan1`..`kan3`) live only in the zone DAT,
//! so they start from 0x039 and not from 0x038.

use super::*;

/// Starts the routine each [`kuluu_snapshot::ViewerEvent::ActorRoutineStarted`] names.
/// Needs [`SchedulerRuntimePlugin`], which owns the routine cache and the systems this one
/// is ordered between. The wasm build has no routine cache, so there the plugin does nothing.
pub struct ServerActorRoutinePlugin;

impl Plugin for ServerActorRoutinePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            dispatch_server_actor_routines
                .after(dispatch_level_up)
                .before(dispatch_cutscene_motion),
        );
        #[cfg(target_arch = "wasm32")]
        let _ = app;
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Where a server-started routine comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ServerRoutineSource {
    /// The actor's own model routines or the global system DAT hold the name.
    ActorOrGlobal,
    /// The file that holds the name, from the zone scene resolver.
    ZoneFile(u32),
    /// No searched resource holds the name.
    Missing,
}

#[cfg(not(target_arch = "wasm32"))]
/// Pick the resource a routine starts from. s2c 0x038 searches the actor's routines, then
/// the global DAT. s2c 0x039 (`zone_dat`) searches the zone DAT alone. `zone_file` runs
/// only for 0x039, because the resolver can read large zone DATs. The reference narrows
/// 0x038 further for look types 2..4; Kuluu does not model the look type.
fn server_routine_source(
    zone_dat: bool,
    actor_routines: Option<&HashMap<ffxi_dat::datid::DatId, Scheduler>>,
    global: &[Scheduler],
    key: &[u8; 4],
    zone_file: impl FnOnce() -> Option<u32>,
) -> ServerRoutineSource {
    if zone_dat {
        return zone_file().map_or(ServerRoutineSource::Missing, ServerRoutineSource::ZoneFile);
    }
    let in_actor =
        actor_routines.is_some_and(|r| r.contains_key(&ffxi_dat::datid::DatId::from_name(key)));
    if in_actor || global.iter().any(|s| &s.name == key) {
        ServerRoutineSource::ActorOrGlobal
    } else {
        ServerRoutineSource::Missing
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Starts each server-named routine on its actor, aimed at its target. The reference drops
/// the packet unless both actors exist, so an untracked actor or target starts nothing.
/// The actor state-bit and global-flag gates, including the 0x039 bit 30 gate, are not
/// implemented.
pub fn dispatch_server_actor_routines(
    events: Res<crate::snapshot::EventLog>,
    table: Res<crate::entity_table::EntityTable>,
    tracked: Res<crate::scene::TrackedEntities>,
    q_children: Query<&Children>,
    q_render: Query<&crate::ffxi_actor_render::FfxiRenderActor>,
    global: Option<Res<GlobalEffectDir>>,
    mut cache: ResMut<ActionDatCache>,
    mut q_scheds: Query<&mut ActiveSchedulers>,
    mut pending_inserts: Local<HashMap<Entity, Vec<ActiveScheduler>>>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let (actor_id, target_id, key, zone_id, zone_dat) = match *ev {
            kuluu_snapshot::ViewerEvent::ActorRoutineStarted {
                actor_id,
                target_id,
                key,
                zone_id,
                zone_dat,
            } => (actor_id, target_id, key, zone_id, zone_dat),
            // A zone routine names no actor; the local player hosts it.
            kuluu_snapshot::ViewerEvent::ZoneRoutineStarted { key, zone_id } => {
                let Some(self_id) = table.self_id() else {
                    continue;
                };
                (self_id, self_id, key, zone_id, true)
            }
            _ => continue,
        };
        let (Some(&actor_entity), Some(&target_entity)) =
            (tracked.by_id.get(&actor_id), tracked.by_id.get(&target_id))
        else {
            continue;
        };
        let actor_routines = actor_render_routines(actor_entity, &q_children, &q_render);
        let global_routines = global.as_ref().map_or(&[][..], |g| &g.schedulers[..]);
        let source = server_routine_source(zone_dat, actor_routines, global_routines, &key, || {
            cache
                .root
                .as_ref()
                .and_then(|root| ffxi_dat::scheduler::zone_scene_file_id(root, zone_id, key))
        });
        match source {
            ServerRoutineSource::ActorOrGlobal => {
                let mut lookup = RoutineLookup::new();
                if let Some(r) = actor_routines {
                    lookup = lookup.with_actor(r);
                }
                if let Some(g) = global.as_ref() {
                    lookup = lookup.with_dat(&g.schedulers);
                }
                let Some(active) = ActiveScheduler::from_routine(&lookup, &key) else {
                    continue;
                };
                if queue_active_scheduler(
                    actor_entity,
                    active.with_target(Some(target_entity)),
                    &mut q_scheds,
                    &mut pending_inserts,
                ) {
                    commands
                        .entity(actor_entity)
                        .insert_if_new(ActionTarget(Some(target_entity)));
                }
            }
            ServerRoutineSource::ZoneFile(file_id) => cache.defer(
                file_id,
                PendingActionDispatch::Routine {
                    actor_id,
                    target_id,
                    routine: key,
                    duration: ffxi_event::SCHEDULER_DURATION_FROM_DAT,
                    cutscene_actor: None,
                },
            ),
            ServerRoutineSource::Missing => {
                tracing::debug!(
                    target: "kuluu_render::scheduler_runtime",
                    key = %fourcc(key),
                    actor_id,
                    zone_id,
                    "server actor routine is in no searched resource"
                );
            }
        }
    }
    flush_active_scheduler_inserts(&mut pending_inserts, &mut q_scheds, &mut commands);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod server_routine_tests {
    use super::*;

    fn routines(names: &[&[u8; 4]]) -> HashMap<ffxi_dat::datid::DatId, Scheduler> {
        names
            .iter()
            .map(|&&name| {
                (
                    ffxi_dat::datid::DatId::from_name(&name),
                    Scheduler {
                        name,
                        stages: Vec::new(),
                    },
                )
            })
            .collect()
    }

    fn global(names: &[&[u8; 4]]) -> Vec<Scheduler> {
        names
            .iter()
            .map(|&&name| Scheduler {
                name,
                stages: Vec::new(),
            })
            .collect()
    }

    #[test]
    fn s2c_038_searches_the_actor_then_the_global_dat_and_never_the_zone() {
        let own = routines(&[b"idl0"]);
        let g = global(&[b"glob"]);
        let no_zone = || panic!("the zone resolver ran for s2c 0x038");
        let source = |actor, key: &[u8; 4]| server_routine_source(false, actor, &g, key, no_zone);
        assert_eq!(
            source(Some(&own), b"idl0"),
            ServerRoutineSource::ActorOrGlobal
        );
        assert_eq!(source(None, b"glob"), ServerRoutineSource::ActorOrGlobal);
        assert_eq!(source(Some(&own), b"kan1"), ServerRoutineSource::Missing);
    }

    #[test]
    fn s2c_039_searches_only_the_zone_file() {
        let own = routines(&[b"kan1"]);
        let g = global(&[b"kan1"]);
        assert_eq!(
            server_routine_source(true, Some(&own), &g, b"kan1", || Some(291)),
            ServerRoutineSource::ZoneFile(291)
        );
        assert_eq!(
            server_routine_source(true, Some(&own), &g, b"kan1", || None),
            ServerRoutineSource::Missing
        );
    }

    /// `kan1` exists only in the Dangruf Wadi zone model DAT (file 291). The reference finds
    /// it from an actor-form 0x039 and misses it from 0x038 on the blank geyser NPC.
    /// Self-skips without a real install.
    #[test]
    fn only_the_actor_form_0x039_starts_the_geyser_routine_from_the_zone_dat() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        const DANGRUF_WADI: u16 = 191;
        const GEYSER_NPC: u32 = 17_559_913;
        if ffxi_dat::scheduler::zone_scene_file_id(&root, DANGRUF_WADI, *b"kan1") != Some(291) {
            return;
        }
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.add_message::<CutsceneMotionDone>();
        app.init_resource::<Time>()
            .init_resource::<crate::snapshot::EventLog>()
            .init_resource::<crate::snapshot::SceneState>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<crate::entity_table::EntityTable>()
            .init_resource::<ActionDatCache>()
            .init_resource::<CutsceneCameraTasks>()
            .init_resource::<crate::camera::CameraMode>()
            .insert_resource(ActionDatRoot(Some(Arc::new(root))));
        let npc = app
            .world_mut()
            .spawn((
                Transform::default(),
                crate::components::WorldEntity {
                    id: GEYSER_NPC,
                    act_index: 0x169,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
            ))
            .id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(GEYSER_NPC, npc);
        app.add_systems(
            Update,
            (
                adopt_action_dat_root.run_if(resource_exists_and_changed::<ActionDatRoot>),
                (dispatch_server_actor_routines, poll_action_dat_tasks).chain(),
            )
                .chain(),
        );
        app.update();
        let started = |app: &App| {
            app.world()
                .get::<ActiveSchedulers>(npc)
                .is_some_and(|s| s.routines.iter().any(|r| &r.name == b"kan1"))
        };
        let send = |app: &mut App, zone_dat: bool| {
            app.world_mut()
                .resource_mut::<crate::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::ActorRoutineStarted {
                    actor_id: GEYSER_NPC,
                    target_id: GEYSER_NPC,
                    key: *b"kan1",
                    zone_id: DANGRUF_WADI,
                    zone_dat,
                });
        };
        // 0x038 never searches the zone DAT, so nothing is deferred to wait for.
        send(&mut app, false);
        for _ in 0..5 {
            app.update();
        }
        assert!(!started(&app), "0x038 started kan1 from the zone DAT");
        send(&mut app, true);
        // The zone DAT parses on the task pool, so update until it lands.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !started(&app) && std::time::Instant::now() < deadline {
            app.update();
        }
        assert!(started(&app), "kan1 did not start on the geyser NPC");
        let assets = app
            .world()
            .get::<ActionAssets>(npc)
            .expect("the zone DAT assets attach to the NPC");
        assert!(
            assets.zone_space_unattached,
            "zone DAT generators place in zone coordinates"
        );
    }
}
