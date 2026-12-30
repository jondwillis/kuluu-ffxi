//! Zone ambient routines. When the reference loads a zone model DAT, it starts each routine
//! that auto-starts ([`ffxi_dat::scheduler::RoutineActivation::auto_starts`]) once, with no
//! caster and no target. Each one repeats until a StopRoutine stage names it or the zone
//! unloads (docs/zone-ambient-routine-autostart-research-20261206.md). Most restart at the end
//! of every pass; one with a clock gate starts a pass at set times of the Vana'diel day.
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
//!
//! The host also runs each s2c 0x039 routine that names no actor. Every trigger adds one more
//! instance, which loops when the routine does.

use super::*;

/// Starts the current zone's auto-start and actorless 0x039 routines and stops them at zone
/// change. Needs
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
                start_zone_triggered_routines
                    .after(sync_zone_ambient_routines)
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
/// The entity that runs the current zone's auto-start and actorless 0x039 routines.
#[derive(Component, Debug, Default)]
#[require(crate::particle_sim::ZoneRoutineOwner)]
pub struct ZoneAmbientRoutineHost {
    /// The names of every routine in the DATs the host runs. A StopRoutine stage stops a host
    /// routine only when the routine that fired it is one of these.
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
    /// The actorless 0x039 routines whose DAT has not parsed yet: file id and name.
    triggered: Vec<(u32, [u8; 4])>,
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
    routine.for_each_stage_mut(|timed| {
        let stage = &mut timed.stage;
        let zone_static = stage.kind == StageKind::Particle
            && assets
                .particle_def_scoped(stage.local_dir, &stage.id)
                .is_some_and(|(dir, def)| def.auto_run && !weather_dirs.contains(&dir));
        if zone_static {
            stage.kind = StageKind::Unknown;
        }
    });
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
        state.triggered.clear();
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
    state.host = Some(spawn_zone_host(
        &mut commands,
        host,
        ActiveSchedulers::many(routines),
    ));
}

#[cfg(not(target_arch = "wasm32"))]
fn spawn_zone_host(
    commands: &mut Commands,
    host: ZoneAmbientRoutineHost,
    routines: ActiveSchedulers,
) -> Entity {
    commands
        .spawn((
            Name::new("zone ambient routines"),
            Transform::default(),
            host,
            routines,
        ))
        .id()
}

#[cfg(not(target_arch = "wasm32"))]
/// Starts each s2c 0x039 routine that names no actor on the zone host, once per trigger. The
/// zone's own host goes in first, so a trigger waits for the zone DAT parse.
fn start_zone_triggered_routines(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    global: Option<Res<GlobalEffectDir>>,
    mut cache: ResMut<ActionDatCache>,
    mut state: ResMut<ZoneAmbientRoutines>,
    mut commands: Commands,
    mut last_seen: Local<u64>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    for ev in events.recent.iter().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::ZoneRoutineStarted { key, zone_id } = *ev else {
            continue;
        };
        let file = cache
            .root
            .as_ref()
            .and_then(|root| ffxi_dat::scheduler::zone_scene_file_id(root, zone_id, key));
        if let Some(file) = file {
            state.triggered.push((file, key));
        }
    }
    let Some(global) = global else {
        return;
    };
    if state.awaiting {
        return;
    }
    for (file, key) in std::mem::take(&mut state.triggered) {
        let Some(parsed) = cache.lru.get_and_promote(file) else {
            cache.request(file);
            state.triggered.push((file, key));
            continue;
        };
        let lookup = RoutineLookup::new()
            .with_dat(&parsed.schedulers)
            .with_dat(&global.schedulers);
        let Some(routine) =
            ActiveScheduler::from_routine_with_caster(&lookup, &RoutineLookup::new(), &key)
        else {
            continue;
        };
        let mut routine = routine.with_assets(Arc::clone(&parsed.assets));
        if parsed.looping_routines.contains(&key) {
            routine = routine.looping();
        }
        let names: HashSet<[u8; 4]> = parsed.schedulers.iter().map(|s| s.name).collect();
        let host = *state.host.get_or_insert_with(|| {
            spawn_zone_host(
                &mut commands,
                ZoneAmbientRoutineHost::default(),
                ActiveSchedulers::default(),
            )
        });
        commands
            .entity(host)
            .entry::<ZoneAmbientRoutineHost>()
            .and_modify(move |mut host| host.zone_routines.extend(names));
        enqueue_routine(&mut commands, host, routine);
    }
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
    /// `kil1`..`kil4`. Each 700-frame sea pass restarts in place, 702 frames after it began. Each actorless 0x039 `nam4`
    /// adds one looping instance, and a 0x039 `kil4` stops them all. Dangruf Wadi's `kan1`
    /// runs on a host the same way. Self-skips without a real install.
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
                start_zone_triggered_routines,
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

        // One routine frame per update: a 700-frame pass restarts after 702 frames.
        let frame = std::time::Duration::from_secs_f32(1.0 / ROUTINE_FPS);
        let mut instances: HashMap<[u8; 4], HashSet<u64>> = HashMap::new();
        for _ in 0..1410 {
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

        let trigger = |app: &mut App, key: &[u8; 4], zone_id: u16| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::ZoneRoutineStarted { key: *key, zone_id });
        };
        let count =
            |app: &mut App, name: &[u8; 4]| host_names(app).iter().filter(|n| *n == name).count();
        let until = |app: &mut App, done: &dyn Fn(&mut App) -> bool| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while !done(app) && std::time::Instant::now() < deadline {
                app.world_mut().resource_mut::<Time>().advance_by(frame);
                app.update();
            }
        };
        for want in [2, 3] {
            trigger(&mut app, b"nam4", FORET_DE_HENNETIEL);
            until(&mut app, &|app| count(app, b"nam4") == want);
            assert_eq!(count(&mut app, b"nam4"), want, "each trigger adds one");
        }
        for _ in 0..1410 {
            app.world_mut().resource_mut::<Time>().advance_by(frame);
            app.update();
        }
        assert_eq!(count(&mut app, b"nam4"), 3, "triggered instances loop");

        trigger(&mut app, b"kil4", FORET_DE_HENNETIEL);
        until(&mut app, &|app| count(app, b"nam4") == 0);
        assert_eq!(count(&mut app, b"nam4"), 0, "kil4 stops every nam4");
        assert_eq!(count(&mut app, b"kil4"), 1);
        for _ in 0..1410 {
            app.world_mut().resource_mut::<Time>().advance_by(frame);
            app.update();
        }
        let mut left = host_names(&mut app);
        left.sort();
        assert_eq!(left, [*b"nam1", *b"nam2", *b"nam3"], "kil4 runs once");

        // A zone with no auto-start routine of this name still hosts a triggered one.
        const DANGRUF_WADI: u16 = 191;
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .zone_id = Some(DANGRUF_WADI);
        app.update();
        assert!(host_names(&mut app).is_empty());
        trigger(&mut app, b"kan1", DANGRUF_WADI);
        until(&mut app, &|app| count(app, b"kan1") == 1);
        assert_eq!(count(&mut app, b"kan1"), 1);

        // A zone change releases the host and every routine on it.
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .zone_id = None;
        app.update();
        assert!(host_names(&mut app).is_empty());
    }

    /// The Mount Zhayolm crater smoke (zone 61, ROM4/0/14.DAT `f_ma/effe/krav`) starts from
    /// `tim1` at midnight and `tim3` at noon, and from nothing at zone load. Self-skips without
    /// a real install.
    #[test]
    fn zone_61_crater_smoke_waits_behind_its_clock_gates() {
        const MOUNT_ZHAYOLM: u16 = 61;
        const SMOKE_SHEET: [u8; 4] = *b"bks1";
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(file) = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(MOUNT_ZHAYOLM) else {
            return;
        };
        let parsed = load_action_dat(Some(Arc::new(root)), file);
        if parsed.schedulers.is_empty() {
            return;
        }
        let starts_smoke = |t: &ffxi_dat::scheduler::TimedStage| {
            t.stage.kind == StageKind::Particle && t.stage.id == SMOKE_SHEET
        };
        for name in [*b"tim1", *b"tim3"] {
            let mut routine = parsed
                .auto_starts
                .iter()
                .find(|r| r.name == name)
                .expect("the crater routine starts at load")
                .clone();
            assert!(routine.holds_clock_gate());
            assert!(!routine.stages.iter().any(starts_smoke));
            let mut held = 0;
            routine.for_each_stage_mut(|t| held += usize::from(starts_smoke(t)));
            assert_eq!(held, 1, "one opening starts one smoke sheet");
        }
    }
}
