#![cfg(not(target_arch = "wasm32"))]

use std::collections::HashSet;
use std::sync::Arc;
use std::task::Poll;

use bevy::prelude::*;
use ffxi_dat::particle_gen::{DistortionGeneratorDef, ParticleGeneratorDef};
use ffxi_dat::ChunkKind;
use kuluu_snapshot::Vec3 as WireVec3;

use crate::particle_sim::{
    project_zone_haze_fields, spawn_bound_zone_particle_generator, spawn_zone_haze_generator,
    ParticleSimulator, ZoneGeneratorOptions, TOD_ALPHA_CHANNEL,
};
use crate::scheduler_runtime::{ActionAssets, GlobalEffectDir};
use kuluu_render_actors::scene::mzb_to_bevy;
use kuluu_render_core::dat_root::SharedDatRoot;
use kuluu_render_core::snapshot::{effective_zone_file_id, SceneState};
use kuluu_render_gfx::mesh_link::{link_zone_mesh_at, ResourceScopes};
use kuluu_render_gfx::sub_area_activation::SubAreaActivation;
use kuluu_render_gfx::zone_dat::{
    require_zone_dats, MainThreadWork, ZoneDat, ZoneDatJob, ZoneDatSet, ZoneDats,
};

#[derive(Resource, Default)]
pub struct ZoneParticles {
    /// The zone DAT the entities belong to, whether or not they are built yet.
    zone: Option<Option<u32>>,
    loaded: Option<(Option<u32>, bool)>,
    entities: Vec<Entity>,
    job: ZoneDatJob<u32, ZoneParticleDefs>,
    interior: InteriorParticles,
}

/// The static generators of the sub-area interior that is swapped in. The interior DAT is a
/// second zone block with its own effect directories (docs/charts/world-render-sub-area-interior.md).
#[derive(Default)]
struct InteriorParticles {
    /// The (zone, interior) files the entities belong to, whether or not they are built yet.
    files: Option<(u32, u32)>,
    loaded_with_global: Option<bool>,
    entities: Vec<Entity>,
    job: ZoneDatJob<u32, Option<(Arc<ZoneDat>, ZoneParticleDefs)>>,
}

/// What the zone's static generators take from its DAT, parsed in a job.
struct ZoneParticleDefs {
    assets: Arc<ActionAssets>,
    statics: Vec<ZoneStaticDef>,
    haze: Vec<ZoneHazeDef>,
}

impl ZoneParticleDefs {
    fn read(dat: &ZoneDat) -> Self {
        Self {
            assets: dat.whole_assets(),
            statics: zone_static_defs(dat.bytes()),
            haze: zone_haze_defs(dat.bytes()),
        }
    }
}

// research/XIClient/src/XIClient/source/World/Zone/XiZone.cpp InitWeather;
// research/XIClient/src/XIClient/source/World/Generator/CYyGenerator.cpp CYyGenerator.
pub(crate) fn is_zone_static(def: &ParticleGeneratorDef) -> bool {
    def.auto_run
}

pub(crate) struct ZoneStaticDef {
    pub directory: [u8; 4],
    pub name: [u8; 4],
    pub def: ParticleGeneratorDef,
    // The chunk's byte offset in the zone DAT: the element_sort.rs tie-break.
    pub dat_offset: usize,
}

/// Calls `visit` with (directory, name, data, offset) for every generator chunk of a zone DAT,
/// outside the `weat/` subtree. Weather owns that subtree (`weather_particles`).
fn for_each_zone_generator(bytes: &[u8], mut visit: impl FnMut([u8; 4], [u8; 4], &[u8], usize)) {
    fn walk(
        node: &ffxi_dat::chunk::ChunkNode<'_>,
        visit: &mut dyn FnMut([u8; 4], [u8; 4], &[u8], usize),
    ) {
        for child in &node.children {
            let c = &child.chunk;
            if !child.children.is_empty() || c.kind == ChunkKind::Rmp as u8 {
                if c.name != crate::weather_particles::WEAT_DIR {
                    walk(child, visit);
                }
                continue;
            }
            if ChunkKind::from_u8(c.kind) == Some(ChunkKind::Generator) {
                visit(node.chunk.name, c.name, c.data, c.offset);
            }
        }
    }
    walk(&ffxi_dat::chunk::walk_tree(bytes), &mut visit);
}

/// Every static generator chunk runs, including a chunk that repeats an earlier one byte for
/// byte. West Ronfaure (file 200) authors its effe/fir1 and effe/fir2 campfire subtrees twice,
/// and the reference holds two generator nodes for each id there (fir5, fid1, fir3, fke1, fir1
/// under both directories; miz1 ikm1 to ikm2 and ike1 to ike3 the same). La Theine's wata pairs
/// differ in the word at +0x50 and also run twice
/// (docs/effects-particle-paired-observations-survey-131d-w6-20261205.json block L).
fn zone_static_defs(bytes: &[u8]) -> Vec<ZoneStaticDef> {
    let mut out = Vec::new();
    for_each_zone_generator(bytes, |directory, name, data, dat_offset| {
        let Ok(Some(def)) = ParticleGeneratorDef::parse_reporting(data, &mut |_, _, _| {}) else {
            return;
        };
        if is_zone_static(&def) {
            out.push(ZoneStaticDef {
                directory,
                name,
                def,
                dat_offset,
            });
        }
    });
    out
}

/// An auto-run zone 0x22 generator that Kuluu starts: heat haze over a fire.
pub(crate) struct ZoneHazeDef {
    pub directory: [u8; 4],
    pub name: [u8; 4],
    pub def: DistortionGeneratorDef,
}

/// Kuluu starts an auto-run 0x22 zone generator only when a time-of-day track drives its alpha.
///
/// West Ronfaure's bonfire and lamp haze (mode/ligh/taki and s_li `dis*`) carries such a track.
/// The reference draws it at night (paired trial w34, `docs/distortion-river-paired-observations-20261202.json`).
/// The always-on gate brazier haze (effe/fir1 and fir2 `fid1`) carries none. On the same build
/// the reference draws no 0x22 copy for it by day, for a reason not yet found
/// (`docs/screen-distortion-research-20261202.md`, open question 4). Starting it would add a
/// patch the reference does not draw, so it stays out until that reason is known.
fn is_zone_haze(def: &DistortionGeneratorDef) -> bool {
    def.auto_run
        && def.generator_view.tod_color_driven[TOD_ALPHA_CHANNEL]
        && def.generator_view.tod_color_tracks[TOD_ALPHA_CHANNEL].is_some()
}

/// The zone's started 0x22 generators, with exact repeats collapsed as in [`zone_static_defs`].
pub(crate) fn zone_haze_defs(bytes: &[u8]) -> Vec<ZoneHazeDef> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for_each_zone_generator(bytes, |directory, name, data, _| {
        let Ok(Some(def)) = DistortionGeneratorDef::parse(data) else {
            return;
        };
        if is_zone_haze(&def) && seen.insert((name, def.base_position.map(f32::to_bits))) {
            out.push(ZoneHazeDef {
                directory,
                name,
                def,
            });
        }
    });
    out
}

/// Starts the zone's haze generators beside its other zone generators, with the same lifetime.
fn spawn_zone_haze(
    defs: Vec<ZoneHazeDef>,
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    meshes: &mut Assets<Mesh>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) -> Vec<Entity> {
    defs.into_iter()
        .map(
            |ZoneHazeDef {
                 directory,
                 name,
                 def,
             }| {
                let bp = def.base_position;
                let origin = mzb_to_bevy(WireVec3 {
                    x: bp[0],
                    y: bp[1],
                    z: bp[2],
                });
                let opts = ZoneGeneratorOptions {
                    directory,
                    name: Some(name),
                    ..Default::default()
                };
                spawn_zone_haze_generator(&def, assets, global, origin, opts, meshes, sim, commands)
            },
        )
        .collect()
}

/// Spawns the zone's static particle generators. The load key carries the global
/// effect dir's arrival (it loads off-thread): a set built before it lands is
/// missing every generator whose mesh ships there (the campfire flame sheet
/// syst/effe/hi12 among them) and has to be rebuilt once. The first set stays
/// until the second is ready. Camera-relative
/// generators start at the origin as a placeholder; track_zone_particles
/// rewrites them from the camera before the first mesh rebuild.
fn sync_zone_particles(
    scene_state: Res<SceneState>,
    global: Option<Res<GlobalEffectDir>>,
    mut store: ResMut<ZoneParticles>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<crate::ffxi_particle_material::FfxiParticleMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut sim: ResMut<ParticleSimulator>,
    mut commands: Commands,
    dats: Res<ZoneDats>,
) {
    let file_id = effective_zone_file_id(&scene_state.snapshot);
    // OnExit(InGame) does not fire on a zone warp, so despawn the previous zone's
    // generator entities explicitly here; the simulator self-reaps the dangling
    // LiveGenerators once their mesh entity is gone (sync_particle_meshes).
    if store.zone != Some(file_id) {
        store.zone = Some(file_id);
        store.loaded = None;
        store.job.cancel();
        for e in store.entities.drain(..) {
            commands.entity(e).try_despawn();
        }
    }
    let key = (file_id, global.is_some());
    if store.loaded == Some(key) {
        return;
    }
    let Poll::Ready(dat) = dats.poll(file_id) else {
        return;
    };
    let Some(dat) = dat else {
        store.loaded = Some(key);
        return;
    };
    let file_id = dat.file_id();
    let source = Arc::clone(&dat);
    let work = move || ZoneParticleDefs::read(&source);
    let Some(defs) = store.job.poll(&dats, "zone_particles", file_id, work) else {
        return;
    };
    let _work = MainThreadWork::start("zone_particles", Some(file_id));
    store.loaded = Some(key);
    for e in store.entities.drain(..) {
        commands.entity(e).try_despawn();
    }
    store.entities = spawn_static_set(
        &dat,
        defs,
        global.as_deref(),
        &mut meshes,
        &mut mats,
        &mut images,
        &mut sim,
        &mut commands,
    );
}

/// Starts the generators of the active sub-area interior and drops them when it leaves. The
/// interior is not the current zone's DAT, so its job reads the file itself.
fn sync_interior_particles(
    scene_state: Res<SceneState>,
    activation: Option<Res<SubAreaActivation>>,
    dat_root: Option<Res<SharedDatRoot>>,
    global: Option<Res<GlobalEffectDir>>,
    mut store: ResMut<ZoneParticles>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<crate::ffxi_particle_material::FfxiParticleMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut sim: ResMut<ParticleSimulator>,
    mut commands: Commands,
    dats: Res<ZoneDats>,
) {
    let interior = activation.and_then(|a| a.active());
    let files = effective_zone_file_id(&scene_state.snapshot)
        .zip(interior.map(ffxi_dat::sub_area::sub_area_file_id));
    let store = &mut store.interior;
    if store.files != files {
        store.files = files;
        store.loaded_with_global = None;
        store.job.cancel();
        for e in store.entities.drain(..) {
            commands.entity(e).try_despawn();
        }
    }
    let Some((_, file_id)) = files else {
        return;
    };
    if store.loaded_with_global == Some(global.is_some()) {
        return;
    }
    let Some(root) = dat_root.and_then(|root| root.0.clone()) else {
        return;
    };
    let work = move || {
        let location = root.resolve(file_id).ok()?;
        let bytes = std::fs::read(location.path_under(&root)).ok()?;
        let dat = Arc::new(ZoneDat::new(file_id, bytes));
        let defs = ZoneParticleDefs::read(&dat);
        Some((dat, defs))
    };
    let Some(read) = store.job.poll(&dats, "interior_particles", file_id, work) else {
        return;
    };
    let _work = MainThreadWork::start("interior_particles", Some(file_id));
    store.loaded_with_global = Some(global.is_some());
    for e in store.entities.drain(..) {
        commands.entity(e).try_despawn();
    }
    let Some((dat, defs)) = read else {
        warn!(
            file_id,
            "sub-area interior DAT unreadable; no interior particles"
        );
        return;
    };
    store.entities = spawn_static_set(
        &dat,
        defs,
        global.as_deref(),
        &mut meshes,
        &mut mats,
        &mut images,
        &mut sim,
        &mut commands,
    );
}

/// Spawns the static and haze generators of one zone block.
fn spawn_static_set(
    dat: &ZoneDat,
    ZoneParticleDefs {
        assets,
        statics,
        haze,
    }: ZoneParticleDefs,
    global: Option<&GlobalEffectDir>,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<crate::ffxi_particle_material::FfxiParticleMaterial>,
    images: &mut Assets<Image>,
    sim: &mut ParticleSimulator,
    commands: &mut Commands,
) -> Vec<Entity> {
    let file_id = dat.file_id();
    let mut entities = Vec::new();
    let tree = dat.tree();
    let scopes = ResourceScopes {
        local: tree,
        global: global.and_then(|g| g.resource_tree.as_deref()),
    };
    let global = global.map(|g| &g.assets);
    let mut spawned = 0usize;
    let mut unresolved: Vec<String> = Vec::new();
    for ZoneStaticDef {
        directory,
        name,
        def,
        dat_offset,
    } in statics
    {
        let bp = def.base_position;
        let origin = if def.camera_relative {
            Vec3::ZERO
        } else {
            mzb_to_bevy(WireVec3 {
                x: bp[0],
                y: bp[1],
                z: bp[2],
            })
        };
        let opts = ZoneGeneratorOptions {
            directory,
            camera_relative: def.camera_relative,
            dat_offset,
            name: Some(name),
            ..Default::default()
        };
        let mesh = link_zone_mesh_at(&scopes, dat_offset, &def, &assets, global);
        debug!(
            "zone_particles: DAT {file_id} {} '{}' -> {}",
            tree.node_at_offset(dat_offset).map_or_else(
                || String::from_utf8_lossy(&name).into_owned(),
                |n| tree.path(n)
            ),
            String::from_utf8_lossy(&def.mesh_id),
            mesh.describe(),
        );
        let entity = spawn_bound_zone_particle_generator(
            def, &mesh, &assets, global, origin, opts, meshes, mats, images, sim, commands,
        );
        match entity {
            Some(e) => {
                entities.push(e);
                spawned += 1;
            }
            None => unresolved.push(format!(
                "{}<{}>",
                String::from_utf8_lossy(&name).trim_end(),
                String::from_utf8_lossy(&def.mesh_id).trim_end()
            )),
        }
    }

    let haze = spawn_zone_haze(haze, &assets, global, meshes, sim, commands);
    let hazes = haze.len();
    entities.extend(haze);

    info!(
        "zone_particles: DAT {file_id} → {spawned} zone-static particle generator(s), {hazes} haze generator(s), {} without a resolvable mesh{}{}",
        unresolved.len(),
        if global.is_none() {
            " (global effect dir not loaded yet)"
        } else {
            ""
        },
        if unresolved.is_empty() {
            String::new()
        } else {
            format!(": {}", unresolved.join(" "))
        },
    );
    entities
}

/// Runs before particle_sim::sync_particle_meshes: the simulator bakes each
/// generator's world positions into its mesh, so the camera-relative origins
/// have to land first.
fn track_zone_particles(
    cam: Query<&GlobalTransform, With<kuluu_render_gfx::weather::ZoneViewCamera>>,
    mut sim: ResMut<ParticleSimulator>,
) {
    let Some(cam) = cam.iter().next() else {
        return;
    };
    sim.set_camera_relative_origins(cam.translation(), cam.rotation());
}

pub struct ZoneParticlesPlugin;

impl Plugin for ZoneParticlesPlugin {
    fn build(&self, app: &mut App) {
        require_zone_dats(app);
        app.init_resource::<ZoneParticles>().add_systems(
            Update,
            (
                (
                    sync_zone_particles,
                    sync_interior_particles,
                    track_zone_particles,
                )
                    .chain()
                    .after(ZoneDatSet)
                    .before(crate::particle_sim::sync_particle_meshes),
                project_zone_haze_fields.after(crate::particle_sim::sync_particle_meshes),
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scheduler_runtime::{parse_action_bytes, GLOBAL_EFFECT_DIR_FILE_ID};
    use crate::weather_particles::tests::weat_generator_names;
    use ffxi_dat::particle_gen::ParticleMeshKind;
    use kuluu_render_core::test_support::zone_dat;

    #[test]
    fn the_generators_load_once_when_the_zone_dat_lands_late() {
        use kuluu_render_gfx::zone_dat::{app_awaiting_a_dat, land_empty_dat};
        let mut app = app_awaiting_a_dat();
        app.init_resource::<ZoneParticles>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<crate::ffxi_particle_material::FfxiParticleMaterial>>()
            .init_resource::<ParticleSimulator>()
            .add_systems(Update, sync_zone_particles);
        app.update();
        let loaded = |app: &App| app.world().resource::<ZoneParticles>().loaded;
        assert_eq!(loaded(&app), None);
        let file_id = land_empty_dat(&mut app);
        assert_eq!(loaded(&app), Some((Some(file_id), false)));
        app.update();
        let store = app.world().resource::<ZoneParticles>();
        assert_eq!(store.zone, Some(Some(file_id)));
    }

    /// The lanterns of the ferry docked at Selbina are generators of the sub-area interior
    /// that holds that ferry, not of the ship file or the zone file.
    #[test]
    fn real_dat_selbina_ferry_interior_starts_its_lamps_and_leaving_drops_them() {
        const SELBINA_ZONE: u16 = 248;
        const FERRY_SUB_AREA: u32 = 485;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let interior_file = ffxi_dat::sub_area::sub_area_file_id(FERRY_SUB_AREA);
        let location = root.resolve(interior_file).unwrap();
        let bytes = std::fs::read(location.path_under(&root)).unwrap();
        let mut lamps = names(&zone_static_defs(&bytes));
        lamps.sort_unstable();
        assert_eq!(lamps, ["lt01", "lt02", "lt03", "lt04"]);

        bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let mut scene = SceneState::default();
        scene.snapshot.event_scene_zone = Some(SELBINA_ZONE);
        let mut activation = SubAreaActivation::default();
        activation.set_active_for_test(Some(FERRY_SUB_AREA));
        let mut app = App::new();
        app.insert_resource(scene)
            .insert_resource(activation)
            .insert_resource(SharedDatRoot(Some(Arc::new(root))))
            .init_resource::<ZoneDats>()
            .init_resource::<ZoneParticles>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<crate::ffxi_particle_material::FfxiParticleMaterial>>()
            .init_resource::<ParticleSimulator>()
            .add_systems(Update, sync_interior_particles);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while app
            .world()
            .resource::<ZoneParticles>()
            .interior
            .entities
            .len()
            != lamps.len()
        {
            app.update();
            assert!(
                std::time::Instant::now() < deadline,
                "the interior lamps did not start"
            );
            std::thread::yield_now();
        }

        app.world_mut()
            .resource_mut::<SubAreaActivation>()
            .set_active_for_test(None);
        app.update();
        assert!(app
            .world()
            .resource::<ZoneParticles>()
            .interior
            .entities
            .is_empty());
    }

    const BATALLIA_DOWNS_ZONE_DAT: u32 = 197;
    const SELBINA_ZONE_DAT: u32 = 348;
    const PORT_WINDURST_ZONE: u16 = 240;

    fn names(defs: &[ZoneStaticDef]) -> Vec<String> {
        defs.iter()
            .map(|d| String::from_utf8_lossy(&d.name).trim_end().to_string())
            .collect()
    }

    #[test]
    fn zone_static_is_every_auto_run_generator() {
        let base = ParticleGeneratorDef {
            auto_run: true,
            max_life_frames: 60.0,
            ..Default::default()
        };
        assert!(
            is_zone_static(&base),
            "unplaced, unnamed, meshless: still runs"
        );
        assert!(
            !is_zone_static(&ParticleGeneratorDef {
                auto_run: false,
                ..base
            }),
            "manual-run generator excluded"
        );
        assert!(
            is_zone_static(&ParticleGeneratorDef {
                max_life_frames: 0.0,
                ..base
            }),
            "persistent singleton runs unless another renderer owns it"
        );
    }

    #[test]
    fn real_dat_morimar_water_null_generator_is_a_zone_static() {
        const ZONE_265_FILE: u32 = 83900;
        let Some(bytes) = zone_dat(ZONE_265_FILE) else {
            return;
        };
        let defs = zone_static_defs(&bytes);
        let abw0 = defs.iter().find(|d| d.name == *b"abw0").expect("abw0 runs");
        assert_eq!(abw0.def.mesh_kind, ParticleMeshKind::Null);
        assert_eq!(abw0.def.child_generator, Some(*b"xawa"));
    }

    /// The reference holds one live gr00 element in zone 273 at every camera pose.
    #[test]
    fn real_dat_zone_273_ring_generator_is_a_zone_static() {
        const ZONE_273_FILE: u32 = 83908;
        let Some(bytes) = zone_dat(ZONE_273_FILE) else {
            return;
        };
        let defs = zone_static_defs(&bytes);
        let gr00 = defs.iter().find(|d| d.name == *b"gr00").expect("gr00 runs");
        assert_eq!(gr00.def.mesh_kind, ParticleMeshKind::RingMesh);
        assert!(gr00.def.ring.is_some());
        let tsb0 = defs.iter().find(|d| d.name == *b"tsb0").expect("tsb0 runs");
        let bounds = tsb0.def.emit_view_box.expect("tsb0 tests the view");
        assert_eq!(bounds.half_extent, [1.0, 4.0, 1.0]);
    }

    /// Before the weat/ subtree was carved out this path spawned 16 weather emitters as
    /// permanent zone scenery across eight zones — Batallia Downs among them.
    #[test]
    fn real_dat_zone_static_defs_skip_the_weat_subtree() {
        let Some(bytes) = zone_dat(BATALLIA_DOWNS_ZONE_DAT) else {
            return;
        };
        let statics = zone_static_defs(&bytes);
        assert!(!statics.is_empty(), "zone ships static generators");
        let weat = weat_generator_names(&bytes);
        assert!(!weat.is_empty(), "zone ships weat/ generators");
        for d in &statics {
            assert!(
                !weat.contains(&d.name),
                "{} is a weat/ generator",
                String::from_utf8_lossy(&d.name)
            );
        }
    }

    #[test]
    fn real_dat_selbina_lanterns_and_chimneys_are_zone_statics() {
        let Some(bytes) = zone_dat(SELBINA_ZONE_DAT) else {
            return;
        };
        let names = names(&zone_static_defs(&bytes));
        for n in [
            "lt01", "lfr1", "fir1", "sk00", "wi01", "lt15", "lt16", "lt17",
        ] {
            assert!(names.iter().any(|x| x == n), "{n} missing: {names:?}");
        }
        // Model-spawn water sheets draw here too, through the MMB generator table
        // (kuluu-next-39d.2).
        for n in ["sea1", "sea2", "scol"] {
            assert!(names.iter().any(|x| x == n), "{n} missing: {names:?}");
        }
        assert!(!names.iter().any(|x| x == "se01"), "se01 claimed here");
    }

    #[test]
    fn real_dat_only_the_selbina_sea2_sheet_is_lit() {
        let lit = |file: u32| {
            zone_dat(file).map(|bytes| {
                zone_static_defs(&bytes)
                    .into_iter()
                    .filter(|d| [*b"sea1", *b"sea2", *b"scol"].contains(&d.name))
                    .map(|d| (String::from_utf8_lossy(&d.name).into_owned(), d.def.lit))
                    .collect::<Vec<_>>()
            })
        };
        let Some(selbina) = lit(SELBINA_ZONE_DAT) else {
            return;
        };
        for (name, lit) in &selbina {
            assert_eq!(*lit, name == "sea2", "{name}");
        }
        let port_windurst =
            ffxi_dat::zone_dat::effective_zone_dat_file_id(Some(PORT_WINDURST_ZONE), None)
                .expect("Port Windurst zone DAT");
        let Some(port_windurst) = lit(port_windurst) else {
            return;
        };
        assert!(!port_windurst.is_empty());
        assert!(
            port_windurst.iter().all(|(_, lit)| !lit),
            "{port_windurst:?}"
        );
    }

    #[test]
    fn real_dat_lower_jeuno_monument_persistent_effects_are_owned() {
        const LOWER_JEUNO_DAT: u32 = 345;
        let Some(bytes) = zone_dat(LOWER_JEUNO_DAT) else {
            return;
        };
        let defs = zone_static_defs(&bytes);
        let (_, assets, _) = parse_action_bytes(&bytes);
        for name in [*b"myl7", *b"SPLT"] {
            let d = defs
                .iter()
                .find(|d| d.name == name)
                .expect("monument effect");
            assert_eq!(d.def.max_life_frames, 0.0);
            assert_eq!(d.def.mesh_id, *b"ligh");
        }
        assert!(assets.sprite_sheets.contains_key(b"ligh"));
        assert!(assets.mmbs.contains_key(b"ligh"));
    }

    /// Attohwa Chasm's dark smoke over the pits, `effe/dark/bm01..bm20`, is the layer the
    /// reference draws with BLENDOP REVSUBTRACT (docs/world-render-attohwa-pit-revsubtract-
    /// layer-implement-e757-w14-20261219.json): blend byte 0x42 on the D3m `dkrs`, whose
    /// texture is 128x128. Kuluu starts all twenty, lights their colour by the weather's entity
    /// light (op 0x91), and draws them reverse-subtracting.
    #[test]
    fn real_dat_attohwa_dark_smoke_reverse_subtracts() {
        const ATTOHWA_CHASM_DAT: u32 = 107;
        let Some(bytes) = zone_dat(ATTOHWA_CHASM_DAT) else {
            return;
        };
        let defs = zone_static_defs(&bytes);
        let smoke: Vec<_> = defs
            .iter()
            .filter(|d| d.directory == *b"dark" && d.name.starts_with(b"bm"))
            .collect();
        assert_eq!(smoke.len(), 20, "{:?}", names(&defs));
        let (_, assets, _) = parse_action_bytes(&bytes);
        let mesh = assets.d3ms.get(b"dkrs").expect("dkrs mesh");
        let (namespace, local) = mesh.texture_name_tokens();
        let texture = assets
            .images_by_qualified_name
            .get(&(namespace, local.clone()))
            .or_else(|| assets.images_by_name.get(&local))
            .expect("dkrs texture");
        assert_eq!((texture.width, texture.height), (128, 128));
        for d in smoke {
            assert_eq!(d.def.mesh_id, *b"dkrs");
            assert_eq!(d.def.blend_byte, 0x42);
            assert!(d.def.fog_enabled);
            assert!(!d.def.depth_write);
            assert!(
                d.def.environment_relit,
                "ops 0x91 and 0x69 light the smoke colour at each update"
            );
            assert!(crate::ffxi_particle_material::d3m_reverse_subtract_blend(
                &d.def,
                crate::particle_sim::D3mDrawPath::D3m
            ));
        }
    }

    /// The campfire flame sheet hi12 ships only in the global effect dir
    /// (syst/effe/hi12): the zone-local assets alone cannot spawn fir1, which
    /// is how a Selbina session logged "0 zone-static particle generator(s)"
    /// beside its seven lit point lights.
    #[test]
    fn real_dat_selbina_flame_sheet_lives_in_the_global_effect_dir() {
        let Some(bytes) = zone_dat(SELBINA_ZONE_DAT) else {
            return;
        };
        let Some(global) = zone_dat(GLOBAL_EFFECT_DIR_FILE_ID) else {
            return;
        };
        let fir1 = zone_static_defs(&bytes)
            .into_iter()
            .find(|d| &d.name == b"fir1")
            .expect("fir1");
        assert_eq!(&fir1.def.mesh_id, b"hi12");
        let (_s, local, _) = parse_action_bytes(&bytes);
        let (_s, global, _) = parse_action_bytes(&global);
        assert!(
            !local.sprite_sheets.contains_key(b"hi12") && !local.d3ms.contains_key(b"hi12"),
            "hi12 is not zone-local"
        );
        assert!(
            global.sprite_sheets.contains_key(b"hi12"),
            "the flame sheet resolves only against the global effect dir"
        );
    }

    /// West Ronfaure authors its effe/fir1 and effe/fir2 campfire subtrees twice each. The
    /// reference census holds two nodes for every id in them, so both copies run.
    #[test]
    fn real_dat_west_ronfaure_repeated_campfire_runs_both_copies() {
        let Some(bytes) = zone_dat(ffxi_dat::file_ids::WEST_RONFAURE_ZONE_DAT) else {
            return;
        };
        let defs = zone_static_defs(&bytes);
        let count = |dir: &[u8; 4], name: &[u8; 4]| {
            defs.iter()
                .filter(|d| &d.directory == dir && &d.name == name)
                .count()
        };
        for dir in [b"fir1", b"fir2"] {
            for name in [b"fir5", b"fir1", b"fke1"] {
                assert_eq!(count(dir, name), 2, "{}", String::from_utf8_lossy(name));
            }
        }
        assert_eq!(count(b"s_li", b"fir5"), 1);
        assert_eq!(count(b"taki", b"fir5"), 1);
        assert_eq!(count(b"miz1", b"ikm2"), 2);
    }

    /// La Theine authors each wata spray chunk twice at one spot, the copies differing in one
    /// word. Both run, as the reference's two generator nodes per id do; wta6 has one copy.
    #[test]
    fn real_dat_la_theine_wata_pairs_both_run() {
        const LA_THEINE_ZONE_DAT: u32 = 202;
        let Some(bytes) = zone_dat(LA_THEINE_ZONE_DAT) else {
            return;
        };
        let defs = zone_static_defs(&bytes);
        let count = |name: &[u8; 4]| {
            defs.iter()
                .filter(|d| &d.directory == b"wata" && &d.name == name)
                .count()
        };
        for name in [b"wta2", b"wta3", b"wta4"] {
            assert_eq!(count(name), 2, "{}", String::from_utf8_lossy(name));
        }
        assert_eq!(count(b"wta6"), 1);
    }

    fn haze_names(defs: &[ZoneHazeDef], directory: &[u8; 4]) -> Vec<String> {
        let mut names: Vec<String> = defs
            .iter()
            .filter(|d| &d.directory == directory)
            .map(|d| String::from_utf8_lossy(&d.name).into_owned())
            .collect();
        names.sort();
        names
    }

    /// The night bonfire (taki) and lamp (s_li) haze starts; the always-on gate brazier haze
    /// (effe/fir1, fir2 `fid1`), which the reference does not draw by day, does not.
    #[test]
    fn real_dat_west_ronfaure_haze_is_the_time_of_day_bonfire_and_lamp_set() {
        let Some(bytes) = zone_dat(ffxi_dat::file_ids::WEST_RONFAURE_ZONE_DAT) else {
            return;
        };
        let defs = zone_haze_defs(&bytes);
        let dis = |n: usize| (1..=n).map(|i| format!("dis{i}")).collect::<Vec<_>>();
        assert_eq!(haze_names(&defs, b"taki"), dis(8));
        assert_eq!(haze_names(&defs, b"s_li"), dis(5));
        assert_eq!(defs.len(), 13, "no fid1");
        for d in &defs {
            let track = if &d.directory == b"taki" {
                b"kota"
            } else {
                b"kohi"
            };
            assert_eq!(
                d.def.generator_view.tod_color_tracks[TOD_ALPHA_CHANNEL],
                Some(*track)
            );
            assert!((d.def.haze_offset - 0.02).abs() < 1e-6);
            assert_eq!(d.def.generator_view.init_scale[..2], [1.7, 2.0]);
        }
        let (_, assets, _) = parse_action_bytes(&bytes);
        let kota = assets.keyframe(*b"taki", b"kota").expect("kota");
        assert_eq!(kota.sample(0.5), 0.0, "noon");
        // The authored night key is a few ulps under 1.
        assert!(kota.sample(22.0 / 24.0) > 0.999, "22:00");
        assert!(zone_static_defs(&bytes).iter().all(|d| d.name != *b"dis1"));
    }

    /// North Gustaberg's five bonfires each start a haze generator (census dir `taki`).
    #[test]
    fn real_dat_north_gustaberg_bonfires_start_dis1_to_dis5() {
        const NORTH_GUSTABERG_ZONE_DAT: u32 = 206;
        let Some(bytes) = zone_dat(NORTH_GUSTABERG_ZONE_DAT) else {
            return;
        };
        let defs = zone_haze_defs(&bytes);
        assert_eq!(
            haze_names(&defs, b"taki"),
            ["dis1", "dis2", "dis3", "dis4", "dis5"]
        );
        assert_eq!(defs.len(), 5, "no fid1");
        let dis1 = defs.iter().find(|d| d.name == *b"dis1").expect("dis1");
        assert_eq!(
            dis1.def.generator_view.max_life_frames, -32748.0,
            "s16 -32748 read signed"
        );
    }
}
