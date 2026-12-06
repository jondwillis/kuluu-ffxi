//! Server-started routines: s2c 0x039 MAPSCHEDULOR with no actor starts on the local
//! player (docs/s2c-039-mapschedulor-spec-20261206.md). s2c 0x038 SCHEDULOR names a routine for an actor and a
//! target (docs/s2c-038-schedulor-spec-20261205.md). The reference starts it through the
//! caster model's routine search: the actor's own routines first, then wider resources that
//! include the zone model DAT. The Dangruf Wadi geysers (`kan1`..`kan3`) live only there.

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
/// Where a server-started routine comes from, in the reference search order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ServerRoutineSource {
    /// The actor's own model routines hold the name.
    Actor,
    /// The file that holds the name, from the zone scene resolver.
    ZoneFile(u32),
    /// No searched resource holds the name. The reference searches the global system
    /// DAT 0 last; Kuluu does not search it yet.
    Missing,
}

#[cfg(not(target_arch = "wasm32"))]
/// Look in the actor's own routines first. `zone_file` runs only on a miss, because the
/// resolver can read large zone DATs.
fn server_routine_source(
    actor_routines: Option<&HashMap<ffxi_dat::datid::DatId, Scheduler>>,
    key: &[u8; 4],
    zone_file: impl FnOnce() -> Option<u32>,
) -> ServerRoutineSource {
    if actor_routines.is_some_and(|r| r.contains_key(&ffxi_dat::datid::DatId::from_name(key))) {
        return ServerRoutineSource::Actor;
    }
    zone_file().map_or(ServerRoutineSource::Missing, ServerRoutineSource::ZoneFile)
}

#[cfg(not(target_arch = "wasm32"))]
/// Starts each server-named routine on its actor, aimed at its target. The reference drops
/// the packet unless both actors exist, so an untracked actor or target starts nothing.
/// The actor state-bit and global-flag gates are not implemented.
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
        let (actor_id, target_id, key, zone_id) = match *ev {
            kuluu_snapshot::ViewerEvent::ActorRoutineStarted {
                actor_id,
                target_id,
                key,
                zone_id,
            } => (actor_id, target_id, key, zone_id),
            // A zone routine names no actor; the local player hosts it.
            kuluu_snapshot::ViewerEvent::ZoneRoutineStarted { key, zone_id } => {
                let Some(self_id) = table.self_id() else {
                    continue;
                };
                (self_id, self_id, key, zone_id)
            }
            _ => continue,
        };
        let (Some(&actor_entity), Some(&target_entity)) =
            (tracked.by_id.get(&actor_id), tracked.by_id.get(&target_id))
        else {
            continue;
        };
        let actor_routines = actor_render_routines(actor_entity, &q_children, &q_render);
        let source = server_routine_source(actor_routines, &key, || {
            cache
                .root
                .as_ref()
                .and_then(|root| ffxi_dat::scheduler::zone_scene_file_id(root, zone_id, key))
        });
        match source {
            ServerRoutineSource::Actor => {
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
                    "server actor routine is in no resource"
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

    #[test]
    fn the_actor_routine_wins_and_skips_the_zone_resolver() {
        let own = routines(&[b"kan1"]);
        let source = server_routine_source(Some(&own), b"kan1", || {
            panic!("the zone resolver ran for an actor routine")
        });
        assert_eq!(source, ServerRoutineSource::Actor);
    }

    #[test]
    fn a_miss_on_the_actor_falls_back_to_the_zone_file() {
        let own = routines(&[b"idl0"]);
        assert_eq!(
            server_routine_source(Some(&own), b"kan1", || Some(291)),
            ServerRoutineSource::ZoneFile(291)
        );
        assert_eq!(
            server_routine_source(None, b"kan1", || Some(291)),
            ServerRoutineSource::ZoneFile(291)
        );
        assert_eq!(
            server_routine_source(None, b"kan1", || None),
            ServerRoutineSource::Missing
        );
    }

    /// The Dangruf Wadi geyser trigger (`!exec GetNPCByID(17559913):entityAnimationPacket('kan1')`)
    /// starts `kan1` on the blank geyser NPC out of the zone model DAT (file 291).
    /// Self-skips without a real install.
    #[test]
    fn the_kan1_packet_starts_the_geyser_routine_from_the_zone_dat() {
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
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ActorRoutineStarted {
                actor_id: GEYSER_NPC,
                target_id: GEYSER_NPC,
                key: *b"kan1",
                zone_id: DANGRUF_WADI,
            });
        let started = |app: &App| {
            app.world()
                .get::<ActiveSchedulers>(npc)
                .is_some_and(|s| s.routines.iter().any(|r| &r.name == b"kan1"))
        };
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
