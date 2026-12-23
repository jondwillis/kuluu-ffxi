//! Zone ambient routines. When the reference loads a zone model DAT, it starts each routine
//! that auto-starts ([`ffxi_dat::scheduler::RoutineActivation::auto_starts`]) once, with no
//! caster and no target. Each one restarts at the end of every pass until a StopRoutine stage
//! names it or the zone unloads (docs/zone-ambient-routine-autostart-research-20261206.md).
//! The Foret de Hennetiel sea (`nam1`..`nam4`) is one such set.
//!
//! Kuluu runs them on one host entity per zone. The host has a transform at the zone origin and
//! no world identity, so unattached generators keep their zone positions. Routines under
//! `weat/` are left out: the weather object owns them, and Kuluu does not run weather routines
//! yet.
//!
//! [`crate::zone_particles`] separately starts the zone's auto-run generators at load. That is
//! a generator flag, not a routine, so the two paths start different resources. Where an
//! auto-start routine starts an auto-run generator too, the host skips that stage, so the
//! generator runs once.

use super::*;

/// Starts the current zone's auto-start routines and stops them at zone change. Needs
/// [`SchedulerRuntimePlugin`], which owns the routine cache and the routine tick. The wasm
/// build has no routine cache, so there the plugin does nothing.
pub struct ZoneAmbientRoutinePlugin;

impl Plugin for ZoneAmbientRoutinePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<ZoneAmbientRoutines>().add_systems(
            Update,
            (
                sync_zone_ambient_routines
                    .after(poll_action_dat_tasks)
                    .before(tick_active_schedulers),
                stop_zone_ambient_routines
                    .after(tick_active_schedulers)
                    .before(crate::particle_sim::spawn_particle_generators),
            ),
        );
        #[cfg(target_arch = "wasm32")]
        let _ = app;
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// The entity that runs the current zone's auto-start routines.
#[derive(Component, Debug, Default)]
pub struct ZoneAmbientRoutineHost {
    /// The names of every routine in the zone DAT. A StopRoutine stage stops a host routine
    /// only when the routine that fired it is one of these.
    zone_routines: HashSet<[u8; 4]>,
}

#[cfg(not(target_arch = "wasm32"))]
/// Which zone DAT the host belongs to, and whether its parse is still awaited.
#[derive(Resource, Default)]
pub struct ZoneAmbientRoutines {
    file: Option<u32>,
    root: Option<Arc<ffxi_dat::DatRoot>>,
    awaiting: bool,
    host: Option<Entity>,
}

#[cfg(not(target_arch = "wasm32"))]
/// The auto-start routines of a zone model DAT outside `weat/`, each flattened as a search
/// from its own directory finds it. A name can repeat across directories, and each copy
/// starts. `assets` is the parse of the same DAT.
pub(super) fn zone_auto_start_routines(
    root: &ffxi_dat::chunk::ChunkNode<'_>,
    assets: &ActionAssets,
) -> Vec<ActiveScheduler> {
    let tree = RoutineTree::from_dir(root);
    let weather_dirs = weather_dirs(root);
    tree.auto_starts()
        .filter(|(dir, _)| !dir.contains(&crate::weather_particles::WEAT_DIR))
        .filter_map(|(dir, name)| ActiveScheduler::from_tree(&tree, dir, &name))
        .map(|mut routine| {
            skip_zone_static_generators(&mut routine, assets, &weather_dirs);
            routine
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
/// The names of the directories under the zone DAT's top-level `weat/` directory.
fn weather_dirs(root: &ffxi_dat::chunk::ChunkNode<'_>) -> HashSet<[u8; 4]> {
    fn collect(node: &ffxi_dat::chunk::ChunkNode<'_>, out: &mut HashSet<[u8; 4]>) {
        for child in node.children.iter().filter(|c| !c.children.is_empty()) {
            out.insert(child.chunk.name);
            collect(child, out);
        }
    }
    let mut out = HashSet::new();
    for weat in root
        .children
        .iter()
        .filter(|c| c.chunk.name == crate::weather_particles::WEAT_DIR)
    {
        out.insert(weat.chunk.name);
        collect(weat, &mut out);
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
/// Turns each Particle stage that starts an auto-run generator outside `weat/` into a stage
/// that does nothing. [`crate::zone_particles`] already runs every such generator from zone
/// load, so the routine would add a second copy. In game 30261102_0 only Foret de Hennetiel
/// `nam2` does this, with `sea0/hik1`. Whether the reference replaces the zone copy or runs
/// both is not observed yet; Kuluu keeps one copy.
fn skip_zone_static_generators(
    routine: &mut ActiveScheduler,
    assets: &ActionAssets,
    weather_dirs: &HashSet<[u8; 4]>,
) {
    for timed in &mut routine.stages {
        let stage = &mut timed.stage;
        let zone_static = stage.kind == StageKind::Particle
            && assets
                .particle_def_scoped(stage.local_dir, &stage.id)
                .is_some_and(|(dir, def)| def.auto_run && !weather_dirs.contains(&dir));
        if zone_static {
            stage.kind = StageKind::Unknown;
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Requests the zone DAT through [`ActionDatCache`] at zone change and spawns the host when the
/// parse lands. Waits for the global effect directory, because zone generators can link meshes
/// that ship there. The previous zone's host despawns at once, which ends its routines.
fn sync_zone_ambient_routines(
    scene_state: Res<kuluu_render_core::snapshot::SceneState>,
    global: Option<Res<GlobalEffectDir>>,
    mut cache: ResMut<ActionDatCache>,
    mut state: ResMut<ZoneAmbientRoutines>,
    mut commands: Commands,
) {
    let file = kuluu_render_core::snapshot::effective_zone_file_id(&scene_state.snapshot);
    let same_root = match (&state.root, &cache.root) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    if file != state.file || !same_root {
        if let Some(host) = state.host.take() {
            commands.entity(host).try_despawn();
        }
        state.file = file;
        state.root = cache.root.clone();
        state.awaiting = file.is_some() && cache.root.is_some();
    }
    let Some(file) = state.file.filter(|_| state.awaiting) else {
        return;
    };
    let Some(parsed) = cache.lru.get_and_promote(file) else {
        // Not requested yet, still in flight, or evicted before this system saw it.
        cache.request(file);
        return;
    };
    if global.is_none() {
        return;
    }
    state.awaiting = false;
    if parsed.auto_starts.is_empty() {
        return;
    }
    let routines = parsed
        .auto_starts
        .iter()
        .map(|routine| {
            routine
                .clone()
                .with_assets(Arc::clone(&parsed.assets))
                .looping()
        })
        .collect();
    let host = ZoneAmbientRoutineHost {
        zone_routines: parsed.schedulers.iter().map(|s| s.name).collect(),
    };
    state.host = Some(
        commands
            .spawn((
                Name::new("zone ambient routines"),
                Transform::default(),
                host,
                ActiveSchedulers::many(routines),
            ))
            .id(),
    );
}

#[cfg(not(target_arch = "wasm32"))]
/// Stage 0x5F stops every live instance of the routine it names, whoever runs it. So a zone
/// routine on another actor, such as a 0x039 `kil4`, also stops `nam4` on the host. The
/// reference resolves the name nearest-first from the stopper's directory. Kuluu stops each
/// host routine with that name instead.
fn stop_zone_ambient_routines(
    mut events: MessageReader<SchedulerStageEvent>,
    mut q_host: Query<(Entity, &ZoneAmbientRoutineHost, &mut ActiveSchedulers)>,
) {
    for ev in events.read() {
        if ev.stage.stage.kind != StageKind::StopRoutine {
            continue;
        }
        for (entity, host, mut scheds) in &mut q_host {
            // The host's own stop stages are handled by dispatch_routine_control_stages.
            if entity != ev.actor && host.zone_routines.contains(&ev.scheduler) {
                scheds.remove_routine_named(&ev.stage.stage.id);
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod zone_ambient_tests {
    use super::*;

    fn host_names(app: &mut App) -> Vec<[u8; 4]> {
        let mut q = app
            .world_mut()
            .query_filtered::<&ActiveSchedulers, With<ZoneAmbientRoutineHost>>();
        q.iter(app.world())
            .flat_map(|s| s.routine_names().collect::<Vec<_>>())
            .collect()
    }

    /// Foret de Hennetiel (zone 262, ROM9/0/9.DAT) auto-starts `nam1`..`nam4`, and not
    /// `kil1`..`kil4`. Each 700-frame sea pass restarts in place, and a 0x039 `kil4` on the
    /// player stops `nam4`. Self-skips without a real install.
    #[test]
    fn zone_262_sea_routines_start_at_load_repeat_and_stop_on_kil4() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        const FORET_DE_HENNETIEL: u16 = 262;
        const PLAYER: u32 = 0x0100_0001;
        let Some(file) = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(FORET_DE_HENNETIEL) else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<ActionDatCache>()
            .init_resource::<CutsceneCameraTasks>()
            .init_resource::<kuluu_render_core::view_camera::CameraMode>()
            .init_resource::<ZoneAmbientRoutines>()
            .insert_resource(GlobalEffectDir::default())
            .insert_resource(ActionDatRoot(Some(Arc::new(root))));
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .zone_id = Some(FORET_DE_HENNETIEL);
        let player = app
            .world_mut()
            .spawn((
                Transform::default(),
                kuluu_render_core::components::WorldEntity {
                    id: PLAYER,
                    act_index: 0x400,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
            ))
            .id();
        app.world_mut()
            .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
            .by_id
            .insert(PLAYER, player);
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .set_self_id(Some(PLAYER));
        app.add_systems(
            Update,
            (
                adopt_action_dat_root.run_if(resource_exists_and_changed::<ActionDatRoot>),
                dispatch_server_actor_routines,
                poll_action_dat_tasks,
                sync_zone_ambient_routines,
                tick_active_schedulers,
                dispatch_routine_control_stages,
                stop_zone_ambient_routines,
            )
                .chain(),
        );

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while host_names(&mut app).is_empty() && std::time::Instant::now() < deadline {
            app.update();
        }
        let mut started = host_names(&mut app);
        started.sort();
        assert_eq!(started, [*b"nam1", *b"nam2", *b"nam3", *b"nam4"]);
        let mut q = app
            .world_mut()
            .query_filtered::<&ActiveSchedulers, With<ZoneAmbientRoutineHost>>();
        let hik1_starts = q
            .iter(app.world())
            .flat_map(|s| &s.routines)
            .flat_map(|r| &r.stages)
            .filter(|t| t.stage.kind == StageKind::Particle && t.stage.id == *b"hik1")
            .count();
        assert_eq!(
            hik1_starts, 0,
            "zone_particles runs the auto-run sea0/hik1 already"
        );
        assert!(app
            .world()
            .resource::<ZoneAmbientRoutines>()
            .file
            .is_some_and(|f| f == file));

        // One routine frame per update: 1400 frames cover two full 700-frame passes.
        let frame = std::time::Duration::from_secs_f32(1.0 / ROUTINE_FPS);
        let mut instances: HashMap<[u8; 4], HashSet<u64>> = HashMap::new();
        for _ in 0..1402 {
            app.world_mut().resource_mut::<Time>().advance_by(frame);
            app.update();
            let mut q = app
                .world_mut()
                .query_filtered::<&ActiveSchedulers, With<ZoneAmbientRoutineHost>>();
            for scheds in q.iter(app.world()) {
                for r in &scheds.routines {
                    instances.entry(r.name).or_default().insert(r.instance);
                }
            }
        }
        for n in b'1'..=b'4' {
            let name = [b'n', b'a', b'm', n];
            assert_eq!(
                instances.get(&name).map_or(0, HashSet::len),
                3,
                "nam{} ran its first pass and restarted twice",
                n as char
            );
        }

        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ZoneRoutineStarted {
                key: *b"kil4",
                zone_id: FORET_DE_HENNETIEL,
            });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while host_names(&mut app).contains(b"nam4") && std::time::Instant::now() < deadline {
            app.world_mut().resource_mut::<Time>().advance_by(frame);
            app.update();
        }
        let mut left = host_names(&mut app);
        left.sort();
        assert_eq!(left, [*b"nam1", *b"nam2", *b"nam3"], "kil4 stops nam4 only");

        // A zone change releases the host and every routine on it.
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .zone_id = None;
        app.update();
        assert!(host_names(&mut app).is_empty());
    }
}
